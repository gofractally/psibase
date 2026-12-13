//! An account's keys IN CHAT: derived by anybody from the two key roots
//! the account published (the service `key-roots`; `psibase_app_keys`),
//! one that things are sealed to and one that its signatures are checked
//! under. The matching private keys are in the account's vault and nowhere
//! else: nothing here makes, holds or takes one.
//!
//! SO EVERY PRIVATE STEP IS TWO STEPS. This crate says WHAT is to be
//! signed ([`ToSign`]: a digest and its context) and WHAT is to be opened
//! (`seal::MySlot`: a box's one-time key and its context); the caller asks
//! the vault (the client plugin: `host::app_sign`, `host::app_decap`) and
//! hands the answer back (`sig`, a 32-byte secret). A signature is checked
//! here, by anybody, with [`verify`].
//!
//! THE CONTEXT of a signature or a box is the name of the message type in
//! Chat's published schema and the schema's version ([`context`]); it is
//! bound into the signature and into the box's secret by the vault, with
//! the network, the account and the app. What was signed or sealed as one
//! kind of message never verifies or opens as another.
//!
//! THE DEVICE'S STORE KEY ([`StoreKey`]) and the key the devices of one
//! account share ([`OWN_CONTEXT`]) are the account's own secrets in Chat,
//! which its vault makes for a context (`host::app_secret`): a KDF's
//! output from the account's root, never a key and never what opening a
//! box answers. KEYS-DESIGN.md, "The store key and the own-device key",
//! says exactly how and what that costs.

use crate::wire::Account;
use psibase_app_keys as app_keys;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// A compressed SEC1 point of secp256k1.
pub type Key = [u8; 33];
/// An ECDSA signature: r || s, s in the lower half.
pub type Sig = [u8; 64];

/// The app: what an account's keys here are derived for.
pub const APP: &str = "chat";
/// The version of Chat's message schema (`crate::schema`), raised when a
/// type is added or defined anew. 3: a call's signals (`call-offer`,
/// `call-answer`, `call`) are sealed and signed. 4: what every sealed type
/// opens to is FRAMED (`crate::pad`: counted, and padded or not).
pub const SCHEMA_VERSION: u32 = 4;
/// The version from which what a sealed type opens to is a frame.
pub const FRAMED: u32 = 4;

/// THE VERSION OF THE SCHEMA AT WHICH A TYPE WAS DEFINED AS AN ENVELOPE OF
/// SCHEMA VERSION `version` HAS IT: the number in its context. A type's
/// definition at one version never changes, so neither does that context:
/// what was sealed or signed as `mail` by a sender at version 2 or 3
/// (context `chat/mail/2`, the packed message itself) opens and verifies
/// for ever, and what a sender at version 4 seals is `chat/mail/4` (a
/// frame). WHICH ONE AN ENVELOPE IS, is what its own header says (the
/// schema version its sender packed it by) and never a guess from its
/// bytes: the context is bound into the signature and into every slot's
/// secret, so an envelope whose header names another version than its
/// sender sealed under does not verify.
pub fn since_at(name: &str, version: u32) -> u32 {
    match name {
        "mail" | "intro" => {
            if version >= FRAMED {
                FRAMED
            } else {
                2
            }
        }
        "call-offer" | "call-answer" | "call" => {
            if version >= FRAMED {
                FRAMED
            } else {
                3
            }
        }
        _ => 2,
    }
}

/// [`since_at`] for what this code sends.
pub fn since(name: &str) -> u32 {
    since_at(name, SCHEMA_VERSION)
}

/// The number of the account `chat` (`psibase::AccountNumber`).
pub fn app() -> u64 {
    psibase_names::account_number_from_str(APP)
}

/// The context of a message type: `chat/<type>/<the schema version that defined it>`.
pub fn context(name: &str) -> Vec<u8> {
    context_at(name, since(name))
}

/// The context of a message type as it was defined at the version `since`.
pub fn context_at(name: &str, since: u32) -> Vec<u8> {
    format!("{APP}/{name}/{since}").into_bytes()
}

/// The keys of an account in Chat as a peer pinned them: made from one
/// version of the roots the account published, on one network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinnedKey {
    pub account: Account,
    /// The version of the account's roots these were made from.
    pub version: u32,
    /// What is sealed to.
    pub enc: Key,
    /// What the account's signatures in Chat verify under.
    pub sign: Key,
    /// The network's id.
    pub chain: [u8; 32],
}

impl PinnedKey {
    /// Whose key, in which app, on which network: what a box's secret and
    /// a signature are bound to.
    pub fn scope(&self) -> app_keys::Scope {
        app_keys::Scope {
            chain_id: self.chain,
            account: self.account,
            app: app(),
        }
    }
}

/// What the account's vault is asked to sign: SHA-256 of the message's
/// bytes, and the context of its type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToSign {
    pub context: Vec<u8>,
    pub digest: [u8; 32],
}

impl ToSign {
    pub fn of(name: &str, digest: [u8; 32]) -> ToSign {
        ToSign {
            context: context(name),
            digest,
        }
    }
    /// Under the context the type had at the version `since`.
    pub fn at(name: &str, since: u32, digest: [u8; 32]) -> ToSign {
        ToSign {
            context: context_at(name, since),
            digest,
        }
    }
}

/// Whether `sig` is the signature of `signer`, in Chat, over `what`. A
/// signature with s in the upper half is refused.
pub fn verify(signer: &PinnedKey, what: &ToSign, sig: &Sig) -> bool {
    app_keys::verify_for(
        &signer.sign,
        &signer.scope(),
        &what.context,
        &what.digest,
        sig,
    )
}

/// Whether the bytes are a point of the curve in compressed form.
pub fn valid_key(key: &Key) -> bool {
    let mut root = [0u8; app_keys::XPUB_LEN];
    root[..33].copy_from_slice(key);
    app_keys::Xpub::decode(&root).is_ok()
}

/// SHA-256 of a domain label followed by the bytes.
pub fn digest(domain: &[u8], bytes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(domain);
    h.update(bytes);
    h.finalize().into()
}

// ------------------------------------------- the store key, the own key

/// THE CONTEXT OF THE DEVICE'S STORE KEY: the key that seals the rows of
/// this app's store on a device is the account's own secret in Chat for
/// this context, `host::app_secret(b"chat/store/1")`, as the vault gives
/// it and nothing else. The `1` is the version of THE STORE's sealing (not
/// of the message schema, which the store outlives).
pub const STORE_CONTEXT: &[u8] = b"chat/store/1";
/// THE CONTEXT OF THE OWN-DEVICE KEY: a key only the devices of one
/// account have, `host::app_secret(b"chat/own/1")`. NOTHING ASKS FOR IT
/// YET: the channel between two devices of one account is verified by the
/// account's signatures (`crate::hello`), so no device holds this key
/// today. Its context is fixed here so that it is one, stated.
pub const OWN_CONTEXT: &[u8] = b"chat/own/1";

/// The key that seals the rows of the store on a device: the vault's
/// secret for [`STORE_CONTEXT`]. Every device of the account, with the
/// same passkey, is given the same one; it changes only when the
/// account's key roots do. Wiped when dropped.
pub struct StoreKey(Zeroizing<[u8; 32]>);

impl StoreKey {
    /// The vault's answer for [`STORE_CONTEXT`], as it is.
    pub fn from_secret(secret: &[u8; 32]) -> StoreKey {
        StoreKey(Zeroizing::new(*secret))
    }
    pub fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}
