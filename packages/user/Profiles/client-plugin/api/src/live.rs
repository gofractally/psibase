//! What a live query of the Profiles plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest). A view, or another app's plugin, prepares
//! its queries against it when it is built (psio's `pql_query!`; a page:
//! psio's `prepareArtifact`), sends the prepared bytes, and reads each
//! answer with the reader made for that query. Nothing is compiled when it
//! runs, by anybody.
//!
//! ```graphql
//! type Query {
//!   # ---- this app's own view, and another app's plugin that was let read ----
//!   profile(account: String!): Profile        # null: the account has made none
//!   profiles(accounts: [String!]!): [Profile!]    # one for each, in order; at most 200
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

/// What an account says of itself.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Profile {
    pub account: String,
    /// Empty: the account has given none.
    pub display_name: String,
    pub bio: String,
    /// Where its picture is: a path of the profiles service's own site
    /// (`/avatar/<account>`). EMPTY: it has none, and nothing is to be
    /// asked for.
    pub picture: String,
    /// The block in which the picture was last seen to change by this
    /// plugin (0: not since it was first read). The picture's address stays
    /// the same when the picture changes: who shows it asks again when this
    /// does.
    pub picture_block: u32,
}

/// A picture as bytes.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Picture {
    /// `image/png`, `image/jpeg`, `image/webp` or `image/gif`.
    pub content_type: String,
    pub image: Vec<u8>,
}

/// The signed-in user's own profile, as their own view shows it.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Mine {
    pub account: String,
    pub display_name: String,
    pub bio: String,
    /// As [`Profile::picture`].
    pub picture: String,
    pub picture_block: u32,
    /// The picture the user just set, while the chain has not yet said so:
    /// its bytes (nothing serves it yet). None otherwise.
    pub unsaved_picture: Option<Picture>,
    /// The user's preferred provider (a node's origin); empty: none named.
    pub provider: String,
}

/// Whether the asking app may read (`what`: a [`crate::what`]).
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Permission {
    pub what: String,
    /// A [`state`].
    pub state: String,
    /// When the user gave their answer (granted, declined) or the request
    /// was made (asked): seconds since 1970. 0: none.
    pub since: u64,
}

/// An app the user let read profiles, or said no to.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Granted {
    pub app: String,
    /// A [`crate::what`].
    pub what: String,
    /// When the user said so: seconds since 1970.
    pub since: u64,
}

/// A request that waits for the user's decision. Everything in it but
/// `why` is what the plugin recorded from the broker's word when the app
/// asked; `why` is the app's own sentence.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Asking {
    pub id: String,
    /// The app whose plugin asked.
    pub app: String,
    /// The app whose view the user was in when it asked.
    pub origin: String,
    /// A [`crate::what`].
    pub what: String,
    /// Whose profile it wanted first; empty: it asked in so many words
    /// (`request_permission`).
    pub account: String,
    /// The app's reason, in its words; empty: it gave none.
    pub why: String,
    /// When: seconds since 1970.
    pub asked_at: u64,
}
