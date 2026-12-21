//! A person's own lines: ONE ROW A LINE, the newest [`LINES`] of an
//! account, and one small head row an account.
//!
//! WHAT A LINE IS. What the account itself did that the chain keeps in no
//! row of `ex`: it traded as the TAKER (a take, or a placing that traded),
//! proceeds of its orders were PAID to it (a claim, a cancel, a
//! `cancelAll`), or it ENTERED or LEFT a pool (a market's creation is its
//! pool's first entry). The line is written from the record the account's own
//! action hands over (`ex::index::Record`: `sender`, `line`, `order`) and
//! from nothing else. Nothing is written for anybody but the sender: a
//! fill's makers are in no record, so no line says what a maker's order
//! was filled by; a maker's line is the payout they ask for themselves.
//!
//! WHO IS TOLD. The rows are read by `ex+1` for `me.history`, by their
//! keys, the account that asks; no query takes the account as an argument,
//! and nothing public reads these tables.
//!
//! THE LAYOUT, all of it pssz by the derives (nothing is hand-packed):
//!
//! ```text
//! PersonRow { account: AccountNumber, written: u64 }               key (account)        the head
//! LineRow   { account: AccountNumber, slot: u16, line: Line }      key (account, slot)  one line
//! Line      { seq: u64, time: u32, kind: u8, market: u32, side: u8, px: TapePx,
//!             base: u64, quote: u64, fee: u64, order: u64,
//!             borrowed: u64, repaid: u64, interest: u64,
//!             loan_token: u32, mode: u8, to: u8 }                  85 bytes
//! ```
//!
//! `Line` is a fixed-layout record (`definition_will_not_change`), 85 bytes
//! whatever it holds. A row holds its key, as every table's does.
//!
//! THE RING IS IN THE KEYS: the account's line number k (from 0) is the
//! row of slot `k mod LINES`. `written` (the head) is how many lines were
//! ever written, so the newest is line `written - 1`, the account holds
//! the newest `min(written, LINES)`, and line `written` takes the oldest
//! line's row.
//!
//! WHAT A RECORD WRITES ([`slot`]): the head read, ONE line row put, the
//! head put. No list is packed or unpacked, so the work is the same for an
//! account's first line and for every later one, and does not depend on
//! [`LINES`]. WHAT A RECORD ADDS follows use: an account's first line adds
//! its head and one line row; each of its next `LINES - 1` adds one line
//! row; from then on nothing is added (a row is replaced).
//!
//! READING ([`page`]): the head, then the line rows of the page by a range
//! of their keys, two ranges where the page crosses the wrap. No row is
//! read that is not answered.
//!
//! [`LINES`] IS THE ONE PLACE THAT SAYS HOW MANY LINES ARE KEPT. No query's
//! answer shows the layout (`me.history` answers lines, each with its
//! number), so keeping another number is an upgrade of this service with
//! its rows, and no change of a declared shape.

use crate::tape::TapePx;

/// The lines kept of one account.
pub const LINES: usize = 148;

/// One line. `kind`: `ex::index::LINE_TOOK`, `LINE_PAID`, `LINE_ENTERED`,
/// `LINE_EXITED`, `LINE_BORROWED` or `LINE_MOVED`.
///
/// TOOK: the account traded as the taker. `seq`, `side`, `base`, `quote`,
/// `fee` and `px` are the trade's own (event 3's, as on the tape); `order`
/// is the order the placing left resting, 0: none.
///
/// PAID: proceeds of the account's orders were paid to it. `base` and
/// `quote` are what was paid of each token; `order` is the one order, 0:
/// the orders of a `cancelAll`, summed. `seq`, `side`, `fee` and `px` are 0.
///
/// ENTERED, EXITED: the account entered or left the market's pool. `base`
/// and `quote` are what was paid into the pool for the shares, or paid out
/// of it for them. `seq`, `side`, `fee`, `px` and `order` are 0.
///
/// BORROWED: a margin placing of the account's traded nothing and
/// borrowed. `side` and `order` are the resting order's; `borrowed` is the
/// loan. `seq`, `base`, `quote`, `fee` and `px` are 0.
///
/// MOVED: the account moved funds into or out of a margin account. `base`
/// or `quote` is the atoms moved, under the token moved; `to` says where
/// to. `seq`, `side`, `fee`, `px` and `order` are 0.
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
pub struct Line {
    pub seq: u64,
    pub time: u32,
    pub kind: u8,
    pub market: u32,
    pub side: u8,
    pub px: TapePx,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub order: u64,
    /// The line's margin part (`ex::index::Loan`). `mode`: 0 SPOT, 1
    /// MARGIN. `loan_token`: 0: none. `to`: 0: no move.
    pub borrowed: u64,
    pub repaid: u64,
    pub interest: u64,
    pub loan_token: u32,
    pub mode: u8,
    pub to: u8,
}

/// The slot of the account's line number `k` (from 0).
pub fn slot(k: u64) -> u16 {
    (k % LINES as u64) as u16
}

/// A run of an account's line rows, by their keys: the slots `low..=high`.
/// Read from the top down they are the lines `top`, `top - 1`, ...: the
/// row of slot `s` is line `top - (high - s)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    pub low: u16,
    pub high: u16,
    pub top: u64,
}
impl Run {
    /// How many rows the run is.
    pub fn rows(&self) -> usize {
        (self.high - self.low) as usize + 1
    }

    /// The number of the line in the run's row of slot `s`.
    pub fn line(&self, s: u16) -> u64 {
        self.top - (self.high - s) as u64
    }
}

/// `me.history` of an account that has written `written` lines: the runs
/// of rows to read, each from its top down, for the lines before the
/// number `before` (all, without one), newest first, at most `last`. One
/// run, or two where the page crosses the wrap (the first ends at slot 0,
/// the second begins at the last slot). None: a page older than the oldest
/// line kept, or an account without a line.
pub fn page(written: u64, before: Option<u64>, last: usize) -> Vec<Run> {
    let oldest = written - written.min(LINES as u64);
    let end = before.map_or(written, |b| b.min(written));
    if end <= oldest || last == 0 {
        return Vec::new();
    }
    // The lines `first..=newest`, `newest` first.
    let newest = end - 1;
    let first = oldest.max(end.saturating_sub(last as u64));
    if slot(first) <= slot(newest) {
        return vec![Run {
            low: slot(first),
            high: slot(newest),
            top: newest,
        }];
    }
    vec![
        Run {
            low: 0,
            high: slot(newest),
            top: newest,
        },
        Run {
            low: slot(first),
            high: LINES as u16 - 1,
            top: newest - slot(newest) as u64 - 1,
        },
    ]
}
