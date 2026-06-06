//! Athlete profile form with localStorage persistence.

use leptos::prelude::*;
use web_sys::HtmlInputElement;

use gloo_storage::{LocalStorage, Storage};
use workout_core::athlete::AthleteProfile;

/// localStorage key under which the athlete profile is persisted.
const STORAGE_KEY: &str = "athlete_profile";

/// A sensible default profile used when nothing is stored yet.
pub fn default_profile() -> AthleteProfile {
    AthleteProfile {
        ftp_w: 250,
        fc_max: 190,
        fc_min: 50,
        lthr: 170,
        k_override: None,
    }
}

/// Load the persisted profile from localStorage, falling back to the default.
pub fn load_profile() -> AthleteProfile {
    LocalStorage::get(STORAGE_KEY).unwrap_or_else(|_| default_profile())
}

/// Read a `u16` from an input event's target value, returning `None` if blank
/// or unparsable.
fn input_u16(ev: &leptos::ev::Event) -> Option<u16> {
    let target: HtmlInputElement = event_target(ev);
    target.value().trim().parse().ok()
}

/// Read an optional `f64` from an input event: blank => `None` override.
fn input_opt_f64(ev: &leptos::ev::Event) -> Option<f64> {
    let target: HtmlInputElement = event_target(ev);
    let v = target.value();
    let v = v.trim();
    if v.is_empty() {
        None
    } else {
        v.parse().ok()
    }
}

/// Generic helper to get the typed event target.
fn event_target<T: wasm_bindgen::JsCast>(ev: &leptos::ev::Event) -> T {
    use wasm_bindgen::JsCast;
    ev.target().unwrap().unchecked_into::<T>()
}

/// The athlete profile form. Owns nothing; it reads and writes the shared
/// `profile` signal and persists every change to localStorage.
#[component]
pub fn ProfileForm(profile: RwSignal<AthleteProfile>) -> impl IntoView {
    // Persist to localStorage whenever the profile changes.
    Effect::new(move |_| {
        let p = profile.get();
        let _ = LocalStorage::set(STORAGE_KEY, p);
    });

    // Live validation message.
    let validation = move || match profile.get().validate() {
        Ok(()) => None,
        Err(e) => Some(e.to_string()),
    };

    let k_text = move || {
        profile
            .get()
            .k_override
            .map(|k| k.to_string())
            .unwrap_or_default()
    };

    view! {
        <form class="profile-form" on:submit=|ev| ev.prevent_default()>
            <fieldset>
                <legend>"Athlete profile"</legend>
                <div class="field-grid">
                    <label>
                        <span>"FTP (W)"</span>
                        <input
                            type="number"
                            min="1"
                            prop:value=move || profile.get().ftp_w.to_string()
                            on:input=move |ev| {
                                if let Some(v) = input_u16(&ev) {
                                    profile.update(|p| p.ftp_w = v);
                                }
                            }
                        />
                    </label>
                    <label>
                        <span>"FCmax (bpm)"</span>
                        <input
                            type="number"
                            min="1"
                            prop:value=move || profile.get().fc_max.to_string()
                            on:input=move |ev| {
                                if let Some(v) = input_u16(&ev) {
                                    profile.update(|p| p.fc_max = v);
                                }
                            }
                        />
                    </label>
                    <label>
                        <span>"FCmin (bpm)"</span>
                        <input
                            type="number"
                            min="1"
                            prop:value=move || profile.get().fc_min.to_string()
                            on:input=move |ev| {
                                if let Some(v) = input_u16(&ev) {
                                    profile.update(|p| p.fc_min = v);
                                }
                            }
                        />
                    </label>
                    <label>
                        <span>"LTHR (bpm)"</span>
                        <input
                            type="number"
                            min="1"
                            prop:value=move || profile.get().lthr.to_string()
                            on:input=move |ev| {
                                if let Some(v) = input_u16(&ev) {
                                    profile.update(|p| p.lthr = v);
                                }
                            }
                        />
                    </label>
                    <label>
                        <span>"k override (optional)"</span>
                        <input
                            type="number"
                            step="any"
                            placeholder="auto"
                            prop:value=k_text
                            on:input=move |ev| {
                                let k = input_opt_f64(&ev);
                                profile.update(|p| p.k_override = k);
                            }
                        />
                    </label>
                </div>
                {move || {
                    validation()
                        .map(|msg| view! { <p class="error" role="alert">{msg}</p> })
                }}
            </fieldset>
        </form>
    }
}
