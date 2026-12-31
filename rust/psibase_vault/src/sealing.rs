//! An app's sealed data of an account, in a terminal's vault: what the
//! browser's vault does as `ks/seal` and `ks/open`
//! (packages/user/Vault/ui/src/session.ts `sealBytes`, `openBytes`), here.
//!
//! THE RULE IS THE WEB'S (packages/user/CommonApi/common/packages/common-lib/src/settings.ts):
//! what an app keeps for a user is a file in the user's own files, sealed
//! BY THE VAULT with a key of that app's own for that account. All sealing
//! and opening is done in the vault and the result passed back: NO APP,
//! NO VIEW AND NO HOST EVER HOLDS THE KEY. There is no operation here that
//! answers a key, the app's secret or the vault secret, and none is to be
//! added: bytes in, bytes out.
//!
//! WHAT IS MADE HERE MUST BE WHAT THE BROWSER MAKES, byte for byte except
//! for the nonce, so that a file written by either is opened by the other:
//!
//! ```text
//!   K(key, kind, fields…) = HMAC-SHA-256(key, u32le(1) || u8(kind) || chain[32] || account u64le || fields…)
//!   P_S          = K(P, 4, app u64le)             the app's secret under the vault secret   (derive.ts `serviceSecret`)
//!   settings key = K(P_S, 6, app u64le)           32 bytes, AES-256-GCM                     (derive.ts `settingsKey`)
//!   run key      = K(P, 15, app u64le, module[32]) one module's records: `crate::sealed_run` (sealed/records.ts `sealedRunKey`)
//!   bound data   = "psibase/vault/app-data/v1\n" || chain (64 hex) || ":" || account || "\n" || app || "\n" || name
//!   sealed       = ONE PACKED RECORD, [`VaultEnvelope`] (pssz): version u8 = 1, nonce [12], ciphertext || tag
//! ```
//!
//! THE SEALED FORM IS THAT RECORD AND NO OTHER (the browser's
//! sealed-data.ts `VaultEnvelope`, the same members in the same order):
//! the format library packs it and reads it on both sides, and no byte of
//! it is placed by hand. What is not that record is refused whole.
//!
//! WHAT IT IS MADE FROM ([`VaultSecret`]): P, the vault secret from the
//! passkey, which the sign-in through the browser hands a terminal's
//! vault (the owner, 2026-12-13: a terminal is trusted as a browser is;
//! P in memory only, never exported). P is also what the account's key
//! roots, its app-keys master and its vault wallets come from; nothing
//! here makes a wallet.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hmac::{Hmac, Mac};
use psio::pssz::{BoundedBytes, BoundedList};
use psio::{PsszPack, PsszUnpack};
use sha2::Sha256;

/// The most that is sealed in one call: settings, not files (sealed-data.ts `MAX_SEAL`).
pub const MAX_SEAL: usize = 256 * 1024;
/// The one version of a sealed thing there is: AES-256-GCM, a nonce of
/// 12 bytes, the tag of [`TAG`] bytes after the ciphertext.
pub const VERSION: u8 = 1;
/// The tag's size under version 1.
pub const TAG: usize = 16;
/// The most a sealed thing is: the largest [`VaultEnvelope`] (sealed-data.ts `MAX_SEALED`).
pub const MAX_SEALED: usize = match psio::pssz::max_encoded_size::<VaultEnvelope>() {
    Some(most) => most,
    None => panic!("a sealed thing has a largest size"),
};

/// WHAT A SEALED THING IS: one packed record, the bytes the browser's
/// vault writes (sealed-data.ts `VaultEnvelope`). What it is bound to (the
/// network, the account, the app, the name) is not in it: [`DOMAIN`].
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct VaultEnvelope {
    /// [`VERSION`].
    pub version: u8,
    /// New for every sealing.
    pub nonce: [u8; 12],
    /// The ciphertext and its tag: at most [`MAX_SEAL`] + [`TAG`] bytes.
    /// THE BOUND IS THE MEMBER'S TYPE, made of those two constants: the
    /// format library holds a record to it as it writes and as it reads.
    pub ciphertext: BoundedBytes<{ MAX_SEAL + TAG }>,
}
/// What begins the data a sealed thing is bound to.
pub const DOMAIN: &str = "psibase/vault/app-data/v1";
/// derive.ts `VAULT_SUITE`.
const SUITE: u32 = 1;
const KIND_SERVICE: u8 = 4;
const KIND_SETTINGS: u8 = 6;
/// sealed/records.ts `SEALED_RUN_KIND`.
const KIND_SEALED_RUN: u8 = 15;

/// How a refusal starts, for the host to say the right thing.
pub mod fault {
    /// Not a request the contract allows. Nothing was sealed or opened.
    pub const BAD: &str = "not sealed data's";
    /// Not sealed for this app, this account and this name, or changed since.
    pub const NOT_THIS: &str = "that was not sealed for this app and account, or it was changed";
}

/// One sealing or opening for ONE app, packed in a request's `bytes`.
/// The host says the app (its broker's stamp of whose module asked, or
/// its own shell's one), never a plugin or a view.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Sealing {
    /// The app's account name.
    pub app: String,
    /// The app's own name of the data: [`is_name`].
    pub name: String,
    /// What to seal, or what was sealed.
    pub data: Vec<u8>,
}

/// A name data is sealed under: `^[a-z0-9][a-z0-9._-]{0,63}$` (session.ts `SEAL_NAME`).
pub fn is_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let plain = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    !bytes.is_empty()
        && bytes.len() <= 64
        && plain(&bytes[0])
        && bytes
            .iter()
            .all(|b| plain(b) || matches!(b, b'.' | b'_' | b'-'))
}

/// The number of an account's name, where the text is the name of one
/// and is written the one way a name is (0: it is not).
pub fn number_of(name: &str) -> u64 {
    // Never bind a key to the diagnostic spelling of a hashed account.
    if name.starts_with('#') {
        return 0;
    }
    psibase_names::account_number_from_str(name)
}

fn k(key: &[u8; 32], kind: u8, chain: &[u8; 32], account: u64, fields: &[&[u8]]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("any length is a key");
    mac.update(&SUITE.to_le_bytes());
    mac.update(&[kind]);
    mac.update(chain);
    mac.update(&account.to_le_bytes());
    for field in fields {
        mac.update(field);
    }
    mac.finalize().into_bytes().into()
}

/// P, the vault secret from the passkey, as a terminal's vault holds it:
/// in memory, wiped when dropped. NOTHING GIVES IT OUT: there is no
/// accessor beyond this crate, and none is to be added.
pub struct VaultSecret([u8; 32]);

impl Drop for VaultSecret {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

impl VaultSecret {
    /// From what the sign-in's record carries (`secret`: 32 bytes, hex).
    pub fn handed(secret: &str) -> Result<VaultSecret, String> {
        let no = || "not key roots: the vault secret is 32 bytes, hex".to_string();
        let mut bytes = crate::unhex(secret).map_err(|_| no())?;
        let whole = <[u8; 32]>::try_from(&bytes[..]);
        bytes.fill(0);
        Ok(VaultSecret(whole.map_err(|_| no())?))
    }

    /// For the one place that makes the account's key roots and its
    /// app-keys master from it (`crate::roots::Roots::handed`).
    pub(crate) fn bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The app's settings key for the account: made, used by `with`, and wiped.
    fn with_key<T>(
        &self,
        chain: &[u8; 32],
        account: u64,
        app: u64,
        with: impl FnOnce(&[u8; 32]) -> T,
    ) -> T {
        let mut secret = k(&self.0, KIND_SERVICE, chain, account, &[&app.to_le_bytes()]);
        let mut key = k(
            &secret,
            KIND_SETTINGS,
            chain,
            account,
            &[&app.to_le_bytes()],
        );
        secret.fill(0);
        let said = with(&key);
        key.fill(0);
        said
    }

    /// Safety: the key of ONE module of an app for the account, by the
    /// SHA-256 of the module's bytes, is made, used by `with`, and wiped.
    /// (That it is gone from this memory afterwards is nothing a test
    /// shows: a test reads no memory that was let go.)
    pub(crate) fn with_run_key<T>(
        &self,
        chain: &[u8; 32],
        account: u64,
        app: u64,
        module: &[u8; 32],
        with: impl FnOnce(&[u8; 32]) -> T,
    ) -> T {
        let mut key = k(
            &self.0,
            KIND_SEALED_RUN,
            chain,
            account,
            &[&app.to_le_bytes(), module],
        );
        let said = with(&key);
        key.fill(0);
        said
    }
}

fn bound(chain: &[u8; 32], account: &str, app: &str, name: &str) -> Vec<u8> {
    format!("{DOMAIN}\n{}:{account}\n{app}\n{name}", crate::hex(chain)).into_bytes()
}

/// Whose data, checked: the account's name is the one these secrets are
/// of, the app's name is an account's, the name is one data is sealed
/// under. Gives the app's number.
fn whose(account: &str, held: u64, asked: &Sealing) -> Result<u64, String> {
    let bad = |why: &str| format!("{}: {why}", fault::BAD);
    if held == 0 || number_of(account) != held {
        return Err(bad("the account is not the one whose secret is held"));
    }
    let app = number_of(&asked.app);
    if app == 0 {
        return Err(bad("the app is not an account's name"));
    }
    if !is_name(&asked.name) {
        return Err(bad("the name is not one data is sealed under"));
    }
    Ok(app)
}

/// `asked.data`, sealed for `account` in `asked.app` under `asked.name`.
/// `entropy`: 12 bytes of the host's randomness, used once (the nonce).
pub fn seal(
    secret: &VaultSecret,
    chain: &[u8; 32],
    account: &str,
    held: u64,
    asked: &Sealing,
    entropy: &[u8],
) -> Result<Vec<u8>, String> {
    let bad = |why: &str| format!("{}: {why}", fault::BAD);
    let app = whose(account, held, asked)?;
    if asked.data.len() > MAX_SEAL {
        return Err(bad("more than is sealed at once"));
    }
    let nonce: [u8; 12] = entropy
        .try_into()
        .map_err(|_| bad("sealing takes 12 bytes of randomness"))?;
    let aad = bound(chain, account, &asked.app, &asked.name);
    let ciphertext = secret
        .with_key(chain, held, app, |key| {
            Aes256Gcm::new(key.into()).encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &asked.data,
                    aad: &aad,
                },
            )
        })
        .map_err(|_| bad("it could not be sealed"))?;
    // (The checked write: a record its own reader would refuse is not answered.)
    psio::try_to_pssz(&VaultEnvelope {
        version: VERSION,
        nonce,
        ciphertext: BoundedList(ciphertext),
    })
    .map_err(|_| bad("it could not be sealed"))
}

/// What [`seal`], or the browser's vault, sealed for `account` in
/// `asked.app` under `asked.name`. Anything else is refused whole.
pub fn open(
    secret: &VaultSecret,
    chain: &[u8; 32],
    account: &str,
    held: u64,
    asked: &Sealing,
) -> Result<Vec<u8>, String> {
    let bad = |why: &str| format!("{}: {why}", fault::BAD);
    let app = whose(account, held, asked)?;
    if asked.data.len() > MAX_SEALED {
        return Err(bad("more than is sealed at once"));
    }
    // (In these words only: what the reader says of the bytes is not passed on.)
    let not_sealed = || bad("that is not sealed data of a vault's");
    // (Read as the browser's vault reads it: the record and nothing beside it. A member more than its
    // three is refused, not passed over.)
    let sealed = psio::pssz::decode_strict::<psio::Pssz, VaultEnvelope>(&asked.data)
        .map_err(|_| not_sealed())?;
    if sealed.version != VERSION || sealed.ciphertext.len() < TAG {
        return Err(not_sealed());
    }
    let aad = bound(chain, account, &asked.app, &asked.name);
    secret
        .with_key(chain, held, app, |key| {
            Aes256Gcm::new(key.into()).decrypt(
                Nonce::from_slice(&sealed.nonce),
                Payload {
                    msg: &sealed.ciphertext.0,
                    aad: &aad,
                },
            )
        })
        .map_err(|_| fault::NOT_THIS.to_string())
}
