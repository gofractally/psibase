//! THE FOLDERS OF PARTS, READ AND WRITTEN: what is asked of Files and of
//! the vault for an inbox, for the letters sent, and for one letter more.
//!
//! ONLY WHAT IS NEW IS FETCHED AND OPENED. The device keeps what it read
//! ([`crate::kept`]). For each sender ONE part can have changed (the
//! `device_store::parts` rule), and its content id says whether it did:
//!
//! - THE INBOX: who left a notice (the service), then ONE ask of Files for
//!   two content ids a sender: of its `head` and of that one part. Where
//!   both are as kept, nothing of that sender is fetched. Where the part
//!   changed, that part is fetched, and only the boxes the device does not
//!   know go to the vault: ONE ask for all of them, of all senders. With
//!   nothing new the vault is not asked at all.
//! - THE LETTERS SENT: ONE list of the account's own `to` folder. Each
//!   receiver's folder says its content id: where it is as kept, nothing
//!   more is asked. Where it changed, one list of that folder gives the
//!   ids of its parts, and a part is fetched only where its id is another.
//! - A SEND reads the newest part of the receiver's folder and stores it
//!   with the letter added, or starts the next part where that one is
//!   full: one part, however many letters went before.
//!
//! THE OLD FORM (all letters for a receiver in ONE FILE `to/<receiver>`)
//! IS NOT READ ANY MORE, by nobody: a sender's next send to that receiver
//! removes the file, and the letters in it are gone with it.

use crate::api::{self, Head, Inbox, Letter, Message, Outbox, Sealed, OWN_COPY, OWN_KEY};
use crate::files_next::{self, Asked, Id};
use crate::kept::{self, BoxRow, FileRow, PartRow, INBOX, SENT};
use crate::{files, letters, secrets, senders};
use device_store::parts::{self, Part};
use psibase_client_plugin::host::AppKey;
use psibase_client_plugin::{now_ms, Error, Remote, Result};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

fn files_next() -> files_next::api::Proxy<Remote> {
    files_next::api::Proxy(Remote::new(files::SERVICE).timeout(0))
}

/// WHAT A BOX IS KNOWN BY on the device: its one-time key (33 bytes) and
/// its last 16 bytes (the seal's check of everything in it). So a box that
/// was changed is another box, also where its one-time key was kept. None:
/// it is not a box.
fn mark(boxed: &[u8]) -> Option<Vec<u8>> {
    let (eph, rest) = letters::split(boxed)?;
    let check = rest.len().checked_sub(MARK_CHECK)?;
    Some([&eph[..], &rest[check..]].concat())
}
const MARK_CHECK: usize = 16;

/// What a part holds, as a reader needs it.
#[derive(Debug, Clone, Default)]
struct Boxes {
    /// Each box's mark, and the box as it was fetched (empty: the part is as kept, not fetched).
    boxes: Vec<(Vec<u8>, Vec<u8>)>,
    /// What it holds that is not a box (1 for a part that is not a part).
    others: u32,
}

type Kept = Part<Boxes, Id>;

/// What is kept of a folder's parts, as the parts rule takes it. (A row whose ids are not ids: nothing is kept.)
fn kept_parts(file: &FileRow) -> Vec<Kept> {
    file.parts
        .iter()
        .map(|part| {
            Some(Part {
                what: Boxes {
                    boxes: part
                        .boxes
                        .iter()
                        .map(|eph| (eph.clone(), Vec::new()))
                        .collect(),
                    others: part.others,
                },
                id: Id::try_from(&part.id[..]).ok()?,
                full: part.full,
            })
        })
        .collect::<Option<Vec<Kept>>>()
        .unwrap_or_default()
}

fn part_rows(parts: &[Kept]) -> Vec<PartRow> {
    parts
        .iter()
        .map(|part| PartRow {
            id: part.id.to_vec(),
            full: part.full,
            boxes: part.what.boxes.iter().map(|(eph, _)| eph.clone()).collect(),
            others: part.what.others,
        })
        .collect()
}

fn id_of(kept: &Option<Vec<u8>>) -> Option<Id> {
    kept.as_deref().and_then(|id| Id::try_from(id).ok())
}

/// The parts of the letters of one pair, where they are stored: in
/// `account`'s files, for `to`. The reader's side: nothing is stored.
struct Folder<'a> {
    /// Which box of a letter is this folder's reader's.
    folder: u8,
    /// Whose files: as Files takes an account.
    account: &'a str,
    /// The folder is the account's own (read through `app_read`).
    own: bool,
    /// Whom the letters are for.
    to: &'a str,
    /// The number of the first part.
    first: u32,
    /// Content ids that are known without asking, by a part's number.
    known: RefCell<BTreeMap<u32, Option<Id>>>,
    /// `known` is the whole folder: a part that is not in it is not there.
    whole: bool,
}

impl Folder<'_> {
    fn path(&self, n: usize) -> Result<(u32, String)> {
        let number = self.first + n as u32;
        api::part_path(self.to, number)
            .map(|path| (number, path))
            .ok_or_else(|| Error::new("not an account"))
    }
}

impl parts::Store for Folder<'_> {
    type What = Boxes;
    type Id = Id;

    async fn id(&self, n: usize) -> Result<Option<Id>> {
        let (number, path) = self.path(n)?;
        if let Some(id) = self.known.borrow().get(&number) {
            return Ok(*id);
        }
        if self.whole {
            return Ok(None);
        }
        let id = files_next()
            .app_id_of(self.account.to_string(), path)
            .await?;
        self.known.borrow_mut().insert(number, id);
        Ok(id)
    }

    async fn get(&self, n: usize) -> Result<Option<(Boxes, Id, bool)>> {
        // (The id first, the bytes after: bytes that are newer than their id are fetched once more
        // at the next read, and never the other way round.)
        let Some(id) = self.id(n).await? else {
            return Ok(None);
        };
        let (_, path) = self.path(n)?;
        let bytes = if self.own {
            files().app_read(path).await?
        } else {
            files().app_read_of(self.account.to_string(), path).await?
        };
        let Some(bytes) = bytes else {
            return Ok(None);
        };
        let mut what = Boxes::default();
        match psio::from_pssz::<Outbox>(&bytes) {
            Ok(outbox) => {
                for sealed in outbox.letters {
                    let boxed = if self.folder == INBOX {
                        sealed.to_box
                    } else {
                        sealed.own_box
                    };
                    match mark(&boxed) {
                        Some(mark) => what.boxes.push((mark, boxed)),
                        None => what.others += 1,
                    }
                }
            }
            Err(_) => what.others = 1,
        }
        Ok(Some((what, id, bytes.len() >= api::PART_FULL)))
    }

    async fn put(&self, _: usize, _: &Boxes) -> Result<(Id, bool)> {
        Err(Error::new("a reader stores nothing"))
    }
}

/// A box the device does not know yet.
struct New {
    folder: u8,
    who: u64,
    /// The other account, as a letter's check takes it.
    other: String,
    /// The box's mark.
    eph: Vec<u8>,
    boxed: Vec<u8>,
}

/// The first part of the folder is `first` now: what is kept of the parts before it goes.
async fn rebase(file: &mut FileRow, first: u32) -> Result<()> {
    let gone = if first >= file.first {
        ((first - file.first) as usize).min(file.parts.len())
    } else {
        // (It never goes back: what is kept is of some other folder.)
        file.parts.len()
    };
    for part in file.parts.drain(..gone) {
        for eph in &part.boxes {
            kept::erase_box(file.folder, file.who, eph).await?;
        }
    }
    if first < file.first {
        file.parts.clear();
    }
    file.first = first;
    Ok(())
}

fn head_of(bytes: Option<Vec<u8>>) -> u32 {
    bytes
        .and_then(|bytes| psio::from_pssz::<Head>(&bytes).ok())
        .map_or(0, |head| head.first)
}

/// THE PARTS OF ONE FOLDER ARE READ where they changed: what is kept of a
/// box that is gone is erased, and the boxes the device does not know are
/// added to `fresh`. `file` is what was read, to be kept when the boxes are.
async fn follow(
    store: &Folder<'_>,
    file: &mut FileRow,
    other: &str,
    fresh: &mut Vec<New>,
) -> Result<()> {
    let held = kept_parts(file);
    let now = parts::read(store, &held).await?;
    let there: BTreeSet<&[u8]> = now
        .iter()
        .flat_map(|part| part.what.boxes.iter().map(|(eph, _)| &eph[..]))
        .collect();
    for part in &file.parts {
        for eph in &part.boxes {
            if !there.contains(&eph[..]) {
                kept::erase_box(file.folder, file.who, eph).await?;
            }
        }
    }
    for part in &now {
        for (eph, boxed) in &part.what.boxes {
            if !boxed.is_empty() && !kept::has_box(file.folder, file.who, eph)? {
                fresh.push(New {
                    folder: file.folder,
                    who: file.who,
                    other: other.to_string(),
                    eph: eph.clone(),
                    boxed: boxed.clone(),
                });
            }
        }
    }
    file.parts = part_rows(&now);
    Ok(())
}

/// THE VAULT IS ASKED ONCE for the boxes the device does not know, and
/// each is kept: the letter, or that it does not open. With no such box
/// the vault is not asked.
async fn open_new(user: &str, folder: u8, fresh: Vec<New>) -> Result<()> {
    let (key, context) = if folder == INBOX {
        (AppKey::first_contact(), api::LETTER)
    } else {
        (AppKey::plain(OWN_KEY), OWN_COPY)
    };
    let ephs: Vec<[u8; 33]> = fresh
        .iter()
        .filter_map(|new| <[u8; 33]>::try_from(new.eph.get(..33)?).ok())
        .collect();
    if ephs.len() != fresh.len() {
        return Err(Error::new("a box's key is not one"));
    }
    let answered = secrets(key, context, &ephs).await?;
    let now = now_ms();
    for (new, secret) in fresh.into_iter().zip(answered) {
        let letter = letters::split(&new.boxed)
            .and_then(|(_, boxed)| letters::open(&secret, context, boxed))
            .filter(|letter| {
                if folder == INBOX {
                    letters::is_for(letter, &new.other, user)
                } else {
                    letters::is_for(letter, user, &new.other)
                }
            });
        kept::put_box(BoxRow {
            folder: new.folder,
            who: new.who,
            eph: new.eph,
            opens: letter.is_some(),
            letter: letter.unwrap_or_default(),
            seen_ms: now,
            read: false,
        })
        .await?;
    }
    Ok(())
}

/// A kept letter as a view is shown it: ordered by the earlier of its writer's time and when this device first saw it.
fn shown(row: &BoxRow) -> Message {
    let mut message = letters::message(&row.letter, row.folder == INBOX && !row.read);
    message.order_ms = message.time_ms.min(row.seen_ms);
    message
}

/// The inbox, from what the device keeps.
fn inbox_now() -> Result<Inbox> {
    let mut found = Vec::new();
    let mut unopened = 0u32;
    for row in kept::boxes(INBOX)? {
        if row.opens {
            found.push(shown(&row));
        } else {
            unopened += 1;
        }
    }
    for file in kept::files(INBOX)? {
        unopened += file.parts.iter().map(|part| part.others).sum::<u32>();
    }
    Ok(Inbox {
        letters: letters::newest_first(found),
        unopened,
    })
}

/// THE INBOX OF `user`, READ: who left a notice, what changed in each
/// one's folder for this account in THEIR files, and what the vault opens
/// of the boxes that are new.
pub(crate) async fn read_inbox(user: &str) -> Result<Inbox> {
    let head = api::head_path(user).ok_or_else(|| Error::new("not an account"))?;
    // WHO LEFT A NOTICE. Nobody: there is no letter, and neither the device's store nor the vault is asked.
    let from_all = senders().await?;
    if from_all.is_empty() {
        return Ok(Inbox::default());
    }
    kept::ensure(user).await?;
    // For each the two content ids that say whether anything changed.
    let mut pairs = Vec::new();
    let mut asked = Vec::new();
    for from in from_all {
        let Some(who) = letters::account(&from).map(|account| account.value) else {
            continue;
        };
        let file = kept::file(INBOX, who)?;
        let part = file.first + parts::asked(&kept_parts(&file)) as u32;
        asked.push(Asked {
            account: from.clone(),
            path: head.clone(),
        });
        asked.push(Asked {
            account: from.clone(),
            path: api::part_path(user, part).ok_or_else(|| Error::new("not an account"))?,
        });
        pairs.push((from, file, part));
    }
    let mut ids = Vec::with_capacity(asked.len());
    for chunk in asked.chunks(files_next::MAX_ASKED) {
        ids.extend(files_next().app_ids_of(chunk.to_vec()).await?);
    }
    if ids.len() != asked.len() {
        return Err(Error::new("Files answered too few"));
    }
    // WHAT CHANGED is fetched: a sender's head where its id is another, and its parts from the one that changed.
    let mut fresh = Vec::new();
    let mut changed = Vec::new();
    for (at, (from, mut file, part)) in pairs.into_iter().enumerate() {
        let (head_now, part_now) = (ids[2 * at], ids[2 * at + 1]);
        let mut moved = false;
        if head_now != id_of(&file.head) {
            let first = match head_now {
                Some(_) => head_of(files().app_read_of(from.clone(), head.clone()).await?),
                None => 0,
            };
            rebase(&mut file, first).await?;
            file.head = head_now.map(|id| id.to_vec());
            moved = true;
        }
        let held = kept_parts(&file);
        // (The id that was asked for is of the part numbered `part`: it says nothing where the parts moved.)
        let same = file.first + parts::asked(&held) as u32 == part
            && parts::unchanged(&held, part_now.as_ref());
        if !same {
            let store = Folder {
                folder: INBOX,
                account: &from,
                own: false,
                to: user,
                first: file.first,
                known: RefCell::new(BTreeMap::from([(part, part_now)])),
                whole: false,
            };
            follow(&store, &mut file, &from, &mut fresh).await?;
            moved = true;
        }
        if moved {
            changed.push(file);
        }
    }
    if !fresh.is_empty() {
        open_new(user, INBOX, fresh).await?;
    }
    // (The boxes first, then what was read of their parts: a part is kept as read only when its boxes are.)
    for file in changed {
        kept::put_file(file).await?;
    }
    inbox_now()
}

fn sent_now() -> Result<Vec<Message>> {
    let found = kept::boxes(SENT)?
        .iter()
        .filter(|row| row.opens)
        .map(shown)
        .collect();
    Ok(letters::newest_first(found))
}

/// THE LETTERS `user` WROTE, READ: its own folders of parts where they
/// changed, and what the vault opens of the boxes that are new. The newest first.
pub(crate) async fn read_sent(user: &str) -> Result<Vec<Message>> {
    kept::ensure(user).await?;
    let entries = files_next()
        .app_list(api::OUT_FOLDER.to_string())
        .await?
        .unwrap_or_default();
    let mut there = BTreeSet::new();
    let mut fresh = Vec::new();
    let mut changed = Vec::new();
    // (A FILE there is of the old form, which is not read: see the head.)
    for entry in entries.into_iter().filter(|entry| entry.kind == "folder") {
        // WHOSE FOLDER IT IS, from its name; a folder no account's letters are in is not read.
        let Some(to) = api::outbox_account(&entry.name) else {
            continue;
        };
        let Some(who) = letters::account(&to).map(|account| account.value) else {
            continue;
        };
        there.insert(who);
        let mut file = kept::file(SENT, who)?;
        if file.listed.as_deref() == Some(&entry.id[..]) {
            continue;
        }
        // THE FOLDER CHANGED: its parts and their ids, in one list.
        let folder = format!("{}/{}", api::OUT_FOLDER, entry.name);
        let inside = files_next()
            .app_list(folder.clone())
            .await?
            .unwrap_or_default();
        let mut known = BTreeMap::new();
        let mut head_now = None;
        for part in inside.iter().filter(|part| part.kind == "file") {
            if part.name == api::HEAD {
                head_now = Some(part.id);
            } else if let Some(number) = api::part_number(&part.name) {
                known.insert(number, Some(part.id));
            }
        }
        if head_now != id_of(&file.head) {
            let first = match head_now {
                Some(_) => head_of(files().app_read(format!("{folder}/{}", api::HEAD)).await?),
                None => 0,
            };
            rebase(&mut file, first).await?;
            file.head = head_now.map(|id| id.to_vec());
        }
        let store = Folder {
            folder: SENT,
            account: user,
            own: true,
            to: &to,
            first: file.first,
            known: RefCell::new(known),
            whole: true,
        };
        follow(&store, &mut file, &to, &mut fresh).await?;
        file.listed = Some(entry.id.to_vec());
        changed.push(file);
    }
    // A receiver whose folder is gone: nothing is kept of it.
    for mut file in kept::files(SENT)? {
        if !there.contains(&file.who) {
            let first = file.first + file.parts.len() as u32;
            rebase(&mut file, first).await?;
            kept::erase_file(SENT, file.who).await?;
        }
    }
    if !fresh.is_empty() {
        open_new(user, SENT, fresh).await?;
    }
    for file in changed {
        kept::put_file(file).await?;
    }
    sent_now()
}

/// The writer's side of the parts of the letters for one receiver, in the account's own files.
struct Mine<'a> {
    user: &'a str,
    to: &'a str,
    first: u32,
    /// The bytes of the part that was stored.
    stored: Cell<u64>,
}

impl parts::Store for Mine<'_> {
    type What = Outbox;
    type Id = Id;

    async fn id(&self, _: usize) -> Result<Option<Id>> {
        Err(Error::new("a writer reads its parts before it writes"))
    }

    async fn get(&self, _: usize) -> Result<Option<(Outbox, Id, bool)>> {
        Err(Error::new("a writer reads its parts before it writes"))
    }

    async fn put(&self, n: usize, what: &Outbox) -> Result<(Id, bool)> {
        let path = api::part_path(self.to, self.first + n as u32)
            .ok_or_else(|| Error::new("not an account's name"))?;
        let bytes = psio::to_pssz(what);
        let full = bytes.len() >= api::PART_FULL;
        self.stored.set(bytes.len() as u64);
        files().app_write(path.clone(), bytes).await?;
        // (What it is now: so that this device's next read of the letters sent fetches nothing for it.)
        let id = files_next()
            .app_id_of(self.user.to_string(), path)
            .await?
            .ok_or_else(|| Error::new("the letter was stored and Files does not say its id"))?;
        Ok((id, full))
    }
}

/// THE LETTER IS STORED: added to the newest part of the folder for `to`
/// in `user`'s own files, or to the part after it where that one is full.
/// ONE PART IS READ AND ONE IS WRITTEN, whatever was sent before. Past
/// `MAX_KEPT` bytes the oldest parts are removed, and `head` says so.
pub(crate) async fn store_letter(
    user: &str,
    to: &str,
    sealed: Sealed,
    letter: &Letter,
) -> Result<()> {
    let name = api::outbox_name(to).ok_or_else(|| Error::new("not an account's name"))?;
    let folder = format!("{}/{name}", api::OUT_FOLDER);
    let entries = match files_next().app_list(folder.clone()).await? {
        Some(entries) => entries,
        None => {
            // THE OLD FORM, where it is there, goes: one file for all letters, which nobody reads any more.
            let top = files_next()
                .app_list(api::OUT_FOLDER.to_string())
                .await?
                .unwrap_or_default();
            if top
                .iter()
                .any(|entry| entry.name == name && entry.kind == "file")
            {
                files().app_remove(folder.clone()).await?;
            }
            Vec::new()
        }
    };
    let mut ids: BTreeMap<u32, Id> = BTreeMap::new();
    let mut sizes: BTreeMap<u32, u64> = BTreeMap::new();
    let mut head_now = None;
    for entry in entries.iter().filter(|entry| entry.kind == "file") {
        if entry.name == api::HEAD {
            head_now = Some(entry.id);
        } else if let Some(number) = api::part_number(&entry.name) {
            ids.insert(number, entry.id);
            sizes.insert(number, entry.size);
        }
    }
    let first = match head_now {
        Some(_) => head_of(files().app_read(format!("{folder}/{}", api::HEAD)).await?),
        None => 0,
    };
    // THE PARTS AS THEY ARE: every one before the newest is full and is not read; the newest is read.
    let cannot = || {
        Error::new(
            "the letters you already sent to this account cannot be read, so nothing was added",
        )
    };
    let mut held: Vec<Part<Outbox, Id>> = Vec::new();
    if let Some((&last, _)) = ids.range(first..).next_back() {
        for number in first..=last {
            let id = *ids.get(&number).ok_or_else(cannot)?;
            if number < last {
                held.push(Part {
                    what: Outbox::default(),
                    id,
                    full: true,
                });
                continue;
            }
            let path = format!("{folder}/{number}");
            let bytes = files().app_read(path).await?.ok_or_else(cannot)?;
            let what = psio::from_pssz::<Outbox>(&bytes).map_err(|_| cannot())?;
            held.push(Part {
                what,
                id,
                full: bytes.len() >= api::PART_FULL,
            });
        }
    }
    let before: Vec<Id> = held.iter().map(|part| part.id).collect();
    let own_box = sealed.own_box.clone();
    let writer = Mine {
        user,
        to,
        first,
        stored: Cell::new(0),
    };
    let mut now = parts::write(&writer, held, Outbox::default(), |outbox| {
        outbox.letters.push(sealed);
        if psio::to_pssz(outbox).len() > api::MAX_OUTBOX {
            return Err(Error::new("the letter is too large to store"));
        }
        Ok(())
    })
    .await?;
    // PAST THE MOST BYTES the oldest parts go, with their letters (never the newest). `head` first, so
    // that a reader who starts from nothing between the two starts at a part that is there; a part that
    // is removed is never asked for again, since no reader asks below the first number.
    let newest = first + now.len() as u32 - 1;
    sizes.insert(newest, writer.stored.get());
    let mut total: u64 = sizes.range(first..).map(|(_, size)| size).sum();
    let mut first_now = first;
    while total > api::MAX_KEPT && first_now < newest {
        total -= sizes.get(&first_now).copied().unwrap_or(0);
        first_now += 1;
    }
    if first_now != first {
        files()
            .app_write(
                format!("{folder}/{}", api::HEAD),
                psio::to_pssz(&Head { first: first_now }),
            )
            .await?;
        for gone in first..first_now {
            files().app_remove(format!("{folder}/{gone}")).await?;
        }
        now.drain(..(first_now - first) as usize);
    }
    // WHAT THE DEVICE KEEPS: the letter is one of the letters sent, with no read. (The letter is stored:
    // a device that cannot write this down has sent it all the same, and finds it when the letters sent
    // are next read.)
    let _ = note_sent(user, to, letter, &own_box, &before, first, first_now, &now).await;
    Ok(())
}

/// The device keeps the letter it just stored, where what it kept of the
/// folder was the folder as it stood before the write. (Where it was not,
/// the next read of the letters sent finds the letter in its part.)
#[allow(clippy::too_many_arguments)]
async fn note_sent(
    user: &str,
    to: &str,
    letter: &Letter,
    own_box: &[u8],
    before: &[Id],
    first: u32,
    first_now: u32,
    now: &[Part<Outbox, Id>],
) -> Result<()> {
    kept::ensure(user).await?;
    let who = letters::account(to)
        .map(|account| account.value)
        .ok_or_else(|| Error::new("not an account"))?;
    let mut file = kept::file(SENT, who)?;
    let kept_ids: Vec<Id> = kept_parts(&file).iter().map(|part| part.id).collect();
    if file.first != first || kept_ids != before || file.parts.len() != before.len() {
        return Ok(());
    }
    let Some(own_mark) = mark(own_box) else {
        return Ok(());
    };
    let Some(last) = now.last() else {
        return Ok(());
    };
    if first_now != first {
        rebase(&mut file, first_now).await?;
    }
    // The newest part: the one that was there with the letter added, or a new one.
    let mut row = PartRow {
        id: last.id.to_vec(),
        full: last.full,
        boxes: Vec::new(),
        others: 0,
    };
    for sealed in &last.what.letters {
        match mark(&sealed.own_box) {
            Some(mark) => row.boxes.push(mark),
            None => row.others += 1,
        }
    }
    file.parts.truncate(now.len() - 1);
    file.parts.push(row);
    // (The folder's own id is another now and is not known: the next read lists the folder once.)
    file.listed = None;
    kept::put_box(BoxRow {
        folder: SENT,
        who,
        eph: own_mark,
        opens: true,
        letter: letter.clone(),
        seen_ms: letter.time_ms,
        read: false,
    })
    .await?;
    kept::put_file(file).await
}
