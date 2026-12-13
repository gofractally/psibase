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
//! Here they are taken in ([`Roots::handed`]), kept in a file of their
//! own under the passphrase ([`Roots::sealed`], [`Roots::opened`]), and
//! used ([`Roots::used`]). What is NOT here: any way to give a root, or
//! an app's private key, out. The file's sealing is the key files' own
//! (PBKDF2-HMAC-SHA256, AES-256-GCM), with another authenticated name,
//! so that the methods that give a signing key out (`export`) do not
//! open it.

use crate::{cipher, hex, unhex, ITERATIONS};
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::Nonce;
use psibase_app_keys as keys;
use psio::{PsszPack, PsszUnpack};
use serde::{Deserialize, Serialize};

/// The most boxes opened, or digests signed, in one request.
pub const MAX_ITEMS: usize = 256;
/// What the file says it is.
pub const KIND: &str = "psibase-key-roots/1";

/// How a refusal starts, for the host to tell the user the right thing.
pub mod fault {
    /// The roots are not unlocked in this vault (or it never had them).
    pub const LOCKED: &str = "the account's key roots are locked here";
    /// The roots here do not make the key the asker read from the chain:
    /// the account's roots there were made with another passkey.
    pub const OTHER: &str = "the key roots here are not the account's on the network";
    /// Not a request the contract allows. Nothing was opened or signed.
    pub const BAD: &str = "not a use of a key";
}

/// The roots as the sign-in page hands them over, and as they are kept
/// (the plaintext of the file): JSON.
#[derive(Serialize, Deserialize)]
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

#[derive(Serialize, Deserialize)]
struct RootsFile {
    kind: String,
    /// The two PUBLIC roots, 65 + 65 bytes, hex: what the chain holds.
    public_roots: String,
    kdf: String,
    iterations: u32,
    salt: String,
    nonce: String,
    /// [`Handed`], AES-256-GCM under the passphrase's key.
    ciphertext: String,
}

/// An account's two root private keys, unlocked. Wiped when dropped
/// (`keys::Xprv`).
pub struct Roots {
    chain: [u8; 32],
    account: u64,
    enc: keys::Xprv,
    sig: keys::Xprv,
}

fn aad(name: &str) -> Vec<u8> {
    [KIND.as_bytes(), b"\n", name.as_bytes()].concat()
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
    /// The roots from the text they were handed over (and are kept) as.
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

    /// The file to keep them in: under `passphrase`, as `name`'s.
    /// `entropy`: 28 bytes of the host's randomness.
    pub fn sealed(&self, name: &str, passphrase: &str, entropy: &[u8]) -> Result<Vec<u8>, String> {
        if entropy.len() < 28 {
            return Err("the host gave too little randomness".to_string());
        }
        let (salt, nonce) = entropy[..28].split_at(16);
        let whole = |root: &keys::Xprv| hex(&[root.key, root.chain_code].concat());
        let handed = Handed {
            chain: hex(&self.chain),
            account: self.account.to_string(),
            enc: whole(&self.enc),
            sig: whole(&self.sig),
        };
        let mut plain =
            serde_json::to_vec(&handed).map_err(|_| "writing the key roots".to_string())?;
        let sealed = cipher(passphrase, salt, ITERATIONS)?.encrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: &plain,
                aad: &aad(name),
            },
        );
        plain.fill(0);
        let file = RootsFile {
            kind: KIND.to_string(),
            public_roots: hex(&self.public()?),
            kdf: "pbkdf2-hmac-sha256/aes-256-gcm".to_string(),
            iterations: ITERATIONS,
            salt: hex(salt),
            nonce: hex(nonce),
            ciphertext: hex(&sealed.map_err(|_| "encrypting".to_string())?),
        };
        serde_json::to_vec_pretty(&file).map_err(|_| "writing the key roots' file".to_string())
    }

    /// The roots a file holds, with its passphrase, as `name`'s.
    pub fn opened(name: &str, passphrase: &str, file: &[u8]) -> Result<Roots, String> {
        let damaged = || "the key roots' file is damaged".to_string();
        let file: RootsFile = serde_json::from_slice(file)
            .map_err(|_| format!("the vault has no key roots of `{name}`"))?;
        let nonce = unhex(&file.nonce)?;
        if file.kind != KIND || nonce.len() != 12 {
            return Err(damaged());
        }
        let mut plain = cipher(passphrase, &unhex(&file.salt)?, file.iterations)?
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &unhex(&file.ciphertext)?,
                    aad: &aad(name),
                },
            )
            .map_err(|_| "wrong passphrase".to_string())?;
        let roots = core::str::from_utf8(&plain)
            .map_err(|_| damaged())
            .and_then(Roots::handed);
        plain.fill(0);
        roots
    }

    /// A SECRET OF THE ACCOUNT'S OWN IN `asked.app` (`keys::app_secret`):
    /// `asked.items` is ONE item, its value empty and its context the
    /// secret's (1 to 256 bytes). The answer is one 32-byte secret: a
    /// KDF's output from the root things are sealed to, and no key.
    pub fn secret(&self, asked: &Use) -> Result<Vec<Vec<u8>>, String> {
        let bad = |why: &str| format!("{}: {why}", fault::BAD);
        let [item] = &asked.items[..] else {
            return Err(bad("a secret is asked for one context"));
        };
        if !item.value.is_empty()
            || item.context.is_empty()
            || item.context.len() > keys::MAX_CONTEXT
        {
            return Err(bad(
                "a secret's context is 1 to 256 bytes, and nothing else is asked with it",
            ));
        }
        if !asked.expected.is_empty() && asked.expected.len() != 33 {
            return Err(bad("the expected key is 33 bytes, or empty"));
        }
        let public = self
            .enc
            .public()
            .and_then(|public| keys::app_public(&public, asked.app))
            .map_err(|e| bad(&e.to_string()))?;
        if !asked.expected.is_empty() && asked.expected != public {
            return Err(fault::OTHER.to_string());
        }
        let scope = keys::Scope {
            chain_id: self.chain,
            account: self.account,
            app: asked.app,
        };
        keys::app_secret(&self.enc, &scope, &item.context)
            .map(|secret| vec![secret.to_vec()])
            .map_err(|e| bad(&e.to_string()))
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
