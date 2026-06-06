//! FIT-independent domain model for a structured workout.
//!
//! This is the shared contract between the conversion logic ([`crate::convert`])
//! and the FIT reader/writer ([`read`]/[`write`]). The wire format (FIT) is an
//! implementation detail behind these types.

pub mod read;
pub mod write;
pub mod zwo;
mod fit_encode;

/// Power in watts.
pub type Watts = u16;
/// Heart rate in beats per minute.
pub type Bpm = u16;

/// A structured workout: an ordered list of steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workout {
    /// Workout name, if present.
    pub name: Option<String>,
    /// Sport the workout is intended for.
    pub sport: Sport,
    /// Ordered workout steps.
    pub steps: Vec<WorkoutStep>,
}

/// Sport associated with a workout (subset we care about).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sport {
    Cycling,
    Running,
    /// Any other / unknown sport, preserving the raw FIT value.
    Other(u8),
}

/// A single step in a workout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkoutStep {
    /// Step name, if present.
    pub name: Option<String>,
    /// How long the step lasts / what ends it.
    pub duration: Duration,
    /// The target the athlete should hold during the step.
    pub target: Target,
    /// Intensity classification (warmup, active, rest, ...).
    pub intensity: Intensity,
}

/// What terminates a workout step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Duration {
    /// Fixed time, in milliseconds (FIT stores durations in ms).
    Time(u32),
    /// Fixed distance, in centimeters (FIT stores distance in cm).
    Distance(u32),
    /// Lasts until manually advanced.
    Open,
    /// A repeat marker: jump back to `from_step` for `repetitions` total passes.
    Repeat { from_step: u32, repetitions: u32 },
}

/// The target an athlete should hold during a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Power range in watts.
    Power(Range),
    /// Heart-rate range in bpm.
    HeartRate(Range),
    /// Cadence range in rpm.
    Cadence(Range),
    /// No target (free).
    Open,
}

/// An inclusive low/high range for a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub low: u16,
    pub high: u16,
}

impl Range {
    pub fn new(low: u16, high: u16) -> Self {
        Self { low, high }
    }
}

/// Step intensity classification (matches FIT `intensity` enum).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intensity {
    Active,
    Rest,
    Warmup,
    Cooldown,
    Recovery,
    Interval,
    Other(u8),
}
