/*!
 * Internal types and helpers used by the linker.
 */

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::types::command::SpannedCommand;
use crate::types::error::ScoreError;

/**
 * Blocks for an instrument part.
 */
pub(crate) struct PartBlocks {
    pub path: PathBuf,
    pub instrument: String,
    pub blocks: Vec<MeasureBlock>
}

/**
 * Measures within a block, starting with a labeled measure.
 */
pub(crate) struct MeasureBlock {
    pub label: String,
    pub line: usize,
    pub measures: Vec<MeasureInBlock>
}

/**
 * One measure inside a MeasureBlock.
 */
#[derive(Default)]
pub(crate) struct MeasureInBlock {
    pub line: usize,
    pub body: Vec<SpannedCommand>
}

pub(crate) struct LabelRef {
    pub path: PathBuf,
    pub line: usize
}

/**
 * Measure position as block name and index within block.
 */
pub(crate) struct MeasurePosition {
    pub label: String,
    pub index: usize
}

/**
 * Display label for a measure at index within a labeled block.
 */
pub(crate) fn measure_label(block_label: &str, index: usize) -> String {
    if index == 0 {
        block_label.to_string()
    } else {
        String::new()
    }
}

pub(crate) fn link_err(
    path: Option<&Path>,
    line: Option<usize>,
    message: impl Into<String>
) -> ScoreError {
    ScoreError::new(path, line, message)
}

pub(crate) fn check_duplicate_labels(
    blocks: &[MeasureBlock],
    path: Option<&Path>
) -> Result<(), ScoreError> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for block in blocks {
        if let Some(prev_line) = seen.insert(block.label.as_str(), block.line) {
            return Err(link_err(
                path,
                Some(block.line),
                format!(
                    "duplicate measure label `{}` (first seen on line {prev_line})",
                    block.label
                )
            ));
        }
    }
    Ok(())
}
