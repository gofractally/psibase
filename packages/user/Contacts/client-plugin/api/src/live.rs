//! What a live query of the Contacts plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest; its descriptions as text beside it,
//! `schema.graphql`). A view prepares its queries against it when it is
//! built (psio's `pql_query!`; a page: psio's `prepareArtifact`), sends the
//! prepared bytes and reads each answer with the reader made for that
//! query. Nothing is compiled when it runs.
//!
//! ```graphql
//! type Query {
//!   contacts(skip: Int!, first: Int!, prefix: String): ContactPage  # a window of the list, in the order shown
//!   contact(account: String!): Contact      # null: it is not in the list
//!   status: Status
//!   permissions: [Granted!]                 # the apps that may look up names
//!   requests: [Asking!]                     # what waits for the user's decision
//!   request(id: String!): Asking            # null: it is not waiting (any more)
//! }
//! ```
//!
//! (Every field of `Query` can be null: a field that failed is.)
//!
//! Only the Contacts app's own view opens a live query. WHAT IT SELECTS
//! FROM IS ON THIS DEVICE: the user's list, the permissions they gave and
//! the requests that wait are this plugin's own rows, which no chain and
//! no service says. The plugin holds them in memory, in the order the list
//! is shown in and by nickname, and answers from that; every change of
//! them is made by this plugin and said to every open query as it is
//! written.
//!
//! WHAT AN ACCOUNT SAYS OF ITSELF (`displayName`, `bio`, `picture`) is
//! Profiles' to say: the plugin keeps ONE LIVE QUERY OPEN ON PROFILES'
//! PLUGIN for the accounts its open queries show, and an answer of it is
//! the next answer here. So an item's `block` and `pending` are Profiles'
//! for what the answer shows of it (0 and false where it shows nothing of
//! Profiles), and `followed` is false only while what is shown of Profiles
//! is not kept current there. The list never waits for Profiles: it is
//! answered at once, and again when Profiles has answered.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// The most rows one `contacts` window has. More is that field's failure,
/// not a shorter answer.
pub const MAX_WINDOW: u32 = 200;

/// A field of this app's own view, asked by another.
pub const NOT_YOURS: &str = "this is for the Contacts app's own view";
/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema.

/// A contact: an account the user gave a name of their own, with what the
/// account says of itself where that is shown.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Contact {
    /// The account's name.
    pub account: String,
    /// The user's own name for it; empty if they gave none.
    pub nickname: String,
    /// The user's note about it; empty if none.
    pub note: String,
    /// When it was added, in seconds since 1970.
    pub added_at: u64,
    /// The name the account shows, from Profiles; empty if it is not
    /// known (not shown, not allowed, or the account gave none).
    pub display_name: String,
    /// The few words the account wrote about itself, from Profiles; empty
    /// if not known.
    pub bio: String,
    /// The path of the account's picture on the Profiles app's site
    /// (`/avatar/<account>`); empty if not known.
    pub picture: String,
    /// The block in which the picture was last seen to change; 0 if it has
    /// not changed since it was first read. The picture's path stays the
    /// same when the picture changes: fetch it again when this number changes.
    pub picture_block: u32,
}

/// A window of the user's list.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct ContactPage {
    /// The contacts of the window, in the order the list is shown in: by
    /// the name shown (the nickname, or the account's name where there is
    /// none), then by account.
    pub rows: Vec<Contact>,
    /// How many contacts the list (or what was found of it) has in all:
    /// there are more after the window while `skip` plus the rows is less.
    pub total: u32,
}

/// What the list's view says above and below the list.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Status {
    /// How many contacts there are.
    pub contacts: u32,
    /// Whether the user has what accounts say of themselves (from
    /// Profiles) shown beside their contacts.
    pub profiles_on: bool,
    /// It is to be shown, and Profiles does not let Contacts read it: the
    /// user has not decided there, or said no.
    pub profiles_refused: bool,
    /// How many requests of other apps wait for the user's decision.
    pub waiting: u32,
}

/// An app the user let ask which account a name stands for.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Granted {
    /// The app's account name.
    pub app: String,
    /// What it may do: `resolve`.
    pub what: String,
    /// Since when, in seconds since 1970.
    pub since: u64,
}

/// Another app's request that waits for the user's decision.
// (Everything in it is what the plugin recorded when the app asked: the app
// by the broker's word.)
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Asking {
    /// The request's id: what `request(id)` finds it by, and what the
    /// user's decision names.
    pub id: String,
    /// The app that asks.
    pub app: String,
    /// The app the user was in when it asked.
    pub origin: String,
    /// What it asks for: `pick` (the user chooses one contact for it),
    /// `resolve` (it may ask which account a name stands for, from now
    /// on) or `add` (it suggests an account for the list).
    pub what: String,
    /// For `resolve`: the name it wanted resolved first. For `add`: the
    /// account suggested, a line break, the nickname offered (which may be
    /// empty), a line break, and the path of the asking app's site to
    /// return to (which may be empty). Empty for `pick`.
    pub text: String,
    /// When it asked, in seconds since 1970.
    pub asked_at: u64,
}
