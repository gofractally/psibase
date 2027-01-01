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
//!   # The same three about an account's PAGES (rows of their own):
//!   pageRequests: [AskingPages!]
//!   pageRequest(id: String!): AskingPages
//!   trustedPages: [TrustedPages!]
//!   # Of the chain, and of no decision: whom each account's signing is
//!   # done by. One entry a name; null: no account has the name.
//!   authServices(accounts: [String!]!): [String]
//!   # Of the chain too, as the HOST reads it: what each account given by
//!   # its number is called. One entry a number; null: no name is
//!   # registered for the number.
//!   accountNames(accounts: [AccountNumber!]!): [String]
//! }
//! ```
//!
//! (Every field of `Query` can be null: a field that failed is.)
//!
//! Only accounts' own view opens a live query. WHAT THE FIRST SIX SELECT
//! FROM IS THE PERSON'S DECISIONS, which are this plugin's own rows on
//! this device (the persistent tables `Asked` and `Trusted` for a program,
//! `AskedEntry` and `TrustedEntry` for an account's pages): no chain and no
//! service says them. The plugin holds them in memory and answers from
//! that. Every change of them is made by this plugin (another app's plugin
//! asks; the person decides; a trust is taken back), and each is said to
//! every open query as it is written. So every item of a query that
//! selects nothing else says `followed: true` (changes arrive by
//! themselves) and `pending: false` (nothing here waits for the chain),
//! and `block` is 0: an answer is of no block.
//!
//! A request nobody decided is no longer waiting after
//! [`crate::REQUEST_KEPT_S`]. No clock runs for that: it leaves the answer
//! the next time the rows change or a query is opened, and a decision about
//! it is refused ("that request is not waiting any more"), which also has
//! every open query answered again without it.
//!
//! WHAT `authServices` SELECTS FROM IS THE CHAIN: the accounts service is
//! asked when the query is opened, in one request for all the names of the
//! query (one for each [`MAX_AUTH_SERVICES`] where several selections name
//! more between them), and what it said is that open query's for as long
//! as it is open. The accounts service tells a change of an account's auth
//! service to that account alone, so for any other account there is no
//! event to read again by: every item of a query that selects the field
//! says `followed: false` (the answer is as of when the query was opened)
//! and the block it was read at. A query opened later is read anew.
//!
//! WHAT `accountNames` SELECTS FROM IS THE HOST'S WORD: this plugin reads
//! no name of the chain itself. A number whose own text is a name is that
//! name, and nobody is asked. Every other number of the query is asked of
//! the host when the query is opened (`host::account_names`: the one way
//! from a number to a name, in one call for all of them, one for each
//! [`MAX_ACCOUNT_NAMES`] where several selections name more between them),
//! and what the host said is believed only where it is a name of the number
//! asked: anything else is null, as a number nobody registered a name for
//! is. A host that could not say is the field's failure, never a null. What
//! was said is that open query's for as long as it is open, and nothing
//! tells the plugin when a number with no name gets one: every item of a
//! query that selects the field says `followed: false`. The host's call
//! says no block: a query of names alone says block 0.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// A field of this app's own view, asked by another.
pub const NOT_YOURS: &str = "this is for the Accounts app's own view";
/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";
/// The most accounts `authServices` answers about in one query: what one
/// request of a list of accounts holds elsewhere in the tree. More is the
/// field's failure, never a shorter answer.
pub const MAX_AUTH_SERVICES: usize = 64;
/// That failure, for whoever wrote the query: `named` accounts were named.
pub fn too_many_accounts(named: usize) -> String {
    format!(
        "authServices answers about at most {MAX_AUTH_SERVICES} accounts in one query; {named} were named"
    )
}
/// The most accounts `accountNames` answers about in one query: no more
/// than the host names in one call (the plugin's crate does not build
/// otherwise). More is the field's failure, never a shorter answer.
pub const MAX_ACCOUNT_NAMES: usize = 64;
/// That failure, for whoever wrote the query: `named` accounts were named.
pub fn too_many_numbers(named: usize) -> String {
    format!(
        "accountNames answers about at most {MAX_ACCOUNT_NAMES} accounts in one query; {named} were named"
    )
}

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
    /// The SHA-256 of the program, in hex: an approval is of these bytes.
    pub code_hash: String,
    /// The program's size in bytes.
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

/// Another app's request to publish an account's pages, or to take them
/// down, waiting for the person's decision.
// (Everything in it is what the plugin recorded when the app asked: the app
// by the broker's word, the folder by the hash that was handed over.)
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct AskingPages {
    /// The request's id: what `pageRequest(id)` finds it by, and what the
    /// person's decision names.
    pub id: String,
    /// The app that asks.
    pub app: String,
    /// The account whose pages would be published or taken down.
    pub account: String,
    /// The question, in accounts' own words: "Allow <app> to publish the
    /// pages of <account>?", or "Allow <app> to take down the pages of
    /// <account>?".
    pub question: String,
    /// What allowing it does: one line under the question.
    pub note: String,
    /// The words beside the choice that is remembered: "Always trust <app>
    /// to publish the pages of <account>". Empty for taking pages down:
    /// that is asked every time, and no such choice is offered.
    pub always: String,
    /// The id of the folder that holds the pages, as the Files app shows a
    /// folder's id: an approval is of this folder. Empty for taking pages
    /// down.
    pub folder_id: String,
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

/// An app the person always trusts to publish an account's pages. It is
/// no trust to replace the account's program, and it never covers taking
/// the pages down.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct TrustedPages {
    /// The account whose pages the app may publish.
    pub account: String,
    /// The app that is trusted.
    pub app: String,
    /// The kind of the account's entry the trust is about (the pages'):
    /// what taking the trust back names, with the account and the app.
    pub kind: u8,
    /// Since when, in seconds since 1970.
    pub since: u64,
}
