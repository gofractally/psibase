//! What a live query of the nft plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest). A view prepares its queries against it
//! when it is built (psio's `pql_query!`; a page: the build step
//! `psibase_page_queries`), sends the prepared bytes, and reads each answer
//! with the reader made for that query. Nothing is compiled when it runs.
//!
//! The schema's bytes carry no descriptions. What each type and field is
//! and who may select it is published as text beside them, `schema.graphql`
//! (written from the `///` lines of the types here and of the plugin's
//! resolver).
//!
//! ```graphql
//! type Query {
//!   mine: Mine      # this app's own view only; fails with `not-signed-in`
//! }
//! ```
//!
//! `mine` is ONE ACCOUNT'S PICTURE of the nft service: what the signed-in
//! account owns, what is on offer to it and by it, and the issuers whose
//! NFTs it accepts at once. It is started once from the service's
//! `accountView` and kept current from the service's events, so an open
//! query is answered again when any of it changes, by whoever: nothing is
//! asked of the node again.
//!
//! EVERY ACCOUNT IS SAID BY ITS NAME, for a person to read: the name the
//! account is registered under, which for an account whose number does not
//! give its name back the host is asked for.
//!
//! Each item says the block it is as of, and `pending`: it includes what
//! the user did here and the chain has not yet said (an NFT offered, taken,
//! taken back, destroyed; an issuer added to or taken off those accepted
//! at once; an NFT being made, which shows only as `pending`, since its id
//! is the service's to give). The next item replaces it: with the chain's
//! word, or with what was there before if the chain refused.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// The most NFTs, the most offers each way and the most issuers accepted
/// at once that the picture starts with (the service's `accountView` gives
/// no more, and says when it cut a list): [`Mine::more`].
pub const MOST: usize = 1000;

/// Whoever is not this app's own view, of `live` and of every intent.
pub const NOT_YOURS: &str = "this is for the nft app's own view";
/// Nobody is signed in.
pub const NOT_SIGNED_IN: &str = "not-signed-in";

// THE `///` LINES FROM HERE ON ARE PUBLISHED: each is the description of
// its type or field for whoever reads this plugin's query schema. They say
// what the thing is and who may select it. What is about how the plugin
// does it is written with `//`.

/// The signed-in account's NFTs: what it owns, what is on offer to it and
/// by it, and the issuers whose NFTs it accepts at once. Only the nft app's
/// own view may select it.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Mine {
    /// The account's name.
    pub account: String,
    /// The NFTs the account owns, in ascending order of their ids,
    /// including those it has on offer to another account.
    pub owned: Vec<Held>,
    /// The NFTs other accounts offered to the account, which wait for it
    /// to accept them, in ascending order of their ids.
    pub incoming: Vec<Offer>,
    /// The NFTs the account offered to other accounts that have not been
    /// accepted yet, in ascending order of their ids.
    pub outgoing: Vec<Offer>,
    /// The issuers whose NFTs the account accepts at once: an NFT one of
    /// them made, sent to the account, is the account's without waiting to
    /// be accepted. By name, in ascending order of the accounts' numbers.
    /// An NFT of any other issuer waits for the account to accept it,
    /// which is how every account starts: the list is empty until the
    /// account adds to it.
    pub auto_accept: Vec<String>,
    /// Whether the account has more NFTs, offers or issuers accepted at
    /// once than are listed here: at most 1000 NFTs, 1000 offers each
    /// way and 1000 issuers are read when the lists are first filled.
    // (As the service's `accountView` said when it cut a list: [`MOST`].)
    pub more: bool,
}

/// An NFT the account owns. Only the nft app's own view may select it.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Held {
    /// The NFT's id.
    pub id: u32,
    /// The account that made the NFT.
    pub issuer: String,
    /// The account the NFT is on offer to; empty if it is not on offer.
    pub offered_to: String,
}

/// An NFT on offer: its owner offered it to an account that has not yet
/// accepted it. Only the nft app's own view may select it.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Offer {
    /// The NFT's id.
    pub id: u32,
    /// The account that made the NFT.
    pub issuer: String,
    /// The account that offers it: its owner.
    pub from: String,
    /// The account it is offered to.
    pub to: String,
}
