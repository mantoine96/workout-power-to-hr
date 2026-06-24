//! Serializable workout spec.
//!
//! The spec is a portable description of a workout that consumers (CLI,
//! future web "Create" tab, AI generation) can produce as JSON / TOML and
//! compile into a [`Workout`] against an athlete profile.
//!
//! Power and duration values are strings so the format stays human-friendly:
//!
//! ```jsonc
//! {
//!   "name": "Custom 30/15",
//!   "sport": "cycling",
//!   "steps": [
//!     { "kind": "warmup",   "duration": "15min", "from": "50%", "to": "70%" },
//!     { "kind": "repeat",   "times": 3, "children": [
//!         { "kind": "steady", "duration": "30s", "power": "110%", "intensity": "interval" },
//!         { "kind": "steady", "duration": "15s", "power": "60%",  "intensity": "recovery" }
//!     ]},
//!     { "kind": "cooldown", "duration": "10min", "from": "60%", "to": "40%" }
//!   ]
//! }
//! ```

use std::time::Duration as StdDuration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::athlete::AthleteProfile;
use crate::build::builder::{PowerSpec, WorkoutBuilder};
use crate::workout::{Intensity, Sport, Workout};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Spec {
    pub name: Option<String>,
    #[serde(default = "default_sport")]
    pub sport: SpecSport,
    pub steps: Vec<SpecStep>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SpecSport {
    Cycling,
    Running,
}

fn default_sport() -> SpecSport {
    SpecSport::Cycling
}

impl From<SpecSport> for Sport {
    fn from(s: SpecSport) -> Self {
        match s {
            SpecSport::Cycling => Sport::Cycling,
            SpecSport::Running => Sport::Running,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpecStep {
    /// Linear ramp from `from` to `to` over `duration`. Intensity is fixed to
    /// `Warmup`.
    Warmup {
        duration: String,
        from: String,
        to: String,
    },
    /// Steady-power block. `intensity` defaults to `active`.
    Steady {
        duration: String,
        power: String,
        #[serde(default)]
        intensity: Option<String>,
        #[serde(default)]
        name: Option<String>,
    },
    /// Linear ramp, intensity `Cooldown`.
    Cooldown {
        duration: String,
        from: String,
        to: String,
    },
    /// Run `children` `times` total. Children are emitted once into the
    /// underlying [`Workout`] and a FIT-style repeat marker is appended.
    Repeat { times: u32, children: Vec<SpecStep> },
}

#[derive(Debug, Error)]
pub enum SpecError {
    #[error("invalid duration `{0}`: {1}")]
    Duration(String, String),
    #[error("invalid power `{0}`: {1}")]
    Power(String, String),
    #[error("invalid intensity `{0}` (expected: active, rest, warmup, cooldown, recovery, interval)")]
    Intensity(String),
}

/// Compile a [`Spec`] into a [`Workout`] using the athlete's FTP to resolve
/// `% FTP` power values.
pub fn compile_spec(spec: &Spec, athlete: &AthleteProfile) -> Result<Workout, SpecError> {
    let mut b = WorkoutBuilder::new(athlete.ftp_w);
    if let Some(n) = &spec.name {
        b.name(n);
    }
    b.sport(spec.sport.into());
    for step in &spec.steps {
        emit(&mut b, step)?;
    }
    Ok(b.build())
}

fn emit(b: &mut WorkoutBuilder, step: &SpecStep) -> Result<(), SpecError> {
    match step {
        SpecStep::Warmup { duration, from, to } => {
            b.warmup(
                parse_duration_str(duration)?,
                parse_power_str(from)?,
                parse_power_str(to)?,
            );
        }
        SpecStep::Cooldown { duration, from, to } => {
            b.cooldown(
                parse_duration_str(duration)?,
                parse_power_str(from)?,
                parse_power_str(to)?,
            );
        }
        SpecStep::Steady {
            duration,
            power,
            intensity,
            name,
        } => {
            let i = intensity
                .as_deref()
                .map(parse_intensity_str)
                .transpose()?
                .unwrap_or(Intensity::Active);
            b.steady(
                parse_duration_str(duration)?,
                parse_power_str(power)?,
                i,
                name.as_deref(),
            );
        }
        SpecStep::Repeat { times, children } => {
            // Recursion is bounded by the spec's JSON nesting depth; serde's
            // deserializer enforces a sane limit before we get here.
            let mut err = Ok(());
            b.repeat_block(*times, |inner| {
                for child in children {
                    if err.is_ok() {
                        err = emit(inner, child);
                    }
                }
            });
            err?;
        }
    }
    Ok(())
}

/// Parse a duration string. Accepts `30s`, `5min`, `5m`, `1h`, `MM:SS`,
/// `H:MM:SS`.
pub fn parse_duration_str(s: &str) -> Result<StdDuration, SpecError> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Err(SpecError::Duration(s.into(), "empty".into()));
    }

    // Colon form: H:MM:SS or MM:SS.
    if trimmed.contains(':') {
        let parts: Vec<&str> = trimmed.split(':').collect();
        let nums: Result<Vec<u64>, _> = parts.iter().map(|p| p.parse::<u64>()).collect();
        let nums = nums.map_err(|e| SpecError::Duration(s.into(), e.to_string()))?;
        let secs = match nums.as_slice() {
            [mm, ss] => mm * 60 + ss,
            [hh, mm, ss] => hh * 3600 + mm * 60 + ss,
            _ => {
                return Err(SpecError::Duration(
                    s.into(),
                    "expected MM:SS or H:MM:SS".into(),
                ))
            }
        };
        return Ok(StdDuration::from_secs(secs));
    }

    // Suffix form: <number><unit>.
    let (num_part, unit) = split_suffix(trimmed);
    let n: f64 = num_part
        .parse()
        .map_err(|e: std::num::ParseFloatError| SpecError::Duration(s.into(), e.to_string()))?;
    if !n.is_finite() || n < 0.0 {
        return Err(SpecError::Duration(s.into(), "must be non-negative".into()));
    }
    let secs = match unit.to_ascii_lowercase().as_str() {
        "s" | "sec" | "secs" | "second" | "seconds" => n,
        "m" | "min" | "mins" | "minute" | "minutes" => n * 60.0,
        "h" | "hr" | "hour" | "hours" => n * 3600.0,
        "" => {
            return Err(SpecError::Duration(
                s.into(),
                "missing unit (s/min/h or MM:SS)".into(),
            ))
        }
        other => return Err(SpecError::Duration(s.into(), format!("unknown unit `{other}`"))),
    };
    Ok(StdDuration::from_millis((secs * 1000.0).round() as u64))
}

/// Parse a power string. Accepts `110%`, `108-112%`, `250W`, `250-280W`.
pub fn parse_power_str(s: &str) -> Result<PowerSpec, SpecError> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Err(SpecError::Power(s.into(), "empty".into()));
    }

    let (is_pct, body) = if let Some(rest) = trimmed.strip_suffix('%') {
        (true, rest)
    } else if let Some(rest) = trimmed
        .strip_suffix('w')
        .or_else(|| trimmed.strip_suffix('W'))
    {
        (false, rest)
    } else {
        return Err(SpecError::Power(
            s.into(),
            "must end with `%` or `W`".into(),
        ));
    };

    let body = body.trim();
    let (low_s, high_s) = match body.split_once('-') {
        Some((lo, hi)) => (lo.trim(), hi.trim()),
        None => (body, body),
    };

    if is_pct {
        let low: f32 = low_s
            .parse()
            .map_err(|e: std::num::ParseFloatError| SpecError::Power(s.into(), e.to_string()))?;
        let high: f32 = high_s
            .parse()
            .map_err(|e: std::num::ParseFloatError| SpecError::Power(s.into(), e.to_string()))?;
        Ok(PowerSpec::pct_range(low, high))
    } else {
        let low: u16 = low_s
            .parse()
            .map_err(|e: std::num::ParseIntError| SpecError::Power(s.into(), e.to_string()))?;
        let high: u16 = high_s
            .parse()
            .map_err(|e: std::num::ParseIntError| SpecError::Power(s.into(), e.to_string()))?;
        Ok(PowerSpec::watts_range(low, high))
    }
}

fn parse_intensity_str(s: &str) -> Result<Intensity, SpecError> {
    Ok(match s.trim().to_ascii_lowercase().as_str() {
        "active" => Intensity::Active,
        "rest" => Intensity::Rest,
        "warmup" => Intensity::Warmup,
        "cooldown" => Intensity::Cooldown,
        "recovery" => Intensity::Recovery,
        "interval" => Intensity::Interval,
        _ => return Err(SpecError::Intensity(s.into())),
    })
}

fn split_suffix(s: &str) -> (&str, &str) {
    let split_at = s
        .char_indices()
        .find(|(_, c)| c.is_ascii_alphabetic())
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    (&s[..split_at], &s[split_at..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workout::{Duration as WkDuration, Range, Target};

    fn athlete() -> AthleteProfile {
        AthleteProfile {
            ftp_w: 280,
            fc_max: 190,
            fc_min: 50,
            lthr: 170,
            k_override: None,
        }
    }

    #[test]
    fn parses_suffix_durations() {
        assert_eq!(parse_duration_str("30s").unwrap(), StdDuration::from_secs(30));
        assert_eq!(parse_duration_str("5min").unwrap(), StdDuration::from_secs(300));
        assert_eq!(parse_duration_str("5m").unwrap(), StdDuration::from_secs(300));
        assert_eq!(parse_duration_str("1h").unwrap(), StdDuration::from_secs(3600));
        assert_eq!(
            parse_duration_str("1.5min").unwrap(),
            StdDuration::from_secs(90)
        );
    }

    #[test]
    fn parses_colon_durations() {
        assert_eq!(parse_duration_str("0:30").unwrap(), StdDuration::from_secs(30));
        assert_eq!(parse_duration_str("1:30").unwrap(), StdDuration::from_secs(90));
        assert_eq!(
            parse_duration_str("1:30:00").unwrap(),
            StdDuration::from_secs(5400)
        );
    }

    #[test]
    fn rejects_bad_duration() {
        assert!(parse_duration_str("30").is_err());
        assert!(parse_duration_str("abc").is_err());
        assert!(parse_duration_str("").is_err());
    }

    #[test]
    fn parses_power_strings() {
        let _ = parse_power_str("110%").unwrap();
        let _ = parse_power_str("108-112%").unwrap();
        let _ = parse_power_str("250W").unwrap();
        let _ = parse_power_str("250-280w").unwrap();
    }

    #[test]
    fn rejects_bad_power() {
        assert!(parse_power_str("110").is_err());
        assert!(parse_power_str("xyz%").is_err());
    }

    #[test]
    fn compiles_example_spec() {
        let json = r#"{
            "name": "Custom 30/15",
            "sport": "cycling",
            "steps": [
                { "kind": "warmup",   "duration": "15min", "from": "50%", "to": "70%" },
                { "kind": "repeat",   "times": 3, "children": [
                    { "kind": "steady", "duration": "30s", "power": "110%", "intensity": "interval" },
                    { "kind": "steady", "duration": "15s", "power": "60%",  "intensity": "recovery" }
                ]},
                { "kind": "cooldown", "duration": "10min", "from": "60%", "to": "40%" }
            ]
        }"#;
        let spec: Spec = serde_json::from_str(json).unwrap();
        let w = compile_spec(&spec, &athlete()).unwrap();
        assert_eq!(w.name.as_deref(), Some("Custom 30/15"));

        let interval = w
            .steps
            .iter()
            .find(|s| s.intensity == Intensity::Interval)
            .expect("has an interval step");
        assert_eq!(interval.duration, WkDuration::Time(30_000));
        assert_eq!(interval.target, Target::Power(Range::new(308, 308)));

        let repeats = w
            .steps
            .iter()
            .filter(|s| matches!(s.duration, WkDuration::Repeat { .. }))
            .count();
        assert_eq!(repeats, 1);
    }
}
