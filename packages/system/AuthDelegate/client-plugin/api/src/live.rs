//! What a live query of the auth-delg plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest; its descriptions as text beside it,
//! `schema.graphql`). A view prepares its queries against it when it is
//! built, sends the prepared bytes and reads each answer with the reader
//! made for that query.
//!
//! ```graphql
//! type Query {
//!   owner: Owner          # null: the signed-in account has no owner
//! }
//! ```
//!
//! Only the app's own view opens a live query. Each item says `followed`
//! (`psibase_client_plugin::live::Live`): false here, always, since the
//! service says no event when an owner changes; the answer is as of when
//! the query was opened.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema.

/// An account and the account that owns it.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Owner {
    /// The account that is owned.
    pub account: String,
    /// The account that owns it: whoever may act as that account may act as this one.
    pub owner: String,
}
