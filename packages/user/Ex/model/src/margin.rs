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

// ----- the ladder (T: `tick_table(1, 100, 700)`, `ratio_stride` 2; carried on) ----

/// The ladder's base is `1 + LADDER_NUM / LADDER_DEN`; step `i` is base^i as
/// an integer, by T's recurrence from step 0 = 2^48 (upward
/// `p + floor(p * num / den)`, downward `floor(p * den / (den + num))`).
pub const LADDER_NUM: u64 = 1;
pub const LADDER_DEN: u64 = 100;
/// T's own steps run from `-LADDER_TICKS` to `+LADDER_TICKS`, over 2^48.
pub const LADDER_TICKS: i32 = 700;
/// THE LADDER BEYOND T's (the coordinator's decision of 20 Dec, a matter of
/// capacity; not a rule of T's and not the owner's words): the same
/// construction carried on. Steps run from `-LADDER_SPAN` to `+LADDER_SPAN`
/// and span any ratio two 64-bit amounts can have (1.01^4460 is over 2^64);
/// T's figures stand unchanged in the middle.
pub const LADDER_SPAN: i32 = 4_460;
/// Under `-LADDER_TICKS` the downward recurrence goes on from T's lowest
/// figure times 2^`FINE`: those steps are over 2^112 (over 2^48 nothing
/// would be left of a step there). A step's figure is stated over 2^112
/// everywhere: T's times 2^`FINE` from `-LADDER_TICKS` up.
pub const FINE: u32 = 64;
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
    /// T `max_ratio_levels`: the most occupied steps a token. From 1 to
    /// [`STEPS_MOST`].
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

/// GROUPS OF BORROWERS A TOKEN (settled 25 Dec): the most `stepsMax` may be, and what a
/// market is made with. Rule 21's `bad params` over it. (T has 32 and no top.) A cover's
/// bounded rounds count from `stepsMax`, so this is their top too.
pub const STEPS_MOST: u32 = 16;

impl Default for PositionParams {
    /// T's figures (`Params::r4()`), and the owner's 1.25.
    /// But `steps_max`: [`STEPS_MOST`], where T has 32.
    fn default() -> PositionParams {
        PositionParams {
            open_margin_ppm: 1_250_000,
            maint_margin_ppm: 55_000,
            penalty_ppm: 1_000,
            debt_limit_ppm: 500_000,
            step_cap_ppm: 1_000_000,
            steps_max: STEPS_MOST,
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

    /// Sets one field by its schema name. False: no such field.
    pub fn set(&mut self, name: &str, v: u32) -> bool {
        let slot = match name {
            "openMarginPpm" => &mut self.open_margin_ppm,
            "maintMarginPpm" => &mut self.maint_margin_ppm,
            "penaltyPpm" => &mut self.penalty_ppm,
            "debtLimitPpm" => &mut self.debt_limit_ppm,
            "stepCapPpm" => &mut self.step_cap_ppm,
            "stepsMax" => &mut self.steps_max,
            "minBorrow" => &mut self.min_borrow,
            "ratePeriod" => &mut self.rate_period,
            "rateGainPpm" => &mut self.rate_gain_ppm,
            "rateMaxStepPpm" => &mut self.rate_max_step_ppm,
            "rateTargetPpm" => &mut self.rate_target_ppm,
            "rateFloorPpm" => &mut self.rate_floor_ppm,
            "rateCeilingPpm" => &mut self.rate_ceiling_ppm,
            "rateInitialPpm" => &mut self.rate_initial_ppm,
            "rateCatchupMax" => &mut self.rate_catchup_max,
            _ => return false,
        };
        *slot = v;
        true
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
            && (1..=STEPS_MOST).contains(&p.steps_max)
    }
}

// ----- the rows --------------------------------------------------------------

/// THE MARGIN BALANCE is no row of `ex`: it is the Tokens row
/// `ex.<account>.17.<market>` (`Address::margin`), one a token of the pair,
/// trustee `ex`, beneficiary the person, terms 0x25. It holds the person's
/// collateral too: collateral is never pooled.

/// A person's position in a market: ONE debt, in one token. Keyed by
/// (account, market). No row: nothing is owed.
///
/// THE ROW IS WRITTEN BY ITS OWNER'S OWN ACTIONS (and by the bounded
/// collection of another's action, `Run::collect`): a forced cover writes the
/// GROUP's record (`Step`, `Closed`) and no position. What a position truly is
/// now is worked out from the row and the group's record by ONE arithmetic,
/// `Book::now`; the read `Model::position` answers with it, and every action
/// that reads or changes the account's position or margin row begins by
/// writing it down (the HAND-OVER, `Run::hand_over`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Position {
    /// The token owed (the market's base or its quote).
    pub token: u32,
    /// The step it is filed on (T `Pos.level`). Never shown to anyone.
    pub step: i32,
    /// Its part of the token's debt (T `Pos.units`) AS IT STOOD WHEN IT WAS
    /// LAST BROUGHT TO DATE: it then owed
    /// `ceil(units * Debt.sd / Debt.shares)` atoms times 2^32.
    pub units: u128,
    /// WHAT THE POSITION COST, as two sums: the atoms of the token owed that
    /// were borrowed and are not yet paid back (interest is not in it) ...
    pub principal: u64,
    /// ... and the atoms of the OTHER token those were traded for. The
    /// person's entry price is `cost / principal` (or its inverse).
    pub cost: u64,
    /// THE GROUP it stands in: the round of its step (`Step.round`). Where the
    /// step of that round is no longer there, the group was covered whole and
    /// its record is the `Closed` row of (market, token, step, round).
    pub round: u32,
    /// The group's `kept` as it stood when the position was last brought to
    /// date. Its true units now are `units * Step.kept / kept`, rounded up.
    pub kept: W,
    /// Its counted collateral, atoms of the other token, as it stood then:
    /// what of its own margin row is the group's (`Step.held` is the sum).
    pub held: u64,
    /// The group's `covers`, `bought` and `charged` as they stood then.
    pub seen: u32,
    pub bought: W,
    pub charged: W,
    /// THE ROUNDING ALLOWANCE it was filed with (`CoverParams.rounding_debt`,
    /// `rounding_atoms`, as they stood then). `extra`: the units of that many
    /// atoms of debt, which its collateral is counted for besides its own (a
    /// cover cuts its own units and never these). `allow`: the atoms of its
    /// collateral no test counted. Both are in `held`:
    /// `held = counted(units + extra, ratio) + allow`.
    pub extra: u128,
    pub allow: u64,
}

/// What a step holds (T `RatioLevel`). Keyed by (market, token owed, step).
/// No row: nobody is filed there.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Step {
    /// The units of the group: all that its members' true units can add up
    /// to. While no cover has touched it, their sum; after a cover, the sum
    /// or up to `spare` more.
    pub units: u128,
    /// THE COLLATERAL THE GROUP KEEPS COUNTED, atoms of the other token: while
    /// every member is up to date, the sum of their `held`; after a cover, the
    /// most the members can be left with between them
    /// (`counted(units, ratio)` and one atom for each member but one, for
    /// their own roundings). It stays in their own rows.
    pub locked: u64,
    /// How many positions.
    pub members: u32,
    /// T `RatioLevel.ratio`, in 256 bits over 2^112 (T's figure times 2^64):
    /// 0 is the ladder's own figure for the step. A STORED field because part
    /// 3 needs one: T's cover in part leaves a level's members the collateral
    /// it did not charge and writes the exact collateral a unit on the level,
    /// a figure between two of the ladder's that the step's number does not
    /// say.
    pub ratio: crate::wide::W,
    /// WHICH GROUP this is, of those that stood on this step: one more than
    /// the last `Closed` row of the step that is still kept, 0 where none is.
    pub round: u32,
    /// THE RUNNING FIGURE: the part of each unit still owed since the group
    /// began, over 2^`KEPT_BITS`. 1 when the step is made; every cover in
    /// part multiplies it by `(GRAIN - n) / GRAIN`, rounded down.
    pub kept: crate::wide::W,
    /// The sum of its members' `Position.held`: what of their own margin rows
    /// is the group's. `held - locked` is THE COLLATERAL THE GROUP'S MEMBERS
    /// OWE THE POOL'S ROW and have not handed over ([`Step::owed`]).
    pub held: u64,
    /// Units of `units` that are nobody's exact share: what the group keeps
    /// so that each member's units can be rounded UP when he is brought to
    /// date and the sum still stays inside `units`. A cover in part tops it
    /// up to one a member but one; each rounding takes one.
    pub spare: u128,
    /// Atoms of `locked` that are for the members' roundings since the last
    /// cover and no member's exact share (at most one a member but one).
    pub slack: u64,
    /// How many members a cover has touched and nobody has brought to date.
    pub behind: u32,
    /// How many covers the group has had; the tape's number and the time of
    /// the last one.
    pub covers: u32,
    pub seq: u64,
    pub time: u32,
    /// What the covers bought and what they charged, for each unit of the
    /// group at `kept` 1: sums of `ceil(amount * kept / units)`. A member's
    /// part since he was brought to date is
    /// `floor(units * (now - then) / kept)` of his own row's figures.
    pub bought: crate::wide::W,
    pub charged: crate::wide::W,
    /// THE ROUNDING ALLOWANCE of the group: the sums of its members'
    /// `Position.extra` and `Position.allow`. A cover in part leaves both as
    /// they are (the collateral it leaves is counted for `units + extra`, and
    /// `allow` atoms stay aside); a cover of the whole step may spend them.
    pub extra: u128,
    pub allow: u64,
}

impl Step {
    /// A step as a filing makes it.
    pub fn made(round: u32) -> Step {
        Step {
            round,
            kept: kept_one(),
            ..Step::default()
        }
    }

    /// THE COLLATERAL OWED TO THE POOL by the group's members and not yet
    /// handed over, atoms of the other token.
    pub fn owed(&self) -> u64 {
        self.held.saturating_sub(self.locked)
    }
}

/// A GROUP COVERED WHOLE. Keyed by (market, token owed, step, round). ONE
/// for each whole cover of a step, never one a member; it goes when its last
/// member has handed over. The step's place is free at once: the next filing
/// there makes a step of the next round.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Closed {
    /// The group's units as the cover found them, and what of them no member
    /// has yet answered for.
    pub all: u128,
    pub units: u128,
    /// The group's `kept` as the cover found it.
    pub kept: crate::wide::W,
    /// What the cover left of the group's collateral: each member keeps
    /// `floor(surplus * his units / all)` of his own row.
    pub surplus: u64,
    /// What of `surplus` no member has kept yet. The last hand-over leaves
    /// the members' roundings in it, and they go to `Debt.residual`.
    pub left: u64,
    /// How many members have not handed over.
    pub members: u32,
    /// The group's `covers`, `bought` and `charged` with this cover in them;
    /// the tape's number and the time of this cover.
    pub covers: u32,
    pub seq: u64,
    pub time: u32,
    pub bought: crate::wide::W,
    pub charged: crate::wide::W,
}

/// `kept` is over 2^`KEPT_BITS`.
pub const KEPT_BITS: u32 = 256;
/// A cover in part that would leave `kept` with no more than this many bits
/// (a group covered down to 2^-96 of itself) is not made in part.
pub const KEPT_LEAST: u32 = 160;

/// `kept` of a step as it is made: 1.
pub fn kept_one() -> crate::wide::W {
    crate::wide::w(1u64).shl(KEPT_BITS)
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
/// fixed order of one action 11 follows 1 (and part 1's 9, which stands
/// right after 1) and 10 follows 3:
/// 0, 16, 8, 12, 1, 9, 11, 2, 4, 3, 10, 14, 5, 6, 17.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum MarginEvent {
    /// 10, to the account only: once for each account whose margin rows or
    /// position the action changed (part 3: each covered account in the order
    /// of its first event 15, then the sender). Absolute values.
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
        /// Part 3: the collateral a unit of the group the position stands in, where a
        /// cover in part wrote it (`Step.ratio`); 0: the ladder's own figure of `step`.
        ratio: W,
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
    /// row). (To the sender's own balance there is no action: `toSpot`, and
    /// then the sender's own transfer out of the spot row.)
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
    /// No step is free and every group in use counts more collateral than he has (T
    /// "position: ratio level cap", which refused whoever needed a step of his own). The
    /// refusal is this text and THE FIGURE: the atoms of collateral more that join the
    /// lowest group in use, e.g. `needs more collateral: 1234`.
    pub const NEEDS_MORE: &str = "needs more collateral:";
    /// T "borrow: its own level would be past the edge", "withdraw: its own
    /// level would be past the edge", "the action leaves its own position
    /// past the edge".
    pub const PAST_LINE: &str = "under the maintenance margin";
    /// A payment the pool's row cannot make because of what it has lent.
    pub const LENT_OUT: &str = "pool is lent out";
}

// ===== the arithmetic ==========================================================

use crate::clock::{exp2_int, log2_q32};
use crate::fault::{Fault, Faults};
use crate::ledger::Address;
use crate::model::{no, Action, Data, Run, R};
use crate::wide::{w, W};
use std::collections::BTreeMap;

const PPM: u128 = 1_000_000;
/// T `YEAR`.
const YEAR: u128 = 31_536_000;

const RUNGS: usize = (LADDER_SPAN as usize) + 1;

/// Every even step from `-LADDER_SPAN` to `LADDER_SPAN`, by T's recurrence
/// through the odd ones. From `-LADDER_TICKS` up: over 2^48, T's figures and
/// their continuation upward. Under it: over 2^112, the recurrence carried
/// on from T's lowest figure shifted by `FINE` bits (over 2^48 nothing would
/// be left of a step there). 4,461 figures of 16 bytes: 71,376 bytes.
static TABLE: [u128; RUNGS] = table();

const fn table() -> [u128; RUNGS] {
    let mut t = [0u128; RUNGS];
    let mid = LADDER_SPAN as usize / 2;
    let mut p: u128 = 1 << 48;
    t[mid] = p;
    let mut i = 0usize;
    while i < LADDER_SPAN as usize {
        p += p * LADDER_NUM as u128 / LADDER_DEN as u128;
        i += 1;
        if i % 2 == 0 {
            t[mid + i / 2] = p;
        }
    }
    p = 1 << 48;
    i = 0;
    while i < LADDER_SPAN as usize {
        if i == LADDER_TICKS as usize {
            p <<= FINE;
        }
        p = p * LADDER_DEN as u128 / (LADDER_DEN + LADDER_NUM) as u128;
        i += 1;
        if i % 2 == 0 {
            t[mid - i / 2] = p;
        }
    }
    t
}

/// The table's own figure of an even step, and the scale it is over (48 or
/// 112 bits). None: no such step.
pub fn rung_raw(step: i32, f: Faults) -> Option<(u128, u32)> {
    if !(-LADDER_SPAN..=LADDER_SPAN).contains(&step) || step % LADDER_STRIDE != 0 {
        return None;
    }
    let mut v = TABLE[((step + LADDER_SPAN) / 2) as usize];
    // PLANTED (MgLadderFigureOff): one figure of T's span is one more than T's.
    if f.has(Fault::MgLadderFigureOff) && step == 300 {
        v += 1;
    }
    Some((v, if step >= -LADDER_TICKS { 48 } else { 48 + FINE }))
}

/// A step's figure over 2^112: collateral atoms a debt atom at the first
/// loan. (T `rprice`, times 2^64.)
pub fn rung(step: i32, f: Faults) -> W {
    let (v, bits) = rung_raw(step, f).expect("a step of the ladder");
    w(v).shl(48 + FINE - bits)
}

/// T `per_year`.
pub fn per_year(ppm: u32) -> u128 {
    ((ppm as u128) << 64) / (PPM * YEAR)
}

pub fn fp(a: u64) -> u128 {
    (a as u128) << FP
}

/// T `ceil_atoms`.
pub fn ceil_atoms(v: u128) -> u64 {
    v.div_ceil(1 << FP) as u64
}

/// The counted collateral of `units` at a ratio over 2^112 (T `locked_at`).
pub fn counted(units: u128, ratio: W) -> Option<u64> {
    w(units).mul(ratio).div_ceil(w(1u64).shl(64 + 64)).to_u64()
}

/// What `units` owe, atoms (T `do_repay`'s `pay` of all of them).
pub fn owed(units: u128, sd: u128, shares: u128) -> u64 {
    if shares == 0 {
        return 0;
    }
    let part = w(units).mul(w(sd)).div_ceil(w(shares));
    ceil_atoms(part.to_u128().unwrap_or(u128::MAX))
}

/// FILING: the greatest even step whose counted collateral for `units` is
/// at most `collateral`. None: not even the lowest.
pub fn file(units: u128, collateral: u64, f: Faults) -> Option<i32> {
    let fits = |i: i32| {
        let step = i * LADDER_STRIDE - LADDER_SPAN;
        counted(units, rung(step, f)).is_some_and(|c| c <= collateral)
    };
    // PLANTED (MgLadderEndsAtT): no step beyond the tested model's 700 either way.
    let (first, last) = if f.has(Fault::MgLadderEndsAtT) {
        (
            (LADDER_SPAN - LADDER_TICKS) / LADDER_STRIDE,
            (LADDER_SPAN + LADDER_TICKS) / LADDER_STRIDE,
        )
    } else {
        (0, LADDER_SPAN)
    };
    if !fits(first) {
        return None;
    }
    let (mut lo, mut hi) = (first, last);
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    // PLANTED (MgFiledAbove): the step above, which the collateral does not reach.
    if f.has(Fault::MgFiledAbove) && lo < LADDER_SPAN {
        lo += 1;
    }
    Some(lo * LADDER_STRIDE - LADDER_SPAN)
}

/// The pool a test reads: its reserve of the token owed and of the other,
/// and the kept product.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pool {
    pub xd: u64,
    pub xc: u64,
    pub k: u128,
}

/// T `fee_factor`.
pub fn factor(fee_ppm: u32, p: &PositionParams) -> u128 {
    PPM + fee_ppm as u128 + p.penalty_ppm as u128 + p.maint_margin_ppm as u128
}

/// T `bound_ratio` with the collateral counted at `PPM / margin_ppm`:
/// `shares * ratio * z^2 * PPM * PPM >= k * factor * sd * 2^32 * margin_ppm`
/// (the ratio is over 2^112, so the right side carries 2^64 more).
pub(crate) fn bound(
    shares: u128,
    sd: u128,
    ratio: W,
    z: u128,
    k: u128,
    factor: u128,
    margin_ppm: u128,
) -> bool {
    if z == 0 {
        return false;
    }
    let left = w(shares)
        .mul(ratio)
        .mul(w(z))
        .mul(w(z))
        .mul(w(PPM))
        .mul(w(PPM));
    let right = w(k)
        .mul(w(factor))
        .mul(w(sd))
        .mul(w(margin_ppm))
        .shl(FP + FINE);
    left >= right
}

/// THE OPENING TEST (T `creation_ok`, the collateral counted at 1/1.25).
pub fn opening_ok(
    shares: u128,
    sd: u128,
    ratio: W,
    pool: Pool,
    fee_ppm: u32,
    p: &PositionParams,
    f: Faults,
) -> bool {
    let z = (pool.xd as u128).saturating_sub(ceil_atoms(sd) as u128);
    // PLANTED (MgOpeningAtOne): T's own bound, without the 1.25.
    let margin = if f.has(Fault::MgOpeningAtOne) {
        PPM
    } else {
        p.open_margin_ppm as u128
    };
    bound(shares, sd, ratio, z, pool.k, factor(fee_ppm, p), margin)
}

/// THE LINE (T `r4_failing_levels` with nobody lending by order): `ref_d`
/// is the reserve of the token owed at the slow average.
pub fn line_ok(
    shares: u128,
    sd: u128,
    ratio: W,
    ref_d: u64,
    k: u128,
    fee_ppm: u32,
    p: &PositionParams,
) -> bool {
    let z = (ref_d as u128).saturating_sub(ceil_atoms(sd) as u128);
    bound(shares, sd, ratio, z, k, factor(fee_ppm, p), PPM)
}

/// T `ref_reserve`: the reserve of the base (`quote` false) or of the quote
/// a pool of product `k` holds at the slow average.
pub fn ref_reserve(k: u128, slow: i64, quote: bool) -> u64 {
    let lk = log2_q32(k) as i128;
    let s = (slow >> 16) as i128;
    let e = if quote { lk + s } else { lk - s };
    exp2_int(e >> 1, u64::MAX as u128) as u64
}

/// The reserve the line reads.
pub(crate) fn line_reserve(m: &crate::model::Market, slow: i64, quote: bool, f: Faults) -> u64 {
    // PLANTED (MgLineAtSpot): the pool as it stands.
    if f.has(Fault::MgLineAtSpot) {
        return if quote { m.y } else { m.x };
    }
    ref_reserve(m.k, slow, quote)
}

/// T `debt_limit`. None: no limit.
pub fn debt_limit(xd: u64, limit_ppm: u32) -> Option<u64> {
    (limit_ppm != 0).then(|| (xd as u128 * limit_ppm as u128 / PPM) as u64)
}

/// T `level_cap`: the most debt a step may hold. None: no capacity is set.
/// `step_fine`: the ratio is a step's under `-LADDER_TICKS` (T's own two
/// roundings hold from there up, so every figure of T's range is T's).
pub fn step_cap(
    shares: u128,
    sd: u128,
    ratio: W,
    step_fine: bool,
    pool: Pool,
    cap_ppm: u32,
) -> Option<u64> {
    if cap_ppm == 0 || shares == 0 {
        return None;
    }
    // Collateral a debt atom as it stands now, over 2^112.
    let rq = if step_fine {
        w(shares).mul(ratio).shl(16).div_floor(w(sd))
    } else {
        w(shares)
            .mul(ratio.shr(FINE))
            .shl(16)
            .div_floor(w(sd))
            .shl(FINE)
    };
    let m_ppm = rq
        .mul(w(pool.xd))
        .mul(w(PPM))
        .div_floor(w(pool.xc).shl(48 + FINE));
    if m_ppm <= w(PPM) {
        return Some(0);
    }
    let cap = w(cap_ppm as u64)
        .mul(w(pool.xd))
        .mul(m_ppm.sub(w(PPM)))
        .div_floor(m_ppm.mul(w(2 * PPM)));
    Some(cap.to_u64().unwrap_or(u64::MAX))
}

/// Interest for `dt` seconds at the stored rate, rounded down (T `interest_for`).
pub fn interest(sd: u128, rate: u128, dt: u32, f: Faults) -> u128 {
    // PLANTED (MgInterestByTheHour): whole hours only.
    let dt = if f.has(Fault::MgInterestByTheHour) {
        dt / 3_600 * 3_600
    } else {
        dt
    };
    w(sd)
        .mul(w(rate))
        .mul(w(dt as u64))
        .shr(64)
        .to_u128()
        .unwrap_or(u128::MAX)
}

/// T `utilisation_ppm`.
pub fn utilisation(sd: u128, xd: u64) -> u64 {
    (ceil_atoms(sd) as u128 * PPM / xd.max(1) as u128).min(10 * PPM) as u64
}

/// T `rate_step`.
pub fn rate_step(rate: u128, util_ppm: u64, p: &PositionParams, f: Faults) -> u128 {
    let (floor, ceiling) = (per_year(p.rate_floor_ppm), per_year(p.rate_ceiling_ppm));
    let target = p.rate_target_ppm as i128;
    let dev = p.rate_gain_ppm as i128 * (util_ppm as i128 - target) / target;
    let most = p.rate_max_step_ppm as i128;
    let dev = dev.clamp(-most, most);
    let next = (rate as i128 + rate as i128 * dev / PPM as i128).max(0) as u128;
    // PLANTED (MgRateStepPastCeiling): a step up is not held to the ceiling.
    if f.has(Fault::MgRateStepPastCeiling) {
        return next.max(floor);
    }
    // PLANTED (MgRateStepPastFloor): a step down is not held to the floor.
    if f.has(Fault::MgRateStepPastFloor) {
        return next.min(ceiling.max(rate.min(next)));
    }
    next.clamp(floor, ceiling.max(rate.min(next)))
}

/// T `catch_up_at`: the rate after `periods` whole periods.
pub fn catch_up(
    mut rate: u128,
    util_ppm: u64,
    periods: u64,
    at_limit: bool,
    p: &PositionParams,
    f: Faults,
) -> u128 {
    let (floor, ceiling) = (per_year(p.rate_floor_ppm), per_year(p.rate_ceiling_ppm));
    let mut steps = 0;
    // PLANTED (MgRateLimitIgnored): at the debt limit the rate steps by utilisation, as below it.
    let at_limit = at_limit && !f.has(Fault::MgRateLimitIgnored);
    while steps < periods.min(p.rate_catchup_max as u64) {
        let next = if at_limit {
            // PLANTED (MgRateLimitNotHeld): the step up is held to nothing.
            let top = if f.has(Fault::MgRateLimitNotHeld) {
                u128::MAX
            } else {
                ceiling.max(rate)
            };
            (rate + rate * p.rate_max_step_ppm as u128 / PPM).clamp(floor, top)
        } else {
            rate_step(rate, util_ppm, p, f)
        };
        if next == rate {
            break;
        }
        rate = next;
        steps += 1;
        // PLANTED (MgRateOneStep): one step, however many periods passed.
        if f.has(Fault::MgRateOneStep) {
            break;
        }
    }
    rate
}

/// A PAYMENT (T `do_repay`): with `have` atoms of the token owed in the
/// margin row, the units paid, what leaves `sd`, and the atoms that pay it.
pub fn payment(
    units: u128,
    sd: u128,
    shares: u128,
    have: u64,
    f: Faults,
) -> Option<(u128, u128, u64)> {
    let owe = owed(units, sd, shares);
    if owe == 0 || have == 0 {
        return None;
    }
    let ppm = (have as u128 * PPM / owe as u128).min(PPM);
    let n = if ppm >= PPM {
        units
    } else if f.has(Fault::MgPaymentRoundsUp) {
        // PLANTED: the units rounded up.
        (units * ppm).div_ceil(PPM)
    } else {
        units * ppm / PPM
    };
    if n == 0 {
        return None;
    }
    let removed = if n == shares {
        sd
    } else {
        w(n).mul(w(sd))
            .div_ceil(w(shares))
            .to_u128()
            .unwrap_or(sd)
            .min(sd)
    };
    Some((n, removed, ceil_atoms(removed)))
}

/// THE UNITS OF A LOAN (T `do_borrow`): what `b` atoms lent add to a token's
/// debt that stands at `sd` (atoms times 2^32) in `shares` units. The first
/// loan's are `b * UNIT`; a later one's `ceil(b * 2^32 * shares / sd)`,
/// rounded against the borrower. None: past 128 bits.
pub fn loan_units(b: u64, sd: u128, shares: u128, f: Faults) -> Option<u128> {
    if shares == 0 {
        // PLANTED (MgFirstUnitsPlain): one unit an atom.
        if f.has(Fault::MgFirstUnitsPlain) {
            return Some(b as u128);
        }
        return Some(b as u128 * UNIT);
    }
    let n = w(fp(b)).mul(w(shares));
    // PLANTED (MgUnitsRoundDown): the loan's units rounded down.
    if f.has(Fault::MgUnitsRoundDown) {
        n.div_floor(w(sd))
    } else {
        n.div_ceil(w(sd))
    }
    .to_u128()
}

/// THE PART A PAYMENT TAKES of a position's `principal` or of its `cost`
/// (`v`): a payment of `n` of the position's `units` takes
/// `floor(v * n / units)`; a payment of all of them takes all.
pub fn paid_part(v: u64, n: u128, units: u128, f: Faults) -> u64 {
    if n >= units {
        return v;
    }
    let part = w(v).mul(w(n));
    // PLANTED (MgPartRoundsUp): the part rounded up.
    if f.has(Fault::MgPartRoundsUp) {
        part.div_ceil(w(units))
    } else {
        part.div_floor(w(units))
    }
    .to_u64()
    .unwrap_or(v)
}

/// WHAT A LOAN FETCHED: of the `got` atoms an action received for the `need`
/// it handed over, the part its `b` borrowed atoms brought:
/// `floor(got * b / need)`. Nothing handed over: 0.
pub fn fetched(got: u64, b: u64, need: u128, f: Faults) -> u64 {
    if need == 0 {
        return 0;
    }
    let part = got as u128 * b as u128;
    // PLANTED (MgFetchedRoundsUp): the part rounded up.
    if f.has(Fault::MgFetchedRoundsUp) {
        return part.div_ceil(need) as u64;
    }
    (part / need) as u64
}

/// WHAT A LOAN THAT RESTS WILL FETCH at its order's price `at`, rounded
/// down: the `b` quote atoms lent to a bid (`side` 0) buy
/// `floor(b / price)` base (`math::max_base`); the `b` base atoms lent to an
/// ask sell for `floor(b * price)` quote (`math::quote_floor`). None: past
/// 64 bits.
pub fn fetched_at(b: u64, side: u8, at: crate::math::Price, f: Faults) -> Option<u64> {
    use crate::math::{all_base, max_base, quote_ceil, quote_floor, BUY};
    if side == BUY {
        // PLANTED (MgRestBidFetchedUp): rounded up.
        if f.has(Fault::MgRestBidFetchedUp) {
            return all_base(b, at);
        }
        Some(max_base(b, at))
    } else {
        // PLANTED (MgRestAskFetchedUp): rounded up.
        if f.has(Fault::MgRestAskFetchedUp) {
            return quote_ceil(b, at);
        }
        quote_floor(b, at)
    }
}

/// HOW A MARGIN ORDER'S LOAN IS SPLIT between the part of the order that
/// trades at once and the part that rests. The margin row's own `held` atoms
/// trade first: of the `take` atoms the order hands over at once, the loan
/// `b` gives `min(b, take - held)` (nothing, where the row held them all),
/// and what is left of the loan rests. `held` is what the row held BEFORE
/// the loan came in. Answers (the loan that trades, the loan that rests).
pub fn loan_split(b: u64, take: u128, held: u128, f: Faults) -> (u64, u64) {
    // PLANTED (MgSplitLoanFirst): the loan trades first and the row's own funds rest.
    let lacks = if f.has(Fault::MgSplitLoanFirst) {
        take
    } else {
        take.saturating_sub(held)
    };
    // PLANTED (MgSplitAllRests): the whole loan is counted to the part that rests.
    let trades = if f.has(Fault::MgSplitAllRests) {
        0
    } else {
        lacks.min(b as u128) as u64
    };
    (trades, b - trades)
}

/// THE RATE'S WHOLE PERIODS: how many periods of `period` seconds have
/// passed whole since `rate_time`, and the time up to which they are then
/// counted (`rate_time` and those periods on). (`period` is never 0, rule
/// 21's `bad params`; it is read as 1 here so that nothing divides by 0.)
pub fn rate_periods(now: u32, rate_time: u32, period: u32, f: Faults) -> (u64, u32) {
    let since = now.saturating_sub(rate_time);
    // PLANTED (MgRatePeriodBegun): a period that has begun counts as a whole one.
    let periods = if f.has(Fault::MgRatePeriodBegun) {
        since.div_ceil(period.max(1))
    } else {
        since / period.max(1)
    };
    // PLANTED (MgRateTimeToNow): counted up to now: the part of a period that has passed is lost.
    if f.has(Fault::MgRateTimeToNow) && periods > 0 {
        return (periods as u64, now);
    }
    (periods as u64, rate_time + periods * period)
}

/// WHAT THE POOL HAS LENT of a token, whole atoms: what its row holds LESS
/// than `X + FX` (more, when negative). `(sd - earned - residual) / 2^32`,
/// of a `Debt` row's three figures: a whole number while the books hold.
pub fn lent(sd: u128, earned: u128, residual: u128, f: Faults) -> i128 {
    // PLANTED (MgLentWithInterest): the interest charged so far is counted as lent.
    let earned = if f.has(Fault::MgLentWithInterest) {
        0
    } else {
        earned
    };
    (sd as i128 - earned as i128 - residual as i128) >> FP
}

/// WHAT AN ORDER'S ROW SAYS IN `kind`, read back: the kind as it was placed
/// (0 STANDARD, 1 POST_ONLY) and whether it was placed from margin.
pub fn placed_kind(row: u8) -> (u8, bool) {
    if row >= KIND_MARGIN {
        (row - KIND_MARGIN, true)
    } else {
        (row, false)
    }
}

// ===== the state ===============================================================

/// Everything this part keeps (in `stage2::State`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Book {
    /// By (account, market).
    pub positions: BTreeMap<(String, u32), Position>,
    /// By (market, token owed, step).
    pub steps: BTreeMap<(u32, u32, i32), Step>,
    /// By (market, token).
    pub debts: BTreeMap<(u32, u32), Debt>,
    /// Margin, part 3, no chase: by (market, the token a cover bought from the pool).
    pub chases: BTreeMap<(u32, u32), crate::cover::Chase>,
    /// The groups covered whole whose members have not all handed over: by
    /// (market, token owed, step, round).
    pub closed: BTreeMap<(u32, u32, i32, u32), Closed>,
    /// By (market, token): THE COLLATERAL OF THAT TOKEN THE POOL'S ROW IS
    /// OWED by covered members who have not handed over: the sum of
    /// `Step.held - Step.locked` of the market's steps whose collateral the
    /// token is, and of each `Closed` row's members' `held` less its `left`.
    /// One figure a token of a market; no row: 0. (It can stand a few atoms
    /// under 0 between a group's hand-overs: the members' roundings.)
    pub owed: BTreeMap<(u32, u32), i128>,
    /// By (market, token): what the pool's row owes the market's PAID row,
    /// for orders a cover bought from while the pool's row was short of what
    /// the covered had not handed over. Paid first out of every hand-over.
    pub paid_due: BTreeMap<(u32, u32), u64>,
    /// `Position`'s SECOND KEY, the index the bounded collection reads
    /// (`Run::collect`): every position that stands in a group, by (market,
    /// token owed, step, round, `seen`, account). A group's first row is the
    /// member furthest behind. Written with the position's own row and by
    /// nothing else: a cover writes no entry.
    pub filed: std::collections::BTreeSet<(u32, u32, i32, u32, u32, String)>,
}

/// A POSITION AS IT TRULY IS NOW (`Book::now`): its row brought to date
/// against its group's record. Nothing is written.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Now {
    pub token: u32,
    pub step: i32,
    /// Its units now; 0: its group was covered whole, nothing is owed.
    pub units: u128,
    pub principal: u64,
    pub cost: u64,
    /// What of its own margin row stays the position's: its counted
    /// collateral; after a whole cover, its part of what the cover left
    /// (which is then free).
    pub keeps: u64,
    /// What its margin row owes the pool's row: `Position.held - keeps`.
    pub owes: u64,
    /// The units of its group it answers for (`units`; after a whole cover,
    /// what it stood at when the cover was made).
    pub answers: u128,
    /// The covers since it was last brought to date (0: none; the rest is
    /// then 0 too), the tape's number and the time of the last of them,
    /// and its part of what they bought and of their charge.
    pub covers: u32,
    pub seq: u64,
    pub time: u32,
    pub repaid: u64,
    pub charge: u64,
}

impl Now {
    /// Whether the row says the same already.
    pub fn same(&self, p: &Position) -> bool {
        self.covers == 0 && self.units == p.units && self.owes == 0
    }
}

/// `floor(a * b / d)` and its ceiling, in 512 bits.
fn wide_floor(a: W, b: W, d: W) -> W {
    a.mul(b).div_floor(d)
}
fn wide_ceil(a: W, b: W, d: W) -> W {
    a.mul(b).div_ceil(d)
}

/// A member's part of one of his group's running sums since his row was
/// last brought to date: `floor(units * (now - then) / kept)`.
fn part_of(units: u128, now: W, then: W, kept: W) -> u64 {
    if now <= then || kept.is_zero() {
        return 0;
    }
    wide_floor(w(units), now.sub(then), kept)
        .to_u64()
        .unwrap_or(u64::MAX)
}

impl Book {
    /// What the pool's row of `token` holds LESS than `X + FX` (more, when
    /// negative): `lent` of the token's row, read clean. No row: 0.
    pub fn lent(&self, market: u32, token: u32) -> i128 {
        let Some(d) = self.debts.get(&(market, token)) else {
            return 0;
        };
        lent(d.sd, d.earned, d.residual, Faults::NONE)
    }

    /// The interest booked to the pool, whole atoms (counted in a share's worth).
    /// Interest charged so far, whole atoms: the pool's, outside the curve. A
    /// share's worth counts it as it counts the fee pot (rules 4, 4b, 4c).
    pub fn earned(&self, market: u32, token: u32) -> u64 {
        self.debts
            .get(&(market, token))
            .map_or(0, |d| (d.earned >> FP) as u64)
    }

    /// A step's ratio over 2^112 (T `ratio_of`).
    pub fn ratio(&self, market: u32, token: u32, step: i32, f: Faults) -> W {
        match self.steps.get(&(market, token, step)) {
            Some(s) if !s.ratio.is_zero() => s.ratio,
            _ => rung(step, f),
        }
    }

    /// The round a step made now at this place is of.
    pub fn round(&self, market: u32, token: u32, step: i32) -> u32 {
        self.closed
            .range((market, token, step, 0)..=(market, token, step, u32::MAX))
            .next_back()
            .map_or(0, |((_, _, _, round), _)| round + 1)
    }

    /// What the pool's row of `token` is owed by the covered (`Book::owed`).
    pub fn owed(&self, market: u32, token: u32) -> i128 {
        self.owed.get(&(market, token)).copied().unwrap_or(0)
    }

    /// What the pool's row of `token` owes the PAID row.
    pub fn paid_due(&self, market: u32, token: u32) -> u64 {
        self.paid_due.get(&(market, token)).copied().unwrap_or(0)
    }

    /// THE POSITION THE COLLECTION HANDS OVER FOR NEXT in a market: one a cover
    /// has touched and nobody has brought to date. The groups covered whole
    /// first (the first `Closed` row of the market: every member of it is
    /// behind), then the market's steps in their order (a bounded walk, at
    /// most `stepsMax` rows a token) for one with members behind; of the
    /// group, the first row of its range in the positions' second key, which
    /// is the member furthest behind. No scan: two range reads, and the walk
    /// over the steps. None: nobody is behind.
    pub fn late(&self, market: u32, f: Faults) -> Option<String> {
        let first = |token: u32, step: i32, round: u32, under: u32| {
            self.filed
                .range((market, token, step, round, 0, String::new())..)
                .next()
                .filter(|k| (k.0, k.1, k.2, k.3) == (market, token, step, round) && k.4 < under)
                .map(|k| k.5.clone())
        };
        let closed = self
            .closed
            .range((market, 0, i32::MIN, 0)..=(market, u32::MAX, i32::MAX, u32::MAX))
            .next()
            .and_then(|((_, token, step, round), c)| first(*token, *step, *round, c.covers));
        // PLANTED (CaSweepLiveFirst): the groups covered whole wait for the others.
        if closed.is_some() && !f.has(Fault::CaSweepLiveFirst) {
            return closed;
        }
        self.steps
            .range((market, 0, i32::MIN)..=(market, u32::MAX, i32::MAX))
            .filter(|(_, s)| s.behind > 0)
            .find_map(|((_, token, step), s)| first(*token, *step, s.round, s.covers))
            .or(closed)
    }

    /// The step of a position's own group, while it stands.
    pub fn group(&self, market: u32, p: &Position) -> Option<&Step> {
        self.steps
            .get(&(market, p.token, p.step))
            .filter(|s| s.round == p.round)
    }

    /// THE ONE ARITHMETIC of the hand-over and of the read: what the position
    /// `p` of `market` truly is now. `Err`: the books do not hold (an alarm).
    ///
    /// THE ROUNDINGS, each once for each time the row is brought to date,
    /// however many covers lie between:
    /// - the units are rounded UP (`ceil(units * Step.kept / kept)`): the
    ///   group's `spare` is what keeps their sum inside `Step.units` (what
    ///   the roundings leave of it leaves the token's units when the group's
    ///   last member leaves the step: `margin_enter`);
    /// - the counted collateral is `counted(units, ratio)`, and never more
    ///   than the row held: nothing is ever handed back to a covered row;
    /// - `principal` and `cost` fall as at a payment of the units covered
    ///   (`paid_part`).
    pub fn now(&self, market: u32, p: &Position, f: Faults) -> Result<Now, String> {
        let alarm = || "fault: margin books".to_string();
        let mut now = Now {
            token: p.token,
            step: p.step,
            units: p.units,
            principal: p.principal,
            cost: p.cost,
            keeps: p.held,
            ..Now::default()
        };
        let live = self.group(market, p);
        // The group's figures the row is brought to date against.
        let (kept, units_left, covers, seq, time, bought, charged) = match live {
            Some(s) => (
                s.kept, s.units, s.covers, s.seq, s.time, s.bought, s.charged,
            ),
            None => {
                let c = self
                    .closed
                    .get(&(market, p.token, p.step, p.round))
                    .ok_or_else(alarm)?;
                (
                    c.kept, c.units, c.covers, c.seq, c.time, c.bought, c.charged,
                )
            }
        };
        let behind = p.seen < covers;
        // PLANTED (CaKeptForgotten): the row's units as they stand, whatever was covered.
        let x = if !behind || p.kept == kept || f.has(Fault::CaKeptForgotten) {
            p.units
        } else if f.has(Fault::CaUnitsRoundDown) {
            // PLANTED (CaUnitsRoundDown): rounded down, to the borrower.
            wide_floor(w(p.units), kept, p.kept)
                .to_u128()
                .ok_or_else(alarm)?
        } else {
            wide_ceil(w(p.units), kept, p.kept)
                .to_u128()
                .ok_or_else(alarm)?
        };
        // PLANTED (CaManyUnitFewer): a unit under it, where it answers for more than one
        // cover. PLANTED (CaUnitOver): a unit over it.
        let x = if behind && covers - p.seen > 1 && f.has(Fault::CaManyUnitFewer) {
            x.saturating_sub(1)
        } else if behind && f.has(Fault::CaUnitOver) {
            x + 1
        } else {
            x
        };
        if x > units_left {
            return Err(alarm());
        }
        now.answers = x;
        if behind {
            now.covers = covers - p.seen;
            (now.seq, now.time) = (seq, time);
            // PLANTED (CaPartOver): an atom over. PLANTED (CaManyPartUnder): for more than
            // one cover, an atom under.
            now.repaid = (part_of(p.units, bought, p.bought, p.kept)
                + f.has(Fault::CaPartOver) as u64)
                .saturating_sub((now.covers > 1 && f.has(Fault::CaManyPartUnder)) as u64);
            // PLANTED (CaChargePartOver): an atom over.
            now.charge = part_of(p.units, charged, p.charged, p.kept)
                + f.has(Fault::CaChargePartOver) as u64;
        }
        match live {
            Some(_) => {
                if x != p.units || behind {
                    // PLANTED (CaCountedAtLadder): the ladder's figure, whatever was written.
                    let ratio = if f.has(Fault::CaCountedAtLadder) {
                        rung(p.step, f)
                    } else {
                        self.ratio(market, p.token, p.step, f)
                    };
                    // (Its allowance stays its own through a cover in part: the collateral
                    // counted for its units and the `extra`, and the atoms kept aside.)
                    let counts = x
                        .checked_add(p.extra)
                        .and_then(|u| counted(u, ratio))
                        .and_then(|c| c.checked_add(p.allow))
                        .ok_or("overflow")?;
                    // PLANTED (CaAtomBack): an atom more than its units count. PLANTED
                    // (CaAtomTaken, CaTwoAtomsTaken): one, two fewer.
                    let counts = if f.has(Fault::CaAtomBack) {
                        counts + 1
                    } else if f.has(Fault::CaAtomTaken) {
                        counts.saturating_sub(1)
                    } else if f.has(Fault::CaTwoAtomsTaken)
                        || covers - p.seen > 1 && f.has(Fault::CaManyAtomsTaken)
                    {
                        counts.saturating_sub(2)
                    } else {
                        counts
                    };
                    now.keeps = counts.min(p.held);
                    let paid = p.units.saturating_sub(x);
                    now.principal -= paid_part(p.principal, paid, p.units, f);
                    now.cost -= paid_part(p.cost, paid, p.units, f);
                    // PLANTED (CaPrincipalOver, CaCostLower, CaManyPrincipalLower): an atom
                    // of principal more; an atom of cost fewer; for more than one cover,
                    // two atoms of principal fewer.
                    if behind && f.has(Fault::CaPrincipalOver) {
                        now.principal += 1;
                    }
                    if behind && f.has(Fault::CaCostLower) {
                        now.cost = now.cost.saturating_sub(1);
                    }
                    if covers - p.seen > 1 && f.has(Fault::CaManyPrincipalLower) {
                        now.principal = now.principal.saturating_sub(2);
                    }
                    now.units = x;
                }
            }
            None => {
                let c = &self.closed[&(market, p.token, p.step, p.round)];
                // PLANTED (CvSurplusTaken): nothing is left to the member.
                // PLANTED (CvSurplusToFirst): all of it to the first who hands over.
                let part = if f.has(Fault::CvSurplusTaken) {
                    0
                } else if f.has(Fault::CvSurplusToFirst) {
                    c.left
                } else {
                    wide_floor(w(c.surplus), w(x), w(c.all.max(1)))
                        .to_u64()
                        .ok_or_else(alarm)?
                        .min(c.left)
                };
                // PLANTED (CaLeftOver, CaLeftUnder): an atom more, an atom fewer.
                let part = if f.has(Fault::CaLeftOver) {
                    part + 1
                } else if f.has(Fault::CaLeftUnder) {
                    part.saturating_sub(1)
                } else {
                    part
                };
                now.keeps = part.min(p.held);
                (now.units, now.principal, now.cost) = (0, 0, 0);
            }
        }
        now.owes = p.held.saturating_sub(now.keeps);
        Ok(now)
    }
}

/// What a margin action notes while it runs.
#[derive(Default, Clone)]
pub struct Notes {
    /// The sender pays from and into its margin rows of this market.
    pub(crate) mode: Option<u32>,
    pub(crate) lent: Lent,
    /// The sender's position has left its step: the market, and the ratio it stood at.
    pub(crate) off: Option<(u32, Option<W>)>,
    /// The pool before the action's own trade.
    pub(crate) pool0: Option<(u64, u64, u128)>,
    /// The action made a loan; it took collateral out of the margin row to rest or to leave.
    pub(crate) loaned: bool,
    pub(crate) took_out: bool,
    /// The margin row's own funds that went to rest in an order: the token, the atoms.
    pub(crate) rested: Option<(u32, u64)>,
    /// `toMargin`: the token and the atoms the action put into the margin row.
    pub(crate) put_in: Option<(u32, u64)>,
    /// `toSpot`: the action moved funds of the margin row out to the sender's own (not
    /// to rest in an order).
    pub(crate) moved_out: bool,
    /// The group the sender stood on, as it was before its position left it, where a
    /// cover had written the group's figure (`margin_enter`): what a deposit that reaches
    /// no higher figure leaves as it was (`margin_end`). Of this action alone; no row.
    pub(crate) stood: Option<Stood>,
}

/// THE GROUP A POSITION STOOD ON, AS IT WAS BEFORE THE POSITION LEFT IT: the step's key
/// and its row; and, where the position was the group's last and the row went, the units of
/// the group nobody answered for, which left the token's units with it, and the row as the
/// position left it (emptied).
#[derive(Clone)]
pub struct Stood {
    key: (u32, u32, i32),
    step: Step,
    gone: Option<(u128, Step)>,
}

/// The two moves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Move {
    ToMargin,
    ToSpot,
}

impl Run {
    fn pp(&self, mk: u32) -> PositionParams {
        self.m.s2.markets[&mk].params.pos
    }

    /// The row the sender's action pays from and is paid into.
    pub(crate) fn me(&self) -> Address {
        match self.x2.mg.mode {
            Some(mk) => Address::margin(&self.sender, mk),
            None => Address::spot(&self.sender),
        }
    }

    /// What the sender can hand over of `token`: a margin action borrows
    /// what its row lacks, and the loan's own tests bound it.
    pub(crate) fn funds(&self, token: u32) -> u128 {
        match self.x2.mg.mode {
            Some(_) => u128::MAX,
            None => self.spot(token) as u128,
        }
    }

    fn held(&self, mk: u32, token: u32) -> u64 {
        self.m
            .ledger
            .balance(&Address::margin(&self.sender, mk), token)
    }

    /// The token's `Debt` rows of a market: made with the market, or by its
    /// first clock step with the bit open.
    pub(crate) fn debt_rows(&mut self, mk: u32) {
        if !self.m.s2.is_open(BIT) {
            return;
        }
        let Some(m2) = self.m.s2.markets.get(&mk) else {
            return;
        };
        let rate = per_year(m2.params.pos.rate_initial_ppm);
        let (base, quote) = (self.m.markets[&mk].base, self.m.markets[&mk].quote);
        for token in [base, quote] {
            let now = self.time;
            self.m
                .s2
                .margin
                .debts
                .entry((mk, token))
                .or_insert_with(|| Debt {
                    sd: 0,
                    shares: 0,
                    rate,
                    rate_time: now,
                    time: now,
                    earned: 0,
                    residual: 0,
                    steps: 0,
                });
        }
    }

    /// The clock step's part: interest up to now, a step it brought to its
    /// line covered at that moment (part 3, `Run::gap`); then the rate's
    /// periods, from the pool as it then stands.
    pub(crate) fn margin_clock(&mut self, mk: u32) -> R<()> {
        if !self.m.s2.is_open(BIT) {
            return Ok(());
        }
        self.debt_rows(mk);
        let (now, f, pp) = (self.time, self.f(), self.pp(mk));
        let (base, quote) = (self.m.markets[&mk].base, self.m.markets[&mk].quote);
        let book = &self.m.s2.margin;
        let left = [base, quote]
            .iter()
            .map(|t| &book.debts[&(mk, *t)])
            .filter(|d| d.sd > 0)
            .map(|d| now.saturating_sub(d.time))
            .max()
            .unwrap_or(0);
        self.gap(mk, left)?;
        let (x, y) = (self.m.markets[&mk].x, self.m.markets[&mk].y);
        for (token, xd) in [(base, x), (quote, y)] {
            let d = self.m.s2.margin.debts.get_mut(&(mk, token)).expect("row");
            let (periods, counted_to) = rate_periods(now, d.rate_time, pp.rate_period, f);
            if periods > 0 {
                let limit = debt_limit(xd, pp.debt_limit_ppm);
                let at_limit = d.shares > 0 && limit.is_some_and(|l| ceil_atoms(d.sd) >= l);
                d.rate = catch_up(d.rate, utilisation(d.sd, xd), periods, at_limit, &pp, f);
                d.rate_time = counted_to;
            }
        }
        Ok(())
    }

    /// The start of the sender's own margin action in a market: the clock
    /// step, the pool as it stands, and its position off its step.
    pub(crate) fn margin_enter(&mut self, mk: u32, skip: Fault) -> R<()> {
        self.clock_step(mk)?;
        self.debt_rows(mk);
        let m = &self.m.markets[&mk];
        self.x2.mg.pool0.get_or_insert((m.x, m.y, m.k));
        if self.x2.mg.off.is_some() {
            return Ok(());
        }
        let key = (self.sender.clone(), mk);
        // THE HAND-OVER: the sender's position is brought to date first, and what its
        // margin row owes the pool's row is handed over, before anything of this action
        // reads the position or the row.
        // PLANTED (`skip`, one for each kind of action): the action goes on from the row
        // as it stands.
        let f = self.f();
        if !f.has(skip) {
            let sender = self.sender.clone();
            self.hand_over(&sender, mk)?;
        }
        // PLANTED (MgStepNotLeft): the step it stood on keeps counting it.
        let stays = f.has(Fault::MgStepNotLeft);
        let mut was = None;
        if let Some(p) = self.m.s2.margin.positions.get(&key).cloned() {
            let alarm = "fault: margin books";
            let book = &mut self.m.s2.margin;
            was = Some(book.ratio(mk, p.token, p.step, f));
            if !stays {
                let sk = (mk, p.token, p.step);
                let st = book
                    .steps
                    .get_mut(&sk)
                    .filter(|s| s.round == p.round)
                    .ok_or(alarm)?;
                // (The group as it stands, should a deposit leave him on it: `margin_end`.
                // Only where a cover wrote its figure: on the ladder's own figure a filing
                // puts him where he stood by itself.)
                let mut stood = (!st.ratio.is_zero()).then(|| Stood {
                    key: sk,
                    step: st.clone(),
                    gone: None,
                });
                st.units = st.units.checked_sub(p.units).ok_or(alarm)?;
                st.locked = st.locked.checked_sub(p.held).ok_or(alarm)?;
                st.held = st.held.checked_sub(p.held).ok_or(alarm)?;
                st.extra = st.extra.checked_sub(p.extra).ok_or(alarm)?;
                st.allow = st.allow.checked_sub(p.allow).ok_or(alarm)?;
                st.members -= 1;
                book.filed
                    .remove(&(mk, p.token, p.step, p.round, p.seen, key.0.clone()));
                if st.members == 0 {
                    // (The group's collateral was its last member's.)
                    if st.locked != 0 || st.held != 0 || st.extra != 0 || st.allow != 0 {
                        return no(alarm);
                    }
                    // WHAT THE ROUNDINGS LEFT OF THE GROUP'S UNITS (spare units no member
                    // had to answer for) leaves the token's units with the group: nothing
                    // leaves what is owed, so all who owe the token owe it between them.
                    // PLANTED (CaLeftoverKept): it stays in the token's units, nobody's.
                    let left = if f.has(Fault::CaLeftoverKept) {
                        0
                    } else {
                        st.units
                    };
                    let emptied = book.steps.remove(&sk).ok_or(alarm)?;
                    let debt = book.debts.get_mut(&(mk, p.token)).expect("row");
                    debt.shares = debt.shares.checked_sub(left).ok_or(alarm)?;
                    debt.steps -= 1;
                    if let Some(stood) = &mut stood {
                        stood.gone = Some((left, emptied));
                    }
                }
                self.x2.mg.stood = stood;
            }
        }
        self.x2.mg.off = Some((mk, was));
        Ok(())
    }

    /// A margin `take` or `placeLimit` begins: `margin not open` unless the
    /// bit is open and the mode is 1.
    pub(crate) fn margin_begin(&mut self, mk: u32, mode: u8, skip: Fault) -> R<()> {
        if !self.m.s2.is_open(BIT) || mode != 1 {
            return no(text::NOT_OPEN);
        }
        self.margin_enter(mk, skip)?;
        self.x2.mg.mode = Some(mk);
        Ok(())
    }

    /// Before the action hands over `need` of `token`: what the margin row
    /// lacks is lent by the pool's row. Answers the loan.
    pub(crate) fn margin_fund(&mut self, mk: u32, token: u32, need: u128) -> R<u64> {
        let f = self.f();
        // PLANTED (MgBorrowsAll): all that is handed over is lent, whatever the row holds.
        let held = if f.has(Fault::MgBorrowsAll) {
            0
        } else {
            self.held(mk, token) as u128
        };
        let Some(b) = need.checked_sub(held).filter(|b| *b > 0) else {
            return Ok(0);
        };
        let b = u64::try_from(b).map_err(|_| "overflow".to_string())?;
        let key = (self.sender.clone(), mk);
        if let Some(p) = self.m.s2.margin.positions.get(&key) {
            // PLANTED (MgOwesBoth): a second debt, in the other token.
            if p.token != token && !f.has(Fault::MgOwesBoth) {
                return no(text::OWES_OTHER);
            }
        }
        // PLANTED (MgMinBorrowOff): any loan.
        if b < self.pp(mk).min_borrow as u64 && !f.has(Fault::MgMinBorrowOff) {
            return no(text::BORROW_SMALL);
        }
        let to = Address::margin(&self.sender, mk);
        self.send(
            token,
            Address::pool(mk),
            to,
            b,
            Data::new(transfer::BORROW.0, mk),
        )?;
        Ok(b)
    }

    /// The loan's books (T `do_borrow`): `b` atoms of `token`, which were
    /// traded for `fetched` of the other.
    pub(crate) fn margin_lend(&mut self, mk: u32, token: u32, b: u64, fetched: u64) -> R<()> {
        if b == 0 {
            return Ok(());
        }
        let (f, now) = (self.f(), self.time);
        let d = self.m.s2.margin.debts.get_mut(&(mk, token)).expect("row");
        let n = loan_units(b, d.sd, d.shares, f).ok_or("overflow")?;
        if d.sd == 0 {
            d.time = now;
        }
        d.sd = d.sd.checked_add(fp(b)).ok_or("overflow")?;
        d.shares = d.shares.checked_add(n).ok_or("overflow")?;
        let key = (self.sender.clone(), mk);
        let p = self.m.s2.margin.positions.entry(key).or_insert(Position {
            token,
            ..Position::default()
        });
        p.units += n;
        p.principal = p.principal.checked_add(b).ok_or("overflow")?;
        // PLANTED (MgCostNotKept): the position's cost is not written.
        if !f.has(Fault::MgCostNotKept) {
            p.cost = p.cost.checked_add(fetched).ok_or("overflow")?;
        }
        let l = &mut self.x2.mg;
        l.lent.borrowed += b;
        l.loaned = true;
        Ok(())
    }

    /// The end of the sender's own margin action: the token owed that its
    /// margin row holds pays back; the position is filed again; T's tests.
    pub(crate) fn margin_end(&mut self, mk: u32) -> R<()> {
        let f = self.f();
        let key = (self.sender.clone(), mk);
        let Some(mut p) = self.m.s2.margin.positions.get(&key).cloned() else {
            return Ok(());
        };
        let m = self.m.markets[&mk].clone();
        let (d, c) = if p.token == m.base {
            (m.base, m.quote)
        } else {
            (m.quote, m.base)
        };
        let pp = self.pp(mk);
        let row = Address::margin(&self.sender, mk);
        // 1. The payment.
        let have = self.held(mk, d);
        let debt = self.m.s2.margin.debts[&(mk, d)].clone();
        let (mut repaid, mut paid_units) = (false, 0u128);
        if let Some((n, removed, pay)) = payment(p.units, debt.sd, debt.shares, have, f) {
            (repaid, paid_units) = (true, n);
            self.send(
                d,
                row.clone(),
                Address::pool(mk),
                pay,
                Data::new(transfer::REPAY.0, mk),
            )?;
            let debt = self.m.s2.margin.debts.get_mut(&(mk, d)).expect("row");
            debt.sd = debt.sd.checked_sub(removed).ok_or("fault: margin books")?;
            debt.shares = debt.shares.checked_sub(n).ok_or("fault: margin books")?;
            // PLANTED (MgResidualDropped): the rounding of the payment is booked nowhere.
            if !f.has(Fault::MgResidualDropped) {
                debt.residual += fp(pay) - removed;
            }
            // PLANTED (MgCostStaysAtPayment): what it cost stays as it was.
            if !f.has(Fault::MgCostStaysAtPayment) {
                p.principal -= paid_part(p.principal, n, p.units, f);
                p.cost -= paid_part(p.cost, n, p.units, f);
            }
            p.units -= n;
            self.x2.mg.lent.repaid += pay;
        }
        let (loaned, took_out) = (self.x2.mg.loaned, self.x2.mg.took_out);
        // 2. Nothing is owed any more.
        if p.units == 0 {
            self.m.s2.margin.positions.remove(&key);
            return Ok(());
        }
        // 3. Filed again, from the margin row alone.
        let mut collateral = self.held(mk, c);
        // PLANTED (MgRestCounted): what rests in the order is counted too.
        if let (true, Some((token, rests))) = (f.has(Fault::MgRestCounted), self.x2.mg.rested) {
            if token == c {
                collateral += rests;
            }
        }
        // THE ROUNDING ALLOWANCE: the collateral is counted `rounding_atoms` FEWER than
        // the row holds, and for `rounding_debt` atoms MORE than is owed (`extra` units:
        // what that many atoms are in units now, rounded up). Every test below reads the
        // step this files on, so each of them counts both.
        // PLANTED (RaAtomsNotCounted, RaDebtNotCounted): the one or the other is not.
        let cp = self.m.s2.markets[&mk].params.cover;
        let allow = if f.has(Fault::RaAtomsNotCounted) {
            0
        } else {
            cp.rounding_atoms as u64
        };
        let extra = {
            let debt = &self.m.s2.margin.debts[&(mk, d)];
            if cp.rounding_debt == 0 || debt.sd == 0 || f.has(Fault::RaDebtNotCounted) {
                0
            } else {
                w(fp(cp.rounding_debt as u64))
                    .mul(w(debt.shares))
                    .div_ceil(w(debt.sd))
                    .to_u128()
                    .ok_or("overflow")?
            }
        };
        let answers = p.units.checked_add(extra).ok_or("overflow")?;
        let counts = collateral.checked_sub(allow);
        let was = self.x2.mg.off.and_then(|(_, r)| r);
        // WHERE THE FILING PUTS IT: the step, and the collateral a unit that step counts;
        // or what the filing is refused with. Nothing is written yet.
        let target: R<(i32, W)> = 'filing: {
            let book = &self.m.s2.margin;
            // (Part 3, the coordinator's reading: where the ladder's step for the
            // collateral carries a ratio a cover wrote above it, the next one down that it
            // reaches.)
            let filed = counts
                .and_then(|c| file(answers, c, f))
                .and_then(|mut step| {
                    let collateral = counts.expect("it was there");
                    // PLANTED (CvFiledAtLadder): on the ladder's step whatever is written there.
                    let above = |step: i32| {
                        book.steps
                            .get(&(mk, d, step))
                            .filter(|s| !s.ratio.is_zero())
                            .is_some_and(|s| {
                                counted(answers, s.ratio).is_none_or(|c| c > collateral)
                            })
                    };
                    while !f.has(Fault::CvFiledAtLadder) && above(step) {
                        step -= LADDER_STRIDE;
                        if step < -LADDER_SPAN {
                            return None;
                        }
                    }
                    Some(step)
                });
            let Some(step) = filed else {
                break 'filing no(if loaned {
                    text::UNDER_OPENING
                } else if took_out {
                    text::IN_USE
                } else {
                    text::PAST_LINE
                });
            };
            let ratio = book.ratio(mk, d, step, f);
            let fresh = !book.steps.contains_key(&(mk, d, step));
            let occupied = book.debts[&(mk, d)].steps;
            // NO STEP IS FREE (the owner, 22 Dec): he JOINS THE NEAREST GROUP IN USE THAT
            // COUNTS LESS COLLATERAL THAN HE HAS: of the token's occupied steps, the one with
            // the most collateral a unit that his collateral still reaches (a step a cover in
            // part wrote is a step in use like any other, so they are compared by what they
            // count, not by their numbers). What he holds beyond what that group counts is
            // not counted and stays free to take out; the capacity and every test below are
            // the step's he joins. Only if every group in use counts more than he has is he
            // refused, and the refusal says how many atoms of collateral more join the lowest
            // of them. A walk of at most `stepsMax` rows. While a step is free nothing of
            // this runs.
            // (T refused a loan and a move down that needed a step past the cap, and let any
            // other filing take one: the cap was soft. Here EVERY filing that would need a
            // step past the cap joins a group in use, so the cap holds; and one that neither
            // borrows nor falls always reaches a group, its own.)
            // PLANTED (MgStepsMaxOff): the cap is not held. (JnAlways): he joins a group in
            // use though a step is free. (JnExtraLocked): only a loan joins; what else would
            // need a step is refused, so what he holds beyond his group's count cannot leave.
            let capped = occupied >= pp.steps_max && !f.has(Fault::MgStepsMaxOff);
            let always = f.has(Fault::JnAlways) && occupied > 0;
            if !(fresh && (capped || always)) {
                break 'filing Ok((step, ratio));
            }
            if !loaned && f.has(Fault::JnExtraLocked) {
                break 'filing Err(format!("{} 0", text::NEEDS_MORE));
            }
            let has = counts.expect("it was filed");
            let (mut joins, mut lowest): (Option<(i32, W)>, Option<W>) = (None, None);
            let mut above: Option<(i32, W)> = None;
            for ((_, _, at), st) in book.steps.range((mk, d, i32::MIN)..=(mk, d, i32::MAX)) {
                let r = if st.ratio.is_zero() {
                    rung(*at, f)
                } else {
                    st.ratio
                };
                if lowest.is_none_or(|l| r < l) {
                    lowest = Some(r);
                }
                if counted(answers, r).is_some_and(|c| c <= has) {
                    // PLANTED (JnLowest): the group that counts the least.
                    let nearer = if f.has(Fault::JnLowest) {
                        joins.is_none_or(|(_, j)| r < j)
                    } else {
                        joins.is_none_or(|(_, j)| r > j)
                    };
                    if nearer {
                        joins = Some((*at, r));
                    }
                } else if above.is_none_or(|(_, a)| r < a) {
                    above = Some((*at, r));
                }
            }
            // PLANTED (JnHigher): the nearest group whatever it counts, the one above him.
            if let (true, Some(up)) = (f.has(Fault::JnHigher), above) {
                joins = Some(up);
            }
            match joins {
                Some(joins) => Ok(joins),
                None => {
                    // PLANTED (JnFigureOff): the figure forgets the atoms no test counts.
                    let aside = if f.has(Fault::JnFigureOff) { 0 } else { allow };
                    let needs = lowest
                        .and_then(|l| counted(answers, l))
                        .and_then(|c| c.checked_add(aside))
                        .map_or(u64::MAX, |c| c.saturating_sub(collateral));
                    Err(format!("{} {needs}", text::NEEDS_MORE))
                }
            }
        };
        // FILED NO LOWER THAN A COVER LEFT HIM (the rulings of 22 Dec by the coordinator;
        // the tested design accepts every deposit and every payment back, and leaves its
        // member on his level). The figure a cover in part writes for a group is the line's
        // own, between two steps of the ladder: the ladder's step under it counts LESS
        // collateral a unit than the cover left him at, and stands under the raised line.
        // AN ACTION OF HIS OWN THAT BORROWS NOTHING AND TAKES NOTHING OUT (collateral put in;
        // a payment back by a move, by a margin take that buys the token owed, or by what a
        // cancel of his own margin order gives back; a claim) and that the filing would not
        // put on a figure ABOVE the one the cover wrote for the group he stood on LEAVES HIM
        // ON THAT GROUP:
        // - his units as they were: exactly as he stood (`stands_on`: the group's row as it
        //   was before he left it, his own row as his hand-over wrote it); what the action
        //   brought lies in his margin row, his own, counted for nothing until it reaches a
        //   step;
        // - fewer units (he paid back): he joins that group again AT ITS FIGURE with the
        //   units he has left, counted for exactly those (`back_on`, then the filing below
        //   at the group's key); the group's record changes by his change and nothing else.
        // Each only where his row holds what the group then counts for him. It does not
        // where a margin take spent collateral the group counts and what it bought pays
        // nothing back (less than one part in a million of what he owes), or pays back less
        // than it cost (bought dearer than the group's collateral a unit); nor where the
        // rounding allowance was raised since he was filed and the payment frees less than
        // the raise. There the ladder's answer stands, as before. No row, no index; a loan
        // and collateral taken out are filed as before.
        // PLANTED (DpOff): every action is filed by the ladder. (RpOff): only a deposit of
        // collateral is left so (the rule of 22 Dec, 08:30). (DpAnyAction): every action is
        // left so, a loan and a withdrawal too. (DpNeverUp): though it reaches a higher
        // figure. (DpAtomGained): with an atom he did not put in. (RpShortStays): after a
        // payment, though his row does not hold what the group counts for the units he has
        // left. (RpShortStands): with nothing paid back, though his row holds less than the
        // group counts for him.
        //
        // WHAT NO GROUP COUNTS MAY GO BACK TO HIS WALLET (the owner, 18 Dec: "margin to
        // wallet is also allowed on same invariants"; the ruling of 22 Dec by the
        // coordinator: in the tested design those atoms never left his wallet). A MOVE OUT
        // of the margin row (`toSpot`; from the spot row his own transfer takes it to his
        // wallet), in an action that borrows nothing and pays nothing back, LEAVES HIM ON THE GROUP HE STOOD ON AS HE STOOD wherever
        // his row still holds what his position counts: what left is then nothing that any
        // group counts, and nothing a hand-over of his is owed from (his hand-over was made
        // first, `margin_enter`). AS HE STOOD ALSO WHERE WHAT HIS ROW STILL HOLDS REACHES A
        // HIGHER FIGURE: the move brought him nothing, and what is counted for him, his step
        // and his group are exactly as before it; so the atoms may leave in any amounts up
        // to all of them, in one move or in several. One atom more is judged by the ladder,
        // as before.
        // PLANTED (OutOff): a move out is filed by the ladder whatever leaves (the rule
        // before). (OutCountedAtom): one atom that his position counts may leave too.
        // (OutLadderFirst): where the ladder's own step for what his row then holds is not
        // past the line, he is filed there. (OutUp): where his row still reaches a higher
        // figure he is filed there, as his other actions file him.
        let no_weaker = !(loaned || took_out);
        let deposit = self.x2.mg.put_in.is_some_and(|(token, _)| token == c) && !repaid;
        let out_alone = self.x2.mg.moved_out && !loaned && !repaid && !f.has(Fault::OutOff);
        let no_weaker_so = if f.has(Fault::RpOff) {
            no_weaker && deposit
        } else {
            no_weaker
        };
        let left_so = no_weaker_so || out_alone;
        let stood_ratio = self.x2.mg.stood.as_ref().map(|s| s.step.ratio);
        let ladder_first = out_alone
            && f.has(Fault::OutLadderFirst)
            && match &target {
                Ok((_, r)) if stood_ratio.is_some_and(|s| *r <= s) => {
                    let debt = &self.m.s2.margin.debts[&(mk, d)];
                    let slow = self.m.s2.markets[&mk].slow;
                    let ref_d = line_reserve(&m, slow, d == m.quote, f);
                    line_ok(debt.shares, debt.sd, *r, ref_d, m.k, m.fee_ppm, &pp)
                }
                _ => false,
            };
        let stood = self.x2.mg.stood.take();
        let (mut target, mut rejoined) = (target, false);
        if let (true, Some(stood)) = (
            (left_so || f.has(Fault::DpAnyAction)) && !f.has(Fault::DpOff) && !ladder_first,
            stood,
        ) {
            let higher = matches!(&target, Ok((_, r)) if *r > stood.step.ratio);
            let holds = if repaid {
                let needs = counted(answers, stood.step.ratio);
                counts.is_some_and(|c| needs.is_some_and(|n| n <= c)) || f.has(Fault::RpShortStays)
            } else {
                collateral >= p.held
                    || (!self.x2.mg.moved_out && f.has(Fault::RpShortStands))
                    || (out_alone && f.has(Fault::OutCountedAtom) && collateral + 1 >= p.held)
            };
            let as_stood = out_alone && !f.has(Fault::OutUp);
            if (!higher || as_stood || f.has(Fault::DpNeverUp)) && holds {
                // PLANTED (DpAtomGained): an atom of the pool's row is paid into his row.
                if f.has(Fault::DpAtomGained) {
                    self.send(
                        c,
                        Address::pool(mk),
                        row.clone(),
                        1,
                        Data::new(transfer::MOVE.0, mk),
                    )?;
                }
                if !repaid {
                    return self.stands_on(mk, d, &key.0, stood);
                }
                (target, rejoined) = (Ok(self.back_on(mk, d, stood)), true);
            }
        }
        let (step, ratio) = target?;
        let fell = was.is_some_and(|r| ratio < r);
        let book = &mut self.m.s2.margin;
        let sk = (mk, d, step);
        let round = book.round(mk, d, step);
        let fresh = !book.steps.contains_key(&sk);
        let debt = book.debts.get_mut(&(mk, d)).expect("row");
        let st = book.steps.entry(sk).or_insert_with(|| Step::made(round));
        // What of its own row is the group's: the collateral counted, and the atoms no
        // test counted.
        // PLANTED (RaNotLocked): the atoms no test counted are not the group's; they are
        // free to leave, and no cover finds them.
        let kept_aside = if f.has(Fault::RaNotLocked) { 0 } else { allow };
        // PLANTED (RpAtomKept): back on his group after a payment he is counted an atom
        // more than his units at its figure. (RpUnitsStay): the group keeps the units he
        // paid back.
        let over = (rejoined && f.has(Fault::RpAtomKept)) as u64;
        let locked = counted(answers, ratio)
            .and_then(|c| c.checked_add(kept_aside + over))
            .expect("it fits");
        (p.extra, p.allow) = (extra, kept_aside);
        st.units += p.units;
        if rejoined && f.has(Fault::RpUnitsStay) {
            st.units += paid_units;
        }
        st.locked += locked;
        st.held += locked;
        st.extra += extra;
        st.allow += kept_aside;
        st.members += 1;
        debt.steps += fresh as u32;
        let (shares, sd, step_units) = (debt.shares, debt.sd, st.units);
        // The row as its group now stands: up to date with all its covers.
        p.step = step;
        (p.round, p.kept, p.held, p.seen) = (st.round, st.kept, locked, st.covers);
        (p.bought, p.charged) = (st.bought, st.charged);
        book.filed
            .insert((mk, d, step, p.round, p.seen, key.0.clone()));
        book.positions.insert(key, p);
        // PLANTED (MgCollateralPooled): the counted collateral of a loan goes to the pool's row.
        if loaned && f.has(Fault::MgCollateralPooled) {
            self.send(
                c,
                row,
                Address::pool(mk),
                locked,
                Data::new(transfer::MOVE.0, mk),
            )?;
        }
        // 4. T's tests, against the pool BEFORE the action's own trade.
        // PLANTED (MgPoolAfterTrade): the pool as the trade left it.
        let (x0, y0, k0) = match self.x2.mg.pool0 {
            Some(p0) if !f.has(Fault::MgPoolAfterTrade) => p0,
            _ => (
                self.m.markets[&mk].x,
                self.m.markets[&mk].y,
                self.m.markets[&mk].k,
            ),
        };
        let pool = if d == m.base {
            Pool {
                xd: x0,
                xc: y0,
                k: k0,
            }
        } else {
            Pool {
                xd: y0,
                xc: x0,
                k: k0,
            }
        };
        let opening = || opening_ok(shares, sd, ratio, pool, m.fee_ppm, &pp, f);
        let full = || {
            // PLANTED (MgStepCapOff): a step holds any debt.
            !f.has(Fault::MgStepCapOff)
                && step_cap(
                    shares,
                    sd,
                    ratio,
                    step < -LADDER_TICKS,
                    pool,
                    pp.step_cap_ppm,
                )
                .is_some_and(|cap| owed(step_units, sd, shares) > cap)
        };
        let slow = self.m.s2.markets[&mk].slow;
        let past = || {
            let ref_d = line_reserve(&m, slow, d == m.quote, f);
            !line_ok(shares, sd, ratio, ref_d, m.k, m.fee_ppm, &pp)
        };
        // PLANTED (MgRepayHeldToOpening): what borrows nothing and takes nothing out is
        // held to the opening test too (under 1.25 nobody could then reduce by market).
        if !loaned && !took_out && f.has(Fault::MgRepayHeldToOpening) && !opening() {
            return no(text::UNDER_OPENING);
        }
        if loaned {
            if !opening() {
                return no(text::UNDER_OPENING);
            }
            // PLANTED (MgDebtLimitOff): any debt.
            if debt_limit(pool.xd, pp.debt_limit_ppm).is_some_and(|l| ceil_atoms(sd) > l)
                && !f.has(Fault::MgDebtLimitOff)
            {
                return no(text::DEBT_LIMIT);
            }
            if full() {
                return no(text::STEP_FULL);
            }
            if past() {
                return no(text::PAST_LINE);
            }
        } else if fell && took_out {
            // PLANTED (MgOutUntested): collateral leaves whatever it backs.
            if !opening() && !f.has(Fault::MgOutUntested) {
                return no(text::IN_USE);
            }
            if full() {
                return no(text::STEP_FULL);
            }
            if past() {
                return no(text::PAST_LINE);
            }
        } else if fell && full() {
            return no(text::STEP_FULL);
        }
        Ok(())
    }

    /// THE SENDER IS LEFT ON THE GROUP IT STOOD ON, AS IT STOOD (an action that pays nothing
    /// back and reaches no higher figure: a deposit, a claim, a move out of what no group
    /// counts; `margin_end`): what `margin_enter` took away is put back to the atom.
    /// The group's row as it was; the position's second key; and, where it was the group's
    /// last member and the row had gone, the units of the group nobody answers for back
    /// in the token's units. The position's own row was not written since its hand-over.
    fn stands_on(&mut self, mk: u32, token: u32, who: &str, stood: Stood) -> R<()> {
        let f = self.f();
        let out = self.x2.mg.moved_out;
        let book = &mut self.m.s2.margin;
        let key = (who.to_string(), mk);
        let p = book.positions.get_mut(&key).ok_or("fault: margin books")?;
        let mut st = stood.step;
        // PLANTED (DpAtomCounted): an atom of what he put in is counted as the group's.
        if f.has(Fault::DpAtomCounted) {
            p.held += 1;
            st.locked += 1;
            st.held += 1;
        }
        // PLANTED (DpSlackDropped): the atoms the group keeps for roundings are dropped.
        // (OutSlackDropped): by a move out of the margin row.
        if f.has(Fault::DpSlackDropped) || (out && f.has(Fault::OutSlackDropped)) {
            st.slack = 0;
        }
        book.filed
            .insert((mk, token, p.step, p.round, p.seen, key.0.clone()));
        if let Some((left, _)) = stood.gone {
            let debt = book.debts.get_mut(&(mk, token)).expect("row");
            // PLANTED (DpSpareNotBack): the units nobody answers for stay out.
            if !f.has(Fault::DpSpareNotBack) {
                debt.shares += left;
            }
            debt.steps += 1;
        }
        book.steps.insert(stood.key, st);
        Ok(())
    }

    /// THE GROUP THE SENDER STOOD ON IS THERE FOR IT TO JOIN AGAIN AT ITS FIGURE (a payment
    /// back that reaches no higher figure, `margin_end`): where the sender was its last
    /// member and the row had gone, the row is back as the sender left it, emptied, and the
    /// units of the group nobody answers for are back in the token's units. (The tested
    /// design keeps such a level, empty, for its member to join again at once at the same
    /// ratio.) Answers where the filing goes: the group's step and its figure.
    fn back_on(&mut self, mk: u32, token: u32, stood: Stood) -> (i32, W) {
        let f = self.f();
        let book = &mut self.m.s2.margin;
        if let Some((left, emptied)) = stood.gone {
            let debt = book.debts.get_mut(&(mk, token)).expect("row");
            // PLANTED (RpSpareNotBack): the units nobody answers for stay out.
            if !f.has(Fault::RpSpareNotBack) {
                debt.shares += left;
            }
            debt.steps += 1;
            book.steps.insert(stood.key, emptied);
        }
        (stood.key.2, book.ratio(mk, token, stood.key.2, f))
    }

    /// A margin take's end: the loan's books, then `margin_end`. `need`:
    /// what it handed over; `got`: what it received.
    pub(crate) fn margin_traded(
        &mut self,
        mk: u32,
        token: u32,
        b: u64,
        need: u128,
        got: u64,
    ) -> R<()> {
        let brought = fetched(got, b, need, self.f());
        self.margin_lend(mk, token, b, brought)?;
        self.margin_end(mk)
    }

    /// Before a margin order's transfers. `take`: what its part that trades at
    /// once hands over and receives; `offered`: what rests, at `at`. The
    /// margin row's own funds go to the trade first; the loan is made now
    /// for both parts. Answers the loan and what it will have fetched.
    pub(crate) fn margin_rest(
        &mut self,
        o: &crate::model::OrderInput,
        token: u32,
        take: (u128, u64),
        offered: u64,
        at: crate::math::Price,
    ) -> R<(u64, u64)> {
        if o.mode == 0 {
            return Ok((0, 0));
        }
        let (f, mk) = (self.f(), o.market);
        let held = self.held(mk, token) as u128;
        // PLANTED (MgOrderLoanAtFill): nothing is lent for the part that rests.
        let rests = if f.has(Fault::MgOrderLoanAtFill) {
            0
        } else {
            offered as u128
        };
        let b = self.margin_fund(mk, token, take.0 + rests)?;
        let (b_take, b_rest) = loan_split(b, take.0, held, f);
        // What the loan that trades fetched, and what the loan that rests will
        // fetch at the order's price.
        let brought = fetched(take.1, b_take, take.0, f)
            + fetched_at(b_rest, o.side, at, f).ok_or("overflow")?;
        // The margin row's own funds that rest are out of it.
        if offered > b_rest {
            self.x2.mg.took_out = true;
            self.x2.mg.rested = Some((token, offered - b_rest));
        }
        Ok((b, brought))
    }

    /// After a margin order's transfers: the loan's books, the filing, the tests.
    pub(crate) fn margin_posted(
        &mut self,
        o: &crate::model::OrderInput,
        token: u32,
        lent: (u64, u64),
    ) -> R<()> {
        if o.mode == 0 {
            return Ok(());
        }
        self.margin_lend(o.market, token, lent.0, lent.1)?;
        self.margin_end(o.market)
    }

    /// Before a claim or a cancel: the sender's own margin order's market.
    pub(crate) fn margin_order(&mut self, id: u64, skip: Fault) -> R<Option<u32>> {
        let Some(o) = self.m.orders.get(&id) else {
            return Ok(None);
        };
        if o.kind < KIND_MARGIN || o.owner != self.sender {
            return Ok(None);
        }
        let mk = o.market;
        self.margin_enter(mk, skip)?;
        Ok(Some(mk))
    }

    /// After it: what it brought pays back, and the position is filed again.
    pub(crate) fn margin_settled(&mut self, market: Option<u32>) -> R<()> {
        match market {
            Some(mk) => self.margin_end(mk),
            None => Ok(()),
        }
    }

    /// `toMargin`, `toSpot`.
    pub(crate) fn margin_move(&mut self, which: Move, mk: u32, token: u32, amount: u64) -> R<()> {
        if !self.m.s2.is_open(BIT) {
            // PLANTED (MarginOpen, stage 1's): the action is taken and does nothing.
            if self.f().has(Fault::MarginOpen) {
                return Ok(());
            }
            return no(text::NOT_OPEN);
        }
        let Some(m) = self.m.markets.get(&mk).cloned() else {
            return no("no market");
        };
        if token != m.base && token != m.quote {
            return no(text::NOT_THIS_MARKET);
        }
        if amount == 0 {
            return no("zero amount");
        }
        self.margin_enter(
            mk,
            match which {
                Move::ToMargin => Fault::CaInUnhanded,
                Move::ToSpot => Fault::CaOutUnhanded,
            },
        )?;
        let (spot, row) = (
            Address::spot(&self.sender),
            Address::margin(&self.sender, mk),
        );
        let data = Data::new(transfer::MOVE.0, mk);
        match which {
            Move::ToMargin => {
                if self.spot(token) < amount {
                    return no("insufficient funds");
                }
                self.send(token, spot, row, amount, data)?;
                self.x2.mg.put_in = Some((token, amount));
            }
            Move::ToSpot => {
                if self.held(mk, token) < amount {
                    return no("insufficient funds");
                }
                self.send(token, row, spot, amount, data)?;
                self.x2.mg.took_out = true;
                self.x2.mg.moved_out = true;
            }
        }
        self.margin_end(mk)
    }

    /// The market an action names, read before it runs (a cancel removes its order).
    pub(crate) fn margin_named(&self, action: &Action) -> Option<u32> {
        match action {
            Action::Take { market, .. }
            | Action::EnterPool { market, .. }
            | Action::EnterInProportion { market, .. }
            | Action::ExitPool { market, .. }
            | Action::CancelAll { market }
            | Action::ToMargin { market, .. }
            | Action::ToSpot { market, .. } => Some(*market),
            Action::PlaceLimit(o) => Some(o.market),
            Action::Cancel { order } | Action::Claim { order } => {
                self.m.orders.get(order).map(|o| o.market)
            }
            Action::Two(a) => a.market(),
            _ => None,
        }
    }
}

/// Events 11 and 10 of an action, from what changed: absolute values.
/// `accounts`: whose event 10 is sent, in this order (the covered, then the
/// sender).
pub fn events(
    before: &crate::model::Model,
    after: &crate::model::Model,
    accounts: &[String],
) -> (Vec<MarginEvent>, Vec<MarginEvent>) {
    let (was, is) = (&before.s2.margin, &after.s2.margin);
    let mut debts = vec![];
    let f = after.faults;
    for (key, d) in &is.debts {
        // PLANTED (MgDebtEventLate): only when the units changed.
        let late = f.has(Fault::MgDebtEventLate)
            && was.debts.get(key).is_some_and(|b| b.shares == d.shares);
        if was.debts.get(key) != Some(d) && !late {
            debts.push(MarginEvent::DebtChanged {
                market: key.0,
                token: key.1,
                sd: d.sd,
                shares: d.shares,
                rate: d.rate,
                rate_time: d.rate_time,
                time: d.time,
                earned: d.earned,
                residual: d.residual,
                steps: d.steps,
            });
        }
    }
    let mut positions = vec![];
    // The ratio written on the step a position stands on (0: none is).
    let written = |book: &Book, mk: u32, p: Option<&Position>| {
        p.and_then(|p| book.group(mk, p))
            .map_or(W::default(), |s| s.ratio)
    };
    for account in accounts {
        for (mk, m) in &after.markets {
            let row = Address::margin(account, *mk);
            let held =
                |l: &crate::ledger::Ledger| [l.balance(&row, m.base), l.balance(&row, m.quote)];
            let key = (account.clone(), *mk);
            let (p0, p1) = (was.positions.get(&key), is.positions.get(&key));
            // PLANTED (MgPositionEventSkipsMoves): only when the position's row changed.
            let rows = held(&before.ledger) == held(&after.ledger)
                || f.has(Fault::MgPositionEventSkipsMoves);
            let ratio = written(is, *mk, p1);
            if p0 == p1 && rows && written(was, *mk, p0) == ratio {
                continue;
            }
            let gone = Position::default();
            let p = p1.unwrap_or(&gone);
            positions.push(MarginEvent::PositionChanged {
                account: account.clone(),
                market: *mk,
                held: held(&after.ledger),
                token: p.token,
                units: p.units,
                step: p.step,
                principal: p.principal,
                cost: p.cost,
                ratio,
            });
        }
    }
    (debts, positions)
}

/// What must hold of this part's state (T `check::invariants`, its levels
/// and its pool; and custody: the counted collateral is in the person's row).
pub fn check_state(m: &crate::model::Model) -> Result<(), String> {
    let book = &m.s2.margin;
    // A group as its members add up: their true units, their `held`, what they keep once
    // brought to date, how many they are and how many of them a cover has left behind.
    #[derive(Default, Debug)]
    struct Sum {
        units: u128,
        held: u64,
        keeps: u64,
        members: u32,
        behind: u32,
        extra: u128,
        allow: u64,
    }
    let mut live: BTreeMap<(u32, u32, i32), Sum> = BTreeMap::new();
    let mut closed: BTreeMap<(u32, u32, i32, u32), Sum> = BTreeMap::new();
    let mut filed = std::collections::BTreeSet::new();
    for ((who, mk), p) in &book.positions {
        let Some(market) = m.markets.get(mk) else {
            return Err(format!("margin: a position of {who} in no market"));
        };
        if p.units == 0 {
            return Err(format!(
                "margin: {who} in market {mk} owes nothing and has a row"
            ));
        }
        let c = if p.token == market.base {
            market.quote
        } else {
            market.base
        };
        // (The ladder as it is, whatever is planted in the model's reading of it.)
        let now = book
            .now(*mk, p, Faults::NONE)
            .map_err(|e| format!("margin: {who} in market {mk} stands in no group ({e})"))?;
        // CUSTODY, and the pool's claim backed: what the row says is the group's, and so
        // all that the account may yet have to hand over, lies in its own margin row.
        let row = m.ledger.balance(&Address::margin(who, *mk), c);
        if row < p.held || now.owes > p.held {
            return Err(format!(
                "margin: custody: {who} in market {mk} is counted {} and its own row holds {row}",
                p.held
            ));
        }
        let s = match book.group(*mk, p) {
            Some(st) => {
                let s = live.entry((*mk, p.token, p.step)).or_default();
                s.behind += (p.seen < st.covers) as u32;
                s
            }
            None => closed.entry((*mk, p.token, p.step, p.round)).or_default(),
        };
        s.units += now.answers;
        s.held += p.held;
        s.keeps += now.keeps;
        s.members += 1;
        s.extra += p.extra;
        s.allow += p.allow;
        filed.insert((*mk, p.token, p.step, p.round, p.seen, who.clone()));
    }
    if live.len() != book.steps.len() {
        return Err("margin: a step nobody is filed on".into());
    }
    if closed.len() != book.closed.len() {
        return Err("margin: a closed group nobody stands in".into());
    }
    if filed != book.filed {
        return Err("margin: the positions' second key does not say what the rows say".into());
    }
    // What the pool's row is owed, as the groups add up.
    let mut owed: BTreeMap<(u32, u32), i128> = BTreeMap::new();
    let other = |mk: u32, token: u32| {
        let market = &m.markets[&mk];
        if token == market.base {
            market.quote
        } else {
            market.base
        }
    };
    for (key, st) in &book.steps {
        let s = &live[key];
        // THE GROUP'S RECORD BOUNDS ITS MEMBERS: their true units add up to no more than
        // the step's; what they keep counted to no more than `locked`; and while nobody
        // is behind `locked` is their sum.
        let adds = s.held == st.held
            && s.members == st.members
            && s.behind == st.behind
            && s.extra == st.extra
            && s.allow == st.allow
            && s.units <= st.units
            && s.keeps <= st.locked
            && (st.behind != 0 || (st.locked == st.held && st.slack == 0));
        if !adds || st.kept.is_zero() || st.kept > kept_one() {
            return Err(format!(
                "margin: step {key:?} does not add up: {st:?} against {s:?}"
            ));
        }
        *owed.entry((key.0, other(key.0, key.1))).or_default() +=
            st.held as i128 - st.locked as i128;
    }
    for (key, cl) in &book.closed {
        let s = &closed[key];
        if s.members != cl.members || s.units > cl.units || s.keeps > cl.left {
            return Err(format!(
                "margin: closed group {key:?} does not add up: {cl:?} against {s:?}"
            ));
        }
        if book
            .steps
            .get(&(key.0, key.1, key.2))
            .is_some_and(|st| st.round <= key.3)
        {
            return Err(format!(
                "margin: closed group {key:?}: the step's round is not after it"
            ));
        }
        *owed.entry((key.0, other(key.0, key.1))).or_default() += s.held as i128 - cl.left as i128;
    }
    for key in owed.keys().chain(book.owed.keys()) {
        let (adds, says) = (owed.get(key).copied().unwrap_or(0), book.owed(key.0, key.1));
        if adds != says {
            return Err(format!(
                "margin: owed to the pool {key:?}: the groups add up to {adds}, the book says {says}"
            ));
        }
    }
    let mut units: BTreeMap<(u32, u32), u128> = BTreeMap::new();
    for (key, st) in &book.steps {
        *units.entry((key.0, key.1)).or_default() += st.units;
    }
    for (key, d) in &book.debts {
        let steps = book
            .steps
            .range((key.0, key.1, i32::MIN)..=(key.0, key.1, i32::MAX))
            .count();
        if units.get(key).copied().unwrap_or(0) != d.shares || steps as u32 != d.steps {
            return Err(format!(
                "margin: debt {key:?}: units or steps do not add up"
            ));
        }
        if (d.shares == 0) != (d.sd == 0) {
            return Err(format!(
                "margin: debt {key:?}: {} owed with {} units",
                d.sd, d.shares
            ));
        }
        if (d.sd as i128 - d.earned as i128 - d.residual as i128) & ((1 << FP) - 1) != 0 {
            return Err(format!(
                "margin: debt {key:?}: what is lent is no whole number of atoms"
            ));
        }
        if !m.s2.markets.contains_key(&key.0) {
            return Err(format!("margin: debt {key:?} of no market"));
        }
        // (No state says where a rate must stand: `setParams` may lower
        // the ceiling under a standing rate, or raise the floor over it,
        // and the rate then comes inside by the rule's own steps. What an
        // action may do to a rate is held in `check2::check_step`.)
    }
    crate::cover::check_state(m)
}
