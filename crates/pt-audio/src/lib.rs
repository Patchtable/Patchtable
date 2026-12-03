//! pt-audio: Patchtable's own audio engine.
//!
//! Structure (each file belongs to one area, see RUST-PLAN.md):
//! - `api`        contracts (traits, event and parameter types). Change ONLY by agreement.
//! - `dsp`        shared DSP building blocks (oscillators, filters, envelopes, delay lines, noise, helpers)
//! - `voices/*`   sound sources (trait `Source`), factory `voices::create`
//! - `fx/*`       effects (trait `Effect`), factory `fx::create`
//! - `modulators/*` modulators (trait `Modulator`), factory `modulators::create`
//! - `engine`     synth core: scene → graph, sequencer/clock, mixer, master, limiter (without a device, for real time and offline)
//! - `device`     cpal output, device list, settings, control handle for the UI
//! - `export`     offline render, WAV, stems, loudness (BS.1770)
//! - `midi`       MIDI input (midir), Standard MIDI File export
//! - `modbus`     playing-expression store (pitch bend, MPE, pressure, slide) of the sources
//! - `sampler`    sample loading/decoding (symphonia), sample puck, slicer, granular helpers
pub mod api;
pub mod dsp;
pub mod voices;
pub mod fx;
pub mod modulators;
pub mod pool;
pub mod engine;
pub mod device;
pub mod export;
pub mod midi;
#[cfg(target_os = "android")]
pub mod midi_backend; // Android: replacement for midir (no MIDI driver)
pub mod sampler;
pub mod modbus;
pub use api::*;
