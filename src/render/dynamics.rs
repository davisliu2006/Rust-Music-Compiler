/*!
 * Velocity transform for the renderer.
 * Impacts amplitude and brightness.
 */

use std::f64::consts::PI;

const LOW_CUTOFF_HZ: f64 = 1500.0;
const HIGH_CUTOFF_HZ: f64 = 20000.0;

/**
 * Apply dynamics in place.
 * Fades from vel_start to vel_end unless constant_velocity is set.
 */
pub fn apply_dynamics(
    samples: &mut [f32],
    vel_start: f64,
    vel_end: f64,
    sample_rate: u32,
    constant_velocity: bool
) {
    if samples.is_empty() {
        return;
    }

    let sr = f64::from(sample_rate).max(1.0);
    let n = samples.len();
    let mut prev = 0.0;

    for (i, sample) in samples.iter_mut().enumerate() {
        let t = if constant_velocity || n == 1 {
            0.0
        } else {
            i as f64 / (n-1) as f64
        };
        let velocity = if constant_velocity {
            vel_start.clamp(0.0, 1.0)
        } else {
            lerp(vel_start, vel_end, t).clamp(0.0, 1.0)
        };

        /*
        Applies brightness reduction to soft sounds.
        Uses a standard low-pass filter to reduce high-frequency components:
        alpha = 1 - e^(-2π * cutoff/sr)
        */
        let cutoff = lerp(LOW_CUTOFF_HZ, HIGH_CUTOFF_HZ, velocity);
        let alpha = (1.0 - f64::exp(-2.0*PI * cutoff/sr)) as f32;
        let filtered = prev + alpha * (*sample - prev);
        prev = filtered;
        *sample = filtered * velocity as f32;
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b-a) * t.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::apply_dynamics;
    use crate::render::DEFAULT_SAMPLE_RATE;

    #[test]
    fn soft_is_quieter_than_loud() {
        let mut soft: Vec<f32> = vec![1.0; 64];
        let mut loud: Vec<f32> = vec![1.0; 64];
        apply_dynamics(&mut soft, 0.2, 0.2, DEFAULT_SAMPLE_RATE, true);
        apply_dynamics(&mut loud, 1.0, 1.0, DEFAULT_SAMPLE_RATE, true);
        let soft_peak = soft.iter().copied().fold(0.0, f32::max);
        let loud_peak = loud.iter().copied().fold(0.0, f32::max);
        assert!(loud_peak > soft_peak);
    }

    #[test]
    fn fade_raises_amplitude_over_note() {
        let mut samples: Vec<f32> = vec![1.0; 100];
        apply_dynamics(&mut samples, 0.2, 1.0, DEFAULT_SAMPLE_RATE, false);
        assert!(samples[90].abs() > samples[10].abs());
    }
}
