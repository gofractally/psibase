//! What a live query of accounts' plugin selects from (`live(query)`).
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
//!   requests: [Asking!]            # what waits for the person's decision
//!   request(id: String!): Asking   # null: it is not waiting (any more)
//!   trusted: [TrustedApp!]         # the apps that are always trusted
//! }
//! ```
//!
//! (Every field of `Query` can be null: a field that failed is.)
//!
//! Only accounts' own view opens a live query. WHAT IT SELECTS FROM IS THE
//! PERSON'S DECISIONS, which are this plugin's own rows on this device (the
//! persistent tables `Asked` and `Trusted`): no chain and no service says
//! them. The plugin holds them in memory and answers from that. Every
//! change of them is made by this plugin (another app's plugin asks; the
//! person decides; a trust is taken back), and each is said to every open
//! query as it is written. So every item says `followed: true` (changes
//! arrive by themselves) and `pending: false` (nothing here waits for the
//! chain), and `block` is 0: an answer is of no block.
//!
//! A request nobody decided is no longer waiting after
//! [`crate::REQUEST_KEPT_S`]. No clock runs for that: it leaves the answer
//! the next time the rows change or a query is opened, and a decision about
//! it is refused ("that request is not waiting any more"), which also has
//! every open query answered again without it.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// A field of this app's own view, asked by another.
pub const NOT_YOURS: &str = "this is for the Accounts app's own view";
/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema.

/// Another app's request to replace an account's program, waiting for the
/// person's decision.
// (Everything in it is what the plugin recorded when the app asked: the app
// by the broker's word, the program by its own bytes.)
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Asking {
    /// The request's id: what `request(id)` finds it by, and what the
    /// person's decision names.
    pub id: String,
    /// The app that asks.
    pub app: String,
    /// The account whose program would be replaced.
    pub account: String,
    /// The SHA-256, in hex, of the code exactly as the app handed it over:
    /// the hash the chain holds for that code once it takes it (of the
    /// bytes as they are stored, not of a program's file). An approval is
    /// of these bytes. Nothing here says that they are a program.
    pub code_hash: String,
    /// The size the app STATED for the code, in bytes: what it says the
    /// code inflates to. Nothing here checks it; the chain refuses code
    /// that inflates to another size.
    pub size: u32,
    /// The question, in accounts' own words: "Allow <app> to replace the
    /// program of <account>?".
    pub question: String,
    /// The words beside the choice that is remembered: "Always trust <app>
    /// for this".
    pub always: String,
    /// When it asked, in seconds since 1970.
    pub asked_at: u64,
}

/// An app the person always trusts to replace an account's program.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct TrustedApp {
    /// The account whose program the app may replace.
    pub account: String,
    /// The app that is trusted.
    pub app: String,
    /// Since when, in seconds since 1970.
    pub since: u64,
}
