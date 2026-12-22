//! The interface of Chat's client plugin (`chat`'s `/client/client-plugin.wasm`).
//!
//! The plugin is the app: the account's chat identity, the pinned keys of
//! everybody it talks to, the sealed store on the device, the
//! conversations, and what travels over the chain's mailbox. A view draws
//! what these calls return and sends what the user does; it owns only what
//! its host alone has (the vault's seal and open of the seed, a browser's
//! RTCPeerConnection, file pickers).
//!
//! HOW VALUES ARE WRITTEN. An account is its name (`alice`). A conversation,
//! a message, a call and a device are 16 bytes written as 32 lowercase hex
//! digits (a `String` here, so that a view compares and keys by them as they
//! are). Other bytes (`Vec<u8>`: the seed, an attachment) are hex text in
//! JSON, as psio writes them. Times are milliseconds since 1970. Every list
//! that can grow is a connection.
//!
//! WHO SUBMITS TRANSACTIONS. A host signs a transaction only when a call of
//! a page is at the root of it: a plugin acting on an event cannot submit.
//! So everything the plugin owes the chain after it RECEIVED something (the
//! acknowledgement that deletes the mail, the delivery receipts) is kept as
//! pending work, the event `sync_wanted` says so, and a view answers it by
//! calling [`Api::sync`]: one transaction for the whole batch. Every other
//! command of a view that sends something (`send_text`, `react`, ...)
//! carries the pending work in its own transaction too.
//!
//! READING SENDS NOTHING. A page shows a conversation because its address
//! says so, which is no press of the user's (and another app can open that
//! address): `mark_read` changes the device only. The read receipts wait
//! there, and go with the next thing the user sends IN THAT CONVERSATION
//! (`send_text`, `react`, `retry`): over the channel to their account, or
//! in that command's transaction. Never in a transaction of their own, and
//! never in `sync`'s.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{GraphqlObject, JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub mod live;

pub const SERVICE: &str = "chat";

/// The file of the account's Files folder for this app that holds the
/// chat seed, sealed by the vault (`settings_read`, `settings_write`).
pub const SEED_FILE: &str = "identity";
/// The most bytes of that file.
pub const MAX_SEED_FILE: usize = 4096;
/// A chat seed.
pub const SEED_LEN: usize = 32;
/// The most characters of `people`'s filter.
pub const MAX_FILTER: usize = 64;
/// The most people one `people` answers.
pub const MAX_PEOPLE: usize = 50;
/// The most conversations kept on a device.
pub const MAX_CONVERSATIONS: usize = 4096;
/// The title of the conversation of the account with itself (`open_dm` of one's own account).
pub const NOTES_TITLE: &str = "Notes to self";
/// For how long a message to an account that has no chat key yet is held on
/// the device (`state::WAITING`) before it fails: 30 days, as the mailbox keeps a mail.
pub const HELD_MS: u64 = 30 * 24 * 60 * 60 * 1000;
/// The most bytes of a group's picture (chat-core `wire::MAX_PICTURE_BYTES`):
/// it rides, sealed, in the one message that brings its operation, which
/// must fit the mailbox's 16 KiB with a slot for each of 32 members.
pub const MAX_PICTURE_BYTES: usize = 8 * 1024;
/// What a group's picture may be (chat-core `wire::PICTURE_MIMES`).
pub const PICTURE_MIMES: [&str; 3] = ["image/webp", "image/jpeg", "image/png"];
/// The most accounts one `presence` tells of.
pub const MAX_PRESENCE: usize = 64;
/// What every method of calls answers today.
pub const NOT_BUILT: &str = "not built yet";

/// How a method fails while the seed that was opened in this instance last
/// is another account's than the one signed in (see WHOSE, above the
/// interface).
pub const LOCKED: &str = "locked";

/// `MessageLine::kind`
pub mod kind {
    pub const TEXT: &str = "text";
    /// A call that was not answered. `note`: `video` or `voice`.
    pub const MISSED: &str = "missed";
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
    /// recipient HAS NO CHAT KEY YET (it never opened Chat): the message is
    /// sealed and sent when the key appears, and fails after 30 days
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

// (The `///` lines of `Status` and `ConvLine` are published: each is its
// type's or field's description in the plugin's query schema, [`live`].)

/// Who is signed in, and how the account's chat identity stands on this device and on the chain.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Status {
    /// Who is signed in; empty: nobody.
    pub user: String,
    /// The plugin has the account's chat seed (`unlock`).
    pub unlocked: bool,
    /// The chain's key row for the account holds exactly the keys of that seed.
    pub published: bool,
    /// The chain has a key row for the account with OTHER keys than this
    /// seed's (another seed was published). Nothing is published over it
    /// except by `publish_keys`, which the user asks for.
    pub mismatch: bool,
    /// The version of the chain's key row for the account; 0: it has none.
    pub key_version: u32,
    /// This device's id; empty before the first `unlock`.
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

/// A conversation as a list shows it.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct ConvLine {
    /// The conversation's id: 32 hex digits.
    pub conv: String,
    /// A group; false: a conversation of two.
    pub group: bool,
    /// The other account of a conversation of two; none for a group. THE
    /// USER'S OWN ACCOUNT: the conversation with oneself, "Notes to self".
    pub peer: Option<String>,
    /// A group's name; for a conversation of two, the other account's
    /// name; for the conversation with oneself, "Notes to self".
    pub title: String,
    /// The beginning of the conversation's last line; empty: it has none to show.
    pub last_text: String,
    /// The time that line says, in milliseconds since 1970: what the lists are ordered by.
    pub last_at_ms: u64,
    /// The account that line is of; none: no line yet.
    pub last_from: Option<String>,
    /// The messages of others in it that the user has not read.
    pub unread: u32,
    /// From somebody the user has not accepted: shown under Requests.
    pub request: bool,
    /// The keys of somebody in it changed, and the user has not acknowledged it.
    pub safety_changed: bool,
    /// The other account of a conversation of two is here: a verified
    /// direct channel to one of its devices is open, or the page said so
    /// lately (`presence`). Always false for a group.
    pub online: bool,
    /// A message of the user's is `waiting`: for its recipient's first
    /// chat key, or for a direct channel.
    pub waiting: bool,
    /// A group's picture, where it has one and its bytes are on this
    /// device: their SHA-256, 64 hex digits (`group_picture` gives the
    /// bytes; a view keeps them by this). None: a view draws the generated
    /// one. Always none for a request.
    pub picture: Option<String>,
}

/// One member of a conversation.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Member {
    /// The member's account.
    pub account: String,
    /// What the account says of itself in Profiles; empty: not known.
    pub name: String,
    /// The user's own name for it in Contacts; empty: not known.
    pub nickname: String,
    /// A path of the Profiles app's site; empty: none.
    pub avatar: String,
    /// The account is here: a verified direct channel to one of its
    /// devices is open, or the page said so lately (`presence`). Never
    /// true of the user.
    pub online: bool,
}

/// One conversation: who is in it and how it stands.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct ConvInfo {
    /// The conversation's id, 32 hex digits.
    pub conv: String,
    /// A group; false: a conversation of two (or of the user alone).
    pub group: bool,
    /// A group's name, the other account's name, or "Notes to self".
    pub title: String,
    /// A group's admin; none for a conversation of two.
    pub admin: Option<String>,
    /// A group's members, the user among them; of a conversation of two,
    /// the other account.
    pub members: Vec<Member>,
    /// Somebody the user has not accepted wrote first: it is shown as a
    /// request until the user accepts or declines.
    pub request: bool,
    /// The chat keys of somebody in it changed and the user has not
    /// acknowledged that.
    pub safety_changed: bool,
    /// What the user wrote here and has not sent.
    pub draft: String,
    /// A group the user is no longer a member of: nothing can be sent.
    pub left: bool,
    /// As `ConvLine::picture`.
    pub picture: Option<String>,
    /// EVERY other member has a verified direct channel to this device
    /// now: what is written goes over it, with no transaction. False
    /// where there is nobody else.
    pub direct: bool,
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

/// One reaction to a message, and who gave it.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Reaction {
    /// The reaction, as it was typed.
    pub emoji: String,
    /// The accounts that gave it.
    pub by: Vec<String>,
}

/// One file of a message: what it is, not its bytes (`attachment` gives them).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct AttachmentLine {
    /// Which of the message's files it is, from 0.
    pub index: u32,
    /// The file's name, as its sender gave it.
    pub name: String,
    /// The file's media type, as its sender gave it.
    pub mime: String,
    /// How many bytes it is.
    pub size: u32,
}

/// One line of a conversation.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct MessageLine {
    /// The message's id, 32 hex digits.
    pub id: String,
    /// The account that wrote it (of a line that is no message: the
    /// account it is about, see `kind`).
    pub from: String,
    /// The user wrote it.
    pub mine: bool,
    /// The time the line stands at, in milliseconds: its sender's, never
    /// one that had not come yet when it arrived.
    pub sent_ms: u64,
    /// `text`: a message. `missed`: a call that was not answered (`note`:
    /// `video` or `voice`). `group`: a membership operation (`note`: what
    /// was done; `text`: what it was done to). `safety`: the chat keys of
    /// `from` changed.
    pub kind: String,
    /// What it says.
    pub text: String,
    /// The id of the message it replies to, where it replies to one.
    pub reply_to: Option<String>,
    /// The beginning of the message replied to, where it is on this device.
    pub reply_preview: Option<String>,
    /// The reactions it was given.
    pub reactions: Vec<Reaction>,
    /// Empty in a conversation that is still a request.
    pub attachments: Vec<AttachmentLine>,
    /// Of the user's own message: `sending` (its transaction is on its
    /// way), `waiting` (kept here and not sent yet: `note` says why),
    /// `sent` (the chain has it), `delivered` (every recipient's device
    /// has it), `read` (every recipient read it), `failed` (`note` says
    /// why). A line of somebody else says `sent`.
    pub state: String,
    /// What `kind` and `state` say it is.
    pub note: String,
}

/// `Person::state`: what the chain says of the account.
pub mod person {
    /// It has chat keys: a message is sealed to it and sent at once.
    pub const READY: &str = "ready";
    /// The account EXISTS and has set no chat key (it never opened Chat;
    /// a service's account never will). A conversation with it can be
    /// opened and written in: the messages wait on this device
    /// (`state::WAITING`) and are sent the first time it opens Chat. It
    /// cannot be put in a group before that.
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
    pub cid: String,
    pub verified: bool,
}

// WHOSE. A seed is the account's that opened it (`unlock`). No host
// signs a second account into a live instance today (an instance has one
// user, and `login` is its first message, sent once): the plugin does
// not lean on that. Should ANOTHER account be signed in to this
// instance (the two told apart by their numbers), the seed is dropped
// there and then: its keys and all that was opened under them leave the
// plugin, and nothing is sent or taken in under them. To the account
// signed in, every method that answers or changes an account's chat
// data fails with `locked` ([`LOCKED`]) until it opens a seed of its
// own; `status` and `card` are those of a device whose seed is not
// open; `knocks` are the knocks at that account; `peer_in` notes a
// knock at it and takes nothing else. The first account, signed in
// again, opens its seed as at a first use. Where no seed was opened,
// each method says what it always said. A live query's fields fail the
// same way ([`live`]), and an open query is answered again at each
// sign-in.
interface! {
    pub trait Api = "chat" {
        fn login(user: String, service: String, chain: String);
        /// What the app says of itself on the user's landing page.
        fn card() -> psibase_client_plugin::card::Card;
        /// What waits for the person in Chat, for the app's icon
        /// (`psibase_client_plugin::badge`). `count`: the conversations
        /// that hold something they have not viewed, each one however many
        /// messages it holds; a message request is one until it is
        /// accepted or declined. A notice for each of the newest of them,
        /// about its newest unread message. Not unlocked on this device:
        /// 0 and no notices. Answered to this app's own view only.
        fn badge() -> psibase_client_plugin::badge::Badge;

        // ---- identity ----
        fn status() -> Status;
        /// A LIVE QUERY: `query` is the bytes of a request prepared against
        /// this plugin's published schema ([`live::SCHEMA`]); each item's
        /// `answer` is the pql answer to it, from what the plugin holds,
        /// and another item follows whenever that answer is another. It
        /// asks nobody and does nothing. Only this app's own view opens one.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        /// THE VIEW OPENED A CONVERSATION. A query starts nothing, so the
        /// view says it: what is held in it for the other account's first
        /// chat key is looked at again, a direct channel to the people in
        /// it is wanted (through the dock's introducer only: this never
        /// costs a transaction), and Profiles is asked for the names that
        /// are not known or not fresh (never as its first question to the
        /// user). What that brings is said by the open queries. Fails
        /// with `locked` where the queries do, and where there is no such
        /// conversation.
        ///
        /// WHILE THE NODE SENDS NO EVENTS (an item's `followed` is false)
        /// it also does what [`refresh`](Api::refresh) does, after the
        /// rest, and is answered when that is done; where that read
        /// failed, with its failure.
        fn opened(conv: String);
        /// THE PERSON OPENED CHAT, OR CAME BACK TO THE LIST. While the
        /// node sends the plugin its service's events this does nothing:
        /// they say all that changes. WHILE IT SENDS NONE (an item's
        /// `followed` is false) nothing of others arrives by itself, and
        /// the plugin reads nothing because time passed: this is when it
        /// reads, once, what the chain holds for the account that it has
        /// not heard of (the keys of the accounts it knows, and the inbox
        /// to its end), and what that brings is said by the open queries
        /// and the events, as always. Answered when it is done; a read the
        /// node did not answer fails this call with the reason, and
        /// nothing tries again until the person acts again. At most one
        /// such read is on its way: a call that comes meanwhile waits for
        /// it and ends as it ends. Fails with `locked` where the queries
        /// do.
        fn refresh();
        /// Whether the account has no chat keys on the chain: a view that
        /// finds no seed file then makes a seed. (With a key row and no
        /// seed file, the seed is on another device or lost.)
        fn make_seed_needed() -> bool;
        /// The account's 32-byte chat seed, which the view opened with the
        /// vault. Derives the keys, opens the store of this device, reads
        /// the chain's key row and starts reading the inbox. The seed is
        /// kept in memory only.
        fn unlock(seed: Vec<u8>) -> Status;
        /// Sets the chain's key row to this seed's keys: one transaction
        /// (`setKeys`). Where the row holds other keys (`mismatch`) this
        /// is the user's "use this device's key", and the version rises.
        fn publish_keys() -> Status;
        /// The seed's file (`apps/chat/identity` of the account's files,
        /// the vault's sealed bytes), through the Files app's plugin.
        /// None: there is none.
        fn settings_read() -> Option<Vec<u8>>;
        /// One transaction; Files asks the user once whether Chat may keep
        /// files for the account.
        fn settings_write(bytes: Vec<u8>);
        /// Does the work that waits for a transaction (`Status::pending`),
        /// in one: a view calls it when it hears `sync_wanted`. How many
        /// transactions it made (0: there was nothing to do).
        fn sync() -> u32;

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
        /// Everything in `conv` is read, now, ON THE DEVICE: no transaction
        /// and nothing over any carrier (the receipts wait for the user's
        /// next message in `conv`; the crate's head). WHEN each message was first
        /// read is kept for all of the account's devices (the state entry
        /// `seen/<conv>/<message>`), and THE EARLIEST TIME HOLDS: reading it
        /// again, here or on another device, changes nothing.
        fn mark_read(conv: String);
        /// When a message of somebody else was first read, on any device
        /// of the account (ms); 0: it was not.
        fn seen_at(conv: String, id: String) -> u64;
        fn set_draft(conv: String, text: String);
        /// Tries a `failed` message again (one that waited 30 days for a
        /// chat key waits again).
        fn retry(conv: String, id: String);
        /// The conversation with an account, made if there is none. ANY
        /// ACCOUNT THAT EXISTS: one with no chat key yet can be written
        /// to, and what is written waits (`state::WAITING`). The user's
        /// own account: "Notes to self". Refused for a name that is no
        /// account.
        fn open_dm(account: String) -> String;
        /// `members`: the OTHERS, none to 31 of them. With none the group
        /// is its creator alone (no transaction: there is nobody to tell)
        /// and people are added later (`add_members`). Every member named
        /// must have a chat key. `picture`: the group's picture from the
        /// start (as `set_group_picture`), in the same transaction.
        fn create_group(name: String, members: Vec<String>, picture: Option<OutPicture>) -> String;
        /// The added get the group's whole log, and what is written from
        /// then on: nothing that was written before they joined. Each
        /// must have a chat key (an account that has not opened Chat yet
        /// is added after it has).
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
        /// it is (`state`: ready, no chat key yet, or no such account:
        /// Chat's own service says, asking Accounts; Contacts is not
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
        /// The accounts that knocked at the account that is signed in: "X
        /// wants to write to you" and nothing else (a knock has no
        /// content). Kept until this plugin stops.
        fn knocks() -> Vec<String>;
        /// The knocks to send now: one for each account a message is held
        /// for (it has no chat key) that was not knocked at yet. The page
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

        // ---- declared, not built (calls): every one answers `NOT_BUILT` ----
        fn call_start(conv: String, video: bool) -> String;
        fn call_accept(call: String);
        fn call_decline(call: String);
        fn call_hangup(call: String);
        fn call_sdp(call: String, cid: String, kind: String, sdp: String, fp_local: Vec<u8>, fp_remote: Vec<u8>);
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
            /// What `badge()` answers is another value now: the whole of it.
            fn badge_changed(badge: psibase_client_plugin::badge::Badge);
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

            // ---- declared for calls; not emitted yet ----
            fn call(call: String, conv: String, from: String, video: bool, state: String, reason: String, verified: bool, peers: Vec<CallPeer>);
            fn call_sdp(call: String, cid: String, kind: String, sdp: String);
        }
    }
}
