//! Parse a structured workout FIT file into the domain [`Workout`] model.
//!
//! Implemented by the FIT I/O sub-agent (using the `fitparser` crate).

use crate::error::Result;
use crate::workout::Workout;

/// Decode FIT `bytes` into a [`Workout`].
///
/// Returns [`crate::Error::NotAWorkout`] if the file contains no workout message.
pub fn read_workout(_bytes: &[u8]) -> Result<Workout> {
    todo!("implemented by the FIT I/O sub-agent")
}
