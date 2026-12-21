//! THE TAPE: what the index service keeps behind the read
//! `public { trades(market, last, before) }`, one ring a market, and the
//! numbers its rows are kept under.
//!
//! A row is made by event 3 (a trade) and by event 13 (a forced cover), each
//! from that event's own fields and the market's two tokens, nothing else:
//! a picture that folds the two events and a fresh read hold the same rows
//! (tests/live2.rs). [`Row::of_trade`] and [`Row::of_cover`] are the one
//! function for the model, the service and the plugin.
//!
//! THE NUMBER: `seq` = the block's number << 32 | the row's number in the
//! block. Trades and covers are counted TOGETHER, over the whole service, in
//! the order made: a cover takes the block's next number where it is made
//! (`Run::cover_seq`), so the trade of the action that made it carries the
//! number after (its transfers name that one). A cover one of whose amounts
//! is 0 has its number and NO ROW: a price of 0 is never on the tape.
//!
//! NOTHING ELSE IS FED BY A COVER: the market's last price, the candles, the
//! day's figures and the pool's points are event 3's and event 1's, as they
//! were.

use crate::cover::CoverEvent;
use crate::fault::{Fault, Faults};
use crate::math::{Px, BUY, SELL};
use crate::model::{Event, Model, Outcome};
use crate::stage2::Event2;

/// The ring's size: the most records the service's one row holds (its
/// `tape::TAPE`). A cover's row takes a place in it as a trade's does.
pub const TAPE: usize = 240;
/// The most rows one read answers.
pub const PAGE: usize = 100;

/// One row of the tape, as the read answers it:
/// `seq side base quote px { m x } time cover`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Row {
    pub seq: u64,
    /// `BUY` (0): base was bought; `SELL` (1): base was sold.
    pub side: u8,
    pub base: u64,
    pub quote: u64,
    pub px: Px,
    pub time: u32,
    /// THE MARK: true, the row is a forced cover (event 13); false, a trade
    /// (event 3).
    pub cover: bool,
}

impl Row {
    /// Event 3's row: its `seq`, `side`, `base`, `quote`, `px` and `time`.
    pub fn of_trade(seq: u64, side: u8, base: u64, quote: u64, px: Px, time: u32) -> Row {
        Row {
            seq,
            side,
            base,
            quote,
            px,
            time,
            cover: false,
        }
    }

    /// Event 13's row, from its `token`, `time`, `bought`, `sold` and `seq`,
    /// and the market's base token. `f`: the planted faults it is asked with
    /// (none, for the service and the plugin).
    ///
    /// One who owed the BASE was made to buy it: `BUY`, `base` what was
    /// bought, `quote` what it cost. One who owed the QUOTE had base sold:
    /// `SELL`, `base` what was sold, `quote` what was bought with it. The
    /// price is the cover's own average, `Px::floor(quote, base)` of those two
    /// amounts: the fee is in it, the charge is not, as in `sold`. The time
    /// is the cover's own: by the rule the cover is made at that second
    /// (inside the gap for cause 0).
    ///
    /// NO ROW WHERE EITHER AMOUNT IS 0 (`None`): there is no price then, and
    /// a price of 0 is never on the tape. The cover has its number all the
    /// same (event 13's `seq`): the tape then has no row of that number.
    pub fn of_cover(
        base_token: u32,
        token: u32,
        time: u32,
        bought: u64,
        sold: u64,
        seq: u64,
        f: Faults,
    ) -> Option<Row> {
        let (side, base, quote) = if token == base_token {
            (BUY, bought, sold)
        } else {
            (SELL, sold, bought)
        };
        let px = match Px::floor(quote, base) {
            Some(px) => px,
            // PLANTED (TpCoverZeroRowKept): the row is made anyway, at a price of 0.
            None if f.has(Fault::TpCoverZeroRowKept) => Px { m: 0, x: 0 },
            None => return None,
        };
        Some(Row {
            seq,
            side,
            base,
            quote,
            px,
            time,
            cover: true,
        })
    }
}

/// A market's ring: its newest rows, at most [`TAPE`], oldest first.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Tape {
    rows: Vec<Row>,
}

impl Tape {
    /// What an event writes: its row, one more of the ring; the oldest
    /// leaves a full ring, whichever kind it is. An event 13 that has no row
    /// (`None`, [`Row::of_cover`]) writes nothing: the ring is as it was.
    pub fn write(&mut self, row: Option<Row>, f: Faults) {
        let Some(row) = row else {
            return;
        };
        // PLANTED (TpRingOneMore): one row more is kept.
        let room = TAPE + f.has(Fault::TpRingOneMore) as usize;
        self.rows.push(row);
        if self.rows.len() > room {
            self.rows.remove(0);
        }
    }

    /// The rows before the seq `before` (all, without one), newest first, at
    /// most `last` and at most [`PAGE`] (`last` unsaid: [`PAGE`]). A page
    /// older than the ring's oldest row is empty.
    pub fn page(&self, last: Option<u32>, before: Option<u64>, f: Faults) -> Vec<Row> {
        let most = last.map_or(PAGE, |n| (n as usize).min(PAGE));
        // PLANTED (TpBeforeInclusive): the row of that seq is answered too.
        let under = |r: &&Row| match before {
            Some(b) if f.has(Fault::TpBeforeInclusive) => r.seq <= b,
            Some(b) => r.seq < b,
            None => true,
        };
        // PLANTED (TpBeforeSkipsOne): the newest row under it is passed over.
        let skipped = (before.is_some() && f.has(Fault::TpBeforeSkipsOne)) as usize;
        self.rows
            .iter()
            .rev()
            .filter(under)
            .skip(skipped)
            .take(most)
            .copied()
            .collect()
    }
}

/// The numbers an accepted action's events carry, ascending: each event 13's
/// and its event 3's.
fn numbers_of(out: &Outcome) -> Vec<u64> {
    let covers = out.more.events.iter().filter_map(|e| match e {
        Event2::Cover(CoverEvent::CoverMade { seq, .. }) => Some(*seq),
        _ => None,
    });
    let trade = out.events.iter().filter_map(|e| match e {
        Event::Traded { seq, .. } => Some(*seq),
        _ => None,
    });
    let mut numbers: Vec<u64> = covers.chain(trade).collect();
    numbers.sort();
    numbers
}

/// The rows an accepted action wrote, in the order of their numbers: one for
/// each event 13 that has one and one for its event 3, as the two pure
/// functions make them.
pub fn rows_of(m: &Model, out: &Outcome, f: Faults) -> Vec<(u32, Row)> {
    let mut rows = vec![];
    for e in &out.more.events {
        if let Event2::Cover(CoverEvent::CoverMade {
            market,
            token,
            time,
            bought,
            sold,
            seq,
            ..
        }) = e
        {
            let base_token = m.markets[market].base;
            let row = Row::of_cover(base_token, *token, *time, *bought, *sold, *seq, f);
            rows.extend(row.map(|row| (*market, row)));
        }
    }
    for e in &out.events {
        if let Event::Traded {
            market,
            side,
            base,
            quote,
            px,
            time,
            seq,
            ..
        } = e
        {
            rows.push((
                *market,
                Row::of_trade(*seq, *side, *base, *quote, *px, *time),
            ));
        }
    }
    rows.sort_by_key(|(_, r)| r.seq);
    rows
}

/// THE KEEPER: the rows of an accepted action go into their markets' rings.
/// `now`: the block's time (read by a planted fault only).
pub(crate) fn keep(m: &mut Model, now: u32, out: &Outcome) {
    let f = m.faults;
    for (market, mut row) in rows_of(m, out, f) {
        if row.cover {
            // PLANTED (TpCoverNotKept): no row for a cover.
            if f.has(Fault::TpCoverNotKept) {
                continue;
            }
            // PLANTED (TpCoverUnmarked): marked as a trade's.
            row.cover = !f.has(Fault::TpCoverUnmarked);
            // PLANTED (TpCoverSideTurned): the side turned.
            if f.has(Fault::TpCoverSideTurned) {
                row.side = BUY + SELL - row.side;
            }
            // PLANTED (TpCoverAmountsTurned): the two amounts the wrong way round.
            if f.has(Fault::TpCoverAmountsTurned) {
                (row.base, row.quote) = (row.quote, row.base);
            }
            // PLANTED (TpCoverPxOfPool): the pool's price after it, as a trade's.
            if f.has(Fault::TpCoverPxOfPool) {
                let pool = &m.markets[&market];
                row.px = Px::of_pool(pool.x, pool.y);
            }
            // PLANTED (TpCoverBlockTime): the block's time.
            if f.has(Fault::TpCoverBlockTime) {
                row.time = now;
            }
        } else {
            // PLANTED (TpTradeMarked): marked as a cover's.
            row.cover = f.has(Fault::TpTradeMarked);
        }
        m.tape.entry(market).or_default().write(Some(row), f);
    }
}

impl Model {
    /// THE READ `public { trades(market: .., last: .., before: ..) { seq side
    /// base quote px { m x } time cover } }`: the market's tape, newest
    /// first; `before`: a seq, for the page of older rows. On a chain the
    /// index service answers it, one block late.
    pub fn trades(&self, market: u32, last: Option<u32>, before: Option<u64>) -> Vec<Row> {
        self.tape
            .get(&market)
            .map_or(vec![], |t| t.page(last, before, self.faults))
    }
}

/// What must hold of one accepted step: the action's events 13 and 3 carry
/// the block's next numbers, each its own, and the block's count went on by
/// as many; the rings hold their rows after the ones they held, and nothing
/// else of them changed.
pub fn check_step(before: &Model, after: &Model, out: &Outcome) -> Result<(), String> {
    let numbers = numbers_of(out);
    let first = (before.block as u64) << 32 | before.trades_in_block as u64;
    for (n, seq) in numbers.iter().enumerate() {
        if *seq != first + n as u64 {
            return Err(format!(
                "the tape: the action's number {n} is {seq}; the block's next is {}",
                first + n as u64
            ));
        }
    }
    if after.trades_in_block as u64 != before.trades_in_block as u64 + numbers.len() as u64 {
        return Err(format!(
            "the tape: the action took numbers: {}; the block's count went from {} to {}",
            numbers.len(),
            before.trades_in_block,
            after.trades_in_block
        ));
    }
    let mut want = before.tape.clone();
    for (market, row) in rows_of(after, out, Faults::NONE) {
        want.entry(market)
            .or_default()
            .write(Some(row), Faults::NONE);
    }
    if want != after.tape {
        return Err(
            "the tape: the rings do not hold the rows of the action's events 13 and 3 after the ones they held"
                .to_string(),
        );
    }
    Ok(())
}
