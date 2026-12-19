//! What a live query of the key roots directory's plugin selects from
//! (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest). A view prepares its queries against it
//! when it is built (psio's `pql_query!`; a page: psio's
//! `prepareArtifact`), sends the prepared bytes, and reads each answer
//! with the reader made for that query. Nothing is compiled when it runs,
//! by anybody.
//!
//! The schema's bytes carry no descriptions. What each type and field is,
//! who may select it and how it fails is published as text beside them,
//! `schema.graphql` (written from the `///` lines of the types here and of
//! the plugin's resolvers).
//!
//! ```graphql
//! type Query {
//!   changedKeys: ChangedKeys      # this device's; the directory's own view only
//!   publishedKeys: PublishedKeys  # the signed-in account's; the directory's own view only
//! }
//! ```
//!
//! A field that fails is null in the answer and its reason is among the
//! answer's errors: [`NOT_SIGNED_IN`] for nobody, or the reason the
//! directory could not be read, in words. When it can be read again the
//! same open query is answered again.
//!
//! Each item says the block it is as of and whether it is `followed`: the
//! node sends this plugin the directory's events, so a change of the
//! account's published keys arrives by itself. (`changedKeys` is kept
//! current by the plugin's own writes on this device, whatever `followed`
//! says.) `pending` is never set: a live query changes nothing.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema. What is
// about how the plugin does it is written with `//`.

/// A key that is no longer the one this device used: whose, in which app,
/// and both fingerprints.
// (The members of `Changed`, what the one-shot `changed_keys` answers.)
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct ChangedKey {
    /// The account whose key it is.
    pub account: String,
    /// The app the key is for; empty: the account's own published key.
    pub app: String,
    /// The fingerprint of the key this device used.
    pub was: String,
    /// The fingerprint of the key there is now: what Adopt and Dismiss
    /// are sent.
    pub now: String,
    /// It is the account's own answer that differs from the key in use,
    /// not what the chain holds: the one kind that can also be dismissed.
    pub answer: bool,
}

/// The keys that changed, as this device knows them.
// (The members of `ChangedKeys`, what the one-shot `changed_keys` answers.)
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct ChangedKeys {
    /// The keys that changed, at most 128.
    pub keys: Vec<ChangedKey>,
    /// There are more than these: the rest come once some of these have
    /// been adopted.
    pub more: bool,
    /// The apps (at most 16) that have made this device remember as many
    /// keys as one app may: a changed key among the accounts they asked
    /// about since would not be shown.
    pub full: Vec<String>,
}

/// A published key row of the signed-in account.
// (A row of the directory's `myPublishedKeys`; the kinds are
// `key-roots-core`'s.)
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct PublishedKey {
    /// The app the key is for; empty: the row is the account's own (its
    /// first-contact key, or its key roots).
    pub app: String,
    /// 1: the account's key for the app, a plain key. 2: the same, an
    /// extended key. 3: the account's own row, its first-contact key.
    /// 4: the account's key roots.
    pub kind: u32,
}

/// Every published key row of the signed-in account, as the directory
/// holds them.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct PublishedKeys {
    /// The account's own row if it has one (kind 3), its key roots if it
    /// has set any (kind 4), then one row for each app it has a key for
    /// (kind 1 or 2), in the order of the apps' numbers, at most 256 of
    /// them.
    pub rows: Vec<PublishedKey>,
    /// The account has more app keys than the 256 that are listed.
    pub more: bool,
}
