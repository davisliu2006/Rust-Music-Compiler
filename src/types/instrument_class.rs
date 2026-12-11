/*!
 * Shared instrument classification.
 */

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
