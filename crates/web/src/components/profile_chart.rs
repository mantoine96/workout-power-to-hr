//! Zwift-style power-profile bar chart for a [`Workout`].
//!
//! Each non-repeat step renders as a coloured `<rect>` whose width is its
//! share of total ride time and whose height is its high-end power as % FTP
//! (capped at 150% so sprints don't blow out the y-axis). Repeat markers are
//! *unrolled* so a 3×13 Rønnestad shows all 39 work intervals, not one.

use std::collections::HashMap;

use leptos::prelude::*;

use workout_core::workout::{Duration, Target, Workout, WorkoutStep};

/// Power-zone colour palette (Coggan 7-zone, tuned to render well against
/// both light and dark surfaces).
fn zone_color(pct_ftp: f32) -> &'static str {
    if pct_ftp < 55.0 {
        "#9ca3af" // Z1 active recovery — gray
    } else if pct_ftp < 76.0 {
        "#3b82f6" // Z2 endurance     — blue
    } else if pct_ftp < 91.0 {
        "#22c55e" // Z3 tempo         — green
    } else if pct_ftp < 106.0 {
        "#eab308" // Z4 threshold     — yellow
    } else if pct_ftp < 121.0 {
        "#f97316" // Z5 VO2max        — orange
    } else if pct_ftp < 151.0 {
        "#ef4444" // Z6 anaerobic     — red
    } else {
        "#a855f7" // Z7 neuromuscular — purple
    }
}

/// Unroll the step list, executing FIT `Duration::Repeat` markers so that
/// every iteration of every body is visited. Returns the indices in
/// execution order.
///
/// Handles nested repeats by resetting inner counters each time we jump
/// back from an outer marker. Bounded by `MAX_STEPS` to avoid pathological
/// or malformed loops hanging the UI.
fn unroll(steps: &[WorkoutStep]) -> Vec<usize> {
    const MAX_STEPS: usize = 50_000;
    let mut out = Vec::new();
    let mut counters: HashMap<usize, u32> = HashMap::new();
    let mut pc = 0usize;
    while pc < steps.len() && out.len() < MAX_STEPS {
        match steps[pc].duration {
            Duration::Repeat {
                from_step,
                repetitions,
            } => {
                let from = from_step as usize;
                let remaining = counters.entry(pc).or_insert(repetitions);
                if *remaining > 1 {
                    *remaining -= 1;
                    // Reset any counters belonging to nested markers
                    // between `from_step` and the current marker — they
                    // get re-encountered fresh on this next pass.
                    counters.retain(|&k, _| k < from || k == pc);
                    pc = from;
                } else {
                    counters.remove(&pc);
                    pc += 1;
                }
            }
            _ => {
                out.push(pc);
                pc += 1;
            }
        }
    }
    out
}

#[derive(Clone)]
struct Bar {
    x_pct: f32,
    width_pct: f32,
    height_pct: f32,
    color: &'static str,
    title: String,
}

const VBOX_W: f32 = 1000.0;
const VBOX_H: f32 = 100.0;
const Y_CAP_PCT: f32 = 150.0;

fn layout_bars(workout: &Workout, ftp_w: u16) -> Vec<Bar> {
    let ftp = (ftp_w as f32).max(1.0);
    let indices = unroll(&workout.steps);

    let total_ms: f32 = indices
        .iter()
        .filter_map(|&i| match workout.steps[i].duration {
            Duration::Time(ms) => Some(ms as f32),
            _ => None,
        })
        .sum::<f32>()
        .max(1.0);

    let mut bars = Vec::with_capacity(indices.len());
    let mut x = 0.0f32;
    for i in indices {
        let step = &workout.steps[i];
        let dur_ms = match step.duration {
            Duration::Time(ms) => ms as f32,
            _ => continue,
        };
        let (low_pct, high_pct) = match step.target {
            Target::Power(r) => (r.low as f32 / ftp * 100.0, r.high as f32 / ftp * 100.0),
            _ => (0.0, 0.0),
        };
        // Use the high end for bar height — Zwift convention: visual peak.
        let height_pct = (high_pct / Y_CAP_PCT).clamp(0.0, 1.0) * VBOX_H;
        let width_pct = dur_ms / total_ms * VBOX_W;
        bars.push(Bar {
            x_pct: x,
            width_pct,
            height_pct,
            color: zone_color(high_pct),
            title: format!(
                "{} • {} • {}",
                step.name.clone().unwrap_or_else(|| "—".into()),
                format_duration(dur_ms as u32),
                format_power(low_pct, high_pct),
            ),
        });
        x += width_pct;
    }
    bars
}

fn format_duration(ms: u32) -> String {
    let secs = ms / 1000;
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m{:02}s", secs / 60, secs % 60)
    } else {
        format!("{}h{:02}m", secs / 3600, (secs % 3600) / 60)
    }
}

fn format_power(low_pct: f32, high_pct: f32) -> String {
    if (low_pct - high_pct).abs() < 0.5 {
        format!("{:.0}% FTP", high_pct)
    } else {
        format!("{:.0}–{:.0}% FTP", low_pct, high_pct)
    }
}

/// Render a workout as a Zwift-style power-profile bar chart.
#[component]
pub fn WorkoutProfile(workout: Workout, ftp_w: u16) -> impl IntoView {
    let bars = layout_bars(&workout, ftp_w);

    // Horizontal reference lines at canonical % FTP marks (rendered behind
    // the bars). 100% FTP = threshold marker.
    let reference_lines = [50.0f32, 100.0, 150.0]
        .iter()
        .map(|&pct| {
            let y = VBOX_H - (pct / Y_CAP_PCT).clamp(0.0, 1.0) * VBOX_H;
            let dash = if (pct - 100.0).abs() < 0.5 {
                "0"
            } else {
                "4 4"
            };
            view! {
                <line
                    x1="0"
                    x2=VBOX_W.to_string()
                    y1=y.to_string()
                    y2=y.to_string()
                    stroke="currentColor"
                    stroke-opacity="0.25"
                    stroke-dasharray=dash
                />
            }
        })
        .collect_view();

    let hovered = RwSignal::new(None::<String>);

    let rects = bars
        .into_iter()
        .map(|b| {
            let y = VBOX_H - b.height_pct;
            let title_enter = b.title.clone();
            view! {
                <rect
                    x=b.x_pct.to_string()
                    y=y.to_string()
                    width=b.width_pct.to_string()
                    height=b.height_pct.to_string()
                    fill=b.color
                    on:mouseenter=move |_| hovered.set(Some(title_enter.clone()))
                    on:mouseleave=move |_| hovered.set(None)
                />
            }
        })
        .collect_view();

    view! {
        <section class="profile">
            <svg
                class="profile-chart"
                viewBox=format!("0 0 {VBOX_W} {VBOX_H}")
                preserveAspectRatio="none"
                role="img"
                aria-label="Workout power profile"
            >
                {reference_lines}
                {rects}
            </svg>
            <p class="profile-hover" aria-live="polite">
                {move || hovered.get().unwrap_or_else(||
                    "Hover a bar for step details.".to_string())}
            </p>
            <div class="profile-legend">
                <span class="z z1">"Z1 <55%"</span>
                <span class="z z2">"Z2 55–75%"</span>
                <span class="z z3">"Z3 76–90%"</span>
                <span class="z z4">"Z4 91–105%"</span>
                <span class="z z5">"Z5 106–120%"</span>
                <span class="z z6">"Z6 121–150%"</span>
                <span class="z z7">"Z7 >150%"</span>
            </div>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use workout_core::workout::{Intensity, Range, Sport};

    fn steady(name: &str, dur_ms: u32, watts: u16) -> WorkoutStep {
        WorkoutStep {
            name: Some(name.into()),
            duration: Duration::Time(dur_ms),
            target: Target::Power(Range::new(watts, watts)),
            intensity: Intensity::Active,
        }
    }

    #[test]
    fn unroll_executes_each_repeat_body_n_times() {
        let steps = vec![
            steady("a", 1000, 100),
            steady("b", 1000, 200),
            WorkoutStep {
                name: None,
                duration: Duration::Repeat {
                    from_step: 0,
                    repetitions: 3,
                },
                target: Target::Open,
                intensity: Intensity::Active,
            },
        ];
        let order = unroll(&steps);
        // 3 passes over [a, b] = 6 visits.
        assert_eq!(order.len(), 6);
        assert_eq!(order, vec![0, 1, 0, 1, 0, 1]);
    }

    #[test]
    fn unroll_handles_nested_repeats() {
        // Outer 2x { inner 2x { a } b }   → a,a,b, a,a,b
        let steps = vec![
            steady("a", 1000, 100),
            WorkoutStep {
                name: None,
                duration: Duration::Repeat {
                    from_step: 0,
                    repetitions: 2,
                },
                target: Target::Open,
                intensity: Intensity::Active,
            },
            steady("b", 1000, 200),
            WorkoutStep {
                name: None,
                duration: Duration::Repeat {
                    from_step: 0,
                    repetitions: 2,
                },
                target: Target::Open,
                intensity: Intensity::Active,
            },
        ];
        let order = unroll(&steps);
        // Two outer passes; each does 2× a then b: a,a,b,a,a,b
        assert_eq!(order, vec![0, 0, 2, 0, 0, 2]);
    }

    #[test]
    fn layout_widths_sum_to_viewbox_width() {
        let w = Workout {
            name: None,
            sport: Sport::Cycling,
            steps: vec![steady("a", 1000, 100), steady("b", 3000, 200)],
        };
        let bars = layout_bars(&w, 200);
        let total: f32 = bars.iter().map(|b| b.width_pct).sum();
        assert!((total - VBOX_W).abs() < 0.01, "got {total}");
        // First bar is 1/4 of total.
        assert!((bars[0].width_pct - VBOX_W / 4.0).abs() < 0.01);
    }

    #[test]
    fn zone_colors_pick_z1_to_z7() {
        assert_eq!(zone_color(40.0), "#9ca3af");
        assert_eq!(zone_color(70.0), "#3b82f6");
        assert_eq!(zone_color(85.0), "#22c55e");
        assert_eq!(zone_color(100.0), "#eab308");
        assert_eq!(zone_color(115.0), "#f97316");
        assert_eq!(zone_color(140.0), "#ef4444");
        assert_eq!(zone_color(170.0), "#a855f7");
    }
}
