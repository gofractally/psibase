//! The interface of the nft service's client plugin (`nft`'s
//! `/client/client-plugin.wasm`).
//!
//! An NFT changes hands in two steps: its owner offers it to an account
//! (`credit`), and that account accepts it (`debit`). Whoever holds a
//! token's NFT owns the token; whoever holds a symbol's owns the symbol.
//!
//! `accept` and `offer` ADD this service's actions to a transaction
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
    }
}
