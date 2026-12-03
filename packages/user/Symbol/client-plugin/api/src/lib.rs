//! The interface of the symbol service's client plugin (`symbol`'s
//! `/client-plugin.wasm`).
//!
//! A symbol is a name of 3 to 7 letters that is put on a token. Symbols
//! are sold by the symbol service for a token of the `tokens2` service, at
//! a price that moves with demand.
//!
//! Two kinds of method:
//! - reads: a price and the symbol on a token are public, for anybody;
//!   what the user holds free or was OFFERED (`free_symbols`) is the
//!   user's alone: for this app's own view and the wallet's plugin only;
//!   it is the symbol service's list page by page and in the SERVICE'S
//!   ORDER (owned first, then offered, each by the symbol's number,
//!   which need not be the alphabet's order), and a failure of the
//!   service's is a failure here, in its own sentence;
//! - `buy_for`, `assign`, `unassign`: these ADD this service's actions to
//!   a transaction another plugin opened and handed over by its handle
//!   (`host::open_transaction`). They submit nothing: the opener does, and
//!   the user is asked by the client, because the transaction crosses apps.
//!   `buy_for` and `unassign` are any plugin's to call (they read nothing
//!   of the user's). `assign` is the wallet's plugin's only: whether it
//!   goes on says whether the user holds or was offered the name.
//! - `buy`: for this app's own view: the whole purchase as one transaction
//!   that this plugin opens, with the payment added by the wallet's plugin.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "symbol";
/// The type of the escrow a buyer pays into: `symbol.<buyer>`, this type.
pub const PAYMENT: u8 = 16;

/// What it takes to buy a symbol now.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Quote {
    /// The name, lower case.
    pub symbol: String,
    /// It exists already: it cannot be bought.
    pub taken: bool,
    /// Symbols of this many letters are for sale.
    pub on_sale: bool,
    /// The price of the moment in the smallest unit of the token
    /// `token_id`, as digits. It moves with demand.
    pub price: String,
    /// The token of the `tokens2` service symbols are sold for; 0: none.
    pub token_id: u32,
    /// The symbol service takes payment in that token now.
    pub open: bool,
}

/// A symbol the user holds, or has been offered, that is on no token.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct FreeSymbol {
    pub symbol: String,
    /// The NFT that carries it.
    pub nft: u32,
    /// Offered and not yet accepted: assigning it accepts it.
    pub offered: bool,
}

interface! {
    pub trait Api = "symbol" {
        fn login(user: String, service: String, chain: String);
        /// What the app says of itself on the user's landing page (the
        /// convention of `psibase_client_plugin::card`): for this app's
        /// own view and for the landing page's plugin, nobody else.
        fn card() -> psibase_client_plugin::card::Card;

        // ---- reads (public, but for `free_symbols`) ----
        /// What `name` would cost now, and whether it can be bought.
        fn quote(name: String) -> Quote;
        /// The signed-in user's symbols that are on no token: held, or
        /// offered and not yet accepted. A connection: the page asked
        /// for is the page the symbol service is asked for (at most 100),
        /// in the SERVICE'S order: what the user owns first, then what
        /// they were offered, each by the symbol's number (the number
        /// the chain keeps a name as: its order need not be the
        /// alphabet's). Nothing is sorted here; a view may sort the
        /// page it holds, and no page is the whole list. On a chain
        /// whose symbol service was started before it kept who holds
        /// which symbol this FAILS with the service's sentence; it is
        /// never an empty list then. NOT for anybody: answered to
        /// this app's own view, and to the wallet's plugin (`tokens2`)
        /// on a request the wallet's own view started; any other caller
        /// is refused.
        fn free_symbols(page: Page) -> Connection<FreeSymbol>;
        /// The symbol on a `tokens2` token, if it has one.
        fn assigned(token: u32) -> Option<String>;

        // ---- into a transaction handed over by another plugin ----
        /// Buys `name` and puts it on `token`, for at most `max_price`
        /// (digits, smallest unit). The price is taken from what the user
        /// paid in to the symbol service: the caller adds that deposit to
        /// the same transaction first.
        fn buy_for(tx: u64, token: u32, name: String, max_price: String);
        /// Puts a symbol the user holds (or was offered: it is accepted
        /// in the same transaction) on a token the user owns. The symbol
        /// is asked of the service by its key, never looked for in a page
        /// of `free_symbols`: one that only a later page lists is found. NOT for
        /// anybody: for the wallet's plugin (`tokens2`) on a request the
        /// wallet's own view started. Any other caller is refused before
        /// anything is read, in the same words whatever the name, so the
        /// refusal does not say whether the user holds it.
        fn assign(tx: u64, token: u32, name: String);
        /// Takes the symbol off a token and takes its NFT back.
        fn unassign(tx: u64, token: u32);

        // ---- for this app's own view ----
        /// The whole purchase: pays in at most `max_price` (through the
        /// wallet's plugin) and buys `name` for `token`, one transaction.
        /// The transaction's id.
        fn buy(token: u32, name: String, max_price: String) -> String;
    }
}
