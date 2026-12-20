//! Mail's client plugin, for its views (the page, the terminal view), and
//! the types of what it stores. ../../README.md says the whole design.
//!
//! WHAT IS STORED, AND WHERE:
//! - [`Letter`]: what is written. Never stored as it is: only sealed.
//! - [`Sealed`]: one letter as two boxes, one only the receiver's vault
//!   opens and one only the sender's own.
//! - [`Outbox`]: ONE FILE in the sender's own files for each receiver
//!   (`apps/mail/to/<receiver>`, written through Files' client plugin): the
//!   letters the sender wrote to that account, the oldest first. The
//!   file's name is made from the receiver's NUMBER ([`outbox_name`]).
//! - On the chain: one notice for the pair (the service `mail`).
//! - ON THE DEVICE ONLY: which letters were opened ([`ReadState`]), and
//!   when the device first saw each letter ([`FirstSeen`]).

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
/// The most bytes of one outbox file (Files takes 1,048,576 in an app's folder): past it the oldest letters go.
pub const MAX_OUTBOX: usize = 1_000_000;
/// The folder of the app's folder that the outbox files are in.
pub const OUT_FOLDER: &str = "to";

/// THE NAME OF AN ACCOUNT'S FILE in [`OUT_FOLDER`], made from the account's
/// NUMBER: one text however the account was written (its name, or the `#`
/// text of its number). Whoever writes the file and whoever reads it make
/// its name here and nowhere else.
///
/// A readable account's is its name, which a person can read in their
/// files. A hashed account's is `_` and the 13 characters of its number's
/// text: the number's own text starts with `#`, which an address would have
/// to escape, and no account's name has a `_`, so the file of a hashed
/// account is never the file of an account that is named like its number.
/// None: `account` is no primary account's text.
pub fn outbox_name(account: &str) -> Option<String> {
    let number = AccountNumber::from_text(account).filter(|number| number.subaccount() == 0)?;
    let text = number.text();
    Some(match text.strip_prefix('#') {
        Some(rest) => format!("_{rest}"),
        None => text,
    })
}

/// The account whose file in [`OUT_FOLDER`] is called `name`, as the text
/// of its number. None: no account's file is called so (and Mail reads no
/// such file).
pub fn outbox_account(name: &str) -> Option<String> {
    let text = match name.strip_prefix('_') {
        Some(rest) => format!("#{rest}"),
        None => name.to_string(),
    };
    (outbox_name(&text).as_deref() == Some(name)).then_some(text)
}

/// The path, inside the app's folder of the sender's files, of the letters
/// for the account `to` ([`outbox_name`]). None: `to` is no account's text.
pub fn outbox_path(to: &str) -> Option<String> {
    outbox_name(to).map(|name| format!("{OUT_FOLDER}/{name}"))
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

/// ON THE DEVICE ONLY: the letters the account opened here. Nothing of it
/// is sent anywhere, so opening a letter signs nothing and tells nobody.
/// The row is the account's BY ITS NUMBER, as [`FirstSeen`]'s is: what was
/// opened is opened whichever way the host writes the account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ReadState {
    /// The text of the account's number.
    pub user: String,
    pub ids: Vec<Vec<u8>>,
}
psibase_client_plugin::table!(ReadState as "Read", persistent, String, |row| row.user.clone());

/// A letter and when this device first saw it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Seen {
    /// The other account of the letter, by its number: who wrote it (the inbox), who it is for (the letters sent).
    pub who: u64,
    /// The letter's id.
    pub id: Vec<u8>,
    /// The device's clock when the letter was first seen here: milliseconds since 1970.
    pub ms: u64,
}

/// ON THE DEVICE ONLY: WHEN THIS DEVICE FIRST SAW EACH LETTER of an
/// account's folders, by the device's own clock.
///
/// A LETTER'S TIME IS ITS WRITER'S WORD, any number at all. Wherever a
/// letter's time ORDERS letters or makes a notice's id, it counts as the
/// EARLIER of what the writer said and when this device first saw the
/// letter ([`Message::order_ms`]): a letter dated in the far future is a
/// letter first seen now, and is on top only until a newer one comes.
///
/// An id is written ONCE and its time never moves; a letter that is gone
/// from its folder leaves this at the next read of that folder. The row is
/// the account's BY ITS NUMBER (`user`: the text of the number), whichever
/// way the host writes the account. Two devices of one account first see a
/// letter at different moments: for a letter whose own time is not
/// believed, they may order it differently (as each has its own
/// [`ReadState`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct FirstSeen {
    /// The text of the account's number.
    pub user: String,
    pub inbox: Vec<Seen>,
    pub sent: Vec<Seen>,
}
psibase_client_plugin::table!(FirstSeen as "FirstSeen", persistent, String, |row| row.user.clone());

/// The most ids a device remembers as read: past it the oldest are forgotten.
pub const MAX_READ: usize = 4096;

/// A letter as a view shows it.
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
    /// saw the letter where that is earlier ([`FirstSeen`]). Not for showing.
    pub order_ms: u64,
    /// The id of the letter it answers; empty: none.
    pub in_reply_to: String,
    /// Not opened on this device yet (a letter of the inbox; always false for one the account sent).
    pub unread: bool,
}

/// What `inbox` answers.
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

        /// The letters written to the signed-in account, opened by its
        /// vault. Signs nothing and sends nothing.
        fn inbox() -> Inbox;
        /// The letters the signed-in account wrote, from its own files,
        /// the newest first. Signs nothing.
        fn sent() -> Vec<Message>;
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
