//! The interface of the `psi` service's client plugin (`psi`'s
//! `/client/client-plugin.wasm`).
//!
//! WHAT IS READ IS READ LIVE (`live`, the module [`live`]): one prepared
//! query, answered now and again whenever what it selects changes. The
//! pools, the days, the budget, the totals; and the signed-in account's own
//! payments and what it holds at psi.
//!
//! WHAT IS DONE IS AN INTENT: one call, one transaction, its id. Amounts
//! are whole numbers of the token's smallest unit, never text. Where an
//! intent pays in (`bid`, `bid_btc`), the person's own transfer into what
//! they hold at psi is asked of the wallet's plugin into the same
//! transaction, so the payment and the bid are applied together or not at
//! all; where the wallet needs the person first, the call fails as the
//! wallet said it (`needs-user`, naming the wallet's request), and the
//! view asks again when the person has decided.
//!
//! ACCEPTING PSI (`accept`) is the person's own action too, and the
//! wallet's to ask about: the wallet adds it, or says it was done before.
//!
//! Every method is for psi's own view and nobody else.

use psibase_client_plugin::interface;

pub mod live;

pub const SERVICE: &str = "psi";
/// The wallet: the app whose plugin moves a person's tokens.
pub const WALLET: &str = "tokens";

/// The kind of the row an account holds at psi in the token service
/// (`{psi, account, 16, 0}`): the service's `psi_core::HELD`.
pub const HELD_KIND: u8 = 16;

/// Words of a refusal, said before anything is sent.
pub const NOT_YOURS: &str = "this is for psi's own view";
pub const NOT_STARTED: &str = "psi has not been started";
pub const NO_BTC: &str = "psi takes no btc yet";
pub const NO_TERM: &str = "no such term";
pub const NO_AMOUNT: &str = "amount must be more than zero";

/// What psi calls the account a person holds at psi (the row
/// `{psi, account, HELD, 0}` of a token), as a wallet writes it under
/// psi's name.
pub const HELD_NAME: &str = "Auction account";

interface! {
    pub trait Api = "psi" {
        fn login(user: String, service: String, chain: String);

        /// A LIVE QUERY (the module [`live`]): `query` is a prepared
        /// request against this plugin's published schema
        /// ([`live::SCHEMA`]); each item's `answer` is the pql answer to
        /// it. The first comes at once; the next whenever what the query
        /// selects changed. It asks the person nothing, ever.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;

        /// PAYS `amount` OF PSI INTO THE POOL OF `term` (in moons) at the
        /// coming closing: the person's own transfer of it into what they
        /// hold at psi (asked of the wallet), then the service's
        /// `bid(term, amount)`, in one transaction. Its id. What is paid
        /// in is not taken back.
        fn bid(term: u8, amount: u64) -> String;
        /// The bonds of a pool that closed, taken as the bond's own
        /// tokens into what the person holds at psi (the service's
        /// `claim(closing, term)`). The transaction's id.
        fn claim(closing: u32, term: u8) -> String;
        /// The bonds of a pool, never taken as tokens, redeemed for psi
        /// at or after their maturity (the service's `redeem(closing,
        /// term)`), AND THE PSI BROUGHT HOME IN THE SAME TRANSACTION:
        /// where psi's payment would not land in the person's balance by
        /// itself (the service then holds it at psi), the person's own
        /// transfer of it into their balance is asked of the wallet,
        /// which asks them in its own view before anything is sent. Yes:
        /// both are one transaction. No: the redemption alone, and the
        /// psi stays held at psi. A wallet that lets psi in is not
        /// asked: the service pays its balance directly. Where the
        /// wallet needs the person first, its failure (`needs-user`) is
        /// passed on and nothing is sent. The transaction's id.
        fn redeem(closing: u32, term: u8) -> String;
        /// `amount` of the bond tokens that matured at the closing
        /// `maturity`, out of what the person holds at psi, redeemed for
        /// as much psi (the service's `redeemBonds(maturity, amount)`),
        /// brought home in the same transaction as `redeem`'s is. The
        /// transaction's id.
        fn redeem_bonds(maturity: u32, amount: u64) -> String;
        /// PAYS `amount` OF BTC INTO TODAY'S POOL: the person's own
        /// transfer into what they hold at psi (asked of the wallet),
        /// then the service's `bidBtc(amount)`, in one transaction. Its id.
        fn bid_btc(amount: u64) -> String;
        /// The person's part of the psi of a day that is over (the
        /// service's `claimDay(day)`), brought home in the same
        /// transaction as `redeem`'s is. The transaction's id.
        fn claim_day(day: u32) -> String;
        /// Has a budget line paid what it is due for the time that has
        /// passed (the service's `payLine(id)`): anybody signed in may.
        /// The transaction's id.
        fn pay_line(id: u8) -> String;
        /// MOVES `amount` OF `token` OUT OF WHAT THE PERSON HOLDS AT PSI
        /// into their own balance: the person's own transfer, asked of
        /// the wallet. The transaction's id.
        fn take_out(token: u32, amount: u64) -> String;
        /// THE PERSON ACCEPTS PSI, at the foot of its terms: their own
        /// `tokens.accept` of the token, asked of the wallet (its
        /// `accept_into`), which asks the person once for a token. The
        /// transaction's id; empty where the person had accepted psi
        /// already, and nothing was sent. `me.accepted` says so from then on.
        fn accept() -> String;

        /// ONE SIDE OF THE COIN of a token psi issues, as a wallet shows
        /// it: the form `psibase_client_plugin::coin`. `name` is the
        /// token's name within psi (`b271213` for a bond, whose date is on
        /// its rim; anything else is drawn as psi itself). Answered to
        /// anybody, the same to everybody, from the arguments alone:
        /// nothing is read and nothing is asked for it.
        fn coin(token: u32, name: String, side: u8, detail: u8) -> psibase_client_plugin::coin::Coin;

        /// WHAT PSI CALLS THE KINDS OF ACCOUNT it keeps for people: the
        /// form `psibase_client_plugin::account_kinds`. One kind: what an
        /// account holds at psi ([`HELD_NAME`]). Answered to anybody, the
        /// same to everybody.
        fn account_kinds() -> Vec<psibase_client_plugin::account_kinds::AccountKind>;
    }
}
