/*!
 * Score project types (loader output and linker measure-aligned output).
 */

use std::path::PathBuf;

use super::command::SpannedCommand;

/**
 * One instrument part composed of commands.
 */
#[derive(Debug, Clone, PartialEq)]
pub struct CommandPart {
    pub path: PathBuf,
    pub instrument: String,
    pub commands: Vec<SpannedCommand>
}

/**
 * Project composed of commands (main and parts).
 */
#[derive(Debug, Clone, PartialEq)]
pub struct CommandProject {
    pub root: PathBuf,
    pub main: Vec<SpannedCommand>,
    pub parts: Vec<CommandPart>
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureKind {
    /** Present in the source file at a 1-based line. */
    Source { line: usize },
    /** Padded full-bar rest. */
    WholeRest,
    /** Empty metadata shell. */
    EmptyMain
}

/**
 * One measure composed of commands.
 */
#[derive(Debug, Clone, PartialEq)]
pub struct Measure {
    pub label: String,
    pub kind: MeasureKind,
    pub commands: Vec<SpannedCommand>
}

/**
 * One instrument part composed of measures.
 */
#[derive(Debug, Clone, PartialEq)]
pub struct MeasurePart {
    pub path: PathBuf,
    pub instrument: String,
    pub measures: Vec<Measure>
}

/**
 * Project composed of measures (main and parts).
 */
#[derive(Debug, Clone, PartialEq)]
pub struct MeasureProject {
    pub root: PathBuf,
    pub main: Vec<Measure>,
    pub parts: Vec<MeasurePart>
}
