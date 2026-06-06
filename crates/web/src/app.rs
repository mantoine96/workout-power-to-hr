//! Top-level application component. Implemented by the UI sub-agent.

use leptos::prelude::*;

#[component]
pub fn App() -> impl IntoView {
    view! {
        <main>
            <h1>"Workout power → HR"</h1>
        </main>
    }
}
