//! SEALED ROWS in the host's persistent tables.
//!
//! WHAT THE HOST (and whoever has the disk) SEES of a sealed table: rows
//! `{ key, value }`, where `key` is 16 bytes that say nothing without the
//! store secret ([`crate::seal::kept_under`]) and `value` is the row
//! sealed for that place ([`crate::seal::seal_row`], a fresh random nonce
//! for every write). So: how many rows a table has, and roughly how long
//! each is. Not whose they are, not what they are about.
//!
//! Nothing is found by range: a row is reached by its own key ([`get`]),
//! and a table that is needed whole is read whole ([`scan`]).
//!
//! A plugin declares its tables with [`sealed_table!`]:
//!
//! ```ignore
//! device_store::sealed_table!(Box, File);
//! let opened = device_store::secret::open("mail.store", || async {
//!     device_store::rows::wipe::<Box>().await?;
//!     device_store::rows::wipe::<File>().await
//! }).await?;
//! device_store::rows::put::<Box>(&opened.secret, &own_key, &plain).await?;
//! ```

use crate::rand;
use crate::seal::{kept_under, open_row, seal_row};
use crate::Secret;
use psibase_client_plugin::{Error, Page, Result, Row, Table};

/// The rows one page of a scan or a wipe asks the host for.
const PAGE: u32 = 100;

/// A table of sealed rows.
pub trait Sealed: Row<Key = Vec<u8>> {
    fn make(key: Vec<u8>, value: Vec<u8>) -> Self;
    fn parts(self) -> (Vec<u8>, Vec<u8>);
}

/// Declares persistent tables of sealed rows, each named as its type. (The
/// crate that says this depends on `psio` and `psibase_client_plugin`.)
#[macro_export]
macro_rules! sealed_table {
    ($($(#[$meta:meta])* $row:ident),* $(,)?) => { $(
        $(#[$meta])*
        #[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText)]
        pub struct $row {
            pub key: Vec<u8>,
            pub value: Vec<u8>,
        }
        psibase_client_plugin::table!($row, persistent, Vec<u8>, |row| row.key.clone());
        impl $crate::rows::Sealed for $row {
            fn make(key: Vec<u8>, value: Vec<u8>) -> Self {
                $row { key, value }
            }
            fn parts(self) -> (Vec<u8>, Vec<u8>) {
                (self.key, self.value)
            }
        }
    )* };
}

fn not_written(table: &str) -> Error {
    Error::new(format!(
        "the store on this device: a row of {table} cannot be written"
    ))
}

fn not_opening(table: &str) -> Error {
    Error::new(format!(
        "the store on this device: a row of {table} does not open"
    ))
}

/// The row with this key of its own, opened. None: there is none. A row
/// that does not open (changed on the device) is a failure, not an absence.
pub async fn get<T: Sealed>(secret: &Secret, own: &[u8]) -> Result<Option<Vec<u8>>> {
    let key = kept_under(secret.bytes(), T::NAME, own).to_vec();
    let Some(row) = Table::<T>::new().get(&key).await? else {
        return Ok(None);
    };
    let (_, value) = row.parts();
    open_row(secret.bytes(), T::NAME, &key, &value)
        .map(Some)
        .map_err(|_| not_opening(T::NAME))
}

/// Seals `plain` as the row with this key of its own (a row that was there is replaced).
pub async fn put<T: Sealed>(secret: &Secret, own: &[u8], plain: &[u8]) -> Result<()> {
    let key = kept_under(secret.bytes(), T::NAME, own).to_vec();
    let nonce = rand::bytes::<12>()?;
    let value =
        seal_row(secret.bytes(), T::NAME, &key, plain, &nonce).map_err(|_| not_written(T::NAME))?;
    Table::<T>::new().put(&T::make(key, value)).await
}

pub async fn erase<T: Sealed>(secret: &Secret, own: &[u8]) -> Result<()> {
    Table::<T>::new()
        .erase(&kept_under(secret.bytes(), T::NAME, own).to_vec())
        .await
}

/// Every row of the table that opens under this secret, a bounded page at
/// a time, in no order that means anything. (A row that does not open,
/// what an interrupted start-over left, is passed over.)
pub async fn scan<T: Sealed>(secret: &Secret) -> Result<Vec<Vec<u8>>> {
    let mut rows = Vec::new();
    let mut page = Page::first(PAGE);
    loop {
        let read = Table::<T>::new().range(page).await?;
        for edge in read.edges {
            let (key, value) = edge.node.parts();
            if let Ok(plain) = open_row(secret.bytes(), T::NAME, &key, &value) {
                rows.push(plain);
            }
        }
        if !read.page_info.has_next_page {
            return Ok(rows);
        }
        page = Page::after(PAGE, read.page_info.end_cursor);
    }
}

/// Empties the table: every row, whatever it was sealed under. (What
/// [`crate::secret::open`] is given to run before a new secret is written.)
pub async fn wipe<T: Sealed>() -> Result<()> {
    let table = Table::<T>::new();
    let mut keys = Vec::new();
    let mut page = Page::first(PAGE);
    loop {
        let read = table.range(page).await?;
        keys.extend(read.edges.into_iter().map(|edge| edge.node.parts().0));
        if !read.page_info.has_next_page {
            break;
        }
        page = Page::after(PAGE, read.page_info.end_cursor);
    }
    for key in keys {
        table.erase(&key).await?;
    }
    Ok(())
}
