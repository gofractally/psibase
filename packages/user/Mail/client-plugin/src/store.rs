//! The store on the device: persistent tables kept by the host, every row
//! sealed under the store key.
//!
//! WHAT THE HOST SEES of a sealed row `{ key, value }`: `key` is 16 bytes
//! of SHA-256(domain | store key | table | the row's own key), which says
//! nothing without the store key (not whose row, not which message);
//! `value` is `chat_core::store::seal_row` (AES-256-GCM, a fresh nonce for
//! every write, the table and the 16-byte key as AAD) of the row's pssz.
//! So nothing is found by range: a row is reached by its own key, and a
//! table is read whole at `open` (the rows that open under this key).
//!
//! | table | a row's own key | holds |
//! |---|---|---|
//! | `Device` (not sealed) | the account | this device's id: 16 random bytes |
//! | `Msg` | message id | a [`Stored`] message |
//! | `Env` | content id | the packed envelope as it came or went: what device sync serves |
//! | `Marks` | the entry's key | one entry of the marks map |
//! | `Draft` | draft id | a `DraftRec` |
//! | `Pin` | account | the pinned keys of an account |
//! | `Blob` | message id, index | an attachment's bytes, once fetched |
//! | `Meta` | a name | small things: which pointers were fetched, the settings as last read |

use crate::rand;
use chat_core::store::{open_row, seal_row};
use mail_core::wire::{Cid, Mail};
use psibase_client_plugin::{table, Error, Page, Result, Row, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

const DOMAIN_KEY: &[u8] = b"psibase mail/1/rowkey";
const SCAN_PAGE: u32 = 100;

/// This device's id, by account. Not sealed: it is random and says nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Device {
    pub user: String,
    pub id: Vec<u8>,
}
table!(Device, persistent, String, |row| row.user.clone());

pub trait Sealed: Row<Key = Vec<u8>> {
    fn make(key: Vec<u8>, value: Vec<u8>) -> Self;
    fn parts(self) -> (Vec<u8>, Vec<u8>);
}

macro_rules! sealed_table {
    ($($row:ident),* $(,)?) => { $(
        #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
        pub struct $row {
            pub key: Vec<u8>,
            pub value: Vec<u8>,
        }
        table!($row, persistent, Vec<u8>, |row| row.key.clone());
        impl Sealed for $row {
            fn make(key: Vec<u8>, value: Vec<u8>) -> Self {
                $row { key, value }
            }
            fn parts(self) -> (Vec<u8>, Vec<u8>) {
                (self.key, self.value)
            }
        }
    )* };
}

sealed_table!(Msg, Env, Marks, Draft, Pin, Blob, Meta);

pub mod code {
    pub const RECEIVED: u8 = 0;
    pub const SENDING: u8 = 1;
    pub const SENT: u8 = 2;
    pub const WAITING: u8 = 3;
    pub const FAILED: u8 = 4;
}

/// A message as this device keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Stored {
    pub mail: Mail,
    /// The envelopes it is in on this device (`Env`).
    pub cids: Vec<Cid>,
    /// The person's own message.
    pub mine: bool,
    /// When this device got or made it.
    pub at_ms: u64,
    /// One of [`code`].
    pub state: u8,
    pub note: String,
    /// It came or went over a direct channel.
    pub direct: bool,
    /// Readers it has not gone to yet: they had no key roots when it was sent.
    pub waiting: Vec<String>,
    /// The sender's keys were another version than the pinned one when it came.
    pub safety: bool,
}

/// What is pinned of an account: the version of its roots and the keys' print.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Pinned {
    pub account: String,
    pub version: u32,
    pub print: [u8; 32],
}

/// The pointers of the mailbox this device has dealt with (fetched, or
/// found to be nothing it keeps): not asked for again.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Fetched {
    pub ids: Vec<u64>,
}

fn place<T: Sealed>(store_key: &[u8; 32], own: &[u8]) -> Vec<u8> {
    mail_core::sha256(&[DOMAIN_KEY, store_key, T::NAME.as_bytes(), &[0], own])[..16].to_vec()
}

fn broken(table: &str, what: &str) -> Error {
    Error::new(format!("the store on this device: a row of {table} {what}"))
}

fn sealed<T: Sealed>(store_key: &[u8; 32], own: &[u8], plain: &[u8]) -> Result<T> {
    let key = place::<T>(store_key, own);
    let nonce = rand::bytes::<12>()?;
    let value = seal_row(store_key, T::NAME, &key, plain, &nonce).map_err(|_| broken(T::NAME, "cannot be written"))?;
    Ok(T::make(key, value))
}

/// The row with this key of its own, opened. None: there is none. A row
/// that does not open (changed on the device) is a failure, not an absence.
pub async fn get<T: Sealed>(store_key: &[u8; 32], own: &[u8]) -> Result<Option<Vec<u8>>> {
    let key = place::<T>(store_key, own);
    let Some(row) = Table::<T>::new().get(&key).await? else { return Ok(None) };
    let (_, value) = row.parts();
    open_row(store_key, T::NAME, &key, &value).map(Some).map_err(|_| broken(T::NAME, "does not open"))
}

pub async fn put<T: Sealed>(store_key: &[u8; 32], own: &[u8], plain: &[u8]) -> Result<()> {
    Table::<T>::new().put(&sealed::<T>(store_key, own, plain)?).await
}

pub async fn erase<T: Sealed>(store_key: &[u8; 32], own: &[u8]) -> Result<()> {
    Table::<T>::new().erase(&place::<T>(store_key, own)).await
}

/// Every row of the table that opens under this key (another account's
/// rows on the same device do not, and are passed over).
pub async fn scan<T: Sealed>(store_key: &[u8; 32]) -> Result<Vec<Vec<u8>>> {
    let mut rows = Vec::new();
    let mut page = Page::first(SCAN_PAGE);
    loop {
        let read = Table::<T>::new().range(page).await?;
        for edge in read.edges {
            let (key, value) = edge.node.parts();
            if let Ok(plain) = open_row(store_key, T::NAME, &key, &value) {
                rows.push(plain);
            }
        }
        if !read.page_info.has_next_page {
            return Ok(rows);
        }
        page = Page::after(SCAN_PAGE, read.page_info.end_cursor);
    }
}

/// What a view holds of an attachment between `attach` and `send`: its key and its chunks' names.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Token {
    pub key: [u8; 32],
    pub chunks: Vec<Cid>,
    pub packed: bool,
}
