//! WHAT IS KEPT ON THE DEVICE. First, of what was read in members' files, so that
//! a start reads from the files only what it does not hold or what
//! changed: the stored bytes of each part of a member's file of a team
//! (`t/<team>/<n>`), of each part of what one of two teammates wrote to
//! the other alone (`d/<team>/<to>/<n>`, where the person is one of the
//! two), and of each picture (`f/<team>/<id>`), AS THEIR OWNER STORES
//! THEM (sealed with the team's secret, or with the secret of the two),
//! in the shared store on the device (`device_store`).
//!
//! NO SECRET IS KEPT: not a team's, not that of two teammates, and
//! nothing either opened. What is kept of a team's files opens only with
//! the team's secret, which the plugin has from the person's own record
//! at each start, as before; what one wrote to the other opens only with
//! the secret in the part's own box, which the person's vault opens at
//! each start.
//!
//! PER ACCOUNT, and saying nothing in the clear. The store's secret is
//! sealed by the person's vault for this app and this account
//! (`device_store::secret`), and the host keeps a plugin's tables for
//! each account apart. A row is kept under 16 bytes made from that secret
//! and the row's own key (`seal::kept_under`), and is sealed under the
//! secret for its place with fresh randomness (`rows::put`). So a table
//! shows how many rows there are and about how long each is: not a team,
//! not an account, and not the stored bytes themselves (which are in
//! their owner's files for anybody to read, so that a row holding them in
//! the clear would say whose files this account reads: who is in which
//! team).
//!
//! THREE TABLES. THE MEMBERS' FILES ([`Kept`]), by the row's own key. Of a
//! member's file of a team ([`Of::Member`]):
//!
//!   a part       `0 | the owner's account number | the part's number |
//!                the team`: the part's stored bytes
//!   a file       `1 | the owner's account number | the team`: the id of
//!                each part of the file that is kept (0, 1, 2… without a
//!                gap) and the id the folder had when they were read
//!                ([`File`])
//!
//! and of what one of two wrote to the other ([`Of::Direct`]), the same
//! two kinds:
//!
//!   a part       `2 | the writer's account number | the other's | the
//!                part's number | the team`
//!   a file       `3 | the writer's account number | the other's | the
//!                team`
//!
//! and THE PICTURES ([`Pictures`]):
//!
//!   a picture    `the author's account number | the picture | the team`:
//!                the picture's stored bytes
//!
//! and HOW FAR THE PERSON HAS READ EACH CONVERSATION ([`Marks`]), which is
//! nobody's file: it is on this device and nowhere else.
//!
//!   a channel    `0 | the length of the channel's id (u32) | the
//!                channel's id | the team`
//!   a teammate   `1 | the teammate's account number | the team`: the
//!                conversation of the person and that teammate alone
//!
//! each holding, for every author, the latest time of a message of theirs
//! that the person viewed ([`MarksRow`]). Sealed as the rest is, so the
//! table shows in how many conversations the person read, and not in
//! which, nor in which team, nor whose reading it is.
//!
//! Accounts are their NUMBERS.
//!
//! THE MEMBERS' FILES ARE READ FROM THE DEVICE ONCE, WHOLE, when the store
//! is opened ([`read`]): the table a page of the host's at a time
//! (`rows::all`: one ask of the device for every hundred rows, each row
//! answered with its own key), where a row by its key is one ask each.
//! What a start needs of it is then found in memory ([`file`]), and the
//! device is not asked for a row of that table again while the plugin
//! runs. THE PICTURES ARE A TABLE OF THEIR OWN FOR THAT: a picture's row
//! is as large as its file, a part is full at 8 KiB, and a page is a number
//! of rows; a picture is asked for by its key when it is shown, one ask.
//! So whoever has the device sees which rows are pictures, and how many.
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
//! THE DEVICE IS NOT WHAT IS TRUE OF THE FILES. Whatever it does not give
//! of them (a row that is not there, one that does not open, a host that
//! keeps nothing) is simply not kept and is read from its owner's files;
//! and nothing fails because such a row could not be written.
//!
//! HOW FAR THE PERSON READ IS ONLY HERE, so there the device is what is
//! known, and a device that does not answer is a failure and not a guess
//! ([`marks`], [`put_marks`] fail). TWO MAY WRITE A CONVERSATION'S ROW (two
//! pages of the person's on this device): it is written only over what
//! was seen there (`rows::put_if`), and whoever finds it another looks
//! again. What is at its place and is no row of this store holds nothing
//! and is written over (`rows::seen`). A STORE THAT IS STARTED OVER (its
//! secret opens no more: [`wipe`]) HAS NO READING LEFT: everything that
//! somebody else wrote waits for the person again.

use device_store::{rows, Secret};
use ipfs_client_api::apps::{id_of, ID_BYTES};
use psibase_client_plugin::Result;
use psio::{PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::BTreeMap;

device_store::sealed_table!(
    /// What is kept of the members' files: see this file's head.
    Kept,
    /// The pictures that are kept: see this file's head.
    Pictures,
    /// How far the person has read each conversation: see this file's head.
    Marks
);

/// THE ROWS OF THE MEMBERS' FILES AS THE DEVICE GAVE THEM when the store
/// was opened ([`read`]), each by its own key.
pub type Rows = BTreeMap<Vec<u8>, Vec<u8>>;

/// The name the store's secret is sealed under by the person's vault.
pub const STORE: &str = "teams.store";

/// A content id as Files answers it (`ipfs_client_api::apps`): of a file,
/// or of a folder as stored. A FILE's is made from its stored bytes by
/// Files' own definition (`apps::id_of`), so whoever holds a file's
/// stored bytes knows its id without asking.
pub type Id = [u8; ID_BYTES];

const PART: u8 = 0;
const FILE: u8 = 1;
const DIRECT_PART: u8 = 2;
const DIRECT_FILE: u8 = 3;

const CHANNEL: u8 = 0;
const WITH: u8 = 1;

/// A CONVERSATION WHOSE READING IS KEPT: a channel by its id, or the one
/// of the person and a teammate alone by the teammate's number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conversation<'a> {
    Channel(&'a str),
    With(u64),
}

fn marks_key(team: &str, conversation: Conversation) -> Vec<u8> {
    let mut key = match conversation {
        Conversation::Channel(id) => {
            let mut key = vec![CHANNEL];
            key.extend_from_slice(&(id.len() as u32).to_le_bytes());
            key.extend_from_slice(id.as_bytes());
            key
        }
        Conversation::With(number) => {
            let mut key = vec![WITH];
            key.extend_from_slice(&number.to_le_bytes());
            key
        }
    };
    key.extend_from_slice(team.as_bytes());
    key
}

/// A conversation is read as far as `at_ms` of what `author` wrote in it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
struct Upto {
    author: u64,
    at_ms: u64,
}

/// A row of [`Marks`]: how far a conversation was read, for each author.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
struct MarksRow {
    upto: Vec<Upto>,
}

/// What the device held at a conversation's row when it was looked at ([`marks`]).
pub struct SeenMarks(rows::Seen<Marks>);

/// A FILE OF PARTS THAT IS KEPT, by whose it is. Accounts are their numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of<'a> {
    /// `account`'s file of the team.
    Member { team: &'a str, account: u64 },
    /// What `from` wrote to `to` alone, in the team.
    Direct { team: &'a str, from: u64, to: u64 },
}

impl Of<'_> {
    /// The row's kind, whose file it is, and the team.
    fn key(&self, member: u8, direct: u8) -> (Vec<u8>, &str) {
        match *self {
            Of::Member { team, account } => {
                let mut key = vec![member];
                key.extend_from_slice(&account.to_le_bytes());
                (key, team)
            }
            Of::Direct { team, from, to } => {
                let mut key = vec![direct];
                key.extend_from_slice(&from.to_le_bytes());
                key.extend_from_slice(&to.to_le_bytes());
                (key, team)
            }
        }
    }
    fn part_key(&self, n: usize) -> Vec<u8> {
        let (mut key, team) = self.key(PART, DIRECT_PART);
        key.extend_from_slice(&(n as u64).to_le_bytes());
        key.extend_from_slice(team.as_bytes());
        key
    }
    fn file_key(&self) -> Vec<u8> {
        let (mut key, team) = self.key(FILE, DIRECT_FILE);
        key.extend_from_slice(team.as_bytes());
        key
    }
}

/// (`picture`: 32 bytes, `is_id`.)
fn picture_key(team: &str, account: u64, picture: &str) -> Vec<u8> {
    let mut key = account.to_le_bytes().to_vec();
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

/// Empties the three tables: what [`device_store::secret::open`] runs before a new secret is written.
pub async fn wipe() -> Result<()> {
    rows::wipe::<Kept>().await?;
    rows::wipe::<Pictures>().await?;
    rows::wipe::<Marks>().await
}

/// HOW FAR THE CONVERSATION WAS READ as the device holds it (an author's
/// number -> the latest time of a message of theirs that was viewed), and
/// what the device held at its row, for a write that depends on it
/// ([`put_marks`]). No row, what is no row of this store, and a row that
/// does not read as one: nothing was read. A device that does not answer
/// FAILS.
pub async fn marks(
    store: &Secret,
    team: &str,
    conversation: Conversation<'_>,
) -> Result<(BTreeMap<u64, u64>, SeenMarks)> {
    let (plain, seen) = rows::seen::<Marks>(store, &marks_key(team, conversation)).await?;
    let marks = plain
        .and_then(|plain| psio::from_pssz::<MarksRow>(&plain).ok())
        .map(|row| row.upto.iter().map(|u| (u.author, u.at_ms)).collect())
        .unwrap_or_default();
    Ok((marks, SeenMarks(seen)))
}

/// Says how far the conversation was read ONLY OVER WHAT WAS SEEN at its
/// row ([`marks`]). False: the device holds something else there by now,
/// and nothing was written.
pub async fn put_marks(
    store: &Secret,
    team: &str,
    conversation: Conversation<'_>,
    marks: &BTreeMap<u64, u64>,
    seen: &SeenMarks,
) -> Result<bool> {
    let row = MarksRow {
        upto: marks
            .iter()
            .map(|(author, at_ms)| Upto {
                author: *author,
                at_ms: *at_ms,
            })
            .collect(),
    };
    let key = marks_key(team, conversation);
    rows::put_if::<Marks>(store, &key, &psio::to_pssz(&row), &seen.0).await
}

/// EVERYTHING THE DEVICE KEEPS OF THE MEMBERS' FILES, read once and whole:
/// the table a page of the host's at a time, each row with its own key
/// (`rows::all`). A device that does not give it keeps nothing.
pub async fn read(store: &Secret) -> Rows {
    rows::all::<Kept>(store)
        .await
        .map(|rows| rows.into_iter().collect())
        .unwrap_or_default()
}

/// What the device kept of a file of parts, FROM WHAT WAS READ OF IT
/// ([`read`]): the device is not asked. A part that the device did not
/// give ends it there; and where a part is not the one the file's row
/// names, or is not there, the folder's id is not known.
pub fn file(rows: &Rows, of: Of) -> File {
    let Some(row) = rows
        .get(&of.file_key())
        .and_then(|row| psio::from_pssz::<FileRow>(row).ok())
    else {
        return File::default();
    };
    let mut folder = Id::try_from(&row.folder[..]).ok();
    let mut parts = Vec::new();
    for (n, named) in row.parts.chunks(ID_BYTES).enumerate() {
        match rows.get(&of.part_key(n)) {
            Some(part) => {
                let id = id_of(part);
                // (Not the part the row speaks of: the folder's id says nothing of it.)
                if id[..] != *named {
                    folder = None;
                }
                parts.push((id, part.clone()));
            }
            None => {
                return File {
                    folder: None,
                    parts,
                }
            }
        }
    }
    File { folder, parts }
}

/// The file is held in memory now, as it was read: its rows are dropped
/// from what was read of the device (which says nothing the plugin does
/// not hold, and would say what the device kept BEFORE whatever is stored
/// there from here on).
pub fn held(rows: &mut Rows, of: Of) {
    rows.remove(&of.file_key());
    let mut n = 0;
    while rows.remove(&of.part_key(n)).is_some() {
        n += 1;
    }
}

/// Keeps the stored bytes of part `n` of the file.
pub async fn put_part(store: &Secret, of: Of<'_>, n: usize, stored: &[u8]) {
    let _ = rows::put::<Kept>(store, &of.part_key(n), stored).await;
}

/// Says of the file that its parts 0, 1, 2… with the ids `parts` are
/// kept, as they were when its folder had the id `folder` (none: not
/// known). WRITTEN AFTER THE PARTS it speaks of.
pub async fn put_file(
    store: &Secret,
    of: Of<'_>,
    folder: Option<&Id>,
    parts: impl Iterator<Item = Id>,
) {
    let row = FileRow {
        folder: folder.map(|id| id.to_vec()).unwrap_or_default(),
        parts: parts.flatten().collect(),
    };
    let _ = rows::put::<Kept>(store, &of.file_key(), &psio::to_pssz(&row)).await;
}

/// The stored bytes of a picture of `account`'s, where they are kept.
pub async fn picture(store: &Secret, team: &str, account: u64, picture: &str) -> Option<Vec<u8>> {
    rows::get::<Pictures>(store, &picture_key(team, account, picture))
        .await
        .ok()
        .flatten()
}

pub async fn put_picture(store: &Secret, team: &str, account: u64, picture: &str, stored: &[u8]) {
    let _ = rows::put::<Pictures>(store, &picture_key(team, account, picture), stored).await;
}

/// A picture its owner took out is kept no longer.
pub async fn erase_picture(store: &Secret, team: &str, account: u64, picture: &str) {
    let _ = rows::erase::<Pictures>(store, &picture_key(team, account, picture)).await;
}
