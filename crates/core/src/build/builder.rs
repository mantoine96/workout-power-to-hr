//! Fluent builder over the domain [`Workout`] model.
//!
//! The builder owns the athlete's FTP so that `% FTP` power inputs can be
//! materialised into absolute watts at the moment a step is added. Ramps
//! (warmup / cooldown) are expanded into [`RAMP_SEGMENTS`] piecewise steady
//! sub-steps — head units don't all honour FIT ramp targets, and the
//! per-segment representation flows cleanly through the existing FIT writer
//! and HR conversion path.

use std::time::Duration as StdDuration;

use crate::workout::{Duration, Intensity, Range, Sport, Target, Watts, Workout, WorkoutStep};

/// Number of micro-steps a single ramp (warmup / cooldown) is expanded into.
pub const RAMP_SEGMENTS: u32 = 6;

/// How a power target is specified before resolution against FTP.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PowerSpec {
    /// Absolute watts (single point or range).
    Watts(Range),
    /// Percentage of FTP (e.g. `108.0` for 108% FTP, single point or range).
    /// Stored as percentages — not fractions — to match how users speak.
    PctFtp { low_pct: f32, high_pct: f32 },
}

impl PowerSpec {
    pub fn watts(w: Watts) -> Self {
        Self::Watts(Range::new(w, w))
    }

    pub fn watts_range(low: Watts, high: Watts) -> Self {
        Self::Watts(Range::new(low.min(high), low.max(high)))
    }

    pub fn pct(p: f32) -> Self {
        Self::PctFtp {
            low_pct: p,
            high_pct: p,
        }
    }

    pub fn pct_range(low: f32, high: f32) -> Self {
        Self::PctFtp {
            low_pct: low.min(high),
            high_pct: low.max(high),
        }
    }

    pub fn resolve(self, ftp_w: u16) -> Range {
        match self {
            PowerSpec::Watts(r) => r,
            PowerSpec::PctFtp { low_pct, high_pct } => {
                let scale = f32::from(ftp_w) / 100.0;
                let lo = (low_pct * scale).round().clamp(0.0, f32::from(u16::MAX)) as u16;
                let hi = (high_pct * scale).round().clamp(0.0, f32::from(u16::MAX)) as u16;
                Range::new(lo.min(hi), lo.max(hi))
            }
        }
    }
}

/// Fluent builder for a [`Workout`].
#[derive(Debug, Clone)]
pub struct WorkoutBuilder {
    name: Option<String>,
    sport: Sport,
    ftp_w: u16,
    steps: Vec<WorkoutStep>,
}

impl WorkoutBuilder {
    pub fn new(ftp_w: u16) -> Self {
        Self {
            name: None,
            sport: Sport::Cycling,
            ftp_w,
            steps: Vec::new(),
        }
    }

    pub fn name(&mut self, name: impl Into<String>) -> &mut Self {
        self.name = Some(name.into());
        self
    }

    pub fn sport(&mut self, sport: Sport) -> &mut Self {
        self.sport = sport;
        self
    }

    /// Append a steady-power step.
    pub fn steady(
        &mut self,
        dur: StdDuration,
        power: PowerSpec,
        intensity: Intensity,
        name: Option<&str>,
    ) -> &mut Self {
        self.steps.push(WorkoutStep {
            name: name.map(str::to_owned),
            duration: Duration::Time(duration_ms(dur)),
            target: Target::Power(power.resolve(self.ftp_w)),
            intensity,
        });
        self
    }

    /// Append a ramp expanded into [`RAMP_SEGMENTS`] piecewise steady steps.
    pub fn ramp(
        &mut self,
        dur: StdDuration,
        from: PowerSpec,
        to: PowerSpec,
        intensity: Intensity,
    ) -> &mut Self {
        let from = from.resolve(self.ftp_w);
        let to = to.resolve(self.ftp_w);
        let total_ms = duration_ms(dur);
        let seg_ms = total_ms / RAMP_SEGMENTS;
        // Distribute the rounding remainder onto the last segment so the
        // total ramp duration is preserved exactly.
        let last_ms = total_ms - seg_ms * (RAMP_SEGMENTS - 1);

        for i in 0..RAMP_SEGMENTS {
            // Midpoint of segment i in [0, 1].
            let t = (f32::from(i as u16) + 0.5) / RAMP_SEGMENTS as f32;
            let low = lerp(f32::from(from.low), f32::from(to.low), t);
            let high = lerp(f32::from(from.high), f32::from(to.high), t);
            let range = Range::new(low.round() as u16, high.round() as u16);
            self.steps.push(WorkoutStep {
                name: None,
                duration: Duration::Time(if i + 1 == RAMP_SEGMENTS { last_ms } else { seg_ms }),
                target: Target::Power(range),
                intensity,
            });
        }
        self
    }

    /// Append a warmup ramp (intensity = [`Intensity::Warmup`]).
    pub fn warmup(&mut self, dur: StdDuration, from: PowerSpec, to: PowerSpec) -> &mut Self {
        self.ramp(dur, from, to, Intensity::Warmup)
    }

    /// Append a cooldown ramp (intensity = [`Intensity::Cooldown`]).
    pub fn cooldown(&mut self, dur: StdDuration, from: PowerSpec, to: PowerSpec) -> &mut Self {
        self.ramp(dur, from, to, Intensity::Cooldown)
    }

    /// Append the steps produced by `body`, followed by a FIT-style repeat
    /// marker that jumps back to the first body step and runs the loop
    /// `times` times total.
    pub fn repeat_block<F>(&mut self, times: u32, body: F) -> &mut Self
    where
        F: FnOnce(&mut WorkoutBuilder),
    {
        let from_step = self.steps.len() as u32;
        body(self);
        // Skip the repeat marker if `body` added nothing — emitting a Repeat
        // with from_step == this marker's index would be a head-unit infinite
        // loop trap.
        if (self.steps.len() as u32) == from_step {
            return self;
        }
        self.steps.push(WorkoutStep {
            name: None,
            duration: Duration::Repeat {
                from_step,
                repetitions: times,
            },
            target: Target::Open,
            intensity: Intensity::Active,
        });
        self
    }

    /// Append an arbitrary pre-built step.
    pub fn add_step(&mut self, step: WorkoutStep) -> &mut Self {
        self.steps.push(step);
        self
    }

    pub fn ftp_w(&self) -> u16 {
        self.ftp_w
    }

    pub fn build(self) -> Workout {
        Workout {
            name: self.name,
            sport: self.sport,
            steps: self.steps,
        }
    }
}

fn duration_ms(dur: StdDuration) -> u32 {
    dur.as_millis().min(u128::from(u32::MAX)) as u32
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pct_resolves_against_ftp() {
        let r = PowerSpec::pct_range(50.0, 70.0).resolve(280);
        assert_eq!(r, Range::new(140, 196));
    }

    #[test]
    fn pct_orders_high_low() {
        let r = PowerSpec::pct_range(70.0, 50.0).resolve(280);
        assert_eq!(r, Range::new(140, 196));
    }

    #[test]
    fn watts_passes_through() {
        let r = PowerSpec::watts_range(250, 280).resolve(280);
        assert_eq!(r, Range::new(250, 280));
    }

    #[test]
    fn steady_emits_one_time_step() {
        let mut b = WorkoutBuilder::new(280);
        b.steady(
            StdDuration::from_secs(30),
            PowerSpec::pct(110.0),
            Intensity::Interval,
            Some("on"),
        );
        let w = b.build();
        assert_eq!(w.steps.len(), 1);
        assert_eq!(w.steps[0].duration, Duration::Time(30_000));
        assert_eq!(w.steps[0].target, Target::Power(Range::new(308, 308)));
        assert_eq!(w.steps[0].intensity, Intensity::Interval);
        assert_eq!(w.steps[0].name.as_deref(), Some("on"));
    }

    #[test]
    fn ramp_expands_into_six_segments_preserving_total_duration() {
        let mut b = WorkoutBuilder::new(200);
        b.warmup(
            StdDuration::from_secs(60),
            PowerSpec::pct(50.0),
            PowerSpec::pct(100.0),
        );
        let w = b.build();
        assert_eq!(w.steps.len(), RAMP_SEGMENTS as usize);
        let total: u32 = w
            .steps
            .iter()
            .map(|s| match s.duration {
                Duration::Time(ms) => ms,
                _ => panic!("ramp produced non-time step"),
            })
            .sum();
        assert_eq!(total, 60_000);
        // Power monotonically increases from ~50% (100 W) to ~100% (200 W).
        let first = match w.steps.first().unwrap().target {
            Target::Power(r) => r.low,
            _ => unreachable!(),
        };
        let last = match w.steps.last().unwrap().target {
            Target::Power(r) => r.low,
            _ => unreachable!(),
        };
        assert!(first < last);
        for s in &w.steps {
            assert_eq!(s.intensity, Intensity::Warmup);
        }
    }

    #[test]
    fn repeat_block_emits_marker_after_children() {
        let mut b = WorkoutBuilder::new(280);
        b.repeat_block(3, |b| {
            b.steady(
                StdDuration::from_secs(30),
                PowerSpec::pct(110.0),
                Intensity::Interval,
                None,
            );
            b.steady(
                StdDuration::from_secs(15),
                PowerSpec::pct(60.0),
                Intensity::Recovery,
                None,
            );
        });
        let w = b.build();
        assert_eq!(w.steps.len(), 3);
        assert_eq!(
            w.steps[2].duration,
            Duration::Repeat {
                from_step: 0,
                repetitions: 3
            }
        );
    }

    #[test]
    fn nested_repeat_block_jumps_to_inner_first_step() {
        let mut b = WorkoutBuilder::new(280);
        // Outer 3x { inner 2x { 30s, 15s } }
        b.repeat_block(3, |b| {
            b.repeat_block(2, |b| {
                b.steady(
                    StdDuration::from_secs(30),
                    PowerSpec::pct(110.0),
                    Intensity::Interval,
                    None,
                );
                b.steady(
                    StdDuration::from_secs(15),
                    PowerSpec::pct(60.0),
                    Intensity::Recovery,
                    None,
                );
            });
        });
        let w = b.build();
        // 2 children + inner marker + outer marker
        assert_eq!(w.steps.len(), 4);
        assert_eq!(
            w.steps[2].duration,
            Duration::Repeat {
                from_step: 0,
                repetitions: 2
            }
        );
        assert_eq!(
            w.steps[3].duration,
            Duration::Repeat {
                from_step: 0,
                repetitions: 3
            }
        );
    }

    #[test]
    fn empty_repeat_block_emits_nothing() {
        let mut b = WorkoutBuilder::new(280);
        b.repeat_block(3, |_| {});
        let w = b.build();
        assert!(w.steps.is_empty());
    }
}
