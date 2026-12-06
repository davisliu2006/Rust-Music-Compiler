/*!
 * Timed note events produced by the analyzer.
 */

use std::path::PathBuf;

use super::command::Articulation;

#[derive(Debug, Clone, PartialEq)]
pub struct NoteEvent {
    pub instrument: String,
    /** MIDI note number. */
    pub midi: u8,
    /** Start time in seconds. */
    pub start: f64,
    /** Duration in seconds. */
    pub duration: f64,
    /** Velocity at start. */
    pub velocity_start: f64,
    /** Velocity at end. */
    pub velocity_end: f64,
    pub articulation: Articulation,
    /** Sustain length after duration (seconds). */
    pub sustain_len: f64,
    /** Slurred into a following abutting same-part note. */
    pub legato_out: bool,
    /** Previous same-part note slurred into this one. */
    pub legato_in: bool
}

/**
 * Project converted to note events.
 */
#[derive(Debug, Clone, PartialEq)]
pub struct EventProject {
    pub root: PathBuf,
    /** Full piece length in seconds, including trailing rests. */
    pub duration: f64,
    pub events: Vec<NoteEvent>
}
