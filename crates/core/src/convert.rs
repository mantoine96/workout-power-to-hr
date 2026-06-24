//! Orchestrates conversion of a power-targeted [`Workout`] into a
//! heart-rate-targeted one using a [`PowerToHrModel`].
//!
//! Implemented by the model sub-agent.

use crate::model::PowerToHrModel;
use crate::workout::{Range, Target, Workout, WorkoutStep};

/// The result of converting a workout: the rewritten workout plus any flags
/// raised for steps whose HR target is approximate (e.g. supra-threshold).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionReport {
    pub workout: Workout,
    pub flags: Vec<StepFlag>,
}

/// A note attached to a specific converted step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepFlag {
    pub step_index: usize,
    pub message: String,
}

/// Convert every power target in `workout` to a heart-rate target using `model`.
pub fn convert_workout(workout: &Workout, model: &impl PowerToHrModel) -> ConversionReport {
    let mut flags = Vec::new();
    let mut steps = Vec::with_capacity(workout.steps.len());

    for (step_index, step) in workout.steps.iter().enumerate() {
        let target = match step.target {
            Target::Power(Range { low, high }) => {
                let low_est = model.target_hr(f64::from(low));
                let high_est = model.target_hr(f64::from(high));

                // The model returns a confidence band per power point. For a
                // power range, take the outer envelope of both ends' bands.
                let hr_low = low_est.low.min(high_est.low);
                let hr_high = low_est.high.max(high_est.high);

                let approximate = !low_est.reliable
                    || !high_est.reliable
                    || low_est.clamped
                    || high_est.clamped;
                if approximate {
                    let clamped = low_est.clamped || high_est.clamped;
                    let supra = !low_est.reliable || !high_est.reliable;
                    let message = match (supra, clamped) {
                        (true, true) => {
                            "supra-threshold power; HR target approximate and clamped to FCmax"
                        }
                        (true, false) => {
                            "supra-threshold power; HR target approximate (HR saturation region)"
                        }
                        (false, true) => "HR target clamped to the [FCmin, FCmax] range",
                        (false, false) => "HR target approximate",
                    };
                    flags.push(StepFlag {
                        step_index,
                        message: message.to_string(),
                    });
                }

                Target::HeartRate(Range::new(hr_low, hr_high))
            }
            other => other,
        };

        steps.push(WorkoutStep {
            name: step.name.clone(),
            duration: step.duration,
            target,
            intensity: step.intensity,
        });
    }

    ConversionReport {
        workout: Workout {
            name: workout.name.clone(),
            sport: workout.sport,
            steps,
        },
        flags,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::athlete::AthleteProfile;
    use crate::workout::{Duration, Intensity, Sport};

    fn profile() -> AthleteProfile {
        AthleteProfile {
            ftp_w: 250,
            fc_max: 190,
            fc_min: 50,
            lthr: 170,
            k_override: None,
        }
    }

    fn step(target: Target) -> WorkoutStep {
        WorkoutStep {
            name: Some("step".into()),
            duration: Duration::Time(60_000),
            target,
            intensity: Intensity::Active,
        }
    }

    #[test]
    fn power_step_becomes_heart_rate_step() {
        let model = profile().anchored_model();
        let workout = Workout {
            name: Some("test".into()),
            sport: Sport::Cycling,
            steps: vec![step(Target::Power(Range::new(0, 250)))],
        };

        let report = convert_workout(&workout, &model);

        // The output range is the outer envelope of the per-end confidence
        // bands: low = (0 W band low) clamped at fc_min, high = (FTP band
        // high) which sits a few bpm above lthr.
        match report.workout.steps[0].target {
            Target::HeartRate(Range { low, high }) => {
                assert_eq!(low, 50);
                assert!(
                    (172..=178).contains(&high),
                    "high was {high}, expected ~lthr+5"
                );
            }
            other => panic!("expected HeartRate target, got {other:?}"),
        }
        // Point estimates at 0..=250W are inside [fc_min, fc_max] and at/below
        // FTP, so no flags.
        assert!(report.flags.is_empty());
    }

    #[test]
    fn non_power_steps_are_untouched() {
        let model = profile().anchored_model();
        let hr = step(Target::HeartRate(Range::new(120, 140)));
        let cad = step(Target::Cadence(Range::new(80, 90)));
        let open = step(Target::Open);
        let workout = Workout {
            name: None,
            sport: Sport::Running,
            steps: vec![hr.clone(), cad.clone(), open.clone()],
        };

        let report = convert_workout(&workout, &model);

        assert_eq!(report.workout.steps[0], hr);
        assert_eq!(report.workout.steps[1], cad);
        assert_eq!(report.workout.steps[2], open);
        assert!(report.flags.is_empty());
    }

    #[test]
    fn supra_threshold_step_yields_flag() {
        let model = profile().anchored_model();
        let workout = Workout {
            name: None,
            sport: Sport::Cycling,
            steps: vec![step(Target::Power(Range::new(300, 400)))],
        };

        let report = convert_workout(&workout, &model);

        assert_eq!(report.flags.len(), 1);
        assert_eq!(report.flags[0].step_index, 0);
        match report.workout.steps[0].target {
            Target::HeartRate(Range { low, high }) => {
                assert!(low <= high);
            }
            other => panic!("expected HeartRate target, got {other:?}"),
        }
    }

    #[test]
    fn preserves_metadata() {
        let model = profile().anchored_model();
        let workout = Workout {
            name: Some("my workout".into()),
            sport: Sport::Cycling,
            steps: vec![WorkoutStep {
                name: Some("warmup".into()),
                duration: Duration::Time(300_000),
                target: Target::Power(Range::new(100, 150)),
                intensity: Intensity::Warmup,
            }],
        };

        let report = convert_workout(&workout, &model);

        assert_eq!(report.workout.name, Some("my workout".into()));
        assert_eq!(report.workout.sport, Sport::Cycling);
        let s = &report.workout.steps[0];
        assert_eq!(s.name, Some("warmup".into()));
        assert_eq!(s.duration, Duration::Time(300_000));
        assert_eq!(s.intensity, Intensity::Warmup);
    }
}
