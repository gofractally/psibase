//! The key roots directory, for an app's client plugin.
//!
//! WHAT AN APP DOES WITH IT (`packages/user/Vault/README.md`, "Key roots"):
//!
//! ```text
//! let entry  = roots_of([peer]).await?[0];            // the directory: ANY signed-in account may read it
//! let keys   = entry.keys(app, chain)?;               // Err(NoKeys::NoRoots): the peer has published none
//! let sealed = keys.seal(context, &plaintext, &ephemeral)?;   // to the peer's key IN THIS APP; by anybody
//! keys.verify(context, &digest, &signature)           // the peer's signature in this app
//! // and for the signed-in account's own side, the host (the vault does it; no key is ever handed out):
//! let (eph, boxed) = keys::split_sealed(&sealed)?;    // Err: not a box (leave it out of the batch)
//! host::app_decap(expected, [DecapItem { eph, context }…]) -> [secret…]   then open_box(&secret, context, boxed)
//! host::app_sign(expected, [SignItem { digest, context }…]) -> [signature…]
//! // `expected`: the account's own key in this app from its own entry (`keys.enc` / `keys.sig`), so that a
//! // device whose passkey is not the roots' answers `other-passkey` instead of secrets that open nothing.
//! ```
//!
//! `context` is the app's label for what is sealed or signed: its message
//! type's name and its schema's version (at most 256 bytes). It is bound
//! into the secret, the box and the signature, so what was made as one
//! kind of message never opens or verifies as another.
//!
//! AN ACCOUNT WITH NO ROOTS CANNOT BE SEALED TO, AND NOTHING STANDS IN FOR
//! A ROOT. [`Entry::keys`] answers [`NoKeys::NoRoots`] (a type, not an
//! error text and not an empty key); there is no other way here to get a
//! key of an account, and none is to be made: not its signing key, not a
//! key an app keeps. The one thing an app may send such an account is a
//! CLEAR request, signed by the sender, with no content ("X wants to reach
//! you in app Y"), which prompts it to publish; that request is the app's.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub use psibase_app_keys as keys;

pub const SERVICE: &str = "key-roots";

/// The most accounts one `roots_of` asks about.
pub const MAX_ACCOUNTS: usize = 64;

/// What the directory says of an account ([`Entry::state`]).
pub mod state {
    /// The account has published roots: they are in the entry.
    pub const ROOTS: u8 = 1;
    /// The account exists and has published none. Nothing can be sealed
    /// to it.
    pub const NO_ROOTS: u8 = 2;
    /// The network has no account of that name.
    pub const NO_ACCOUNT: u8 = 3;
}

/// What the directory says of an account name.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Entry {
    pub account: String,
    /// One of [`state`].
    pub state: u8,
    /// 0 unless `state` is [`state::ROOTS`]. A peer PINS (account,
    /// version, both roots): a higher version is taken and said to the
    /// user ("safety info changed"); a lower one is refused.
    pub version: u32,
    pub suite: u8,
    /// 65 bytes (a compressed point of secp256k1, then a chain code), or
    /// empty.
    pub enc_root: Vec<u8>,
    pub sig_root: Vec<u8>,
}

/// Why there are no keys of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoKeys {
    /// The account exists and has published no roots. NOTHING CAN BE
    /// SEALED TO IT. Nothing else is used in a root's place.
    NoRoots,
    /// There is no such account.
    NoAccount,
    /// The entry's roots are of a suite this code does not know, or are
    /// not roots (the directory checks them; a reader checks again).
    BadRoots,
    /// What was asked to be made from them could not be (a context over
    /// 256 bytes, a one-time key that is not one, a name that is not an
    /// account's).
    Invalid,
}

impl core::fmt::Display for NoKeys {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            NoKeys::NoRoots => "the account has published no key roots",
            NoKeys::NoAccount => "there is no such account",
            NoKeys::BadRoots => "the account's key roots cannot be read",
            NoKeys::Invalid => "not what a key is made from",
        })
    }
}
impl std::error::Error for NoKeys {}

/// An account's two public keys in ONE app, made from its roots, with
/// what they are bound to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppKeys {
    pub scope: keys::Scope,
    /// The version of the roots these were made from.
    pub version: u32,
    /// What is sealed to: 33 bytes.
    pub enc: [u8; 33],
    /// What the account's signatures in the app verify under: 33 bytes.
    pub sig: [u8; 33],
}

/// The account number of a name (as `psibase::AccountNumber`, and as
/// the vault's `accountNumber`); `None` for what is not a name of an
/// account or an app: only `a-z`, `0-9` and `-`, and no sub-account.
pub fn number_of(name: &str) -> Option<u64> {
    if !name
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    Some(psibase_names::account_number_from_str(name)).filter(|n| *n != 0)
}

impl Entry {
    /// THE ACCOUNT'S KEYS IN `app` on the network `chain` (its id, 32
    /// bytes). `Err(NoKeys::NoRoots)` for an account that has published
    /// none: there is then NO key, and no other is offered.
    pub fn keys(&self, app: &str, chain: &[u8; 32]) -> Result<AppKeys, NoKeys> {
        match self.state {
            state::ROOTS => {}
            state::NO_ROOTS => return Err(NoKeys::NoRoots),
            state::NO_ACCOUNT => return Err(NoKeys::NoAccount),
            _ => return Err(NoKeys::BadRoots),
        }
        if self.suite != keys::SUITE {
            return Err(NoKeys::BadRoots);
        }
        let enc = keys::Xpub::decode(&self.enc_root).map_err(|_| NoKeys::BadRoots)?;
        let sig = keys::Xpub::decode(&self.sig_root).map_err(|_| NoKeys::BadRoots)?;
        let (Some(account), Some(app)) = (number_of(&self.account), number_of(app)) else {
            return Err(NoKeys::Invalid);
        };
        Ok(AppKeys {
            scope: keys::Scope {
                chain_id: *chain,
                account,
                app,
            },
            version: self.version,
            enc: keys::app_public(&enc, app).map_err(|_| NoKeys::BadRoots)?,
            sig: keys::app_public(&sig, app).map_err(|_| NoKeys::BadRoots)?,
        })
    }
}

impl AppKeys {
    /// `eph || box`: `plaintext` sealed to the account's key in the app,
    /// as a message of the kind `context` names. `ephemeral`: 32 fresh
    /// random bytes, used for this one box.
    pub fn seal(
        &self,
        context: &[u8],
        plaintext: &[u8],
        ephemeral: &[u8; 32],
    ) -> Result<Vec<u8>, NoKeys> {
        keys::seal_to(&self.enc, &self.scope, context, plaintext, ephemeral)
            .map_err(|_| NoKeys::Invalid)
    }

    /// Whether `signature` is the account's, in the app, over `digest`,
    /// as a message of the kind `context` names.
    pub fn verify(&self, context: &[u8], digest: &[u8; 32], signature: &[u8]) -> bool {
        keys::verify_for(&self.sig, &self.scope, context, digest, signature)
    }
}

/// What a box holds, opened with the secret the host's `app_decap` gave
/// for its one-time key. `None`: it is not a box for this key, app,
/// account and context (or the secret is not one).
pub fn open_box(secret: &[u8], context: &[u8], boxed: &[u8]) -> Option<Vec<u8>> {
    let secret: [u8; 32] = secret.try_into().ok()?;
    keys::box_open(&secret, context, boxed).ok()
}

/// A network's id from its hex (`host::chain()`).
pub fn chain_id(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (at, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * at..2 * at + 2], 16).ok()?;
    }
    Some(out)
}

interface! {
    pub trait Api = "key-roots" {
        fn login(user: String, service: String, chain: String);

        /// What the directory says of each of up to [`MAX_ACCOUNTS`]
        /// names, in the order asked. For ANY app's plugin, as the
        /// signed-in account; nobody signed in: an error of the kind
        /// `not-signed-in`. Asks nobody anything.
        fn roots_of(accounts: Vec<String>) -> Vec<Entry>;
    }
}
