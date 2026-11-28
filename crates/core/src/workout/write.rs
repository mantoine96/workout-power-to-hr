//! Encode a domain [`Workout`] into FIT workout-file bytes.
//!
//! `time_created` is injected by the caller (FIT epoch seconds, i.e. seconds
//! since 1989-12-31T00:00:00Z) so this crate stays free of wall-clock access.
//!
//! The encoder is hand-rolled (see [`super::fit_encode`]): the `fitparser`
//! dependency is read-only, and the `fit-rust` crate is unmaintained, so we
//! emit the small message subset a workout needs directly, following Garmin's
//! "Encoding Workout Files" cookbook.

use crate::error::Result;
use crate::workout::fit_encode::{encode_fit, Field, FieldValue, Message};
use crate::workout::{Duration, Intensity, Range, Sport, Target, Workout, WorkoutStep};

// --- Global message numbers (FIT profile) ---
const MESG_FILE_ID: u16 = 0;
const MESG_WORKOUT: u16 = 26;
const MESG_WORKOUT_STEP: u16 = 27;

// --- file_id field numbers ---
const FILE_ID_TYPE: u8 = 0;
const FILE_ID_MANUFACTURER: u8 = 1;
const FILE_ID_PRODUCT: u8 = 2;
const FILE_ID_SERIAL_NUMBER: u8 = 3;
const FILE_ID_TIME_CREATED: u8 = 4;

// --- workout field numbers ---
const WORKOUT_SPORT: u8 = 4;
const WORKOUT_CAPABILITIES: u8 = 5;
const WORKOUT_NUM_VALID_STEPS: u8 = 6;
const WORKOUT_WKT_NAME: u8 = 8;

// --- workout_step field numbers ---
const STEP_MESSAGE_INDEX: u8 = 254;
const STEP_WKT_STEP_NAME: u8 = 0;
const STEP_DURATION_TYPE: u8 = 1;
const STEP_DURATION_VALUE: u8 = 2;
const STEP_TARGET_TYPE: u8 = 3;
const STEP_TARGET_VALUE: u8 = 4;
const STEP_CUSTOM_TARGET_VALUE_LOW: u8 = 5;
const STEP_CUSTOM_TARGET_VALUE_HIGH: u8 = 6;
const STEP_INTENSITY: u8 = 7;

// --- file enum: workout ---
const FILE_TYPE_WORKOUT: u8 = 5;

// --- Encoding offsets (FIT custom target value encoding) ---
/// Absolute watts are stored as `watts + 1000` (0..1000 are % FTP zones).
const POWER_OFFSET: u32 = 1000;
/// Absolute bpm are stored as `bpm + 100` (0..100 are % max-HR zones).
const HR_OFFSET: u32 = 100;

// --- Maximum FIT string field width (including trailing NUL) ---
const MAX_NAME_LEN: u8 = 16;
// The workout name has its own, wider field so session titles stay readable.
const MAX_WORKOUT_NAME_LEN: u8 = 64;

/// Encode `workout` into FIT bytes suitable for a head unit.
pub fn write_workout(workout: &Workout, time_created: u32) -> Result<Vec<u8>> {
    let mut messages = Vec::with_capacity(2 + workout.steps.len());

    messages.push(file_id_message(time_created));
    messages.push(workout_message(workout));

    for (index, step) in workout.steps.iter().enumerate() {
        messages.push(workout_step_message(index as u32, step));
    }

    Ok(encode_fit(&messages))
}

fn file_id_message(time_created: u32) -> Message {
    Message::new(
        MESG_FILE_ID,
        vec![
            Field::new(FILE_ID_TYPE, FieldValue::Enum(FILE_TYPE_WORKOUT)),
            // 255 = "development"/unknown manufacturer (`manufacturer::development`).
            Field::new(FILE_ID_MANUFACTURER, FieldValue::UInt16(255)),
            Field::new(FILE_ID_PRODUCT, FieldValue::UInt16(0)),
            Field::new(FILE_ID_SERIAL_NUMBER, FieldValue::UInt32z(0)),
            Field::new(FILE_ID_TIME_CREATED, FieldValue::UInt32(time_created)),
        ],
    )
}

fn workout_message(workout: &Workout) -> Message {
    let mut fields = vec![
        Field::new(WORKOUT_SPORT, FieldValue::Enum(sport_to_fit(workout.sport))),
        // capabilities: 0x20 = workout capability bit (`workout_capabilities::tcx`
        // bit is unused here; 0 is also accepted, but we mark it as a workout).
        Field::new(WORKOUT_CAPABILITIES, FieldValue::UInt32z(0x00000020)),
        Field::new(
            WORKOUT_NUM_VALID_STEPS,
            FieldValue::UInt16(workout.steps.len() as u16),
        ),
    ];
    if let Some(name) = &workout.name {
        fields.push(Field::new(WORKOUT_WKT_NAME, string_field(name, MAX_WORKOUT_NAME_LEN)));
    }
    Message::new(MESG_WORKOUT, fields)
}

fn workout_step_message(index: u32, step: &WorkoutStep) -> Message {
    let mut fields = vec![Field::new(
        STEP_MESSAGE_INDEX,
        FieldValue::UInt16(index as u16),
    )];

    if let Some(name) = &step.name {
        fields.push(Field::new(STEP_WKT_STEP_NAME, string_field(name, MAX_NAME_LEN)));
    }

    // Repeat steps are encoded differently from "normal" steps: the shared
    // `duration_value` slot holds the jump-back step index and the shared
    // `target_value` slot holds the repetition count. There is no target or
    // custom value pair on a repeat step.
    if let Duration::Repeat {
        from_step,
        repetitions,
    } = step.duration
    {
        // duration_type = repeat_until_steps_cmplt (6).
        fields.push(Field::new(STEP_DURATION_TYPE, FieldValue::Enum(6)));
        fields.push(Field::new(STEP_DURATION_VALUE, FieldValue::UInt32(from_step)));
        fields.push(Field::new(STEP_TARGET_VALUE, FieldValue::UInt32(repetitions)));
        return Message::new(MESG_WORKOUT_STEP, fields);
    }

    let (duration_type, duration_value) = duration_to_fit(step.duration);
    fields.push(Field::new(STEP_DURATION_TYPE, FieldValue::Enum(duration_type)));
    fields.push(Field::new(STEP_DURATION_VALUE, FieldValue::UInt32(duration_value)));

    let (target_type, low, high) = target_to_fit(step.target);
    fields.push(Field::new(STEP_TARGET_TYPE, FieldValue::Enum(target_type)));
    // target_value = 0 tells devices to use the custom low/high pair rather
    // than a predefined zone.
    fields.push(Field::new(STEP_TARGET_VALUE, FieldValue::UInt32(0)));
    fields.push(Field::new(STEP_CUSTOM_TARGET_VALUE_LOW, FieldValue::UInt32(low)));
    fields.push(Field::new(STEP_CUSTOM_TARGET_VALUE_HIGH, FieldValue::UInt32(high)));

    fields.push(Field::new(
        STEP_INTENSITY,
        FieldValue::Enum(intensity_to_fit(step.intensity)),
    ));

    Message::new(MESG_WORKOUT_STEP, fields)
}

/// Build a fixed-width string field (truncated/padded to `size`).
fn string_field(text: &str, size: u8) -> FieldValue {
    FieldValue::String {
        text: text.to_owned(),
        size,
    }
}

fn sport_to_fit(sport: Sport) -> u8 {
    match sport {
        Sport::Cycling => 2,
        Sport::Running => 1,
        Sport::Other(v) => v,
    }
}

/// Map a non-repeat domain duration to `(duration_type, duration_value)`.
///
/// FIT `wkt_step_duration` enum: time=0, distance=1, open=2. `Repeat` is
/// handled separately in [`workout_step_message`] (it uses the shared
/// duration/target slots differently) and never reaches this function.
fn duration_to_fit(duration: Duration) -> (u8, u32) {
    match duration {
        Duration::Time(ms) => (0, ms),
        Duration::Distance(cm) => (1, cm),
        Duration::Open => (2, 0),
        // Encoded by `workout_step_message` before this is called; map to a
        // safe default so the match stays exhaustive.
        Duration::Repeat { from_step, .. } => (6, from_step),
    }
}

/// Map a domain target to `(target_type, custom_low, custom_high)` with the
/// FIT encoding offsets re-applied.
///
/// FIT `wkt_step_target` enum: speed=0, heart_rate=1, open=2, cadence=3,
/// power=4.
fn target_to_fit(target: Target) -> (u8, u32, u32) {
    match target {
        Target::Power(Range { low, high }) => {
            (4, low as u32 + POWER_OFFSET, high as u32 + POWER_OFFSET)
        }
        Target::HeartRate(Range { low, high }) => {
            (1, low as u32 + HR_OFFSET, high as u32 + HR_OFFSET)
        }
        Target::Cadence(Range { low, high }) => (3, low as u32, high as u32),
        Target::Open => (2, 0, 0),
    }
}

fn intensity_to_fit(intensity: Intensity) -> u8 {
    match intensity {
        Intensity::Active => 0,
        Intensity::Rest => 1,
        Intensity::Warmup => 2,
        Intensity::Cooldown => 3,
        Intensity::Recovery => 4,
        Intensity::Interval => 5,
        Intensity::Other(v) => v,
    }
}
