/*!
 * Shared data types for pipeline stages.
 */

pub mod command;
pub mod error;
pub mod event;
pub mod instrument_class;
pub mod project;
pub mod score_config;

pub use command::{Command, SpannedCommand};
pub use error::ScoreError;
pub use event::{EventProject, NoteEvent};
pub use instrument_class::{instrument_class, InstrumentClass};
pub use project::{
    CommandPart, CommandProject, Measure, MeasureKind, MeasurePart, MeasureProject
};
pub use score_config::{load_score_config, ScoreConfig, ScoreOutput, ScorePartRef};
