//! Factory of the melodic sources (sources B): bass, arp, pad, fm, fat, wave, pluck, modal, chord.
use crate::api::Source;

pub fn create(ty: &str, sr: f32) -> Option<Box<dyn Source>> {
    Some(match ty {
        "bass" => super::bass::create(sr),
        "arp" => super::arp::create(sr),
        "pad" => super::pad::create(sr),
        "fm" => super::fm::create(sr),
        "fat" => super::fat::create(sr),
        "wave" => super::wave::create(sr),
        "pluck" => super::pluck::create(sr),
        "modal" => super::modal::create(sr),
        "chord" => super::chord::create(sr),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_b1;
