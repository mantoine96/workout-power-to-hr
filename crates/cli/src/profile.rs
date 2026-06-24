//! XDG-located athlete profile (TOML).
//!
//! The full profile is a `workout_core::AthleteProfile`. We layer optional
//! flag overrides on top of whatever is stored on disk; missing required
//! fields surface as an error when a command needs them.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use workout_core::athlete::AthleteProfile;

/// On-disk shape. Every field is optional so a half-configured profile is
/// still readable; required fields are checked at use time.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct StoredProfile {
    pub ftp_w: Option<u16>,
    pub fc_max: Option<u16>,
    pub fc_min: Option<u16>,
    pub lthr: Option<u16>,
    pub k_override: Option<f64>,
}

impl StoredProfile {
    /// Apply flag overrides (any `Some` replaces the stored value).
    pub fn merged(
        &self,
        ftp: Option<u16>,
        fc_max: Option<u16>,
        fc_min: Option<u16>,
        lthr: Option<u16>,
    ) -> Self {
        Self {
            ftp_w: ftp.or(self.ftp_w),
            fc_max: fc_max.or(self.fc_max),
            fc_min: fc_min.or(self.fc_min),
            lthr: lthr.or(self.lthr),
            k_override: self.k_override,
        }
    }

    /// Promote to a validated [`AthleteProfile`].
    pub fn into_athlete(self) -> Result<AthleteProfile> {
        let ftp_w = self
            .ftp_w
            .ok_or_else(|| anyhow!("missing FTP — set it via `workout profile set --ftp ...` or pass --ftp"))?;
        let fc_max = self.fc_max.ok_or_else(|| anyhow!("missing FCmax"))?;
        let fc_min = self.fc_min.ok_or_else(|| anyhow!("missing FCmin"))?;
        let lthr = self.lthr.ok_or_else(|| anyhow!("missing LTHR"))?;
        let athlete = AthleteProfile {
            ftp_w,
            fc_max,
            fc_min,
            lthr,
            k_override: self.k_override,
        };
        athlete
            .validate()
            .map_err(|e| anyhow!("invalid profile: {e}"))?;
        Ok(athlete)
    }

    /// Promote without requiring HR fields — used when the caller has
    /// `--no-hr` and only needs FTP.
    pub fn into_power_only(self) -> Result<AthleteProfile> {
        let ftp_w = self
            .ftp_w
            .ok_or_else(|| anyhow!("missing FTP — set it via `workout profile set --ftp ...` or pass --ftp"))?;
        // Synthesise placeholder HR fields so the existing AthleteProfile shape
        // is satisfied. They are never consulted in the `--no-hr` path.
        Ok(AthleteProfile {
            ftp_w,
            fc_max: self.fc_max.unwrap_or(190),
            fc_min: self.fc_min.unwrap_or(50),
            lthr: self.lthr.unwrap_or(170),
            k_override: self.k_override,
        })
    }
}

pub fn config_path() -> Result<PathBuf> {
    // The env override exists so tests can point at a temp dir without
    // touching the user's real profile.
    if let Ok(p) = std::env::var("WORKOUT_CLI_CONFIG") {
        return Ok(PathBuf::from(p));
    }
    let dirs = ProjectDirs::from("dev", "workout", "workout-cli")
        .context("could not resolve XDG config directory")?;
    Ok(dirs.config_dir().join("profile.toml"))
}

pub fn load_or_default(path: &Path) -> Result<StoredProfile> {
    if !path.exists() {
        return Ok(StoredProfile::default());
    }
    let bytes = fs::read_to_string(path)
        .with_context(|| format!("reading profile from {}", path.display()))?;
    let stored: StoredProfile = toml::from_str(&bytes)
        .with_context(|| format!("parsing profile at {}", path.display()))?;
    Ok(stored)
}

pub fn save(path: &Path, stored: &StoredProfile) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("creating config dir {}", parent.display()))?;
    }
    let text = toml::to_string_pretty(stored).context("serializing profile")?;
    fs::write(path, text).with_context(|| format!("writing profile to {}", path.display()))?;
    Ok(())
}
