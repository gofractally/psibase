//! The account's key roots in a terminal's vault.
//!
//! An account has two root key pairs, made from its passkey's vault
//! secret P (`psibase_app_keys::root_private`): one that things are
//! sealed to, one that signs. The account's key in an app is a child of
//! a root by the app's account number. With them goes THE APP-KEYS
//! MASTER (`psibase_app_keys::Master`, M): the 32 bytes every app's own
//! keys and the account's first-contact key come from
//! (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 3).
//!
//! The browser's vault makes all three from the passkey each time. A
//! terminal has no passkey, so when the user signs a terminal in through
//! the browser (cli-login) the page hands P ITSELF over with the
//! account's signing key, sealed to the terminal's one-time key (the
//! owner, 2026-12-13: a terminal is trusted as a browser is). Here the
//! roots and the master are MADE FROM P, by the same functions the
//! browser's vault uses, and P is kept for the other things it is for:
//! an app's sealed data ([`crate::sealing`]) and the records of an app's
//! sealed module ([`crate::sealed_run`]).
//!
//! They are taken in ([`Roots::handed`]) and used ([`Roots::used`],
//! [`Roots::public_key`], [`Roots::sealed`], [`Roots::sealed_run`]), and
//! that is all: they are
//! held IN MEMORY ONLY. There is no file of them and no form of them to
//! store: nothing in this module writes or reads P or key roots, under a
//! passphrase or otherwise. When the vault process ends they are gone,
//! and the terminal is given P again by the next sign-in through the
//! browser. What is also NOT here: any way to give P, a root, the
//! master, an app's extension, an app's secret or sealing key, an app's
//! or a child's private key, a module's run key, or the first-contact
//! secret out. What is answered is a box's secret, a signature, a public
//! key, or bytes sealed or opened.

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

/// What the sign-in page hands over, as the vault takes it: JSON. Read
/// once, and wiped.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Handed {
    /// The network's chain id: 64 hex digits.
    pub chain: String,
    /// The account's number (`psibase::AccountNumber`), in decimal.
    pub account: String,
    /// P, the vault secret from the passkey: 32 bytes, hex.
    pub secret: String,
}

impl Drop for Handed {
    fn drop(&mut self) {
        // (What a String held is overwritten in place: same length.)
        unsafe { self.secret.as_bytes_mut() }.fill(b'0');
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
    /// WHICH of the account's keys in the app: one of [`key`]'s kinds.
    /// What signs is always [`key::ROOT`].
    pub kind: u8,
    /// The app's own label of the key, where the kind has one.
    pub label: String,
    /// For [`key::CHILD`]: which child (not 0).
    pub child: u64,
}

/// The kinds of key a [`Use`] names: the numbers of
/// `psibase_client_plugin::host::app_key`.
pub mod key {
    /// The app's child of a key ROOT (`enc`, or `sig` for a signature).
    pub const ROOT: u8 = 0;
    /// The app's own key under a label.
    pub const PLAIN: u8 = 1;
    /// A child of the app's own extended key under a label.
    pub const CHILD: u8 = 2;
    /// The app's child of the account's first-contact key.
    pub const FIRST_CONTACT: u8 = 3;
    /// The app's own extended key under a label: a PUBLIC key is all
    /// that is ever answered of it ([`super::Roots::public_key`]).
    pub const EXTENDED: u8 = 4;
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
    /// The app-keys master. Wiped when dropped (`keys::Master`).
    master: keys::Master,
    /// P: what an app's sealing key comes from. Wiped when dropped.
    secret: crate::sealing::VaultSecret,
}

impl Roots {
    /// The roots, the master and the secret from the text the secret was handed over as.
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
        let secret = crate::sealing::VaultSecret::handed(&handed.secret)?;
        // The roots and the master, AS THE BROWSER'S VAULT MAKES THEM from P (generation 0: there is no other,
        // and nothing carries one).
        let root = |kind| {
            keys::root_private(secret.bytes(), &chain, account, kind)
                .map_err(|_| "not key roots: the vault secret makes no root".to_string())
        };
        Ok(Roots {
            chain,
            account,
            enc: root(keys::KIND_ENC)?,
            sig: root(keys::KIND_SIG)?,
            master: keys::Master::derive(secret.bytes(), &chain, account, 0)
                .map_err(|_| "not key roots: no account".to_string())?,
            secret,
        })
    }

    /// `asked.data` sealed (`entropy`: 12 bytes), or opened, for the
    /// account `name` in `asked.app`: [`crate::sealing`]. The key is made
    /// here, used and wiped; bytes are all that is answered.
    pub fn sealed(
        &self,
        open: bool,
        name: &str,
        asked: &crate::sealing::Sealing,
        entropy: &[u8],
    ) -> Result<Vec<u8>, String> {
        if open {
            crate::sealing::open(&self.secret, &self.chain, name, self.account, asked)
        } else {
            crate::sealing::seal(
                &self.secret,
                &self.chain,
                name,
                self.account,
                asked,
                entropy,
            )
        }
    }

    /// Safety: the key of ONE module of `asked.app` is made here, used and
    /// wiped ([`crate::sealed_run`]). What is answered is the records:
    /// opened, for the vault's host to hand that module, or sealed.
    pub fn sealed_run(
        &self,
        open: bool,
        name: &str,
        asked: &crate::sealed_run::Records,
        entropy: &[u8],
    ) -> Result<crate::sealed_run::Opened, String> {
        crate::sealed_run::records(
            &self.secret,
            &self.chain,
            name,
            self.account,
            open,
            asked,
            entropy,
        )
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
        let scope = keys::Scope {
            chain_id: self.chain,
            account: self.account,
            app: asked.app,
        };
        // (What signs is the app's child of the `sig` root and nothing else: no key of the master's signs.)
        if sign && (asked.kind != key::ROOT || !asked.label.is_empty() || asked.child != 0) {
            return Err(bad("what signs is not chosen by the asker"));
        }
        let mut secret = self.private(sign, asked).map_err(|e| bad(&e))?;
        let public = keys::public_key(&secret);
        if !asked.expected.is_empty()
            && !public
                .as_ref()
                .is_ok_and(|public| asked.expected == public[..])
        {
            secret.fill(0);
            return Err(fault::OTHER.to_string());
        }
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

    /// THE PRIVATE KEY `asked` names, of the account in `asked.app`: for
    /// this module's own use, wiped by the caller, NEVER ANSWERED.
    fn private(&self, sign: bool, asked: &Use) -> Result<[u8; 32], String> {
        let said = |e: keys::Error| e.to_string();
        let no_label = asked.label.is_empty() && asked.child == 0;
        match asked.kind {
            key::ROOT if no_label => {
                keys::app_private(if sign { &self.sig } else { &self.enc }, asked.app).map_err(said)
            }
            key::PLAIN if asked.child == 0 => self
                .master
                .extension(asked.app)
                .and_then(|e| e.plain(&asked.label))
                .map_err(said),
            key::CHILD if asked.child != 0 => self
                .master
                .extension(asked.app)
                .and_then(|e| e.extended(&asked.label))
                .and_then(|x| keys::child_private(&x, asked.child))
                .map_err(said),
            key::FIRST_CONTACT if no_label => self
                .master
                .first_contact()
                .and_then(|first| keys::child_private(&first, asked.app))
                .map_err(said),
            _ => Err("not a key of an app's that boxes are sealed to".to_string()),
        }
    }

    /// A PUBLIC KEY of the account's in `asked.app`, and nothing used:
    /// the plain key under a label (33 bytes), or the extended key under
    /// a label (65). There are no items and no expected key.
    pub fn public_key(&self, asked: &Use) -> Result<Vec<u8>, String> {
        let bad = |why: &str| format!("{}: {why}", fault::BAD);
        if !asked.items.is_empty() || !asked.expected.is_empty() || asked.child != 0 {
            return Err(bad(
                "a public key is asked for with a kind and a label, and nothing else",
            ));
        }
        let extension = self
            .master
            .extension(asked.app)
            .map_err(|e| bad(&e.to_string()))?;
        match asked.kind {
            key::PLAIN => {
                let mut secret = extension
                    .plain(&asked.label)
                    .map_err(|e| bad(&e.to_string()))?;
                let public = keys::public_key(&secret);
                secret.fill(0);
                public
                    .map(|public| public.to_vec())
                    .map_err(|e| bad(&e.to_string()))
            }
            key::EXTENDED => extension
                .extended(&asked.label)
                .and_then(|x| x.public())
                .map(|public| public.encode().to_vec())
                .map_err(|e| bad(&e.to_string())),
            _ => Err(bad(
                "the public key of a plain key or of an extended key, under a label",
            )),
        }
    }
}
