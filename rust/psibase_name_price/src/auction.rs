//! How a length's price moves: it falls while names sell slower than the
//! length's pace and rises when they sell faster.

use crate::fixed::{log2, times_power};

/// The numbers every length is sold by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Market {
    /// A price changes at most once in this many seconds...
    pub step: u32,
    /// ...or once this many names of the length are sold, whichever comes
    /// first. A length whose pace is slower changes with fewer: see
    /// [`batch`].
    pub batch_most: u32,
    /// One batch sold ahead of the pace multiplies the price by
    /// `jump.0 / jump.1`; one batch behind divides it by that.
    pub jump: (u32, u32),
    /// No price falls below this, in the smallest unit of the token.
    pub low: u64,
}

impl Market {
    /// Whether the numbers can be used.
    pub const fn valid(&self) -> bool {
        self.step > 0 && self.batch_most > 0 && self.jump.1 > 0 && self.jump.0 > self.jump.1
    }
}

/// How one length is sold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Length {
    /// THE PACE: `names` names every `seconds` seconds.
    pub names: u32,
    pub seconds: u32,
    /// The price the length opens at, in the smallest unit of the token.
    pub start: u64,
}

impl Length {
    /// Whether the numbers can be used.
    pub const fn valid(&self) -> bool {
        self.names > 0 && self.seconds > 0 && self.start > 0
    }
}

/// Where one length's sale stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    /// HOW FAR THE LENGTH HAS SOLD AHEAD OF ITS PACE (behind, where it is
    /// negative), counted so that nothing is ever rounded: for each name
    /// sold the pace's `seconds`, less the pace's `names` for each second
    /// that passed. Divided by `seconds` and by the batch it is in
    /// batches ([`batches_ahead`]), and the price is the opening price
    /// times the jump to that power.
    pub ahead: i64,
    /// The time `ahead` was last brought up to, in seconds.
    pub since: u64,
    /// Names sold since then: counted into `ahead` at the next change.
    pub in_hand: u32,
    /// Every name of the length sold so far.
    pub sold: u64,
}

impl State {
    /// A length that opens at `now` with nothing sold: at its opening price.
    pub const fn opened(now: u64) -> State {
        State {
            ahead: 0,
            since: now,
            in_hand: 0,
            sold: 0,
        }
    }
}

/// THE NAMES OF A LENGTH THAT CHANGE ITS PRICE TOGETHER: what its pace
/// sells in one `step`, to the nearest whole name; at least 1 and at most
/// `batch_most`.
pub const fn batch(market: &Market, length: &Length) -> u32 {
    if length.seconds == 0 {
        return 1;
    }
    let seconds = length.seconds as u64;
    let paced = (length.names as u64 * market.step as u64 * 2 + seconds) / (2 * seconds);
    if paced <= 1 || market.batch_most <= 1 {
        1
    } else if paced > market.batch_most as u64 {
        market.batch_most
    } else {
        paced as u32
    }
}

/// What one batch is in the unit `State::ahead` is counted in.
const fn one_batch(market: &Market, length: &Length) -> i128 {
    length.seconds as i128 * batch(market, length) as i128
}

/// The least `ahead` is kept at: where the price has reached the lowest
/// price. (Kept there, a length nobody buys for years rises again with
/// its first sales.)
pub const fn ahead_least(market: &Market, length: &Length) -> i64 {
    if length.start <= market.low || !market.valid() {
        return 0;
    }
    let fall = (log2(length.start) - log2(market.low)) as u128;
    let jump = (log2(market.jump.0 as u64) - log2(market.jump.1 as u64)) as u128;
    // (In batches, Q32. Rounded toward zero and a hair more, the logarithms being near and not exact: the price
    // there is the lowest price or a hair over it, never under.)
    const HAIR: u128 = 16;
    if jump == 0 {
        // (A jump too near 1 to tell from it: no fall reaches the lowest price.)
        return -i64::MAX;
    }
    let batches = (fall << 32) / jump;
    if batches <= HAIR {
        return 0;
    }
    let least = ((batches - HAIR) * one_batch(market, length) as u128) >> 32;
    if least > i64::MAX as u128 {
        -i64::MAX
    } else {
        -(least as i64)
    }
}

/// `ahead` after `sold` names in `elapsed` seconds: up by the names sold,
/// down by what the pace sells in that time.
const fn moved(market: &Market, length: &Length, ahead: i64, sold: u32, elapsed: u64) -> i64 {
    // (Under 2^64, 2^64 and 2^96: the sum is well within 128 bits.)
    let out = ahead as i128 + sold as i128 * length.seconds as i128
        - length.names as i128 * elapsed as i128;
    let least = ahead_least(market, length) as i128;
    if out < least {
        least as i64
    } else if out > i64::MAX as i128 {
        i64::MAX
    } else {
        out as i64
    }
}

/// A STATE CARRIED OVER TO OTHER NUMBERS (another pace, step or batch):
/// as many batches ahead as it was, so the price does not move when the
/// numbers change. `ahead` is counted in the pace's own seconds, so a
/// state must be carried over whenever its length's pace or the batch
/// changes.
pub const fn carried(from: (&Market, &Length), to: (&Market, &Length), state: State) -> State {
    let was = one_batch(from.0, from.1);
    let is = one_batch(to.0, to.1);
    if was == 0 || was == is {
        return state;
    }
    // (Under 2^63 times 2^39: within 128 bits. To the nearest, halves away from zero.)
    let scaled = state.ahead as i128 * is;
    let ahead = if scaled >= 0 {
        (scaled + was / 2) / was
    } else {
        (scaled - was / 2) / was
    };
    State {
        ahead: if ahead > i64::MAX as i128 {
            i64::MAX
        } else if ahead < -(i64::MAX as i128) {
            -i64::MAX
        } else {
            ahead as i64
        },
        ..state
    }
}

/// How many batches a state is ahead of its pace, in Q32, to the nearest.
pub const fn batches_ahead(market: &Market, length: &Length, state: &State) -> i64 {
    let whole = one_batch(market, length);
    if whole == 0 {
        return 0;
    }
    let scaled = (state.ahead as i128) << 32;
    let out = if scaled >= 0 {
        (scaled + whole / 2) / whole
    } else {
        (scaled - whole / 2) / whole
    };
    if out > i64::MAX as i128 {
        i64::MAX
    } else if out < i64::MIN as i128 {
        i64::MIN
    } else {
        out as i64
    }
}

/// BRINGS A LENGTH UP TO `now`: one change for the whole steps that have
/// passed since its last. What was sold since then counts, and so does
/// what the pace would have sold in those steps. Nothing changes within a
/// step, nor where `now` is before the last change.
pub const fn settle(market: &Market, length: &Length, state: State, now: u64) -> State {
    if now <= state.since || market.step == 0 {
        return state;
    }
    let steps = (now - state.since) / market.step as u64;
    if steps == 0 {
        return state;
    }
    let elapsed = steps * market.step as u64;
    State {
        ahead: moved(market, length, state.ahead, state.in_hand, elapsed),
        since: state.since + elapsed,
        in_hand: 0,
        sold: state.sold,
    }
}

/// The price a state stands at: the opening price times the jump to the
/// power `ahead`, to the nearest unit, and no less than the lowest price. (Of a
/// state that [`settle`] has brought up to now.)
pub const fn price(market: &Market, length: &Length, state: &State) -> u64 {
    let out = times_power(
        length.start,
        market.jump,
        batches_ahead(market, length, state),
    );
    if out < market.low {
        market.low
    } else {
        out
    }
}

/// WHAT A NAME OF THE LENGTH COSTS AT `now`, before what its own letters
/// add. Later than now, it is the price then if nobody buys in between.
pub const fn price_at(market: &Market, length: &Length, state: State, now: u64) -> u64 {
    price(market, length, &settle(market, length, state, now))
}

/// ONE NAME OF THE LENGTH IS SOLD at `now`: the price it is sold at
/// (before what its letters add) and the state after. The sale is counted
/// at once; the price changes when the batch is full or the step is over.
pub const fn sell(market: &Market, length: &Length, state: State, now: u64) -> (u64, State) {
    let mut state = settle(market, length, state, now);
    let paid = price(market, length, &state);
    state.in_hand = state.in_hand.saturating_add(1);
    state.sold = state.sold.saturating_add(1);
    if state.in_hand >= batch(market, length) {
        let elapsed = now.saturating_sub(state.since);
        state.ahead = moved(market, length, state.ahead, state.in_hand, elapsed);
        state.in_hand = 0;
        if now > state.since {
            state.since = now;
        }
    }
    (paid, state)
}
