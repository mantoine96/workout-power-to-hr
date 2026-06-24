//! End-to-end tests for the `workout` CLI binary.
//!
//! Each test points `WORKOUT_CLI_CONFIG` at a temp file so the user's real
//! profile is never touched.

use std::fs;

use assert_cmd::Command;
use predicates::prelude::PredicateBooleanExt;
use predicates::str::contains;
use tempfile::TempDir;
use workout_core::workout::{read::read_workout, Target};

fn workout_cmd(tmp: &TempDir) -> Command {
    let mut cmd = Command::cargo_bin("workout").expect("CLI binary");
    cmd.env("WORKOUT_CLI_CONFIG", tmp.path().join("profile.toml"));
    cmd
}

const ATHLETE_FLAGS: &[&str] = &[
    "--ftp", "280", "--fc-max", "190", "--fc-min", "50", "--lthr", "170",
];

#[test]
fn ronnestad_emits_power_and_hr_fit() {
    let tmp = TempDir::new().unwrap();
    let out = tmp.path().join("out");

    workout_cmd(&tmp)
        .arg("ronnestad")
        .args(ATHLETE_FLAGS)
        .arg("--out-dir")
        .arg(&out)
        .assert()
        .success()
        .stdout(contains("power FIT").and(contains("HR FIT")));

    let power = out.join("ronnestad-30-15-power.fit");
    let hr = out.join("ronnestad-30-15-hr.fit");
    assert!(power.exists(), "missing {power:?}");
    assert!(hr.exists(), "missing {hr:?}");

    let power_w = read_workout(&fs::read(&power).unwrap()).expect("power parses");
    let hr_w = read_workout(&fs::read(&hr).unwrap()).expect("hr parses");

    assert_eq!(power_w.name, hr_w.name);
    assert_eq!(power_w.steps.len(), hr_w.steps.len());

    // Power workout has Power targets on its non-repeat steps; HR workout has
    // HeartRate targets in the same positions.
    let mut saw_power_target = false;
    let mut saw_hr_target = false;
    for (p, h) in power_w.steps.iter().zip(hr_w.steps.iter()) {
        match (p.target, h.target) {
            (Target::Power(_), Target::HeartRate(_)) => {
                saw_power_target = true;
                saw_hr_target = true;
            }
            (Target::Open, Target::Open) => {} // repeat marker step
            _ => {}
        }
    }
    assert!(saw_power_target);
    assert!(saw_hr_target);
}

#[test]
fn no_hr_flag_skips_hr_variant() {
    let tmp = TempDir::new().unwrap();
    let out = tmp.path().join("out");

    workout_cmd(&tmp)
        .arg("ronnestad")
        .arg("--ftp")
        .arg("280")
        .arg("--no-hr")
        .arg("--out-dir")
        .arg(&out)
        .assert()
        .success();

    assert!(out.join("ronnestad-30-15-power.fit").exists());
    assert!(!out.join("ronnestad-30-15-hr.fit").exists());
}

#[test]
fn build_consumes_json_spec_from_stdin() {
    let tmp = TempDir::new().unwrap();
    let out = tmp.path().join("out");

    let spec = r#"{
        "name": "Custom",
        "sport": "cycling",
        "steps": [
            { "kind": "warmup",   "duration": "5min",  "from": "50%", "to": "70%" },
            { "kind": "repeat",   "times": 2, "children": [
                { "kind": "steady", "duration": "30s", "power": "110%", "intensity": "interval" },
                { "kind": "steady", "duration": "15s", "power": "60%",  "intensity": "recovery" }
            ]},
            { "kind": "cooldown", "duration": "5min",  "from": "60%", "to": "40%" }
        ]
    }"#;

    let mut cmd = workout_cmd(&tmp);
    cmd.arg("build")
        .arg("--input")
        .arg("-")
        .args(ATHLETE_FLAGS)
        .arg("--out-dir")
        .arg(&out);

    cmd.write_stdin(spec).assert().success();

    assert!(out.join("custom-power.fit").exists());
    assert!(out.join("custom-hr.fit").exists());
}

#[test]
fn profile_set_and_show_roundtrip() {
    let tmp = TempDir::new().unwrap();

    workout_cmd(&tmp)
        .args(["profile", "set", "--ftp", "260", "--fc-max", "188", "--fc-min", "48", "--lthr", "168"])
        .assert()
        .success();

    workout_cmd(&tmp)
        .args(["profile", "show"])
        .assert()
        .success()
        .stdout(contains("ftp_w = 260").and(contains("lthr = 168")));
}

#[test]
fn ronnestad_uses_stored_profile_without_flags() {
    let tmp = TempDir::new().unwrap();
    let out = tmp.path().join("out");

    workout_cmd(&tmp)
        .args(["profile", "set", "--ftp", "300", "--fc-max", "192", "--fc-min", "52", "--lthr", "172"])
        .assert()
        .success();

    workout_cmd(&tmp)
        .arg("ronnestad")
        .arg("--out-dir")
        .arg(&out)
        .assert()
        .success();

    assert!(out.join("ronnestad-30-15-power.fit").exists());
    assert!(out.join("ronnestad-30-15-hr.fit").exists());
}
