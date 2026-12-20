//! The plugin's live schema (`psi_client_api::live`), answered from the
//! plugin's picture and from nothing else.
//!
//! A resolver never waits and asks nobody: the parts it needs it NOTES
//! ([`Root::reads`]) and answers from what is held of them, empty for the
//! moment where nothing is; whoever runs the query then has what is
//! missing read and runs it once more.
//!
//! The person's own unconfirmed changes are laid over what is held, and
//! the answer then says so ([`Root::pending`]).

use crate::api::live::{
    self, Bid, Bond, BtcBid, BtcQuote, Config, Day, Due, Held, HeldBond, Line, Maturing, Mine,
    Open, Pool, Quote, Supply, Totals,
};
use crate::picture::{self, BidRow, BtcBidRow, Change, Part, Reads, DUE_SPAN};
use psi_core::share;
use psio::GraphqlObject;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// A budget line: its address is due `carried` and `rate` a day from
/// `since`, of which `paidSince` is paid. From the service, but `due`.
#[derive(Debug, Clone, GraphqlObject)]
#[graphql(name = "Line", complex)]
pub struct LineAt {
    #[graphql(flatten)]
    line: Line,
    /// The seconds of a day, as psi runs; 0: psi's calendar is not held.
    #[graphql(skip)]
    day: u32,
}

#[psio::graphql_object(complex)]
impl LineAt {
    /// What the line is due and not paid at the time `at`: what
    /// `payLine` would pay it then. Derived: `carried` and `rate` for the
    /// time from `since` to `at`, less `paidSince`.
    ///
    /// - `at`: The time meant, in seconds since 1970, by the asker's clock.
    fn due(&self, at: u64) -> u64 {
        let line = &self.line;
        let at = u32::try_from(at).unwrap_or(u32::MAX);
        let earned = match self.day {
            0 => 0,
            day => psi_core::due(line.rate, at.saturating_sub(line.since), day),
        };
        earned
            .saturating_add(line.carried)
            .saturating_sub(line.paid_since)
    }
}

pub struct Root {
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// The parts this run selected.
    pub reads: RefCell<Reads>,
    /// Whether this run selected what the person holds at psi.
    pub wallet: Cell<bool>,
    /// Whether this run selected how much psi there is.
    pub issued: Cell<bool>,
    /// Whether the answer includes what the chain has not yet said.
    pub pending: Cell<bool>,
}

impl Root {
    pub fn new(user: String) -> Root {
        Root {
            user,
            reads: RefCell::default(),
            wallet: Cell::new(false),
            issued: Cell::new(false),
            pending: Cell::new(false),
        }
    }

    fn note(&self, part: Part) {
        self.reads.borrow_mut().insert(part);
    }

    fn config_held(&self) -> Option<picture::Config> {
        self.note(Part::Head);
        picture::config()
    }

    /// What is held of the pools of the closings `from` to `to`, with
    /// the person's own unconfirmed payments: (closing, term) -> (paid, bonds).
    fn pools_held(&self, from: u32, to: u32) -> BTreeMap<(u32, u8), (u64, u64)> {
        let mut rows = picture::pools(from, to);
        for change in picture::unconfirmed() {
            if let Change::Bid {
                closing,
                term,
                amount,
            } = change
            {
                if (from..=to).contains(&closing) {
                    rows.entry((closing, term))
                        .or_insert((0, picture::for_sale(closing, term)))
                        .0 += amount;
                    self.pending.set(true);
                }
            }
        }
        rows
    }

    /// The same of the days `from` to `to`: day -> (btc, psi).
    fn days_held(&self, from: u32, to: u32) -> BTreeMap<u32, (u64, u64)> {
        let mut rows = picture::days(from, to);
        for change in picture::unconfirmed() {
            if let Change::BtcBid { day, amount } = change {
                if (from..=to).contains(&day) {
                    rows.entry(day).or_insert((0, picture::day_psi(day))).0 += amount;
                    self.pending.set(true);
                }
            }
        }
        rows
    }
}

fn pool(config: &picture::Config, closing: u32, term: u8, paid: u64, bonds: u64) -> Pool {
    let calendar = config.calendar();
    let whole = one(config.precision);
    let price = share(paid, bonds, whole);
    let closes_at = calendar.time_of(closing);
    let matures_at = calendar.time_of(closing + u32::from(term));
    // (From what was paid and what is sold, not from `price`: that is rounded down to the token's smallest unit,
    // which a small payment into a large pool is under, and the cheapest pool then had no yield at all.)
    let yearly = yearly(paid, bonds, matures_at.saturating_sub(closes_at));
    Pool {
        closing,
        term,
        paid,
        bonds,
        price,
        closes_at,
        matures_at,
        yearly,
        carried: bonds.saturating_sub(config.for_sale),
        price_tiny: paid > 0 && price == 0,
        yearly_at_least: yearly == Some(YEARLY_MOST),
    }
}

/// A year, in seconds: 365.2425 days.
const YEAR: f64 = 31_556_952.0;
/// The most a yield is said as, in hundredths of a percent.
const YEARLY_MOST: u64 = 100_000_000;

/// What a bond of a pool that sells `bonds` for `paid` (so bought at
/// `paid` over `bonds` of a psi) and paid one psi `seconds` later earns a
/// year, compounded, in hundredths of a percent, rounded down. None where
/// nothing was paid, nothing is sold or there is no time; `YEARLY_MOST`
/// where it earns that or more.
fn yearly(paid: u64, bonds: u64, seconds: u64) -> Option<u64> {
    if paid == 0 || bonds == 0 || seconds == 0 {
        return None;
    }
    if paid >= bonds {
        return Some(0);
    }
    let grows = (bonds as f64 / paid as f64).powf(YEAR / seconds as f64) - 1.0;
    let hundredths = (grows * 10_000.0).floor();
    // (Not a number, or past what is said: the most.)
    Some(if hundredths < YEARLY_MOST as f64 {
        hundredths as u64
    } else {
        YEARLY_MOST
    })
}

fn day_pool(config: &picture::Config, day: u32, btc: u64, psi: u64) -> Day {
    let price = share(btc, psi, one(config.precision));
    Day {
        day,
        btc,
        psi,
        price,
        ends_at: (u64::from(day) + 1) * u64::from(config.day),
        carried: psi.saturating_sub(config.btc_rate),
        price_tiny: btc > 0 && price == 0,
    }
}

/// One whole psi (or one whole bond) in its smallest units.
fn one(precision: u8) -> u64 {
    10u64.saturating_pow(u32::from(precision))
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema. Notes on how
// it is answered are `//`.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// What psi runs by: its tokens, its calendar, what each pool and
    /// each day sells. Null: psi has not been started.
    fn config(&self) -> Option<Config> {
        let c = self.config_held()?;
        Some(Config {
            token: c.token,
            btc: c.btc,
            anchor: c.anchor,
            period: c.period,
            day: c.day,
            for_sale: c.for_sale,
            btc_rate: c.btc_rate,
            precision: c.precision,
            btc_precision: c.btc_precision,
            terms: psi_core::TERMS.to_vec(),
        })
    }

    /// Psi's totals: its reserves, the bonds sold and redeemed, what was
    /// paid out and how much of that was newly issued.
    fn totals(&self) -> Totals {
        self.note(Part::Head);
        let t = picture::totals();
        Totals {
            reserves: t.reserves,
            sold: t.sold,
            redeemed: t.redeemed,
            owed: t.sold.saturating_sub(t.redeemed),
            paid_lines: t.paid_lines,
            paid_btc: t.paid_btc,
            minted_lines: t.minted_lines,
            minted_redeem: t.minted_redeem,
            minted_btc: t.minted_btc,
            minted: t
                .minted_lines
                .saturating_add(t.minted_redeem)
                .saturating_add(t.minted_btc),
            btc: t.btc,
        }
    }

    /// The pools of the closings `from` to `to`, both included, by
    /// closing then term: those that took a payment (a pool nobody paid
    /// into is not among them and sold nothing). At most 12 closings;
    /// more is this field's failure.
    fn pools(&self, from: u32, to: u32) -> Result<Vec<Pool>, String> {
        if to < from || to - from >= live::MAX_CLOSINGS {
            return Err("at most 12 closings are read in one query".to_string());
        }
        for closing in from..=to {
            self.note(Part::Closing(closing));
        }
        let Some(config) = self.config_held() else {
            return Ok(Vec::new());
        };
        Ok(self
            .pools_held(from, to)
            .into_iter()
            .map(|((closing, term), (paid, bonds))| pool(&config, closing, term, paid, bonds))
            .collect())
    }

    /// The btc pools of the days `from` to `to`, both included: those
    /// that took a payment. At most 31 days; more is this field's failure.
    fn days(&self, from: u32, to: u32) -> Result<Vec<Day>, String> {
        if to < from || to - from >= live::MAX_DAYS {
            return Err("at most 31 days are read in one query".to_string());
        }
        for day in from..=to {
            self.note(Part::Day(day));
        }
        let Some(config) = self.config_held() else {
            return Ok(Vec::new());
        };
        Ok(self
            .days_held(from, to)
            .into_iter()
            .map(|(day, (btc, psi))| day_pool(&config, day, btc, psi))
            .collect())
    }

    /// What is open at the time `at`: the closing a payment made then is
    /// for, with its pool of each term, and the btc pool of the day that
    /// time is in. Null: psi has not been started.
    ///
    /// A pool nobody has paid into yet is said with what it sells as it
    /// stands: its own and what rolled over into it (`Pool.carried`).
    ///
    /// The answer is of that time whenever it is given, and it changes
    /// as those pools are paid into. Nothing is read because time passes:
    /// a view asks again with a later time once its clock has passed
    /// `closesAt` or the day's `endsAt`.
    ///
    /// - `at`: The time meant, in seconds since 1970, by the asker's clock.
    fn open(&self, at: u64) -> Option<Open> {
        let config = self.config_held()?;
        if config.period == 0 || config.day == 0 {
            return None;
        }
        let calendar = config.calendar();
        let at = u32::try_from(at).unwrap_or(u32::MAX);
        let closing = calendar.closing_at(at);
        let day = calendar.day_at(at);
        self.note(Part::Closing(closing));
        let held = self.pools_held(closing, closing);
        let pools = psi_core::TERMS
            .iter()
            .map(|&term| {
                let (paid, bonds) = held
                    .get(&(closing, term))
                    .copied()
                    .unwrap_or_else(|| (0, picture::for_sale(closing, term)));
                pool(&config, closing, term, paid, bonds)
            })
            .collect();
        let today = (config.btc != 0).then(|| {
            self.note(Part::Day(day));
            let (btc, psi) = self
                .days_held(day, day)
                .get(&day)
                .copied()
                .unwrap_or_else(|| (0, picture::day_psi(day)));
            day_pool(&config, day, btc, psi)
        });
        Some(Open {
            closing,
            closes_at: calendar.time_of(closing),
            pools,
            day,
            today,
        })
    }

    /// The budget lines, by number: at most 16.
    fn lines(&self) -> Vec<LineAt> {
        let day = self.config_held().map_or(0, |c| c.day);
        picture::lines()
            .into_iter()
            .map(|line| LineAt { line, day })
            .collect()
    }

    /// The tokens of the bonds that mature at these closings: one entry
    /// for each, in the order given; null where no token has been made
    /// for that maturity yet. At most 64; more is this field's failure.
    fn bonds(&self, maturities: Vec<u32>) -> Result<Vec<Option<Bond>>, String> {
        if maturities.len() > live::MAX_BONDS {
            return Err("at most 64 bonds are read in one query".to_string());
        }
        for maturity in &maturities {
            self.note(Part::Bond(*maturity));
        }
        let Some(config) = self.config_held() else {
            return Ok(maturities.iter().map(|_| None).collect());
        };
        let calendar = config.calendar();
        Ok(maturities
            .into_iter()
            .map(|maturity| {
                let matures_at = calendar.time_of(maturity);
                picture::bond(maturity).map(|token| Bond {
                    maturity,
                    token,
                    name: psi_core::bond_name(matures_at, config.period),
                    matures_at,
                })
            })
            .collect())
    }

    /// The signed-in person's own: what they paid into pools and days and
    /// have not taken, and what they hold at psi. It fails with
    /// `not-signed-in` if nobody is signed in.
    fn me(&self) -> Result<Mine, String> {
        if self.user.is_empty() {
            return Err(live::NOT_SIGNED_IN.to_string());
        }
        self.note(Part::Mine);
        self.note(Part::Bonds);
        self.wallet.set(true);
        let config = self.config_held();
        let mut mine = picture::mine()?;
        let changes = picture::unconfirmed();
        if !changes.is_empty() {
            self.pending.set(true);
        }
        for change in changes {
            match change {
                Change::Bid {
                    closing,
                    term,
                    amount,
                } => {
                    let row = mine.bids.entry((closing, term)).or_insert_with(|| {
                        let (pool_paid, pool_bonds) = picture::pools(closing, closing)
                            .get(&(closing, term))
                            .copied()
                            .unwrap_or_else(|| (0, picture::for_sale(closing, term)));
                        BidRow {
                            paid: 0,
                            pool_paid,
                            pool_bonds,
                        }
                    });
                    row.paid += amount;
                    row.pool_paid += amount;
                }
                Change::BtcBid { day, amount } => {
                    let row = mine.btc_bids.entry(day).or_insert_with(|| {
                        let (day_btc, day_psi) = picture::days(day, day)
                            .get(&day)
                            .copied()
                            .unwrap_or_else(|| (0, picture::day_psi(day)));
                        BtcBidRow {
                            paid: 0,
                            day_btc,
                            day_psi,
                        }
                    });
                    row.paid += amount;
                    row.day_btc += amount;
                }
                Change::BidGone { closing, term } => {
                    mine.bids.remove(&(closing, term));
                }
                Change::BtcBidGone { day } => {
                    mine.btc_bids.remove(&day);
                }
                Change::Other => {}
            }
        }
        let calendar = config.map(|c| c.calendar());
        let time_of = |closing: u32| calendar.map_or(0, |c| c.time_of(closing));
        let day_length = config.map_or(0, |c| u64::from(c.day));
        let (held, held_failed) = picture::held_at_psi();
        let (listed, more_bonds) = picture::bonds_listed();
        let bonds = held.as_ref().map(|rows| {
            listed
                .iter()
                .filter_map(|(&maturity, &token)| {
                    let amount = rows.get(&token).copied().filter(|amount| *amount > 0)?;
                    let matures_at = time_of(maturity);
                    Some(HeldBond {
                        maturity,
                        token,
                        name: psi_core::bond_name(matures_at, config.map_or(0, |c| c.period)),
                        matures_at,
                        amount,
                    })
                })
                .collect()
        });
        Ok(Mine {
            account: self.user.clone(),
            bids: mine
                .bids
                .iter()
                .map(|(&(closing, term), row)| {
                    let maturity = closing + u32::from(term);
                    Bid {
                        closing,
                        term,
                        paid: row.paid,
                        bonds: share(row.paid, row.pool_paid, row.pool_bonds),
                        closes_at: time_of(closing),
                        matures_at: time_of(maturity),
                        maturity,
                    }
                })
                .collect(),
            more_bids: mine.more_bids,
            btc_bids: mine
                .btc_bids
                .iter()
                .map(|(&day, row)| BtcBid {
                    day,
                    paid: row.paid,
                    psi: share(row.paid, row.day_btc, row.day_psi),
                    ends_at: (u64::from(day) + 1) * day_length,
                })
                .collect(),
            more_btc_bids: mine.more_btc_bids,
            held: held.map(|rows| {
                rows.into_iter()
                    .map(|(token, amount)| Held { token, amount })
                    .collect()
            }),
            held_failed,
            accepted: picture::accepted(),
            bonds,
            more_bonds,
        })
    }

    // (New fields go last: a query prepared before a field was added
    // names the fields it selects by their place.)

    /// What a payment of `amount` psi made at the time `at` into the
    /// pool of `term` would come to as that pool stands: the price a bond
    /// would then cost, what that earns a year, the bonds the payment
    /// would buy, and whether the pool has room for it. Nothing is sent.
    /// Null: psi has not been started, or it sells no such term.
    ///
    /// It changes as that pool is paid into, like `open`; with the
    /// person's own unconfirmed payment into the pool counted, where
    /// there is one.
    ///
    /// - `at`: The time meant, in seconds since 1970, by the asker's clock.
    /// - `term`: The term in moons.
    /// - `amount`: The payment, in the smallest unit of psi.
    fn quote(&self, at: u64, term: u8, amount: u64) -> Option<Quote> {
        let config = self.config_held()?;
        if config.period == 0 || config.day == 0 || !psi_core::is_term(term) {
            return None;
        }
        let closing = config
            .calendar()
            .closing_at(u32::try_from(at).unwrap_or(u32::MAX));
        self.note(Part::Closing(closing));
        let (paid, bonds) = self
            .pools_held(closing, closing)
            .get(&(closing, term))
            .copied()
            .unwrap_or_else(|| (0, picture::for_sale(closing, term)));
        let room = bonds.saturating_sub(paid);
        let fits = amount > 0 && amount <= room;
        let after = fits.then(|| pool(&config, closing, term, paid + amount, bonds));
        Some(Quote {
            closing,
            term,
            amount,
            room,
            fits,
            price: after.as_ref().map_or(0, |pool| pool.price),
            yearly: after.as_ref().and_then(|pool| pool.yearly),
            price_tiny: after.as_ref().is_some_and(|pool| pool.price_tiny),
            yearly_at_least: after.as_ref().is_some_and(|pool| pool.yearly_at_least),
            bonds: after.map_or(0, |pool| share(amount, pool.paid, pool.bonds)),
        })
    }

    /// What a payment of `amount` btc made at the time `at` into that
    /// day's pool would come to as the pool stands: what a psi would then
    /// cost, and the psi the payment would buy. Nothing is sent. Null:
    /// psi has not been started, or it sells nothing for btc.
    ///
    /// It changes as that day's pool is paid into, like `open`; with the
    /// person's own unconfirmed payment into it counted, where there is
    /// one.
    ///
    /// - `at`: The time meant, in seconds since 1970, by the asker's clock.
    /// - `amount`: The payment, in the smallest unit of btc.
    fn quote_btc(&self, at: u64, amount: u64) -> Option<BtcQuote> {
        let config = self.config_held()?;
        if config.period == 0 || config.day == 0 || config.btc == 0 {
            return None;
        }
        let day = config
            .calendar()
            .day_at(u32::try_from(at).unwrap_or(u32::MAX));
        self.note(Part::Day(day));
        let (btc, psi) = self
            .days_held(day, day)
            .get(&day)
            .copied()
            .unwrap_or_else(|| (0, picture::day_psi(day)));
        // (Nothing, or more than a day's pool can count: no payment.)
        let all = btc.checked_add(amount).filter(|_| amount > 0);
        let price = all.map_or(0, |all| share(all, psi, one(config.precision)));
        Some(BtcQuote {
            day,
            amount,
            price,
            psi: all.map_or(0, |all| share(amount, all, psi)),
            price_tiny: all.is_some() && price == 0,
        })
    }

    /// WHERE EVERY PSI IS: how much was ever issued and how much of it
    /// retired (the token's own totals, which the wallet's plugin says),
    /// psi's reserves and what its bonds will pay, and the three parts
    /// they make. Null until the wallet's plugin has answered. It fails
    /// in the wallet's words where the wallet could not say:
    /// `not-signed-in` where nobody is signed in (the wallet says a
    /// token's details to a signed-in person).
    fn supply(&self) -> Result<Option<Supply>, String> {
        self.note(Part::Head);
        self.issued.set(true);
        let (said, failed) = picture::issued();
        // (What it said before it failed stands, and the answer says that it is not followed.)
        let Some((issued, retired)) = said else {
            return match failed.is_empty() {
                true => Ok(None),
                false => Err(failed),
            };
        };
        let t = picture::totals();
        let existing = issued.saturating_sub(retired);
        let reserves = t.reserves.min(existing);
        let liquid = existing - reserves;
        let bonds = t.sold.saturating_sub(t.redeemed);
        Ok(Some(Supply {
            issued,
            retired,
            existing,
            reserves,
            liquid,
            bonds,
            whole: liquid.saturating_add(bonds).saturating_add(retired),
        }))
    }

    /// WHAT FALLS DUE AND WHEN, as of the time `at`: the bonds that had
    /// matured then and are not redeemed, and those that mature later,
    /// by the closing at which they do. A bond that matures at the very
    /// second `at` has matured. Null: psi has not been started.
    ///
    /// The answer is of that time whenever it is given, and it changes
    /// as bonds are sold and redeemed. Nothing is read because time
    /// passes: a view asks again with a later time once its clock has
    /// passed the first of `closings` (or the closing `open(at)` names).
    /// Asked of the time it is, it is of every bond: at no time does psi
    /// sell a bond that matures more than 120 closings after the one
    /// then open.
    ///
    /// - `at`: The time meant, in seconds since 1970, by the asker's clock.
    fn maturing(&self, at: u64) -> Option<Maturing> {
        let config = self.config_held()?;
        if config.period == 0 || config.day == 0 {
            return None;
        }
        let calendar = config.calendar();
        let at = u32::try_from(at).unwrap_or(u32::MAX);
        // (A closing at the very second `at` is not after it.)
        let from = calendar.closing_at(at.saturating_add(1));
        let longest = psi_core::TERMS.iter().copied().max().unwrap_or(0);
        let last = calendar.closing_at(at).saturating_add(u32::from(longest));
        for span in from / DUE_SPAN..=last / DUE_SPAN {
            self.note(Part::Due(span));
        }
        let to = (last / DUE_SPAN)
            .saturating_mul(DUE_SPAN)
            .saturating_add(DUE_SPAN - 1);
        let closings: Vec<Due> = picture::due(from, to)
            .into_iter()
            .filter(|(_, (sold, redeemed))| sold > redeemed)
            .map(|(maturity, (sold, redeemed))| {
                let matures_at = calendar.time_of(maturity);
                Due {
                    maturity,
                    matures_at,
                    name: psi_core::bond_name(matures_at, config.period),
                    bonds: sold - redeemed,
                }
            })
            .collect();
        let coming = closings
            .iter()
            .fold(0u64, |sum, due| sum.saturating_add(due.bonds));
        // (The totals are of the part the calendar is of, noted above.)
        let t = picture::totals();
        Some(Maturing {
            from,
            matured: t.sold.saturating_sub(t.redeemed).saturating_sub(coming),
            coming,
            closings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A moon as the network keeps it: 29.53 days.
    const MOON: u64 = 2_551_443;
    const ONE: u64 = 10_000;

    // THE FAULTS THIS CATCHES: a yield not compounded (0.99 for a moon would read 12.49%), or over the
    // term's count of moons and not its time; a yield said where there is no price; a figure past what a
    // 64-bit number holds, where a pool has taken almost nothing yet; a yield worked out from the price as
    // it is rounded for show. (`yearly(paid, bonds, seconds)`: 9,900 paid for 10,000 bonds is 0.99 a bond.)
    #[test]
    fn a_bonds_yield_a_year_is_compounded_over_its_term() {
        // 0.99 for a psi a moon later: 1.0101 to the power of the moons in a year, 12.37.
        assert_eq!(yearly(9_900, ONE, MOON), Some(1_323));
        // The same price for a psi ten years later is a tenth of a percent a year.
        assert_eq!(yearly(9_900, ONE, 120 * MOON), Some(10));
        assert_eq!(yearly(9_000, ONE, 12 * MOON), Some(1_147));
        assert_eq!(yearly(2_500, ONE, 12 * MOON), Some(31_738));
        // Half a psi for a psi a moon later doubles twelve times a year.
        assert_eq!(yearly(5_000, ONE, MOON), Some(52_861_564));
        // Nothing paid in: no price, no yield. A full pool: none to earn.
        assert_eq!(yearly(0, ONE, MOON), None);
        assert_eq!(yearly(ONE, ONE, MOON), Some(0));
        assert_eq!(yearly(9_900, ONE, 0), None);
        // More than is said, and more than a number holds: the most.
        assert_eq!(yearly(4_000, ONE, MOON), Some(YEARLY_MOST));
        assert_eq!(yearly(1, ONE, 1_000), Some(YEARLY_MOST));
        // FROM WHAT WAS PAID AND WHAT IS SOLD, not from a price rounded to the smallest unit: 1.9999 psi for
        // 10,000 bonds is 0.00019999 a bond, which over 120 moons is 140.57% a year. (At the rounded 0.0001 it
        // read 158.39%.) And the owner's pool, 10 psi for 260,000 bonds, whose price rounds to nothing, earns
        // the most that is said, not nothing.
        assert_eq!(yearly(19_999, 10_000 * ONE, 120 * MOON), Some(14_057));
        assert_eq!(yearly(10 * ONE, 260_000 * ONE, MOON), Some(YEARLY_MOST));
        assert_eq!(yearly(ONE, 0, MOON), None);
    }
}
