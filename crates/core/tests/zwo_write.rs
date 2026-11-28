//! Tests for [`write_zwo`], the inverse of [`read_zwo`].

use workout_core::workout::zwo::{read_zwo, write_zwo};
use workout_core::workout::{Duration, Intensity, Range, Sport, Target, Workout, WorkoutStep};

const FTP: u16 = 200;

fn step(seconds: u32, target: Target, intensity: Intensity) -> WorkoutStep {
    WorkoutStep {
        name: None,
        duration: Duration::Time(seconds * 1000),
        target,
        intensity,
    }
}

fn power(low: u16, high: u16) -> Target {
    Target::Power(Range::new(low, high))
}

fn repeat(from_step: u32, repetitions: u32) -> WorkoutStep {
    WorkoutStep {
        name: None,
        duration: Duration::Repeat {
            from_step,
            repetitions,
        },
        target: Target::Open,
        intensity: Intensity::Active,
    }
}

fn workout(steps: Vec<WorkoutStep>) -> Workout {
    Workout {
        name: Some("Test".to_owned()),
        sport: Sport::Cycling,
        steps,
    }
}

fn total_ms(w: &Workout) -> u64 {
    w.steps
        .iter()
        .map(|s| match s.duration {
            Duration::Time(ms) => u64::from(ms),
            _ => 0,
        })
        .sum()
}

#[test]
fn warmup_and_cooldown_keep_direction() {
    let w = workout(vec![
        step(600, power(100, 150), Intensity::Warmup),
        step(240, power(80, 120), Intensity::Cooldown),
    ]);
    let out = write_zwo(&w, FTP);
    assert!(
        out.contains(r#"<Warmup Duration="600" PowerLow="0.5" PowerHigh="0.75""#),
        "{out}"
    );
    assert!(
        out.contains(r#"<Cooldown Duration="240" PowerLow="0.6" PowerHigh="0.4""#),
        "{out}"
    );
}

#[test]
fn banded_steady_writes_midpoint() {
    let w = workout(vec![step(180, power(230, 250), Intensity::Active)]);
    let out = write_zwo(&w, FTP);
    assert!(
        out.contains(r#"<SteadyState Duration="180" Power="1.2""#),
        "{out}"
    );
}

#[test]
fn two_step_repeat_becomes_intervals_t() {
    let w = workout(vec![
        step(30, power(260, 260), Intensity::Interval),
        step(15, power(100, 100), Intensity::Recovery),
        repeat(0, 10),
    ]);
    let out = write_zwo(&w, FTP);
    assert!(
        out.contains(
            r#"<IntervalsT Repeat="10" OnDuration="30" OnPower="1.3" OffDuration="15" OffPower="0.5""#
        ),
        "{out}"
    );
    assert!(!out.contains("SteadyState"), "{out}");
}

#[test]
fn three_step_repeat_is_unrolled() {
    let w = workout(vec![
        step(60, power(200, 200), Intensity::Active),
        step(30, power(100, 100), Intensity::Recovery),
        step(45, power(150, 150), Intensity::Active),
        repeat(0, 2),
    ]);
    let out = write_zwo(&w, FTP);
    assert!(!out.contains("IntervalsT"), "{out}");
    assert_eq!(read_zwo(&out, FTP).unwrap().steps.len(), 6);
}

#[test]
fn open_target_is_free_ride() {
    let w = workout(vec![step(300, Target::Open, Intensity::Active)]);
    let out = write_zwo(&w, FTP);
    assert!(out.contains(r#"<FreeRide Duration="300""#), "{out}");
}

#[test]
fn name_is_escaped() {
    let mut w = workout(vec![step(60, Target::Open, Intensity::Active)]);
    w.name = Some("Hills & <Sprints>".to_owned());
    let out = write_zwo(&w, FTP);
    assert!(
        out.contains("<name>Hills &amp; &lt;Sprints&gt;</name>"),
        "{out}"
    );
}

#[test]
fn round_trips_through_read_zwo() {
    let w = workout(vec![
        step(600, power(100, 150), Intensity::Warmup),
        step(300, power(180, 180), Intensity::Active),
        step(30, power(260, 260), Intensity::Interval),
        step(15, power(100, 100), Intensity::Recovery),
        repeat(2, 3),
        step(240, power(80, 120), Intensity::Cooldown),
    ]);
    let back = read_zwo(&write_zwo(&w, FTP), FTP).unwrap();

    // Repeat markers are expanded on read, so compare durations only.
    assert_eq!(total_ms(&back), 600_000 + 300_000 + 3 * 45_000 + 240_000);
    assert_eq!(back.steps[0].target, power(100, 150));
    assert_eq!(back.steps[1].target, power(180, 180));
    // Cool-down falls in the file; the reader normalises to low <= high.
    assert_eq!(back.steps.last().unwrap().target, power(80, 120));
}
