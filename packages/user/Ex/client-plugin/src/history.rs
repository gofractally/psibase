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

use ex_client_api::live::Entry;
use std::collections::BTreeMap;

/// A record this much older than the device's clock is final.
pub const FINAL_AGE_S: u32 = 3600;

/// What the device keeps of the reader beside the final records.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText)]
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reader {
    pub rows: BTreeMap<u64, Entry>,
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
    pub keep: Vec<Entry>,
    /// The reader's saved state changed.
    pub saved: bool,
}

impl Reader {
    /// From the device: the final records and the saved state.
    pub fn restored(rows: Vec<Entry>, saved: Saved) -> Reader {
        Reader { rows: rows.into_iter().map(|e| (e.seq, e)).collect(), saved, due: true, ..Reader::default() }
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
        if self.asked.is_some() || !self.saved.older || self.saved.bottom == 0 || self.saved.resume != 0 {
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
    pub fn page(&mut self, rows: Vec<Entry>, up_to: u64, more: bool, now: u32) -> Changed {
        let Some(asked) = self.asked.take() else { return Changed::default() };
        let before = self.saved.clone();
        let hi = asked.before().unwrap_or(u64::MAX);
        let mut keep = Vec::new();
        // What is held in the page's range and not final, and is not in the
        // page: it was of a fork that is gone.
        let lo = if more { up_to } else { 0 };
        let given: Vec<u64> = rows.iter().map(|e| e.seq).collect();
        self.rows.retain(|seq, e| e.is_final || *seq < lo || *seq >= hi || given.contains(seq));
        let mut reached = false;
        for mut e in rows {
            reached |= e.seq <= self.saved.whole;
            let held = self.rows.get(&e.seq);
            if held.is_some_and(|h| h.is_final) {
                continue;
            }
            let again = held.is_some_and(|h| Entry { is_final: false, ..h.clone() } == e);
            e.is_final = again || now.saturating_sub(e.time) > FINAL_AGE_S;
            if e.is_final {
                keep.push(e.clone());
            }
            self.rows.insert(e.seq, e);
        }
        match asked {
            Ask::Newer(_) => {
                if reached || !more {
                    // The walk met what was held (or the first record there is): no gap is left.
                    self.saved.resume = 0;
                    self.saved.whole = self.rows.keys().next_back().copied().unwrap_or(0).max(self.saved.whole);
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
        Changed { keep, saved: self.saved != before }
    }

    /// The chain switched forks: only what is final stands, and the newest
    /// is walked again.
    pub fn reset(&mut self) {
        self.rows.retain(|_, e| e.is_final);
        self.asked = None;
        self.due = true;
    }

    /// Erased (the person's `forget_history`).
    pub fn forget(&mut self) {
        *self = Reader { due: true, ..Reader::default() };
    }

    /// Newest first: at most `last` records before `before` that fit.
    pub fn select(&self, market: Option<u32>, what: Option<&[String]>, order: Option<u64>, last: usize, before: Option<u64>) -> Vec<Entry> {
        // Above an unfinished walk's gap everything is shown; below it only once it is closed.
        self.rows
            .range(..before.unwrap_or(u64::MAX))
            .rev()
            .map(|(_, e)| e)
            .filter(|e| e.seq >= self.saved.resume)
            .filter(|e| market.is_none_or(|m| e.market == Some(m)))
            .filter(|e| what.is_none_or(|w| w.iter().any(|w| *w == e.what)))
            .filter(|e| order.is_none_or(|o| e.order == Some(o)))
            .take(last)
            .cloned()
            .collect()
    }

    /// A view that selects `last` records before `before` reaches past
    /// what is held, and the node has older ones.
    pub fn wants_older(&self, shown: usize, last: usize) -> bool {
        shown < last && self.saved.older && self.saved.resume == 0 && self.saved.bottom != 0
    }
}
