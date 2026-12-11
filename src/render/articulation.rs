/*!
 * Articulation transforms for the renderer.
 */

use std::f32::consts::FRAC_PI_2;

use crate::render::instrument_params::{staccato_params, DEFAULT_FADE_SECS};

/**
 * Decay constant so gain at the end of the fade is ~e^-5.
 */
const FADE_K: f64 = 5.0;

/**
 * Apply an exponential fade over the last fade_len samples.
 */
pub(crate) fn apply_exponential_fade(samples: &mut [f32], fade_len: usize) {
    if samples.is_empty() || fade_len == 0 {
        return;
    }

    let fade = fade_len.min(samples.len());
    let start = samples.len() - fade;
    let denom = (fade-1).max(1) as f64;

    for (offset, sample) in samples[start..].iter_mut().enumerate() {
        let t = if fade == 1 {
            1.0
        } else {
            offset as f64 / denom
        };
        let gain = f64::exp(-FADE_K*t) as f32;
        *sample *= gain;
    }
}

/**
 * Fade at the end of a default-articulation note.
 */
pub fn apply_default_fade(samples: &mut [f32], sample_rate: u32) {
    if samples.is_empty() {
        return;
    }

    let fade = ((DEFAULT_FADE_SECS * f64::from(sample_rate)).round() as usize)
        .max(1)
        .min(samples.len());
    apply_exponential_fade(samples, fade);
}

/**
 * Shorten the note and apply staccato fade.
 */
pub fn apply_staccato(samples: &mut Vec<f32>, sample_rate: u32, instrument: &str) {
    if samples.is_empty() {
        return;
    }

    let params = staccato_params(instrument);
    let sr = f64::from(sample_rate);
    let body = ((params.body_secs * sr).round() as usize).max(1);
    let fade = ((params.fade_secs * sr).round() as usize).max(1);
    let total = body + fade;

    if samples.len() > total {
        samples.truncate(total);
    }

    let fade_len = samples.len().saturating_sub(body.min(samples.len()));
    apply_exponential_fade(samples, fade_len);
}

/**
 * Legato fade-out (equal-power) over the last fade_len samples.
 */
pub fn apply_legato_fade_out(samples: &mut [f32], fade_len: usize) {
    if samples.is_empty() || fade_len == 0 {
        return;
    }

    let fade = fade_len.min(samples.len());
    let start = samples.len() - fade;
    let denom = (fade-1).max(1) as f32;

    for (offset, sample) in samples[start..].iter_mut().enumerate() {
        let gain = if fade == 1 {
            0.0
        } else {
            let t = offset as f32 / denom;
            f32::cos(t*FRAC_PI_2)
        };
        *sample *= gain;
    }
}

/**
 * Legato fade-in (equal-power) over the first fade_len samples.
 */
pub fn apply_legato_fade_in(samples: &mut [f32], fade_len: usize) {
    if samples.is_empty() || fade_len == 0 {
        return;
    }

    let fade = fade_len.min(samples.len());
    let denom = (fade-1).max(1) as f32;

    for (offset, sample) in samples[..fade].iter_mut().enumerate() {
        let gain = if fade == 1 {
            1.0
        } else {
            let t = offset as f32 / denom;
            f32::sin(t*FRAC_PI_2)
        };
        *sample *= gain;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        apply_default_fade, apply_legato_fade_in, apply_legato_fade_out, apply_staccato
    };
    use crate::render::instrument_params::{staccato_params, DEFAULT_FADE_SECS};
    use crate::render::DEFAULT_SAMPLE_RATE;
    use crate::test_helpers::approx_eq_sample;

    #[test]
    fn default_fade_decays_tail() {
        let sr = DEFAULT_SAMPLE_RATE;
        let mut samples: Vec<f32> = vec![1.0; sr as usize / 10];
        apply_default_fade(&mut samples, sr);
        let fade = ((DEFAULT_FADE_SECS * f64::from(sr)).round() as usize).max(1);
        let body_end = samples.len() - fade;
        assert!(approx_eq_sample(
            f64::from(samples[body_end.saturating_sub(1)]),
            1.0
        ));
        assert!(samples.last().copied().unwrap_or(1.0).abs() < 0.02);
    }

    #[test]
    fn staccato_is_body_plus_fade() {
        let sr = DEFAULT_SAMPLE_RATE;
        let instrument = "piano";
        let params = staccato_params(instrument);
        let mut samples: Vec<f32> = vec![1.0; sr as usize];
        apply_staccato(&mut samples, sr, instrument);
        let body = ((params.body_secs * f64::from(sr)).round() as usize).max(1);
        let fade = ((params.fade_secs * f64::from(sr)).round() as usize).max(1);
        assert_eq!(samples.len(), body + fade);
        assert!(approx_eq_sample(f64::from(samples[body / 2]), 1.0));
        assert!(samples.last().copied().unwrap_or(1.0).abs() < 0.02);
    }

    #[test]
    fn staccato_fade_decays() {
        let sr = DEFAULT_SAMPLE_RATE;
        let instrument = "violin";
        let params = staccato_params(instrument);
        let mut samples: Vec<f32> = vec![1.0; sr as usize];
        apply_staccato(&mut samples, sr, instrument);
        let body = ((params.body_secs * f64::from(sr)).round() as usize).max(1);
        let mid_fade = body + (samples.len() - body) / 2;
        assert!(samples[samples.len() - 1].abs() < samples[mid_fade].abs());
        assert!(samples[mid_fade].abs() < samples[body].abs());
    }

    #[test]
    fn legato_fade_out_reaches_zero() {
        let mut samples: Vec<f32> = vec![1.0; 11];
        apply_legato_fade_out(&mut samples, 11);
        assert!(approx_eq_sample(f64::from(samples[0]), 1.0));
        assert!(approx_eq_sample(f64::from(samples[10]), 0.0));
        // equal-power midpoint is cos(π/4) ≈ 0.707
        assert!(approx_eq_sample(f64::from(samples[5]), f64::sqrt(0.5)));
    }

    #[test]
    fn legato_fade_in_starts_at_zero() {
        let mut samples: Vec<f32> = vec![1.0; 11];
        apply_legato_fade_in(&mut samples, 11);
        assert!(approx_eq_sample(f64::from(samples[0]), 0.0));
        assert!(approx_eq_sample(f64::from(samples[10]), 1.0));
        // equal-power midpoint is sin(π/4) ≈ 0.707
        assert!(approx_eq_sample(f64::from(samples[5]), f64::sqrt(0.5)));
    }
}
