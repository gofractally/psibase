//! The vault: where the user's keys are, and the only thing that signs.
//!
//! It is a wasm module (`vault.wasm`) that runs in a security domain of its
//! own: in a terminal a separate process of psicl, in a browser the origin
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
//!            form() -> u32              which vault this is: FORM
//! ```
//!
//! What it needs of the world its host hands it in the request: the bytes
//! of a key's file (the host keeps the files; the module never names a
//! path) and randomness. What it gives back is never a private key, except
//! to `export`, which is the user taking their key out with its passphrase.
//!
//! A key's file is the same as psicl has always written, so a key stays
//! exportable and files made before this module open with it: JSON with
//! the public key, and the key's text (a PEM PKCS #8 document) under
//! AES-256-GCM with a key derived from the passphrase by
//! PBKDF2-HMAC-SHA256; the key's name is authenticated with it.
//!
//! Keys are of the two curves the chain's signature service accepts:
//! P-256 (what `psibase` makes for an account, and what the browser's key
//! store holds), as a PEM file (PKCS #8 or SEC1); and secp256k1, as a PEM
//! file or as WIF (the form `psibase` reads and writes for it). A key is
//! kept as the text it was taken in as. A secp256k1 key's public key has
//! its point in the form the key says (WIF's compression flag; the form
//! of the point in a PEM file, uncompressed if it holds none): a claim
//! must name the key byte for byte as the account stores it.
//!
//! THE ACCOUNT'S KEY ROOTS ([`roots`]) are the one other thing it keeps:
//! the two root private keys an account's key in every app is derived
//! from (`psibase_app_keys`), handed to a terminal when the user signs it
//! in through the browser. They are held IN MEMORY ONLY: the module has
//! no method that makes a file of them or reads one, so its host has
//! nothing of them to store, and they are gone when its process ends.
//! They NEVER GO OUT: there is no export of them, and what the module
//! answers with them is a box's secret or a signature under ONE app's
//! key, never a root and never an app's private key.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use p256::ecdsa::signature::hazmat::PrehashSigner;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey, LineEnding};
use p256::SecretKey;

/// WIF, as the `psibase` tool reads and writes it: its one module, by path.
#[allow(dead_code)]
#[path = "../../psibase/src/wif.rs"]
mod wif;
use psio::{PsszPack, PsszUnpack};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How many times the passphrase is stretched for a new file.
pub const ITERATIONS: u32 = 200_000;

/// WHICH VAULT THIS IS, AS ONE NUMBER: raised whenever what a method is
/// handed or what it answers changes its meaning, and whenever what the
/// vault's host in a terminal, psicl's vault process, says with it does
/// (rust/psicl/src/vaultd.rs `VERSION` names each step). 4: what
/// `app-seal` answers and `app-open` is handed is one packed record
/// ([`sealing::VaultEnvelope`]).
///
/// IT IS WRITTEN HERE AND NOWHERE ELSE. The built module answers it (its
/// export `form`). A host that runs the module is linked with this crate
/// and so holds the same constant: it runs a module only if the module
/// answers this number, and this is the number the host gives for itself.
pub const FORM: u32 = 4;

pub mod method {
    /// `name`, `passphrase`, `entropy` (60 bytes), and `text`: a key to
    /// take in (PEM), or empty to make one. Gives the key's `file` to
    /// store and its public key (`text`, PEM). The key is unlocked.
    pub const SEAL: &str = "seal";
    /// `name`, `passphrase`, `file`: unlocks the key until `lock`, or
    /// until the module's instance ends. Gives the public key (`text`).
    pub const OPEN: &str = "open";
    /// `name`, `passphrase`, `file`: the key's text, as it was taken in;
    /// or, with `text` `pem` or `wif`, in that form (a PKCS #8 PEM
    /// document; WIF, which only a secp256k1 key has).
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
    /// Forgets every unlocked key, and every account's key roots.
    pub const LOCK: &str = "lock";

    // The account's key roots (`crate::roots`). `name` is the account.

    /// `text`: the roots as they were handed over
    /// ([`crate::roots::Handed`], JSON). They are held, in memory, until
    /// `lock`, `roots-forget` or the end of the process. Gives the two
    /// PUBLIC roots (`bytes`: 65 + 65) and NO file: there is nothing of
    /// them for the host to store.
    pub const ROOTS_HOLD: &str = "roots-hold";
    /// Whether the account's key roots are held (`flag`).
    pub const ROOTS_HELD: &str = "roots-held";
    /// `bytes`: a packed [`crate::roots::Use`]. Gives (`bytes`, a packed
    /// `Vec<Vec<u8>>`) the 32-byte secret of each box sealed to the
    /// account's key in that app, in the order asked.
    pub const APP_DECAP: &str = "app-decap";
    /// `bytes`: a packed [`crate::roots::Use`]. Gives the 64-byte
    /// signature of each digest under the account's key in that app.
    pub const APP_SIGN: &str = "app-sign";
    /// `bytes`: a packed [`crate::roots::Use`] with no items: a kind
    /// (plain or extended) and a label. Gives (`bytes`) that key's PUBLIC
    /// key in the app: 33 bytes, or 65.
    pub const APP_PUB: &str = "app-pub";
    /// `bytes`: a packed [`crate::sealing::Sealing`]; `entropy`: 12 bytes.
    /// Gives (`bytes`) the data sealed for the account in that app under
    /// that name. NEVER A KEY: there is no method that answers one.
    pub const APP_SEAL: &str = "app-seal";
    /// `bytes`: a packed [`crate::sealing::Sealing`] whose data is what
    /// `app-seal` (or the browser's vault) made. Gives (`bytes`) what was
    /// sealed, where it was sealed for that app, account and name.
    pub const APP_OPEN: &str = "app-open";
    /// `bytes`: a packed [`crate::sealed_run::Records`], sealed by ONE
    /// module of an app. Gives (`bytes`, a packed
    /// [`crate::sealed_run::Opened`]) each as it was before it was
    /// sealed, or which one that module did not seal for that app and
    /// account. FOR THE VAULT'S HOST TO HAND THAT MODULE, and nobody else.
    pub const SEALED_OPEN: &str = "sealed-open";
    /// `bytes`: a packed [`crate::sealed_run::Records`], as a module
    /// answered them; `entropy`: 12 bytes for each. Gives (`bytes`, a
    /// packed `Vec<Vec<u8>>`) each sealed under that module's key.
    pub const SEALED_SEAL: &str = "sealed-seal";
    /// Forgets the account's key roots (its signing key stays).
    pub const ROOTS_FORGET: &str = "roots-forget";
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

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if text.len() % 2 != 0 {
        return Err("the key's file is damaged".to_string());
    }
    (0..text.len() / 2)
        .map(|i| {
            u8::from_str_radix(&text[2 * i..2 * i + 2], 16)
                .map_err(|_| "the key's file is damaged".to_string())
        })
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

/// A key the vault signs with.
#[derive(Clone)]
enum Key {
    P256(SecretKey),
    /// secp256k1, and whether its public key is written compressed.
    K1(k256::SecretKey, bool),
}

/// The signing key a key's text describes: a PEM PKCS #8 or SEC1 document
/// of a P-256 or a secp256k1 key, or a secp256k1 key in WIF.
fn signing_key(text: &str) -> Result<Key, String> {
    let text = text.trim();
    if wif::looks_like_wif(text) {
        let key = wif::wif_decode(text).map_err(|e| format!("not a WIF key: {e}"))?;
        let secret = k256::SecretKey::from_slice(&key.secret)
            .map_err(|_| "not a WIF key: not a secp256k1 key".to_string())?;
        return Ok(Key::K1(secret, key.compressed));
    }
    if let Ok(key) = SecretKey::from_pkcs8_pem(text).or_else(|_| SecretKey::from_sec1_pem(text)) {
        return Ok(Key::P256(key));
    }
    {
        use k256::pkcs8::DecodePrivateKey;
        if let Ok(key) =
            k256::SecretKey::from_pkcs8_pem(text).or_else(|_| k256::SecretKey::from_sec1_pem(text))
        {
            // The form of the point the file holds, if it holds one.
            let compressed = match p256::pkcs8::der::Document::from_pem(text) {
                Ok((_, document)) => {
                    let der = document.as_bytes();
                    let has = |point: &[u8]| der.windows(point.len()).any(|w| w == point);
                    let public = key.public_key();
                    !has(&k1_point(&public, false)) && has(&k1_point(&public, true))
                }
                Err(_) => false,
            };
            return Ok(Key::K1(key, compressed));
        }
    }
    Err("not a private key the vault takes: a P-256 or secp256k1 key as a PEM file, or a secp256k1 key in WIF".to_string())
}

fn k1_point(public: &k256::PublicKey, compressed: bool) -> Vec<u8> {
    use k256::elliptic_curve::sec1::ToEncodedPoint;
    public.to_encoded_point(compressed).as_bytes().to_vec()
}

impl Key {
    /// The public key as a DER SubjectPublicKeyInfo: what a claim holds.
    fn spki(&self) -> Result<Vec<u8>, String> {
        match self {
            Key::P256(key) => Ok(key
                .public_key()
                .to_public_key_der()
                .map_err(|_| "the public key".to_string())?
                .as_bytes()
                .to_vec()),
            Key::K1(key, compressed) => {
                // SEQUENCE { SEQUENCE { ecPublicKey, secp256k1 }, BIT STRING point }
                let point = k1_point(&key.public_key(), *compressed);
                let mut der = vec![0x30, (18 + 3 + point.len()) as u8];
                der.extend_from_slice(&[
                    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05,
                    0x2b, 0x81, 0x04, 0x00, 0x0a,
                ]);
                der.extend_from_slice(&[0x03, (point.len() + 1) as u8, 0x00]);
                der.extend_from_slice(&point);
                Ok(der)
            }
        }
    }

    fn public_pem(&self) -> Result<String, String> {
        let document = p256::pkcs8::der::Document::try_from(self.spki()?)
            .map_err(|_| "the public key".to_string())?;
        document
            .to_pem("PUBLIC KEY", LineEnding::LF)
            .map_err(|_| "the public key".to_string())
    }

    /// r and s, 64 bytes, s in the lower half of the order (the chain
    /// takes no other).
    fn sign(&self, digest: &[u8]) -> Result<Vec<u8>, String> {
        match self {
            Key::P256(key) => {
                let signature: Signature = SigningKey::from(key)
                    .sign_prehash(digest)
                    .map_err(|_| "signing".to_string())?;
                Ok(signature
                    .normalize_s()
                    .unwrap_or(signature)
                    .to_bytes()
                    .to_vec())
            }
            Key::K1(key, _) => {
                let signature: k256::ecdsa::Signature = k256::ecdsa::SigningKey::from(key)
                    .sign_prehash(digest)
                    .map_err(|_| "signing".to_string())?;
                Ok(signature
                    .normalize_s()
                    .unwrap_or(signature)
                    .to_bytes()
                    .to_vec())
            }
        }
    }

    /// The key in another form: `pem` (PKCS #8) or `wif`.
    fn text_as(&self, form: &str) -> Result<String, String> {
        match (self, form) {
            (Key::P256(key), "pem") => Ok(key
                .to_pkcs8_pem(LineEnding::LF)
                .map_err(|_| "writing the key".to_string())?
                .to_string()),
            (Key::K1(key, compressed), "pem") => {
                // PKCS #8 around a SEC1 key that holds its public key with
                // the point in THIS key's form, so that the file read
                // again is the same key with the same public key bytes.
                let point = k1_point(&key.public_key(), *compressed);
                let mut ec = vec![0x02, 0x01, 0x01, 0x04, 0x20];
                ec.extend_from_slice(&key.to_bytes());
                ec.extend_from_slice(&[
                    0xa1,
                    (point.len() + 3) as u8,
                    0x03,
                    (point.len() + 1) as u8,
                    0x00,
                ]);
                ec.extend_from_slice(&point);
                let mut inner = vec![0x02, 0x01, 0x00];
                inner.extend_from_slice(&[
                    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05,
                    0x2b, 0x81, 0x04, 0x00, 0x0a,
                ]);
                inner.extend_from_slice(&[0x04, (ec.len() + 2) as u8, 0x30, ec.len() as u8]);
                inner.extend_from_slice(&ec);
                let mut der = vec![0x30];
                if inner.len() >= 128 {
                    der.push(0x81);
                }
                der.push(inner.len() as u8);
                der.extend_from_slice(&inner);
                let document = p256::pkcs8::der::Document::try_from(der)
                    .map_err(|_| "writing the key".to_string())?;
                Ok(document
                    .to_pem("PRIVATE KEY", LineEnding::LF)
                    .map_err(|_| "writing the key".to_string())?)
            }
            (Key::K1(key, compressed), "wif") => {
                let secret: [u8; 32] = key.to_bytes().into();
                wif::wif_encode(&secret, *compressed, wif::WifNetwork::Mainnet)
                    .map_err(|e| format!("writing the key: {e}"))
            }
            (Key::P256(_), "wif") => Err(
                "only a secp256k1 key has a WIF form; this key is P-256: export it as PEM"
                    .to_string(),
            ),
            (_, other) => Err(format!("a key is written as `pem` or `wif`, not `{other}`")),
        }
    }
}

fn decrypt(name: &str, passphrase: &str, file: &[u8]) -> Result<String, String> {
    let file: KeyFile =
        serde_json::from_slice(file).map_err(|_| format!("the vault has no key `{name}`"))?;
    let nonce = unhex(&file.nonce)?;
    if nonce.len() != 12 {
        return Err("the key's file is damaged".to_string());
    }
    let plain = cipher(passphrase, &unhex(&file.salt)?, file.iterations)?
        .decrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &unhex(&file.ciphertext)?,
                aad: name.as_bytes(),
            },
        )
        .map_err(|_| "wrong passphrase".to_string())?;
    String::from_utf8(plain).map_err(|_| "the key's file is damaged".to_string())
}

pub mod derivation;
pub mod roots;
pub mod sealed_run;
pub mod sealing;

/// The vault's state: the keys that are unlocked, and the accounts' key
/// roots it was handed since it started. Nothing else.
#[derive(Default)]
pub struct Vault {
    unlocked: BTreeMap<String, Key>,
    roots: BTreeMap<String, roots::Roots>,
}

impl Vault {
    pub fn new() -> Vault {
        Vault::default()
    }

    pub fn handle(&mut self, request: &Request) -> Reply {
        match self.step(request) {
            Ok(reply) => reply,
            Err(error) => Reply {
                error: Some(error),
                ..Reply::default()
            },
        }
    }

    fn step(&mut self, r: &Request) -> Result<Reply, String> {
        if r.method != method::LOCK
            && r.method != method::PUBLIC
            && (r.name.is_empty()
                || !r
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
        {
            return Err(format!(
                "a key's name is letters, digits, - and _: {}",
                r.name
            ));
        }
        match r.method.as_str() {
            method::SEAL => {
                if r.entropy.len() < 60 {
                    return Err("the host gave too little randomness".to_string());
                }
                let (salt, rest) = r.entropy.split_at(16);
                let (nonce, seed) = rest.split_at(12);
                let (key, text) = if r.text.trim().is_empty() {
                    let key = SecretKey::from_slice(&seed[..32])
                        .map_err(|_| "making a key: ask again".to_string())?;
                    let text = key
                        .to_pkcs8_pem(LineEnding::LF)
                        .map_err(|_| "making a key".to_string())?
                        .to_string();
                    (Key::P256(key), text)
                } else {
                    (signing_key(&r.text)?, r.text.trim().to_string())
                };
                let public_key = key.public_pem()?;
                let sealed = cipher(&r.passphrase, salt, ITERATIONS)?
                    .encrypt(
                        Nonce::from_slice(nonce),
                        Payload {
                            msg: text.as_bytes(),
                            aad: r.name.as_bytes(),
                        },
                    )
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
                    file: serde_json::to_vec_pretty(&file)
                        .map_err(|_| "writing the key's file".to_string())?,
                    ..Reply::default()
                })
            }
            method::OPEN => {
                let key = signing_key(&decrypt(&r.name, &r.passphrase, &r.file)?)?;
                let text = key.public_pem()?;
                self.unlocked.insert(r.name.clone(), key);
                Ok(Reply {
                    text,
                    ..Reply::default()
                })
            }
            method::EXPORT => {
                let kept = decrypt(&r.name, &r.passphrase, &r.file)?;
                let text = match r.text.as_str() {
                    "" => kept,
                    form => signing_key(&kept)?.text_as(form)?,
                };
                Ok(Reply {
                    text,
                    ..Reply::default()
                })
            }
            method::PUBLIC => {
                let file: KeyFile = serde_json::from_slice(&r.file)
                    .map_err(|_| format!("the vault has no key `{}`", r.name))?;
                Ok(Reply {
                    text: file.public_key,
                    ..Reply::default()
                })
            }
            method::UNLOCKED => Ok(Reply {
                flag: self.unlocked.contains_key(&r.name),
                ..Reply::default()
            }),
            method::SPKI => {
                let key = self
                    .unlocked
                    .get(&r.name)
                    .ok_or_else(|| format!("the key `{}` is locked", r.name))?;
                Ok(Reply {
                    bytes: key.spki()?,
                    ..Reply::default()
                })
            }
            method::SIGN => {
                let key = self
                    .unlocked
                    .get(&r.name)
                    .ok_or_else(|| format!("the key `{}` is locked", r.name))?;
                if r.bytes.len() != 32 {
                    return Err("what is signed is a SHA-256 digest: 32 bytes".to_string());
                }
                Ok(Reply {
                    bytes: key.sign(&r.bytes)?,
                    ..Reply::default()
                })
            }
            method::LOCK => {
                self.unlocked.clear();
                self.roots.clear();
                Ok(Reply::default())
            }
            method::ROOTS_HOLD => {
                let held = roots::Roots::handed(&r.text)?;
                let bytes = held.public()?;
                self.roots.insert(r.name.clone(), held);
                Ok(Reply {
                    bytes,
                    ..Reply::default()
                })
            }
            method::ROOTS_HELD => Ok(Reply {
                flag: self.roots.contains_key(&r.name),
                ..Reply::default()
            }),
            method::ROOTS_FORGET => {
                self.roots.remove(&r.name);
                Ok(Reply::default())
            }
            method::APP_DECAP | method::APP_SIGN => {
                let held = self.roots.get(&r.name).ok_or_else(|| {
                    format!(
                        "{}: sign in to {} through the browser (`psicl login`)",
                        roots::fault::NOT_HELD,
                        r.name
                    )
                })?;
                let asked: roots::Use =
                    psio::from_pssz(&r.bytes).map_err(|e| format!("{}: {e}", roots::fault::BAD))?;
                Ok(Reply {
                    bytes: psio::to_pssz(&held.used(r.method == method::APP_SIGN, &asked)?),
                    ..Reply::default()
                })
            }
            method::APP_PUB => {
                let held = self.roots.get(&r.name).ok_or_else(|| {
                    format!(
                        "{}: sign in to {} through the browser (`psicl login`)",
                        roots::fault::NOT_HELD,
                        r.name
                    )
                })?;
                let asked: roots::Use =
                    psio::from_pssz(&r.bytes).map_err(|e| format!("{}: {e}", roots::fault::BAD))?;
                Ok(Reply {
                    bytes: held.public_key(&asked)?,
                    ..Reply::default()
                })
            }
            method::APP_SEAL | method::APP_OPEN => {
                let held = self.roots.get(&r.name).ok_or_else(|| {
                    format!(
                        "{}: sign in to {} through the browser (`psicl login`)",
                        roots::fault::NOT_HELD,
                        r.name
                    )
                })?;
                let asked: sealing::Sealing = psio::from_pssz(&r.bytes)
                    .map_err(|e| format!("{}: {e}", sealing::fault::BAD))?;
                Ok(Reply {
                    bytes: held.sealed(
                        r.method == method::APP_OPEN,
                        &r.name,
                        &asked,
                        &r.entropy,
                    )?,
                    ..Reply::default()
                })
            }
            method::SEALED_OPEN | method::SEALED_SEAL => {
                let held = self.roots.get(&r.name).ok_or_else(|| {
                    format!(
                        "{}: sign in to {} through the browser (`psicl login`)",
                        roots::fault::NOT_HELD,
                        r.name
                    )
                })?;
                let asked: sealed_run::Records = psio::from_pssz(&r.bytes)
                    .map_err(|e| format!("{}: {e}", sealed_run::fault::BAD))?;
                let open = r.method == method::SEALED_OPEN;
                let done = held.sealed_run(open, &r.name, &asked, &r.entropy)?;
                Ok(Reply {
                    bytes: match open {
                        true => psio::to_pssz(&done),
                        false => psio::to_pssz(&done.records),
                    },
                    ..Reply::default()
                })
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
            Err(error) => Reply {
                error: Some(format!("not a request: {error}")),
                ..Reply::default()
            },
        };
        request_bytes.iter_mut().for_each(|b| *b = 0);
        let packed = psio::to_pssz(&reply);
        OUT.with(|out| {
            *out.borrow_mut() = packed;
            let out = out.borrow();
            ((out.as_ptr() as u64) << 32) | out.len() as u64
        })
    }

    /// Which vault this module is ([`FORM`]): what its host reads before it
    /// asks anything of it.
    #[no_mangle]
    pub extern "C" fn form() -> u32 {
        FORM
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::hazmat::PrehashVerifier;
    use p256::ecdsa::VerifyingKey;
    use p256::pkcs8::DecodePublicKey;

    fn request(method: &str, name: &str) -> Request {
        Request {
            method: method.to_string(),
            name: name.to_string(),
            ..Request::default()
        }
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
        assert!(
            !stored.contains("PRIVATE KEY") && stored.contains("pbkdf2-hmac-sha256/aes-256-gcm")
        );

        // Another start: locked until the passphrase is given.
        let mut again = Vault::new();
        assert!(!again.handle(&request(method::UNLOCKED, "alice")).flag);
        let digest = [7u8; 32];
        let locked = again.handle(&Request {
            bytes: digest.to_vec(),
            ..request(method::SIGN, "alice")
        });
        assert!(locked.error.unwrap().contains("locked"));
        let wrong = again.handle(&Request {
            passphrase: "wrong".into(),
            file: sealed.file.clone(),
            ..request(method::OPEN, "alice")
        });
        assert_eq!(wrong.error.as_deref(), Some("wrong passphrase"));
        // Under another name the file does not open: the name is part of it.
        let renamed = again.handle(&Request {
            passphrase: "correct horse".into(),
            file: sealed.file.clone(),
            ..request(method::OPEN, "bob")
        });
        assert!(renamed.error.is_some());
        let opened = again.handle(&Request {
            passphrase: "correct horse".into(),
            file: sealed.file.clone(),
            ..request(method::OPEN, "alice")
        });
        assert_eq!(
            (opened.error, opened.text.as_str()),
            (None, sealed.text.as_str())
        );

        // It signs a digest; the signature verifies under the public key,
        // and its s is in the lower half.
        let signed = again.handle(&Request {
            bytes: digest.to_vec(),
            ..request(method::SIGN, "alice")
        });
        assert_eq!((signed.error, signed.bytes.len()), (None, 64));
        let signature = Signature::from_slice(&signed.bytes).unwrap();
        assert!(signature.normalize_s().is_none());
        VerifyingKey::from_public_key_pem(&sealed.text)
            .unwrap()
            .verify_prehash(&digest, &signature)
            .unwrap();
        assert!(!again
            .handle(&request(method::SPKI, "alice"))
            .bytes
            .is_empty());

        // Exported, it is a key file; taken in again, the same key.
        let exported = again.handle(&Request {
            passphrase: "correct horse".into(),
            file: sealed.file.clone(),
            ..request(method::EXPORT, "alice")
        });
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

    /// A secp256k1 key: secret 1 (its public key is the curve's generator).
    const WIF_COMPRESSED: &str = "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn";
    const WIF_UNCOMPRESSED: &str = "5HpHagT65TZzG1PH3CSu63k8DbpvD8s5ip4nEB3kEsreAnchuDf";

    #[test]
    fn a_secp256k1_key_is_taken_as_wif_and_as_pem_and_signs() {
        use k256::ecdsa::signature::hazmat::PrehashVerifier;
        let mut vault = Vault::new();
        let seal = |vault: &mut Vault, name: &str, text: &str| {
            vault.handle(&Request {
                passphrase: "p".into(),
                text: text.into(),
                entropy: vec![5; 60],
                ..request(method::SEAL, name)
            })
        };
        let sealed = seal(&mut vault, "k", WIF_COMPRESSED);
        assert_eq!(sealed.error, None);
        assert!(sealed.text.contains("BEGIN PUBLIC KEY"));
        // The claim's key: secp256k1, the point compressed as the WIF says.
        let spki = vault.handle(&request(method::SPKI, "k")).bytes;
        assert_eq!(spki.len(), 56);
        assert_eq!(
            &spki[23..],
            k256::PublicKey::from_sec1_bytes(&spki[23..])
                .unwrap()
                .to_sec1_bytes()
                .as_ref()
        );
        assert_eq!(spki[23], 0x02, "the generator's y is even");
        let other = seal(&mut vault, "u", WIF_UNCOMPRESSED);
        assert_eq!(
            vault.handle(&request(method::SPKI, "u")).bytes.len(),
            88,
            "uncompressed, as that WIF says"
        );
        assert_ne!(other.text, sealed.text);
        // It signs: 64 bytes, s low, verified under the key.
        let digest = [7u8; 32];
        let signed = vault.handle(&Request {
            bytes: digest.to_vec(),
            ..request(method::SIGN, "k")
        });
        assert_eq!((signed.error, signed.bytes.len()), (None, 64));
        let signature = k256::ecdsa::Signature::from_slice(&signed.bytes).unwrap();
        assert!(signature.normalize_s().is_none());
        let public = k256::PublicKey::from_sec1_bytes(&spki[23..]).unwrap();
        k256::ecdsa::VerifyingKey::from(public)
            .verify_prehash(&digest, &signature)
            .unwrap();

        // Out as it came in; as PEM; and that PEM taken in is the same key
        // (a PEM file with no point in it: uncompressed).
        let export = |vault: &mut Vault, name: &str, form: &str| {
            vault.handle(&Request {
                passphrase: "p".into(),
                text: form.into(),
                file: match name {
                    "k" => sealed.file.clone(),
                    _ => other.file.clone(),
                },
                ..request(method::EXPORT, name)
            })
        };
        assert_eq!(export(&mut vault, "k", "").text, WIF_COMPRESSED);
        assert_eq!(export(&mut vault, "k", "wif").text, WIF_COMPRESSED);
        assert_eq!(export(&mut vault, "u", "wif").text, WIF_UNCOMPRESSED);
        let pem = export(&mut vault, "k", "pem").text;
        assert!(pem.contains("BEGIN PRIVATE KEY"));
        let again = seal(&mut vault, "again", &pem);
        assert_eq!(again.error, None);
        let exported = vault.handle(&Request {
            passphrase: "p".into(),
            text: "wif".into(),
            file: again.file.clone(),
            ..request(method::EXPORT, "again")
        });
        assert_eq!(
            exported.text, WIF_COMPRESSED,
            "the same secret, and the same form of its public key"
        );
        assert_eq!(again.text, sealed.text);
        let pem = export(&mut vault, "u", "pem").text;
        assert_eq!(
            seal(&mut vault, "again2", &pem).text,
            other.text,
            "an uncompressed key stays uncompressed through PEM"
        );
        assert!(export(&mut vault, "k", "der").error.is_some());

        // A P-256 key has no WIF form, and says so; as PEM it is itself.
        let made = vault.handle(&Request {
            passphrase: "p".into(),
            entropy: (1..=60).collect(),
            ..request(method::SEAL, "r1")
        });
        let as_wif = vault.handle(&Request {
            passphrase: "p".into(),
            text: "wif".into(),
            file: made.file.clone(),
            ..request(method::EXPORT, "r1")
        });
        assert!(as_wif
            .error
            .unwrap()
            .contains("only a secp256k1 key has a WIF form"));
        let as_pem = vault.handle(&Request {
            passphrase: "p".into(),
            text: "pem".into(),
            file: made.file.clone(),
            ..request(method::EXPORT, "r1")
        });
        assert!(as_pem.text.contains("BEGIN PRIVATE KEY"));
        // What is neither is refused, saying what is taken.
        assert!(seal(
            &mut vault,
            "bad",
            "5HpHagT65TZzG1PH3CSu63k8DbpvD8s5ip4nEB3kEsreAnchuDg"
        )
        .error
        .unwrap()
        .contains("WIF"));
        assert!(seal(&mut vault, "bad", "hello")
            .error
            .unwrap()
            .contains("secp256k1"));
    }

    #[test]
    fn what_is_not_a_request_is_refused() {
        let mut vault = Vault::new();
        assert!(vault.handle(&request("steal", "alice")).error.is_some());
        assert!(vault
            .handle(&request(method::SPKI, "../alice"))
            .error
            .is_some());
        let short = vault.handle(&Request {
            passphrase: "p".into(),
            entropy: vec![1; 8],
            ..request(method::SEAL, "a")
        });
        assert!(short.error.unwrap().contains("randomness"));
        let not_a_digest = vault.handle(&Request {
            bytes: vec![1; 5],
            ..request(method::SIGN, "a")
        });
        assert!(not_a_digest.error.is_some());
    }
}
