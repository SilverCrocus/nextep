//! The app's icons: one inline-SVG set on a 24px grid, 2px round strokes
//! (filled where the shape reads better filled). They take the text colour,
//! so a parent's `color` tints them.

use leptos::prelude::*;

#[component]
pub fn Icon(name: &'static str, #[prop(optional)] size: Option<u32>) -> impl IntoView {
    let size = size.unwrap_or(22);
    let filled = matches!(name, "play" | "pause" | "star" | "sparkle");
    let (fill, stroke) = if filled {
        ("currentColor", "none")
    } else {
        ("none", "currentColor")
    };
    let width = if name == "check" { "2.6" } else { "2" };
    view! {
        <svg
            class="ico"
            viewBox="0 0 24 24"
            width=size
            height=size
            fill=fill
            stroke=stroke
            stroke-width=width
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
        >
            {paths(name)}
        </svg>
    }
}

fn paths(name: &'static str) -> AnyView {
    match name {
        "check" => view! { <polyline points="20 6 9 17 4 12"></polyline> }.into_any(),
        "back" => view! {
            <line x1="19" y1="12" x2="5" y2="12"></line>
            <polyline points="12 19 5 12 12 5"></polyline>
        }
        .into_any(),
        "close" => view! {
            <line x1="18" y1="6" x2="6" y2="18"></line>
            <line x1="6" y1="6" x2="18" y2="18"></line>
        }
        .into_any(),
        "search" => view! {
            <circle cx="11" cy="11" r="7.5"></circle>
            <line x1="21" y1="21" x2="16.5" y2="16.5"></line>
        }
        .into_any(),
        "profile" => view! {
            <path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"></path>
            <circle cx="12" cy="7" r="4"></circle>
        }
        .into_any(),
        // Up next: a TV with its aerial and feet.
        "tv" => view! {
            <rect x="2" y="7" width="20" height="13" rx="3"></rect>
            <polyline points="16 2.5 12 7 8 2.5"></polyline>
            <line x1="7" y1="23" x2="8" y2="20"></line>
            <line x1="17" y1="23" x2="16" y2="20"></line>
        }
        .into_any(),
        "tv-new" => view! {
            <rect x="2" y="7" width="20" height="13" rx="3"></rect>
            <polyline points="16 2.5 12 7 8 2.5"></polyline>
            <line x1="12" y1="11" x2="12" y2="16"></line>
            <line x1="9.5" y1="13.5" x2="14.5" y2="13.5"></line>
        }
        .into_any(),
        "calendar" => view! {
            <rect x="3" y="4" width="18" height="18" rx="3"></rect>
            <line x1="16" y1="2" x2="16" y2="6"></line>
            <line x1="8" y1="2" x2="8" y2="6"></line>
            <line x1="3" y1="10" x2="21" y2="10"></line>
        }
        .into_any(),
        "compass" => view! {
            <circle cx="12" cy="12" r="9.5"></circle>
            <polygon points="15.8 8.2 13.8 13.8 8.2 15.8 10.2 10.2 15.8 8.2"></polygon>
        }
        .into_any(),
        "library" => view! {
            <path d="m16 6 4 14"></path>
            <path d="M12 6v14"></path>
            <path d="M8 8v12"></path>
            <path d="M4 4v16"></path>
        }
        .into_any(),
        "sort" => view! {
            <path d="m21 16-4 4-4-4"></path>
            <path d="M17 20V4"></path>
            <path d="m3 8 4-4 4 4"></path>
            <path d="M7 4v16"></path>
        }
        .into_any(),
        "list-plus" => view! {
            <path d="M11 12H3"></path>
            <path d="M16 6H3"></path>
            <path d="M16 18H3"></path>
            <path d="M18 9v6"></path>
            <path d="M21 12h-6"></path>
        }
        .into_any(),
        "chevron-down" => view! { <polyline points="6 9 12 15 18 9"></polyline> }.into_any(),
        "chevron-right" => view! { <polyline points="9 18 15 12 9 6"></polyline> }.into_any(),
        "plus" => view! {
            <line x1="12" y1="5" x2="12" y2="19"></line>
            <line x1="5" y1="12" x2="19" y2="12"></line>
        }
        .into_any(),
        "send" => view! {
            <line x1="5" y1="12" x2="19" y2="12"></line>
            <polyline points="12 5 19 12 12 19"></polyline>
        }
        .into_any(),
        "clock" => view! {
            <circle cx="12" cy="12" r="9.5"></circle>
            <polyline points="12 7 12 12 15.5 14"></polyline>
        }
        .into_any(),
        "hourglass" => view! {
            <path d="M5 22h14"></path>
            <path d="M5 2h14"></path>
            <path d="M17 22v-4.2a2 2 0 0 0-.6-1.4L12 12l-4.4 4.4a2 2 0 0 0-.6 1.4V22"></path>
            <path d="M7 2v4.2a2 2 0 0 0 .6 1.4L12 12l4.4-4.4a2 2 0 0 0 .6-1.4V2"></path>
        }
        .into_any(),
        "az" => view! {
            <path d="M3 16l3.5-9 3.5 9"></path>
            <line x1="4.3" y1="13" x2="8.7" y2="13"></line>
            <path d="M14 7h6l-6 9h6"></path>
        }
        .into_any(),
        "cloud" => view! {
            <path d="M17.5 19a4.5 4.5 0 1 0-1.3-8.8A6 6 0 1 0 6 16.9"></path>
            <polyline points="9 15 12 12 15 15"></polyline>
            <line x1="12" y1="12" x2="12" y2="21"></line>
        }
        .into_any(),
        "palette" => view! {
            <circle cx="13.5" cy="6.5" r="1.2"></circle>
            <circle cx="17.5" cy="10.5" r="1.2"></circle>
            <circle cx="8.5" cy="7.5" r="1.2"></circle>
            <circle cx="6.5" cy="12.5" r="1.2"></circle>
            <path d="M12 2a10 10 0 0 0 0 20c1.1 0 2-.9 2-2 0-.5-.2-1-.5-1.3-.3-.4-.5-.8-.5-1.3 0-1.1.9-2 2-2h2.3A5.7 5.7 0 0 0 22 9.7C22 5.4 17.5 2 12 2z"></path>
        }
        .into_any(),
        "play" => view! { <polygon points="7 4 20 12 7 20 7 4"></polygon> }.into_any(),
        "pause" => view! {
            <rect x="6" y="4.5" width="4" height="15" rx="1.2"></rect>
            <rect x="14" y="4.5" width="4" height="15" rx="1.2"></rect>
        }
        .into_any(),
        "star" => view! {
            <polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"></polygon>
        }
        .into_any(),
        "sparkle" => view! {
            <path d="M12 2.5l1.9 5.6 5.6 1.9-5.6 1.9L12 17.5l-1.9-5.6L4.5 10l5.6-1.9z"></path>
            <path d="M19 15l.8 2.2 2.2.8-2.2.8L19 21l-.8-2.2-2.2-.8 2.2-.8z"></path>
        }
        .into_any(),
        _ => ().into_any(),
    }
}

/// Match strength as four rising bars, like a TV's signal meter.
#[component]
pub fn MatchSignal(pct: u8) -> impl IntoView {
    let lit = match pct {
        90.. => 4,
        75..=89 => 3,
        50..=74 => 2,
        _ => 1,
    };
    view! {
        <span class="signal" role="img" aria-label=format!("{pct}% match")>
            {(1..=4)
                .map(|i| view! { <span class="signal-bar" class:lit=i <= lit></span> })
                .collect_view()}
        </span>
    }
}
