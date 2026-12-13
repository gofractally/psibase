//! An account's KEY ROOTS and its key in every app (the owner's ruling of
//! 2026-12-12; `packages/user/Vault/README.md`, "Key roots").
//!
//! An account publishes two EXTENDED PUBLIC KEYS on secp256k1 (the service
//! `key-roots`): one that things are sealed to (`enc`), one that signatures
//! are checked under (`sig`). From a root and an app's account number
//! anybody derives the account's public key in that app by BIP32 public
//! derivation; the holder of the root's private key (the vault, and nobody
//! else) derives the matching private key.
//!
//! THE SAME FUNCTIONS, BYTE FOR BYTE, as the vault's
//! `packages/user/Vault/ui/src/key-roots.ts`. Both are held to BIP32's own
//! test vectors and to `vectors/cross.json`; a change here is a change
//! there. The formulas are written once, at the top of that file.
//!
//! WHAT IS PUBLIC AND WHAT IS NOT. [`Xpub`], [`app_public`],
//! [`encapsulate`], [`seal_to`], [`box_open`], [`verify_for`] and
//! [`signed_digest`] are for everybody: an app's plugin seals to a peer and
//! checks a peer's signature with them. [`root_private`], [`ckd_priv`],
//! [`app_private`], [`decapsulate`], [`sign_for`] and [`app_secret`] handle PRIVATE keys:
//! they are for a vault (the terminal's `psibase_vault`) and for tests. THE
//! PUBLISHED ROOT PLUS ANY ONE APP'S PRIVATE KEY GIVES THE ROOT'S PRIVATE
//! KEY, so no private key made here is ever handed to an app.
//!
//! No randomness is made here: a one-time key is 32 random bytes the
//! caller hands in.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use k256::ecdsa::signature::hazmat::{PrehashSigner, PrehashVerifier};
use k256::ecdsa::{Signature, SigningKey, VerifyingKey};
use k256::elliptic_curve::group::prime::PrimeCurveAffine;
use k256::elliptic_curve::ops::Reduce;
use k256::elliptic_curve::sec1::{FromEncodedPoint, ToEncodedPoint};
use k256::elliptic_curve::PrimeField;
use k256::{AffinePoint, EncodedPoint, ProjectivePoint, Scalar, U256};
use sha2::{Digest, Sha256, Sha512};

/// derive.ts's `K` suite number (the vault's).
pub const VAULT_SUITE: u32 = 1;
/// The kind of the root things are sealed to, in the vault's `K`.
pub const KIND_ENC: u8 = 8;
/// The kind of the root that signs.
pub const KIND_SIG: u8 = 9;
pub const ROOT_DOMAIN: &[u8] = b"psibase/key-root/v1";
pub const KEM_DOMAIN: &[u8] = b"psibase/vault/app-kem/v1";
pub const SEAL_DOMAIN: &[u8] = b"psibase/app-seal/v1";
pub const SIGN_DOMAIN: &[u8] = b"psibase/vault/app-sign/v1";
/// The domain of [`app_secret`]: no other derivation here starts with it.
pub const SECRET_DOMAIN: &[u8] = b"psibase/vault/app-secret/v1";
/// The suite a row of the chain names: everything in this crate.
pub const SUITE: u8 = 1;
/// An extended public key as the chain holds it: the compressed point, then the chain code.
pub const XPUB_LEN: usize = 65;
/// The most bytes of an app's own context (its message type and schema version).
pub const MAX_CONTEXT: usize = 256;
/// The first hardened child index.
pub const HARDENED: u32 = 0x8000_0000;
/// What a box adds to its plaintext: the one-time key and the tag.
pub const SEAL_OVERHEAD: usize = 33 + 16;

/// Why a key could not be made or used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// BIP32's "this child has no key": I_L is not below the order, or the
    /// child is the point at infinity. An app's path is fixed, so the
    /// derivation fails; it is not passed over to the next index.
    InvalidChild,
    /// Not a point of the curve, or not a scalar from 1 to n-1.
    InvalidKey,
    /// Bytes of the wrong length, a context over [`MAX_CONTEXT`], an app
    /// number of zero, a hardened index for a public derivation.
    InvalidInput,
    /// A box that was not sealed to this key, app and context, or was changed.
    NotOpened,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Error::InvalidChild => "this child has no key",
            Error::InvalidKey => "not a key of the curve",
            Error::InvalidInput => "not what a key is made from",
            Error::NotOpened => "not sealed to this key, app and context, or changed",
        })
    }
}
impl std::error::Error for Error {}

pub type Result<T> = core::result::Result<T, Error>;

/// A public extended key: what anybody has. Its key is a checked point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xpub {
    pub key: [u8; 33],
    pub chain_code: [u8; 32],
}

/// A private extended key: a vault's alone. Wiped when dropped.
#[derive(Clone)]
pub struct Xprv {
    pub key: [u8; 32],
    pub chain_code: [u8; 32],
}

impl Drop for Xprv {
    fn drop(&mut self) {
        self.key.fill(0);
        self.chain_code.fill(0);
    }
}

fn point(key: &[u8; 33]) -> Result<ProjectivePoint> {
    if key[0] != 2 && key[0] != 3 {
        return Err(Error::InvalidKey);
    }
    let encoded = EncodedPoint::from_bytes(key).map_err(|_| Error::InvalidKey)?;
    let affine: Option<AffinePoint> = AffinePoint::from_encoded_point(&encoded).into();
    let affine = affine.ok_or(Error::InvalidKey)?;
    if bool::from(affine.is_identity()) {
        return Err(Error::InvalidKey);
    }
    Ok(affine.into())
}

fn compressed(point: &ProjectivePoint) -> [u8; 33] {
    let mut out = [0u8; 33];
    out.copy_from_slice(point.to_affine().to_encoded_point(true).as_bytes());
    out
}

/// A scalar from 1 to n-1, or `InvalidKey`.
fn scalar(bytes: &[u8; 32]) -> Result<Scalar> {
    let found: Option<Scalar> = Scalar::from_repr((*bytes).into()).into();
    match found {
        Some(s) if !bool::from(s.is_zero()) => Ok(s),
        _ => Err(Error::InvalidKey),
    }
}

fn hmac512(key: &[u8], parts: &[&[u8]]) -> [u8; 64] {
    let mut mac = <Hmac<Sha512> as Mac>::new_from_slice(key).expect("any length is a key");
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().into()
}

impl Xpub {
    /// A root read from the chain, CHECKED before anything is made from
    /// it: 65 bytes, its key a point of the curve.
    pub fn decode(bytes: &[u8]) -> Result<Xpub> {
        if bytes.len() != XPUB_LEN {
            return Err(Error::InvalidInput);
        }
        let mut key = [0u8; 33];
        key.copy_from_slice(&bytes[..33]);
        point(&key)?;
        let mut chain_code = [0u8; 32];
        chain_code.copy_from_slice(&bytes[33..]);
        Ok(Xpub { key, chain_code })
    }

    /// As the chain holds it.
    pub fn encode(&self) -> [u8; XPUB_LEN] {
        let mut out = [0u8; XPUB_LEN];
        out[..33].copy_from_slice(&self.key);
        out[33..].copy_from_slice(&self.chain_code);
        out
    }
}

impl Xprv {
    pub fn public(&self) -> Result<Xpub> {
        Ok(Xpub {
            key: compressed(&(ProjectivePoint::GENERATOR * scalar(&self.key)?)),
            chain_code: self.chain_code,
        })
    }
}

/// A ROOT'S PRIVATE EXTENDED KEY, from P (the vault secret from the
/// passkey): a hardened derivation on a path of its own. `kind`:
/// [`KIND_ENC`] or [`KIND_SIG`]. A VAULT'S ALONE.
pub fn root_private(p: &[u8; 32], chain_id: &[u8; 32], account: u64, kind: u8) -> Result<Xprv> {
    if (kind != KIND_ENC && kind != KIND_SIG) || account == 0 {
        return Err(Error::InvalidInput);
    }
    for counter in 0..=255u8 {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(p).expect("any length is a key");
        mac.update(&VAULT_SUITE.to_le_bytes());
        mac.update(&[kind]);
        mac.update(chain_id);
        mac.update(&account.to_le_bytes());
        mac.update(&[counter]);
        let mut seed: [u8; 32] = mac.finalize().into_bytes().into();
        let mut i = hmac512(ROOT_DOMAIN, &[&seed]);
        seed.fill(0);
        let mut key = [0u8; 32];
        key.copy_from_slice(&i[..32]);
        let mut chain_code = [0u8; 32];
        chain_code.copy_from_slice(&i[32..]);
        i.fill(0);
        if scalar(&key).is_ok() {
            return Ok(Xprv { key, chain_code });
        }
    }
    Err(Error::InvalidKey)
}

/// What one step adds, from I: BIP32's rule for I_L.
fn tweak(i: &[u8; 64]) -> Result<Scalar> {
    let mut left = [0u8; 32];
    left.copy_from_slice(&i[..32]);
    let found: Option<Scalar> = Scalar::from_repr(left.into()).into();
    found.ok_or(Error::InvalidChild)
}

/// BIP32 CKDpub: non-hardened indexes only.
pub fn ckd_pub(parent: &Xpub, index: u32) -> Result<Xpub> {
    if index >= HARDENED {
        return Err(Error::InvalidInput);
    }
    let at = point(&parent.key)?;
    let i = hmac512(&parent.chain_code, &[&parent.key, &index.to_be_bytes()]);
    ckd_pub_with(&at, &i)
}

fn ckd_pub_with(parent: &ProjectivePoint, i: &[u8; 64]) -> Result<Xpub> {
    let child = *parent + ProjectivePoint::GENERATOR * tweak(i)?;
    if child == ProjectivePoint::IDENTITY {
        return Err(Error::InvalidChild);
    }
    let mut chain_code = [0u8; 32];
    chain_code.copy_from_slice(&i[32..]);
    Ok(Xpub {
        key: compressed(&child),
        chain_code,
    })
}

/// BIP32 CKDpriv. A VAULT'S ALONE.
pub fn ckd_priv(parent: &Xprv, index: u32) -> Result<Xprv> {
    let k = scalar(&parent.key)?;
    let mut i = if index >= HARDENED {
        hmac512(
            &parent.chain_code,
            &[&[0u8], &parent.key, &index.to_be_bytes()],
        )
    } else {
        hmac512(
            &parent.chain_code,
            &[
                &compressed(&(ProjectivePoint::GENERATOR * k)),
                &index.to_be_bytes(),
            ],
        )
    };
    let out = ckd_priv_with(&k, &i);
    i.fill(0);
    out
}

fn ckd_priv_with(parent: &Scalar, i: &[u8; 64]) -> Result<Xprv> {
    let child = *parent + tweak(i)?;
    if bool::from(child.is_zero()) {
        return Err(Error::InvalidChild);
    }
    let mut chain_code = [0u8; 32];
    chain_code.copy_from_slice(&i[32..]);
    Ok(Xprv {
        key: child.to_bytes().into(),
        chain_code,
    })
}

/// The three child indexes that are an app: its account number's bits
/// from the top, 22, 21 and 21 of them. Every one is non-hardened.
pub fn app_path(app: u64) -> Result<[u32; 3]> {
    if app == 0 {
        return Err(Error::InvalidInput);
    }
    Ok([
        (app >> 42) as u32,
        ((app >> 21) & 0x1f_ffff) as u32,
        (app & 0x1f_ffff) as u32,
    ])
}

/// THE ACCOUNT'S PUBLIC KEY IN AN APP, from a root the chain holds for
/// the account: compressed, 33 bytes. By anybody.
pub fn app_public(root: &Xpub, app: u64) -> Result<[u8; 33]> {
    let mut node = *root;
    for index in app_path(app)? {
        node = ckd_pub(&node, index)?;
    }
    Ok(node.key)
}

/// THE ACCOUNT'S PRIVATE KEY IN AN APP. A VAULT'S ALONE, to use and wipe:
/// whoever is given it has the root, and with it every app's key.
pub fn app_private(root: &Xprv, app: u64) -> Result<[u8; 32]> {
    let mut node = root.clone();
    for index in app_path(app)? {
        node = ckd_priv(&node, index)?;
    }
    Ok(node.key)
}

/// Whose key, in which app, on which network: what a secret and a
/// signature are bound to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    pub chain_id: [u8; 32],
    pub account: u64,
    pub app: u64,
}

fn checked(scope: &Scope, context: &[u8]) -> Result<()> {
    if scope.account == 0 || scope.app == 0 || context.len() > MAX_CONTEXT {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

fn kem_secret(
    z: &[u8; 32],
    scope: &Scope,
    eph: &[u8; 33],
    app_key: &[u8; 33],
    context: &[u8],
) -> Result<[u8; 32]> {
    checked(scope, context)?;
    let mut info = Vec::with_capacity(KEM_DOMAIN.len() + 16 + 66 + context.len());
    info.extend_from_slice(KEM_DOMAIN);
    info.extend_from_slice(&scope.account.to_le_bytes());
    info.extend_from_slice(&scope.app.to_le_bytes());
    info.extend_from_slice(eph);
    info.extend_from_slice(app_key);
    info.extend_from_slice(context);
    let mut out = [0u8; 32];
    Hkdf::<Sha256>::new(Some(&scope.chain_id), z)
        .expand(&info, &mut out)
        .map_err(|_| Error::InvalidInput)?;
    Ok(out)
}

/// x( secret * point ). Never given to a caller.
fn shared(secret: &Scalar, at: &ProjectivePoint) -> [u8; 32] {
    let mut out = [0u8; 32];
    out.copy_from_slice(&compressed(&(*at * *secret))[1..]);
    out
}

/// THE SENDER'S HALF: the one-time public key and a secret for ONE box to
/// `app_key` (the account's public key in the app). `ephemeral`: 32 fresh
/// random bytes, used once. `context`: the app's label for what is sealed
/// (its message type and schema version).
pub fn encapsulate(
    app_key: &[u8; 33],
    scope: &Scope,
    context: &[u8],
    ephemeral: &[u8; 32],
) -> Result<([u8; 33], [u8; 32])> {
    let to = point(app_key)?;
    let e = scalar(ephemeral)?;
    let eph = compressed(&(ProjectivePoint::GENERATOR * e));
    let mut z = shared(&e, &to);
    let secret = kem_secret(&z, scope, &eph, app_key, context);
    z.fill(0);
    Ok((eph, secret?))
}

/// THE RECEIVER'S HALF, in a vault: the same secret from the app's
/// PRIVATE key. `eph` is checked to be a point of the curve.
pub fn decapsulate(
    app_secret: &[u8; 32],
    scope: &Scope,
    context: &[u8],
    eph: &[u8; 33],
) -> Result<[u8; 32]> {
    let d = scalar(app_secret)?;
    let from = point(eph)?;
    let mut z = shared(&d, &from);
    let secret = kem_secret(
        &z,
        scope,
        eph,
        &compressed(&(ProjectivePoint::GENERATOR * d)),
        context,
    );
    z.fill(0);
    secret
}

/// A SECRET OF THE ACCOUNT'S OWN IN AN APP, for `context` (1 to
/// [`MAX_CONTEXT`] bytes: what the app keeps under it, and that thing's
/// version): 32 bytes that every vault opened with the account's passkey
/// makes the same, and nobody else can make. IN A VAULT, from the ROOT's
/// private extended key of the root things are sealed to:
///
/// ```text
/// HKDF-SHA-256( salt = chain id,
///               ikm  = d_root[32] || c_root[32],
///               info = "psibase/vault/app-secret/v1" || account u64le || app u64le
///                      || u16le(len(context)) || context )
/// ```
///
/// It is a KDF's output and no key of the curve: neither the root's
/// scalar nor an app's child scalar can be had from it, and it is of no
/// use for opening a box ([`decapsulate`]) or signing ([`sign_for`]),
/// whose derivations start with other domains and take other key
/// material (a 32-byte shared point; this takes the 64 bytes of the
/// root). It changes only when the root does: with the passkey.
pub fn app_secret(root: &Xprv, scope: &Scope, context: &[u8]) -> Result<[u8; 32]> {
    checked(scope, context)?;
    if context.is_empty() {
        return Err(Error::InvalidInput);
    }
    scalar(&root.key)?;
    let mut ikm = [0u8; 64];
    ikm[..32].copy_from_slice(&root.key);
    ikm[32..].copy_from_slice(&root.chain_code);
    let mut info = Vec::with_capacity(SECRET_DOMAIN.len() + 18 + context.len());
    info.extend_from_slice(SECRET_DOMAIN);
    info.extend_from_slice(&scope.account.to_le_bytes());
    info.extend_from_slice(&scope.app.to_le_bytes());
    info.extend_from_slice(&(context.len() as u16).to_le_bytes());
    info.extend_from_slice(context);
    let mut out = [0u8; 32];
    let made = Hkdf::<Sha256>::new(Some(&scope.chain_id), &ikm).expand(&info, &mut out);
    ikm.fill(0);
    made.map_err(|_| Error::InvalidInput)?;
    Ok(out)
}

fn box_key(secret: &[u8; 32]) -> ([u8; 32], [u8; 12]) {
    let mut okm = [0u8; 44];
    Hkdf::<Sha256>::new(None, secret)
        .expand(SEAL_DOMAIN, &mut okm)
        .expect("44 bytes are within HKDF's bound");
    let mut key = [0u8; 32];
    key.copy_from_slice(&okm[..32]);
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&okm[32..]);
    okm.fill(0);
    (key, nonce)
}

/// The box of `plaintext` under a KEM secret: AES-256-GCM, `context`
/// authenticated. ONE box a secret.
pub fn box_seal(secret: &[u8; 32], context: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
    if context.len() > MAX_CONTEXT {
        return Err(Error::InvalidInput);
    }
    let (mut key, nonce) = box_key(secret);
    let sealed = Aes256Gcm::new_from_slice(&key).expect("32 bytes").encrypt(
        Nonce::from_slice(&nonce),
        Payload {
            msg: plaintext,
            aad: context,
        },
    );
    key.fill(0);
    sealed.map_err(|_| Error::InvalidInput)
}

/// What a box held; `NotOpened` if it was changed, or the secret or the
/// context is another. A plugin opens a box with the secret the host's
/// `host::app_decap` gave it for the box's one-time key.
pub fn box_open(secret: &[u8; 32], context: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
    if context.len() > MAX_CONTEXT {
        return Err(Error::InvalidInput);
    }
    let (mut key, nonce) = box_key(secret);
    let opened = Aes256Gcm::new_from_slice(&key).expect("32 bytes").decrypt(
        Nonce::from_slice(&nonce),
        Payload {
            msg: sealed,
            aad: context,
        },
    );
    key.fill(0);
    opened.map_err(|_| Error::NotOpened)
}

/// `eph || box`: a note sealed to the account's key in an app.
pub fn seal_to(
    app_key: &[u8; 33],
    scope: &Scope,
    context: &[u8],
    plaintext: &[u8],
    ephemeral: &[u8; 32],
) -> Result<Vec<u8>> {
    let (eph, mut secret) = encapsulate(app_key, scope, context, ephemeral)?;
    let sealed = box_seal(&secret, context, plaintext);
    secret.fill(0);
    let mut out = eph.to_vec();
    out.extend_from_slice(&sealed?);
    Ok(out)
}

/// The two parts of what [`seal_to`] made: the one-time key (what a vault
/// is asked to decapsulate) and the box. `Err(InvalidKey)` where the
/// one-time key is not a point of the curve: a vault refuses a whole call
/// for one such item, so whoever gathers items for it (boxes strangers
/// sent) leaves that one out here.
pub fn split_sealed(sealed: &[u8]) -> Result<([u8; 33], &[u8])> {
    if sealed.len() < SEAL_OVERHEAD {
        return Err(Error::InvalidInput);
    }
    let mut eph = [0u8; 33];
    eph.copy_from_slice(&sealed[..33]);
    point(&eph)?;
    Ok((eph, &sealed[33..]))
}

/// SHA-256, for the digest [`sign_for`] and [`verify_for`] take.
pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    Sha256::digest(bytes).into()
}

/// What is signed for `digest` under an app's key: bound to the network,
/// the account, the app and the caller's `context` (whose length is
/// written before it).
pub fn signed_digest(scope: &Scope, context: &[u8], digest: &[u8; 32]) -> Result<[u8; 32]> {
    checked(scope, context)?;
    let mut hash = Sha256::new();
    hash.update(SIGN_DOMAIN);
    hash.update(scope.chain_id);
    hash.update(scope.account.to_le_bytes());
    hash.update(scope.app.to_le_bytes());
    hash.update((context.len() as u16).to_le_bytes());
    hash.update(context);
    hash.update(digest);
    Ok(hash.finalize().into())
}

/// In a vault: r || s, 64 bytes, low S, RFC 6979.
pub fn sign_for(
    app_secret: &[u8; 32],
    scope: &Scope,
    context: &[u8],
    digest: &[u8; 32],
) -> Result<[u8; 64]> {
    scalar(app_secret)?;
    let message = signed_digest(scope, context, digest)?;
    let key = SigningKey::from_slice(app_secret).map_err(|_| Error::InvalidKey)?;
    let signature: Signature = key.sign_prehash(&message).map_err(|_| Error::InvalidKey)?;
    let signature = signature.normalize_s().unwrap_or(signature);
    Ok(signature.to_bytes().into())
}

/// By anybody: whether `signature` is the account's, in the app, for
/// `context`, over `digest`. A high S is refused.
pub fn verify_for(
    app_key: &[u8; 33],
    scope: &Scope,
    context: &[u8],
    digest: &[u8; 32],
    signature: &[u8],
) -> bool {
    let Ok(message) = signed_digest(scope, context, digest) else {
        return false;
    };
    if point(app_key).is_err() || signature.len() != 64 {
        return false;
    }
    let (Ok(key), Ok(signature)) = (
        VerifyingKey::from_sec1_bytes(app_key),
        Signature::from_slice(signature),
    ) else {
        return false;
    };
    signature.normalize_s().is_none() && key.verify_prehash(&message, &signature).is_ok()
}

/// For tests of the two "no key" cases, which no real input reaches.
#[doc(hidden)]
pub mod hazmat {
    use super::*;

    pub fn ckd_pub_with_i(parent: &Xpub, i: &[u8; 64]) -> Result<Xpub> {
        ckd_pub_with(&point(&parent.key)?, i)
    }
    pub fn ckd_priv_with_i(parent: &Xprv, i: &[u8; 64]) -> Result<Xprv> {
        ckd_priv_with(&scalar(&parent.key)?, i)
    }
    /// n - d: the tweak that would make the child of `d` zero.
    pub fn negated(d: &[u8; 32]) -> Result<[u8; 32]> {
        Ok((-scalar(d)?).to_bytes().into())
    }
    /// Any 32 bytes, taken modulo the order: for making a key in a test.
    pub fn reduce(bytes: &[u8; 32]) -> [u8; 32] {
        <Scalar as Reduce<U256>>::reduce_bytes(&(*bytes).into())
            .to_bytes()
            .into()
    }
}
