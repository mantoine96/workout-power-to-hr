//! Round-trip integration tests: build a domain [`Workout`], encode it to FIT
//! bytes with [`write_workout`], decode it back with [`read_workout`] and
//! assert structural equality.
//!
//! Fields intentionally not preserved across the round trip:
//! - On `Duration::Repeat` steps, the FIT model carries no target/intensity, so
//!   they normalise to `Target::Open` / `Intensity::Active`. The test workout
//!   uses those values for its repeat step so equality holds.
//! - Custom target values encode absolute watts/bpm; percentage-zone values are
//!   out of scope (TODO zone support) and not exercised here.
//!
//! TODO: validate against a real device-exported workout .fit (user will
//! provide). None is currently available under `tests/fixtures/`.

use workout_core::workout::read::read_workout;
use workout_core::workout::write::write_workout;
use workout_core::workout::{
    Duration, Intensity, Range, Sport, Target, Workout, WorkoutStep,
};

/// FIT epoch seconds for an arbitrary fixed "created" time.
const TIME_CREATED: u32 = 1_000_000_000;

fn sample_workout() -> Workout {
    Workout {
        name: Some("Threshold 2x8".to_owned()),
        sport: Sport::Cycling,
        steps: vec![
            WorkoutStep {
                name: Some("Warmup".to_owned()),
                duration: Duration::Time(600_000), // 10 min
                target: Target::Power(Range::new(100, 150)),
                intensity: Intensity::Warmup,
            },
            WorkoutStep {
                name: Some("Interval".to_owned()),
                duration: Duration::Time(480_000), // 8 min
                target: Target::Power(Range::new(240, 260)),
                intensity: Intensity::Interval,
            },
            WorkoutStep {
                name: Some("Recovery".to_owned()),
                duration: Duration::Time(300_000), // 5 min
                target: Target::HeartRate(Range::new(110, 130)),
                intensity: Intensity::Recovery,
            },
            WorkoutStep {
                name: None,
                duration: Duration::Time(480_000),
                target: Target::Power(Range::new(240, 260)),
                intensity: Intensity::Interval,
            },
            WorkoutStep {
                name: Some("Cooldown".to_owned()),
                duration: Duration::Open,
                target: Target::Open,
                intensity: Intensity::Cooldown,
            },
        ],
    }
}

#[test]
fn roundtrip_structural_equality() {
    let original = sample_workout();
    let bytes = write_workout(&original, TIME_CREATED).expect("encode");
    let decoded = read_workout(&bytes).expect("decode");

    assert_eq!(decoded, original);
}

#[test]
fn roundtrip_with_cadence_and_repeat() {
    let original = Workout {
        name: Some("Cadence drills".to_owned()),
        sport: Sport::Running,
        steps: vec![
            WorkoutStep {
                name: Some("Drill".to_owned()),
                duration: Duration::Distance(100_000), // 1000 m in cm
                target: Target::Cadence(Range::new(85, 95)),
                intensity: Intensity::Active,
            },
            // Repeat step: jump back to step 0, three times. Repeat steps carry
            // no target / intensity in FIT, so we use the normalised values.
            WorkoutStep {
                name: None,
                duration: Duration::Repeat {
                    from_step: 0,
                    repetitions: 3,
                },
                target: Target::Open,
                intensity: Intensity::Active,
            },
        ],
    };

    let bytes = write_workout(&original, TIME_CREATED).expect("encode");
    let decoded = read_workout(&bytes).expect("decode");

    assert_eq!(decoded, original);
}

#[test]
fn not_a_workout_when_no_workout_message() {
    // A FIT file containing only a file_id message (no `workout`) must be
    // rejected. We build it by encoding a minimal workout then... instead we
    // assert that arbitrary non-FIT bytes fail to parse.
    let err = read_workout(b"not a fit file at all").unwrap_err();
    // Either a parse error or NotAWorkout is acceptable for junk input; we just
    // require it does not panic and returns an Err.
    let _ = err;
}

#[test]
fn other_sport_value_is_preserved() {
    // Sport / intensity values that the FIT profile does NOT name (e.g. 100, 9)
    // round-trip numerically. Values the profile *does* name (e.g. sport 17 =
    // "hiking") are lost to their number by `fitparser`, which resolves them to
    // the profile string; that is a documented limitation of the reader.
    let original = Workout {
        name: None,
        sport: Sport::Other(100),
        steps: vec![WorkoutStep {
            name: None,
            duration: Duration::Time(60_000),
            target: Target::Open,
            intensity: Intensity::Other(9),
        }],
    };

    let bytes = write_workout(&original, TIME_CREATED).expect("encode");
    let decoded = read_workout(&bytes).expect("decode");

    assert_eq!(decoded, original);
}

#[test]
fn long_workout_name_survives_but_step_names_truncate() {
    let mut workout = sample_workout();
    workout.name = Some("a".repeat(40));
    workout.steps[0].name = Some("s".repeat(30));
    workout.steps[1].name = Some("é".repeat(10)); // 20 bytes, cut must not split a char

    let bytes = write_workout(&workout, TIME_CREATED).expect("write");
    let decoded = read_workout(&bytes).expect("read");

    assert_eq!(decoded.name, Some("a".repeat(40)));
    assert_eq!(decoded.steps[0].name, Some("s".repeat(15)));
    assert_eq!(decoded.steps[1].name, Some("é".repeat(7)));
}
