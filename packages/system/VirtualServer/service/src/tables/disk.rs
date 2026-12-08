//! # Disk reservations, the surge fee and the index
//!
//! gofractally/psibase#2445; the design book's `services/virtual-server.md`,
//! "Disk reservations and surge pricing" and the Index of "A market in the
//! future price of disk". The curve itself is in `capacity_limit_pricing`.
//!
//! An account's disk is four figures: bytes RESERVED (R: paid for, not
//! used), the COST BASIS they stand for (C), bytes PAID FOR (P: the net
//! bytes of stored rows the account itself paid for) and the COST IN USE
//! they stand for (U). COST FOLLOWS THE BYTES, from the reservation into
//! use and back, at the average each time; the price of the moment enters
//! only where bytes are bought from the curve. The movements:
//!
//! | Movement | R | P | C | U | Curve | Tokens |
//! |---|---|---|---|---|---|---|
//! | Reserve n (`buy_disk`) | +n | | + curve price | | n taken | payer pays curve price + surge |
//! | Use n, r of it from R, m beyond | -r | +n | - ceil(r C / R) | + that, + curve price of m | m taken | payer pays curve price of m + surge on m |
//! | Free c (c <= P) | +c | -c | + floor(c U / P) | - that | | none |
//! | Pool n (removed beyond P) | | | | | none | none: the bytes go to the pool |
//! | Redeem x = min(E, P), at the start of a transaction | +x | -x | + floor(x U / P) | - that | | none |
//! | Give back n (`sell_disk`) | -n | | - ceil(n C / R) | | n returned | payer gets min(share less fee, released); the rest of released is the fee receiver's |
//!
//! The first part of this file is arithmetic alone, with no state, so that
//! it is tested as it is; the second is the rows.

use crate::math_utils::PPM;
use crate::resource_type::ResourceType;
use crate::tables::capacity_limit_pricing::mul_div;
use crate::tables::rate_limit_pricing::time_to_rate_ppm;
use crate::tables::tables::*;
use crate::tx_cache::balance_cache;
use psibase::services::diff_adjust::Wrapper as DiffAdjust;
use psibase::services::nft::Wrapper as Nft;
use psibase::services::transact::Wrapper as Transact;
use psibase::services::virtual_server::{
    DiskAccount, DiskIndex, DiskParams, DISK_FREE, DISK_GIVE_BACK, DISK_POOLED, DISK_REDEEMED,
    DISK_RESERVE, DISK_RETURNED, DISK_USE_MARKET, DISK_USE_RESERVED, SURGE_FLOOR,
};
use psibase::{abort_message, AccountNumber, ServiceWrapper, StorageUsage, Table};
use std::cell::Cell;

// ---------------------------------------------------------------------
// Arithmetic
// ---------------------------------------------------------------------

/// How many points of the index's running sum are kept across its window.
pub const INDEX_POINTS: u32 = 16;

/// `average * (1 - 1/window)^blocks`, rounded down: an account's average
/// of bytes taken, `blocks` blocks after it was last brought up to date.
/// In 32-bit fixed point, by squaring: the same on every node.
pub fn decay(average: u64, blocks: u32, window: u32) -> u64 {
    if blocks == 0 || average == 0 {
        return average;
    }
    if window <= 1 || blocks as u64 >= window as u64 * 64 {
        return 0;
    }
    const ONE: u64 = 1 << 32;
    let mut base: u64 = ONE - ONE / window as u64;
    let mut factor: u64 = ONE;
    let mut n = blocks;
    while n > 0 {
        if n & 1 == 1 {
            factor = ((factor as u128 * base as u128) >> 32) as u64;
        }
        base = ((base as u128 * base as u128) >> 32) as u64;
        n >>= 1;
    }
    ((average as u128 * factor as u128) >> 32) as u64
}

/// The share of a reservation's cost basis that `bytes` of its `reserved`
/// bytes stand for, rounded up (all of it for all of them).
pub fn basis_share(bytes: u64, reserved: u64, cost_basis: u64) -> u64 {
    if bytes >= reserved {
        return cost_basis;
    }
    (bytes as u128 * cost_basis as u128).div_ceil(reserved as u128) as u64
}

/// The share of an account's cost in use that `bytes` of its `paid` bytes
/// paid for stand for, rounded down (all of it for all of them): what a
/// free or a redemption moves from the cost in use to the cost basis.
pub fn in_use_share(bytes: u64, paid: u64, cost_in_use: u64) -> u64 {
    if bytes >= paid {
        return cost_in_use;
    }
    (bytes as u128 * cost_in_use as u128 / paid as u128) as u64
}

/// The network surge fee on bytes whose curve price is `curve`:
/// `curve * (multiplier - floor) / floor`. Nothing at the floor.
pub fn network_surge(curve: u64, multiplier: u64) -> u64 {
    let over = multiplier.saturating_sub(SURGE_FLOOR);
    mul_div(curve as u128, over as u128, SURGE_FLOOR as u128).min(u64::MAX as u128) as u64
}

/// The network surge as parts per million of the curve's price.
pub fn network_surge_ppm(multiplier: u64) -> u64 {
    multiplier.saturating_sub(SURGE_FLOOR)
}

/// The account surge fee on `bytes` taken from the market whose curve
/// price is `curve`, by an account whose average stood at `average`
/// before them:
///
/// `curve * factor * E / allowance`
///
/// where `E` is the mean, over the bytes, of how far the average stood
/// above the allowance as each was taken: with `e0 = max(average -
/// allowance, 0)` and `e1 = max(average + bytes - allowance, 0)`, `E =
/// (e1^2 - e0^2) / (2 * bytes)`. So a byte taken while the average is at
/// the allowance pays nothing more, one taken at twice the allowance pays
/// `factor` of the curve's price more, and taking the same bytes in two
/// parts in one block costs what taking them in one does.
pub fn account_surge(curve: u64, bytes: u64, average: u64, allowance: u64, factor_ppm: u32) -> u64 {
    if bytes == 0 || allowance == 0 || factor_ppm == 0 {
        return 0;
    }
    let e0 = average.saturating_sub(allowance) as u128;
    let e1 = (average as u128 + bytes as u128).saturating_sub(allowance as u128);
    if e1 == 0 {
        return 0;
    }
    // (e1^2 - e0^2) = (e1 - e0)(e1 + e0); each under 2^65.
    let mean_excess = mul_div(e1 - e0, e1 + e0, 2 * bytes as u128);
    let scaled = mul_div(curve as u128, factor_ppm as u128, PPM);
    mul_div(scaled, mean_excess, allowance as u128).min(u64::MAX as u128) as u64
}

/// An account's own surge on its next byte, in parts per million of the
/// curve's price.
pub fn account_surge_ppm(average: u64, allowance: u64, factor_ppm: u32) -> u64 {
    if allowance == 0 {
        return 0;
    }
    let excess = average.saturating_sub(allowance) as u128;
    mul_div(excess, factor_ppm as u128, allowance as u128).min(u64::MAX as u128) as u64
}

/// What a give-back pays: `(to the account, to the fee receiver)`. The
/// account gets the lesser of the bytes' share of the cost basis less the
/// fee and what the curve released; the fee receiver the rest of what the
/// curve released.
pub fn give_back_split(share: u64, released: u64, fee_ppm: u32) -> (u64, u64) {
    let fee = (share as u128 * fee_ppm as u128).div_ceil(PPM) as u64;
    let paid = (share - fee.min(share)).min(released);
    (paid, released - paid)
}

/// The scale of the pool's running figure: pool bytes per byte paid for,
/// times 2^64.
pub const FIGURE_ONE: u128 = 1 << 64;

/// What a deposit of `bytes` adds to the pool's running figure when the
/// accounts have `sum_paid` bytes paid for between them. ROUNDED DOWN, and
/// each account's part is rounded down again (`accrues`): what accrues to
/// all accounts together is never more than was deposited, and the
/// difference (under a byte for each account each time its accrued bytes
/// are brought up to date) stays in the pool, no account's. Nothing is
/// carried from one deposit to the next: a remainder carried would be
/// divided twice, once in the figure and once more as a deposit.
pub fn divide(bytes: u64, sum_paid: u64) -> u128 {
    if sum_paid == 0 {
        return 0;
    }
    mul_div(bytes as u128, FIGURE_ONE, sum_paid as u128)
}

/// The pool bytes that accrue to an account with `paid` bytes paid for
/// while the figure rises by `rise`. Rounded down: against the account.
pub fn accrues(paid: u64, rise: u128) -> u64 {
    mul_div(paid as u128, rise, FIGURE_ONE).min(u64::MAX as u128) as u64
}

/// The price of taking bytes from the market, in its three parts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Price {
    pub curve: u64,
    pub network_surge: u64,
    pub account_surge: u64,
}

impl Price {
    pub fn surge(&self) -> u64 {
        self.network_surge.saturating_add(self.account_surge)
    }
    pub fn total(&self) -> u64 {
        self.curve.saturating_add(self.surge())
    }
}

// ---------------------------------------------------------------------
// Rows
// ---------------------------------------------------------------------

impl DiskAccountRow {
    pub fn get(account: AccountNumber) -> Option<Self> {
        crate::db::read::<DiskAccountTable, _>().get_index_pk().get(&account)
    }

    /// [DB WRITE] Allocates when the row is new (256 billed bytes, once
    /// per account); keeps its size otherwise.
    fn put(&self) {
        crate::db::write::<DiskAccountTable, _>().put(self).unwrap();
    }

    /// The account's average of bytes taken, brought up to `block`.
    pub fn taken_at(&self, block: u32, window: u32) -> u64 {
        decay(self.taken, block.saturating_sub(self.last_block), window)
    }

    /// The pool bytes accrued to the account, brought up to the pool's
    /// figure as it is.
    pub fn accrued_at(&self, pool: &DiskPool) -> u64 {
        self.accrued.saturating_add(accrues(self.paid, pool.figure.wrapping_sub(self.reading)))
    }

    /// Brings `accrued` up to the pool's figure. To be done before the
    /// account's bytes paid for change.
    fn accrue(&mut self, pool: &DiskPool) {
        self.accrued = self.accrued_at(pool);
        self.reading = pool.figure;
    }

    pub fn told(&self, pool: &DiskPool) -> DiskAccount {
        DiskAccount {
            reserved: self.reserved,
            paid: self.paid,
            cost_basis: self.cost_basis,
            cost_in_use: self.cost_in_use,
            accrued: self.accrued_at(pool),
            taken: self.taken,
            last_block: self.last_block,
        }
    }
}

impl DiskPool {
    pub fn get() -> Self {
        crate::db::read::<DiskPoolTable, _>().get_index_pk().get(&()).unwrap_or_default()
    }

    /// [DB WRITE] The row is made at `init`; its fields are fixed-size.
    pub(crate) fn put(&self) {
        crate::db::write::<DiskPoolTable, _>().put(self).unwrap();
    }

    /// Divides `bytes` (already among the pool's) among accounts whose
    /// bytes paid for sum to `among`.
    fn divide(&mut self, bytes: u64, among: u64) {
        self.figure = self.figure.wrapping_add(divide(bytes, among));
    }

    /// Takes `bytes` out.
    fn take(&mut self, bytes: u64) {
        self.bytes -= bytes.min(self.bytes);
    }
}

impl DiskSurge {
    pub fn get() -> Option<Self> {
        crate::db::read::<DiskSurgeTable, _>().get_index_pk().get(&())
    }

    pub fn get_assert() -> Self {
        Self::get().expect("disk surge not initialized")
    }

    /// [DB WRITE] No allocation: the row exists and its fields are fixed-size.
    fn put(&self) {
        crate::db::write::<DiskSurgeTable, _>().put(self).unwrap();
    }

    /// Makes the row and its controller in `diff-adj`: the same one CPU
    /// and network are priced by, on the network's rate of taking disk.
    /// Its value is the surge MULTIPLIER, whose floor is `SURGE_FLOOR`
    /// (no fee).
    pub fn initialize(params: &DiskParams, block: u32) {
        const WINDOW_SECONDS: u32 = 1;
        let diff_adjust_id = DiffAdjust::call().create(
            SURGE_FLOOR,
            WINDOW_SECONDS,
            params.surge_idle_ppm,
            params.surge_congested_ppm,
            SURGE_FLOOR,
            time_to_rate_ppm(params.surge_doubling_sec),
            time_to_rate_ppm(params.surge_halving_sec),
        );
        Nft::call().debit(diff_adjust_id, "".into());
        let mut row = DiskSurge {
            block,
            taken: 0,
            avg_taken: 0,
            multiplier: SURGE_FLOOR,
            diff_adjust_id,
            cumulative: 0,
            ..Default::default()
        };
        row.set_params(params);
        row.put();
        crate::db::write::<IndexPointsTable, _>()
            .put(&IndexPoints { points: vec![IndexPoint { block, cumulative: 0 }] })
            .unwrap();
    }

    /// THE INDEX STARTS AGAIN HERE: the points of its running sum are
    /// dropped and one is set at this block. For a change that moves the
    /// whole scale of the price at a stroke: the budget is the largest
    /// 64-bit amount until `init_billing` names the token, and the price
    /// before that is some tens of thousands of times the price after;
    /// averaged in, it would be the index for a whole window.
    pub fn restart_index() {
        let Some(row) = Self::get() else {
            return;
        };
        crate::db::write::<IndexPointsTable, _>()
            .put(&IndexPoints { points: vec![IndexPoint { block: row.block, cumulative: row.cumulative }] })
            .unwrap();
    }

    fn set_params(&mut self, params: &DiskParams) {
        self.target_rate = params.surge_target_rate;
        self.blocks_avg = params.surge_blocks_avg;
        self.idle_ppm = params.surge_idle_ppm;
        self.congested_ppm = params.surge_congested_ppm;
        self.doubling_sec = params.surge_doubling_sec;
        self.halving_sec = params.surge_halving_sec;
        self.acct_window_blocks = params.acct_window_blocks;
        self.acct_allowance = params.acct_allowance;
        self.acct_factor_ppm = params.acct_factor_ppm;
        self.index_window_blocks = params.index_window_blocks;
    }

    /// Once a block, at its start: the block before enters the average,
    /// the average is given to the controller, and the spot price joins
    /// the index's running sum. Returns the row as written.
    ///
    /// The multiplier kept is what the controller answers BEFORE it takes
    /// this block's figure in (one call, not two): a rush in block N is
    /// averaged at the start of N + 1 and shows in the fee from N + 2.
    pub fn new_block(block: u32, spot: u64) -> Self {
        let mut row = Self::get_assert();
        let n = row.blocks_avg.max(1) as u128;
        let sample = row.taken.max(0) as u128;
        row.avg_taken = ((sample + (n - 1) * row.avg_taken as u128) / n) as u64;
        let ppm = if row.target_rate == 0 {
            0
        } else {
            mul_div(row.avg_taken as u128, PPM, row.target_rate as u128).min(u32::MAX as u128) as u32
        };
        row.multiplier = DiffAdjust::call().increment(row.diff_adjust_id, ppm).max(SURGE_FLOOR);
        row.taken = 0;
        let blocks = block.saturating_sub(row.block).max(1);
        row.cumulative = row.cumulative.wrapping_add((spot as u64).wrapping_mul(blocks as u64));
        row.block = block;
        row.put();
        row.keep_index_point();
        row
    }

    /// Adds a point of the running sum every sixteenth of the window and
    /// drops those the window has left behind (one is kept at or beyond
    /// its far end, so that the window is always covered).
    fn keep_index_point(&self) {
        let table = crate::db::write::<IndexPointsTable, _>();
        let mut row = table.get_index_pk().get(&()).unwrap_or_default();
        let step = (self.index_window_blocks / INDEX_POINTS).max(1);
        let due = row.points.last().is_none_or(|last| self.block.saturating_sub(last.block) >= step);
        if !due {
            return;
        }
        row.points.push(IndexPoint { block: self.block, cumulative: self.cumulative });
        let far = self.block.saturating_sub(self.index_window_blocks);
        while row.points.len() > 1 && row.points[1].block <= far {
            row.points.remove(0);
        }
        table.put(&row).unwrap();
    }

    /// The index: the spot price averaged over the trailing window, from
    /// the oldest point kept that the window still holds (on a chain, or
    /// an index, younger than the window: from its first point, over the
    /// blocks there are; with no block yet: the spot price).
    pub fn index(&self, spot: u64) -> DiskIndex {
        let points = crate::db::read::<IndexPointsTable, _>().get_index_pk().get(&()).unwrap_or_default();
        let far = self.block.saturating_sub(self.index_window_blocks);
        let from = points
            .points
            .iter()
            .find(|p| p.block >= far)
            .or(points.points.last())
            .copied();
        let index = match from {
            Some(p) if self.block > p.block => {
                self.cumulative.wrapping_sub(p.cumulative) / (self.block - p.block) as u64
            }
            _ => spot,
        };
        DiskIndex {
            index,
            spot,
            cumulative: self.cumulative,
            block: self.block,
            window_blocks: self.index_window_blocks,
        }
    }
}

/// The parameters, from the two rows that hold them.
pub fn params() -> DiskParams {
    let pricing = CapacityPricing::get_assert(ResourceType::Disk);
    let surge = DiskSurge::get_assert();
    DiskParams {
        give_back_fee_ppm: pricing.give_back_fee_ppm,
        surge_target_rate: surge.target_rate,
        surge_blocks_avg: surge.blocks_avg,
        surge_idle_ppm: surge.idle_ppm,
        surge_congested_ppm: surge.congested_ppm,
        surge_doubling_sec: surge.doubling_sec,
        surge_halving_sec: surge.halving_sec,
        acct_window_blocks: surge.acct_window_blocks,
        acct_allowance: surge.acct_allowance,
        acct_factor_ppm: surge.acct_factor_ppm,
        index_window_blocks: surge.index_window_blocks,
    }
}

pub fn check_params(params: &DiskParams) {
    let ppm = PPM as u32;
    let check = |ok: bool, message: &str| {
        if !ok {
            abort_message(message);
        }
    };
    check(params.give_back_fee_ppm <= ppm, "give_back_fee_ppm is in parts per million: 0 to 1000000");
    check(params.surge_blocks_avg > 0, "surge_blocks_avg must be greater than 0");
    check(
        params.surge_idle_ppm < params.surge_congested_ppm,
        "surge_idle_ppm must be less than surge_congested_ppm",
    );
    check(params.surge_doubling_sec > 0, "surge_doubling_sec must be greater than 0");
    check(params.surge_halving_sec > 0, "surge_halving_sec must be greater than 0");
    check(params.acct_window_blocks > 0, "acct_window_blocks must be greater than 0");
    check(params.index_window_blocks > 0, "index_window_blocks must be greater than 0");
}

pub fn set_params(params: &DiskParams) {
    check_params(params);
    let mut pricing = CapacityPricing::get_assert(ResourceType::Disk);
    pricing.give_back_fee_ppm = params.give_back_fee_ppm;
    pricing.put();
    let mut surge = DiskSurge::get_assert();
    surge.set_params(params);
    surge.put();
    DiffAdjust::call().set_targets(surge.diff_adjust_id, params.surge_idle_ppm, params.surge_congested_ppm);
    DiffAdjust::call().set_ppm(
        surge.diff_adjust_id,
        time_to_rate_ppm(params.surge_doubling_sec),
        time_to_rate_ppm(params.surge_halving_sec),
    );
}

// ---------------------------------------------------------------------
// The movements
// ---------------------------------------------------------------------

thread_local! {
    /// What this transaction's disk movements collected for the fee
    /// receiver: surge fees, and what the curve released beyond what
    /// accounts were paid. Added to what it is owed at settlement.
    static FEES: Cell<u64> = const { Cell::new(0) };
}

fn add_fee(amount: u64) {
    FEES.with(|fees| fees.set(fees.get().saturating_add(amount)));
}

/// Takes what the transaction collected for the fee receiver.
pub fn drain_fees() -> u64 {
    FEES.with(|fees| fees.replace(0))
}

/// WHO A FREE CREDITS: the account whose reservation gains the bytes a
/// root action freed, and whose bytes paid for they are counted against.
/// As specified (VS-R25, VS-R36): the PAYER of the transaction, the
/// billable account, up to the bytes that account has itself paid for.
/// The rows may be another account's, or a service's; the node does not
/// record who paid for a row, so nothing else can be said here. This is
/// the one place that decides it.
fn free_beneficiary(payer: AccountNumber) -> AccountNumber {
    payer
}

/// The rows a transaction's disk movements work on, each read at most
/// once and written at most once.
pub struct Disk {
    pub pricing: CapacityPricing,
    pricing_before: CapacityPricing,
    surge: Option<(DiskSurge, DiskSurge)>,
    /// The account, its row as read (nothing: it has none), and whether
    /// it changed.
    account: Option<(DiskAccountRow, Option<DiskAccountRow>)>,
    /// The pool of freed bytes, and as it was read.
    pool: Option<(DiskPool, DiskPool)>,
    /// The row is being written inside a user's action: a new row is
    /// bracketed as the system's own.
    in_action: bool,
    /// The block being built and its time, read when the first movement
    /// is told.
    now: Option<(u32, u32)>,
}

impl Disk {
    pub fn open(pricing: CapacityPricing, in_action: bool) -> Self {
        Disk { pricing_before: pricing.clone(), pricing, surge: None, account: None, pool: None, in_action, now: None }
    }

    fn surge(&mut self) -> &mut DiskSurge {
        if self.surge.is_none() {
            let row = DiskSurge::get_assert();
            self.surge = Some((row.clone(), row));
        }
        &mut self.surge.as_mut().unwrap().0
    }

    fn pool(&mut self) -> &mut DiskPool {
        if self.pool.is_none() {
            let row = DiskPool::get();
            self.pool = Some((row.clone(), row));
        }
        &mut self.pool.as_mut().unwrap().0
    }

    /// The account's bytes paid for change by `delta`: its accrued bytes
    /// are brought up to date first, the sum of all bytes paid for
    /// follows, and what is then accrued to it beyond its bytes paid for
    /// is deposited again.
    fn paid_changes(&mut self, account: AccountNumber, delta: i128) {
        let pool = self.pool().clone();
        let row = self.account(account);
        row.accrue(&pool);
        let paid = (row.paid as i128 + delta).clamp(0, u64::MAX as i128) as u64;
        let change = paid as i128 - row.paid as i128;
        row.paid = paid;
        let pool = self.pool();
        pool.sum_paid = (pool.sum_paid as i128 + change).clamp(0, u64::MAX as i128) as u64;
        self.deposit_again(account);
    }

    /// ACCRUED BEYOND BYTES PAID FOR: the difference is deposited again
    /// and divided among the others. With no other account that has paid
    /// for a byte, it returns to the curve.
    fn deposit_again(&mut self, account: AccountNumber) {
        let row = self.account(account).clone();
        if row.accrued <= row.paid {
            return;
        }
        let excess = row.accrued - row.paid;
        let others = self.pool().sum_paid.saturating_sub(row.paid);
        if others == 0 {
            self.pool().take(excess);
            self.pricing.reserved = self.pricing.reserved.saturating_sub(excess);
            self.account(account).accrued = row.paid;
            self.return_to_market(account, excess);
            return;
        }
        let pool = self.pool();
        pool.divide(excess, others);
        let figure = pool.figure;
        let row = self.account(account);
        row.accrued = row.paid;
        // (It has no part in what it gave up.)
        row.reading = figure;
    }

    /// REDEEM, at the start of a transaction, for its payer: x = min(E,
    /// P) bytes of the pool become the account's reserved bytes and come
    /// off its bytes paid for, AS A FREE OF x OF ITS OWN BYTES IS, the
    /// bytes coming from the pool: at the account's own average cost in
    /// use. No tokens move and the curve is not touched. Returns x.
    pub fn redeem(&mut self, account: AccountNumber) -> u64 {
        let pool = self.pool().clone();
        let row = self.account(account);
        if row.paid == 0 && row.accrued == 0 {
            return 0;
        }
        let x = row.accrued_at(&pool).min(row.paid);
        if x == 0 {
            return 0;
        }
        row.accrue(&pool);
        row.accrued -= x;
        self.pool().take(x);
        let share = self.credit(account, x);
        // (The pool's bytes are counted with the reserved ones in the
        // pricing row: allocated and not stored. Nothing changes there.)
        self.told(account, DISK_REDEEMED, x, 0, Price::default(), Self::signed(share));
        x
    }

    /// What the start of the account's next transaction would redeem.
    pub fn redeemable(&mut self, account: AccountNumber) -> u64 {
        let pool = self.pool().clone();
        let row = self.account(account);
        row.accrued_at(&pool).min(row.paid)
    }

    fn account(&mut self, account: AccountNumber) -> &mut DiskAccountRow {
        if self.account.as_ref().is_none_or(|(row, _)| row.account != account) {
            // (One account per `Disk`: the payer, or the sender of
            // `buy_disk` / `sell_disk`.)
            assert!(self.account.is_none(), "one disk account at a time");
            let read = DiskAccountRow::get(account);
            let row = read.clone().unwrap_or(DiskAccountRow { account, ..Default::default() });
            self.account = Some((row, read));
        }
        &mut self.account.as_mut().unwrap().0
    }

    /// What taking `bytes` from the market costs `account` now, in its
    /// three parts. Reads; changes nothing.
    pub fn price(&mut self, account: AccountNumber, bytes: u64) -> Price {
        let curve = self.pricing.cost_of(bytes);
        let surge = self.surge().clone();
        let average = self.account(account).taken_at(surge.block, surge.acct_window_blocks);
        Price {
            curve,
            network_surge: network_surge(curve, surge.multiplier),
            account_surge: account_surge(curve, bytes, average, surge.acct_allowance, surge.acct_factor_ppm),
        }
    }

    /// Bytes leave the market for `account`, which pays. Returns the price.
    fn take(&mut self, account: AccountNumber, bytes: u64) -> Price {
        let price = self.price(account, bytes);
        let taken = self.pricing.take(bytes);
        debug_assert_eq!(taken, price.curve);
        let surge = self.surge();
        surge.taken = surge.taken.saturating_add(bytes as i64);
        let (block, window) = (surge.block, surge.acct_window_blocks);
        let row = self.account(account);
        row.taken = row.taken_at(block, window).saturating_add(bytes);
        row.last_block = block;
        add_fee(price.surge());
        price
    }

    fn told(&mut self, account: AccountNumber, kind: u8, bytes: u64, tokens: i64, price: Price, basis_delta: i64) {
        let spot = self.pricing.spot();
        let (block, time) = *self.now.get_or_insert_with(crate::db::now);
        let row = self.account(account).clone();
        crate::Wrapper::emit().history().disk_moved(
            account,
            kind,
            bytes,
            tokens,
            price.curve,
            price.network_surge,
            price.account_surge,
            basis_delta,
            row.reserved,
            row.paid,
            row.cost_basis,
            spot,
            block,
            time,
        );
    }

    fn signed(amount: u64) -> i64 {
        i64::try_from(amount).unwrap_or_else(|_| abort_message("disk amount overflow"))
    }

    /// RESERVE.
    pub fn reserve(&mut self, account: AccountNumber, bytes: u64) -> Price {
        let price = self.take(account, bytes);
        self.pricing.reserved += bytes;
        let row = self.account(account);
        row.reserved += bytes;
        row.cost_basis = row.cost_basis.saturating_add(price.curve);
        self.told(account, DISK_RESERVE, bytes, Self::signed(price.total()), price, Self::signed(price.curve));
        price
    }

    /// GIVE BACK. Returns what the account is paid.
    pub fn give_back(&mut self, account: AccountNumber, bytes: u64) -> u64 {
        let fee_ppm = self.pricing.give_back_fee_ppm;
        let row = self.account(account).clone();
        if bytes > row.reserved {
            abort_message("sell_disk: more than the account has reserved");
        }
        let share = basis_share(bytes, row.reserved, row.cost_basis);
        let (returned, released) = self.pricing.give_back(bytes);
        debug_assert_eq!(returned, bytes);
        self.pricing.reserved -= bytes;
        let (paid, fee) = give_back_split(share, released, fee_ppm);
        let row = self.account(account);
        row.reserved -= bytes;
        row.cost_basis -= share;
        let surge = self.surge();
        surge.taken = surge.taken.saturating_sub(bytes as i64);
        add_fee(fee);
        self.told(
            account,
            DISK_GIVE_BACK,
            bytes,
            -Self::signed(paid),
            Price { curve: released, ..Default::default() },
            -Self::signed(share),
        );
        paid
    }

    /// What giving `bytes` back would pay `account` now: `(bytes that
    /// would be given back, paid, to the fee receiver)`. Changes nothing.
    pub fn give_back_quote(&mut self, account: AccountNumber, bytes: u64) -> (u64, u64, u64) {
        let row = self.account(account).clone();
        let bytes = bytes.min(row.reserved);
        if bytes == 0 {
            return (0, 0, 0);
        }
        let share = basis_share(bytes, row.reserved, row.cost_basis);
        let released = self.pricing.release_of(bytes);
        let (paid, fee) = give_back_split(share, released, self.pricing.give_back_fee_ppm);
        (bytes, paid, fee)
    }

    /// ONE ROOT ACTION'S STORAGE, settled for `payer`: `added` bytes and
    /// `removed` bytes. Returns what the payer is charged.
    ///
    /// 1. Of the bytes removed, `c = min(removed, P)` are the payer's own.
    /// 2. The other `removed - c` go to THE POOL and are divided among all accounts in
    ///    proportion to their bytes paid for. (Cancelling them against
    ///    what the action adds would let rows another account paid for
    ///    cover what the payer stores: disk taken outside the market.)
    /// 3. `added - c` above zero is a USE: from the reservation first,
    ///    then from the market. Below zero it is a FREE into the
    ///    reservation of `free_beneficiary`.
    pub fn settle_root_action(&mut self, payer: AccountNumber, added: u64, removed: u64) -> u64 {
        if added == 0 && removed == 0 {
            return 0;
        }
        let own = removed.min(self.account(free_beneficiary(payer)).paid);
        // The payer's own movement first, so that the pool is divided
        // among the bytes paid for as the root action leaves them.
        let charge = if added > own {
            self.use_disk(payer, added - own)
        } else {
            if added < own {
                self.free(free_beneficiary(payer), own - added);
            }
            0
        };
        if removed > own {
            self.to_pool(payer, removed - own);
        }
        charge
    }

    /// DEPOSIT: bytes removed beyond what their payer had paid for go to
    /// the pool and are divided at once. The curve is
    /// not touched, no tokens move, nothing enters the surge measure.
    /// With no account that has paid for a byte, they return to the curve.
    fn to_pool(&mut self, payer: AccountNumber, bytes: u64) {
        // (No more than is stored: rows written under other cost
        // parameters than they are removed under can free bytes that
        // were never counted.)
        let bytes = bytes.min(self.pricing.used());
        if bytes == 0 {
            return;
        }
        if self.pool().sum_paid == 0 {
            self.return_to_market(payer, bytes);
            return;
        }
        // Allocated and not stored: counted with the reserved bytes.
        self.pricing.reserved = self.pricing.reserved.saturating_add(bytes);
        let pool = self.pool();
        pool.bytes = pool.bytes.saturating_add(bytes);
        let among = pool.sum_paid;
        pool.divide(bytes, among);
        self.told(payer, DISK_POOLED, bytes, 0, Price::default(), 0);
    }

    /// Bytes that are no account's, with no account to divide them among.
    fn return_to_market(&mut self, payer: AccountNumber, bytes: u64) {
        // (No more than is stored: rows written under other cost
        // parameters than they are removed under can free bytes that
        // were never counted.)
        let bytes = bytes.min(self.pricing.used());
        if bytes == 0 {
            return;
        }
        let (returned, released) = self.pricing.give_back(bytes);
        let surge = self.surge();
        surge.taken = surge.taken.saturating_sub(returned as i64);
        add_fee(released);
        self.told(payer, DISK_RETURNED, returned, 0, Price { curve: released, ..Default::default() }, 0);
    }

    fn use_disk(&mut self, payer: AccountNumber, bytes: u64) -> u64 {
        let row = self.account(payer).clone();
        let from_reservation = bytes.min(row.reserved);
        if from_reservation > 0 {
            let share = basis_share(from_reservation, row.reserved, row.cost_basis);
            self.pricing.reserved -= from_reservation;
            self.paid_changes(payer, from_reservation as i128);
            let row = self.account(payer);
            row.reserved -= from_reservation;
            row.cost_basis -= share;
            // Cost follows the bytes into use.
            row.cost_in_use = row.cost_in_use.saturating_add(share);
            self.told(payer, DISK_USE_RESERVED, from_reservation, 0, Price::default(), -Self::signed(share));
        }
        let from_market = bytes - from_reservation;
        if from_market == 0 {
            return 0;
        }
        let price = self.take(payer, from_market);
        self.paid_changes(payer, from_market as i128);
        // (The curve's price, never the surge fee.)
        let row = self.account(payer);
        row.cost_in_use = row.cost_in_use.saturating_add(price.curve);
        self.told(payer, DISK_USE_MARKET, from_market, Self::signed(price.total()), price, 0);
        price.total()
    }

    /// `bytes` of the account's bytes paid for become its reserved bytes,
    /// with their share of its cost in use: THE ONE PLACE A FREED BYTE IS
    /// VALUED, for a free and for a redemption alike. At the account's
    /// own average cost: the price of the moment does not enter. Returns
    /// the cost moved.
    fn credit(&mut self, account: AccountNumber, bytes: u64) -> u64 {
        let row = self.account(account).clone();
        let share = in_use_share(bytes, row.paid, row.cost_in_use);
        // (What is accrued beyond the bytes paid for that remain is
        // deposited again.)
        self.paid_changes(account, -(bytes as i128));
        let row = self.account(account);
        row.reserved = row.reserved.saturating_add(bytes);
        row.cost_in_use -= share;
        row.cost_basis = row.cost_basis.saturating_add(share);
        share
    }

    fn free(&mut self, account: AccountNumber, bytes: u64) {
        self.pricing.reserved = self.pricing.reserved.saturating_add(bytes);
        let value = self.credit(account, bytes);
        self.told(account, DISK_FREE, bytes, 0, Price::default(), Self::signed(value));
    }

    /// Writes what changed: each row once.
    ///
    /// [DB WRITE] The pricing and surge rows exist and keep their size. A
    /// disk account row is new once per account: 256 billed bytes, the
    /// system's own (inside an action it is bracketed so; at settlement
    /// everything is the system's).
    pub fn close(self) {
        if self.pricing != self.pricing_before {
            self.pricing.put();
        }
        if let Some((row, before)) = &self.surge {
            if row != before {
                row.put();
            }
        }
        if let Some((row, before)) = &self.pool {
            if row != before {
                row.put();
            }
        }
        if let Some((row, before)) = &self.account {
            if before.as_ref() != Some(row) && (before.is_some() || *row != DiskAccountRow { account: row.account, ..Default::default() }) {
                let new = before.is_none() && self.in_action;
                if new {
                    Transact::call().systemWrite(true);
                }
                row.put();
                if new {
                    Transact::call().systemWrite(false);
                }
            }
        }
    }
}

impl PartialEq for CapacityPricing {
    fn eq(&self, other: &Self) -> bool {
        self.remaining_capacity == other.remaining_capacity
            && self.max_reserve == other.max_reserve
            && self.max_capacity == other.max_capacity
            && self.curve_d == other.curve_d
            && self.collateral == other.collateral
            && self.reserved == other.reserved
            && self.unpaid == other.unpaid
            && self.give_back_fee_ppm == other.give_back_fee_ppm
    }
}

/// THE START OF A TRANSACTION, for its payer, before anything is charged:
/// what the pool of freed bytes has accrued to it is redeemed.
///
/// THIS RUNS IN EVERY BILLED TRANSACTION, so the common cases read as
/// little as they can and write nothing: an account with no disk account
/// row, or with no bytes paid for, costs ONE read (its row); one with
/// bytes paid for and nothing accrued costs TWO (its row and the pool).
/// Only when there is something to redeem are the pricing row read (for
/// the event's price) and the account and pool rows written.
pub fn redeem_at_start(account: AccountNumber) {
    let Some(row) = DiskAccountRow::get(account) else {
        return;
    };
    if row.paid == 0 {
        return;
    }
    let pool = DiskPool::get();
    if row.accrued_at(&pool).min(row.paid) == 0 {
        return;
    }
    let Some(pricing) = CapacityPricing::get(ResourceType::Disk) else {
        return;
    };
    let mut disk = Disk::open(pricing, false);
    disk.account = Some((row.clone(), Some(row)));
    disk.pool = Some((pool.clone(), pool));
    disk.redeem(account);
    disk.close();
}

/// `buy_disk`.
pub fn buy(token: psibase::services::token_types::TID, account: AccountNumber, bytes: u64) {
    if bytes == 0 {
        abort_message("buy_disk: no bytes");
    }
    let sub = crate::tx_cache::billable::get_sub(account);
    let mut disk = Disk::open(CapacityPricing::get_assert(ResourceType::Disk), true);
    let price = disk.reserve(account, bytes);
    disk.close();
    // The charge, and the check that the fuel covers it (its escrow is
    // taken first if its credit does not), after this service's own rows
    // are written: taking an escrow calls the token service.
    balance_cache::charge_disk_checked(token, account, sub, price.total());
}

/// `sell_disk`.
pub fn sell(account: AccountNumber, bytes: u64) {
    if bytes == 0 {
        abort_message("sell_disk: no bytes");
    }
    let sub = crate::tx_cache::billable::get_sub(account);
    let mut disk = Disk::open(CapacityPricing::get_assert(ResourceType::Disk), true);
    let paid = disk.give_back(account, bytes);
    disk.close();
    if paid > 0 {
        balance_cache::refund(account, sub, paid);
    }
}

/// The sum of what a transaction's root actions stored.
pub fn total(storage: &[StorageUsage]) -> StorageUsage {
    let mut whole = StorageUsage::default();
    for part in storage {
        whole.objectiveAdded = whole.objectiveAdded.saturating_add(part.objectiveAdded);
        whole.objectiveRemoved = whole.objectiveRemoved.saturating_add(part.objectiveRemoved);
        whole.writeOnlyAdded = whole.writeOnlyAdded.saturating_add(part.writeOnlyAdded);
        whole.writeOnlyRemoved = whole.writeOnlyRemoved.saturating_add(part.writeOnlyRemoved);
    }
    whole
}
