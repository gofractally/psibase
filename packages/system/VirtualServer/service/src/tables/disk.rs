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

use crate::adjuster::Adjuster;
use crate::math_utils::{add_or_fail, sub_or_fail, PPM};
use crate::resource_type::ResourceType;
use crate::tables::capacity_limit_pricing::mul_div;
use crate::tables::rate_limit_pricing::{time_to_rate_ppm, too_long};
use crate::tables::tables::*;
use crate::tx_cache::account;
use crate::tx_cache::balance_cache;
use psibase::services::virtual_server::{DiskAccount, DiskIndex, DiskParams, SURGE_FLOOR};
use psibase::{abort_message, AccountNumber, StorageUsage, Table, TimePointSec};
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
///
/// AT MOST `cost_basis`: fewer bytes than all stand for no more than all
/// of it, rounded up. So nothing is dropped where it is narrowed, and
/// taking it off the basis does not go below zero.
pub fn basis_share(bytes: u64, reserved: u64, cost_basis: u64) -> u64 {
    if bytes >= reserved {
        return cost_basis;
    }
    (bytes as u128 * cost_basis as u128).div_ceil(reserved as u128) as u64
}

/// The share of an account's cost in use that `bytes` of its `paid` bytes
/// paid for stand for, rounded down (all of it for all of them): what a
/// free or a redemption moves from the cost in use to the cost basis.
///
/// AT MOST `cost_in_use`, as `basis_share` is at most the basis.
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
    // (A CAP, NOT A FAILURE: no fee held at 2^64 - 1 is charged or kept,
    // the total it is part of fails, `Price::total`.)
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
    // (A CAP, NOT A FAILURE, as the network surge's: `Price::total`.)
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
///
/// (The fee is at most `share` and nothing is dropped where it is
/// narrowed: the rate is at most 1,000,000, `set_params`. `paid` is at
/// most `released`.)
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
    // (A CAP, NOT A FAILURE: this is read at the start of every billed
    // transaction, and no more of it is ever taken than the account's
    // bytes paid for, `redeem`.)
    mul_div(paid as u128, rise, FIGURE_ONE).min(u64::MAX as u128) as u64
}

/// What a price that does not fit 64 bits is refused as (`billed cost
/// overflow`), as every cost of a transaction is.
const COST: &str = "billed cost";

/// The price of taking bytes from the market, in its three parts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Price {
    pub curve: u64,
    pub network_surge: u64,
    pub account_surge: u64,
}

impl Price {
    /// The two surge fees together: what the fee receiver collects.
    /// MONEY, so a checked sum and never one held at the largest number
    /// (`billed cost overflow`).
    pub fn surge(&self) -> u64 {
        add_or_fail(self.network_surge, self.account_surge, COST)
    }
    /// What the bytes cost in all: what the payer is charged. Checked the
    /// same way.
    ///
    /// NO FEE HELD AT THE LARGEST NUMBER IS EVER CHARGED OR KEPT.
    /// `network_surge` and `account_surge` hold a fee that passes 64 bits
    /// at 2^64 - 1. Such a fee is on a curve price above 0 (a fee on a
    /// price of nothing is nothing), so this sum then passes 64 bits and
    /// fails; and whoever takes bytes at a price takes its total
    /// (`buy`, `use_disk`), in the transaction the fee was collected in.
    pub fn total(&self) -> u64 {
        add_or_fail(self.curve, self.surge(), COST)
    }
}

// ---------------------------------------------------------------------
// Rows
// ---------------------------------------------------------------------

impl DiskAccountRow {
    /// The account's row as the running transaction has it
    /// (`tx_cache::account`: read once); nothing: it has none.
    pub fn get(account: AccountNumber) -> Option<Self> {
        let row = account::get(account);
        (account::stored(account)
            || row
                != DiskAccountRow {
                    account,
                    ..Default::default()
                })
        .then_some(row)
    }

    /// The account's average of bytes taken, brought up to `block`.
    pub fn taken_at(&self, block: u32, window: u32) -> u64 {
        decay(self.taken, block.saturating_sub(self.last_block), window)
    }

    /// The pool bytes accrued to the account, brought up to the pool's
    /// figure as it is.
    pub fn accrued_at(&self, pool: &DiskPool) -> u64 {
        // (A CAP, NOT A FAILURE, for the reason at `accrues`.)
        self.accrued
            .saturating_add(accrues(self.paid, pool.figure.wrapping_sub(self.reading)))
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
    /// The pool, from the capacity pricing row it is kept in: one read
    /// of that row.
    pub fn get() -> Self {
        CapacityPricing::get(ResourceType::Disk)
            .map(|pricing| pricing.pool)
            .unwrap_or_default()
    }

    /// Divides `bytes` (already among the pool's) among accounts whose
    /// bytes paid for sum to `among`.
    fn divide(&mut self, bytes: u64, among: u64) {
        self.figure = self.figure.wrapping_add(divide(bytes, among));
    }

    /// Takes `bytes` out. NEVER HELD AT 0: taking more than the pool has
    /// fails in words (`disk accounting underflow`), as the bytes
    /// reserved in all do, which the pool's bytes are counted among.
    /// (On books that agree it cannot: what is taken is bytes accrued
    /// to an account, and all accounts' accrued bytes together are never
    /// more than the pool's, each share being rounded down, `divide`
    /// and `accrues`.)
    ///
    /// BOTH CALLERS LOOK FIRST, and do not come here for more than the
    /// pool has: no transaction asks for a redemption or for the return
    /// of an excess, so neither may fail one (`redeem_at_start`,
    /// `Disk::deposit_again`). The check stays for a caller that did
    /// not look.
    fn take(&mut self, bytes: u64) {
        self.bytes = sub_or_fail(self.bytes, bytes, WHAT);
    }
}

impl DiskSurge {
    /// The surge figures, from the capacity pricing row they are kept
    /// in: one read of that row.
    pub fn get() -> Option<Self> {
        CapacityPricing::get(ResourceType::Disk).map(|pricing| pricing.surge)
    }

    pub fn get_assert() -> Self {
        Self::get().expect("disk surge not initialized")
    }

    /// Makes the figures and their controller, an adjuster
    /// (`adjuster.rs`): the same kind CPU and network are priced by, on
    /// the network's rate of taking disk. Its value is the surge
    /// MULTIPLIER, whose floor is `SURGE_FLOOR` (no fee).
    pub fn initialize(params: &DiskParams, block: u32) {
        const WINDOW_SECONDS: u32 = 1;
        let adjuster = Adjuster::new(
            SURGE_FLOOR,
            WINDOW_SECONDS,
            params.surge_idle_ppm,
            params.surge_congested_ppm,
            SURGE_FLOOR,
            time_to_rate_ppm(params.surge_doubling_sec),
            time_to_rate_ppm(params.surge_halving_sec),
            crate::db::block_time(),
        )
        .unwrap_or_else(|words| abort_message(words));
        let mut row = DiskSurge {
            block,
            taken: 0,
            avg_taken: 0,
            multiplier: SURGE_FLOOR,
            adjuster,
            cumulative: 0,
            ..Default::default()
        };
        row.set_params(params);
        let mut pricing = CapacityPricing::get_assert(ResourceType::Disk);
        pricing.surge = row;
        pricing.put();
        crate::db::write::<IndexPointsTable, _>()
            .put(&IndexPoints {
                points: vec![IndexPoint {
                    block,
                    cumulative: 0,
                }],
            })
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
            .put(&IndexPoints {
                points: vec![IndexPoint {
                    block: row.block,
                    cumulative: row.cumulative,
                }],
            })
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

    /// Once a block, at its start (`now` is the block's time): the block
    /// before enters the average, the average is given to the controller,
    /// and the spot price joins the index's running sum. Returns the row
    /// as written.
    ///
    /// The multiplier kept is what the controller answers BEFORE it takes
    /// this block's figure in: a rush in block N is averaged at the start
    /// of N + 1 and shows in the fee from N + 2.
    /// Returns the index as of this block. THE CALLER WRITES the
    /// pricing row, once.
    pub fn new_block(
        pricing: &mut CapacityPricing,
        block: u32,
        spot: u64,
        now: TimePointSec,
    ) -> DiskIndex {
        let row = &mut pricing.surge;
        let n = row.blocks_avg.max(1) as u128;
        let sample = row.taken.max(0) as u128;
        row.avg_taken = ((sample + (n - 1) * row.avg_taken as u128) / n) as u64;
        let ppm = if row.target_rate == 0 {
            0
        } else {
            mul_div(row.avg_taken as u128, PPM, row.target_rate as u128).min(u32::MAX as u128)
                as u32
        };
        row.multiplier = row.adjuster.increment(ppm, now).max(SURGE_FLOOR);
        row.taken = 0;
        let blocks = block.saturating_sub(row.block).max(1);
        row.cumulative = row
            .cumulative
            .wrapping_add((spot as u64).wrapping_mul(blocks as u64));
        row.block = block;
        let points = row.keep_index_point();
        row.index_of(&points, spot)
    }

    /// Adds a point of the running sum every sixteenth of the window and
    /// drops those the window has left behind (one is kept at or beyond
    /// its far end, so that the window is always covered).
    /// Returns the points as they then are.
    fn keep_index_point(&self) -> IndexPoints {
        let table = crate::db::write::<IndexPointsTable, _>();
        let mut row = table.get_index_pk().get(&()).unwrap_or_default();
        let step = (self.index_window_blocks / INDEX_POINTS).max(1);
        let due = row
            .points
            .last()
            .is_none_or(|last| self.block.saturating_sub(last.block) >= step);
        if !due {
            return row;
        }
        row.points.push(IndexPoint {
            block: self.block,
            cumulative: self.cumulative,
        });
        let far = self.block.saturating_sub(self.index_window_blocks);
        while row.points.len() > 1 && row.points[1].block <= far {
            row.points.remove(0);
        }
        table.put(&row).unwrap();
        row
    }

    /// The index: the spot price averaged over the trailing window, from
    /// the oldest point kept that the window still holds (on a chain, or
    /// an index, younger than the window: from its first point, over the
    /// blocks there are; with no block yet: the spot price).
    pub fn index(&self, spot: u64) -> DiskIndex {
        let points = crate::db::read::<IndexPointsTable, _>()
            .get_index_pk()
            .get(&())
            .unwrap_or_default();
        self.index_of(&points, spot)
    }

    fn index_of(&self, points: &IndexPoints, spot: u64) -> DiskIndex {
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
    let surge = &pricing.surge;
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
    check(
        params.give_back_fee_ppm <= ppm,
        "give_back_fee_ppm is in parts per million: 0 to 1000000",
    );
    check(
        params.surge_blocks_avg > 0,
        "surge_blocks_avg must be greater than 0",
    );
    check(
        params.surge_idle_ppm < params.surge_congested_ppm,
        "surge_idle_ppm must be less than surge_congested_ppm",
    );
    check(
        params.surge_doubling_sec > 0,
        "surge_doubling_sec must be greater than 0",
    );
    check(
        params.surge_halving_sec > 0,
        "surge_halving_sec must be greater than 0",
    );
    for (name, never, seconds) in [
        (
            "surge_doubling_sec",
            "raise the surge",
            params.surge_doubling_sec,
        ),
        (
            "surge_halving_sec",
            "lower the surge",
            params.surge_halving_sec,
        ),
    ] {
        if let Some(words) = too_long(name, never, seconds) {
            abort_message(&words);
        }
    }
    check(
        params.acct_window_blocks > 0,
        "acct_window_blocks must be greater than 0",
    );
    check(
        params.index_window_blocks > 0,
        "index_window_blocks must be greater than 0",
    );
}

pub fn set_params(params: &DiskParams) {
    check_params(params);
    let mut pricing = CapacityPricing::get_assert(ResourceType::Disk);
    pricing.give_back_fee_ppm = params.give_back_fee_ppm;
    pricing.surge.set_params(params);
    // The controller: its targets, then its rates (in that order: lower
    // targets under the use already counted are one step up, at the rate
    // as it was).
    let now = crate::db::block_time();
    let controller = &mut pricing.surge.adjuster;
    controller
        .set_targets(params.surge_idle_ppm, params.surge_congested_ppm, now)
        .unwrap_or_else(|words| abort_message(words));
    controller
        .set_ppm(
            time_to_rate_ppm(params.surge_doubling_sec),
            time_to_rate_ppm(params.surge_halving_sec),
            now,
        )
        .unwrap_or_else(|words| abort_message(words));
    pricing.put();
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

/// (Money the fee receiver is owed: a checked sum, never one held at the
/// largest number. `fees owed overflow`.)
fn add_fee(amount: u64) {
    FEES.with(|fees| fees.set(add_or_fail(fees.get(), amount, "fees owed")));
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
    /// The curve, the pool and the surge figures: one row.
    pub pricing: CapacityPricing,
    pricing_before: CapacityPricing,
    /// The account's row, from the transaction's copy of it
    /// (`tx_cache::account`), to which it returns at `close`.
    account: Option<DiskAccountRow>,
    /// Inside a user's action (`buy_disk`, `sell_disk`): the account's
    /// row is written at `close`, a new one bracketed as the system's
    /// own. Otherwise settlement writes it, once, with the fuel.
    in_action: bool,
}

/// What the sums of the disk accounts that have no bound of their own are
/// refused as (`disk accounting overflow`, `disk accounting underflow`):
/// none of them wraps. The lines that cannot pass their type say why.
const WHAT: &str = "disk accounting";

/// Bytes as they enter THE SURGE MEASURE (the network's rate of taking
/// disk, a signed count): held at the largest signed number. A CAP, NOT
/// A FAILURE, here and where the measure is added to: it is no money and
/// no count of bytes held, only what moves the surge multiplier at a
/// block's start, and that must not fail.
fn measured(bytes: u64) -> i64 {
    i64::try_from(bytes).unwrap_or(i64::MAX)
}

/// `more` joins one of the figures a transaction's payer is told
/// (`Moved`): a sum over the transaction's root actions.
fn tally(sum: &mut u64, more: u64) {
    *sum = add_or_fail(*sum, more, WHAT);
}

impl Disk {
    pub fn open(pricing: CapacityPricing, in_action: bool) -> Self {
        Disk {
            pricing_before: pricing.clone(),
            pricing,
            account: None,
            in_action,
        }
    }

    fn surge(&mut self) -> &mut DiskSurge {
        &mut self.pricing.surge
    }

    fn pool(&mut self) -> &mut DiskPool {
        &mut self.pricing.pool
    }

    /// The account's bytes paid for grow, or fall, by `bytes`: its
    /// accrued bytes are brought up to date first, the sum of all bytes
    /// paid for follows, and what is then accrued to it beyond its bytes
    /// paid for is deposited again.
    ///
    /// THE TWO FIGURES MOVE BY EXACTLY `bytes`, NEVER HELD AT A BOUND
    /// (`disk accounting overflow`, `disk accounting underflow`). This
    /// is the only place either is written, and both by the same
    /// amount, so the sum is the sum of the accounts' figures:
    /// * A FALL CANNOT FAIL. `bytes` is at most the account's bytes paid
    ///   for at both callers of `credit` (`settle_root_action` frees no
    ///   more than `removed.min(paid)`; `redeem` takes
    ///   `accrued.min(paid)`), and the sum holds the account's figure.
    /// * A RISE has no bound this code could state (the figures are not
    ///   held to the bytes stored: a row another payer removes stays in
    ///   its payer's figure until the pool is redeemed). It is checked.
    ///
    /// A CHECKED LINE ADDED HERE GOES INTO `redemption_moves_exactly` TOO:
    /// that look follows these lines for the start of a transaction,
    /// which may not fail, and nothing but a reading holds the two
    /// together.
    fn paid_changes(&mut self, account: AccountNumber, bytes: u64, grows: bool) {
        let pool = self.pool().clone();
        let row = self.account(account);
        row.accrue(&pool);
        let moved = |figure: u64| {
            if grows {
                add_or_fail(figure, bytes, WHAT)
            } else {
                sub_or_fail(figure, bytes, WHAT)
            }
        };
        row.paid = moved(row.paid);
        let pool = self.pool();
        pool.sum_paid = moved(pool.sum_paid);
        self.deposit_again(account);
    }

    /// ACCRUED BEYOND BYTES PAID FOR: the difference is deposited again
    /// and divided among the others. With no other account that has paid
    /// for a byte, it returns to the curve.
    ///
    /// THAT RETURN MAY NOT FAIL A TRANSACTION: none asks for it. It
    /// follows a movement of the account's bytes paid for that some
    /// transaction did ask for (a free, a use), or the redemption at a
    /// transaction's start. Where the pool, or the bytes reserved in
    /// all, do not hold the excess, NOTHING OF IT MOVES: the account
    /// keeps what has accrued to it, beyond its bytes paid for as it is,
    /// and that a movement was held back is kept (`held_back`). On books
    /// that agree both hold it: the excess is accrued bytes, which are
    /// of the pool's, and the pool's are counted with the reserved.
    fn deposit_again(&mut self, account: AccountNumber) {
        let row = self.account(account).clone();
        if row.accrued <= row.paid {
            return;
        }
        let excess = row.accrued - row.paid;
        // (Not below zero: the sum holds this account's figure,
        // `paid_changes`. Checked all the same.)
        let others = sub_or_fail(self.pool().sum_paid, row.paid, WHAT);
        if others == 0 {
            if self.pool().bytes < excess || self.pricing.reserved < excess {
                held_back(account);
                return;
            }
            self.pool().take(excess);
            // (The pool's bytes are counted with the reserved, `to_pool`,
            // and the excess is of them.)
            self.pricing.reserved = sub_or_fail(self.pricing.reserved, excess, WHAT);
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
    ///
    /// EVERY FIGURE MOVES EXACTLY OR THE TRANSACTION FAILS, here and in
    /// what this calls. So its caller looks first whether each can
    /// (`redemption_moves_exactly`, which follows these lines one by
    /// one) and does not call where one cannot: `redeem_at_start`.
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
        // (`x` is at most the accrued bytes, just brought up to date.)
        row.accrued -= x;
        self.pool().take(x);
        let share = self.credit(account, x);
        // (The pool's bytes are counted with the reserved ones in the
        // pricing row: allocated and not stored. Nothing changes there.)
        let _ = share;
        account::moved(account, |m| tally(&mut m.redeemed, x));
        x
    }

    /// What the start of the account's next transaction would redeem.
    pub fn redeemable(&mut self, account: AccountNumber) -> u64 {
        let pool = self.pool().clone();
        let row = self.account(account);
        row.accrued_at(&pool).min(row.paid)
    }

    fn account(&mut self, account: AccountNumber) -> &mut DiskAccountRow {
        if self
            .account
            .as_ref()
            .is_none_or(|row| row.account != account)
        {
            // (One account per `Disk`: the payer, or the sender of
            // `buy_disk` / `sell_disk`.)
            assert!(self.account.is_none(), "one disk account at a time");
            self.account = Some(account::get(account));
        }
        self.account.as_mut().unwrap()
    }

    /// What taking `bytes` from the market costs `account` now, in its
    /// three parts. Reads; changes nothing.
    pub fn price(&mut self, account: AccountNumber, bytes: u64) -> Price {
        let curve = self.pricing.cost_of(bytes);
        let surge = self.surge().clone();
        let average = self
            .account(account)
            .taken_at(surge.block, surge.acct_window_blocks);
        Price {
            curve,
            network_surge: network_surge(curve, surge.multiplier),
            account_surge: account_surge(
                curve,
                bytes,
                average,
                surge.acct_allowance,
                surge.acct_factor_ppm,
            ),
        }
    }

    /// Bytes leave the market for `account`, which pays. Returns the price.
    fn take(&mut self, account: AccountNumber, bytes: u64) -> Price {
        let price = self.price(account, bytes);
        let taken = self.pricing.take(bytes);
        debug_assert_eq!(taken, price.curve);
        let surge = self.surge();
        surge.taken = surge.taken.saturating_add(measured(bytes));
        let (block, window) = (surge.block, surge.acct_window_blocks);
        let row = self.account(account);
        // (A CAP, NOT A FAILURE: the account's average of bytes taken, a
        // measure. At the cap the account pays the most surge there is.)
        row.taken = row.taken_at(block, window).saturating_add(bytes);
        row.last_block = block;
        add_fee(price.surge());
        price
    }

    /// RESERVE.
    pub fn reserve(&mut self, account: AccountNumber, bytes: u64) -> Price {
        let price = self.take(account, bytes);
        self.pricing.reserved = add_or_fail(self.pricing.reserved, bytes, WHAT);
        let row = self.account(account);
        row.reserved = add_or_fail(row.reserved, bytes, WHAT);
        // (MONEY: a give-back pays from the basis. Never held at the
        // largest number.)
        row.cost_basis = add_or_fail(row.cost_basis, price.curve, WHAT);
        account::moved(account, |m| {
            tally(&mut m.bought, bytes);
            tally(&mut m.curve, price.curve);
            tally(&mut m.surge, price.surge());
        });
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
        self.pricing.reserved = sub_or_fail(self.pricing.reserved, bytes, WHAT);
        let (paid, fee) = give_back_split(share, released, fee_ppm);
        let row = self.account(account);
        // (`bytes` is at most the account's reserved bytes, seen above,
        // and `share` at most its cost basis, `basis_share`.)
        row.reserved -= bytes;
        row.cost_basis -= share;
        let surge = self.surge();
        surge.taken = surge.taken.saturating_sub(measured(bytes));
        add_fee(fee);
        account::moved(account, |m| tally(&mut m.sold, bytes));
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
        // (No more than is stored: a row that was written before the
        // service counted, or under another rule of what a row costs
        // than it is removed under, frees bytes that were never
        // counted. Never an abort: the count stops at nothing.)
        let bytes = bytes.min(self.pricing.used());
        if bytes == 0 {
            return;
        }
        if self.pool().sum_paid == 0 {
            self.return_to_market(payer, bytes);
            return;
        }
        // Allocated and not stored: counted with the reserved bytes.
        // (Checked as that figure is everywhere. It cannot fail here, so
        // this is still never an abort: `bytes` is at most what is
        // stored, the capacity taken less the reserved, so the sum is at
        // most the capacity taken.)
        self.pricing.reserved = add_or_fail(self.pricing.reserved, bytes, WHAT);
        // (Checked the same way, and as unable to fail: the pool's bytes
        // are counted among the reserved ones, whose sum just above did
        // not pass.)
        let pool = self.pool();
        pool.bytes = add_or_fail(pool.bytes, bytes, WHAT);
        let among = pool.sum_paid;
        pool.divide(bytes, among);
        account::moved(payer, |m| tally(&mut m.pooled, bytes));
    }

    /// Bytes that are no account's, with no account to divide them among.
    fn return_to_market(&mut self, payer: AccountNumber, bytes: u64) {
        // (No more than is stored: a row that was written before the
        // service counted, or under another rule of what a row costs
        // than it is removed under, frees bytes that were never
        // counted. The COUNT never aborts: it stops at nothing.)
        let bytes = bytes.min(self.pricing.used());
        if bytes == 0 {
            return;
        }
        let (returned, released) = self.pricing.give_back(bytes);
        let surge = self.surge();
        surge.taken = surge.taken.saturating_sub(measured(returned));
        // (What the curve released is the fee receiver's: money, and a
        // sum that fails in words where it passes 64 bits, `add_fee`.)
        add_fee(released);
        let _ = (payer, returned);
    }

    fn use_disk(&mut self, payer: AccountNumber, bytes: u64) -> u64 {
        let row = self.account(payer).clone();
        let from_reservation = bytes.min(row.reserved);
        if from_reservation > 0 {
            let share = basis_share(from_reservation, row.reserved, row.cost_basis);
            self.pricing.reserved = sub_or_fail(self.pricing.reserved, from_reservation, WHAT);
            self.paid_changes(payer, from_reservation, true);
            let row = self.account(payer);
            // (`from_reservation` is at most the account's reserved
            // bytes, and `share` at most its cost basis, `basis_share`.)
            row.reserved -= from_reservation;
            row.cost_basis -= share;
            // Cost follows the bytes into use. (Money: never held at
            // the largest number.)
            row.cost_in_use = add_or_fail(row.cost_in_use, share, WHAT);
            account::moved(payer, |m| tally(&mut m.from_reserve, from_reservation));
        }
        // (`from_reservation` is at most `bytes`.)
        let from_market = bytes - from_reservation;
        if from_market == 0 {
            return 0;
        }
        let price = self.take(payer, from_market);
        self.paid_changes(payer, from_market, true);
        // (The curve's price, never the surge fee.)
        let row = self.account(payer);
        row.cost_in_use = add_or_fail(row.cost_in_use, price.curve, WHAT);
        account::moved(payer, |m| {
            tally(&mut m.from_market, from_market);
            tally(&mut m.curve, price.curve);
            tally(&mut m.surge, price.surge());
        });
        price.total()
    }

    /// `bytes` of the account's bytes paid for become its reserved bytes,
    /// with their share of its cost in use: THE ONE PLACE A FREED BYTE IS
    /// VALUED, for a free and for a redemption alike. At the account's
    /// own average cost: the price of the moment does not enter. Returns
    /// the cost moved.
    ///
    /// A CHECKED LINE ADDED HERE GOES INTO `redemption_moves_exactly` TOO:
    /// that look follows these lines for the start of a transaction,
    /// which may not fail, and nothing but a reading holds the two
    /// together.
    fn credit(&mut self, account: AccountNumber, bytes: u64) -> u64 {
        let row = self.account(account).clone();
        let share = in_use_share(bytes, row.paid, row.cost_in_use);
        // (What is accrued beyond the bytes paid for that remain is
        // deposited again.)
        self.paid_changes(account, bytes, false);
        let row = self.account(account);
        row.reserved = add_or_fail(row.reserved, bytes, WHAT);
        // (`share` is at most the cost in use, `in_use_share`.)
        row.cost_in_use -= share;
        row.cost_basis = add_or_fail(row.cost_basis, share, WHAT);
        share
    }

    fn free(&mut self, account: AccountNumber, bytes: u64) {
        self.pricing.reserved = add_or_fail(self.pricing.reserved, bytes, WHAT);
        self.credit(account, bytes);
        account::moved(account, |m| tally(&mut m.freed, bytes));
    }

    /// Writes what changed: each row once.
    ///
    /// [DB WRITE] The pricing row (with the pool and the surge figures)
    /// exists and keeps its size. The account's row is written here only inside an action
    /// (`tx_cache::account::write`); otherwise at settlement, once.
    pub fn close(self) {
        if self.pricing != self.pricing_before {
            self.pricing.put();
        }
        if let Some(row) = self.account {
            // The disk's figures return to the transaction's copy of the
            // row; its fuel, its choice of events, its inviter and the
            // commission due are not this code's.
            account::update(row.account, |kept| {
                *kept = DiskAccountRow {
                    fuel: kept.fuel,
                    events: kept.events,
                    inviter: kept.inviter,
                    commission: kept.commission,
                    inviter2: kept.inviter2,
                    ..row.clone()
                };
            });
            if self.in_action {
                account::write(row.account, true);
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
            && self.pool == other.pool
            && self.surge == other.surge
    }
}

/// THE START OF A TRANSACTION, for its payer, before anything is charged:
/// what the pool of freed bytes has accrued to it is redeemed.
///
/// THIS RUNS IN EVERY BILLED TRANSACTION, so the common cases read as
/// little as they can and write nothing: the account's row is the one
/// the transaction reads anyway, for its fuel (ONE read); an account with
/// bytes paid for costs one more, the capacity pricing row, which holds
/// the pool. Only when there is something to redeem is that row written;
/// the account's row is written at settlement, with its fuel.
///
/// IT MAY NOT FAIL THE TRANSACTION, AND IT IS NOT HELD AT A BOUND EITHER.
/// No transaction asks for a redemption, and this is the start of every
/// one an account with a claim pays for: a figure that could not move
/// would refuse them all, the one that mends the books among them. So
/// where the books of disk cannot carry the redemption exactly
/// (`redemption_moves_exactly`) NOTHING IS REDEEMED in this transaction
/// and nothing of the books is written: the pool, the bytes reserved in
/// all and the account's figures are what they were, and the claim
/// stays. That it was held back is kept, once (`held_back`). What a
/// transaction itself asks for (`buy_disk`, `sell_disk`, the bytes its
/// own actions store or remove) still fails in words on such books.
pub fn redeem_at_start(account: AccountNumber) {
    let row = account::get(account);
    if row.paid == 0 {
        return;
    }
    let Some(pricing) = CapacityPricing::get(ResourceType::Disk) else {
        return;
    };
    if row.accrued_at(&pricing.pool).min(row.paid) == 0 {
        return;
    }
    if !redemption_moves_exactly(&pricing, &row) {
        held_back(account);
        return;
    }
    let mut disk = Disk::open(pricing, false);
    disk.redeem(account);
    disk.close();
}

/// WHETHER THE REDEMPTION OF `row`'S CLAIM MOVES EVERY FIGURE EXACTLY, on
/// the books as `pricing` has them: what `Disk::redeem` and what it calls
/// would check, in their order, on the same figures, changing nothing.
/// False where one of their checked lines would fail the transaction.
///
/// ON BOOKS THAT AGREE IT IS TRUE, but for the last line: the pool holds
/// what has accrued to all accounts, the sum of bytes paid for holds the
/// account's, and the bytes reserved in all hold the pool's. The last
/// line is the two sums no reading bounds (an account's reserved bytes
/// and its cost basis, each a 64-bit figure that only grows here).
///
/// (Two more sums are on that road and cannot fail at a transaction's
/// start, so they are not asked here: the transaction's tally of bytes
/// redeemed, and what it collected for the fee receiver, where the
/// returned excess adds what the curve released. Both start a
/// transaction at nothing, and each addend is one 64-bit figure.)
pub fn redemption_moves_exactly(pricing: &CapacityPricing, row: &DiskAccountRow) -> bool {
    let pool = &pricing.pool;
    let accrued = row.accrued_at(pool);
    let x = accrued.min(row.paid);
    // `redeem`: the pool gives x (`DiskPool::take`).
    let Some(pool_bytes) = pool.bytes.checked_sub(x) else {
        return false;
    };
    // `paid_changes`: the account's bytes paid for fall by x, which is at
    // most what they are, and the sum of all bytes paid for follows.
    let paid = row.paid - x;
    let Some(sum_paid) = pool.sum_paid.checked_sub(x) else {
        return false;
    };
    // `deposit_again`: what is still accrued beyond the bytes paid for
    // that remain. With no other account that has paid for a byte it
    // returns to the curve, out of the pool and out of the bytes
    // reserved in all.
    let left = accrued - x;
    if left > paid {
        let excess = left - paid;
        let Some(others) = sum_paid.checked_sub(paid) else {
            return false;
        };
        if others == 0 && (pool_bytes < excess || pricing.reserved < excess) {
            return false;
        }
    }
    // `credit`: x joins the account's reserved bytes, and their share of
    // its cost in use joins its cost basis.
    let share = in_use_share(x, row.paid, row.cost_in_use);
    row.reserved.checked_add(x).is_some() && row.cost_basis.checked_add(share).is_some()
}

/// A MOVEMENT NO TRANSACTION ASKED FOR WAS HELD BACK for `account`: its
/// redemption at a transaction's start, or the return of its excess claim
/// to the curve. THE FIRST IS KEPT, the account and the block, in a row of
/// its own that the service's query answers (`heldRedemption`): there is a
/// fault in the books of disk, which no reading of this code produces,
/// and it must not be silent. Nothing is written when the row is there.
///
/// [DB READ] One, of a table nothing else reads, and only on this road:
/// a transaction whose redemption is made does not come here.
/// [DB WRITE] One new row, once: a key of 11 bytes and a value of 13.
/// The system's own both times it can be written: `Transact` brackets
/// `setBillableAcc` as the system's, and settlement is the system's.
fn held_back(account: AccountNumber) {
    let table = crate::db::write::<HeldRedemptionTable, _>();
    if table.get_index_pk().get(&()).is_some() {
        return;
    }
    table
        .put(&HeldRedemption {
            account,
            block: crate::db::current_block(),
        })
        .unwrap();
}

/// `buy_disk`.
pub fn buy(account: AccountNumber, bytes: u64) {
    if bytes == 0 {
        abort_message("buy_disk: no bytes");
    }
    let sub = crate::tx_cache::billable::get_sub(account);
    let mut disk = Disk::open(CapacityPricing::get_assert(ResourceType::Disk), true);
    let price = disk.reserve(account, bytes);
    disk.close();
    // The charge joins the rest of what the transaction costs: settlement
    // asks whether the fuel covers it, refilled if need be, and refuses
    // the transaction if not.
    balance_cache::acted(account, sub.clone());
    balance_cache::charge(account, sub, price.total());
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
    balance_cache::acted(account, sub.clone());
    if paid > 0 {
        balance_cache::refund(account, sub, paid);
    }
}

/// The sum of what a transaction's root actions stored.
///
/// (A CAP, NOT A FAILURE: figures for the payer's billing event and,
/// with no payer, for the curve's count of bytes nobody paid for, which
/// stops at what there is, `CapacityPricing::account`. No charge is
/// worked out from them.)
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
