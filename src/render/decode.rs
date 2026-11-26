/*!
 * Decode sample files to raw mono float PCM.
 */

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::types::error::ScoreError;

/**
 * Decode a FLAC file to mono f32 samples in [-1, 1].
 */
pub fn decode_flac_mono(path: &Path) -> Result<Vec<f32>, ScoreError> {
    let mut reader = claxon::FlacReader::open(path).map_err(|err| {
        ScoreError::new(
            Some(path),
            None,
            format!("failed to open flac: {err}")
        )
    })?;

    let info = reader.streaminfo();
    let channels = info.channels as usize;
    if channels == 0 {
        return Err(ScoreError::new(
            Some(path),
            None,
            "flac has zero channels"
        ));
    }

    let bits = info.bits_per_sample;
    let scale = ((1i64 << (bits.saturating_sub(1))) as f32).max(1.0);

    let mut mono = Vec::new();
    let mut frame = Vec::with_capacity(channels);
    for sample in reader.samples() {
        let sample = sample.map_err(|err| {
            ScoreError::new(
                Some(path),
                None,
                format!("failed to decode flac: {err}")
            )
        })?;
        frame.push(sample as f32 / scale);
        if frame.len() == channels {
            let sum: f32 = frame.iter().sum();
            mono.push(sum / channels as f32);
            frame.clear();
        }
    }

    Ok(mono)
}

/**
 * Path-keyed cache of decoded mono buffers.
 */
#[derive(Debug, Default)]
pub struct SampleCache {
    decoded: HashMap<PathBuf, Vec<f32>>
}

impl SampleCache {
    pub fn get_or_decode(&mut self, path: &Path) -> Result<&[f32], ScoreError> {
        if !self.decoded.contains_key(path) {
            let samples = decode_flac_mono(path)?;
            self.decoded.insert(path.to_path_buf(), samples);
        }
        Ok(self.decoded.get(path).unwrap().as_slice())
    }
}
