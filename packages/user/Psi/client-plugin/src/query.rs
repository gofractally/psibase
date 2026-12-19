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

use crate::api::live::{self, Bid, Bond, BtcBid, Config, Day, Held, Line, Mine, Pool, Totals};
use crate::picture::{self, BidRow, BtcBidRow, Change, Part, Reads};
use psi_core::share;
use std::cell::{Cell, RefCell};

pub struct Root {
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// The parts this run selected.
    pub reads: RefCell<Reads>,
    /// Whether this run selected what the person holds at psi.
    pub wallet: Cell<bool>,
    /// Whether the answer includes what the chain has not yet said.
    pub pending: Cell<bool>,
}

impl Root {
    pub fn new(user: String) -> Root {
        Root {
            user,
            reads: RefCell::default(),
            wallet: Cell::new(false),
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
        let calendar = config.calendar();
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
                        .or_insert((0, config.for_sale))
                        .0 += amount;
                    self.pending.set(true);
                }
            }
        }
        Ok(rows
            .into_iter()
            .map(|((closing, term), (paid, bonds))| Pool {
                closing,
                term,
                paid,
                bonds,
                closes_at: calendar.time_of(closing),
                matures_at: calendar.time_of(closing + u32::from(term)),
            })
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
        let mut rows = picture::days(from, to);
        for change in picture::unconfirmed() {
            if let Change::BtcBid { day, amount } = change {
                if (from..=to).contains(&day) {
                    rows.entry(day).or_insert((0, config.btc_rate)).0 += amount;
                    self.pending.set(true);
                }
            }
        }
        Ok(rows
            .into_iter()
            .map(|(day, (btc, psi))| Day {
                day,
                btc,
                psi,
                ends_at: (u64::from(day) + 1) * u64::from(config.day),
            })
            .collect())
    }

    /// The budget lines, by number: at most 16.
    fn lines(&self) -> Vec<Line> {
        self.note(Part::Head);
        picture::lines()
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
                            .unwrap_or((0, config.map_or(0, |c| c.for_sale)));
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
                            .unwrap_or((0, config.map_or(0, |c| c.btc_rate)));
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
        })
    }
}
