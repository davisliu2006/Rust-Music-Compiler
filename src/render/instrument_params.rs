/*!
 * Per-instrument-class render paramaters.
 */

/**
 * Default fade length of note.
 */
pub const DEFAULT_FADE_SECS: f64 = 0.01;

/**
 * Damper fade after pedal lift.
 */
pub const DAMPER_FADE_SECS: f64 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstrumentClass {
    Piano,
    String,
    Woodwind,
    Brass
}

/**
 * Map an instrument name to its class.
 */
pub fn instrument_class(instrument: &str) -> Option<InstrumentClass> {
    Some(match instrument {
        "piano" => InstrumentClass::Piano,
        "violin" | "viola" | "cello" | "double-bass" => InstrumentClass::String,
        "flute" | "clarinet" | "oboe" | "saxophone" | "bassoon" => InstrumentClass::Woodwind,
        "trumpet" | "trombone" | "horn" | "euphonium" | "tuba" => InstrumentClass::Brass,
        _ => return None
    })
}

/**
 * Staccato body (full level) and fade lengths in seconds.
 */
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaccatoParams {
    pub body_secs: f64,
    pub fade_secs: f64
}

/**
 * Staccato timings by instrument.
 */
pub fn staccato_params(instrument: &str) -> StaccatoParams {
    match instrument_class(instrument) {
        Some(InstrumentClass::Piano) => StaccatoParams {
            body_secs: 0.1,
            fade_secs: 0.1
        },
        Some(InstrumentClass::String) => StaccatoParams {
            body_secs: 0.2,
            fade_secs: 0.1
        },
        Some(InstrumentClass::Woodwind) | Some(InstrumentClass::Brass) => StaccatoParams {
            body_secs: 0.1,
            fade_secs: 0.1
        },
        None => StaccatoParams {
            body_secs: 0.1,
            fade_secs: 0.1
        }
    }
}

/**
 * Struck instruments ignore velocity fades within notes.
 */
pub fn uses_constant_velocity(instrument: &str) -> bool {
    matches!(
        instrument_class(instrument),
        Some(InstrumentClass::Piano)
    )
}

/**
 * Whether the renderer supports sustain pedal for the instrument.
 */
pub fn sustain_enabled(instrument: &str) -> bool {
    matches!(
        instrument_class(instrument),
        Some(InstrumentClass::Piano)
    )
}

/**
 * Legato fade length.
 */
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegatoParams {
    pub overlap_secs: f64
}

/**
 * Legato overlap by instrument.
 */
pub fn legato_params(instrument: &str) -> Option<LegatoParams> {
    match instrument_class(instrument) {
        Some(InstrumentClass::String) => Some(LegatoParams {
            overlap_secs: 0.1
        }),
        _ => None
    }
}
