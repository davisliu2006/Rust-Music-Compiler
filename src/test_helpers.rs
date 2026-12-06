//! Shared helpers for unit tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::types::command::{
    Articulation, Command, Frac, Modifier, NotePitch, Pitch, SpannedCommand
};
use crate::types::project::{
    CommandPart, CommandProject, Measure, MeasureKind, MeasurePart, MeasureProject
};

pub fn spanned(line: usize, command: Command) -> SpannedCommand {
    SpannedCommand { line, command }
}

pub fn frac(value: u8, dotted: bool) -> Frac {
    Frac { value, dotted }
}

pub fn pitch(octave: u8, degree: u8, modifier: Option<Modifier>) -> NotePitch {
    NotePitch {
        pitch: Pitch { octave, degree },
        modifier
    }
}

/** Default quarter note at pitch 4/1. */
pub fn note(line: usize) -> SpannedCommand {
    spanned(
        line,
        Command::Note {
            pitches: vec![pitch(4, 1, None)],
            dur: frac(4, false),
            articulation: Articulation::Default
        }
    )
}

/** Default quarter rest. */
pub fn rest(line: usize) -> SpannedCommand {
    spanned(
        line,
        Command::Rest {
            dur: frac(4, false)
        }
    )
}

pub fn measure(label: &str, line: usize, commands: Vec<SpannedCommand>) -> Measure {
    Measure {
        label: label.into(),
        kind: MeasureKind::Source { line },
        commands
    }
}

pub fn measure_part(name: &str, measures: Vec<Measure>) -> MeasurePart {
    MeasurePart {
        path: PathBuf::from(format!("/score/{name}.score")),
        instrument: name.into(),
        measures
    }
}

pub fn measure_project(main: Vec<Measure>, parts: Vec<MeasurePart>) -> MeasureProject {
    MeasureProject {
        root: PathBuf::from("/score"),
        main,
        parts
    }
}

pub fn command_part(name: &str, commands: Vec<SpannedCommand>) -> CommandPart {
    CommandPart {
        path: PathBuf::from(format!("/score/{name}.score")),
        instrument: name.into(),
        commands
    }
}

pub fn command_project(main: Vec<SpannedCommand>, parts: Vec<CommandPart>) -> CommandProject {
    CommandProject {
        root: PathBuf::from("/score"),
        main,
        parts
    }
}

/** Unique temp directory under the system temp path, created on disk. */
pub fn temp_root(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("music_compiler_{name}_{nanos}"));
    fs::create_dir_all(&root).unwrap();
    root
}

pub fn write(root: &Path, name: &str, contents: &str) {
    fs::write(root.join(name), contents).unwrap();
}
