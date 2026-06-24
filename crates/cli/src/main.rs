//! `workout` CLI: generate structured cycling workouts as FIT files.
//!
//! Built on top of `workout-core`'s [`build`] module: templates and a generic
//! JSON spec compile into the same [`Workout`] domain type that the existing
//! FIT writer and HR conversion already consume.
//!
//! [`build`]: workout_core::build
//! [`Workout`]: workout_core::workout::Workout

mod commands;
mod profile;

use clap::{Args, Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "workout",
    about = "Generate structured cycling workouts (power + HR FIT files).",
    version
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Show, set, or print the path to the athlete profile.
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },

    /// Rønnestad short-recovery intervals.
    ///
    /// Defaults: 3 sets × 13 reps of 30s @ 110% / 15s @ 60% FTP, 4min set rest.
    Ronnestad(commands::RonnestadArgs),

    /// Sweet-spot intervals (3 × 20min @ 88-93% FTP by default).
    SweetSpot(commands::IntervalCliArgs),

    /// Threshold intervals (4 × 8min @ 95-100% FTP by default).
    Threshold(commands::IntervalCliArgs),

    /// VO2max intervals (5 × 5min @ 110-115% FTP by default).
    Vo2max(commands::IntervalCliArgs),

    /// Compile a JSON spec from a file (or stdin with `-`) into a workout.
    Build(commands::BuildArgs),
}

#[derive(Subcommand, Debug)]
enum ProfileAction {
    /// Print the current profile.
    Show,
    /// Update profile fields. Pass any subset; unspecified fields keep their
    /// existing value (or fail if none is stored yet).
    Set(SetProfileArgs),
    /// Print the path of the profile config file.
    Path,
}

#[derive(Args, Debug)]
struct SetProfileArgs {
    /// Functional threshold power, in watts.
    #[arg(long)]
    ftp: Option<u16>,
    /// Maximum heart rate, in bpm.
    #[arg(long)]
    fc_max: Option<u16>,
    /// Resting heart rate, in bpm.
    #[arg(long)]
    fc_min: Option<u16>,
    /// Lactate threshold heart rate, in bpm.
    #[arg(long)]
    lthr: Option<u16>,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Profile { action } => match action {
            ProfileAction::Show => commands::profile_show(),
            ProfileAction::Set(args) => commands::profile_set(args.into()),
            ProfileAction::Path => commands::profile_path(),
        },
        Cmd::Ronnestad(args) => commands::run_ronnestad(args),
        Cmd::SweetSpot(args) => commands::run_sweet_spot(args),
        Cmd::Threshold(args) => commands::run_threshold(args),
        Cmd::Vo2max(args) => commands::run_vo2max(args),
        Cmd::Build(args) => commands::run_build(args),
    }
}

impl From<SetProfileArgs> for commands::ProfilePatch {
    fn from(a: SetProfileArgs) -> Self {
        commands::ProfilePatch {
            ftp: a.ftp,
            fc_max: a.fc_max,
            fc_min: a.fc_min,
            lthr: a.lthr,
        }
    }
}
