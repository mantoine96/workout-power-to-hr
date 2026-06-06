//! Encode a domain [`Workout`] into FIT workout-file bytes.
//!
//! Implemented by the FIT I/O sub-agent. `time_created` is injected by the
//! caller (FIT epoch seconds) so this crate stays free of wall-clock access.

use crate::error::Result;
use crate::workout::Workout;

/// Encode `workout` into FIT bytes suitable for a head unit.
pub fn write_workout(_workout: &Workout, _time_created: u32) -> Result<Vec<u8>> {
    todo!("implemented by the FIT I/O sub-agent")
}
