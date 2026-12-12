/*!
 * Conversion helpers for notation export.
 */

use ferraus_score::model::Event;

use crate::pipeline::analyzer_conversions::{
    letter_pc, pitch_to_midi, resolve_modifier, scale_letters, shift_octave, KeyState
};
use crate::types::command::{Dynamic, Frac, KeyLetter, Mode, Modifier, Pitch};
use crate::types::error::ScoreError;

/**
 * Number of ferraus time units in a quarter note.
 */
pub(crate) const QUARTER_NOTE_DIVISIONS: u32 = 48;

/**
 * Written pitch for export.
 */
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WrittenPitch {
    /** Letter pitch for ferraus. */
    pub step: char,
    /** Accidental for ferraus. */
    pub alter: i8,
    /** Octave for ferraus. */
    pub octave: i8,
    /** MIDI number for other checks. */
    pub midi: u8
}

/**
 * Return the written pitch for the active key.
 */
pub(crate) fn spell_pitch(
    pitch: Pitch,
    explicit: Option<Modifier>,
    key: KeyState
) -> Option<WrittenPitch> {
    let letter = scale_letters(key)[usize::from(pitch.degree) - 1];
    let applied = resolve_modifier(pitch, explicit, key);
    let alter = match applied {
        Some(Modifier::Sharp) => 1,
        Some(Modifier::Flat) => -1,
        Some(Modifier::Nat) | None => 0
    };
    let midi = pitch_to_midi(pitch, applied, key)?;
    Some(WrittenPitch {
        step: letter_char(letter),
        alter,
        octave: shift_octave(pitch, key) as i8,
        midi
    })
}

/**
 * Convert a KeyState to a ferraus circle-of-fifths index.
 */
pub(crate) fn key_fifths(key: KeyState) -> i8 {
    let tonic_pc = {
        let mut pc = letter_pc(key.tonic);
        match key.tonic_modifier {
            Some(Modifier::Sharp) => pc += 1,
            Some(Modifier::Flat) => pc -= 1,
            Some(Modifier::Nat) | None => {}
        }
        (pc%12 + 12) % 12
    };
    let sig_pc = match key.mode {
        Mode::Major => tonic_pc,
        Mode::Minor => (tonic_pc+3) % 12
    };
    let sharp_keys = [0i16, 7, 2, 9, 4, 11, 6, 1];
    let flat_keys = [0i16, 5, 10, 3, 8, 1, 6];
    if let Some(n) = sharp_keys.iter().position(|&pc| pc == sig_pc) {
        return n as i8;
    }
    if let Some(n) = flat_keys.iter().position(|&pc| pc == sig_pc) {
        return -(n as i8);
    }
    0
}

/**
 * Check if two keys are equal.
 */
pub(crate) fn key_eq(a: &KeyState, b: &KeyState) -> bool {
    a.tonic == b.tonic && a.tonic_modifier == b.tonic_modifier && a.mode == b.mode
}

/**
 * Convert a Frac to the number of ferraus divisions.
 */
pub(crate) fn frac_to_divisions(dur: Frac) -> Result<u32, ScoreError> {
    let base = match dur.value {
        1 | 2 | 4 | 8 | 12 | 16 => QUARTER_NOTE_DIVISIONS * 4 / u32::from(dur.value),
        other => {
            return Err(ScoreError::new(
                None,
                None,
                format!("unsupported duration value {other}")
            ));
        }
    };
    Ok(if dur.dotted { base*3/2 } else { base })
}

/**
 * Convert a beat count to ferraus divisions.
 */
pub(crate) fn beats_to_divisions(beats: f64) -> u32 {
    (beats * f64::from(QUARTER_NOTE_DIVISIONS)).round() as u32
}

/**
 * Set printed note type and dots from a Frac.
 */
pub(crate) fn apply_frac_type(event: &mut Event, dur: Frac) {
    let note_type = match dur.value {
        1 => "whole",
        2 => "half",
        4 => "quarter",
        8 | 12 => "eighth",
        16 => "16th",
        _ => "quarter"
    };
    event.note_type = Some(note_type.into());
    event.dots = if dur.dotted { 1 } else { 0 };
}

/**
 * Check if a duration is a triplet.
 */
pub(crate) fn is_triplet_dur(duration: u32) -> bool {
    duration == QUARTER_NOTE_DIVISIONS/3
}

/**
 * Convert a Dynamic to a ferraus dynamic name.
 */
pub(crate) fn dynamic_name(level: Dynamic) -> String {
    match level {
        Dynamic::Pp => "pp",
        Dynamic::P => "p",
        Dynamic::Mp => "mp",
        Dynamic::Mf => "mf",
        Dynamic::F => "f",
        Dynamic::Ff => "ff"
    }
    .into()
}

/**
 * Select which hairpin to use based on relative strength.
 */
pub(crate) fn hairpin_suffix(from: Dynamic, to: Dynamic) -> Option<&'static str> {
    let from_rank = dynamic_rank(from);
    let to_rank = dynamic_rank(to);
    if to_rank > from_rank {
        Some("\\<")
    } else if to_rank < from_rank {
        Some("\\>")
    } else {
        None
    }
}

/**
 * Return the relative strength of a dynamic for comparison.
 */
fn dynamic_rank(level: Dynamic) -> u8 {
    match level {
        Dynamic::Pp => 0,
        Dynamic::P => 1,
        Dynamic::Mp => 2,
        Dynamic::Mf => 3,
        Dynamic::F => 4,
        Dynamic::Ff => 5
    }
}

/**
 * Convert a KeyLetter to a ferraus letter.
 */
fn letter_char(letter: KeyLetter) -> char {
    match letter {
        KeyLetter::A => 'A',
        KeyLetter::B => 'B',
        KeyLetter::C => 'C',
        KeyLetter::D => 'D',
        KeyLetter::E => 'E',
        KeyLetter::F => 'F',
        KeyLetter::G => 'G'
    }
}

#[cfg(test)]
mod tests {
    use super::hairpin_suffix;
    use crate::types::command::Dynamic;

    #[test]
    fn hairpin_suffix_crescendo_and_diminuendo() {
        assert_eq!(hairpin_suffix(Dynamic::P, Dynamic::F), Some("\\<"));
        assert_eq!(hairpin_suffix(Dynamic::F, Dynamic::P), Some("\\>"));
        assert_eq!(hairpin_suffix(Dynamic::Mf, Dynamic::Mf), None);
    }
}
