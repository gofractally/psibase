//! EACH APP'S KEYS, FROM ITS OWN PRIVATE EXTENSION OF THE MASTER (the
//! owner, 2026-12-13; `packages/user/KeyRoots/APP-KEYS-DESIGN.md`). The
//! same bytes as the vault's `packages/user/Vault/ui/src/app-keys.ts`,
//! where the formulas are written once; both are held to
//! `vectors/app-keys.json`.
//!
//! WHAT A LEAK COSTS. A plain key: that key. A child's private key with
//! its published extended key: that ONE extended key and its other
//! children; never the extension, another label, or the master. Nothing
//! private here is ever handed to an app but [`Extension::secret`].

use crate::{
    app_path, app_private, app_public, compressed, hmac512, scalar, Error, Result, Scope, Xprv,
    Xpub, MAX_CONTEXT, VAULT_SUITE,
};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use k256::ProjectivePoint;
use sha2::Sha256;

/// The kind of the app-keys master, in the vault's `K`.
pub const KIND_MASTER: u8 = 10;
/// The kind of an app's private extension.
pub const KIND_EXTENSION: u8 = 11;
/// The kind of an app's plain key under a label.
pub const KIND_PLAIN: u8 = 12;
/// The kind of an app's extended key under a label.
pub const KIND_EXTENDED: u8 = 13;
/// The kind of the account's first-contact extended key.
pub const KIND_FIRST_CONTACT: u8 = 14;
pub const XKEY_DOMAIN: &[u8] = b"psibase/app-xkey/v1";
pub const FIRST_CONTACT_DOMAIN: &[u8] = b"psibase/first-contact/v1";
pub const SECRET_DOMAIN: &[u8] = b"psibase/vault/app-secret/v1";
/// The suite a row of the chain names for these keys.
pub const APP_KEYS_SUITE: u8 = 2;
/// The most bytes of a label.
pub const MAX_LABEL: usize = 32;

/// Whether `label` is one: 1 to [`MAX_LABEL`] bytes of
/// `[a-z0-9][a-z0-9._-]*`. An app's own choice, meaningful only under
/// its extension.
pub fn is_label(label: &str) -> bool {
    let bytes = label.as_bytes();
    let plain = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    !bytes.is_empty()
        && bytes.len() <= MAX_LABEL
        && plain(&bytes[0])
        && bytes
            .iter()
            .all(|b| plain(b) || matches!(b, b'.' | b'_' | b'-'))
}

/// The vault's `K`: HMAC-SHA-256 under `key` of the suite, the kind, the
/// network, the account and the fields.
fn k(key: &[u8; 32], kind: u8, chain_id: &[u8; 32], account: u64, fields: &[&[u8]]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("any length is a key");
    mac.update(&VAULT_SUITE.to_le_bytes());
    mac.update(&[kind]);
    mac.update(chain_id);
    mac.update(&account.to_le_bytes());
    for field in fields {
        mac.update(field);
    }
    mac.finalize().into_bytes().into()
}

/// An extended private key from `K(key, kind, fields…, counter)` under
/// `domain`: the counter rises until the left half is a key.
fn extended_from(
    key: &[u8; 32],
    kind: u8,
    chain_id: &[u8; 32],
    account: u64,
    domain: &[u8],
    fields: &[&[u8]],
) -> Result<Xprv> {
    for counter in 0..=255u8 {
        let mut with: Vec<&[u8]> = fields.to_vec();
        let last = [counter];
        with.push(&last);
        let mut seed = k(key, kind, chain_id, account, &with);
        let mut i = hmac512(domain, &[&seed]);
        seed.fill(0);
        let mut out = Xprv {
            key: [0; 32],
            chain_code: [0; 32],
        };
        out.key.copy_from_slice(&i[..32]);
        out.chain_code.copy_from_slice(&i[32..]);
        i.fill(0);
        if scalar(&out.key).is_ok() {
            return Ok(out);
        }
    }
    Err(Error::InvalidKey)
}

fn label_field(label: &str) -> Result<Vec<u8>> {
    if !is_label(label) {
        return Err(Error::InvalidInput);
    }
    let mut out = vec![label.len() as u8];
    out.extend_from_slice(label.as_bytes());
    Ok(out)
}

/// Whether `bytes` is a public key as a row holds one: 33 bytes, a
/// compressed point of the curve.
pub fn is_public_key(bytes: &[u8]) -> bool {
    <[u8; 33]>::try_from(bytes).is_ok_and(|key| crate::point(&key).is_ok())
}

/// The public key (compressed, 33 bytes) of a private one.
pub fn public_key(secret: &[u8; 32]) -> Result<[u8; 33]> {
    Ok(compressed(&(ProjectivePoint::GENERATOR * scalar(secret)?)))
}

/// THE APP-KEYS MASTER of an account on a network: `K(P, 10, generation)`,
/// one step from the vault secret the passkey makes, of a kind of its
/// own. From it: every app's extension and the first-contact key. NOT
/// from it: P, the passkey's secret, the account's owner and active keys.
/// A VAULT'S ALONE; it is what a terminal's vault is handed. Wiped when
/// dropped.
#[derive(Clone)]
pub struct Master {
    key: [u8; 32],
    pub chain_id: [u8; 32],
    pub account: u64,
    pub generation: u32,
}

impl Drop for Master {
    fn drop(&mut self) {
        self.key.fill(0);
    }
}

impl Master {
    /// From P, in a vault that has the passkey's secret.
    pub fn derive(
        p: &[u8; 32],
        chain_id: &[u8; 32],
        account: u64,
        generation: u32,
    ) -> Result<Master> {
        if account == 0 {
            return Err(Error::InvalidInput);
        }
        let key = k(
            p,
            KIND_MASTER,
            chain_id,
            account,
            &[&generation.to_le_bytes()],
        );
        Ok(Master {
            key,
            chain_id: *chain_id,
            account,
            generation,
        })
    }

    /// From the 32 bytes a terminal's vault was handed.
    pub fn handed(
        key: [u8; 32],
        chain_id: [u8; 32],
        account: u64,
        generation: u32,
    ) -> Result<Master> {
        if account == 0 {
            return Err(Error::InvalidInput);
        }
        Ok(Master {
            key,
            chain_id,
            account,
            generation,
        })
    }

    /// The master's 32 bytes: for the one place that hands it to a
    /// terminal's vault, and for tests.
    pub fn bytes(&self) -> &[u8; 32] {
        &self.key
    }

    /// THE PRIVATE EXTENSION of `app` (its account number).
    pub fn extension(&self, app: u64) -> Result<Extension> {
        if app == 0 {
            return Err(Error::InvalidInput);
        }
        let key = k(
            &self.key,
            KIND_EXTENSION,
            &self.chain_id,
            self.account,
            &[&app.to_le_bytes()],
        );
        Ok(Extension {
            key,
            chain_id: self.chain_id,
            account: self.account,
            app,
        })
    }

    /// THE ACCOUNT'S FIRST-CONTACT PRIVATE EXTENDED KEY: the one extended
    /// key an account has for apps it never opened. The child for an app
    /// is the app's account number ([`child_public`]).
    pub fn first_contact(&self) -> Result<Xprv> {
        extended_from(
            &self.key,
            KIND_FIRST_CONTACT,
            &self.chain_id,
            self.account,
            FIRST_CONTACT_DOMAIN,
            &[],
        )
    }
}

/// AN APP'S PRIVATE EXTENSION of the master. Nothing published says
/// anything about it. A VAULT'S ALONE. Wiped when dropped.
#[derive(Clone)]
pub struct Extension {
    key: [u8; 32],
    pub chain_id: [u8; 32],
    pub account: u64,
    pub app: u64,
}

impl Drop for Extension {
    fn drop(&mut self) {
        self.key.fill(0);
    }
}

impl Extension {
    /// Whose keys these are, in which app: what a box's secret is bound to.
    pub fn scope(&self) -> Scope {
        Scope {
            chain_id: self.chain_id,
            account: self.account,
            app: self.app,
        }
    }

    /// The extension's 32 bytes: for tests of the shared vectors.
    #[doc(hidden)]
    pub fn bytes(&self) -> &[u8; 32] {
        &self.key
    }

    /// THE PRIVATE KEY of the app's PLAIN key under `label`: a key nobody
    /// can compute from anything published. To use and wipe.
    pub fn plain(&self, label: &str) -> Result<[u8; 32]> {
        let label = label_field(label)?;
        for counter in 0..=255u8 {
            let d = k(
                &self.key,
                KIND_PLAIN,
                &self.chain_id,
                self.account,
                &[&self.app.to_le_bytes(), &label, &[counter]],
            );
            if scalar(&d).is_ok() {
                return Ok(d);
            }
        }
        Err(Error::InvalidKey)
    }

    /// THE PRIVATE EXTENDED KEY of the app's extended key under `label`.
    pub fn extended(&self, label: &str) -> Result<Xprv> {
        let label = label_field(label)?;
        extended_from(
            &self.key,
            KIND_EXTENDED,
            &self.chain_id,
            self.account,
            XKEY_DOMAIN,
            &[&self.app.to_le_bytes(), &label],
        )
    }

    /// A SECRET OF THE ACCOUNT'S OWN IN THE APP for `context` (1 to
    /// [`MAX_CONTEXT`] bytes): a KDF's output, the same on every device
    /// the passkey is used on. No key of the curve, and nothing of the
    /// app's keys can be had from it. This one IS handed to the app.
    pub fn secret(&self, context: &[u8]) -> Result<[u8; 32]> {
        if context.is_empty() || context.len() > MAX_CONTEXT {
            return Err(Error::InvalidInput);
        }
        let mut info = Vec::with_capacity(SECRET_DOMAIN.len() + 18 + context.len());
        info.extend_from_slice(SECRET_DOMAIN);
        info.extend_from_slice(&self.account.to_le_bytes());
        info.extend_from_slice(&self.app.to_le_bytes());
        info.extend_from_slice(&(context.len() as u16).to_le_bytes());
        info.extend_from_slice(context);
        let mut out = [0u8; 32];
        Hkdf::<Sha256>::new(Some(&self.chain_id), &self.key)
            .expand(&info, &mut out)
            .map_err(|_| Error::InvalidInput)?;
        Ok(out)
    }
}

/// The three BIP32 steps that are a child's selector: a 64-bit number
/// that is not 0.
pub fn child_path(selector: u64) -> Result<[u32; 3]> {
    app_path(selector)
}

/// A CHILD'S PUBLIC KEY, by anybody, from a published extended key. For
/// the first-contact key the selector is the app's account number.
pub fn child_public(xpub: &Xpub, selector: u64) -> Result<[u8; 33]> {
    app_public(xpub, selector)
}

/// A CHILD'S PRIVATE KEY. A VAULT'S ALONE: with the published extended
/// key it gives that extended key's private key.
pub fn child_private(xprv: &Xprv, selector: u64) -> Result<[u8; 32]> {
    app_private(xprv, selector)
}
