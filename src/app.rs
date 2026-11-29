use gloo_timers::future::TimeoutFuture;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Serialize;

use crate::api::{self, DeviceCode, NOT_SIGNED_IN, Status};
use crate::calendar::Calendar;
use crate::discover::Discover;
use crate::icons::Icon;
use crate::library::{Library, LibraryFooter};
use crate::lists::ListPage;
use crate::movies::{MovieLibrary, MoviePage, MovieProgress};
use crate::profile::ProfilePage;
use crate::progress::Progress;
use crate::pull::PullToRefresh;
use crate::search::SearchPage;
use crate::settings::SettingsPage;
use crate::show::ShowPage;

/// Full-screen pages shown over the tabs, newest last.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Overlay {
    Search,
    Show(u64),
    List(u64),
    Settings,
    Movie(u64),
    Profile,
}

/// The title and poster that were tapped, shown while a show or movie page
/// loads for the first time.
#[derive(Clone)]
pub struct Preview {
    pub title: String,
    pub poster: Option<String>,
}

impl Preview {
    pub fn new(title: &str, poster: &Option<String>) -> Self {
        Preview {
            title: title.to_owned(),
            poster: poster.clone(),
        }
    }
}

/// Whether Progress and Library show TV shows or movies.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Media {
    Shows,
    Movies,
}

/// App-wide navigation and shared state, provided as context.
#[derive(Clone, Copy)]
pub struct Nav {
    overlays: RwSignal<Vec<Overlay>>,
    /// Bumped when data changes (episode marked, label set) so lists reload.
    pub changed: RwSignal<u32>,
    /// Bumped by pull-to-refresh: lists reload from Trakt, skipping caches.
    pub refresh: RwSignal<u32>,
    pub sort: RwSignal<String>,
    pub media: RwSignal<Media>,
    pub version: RwSignal<String>,
    pub tab: RwSignal<Tab>,
    on_signed_out: Callback<()>,
    /// The page last opened from a row or card, and what was tapped.
    preview: StoredValue<Option<(Overlay, Preview)>>,
    /// Open bottom sheets, newest last. Android's back gesture closes these
    /// before the page underneath.
    sheets: StoredValue<Vec<RwSignal<bool>>>,
    /// The short message at the bottom of the screen, if any.
    toast: RwSignal<Option<Toast>>,
}

/// "Marked S04E07 watched · Undo": a message that goes away on its own.
#[derive(Clone)]
pub struct Toast {
    id: u32,
    text: String,
    undo: Option<Callback<()>>,
}

impl Nav {
    /// A bottom sheet opened: it gets a history entry like a page does.
    pub fn sheet_opened(&self, open: RwSignal<bool>) {
        api::push_history();
        self.sheets.update_value(|s| s.push(open));
    }

    /// Closes a bottom sheet through history, so the back gesture and the
    /// close button agree.
    pub fn close_sheet(&self, open: RwSignal<bool>) {
        if self.sheets.with_value(|s| s.is_empty()) {
            open.set(false);
        } else {
            api::history_back();
        }
    }

    pub fn open_show(&self, show_id: u64, preview: Preview) {
        self.preview
            .set_value(Some((Overlay::Show(show_id), preview)));
        self.push(Overlay::Show(show_id));
    }

    pub fn open_search(&self) {
        self.push(Overlay::Search);
    }

    pub fn open_list(&self, list_id: u64) {
        self.push(Overlay::List(list_id));
    }

    pub fn open_profile(&self) {
        self.push(Overlay::Profile);
    }

    pub fn open_settings(&self) {
        self.push(Overlay::Settings);
    }

    pub fn open_movie(&self, movie_id: u64, preview: Preview) {
        self.preview
            .set_value(Some((Overlay::Movie(movie_id), preview)));
        self.push(Overlay::Movie(movie_id));
    }

    pub fn show_preview(&self, show_id: u64) -> Option<Preview> {
        self.preview_for(Overlay::Show(show_id))
    }

    pub fn movie_preview(&self, movie_id: u64) -> Option<Preview> {
        self.preview_for(Overlay::Movie(movie_id))
    }

    fn preview_for(&self, overlay: Overlay) -> Option<Preview> {
        self.preview.with_value(|p| {
            p.as_ref()
                .filter(|(o, _)| *o == overlay)
                .map(|(_, p)| p.clone())
        })
    }

    /// Each overlay gets a history entry so Android's back gesture closes it.
    fn push(&self, overlay: Overlay) {
        api::push_history();
        self.overlays.update(|o| o.push(overlay));
    }

    /// Closes the top overlay. Goes through history so the back gesture and
    /// the on-screen back button agree.
    pub fn close(&self) {
        api::history_back();
    }

    pub fn data_changed(&self) {
        self.changed.update(|n| *n += 1);
    }

    /// Shows a message for a few seconds, with an Undo button when given.
    pub fn toast(&self, text: impl Into<String>, undo: Option<Callback<()>>) {
        let toast = self.toast;
        let id = toast.with_untracked(|t| t.as_ref().map_or(0, |t| t.id)) + 1;
        toast.set(Some(Toast {
            id,
            text: text.into(),
            undo,
        }));
        spawn_local(async move {
            TimeoutFuture::new(6000).await;
            if toast.with_untracked(|t| t.as_ref().is_some_and(|t| t.id == id)) {
                toast.set(None);
            }
        });
    }

    /// After an episode is marked watched: "Marked S04E07 watched", with an
    /// Undo that takes that play back off Trakt. `after` runs once it has.
    pub fn marked_watched(
        &self,
        code: String,
        show_id: Option<u64>,
        episode_id: u64,
        after: Option<Callback<()>>,
    ) {
        let nav = *self;
        let message = format!("Marked {code} watched");
        let undo = Callback::new(move |_| {
            nav.toast.set(None);
            let code = code.clone();
            spawn_local(async move {
                match api::unmark_watched(show_id, episode_id, false).await {
                    Ok(()) => {
                        nav.data_changed();
                        if let Some(after) = after {
                            after.run(());
                        }
                        nav.toast(format!("{code} is unwatched again"), None);
                    }
                    Err(e) if e == NOT_SIGNED_IN => nav.on_signed_out.run(()),
                    Err(e) => nav.toast(format!("Couldn't undo: {e}"), None),
                }
            });
        });
        self.toast(message, Some(undo));
    }

    pub fn refresh(&self) {
        self.refresh.update(|n| *n += 1);
    }

    /// Shows an error from a backend call, or the sign-in screen if the
    /// session ended.
    pub fn report(&self, e: String, error: RwSignal<Option<String>>) {
        if e == NOT_SIGNED_IN {
            self.on_signed_out.run(());
        } else {
            error.set(Some(e));
        }
    }

    pub fn sign_out(&self) {
        self.on_signed_out.run(());
    }
}

pub fn nav() -> Nav {
    expect_context::<Nav>()
}

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Loading,
    Unconfigured,
    SignIn,
    Main,
}

#[component]
pub fn App() -> impl IntoView {
    let screen = RwSignal::new(Screen::Loading);
    let version = RwSignal::new(String::new());

    spawn_local(async move {
        match api::call::<Status>("app_status", ()).await {
            Ok(s) => {
                version.set(s.version);
                screen.set(match (s.trakt_configured, s.signed_in) {
                    (false, _) => Screen::Unconfigured,
                    (true, true) => Screen::Main,
                    (true, false) => Screen::SignIn,
                });
            }
            Err(_) => screen.set(Screen::Unconfigured),
        }
    });

    let on_signed_in = Callback::new(move |_| screen.set(Screen::Main));
    let on_signed_out = Callback::new(move |_| screen.set(Screen::SignIn));

    move || {
        match screen.get() {
        Screen::Loading => view! { <p class="hint center">"Loading…"</p> }.into_any(),
        Screen::Unconfigured => view! {
            <p class="warn center">"This build has no Trakt Client ID. Add it to .env and rebuild."</p>
        }
        .into_any(),
        Screen::SignIn => view! { <SignIn on_signed_in/> }.into_any(),
        Screen::Main => view! { <Main on_signed_out version/> }.into_any(),
    }
    }
}

// ---- sign in ---------------------------------------------------------------

/// Trakt device flow: show a code, the user approves it on trakt in the
/// browser, and we poll until they have.
#[component]
fn SignIn(on_signed_in: Callback<()>) -> impl IntoView {
    let code = RwSignal::new(None::<DeviceCode>);
    let message = RwSignal::new(None::<String>);

    let start = move |_| {
        message.set(None);
        spawn_local(async move {
            let dc = match api::call::<DeviceCode>("sign_in_start", ()).await {
                Ok(dc) => dc,
                Err(e) => return message.set(Some(e)),
            };
            // Show the code first; the user opens Trakt from the button so the
            // browser doesn't cover the code before they've seen it.
            code.set(Some(dc.clone()));

            #[derive(Serialize)]
            #[serde(rename_all = "camelCase")]
            struct Args<'a> {
                device_code: &'a str,
            }
            // Wall-clock time, because Android pauses timers while the app is
            // in the background.
            let started = js_sys::Date::now();
            let expires_ms = f64::from(dc.expires_in) * 1000.0;
            let mut interval_ms = f64::from(dc.interval.max(1)) * 1000.0;
            let mut last_poll = started;
            let mut was_hidden = false;
            let outcome = loop {
                TimeoutFuture::new(1000).await;
                let now = js_sys::Date::now();
                if now - started >= expires_ms {
                    break "The code expired. Try again.".to_string();
                }
                // Android blocks network access for apps in the background, so
                // only poll while visible: on schedule, or right away when the
                // user comes back from approving in the browser.
                let hidden = api::page_hidden();
                let came_back = was_hidden && !hidden;
                was_hidden = hidden;
                if hidden || (now - last_poll < interval_ms && !came_back) {
                    continue;
                }
                last_poll = now;
                let args = Args {
                    device_code: &dc.device_code,
                };
                match api::call::<String>("sign_in_poll", args).await.as_deref() {
                    Ok("signed_in") => return on_signed_in.run(()),
                    Ok("pending") => message.set(None),
                    Ok("slow_down") => interval_ms += 5000.0,
                    Ok("denied") => break "Sign-in was declined on Trakt.".into(),
                    Ok(_) => break "The code expired. Try again.".into(),
                    // No network for a moment (e.g. just back from the
                    // background). Keep trying until the code expires.
                    Err(_) => message.set(Some("Can't reach Trakt, retrying…".into())),
                }
            };
            code.set(None);
            message.set(Some(outcome));
        });
    };

    view! {
        <main class="screen signin">
            <img class="brand-logo" src="logo.png" alt="" width="128" height="128"/>
            <h1 class="brand">"Nextep"</h1>
            {move || match code.get() {
                None => view! {
                    <p class="hint">
                        "Sign in with Trakt to see what to watch next. Anything Stremio scrobbles to Trakt shows up here too."
                    </p>
                    <button class="primary" on:click=start>"Sign in with Trakt"</button>
                }
                .into_any(),
                Some(dc) => {
                    let url = dc.verification_url.clone();
                    let user_code = dc.user_code.clone();
                    view! {
                        <p class="hint">"Your code:"</p>
                        <p class="user-code">{dc.user_code}</p>
                        <button
                            class="primary"
                            on:click=move |_| {
                                // Copy inside the tap so the clipboard allows it.
                                api::copy_to_clipboard(&user_code);
                                let url = url.clone();
                                spawn_local(async move { api::open_link(&url).await });
                            }
                        >
                            "Copy code & open Trakt"
                        </button>
                        <p class="hint small">
                            "Paste the code on Trakt and approve, then come back here. "
                            "Nextep continues on its own."
                        </p>
                    }
                    .into_any()
                }
            }}
            {move || message.get().map(|m| view! { <p class="warn">{m}</p> })}
        </main>
    }
}

// ---- main screen -----------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Progress,
    Calendar,
    Discover,
    Library,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Progress, Tab::Calendar, Tab::Discover, Tab::Library];

    fn label(self) -> &'static str {
        match self {
            Tab::Progress => "Up next",
            Tab::Calendar => "Calendar",
            Tab::Discover => "Discover",
            Tab::Library => "Library",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Tab::Progress => "tv",
            Tab::Calendar => "calendar",
            Tab::Discover => "compass",
            Tab::Library => "library",
        }
    }
}

#[component]
fn Main(on_signed_out: Callback<()>, version: RwSignal<String>) -> impl IntoView {
    let tab = RwSignal::new(Tab::Progress);
    let overlays = RwSignal::new(Vec::<Overlay>::new());
    let sheets = StoredValue::new(Vec::<RwSignal<bool>>::new());
    let sort = api::load_pref("sort").unwrap_or_else(|| "recently_watched".into());
    let nav = Nav {
        overlays,
        changed: RwSignal::new(0),
        refresh: RwSignal::new(0),
        sort: RwSignal::new(sort),
        media: RwSignal::new(match api::load_pref("media").as_deref() {
            Some("movies") => Media::Movies,
            _ => Media::Shows,
        }),
        version,
        tab,
        on_signed_out,
        preview: StoredValue::new(None),
        sheets,
        toast: RwSignal::new(None),
    };
    provide_context(nav);
    // Coming back to the app (e.g. from Stremio) refreshes the current tab.
    let _ = window_event_listener_untyped("visibilitychange", move |_| {
        if !api::page_hidden() {
            nav.data_changed();
        }
    });
    // Android's back gesture (and the on-screen back buttons) pop the history
    // entry pushed when an overlay or a bottom sheet opened. Sheets go first.
    let _ = window_event_listener_untyped("popstate", move |_| {
        if let Some(open) = sheets.with_value(|s| s.last().copied()) {
            sheets.update_value(|s| {
                s.pop();
            });
            // The sheet's page may already be gone.
            let _ = open.try_set(false);
            return;
        }
        overlays.update(|o| {
            o.pop();
        })
    });

    // Once per launch: is there a newer release on GitHub? With automatic
    // updates on (and Android 12+ letting Nextep update itself), it's
    // downloaded now and installed once the app is left.
    let update = RwSignal::new(None::<api::Release>);
    let update_note = RwSignal::new(None::<String>);
    let updating = RwSignal::new(false);
    spawn_local(async move {
        let Ok(Some(release)) = api::call::<Option<api::Release>>("check_update", ()).await else {
            return;
        };
        let apk_url = release.apk_url.clone();
        update.set(Some(release));
        if let Some(url) = apk_url
            && api::auto_update()
            && api::update_status().await.silent
        {
            #[derive(serde::Serialize)]
            struct Args {
                url: String,
            }
            if api::call::<()>("install_when_left", Args { url })
                .await
                .is_ok()
            {
                update_note.set(Some("Installs when you leave Nextep.".into()));
            }
        }
    });
    // Updating now downloads inside the app and installs it.
    let update_banner = move || {
        update.get().map(|release| {
            let version = release.version.clone();
            let apk_url = release.apk_url.clone();
            let page_url = release.page_url.clone();
            let start = move |_| {
                let Some(url) = apk_url.clone() else {
                    // No APK attached: fall back to the release page.
                    let page = page_url.clone();
                    spawn_local(async move { api::open_link(&page).await });
                    return;
                };
                #[derive(serde::Serialize)]
                struct Args {
                    url: String,
                }
                updating.set(true);
                update_note.set(Some("Downloading…".into()));
                spawn_local(async move {
                    match api::call::<bool>("install_update", Args { url }).await {
                        Ok(true) => update_note.set(Some("Installing… Nextep will close and update.".into())),
                        Ok(false) => update_note.set(Some(
                            "Allow Nextep to install updates, then come back and tap Update again.".into(),
                        )),
                        Err(e) => update_note.set(Some(e)),
                    }
                    updating.set(false);
                });
            };
            view! {
                <div class="update">
                    <div class="update-text">
                        <span>{format!("Nextep {version} is available")}</span>
                        {move || update_note.get().map(|n| view! { <span class="hint small">{n}</span> })}
                    </div>
                    <button class="pill" on:click=start disabled=move || updating.get()>
                        {move || if updating.get() { "Updating…" } else { "Update" }}
                    </button>
                    <button
                        class="icon"
                        aria-label="Dismiss"
                        on:click=move |_| {
                            update.set(None);
                            spawn_local(api::cancel_auto_install());
                        }
                    >
                        <Icon name="close" size=18/>
                    </button>
                </div>
            }
        })
    };

    // Keyed by position and page so pages underneath keep their state (e.g.
    // search results) while a show is opened on top.
    let overlay_stack = move || overlays.get().into_iter().enumerate().collect::<Vec<_>>();
    let render_overlay = |(_, overlay): (usize, Overlay)| match overlay {
        Overlay::Search => view! { <SearchPage/> }.into_any(),
        Overlay::Show(show_id) => view! { <ShowPage show_id/> }.into_any(),
        Overlay::List(list_id) => view! { <ListPage list_id/> }.into_any(),
        Overlay::Settings => view! { <SettingsPage/> }.into_any(),
        Overlay::Profile => view! { <ProfilePage/> }.into_any(),
        Overlay::Movie(movie_id) => view! { <MoviePage movie_id/> }.into_any(),
    };

    view! {
        <main class="screen">
            <header class="top">
                <div class="top-title">
                    {move || {
                        (tab.get() == Tab::Progress)
                            .then(|| view! { <span class="eyebrow">{api::today_label()}</span> })
                    }}
                    <h1>{move || tab.get().label()}</h1>
                </div>
                <div class="header-actions">
                    <button class="icon" aria-label="Search" on:click=move |_| nav.open_search()>
                        <Icon name="search" size=20/>
                    </button>
                    <button class="icon" aria-label="Profile and settings" on:click=move |_| nav.open_profile()>
                        <Icon name="profile" size=20/>
                    </button>
                </div>
            </header>
            {update_banner}
            <section class="content">
                <PullToRefresh on_refresh=Callback::new(move |_| nav.refresh())>
                    {move || match tab.get() {
                        Tab::Progress => view! {
                            <div class="tab-body">
                                <MediaSwitch/>
                                {move || match nav.media.get() {
                                    Media::Shows => view! { <Progress/> }.into_any(),
                                    Media::Movies => view! { <MovieProgress/> }.into_any(),
                                }}
                            </div>
                        }
                        .into_any(),
                        Tab::Calendar => view! {
                            <div class="tab-body">
                                <Calendar/>
                            </div>
                        }
                        .into_any(),
                        // Discover puts its own Shows | Movies switch under the AI box.
                        Tab::Discover => view! {
                            <div class="tab-body">
                                <Discover/>
                            </div>
                        }
                        .into_any(),
                        Tab::Library => view! {
                            <div class="tab-body">
                                <MediaSwitch/>
                                {move || match nav.media.get() {
                                    Media::Shows => view! { <Library/> }.into_any(),
                                    Media::Movies => view! {
                                        <MovieLibrary/>
                                        <LibraryFooter/>
                                    }
                                    .into_any(),
                                }}
                            </div>
                        }
                        .into_any(),
                    }}
                </PullToRefresh>
            </section>
            <nav class="tabs" aria-label="Main">
                {Tab::ALL
                    .into_iter()
                    .map(|t| {
                        view! {
                            <button
                                class:active=move || tab.get() == t
                                aria-current=move || (tab.get() == t).then_some("page")
                                on:click=move |_| tab.set(t)
                            >
                                <span class="tab-icon">
                                    <Icon name=t.icon() size=22/>
                                </span>
                                {t.label()}
                            </button>
                        }
                    })
                    .collect_view()}
            </nav>
            <For each=overlay_stack key=|entry| *entry children=render_overlay/>
            <ToastBar/>
        </main>
    }
}

#[component]
fn ToastBar() -> impl IntoView {
    let nav = nav();
    move || {
        nav.toast.get().map(|t| {
            view! {
                <div class="toast" class:over-page=move || !nav.overlays.get().is_empty() role="status">
                    <span class="toast-text">{t.text}</span>
                    {t.undo
                        .map(|undo| {
                            view! {
                                <button class="toast-undo" on:click=move |_| undo.run(())>
                                    "Undo"
                                </button>
                            }
                        })}
                </div>
            }
        })
    }
}

/// Back button for pages over the tabs. Once the page scrolls, it sits in a
/// solid bar with the page's title.
#[component]
pub fn PageBar(#[prop(into)] title: Signal<String>, scrolled: RwSignal<bool>) -> impl IntoView {
    let nav = nav();
    view! {
        <div class="page-bar" class:solid=move || scrolled.get()>
            <button class="back" aria-label="Back" on:click=move |_| nav.close()>
                <Icon name="back" size=20/>
            </button>
            <span class="page-bar-title">{move || title.get()}</span>
        </div>
    }
}

/// An `on:scroll` handler for a page: sets `scrolled` once it has moved past
/// `threshold` pixels, for `PageBar`.
pub fn on_page_scroll(
    scrolled: RwSignal<bool>,
    threshold: f64,
) -> impl Fn(leptos::ev::Event) + Copy {
    move |ev: leptos::ev::Event| {
        let top = ev
            .target()
            .and_then(|t| js_sys::Reflect::get(&t.into(), &"scrollTop".into()).ok())
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let past = top > threshold;
        if scrolled.get_untracked() != past {
            scrolled.set(past);
        }
    }
}

/// Poster thumbnail, or a blank tile while there is none.
#[component]
pub fn Poster(src: Option<String>, #[prop(optional)] class: &'static str) -> impl IntoView {
    let class = if class.is_empty() { "poster" } else { class };
    match src {
        Some(src) => view! { <img class=class src=src loading="lazy" alt=""/> }.into_any(),
        None => view! { <div class=format!("{class} blank")></div> }.into_any(),
    }
}

/// A show or movie page before its details arrive: the tapped poster,
/// blurred, behind the title.
#[component]
pub fn PagePreview(preview: Option<Preview>) -> impl IntoView {
    let (title, poster) = preview.map(|p| (p.title, p.poster)).unwrap_or_default();
    view! {
        <div class="hero">
            {poster.map(|src| view! { <img class="hero-img blur" src=src alt=""/> })}
            <div class="hero-fade"></div>
        </div>
        <div class="details">
            <h1 class="show-title">{title}</h1>
            <div class="skel skel-line short" style="margin-top: 14px"></div>
            <div class="skel" style="height: 46px; margin-top: 18px; border-radius: 14px"></div>
            <div class="skel skel-line" style="margin-top: 22px"></div>
            <div class="skel skel-line" style="margin-top: 10px"></div>
        </div>
    }
}

/// "Shows | Movies" switch at the top of Progress and Library.
#[component]
pub fn MediaSwitch() -> impl IntoView {
    let nav = nav();
    let pick = move |media: Media| {
        api::save_pref(
            "media",
            match media {
                Media::Shows => "shows",
                Media::Movies => "movies",
            },
        );
        nav.media.set(media);
    };
    view! {
        <div class="segmented media-switch">
            <button class:active=move || nav.media.get() == Media::Shows on:click=move |_| pick(Media::Shows)>
                "Shows"
            </button>
            <button class:active=move || nav.media.get() == Media::Movies on:click=move |_| pick(Media::Movies)>
                "Movies"
            </button>
        </div>
    }
}
