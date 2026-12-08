//! The market in the future price of disk (gofractally/psibase#2445; the
//! design book's `services/virtual-server.md`, "A market in the future
//! price of disk"): its arithmetic and its rules, in whole numbers, with
//! no chain under them. The service binds these to its tables and to the
//! token ledger; the query service quotes with them; the tests hold them
//! to their invariants.
//!
//! Units. A price is tokens (the billing token's smallest unit) per MB.
//! An amount of LONG or SHORT is in claim units, [`UNIT`] of which are a
//! claim on the price of one MB. The collateral of `n` units at the cap
//! `k` is `ceil(n x k / UNIT)` tokens ([`collateral`]).
//!
//! Every division rounds against whoever acts, so the market never owes
//! more than it holds.

pub mod cost;
pub mod exec;
pub mod model;
pub mod wide;

#[cfg(test)]
mod tests;

use wide::{mul_div, mul_div_ceil};

/// Claim units in a claim on the price of one MB.
pub const UNIT: u64 = 1_000_000;
/// Parts per million.
pub const PPM: u64 = 1_000_000;
/// The settlements one `roll` takes an account through.
pub const ROLL_STEPS: u32 = 32;

pub type Result<T> = core::result::Result<T, &'static str>;

pub const TOO_LARGE: &str = "the amount is too large";
pub const NOTHING: &str = "the amount is zero";
pub const NO_POOL: &str = "the pool has nothing to trade yet: it needs funding";
pub const POOL_TOO_SMALL: &str = "the pool does not hold that much of the claim that gains when disk gets dearer (LONG)";
pub const NOT_HELD_LONG: &str = "the account does not hold that much of the claim that gains when disk gets dearer (LONG)";
pub const NOT_HELD_SHORT: &str = "the account does not hold that much of the claim that gains when disk gets cheaper (SHORT)";
pub const NOT_HELD_PAIR: &str = "unmaking a pair takes both halves: the account does not hold that much of each";
pub const NOT_HELD_SHARES: &str = "the account does not hold that much of the pool";
pub const ABOVE_CAP: &str = "the pool's price is above the cap: a pair made for the cap sells for more";
pub const SHORT_WORTHLESS: &str = "at the pool's price the claim that gains when disk gets cheaper (SHORT) sells for nothing";
pub const NO_PRICE: &str = "the price of disk is not known yet: the index is zero";
pub const TOO_SMALL: &str = "the amount is too small to make anything";
pub const NO_VALUE: &str = "the pool has no value to give a share of";
pub const COSTS_MORE: &str = "it costs more than the most you allowed";
pub const PAYS_LESS: &str = "it pays less than the least you allowed";
pub const NOT_OVER: &str = "the period is not over";

/// The parameters the arithmetic reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules {
    pub period_blocks: u32,
    pub k_factor_ppm: u64,
    pub k_min: u64,
    pub fee_ppm: u32,
    pub pair_fee_ppm: u32,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { period_blocks: 2_592_000, k_factor_ppm: 4_000_000, k_min: 4, fee_ppm: 30_000, pair_fee_ppm: 0 }
    }
}

impl Rules {
    pub fn check(&self) -> Result<()> {
        if self.period_blocks == 0 {
            return Err("a period is at least one block");
        }
        if self.k_factor_ppm < PPM {
            return Err("the cap is never under the index: its factor is at least 1,000,000 ppm");
        }
        if self.k_min == 0 {
            return Err("the least cap is at least 1");
        }
        if self.fee_ppm as u64 >= PPM || self.pair_fee_ppm as u64 >= PPM {
            return Err("a fee is under 1,000,000 ppm");
        }
        Ok(())
    }

    /// The cap of a period that starts with the index at `index`.
    pub fn cap(&self, index: u64) -> u64 {
        let k = (index as u128 * self.k_factor_ppm as u128 / PPM as u128).min(u64::MAX as u128) as u64;
        k.max(self.k_min)
    }
}

/// The period: its number, its blocks, its cap.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Period {
    pub number: u32,
    pub start_block: u32,
    pub end_block: u32,
    pub k: u64,
    pub index_start: u64,
}

/// The market: pairs outstanding and the pool.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Market {
    pub pairs: u64,
    pub pool_tokens: u64,
    pub pool_long: u64,
    pub pool_short: u64,
    pub shares: u64,
    pub subsidy_shares: u64,
    pub owed: u64,
    pub fees: u64,
}

/// What an account holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Holding {
    pub long: u64,
    pub short: u64,
    pub shares: u64,
    pub period: u32,
}

impl Holding {
    pub fn is_empty(&self) -> bool {
        self.long == 0 && self.short == 0 && self.shares == 0
    }
}

/// A period that ended: what it takes to bring a holding through it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settlement {
    pub period: u32,
    pub block: u32,
    pub time: u32,
    pub index: u64,
    pub k: u64,
    pub k_next: u64,
}

fn narrow(value: u128) -> Result<u64> {
    u64::try_from(value).map_err(|_| TOO_LARGE)
}

fn add(a: u64, b: u64) -> Result<u64> {
    a.checked_add(b).ok_or(TOO_LARGE)
}

/// The tokens `units` pairs are held against at the cap `k`.
pub fn collateral(units: u64, k: u64) -> Result<u64> {
    narrow(mul_div_ceil(units as u128, k as u128, UNIT as u128).ok_or(TOO_LARGE)?)
}

/// `ceil(amount x ppm / 1,000,000)`.
pub fn fee_of(amount: u64, ppm: u32) -> u64 {
    ((amount as u128 * ppm as u128 + (PPM as u128 - 1)) / PPM as u128) as u64
}

/// `units` claim units at `price` per MB, rounded down.
pub fn worth(units: u64, price: u64) -> u64 {
    (units as u128 * price as u128 / UNIT as u128).min(u64::MAX as u128) as u64
}

impl Market {
    /// The pool trades: it has LONG and tokens.
    pub fn live(&self) -> bool {
        self.pool_long > 0 && self.pool_tokens > 0
    }

    /// The pool's price of LONG, per MB; nothing when it does not trade.
    pub fn price(&self) -> Option<u64> {
        self.live().then(|| (self.pool_tokens as u128 * UNIT as u128 / self.pool_long as u128).min(u64::MAX as u128) as u64)
    }

    /// The pool's price where it trades, the index (never over the cap) where it does not.
    pub fn price_or(&self, index: u64, k: u64) -> u64 {
        self.price().unwrap_or(index.min(k))
    }

    /// LONG and SHORT held outside the pool. (A settlement rounds every
    /// holding down, so the holdings may sum to a few units less.)
    pub fn open_long(&self) -> u64 {
        self.pairs.saturating_sub(self.pool_long)
    }
    pub fn open_short(&self) -> u64 {
        self.pairs.saturating_sub(self.pool_short)
    }

    /// The pool's value at its own price: its tokens, its LONG at the
    /// price, its SHORT at the cap less the price.
    pub fn value(&self, k: u64, index: u64) -> u64 {
        let short_full = self.pool_short as u128 * k as u128 / UNIT as u128;
        if self.live() {
            // S x T / L, rounded up: the pool's SHORT at the price of LONG.
            let short_at_long = (self.pool_short as u128 * self.pool_tokens as u128 + self.pool_long as u128 - 1) / self.pool_long as u128;
            (2 * self.pool_tokens as u128 + short_full.saturating_sub(short_at_long)).min(u64::MAX as u128) as u64
        } else {
            let p = index.min(k);
            (self.pool_tokens as u128 + worth(self.pool_long, p) as u128 + self.pool_short as u128 * (k - p) as u128 / UNIT as u128).min(u64::MAX as u128) as u64
        }
    }

    /// What `shares` of the pool are worth at its own price.
    pub fn share_value(&self, shares: u64, k: u64, index: u64) -> u64 {
        if self.shares == 0 {
            return 0;
        }
        (self.value(k, index) as u128 * shares as u128 / self.shares as u128) as u64
    }

    /// What the service holds for the market: the collateral of every
    /// pair, the pool's tokens, and settlement payments not collected.
    pub fn held(&self, k: u64) -> Result<u64> {
        add(add(collateral(self.pairs, k)?, self.pool_tokens)?, self.owed)
    }
}

/// A trade with the pool, from the trader's side.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Trade {
    /// What the trader pays (a purchase) or receives (a sale).
    pub tokens: u64,
    /// The pool's fee, within `tokens`.
    pub fee: u64,
    /// SHORT only: the collateral of the pairs made or unmade.
    pub collateral: u64,
    /// The pair fee, where one is set.
    pub pair_fee: u64,
}

fn pair_cost(m: &Market, k: u64, units: u64) -> Result<u64> {
    Ok(collateral(add(m.pairs, units)?, k)? - collateral(m.pairs, k)?)
}

fn pair_release(m: &Market, k: u64, units: u64) -> Result<u64> {
    if units > m.pairs {
        return Err(NOT_HELD_PAIR);
    }
    Ok(collateral(m.pairs, k)? - collateral(m.pairs - units, k)?)
}

/// Makes `units` pairs for the holder. The tokens it costs.
pub fn make(m: &mut Market, h: &mut Holding, k: u64, rules: &Rules, units: u64) -> Result<Trade> {
    if units == 0 {
        return Err(NOTHING);
    }
    let c = pair_cost(m, k, units)?;
    let fee = fee_of(c, rules.pair_fee_ppm);
    m.pairs += units;
    m.pool_tokens = add(m.pool_tokens, fee)?;
    m.fees = m.fees.saturating_add(fee);
    h.long = add(h.long, units)?;
    h.short = add(h.short, units)?;
    Ok(Trade { tokens: add(c, fee)?, fee: 0, collateral: c, pair_fee: fee })
}

/// Unmakes `units` pairs of the holder's. The tokens it pays.
pub fn unmake(m: &mut Market, h: &mut Holding, k: u64, rules: &Rules, units: u64) -> Result<Trade> {
    if units == 0 {
        return Err(NOTHING);
    }
    if h.long < units || h.short < units {
        return Err(NOT_HELD_PAIR);
    }
    let c = pair_release(m, k, units)?;
    let fee = fee_of(c, rules.pair_fee_ppm).min(c);
    m.pairs -= units;
    m.pool_tokens = add(m.pool_tokens, fee)?;
    m.fees = m.fees.saturating_add(fee);
    h.long -= units;
    h.short -= units;
    Ok(Trade { tokens: c - fee, fee: 0, collateral: c, pair_fee: fee })
}

/// The pool sells `units` LONG: (what the buyer pays, the fee in it).
fn pool_sells(m: &mut Market, rules: &Rules, units: u64) -> Result<(u64, u64)> {
    if units == 0 {
        return Err(NOTHING);
    }
    if !m.live() {
        return Err(NO_POOL);
    }
    if units >= m.pool_long {
        return Err(POOL_TOO_SMALL);
    }
    let net = narrow(mul_div_ceil(m.pool_tokens as u128, units as u128, (m.pool_long - units) as u128).ok_or(TOO_LARGE)?)?;
    let fee = fee_of(net, rules.fee_ppm);
    let paid = add(net, fee)?;
    m.pool_tokens = add(m.pool_tokens, paid)?;
    m.pool_long -= units;
    m.fees = m.fees.saturating_add(fee);
    Ok((paid, fee))
}

/// The pool buys `units` LONG: (what the seller is paid, the fee kept).
fn pool_buys(m: &mut Market, rules: &Rules, units: u64) -> Result<(u64, u64)> {
    if units == 0 {
        return Err(NOTHING);
    }
    if !m.live() {
        return Err(NO_POOL);
    }
    let long = add(m.pool_long, units)?;
    let net = (m.pool_tokens as u128 * units as u128 / long as u128) as u64;
    let fee = fee_of(net, rules.fee_ppm).min(net);
    let paid = net - fee;
    m.pool_tokens -= paid;
    m.pool_long = long;
    m.fees = m.fees.saturating_add(fee);
    Ok((paid, fee))
}

pub fn buy_long(m: &mut Market, h: &mut Holding, rules: &Rules, units: u64) -> Result<Trade> {
    let (paid, fee) = pool_sells(m, rules, units)?;
    h.long = add(h.long, units)?;
    Ok(Trade { tokens: paid, fee, ..Trade::default() })
}

pub fn sell_long(m: &mut Market, h: &mut Holding, rules: &Rules, units: u64) -> Result<Trade> {
    if h.long < units {
        return Err(NOT_HELD_LONG);
    }
    let (paid, fee) = pool_buys(m, rules, units)?;
    h.long -= units;
    Ok(Trade { tokens: paid, fee, ..Trade::default() })
}

/// Makes `units` pairs and sells their LONG to the pool: the holder
/// keeps the SHORT and pays the collateral less what the LONG sold for.
pub fn buy_short(m: &mut Market, h: &mut Holding, k: u64, rules: &Rules, units: u64) -> Result<Trade> {
    let (paid, fee) = pool_buys(m, rules, units)?;
    let c = pair_cost(m, k, units)?;
    let pair_fee = fee_of(c, rules.pair_fee_ppm);
    let due = add(c, pair_fee)?;
    if paid > due {
        return Err(ABOVE_CAP);
    }
    m.pairs += units;
    m.pool_tokens = add(m.pool_tokens, pair_fee)?;
    m.fees = m.fees.saturating_add(pair_fee);
    h.short = add(h.short, units)?;
    Ok(Trade { tokens: due - paid, fee, collateral: c, pair_fee })
}

/// Buys `units` LONG from the pool and unmakes them with the holder's
/// SHORT: the holder is paid the collateral less what the LONG cost.
pub fn sell_short(m: &mut Market, h: &mut Holding, k: u64, rules: &Rules, units: u64) -> Result<Trade> {
    if h.short < units {
        return Err(NOT_HELD_SHORT);
    }
    let (paid, fee) = pool_sells(m, rules, units)?;
    let c = pair_release(m, k, units)?;
    let pair_fee = fee_of(c, rules.pair_fee_ppm).min(c);
    let due = add(paid, pair_fee)?;
    if due >= c {
        return Err(SHORT_WORTHLESS);
    }
    m.pairs -= units;
    m.pool_tokens = add(m.pool_tokens, pair_fee)?;
    m.fees = m.fees.saturating_add(pair_fee);
    h.short -= units;
    Ok(Trade { tokens: c - due, fee, collateral: c, pair_fee })
}

/// Funding: what was given and what the pool made of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Funded {
    pub shares: u64,
    pub pairs: u64,
    pub collateral: u64,
}

/// Puts `amount` tokens into the pool. The pool makes pairs from part
/// of it at its own price (the index, where it does not trade yet),
/// adds the LONG and the rest of the tokens to what it trades, and
/// keeps the SHORT. The shares are added to `m.shares`; whose they are
/// is the caller's to record.
pub fn fund(m: &mut Market, k: u64, index: u64, amount: u64) -> Result<Funded> {
    if amount == 0 {
        return Err(NOTHING);
    }
    let shares = if m.shares == 0 {
        amount
    } else {
        let value = m.value(k, index);
        if value == 0 {
            return Err(NO_VALUE);
        }
        narrow(mul_div(amount as u128, m.shares as u128, value as u128).ok_or(TOO_LARGE)?)?
    };
    if shares == 0 {
        return Err(TOO_SMALL);
    }
    // u pairs and t tokens with t / u at the pool's price and
    // collateral(u) + t = amount.
    let mut pairs = if m.live() {
        let per = (k as u128 * m.pool_long as u128).checked_add(m.pool_tokens as u128 * UNIT as u128).ok_or(TOO_LARGE)?;
        narrow(mul_div(amount as u128, m.pool_long as u128 * UNIT as u128, per).ok_or(TOO_LARGE)?)?
    } else {
        let p = index.min(k);
        if p == 0 {
            return Err(NO_PRICE);
        }
        narrow(amount as u128 * UNIT as u128 / (k as u128 + p as u128))?
    };
    let mut c = pair_cost(m, k, pairs)?;
    if c > amount {
        pairs -= 1;
        c = pair_cost(m, k, pairs)?;
    }
    m.pairs = add(m.pairs, pairs)?;
    m.pool_long = add(m.pool_long, pairs)?;
    m.pool_short = add(m.pool_short, pairs)?;
    m.pool_tokens = add(m.pool_tokens, amount - c)?;
    m.shares = add(m.shares, shares)?;
    Ok(Funded { shares, pairs, collateral: c })
}

/// A share taken out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Withdrawn {
    pub tokens: u64,
    pub long: u64,
    pub short: u64,
}

/// Takes `shares` of the pool out: that part of its tokens, of its LONG
/// and of its SHORT. The pairs they make are unmade for tokens; what is
/// left over of one of them is the withdrawer's, in kind. The shares
/// are taken from `m.shares`; the caller takes them from their holder
/// and gives the LONG or SHORT.
pub fn withdraw(m: &mut Market, k: u64, shares: u64) -> Result<Withdrawn> {
    if shares == 0 {
        return Err(NOTHING);
    }
    if shares > m.shares {
        return Err(NOT_HELD_SHARES);
    }
    let part = |of: u64| (of as u128 * shares as u128 / m.shares as u128) as u64;
    let (t, l, s) = (part(m.pool_tokens), part(m.pool_long), part(m.pool_short));
    let pairs = l.min(s);
    let released = pair_release(m, k, pairs)?;
    m.pairs -= pairs;
    m.pool_tokens -= t;
    m.pool_long -= l;
    m.pool_short -= s;
    m.shares -= shares;
    Ok(Withdrawn { tokens: add(t, released)?, long: l - pairs, short: s - pairs })
}

/// How a holding passes a settlement: the part of it kept, and what a
/// unit of each side is paid for the rest of its worth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Terms {
    /// What a LONG was worth, per MB: the index, and never over the cap.
    pub long_worth: u64,
    /// What a SHORT was worth: the cap less that.
    pub short_worth: u64,
    /// What a LONG of the next period starts at: the index.
    pub long_mark: u64,
    /// What a SHORT of the next period starts at: the next cap less the index.
    pub short_mark: u64,
    /// The part kept, `kept_num / kept_den`, of LONG and SHORT alike.
    pub kept_num: u64,
    pub kept_den: u64,
}

impl Terms {
    pub fn of(s: &Settlement) -> Terms {
        let long_worth = s.index.min(s.k);
        let short_worth = s.k - long_worth;
        let long_mark = s.index.min(s.k_next);
        let short_mark = s.k_next - long_mark;
        // The largest part, at most all, that both sides' worth covers.
        let mut kept = (1u64, 1u64);
        for (num, den) in [(long_worth, long_mark), (short_worth, short_mark)] {
            if den > 0 && (num as u128 * kept.1 as u128) < (kept.0 as u128 * den as u128) {
                kept = (num, den);
            }
        }
        Terms { long_worth, short_worth, long_mark, short_mark, kept_num: kept.0, kept_den: kept.1 }
    }

    /// The units of a holding of `units` that are held into the next period.
    pub fn kept(&self, units: u64) -> u64 {
        (units as u128 * self.kept_num as u128 / self.kept_den as u128) as u64
    }

    /// `floor(units x (worth x den - num x mark) / (den x UNIT))`: the
    /// worth of the units less the worth of the part kept.
    fn paid(&self, units: u64, worth: u64, mark: u64) -> u64 {
        let per = (worth as u128 * self.kept_den as u128).saturating_sub(self.kept_num as u128 * mark as u128);
        mul_div(units as u128, per, self.kept_den as u128 * UNIT as u128).map_or(u64::MAX, |v| v.min(u64::MAX as u128) as u64)
    }
    /// The tokens a holding of `units` LONG is paid.
    pub fn long_paid(&self, units: u64) -> u64 {
        self.paid(units, self.long_worth, self.long_mark)
    }
    /// The tokens a holding of `units` SHORT is paid.
    pub fn short_paid(&self, units: u64) -> u64 {
        self.paid(units, self.short_worth, self.short_mark)
    }
    /// The part kept, in parts per million.
    pub fn kept_ppm(&self) -> u64 {
        (self.kept_num as u128 * PPM as u128 / self.kept_den as u128) as u64
    }
}

/// What a settlement did to the market.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settled {
    pub pairs_before: u64,
    pub pairs_after: u64,
    /// What holders other than the pool are owed for it.
    pub paid: u64,
}

/// Ends the period at `block` with the index at `index`: every LONG and
/// SHORT is marked at the index, the pool's own at once, and the pool's
/// price restarts at the index. Fails while the period's last block has
/// not passed.
pub fn settle(m: &mut Market, period: &mut Period, rules: &Rules, index: u64, block: u32, time: u32) -> Result<(Settlement, Settled)> {
    if block <= period.end_block {
        return Err(NOT_OVER);
    }
    let s = Settlement { period: period.number, block, time, index, k: period.k, k_next: rules.cap(index) };
    let terms = Terms::of(&s);
    let pairs_before = m.pairs;
    let pairs_after = terms.kept(m.pairs);
    // What the pairs no longer held released. (kept x k_next <= k, so
    // this is never negative.)
    let released = collateral(pairs_before, s.k)?.checked_sub(collateral(pairs_after, s.k_next)?).ok_or(TOO_LARGE)?;
    let pool_paid = add(terms.long_paid(m.pool_long), terms.short_paid(m.pool_short))?;
    let paid = released.checked_sub(pool_paid).ok_or(TOO_LARGE)?;
    m.pairs = pairs_after;
    m.pool_long = terms.kept(m.pool_long);
    m.pool_short = terms.kept(m.pool_short);
    m.pool_tokens = add(m.pool_tokens, pool_paid)?;
    m.owed = add(m.owed, paid)?;
    restart(m, s.k_next, terms.long_mark)?;

    // The dates do not move when a settlement comes late.
    let late = (block - period.end_block - 1) / rules.period_blocks;
    let start = period.end_block.saturating_add(late.saturating_mul(rules.period_blocks)).saturating_add(1);
    *period = Period {
        number: period.number + 1,
        start_block: start,
        end_block: start.saturating_add(rules.period_blocks - 1),
        k: s.k_next,
        index_start: index,
    };
    Ok((s, Settled { pairs_before, pairs_after, paid }))
}

/// The pool makes or unmakes pairs so that its price is `mark`.
fn restart(m: &mut Market, k: u64, mark: u64) -> Result<()> {
    if mark == 0 {
        return Ok(());
    }
    let have = m.pool_tokens as u128 * UNIT as u128;
    let want = mark as u128 * m.pool_long as u128;
    let per = k as u128 + mark as u128;
    if have > want {
        // Too many tokens for its LONG: make pairs from them.
        let mut pairs = narrow((have - want) / per)?;
        let mut c = pair_cost(m, k, pairs)?;
        if c > m.pool_tokens {
            pairs -= 1;
            c = pair_cost(m, k, pairs)?;
        }
        m.pairs = add(m.pairs, pairs)?;
        m.pool_long = add(m.pool_long, pairs)?;
        m.pool_short = add(m.pool_short, pairs)?;
        m.pool_tokens -= c;
    } else {
        // Too much LONG: unmake pairs with its SHORT, as far as it has them.
        let pairs = narrow((want - have) / per)?.min(m.pool_long).min(m.pool_short);
        let c = pair_release(m, k, pairs)?;
        m.pairs -= pairs;
        m.pool_long -= pairs;
        m.pool_short -= pairs;
        m.pool_tokens = add(m.pool_tokens, c)?;
    }
    Ok(())
}

/// What a holding was paid at a settlement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rolled {
    pub long_before: u64,
    pub short_before: u64,
    pub long_paid: u64,
    pub short_paid: u64,
}

/// Brings a holding of the settled period into the next: the part kept,
/// and the tokens paid for the rest, which leave what the market owes.
pub fn roll(m: &mut Market, h: &mut Holding, s: &Settlement) -> Result<Rolled> {
    if h.period != s.period {
        return Err("the holding is not of that period");
    }
    let terms = Terms::of(s);
    let rolled = Rolled { long_before: h.long, short_before: h.short, long_paid: terms.long_paid(h.long), short_paid: terms.short_paid(h.short) };
    let paid = add(rolled.long_paid, rolled.short_paid)?;
    m.owed = m.owed.checked_sub(paid).ok_or("the market owes less than the holding is paid")?;
    h.long = terms.kept(h.long);
    h.short = terms.kept(h.short);
    h.period = s.period + 1;
    Ok(rolled)
}
