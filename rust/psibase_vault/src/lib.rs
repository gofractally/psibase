//! The vault: where the user's keys are, and the only thing that signs.
//!
//! It is a wasm module (`vault.wasm`) that runs in a security domain of its
//! own: in a terminal a separate process of clpsi, in a browser the origin
//! `vault.<network>`. Only the broker (`supervisor.wasm`'s policy) may have
//! something sent to it; no client plugin and no view can address it.
//!
//! The boundary is one packed message in and one out, and NO IMPORTS: the
//! module cannot read a file, open a socket or tell the time.
//!
//! ```text
//! exports:   memory
//!            alloc(len) -> ptr          where the host writes a request
//!            call(ptr, len) -> u64      a packed Request in; (ptr << 32) | len of the packed Reply
//! ```
//!
//! What it needs of the world its host hands it in the request: the bytes
//! of a key's file (the host keeps the files; the module never names a
//! path) and randomness. What it gives back is never a private key, except
//! to `export`, which is the user taking their key out with its passphrase.
//!
//! A key's file is the same as clpsi has always written, so a key stays
//! exportable and files made before this module open with it: JSON with
//! the public key, and the key's text (a PEM PKCS #8 document) under
//! AES-256-GCM with a key derived from the passphrase by
//! PBKDF2-HMAC-SHA256; the key's name is authenticated with it.
//!
//! Keys are P-256 (what `psibase` makes for an account, and what the
//! browser's key store holds). A secp256k1 key in WIF is not taken yet.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use p256::ecdsa::signature::hazmat::PrehashSigner;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey, LineEnding};
use p256::SecretKey;
use psio::{PsszPack, PsszUnpack};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How many times the passphrase is stretched for a new file.
pub const ITERATIONS: u32 = 200_000;

pub mod method {
    /// `name`, `passphrase`, `entropy` (60 bytes), and `text`: a key to
    /// take in (PEM), or empty to make one. Gives the key's `file` to
    /// store and its public key (`text`, PEM). The key is unlocked.
    pub const SEAL: &str = "seal";
    /// `name`, `passphrase`, `file`: unlocks the key until `lock`, or
    /// until the module's instance ends. Gives the public key (`text`).
    pub const OPEN: &str = "open";
    /// `name`, `passphrase`, `file`: the key's text, as it was taken in.
    pub const EXPORT: &str = "export";
    /// `file`: the public key (`text`, PEM). Needs no passphrase.
    pub const PUBLIC: &str = "public";
    /// `name`: whether it is unlocked (`flag`).
    pub const UNLOCKED: &str = "unlocked";
    /// `name`: the unlocked key's public key as DER (`bytes`): what a
    /// transaction's claim holds.
    pub const SPKI: &str = "spki";
    /// `name`, `bytes` (a SHA-256 digest, 32 bytes): the signature
    /// (`bytes`: r and s, 64 bytes, s in the lower half of the order).
    pub const SIGN: &str = "sign";
    /// Forgets every unlocked key.
    pub const LOCK: &str = "lock";
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Request {
    pub method: String,
    pub name: String,
    pub passphrase: String,
    pub text: String,
    pub bytes: Vec<u8>,
    /// A key's file, as the host keeps it.
    pub file: Vec<u8>,
    /// Randomness from the host, where the method needs some.
    pub entropy: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Reply {
    /// Why not, if it was not done.
    pub error: Option<String>,
    pub text: String,
    pub bytes: Vec<u8>,
    /// A key's file for the host to store.
    pub file: Vec<u8>,
    pub flag: bool,
}

#[derive(Serialize, Deserialize)]
struct KeyFile {
    public_key: String,
    kdf: String,
    iterations: u32,
    salt: String,
    nonce: String,
    /// The key's text, AES-256-GCM under the passphrase's key.
    ciphertext: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if text.len() % 2 != 0 {
        return Err("the key's file is damaged".to_string());
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).map_err(|_| "the key's file is damaged".to_string()))
        .collect()
}

fn cipher(passphrase: &str, salt: &[u8], iterations: u32) -> Result<Aes256Gcm, String> {
    if iterations == 0 || iterations > 10_000_000 {
        return Err("the key's file is damaged".to_string());
    }
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2::<hmac::Hmac<sha2::Sha256>>(passphrase.as_bytes(), salt, iterations, &mut key)
        .map_err(|_| "deriving the key".to_string())?;
    Aes256Gcm::new_from_slice(&key).map_err(|_| "deriving the key".to_string())
}

/// The signing key a key's text describes: a PEM PKCS #8 or SEC1 document
/// of a P-256 key.
fn signing_key(text: &str) -> Result<SecretKey, String> {
    let text = text.trim();
    SecretKey::from_pkcs8_pem(text)
        .or_else(|_| SecretKey::from_sec1_pem(text))
        .map_err(|_| "not a private key the vault takes: a P-256 key as a PEM file (a secp256k1 WIF key is not taken yet)".to_string())
}

fn public_pem(key: &SecretKey) -> Result<String, String> {
    key.public_key().to_public_key_pem(LineEnding::LF).map_err(|_| "the public key".to_string())
}

fn decrypt(name: &str, passphrase: &str, file: &[u8]) -> Result<String, String> {
    let file: KeyFile = serde_json::from_slice(file).map_err(|_| format!("the vault has no key `{name}`"))?;
    let nonce = unhex(&file.nonce)?;
    if nonce.len() != 12 {
        return Err("the key's file is damaged".to_string());
    }
    let plain = cipher(passphrase, &unhex(&file.salt)?, file.iterations)?
        .decrypt(Nonce::from_slice(&nonce), Payload { msg: &unhex(&file.ciphertext)?, aad: name.as_bytes() })
        .map_err(|_| "wrong passphrase".to_string())?;
    String::from_utf8(plain).map_err(|_| "the key's file is damaged".to_string())
}

/// The vault's state: the keys that are unlocked. Nothing else.
#[derive(Default)]
pub struct Vault {
    unlocked: BTreeMap<String, SecretKey>,
}

impl Vault {
    pub fn new() -> Vault {
        Vault::default()
    }

    pub fn handle(&mut self, request: &Request) -> Reply {
        match self.step(request) {
            Ok(reply) => reply,
            Err(error) => Reply { error: Some(error), ..Reply::default() },
        }
    }

    fn step(&mut self, r: &Request) -> Result<Reply, String> {
        if r.method != method::LOCK
            && r.method != method::PUBLIC
            && (r.name.is_empty() || !r.name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
        {
            return Err(format!("a key's name is letters, digits, - and _: {}", r.name));
        }
        match r.method.as_str() {
            method::SEAL => {
                if r.entropy.len() < 60 {
                    return Err("the host gave too little randomness".to_string());
                }
                let (salt, rest) = r.entropy.split_at(16);
                let (nonce, seed) = rest.split_at(12);
                let (key, text) = if r.text.trim().is_empty() {
                    let key = SecretKey::from_slice(&seed[..32]).map_err(|_| "making a key: ask again".to_string())?;
                    let text = key.to_pkcs8_pem(LineEnding::LF).map_err(|_| "making a key".to_string())?.to_string();
                    (key, text)
                } else {
                    (signing_key(&r.text)?, r.text.trim().to_string())
                };
                let public_key = public_pem(&key)?;
                let sealed = cipher(&r.passphrase, salt, ITERATIONS)?
                    .encrypt(Nonce::from_slice(nonce), Payload { msg: text.as_bytes(), aad: r.name.as_bytes() })
                    .map_err(|_| "encrypting".to_string())?;
                let file = KeyFile {
                    public_key: public_key.clone(),
                    kdf: "pbkdf2-hmac-sha256/aes-256-gcm".to_string(),
                    iterations: ITERATIONS,
                    salt: hex(salt),
                    nonce: hex(nonce),
                    ciphertext: hex(&sealed),
                };
                self.unlocked.insert(r.name.clone(), key);
                Ok(Reply {
                    text: public_key,
                    file: serde_json::to_vec_pretty(&file).map_err(|_| "writing the key's file".to_string())?,
                    ..Reply::default()
                })
            }
            method::OPEN => {
                let key = signing_key(&decrypt(&r.name, &r.passphrase, &r.file)?)?;
                let text = public_pem(&key)?;
                self.unlocked.insert(r.name.clone(), key);
                Ok(Reply { text, ..Reply::default() })
            }
            method::EXPORT => Ok(Reply { text: decrypt(&r.name, &r.passphrase, &r.file)?, ..Reply::default() }),
            method::PUBLIC => {
                let file: KeyFile = serde_json::from_slice(&r.file).map_err(|_| format!("the vault has no key `{}`", r.name))?;
                Ok(Reply { text: file.public_key, ..Reply::default() })
            }
            method::UNLOCKED => Ok(Reply { flag: self.unlocked.contains_key(&r.name), ..Reply::default() }),
            method::SPKI => {
                let key = self.unlocked.get(&r.name).ok_or_else(|| format!("the key `{}` is locked", r.name))?;
                let der = key.public_key().to_public_key_der().map_err(|_| "the public key".to_string())?;
                Ok(Reply { bytes: der.as_bytes().to_vec(), ..Reply::default() })
            }
            method::SIGN => {
                let key = self.unlocked.get(&r.name).ok_or_else(|| format!("the key `{}` is locked", r.name))?;
                if r.bytes.len() != 32 {
                    return Err("what is signed is a SHA-256 digest: 32 bytes".to_string());
                }
                let signature: Signature =
                    SigningKey::from(key).sign_prehash(&r.bytes).map_err(|_| "signing".to_string())?;
                // The chain takes the s in the lower half of the order only.
                let signature = signature.normalize_s().unwrap_or(signature);
                Ok(Reply { bytes: signature.to_bytes().to_vec(), ..Reply::default() })
            }
            method::LOCK => {
                self.unlocked.clear();
                Ok(Reply::default())
            }
            other => Err(format!("the vault has no `{other}`")),
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static VAULT: RefCell<Vault> = RefCell::new(Vault::new());
        static OUT: RefCell<Vec<u8>> = RefCell::new(Vec::new());
    }

    #[no_mangle]
    pub extern "C" fn alloc(len: usize) -> *mut u8 {
        let mut buffer = Vec::<u8>::with_capacity(len.max(1));
        let ptr = buffer.as_mut_ptr();
        std::mem::forget(buffer);
        ptr
    }

    #[no_mangle]
    pub unsafe extern "C" fn call(ptr: *mut u8, len: usize) -> u64 {
        // The request is the module's from here on, and is wiped with it:
        // it may hold a passphrase.
        let mut request_bytes = Vec::from_raw_parts(ptr, len, len.max(1));
        let reply = match psio::from_pssz::<Request>(&request_bytes) {
            Ok(request) => VAULT.with(|v| v.borrow_mut().handle(&request)),
            Err(error) => Reply { error: Some(format!("not a request: {error}")), ..Reply::default() },
        };
        request_bytes.iter_mut().for_each(|b| *b = 0);
        let packed = psio::to_pssz(&reply);
        OUT.with(|out| {
            *out.borrow_mut() = packed;
            let out = out.borrow();
            ((out.as_ptr() as u64) << 32) | out.len() as u64
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::hazmat::PrehashVerifier;
    use p256::ecdsa::VerifyingKey;
    use p256::pkcs8::DecodePublicKey;

    fn request(method: &str, name: &str) -> Request {
        Request { method: method.to_string(), name: name.to_string(), ..Request::default() }
    }

    #[test]
    fn a_key_is_made_kept_encrypted_unlocked_and_signs() {
        let mut vault = Vault::new();
        let sealed = vault.handle(&Request {
            passphrase: "correct horse".into(),
            entropy: (1..=60).collect(),
            ..request(method::SEAL, "alice")
        });
        assert_eq!(sealed.error, None);
        assert!(sealed.text.contains("BEGIN PUBLIC KEY"));
        let stored = String::from_utf8(sealed.file.clone()).unwrap();
        assert!(!stored.contains("PRIVATE KEY") && stored.contains("pbkdf2-hmac-sha256/aes-256-gcm"));

        // Another start: locked until the passphrase is given.
        let mut again = Vault::new();
        assert!(!again.handle(&request(method::UNLOCKED, "alice")).flag);
        let digest = [7u8; 32];
        let locked = again.handle(&Request { bytes: digest.to_vec(), ..request(method::SIGN, "alice") });
        assert!(locked.error.unwrap().contains("locked"));
        let wrong = again.handle(&Request { passphrase: "wrong".into(), file: sealed.file.clone(), ..request(method::OPEN, "alice") });
        assert_eq!(wrong.error.as_deref(), Some("wrong passphrase"));
        // Under another name the file does not open: the name is part of it.
        let renamed = again.handle(&Request { passphrase: "correct horse".into(), file: sealed.file.clone(), ..request(method::OPEN, "bob") });
        assert!(renamed.error.is_some());
        let opened = again.handle(&Request { passphrase: "correct horse".into(), file: sealed.file.clone(), ..request(method::OPEN, "alice") });
        assert_eq!((opened.error, opened.text.as_str()), (None, sealed.text.as_str()));

        // It signs a digest; the signature verifies under the public key,
        // and its s is in the lower half.
        let signed = again.handle(&Request { bytes: digest.to_vec(), ..request(method::SIGN, "alice") });
        assert_eq!((signed.error, signed.bytes.len()), (None, 64));
        let signature = Signature::from_slice(&signed.bytes).unwrap();
        assert!(signature.normalize_s().is_none());
        VerifyingKey::from_public_key_pem(&sealed.text).unwrap().verify_prehash(&digest, &signature).unwrap();
        assert!(!again.handle(&request(method::SPKI, "alice")).bytes.is_empty());

        // Exported, it is a key file; taken in again, the same key.
        let exported = again.handle(&Request { passphrase: "correct horse".into(), file: sealed.file.clone(), ..request(method::EXPORT, "alice") });
        assert!(exported.text.contains("BEGIN PRIVATE KEY"));
        let copy = again.handle(&Request {
            passphrase: "other".into(),
            text: exported.text,
            entropy: vec![9; 60],
            ..request(method::SEAL, "copy")
        });
        assert_eq!(copy.text, sealed.text);
        again.handle(&request(method::LOCK, ""));
        assert!(!again.handle(&request(method::UNLOCKED, "alice")).flag);
    }

    #[test]
    fn what_is_not_a_request_is_refused() {
        let mut vault = Vault::new();
        assert!(vault.handle(&request("steal", "alice")).error.is_some());
        assert!(vault.handle(&request(method::SPKI, "../alice")).error.is_some());
        let short = vault.handle(&Request { passphrase: "p".into(), entropy: vec![1; 8], ..request(method::SEAL, "a") });
        assert!(short.error.unwrap().contains("randomness"));
        let not_a_digest = vault.handle(&Request { bytes: vec![1; 5], ..request(method::SIGN, "a") });
        assert!(not_a_digest.error.is_some());
    }
}
