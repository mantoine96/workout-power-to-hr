//! Tests against real Zwift `.zwo` exports and a real device `.fit` workout.

use workout_core::athlete::AthleteProfile;
use workout_core::convert::convert_workout;
use workout_core::workout::read::read_workout;
use workout_core::workout::write::write_workout;
use workout_core::workout::zwo::read_zwo;
use workout_core::workout::{Sport, Target};

const FTP: u16 = 250;

fn profile() -> AthleteProfile {
    AthleteProfile {
        ftp_w: FTP,
        fc_max: 190,
        fc_min: 50,
        lthr: 170,
        k_override: None,
    }
}

#[test]
fn parses_3x15_ftp_intervals() {
    let xml = include_str!("fixtures/3x15 FTP Intervals (1).zwo");
    let w = read_zwo(xml, FTP).expect("parse");
    assert_eq!(w.sport, Sport::Cycling);
    assert_eq!(w.name.as_deref(), Some("3x15 FTP Intervals (1)"));
    // Warmup + 7 SteadyState + Cooldown.
    assert_eq!(w.steps.len(), 9);
    // The three 15-minute FTP efforts are Power="1" => 250 W.
    assert_eq!(w.steps[2].target, Target::Power(workout_range(250, 250)));
}

#[test]
fn parses_sprint_test_ramps() {
    let xml = include_str!("fixtures/Sprint test.zwo");
    let w = read_zwo(xml, FTP).expect("parse");
    // Warmup + 10 SteadyState + 10 Ramp + Cooldown.
    assert_eq!(w.steps.len(), 22);
    // Sprint ramps peak at ~300% FTP; a ramp becomes a power range.
    assert!(w
        .steps
        .iter()
        .any(|s| matches!(s.target, Target::Power(r) if r.high >= 700)));
}

#[test]
fn parses_pedaling_drills_with_freeride() {
    let xml = include_str!("fixtures/Pedaling Drills (1).zwo");
    let w = read_zwo(xml, FTP).expect("parse");
    // Warmup + 6 SteadyState + FreeRide + Cooldown.
    assert_eq!(w.steps.len(), 9);
    // The drill block is a FreeRide => no target.
    assert!(w.steps.iter().any(|s| s.target == Target::Open));
}

#[test]
fn zwo_converts_and_encodes_to_fit() {
    let xml = include_str!("fixtures/3x15 FTP Intervals (1).zwo");
    let w = read_zwo(xml, FTP).expect("parse");
    let report = convert_workout(&w, &profile().anchored_model());
    // Every power step should now be a heart-rate target.
    assert!(report
        .workout
        .steps
        .iter()
        .all(|s| !matches!(s.target, Target::Power(_))));
    // And it must round-trip through the FIT encoder + parser.
    let bytes = write_workout(&report.workout, 0).expect("encode");
    let reparsed = read_workout(&bytes).expect("reparse");
    assert_eq!(reparsed.steps.len(), report.workout.steps.len());
}

#[test]
fn reads_real_device_fit_workout() {
    // A real Zwift-exported structured workout (the FIT twin of the Pedaling
    // Drills .zwo). Validates the FIT reader against a non-synthetic file.
    let bytes = include_bytes!("fixtures/pedaling_drills_1.fit");
    let w = read_workout(bytes).expect("parse real .fit workout");
    assert!(!w.steps.is_empty());
    // It is a structured power workout, so it must contain power targets.
    assert!(w
        .steps
        .iter()
        .any(|s| matches!(s.target, Target::Power(_))));
}

#[test]
fn real_fit_converts_to_heart_rate() {
    let bytes = include_bytes!("fixtures/pedaling_drills_1.fit");
    let w = read_workout(bytes).expect("parse");
    let report = convert_workout(&w, &profile().anchored_model());
    assert!(report
        .workout
        .steps
        .iter()
        .all(|s| !matches!(s.target, Target::Power(_))));
    let bytes = write_workout(&report.workout, 0).expect("encode");
    assert!(read_workout(&bytes).is_ok());
}

fn workout_range(low: u16, high: u16) -> workout_core::workout::Range {
    workout_core::workout::Range::new(low, high)
}
