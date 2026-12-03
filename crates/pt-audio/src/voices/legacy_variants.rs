//! Number of **original** sound variants per source (state before the variant lists were extended).
//!
//! Old scenes choose the variant through bands of `c` (`floor(c · count)`). So that they sound unchanged, this
//! band count stays the same forever; new variants are **appended at the end** and chosen only through `ex.var`
//! (`util_a::variant_l` / `util_b::variant_l`). Never change these numbers.
pub const KICK: usize = 8;
pub const SNARE: usize = 8;
pub const HAT: usize = 8;
pub const PERC: usize = 9;
pub const NOISE: usize = 9;
pub const BASS: usize = 8;
pub const ARP: usize = 8;
pub const PAD: usize = 5;
pub const FM: usize = 8;
pub const FAT: usize = 4;
pub const WAVE: usize = 5;
pub const PLUCK: usize = 6;
pub const MODAL: usize = 8;
pub const CHORD: usize = 4;

/// Original variant count of a type (0 if the type has no variants)
pub fn count(ty: &str) -> usize {
    match ty {
        "kick" => KICK, "snare" => SNARE, "hat" => HAT, "perc" => PERC, "noise" => NOISE, "bass" => BASS, "arp" => ARP, "pad" => PAD,
        "fm" => FM, "fat" => FAT, "wave" => WAVE, "pluck" => PLUCK, "modal" => MODAL, "chord" => CHORD, _ => 0,
    }
}
