//! Crate-wide error type.

use thiserror::Error;

/// Errors produced while reading, converting, or writing workouts.
#[derive(Debug, Error)]
pub enum Error {
    /// The input bytes could not be parsed as a FIT file.
    #[error("failed to parse FIT file: {0}")]
    FitParse(String),

    /// The FIT file parsed, but contains no structured workout.
    #[error("FIT file is not a structured workout (no workout message found)")]
    NotAWorkout,

    /// Encoding the converted workout back to FIT bytes failed.
    #[error("failed to encode FIT file: {0}")]
    FitEncode(String),

    /// The input could not be parsed as a Zwift `.zwo` workout.
    #[error("failed to parse ZWO file: {0}")]
    ZwoParse(String),

    /// The athlete profile is missing or has out-of-range values.
    #[error("invalid athlete profile: {0}")]
    InvalidProfile(String),
}

/// Convenience alias for results in this crate.
pub type Result<T> = std::result::Result<T, Error>;
