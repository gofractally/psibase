//! THE HISTORY READER (`plugin.schema`, "History reader"). Pure: what is
//! held, what to ask next, and what a page changes. The asking and the
//! device's table are the caller's.
//!
//! `me.transfers` gives the person's transfers with `ex` NEWEST FIRST. A
//! walk asks with no `before`, then with `before = upTo` while `more` is
//! true, and STOPS when a page reaches the newest seq the device already
//! holds whole, or `more` is false. It never judges by a page's length. A
//! walk that is interrupted leaves a gap between what is new and what was
//! held: the seq walked down to is kept ([`Reader::resume`]) and the walk
//! goes on from there next time, before the cache is called whole.
//!
//! A record is FINAL (kept on the device, never read again) when a later
//! read gave it again unchanged, or when it is older than [`FINAL_AGE_S`]
//! by the device's clock (the compare-the-last-page rule, until the plugin
//! library gives the time of the last final block).
//!
//! ONE LINE A TRADE (actions.md lists (16) and (17)(i)). What is read and
//! kept is a transfer, a LEG, by its seq. What a view is given is a LINE:
//! the legs that name ONE trade (the same market and the same `t`, the seq
//! of the action's `traded` event) are one line, with the deal's average
//! price; a transfer that names no trade (a deposit, a withdrawal, a claim,
//! what a cancel returns, an entry or an exit that converted nothing, an
//! order that came to rest untraded) is a line alone, with no average.
//! Nothing else joins two transfers: not that they are next to each other,
//! not that their figures are equal. Lines are put together when the view
//! selects ([`Reader::select`], [`matched`]); nothing of a line is kept: a
//! trade whose legs came in two pages, or around an interrupted walk, is
//! one line as soon as all its legs are held, and is not shown before.

use crate::memo::what;
use ex_client_api::live::{Entry, Ratio};
use std::collections::BTreeMap;

/// A record this much older than the device's clock is final.
pub const FINAL_AGE_S: u32 = 3600;

/// What the device keeps of the reader beside the final records.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
)]
pub struct Saved {
    /// Every record with a seq in `(bottom, whole]` is held. 0: nothing.
    pub whole: u64,
    /// An unfinished walk: the next `before`. Records between `whole` and
    /// it are not read yet. 0: none.
    pub resume: u64,
    /// How far back what is held reaches: the `before` of the next older
    /// page (0: nothing was read yet).
    pub bottom: u64,
    /// Older records than `bottom` exist at the node.
    pub older: bool,
}

/// What to ask of `me.transfers` next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// The newest page (`before` none), or the walk's next (`before`).
    Newer(Option<u64>),
    /// One page older than everything held (a navigation).
    Older(u64),
}

impl Ask {
    pub fn before(self) -> Option<u64> {
        match self {
            Ask::Newer(before) => before,
            Ask::Older(before) => Some(before),
        }
    }
}

/// One transfer of the history: the line it is alone (`legs` 1, no
/// average), its place in its action, and the trade it names
/// ([`crate::memo::decode`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leg {
    pub entry: Entry,
    pub step: u8,
    /// The `seq` of the trade this transfer is a part of; none: of no trade.
    pub t: Option<u64>,
}

impl Leg {
    /// The trade the leg names, with its market: the legs of ONE line.
    pub fn trade(&self) -> Option<(Option<u32>, u64)> {
        self.t.map(|t| (self.entry.market, t))
    }
}

/// What a trade's transfers are: of a take or a placing (1), or of a pool
/// entry whose conversion traded (4). 0: anything else.
fn family(what: &str) -> u8 {
    match what {
        what::FILL | what::PAY | what::PLACE => 1,
        what::ENTER => 4,
        _ => 0,
    }
}

/// One line: the legs that name one trade, oldest first; or one transfer
/// that names none.
pub fn matched(legs: &[&Leg]) -> Entry {
    let first = &legs[0].entry;
    let kind = if legs[0].t.is_some() {
        family(&first.what)
    } else {
        0
    };
    let traded = kind == 1 && legs.iter().any(|l| l.entry.what != what::PLACE);
    // What the line is said by: a trade by its fill; anything else by its first leg.
    let said = if traded {
        legs.iter()
            .map(|l| &l.entry)
            .find(|e| e.what == what::FILL)
            .unwrap_or(first)
    } else {
        first
    };
    // What the person got, of one token: a trade's fills; an entry's shares. Else the first leg.
    let got: Vec<&Entry> = match kind {
        1 if traded => legs
            .iter()
            .map(|l| &l.entry)
            .filter(|e| e.incoming)
            .collect(),
        4 => legs
            .iter()
            .filter(|l| l.step == 2)
            .map(|l| &l.entry)
            .collect(),
        _ => Vec::new(),
    };
    let (token, amount, incoming) = match got.first() {
        Some(one) => (
            one.token,
            got.iter()
                .filter(|e| e.token == one.token)
                .map(|e| e.amount)
                .sum(),
            true,
        ),
        None => (first.token, first.amount, first.incoming),
    };
    let base = legs.iter().find_map(|l| l.entry.base);
    let quote = legs.iter().find_map(|l| l.entry.quote);
    Entry {
        seq: first.seq,
        time: first.time,
        what: if traded {
            what::FILL.into()
        } else {
            first.what.clone()
        },
        market: first.market,
        side: first.side.clone(),
        // One level's price, where the line is of one level: where the rest rests, what was claimed or cancelled.
        price: legs
            .iter()
            .map(|l| &l.entry)
            .find(|e| [what::PLACE, what::CLAIM, what::CANCEL].contains(&e.what.as_str()))
            .and_then(|e| e.price.clone()),
        order: first.order,
        token,
        amount,
        incoming,
        base,
        quote,
        fee: legs.iter().find_map(|l| l.entry.fee),
        // THE PERSON'S PRICE of a trade: the average, quote/base of the deal. Never a level's.
        avg: match (traded, base, quote) {
            (true, Some(base), Some(quote)) if base != 0 => Some(Ratio { quote, base }),
            _ => None,
        },
        legs: legs.len() as u32,
        memo: said.memo.clone(),
        is_final: legs.iter().all(|l| l.entry.is_final),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reader {
    pub rows: BTreeMap<u64, Leg>,
    pub saved: Saved,
    /// Something says newer records may exist (the app opened; an event of
    /// the person's own transaction): a walk from the newest is due.
    pub due: bool,
    /// A walk is under way: its page was asked for and has not come.
    pub asked: Option<Ask>,
    /// The walk under way started at the newest record (not at a kept
    /// `resume`): when it ends nothing newer is unread.
    from_top: bool,
}

/// What a page changed on the device.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changed {
    /// Records that became final: written to the device.
    pub keep: Vec<Leg>,
    /// The reader's saved state changed.
    pub saved: bool,
}

impl Reader {
    /// From the device: the final records and the saved state.
    pub fn restored(rows: Vec<Leg>, saved: Saved) -> Reader {
        Reader {
            rows: rows.into_iter().map(|l| (l.entry.seq, l)).collect(),
            saved,
            due: true,
            ..Reader::default()
        }
    }

    /// What to ask now, if anything; it is then under way.
    pub fn next(&mut self) -> Option<Ask> {
        if self.asked.is_some() {
            return None;
        }
        let ask = if self.saved.resume != 0 {
            // The interrupted walk first: the gap is closed before anything else.
            if !self.from_top {
                self.due = true;
            }
            Some(Ask::Newer(Some(self.saved.resume)))
        } else if self.due {
            self.due = false;
            self.from_top = true;
            Some(Ask::Newer(None))
        } else {
            None
        };
        self.asked = ask;
        ask
    }

    /// A view asks for records older than everything held: one page, if
    /// the node has older ones and no walk is under way.
    pub fn older(&mut self) -> Option<Ask> {
        if self.asked.is_some()
            || !self.saved.older
            || self.saved.bottom == 0
            || self.saved.resume != 0
        {
            return None;
        }
        self.asked = Some(Ask::Older(self.saved.bottom));
        self.asked
    }

    /// The page that was asked for did not come (the host failed it): the
    /// walk is interrupted where it stood, to go on next time.
    pub fn failed(&mut self) {
        // (A page below the newest: `resume` still says where to go on.)
        if let Some(Ask::Newer(None)) = self.asked.take() {
            self.due = true;
        }
    }

    /// The page asked for: its records (decoded, `is_final` not yet said),
    /// `up_to` (the last record walked: the next `before`), `more`.
    pub fn page(&mut self, rows: Vec<Leg>, up_to: u64, more: bool, now: u32) -> Changed {
        let Some(asked) = self.asked.take() else {
            return Changed::default();
        };
        let before = self.saved.clone();
        let hi = asked.before().unwrap_or(u64::MAX);
        let mut keep = Vec::new();
        // What is held in the page's range and not final, and is not in the
        // page: it was of a fork that is gone.
        let lo = if more { up_to } else { 0 };
        let given: Vec<u64> = rows.iter().map(|l| l.entry.seq).collect();
        self.rows
            .retain(|seq, l| l.entry.is_final || *seq < lo || *seq >= hi || given.contains(seq));
        let mut reached = false;
        for mut leg in rows {
            let e = &mut leg.entry;
            reached |= e.seq <= self.saved.whole;
            let held = self.rows.get(&e.seq);
            if held.is_some_and(|h| h.entry.is_final) {
                continue;
            }
            let again = held.is_some_and(|h| {
                Entry {
                    is_final: false,
                    ..h.entry.clone()
                } == *e
                    && h.step == leg.step
                    && h.t == leg.t
            });
            e.is_final = again || now.saturating_sub(e.time) > FINAL_AGE_S;
            if e.is_final {
                keep.push(leg.clone());
            }
            self.rows.insert(leg.entry.seq, leg);
        }
        match asked {
            Ask::Newer(_) => {
                if reached || !more {
                    // The walk met what was held (or the first record there is): no gap is left.
                    self.saved.resume = 0;
                    self.saved.whole = self
                        .rows
                        .keys()
                        .next_back()
                        .copied()
                        .unwrap_or(0)
                        .max(self.saved.whole);
                    if self.saved.bottom == 0 || (!more && !reached) {
                        self.saved.bottom = up_to;
                        self.saved.older = more;
                    }
                    self.from_top = false;
                } else if self.saved.whole == 0 && self.saved.bottom == 0 {
                    // Nothing was held: the newest page is the cache, older pages come when a view asks.
                    self.saved.whole = self.rows.keys().next_back().copied().unwrap_or(0);
                    self.saved.bottom = up_to;
                    self.saved.older = true;
                    self.from_top = false;
                } else {
                    self.saved.resume = up_to;
                }
            }
            Ask::Older(_) => {
                self.saved.bottom = up_to;
                self.saved.older = more;
            }
        }
        Changed {
            keep,
            saved: self.saved != before,
        }
    }

    /// The chain switched forks: only what is final stands, and the newest
    /// is walked again.
    pub fn reset(&mut self) {
        self.rows.retain(|_, l| l.entry.is_final);
        self.asked = None;
        self.due = true;
    }

    /// Erased (the person's `forget_history`).
    pub fn forget(&mut self) {
        *self = Reader {
            due: true,
            ..Reader::default()
        };
    }

    /// Newest first: at most `last` LINES before `before` (a line's seq)
    /// that fit. A line is the legs of one trade (the same market and `t`),
    /// given when all of them are held; or one transfer that names none.
    pub fn select(
        &self,
        market: Option<u32>,
        what: Option<&[String]>,
        order: Option<u64>,
        last: usize,
        before: Option<u64>,
    ) -> Vec<Entry> {
        let fits = |e: &Entry| {
            market.is_none_or(|m| e.market == Some(m))
                && what.is_none_or(|w| w.iter().any(|w| *w == e.what))
                && order.is_none_or(|o| e.order == Some(o))
        };
        let mut out = Vec::new();
        // The legs of the line being put together, newest first.
        let mut line: Vec<&Leg> = Vec::new();
        // Above an unfinished walk's gap everything is shown; below it only once it is closed.
        for leg in self
            .rows
            .range(..before.unwrap_or(u64::MAX))
            .rev()
            .map(|(_, l)| l)
            .take_while(|l| l.entry.seq >= self.saved.resume)
        {
            if line
                .last()
                .is_some_and(|newer| newer.t.is_none() || newer.trade() != leg.trade())
            {
                let entry = matched(&line.drain(..).rev().collect::<Vec<_>>());
                if fits(&entry) {
                    out.push(entry);
                    if out.len() == last {
                        return out;
                    }
                }
            }
            line.push(leg);
        }
        // THE OLDEST LINE HELD. Legs of its trade may be older than what is held (the next page; the
        // gap of an unfinished walk): it is given when they are held, never as a part. (A transfer
        // that names no trade is whole.)
        let cut = self.saved.resume != 0 || (self.saved.older && self.saved.bottom != 0);
        if line
            .last()
            .is_some_and(|oldest| !(cut && oldest.t.is_some()))
        {
            let entry = matched(&line.drain(..).rev().collect::<Vec<_>>());
            if fits(&entry) {
                out.push(entry);
            }
        }
        out
    }

    /// A view that selects `last` records before `before` reaches past
    /// what is held, and the node has older ones.
    pub fn wants_older(&self, shown: usize, last: usize) -> bool {
        shown < last && self.saved.older && self.saved.resume == 0 && self.saved.bottom != 0
    }
}
