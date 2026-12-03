//! Sound sources. Factory: returns a voice for the types this module knows.
use crate::api::Source;
// Sources B (melodic/pads)
pub mod util_b;
pub mod legacy_variants;
pub mod melodic;
pub mod bass;
pub mod arp;
pub mod pad;
pub mod fm;
pub mod fat;
pub mod wave;
pub mod pluck;
pub mod modal;
pub mod chord;
// --- Sources A (drums, percussion, noise) ---
pub mod util_a;
pub mod drums;
pub mod perc;
pub mod noise;
// --- Sampler/VST (sources sample, slicer, granular, vst) ---
pub mod sample;
pub mod slicer;
pub mod granular;
pub mod vst;
/// Factory for the sources that need the `SampleBank` (sample, slicer, granular) or the VST host (vst).
/// `voices::create(ty, sr)` does not know them (no bank): the engine calls `sampler_voices::create` first.
pub mod sampler_voices {
    use crate::api::Source;
    use crate::sampler::SampleBank;
    use std::sync::Arc;
    /// Types served by this factory
    pub const TYPES: [&str; 4] = ["sample", "slicer", "granular", "vst"];
    pub fn is_sampler_type(ty: &str) -> bool { TYPES.contains(&ty) }
    pub fn create(ty: &str, sr: f32, bank: Arc<SampleBank>) -> Option<Box<dyn Source>> {
        match ty {
            "sample" => Some(Box::new(super::sample::SampleSrc::new(sr, bank))),
            "slicer" => Some(Box::new(super::slicer::SlicerSrc::new(sr, bank))),
            "granular" => Some(Box::new(super::granular::GranularSrc::new(sr, bank))),
            "vst" => Some(Box::new(super::vst::VstSource::new(sr))),
            _ => None,
        }
    }
    /// equivalent to `create` (name from the task)
    pub fn create_with_bank(ty: &str, sr: f32, bank: Arc<SampleBank>) -> Option<Box<dyn Source>> { create(ty, sr, bank) }
}
#[cfg(test)]
mod bend_tests;
pub fn create(_ty: &str, _sr: f32) -> Option<Box<dyn Source>> {
    // Sources A
    if let Some(v) = drums::create(_ty, _sr) { return Some(v); }
    // Sources B
    if let Some(v) = melodic::create(_ty, _sr) { return Some(v); }
    None
}
