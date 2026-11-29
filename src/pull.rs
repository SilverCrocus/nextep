//! Pull down at the top of a screen to refresh it.

use leptos::prelude::*;
use wasm_bindgen::JsValue;

/// How far (after resistance) the list must be pulled to refresh.
const TRIGGER_PX: f64 = 70.0;
const MAX_PX: f64 = 110.0;

#[component]
pub fn PullToRefresh(on_refresh: Callback<()>, children: Children) -> impl IntoView {
    let start = StoredValue::new(None::<f64>);
    let pull = RwSignal::new(0.0_f64);
    let reset = move || {
        start.set_value(None);
        pull.set(0.0);
    };

    view! {
        <div
            on:touchstart=move |ev: leptos::ev::TouchEvent| {
                // Only a pull that starts with the page scrolled to the top,
                // and not inside a bottom sheet.
                let at_top = scroll_y() <= 0.0 && !in_sheet(ev.as_ref());
                start.set_value(if at_top { touch_y(ev.as_ref()) } else { None });
            }
            on:touchmove=move |ev: leptos::ev::TouchEvent| {
                if let (Some(from), Some(y)) = (start.get_value(), touch_y(ev.as_ref())) {
                    pull.set(((y - from) * 0.5).clamp(0.0, MAX_PX));
                }
            }
            on:touchend=move |_| {
                if pull.get_untracked() >= TRIGGER_PX {
                    on_refresh.run(());
                }
                reset();
            }
            on:touchcancel=move |_| reset()
        >
            // Screen Pal rises over the list as you pull, and wiggles once
            // letting go would refresh.
            <div
                class="ptr"
                class:ready=move || { pull.get() >= TRIGGER_PX }
                style=move || format!("height: {}px", pull.get())
                role="status"
                aria-label=move || {
                    if pull.get() >= TRIGGER_PX { "Release to refresh" } else if pull.get() > 0.0 { "Pull to refresh" } else { "" }
                }
            >
                <img
                    class="ptr-pal"
                    src="pal-peek.png"
                    alt=""
                    style=move || {
                        let t = (pull.get() / TRIGGER_PX).min(1.0);
                        format!("opacity: {t}; transform: translateY({}px)", (1.0 - t) * 40.0)
                    }
                />
            </div>
            {children()}
        </div>
    }
}

fn touch_y(ev: &JsValue) -> Option<f64> {
    let touches = js_sys::Reflect::get(ev, &"touches".into()).ok()?;
    let first = js_sys::Reflect::get(&touches, &0.into()).ok()?;
    js_sys::Reflect::get(&first, &"clientY".into())
        .ok()?
        .as_f64()
}

/// The touch started inside an open bottom sheet.
fn in_sheet(ev: &JsValue) -> bool {
    let Some(target) = js_sys::Reflect::get(ev, &"target".into()).ok() else {
        return false;
    };
    let Ok(closest) = js_sys::Reflect::get(&target, &"closest".into()) else {
        return false;
    };
    js_sys::Function::from(closest)
        .call1(&target, &".bs-root".into())
        .is_ok_and(|el| !el.is_null() && !el.is_undefined())
}

fn scroll_y() -> f64 {
    js_sys::Reflect::get(&js_sys::global(), &"scrollY".into())
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
}
