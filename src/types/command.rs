/*!
 * Typed flat command list produced by the first parse pass.
 */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyLetter {A, B, C, D, E, F, G}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {Major, Minor}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {Nat, Sharp, Flat}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Articulation {Default, Staccato, Legato, Roll, Accent}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dynamic {Pp, P, Mp, Mf, F, Ff}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SustainAction {Begin, Reset, End}

/**
 * Octave (1–8) and scale degree (1–7).
 * In score text this is written as `<octave><degree>` (e.g. `41` = octave 4, degree 1).
 */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pitch {
    pub octave: u8,
    pub degree: u8
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frac {
    pub value: u8,
    pub dotted: bool
}

/**
 * One pitch in a note command.
 */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotePitch {
    pub pitch: Pitch,
    pub modifier: Option<Modifier>
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Instrument {
        name: String
    },
    Measure {
        /** Label, or `None` to continue the previous labeled measure. */
        label: Option<String>
    },
    Tempo {
        bpm: f64
    },
    Time {
        num: u32,
        denom: u32
    },
    Key {
        tonic: KeyLetter,
        modifier: Option<Modifier>,
        mode: Mode
    },
    Note {
        /** One or more simultaneous pitches. */
        pitches: Vec<NotePitch>,
        dur: Frac,
        articulation: Articulation
    },
    Gnote {
        /** One or more successive pitches. */
        pitches: Vec<NotePitch>
    },
    Tie {
        dur: Frac
    },
    Rest {
        dur: Frac
    },
    Dynamic {
        level: Dynamic,
        fade: bool
    },
    /** Register-mapped velocity around `level` by ±`percent`. */
    AutoDynamic {
        level: Dynamic,
        percent: u32
    },
    Sustain {
        action: SustainAction
    },
    Repeat {
        label: String
    }
}

impl Command {
    /**
     * Source keyword for this command.
     */
    pub fn keyword(&self) -> &'static str {
        match self {
            Command::Instrument { .. } => "instrument",
            Command::Measure { .. } => "measure",
            Command::Tempo { .. } => "tempo",
            Command::Time { .. } => "time",
            Command::Key { .. } => "key",
            Command::Note { .. } => "note",
            Command::Gnote { .. } => "gnote",
            Command::Tie { .. } => "tie",
            Command::Rest { .. } => "rest",
            Command::Dynamic { .. } => "dynamic",
            Command::AutoDynamic { .. } => "autodynamic",
            Command::Sustain { .. } => "sustain",
            Command::Repeat { .. } => "repeat"
        }
    }
}

/**
 * A command tagged with its 1-based source line number.
 */
#[derive(Debug, Clone, PartialEq)]
pub struct SpannedCommand {
    pub line: usize,
    pub command: Command
}
