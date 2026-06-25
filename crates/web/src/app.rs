//! Top-level application component.

use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;
use web_sys::HtmlInputElement;

use workout_core::convert::ConversionReport;
use workout_core::workout::write::write_workout;
use workout_core::workout::Workout;

use crate::components::{
    load_profile, CreateWorkout, ProfileForm, ResultsTable, WorkoutProfile,
};
use crate::integration::{fit_now, read_file_bytes, run_pipeline, trigger_download};

/// Outcome of a successful conversion, kept in app state.
#[derive(Clone)]
struct Conversion {
    original: Workout,
    report: ConversionReport,
}

/// Which top-level view the user is in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Convert,
    Create,
}

/// Derive a download filename from the (optional) original workout name.
fn download_name(original: &Workout) -> String {
    let base = original
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("workout");
    // Keep it filesystem-friendly.
    let sanitized: String = base
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    format!("{sanitized}-hr.fit")
}

#[component]
pub fn App() -> impl IntoView {
    let profile = RwSignal::new(load_profile());
    let mode = RwSignal::new(Mode::Convert);

    view! {
        <main>
            <header>
                <h1>"Workout power ↔ HR"</h1>
                <p class="subtitle">
                    "Convert power-targeted workouts to heart-rate targets, or build new "
                    "structured workouts from scratch — all in the browser, nothing uploaded."
                </p>
            </header>

            <ProfileForm profile=profile />

            <nav class="tabs" role="tablist">
                <button
                    role="tab"
                    class:active=move || mode.get() == Mode::Convert
                    on:click=move |_| mode.set(Mode::Convert)
                >
                    "Convert"
                </button>
                <button
                    role="tab"
                    class:active=move || mode.get() == Mode::Create
                    on:click=move |_| mode.set(Mode::Create)
                >
                    "Create"
                </button>
            </nav>

            {move || match mode.get() {
                Mode::Convert => view! { <ConvertView profile=profile /> }.into_any(),
                Mode::Create => view! { <CreateWorkout profile=profile /> }.into_any(),
            }}
        </main>
    }
}

#[component]
fn ConvertView(profile: RwSignal<workout_core::athlete::AthleteProfile>) -> impl IntoView {
    let conversion = RwSignal::new(None::<Conversion>);
    let error = RwSignal::new(None::<String>);

    let on_file_change = move |ev: leptos::ev::Event| {
        error.set(None);

        let target: HtmlInputElement = ev.target().unwrap().unchecked_into();
        let Some(files) = target.files() else {
            return;
        };
        let Some(file) = files.get(0) else {
            return;
        };

        // Validate the profile before doing any work.
        let prof = profile.get();
        if let Err(e) = prof.validate() {
            error.set(Some(format!("Fix the athlete profile first: {e}")));
            return;
        }

        spawn_local(async move {
            match read_file_bytes(file).await {
                Ok(bytes) => match run_pipeline(&bytes, &prof) {
                    Ok((original, report)) => {
                        conversion.set(Some(Conversion { original, report }));
                    }
                    Err(e) => {
                        conversion.set(None);
                        error.set(Some(e));
                    }
                },
                Err(e) => {
                    conversion.set(None);
                    error.set(Some(e));
                }
            }
        });
    };

    let on_download = move |_| {
        let Some(conv) = conversion.get() else {
            return;
        };
        match write_workout(&conv.report.workout, fit_now()) {
            Ok(bytes) => {
                let name = download_name(&conv.original);
                if let Err(e) = trigger_download(&name, &bytes) {
                    error.set(Some(format!("Download failed: {e}")));
                }
            }
            Err(e) => error.set(Some(format!("Could not encode FIT file: {e}"))),
        }
    };

    view! {
        <section class="upload">
            <h2>"Workout file"</h2>
            <label class="file-label">
                <span>"Choose a .fit or .zwo workout"</span>
                <input type="file" accept=".fit,.zwo" on:change=on_file_change />
            </label>
        </section>

        {move || {
            error.get().map(|msg| view! { <p class="error banner" role="alert">{msg}</p> })
        }}

        {move || {
            conversion
                .get()
                .map(|conv| {
                    let ftp_w = profile.get().ftp_w;
                    view! {
                        <WorkoutProfile
                            workout=conv.original.clone()
                            ftp_w=ftp_w
                        />
                        <ResultsTable
                            original=conv.original.clone()
                            report=conv.report.clone()
                        />
                        <div class="actions">
                            <button class="primary" on:click=on_download>
                                "Download converted .fit"
                            </button>
                        </div>
                    }
                })
        }}
    }
}
