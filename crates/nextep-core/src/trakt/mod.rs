//! Minimal Trakt API v2 client covering what Nextep needs: sign-in, watched
//! progress, the episode calendar, the watchlist and marking episodes watched.
//!
//! Docs: <https://developer.trakt.tv/>. Spec: <https://github.com/trakt/trakt-api>.
//!
//! Nextep is a public client: it only has a Client ID. Trakt's `client_secret`
//! is deprecated for apps that run on the user's device and is never sent.

mod auth;

pub use auth::{DeviceCode, DevicePoll, Token};

use chrono::{DateTime, NaiveDate, Utc};
use reqwest::header::{CONTENT_TYPE, HeaderMap, HeaderValue};
use reqwest::{Method, RequestBuilder, StatusCode};
use serde::de::DeserializeOwned;
use serde_json::json;

use crate::models::{
    CalendarEntry, CalendarMovie, HiddenShow, HistoryEntry, ItemId, ListItem, Movie,
    MovieSearchResult, SearchResult, Season, Show, ShowPeople, ShowProgress, TraktList,
    TrendingMovie, TrendingShow, UserSettings, UserStats, WatchedMovie, WatchedShow,
    WatchlistMovie, WatchlistShow,
};
use crate::{Error, Result};

pub const API_URL: &str = "https://api.trakt.tv";
/// Every OAuth request (device codes, token refresh, revoke) goes here.
pub const AUTH_URL: &str = "https://auth.trakt.tv";
/// Registered in the Trakt app settings. The device flow never opens it, but
/// token refresh must send a URI that matches the settings exactly.
pub const REDIRECT_URI: &str = "https://silvercrocus.github.io/nextep/callback";

const USER_AGENT: &str = concat!("Nextep/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone)]
pub struct TraktClient {
    http: reqwest::Client,
    api_url: String,
    auth_url: String,
    client_id: String,
    token: Option<Token>,
}

impl TraktClient {
    pub fn new(client_id: impl Into<String>) -> Self {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert("trakt-api-version", HeaderValue::from_static("2"));
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .default_headers(headers)
            // Android freezes backgrounded apps; don't reuse connections the
            // server has long since closed.
            .pool_idle_timeout(std::time::Duration::from_secs(30))
            // A request that hangs would hold up whatever waits on it.
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("static reqwest config is valid");
        Self {
            http,
            api_url: API_URL.to_owned(),
            auth_url: AUTH_URL.to_owned(),
            client_id: client_id.into(),
            token: None,
        }
    }

    /// Points API and OAuth requests at another host, e.g. a local mock in tests.
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.api_url = base_url.into();
        self.auth_url = self.api_url.clone();
        self
    }

    pub fn token(&self) -> Option<&Token> {
        self.token.as_ref()
    }

    pub fn set_token(&mut self, token: Option<Token>) {
        self.token = token;
    }

    // ---- auth -------------------------------------------------------------

    pub async fn device_code(&self) -> Result<DeviceCode> {
        let req = self
            .oauth("/oauth/device/code")
            .json(&json!({ "client_id": self.client_id }));
        send_json(req).await
    }

    pub async fn poll_device_token(&self, device_code: &str) -> Result<DevicePoll> {
        let res = self
            .oauth("/oauth/device/token")
            .json(&json!({ "code": device_code, "client_id": self.client_id }))
            .send()
            .await?;
        let status = res.status();
        if status == StatusCode::OK {
            return Ok(DevicePoll::Authorized(res.json().await?));
        }
        DevicePoll::from_status(status.as_u16()).ok_or(Error::Api {
            status: status.as_u16(),
            body: res.text().await.unwrap_or_default(),
        })
    }

    /// Refresh tokens are single-use: persist the returned token before doing
    /// anything else, or the user has to sign in again.
    pub async fn refresh_token(&self, refresh_token: &str) -> Result<Token> {
        let req = self.oauth("/oauth/token").json(&json!({
            "refresh_token": refresh_token,
            "client_id": self.client_id,
            "redirect_uri": REDIRECT_URI,
            "grant_type": "refresh_token",
        }));
        send_json(req).await
    }

    // ---- sync -------------------------------------------------------------

    /// Every show the user has watched at least one episode of.
    pub async fn watched_shows(&self) -> Result<Vec<WatchedShow>> {
        self.all_pages("/sync/watched/shows?extended=noseasons,full")
            .await
    }

    /// Watched/aired counts and the next aired episode to watch for one show,
    /// counted from the last episode the user watched.
    pub async fn show_progress(&self, show_trakt_id: u64) -> Result<ShowProgress> {
        let path = format!(
            "/shows/{show_trakt_id}/progress/watched?hidden=false&specials=false&count_specials=false&last_activity=watched&extended=full"
        );
        send_json(self.authed(Method::GET, &path)?).await
    }

    pub async fn show(&self, show_trakt_id: u64) -> Result<Show> {
        send_json(self.authed(
            Method::GET,
            &format!("/shows/{show_trakt_id}?extended=full"),
        )?)
        .await
    }

    /// All seasons with their episodes (titles and air dates). Large; only
    /// for the show page.
    pub async fn seasons(&self, show_trakt_id: u64) -> Result<Vec<Season>> {
        let path = format!("/shows/{show_trakt_id}/seasons?extended=full,episodes");
        send_json(self.authed(Method::GET, &path)?).await
    }

    /// Episodes airing for shows the user follows, starting at `start`.
    pub async fn calendar(&self, start: NaiveDate, days: u32) -> Result<Vec<CalendarEntry>> {
        let path = format!("/calendars/my/shows/{}/{days}", start.format("%Y-%m-%d"));
        send_json(self.authed(Method::GET, &path)?).await
    }

    /// The account's totals. Trakt answers `/users/me/stats` with an empty
    /// 204 for some accounts; asking by username then works.
    pub async fn user_stats(&self) -> Result<UserStats> {
        match send_json(self.authed(Method::GET, "/users/me/stats")?).await {
            Err(Error::Api { status: 204, .. }) => {
                let user = self.user_settings().await?.user.ok_or(Error::Api {
                    status: 204,
                    body: "no totals for this account".into(),
                })?;
                let slug = user.ids.and_then(|ids| ids.slug).unwrap_or(user.username);
                send_json(self.authed(Method::GET, &format!("/users/{slug}/stats"))?).await
            }
            other => other,
        }
    }

    /// The most recently watched episodes, newest first.
    pub async fn episode_history(&self, limit: u32) -> Result<Vec<HistoryEntry>> {
        let path = format!("/sync/history/episodes?limit={limit}&extended=full");
        send_json(self.authed(Method::GET, &path)?).await
    }

    pub async fn watchlist_shows(&self) -> Result<Vec<WatchlistShow>> {
        self.all_pages("/sync/watchlist/shows?extended=full").await
    }

    pub async fn mark_episode_watched(
        &self,
        episode_trakt_id: u64,
        watched_at: DateTime<Utc>,
    ) -> Result<()> {
        let body = json!({
            "episodes": [{
                "ids": { "trakt": episode_trakt_id },
                "watched_at": watched_at.to_rfc3339(),
            }]
        });
        self.post("/sync/history", body).await
    }

    /// The plays of one episode, newest first.
    pub async fn episode_plays(&self, episode_trakt_id: u64) -> Result<Vec<HistoryEntry>> {
        self.all_pages(&format!("/sync/history/episodes/{episode_trakt_id}"))
            .await
    }

    /// Removes plays from the history by their history ids (not the
    /// episodes' ids), so other plays of the same episode stay.
    pub async fn remove_plays(&self, history_ids: &[u64]) -> Result<()> {
        self.post("/sync/history/remove", json!({ "ids": history_ids }))
            .await
    }

    pub async fn add_to_watchlist(&self, show_trakt_id: u64) -> Result<()> {
        self.post("/sync/watchlist", shows_body(show_trakt_id))
            .await
    }

    pub async fn remove_from_watchlist(&self, show_trakt_id: u64) -> Result<()> {
        self.post("/sync/watchlist/remove", shows_body(show_trakt_id))
            .await
    }

    // ---- hidden items -----------------------------------------------------

    /// Shows hidden in one of Trakt's hidden sections (`progress_watched`,
    /// `dropped`, ...), across all pages.
    pub async fn hidden_shows(&self, section: &str) -> Result<Vec<HiddenShow>> {
        self.all_pages(&format!("/users/hidden/{section}?type=show&extended=full"))
            .await
    }

    pub async fn hide_show(&self, section: &str, show_trakt_id: u64) -> Result<()> {
        self.post(
            &format!("/users/hidden/{section}"),
            shows_body(show_trakt_id),
        )
        .await
    }

    pub async fn unhide_show(&self, section: &str, show_trakt_id: u64) -> Result<()> {
        let path = format!("/users/hidden/{section}/remove");
        self.post(&path, shows_body(show_trakt_id)).await
    }

    // ---- movies -----------------------------------------------------------

    pub async fn watched_movies(&self) -> Result<Vec<WatchedMovie>> {
        self.all_pages("/sync/watched/movies?extended=full").await
    }

    pub async fn watchlist_movies(&self) -> Result<Vec<WatchlistMovie>> {
        self.all_pages("/sync/watchlist/movies?extended=full").await
    }

    pub async fn movie(&self, movie_trakt_id: u64) -> Result<Movie> {
        send_json(self.authed(
            Method::GET,
            &format!("/movies/{movie_trakt_id}?extended=full"),
        )?)
        .await
    }

    /// Releases of movies the user follows (watchlist), starting at `start`.
    pub async fn movie_calendar(&self, start: NaiveDate, days: u32) -> Result<Vec<CalendarMovie>> {
        let path = format!(
            "/calendars/my/movies/{}/{days}?extended=full",
            start.format("%Y-%m-%d")
        );
        send_json(self.authed(Method::GET, &path)?).await
    }

    pub async fn search_movies(&self, query: &str) -> Result<Vec<MovieSearchResult>> {
        let req = self.authed(Method::GET, "/search/movie")?.query(&[
            ("query", query),
            ("extended", "full"),
            ("limit", "20"),
        ]);
        send_json(req).await
    }

    pub async fn mark_movie_watched(
        &self,
        movie_trakt_id: u64,
        watched_at: DateTime<Utc>,
    ) -> Result<()> {
        let body = json!({
            "movies": [{ "ids": { "trakt": movie_trakt_id }, "watched_at": watched_at.to_rfc3339() }]
        });
        self.post("/sync/history", body).await
    }

    pub async fn add_movie_to_watchlist(&self, movie_trakt_id: u64) -> Result<()> {
        self.post("/sync/watchlist", movies_body(movie_trakt_id))
            .await
    }

    pub async fn remove_movie_from_watchlist(&self, movie_trakt_id: u64) -> Result<()> {
        self.post("/sync/watchlist/remove", movies_body(movie_trakt_id))
            .await
    }

    pub async fn movie_people(&self, movie_trakt_id: u64) -> Result<ShowPeople> {
        send_json(self.authed(Method::GET, &format!("/movies/{movie_trakt_id}/people"))?).await
    }

    // ---- lists ------------------------------------------------------------

    pub async fn my_lists(&self) -> Result<Vec<TraktList>> {
        self.all_pages("/users/me/lists").await
    }

    /// New lists are private.
    pub async fn create_list(&self, name: &str) -> Result<TraktList> {
        let body = json!({ "name": name, "privacy": "private" });
        let res = self
            .write(Method::POST, "/users/me/lists", Some(&body))
            .await?;
        Ok(res.json().await?)
    }

    pub async fn rename_list(&self, list_id: u64, name: &str) -> Result<()> {
        let body = json!({ "name": name });
        let path = format!("/users/me/lists/{list_id}");
        self.write(Method::PUT, &path, Some(&body)).await.map(drop)
    }

    pub async fn delete_list(&self, list_id: u64) -> Result<()> {
        let path = format!("/users/me/lists/{list_id}");
        self.write(Method::DELETE, &path, None).await.map(drop)
    }

    /// The shows and movies on a list.
    pub async fn list_items(&self, list_id: u64) -> Result<Vec<ListItem>> {
        self.all_pages(&format!(
            "/users/me/lists/{list_id}/items/show,movie?extended=full"
        ))
        .await
    }

    pub async fn add_to_list(&self, list_id: u64, item: ItemId) -> Result<()> {
        let path = format!("/users/me/lists/{list_id}/items");
        self.post(&path, item_body(item)).await
    }

    pub async fn remove_from_list(&self, list_id: u64, item: ItemId) -> Result<()> {
        let path = format!("/users/me/lists/{list_id}/items/remove");
        self.post(&path, item_body(item)).await
    }

    /// How many personal lists the account may have (12 on free accounts).
    pub async fn list_limit(&self) -> Result<Option<u32>> {
        let settings = self.user_settings().await?;
        Ok(settings.limits.and_then(|l| l.list).map(|l| l.count))
    }

    /// The account: who's signed in, and its limits.
    pub async fn user_settings(&self) -> Result<UserSettings> {
        send_json(self.authed(Method::GET, "/users/settings")?).await
    }

    // ---- discovery --------------------------------------------------------

    /// Trakt's personalised recommendations from the user's history.
    pub async fn recommended_shows(&self, limit: u32) -> Result<Vec<Show>> {
        let path = format!(
            "/recommendations/shows?limit={limit}&ignore_collected=true&ignore_watchlisted=false&extended=full"
        );
        send_json(self.authed(Method::GET, &path)?).await
    }

    pub async fn related_shows(&self, show_trakt_id: u64, limit: u32) -> Result<Vec<Show>> {
        let path = format!("/shows/{show_trakt_id}/related?limit={limit}&extended=full");
        send_json(self.authed(Method::GET, &path)?).await
    }

    pub async fn show_people(&self, show_trakt_id: u64) -> Result<ShowPeople> {
        send_json(self.authed(Method::GET, &format!("/shows/{show_trakt_id}/people"))?).await
    }

    pub async fn trending_shows(&self, limit: u32) -> Result<Vec<TrendingShow>> {
        let path = format!("/shows/trending?limit={limit}&extended=full");
        send_json(self.authed(Method::GET, &path)?).await
    }

    pub async fn recommended_movies(&self, limit: u32) -> Result<Vec<Movie>> {
        let path = format!(
            "/recommendations/movies?limit={limit}&ignore_collected=true&ignore_watchlisted=false&extended=full"
        );
        send_json(self.authed(Method::GET, &path)?).await
    }

    pub async fn related_movies(&self, movie_trakt_id: u64, limit: u32) -> Result<Vec<Movie>> {
        let path = format!("/movies/{movie_trakt_id}/related?limit={limit}&extended=full");
        send_json(self.authed(Method::GET, &path)?).await
    }

    pub async fn trending_movies(&self, limit: u32) -> Result<Vec<TrendingMovie>> {
        let path = format!("/movies/trending?limit={limit}&extended=full");
        send_json(self.authed(Method::GET, &path)?).await
    }

    // ---- search -----------------------------------------------------------

    pub async fn search_shows(&self, query: &str) -> Result<Vec<SearchResult>> {
        let req = self.authed(Method::GET, "/search/show")?.query(&[
            ("query", query),
            ("extended", "full"),
            ("limit", "20"),
        ]);
        send_json(req).await
    }

    // ---- plumbing ---------------------------------------------------------

    async fn post(&self, path: &str, body: serde_json::Value) -> Result<()> {
        self.write(Method::POST, path, Some(&body)).await.map(drop)
    }

    /// Writes are limited to one per second; on a 429 wait as told and retry
    /// once.
    async fn write(
        &self,
        method: Method,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<reqwest::Response> {
        let request = || -> Result<RequestBuilder> {
            let req = self.authed(method.clone(), path)?;
            Ok(match body {
                Some(body) => req.json(body),
                None => req,
            })
        };
        let res = request()?.send().await?;
        if res.status() != StatusCode::TOO_MANY_REQUESTS {
            return check(res).await;
        }
        let wait = res
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(1)
            .min(10);
        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
        check(request()?.send().await?).await
    }

    fn oauth(&self, path: &str) -> RequestBuilder {
        self.http.post(format!("{}{path}", self.auth_url))
    }

    /// Every page of a list. Trakt pages lists (100 items unless asked for
    /// more, 250 at most, even for `limit=all`) and says how many pages there
    /// are, so reading only the first page quietly drops the rest.
    async fn all_pages<T: DeserializeOwned>(&self, path: &str) -> Result<Vec<T>> {
        let sep = if path.contains('?') { '&' } else { '?' };
        let mut all = Vec::new();
        for page in 1..=MAX_PAGES {
            let url = format!("{path}{sep}limit={PAGE_SIZE}&page={page}");
            let res = check(self.authed(Method::GET, &url)?.send().await?).await?;
            let page_count = res
                .headers()
                .get("x-pagination-page-count")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u32>().ok());
            let batch: Vec<T> = read_json(res).await?;
            let done = match page_count {
                Some(count) => page >= count,
                None => batch.len() < PAGE_SIZE,
            };
            let empty = batch.is_empty();
            all.extend(batch);
            if done || empty {
                break;
            }
        }
        Ok(all)
    }

    fn authed(&self, method: Method, path: &str) -> Result<RequestBuilder> {
        let token = self.token.as_ref().ok_or(Error::NotAuthenticated)?;
        Ok(self
            .http
            .request(method, format!("{}{path}", self.api_url))
            .header("trakt-api-key", &self.client_id)
            .bearer_auth(&token.access_token))
    }
}

/// Trakt's largest page.
const PAGE_SIZE: usize = 250;
/// 10,000 items; a guard against a page count that never ends.
const MAX_PAGES: u32 = 40;

async fn check(res: reqwest::Response) -> Result<reqwest::Response> {
    let status = res.status();
    if status.is_success() {
        return Ok(res);
    }
    if status == StatusCode::UNAUTHORIZED {
        return Err(Error::NotAuthenticated);
    }
    Err(Error::Api {
        status: status.as_u16(),
        body: res.text().await.unwrap_or_default(),
    })
}

async fn send_json<T: DeserializeOwned>(req: RequestBuilder) -> Result<T> {
    read_json(check(req.send().await?).await?).await
}

async fn read_json<T: DeserializeOwned>(res: reqwest::Response) -> Result<T> {
    let status = res.status().as_u16();
    let body = res.bytes().await?;
    // Say what came back rather than just "EOF while parsing".
    serde_json::from_slice(&body).map_err(|e| Error::Api {
        status,
        body: if body.is_empty() {
            "an empty response".into()
        } else {
            format!(
                "a response Nextep couldn't read ({e}): {}",
                String::from_utf8_lossy(&body[..body.len().min(200)])
            )
        },
    })
}

fn movies_body(movie_trakt_id: u64) -> serde_json::Value {
    json!({ "movies": [{ "ids": { "trakt": movie_trakt_id } }] })
}

fn shows_body(show_trakt_id: u64) -> serde_json::Value {
    json!({ "shows": [{ "ids": { "trakt": show_trakt_id } }] })
}

fn item_body(item: ItemId) -> serde_json::Value {
    match item {
        ItemId::Show(id) => shows_body(id),
        ItemId::Movie(id) => movies_body(id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn authed_calls_require_a_token() {
        let client = TraktClient::new("id");
        assert!(matches!(
            client.watched_shows().await,
            Err(Error::NotAuthenticated)
        ));
    }

    /// A stand-in for Trakt that serves a list in `pages` pages, the way Trakt
    /// does (with the page count in a header), and records the requests.
    async fn paged_server(pages: u32) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = vec![0; 4096];
                let n = socket.read(&mut buf).await.unwrap();
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = request.split_whitespace().nth(1).unwrap_or("").to_string();
                let page: u32 = path
                    .split("page=")
                    .nth(1)
                    .and_then(|p| p.split('&').next())
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(1);
                log.lock().unwrap().push(path);
                let body = format!(
                    r#"[{{"plays": 1, "last_watched_at": null, "movie": {{"title": "Page {page}", "ids": {{"trakt": {page}}}}}}}]"#
                );
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nx-pagination-page-count: {pages}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            }
        });
        (url, seen)
    }

    fn signed_in(url: &str) -> TraktClient {
        let mut client = TraktClient::new("id").with_base_url(url);
        client.set_token(Some(Token {
            access_token: "token".into(),
            refresh_token: "refresh".into(),
            token_type: "bearer".into(),
            expires_in: 7_776_000,
            created_at: 0,
            scope: None,
        }));
        client
    }

    #[tokio::test]
    async fn reads_every_page_of_a_list() {
        let (url, seen) = paged_server(3).await;
        let movies = signed_in(&url).watched_movies().await.unwrap();
        let titles: Vec<_> = movies
            .iter()
            .map(|m| m.movie.title.clone().unwrap())
            .collect();
        assert_eq!(titles, ["Page 1", "Page 2", "Page 3"]);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 3);
        assert!(
            seen[0].ends_with("extended=full&limit=250&page=1"),
            "{}",
            seen[0]
        );
        assert!(seen[2].ends_with("&page=3"), "{}", seen[2]);
    }
}
