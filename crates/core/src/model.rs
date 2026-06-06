//! Power-to-heart-rate conversion models.
//!
//! The trait keeps models swappable so a calibrated/regression model (from a
//! ramp test with simultaneous HR + power) can drop in later. The default
//! [`LthrAnchoredLinear`] is the recommended, roughly-scientifically-grounded
//! choice; [`RawKarvonenK`] keeps the user's original free-`k` formula for
//! comparison.
//!
//! Concrete implementations are provided by the model sub-agent.

use crate::athlete::AthleteProfile;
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

/// Turn a raw, unclamped HR value into an [`HrEstimate`], applying the shared
/// clamping / reliability / rounding rules used by both models.
///
/// `supra_threshold` is the model-specific HR-saturation condition (typically
/// `watts > ftp`).
fn finish(raw_hr: f64, fc_min: f64, fc_max: f64, supra_threshold: bool) -> HrEstimate {
    let clamped_hr = raw_hr.clamp(fc_min, fc_max);
    let clamped = clamped_hr != raw_hr;
    let reliable = !supra_threshold && !clamped;
    HrEstimate {
        bpm: clamped_hr.round() as Bpm,
        clamped,
        reliable,
    }
}

/// Recommended default model.
///
/// Maps power to HR by anchoring the line so that `hr(ftp) == lthr`:
///
/// ```text
/// hr = fc_min + (lthr - fc_min) * (watts / ftp)
/// ```
///
/// This is the Karvonen heart-rate-reserve map with `k` derived so the line
/// passes through `(ftp, lthr)`; the `(fc_max - fc_min)` term cancels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LthrAnchoredLinear {
    /// Resting / minimum heart rate, in bpm.
    pub fc_min: f64,
    /// Maximum heart rate, in bpm.
    pub fc_max: f64,
    /// Lactate threshold heart rate, in bpm.
    pub lthr: f64,
    /// Functional threshold power, in watts.
    pub ftp: f64,
}

impl LthrAnchoredLinear {
    /// Build the model from an athlete profile.
    pub fn from_profile(p: &AthleteProfile) -> Self {
        Self {
            fc_min: f64::from(p.fc_min),
            fc_max: f64::from(p.fc_max),
            lthr: f64::from(p.lthr),
            ftp: f64::from(p.ftp_w),
        }
    }
}

impl PowerToHrModel for LthrAnchoredLinear {
    fn target_hr(&self, watts: f64) -> HrEstimate {
        let raw_hr = self.fc_min + (self.lthr - self.fc_min) * (watts / self.ftp);
        finish(raw_hr, self.fc_min, self.fc_max, watts > self.ftp)
    }
}

/// The user's original free-`k` Karvonen formula, kept for comparison.
///
/// ```text
/// hr = fc_min + (fc_max - fc_min) * (watts / ftp) * k
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawKarvonenK {
    /// Resting / minimum heart rate, in bpm.
    pub fc_min: f64,
    /// Maximum heart rate, in bpm.
    pub fc_max: f64,
    /// Functional threshold power, in watts.
    pub ftp: f64,
    /// Free scaling coefficient.
    pub k: f64,
}

impl RawKarvonenK {
    /// Build the model from an athlete profile.
    ///
    /// Uses `p.k_override` when present, otherwise derives
    /// `k = (lthr - fc_min) / (fc_max - fc_min)` so the model matches
    /// [`LthrAnchoredLinear`] by default.
    pub fn from_profile(p: &AthleteProfile) -> Self {
        let fc_min = f64::from(p.fc_min);
        let fc_max = f64::from(p.fc_max);
        let k = p.k_override.unwrap_or_else(|| {
            let reserve = fc_max - fc_min;
            if reserve == 0.0 {
                0.0
            } else {
                (f64::from(p.lthr) - fc_min) / reserve
            }
        });
        Self {
            fc_min,
            fc_max,
            ftp: f64::from(p.ftp_w),
            k,
        }
    }
}

impl PowerToHrModel for RawKarvonenK {
    fn target_hr(&self, watts: f64) -> HrEstimate {
        let raw_hr = self.fc_min + (self.fc_max - self.fc_min) * (watts / self.ftp) * self.k;
        finish(raw_hr, self.fc_min, self.fc_max, watts > self.ftp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> AthleteProfile {
        AthleteProfile {
            ftp_w: 250,
            fc_max: 190,
            fc_min: 50,
            lthr: 170,
            k_override: None,
        }
    }

    #[test]
    fn anchored_passes_through_ftp_lthr() {
        let m = LthrAnchoredLinear::from_profile(&profile());
        assert_eq!(m.target_hr(m.ftp).bpm, 170);
    }

    #[test]
    fn anchored_is_monotonic() {
        let m = LthrAnchoredLinear::from_profile(&profile());
        let mut prev = 0u16;
        for w in [0.0, 50.0, 100.0, 150.0, 200.0, 250.0] {
            let bpm = m.target_hr(w).bpm;
            assert!(bpm >= prev, "bpm went down at {w}W: {bpm} < {prev}");
            prev = bpm;
        }
    }

    #[test]
    fn anchored_clamps_at_fc_max() {
        let m = LthrAnchoredLinear::from_profile(&profile());
        let est = m.target_hr(10_000.0);
        assert_eq!(est.bpm, 190);
        assert!(est.clamped);
        assert!(!est.reliable);
    }

    #[test]
    fn anchored_clamps_at_fc_min_for_zero_watts() {
        let m = LthrAnchoredLinear::from_profile(&profile());
        let est = m.target_hr(0.0);
        assert_eq!(est.bpm, 50);
        // 0W maps exactly to fc_min, so no clamping occurs.
        assert!(!est.clamped);
        assert!(est.reliable);
    }

    #[test]
    fn anchored_reliability_around_threshold() {
        let m = LthrAnchoredLinear::from_profile(&profile());
        assert!(m.target_hr(200.0).reliable, "sub-threshold should be reliable");
        assert!(m.target_hr(250.0).reliable, "at threshold should be reliable");
        assert!(
            !m.target_hr(260.0).reliable,
            "supra-threshold should be unreliable"
        );
    }

    #[test]
    fn raw_default_matches_anchored() {
        let p = profile();
        let raw = RawKarvonenK::from_profile(&p);
        let anchored = LthrAnchoredLinear::from_profile(&p);
        for w in [0.0, 75.0, 150.0, 225.0, 250.0] {
            assert_eq!(
                raw.target_hr(w),
                anchored.target_hr(w),
                "mismatch at {w}W"
            );
        }
    }

    #[test]
    fn raw_respects_k_override() {
        let p = AthleteProfile {
            k_override: Some(1.0),
            ..profile()
        };
        let raw = RawKarvonenK::from_profile(&p);
        assert_eq!(raw.k, 1.0);
        // hr = 50 + (190-50) * (250/250) * 1.0 = 190
        assert_eq!(raw.target_hr(250.0).bpm, 190);
    }
}
