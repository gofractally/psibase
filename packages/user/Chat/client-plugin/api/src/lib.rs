//! The interface of Chat's client plugin (`chat`'s `/client/client-plugin.wasm`).
//!
//! The plugin is the app: the pinned keys of everybody the account talks
//! to, the sealed store on the device, the conversations, and what travels
//! over the chain's mailbox. A view draws what these calls return and sends
//! what the user does; it owns only what its host alone has (a browser's
//! RTCPeerConnection, file pickers).
//!
//! THE ACCOUNT'S KEYS IN CHAT ARE NOT CHAT'S TO MAKE OR KEEP. They are
//! derived from the account's key roots, which come from its passkey: the
//! public halves by anybody, from what the account published (`key-roots`);
//! the private halves in the account's vault and nowhere else. The plugin
//! asks the vault, through its host, to sign and to open, and asks the user
//! nothing: see [`Api::open`] and [`keys`].
//!
//! HOW VALUES ARE WRITTEN. An account is its name (`alice`). A conversation,
//! a message, a call and a device are 16 bytes written as 32 lowercase hex
//! digits (a `String` here, so that a view compares and keys by them as they
//! are). Other bytes (`Vec<u8>`: an attachment) are hex text in
//! JSON, as psio writes them. Times are milliseconds since 1970. Every list
//! that can grow is a connection.
//!
//! WHO SUBMITS TRANSACTIONS. A host signs a transaction only when a call of
//! a page is at the root of it: a plugin acting on an event cannot submit.
//! So everything the plugin owes the chain after it RECEIVED something (the
//! acknowledgement that deletes the mail, the delivery receipts) is kept as
//! pending work, the event `sync_wanted` says so, and a view answers it by
//! calling [`Api::sync`]: one transaction for the whole batch. Every other
//! command of a view (`send_text`, `mark_read`, ...) carries the pending
//! work in its own transaction too.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "chat";

/// The most characters of `people`'s filter.
pub const MAX_FILTER: usize = 64;
/// The most people one `people` answers.
pub const MAX_PEOPLE: usize = 50;
/// The most conversations kept on a device.
pub const MAX_CONVERSATIONS: usize = 4096;
/// The title of the conversation of the account with itself (`open_dm` of one's own account).
pub const NOTES_TITLE: &str = "Notes to self";
/// For how long a message to an account that has published no key roots yet
/// (it has not signed in since accounts have them) is held on the device (`state::WAITING`) before it fails: 30 days, as the mailbox keeps a mail.
pub const HELD_MS: u64 = 30 * 24 * 60 * 60 * 1000;
/// The most bytes of a group's picture (chat-core `wire::MAX_PICTURE_BYTES`):
/// it rides, sealed, in the one message that brings its operation, which
/// must fit the mailbox's 16 KiB with a slot for each of 32 members.
pub const MAX_PICTURE_BYTES: usize = 8 * 1024;
/// What a group's picture may be (chat-core `wire::PICTURE_MIMES`).
pub const PICTURE_MIMES: [&str; 3] = ["image/webp", "image/jpeg", "image/png"];
/// The most accounts one `presence` tells of.
pub const MAX_PRESENCE: usize = 64;
/// The most accounts in one call, this one included (chat-core `wire::MAX_CALL_PARTIES`).
pub const MAX_CALL_PARTIES: usize = 4;
/// How long a call rings (chat-core `call::RING_MS`).
pub const RING_MS: u64 = 45_000;

/// `CallInfo::state`
pub mod call_state {
    /// This device called: it rings elsewhere.
    pub const RINGING_OUT: &str = "ringing-out";
    /// It rings here.
    pub const RINGING_IN: &str = "ringing-in";
    /// Accepted (here, or by somebody this device called): the connection is being made and checked.
    pub const CONNECTING: &str = "connecting";
    /// At least one connection is verified: media flows.
    pub const ACTIVE: &str = "active";
    pub const ENDED: &str = "ended";
}

/// `CallInfo::reason`, of a call that ended ("": it was hung up, here or there).
pub mod call_reason {
    pub const DECLINED: &str = "declined";
    pub const BUSY: &str = "busy";
    /// This device's call was not answered in time.
    pub const NO_ANSWER: &str = "no-answer";
    /// It rang here and was not answered (the caller gave up, or its time ran out).
    pub const MISSED: &str = "missed";
    /// This device's call, taken back before an answer.
    pub const CANCELLED: &str = "cancelled";
    /// It rang here and was answered on another device of the account.
    pub const ELSEWHERE: &str = "answered-elsewhere";
    /// It rang here and was declined on another device of the account.
    pub const DECLINED_ELSEWHERE: &str = "declined-elsewhere";
    /// The connection was not between the certificates the two accounts signed: nothing was sent or played.
    pub const UNVERIFIED: &str = "unverified";
    /// No connection could be made, or it was lost.
    pub const FAILED: &str = "failed";
    /// The group call that was to be joined is over.
    pub const OVER: &str = "over";
    /// Nobody could be reached at all: no device of the other account is open.
    pub const UNREACHABLE: &str = "unreachable";
}

/// `MessageLine::note` of a `call` line.
pub mod call_note {
    pub const MISSED: &str = "missed";
    pub const NO_ANSWER: &str = "no-answer";
    pub const CANCELLED: &str = "cancelled";
    pub const BUSY: &str = "busy";
    pub const DECLINED: &str = "declined";
    pub const ANSWERED: &str = "answered";
}

/// `MessageLine::kind`
pub mod kind {
    pub const TEXT: &str = "text";
    /// A call, as it ended for this account. `from` called; `note`: one of
    /// [`super::call_note`]; `text`: `video` or `voice`, a space, and the
    /// seconds it was talked for (0 unless `answered`).
    pub const CALL: &str = "call";
    /// A membership operation. `note`: one of [`super::group_note`];
    /// `from` did it; `text` is what it was done to (the group's name, or
    /// the accounts, separated by spaces).
    pub const GROUP: &str = "group";
    /// The keys of `from` changed. `text` is the account.
    pub const SAFETY: &str = "safety";
}

/// `MessageLine::note` of a `kind::GROUP` line.
pub mod group_note {
    pub const CREATED: &str = "created";
    pub const ADDED: &str = "added";
    pub const REMOVED: &str = "removed";
    pub const LEFT: &str = "left";
    pub const RENAMED: &str = "renamed";
    /// `from` changed the group's picture (`text`: the new one's hash, 64
    /// hex digits) or took it away (`text` empty).
    pub const PICTURE: &str = "picture";
}

/// `MessageLine::state`, of a message of the user's own. A message of
/// somebody else is always `sent`.
pub mod state {
    /// Stored here; its transaction is on its way.
    pub const SENDING: &str = "sending";
    /// Kept on this device and not sent yet; `note` says why. Either its
    /// recipient HAS PUBLISHED NO KEY ROOTS YET (it has not signed in): the
    /// message is sealed and sent when they appear, and fails after 30 days
    /// ([`super::HELD_MS`]). Or it is too large for the mailbox: it goes
    /// when a direct channel exists.
    pub const WAITING: &str = "waiting";
    /// The chain has it (the transaction was applied). Also a message
    /// that has NOBODY TO GO TO (a group whose only member is the user):
    /// it is kept here, sealed to the user's own key, with no transaction.
    pub const SENT: &str = "sent";
    /// Every recipient's device has stored it.
    pub const DELIVERED: &str = "delivered";
    /// Every recipient has read it. A note to oneself is `read` at once.
    pub const READ: &str = "read";
    /// The transaction was refused: `note` is why, in the host's words. See `retry`.
    pub const FAILED: &str = "failed";
}

/// `Status::keys`: what stands between the account and its keys in Chat
/// on this device. Only `READY` is Chat open; a view shows a screen that
/// says what each of the others means and what to do.
pub mod keys {
    /// `open` has not been asked yet.
    pub const NONE: &str = "";
    /// Chat is open: the vault answered for the keys the account published.
    pub const READY: &str = "ready";
    /// The account's key roots are not on the chain yet. The platform
    /// publishes them a moment after sign-in (Chat never does): `open` is
    /// asked again shortly. The user is asked nothing.
    pub const PENDING: &str = "pending";
    /// The account's vault is locked on this device: it is opened with
    /// the passkey, where the user signs in.
    pub const LOCKED: &str = "locked";
    /// This device's vault was opened with a passkey that is NOT the one
    /// the account's key roots were made with: it has other keys, which
    /// open nothing here.
    pub const OTHER_PASSKEY: &str = "other-passkey";
    /// This browser keeps the vault's storage apart from this page (a
    /// partitioned embedded frame), so the vault cannot be reached here.
    pub const APART: &str = "apart";
}

/// The file of Chat's folder in the account's Files that holds the
/// person's settings (`@<account>/apps/chat/settings`), sealed with the
/// app's key.
pub const SETTINGS_FILE: &str = "settings";

/// A failure of Chat's own kinds: the error's text begins `<kind>: `. (The
/// names are ChainMail's, for the same things.)
pub mod failure {
    /// The room the person gave Chat in their Files is too small for what
    /// was to be kept: the sentence says how much more is needed.
    pub const FILES_FULL: &str = "files-full";
    /// The person did not let Chat keep files (or ended it).
    pub const FILES_DECLINED: &str = "files-declined";
    /// Files is asking the person now; the same thing is done again after.
    pub const FILES_ASKED: &str = "files-asked";
    pub const ALL: [&str; 3] = [FILES_FULL, FILES_DECLINED, FILES_ASKED];
}

/// What Chat may keep in the account's Files, and what it keeps now.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Space {
    /// The person let Chat keep files.
    pub granted: bool,
    /// Bytes it may keep; 0 where not granted.
    pub quota: u64,
    /// Bytes it keeps.
    pub used: u64,
}

/// The person's settings: one sealed file in their Files, the same on
/// every device of the account.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Settings {
    /// HIDE MESSAGE LENGTH: what this account's devices keep ON THE CHAIN
    /// (every message that goes by the mailbox: a text, a reaction, a
    /// receipt, a group's operations, a missed call's line) is filled up
    /// with zeros to one of a few lengths before it is sealed. Off:
    /// nothing is added, and whoever reads the chain sees the length of
    /// each (never the content). What goes device to device is always
    /// filled up: it costs nothing.
    pub hide_length: bool,
}

impl Default for Settings {
    /// Hidden, until the person says otherwise.
    fn default() -> Settings {
        Settings { hide_length: true }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Status {
    /// Who is signed in; empty: nobody.
    pub user: String,
    /// One of [`keys`].
    pub keys: String,
    /// The version of the account's key roots that Chat is open with; 0: it is not open.
    pub key_version: u32,
    /// This device's id; empty before the first `open`.
    pub device: String,
    /// How introductions travel: `provider` (the dock's introducer: no
    /// transaction), `chain` (the page is not in the dock: the chain's
    /// signal, a transaction each, THE FALLBACK), or `none` (the page has
    /// not said yet).
    pub introducer: String,
    /// Work that waits for a transaction (mails to acknowledge, receipts
    /// and messages to send): not 0 means `sync` has something to do.
    pub pending: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ConvLine {
    pub conv: String,
    pub group: bool,
    /// The other account of a conversation of two; none for a group. THE
    /// USER'S OWN ACCOUNT: the conversation with oneself, "Notes to self".
    pub peer: Option<String>,
    /// A group's name; for a conversation of two, the other account's
    /// name; for the conversation with oneself, [`NOTES_TITLE`].
    pub title: String,
    pub last_text: String,
    pub last_at_ms: u64,
    pub last_from: Option<String>,
    pub unread: u32,
    /// From somebody the user has not accepted: shown under Requests.
    pub request: bool,
    pub safety_changed: bool,
    /// The other account of a conversation of two is here: a verified
    /// direct channel to one of its devices is open, or the page said so
    /// lately (`presence`). Always false for a group.
    pub online: bool,
    /// A message of the user's is `waiting`: for its recipient's key
    /// roots, or for a direct channel.
    pub waiting: bool,
    /// A group's picture, where it has one and its bytes are on this
    /// device: their SHA-256, 64 hex digits (`group_picture` gives the
    /// bytes; a view keeps them by this). None: a view draws the generated
    /// one. Always none for a request.
    pub picture: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Member {
    pub account: String,
    /// What the account says of itself in Profiles; empty: not known.
    pub name: String,
    /// The user's own name for it in Contacts; empty: not known.
    pub nickname: String,
    /// A path of the Profiles app's site; empty: none.
    pub avatar: String,
    pub online: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ConvInfo {
    pub conv: String,
    pub group: bool,
    pub title: String,
    /// A group's admin; none for a conversation of two.
    pub admin: Option<String>,
    pub members: Vec<Member>,
    pub request: bool,
    pub safety_changed: bool,
    pub draft: String,
    /// A group the user is no longer a member of: nothing can be sent.
    pub left: bool,
    /// As `ConvLine::picture`.
    pub picture: Option<String>,
    /// EVERY other member has a verified direct channel to this device
    /// now: what is written goes over it, with no transaction. False
    /// where there is nobody else.
    pub direct: bool,
    /// A group call is on here, as far as this device knows, that it is
    /// not in: `call_start` joins it.
    pub call_on: bool,
}

/// A connection to another device, for a view that tells of them.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Channel {
    /// 8 bytes, 16 hex digits.
    pub cid: String,
    pub account: String,
    pub device: String,
    /// Another device of the user's own account.
    pub own: bool,
    /// The far side proved it is that account's device, on this very
    /// connection (`hello`/`proof` over its DTLS fingerprints).
    pub verified: bool,
    /// How it was introduced: `provider` or `chain`.
    pub via: String,
    /// Bytes of introductions this device sent and received for it.
    pub intro_out: u32,
    pub intro_in: u32,
    /// When it was verified (ms); 0: not yet.
    pub verified_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Reaction {
    pub emoji: String,
    pub by: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AttachmentLine {
    pub index: u32,
    pub name: String,
    pub mime: String,
    pub size: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MessageLine {
    pub id: String,
    pub from: String,
    pub mine: bool,
    pub sent_ms: u64,
    /// One of [`kind`].
    pub kind: String,
    pub text: String,
    pub reply_to: Option<String>,
    /// The beginning of the message replied to, where it is on this device.
    pub reply_preview: Option<String>,
    pub reactions: Vec<Reaction>,
    /// Empty in a conversation that is still a request.
    pub attachments: Vec<AttachmentLine>,
    /// One of [`state`].
    pub state: String,
    pub note: String,
}

/// `Person::state`: what the chain says of the account.
pub mod person {
    /// It has published its key roots: a message is sealed to it and sent at once.
    pub const READY: &str = "ready";
    /// The account EXISTS and has published no key roots (it has not
    /// signed in since accounts have them; a service's account never
    /// will). A conversation with it can be opened and written in: the
    /// messages wait on this device (`state::WAITING`, "waiting for
    /// @name to sign in") and are sent when it does. It cannot be put in
    /// a group before that.
    pub const NO_KEY: &str = "no-key";
    /// The network has no account of this name. Only the name that was
    /// typed is ever answered so; nothing can be done with it.
    pub const NO_ACCOUNT: &str = "no-account";
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Person {
    pub account: String,
    pub nickname: String,
    pub name: String,
    pub avatar: String,
    /// One of [`person`].
    pub state: String,
    /// The user's own account: the conversation with it is "Notes to self".
    pub me: bool,
}

/// An attachment of a message being sent.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OutAttachment {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// A group's picture as a view gives it: already made small by the view
/// (at most [`MAX_PICTURE_BYTES`], one of [`PICTURE_MIMES`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OutPicture {
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// A group's picture as `group_picture` answers it. `hash` is the SHA-256
/// of `bytes`, which the plugin checked against the group's signed log.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Picture {
    pub hash: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Presence {
    pub account: String,
    pub online: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CallPeer {
    pub account: String,
    /// The one device of the account that is in the call ("": it only rings so far).
    pub device: String,
    /// The connection to it: 8 bytes as 16 hex digits, what `call_offer`, `call_answer`, `call_local` name.
    pub leg: String,
    /// `ringing` (not answered yet), `connecting`, `active`.
    pub state: String,
    /// THE CONNECTION TO IT IS THE ONE BOTH ACCOUNTS SIGNED: only then is anything sent to it or played from it.
    pub verified: bool,
    /// What it says it sends now.
    pub audio: bool,
    pub video: bool,
}

/// A call on this device, as it is now.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CallInfo {
    pub call: String,
    pub conv: String,
    pub group: bool,
    /// Who called.
    pub from: String,
    /// This device called.
    pub outgoing: bool,
    /// It was called as a video call.
    pub video: bool,
    /// One of [`call_state`].
    pub state: String,
    /// One of [`call_reason`], of a call that ended.
    pub reason: String,
    /// Every connection of the call is verified (and there is one).
    pub verified: bool,
    /// When it rang, and when its first connection was verified (0: not yet).
    pub at_ms: u64,
    pub active_ms: u64,
    /// What this device sends.
    pub audio: bool,
    pub camera: bool,
    pub peers: Vec<CallPeer>,
}

interface! {
    pub trait Api = "chat" {
        fn login(user: String, service: String, chain: String);
        /// What the app says of itself on the user's landing page.
        fn card() -> psibase_client_plugin::card::Card;

        // ---- the account's keys ----
        fn status() -> Status;
        /// OPENS CHAT for the signed-in account on this device, asking the
        /// user nothing: reads the account's key roots from the chain,
        /// asks the vault for the key of this device's store (every device
        /// of the account, with the same passkey, is given the same one,
        /// so there is no file to carry), reads the store and starts
        /// reading the inbox. What stands in the way is ANSWERED
        /// (`Status::keys`), not failed. Asked again, it tries again; where
        /// Chat is open it does nothing.
        fn open() -> Status;
        /// Does the work that waits for a transaction (`Status::pending`),
        /// in one: a view calls it when it hears `sync_wanted`. How many
        /// transactions it made (0: there was nothing to do).
        fn sync() -> u32;

        // ---- the person's settings ----
        /// The settings as this device has them: the default until Chat is
        /// open; from then on the newer of what this device kept and the
        /// file in the account's Files.
        fn settings() -> Settings;
        /// Holds on this device at once, and is written to the one sealed
        /// file in the account's Files for its other devices. SAVING ASKS
        /// THE PERSON NOTHING: where Files does not take it (Chat has no
        /// room there yet, the room is full, there is no fuel) the settings
        /// hold here all the same and `settings_note` says why.
        fn set_settings(settings: Settings);
        /// Empty: the settings are in the account's Files (sealed), where
        /// every device of the account reads them. Otherwise why they are
        /// on this device only, in plain words.
        fn settings_note() -> String;
        /// The room Chat has in the account's Files. Asks nobody.
        fn space() -> Space;
        /// THE PERSON ASKED for the settings to be kept in Files: where
        /// Chat has no room there yet, Files puts its own question (a first
        /// grant, 16 MiB), and then the settings are written. A refusal is
        /// one of `failure::*` with a sentence, never Files' own text.
        fn files_room() -> Space;

        // ---- conversations and messages ----
        /// Newest first.
        fn conversations(page: Page) -> Connection<ConvLine>;
        fn conversation(conv: String) -> ConvInfo;
        /// Oldest first: `last: n` is the newest page, and `before` its
        /// start cursor the page above it.
        fn messages(conv: String, page: Page) -> Connection<MessageLine>;
        /// Refused for a conversation that is still a request.
        fn attachment(conv: String, id: String, index: u32) -> Vec<u8>;
        /// The message's id. It is stored at once (`sending`); the call
        /// returns when its transaction was applied or refused (the
        /// line's `state` says which).
        fn send_text(conv: String, text: String, reply_to: Option<String>, attachments: Vec<OutAttachment>) -> String;
        fn react(conv: String, target: String, emoji: String, on: bool);
        fn delete_for_me(conv: String, id: String);
        /// Everything in `conv` is read, now. WHEN each message was first
        /// read is kept for all of the account's devices (the state entry
        /// `seen/<conv>/<message>`), and THE EARLIEST TIME HOLDS: reading it
        /// again, here or on another device, changes nothing.
        fn mark_read(conv: String);
        /// When a message of somebody else was first read, on any device
        /// of the account (ms); 0: it was not.
        fn seen_at(conv: String, id: String) -> u64;
        fn set_draft(conv: String, text: String);
        /// Tries a `failed` message again (one that waited 30 days for its
        /// recipient's key roots waits again).
        fn retry(conv: String, id: String);
        /// The conversation with an account, made if there is none. ANY
        /// ACCOUNT THAT EXISTS: one with no key roots yet can be written
        /// to, and what is written waits (`state::WAITING`). The user's
        /// own account: "Notes to self". Refused for a name that is no
        /// account.
        fn open_dm(account: String) -> String;
        /// `members`: the OTHERS, none to 31 of them. With none the group
        /// is its creator alone (no transaction: there is nobody to tell)
        /// and people are added later (`add_members`). Every member named
        /// must have published its key roots. `picture`: the group's picture from the
        /// start (as `set_group_picture`), in the same transaction.
        fn create_group(name: String, members: Vec<String>, picture: Option<OutPicture>) -> String;
        /// The added get the group's whole log, and what is written from
        /// then on: nothing that was written before they joined. Each
        /// must have published its key roots (an account that has not
        /// signed in yet is added after it has).
        fn add_members(conv: String, members: Vec<String>);
        fn remove_members(conv: String, members: Vec<String>);
        fn rename_group(conv: String, name: String);
        /// ANY MEMBER, as with the name. `bytes`: at most
        /// [`MAX_PICTURE_BYTES`]; `mime`: one of [`PICTURE_MIMES`]. A
        /// signed operation of the group's log names the picture by its
        /// SHA-256 (so every member's device shows the same one, and says
        /// who changed it); the bytes go sealed to the members in the same
        /// message, never to the chain in the clear. One transaction (none
        /// in a group of the user alone).
        fn set_group_picture(conv: String, bytes: Vec<u8>, mime: String);
        /// Any member: the group has no picture any more (a view draws the
        /// generated one). Nothing where it has none.
        fn remove_group_picture(conv: String);
        /// The group's picture (`ConvLine::picture` says there is one
        /// here). Refused for a conversation that is still a request.
        fn group_picture(conv: String) -> Picture;
        fn leave_group(conv: String);
        fn accept_request(conv: String);
        /// Deletes the conversation here; what comes for it later is
        /// dropped, until the user opens a conversation with that account.
        fn decline_request(conv: String);
        fn acknowledge_safety(conv: String);
        /// Who can be written to, at most 50, the user's own account first
        /// (`me`, where `filter` is empty or is part of its name or of
        /// "notes to self"): the accounts the user talks to whose name
        /// contains `filter`; THE ACCOUNT OF EXACTLY THAT NAME, whatever
        /// it is (`state`: ready, no key roots yet, or no such account:
        /// the directory of key roots says; Contacts is not
        /// needed); and, ONLY WHERE THE USER HAS LET CHAT LOOK NAMES UP IN
        /// CONTACTS (`contacts_lookup`), the account `filter` stands for
        /// there. It never raises a question of Contacts: a view calls it
        /// as the user types.
        fn people(filter: String) -> Vec<Person>;
        /// Whether Contacts lets Chat look names up, so that `people`
        /// finds a contact by the user's nickname for it. Asked of
        /// Contacts (`resolve_allowed`), which asks the user nothing.
        fn contacts_lookup() -> bool;
        /// The user's own press, "Search my contacts": `people(filter)`
        /// with what `filter` stands for in Contacts, asked of Contacts
        /// whatever it said before. Where the user has not decided yet,
        /// CONTACTS ASKS THEM, in its own view, and this call waits for
        /// the answer; it fails with Contacts' refusal (the kinds
        /// `declined`, or `needs-user` where the question was put off).
        fn people_in_contacts(filter: String) -> Vec<Person>;

        // ---- the introducer and the direct carrier (the page reports, the plugin decides) ----
        /// THE PEER INTRODUCER (`dock.peer`), which only the page reaches:
        /// what arrived there for this app, from `instance` of `from`
        /// (the node's words). An envelope of Chat's message schema; one
        /// that is not, or of a type that does not ride that carrier, is
        /// dropped. A knock, a welcome, or an INTRODUCTION (`intro`:
        /// sealed and signed; acted on only from the user's own account
        /// or one the user knows, after its signature verified).
        fn peer_in(from: String, instance: String, bytes: Vec<u8>);
        /// The accounts that knocked: "X wants to write to you" and nothing
        /// else (a knock has no content). Kept until this plugin stops.
        fn knocks() -> Vec<String>;
        /// The knocks to send now: one for each account a message is held
        /// for (it has published no key roots) that was not knocked at yet. The page
        /// sends each through `dock.peer` and says `knock_sent`.
        fn knocks_out() -> Vec<PeerOut>;
        /// The node took the knock for `to`: it is not sent again.
        fn knock_sent(to: String);
        /// The user is (not) writing in `conv`: said over the verified
        /// channels of its other members, to nobody else.
        fn typing(conv: String, on: bool);
        /// Whether the introducer can be reached: true in the dock with
        /// somebody signed in; false at the page's own address, where
        /// introductions fall back to the chain's signal. Said once by a
        /// page as it starts: connections of a page before it are dropped.
        fn intro_state(up: bool);
        /// Who of these accounts is here (`dock.peer.isPresent`, which only
        /// a contact is answered). Those that are, are said hello to.
        fn presence(accounts: Vec<Presence>);
        /// The offer or answer the page made for `cid` (ICE gathered).
        fn rtc_local(cid: String, sdp: String);
        /// The data channel of `cid` is open; the SHA-256 DTLS fingerprints
        /// (32 bytes each) of this side's and the other side's certificate,
        /// read from the descriptions actually applied.
        fn rtc_open(cid: String, fp_local: Vec<u8>, fp_remote: Vec<u8>);
        /// One frame that came over the channel of `cid`.
        fn rtc_frame(cid: String, bytes: Vec<u8>);
        fn rtc_closed(cid: String);
        fn rtc_failed(cid: String);
        /// The connections to other devices, as they are now.
        fn channels() -> Vec<Channel>;

        // ---- calls (DESIGN.md, "Calls") ----
        /// Calls the people of `conv` (at most [`MAX_CALL_PARTIES`] with
        /// the user), or joins the group call that is on there. The page
        /// HAS the microphone (and the camera) already: it asked before
        /// this. The call's id; `call_offer` events follow.
        fn call_start(conv: String, video: bool) -> String;
        /// Accepts the call that rings here (the page has the media).
        fn call_accept(call: String, video: bool);
        fn call_decline(call: String);
        /// Leaves the call, or stops calling.
        fn call_hangup(call: String);
        /// The offer or the answer the page made for the connection `leg` (ICE gathered).
        fn call_local(call: String, leg: String, sdp: String);
        /// The connection `leg` stands: the SHA-256 DTLS fingerprints (32
        /// bytes each) of the descriptions it uses, this side's and the
        /// other's. The plugin compares them with what the two accounts
        /// signed; the `call` event that follows says `verified`, or the
        /// connection is closed.
        fn call_connected(call: String, leg: String, fp_local: Vec<u8>, fp_remote: Vec<u8>);
        /// The connection `leg` could not be made, or ended.
        fn call_lost(call: String, leg: String);
        /// What this device sends now (mute, camera).
        fn call_media(call: String, audio: bool, video: bool);
        /// The call on this device, if any (and one that just ended).
        fn calls() -> Vec<CallInfo>;
    }
}

/// Something for the page to send through `dock.peer`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct PeerOut {
    pub to: String,
    /// The one instance of `to` it is for; empty: all of them.
    pub instance: String,
    /// An envelope of Chat's message schema.
    pub bytes: Vec<u8>,
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "chat.events" {
            /// Read that conversation's line and its thread again. An
            /// empty `conv`: the list of conversations.
            fn changed(conv: String);
            /// What `status()` answers changed.
            fn status();
            /// Work waits for a transaction: call `sync()`.
            fn sync_wanted();
            /// Send this through `dock.peer` (`instance` empty: to every
            /// instance of `to`).
            fn peer_send(to: String, instance: String, bytes: Vec<u8>);
            /// What `knocks()` answers changed: `from` knocked.
            fn knock(from: String);
            /// What `knocks_out()` answers changed.
            fn knock_wanted();

            /// `account` is (not) writing in `conv`: it said so over a verified channel.
            fn typing(conv: String, account: String, on: bool);
            /// Make an offer to that device (`rtc_local` with it).
            fn rtc_offer(cid: String, account: String, device: String);
            /// Take this offer and make an answer (`rtc_local` with it).
            fn rtc_answer(cid: String, account: String, device: String, sdp: String);
            /// Take this answer.
            fn rtc_accept(cid: String, sdp: String);
            /// One frame (at most 16 KiB) for the channel of `cid`.
            fn rtc_send(cid: String, bytes: Vec<u8>);
            fn rtc_close(cid: String);

            // ---- calls ----
            /// A call on this device changed: this is how it is now.
            fn call(info: CallInfo);
            /// Make a connection for the call's media to `account` and its offer (`call_local`).
            fn call_offer(call: String, leg: String, account: String);
            /// Take this offer, make the connection and its answer (`call_local`).
            fn call_answer(call: String, leg: String, account: String, sdp: String);
            /// Take this answer.
            fn call_accept(call: String, leg: String, sdp: String);
            /// Close that connection.
            fn call_close(call: String, leg: String);
        }
    }
}
