//! The interface of ChainMail's client plugin (`mail`'s `/client/client-plugin.wasm`).
//!
//! The plugin is the app: the store on the device, the pinned keys of
//! everybody written with, sending and receiving, the marks (read, stars,
//! labels, the trash), rules, search and what the devices of one account
//! tell each other. A view draws what these calls return and sends what
//! the person does; it owns only what its host alone has (a browser's data
//! channels, file pickers, the dock's peer introducer).
//!
//! HOW VALUES ARE WRITTEN. An account is its name (`alice`); an address is
//! `alice` or `alice@network`. A message, a thread, a draft and a device
//! are 16 bytes written as 32 lowercase hex digits. Other bytes are hex
//! text in JSON, as psio writes them. Times are milliseconds since 1970
//! unless a name ends in `_s` (seconds). Every list that can grow is a
//! connection.
//!
//! WHO SUBMITS TRANSACTIONS. A host signs a transaction only when a call of
//! a page is at the root of it. Everything here that costs a transaction
//! says so; reading mail costs none.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "mail";

/// The file of the account's Files folder for this app that holds the
/// person's settings, sealed with the app's key.
pub const SETTINGS_FILE: &str = "settings";
pub const MAX_FILTER: usize = 64;
pub const MAX_PEOPLE: usize = 50;
/// For how long a message to an account that has published no key roots is
/// held on the device before it fails.
pub const HELD_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// `Status::keys`
pub mod keys {
    /// The account's key roots are published: mail can be sealed to it and opened here.
    pub const READY: &str = "ready";
    /// The account has published no key roots yet. Nothing can be sealed
    /// to it, and nothing opened here. (The dock publishes them shortly
    /// after sign-in; the page says so and asks again.)
    pub const NO_ROOTS: &str = "no-roots";
    /// The vault that answers on this device is another passkey's.
    pub const OTHER_PASSKEY: &str = "other-passkey";
}

/// The folders every account has (`threads`' `folder`); a label is `label:<name>`.
pub mod folder {
    pub const INBOX: &str = "inbox";
    pub const STARRED: &str = "starred";
    pub const SENT: &str = "sent";
    pub const DRAFTS: &str = "drafts";
    pub const ALL: &str = "all";
    pub const SPAM: &str = "spam";
    pub const TRASH: &str = "trash";
    pub const LABEL: &str = "label:";
}

/// `mark`'s `what`.
pub mod mark {
    pub const READ: &str = "read";
    pub const UNREAD: &str = "unread";
    pub const STAR: &str = "star";
    pub const UNSTAR: &str = "unstar";
    /// Out of the inbox, kept.
    pub const ARCHIVE: &str = "archive";
    /// Back to where it arrived (out of the archive, the trash or spam).
    pub const INBOX: &str = "inbox";
    pub const TRASH: &str = "trash";
    /// Spam, and its sender's later mail too.
    pub const SPAM: &str = "spam";
    /// Not spam, and never its sender's.
    pub const NOT_SPAM: &str = "not-spam";
    /// Deleted for good from every device of the account.
    pub const DELETE: &str = "delete";
}

/// `MessageView::state`, of a message of the person's own.
pub mod state {
    /// Stored here; its transaction is on its way.
    pub const SENDING: &str = "sending";
    /// Kept on this device and not sent to everybody yet: `note` says who
    /// it waits for and why (an account with no key roots yet).
    pub const WAITING: &str = "waiting";
    /// The mailbox has it, or it went directly.
    pub const SENT: &str = "sent";
    /// Refused: `note` is why.
    pub const FAILED: &str = "failed";
    /// Somebody else's message.
    pub const RECEIVED: &str = "received";
}

/// ChainMail's own kinds of failure: a failure of one begins `<kind>: `, and the rest is for the person.
pub mod failure {
    /// The room the person gave ChainMail in their Files is too small for what was to be kept: the
    /// sentence says how much more is needed. The page offers the way to Files.
    pub const FILES_FULL: &str = "files-full";
    /// The person did not let ChainMail keep files (or ended it).
    pub const FILES_DECLINED: &str = "files-declined";
    /// Files is asking the person now; the same thing is done again after.
    pub const FILES_ASKED: &str = "files-asked";
    pub const ALL: [&str; 3] = [FILES_FULL, FILES_DECLINED, FILES_ASKED];
}

/// What ChainMail may keep in the account's Files (attachments), and what it keeps now.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Space {
    /// The person let ChainMail keep files.
    pub granted: bool,
    /// Bytes it may keep; 0 where not granted.
    pub quota: u64,
    /// Bytes it keeps.
    pub used: u64,
}

/// `Person::state` and `Refused::why`.
pub mod person {
    pub const READY: &str = "ready";
    /// The account exists and has published no key roots: it gets a knock, and the mail waits.
    pub const NO_KEYS: &str = "no-keys";
    pub const NO_ACCOUNT: &str = "no-account";
    /// An account of another network: mail between networks is not built yet.
    pub const OTHER_NETWORK: &str = "other-network";
    /// Not an address at all.
    pub const NOT_AN_ADDRESS: &str = "not-an-address";
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Status {
    /// Who is signed in; empty: nobody.
    pub user: String,
    /// The store on this device is open (`open`).
    pub open: bool,
    /// One of [`keys`].
    pub keys: String,
    /// This device's id.
    pub device: String,
    /// Unread messages in the inbox.
    pub unread: u32,
    /// Messages that wait (for a reader's keys).
    pub waiting: u32,
    /// How introductions travel: `host` (the dock's introducer) or `none`.
    pub introducer: String,
    /// The other devices of this account that are connected now.
    pub devices: u32,
    /// When the mailbox was last read, milliseconds; 0: never.
    pub synced_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Folder {
    /// One of [`folder`], or `label:<name>`.
    pub id: String,
    pub name: String,
    pub label: bool,
    /// A label's hue, 0 to 359.
    pub hue: u16,
    /// Unread threads (drafts: how many there are).
    pub unread: u32,
    pub total: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ThreadLine {
    /// The thread's id; of a draft that answers nothing, the draft's.
    pub thread: String,
    pub subject: String,
    /// The beginning of the latest message's text.
    pub snippet: String,
    /// Who wrote in it, as shown ("Alice", "me"), oldest first, each once.
    pub people: Vec<String>,
    /// The account whose picture stands for the thread (the latest writer who is not the person).
    pub face: String,
    /// Where that account's picture is (a path of the Profiles site); empty: it has none.
    pub face_avatar: String,
    /// Messages in it.
    pub count: u32,
    pub unread: bool,
    pub starred: bool,
    pub attachments: bool,
    pub labels: Vec<String>,
    pub last_ms: u64,
    /// It is, or has, a draft.
    pub draft: bool,
    /// A message of the person's own in it waits or failed.
    pub trouble: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AttachmentView {
    pub index: u32,
    pub name: String,
    pub mime: String,
    pub size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MessageView {
    pub id: String,
    pub from: String,
    /// The sender's name in Profiles; empty: none known.
    pub from_name: String,
    pub from_avatar: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    /// Only of the person's own messages.
    pub bcc: Vec<String>,
    pub subject: String,
    /// The text: Markdown.
    pub body: String,
    /// The same for a place that draws no formatting (a terminal): the marks taken away, the shape kept.
    pub body_text: String,
    pub sent_ms: u64,
    /// The sender's self-destruct date, seconds.
    pub expires_s: u32,
    /// When this device deletes it by the person's own timer (seconds); 0: it does not.
    pub delete_s: u32,
    pub attachments: Vec<AttachmentView>,
    pub mine: bool,
    pub read: bool,
    pub starred: bool,
    /// `inbox`, `archive`, `trash` or `spam`.
    pub place: String,
    pub labels: Vec<String>,
    /// One of [`state`].
    pub state: String,
    pub note: String,
    /// It came, or went, over a direct channel: no transaction.
    pub direct: bool,
    /// A draft (not sent): `send` or `discard_draft` it.
    pub draft: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ThreadView {
    pub thread: String,
    pub subject: String,
    pub labels: Vec<String>,
    /// Oldest first; a draft last.
    pub messages: Vec<MessageView>,
}

/// An attachment of a message being written: what `attach` answered.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Attached {
    pub name: String,
    pub mime: String,
    pub size: u64,
    /// The attachment's key and its chunks' names: opaque to a view, handed back in `send`.
    pub token: Vec<u8>,
}

/// A message being written.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Compose {
    /// The draft it is; empty: none yet (`save_draft` gives it one).
    pub draft: String,
    /// Addresses as typed, one each.
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub body: String,
    /// The message it answers; empty: none.
    pub in_reply_to: String,
    /// Seconds until it self-destructs; 0: the person's default.
    pub ttl_s: u32,
    pub attachments: Vec<Attached>,
}

/// A recipient a send could not take, and why (one of [`person`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Refused {
    pub address: String,
    pub why: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Sent {
    /// The message; empty: nothing was sent (`refused` says why).
    pub id: String,
    pub thread: String,
    /// One of [`state`].
    pub state: String,
    pub note: String,
    /// Recipients that are no address, no account, or of another network: nothing was sent to anybody.
    pub refused: Vec<Refused>,
    /// Recipients with no key roots yet: a knock went to each, and the message waits for them.
    pub waiting: Vec<String>,
    /// How many transactions it took (0: it went directly, or only waits).
    pub transactions: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Person {
    pub account: String,
    /// What Contacts calls it; empty: nothing.
    pub nickname: String,
    pub name: String,
    pub avatar: String,
    /// One of [`person`].
    pub state: String,
    pub me: bool,
}

/// `field`: `from` `to` `subject` `body` `has-attachment`; `action`:
/// `label` `star` `archive` `trash` `spam` `read`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RuleView {
    /// Its number; 0 in `rule_add`.
    pub n: u32,
    pub field: String,
    pub contains: String,
    pub action: String,
    pub label: String,
}

/// The person's settings: one sealed file in their Files, the same on every device.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Settings {
    /// Added under what the person writes.
    pub signature: String,
    /// The self-destruct time of what the person sends, seconds (an hour to a year).
    pub ttl_s: u32,
    /// "Delete N after I read it": seconds after first reading that this
    /// account's devices delete a received message; 0: never. Never sent to anybody.
    pub read_timer_s: u32,
    /// WHERE MAIL IS KEPT. Leave it on the network until the sender's date
    /// (the device does not `take` it).
    pub keep_network: bool,
    /// A sealed copy in the person's own Files at their host (one transaction a message).
    pub copy_host: bool,
    /// Download to this device. (Without it only what is being read is kept, until the page closes.)
    pub keep_device: bool,
    /// The devices of the account send each other what the other lacks, directly.
    pub sync_devices: bool,
    /// Notifications: `all`, `inbox` (not spam, not what a rule archived) or `none`.
    pub notify: String,
    /// HIDE MESSAGE LENGTH: what this account's devices keep ON CHAIN (a
    /// message in the mailbox, the pieces of a file in Files) is padded
    /// to one of a few lengths. Off: nothing is added, and whoever reads
    /// the chain sees the compressed length of each (never the content).
    /// What goes device to device is always padded: it costs nothing.
    pub hide_length: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { signature: String::new(), ttl_s: 30 * 24 * 60 * 60, read_timer_s: 0, keep_network: true, copy_host: false, keep_device: true, sync_devices: true, notify: "inbox".to_string(), hide_length: true }
    }
}

/// A direct connection as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Channel {
    pub cid: String,
    pub account: String,
    pub device: String,
    /// Another device of the person's own account.
    pub own: bool,
    pub verified: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Presence {
    pub account: String,
    pub online: bool,
}

interface! {
    pub trait Api = "mail" {
        fn login(user: String, service: String, chain: String);
        /// What the landing page shows of this app.
        fn card() -> psibase_client_plugin::card::Card;

        fn status() -> Status;
        /// Opens the store on this device for the signed-in account and
        /// reads the mailbox once. No transaction.
        fn open() -> Status;
        /// Reads the mailbox: fetches, checks, opens and files what is
        /// new, drops what has passed its date, and releases what waited
        /// for a reader's keys. Returns how many new messages came. No
        /// transaction unless the person chose not to keep mail on the
        /// network (then one `take` for all of them) or something waited
        /// (then its send).
        fn sync() -> u32;

        fn folders() -> Vec<Folder>;
        /// The threads of a folder that match `query` (the search field's
        /// text; empty: all), newest first. With a query that says `in:`
        /// the folder is not looked at.
        fn threads(folder: String, query: String, page: Page) -> Connection<ThreadLine>;
        fn thread(thread: String) -> ThreadView;

        /// Sends. One transaction for the whole message (every reader's
        /// pointer, the blind copies, the knocks), none where every reader
        /// has a direct channel. Its draft goes.
        fn send(message: Compose) -> Sent;
        /// Keeps a message being written; returns its draft id. No transaction.
        fn save_draft(message: Compose) -> String;
        fn draft(id: String) -> Compose;
        fn discard_draft(id: String);
        /// A new message that answers `id`: `how` is `reply`, `all` or `forward`.
        fn answer(id: String, how: String) -> Compose;
        /// Tries a failed or waiting message again.
        fn retry(id: String);

        /// Does `what` (one of [`mark`]) to these messages; with `threads`,
        /// to every message of these threads.
        fn mark(ids: Vec<String>, what: String, threads: bool);
        fn label(ids: Vec<String>, label: String, on: bool, threads: bool);
        fn label_create(name: String, hue: u16);
        /// The label goes, from every message too.
        fn label_delete(name: String);
        /// The trash and spam emptied for good.
        fn empty(folder: String) -> u32;

        fn rules() -> Vec<RuleView>;
        fn rule_add(rule: RuleView) -> u32;
        fn rule_remove(n: u32);
        fn settings() -> Settings;
        /// Kept on this device, and as one sealed file in the account's Files (one transaction).
        fn set_settings(settings: Settings);
        /// Empty: the settings are in the account's Files (sealed), where
        /// the person's other devices read them. Otherwise why they are on
        /// this device only, in plain words; `set_settings` again tries again.
        fn settings_note() -> String;

        /// Seals `bytes` (a whole file, at most 4 MiB a call here) into
        /// chunks kept in the person's Files folder for the app: one
        /// transaction a chunk. Files asks the person once whether
        /// ChainMail may keep files for the account.
        /// The room is looked at BEFORE anything is written: with no
        /// grant Files asks; with one too small this fails `files-full`,
        /// saying how much more is needed, and nothing was written.
        fn attach(name: String, mime: String, bytes: Vec<u8>) -> Attached;
        /// What ChainMail keeps in the account's Files and may. Asks nobody.
        fn space() -> Space;
        /// An attachment's bytes: fetched from its sender's Files, checked and opened.
        fn attachment(id: String, index: u32) -> Vec<u8>;

        /// Who `filter` may be: accounts written with before, and the
        /// account of exactly that name. Contacts is not asked.
        fn people(filter: String) -> Vec<Person>;
        /// The same, and Contacts is asked what `filter` stands for: only
        /// when the person pressed for it (Contacts may ask them first).
        fn people_in_contacts(filter: String) -> Vec<Person>;
        /// The accounts that knocked: they want to write and could not seal to this account.
        fn knocks() -> Vec<String>;
        /// The person has seen the knock: one transaction.
        fn knock_seen(from: Vec<String>);

        // ---- the carriers: the page reports, the plugin decides ----
        /// A blob of the app's message schema that came through `dock.peer`.
        fn peer_in(from: String, instance: String, bytes: Vec<u8>);
        /// At every start of the page: whether it is in the dock (the introducer is there).
        fn intro_state(up: bool);
        fn presence(accounts: Vec<Presence>);
        /// The person is writing to these addresses: where both are
        /// here a direct connection is made meanwhile, so that the
        /// message goes with no transaction. Costs nothing, sends
        /// nothing to an account that has no keys.
        fn expect(accounts: Vec<String>);
        fn rtc_local(cid: String, sdp: String);
        fn rtc_open(cid: String, fp_local: Vec<u8>, fp_remote: Vec<u8>);
        fn rtc_frame(cid: String, bytes: Vec<u8>);
        fn rtc_closed(cid: String);
        fn rtc_failed(cid: String);
        fn channels() -> Vec<Channel>;
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "mail.events" {
            /// Read the folders and the list again; `thread` not empty: that thread too.
            fn changed(thread: String);
            /// What `status()` answers changed.
            fn status();
            /// New mail came: `from` (as shown), `subject`, `thread`. For a notification, by the person's choice.
            fn arrived(from: String, subject: String, thread: String);
            /// Send this through `dock.peer` (`instance` empty: to every instance of `to`).
            fn peer_send(to: String, instance: String, bytes: Vec<u8>);
            fn rtc_offer(cid: String, account: String, device: String);
            fn rtc_answer(cid: String, account: String, device: String, sdp: String);
            fn rtc_accept(cid: String, sdp: String);
            fn rtc_send(cid: String, bytes: Vec<u8>);
            fn rtc_close(cid: String);
        }
    }
}
