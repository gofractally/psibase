//! The interface of the symbol service's client plugin (`symbol`'s
//! `/client/client-plugin.wasm`).
//!
//! A symbol is a name of 3 to 7 letters that is put on a token. Symbols
//! are sold by the symbol service for a token of the `tokens` service, at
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
//! - `offer`, `token`, `buy`, `put_on`, `take_off`: for this app's own
//!   views (the page and the terminal). A purchase is one transaction
//!   this plugin opens; the payment is asked of the wallet's plugin
//!   (`request_payment`), which decides and adds its own transfer.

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
    /// The token of the `tokens` service symbols are sold for; 0: none.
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

/// A token as a person reads it: `label` is THE WALLET'S PLUGIN'S label of
/// it (its one rule for every view), asked of the wallet and never worked
/// out here. `note`: what the wallet says stands beside the label on
/// request (its (i)); empty where the wallet gives none.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TokenLabel {
    pub id: u32,
    pub label: String,
    pub note: String,
}

/// The states of an [`Offer`].
pub mod offer {
    /// It can be bought now, for `price`.
    pub const FOR_SALE: &str = "for-sale";
    /// Somebody has it.
    pub const TAKEN: &str = "taken";
    /// Names of this length are not sold, or nothing is sold now.
    pub const NOT_SOLD: &str = "not-sold";
    /// Not a name a symbol can be.
    pub const NOT_A_NAME: &str = "not-a-name";
}

/// What a view shows of a name somebody typed: everything display-ready,
/// so that the page and the terminal say the same.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Offer {
    /// The name in capitals, as it will read on a token.
    pub symbol: String,
    /// One of [`offer`].
    pub state: String,
    /// The one sentence about it ("GOLD is available.").
    pub says: String,
    /// The price as a decimal of the token it is paid in ("12.5"); empty
    /// unless for sale.
    pub price: String,
    /// The same in the smallest unit, digits: what `buy` is given back
    /// as the most to pay.
    pub price_units: String,
    /// The token the price is in.
    pub paid_in: TokenLabel,
}

/// A token the user may want to give a symbol.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TokenChoice {
    pub token: TokenLabel,
    /// The signed-in user issued it: only they give it a symbol.
    pub yours: bool,
    /// The symbol on it now, capitals; empty for none.
    pub symbol: String,
    /// Why a symbol cannot be put on it, as a sentence; empty when it can.
    pub problem: String,
    /// Its issuer has not named it yet (the wallet's record of it has no
    /// name): a view says so, with where it is named.
    pub unnamed: bool,
}

/// The states of [`MyTokens`].
pub mod mine {
    /// The wallet answered: `tokens` are the ones the person created.
    pub const SHOWN: &str = "shown";
    /// The person has not let this app see them: a view offers to ask.
    pub const ASK: &str = "ask";
    /// The person said no in the wallet: a view offers the number only.
    pub const REFUSED: &str = "refused";
}

/// The tokens the person created, to choose one from: the WALLET's list
/// (its `issued_by_user`, under the person's read grant to this app).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MyTokens {
    /// One of [`mine`].
    pub state: String,
    pub tokens: Vec<TokenChoice>,
    /// There are more than these (the first hundred): the rest by number.
    pub more: bool,
}

/// What a command answered: a sentence to show.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Done {
    pub text: String,
    /// The block it was applied in; 0 where the host did not say.
    pub block: u32,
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
        /// this app's own view, and to the wallet's plugin (`tokens`)
        /// on a request the wallet's own view started; any other caller
        /// is refused.
        fn free_symbols(page: Page) -> Connection<FreeSymbol>;
        /// The symbol on a `tokens` token, if it has one.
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
        /// anybody: for the wallet's plugin (`tokens`) on a request the
        /// wallet's own view started. Any other caller is refused before
        /// anything is read, in the same words whatever the name, so the
        /// refusal does not say whether the user holds it.
        fn assign(tx: u64, token: u32, name: String);
        /// Takes the symbol off a token and takes its NFT back.
        fn unassign(tx: u64, token: u32);

        // ---- for this app's own view ----
        /// What a view shows of `name`: whether it can be bought, and its
        /// price in words a person reads. Public facts only.
        fn offer(name: String) -> Offer;
        /// The token `token`, as a place for a symbol: how it is called,
        /// whether the signed-in user issued it, and what is on it.
        fn token(token: u32) -> TokenChoice;
        /// The tokens the signed-in person created, each as the wallet
        /// calls it: for a view that offers a choice instead of a number
        /// to type. The wallet's list, under the person's read grant to
        /// this app. `ask` false: nothing is asked of the person; without
        /// the grant the answer's state is `ask`. `ask` true (the person
        /// pressed for it): the wallet is asked for the grant, and asks
        /// the person in its own view where it must: until they decided
        /// this fails `needs-user`, as the wallet said it.
        fn my_tokens(ask: bool) -> MyTokens;
        /// The whole purchase as ONE transaction this plugin opens: the
        /// wallet is asked for the payment (its `request_payment`: the
        /// wallet decides, asks the person where it must, and adds its
        /// own transfer), and this plugin adds its own action. `token`
        /// 0: the symbol is kept for later, on no token. `max_price`:
        /// digits, the smallest unit (an [`Offer`]'s `price_units`).
        /// `back`: the path of the view that asks, on this app's origin,
        /// where a person returns from the wallet; empty in a terminal.
        /// Fails with `needs-user` (the wallet's, as it said it) while
        /// the person has not decided: ask again, the same, afterwards.
        fn buy(token: u32, name: String, max_price: String, back: String) -> Done;
        /// Puts a symbol the user holds on a token they issued.
        fn put_on(token: u32, name: String) -> Done;
        /// Takes the symbol off a token the user issued. It stays theirs,
        /// on no token.
        fn take_off(token: u32) -> Done;
    }
}
