/*!
 * Load InstrumentSamples for each instrument in the provided
 * bank.
 */

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::render::instrument_samples::InstrumentSamples;
use crate::types::error::ScoreError;

/**
 * Loaded InstrumentSamples under a bank root.
 * Keyed by instrument name.
 */
#[derive(Debug, Default)]
pub struct SampleBank {
    root: PathBuf,
    instruments: HashMap<String, InstrumentSamples>
}

impl SampleBank {
    pub fn load(root: &Path) -> Result<Self, ScoreError> {
        if !root.is_dir() {
            return Err(ScoreError::new(
                Some(root),
                None,
                "expected a sample bank directory"
            ));
        }

        let mut instruments = HashMap::new();
        let entries = std::fs::read_dir(root).map_err(|err| {
            ScoreError::new(
                Some(root),
                None,
                format!("failed to read sample bank: {err}")
            )
        })?;

        for entry in entries {
            let entry = entry.map_err(|err| {
                ScoreError::new(
                    Some(root),
                    None,
                    format!("failed to read sample bank entry: {err}")
                )
            })?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let samples = InstrumentSamples::load(&path)?;
            if !samples.notes.is_empty() {
                instruments.insert(name.to_string(), samples);
            }
        }

        Ok(Self {
            root: root.to_path_buf(),
            instruments
        })
    }

    pub(crate) fn instrument(&self, name: &str) -> Result<&InstrumentSamples, ScoreError> {
        self.instruments.get(name).ok_or_else(|| {
            ScoreError::new(
                Some(&self.root),
                None,
                format!("no samples for instrument `{name}`")
            )
        })
    }
}
