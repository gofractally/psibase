//! THE STORE SECRET: 32 random bytes, made on this device, that the user's
//! vault seals for this app and this account (`host::app_seal`). The
//! sealed bytes are kept in a persistent table; the secret itself is only
//! ever in the plugin's memory.
//!
//! ONE VAULT OPENING PER PLUGIN START ([`open`]). A plugin opens its store
//! once and holds the [`Secret`] for as long as it runs; nothing here asks
//! the vault again.
//!
//! FOR THE APP'S OWN VIEWS ONLY. The host seals and opens an app's data
//! only for a request the app's own view made, or for a task of the
//! plugin's own; a plugin that serves ANOTHER app's request is refused
//! (`rust/psibase_broker/src/broker.rs`, `app_seal_call`), with the same
//! kind of failure (`host`) as a sealed secret that does not open. So
//! [`open`] does not ask at all for such a request ([`asked_by_own`]): it
//! fails, and nothing is erased. A plugin answers another app from a store
//! that is already open, or says that it cannot.
//!
//! STARTING OVER. The sealed secret does not open any more (`host`:
//! another vault, the account's key was changed): every row sealed under
//! it is lost with it. The app's tables are emptied (`wipe`), a new secret
//! is made and sealed, and the store is as on a device that never had one.
//! A LOCKED VAULT, NOBODY SIGNED IN, or any other failure is NOT that: the
//! failure is handed on and nothing is touched.
//!
//! A SECOND DEVICE of the account has nothing: it makes its own secret.

use crate::rand;
use psibase_client_plugin::{host, kind, rt, table, Error, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use zeroize::Zeroizing;

/// The store secret, in memory. It is wiped when dropped.
#[derive(Clone)]
pub struct Secret(Zeroizing<[u8; 32]>);

impl Secret {
    pub fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
    /// (For a test, and for a host that hands the secret over some other way.)
    pub fn from_bytes(bytes: [u8; 32]) -> Secret {
        Secret(Zeroizing::new(bytes))
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// The sealed secret, by the name it was sealed under. (The host keeps a
/// plugin's persistent tables per user and app: one row an account.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct DeviceStoreSecret {
    pub name: String,
    pub sealed: Vec<u8>,
}
table!(DeviceStoreSecret, persistent, String, |row| row
    .name
    .clone());

/// How a store was opened.
#[derive(Debug, Clone)]
pub struct Opened {
    pub secret: Secret,
    /// The secret was made now (a first use, or the store was started
    /// over): no row sealed before opens under it.
    pub new: bool,
}

/// Whether the running task serves the app's own view (or is a task of the
/// plugin's own): only then does the host seal and open the app's data.
pub fn asked_by_own() -> bool {
    let sender = rt::sender();
    sender.is_empty()
        || sender == psibase_client_plugin::envelope::HOST
        || sender == format!("{}/view", rt::service())
}

/// How often a secret another task made meanwhile is read instead.
const TRIES: usize = 3;

/// Opens the store sealed under `name` (the app's own name for it:
/// `host::is_seal_name`), making it where there is none.
///
/// `wipe` empties every table of rows sealed under the store's secret. It
/// is run before a new secret is written, and only then: on a first use
/// (where it finds nothing) and when the store is started over.
///
/// FAILS, with nothing changed: for a request of another app (see the
/// head); `vault-locked`; `not-signed-in`; whatever else the host says of
/// the sealing of a new secret.
pub async fn open<W, F>(name: &str, wipe: W) -> Result<Opened>
where
    W: Fn() -> F,
    F: std::future::Future<Output = Result<()>>,
{
    if !asked_by_own() {
        return Err(Error::new(
            "the store on this device is opened only for the app's own page: open the app once",
        ));
    }
    let table = Table::<DeviceStoreSecret>::new();
    for _ in 0..TRIES {
        let kept = table.get(&name.to_string()).await?;
        if let Some(row) = &kept {
            match host::app_open(name, row.sealed.clone()).await {
                Ok(bytes) => {
                    if let Ok(secret) = <[u8; 32]>::try_from(&bytes[..]) {
                        return Ok(Opened {
                            secret: Secret(Zeroizing::new(secret)),
                            new: false,
                        });
                    }
                    // (Not a secret of this crate's: as one that does not open.)
                }
                // It does not open: the store starts over.
                Err(error) if error.kind() == kind::HOST => {}
                Err(error) => return Err(error),
            }
        }
        wipe().await?;
        let secret = Zeroizing::new(rand::bytes::<32>()?);
        let sealed = host::app_seal(name, secret.to_vec()).await?;
        let row = DeviceStoreSecret {
            name: name.to_string(),
            sealed,
        };
        // (Another task of this plugin may have made one meanwhile: then that one is the store's.)
        if table.put_if(&row, kept.as_ref()).await? {
            return Ok(Opened {
                secret: Secret(secret),
                new: true,
            });
        }
    }
    Err(Error::new(
        "the store on this device: its secret keeps changing",
    ))
}
