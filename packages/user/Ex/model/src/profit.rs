//! WHAT A LOAN HAS WON OR LOST: the reference's arithmetic of the figure a
//! position is told of its loan, the read that asks it of the model's own
//! rows, and the cases it is held by (here, and wherever else the figure is
//! worked out: a client's own arithmetic takes these cases).
//!
//! THE RULE, in words:
//!
//! - It is of THE LOAN ALONE: what was borrowed and is not paid back, and
//!   what that was traded for, by the exchange's own record of the position
//!   (`Position.principal`, `Position.cost`). What the person's own funds
//!   bought in the same orders is no loan and is not in it.
//! - It is said in atoms of the market's QUOTE token, at THE POOL'S PRICE
//!   NOW (its quote reserve over its base reserve). One who owes the quote
//!   (a long) has what the borrowed funds bought, at that price, less what
//!   is owed. One who owes the base (a short) has what the borrowed was
//!   sold for, less what buying back what is owed costs at that price.
//! - THE INTEREST SO FAR IS COUNTED IN: it is in what is owed.
//! - THE FEE OF CLOSING IS NOT, nor what the closing trade would move the
//!   price.
//! - WHAT OF THE LOAN STILL WAITS IN AN ORDER HAS WON OR LOST NOTHING and
//!   is left out, at its own order's price: what the person's waiting
//!   margin orders hold of the token owed is taken to be the loan's first,
//!   and what that will fetch at each order's price is not yet traded for.
//! - WHOLE NUMBERS, each rounding AGAINST the person: what the loan has is
//!   rounded down, what ending it takes is rounded up.
//! - THE SHARE: the amount in millionths of the quote side of what traded
//!   (what was borrowed, of a long; what the borrowed was sold for, of a
//!   short), CUT, never rounded up.
//! - NO FIGURE where nothing of the loan has traded yet, and none where the
//!   pool has no price.

use crate::fault::Faults;
use crate::margin::{self, KIND_MARGIN};
use crate::math::{ASK, BID};

/// A LOAN as the exchange's record has it now, and what is owed on it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Loan {
    /// The token owed is the market's base (a short); false: its quote (a
    /// long).
    pub base_owed: bool,
    /// Atoms of the token owed that were borrowed and are not paid back.
    pub principal: u64,
    /// Atoms of the other token those were traded for (the part that rests
    /// in an order: what it will fetch at the order's price).
    pub cost: u64,
    /// What is owed now, atoms of the token owed, the interest so far in it.
    pub owed: u64,
}

/// WHAT THE LOAN HAS WON OR LOST: `amount` atoms of the quote token, lost
/// where `loss` says so; `ppm`, the same in millionths of the quote side of
/// what traded (4,294,967,295 stands for that and anything over it);
/// `interest`, the interest so far, atoms of the token owed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Profit {
    pub amount: u64,
    pub loss: bool,
    pub ppm: u32,
    pub interest: u64,
}

/// THE RULE (the head of this file). `pool`: its base and quote reserves.
/// `waits`: what the person's waiting margin orders hold of the token owed,
/// and what that will fetch of the other token at each order's own price.
/// None: no figure.
pub fn profit(loan: Loan, pool: (u64, u64), waits: (u64, u64)) -> Option<Profit> {
    let (base, quote) = (pool.0 as u128, pool.1 as u128);
    let (waiting, will_fetch) = (waits.0 as u128, waits.1 as u128);
    // NO FIGURE: the pool has no price, or nothing of the loan has traded (what waits is the loan's first).
    if base == 0 || quote == 0 || waiting >= loan.principal as u128 {
        return None;
    }
    // THE PART THAT HAS TRADED: so much was borrowed, so much it was traded for, and so much is owed on it
    // (the interest so far is all the traded part's: what waits owes what it borrowed).
    let borrowed = loan.principal as u128 - waiting;
    let traded_for = (loan.cost as u128).saturating_sub(will_fetch);
    let owed = (loan.owed as u128).saturating_sub(waiting);
    // IN QUOTE ATOMS, each rounded against the person: what the loan has, what ending it takes, and the
    // quote side of what traded.
    let (has, takes, of) = match loan.base_owed {
        // A long: the base it bought is worth this now (down); it owes quote.
        false => (traded_for * quote / base, owed, borrowed),
        // A short: it was sold for quote; buying back the base it owes costs this now (up).
        true => (traded_for, (owed * quote).div_ceil(base), traded_for),
    };
    if of == 0 {
        return None;
    }
    let amount = has.abs_diff(takes);
    Some(Profit {
        amount: u64::try_from(amount).unwrap_or(u64::MAX),
        loss: has < takes,
        ppm: u32::try_from(amount.saturating_mul(1_000_000) / of).unwrap_or(u32::MAX),
        interest: loan.owed.saturating_sub(loan.principal),
    })
}

impl crate::model::Model {
    /// THE READ `profit(account, market)`: what the account's loan in the
    /// market has won or lost ([`profit`]), asked of the model's own rows
    /// and of nothing else: the position AS IT TRULY IS NOW
    /// ([`Self::position`]: what was borrowed and what it was traded for),
    /// what is owed on it with the interest up to the debt row's time
    /// ([`margin::owed`]), the pool as it stands, and what the account's
    /// waiting MARGIN orders of the market that pay with the token owed (one
    /// who owes the quote bids; one who owes the base asks) still hold
    /// ([`Self::order_figures`]) and will fetch at their own prices
    /// ([`margin::fetched_at`], the service's own count of a loan that
    /// rests). None: nothing is owed, or the rule says no figure.
    pub fn profit(&self, account: &str, market: u32) -> Option<Profit> {
        let mk = self.markets.get(&market)?;
        let now = self.position(account, market)?;
        let debt = self.s2.margin.debts.get(&(market, now.token))?;
        let owed = margin::owed(now.units, debt.sd, debt.shares);
        if owed == 0 {
            return None;
        }
        let base_owed = now.token == mk.base;
        let pays = if base_owed { ASK } else { BID };
        let mut waits = (0u64, 0u64);
        for (id, o) in &self.orders {
            if o.owner != account || o.market != market || o.kind < KIND_MARGIN || o.side != pays {
                continue;
            }
            let holds = self
                .order_figures(*id)
                .map_or(0, |(remaining, _)| remaining);
            let fetches = margin::fetched_at(holds, o.side, o.price, Faults::NONE).unwrap_or(0);
            waits = (
                waits.0.saturating_add(holds),
                waits.1.saturating_add(fetches),
            );
        }
        let loan = Loan {
            base_owed,
            principal: now.principal,
            cost: now.cost,
            owed,
        };
        profit(loan, (mk.x, mk.y), waits)
    }
}

/// A CASE of the rule, on figures a person can check by hand.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub what: &'static str,
    pub loan: Loan,
    pub pool: (u64, u64),
    pub waits: (u64, u64),
    pub says: Option<Profit>,
}

/// THE LONG of the cases: 4,000 of the quote were borrowed and bought 40 of
/// the base; 4,010 are owed, 10 of them interest.
pub const LONG: Loan = Loan {
    base_owed: false,
    principal: 4_000,
    cost: 40,
    owed: 4_010,
};

/// THE SHORT of the cases: 40 of the base were borrowed and sold for 4,400
/// of the quote; 41 are owed, 1 of them interest.
pub const SHORT: Loan = Loan {
    base_owed: true,
    principal: 40,
    cost: 4_400,
    owed: 41,
};

/// A pool whose price is `price` quote atoms a base atom.
const fn at(price: u64) -> (u64, u64) {
    (1_000, 1_000 * price)
}

const fn won(amount: u64, ppm: u32, interest: u64) -> Option<Profit> {
    Some(Profit {
        amount,
        loss: false,
        ppm,
        interest,
    })
}

const fn lost(amount: u64, ppm: u32, interest: u64) -> Option<Profit> {
    Some(Profit {
        amount,
        loss: true,
        ppm,
        interest,
    })
}

const NONE: (u64, u64) = (0, 0);

/// THE CASES. Whoever works the figure out is held to every one of them.
pub const CASES: &[Case] = &[
    Case {
        what: "a long that has won: at 110 its 40 are worth 4,400, 390 over the 4,010 owed, 9.75% of the 4,000 borrowed",
        loan: LONG,
        pool: at(110),
        waits: NONE,
        says: won(390, 97_500, 10),
    },
    Case {
        what: "a long that has lost: at 90 its 40 are worth 3,600, 410 under the 4,010 owed, 10.25% of the 4,000",
        loan: LONG,
        pool: at(90),
        waits: NONE,
        says: lost(410, 102_500, 10),
    },
    Case {
        what: "a short that has won: at 100 buying the 41 back costs 4,100, 300 under the 4,400 it sold for, 6.8181% of them (cut)",
        loan: SHORT,
        pool: at(100),
        waits: NONE,
        says: won(300, 68_181, 1),
    },
    Case {
        what: "a short that has lost: at 120 buying the 41 back costs 4,920, 520 over the 4,400, 11.8181% of them (cut)",
        loan: SHORT,
        pool: at(120),
        waits: NONE,
        says: lost(520, 118_181, 1),
    },
    Case {
        what: "a long, rounded against it: in a pool of 3 and 1,000 its 40 are worth 13,333.33, counted as 13,333: 9,323 over",
        loan: LONG,
        pool: (3, 1_000),
        waits: NONE,
        says: won(9_323, 2_330_750, 10),
    },
    Case {
        what: "a short, rounded against it: in a pool of 3 and 1,000 buying the 41 back costs 13,666.67, counted as 13,667: 9,267 over the 4,400",
        loan: SHORT,
        pool: (3, 1_000),
        waits: NONE,
        says: lost(9_267, 2_106_136, 1),
    },
    Case {
        what: "a long, a part of which waits: 1,000 of the 4,000 wait in a bid at 100, to buy 10; the 3,000 that traded bought 30, worth 3,300 at 110, and 3,010 of what is owed is theirs: 290 over, 9.6666% of 3,000 (cut)",
        loan: LONG,
        pool: at(110),
        waits: (1_000, 10),
        says: won(290, 96_666, 10),
    },
    Case {
        what: "a short, a part of which waits: 10 of the 40 wait in an ask at 110, to sell for 1,100; the 30 that traded sold for 3,300, and buying 31 back costs 3,100 at 100: 200 under, 6.0606% of 3,300 (cut)",
        loan: SHORT,
        pool: at(100),
        waits: (10, 1_100),
        says: won(200, 60_606, 1),
    },
    Case {
        what: "a long, what waits left out at its own order's price: the 1,000 wait in a bid at 50, to buy 20; then the 3,000 that traded bought 20, worth 2,200 at 110, against 3,010: 810 under, 27% of 3,000",
        loan: LONG,
        pool: at(110),
        waits: (1_000, 20),
        says: lost(810, 270_000, 10),
    },
    Case {
        what: "a short, what waits left out at its own order's price: the 10 wait in an ask at 140, to sell for 1,400; then the 30 that traded sold for 3,000, against 3,100 to buy 31 back: 100 over, 3.3333% of 3,000 (cut)",
        loan: SHORT,
        pool: at(100),
        waits: (10, 1_400),
        says: lost(100, 33_333, 1),
    },
    Case {
        what: "a long of which nothing has traded (its orders hold 5,000, more than the 4,000 borrowed: some of that is the person's own): no figure",
        loan: LONG,
        pool: at(110),
        waits: (5_000, 50),
        says: None,
    },
    Case {
        what: "a short whose orders hold just the 40 borrowed, to sell for 4,300: what waits is taken to be the loan's first, so nothing of it has traded: no figure",
        loan: SHORT,
        pool: at(100),
        waits: (40, 4_300),
        says: None,
    },
    Case {
        what: "a long in a pool that holds nothing: no price, no figure",
        loan: LONG,
        pool: (0, 0),
        waits: NONE,
        says: None,
    },
    Case {
        what: "a short in a pool with no base: no price, no figure",
        loan: SHORT,
        pool: (0, 5),
        waits: NONE,
        says: None,
    },
    Case {
        what: "a short in a pool with no quote: no price, no figure",
        loan: SHORT,
        pool: (5, 0),
        waits: NONE,
        says: None,
    },
];
