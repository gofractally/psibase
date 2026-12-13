//! THE KEYS SEAM. ChainMail has no key of its own: an account's keys in
//! this app are derived by anybody from the account's published key roots,
//! and the private side stays in the vault. Core needs only:
//!
//! - [`PeerKeys`]: an account's two PUBLIC keys in this app. Seal a small
//!   plaintext to it (with a one-time key), verify its signature. (Real:
//!   `key_roots_client_api::AppKeys`.)
//! - [`Boxes`]: the shape of a sealed box. Split it into its one-time key
//!   and its body; open the body with the secret the vault gave for that
//!   one-time key. (Real: `psibase_app_keys::split_sealed`, `open_box`.)
//!
//! The user's own side (the secret of a box, a signature) is asked of the
//! host by the plugin and passed in here as bytes.
//!
//! `context` names what is sealed or signed: the message type and the
//! schema version. It is bound into every box and signature.
//!
//! AN ACCOUNT WITH NO ROOTS HAS NO KEYS: [`NoKeys`] is a state, and nothing
//! stands in for a key.

pub const CONTEXT_MAIL: &[u8] = b"mail/1";
pub const CONTEXT_INTRO: &[u8] = b"intro/1";
pub const CONTEXT_KNOCK: &[u8] = b"knock/1";
pub const CONTEXT_WELCOME: &[u8] = b"welcome/1";
pub const CONTEXT_HELLO: &[u8] = b"hello/1";
pub const CONTEXT_PROOF: &[u8] = b"proof/1";
/// What the device store's key is asked for with.
pub const CONTEXT_STORE: &[u8] = b"store/1";

/// Why there are no keys of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoKeys {
    /// The account exists and has published no roots. NOTHING CAN BE SEALED TO IT.
    NoRoots,
    /// There is no such account.
    NoAccount,
    /// Roots that cannot be read.
    BadRoots,
}

pub trait PeerKeys {
    /// The version of the roots these were made from.
    fn version(&self) -> u32;
    /// `plain` sealed to the account's key in this app: `ephemeral` is 32
    /// fresh random bytes used for this one box.
    fn seal(&self, context: &[u8], plain: &[u8], ephemeral: &[u8; 32]) -> Option<Vec<u8>>;
    fn verify(&self, context: &[u8], digest: &[u8; 32], signature: &[u8]) -> bool;
}

pub trait Boxes {
    /// A sealed box as (its one-time key, its body). None: it is no box.
    fn split(&self, sealed: &[u8]) -> Option<(Vec<u8>, Vec<u8>)>;
    /// The body opened with the secret of its one-time key.
    fn open(&self, secret: &[u8], context: &[u8], body: &[u8]) -> Option<Vec<u8>>;
}

/// THE DOUBLE, FOR THIS CRATE'S OWN TESTS ONLY: the same shapes, made by
/// hashing the account's name. Anybody can compute every "secret" here: it
/// keeps nothing private. No plugin, service or view is built with it (the
/// plugin's keys are `key-roots`' and the vault's: `client-plugin/src/keys.rs`).
#[cfg(feature = "double")]
pub mod double {
    use super::{Boxes, PeerKeys};
    use crate::sha256;
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use aes_gcm::{Aes256Gcm, Nonce};

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct DoubleKeys {
        pub account: String,
        pub version: u32,
    }

    /// The one-time "public key" of 32 random bytes: 33 bytes, as the real one is.
    fn eph_public(ephemeral: &[u8; 32]) -> Vec<u8> {
        let mut out = vec![2u8];
        out.extend_from_slice(&sha256(&[b"mail double/eph", ephemeral]));
        out
    }

    /// What the vault would answer: the secret of a box sealed to `account` with this one-time key.
    pub fn decap(account: &str, version: u32, eph: &[u8], context: &[u8]) -> [u8; 32] {
        sha256(&[b"mail double/kem", account.as_bytes(), &version.to_le_bytes(), &[0], eph, context])
    }

    /// What the vault would answer: the account's signature in this app.
    pub fn sign(account: &str, version: u32, context: &[u8], digest: &[u8; 32]) -> Vec<u8> {
        let first = sha256(&[b"mail double/sig", account.as_bytes(), &version.to_le_bytes(), &[0], context, digest]);
        let second = sha256(&[b"mail double/sig2", &first]);
        [first, second].concat()
    }

    /// The device store's key of an account.
    pub fn store_key(account: &str) -> [u8; 32] {
        sha256(&[b"mail double/store", account.as_bytes()])
    }

    impl PeerKeys for DoubleKeys {
        fn version(&self) -> u32 {
            self.version
        }

        fn seal(&self, context: &[u8], plain: &[u8], ephemeral: &[u8; 32]) -> Option<Vec<u8>> {
            let eph = eph_public(ephemeral);
            let secret = decap(&self.account, self.version, &eph, context);
            let cipher = Aes256Gcm::new_from_slice(&secret).ok()?;
            let body = cipher.encrypt(Nonce::from_slice(&[0u8; 12]), Payload { msg: plain, aad: context }).ok()?;
            Some([eph, body].concat())
        }

        fn verify(&self, context: &[u8], digest: &[u8; 32], signature: &[u8]) -> bool {
            sign(&self.account, self.version, context, digest) == signature
        }
    }

    pub struct DoubleBoxes;

    impl Boxes for DoubleBoxes {
        fn split(&self, sealed: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
            (sealed.len() >= 33 + 16 && sealed[0] == 2).then(|| (sealed[..33].to_vec(), sealed[33..].to_vec()))
        }

        fn open(&self, secret: &[u8], context: &[u8], body: &[u8]) -> Option<Vec<u8>> {
            let cipher = Aes256Gcm::new_from_slice(secret).ok()?;
            cipher.decrypt(Nonce::from_slice(&[0u8; 12]), Payload { msg: body, aad: context }).ok()
        }
    }
}
