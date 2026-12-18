//! What a live query of the Profiles plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest). A view, or another app's plugin, prepares
//! its queries against it when it is built (psio's `pql_query!`; a page:
//! psio's `prepareArtifact`), sends the prepared bytes, and reads each
//! answer with the reader made for that query. Nothing is compiled when it
//! runs, by anybody.
//!
//! The schema's bytes carry no descriptions. What each type and field is,
//! who may select it and how it fails is published as text beside them,
//! `schema.graphql` (the schema definition language, written from the `///`
//! lines of the types here and of the plugin's resolvers): a reader gives
//! it to the loaded schema (`GqlSchema::describe`, psio's `describeSchema`).
//!
//! ```graphql
//! type Query {
//!   # ---- this app's own view, and another app's plugin that was let read ----
//!   profile(account: String!): Profile        # null: the account has made none
//!   profiles(accounts: [String!]!): [Profile]     # one for each, in order; null: it has made none; at most 200
//!   provider(account: String!): String        # "": it has named none
//!   # ---- another app's plugin: about itself ----
//!   permission(what: String!): Permission
//!   # ---- this app's own view ----
//!   me: Mine
//!   permissions: [Granted!]
//!   declined: [Granted!]
//!   requests: [Asking!]
//!   request(id: String!): Asking              # null: it is not waiting (any more)
//! }
//! ```
//!
//! (Every field of `Query` can be null: a field that failed is.)
//!
//! A field that the asker may not read FAILS (it is null in the answer and
//! its reason is among the answer's errors: [`NOT_YOURS`], [`NEEDS_PERMISSION`],
//! [`DECLINED`]); the others are answered. When the user decides, the same
//! open query is answered again.
//!
//! `profiles(accounts)` is ONE STREAM for all the accounts a page shows: it
//! is answered again when the profile of any of them changes, whole.
//! Its answer has one entry for each account asked, in the order asked; an
//! account that has made no profile is NULL at its place (the rule of
//! gofractally/psibase#2583 for a query of many by key).
//!
//! Each item says the block it is as of, and `pending`: it includes what
//! the user did here and the chain has not yet said (their own profile,
//! provider or picture, from the moment they pressed). The next item
//! replaces it: with the chain's word, or with what was there before if
//! the chain refused.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// The most accounts one `profiles(accounts)` names. More is that field's
/// failure, not a shorter answer.
pub const MAX_PROFILES: usize = 200;

/// A field of this app's own view, asked by another.
pub const NOT_YOURS: &str = "this is for the Profiles app's own view";
/// The user has not said whether the asking app may read profiles: it asks
/// with `request_permission`.
pub const NEEDS_PERMISSION: &str = "needs-permission";
/// The user said no.
pub const DECLINED: &str = "declined";
/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

/// [`Permission::state`].
pub mod state {
    /// The user has not been asked.
    pub const NONE: &str = "none";
    /// A request waits for the user's decision.
    pub const ASKED: &str = "asked";
    pub const GRANTED: &str = "granted";
    pub const DECLINED: &str = "declined";
}

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema. They say
// what the thing is and who may select it. What is about how the plugin
// does it is written with `//`.

/// What an account shows of itself: a display name, a few words and a picture.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Profile {
    /// The account's name.
    pub account: String,
    /// The name the account shows; empty if it has given none.
    pub display_name: String,
    /// A few words the account wrote about itself; empty if it has given none.
    pub bio: String,
    /// The path of the account's picture on the Profiles app's own site
    /// (`/avatar/<account>`); empty if it has no picture.
    pub picture: String,
    /// The block in which the picture was last seen to change; 0 if it has
    /// not changed since it was first read. The picture's path stays the
    /// same when the picture changes: fetch it again when this number changes.
    pub picture_block: u32,
}

/// A picture as bytes.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Picture {
    /// The picture's type: `image/png`, `image/jpeg`, `image/webp` or `image/gif`.
    pub content_type: String,
    /// The picture's bytes.
    pub image: Vec<u8>,
}

/// The signed-in user's own profile. Only the Profiles app's own view may select it.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Mine {
    /// The user's account name.
    pub account: String,
    /// The name the user shows; empty if none.
    pub display_name: String,
    /// A few words the user wrote about themselves; empty if none.
    pub bio: String,
    /// The path of the user's picture on the Profiles app's own site
    /// (`/avatar/<account>`); empty if there is none.
    pub picture: String,
    /// The block in which the picture was last seen to change; 0 if it has
    /// not changed since it was first read.
    pub picture_block: u32,
    /// The picture the user has just set, as bytes, while the chain has not
    /// yet confirmed it; null otherwise.
    // (Nothing serves such a picture yet: the view shows it from these bytes.)
    pub unsaved_picture: Option<Picture>,
    /// The user's preferred provider (a node's origin, such as
    /// `https://node.example`); empty if none is named.
    pub provider: String,
}

/// Whether the asking app may read, by the user's decision.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Permission {
    /// What the permission is for: `profiles`.
    // (A [`crate::what`].)
    pub what: String,
    /// `none` (the user has not been asked), `asked` (a request waits for
    /// the user's decision), `granted` or `declined`.
    // (A [`state`].)
    pub state: String,
    /// When the user decided (`granted`, `declined`) or the request was
    /// made (`asked`), in seconds since 1970; 0 for `none`.
    pub since: u64,
}

/// An app and the user's decision about it: an app the user let read
/// profiles, or one the user said no to.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Granted {
    /// The app's account name.
    pub app: String,
    /// What the decision is about: `profiles`.
    // (A [`crate::what`].)
    pub what: String,
    /// When the user decided, in seconds since 1970.
    pub since: u64,
}

/// An app's request to read profiles that waits for the user's decision.
// (Everything in it but `why` is what the plugin recorded from the broker's
// word when the app asked; `why` is the app's own sentence.)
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
    /// What it asks to read: `profiles`.
    // (A [`crate::what`].)
    pub what: String,
    /// The account whose profile the app wanted first; empty if it asked
    /// with `request_permission`.
    pub account: String,
    /// The app's reason, in its own words; empty if it gave none.
    pub why: String,
    /// When it asked, in seconds since 1970.
    pub asked_at: u64,
}
