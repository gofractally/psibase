//! SEALED ROWS in the host's persistent tables.
//!
//! WHAT THE HOST (and whoever has the disk) SEES of a sealed table: rows
//! `{ key, value }`, where `key` is 16 bytes that say nothing without the
//! store secret ([`crate::seal::kept_under`]) and `value` is the row
//! sealed for that place ([`crate::seal::seal_row`], a fresh random nonce
//! for every write). So: how many rows a table has, and roughly how long
//! each is. Not whose they are, not what they are about.
//!
//! A ROW'S OWN KEY IS SEALED IN THE ROW, before what the row holds: `u16
//! LE of the key's length | the key | what the row holds` is what is
//! sealed. The device still sees the 16 bytes and no more. So a row that
//! was read without its key being known (a page of the table) says which
//! row it is, and it is taken only as the row of the place it was answered
//! under: a row whose own key is not the one that place is made from is
//! not a row ([`opened`]).
//!
//! Nothing is found by range. A row is reached by its own key ([`get`]:
//! one ask of the host a row). A table that is needed whole is read whole,
//! a page of the host's at a time ([`all`]: each row with its own key, one
//! ask of the host for every [`PAGE`] rows; [`scan`]: the same without the
//! keys). Whoever needs many rows at a start reads the table once with
//! [`all`] and looks them up in memory.
//!
//! A ROW THAT TWO MAY WRITE (two tasks of the plugin, two pages of the
//! person's on one device) is written with [`seen`] and [`put_if`]: only
//! over what was looked at, so that neither's write is lost.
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
use crate::seal::{kept_under, open_row, seal_row, MAX_OWN, MAX_PLAIN};
use crate::Secret;
use psibase_client_plugin::{Error, Page, Result, Row, Table};

/// The rows one page of a read of the whole table, or of a wipe, asks the host for.
pub const PAGE: u32 = 100;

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

/// What is sealed as a row: its own key, then what it holds.
fn with_key(own: &[u8], plain: &[u8]) -> Vec<u8> {
    let mut sealed = Vec::with_capacity(2 + own.len() + plain.len());
    sealed.extend_from_slice(&(own.len() as u16).to_le_bytes());
    sealed.extend_from_slice(own);
    sealed.extend_from_slice(plain);
    sealed
}

/// A row the host answered under `key`, opened: its own key and what it
/// holds. None: it does not open under this secret at that place, or it is
/// not the row of that place (its own key is not the one `key` is made
/// from: whatever sealed it, it was not [`put`] there).
fn opened<T: Sealed>(secret: &Secret, key: &[u8], value: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let sealed = open_row(secret.bytes(), T::NAME, key, value).ok()?;
    let length = u16::from_le_bytes(sealed.get(..2)?.try_into().ok()?) as usize;
    let own = sealed.get(2..2 + length)?;
    if kept_under(secret.bytes(), T::NAME, own)[..] != *key {
        return None;
    }
    Some((own.to_vec(), sealed[2 + length..].to_vec()))
}

/// The row with this key of its own, opened. None: there is none. A row
/// that does not open (changed on the device) is a failure, not an absence.
pub async fn get<T: Sealed>(secret: &Secret, own: &[u8]) -> Result<Option<Vec<u8>>> {
    let key = kept_under(secret.bytes(), T::NAME, own).to_vec();
    let Some(row) = Table::<T>::new().get(&key).await? else {
        return Ok(None);
    };
    let (_, value) = row.parts();
    // (The row of this place: its own key is the one the place is made from.)
    opened::<T>(secret, &key, &value)
        .map(|(_, plain)| Some(plain))
        .ok_or_else(|| not_opening(T::NAME))
}

/// `plain` sealed as the row with this key of its own, for its place. The
/// key is at most [`MAX_OWN`] bytes and `plain` at most [`MAX_PLAIN`]:
/// more of either fails.
fn sealed<T: Sealed>(secret: &Secret, own: &[u8], plain: &[u8]) -> Result<T> {
    if own.len() > MAX_OWN || plain.len() > MAX_PLAIN {
        return Err(not_written(T::NAME));
    }
    let key = kept_under(secret.bytes(), T::NAME, own).to_vec();
    let nonce = rand::bytes::<12>()?;
    let value = seal_row(secret.bytes(), T::NAME, &key, &with_key(own, plain), &nonce)
        .map_err(|_| not_written(T::NAME))?;
    Ok(T::make(key, value))
}

/// Seals `plain` as the row with this key of its own (a row that was there
/// is replaced). The key is at most [`MAX_OWN`] bytes and `plain` at most
/// [`MAX_PLAIN`]: more of either fails, and nothing is written.
pub async fn put<T: Sealed>(secret: &Secret, own: &[u8], plain: &[u8]) -> Result<()> {
    Table::<T>::new()
        .put(&sealed::<T>(secret, own, plain)?)
        .await
}

/// WHAT THE DEVICE HELD AT A ROW'S PLACE when it was looked at ([`seen`]):
/// the row as it was kept there, or that there was none.
pub struct Seen<T>(Option<T>);

/// The row with this key of its own FOR A WRITE THAT DEPENDS ON IT: what
/// it holds, and what the device held at its place ([`put_if`] writes only
/// over that).
///
/// What it holds is none where there is no row, AND where what is there is
/// no row of this store's (it does not open, or it is not the row of that
/// place): that is nobody's word, and a [`put_if`] over what was seen
/// replaces it. ([`get`] fails on such a thing: it has nothing to write.)
pub async fn seen<T: Sealed>(secret: &Secret, own: &[u8]) -> Result<(Option<Vec<u8>>, Seen<T>)> {
    let place = kept_under(secret.bytes(), T::NAME, own).to_vec();
    let Some(row) = Table::<T>::new().get(&place).await? else {
        return Ok((None, Seen(None)));
    };
    let (key, value) = row.parts();
    // (The row of THE PLACE THAT WAS ASKED, as `get` has it, whatever place the answered row says
    // it is of: a whole row of the store's copied to this slot opens at its own place, not here.)
    let plain = opened::<T>(secret, &place, &value).map(|(_, plain)| plain);
    Ok((plain, Seen(Some(T::make(key, value)))))
}

/// Seals `plain` as the row with this key of its own ONLY IF the device
/// still holds at its place what was seen there. False: it holds something
/// else by now (another task of the plugin, or another page of the
/// person's, wrote meanwhile) and nothing was written: whoever writes
/// looks again ([`seen`]). The bounds are [`put`]'s.
pub async fn put_if<T: Sealed>(
    secret: &Secret,
    own: &[u8],
    plain: &[u8],
    seen: &Seen<T>,
) -> Result<bool> {
    Table::<T>::new()
        .put_if(&sealed::<T>(secret, own, plain)?, seen.0.as_ref())
        .await
}

pub async fn erase<T: Sealed>(secret: &Secret, own: &[u8]) -> Result<()> {
    Table::<T>::new()
        .erase(&kept_under(secret.bytes(), T::NAME, own).to_vec())
        .await
}

/// EVERY ROW OF THE TABLE, EACH WITH ITS OWN KEY (the key, then what the
/// row holds), read a page of the host's at a time: one ask of the host
/// for every [`PAGE`] rows, where [`get`] is one ask a row. In no order
/// that means anything.
///
/// A ROW THAT IS NOT ONE ENDS NOTHING BUT ITSELF: what does not open under
/// this secret (changed on the device; what an interrupted start-over
/// left) and what is not the row of the place it was answered under is
/// passed over, and every other row is answered.
pub async fn all<T: Sealed>(secret: &Secret) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
    let mut rows = Vec::new();
    let mut page = Page::first(PAGE);
    loop {
        let read = Table::<T>::new().range(page).await?;
        for edge in read.edges {
            let (key, value) = edge.node.parts();
            if let Some(row) = opened::<T>(secret, &key, &value) {
                rows.push(row);
            }
        }
        if !read.page_info.has_next_page {
            return Ok(rows);
        }
        page = Page::after(PAGE, read.page_info.end_cursor);
    }
}

/// What every row of the table holds, without the rows' keys: [`all`]'s
/// rows, read the same way.
pub async fn scan<T: Sealed>(secret: &Secret) -> Result<Vec<Vec<u8>>> {
    Ok(all::<T>(secret)
        .await?
        .into_iter()
        .map(|(_, plain)| plain)
        .collect())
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
