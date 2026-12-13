//! THE ACCOUNT'S KEYS IN CHAT, on this device: none is here.
//!
//! The account's two private keys in Chat are in its VAULT, derived there
//! from the passkey (the account's key roots; `psibase_app_keys`). This
//! plugin never has them. What it has, while Chat is open ([`Keyring`]):
//!
//! - the account's own PUBLIC keys in Chat, made from the roots it
//!   published (`key-roots`), which is also what everybody else seals to
//!   and verifies under;
//! - THE STORE KEY of this device's sealed tables: the account's own
//!   secret in Chat for the context `chat/store/1`, which the vault makes
//!   (`host::app_secret`). Every device of the account, with the same
//!   passkey, is given the same one, and nobody without the passkey can
//!   make it. It is in memory only.
//!
//! Everything else is asked of the vault through the host, each time:
//! a signature (`host::app_sign`) for what `chat_core` says is to be
//! signed, and the secret of a slot (`host::app_decap`) for an envelope
//! whose signature `chat_core` has verified. The vault binds both to the
//! network, the account, this app and the context (the message type).
//!
//! WHAT THE VAULT REFUSES IS A STATE, NOT AN ERROR TO GUESS AT
//! ([`refused`]): locked, kept apart by the browser, or opened with a
//! passkey that is not the one the account's roots were made with. Chat
//! then closes ([`crate::engine::close`]) and `status().keys` says which.

use crate::engine::name;
use chat_client_api as api;
use chat_core::keys::{self, PinnedKey, Sig, StoreKey, ToSign};
use chat_core::seal::MySlot;
use psibase_client_plugin::host::{self, DecapItem, SignItem, MAX_APP_ITEMS};
use psibase_client_plugin::{kind, Error, Result};
use zeroize::Zeroizing;

/// What Chat holds of the account while it is open on this device.
pub struct Keyring {
    /// The account's own keys in Chat, from the roots it published.
    pub me: PinnedKey,
    store: StoreKey,
}

/// Which of the states of `api::keys` a failure of the vault is; None: it
/// is some other failure (the host, the page gone).
pub fn refused(error: &Error) -> Option<&'static str> {
    match error.kind() {
        kind::VAULT_LOCKED => Some(api::keys::LOCKED),
        kind::VAULT_APART => Some(api::keys::APART),
        kind::OTHER_PASSKEY => Some(api::keys::OTHER_PASSKEY),
        _ => None,
    }
}

/// The vault refused: Chat closes on this device and says why.
fn note(error: Error) -> Error {
    if let Some(state) = refused(&error) {
        crate::engine::close(state);
    }
    error
}

fn secret_of(bytes: Vec<u8>) -> Result<[u8; 32]> {
    <[u8; 32]>::try_from(bytes).map_err(|_| Error::new("the vault's answer is not a secret"))
}

impl Keyring {
    /// ASKS THE VAULT FOR THE STORE KEY of `me` (the account's own keys in
    /// Chat as its published roots give them). The vault answers only
    /// where it derives the same public key: another passkey is
    /// `other-passkey`, not a key that opens nothing.
    pub async fn open(me: PinnedKey) -> Result<Keyring> {
        let secret = Zeroizing::new(secret_of(
            host::app_secret(me.enc.to_vec(), keys::STORE_CONTEXT.to_vec()).await?,
        )?);
        Ok(Keyring {
            me,
            store: StoreKey::from_secret(&secret),
        })
    }

    pub fn store_key(&self) -> &[u8; 32] {
        self.store.bytes()
    }

    /// The vault's signatures, in Chat, for each of `what`, in order.
    pub async fn sign_all(&self, what: &[ToSign]) -> Result<Vec<Sig>> {
        let mut signed = Vec::with_capacity(what.len());
        for some in what.chunks(MAX_APP_ITEMS) {
            let items = some
                .iter()
                .map(|what| SignItem {
                    digest: what.digest.to_vec(),
                    context: what.context.clone(),
                })
                .collect();
            let answers = host::app_sign(self.me.sign.to_vec(), items)
                .await
                .map_err(note)?;
            if answers.len() != some.len() {
                return Err(Error::new("the vault's answer is not a signature for each"));
            }
            for (what, answer) in some.iter().zip(answers) {
                let sig = Sig::try_from(answer)
                    .map_err(|_| Error::new("the vault's answer is not a signature"))?;
                // (What the vault signed is checked as anybody checks it, before it goes anywhere.)
                if !keys::verify(&self.me, what, &sig) {
                    return Err(Error::new(format!(
                        "the vault's signature does not verify under the keys {} published",
                        name(self.me.account)
                    )));
                }
                signed.push(sig);
            }
        }
        Ok(signed)
    }

    pub async fn sign(&self, what: &ToSign) -> Result<Sig> {
        Ok(self.sign_all(std::slice::from_ref(what)).await?.remove(0))
    }

    /// The vault's secret for each slot, in order: ONE call for up to 256.
    /// (Each slot is of an envelope whose signature verified, and its
    /// one-time key is a point: `chat_core::seal::check`.)
    pub async fn secrets(&self, slots: &[&MySlot]) -> Result<Vec<[u8; 32]>> {
        let mut secrets = Vec::with_capacity(slots.len());
        for some in slots.chunks(MAX_APP_ITEMS) {
            let items = some
                .iter()
                .map(|slot| DecapItem {
                    eph: slot.eph.to_vec(),
                    context: slot.context.clone(),
                })
                .collect();
            let answers = host::app_decap(self.me.enc.to_vec(), items)
                .await
                .map_err(note)?;
            if answers.len() != some.len() {
                return Err(Error::new("the vault's answer is not a secret for each"));
            }
            for answer in answers {
                secrets.push(secret_of(answer)?);
            }
        }
        Ok(secrets)
    }

    pub async fn secret(&self, slot: &MySlot) -> Result<[u8; 32]> {
        Ok(self.secrets(&[slot]).await?.remove(0))
    }
}
