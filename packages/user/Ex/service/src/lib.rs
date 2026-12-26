//! `ex`: the exchange, stage 1 (`mocks/trade/build/actions.md`). A market
//! is one constant-product pool and one limit book on a 10-bit price grid;
//! the orders of a price are pooled and filled in proportion.
//!
//! - [`math`]: the numbers, exact, with every rounding direction.
//! - [`rules`]: the actions, over a `World` (so the query service can ask
//!   "what would this do" of the same code).
//! - [`chain`]: the world on the chain: the tables below, the token
//!   service asked as `ex`, the UI events.
//!
//! CUSTODY. `ex` keeps no balance of anybody. Every amount is in a row of
//! the token service (`tokens-contract.md` A): a person's exchange balance
//! in SPOT `{ex, person, 16, 0}`, a pool in POOL `{ex, ex, 18, market}`,
//! what rests at a price in LEVEL `{ex, ex, 19, market << 32 | side << 24 |
//! rank}`, unclaimed proceeds in PAID `{ex, ex, 22, market}`. The figures
//! in the tables below are `ex`'s own count of those rows (I1 to I3).
#![allow(non_snake_case)]

pub mod chain;
pub mod cover;
pub mod index;
pub mod margin;
pub mod math;
pub mod rules;
#[cfg(test)]
#[path = "../../tests/src/mod.rs"]
mod tests;
pub mod trial;
pub mod two;

/// The most bytes of a market's name of a token (rule 3, point (e)).
pub const NAME_BYTES: usize = 8;
/// A market's name of a token WHEREVER IT IS PACKED (createMarket's two
/// last arguments, event 0, the market's row): bounded, so that a body
/// without the two is read as none and none.
pub type Name = Option<psio::pssz::BoundedString<NAME_BYTES>>;

/// A resting price: `m * 2^x` quote atoms per base atom.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Price {
    pub m: u16,
    pub x: i8,
}

/// A price REACHED (lists 13, 14): `m * 2^x` quote atoms per base atom,
/// with `2^31 <= m < 2^32`, so equal prices are equal bytes and prices
/// compare by `x`, then `m`. A grid price is exact in it; a pool's `Y / X`
/// is taken down to it (`math::px_of_pool`).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Px {
    pub m: u32,
    pub x: i8,
}

/// Any exact price: `quote / base` quote atoms per base atom.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Ratio {
    pub quote: u64,
    pub base: u64,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Pair {
    pub base: u64,
    pub quote: u64,
}

/// `placeLimit`'s argument. `mode`: 0 spot (1, margin, is stage 2).
/// `side`: 0 buy, 1 sell. `amount`: base atoms. `kind`: 0 standard,
/// 1 post only (2, lend, is stage 2).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct OrderInput {
    pub market: u32,
    pub mode: u8,
    pub side: u8,
    pub amount: u64,
    pub limit: Ratio,
    pub kind: u8,
}

/// What a `take` did: base and quote traded (quote without the fee), the
/// fee in the asset paid, the level legs that traded.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct TakeResult {
    pub base: u64,
    pub quote: u64,
    /// All the taker paid on top, the surcharge included.
    pub fee: u64,
    pub levels: u32,
    /// Why base was left: 0 nothing stopped it (or none was left); 1 the
    /// level limit; 3 the speed limit left pool trade undone.
    pub stopped: u8,
    /// The part of `fee` booked to the surcharge pot.
    pub surcharge: u64,
    /// Margin (mode 1): atoms of the token handed over that were borrowed.
    pub borrowed: u64,
    /// Margin (mode 1): atoms of the token owed that were paid back.
    pub repaid: u64,
    /// Margin, part 3: how many forced covers (events 13) the action made
    /// before its own effect, in any mode.
    pub covers: u32,
}

/// What `placeLimit` did. `order`: 0 when nothing rests. `rested` and
/// `returned` are base atoms.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct PlaceResult {
    pub order: u64,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub restsAt: Option<Price>,
    pub rested: u64,
    pub returned: u64,
    /// Margin (mode 1): atoms of the token handed over that were borrowed.
    pub borrowed: u64,
    /// Margin (mode 1): atoms of the token owed that were paid back.
    pub repaid: u64,
    /// Margin, part 3: how many forced covers (events 13) the action made
    /// before its own effect, in any mode.
    pub covers: u32,
}

/// What `cancelAll` did (rule 7b). `cancelled`: the orders it cancelled, at
/// most 32. `more`: an order of the sender's in the market lies beyond the
/// last one the action judged (calling again reaches it).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct CancelAllResult {
    pub cancelled: u32,
    pub more: bool,
}

/// WHAT AN ACTION THAT NAMES A MARKET ANSWERS (settled 25 Dec): ONE type
/// of two shapes, on every action the rule of the most one action may
/// collect serves (`cover::at_the_limit`): `enterPool`, `enterInProportion`,
/// `exitPool`, `placeLimit`, `cancel`, `cancelAll`, `take`, `poke`,
/// `setParams`. (Not `claim`: a claim is paid as far as its row reaches and
/// is never a collection only. Not `toMargin` nor `toSpot`: a move pays
/// between its sender's own rows and is never a collection only, so that
/// a transaction that holds one beside its sender's own transfer is all or
/// nothing; each answers nothing.) No caller can take the second shape
/// for the first: whoever reads the answer must say which it is.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub enum Outcome<T> {
    /// WHAT WAS ASKED WAS DONE: what the action answers of it (nothing, for
    /// an action that answers nothing).
    Done(T),
    /// COLLECTED, NOT DONE. At the most one action may collect
    /// (`collectMost`), its payment still short, the action was accepted AS
    /// A COLLECTION ONLY: it handed over for this many covered positions of
    /// the market, AT LEAST ONE, kept that and the market's clock step, and
    /// did nothing else of what was asked. Sent again it finds that many
    /// fewer behind.
    Collected(u32),
}

/// What `enterPool` did.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct EnterResult {
    pub shares: u64,
    pub sold: Pair,
    pub bought: Pair,
    pub fee: u64,
    pub paidIn: Pair,
    pub returned: Pair,
    pub levels: u32,
}

/// THE PROTECTIONS' FIGURES of a market (rule 21), and the defaults a new
/// market takes. The order is the order event 16 carries them in; what the
/// margin adds comes after these eight.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct MarginParams {
    /// The speed limit: how far from the average the pool may be moved,
    /// in millionths of the price. 0: no limit.
    pub speedPpm: u32,
    /// Seconds: the window of the slow average.
    pub slowWindow: u32,
    pub exitRatePpm: u32,
    pub exitDay: u32,
    pub exitGapCap: u32,
    pub exitGenerationsMax: u32,
    /// The most a pool leg pays, the market's fee and the surcharge together.
    pub surchargeCapPpm: u32,
    /// The least one deviation is, in millionths of the price.
    pub deviationFloorPpm: u32,
    // MARGIN PART 2's fifteen (the model's `PositionParams`), in its order.
    /// The 1.25: collateral counts at 1,000,000 / this in the opening test.
    pub openMarginPpm: u32,
    pub maintMarginPpm: u32,
    pub penaltyPpm: u32,
    /// A token's debt against the pool's reserve of it; 0: none.
    pub debtLimitPpm: u32,
    /// The scale of a step's capacity; 0: none.
    pub stepCapPpm: u32,
    /// The most occupied steps a token.
    pub stepsMax: u32,
    /// The least loan of one action, atoms.
    pub minBorrow: u32,
    /// Seconds.
    pub ratePeriod: u32,
    pub rateGainPpm: u32,
    pub rateMaxStepPpm: u32,
    pub rateTargetPpm: u32,
    /// Parts per million a year, as the two after it.
    pub rateFloorPpm: u32,
    pub rateCeilingPpm: u32,
    pub rateInitialPpm: u32,
    /// The most rate steps one clock step makes.
    pub rateCatchupMax: u32,
    // MARGIN PART 3's six (the model's `CoverParams`), in its order.
    /// The least debt a cover in part buys, atoms.
    pub coverMin: u32,
    /// Seconds: how long after a cover the no-chase row holds; 0: off.
    pub chaseWindow: u32,
    /// The most covered positions any action that names the market hands
    /// over for, besides its sender's own; 0: none.
    pub sweep: u32,
    /// The rounding allowance: every test of "enough collateral" counts
    /// this many atoms fewer than the margin row holds.
    pub roundingAtoms: u32,
    /// And this many atoms more than the position owes.
    pub roundingDebt: u32,
    /// The most covered positions one action hands over for so that the
    /// row its own payment comes from holds it; 0: none for a payment.
    pub collectMost: u32,
}

/// The UI events' numbers (`event-wire`) and their data: the pssz record
/// of the fields in the order `actions.md` section 5 gives.
pub mod ui {
    use psibase::AccountNumber;

    pub const MARKET_CREATED: u8 = 0;
    pub const POOL_CHANGED: u8 = 1;
    pub const LEVEL_CHANGED: u8 = 2;
    pub const TRADED: u8 = 3;
    pub const ORDER_CHANGED: u8 = 4;
    /// (5 was `balanceChanged`, an account's spot balance. It is gone: a
    /// balance is the token service's to say, and the wallet's plugin says
    /// it live. The number is not given to another event.)
    pub const CONFIG_CHANGED: u8 = 6;
    /// Margin, part 3, forced covers: 7 the no-chase row a cover wrote,
    /// 13 a purchase a cover made, 15 what a covered account handed over,
    /// 18 what a claim left unpaid on an order.
    pub const CHASE_CHANGED: u8 = 7;
    pub const COVER_MADE: u8 = 13;
    pub const COVERED: u8 = 15;
    pub const ORDER_UNPAID: u8 = 18;
    /// The protections' events. (12 and 14 are not sent by this build;
    /// their numbers are kept for them.)
    pub const CLOCK_CHANGED: u8 = 8;
    pub const SURCHARGE_CHANGED: u8 = 9;
    /// Margin, part 2.
    pub const POSITION_CHANGED: u8 = 10;
    pub const DEBT_CHANGED: u8 = 11;
    pub const PARAMS_CHANGED: u8 = 16;
    pub const OPEN_CHANGED: u8 = 17;

    /// 10, to the account only: the sender's margin rows of a market and
    /// its position after an action that changed either. Absolute values.
    /// `token` 0 with `units` 0: nothing is owed.
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct PositionChanged {
        pub account: AccountNumber,
        pub market: u32,
        /// The margin rows after the action: base, quote.
        pub heldBase: u64,
        pub heldQuote: u64,
        pub token: u32,
        pub units: u128,
        pub step: i32,
        pub principal: u64,
        pub cost: u64,
        /// PART 3: the collateral a unit that a forced cover in part wrote
        /// on the group the position stands in, 256 bits as four u64
        /// limbs, the least first (the bytes of psio's `Uint256`); 0: none
        /// wrote one (the ladder's own figure of `step`).
        pub ratio: [u64; 4],
    }

    /// 7, to everybody: the no-chase row a cover wrote, whole. `token`:
    /// the token the cover bought from the pool. `top`, `low`: the pool's
    /// price before and after the cover (log2 of quote a base, Q32).
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ChaseChanged {
        pub market: u32,
        pub token: u32,
        pub top: i64,
        pub low: i64,
        pub since: u32,
    }

    /// 13, to everybody: one for each purchase a cover made (the due
    /// groups of one token, covered together at one price), in the order
    /// made. No group and no account is named.
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct CoverMade {
        pub market: u32,
        /// The token owed, which the cover bought.
        pub token: u32,
        /// 0: inside the gap since the last block, at `time`; 1: at the
        /// clock step after the gap; 2: before the sender's action.
        pub cause: u8,
        pub time: u32,
        /// Atoms of the token owed bought and paid back.
        pub bought: u64,
        /// Atoms of the other token it cost the covered, the fee in it,
        /// the charge not.
        pub sold: u64,
        pub fee: u64,
        /// The charge, atoms of the token sold, to the pool's fee pot.
        pub charge: u64,
        /// Of `bought`: from the pool; and paid by the collateral of the
        /// covers of the other token made in the same round.
        pub fromPool: u64,
        pub crossed: u64,
        /// The part of each covered position that was covered, in ppm;
        /// 0: the groups were covered whole.
        pub partPpm: u32,
        /// How many positions were covered.
        pub accounts: u32,
        /// The cover's number on the tape (`traded.seq`'s sequence).
        pub seq: u64,
    }

    /// 15, to the account only: sent by the action that brings the
    /// account's position to date, ONE for all the covers of its group
    /// since it was last brought to date. Event 10 follows.
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Covered {
        pub account: AccountNumber,
        pub market: u32,
        /// The token owed.
        pub token: u32,
        /// Atoms of the other token that leave the account's margin row
        /// in this action, the charge in it.
        pub sold: u64,
        /// Atoms of the token owed the account owes less.
        pub repaid: u64,
        /// The account's part of the charge, atoms of the token sold.
        pub charge: u64,
        /// How many covers this one event says (at least 1).
        pub covers: u32,
        /// The last of them: its own time and its number on the tape.
        pub time: u32,
        pub seq: u64,
    }

    /// 18, to the account only: what a claim left unpaid on an order,
    /// whenever it changes; the absolute value. After the order's event 4.
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct OrderUnpaid {
        pub account: AccountNumber,
        pub order: u64,
        pub market: u32,
        pub unpaid: u64,
    }

    /// 11, to everybody: a token's debt in a market after an action that
    /// changed it. The row whole, in its field order.
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct DebtChanged {
        pub market: u32,
        pub token: u32,
        pub sd: u128,
        pub shares: u128,
        pub rate: u128,
        pub rateTime: u32,
        pub time: u32,
        pub earned: u128,
        pub residual: u128,
        pub steps: u32,
    }

    /// 8: a market's clock after the clock step that moved it (and at
    /// `createMarket`). The whole row: a picture replaces what it holds.
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ClockChanged {
        pub market: u32,
        pub slow: i64,
        pub time: u32,
        pub variance: u128,
        pub sample: i64,
        pub sum: i128,
    }

    /// 9: a market's surcharge pots after an action that moved them. It
    /// stands right after the action's `poolChanged`.
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct SurchargeChanged {
        pub market: u32,
        pub base: u64,
        pub quote: u64,
    }

    /// 16: a market's figures after rule 21; market 0: the defaults.
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ParamsChanged {
        pub market: u32,
        pub params: crate::MarginParams,
    }

    /// 17: rule 20. `built`: the parts this build has.
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct OpenChanged {
        pub open: u32,
        pub built: u32,
    }

    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ConfigChanged {
        pub maxLevels: u32,
        /// The least take as it stands (`math::least_take`): the event says
        /// the whole configuration, whichever figure was set.
        pub minTake: u64,
    }

    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct MarketCreated {
        pub market: u32,
        pub base: u32,
        pub quote: u32,
        pub feePpm: u32,
        pub shareToken: u32,
        pub basePrecision: u8,
        pub sidePoolOf: u32,
        /// The quote token's precision as the market keeps it (`MarketRow.qp`):
        /// a buy's least take is held to one whole quote token.
        pub quotePrecision: u8,
        /// The two names its maker gave (rule 3, point (e)); none: no name.
        pub baseName: crate::Name,
        pub quoteName: crate::Name,
    }

    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct PoolChanged {
        pub market: u32,
        pub base: u64,
        pub quote: u64,
        pub shares: u64,
        pub feeBase: u64,
        pub feeQuote: u64,
        /// The block's time, seconds: `traded.time` of the same block.
        pub time: u32,
    }

    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct LevelChanged {
        pub market: u32,
        pub side: u8,
        pub m: u16,
        pub x: i8,
        pub generation: u32,
        pub remaining: u64,
        pub shares: u128,
        pub acc: u128,
        pub open: bool,
        /// What the generation is still due, and how many orders it has,
        /// as the action left them. An order ALONE in it (`n` = 1) can
        /// collect all of `due`; one that shares it, the figure by its
        /// shares. (Swept: 0 and 0.)
        pub due: u64,
        pub n: u32,
    }

    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Traded {
        pub market: u32,
        pub side: u8,
        pub base: u64,
        pub quote: u64,
        pub fee: u64,
        pub poolBase: u64,
        pub levels: u32,
        /// The price the take's final fill reached (list 13).
        pub px: crate::Px,
        pub time: u32,
        /// Block number << 32 | the trade's number in its block.
        pub seq: u64,
    }

    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct OrderChanged {
        pub account: AccountNumber,
        pub order: u64,
        pub market: u32,
        pub side: u8,
        pub m: u16,
        pub x: i8,
        pub generation: u32,
        pub s: u128,
        /// The level's `acc` when the order joined or was last paid.
        pub acc0: u128,
        pub kind: u8,
        pub open: bool,
    }
}

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    /// The service's one row of counters and the level limit (N7).
    #[table(name = "ConfigTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ConfigRow {
        pub next_market: u32,
        pub next_order: u64,
        pub max_levels: u32,
        /// The least a take may hand over, in atoms of the token it pays
        /// with (`math::least_take`; point 6, (b)). Rule 11b sets it.
        pub min_take: u64,
    }
    impl ConfigRow {
        #[primary_key]
        fn pk(&self) {}
    }

    /// What a market IS: never written again after `createMarket`.
    #[table(name = "MarketTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct MarketRow {
        #[primary_key]
        pub id: u32,
        pub base: u32,
        pub quote: u32,
        /// The base token's precision, read once at creation (N5).
        pub bp: u8,
        pub fee_ppm: u32,
        pub share_token: u32,
        /// The two tokens, the lower number first: the pair's key.
        pub lo: u32,
        pub hi: u32,
        /// The quote token's precision, read once at creation as `bp` is: a
        /// buy's least take is held to one whole quote token.
        pub qp: u8,
        /// The two names its maker gave (rule 3, point (e)): capitals A to
        /// Z and digits, at most 8; none: no name.
        pub base_name: crate::Name,
        pub quote_name: crate::Name,
    }
    impl MarketRow {
        /// One market per pair and fee, either orientation (B6).
        #[secondary_key(1)]
        fn by_pair(&self) -> (u32, u32, u32) {
            (self.lo, self.hi, self.fee_ppm)
        }
        /// The markets a token is in (the queries `sidePoolsOf`).
        #[secondary_key(2)]
        fn by_base(&self) -> (u32, u32) {
            (self.base, self.id)
        }
        #[secondary_key(3)]
        fn by_quote(&self) -> (u32, u32) {
            (self.quote, self.id)
        }
    }

    /// A market's figures: the pool's reserves `x`, `y`, the fee pot
    /// `fx`, `fy` (the POOL row holds reserve plus pot: I1), the shares
    /// outstanding `t` (I5), and what PAID holds of each token (I3).
    #[table(name = "PoolTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct PoolRow {
        #[primary_key]
        pub id: u32,
        pub x: u64,
        pub y: u64,
        pub fx: u64,
        pub fy: u64,
        pub t: u64,
        /// THE KEPT PRODUCT (point 6, 2): `x * y` when the pool was made
        /// and after each entry and exit. A trade does not change it; every
        /// pool leg is priced from it (`math::buy_cost`, `sell_proceeds`).
        pub k: u128,
        pub unclaimed_base: u64,
        pub unclaimed_quote: u64,
        /// The number the market's next generation takes (list 13): one
        /// counter a market, never used twice.
        pub next_g: u32,
        /// The records of this market handed to the index service `ex+2`,
        /// which counts those it indexed: the two are equal a block later
        /// unless a record was lost (the query `indexed`).
        pub handed: u64,
    }

    /// A token `ex` has accepted in the token service (A9).
    /// `share_of`: the market whose share token it is, or 0.
    #[table(name = "TokenTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct TokenRow {
        #[primary_key]
        pub token: u32,
        pub share_of: u32,
    }

    /// A price level with an OPEN generation, and that generation's
    /// number. Removed when the generation closes or is swept (list 13:
    /// nothing is kept per emptied level). `open` is always true.
    #[table(name = "LevelTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct LevelRow {
        pub market: u32,
        pub side: u8,
        pub rank: u32,
        pub g: u32,
        pub open: bool,
    }
    impl LevelRow {
        #[primary_key]
        fn pk(&self) -> (u32, u8, u32) {
            (self.market, self.side, self.rank)
        }
    }

    /// A GENERATION of a level. `r`: what the LEVEL row holds for it
    /// (I2). `s`: its shares. `acc`: proceeds per share, scaled by 2^64.
    /// `due`: proceeds paid for its fills and not yet claimed (in PAID).
    /// `n`: its orders. A closed generation is frozen (TS A5): its orders
    /// are paid `floor(s * r0 / S)` of what it held when it closed, and
    /// `r` falls as they are paid; what is left goes to the pool (E5).
    #[table(name = "GenTable", index = 5)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct GenRow {
        pub market: u32,
        pub side: u8,
        pub rank: u32,
        pub g: u32,
        pub open: bool,
        pub r: u64,
        pub r0: u64,
        pub s: u128,
        pub acc: u128,
        pub due: u64,
        pub n: u32,
    }
    impl GenRow {
        #[primary_key]
        fn pk(&self) -> (u32, u8, u32, u32) {
            (self.market, self.side, self.rank, self.g)
        }
    }

    /// THE BOOK: the levels whose open generation has shares, in price
    /// order. What a take walks.
    #[table(name = "BookTable", index = 6)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct BookRow {
        pub market: u32,
        pub side: u8,
        pub rank: u32,
    }
    impl BookRow {
        #[primary_key]
        fn pk(&self) -> (u32, u8, u32) {
            (self.market, self.side, self.rank)
        }
    }

    /// A resting order. It rests until its owner cancels it (T0: no rule
    /// reads the time for an order).
    /// The trades of the block being built, counted for `traded.seq`.
    #[table(name = "SeqTable", index = 8)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct SeqRow {
        pub block: u32,
        pub next: u32,
    }
    impl SeqRow {
        #[primary_key]
        fn pk(&self) {}
    }

    #[table(name = "OrderTable", index = 7)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct OrderRow {
        #[primary_key]
        pub id: u64,
        pub owner: AccountNumber,
        pub market: u32,
        /// 0 bid, 1 ask.
        pub side: u8,
        /// 0 standard, 1 post only.
        pub kind: u8,
        pub rank: u32,
        pub g: u32,
        pub s: u128,
        /// The level's figure (`acc`) when the order joined or was last
        /// paid: what it can claim is what it earned since then.
        pub acc0: u128,
        /// What a claim left unpaid on the order: the row the orders are
        /// paid from did not hold all of it, covered borrowers being
        /// behind. The next claim pays it first. Event 18 says it.
        pub unpaid: u64,
    }
    impl OrderRow {
        #[secondary_key(1)]
        fn by_owner_market(&self) -> (AccountNumber, u32, u64) {
            (self.owner, self.market, self.id)
        }
        #[secondary_key(2)]
        fn by_owner(&self) -> (AccountNumber, u64) {
            (self.owner, self.id)
        }
    }

    /// The protections' one row: the parts that are open (rule 20) and
    /// the figures a new market takes (rule 21 with market 0). Not there:
    /// nothing is open and the defaults are the build's own.
    #[table(name = "Config2Table", index = 9)]
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Config2Row {
        pub open: u32,
        pub defaults: crate::MarginParams,
    }
    impl Config2Row {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A market's figures: written at `createMarket` and by rule 21.
    #[table(name = "ParamsTable", index = 10)]
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ParamsRow {
        #[primary_key]
        pub market: u32,
        pub params: crate::MarginParams,
    }

    /// A MARKET'S CLOCK: the time of its last clock step, the slow average
    /// `slow` (log2 of the price, times 2^48) and the three figures the
    /// deviation is kept in (`ex_model::clock::Deviation`). Written at
    /// most once per market and block time: by `createMarket`, then by
    /// the clock step of the first action of a later block that names the
    /// market, from the pool as that action found it.
    #[table(name = "ClockTable", index = 11)]
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ClockRow {
        #[primary_key]
        pub market: u32,
        pub time: u32,
        pub slow: i64,
        pub variance: u128,
        pub sample: i64,
        pub sum: i128,
    }

    /// A MARKET'S SURCHARGE POTS: what pool legs away from the average
    /// paid above the market's fee, of each token. The atoms lie in the
    /// pool's token rows, as the fee pots' do; a share's worth counts
    /// them with the fee pots, each pot rounded by itself. No row: both
    /// are 0.
    #[table(name = "SurchargeTable", index = 12)]
    #[derive(
        Debug,
        Clone,
        Copy,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct SurchargeRow {
        #[primary_key]
        pub market: u32,
        pub base: u64,
        pub quote: u64,
    }

    /// MARGIN, PART 2. A PERSON'S POSITION in a market: ONE debt, in one
    /// token. No row: nothing is owed. The collateral is not here: it is
    /// in the person's own margin rows of the token service
    /// (`{ex, person, 17, market}`), never pooled.
    #[table(name = "PositionTable", index = 13)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct PositionRow {
        pub account: AccountNumber,
        pub market: u32,
        /// The token owed (the market's base or its quote).
        pub token: u32,
        /// The step it is filed on. Never shown to anyone.
        pub step: i32,
        /// Its part of the token's debt: it owes
        /// `ceil(units * Debt.sd / Debt.shares)`, atoms times 2^32.
        pub units: u128,
        /// Atoms of the token owed borrowed and not yet paid back.
        pub principal: u64,
        /// Atoms of the other token those were traded for.
        pub cost: u64,
        /// THE GROUP it stands in: the round of its step (`StepRow.round`).
        /// Where the step of that round is no longer there, the group was
        /// covered whole and its record is the `ClosedRow` of
        /// (market, token, step, round).
        pub round: u32,
        /// The group's `kept` as it stood when the position was last
        /// brought to date, 512 bits, the least limb first. Its true units
        /// now are `units * StepRow.kept / kept`, rounded up.
        pub kept: [u64; 8],
        /// Its counted collateral then, atoms of the other token: what of
        /// its own margin row is the group's.
        pub held: u64,
        /// The group's `covers`, `bought` and `charged` as they stood then.
        pub seen: u32,
        pub bought: [u64; 8],
        pub charged: [u64; 8],
        /// The rounding allowance it was filed with: the units of that
        /// many atoms of debt its collateral is counted for besides its
        /// own, and the atoms of its collateral no test counted.
        pub extra: u128,
        pub allow: u64,
    }
    impl PositionRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.account, self.market)
        }
        /// THE SECOND KEY: the members of one group together, the one a
        /// cover has left furthest behind first (`seen`). Read by the
        /// collection alone, one row at a time; a cover writes no
        /// position, so it writes no entry here. A position's write adds
        /// one entry, and removes one where the entry's figures changed.
        #[secondary_key(1)]
        fn by_group(&self) -> (u32, u32, i32, u32, u32, AccountNumber) {
            (
                self.market,
                self.token,
                self.step,
                self.round,
                self.seen,
                self.account,
            )
        }
    }

    /// WHAT A STEP HOLDS: the positions filed on one step of the ladder,
    /// of one token owed in one market. No row: nobody is filed there.
    /// `rung` is the step moved up by the ladder's span
    /// (`margin::step_key`), so the rows of a token lie lowest step first.
    #[table(name = "StepTable", index = 14)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct StepRow {
        pub market: u32,
        pub token: u32,
        pub rung: u32,
        /// The units of the positions filed on it.
        pub units: u128,
        /// Their counted collateral, atoms of the other token.
        pub locked: u64,
        /// How many positions.
        pub members: u32,
        /// The step's own ratio over 2^112, in four 64-bit limbs, lowest
        /// first; all 0: the ladder's figure. A cover in part writes one.
        pub ratio: [u64; 4],
        /// WHICH GROUP this is, of those that stood on this step: one more
        /// than the last `ClosedRow` of the step still kept, 0 where none.
        pub round: u32,
        /// THE RUNNING FIGURE: the part of each unit still owed since the
        /// group began, over 2^256, 512 bits, the least limb first. 1 when
        /// the step is made; every cover in part multiplies it down.
        pub kept: [u64; 8],
        /// The sum of its members' `PositionRow.held`. `held - locked` is
        /// the collateral the group's members owe the pool's row and have
        /// not handed over.
        pub held: u64,
        /// Units of `units` that are nobody's exact share, kept so that
        /// each member's units can be rounded up when he is brought to
        /// date; and the atoms of `locked` kept for the same roundings.
        pub spare: u128,
        pub slack: u64,
        /// How many members a cover has touched and nobody has brought to
        /// date.
        pub behind: u32,
        /// How many covers the group has had; the tape's number and the
        /// time of the last one.
        pub covers: u32,
        pub seq: u64,
        pub time: u32,
        /// What the covers bought and what they charged, for each unit of
        /// the group at `kept` 1; 512 bits each.
        pub bought: [u64; 8],
        pub charged: [u64; 8],
        /// The sums of its members' `PositionRow.extra` and `allow`.
        pub extra: u128,
        pub allow: u64,
    }
    impl StepRow {
        #[primary_key]
        fn pk(&self) -> (u32, u32, u32) {
            (self.market, self.token, self.rung)
        }
    }

    /// A TOKEN'S DEBT in a market. Made with the market, or by the
    /// market's first clock step with margin open.
    #[table(name = "DebtTable", index = 15)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct DebtRow {
        pub market: u32,
        pub token: u32,
        /// All that is owed, interest included: atoms times 2^32.
        pub sd: u128,
        /// The units of all positions.
        pub shares: u128,
        /// The stored rate, a second, times 2^64.
        pub rate: u128,
        /// Up to when the rate's periods are counted.
        pub rate_time: u32,
        /// Up to when interest is in `sd`.
        pub time: u32,
        /// Interest charged so far, atoms times 2^32: the pool's.
        pub earned: u128,
        /// What rounding payments up to whole atoms has left, times 2^32.
        pub residual: u128,
        /// The occupied steps.
        pub steps: u32,
    }
    impl DebtRow {
        #[primary_key]
        fn pk(&self) -> (u32, u32) {
            (self.market, self.token)
        }
    }

    /// MARGIN, PART 3. A GROUP COVERED WHOLE: ONE row for each whole cover
    /// of a step, never one a member; it goes when its last member has
    /// handed over. The step's place is free at once: the next filing
    /// there makes a step of the next round.
    #[table(name = "ClosedTable", index = 16)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ClosedRow {
        pub market: u32,
        /// The token owed.
        pub token: u32,
        pub rung: u32,
        pub round: u32,
        /// The group's units as the cover found them, and what of them no
        /// member has yet answered for.
        pub all: u128,
        pub units: u128,
        /// The group's `kept` as the cover found it.
        pub kept: [u64; 8],
        /// What the cover left of the group's collateral, and what of it
        /// no member has kept yet.
        pub surplus: u64,
        pub left: u64,
        /// How many members have not handed over.
        pub members: u32,
        /// The group's `covers`, `bought` and `charged` with this cover in
        /// them; the tape's number and the time of this cover.
        pub covers: u32,
        pub seq: u64,
        pub time: u32,
        pub bought: [u64; 8],
        pub charged: [u64; 8],
    }
    impl ClosedRow {
        #[primary_key]
        fn pk(&self) -> (u32, u32, u32, u32) {
            (self.market, self.token, self.rung, self.round)
        }
    }

    /// NO CHASE: written by a cover that bought from the pool and moved
    /// its price. `token`: the token the cover BOUGHT from the pool, which
    /// a trade back hands the pool. A row older than `chaseWindow` says
    /// nothing and may stand.
    #[table(name = "ChaseTable", index = 17)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ChaseRow {
        pub market: u32,
        pub token: u32,
        /// The pool's price before the cover (log2 of quote a base, Q32),
        /// or the price still standing from an earlier cover where that is
        /// further from the pool's; and the pool's price after the cover.
        pub top: i64,
        pub low: i64,
        /// The block time of the action that made the cover.
        pub since: u32,
    }
    impl ChaseRow {
        #[primary_key]
        fn pk(&self) -> (u32, u32) {
            (self.market, self.token)
        }
    }

    /// WHAT THE COVERED HAVE NOT HANDED OVER, one row a token of a market.
    /// `owed`: the collateral of that token the pool's row is owed by
    /// covered members who have not handed over (it can stand a few atoms
    /// under 0 between a group's hand-overs: the members' roundings).
    /// `paid_due`: what the pool's row owes the market's PAID row, for
    /// orders a cover bought from while the pool's row was short; paid
    /// first out of every hand-over.
    #[table(name = "OwedTable", index = 18)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct OwedRow {
        pub market: u32,
        pub token: u32,
        pub owed: i128,
        pub paid_due: u64,
    }
    impl OwedRow {
        #[primary_key]
        fn pk(&self) -> (u32, u32) {
            (self.market, self.token)
        }
    }
}

#[psibase::service(name = "ex", tables = "tables")]
pub mod service {
    use crate::chain::OnChain;
    use crate::cover::Did;
    use crate::math;
    use crate::rules::{self, OrderIn, R};
    use crate::trial::Trial;
    use crate::{
        CancelAllResult, EnterResult, MarginParams, OrderInput, Outcome, Pair, PlaceResult, Price,
        Ratio, TakeResult,
    };
    use psibase::*;

    fn done<T>(r: R<T>) -> T {
        match r {
            Ok(v) => v,
            Err(why) => abort_message(why),
        }
    }

    /// AN ACTION THAT NAMES A MARKET runs on a trial copy over the chain
    /// (`trial`): its rows, transfers and events are written out once,
    /// when its rules are done. Refused: nothing was written.
    fn tried<T>(rules: impl FnOnce(&mut Trial<OnChain>) -> R<T>) -> T {
        let chain = core::cell::RefCell::new(OnChain::new());
        let mut copy = Trial::new(&chain);
        let out = done(rules(&mut copy));
        done(copy.commit());
        out
    }

    /// AN ACTION THAT NAMES A MARKET, WITH ITS COVERS (`cover::covered`):
    /// the market's clock step with the covers time has made due, then the
    /// covers the action's own effect would make due, made before that
    /// effect. Answers what the rules answer, and how many covers the
    /// action made; or that it was a collection only (`Did::Collected`).
    fn covered<T>(market: u32, rules: impl Fn(&mut Trial<OnChain>) -> R<T>) -> Did<(T, u32)> {
        own(|w| crate::cover::covered(w, market, crate::cover::Kind::Action, &rules))
    }

    /// A TRADER'S OWN ACTION (`take`, `placeLimit`, a move, a cancel, a
    /// claim) is run by `cover`'s function of it, which the read
    /// `coverLineAfter` runs too: one code path. Answers what it answers,
    /// and how many covers the action made; or that it was a collection
    /// only.
    fn own<T>(rules: impl FnOnce(&mut Trial<OnChain>) -> R<Did<T>>) -> Did<(T, u32)> {
        tried(|w| {
            let did = rules(w)?;
            let covers = w.notes().covers;
            Ok(did.map(|out| (out, covers)))
        })
    }

    /// WHAT THE ACTION ANSWERS (`Outcome`): what was asked, done, as
    /// `answer` makes it of what the rules answered and the covers the
    /// action made; or collected, not done.
    fn said<T, V>(did: Did<(T, u32)>, answer: impl FnOnce(T, u32) -> V) -> Outcome<V> {
        match did {
            Did::Done((out, covers)) => Outcome::Done(answer(out, covers)),
            Did::Collected(n) => Outcome::Collected(n),
        }
    }

    /// A move into or out of the sender's margin row of a market. NEVER A
    /// COLLECTION ONLY (`cover::done_or_refused`): done, or refused whole,
    /// so that a transaction that holds a move beside its sender's own
    /// transfer is all or nothing.
    fn moved(which: crate::margin::Move, market: u32, token: u32, amount: u64) {
        tried(|w| crate::cover::moved(w, which, market, token, amount))
    }

    fn pair(p: (u64, u64)) -> Pair {
        Pair {
            base: p.0,
            quote: p.1,
        }
    }

    /// What an entry did, as rules 4 and 4c answer it.
    fn entered(o: rules::EnterOut) -> EnterResult {
        EnterResult {
            shares: o.shares,
            sold: pair(o.sold),
            bought: pair(o.bought),
            fee: o.fee,
            paidIn: pair(o.paid_in),
            returned: pair(o.returned),
            levels: o.levels,
        }
    }

    fn ratio(r: Ratio) -> math::Ratio {
        math::Ratio {
            quote: r.quote,
            base: r.base,
        }
    }

    /// Rule 0. `ex` accepts `token` if it has not, then opens the
    /// sender's spot row for it, empty, if it is not open. A deposit is
    /// the sender's own transfer into that row.
    #[action]
    fn open(token: u32) {
        done(rules::open(&mut OnChain::new(), token))
    }

    /// Rule 3. A new market of two listable tokens with its first
    /// liquidity, paid from the sender's spot rows; answers its number.
    ///
    /// `baseName`, `quoteName`: what the market calls its two tokens, each
    /// at most 8 of the capitals A to Z and the digits (`bad name`); none
    /// or empty: no name. They are the LAST two arguments, optional and
    /// bounded: a body packed with the five arguments before them alone
    /// gives none.
    #[action]
    fn createMarket(
        base: u32,
        quote: u32,
        baseAmount: u64,
        quoteAmount: u64,
        feePpm: u32,
        baseName: crate::Name,
        quoteName: crate::Name,
    ) -> u32 {
        done(rules::create_market(
            &mut OnChain::new(),
            base,
            quote,
            baseAmount,
            quoteAmount,
            feePpm,
            (baseName, quoteName),
        ))
    }

    /// Rule 4. Enters the pool with one token or both, in any proportion.
    #[action]
    fn enterPool(market: u32, base: u64, quote: u64, atLeast: u64) -> Outcome<EnterResult> {
        let did = covered(market, |w| {
            rules::enter_pool(w, market, base, quote, atLeast)
        });
        said(did, |out, _| entered(out))
    }

    /// Rule 4b, A READ. What of the market's other token goes with
    /// `amount` of `token` (its base or its quote) in the pool's own
    /// proportion: the least amount with which `amount` is not in excess,
    /// `ceil(amount * other row / token row)` on the pool's rows, fee pot
    /// included. `enterPool` with the two, in the market's order, converts
    /// nothing. No row is written; no transfer and no event is sent.
    #[action]
    fn inProportion(market: u32, token: u32, amount: u64) -> u64 {
        done(rules::in_proportion(
            &mut OnChain::new(),
            market,
            token,
            amount,
        ))
    }

    /// Rule 4c. Enters the pool with `amount` of `token` (the market's
    /// base or its quote) and exactly what goes with it of the other token
    /// in the pool's own proportion, rule 4b's figure taken by this action
    /// itself: `ceil(amount * other row / token row)` on the pool's rows,
    /// fee pot included. Refused `too much` where that is over `atMost`
    /// (equal is accepted). The two amounts are entered as rule 4 enters
    /// them, from the sender's spot rows; nothing is ever sold: `sold` and
    /// `bought` are `{0, 0}`, `fee` and `levels` 0. `paidIn` is what left
    /// the sender's rows, at most the two amounts (shares are whole);
    /// `returned` is `{0, 0}`: nothing beyond `paidIn` was taken.
    #[action]
    fn enterInProportion(
        market: u32,
        token: u32,
        amount: u64,
        atMost: u64,
    ) -> Outcome<EnterResult> {
        let after =
            |w: &mut Trial<OnChain>| rules::enter_in_proportion(w, market, token, amount, atMost);
        said(covered(market, after), |out, _| entered(out))
    }

    /// Rule 5. Sells `shares` of the pool, paid at once.
    #[action]
    fn exitPool(market: u32, shares: u64, atLeast: Pair) -> Outcome<()> {
        let at_least = (atLeast.base, atLeast.quote);
        let did = covered(market, |w| rules::exit_pool(w, market, shares, at_least));
        said(did, |_, _| ())
    }

    /// Rule 6. A limit order: it takes what its limit allows, and what is
    /// left rests at the limit rounded back onto the grid.
    #[action]
    fn placeLimit(order: OrderInput) -> Outcome<PlaceResult> {
        let o = OrderIn {
            market: order.market,
            mode: order.mode,
            side: order.side,
            amount: order.amount,
            limit: ratio(order.limit),
            kind: order.kind,
        };
        let did = own(|w| crate::cover::place_limit(w, &o));
        said(did, |out, covers| PlaceResult {
            order: out.order,
            base: out.base,
            quote: out.quote,
            fee: out.fee,
            restsAt: out.rests_at.map(|p| Price { m: p.m, x: p.x }),
            rested: out.rested,
            returned: out.returned,
            borrowed: out.borrowed,
            repaid: out.repaid,
            covers,
        })
    }

    /// Rule 7. Owner only.
    #[action]
    fn cancel(order: u64) -> Outcome<()> {
        let did = own(|w| crate::cover::settled(w, order, false));
        said(did, |(), _| ())
    }

    /// Rule 7b. The first 64 of the sender's orders of the market by id are
    /// examined (the index owner, market, order id: 64 entries and one more,
    /// no further), and of them at most 32 are cancelled, lowest id first.
    /// Answers how many, and whether an order of the sender's in the market
    /// lies beyond the last one judged. `nothing done` only when that is
    /// false too.
    #[action]
    fn cancelAll(market: u32) -> Outcome<CancelAllResult> {
        let did = covered(market, |w| rules::cancel_all(w, market));
        said(did, |out, _| CancelAllResult {
            cancelled: out.cancelled,
            more: out.more,
        })
    }

    /// Rule 8. Owner only. (Never a collection only: a claim is paid as far
    /// as the row the orders are paid from reaches, and keeps what it
    /// collected.)
    #[action]
    fn claim(order: u64) {
        own(|w| crate::cover::settled(w, order, true));
    }

    /// Rule 9. Trades `amount` of base now (side 0: buys it, 1: sells
    /// it), not beyond `worstPrice` and over at most the level limit.
    #[action]
    fn take(
        market: u32,
        mode: u8,
        side: u8,
        amount: u64,
        worstPrice: Ratio,
        atLeast: u64,
    ) -> Outcome<TakeResult> {
        let worst = ratio(worstPrice);
        let did = own(|w| crate::cover::take(w, market, mode, side, amount, worst, atLeast));
        said(did, |o, covers| TakeResult {
            base: o.base,
            quote: o.quote,
            fee: o.fee,
            levels: o.levels,
            stopped: o.stopped,
            surcharge: o.surcharge,
            borrowed: o.borrowed,
            repaid: o.repaid,
            covers,
        })
    }

    /// Rule 11. Only `ex` itself.
    #[action]
    fn setMaxLevels(n: u32) {
        done(rules::set_max_levels(&mut OnChain::new(), n))
    }

    /// Rule 11b: the least take, in atoms. Only `ex` itself.
    #[action]
    fn setMinTake(n: u64) {
        done(rules::set_min_take(&mut OnChain::new(), n))
    }

    /// Rule 19. Anybody: the market's clock step and nothing else.
    #[action]
    fn poke(market: u32) -> Outcome<()> {
        said(covered(market, |w| crate::two::poke(w, market)), |_, _| ())
    }

    /// Rule 20. Only `ex` itself. `bits`: the parts that are open from now
    /// on, the whole value. Refused `not built` for a part this build does
    /// not have, `missing part` where a part that is never closed again
    /// would be.
    #[action]
    fn setOpen(bits: u32) {
        done(crate::two::set_open(&mut OnChain::new(), bits))
    }

    /// Rule 21. Only `ex` itself. A market's figures, after its clock step
    /// with the old ones; market 0: the defaults a new market takes.
    #[action]
    fn setParams(market: u32, params: MarginParams) -> Outcome<()> {
        let did = covered(market, |w| crate::two::set_params(w, market, params));
        said(did, |_, _| ())
    }

    /// Rule 12, margin part 2: `amount` of one of the market's two tokens
    /// from the sender's spot row into its margin row of the market. If
    /// the token is the one it owes, it pays back. (Never a collection
    /// only: done, or refused.)
    #[action]
    fn toMargin(market: u32, token: u32, amount: u64) {
        moved(crate::margin::Move::ToMargin, market, token, amount)
    }

    /// From the sender's margin row of the market to its spot row; refused
    /// `collateral in use` where what is left would not back what it owes.
    /// (To the sender's own balance there is no action: from the spot row
    /// its own transfer takes the funds out.) Never a collection only:
    /// done, or refused.
    #[action]
    fn toSpot(market: u32, token: u32, amount: u64) {
        moved(crate::margin::Move::ToSpot, market, token, amount)
    }
}
