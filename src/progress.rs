//! Up next: the next episode on Screen Pal's TV, then new episodes, what's
//! coming, and everything else being watched.

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Serialize;

use crate::api::{self, Item, ProgressView};
use crate::app::{Poster, Preview, Tab, nav};
use crate::icons::Icon;
use crate::sheet::{BottomSheet, SheetOption};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    New,
    Watching,
}

/// Show id, episode id, the button's "marking" flag (cleared again if Trakt
/// refuses), and the episode's code for the undo message.
type Mark = (Option<u64>, u64, RwSignal<bool>, String);

/// Sort options: value, short label, label, description, icon.
const SORTS: [(&str, &str, &str, &str, &str); 4] = [
    (
        "recently_watched",
        "Recent",
        "Recently watched",
        "What you watched last comes first",
        "clock",
    ),
    (
        "newest_episode",
        "Newest",
        "Newest episode",
        "Latest air date first",
        "tv-new",
    ),
    (
        "episodes_left",
        "Fewest left",
        "Fewest left",
        "Closest to caught up first",
        "hourglass",
    ),
    ("title", "A–Z", "Title", "A to Z", "az"),
];

fn sort_label(value: &str) -> &'static str {
    SORTS
        .iter()
        .find(|s| s.0 == value)
        .map(|s| s.1)
        .unwrap_or("Recent")
}

#[component]
pub fn Progress() -> impl IntoView {
    let nav = nav();
    let data = RwSignal::new(None::<ProgressView>);
    let error = RwSignal::new(None::<String>);
    let loading = RwSignal::new(false);
    let sort_open = RwSignal::new(false);

    let load = move |force: bool| {
        #[derive(Serialize)]
        struct Args {
            sort: String,
            force: bool,
            cached: bool,
        }
        let args = move |cached| Args {
            sort: nav.sort.get_untracked(),
            force,
            cached,
        };
        loading.set(true);
        error.set(None);
        spawn_local(async move {
            // Show the last saved list instantly, then replace it with fresh data.
            if data.get_untracked().is_none()
                && let Ok(v) = api::call::<ProgressView>("progress", args(true)).await
            {
                data.set(Some(v));
            }
            let result = api::call::<ProgressView>("progress", args(false)).await;
            loading.set(false);
            match result {
                Ok(v) => data.set(Some(v)),
                Err(e) => nav.report(e, error),
            }
        });
    };
    // Reload whenever something changed elsewhere (e.g. on the show page)...
    Effect::new(move |_| {
        nav.changed.track();
        load(false);
    });
    // ...and from Trakt, skipping caches, on pull-to-refresh.
    Effect::new(move |first_run: Option<()>| {
        nav.refresh.track();
        if first_run.is_some() {
            load(true);
        }
    });

    let on_mark = Callback::new(move |(show_id, episode_id, marking, code): Mark| {
        spawn_local(async move {
            match api::mark_watched(show_id, episode_id).await {
                Ok(()) => {
                    nav.data_changed();
                    nav.marked_watched(code, show_id, episode_id, None);
                }
                Err(e) => {
                    marking.set(false);
                    nav.report(e, error);
                }
            }
        });
    });
    let pick_sort = move |value: &'static str| {
        api::save_pref("sort", value);
        nav.sort.set(value.to_string());
        load(false);
        nav.close_sheet(sort_open);
    };

    view! {
        {move || {
            (loading.get() && data.with(Option::is_some))
                .then(|| view! { <span class="updating" role="status">"Updating…"</span> })
        }}
        {move || error.get().map(|e| view! { <p class="warn">{e}</p> })}
        {move || match data.get() {
            None => view! { <UpNextSkeleton/> }.into_any(),
            Some(v) if v.new_episodes.is_empty() && v.watching.is_empty() => {
                view! { <CaughtUp upcoming=v.upcoming/> }.into_any()
            }
            Some(v) => {
                let mut new = v.new_episodes;
                let mut watching = v.watching;
                // The single next thing to watch goes on the TV.
                let hero = if new.is_empty() { watching.remove(0) } else { new.remove(0) };
                let watching_count = watching.len();
                view! {
                    <UpNextCard item=hero on_mark/>
                    <Section title="New this week" kind=Kind::New items=new on_mark/>
                    <Coming items=v.upcoming/>
                    {(!watching.is_empty())
                        .then(|| {
                            view! {
                                <div class="section-row">
                                    <h2 class="section">"Watching" <span class="count">{watching_count}</span></h2>
                                    <button class="sort-chip" aria-label="Sort Watching" on:click=move |_| sort_open.set(true)>
                                        <Icon name="sort" size=15/>
                                        {move || sort_label(&nav.sort.get())}
                                    </button>
                                </div>
                                <ul class="list">
                                    {watching
                                        .into_iter()
                                        .map(|item| view! { <Row item kind=Kind::Watching on_mark/> })
                                        .collect_view()}
                                </ul>
                            }
                        })}
                }
                .into_any()
            }
        }}
        <BottomSheet open=sort_open title=Signal::stored("Sort Watching".to_string())>
            <div class="bs-options">
                {SORTS
                    .iter()
                    .map(|&(value, _, label, desc, icon)| {
                        view! {
                            <SheetOption
                                label
                                desc
                                icon
                                selected=Signal::derive(move || nav.sort.get() == value)
                                on_pick=Callback::new(move |_| pick_sort(value))
                            />
                        }
                    })
                    .collect_view()}
            </div>
        </BottomSheet>
    }
}

/// The next episode, playing on Screen Pal's TV.
#[component]
fn UpNextCard(item: Item, on_mark: Callback<Mark>) -> impl IntoView {
    let nav = nav();
    let ep = item.next_episode.clone();
    let code = ep.as_ref().map(|e| e.code()).unwrap_or_default();
    let ep_title = ep
        .as_ref()
        .and_then(|e| e.title.clone())
        .unwrap_or_else(|| "Next episode".into());
    let episode_id = ep.as_ref().and_then(|e| e.ids.trakt);
    let title = item.show.display_title();
    let left = item.aired.saturating_sub(item.completed);
    let line = format!("{title} · {left} left");
    let percent = (item.completed * 100).checked_div(item.aired).unwrap_or(0);
    let show_id = item.show.ids.trakt;
    let preview = Preview::new(&title, &item.poster);
    let art = item.backdrop.clone().or_else(|| item.poster.clone());
    let marking = RwSignal::new(false);
    let label = format!("Mark {title} {code} watched");
    let mark_code = code.clone();

    view! {
        <div class="tv" class:leaving=move || marking.get()>
            <img class="tv-pal" src="pal-peek.png" alt=""/>
            <div class="tv-bezel">
                <div class="tv-glass">
                    {art.map(|src| view! { <img class="tv-img" src=src alt=""/> })}
                    <div class="tv-shade"></div>
                    <div class="tv-glint"></div>
                    <button
                        class="tv-info"
                        on:click=move |_| {
                            if let Some(id) = show_id {
                                nav.open_show(id, preview.clone());
                            }
                        }
                    >
                        <span class="tv-line">
                            <span class="tv-code">{code}</span>
                            <span>{line}</span>
                        </span>
                        <span class="tv-title">{ep_title}</span>
                    </button>
                    {episode_id
                        .map(|id| {
                            view! {
                                <button
                                    class="tv-check"
                                    class:done=move || marking.get()
                                    aria-label=label
                                    disabled=move || marking.get()
                                    on:click=move |_| {
                                        marking.set(true);
                                        on_mark.run((show_id, id, marking, mark_code.clone()));
                                    }
                                >
                                    <Icon name="check" size=26/>
                                </button>
                            }
                        })}
                    <div class="tv-progress">
                        <div class="fill" style=format!("width: {percent}%")></div>
                    </div>
                </div>
                <span class="tv-power"></span>
            </div>
            <span class="tv-foot left"></span>
            <span class="tv-foot right"></span>
        </div>
    }
}

#[component]
fn Section(
    title: &'static str,
    kind: Kind,
    items: Vec<Item>,
    on_mark: Callback<Mark>,
) -> impl IntoView {
    if items.is_empty() {
        return ().into_any();
    }
    view! {
        <h2 class="section">{title} <span class="count">{items.len()}</span></h2>
        <ul class="list">
            {items.into_iter().map(|item| view! { <Row item kind on_mark/> }).collect_view()}
        </ul>
    }
    .into_any()
}

#[component]
fn Row(item: Item, kind: Kind, on_mark: Callback<Mark>) -> impl IntoView {
    let nav = nav();
    let ep = item.next_episode;
    let code = ep.as_ref().map(|e| e.code()).unwrap_or_default();
    let ep_title = ep
        .as_ref()
        .and_then(|e| e.title.clone())
        .unwrap_or_default();
    let episode_id = ep.as_ref().and_then(|e| e.ids.trakt);
    let first_aired = ep.as_ref().and_then(|e| e.first_aired.clone());

    let left = item.aired.saturating_sub(item.completed);
    let percent = (item.completed * 100).checked_div(item.aired).unwrap_or(0);
    let marking = RwSignal::new(false);
    let title = item.show.display_title();
    let show_id = item.show.ids.trakt;
    let preview = Preview::new(&title, &item.poster);
    let label = format!("Mark {title} {code} watched");
    let mark_code = code.clone();
    let open = move |_| {
        if let Some(id) = show_id {
            nav.open_show(id, preview.clone());
        }
    };
    let detail = match (kind, first_aired) {
        (Kind::New, Some(at)) => view! {
            <p class="meta">{format!("Aired {} · {left} left", api::short_date(&at))}</p>
        }
        .into_any(),
        _ => view! {
            <div class="meter">
                <div class="bar">
                    <div class="fill" style=format!("width: {percent}%")></div>
                </div>
                <span class="meta">{format!("{left} left")}</span>
            </div>
        }
        .into_any(),
    };

    view! {
        <li class="row" class:leaving=move || marking.get()>
            <div class="tap" on:click=open>
                <Poster src=item.poster class="thumb"/>
                <div class="info">
                    <p class="show">{title}</p>
                    <p class="episode">
                        <span class="ep-code">{code}</span>
                        " "
                        {ep_title}
                    </p>
                    {detail}
                </div>
            </div>
            {episode_id
                .map(|id| {
                    view! {
                        <button
                            class="check"
                            class:done=move || marking.get()
                            aria-label=label
                            disabled=move || marking.get()
                            on:click=move |_| {
                                marking.set(true);
                                on_mark.run((show_id, id, marking, mark_code.clone()));
                            }
                        >
                            <Icon name="check" size=20/>
                        </button>
                    }
                })}
        </li>
    }
}

/// Episodes airing soon for shows you're caught up on, with a countdown.
#[component]
fn Coming(items: Vec<Item>) -> impl IntoView {
    if items.is_empty() {
        return ().into_any();
    }
    view! {
        <h2 class="section">"Coming up"</h2>
        <div class="coming">
            {items.into_iter().map(|item| view! { <ComingCard item/> }).collect_view()}
        </div>
    }
    .into_any()
}

#[component]
fn ComingCard(item: Item) -> impl IntoView {
    let nav = nav();
    let ep = item.next_episode;
    let code = ep.as_ref().map(|e| e.code()).unwrap_or_default();
    let at = ep.as_ref().and_then(|e| e.first_aired.clone());
    let when = match &at {
        Some(at) => format!("{code} · {}", api::short_date(at)),
        None => format!("{code} · date TBA"),
    };
    let (big, small) = match at.as_deref() {
        Some(at) => match api::days_until(at) {
            ..=0 => ("Today".to_string(), api::short_time(at)),
            1 => ("1".to_string(), "day to go".to_string()),
            n => (n.to_string(), "days to go".to_string()),
        },
        None => ("TBA".to_string(), "no date yet".to_string()),
    };
    let title = item.show.display_title();
    let show_id = item.show.ids.trakt;
    let preview = Preview::new(&title, &item.poster);
    view! {
        <button
            class="up-card"
            on:click=move |_| {
                if let Some(id) = show_id {
                    nav.open_show(id, preview.clone());
                }
            }
        >
            <span class="up-main">
                <Poster src=item.poster class="thumb"/>
                <span class="up-text">
                    <span class="up-title">{title}</span>
                    <span class="up-when">{when}</span>
                </span>
            </span>
            <span class="up-count">
                <b>{big}</b>
                <span>{small}</span>
            </span>
        </button>
    }
}

/// Nothing to watch: Screen Pal's TV says so, and what airs next.
#[component]
fn CaughtUp(upcoming: Vec<Item>) -> impl IntoView {
    let nav = nav();
    let next = upcoming.first().and_then(|i| {
        let ep = i.next_episode.as_ref()?;
        Some((ep.code(), i.show.display_title(), ep.first_aired.clone()))
    });
    let text = match next {
        Some((code, title, Some(at))) => {
            let when = match api::days_until(&at) {
                ..=0 => "today".to_string(),
                1 => "tomorrow".to_string(),
                _ => format!("on {}", api::short_date(&at)),
            };
            format!(
                "Every show you're watching is up to date. Next up is {code} of {title}, {when}."
            )
        }
        Some((code, title, None)) => {
            format!("Every show you're watching is up to date. {title} {code} has no air date yet.")
        }
        None => "Every show you're watching is up to date.".to_string(),
    };
    view! {
        <div class="caught-up">
            <div class="tv">
                <img class="tv-pal" src="pal-peek.png" alt=""/>
                <div class="tv-bezel" role="img" aria-label="Screen Pal holding a TV that reads All caught up">
                    <div class="tv-glass">
                        <div class="tv-glint"></div>
                        <span class="tv-screen-text">"ALL CAUGHT UP"</span>
                    </div>
                    <span class="tv-power"></span>
                </div>
                <span class="tv-foot left"></span>
                <span class="tv-foot right"></span>
            </div>
            <h2>"Nothing left to watch"</h2>
            <p>{text}</p>
            <button class="pill solid" on:click=move |_| nav.tab.set(Tab::Discover)>
                <Icon name="compass" size=18/>
                "Find something new"
            </button>
        </div>
        <Coming items=upcoming/>
    }
}

#[component]
fn UpNextSkeleton() -> impl IntoView {
    view! {
        <div class="skel skel-tv" aria-hidden="true"></div>
        <div class="skel skel-line" style="width: 40%; height: 16px; margin-top: 30px" aria-hidden="true"></div>
        {(0..3)
            .map(|_| {
                view! {
                    <div class="skel-row" aria-hidden="true">
                        <div class="skel skel-thumb"></div>
                        <div class="skel-lines">
                            <div class="skel skel-line"></div>
                            <div class="skel skel-line short"></div>
                        </div>
                    </div>
                }
            })
            .collect_view()}
        <p class="hint small" role="status">"Loading your shows… The first load checks every show, so it can take a little while."</p>
    }
}
