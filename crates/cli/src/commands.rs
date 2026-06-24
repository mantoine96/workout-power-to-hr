//! Subcommand handlers.
//!
//! Each generation command:
//!   1. Loads the stored athlete profile (XDG TOML), layers flag overrides.
//!   2. Calls a `workout_core::build::*` template / spec compiler.
//!   3. Writes `<slug>-power.fit` and (unless `--no-hr`) `<slug>-hr.fit` into
//!      the output directory, with the FIT writer's caller-injected timestamp
//!      so this binary remains free of wall-clock state outside [`fit_now`].

use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::time::{Duration as StdDuration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Context, Result};
use clap::Args;
use workout_core::athlete::AthleteProfile;
use workout_core::build::{
    compile_spec, parse_duration_str, parse_power_str, ronnestad, sweet_spot, threshold, vo2max,
    IntervalParams, PowerSpec, RonnestadParams, Spec, WarmupCooldown,
};
use workout_core::convert::convert_workout;
use workout_core::workout::{write::write_workout, Workout};

use crate::profile;

// --- Shared arg fragments ---------------------------------------------------

#[derive(Args, Debug, Clone)]
pub struct ProfileOverrides {
    /// Override stored FTP (watts).
    #[arg(long, global = false)]
    pub ftp: Option<u16>,
    /// Override stored FCmax (bpm).
    #[arg(long)]
    pub fc_max: Option<u16>,
    /// Override stored FCmin (bpm).
    #[arg(long)]
    pub fc_min: Option<u16>,
    /// Override stored LTHR (bpm).
    #[arg(long)]
    pub lthr: Option<u16>,
}

#[derive(Args, Debug, Clone)]
pub struct OutputArgs {
    /// Directory to write the FIT files into.
    #[arg(long, default_value = ".")]
    pub out_dir: PathBuf,
    /// Override the generated workout name.
    #[arg(long)]
    pub name: Option<String>,
    /// Skip the HR-converted variant; emit only the power-targeted FIT.
    #[arg(long)]
    pub no_hr: bool,
}

#[derive(Args, Debug, Clone)]
pub struct WarmupCooldownArgs {
    /// Warmup duration (e.g. `15min`, `5:00`). Zero disables the warmup.
    #[arg(long, value_parser = duration_value)]
    pub warmup: Option<StdDuration>,
    /// Cooldown duration (e.g. `10min`). Zero disables the cooldown.
    #[arg(long, value_parser = duration_value)]
    pub cooldown: Option<StdDuration>,
}

impl WarmupCooldownArgs {
    fn apply(&self, defaults: WarmupCooldown) -> WarmupCooldown {
        WarmupCooldown {
            warmup_dur: self.warmup.unwrap_or(defaults.warmup_dur),
            cooldown_dur: self.cooldown.unwrap_or(defaults.cooldown_dur),
            ..defaults
        }
    }
}

// --- Subcommand args -------------------------------------------------------

#[derive(Args, Debug, Clone)]
pub struct RonnestadArgs {
    /// Number of sets (default 3).
    #[arg(long)]
    pub sets: Option<u32>,
    /// Reps per set (default 13).
    #[arg(long)]
    pub reps: Option<u32>,
    /// `on` interval duration (default 30s).
    #[arg(long, value_parser = duration_value)]
    pub on: Option<StdDuration>,
    /// `off` interval duration (default 15s).
    #[arg(long, value_parser = duration_value)]
    pub off: Option<StdDuration>,
    /// On power (default `110%`).
    #[arg(long, value_parser = power_value)]
    pub on_power: Option<PowerSpec>,
    /// Off power (default `60%`).
    #[arg(long, value_parser = power_value)]
    pub off_power: Option<PowerSpec>,
    /// Rest between sets (default 4min).
    #[arg(long, value_parser = duration_value)]
    pub set_rest: Option<StdDuration>,
    /// Power during set rest (default `55%`).
    #[arg(long, value_parser = power_value)]
    pub set_rest_power: Option<PowerSpec>,

    #[command(flatten)]
    pub warmup_cooldown: WarmupCooldownArgs,
    #[command(flatten)]
    pub profile: ProfileOverrides,
    #[command(flatten)]
    pub output: OutputArgs,
}

#[derive(Args, Debug, Clone)]
pub struct IntervalCliArgs {
    /// Number of intervals.
    #[arg(long)]
    pub reps: Option<u32>,
    /// Interval duration (e.g. `8min`, `20min`).
    #[arg(long, value_parser = duration_value)]
    pub interval: Option<StdDuration>,
    /// Interval power. Single `95%` or range `95-100%`.
    #[arg(long, value_parser = power_value)]
    pub power: Option<PowerSpec>,
    /// Rest between intervals.
    #[arg(long, value_parser = duration_value)]
    pub rest: Option<StdDuration>,
    /// Power during rest (default `55%`).
    #[arg(long, value_parser = power_value)]
    pub rest_power: Option<PowerSpec>,

    #[command(flatten)]
    pub warmup_cooldown: WarmupCooldownArgs,
    #[command(flatten)]
    pub profile: ProfileOverrides,
    #[command(flatten)]
    pub output: OutputArgs,
}

#[derive(Args, Debug, Clone)]
pub struct BuildArgs {
    /// Path to a JSON spec file. Use `-` to read the spec from stdin.
    #[arg(long)]
    pub input: String,

    #[command(flatten)]
    pub profile: ProfileOverrides,
    #[command(flatten)]
    pub output: OutputArgs,
}

#[derive(Debug, Default)]
pub struct ProfilePatch {
    pub ftp: Option<u16>,
    pub fc_max: Option<u16>,
    pub fc_min: Option<u16>,
    pub lthr: Option<u16>,
}

// --- Profile subcommands ----------------------------------------------------

pub fn profile_show() -> Result<()> {
    let path = profile::config_path()?;
    if !path.exists() {
        println!("no profile at {}", path.display());
        return Ok(());
    }
    let stored = profile::load_or_default(&path)?;
    print!("{}", toml::to_string_pretty(&stored)?);
    println!("# (path: {})", path.display());
    Ok(())
}

pub fn profile_set(patch: ProfilePatch) -> Result<()> {
    let path = profile::config_path()?;
    let merged = profile::load_or_default(&path)?.merged(
        patch.ftp,
        patch.fc_max,
        patch.fc_min,
        patch.lthr,
    );
    profile::save(&path, &merged)?;
    println!("saved profile to {}", path.display());
    Ok(())
}

pub fn profile_path() -> Result<()> {
    println!("{}", profile::config_path()?.display());
    Ok(())
}

// --- Generation handlers ----------------------------------------------------

pub fn run_ronnestad(args: RonnestadArgs) -> Result<()> {
    let athlete = resolve_athlete(&args.profile, args.output.no_hr)?;

    let mut params = RonnestadParams::default();
    if let Some(v) = args.sets {
        params.sets = v;
    }
    if let Some(v) = args.reps {
        params.reps = v;
    }
    if let Some(v) = args.on {
        params.on_dur = v;
    }
    if let Some(v) = args.off {
        params.off_dur = v;
    }
    if let Some(p) = args.on_power {
        params.on_pct = power_to_pct(p, athlete.ftp_w);
    }
    if let Some(p) = args.off_power {
        params.off_pct = power_to_pct(p, athlete.ftp_w);
    }
    if let Some(v) = args.set_rest {
        params.set_rest_dur = v;
    }
    if let Some(p) = args.set_rest_power {
        params.set_rest_pct = power_to_pct(p, athlete.ftp_w);
    }
    params.warmup_cooldown = args.warmup_cooldown.apply(params.warmup_cooldown);

    let mut w = ronnestad(&athlete, params);
    apply_name_override(&mut w, args.output.name.as_deref());
    emit(&w, &athlete, &args.output)
}

pub fn run_sweet_spot(args: IntervalCliArgs) -> Result<()> {
    let athlete = resolve_athlete(&args.profile, args.output.no_hr)?;
    let mut params = workout_core::build::templates::sweet_spot_defaults();
    apply_interval_overrides(&mut params, &args, athlete.ftp_w);
    let mut w = sweet_spot(&athlete, params);
    apply_name_override(&mut w, args.output.name.as_deref());
    emit(&w, &athlete, &args.output)
}

pub fn run_threshold(args: IntervalCliArgs) -> Result<()> {
    let athlete = resolve_athlete(&args.profile, args.output.no_hr)?;
    let mut params = workout_core::build::templates::threshold_defaults();
    apply_interval_overrides(&mut params, &args, athlete.ftp_w);
    let mut w = threshold(&athlete, params);
    apply_name_override(&mut w, args.output.name.as_deref());
    emit(&w, &athlete, &args.output)
}

pub fn run_vo2max(args: IntervalCliArgs) -> Result<()> {
    let athlete = resolve_athlete(&args.profile, args.output.no_hr)?;
    let mut params = workout_core::build::templates::vo2max_defaults();
    apply_interval_overrides(&mut params, &args, athlete.ftp_w);
    let mut w = vo2max(&athlete, params);
    apply_name_override(&mut w, args.output.name.as_deref());
    emit(&w, &athlete, &args.output)
}

pub fn run_build(args: BuildArgs) -> Result<()> {
    let athlete = resolve_athlete(&args.profile, args.output.no_hr)?;
    let json = if args.input == "-" {
        let mut s = String::new();
        io::stdin()
            .read_to_string(&mut s)
            .context("reading spec from stdin")?;
        s
    } else {
        fs::read_to_string(&args.input).with_context(|| format!("reading spec at {}", args.input))?
    };
    let spec: Spec = serde_json::from_str(&json).context("parsing spec JSON")?;
    let mut w = compile_spec(&spec, &athlete).map_err(|e| anyhow!(e.to_string()))?;
    apply_name_override(&mut w, args.output.name.as_deref());
    emit(&w, &athlete, &args.output)
}

// --- Helpers ---------------------------------------------------------------

fn apply_interval_overrides(p: &mut IntervalParams, args: &IntervalCliArgs, ftp_w: u16) {
    if let Some(v) = args.reps {
        p.reps = v;
    }
    if let Some(v) = args.interval {
        p.interval_dur = v;
    }
    if let Some(power) = args.power {
        let (lo, hi) = power_to_pct_range(power, ftp_w);
        p.interval_low_pct = lo;
        p.interval_high_pct = hi;
    }
    if let Some(v) = args.rest {
        p.rest_dur = v;
    }
    if let Some(power) = args.rest_power {
        p.rest_pct = power_to_pct(power, ftp_w);
    }
    p.warmup_cooldown = args.warmup_cooldown.apply(p.warmup_cooldown);
}

fn apply_name_override(w: &mut Workout, name: Option<&str>) {
    if let Some(n) = name {
        w.name = Some(n.to_string());
    }
}

fn resolve_athlete(overrides: &ProfileOverrides, no_hr: bool) -> Result<AthleteProfile> {
    let path = profile::config_path()?;
    let stored = profile::load_or_default(&path)?.merged(
        overrides.ftp,
        overrides.fc_max,
        overrides.fc_min,
        overrides.lthr,
    );
    if no_hr {
        stored.into_power_only()
    } else {
        stored.into_athlete()
    }
}

fn emit(workout: &Workout, athlete: &AthleteProfile, out: &OutputArgs) -> Result<()> {
    fs::create_dir_all(&out.out_dir)
        .with_context(|| format!("creating output dir {}", out.out_dir.display()))?;

    let slug = slugify(workout.name.as_deref().unwrap_or("workout"));
    let ts = fit_now();

    let power_path = out.out_dir.join(format!("{slug}-power.fit"));
    let bytes = write_workout(workout, ts).map_err(|e| anyhow!("encoding power FIT: {e:?}"))?;
    fs::write(&power_path, &bytes)
        .with_context(|| format!("writing {}", power_path.display()))?;

    let mut summary = format!(
        "{}\n  steps: {}\n  duration: {}\n  power FIT: {}",
        workout.name.as_deref().unwrap_or("(unnamed)"),
        workout.steps.len(),
        format_total_duration(workout),
        power_path.display(),
    );

    if !out.no_hr {
        let model = athlete.anchored_model();
        let report = convert_workout(workout, &model);
        let hr_path = out.out_dir.join(format!("{slug}-hr.fit"));
        let hr_bytes =
            write_workout(&report.workout, ts).map_err(|e| anyhow!("encoding HR FIT: {e:?}"))?;
        fs::write(&hr_path, &hr_bytes)
            .with_context(|| format!("writing {}", hr_path.display()))?;
        summary.push_str(&format!("\n  HR FIT: {}", hr_path.display()));
        if !report.flags.is_empty() {
            summary.push_str("\n  HR notes:");
            for flag in &report.flags {
                summary.push_str(&format!("\n    - step {}: {}", flag.step_index, flag.message));
            }
        }
    }

    println!("{summary}");
    Ok(())
}

/// Total non-repeat time of the workout, as a `HH:MM` string. Repeat markers
/// inflate this in the unrolled head-unit view; we report the unrolled value
/// for readability.
fn format_total_duration(workout: &Workout) -> String {
    use workout_core::workout::Duration as D;
    // Compute the "unrolled" total: for each repeat marker, multiply the
    // duration of the steps from `from_step` up to the marker (exclusive) by
    // `repetitions`, then subtract the body's single-pass time we already
    // counted (we counted it once during the linear sum).
    let mut total_ms: u64 = 0;
    let mut step_ms: Vec<u64> = Vec::with_capacity(workout.steps.len());
    for s in &workout.steps {
        match s.duration {
            D::Time(ms) => {
                total_ms += u64::from(ms);
                step_ms.push(u64::from(ms));
            }
            D::Distance(_) | D::Open => step_ms.push(0),
            D::Repeat {
                from_step,
                repetitions,
            } => {
                step_ms.push(0);
                if repetitions > 1 {
                    let body: u64 = step_ms[from_step as usize..].iter().sum();
                    total_ms += body * u64::from(repetitions - 1);
                }
            }
        }
    }
    let secs = total_ms / 1000;
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

fn slugify(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut last_dash = true;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "workout".to_string()
    } else {
        trimmed
    }
}

fn power_to_pct(p: PowerSpec, ftp_w: u16) -> f32 {
    let (lo, hi) = power_to_pct_range(p, ftp_w);
    (lo + hi) / 2.0
}

fn power_to_pct_range(p: PowerSpec, ftp_w: u16) -> (f32, f32) {
    match p {
        PowerSpec::PctFtp { low_pct, high_pct } => (low_pct, high_pct),
        PowerSpec::Watts(r) => {
            let scale = 100.0 / f32::from(ftp_w);
            (f32::from(r.low) * scale, f32::from(r.high) * scale)
        }
    }
}

fn duration_value(s: &str) -> std::result::Result<StdDuration, String> {
    parse_duration_str(s).map_err(|e| e.to_string())
}

fn power_value(s: &str) -> std::result::Result<PowerSpec, String> {
    parse_power_str(s).map_err(|e| e.to_string())
}

/// FIT timestamp (seconds since the FIT epoch, 1989-12-31T00:00:00Z).
///
/// Falls back to 0 if the system clock is before the FIT epoch.
fn fit_now() -> u32 {
    const FIT_EPOCH_OFFSET: u64 = 631_065_600;
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    unix.saturating_sub(FIT_EPOCH_OFFSET) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_basics() {
        assert_eq!(slugify("Ronnestad 30/15"), "ronnestad-30-15");
        assert_eq!(slugify("--Threshold 4x8--"), "threshold-4x8");
        assert_eq!(slugify("!!!"), "workout");
    }

    #[test]
    fn pct_range_round_trip_for_watts() {
        let ps = PowerSpec::watts_range(266, 280);
        let (lo, hi) = power_to_pct_range(ps, 280);
        assert!((lo - 95.0).abs() < 0.5);
        assert!((hi - 100.0).abs() < 0.5);
    }
}
