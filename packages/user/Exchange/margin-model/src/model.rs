//! The model: one market, exact integers, no floats.
//!
//! Tokens are indexed BASE = 0 and QUOTE = 1. A debt side is named by the
//! token owed: side QUOTE is the longs (base collateral, quote debt), side
//! BASE the shorts. `book[h]` holds the resting orders whose funds are token
//! `h`: `book[QUOTE]` the bids, `book[BASE]` the asks. So the orders that lend
//! to side `d`, and its band, are in `book[d]`.
//!
//! Amounts are atoms in u64 (at most 2^40 - 1, as the contract). Debt,
//! interest claims and every named remainder are kept in atoms * 2^32
//! ("fp"), so a one-second interest credit does not floor to zero.

use crate::dirfee::*;
use crate::params::*;
use crate::wide::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

mod r4;
pub use r4::*;

pub const BASE: usize = 0;
pub const QUOTE: usize = 1;
pub const MAX: u64 = (1 << 40) - 1;
pub const FP: u32 = 32;
/// Debt shares minted per atom borrowed while the pool's price is 1.
pub const SHARE_UNIT: u128 = 1 << 16;
/// A tick's price is an integer over 2^48.
pub const PRICE_ONE: u128 = 1 << 48;
pub type Acct = usize;

pub fn tok(t: usize) -> &'static str {
    if t == BASE {
        "base"
    } else {
        "quote"
    }
}
pub fn ceil_atoms(fp: u128) -> u64 {
    ((fp + ((1 << FP) - 1)) >> FP) as u64
}
fn fp(a: u64) -> u128 {
    (a as u128) << FP
}

/// The tick table. Tick i is base^i as an integer over 2^48, by one fixed
/// recurrence from tick 0 = 2^48: upward p + floor(p*num/den), downward
/// floor(p*den/(den+num)). The table is a function of the base alone.
pub fn tick_table(num: u64, den: u64, ticks: i32) -> Vec<u128> {
    let n = ticks as usize;
    let mut t = vec![0u128; 2 * n + 1];
    t[n] = PRICE_ONE;
    for i in n + 1..=2 * n {
        t[i] = t[i - 1] + t[i - 1] * num as u128 / den as u128;
    }
    for i in (0..n).rev() {
        t[i] = t[i + 1] * den as u128 / (den + num) as u128;
    }
    for i in 1..=2 * n {
        assert!(t[i] > t[i - 1], "ticks strictly increase");
    }
    t
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal(pub &'static str);
type Res = Result<(), Refusal>;
fn no(why: &'static str) -> Res {
    Err(Refusal(why))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Time passes and a new block begins; the next action does the time step.
    NewBlock { dt: u64 },
    /// An action that does nothing itself (it carries the time step).
    Poke { acct: Acct },
    Trade { acct: Acct, sell: usize, amount: u64, min_out: u64 },
    /// `hold` is the token the order holds: QUOTE for a bid, BASE for an ask.
    Post { acct: Acct, hold: usize, tick: i32, amount: u64 },
    Cancel { acct: Acct, hold: usize, tick: i32 },
    /// Borrow `amount` of token `debt`; the account's whole position on that
    /// side then sits at ratio level `level`.
    Borrow { acct: Acct, debt: usize, amount: u64, level: i32 },
    /// Repay a part of the account's debt units (1,000,000 = all).
    Repay { acct: Acct, debt: usize, ppm: u32 },
    /// Move to another ratio level: up adds collateral, down withdraws it.
    SetLevel { acct: Acct, debt: usize, level: i32 },
    AddEquity { acct: Acct, shares: u64 },
    RequestRedeem { acct: Acct, shares: u64 },
    CancelRedeem { acct: Acct },
    TransferShares { acct: Acct, to: Acct, shares: u64 },
    ClaimInterest { acct: Acct, token: usize },
    /// Take what the daily moments and deposits have paid this account's pending shares.
    ClaimRedeemed { acct: Acct },
    /// Rules r4: a resting order that lends (it earns interest and is under the lender lock).
    PostLend { acct: Acct, hold: usize, tick: i32, amount: u64 },
    /// Rules r4: move an order to another price; toward the market always, away only if the lock allows.
    Move { acct: Acct, hold: usize, from: i32, to: i32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchLevel {
    pub tick: i32,
    pub units: u128,
    pub debt: u64,
    pub collateral: u64,
    pub charge: u64,
    pub surplus: u64,
    pub shortfall: u64,
    /// Rules r4: the penalty paid to relay equity on top of `charge`.
    pub penalty: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub cause: &'static str,
    pub side: usize,
    pub levels: Vec<BatchLevel>,
    /// Collateral sold and debt bought: the batch's one price is sold / bought.
    pub sold: u64,
    pub bought: u64,
    pub from_relay: u64,
    pub from_orders: u64,
    pub crossed: u64,
    pub written_off: u64,
    /// What the levels were charged in all, and what the causer paid on top.
    pub charged: u64,
    /// The most that integer rounding alone could leave this batch short.
    pub dust_allowance: u64,
    /// The taker fee on the market part of the cover, in the collateral token; it is inside `sold`.
    pub fee: u64,
    pub displacer: Option<Acct>,
    pub displacer_paid: u64,
    /// Zero for a whole cover; else the part of each level covered, in
    /// parts per million, and where each level's remainder went (from, to).
    pub partial_ppm: u32,
    pub moved: Vec<(i32, i32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Interest { side: usize, charged: u128, to_band: u128, to_equity: u128, residual: u128 },
    /// A level reached the catch-up's trigger `at` seconds into a gap of
    /// `gap` and was liquidated there.
    VirtualLiquidation { side: usize, levels: Vec<i32>, at: u64, gap: u64 },
    Rate { side: usize, old: u128, new: u128, periods: u64, steps: u64 },
    Batch(Batch),
    /// A loss nobody in the level can pay; `bearer` names who carries it.
    Loss { token: usize, amount: u64, side: usize, why: &'static str, bearer: &'static str },
    Redeemed { shares: u64, paid: [u64; 2], fallback: bool },
    /// `stopped`: what the order left unfilled because it stopped at a liquidation level.
    /// `fee` is all the taker paid in fees; `surcharge` the part of it above the base fee.
    Trade { acct: Acct, sell: usize, amount: u64, fee: u64, surcharge: u64, out: u64, relay_in: u64, relay_out: u64, book_in: u64, book_out: u64, stopped: u64 },
    Posted { acct: Acct, hold: usize, tick: i32, amount: u64 },
    Cancelled { acct: Acct, hold: usize, tick: i32, size: u64, refund: u64 },
    Borrowed { acct: Acct, side: usize, amount: u64, level: i32 },
    Repaid { acct: Acct, side: usize, paid: u64 },
    Releveled { acct: Acct, side: usize, from: i32, to: i32 },
    EquityAdded { acct: Acct, shares: u64, paid: [u64; 2] },
    RedeemRequested { acct: Acct, shares: u64, hour: u64 },
    RedeemCancelled { acct: Acct, shares: u64 },
    SharesMoved { acct: Acct, to: Acct, shares: u64 },
    InterestClaimed { acct: Acct, token: usize, amount: u64 },
    /// A daily redemption moment: shares pending before it, the day's
    /// limit, what left, what carries over, and what a limit rule cut.
    RedeemMoment { day: u64, pending: u64, limit: u64, left: u64, carried: u64, cut: u64, paid: [u64; 2] },
    /// A deposit took over pending shares: the redeemers are paid, the reserves do not change.
    Netted { acct: Acct, shares: u64, paid: [u64; 2] },
    RedeemClaimed { acct: Acct, paid: [u64; 2] },
    /// A level covered at the time step because of the debt limit alone.
    LimitCover { side: usize, tick: i32, debt: u64 },
}

/// One account's place in the pending pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub struct QPos {
    pub units: u128,
    pub gen: u64,
    pub ck: [u128; 2],
}
/// The pending pool of note section 16: requests are units of ONE pool,
/// paid through an index, so a daily moment and a deposit's netting touch
/// no account.
///
/// Formats. `shares`: relay shares still pending, u64 (they stay in
/// `eq_total` and in the curve until paid). `units`: u128, minted 2^16 a
/// share into an empty pool and `shares * units / pool shares` (floor)
/// after; a payment lowers the pool's shares and not its units, so units
/// per share only grows. `idx`: proceeds per unit, atoms * 2^96, floor.
/// A generation ends when the pool is paid out whole (its units are then
/// worth proceeds only) or when units per share passes 2^48 (units are
/// then divided by 2^32, floor: an account that has less than 2^-32 of a
/// unit left has less than one share in 65,536 of what it asked).
/// `closed[g]` keeps a finished generation's last index.
///
/// Remainders. A payout floors to the shares that stay. A unit's floor
/// stays in `held`: tokens the contract holds for the pending pool and
/// nobody can claim; named "pending pool remainder", relay equity's.
/// Pending shares no unit stands for any more join the permanent lock.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct RedeemQueue {
    pub shares: u64,
    pub units: u128,
    pub idx: [u128; 2],
    pub gen: u64,
    pub closed: Vec<([u128; 2], bool)>,
    pub acct: Vec<QPos>,
    /// Proceeds paid in and not yet claimed, atoms.
    pub held: [u64; 2],
    /// The last moment run (chain time / `redeem_day`).
    pub day: u64,
    /// Totals, for the reports: shares that left at moments, shares netted by deposits.
    pub left: u64,
    pub netted: u64,
    /// The variant `redeem_fifo` only: the requests in the order they were
    /// made, (account, shares still pending). The units and the index are
    /// not used then; a payout walks this list from its head and pays each
    /// account's wallet.
    pub fifo: Vec<(Acct, u64)>,
    /// Continuous redemption: the part of a share the payouts so far could
    /// not pay, as a numerator over `PPM * redeem_day` (shares * ppm * seconds).
    pub carry: u128,
}
impl std::hash::Hash for RedeemQueue {
    /// As the derived hash was before `fifo` existed, so that the searches
    /// of the older settings visit the same states; the list only when used.
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.shares.hash(h);
        self.units.hash(h);
        self.idx.hash(h);
        self.gen.hash(h);
        self.closed.hash(h);
        self.acct.hash(h);
        self.held.hash(h);
        self.day.hash(h);
        self.left.hash(h);
        self.netted.hash(h);
        if !self.fifo.is_empty() {
            self.fifo.hash(h);
        }
        if self.carry != 0 {
            self.carry.hash(h);
        }
    }
}
pub const RQ_IDX: u128 = 1 << 96;

struct Lv {
    tick: i32,
    units: u128,
    locked: u64,
    members: Vec<(Acct, u128)>,
    debt: u64,
}
#[derive(Default)]
struct Detached {
    sides: [Vec<Lv>; 2],
    want: [u64; 2],
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PriceLevel {
    pub out: u64,
    pub shares: u128,
    pub makers: BTreeMap<Acct, u128>,
    /// Rules r4: the makers whose order here is lendable.
    pub lend: BTreeSet<Acct>,
}
impl std::hash::Hash for PriceLevel {
    /// As the derived hash was before `lend` existed; the set only when used.
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.out.hash(h);
        self.shares.hash(h);
        self.makers.hash(h);
        if !self.lend.is_empty() {
            self.lend.hash(h);
        }
    }
}
impl PriceLevel {
    pub fn size_of(&self, shares: u128) -> u64 {
        muldiv(self.out as u128, shares, self.shares) as u64
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct RatioLevel {
    pub units: u128,
    pub locked: u64,
    pub members: BTreeSet<Acct>,
    /// Rules r4: the exact collateral per unit a minimum cover left the
    /// level at (same scale as a tick's price). 0: the grid's ratio.
    pub ratio: u128,
}
impl std::hash::Hash for RatioLevel {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.units.hash(h);
        self.locked.hash(h);
        self.members.hash(h);
        if self.ratio != 0 {
            self.ratio.hash(h);
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pos {
    pub level: i32,
    pub units: u128,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Debt {
    /// Total debt, interest included, fp.
    pub sd: u128,
    pub shares: u128,
    /// Per second, scale 2^64.
    pub rate: u128,
    pub rate_time: u64,
    pub levels: BTreeMap<i32, RatioLevel>,
    pub pos: Vec<Option<Pos>>,
    // running totals, fp
    pub cum_charged: u128,
    pub cum_band: u128,
    pub cum_equity: u128,
    pub cum_residual: u128,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Market {
    pub p: Params,
    pub table: Arc<Vec<u128>>,
    /// The ratio levels' grid: always geometric. The price table too, unless the grid is sig-bits.
    pub rtable: Arc<Vec<u128>>,
    /// Price ticks run from -pticks to +pticks.
    pub pticks: i32,
    /// Rules r4: the no-chase price per token a reversal sells.
    pub nc: [Option<NoChase>; 2],
    /// Rules r4: penalties paid by the covered; relay equity's, outside the curve, fp.
    pub penalty: [u128; 2],
    /// Rules r4: log2 price times seconds since the last volatility sample.
    pub vol_acc: i128,
    pub names: Vec<String>,
    pub now: u64,
    pub block: u64,
    pub last_step: u64,
    pub step_due: bool,
    /// The curve: reserves and the stored constant.
    pub res: [u64; 2],
    pub k: u128,
    pub eq_total: u64,
    pub eq: Vec<u64>,
    pub eq_locked: u64,
    /// Shares under notice, by the hour they take effect.
    pub pending: BTreeMap<u64, BTreeMap<Acct, u64>>,
    /// The pending pool of the daily rule. Under it `pending` holds only
    /// the requests a cutoff makes wait, by the first moment they take part in.
    pub rq: RedeemQueue,
    pub wallet: Vec<[u64; 2]>,
    /// Tokens the contract holds. Signed so that a shortage is seen by the
    /// property test instead of hidden by a refusal.
    pub cash: [i128; 2],
    pub supply: [u64; 2],
    pub book: [BTreeMap<i32, PriceLevel>; 2],
    pub debt: [Debt; 2],
    /// Unpaid interest per account and token, fp.
    pub claims: Vec<[u128; 2]>,
    pub claims_paid: [u128; 2],
    // Named accounts, fp, per token.
    /// Every rounding remainder of debt and interest.
    pub residual: [u128; 2],
    /// Relay equity's interest, kept outside the curve.
    pub equity_interest: [u128; 2],
    /// What a fill's proceeds leave over when shared among makers.
    pub fill_dust: [u128; 2],
    /// What a level's surplus leaves over when shared among members.
    pub surplus_dust: [u128; 2],
    /// Shortfalls and written-off debt, carried by relay equity.
    pub loss: [u128; 2],
    /// The part of `loss` that is integer rounding of batches (within each
    /// batch's dust allowance).
    pub dust_lost: [u128; 2],
    /// Taker fees: relay equity's, kept outside the curve.
    pub fees: [u128; 2],
    /// The directional fee's surcharge: what the relay's part of trades
    /// paid above the base fee. Relay equity's, kept outside the curve.
    pub surcharge: [u128; 2],
    /// The averages of the directional fee (all zero while it is off).
    pub avg: Averages,
    /// Scratch while one trade is routed: its fees so far (base part,
    /// surcharge). Zero between actions.
    pub tf: [u64; 2],
    /// Fuel paid, quote atoms: outside the market, counted in conservation.
    pub fuel_sink: u64,
    /// Set only while a trade's covers are charged the spot of the trade's start.
    pub charge_spot: Option<[u64; 2]>,
    pub events: Vec<Event>,
}

impl Market {
    pub fn genesis(p: Params, names: &[&str], wallets: &[[u64; 2]], lp: Acct, x: u64, y: u64) -> Market {
        let n = names.len();
        let rtable = Arc::new(tick_table(p.tick_num, p.tick_den, p.ticks));
        let (table, pticks) = if p.grid == Grid::SigBits { (Arc::new(sig_table(p.grid_n, p.grid_octaves)), p.grid_octaves << (p.grid_n - 1)) } else { (rtable.clone(), p.ticks) };
        let debt = Debt {
            sd: 0,
            shares: 0,
            rate: p.rate_initial,
            rate_time: 0,
            levels: BTreeMap::new(),
            pos: vec![None; n],
            cum_charged: 0,
            cum_band: 0,
            cum_equity: 0,
            cum_residual: 0,
        };
        let mut m = Market {
            table,
            rtable,
            pticks,
            nc: [None, None],
            penalty: [0, 0],
            vol_acc: 0,
            names: names.iter().map(|s| s.to_string()).collect(),
            now: 0,
            block: 0,
            last_step: 0,
            step_due: false,
            res: [x, y],
            k: x as u128 * y as u128,
            eq_total: x,
            eq: vec![0; n],
            eq_locked: p.min_equity_lock,
            pending: BTreeMap::new(),
            rq: RedeemQueue { acct: vec![QPos::default(); n], ..RedeemQueue::default() },
            wallet: wallets.to_vec(),
            cash: [x as i128, y as i128],
            supply: [0, 0],
            book: [BTreeMap::new(), BTreeMap::new()],
            debt: [debt.clone(), debt],
            claims: vec![[0, 0]; n],
            claims_paid: [0, 0],
            residual: [0, 0],
            equity_interest: [0, 0],
            fill_dust: [0, 0],
            surplus_dust: [0, 0],
            loss: [0, 0],
            dust_lost: [0, 0],
            fees: [0, 0],
            surcharge: [0, 0],
            avg: Averages::default(),
            tf: [0, 0],
            fuel_sink: 0,
            charge_spot: None,
            events: vec![],
            p,
        };
        assert!(x > m.eq_locked && x <= MAX && y <= MAX && x > 0 && y > 0);
        assert!(m.wallet[lp][0] >= x && m.wallet[lp][1] >= y);
        m.eq[lp] = x - m.eq_locked;
        if m.p.uses_averages() {
            let l = m.lq();
            m.avg = Averages { on: true, slow: l << 16, fast: l << 16, reference: l << 16, var: 0, last: l };
        }
        for t in 0..2 {
            m.supply[t] = m.wallet.iter().map(|w| w[t]).sum();
        }
        m.wallet[lp][0] -= x;
        m.wallet[lp][1] -= y;
        m
    }

    /// A key of the whole state (events, names and parameters aside), for
    /// the exhaustive search's deduplication. 128 bits from two hashes.
    pub fn state_key(&self) -> u128 {
        use std::hash::{Hash, Hasher};
        let mut out = 0u128;
        for salt in [0x51u64, 0xA7] {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            salt.hash(&mut h);
            (self.now, self.last_step, self.step_due, self.res, self.k, self.eq_total, &self.eq, &self.pending, &self.rq).hash(&mut h);
            (&self.wallet, self.cash, &self.book, &self.debt, &self.claims, self.claims_paid).hash(&mut h);
            (self.residual, self.equity_interest, self.fill_dust, self.surplus_dust, self.loss, self.dust_lost, self.fees, self.surcharge, self.avg, self.fuel_sink).hash(&mut h);
            if self.r4() {
                (self.nc, self.penalty, self.vol_acc).hash(&mut h);
            }
            out = (out << 64) | h.finish() as u128;
        }
        out
    }

    // ---------------------------------------------------------------- grid

    pub fn price(&self, tick: i32) -> u128 {
        self.table[(tick + self.pticks) as usize]
    }
    /// The grid ratio of a ratio level.
    pub fn rprice(&self, level: i32) -> u128 {
        self.rtable[(level + self.p.ticks) as usize]
    }
    pub fn tick_ok(&self, tick: i32) -> bool {
        tick >= -self.pticks && tick <= self.pticks
    }
    /// What an order level holding token `o` gives for `inp` of the other token (floor).
    pub fn lvl_out(&self, o: usize, tick: i32, inp: u64) -> u64 {
        let p = self.price(tick);
        (if o == QUOTE { muldiv(inp as u128, p, PRICE_ONE) } else { muldiv(inp as u128, PRICE_ONE, p) }) as u64
    }
    /// What must be paid to take exactly `out` from such a level (ceiling).
    pub fn lvl_in(&self, o: usize, tick: i32, out: u64) -> u64 {
        let p = self.price(tick);
        (if o == QUOTE { muldiv_ceil(out as u128, PRICE_ONE, p) } else { muldiv_ceil(out as u128, p, PRICE_ONE) }) as u64
    }
    /// The relay's reserve of token `o` below which its marginal price is
    /// worse than the level's.
    fn v_lim(&self, o: usize, tick: i32) -> u64 {
        let p = self.price(tick);
        let v = if o == QUOTE { muldiv(self.k, p, PRICE_ONE) } else { muldiv(self.k, PRICE_ONE, p) };
        (isqrt(v) + 1) as u64
    }
    fn best(&self, o: usize) -> Option<i32> {
        if o == QUOTE {
            self.book[o].keys().next_back().copied()
        } else {
            self.book[o].keys().next().copied()
        }
    }
    /// Collateral locked for `units` at ratio level `level` (ceiling).
    pub fn locked_for(&self, units: u128, level: i32) -> u64 {
        muldiv_ceil(units, self.rprice(level), 1 << 64) as u64
    }

    // ---------------------------------------------------------------- bounds

    /// Whether an order level at `tick` in `book[d]` is inside side `d`'s band.
    pub fn in_band(&self, d: usize, tick: i32) -> bool {
        let db = &self.debt[d];
        if db.shares == 0 {
            return false;
        }
        let pt = self.price(tick);
        match self.p.band_edge {
            BandEdge::RMin => {
                let pj = self.rprice(*db.levels.keys().next().unwrap());
                let r = db.shares * pj; // ratio = r / (sd * 2^32)
                let f = self.fee_factor();
                if d == QUOTE {
                    // bid asks 2^48/pt base per quote (and the fee) <= ratio
                    mul(db.sd * f, 1 << 80) <= mul(r, pt * PPM)
                } else {
                    // ask asks pt/2^48 quote per base (and the fee) <= ratio
                    mul(pt * f, db.sd) <= mul(r, PPM << 16)
                }
            }
            BandEdge::RelayCover => {
                let z = self.res[d] as i128 - ceil_atoms(db.sd) as i128;
                if z <= 0 {
                    return true;
                }
                let z2 = (z as u128) * (z as u128);
                if d == QUOTE {
                    mul(z2, PRICE_ONE) <= mul(self.k, pt)
                } else {
                    mul(pt, z2) <= mul(self.k, PRICE_ONE)
                }
            }
        }
    }
    /// The band of side `d`: its total and each maker's part.
    pub fn band(&self, d: usize) -> (u64, BTreeMap<Acct, u64>) {
        let mut total = 0;
        let mut by = BTreeMap::new();
        if self.debt[d].shares == 0 {
            return (0, by);
        }
        for (t, lvl) in &self.book[d] {
            if self.in_band(d, *t) {
                total += lvl.out;
                for (m, s) in &lvl.makers {
                    *by.entry(*m).or_insert(0) += lvl.size_of(*s);
                }
            }
        }
        (total, by)
    }
    /// ratio(level) * z^2 >= K, in the key-and-G form, for z > 0.
    fn bound(&self, d: usize, level: i32, z: i128) -> bool {
        self.bound_ratio(d, self.ratio_of(d, level), z)
    }
    fn bound_ratio(&self, d: usize, ratio: u128, z: i128) -> bool {
        if z <= 0 {
            return false;
        }
        let db = &self.debt[d];
        let z2 = (z as u128) * (z as u128);
        mul(db.shares * ratio, z2 * PPM) >= mul(self.k * self.fee_factor(), db.sd << FP)
    }
    /// 1 + fee in parts per million where the bounds allow for the fee, else 1.
    /// Rules r4: the penalty and the maintenance margin too.
    pub fn fee_factor(&self) -> u128 {
        PPM + if self.p.fee_in_bounds { self.p.taker_fee_ppm as u128 } else { 0 } + if self.r4() { (self.p.penalty_ppm + self.p.maint_margin_ppm) as u128 } else { 0 }
    }
    /// The creation bound: against the relay alone, sign condition first.
    pub fn creation_ok(&self, d: usize, level: i32) -> bool {
        let z = self.res[d] as i128 - ceil_atoms(self.debt[d].sd) as i128;
        self.bound(d, level, z)
    }
    /// The ratio levels of side `d` below the maintenance bound: relay plus
    /// band, less the level's own members' orders, sign condition first.
    pub fn failing_levels(&self, d: usize, relay_only: bool) -> Vec<i32> {
        if self.r4() {
            return self.r4_failing_levels(d);
        }
        let db = &self.debt[d];
        if db.shares == 0 {
            return vec![];
        }
        let (b, by) = if relay_only { (0, BTreeMap::new()) } else { self.band(d) };
        let base = self.res[d] as i128 + b as i128 - ceil_atoms(db.sd) as i128;
        let mut bad = vec![];
        for (j, lvl) in &db.levels {
            let own: u64 = lvl.members.iter().map(|m| by.get(m).copied().unwrap_or(0)).sum();
            if !self.bound(d, *j, base - own as i128) {
                bad.push(*j);
            }
        }
        bad
    }
    /// What the planner adds to the batch next: nothing when all is well.
    fn failing(&self, relay_only: bool) -> Vec<(usize, i32)> {
        self.failing_with(relay_only, self.p.limit_cover && self.p.limit_trade_displaces)
    }
    fn failing_with(&self, relay_only: bool, with_limit: bool) -> Vec<(usize, i32)> {
        let pick = |d: usize| -> Vec<(usize, i32)> {
            let mut f = self.failing_levels(d, relay_only);
            if with_limit {
                for j in self.limit_failing(d) {
                    if !f.contains(&j) {
                        f.push(j);
                    }
                }
                f.sort();
            }
            match self.p.plan_search {
                PlanSearch::All => f.into_iter().map(|t| (d, t)).collect(),
                PlanSearch::WorstFirst => f.first().map(|t| (d, *t)).into_iter().collect(),
                PlanSearch::BestFirst => f.last().map(|t| (d, *t)).into_iter().collect(),
            }
        };
        let (q, b): (Vec<(usize, i32)>, Vec<(usize, i32)>) = (pick(QUOTE), pick(BASE));
        match self.p.side_rule {
            SideRule::Crossed => q.into_iter().chain(b).collect(),
            SideRule::QuoteFirst => if q.is_empty() { b } else { q },
            SideRule::BaseFirst => if b.is_empty() { q } else { b },
        }
    }
    pub fn maintenance_ok(&self) -> bool {
        self.failing_levels(QUOTE, false).is_empty() && self.failing_levels(BASE, false).is_empty()
    }

    /// The greatest tick whose price is at or below the relay's spot price.
    pub fn spot_tick(&self) -> i32 {
        let (x, y) = (self.res[BASE] as u128, self.res[QUOTE] as u128);
        let (mut lo, mut hi) = (-self.pticks, self.pticks);
        while lo < hi {
            let mid = (lo + hi + 1).div_euclid(2);
            if mul(self.price(mid), x) <= mul(y, PRICE_ONE) {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    }
    /// The lowest ratio level on the grid that meets the creation bound of
    /// side `d` now (for a first borrower: as if the pool's price were 1).
    pub fn min_creation_level(&self, d: usize) -> Option<i32> {
        let st = self.p.ratio_stride;
        let ok = |i: i32| {
            let level = i * st;
            if self.debt[d].shares > 0 {
                self.creation_ok(d, level)
            } else {
                let z = self.res[d] as u128;
                mul(self.rprice(level), z * z * PPM) >= mul(self.k * if self.r4() { self.fee_factor() } else { PPM }, PRICE_ONE)
            }
        };
        let (mut lo, mut hi) = (-(self.p.ticks / st), self.p.ticks / st);
        if !ok(hi) {
            return None;
        }
        while lo < hi {
            let mid = (lo + hi).div_euclid(2);
            if ok(mid) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        Some(lo * st)
    }
    /// For the property test: cover every level of both sides as one batch
    /// at its one price, as the time step would.
    pub fn force_cover_all(&mut self) {
        self.events.clear();
        let sets = [self.debt[0].levels.keys().copied().collect(), self.debt[1].levels.keys().copied().collect()];
        self.cover(&sets, "test", None).unwrap();
    }

    // ---------------------------------------------------------------- book and relay

    /// Take `out_amt` from a level for `in_amt` of the other token; the
    /// makers are paid at once, by shares, rounded down.
    fn fill_level(&mut self, o: usize, tick: i32, out_amt: u64, in_amt: u64) {
        let s = 1 - o;
        let lvl = self.book[o].get_mut(&tick).unwrap();
        lvl.out -= out_amt;
        let mut paid = 0u64;
        for (m, sh) in &lvl.makers {
            let part = muldiv(in_amt as u128, *sh, lvl.shares) as u64;
            self.wallet[*m][s] += part;
            paid += part;
        }
        if lvl.out == 0 {
            self.book[o].remove(&tick);
        }
        self.cash[s] -= paid as i128;
        self.fill_dust[s] += fp(in_amt - paid);
    }

    /// Buy up to `want` of token `d`, paying the other token, relay and
    /// orders together, best price first. Returns (paid, got, from relay,
    /// from orders, the number of separate fills). The relay part is
    /// exact-output, rounded to the relay.
    fn buy_exact(&mut self, d: usize, want: u64) -> (u64, u64, u64, u64, u64) {
        let s = 1 - d;
        let (mut paid, mut got, mut fr, mut fo) = (0u64, 0u64, 0u64, 0u64);
        let mut fills = 0u64;
        let mut relay_dead = false;
        while got < want {
            let left = want - got;
            let best = self.best(d);
            let (u, v) = (self.res[s], self.res[d]);
            let vlim = if relay_dead { v } else { best.map(|t| self.v_lim(d, t)).unwrap_or(1) };
            if v > vlim {
                let take = left.min(v - vlim);
                let nv = v - take;
                let nu = ceil_div(self.k, nv as u128);
                if nu > MAX as u128 {
                    relay_dead = true;
                    continue;
                }
                let nu = (nu as u64).max(u);
                self.res[s] = nu;
                self.res[d] = nv;
                paid += nu - u;
                got += take;
                fr += take;
                fills += 1;
                continue;
            }
            match best {
                Some(t) => {
                    let take = left.min(self.book[d][&t].out);
                    let inp = self.lvl_in(d, t, take);
                    self.fill_level(d, t, take, inp);
                    paid += inp;
                    got += take;
                    fo += take;
                    fills += 1;
                }
                None => break,
            }
        }
        (paid, got, fr, fo, fills)
    }

    /// Route `net` of token `s` through relay and book, best price first.
    /// Reserves and orders change; the taker's wallet is settled by the
    /// caller. Returns (out, relay in, relay out, book in, book out).
    fn route(&mut self, s: usize, net: u64) -> Result<[u64; 5], Refusal> {
        if self.dir_on() {
            let (r, left) = self.route_dir(s, net)?;
            return if left > 0 { Err(Refusal("trade: no liquidity")) } else { Ok(r) };
        }
        let o = 1 - s;
        let (mut rem, mut out) = (net, 0u64);
        let (mut ri, mut ro, mut bi, mut bo) = (0u64, 0u64, 0u64, 0u64);
        while rem > 0 {
            let best = self.best(o);
            let vlim = best.map(|t| self.v_lim(o, t)).unwrap_or(1);
            let (u, v) = (self.res[s], self.res[o]);
            if v > vlim {
                let target = ceil_div(self.k, vlim as u128);
                if target > u as u128 {
                    let take = (rem as u128).min(target - u as u128) as u64;
                    let nu = u + take;
                    if nu > MAX {
                        return Err(Refusal("trade: amount limit"));
                    }
                    let nv = (ceil_div(self.k, nu as u128) as u64).min(v);
                    self.res[s] = nu;
                    self.res[o] = nv;
                    rem -= take;
                    out += v - nv;
                    ri += take;
                    ro += v - nv;
                    continue;
                }
            }
            match best {
                Some(t) => {
                    let avail = self.book[o][&t].out;
                    let cap = self.lvl_in(o, t, avail);
                    let (o_amt, i_amt) = if rem >= cap { (avail, cap) } else { (self.lvl_out(o, t, rem), rem) };
                    self.fill_level(o, t, o_amt, i_amt);
                    rem -= i_amt;
                    out += o_amt;
                    bi += i_amt;
                    bo += o_amt;
                }
                None => return Err(Refusal("trade: no liquidity")),
            }
        }
        Ok([out, ri, ro, bi, bo])
    }
    // ---------------------------------------------------------------- the directional fee

    pub fn dir_on(&self) -> bool {
        self.p.dir.mode != FeeMode::Flat
    }
    /// log2 of the relay's price (quote per base), Q32.
    pub fn lq(&self) -> i64 {
        log2_q32(self.res[QUOTE] as u128) - log2_q32(self.res[BASE] as u128)
    }
    /// The first action of a block, `dt` seconds after the last: the price
    /// has stood where it is for the whole gap (nothing trades between
    /// actions), so each average moves towards it by decay^dt, and the
    /// variance takes the one change at the first sample boundary in the
    /// gap and then decays for the other boundaries. One gap equals dt single steps up to rounding (the test
    /// `one_gap_equals_many_single_steps` states the bound).
    fn update_averages(&mut self, dt: u64) {
        if !self.avg.on || dt == 0 {
            return;
        }
        let d = &self.p.dir;
        let l = self.lq();
        let a = &mut self.avg;
        a.slow = ema(a.slow, l << 16, pow_q64(decay(d.slow_window), dt));
        a.fast = ema(a.fast, l << 16, pow_q64(decay(d.fast_window), dt));
        a.reference = ema(a.reference, l << 16, pow_q64(decay(self.p.ref_window), dt));
        // The variance: one sample at every whole multiple of `vol_sample`
        // seconds of chain time. The first boundary in the gap sees the
        // change since the last sample; the others see none.
        let s = d.vol_sample.max(1);
        if self.p.vol_twap {
            // The change of the TIME-WEIGHTED price of each sample period:
            // a push counts by the time it stood. The price stood at `l`
            // for the whole gap, so after two boundaries the change is zero.
            let g = decay((d.vol_window / s).max(1));
            let one: u128 = 1 << 64;
            let mut t = self.now - dt;
            let mut n = 0;
            loop {
                let nb = (t / s + 1) * s;
                if nb > self.now {
                    break;
                }
                if n == 2 {
                    a.var = muldiv(a.var, pow_q64(g, self.now / s - t / s), one);
                    t = self.now / s * s;
                    break;
                }
                self.vol_acc += l as i128 * (nb - t) as i128;
                let twap = (self.vol_acc / s as i128) as i64;
                let r = (twap - a.last).unsigned_abs() as u128;
                a.var = muldiv(a.var, g, one) + muldiv(r * r, one - g, one);
                a.last = twap;
                self.vol_acc = 0;
                t = nb;
                n += 1;
            }
            self.vol_acc += l as i128 * (self.now - t) as i128;
            return;
        }
        let boundaries = self.now / s - (self.now - dt) / s;
        if boundaries > 0 {
            let r = (l - a.last).unsigned_abs() as u128;
            let g = decay((d.vol_window / s).max(1));
            let one: u128 = 1 << 64;
            let v = muldiv(a.var, g, one) + muldiv(r * r, one - g, one);
            a.var = muldiv(v, pow_q64(g, boundaries - 1), one);
            a.last = l;
        }
    }
    /// The reference average as a pair of reserves at its price, for `charge_spot`.
    fn ref_pair(&self) -> [u64; 2] {
        let (m, whole) = exp2_q32((self.avg.reference >> 16) as i128);
        let sh = (30 - whole).clamp(0, 62) as u32;
        [1 << 32, ((m >> sh) as u64).max(1)]
    }
    /// Whether the reference average has come within `ref_reach_ppm` of
    /// the relay's price, from the side a sale of token `s` pushes away from.
    pub fn ref_reached(&self, s: usize) -> bool {
        let a = self.avg.reference >> 16;
        let l = self.lq();
        let tol = (self.p.ref_reach_ppm * LQ_PER_PPM) as i64;
        if s == BASE {
            a <= l + tol
        } else {
            a >= l - tol
        }
    }
    /// One deviation of log2 price, Q32: sqrt(variance per sample * samples in the horizon), at least the floor.
    pub fn sigma_q32(&self) -> u64 {
        let d = &self.p.dir;
        (isqrt(self.avg.var * d.vol_horizon as u128 / d.vol_sample.max(1) as u128) as u64).max(d.vol_floor_ppm * LQ_PER_PPM).max(1)
    }
    /// The marginal fee of the relay's part of a trade selling token `s`,
    /// over the relay's reserve of `s`.
    pub fn schedule(&self, s: usize) -> Sched {
        let d = &self.p.dir;
        let f = self.p.taker_fee_ppm;
        let n = d.steps_per_dev.max(1) as i128;
        let sig = self.sigma_q32() as i128;
        match d.mode {
            FeeMode::R4 => self.r4_schedule(s),
            FeeMode::Flat => Sched { bands: vec![(0, f)], stop: None },
            FeeMode::B => {
                // The trend: the fast average against the slow, in bands.
                let gap = (self.avg.fast as i128 - self.avg.slow as i128) >> 16;
                // Rising (fast above slow): buying base, that is selling quote, is the trend's side.
                let on_side = gap != 0 && ((gap > 0) == (s == QUOTE));
                let steps = (gap.unsigned_abs() as i128 * n / sig) as u64;
                Sched { bands: vec![(0, if on_side { d.rate(f, 1, steps + 1) } else { f })], stop: None }
            }
            FeeMode::A => {
                // Selling base lowers the price: charged below the slow
                // average, where the reserve of base is above sqrt(K / avg).
                // Selling quote: charged above it, reserve above sqrt(K * avg).
                let slow = (self.avg.slow >> 16) as i128;
                let lk = log2_q32(self.k) as i128;
                let e0 = if s == BASE { lk - slow } else { lk + slow };
                let mut sc = Sched { bands: vec![(0, 0)], stop: None };
                for j in 0..4096i128 {
                    let rate = d.rate(f, 2, j as u64 + 1);
                    let u = exp2_int((e0 + j * sig / n) >> 1, MAX as u128 + 1) as u64;
                    sc.push(u, rate);
                    if rate >= d.cap_ppm.min(500_000) || u > MAX {
                        break;
                    }
                }
                sc
            }
        }
    }
    /// What the next atom sold of token `s` pays in fee on the relay, parts per million.
    pub fn marginal_fee_ppm(&self, s: usize) -> u64 {
        if self.dir_on() {
            self.schedule(s).at(self.res[s]).0
        } else {
            self.p.taker_fee_ppm
        }
    }
    /// `v_lim` for a relay band charged `rate`: with fee-aware routing the
    /// relay stops early where, after fees, the level is the cheaper fill.
    /// It never runs past the level's price.
    fn v_lim_fee(&self, o: usize, tick: i32, rate: u64) -> u64 {
        let f = self.p.taker_fee_ppm as u128;
        let rate = rate as u128;
        if !self.p.dir.route_fee_aware || rate <= f {
            return self.v_lim(o, tick);
        }
        let p = self.price(tick);
        let v = if o == QUOTE { muldiv(muldiv(self.k, p, PRICE_ONE), PPM - f, PPM - rate) } else { muldiv(muldiv(self.k, PRICE_ONE, p), PPM - f, PPM - rate) };
        ((isqrt(v) + 1) as u64).max(self.v_lim(o, tick))
    }
    /// `route` under the directional fee. `gross` is what the taker pays,
    /// fees inside. The relay's part pays the band's rate on its input,
    /// band by band; a resting order's fill pays the flat base fee. Every
    /// piece rounds its fee up, so cutting an order in pieces never pays
    /// less. The fees are gathered in `tf` (base part, surcharge).
    /// Also returned: what was left unfilled because the relay stood at
    /// its speed limit and no order rested beyond (rules r4 only).
    fn route_dir(&mut self, s: usize, gross: u64) -> Result<([u64; 5], u64), Refusal> {
        let o = 1 - s;
        let sched = self.schedule(s);
        let f = self.p.taker_fee_ppm as u128;
        let (mut rem, mut out) = (gross, 0u64);
        let (mut ri, mut ro, mut bi, mut bo) = (0u64, 0u64, 0u64, 0u64);
        // (net, fee) of `rem` at `rate` when at most `cap` net fits.
        let split = |rem: u64, cap: u128, rate: u128| -> (u64, u64) {
            let full = ceil_div(cap * rate, PPM - rate);
            if rem as u128 >= cap + full {
                (cap as u64, full as u64)
            } else {
                let net = (rem as u128 * (PPM - rate) / PPM) as u64;
                (net, rem - net)
            }
        };
        while rem > 0 {
            let (u, v) = (self.res[s], self.res[o]);
            let (rate, end) = sched.at(u);
            let best = self.best(o);
            let halted = sched.stop.map_or(false, |st| u >= st);
            let vlim = if halted { v } else { best.map(|t| self.v_lim_fee(o, t, rate)).unwrap_or(1) };
            if v > vlim {
                let mut target = ceil_div(self.k, vlim as u128);
                if let Some(e) = end {
                    target = target.min(e as u128);
                }
                if let Some(st) = sched.stop {
                    target = target.min(st as u128);
                }
                if target > u as u128 {
                    let (net, fee) = split(rem, target - u as u128, rate as u128);
                    let nu = u + net;
                    if nu > MAX {
                        return Err(Refusal("trade: amount limit"));
                    }
                    let nv = (ceil_div(self.k, nu as u128) as u64).min(v);
                    self.res[s] = nu;
                    self.res[o] = nv;
                    rem -= net + fee;
                    out += v - nv;
                    ri += net;
                    ro += v - nv;
                    let base = if rate as u128 <= f { fee } else { (fee as u128 * f / rate as u128) as u64 };
                    self.tf[0] += base;
                    self.tf[1] += fee - base;
                    continue;
                }
            }
            match best {
                Some(t) => {
                    let avail = self.book[o][&t].out;
                    let cap = self.lvl_in(o, t, avail);
                    let (net, fee) = split(rem, cap as u128, f);
                    let o_amt = if net == cap { avail } else { self.lvl_out(o, t, net) };
                    self.fill_level(o, t, o_amt, net);
                    rem -= net + fee;
                    out += o_amt;
                    bi += net;
                    bo += o_amt;
                    self.tf[0] += fee;
                }
                None if halted => break,
                None => return Err(Refusal("trade: no liquidity")),
            }
        }
        Ok(([out, ri, ro, bi, bo], rem))
    }

    /// The taker's side of a trade: `used` routed, the fee, `out` received.
    /// Under the directional fee `used` is gross: the fees are inside it,
    /// gathered in `tf` as the trade was routed.
    fn settle_trade(&mut self, acct: Acct, s: usize, used: u64, fee: u64, r: [u64; 5], stopped: u64) -> Res {
        if self.wallet[acct][s] < used + fee {
            return no("trade: funds");
        }
        let [base, sur] = std::mem::take(&mut self.tf);
        self.wallet[acct][s] -= used + fee;
        self.cash[s] += (used + fee) as i128;
        self.fees[s] += fp(fee + base);
        self.surcharge[s] += fp(sur);
        self.wallet[acct][1 - s] += r[0];
        self.cash[1 - s] -= r[0] as i128;
        let fee = fee + base + sur;
        self.events.push(Event::Trade { acct, sell: s, amount: used + fee - base - sur, fee, surcharge: sur, out: r[0], relay_in: r[1], relay_out: r[2], book_in: r[3], book_out: r[4], stopped });
        Ok(())
    }
    /// A trade with no regard for liquidation levels (the planner covers
    /// first whatever it would put under). Displacement off for trades.
    fn do_trade(&mut self, acct: Acct, s: usize, amount: u64, min_out: u64) -> Res {
        if amount == 0 || self.wallet[acct][s] < amount {
            return no("trade: funds");
        }
        let fee = if self.dir_on() { 0 } else { self.fee_on(amount) };
        if fee >= amount {
            return no("trade: too small for the fee");
        }
        let r = self.route(s, amount - fee)?;
        if r[0] < min_out || r[0] == 0 {
            return no("trade: output below the least asked");
        }
        self.settle_trade(acct, s, amount - fee, fee, r, 0)
    }
    /// A trade under the displacement rule (owner, note section 0a item 4):
    /// the order fills up to a liquidation level and stops there; it
    /// crosses the level only if its limit price covers the crossing, that
    /// is the cover's cost above spot, which the taker then pays.
    ///
    /// The limit is `min_out` for the whole `amount`, held pro rata: the
    /// order's output times `amount` must be at least `min_out` times all
    /// it paid (routed amount, fee and crossings). An order with no limit
    /// (`min_out` 0) has priced nothing in and stops at the first level
    /// unless `market_order_crosses`. If, with every level crossed, the
    /// limit turns out not to cover what was paid, the order is the part
    /// that filled up to the FIRST level.
    fn do_trade_with_levels(&mut self, acct: Acct, s: usize, amount: u64, min_out: u64) -> Res {
        if amount == 0 || self.wallet[acct][s] < amount {
            return no("trade: funds");
        }
        // Under the directional fee the fee depends on the path: the routed
        // amounts are gross and the fee is gathered by `route`.
        let fee_all = if self.dir_on() { 0 } else { self.fee_on(amount) };
        if fee_all >= amount {
            return no("trade: too small for the fee");
        }
        let net = amount - fee_all;
        let start = self.res;
        let add = |a: &mut [u64; 5], b: [u64; 5]| {
            for i in 0..5 {
                a[i] += b[i];
            }
        };
        let (mut left, mut used, mut crossing) = (net, 0u64, 0u64);
        let mut got = [0u64; 5];
        // The state stopped at the first level, to fall back to.
        let mut stop: Option<(Market, u64, [u64; 5])> = None;
        let mut why: Option<&'static str> = None;
        loop {
            let mut t = self.clone();
            if let Ok(r) = t.route(s, left) {
                if t.failing(false).is_empty() {
                    *self = t;
                    used += left;
                    add(&mut got, r);
                    break;
                }
            }
            // The most that can still be traded with every position at or above its bound.
            let safe = |m: &Market, a: u64| -> bool {
                let mut t = m.clone();
                a == 0 || (t.route(s, a).is_ok() && t.failing(false).is_empty())
            };
            let (mut lo, mut hi) = (0u64, left);
            while lo + 1 < hi {
                let mid = lo + (hi - lo) / 2;
                if safe(self, mid) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            // Under the directional fee one more atom may be all fee and move
            // nothing, so the levels the next step puts under are read from
            // the state as it stood, with the first unsafe amount routed whole.
            let pre = if self.dir_on() { Some(self.clone()) } else { None };
            if lo > 0 {
                let r = self.route(s, lo)?;
                used += lo;
                left -= lo;
                add(&mut got, r);
            }
            if stop.is_none() {
                stop = Some((self.clone(), used, got));
            }
            if min_out == 0 && !self.p.market_order_crosses {
                break;
            }
            if self.p.partial_cover {
                // Minimum cover: only what keeps the bound true at the price the trade ends at.
                match self.minimum_cover_for_trade(acct, s, left, amount) {
                    Ok((m, paid, r)) => {
                        *self = m;
                        crossing += paid;
                        used += left;
                        add(&mut got, r);
                    }
                    Err(e) => {
                        why = Some(e);
                        if self.p.partial_small_fills {
                            if let Some((m, paid, a, r)) = self.capped_cover_for_trade(acct, s, left, amount) {
                                *self = m;
                                crossing += paid;
                                used += a;
                                add(&mut got, r);
                            }
                        }
                    }
                }
                break;
            }
            // The levels the next step of the trade would put under.
            let (mut t, step) = match pre {
                Some(p) => (p, hi),
                None => (self.clone(), hi - lo),
            };
            if t.route(s, step).is_err() {
                break;
            }
            let mut sets: [Vec<i32>; 2] = [vec![], vec![]];
            for (d, j) in t.failing(false) {
                if self.debt[d].levels.contains_key(&j) {
                    sets[d].push(j);
                }
            }
            if sets[0].is_empty() && sets[1].is_empty() {
                break;
            }
            if self.p.ref_price == RefPrice::AverageStops && !self.ref_reached(s) {
                why = Some("trade: stopped at a liquidation level: the reference average has not reached it");
                break;
            }
            let before = self.clone();
            self.charge_spot = if self.p.ref_price == RefPrice::AveragePays {
                Some(self.ref_pair())
            } else if self.p.trade_spot == TradeSpot::AtStart {
                Some(start)
            } else {
                None
            };
            let r = self.cover(&sets, "trade", Some(acct));
            self.charge_spot = None;
            if r.is_err() {
                *self = before;
                break;
            }
            for e in self.events[before.events.len()..].iter() {
                if let Event::Batch(b) = e {
                    crossing += b.displacer_paid;
                }
            }
        }
        // Does the limit cover what was paid, crossings included? If not,
        // the order is the part that filled up to the first level.
        let fee_for = |u: u64| if u == net { fee_all } else { ceil_div(u as u128 * fee_all as u128, net as u128) as u64 };
        let within = |out: u64, paid: u64| min_out == 0 || out as u128 * amount as u128 >= min_out as u128 * paid as u128;
        if crossing > 0 && !within(got[0], used + fee_for(used) + crossing) {
            let (m, u, g) = stop.take().unwrap();
            *self = m;
            used = u;
            got = g;
            crossing = 0;
        }
        if used == 0 || got[0] == 0 {
            return no(why.unwrap_or("trade: nothing fills before the first liquidation level, and the limit does not cover crossing it"));
        }
        if !within(got[0], used + fee_for(used) + crossing) {
            return no("trade: output below the least asked");
        }
        if !self.failing(false).is_empty() {
            return no("trade: would leave a position below the maintenance bound");
        }
        self.settle_trade(acct, s, used, fee_for(used), got, net - used)
    }

    /// The taker fee on an amount paid, rounded up.
    pub fn fee_on(&self, amount: u64) -> u64 {
        ceil_div(amount as u128 * self.p.taker_fee_ppm as u128, PPM) as u64
    }
    pub fn order_size(&self, acct: Acct, hold: usize, tick: i32) -> Option<u64> {
        let lvl = self.book[hold].get(&tick)?;
        lvl.makers.get(&acct).map(|s| lvl.size_of(*s))
    }
    fn do_post(&mut self, acct: Acct, h: usize, tick: i32, amount: u64) -> Res {
        if !self.tick_ok(tick) || amount < self.p.min_order || self.wallet[acct][h] < amount {
            return no("post: tick, size or funds");
        }
        // A resting order may not cross the relay or the other side of the book.
        let pt = self.price(tick);
        let (x, y) = (self.res[BASE] as u128, self.res[QUOTE] as u128);
        let below = mul(pt, x) < mul(y, PRICE_ONE);
        let above = mul(pt, x) > mul(y, PRICE_ONE);
        let other = self.best(1 - h);
        let clear = if h == QUOTE { below && other.map_or(true, |a| tick < a) } else { above && other.map_or(true, |b| tick > b) };
        if !clear {
            return no("post: crossing order, trade first");
        }
        if !self.book[h].contains_key(&tick) && self.book[h].len() >= self.p.max_price_levels {
            return no("post: price level cap");
        }
        if self.book[h].values().map(|l| l.out as u128).sum::<u128>() + amount as u128 > MAX as u128 {
            return no("post: amount limit");
        }
        let lvl = self.book[h].entry(tick).or_default();
        let sh = if lvl.shares == 0 { amount as u128 * SHARE_UNIT } else { muldiv(amount as u128, lvl.shares, lvl.out as u128) };
        if sh == 0 {
            if lvl.shares == 0 {
                self.book[h].remove(&tick);
            }
            return no("post: too small for the level");
        }
        lvl.out += amount;
        lvl.shares += sh;
        *lvl.makers.entry(acct).or_insert(0) += sh;
        self.wallet[acct][h] -= amount;
        self.cash[h] += amount as i128;
        self.events.push(Event::Posted { acct, hold: h, tick, amount });
        Ok(())
    }
    /// Return what is left of an order. Zero if a cover has filled it whole.
    fn do_cancel(&mut self, acct: Acct, h: usize, tick: i32, size: u64) -> Res {
        let mut refund = 0;
        if let Some(lvl) = self.book[h].get_mut(&tick) {
            if let Some(sh) = lvl.makers.remove(&acct) {
                lvl.lend.remove(&acct);
                refund = if lvl.makers.is_empty() { lvl.out } else { lvl.size_of(sh) };
                lvl.out -= refund;
                lvl.shares -= sh;
                if lvl.makers.is_empty() {
                    self.book[h].remove(&tick);
                }
            }
        }
        self.wallet[acct][h] += refund;
        self.cash[h] -= refund as i128;
        self.events.push(Event::Cancelled { acct, hold: h, tick, size, refund });
        Ok(())
    }

    // ---------------------------------------------------------------- positions

    /// `leave`, and if the account was the last member of a level that
    /// stands above its grid ratio (rules r4), the level is kept, empty,
    /// for the caller to rejoin at once at the same ratio.
    fn leave_keeping(&mut self, d: usize, acct: Acct, rejoin: i32) -> Option<Pos> {
        let ratio = self.debt[d].pos[acct].and_then(|p| self.debt[d].levels.get(&p.level).map(|l| (p.level, l.ratio)));
        let pos = self.leave(d, acct);
        if let Some((level, ratio)) = ratio {
            if ratio != 0 && level == rejoin && !self.debt[d].levels.contains_key(&level) {
                self.debt[d].levels.insert(level, RatioLevel { ratio, ..RatioLevel::default() });
            }
        }
        pos
    }
    fn leave(&mut self, d: usize, acct: Acct) -> Option<Pos> {
        let pos = self.debt[d].pos[acct].take()?;
        let locked = self.locked_at(d, pos.units, pos.level);
        let lvl = self.debt[d].levels.get_mut(&pos.level).unwrap();
        lvl.units -= pos.units;
        lvl.locked -= locked;
        lvl.members.remove(&acct);
        if lvl.members.is_empty() {
            self.debt[d].levels.remove(&pos.level);
        }
        self.wallet[acct][1 - d] += locked;
        self.cash[1 - d] -= locked as i128;
        Some(pos)
    }
    fn join(&mut self, d: usize, acct: Acct, level: i32, units: u128, capped: bool) -> Res {
        let locked = self.locked_at(d, units, level);
        if self.wallet[acct][1 - d] < locked {
            return no("position: collateral funds");
        }
        if capped && !self.debt[d].levels.contains_key(&level) && self.debt[d].levels.len() >= self.p.max_ratio_levels {
            return no("position: ratio level cap");
        }
        let lvl = self.debt[d].levels.entry(level).or_default();
        lvl.units += units;
        lvl.locked += locked;
        lvl.members.insert(acct);
        self.debt[d].pos[acct] = Some(Pos { level, units });
        self.wallet[acct][1 - d] -= locked;
        self.cash[1 - d] += locked as i128;
        Ok(())
    }
    fn level_ok(&self, level: i32) -> bool {
        level >= -self.p.ticks && level <= self.p.ticks && level % self.p.ratio_stride == 0
    }
    /// Rules r4: a level at its capacity takes no new debt.
    fn cap_ok(&self, d: usize, level: i32) -> bool {
        !self.r4() || self.level_cap(d, level).map_or(true, |c| self.level_debt(d, level, self.p.level_cap_cumulative) <= c)
    }
    fn do_borrow(&mut self, acct: Acct, d: usize, amount: u64, level: i32) -> Res {
        if amount < self.p.min_borrow || !self.level_ok(level) {
            return no("borrow: amount or level");
        }
        if self.debt[1 - d].pos[acct].is_some() {
            return no("borrow: the account owes the other token");
        }
        let db = &self.debt[d];
        if ceil_atoms(db.sd) as u128 + amount as u128 > MAX as u128 {
            return no("borrow: amount limit");
        }
        let n = if db.shares == 0 { amount as u128 * SHARE_UNIT } else { muldiv_ceil(fp(amount), db.shares, db.sd) };
        let old = self.leave_keeping(d, acct, level).map_or(0, |p| p.units);
        self.join(d, acct, level, old + n, true)?;
        let db = &mut self.debt[d];
        db.sd += fp(amount);
        db.shares += n;
        self.wallet[acct][d] += amount;
        self.cash[d] -= amount as i128;
        if !self.creation_ok(d, level) {
            return no("borrow: below the creation bound");
        }
        if self.debt_limit(d).map_or(false, |l| self.limit_debt(d) > l) {
            return no("borrow: above the debt limit");
        }
        if !self.cap_ok(d, level) {
            return no("borrow: the level is at its capacity, pick a higher one");
        }
        self.events.push(Event::Borrowed { acct, side: d, amount, level });
        Ok(())
    }
    fn do_set_level(&mut self, acct: Acct, d: usize, level: i32) -> Res {
        if !self.level_ok(level) {
            return no("level: not on the grid");
        }
        let pos = match self.debt[d].pos[acct] {
            Some(p) if p.level != level => p,
            _ => return no("level: no position, or already there"),
        };
        // Down: to less collateral per unit (rules r4: a level may stand above its grid ratio).
        let old = self.ratio_of(d, pos.level);
        self.leave(d, acct);
        let down = if self.r4() { self.ratio_of(d, level) < old } else { level < pos.level };
        // The cap binds a withdrawal; adding collateral is always allowed.
        self.join(d, acct, level, pos.units, down)?;
        if down && !self.creation_ok(d, level) {
            return no("withdraw: below the creation bound");
        }
        if down && !self.cap_ok(d, level) {
            return no("withdraw: the level is at its capacity");
        }
        self.events.push(Event::Releveled { acct, side: d, from: pos.level, to: level });
        Ok(())
    }
    fn do_repay(&mut self, acct: Acct, d: usize, ppm: u32) -> Res {
        let pos = match self.debt[d].pos[acct] {
            Some(p) => p,
            None => return no("repay: no debt"),
        };
        let n = if ppm as u128 >= PPM { pos.units } else { muldiv(pos.units, ppm as u128, PPM) };
        if n == 0 {
            return no("repay: nothing");
        }
        let db = &self.debt[d];
        let removed = if n == db.shares { db.sd } else { muldiv_ceil(n, db.sd, db.shares).min(db.sd) };
        let pay = ceil_atoms(removed);
        if self.wallet[acct][d] < pay {
            return no("repay: funds");
        }
        if pos.units > n {
            self.leave_keeping(d, acct, pos.level);
        } else {
            self.leave(d, acct);
        }
        let db = &mut self.debt[d];
        db.sd -= removed;
        db.shares -= n;
        self.wallet[acct][d] -= pay;
        self.cash[d] += pay as i128;
        self.residual[d] += fp(pay) - removed;
        if pos.units > n {
            self.join(d, acct, pos.level, pos.units - n, false)?;
        }
        self.events.push(Event::Repaid { acct, side: d, paid: pay });
        Ok(())
    }

    // ---------------------------------------------------------------- equity

    /// The rules that keep requests in the pending pool: the daily moment and the continuous rate.
    pub fn daily(&self) -> bool {
        self.p.redeem_rule != RedeemRule::Notice24h
    }
    pub fn continuous(&self) -> bool {
        self.p.redeem_rule == RedeemRule::Continuous
    }
    /// Continuous redemption: what the payout of this block may pay, in
    /// shares, and the fraction of a share carried to the next payout.
    /// None: no payout is due yet (`redeem_slice` has not passed).
    ///
    /// The rate is `redeem_limit_ppm` of ALL shares as they stand per
    /// `redeem_day`. The time paid for is the time since the last payout,
    /// at most `redeem_gap_cap`. Whole shares are paid; the fraction is
    /// carried as a numerator, so it is paid by a later block and not
    /// lost. A pool too small for one share in `redeem_gap_cap` pays one
    /// share then, so a queue always drains.
    pub fn slice_due(&self) -> Option<(u64, u128)> {
        let last = self.rq.day;
        if self.now < last + self.p.redeem_slice.max(1) {
            return None;
        }
        let cap = self.p.redeem_gap_cap.max(1);
        let elapsed = (self.now - last).min(cap) as u128;
        let per = self.eq_total as u128 * self.p.redeem_limit_ppm as u128;
        let den = PPM * self.p.redeem_day as u128;
        let num = per * elapsed + self.rq.carry.min(den - 1);
        let n = num / den;
        if n == 0 && elapsed >= cap as u128 {
            return Some((1, 0));
        }
        Some((n.min(MAX as u128) as u64, num % den))
    }
    /// First-come order: pay `n` shares' worth `amt` to the head of the list.
    fn fifo_pay(&mut self, n: u64, amt: [u64; 2]) {
        let mut left = n;
        let mut given = [0u64; 2];
        while left > 0 && !self.rq.fifo.is_empty() {
            let (a, s) = self.rq.fifo[0];
            let k = left.min(s);
            for t in 0..2 {
                let part = (amt[t] as u128 * k as u128 / n as u128) as u64;
                self.wallet[a][t] += part;
                self.cash[t] -= part as i128;
                given[t] += part;
            }
            left -= k;
            if k == s {
                self.rq.fifo.remove(0);
            } else {
                self.rq.fifo[0].1 = s - k;
            }
        }
        for t in 0..2 {
            // What the shares' floors leave: the pending pool's remainder, relay equity's.
            self.rq.held[t] += amt[t] - given[t];
        }
    }
    fn do_add_equity(&mut self, acct: Acct, shares: u64) -> Res {
        if shares == 0 {
            return no("equity: nothing");
        }
        // A deposit first takes over pending shares at the share value of
        // this moment: the redeemers are paid, the reserves do not change.
        let take = if self.daily() && self.p.deposit_nets { shares.min(self.rq.shares) } else { 0 };
        let rest = shares - take;
        let s = self.eq_total as u128;
        let cost = |n: u64, r: u64| ceil_div(n as u128 * r as u128, s);
        let (dx, dy) = (cost(rest, self.res[0]), cost(rest, self.res[1]));
        if self.res[0] as u128 + dx > MAX as u128 || self.res[1] as u128 + dy > MAX as u128 || s + rest as u128 > MAX as u128 {
            return no("equity: amount limit");
        }
        let (dx, dy) = (dx as u64, dy as u64);
        let net = [cost(take, self.res[0]) as u64, cost(take, self.res[1]) as u64];
        if self.wallet[acct][0] < dx + net[0] || self.wallet[acct][1] < dy + net[1] {
            return no("equity: funds");
        }
        if take > 0 {
            for t in 0..2 {
                self.wallet[acct][t] -= net[t];
                self.cash[t] += net[t] as i128;
            }
            if self.p.redeem_fifo {
                self.fifo_pay(take, net);
            } else {
                self.rq_pay_in(net);
            }
            self.rq.shares -= take;
            self.rq.netted += take;
            self.eq[acct] += take;
            self.rq_after();
            self.events.push(Event::Netted { acct, shares: take, paid: net });
        }
        if rest > 0 {
            self.wallet[acct][0] -= dx;
            self.wallet[acct][1] -= dy;
            self.cash[0] += dx as i128;
            self.cash[1] += dy as i128;
            self.res[0] += dx;
            self.res[1] += dy;
            self.k = self.res[0] as u128 * self.res[1] as u128;
            self.eq_total += rest;
            self.eq[acct] += rest;
            self.events.push(Event::EquityAdded { acct, shares: rest, paid: [dx, dy] });
        }
        Ok(())
    }
    pub fn effect_hour(&self, at: u64) -> u64 {
        (at + self.p.redemption_delay + 3599) / 3600
    }

    // ---- the pending pool (note section 16) ----

    /// An account's units at the pool's current generation and the proceeds it can claim.
    pub fn rq_view(&self, a: Acct) -> (u128, [u64; 2]) {
        let q = &self.rq;
        let p = q.acct[a];
        let (mut u, mut g, mut ck) = (p.units, p.gen, p.ck);
        let mut due = [0u64; 2];
        while u > 0 && g < q.gen {
            let (last, rescaled) = q.closed[g as usize];
            for t in 0..2 {
                due[t] += muldiv(u, last[t] - ck[t], RQ_IDX) as u64;
            }
            u = if rescaled { u >> 32 } else { 0 };
            ck = [0, 0];
            g += 1;
        }
        if u > 0 {
            for t in 0..2 {
                due[t] += muldiv(u, q.idx[t] - ck[t], RQ_IDX) as u64;
            }
        }
        (u, due)
    }
    /// The relay shares an account still has pending: in the pool and waiting for a cutoff.
    pub fn rq_pending_of(&self, a: Acct) -> u64 {
        if self.p.redeem_fifo {
            return self.rq.fifo.iter().filter(|e| e.0 == a).map(|e| e.1).sum();
        }
        let (u, _) = self.rq_view(a);
        let pool = if u == 0 { 0 } else { muldiv(u, self.rq.shares as u128, self.rq.units) as u64 };
        pool + self.pending.values().map(|m| m.get(&a).copied().unwrap_or(0)).sum::<u64>()
    }
    /// All shares pending: the pool and the requests waiting for a cutoff.
    pub fn rq_pending_total(&self) -> u64 {
        self.rq.shares + if self.daily() { self.pending.values().flat_map(|m| m.values()).sum::<u64>() } else { 0 }
    }
    /// Pay an account what its units have earned; bring it to the current generation.
    fn rq_settle(&mut self, a: Acct) -> [u64; 2] {
        let (u, due) = self.rq_view(a);
        for t in 0..2 {
            self.wallet[a][t] += due[t];
            self.cash[t] -= due[t] as i128;
            self.rq.held[t] -= due[t];
        }
        self.rq.acct[a] = QPos { units: u, gen: self.rq.gen, ck: self.rq.idx };
        due
    }
    fn rq_pay_in(&mut self, amt: [u64; 2]) {
        for t in 0..2 {
            self.rq.held[t] += amt[t];
            self.rq.idx[t] += muldiv(amt[t] as u128, RQ_IDX, self.rq.units);
        }
    }
    /// After the pool's shares fell: end the generation if it is paid out or its units have grown too fine.
    fn rq_after(&mut self) {
        let q = &mut self.rq;
        if q.shares == 0 && q.units > 0 {
            q.closed.push((q.idx, false));
            q.gen += 1;
            q.idx = [0, 0];
            q.units = 0;
        } else if q.units > (q.shares as u128) << 48 {
            q.closed.push((q.idx, true));
            q.gen += 1;
            q.idx = [0, 0];
            q.units >>= 32;
        }
    }
    fn rq_join(&mut self, a: Acct, shares: u64) {
        if self.p.redeem_fifo {
            self.rq.fifo.push((a, shares));
            self.rq.shares += shares;
            return;
        }
        self.rq_settle(a);
        let q = &mut self.rq;
        let mint = if q.shares == 0 { (shares as u128) << 16 } else { muldiv(shares as u128, q.units, q.shares as u128) };
        q.shares += shares;
        q.units += mint;
        q.acct[a].units += mint;
    }
    /// The moment (chain time / `redeem_day`) a request made now first takes part in.
    pub fn first_moment(&self) -> u64 {
        let next = self.now / self.p.redeem_day + 1;
        if next * self.p.redeem_day - self.now < self.p.redeem_cutoff {
            next + 1
        } else {
            next
        }
    }
    fn do_request_redeem(&mut self, acct: Acct, shares: u64) -> Res {
        if shares == 0 || self.eq[acct] < shares {
            return no("redeem: shares");
        }
        if self.daily() {
            let first = self.first_moment();
            self.eq[acct] -= shares;
            if self.continuous() || first == self.now / self.p.redeem_day + 1 {
                self.rq_join(acct, shares);
            } else {
                *self.pending.entry(first).or_default().entry(acct).or_insert(0) += shares;
            }
            self.events.push(Event::RedeemRequested { acct, shares, hour: (first * self.p.redeem_day + 3599) / 3600 });
            return Ok(());
        }
        let hour = self.effect_hour(self.now);
        self.eq[acct] -= shares;
        *self.pending.entry(hour).or_default().entry(acct).or_insert(0) += shares;
        self.events.push(Event::RedeemRequested { acct, shares, hour });
        Ok(())
    }
    fn do_cancel_redeem(&mut self, acct: Acct) -> Res {
        if self.daily() && !self.p.redeem_cancel {
            return no("redeem: a request cannot be withdrawn");
        }
        let mut back = 0;
        for m in self.pending.values_mut() {
            back += m.remove(&acct).unwrap_or(0);
        }
        self.pending.retain(|_, m| !m.is_empty());
        if self.p.redeem_fifo {
            let mine: u64 = self.rq.fifo.iter().filter(|e| e.0 == acct).map(|e| e.1).sum();
            self.rq.fifo.retain(|e| e.0 != acct);
            self.rq.shares -= mine;
            back += mine;
        } else if self.daily() {
            self.rq_settle(acct);
            let u = self.rq.acct[acct].units;
            if u > 0 {
                let q = &mut self.rq;
                let mine = muldiv(u, q.shares as u128, q.units) as u64;
                q.shares -= mine;
                q.units -= u;
                q.acct[acct].units = 0;
                back += mine;
                if q.units == 0 && q.shares > 0 {
                    // Shares no unit stands for: the permanent lock's.
                    self.eq_locked += q.shares;
                    q.shares = 0;
                }
            }
        }
        if back == 0 {
            return no("redeem: nothing under notice");
        }
        self.eq[acct] += back;
        self.events.push(Event::RedeemCancelled { acct, shares: back });
        Ok(())
    }
    /// The debt of side `d` that counts toward the debt limit, atoms.
    pub fn limit_debt(&self, d: usize) -> u64 {
        let sd = self.debt[d].sd;
        if self.p.limit_counts_order_debt {
            ceil_atoms(sd)
        } else {
            let order_cash: u128 = self.book[d].values().map(|l| fp(l.out)).sum();
            ceil_atoms(sd - sd.min(order_cash))
        }
    }
    /// The debt limit of side `d`: a fraction of the relay's curve reserve of that asset. None: no limit.
    pub fn debt_limit(&self, d: usize) -> Option<u64> {
        if self.p.debt_limit_ppm == 0 {
            None
        } else {
            Some((self.res[d] as u128 * self.p.debt_limit_ppm as u128 / PPM) as u64)
        }
    }
    /// At or above the limit: the rate steps up.
    pub fn at_limit(&self, d: usize) -> bool {
        self.debt[d].shares > 0 && self.debt_limit(d).map_or(false, |l| self.limit_debt(d) >= l)
    }
    /// The weakest levels of side `d` whose cover brings debt down to the
    /// limit, reckoned on the reserves as they stand.
    fn limit_failing(&self, d: usize) -> Vec<i32> {
        let Some(limit) = self.debt_limit(d) else { return vec![] };
        let db = &self.debt[d];
        let mut over = self.limit_debt(d).saturating_sub(limit) as u128;
        let mut v = vec![];
        for (j, lvl) in &db.levels {
            if over == 0 {
                break;
            }
            v.push(*j);
            over = over.saturating_sub(ceil_atoms(muldiv(lvl.units, db.sd, db.shares)) as u128);
        }
        v
    }
    /// One daily moment: at most the limit of the pool's shares leave, pro
    /// rata over the pending pool; the rest carries over.
    fn daily_moment(&mut self) {
        self.pool_payout(None)
    }
    /// One payout from the pending pool. `slice`: the continuous rule's
    /// limit for this block; None: the daily moment's.
    fn pool_payout(&mut self, slice: Option<u64>) {
        let day = if slice.is_some() { self.now } else { self.now / self.p.redeem_day };
        let due: Vec<u64> = self.pending.keys().copied().filter(|k| *k <= day).collect();
        for k in due {
            for (a, n) in self.pending.remove(&k).unwrap() {
                self.rq_join(a, n);
            }
        }
        let pending = self.rq.shares;
        if pending == 0 {
            return;
        }
        let s = self.eq_total as u128;
        let limit = slice.unwrap_or(((s * self.p.redeem_limit_ppm as u128 / PPM) as u64).max(1));
        let want = pending.min(limit);
        let after = |n: u64, r: u64| r - (r as u128 * n as u128 / s) as u64;
        let mut n = want;
        let cut_limit = self.p.limit_cuts_redemption && self.p.debt_limit_ppm > 0;
        if cut_limit || self.p.redeem_keeps_creation {
            let ok = |n: u64| {
                (!cut_limit || (0..2).all(|d| self.debt[d].shares == 0 || self.limit_debt(d) as u128 * PPM <= after(n, self.res[d]) as u128 * self.p.debt_limit_ppm as u128))
                    && (!self.p.redeem_keeps_creation || {
                        let mut t = self.clone();
                        t.res = [after(n, self.res[0]), after(n, self.res[1])];
                        t.k = t.res[0] as u128 * t.res[1] as u128;
                        (0..2).all(|d| t.debt[d].levels.keys().all(|j| t.creation_ok(d, *j)))
                    })
            };
            if !ok(n) {
                let (mut lo, mut hi) = (0u64, n);
                if !ok(0) {
                    hi = 0;
                }
                while lo + 1 < hi {
                    let mid = lo + (hi - lo) / 2;
                    if ok(mid) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                n = lo.min(hi);
            }
        }
        let paid = [self.res[0] - after(n, self.res[0]), self.res[1] - after(n, self.res[1])];
        if n > 0 {
            self.res[0] -= paid[0];
            self.res[1] -= paid[1];
            self.eq_total -= n;
            self.k = self.res[0] as u128 * self.res[1] as u128;
            if self.p.redeem_fifo {
                self.fifo_pay(n, paid);
            } else {
                self.rq_pay_in(paid);
            }
            self.rq.shares -= n;
            self.rq.left += n;
            self.rq_after();
            self.events.push(Event::Redeemed { shares: n, paid, fallback: false });
        }
        self.events.push(Event::RedeemMoment { day, pending, limit, left: n, carried: pending - n, cut: want - n, paid });
    }
    /// Pay the redemptions whose hour has come. `open` is the reserves as
    /// they stood before the covers of this step.
    fn pay_redemptions(&mut self, open: [u64; 2]) {
        let hours: Vec<u64> = self.pending.keys().copied().filter(|h| h * 3600 <= self.now).collect();
        if hours.is_empty() {
            return;
        }
        let mut who: BTreeMap<Acct, u64> = BTreeMap::new();
        for h in hours {
            for (a, n) in self.pending.remove(&h).unwrap() {
                *who.entry(a).or_insert(0) += n;
            }
        }
        let n: u64 = who.values().sum();
        let s = self.eq_total as u128;
        let share = |r: u64| (r as u128 * n as u128 / s) as u64;
        let mut amt = [share(open[0]), share(open[1])];
        // `fallback`: opening reserves were asked for and could not be paid.
        let fallback = self.p.redemption_pay == RedemptionPay::OpeningReserves && (amt[0] >= self.res[0] || amt[1] >= self.res[1]);
        if fallback || self.p.redemption_pay == RedemptionPay::AfterCovers {
            amt = [share(self.res[0]), share(self.res[1])];
        }
        let mut paid = [0u64; 2];
        for (a, mine) in &who {
            for t in 0..2 {
                let part = (amt[t] as u128 * *mine as u128 / n as u128) as u64;
                self.wallet[*a][t] += part;
                self.cash[t] -= part as i128;
                paid[t] += part;
            }
        }
        self.res[0] -= paid[0];
        self.res[1] -= paid[1];
        self.eq_total -= n;
        self.k = self.res[0] as u128 * self.res[1] as u128;
        self.events.push(Event::Redeemed { shares: n, paid, fallback });
    }

    // ---------------------------------------------------------------- time

    /// One rate adjustment for a period at utilisation `util_ppm`.
    pub fn rate_step(&self, rate: u128, util_ppm: u64) -> u128 {
        let p = &self.p;
        let dev = p.rate_gain_ppm as i128 * (util_ppm as i128 - p.util_target_ppm as i128) / p.util_target_ppm as i128;
        let dev = dev.clamp(-(p.rate_max_step_ppm as i128), p.rate_max_step_ppm as i128);
        let next = rate as i128 + rate as i128 * dev / PPM as i128;
        (next.max(0) as u128).clamp(p.rate_floor, p.rate_ceiling.max(rate.min(next.max(0) as u128)))
    }
    /// The rate after `periods` whole periods at one utilisation, and the
    /// steps it took. A step that changes nothing is a fixed point (the
    /// utilisation is the same for the whole gap), so the loop ends there;
    /// it also ends at `max_catchup_steps`.
    pub fn catch_up(&self, rate: u128, util_ppm: u64, periods: u64) -> (u128, u64) {
        self.catch_up_at(rate, util_ppm, periods, false)
    }
    /// The most the rate may be: section 9's ceiling, unless the variant lifts it at the debt limit.
    pub fn rate_cap(&self) -> u128 {
        if self.p.limit_rate_no_ceiling {
            self.p.rate_ceiling * 1000
        } else {
            self.p.rate_ceiling
        }
    }
    /// The same with the second input: at the debt limit every period is a
    /// largest step up, whatever utilisation says.
    pub fn catch_up_at(&self, mut rate: u128, util_ppm: u64, periods: u64, at_limit: bool) -> (u128, u64) {
        let mut steps = 0;
        while steps < periods.min(self.p.max_catchup_steps) {
            let next = if at_limit { (rate + rate * self.p.rate_max_step_ppm as u128 / PPM).clamp(self.p.rate_floor, self.rate_cap().max(rate)) } else { self.rate_step(rate, util_ppm) };
            if next == rate {
                break;
            }
            rate = next;
            steps += 1;
        }
        (rate, steps)
    }
    /// Utilisation of side `d` against the relay alone, parts per million.
    pub fn utilisation_ppm(&self, d: usize) -> u64 {
        (ceil_atoms(self.debt[d].sd) as u128 * PPM / self.res[d] as u128).min(10 * PPM) as u64
    }
    fn rate_steps(&mut self, d: usize) {
        let periods = (self.now - self.debt[d].rate_time) / self.p.rate_period;
        if periods == 0 {
            return;
        }
        let util = self.utilisation_ppm(d);
        let old = self.debt[d].rate;
        // The debt limit is read once, on the debt as it stands after the gap's interest.
        let (rate, steps) = self.catch_up_at(old, util, periods, self.at_limit(d));
        let db = &mut self.debt[d];
        db.rate = rate;
        db.rate_time += periods * self.p.rate_period;
        if rate != old {
            self.events.push(Event::Rate { side: d, old, new: rate, periods, steps });
        }
    }
    /// Interest for `secs` seconds on side `d` at the stored rate (floor).
    fn interest_for(&self, d: usize, secs: u64) -> u128 {
        muldiv(self.debt[d].sd, self.debt[d].rate * secs as u128, 1 << 64)
    }
    /// The levels of side `d` past break-even: those that could not pay
    /// their part of a cover of ALL debt at once (a level's cover may be
    /// joined with every other level's in one batch at one price). With Y
    /// the reserve plus band less the level's own orders, buying SD costs
    /// K / (Y*(Y-SD)) per unit, and the taker fee on top.
    fn cannot_pay(&self, d: usize) -> Vec<i32> {
        let db = &self.debt[d];
        let (b, by) = self.band(d);
        let all = ceil_atoms(db.sd) as u128;
        let mut bad = vec![];
        for (j, lvl) in &db.levels {
            let own: u64 = lvl.members.iter().map(|m| by.get(m).copied().unwrap_or(0)).sum();
            let y = (self.res[d] + b - own) as u128;
            let q = ceil_atoms(muldiv_ceil(lvl.units, db.sd, db.shares)) as u128;
            if y <= all || mul(lvl.locked as u128 * y, (y - all) * PPM) < mul(self.k, q * (PPM + self.p.taker_fee_ppm as u128)) {
                bad.push(*j);
            }
        }
        bad
    }
    /// The levels of side `d` that have reached the catch-up's trigger
    /// `secs` seconds on, nothing else having changed.
    fn triggered(&mut self, d: usize, secs: u64) -> Vec<i32> {
        if self.debt[d].shares == 0 {
            return vec![];
        }
        let add = self.interest_for(d, secs);
        self.debt[d].sd += add;
        let v = match self.p.catch_up_trigger {
            _ if self.r4() => self.failing_levels(d, false),
            CatchUpTrigger::BreakEven => self.cannot_pay(d),
            CatchUpTrigger::Maintenance => {
                // The maintenance bound, with break-even as the last guard.
                let mut v = self.failing_levels(d, false);
                for j in self.cannot_pay(d) {
                    if !v.contains(&j) {
                        v.push(j);
                    }
                }
                v
            }
            CatchUpTrigger::Off => vec![],
        };
        self.debt[d].sd -= add;
        v
    }
    /// The catch-up over a gap in virtual time (section 8): interest runs
    /// to the moment the first level reaches the trigger, that level is
    /// liquidated there, and the rest go on from that moment.
    fn catch_up_gap(&mut self, dt: u64) {
        let mut left = dt;
        let mut rounds = 0;
        let mut held = Detached::default();
        loop {
            let mut first: Option<(u64, usize, Vec<i32>)> = None;
            for d in 0..2 {
                if self.triggered(d, left).is_empty() {
                    continue;
                }
                let (mut lo, mut hi) = (0, left);
                if !self.triggered(d, 0).is_empty() {
                    hi = 0;
                }
                while lo + 1 < hi {
                    let mid = lo + (hi - lo) / 2;
                    if self.triggered(d, mid).is_empty() {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                if first.as_ref().map_or(true, |f| hi < f.0) {
                    let levels = self.triggered(d, hi);
                    first = Some((hi, d, levels));
                }
            }
            let Some((secs, d, levels)) = first else {
                for d in 0..2 {
                    self.accrue(d, left);
                }
                break;
            };
            // Break-even: the last second at which it still pays.
            let at = if self.p.catch_up_trigger == CatchUpTrigger::BreakEven { secs.saturating_sub(1) } else { secs };
            for side in 0..2 {
                self.accrue(side, at);
            }
            left -= at;
            self.events.push(Event::VirtualLiquidation { side: d, levels: levels.clone(), at: dt - left, gap: dt });
            let mut sets: [Vec<i32>; 2] = [vec![], vec![]];
            sets[d] = levels;
            rounds += 1;
            if self.r4() {
                self.r4_gap_cover(d, &sets[d], left, rounds > 4 * self.p.max_ratio_levels + 8);
                continue;
            }
            let part = self.p.partial_cover && self.p.catch_up_cover == CatchUpCover::Separate && rounds <= 4 * self.p.max_ratio_levels + 8;
            if part && self.minimum_cover_for_gap(d, &sets[d], left) {
                continue;
            }
            match self.p.catch_up_cover {
                CatchUpCover::Separate => self.cover(&sets, "interest", None).unwrap(),
                CatchUpCover::Joined => self.detach(&sets, &mut held),
            }
        }
        if !held.sides[0].is_empty() || !held.sides[1].is_empty() {
            self.settle(held, "interest", None).unwrap();
        }
    }
    fn accrue(&mut self, d: usize, dt: u64) {
        let sd0 = self.debt[d].sd;
        if sd0 == 0 || dt == 0 {
            return;
        }
        let charged = self.interest_for(d, dt);
        if charged == 0 {
            return;
        }
        let cut = charged * self.p.equity_cut_ppm as u128 / PPM;
        let rest = charged - cut;
        // Orders lend first, the relay the remainder: D_ext = min(SD, order cash).
        let order_cash: u128 = self.book[d].values().map(|l| fp(l.out)).sum();
        let r4_lend = if self.r4() { Some(self.r4_lenders(d, sd0)) } else { None };
        let lenders = muldiv(rest, r4_lend.as_ref().map_or(sd0.min(order_cash), |x| x.0), sd0);
        // Who in the band is paid: not the accounts that owe on this side.
        let mut paid = 0u128;
        let mut credits: Vec<(Acct, u128)> = vec![];
        if let Some((_, sizes)) = &r4_lend {
            // Rules r4: the lendable orders inside the edge, equally by size.
            let total: u128 = sizes.iter().map(|(_, s)| *s as u128).sum();
            if total > 0 {
                for (m, s) in sizes {
                    credits.push((*m, muldiv(lenders, *s as u128, total)));
                }
            }
        }
        let ticks: Vec<i32> = self.book[d].keys().copied().filter(|t| self.in_band(d, *t)).collect();
        let ticks: Vec<i32> = if d == QUOTE { ticks.into_iter().rev().collect() } else { ticks };
        let eligible = |m: &Acct| self.debt[d].pos[*m].is_none();
        match self.p.pay_rule {
            _ if r4_lend.is_some() => {}
            PayRule::BySize => {
                let mut sizes: Vec<(Acct, u64)> = vec![];
                for t in &ticks {
                    let lvl = &self.book[d][t];
                    sizes.extend(lvl.makers.iter().filter(|(m, _)| eligible(m)).map(|(m, s)| (*m, lvl.size_of(*s))));
                }
                let total: u128 = sizes.iter().map(|(_, s)| *s as u128).sum();
                if total > 0 {
                    for (m, s) in sizes {
                        credits.push((m, muldiv(lenders, s as u128, total)));
                    }
                }
            }
            PayRule::NearestFirst => {
                let mut left = (sd0.min(order_cash) >> FP) as u64;
                let mut w: Vec<(Acct, u64)> = vec![];
                for t in &ticks {
                    let lvl = &self.book[d][t];
                    let take = left.min(lvl.out);
                    left -= take;
                    if take == 0 {
                        break;
                    }
                    for (m, s) in lvl.makers.iter().filter(|(m, _)| eligible(m)) {
                        w.push((*m, muldiv(take as u128, *s, lvl.shares) as u64));
                    }
                }
                let total: u128 = w.iter().map(|(_, s)| *s as u128).sum();
                if total > 0 {
                    for (m, s) in w {
                        credits.push((m, muldiv(lenders, s as u128, total)));
                    }
                }
            }
        }
        for (m, c) in &credits {
            self.claims[*m][d] += c;
            paid += c;
        }
        // An empty band: the lenders' part goes to relay equity.
        let (to_band, resid, to_equity) = if credits.is_empty() { (0, 0, charged) } else { (paid, lenders - paid, charged - lenders) };
        self.residual[d] += resid;
        self.equity_interest[d] += to_equity;
        let db = &mut self.debt[d];
        db.sd += charged;
        db.cum_charged += charged;
        db.cum_band += to_band;
        db.cum_equity += to_equity;
        db.cum_residual += resid;
        self.events.push(Event::Interest { side: d, charged, to_band, to_equity, residual: resid });
    }
    /// The first action of a block: accrual, the rate, redemptions and one
    /// batch of covers.
    fn step(&mut self) {
        if !self.step_due {
            return;
        }
        self.step_due = false;
        let dt = self.now - self.last_step;
        self.last_step = self.now;
        // The averages see the price before this block's trades, and before
        // the covers of this step.
        self.update_averages(dt);
        self.catch_up_gap(dt);
        if !self.p.rate_after_covers {
            for d in 0..2 {
                self.rate_steps(d);
            }
        }
        let daily = self.daily();
        let today = self.now / self.p.redeem_day;
        // The moments this step runs: one, however many days passed, unless every missed one is run.
        let cont = self.continuous();
        let moments = if cont || !daily || today <= self.rq.day { 0 } else if self.p.redeem_missed_all { (today - self.rq.day).min(400) } else { 1 };
        // Continuous: this block's slice, and the time the queue is paid up
        // to. An empty queue earns no time.
        let mut slice = 0u64;
        if cont {
            if self.rq.shares == 0 {
                self.rq.day = self.now;
                self.rq.carry = 0;
            } else if let Some((n, carry)) = self.slice_due() {
                slice = n;
                self.rq.day = self.now;
                self.rq.carry = carry;
            }
        } else if daily {
            self.rq.day = today;
        }
        let matured = if cont { slice > 0 } else if daily { moments > 0 && self.rq_pending_total() > 0 } else { self.pending.keys().next().map_or(false, |h| h * 3600 <= self.now) };
        let relay_only = matured && self.p.redemption_bound == RedemptionBound::RelayOnly;
        let open = self.res;
        let cause = if matured { "redemption" } else { "time" };
        let after = move |m: &mut Market| -> Res {
            if cont {
                if slice > 0 {
                    m.pool_payout(Some(slice));
                }
            } else if daily {
                for _ in 0..moments {
                    m.daily_moment();
                }
            } else {
                m.pay_redemptions(open);
            }
            Ok(())
        };
        // What the bounds alone would cover, to name the levels the debt limit alone covers.
        let usual: Option<Vec<(usize, i32)>> = if self.p.limit_cover && self.p.debt_limit_ppm > 0 {
            let mut t = self.clone();
            t.plan(cause, None, relay_only, false, &after).expect("the time step is never refused");
            Some(t.events.iter().filter_map(|e| if let Event::Batch(b) = e { Some(b.levels.iter().map(|l| (b.side, l.tick)).collect::<Vec<_>>()) } else { None }).flatten().collect())
        } else {
            None
        };
        if self.r4() {
            self.r4_covers(cause, &after).expect("the time step is never refused");
        } else {
            self.plan(cause, None, relay_only, self.p.limit_cover, &after).expect("the time step is never refused");
        }
        if let Some(usual) = usual {
            let extra: Vec<Event> = self.events.iter().filter_map(|e| if let Event::Batch(b) = e { Some(b.levels.iter().filter(|l| !usual.contains(&(b.side, l.tick))).map(|l| Event::LimitCover { side: b.side, tick: l.tick, debt: l.debt }).collect::<Vec<_>>()) } else { None }).flatten().collect();
            self.events.extend(extra);
        }
        if self.p.rate_after_covers {
            for d in 0..2 {
                self.rate_steps(d);
            }
        }
    }

    // ---------------------------------------------------------------- the batch

    /// Cover the named ratio levels, whole, as one batch per side.
    fn cover(&mut self, sets: &[Vec<i32>; 2], cause: &'static str, displacer: Option<Acct>) -> Res {
        if sets[0].is_empty() && sets[1].is_empty() {
            return Ok(());
        }
        let mut det = Detached::default();
        self.detach(sets, &mut det);
        self.settle(det, cause, displacer)
    }
    /// Take levels out of the debt pool with their debt as it stands.
    fn detach(&mut self, sets: &[Vec<i32>; 2], into: &mut Detached) {
        let Detached { sides, want } = into;
        for d in 0..2 {
            let (sd0, sh0) = (self.debt[d].sd, self.debt[d].shares);
            let mut ticks = sets[d].clone();
            ticks.sort();
            for t in ticks {
                let db = &mut self.debt[d];
                let lvl = db.levels.remove(&t).expect("a level in the batch exists");
                let mut removed = muldiv_ceil(lvl.units, sd0, sh0).min(db.sd);
                db.shares -= lvl.units;
                if db.shares == 0 {
                    removed = db.sd;
                }
                db.sd -= removed;
                let debt = ceil_atoms(removed);
                let members = lvl.members.iter().map(|m| (*m, db.pos[*m].take().unwrap().units)).collect();
                self.residual[d] += fp(debt) - removed;
                want[d] += debt;
                sides[d].push(Lv { tick: t, units: lvl.units, locked: lvl.locked, members, debt });
            }
        }
    }
    /// Buy the detached levels' debt as one batch per side and settle them.
    fn settle(&mut self, det: Detached, cause: &'static str, displacer: Option<Acct>) -> Res {
        let Detached { sides, want } = det;
        let spot = self.charge_spot.unwrap_or(self.res);
        // Both sides at once: cross the two covers at the opening spot.
        let mut cross = [0u64; 2];
        if self.p.side_rule == SideRule::Crossed && want[0] > 0 && want[1] > 0 {
            let q_of_b = muldiv(want[BASE] as u128, spot[QUOTE] as u128, spot[BASE] as u128) as u64;
            if want[QUOTE] <= q_of_b {
                cross[QUOTE] = want[QUOTE];
                cross[BASE] = muldiv(want[QUOTE] as u128, spot[BASE] as u128, spot[QUOTE] as u128) as u64;
            } else {
                cross[BASE] = want[BASE];
                cross[QUOTE] = q_of_b;
            }
        }
        let order = if self.p.side_rule == SideRule::BaseFirst { [BASE, QUOTE] } else { [QUOTE, BASE] };
        let mut sold = [0u64; 2];
        let mut fees = [0u64; 2];
        let mut stats = [(0u64, 0u64, 0u64, 0u64, 0u64); 2];
        for d in order {
            if want[d] == 0 {
                continue;
            }
            let l0 = self.lq();
            let (paid, got, fr, fo, fills) = self.buy_exact(d, want[d] - cross[d]);
            self.nc_note(d, l0);
            // The cover's market order is a taker: its fee comes on top.
            fees[d] = self.fee_on(paid + if self.p.fee_on_crossed { cross[1 - d] } else { 0 });
            self.fees[1 - d] += fp(fees[d]);
            sold[d] = paid + cross[1 - d] + fees[d];
            let written_off = want[d] - cross[d] - got;
            stats[d] = (got + cross[d], fr, fo, written_off, fills);
            if written_off > 0 {
                self.loss[d] += fp(written_off);
                self.events.push(Event::Loss { token: d, amount: written_off, side: d, why: "the market could not supply the cover", bearer: "relay equity" });
            }
        }
        for d in 0..2 {
            if sides[d].is_empty() {
                continue;
            }
            let c = 1 - d;
            let mut levels = vec![];
            let mut collected = 0u64;
            for lv in &sides[d] {
                // Displaced: charged spot as it stood. Otherwise the batch's one price.
                let charge = if displacer.is_some() {
                    let fee_part = if self.p.displacer_pays_cover_fee { 0 } else { muldiv_ceil(lv.debt as u128, fees[d] as u128, want[d] as u128) as u64 };
                    // Never more than the cover in fact cost (orders can be cheaper than the relay's spot).
                    (muldiv_ceil(lv.debt as u128, spot[c] as u128, spot[d] as u128) as u64 + fee_part).min(muldiv_ceil(lv.debt as u128, sold[d] as u128, want[d] as u128) as u64)
                } else {
                    muldiv_ceil(lv.debt as u128, sold[d] as u128, want[d] as u128) as u64
                };
                let pay = charge.min(lv.locked);
                // Rules r4: the penalty, from what the cover leaves, to relay equity.
                let penalty = if self.r4() { (ceil_div(charge as u128 * self.p.penalty_ppm as u128, PPM) as u64).min(lv.locked - pay) } else { 0 };
                self.penalty[c] += fp(penalty);
                let (short, surplus) = (charge - pay, lv.locked - pay - penalty);
                let mut given = 0u64;
                for (m, u) in &lv.members {
                    let part = muldiv(surplus as u128, *u, lv.units) as u64;
                    self.wallet[*m][c] += part;
                    given += part;
                }
                self.cash[c] -= given as i128;
                self.surplus_dust[c] += fp(surplus - given);
                if short > 0 {
                    self.loss[c] += fp(short);
                    self.events.push(Event::Loss { token: c, amount: short, side: d, why: "a level's collateral did not pay its cover", bearer: "relay equity" });
                }
                collected += charge;
                levels.push(BatchLevel { tick: lv.tick, units: lv.units, debt: lv.debt, collateral: lv.locked, charge, surplus, shortfall: short, penalty });
            }
            let mut owed = 0;
            if collected < sold[d] {
                owed = sold[d] - collected;
                let a = displacer.expect("only a displaced batch is charged less than it cost");
                if self.wallet[a][c] < owed {
                    return no("displacer cannot pay for the covers its action causes");
                }
                self.wallet[a][c] -= owed;
                self.cash[c] += owed as i128;
            }
            self.residual[c] += fp(collected + owed - sold[d]);
            let (bought, fr, fo, written_off, fills) = stats[d];
            // What integer rounding alone can cost a batch, in collateral
            // atoms: each level's debt and charge round up once, each fill
            // and the fee round up once, and an atom of debt costs the
            // batch's price in collateral.
            let dust_allowance = (levels.len() as u64 + fills + 3) * (1 + ceil_div(sold[d] as u128, bought.max(1) as u128) as u64);
            let short: u64 = levels.iter().map(|l| l.shortfall).sum();
            if written_off == 0 && short <= dust_allowance {
                self.dust_lost[c] += fp(short);
            }
            self.events.push(Event::Batch(Batch {
                cause,
                side: d,
                levels,
                sold: sold[d],
                bought,
                from_relay: fr,
                from_orders: fo,
                crossed: cross[d],
                written_off,
                charged: collected,
                dust_allowance,
                fee: fees[d],
                displacer,
                displacer_paid: owed,
                partial_ppm: 0,
                moved: vec![],
            }));
        }
        Ok(())
    }

    // ---------------------------------------------------------------- partial cover

    /// Cover the fraction `num/den` of each named ratio level of side `d`,
    /// pro rata over its members, as one batch at one price. What is left
    /// of a level keeps the collateral not charged and is placed at the
    /// highest grid level every member's part of it can lock (the ratio is
    /// rounded DOWN to the grid; the difference goes back to the members);
    /// it merges into whatever level it lands on. Refused, with the state
    /// to be thrown away by the caller, when a level could not pay or the
    /// cover would lower its ratio (such a level must be covered whole).
    ///
    /// `quiet` is for the planner only: the debt is taken out at spot with
    /// no purchase, to ask what cover a price move calls for with the
    /// cover's own price impact left out. A quiet state is never kept.
    fn cover_part(&mut self, d: usize, ticks: &[i32], num: u64, den: u64, cause: &'static str, displacer: Option<Acct>, quiet: bool) -> Res {
        if num >= den && !quiet {
            let mut sets: [Vec<i32>; 2] = [vec![], vec![]];
            sets[d] = ticks.to_vec();
            return self.cover(&sets, cause, displacer);
        }
        struct Part {
            tick: i32,
            units: u128,
            locked: u64,
            members: Vec<(Acct, u128, u128)>,
            covered: u128,
            debt: u64,
        }
        let c = 1 - d;
        let spot = self.charge_spot.unwrap_or(self.res);
        let (sd0, sh0) = (self.debt[d].sd, self.debt[d].shares);
        let mut parts = vec![];
        let mut want = 0u64;
        for &t in ticks {
            let Some(lvl) = self.debt[d].levels.remove(&t) else { return no("partial: no such level") };
            let db = &mut self.debt[d];
            let mut members = vec![];
            let mut covered = 0u128;
            for m in &lvl.members {
                let u = db.pos[*m].take().unwrap().units;
                let uc = muldiv(u, num.min(den) as u128, den as u128);
                covered += uc;
                members.push((*m, u, uc));
            }
            if covered == 0 {
                return no("partial: nothing to cover");
            }
            let mut removed = muldiv_ceil(covered, sd0, sh0).min(db.sd);
            db.shares -= covered;
            if db.shares == 0 {
                removed = db.sd;
            }
            db.sd -= removed;
            let debt = ceil_atoms(removed);
            self.residual[d] += fp(debt) - removed;
            want += debt;
            parts.push(Part { tick: t, units: lvl.units, locked: lvl.locked, members, covered, debt });
        }
        let at_spot = |debt: u64| muldiv_ceil(debt as u128, spot[c] as u128, spot[d] as u128) as u64;
        let (mut fr, mut fo, mut fills, mut fee) = (0u64, 0u64, 0u64, 0u64);
        let sold: u64;
        if quiet {
            sold = parts.iter().map(|p| at_spot(p.debt)).sum();
        } else {
            let (paid, got, r, o, n) = self.buy_exact(d, want);
            if got < want {
                return no("partial: the market cannot supply the cover");
            }
            fee = self.fee_on(paid);
            self.fees[c] += fp(fee);
            sold = paid + fee;
            fr = r;
            fo = o;
            fills = n;
        }
        // Each level's charge and where its remainder lands.
        let mut plan = vec![];
        let mut collected = 0u64;
        let st = self.p.ratio_stride;
        for p in &parts {
            let fair = muldiv_ceil(p.debt as u128, sold as u128, want as u128) as u64;
            let charge = if displacer.is_some() {
                let fee_part = if self.p.displacer_pays_cover_fee { 0 } else { muldiv_ceil(p.debt as u128, fee as u128, want as u128) as u64 };
                (at_spot(p.debt) + fee_part).min(fair)
            } else {
                fair
            };
            if charge >= p.locked {
                return no("partial: the level cannot pay for the cover");
            }
            let rest = p.locked - charge;
            let fits = |j: i32| p.members.iter().all(|(_, u, uc)| self.locked_for(u - uc, j) as u128 <= muldiv(rest as u128, *u, p.units));
            let (mut lo, mut hi) = (-(self.p.ticks / st), self.p.ticks / st);
            if !fits(lo * st) {
                return no("partial: no grid level holds what is left");
            }
            while lo < hi {
                let mid = (lo + hi + 1).div_euclid(2);
                if fits(mid * st) {
                    lo = mid;
                } else {
                    hi = mid - 1;
                }
            }
            if lo * st < p.tick {
                return no("partial: the cover would lower the level's ratio");
            }
            collected += charge;
            plan.push((charge, rest, lo * st));
        }
        let mut levels = vec![];
        let mut moved = vec![];
        for (p, (charge, rest, to)) in parts.iter().zip(plan) {
            let mut given = 0u64;
            for (m, u, uc) in &p.members {
                let keep = u - uc;
                let share = muldiv(rest as u128, *u, p.units) as u64;
                let lock = if keep == 0 { 0 } else { self.locked_for(keep, to) };
                given += share;
                self.wallet[*m][c] += share - lock;
                self.cash[c] -= (share - lock) as i128;
                if keep > 0 {
                    let lvl = self.debt[d].levels.entry(to).or_default();
                    lvl.units += keep;
                    lvl.locked += lock;
                    lvl.members.insert(*m);
                    self.debt[d].pos[*m] = Some(Pos { level: to, units: keep });
                }
            }
            self.surplus_dust[c] += fp(rest - given);
            levels.push(BatchLevel { tick: p.tick, units: p.covered, debt: p.debt, collateral: p.locked, charge, surplus: rest, shortfall: 0, penalty: 0 });
            moved.push((p.tick, to));
        }
        let mut owed = 0;
        if collected < sold {
            owed = sold - collected;
            let Some(a) = displacer else { return no("partial: charges below the cost") };
            if !quiet {
                if self.wallet[a][c] < owed {
                    return no("displacer cannot pay for the covers its action causes");
                }
                self.wallet[a][c] -= owed;
                self.cash[c] += owed as i128;
            }
        }
        self.residual[c] += fp(collected + owed - sold);
        let dust_allowance = (levels.len() as u64 + fills + 3) * (1 + ceil_div(sold as u128, want.max(1) as u128) as u64);
        self.events.push(Event::Batch(Batch {
            cause,
            side: d,
            levels,
            sold,
            bought: want,
            from_relay: fr,
            from_orders: fo,
            crossed: 0,
            written_off: 0,
            charged: collected,
            dust_allowance,
            fee,
            displacer,
            displacer_paid: owed,
            partial_ppm: (num.min(den) as u128 * PPM / den as u128) as u32,
            moved,
        }));
        Ok(())
    }

    /// The least fraction (of `DEN`) for which `holds` is true, by
    /// bisection: at most 21 evaluations. `holds(DEN)` must be true.
    fn least_fraction(holds: &dyn Fn(u64) -> bool) -> u64 {
        let (mut lo, mut hi) = (0u64, Self::DEN);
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
    const DEN: u64 = 1 << 20;

    /// Minimum cover for a trade (the owner's direction, the author's
    /// reading, note section 0a). The trade has reached a level; `left` of
    /// it remains. Returns the market after "cover, then the rest of the
    /// trade", what the taker paid for crossings, and the rest's fill. None:
    /// the order stops at the level.
    ///
    /// The taker's side: the least fraction of the levels its price move
    /// would put under that keeps the maintenance bound true at the price
    /// the trade ends at, reckoned with the cover's own price impact left
    /// out. Beyond that (the cascade: what the cover's own price impact
    /// calls for) is on the margin: an ordinary batch at the covered's cost.
    fn minimum_cover_for_trade(&self, acct: Acct, s: usize, left: u64, amount: u64) -> Result<(Market, u64, [u64; 5]), &'static str> {
        let d = 1 - s;
        let mut t = self.clone();
        t.route(s, left).map_err(|e| e.0)?;
        let under = t.failing_levels(d, false);
        if under.is_empty() || !t.failing_levels(s, false).is_empty() {
            return Err("partial: the order puts a level of the other debt side under");
        }
        let quiet = |f: u64| {
            let mut t = self.clone();
            t.cover_part(d, &under, f, Self::DEN, "trade", None, true).is_ok() && t.route(s, left).is_ok() && t.failing(false).is_empty()
        };
        let f0 = if quiet(Self::DEN) { Self::least_fraction(&quiet) } else { Self::DEN };
        let payer = if self.p.partial_pay == PartialPay::TriggerPrice { Some(acct) } else { None };
        let mut m = self.clone();
        let from = m.events.len();
        m.cover_part(d, &under, f0, Self::DEN, "trade", payer, false).map_err(|e| e.0)?;
        // No more than the volume of the order.
        let sold: u64 = m.events[from..].iter().map(|e| if let Event::Batch(b) = e { b.sold } else { 0 }).sum();
        if sold > amount {
            return Err("partial: the minimum cover sells more collateral than the order's own volume");
        }
        for _ in 0..2 * self.p.max_ratio_levels + 4 {
            let mut t = m.clone();
            t.route(s, left).map_err(|e| e.0)?;
            if t.failing(false).is_empty() {
                break;
            }
            let bad: Vec<i32> = t.failing_levels(d, false).into_iter().filter(|j| m.debt[d].levels.contains_key(j)).collect();
            if bad.is_empty() {
                return Err("partial: the cascade leaves a level under that it cannot cover");
            }
            let works = |g: u64| {
                let mut t = m.clone();
                t.cover_part(d, &bad, g, Self::DEN, "cascade", None, false).is_ok() && t.route(s, left).is_ok() && t.failing(false).is_empty()
            };
            let g = if works(Self::DEN) { Self::least_fraction(&works) } else { Self::DEN };
            let mut next = m.clone();
            if next.cover_part(d, &bad, g, Self::DEN, "cascade", None, false).is_err() {
                // A level that cannot be covered in part is covered whole.
                next = m.clone();
                next.cover_part(d, &bad, Self::DEN, Self::DEN, "cascade", None, false).map_err(|e| e.0)?;
            }
            m = next;
        }
        let r = m.route(s, left).map_err(|e| e.0)?;
        if !m.failing(false).is_empty() {
            return Err("partial: the cover and its cascade do not restore the bound");
        }
        let crossing = m.events[from..].iter().map(|e| if let Event::Batch(b) = e { b.displacer_paid } else { 0 }).sum();
        Ok((m, crossing, r))
    }

    /// The variant `partial_small_fills`: the minimum cover could not be
    /// made. Cover the greatest fraction of the levels the order would put
    /// under whose collateral sold is no more than the order's own volume
    /// (rounded down; nothing if even the least cover is larger or cannot
    /// be made), then fill as much of the rest of the order as leaves
    /// every level at its bound, and stop. Returns the market, what the
    /// taker paid for the crossing, how much of `left` filled, and its fill.
    fn capped_cover_for_trade(&self, acct: Acct, s: usize, left: u64, amount: u64) -> Option<(Market, u64, u64, [u64; 5])> {
        let d = 1 - s;
        let mut t = self.clone();
        t.route(s, left).ok()?;
        let under = t.failing_levels(d, false);
        if under.is_empty() {
            return None;
        }
        let payer = if self.p.partial_pay == PartialPay::TriggerPrice { Some(acct) } else { None };
        let cover = |g: u64| -> Option<(Market, u64, u64)> {
            let mut m = self.clone();
            let from = m.events.len();
            m.cover_part(d, &under, g, Self::DEN, "trade", payer, false).ok()?;
            let (mut sold, mut paid) = (0, 0);
            for e in &m.events[from..] {
                if let Event::Batch(b) = e {
                    sold += b.sold;
                    paid += b.displacer_paid;
                }
            }
            Some((m, sold, paid))
        };
        // The greatest fraction that sells no more than the order's volume.
        let fits = |g: u64| cover(g).map_or(true, |c| c.1 <= amount);
        let (mut lo, mut hi) = (0u64, Self::DEN);
        if fits(hi) {
            lo = hi;
        }
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if fits(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let (mut m, paid) = match cover(lo) {
            Some((m, sold, paid)) if lo > 0 && sold <= amount => (m, paid),
            _ => (self.clone(), 0),
        };
        let safe = |m: &Market, a: u64| -> bool {
            let mut t = m.clone();
            a == 0 || (t.route(s, a).is_ok() && t.failing(false).is_empty())
        };
        let (mut lo, mut hi) = (0u64, left);
        if safe(&m, hi) {
            lo = hi;
        }
        while lo + 1 < hi {
            let mid = lo + (hi - lo) / 2;
            if safe(&m, mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        if lo == 0 {
            return None;
        }
        let r = m.route(s, lo).ok()?;
        Some((m, paid, lo, r))
    }

    /// Minimum cover inside the gap catch-up, where there is no taker (the
    /// model's own construction): at the virtual time a level reaches the
    /// maintenance bound, cover the least fraction of it that keeps the
    /// bound true to the END of the gap, at the covered's cost. False: the
    /// caller covers the level whole.
    fn minimum_cover_for_gap(&mut self, d: usize, levels: &[i32], left: u64) -> bool {
        let holds = |f: u64| {
            let mut t = self.clone();
            t.cover_part(d, levels, f, Self::DEN, "interest", None, false).is_ok() && {
                t.accrue(d, left);
                t.failing_levels(d, false).is_empty() && t.cannot_pay(d).is_empty()
            }
        };
        if !holds(Self::DEN - 1) {
            return false;
        }
        let mut f = Self::least_fraction(&|f| f == Self::DEN || holds(f));
        // A cover is at least the least order (else it is the whole level).
        if self.p.min_trade > 0 {
            let db = &self.debt[d];
            let debt: u128 = levels.iter().filter_map(|j| db.levels.get(j)).map(|l| ceil_atoms(muldiv_ceil(l.units, db.sd, db.shares)) as u128).sum();
            if debt > 0 {
                f = f.max(ceil_div(self.p.min_trade as u128 * Self::DEN as u128, debt).min(Self::DEN as u128) as u64);
            }
        }
        let mut t = self.clone();
        if f >= Self::DEN || t.cover_part(d, levels, f, Self::DEN, "interest", None, false).is_err() {
            return false;
        }
        *self = t;
        true
    }

    /// Run `after` with the covers it makes necessary done FIRST, from the
    /// state as it stood: add failing levels to the batch until none fails
    /// in the state after "batch, then the action".
    fn plan(&mut self, cause: &'static str, displacer: Option<Acct>, relay_only: bool, with_limit: bool, after: &dyn Fn(&mut Market) -> Res) -> Res {
        let base = self.clone();
        after(self)?;
        let mut fails = self.failing_with(relay_only, with_limit);
        if fails.is_empty() {
            return Ok(());
        }
        let mut sets: [Vec<i32>; 2] = [vec![], vec![]];
        loop {
            for (d, t) in fails {
                if !base.debt[d].levels.contains_key(&t) || sets[d].contains(&t) {
                    return no("the action leaves its own position below the maintenance bound");
                }
                sets[d].push(t);
            }
            let mut trial = base.clone();
            trial.cover(&sets, cause, displacer)?;
            after(&mut trial)?;
            fails = trial.failing_with(relay_only, with_limit);
            if fails.is_empty() {
                *self = trial;
                return Ok(());
            }
        }
    }

    // ---------------------------------------------------------------- actions

    fn act(&mut self, a: &Action, cancel_size: u64) -> Res {
        match *a {
            Action::NewBlock { .. } => unreachable!(),
            Action::Poke { .. } => Ok(()),
            Action::Trade { acct, sell, amount, min_out } => self.do_trade(acct, sell, amount, min_out),
            Action::Post { acct, hold, tick, amount } => self.do_post(acct, hold, tick, amount),
            Action::PostLend { .. } | Action::Move { .. } => no("only under rules r4"),
            Action::Cancel { acct, hold, tick } => self.do_cancel(acct, hold, tick, cancel_size),
            Action::Borrow { acct, debt, amount, level } => self.do_borrow(acct, debt, amount, level),
            Action::Repay { acct, debt, ppm } => self.do_repay(acct, debt, ppm),
            Action::SetLevel { acct, debt, level } => self.do_set_level(acct, debt, level),
            Action::AddEquity { acct, shares } => self.do_add_equity(acct, shares),
            Action::RequestRedeem { acct, shares } => self.do_request_redeem(acct, shares),
            Action::CancelRedeem { acct } => self.do_cancel_redeem(acct),
            Action::TransferShares { acct, to, shares } => {
                if shares == 0 || acct == to || self.eq[acct] < shares {
                    return no("shares: nothing to move");
                }
                self.eq[acct] -= shares;
                self.eq[to] += shares;
                self.events.push(Event::SharesMoved { acct, to, shares });
                Ok(())
            }
            Action::ClaimRedeemed { acct } => {
                let paid = self.rq_settle(acct);
                if paid == [0, 0] {
                    return no("redeem: nothing to claim");
                }
                self.events.push(Event::RedeemClaimed { acct, paid });
                Ok(())
            }
            Action::ClaimInterest { acct, token } => {
                let amount = (self.claims[acct][token] >> FP) as u64;
                if amount == 0 {
                    return no("interest: nothing to claim");
                }
                self.claims[acct][token] -= fp(amount);
                self.claims_paid[token] += amount as u128;
                self.wallet[acct][token] += amount;
                self.cash[token] -= amount as i128;
                self.events.push(Event::InterestClaimed { acct, token, amount });
                Ok(())
            }
        }
    }

    pub fn actor(a: &Action) -> Option<Acct> {
        match *a {
            Action::NewBlock { .. } => None,
            Action::Poke { acct }
            | Action::Trade { acct, .. }
            | Action::Post { acct, .. }
            | Action::Cancel { acct, .. }
            | Action::Borrow { acct, .. }
            | Action::Repay { acct, .. }
            | Action::SetLevel { acct, .. }
            | Action::AddEquity { acct, .. }
            | Action::RequestRedeem { acct, .. }
            | Action::CancelRedeem { acct }
            | Action::TransferShares { acct, .. }
            | Action::ClaimRedeemed { acct }
            | Action::PostLend { acct, .. }
            | Action::Move { acct, .. }
            | Action::ClaimInterest { acct, .. } => Some(acct),
        }
    }

    /// Apply one action. It applies in full or is refused; a refusal leaves
    /// the state exactly as it was (the time step included: a refused
    /// transaction keeps nothing).
    pub fn apply(&mut self, a: &Action) -> Res {
        self.events.clear();
        if let Action::NewBlock { dt } = *a {
            self.now += dt;
            self.block += 1;
            self.step_due = true;
            return Ok(());
        }
        let acct = Self::actor(a).unwrap();
        if acct >= self.names.len() {
            return no("no such account");
        }
        let snapshot = self.clone();
        if self.p.fuel > 0 {
            if self.wallet[acct][QUOTE] < self.p.fuel {
                return no("fuel: the sender cannot pay the action's fixed cost");
            }
            self.wallet[acct][QUOTE] -= self.p.fuel;
            self.fuel_sink += self.p.fuel;
        }
        if let Action::Trade { amount, .. } = *a {
            if amount < self.p.min_trade {
                *self = snapshot;
                return no("trade: below the least order");
            }
        }
        if self.r4() {
            let r = self.apply_r4(a);
            if r.is_err() {
                *self = snapshot;
            }
            return r;
        }
        self.step();
        let mut cancel_size = 0;
        let (cause, pays) = match *a {
            Action::Trade { .. } => ("trade", self.p.displacer_pays_trades),
            Action::Cancel { acct, hold, tick } => match self.order_size(acct, hold, tick) {
                Some(s) => {
                    cancel_size = s;
                    ("cancel", self.p.displacer_pays)
                }
                None => {
                    *self = snapshot;
                    return no("cancel: no such order");
                }
            },
            // The owner's rule, not a switch: a borrower pays for the covers it causes.
            Action::Borrow { .. } => ("borrow", true),
            Action::SetLevel { .. } => ("collateral", self.p.displacer_pays),
            _ => ("other", self.p.displacer_pays),
        };
        let displacer = if pays { Some(acct) } else { None };
        let a2 = a.clone();
        if let (Action::Trade { acct, sell, amount, min_out }, true) = (a, pays) {
            let r = self.do_trade_with_levels(*acct, *sell, *amount, *min_out);
            if r.is_err() {
                *self = snapshot;
            }
            return r;
        }
        let r = self.plan(cause, displacer, false, false, &move |m: &mut Market| m.act(&a2, cancel_size));
        if r.is_err() {
            *self = snapshot;
        }
        r
    }
}
