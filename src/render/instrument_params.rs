/*!
 * Per-instrument render paramaters.
 */

/**
 * Default fade length of note.
 */
pub const DEFAULT_FADE_SECS: f64 = 0.01;

/**
 * Damper fade after pedal lift.
 */
pub const DAMPER_FADE_SECS: f64 = 0.1;

/**
 * Staccato body (full level) and fade lengths in seconds.
 */
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaccatoParams {
    pub body_secs: f64,
    pub fade_secs: f64
}

const DEFAULT_STACCATO: StaccatoParams = StaccatoParams {
    body_secs: 0.1,
    fade_secs: 0.1
};

/**
 * Staccato timings for a score instrument name.
 */
pub fn staccato_params(instrument: &str) -> StaccatoParams {
    match instrument {
        "piano" => StaccatoParams {
            body_secs: 0.1,
            fade_secs: 0.1
        },
        "violin" | "viola" => StaccatoParams {
            body_secs: 0.2,
            fade_secs: 0.1
        },
        _ => DEFAULT_STACCATO
    }
}

/**
 * Struck instruments ignore velocity fades within notes.
 */
pub fn uses_constant_velocity(instrument: &str) -> bool {
    instrument == "piano"
}
