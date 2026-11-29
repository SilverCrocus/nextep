use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Serialize;

use crate::api::{self, EpisodeRow, Provider, SeasonRow, ShowDetails, ShowStatus};
use crate::app::{PageBar, PagePreview, nav, on_page_scroll};
use crate::icons::Icon;
use crate::lists::ListSheet;
use crate::sheet::{BottomSheet, SheetOption};

/// Episode id, the button's "marking" flag (cleared again if Trakt refuses),
/// and the episode's code for the undo message.
type Mark = (u64, RwSignal<bool>, String);

/// A watched episode to mark unwatched: its id, code and title.
type Unmark = (u64, String, String);

/// Full-screen show page over the tabs. Closed with the back button or
/// Android's back gesture.
#[component]
pub fn ShowPage(show_id: u64) -> impl IntoView {
    let nav = nav();
    let data = RwSignal::new(None::<ShowDetails>);
    let error = RwSignal::new(None::<String>);
    let open_season = RwSignal::new(None::<u32>);
    let scrolled = RwSignal::new(false);
    let preview = nav.show_preview(show_id);

    let show = move |d: ShowDetails| {
        // Start on the season of the next episode.
        if open_season.get_untracked().is_none() {
            open_season.set(d.next_episode.as_ref().map(|e| e.season));
        }
        data.set(Some(d));
    };
    // The copy saved last time first, so a page opened before appears at
    // once, then fresh details from Trakt.
    let load = move || {
        spawn_local(async move {
            if data.with_untracked(Option::is_none)
                && let Ok(d) = fetch(show_id, true).await
            {
                show(d);
            }
            match fetch(show_id, false).await {
                Ok(d) => show(d),
                Err(e) => nav.report(e, error),
            }
        });
    };
    load();

    let reload = Callback::new(move |_| load());
    let on_mark = Callback::new(move |(episode_id, marking, code): Mark| {
        spawn_local(async move {
            match api::mark_watched(Some(show_id), episode_id).await {
                Ok(()) => {
                    nav.data_changed();
                    load();
                    nav.marked_watched(code, Some(show_id), episode_id, Some(reload));
                }
                Err(e) => {
                    marking.set(false);
                    nav.report(e, error);
                }
            }
        });
    });

    // Every play of it comes off Trakt, so it's unwatched again.
    let on_unmark = Callback::new(move |(episode_id, code, _): Unmark| {
        spawn_local(async move {
            match api::unmark_watched(Some(show_id), episode_id, true).await {
                Ok(()) => {
                    nav.data_changed();
                    load();
                    nav.toast(format!("Marked {code} unwatched"), None);
                }
                Err(e) => nav.report(e, error),
            }
        });
    });

    let on_status = Callback::new(move |status: Option<ShowStatus>| {
        spawn_local(async move {
            match api::set_show_status(show_id, status).await {
                Ok(()) => {
                    data.update(|d| {
                        if let Some(d) = d {
                            d.status = status;
                        }
                    });
                    nav.data_changed();
                }
                Err(e) => nav.report(e, error),
            }
        });
    });

    let title = Signal::derive(move || {
        data.with(|d| d.as_ref().map(|d| d.show.display_title()))
            .or_else(|| preview.as_ref().map(|p| p.title.clone()))
            .unwrap_or_default()
    });
    let first_preview = nav.show_preview(show_id);

    view! {
        <div class="sheet" on:scroll=on_page_scroll(scrolled, 200.0)>
            <PageBar title scrolled/>
            {move || error.get().map(|e| view! { <p class="warn pad" style="margin-top: 64px">{e}</p> })}
            {move || match data.get() {
                None => view! { <PagePreview preview=first_preview.clone()/> }.into_any(),
                Some(d) => view! { <Details d on_mark on_unmark on_status open_season/> }.into_any(),
            }}
        </div>
    }
}

async fn fetch(show_id: u64, cached: bool) -> Result<ShowDetails, String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Args {
        show_id: u64,
        region: String,
        cached: bool,
    }
    let args = Args {
        show_id,
        region: api::region(),
        cached,
    };
    api::call("show_details", args).await
}

#[component]
fn Details(
    d: ShowDetails,
    on_mark: Callback<Mark>,
    on_unmark: Callback<Unmark>,
    on_status: Callback<Option<ShowStatus>>,
    open_season: RwSignal<Option<u32>>,
) -> impl IntoView {
    let show = d.show;
    let unmark_open = RwSignal::new(false);
    let unmark_target = RwSignal::new(None::<Unmark>);
    let ask_unmark = Callback::new(move |target: Unmark| {
        unmark_target.set(Some(target));
        unmark_open.set(true);
    });
    let title = show.display_title();
    let meta = [
        show.year.map(|y| y.to_string()),
        show.network.clone(),
        show.status.as_deref().map(capitalize),
        show.runtime.map(|r| format!("{r} min")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    let rating = show.rating.filter(|r| *r > 0.0).map(|r| format!("{r:.1}"));
    let hero = d.backdrop.clone().or_else(|| d.poster.clone());
    let status = d.status;
    // Labels only make sense once you've started a show; before that, offer
    // the watchlist instead.
    let started = d.completed > 0;
    let show_id = show.ids.trakt.unwrap_or_default();
    let status_open = RwSignal::new(false);
    let lists_open = RwSignal::new(false);
    let next_key = d.next_episode.as_ref().map(|e| (e.season, e.number));

    let status_hint = match status {
        Some(ShowStatus::OnHold) => {
            Some("On hold: hidden from Up next and Calendar until you watch it again.")
        }
        Some(ShowStatus::Dropped) => {
            Some("Dropped: hidden from Up next and Calendar until you watch it again.")
        }
        None => None,
    };
    let (dot, status_label) = match status {
        None => ("", "Watching"),
        Some(ShowStatus::OnHold) => ("on-hold", "On hold"),
        Some(ShowStatus::Dropped) => ("dropped", "Dropped"),
    };

    let next = d.next_episode.map(|ep| {
        let aired = ep.first_aired.as_deref().is_some_and(has_aired);
        let sub = if aired {
            show.runtime.map(|r| format!("{r} min")).unwrap_or_default()
        } else {
            ep.first_aired
                .as_deref()
                .map(|at| format!("Airs {}", api::short_date(at)))
                .unwrap_or_else(|| "Date to be announced".into())
        };
        let id = ep.ids.trakt;
        let marking = RwSignal::new(false);
        let label = format!("Mark {} watched", ep.code());
        let code = ep.code();
        view! {
            <div class="next-card">
                <div class="next-thumb">
                    {hero.clone().map(|src| view! { <img src=src alt=""/> })}
                    <div class="tv-glint"></div>
                </div>
                <div class="info">
                    <p class="next-label">{format!("NEXT · {}", ep.code())}</p>
                    <p class="next-title">{ep.title.clone().unwrap_or_else(|| "Next episode".into())}</p>
                    <p class="next-sub">{sub}</p>
                </div>
                {aired
                    .then_some(id)
                    .flatten()
                    .map(|id| {
                        view! {
                            <button
                                class="check"
                                class:done=move || marking.get()
                                aria-label=label
                                disabled=move || marking.get()
                                on:click=move |_| {
                                    marking.set(true);
                                    on_mark.run((id, marking, code.clone()));
                                }
                            >
                                <Icon name="check" size=22/>
                            </button>
                        }
                    })}
            </div>
        }
    });

    let overview = show.overview.clone().map(|o| {
        let long = o.chars().count() > 220;
        let expanded = RwSignal::new(false);
        view! {
            <p class="overview" class:clamped=move || long && !expanded.get()>{o}</p>
            {long
                .then(|| {
                    view! {
                        <button class="more" on:click=move |_| expanded.update(|e| *e = !*e)>
                            {move || if expanded.get() { "Less" } else { "More" }}
                        </button>
                    }
                })}
        }
    });

    view! {
        <div class="hero">
            {hero.clone().map(|src| view! { <img class="hero-img" src=src alt=""/> })}
            <div class="hero-fade"></div>
        </div>
        <div class="details">
            <h1 class="show-title">{title.clone()}</h1>
            <div class="meta-line">
                {rating
                    .map(|r| {
                        view! {
                            <span class="rating">
                                <Icon name="star" size=12/>
                                {r}
                            </span>
                        }
                    })}
                <span>{meta}</span>
            </div>

            <div class="action-row">
                {if started {
                    view! {
                        <button
                            class="action-btn"
                            aria-label=format!("Status: {status_label}. Change status")
                            on:click=move |_| status_open.set(true)
                        >
                            <span class=format!("status-dot {dot}")></span>
                            <span>{status_label}</span>
                            <span class="chev">
                                <Icon name="chevron-down" size=16/>
                            </span>
                        </button>
                    }
                        .into_any()
                } else {
                    view! { <WatchlistButton show_id=show_id on=d.on_watchlist/> }.into_any()
                }}
                <button class="action-btn" on:click=move |_| lists_open.set(true)>
                    <Icon name="list-plus" size=18/>
                    <span>"Add to list"</span>
                </button>
            </div>
            {status_hint.map(|h| view! { <p class="status-hint">{h}</p> })}

            {(d.aired > 0).then(|| view! { <EpisodeProgress seasons=d.seasons.clone() completed=d.completed aired=d.aired runtime=show.runtime/> })}
            {next}
            {overview}
            <WatchOn providers=d.streaming/>
            <Seasons seasons=d.seasons next_key on_mark ask_unmark open_season/>
        </div>
        <StatusSheet open=status_open title=title status on_status/>
        <ListSheet open=lists_open id=show_id/>
        <UnmarkSheet open=unmark_open target=unmark_target on_unmark/>
    }
}

/// "40 of 44 episodes", time left, and a bar split by season.
#[component]
fn EpisodeProgress(
    seasons: Vec<SeasonRow>,
    completed: u32,
    aired: u32,
    runtime: Option<u32>,
) -> impl IntoView {
    let left = aired.saturating_sub(completed);
    let right = if left == 0 {
        "All caught up".to_string()
    } else {
        match runtime.filter(|r| *r > 0).map(|r| r * left) {
            Some(minutes) => format!("{left} left · {}", about(minutes)),
            None => format!("{left} left"),
        }
    };
    let segments: Vec<(u32, u32, u32)> = seasons
        .iter()
        .filter(|s| s.aired > 0)
        .map(|s| (s.number, s.aired, s.completed))
        .collect();
    let columns = if segments.is_empty() {
        "1fr".to_string()
    } else {
        segments
            .iter()
            .map(|(_, a, _)| format!("{a}fr"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let style = format!("grid-template-columns: {columns}");
    let bars = if segments.is_empty() {
        let p = (completed * 100).checked_div(aired).unwrap_or(0);
        vec![p]
    } else {
        segments
            .iter()
            .map(|(_, a, c)| (c * 100).checked_div(*a).unwrap_or(0))
            .collect()
    };
    let labels = (!segments.is_empty() && segments.len() <= 10).then(|| {
        view! {
            <div class="season-labels" style=style.clone() aria-hidden="true">
                {segments
                    .iter()
                    .map(|(n, _, _)| view! { <span>{if *n == 0 { "SP".to_string() } else { format!("S{n}") }}</span> })
                    .collect_view()}
            </div>
        }
    });
    view! {
        <div class="ep-progress">
            <div class="ep-progress-line">
                <b>{format!("{completed} of {aired} episodes")}</b>
                <span>{right}</span>
            </div>
            <div class="season-bar" style=style.clone() role="img" aria-label=format!("{completed} of {aired} episodes watched")>
                {bars
                    .into_iter()
                    .map(|p| {
                        view! { <span style=format!("background: linear-gradient(90deg, var(--coral) {p}%, var(--raised) {p}%)")></span> }
                    })
                    .collect_view()}
            </div>
            {labels}
        </div>
    }
}

/// "about 45 min", "about 3 h".
fn about(minutes: u32) -> String {
    if minutes < 60 {
        format!("about {minutes} min")
    } else {
        format!("about {} h", (minutes + 30) / 60)
    }
}

/// Where to watch: the first service, the rest behind "+N", so it stays on one line.
#[component]
pub fn WatchOn(providers: Vec<Provider>) -> impl IntoView {
    if providers.is_empty() {
        return ().into_any();
    }
    let all = RwSignal::new(false);
    let total = providers.len();
    view! {
        <div class="watch-on">
            <span class="watch-on-label">"Watch on"</span>
            {move || {
                let shown = if all.get() { total } else { total.min(1) };
                providers
                    .iter()
                    .take(shown)
                    .cloned()
                    .map(|p| {
                        view! {
                            <span class="provider">
                                {p.logo.map(|src| view! { <img src=src alt=""/> })}
                                {p.name}
                            </span>
                        }
                    })
                    .collect_view()
            }}
            {move || {
                (!all.get() && total > 1)
                    .then(|| {
                        view! {
                            <button
                                class="provider-more"
                                aria-label=format!("Show {} more services", total - 1)
                                on:click=move |_| all.set(true)
                            >
                                {format!("+{}", total - 1)}
                            </button>
                        }
                    })
            }}
            <p class="source-note">"Streaming data from JustWatch"</p>
        </div>
    }
    .into_any()
}

/// Season tabs, then the chosen season's episodes.
#[component]
fn Seasons(
    seasons: Vec<SeasonRow>,
    next_key: Option<(u32, u32)>,
    on_mark: Callback<Mark>,
    ask_unmark: Callback<Unmark>,
    open_season: RwSignal<Option<u32>>,
) -> impl IntoView {
    if seasons.is_empty() {
        return ().into_any();
    }
    // With no next episode, the latest season.
    let fallback = seasons.last().map(|s| s.number);
    let current = move || open_season.get().or(fallback);
    let tabs = seasons
        .iter()
        .map(|s| {
            let n = s.number;
            let done = s.aired > 0 && s.completed >= s.aired;
            let counts = format!("· {}/{}", s.completed, s.aired);
            let name = if n == 0 {
                "Specials".to_string()
            } else {
                format!("S{n}")
            };
            view! {
                <button
                    class="season-tab"
                    class:active=move || current() == Some(n)
                    aria-pressed=move || (current() == Some(n)).to_string()
                    on:click=move |_| open_season.set(Some(n))
                >
                    {name}
                    {move || {
                        if current() == Some(n) {
                            view! { <span>{counts.clone()}</span> }.into_any()
                        } else if done {
                            view! { <Icon name="check" size=13/> }.into_any()
                        } else {
                            ().into_any()
                        }
                    }}
                </button>
            }
        })
        .collect_view();
    view! {
        <h2 class="section">"Seasons"</h2>
        <div class="season-tabs">{tabs}</div>
        {move || {
            let n = current();
            seasons
                .iter()
                .find(|s| Some(s.number) == n)
                .map(|s| {
                    let number = s.number;
                    view! {
                        <ul class="episodes">
                            {s.episodes
                                .clone()
                                .into_iter()
                                .map(|episode| view! { <EpisodeView episode season=number next_key on_mark ask_unmark/> })
                                .collect_view()}
                        </ul>
                    }
                })
        }}
    }
    .into_any()
}

#[component]
fn EpisodeView(
    episode: EpisodeRow,
    season: u32,
    next_key: Option<(u32, u32)>,
    on_mark: Callback<Mark>,
    ask_unmark: Callback<Unmark>,
) -> impl IntoView {
    let aired = episode.first_aired.as_deref().is_some_and(has_aired);
    let is_next = next_key == Some((season, episode.number));
    let marking = RwSignal::new(false);
    let when = match (&episode.first_aired, aired) {
        (Some(at), true) => format!("Aired {}", api::short_date(at)),
        (Some(at), false) => format!("Airs {}", api::short_date(at)),
        (None, _) => "Date TBA".to_string(),
    };
    let sub = if is_next {
        format!("Up next · {when}")
    } else {
        when
    };
    let number = episode.number;
    let code = format!("S{season:02}E{number:02}");
    let title = episode.title.clone().unwrap_or_default();
    let right = match (episode.watched, aired, episode.trakt_id) {
        // Watched: tap to mark it unwatched (asks first, in a sheet).
        (true, _, Some(id)) => {
            let target = (id, code.clone(), title.clone());
            view! {
                <button
                    class="watched"
                    aria-label=format!("Episode {number} watched. Mark unwatched")
                    on:click=move |_| ask_unmark.run(target.clone())
                >
                    <Icon name="check" size=20/>
                </button>
            }
            .into_any()
        }
        (true, _, None) => view! {
            <span class="watched" role="img" aria-label="Watched">
                <Icon name="check" size=20/>
            </span>
        }
        .into_any(),
        (false, true, Some(id)) => view! {
            <button
                class="check small"
                class:done=move || marking.get()
                aria-label=format!("Mark episode {number} watched")
                disabled=move || marking.get()
                on:click=move |_| {
                    marking.set(true);
                    on_mark.run((id, marking, code.clone()));
                }
            >
                <Icon name="check" size=18/>
            </button>
        }
        .into_any(),
        _ => ().into_any(),
    };
    view! {
        <li class="ep" class:done=episode.watched class:next=is_next>
            <span class="ep-num">{format!("E{number:02}")}</span>
            <span class="ep-text">
                <span class="ep-title">{episode.title.unwrap_or_default()}</span>
                <span class="ep-sub">{sub}</span>
            </span>
            {right}
        </li>
    }
}

/// Asks before taking a watched episode off the history.
#[component]
fn UnmarkSheet(
    open: RwSignal<bool>,
    target: RwSignal<Option<Unmark>>,
    on_unmark: Callback<Unmark>,
) -> impl IntoView {
    let nav = nav();
    let title = Signal::derive(move || {
        target
            .get()
            .map(|(_, code, name)| {
                if name.is_empty() {
                    code
                } else {
                    format!("{code} · {name}")
                }
            })
            .unwrap_or_default()
    });
    view! {
        <BottomSheet open title>
            <div class="bs-options">
                <SheetOption
                    label="Mark unwatched"
                    desc="Takes it off your Trakt history"
                    icon="close"
                    tone="dropped"
                    selected=Signal::derive(|| false)
                    on_pick=Callback::new(move |_| {
                        nav.close_sheet(open);
                        if let Some(t) = target.get_untracked() {
                            on_unmark.run(t);
                        }
                    })
                />
            </div>
        </BottomSheet>
    }
}

/// Watching, On hold or Dropped.
#[component]
fn StatusSheet(
    open: RwSignal<bool>,
    title: String,
    status: Option<ShowStatus>,
    on_status: Callback<Option<ShowStatus>>,
) -> impl IntoView {
    let nav = nav();
    let options = [
        (
            None,
            "Watching",
            "Shows in Up next and Calendar",
            "play",
            "watching",
        ),
        (
            Some(ShowStatus::OnHold),
            "On hold",
            "Leaves Up next until you watch again",
            "pause",
            "on-hold",
        ),
        (
            Some(ShowStatus::Dropped),
            "Dropped",
            "Hidden from Up next and Calendar",
            "close",
            "dropped",
        ),
    ];
    view! {
        <BottomSheet open title=Signal::stored(format!("{title} is…"))>
            <div class="bs-options">
                {options
                    .into_iter()
                    .map(|(s, label, desc, icon, tone)| {
                        view! {
                            <SheetOption
                                label
                                desc
                                icon
                                tone
                                selected=Signal::derive(move || status == s)
                                on_pick=Callback::new(move |_| {
                                    // Close first: the page redraws when the
                                    // status is saved.
                                    nav.close_sheet(open);
                                    if status != s {
                                        on_status.run(s);
                                    }
                                })
                            />
                        }
                    })
                    .collect_view()}
            </div>
            <p class="bs-note">
                <Icon name="cloud" size=16/>
                "Saved on Trakt. Watching a new episode moves it back to Watching."
            </p>
        </BottomSheet>
    }
}

fn has_aired(iso: &str) -> bool {
    api::date(iso).get_time() <= js_sys::Date::now()
}

pub(crate) fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[component]
fn WatchlistButton(show_id: u64, on: bool) -> impl IntoView {
    let nav = nav();
    let on = RwSignal::new(on);
    let busy = RwSignal::new(false);
    let toggle = move |_| {
        let want = !on.get_untracked();
        busy.set(true);
        spawn_local(async move {
            if api::set_watchlist(show_id, want).await.is_ok() {
                on.set(want);
                nav.data_changed();
            }
            busy.set(false);
        });
    };
    view! {
        <button class="action-btn" class:on=move || on.get() disabled=move || busy.get() on:click=toggle>
            {move || {
                if on.get() {
                    view! {
                        <Icon name="check" size=18/>
                        <span>"On watchlist"</span>
                    }
                        .into_any()
                } else {
                    view! {
                        <Icon name="plus" size=18/>
                        <span>"Watchlist"</span>
                    }
                        .into_any()
                }
            }}
        </button>
    }
}
