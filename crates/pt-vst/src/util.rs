//! Small helpers: C strings, UTF-16 (String128) and class IDs.
use std::ffi::c_char;
use vst3::Steinberg::TUID;

/// Fixed `char8` buffer -> String (up to the first NUL)
pub fn cstr(buf: &[c_char]) -> String {
    let bytes: Vec<u8> = buf.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// UTF-16 buffer (String128) -> String
pub fn wstr(buf: &[u16]) -> String {
    let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

/// String -> fixed-length UTF-16 buffer (NUL-terminated, truncated if necessary)
pub fn copy_wstr(src: &str, dst: &mut [u16]) {
    let mut n = 0;
    let cap = dst.len().saturating_sub(1);
    for (s, d) in src.encode_utf16().zip(dst.iter_mut().take(cap)) { *d = s; n += 1; }
    if n < dst.len() { dst[n] = 0; }
}

/// String -> `char8` buffer (for tests and values we hand to plugins)
pub fn copy_cstr(src: &str, dst: &mut [c_char]) {
    let b = src.as_bytes();
    let n = b.len().min(dst.len().saturating_sub(1));
    for i in 0..n { dst[i] = b[i] as c_char; }
    if n < dst.len() { dst[n] = 0; }
}

/// Class ID as 32 hex characters (bytes in memory order)
pub fn tuid_to_hex(t: &TUID) -> String { t.iter().map(|b| format!("{:02X}", *b as u8)).collect() }

/// 32 hex characters -> class ID
pub fn hex_to_tuid(s: &str) -> Option<TUID> {
    let s = s.trim();
    if s.len() != 32 || !s.is_ascii() { return None; }
    let mut t: TUID = [0; 16];
    for i in 0..16 { t[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()? as c_char; }
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_roundtrip() {
        let t = vst3::uid(0x6E332252, 0x54224A00, 0xAA69301A, 0xF318797D);
        let h = tuid_to_hex(&t);
        assert_eq!(h.len(), 32);
        assert_eq!(hex_to_tuid(&h), Some(t));
        assert_eq!(hex_to_tuid("zz"), None);
        assert_eq!(hex_to_tuid(&"0".repeat(31)), None);
    }
    #[test]
    fn strings() {
        let mut w = [0u16; 8];
        copy_wstr("Grüße", &mut w);
        assert_eq!(wstr(&w), "Grüße");
        copy_wstr("sehr langer Name", &mut w);
        assert_eq!(wstr(&w).chars().count(), 7);
        let mut c = [0 as c_char; 6];
        copy_cstr("abcdefgh", &mut c);
        assert_eq!(cstr(&c), "abcde");
    }
}
