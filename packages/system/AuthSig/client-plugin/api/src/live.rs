//! What a live query of auth-sig's plugin selects from (`live(query)`,
//! gofractally/psibase#2712).
//!
//! The plugin publishes ONE schema: [`SCHEMA`], the bytes of the file
//! `schema.bin` beside this crate's sources; `schema.graphql` there is the
//! same schema as text, with what the plugin says of every type and field.
//! A view prepares its queries against it when it is built (psio's
//! `pql_query!`; a page: psio's `prepareArtifact`), sends the prepared
//! bytes, and reads each answer with the reader made for that query.
//! Nothing is compiled when it runs, by anybody.
//!
//! ```graphql
//! type Query {
//!   status(account: String!): Status   # "": the signed-in account's own
//!   partnerOf: [Status!]               # the accounts it is the recovery partner of
//!   waiting: [Status!]                 # those of them that wait for it
//! }
//! ```
//!
//! Only auth-sig's own view may open a query (its page, its view in a
//! terminal): what is answered is read as the signed-in person, signed in
//! to auth-sig, and the two lists are answered by the chain to that person
//! alone.
//!
//! A field that fails is null in the answer and its reason is among the
//! answer's errors: [`NOT_SIGNED_IN`] for nobody, or why it could not be
//! read, in words. A failure is never an empty list and never "no record".
//! When it can be read again the same open query is answered again.
//!
//! EVERY ANSWER IS MADE OF WHAT THE PLUGIN HOLDS (its picture of the
//! account), and each item says the block that is as of. What is held is
//! kept by the service's one event, which names the account that changed
//! and carries nothing of its record: what the event names is read again at
//! the event's block, and every open query that selects it is answered
//! again. NOTHING IS READ BECAUSE TIME PASSED: a pause that runs out, the
//! change that takes effect with it and a replaced owner key that expires
//! are no action and no event. The answer carries the times ([`Status`]'s
//! `until`, a replaced key's `expires`) and a view shows them.
//!
//! `followed` of an item: true while the node sends this plugin the
//! service's events AND the service tells the signed-in account of
//! everything the query selects. It tells an account of itself, and a
//! recovery partner of its accounts. So an item is NOT followed:
//! - while the events are not followed (the node has no place for another
//!   subscriber, the connection was lost): what is held stays as it is;
//! - where the query selects the record of ANOTHER account whose recovery
//!   partner the signed-in account is not: no event comes for it. It is as
//!   of when a query on it was last opened, and opening one reads it again
//!   (navigation). A page says "not live" then.
//!
//! `pending` is never set: nothing the person did is shown before the chain
//! says it.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema. What is
// about how the plugin does it is written with `//`.

/// A key of an account, as far as a screen says it.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Key {
    /// The hash of the code that checks signatures made with the key: 32
    /// bytes, as the account's record holds them. Never a name.
    pub checker: Vec<u8>,
    /// FOR SHOWING ONLY. The checker account of this chain that holds the
    /// code of `checker` now, by name; null: no checker account holds that
    /// code any more. It is never read back, and no hash is made of it.
    pub checker_account: Option<String>,
    /// The sequence value the key was derived with.
    pub sequence: u64,
    /// The last characters of the key's text: enough to tell two keys
    /// apart by eye.
    pub ending: String,
}

/// A change an account asked for that waits for its recovery partner, or
/// for the pause to run out.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Pending {
    /// What it changes: `ownerKeys`, `partner` or `delays`.
    pub kind: String,
    /// `ownerKeys`: the owner key asked for; null with another kind.
    pub owner: Option<Key>,
    /// `ownerKeys`: the sign-in key asked for; null with another kind.
    pub sign_in: Option<Key>,
    /// `partner`: the account asked for as recovery partner; null: no
    /// partner is asked for (or it is of another kind).
    pub partner: Option<String>,
    /// `delays`: the pause asked for, in seconds; null with another kind.
    pub pause_seconds: Option<u32>,
    /// `delays`: the freeze window asked for, in seconds; null with
    /// another kind.
    pub freeze_seconds: Option<u32>,
    /// When it was asked for, in seconds since 1970.
    pub requested: i64,
}

/// An owner key that was replaced and may still pause the account once
/// and freeze it.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct PriorOwner {
    /// The replaced key.
    pub key: Key,
    /// When it expires, in seconds since 1970. While the account is frozen
    /// it does not expire. Nothing tells a query when the time has passed:
    /// a view compares it with the time it shows.
    pub expires: i64,
    /// The key has used its one pause.
    pub paused: bool,
}

/// A set of new keys that a frozen account asks its recovery partner to
/// let it back in with.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct RecoveryRequest {
    /// The set's id among those of its account: what `unfreeze` and
    /// `reject_recovery` name. The ids of an account need not be in a row.
    pub id: u32,
    /// The owner key asked for. Null where only the id was read: in
    /// `status`, which reads an account's record with the ids of its sets
    /// alone. `partnerOf` and `waiting` say the keys.
    pub owner: Option<Key>,
    /// The sign-in key asked for. Null where only the id was read, as
    /// `owner`.
    pub sign_in: Option<Key>,
    /// When it was asked for, in seconds since 1970. Null where only the
    /// id was read, as `owner`.
    pub requested: Option<i64>,
}

/// An account's sign-in and security as the key service holds it: its
/// record, as of the block the answer says.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Status {
    /// The account. In `status`: the name it was asked by. In a list: the
    /// text of its number (for an account whose name does not fit its
    /// number that is `#` and 13 characters, never the name).
    pub account: String,
    /// `normal`, `paused` or `frozen`, as the service answered it at the
    /// answer's block.
    pub state: String,
    /// When the pause or the freeze began, in seconds since 1970; null:
    /// no such time.
    pub since: Option<i64>,
    /// When the pause or the freeze ends by itself, in seconds since 1970;
    /// null: no such time. A change that is pending takes effect when the
    /// pause ends. Nothing tells a query when the time has passed: a view
    /// compares it with the time it shows.
    pub until: Option<i64>,
    /// The key the account signs in with.
    pub sign_in: Key,
    /// The account's owner key.
    pub owner: Key,
    /// The account's recovery partner, by name; null: it has none.
    pub partner: Option<String>,
    /// How long a pause of the account lasts, in seconds.
    pub pause_seconds: u32,
    /// The freeze window, in seconds: how long a replaced owner key stays
    /// good.
    pub freeze_seconds: u32,
    /// The change that waits for the partner or for the pause to run out;
    /// null: none.
    pub pending: Option<Pending>,
    /// The owner keys that were replaced and are still good, as the
    /// service answers them, in its order.
    pub prior_owners: Vec<PriorOwner>,
    /// The sets of new keys that wait for the partner, in the service's
    /// order; empty: none waits (an account that is not frozen has none).
    pub recovery_requests: Vec<RecoveryRequest>,
}
