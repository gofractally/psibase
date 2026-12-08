//! The market in the future price of disk (gofractally/psibase#2445,
//! `../../INTERFACE.md`). The rules are in `disk-market-core`; this is
//! their binding to the chain: the tables, the calls to the token
//! ledger and to `vserver` (the index), and the events.
#![allow(non_snake_case)]

pub mod chain;
#[cfg(test)]
mod manipulation_tests;
#[cfg(test)]
mod market_tests;

use psibase::services::tokens::{Address, BENEFICIARY_WITHDRAWS, KEEP_ZERO, KIND_FIRST_FREE, TRUSTEE_WITHDRAWS};
use psibase::AccountNumber;

/// The service's account.
pub const MARKET: AccountNumber = psibase::account!("diskmarket");

/// The kind of an account's funds here: `{diskmarket, account, 16}`.
pub const KIND_FUNDS: u8 = KIND_FIRST_FREE;
/// The kind of what the market holds: `{diskmarket, diskmarket, 17}`.
pub const KIND_BOOK: u8 = KIND_FIRST_FREE + 1;
/// An account's funds: the service takes what an action costs, the
/// account takes out what it likes, only the two pay in, and the row
/// stays when it is empty.
pub const FUNDS_TERMS: u8 = TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS | KEEP_ZERO;
/// What the market holds: only the service moves it.
pub const BOOK_TERMS: u8 = TRUSTEE_WITHDRAWS | KEEP_ZERO;

/// `{diskmarket, user, 16}`.
pub fn funds_of(user: AccountNumber) -> Address {
    Address::held(MARKET, user, KIND_FUNDS)
}

/// `{diskmarket, diskmarket, 17}`.
pub fn book() -> Address {
    Address::held(MARKET, MARKET, KIND_BOOK)
}

#[psibase::service_tables]
pub mod tables {
    use async_graphql::SimpleObject;
    use psibase::AccountNumber;

    /// The parameters, set by the service's own authority. Absent: the defaults.
    #[table(name = "ParamsTable", index = 0)]
    #[derive(Debug, Clone, PartialEq, Eq, SimpleObject, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Params {
        /// A period, in blocks.
        pub period_blocks: u32,
        /// The cap of a period is the index at its start times this, in ppm.
        pub k_factor_ppm: u64,
        /// The least cap, in tokens per MB.
        pub k_min: u64,
        /// The pool's fee on every trade with it, in ppm.
        pub fee_ppm: u32,
        /// The fee on making and unmaking a pair, in ppm.
        pub pair_fee_ppm: u32,
        /// Who keeps the index, the billing token and the fee receiver.
        pub vserver: AccountNumber,
        /// Whose the subsidy's shares are.
        pub subsidy_holder: AccountNumber,
    }
    impl Params {
        #[primary_key]
        fn pk(&self) {}
    }
    impl Default for Params {
        fn default() -> Self {
            let rules = disk_market_core::Rules::default();
            Params {
                period_blocks: rules.period_blocks,
                k_factor_ppm: rules.k_factor_ppm,
                k_min: rules.k_min,
                fee_ppm: rules.fee_ppm,
                pair_fee_ppm: rules.pair_fee_ppm,
                vserver: psibase::services::virtual_server::SERVICE,
                subsidy_holder: crate::MARKET,
            }
        }
    }
    impl Params {
        pub fn rules(&self) -> disk_market_core::Rules {
            disk_market_core::Rules {
                period_blocks: self.period_blocks,
                k_factor_ppm: self.k_factor_ppm,
                k_min: self.k_min,
                fee_ppm: self.fee_ppm,
                pair_fee_ppm: self.pair_fee_ppm,
            }
        }
    }

    /// The period. `number` 0: the market has not started.
    #[table(name = "PeriodTable", index = 1)]
    #[derive(Debug, Clone, Default, PartialEq, Eq, SimpleObject, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Period {
        pub number: u32,
        /// The billing token.
        pub token: u32,
        pub start_block: u32,
        /// The period's last block.
        pub end_block: u32,
        /// The cap, per MB.
        pub k: u64,
        /// The index when the period began, per MB.
        pub index_start: u64,
    }
    impl Period {
        #[primary_key]
        fn pk(&self) {}
    }

    /// The market: pairs outstanding and the pool.
    #[table(name = "MarketTable", index = 2)]
    #[derive(Debug, Clone, Default, PartialEq, Eq, SimpleObject, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Market {
        /// Pairs outstanding, in claim units.
        pub pairs: u64,
        pub pool_tokens: u64,
        pub pool_long: u64,
        pub pool_short: u64,
        /// All shares, the subsidy's among them.
        pub shares: u64,
        pub subsidy_shares: u64,
        /// Settlement payments not yet collected.
        pub owed: u64,
        /// Fees the pool has kept, since the start.
        pub fees: u64,
    }
    impl Market {
        #[primary_key]
        fn pk(&self) {}
    }

    /// What an account holds. Removed when it holds nothing.
    #[table(name = "PositionTable", index = 3)]
    #[derive(Debug, Clone, Default, PartialEq, Eq, SimpleObject, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Position {
        #[primary_key]
        pub account: AccountNumber,
        pub long: u64,
        pub short: u64,
        pub shares: u64,
        /// The period these are of.
        pub period: u32,
    }

    /// A period that ended: what `roll` brings a holding through.
    #[table(name = "SettlementTable", index = 4)]
    #[derive(Debug, Clone, Default, PartialEq, Eq, SimpleObject, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Settlement {
        #[primary_key]
        pub period: u32,
        pub block: u32,
        /// The block's time, in seconds.
        pub time: u32,
        pub index: u64,
        /// The cap of the period that ended.
        pub k: u64,
        pub k_next: u64,
    }
}

/// What a withdrawal of a share paid.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct Withdrawn {
    pub tokens: u64,
    pub long: u64,
    pub short: u64,
}

#[psibase::service(name = "diskmarket", tables = "tables")]
pub mod service {
    use crate::chain::OnChain;
    use crate::tables::*;
    use crate::Withdrawn;
    use disk_market_core::exec::{execute, Action, Outcome};
    use psibase::*;

    fn run(action: Action) -> Outcome {
        match execute(&mut OnChain::default(), get_sender().value, &action) {
            Ok(outcome) => outcome,
            Err(error) => abort_message(error),
        }
    }

    fn amount(outcome: Outcome) -> u64 {
        match outcome {
            Outcome::Amount(n) => n,
            _ => 0,
        }
    }

    /// Starts the market's first period, if it has none yet and the
    /// network has a billing token: the service accepts the token and
    /// offers accounts their funds here (`{diskmarket, account, 16}`),
    /// so that a first deposit can be made. Every other action does the
    /// same when it is the first. Anyone.
    #[action]
    fn start() {
        run(Action::Start);
    }

    /// Makes `units` pairs: one claim that gains when disk gets dearer
    /// (LONG) and one that gains when it gets cheaper (SHORT) for each,
    /// against the cap in tokens, taken from the sender's funds here.
    /// Answers the tokens taken.
    #[action]
    fn make(units: u64) -> u64 {
        amount(run(Action::Make { units }))
    }

    /// Unmakes `units` pairs the sender holds both halves of, for the
    /// cap. Answers the tokens paid into the sender's funds.
    #[action]
    fn unmake(units: u64) -> u64 {
        amount(run(Action::Unmake { units }))
    }

    /// Buys `units` of the claim that gains when disk gets dearer (LONG)
    /// from the pool. Answers the tokens taken, the pool's fee included;
    /// fails if they are more than `max_cost`.
    #[action]
    fn buy_long(units: u64, max_cost: u64) -> u64 {
        amount(run(Action::BuyLong { units, max_cost }))
    }

    /// Sells `units` LONG to the pool. Answers the tokens paid, after
    /// the fee; fails if they are less than `min_proceeds`.
    #[action]
    fn sell_long(units: u64, min_proceeds: u64) -> u64 {
        amount(run(Action::SellLong { units, min_proceeds }))
    }

    /// Buys `units` of the claim that gains when disk gets cheaper
    /// (SHORT): makes that many pairs and sells their LONG to the pool.
    /// Answers the tokens taken: the collateral less what the LONG sold for.
    #[action]
    fn buy_short(units: u64, max_cost: u64) -> u64 {
        amount(run(Action::BuyShort { units, max_cost }))
    }

    /// Sells `units` SHORT: buys that many LONG from the pool and
    /// unmakes them with the sender's SHORT. Answers the tokens paid.
    #[action]
    fn sell_short(units: u64, min_proceeds: u64) -> u64 {
        amount(run(Action::SellShort { units, min_proceeds }))
    }

    /// Puts `amount` tokens of the sender's funds into the pool, for a
    /// share of it. Answers the shares; fails under `min_shares`.
    #[action]
    fn fund(amount: u64, min_shares: u64) -> u64 {
        self::amount(run(Action::Fund { amount, min_shares }))
    }

    /// Takes `shares` of the pool out: tokens, and what the pool holds
    /// more of (LONG or SHORT) in kind.
    #[action]
    fn withdraw(shares: u64) -> Withdrawn {
        match run(Action::Withdraw { shares }) {
            Outcome::Withdrawn(w) => Withdrawn { tokens: w.tokens, long: w.long, short: w.short },
            _ => Withdrawn::default(),
        }
    }

    /// The network's fee receiver, and nobody else, puts `amount` tokens
    /// of its funds here into the pool as funding. The shares are the
    /// subsidy's: no action takes them out. Answers the shares.
    #[action]
    fn subsidize(amount: u64) -> u64 {
        self::amount(run(Action::Subsidize { amount }))
    }

    /// Settles the period if its last block has passed. Anyone.
    #[action]
    fn settle() {
        run(Action::Settle);
    }

    /// Brings `account`'s holdings through the settlements it has not
    /// been through (at most 32 a call) and pays what they paid into
    /// its funds. Anyone.
    #[action]
    fn roll(account: AccountNumber) {
        run(Action::Roll { account: account.value });
    }

    /// Sets the parameters. The service itself.
    #[action]
    fn set_params(params: Params) {
        if get_sender() != get_service() {
            abort_message("only the service itself sets the parameters");
        }
        if let Err(error) = params.rules().check() {
            abort_message(error);
        }
        ParamsTable::new().put(&params).unwrap();
    }

    #[action]
    fn get_params() -> Params {
        ParamsTable::read().get_index_pk().get(&()).unwrap_or_default()
    }

    #[action]
    fn get_period() -> Period {
        PeriodTable::read().get_index_pk().get(&()).unwrap_or_default()
    }

    #[action]
    fn get_market() -> Market {
        MarketTable::read().get_index_pk().get(&()).unwrap_or_default()
    }

    /// An account's holdings, as stored: for the account and for this
    /// service's own queries.
    #[action]
    fn get_position(account: AccountNumber) -> Position {
        let sender = get_sender();
        if sender != account && sender != get_service() {
            abort_message("an account's holdings are told to that account");
        }
        PositionTable::read().get_index_pk().get(&account).unwrap_or(Position { account, ..Position::default() })
    }

    /// A change to an account's holdings. `kind`: `disk_market_core::cost::kind`.
    #[event(history)]
    pub fn moved(account: AccountNumber, kind: u8, units: u64, tokens: u64, fee: u64, price: u64, long: u64, short: u64, shares: u64, period: u32, block: u32, time: u32) {}

    /// The market after an action that changed the pool, and after a settlement.
    /// (`disk_index`, not `index`: a stored event's fields are the columns
    /// of a table, and `index` is a word of SQL.)
    #[event(history)]
    pub fn marked(block: u32, time: u32, period: u32, disk_index: u64, k: u64, price: u64, pairs: u64, pool_tokens: u64, pool_long: u64, pool_short: u64, shares: u64, fees: u64) {}

    /// A period ended.
    #[event(history)]
    pub fn settled(period: u32, block: u32, time: u32, disk_index: u64, k: u64, k_next: u64, pairs_before: u64, pairs_after: u64, paid: u64, pool_tokens: u64, pool_long: u64, pool_short: u64) {}
}
