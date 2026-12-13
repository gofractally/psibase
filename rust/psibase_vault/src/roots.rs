//! The account's key roots in a terminal's vault.
//!
//! An account has two root key pairs, made from its passkey's vault
//! secret (`psibase_app_keys::root_private`): one that things are sealed
//! to, one that signs. The account's key in an app is a child of a root
//! by the app's account number. The browser's vault makes the roots from
//! the passkey each time; a terminal has no passkey, so when the user
//! signs a terminal in through the browser (cli-login) the page hands
//! the two ROOT PRIVATE KEYS over with the account's signing key, sealed
//! to the terminal's one-time key.
//!
//! Here they are taken in ([`Roots::handed`]) and used ([`Roots::used`]),
//! and that is all: they are held IN MEMORY ONLY. There is no file of
//! them and no form of them to store: nothing in this module seals,
//! writes or reads key roots, under a passphrase or otherwise. When the
//! vault process ends they are gone, and the terminal is given them
//! again by the next sign-in through the browser. What is also NOT
//! here: any way to give a root, or an app's private key, out.

use crate::unhex;
use psibase_app_keys as keys;
use psio::{PsszPack, PsszUnpack};
use serde::Deserialize;

/// The most boxes opened, or digests signed, in one request.
pub const MAX_ITEMS: usize = 256;

/// How a refusal starts, for the host to tell the user the right thing.
pub mod fault {
    /// This vault process does not hold the roots: it was not given them
    /// since it started (they are in memory only).
    pub const NOT_HELD: &str = "the account's key roots are not held here";
    /// The roots here do not make the key the asker read from the chain:
    /// the account's roots there were made with another passkey.
    pub const OTHER: &str = "the key roots here are not the account's on the network";
    /// Not a request the contract allows. Nothing was opened or signed.
    pub const BAD: &str = "not a use of a key";
}

/// The roots as the sign-in page hands them over: JSON. Read once, and
/// wiped.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Handed {
    /// The network's chain id: 64 hex digits.
    pub chain: String,
    /// The account's number (`psibase::AccountNumber`), in decimal.
    pub account: String,
    /// The root things are sealed to: its private key and its chain
    /// code, 64 bytes, hex.
    pub enc: String,
    /// The root that signs, the same way.
    pub sig: String,
}

impl Drop for Handed {
    fn drop(&mut self) {
        // (What a String held is overwritten in place: same length.)
        for text in [&mut self.enc, &mut self.sig] {
            unsafe { text.as_bytes_mut() }.fill(b'0');
        }
    }
}

/// One use of the account's key in ONE app, packed in a request's
/// `bytes`. The host says the app (its broker's stamp of whose plugin
/// asked: `psibase_broker::Broker::app_keys`), never a plugin.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Use {
    /// The app's account number.
    pub app: u64,
    /// The account's public key in the app as the asker derived it from
    /// the chain (33 bytes), or empty: checked before anything is done.
    pub expected: Vec<u8>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Item {
    /// A box's one-time key (33 bytes), or a digest to sign (32).
    pub value: Vec<u8>,
    /// The message's type and its schema's version: 1 to 256 bytes.
    pub context: Vec<u8>,
}

/// An account's two root private keys, held in memory. Wiped when
/// dropped (`keys::Xprv`).
pub struct Roots {
    chain: [u8; 32],
    account: u64,
    enc: keys::Xprv,
    sig: keys::Xprv,
}

fn xprv(text: &str) -> Result<keys::Xprv, String> {
    let mut bytes =
        unhex(text).map_err(|_| "not key roots: a root is 64 bytes, hex".to_string())?;
    if bytes.len() != 64 {
        bytes.fill(0);
        return Err("not key roots: a root is 64 bytes, hex".to_string());
    }
    let mut root = keys::Xprv {
        key: [0; 32],
        chain_code: [0; 32],
    };
    root.key.copy_from_slice(&bytes[..32]);
    root.chain_code.copy_from_slice(&bytes[32..]);
    bytes.fill(0);
    // A private key of the curve, or nothing is kept.
    root.public()
        .map_err(|_| "not key roots: not a private key of the curve".to_string())?;
    Ok(root)
}

impl Roots {
    /// The roots from the text they were handed over as.
    pub fn handed(text: &str) -> Result<Roots, String> {
        let handed: Handed = serde_json::from_str(text).map_err(|_| "not key roots".to_string())?;
        let chain: [u8; 32] = unhex(&handed.chain)
            .ok()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or("not key roots: no chain id")?;
        let account: u64 = handed
            .account
            .parse()
            .ok()
            .filter(|n| *n != 0)
            .ok_or("not key roots: no account")?;
        Ok(Roots {
            chain,
            account,
            enc: xprv(&handed.enc)?,
            sig: xprv(&handed.sig)?,
        })
    }

    /// The two PUBLIC roots, as the chain holds them: 65 + 65 bytes.
    pub fn public(&self) -> Result<Vec<u8>, String> {
        let of = |root: &keys::Xprv| {
            root.public()
                .map(|public| public.encode())
                .map_err(|e| e.to_string())
        };
        Ok([of(&self.enc)?, of(&self.sig)?].concat())
    }

    /// The account's key in `asked.app`, used: each box's 32-byte secret
    /// (`sign` false), or each digest's 64-byte signature. ALL of the
    /// request or none of it: one item that is not what the contract
    /// allows, or a box's key that is no point of the curve, and nothing
    /// is answered. The app's private key is made here, used and wiped.
    pub fn used(&self, sign: bool, asked: &Use) -> Result<Vec<Vec<u8>>, String> {
        let bad = |why: &str| format!("{}: {why}", fault::BAD);
        if asked.items.is_empty() || asked.items.len() > MAX_ITEMS {
            return Err(bad("1 to 256 items at a time"));
        }
        let length = if sign { 32 } else { 33 };
        if asked.items.iter().any(|item| {
            item.value.len() != length
                || item.context.is_empty()
                || item.context.len() > keys::MAX_CONTEXT
        }) {
            return Err(bad(if sign {
                "a digest is 32 bytes, and its context 1 to 256"
            } else {
                "a box's one-time key is 33 bytes, and its context 1 to 256"
            }));
        }
        if !asked.expected.is_empty() && asked.expected.len() != 33 {
            return Err(bad("the expected key is 33 bytes, or empty"));
        }
        let root = if sign { &self.sig } else { &self.enc };
        let scope = keys::Scope {
            chain_id: self.chain,
            account: self.account,
            app: asked.app,
        };
        let public = root
            .public()
            .and_then(|public| keys::app_public(&public, asked.app))
            .map_err(|e| bad(&e.to_string()))?;
        if !asked.expected.is_empty() && asked.expected != public {
            return Err(fault::OTHER.to_string());
        }
        let mut secret = keys::app_private(root, asked.app).map_err(|e| bad(&e.to_string()))?;
        let answers = asked
            .items
            .iter()
            .map(|item| match sign {
                true => keys::sign_for(
                    &secret,
                    &scope,
                    &item.context,
                    item.value[..].try_into().unwrap(),
                )
                .map(|signature| signature.to_vec()),
                false => keys::decapsulate(
                    &secret,
                    &scope,
                    &item.context,
                    item.value[..].try_into().unwrap(),
                )
                .map(|secret| secret.to_vec()),
            })
            .collect::<Result<Vec<_>, _>>();
        secret.fill(0);
        answers.map_err(|e| bad(&e.to_string()))
    }
}
