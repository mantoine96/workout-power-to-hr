//! Entry point for the `workout-web` client-side Leptos app.

mod app;
mod components;
mod integration;

use app::App;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}
