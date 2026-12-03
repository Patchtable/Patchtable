//! Modulatoren (lfo, env, random, stepcv, follow, gate, touch).
use crate::api::Modulator;
pub mod common;
pub mod lfo;
pub mod env;
pub mod random;
pub mod stepcv;
pub mod follow;
pub mod gate;
pub mod touch;
#[cfg(test)]
mod tests;

/// Create the modulator for a puck type (`None` for unknown types)
pub fn create(ty: &str, sr: f32) -> Option<Box<dyn Modulator>> {
    Some(match ty {
        "lfo" => Box::new(lfo::Lfo::new(sr)),
        "env" => Box::new(env::Env::new(sr)),
        "random" => Box::new(random::Random::new(sr)),
        "stepcv" => Box::new(stepcv::StepCv::new(sr)),
        "follow" => Box::new(follow::Follow::new(sr)),
        "gate" => Box::new(gate::Gate::new(sr)),
        "touch" => Box::new(touch::Touch::new(sr)),
        _ => return None,
    })
}
pub const TYPES: [&str; 7] = ["lfo", "env", "random", "stepcv", "follow", "gate", "touch"];
