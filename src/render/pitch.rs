/*!
 * Render pitch (by pitch-shifting) and duration.
 * Pitch shift uses PSOLA so preserve formants.
 */

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ferraus_pitch::psola;
use ferraus_pitch::pyin::{self, PitchFrame, PyinOptions};

/**
 * Cache of pitch tracks and shifted sample buffers.
 */
#[derive(Debug)]
pub struct PitchCache {
    sample_rate: u32,
    /** Pitch tracks. */
    tracks: HashMap<PathBuf, Vec<PitchFrame>>,
    /** Shifted samples. */
    shifted: HashMap<(PathBuf, i16), Vec<f32>>
}

impl PitchCache {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate,
            tracks: HashMap::new(),
            shifted: HashMap::new()
        }
    }

    /**
     * Shift pitch of the note.
     */
    pub fn get_shifted(&mut self, path: &Path, input: &[f32], semitones: i16) -> Vec<f32> {
        if semitones == 0 {
            return input.to_vec();
        }

        let key = (path.to_path_buf(), semitones);
        if !self.shifted.contains_key(&key) {
            if !self.tracks.contains_key(path) {
                self.tracks
                    .insert(path.to_path_buf(), analyze_pitch(input, self.sample_rate));
            }
            let frames = self.tracks.get(path).expect("pitch track inserted above");
            let shifted = pitch_shift(input, semitones, self.sample_rate, frames);
            self.shifted.insert(key.clone(), shifted);
        }
        self.shifted
            .get(&key)
            .expect("shifted sample inserted above")
            .clone()
    }
}

/**
 * Estimate a pitch track for PSOLA.
 */
pub fn analyze_pitch(input: &[f32], sample_rate: u32) -> Vec<PitchFrame> {
    pyin::track(input, sample_rate, &PyinOptions::default())
}

/**
 * Pitch-shift mono PCM by semitones using PSOLA.
 */
pub fn pitch_shift(
    input: &[f32],
    semitones: i16,
    sample_rate: u32,
    pitch_frames: &[PitchFrame]
) -> Vec<f32> {
    if input.is_empty() || semitones == 0 {
        return input.to_vec();
    }
    if pitch_frames.is_empty() {
        return input.to_vec();
    }

    let ratio = f64::powf(2.0, f64::from(semitones) / 12.0);
    let ratios = vec![ratio; pitch_frames.len()];
    let channels = [input.to_vec()];
    let shifted = psola::shift_with_track(
        &channels,
        input,
        sample_rate,
        pitch_frames,
        &ratios
    );
    shifted.into_iter().next().unwrap_or_default()
}

/**
 * Truncate samples to `len` (no fade).
 */
pub fn fit_duration(samples: &mut Vec<f32>, len: usize) {
    if samples.len() > len {
        samples.truncate(len);
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;
    use std::path::Path;

    use super::{analyze_pitch, fit_duration, pitch_shift, PitchCache};
    use crate::test_helpers::approx_eq_sample;

    fn sine(sr: u32, hz: f64, secs: f64) -> Vec<f32> {
        let n = (f64::from(sr) * secs) as usize;
        (0..n)
            .map(|i| f64::sin(2.0 * PI * hz * i as f64 / f64::from(sr)) as f32)
            .collect()
    }

    #[test]
    fn pitch_shift_preserves_length() {
        let sr = 16000;
        let input = sine(sr, 220.0, 0.4);
        let frames = analyze_pitch(&input, sr);
        let up = pitch_shift(&input, 3, sr, &frames);
        assert_eq!(up.len(), input.len());
    }

    #[test]
    fn pitch_up_raises_fundamental() {
        let sr = 16000;
        let f0 = 220.0;
        let input = sine(sr, f0, 0.5);
        let frames = analyze_pitch(&input, sr);
        let up = pitch_shift(&input, 3, sr, &frames);
        let expect = f0 * f64::powf(2.0, 3.0 / 12.0);
        let measured = rough_pitch(&up, sr, expect);
        let cents = 1200.0 * f64::log2(measured / expect);
        assert!(cents.abs() < 30.0, "got {measured} Hz, want ~{expect} Hz ({cents} cents)");
    }

    #[test]
    fn fit_duration_truncates() {
        let mut samples = vec![1.0; 100];
        fit_duration(&mut samples, 50);
        assert_eq!(samples.len(), 50);
        assert!(approx_eq_sample(f64::from(samples[49]), 1.0));
    }

    #[test]
    fn pitch_cache_reuses_shifted_buffer() {
        let sr = 16000;
        let input = sine(sr, 220.0, 0.4);
        let path = Path::new("cache-test");
        let mut cache = PitchCache::new(sr);
        let a = cache.get_shifted(path, &input, 3);
        let b = cache.get_shifted(path, &input, 3);
        assert_eq!(a, b);
        assert_eq!(a.len(), input.len());
    }

    fn rough_pitch(x: &[f32], sr: u32, around_hz: f64) -> f64 {
        let start = x.len() / 4;
        let end = (start + sr as usize).min(x.len());
        let seg = &x[start..end];
        let lo = (f64::from(sr) / (around_hz * 1.4)) as usize;
        let hi = (f64::from(sr) / (around_hz / 1.4)) as usize;
        let mut best_lag = lo;
        let mut best = f64::MIN;
        for lag in lo..=hi.max(lo) {
            let mut s: f64 = 0.0;
            let mut i = 0;
            while i + lag < seg.len() {
                s += f64::from(seg[i] * seg[i + lag]);
                i += 1;
            }
            if s > best {
                best = s;
                best_lag = lag;
            }
        }
        f64::from(sr) / best_lag as f64
    }
}
