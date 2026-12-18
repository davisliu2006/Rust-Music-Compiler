/*!
 * Per-instrument-class analyzer parameters.
 */

use crate::types::instrument_class::{instrument_class, InstrumentClass};

/**
 * Grace note duration in seconds.
 */
pub fn grace_secs(instrument: &str) -> f64 {
    match instrument_class(instrument) {
        Some(InstrumentClass::String) => 0.125,
        _ => 0.0625
    }
}

/**
 * Roll stagger duration in seconds.
 */
pub fn roll_secs(instrument: &str) -> f64 {
    grace_secs(instrument)
}
