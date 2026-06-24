//! Named protocol templates that produce structured power-targeted workouts.
//!
//! Each template returns a fully-built [`Workout`] using power-as-% FTP
//! targets, so the same Rønnestad spec works at any athlete's level.

use std::time::Duration as StdDuration;

use crate::athlete::AthleteProfile;
use crate::build::builder::{PowerSpec, WorkoutBuilder};
use crate::workout::{Intensity, Sport, Workout};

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

pub fn ronnestad(athlete: &AthleteProfile, p: RonnestadParams) -> Workout {
    let mut b = WorkoutBuilder::new(athlete.ftp_w);
    b.name(format!(
        "Ronnestad {}/{}",
        p.on_dur.as_secs(),
        p.off_dur.as_secs()
    ))
    .sport(Sport::Cycling);

    add_warmup(&mut b, &p.warmup_cooldown);

    for set in 0..p.sets {
        b.repeat_block(p.reps, |b| {
            b.steady(
                p.on_dur,
                PowerSpec::pct(p.on_pct),
                Intensity::Interval,
                Some("on"),
            );
            b.steady(
                p.off_dur,
                PowerSpec::pct(p.off_pct),
                Intensity::Recovery,
                Some("off"),
            );
        });

        if set + 1 < p.sets {
            b.steady(
                p.set_rest_dur,
                PowerSpec::pct(p.set_rest_pct),
                Intensity::Rest,
                Some("set rest"),
            );
        }
    }

    add_cooldown(&mut b, &p.warmup_cooldown);
    b.build()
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

fn interval_block(
    athlete: &AthleteProfile,
    name: &str,
    p: IntervalParams,
    interval_intensity: Intensity,
) -> Workout {
    let mut b = WorkoutBuilder::new(athlete.ftp_w);
    b.name(name).sport(Sport::Cycling);
    add_warmup(&mut b, &p.warmup_cooldown);

    for rep in 0..p.reps {
        b.steady(
            p.interval_dur,
            PowerSpec::pct_range(p.interval_low_pct, p.interval_high_pct),
            interval_intensity,
            Some("interval"),
        );
        if rep + 1 < p.reps {
            b.steady(
                p.rest_dur,
                PowerSpec::pct(p.rest_pct),
                Intensity::Rest,
                Some("rest"),
            );
        }
    }

    add_cooldown(&mut b, &p.warmup_cooldown);
    b.build()
}

/// Sweet-spot intervals. Defaults: 3 × 20min @ 88–93% FTP, 5min rest.
pub fn sweet_spot(athlete: &AthleteProfile, p: IntervalParams) -> Workout {
    interval_block(
        athlete,
        &format!(
            "Sweet spot {}x{}min",
            p.reps,
            p.interval_dur.as_secs() / 60
        ),
        p,
        Intensity::Active,
    )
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
pub fn threshold(athlete: &AthleteProfile, p: IntervalParams) -> Workout {
    interval_block(
        athlete,
        &format!(
            "Threshold {}x{}min",
            p.reps,
            p.interval_dur.as_secs() / 60
        ),
        p,
        Intensity::Active,
    )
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
pub fn vo2max(athlete: &AthleteProfile, p: IntervalParams) -> Workout {
    interval_block(
        athlete,
        &format!(
            "VO2max {}x{}min",
            p.reps,
            p.interval_dur.as_secs() / 60
        ),
        p,
        Intensity::Interval,
    )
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

fn add_warmup(b: &mut WorkoutBuilder, wc: &WarmupCooldown) {
    if !wc.warmup_dur.is_zero() {
        b.warmup(
            wc.warmup_dur,
            PowerSpec::pct(wc.warmup_from_pct),
            PowerSpec::pct(wc.warmup_to_pct),
        );
    }
}

fn add_cooldown(b: &mut WorkoutBuilder, wc: &WarmupCooldown) {
    if !wc.cooldown_dur.is_zero() {
        b.cooldown(
            wc.cooldown_dur,
            PowerSpec::pct(wc.cooldown_from_pct),
            PowerSpec::pct(wc.cooldown_to_pct),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::builder::RAMP_SEGMENTS;
    use crate::workout::Duration;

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
}
