//! `ex`: the exchange, stage 1 (`mocks/trade/build/actions.md`). A market
//! is one constant-product pool and one limit book on a 10-bit price grid;
//! the orders of a price are pooled and filled in proportion.
//!
//! STAGE 2 (`mocks/trade/build2/actions-2.md`), the sub-stages this build
//! has ([`params::part::BUILT`]): 2a, the margin account, 2b, the clock
//! and the band, 2c, borrowing with its interest and repayment, 2d, the
//! cover step and K1, 2e, lend orders (all of it but rule 17,
//! `moveLendOrder`), and 2f, the exit queue. Each is behind its bit of
//! rule 20.
//!
//! - [`math`]: the numbers, exact, with every rounding direction.
//! - [`debt`]: the figures of what is owed (interest, the rate, a debt
//!   share's worth, the line, the weakest index's key), pure.
//! - [`params`]: stage 2's numbers (`MarginParams`) and the parts of rule 20.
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
//! Stage 2 adds a person's margin account of a market, MARGIN `{ex, person,
//! 17, market}`, a row per token of the pair; and QUEUE `{ex, ex, 21,
//! market}` of a market's share token: the shares waiting to leave the pool
//! and those retired and not yet burnt (I5').
#![allow(non_snake_case)]

pub mod chain;
pub mod debt;
pub mod index;
pub mod math;
pub mod params;
pub mod rules;
pub use params::MarginParams;
#[cfg(test)]
#[path = "../../tests/src/mod.rs"]
mod tests;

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
///
/// Stage 2 (rule 9) added the last four at the end: what a margin take
/// borrowed and repaid, the cover steps the action ran first, and why it
/// ended with base left: 0 it did not, or the limit did; 1 the level limit;
/// 2 a lend level the weakest position needs (K2); 3 the band (9b).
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
    pub fee: u64,
    pub levels: u32,
    pub borrowed: u64,
    pub repaid: u64,
    pub covers: u32,
    pub stopped: u8,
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
    // Stage 2 (`actions-2.md` section 5). 15 is never sent: the service
    // books no loss (K6 is not built; 19 says what it met).
    pub const DEBT_CHANGED: u8 = 7;
    pub const CLOCK_CHANGED: u8 = 8;
    pub const LEND_CHANGED: u8 = 9;
    pub const POSITION_CHANGED: u8 = 10;
    pub const LEND_ORDER_CHANGED: u8 = 11;
    pub const QUEUE_CHANGED: u8 = 12;
    pub const COVERED: u8 = 13;
    pub const EXIT_CHANGED: u8 = 14;
    pub const PARAMS_CHANGED: u8 = 16;
    pub const OPEN_CHANGED: u8 = 17;
    pub const COVERS_FIRST: u8 = 18;
    pub const COVER_SHORT: u8 = 19;

    /// 7: what is owed of one token of a market, once per token whose
    /// figures or whose weakest position changed. `earnM = 0`: nobody
    /// earns (2e). `weakC`, `weakS`: the collateral and the debt shares of
    /// the weakest position owing the token; both 0: none. `due` (the
    /// last field, 19 Dec): `DUE[t]`, what the pool owes accounts on
    /// their position rows (rule 24). No account.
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
    pub struct DebtChanged {
        pub market: u32,
        pub token: u32,
        pub debt: u64,
        pub shares: u128,
        pub ratePpm: u32,
        pub stepped: u32,
        pub noticeUntil: u32,
        pub acc: u128,
        pub lendIn: u64,
        pub owed: u64,
        pub earnM: u32,
        pub earnX: i8,
        pub weakC: u64,
        pub weakS: u128,
        pub time: u32,
        pub due: u64,
    }

    /// 9: the lend figures of one generation of a level, once per
    /// generation whose figures changed: `SL`, the shares of its lendable
    /// orders; `SN`, of those, the shares under notice; `gacc`, interest
    /// per lendable share (Q64); `snapA`. A generation that closed or
    /// lost its last order of kind LEND: `SL` and `SN` 0, the other two
    /// as they last were. No account.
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
    pub struct LendChanged {
        pub market: u32,
        pub side: u8,
        pub m: u16,
        pub x: i8,
        pub generation: u32,
        pub SL: u128,
        pub SN: u128,
        pub gacc: u128,
        pub snapA: u128,
    }

    /// 11, to the account only: the lend figures of one of its orders of
    /// kind LEND. `sl`: its lendable shares (0: not lendable, or gone);
    /// `noticeEnds`: its notice's end, fixed when the notice was given
    /// (0: none).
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
    pub struct LendOrderChanged {
        pub account: AccountNumber,
        pub order: u64,
        pub sl: u128,
        pub gacc0: u128,
        pub ifix: u64,
        pub itaken: u64,
        pub noticeEnds: u32,
    }

    /// 13: one cover step: the collateral sold, what it raised of the
    /// token owed, the penalty. No account. Its trade follows as a 3.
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
    pub struct Covered {
        pub market: u32,
        pub token: u32,
        pub sold: u64,
        pub raised: u64,
        pub penalty: u64,
        pub time: u32,
    }

    /// 18, to the account only: what the sender asked to take out was NOT
    /// moved, because somebody is still outside after this action's cover
    /// steps (K1a); the covers stand. `action`: 1 `toSpot`, 2
    /// `withdrawMargin` (`token`, `amount`: what was asked); 3 `cancel`
    /// of a lend order, 4 `cancelAll` (one event per lend order that
    /// stayed), 5 `endNotice` (`order`: the lend order that stayed; for
    /// these also where the covers its leaving causes did not fit the
    /// action's cover steps).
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
    pub struct CoversFirst {
        pub account: AccountNumber,
        pub market: u32,
        pub action: u8,
        pub token: u32,
        pub amount: u64,
        pub order: u64,
    }

    /// 19: K1 met a position it cannot cover in full and left it outside;
    /// nothing of it was sold. `short`: what the sale of all its
    /// collateral would leave unpaid (0: only the penalty could not be
    /// paid in full). No account.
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
    pub struct CoverShort {
        pub market: u32,
        pub token: u32,
        pub short: u64,
        pub time: u32,
    }

    /// 8: a market's clock step advanced its clock (C1, C2), or a cover
    /// step carried its average or moved K1's turn. `slow`: log2 of the
    /// reference price, Q48. `coverTurn`: the place of the token K1 looks
    /// at first (1 quote, 0 base).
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
    pub struct ClockChanged {
        pub market: u32,
        pub slow: i64,
        pub time: u32,
        pub coverTurn: u8,
    }

    /// 10, to the account only: its margin account of a market as `ex`
    /// counts it. `dueBase`, `dueQuote` (the last two fields, 19 Dec):
    /// what the pool owes the account and could not pay when it fell
    /// due (rule 24). All zero: no row.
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
    pub struct PositionChanged {
        pub account: AccountNumber,
        pub market: u32,
        pub heldBase: u64,
        pub heldQuote: u64,
        pub sharesBase: u128,
        pub sharesQuote: u128,
        pub lendOrders: u16,
        pub dueBase: u64,
        pub dueQuote: u64,
    }

    /// 16: a market's parameters (market 0: the defaults new markets start with).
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
    pub struct ParamsChanged {
        pub market: u32,
        pub params: crate::MarginParams,
    }

    /// 17: rule 20. `built`: the parts this build has.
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
    pub struct OpenChanged {
        pub open: u32,
        pub built: u32,
        pub borrowSince: u32,
    }

    /// 12: one generation of a market's exit queue (rule 18), with the
    /// market's `retired` and `paidAt`. `QR`: shares waiting; `QS`: stake
    /// units; `acc*`: put aside per stake unit, in 2^-160 of an atom;
    /// `open`: `QR > 0`. `QR = 0`, `QS = 0`: the generation is gone.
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
    pub struct QueueChanged {
        pub market: u32,
        pub generation: u32,
        pub QR: u64,
        pub QS: u128,
        pub accBase: psio::pssz::Uint256,
        pub accQuote: psio::pssz::Uint256,
        pub retired: u64,
        pub paidAt: u32,
        pub open: bool,
    }

    /// 14, to the account only: its request to leave a market's pool.
    /// `stake = 0` and nothing owed: the row is gone.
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
    pub struct ExitChanged {
        pub account: AccountNumber,
        pub market: u32,
        pub generation: u32,
        pub stake: u128,
        pub acc0Base: psio::pssz::Uint256,
        pub acc0Quote: psio::pssz::Uint256,
        pub takenBase: u64,
        pub takenQuote: u64,
        pub owedBase: u64,
        pub owedQuote: u64,
        pub sharesIn: u64,
        pub burnt: u64,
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
        pub acc0: u128,
        pub taken: u64,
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
        /// The base token's precision, read once at creation (N5, N6).
        pub bp: u8,
        pub fee_ppm: u32,
        pub share_token: u32,
        /// The two tokens, the lower number first: the pair's key.
        pub lo: u32,
        pub hi: u32,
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
        /// 0 standard, 1 post only, 2 LEND (2e: its lend figures are in
        /// [`LendOrderRow`]).
        pub kind: u8,
        pub rank: u32,
        pub g: u32,
        pub s: u128,
        pub acc0: u128,
        pub taken: u64,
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

    // STAGE 2. Every row of stage 2 is in a table of its own: no table of
    // stage 1 gains a field or an index, so a stage 1 chain upgrades as it
    // is (the package's check refuses any change of an index, and any field
    // that is not optional and last).

    /// The service's one row of stage 2: the parts that are open (rule
    /// 20), when BORROW was last opened (0: never), and the parameters a
    /// new market starts with (rule 21 with market 0). Not there: nothing
    /// is open and the defaults are `MarginParams::DEFAULTS`.
    #[table(name = "Config2Table", index = 9)]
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
    pub struct Config2Row {
        pub open: u32,
        pub borrow_since: u32,
        pub defaults: crate::MarginParams,
    }
    impl Config2Row {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A market's parameters (P): written at `createMarket` and by rule 21.
    /// A market made before stage 2 has none until its first clock step.
    #[table(name = "ParamsTable", index = 10)]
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
    pub struct ParamsRow {
        #[primary_key]
        pub market: u32,
        pub params: crate::MarginParams,
    }

    /// A market's clock (C1, C2): the time of its last clock step and the
    /// average `slow`, log2 of the reference price in Q48. Written once
    /// per block time, by the first action that names the market; and by
    /// a cover step, which carries the average (K4) and moves K1'S TURN:
    /// `cover_turn`, the place of the token whose weakest position the
    /// next cover step looks at first (1 quote, at first; 0 base).
    #[table(name = "ClockTable", index = 11)]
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
    pub struct ClockRow {
        #[primary_key]
        pub market: u32,
        pub time: u32,
        pub slow: i64,
        pub cover_turn: u8,
    }

    /// A POSITION: a person's margin account of a market as `ex` has
    /// counted it (M1). `held_*`: of the two MARGIN rows (I9: a row holds
    /// at least this). `ds_*`: debt shares; `lend_orders`: the account's
    /// lendable orders in the market (both 0 in a build without 2c, 2e).
    /// `due_*` (19 Dec, rule 24 and I19): DUE FROM THE POOL, what the
    /// POOL row owes the account and could not pay when it fell due (the
    /// interest of a lend order that left, a cover step's excess). It is
    /// neither collateral nor set against a debt: no line, no test and no
    /// repayment reads it; only `claimDue` lowers it, whole. A position
    /// that is all zero has no row, so a row that holds nothing but such
    /// a figure STAYS. The key is the one index: one person's position of
    /// a market, and one person's positions.
    #[table(name = "PositionTable", index = 12)]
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
        pub held_base: u64,
        pub held_quote: u64,
        pub ds_base: u128,
        pub ds_quote: u128,
        pub lend_orders: u16,
        pub due_base: u64,
        pub due_quote: u64,
    }
    impl PositionRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.account, self.market)
        }
        /// THE WEAKEST INDEX (`actions-2.md` section 2): the positions of a
        /// market by the token they owe (0 base, 1 quote; 2: nothing owed)
        /// and then by the collateral a debt share (`debt::rkey`), the
        /// account number last. `weakest(t)` is the first entry of
        /// `(market, t)`: one read, no scan. A tie between equally weak
        /// positions is broken by the ACCOUNT NUMBER, the order of this key.
        /// (A key worked out from the row: the schema says nothing of what
        /// it is made of.)
        #[computed_key]
        #[secondary_key(1)]
        fn by_weak(&self) -> (u32, u8, u128, AccountNumber) {
            let (t, key) = crate::debt::weak_key(
                [self.held_base, self.held_quote],
                [self.ds_base, self.ds_quote],
            );
            (self.market, t, key, self.account)
        }
    }

    /// WHAT IS OWED OF ONE TOKEN of a market (`actions-2.md` section 2),
    /// `t` its place in the pair (0 base, 1 quote): `sd`, the debt in
    /// atoms; `ds`, the debt shares of all positions; `icarry`, what C4's
    /// division left; `rate`, ppm a year, and `stepped`, the time of its
    /// last step (C3). The four figures of lend orders (`notice_until`,
    /// `owed`, `a`, `lin`, `earn_edge`) are 2e's: 0 in a build without it,
    /// and in the row so that event 7 and the row have one shape.
    /// `due` (19 Dec, I19): `DUE[t]`, the sum of the positions' figures
    /// of this token; the POOL row holds it beside the rest (I1').
    /// (`EXITDUE` is the queue row's; `LOST` is not kept: the service
    /// books no loss.) A market made before this build has no rows until
    /// its first clock step.
    #[table(name = "DebtTable", index = 16)]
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
        pub t: u8,
        pub sd: u64,
        pub ds: u128,
        pub icarry: u64,
        pub rate: u32,
        pub stepped: u32,
        pub notice_until: u32,
        pub owed: u64,
        pub a: u128,
        pub lin: u64,
        pub earn_edge: u32,
        pub due: u64,
    }
    impl DebtRow {
        #[primary_key]
        fn pk(&self) -> (u32, u8) {
            (self.market, self.t)
        }
    }

    /// THE EXIT QUEUE of a market (rule 18): `qg`, the number of its
    /// newest generation (0: there never was one); `retired`, the shares
    /// slices took out of `T` that are not yet burnt; `paid_at` and
    /// `qcarry`, the time of the last slice of a clock step and the part
    /// of a share it did not pay; `rows`, the market's EXIT rows;
    /// `due_*`, EXITDUE (I1': what the pool's row holds for leavers);
    /// `live`, the numbers of the generations with shares waiting, oldest
    /// first, at most `exit_generations_max`: the slice reads exactly
    /// those generations by their key and no query looks for them. A
    /// market nobody ever asked to leave has no row.
    #[table(name = "QueueTable", index = 13)]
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
    pub struct QueueRow {
        #[primary_key]
        pub market: u32,
        pub qg: u32,
        pub retired: u64,
        pub paid_at: u32,
        pub qcarry: u64,
        pub rows: u32,
        pub due_base: u64,
        pub due_quote: u64,
        pub live: Vec<u32>,
    }

    /// One generation of a market's exit queue, kept while it has an EXIT
    /// row. `qr`: shares waiting (`QR`); `qs`: stake units, the sum of its
    /// rows' stakes (`QS`, under 2^112); `acc_*`: put aside per stake
    /// unit, in 2^-160 of an atom (`qacc`); `rem_*`: what was put aside
    /// and `acc` does not state, in 2^-160 of an atom (`qrem`); `n`: its
    /// EXIT rows; `due_*`: what its slices put aside and its rows have
    /// not been paid. The key is the one index: a generation, and a
    /// market's generations in the order of their numbers.
    #[table(name = "QGenTable", index = 14)]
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
    pub struct QGenRow {
        pub market: u32,
        pub g: u32,
        pub qr: u64,
        pub qs: u128,
        pub acc_base: psio::pssz::Uint256,
        pub acc_quote: psio::pssz::Uint256,
        pub rem_base: psio::pssz::Uint256,
        pub rem_quote: psio::pssz::Uint256,
        pub n: u32,
        pub due_base: u64,
        pub due_quote: u64,
    }
    impl QGenRow {
        #[primary_key]
        fn pk(&self) -> (u32, u32) {
            (self.market, self.g)
        }
    }

    /// An EXIT: a person's request to leave a market's pool (rule 18).
    /// `g`: its generation; `stake`: its stake units there; `acc0_*`: the
    /// generation's `acc` when its earnings were last written down;
    /// `taken_*`: paid of what it earned since; `owed_*`: earned before
    /// and not yet paid; `shares_in`: the shares it put in and did not
    /// get back; `burnt`: those of them burnt. The key is the one index:
    /// one person's exit of a market, and one person's exits.
    #[table(name = "ExitTable", index = 15)]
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
    pub struct ExitRow {
        pub account: AccountNumber,
        pub market: u32,
        pub g: u32,
        pub stake: u128,
        pub acc0_base: psio::pssz::Uint256,
        pub acc0_quote: psio::pssz::Uint256,
        pub taken_base: u64,
        pub taken_quote: u64,
        pub owed_base: u64,
        pub owed_quote: u64,
        pub shares_in: u64,
        pub burnt: u64,
    }
    impl ExitRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.account, self.market)
        }
    }

    /// THE LEND FIGURES OF ONE GENERATION of a level (2e; `actions-2.md`
    /// section 2, L1, W): `sl`, the shares of its lendable orders; `sn`,
    /// of those, the shares under notice (they count whole in W and earn
    /// nothing); `gacc`, interest per lendable share (Q64); `snap_a`, `A`
    /// when it was last settled; `n`, how many orders of kind LEND the
    /// generation still has, lendable or not: the row goes with the last.
    /// A generation that closed has `sl = sn = 0` and keeps `gacc` for
    /// the orders left in it. A row of its own: stage 1's generation
    /// gains no field.
    #[table(name = "LendGenTable", index = 17)]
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
    pub struct LendGenRow {
        pub market: u32,
        pub side: u8,
        pub rank: u32,
        pub g: u32,
        pub sl: u128,
        pub sn: u128,
        pub gacc: u128,
        pub snap_a: u128,
        pub n: u32,
    }
    impl LendGenRow {
        #[primary_key]
        fn pk(&self) -> (u32, u8, u32, u32) {
            (self.market, self.side, self.rank, self.g)
        }
        /// THE LEND INDEX (`actions-2.md` section 2): the generations of
        /// a side with `SL > 0` (1; the others 0), in price order. Only an
        /// OPEN generation has `SL > 0`, and a level has one open
        /// generation, so the entries under 1 are the levels W walks, C6
        /// passes and L2 reads: a bounded range read, never a scan. The
        /// key changes only when a generation gains its first or loses
        /// its last lendable share. (A key worked out from the row.)
        #[computed_key]
        #[secondary_key(1)]
        fn by_lendable(&self) -> (u32, u8, u8, u32, u32) {
            (
                self.market,
                self.side,
                (self.sl > 0) as u8,
                self.rank,
                self.g,
            )
        }
    }

    /// THE LEND FIGURES OF ONE ORDER of kind LEND (2e; L1, rule 16): `sl`,
    /// its lendable shares (its `s`, or 0 once it stopped being lendable);
    /// `gacc0`, its generation's `gacc` when it joined or was last fixed;
    /// `ifix`, interest fixed when it gave notice; `itaken`, interest
    /// paid; `notice_ends`, its notice's end, fixed when the notice was
    /// given (0: none). The order itself is stage 1's row; this row goes
    /// with it.
    #[table(name = "LendOrderTable", index = 18)]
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
    pub struct LendOrderRow {
        #[primary_key]
        pub id: u64,
        pub sl: u128,
        pub gacc0: u128,
        pub ifix: u64,
        pub itaken: u64,
        pub notice_ends: u32,
    }
}

#[psibase::service(name = "ex", tables = "tables")]
pub mod service {
    use crate::chain::OnChain;
    use crate::math;
    use crate::rules::{self, two, OrderIn, R};
    use crate::{
        CancelAllResult, EnterResult, MarginParams, OrderInput, Pair, PlaceResult, Price, Ratio,
        TakeResult,
    };
    use psibase::*;

    fn done<T>(r: R<T>) -> T {
        match r {
            Ok(v) => v,
            Err(why) => abort_message(why),
        }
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

    fn taken(o: rules::TakeOut) -> TakeResult {
        TakeResult {
            base: o.base,
            quote: o.quote,
            fee: o.fee,
            levels: o.levels,
            borrowed: o.borrowed,
            repaid: o.repaid,
            covers: o.covers,
            stopped: o.stopped,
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
    #[action]
    fn createMarket(base: u32, quote: u32, baseAmount: u64, quoteAmount: u64, feePpm: u32) -> u32 {
        done(rules::create_market(
            &mut OnChain::new(),
            base,
            quote,
            baseAmount,
            quoteAmount,
            feePpm,
        ))
    }

    /// Rule 4. Enters the pool with one token or both, in any proportion.
    ///
    /// Stage 2: the action first makes the market's clock step and its
    /// covers (K1: at most `coversPerAction` steps with the clock's, the
    /// sender's own position like any other, the reward to the sender),
    /// whatever the two amounts; whether the entry converts is read from
    /// the rows they leave. So two amounts that matched `inProportion`
    /// may convert a little after a cover moved the pool. A conversion
    /// makes no second K1; while somebody is still outside it makes no
    /// leg: the entry is given the shares its two amounts pay for and the
    /// rest is `returned`.
    #[action]
    fn enterPool(market: u32, base: u64, quote: u64, atLeast: u64) -> EnterResult {
        entered(done(rules::enter_pool(
            &mut OnChain::new(),
            market,
            base,
            quote,
            atLeast,
        )))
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
    ///
    /// Stage 2: after `no market`, `not this market's token` and `zero
    /// amount`, the action first makes the market's clock step and its
    /// covers (K1: at most `coversPerAction` steps with the clock's, the
    /// sender's own position like any other), and takes the figure from
    /// the rows they leave. A cover step says itself (event 13 and its own
    /// event 3), its transfers come first and its reward is the sender's;
    /// `sold`, `bought`, `fee` and `levels` are 0 whatever the covers
    /// traded. The figure can therefore be over what `inProportion`
    /// answered before: `atMost` is a budget, and on `too much` nothing
    /// happened. After the minting the new shares net against the exit
    /// queue as `enterPool`'s do (4n).
    #[action]
    fn enterInProportion(market: u32, token: u32, amount: u64, atMost: u64) -> EnterResult {
        entered(done(rules::enter_in_proportion(
            &mut OnChain::new(),
            market,
            token,
            amount,
            atMost,
        )))
    }

    /// Rule 5. Sells `shares` of the pool, paid at once. While the part
    /// QUEUE is open, rule 18 in its place: the shares join the market's
    /// exit queue, nothing is paid yet, and `atLeast` is not read.
    #[action]
    fn exitPool(market: u32, shares: u64, atLeast: Pair) {
        done(rules::exit_pool(
            &mut OnChain::new(),
            market,
            shares,
            (atLeast.base, atLeast.quote),
        ));
    }

    /// Rule 6. A limit order: it takes what its limit allows, and what is
    /// left rests at the limit rounded back onto the grid.
    #[action]
    fn placeLimit(order: OrderInput) -> PlaceResult {
        let o = OrderIn {
            market: order.market,
            mode: order.mode,
            side: order.side,
            amount: order.amount,
            limit: ratio(order.limit),
            kind: order.kind,
        };
        let out = done(rules::place_limit(&mut OnChain::new(), &o));
        PlaceResult {
            order: out.order,
            base: out.base,
            quote: out.quote,
            fee: out.fee,
            restsAt: out.rests_at.map(|p| Price { m: p.m, x: p.x }),
            rested: out.rested,
            returned: out.returned,
        }
    }

    /// Rule 7. Owner only. 7L: an order of kind LEND leaves only when it
    /// is free (L2) and after the covers its leaving causes; it is paid
    /// its interest with what stage 1 pays.
    #[action]
    fn cancel(order: u64) {
        done(rules::cancel_or_claim(&mut OnChain::new(), order, false))
    }

    /// Rule 7b. The sender's orders of the market, lowest id first: it
    /// examines the first 64 and reads no further, and cancels at most
    /// 32; answers how many, and whether an order lies beyond the last
    /// one it judged (`{0, true}` is an accepted answer: none of the 64
    /// can leave now, and the orders behind them are reached with
    /// `cancel(order)`; `nothing done` only when `more` is false too). 7L:
    /// a lend order that is not free is passed over; one that somebody
    /// outside may need stays (event 18); the clock step and K1 are made
    /// when an order of kind LEND is among the 64.
    #[action]
    fn cancelAll(market: u32) -> CancelAllResult {
        let out = done(rules::cancel_all(&mut OnChain::new(), market));
        CancelAllResult {
            cancelled: out.cancelled,
            more: out.more,
        }
    }

    /// Rule 8. Owner only. 7L: an order of kind LEND is paid its
    /// interest too.
    #[action]
    fn claim(order: u64) {
        done(rules::cancel_or_claim(&mut OnChain::new(), order, true))
    }

    /// Rule 9. Trades `amount` of base now (side 0: buys it, 1: sells
    /// it), not beyond `worstPrice` and over at most the level limit.
    /// `mode`: 0 from and into the spot row; any other (9m), from and into
    /// the sender's margin account of the market.
    #[action]
    fn take(
        market: u32,
        mode: u8,
        side: u8,
        amount: u64,
        worstPrice: Ratio,
        atLeast: u64,
    ) -> TakeResult {
        taken(done(rules::take(
            &mut OnChain::new(),
            market,
            mode,
            side,
            amount,
            ratio(worstPrice),
            atLeast,
        )))
    }

    /// Rule 11. Only `ex` itself.
    #[action]
    fn setMaxLevels(n: u32) {
        done(rules::set_max_levels(&mut OnChain::new(), n))
    }

    /// Rule 12. The sender's spot row to its margin account of the market.
    #[action]
    fn toMargin(market: u32, token: u32, amount: u64) {
        done(two::moves(
            &mut OnChain::new(),
            two::Move::ToMargin,
            market,
            token,
            amount,
        ))
    }

    /// Rule 12. The sender's margin account of the market back to its spot row.
    #[action]
    fn toSpot(market: u32, token: u32, amount: u64) {
        done(two::moves(
            &mut OnChain::new(),
            two::Move::ToSpot,
            market,
            token,
            amount,
        ))
    }

    /// Rule 12. The sender's margin account of the market to its own
    /// balance in the token service (which may refuse it).
    #[action]
    fn withdrawMargin(market: u32, token: u32, amount: u64) {
        done(two::moves(
            &mut OnChain::new(),
            two::Move::Withdraw,
            market,
            token,
            amount,
        ))
    }

    /// Rule 22. Opens the sender's margin row of the market for one of its
    /// two tokens, empty; a deposit is the sender's own transfer into it.
    #[action]
    fn openMargin(market: u32, token: u32) {
        done(two::open_margin(&mut OnChain::new(), market, token))
    }

    /// Rule 23. Counts what the sender's two margin rows of the market
    /// hold (M1), so that a deposit `ex` did not make is in the position.
    #[action]
    fn credit(market: u32) {
        done(two::credit(&mut OnChain::new(), market))
    }

    /// Rule 19. Anybody: the market's clock step and nothing else.
    #[action]
    fn poke(market: u32) {
        done(two::poke(&mut OnChain::new(), market))
    }

    /// Rule 20. Only `ex`. `bits`: the parts that are open from now on.
    #[action]
    fn setOpen(bits: u32) {
        done(two::set_open(&mut OnChain::new(), bits))
    }

    /// Rule 21. Only `ex`. A market's parameters; market 0: the defaults
    /// a new market starts with.
    #[action]
    fn setParams(market: u32, params: MarginParams) {
        done(two::set_params(&mut OnChain::new(), market, params))
    }

    /// Rule 15: sub-stage 2d. The shape exists; with nothing owed by
    /// anybody in this build it answers `nothing owed`.
    #[action]
    fn payBack(market: u32, amount: u64, worstPrice: Ratio) -> TakeResult {
        taken(done(two::pay_back(
            &mut OnChain::new(),
            market,
            amount,
            ratio(worstPrice),
        )))
    }

    /// Rule 14: sub-stage 2d. The shape exists; its part is not open.
    #[action]
    fn cover(market: u32, max: u32) -> u32 {
        done(two::cover(&mut OnChain::new(), market, max))
    }

    /// Rule 16. The owner of a lendable order that may not leave now
    /// (L2) gives notice: from here it earns nothing, it counts whole
    /// until it has left, and its end is fixed: now and `notice_secs`.
    #[action]
    fn giveNotice(order: u64) {
        done(rules::lend::give_notice(&mut OnChain::new(), order))
    }

    /// Rule 16b. Anybody, at or after the end of an order's notice: the
    /// order stops being lendable (it rests on as an ordinary order),
    /// after the covers its leaving causes. Where they do not fit the
    /// action, nothing of the order moves and event 18 says so.
    #[action]
    fn endNotice(order: u64) {
        done(rules::lend::end_notice(&mut OnChain::new(), order))
    }

    /// Rule 18b. Pays the sender what its request to leave has earned and
    /// burns its retired shares; the request goes when nothing of it waits.
    #[action]
    fn claimExit(market: u32) {
        done(rules::queue::claim_exit(&mut OnChain::new(), market, false))
    }

    /// Rule 18c. 18b's payment, and the shares still waiting come back.
    #[action]
    fn cancelExit(market: u32) {
        done(rules::queue::claim_exit(&mut OnChain::new(), market, true))
    }

    /// Rule 24. Anybody, for itself; no bit of `open` closes it. Pays
    /// the sender what the pool owes it on its position row of the
    /// market (the interest of its lend orders that left, a cover step's
    /// excess: what the POOL row could not pay when it fell due), each
    /// token WHOLE or not at all: `nothing to claim` when nothing is
    /// due, `pool is lent out` when the row holds neither figure.
    #[action]
    fn claimDue(market: u32) {
        done(two::claim_due(&mut OnChain::new(), market))
    }
}
