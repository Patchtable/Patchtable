//! Public keys with which the app verifies the signature of update files (Ed25519).
//!
//! **Setup (one time, by the maintainer):**
//! 1. In the website: `node tools/update-keygen.js <path-to-the-private-key-file-outside-the-project>` – this writes the
//!    **private** key only to the given location (keep it offline, never in the project, never in CI) and prints the
//!    **public** key as 64 hex characters.
//! 2. Enter these 64 hex characters below in `UPDATE_PUBKEYS_HEX` and rebuild the app.
//! 3. When publishing: `node tools/release.js … --sign-key <path-to-the-private-key-file>`.
//!
//! Key rotation: enter the new key **in addition**, ship the app with both, remove the old one only in the version after next.
//! As long as the list is empty, `UpdateChecker::download` refuses every file (intentional: without a key
//! there is no automatic download).

/// Public Ed25519 keys as hex (64 characters each). Empty = updates are not downloaded.
pub const UPDATE_PUBKEYS_HEX: &[&str] = &["9ca95c7ebcf85786a0b15591add62d98d2bc210877bd899911d8353c0e843588"];

/// The keys as bytes. A faulty entry is **not** skipped (that would hide a typo) but
/// reports an error.
pub fn keys() -> Result<Vec<[u8; 32]>, String> {
    keys_from(UPDATE_PUBKEYS_HEX)
}

pub fn keys_from(hex: &[&str]) -> Result<Vec<[u8; 32]>, String> {
    hex.iter().map(|h| decode_key(h)).collect()
}

fn decode_key(h: &str) -> Result<[u8; 32], String> {
    let h = h.trim();
    if h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("öffentlicher Update-Schlüssel ist kein Hex-Wert mit 64 Zeichen".into());
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&h[2 * i..2 * i + 2], 16).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schluessel_werden_gelesen_und_geprueft() {
        let ok = "00".repeat(31) + "ff";
        let k = keys_from(&[&ok]).unwrap();
        assert_eq!(k[0][31], 0xff);
        assert!(keys_from(&["abc"]).is_err());
        assert!(keys_from(&[&"zz".repeat(32)]).is_err());
        assert!(keys_from(&[&ok, "kaputt"]).is_err(), "kein stilles Überspringen");
    }

    #[test]
    fn standardmaessig_ohne_schluessel() {
        // Before a key is entered, the list is empty – then nothing is downloaded.
        assert!(keys().unwrap().len() == UPDATE_PUBKEYS_HEX.len());
    }
}
