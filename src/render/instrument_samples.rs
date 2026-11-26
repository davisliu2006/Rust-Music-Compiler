/*!
 * Scan an instrument folder for pre-recorded note samples.
 */

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::types::error::ScoreError;

/**
 * Pre-recorded samples for one instrument, keyed by MIDI note number.
 * File names must be `<octave><degree><accidental?>.<ext>`.
 * Other files are ignored.
 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstrumentSamples {
    pub root: PathBuf,
    pub notes: BTreeMap<u8, PathBuf>
}

/**
 * Closest recorded sample for a requested MIDI pitch.
 * `shift_semitones` is `requested - sample` (positive = pitch up).
 */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleMatch<'a> {
    pub sample_midi: u8,
    pub path: &'a Path,
    pub shift_semitones: i16
}

impl InstrumentSamples {
    /**
     * Scan path for sample files.
     */
    pub fn load(path: &Path) -> Result<Self, ScoreError> {
        if !path.is_dir() {
            return Err(ScoreError::new(
                Some(path),
                None,
                "expected an instrument sample directory"
            ));
        }

        let mut notes = BTreeMap::new();
        let entries = fs::read_dir(path).map_err(|err| {
            ScoreError::new(
                Some(path),
                None,
                format!("failed to read sample directory: {err}")
            )
        })?;

        for entry in entries {
            let entry = entry.map_err(|err| {
                ScoreError::new(
                    Some(path),
                    None,
                    format!("failed to read sample directory entry: {err}")
                )
            })?;
            let file_path = entry.path();
            if !file_path.is_file() {
                continue;
            }
            let Some(stem) = file_path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Some(midi) = parse_note_name(stem) else {
                continue;
            };
            notes.insert(midi, file_path);
        }

        Ok(Self {
            root: path.to_path_buf(),
            notes
        })
    }

    /**
     * Resolve the closest sample for a MIDI pitch.
     * On tie, prefers the lower sample.
     */
    pub fn closest(&self, midi: u8) -> Option<SampleMatch<'_>> {
        if self.notes.is_empty() {
            return None;
        }

        let prev = self.notes.range(..=midi).next_back();
        let next = self.notes.range(midi..).next();

        let (sample_midi, path) = match (prev, next) {
            (Some((&p, pp)), Some((&n, np))) if p != n => {
                let dp = midi as i16 - p as i16;
                let dn = n as i16 - midi as i16;
                if dp <= dn {
                    (p, pp.as_path())
                } else {
                    (n, np.as_path())
                }
            }
            (Some((&p, pp)), _) => (p, pp.as_path()),
            (None, Some((&n, np))) => (n, np.as_path()),
            (None, None) => return None
        };

        Some(SampleMatch {
            sample_midi,
            path,
            shift_semitones: midi as i16 - sample_midi as i16
        })
    }
}

/**
 * Parse `<octave><degree><accidental?>` into a MIDI note number.
 * Octave is a signed integer, degree is `a`–`g`, accidental is `#` or `b`.
 */
fn parse_note_name(name: &str) -> Option<u8> {
    let bytes = name.as_bytes();
    if bytes.is_empty() {
        return None;
    }

    let mut i = 0;
    if bytes[0] == b'-' {
        i = 1;
    }
    let digit_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == digit_start {
        return None;
    }
    let octave: i16 = std::str::from_utf8(&bytes[..i]).ok()?.parse().ok()?;

    let degree = (*bytes.get(i)? as char).to_ascii_lowercase();
    let mut pc: i16 = match degree {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None
    };
    i += 1;

    if let Some(&b) = bytes.get(i) {
        match b {
            b'#' => {
                pc += 1;
                i += 1;
            }
            b'b' => {
                pc -= 1;
                i += 1;
            }
            _ => return None
        }
    }

    if i != bytes.len() {
        return None;
    }

    let midi = (octave+1) * 12 + pc;
    if (0..=127).contains(&midi) {
        Some(midi as u8)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_note_name, InstrumentSamples};
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn parse(name: &str) -> u8 {
        parse_note_name(name).unwrap_or_else(|| panic!("expected {name} to parse"))
    }

    #[test]
    fn parses_natural_sharp_flat_and_negative_octave() {
        assert_eq!(parse("4c"), 60);
        assert_eq!(parse("4a"), 69);
        assert_eq!(parse("4a#"), 70);
        assert_eq!(parse("4bb"), 70);
        assert_eq!(parse("4b"), 71);
        assert_eq!(parse("-1b"), 11);
        assert_eq!(parse("0a"), 21);
    }

    #[test]
    fn rejects_invalid_names() {
        assert!(parse_note_name("").is_none());
        assert!(parse_note_name("4h").is_none());
        assert!(parse_note_name("a").is_none());
        assert!(parse_note_name("4a##").is_none());
        assert!(parse_note_name("4violin-a").is_none());
        assert!(parse_note_name("MF A4").is_none());
        assert!(parse_note_name("c4").is_none());
        assert!(parse_note_name("a#4").is_none());
    }

    #[test]
    fn scans_folder_and_ignores_bad_names() {
        let root = unique_temp("instrument_samples");
        fs::create_dir_all(&root).unwrap();
        touch(&root.join("4a.flac"));
        touch(&root.join("3c#.wav"));
        touch(&root.join("readme.txt"));
        touch(&root.join("violin-a4.flac"));
        touch(&root.join("c4.flac"));
        fs::create_dir_all(root.join("subdir")).unwrap();

        let samples = InstrumentSamples::load(&root).unwrap();
        assert_eq!(samples.notes.len(), 2);
        assert_eq!(
            samples.notes.get(&69).map(|p| p.file_name().unwrap()),
            Some("4a.flac".as_ref())
        );
        assert_eq!(
            samples.notes.get(&49).map(|p| p.file_name().unwrap()),
            Some("3c#.wav".as_ref())
        );

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn closest_picks_exact_neighbor_and_tie() {
        let root = unique_temp("instrument_samples_closest");
        fs::create_dir_all(&root).unwrap();
        touch(&root.join("4c.flac")); // 60
        touch(&root.join("4e.flac")); // 64
        let samples = InstrumentSamples::load(&root).unwrap();

        let exact = samples.closest(60).unwrap();
        assert_eq!(exact.sample_midi, 60);
        assert_eq!(exact.shift_semitones, 0);

        let below = samples.closest(61).unwrap();
        assert_eq!(below.sample_midi, 60);
        assert_eq!(below.shift_semitones, 1);

        let above = samples.closest(63).unwrap();
        assert_eq!(above.sample_midi, 64);
        assert_eq!(above.shift_semitones, -1);

        // equidistant between 60 and 64 → prefer lower
        let tie = samples.closest(62).unwrap();
        assert_eq!(tie.sample_midi, 60);
        assert_eq!(tie.shift_semitones, 2);

        let empty = InstrumentSamples {
            root: root.clone(),
            notes: BTreeMap::new()
        };
        assert!(empty.closest(60).is_none());

        fs::remove_dir_all(&root).unwrap();
    }

    fn unique_temp(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("music_compiler_{label}_{nanos}"))
    }

    fn touch(path: &std::path::Path) {
        fs::write(path, []).unwrap();
    }
}
