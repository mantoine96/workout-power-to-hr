//! Named protocol templates that produce structured power-targeted workouts.
//!
//! Each template returns a fully-built [`Workout`] using power-as-% FTP
//! targets, so the same Rønnestad spec works at any athlete's level.
//!
//! Templates emit a [`Spec`] under the hood and compile it via [`compile_spec`].
//! This keeps `Spec` as the single source of truth for "what is a workout
//! shape" — useful for the web step editor, which seeds itself from
//! `*_spec(...)` and lets users edit the structure freely.

use std::time::Duration as StdDuration;

use crate::athlete::AthleteProfile;
use crate::build::spec::{compile_spec, Spec, SpecSport, SpecStep};
use crate::workout::Workout;

/// Warmup & cooldown framing shared by every template.
#[derive(Debug, Clone, Copy)]
pub struct WarmupCooldown {
    pub warmup_dur: StdDuration,
    pub warmup_from_pct: f32,
    pub warmup_to_pct: f32,
    pub cooldown_dur: StdDuration,
    pub cooldown_from_pct: f32,
    pub cooldown_to_pct: f32,
}

impl Default for WarmupCooldown {
    fn default() -> Self {
        Self {
            warmup_dur: StdDuration::from_secs(15 * 60),
            warmup_from_pct: 50.0,
            warmup_to_pct: 70.0,
            cooldown_dur: StdDuration::from_secs(10 * 60),
            cooldown_from_pct: 60.0,
            cooldown_to_pct: 40.0,
        }
    }
}

/// Rønnestad short-recovery interval session.
///
/// The defaults give the canonical 3 × 13 × 30s on / 15s off at ~110% / 60%
/// FTP with 4-minute set rests, plus a 15min warmup and 10min cooldown — total
/// around an hour.
#[derive(Debug, Clone, Copy)]
pub struct RonnestadParams {
    pub sets: u32,
    pub reps: u32,
    pub on_dur: StdDuration,
    pub off_dur: StdDuration,
    pub on_pct: f32,
    pub off_pct: f32,
    pub set_rest_dur: StdDuration,
    pub set_rest_pct: f32,
    pub warmup_cooldown: WarmupCooldown,
}

impl Default for RonnestadParams {
    fn default() -> Self {
        Self {
            sets: 3,
            reps: 13,
            on_dur: StdDuration::from_secs(30),
            off_dur: StdDuration::from_secs(15),
            on_pct: 110.0,
            off_pct: 60.0,
            set_rest_dur: StdDuration::from_secs(4 * 60),
            set_rest_pct: 55.0,
            warmup_cooldown: WarmupCooldown::default(),
        }
    }
}

/// Spec form of a Rønnestad session — handy for seeding the web step editor.
pub fn ronnestad_spec(p: RonnestadParams) -> Spec {
    let mut steps = Vec::new();
    add_warmup_spec(&mut steps, &p.warmup_cooldown);
    for set in 0..p.sets {
        steps.push(SpecStep::Repeat {
            times: p.reps,
            children: vec![
                steady_step(p.on_dur, p.on_pct, p.on_pct, "interval", "on"),
                steady_step(p.off_dur, p.off_pct, p.off_pct, "recovery", "off"),
            ],
        });
        if set + 1 < p.sets {
            steps.push(steady_step(
                p.set_rest_dur,
                p.set_rest_pct,
                p.set_rest_pct,
                "rest",
                "set rest",
            ));
        }
    }
    add_cooldown_spec(&mut steps, &p.warmup_cooldown);
    Spec {
        name: Some(format!(
            "Ronnestad {}/{}",
            p.on_dur.as_secs(),
            p.off_dur.as_secs()
        )),
        sport: SpecSport::Cycling,
        steps,
    }
}

pub fn ronnestad(athlete: &AthleteProfile, p: RonnestadParams) -> Workout {
    compile_spec(&ronnestad_spec(p), athlete).expect("template emits a valid spec")
}

/// Parameters shared by the "N × T at X% FTP, M rest" templates.
#[derive(Debug, Clone, Copy)]
pub struct IntervalParams {
    pub reps: u32,
    pub interval_dur: StdDuration,
    pub interval_low_pct: f32,
    pub interval_high_pct: f32,
    pub rest_dur: StdDuration,
    pub rest_pct: f32,
    pub warmup_cooldown: WarmupCooldown,
}

fn interval_spec(name: String, p: IntervalParams, interval_intensity: &'static str) -> Spec {
    let mut steps = Vec::new();
    add_warmup_spec(&mut steps, &p.warmup_cooldown);
    for rep in 0..p.reps {
        steps.push(steady_step(
            p.interval_dur,
            p.interval_low_pct,
            p.interval_high_pct,
            interval_intensity,
            "interval",
        ));
        if rep + 1 < p.reps {
            steps.push(steady_step(
                p.rest_dur,
                p.rest_pct,
                p.rest_pct,
                "rest",
                "rest",
            ));
        }
    }
    add_cooldown_spec(&mut steps, &p.warmup_cooldown);
    Spec {
        name: Some(name),
        sport: SpecSport::Cycling,
        steps,
    }
}

/// Sweet-spot intervals. Defaults: 3 × 20min @ 88–93% FTP, 5min rest.
pub fn sweet_spot_spec(p: IntervalParams) -> Spec {
    interval_spec(
        format!("Sweet spot {}x{}min", p.reps, p.interval_dur.as_secs() / 60),
        p,
        "active",
    )
}

pub fn sweet_spot(athlete: &AthleteProfile, p: IntervalParams) -> Workout {
    compile_spec(&sweet_spot_spec(p), athlete).expect("template emits a valid spec")
}

pub fn sweet_spot_defaults() -> IntervalParams {
    IntervalParams {
        reps: 3,
        interval_dur: StdDuration::from_secs(20 * 60),
        interval_low_pct: 88.0,
        interval_high_pct: 93.0,
        rest_dur: StdDuration::from_secs(5 * 60),
        rest_pct: 55.0,
        warmup_cooldown: WarmupCooldown::default(),
    }
}

/// Threshold intervals. Defaults: 4 × 8min @ 95–100% FTP, 4min rest.
pub fn threshold_spec(p: IntervalParams) -> Spec {
    interval_spec(
        format!("Threshold {}x{}min", p.reps, p.interval_dur.as_secs() / 60),
        p,
        "active",
    )
}

pub fn threshold(athlete: &AthleteProfile, p: IntervalParams) -> Workout {
    compile_spec(&threshold_spec(p), athlete).expect("template emits a valid spec")
}

pub fn threshold_defaults() -> IntervalParams {
    IntervalParams {
        reps: 4,
        interval_dur: StdDuration::from_secs(8 * 60),
        interval_low_pct: 95.0,
        interval_high_pct: 100.0,
        rest_dur: StdDuration::from_secs(4 * 60),
        rest_pct: 55.0,
        warmup_cooldown: WarmupCooldown::default(),
    }
}

/// VO2max intervals. Defaults: 5 × 5min @ 110–115% FTP, 5min rest.
pub fn vo2max_spec(p: IntervalParams) -> Spec {
    interval_spec(
        format!("VO2max {}x{}min", p.reps, p.interval_dur.as_secs() / 60),
        p,
        "interval",
    )
}

pub fn vo2max(athlete: &AthleteProfile, p: IntervalParams) -> Workout {
    compile_spec(&vo2max_spec(p), athlete).expect("template emits a valid spec")
}

pub fn vo2max_defaults() -> IntervalParams {
    IntervalParams {
        reps: 5,
        interval_dur: StdDuration::from_secs(5 * 60),
        interval_low_pct: 110.0,
        interval_high_pct: 115.0,
        rest_dur: StdDuration::from_secs(5 * 60),
        rest_pct: 55.0,
        warmup_cooldown: WarmupCooldown::default(),
    }
}

fn add_warmup_spec(steps: &mut Vec<SpecStep>, wc: &WarmupCooldown) {
    if !wc.warmup_dur.is_zero() {
        steps.push(SpecStep::Warmup {
            duration: fmt_duration(wc.warmup_dur),
            from: fmt_pct(wc.warmup_from_pct),
            to: fmt_pct(wc.warmup_to_pct),
        });
    }
}

fn add_cooldown_spec(steps: &mut Vec<SpecStep>, wc: &WarmupCooldown) {
    if !wc.cooldown_dur.is_zero() {
        steps.push(SpecStep::Cooldown {
            duration: fmt_duration(wc.cooldown_dur),
            from: fmt_pct(wc.cooldown_from_pct),
            to: fmt_pct(wc.cooldown_to_pct),
        });
    }
}

fn steady_step(dur: StdDuration, low_pct: f32, high_pct: f32, intensity: &str, name: &str) -> SpecStep {
    SpecStep::Steady {
        duration: fmt_duration(dur),
        power: fmt_pct_range(low_pct, high_pct),
        intensity: Some(intensity.to_string()),
        name: Some(name.to_string()),
    }
}

/// Format a duration in the most natural unit the spec parser accepts.
pub(crate) fn fmt_duration(d: StdDuration) -> String {
    let secs = d.as_secs();
    if secs == 0 {
        return "0s".into();
    }
    if secs.is_multiple_of(3600) {
        return format!("{}h", secs / 3600);
    }
    if secs.is_multiple_of(60) {
        return format!("{}min", secs / 60);
    }
    format!("{secs}s")
}

pub(crate) fn fmt_pct(p: f32) -> String {
    format!("{p}%")
}

pub(crate) fn fmt_pct_range(low: f32, high: f32) -> String {
    if (low - high).abs() < f32::EPSILON {
        fmt_pct(low)
    } else {
        format!("{low}-{high}%")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::builder::RAMP_SEGMENTS;
    use crate::workout::{Duration, Intensity};

    fn athlete() -> AthleteProfile {
        AthleteProfile {
            ftp_w: 280,
            fc_max: 190,
            fc_min: 50,
            lthr: 170,
            k_override: None,
        }
    }

    fn count_time(workout: &Workout) -> u32 {
        workout
            .steps
            .iter()
            .filter_map(|s| match s.duration {
                Duration::Time(ms) => Some(ms),
                _ => None,
            })
            .sum()
    }

    #[test]
    fn ronnestad_defaults_lay_out_to_an_hour() {
        let w = ronnestad(&athlete(), RonnestadParams::default());

        // `count_time` measures the unrolled-once layout: one body per repeat
        // marker. With the head unit following the markers, real ride time is
        // sets * reps * (on+off) + (sets-1) * set-rest + warmup + cooldown.
        let static_s = count_time(&w) / 1000;
        let unrolled_once: u32 = 3 * (30 + 15) + 2 * (4 * 60) + 15 * 60 + 10 * 60;
        assert_eq!(static_s, unrolled_once);

        let real_s: u32 = 3 * 13 * (30 + 15) + 2 * (4 * 60) + 15 * 60 + 10 * 60;
        // Sanity check the design target: defaults should ride at ~1h ±5min.
        assert!(
            (55 * 60..=65 * 60).contains(&real_s),
            "real duration {real_s}s is not near 1h"
        );

        let repeat_count = w
            .steps
            .iter()
            .filter(|s| matches!(s.duration, Duration::Repeat { .. }))
            .count();
        assert_eq!(repeat_count, 3);
    }

    #[test]
    fn ronnestad_uses_inputs_as_pct_ftp() {
        let w = ronnestad(&athlete(), RonnestadParams::default());
        // First step after the warmup is the first interval "on" (110% of 280 = 308 W).
        let first_interval = w
            .steps
            .iter()
            .find(|s| s.name.as_deref() == Some("on"))
            .expect("has an 'on' step");
        match first_interval.target {
            crate::workout::Target::Power(r) => {
                assert_eq!(r.low, 308);
                assert_eq!(r.high, 308);
            }
            _ => panic!("expected power target"),
        }
    }

    #[test]
    fn ronnestad_layout_is_warmup_then_sets_then_cooldown() {
        let w = ronnestad(&athlete(), RonnestadParams::default());
        // First RAMP_SEGMENTS steps are the warmup.
        for s in w.steps.iter().take(RAMP_SEGMENTS as usize) {
            assert_eq!(s.intensity, Intensity::Warmup);
        }
        // Last RAMP_SEGMENTS steps are the cooldown.
        for s in w.steps.iter().rev().take(RAMP_SEGMENTS as usize) {
            assert_eq!(s.intensity, Intensity::Cooldown);
        }
    }

    #[test]
    fn sweet_spot_defaults_have_3_intervals_and_2_rests() {
        let w = sweet_spot(&athlete(), sweet_spot_defaults());
        let intervals = w
            .steps
            .iter()
            .filter(|s| s.name.as_deref() == Some("interval"))
            .count();
        let rests = w
            .steps
            .iter()
            .filter(|s| s.name.as_deref() == Some("rest"))
            .count();
        assert_eq!(intervals, 3);
        assert_eq!(rests, 2);
    }

    #[test]
    fn threshold_defaults_have_4_intervals_at_95_to_100_pct() {
        let w = threshold(&athlete(), threshold_defaults());
        let interval = w
            .steps
            .iter()
            .find(|s| s.name.as_deref() == Some("interval"))
            .expect("has an interval");
        match interval.target {
            crate::workout::Target::Power(r) => {
                // 95% of 280 = 266, 100% = 280.
                assert_eq!(r.low, 266);
                assert_eq!(r.high, 280);
            }
            _ => panic!("expected power target"),
        }
        assert_eq!(
            w.steps
                .iter()
                .filter(|s| s.name.as_deref() == Some("interval"))
                .count(),
            4
        );
    }

    #[test]
    fn vo2max_defaults_have_5_intervals_with_interval_intensity() {
        let w = vo2max(&athlete(), vo2max_defaults());
        let intervals: Vec<_> = w
            .steps
            .iter()
            .filter(|s| s.name.as_deref() == Some("interval"))
            .collect();
        assert_eq!(intervals.len(), 5);
        for s in intervals {
            assert_eq!(s.intensity, Intensity::Interval);
        }
    }

    #[test]
    fn roundtrip_through_fit_writer_and_reader() {
        use crate::workout::{read::read_workout, write::write_workout};

        let original = ronnestad(&athlete(), RonnestadParams::default());
        let bytes = write_workout(&original, 0).expect("write");
        let back = read_workout(&bytes).expect("read");

        assert_eq!(back.name, original.name);
        assert_eq!(back.sport, original.sport);
        assert_eq!(back.steps.len(), original.steps.len());
        // Spot-check structure: same Duration kinds in same positions.
        for (a, b) in original.steps.iter().zip(back.steps.iter()) {
            match (a.duration, b.duration) {
                (Duration::Time(_), Duration::Time(_)) => {}
                (
                    Duration::Repeat {
                        from_step: f1,
                        repetitions: r1,
                    },
                    Duration::Repeat {
                        from_step: f2,
                        repetitions: r2,
                    },
                ) => {
                    assert_eq!(f1, f2);
                    assert_eq!(r1, r2);
                }
                (x, y) => panic!("duration kind mismatch: {x:?} vs {y:?}"),
            }
        }
    }

    #[test]
    fn ronnestad_spec_round_trips_through_compile() {
        let p = RonnestadParams::default();
        let direct = ronnestad(&athlete(), p);
        let via_spec = compile_spec(&ronnestad_spec(p), &athlete()).unwrap();
        assert_eq!(direct.name, via_spec.name);
        assert_eq!(direct.sport, via_spec.sport);
        assert_eq!(direct.steps.len(), via_spec.steps.len());
        for (a, b) in direct.steps.iter().zip(via_spec.steps.iter()) {
            assert_eq!(a.duration, b.duration);
            assert_eq!(a.target, b.target);
            assert_eq!(a.intensity, b.intensity);
            assert_eq!(a.name, b.name);
        }
    }

    #[test]
    fn duration_formatter_picks_clean_units() {
        assert_eq!(fmt_duration(StdDuration::from_secs(30)), "30s");
        assert_eq!(fmt_duration(StdDuration::from_secs(300)), "5min");
        assert_eq!(fmt_duration(StdDuration::from_secs(3600)), "1h");
        assert_eq!(fmt_duration(StdDuration::from_secs(45)), "45s");
        assert_eq!(fmt_duration(StdDuration::from_secs(0)), "0s");
    }
}
