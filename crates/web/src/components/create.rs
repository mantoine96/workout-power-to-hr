//! Create-a-workout view.
//!
//! Wraps the shared `workout_core::build` API: a template picker with form
//! inputs for the most-touched knobs, plus a textarea for the generic JSON
//! spec the CLI also accepts. The preview reuses [`ResultsTable`] so users
//! see the same power → HR layout they'd see after a conversion.

use std::time::Duration as StdDuration;

use leptos::prelude::*;
use web_sys::{HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement};

use workout_core::athlete::AthleteProfile;
use workout_core::build::{
    compile_spec, ronnestad, sweet_spot, threshold,
    templates::{sweet_spot_defaults, threshold_defaults, vo2max_defaults},
    vo2max, IntervalParams, RonnestadParams, Spec, WarmupCooldown,
};
use workout_core::convert::convert_workout;
use workout_core::workout::write::write_workout;
use workout_core::workout::Workout;

use crate::components::ResultsTable;
use crate::integration::{fit_now, trigger_download};

/// Default JSON spec shown in the "Custom" pane.
const DEFAULT_CUSTOM_SPEC: &str = r#"{
  "name": "Custom 40/20",
  "sport": "cycling",
  "steps": [
    { "kind": "warmup",   "duration": "10min", "from": "50%", "to": "75%" },
    { "kind": "repeat",   "times": 4, "children": [
      { "kind": "steady", "duration": "40s", "power": "115%", "intensity": "interval" },
      { "kind": "steady", "duration": "20s", "power": "55%",  "intensity": "recovery" }
    ]},
    { "kind": "cooldown", "duration": "10min", "from": "60%", "to": "40%" }
  ]
}"#;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TemplateKind {
    Ronnestad,
    SweetSpot,
    Threshold,
    Vo2max,
    Custom,
}

impl TemplateKind {
    fn id(self) -> &'static str {
        match self {
            TemplateKind::Ronnestad => "ronnestad",
            TemplateKind::SweetSpot => "sweet_spot",
            TemplateKind::Threshold => "threshold",
            TemplateKind::Vo2max => "vo2max",
            TemplateKind::Custom => "custom",
        }
    }
    fn from_id(s: &str) -> Self {
        match s {
            "sweet_spot" => Self::SweetSpot,
            "threshold" => Self::Threshold,
            "vo2max" => Self::Vo2max,
            "custom" => Self::Custom,
            _ => Self::Ronnestad,
        }
    }
}

/// Parameters editable in the Rønnestad form.
#[derive(Clone, Copy)]
struct RonForm {
    sets: u32,
    reps: u32,
    on_s: u32,
    off_s: u32,
    on_pct: f32,
    off_pct: f32,
    set_rest_min: u32,
    warmup_min: u32,
    cooldown_min: u32,
}

impl Default for RonForm {
    fn default() -> Self {
        let d = RonnestadParams::default();
        Self {
            sets: d.sets,
            reps: d.reps,
            on_s: d.on_dur.as_secs() as u32,
            off_s: d.off_dur.as_secs() as u32,
            on_pct: d.on_pct,
            off_pct: d.off_pct,
            set_rest_min: (d.set_rest_dur.as_secs() / 60) as u32,
            warmup_min: (d.warmup_cooldown.warmup_dur.as_secs() / 60) as u32,
            cooldown_min: (d.warmup_cooldown.cooldown_dur.as_secs() / 60) as u32,
        }
    }
}

impl RonForm {
    fn to_params(self) -> RonnestadParams {
        let mut p = RonnestadParams::default();
        p.sets = self.sets;
        p.reps = self.reps;
        p.on_dur = StdDuration::from_secs(self.on_s.into());
        p.off_dur = StdDuration::from_secs(self.off_s.into());
        p.on_pct = self.on_pct;
        p.off_pct = self.off_pct;
        p.set_rest_dur = StdDuration::from_secs((self.set_rest_min * 60).into());
        p.warmup_cooldown = WarmupCooldown {
            warmup_dur: StdDuration::from_secs((self.warmup_min * 60).into()),
            cooldown_dur: StdDuration::from_secs((self.cooldown_min * 60).into()),
            ..p.warmup_cooldown
        };
        p
    }
}

/// Parameters editable in the sweet-spot / threshold / VO2max form.
#[derive(Clone, Copy)]
struct IntervalForm {
    reps: u32,
    interval_min: u32,
    low_pct: f32,
    high_pct: f32,
    rest_min: u32,
    warmup_min: u32,
    cooldown_min: u32,
}

impl IntervalForm {
    fn from_defaults(d: IntervalParams) -> Self {
        Self {
            reps: d.reps,
            interval_min: (d.interval_dur.as_secs() / 60) as u32,
            low_pct: d.interval_low_pct,
            high_pct: d.interval_high_pct,
            rest_min: (d.rest_dur.as_secs() / 60) as u32,
            warmup_min: (d.warmup_cooldown.warmup_dur.as_secs() / 60) as u32,
            cooldown_min: (d.warmup_cooldown.cooldown_dur.as_secs() / 60) as u32,
        }
    }
    fn to_params(self, base: IntervalParams) -> IntervalParams {
        let mut p = base;
        p.reps = self.reps;
        p.interval_dur = StdDuration::from_secs((self.interval_min * 60).into());
        p.interval_low_pct = self.low_pct;
        p.interval_high_pct = self.high_pct;
        p.rest_dur = StdDuration::from_secs((self.rest_min * 60).into());
        p.warmup_cooldown = WarmupCooldown {
            warmup_dur: StdDuration::from_secs((self.warmup_min * 60).into()),
            cooldown_dur: StdDuration::from_secs((self.cooldown_min * 60).into()),
            ..p.warmup_cooldown
        };
        p
    }
}

#[component]
pub fn CreateWorkout(profile: RwSignal<AthleteProfile>) -> impl IntoView {
    let template = RwSignal::new(TemplateKind::Ronnestad);

    let ron = RwSignal::new(RonForm::default());
    let sweet = RwSignal::new(IntervalForm::from_defaults(sweet_spot_defaults()));
    let thresh = RwSignal::new(IntervalForm::from_defaults(threshold_defaults()));
    let vo2 = RwSignal::new(IntervalForm::from_defaults(vo2max_defaults()));
    let custom_json = RwSignal::new(DEFAULT_CUSTOM_SPEC.to_string());

    let error = RwSignal::new(None::<String>);

    // Live-build the workout from the active form / spec.
    let generated = Memo::new(move |_| {
        // Subscribe to every form signal so the memo refreshes on edits.
        let ron_v = ron.get();
        let sweet_v = sweet.get();
        let thresh_v = thresh.get();
        let vo2_v = vo2.get();
        let custom_v = custom_json.get();
        let athlete = profile.get();
        if let Err(e) = athlete.validate() {
            return Err(format!("Fix the athlete profile: {e}"));
        }
        match template.get() {
            TemplateKind::Ronnestad => Ok(ronnestad(&athlete, ron_v.to_params())),
            TemplateKind::SweetSpot => {
                Ok(sweet_spot(&athlete, sweet_v.to_params(sweet_spot_defaults())))
            }
            TemplateKind::Threshold => {
                Ok(threshold(&athlete, thresh_v.to_params(threshold_defaults())))
            }
            TemplateKind::Vo2max => Ok(vo2max(&athlete, vo2_v.to_params(vo2max_defaults()))),
            TemplateKind::Custom => {
                let spec: Spec = serde_json::from_str(&custom_v)
                    .map_err(|e| format!("invalid JSON: {e}"))?;
                compile_spec(&spec, &athlete).map_err(|e| e.to_string())
            }
        }
    });

    // Surface the latest error in `error`.
    Effect::new(move |_| match generated.get() {
        Ok(_) => error.set(None),
        Err(e) => error.set(Some(e)),
    });

    // Download handlers (closures owned by the buttons).
    let download_power = move |_| {
        let Ok(workout) = generated.get() else {
            return;
        };
        download_workout(&workout, "-power.fit", &error);
    };
    let download_hr = move |_| {
        let Ok(workout) = generated.get() else {
            return;
        };
        let report = convert_workout(&workout, &profile.get().anchored_model());
        download_workout(&report.workout, "-hr.fit", &error);
    };

    // The preview shows the original power workout alongside the HR conversion,
    // mirroring the Convert tab's layout.
    let preview = move || {
        generated.get().ok().map(|original| {
            let report = convert_workout(&original, &profile.get().anchored_model());
            view! { <ResultsTable original=original report=report /> }
        })
    };

    view! {
        <section class="create">
            <h2>"Build a workout"</h2>

            <label class="template-picker">
                <span>"Template"</span>
                <select on:change=move |ev| {
                    let target: HtmlSelectElement = event_target(&ev);
                    template.set(TemplateKind::from_id(&target.value()));
                }>
                    <option value=TemplateKind::Ronnestad.id()>"Rønnestad short intervals"</option>
                    <option value=TemplateKind::SweetSpot.id()>"Sweet-spot"</option>
                    <option value=TemplateKind::Threshold.id()>"Threshold"</option>
                    <option value=TemplateKind::Vo2max.id()>"VO2max"</option>
                    <option value=TemplateKind::Custom.id()>"Custom (JSON spec)"</option>
                </select>
            </label>

            {move || match template.get() {
                TemplateKind::Ronnestad => view! { <RonnestadForm form=ron /> }.into_any(),
                TemplateKind::SweetSpot => {
                    view! { <IntervalFormView form=sweet legend="Sweet-spot parameters" /> }
                        .into_any()
                }
                TemplateKind::Threshold => {
                    view! { <IntervalFormView form=thresh legend="Threshold parameters" /> }
                        .into_any()
                }
                TemplateKind::Vo2max => {
                    view! { <IntervalFormView form=vo2 legend="VO2max parameters" /> }
                        .into_any()
                }
                TemplateKind::Custom => view! { <CustomSpecForm json=custom_json /> }.into_any(),
            }}

            {move || {
                error
                    .get()
                    .map(|msg| view! { <p class="error banner" role="alert">{msg}</p> })
            }}

            {preview}

            <div class="actions">
                <button
                    class="primary"
                    on:click=download_power
                    disabled=move || generated.get().is_err()
                >
                    "Download power .fit"
                </button>
                <button
                    class="primary"
                    on:click=download_hr
                    disabled=move || generated.get().is_err()
                >
                    "Download HR .fit"
                </button>
            </div>
        </section>
    }
}

#[component]
fn RonnestadForm(form: RwSignal<RonForm>) -> impl IntoView {
    view! {
        <form class="create-form" on:submit=|ev| ev.prevent_default()>
            <fieldset>
                <legend>"Rønnestad parameters"</legend>
                <div class="field-grid">
                    {num_field("Sets", move || form.get().sets as f64,
                        move |v| form.update(|f| f.sets = v as u32))}
                    {num_field("Reps per set", move || form.get().reps as f64,
                        move |v| form.update(|f| f.reps = v as u32))}
                    {num_field("On (s)", move || form.get().on_s as f64,
                        move |v| form.update(|f| f.on_s = v as u32))}
                    {num_field("Off (s)", move || form.get().off_s as f64,
                        move |v| form.update(|f| f.off_s = v as u32))}
                    {num_field("On (% FTP)", move || form.get().on_pct as f64,
                        move |v| form.update(|f| f.on_pct = v as f32))}
                    {num_field("Off (% FTP)", move || form.get().off_pct as f64,
                        move |v| form.update(|f| f.off_pct = v as f32))}
                    {num_field("Set rest (min)", move || form.get().set_rest_min as f64,
                        move |v| form.update(|f| f.set_rest_min = v as u32))}
                    {num_field("Warmup (min)", move || form.get().warmup_min as f64,
                        move |v| form.update(|f| f.warmup_min = v as u32))}
                    {num_field("Cooldown (min)", move || form.get().cooldown_min as f64,
                        move |v| form.update(|f| f.cooldown_min = v as u32))}
                </div>
            </fieldset>
        </form>
    }
}

#[component]
fn IntervalFormView(form: RwSignal<IntervalForm>, legend: &'static str) -> impl IntoView {
    view! {
        <form class="create-form" on:submit=|ev| ev.prevent_default()>
            <fieldset>
                <legend>{legend}</legend>
                <div class="field-grid">
                    {num_field("Reps", move || form.get().reps as f64,
                        move |v| form.update(|f| f.reps = v as u32))}
                    {num_field("Interval (min)", move || form.get().interval_min as f64,
                        move |v| form.update(|f| f.interval_min = v as u32))}
                    {num_field("Low (% FTP)", move || form.get().low_pct as f64,
                        move |v| form.update(|f| f.low_pct = v as f32))}
                    {num_field("High (% FTP)", move || form.get().high_pct as f64,
                        move |v| form.update(|f| f.high_pct = v as f32))}
                    {num_field("Rest (min)", move || form.get().rest_min as f64,
                        move |v| form.update(|f| f.rest_min = v as u32))}
                    {num_field("Warmup (min)", move || form.get().warmup_min as f64,
                        move |v| form.update(|f| f.warmup_min = v as u32))}
                    {num_field("Cooldown (min)", move || form.get().cooldown_min as f64,
                        move |v| form.update(|f| f.cooldown_min = v as u32))}
                </div>
            </fieldset>
        </form>
    }
}

#[component]
fn CustomSpecForm(json: RwSignal<String>) -> impl IntoView {
    view! {
        <form class="create-form" on:submit=|ev| ev.prevent_default()>
            <fieldset>
                <legend>"Custom JSON spec"</legend>
                <p class="hint">
                    "Same schema as the CLI's `workout build --input -`. "
                    "Durations accept `30s`/`5min`/`1:30:00`; power accepts `110%`, `108-112%`, `250W`."
                </p>
                <textarea
                    class="spec"
                    rows="14"
                    spellcheck="false"
                    on:input=move |ev| {
                        let target: HtmlTextAreaElement = event_target(&ev);
                        json.set(target.value());
                    }
                    prop:value=move || json.get()
                />
            </fieldset>
        </form>
    }
}

/// A single labelled numeric input that reads/writes a backing signal.
fn num_field<R, W>(label: &'static str, read: R, write: W) -> impl IntoView
where
    R: Fn() -> f64 + Send + Sync + 'static,
    W: Fn(f64) + Send + Sync + 'static,
{
    view! {
        <label>
            <span>{label}</span>
            <input
                type="number"
                step="any"
                prop:value=move || read().to_string()
                on:input=move |ev| {
                    let target: HtmlInputElement = event_target(&ev);
                    if let Ok(v) = target.value().trim().parse::<f64>() {
                        write(v);
                    }
                }
            />
        </label>
    }
}

fn download_workout(workout: &Workout, suffix: &str, error: &RwSignal<Option<String>>) {
    match write_workout(workout, fit_now()) {
        Ok(bytes) => {
            let name = format!("{}{suffix}", slugify(workout.name.as_deref().unwrap_or("workout")));
            if let Err(e) = trigger_download(&name, &bytes) {
                error.set(Some(format!("Download failed: {e}")));
            }
        }
        Err(e) => error.set(Some(format!("Could not encode FIT: {e}"))),
    }
}

fn slugify(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut last_dash = true;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "workout".to_string()
    } else {
        trimmed
    }
}

fn event_target<T: wasm_bindgen::JsCast>(ev: &leptos::ev::Event) -> T {
    use wasm_bindgen::JsCast;
    ev.target().unwrap().unchecked_into::<T>()
}
