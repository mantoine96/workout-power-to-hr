//! `workout-core`: convert structured, power-targeted FIT workout files into
//! heart-rate-targeted workouts driven by an individual athlete profile.
//!
//! Platform-agnostic and wasm-safe: no filesystem or wall-clock access lives in
//! this crate. It is the shared core reused by the (future) web app and Karoo
//! extension.

pub mod athlete;
pub mod build;
pub mod convert;
pub mod error;
pub mod model;
pub mod workout;

pub use error::{Error, Result};
