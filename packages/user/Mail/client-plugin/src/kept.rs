//! WHAT THE DEVICE KEEPS, sealed (`device_store`): the letters this device
//! opened, which of them were read here, when it first saw each, and what
//! it read of each folder of parts. So an inbox that did not change costs
//! no file and no vault, and a new letter costs its own part and its own
//! box.
//!
//! | table | a row's own key | holds ([`BoxRow`], [`FileRow`]) |
//! |---|---|---|
//! | `DeviceStoreSecret` | the store's name | the store secret, sealed by the user's vault for this app |
//! | `MailBox` | folder, the other account's number, the box's one-time key and its last 16 bytes | the opened letter, when it was first seen here, whether it was read here; or that the box does not open |
//! | `MailFile` | folder, the other account's number | the content id of each part read and what each of its boxes is known by, in order |
//!
//! WHAT SOMEBODY WITH THE DISK SEES: how many rows each table has and
//! roughly how long each is. Not who wrote to this account, not to whom
//! it wrote, no id of a letter and no word of one.
//!
//! ONE VAULT OPENING A START ([`ensure`]): the store secret is opened once
//! and both tables are read whole into memory; after that everything here
//! is answered from memory and every change is written to the device as it
//! is made. A second device of the account has nothing and reads
//! everything once. A store whose secret no longer opens (the account's
//! key changed) starts over: this device then shows what a fresh one shows.
//!
//! THE ROWS ARE A CACHE of what the senders' files hold NOW: a box that is
//! gone from its file is erased here when the changed file is read.

use crate::api::Letter;
use crate::letters;
use device_store::rows;
use device_store::Secret;
use psibase_client_plugin::{Error, Result, Signal};
use psio::{PsszPack, PsszUnpack};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

device_store::sealed_table!(MailBox, MailFile);

/// The name the store secret is sealed under.
pub const STORE: &str = "mail.store";

/// The folder of letters written to the account: the other account is who wrote.
pub const INBOX: u8 = 0;
/// The folder of letters the account wrote: the other account is who it is for.
pub const SENT: u8 = 1;

/// A box of a part, as this device knows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct BoxRow {
    pub folder: u8,
    /// The other account, by its number.
    pub who: u64,
    /// What the box is known by: its one-time key (33 bytes) and its last 16 bytes.
    pub eph: Vec<u8>,
    /// The vault's secret opened it and the letter in it is one of this pair's.
    pub opens: bool,
    /// The letter (empty where the box does not open).
    pub letter: Letter,
    /// The device's clock when it first saw the box: milliseconds since 1970.
    pub seen_ms: u64,
    /// The letter was opened by the person on this device.
    pub read: bool,
}

/// A part of a folder of parts, as it was read.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct PartRow {
    /// Its content id when it was read: 36 bytes.
    pub id: Vec<u8>,
    pub full: bool,
    /// What each of its boxes is known by ([`BoxRow::eph`]), in order.
    pub boxes: Vec<Vec<u8>>,
    /// What it holds that is not a box (or 1 for a part that is not a part): counted as unopened.
    pub others: u32,
}

/// What was read of the letters of one pair.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct FileRow {
    pub folder: u8,
    pub who: u64,
    /// The content id of the folder's `head` file when it was read; none: it had none.
    pub head: Option<Vec<u8>>,
    /// The number of the first part.
    pub first: u32,
    /// Of an own folder: its content id when its parts were last compared; none: not known.
    pub listed: Option<Vec<u8>>,
    /// The parts from `first` on.
    pub parts: Vec<PartRow>,
}

struct Open {
    /// The account's number.
    user: u64,
    secret: Secret,
    boxes: BTreeMap<Vec<u8>, BoxRow>,
    files: BTreeMap<(u8, u64), FileRow>,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    /// The store is being opened: whoever needs it meanwhile waits.
    static OPENING: Cell<bool> = const { Cell::new(false) };
    static OPENED: Signal = Signal::new();
}

fn number(user: &str) -> Result<u64> {
    letters::account(user)
        .map(|account| account.value)
        .ok_or_else(|| Error::new("not an account"))
}

fn box_key(folder: u8, who: u64, eph: &[u8]) -> Vec<u8> {
    let mut key = vec![folder];
    key.extend_from_slice(&who.to_le_bytes());
    key.extend_from_slice(eph);
    key
}

fn file_key(folder: u8, who: u64) -> Vec<u8> {
    box_key(folder, who, &[])
}

fn open<R>(read: impl FnOnce(&mut Open) -> R) -> Result<R> {
    OPEN.with(|open| open.borrow_mut().as_mut().map(read))
        .ok_or_else(|| Error::new("the store on this device is not open"))
}

fn secret() -> Result<Secret> {
    open(|open| open.secret.clone())
}

struct Opening;

impl Drop for Opening {
    fn drop(&mut self) {
        let _ = OPENING.try_with(|opening| opening.set(false));
        let _ = OPENED.try_with(Signal::notify_all);
    }
}

async fn wipe() -> Result<()> {
    rows::wipe::<MailBox>().await?;
    rows::wipe::<MailFile>().await
}

/// THE STORE OF `user` IS OPEN after this, or it says why not (the vault
/// is locked; another app asked). One vault opening for a start of the
/// plugin: an opening under way is the opening.
pub async fn ensure(user: &str) -> Result<()> {
    let user = number(user)?;
    loop {
        if OPEN.with(|open| open.borrow().as_ref().is_some_and(|open| open.user == user)) {
            return Ok(());
        }
        if !OPENING.with(Cell::get) {
            break;
        }
        OPENED.with(Signal::clone).wait().await;
    }
    OPENING.with(|opening| opening.set(true));
    let opening = Opening;
    let opened = device_store::secret::open(STORE, wipe).await?;
    let mut open = Open {
        user,
        secret: opened.secret,
        boxes: BTreeMap::new(),
        files: BTreeMap::new(),
    };
    if !opened.new {
        // (A row that is not one of these is as a row that is not there: it is read again from the files.)
        for plain in rows::scan::<MailBox>(&open.secret).await? {
            if let Ok(row) = psio::from_pssz::<BoxRow>(&plain) {
                open.boxes
                    .insert(box_key(row.folder, row.who, &row.eph), row);
            }
        }
        for plain in rows::scan::<MailFile>(&open.secret).await? {
            if let Ok(row) = psio::from_pssz::<FileRow>(&plain) {
                open.files.insert((row.folder, row.who), row);
            }
        }
    }
    // (Another account signed in meanwhile: what was opened is nobody's.)
    if number(&psibase_client_plugin::host::user()).ok() != Some(user) {
        return Err(Error::new("another account signed in"));
    }
    OPEN.with(|held| *held.borrow_mut() = Some(open));
    drop(opening);
    Ok(())
}

/// `user` is the account signed in now: what is held of another account's store is dropped.
pub fn signed_in(user: &str) {
    let user = number(user).ok();
    OPEN.with(|open| {
        let mut open = open.borrow_mut();
        if open.as_ref().is_some_and(|open| Some(open.user) != user) {
            *open = None;
        }
    });
}

/// Nothing is held: a module as new (the tests' played host starts one).
#[cfg(not(target_arch = "wasm32"))]
pub fn forget() {
    OPEN.with(|open| *open.borrow_mut() = None);
    OPENING.with(|opening| opening.set(false));
}

/// What was read of the letters of the pair; nothing yet: as of a folder with no part.
pub fn file(folder: u8, who: u64) -> Result<FileRow> {
    open(|open| {
        open.files
            .get(&(folder, who))
            .cloned()
            .unwrap_or_else(|| FileRow {
                folder,
                who,
                ..FileRow::default()
            })
    })
}

/// Every pair of the folder of which something was read.
pub fn files(folder: u8) -> Result<Vec<FileRow>> {
    open(|open| {
        open.files
            .values()
            .filter(|file| file.folder == folder)
            .cloned()
            .collect()
    })
}

pub async fn put_file(row: FileRow) -> Result<()> {
    let secret = secret()?;
    rows::put::<MailFile>(
        &secret,
        &file_key(row.folder, row.who),
        &psio::to_pssz(&row),
    )
    .await?;
    open(|open| {
        open.files.insert((row.folder, row.who), row);
    })
}

pub async fn erase_file(folder: u8, who: u64) -> Result<()> {
    let secret = secret()?;
    rows::erase::<MailFile>(&secret, &file_key(folder, who)).await?;
    open(|open| {
        open.files.remove(&(folder, who));
    })
}

/// Whether the box is known here (opened, or known not to open).
pub fn has_box(folder: u8, who: u64, eph: &[u8]) -> Result<bool> {
    open(|open| open.boxes.contains_key(&box_key(folder, who, eph)))
}

/// Every box of the folder that is known here.
pub fn boxes(folder: u8) -> Result<Vec<BoxRow>> {
    open(|open| {
        open.boxes
            .values()
            .filter(|row| row.folder == folder)
            .cloned()
            .collect()
    })
}

pub async fn put_box(row: BoxRow) -> Result<()> {
    let secret = secret()?;
    let key = box_key(row.folder, row.who, &row.eph);
    rows::put::<MailBox>(&secret, &key, &psio::to_pssz(&row)).await?;
    open(|open| {
        open.boxes.insert(key, row);
    })
}

pub async fn erase_box(folder: u8, who: u64, eph: &[u8]) -> Result<()> {
    let secret = secret()?;
    let key = box_key(folder, who, eph);
    rows::erase::<MailBox>(&secret, &key).await?;
    open(|open| {
        open.boxes.remove(&key);
    })
}

/// The person opened the letter `id` of the inbox on this device. Whether
/// a letter of that id is known here and was not read before.
pub async fn mark_read(id: &[u8]) -> Result<bool> {
    let unread: Vec<BoxRow> = open(|open| {
        open.boxes
            .values()
            .filter(|row| row.folder == INBOX && row.opens && !row.read && row.letter.id == id)
            .cloned()
            .collect()
    })?;
    let any = !unread.is_empty();
    for mut row in unread {
        row.read = true;
        put_box(row).await?;
    }
    Ok(any)
}
