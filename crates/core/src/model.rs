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

/// The estimated heart-rate target for a given power.
///
/// `bpm` is the model's point estimate; `low`/`high` bracket it with a
/// confidence band that captures unmodeled effects (anchor uncertainty,
/// cardiac drift, day-to-day variability). All three values are rounded
/// integers and clamped to `[fc_min, fc_max]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HrEstimate {
    /// Point estimate, in bpm.
    pub bpm: Bpm,
    /// Lower bound of the target band, in bpm.
    pub low: Bpm,
    /// Upper bound of the target band, in bpm.
    pub high: Bpm,
    /// True if the **point estimate** was clamped to `[FCmin, FCmax]`. The
    /// band edges may clamp independently at very low/high intensity — that
    /// is structurally normal and does not flip this flag.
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

/// Half-width, in bpm, of the confidence band around the point estimate.
///
/// The point estimate `hr ≈ fc_min + (lthr - fc_min) · (W/FTP)` has two
/// dominant unmodeled error sources:
///
/// 1. **Floor (~3 bpm)** — irreducible day-to-day variability, cardiac drift,
///    and HR sensor noise, present even at rest.
/// 2. **Anchor uncertainty propagated through the linear model** — `dhr/dlthr
///    = W/FTP`, so a ~5 bpm uncertainty in LTHR contributes up to ~5 bpm at
///    FTP and scales linearly with intensity. We encode this as `0.04 · HRR ·
///    min(W/FTP, 1)` ≈ 5–6 bpm at FTP for a typical HRR ≈ 140.
///
/// Above FTP the linear model itself breaks down (HR decouples / saturates),
/// so add another `max(2, 0.03 · HRR)` bpm of slop on top.
fn band_half_width_bpm(watts: f64, fc_min: f64, fc_max: f64, ftp: f64) -> f64 {
    let hrr = (fc_max - fc_min).max(0.0);
    let intensity = (watts / ftp).clamp(0.0, 1.0);
    let base = 3.0_f64.max(0.04 * hrr * intensity);
    if watts > ftp {
        base + 2.0_f64.max(0.03 * hrr)
    } else {
        base
    }
}

/// Turn a raw, unclamped HR value into an [`HrEstimate`], applying the shared
/// band / clamping / reliability / rounding rules used by both models.
///
/// `supra_threshold` is the model-specific HR-saturation condition (typically
/// `watts > ftp`).
fn finish(
    raw_hr: f64,
    watts: f64,
    fc_min: f64,
    fc_max: f64,
    ftp: f64,
    supra_threshold: bool,
) -> HrEstimate {
    let half = band_half_width_bpm(watts, fc_min, fc_max, ftp);
    let raw_low = raw_hr - half;
    let raw_high = raw_hr + half;

    let clamped_hr = raw_hr.clamp(fc_min, fc_max);
    let clamped_low = raw_low.clamp(fc_min, fc_max);
    let clamped_high = raw_high.clamp(fc_min, fc_max);
    // Only flag clamping of the point estimate — band edges touching the
    // physiological bounds is structurally normal at the extremes of the
    // power range and does not indicate an unreliable prescription.
    let clamped = clamped_hr != raw_hr;
    let reliable = !supra_threshold && !clamped;

    HrEstimate {
        bpm: clamped_hr.round() as Bpm,
        low: clamped_low.round() as Bpm,
        high: clamped_high.round() as Bpm,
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
        finish(
            raw_hr,
            watts,
            self.fc_min,
            self.fc_max,
            self.ftp,
            watts > self.ftp,
        )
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
        finish(
            raw_hr,
            watts,
            self.fc_min,
            self.fc_max,
            self.ftp,
            watts > self.ftp,
        )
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
        assert_eq!(est.high, 190);
        assert!(est.clamped);
        assert!(!est.reliable);
    }

    #[test]
    fn anchored_clamps_at_fc_min_for_zero_watts() {
        let m = LthrAnchoredLinear::from_profile(&profile());
        let est = m.target_hr(0.0);
        assert_eq!(est.bpm, 50);
        // 0W: point estimate sits exactly on fc_min (no clamping of the
        // point), but the band's lower half is below fc_min so the `low` edge
        // gets clamped to fc_min — that is normal and does not flip flags.
        assert_eq!(est.low, 50);
        assert!(est.high > est.bpm, "band has a non-zero upper half");
        assert!(!est.clamped);
        assert!(est.reliable);
    }

    #[test]
    fn anchored_reliability_around_threshold() {
        let m = LthrAnchoredLinear::from_profile(&profile());
        // 200W: well within the linear region, band entirely inside
        // [fc_min, fc_max], reliable.
        assert!(m.target_hr(200.0).reliable, "sub-threshold should be reliable");
        // At FTP the upper band edge reaches lthr+~6 = 176, still well below
        // fc_max=190, so no clamping and reliable=true.
        assert!(m.target_hr(250.0).reliable, "at threshold should be reliable");
        assert!(
            !m.target_hr(260.0).reliable,
            "supra-threshold should be unreliable"
        );
    }

    #[test]
    fn band_widens_with_intensity() {
        let m = LthrAnchoredLinear::from_profile(&profile());
        // HRR = 140, so 0.04 * 140 = 5.6 bpm/FTP slope, floor 3 bpm.
        let easy = m.target_hr(60.0);
        let hard = m.target_hr(250.0);

        let easy_width = easy.high - easy.low;
        let hard_width = hard.high - hard.low;
        assert!(
            hard_width > easy_width,
            "band at FTP ({hard_width}) should be wider than easy spin ({easy_width})"
        );
        // At FTP we expect ±5-6 bpm → 10-12 bpm total.
        assert!(
            (10..=12).contains(&hard_width),
            "band at FTP was {hard_width} bpm, expected 10-12"
        );
        // At 60W (~24% FTP) the slope term is below the floor of 3 bpm.
        assert_eq!(easy_width, 6);
    }

    #[test]
    fn band_widens_further_above_ftp() {
        let m = LthrAnchoredLinear::from_profile(&profile());
        // 110% FTP: model unreliable; band gets an extra max(2, 0.03 * HRR).
        // For HRR=140 that's max(2, 4.2) ≈ 4 bpm on top of the at-FTP band.
        let at_ftp = m.target_hr(250.0);
        let supra = m.target_hr(275.0);
        let supra_half = (supra.high - supra.low) / 2;
        let ftp_half = (at_ftp.high - at_ftp.low) / 2;
        assert!(
            supra_half >= ftp_half + 3,
            "supra-threshold band ({supra_half} half-width) should add ≥3 bpm on top of at-FTP ({ftp_half})"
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
