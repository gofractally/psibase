//! An invite's key and its link, as the page makes them (`ui/src/link.ts`).
//!
//! The link is `<the invite service's host>/i/<id in base 36>#<secret>`.
//! The SECRET is 16 random bytes: the AES-GCM key that opens the invite's
//! own signing key, which the chain keeps sealed beside the invite
//! (`iv ‖ ciphertext`, base64url). Whoever has the link has both halves,
//! and nobody else has either. Nothing of it leaves this module but to the
//! view, which hands it to its own plugin and puts the link on the screen.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce};
use p256::pkcs8::{EncodePrivateKey, EncodePublicKey};
use p256::SecretKey;
use sha2::{Digest, Sha256};

/// What a new invite is made of: its id, what the chain is given, and the link's secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub id: u32,
    /// The SHA-256 of the key's public half (DER), 64 hex digits.
    pub fingerprint: String,
    /// The key (PKCS#8), sealed with the secret: `iv ‖ ciphertext`, base64url.
    pub sealed: String,
    /// The link's secret, base64url.
    pub secret: String,
}

pub fn b64url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (*chunk.get(1).unwrap_or(&0) as u32) << 8
            | *chunk.get(2).unwrap_or(&0) as u32;
        // (No padding: one byte gives two letters, two give three.)
        for i in 0..=chunk.len() {
            out.push(LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The id as a link has it: base 36, as JavaScript's `toString(36)`.
pub fn address(mut id: u32) -> String {
    let mut digits = Vec::new();
    loop {
        digits.push(char::from_digit(id % 36, 36).unwrap());
        id /= 36;
        if id == 0 {
            break;
        }
    }
    digits.iter().rev().collect()
}

/// The link of the invite `id`, on the invite service's own host (`origin`: `https://invite.<network>`).
pub fn link_of(origin: &str, id: u32, secret: &str) -> String {
    format!("{origin}/i/{}#{secret}", address(id))
}

/// An invite of exactly these bytes: the key's scalar, the secret, the
/// seal's nonce and the id. None where the scalar is not one of the curve
/// (zero, or not below its order) or the id is 0.
pub fn made_of(scalar: &[u8; 32], secret: &[u8; 16], iv: &[u8; 12], id: u32) -> Option<Made> {
    if id == 0 {
        return None;
    }
    let key = SecretKey::from_slice(scalar).ok()?;
    let spki = key.public_key().to_public_key_der().ok()?;
    // (The document wipes itself when it is dropped.)
    let pkcs8 = key.to_pkcs8_der().ok()?;
    let sealed = Aes128Gcm::new_from_slice(secret)
        .ok()?
        .encrypt(Nonce::from_slice(iv), pkcs8.as_bytes())
        .ok()?;
    let mut whole = iv.to_vec();
    whole.extend(sealed);
    Some(Made {
        id,
        fingerprint: hex(&Sha256::digest(spki.as_bytes())),
        sealed: b64url(&whole),
        secret: b64url(secret),
    })
}

/// The host's randomness. A view is a plain wasm module, and both of its
/// hosts give a module `random_get` (the terminal client's is the system's
/// generator, the browser terminal's `crypto.getRandomValues`): the same
/// import the client plugins that need a secret have.
#[cfg(target_arch = "wasm32")]
fn random(bytes: &mut [u8]) -> Result<(), String> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    match unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } {
        0 => Ok(()),
        _ => Err("the host gave no randomness".to_string()),
    }
}

/// (Not as a module: the native tests.)
#[cfg(not(target_arch = "wasm32"))]
fn random(bytes: &mut [u8]) -> Result<(), String> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(bytes))
        .map_err(|e| format!("no randomness: {e}"))
}

/// A new invite's key, sealed with a new secret, and an id nobody has (32 random bits, never 0).
pub fn make() -> Result<Made, String> {
    // (A scalar the curve does not take, or an id of 0, is drawn again:
    // neither happens in practice.)
    for _ in 0..16 {
        let (mut scalar, mut secret, mut iv, mut id) = ([0u8; 32], [0u8; 16], [0u8; 12], [0u8; 4]);
        random(&mut scalar)?;
        random(&mut secret)?;
        random(&mut iv)?;
        random(&mut id)?;
        // Bytes that are all zero are no randomness at all.
        if secret == [0u8; 16] && iv == [0u8; 12] {
            break;
        }
        let made = made_of(&scalar, &secret, &iv, u32::from_le_bytes(id));
        scalar.fill(0);
        secret.fill(0);
        if let Some(made) = made {
            return Ok(made);
        }
    }
    Err("the host gave no randomness".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_forms_are_the_pages() {
        assert_eq!(b64url(&[]), "");
        assert_eq!(b64url(&[0xfb]), "-w");
        assert_eq!(b64url(&[0xfb, 0xff]), "-_8");
        assert_eq!(b64url(&[0xfb, 0xff, 0xfe]), "-__-");
        assert_eq!(b64url(b"hello!"), "aGVsbG8h");
        assert_eq!(hex(&[0, 255, 16]), "00ff10");
        // `(n).toString(36)`.
        assert_eq!(address(1), "1");
        assert_eq!(address(35), "z");
        assert_eq!(address(36), "10");
        assert_eq!(address(123456789), "21i3v9");
        assert_eq!(address(u32::MAX), "1z141z3");
        assert_eq!(
            link_of("https://invite.net.example", 123456789, "abc-DEF_123"),
            "https://invite.net.example/i/21i3v9#abc-DEF_123"
        );
    }

    #[test]
    fn what_is_not_a_key_or_an_id_is_refused() {
        assert_eq!(made_of(&[0; 32], &[1; 16], &[2; 12], 7), None);
        assert_eq!(made_of(&[0xff; 32], &[1; 16], &[2; 12], 7), None);
        assert_eq!(made_of(&[3; 32], &[1; 16], &[2; 12], 0), None);
        assert!(made_of(&[3; 32], &[1; 16], &[2; 12], 7).is_some());
    }

    #[test]
    fn two_invites_share_nothing() {
        let (a, b) = (make().unwrap(), make().unwrap());
        assert!(
            a.id != 0
                && a.id != b.id
                && a.secret != b.secret
                && a.sealed != b.sealed
                && a.fingerprint != b.fingerprint
        );
        // 16 bytes are 22 letters; 12 of nonce, 138 of key and 16 of tag are 222.
        assert_eq!(
            (a.secret.len(), a.fingerprint.len(), a.sealed.len()),
            (22, 64, 222)
        );
    }
}
