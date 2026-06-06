//! Athlete profile (FTP, FCmax, FCmin, LTHR, optional k override).
//!
//! Implemented by the model sub-agent. Must derive `serde::{Serialize,
//! Deserialize}` so binding layers can persist it (localStorage / Android prefs).

use serde::{Deserialize, Serialize};

use crate::model::{LthrAnchoredLinear, RawKarvonenK};
use crate::{Error, Result};

/// An athlete's physiological anchors used to build a [`PowerToHrModel`].
///
/// [`PowerToHrModel`]: crate::model::PowerToHrModel
// NOTE: `Eq` cannot be derived because `k_override: Option<f64>` and `f64`
// does not implement `Eq`. We provide `PartialEq` instead.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AthleteProfile {
    /// Functional threshold power, in watts.
    pub ftp_w: u16,
    /// Maximum heart rate, in bpm.
    pub fc_max: u16,
    /// Resting / minimum heart rate, in bpm.
    pub fc_min: u16,
    /// Lactate threshold heart rate, in bpm.
    pub lthr: u16,
    /// Optional free `k` for the raw Karvonen model. When `None`, a default is
    /// derived so the raw model matches the anchored model.
    pub k_override: Option<f64>,
}

impl AthleteProfile {
    /// Validate the profile's invariants.
    ///
    /// Requires `ftp_w > 0` and `0 < fc_min < lthr < fc_max`.
    pub fn validate(&self) -> Result<()> {
        if self.ftp_w == 0 {
            return Err(Error::InvalidProfile("FTP must be greater than 0".into()));
        }
        if self.fc_min == 0 {
            return Err(Error::InvalidProfile(
                "FCmin must be greater than 0".into(),
            ));
        }
        if self.fc_min >= self.lthr {
            return Err(Error::InvalidProfile(format!(
                "FCmin ({}) must be less than LTHR ({})",
                self.fc_min, self.lthr
            )));
        }
        if self.lthr >= self.fc_max {
            return Err(Error::InvalidProfile(format!(
                "LTHR ({}) must be less than FCmax ({})",
                self.lthr, self.fc_max
            )));
        }
        Ok(())
    }

    /// Build the recommended LTHR-anchored linear model from this profile.
    pub fn anchored_model(&self) -> LthrAnchoredLinear {
        LthrAnchoredLinear::from_profile(self)
    }

    /// Build the raw free-`k` Karvonen model from this profile.
    pub fn raw_model(&self) -> RawKarvonenK {
        RawKarvonenK::from_profile(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid() -> AthleteProfile {
        AthleteProfile {
            ftp_w: 250,
            fc_max: 190,
            fc_min: 50,
            lthr: 170,
            k_override: None,
        }
    }

    #[test]
    fn accepts_valid_profile() {
        assert!(valid().validate().is_ok());
    }

    #[test]
    fn rejects_zero_ftp() {
        let p = AthleteProfile { ftp_w: 0, ..valid() };
        assert!(matches!(p.validate(), Err(Error::InvalidProfile(_))));
    }

    #[test]
    fn rejects_zero_fc_min() {
        let p = AthleteProfile { fc_min: 0, ..valid() };
        assert!(matches!(p.validate(), Err(Error::InvalidProfile(_))));
    }

    #[test]
    fn rejects_fc_min_ge_lthr() {
        let p = AthleteProfile {
            fc_min: 170,
            lthr: 170,
            ..valid()
        };
        assert!(matches!(p.validate(), Err(Error::InvalidProfile(_))));

        let p = AthleteProfile {
            fc_min: 175,
            lthr: 170,
            ..valid()
        };
        assert!(matches!(p.validate(), Err(Error::InvalidProfile(_))));
    }

    #[test]
    fn rejects_lthr_ge_fc_max() {
        let p = AthleteProfile {
            lthr: 190,
            fc_max: 190,
            ..valid()
        };
        assert!(matches!(p.validate(), Err(Error::InvalidProfile(_))));
    }
}
