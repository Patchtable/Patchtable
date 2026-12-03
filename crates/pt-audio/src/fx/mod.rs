//! Effects. Factory: returns the effect for known types.
use crate::api::Effect;
pub mod util_fx;
pub mod filter;
pub mod delay;
pub mod reverb;
pub mod dist;
pub mod reso;
pub mod ring;
pub mod lpg;
pub mod fshift;
pub mod tape;
pub mod shimmer;
pub mod formant;
pub mod crush;
pub mod stutter;
pub mod sidechain;
pub mod phaser;
pub mod chorus;
pub mod tremolo;
pub mod flanger;
pub mod autofilter;
pub mod pingpong;
pub mod comp;
pub mod pitch;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod variants_tests;

/// Create the effect for a puck type (`None` for unknown types and non-effects)
pub fn create(ty: &str, sr: f32) -> Option<Box<dyn Effect>> {
    Some(match ty {
        "filter" => Box::new(filter::Filter::new(sr)),
        "delay" => Box::new(delay::DelayFx::new(sr)),
        "reverb" => Box::new(reverb::Reverb::new(sr)),
        "dist" => Box::new(dist::Dist::new(sr)),
        "reso" => Box::new(reso::Reso::new(sr)),
        "ring" => Box::new(ring::Ring::new(sr)),
        "lpg" => Box::new(lpg::Lpg::new(sr)),
        "fshift" => Box::new(fshift::FShift::new(sr)),
        "tape" => Box::new(tape::Tape::new(sr)),
        "shimmer" => Box::new(shimmer::Shimmer::new(sr)),
        "formant" => Box::new(formant::Formant::new(sr)),
        "crush" => Box::new(crush::Crush::new(sr)),
        "stutter" => Box::new(stutter::Stutter::new(sr)),
        "sidechain" => Box::new(sidechain::Sidechain::new(sr)),
        "phaser" => Box::new(phaser::Phaser::new(sr)),
        "chorus" => Box::new(chorus::Chorus::new(sr)),
        "tremolo" => Box::new(tremolo::Tremolo::new(sr)),
        "flanger" => Box::new(flanger::Flanger::new(sr)),
        "autofilter" => Box::new(autofilter::AutoFilter::new(sr)),
        "pingpong" => Box::new(pingpong::PingPong::new(sr)),
        "comp" => Box::new(comp::Comp::new(sr)),
        "pitch" => Box::new(pitch::Pitch::new(sr)),
        _ => return None,
    })
}

/// All effect types of this factory (for tests and catalog comparison)
pub const TYPES: [&str; 22] = ["filter", "delay", "reverb", "dist", "reso", "ring", "lpg", "fshift", "tape", "shimmer", "formant", "crush", "stutter", "sidechain",
    "phaser", "chorus", "tremolo", "flanger", "autofilter", "pingpong", "comp", "pitch"];
