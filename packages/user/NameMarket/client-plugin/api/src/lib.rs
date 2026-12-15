//! The interface of the name market's client plugin (`namemarket`'s
//! `/client/client-plugin.wasm`).
//!
//! An account name with at least four characters and a digit is free:
//! anybody registers it. Every other name is sold by the name market, by
//! its length, for a token of the `tokens` service, at a price that moves
//! with demand.
//!
//! - `pql`: a compiled query of the market's query service (its published
//!   schema: `quote(name)`, `lengths`, `saleToken`, `salePrecision`),
//!   answered from what the plugin holds where it holds all the query
//!   selects, and by the service otherwise. Public facts: for anybody.
//! - `offer`, `buy`: for this app's own views (the page and the terminal).
//!   A purchase is ONE transaction this plugin opens: the payment is asked
//!   of the wallet's plugin (`request_payment`), which decides and adds
//!   its own transfer; this plugin adds the market's own action, which
//!   sells the name and registers it as an account the buyer owns.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "namemarket";
/// The type of the escrow a buyer pays into: `namemarket.<buyer>`, this type.
pub const PAYMENT: u8 = 16;

/// A token as a person reads it: `label` is THE WALLET'S PLUGIN'S label of
/// it (its one rule for every view), asked of the wallet and never worked
/// out here. `note`: what the wallet says stands beside the label on
/// request; empty where the wallet gives none.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TokenLabel {
    pub id: u32,
    pub label: String,
    pub note: String,
}

/// The states of an [`Offer`].
pub mod offer {
    /// Anybody may register it: it needs no purchase.
    pub const FREE: &str = "free";
    /// An account has it.
    pub const TAKEN: &str = "taken";
    /// It can be bought now, for `price`.
    pub const FOR_SALE: &str = "for-sale";
    /// It is neither free nor sold now (its length is not on sale, it is
    /// reserved, or nothing is sold yet).
    pub const NOT_SOLD: &str = "not-sold";
    /// Not text an account's name can be.
    pub const NOT_A_NAME: &str = "not-a-name";
}

/// What a view shows of a name somebody typed: everything display-ready,
/// so that the page and the terminal say the same.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Offer {
    /// The name, as an account has it (lower case). A view draws it with
    /// its one function for an account's name; `says` never repeats it.
    pub name: String,
    /// One of [`offer`].
    pub state: String,
    /// The one sentence about it ("This name is taken."), without the name.
    pub says: String,
    /// The price as a decimal of the token it is paid in ("25.00"); empty
    /// unless for sale.
    pub price: String,
    /// The same in the token's smallest unit: what `buy` is given back as
    /// the most to pay. 0 unless for sale.
    pub price_units: u64,
    /// The token the price is in.
    pub paid_in: TokenLabel,
}

/// What a command answered: a sentence to show.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Done {
    /// The account that was bought. A view draws it as an account's name.
    pub name: String,
    /// The sentence about it, without the name.
    pub text: String,
    /// The block it was applied in; 0 where the host did not say.
    pub block: u32,
}

interface! {
    pub trait Api = "namemarket" {
        fn login(user: String, service: String, chain: String);
        /// What the app says of itself on the user's landing page (the
        /// convention of `psibase_client_plugin::card`): for this app's
        /// own view and for the landing page's plugin, nobody else.
        fn card() -> psibase_client_plugin::card::Card;

        /// A COMPILED QUERY (pql: the body a client posts to the market's
        /// `/pql`), answered with the bytes the query service answers: from
        /// the plugin's memory, with nothing asked of the node, when
        /// everything the query selects is held there (the sale token, the
        /// lengths on sale and their prices, kept current by the service's
        /// events; a name known to be taken); if anything it selects is
        /// not, the WHOLE query is sent to the service. Public facts.
        fn pql(query: Vec<u8>) -> Vec<u8>;

        // ---- for this app's own view ----
        /// What a view shows of `name`: free, taken, for sale or not sold,
        /// and its price in words a person reads. Public facts only.
        fn offer(name: String) -> Offer;
        /// Buys `name` and registers it as an account the signed-in user
        /// owns, as ONE transaction this plugin opens: the wallet is asked
        /// for the payment (its `request_payment`: the wallet decides, asks
        /// the person where it must, and adds its own transfer), and this
        /// plugin adds the market's own action. `max_price`: the most to
        /// pay, in the sale token's smallest unit (an [`Offer`]'s
        /// `price_units`). `back`: the path of the view that asks, on this
        /// app's origin, where a person returns from the wallet; empty in
        /// a terminal. Fails with `needs-user` (the wallet's, as it said
        /// it) while the person has not decided: ask again, the same,
        /// afterwards.
        fn buy(name: String, max_price: u64, back: String) -> Done;
    }
}
