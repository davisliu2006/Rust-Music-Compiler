/*!
 * Sustain-pedal release for the renderer.
 */

use crate::render::articulation::apply_exponential_fade;
use crate::render::instrument_params::DAMPER_FADE_SECS;

/**
 * Apply damper release fade.
 */
pub fn apply_damper_release(samples: &mut [f32], sample_rate: u32) {
    if samples.is_empty() {
        return;
    }

    let fade = ((DAMPER_FADE_SECS * f64::from(sample_rate)).round() as usize)
        .max(1)
        .min(samples.len());
    apply_exponential_fade(samples, fade);
}

#[cfg(test)]
mod tests {
    use super::apply_damper_release;
    use crate::render::instrument_params::DAMPER_FADE_SECS;
    use crate::render::DEFAULT_SAMPLE_RATE;

    #[test]
    fn damper_fades_tail() {
        let sr = DEFAULT_SAMPLE_RATE;
        let mut samples = vec![1.0f32; sr as usize / 2];
        apply_damper_release(&mut samples, sr);
        let fade = ((DAMPER_FADE_SECS * f64::from(sr)).round() as usize).max(1);
        let body_end = samples.len() - fade;
        assert!((samples[body_end.saturating_sub(1)] - 1.0).abs() < 1e-5);
        assert!(samples.last().copied().unwrap_or(1.0).abs() < 0.02);
    }
}
