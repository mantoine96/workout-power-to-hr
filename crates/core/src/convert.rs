//! Orchestrates conversion of a power-targeted [`Workout`] into a
//! heart-rate-targeted one using a [`PowerToHrModel`].
//!
//! Implemented by the model sub-agent.

use crate::model::PowerToHrModel;
use crate::workout::Workout;

/// The result of converting a workout: the rewritten workout plus any flags
/// raised for steps whose HR target is approximate (e.g. supra-threshold).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionReport {
    pub workout: Workout,
    pub flags: Vec<StepFlag>,
}

/// A note attached to a specific converted step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepFlag {
    pub step_index: usize,
    pub message: String,
}

/// Convert every power target in `workout` to a heart-rate target using `model`.
pub fn convert_workout(_workout: &Workout, _model: &impl PowerToHrModel) -> ConversionReport {
    todo!("implemented by the model sub-agent")
}
