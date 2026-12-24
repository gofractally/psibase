//! The store on the device: persistent tables kept by the host, every row
//! sealed under the identity's store key.
//!
//! WHAT THE HOST SEES. A row of a sealed table is `{ key, value }`:
//! - `key`: 16 bytes, the first of SHA-256("psibase chat/1/rowkey" | store
//!   key | table | the row's own key). Without the seed it says nothing: not
//!   which conversation, not which account, not whose row it is. (A
//!   conversation of two has a DERIVED id, so the id itself would say who
//!   talks to whom.) Two accounts on one device have unrelated keys.
//! - `value`: `chat_core::store::seal_row` (AES-256-GCM, a fresh random
//!   nonce for every write, the table and the 16-byte key as AAD) of the
//!   row's pssz, which holds the row's own key again.
//!
//! So nothing is found by range: a row is reached by its own key
//! ([`get`]), and the small tables that are needed whole are read whole
//! once, at `unlock` ([`scan`]: the rows that open under this key).
//!
//! | table | a row's own key | holds |
//! |---|---|---|
//! | `Device` (not sealed) | the account | this device's id: 16 random bytes |
//! | `Pin` | account, version | a pinned key row of an account: every version ever seen |
//! | `Conv` | conv | a conversation's head: title, last line, counts, flags |
//! | `Ops` | conv, seq | one signed membership operation of a group's log |
//! | `Chunk` | conv, n | messages `32n .. 32n+31` of a conversation |
//! | `Loc` | conv, message id | where a message is: its number in the conversation |
//! | `Env` | from, message id | the packed `Sealed` as it came (empty for what is not kept): the replay set, and what device sync sends |
//! | `Attach` | conv, message id, index | an attachment's bytes |
//! | `Pic` | conv, SHA-256 of the bytes | a group's picture that an operation of its log names |
//! | `State` | the entry's key | one entry of the last-writer-wins state map |
//! | `Held` | SHA-256 of the envelope | an envelope for a group not known yet |
//! | `Outbox` | message id | a sealed message no carrier has taken yet, or a message held until its recipient has a chat key |
//! | `Meta` | a name | `due`: the receipts owed |

use crate::rand;
use chat_core::keys::digest;
use chat_core::label::Label;
use chat_core::store::{open_row, seal_row};
use chat_core::wire::{Account, Entry, SignedOp};
use chat_core::{Id, Identity};
use psibase_client_plugin::{table, Error, Page, Result, Row, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The messages of one chunk.
pub const CHUNK: u32 = 32;
/// The rows one page of a scan asks the host for.
const SCAN_PAGE: u32 = 100;

/// This device's id, by account. Not sealed: it is needed before the seed
/// is, and it is random.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Device {
    pub user: String,
    pub id: Vec<u8>,
}
table!(Device, persistent, String, |row| row.user.clone());

/// A table of sealed rows.
pub trait Sealed: Row<Key = Vec<u8>> {
    fn make(key: Vec<u8>, value: Vec<u8>) -> Self;
    fn parts(self) -> (Vec<u8>, Vec<u8>);
}

macro_rules! sealed_table {
    ($($(#[$meta:meta])* $row:ident),* $(,)?) => { $(
        $(#[$meta])*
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

sealed_table!(Pin, Conv, Ops, Chunk, Loc, Env, Attach, State, Held, Outbox, Meta, Pic);

/// The 16 bytes a row is kept under.
fn place<T: Sealed>(identity: &Identity, own: &[u8]) -> Vec<u8> {
    let mut input = Vec::with_capacity(32 + T::NAME.len() + 1 + own.len());
    input.extend_from_slice(identity.store_key());
    input.extend_from_slice(T::NAME.as_bytes());
    input.push(0);
    input.extend_from_slice(own);
    digest(Label::RowKey, &input)[..16].to_vec()
}

fn broken(table: &str) -> Error {
    Error::new(format!(
        "the store on this device: a row of {table} cannot be written"
    ))
}

fn sealed<T: Sealed>(identity: &Identity, own: &[u8], plain: &[u8]) -> Result<T> {
    let key = place::<T>(identity, own);
    let nonce = rand::bytes::<12>()?;
    let value = seal_row(identity.store_key(), T::NAME, &key, plain, &nonce)
        .map_err(|_| broken(T::NAME))?;
    Ok(T::make(key, value))
}

/// The row with this key of its own, opened. None: there is none. A row
/// that does not open (changed on the device) is a failure, not an absence.
pub async fn get<T: Sealed>(identity: &Identity, own: &[u8]) -> Result<Option<Vec<u8>>> {
    let key = place::<T>(identity, own);
    let Some(row) = Table::<T>::new().get(&key).await? else {
        return Ok(None);
    };
    let (_, value) = row.parts();
    open_row(identity.store_key(), T::NAME, &key, &value)
        .map(Some)
        .map_err(|_| {
            Error::new(format!(
                "the store on this device: a row of {} does not open",
                T::NAME
            ))
        })
}

pub async fn put<T: Sealed>(identity: &Identity, own: &[u8], plain: &[u8]) -> Result<()> {
    Table::<T>::new()
        .put(&sealed::<T>(identity, own, plain)?)
        .await
}

pub async fn erase<T: Sealed>(identity: &Identity, own: &[u8]) -> Result<()> {
    Table::<T>::new().erase(&place::<T>(identity, own)).await
}

/// Every row of the table that opens under this identity's key (another
/// account's rows on the same device do not, and are passed over), a
/// bounded page at a time.
pub async fn scan<T: Sealed>(identity: &Identity) -> Result<Vec<Vec<u8>>> {
    let mut rows = Vec::new();
    let mut page = Page::first(SCAN_PAGE);
    loop {
        let read = Table::<T>::new().range(page).await?;
        for edge in read.edges {
            let (key, value) = edge.node.parts();
            if let Ok(plain) = open_row(identity.store_key(), T::NAME, &key, &value) {
                rows.push(plain);
            }
        }
        if !read.page_info.has_next_page {
            return Ok(rows);
        }
        page = Page::after(SCAN_PAGE, read.page_info.end_cursor);
    }
}

pub fn pack<T: psio::pssz::PsszPack<psio::Pssz>>(row: &T) -> Vec<u8> {
    psio::to_pssz(row)
}

pub fn unpack<T: psio::pssz::PsszUnpack<psio::Pssz> + psio::pssz::PsszPack<psio::Pssz>>(
    bytes: &[u8],
) -> Result<T> {
    psio::from_pssz::<T>(bytes)
        .map_err(|_| Error::new("the store on this device: a row is not what was written"))
}

// --------------------------------------------------------- the rows, plain

/// A pinned key row of an account.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct PinRow {
    pub account: Account,
    pub version: u32,
    pub enc: [u8; 33],
    pub sign: [u8; 33],
}

/// A conversation's head.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct ConvRow {
    pub id: Id,
    pub group: bool,
    /// The other account of a conversation of two.
    pub peer: Account,
    pub title: String,
    pub last_text: String,
    pub last_at_ms: u64,
    /// 0: none.
    pub last_from: Account,
    pub unread: u32,
    pub request: bool,
    pub safety: bool,
    /// A group the user is no longer a member of.
    pub left: bool,
    /// How many messages the conversation has (its next message's number).
    pub count: u32,
    /// Messages below this number were read.
    pub read: u32,
    /// How many operations of a group's log are kept.
    pub ops: u32,
}

/// A message's kinds and states, as stored.
pub mod code {
    pub const TEXT: u8 = 0;
    pub const MISSED: u8 = 1;
    pub const GROUP: u8 = 2;
    pub const SAFETY: u8 = 3;

    pub const SENDING: u8 = 0;
    pub const WAITING: u8 = 1;
    pub const SENT: u8 = 2;
    pub const DELIVERED: u8 = 3;
    pub const READ: u8 = 4;
    pub const FAILED: u8 = 5;

    // Of a row of the outbox only (never a line's state):
    /// NOT SEALED YET: a recipient has no chat key. The row's `bytes` are
    /// the packed `Message` itself (the row is sealed at rest like every
    /// row), and it is sealed and sent when the key appears. Its line is
    /// `WAITING`.
    pub const HELD: u8 = 6;
    /// A held message whose 30 days ran out, or that could not be sealed:
    /// still the packed `Message`. Its line is `FAILED`; `retry` holds it again.
    pub const HELD_FAILED: u8 = 7;
    /// ON ITS WAY OVER DIRECT CHANNELS: its frames were handed to the
    /// verified channels of every account in `to`, and each account's
    /// `Ack` takes that account out of `to`. Whoever is left after ten
    /// seconds, or when the channel closes, gets it by the mailbox
    /// (`SENDING`). Its line is `SENDING` meanwhile.
    pub const DIRECT: u8 = 8;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct AttMeta {
    pub name: String,
    pub mime: String,
    pub size: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Reacted {
    pub emoji: String,
    pub by: Vec<Account>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Msg {
    pub id: Id,
    pub from: Account,
    pub sent_ms: u64,
    pub kind: u8,
    pub text: String,
    pub reply_to: Option<Id>,
    pub reply_preview: Option<String>,
    pub attachments: Vec<AttMeta>,
    pub state: u8,
    pub note: String,
    pub reactions: Vec<Reacted>,
    /// A message of the user's own: who it was sealed to (the user aside),
    /// and who of them said it was stored, and read.
    pub to: Vec<Account>,
    pub delivered: Vec<Account>,
    pub read: Vec<Account>,
    /// Deleted for me: nothing of it is kept but its place.
    pub deleted: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct ChunkRow {
    pub messages: Vec<Msg>,
}

/// One operation of a group's log, with its place.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct OpRow {
    pub conv: Id,
    pub seq: u32,
    pub op: SignedOp,
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct StateRow {
    pub entry: Entry,
}

/// A group's picture: bytes whose SHA-256 and size an operation of the
/// group's log names. (The row says which, so that the table can be read
/// whole at `unlock`: which pictures are here.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct PicRow {
    pub conv: Id,
    pub hash: [u8; 32],
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// An envelope that could not be placed yet.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct HeldRow {
    pub at_ms: u64,
    pub bytes: Vec<u8>,
}

/// A sealed message of the user's that no carrier has taken yet.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct OutRow {
    pub id: Id,
    pub conv: Id,
    /// The accounts it goes to (the user aside) that have not said they
    /// have it (a direct channel's `Ack` takes an account out).
    pub to: Vec<Account>,
    /// The packed `Sealed`; of a row that is `HELD` or `HELD_FAILED`, the
    /// packed `Message` that is not sealed yet (NEVER handed to a carrier).
    pub bytes: Vec<u8>,
    /// `code::SENDING`, `WAITING`, `FAILED`, `HELD`, `HELD_FAILED` or `DIRECT`.
    pub state: u8,
    /// It is a line of the conversation (a text): its state is shown there.
    pub shown: bool,
    pub at_ms: u64,
}

/// Receipts owed to one account for messages of one conversation.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct DueRow {
    pub conv: Id,
    pub to: Account,
    pub delivered: Vec<Id>,
    pub read: Vec<Id>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct DueRows {
    pub rows: Vec<DueRow>,
}

// ------------------------------------------------------- keys of their own

pub fn key_pin(account: Account, version: u32) -> Vec<u8> {
    [&account.to_le_bytes()[..], &version.to_le_bytes()[..]].concat()
}
pub fn key_ops(conv: &Id, seq: u32) -> Vec<u8> {
    [&conv[..], &seq.to_le_bytes()[..]].concat()
}
pub fn key_chunk(conv: &Id, n: u32) -> Vec<u8> {
    [&conv[..], &n.to_le_bytes()[..]].concat()
}
pub fn key_loc(conv: &Id, id: &Id) -> Vec<u8> {
    [&conv[..], &id[..]].concat()
}
pub fn key_env(from: Account, id: &Id) -> Vec<u8> {
    [&from.to_le_bytes()[..], &id[..]].concat()
}
pub fn key_attach(conv: &Id, id: &Id, index: u32) -> Vec<u8> {
    [&conv[..], &id[..], &index.to_le_bytes()[..]].concat()
}
pub fn key_pic(conv: &Id, hash: &[u8; 32]) -> Vec<u8> {
    [&conv[..], &hash[..]].concat()
}
pub fn key_held(bytes: &[u8]) -> Vec<u8> {
    digest(Label::Held, bytes).to_vec()
}
pub const META_DUE: &[u8] = b"due";
/// The read receipts that wait for the user's next word in their conversation (`engine::owe_read`): `DueRows`.
pub const META_READS: &[u8] = b"reads";

#[cfg(test)]
mod tests {
    use super::*;
    use chat_core::keys::sha256;

    // A device keeps rows whose places and keys were made under these two
    // labels: by their texts as they are written here, and SHA-256.

    #[test]
    fn a_rows_place_is_under_the_rowkey_label() {
        let identity = Identity::from_seed(&[1; 32], b"a chain");
        let input = [
            &b"psibase chat/1/rowkey"[..],
            identity.store_key(),
            b"Meta\0",
            META_DUE,
        ]
        .concat();
        assert_eq!(place::<Meta>(&identity, META_DUE), sha256(&input)[..16]);
    }

    #[test]
    fn a_held_envelopes_key_is_under_the_held_label() {
        let input = [&b"psibase chat/1/held"[..], b"an envelope"].concat();
        assert_eq!(key_held(b"an envelope"), sha256(&input));
    }
}
