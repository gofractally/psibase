//! What a live query of Mail's plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest; its descriptions as text beside it,
//! `schema.graphql`). A view prepares its queries against it when it is
//! built, sends the prepared bytes and reads each answer with the reader
//! made for that query.
//!
//! ```graphql
//! type Query {
//!   inbox: Inbox              # null: not read yet
//!   sent: Sent                # null: not read yet
//!   letter(id: String!): Letter   # null: no such letter is held
//! }
//! ```
//!
//! Only the app's own view opens a live query. Each item says `followed`
//! (`psibase_client_plugin::live::Live`): false here, always. Nothing
//! tells the plugin of a new letter (the service says no event, and the
//! letter is a write to the sender's own files), so an answer is as of the
//! last read: when the query was opened with nothing held, or the last
//! `check()`. What the person does here (opens a letter, sends one) is
//! answered at once, from what is held.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";
/// The account's vault is locked, or is not on this device: no letter can be opened.
pub const VAULT_LOCKED: &str = "vault-locked";

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema.

/// A letter as a list shows it: without its text.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Row {
    /// The letter's id: 32 hex digits.
    pub id: String,
    /// The account that wrote it.
    pub from: String,
    /// The account it was written to.
    pub to: String,
    /// What the letter is about, as its writer put it.
    pub subject: String,
    /// How the letter begins: its first line with words, shortened.
    pub first_line: String,
    /// When it was written, by the sender's clock: milliseconds since 1970.
    pub time_ms: u64,
    /// The id of the letter it answers; empty: none.
    pub in_reply_to: String,
    /// Not opened on this device yet (a letter of the inbox; always false for one the account sent).
    pub unread: bool,
    /// The account sent it here and it is not stored yet: it is replaced when it is, and removed if it could not be.
    pub pending: bool,
}

/// One letter, whole.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Letter {
    /// What a list shows of it.
    pub row: Row,
    /// Plain text. It is shown as text and never rendered.
    pub body: String,
}

/// The letters written to the signed-in account, as of the last read.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Inbox {
    /// The newest first.
    pub letters: Vec<Row>,
    /// Letters that are there and could not be opened (not sealed to this account's key, changed, or not a letter).
    pub unopened: u32,
    /// When it was read, by this device's clock: milliseconds since 1970. For showing only: it orders nothing and is no id.
    pub read_ms: u64,
}

/// The letters the signed-in account wrote, as of the last read and with what it sent here since.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Sent {
    /// The newest first.
    pub letters: Vec<Row>,
    /// When it was read, by this device's clock: milliseconds since 1970. For showing only: it orders nothing and is no id.
    pub read_ms: u64,
}
