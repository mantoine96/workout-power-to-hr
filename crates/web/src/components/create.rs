//! Create-a-workout view.
//!
//! Wraps the shared `workout_core::build` API: a template picker with form
//! inputs for the most-touched knobs, plus a visual step editor for free-form
//! builds. The preview reuses [`ResultsTable`] so users see the same
//! power → HR layout they'd see after a conversion.
//!
//! Templates have an "Open in editor" handoff that seeds the editor with the
//! template's underlying [`Spec`], so users can tweak the *structure* (not just
//! the knobs) afterwards.

use std::time::Duration as StdDuration;

use leptos::prelude::*;
use web_sys::{HtmlInputElement, HtmlSelectElement};

use workout_core::athlete::AthleteProfile;
use workout_core::build::{
    compile_spec, ronnestad, ronnestad_spec, sweet_spot, sweet_spot_spec,
    templates::{sweet_spot_defaults, threshold_defaults, vo2max_defaults},
    threshold, threshold_spec, vo2max, vo2max_spec, IntervalParams, RonnestadParams, Spec,
    SpecSport, SpecStep, WarmupCooldown,
};
use workout_core::convert::convert_workout;
use workout_core::workout::write::write_workout;
use workout_core::workout::Workout;

use crate::components::{ResultsTable, StepListEditor, WorkoutProfile};
use crate::integration::{fit_now, trigger_download};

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

    // Custom builder state.
    let editor_steps = RwSignal::new(Vec::<SpecStep>::new());
    let editor_name = RwSignal::new("Custom workout".to_string());
    let editor_sport = RwSignal::new(SpecSport::Cycling);

    let error = RwSignal::new(None::<String>);

    // Live-build the workout from the active form / editor.
    let generated = Memo::new(move |_| {
        let ron_v = ron.get();
        let sweet_v = sweet.get();
        let thresh_v = thresh.get();
        let vo2_v = vo2.get();
        let steps_v = editor_steps.get();
        let name_v = editor_name.get();
        let sport_v = editor_sport.get();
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
                let spec = Spec {
                    name: if name_v.trim().is_empty() {
                        None
                    } else {
                        Some(name_v)
                    },
                    sport: sport_v,
                    steps: steps_v,
                };
                compile_spec(&spec, &athlete).map_err(|e| e.to_string())
            }
        }
    });

    // Surface the latest error in `error`.
    Effect::new(move |_| match generated.get() {
        Ok(_) => error.set(None),
        Err(e) => error.set(Some(e)),
    });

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

    // "Open in editor" handoffs — each captures its form signal, emits the
    // template's spec, and switches to the Custom builder.
    let open_ron = move |_| {
        let spec = ronnestad_spec(ron.get().to_params());
        seed_editor(spec, editor_name, editor_sport, editor_steps, template);
    };
    let open_sweet = move |_| {
        let spec = sweet_spot_spec(sweet.get().to_params(sweet_spot_defaults()));
        seed_editor(spec, editor_name, editor_sport, editor_steps, template);
    };
    let open_thresh = move |_| {
        let spec = threshold_spec(thresh.get().to_params(threshold_defaults()));
        seed_editor(spec, editor_name, editor_sport, editor_steps, template);
    };
    let open_vo2 = move |_| {
        let spec = vo2max_spec(vo2.get().to_params(vo2max_defaults()));
        seed_editor(spec, editor_name, editor_sport, editor_steps, template);
    };

    let preview = move || {
        generated.get().ok().map(|original| {
            let report = convert_workout(&original, &profile.get().anchored_model());
            let ftp_w = profile.get().ftp_w;
            view! {
                <WorkoutProfile workout=original.clone() ftp_w=ftp_w />
                <ResultsTable original=original report=report />
            }
        })
    };

    // JSON spec of the current editor state — refreshed reactively.
    let json_spec = move || {
        let spec = Spec {
            name: {
                let n = editor_name.get();
                if n.trim().is_empty() { None } else { Some(n) }
            },
            sport: editor_sport.get(),
            steps: editor_steps.get(),
        };
        serde_json::to_string_pretty(&spec).unwrap_or_default()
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
                    <option value=TemplateKind::Custom.id()>"Custom builder"</option>
                </select>
            </label>

            {move || match template.get() {
                TemplateKind::Ronnestad => view! {
                    <RonnestadForm form=ron />
                    <div class="template-actions">
                        <button type="button" class="ghost" on:click=open_ron>
                            "Open in editor"
                        </button>
                    </div>
                }.into_any(),
                TemplateKind::SweetSpot => view! {
                    <IntervalFormView form=sweet legend="Sweet-spot parameters" />
                    <div class="template-actions">
                        <button type="button" class="ghost" on:click=open_sweet>
                            "Open in editor"
                        </button>
                    </div>
                }.into_any(),
                TemplateKind::Threshold => view! {
                    <IntervalFormView form=thresh legend="Threshold parameters" />
                    <div class="template-actions">
                        <button type="button" class="ghost" on:click=open_thresh>
                            "Open in editor"
                        </button>
                    </div>
                }.into_any(),
                TemplateKind::Vo2max => view! {
                    <IntervalFormView form=vo2 legend="VO2max parameters" />
                    <div class="template-actions">
                        <button type="button" class="ghost" on:click=open_vo2>
                            "Open in editor"
                        </button>
                    </div>
                }.into_any(),
                TemplateKind::Custom => view! {
                    <CustomBuilder
                        name=editor_name
                        sport=editor_sport
                        steps=editor_steps
                    />
                }.into_any(),
            }}

            {move || {
                error
                    .get()
                    .map(|msg| view! { <p class="error banner" role="alert">{msg}</p> })
            }}

            {move || {
                if template.get() == TemplateKind::Custom {
                    view! {
                        <details class="spec-json">
                            <summary>"Show JSON spec (copy for CLI)"</summary>
                            <textarea class="spec" rows="14" readonly=true>
                                {json_spec()}
                            </textarea>
                        </details>
                    }.into_any()
                } else {
                    ().into_any()
                }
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

fn seed_editor(
    spec: Spec,
    name: RwSignal<String>,
    sport: RwSignal<SpecSport>,
    steps: RwSignal<Vec<SpecStep>>,
    template: RwSignal<TemplateKind>,
) {
    name.set(spec.name.unwrap_or_default());
    sport.set(spec.sport);
    steps.set(spec.steps);
    template.set(TemplateKind::Custom);
}

#[component]
fn CustomBuilder(
    name: RwSignal<String>,
    sport: RwSignal<SpecSport>,
    steps: RwSignal<Vec<SpecStep>>,
) -> impl IntoView {
    view! {
        <form class="create-form" on:submit=|ev| ev.prevent_default()>
            <fieldset>
                <legend>"Custom workout"</legend>
                <div class="field-grid">
                    <label>
                        <span>"Name"</span>
                        <input
                            type="text"
                            placeholder="Custom workout"
                            prop:value=move || name.get()
                            on:input=move |ev| {
                                let target: HtmlInputElement = event_target(&ev);
                                name.set(target.value());
                            }
                        />
                    </label>
                    <label>
                        <span>"Sport"</span>
                        <select
                            on:change=move |ev| {
                                let target: HtmlSelectElement = event_target(&ev);
                                sport.set(match target.value().as_str() {
                                    "running" => SpecSport::Running,
                                    _ => SpecSport::Cycling,
                                });
                            }
                            prop:value=move || match sport.get() {
                                SpecSport::Cycling => "cycling",
                                SpecSport::Running => "running",
                            }
                        >
                            <option value="cycling">"cycling"</option>
                            <option value="running">"running"</option>
                        </select>
                    </label>
                </div>
                <StepListEditor steps=steps />
            </fieldset>
        </form>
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
