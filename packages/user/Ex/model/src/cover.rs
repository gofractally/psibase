//! Margin, part 3: forced covers, and no chase after one. THE DECLARED SHAPES
//! (CONTRACT-NOTES.md, "MARGIN PART 3: THE DECLARED SHAPES"): the parameters,
//! the one new row, the events, what the answers gain, the read for the
//! trader's line, the transfers and the alarm texts. The service and the page
//! are built from this file's types and that section's words.
//!
//! No action is added. A cover is made INSIDE an action somebody sends anyway,
//! before that action's own effect, as the tested model ("T") makes it
//! (`T/model/r4.rs` `r4_covers`, `r4_cover_part`; `T/model.rs` `cover`,
//! `catch_up_gap`). Nobody signs unasked: there is no keeper and no timer.

use crate::math::Pair;

// ----- the parameters --------------------------------------------------------

/// What this part appends to `MarginParams`, AFTER part 2's fifteen, in this
/// order. Every field is a u32. Event 16 carries them in this order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CoverParams {
    /// T `min_order` as `r4_least` reads it: the least debt a cover in part
    /// buys, atoms. A smaller part is raised to it (or to the whole step).
    pub cover_min: u32,
    /// T `nochase_window`, seconds: for this long after a cover bought from
    /// the pool, the price a trade back sells at stays where it was and falls
    /// in a straight line to the pool's. 0: no chase is off.
    pub chase_window: u32,
}

impl Default for CoverParams {
    /// T's figures (`Params::r4()`).
    fn default() -> CoverParams {
        CoverParams {
            cover_min: 10_000,
            chase_window: 600,
        }
    }
}

impl CoverParams {
    /// Every field under its schema name (camel case), in the declared order.
    pub fn fields(&self) -> [(&'static str, u64); 2] {
        [
            ("coverMin", self.cover_min as u64),
            ("chaseWindow", self.chase_window as u64),
        ]
    }

    /// Sets one field by its schema name. False: no such field.
    pub fn set(&mut self, name: &str, v: u32) -> bool {
        let slot = match name {
            "coverMin" => &mut self.cover_min,
            "chaseWindow" => &mut self.chase_window,
            _ => return false,
        };
        *slot = v;
        true
    }

    /// Rule 21's `bad params` for these fields: every value is allowed.
    pub fn valid(&self) -> bool {
        true
    }
}

/// T `r4_covers`: the most rounds of covers one action makes for a market
/// before its own effect, `2 * stepsMax + ROUNDS_MORE`. While more than
/// `ROUNDS_WHOLE` rounds are left a due step is covered in part where that
/// can be done; in the last rounds, whole.
pub const ROUNDS_MORE: u32 = 8;
pub const ROUNDS_WHOLE: u32 = 4;
/// T `DEN`: a cover in part takes `n / GRAIN` of every position on the step,
/// the least `n` that brings the step back inside its line.
pub const GRAIN: u64 = 1 << 20;

// ----- the rows --------------------------------------------------------------

/// NO CHASE (T `NoChase`). Keyed by (market, token): `token` is the token a
/// cover BOUGHT from the pool, which is the token a trade back hands the
/// pool. Written by a cover that bought from the pool and moved its price.
/// A row older than `chaseWindow` says nothing and may stand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chase {
    /// The pool's price before the cover, as `clock::lq` (log2 of quote a
    /// base, Q32); or the price still standing from an earlier cover, where
    /// that is further from the pool's.
    pub top: i64,
    /// The pool's price after the cover.
    pub low: i64,
    /// When: the block time of the action that made the cover.
    pub since: u32,
}

// THE OTHER ROWS ARE PART 2's, unchanged in shape: `Position`, `Step`, `Debt`.
// What a cover writes in them:
// - `Step.ratio`: after a cover in part, the exact collateral a unit the
//   step's positions are left with (T `r4_cover_part`); the step keeps its
//   number. 0 again when the step is next made by a filing.
// - `Position.units`, `principal`, `cost`: cut pro rata, as a payment cuts them.
// - `Debt.residual` of the token SOLD gains what the cover's rounding left
//   (T `residual` and `surplus_dust` of that token), whole atoms.
// THE INDEX the cover reads: `Step` by (market, token owed, step), at most
// `stepsMax` rows a token; and `Position` by a SECOND KEY
// (market, token owed, step, account): the members of one step, in order.

// ----- the events ------------------------------------------------------------

/// Events 7, 13 and 15. In the fixed order of one action 7 follows 8 (the
/// clock it belongs to), 13 follows 11 (the debt it paid), 15 stands right
/// before 10 (the position it left):
/// 0, 16, 8, 7, 12, 1, 9, 11, 13, 2, 4, 3, 15, 10, 14, 5, 6, 17.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CoverEvent {
    /// 7, to everybody: the `Chase` row a cover wrote, whole.
    ChaseChanged {
        market: u32,
        token: u32,
        top: i64,
        low: i64,
        since: u32,
    },
    /// 13, to everybody: one for each purchase a cover made (T `Batch`): the
    /// due steps of one token, covered together at one price. In the order
    /// made. No step and no account is named.
    CoverMade {
        market: u32,
        /// The token owed, which the cover bought.
        token: u32,
        /// 0: interest alone made it due inside the gap since the last
        /// block (`time` is that moment); 1: due at the clock step's new
        /// average; 2: due by what the sender's action does.
        cause: u8,
        time: u32,
        /// Atoms of the token owed that were bought and paid back.
        bought: u64,
        /// Atoms of the other token it cost the covered, the fee in it, the
        /// charge not.
        sold: u64,
        /// The market's fee on the purchase (T: a cover pays the base fee).
        fee: u64,
        /// The charge (`penaltyPpm` of what each step paid), atoms of the
        /// token sold, to the pool's fee pot.
        charge: u64,
        /// Of `bought`: from the pool; the rest was bought from resting
        /// orders at their own prices, but for `crossed`.
        from_pool: u64,
        /// Of `bought`: paid by the collateral of the covers of the OTHER
        /// token made in the same round, at the pool's price before them
        /// (T `crossed`). Whole covers of both tokens only.
        crossed: u64,
        /// The part of each covered position that was covered, in ppm, at
        /// least 1; 0: the steps were covered whole.
        part_ppm: u32,
        /// How many positions were covered.
        accounts: u32,
    },
    /// 15, to the account only: one for each position a cover touched, in
    /// the order covered (a `CoverMade` at a time; in it, steps ascending;
    /// on a step, by `Position`'s second key). Event 10 for the same account
    /// follows in the action and says the position left.
    Covered {
        account: String,
        market: u32,
        /// The token owed.
        token: u32,
        /// Atoms of the other token that left the account's margin row, the
        /// charge in it.
        sold: u64,
        /// Atoms of the token owed the account owes less.
        repaid: u64,
        /// The account's part of the charge, atoms of the token sold.
        charge: u64,
    },
}

impl CoverEvent {
    pub fn number(&self) -> u8 {
        match self {
            CoverEvent::ChaseChanged { .. } => 7,
            CoverEvent::CoverMade { .. } => 13,
            CoverEvent::Covered { .. } => 15,
        }
    }
}

// EVENT 10 (`positionChanged`, part 2's, its shape unchanged) is now sent for
// every account whose margin rows or position the action changed: each
// covered account once, in the order of its first event 15, then the sender
// if it was not among them. Absolute values, as before.

// ----- the answers -----------------------------------------------------------

/// What the answers of `take` and `placeLimit` gain AFTER part 2's `repaid`:
/// how many covers (events 13) the action made before its own effect, in any
/// mode. Every other action says it by its events alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Covers {
    pub covers: u32,
}

// ----- the read --------------------------------------------------------------

/// THE TRADER'S LINE, "forced-cover price and time": the read
/// `coverLine(account, market)` answers this for one who owes, from the same
/// test the cover uses (`margin::line_ok`), so that no page works it out.
/// A read: no clock step, nothing written. The prices are of the SLOW
/// AVERAGE (event 8), never of the pool's own price: a cover is due when the
/// average passes `at`, falling for one who owes quote, rising for one who
/// owes base.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CoverLine {
    /// The token owed.
    pub token: u32,
    /// The price at which some collateral is sold, as the two reserves of a
    /// pool of the market's kept product standing at it: `quote / base`. The
    /// reserve of the token owed is exact (the least at which the position's
    /// step still holds, with all interest up to the read's time counted);
    /// the other is the product over it, rounded down.
    pub at: Pair,
    /// The same a day on, the stored rate standing and nothing else moving:
    /// how the price comes nearer with the interest.
    pub in_a_day: Pair,
    /// When interest alone makes the cover due, the average, the pool and
    /// the rate standing: chain time. 0: not within a year of the read.
    pub due_at: u32,
}

// ----- the transfers ---------------------------------------------------------

pub mod transfer {
    /// A forced cover, every transfer of it naming the market (`mk`) and
    /// nothing else: each covered account's margin row to the pool's row
    /// (what the cover took of its collateral: the purchase, the fee, the
    /// charge, the rounding); and, where the cover bought from resting
    /// orders, the pool's row to the market's PAID row (what the orders are
    /// paid) and each order level's row to the pool's row (the token owed).
    pub const COVER: (&str, &str) = ("cover", "Forced cover");
}

// ----- the texts -------------------------------------------------------------

pub mod text {
    //! No text of this part is a refusal a person meets for a cover: a cover
    //! is never refused and never stops the action that makes it (T "a cover
    //! at the covered's cost is never refused"). The sender's own action is
    //! refused only for itself, with part 2's `under the maintenance margin`
    //! (T "the action leaves its own position past the edge").
    //!
    //! Part 2's `a cover is due and part 3 is not built` is gone.
    //!
    //! T's refusals of a cover IN PART are never seen: where one would be
    //! given the step is covered whole instead (T "partial: no such level",
    //! "partial: nothing to cover", "partial: the market cannot supply the
    //! cover", "partial: the level cannot pay for the cover", "partial:
    //! nothing would be left", "partial: the cover would lower the level's
    //! ratio").

    /// ALARMS (a failed test wherever one is met, never a figure): a whole
    /// cover that the step's collateral does not pay in full (T books
    /// `Loss` "a level's collateral did not pay its cover") ...
    pub const SHORT: &str = "fault: cover short";
    /// ... or that the pool and the orders cannot supply (T books `Loss`
    /// "the market could not supply the cover").
    pub const UNSUPPLIED: &str = "fault: cover unsupplied";
}
