//! Mail's client plugin, for its views (the page, the terminal view), and
//! the types of what it stores. ../../README.md says the whole design.
//!
//! WHAT IS STORED, AND WHERE:
//! - [`Letter`]: what is written. Never stored as it is: only sealed.
//! - [`Sealed`]: one letter as two boxes, one only the receiver's vault
//!   opens and one only the sender's own.
//! - [`Outbox`]: ONE PART of the letters the sender wrote to one account,
//!   the oldest first. The letters for a receiver are a FOLDER of the
//!   sender's own files (`apps/mail/to/<receiver>/`, written through
//!   Files' client plugin) holding parts `0`, `1`, `2`… ([`part_path`]):
//!   a part of [`PART_FULL`] bytes or more is full and is never written
//!   again, so a send stores one part and a reader fetches only the part
//!   that changed. The folder's name is made from the receiver's NUMBER
//!   ([`outbox_name`]). Past [`MAX_KEPT`] bytes for one receiver the
//!   oldest parts are removed and [`Head`] (`…/head`) says which part is
//!   the first now.
//! - On the chain: one notice for the pair (the service `mail`).
//! - ON THE DEVICE ONLY, sealed (the plugin's `kept`): the letters this
//!   device opened, which of them were read here, when it first saw each,
//!   and what it read of each folder of parts.

use psibase_client_plugin::interface;
use psibase_client_plugin::names::AccountNumber;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub mod live;

pub const SERVICE: &str = "mail";

/// What a letter's box to the receiver is, and its schema's version: bound into the box.
pub const LETTER: &[u8] = b"mail.letter/1";
/// The sender's own copy of a letter: another kind of box, so that neither opens as the other.
pub const OWN_COPY: &[u8] = b"mail.own-copy/1";
/// The label of the sender's own key in this app that the own copy is sealed to.
pub const OWN_KEY: &str = "enc";

/// The most bytes of a subject, and of a letter's text.
pub const MAX_SUBJECT: usize = 200;
pub const MAX_BODY: usize = 16 * 1024;
/// A letter's id: 16 random bytes, made by the sender.
pub const ID_LEN: usize = 16;
/// The most bytes of one part's file (Files takes 1,048,576 in an app's folder). A part holds less: it is full
/// at [`PART_FULL`] bytes, so the most is that and one letter.
pub const MAX_OUTBOX: usize = 1_000_000;
/// A part of this many bytes or more is full: the next letter starts the part after it.
pub const PART_FULL: usize = 8 * 1024;
/// The most bytes kept of the letters for one receiver, all parts together: past it the oldest parts go, with
/// their letters (the newest part always stays).
pub const MAX_KEPT: u64 = 1_000_000;
/// The folder of the app's folder that the receivers' folders are in.
pub const OUT_FOLDER: &str = "to";
/// The name, in a receiver's folder, of the file that says which part is the first ([`Head`]).
pub const HEAD: &str = "head";

/// THE NAME OF AN ACCOUNT'S FILE in [`OUT_FOLDER`]: THE ACCOUNT'S OWN TEXT,
/// the text of its NUMBER, so one text however the account was written.
/// A readable account's is its name (`bob`); a hashed account's is `#` and
/// 13 characters (`#lahl5g6q6hxia`), the one written form such an account
/// has everywhere. This is no rule of Mail's: Files takes the text as a
/// name as it is, and where a name goes into an address it is escaped
/// there. Whoever writes the file and whoever reads it make its name here
/// and nowhere else. None: `account` is no primary account's text.
pub fn outbox_name(account: &str) -> Option<String> {
    let number = AccountNumber::from_text(account).filter(|number| number.subaccount() == 0)?;
    Some(number.text())
}

/// The account whose file in [`OUT_FOLDER`] is called `name`, as the text
/// of its number: `name` itself, where it is the text its own number
/// gives. None: no account's file is called so (a hashed account's NAME is
/// not its file's name), and Mail reads no such file.
pub fn outbox_account(name: &str) -> Option<String> {
    (outbox_name(name).as_deref() == Some(name)).then(|| name.to_string())
}

/// The path, inside the app's folder of the sender's files, of the FOLDER
/// of the letters for the account `to` ([`outbox_name`]). None: `to` is no
/// account's text.
pub fn outbox_path(to: &str) -> Option<String> {
    outbox_name(to).map(|name| format!("{OUT_FOLDER}/{name}"))
}

/// The path of part `n` of the letters for the account `to`.
pub fn part_path(to: &str, n: u32) -> Option<String> {
    outbox_path(to).map(|folder| format!("{folder}/{n}"))
}

/// The path of the file that says which part of the letters for `to` is the first ([`Head`]).
pub fn head_path(to: &str) -> Option<String> {
    outbox_path(to).map(|folder| format!("{folder}/{HEAD}"))
}

/// The part a file of a receiver's folder is, from its name: digits only, with no zero in front.
pub fn part_number(name: &str) -> Option<u32> {
    let number: u32 = name.parse().ok()?;
    (number.to_string() == name).then_some(number)
}

/// WHICH PART IS THE FIRST of the letters for one receiver, once the oldest
/// were removed ([`MAX_KEPT`]). There is no such file while nothing was
/// removed: the first part is then part 0.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Head {
    pub first: u32,
}

/// WHAT IS WRITTEN. Sealed whole: nothing of it is outside a box.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Letter {
    /// 16 random bytes.
    pub id: Vec<u8>,
    pub from: String,
    pub to: String,
    pub subject: String,
    /// Plain text. It is shown as text and never rendered.
    pub body: String,
    /// When it was written, by the sender's clock: milliseconds since 1970.
    pub time_ms: u64,
    /// The id of the letter this one answers.
    pub in_reply_to: Option<Vec<u8>>,
}

/// One letter, sealed twice.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Sealed {
    /// `eph || box` of the packed [`Letter`], to the receiver's key in this app ([`LETTER`]).
    pub to_box: Vec<u8>,
    /// The same letter to the sender's own key in this app ([`OWN_COPY`]).
    pub own_box: Vec<u8>,
}

/// The file `apps/mail/to/<receiver>` of the sender's files.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Outbox {
    /// The oldest first.
    pub letters: Vec<Sealed>,
}

/// A letter as the plugin holds it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Message {
    /// 32 hex digits.
    pub id: String,
    pub from: String,
    pub to: String,
    pub subject: String,
    /// How the letter begins: its first line with words, shortened.
    pub first_line: String,
    pub body: String,
    /// When it was written, BY ITS WRITER'S WORD: what a view shows as the letter's time.
    pub time_ms: u64,
    /// What ORDERS it among letters and makes its notice: the writer's time, or when this device first
    /// saw the letter where that is earlier. Not for showing.
    ///
    /// A LETTER'S TIME IS ITS WRITER'S WORD, any number at all: a letter dated in the far future is a
    /// letter first seen now, and is on top only until a newer one comes. When a device first saw a
    /// letter is written once and never moves; two devices of one account first see a letter at
    /// different moments, and may order such a letter differently.
    pub order_ms: u64,
    /// The id of the letter it answers; empty: none.
    pub in_reply_to: String,
    /// Not opened on this device yet (a letter of the inbox; always false for one the account sent).
    pub unread: bool,
}

/// The inbox as the plugin holds it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Inbox {
    /// The newest first.
    pub letters: Vec<Message>,
    /// Letters that are there and could not be opened (not sealed to this account's key, changed, or not a letter).
    pub unopened: u32,
}

/// What became of a `send` ([`Sent::state`]).
pub mod sent {
    /// It is stored, sealed, and the receiver's inbox will show it.
    pub const SENT: u8 = 1;
    /// The receiver's account has no key to seal to yet: nothing was sent.
    pub const NO_KEY: u8 = 2;
    /// The network has no account of that name: nothing was sent.
    pub const NO_ACCOUNT: u8 = 3;
    /// The receiver's key is not the one this device used before: nothing is sent until the person has looked at the change (their account's panel).
    pub const KEY_CHANGED: u8 = 4;
}

/// What `send` answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Sent {
    /// One of [`sent`].
    pub state: u8,
    /// The letter's id (32 hex digits) where it was sent; else empty.
    pub id: String,
}

interface! {
    pub trait Api = "mail" {
        fn login(user: String, service: String, chain: String);

        /// Seals a letter to `to` and stores it. `in_reply_to`: the id of
        /// the letter it answers, or empty. ONLY FROM THIS APP'S OWN VIEW,
        /// on the person's press: the first letter to an account is two
        /// transactions of the account (the notice, then the file), each
        /// later one is one (the file).
        fn send(to: String, subject: String, body: String, in_reply_to: String) -> Sent;
        /// The letter was opened on this device. Kept on the device only.
        fn mark_read(id: String);
        /// A LIVE QUERY of this app's own view, prepared against the schema
        /// of [`live`]: answered now and again whenever what it selects
        /// changes in what the plugin holds. A folder it selects that was
        /// not read yet is read first. Every answer says `followed: false`:
        /// nothing tells the plugin of a new letter.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        /// READ AGAIN NOW what the plugin holds, and the inbox in any case:
        /// the person asked, or Mail's view came to the front. The open
        /// queries are answered with what was read. While a read is under
        /// way this waits for it and starts no second one. It fails where
        /// the inbox could not be read; what was held then stays.
        fn check();
        /// What waits for the person in Mail, for the app's icon
        /// (`psibase_client_plugin::badge`). `count`: the letters of the
        /// inbox that were opened by the vault and not yet opened by the
        /// person on this device. A notice for each of the newest of them:
        /// who wrote it and its subject. As of the last time the inbox was
        /// read: nothing tells the plugin of a new letter. Nothing read
        /// yet, or it could not be read: 0 and no notices. Answered to this
        /// app's own view only.
        fn badge() -> psibase_client_plugin::badge::Badge;
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "mail.events" {
            /// What `badge()` answers is another value now: the whole of it.
            fn badge_changed(badge: psibase_client_plugin::badge::Badge);
        }
    }
}
