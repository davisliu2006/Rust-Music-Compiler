/*!
 * Pitch + duration + dynamics + staccato + legato + sustain rendering.
 */

use std::path::Path;

use crate::render::articulation::{
    apply_default_fade, apply_legato_fade_in, apply_legato_fade_out, apply_staccato
};
use crate::render::decode::SampleCache;
use crate::render::dynamics::apply_dynamics;
use crate::render::instrument_params::{
    legato_params, sustain_enabled, uses_constant_velocity
};
use crate::render::pitch::{fit_duration, PitchCache};
use crate::render::sample_bank::SampleBank;
use crate::render::sustain::apply_damper_release;
use crate::types::command::Articulation;
use crate::types::error::ScoreError;
use crate::types::event::EventProject;

pub const DEFAULT_SAMPLE_RATE: u32 = 44100;

/**
 * Render an event project to mono f32 PCM (pitch, duration, dynamics).
 */
pub fn render_pcm(
    project: &EventProject,
    bank: &SampleBank,
    sample_rate: u32
) -> Result<Vec<f32>, ScoreError> {
    let mut samples = SampleCache::default();
    let mut pitch = PitchCache::new(sample_rate);
    let sr = f64::from(sample_rate);

    let mut project_end = project.duration;
    for event in &project.events {
        let sustain = if sustain_enabled(&event.instrument) {
            event.sustain_len.max(0.0)
        } else {
            0.0
        };
        project_end = project_end.max(event.start + event.duration + sustain);
    }
    let total = ((project_end * sr).ceil() as usize).max(1);
    let mut mix: Vec<f32> = vec![0.0; total];

    for event in &project.events {
        if event.duration <= 0.0 {
            continue;
        }

        let instrument = bank.instrument(&event.instrument)?;
        let sample = instrument.closest(event.midi).ok_or_else(|| {
            ScoreError::new(
                Some(&instrument.root),
                None,
                format!(
                    "instrument `{}` has no samples for midi {}",
                    event.instrument, event.midi
                )
            )
        })?;

        let decoded = samples.get_or_decode(sample.path)?;
        let mut note = pitch.get_shifted(sample.path, decoded, sample.shift_semitones);
        let sustain = if sustain_enabled(&event.instrument) {
            event.sustain_len.max(0.0)
        } else {
            0.0
        };
        let pedaled = sustain > 0.0;
        let note_len =
            ((event.duration+sustain) * sr).round().max(1.0) as usize;
        let legato = (!pedaled)
            .then(|| legato_params(&event.instrument))
            .flatten();
        let overlap = legato
            .map(|params| ((params.overlap_secs * sr).round() as usize).max(1))
            .unwrap_or(0);

        if pedaled {
            fit_duration(&mut note, note_len);
            apply_damper_release(&mut note, sample_rate);
        } else if event.legato_out && overlap > 0 {
            fit_duration(&mut note, note_len + overlap);
            if event.legato_in {
                apply_legato_fade_in(&mut note, overlap);
            }
            apply_legato_fade_out(&mut note, overlap);
        } else {
            fit_duration(&mut note, note_len);
            if event.legato_in && overlap > 0 {
                apply_legato_fade_in(&mut note, overlap);
            }
            if event.articulation == Articulation::Staccato {
                apply_staccato(&mut note, sample_rate, &event.instrument);
            } else {
                apply_default_fade(&mut note, sample_rate);
            }
        }

        let staccato = !pedaled && event.articulation == Articulation::Staccato;
        apply_dynamics(
            &mut note,
            event.velocity_start,
            event.velocity_end,
            sample_rate,
            uses_constant_velocity(&event.instrument) || staccato || pedaled
        );

        let start = (event.start * sr).round().max(0.0) as usize;
        mix_add(&mut mix, start, &note);
    }

    // Soft limit to reduce hard clips from overlaps.
    for sample in &mut mix {
        *sample = sample.clamp(-1.0, 1.0);
    }

    Ok(mix)
}

/**
 * Render `project` and write a mono WAV file.
 */
pub fn render_wav(
    project: &EventProject,
    bank_root: &Path,
    out: &Path,
    sample_rate: u32
) -> Result<(), ScoreError> {
    let bank = SampleBank::load(bank_root)?;
    let pcm = render_pcm(project, &bank, sample_rate)?;
    write_wav(out, sample_rate, &pcm)
}

fn mix_add(mix: &mut Vec<f32>, start: usize, note: &[f32]) {
    let need = start.saturating_add(note.len());
    if need > mix.len() {
        mix.resize(need, 0.0);
    }
    for (i, sample) in note.iter().enumerate() {
        mix[start + i] += sample;
    }
}

fn write_wav(path: &Path, sample_rate: u32, pcm: &[f32]) -> Result<(), ScoreError> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int
    };
    let mut writer = hound::WavWriter::create(path, spec).map_err(|err| {
        ScoreError::new(
            Some(path),
            None,
            format!("failed to create wav: {err}")
        )
    })?;

    for &sample in pcm {
        let clamped = sample.clamp(-1.0, 1.0);
        let int_sample = (clamped * f32::from(i16::MAX)).round() as i16;
        writer.write_sample(int_sample).map_err(|err| {
            ScoreError::new(
                Some(path),
                None,
                format!("failed to write wav sample: {err}")
            )
        })?;
    }

    writer.finalize().map_err(|err| {
        ScoreError::new(
            Some(path),
            None,
            format!("failed to finalize wav: {err}")
        )
    })
}
