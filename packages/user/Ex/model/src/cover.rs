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
/// (`sweep`, the third, came with the covers by the group's record, 22 Dec;
/// `collect_most`, the last, with the collection an action makes for its own
/// payment, the same day.)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CoverParams {
    /// T `min_order` as `r4_least` reads it: the least debt a cover in part
    /// buys, atoms. A smaller part is raised to it (or to the whole step).
    pub cover_min: u32,
    /// T `nochase_window`, seconds: for this long after a cover bought from
    /// the pool, the price a trade back sells at stays where it was and falls
    /// in a straight line to the pool's. 0: no chase is off.
    pub chase_window: u32,
    /// COLLECTION: the most positions any action that names the market hands
    /// over for, of those a cover has touched and nobody has brought to date
    /// (`Run::collect`). Not T's: a cover writes its group's record alone, and
    /// what its members owe the pool's row is collected by their own next
    /// actions and, so that no claim stays open for ever, by everybody's.
    /// 0: by their own actions alone. At most `SWEEP_MOST`. The default is 1 (the owner,
    /// 22 Dec: "each order that comes in should process one covering claim").
    pub sweep: u32,
    /// THE ROUNDING ALLOWANCE, collateral side (22 Dec): every test of "enough
    /// collateral" (the filing, and so the opening test, every take-out, every
    /// pay-back and the line itself) counts this many atoms FEWER than the
    /// margin row holds. They stay locked with the position, in its own row,
    /// and a cover may spend them: what a cover's own roundings cost (the
    /// purchase, the fee and the shares of a batch each round up a whole atom)
    /// is then there before the line is reached. 0: none (T's own figures).
    pub rounding_atoms: u32,
    /// THE ROUNDING ALLOWANCE, debt side: the same tests count this many atoms
    /// MORE than the position owes. A cover buys the debt rounded up to a
    /// whole atom, and where one atom of the token owed is worth many of the
    /// collateral no fixed count of collateral atoms pays for that. 0: none.
    pub rounding_debt: u32,
    /// COLLECTION FOR A PAYMENT (the owner's fourth condition, 22 Dec): the most
    /// positions ONE action hands over for, the `sweep` of every action among
    /// them, so that the pool's row, or the row the orders are paid from, holds
    /// what the action's own payment needs (`Run::collected`). An action collects
    /// only as many as it needs. Reached with the row still short: `Run::at_the_most`.
    /// 0: an action collects nothing for its payment. At most `COLLECT_MOST`.
    pub collect_most: u32,
}

/// The most `sweep` may be (rule 21's `bad params`): what one action is ever
/// asked to hand over for besides its own sender.
pub const SWEEP_MOST: u32 = 16;
/// The most either rounding allowance may be (rule 21's `bad params`): an
/// allowance is for roundings, a few atoms; nobody sets a margin with it.
pub const ROUNDING_MOST: u32 = 1_000;
/// The most `collect_most` may be (rule 21's `bad params`): the work one action
/// can be asked to do for its own payment.
pub const COLLECT_MOST: u32 = 256;

impl Default for CoverParams {
    /// T's figures (`Params::r4()`).
    fn default() -> CoverParams {
        CoverParams {
            cover_min: 10_000,
            chase_window: 600,
            sweep: 1,
            rounding_atoms: 3,
            rounding_debt: 1,
            collect_most: 64,
        }
    }
}

impl CoverParams {
    /// Every field under its schema name (camel case), in the declared order.
    pub fn fields(&self) -> [(&'static str, u64); 6] {
        [
            ("coverMin", self.cover_min as u64),
            ("chaseWindow", self.chase_window as u64),
            ("sweep", self.sweep as u64),
            ("roundingAtoms", self.rounding_atoms as u64),
            ("roundingDebt", self.rounding_debt as u64),
            ("collectMost", self.collect_most as u64),
        ]
    }

    /// Sets one field by its schema name. False: no such field.
    pub fn set(&mut self, name: &str, v: u32) -> bool {
        let slot = match name {
            "coverMin" => &mut self.cover_min,
            "chaseWindow" => &mut self.chase_window,
            "sweep" => &mut self.sweep,
            "roundingAtoms" => &mut self.rounding_atoms,
            "roundingDebt" => &mut self.rounding_debt,
            "collectMost" => &mut self.collect_most,
            _ => return false,
        };
        *slot = v;
        true
    }

    /// Rule 21's `bad params` for these fields: any least cover and any window;
    /// `sweep` at most `SWEEP_MOST`; the two allowances at most `ROUNDING_MOST`;
    /// `collect_most` at most `COLLECT_MOST`.
    pub fn valid(&self) -> bool {
        self.sweep <= SWEEP_MOST
            && self.rounding_atoms <= ROUNDING_MOST
            && self.rounding_debt <= ROUNDING_MOST
            && self.collect_most <= COLLECT_MOST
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

/// THE READ of a market's chase rows (`market(id) { chase { token top low since } }`): by
/// the key (market, token), the base token's first; none, one or two. A row whose window
/// has ended is answered like any other (the reader tests `since + chaseWindow`), so that a
/// plugin that loads holds what one that heard event 7 holds.
pub fn chase_rows(m: &crate::model::Model, market: u32) -> Vec<(u32, Chase)> {
    let (Some(mk), Some(m2)) = (m.markets.get(&market), m.s2.markets.get(&market)) else {
        return vec![];
    };
    [mk.base, mk.quote]
        .into_iter()
        .filter_map(|token| Some((token, *m.s2.margin.chases.get(&(market, token))?)))
        // PLANTED (ChaseReadDropsEnded): a row whose window has ended is left out.
        .filter(|(_, c)| {
            !m.faults.has(Fault::ChaseReadDropsEnded)
                || c.since as u64 + m2.params.cover.chase_window as u64 > m2.time as u64
        })
        .collect()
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
/// (13 before 3: an action's covers are made before its own trade, and their
/// numbers on the tape are the lower.)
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
        /// 0: made INSIDE THE GAP since the last block, at `time`: the gap's
        /// first second where the average, moved over the gap, already has
        /// the group past its line, or the later second at which interest
        /// brought it there; 1: at the clock step after the gap; 2: before
        /// the sender's action, which would have brought it past its line.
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
        /// THE COVER'S NUMBER ON THE TAPE (21 Dec; the last field): the
        /// block's number << 32 | the number of this row in the block, in the
        /// one sequence trades and covers share (`traded.seq`). The ring keeps
        /// the cover's row under it (src/tape.rs).
        seq: u64,
    },
    /// 15, to the account only. SENT BY THE HAND-OVER, not by the cover: by
    /// the action that brings the account's position to date (its own next
    /// action in the market, or another's that collects it), ONE for all the
    /// covers of its group since it was last brought to date, in the order
    /// handed over. Event 10 for the same account follows in the action and
    /// says the position left. (A cover itself sends event 13 and nothing to
    /// any account: a page that hears 13 for its market and token reads its
    /// position again, `Model::position`.)
    Covered {
        account: String,
        market: u32,
        /// The token owed.
        token: u32,
        /// Atoms of the other token that leave the account's margin row in
        /// this action, the charge in it: the one transfer of the hand-over.
        sold: u64,
        /// Atoms of the token owed the account owes less.
        repaid: u64,
        /// The account's part of the charge, atoms of the token sold.
        charge: u64,
        /// How many covers of the account's group this one event says (at
        /// least 1): all since the position was last brought to date.
        covers: u32,
        /// The last of them: its own time (event 13's `time`) and its number
        /// on the tape (event 13's `seq`). NOT the time or the number of the
        /// action that sends this event.
        time: u32,
        seq: u64,
    },
    /// 18, to the account only: WHAT A CLAIM LEFT UNPAID ON AN ORDER (`Order.unpaid`),
    /// whenever it changes; the absolute value. Sent by the claim that was paid in
    /// part (the row the orders are paid from did not hold all of it, covered
    /// borrowers being behind) and by the claim that pays the rest (0). After the
    /// order's event 4.
    OrderUnpaid {
        account: String,
        order: u64,
        market: u32,
        unpaid: u64,
    },
}

impl CoverEvent {
    pub fn number(&self) -> u8 {
        match self {
            CoverEvent::ChaseChanged { .. } => 7,
            CoverEvent::CoverMade { .. } => 13,
            CoverEvent::Covered { .. } => 15,
            CoverEvent::OrderUnpaid { .. } => 18,
        }
    }
}

// EVENT 10 (`positionChanged`, part 2's) is now sent for every account whose
// margin rows or position the action changed: each covered account once, in
// the order of its first event 15, then the sender if it was not among them.
// Absolute values, as before. IT GAINS ONE TRAILING FIELD, `ratio`: the
// collateral a unit of the group the position stands in, where a cover in
// part wrote it (`Step.ratio`); 0: the ladder's own figure of `step`.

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
/// (`Model::cover_line`.) Beside it the read `coverLineAfter(account, market,
/// the action)`: the same of the state the action would leave, or the
/// action's refusal (`Model::cover_line_after`).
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

/// WHAT THE READ `coverLineAfter` ANSWERS of an action that would not be refused
/// (`Model::cover_line_after`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineAfter {
    /// The action WOULD BE DONE: the sender's line of the state it would leave (none:
    /// he would owe nothing).
    Line(Option<CoverLine>),
    /// The action WOULD COLLECT ONLY (settled 25 Dec; `Run::at_the_limit`): at the
    /// most it may collect it would be accepted as a collection only, handing over for
    /// this many positions now, at least one. NO LINE is answered: none is the line
    /// after what was asked, which would not be done.
    Collects(u32),
}

/// ALL THAT THE COVER RULE READS for one position's forced-cover price, so
/// that whoever holds these figures (the service's read, a client's picture
/// of the market) asks [`forced_cover`] and works nothing out.
///
/// IT IS NOT THE POSITION'S OWN COLLATERAL OR DEBT. The rule (`margin::line_ok`,
/// T `r4_failing_levels`) tests a STEP against the pool as it would stand
/// once ALL that is owed of the token had been bought back from it. So the
/// price moves when OTHERS borrow or repay that token (`sd`, `shares`), and
/// when a cover in part writes a new figure on the step (`ratio`): the
/// answer is of the market as it stands, not a property of the position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LineOf {
    /// The token owed is the market's quote (one who bought on a loan); or
    /// its base (one who sold).
    pub quote_owed: bool,
    /// THE STEP's collateral a unit (`MarginBook::ratio`): what a cover in
    /// part wrote on the step the position is filed on (event 10's `ratio`),
    /// or else the ladder's figure of that step's number (`margin::rung`).
    /// Shared by all filed on the step.
    pub ratio: W,
    /// THE TOKEN'S WHOLE DEBT ROW (event 11): the units of all positions,
    /// all that is owed (atoms times 2^32), the stored rate, and the time up
    /// to which interest is in `sd`.
    pub shares: u128,
    pub sd: u128,
    pub rate: u128,
    pub since: u32,
    /// THE MARKET: its kept product, its fee, its position parameters.
    pub k: u128,
    pub fee_ppm: u32,
    pub params: margin::PositionParams,
    /// The reserve of the token owed that a pool of product `k` holds at the
    /// SLOW AVERAGE (event 8): `margin::ref_reserve(k, slow, quote_owed)`.
    /// Read by `due_at` alone.
    pub average_reserve: u64,
}

/// THE FORCED-COVER PRICE of one position, and when interest alone reaches it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ForcedCover {
    /// The pool standing at the price where the first forced cover of the
    /// step begins, as its two reserves (the price is `quote / base`): the
    /// reserve of the token owed is the least at which the step still holds,
    /// all interest up to `time` counted; the other is the product over it,
    /// rounded down. It is a price of the SLOW AVERAGE, not of the last
    /// trade: the cover is due when the average passes it, falling for one
    /// who owes quote, rising for one who owes base.
    pub at: Pair,
    /// The same a day on, the stored rate standing and nothing else moving.
    pub in_a_day: Pair,
    /// The chain time at which interest alone makes the cover due, the
    /// average and the rate standing. `time`: it is due now. None: not
    /// within what a u32 of seconds holds.
    pub due_at: Option<u32>,
}

impl LineOf {
    /// All that is owed at `t`, the stored rate standing.
    fn owed_at(&self, t: u32, f: crate::fault::Faults) -> u128 {
        let more = margin::interest(self.sd, self.rate, t.saturating_sub(self.since), f);
        self.sd.saturating_add(more)
    }
    /// The rule's own test: the step holds with the pool's reserve of the
    /// token owed at `r`.
    fn holds(&self, sd: u128, r: u64) -> bool {
        margin::line_ok(
            self.shares,
            sd,
            self.ratio,
            r,
            self.k,
            self.fee_ppm,
            &self.params,
        )
    }
    /// The pool standing where the step still just holds at `t`: the test
    /// turned round.
    fn pool_at(&self, t: u32, f: crate::fault::Faults) -> Pair {
        let sd = self.owed_at(t, f);
        let (mut lo, mut hi) = (0u64, u64::MAX);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.holds(sd, mid) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        // PLANTED (CvLineOff): one atom under it.
        let r = lo - f.has(Fault::CvLineOff) as u64;
        let other = (self.k / r.max(1) as u128).min(u64::MAX as u128) as u64;
        if self.quote_owed {
            Pair {
                base: other,
                quote: r,
            }
        } else {
            Pair {
                base: r,
                quote: other,
            }
        }
    }
}

/// THE FORCED-COVER PRICE: the cover rule's own test (`margin::line_ok`)
/// turned round, for the step and the market `of` describes, at chain time
/// `time`. Pure: nothing but its arguments is read. `Model::cover_line` (the
/// read `coverLine`) answers with the same figures, and so does a client that
/// holds the same rows. None: nothing is owed, or no price brings a cover
/// (the step holds with nothing left in the pool).
pub fn forced_cover(of: &LineOf, time: u32, f: crate::fault::Faults) -> Option<ForcedCover> {
    let line = line(of, time, f);
    let r = if of.quote_owed {
        line.at.quote
    } else {
        line.at.base
    };
    (of.sd > 0 && of.shares > 0 && r > 0).then_some(line)
}

/// The figures themselves, whatever is owed.
fn line(of: &LineOf, time: u32, f: crate::fault::Faults) -> ForcedCover {
    let due = |t: u32| !of.holds(of.owed_at(t, f), of.average_reserve);
    let due_at = if due(time) {
        Some(time)
    } else if !due(u32::MAX) {
        None
    } else {
        let (mut lo, mut hi) = (time, u32::MAX);
        while lo + 1 < hi {
            let mid = lo + (hi - lo) / 2;
            if due(mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        Some(hi)
    };
    ForcedCover {
        at: of.pool_at(time, f),
        in_a_day: of.pool_at(time.saturating_add(86_400), f),
        due_at,
    }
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

    /// THE REFUSALS AT THE MOST (the owner's fourth condition, 22 Dec): a
    /// payment needs more than the pool's row, or the row the orders are paid
    /// from, holds while covered borrowers are behind, and the most hand-overs
    /// one action may make (`collectMost`) have not brought the row enough.
    /// THE REFUSED ACTION LEAVES NOTHING, the hand-overs it made among it.
    /// (`Run::at_the_most` says which of the two.)
    ///
    /// The pool's row holds something after them: a smaller payment goes.
    pub const TOO_LARGE: &str =
        "order too large to fill in one go right now: a smaller one will go";
    /// The row holds nothing after them (every hand-over went to the orders
    /// first), or the row is the one the orders are paid from.
    pub const COLLECTING: &str =
        "pool is still collecting from covered borrowers: try again shortly";
    /// THE OLD REFUSAL, of before the collection for a payment: said by no rule
    /// now, and by the planted fault `CaOldRefusal` alone.
    pub const OWED: &str = "pool is owed collateral";
    /// NOT A REFUSAL: what a transfer answers on the copy an action's effect is
    /// first tried on, where its row is short and the collection can still
    /// bring it more (`Run::short`, read by `Run::collected`). An action
    /// refused with it is a failed test.
    pub const SHORT_ROW: &str = "fault: a row is short and nothing was collected for it";
}

// ===== the arithmetic ==========================================================
//
// T's covers, line for line where the arithmetic is T's (`T/model/r4.rs`
// `r4_covers`, `r4_cover_part`, `r4_gap_cover`; `T/model.rs` `cover`, `detach`,
// `settle`, `buy_exact`, `catch_up_gap`). CUSTODY is this exchange's own: the
// collateral lies in each person's margin row, so a cover takes from each
// covered row what its counted collateral falls by, and the pool's row keeps
// the fee, the charge and the rounding.

use crate::clock::lq;
use crate::fault::Fault;
use crate::ledger::Address;
use crate::margin::{self, ceil_atoms, counted, fp, owed, Step, FINE, LADDER_TICKS};
use crate::math::{acc_step, all_base, base_limit, can_buy, quote_ceil, quote_limit};
use crate::math::{Price, ASK, BID};
use crate::model::{no, Answer, Data, Run, R};
use crate::stage2::PoolLeg;
use crate::wide::{w, W};

const PPM: u128 = 1_000_000;

/// `CoverMade.cause`.
pub const INTEREST: u8 = 0;
pub const CLOCK: u8 = 1;
pub const ACTION: u8 = 2;

/// The due steps of a market by the token owed: `[base, quote]` (T `sets`).
pub type Sets = [Vec<i32>; 2];

/// T's refusals of a cover in part: never seen (the step is covered whole).
const PART: &str = "partial";

/// What a purchase did (T `buy_exact`).
#[derive(Default)]
struct Bought {
    paid: u64,
    got: u64,
    from_pool: u64,
    /// From resting orders: each fill's price, what its level's row
    /// delivers and what its makers are paid.
    fills: Vec<(Price, u64, u64)>,
}

/// A step taken out for a whole cover (T `Lv`): its record as the cover found it.
struct Whole {
    step: i32,
    st: Step,
    debt: u64,
}

/// A step in a cover in part (T `Part`): its record as the cover found it, and what the
/// cover leaves it: the units kept, the running figure, the spare units.
struct Part {
    step: i32,
    st: Step,
    old: W,
    keep: u128,
    kept: W,
    spare: u128,
    debt: u64,
}

/// A ROW OF THE EXCHANGE'S THAT AN ACTION'S OWN TRANSFER FOUND SHORT while covered
/// borrowers are behind (`Run::short`): the row, the token, and how much more it must hold.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Short {
    pub row: Address,
    pub token: u32,
    pub missing: u64,
    /// The payment is a CLAIM's: it is made as far as the row reaches.
    pub claim: bool,
}

/// THE READ `payable` ([`crate::model::Model::payable`]): what the pool's row of one
/// token can pay out, atoms.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Payable {
    /// What the row holds. (One read.)
    pub holds: u64,
    /// THE MOST ONE ACTION CAN HAVE IT PAY RIGHT NOW: what it holds after the hand-overs
    /// one action may make (`collectMost`, in the collection's order; every hand-over
    /// pays the orders' row first). An action that needs more of the row is refused; one
    /// that needs no more goes, and collects only as many as it needs. As of the state
    /// read: a cover the action itself makes first changes it. COST: the positions the
    /// collection would hand over for, at most `collectMost`, each read through the
    /// index the collection reads, with its group's record; no scan.
    pub now: u64,
    /// What it holds ONCE EVERYBODY HAS HANDED OVER, the orders' row paid: `holds` and
    /// what the covered owe the row, less what the row owes the orders' row. `now` where
    /// no more than `collectMost` are behind, to the few atoms a group keeps for its
    /// members' roundings (they come with its last hand-over, and are in `now`). A
    /// payment over this the pool cannot make whoever hands over: the rest is lent. COST:
    /// three reads (the row and the market's two figures), whatever the number behind.
    pub once_all: u64,
}

/// WHAT ONE COVER DID TO ONE GROUP, for whoever checks the accounting against the
/// per-borrower way (`More::cover_steps`; no event carries it, and no step or group is
/// ever shown to anyone): the figures a cover takes from the group's record and leaves in
/// it, from which each member's own part follows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StepCover {
    pub market: u32,
    /// The token owed.
    pub token: u32,
    pub step: i32,
    pub round: u32,
    /// The part covered, of `GRAIN`; 0: the group was covered whole.
    pub num: u64,
    pub members: u32,
    /// The group's units before the cover and the units it took.
    pub units: u128,
    pub covered: u128,
    /// The collateral a unit before the cover; and the figure a cover in part wrote.
    pub ratio: W,
    pub written: W,
    /// The atoms of the token owed the cover bought for the group.
    pub bought: u64,
    /// The group's `locked` before the cover, and the atoms of it the cover before kept for
    /// its members' roundings; what the cover cost it and its charge.
    pub locked: u64,
    pub slack: u64,
    pub cost: u64,
    pub charge: u64,
    /// A whole cover: what it left of the group's collateral, for its members.
    pub surplus: u64,
    /// The cover's number on the tape (event 13's).
    pub seq: u64,
}

/// What one unit of a group at `kept` 1 gains of `amount`: `ceil(amount * kept / units)`.
fn a_unit(amount: u64, kept: W, units: u128) -> W {
    w(amount).mul(kept).div_ceil(w(units.max(1)))
}

fn mul_div_ceil(a: u128, b: u128, d: u128) -> u128 {
    w(a).mul(w(b)).div_ceil(w(d)).to_u128().unwrap_or(u128::MAX)
}

fn mul_div(a: u128, b: u128, d: u128) -> u128 {
    w(a).mul(w(b))
        .div_floor(w(d))
        .to_u128()
        .unwrap_or(u128::MAX)
}

fn narrow(v: u128) -> R<u64> {
    u64::try_from(v).map_err(|_| "overflow".to_string())
}

/// T `fee_on`: a cover's purchase pays the market's fee on top.
pub fn fee_on(paid: u64, fee_ppm: u32) -> u64 {
    (paid as u128 * fee_ppm as u128).div_ceil(PPM) as u64
}

/// T `least_fraction`: the least `x` in `1..=GRAIN` that holds, by halving
/// (`holds` never turns false again once true; `GRAIN` is taken to hold).
pub fn least_fraction(holds: &dyn Fn(u64) -> bool) -> u64 {
    let (mut lo, mut hi) = (0u64, GRAIN);
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if holds(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    hi
}

impl Run {
    fn pair(&self, mk: u32, d: usize) -> (u32, u32) {
        let m = &self.m.markets[&mk];
        if d == 0 {
            (m.base, m.quote)
        } else {
            (m.quote, m.base)
        }
    }

    /// The steps of one token past their line, with `more` added to all
    /// that is owed (T `r4_failing_levels`; `triggered`). Ascending.
    pub(crate) fn failing_side(&self, mk: u32, d: usize, more: u128) -> Vec<i32> {
        let (Some(m), Some(m2)) = (self.m.markets.get(&mk), self.m.s2.markets.get(&mk)) else {
            return vec![];
        };
        let f = self.f();
        let book = &self.m.s2.margin;
        let token = if d == 0 { m.base } else { m.quote };
        let Some(db) = book.debts.get(&(mk, token)).filter(|x| x.shares > 0) else {
            return vec![];
        };
        let sd = db.sd.saturating_add(more);
        let ref_d = margin::line_reserve(m, m2.slow, d == 1, f);
        let mut bad: Vec<i32> = book
            .steps
            .range((mk, token, i32::MIN)..=(mk, token, i32::MAX))
            .map(|((_, _, step), _)| *step)
            .filter(|step| {
                let ratio = book.ratio(mk, token, *step, f);
                !margin::line_ok(db.shares, sd, ratio, ref_d, m.k, m.fee_ppm, &m2.params.pos)
            })
            .collect();
        // PLANTED (CvDueSkipped): the lowest due step is passed over.
        if f.has(Fault::CvDueSkipped) && !bad.is_empty() {
            bad.remove(0);
        }
        bad
    }

    /// T `failing`: the quote owed first, then the base; each ascending.
    pub(crate) fn failing(&self, mk: u32) -> Vec<(usize, i32)> {
        let mut all = vec![];
        for d in [1usize, 0] {
            all.extend(self.failing_side(mk, d, 0).into_iter().map(|s| (d, s)));
        }
        all
    }

    /// T `buy_exact`: `want` atoms of the token owed from the pool and the
    /// resting orders, the better price first, the pool down to where the
    /// next order is the better. No speed limit, no surcharge.
    ///
    /// THE LEVEL LIMIT (settled 25 Dec; this model's alone, T has none): one
    /// purchase buys from AT MOST `max_levels` LEVELS OF RESTING ORDERS, the
    /// most an ordinary order's take may fill (a level's open generation is
    /// one, as a take counts it; a leg from the pool is none). WHAT IS THEN
    /// STILL TO BUY COMES FROM THE POOL ALONE, AT THE POOL'S PRICE: the
    /// orders that rest further on are passed as if they were not there, and
    /// stay resting. So the work of one purchase is bounded as a take's is,
    /// whatever the book holds. Where the pool alone cannot supply the rest
    /// the purchase is short, as it is where no order rests at all: a cover
    /// in part is then made whole instead, a whole cover is the alarm.
    ///
    /// The pool's and the orders' books only: the transfers are `pay_fills`.
    fn buy_exact(&mut self, mk: u32, d: usize, want: u64) -> R<Bought> {
        let side = if d == 0 { ASK } else { BID };
        let mut b = Bought::default();
        let mut dead = false;
        // PLANTED (CvNoLevelLimit): every order on its way, as before 25 Dec.
        let most = if self.f().has(Fault::CvNoLevelLimit) {
            usize::MAX
        } else {
            self.m.max_levels as usize
        };
        while b.got < want {
            let left = want - b.got;
            let at_the_limit = b.fills.len() >= most;
            // PLANTED (CvLimitStopsShort): at the limit the purchase ends.
            if at_the_limit && self.f().has(Fault::CvLimitStopsShort) {
                break;
            }
            let best = if at_the_limit {
                None
            } else {
                self.m.best(mk, side)
            };
            let m = &self.m.markets[&mk];
            let k = m.k;
            let (u, v) = if d == 0 { (m.y, m.x) } else { (m.x, m.y) };
            let stop = if dead {
                v as u128
            } else {
                match best {
                    Some((key, _)) => {
                        let p = Price::from_rank(key.2);
                        let lim = if d == 0 {
                            base_limit(k, p)
                        } else {
                            quote_limit(k, p)
                        };
                        lim.unwrap_or(u128::MAX)
                    }
                    None => 1,
                }
            };
            if v as u128 > stop {
                let take = (left as u128).min(v as u128 - stop) as u64;
                let nv = v - take;
                let nu = k.div_ceil(nv as u128);
                if nu > u64::MAX as u128 {
                    dead = true;
                    continue;
                }
                let nu = (nu as u64).max(u);
                let m = self.mk(mk);
                if d == 0 {
                    (m.x, m.y) = (nv, nu);
                } else {
                    (m.x, m.y) = (nu, nv);
                }
                b.paid = b.paid.checked_add(nu - u).ok_or("overflow")?;
                b.got += take;
                b.from_pool += take;
                continue;
            }
            let Some((key, g)) = best else { break };
            let p = Price::from_rank(key.2);
            let gen = self.m.levels[&key].gens[&g].clone();
            let take = left.min(gen.r);
            // T `lvl_in`: what the order is paid, rounded up.
            let inp = if d == 0 {
                quote_ceil(take, p)
            } else {
                all_base(take, p)
            }
            .ok_or("overflow")?;
            let grown = gen
                .acc
                .checked_add(acc_step(inp, gen.s))
                .ok_or("overflow")?;
            let due = gen.due.checked_add(inp).ok_or("overflow")?;
            {
                let gen = self.gen(key, g);
                gen.r -= take;
                gen.acc = grown;
                gen.due = due;
            }
            let un = &mut self.mk(mk).unclaimed[1 - d];
            *un = un.checked_add(inp).ok_or("overflow")?;
            b.paid = b.paid.checked_add(inp).ok_or("overflow")?;
            b.got += take;
            b.fills.push((p, take, inp));
            let r = self.m.levels[&key].gens[&g].r;
            if (d == 0 && r == 0) || (d == 1 && !can_buy(r, p)) {
                self.close(key, g)?;
            }
        }
        Ok(b)
    }

    /// The transfers of a purchase's fills: each level's row hands the pool's
    /// row the token owed, and the pool's row pays the orders (PAID).
    fn pay_fills(&mut self, mk: u32, d: usize, fills: &[(Price, u64, u64)]) -> R<()> {
        let (td, tc) = self.pair(mk, d);
        let side = if d == 0 { ASK } else { BID };
        let data = Data::new(transfer::COVER.0, mk);
        let mut pays = 0u64;
        for (p, take, inp) in fills {
            self.send(
                td,
                Address::level(mk, side, p.rank()),
                Address::pool(mk),
                *take,
                data.clone(),
            )?;
            pays = pays.checked_add(*inp).ok_or("overflow")?;
        }
        // PLANTED (CvFillsUnpaid): the pool's row keeps what the orders earned.
        if self.f().has(Fault::CvFillsUnpaid) {
            return Ok(());
        }
        // THE POOL'S ROW PAYS THE ORDERS BEFORE THE COVERED HAVE HANDED OVER, as far as it
        // reaches. What it is short of it owes the PAID row (`Book::paid_due`), and pays
        // first out of every hand-over.
        let have = self.m.ledger.balance(&Address::pool(mk), tc);
        let reaches = pays.min(have);
        self.send(tc, Address::pool(mk), Address::paid(mk), reaches, data)?;
        if pays > reaches {
            // PLANTED (CaPaidDueForgotten): it is recorded nowhere.
            if !self.f().has(Fault::CaPaidDueForgotten) {
                *self.m.s2.margin.paid_due.entry((mk, tc)).or_default() += pays - reaches;
            }
            self.x2.paid_short += pays - reaches;
        }
        Ok(())
    }

    /// What the pool's row owes the PAID row of `token` is paid as far as the row reaches.
    fn pay_paid_due(&mut self, mk: u32, token: u32) -> R<()> {
        let due = self.m.s2.margin.paid_due(mk, token);
        let pays = due.min(self.m.ledger.balance(&Address::pool(mk), token));
        if pays == 0 {
            return Ok(());
        }
        let data = Data::new(transfer::COVER.0, mk);
        self.send(token, Address::pool(mk), Address::paid(mk), pays, data)?;
        if due == pays {
            self.m.s2.margin.paid_due.remove(&(mk, token));
        } else {
            self.m.s2.margin.paid_due.insert((mk, token), due - pays);
        }
        Ok(())
    }

    /// What the pool's row is owed of `token` moves by `by`.
    fn owe(&mut self, mk: u32, token: u32, by: i128) {
        // PLANTED (CaOwedNotCounted): it is counted nowhere.
        if by == 0 || self.f().has(Fault::CaOwedNotCounted) {
            return;
        }
        let book = &mut self.m.s2.margin;
        let is = book.owed(mk, token) + by;
        if is == 0 {
            book.owed.remove(&(mk, token));
        } else {
            book.owed.insert((mk, token), is);
        }
    }

    /// THE HAND-OVER: `who`'s position in `mk` is brought to date against its group's
    /// record (`Book::now`, the one arithmetic) and written; what its margin row owes the
    /// pool's row for all the covers since it was last brought to date goes in ONE transfer;
    /// and the account's event 15 is sent, with the last of those covers' own time and
    /// number. Ten covers cost what one costs. Answers whether anything was written.
    ///
    /// WHO DOES IT: the account's own action, before anything else of it reads the position
    /// or the margin row (`margin_enter`: a margin `take` and `placeLimit`, the `claim` and
    /// the `cancel` of a margin order, a `cancelAll` that reaches one, `toMargin`,
    /// `toSpot`); and any action that names the market, for at most `sweep` positions
    /// (`Run::collect`).
    pub(crate) fn hand_over(&mut self, who: &str, mk: u32) -> R<bool> {
        let f = self.f();
        let key = (who.to_string(), mk);
        let Some(p) = self.m.s2.margin.positions.get(&key).cloned() else {
            return Ok(false);
        };
        let now = self.m.s2.margin.now(mk, &p, f)?;
        if now.same(&p) {
            return Ok(false);
        }
        let alarm = "fault: cover books";
        let d = (p.token != self.m.markets[&mk].base) as usize;
        let (td, tc) = self.pair(mk, d);
        let book = &mut self.m.s2.margin;
        let was = (mk, p.token, p.step, p.round, p.seen, who.to_string());
        // What the members' roundings left, for the pool; what the pool's row is owed less.
        let mut dust = 0u64;
        let mut owed = -(now.owes as i128);
        let sk = (mk, p.token, p.step);
        match book.steps.get_mut(&sk).filter(|s| s.round == p.round) {
            Some(st) => {
                // A rounding of this row's units took one of the group's spare.
                if p.kept != st.kept {
                    st.spare = st.spare.saturating_sub(1);
                }
                st.held = st.held.checked_sub(now.owes).ok_or(alarm)?;
                if p.seen < st.covers {
                    st.behind = st.behind.checked_sub(1).ok_or(alarm)?;
                }
                if st.behind == 0 {
                    // Everybody is up to date: the group's collateral is the sum of its
                    // members', and what was kept for their roundings is the pool's.
                    dust = st.locked.checked_sub(st.held).ok_or(alarm)?;
                    owed += dust as i128;
                    (st.locked, st.slack) = (st.held, 0);
                }
                let mut q = p.clone();
                (q.units, q.principal, q.cost) = (now.units, now.principal, now.cost);
                (q.held, q.kept) = (now.keeps, st.kept);
                (q.bought, q.charged) = (st.bought, st.charged);
                // PLANTED (CaSeenNotWritten): the row forgets that it has seen them.
                if !f.has(Fault::CaSeenNotWritten) {
                    q.seen = st.covers;
                }
                book.filed.remove(&was);
                book.filed
                    .insert((mk, q.token, q.step, q.round, q.seen, who.to_string()));
                book.positions.insert(key, q);
            }
            None => {
                let ck = (mk, p.token, p.step, p.round);
                let cl = book.closed.get_mut(&ck).ok_or(alarm)?;
                cl.units = cl.units.checked_sub(now.answers).ok_or(alarm)?;
                cl.left = cl.left.checked_sub(now.keeps).ok_or(alarm)?;
                cl.members -= 1;
                book.filed.remove(&was);
                book.positions.remove(&key);
                if cl.members == 0 {
                    // The last of the group: the record goes, and what the members'
                    // roundings left of the surplus is the pool's.
                    dust = cl.left;
                    owed += dust as i128;
                    book.closed.remove(&ck);
                }
            }
        }
        self.owe(mk, tc, owed);
        // PLANTED (CvDustNotBooked): what the rounding leaves is booked nowhere.
        if dust > 0 && !f.has(Fault::CvDustNotBooked) {
            self.debt_rows(mk);
            let dc = self.m.s2.margin.debts.get_mut(&(mk, tc)).ok_or(alarm)?;
            dc.residual += fp(dust);
        }
        // PLANTED (CvCollateralStays): the covered keep what the cover cost.
        if !f.has(Fault::CvCollateralStays) {
            let data = Data::new(transfer::COVER.0, mk);
            self.send(
                tc,
                Address::margin(who, mk),
                Address::pool(mk),
                now.owes,
                data,
            )?;
        }
        // PLANTED (CaPaidDueNotFirst): the orders wait.
        if !f.has(Fault::CaPaidDueNotFirst) {
            self.pay_paid_due(mk, tc)?;
        }
        self.x2.handed.push((mk, who.to_string(), now.clone()));
        if now.covers > 0 {
            // PLANTED (CaEventAtCover): the time and the number of this action.
            let (time, seq) = if f.has(Fault::CaEventAtCover) {
                (self.time, self.seq())
            } else {
                (now.time, now.seq)
            };
            self.x2.covers.push(CoverEvent::Covered {
                account: who.to_string(),
                market: mk,
                token: td,
                sold: now.owes,
                repaid: now.repaid,
                charge: now.charge,
                covers: now.covers,
                time,
                seq,
            });
        }
        Ok(true)
    }

    /// T `nc_note`, the average's part: a cover has bought from the pool, and
    /// the slow average goes with the pool's own move.
    fn cover_moved(&mut self, mk: u32, d: usize, before: (u64, u64)) {
        let m = &self.m.markets[&mk];
        let (after, k) = ((m.x, m.y), m.k);
        if after == before {
            return;
        }
        let by = (lq(after.0, after.1) - lq(before.0, before.1)) << 16;
        // PLANTED (CvAverageStays): the average stays where it was.
        if !self.f().has(Fault::CvAverageStays) {
            if let Some(m2) = self.m.s2.markets.get_mut(&mk) {
                m2.slow += by;
            }
        }
        if !self.x2.clock.contains(&mk) {
            self.x2.clock.push(mk);
        }
        self.x2.cover_legs.push(PoolLeg {
            market: mk,
            buy: d == 0,
            k,
            before,
            after,
        });
        self.chase_note(mk, d, lq(before.0, before.1), lq(after.0, after.1));
    }

    /// T `nc_now`: the price (as `lq`) a trade back that hands the pool the token `d` is
    /// held to now, while a cover's row stands: from `top` at `since` in a straight line
    /// to `low` at `since + chaseWindow`. None: no row, no window, or the row is older.
    pub(crate) fn chase_now(&self, mk: u32, d: usize) -> Option<i64> {
        let f = self.f();
        let (td, _) = self.pair(mk, d);
        let n = self.m.s2.margin.chases.get(&(mk, td))?;
        let w = self.m.s2.markets.get(&mk)?.params.cover.chase_window;
        let age = self.time - n.since;
        // PLANTED (ChaseWindowOff): it still speaks at the window's last second.
        let over = if f.has(Fault::ChaseWindowOff) {
            age > w
        } else {
            age >= w
        };
        if w == 0 || over {
            return None;
        }
        // PLANTED (ChaseFallNotStraight): the top, until the window ends.
        if f.has(Fault::ChaseFallNotStraight) {
            return Some(n.top);
        }
        Some(n.low + ((n.top - n.low) as i128 * (w - age) as i128 / w as i128) as i64)
    }

    /// T `nc_note`: a cover of the token `d` has just bought from the pool; `l0` was the
    /// pool's price before it and `l1` is its price now. The row is written only where the
    /// price moved away (up for base bought, down for quote bought); its top is the price
    /// before the cover, or the price still standing from an earlier cover where that is
    /// further from the pool's.
    fn chase_note(&mut self, mk: u32, d: usize, l0: i64, l1: i64) {
        let f = self.f();
        let window = self.m.s2.markets[&mk].params.cover.chase_window;
        // PLANTED (ChaseNotWritten): no row. (ChaseZeroWrites): a row with no window.
        if (window == 0 && !f.has(Fault::ChaseZeroWrites)) || f.has(Fault::ChaseNotWritten) {
            return;
        }
        if (d == 1 && l1 >= l0) || (d == 0 && l1 <= l0) {
            return;
        }
        let top = match self.chase_now(mk, d) {
            // PLANTED (ChaseTopForgotten): the price before this cover, whatever stands.
            Some(_) if f.has(Fault::ChaseTopForgotten) => l0,
            Some(a) if d == 1 => a.max(l0),
            Some(a) => a.min(l0),
            None => l0,
        };
        let (td, _) = self.pair(mk, d);
        self.m.s2.margin.chases.insert(
            (mk, td),
            Chase {
                top,
                low: l1,
                since: self.time,
            },
        );
    }

    /// THE BOUNDED COLLECTION: every action that names a market hands over for at most
    /// `sweep` positions of it that a cover has touched and nobody has brought to date
    /// (`Book::late`: the groups covered whole first), whoever they belong to, before its
    /// own effect. All the action's covers and its own effect share the one count.
    pub(crate) fn collect(&mut self, mk: u32) -> R<()> {
        let most = match self.m.s2.markets.get(&mk) {
            Some(m2) => m2.params.cover.sweep,
            None => return Ok(()),
        };
        // PLANTED (CaSweepUnbounded): for as many as there are.
        let most = if self.f().has(Fault::CaSweepUnbounded) {
            u32::MAX
        } else {
            most
        };
        while self.x2.swept < most {
            let Some(who) = self.m.s2.margin.late(mk, self.f()) else {
                break;
            };
            self.x2.swept += 1;
            if !self.hand_over(&who, mk)? {
                // (Only with a fault planted: the one found has nothing to hand over.)
                break;
            }
        }
        Ok(())
    }

    /// THE MOST positions one action hands over for (`collectMost`).
    fn collect_most(&self, mk: u32) -> u32 {
        // PLANTED (CaCollectsPastMost): for as many as its payment needs.
        if self.f().has(Fault::CaCollectsPastMost) {
            return u32::MAX;
        }
        self.m
            .s2
            .markets
            .get(&mk)
            .map_or(0, |m2| m2.params.cover.collect_most)
    }

    /// THE COLLECTION, THEN THE EFFECT (the owner's fourth condition, 22 Dec). `after` is
    /// what the action does next. The collection of every action first (`collect`). Then
    /// `after` is TRIED ON A COPY: where a transfer of it asks the pool's row, or the row
    /// the orders are paid from, for more than it holds while covered borrowers are behind
    /// (`short`), the copy is thrown away, the collection hands over for as many more as
    /// bring the row what was missing (`collect_enough`: only as many as that, and at most
    /// `collectMost` in the action, its first among them), and `after` is tried again. So
    /// the action's own transfers all come after the hand-overs, and its prices and
    /// amounts are what they are with the row full: nothing of them reads a row.
    pub(crate) fn collected<T>(&mut self, mk: u32, after: &dyn Fn(&mut Run) -> R<T>) -> R<T> {
        self.collect(mk)?;
        loop {
            let mut trial = self.clone();
            trial.x2.short = None;
            match after(&mut trial) {
                Ok(answer) => {
                    *self = trial;
                    return Ok(answer);
                }
                Err(said) => match trial.x2.short.take() {
                    Some(short) if said == text::SHORT_ROW => self.collect_enough(mk, &short)?,
                    _ => return Err(said),
                },
            }
        }
    }

    /// A TRANSFER OF AN ACTION'S OWN ASKS A ROW OF THE EXCHANGE FOR MORE THAN IT HOLDS:
    /// the pool's row, or the row the orders are paid from (`Run::send`, before the
    /// ledger; never a cover's own transfer, which asks for no more than is there).
    /// `Ok`: the transfer is tried, and the ledger refuses it.
    pub(crate) fn short(&mut self, from: &Address, token: u32, amount: u64) -> R<()> {
        let f = self.f();
        let mk = from.tag as u32;
        let missing = amount - self.m.ledger.balance(from, token);
        let book = &self.m.s2.margin;
        let pool = from.kind == crate::ledger::kind::POOL;
        let lent = pool && book.lent(mk, token) > 0;
        // What the hand-overs still to come bring this row: the pool's row all that the
        // covered owe it, less what it owes the orders' row, which every hand-over pays
        // first; the orders' row what the pool's row owes it.
        let due = book.paid_due(mk, token) as i128;
        let comes = if pool {
            book.owed(mk, token) - due
        } else {
            due
        };
        // PLANTED (CaExecutesFirst): nothing is collected for it.
        let behind = book.late(mk, f).is_some() && !f.has(Fault::CaExecutesFirst);
        if !behind || comes <= 0 {
            // Nobody owes this row anything. Margin, part 2: the pool's row cannot pay
            // what it has lent.
            // PLANTED (MgLentOutUnsaid): the transfer is tried.
            if lent && !f.has(Fault::MgLentOutUnsaid) {
                return no(margin::text::LENT_OUT);
            }
            return Ok(());
        }
        // AT ONCE, and nothing collected: all that the covered owe the row would not
        // bring it this much, because the rest is lent. (To the atoms a group keeps for
        // its members' roundings, which come to the row with its last hand-over.)
        // PLANTED (CaLentNotAtOnce): the action collects first.
        if lent && missing as i128 > comes && !f.has(Fault::CaLentNotAtOnce) {
            return no(margin::text::LENT_OUT);
        }
        if self.x2.swept >= self.collect_most(mk) {
            return self.at_the_most(from, token);
        }
        self.x2.short = Some(Short {
            row: from.clone(),
            token,
            missing,
            claim: false,
        });
        no(text::SHORT_ROW)
    }

    /// WHAT A CLAIM IS PAID NOW of the `claimable` its order may claim of `token` (the
    /// owner, 22 Dec): all of it where the row the orders are paid from holds it. Where
    /// it does not and covered borrowers who owe that row are behind, the claim's
    /// action COLLECTS what is missing, as any payment (on the copy the effect is tried
    /// on: `text::SHORT_ROW`); and AT THE MOST one action may collect, the row still
    /// short, the claim is paid WHAT THE ROW HOLDS. It keeps what it collected, and
    /// the rest stays claimable on the order. Never refused whole for this.
    pub(crate) fn claim_pays(&mut self, mk: u32, token: u32, claimable: u64) -> R<u64> {
        let f = self.f();
        let row = Address::paid(mk);
        let holds = self.m.ledger.balance(&row, token);
        let book = &self.m.s2.margin;
        // PLANTED (CaExecutesFirst): nothing is collected for it.
        let owed = book.paid_due(mk, token) > 0
            && book.late(mk, f).is_some()
            && !f.has(Fault::CaExecutesFirst);
        if holds >= claimable || !owed {
            // (Nobody owes the row what it is short of: the transfer is tried, and the
            // ledger refuses it. A failed test.)
            return Ok(claimable);
        }
        if self.x2.swept < self.collect_most(mk) {
            self.x2.short = Some(Short {
                row,
                token,
                missing: claimable - holds,
                claim: true,
            });
            return no(text::SHORT_ROW);
        }
        // (Nothing collected and nothing to pay: the action would do nothing at all.
        // Only where the market collects nothing: `sweep` 0 and `collectMost` 0.)
        if holds == 0 && self.x2.swept == 0 {
            return no(text::COLLECTING);
        }
        // PLANTED (CaClaimPaysPastPot): an atom more than the row holds.
        Ok(holds + f.has(Fault::CaClaimPaysPastPot) as u64)
    }

    /// THE COLLECTION FOR A PAYMENT: hand-overs, in the collection's own order
    /// (`Book::late`), until `short.row` holds `short.missing` more than it does; ONLY AS
    /// MANY AS THAT. At most `collectMost` in the action, the hand-overs its collection
    /// has made already among them. Nobody is left behind and the row is still short:
    /// `Ok`, and the next try of the effect says why (what the row has lent).
    fn collect_enough(&mut self, mk: u32, short: &Short) -> R<()> {
        let f = self.f();
        let most = self.collect_most(mk);
        let holds = |run: &Run| run.m.ledger.balance(&short.row, short.token);
        let enough = holds(self).checked_add(short.missing).ok_or("overflow")?;
        while holds(self) < enough {
            if self.x2.swept >= most {
                // (A claim is paid as far as its row reaches: `claim_pays`.)
                return match short.claim {
                    true => Ok(()),
                    false => self.at_the_most(&short.row, short.token),
                };
            }
            let Some(who) = self.m.s2.margin.late(mk, f) else {
                return Ok(());
            };
            self.x2.swept += 1;
            if !self.hand_over(&who, mk)? {
                // (Only with a fault planted: the one found has nothing to hand over.)
                return no("fault: the collection found nobody to hand over");
            }
        }
        // PLANTED (CaCollectsMore): and for one more.
        if f.has(Fault::CaCollectsMore) {
            if let Some(who) = self.m.s2.margin.late(mk, f) {
                self.hand_over(&who, mk)?;
            }
        }
        Ok(())
    }

    /// Hand-overs in the collection's order as far as the most one action may make
    /// (`collectMost`), whatever any payment needs. (An action accepted as a collection
    /// only, `at_the_limit`; and the read of what the pool can pay in one action,
    /// `Model::payable`.)
    pub(crate) fn collect_to_the_most(&mut self, mk: u32) -> R<()> {
        let most = self.collect_most(mk);
        while self.x2.swept < most {
            let Some(who) = self.m.s2.margin.late(mk, self.f()) else {
                break;
            };
            self.x2.swept += 1;
            if !self.hand_over(&who, mk)? {
                break;
            }
        }
        Ok(())
    }

    /// WHAT AN ACTION AT THE MOST SAYS, its row still short (ONE PLACE; the owner's
    /// fourth condition, 22 Dec): what was asked is not done in this action. (But a
    /// claim, which is paid as far as its row reaches and keeps what it collected:
    /// `claim_pays`.) With `text::TOO_LARGE` where the pool's row holds something after
    /// the hand-overs, so that a smaller payment goes; else with `text::COLLECTING`: the
    /// row holds nothing (every hand-over went to the orders first), or it is the row the
    /// orders are paid from, whose payments have no smaller size. WHAT BECOMES OF THE
    /// ACTION is `at_the_limit`'s: a collection only, or with nobody to hand over for a
    /// refusal with this text.
    fn at_the_most(&self, row: &Address, token: u32) -> R<()> {
        let pool = row.kind == crate::ledger::kind::POOL;
        if pool && self.m.ledger.balance(row, token) > 0 {
            return no(text::TOO_LARGE);
        }
        no(text::COLLECTING)
    }

    /// AN ACTION AT THE MOST IT MAY COLLECT, its row still short (settled 25 Dec; ONE
    /// PLACE, for every action that names a market but a claim and a move, which are
    /// never a collection only, `Run::act`; a cancel and a pool exit
    /// among them): IT IS ACCEPTED AS A COLLECTION ONLY. `stood`: the action as the
    /// books stood before its collection and its own effect, the market's clock step made
    /// (a cancel makes none of its own). `said`: what the action was refused with;
    /// anything but the limit's two texts stays the refusal it was.
    ///
    /// KEPT: the clock step, and the collection's hand-overs in its own order
    /// (`Book::late`) as far as the most one action may make. NOT KEPT: anything of what
    /// was asked, nor the covers only the asked effect would have made due. The answer
    /// says so in a shape of its own that nobody can take for done, `Answer::Collected`,
    /// with how many positions were handed over for: sent again, the action finds that
    /// many fewer behind.
    ///
    /// NOBODY TO HAND OVER FOR as the books stood (or the market collects nothing): there
    /// is nothing to keep, and the action is refused whole with what it said. So
    /// `Collected` always says at least one.
    pub(crate) fn at_the_limit(&mut self, stood: Run, mk: u32, said: String) -> R<Answer> {
        let f = self.f();
        let limit = said == text::TOO_LARGE || said == text::COLLECTING;
        // PLANTED (CaRefusedAtMost): refused whole, as before 25 Dec.
        if !limit || f.has(Fault::CaRefusedAtMost) {
            return Err(said);
        }
        *self = stood;
        self.collect(mk)?;
        self.collect_to_the_most(mk)?;
        let handed = self.x2.handed.len() as u32;
        // PLANTED (CaCollectedNone): a collection of nothing is accepted.
        if handed == 0 && !f.has(Fault::CaCollectedNone) {
            // PLANTED (CaOldRefusal): the old text.
            if f.has(Fault::CaOldRefusal) {
                return no(text::OWED);
            }
            return Err(said);
        }
        Ok(Answer::Collected(handed))
    }

    /// The charge on what a step's cover cost (`penaltyPpm`).
    fn charge(&self, cost: u64, ppm: u32) -> u64 {
        let pen = (cost as u128 * ppm as u128).div_ceil(PPM) as u64;
        // PLANTED (CvChargeDropped, CvChargeDoubled).
        if self.f().has(Fault::CvChargeDropped) {
            0
        } else if self.f().has(Fault::CvChargeDoubled) {
            pen.saturating_mul(2)
        } else {
            pen
        }
    }

    /// What a step's cover costs its members: its part of what the purchase
    /// cost (T: the batch's one price).
    fn cost(&self, debt: u64, sold: u64, want: u64, spot: (u64, u64)) -> u64 {
        // PLANTED (CvAtPoolPrice): at the pool's price before the purchase.
        if self.f().has(Fault::CvAtPoolPrice) {
            return mul_div_ceil(debt as u128, spot.0 as u128, spot.1 as u128) as u64;
        }
        mul_div_ceil(debt as u128, sold as u128, want as u128) as u64
    }

    /// T `r4_cover_part`: `num / GRAIN` of every position on the named steps
    /// of one token, as one purchase at one price. `Err`: the state is to be
    /// thrown away (the caller covers whole instead).
    pub(crate) fn cover_part(
        &mut self,
        mk: u32,
        d: usize,
        steps: &[i32],
        num: u64,
        cause: u8,
        at: u32,
    ) -> R<()> {
        if num >= GRAIN {
            let mut sets: Sets = Default::default();
            sets[d] = steps.to_vec();
            return self.cover_whole(mk, &sets, cause, at);
        }
        let f = self.f();
        let m = self.m.markets[&mk].clone();
        let pen_ppm = self.m.s2.markets[&mk].params.pos.penalty_ppm;
        let (td, tc) = self.pair(mk, d);
        let (sd0, sh0) = {
            let db = &self.m.s2.margin.debts[&(mk, td)];
            (db.sd, db.shares)
        };
        let stays = (GRAIN - num) as u128;
        let mut parts = vec![];
        let mut want = 0u64;
        for &step in steps {
            let old = self.m.s2.margin.ratio(mk, td, step, f);
            let Some(st) = self.m.s2.margin.steps.get(&(mk, td, step)).cloned() else {
                return no(PART);
            };
            // THE SPARE UNITS: each member's units are rounded UP when he is brought to
            // date, so the group keeps one unit a member but one out of the cover (what
            // is still spare of an earlier cover's counts, cut as the units are). Their
            // sum then never passes `Step.units`, and `Debt.shares` never falls under what
            // the members answer for. One member: none, and T's own figure.
            // PLANTED (CaNoSpare): none is kept.
            let spare = mul_div(st.spare, stays, GRAIN as u128);
            let top = if f.has(Fault::CaNoSpare) {
                0
            } else {
                (st.members as u128).saturating_sub(1).saturating_sub(spare)
            };
            // PLANTED (CaSpareOver): one more.
            let top = top + f.has(Fault::CaSpareOver) as u128;
            let covered = mul_div(st.units, num as u128, GRAIN as u128).saturating_sub(top);
            if covered == 0 {
                return no(PART);
            }
            // PLANTED (CaKeptNotCut): the running figure stays.
            let kept = if f.has(Fault::CaKeptNotCut) {
                st.kept
            } else {
                st.kept.mul(w(stays)).div_floor(w(GRAIN))
            };
            if kept.bits() <= margin::KEPT_LEAST {
                return no(PART);
            }
            let db = self.m.s2.margin.debts.get_mut(&(mk, td)).expect("row");
            let mut removed = mul_div_ceil(covered, sd0, sh0).min(db.sd);
            db.shares -= covered;
            if db.shares == 0 {
                removed = db.sd;
            }
            db.sd -= removed;
            let debt = ceil_atoms(removed);
            db.residual += fp(debt) - removed;
            want = want.checked_add(debt).ok_or("overflow")?;
            parts.push(Part {
                step,
                keep: st.units - covered,
                st,
                old,
                kept,
                spare: spare + top,
                debt,
            });
        }
        let spot = (m.x, m.y);
        let b = self.buy_exact(mk, d, want)?;
        if b.got < want {
            return no(PART);
        }
        self.cover_moved(mk, d, spot);
        let fee = fee_on(b.paid, m.fee_ppm);
        let sold = b.paid.checked_add(fee).ok_or("overflow")?;
        let price = if d == 0 { (spot.1, spot.0) } else { spot };
        let (mut collected, mut charged, mut dust, mut accounts) = (0u64, 0u64, 0u64, 0u32);
        let mut owed = 0i128;
        let mut stray = 0u64;
        for p in &parts {
            let cost = self.cost(p.debt, sold, want, price);
            let pen = self.charge(cost, pen_ppm);
            let n = p.st.members as u64;
            // What the group's members hold for certain: `locked` less the atoms an
            // earlier cover kept in it for their roundings (those are the pool's now).
            // THE ROUNDING ALLOWANCE STAYS ASIDE in a cover in part: the atoms no test
            // counted (`allow`) are not spent and not counted in what is left, and what is
            // left is counted for the units kept AND the members' `extra`, so the group
            // stands inside its line with its allowance whole, as each member was filed.
            // PLANTED (RaSpentInPart): both are folded into what is left.
            let folded = f.has(Fault::RaSpentInPart);
            let (aside, more) = if folded {
                (0, 0)
            } else {
                (p.st.allow, p.st.extra)
            };
            let base = p.st.locked.saturating_sub(p.st.slack).saturating_sub(aside);
            // PLANTED (CaStartTwoUnder): two atoms a member under it.
            let base = base.saturating_sub(2 * n * f.has(Fault::CaStartTwoUnder) as u64);
            if cost as u128 + pen as u128 + n as u128 >= base as u128 {
                return no(PART);
            }
            let rest = base - cost - pen;
            if p.keep == 0 {
                return no(PART);
            }
            let answers = p.keep.checked_add(more).ok_or("overflow")?;
            // T: the exact ratio of what is left, a hair down so that every
            // member's counted collateral rounds up inside it. In T's span
            // T's own figure (over 2^64 a unit); under it, the finer one.
            // PLANTED (CvRatioNoHair): all that is left, over the units kept.
            let hair = if f.has(Fault::CvRatioNoHair) { 0 } else { n };
            let ratio = if p.step >= -LADDER_TICKS {
                w(((rest - hair) as u128) << 64)
                    .div_floor(w(answers))
                    .shl(FINE)
            } else {
                w(rest - hair).shl(64 + FINE).div_floor(w(answers))
            };
            if ratio < p.old {
                return no(PART);
            }
            // THE MOST THE MEMBERS CAN BE LEFT WITH: each one's counted collateral is
            // rounded up, so their sum is at most that of all the units and one atom a
            // member but one. The hair keeps it inside what is left; the rest is the
            // pool's at once, and what of the bound the members do not take is the pool's
            // when the last of them has been brought to date.
            let locked = counted(answers, ratio)
                .and_then(|c| c.checked_add(n - 1))
                .and_then(|c| c.checked_add(aside))
                .ok_or("overflow")?;
            // (Only with a fault planted is the bound more than is left.)
            dust += (rest + aside).checked_sub(locked).ok_or("overflow")?;
            // What an earlier cover kept in the group's count for its members' roundings.
            // PLANTED (CaDustElsewhere): to the fee pot.
            if f.has(Fault::CaDustElsewhere) {
                stray += p.st.locked - base - aside;
            } else {
                dust += p.st.locked - base - aside;
            }
            owed += p.st.locked as i128 - locked as i128;
            let mut st = p.st.clone();
            // PLANTED (CaPartsNotKept): the running sums stay where they were.
            if !f.has(Fault::CaPartsNotKept) {
                st.bought = st.bought.add(a_unit(p.debt, st.kept, st.units));
                st.charged = st.charged.add(a_unit(pen, st.kept, st.units));
            }
            // PLANTED (CaSlackOver): one atom more is marked as kept for roundings.
            (st.units, st.locked, st.slack) =
                (p.keep, locked, n - 1 + f.has(Fault::CaSlackOver) as u64);
            (st.kept, st.spare) = (p.kept, p.spare);
            // PLANTED (CvRatioNotWritten): the step keeps its number's figure.
            st.ratio = if f.has(Fault::CvRatioNotWritten) {
                W::default()
            } else {
                ratio
            };
            (st.behind, st.covers, st.time) = (st.members, st.covers + 1, at);
            self.x2.cover_steps.push(StepCover {
                market: mk,
                token: td,
                step: p.step,
                round: st.round,
                num,
                members: st.members,
                units: p.st.units,
                covered: p.st.units - p.keep,
                ratio: p.old,
                written: ratio,
                bought: p.debt,
                locked: p.st.locked,
                slack: p.st.slack,
                cost,
                charge: pen,
                surplus: 0,
                seq: 0,
            });
            accounts += st.members;
            charged += pen;
            collected = collected.checked_add(cost).ok_or("overflow")?;
            self.m.s2.margin.steps.insert((mk, td, p.step), st);
        }
        self.owe(mk, tc, owed);
        self.cover_books(mk, d, fee, charged + stray, collected, sold, dust)?;
        self.pay_fills(mk, d, &b.fills)?;
        let seq = self.cover_seq();
        for p in &parts {
            if let Some(st) = self.m.s2.margin.steps.get_mut(&(mk, td, p.step)) {
                st.seq = seq;
            }
        }
        let first = self.x2.cover_steps.len() - parts.len();
        for c in &mut self.x2.cover_steps[first..] {
            c.seq = seq;
        }
        self.x2.covers.push(CoverEvent::CoverMade {
            market: mk,
            token: td,
            cause,
            time: at,
            bought: want,
            sold,
            fee,
            charge: charged,
            from_pool: b.from_pool,
            crossed: 0,
            part_ppm: ((num as u128 * PPM / GRAIN as u128) as u32).max(1),
            accounts,
            seq,
        });
        Ok(())
    }

    /// The books of the token a cover sold: the fee and the charge to its fee
    /// pot; what rounding left (T `residual` and `surplus_dust` of that
    /// token) to its `Debt.residual`, whole atoms.
    fn cover_books(
        &mut self,
        mk: u32,
        d: usize,
        fee: u64,
        charged: u64,
        collected: u64,
        sold: u64,
        dust: u64,
    ) -> R<()> {
        let (_, tc) = self.pair(mk, d);
        let f = self.f();
        let m = self.mk(mk);
        // PLANTED (CvChargeNotBooked): the charge is counted in no pot.
        let charged = if f.has(Fault::CvChargeNotBooked) {
            0
        } else {
            charged
        };
        let pot = if d == 0 { &mut m.fy } else { &mut m.fx };
        *pot = pot
            .checked_add(fee)
            .and_then(|p| p.checked_add(charged))
            .ok_or("overflow")?;
        self.x2.cover_pots[1 - d] += fee + charged;
        self.x2.cover_market = mk;
        // (Only with a fault planted is less collected than the purchase cost.)
        let left = collected.saturating_sub(sold);
        if collected < sold && !f.has(Fault::CvAtPoolPrice) {
            return no("fault: cover books");
        }
        let dc = self.m.s2.margin.debts.get_mut(&(mk, tc)).expect("row");
        // PLANTED (CvDustNotBooked): what the rounding leaves is booked nowhere.
        if !f.has(Fault::CvDustNotBooked) {
            dc.residual += fp(left) + fp(dust);
        }
        Ok(())
    }

    /// T `r4_cover_frac`: the base owed first, then the quote.
    pub(crate) fn cover_frac(&mut self, mk: u32, sets: &Sets, x: u64, cause: u8, at: u32) -> R<()> {
        for d in 0..2 {
            if !sets[d].is_empty() {
                self.cover_part(mk, d, &sets[d], x, cause, at)?;
            }
        }
        Ok(())
    }

    /// T `r4_least`: a cover buys at least `coverMin` atoms (or all).
    fn least(&self, mk: u32, sets: &Sets, x: u64) -> u64 {
        let book = &self.m.s2.margin;
        let mut debt = 0u128;
        for d in 0..2 {
            let (td, _) = self.pair(mk, d);
            let Some(db) = book.debts.get(&(mk, td)) else {
                continue;
            };
            for step in &sets[d] {
                if let Some(st) = book.steps.get(&(mk, td, *step)) {
                    debt += owed(st.units, db.sd, db.shares) as u128;
                }
            }
        }
        if debt == 0 {
            return GRAIN;
        }
        let min = self.m.s2.markets[&mk].params.cover.cover_min as u128;
        x.max((min * GRAIN as u128).div_ceil(debt).min(GRAIN as u128) as u64)
    }

    /// T `cover` (`detach`, `settle`): the named steps whole, one purchase a
    /// token; where both tokens are covered, the two covers pay each other
    /// first at the pool's price before them. `Err`: an ALARM.
    pub(crate) fn cover_whole(&mut self, mk: u32, sets: &Sets, cause: u8, at: u32) -> R<()> {
        if sets[0].is_empty() && sets[1].is_empty() {
            return Ok(());
        }
        let f = self.f();
        let m = self.m.markets[&mk].clone();
        let pen_ppm = self.m.s2.markets[&mk].params.pos.penalty_ppm;
        let mut sides: [Vec<Whole>; 2] = [vec![], vec![]];
        let mut want = [0u64; 2];
        for d in 0..2 {
            let (td, _) = self.pair(mk, d);
            let Some(db) = self.m.s2.margin.debts.get(&(mk, td)) else {
                continue;
            };
            let (sd0, sh0) = (db.sd, db.shares);
            let mut steps = sets[d].clone();
            steps.sort();
            for step in steps {
                let book = &mut self.m.s2.margin;
                let st = book.steps.remove(&(mk, td, step)).expect("a due step");
                let db = book.debts.get_mut(&(mk, td)).expect("row");
                let mut removed = mul_div_ceil(st.units, sd0, sh0).min(db.sd);
                db.shares -= st.units;
                if db.shares == 0 {
                    removed = db.sd;
                }
                db.sd -= removed;
                db.steps -= 1;
                let debt = ceil_atoms(removed);
                db.residual += fp(debt) - removed;
                want[d] = want[d].checked_add(debt).ok_or("overflow")?;
                sides[d].push(Whole { step, st, debt });
            }
        }
        // T `settle`.
        let spot = [m.x, m.y];
        let mut cross = [0u64; 2];
        // PLANTED (CvNoCross): each buys all it owes.
        if want[0] > 0 && want[1] > 0 && !f.has(Fault::CvNoCross) {
            let q_of_b = mul_div(want[0] as u128, spot[1] as u128, spot[0] as u128);
            if want[1] as u128 <= q_of_b {
                cross[1] = want[1];
                cross[0] = mul_div(want[1] as u128, spot[0] as u128, spot[1] as u128) as u64;
            } else {
                cross[0] = want[0];
                cross[1] = q_of_b as u64;
            }
        }
        let mut sold = [0u64; 2];
        let mut fees = [0u64; 2];
        let mut bought: [Bought; 2] = Default::default();
        for d in [1usize, 0] {
            if want[d] == 0 {
                continue;
            }
            let before = {
                let m = &self.m.markets[&mk];
                (m.x, m.y)
            };
            let b = self.buy_exact(mk, d, want[d] - cross[d])?;
            self.cover_moved(mk, d, before);
            // PLANTED (CvFeeOnCrossed): the fee on the crossed part too.
            let crossed_fee = if f.has(Fault::CvFeeOnCrossed) {
                cross[1 - d]
            } else {
                0
            };
            fees[d] = fee_on(b.paid + crossed_fee, m.fee_ppm);
            sold[d] = narrow(b.paid as u128 + cross[1 - d] as u128 + fees[d] as u128)?;
            if want[d] - cross[d] > b.got {
                return no(text::UNSUPPLIED);
            }
            bought[d] = b;
        }
        for d in 0..2 {
            if sides[d].is_empty() {
                continue;
            }
            let (td, tc) = self.pair(mk, d);
            let price = if d == 0 {
                (spot[1], spot[0])
            } else {
                (spot[0], spot[1])
            };
            let (mut collected, mut charged, mut dust, mut accounts) = (0u64, 0u64, 0u64, 0u32);
            let mut owed = 0i128;
            for lv in &sides[d] {
                let st = &lv.st;
                // PLANTED (CvCostEvenly): equal shares, whatever each group owed.
                let cost = if f.has(Fault::CvCostEvenly) {
                    sold[d].div_ceil(sides[d].len() as u64)
                } else {
                    self.cost(lv.debt, sold[d], want[d], price)
                };
                // What the group's members hold for certain (as in a cover in part).
                let base = st.locked.saturating_sub(st.slack);
                let pay = cost.min(base);
                let pen = self.charge(cost, pen_ppm).min(base - pay);
                if cost > pay {
                    return no(text::SHORT);
                }
                // THE GROUP IS CLOSED: one record, whatever its members. Each keeps his
                // part of `surplus` when he hands over; what their roundings leave of it
                // is the pool's when the last of them has.
                let surplus = base - pay - pen;
                dust += st.locked - base;
                owed += st.locked as i128 - surplus as i128;
                self.m.s2.margin.closed.insert(
                    (mk, td, lv.step, st.round),
                    margin::Closed {
                        all: st.units,
                        units: st.units,
                        kept: st.kept,
                        surplus,
                        left: surplus,
                        members: st.members,
                        covers: st.covers + 1,
                        seq: 0,
                        time: at,
                        bought: st.bought.add(a_unit(lv.debt, st.kept, st.units)),
                        charged: st.charged.add(a_unit(pen, st.kept, st.units)),
                    },
                );
                let ratio = if st.ratio.is_zero() {
                    margin::rung(lv.step, f)
                } else {
                    st.ratio
                };
                self.x2.cover_steps.push(StepCover {
                    market: mk,
                    token: td,
                    step: lv.step,
                    round: st.round,
                    num: 0,
                    members: st.members,
                    units: st.units,
                    covered: st.units,
                    ratio,
                    written: W::default(),
                    bought: lv.debt,
                    locked: st.locked,
                    slack: st.slack,
                    cost,
                    charge: pen,
                    surplus,
                    seq: 0,
                });
                accounts += st.members;
                charged += pen;
                collected = collected.checked_add(cost).ok_or("overflow")?;
            }
            self.owe(mk, tc, owed);
            self.cover_books(mk, d, fees[d], charged, collected, sold[d], dust)?;
            self.pay_fills(mk, d, &bought[d].fills)?;
            let seq = self.cover_seq();
            let first = self.x2.cover_steps.len() - sides[d].len();
            for c in &mut self.x2.cover_steps[first..] {
                c.seq = seq;
            }
            for lv in &sides[d] {
                let key = (mk, td, lv.step, lv.st.round);
                if let Some(cl) = self.m.s2.margin.closed.get_mut(&key) {
                    cl.seq = seq;
                }
            }
            self.x2.covers.push(CoverEvent::CoverMade {
                market: mk,
                token: td,
                cause,
                time: at,
                bought: bought[d].got + cross[d],
                sold: sold[d],
                fee: fees[d],
                charge: charged,
                from_pool: bought[d].from_pool,
                crossed: cross[d],
                part_ppm: 0,
                accounts,
                seq,
            });
        }
        Ok(())
    }

    /// T `r4_covers`: `after` runs with the covers it makes necessary made
    /// FIRST, from the state as it stood: in part where that can be done,
    /// else whole steps. `Err`: `after` was refused, or it leaves a step of
    /// its own making past the line; or an alarm.
    pub(crate) fn covers<T>(
        &mut self,
        mk: u32,
        cause: u8,
        after: &dyn Fn(&mut Run) -> R<T>,
    ) -> R<T> {
        let f = self.f();
        // PLANTED (CvAfterAction): the action first, then what it left due.
        if f.has(Fault::CvAfterAction) && cause == ACTION && !self.x2.covering {
            let answer = after(self)?;
            self.x2.covering = true;
            self.covers(mk, cause, &|_| Ok(()))?;
            self.x2.covering = false;
            return Ok(answer);
        }
        match self.covers_first(mk, cause, after)? {
            Some((trial, answer)) => {
                *self = trial;
                Ok(answer)
            }
            None => self.collected(mk, after),
        }
    }

    /// The rounds of `covers`: the covers are made here; answered is the run
    /// of `after` on a copy that found nothing more to cover (none: the
    /// rounds ran out).
    pub(crate) fn covers_first<T>(
        &mut self,
        mk: u32,
        cause: u8,
        after: &dyn Fn(&mut Run) -> R<T>,
    ) -> R<Option<(Run, T)>> {
        let f = self.f();
        let rounds = 2 * self.m.s2.markets[&mk].params.pos.steps_max + ROUNDS_MORE;
        let now = self.time;
        for round in 0..rounds {
            let mut trial = self.clone();
            // (The collection, before the action's own effect: of what the covers made
            // so far have left to hand over, too; and what the effect's own payment needs.)
            let answer = trial.collected(mk, after)?;
            let failing = trial.failing(mk);
            let mut sets: Sets = Default::default();
            for (d, step) in &failing {
                let (td, _) = self.pair(mk, *d);
                if self.m.s2.margin.steps.contains_key(&(mk, td, *step)) {
                    sets[*d].push(*step);
                }
            }
            if sets[0].is_empty() && sets[1].is_empty() {
                if !failing.is_empty() {
                    return no(margin::text::PAST_LINE);
                }
                return Ok(Some((trial, answer)));
            }
            // PLANTED (CvAlwaysWhole): a due step is covered whole at once.
            if round + ROUNDS_WHOLE < rounds && !f.has(Fault::CvAlwaysWhole) {
                let test = |x: u64| {
                    let mut t = self.clone();
                    t.cover_frac(mk, &sets, x, cause, now).is_ok()
                        && t.collected(mk, after).is_ok()
                        && !t.failing(mk).iter().any(|(d, j)| sets[*d].contains(j))
                };
                if test(GRAIN - 1) {
                    let x = self.least(mk, &sets, least_fraction(&|x| x == GRAIN || test(x)));
                    // PLANTED (CaPartSmaller): one part of `GRAIN` less than the least.
                    let x = x - (x > 1 && f.has(Fault::CaPartSmaller)) as u64;
                    let mut t = self.clone();
                    if x < GRAIN && t.cover_frac(mk, &sets, x, cause, now).is_ok() {
                        *self = t;
                        continue;
                    }
                }
            }
            self.cover_whole(mk, &sets, cause, now)?;
        }
        Ok(None)
    }

    /// T `accrue`: interest for `secs` seconds on one token's debt.
    fn accrue(&mut self, mk: u32, d: usize, secs: u32) -> R<()> {
        let (td, _) = self.pair(mk, d);
        let f = self.f();
        let db = self.m.s2.margin.debts.get_mut(&(mk, td)).expect("row");
        if db.sd == 0 || secs == 0 {
            return Ok(());
        }
        let charged = margin::interest(db.sd, db.rate, secs, f);
        db.sd = db.sd.checked_add(charged).ok_or("overflow")?;
        // PLANTED (MgInterestNotBooked): charged to the debt and booked to nobody.
        if !f.has(Fault::MgInterestNotBooked) {
            db.earned += charged;
        }
        db.time += secs;
        Ok(())
    }

    /// T `triggered`: the steps of one token past the line `secs` on,
    /// nothing else having changed.
    fn triggered(&self, mk: u32, d: usize, secs: u32) -> Vec<i32> {
        let (td, _) = self.pair(mk, d);
        let Some(db) = self.m.s2.margin.debts.get(&(mk, td)) else {
            return vec![];
        };
        if db.shares == 0 {
            return vec![];
        }
        let more = margin::interest(db.sd, db.rate, secs, self.f());
        self.failing_side(mk, d, more)
    }

    /// T `catch_up_gap`: interest over the `left` seconds since it was last
    /// charged, in virtual time: it runs to the moment the first step comes
    /// to its line, that step is covered there for the least that holds to
    /// the gap's end, and the rest go on from that moment.
    pub(crate) fn gap(&mut self, mk: u32, mut left: u32) -> R<()> {
        let most = 4 * self.m.s2.markets[&mk].params.pos.steps_max + ROUNDS_MORE;
        let mut rounds = 0u32;
        // PLANTED (CvGapIgnored): interest for the whole gap at once.
        while !self.f().has(Fault::CvGapIgnored) {
            let mut first: Option<(u32, usize, Vec<i32>)> = None;
            for d in 0..2 {
                if self.triggered(mk, d, left).is_empty() {
                    continue;
                }
                let (mut lo, mut hi) = (0, left);
                if !self.triggered(mk, d, 0).is_empty() {
                    hi = 0;
                }
                while lo + 1 < hi {
                    let mid = lo + (hi - lo) / 2;
                    if self.triggered(mk, d, mid).is_empty() {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                if first.as_ref().is_none_or(|f| hi < f.0) {
                    first = Some((hi, d, self.triggered(mk, d, hi)));
                }
            }
            let Some((secs, d, steps)) = first else {
                break;
            };
            for side in 0..2 {
                self.accrue(mk, side, secs)?;
            }
            left -= secs;
            rounds += 1;
            self.gap_cover(mk, d, &steps, left, rounds > most)?;
        }
        for side in 0..2 {
            self.accrue(mk, side, left)?;
        }
        Ok(())
    }

    /// T `r4_gap_cover`: a cover at a moment inside the gap: the least part
    /// that holds to the END of the gap, else the whole steps.
    fn gap_cover(&mut self, mk: u32, d: usize, steps: &[i32], left: u32, whole: bool) -> R<()> {
        let mut sets: Sets = Default::default();
        sets[d] = steps.to_vec();
        let at = self.time - left;
        if !whole && !self.f().has(Fault::CvAlwaysWhole) {
            let holds = |x: u64| {
                let mut t = self.clone();
                t.cover_frac(mk, &sets, x, INTEREST, at).is_ok()
                    && t.accrue(mk, d, left).is_ok()
                    && !t.failing_side(mk, d, 0).iter().any(|j| steps.contains(j))
            };
            if holds(GRAIN - 1) {
                let x = self.least(mk, &sets, least_fraction(&|x| x == GRAIN || holds(x)));
                // PLANTED (CaPartSmaller): one part of `GRAIN` less than the least.
                let x = x - (x > 1 && self.f().has(Fault::CaPartSmaller)) as u64;
                let mut t = self.clone();
                if x < GRAIN && t.cover_frac(mk, &sets, x, INTEREST, at).is_ok() {
                    *self = t;
                    return Ok(());
                }
            }
        }
        self.cover_whole(mk, &sets, INTEREST, at)
    }
}

// ===== the reads ================================================================

impl crate::model::Model {
    /// THE BANDS a trade begun at `time` pays where its pool leg hands the pool base
    /// (`base_in`) or quote, over the pool's reserve of that token: each the reserve at which
    /// it begins and its rate, ppm. The surcharge's bands (part 1) and, while a chase row of
    /// the token stands, the greater of them and the no chase bands at every reserve. What a
    /// take lays out as it begins; a page's quote is its own copy of this arithmetic. The
    /// surcharge's part is that of the market's last clock step (a take at a later second
    /// steps the clock first); the no chase line is read at `time`.
    pub fn bands(&self, market: u32, base_in: bool, time: u32) -> Vec<(u64, u64)> {
        let Some(m) = self.markets.get(&market) else {
            return vec![];
        };
        let run = self.run(time, "");
        let chase = run.chase2(market, base_in, m.fee_ppm);
        run.schedule2(market, base_in, m.fee_ppm, &chase).bands
    }

    /// THE READ `position(account, market)`: the account's position AS IT TRULY IS NOW,
    /// whatever covers its group has had since the row was last written: the row brought
    /// to date by the hand-over's own arithmetic (`Book::now`), and nothing written. What
    /// a page shows, and what every test of "what does this account owe and hold" reads.
    /// `units` 0: its group was covered whole and nothing is owed; `owes` is then what its
    /// margin row has yet to hand the pool's row. None: no row.
    pub fn position(&self, account: &str, market: u32) -> Option<margin::Now> {
        let p = self
            .s2
            .margin
            .positions
            .get(&(account.to_string(), market))?;
        // PLANTED (CaReadStale): the row as it stands.
        if self.faults.has(Fault::CaReadStale) {
            return Some(margin::Now {
                token: p.token,
                step: p.step,
                units: p.units,
                principal: p.principal,
                cost: p.cost,
                keeps: p.held,
                answers: p.units,
                ..margin::Now::default()
            });
        }
        self.s2.margin.now(market, p, self.faults).ok()
    }

    /// THE READ `payable(market, token)`: HOW MUCH OF `token` THE POOL'S ROW CAN PAY OUT
    /// IN ONE ACTION RIGHT NOW, so that a form turns its button off, with the reason,
    /// before the press. Nothing is written. See [`Payable`] for its three figures and
    /// what each costs.
    pub fn payable(&self, market: u32, token: u32) -> Payable {
        let row = Address::pool(market);
        let book = &self.s2.margin;
        let holds = self.ledger.balance(&row, token);
        // PLANTED (CaReadForgetsPot): what the row owes the orders' row is not taken off.
        let due = match self.faults.has(Fault::CaReadForgetsPot) {
            true => 0,
            false => book.paid_due(market, token) as i128,
        };
        let comes = book.owed(market, token) - due;
        let once_all = (holds as i128 + comes).clamp(0, u64::MAX as i128) as u64;
        // The collection of one action, on a copy: the one every action makes, then as
        // far as the most.
        let mut run = self.run(0, "");
        let collected = run.collect(market).and_then(|_| {
            // PLANTED (CaReadPastMost): and on, for everybody who is behind.
            if self.faults.has(Fault::CaReadPastMost) {
                while let Some(who) = run.m.s2.margin.late(market, self.faults) {
                    if !run.hand_over(&who, market)? {
                        break;
                    }
                }
                return Ok(());
            }
            run.collect_to_the_most(market)
        });
        let now = match collected {
            Ok(()) => run.m.ledger.balance(&row, token),
            Err(_) => holds,
        };
        Payable {
            holds,
            now,
            once_all,
        }
    }

    /// ALL THAT THE COVER RULE READS for `account`'s position in `market`
    /// ([`LineOf`]), and the token owed. None: no position.
    pub fn line_of(&self, account: &str, market: u32) -> Option<(u32, LineOf)> {
        let p = self
            .s2
            .margin
            .positions
            .get(&(account.to_string(), market))?;
        // A position whose group was covered whole owes nothing, whatever its row still
        // says: no line.
        // PLANTED (CaLineReadStale): the row as it stands.
        if self.s2.margin.group(market, p).is_none() && !self.faults.has(Fault::CaLineReadStale) {
            return None;
        }
        let (m, m2) = (self.markets.get(&market)?, self.s2.markets.get(&market)?);
        let db = self.s2.margin.debts.get(&(market, p.token))?;
        let f = self.faults;
        let quote_owed = p.token == m.quote;
        let of = LineOf {
            quote_owed,
            ratio: self.s2.margin.ratio(market, p.token, p.step, f),
            shares: db.shares,
            sd: db.sd,
            rate: db.rate,
            since: db.time,
            k: m.k,
            fee_ppm: m.fee_ppm,
            params: m2.params.pos,
            average_reserve: margin::line_reserve(m, m2.slow, quote_owed, f),
        };
        Some((p.token, of))
    }

    /// THE READ `coverLine(account, market)` at `time`. None: nothing is owed.
    /// The figures are [`forced_cover`]'s own, in the read's declared form.
    pub fn cover_line(&self, account: &str, market: u32, time: u32) -> Option<CoverLine> {
        let (token, of) = self.line_of(account, market)?;
        let line = line(&of, time, self.faults);
        const YEAR: u32 = 31_536_000;
        let within = |t: &u32| *t <= time.saturating_add(YEAR);
        Some(CoverLine {
            token,
            at: line.at,
            in_a_day: line.in_a_day,
            due_at: line.due_at.filter(within).unwrap_or(0),
        })
    }

    /// THE READ `coverLineAfter(account, market, the action)` at `time`: the
    /// line of the state the action would leave, were `account` to send it
    /// now; or that it would collect only, and for how many (no line then); or
    /// its refusal. Nothing is kept.
    pub fn cover_line_after(
        &self,
        time: u32,
        account: &str,
        market: u32,
        action: &crate::model::Action,
    ) -> Result<LineAfter, String> {
        // PLANTED (JnQuoteFreeStep): the line he would have were a step free for him.
        if self.faults.has(Fault::JnQuoteFreeStep) {
            let mut free = self.clone();
            if let Some(m2) = free.s2.markets.get_mut(&market) {
                m2.params.pos.steps_max = m2.params.pos.steps_max.saturating_add(1);
            }
            let (next, _) = free.step(time, account, action)?;
            return Ok(LineAfter::Line(next.cover_line(account, market, time)));
        }
        let (next, out) = self.step(time, account, action)?;
        // AT THE MOST IT MAY COLLECT the action would be a collection only: the read
        // says so, and how many; never the line of a state where what was asked is not
        // done.
        // PLANTED (CaReadCollected): that state's line, as if the action were done.
        match out.result {
            Answer::Collected(n) if !self.faults.has(Fault::CaReadCollected) => {
                Ok(LineAfter::Collects(n))
            }
            _ => Ok(LineAfter::Line(next.cover_line(account, market, time))),
        }
    }
}

// ===== what must hold ===========================================================

/// NO DEFAULT (the owner, 18 Dec; r4 section 10, S2; T `check::s2_liquidate_all`
/// and `s2_at_average`): were every position of a market covered whole now,
/// every atom of debt would be bought and every step's collateral would pay
/// its own cover in full. Twice: against the pool and the orders as they
/// stand; and against the pool alone, set to the reserves the slow average
/// values it at. Any shortfall fails (T lets a few atoms of rounding pass).
fn no_default(m: &crate::model::Model, mk: u32, at_average: bool) -> Result<(), String> {
    let (market, m2) = (&m.markets[&mk], &m.s2.markets[&mk]);
    let mut sets: Sets = Default::default();
    for (d, token) in [market.base, market.quote].into_iter().enumerate() {
        sets[d] =
            m.s2.margin
                .steps
                .range((mk, token, i32::MIN)..=(mk, token, i32::MAX))
                .map(|((_, _, step), _)| *step)
                .collect();
    }
    let mut run = m.run(m2.time, "");
    let how = if at_average {
        let k = market.k;
        let mut x = margin::ref_reserve(k, m2.slow, false).saturating_add(1);
        let mut y = margin::ref_reserve(k, m2.slow, true).saturating_add(1);
        while (x as u128) * (y as u128) < k && x < u64::MAX && y < u64::MAX {
            x += 1;
            y += 1;
        }
        let pool = run.mk(mk);
        (pool.x, pool.y) = (x, y);
        run.m.levels.retain(|key, _| key.0 != mk);
        run.m.orders.retain(|_, o| o.market != mk);
        "the pool at the average, no orders"
    } else {
        "the pool and the orders as they stand"
    };
    run.cover_whole(mk, &sets, CLOCK, m2.time)
        .map_err(|e| format!("no default: market {mk}, every position covered ({how}): {e}"))?;
    for token in [market.base, market.quote] {
        if run
            .m
            .s2
            .margin
            .debts
            .get(&(mk, token))
            .is_some_and(|d| d.sd != 0)
        {
            return Err(format!(
                "no default: market {mk}, every position covered ({how}): debt is left"
            ));
        }
    }
    Ok(())
}

/// What must hold of this part's state after every accepted action: no step
/// is left past its line (every action that could bring one there covers it
/// first), and NO DEFAULT. Read with nothing planted, whatever is planted in
/// the model.
pub fn check_state(m: &crate::model::Model) -> Result<(), String> {
    if !m.s2.is_open(margin::BIT) {
        return Ok(());
    }
    let busy: std::collections::BTreeSet<u32> =
        m.s2.margin.steps.keys().map(|(mk, _, _)| *mk).collect();
    if busy.is_empty() {
        return Ok(());
    }
    let mut clean = m.clone();
    clean.faults = crate::fault::Faults::NONE;
    for mk in busy {
        if !clean.markets.contains_key(&mk) || !clean.s2.markets.contains_key(&mk) {
            continue;
        }
        let due = clean.run(0, "").failing(mk);
        if !due.is_empty() {
            return Err(format!(
                "cover: market {mk}: steps are left past their line (token owed 0 base, 1 quote; step): {due:?}"
            ));
        }
        // PLANTED (CvNoDefaultSilent): nobody looks.
        if m.faults.has(Fault::CvNoDefaultSilent) {
            continue;
        }
        no_default(&clean, mk, false)?;
        no_default(&clean, mk, true)?;
    }
    Ok(())
}
