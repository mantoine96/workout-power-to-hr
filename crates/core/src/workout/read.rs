//! Parse a structured workout FIT file into the domain [`Workout`] model.
//!
//! Uses the read-only `fitparser` crate. `fitparser` applies the FIT profile,
//! so enum-typed fields (`sport`, `intensity`, `duration_type`, ...) arrive as
//! [`Value::String`] holding the lowercase profile name (e.g. `"cycling"`,
//! `"time"`, `"power"`). We match on those names and fall back to the raw
//! numeric value where a name is unavailable.

use fitparser::profile::MesgNum;
use fitparser::{FitDataRecord, Value};

use crate::error::{Error, Result};
use crate::workout::{Duration, Intensity, Range, Sport, Target, Workout, WorkoutStep};

// --- Encoding offsets (FIT custom target value encoding) ---
/// Absolute watts are stored as `watts + 1000` (0..1000 are % FTP zones).
const POWER_OFFSET: i64 = 1000;
/// Absolute bpm are stored as `bpm + 100` (0..100 are % max-HR zones).
const HR_OFFSET: i64 = 100;

/// Decode FIT `bytes` into a [`Workout`].
///
/// Returns [`Error::NotAWorkout`] if the file contains no workout message.
pub fn read_workout(bytes: &[u8]) -> Result<Workout> {
    let records =
        fitparser::from_bytes(bytes).map_err(|e| Error::FitParse(e.to_string()))?;

    let mut name: Option<String> = None;
    let mut sport = Sport::Other(0);
    let mut found_workout = false;
    // Steps keyed by message_index so we can order them deterministically even
    // if records arrive out of order.
    let mut steps: Vec<(u32, WorkoutStep)> = Vec::new();

    for record in &records {
        match record.kind() {
            MesgNum::Workout => {
                found_workout = true;
                name = field_string(record, "wkt_name");
                if let Some(s) = field(record, "sport") {
                    sport = parse_sport(s);
                }
            }
            MesgNum::WorkoutStep => {
                let index = field(record, "message_index")
                    .and_then(value_to_i64)
                    .unwrap_or(steps.len() as i64) as u32;
                steps.push((index, parse_step(record)));
            }
            _ => {}
        }
    }

    if !found_workout {
        return Err(Error::NotAWorkout);
    }

    steps.sort_by_key(|(index, _)| *index);

    Ok(Workout {
        name,
        sport,
        steps: steps.into_iter().map(|(_, step)| step).collect(),
    })
}

/// Parse a single `workout_step` record into a [`WorkoutStep`].
fn parse_step(record: &FitDataRecord) -> WorkoutStep {
    let name = field_string(record, "wkt_step_name");

    let duration = parse_duration(record);
    // Repeat steps carry no target / intensity in the FIT model.
    let (target, intensity) = if matches!(duration, Duration::Repeat { .. }) {
        (Target::Open, Intensity::Active)
    } else {
        (parse_target(record), parse_intensity(record))
    };

    WorkoutStep {
        name,
        duration,
        target,
        intensity,
    }
}

fn parse_sport(value: &Value) -> Sport {
    match value {
        Value::String(s) => match s.as_str() {
            "cycling" => Sport::Cycling,
            "running" => Sport::Running,
            other => other
                .parse::<u8>()
                .map(Sport::Other)
                .unwrap_or(Sport::Other(0)),
        },
        other => match value_to_i64(other) {
            Some(1) => Sport::Running,
            Some(2) => Sport::Cycling,
            Some(v) => Sport::Other(v as u8),
            None => Sport::Other(0),
        },
    }
}

// Stable FIT field definition numbers (the profile renames polymorphic fields
// by resolved type, so we look these up by number rather than name).
const FIELD_DURATION_TYPE: u8 = 1;
const FIELD_DURATION_VALUE: u8 = 2;
const FIELD_TARGET_TYPE: u8 = 3;
const FIELD_TARGET_VALUE: u8 = 4;
const FIELD_CUSTOM_LOW: u8 = 5;
const FIELD_CUSTOM_HIGH: u8 = 6;
const FIELD_INTENSITY: u8 = 7;

fn parse_duration(record: &FitDataRecord) -> Duration {
    let name = duration_type_name(field_by_num(record, FIELD_DURATION_TYPE));
    match name.as_deref() {
        // `duration_time` is profile-scaled to seconds (float); convert to ms.
        Some("time") => Duration::Time(
            (duration_value_f64(record) * 1000.0).round() as u32,
        ),
        // `duration_distance` is profile-scaled to meters (float); convert to cm.
        Some("distance") => Duration::Distance(
            (duration_value_f64(record) * 100.0).round() as u32,
        ),
        Some("open") => Duration::Open,
        Some("repeat_until_steps_cmplt") => Duration::Repeat {
            // `duration_step` is the unscaled jump-back step index.
            from_step: field_by_num(record, FIELD_DURATION_VALUE)
                .and_then(value_to_i64)
                .unwrap_or(0) as u32,
            // The repetition count lives in `target_value` (alias `repeat_steps`).
            repetitions: field_by_num(record, FIELD_TARGET_VALUE)
                .and_then(value_to_i64)
                .unwrap_or(0) as u32,
        },
        // Unknown / other duration types fall back to Open.
        _ => Duration::Open,
    }
}

/// Read the (possibly profile-scaled, float-typed) `duration_value` field.
fn duration_value_f64(record: &FitDataRecord) -> f64 {
    field_by_num(record, FIELD_DURATION_VALUE)
        .and_then(value_to_f64)
        .unwrap_or(0.0)
}

/// Resolve the `duration_type` enum to its profile name, accepting both the
/// string and numeric encodings.
fn duration_type_name(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(s) => Some(s.clone()),
        other => match value_to_i64(other)? {
            0 => Some("time".to_owned()),
            1 => Some("distance".to_owned()),
            2 => Some("open".to_owned()),
            6 => Some("repeat_until_steps_cmplt".to_owned()),
            _ => None,
        },
    }
}

fn parse_target(record: &FitDataRecord) -> Target {
    let target_type = target_type_name(field_by_num(record, FIELD_TARGET_TYPE));
    // target_value referencing a zone (non-zero) is not yet supported.
    let target_value = field_by_num(record, FIELD_TARGET_VALUE).and_then(value_to_i64);
    let low = field_by_num(record, FIELD_CUSTOM_LOW).and_then(value_to_i64);
    let high = field_by_num(record, FIELD_CUSTOM_HIGH).and_then(value_to_i64);

    // When target_value is non-zero the step references a predefined zone.
    // TODO zone support: map zones to concrete ranges once we model them.
    let uses_custom = matches!(target_value, None | Some(0));

    match target_type.as_deref() {
        Some("power") if uses_custom => {
            Target::Power(decode_range(low, high, POWER_OFFSET))
        }
        Some("heart_rate") if uses_custom => {
            Target::HeartRate(decode_range(low, high, HR_OFFSET))
        }
        Some("cadence") if uses_custom => Target::Cadence(decode_range(low, high, 0)),
        _ => Target::Open,
    }
}

/// Resolve the `target_type` enum to its profile name.
fn target_type_name(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(s) => Some(s.clone()),
        other => match value_to_i64(other)? {
            0 => Some("speed".to_owned()),
            1 => Some("heart_rate".to_owned()),
            2 => Some("open".to_owned()),
            3 => Some("cadence".to_owned()),
            4 => Some("power".to_owned()),
            _ => None,
        },
    }
}

/// Decode a custom target low/high pair, subtracting the absolute-value offset.
///
/// Values below the offset reference a percentage zone rather than an absolute
/// value; we clamp those to 0 for now (TODO zone support).
fn decode_range(low: Option<i64>, high: Option<i64>, offset: i64) -> Range {
    let decode = |v: Option<i64>| -> u16 {
        let raw = v.unwrap_or(0);
        if raw >= offset {
            (raw - offset).clamp(0, u16::MAX as i64) as u16
        } else {
            // Percentage-based value; not represented as absolute. Keep raw so
            // we at least preserve the magnitude.
            raw.clamp(0, u16::MAX as i64) as u16
        }
    };
    Range::new(decode(low), decode(high))
}

fn parse_intensity(record: &FitDataRecord) -> Intensity {
    match field_by_num(record, FIELD_INTENSITY) {
        Some(Value::String(s)) => match s.as_str() {
            "active" => Intensity::Active,
            "rest" => Intensity::Rest,
            "warmup" => Intensity::Warmup,
            "cooldown" => Intensity::Cooldown,
            "recovery" => Intensity::Recovery,
            "interval" => Intensity::Interval,
            other => other
                .parse::<u8>()
                .map(Intensity::Other)
                .unwrap_or(Intensity::Active),
        },
        Some(other) => match value_to_i64(other) {
            Some(0) => Intensity::Active,
            Some(1) => Intensity::Rest,
            Some(2) => Intensity::Warmup,
            Some(3) => Intensity::Cooldown,
            Some(4) => Intensity::Recovery,
            Some(5) => Intensity::Interval,
            Some(v) => Intensity::Other(v as u8),
            None => Intensity::Active,
        },
        None => Intensity::Active,
    }
}

// --- field access helpers ---

/// Look up a field by its profile name, returning its value.
fn field<'a>(record: &'a FitDataRecord, name: &str) -> Option<&'a Value> {
    record
        .fields()
        .iter()
        .find(|f| f.name() == name)
        .map(|f| f.value())
}

/// Look up a field by its FIT field definition number. Used for polymorphic
/// fields whose profile *name* depends on the resolved type (e.g. field 2 is
/// `duration_time`, `duration_distance`, or `duration_step`).
fn field_by_num(record: &FitDataRecord, num: u8) -> Option<&Value> {
    record
        .fields()
        .iter()
        .find(|f| f.number() == num)
        .map(|f| f.value())
}

/// Look up a string-valued field.
fn field_string(record: &FitDataRecord, name: &str) -> Option<String> {
    match field(record, name)? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

/// Best-effort conversion of a numeric [`Value`] to `i64`.
fn value_to_i64(value: &Value) -> Option<i64> {
    match value {
        Value::SInt8(v) => Some(*v as i64),
        Value::UInt8(v) | Value::Byte(v) | Value::Enum(v) | Value::UInt8z(v) => {
            Some(*v as i64)
        }
        Value::SInt16(v) => Some(*v as i64),
        Value::UInt16(v) | Value::UInt16z(v) => Some(*v as i64),
        Value::SInt32(v) => Some(*v as i64),
        Value::UInt32(v) | Value::UInt32z(v) => Some(*v as i64),
        Value::SInt64(v) => Some(*v),
        Value::UInt64(v) | Value::UInt64z(v) => Some(*v as i64),
        Value::Float32(v) => Some(v.round() as i64),
        Value::Float64(v) => Some(v.round() as i64),
        _ => None,
    }
}

/// Best-effort conversion of a numeric [`Value`] to `f64` (used for
/// profile-scaled float fields like `duration_time`).
fn value_to_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Float32(v) => Some(*v as f64),
        Value::Float64(v) => Some(*v),
        other => value_to_i64(other).map(|v| v as f64),
    }
}
