//! WHAT IS KEPT ON THE DEVICE of what was read in members' files, so that
//! a start reads from the files only what it does not hold or what
//! changed: the stored bytes of each part of a member's file of a team
//! (`t/<team>/<n>`), and of each picture (`f/<team>/<id>`), AS THEIR OWNER
//! STORES THEM (sealed with the team's secret), in the shared store on
//! the device (`device_store`).
//!
//! NO SECRET IS KEPT: not a team's, and nothing a team's secret opened.
//! What is kept opens only with the team's secret, which the plugin has
//! from the person's own record at each start, as before.
//!
//! PER ACCOUNT, and saying nothing in the clear. The store's secret is
//! sealed by the person's vault for this app and this account
//! (`device_store::secret`), and the host keeps a plugin's tables for
//! each account apart. A row is kept under 16 bytes made from that secret
//! and the row's own key (`seal::kept_under`), and is sealed under the
//! secret for its place with fresh randomness (`rows::put`). So the table
//! shows how many rows there are and about how long each is: not a team,
//! not an account, not which kind of row, and not the stored bytes
//! themselves (which are in their owner's files for anybody to read, so
//! that a row holding them in the clear would say whose files this
//! account reads: who is in which team).
//!
//! ONE TABLE, three kinds of row, by the row's own key:
//!
//!   a part       `0 | the owner's account number | the part's number |
//!                the team`: the part's stored bytes
//!   a file       `1 | the owner's account number | the team`: the id of
//!                each part of the file that is kept (0, 1, 2… without a
//!                gap) and the id the folder had when they were read
//!                ([`File`])
//!   a picture    `2 | the author's account number | the picture | the
//!                team`: the picture's stored bytes
//!
//! Accounts are their NUMBERS.
//!
//! A FILE'S ROW NAMES EACH KEPT PART BY ITS ID, and is written after
//! them. The folder's id it holds is believed only where every kept part
//! IS the one the row names: then a folder that still has that id means
//! that every kept part is what its owner stores. A part's row that is
//! another (a write the device did not take, or one it took after the
//! file's row) makes the folder's id unknown: the folder is listed then,
//! and each kept part is compared with the list by its own id. So a part
//! the person stores themself needs no word in the file's row first: it
//! is another than the row names.
//!
//! THE DEVICE IS NOT WHAT IS TRUE. Whatever it does not give (a row that
//! is not there, one that does not open, a host that keeps nothing) is
//! simply not kept and is read from its owner's files; and nothing fails
//! because a row could not be written.

use device_store::{rows, Secret};
use ipfs_client_api::apps::ID_BYTES;
use psibase_client_plugin::Result;
use psio::{PsszPack, PsszUnpack, ToPsszSchema};

device_store::sealed_table!(
    /// What is kept: see this file's head.
    Kept
);

/// The name the store's secret is sealed under by the person's vault.
pub const STORE: &str = "teams.store";

/// A content id as Files answers it (`ipfs_client_api::apps`): of a file,
/// or of a folder as stored.
pub type Id = [u8; ID_BYTES];

/// The content id of a file of these bytes. An app's file is one chunk
/// (`apps::MAX_FILE`): version 1, the codec 0x55, sha2-256 (0x12), 32,
/// and the SHA-256 of the bytes. So whoever holds a file's stored bytes
/// knows its id without asking.
pub fn id_of(stored: &[u8]) -> Id {
    let mut id = [0u8; ID_BYTES];
    id[..4].copy_from_slice(&[1, 0x55, 0x12, 0x20]);
    id[4..].copy_from_slice(&psibase_app_keys::sha256(stored));
    id
}

const PART: u8 = 0;
const FILE: u8 = 1;
const PICTURE: u8 = 2;

fn part_key(team: &str, account: u64, n: usize) -> Vec<u8> {
    let mut key = vec![PART];
    key.extend_from_slice(&account.to_le_bytes());
    key.extend_from_slice(&(n as u64).to_le_bytes());
    key.extend_from_slice(team.as_bytes());
    key
}

fn file_key(team: &str, account: u64) -> Vec<u8> {
    let mut key = vec![FILE];
    key.extend_from_slice(&account.to_le_bytes());
    key.extend_from_slice(team.as_bytes());
    key
}

/// (`picture`: 32 bytes, `is_id`.)
fn picture_key(team: &str, account: u64, picture: &str) -> Vec<u8> {
    let mut key = vec![PICTURE];
    key.extend_from_slice(&account.to_le_bytes());
    key.extend_from_slice(picture.as_bytes());
    key.extend_from_slice(team.as_bytes());
    key
}

/// A file's row.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
struct FileRow {
    /// The id the file's folder had when the kept parts were read: 36
    /// bytes. Empty: not known (the person began a part there since, and
    /// a storing answers no folder's id).
    folder: Vec<u8>,
    /// The ids of the parts 0, 1, 2… that are kept, as they were then: 36 bytes each.
    parts: Vec<u8>,
}

/// What the device keeps of a member's file of a team.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct File {
    /// The id the file's folder had when the parts were read. None: not
    /// known, or not said of these parts.
    pub folder: Option<Id>,
    /// Its parts 0, 1, 2…: the id of each ([`id_of`]) and its stored bytes.
    pub parts: Vec<(Id, Vec<u8>)>,
}

/// Empties the table: what [`device_store::secret::open`] runs before a new secret is written.
pub async fn wipe() -> Result<()> {
    rows::wipe::<Kept>().await
}

/// What the device keeps of `account`'s file of the team. A part that the
/// device does not give ends it there; and where a part is not the one the
/// file's row names, or is not there, the folder's id is not known.
pub async fn file(store: &Secret, team: &str, account: u64) -> File {
    let row = rows::get::<Kept>(store, &file_key(team, account)).await;
    let Some(row) = row
        .ok()
        .flatten()
        .and_then(|row| psio::from_pssz::<FileRow>(&row).ok())
    else {
        return File::default();
    };
    let mut folder = Id::try_from(&row.folder[..]).ok();
    let mut parts = Vec::new();
    for (n, named) in row.parts.chunks(ID_BYTES).enumerate() {
        match rows::get::<Kept>(store, &part_key(team, account, n)).await {
            Ok(Some(part)) => {
                let id = id_of(&part);
                // (Not the part the row speaks of: the folder's id says nothing of it.)
                if id[..] != *named {
                    folder = None;
                }
                parts.push((id, part));
            }
            _ => {
                return File {
                    folder: None,
                    parts,
                }
            }
        }
    }
    File { folder, parts }
}

/// Keeps the stored bytes of part `n` of `account`'s file.
pub async fn put_part(store: &Secret, team: &str, account: u64, n: usize, stored: &[u8]) {
    let _ = rows::put::<Kept>(store, &part_key(team, account, n), stored).await;
}

/// Says of `account`'s file that its parts 0, 1, 2… with the ids `parts`
/// are kept, as they were when its folder had the id `folder` (none: not
/// known). WRITTEN AFTER THE PARTS it speaks of.
pub async fn put_file(
    store: &Secret,
    team: &str,
    account: u64,
    folder: Option<&Id>,
    parts: impl Iterator<Item = Id>,
) {
    let row = FileRow {
        folder: folder.map(|id| id.to_vec()).unwrap_or_default(),
        parts: parts.flatten().collect(),
    };
    let _ = rows::put::<Kept>(store, &file_key(team, account), &psio::to_pssz(&row)).await;
}

/// The stored bytes of a picture of `account`'s, where they are kept.
pub async fn picture(store: &Secret, team: &str, account: u64, picture: &str) -> Option<Vec<u8>> {
    rows::get::<Kept>(store, &picture_key(team, account, picture))
        .await
        .ok()
        .flatten()
}

pub async fn put_picture(store: &Secret, team: &str, account: u64, picture: &str, stored: &[u8]) {
    let _ = rows::put::<Kept>(store, &picture_key(team, account, picture), stored).await;
}

/// A picture its owner took out is kept no longer.
pub async fn erase_picture(store: &Secret, team: &str, account: u64, picture: &str) {
    let _ = rows::erase::<Kept>(store, &picture_key(team, account, picture)).await;
}
