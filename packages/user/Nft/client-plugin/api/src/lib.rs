//! The interface of the nft service's client plugin (`nft`'s
//! `/client/client-plugin.wasm`).
//!
//! An NFT changes hands in two steps: its owner offers it to an account
//! (`credit`), and that account accepts it (`debit`).
//!
//! FOR THIS APP'S OWN VIEW: what the signed-in account has is read LIVE
//! (`live`, the module [`live`]): one prepared query, answered now and
//! again whenever what it selects changes. What the user does there is an
//! intent (`mint`, `give`, `take`, `take_back`, `burn`,
//! `set_auto_accept`): each is one transaction of one action of the
//! service, which this plugin opens and submits, and each shows in the
//! open queries at once, marked as not yet confirmed.
//!
//! FOR ANOTHER APP'S PLUGIN: `accept` and `offer` ADD this service's
//! actions to a transaction that plugin opened and handed over. They
//! submit nothing.
//!
//! THE PLUGIN HAS NO EVENTS: nothing is sent to a view for it to read by.
//! What changed reaches a view as the next answer of its open query.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub mod live;

pub const SERVICE: &str = "nft";

/// An NFT on offer that the user is one side of.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Offer {
    pub id: u32,
    /// Who offers it.
    pub creditor: String,
    /// Whom it is offered to.
    pub debitor: String,
    /// It waits for the user to accept (true), or the user offered it (false).
    pub incoming: bool,
}

interface! {
    pub trait Api = "nft" {
        fn login(user: String, service: String, chain: String);

        /// The NFTs on offer to the signed-in user, or by them. The
        /// user's alone: answered to this app's own view; any other
        /// caller is refused.
        fn offers(page: Page) -> Connection<Offer>;

        // ---- into a transaction handed over by another plugin ----
        /// Accepts an NFT offered to the user.
        fn accept(tx: u64, id: u32, memo: String);
        /// Offers an NFT the user holds to `to`. Only an NFT's own app
        /// asks this unasked: from any other caller the user is asked.
        fn offer(tx: u64, id: u32, to: String, memo: String);

        // ---- for this app's own view (anybody else is refused) ----
        /// A LIVE QUERY (the module [`live`]): `query` is a prepared
        /// request against this plugin's published schema
        /// ([`live::SCHEMA`]); each item's `answer` is the pql answer to it
        /// (read with the query's own generated reader). The first comes
        /// once the account's NFTs were read; the next whenever what the
        /// query selects changed. It asks the user nothing.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        /// Makes a new NFT, the user's: one transaction (the service's
        /// `mint`, which gives it its id). The transaction's id.
        fn mint() -> String;
        /// Offers the NFT `id`, which the user owns, to the account `to`:
        /// one transaction (the service's `credit`). It stays the user's
        /// until `to` accepts it. `memo`: at most 80 bytes, for `to` to
        /// read. The transaction's id.
        fn give(id: u32, to: String, memo: String) -> String;
        /// Accepts the NFT `id`, which is on offer to the user: one
        /// transaction (the service's `debit`). The transaction's id.
        fn take(id: u32, memo: String) -> String;
        /// Takes back the user's offer of the NFT `id`: one transaction
        /// (the service's `uncredit`). The transaction's id.
        fn take_back(id: u32, memo: String) -> String;
        /// Destroys the NFT `id`, which the user owns and has not on
        /// offer: one transaction (the service's `burn`). The
        /// transaction's id.
        fn burn(id: u32) -> String;
        /// The user's choice about NFTs offered to them: accepted at once
        /// (true), left to wait (false), or none stored, which leaves the
        /// service's default: one transaction (the service's
        /// `setAutoDebit`). The transaction's id.
        fn set_auto_accept(setting: Option<bool>) -> String;
    }
}
