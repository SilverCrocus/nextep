//! Bottom sheets: choices slide up from the bottom over a dimmed page, in
//! place of the WebView's own pickers and of panels that open inline. A sheet
//! takes Android's back gesture before the page underneath does.

use leptos::prelude::*;

use crate::app::nav;
use crate::icons::Icon;

#[component]
pub fn BottomSheet(
    open: RwSignal<bool>,
    #[prop(into)] title: Signal<String>,
    children: ChildrenFn,
) -> impl IntoView {
    let nav = nav();
    // Opening adds a history entry, so the back gesture closes the sheet.
    Effect::new(move |was_open: Option<bool>| {
        let is_open = open.get();
        if is_open && was_open != Some(true) {
            nav.sheet_opened(open);
        }
        is_open
    });
    let close = move || nav.close_sheet(open);
    view! {
        <Show when=move || open.get()>
            <div class="bs-root">
                <button class="bs-scrim" aria-label="Close" on:click=move |_| close()></button>
                <div class="bs" role="dialog" aria-label=move || title.get()>
                    <span class="bs-handle"></span>
                    <div class="bs-head">
                        <h2 class="bs-title">{move || title.get()}</h2>
                        <button class="icon bs-close" aria-label="Close" on:click=move |_| close()>
                            <Icon name="close" size=20/>
                        </button>
                    </div>
                    {children()}
                </div>
            </div>
        </Show>
    }
}

/// One choice in a sheet: optional icon (tinted by `tone`), label, a line
/// of description, and a tick when it's the current one.
#[component]
pub fn SheetOption(
    #[prop(into)] label: String,
    #[prop(optional, into)] desc: Option<String>,
    #[prop(optional)] icon: Option<&'static str>,
    /// "", "watching", "on-hold" or "dropped".
    #[prop(optional)]
    tone: &'static str,
    #[prop(into)] selected: Signal<bool>,
    on_pick: Callback<()>,
) -> impl IntoView {
    view! {
        <button
            class=format!("bs-option {tone}")
            class:selected=move || selected.get()
            aria-pressed=move || selected.get().to_string()
            on:click=move |_| on_pick.run(())
        >
            {icon.map(|name| view! { <span class="bs-icon"><Icon name size=20/></span> })}
            <span class="bs-text">
                <span class="bs-label">{label}</span>
                {desc.map(|d| view! { <span class="bs-desc">{d}</span> })}
            </span>
            <span class="bs-tick">{move || selected.get().then(|| view! { <Icon name="check" size=20/> })}</span>
        </button>
    }
}

/// A field that shows the current choice and opens a sheet of options,
/// for settings that used to be a `<select>`. Options are (value, label).
#[component]
pub fn SheetSelect(
    #[prop(into)] title: String,
    value: RwSignal<String>,
    #[prop(into)] options: Signal<Vec<(String, String)>>,
) -> impl IntoView {
    let nav = nav();
    let open = RwSignal::new(false);
    let current = move || {
        let v = value.get();
        options
            .with(|o| o.iter().find(|(val, _)| *val == v).map(|(_, l)| l.clone()))
            .unwrap_or(v)
    };
    view! {
        <button class="select-btn" type="button" on:click=move |_| open.set(true)>
            <span class="select-value">{current}</span>
            <Icon name="chevron-down" size=18/>
        </button>
        <BottomSheet open title=Signal::stored(title)>
            <div class="bs-options">
                {move || {
                    options
                        .get()
                        .into_iter()
                        .map(|(val, label)| {
                            let picked = val.clone();
                            view! {
                                <SheetOption
                                    label
                                    selected=Signal::derive(move || value.get() == val)
                                    on_pick=Callback::new(move |_| {
                                        value.set(picked.clone());
                                        nav.close_sheet(open);
                                    })
                                />
                            }
                        })
                        .collect_view()
                }}
            </div>
        </BottomSheet>
    }
}
