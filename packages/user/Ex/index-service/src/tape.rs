//! The tape of one market: ONE row, a ring of the newest [`TAPE`] trades
//! (`actions.md` list (16) iii; the owner: "however many records we can
//! pack in 8kb circular buffer in a single row in the DB").
//!
//! THE LAYOUT, all of it pssz by the derives (nothing is hand-packed):
//!
//! ```text
//! TapeRow   { market: u32, written: u64, ring: [TapeTrade; TAPE] }               2 + 4 + 8 + TAPE * 42
//! TapeTrade { seq: u64, time: u32, side: u8, base: u64, quote: u64, fee: u64, px: TapePx }   42
//! TapePx    { m: u32, x: i8 }                                                                  5
//! ```
//!
//! `TapeTrade` and `TapePx` are fixed-layout records (`definition_will_not_change`):
//! no header, no offset, the fields one after the other, so a record is 42
//! bytes whatever it holds. The row is an ordinary (extensible) record of
//! three fixed-size fields: a 2-byte header and the fields. Its packed
//! size is therefore the same for every value: 14 + 42 * TAPE = 8,162
//! bytes at TAPE = 194, and 195 records would be 8,204. THE ROW HAS ALL
//! ITS SLOTS FROM THE MARKET'S FIRST TRADE; `written` says how many hold a
//! trade.
//!
//! THE RING: the market's trade number k (from 0) is in slot `k mod TAPE`.
//! `written` is how many trades were ever written, so the newest is trade
//! `written - 1`, the ring holds the newest `min(written, TAPE)`, and
//! trade `written` overwrites the oldest. No head and no length beside it.
//!
//! WRITING IS IN PLACE ([`write`]): the row's bytes are read, the one slot
//! and the count are overwritten through psio's mutable view (pssz-spec 17:
//! a fixed-size value overwritten by another of its type leaves the frame
//! the canonical encoding of the changed value), and the bytes are put
//! back. No record is unpacked or packed again, so the work of a trade
//! does not grow with the ring.

use crate::tables::{TapeRow, TapeRowPsszAccessors, TapeRowPsszMutAccessors};

/// The records of a market's ring: the most for which the packed row is at
/// most [`ROW_BOUND`] bytes (the test `the_ring_row_is_the_most_records_that_fit`
/// packs the row and holds both halves of that).
pub const TAPE: usize = 194;
/// The owner's bound on the packed row, bytes.
pub const ROW_BOUND: usize = 8192;

/// A price reached, as `ex::Px` (`m * 2^x`, `2^31 <= m < 2^32`), in a fixed
/// layout: 5 bytes. (`ex::Px` is an extensible record: 6 bytes and an
/// offset as a member, and then a record would have no fixed size.)
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
)]
#[psio(definition_will_not_change)]
pub struct TapePx {
    pub m: u32,
    pub x: i8,
}
impl From<ex::Px> for TapePx {
    fn from(p: ex::Px) -> TapePx {
        TapePx { m: p.m, x: p.x }
    }
}
impl From<TapePx> for ex::Px {
    fn from(p: TapePx) -> ex::Px {
        ex::Px { m: p.m, x: p.x }
    }
}

/// One trade of the tape: event 3's `seq`, `time`, `side`, `base`,
/// `quote`, `fee` and `px` (`poolBase` and `levels` are in the event
/// only). No account: the tape names nobody.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
)]
#[psio(definition_will_not_change)]
pub struct TapeTrade {
    pub seq: u64,
    pub time: u32,
    pub side: u8,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub px: TapePx,
}

/// The slot of the market's trade number `k` (from 0).
fn slot(k: u64) -> usize {
    (k % TAPE as u64) as usize
}

/// Writes `record` as the next trade of the packed row `row`, in place:
/// the slot of trade `written`, then the count. `row` is a packed
/// [`TapeRow`] this service wrote.
pub fn write(row: &mut [u8], record: &TapeTrade) {
    let mut row = psio::PsszMutView::<TapeRow>::trusted(row);
    let written = row.as_view().written().get();
    row.ring_mut()
        .get_mut(slot(written))
        .set(record)
        .expect("a record has its fixed size");
    row.written_mut()
        .set(&(written + 1))
        .expect("a count has its fixed size");
}

impl TapeRow {
    /// A market's row before its first trade: every slot, none written.
    pub fn empty(market: u32) -> TapeRow {
        TapeRow {
            market,
            written: 0,
            ring: [TapeTrade::default(); TAPE],
        }
    }

    /// How many trades the ring holds.
    pub fn kept(&self) -> usize {
        self.written.min(TAPE as u64) as usize
    }

    /// The trades the ring holds, newest first.
    pub fn newest_first(&self) -> impl Iterator<Item = &TapeTrade> + '_ {
        (1..=self.kept() as u64).map(|back| &self.ring[slot(self.written - back)])
    }

    /// The oldest trade the ring holds; none before the first trade.
    pub fn oldest(&self) -> Option<&TapeTrade> {
        (self.written > 0).then(|| &self.ring[slot(self.written - self.kept() as u64)])
    }

    /// `trades`: newest first, the trades before the seq `before` (all,
    /// without one), at most `last`. A page older than the ring's oldest
    /// is empty.
    pub fn page(&self, before: Option<u64>, last: usize) -> Vec<TapeTrade> {
        self.newest_first()
            .skip_while(|r| before.is_some_and(|b| r.seq >= b))
            .take(last)
            .copied()
            .collect()
    }

    /// `tradesAfter`: the trades after the seq `after`, oldest first, and
    /// whether none of them has left the ring (`known`). It is not known
    /// when the ring has dropped a trade and `after` is older than its
    /// oldest record: a trade between the two may be gone. While nothing
    /// has left the ring every trade after any seq is here.
    pub fn after(&self, after: u64) -> (bool, Vec<TapeTrade>) {
        let mut rows: Vec<TapeTrade> = self
            .newest_first()
            .take_while(|r| r.seq > after)
            .copied()
            .collect();
        rows.reverse();
        let dropped = self.written > TAPE as u64;
        let known = !dropped || self.oldest().is_some_and(|oldest| after >= oldest.seq);
        (known, rows)
    }
}
