mod api;
mod app;
mod calendar;
mod discover;
mod icons;
mod library;
mod lists;
mod movies;
mod profile;
mod progress;
mod pull;
mod search;
mod settings;
mod sheet;
mod show;

use app::App;
use leptos::prelude::*;

fn main() {
    console_error_panic_hook::set_once();
    // Before the first paint, so the sign-in screen is themed too.
    api::apply_theme(&api::theme());
    mount_to_body(|| {
        view! {
            <App/>
        }
    })
}
