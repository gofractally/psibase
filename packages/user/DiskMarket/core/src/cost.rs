//! What an account's holdings cost it: not stored on chain, folded from
//! the account's own `moved` events, oldest first.

use crate::worth;

/// The kinds of a `moved` event.
pub mod kind {
    pub const MAKE: u8 = 1;
    pub const UNMAKE: u8 = 2;
    pub const BUY_LONG: u8 = 3;
    pub const SELL_LONG: u8 = 4;
    pub const BUY_SHORT: u8 = 5;
    pub const SELL_SHORT: u8 = 6;
    pub const FUND: u8 = 7;
    pub const WITHDRAW: u8 = 8;
    pub const LONG_IN_KIND: u8 = 9;
    pub const SHORT_IN_KIND: u8 = 10;
    pub const SETTLED_LONG: u8 = 11;
    pub const SETTLED_SHORT: u8 = 12;
    pub const SUBSIDY: u8 = 13;

    pub fn name(kind: u8) -> &'static str {
        match kind {
            MAKE => "make",
            UNMAKE => "unmake",
            BUY_LONG => "buyLong",
            SELL_LONG => "sellLong",
            BUY_SHORT => "buyShort",
            SELL_SHORT => "sellShort",
            FUND => "fund",
            WITHDRAW => "withdraw",
            LONG_IN_KIND => "longInKind",
            SHORT_IN_KIND => "shortInKind",
            SETTLED_LONG => "settledLong",
            SETTLED_SHORT => "settledShort",
            SUBSIDY => "subsidy",
            _ => "unknown",
        }
    }
}

/// A `moved` event, as much of it as the cost needs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Move {
    pub kind: u8,
    pub units: u64,
    pub tokens: u64,
    /// The pool's price of LONG after it, per MB.
    pub price: u64,
    /// The account's holdings after it.
    pub long: u64,
    pub short: u64,
    pub shares: u64,
}

/// What the holdings cost: the tokens paid for what is still held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cost {
    pub long: u64,
    pub short: u64,
    pub shares: u64,
}

/// The cost of what is left when a holding goes from `after + gone` to `after`.
fn left(cost: u64, after: u64, gone: u64) -> u64 {
    let before = after as u128 + gone as u128;
    if before == 0 {
        return 0;
    }
    (cost as u128 * after as u128 / before as u128) as u64
}

impl Cost {
    pub fn apply(&mut self, m: &Move) {
        use kind::*;
        match m.kind {
            // A pair costs the cap: its LONG at the pool's price, its SHORT the rest.
            MAKE => {
                let long = worth(m.units, m.price).min(m.tokens);
                self.long = self.long.saturating_add(long);
                self.short = self.short.saturating_add(m.tokens - long);
            }
            UNMAKE => {
                self.long = left(self.long, m.long, m.units);
                self.short = left(self.short, m.short, m.units);
            }
            BUY_LONG | LONG_IN_KIND => self.long = self.long.saturating_add(m.tokens),
            SELL_LONG => self.long = left(self.long, m.long, m.units),
            BUY_SHORT | SHORT_IN_KIND => self.short = self.short.saturating_add(m.tokens),
            SELL_SHORT => self.short = left(self.short, m.short, m.units),
            FUND => self.shares = self.shares.saturating_add(m.tokens),
            WITHDRAW => self.shares = left(self.shares, m.shares, m.units),
            // `units` were held before the settlement; `long` are held after.
            SETTLED_LONG => self.long = left(self.long, m.long, m.units.saturating_sub(m.long)),
            SETTLED_SHORT => self.short = left(self.short, m.short, m.units.saturating_sub(m.short)),
            _ => {}
        }
    }

    pub fn of<'a>(moves: impl IntoIterator<Item = &'a Move>) -> Cost {
        let mut cost = Cost::default();
        for m in moves {
            cost.apply(m);
        }
        cost
    }
}

/// The average cost per MB of `units` that cost `cost`.
pub fn average(cost: u64, units: u64) -> u64 {
    if units == 0 {
        return 0;
    }
    (cost as u128 * crate::UNIT as u128 / units as u128).min(u64::MAX as u128) as u64
}
