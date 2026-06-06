//! Parse a Zwift `.zwo` workout (XML) into the domain [`Workout`] model.
//!
//! Zwift expresses power as a fraction of FTP (e.g. `Power="0.88"` is 88% FTP),
//! so the caller supplies their FTP in watts and we materialise absolute-watt
//! targets. Ramps (`Warmup`/`Cooldown`/`Ramp`) become a power *range*;
//! `IntervalsT` is expanded into individual on/off steps; `FreeRide` has no
//! target.

use roxmltree::{Document, Node};

use crate::error::{Error, Result};
use crate::workout::{Duration, Intensity, Range, Sport, Target, Workout, WorkoutStep};

/// Decode a Zwift `.zwo` workout, scaling fractional power by `ftp_w` (watts).
pub fn read_zwo(xml: &str, ftp_w: u16) -> Result<Workout> {
    let doc = Document::parse(xml).map_err(|e| Error::ZwoParse(e.to_string()))?;
    let root = doc.root_element();
    if !root.has_tag_name("workout_file") {
        return Err(Error::ZwoParse(
            "missing <workout_file> root element".to_string(),
        ));
    }

    let name = child_text(root, "name").filter(|s| !s.is_empty());
    let sport = child_text(root, "sportType")
        .map(|s| parse_sport(&s))
        .unwrap_or(Sport::Cycling);

    let workout_el = root
        .children()
        .find(|n| n.has_tag_name("workout"))
        .ok_or_else(|| Error::ZwoParse("missing <workout> element".to_string()))?;

    let mut steps = Vec::new();
    for block in workout_el.children().filter(Node::is_element) {
        parse_block(block, ftp_w, &mut steps);
    }

    if steps.is_empty() {
        return Err(Error::ZwoParse("workout contains no steps".to_string()));
    }

    Ok(Workout { name, sport, steps })
}

/// Expand a single workout block into one or more domain steps.
fn parse_block(n: Node, ftp_w: u16, out: &mut Vec<WorkoutStep>) {
    match n.tag_name().name() {
        "Warmup" => out.push(ramp_step(n, ftp_w, Intensity::Warmup)),
        "Cooldown" => out.push(ramp_step(n, ftp_w, Intensity::Cooldown)),
        "Ramp" => out.push(ramp_step(n, ftp_w, Intensity::Active)),
        "SteadyState" => {
            let p = attr_f64(n, "Power").unwrap_or(0.0);
            out.push(WorkoutStep {
                name: None,
                duration: duration(n),
                target: power_range(p, p, ftp_w),
                intensity: Intensity::Active,
            });
        }
        "FreeRide" | "MaxEffort" => out.push(WorkoutStep {
            name: None,
            duration: duration(n),
            target: Target::Open,
            intensity: Intensity::Active,
        }),
        "IntervalsT" => {
            let repeat = attr_f64(n, "Repeat").unwrap_or(1.0).max(0.0) as u32;
            let on_d = attr_f64(n, "OnDuration").unwrap_or(0.0);
            let off_d = attr_f64(n, "OffDuration").unwrap_or(0.0);
            let on_p = attr_f64(n, "OnPower").unwrap_or(0.0);
            let off_p = attr_f64(n, "OffPower").unwrap_or(0.0);
            for _ in 0..repeat {
                out.push(WorkoutStep {
                    name: None,
                    duration: ms(on_d),
                    target: power_range(on_p, on_p, ftp_w),
                    intensity: Intensity::Interval,
                });
                out.push(WorkoutStep {
                    name: None,
                    duration: ms(off_d),
                    target: power_range(off_p, off_p, ftp_w),
                    intensity: Intensity::Recovery,
                });
            }
        }
        // Unknown blocks (e.g. text-only) are ignored.
        _ => {}
    }
}

/// A ramped block (`PowerLow` -> `PowerHigh`) as a single power-range step.
fn ramp_step(n: Node, ftp_w: u16, intensity: Intensity) -> WorkoutStep {
    let low = attr_f64(n, "PowerLow").unwrap_or(0.0);
    let high = attr_f64(n, "PowerHigh").unwrap_or(low);
    WorkoutStep {
        name: None,
        duration: duration(n),
        target: power_range(low, high, ftp_w),
        intensity,
    }
}

fn duration(n: Node) -> Duration {
    ms(attr_f64(n, "Duration").unwrap_or(0.0))
}

/// Seconds (possibly fractional, as Zwift emits) -> a `Time` duration in ms.
fn ms(seconds: f64) -> Duration {
    Duration::Time((seconds * 1000.0).round() as u32)
}

/// Build a power target from two FTP fractions, ordered low <= high.
fn power_range(a: f64, b: f64, ftp_w: u16) -> Target {
    let lo = watts(a.min(b), ftp_w);
    let hi = watts(a.max(b), ftp_w);
    Target::Power(Range::new(lo, hi))
}

/// Convert an FTP fraction to absolute watts, clamped to `u16`.
fn watts(fraction: f64, ftp_w: u16) -> u16 {
    (fraction * f64::from(ftp_w))
        .round()
        .clamp(0.0, f64::from(u16::MAX)) as u16
}

fn attr_f64(n: Node, name: &str) -> Option<f64> {
    n.attribute(name).and_then(|v| v.trim().parse().ok())
}

fn child_text(parent: Node, tag: &str) -> Option<String> {
    parent
        .children()
        .find(|n| n.has_tag_name(tag))
        .and_then(|n| n.text())
        .map(|s| s.trim().to_string())
}

fn parse_sport(s: &str) -> Sport {
    match s.trim() {
        "bike" => Sport::Cycling,
        "run" => Sport::Running,
        _ => Sport::Other(0),
    }
}
