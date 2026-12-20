//! Stage 2 of `ex` (actions-2.md): what it adds to the state, its actions,
//! its events, and the places where it changes a stage 1 action.
//!
//! THIS FILE holds the sub-stages 2a (the margin account and the moves), 2b
//! (the clock and the band) and 2f (the gradual pool exit), and the places
//! where 2c and 2d (src/debt.rs: borrowing, the line, covers) come into an
//! action. 2e (lending by people) is in `lend.rs`, behind the bit LEND, which
//! `built` holds (rule 17 is not built). `params::bit::BUILT` tells rule 20
//! what the build has.
//!
//! Stage 1's code calls in here at a handful of marked places (`*2` in
//! model.rs); nothing of stage 1 is copied.

use crate::clock::{self, Band};
use crate::fault::Fault;
use crate::ledger::{Address, EX};
use crate::math::{largest, mul_div_floor, Ratio, BUY, MIN_RESERVE};
use crate::model::{
    add, no, Action, Answer, Data, Event, Legs, LevelKey, Model, Run, TakeResult, R,
};
use crate::params::{bit, MarginParams, PPM};
use crate::wide::{w, W};
use std::collections::BTreeMap;

/// Per token of a market (base, quote): what is owed of it, and the two
/// figures of the exit queue and of losses that I1' counts.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Debt {
    /// `SD`: total debt in atoms.
    pub sd: u64,
    /// `DS`: total debt shares.
    pub ds: u128,
    pub icarry: u64,
    /// Ppm a year.
    pub rate: u32,
    pub stepped: u32,
    pub notice_until: u32,
    /// `OWED`: interest owed to lenders.
    pub owed: u64,
    /// `A`: lenders' interest per lendable atom, Q64.
    pub a: u128,
    /// `LIN`: lendable atoms that earn.
    pub lin: u64,
    /// A rank; 0: none.
    pub earn_edge: u32,
    /// `EXITDUE`: what slices have paid and leavers have not claimed.
    pub exit_due: u64,
    pub lost: u64,
    /// `DUE` (run 5, 19 Dec): what the POOL row owes accounts on their position rows: the
    /// sum of their `due[t]`.
    pub due: u64,
}

/// `qacc` counts atoms per stake unit in steps of 2^-160 (rule 18).
pub const QACC_BITS: u32 = 160;
/// Rule 18: a generation takes a request only while its stake units stay
/// under 2^112, so that what one slice cannot state in `qacc` is under
/// 2^(112 - 160) = 2^-48 of an atom.
pub const QS_LIMIT: u128 = 1 << 112;

/// `(floor(stake * (acc - acc0) / 2^160), what that floor left, in 2^-160 atoms)`.
/// Nothing when a figure does not fit.
pub fn exit_earned(stake: u128, acc: W, acc0: W) -> Option<(u64, W)> {
    if acc < acc0 || acc.bits() > 256 {
        return None;
    }
    let all = w(stake).mul(acc.sub(acc0));
    let whole = all.shr(QACC_BITS);
    Some((whole.to_u64()?, all.sub(whole.shl(QACC_BITS))))
}

/// One generation of the exit queue.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct QGen {
    /// `QR`: shares waiting.
    pub qr: u64,
    /// `QS`: stake units; the sum of its rows' stakes.
    pub qs: u128,
    /// `qacc`: put aside per stake unit, Q160 in 256 bits; base, quote.
    pub acc: [W; 2],
    /// `qrem`: what slices put aside and `qacc` does not state yet, with the
    /// fractions of an atom its rows left behind; in 2^-160 atoms.
    pub rem: [W; 2],
    /// Shares wait in it (`QR > 0`): it is LIVE.
    pub open: bool,
    /// Its EXIT rows (so that the last one can sweep the rounding).
    pub n: u32,
    /// What its slices paid and its rows have not claimed, with what rows
    /// brought along as `owed`; base, quote. Their sum over the generations
    /// is `EXITDUE`.
    pub due: [u64; 2],
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Queue {
    /// The number of the newest generation; 0: there never was one.
    pub qg: u32,
    pub gens: BTreeMap<u32, QGen>,
    /// `RETIRED`: shares slices took out of `T` that are not yet burnt.
    pub retired: u64,
    pub paid_at: u32,
    pub qcarry: u64,
    /// EXIT rows of the market, over all generations.
    pub rows: u32,
}

impl Queue {
    /// The LIVE generations (shares wait in them), oldest first, each with its `QR`.
    pub fn live(&self) -> Vec<(u32, u64)> {
        self.gens
            .iter()
            .filter(|(_, g)| g.qr > 0)
            .map(|(g, gen)| (*g, gen.qr))
            .collect()
    }
    /// The shares waiting, over all generations.
    pub fn waiting(&self) -> u128 {
        self.gens.values().map(|g| g.qr as u128).sum()
    }
}

/// What stage 2 adds to a market.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Market2 {
    pub params: MarginParams,
    /// THE CLOCK: the time of the last clock step, and the average (Q48 log2 price).
    pub time: u32,
    pub slow: i64,
    /// K1'S TURN (run 5, the coordinator's decision on K1's order, 19 Dec): the place of
    /// the token whose weakest position K1's next cover step looks at FIRST (1 quote, at
    /// first; 0 base). After a step that covered, it is the token that step did NOT cover.
    pub cover_turn: u8,
    /// Base, quote.
    pub debt: [Debt; 2],
    pub queue: Queue,
}

/// A person's margin account in one market, as `ex` has counted it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Position {
    pub held: [u64; 2],
    /// Debt shares.
    pub ds: [u128; 2],
    pub lend_orders: u16,
    /// DUE FROM THE POOL (run 5, 19 Dec), base and quote: what the POOL row could not pay
    /// this account in an action whose purpose the payment was not (the interest of its
    /// lend orders that left; a cover step's excess). Claimed by `claimDue`. It is neither
    /// collateral nor set against a debt; the row stays while either figure is over 0.
    pub due: [u64; 2],
}

/// A person's request to leave a pool.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Exit {
    pub g: u32,
    pub stake: u128,
    pub acc0: [W; 2],
    pub taken: [u64; 2],
    pub owed: [u64; 2],
    pub shares_in: u64,
    pub burnt: u64,
}

/// (Model only.) Run 4's candidate "a cover step has a worst price":
/// MEASURED, NOT ADOPTED. `Off` is the contract (K4: a cover's legs are not
/// bounded). The others are the shapes measured by `tests/adv.rs`
/// `adv_cover_worst_price`; none applies while the band is off.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CoverWorst {
    #[default]
    Off,
    /// A cover's legs take nothing beyond the band's edge from the average
    /// as it stands when the step begins. The cover still carries the
    /// average (D28), so the next step's edge lies lower.
    Edge,
    /// The edge is taken from the average as the block's clock step left it
    /// (the block's opening average): every cover of a block has one floor.
    /// The cover still carries the average.
    Opening,
    /// A cover's legs are bounded like any trade's, and the cover does not
    /// carry the average.
    Plain,
}

/// (Model only.) THE LEAVER'S-WAIT TRIAL (run 5, 19 Dec): MEASURED, NOT A RULE. `Off` is
/// the contract (rule 18: a request to leave a pool waits in the exit queue and is paid by
/// the queue's rate, within the floors and the debt limit; no bound in time). The others are
/// the shapes `tests/adv.rs` (`adv_leavers_wait`) and the streams measure; no vector, no rule
/// text and no default sets them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LeaverTrial {
    #[default]
    Off,
    /// B1, the literal transfer of a lender's notice: a request stands as a notice of
    /// `notice_secs` (the rate of both tokens climbs, `notice_until`); at or after its end
    /// a press (anybody's `poke`, the leaver's `claimExit`) makes the covers its leaving
    /// causes first, as rule 16b's (weakest first, the least cover after which the weakest
    /// is inside its line WITHOUT the reserve of the WHOLE request, penalty to the fee pot,
    /// counted in `covers_per_action`), and then what the floors AND THE DEBT LIMIT allow
    /// of it leaves; the rest waits on.
    Notice,
    /// B2: the same, and the covers go on (weakest first, the least amount) until the whole
    /// request fits the debt limit too. This covers positions inside their own line.
    ToLimit,
    /// B0: as B1, but the covers are asked only for the shares the debt limit lets leave as
    /// the state stands: nobody is covered for reserve that then stays.
    WithinLimit,
}

/// (Model only; the trial's.) What a press did for requests whose notice had ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Leaving {
    /// The cover steps a leaving caused (the LAST of the action's cover steps), and of them
    /// those of a position that was inside its own line as the state stood.
    pub covers: u32,
    pub covers_inside: u32,
    /// Requests the press did not move because the action's cover steps ran out (or
    /// somebody was still outside after K1): the next press goes on.
    pub kept: u32,
    /// Requests of which shares left by the press, and the shares.
    pub left: u32,
    pub shares: u64,
}

/// actions-2.md section 2, "In `ex`".
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct State {
    /// Rule 20: the parts that are open, and the parts this build has.
    pub open: u32,
    pub built: u32,
    /// Rule 20 (A2, run 2): the time of the `setOpen` that last opened
    /// BORROW. The rate of a market starts there (C3's gate).
    pub borrow_since: u32,
    /// What a new market starts with.
    pub defaults: MarginParams,
    pub markets: BTreeMap<u32, Market2>,
    /// By (account, market). A row whose figures are all 0 is not kept.
    pub positions: BTreeMap<(String, u32), Position>,
    /// By (account, market).
    pub exits: BTreeMap<(String, u32), Exit>,
    /// THE LEND INDEX (the entries with `SL > 0`) and what a level's open generation gains: by (level, generation).
    pub lend: BTreeMap<(LevelKey, u32), LendGen>,
    /// What an order of kind LEND gains, by order.
    pub lend_orders: BTreeMap<u64, LendOrder>,
    /// (Model only.) The positions that owe, each with the count of the
    /// borrow that made it owe: for the planted fault that covers the oldest.
    pub owing: BTreeMap<(String, u32), u64>,
    pub borrows: u64,
    /// (Model only; kept only under the planted fault `WeakestByBorrowed`.)
    /// The atoms each position borrowed, by token place.
    pub borrowed: BTreeMap<(String, u32), [u64; 2]>,
    /// (Model only; not the contract.) The candidate's switch, and, kept
    /// only under `Opening`, each market's average as its last clock step
    /// left it.
    pub cover_worst: CoverWorst,
    /// MODEL ONLY: the part of the debt a cover step took under the rule before run 5's K3
    /// (the parameter `cover_step_ppm`, STRUCK from `MarginParams` on the coordinator's 22:30
    /// decision, D: no rule reads it). Read only with `CoverNotToInside` planted; the
    /// measure `Model::liquidate_all` sets it to the whole.
    pub old_cover_step_ppm: u32,
    /// THE SERVICE'S RULE where a position cannot be covered in full (run 5, the 22:30
    /// decision, H): a cover step that would reach K5's cap or K6 is NOT made; the position
    /// is left outside and event 19 says so. Only a state made by hand can ask it (a vector's
    /// `config.noBooking` beside `config.byHand`): no action makes such a state. Off, the
    /// model's K6 books: the detector the tests read ("K6 books nothing").
    pub no_booking: bool,
    pub opening: BTreeMap<u32, i64>,
    /// (Model only; not the contract.) The leaver's-wait trial's switch, and, kept only
    /// while it is on, the end of each waiting request's notice, by (account, market).
    pub leaver: LeaverTrial,
    pub exit_ends: BTreeMap<(String, u32), u32>,
}

/// What a level's OPEN generation gains (section 2). Kept while an order of
/// kind LEND rests in the generation; in THE LEND INDEX while `sl > 0`.
/// Run 5 (the coordinator's 21:50 decision, C: NO THINNING): the row is the
/// lendable total and ONE notice figure. A noticed order counts WHOLE in W
/// until it has left, and earns nothing from `giveNotice` on (the 19:40
/// line, (1)): the earning size `SL - SN` is all the row still has to know
/// of notices. (The two batches, their bases, `due` and the side rule of
/// commit 4954408f82 are gone; that commit stays as the measured alternative.)
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LendGen {
    /// `SL`: shares of its lendable orders, under notice or not: what W counts.
    pub sl: u128,
    /// `SN`: of those, the shares under notice: they earn nothing.
    pub sn: u128,
    pub gacc: u128,
    pub snap_a: u128,
}

impl LendGen {
    /// The shares that gave no notice, `SL - SN`: they alone earn.
    pub fn free(&self) -> u128 {
        self.sl.saturating_sub(self.sn)
    }
}

/// What an ORDER of kind LEND gains (section 2), with where it rests.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LendOrder {
    pub owner: String,
    pub key: LevelKey,
    pub g: u32,
    /// Its lendable shares: its `s`, or 0.
    pub sl: u128,
    pub gacc0: u128,
    pub ifix: u64,
    pub itaken: u64,
    pub notice_ends: u32,
}

impl State {
    pub fn new() -> State {
        State {
            open: 0,
            built: bit::BUILT,
            borrow_since: 0,
            defaults: MarginParams::default(),
            markets: BTreeMap::new(),
            positions: BTreeMap::new(),
            exits: BTreeMap::new(),
            lend: BTreeMap::new(),
            lend_orders: BTreeMap::new(),
            owing: BTreeMap::new(),
            borrowed: BTreeMap::new(),
            borrows: 0,
            cover_worst: CoverWorst::Off,
            old_cover_step_ppm: 100_000,
            no_booking: false,
            opening: BTreeMap::new(),
            leaver: LeaverTrial::Off,
            exit_ends: BTreeMap::new(),
        }
    }

    pub fn is_open(&self, part: u32) -> bool {
        self.open & part == part
    }

    /// THE WEAKEST INDEX's first entry for token `t` of a market: the
    /// position owing `t` with the least collateral per debt share, by
    /// `(rkey, account)`. `skip`: an account passed over (K1: the sender's).
    /// (The model keeps no index: it reads the positions.)
    pub fn weakest(
        &self,
        market: u32,
        t: usize,
        skip: Option<&str>,
    ) -> Option<(&String, &Position)> {
        self.positions
            .iter()
            .filter(|((a, mk), p)| *mk == market && p.ds[t] > 0 && Some(a.as_str()) != skip)
            .min_by_key(|((a, mk), p)| {
                // PLANTED (WeakestByBorrowed): the atoms borrowed stand for the shares.
                let shares = self
                    .borrowed
                    .get(&(a.to_string(), *mk))
                    .filter(|b| b[t] > 0)
                    .map_or(p.ds[t], |b| (b[t] as u128) << 32);
                (crate::debt::rkey(p.held[1 - t], shares), a.clone())
            })
            .map(|((a, _), p)| (a, p))
    }

    /// Event 7's `weakC`, `weakS`: `held[c]` and `ds[t]` of `weakest(t)`; both 0: none.
    pub fn weak_figures(&self, market: u32, t: usize) -> (u64, u128) {
        self.weakest(market, t, None)
            .map_or((0, 0), |(_, p)| (p.held[1 - t], p.ds[t]))
    }

    /// live-2.md derivation 7: `(waiting, claimable)` of an exit. Nothing
    /// when there is none, or a figure does not fit.
    pub fn exit_figures(&self, account: &str, market: u32) -> Option<(u64, [u64; 2])> {
        let e = self.exits.get(&(account.to_string(), market))?;
        let gen = self.markets.get(&market)?.queue.gens.get(&e.g)?;
        let waiting = if gen.qr > 0 && gen.qs > 0 {
            w(e.stake).mul(w(gen.qr)).div_floor(w(gen.qs)).to_u64()?
        } else {
            0
        };
        let mut claimable = [0u64; 2];
        for t in 0..2 {
            claimable[t] = exit_earned(e.stake, gen.acc[t], e.acc0[t])?
                .0
                .checked_sub(e.taken[t])?
                .checked_add(e.owed[t])?;
        }
        Some((waiting, claimable))
    }

    /// C2: the reference reserves `[base, quote]` of a market's pool
    /// `(x, y)` as the band reads them: the pool's own while the bit BAND
    /// is closed.
    pub fn reference_reserves(&self, market: u32, x: u64, y: u64) -> [u64; 2] {
        match self.markets.get(&market) {
            Some(m2) if self.is_open(bit::BAND) => clock::ref_reserves(x, y, m2.slow),
            _ => [x, y],
        }
    }
}

impl Default for State {
    fn default() -> State {
        State::new()
    }
}

/// The actions actions-2.md adds. (`toMargin`, `toSpot`, `withdrawMargin`
/// were declared by stage 1 and stay in `model::Action`; `exitPool` keeps
/// its stage 1 shape.)
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action2 {
    /// Rule 22.
    OpenMargin { market: u32, token: u32 },
    /// Rule 23.
    Credit { market: u32 },
    /// Rule 18b.
    ClaimExit { market: u32 },
    /// Rule 18c.
    CancelExit { market: u32 },
    /// Rule 24: what the pool owes the sender on its position row.
    ClaimDue { market: u32 },
    /// Rule 19.
    Poke { market: u32 },
    /// Rule 20.
    SetOpen { bits: u32 },
    /// Rule 21; `market = 0`: the defaults.
    SetParams { market: u32, params: MarginParams },
    /// Rule 14.
    Cover { market: u32, max: u32 },
    /// Rule 15.
    PayBack {
        market: u32,
        amount: u64,
        worst_price: Ratio,
    },
    /// Rule 16.
    GiveNotice { order: u64 },
    /// Rule 16b.
    EndNotice { order: u64 },
}

impl Action2 {
    pub fn name(&self) -> &'static str {
        match self {
            Action2::OpenMargin { .. } => "openMargin",
            Action2::Credit { .. } => "credit",
            Action2::ClaimExit { .. } => "claimExit",
            Action2::CancelExit { .. } => "cancelExit",
            Action2::ClaimDue { .. } => "claimDue",
            Action2::Poke { .. } => "poke",
            Action2::SetOpen { .. } => "setOpen",
            Action2::SetParams { .. } => "setParams",
            Action2::Cover { .. } => "cover",
            Action2::PayBack { .. } => "payBack",
            Action2::GiveNotice { .. } => "giveNotice",
            Action2::EndNotice { .. } => "endNotice",
        }
    }
    /// The market the action names.
    pub fn market(&self) -> Option<u32> {
        match self {
            Action2::OpenMargin { market, .. }
            | Action2::Credit { market }
            | Action2::ClaimExit { market }
            | Action2::CancelExit { market }
            | Action2::ClaimDue { market }
            | Action2::Poke { market }
            | Action2::Cover { market, .. }
            | Action2::PayBack { market, .. } => Some(*market),
            Action2::SetParams { market, .. } => (*market != 0).then_some(*market),
            // (They name an order; its market is the order's.)
            Action2::SetOpen { .. } | Action2::GiveNotice { .. } | Action2::EndNotice { .. } => {
                None
            }
        }
    }
}

/// The UI events of actions-2.md section 5 that this build sends: 8, 10, 12,
/// 14, 16, 17. (7, 9, 11, 13, 15 belong to 2c, 2d, 2e.) Stage 1's `Event`
/// keeps its variants: events 0 to 6 are a declared shape.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event2 {
    /// 7: once per token whose figures of debt or whose weakest position changed.
    DebtChanged {
        market: u32,
        token: u32,
        debt: u64,
        shares: u128,
        rate_ppm: u32,
        stepped: u32,
        notice_until: u32,
        acc: u128,
        lend_in: u64,
        owed: u64,
        earn: (u16, i8),
        weak: (u64, u128),
        time: u32,
        /// `DUE` (19 Dec): the last field.
        due: u64,
    },
    /// 8.
    /// `turn`: K1's turn (`cover_turn`), which a cover step changes.
    ClockChanged {
        market: u32,
        slow: i64,
        time: u32,
        turn: u8,
    },
    /// 10: to the account only.
    PositionChanged {
        account: String,
        market: u32,
        held: [u64; 2],
        shares: [u128; 2],
        lend_orders: u16,
        /// Due from the pool, base and quote (19 Dec): the last two fields.
        due: [u64; 2],
    },
    /// 12.
    QueueChanged {
        market: u32,
        generation: u32,
        qr: u64,
        qs: u128,
        acc: [W; 2],
        retired: u64,
        paid_at: u32,
        open: bool,
    },
    /// 14: to the account only. `stake = 0` and nothing owed: gone.
    ExitChanged {
        account: String,
        market: u32,
        generation: u32,
        stake: u128,
        acc0: [W; 2],
        taken: [u64; 2],
        owed: [u64; 2],
        shares_in: u64,
        burnt: u64,
    },
    /// 16; `market = 0`: the defaults.
    ParamsChanged { market: u32, params: MarginParams },
    /// 13: each cover step: the collateral sold, the debt paid.
    Covered {
        market: u32,
        token: u32,
        sold: u64,
        raised: u64,
        penalty: u64,
        time: u32,
    },
    /// A cover step's event 3 (stage 1's `traded`), sent right after its 13.
    CoverTraded(Event),
    /// 15. Run 4 (the coordinator's (iv)): `to_lost`, what of `amount` neither the pot nor
    /// the reserve paid (a pool figure, no person in it). Run 5 (the coordinator's (xv)):
    /// `to_lost` ONLY; the total `LOST[t]` is the query's, and a picture adds.
    LossBooked {
        market: u32,
        token: u32,
        amount: u64,
        to_lost: u64,
    },
    /// 9: once per generation whose lend figures changed.
    LendChanged {
        market: u32,
        side: u8,
        price: (u16, i8),
        generation: u32,
        sl: u128,
        sn: u128,
        gacc: u128,
        snap_a: u128,
    },
    /// 11: to the account only.
    LendOrderChanged {
        account: String,
        order: u64,
        sl: u128,
        gacc0: u128,
        ifix: u64,
        itaken: u64,
        notice_ends: u32,
    },
    /// 17.
    /// `borrow_since`: the time BORROW was last opened (C3's gate).
    OpenChanged {
        open: u32,
        built: u32,
        borrow_since: u32,
    },
    /// 18 (run 5, the coordinator's 22:30 decision, E): to the account only. Its own
    /// action was ACCEPTED WITH NOTHING MOVED, because after the action's cover steps
    /// somebody is still outside (K1a); the covers stand; pressing again goes on.
    /// `action`: 1 `toSpot`, 2 `withdrawMargin`, 3 `cancel` of a lend order, 4 `cancelAll`
    /// (once for each lend order it left). `token`, `amount`: what was asked to move (0, 0
    /// for an order); `order`: the lend order (0 for a move).
    CoversFirst {
        account: String,
        market: u32,
        action: u8,
        token: u32,
        amount: u64,
        order: u64,
    },
    /// 19 (run 5, the coordinator's 22:30 decision, H): to everybody. K1 met a position it
    /// cannot cover in full: nothing of it was sold and it is left outside, so the market
    /// takes nothing (K1a) until its owner pays back or adds collateral. `token`: the token
    /// it owes; `short`: what the sale of all its collateral would leave unpaid (0: only
    /// the penalty could not be paid in full). No account.
    CoverShort {
        market: u32,
        token: u32,
        short: u64,
        time: u32,
    },
}

impl Event2 {
    /// Its number in actions-2.md section 5.
    pub fn number(&self) -> u8 {
        match self {
            Event2::DebtChanged { .. } => 7,
            Event2::ClockChanged { .. } => 8,
            Event2::PositionChanged { .. } => 10,
            Event2::QueueChanged { .. } => 12,
            Event2::ExitChanged { .. } => 14,
            Event2::ParamsChanged { .. } => 16,
            Event2::OpenChanged { .. } => 17,
            Event2::Covered { .. } => 13,
            Event2::CoverTraded(_) => 3,
            Event2::LossBooked { .. } => 15,
            Event2::LendChanged { .. } => 9,
            Event2::LendOrderChanged { .. } => 11,
            Event2::CoversFirst { .. } => 18,
            Event2::CoverShort { .. } => 19,
        }
    }
    /// Its place in the fixed order of one action: a cover step's 3 goes with its 13.
    pub fn place(&self) -> usize {
        match self {
            Event2::CoverTraded(_) => event_place(13),
            e => event_place(e.number()),
        }
    }
}

/// The place of an event number in the FIXED order of one action
/// (actions-2.md section 5): 0, 16, 8, 12, 1, 7, 2, 9, 13 (with its 3), 15,
/// 4, 11, 3, 10, 14, 5, 6, 17.
pub fn event_place(number: u8) -> usize {
    const ORDER: [u8; 20] = [
        0, 16, 8, 12, 1, 7, 2, 9, 13, 15, 19, 4, 11, 3, 10, 14, 5, 6, 17, 18,
    ];
    ORDER
        .iter()
        .position(|n| *n == number)
        .expect("an event number of actions-2.md")
}

/// What `TakeResult` gains (rule 9). Carried beside the stage 1 result.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TakeMore {
    pub borrowed: u64,
    pub repaid: u64,
    pub covers: u32,
    /// 0 no; 1 the level limit; 2 K2; 3 the band left pool trade undone.
    pub stopped: u8,
}

/// A pool leg the action made: the pool before and after it (for I14).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PoolLeg {
    pub market: u32,
    /// A leg of a cover step: 9b does not bound it.
    pub cover: bool,
    pub buy: bool,
    pub before: (u64, u64),
    pub after: (u64, u64),
}

/// What one generation of the exit queue took of a slice (for rule 18s's checks).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SliceLeg {
    pub market: u32,
    pub generation: u32,
    /// 4n's netting (no rate), not C5's slice.
    pub net: bool,
    /// The shares of this generation the slice retired, and the slice whole.
    pub shares: u64,
    pub of: u64,
    /// Before the slice: the generation's `QR` and `QS`, and the shares waiting in all generations.
    pub qr: u64,
    pub qs: u128,
    pub waiting: u128,
    /// The pool the slice was taken from: `X`, `FX`, `Y`, `FY`, `T`.
    pub pool: (u64, u64, u64, u64, u64),
    /// Put aside for the generation; base, quote.
    pub pay: [u64; 2],
}

/// What stage 2 adds to an action's outcome.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct More {
    /// Events 7 to 17, in the fixed order among themselves.
    pub events: Vec<Event2>,
    /// For a `take`: the four new fields of its result.
    pub take: Option<TakeMore>,
    pub pool_legs: Vec<PoolLeg>,
    /// The slices of the exit queue the action ran, in order.
    pub slices: Vec<SliceLeg>,
    /// The cover steps the action made, in order.
    pub covers: Vec<CoverLeg>,
    /// The positions K1 or rule 14 looked at (M1, M2), covered or not.
    pub looked: Vec<(String, u32)>,
    /// K6: `(market, token place, L, what of L went to LOST)`.
    pub losses: Vec<(u32, usize, u64, u64)>,
    /// C4's bound (run 5, the 22:30 decision, B): the interest a clock step did NOT charge,
    /// `(market, token, amount)`. It is not carried; no event says it (event 8's figures are
    /// absolute). For the tests' measure of what lenders forgo.
    pub forgone: Vec<(u32, usize, u64)>,
    /// 19 Dec (C4, the clock step never refuses for a figure that does not fit): the interest of
    /// a token that a clock step did not charge because a figure it feeds would pass its type,
    /// `(market, token, amount)`; `forgone` counts it too. The step check fails such a step.
    pub unfit: Vec<(u32, usize, u64)>,
    /// 19 Dec (K4): a cover step's excess that did not fit `DUE[t]` or the position's figure
    /// and stayed in the reserve, `(account, market, token, amount)`. The step check fails it.
    pub kept: Vec<(String, u32, usize, u64)>,
    /// 19 Dec (ruling B's alarm): a cover step that was due and sold nothing because the pool
    /// can sell none of the token owed (its reserve stands at its floor), `(account, market,
    /// token)`. The step check fails such a step.
    pub dry: Vec<(String, u32, usize)>,
    /// K1c (run 5, the 22:30 decision, A): the transfers the clock's K1 sent in this action,
    /// and the cover steps it made (section 6 counts them apart from the action's own row).
    pub clock: (usize, usize),
    /// E of 22:30: the transfers K1 sent before something was taken out of a margin row or
    /// a lend order (`toSpot`, `withdrawMargin`, a lend order's `cancel`, `cancelAll`), and
    /// the cover steps it made: counted apart like the clock's, they follow the clock's.
    pub out: (usize, usize),
    /// (Model only; the leaver's-wait trial, all 0 while it is off.)
    pub leaver: Leaving,
}

/// One cover step (K3 to K6), for the checks.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CoverLeg {
    pub market: u32,
    pub account: String,
    /// The place of the token owed (0 base, 1 quote).
    pub t: usize,
    /// What it owed before, the step's `T`, what the sale raised of `t`.
    pub debt: u64,
    pub target: u64,
    pub raised: u64,
    /// Collateral: sold without fees, the fees, the penalty, the reward of it, the dust K6 swept.
    pub sold: u64,
    pub fee: u64,
    pub penalty: u64,
    pub reward: u64,
    pub dust: u64,
    /// K6's `L` (0: none).
    pub loss: u64,
    /// What the step moved the average by (Q48).
    pub slow_moved: i64,
}

/// What an action notes while it runs.
#[derive(Default)]
pub struct Scratch {
    /// The action is in margin mode (9m): its legs are paid from and into MARGIN.
    pub(crate) margin: bool,
    pub(crate) stopped: u8,
    pub(crate) take: Option<TakeMore>,
    pub(crate) pool_legs: Vec<PoolLeg>,
    pub(crate) slices: Vec<SliceLeg>,
    /// (For the planted fault `ClockSweep` only.) The sweep is running.
    pub(crate) sweeping: bool,
    /// Markets whose clock step advanced the clock, or whose average a cover moved.
    pub(crate) clock: Vec<u32>,
    /// Queue generations touched, in order.
    pub(crate) queue: Vec<(u32, u32)>,
    /// Positions whose event 10 is sent whatever changed (rule 23).
    pub(crate) said: Vec<(String, u32)>,
    /// Markets whose event 16 is sent (0: the defaults).
    pub(crate) params: Vec<u32>,
    pub(crate) opened: bool,
    /// PLANTED (AverageAfterTrade) only: the average waits for the action's own trade.
    pub(crate) late: Option<(u32, u32)>,
    /// The position K1 or rule 14 is looking at or covering: S2 lets its margin rows be debited.
    pub(crate) covering: Option<(String, u32)>,
    /// K1's cover steps of this action.
    pub(crate) k1_covers: u32,
    /// K1c: the transfers the clock's K1 sent in this action and the cover steps it made.
    pub(crate) clock_k1: (usize, usize),
    /// E of 22:30: the same for K1 before something is taken out (`k1_out`).
    pub(crate) out_k1: (usize, usize),
    /// K3 (run 5): a cover step's amount, set for a trial of `least_cover`.
    pub(crate) cover_target: Option<u64>,
    /// K1b (run 5): this run is a TRIAL of an action's own legs: no K1, no K1a, no K1b.
    pub(crate) trial: bool,
    /// K1b: the action whose legs follow the cover step being worked out.
    pub(crate) ahead: Option<crate::model::Action>,
    /// C of 21:50: the lend order whose leaving follows the cover step being worked out.
    pub(crate) leaving: Option<u64>,
    /// (The leaver's-wait trial only.) The pool shares whose leaving follows the cover step
    /// being worked out; the one generation a slice is taken from; what the press did.
    pub(crate) leaving_shares: Option<u64>,
    pub(crate) only_gen: Option<u32>,
    pub(crate) leaver: Leaving,
    /// K1b: the action as it was sent.
    pub(crate) action: Option<crate::model::Action>,
    /// Rule 4c: rule 4's entry is being made by `enterInProportion`, which made the
    /// action's covers before its figure: the entry makes no K1 of its own.
    pub(crate) in_proportion: bool,
    /// K1b (run 5, the coordinator's 19 Dec 00:10 decision): the cover step being made is
    /// made AHEAD of an action's legs: its penalty goes whole to the fee pot, no reward.
    pub(crate) to_pot: bool,
    /// PLANTED (CoverAfterCause) only: the market whose K1 runs after the legs.
    pub(crate) after_cause: Option<u32>,
    /// K1a (run 5): a weakest position was not inside after K1: the action's own legs end.
    pub(crate) hold_ends: bool,
    pub(crate) covers: Vec<CoverLeg>,
    pub(crate) looked: Vec<(String, u32)>,
    /// Events 13, each with its 3, in the order made.
    pub(crate) cover_events: Vec<Event2>,
    pub(crate) losses: Vec<(u32, usize, u64, u64)>,
    /// E of 22:30: what this action was asked to take out and did not move, because
    /// somebody is still outside after its covers: (action, market, token, amount, order).
    pub(crate) waits: Vec<(u8, u32, u32, u64, u64)>,
    /// H of 22:30: the positions K1 could not cover in full and left outside in this
    /// action: (market, the token owed, what the collateral would leave unpaid).
    pub(crate) shorts: Vec<(u32, usize, u64)>,
    pub(crate) forgone: Vec<(u32, usize, u64)>,
    pub(crate) unfit: Vec<(u32, usize, u64)>,
    pub(crate) kept: Vec<(String, u32, usize, u64)>,
    pub(crate) dry: Vec<(String, u32, usize)>,
    /// K2: the weakest position of the side the action's legs take from, as the legs found it.
    pub(crate) k2: Option<crate::debt::K2>,
    /// 2e (L1): `(R, S, SL)` of every generation in the lend index, as the action found it.
    pub(crate) lend0: BTreeMap<(LevelKey, u32), (u64, u128, u128)>,
    /// 2e: the lend figures of generations and orders that went in this action, as they last were.
    pub(crate) lend_gone: Vec<((LevelKey, u32), LendGen)>,
    pub(crate) lend_orders_gone: Vec<(u64, LendOrder)>,
}

/// Which of rule 12's three moves.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Move {
    ToMargin,
    ToSpot,
    Withdraw,
}

fn part(v: u64, n: u64, t: u64) -> u64 {
    mul_div_floor(v, n, t) as u64
}

impl Run {
    fn is_open(&self, part: u32) -> bool {
        self.m.s2.is_open(part)
    }

    // ----- the hooks stage 1's code calls ------------------------------

    /// Before stage 1's own action: C1, and the actions stage 2 adds or
    /// replaces. `None`: stage 1 goes on.
    pub(crate) fn before2(&mut self, action: &Action) -> Option<R<Answer>> {
        let known = |run: &Run, mk: &u32| run.m.markets.contains_key(mk);
        match action {
            Action::Two(a) => Some(self.act2(a)),
            Action::ToMargin {
                market,
                token,
                amount,
            }
            | Action::ToSpot {
                market,
                token,
                amount,
            }
            | Action::WithdrawMargin {
                market,
                token,
                amount,
            } => {
                if self.f().has(Fault::MarginOpen) {
                    // PLANTED (stage 1's): the margin actions do not refuse.
                    return None;
                }
                let which = match action {
                    Action::ToMargin { .. } => Move::ToMargin,
                    Action::ToSpot { .. } => Move::ToSpot,
                    _ => Move::Withdraw,
                };
                Some(
                    self.moves(which, *market, *token, *amount)
                        .map(|_| Answer::None),
                )
            }
            Action::Take {
                market,
                mode,
                side,
                amount,
                worst_price,
                at_least,
            } => {
                if !known(self, market) {
                    return None;
                }
                if *mode != 0 && self.is_open(bit::MARGIN) {
                    return Some(
                        self.take_margin(*market, *side, *amount, *worst_price, *at_least)
                            .map(Answer::Take),
                    );
                }
                // Mode 0, or `margin not open`: rule 9 as stage 1 wrote it, after C1.
                self.clock_step(*market).err().map(Err)
            }
            Action::PlaceLimit(o) => {
                if !known(self, &o.market) {
                    return None;
                }
                // PLANTED (LendInMargin): a lend order rests whatever its mode.
                let planted = o.kind == 2 && self.f().has(Fault::LendInMargin);
                if o.mode != 0 && self.is_open(bit::MARGIN) && !planted {
                    // 6m (D17).
                    return Some(no("margin cannot rest"));
                }
                self.clock_step(o.market).err().map(Err)
            }
            // (Rule 4c's entry makes its own clock step and covers, after its first three
            // refusals: `enter_first2`.)
            Action::EnterPool { market, .. } => {
                if !known(self, market) {
                    return None;
                }
                // ONE RULE FOR BOTH ENTRIES (run 5, the coordinator's decision of 19 Dec):
                // the clock step, then K1 by its turns, ALWAYS, and only then rule 4's
                // entry on the rows they leave, exactly as rule 4c's entry does
                // (`enter_first2`). Whether the entry converts is read after them
                // (`k1_enter2`).
                // PLANTED (EnterPoolNoCovers): the clock step alone; K1 only before a
                // conversion's legs (the rule before). PLANTED (CoversAfterLegs): no K1
                // before the legs at all.
                let f = self.f();
                let none = f.has(Fault::EnterPoolNoCovers) || f.has(Fault::CoversAfterLegs);
                self.enter_first2(*market, none).err().map(Err)
            }
            Action::Cancel { order } | Action::Claim { order } => {
                // 7L: an order of kind LEND does C1 first.
                let mk = self
                    .m
                    .s2
                    .lend_orders
                    .get(order)
                    .and_then(|_| self.m.orders.get(order))
                    .map(|o| o.market)?;
                self.clock_step(mk).err().map(Err)
            }
            Action::ExitPool { market, shares, .. } => {
                if !known(self, market) {
                    return None;
                }
                if self.is_open(bit::QUEUE) {
                    // Rule 18 replaces rule 5's effects behind its bit.
                    return Some(self.exit2(*market, *shares).map(|_| Answer::None));
                }
                self.clock_step(*market).err().map(Err)
            }
            _ => None,
        }
    }

    /// Rule 4c under stage 2 (run 5, the coordinator's points 1 and 4): what an entry in
    /// proportion does BEFORE its figure is read: the market's clock step (C1, with the
    /// covers that follow its interest, K1c) and then K1, the sender's own position
    /// covered like any other, up to `covers_per_action` steps with the clock's. The
    /// entry has no legs: K1a ends nothing of it and K1b has nothing to cover ahead of;
    /// it is never stopped. Its K1's transfers and steps are counted apart from its own
    /// row of section 6, as before a taking out (`More::out`).
    /// RULE 4 TOO (the coordinator's decision of 19 Dec, one rule for both entries):
    /// `enterPool` begins with the same two, whatever its amounts; whether it converts is
    /// read from the rows they leave, and a conversion's own rules (K1a, K1b, K2) follow
    /// with no second K1 (`k1_enter2`).
    /// `none`: the caller's planted fault (EnterNoCovers, rule 4c's; EnterPoolNoCovers,
    /// rule 4's): the clock step alone.
    pub(crate) fn enter_first2(&mut self, mk: u32, none: bool) -> R<()> {
        if !self.m.markets.contains_key(&mk) || !self.m.s2.markets.contains_key(&mk) {
            return Ok(());
        }
        self.clock_step(mk)?;
        if self.x2.trial || none {
            return Ok(());
        }
        self.k1_out(mk)?;
        Ok(())
    }

    /// After stage 1's effects of an action.
    pub(crate) fn after2(&mut self, action: &Action, answer: &Answer) -> R<()> {
        match (action, answer) {
            (Action::CreateMarket { .. }, Answer::Number(id)) => {
                // Rule 3 (changed): the defaults, the clock, the rate.
                let (x, y) = (self.m.markets[id].x, self.m.markets[id].y);
                let params = self.m.s2.defaults;
                let debt = || Debt {
                    rate: params.rate_initial_ppm,
                    stepped: self.time,
                    ..Debt::default()
                };
                let m2 = Market2 {
                    params,
                    time: self.time,
                    slow: clock::slow_at(x, y),
                    cover_turn: 1,
                    debt: [debt(), debt()],
                    queue: Queue::default(),
                };
                if self.m.s2.cover_worst == CoverWorst::Opening {
                    // (The candidate, not the contract.) `createMarket` is the market's clock step of its block.
                    self.m.s2.opening.insert(*id, m2.slow);
                }
                self.m.s2.markets.insert(*id, m2);
                self.x2.params.push(*id);
                self.x2.clock.push(*id);
            }
            (
                Action::EnterPool { market, .. } | Action::EnterInProportion { market, .. },
                Answer::Enter(r),
            ) => {
                // 4n: new money nets first.
                // PLANTED (EnterNotNetted): not for an entry in proportion.
                if matches!(action, Action::EnterInProportion { .. })
                    && self.f().has(Fault::EnterNotNetted)
                {
                    return Ok(());
                }
                let n = self.slice(*market, Some(r.shares))?;
                if n > 0 && self.f().has(Fault::EntrantMintedTwice) {
                    // PLANTED: the shares that netted are minted to the entrant again.
                    let share = self.m.markets[market].share_token;
                    self.m.ledger.mint(share, n);
                    let me = Address::spot(&self.sender);
                    self.send(share, Address::issuer(), me, n, Data::new("enter", *market))?;
                }
            }
            (
                Action::Take {
                    market, mode: 0, ..
                },
                Answer::Take(_),
            ) => {
                self.x2.take = Some(TakeMore {
                    stopped: self.x2.stopped,
                    covers: self.x2.k1_covers,
                    ..TakeMore::default()
                });
                if self.f().has(Fault::MakerMarginDebit) {
                    // PLANTED: a charge of one atom from somebody else's margin row.
                    let (mk, base) = (*market, self.m.markets[market].base);
                    let other = self
                        .m
                        .ledger
                        .rows
                        .iter()
                        .find(|((a, token), row)| {
                            a.is_margin()
                                && a.tag == mk as u64
                                && *token == base
                                && a.beneficiary != self.sender
                                && row.amount > 0
                        })
                        .map(|((a, _), _)| a.clone());
                    if let Some(other) = other {
                        self.send(base, other, Address::pool(mk), 1, Data::new("dust", mk))?;
                        self.mk(mk).fx += 1;
                    }
                }
            }
            _ => {}
        }
        self.lend_follow();
        if let Some((mk, dt)) = self.x2.late.take() {
            // PLANTED (AverageAfterTrade): the average is fed the price the action left.
            let (x, y) = (self.m.markets[&mk].x, self.m.markets[&mk].y);
            let m2 = self.m.s2.markets.get_mut(&mk).expect("market");
            m2.slow = clock::slow_after(m2.slow, x, y, m2.params.slow_window, dt);
        }
        Ok(())
    }

    /// What the legs may spend: a spot action's spot row; in margin mode
    /// the legs are worked out first and the borrow decided after (9m step 3).
    pub(crate) fn funds2(&self, _mk: u32, pays: u32) -> u128 {
        if self.x2.margin {
            u128::MAX
        } else {
            self.spot(pays) as u128
        }
    }

    /// The pocket a take is paid from and into: SPOT, or MARGIN in margin mode.
    pub(crate) fn pocket2(&self, mk: u32, pays: u32) -> Address {
        let margin = Address::margin(&self.sender, mk);
        if self.x2.margin {
            return margin;
        }
        if self.f().has(Fault::SpotTakeFromMargin) && self.m.ledger.balance(&margin, pays) > 0 {
            // PLANTED: a spot take paid from the margin account.
            return margin;
        }
        Address::spot(&self.sender)
    }

    /// Where a transfer goes (planted faults only).
    pub(crate) fn to2(&self, to: Address, data: &Data) -> Address {
        if self.f().has(Fault::MarginDeliveryToSpot)
            && self.x2.margin
            && to.is_margin()
            && data.w == "fill"
        {
            // PLANTED: a margin take's delivery paid into SPOT.
            return Address::spot(&to.beneficiary);
        }
        to
    }

    /// The terms a margin row is opened on (D14): 0x25.
    pub(crate) fn margin_terms2(&self) -> u8 {
        use crate::ledger::terms;
        if self.f().has(Fault::MarginOtherTerms) {
            // PLANTED: tokens-contract.md A11 as it stood (0x21).
            terms::POOL
        } else if self.f().has(Fault::MarginBeneficiaryTerms) {
            // PLANTED: the beneficiary may withdraw (0x23).
            terms::SPOT
        } else {
            terms::MARGIN
        }
    }

    /// 9b: what bounds a pool leg of market `mk` whose pool stands at `(x, y)`.
    pub(crate) fn band2(&self, mk: u32, x: u64, y: u64) -> Band {
        let Some(m2) = self.m.s2.markets.get(&mk) else {
            return Band::NONE;
        };
        let f = self.f();
        // A pool leg never pays out what the pool has lent (I8), NOR WHAT THE POOL COULD NOT
        // SELL TO COVER IT (19 Dec, the coordinator's ruling on the stream's finding, shape
        // (a): "no action may leave `R[t] - floor[t] < SD[t]`"): a trade's pool leg that pays
        // out token `t` ends where `R[t] - floor[t] = SD[t]`. It is the HARD bound, all of
        // `SD[t]`, not the fraction `debt_limit_ppm`. Nothing lent of `t`: the floor's own
        // rule, as before. (A cover's pool leg is not bounded by it: it lowers `R[t]` and
        // `SD[t]` together.)
        // PLANTED (LegReadsWholeReserve): `R[t] >= SD[t]`, the reading before.
        let sd = if f.has(Fault::LegIgnoresLent) {
            [0, 0]
        } else {
            [0usize, 1].map(|t| {
                let lent = m2.debt[t].sd;
                // (N6, 20 Dec: the floor is stage 1's one atom of each token.)
                let floor = MIN_RESERVE;
                if lent == 0 || f.has(Fault::LegReadsWholeReserve) {
                    lent
                } else {
                    lent.saturating_add(floor)
                }
            })
        };
        if !self.is_open(bit::BAND) || m2.params.speed_ppm == 0 {
            return Band {
                rr: None,
                speed: 0,
                sd,
            };
        }
        // The reference reserves, from the pool as it stands before the leg.
        let rr = if f.has(Fault::RefFromPool) {
            [x, y]
        } else {
            clock::ref_reserves(x, y, m2.slow)
        };
        let band = Band {
            rr: Some(rr),
            // PLANTED (BandTwice): twice as wide as the market's parameters say.
            speed: if f.has(Fault::BandTwice) {
                m2.params.speed_ppm.saturating_mul(2)
            } else {
                m2.params.speed_ppm
            },
            sd,
        };
        if f.has(Fault::BandFarPoolFrozen) && !(band.buy(x, y, 0, 0) && band.sell(x, y, 0, 0)) {
            // PLANTED: a pool beyond its band trades nothing, either way.
            return Band {
                sd: [u64::MAX, u64::MAX],
                ..band
            };
        }
        band
    }

    /// A pool leg was made.
    pub(crate) fn leg2(&mut self, mk: u32, buy: bool, x: u64, y: u64) {
        let m = &self.m.markets[&mk];
        self.x2.pool_legs.push(PoolLeg {
            market: mk,
            cover: false,
            buy,
            before: (x, y),
            after: (m.x, m.y),
        });
    }

    /// Run 4 (v): the legs were ended by K2 or K2a before their first leg
    /// (`stopped = 2`, nothing traded). Such an action is accepted.
    /// PLANTED (EndedTradeRefused): it is refused, as any action that did nothing.
    pub(crate) fn ended_first2(&self, l: &Legs) -> bool {
        l.base == 0 && l.k2_cut && !self.f().has(Fault::EndedTradeRefused)
    }

    /// Why the legs ended with base left (rule 9's `stopped`).
    pub(crate) fn stopped2(&mut self, l: &Legs) {
        self.x2.stopped = if l.left == 0 {
            0
        } else if l.capped {
            1
        } else if l.k2_cut {
            2
        } else if l.band_cut && !self.f().has(Fault::StoppedNotSaid) {
            3
        } else {
            0
        };
    }

    // ----- C1, C2, C5 ---------------------------------------------------

    /// C1: once per market and block time, before anything else of an
    /// action that names the market. It sends no transfer.
    pub(crate) fn clock_step(&mut self, mk: u32) -> R<()> {
        let now = self.time;
        let f = self.f();
        // PLANTED (ClockSweep): every other market's clock is stepped too.
        if f.has(Fault::ClockSweep) && !self.x2.sweeping {
            self.x2.sweeping = true;
            let others: Vec<u32> = self.m.s2.markets.keys().copied().collect();
            for other in others.into_iter().filter(|o| *o != mk) {
                self.clock_step(other)?;
            }
            self.x2.sweeping = false;
        }
        let (x, y) = (self.m.markets[&mk].x, self.m.markets[&mk].y);
        // C3's "at its limit" reads the debt limit as 9m does (19 Dec, ruling C (3)): of what
        // the pool can sell. PLANTED (DebtLimitOfReserve): of the whole reserve.
        let bp = self.m.markets[&mk].bp;
        let whole = f.has(Fault::DebtLimitOfReserve);
        let can_sell = |t: usize| {
            let r = [x, y][t];
            if whole {
                r
            } else {
                crate::debt::sellable(r, crate::debt::floor_of(bp, t))
            }
        };
        let borrow = self.m.s2.is_open(bit::BORROW) && !f.has(Fault::RateBeforeBorrow);
        let since = self.m.s2.borrow_since;
        let Some(m2) = self.m.s2.markets.get_mut(&mk) else {
            return Ok(());
        };
        // C1: ONCE per market and block time. A second action in the same instant makes no
        // clock step: no interest, no cover (rule 4b, the stage 2 line of R1, rests on it:
        // a read after a poke in the same transaction is exact for the entry that follows).
        // PLANTED (ClockTwice): it is made again, as if an hour had passed.
        let again = f.has(Fault::ClockTwice) && now == m2.time;
        if now <= m2.time && !again {
            return Ok(());
        }
        let dt = if f.has(Fault::ClockIgnoresGap) {
            1
        } else if again {
            3_600
        } else {
            now - m2.time
        };
        // C2: the average moves toward the price the last action of an earlier block left.
        if f.has(Fault::AverageAfterTrade) {
            self.x2.late = Some((mk, dt));
        } else {
            m2.slow = clock::slow_after(m2.slow, x, y, m2.params.slow_window, dt);
        }
        // For each token C4, then C3. (C6 is 2e.)
        let p = m2.params;
        // C4, first half: the interest as the rate and the time give it.
        let mut wanted = [0u64; 2];
        for t in 0..2 {
            let d = &mut m2.debt[t];
            // The gate (A2, run 2): the rate starts when BORROW opens. A
            // market that has not had a clock step since then starts here.
            if borrow && d.stepped < since {
                d.rate = p.rate_initial_ppm;
                d.stepped = since;
            }
            // C4: interest, at the rate before this step's C3.
            // PLANTED (InterestAfterStep): at the rate C3 is about to leave.
            let charged = if f.has(Fault::InterestAfterStep) && borrow {
                crate::debt::rate_after(
                    d.rate,
                    d.stepped,
                    now,
                    d.sd,
                    [x, y][t],
                    can_sell(t),
                    d.notice_until,
                    &p,
                )
                .0
            } else {
                d.rate
            };
            let (i, carry) = crate::debt::interest(
                d.sd,
                charged,
                dt,
                if f.has(Fault::InterestWholeGap) {
                    u32::MAX
                } else {
                    p.accrue_max
                },
                d.icarry,
            );
            d.icarry = carry;
            wanted[t] = i;
        }
        // The clock is at `now` from here: W's counted sizes and the bound read it.
        m2.time = now;
        // C4's bound (run 5, the coordinator's 22:30 decision, B; r4 section 4): of `t` no
        // more interest than leaves `weakest(t)` able to be covered in full. What is not
        // charged is not carried.
        let mut charges = [0u64; 2];
        for t in 0..2 {
            charges[t] = self.interest_bound(mk, t, wanted[t]);
            if charges[t] < wanted[t] {
                self.x2.forgone.push((mk, t, wanted[t] - charges[t]));
            }
        }
        let m2 = self.m.s2.markets.get_mut(&mk).expect("market");
        let pool = self.m.markets.get_mut(&mk).expect("market");
        // K1c follows a clock step whose interest was DUE (C4's figure over 0), also where the
        // bound cut what it charged to nothing: the position that stops the interest is the
        // one the cover is for.
        let charged_any = wanted != [0, 0];
        for t in 0..2 {
            let d = &mut m2.debt[t];
            let i = charges[t];
            if i > 0 {
                // PLANTED (EquityCutOff): the pool takes no cut.
                let cut = if f.has(Fault::EquityCutOff) {
                    0
                } else {
                    p.equity_cut_ppm
                };
                let il = crate::debt::lenders_part(i, cut, d.lin, d.sd);
                let per = if il > 0 {
                    ((il as u128) << 64) / d.lin as u128
                } else {
                    0
                };
                let pot = if t == 0 { &mut pool.fx } else { &mut pool.fy };
                // 19 Dec (the coordinator: THE CLOCK STEP NEVER REFUSES FOR A FIGURE THAT DOES
                // NOT FIT): one token's interest of one clock step is charged WHOLE OR NOT AT
                // ALL. If any figure it feeds (`SD`, the pot, `OWED`, `A`) would pass its type,
                // none of it is charged and nothing of it is booked anywhere; the model's
                // measure `forgone` has the amount and `unfit` names it for the step check.
                // The other token is judged on its own.
                let fits = [
                    d.sd.checked_add(i).is_some(),
                    pot.checked_add(i - il).is_some(),
                    d.owed.checked_add(il).is_some(),
                    d.a.checked_add(per).is_some(),
                ];
                if f.has(Fault::ClockFigureUnchecked) {
                    // PLANTED: only `SD` is asked (the rule before); the other adds refuse.
                    if fits[0] {
                        d.sd += i;
                        d.a = d.a.checked_add(per).ok_or("overflow")?;
                        d.owed = d.owed.checked_add(il).ok_or("overflow")?;
                        *pot = add(*pot, i - il)?;
                    }
                } else if fits == [true; 4] {
                    d.sd += i;
                    d.a += per;
                    d.owed += il;
                    *pot += i - il;
                } else if f.has(Fault::InterestHalfCharged) {
                    // PLANTED: charged figure by figure, wherever it fits.
                    if fits[0] {
                        d.sd += i;
                    }
                    if fits[1] {
                        *pot += i - il;
                    }
                    if fits[2] {
                        d.owed += il;
                    }
                    if fits[3] {
                        d.a += per;
                    }
                } else {
                    self.x2.forgone.push((mk, t, i));
                    self.x2.unfit.push((mk, t, i));
                }
            }
            // C3: only while BORROW is open.
            if borrow || f.has(Fault::RateBeforeBorrow) {
                let r = [x, y][t];
                let to = if f.has(Fault::RateOneStepPerBlock) {
                    now.min(d.stepped.saturating_add(p.rate_period))
                } else {
                    now
                };
                (d.rate, d.stepped) = crate::debt::rate_after(
                    d.rate,
                    d.stepped,
                    to,
                    d.sd,
                    r,
                    can_sell(t),
                    d.notice_until,
                    &p,
                );
            }
        }
        let opened = m2.slow;
        if self.m.s2.cover_worst == CoverWorst::Opening {
            // (The candidate, not the contract.) The block's opening average.
            self.m.s2.opening.insert(mk, opened);
        }
        self.x2.clock.push(mk);
        // C5.
        let paid = self.slice(mk, None)?;
        // C6.
        self.c6(mk);
        // K1c (run 5, the coordinator's 22:30 decision, A): K1 follows the interest in every
        // clock step that charged, whatever the action; its steps count toward the action's
        // `covers_per_action`. THE CLOCK'S K1 COVERS THE WEAKEST WHOEVER OWNS IT (the
        // coordinator's 19 Dec 01:20 decision, R1): the sender's own position is covered
        // like any other, and K5 pays its reward as for any cover step that is not made
        // ahead of an action's legs: out of the covered row to the sender's spot row (his own
        // row pays the penalty; the reward's part of it comes back to him).
        // PLANTED (ClockPassesOwn): the rule before: the sender's own is passed over.
        // PLANTED (ClockNoCover): the rule before: a clock step sends nothing.
        // K1c (b) (19 Dec, the coordinator's ruling C (2)): K1 follows a clock step whose
        // slice PAID as it follows one that charged interest; once, if both happened. A cover
        // the pool's thinning makes due is made in the clock step whose slice made it due.
        // PLANTED (ClockK1ChargedOnly): the rule before: only a step whose interest was due.
        let due = charged_any || (paid > 0 && !f.has(Fault::ClockK1ChargedOnly));
        if due && self.m.s2.is_open(bit::COVER) && !f.has(Fault::ClockNoCover) {
            let (sent, steps) = (self.transfers.len(), self.x2.covers.len());
            self.k1_steps(mk, f.has(Fault::ClockPassesOwn))?;
            self.x2.clock_k1.0 += self.transfers.len() - sent;
            self.x2.clock_k1.1 += self.x2.covers.len() - steps;
        }
        Ok(())
    }

    fn touch_queue(&mut self, mk: u32, g: u32) {
        if !self.x2.queue.contains(&(mk, g)) {
            self.x2.queue.push((mk, g));
        }
    }

    /// 18s: the slice of a clock step; or, with `net`, 4n's slice of at most
    /// that many shares without the rate. It is split over the live
    /// generations pro rata to the shares waiting in each, and every one is
    /// paid from the pool as it stood before the slice. Answers the shares
    /// it retired. Figures only: no transfer, and both reserves fall by the
    /// same part.
    pub(crate) fn slice(&mut self, mk: u32, net: Option<u64>) -> R<u64> {
        let f = self.f();
        let now = self.time;
        let m = self.m.markets[&mk].clone();
        // (The leaver's-wait trial only: a slice of ONE generation, a request that leaves.)
        let only = self.x2.only_gen;
        let Some(m2) = self.m.s2.markets.get_mut(&mk) else {
            return Ok(0);
        };
        let mut live = m2.queue.live();
        if let Some(g) = only {
            live.retain(|(gen, _)| *gen == g);
        }
        if live.is_empty() {
            return Ok(0);
        }
        let waiting = match only {
            Some(_) => live.iter().map(|(_, qr)| *qr as u128).sum(),
            None => m2.queue.waiting(),
        };
        let p = m2.params;
        let mut n = match net {
            Some(shares) => (shares as u128).min(waiting) as u64,
            None => {
                let gap = now - m2.queue.paid_at;
                let gap = if f.has(Fault::SliceIgnoresGapCap) {
                    gap
                } else {
                    gap.min(p.exit_gap_cap)
                };
                let num =
                    p.exit_rate_ppm as u128 * m.t as u128 * gap as u128 + m2.queue.qcarry as u128;
                let den = p.exit_day as u128 * PPM as u128;
                let whole = num / den;
                // What a second does not pay as a whole share is carried.
                m2.queue.qcarry = if f.has(Fault::ExitNoCarry) {
                    0
                } else {
                    (num % den) as u64
                };
                m2.queue.paid_at = now;
                if whole > waiting {
                    m2.queue.qcarry = 0;
                    waiting as u64
                } else {
                    whole as u64
                }
            }
        };
        // THE CUT (19 Dec, the coordinator's ruling C: A SLICE IS CUT TO THE LARGEST AFTER
        // WHICH I16 STILL HOLDS, and the debt limit reads what the pool can sell). The most
        // shares `n` with `ok(n)` (`Model::slice_fits`): the reserves at their floors; what is
        // lent within the debt limit of each reserve ABOVE ITS FLOOR; the weakest position of
        // each token able to be covered in full (C4b's own test), at the average and at the
        // pool as it stands. `ok(n)`: all; not `ok(0)`: nothing; else the bounded search
        // (`largest`, at most 64 probes after the two). What is read is read ONCE before the
        // search (`Model::slice_cut`): the probes are arithmetic. What a slice cannot take
        // waits in the queue and earns, as at the debt limit before.
        // PLANTED (SliceIgnoresDebtLimit): down to what is lent. (SliceUnaskedI16): the
        // weakest are not asked. (DebtLimitOfReserve): the limit of the whole reserve.
        if !f.has(Fault::SliceIgnoresFloor) {
            let cut = self.m.slice_cut(mk);
            n = largest(n, |n| {
                let (x, y) = (m.x - part(m.x, n, m.t), m.y - part(m.y, n, m.t));
                self.m.slice_fits(mk, &cut, x, y)
            });
        }
        if n == 0 {
            return Ok(0);
        }
        let m2 = self.m.s2.markets.get_mut(&mk).expect("market");
        // The split: pro rata to the shares waiting; the shares that leaves
        // over, one each to the oldest generations first.
        let mut parts: Vec<u64> = if f.has(Fault::SliceOldestOnly) {
            // PLANTED: the oldest generation is paid first, whole.
            let mut left = n;
            live.iter()
                .map(|(_, qr)| {
                    let k = left.min(*qr);
                    left -= k;
                    k
                })
                .collect()
        } else {
            live.iter()
                .map(|(_, qr)| (n as u128 * *qr as u128 / waiting) as u64)
                .collect()
        };
        let mut left = n - parts.iter().sum::<u64>();
        let order: Vec<usize> = if f.has(Fault::SliceLeftoverNewest) {
            (0..live.len()).rev().collect()
        } else {
            (0..live.len()).collect()
        };
        for i in order {
            if f.has(Fault::SliceLeftoverToOne) {
                // PLANTED: all of them to the first in the order.
                let k = left.min(live[i].1 - parts[i]);
                parts[i] += k;
                left -= k;
            } else if left > 0 && parts[i] < live[i].1 {
                parts[i] += 1;
                left -= 1;
            }
        }
        let pool = (m.x, m.fx, m.y, m.fy, m.t);
        // `X`, `FX`, `Y`, `FY` that leave the pool's figures, and the shares.
        let (mut out, mut retired, mut legs) = ([0u64; 4], 0u64, vec![]);
        for (i, (g, qr)) in live.iter().enumerate() {
            let k = parts[i];
            if k == 0 {
                continue;
            }
            let outs = [
                (part(m.x, k, m.t), part(m.fx, k, m.t)),
                (part(m.y, k, m.t), part(m.fy, k, m.t)),
            ];
            let gen = m2.queue.gens.get_mut(g).expect("generation");
            // What the slice states in `qacc`, and what it carries.
            let mut next = [(W::ZERO, W::ZERO); 2];
            let mut pays = [0u64; 2];
            let mut fits = true;
            for t in 0..2 {
                let Some(pay) = outs[t].0.checked_add(outs[t].1) else {
                    fits = false;
                    continue;
                };
                pays[t] = pay;
                fits &= gen.due[t].checked_add(pay).is_some()
                    && m2.debt[t].exit_due.checked_add(pay).is_some();
                let (step, rem) = if f.has(Fault::ExitAccNarrow) {
                    // PLANTED: the accumulator of the first text, Q64.
                    (
                        w(((pay as u128) << 64) / gen.qs).shl(QACC_BITS - 64),
                        gen.rem[t],
                    )
                } else {
                    let (step, rem) = w(pay).shl(QACC_BITS).add(gen.rem[t]).divrem(w(gen.qs));
                    (
                        step,
                        if f.has(Fault::ExitRemainderDropped) {
                            W::ZERO
                        } else {
                            rem
                        },
                    )
                };
                let acc = gen.acc[t].add(step);
                fits &= acc.bits() <= 256;
                next[t] = (acc, rem);
            }
            if !fits {
                // A figure that would not fit: this generation waits (never on any input a u64 pool can give).
                continue;
            }
            for t in 0..2 {
                (gen.acc[t], gen.rem[t]) = next[t];
                gen.due[t] += pays[t];
                m2.debt[t].exit_due += pays[t];
            }
            legs.push(SliceLeg {
                market: mk,
                generation: *g,
                net: net.is_some(),
                shares: k,
                of: n,
                qr: *qr,
                qs: gen.qs,
                waiting,
                pool,
                pay: pays,
            });
            gen.qr -= k;
            if gen.qr == 0 {
                gen.open = false;
            }
            out = [
                out[0] + outs[0].0,
                out[1] + outs[0].1,
                out[2] + outs[1].0,
                out[3] + outs[1].1,
            ];
            retired += k;
        }
        if retired == 0 {
            return Ok(0);
        }
        let burn_now = f.has(Fault::BurnAtSlice);
        if !burn_now {
            m2.queue.retired = add(m2.queue.retired, retired)?;
        }
        {
            let m = self.mk(mk);
            m.x -= out[0];
            m.fx -= out[1];
            m.y -= out[2];
            m.fy -= out[3];
            m.t -= retired;
            // The slice is an exit: the kept product is set again from the reserves as
            // they stand now (point 6, 2), as stage 1's `exitPool` does.
            if !f.has(Fault::ProductNotSetAtExit) {
                m.k = m.x as u128 * m.y as u128;
            }
        }
        let touched: Vec<u32> = legs.iter().map(|l| l.generation).collect();
        self.x2.slices.extend(legs);
        for g in &touched {
            self.touch_queue(mk, *g);
        }
        if burn_now {
            // PLANTED: the retired shares are burnt at the slice.
            self.send(
                m.share_token,
                Address::queue(mk),
                Address::issuer(),
                retired,
                Data::new("exit", mk),
            )?;
            self.m.ledger.burn(m.share_token, retired)?;
        }
        if f.has(Fault::SlicePaysLeavers) {
            // PLANTED: the slice pays every leaver of the generation itself.
            let rows: Vec<(String, u32)> = self
                .m
                .s2
                .exits
                .iter()
                .filter(|((_, market), e)| *market == mk && touched.contains(&e.g))
                .map(|(k, _)| k.clone())
                .collect();
            for key in rows {
                let Some((_, pays)) = self.m.s2.exit_figures(&key.0, mk) else {
                    continue;
                };
                for (t, token) in [m.base, m.quote].into_iter().enumerate() {
                    self.send(
                        token,
                        Address::pool(mk),
                        Address::spot(&key.0),
                        pays[t],
                        Data::new("exit", mk),
                    )?;
                }
                let m2 = self.m.s2.markets.get_mut(&mk).expect("market");
                let e = self.m.s2.exits.get_mut(&key).expect("exit");
                let gen = m2.queue.gens.get_mut(&e.g).expect("generation");
                for t in 0..2 {
                    gen.due[t] -= pays[t];
                    m2.debt[t].exit_due -= pays[t];
                    e.taken[t] = e.taken[t] + pays[t] - e.owed[t];
                    e.owed[t] = 0;
                }
            }
        }
        Ok(retired)
    }

    // ----- M1 -------------------------------------------------------------

    pub(crate) fn position_of(&self, who: &str, mk: u32) -> Position {
        self.m
            .s2
            .positions
            .get(&(who.to_string(), mk))
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn put_position_of(&mut self, who: &str, mk: u32, p: Position) {
        let key = (who.to_string(), mk);
        let s = &mut self.m.s2;
        // (Model only.) Since which borrow it owes.
        if p.ds == [0, 0] {
            s.owing.remove(&key);
        } else if !s.owing.contains_key(&key) {
            s.borrows += 1;
            s.owing.insert(key.clone(), s.borrows);
        }
        // (19 Dec: a row that holds a due figure stays. PLANTED (DueRowRemoved): it goes.)
        let empty = if self.m.faults.has(Fault::DueRowRemoved) {
            Position {
                due: [0, 0],
                ..p.clone()
            } == Position::default()
        } else {
            p == Position::default()
        };
        let s = &mut self.m.s2;
        if empty {
            s.positions.remove(&key);
        } else {
            s.positions.insert(key, p);
        }
    }

    /// RULE 24, `claimDue(market)` (run 5, 19 Dec; the coordinator's "no action fails
    /// because the POOL row cannot make a payment that is not the action's purpose"): the
    /// sender is paid what the pool owes it on its position row, POOL -> SPOT (`"due"`),
    /// WHOLE OR WAIT A TOKEN: a figure the row holds whole is paid, one it does not hold
    /// waits. `no market`; C1 (the figures and the row are read AFTER the clock step and its
    /// covers, as every figure an action decides on); nothing due: `nothing to claim`;
    /// something due and neither token paid: `pool is lent out`. At most 2 transfers. No
    /// bit of `open` closes it: a payment owed is never closed.
    /// PLANTED (DueClaimUnasked): the row is not asked; the transfer fails in the ledger.
    /// PLANTED (DuePaidInPart): what the row holds of a figure is paid.
    fn claim_due(&mut self, mk: u32) -> R<()> {
        let Some(m) = self.m.markets.get(&mk).cloned() else {
            return no("no market");
        };
        self.clock_step(mk)?;
        let f = self.f();
        let who = self.sender.clone();
        let mut p = self.position_of(&who, mk);
        if p.due == [0, 0] {
            return no("nothing to claim");
        }
        let mut paid = false;
        for (t, token) in [m.base, m.quote].into_iter().enumerate() {
            let row = self.m.ledger.balance(&Address::pool(mk), token);
            let pays = if row >= p.due[t] || f.has(Fault::DueClaimUnasked) {
                p.due[t]
            } else if f.has(Fault::DuePaidInPart) {
                row
            } else {
                0
            };
            if pays == 0 {
                continue;
            }
            p.due[t] -= pays;
            let d = &mut self.m.s2.markets.get_mut(&mk).expect("market").debt[t];
            d.due = d.due.checked_sub(pays).ok_or("fault: pool due")?;
            self.send(
                token,
                Address::pool(mk),
                Address::spot(&who),
                pays,
                Data::new("due", mk),
            )?;
            paid = true;
        }
        if !paid {
            return no("pool is lent out");
        }
        self.put_position_of(&who, mk, p);
        Ok(())
    }

    fn put_position(&mut self, mk: u32, p: Position) {
        let who = self.sender.clone();
        self.put_position_of(&who, mk, p)
    }

    /// M1: before a rule reads the position of `who` in `mk`, the two
    /// MARGIN rows are read; what a row holds above `held` is added to it.
    /// Then M2: what it holds of a token it owes repays.
    pub(crate) fn count_of(&mut self, who: &str, mk: u32) -> R<Position> {
        let mut p = self.counted_of(who, mk);
        // A deposit the action FOUND: it repays as before (run 5, (xiv)).
        self.m2(who, mk, &mut p, false)?;
        self.put_position_of(who, mk, p.clone());
        Ok(p)
    }

    /// M1 alone: the position with its rows counted, not yet repaid and not
    /// yet written (for `toMargin`, which repays once after its move).
    fn counted_of(&self, who: &str, mk: u32) -> Position {
        let m = &self.m.markets[&mk];
        let row = Address::margin(who, mk);
        let mut p = self.position_of(who, mk);
        if !self.f().has(Fault::HeldByAmountNamed) {
            for (t, token) in [m.base, m.quote].into_iter().enumerate() {
                p.held[t] = p.held[t].max(self.m.ledger.balance(&row, token));
            }
        }
        p
    }

    fn count(&mut self, mk: u32) -> R<Position> {
        let who = self.sender.clone();
        self.count_of(&who, mk)
    }

    // ----- the actions ------------------------------------------------------

    fn act2(&mut self, a: &Action2) -> R<Answer> {
        match a {
            Action2::OpenMargin { market, token } => {
                self.open_margin(*market, *token).map(|_| Answer::None)
            }
            Action2::Credit { market } => self.credit(*market).map(|_| Answer::None),
            Action2::ClaimExit { market } => self.claim_exit(*market, false).map(|_| Answer::None),
            Action2::CancelExit { market } => self.claim_exit(*market, true).map(|_| Answer::None),
            Action2::ClaimDue { market } => self.claim_due(*market).map(|_| Answer::None),
            Action2::Poke { market } => {
                // Rule 19: C1 and nothing else.
                if !self.m.markets.contains_key(market) {
                    return no("no market");
                }
                self.clock_step(*market)?;
                // (The leaver's-wait trial only: anybody's press, as `endNotice`.)
                self.exit_leavings(*market)?;
                Ok(Answer::None)
            }
            Action2::SetOpen { bits } => self.set_open(*bits).map(|_| Answer::None),
            Action2::SetParams { market, params } => {
                self.set_params(*market, *params).map(|_| Answer::None)
            }
            Action2::Cover { market, max } => self.cover(*market, *max).map(Answer::Number),
            Action2::PayBack {
                market,
                amount,
                worst_price,
            } => self
                .pay_back(*market, *amount, *worst_price)
                .map(Answer::Take),
            Action2::GiveNotice { .. } | Action2::EndNotice { .. } => {
                self.notice2(a).map(|_| Answer::None)
            }
        }
    }

    /// The checks the margin account's actions share: `no market`;
    /// `margin not open`; `not this market's token`. Answers the token's
    /// place in the pair (0 base, 1 quote).
    fn margin_token(&self, mk: u32, token: u32) -> R<usize> {
        let Some(m) = self.m.markets.get(&mk) else {
            return no("no market");
        };
        if !self.is_open(bit::MARGIN) {
            return no("margin not open");
        }
        if token == m.base {
            Ok(0)
        } else if token == m.quote
            || (self.f().has(Fault::MoveAnyToken) && self.m.ledger.tokens.contains_key(&token))
        {
            Ok(1)
        } else {
            no("not this market's token")
        }
    }

    // Rule 22.
    fn open_margin(&mut self, mk: u32, token: u32) -> R<()> {
        self.margin_token(mk, token)?;
        let stated = self.margin_terms2();
        // Never refused for being open.
        self.m
            .ledger
            .open(&Address::margin(&self.sender, mk), token, stated)
    }

    // Rule 23.
    fn credit(&mut self, mk: u32) -> R<()> {
        if !self.m.markets.contains_key(&mk) {
            return no("no market");
        }
        if !self.is_open(bit::MARGIN) {
            return no("margin not open");
        }
        self.clock_step(mk)?;
        self.count(mk)?;
        self.x2.said.push((self.sender.clone(), mk));
        Ok(())
    }

    // Rule 12.
    fn moves(&mut self, which: Move, mk: u32, token: u32, amount: u64) -> R<()> {
        let t = self.margin_token(mk, token)?;
        if amount == 0 {
            return no("zero amount");
        }
        self.clock_step(mk)?;
        // Run 4 (vi): `toMargin` sends ONE repayment. Nothing of rule 12 reads the position
        // between M1 and the move, so a deposit M1 counts and what the move brings repay
        // together, after the move. (A move OUT reads `held` and the line after M2: there
        // the counted deposit repays first, and nothing is left to repay after.)
        // PLANTED (ToMarginRepaysTwice): the counted deposit repays apart, before the move.
        let who = self.sender.clone();
        // E of 22:30 (K1a for what is taken out of a margin row): K1 FIRST, as before a
        // trade's own legs (the sender's own position is covered like any other).
        // PLANTED (TakeOutRefused): the rule before: no K1 here.
        if which != Move::ToMargin && !self.f().has(Fault::TakeOutRefused) {
            self.k1_out(mk)?;
        }
        let mut p = if which == Move::ToMargin && !self.f().has(Fault::ToMarginRepaysTwice) {
            self.counted_of(&who, mk)
        } else {
            self.count(mk)?
        };
        let (spot, margin) = (
            Address::spot(&self.sender),
            Address::margin(&self.sender, mk),
        );
        let data = Data::new("move", mk);
        match which {
            Move::ToMargin => {
                if self.spot(token) < amount {
                    return no("insufficient funds");
                }
                self.send(token, spot, margin, amount, data)?;
                p.held[t] = add(p.held[t], amount)?;
                // M2: a deposit of the token owed repays. Never refused for the position.
                // Run 5 (xiv): a move of the token OWED that would lower the debt by nothing is
                // `too little to repay`. (A move of the other token never is: what repays then
                // is only a deposit M1 found.)
                let own = p.ds[t] > 0;
                self.m2(&who, mk, &mut p, own)?;
                // Point 5: his own repayment leaves nothing owed or a position of size.
                if own {
                    self.m.sized(mk, &p).map_err(String::from)?;
                }
            }
            Move::ToSpot | Move::Withdraw => {
                if p.held[t] < amount {
                    return no("insufficient funds");
                }
                // After it the position owes nothing or is inside its line (M3).
                let mut after = p.clone();
                after.held[t] -= amount;
                // PLANTED (ToSpotNoLine): not tested.
                if !self.m.inside_position(mk, &after) && !self.f().has(Fault::ToSpotNoLine) {
                    return no("over the margin limit");
                }
                // Point 5: what is left is a position of size.
                self.m.sized(mk, &after).map_err(String::from)?;
                // K1a (run 5, the coordinator's 21:00 decision, point 2): nothing is taken
                // out of a margin row while a weakest position is not inside its line.
                // E of 22:30: after K1, if somebody is STILL outside, the action is ACCEPTED
                // WITH NOTHING MOVED (as a trade's legs end); its covers stand, and event 18
                // says so. PLANTED (TakeOutRefused): refused `covers come first`, the rule
                // before (the refusal undoes the covers). PLANTED (TakeOutPastBacklog): it
                // moves although somebody is outside.
                if self.m.s2.is_open(bit::COVER)
                    && !self.f().has(Fault::TakeOutPastBacklog)
                    && self.somebody_outside(mk)
                {
                    if self.f().has(Fault::TakeOutRefused) {
                        return no("covers come first");
                    }
                    let action = if which == Move::ToSpot { 1 } else { 2 };
                    self.x2.waits.push((action, mk, token, amount, 0));
                    self.put_position(mk, p);
                    return Ok(());
                }
                // PLANTED (ToSpotByCreation): the creation test (M4) instead of the line.
                if self.f().has(Fault::ToSpotByCreation) {
                    if let Some(owes) = (0..2).find(|o| after.ds[*o] > 0) {
                        self.m
                            .creation(mk, owes, &after, None)
                            .map_err(String::from)?;
                    }
                }
                let to = if which == Move::ToSpot || self.f().has(Fault::WithdrawToSpot) {
                    spot
                } else {
                    Address::wallet(&self.sender)
                };
                // `withdrawMargin`: Tokens may refuse the person's own balance; the action fails with its text.
                self.send(token, margin, to, amount, data)?;
                if !self.f().has(Fault::MoveKeepsHeld) {
                    p.held[t] -= amount;
                }
            }
        }
        self.put_position(mk, p);
        Ok(())
    }

    /// Rule 9m: a take in margin mode: paid from and delivered into the
    /// margin account; what the account cannot pay is borrowed from the pool.
    fn take_margin(
        &mut self,
        mk: u32,
        side: u8,
        amount: u64,
        limit: Ratio,
        at_least: u64,
    ) -> R<TakeResult> {
        self.clock_step(mk)?;
        if side > 1 {
            return no("bad side");
        }
        if amount == 0 {
            return no("zero amount");
        }
        if !limit.valid() {
            return no("bad price");
        }
        // 1. M1 (and M2). K1 comes with the first leg (model.rs `legs`).
        let mut p = self.count(mk)?;
        // Step 5's "before the action": the debt shares as they stood before K1.
        let had = p.ds;
        // M4 (g) asks how the weakest of others stood before the action.
        let weak_before = [0, 1].map(|t| self.m.weakest_other_inside(mk, t, &self.sender));
        // 2. The legs exactly as mode 0, with 9b and K2.
        self.x2.margin = true;
        let buy = side == BUY;
        let l = self.legs(mk, buy, amount, limit)?;
        // Run 4: K1 comes with the first leg and no longer passes over the
        // sender's own position. The position is read again as K1's covers
        // left it. ("New debt" in step 5 stays what the text says: more debt
        // shares than BEFORE THE ACTION; CONTRACT-NOTES, run 4.)
        // PLANTED (OwnCoverOverwritten): the position read before K1 is kept.
        if !self.f().has(Fault::OwnCoverOverwritten) {
            let who = self.sender.clone();
            p = self.position_of(&who, mk);
        }
        if l.base < at_least {
            return no("filled too little");
        }
        if l.base == 0 {
            if self.ended_first2(&l) {
                // Run 4 (v): accepted with nothing traded; K1's covers and the clock step
                // stand. Steps 3 to 5 have nothing to pay, deliver or test.
                self.x2.take = Some(TakeMore {
                    covers: l.covers,
                    stopped: self.x2.stopped,
                    ..TakeMore::default()
                });
                return Ok(TakeResult::default());
            }
            return no("nothing done");
        }
        // 3. What the legs pay, fees included, against what is held of it.
        let (pays, gets) = if buy { (1, 0) } else { (0, 1) };
        let pay = add(if buy { l.quote } else { l.base }, l.fee)?;
        let mut borrowed = 0;
        if pay > p.held[pays] {
            if !self.is_open(bit::BORROW) {
                return no("borrowing not open");
            }
            if p.lend_orders > 0 && !self.f().has(Fault::LenderBorrows) {
                return no(self.lender_text2(mk));
            }
            borrowed = pay - p.held[pays];
            // 19 Dec (a finding of the audit of what the ledger can refuse): THE BORROW IS
            // THE TAKE'S MEANS, AND THE POOL ROW HOLDS IT OR THE TAKE IS `pool is lent out`.
            // The row holds `R - SD` and what the pool owes; M4 (d), read after the legs,
            // counts what the take's own pool legs pay in, so it is not the row's test.
            // PLANTED (BorrowRowUnasked): not asked; the transfer fails in the ledger.
            let token = [self.m.markets[&mk].base, self.m.markets[&mk].quote][pays];
            if self.m.ledger.balance(&Address::pool(mk), token) < borrowed
                && !self.f().has(Fault::BorrowRowUnasked)
            {
                return no("pool is lent out");
            }
            self.borrow(mk, pays, &mut p, borrowed)?;
        }
        self.pay_legs(mk, buy, &l, 0)?;
        // 4. What the legs deliver is added to `held`; then M2.
        p.held[pays] -= pay;
        p.held[gets] = add(p.held[gets], if buy { l.base } else { l.quote })?;
        let who = self.sender.clone();
        // (xiv): what the legs delivered is the sender's own repayment.
        let repaid = self.m2(&who, mk, &mut p, true)?;
        self.put_position(mk, p.clone());
        // 5. New debt meets the creation test (M4); a position that owes
        // and took no new debt must be inside its line (M3).
        match (0..2).find(|t| p.ds[*t] > had[*t]) {
            Some(t) => self
                .m
                .creation(mk, t, &p, weak_before[t])
                .map_err(String::from)?,
            None if !self.m.inside_position(mk, &p) => return no("over the margin limit"),
            None => {}
        }
        // Point 5: a position that owes after its owner's own take is of size.
        self.m.sized(mk, &p).map_err(String::from)?;
        self.x2.take = Some(TakeMore {
            borrowed,
            repaid,
            covers: l.covers,
            stopped: self.x2.stopped,
        });
        Ok(TakeResult {
            base: l.base,
            quote: l.quote,
            fee: l.fee,
            levels: l.levels,
        })
    }

    // Rule 18.
    fn exit2(&mut self, mk: u32, shares: u64) -> R<()> {
        let m = self.m.markets[&mk].clone();
        if shares == 0 || self.spot(m.share_token) < shares {
            return no("insufficient shares");
        }
        self.clock_step(mk)?;
        let now = self.time;
        let f = self.f();
        let key = (self.sender.clone(), mk);
        let had = self.m.s2.exits.remove(&key);
        let trial = self.m.s2.leaver;
        if trial != LeaverTrial::Off {
            // (The trial.) The request stands as a notice: its end, and the rate of both
            // tokens climbs until then, as under a lender's notice (rule 16).
            let ends = now.saturating_add(self.m.s2.markets[&mk].params.notice_secs);
            self.m.s2.exit_ends.insert(key.clone(), ends);
            for d in &mut self.m.s2.markets.get_mut(&mk).expect("market").debt {
                d.notice_until = d.notice_until.max(ends);
            }
        }
        let m2 = self.m.s2.markets.get_mut(&mk).expect("market");
        let most = m2.params.exit_generations_max;
        let q = &mut m2.queue;
        let (mut swept, mut touched) = (None, vec![]);
        // 1. What the sender's row has earned is written down; the fraction
        // of an atom that leaves stays with its generation. (`g = 0`: no row.)
        let mut e = match had {
            None => {
                q.rows += 1;
                Exit::default()
            }
            Some(mut e) => {
                let old = q.gens.get_mut(&e.g).expect("its generation");
                for t in 0..2 {
                    let (whole, left) =
                        exit_earned(e.stake, old.acc[t], e.acc0[t]).ok_or("overflow")?;
                    e.owed[t] = add(e.owed[t], whole - e.taken[t])?;
                    e.taken[t] = 0;
                    e.acc0[t] = old.acc[t];
                    old.rem[t] = old.rem[t].add(left);
                }
                e
            }
        };
        // 2. The generation that takes joiners is the newest, while shares
        // wait in it and the request's units fit under the bound.
        let takes = |gen: &QGen, shares: u64| -> bool {
            let units = w(shares).mul(w(gen.qs)).div_floor(w(gen.qr)).to_u128();
            f.has(Fault::ExitCapIgnored)
                || units
                    .is_some_and(|u| u > 0 && gen.qs.checked_add(u).is_some_and(|s| s < QS_LIMIT))
        };
        let newest = |q: &Queue| q.gens.get(&q.qg).filter(|g| g.qr > 0).cloned();
        // (The leaver's-wait trial only: every request waits in a generation of its own, so
        // that it can leave by itself at its notice's end; `exit_generations_max` is not asked.)
        let alone = trial != LeaverTrial::Off;
        let stays = if alone {
            e.g != 0
                && q.gens
                    .get(&e.g)
                    .is_some_and(|gen| gen.qr > 0 && takes(gen, shares))
        } else {
            e.g != 0 && e.g == q.qg && newest(q).is_some_and(|gen| takes(&gen, shares))
        };
        let mut brings = shares;
        if e.g != 0 && !stays {
            // 3. The row leaves its generation. The shares of it that still
            // wait come along (they stay in the QUEUE row), and what it is
            // owed with that much of what was put aside.
            let old = q.gens.get_mut(&e.g).expect("its generation");
            if old.qr > 0 {
                let back = w(e.stake)
                    .mul(w(old.qr))
                    .div_floor(w(old.qs))
                    .to_u64()
                    .expect("at most QR");
                brings = add(shares, back)?;
                if !f.has(Fault::ExitMoveDoubles) {
                    old.qr -= back;
                }
                if old.qr == 0 {
                    old.open = false;
                }
            }
            old.qs -= e.stake;
            for t in 0..2 {
                old.due[t] = old.due[t].checked_sub(e.owed[t]).ok_or("fault: exit")?;
            }
            old.n -= 1;
            if old.n == 0 {
                swept = q.gens.remove(&e.g).map(|gen| (e.g, gen));
            }
            touched.push(e.g);
            e.stake = 0;
            e.g = 0;
        }
        let target = match newest(q) {
            _ if stays => e.g,
            Some(gen) if !alone && takes(&gen, brings) => q.qg,
            _ => {
                // A new generation; never more than `exit_generations_max` with shares waiting.
                let live = q.live().len();
                if live as u32 >= most && !f.has(Fault::ExitBusyIgnored) && !alone {
                    return no("exit queue busy");
                }
                if live == 0 {
                    q.paid_at = now;
                    q.qcarry = 0;
                }
                q.qg += 1;
                q.gens.insert(q.qg, QGen::default());
                q.qg
            }
        };
        // 4. Its stake units, at the generation's units per waiting share.
        let gen = q.gens.get_mut(&target).expect("generation");
        let units = if gen.qs == 0 || f.has(Fault::UnitsNotProRata) {
            Some((brings as u128) << 32)
        } else {
            w(brings).mul(w(gen.qs)).div_floor(w(gen.qr)).to_u128()
        };
        let units = units
            .filter(|u| *u > 0 && gen.qs.checked_add(*u).is_some())
            .ok_or("overflow")?;
        if e.g != target {
            gen.n += 1;
            for t in 0..2 {
                gen.due[t] = add(gen.due[t], e.owed[t])?;
            }
            e.g = target;
        }
        e.stake += units;
        gen.qs += units;
        gen.qr = add(gen.qr, brings)?;
        gen.open = true;
        e.acc0 = gen.acc;
        e.shares_in = add(e.shares_in, shares)?;
        self.m.s2.exits.insert(key, e);
        if let Some((old, gen)) = swept {
            self.sweep_queue(mk, old, &gen)?;
        }
        for g in touched {
            self.touch_queue(mk, g);
        }
        self.touch_queue(mk, target);
        self.send(
            m.share_token,
            Address::spot(&self.sender),
            Address::queue(mk),
            shares,
            Data::new("exit", mk),
        )
    }

    /// The last row of a generation went: what rounding left of what was put
    /// aside for it goes to the fee pot (as E5). No transfer: both are in
    /// the pool's row. A guard, as stage 1's `fault: due`: what is left is
    /// exactly the generation's remainder, whole atoms.
    fn sweep_queue(&mut self, mk: u32, g: u32, gen: &QGen) -> R<()> {
        self.touch_queue(mk, g);
        for t in 0..2 {
            if gen.rem[t] != w(gen.due[t]).shl(QACC_BITS) {
                return no("fault: exit");
            }
        }
        if self.f().has(Fault::ExitDustKept) {
            return Ok(());
        }
        let m2 = self.m.s2.markets.get_mut(&mk).expect("market");
        for t in 0..2 {
            m2.debt[t].exit_due -= gen.due[t];
        }
        let to_reserve = self.f().has(Fault::ExitDustToReserve);
        let m = self.mk(mk);
        if to_reserve {
            // PLANTED: to the reserves.
            m.x += gen.due[0];
            m.y += gen.due[1];
        } else {
            m.fx += gen.due[0];
            m.fy += gen.due[1];
        }
        Ok(())
    }

    /// Rules 18b (`claimExit`) and 18c (`cancelExit`).
    fn claim_exit(&mut self, mk: u32, cancel: bool) -> R<()> {
        let Some(m) = self.m.markets.get(&mk).cloned() else {
            return no("no market");
        };
        if !self.is_open(bit::QUEUE) {
            return no("not open");
        }
        let key = (self.sender.clone(), mk);
        if !self.m.s2.exits.contains_key(&key) {
            return no("no exit");
        }
        self.clock_step(mk)?;
        if !cancel {
            // (The leaver's-wait trial only: the leaver's own press.)
            self.exit_leavings(mk)?;
        }
        let f = self.f();
        let mut e = self.m.s2.exits[&key].clone();
        let m2 = self.m.s2.markets.get_mut(&mk).expect("market");
        let q = &mut m2.queue;
        let gen = q.gens.get_mut(&e.g).expect("its generation");
        // What the stake has earned and not taken, and what it brought along.
        let (mut pays, mut had, mut left) = ([0u64; 2], [0u64; 2], [W::ZERO; 2]);
        for t in 0..2 {
            (had[t], left[t]) = exit_earned(e.stake, gen.acc[t], e.acc0[t]).ok_or("overflow")?;
            pays[t] = add(had[t] - e.taken[t], e.owed[t])?;
        }
        // 18c: the shares still waiting go back.
        let mut returned = 0;
        if cancel && gen.qr > 0 {
            returned = w(e.stake)
                .mul(w(gen.qr))
                .div_floor(w(gen.qs))
                .to_u64()
                .expect("at most QR");
            if !f.has(Fault::CancelKeepsStake) {
                gen.qr -= returned;
            }
            if gen.qr == 0 {
                gen.open = false;
            }
            e.shares_in = e.shares_in.saturating_sub(returned).max(e.burnt);
        }
        // The row goes when nothing of it waits.
        let goes = cancel || gen.qr == 0;
        // The retired shares that are the sender's and not yet burnt: what
        // it put in, less what still waits (rounded up) and what it burnt.
        let waiting = if goes {
            0
        } else {
            w(e.stake)
                .mul(w(gen.qr))
                .div_ceil(w(gen.qs))
                .to_u64()
                .unwrap_or(u64::MAX)
        };
        let mut burn = (e.shares_in - e.burnt)
            .saturating_sub(waiting)
            .min(q.retired);
        if goes && q.rows == 1 {
            // The market's last EXIT row: nothing retired stays behind it.
            burn = q.retired;
        }
        if !goes && pays == [0, 0] && burn == 0 {
            return no("nothing to claim");
        }
        for (t, token) in [m.base, m.quote].into_iter().enumerate() {
            // PLANTED (ExitPoolUnchecked): not asked; the transfer fails in Tokens.
            if self.m.ledger.balance(&Address::pool(mk), token) < pays[t]
                && !f.has(Fault::ExitPoolUnchecked)
            {
                return no("pool is lent out");
            }
        }
        // The figures.
        let gen = q.gens.get_mut(&e.g).expect("its generation");
        for t in 0..2 {
            // Nobody is paid more than slices put aside for the generation.
            gen.due[t] = gen.due[t].checked_sub(pays[t]).ok_or("fault: exit")?;
            m2.debt[t].exit_due = m2.debt[t]
                .exit_due
                .checked_sub(pays[t])
                .ok_or("fault: exit")?;
            if !f.has(Fault::ClaimPaysAgain) {
                e.taken[t] = had[t];
                e.owed[t] = 0;
            }
        }
        e.burnt += burn;
        q.retired -= burn;
        let g = e.g;
        let mut swept = None;
        if goes {
            // Its stake leaves the generation's units; the fraction of an atom its floor left stays there.
            if !(cancel && f.has(Fault::CancelKeepsStake)) {
                gen.qs -= e.stake;
            }
            for t in 0..2 {
                gen.rem[t] = gen.rem[t].add(left[t]);
            }
            gen.n -= 1;
            q.rows -= 1;
            if gen.n == 0 {
                swept = q.gens.remove(&g);
            }
            self.m.s2.exits.remove(&key);
            self.m.s2.exit_ends.remove(&key);
        } else {
            self.m.s2.exits.insert(key, e);
        }
        self.touch_queue(mk, g);
        if let Some(gen) = swept {
            self.sweep_queue(mk, g, &gen)?;
        }
        // The transfers: the payments, the shares that return, the burn.
        let me = Address::spot(&self.sender);
        let data = Data::new("exit", mk).deal(pays[0], pays[1]);
        self.send(m.base, Address::pool(mk), me.clone(), pays[0], data.clone())?;
        self.send(
            m.quote,
            Address::pool(mk),
            me.clone(),
            pays[1],
            data.clone(),
        )?;
        self.send(
            m.share_token,
            Address::queue(mk),
            me,
            returned,
            data.clone(),
        )?;
        self.send(
            m.share_token,
            Address::queue(mk),
            Address::issuer(),
            burn,
            data,
        )?;
        if burn > 0 {
            self.m.ledger.burn(m.share_token, burn)?;
        }
        Ok(())
    }

    // Rule 20.
    fn set_open(&mut self, bits: u32) -> R<()> {
        let f = self.f();
        if self.sender != EX && !f.has(Fault::OpenAnySender) {
            return no("not owner");
        }
        let s = &self.m.s2;
        if bits & !s.built != 0 {
            return no("not built");
        }
        let has = |part: u32| bits & part == part;
        let borrow_needs = if f.has(Fault::BorrowOpensWithoutQueue) {
            bit::BAND | bit::COVER
        } else {
            bit::BAND | bit::COVER | bit::QUEUE
        };
        let missing = (has(bit::BORROW) && !has(borrow_needs))
            || (has(bit::LEND) && !has(bit::BORROW))
            || (bits & (bit::SUPPORT | bit::CLOSE | bit::REST) != 0 && !has(bit::COVER))
            // MARGIN, BAND, COVER and QUEUE are never cleared once set.
            || (s.open & bit::KEPT & !bits != 0 && !f.has(Fault::KeptBitCleared));
        if missing {
            return no("missing part");
        }
        if bits & bit::BORROW != 0 && self.m.s2.open & bit::BORROW == 0 {
            // C3's gate: the rate of every market starts here (each at its next clock step).
            self.m.s2.borrow_since = self.time;
        }
        self.m.s2.open = bits;
        self.x2.opened = true;
        Ok(())
    }

    // Rule 21.
    fn set_params(&mut self, mk: u32, params: MarginParams) -> R<()> {
        let f = self.f();
        if self.sender != EX && !f.has(Fault::ParamsAnySender) {
            return no("not owner");
        }
        if mk != 0 && !self.m.markets.contains_key(&mk) {
            return no("no market");
        }
        if !params.valid(self.m.max_levels, f) {
            return no("bad params");
        }
        // Run 5 (the coordinator's 21:00 decision, point 4): the tie that keeps "no
        // default" (I16): the band on where borrowing is possible, the cushion against the
        // speed limit at the debt limit, one clock step's interest against the cushion.
        if !params.holds_but(f) {
            return no("bad params");
        }
        if mk == 0 {
            self.m.s2.defaults = params;
        } else {
            // C1 first, with the old values.
            if f.has(Fault::ParamsBeforeClock) {
                self.m.s2.markets.get_mut(&mk).expect("market").params = params;
            }
            self.clock_step(mk)?;
            // D of 21:50: a notice's end is fixed when it is given; a change of
            // `notice_secs` is for the notices given after it (no state: the order row
            // holds its own `notice_ends`, and nothing else of a notice reads the period).
            // PLANTED (NoticeEndFollows): the notices that run move with the period.
            let old = self.m.s2.markets[&mk].params.notice_secs;
            if f.has(Fault::NoticeEndFollows) && old != params.notice_secs {
                for lo in self.m.s2.lend_orders.values_mut() {
                    if lo.key.0 == mk && lo.notice_ends != 0 {
                        lo.notice_ends = lo
                            .notice_ends
                            .saturating_sub(old)
                            .saturating_add(params.notice_secs)
                            .max(1);
                    }
                }
            }
            let m2 = self.m.s2.markets.get_mut(&mk).expect("market");
            // The fraction of a share the queue carries is counted in the OLD
            // `exit_day`: under a shorter one it would be worth many shares
            // (I12). It is dropped when `exit_day` changes (A2 2026-12-18).
            if m2.params.exit_day != params.exit_day && !f.has(Fault::CarryKeptAcrossParams) {
                m2.queue.qcarry = 0;
            }
            m2.params = params;
        }
        self.x2.params.push(mk);
        Ok(())
    }

    // ----- the events ---------------------------------------------------------

    /// What stage 2 adds to the outcome: events 8, 10, 12, 14, 16, 17 in the
    /// fixed order, absolute values, one per changed thing.
    pub(crate) fn more2(&mut self, before: &Model) -> More {
        let f = self.f();
        let (was, is) = (&before.s2, &self.m.s2);
        let mut events = vec![];
        // 16.
        for mk in &self.x2.params {
            let params = if *mk == 0 {
                is.defaults
            } else {
                is.markets[mk].params
            };
            events.push(Event2::ParamsChanged {
                market: *mk,
                params,
            });
        }
        // 8: the clock step that advanced the clock.
        for mk in &self.x2.clock {
            let m2 = &is.markets[mk];
            if !(f.has(Fault::ClockEventOnlyOnMove)
                && was.markets.get(mk).is_some_and(|b| b.slow == m2.slow))
            {
                // PLANTED (TurnNotSaid): K1's turn as the action found it.
                let turn = if f.has(Fault::TurnNotSaid) {
                    was.markets.get(mk).map_or(1, |b| b.cover_turn)
                } else {
                    m2.cover_turn
                };
                events.push(Event2::ClockChanged {
                    market: *mk,
                    slow: m2.slow,
                    time: m2.time,
                    turn,
                });
            }
        }
        // 12: every generation whose figures changed; the newest carries
        // `retired` and `paidAt` when nothing else of the market is said.
        let figures = |s: &State, mk: u32, g: u32| {
            let q = &s.markets.get(&mk)?.queue;
            let gen = q.gens.get(&g).cloned();
            Some((gen.is_some(), gen.unwrap_or_default(), q.retired, q.paid_at))
        };
        let mut queue = self.x2.queue.clone();
        for (mk, m2) in &is.markets {
            let b = was
                .markets
                .get(mk)
                .map(|b| (b.queue.retired, b.queue.paid_at));
            if b.is_some_and(|b| b != (m2.queue.retired, m2.queue.paid_at))
                && !queue.iter().any(|(m, _)| m == mk)
            {
                // The newest generation there is carries them.
                if let Some(g) = m2.queue.gens.keys().next_back() {
                    queue.push((*mk, *g));
                }
            }
        }
        // In the order of their numbers, the oldest first.
        queue.sort();
        for (mk, g) in queue {
            let (b, a) = (figures(was, mk, g), figures(is, mk, g));
            let Some((there, gen, retired, paid_at)) = a else {
                continue;
            };
            let same = b.as_ref().is_some_and(|b| {
                (b.0, b.1.qr, b.1.qs, b.1.acc, b.1.open, b.2, b.3)
                    == (there, gen.qr, gen.qs, gen.acc, gen.open, retired, paid_at)
            });
            if same || (!there && !b.as_ref().is_some_and(|b| b.0)) {
                continue;
            }
            let last = b.map(|b| b.1).unwrap_or_default();
            let mut e = if there {
                Event2::QueueChanged {
                    market: mk,
                    generation: g,
                    qr: gen.qr,
                    qs: gen.qs,
                    acc: gen.acc,
                    retired,
                    paid_at,
                    open: gen.open,
                }
            } else {
                // Swept: one event says it is gone, with its last `acc`.
                Event2::QueueChanged {
                    market: mk,
                    generation: g,
                    qr: 0,
                    qs: 0,
                    acc: last.acc,
                    retired,
                    paid_at,
                    open: false,
                }
            };
            if f.has(Fault::QueueEventDifference) {
                // PLANTED: the shares that left, not the shares that wait.
                if let Event2::QueueChanged { qr, .. } = &mut e {
                    *qr = last.qr.abs_diff(*qr);
                }
            }
            events.push(e);
        }
        // 7: per token (base, quote) whose figures of debt or whose weakest position changed.
        for (mk, m2) in &is.markets {
            let Some(b) = was.markets.get(mk) else {
                continue;
            };
            let pool = &self.m.markets[mk];
            for (t, token) in [pool.base, pool.quote].into_iter().enumerate() {
                let (d, weak) = (&m2.debt[t], is.weak_figures(*mk, t));
                let figures = |d: &Debt| {
                    (
                        d.sd,
                        d.ds,
                        d.rate,
                        d.stepped,
                        d.notice_until,
                        d.a,
                        d.lin,
                        d.owed,
                        d.earn_edge,
                        d.due,
                    )
                };
                if figures(d) == figures(&b.debt[t]) && weak == was.weak_figures(*mk, t) {
                    continue;
                }
                let earn = if d.earn_edge == 0 {
                    (0, 0)
                } else {
                    (
                        crate::math::Price::from_rank(d.earn_edge).m,
                        crate::math::Price::from_rank(d.earn_edge).x,
                    )
                };
                events.push(Event2::DebtChanged {
                    market: *mk,
                    token,
                    debt: d.sd,
                    shares: d.ds,
                    rate_ppm: d.rate,
                    stepped: d.stepped,
                    notice_until: d.notice_until,
                    acc: d.a,
                    lend_in: d.lin,
                    owed: d.owed,
                    earn,
                    weak,
                    time: m2.time,
                    due: d.due,
                });
            }
        }
        // 9: every generation whose lend figures changed (one that went: its last figures, `SL` 0).
        // 11: every order of kind LEND whose figures changed (one that went: `sl` 0).
        if !f.has(Fault::LendEventsMissing) {
            let mut keys: Vec<&(LevelKey, u32)> = was.lend.keys().chain(is.lend.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                let gone = self.x2.lend_gone.iter().find(|(key, _)| key == k);
                let (old, new) = (was.lend.get(k), is.lend.get(k).or(gone.map(|(_, lg)| lg)));
                let Some(lg) = new.filter(|lg| Some(*lg) != old) else {
                    continue;
                };
                let p = crate::math::Price::from_rank(k.0 .2);
                events.push(Event2::LendChanged {
                    market: k.0 .0,
                    side: k.0 .1,
                    price: (p.m, p.x),
                    generation: k.1,
                    sl: lg.sl,
                    sn: lg.sn,
                    gacc: lg.gacc,
                    snap_a: lg.snap_a,
                });
            }
            let mut ids: Vec<&u64> = was
                .lend_orders
                .keys()
                .chain(is.lend_orders.keys())
                .collect();
            ids.sort();
            ids.dedup();
            for id in ids {
                let gone = self.x2.lend_orders_gone.iter().find(|(o, _)| o == id);
                let (old, new) = (
                    was.lend_orders.get(id),
                    is.lend_orders.get(id).or(gone.map(|(_, lo)| lo)),
                );
                let Some(lo) = new.filter(|lo| Some(*lo) != old) else {
                    continue;
                };
                events.push(Event2::LendOrderChanged {
                    account: lo.owner.clone(),
                    order: *id,
                    sl: lo.sl,
                    gacc0: lo.gacc0,
                    ifix: lo.ifix,
                    itaken: lo.itaken,
                    notice_ends: lo.notice_ends,
                });
            }
        }
        // 13 with its 3, per cover step in the order made; then 15.
        events.extend(self.x2.cover_events.iter().cloned());
        for (mk, t, amount, to_lost) in &self.x2.losses {
            let pool = &self.m.markets[mk];
            // PLANTED (LostUntold): the event says nothing of LOST.
            let told = !self.f().has(Fault::LostUntold);
            events.push(Event2::LossBooked {
                market: *mk,
                token: [pool.base, pool.quote][*t],
                amount: *amount,
                to_lost: if told { *to_lost } else { 0 },
            });
        }
        // 19 (H of 22:30): a position K1 could not cover in full, left outside.
        for (mk, t, short) in std::mem::take(&mut self.x2.shorts) {
            let pool = &self.m.markets[&mk];
            events.push(Event2::CoverShort {
                market: mk,
                token: [pool.base, pool.quote][t],
                short,
                time: self.time,
            });
        }
        // 10: the covered positions in the order covered, then the sender's (and any other that changed).
        let covered: Vec<(String, u32)> = self
            .x2
            .covers
            .iter()
            .map(|c| (c.account.clone(), c.market))
            .collect();
        let mut keys: Vec<&(String, u32)> = was
            .positions
            .keys()
            .chain(is.positions.keys())
            .filter(|k| was.positions.get(*k) != is.positions.get(*k))
            .collect();
        keys.extend(self.x2.said.iter());
        keys.extend(covered.iter());
        let place = |k: &(String, u32)| covered.iter().position(|c| c == k).unwrap_or(usize::MAX);
        keys.sort_by_key(|k| (place(k), k.0 == self.sender, (*k).clone()));
        keys.dedup();
        for key in keys {
            if f.has(Fault::PositionEventMissing) && self.x2.margin {
                continue;
            }
            let p = is.positions.get(key).cloned().unwrap_or_default();
            events.push(Event2::PositionChanged {
                account: key.0.clone(),
                market: key.1,
                held: p.held,
                shares: p.ds,
                lend_orders: p.lend_orders,
                due: p.due,
            });
        }
        // 14.
        let mut keys: Vec<&(String, u32)> = was
            .exits
            .keys()
            .chain(is.exits.keys())
            .filter(|k| was.exits.get(*k) != is.exits.get(*k))
            .collect();
        keys.sort();
        keys.dedup();
        for key in keys {
            let gone = Exit {
                g: was.exits.get(key).map_or(0, |e| e.g),
                ..Exit::default()
            };
            let e = is.exits.get(key).cloned().unwrap_or(gone);
            events.push(Event2::ExitChanged {
                account: key.0.clone(),
                market: key.1,
                generation: e.g,
                stake: e.stake,
                acc0: e.acc0,
                taken: e.taken,
                owed: e.owed,
                shares_in: e.shares_in,
                burnt: e.burnt,
            });
        }
        // 17.
        if self.x2.opened {
            events.push(Event2::OpenChanged {
                open: is.open,
                built: is.built,
                borrow_since: is.borrow_since,
            });
        }
        // 18: what the action did not move (E of 22:30), in the order asked.
        for (action, market, token, amount, order) in std::mem::take(&mut self.x2.waits) {
            events.push(Event2::CoversFirst {
                account: self.sender.clone(),
                market,
                action,
                token,
                amount,
                order,
            });
        }
        More {
            events,
            take: self.x2.take,
            pool_legs: std::mem::take(&mut self.x2.pool_legs),
            slices: std::mem::take(&mut self.x2.slices),
            covers: std::mem::take(&mut self.x2.covers),
            looked: std::mem::take(&mut self.x2.looked),
            losses: std::mem::take(&mut self.x2.losses),
            forgone: std::mem::take(&mut self.x2.forgone),
            unfit: std::mem::take(&mut self.x2.unfit),
            kept: std::mem::take(&mut self.x2.kept),
            dry: std::mem::take(&mut self.x2.dry),
            clock: self.x2.clock_k1,
            out: self.x2.out_k1,
            leaver: self.x2.leaver,
        }
    }
}
