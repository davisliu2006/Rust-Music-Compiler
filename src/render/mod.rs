/*!
 * Sample loading and audio rendering.
 */

pub mod articulation;
pub mod decode;
pub mod dynamics;
pub mod instrument_params;
pub mod instrument_samples;
pub mod pitch;
pub mod renderer;
pub mod sample_bank;
pub mod sustain;

pub use instrument_samples::{InstrumentSamples, SampleMatch};
pub use renderer::{render_pcm, render_wav, DEFAULT_SAMPLE_RATE};
pub use sample_bank::SampleBank;
