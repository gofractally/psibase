//! The keys of an account's chat identity, all derived from one 32-byte
//! seed, the same on every device; signing and verification.

use crate::wire::Account;
use hkdf::Hkdf;
use p256::ecdsa::signature::hazmat::{PrehashSigner, PrehashVerifier};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// A compressed SEC1 point of P-256.
pub type Key = [u8; 33];
/// An ECDSA signature: r || s, s in the lower half.
pub type Sig = [u8; 64];

pub const INFO_ENC: &[u8] = b"psibase chat/1/enc";
pub const INFO_SIGN: &[u8] = b"psibase chat/1/sign";
pub const INFO_STORE: &[u8] = b"psibase chat/1/store";
pub const INFO_OWN: &[u8] = b"psibase chat/1/own";

/// What an account publishes in the chain's key row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicKeys {
    pub enc: Key,
    pub sign: Key,
}

/// The keys of an account as a peer pinned them: one version of its chain row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinnedKey {
    pub account: Account,
    pub version: u32,
    pub enc: Key,
    pub sign: Key,
}

/// The secret keys of one account's chat identity. The scalars and the
/// symmetric keys are wiped when it is dropped.
pub struct Identity {
    enc: SecretKey,
    sign: SigningKey,
    store: Zeroizing<[u8; 32]>,
    own: Zeroizing<[u8; 32]>,
    public: PublicKeys,
}

/// A scalar: 32 HKDF bytes with a counter byte at the end of the info,
/// the counter raised until the bytes are a valid scalar.
pub(crate) fn scalar(hk: &Hkdf<Sha256>, label: &[u8]) -> SecretKey {
    for counter in 0u8..=255 {
        let mut okm = Zeroizing::new([0u8; 32]);
        hk.expand_multi_info(&[label, &[counter]], &mut *okm)
            .expect("32 bytes is a valid HKDF length");
        if let Ok(key) = SecretKey::from_slice(&*okm) {
            return key;
        }
    }
    // 256 draws outside [1, n) in a row: probability below 2^-8000.
    unreachable!("no valid scalar")
}

pub(crate) fn compress(key: &PublicKey) -> Key {
    let point = key.to_encoded_point(true);
    let mut out = [0u8; 33];
    out.copy_from_slice(point.as_bytes());
    out
}

impl Identity {
    /// HKDF-SHA-256 with salt = the chain id and the seed as key material.
    pub fn from_seed(seed: &[u8; 32], chain_id: &[u8]) -> Identity {
        let hk = Hkdf::<Sha256>::new(Some(chain_id), seed);
        let enc = scalar(&hk, INFO_ENC);
        let sign = SigningKey::from(scalar(&hk, INFO_SIGN));
        let mut store = Zeroizing::new([0u8; 32]);
        hk.expand(INFO_STORE, &mut *store)
            .expect("32 bytes is a valid HKDF length");
        let mut own = Zeroizing::new([0u8; 32]);
        hk.expand(INFO_OWN, &mut *own)
            .expect("32 bytes is a valid HKDF length");
        let public = PublicKeys {
            enc: compress(&enc.public_key()),
            sign: compress(&PublicKey::from(sign.verifying_key())),
        };
        Identity {
            enc,
            sign,
            store,
            own,
            public,
        }
    }

    pub fn public(&self) -> PublicKeys {
        self.public
    }

    /// This identity as a pinned key: what a sender needs to add the
    /// account's own slot.
    pub fn pinned(&self, account: Account, version: u32) -> PinnedKey {
        PinnedKey {
            account,
            version,
            enc: self.public.enc,
            sign: self.public.sign,
        }
    }

    /// The key that seals the rows of the local store.
    pub fn store_key(&self) -> &[u8; 32] {
        &self.store
    }

    /// The key shared by the devices of the account only.
    pub fn own_key(&self) -> &[u8; 32] {
        &self.own
    }

    /// Signs a SHA-256 digest: deterministic (RFC 6979), s in the lower half.
    pub fn sign_digest(&self, digest: &[u8; 32]) -> Sig {
        let sig: Signature = self
            .sign
            .sign_prehash(digest)
            .expect("a 32-byte digest is signable");
        let sig = sig.normalize_s().unwrap_or(sig);
        let mut out = [0u8; 64];
        out.copy_from_slice(&sig.to_bytes());
        out
    }

    /// The x coordinate of ECDH between the `enc` secret and a point.
    pub(crate) fn ecdh(&self, point: &Key) -> Option<Zeroizing<[u8; 32]>> {
        ecdh(&self.enc, point)
    }
}

pub(crate) fn ecdh(secret: &SecretKey, point: &Key) -> Option<Zeroizing<[u8; 32]>> {
    let public = PublicKey::from_sec1_bytes(point).ok()?;
    let shared = p256::ecdh::diffie_hellman(secret.to_nonzero_scalar(), public.as_affine());
    let mut out = Zeroizing::new([0u8; 32]);
    out.copy_from_slice(shared.raw_secret_bytes());
    Some(out)
}

/// Whether `sig` is a signature of `digest` under the compressed key
/// `sign_key`. A signature with s in the upper half is refused.
pub fn verify_digest(sign_key: &Key, digest: &[u8; 32], sig: &Sig) -> bool {
    let Ok(key) = VerifyingKey::from_sec1_bytes(sign_key) else {
        return false;
    };
    let Ok(sig) = Signature::from_slice(sig) else {
        return false;
    };
    if sig.normalize_s().is_some() {
        return false;
    }
    key.verify_prehash(digest, &sig).is_ok()
}

/// Whether the bytes are a point of the curve in compressed form.
pub fn valid_key(key: &Key) -> bool {
    (key[0] == 2 || key[0] == 3) && PublicKey::from_sec1_bytes(key).is_ok()
}

/// SHA-256 of the bytes, with no label: a content's hash, or what binds a
/// header. (A labelled digest takes its label from `crate::label`.)
pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// SHA-256 of any label followed by the bytes: for the client plugin's own
/// labels. Nothing in this crate calls it: a digest of the crate takes its
/// label from the table (`crate::label::digest`).
pub fn digest(domain: &[u8], bytes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(domain);
    h.update(bytes);
    h.finalize().into()
}
