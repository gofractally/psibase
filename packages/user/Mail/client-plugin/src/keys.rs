//! THE KEYS SEAM, the plugin's side: the one module that knows where keys
//! come from. Everything else asks:
//!
//! - [`directory`]: an account's public keys IN THIS APP, made from the key
//!   roots it published (`key-roots`), or the typed reason there are none
//!   ([`NoKeys`]). Nothing ever stands in a key's place.
//! - [`decap`], [`sign`]: the person's own side. The plugin never holds a
//!   private key: it asks the host (the vault does it) for a box's secret
//!   or a signature, naming the key it expects so that a device with
//!   another passkey answers `other-passkey` and not secrets that open
//!   nothing.
//! - [`store_key`]: the key this device's rows are sealed with.
//!
//! No random seed is made here, no key is kept, and the app has no key
//! table of its own.
//!
//! THE STORE KEY (FLAGGED FOR SECURITY REVIEW; behind this one function
//! until the platform's construction is settled). It is
//! SHA-256("psibase mail/1/store-key" | s), where s is what the vault
//! answers `app_decap` for ONE FIXED one-time key ([`store_point`]: a point
//! of the curve whose x is a hash, so nobody knows its secret) under the
//! context `store/1`. So it is the same on every device of the passkey, it
//! is bound to this network, this account and this app (the vault binds
//! all three into every secret), no other app's plugin can ask for it, and
//! no envelope a stranger sends can make the vault give it (the context is
//! not a message's).

use key_roots_client_api::{self as roots, AppKeys};
pub use mail_core::keys::{Boxes, NoKeys, PeerKeys};
use mail_core::keys::CONTEXT_STORE;
use psibase_client_plugin::host::{self, DecapItem, SignItem};
use psibase_client_plugin::{Error, Remote, Result};
use std::rc::Rc;

/// An account's public keys in this app.
#[derive(Clone)]
pub struct Peer {
    pub account: String,
    pub keys: Rc<dyn PeerKeys>,
    /// What is sealed to, and what its signatures verify under.
    pub enc: [u8; 33],
    pub sig: [u8; 33],
    /// SHA-256 over what the keys are: equal exactly when the keys are.
    pub print: [u8; 32],
}

pub type Found = core::result::Result<Peer, NoKeys>;

struct Real(AppKeys);

impl PeerKeys for Real {
    fn version(&self) -> u32 {
        self.0.version
    }
    fn seal(&self, context: &[u8], plain: &[u8], ephemeral: &[u8; 32]) -> Option<Vec<u8>> {
        self.0.seal(context, plain, ephemeral).ok()
    }
    fn verify(&self, context: &[u8], digest: &[u8; 32], signature: &[u8]) -> bool {
        self.0.verify(context, digest, signature)
    }
}

struct RealBoxes;

impl Boxes for RealBoxes {
    fn split(&self, sealed: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        roots::keys::split_sealed(sealed).ok().map(|(eph, body)| (eph.to_vec(), body.to_vec()))
    }
    fn open(&self, secret: &[u8], context: &[u8], body: &[u8]) -> Option<Vec<u8>> {
        roots::open_box(secret, context, body)
    }
}

pub fn boxes() -> &'static dyn Boxes {
    &RealBoxes
}

/// What the directory says of each account, in the order asked.
pub async fn directory(accounts: &[String]) -> Result<Vec<Found>> {
    let chain = roots::chain_id(&host::chain()).ok_or_else(|| Error::new("the host named no network"))?;
    let mut out = Vec::with_capacity(accounts.len());
    for some in accounts.chunks(roots::MAX_ACCOUNTS) {
        let entries = roots::api::Proxy(Remote::new(roots::SERVICE)).roots_of(some.to_vec()).await?;
        if entries.len() != some.len() || entries.iter().zip(some).any(|(entry, asked)| entry.account != *asked) {
            return Err(Error::new("the key directory did not answer what was asked"));
        }
        for entry in entries {
            out.push(match entry.keys(mail_core::SERVICE, &chain) {
                Ok(keys) => {
                    let print = mail_core::sha256(&[&keys.version.to_le_bytes(), &keys.enc, &keys.sig]);
                    Ok(Peer { account: entry.account, enc: keys.enc, sig: keys.sig, print, keys: Rc::new(Real(keys)) })
                }
                Err(roots::NoKeys::NoRoots) => Err(NoKeys::NoRoots),
                Err(roots::NoKeys::NoAccount) => Err(NoKeys::NoAccount),
                Err(_) => Err(NoKeys::BadRoots),
            });
        }
    }
    Ok(out)
}

/// The secrets of boxes sealed to `mine` (each: its one-time key, its context), in one call.
pub async fn decap(mine: &Peer, items: Vec<(Vec<u8>, &'static [u8])>) -> Result<Vec<Vec<u8>>> {
    let mut out = Vec::with_capacity(items.len());
    for some in items.chunks(host::MAX_APP_ITEMS) {
        out.extend(host::app_decap(mine.enc.to_vec(), some.iter().map(|(eph, context)| DecapItem { eph: eph.clone(), context: context.to_vec() }).collect()).await?);
    }
    Ok(out)
}

/// `mine`'s signatures in this app over digests (each with its context), in one call.
pub async fn sign(mine: &Peer, items: Vec<([u8; 32], &'static [u8])>) -> Result<Vec<Vec<u8>>> {
    let mut out = Vec::with_capacity(items.len());
    for some in items.chunks(host::MAX_APP_ITEMS) {
        out.extend(host::app_sign(mine.sig.to_vec(), some.iter().map(|(digest, context)| SignItem { digest: digest.to_vec(), context: context.to_vec() }).collect()).await?);
    }
    Ok(out)
}

/// The fixed one-time key the store key is asked with: the first x of
/// SHA-256("psibase mail/1/store-point" | n), n = 0, 1, …, that is a point.
pub fn store_point() -> [u8; 33] {
    for n in 0u32.. {
        let mut point = [2u8; 33];
        point[1..].copy_from_slice(&mail_core::sha256(&[b"psibase mail/1/store-point", &n.to_le_bytes()]));
        let mut probe = point.to_vec();
        probe.extend_from_slice(&[0u8; 16]);
        if roots::keys::split_sealed(&probe).is_ok() {
            return point;
        }
    }
    unreachable!("half of all x are points")
}

/// The key this device's rows are sealed with: the same on every device of the passkey.
pub async fn store_key(mine: &Peer) -> Result<[u8; 32]> {
    let secrets = decap(mine, vec![(store_point().to_vec(), CONTEXT_STORE)]).await?;
    match secrets.first() {
        Some(secret) if secret.len() == 32 => Ok(mail_core::sha256(&[b"psibase mail/1/store-key", secret])),
        _ => Err(Error::new("the vault did not answer for the store's key")),
    }
}
