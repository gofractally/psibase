//! Margin, part 2: positions on the tested ladder, interest by the second,
//! the rate. THE DECLARED SHAPES (CONTRACT-NOTES.md, "MARGIN PART 2: THE
//! DECLARED SHAPES"): the rows, the events, the parameters, what the answers
//! of `take` and `placeLimit` gain, and the refusal texts. The service and
//! the page are built from this file's types and that section's words.
//!
//! No action is added. A loan is made by a margin `take` or `placeLimit`
//! that hands over more than the margin row holds, and paid back by the
//! opposite trade or by a move of the token owed into the margin row.
//!
//! The tested model ("T") is `exchange-model/.../margin-model/src` at
//! 43d171db86 under `Params::r4()`. Where a name of T's is given, the figure
//! is T's to the atom.

/// The bit of `Config.open` and `Config.built` (rule 20) this part is behind:
/// 1, `params::bit::MARGIN`. Closed, everything of margin answers stage 1's
/// `margin not open`. It needs the bit 2 (the clock and the protections:
/// the tested margin was tested with them) and is never cleared once set.
pub const BIT: u32 = crate::params::bit::MARGIN;

/// What an order's row and event 4 say in `kind` for an order placed from
/// margin: the `kind` of `placeLimit` (0, 1) plus this. `placeLimit` itself
/// still takes `mode` 1 and `kind` 0 or 1.
pub const KIND_MARGIN: u8 = 2;

// ----- the ladder (T: `tick_table(1, 100, 700)`, `ratio_stride` 2) --------

/// The ladder's base is `1 + LADDER_NUM / LADDER_DEN`; step `i` is base^i as
/// an integer over 2^48, by T's recurrence from step 0 = 2^48 (upward
/// `p + floor(p * num / den)`, downward `floor(p * den / (den + num))`).
pub const LADDER_NUM: u64 = 1;
pub const LADDER_DEN: u64 = 100;
/// Steps run from `-LADDER_TICKS` to `+LADDER_TICKS`.
pub const LADDER_TICKS: i32 = 700;
/// A position is filed on every `LADDER_STRIDE`-th step only (about 2% apart).
pub const LADDER_STRIDE: i32 = 2;
/// A debt unit is 2^-16 of an atom when the first loan of a token is made.
pub const UNIT: u128 = 1 << 16;
/// Debt and interest are kept in atoms times 2^32.
pub const FP: u32 = 32;

// ----- the parameters --------------------------------------------------------

/// What this part appends to `MarginParams`, AFTER part 1's two
/// (`surchargeCapPpm`, `deviationFloorPpm`), in this order. Every field is a
/// u32, as the rest of `MarginParams`. Event 16 carries them in this order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PositionParams {
    /// THE 1.25 (the owner, 20 Dec): in the opening test and after anything
    /// leaves the margin row, the step's collateral is counted at
    /// `1,000,000 / open_margin_ppm` of itself.
    pub open_margin_ppm: u32,
    /// T `maint_margin_ppm`: in the line (the price at which collateral is
    /// sold to cover) and in the opening test, on top of fee and penalty.
    pub maint_margin_ppm: u32,
    /// T `penalty_ppm`: counted in the same two tests. (The charge itself
    /// is part 3's.)
    pub penalty_ppm: u32,
    /// T `debt_limit_ppm`: a token's debt is at most this part of the
    /// pool's reserve of it. 0: no limit.
    pub debt_limit_ppm: u32,
    /// T `level_cap_ppm`: the scale of a step's capacity. 0: none.
    pub step_cap_ppm: u32,
    /// T `max_ratio_levels`: the most occupied steps a token.
    pub steps_max: u32,
    /// T `min_borrow`: the least loan an action may make, atoms.
    pub min_borrow: u32,
    /// T `rate_period`, seconds.
    pub rate_period: u32,
    /// T `rate_gain_ppm`.
    pub rate_gain_ppm: u32,
    /// T `rate_max_step_ppm`: the most the rate moves in a period, of itself.
    pub rate_max_step_ppm: u32,
    /// T `util_target_ppm`: the part of the pool's reserve lent at which the
    /// rate stands still.
    pub rate_target_ppm: u32,
    /// T `rate_floor`, `rate_ceiling`, `rate_initial`: parts per million a
    /// year (`per_year`: `(ppm << 64) / (1,000,000 * 31,536,000)` a second).
    pub rate_floor_ppm: u32,
    pub rate_ceiling_ppm: u32,
    pub rate_initial_ppm: u32,
    /// T `max_catchup_steps`: the most rate steps one clock step makes.
    pub rate_catchup_max: u32,
}

impl Default for PositionParams {
    /// T's figures (`Params::r4()`), and the owner's 1.25.
    fn default() -> PositionParams {
        PositionParams {
            open_margin_ppm: 1_250_000,
            maint_margin_ppm: 55_000,
            penalty_ppm: 1_000,
            debt_limit_ppm: 500_000,
            step_cap_ppm: 1_000_000,
            steps_max: 32,
            min_borrow: 10_000,
            rate_period: 3_600,
            rate_gain_ppm: 125_000,
            rate_max_step_ppm: 50_000,
            rate_target_ppm: 105_573,
            rate_floor_ppm: 5_000,
            rate_ceiling_ppm: 5_000_000,
            rate_initial_ppm: 50_000,
            rate_catchup_max: 512,
        }
    }
}

impl PositionParams {
    /// Every field under its schema name (camel case), in the declared order.
    pub fn fields(&self) -> [(&'static str, u64); 15] {
        [
            ("openMarginPpm", self.open_margin_ppm as u64),
            ("maintMarginPpm", self.maint_margin_ppm as u64),
            ("penaltyPpm", self.penalty_ppm as u64),
            ("debtLimitPpm", self.debt_limit_ppm as u64),
            ("stepCapPpm", self.step_cap_ppm as u64),
            ("stepsMax", self.steps_max as u64),
            ("minBorrow", self.min_borrow as u64),
            ("ratePeriod", self.rate_period as u64),
            ("rateGainPpm", self.rate_gain_ppm as u64),
            ("rateMaxStepPpm", self.rate_max_step_ppm as u64),
            ("rateTargetPpm", self.rate_target_ppm as u64),
            ("rateFloorPpm", self.rate_floor_ppm as u64),
            ("rateCeilingPpm", self.rate_ceiling_ppm as u64),
            ("rateInitialPpm", self.rate_initial_ppm as u64),
            ("rateCatchupMax", self.rate_catchup_max as u64),
        ]
    }

    /// Rule 21's `bad params` for these fields.
    pub fn valid(&self) -> bool {
        let p = self;
        p.open_margin_ppm >= 1_000_000
            && p.rate_period >= 1
            && p.rate_target_ppm >= 1
            && p.rate_floor_ppm >= 1
            && p.rate_floor_ppm <= p.rate_initial_ppm
            && p.rate_initial_ppm <= p.rate_ceiling_ppm
            && p.steps_max >= 1
    }
}

// ----- the rows --------------------------------------------------------------

/// THE MARGIN BALANCE is no row of `ex`: it is the Tokens row
/// `ex.<account>.17.<market>` (`Address::margin`), one a token of the pair,
/// trustee `ex`, beneficiary the person, terms 0x25. It holds the person's
/// collateral too: collateral is never pooled.

/// A person's position in a market: ONE debt, in one token. Keyed by
/// (account, market). No row: nothing is owed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Position {
    /// The token owed (the market's base or its quote).
    pub token: u32,
    /// The step it is filed on (T `Pos.level`). Never shown to anyone.
    pub step: i32,
    /// Its part of the token's debt (T `Pos.units`): it owes
    /// `ceil(units * Debt.sd / Debt.shares)` atoms times 2^32.
    pub units: u128,
    /// WHAT THE POSITION COST, as two sums: the atoms of the token owed that
    /// were borrowed and are not yet paid back (interest is not in it) ...
    pub principal: u64,
    /// ... and the atoms of the OTHER token those were traded for. The
    /// person's entry price is `cost / principal` (or its inverse).
    pub cost: u64,
}

/// What a step holds (T `RatioLevel`). Keyed by (market, token owed, step).
/// No row: nobody is filed there.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Step {
    /// The units of the positions filed on it.
    pub units: u128,
    /// Their counted collateral, atoms of the other token: the sum of each
    /// position's `ceil(units * ratio / 2^64)`. It stays in their own rows.
    pub locked: u64,
    /// How many positions.
    pub members: u32,
    /// T `RatioLevel.ratio`: 0, the ladder's own figure for the step. (Part
    /// 3 writes the exact figure a cover in part leaves.)
    pub ratio: u128,
}

/// A token's debt in a market (T `Debt`). Keyed by (market, token). Made
/// with the market, or by the market's first clock step with the bit open.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Debt {
    /// All that is owed, interest included: atoms times 2^32 (T `sd`).
    pub sd: u128,
    /// The units of all positions (T `shares`).
    pub shares: u128,
    /// The stored rate, a second, times 2^64 (T `rate`).
    pub rate: u128,
    /// Up to when the rate's periods are counted (T `rate_time`).
    pub rate_time: u32,
    /// Up to when interest is in `sd`.
    pub time: u32,
    /// Interest charged so far, atoms times 2^32: the pool's, outside the
    /// curve (T `equity_interest`, with nobody lending by order).
    pub earned: u128,
    /// What rounding a payment up to a whole atom has left, atoms times 2^32
    /// (T `residual`).
    pub residual: u128,
    /// The occupied steps.
    pub steps: u32,
}

// ----- the events ------------------------------------------------------------

/// Events 10 and 11. (8 and 9 are part 1's; 12, 14, 16 and 17 stay.) In the
/// fixed order of one action 11 follows 1 and 10 follows 3:
/// 0, 16, 8, 12, 1, 11, 2, 4, 3, 10, 14, 5, 6, 17 (part 1 places its 9).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum MarginEvent {
    /// 10, to the account only: once for the sender when the action changed
    /// its margin rows or its position. Absolute values.
    PositionChanged {
        account: String,
        market: u32,
        /// The margin rows after the action: base, quote.
        held: [u64; 2],
        /// The token owed; 0 with `units` 0: nothing is owed.
        token: u32,
        units: u128,
        step: i32,
        principal: u64,
        cost: u64,
    },
    /// 11, to everybody: once for each token whose `Debt` row the action
    /// changed. The row whole.
    DebtChanged {
        market: u32,
        token: u32,
        sd: u128,
        shares: u128,
        rate: u128,
        rate_time: u32,
        time: u32,
        earned: u128,
        residual: u128,
        steps: u32,
    },
}

impl MarginEvent {
    pub fn number(&self) -> u8 {
        match self {
            MarginEvent::PositionChanged { .. } => 10,
            MarginEvent::DebtChanged { .. } => 11,
        }
    }
}

// ----- the answers -----------------------------------------------------------

/// What the answer of a `take` gains AFTER `stopped` and part 1's
/// `surcharge`, and the answer of `placeLimit` after `returned`. Both 0 for
/// mode 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Lent {
    /// Atoms of the token the action hands over that it borrowed.
    pub borrowed: u64,
    /// Atoms of the token owed that the action paid back.
    pub repaid: u64,
}

// ----- the transfers ---------------------------------------------------------

/// The `w` of a transfer's `data` and its label for people (`Data::memo`).
/// Every transfer of this part names the market (`mk`) and nothing else.
pub mod transfer {
    /// `toMargin` (spot row to margin row), `toSpot` (margin row to spot
    /// row), `withdrawMargin` (margin row to the sender's own balance).
    pub const MOVE: (&str, &str) = ("move", "Margin transfer");
    /// A loan: the pool's row to the borrower's margin row, BEFORE the
    /// trade or the order's placement that hands it on.
    pub const BORROW: (&str, &str) = ("borrow", "Margin borrow");
    /// A payment of debt: the margin row to the pool's row, AFTER the trade,
    /// claim, cancel or move that brought the token owed.
    pub const REPAY: (&str, &str) = ("repay", "Margin repayment");
}

// ----- the refusal texts -------------------------------------------------------

pub mod text {
    /// Stage 1's: the bit is closed.
    pub const NOT_OPEN: &str = "margin not open";
    /// A move names a token that is neither of the market's two.
    pub const NOT_THIS_MARKET: &str = "not this market's token";
    /// T "borrow: the account owes the other token".
    pub const OWES_OTHER: &str = "owes the other token";
    /// T "borrow: amount or level", its amount: a loan under `minBorrow`.
    pub const BORROW_SMALL: &str = "borrow too small";
    /// T "borrow: amount or level", its level, and "position: collateral
    /// funds": the margin row's collateral reaches no step of the ladder
    /// for this debt.
    pub const NO_STEP: &str = "off the ladder";
    /// T "borrow: below the creation bound", with the 1.25: the action
    /// borrows and the position after it does not pass the opening test.
    pub const UNDER_OPENING: &str = "under the opening margin";
    /// T "withdraw: below the creation bound", with the 1.25: a move out of
    /// the margin row, or an order resting on its funds, would leave the
    /// position under the same test.
    pub const IN_USE: &str = "collateral in use";
    /// T "borrow: above the debt limit".
    pub const DEBT_LIMIT: &str = "over the debt limit";
    /// T "borrow: the level is at its capacity, pick a higher one" and
    /// "withdraw: the level is at its capacity".
    pub const STEP_FULL: &str = "step full";
    /// T "position: ratio level cap".
    pub const STEPS_MAX: &str = "too many steps";
    /// T "borrow: its own level would be past the edge", "withdraw: its own
    /// level would be past the edge", "the action leaves its own position
    /// past the edge".
    pub const PAST_LINE: &str = "under the maintenance margin";
    /// A payment the pool's row cannot make because of what it has lent.
    pub const LENT_OUT: &str = "pool is lent out";
    /// UNTIL PART 3: after the action a step is past its line and a forced
    /// cover would be made. No vector holds it; a stream that meets it is a
    /// failed test.
    pub const COVER_DUE: &str = "a cover is due and part 3 is not built";
}
