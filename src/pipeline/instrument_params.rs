/*!
 * Per-instrument-class analyzer parameters.
 */

use crate::types::instrument_class::{instrument_class, InstrumentClass};

/**
 * Grace note duration in beats.
 */
pub fn grace_beats(instrument: &str) -> f64 {
    match instrument_class(instrument) {
        Some(InstrumentClass::String) => 0.25,
        _ => 0.125
    }
}

/**
 * Roll stagger duration in beats.
 */
pub fn roll_beats(instrument: &str) -> f64 {
    grace_beats(instrument)
}
