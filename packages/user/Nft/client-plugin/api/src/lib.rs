//! The interface of the nft service's client plugin (`nft`'s
//! `/client/client-plugin.wasm`).
//!
//! An NFT changes hands in two steps: its owner offers it to an account
//! (`credit`), and that account accepts it (`debit`).
//!
//! `accept`, `offer` and `withdraw` ADD this service's actions to a transaction
//! another plugin opened and handed over. They submit nothing.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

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

/// A single pending NFT action. Only the NFT app's view may inspect or answer it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Request {
    pub id: String,
    pub app: String,
    pub account: String,
    pub operation: String,
    pub nft: u32,
    /// The recipient of an offer. Empty for other actions.
    pub to: String,
    pub memo: String,
}

interface! {
    pub trait Api = "nft" {
        fn login(user: String, service: String, chain: String);

        /// The NFTs on offer to the signed-in user, or by them. The
        /// user's alone: answered to this app's own view; any other
        /// caller is refused.
        fn offers(page: Page) -> Connection<Offer>;

        /// Read or answer the pending request in the NFT app's approval view.
        fn request(id: String) -> Request;
        fn answer_request(id: String, allow: bool);

        /// Obtain approval before asking for payment in a multi-step purchase.
        /// Repeating this check does not consume the approval. Only accept can.
        fn prepare_accept(id: u32, memo: String);

        // ---- into a transaction handed over by another plugin ----
        /// Accepts an NFT offered to the user.
        fn accept(tx: u64, id: u32, memo: String);
        /// Offers an NFT the user holds to `to` with the user's approval.
        fn offer(tx: u64, id: u32, to: String, memo: String);
        /// The issuing app may return a pending offer to its owner.
        fn withdraw(tx: u64, id: u32, memo: String);
    }
}
