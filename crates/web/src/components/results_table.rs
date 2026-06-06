//! Per-step power -> HR conversion results table.

use std::collections::HashMap;

use leptos::prelude::*;

use workout_core::convert::ConversionReport;
use workout_core::workout::{Duration, Intensity, Range, Target, Workout};

/// Format a target as a human-readable range string.
fn format_target(target: &Target) -> String {
    match target {
        Target::Power(Range { low, high }) => format!("{low}–{high} W"),
        Target::HeartRate(Range { low, high }) => format!("{low}–{high} bpm"),
        Target::Cadence(Range { low, high }) => format!("{low}–{high} rpm"),
        Target::Open => "—".to_string(),
    }
}

/// Format a step duration.
fn format_duration(duration: &Duration) -> String {
    match duration {
        Duration::Time(ms) => {
            let total_secs = ms / 1000;
            let mins = total_secs / 60;
            let secs = total_secs % 60;
            format!("{mins:02}:{secs:02}")
        }
        Duration::Distance(cm) => {
            let metres = f64::from(*cm) / 100.0;
            format!("{metres:.0} m")
        }
        Duration::Open => "open".to_string(),
        Duration::Repeat {
            from_step,
            repetitions,
        } => format!("repeat from {from_step} ×{repetitions}"),
    }
}

/// Format the intensity classification.
fn format_intensity(intensity: &Intensity) -> String {
    match intensity {
        Intensity::Active => "active",
        Intensity::Rest => "rest",
        Intensity::Warmup => "warmup",
        Intensity::Cooldown => "cooldown",
        Intensity::Recovery => "recovery",
        Intensity::Interval => "interval",
        Intensity::Other(_) => "other",
    }
    .to_string()
}

/// A table of per-step conversion results.
///
/// `original` is the workout as parsed (with power targets); `report` is the
/// converted workout (with HR targets) plus approximation flags.
#[component]
pub fn ResultsTable(original: Workout, report: ConversionReport) -> impl IntoView {
    // Map step index -> flag message for quick lookup.
    let flags: HashMap<usize, String> = report
        .flags
        .iter()
        .map(|f| (f.step_index, f.message.clone()))
        .collect();

    let rows: Vec<_> = original
        .steps
        .iter()
        .zip(report.workout.steps.iter())
        .enumerate()
        .map(|(i, (orig, conv))| {
            let flag = flags.get(&i).cloned();
            let is_approx = flag.is_some();
            let name = orig.name.clone().unwrap_or_default();
            let original_target = format_target(&orig.target);
            let converted_target = format_target(&conv.target);
            let duration = format_duration(&orig.duration);
            let intensity = format_intensity(&orig.intensity);

            view! {
                <tr class:approximate=is_approx>
                    <td class="num">{i + 1}</td>
                    <td>{name}</td>
                    <td>{original_target}</td>
                    <td class="arrow">"→"</td>
                    <td>
                        {converted_target}
                        {flag
                            .map(|msg| {
                                view! {
                                    <span class="badge" title=msg>
                                        "approx"
                                    </span>
                                }
                            })}
                    </td>
                    <td>{duration}</td>
                    <td>{intensity}</td>
                </tr>
            }
        })
        .collect();

    view! {
        <section class="results">
            <h2>{original.name.clone().unwrap_or_else(|| "Workout".to_string())}</h2>
            <table>
                <thead>
                    <tr>
                        <th class="num">"#"</th>
                        <th>"Step"</th>
                        <th>"Power"</th>
                        <th></th>
                        <th>"Heart rate"</th>
                        <th>"Duration"</th>
                        <th>"Intensity"</th>
                    </tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
        </section>
    }
}
