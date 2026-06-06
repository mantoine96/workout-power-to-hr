//! Power-to-heart-rate conversion models.
//!
//! The trait keeps models swappable so a calibrated/regression model (from a
//! ramp test with simultaneous HR + power) can drop in later. The default
//! [`LthrAnchoredLinear`] is the recommended, roughly-scientifically-grounded
//! choice; [`RawKarvonenK`] keeps the user's original free-`k` formula for
//! comparison.
//!
//! Concrete implementations are provided by the model sub-agent.

use crate::workout::Bpm;

/// The estimated heart-rate target for a given power, with reliability flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HrEstimate {
    /// Estimated target heart rate, in bpm.
    pub bpm: Bpm,
    /// True if the value was clamped to the `[FCmin, FCmax]` range.
    pub clamped: bool,
    /// False when the estimate is in the HR-saturation region (W > FTP) and
    /// should be treated as approximate.
    pub reliable: bool,
}

/// Maps a power output (watts) to a target heart rate (bpm).
pub trait PowerToHrModel {
    /// Convert a single power value to a heart-rate estimate.
    fn target_hr(&self, watts: f64) -> HrEstimate;
}
