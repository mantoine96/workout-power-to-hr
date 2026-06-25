//! Workout construction: a small fluent builder, named protocol templates,
//! and a serializable spec format.
//!
//! The output `Workout` plugs straight into the existing FIT writer
//! ([`crate::workout::write::write_workout`]) and HR conversion
//! ([`crate::convert::convert_workout`]) — this module adds no I/O.

pub mod builder;
pub mod spec;
pub mod templates;

pub use builder::{PowerSpec, WorkoutBuilder};
pub use spec::{
    compile_spec, parse_duration_str, parse_power_str, Spec, SpecError, SpecSport, SpecStep,
};
pub use templates::{
    ronnestad, ronnestad_spec, sweet_spot, sweet_spot_spec, threshold, threshold_spec, vo2max,
    vo2max_spec, IntervalParams, RonnestadParams, WarmupCooldown,
};
