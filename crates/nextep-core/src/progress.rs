//! Builds the "Progress" screen: which shows have an episode to watch next and
//! in what order.
//!
//! Kept free of I/O so the ordering rules are easy to test and change.

use std::cmp::{Ordering, Reverse};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::models::{Episode, Show, ShowProgress, WatchedShow};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressItem {
    pub show: Show,
    pub aired: u32,
    pub completed: u32,
    pub last_watched_at: Option<DateTime<Utc>>,
    pub next_episode: Option<Episode>,
    /// Poster image URL, filled in by the app from TMDB.
    #[serde(default)]
    pub poster: Option<String>,
    /// Wide backdrop image URL, filled in by the app from TMDB.
    #[serde(default)]
    pub backdrop: Option<String>,
}

impl ProgressItem {
    pub fn from_trakt(watched: WatchedShow, progress: ShowProgress) -> Self {
        Self {
            show: watched.show,
            aired: progress.aired,
            completed: progress.completed,
            // The watched list is fetched on every refresh; the progress may
            // be cached, so take whichever is newer.
            last_watched_at: progress.last_watched_at.max(watched.last_watched_at),
            next_episode: progress.next_episode,
            poster: None,
            backdrop: None,
        }
    }

    pub fn episodes_left(&self) -> u32 {
        self.aired.saturating_sub(self.completed)
    }

    pub fn next_airs_at(&self) -> Option<DateTime<Utc>> {
        self.next_episode.as_ref().and_then(|e| e.first_aired)
    }

    /// The next episode exists but has not aired yet (or has no air date).
    fn is_upcoming(&self, now: DateTime<Utc>) -> bool {
        self.next_episode.is_some() && self.next_airs_at().is_none_or(|at| at > now)
    }

    /// The next episode aired within `window`.
    fn is_new(&self, now: DateTime<Utc>, window: Duration) -> bool {
        self.next_airs_at()
            .is_some_and(|at| at <= now && now - at <= window)
    }

    fn title_key(&self) -> String {
        title_sort_key(self.show.display_title())
    }
}

/// The most common genres across shows, most frequent first (ties A to Z).
pub fn top_genres(items: &[ProgressItem], count: usize) -> Vec<String> {
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for genre in items.iter().flat_map(|i| i.show.genres.iter().flatten()) {
        *counts.entry(genre.as_str()).or_default() += 1;
    }
    let mut genres: Vec<(&str, usize)> = counts.into_iter().collect();
    genres.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    genres
        .into_iter()
        .take(count)
        .map(|(g, _)| g.to_owned())
        .collect()
}

/// Sort key for titles: case-insensitive and ignoring a leading "The ".
pub fn title_sort_key(title: &str) -> String {
    let title = title.to_lowercase();
    match title.strip_prefix("the ") {
        Some(rest) => rest.to_owned(),
        None => title,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortBy {
    /// Most recently watched show first.
    #[default]
    RecentlyWatched,
    /// A to Z, ignoring "The".
    Title,
    /// Closest to caught up first.
    EpisodesLeft,
    /// Most recently aired next episode first.
    NewestEpisode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressOptions {
    pub sort: SortBy,
    /// Pull shows whose next episode just aired into their own section on top.
    pub new_episodes_first: bool,
    /// How long after airing an episode counts as "new".
    pub new_window_days: i64,
    /// How far ahead the Upcoming section looks.
    pub upcoming_days: i64,
}

impl Default for ProgressOptions {
    fn default() -> Self {
        Self {
            sort: SortBy::RecentlyWatched,
            new_episodes_first: true,
            new_window_days: 7,
            upcoming_days: 30,
        }
    }
}

/// The Progress screen, split into sections in display order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProgressView {
    /// Next episode aired recently (only when `new_episodes_first` is on).
    pub new_episodes: Vec<ProgressItem>,
    /// Caught up, next episode airs within `upcoming_days`; soonest first.
    /// Shows the user is behind on never appear here.
    pub upcoming: Vec<ProgressItem>,
    /// Next episode is out; ordered by the chosen sort.
    pub watching: Vec<ProgressItem>,
}

/// Splits and orders progress items. Left out: shows with no next episode
/// (fully watched), and caught-up shows whose next episode has no air date or
/// airs beyond the Upcoming window.
pub fn arrange(
    items: Vec<ProgressItem>,
    opts: &ProgressOptions,
    now: DateTime<Utc>,
) -> ProgressView {
    let window = Duration::days(opts.new_window_days);
    let mut view = ProgressView::default();

    let horizon = now + Duration::days(opts.upcoming_days);

    for item in items.into_iter().filter(|i| i.next_episode.is_some()) {
        if item.is_upcoming(now) {
            if item.next_airs_at().is_some_and(|at| at <= horizon) {
                view.upcoming.push(item);
            }
        } else if opts.new_episodes_first && item.is_new(now, window) {
            view.new_episodes.push(item);
        } else {
            view.watching.push(item);
        }
    }

    view.new_episodes.sort_by(|a, b| {
        b.next_airs_at()
            .cmp(&a.next_airs_at())
            .then_with(|| by_title(a, b))
    });
    view.watching.sort_by(|a, b| compare(opts.sort, a, b));
    view.upcoming
        .sort_by_key(|i| (i.next_airs_at(), i.title_key()));
    view
}

fn compare(sort: SortBy, a: &ProgressItem, b: &ProgressItem) -> Ordering {
    let primary = match sort {
        // `Reverse(None)` sorts after any date, so never-watched shows go last.
        SortBy::RecentlyWatched => Reverse(a.last_watched_at).cmp(&Reverse(b.last_watched_at)),
        SortBy::Title => Ordering::Equal,
        SortBy::EpisodesLeft => a.episodes_left().cmp(&b.episodes_left()),
        SortBy::NewestEpisode => Reverse(a.next_airs_at()).cmp(&Reverse(b.next_airs_at())),
    };
    primary.then_with(|| by_title(a, b))
}

fn by_title(a: &ProgressItem, b: &ProgressItem) -> Ordering {
    a.title_key().cmp(&b.title_key())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 10, 12, 12, 0, 0).unwrap()
    }

    fn item(
        title: &str,
        left: u32,
        watched_days_ago: Option<i64>,
        airs_in_days: Option<i64>,
    ) -> ProgressItem {
        ProgressItem {
            show: Show {
                title: Some(title.into()),
                ..Default::default()
            },
            aired: 10 + left,
            completed: 10,
            last_watched_at: watched_days_ago.map(|d| now() - Duration::days(d)),
            next_episode: Some(Episode {
                season: 1,
                number: 11,
                first_aired: airs_in_days.map(|d| now() + Duration::days(d)),
                ..Default::default()
            }),
            poster: None,
            backdrop: None,
        }
    }

    fn titles(items: &[ProgressItem]) -> Vec<&str> {
        items.iter().map(|i| i.show.display_title()).collect()
    }

    #[test]
    fn recently_watched_first_and_never_watched_last() {
        let items = vec![
            item("Old", 3, Some(30), Some(-100)),
            item("Never", 3, None, Some(-100)),
            item("Recent", 3, Some(1), Some(-100)),
        ];
        let view = arrange(items, &ProgressOptions::default(), now());
        assert_eq!(titles(&view.watching), ["Recent", "Old", "Never"]);
    }

    #[test]
    fn new_episodes_get_their_own_section() {
        let items = vec![
            item("Backlog", 20, Some(1), Some(-300)),
            item("Fresh", 1, Some(9), Some(-2)),
        ];
        let view = arrange(items.clone(), &ProgressOptions::default(), now());
        assert_eq!(titles(&view.new_episodes), ["Fresh"]);
        assert_eq!(titles(&view.watching), ["Backlog"]);

        let off = ProgressOptions {
            new_episodes_first: false,
            ..Default::default()
        };
        let view = arrange(items, &off, now());
        assert!(view.new_episodes.is_empty());
        assert_eq!(titles(&view.watching), ["Backlog", "Fresh"]);
    }

    #[test]
    fn upcoming_is_soonest_first_within_the_window() {
        let items = vec![
            item("TBA", 0, Some(1), None),
            item("Next week", 0, Some(1), Some(7)),
            item("Next year", 0, Some(1), Some(200)),
            item("Tomorrow", 0, Some(1), Some(1)),
        ];
        let view = arrange(items, &ProgressOptions::default(), now());
        assert_eq!(titles(&view.upcoming), ["Tomorrow", "Next week"]);
        assert!(view.watching.is_empty());
    }

    #[test]
    fn shows_you_are_behind_on_never_appear_in_upcoming() {
        // 5 aired episodes unwatched: the next one to watch has already aired,
        // even if a newer episode airs tomorrow.
        let items = vec![item("Behind", 5, Some(1), Some(-30))];
        let view = arrange(items, &ProgressOptions::default(), now());
        assert!(view.upcoming.is_empty());
        assert_eq!(titles(&view.watching), ["Behind"]);
    }

    #[test]
    fn top_genres_by_count_then_name() {
        let with = |genres: &[&str]| {
            let mut i = item("x", 1, None, None);
            i.show.genres = Some(genres.iter().map(|g| g.to_string()).collect());
            i
        };
        let items = [
            with(&["drama", "comedy"]),
            with(&["drama", "action"]),
            with(&["comedy"]),
            with(&["animation"]),
        ];
        assert_eq!(top_genres(&items, 3), ["comedy", "drama", "action"]);
    }

    #[test]
    fn title_sort_ignores_leading_the() {
        let items = vec![
            item("Wizards", 1, None, Some(-100)),
            item("The Legend of Vox Machina", 1, None, Some(-100)),
            item("Arrested Development", 1, None, Some(-100)),
        ];
        let opts = ProgressOptions {
            sort: SortBy::Title,
            ..Default::default()
        };
        let view = arrange(items, &opts, now());
        assert_eq!(
            titles(&view.watching),
            [
                "Arrested Development",
                "The Legend of Vox Machina",
                "Wizards"
            ]
        );
    }

    #[test]
    fn caught_up_shows_without_next_episode_are_dropped() {
        let mut done = item("Done", 0, Some(1), None);
        done.next_episode = None;
        let view = arrange(vec![done], &ProgressOptions::default(), now());
        assert_eq!(view, ProgressView::default());
    }
}
