/*!
 * Pure conversion helpers used by the analyzer (timing, dynamics, pitch).
 */

use std::collections::HashMap;

use crate::types::command::{Dynamic, Frac, KeyLetter, Mode, Modifier, Pitch};

#[derive(Clone, Copy)]
pub(crate) struct KeyState {
    pub tonic: KeyLetter,
    pub tonic_modifier: Option<Modifier>,
    pub mode: Mode
}

impl Default for KeyState {
    fn default() -> Self {
        Self {
            tonic: KeyLetter::C,
            tonic_modifier: None,
            mode: Mode::Major
        }
    }
}

/**
 * Linear interpolation.
 */
pub(crate) fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b-a) * t.clamp(0.0, 1.0)
}

/**
 * Length of a measure in beats.
 */
pub(crate) fn measure_beats(num: u32, denom: u32) -> f64 {
    f64::from(num)*4.0 / f64::from(denom)
}

pub(crate) fn frac_to_beats(frac: Frac) -> f64 {
    let base = 4.0 / f64::from(frac.value);
    if frac.dotted {
        base*1.5
    } else {
        base
    }
}

pub(crate) fn beats_to_secs(beats: f64, bpm: f64) -> f64 {
    beats * 60.0/bpm
}

/**
 * Map a dynamic to a velocity in [0, 1].
 */
pub(crate) fn dynamic_to_velocity(level: Dynamic) -> f64 {
    match level {
        Dynamic::Pp => 0.15,
        Dynamic::P => 0.3,
        Dynamic::Mp => 0.45,
        Dynamic::Mf => 0.65,
        Dynamic::F => 0.8,
        Dynamic::Ff => 1.0
    }
}

/**
 * Resolve accidental: explicit > measure carry > key sig.
 */
pub(crate) fn resolve_modifier(
    pitch: Pitch,
    explicit: Option<Modifier>,
    accidentals: &mut HashMap<u8, Modifier>,
    key: KeyState
) -> Option<Modifier> {
    if let Some(m) = explicit {
        accidentals.insert(pitch.degree, m);
        return Some(m);
    }
    if let Some(&m) = accidentals.get(&pitch.degree) {
        return Some(m);
    }
    key_signature_modifier(pitch.degree, key)
}

/**
 * Key-signature accidental for a scale degree, if any.
 */
fn key_signature_modifier(degree: u8, key: KeyState) -> Option<Modifier> {
    let letter = scale_letters(key)[(degree as usize)-1];
    key_signature_accidentals(key).get(&letter).copied()
}

/**
 * Convert a relative pitch and accidental to a MIDI note number.
 */
pub(crate) fn pitch_to_midi(pitch: Pitch, applied: Option<Modifier>, key: KeyState) -> Option<u8> {
    let letter = scale_letters(key)[(pitch.degree as usize) - 1];
    let mut pc = letter_pc(letter);
    match applied {
        Some(Modifier::Sharp) => pc += 1,
        Some(Modifier::Flat) => pc -= 1,
        Some(Modifier::Nat) => {}
        None => {
            // no explicit/carried accidental: apply key signature if present
            if let Some(m) = key_signature_modifier(pitch.degree, key) {
                match m {
                    Modifier::Sharp => pc += 1,
                    Modifier::Flat => pc -= 1,
                    Modifier::Nat => {}
                }
            }
        }
    }

    // normalize pc into 0..12 and carry octave
    let mut octave = pitch.octave as i16;
    while pc < 0 {
        pc += 12;
        octave -= 1;
    }
    while pc >= 12 {
        pc -= 12;
        octave += 1;
    }

    let midi = (octave+1)*12 + pc;
    if (0..=127).contains(&midi) {
        Some(midi as u8)
    } else {
        None
    }
}

/**
 * Letter names for scale degrees 1–7 in the active key.
 */
fn scale_letters(key: KeyState) -> [KeyLetter; 7] {
    const ORDER: [KeyLetter; 7] = [
        KeyLetter::A,
        KeyLetter::B,
        KeyLetter::C,
        KeyLetter::D,
        KeyLetter::E,
        KeyLetter::F,
        KeyLetter::G
    ];
    let start = match key.tonic {
        KeyLetter::A => 0,
        KeyLetter::B => 1,
        KeyLetter::C => 2,
        KeyLetter::D => 3,
        KeyLetter::E => 4,
        KeyLetter::F => 5,
        KeyLetter::G => 6
    };
    let mut out = [KeyLetter::A; 7];
    for i in 0..7 {
        out[i] = ORDER[(start+i)%7];
    }
    out
}

/**
 * Pitch class of a natural letter name (C = 0).
 */
fn letter_pc(letter: KeyLetter) -> i16 {
    match letter {
        KeyLetter::C => 0,
        KeyLetter::D => 2,
        KeyLetter::E => 4,
        KeyLetter::F => 5,
        KeyLetter::G => 7,
        KeyLetter::A => 9,
        KeyLetter::B => 11
    }
}

/**
 * Circle-of-fifths accidentals for key (via its relative major).
 */
fn key_signature_accidentals(key: KeyState) -> HashMap<KeyLetter, Modifier> {
    let mut map = HashMap::new();
    let sharps = [
        KeyLetter::F,
        KeyLetter::C,
        KeyLetter::G,
        KeyLetter::D,
        KeyLetter::A,
        KeyLetter::E,
        KeyLetter::B
    ];
    let flats = [
        KeyLetter::B,
        KeyLetter::E,
        KeyLetter::A,
        KeyLetter::D,
        KeyLetter::G,
        KeyLetter::C,
        KeyLetter::F
    ];

    let tonic_pc = {
        let mut pc = letter_pc(key.tonic);
        match key.tonic_modifier {
            Some(Modifier::Sharp) => pc += 1,
            Some(Modifier::Flat) => pc -= 1,
            Some(Modifier::Nat) | None => {}
        }
        (pc%12 + 12) % 12
    };

    // Key signature is determined by the relative major.
    let sig_pc = match key.mode {
        Mode::Major => tonic_pc,
        Mode::Minor => (tonic_pc + 3) % 12
    };

    let sharp_keys = [0i16, 7, 2, 9, 4, 11, 6, 1]; // C G D A E B F# C#
    let flat_keys = [0i16, 5, 10, 3, 8, 1, 6]; // C F Bb Eb Ab Db Gb

    if let Some(n) = sharp_keys.iter().position(|&pc| pc == sig_pc) {
        for letter in sharps.iter().take(n) {
            map.insert(*letter, Modifier::Sharp);
        }
        return map;
    }
    if let Some(n) = flat_keys.iter().position(|&pc| pc == sig_pc) {
        for letter in flats.iter().take(n) {
            map.insert(*letter, Modifier::Flat);
        }
    }
    map
}

// TESTS

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frac_to_beats_matches_note_lengths() {
        assert!((frac_to_beats(Frac { value: 4, dotted: false }) - 1.0).abs() < 1e-9);
        assert!((frac_to_beats(Frac { value: 8, dotted: false }) - 0.5).abs() < 1e-9);
        assert!((frac_to_beats(Frac { value: 4, dotted: true }) - 1.5).abs() < 1e-9);
    }
}
