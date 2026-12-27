//! Stage 2 of `ex` (actions-2.md): what it adds to the state, its actions,
//! its events, and the places where it changes a stage 1 action.
//!
//! THIS FILE holds the sub-stages 2b (the clock and the band) and 2f (the
//! gradual pool exit), with rules 19 (`poke`), 20 (`setOpen`) and 21
//! (`setParams`). `params::bit::BUILT` tells rule 20 what the build has.
//!
//! 20 Dec: THE OLD STAGE 2 MARGIN LEFT THIS CRATE: the margin account and its
//! moves (2a), borrowing, the line, covers and interest (2c, 2d: src/debt.rs),
//! lending by people (2e: src/lend.rs). All of it is readable at 46ddd102b8.
//! Borrowing, forced closing, interest and lending come back in the tested
//! shape (exchange-rules-r4.md and the model that tested it), part by part.
//! THE RULE FOR LEAVING A POOL IS THE OWNER'S AND STAYS: gradual, 5% of the
//! shares a day, pro rata, cancellable, new money nets first.
//!
//! Stage 1's code calls in here at a handful of marked places (`*2` in
//! model.rs); nothing of stage 1 is copied.

use crate::clock::{self, Band};
use crate::fault::Fault;
use crate::ledger::{Address, EX};
use crate::math::{largest, mul_div_floor, MIN_RESERVE};
use crate::model::{add, no, Action, Answer, Data, Legs, Model, Run, R};
use crate::params::{bit, MarginParams, PPM};
use crate::wide::{w, W};
use std::collections::BTreeMap;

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
    /// The deviation's three stored figures (`clock::Deviation`).
    pub dev: clock::Deviation,
    /// `EXITDUE`, base and quote: what slices have put aside and leavers have not claimed.
    pub exit_due: [u64; 2],
    pub queue: Queue,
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

/// actions-2.md section 2, "In `ex`".
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct State {
    /// Rule 20: the parts that are open, and the parts this build has.
    pub open: u32,
    pub built: u32,
    /// What a new market starts with.
    pub defaults: MarginParams,
    pub markets: BTreeMap<u32, Market2>,
    /// By (account, market).
    pub exits: BTreeMap<(String, u32), Exit>,
    /// Margin, part 2: positions, steps and debts (src/margin.rs).
    pub margin: crate::margin::Book,
}

impl State {
    pub fn new() -> State {
        State {
            open: 0,
            built: bit::BUILT,
            defaults: MarginParams::default(),
            markets: BTreeMap::new(),
            exits: BTreeMap::new(),
            margin: Default::default(),
        }
    }

    pub fn is_open(&self, part: u32) -> bool {
        self.open & part == part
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

    /// 9b: the limits `[base, quote]` of a market whose pool is priced from
    /// the kept product `k`: its base reserve where a sell's pool leg stops,
    /// its quote reserve where a buy's does. `[0, 0]`: no limit (the bit BAND
    /// is closed, or `speed_ppm` is 0).
    pub fn limits(&self, market: u32, k: u128) -> [u64; 2] {
        match self.markets.get(&market) {
            Some(m2) if self.is_open(bit::BAND) && m2.params.speed_ppm > 0 => {
                clock::stops(k, m2.slow, m2.params.speed_ppm)
            }
            _ => [0, 0],
        }
    }
}

impl Default for State {
    fn default() -> State {
        State::new()
    }
}

/// The actions actions-2.md adds that this build has. (`exitPool` keeps its
/// stage 1 shape.)
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action2 {
    /// Rule 18b.
    ClaimExit { market: u32 },
    /// Rule 18c.
    CancelExit { market: u32 },
    /// Rule 19.
    Poke { market: u32 },
    /// Rule 20.
    SetOpen { bits: u32 },
    /// Rule 21; `market = 0`: the defaults.
    SetParams { market: u32, params: MarginParams },
}

impl Action2 {
    pub fn name(&self) -> &'static str {
        match self {
            Action2::ClaimExit { .. } => "claimExit",
            Action2::CancelExit { .. } => "cancelExit",
            Action2::Poke { .. } => "poke",
            Action2::SetOpen { .. } => "setOpen",
            Action2::SetParams { .. } => "setParams",
        }
    }
    /// The market the action names.
    pub fn market(&self) -> Option<u32> {
        match self {
            Action2::ClaimExit { market }
            | Action2::CancelExit { market }
            | Action2::Poke { market } => Some(*market),
            Action2::SetParams { market, .. } => (*market != 0).then_some(*market),
            Action2::SetOpen { .. } => None,
        }
    }
}

/// The UI events of actions-2.md section 5 that this build sends: 8, 12, 14,
/// 16, 17. Stage 1's `Event` keeps its variants: events 0 to 6 are a declared
/// shape.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event2 {
    /// 8.
    ClockChanged {
        market: u32,
        slow: i64,
        time: u32,
        variance: u128,
        sample: i64,
        sum: i128,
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
    /// 9: the surcharge pot after an action that changed it.
    SurchargeChanged { market: u32, base: u64, quote: u64 },
    /// 16; `market = 0`: the defaults.
    ParamsChanged { market: u32, params: MarginParams },
    /// 17.
    OpenChanged { open: u32, built: u32 },
    /// 10 and 11: margin, part 2 (src/margin.rs).
    Margin(crate::margin::MarginEvent),
    /// 7, 13 and 15: margin, part 3 (src/cover.rs).
    Cover(crate::cover::CoverEvent),
}

impl Event2 {
    /// Its number in actions-2.md section 5.
    pub fn number(&self) -> u8 {
        match self {
            Event2::ClockChanged { .. } => 8,
            Event2::QueueChanged { .. } => 12,
            Event2::ExitChanged { .. } => 14,
            Event2::ParamsChanged { .. } => 16,
            Event2::SurchargeChanged { .. } => 9,
            Event2::OpenChanged { .. } => 17,
            Event2::Margin(e) => e.number(),
            Event2::Cover(e) => e.number(),
        }
    }
    /// Its place in the fixed order of one action.
    pub fn place(&self) -> usize {
        event_place(self.number())
    }
}

/// The place of an event number in the FIXED order of one action
/// (actions-2.md section 5), for the events this build sends:
/// 0, 16, 8, 7, 12, 1, 9, 11, 13, 2, 4, 18, 3, 15, 10, 14, 5, 6, 17. (9, the surcharge pot,
/// stands right after 1, the pool it belongs to; 11, a token's debt, after 9; 10, a
/// position, after 3. Part 3: 7 after 8, the clock it belongs to; 13 after 11, the debt it
/// paid; 15 right before 10, the position it left; 18 right after 4, the order it
/// belongs to.)
pub fn event_place(number: u8) -> usize {
    const ORDER: [u8; 19] = [
        0, 16, 8, 7, 12, 1, 9, 11, 13, 2, 4, 18, 3, 15, 10, 14, 5, 6, 17,
    ];
    ORDER
        .iter()
        .position(|n| *n == number)
        .expect("an event number of actions-2.md")
}

/// What `TakeResult` gains (rule 9). Carried beside the stage 1 result.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TakeMore {
    /// 0 no; 1 the level limit; 3 the band left pool trade undone.
    pub stopped: u8,
    /// The part of the take's `fee` that is surcharge, booked to the surcharge pot (0 until
    /// the surcharge is built: the next piece of part 1).
    pub surcharge: u64,
}

/// A pool leg the action made: the pool before and after it (for I14).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PoolLeg {
    pub market: u32,
    pub buy: bool,
    /// The kept product the pool was priced from when the leg was made.
    pub k: u128,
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
    /// The surcharge pots it was taken from, base and quote.
    pub surcharge: [u64; 2],
    /// Put aside for the generation; base, quote.
    pub pay: [u64; 2],
}

/// What stage 2 adds to an action's outcome.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct More {
    /// Events 8, 12, 14, 16, 17, in the fixed order among themselves.
    pub events: Vec<Event2>,
    /// For a `take`: the new field of its result.
    pub take: Option<TakeMore>,
    pub pool_legs: Vec<PoolLeg>,
    /// The slices of the exit queue the action ran, in order.
    pub slices: Vec<SliceLeg>,
    /// Margin, part 2: what a margin `take` or `placeLimit` borrowed and paid back.
    pub lent: Option<crate::margin::Lent>,
    /// Margin, part 3 (with its bit open): how many covers the action made (events 13).
    pub covers: Option<crate::cover::Covers>,
    /// Each purchase a cover made from the pool: the pool before and after it. (The slow
    /// average went with each: C2 is worked again with them.)
    pub cover_legs: Vec<PoolLeg>,
    /// What the covers put in the fee pots of the market they were made in, base and
    /// quote: their fees and their charges. (An action makes covers in the one market it
    /// names.)
    pub cover_pots: [u64; 2],
    pub cover_market: u32,
    /// THE OPEN POINT, MEASURED: atoms of what the action's covers owed the orders they
    /// bought from that the pool's row could not pay at once, because the covered had not
    /// handed over (`Book::paid_due` grew by it). 0: the row reached every time.
    pub paid_short: u64,
    /// What each cover of the action did to each group it covered, in the order made:
    /// for the checks alone (no event says it).
    pub cover_steps: Vec<crate::cover::StepCover>,
    /// The hand-overs the action made, in the order made: the market, whose, and what each
    /// wrote (the one arithmetic's answer, `margin::Now`). For the checks alone: the
    /// account's event 15 says what left its row; its position is read
    /// (`Model::position`).
    pub handed: Vec<(u32, String, crate::margin::Now)>,
}

/// What an action notes while it runs.
#[derive(Default, Clone)]
pub struct Scratch {
    pub(crate) stopped: u8,
    /// The surcharge of the take's pool legs (the answer's `surcharge`).
    pub(crate) surcharge: u64,
    pub(crate) take: Option<TakeMore>,
    pub(crate) pool_legs: Vec<PoolLeg>,
    pub(crate) slices: Vec<SliceLeg>,
    /// (For the planted fault `ClockSweep` only.) The sweep is running.
    pub(crate) sweeping: bool,
    /// Markets whose clock step advanced the clock.
    pub(crate) clock: Vec<u32>,
    /// Queue generations touched, in order.
    pub(crate) queue: Vec<(u32, u32)>,
    /// Markets whose event 16 is sent (0: the defaults).
    pub(crate) params: Vec<u32>,
    pub(crate) opened: bool,
    /// PLANTED (AverageAfterTrade) only: the average waits for the action's own trade.
    pub(crate) late: Option<(u32, u32)>,
    /// Margin, part 2.
    pub(crate) mg: crate::margin::Notes,
    /// Margin, part 3: events 13 and 15 in the order made; the purchases from the pool;
    /// what went to the fee pots.
    pub(crate) covers: Vec<crate::cover::CoverEvent>,
    pub(crate) cover_legs: Vec<PoolLeg>,
    pub(crate) cover_pots: [u64; 2],
    pub(crate) cover_market: u32,
    /// (For the planted fault `CvAfterAction` only.)
    pub(crate) covering: bool,
    /// What the pool's row could not pay the PAID row at once (`More::paid_short`).
    pub(crate) paid_short: u64,
    /// How many positions the action has handed over for by collection (`Run::collect`,
    /// and `Run::collected` for its own payment).
    pub(crate) swept: u32,
    /// On the copy an effect is tried on: the row its transfer found short
    /// (`Run::short`).
    pub(crate) short: Option<crate::cover::Short>,
    /// `More::cover_steps`, `More::handed`.
    pub(crate) cover_steps: Vec<crate::cover::StepCover>,
    pub(crate) handed: Vec<(u32, String, crate::margin::Now)>,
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
            Action::Take { market, .. } | Action::EnterPool { market, .. } => {
                if !known(self, market) {
                    return None;
                }
                self.clock_step(*market).err().map(Err)
            }
            Action::PlaceLimit(o) => {
                if !known(self, &o.market) {
                    return None;
                }
                self.clock_step(o.market).err().map(Err)
            }
            // (Rule 4c's entry makes its own clock step, after its first three
            // refusals: `enter_first2`.)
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

    /// Rule 4c under stage 2: what an entry in proportion does BEFORE its
    /// figure is read: the market's clock step (C1), whose slice of the exit
    /// queue moves the pool the figure is read from.
    pub(crate) fn enter_first2(&mut self, mk: u32) -> R<()> {
        if !self.m.markets.contains_key(&mk) || !self.m.s2.markets.contains_key(&mk) {
            return Ok(());
        }
        self.clock_step(mk)
    }

    /// After stage 1's effects of an action.
    pub(crate) fn after2(&mut self, action: &Action, answer: &Answer) -> R<()> {
        match (action, answer) {
            (Action::CreateMarket { .. }, Answer::Number(id)) => {
                // Rule 3 (changed): the defaults, the clock.
                let (x, y) = (self.m.markets[id].x, self.m.markets[id].y);
                let mut dev = clock::Deviation::at(x, y, self.time);
                if self.f().has(Fault::FirstSampleFromNothing) {
                    // PLANTED: the running sum starts at nothing whenever the market is made.
                    dev.sum = 0;
                }
                let m2 = Market2 {
                    params: self.m.s2.defaults,
                    time: self.time,
                    slow: clock::slow_at(x, y),
                    dev,
                    exit_due: [0, 0],
                    queue: Queue::default(),
                };
                self.m.s2.markets.insert(*id, m2);
                self.x2.params.push(*id);
                self.x2.clock.push(*id);
                self.debt_rows(*id);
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
            (Action::Take { .. }, Answer::Take(_)) => {
                self.x2.take = Some(TakeMore {
                    stopped: self.x2.stopped,
                    surcharge: self.x2.surcharge,
                });
            }
            _ => {}
        }
        if let Some((mk, dt)) = self.x2.late.take() {
            // PLANTED (AverageAfterTrade): the average is fed the price the action left.
            let (x, y) = (self.m.markets[&mk].x, self.m.markets[&mk].y);
            let m2 = self.m.s2.markets.get_mut(&mk).expect("market");
            m2.slow = clock::slow_after(m2.slow, x, y, m2.params.slow_window, dt);
        }
        Ok(())
    }

    /// Part 1 (d), the grid: whether an order may be placed at `g` in market `mk` now.
    pub(crate) fn on_grid2(&self, mk: u32, g: crate::math::Price) -> bool {
        let Some(m2) = self.m.s2.markets.get(&mk) else {
            return true;
        };
        if !self.is_open(bit::BAND) {
            return true;
        }
        let f = self.f();
        // PLANTED (GridFromPool): the distance measured from the pool's own price.
        let slow = if f.has(Fault::GridFromPool) {
            let m = &self.m.markets[&mk];
            clock::slow_at(m.x, m.y)
        } else {
            m2.slow
        };
        let mut bits = clock::grid_bits(g, slow);
        // PLANTED (GridOneBitMore): one bit more than the distance allows.
        if f.has(Fault::GridOneBitMore) {
            bits += 1;
        }
        // PLANTED (GridNearToo): near the average too, the last bit may not be used.
        if f.has(Fault::GridNearToo) {
            bits = bits.min(clock::GRID_BITS - 1);
        }
        clock::on_grid(g, bits)
    }

    /// 9b: what bounds a pool leg of market `mk` whose pool stands at `(x, y)`.
    pub(crate) fn band2(&self, mk: u32, x: u64, y: u64) -> Band {
        let Some(m2) = self.m.s2.markets.get(&mk) else {
            return Band::NONE;
        };
        let f = self.f();
        if !self.is_open(bit::BAND) || m2.params.speed_ppm == 0 {
            return Band::NONE;
        }
        // PLANTED (RefFromPool): measured from the pool's own price, not the average.
        let slow = if f.has(Fault::RefFromPool) {
            clock::slow_at(x, y)
        } else {
            m2.slow
        };
        // PLANTED (BandTwice): twice as far as the market's parameters say.
        let speed = if f.has(Fault::BandTwice) {
            m2.params.speed_ppm.saturating_mul(2)
        } else {
            m2.params.speed_ppm
        };
        Band {
            stop: Some(clock::stops(self.book(mk).2, slow, speed)),
        }
    }

    /// Margin, part 3, NO CHASE: the bands a trade of this action pays where it hands the
    /// pool base (`base_in`) or quote while a cover's row of that token stands. They are
    /// laid out ONCE, from the pool's reserve as the trade begins (the tested `route_dir`
    /// takes its schedule once, r4.rs:306-325 through `r4_schedule`). None: no row stands,
    /// or the pool is at the standing price already.
    pub(crate) fn chase2(&self, mk: u32, base_in: bool, fee_ppm: u32) -> Option<clock::Schedule> {
        let d = if base_in { 0 } else { 1 };
        let standing = self.chase_now(mk, d)?;
        let (x, y, k) = self.book(mk);
        let reserve = if base_in { x } else { y };
        let f = self.f();
        // PLANTED (ChaseCapOff): a band pays whatever it comes to.
        let cap = if f.has(Fault::ChaseCapOff) {
            u64::MAX
        } else {
            clock::CHASE_CAP_PPM
        };
        let mut chase = clock::chase_schedule(k, standing, reserve, (fee_ppm, cap), base_in)?;
        if f.has(Fault::ChaseBandOffByOne) {
            // PLANTED: each band begins where the next one should.
            for i in 1..chase.bands.len() - 1 {
                chase.bands[i].0 = chase.bands[i + 1].0;
            }
        }
        Some(chase)
    }

    /// The bands of a pool leg: the surcharge's (part 1), and with no chase bands laid out
    /// for this trade ([`Self::chase2`]) the greater of the two at every reserve (the tested
    /// `r4_schedule`, r4.rs:350-352).
    pub(crate) fn schedule2(
        &self,
        mk: u32,
        base_in: bool,
        fee_ppm: u32,
        chase: &Option<clock::Schedule>,
    ) -> clock::Schedule {
        let sc = self.surcharge2(mk, base_in, fee_ppm);
        match chase {
            None => sc,
            // PLANTED (ChaseDropsSurcharge): the no chase bands alone.
            Some(chase) if self.f().has(Fault::ChaseDropsSurcharge) => clock::Schedule {
                bands: chase.bands.clone(),
                stop: sc.stop,
            },
            Some(chase) => sc.max_with(chase),
        }
    }

    /// The surcharge's own bands (part 1) for a pool leg of market `mk` that hands the pool
    /// base (`base_in`) or quote: the fee alone, `fee_ppm`, while the protections are closed.
    /// (The stop is [`Self::band2`]'s.)
    fn surcharge2(&self, mk: u32, base_in: bool, fee_ppm: u32) -> clock::Schedule {
        let (Some(m2), true) = (self.m.s2.markets.get(&mk), self.is_open(bit::BAND)) else {
            return clock::Schedule::flat(fee_ppm);
        };
        let f = self.f();
        let m = &self.m.markets[&mk];
        // PLANTED (BandsFromPool): measured from the pool's own price, not the average.
        let slow = if f.has(Fault::BandsFromPool) {
            clock::slow_at(m.x, m.y)
        } else {
            m2.slow
        };
        // PLANTED (CapOnSurchargeAlone): the cap bounds the surcharge, not fee and surcharge.
        let cap = if f.has(Fault::CapOnSurchargeAlone) {
            m2.params.surcharge_cap_ppm.saturating_add(fee_ppm)
        } else {
            m2.params.surcharge_cap_ppm
        };
        let one = m2.dev.one(m2.params.deviation_floor_ppm);
        let (k, fees) = (self.book(mk).2, (fee_ppm, cap, 0));
        // No band pays less than the market's fee (`clock::rate`).
        // PLANTED (FeeFloorOff): the tested figure alone, fee and surcharge held to the cap.
        // PLANTED (FeeFloorAtCap): the least is the cap, also where the fee is under it.
        let mut sc = if f.has(Fault::FeeFloorOff) {
            clock::schedule_over(k, slow, one, fees, base_in, 0)
        } else if f.has(Fault::FeeFloorAtCap) {
            clock::schedule_over(k, slow, one, fees, base_in, cap as u64)
        } else {
            clock::schedule(k, slow, one, fees, base_in)
        };
        if f.has(Fault::BandRateOfBandBefore) {
            // PLANTED: every band pays the rate of the band before it.
            for i in (1..sc.bands.len()).rev() {
                sc.bands[i].1 = sc.bands[i - 1].1;
            }
        }
        sc
    }

    /// A pool leg was made.
    pub(crate) fn leg2(&mut self, mk: u32, buy: bool, x: u64, y: u64) {
        let m = &self.m.markets[&mk];
        self.x2.pool_legs.push(PoolLeg {
            market: mk,
            buy,
            k: m.k,
            before: (x, y),
            after: (m.x, m.y),
        });
    }

    /// Why the legs ended with base left (rule 9's `stopped`).
    pub(crate) fn stopped2(&mut self, l: &Legs) {
        self.x2.surcharge = l.surcharge;
        self.x2.stopped = if l.left == 0 {
            0
        } else if l.capped {
            // PLANTED (LevelLimitNotSaid): a take the level limit ended says nothing.
            !self.f().has(Fault::LevelLimitNotSaid) as u8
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
        let Some(m2) = self.m.s2.markets.get_mut(&mk) else {
            return Ok(());
        };
        // C1: ONCE per market and block time. A second action in the same instant makes no
        // clock step (rule 4b rests on it: a read after a poke in the same transaction is
        // exact for the entry that follows).
        // PLANTED (ClockTwice): it is made again, as if an hour had passed.
        let again = f.has(Fault::ClockTwice) && now == m2.time;
        if now <= m2.time && !again {
            return Ok(());
        }
        // The average is a logarithm of the two reserves: of an emptied reserve there is
        // none, and the step is refused as arithmetic that does not hold is. No play of the
        // rules empties one (stage 1 keeps an atom of each); a build with a fault planted in
        // stage 1 does (MinPoolIgnored), and the model refuses there, it does not stop.
        if x == 0 || y == 0 {
            return no("overflow");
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
        // The deviation's figures, from the same price over the same gap.
        // PLANTED (DeviationNotStepped): they stay as they were.
        if !f.has(Fault::DeviationNotStepped) {
            m2.dev = m2.dev.after(x, y, now.saturating_sub(dt), now);
        }
        m2.time = now;
        self.x2.clock.push(mk);
        // Margin, part 2: interest up to now and the rate's periods, before the slice.
        // Part 3: a step that interest brought to its line inside the gap is covered at
        // that moment; then the steps past their line at the new average are covered,
        // before the slice (C5).
        self.margin_clock(mk)?;
        if self.is_open(crate::margin::BIT) {
            self.covers(mk, crate::cover::CLOCK, &|run: &mut Run| {
                run.slice(mk, None).map(|_| ())
            })?;
        } else {
            self.slice(mk, None)?;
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
        let Some(m2) = self.m.s2.markets.get_mut(&mk) else {
            return Ok(0);
        };
        let live = m2.queue.live();
        if live.is_empty() {
            return Ok(0);
        }
        let waiting = m2.queue.waiting();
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
        // THE CUT: a slice leaves both reserves at stage 1's least, one atom of each. What
        // it cannot take waits in the queue; it is not lost.
        // PLANTED (SliceIgnoresFloor): down to nothing.
        if !f.has(Fault::SliceIgnoresFloor) {
            n = largest(n, |n| {
                m.x - part(m.x, n, m.t) >= MIN_RESERVE && m.y - part(m.y, n, m.t) >= MIN_RESERVE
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
        let surcharge = [m.sx, m.sy];
        // `X`, `FX`, `Y`, `FY`, `SX`, `SY` that leave the pool's figures, and the shares.
        let (mut out, mut retired, mut legs) = ([0u64; 6], 0u64, vec![]);
        for (i, (g, qr)) in live.iter().enumerate() {
            let k = parts[i];
            if k == 0 {
                continue;
            }
            // The surcharge pot's part with the fee pot's, each rounded by itself.
            let outs = [
                (part(m.x, k, m.t), part(m.fx, k, m.t), part(m.sx, k, m.t)),
                (part(m.y, k, m.t), part(m.fy, k, m.t), part(m.sy, k, m.t)),
            ];
            let gen = m2.queue.gens.get_mut(g).expect("generation");
            // What the slice states in `qacc`, and what it carries.
            let mut next = [(W::ZERO, W::ZERO); 2];
            let mut pays = [0u64; 2];
            let mut fits = true;
            for t in 0..2 {
                let Some(pay) = outs[t]
                    .0
                    .checked_add(outs[t].1)
                    .and_then(|p| p.checked_add(outs[t].2))
                else {
                    fits = false;
                    continue;
                };
                pays[t] = pay;
                fits &= gen.due[t].checked_add(pay).is_some()
                    && m2.exit_due[t].checked_add(pay).is_some();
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
                m2.exit_due[t] += pays[t];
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
                surcharge,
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
                out[4] + outs[0].2,
                out[5] + outs[1].2,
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
            m.sx -= out[4];
            m.sy -= out[5];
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
                    m2.exit_due[t] -= pays[t];
                    e.taken[t] = e.taken[t] + pays[t] - e.owed[t];
                    e.owed[t] = 0;
                }
            }
        }
        Ok(retired)
    }

    // ----- the actions ------------------------------------------------------

    fn act2(&mut self, a: &Action2) -> R<Answer> {
        match a {
            Action2::ClaimExit { market } => self.claim_exit(*market, false).map(|_| Answer::None),
            Action2::CancelExit { market } => self.claim_exit(*market, true).map(|_| Answer::None),
            Action2::Poke { market } => {
                // Rule 19: C1 and nothing else.
                if !self.m.markets.contains_key(market) {
                    return no("no market");
                }
                self.clock_step(*market)?;
                Ok(Answer::None)
            }
            Action2::SetOpen { bits } => self.set_open(*bits).map(|_| Answer::None),
            Action2::SetParams { market, params } => {
                self.set_params(*market, *params).map(|_| Answer::None)
            }
        }
    }

    // Rule 18.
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
        let stays = e.g != 0 && e.g == q.qg && newest(q).is_some_and(|gen| takes(&gen, shares));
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
            Some(gen) if takes(&gen, brings) => q.qg,
            _ => {
                // A new generation; never more than `exit_generations_max` with shares waiting.
                let live = q.live().len();
                if live as u32 >= most && !f.has(Fault::ExitBusyIgnored) {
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
            m2.exit_due[t] -= gen.due[t];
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
        // The figures.
        let gen = q.gens.get_mut(&e.g).expect("its generation");
        for t in 0..2 {
            // Nobody is paid more than slices put aside for the generation.
            gen.due[t] = gen.due[t].checked_sub(pays[t]).ok_or("fault: exit")?;
            m2.exit_due[t] = m2.exit_due[t].checked_sub(pays[t]).ok_or("fault: exit")?;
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
        // BAND, QUEUE and MARGIN are never cleared once set.
        if s.open & bit::KEPT & !bits != 0 && !f.has(Fault::KeptBitCleared) {
            return no("missing part");
        }
        // Margin needs the clock's protections (T's margin was tested with them).
        // PLANTED (MgOpensWithoutBand): it opens alone.
        if bits & bit::MARGIN != 0 && bits & bit::BAND == 0 && !f.has(Fault::MgOpensWithoutBand) {
            return no("missing part");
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
        // PLANTED (CaMostAnyNumber): `collectMost` is not looked at.
        let mut asked = params;
        if f.has(Fault::CaMostAnyNumber) {
            asked.cover.collect_most = 0;
        }
        // PLANTED (MgStepsNoTop): `stepsMax` has no top, as before 25 Dec.
        if f.has(Fault::MgStepsNoTop) {
            asked.pos.steps_max = asked.pos.steps_max.min(crate::margin::STEPS_MOST);
        }
        if !asked.valid() {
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
            let m2 = self.m.s2.markets.get_mut(&mk).expect("market");
            // The fraction of a share the queue carries is counted in the OLD
            // `exit_day`: under a shorter one it would be worth many shares
            // (I12). It is dropped when `exit_day` changes (A2 2026-12-18).
            if m2.params.exit_day != params.exit_day && !f.has(Fault::CarryKeptAcrossParams) {
                m2.queue.qcarry = 0;
            }
            m2.params = params;
            // PLANTED (MgRateParamsPull): a rate over the new ceiling is
            // brought down to it at once.
            if f.has(Fault::MgRateParamsPull) {
                let ceiling = crate::margin::per_year(params.pos.rate_ceiling_ppm);
                for ((market, _), d) in self.m.s2.margin.debts.iter_mut() {
                    if *market == mk {
                        d.rate = d.rate.min(ceiling);
                    }
                }
            }
        }
        self.x2.params.push(mk);
        Ok(())
    }

    // ----- the events ---------------------------------------------------------

    /// What stage 2 adds to the outcome: events 16, 8, 12, 14, 17 in the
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
                events.push(Event2::ClockChanged {
                    market: *mk,
                    slow: m2.slow,
                    time: m2.time,
                    variance: m2.dev.variance,
                    sample: m2.dev.sample,
                    sum: m2.dev.sum,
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
        // 11 (margin, part 2); 13 and 15 (part 3) in the order made; then 10, for each
        // covered account in the order of its first 15, then for the sender.
        let mut accounts: Vec<String> = vec![];
        for e in &self.x2.covers {
            if let crate::cover::CoverEvent::Covered { account, .. } = e {
                if !accounts.contains(account) {
                    accounts.push(account.clone());
                }
            }
        }
        if !accounts.contains(&self.sender) {
            accounts.push(self.sender.clone());
        }
        let (debts, positions) = crate::margin::events(before, &self.m, &accounts);
        // 7 (part 3, no chase): each chase row a cover of this action wrote, whole.
        for ((market, token), row) in &self.m.s2.margin.chases {
            // PLANTED (ChaseEventNotSent): it is not said.
            if before.s2.margin.chases.get(&(*market, *token)) != Some(row)
                && !f.has(Fault::ChaseEventNotSent)
            {
                events.push(Event2::Cover(crate::cover::CoverEvent::ChaseChanged {
                    market: *market,
                    token: *token,
                    top: row.top,
                    low: row.low,
                    since: row.since,
                }));
            }
        }
        events.extend(debts.into_iter().map(Event2::Margin));
        events.extend(self.x2.covers.iter().cloned().map(Event2::Cover));
        events.extend(positions.into_iter().map(Event2::Margin));
        let covers = self.x2.covers.iter().filter(|e| e.number() == 13).count() as u32;
        // 14.
        let mut keys: Vec<&(String, u32)> = was
            .exits
            .keys()
            .chain(is.exits.keys())
            .filter(|k| was.exits.get(*k) != is.exits.get(*k))
            .collect();
        keys.sort();
        keys.dedup();
        // 9: the surcharge pot of every market where it moved.
        // PLANTED (SurchargeEventNotSent): it is not said.
        if !f.has(Fault::SurchargeEventNotSent) {
            for (mk, m) in &self.m.markets {
                let was = before.markets.get(mk).map_or((0, 0), |b| (b.sx, b.sy));
                if (m.sx, m.sy) != was {
                    events.push(Event2::SurchargeChanged {
                        market: *mk,
                        base: m.sx,
                        quote: m.sy,
                    });
                }
            }
        }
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
            });
        }
        More {
            events,
            take: self.x2.take,
            pool_legs: std::mem::take(&mut self.x2.pool_legs),
            slices: std::mem::take(&mut self.x2.slices),
            lent: self.x2.mg.mode.map(|_| self.x2.mg.lent),
            covers: self
                .is_open(crate::margin::BIT)
                .then_some(crate::cover::Covers { covers }),
            cover_legs: std::mem::take(&mut self.x2.cover_legs),
            cover_pots: self.x2.cover_pots,
            cover_market: self.x2.cover_market,
            paid_short: self.x2.paid_short,
            cover_steps: std::mem::take(&mut self.x2.cover_steps),
            handed: std::mem::take(&mut self.x2.handed),
        }
    }
}
