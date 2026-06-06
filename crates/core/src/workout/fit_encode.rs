//! Minimal FIT binary encoder (header, definition/data records, CRC).
//!
//! Internal helper for [`super::write`]; implemented by the FIT I/O sub-agent
//! following Garmin's "Encoding Workout Files" cookbook.
