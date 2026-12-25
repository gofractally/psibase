//! THE HISTORY (`plugin.schema`, "History reader"). Pure: what is held,
//! what to ask next, and what an answer changes. The asking and the
//! device's table are the caller's.
//!
//! A LINE OF THE HISTORY IS READ FROM ONE OF THREE PLACES, and from nowhere
//! else:
//!
//! - THE PERSON'S OWN LINES, `me.history` ([`Lines`]): the trades they made
//!   as the taker (FILL), the proceeds of their orders paid to them
//!   (PAYOUT), and the pools they entered and left (ENTER, EXIT). The
//!   exchange's index keeps them, a line an action of the person's own,
//!   and answers them to the person alone.
//! - THE PERSON'S TRANSFERS WITH `ex`, `me.transfers` ([`Reader`]): of
//!   these ONLY a deposit and a withdrawal (DEPOSIT, WITHDRAW). Every other
//!   transfer (the legs of a trade, of a claim, of a cancel, of the pool)
//!   is walked past and kept nowhere: nothing is put together from legs.
//! - THE FORCED COVERS OF THE PERSON'S LOANS (FORCED_COVER), from what the
//!   exchange says of the loan itself ([`cover_entry`]): THE EXCHANGE
//!   KEEPS NO LINE OF A COVER IN ANYBODY'S HISTORY (a cover is nobody's
//!   own action). While the margin account has not handed over for the
//!   covers, the read of the loan says them (`me.margin`: how many, the
//!   last one's time, what they paid back, the charge, what leaves the
//!   account); when it hands over, the person's own event 15 says the
//!   same figures once, and nothing says them again. So such a line is
//!   held in memory from that event on: A PLUGIN THAT STARTS AGAIN AFTER
//!   THE HAND-OVER HAS NO LINE OF THE COVER.
//!
//! Nothing says what a resting order was filled by, one fill at a time:
//! nobody keeps that. What an order still has resting and what it has
//! ready to be collected is the order's own row (`orders`: `remaining`,
//! `claimable`); what it was paid before is its PAYOUT lines.
//!
//! THE TRANSFERS. `me.transfers` gives them NEWEST FIRST. A walk asks with
//! no `before`, then with `before = upTo` while `more` is true, and STOPS
//! when a page reaches the newest seq the device already holds whole, or
//! `more` is false. It never judges by a page's length. A walk that is
//! interrupted leaves a gap between what is new and what was held: the seq
//! walked down to is kept ([`Saved::resume`]) and the walk goes on from
//! there next time, before the cache is called whole. A record is FINAL
//! (kept on the device, never read again) when a later read gave it again
//! unchanged, or when it is older than [`FINAL_AGE_S`] by the device's
//! clock.
//!
//! THE LINES. An answer AS OF BLOCK B holds the line of an action of block
//! B: a query reads the exchange's rows and its index as of one and the
//! same block (the index of a block is part of that block's state; it is
//! a TRANSACTION that reads the index a block late). So a read that
//! follows the person's own action is asked AS OF THAT ACTION'S BLOCK at
//! the least ([`Lines::note`]), and with it what says
//! whether the index has taken that action's record ([`Stand`]: it has
//! not where the record was lost, which no line then ever shows). Where
//! it has not, or where the node answered at an earlier block than was
//! asked for, the lines are BEHIND ([`Lines::behind`]): they are shown as
//! read and the view says they are not live. An answer of too early a
//! block is asked for once more when a later block is heard of. A record
//! the index has not taken is NOT asked after: no later block brings it by
//! itself, so the lines stay as they are until something of the person's
//! happens or the person asks. No clock asks. They are held in memory
//! only: the exchange keeps them, and a device that starts again reads
//! them again.
//!
//! ONE LIST, NEWEST FIRST ([`select`]): both kinds by their time. While
//! transfers older than those walked are unread, none of the person's own
//! lines that is older than the oldest transfer walked is shown (an unread
//! page may hold a deposit that belongs above it): the view asks for the
//! older page first. Below the gap of an unfinished walk no transfer is
//! shown until the gap is closed.

use crate::memo::what;
use crate::picture::Cover;
use ex_client_api::live::{Entry, Ratio, BUY, SELL};
use std::collections::BTreeMap;

/// A record this much older than the device's clock is final.
pub const FINAL_AGE_S: u32 = 3600;

/// How many lines one read of `me.history` asks for.
pub const LINES_PAGE: usize = 100;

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
    /// Every transfer with a seq in `(bottom, whole]` was walked. 0: nothing.
    pub whole: u64,
    /// An unfinished walk: the next `before`. Transfers between `whole` and
    /// it are not read yet. 0: none.
    pub resume: u64,
    /// How far back what was walked reaches: the `before` of the next older
    /// page (0: nothing was read yet).
    pub bottom: u64,
    /// Older transfers than `bottom` exist at the node.
    pub older: bool,
    /// The time of the transfer at `resume`, and of the one at `bottom`:
    /// what is as old is not shown while the walk there is unfinished
    /// ([`Reader::lines_from`]).
    pub resume_time: u32,
    pub bottom_time: u32,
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

/// One transfer of a page: its seq and time, and the line it is where it
/// is a deposit or a withdrawal ([`crate::memo::decode`]); none: a transfer
/// that is walked past.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Walked {
    pub seq: u64,
    pub time: u32,
    pub line: Option<Entry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reader {
    /// The deposits and withdrawals held, by the transfer's seq.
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
    /// The newest transfer that walk began at.
    top: u64,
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
        Reader {
            rows: rows.into_iter().map(|e| (e.seq, e)).collect(),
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

    /// The page asked for: its transfers, newest first (`is_final` of a
    /// line not yet said), `up_to` (the last transfer walked: the next
    /// `before`), `more`.
    pub fn page(&mut self, rows: Vec<Walked>, up_to: u64, more: bool, now: u32) -> Changed {
        let Some(asked) = self.asked.take() else {
            return Changed::default();
        };
        let before = self.saved.clone();
        let hi = asked.before().unwrap_or(u64::MAX);
        let mut keep = Vec::new();
        // What is held in the page's range and not final, and is not in the
        // page: it was of a fork that is gone.
        let lo = if more { up_to } else { 0 };
        let given: Vec<u64> = rows.iter().map(|r| r.seq).collect();
        self.rows
            .retain(|seq, e| e.is_final || *seq < lo || *seq >= hi || given.contains(seq));
        // The time of the last transfer walked (the page's oldest).
        let low_time = rows.last().map(|r| r.time);
        let mut reached = false;
        for row in rows {
            reached |= row.seq <= self.saved.whole;
            // (A transfer that is no deposit and no withdrawal is walked past.)
            let Some(mut e) = row.line else { continue };
            let held = self.rows.get(&e.seq);
            if held.is_some_and(|h| h.is_final) {
                continue;
            }
            let again = held.is_some_and(|h| {
                Entry {
                    is_final: false,
                    ..h.clone()
                } == e
            });
            e.is_final = again || now.saturating_sub(e.time) > FINAL_AGE_S;
            if e.is_final {
                keep.push(e.clone());
            }
            self.rows.insert(e.seq, e);
        }
        // The newest transfer of a walk from the top: what is whole reaches up to it when the walk ends.
        if asked == Ask::Newer(None) {
            self.top = given.first().copied().unwrap_or(0);
        }
        match asked {
            Ask::Newer(_) => {
                if reached || !more {
                    // The walk met what was held (or the first record there is): no gap is left.
                    self.saved.resume = 0;
                    self.saved.resume_time = 0;
                    self.saved.whole = self.top.max(self.saved.whole);
                    if self.saved.bottom == 0 || (!more && !reached) {
                        self.saved.bottom = up_to;
                        self.saved.bottom_time = low_time.unwrap_or(self.saved.bottom_time);
                        self.saved.older = more;
                    }
                    self.from_top = false;
                } else if self.saved.whole == 0 && self.saved.bottom == 0 {
                    // Nothing was held: the newest page is the cache, older pages come when a view asks.
                    self.saved.whole = self.top;
                    self.saved.bottom = up_to;
                    self.saved.bottom_time = low_time.unwrap_or(0);
                    self.saved.older = true;
                    self.from_top = false;
                } else {
                    self.saved.resume = up_to;
                    self.saved.resume_time = low_time.unwrap_or(self.saved.resume_time);
                }
            }
            Ask::Older(_) => {
                self.saved.bottom = up_to;
                self.saved.bottom_time = low_time.unwrap_or(self.saved.bottom_time);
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
        self.rows.retain(|_, e| e.is_final);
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

    /// Of the person's own lines only those AS NEW AS this time are shown:
    /// transfers as old or older are unread (the gap of an unfinished walk;
    /// older pages at the node), and one of them may belong above an older
    /// line. (In its own second a transfer is under the person's own
    /// lines: [`order_key`].) 0: every transfer there is was walked.
    pub fn lines_from(&self) -> u32 {
        if self.saved.resume != 0 {
            self.saved.resume_time
        } else if self.saved.older && self.saved.bottom != 0 {
            self.saved.bottom_time
        } else {
            0
        }
    }

    /// A view that selects `last` lines and was given `shown` reaches past
    /// what was walked, and the node has older transfers.
    pub fn wants_older(&self, shown: usize, last: usize) -> bool {
        shown < last && self.saved.older && self.saved.resume == 0 && self.saved.bottom != 0
    }
}

// ------------------------------------------------------------------ lines

/// What a line of `me.history` is: the person traded as the taker;
/// proceeds of their orders were paid to them; they entered a pool; they
/// left one; a margin order of theirs borrowed at its posting and did not
/// trade; they moved funds into or out of a margin account.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    Took,
    #[default]
    Paid,
    Entered,
    Exited,
    Borrowed,
    Moved,
}

/// One line of `me.history` as the exchange answers it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    /// The line's number among the person's own, from 0.
    pub n: u64,
    pub kind: Kind,
    pub time: u32,
    pub market: u32,
    pub base_token: u32,
    pub quote_token: u32,
    pub side: String,
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub order: Option<u64>,
    /// The action was of the person's margin account of the market.
    pub margin: bool,
    /// What the action borrowed (atoms of the token it handed over) and
    /// paid back of the loan (atoms of the token owed), and the part of
    /// that which was interest: THE EXCHANGE'S OWN FIGURES of the line,
    /// none worked out here.
    pub borrowed: u64,
    pub repaid: u64,
    pub interest: u64,
    /// The token of the loan the action borrowed or paid back (what the
    /// three figures are atoms of), as the exchange says it; none: neither.
    pub loan_token: Option<u32>,
    /// Of funds moved: MARGIN, SPOT or WALLET.
    pub to: Option<String>,
}

/// The line as the views are given it. A trade: what the person got (a
/// buy: the base; a sell: the quote), both sides of the deal, its fee, and
/// its average price; the order the placing left resting. A payout: what
/// was paid, of each token; the one order, none: of several, summed. A
/// pool entered or left: what was paid into it for the shares (out of the
/// person's exchange balance: not incoming) or out of it for them
/// (incoming), of each token. A line of a MARGIN action says so, with
/// what the action borrowed, paid back, and the interest in that, as the
/// exchange's line has them. A loan at an order's posting: what was
/// borrowed, of the token the order offers. Funds moved: how much of which
/// token, and where to (incoming: into the margin account). (A forced
/// cover is no line of `me.history`: [`cover_entry`].)
pub fn entry(l: &Line) -> Entry {
    let common = Entry {
        seq: order_key(l.time, true, l.n),
        time: l.time,
        market: Some(l.market),
        order: l.order,
        incoming: true,
        mode: Some(if l.margin { "MARGIN" } else { "SPOT" }.to_string()),
        borrowed: l.margin.then_some(l.borrowed),
        repaid: l.margin.then_some(l.repaid),
        interest: l.margin.then_some(l.interest),
        loan_token: l.loan_token,
        ..Entry::default()
    };
    if l.kind == Kind::Borrowed {
        return Entry {
            what: what::BORROW.into(),
            side: Some(l.side.clone()),
            // (The loan's token is the exchange's to say: a loan's line has it.)
            token: l.loan_token.unwrap_or_default(),
            amount: l.borrowed,
            ..common
        };
    }
    if l.kind == Kind::Moved {
        return Entry {
            what: what::MOVE.into(),
            token: if l.base != 0 {
                l.base_token
            } else {
                l.quote_token
            },
            amount: if l.base != 0 { l.base } else { l.quote },
            incoming: l.to.as_deref() == Some("MARGIN"),
            to: l.to.clone(),
            ..common
        };
    }
    if l.kind == Kind::Took {
        let buy = l.side == BUY;
        return Entry {
            what: what::FILL.into(),
            side: Some(l.side.clone()),
            token: if buy { l.base_token } else { l.quote_token },
            amount: if buy { l.base } else { l.quote },
            base: Some(l.base),
            quote: Some(l.quote),
            fee: Some(l.fee),
            avg: (l.base != 0).then_some(Ratio {
                quote: l.quote,
                base: l.base,
            }),
            ..common
        };
    }
    Entry {
        what: match l.kind {
            Kind::Entered => what::ENTER,
            Kind::Exited => what::EXIT,
            _ => what::PAYOUT,
        }
        .into(),
        token: if l.base != 0 {
            l.base_token
        } else {
            l.quote_token
        },
        amount: if l.base != 0 { l.base } else { l.quote },
        incoming: l.kind != Kind::Entered,
        base: (l.base != 0).then_some(l.base),
        quote: (l.quote != 0).then_some(l.quote),
        ..common
    }
}

/// THE LINE OF THE FORCED COVERS OF A LOAN that one hand-over is for (all of
/// the loan's group since its row was last written, said together: the
/// exchange says them so), in a market of tokens `base` and `quote`. THE
/// EXCHANGE'S OWN FIGURES, none worked out here: what leaves the margin
/// account (`sold`, the charge in it), of the market's token that is not
/// owed; what is owed less (`repaid`); the charge, of the token sold; the
/// time of the last of the covers. `side`: SELL where the quote token is
/// owed (base was sold), BUY where the base is (it was bought back).
pub fn cover_entry(market: u32, base: u32, quote: u32, c: &Cover, now: u32) -> Entry {
    let sells = c.token == quote;
    let (b, q) = if sells {
        (c.sold, c.repaid)
    } else {
        (c.repaid, c.sold)
    };
    // (Its place among the lines of its second: above the exchange's lines, by its number on the tape.)
    let low = 0x4000_0000 | (((c.seq >> 32) & 0x7fff) << 15) | (c.seq & 0x7fff);
    Entry {
        seq: order_key(c.time, true, low),
        time: c.time,
        what: what::FORCED_COVER.into(),
        market: Some(market),
        side: Some(if sells { SELL } else { BUY }.to_string()),
        token: c.token,
        amount: c.repaid,
        incoming: false,
        base: Some(b),
        quote: Some(q),
        fee: Some(c.charge),
        fee_token: Some(if sells { base } else { quote }),
        avg: (b != 0).then_some(Ratio { quote: q, base: b }),
        is_final: now.saturating_sub(c.time) > FINAL_AGE_S,
        mode: Some("MARGIN".to_string()),
        borrowed: Some(0),
        repaid: Some(c.repaid),
        // (The exchange says no interest of a cover's payment.)
        interest: None,
        loan_token: Some(c.token),
        ..Entry::default()
    }
}

/// THE PLACE OF A LINE IN THE ONE LIST, and its name to the views (`seq`):
/// by its time; within a second a deposit or a withdrawal (by its
/// transfer's seq) under the person's own lines (by their number).
pub fn order_key(time: u32, own_line: bool, low: u64) -> u64 {
    ((time as u64) << 32) | ((own_line as u64) << 31) | (low & 0x7fff_ffff)
}

/// What the exchange said beside the lines, of the market of the person's
/// last own action: the market's records handed over and taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stand {
    pub handed: u64,
    pub done: u64,
}

/// One read of `me.history`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineAsk {
    /// None: from the newest. Else the lines under this number.
    pub before: Option<u64>,
    /// The block the read is to be answered at, at the least (0: any).
    pub at: u32,
    /// The market whose [`Stand`] is asked with the newest lines.
    pub market: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lines {
    /// The lines held, by their number.
    pub rows: BTreeMap<u64, Entry>,
    /// The newest lines are to be read: at this block at the least.
    pub due: Option<u32>,
    /// A read is out.
    pub asked: Option<LineAsk>,
    /// The walk down under way: the next `before`.
    walk: Option<u64>,
    /// The lines were read down to the oldest the exchange keeps, once.
    pub whole: bool,
    /// The block the newest lines were last read at (0: never).
    pub read: u32,
    /// The person's last own action that the index is to have said: its
    /// market and its block.
    pub acted: Option<(u32, u32)>,
    /// When the lines were last read a line may have been missing: the
    /// index had not said that action, or the node answered at an earlier
    /// block than was asked for. The block that read was answered at, and
    /// the block it had asked for.
    pub behind: Option<(u32, u32)>,
}

/// At first, and after `forget`: nothing is held and the lines are to be
/// read.
impl Default for Lines {
    fn default() -> Lines {
        Lines {
            rows: BTreeMap::new(),
            due: Some(0),
            asked: None,
            walk: None,
            whole: false,
            read: 0,
            acted: None,
            behind: None,
        }
    }
}

impl Lines {
    /// SOMETHING OF THE PERSON'S HAPPENED IN BLOCK `block`: their own action
    /// was applied in it (in `market`, where it has one), an event of an
    /// order of theirs is of it, or the wallet says a balance of theirs
    /// moved as of it. Its line is in an answer as of that block: lines
    /// that were read as of that block or a later one hold it already
    /// (the same action is heard of up to three times, in any order); else
    /// they are to be read as of it at the least.
    pub fn note(&mut self, block: u32, market: Option<u32>) {
        if block <= self.read {
            return;
        }
        self.due = Some(self.due.unwrap_or(0).max(block));
        if let Some(market) = market {
            self.acted = Some((market, block));
        }
    }

    /// The person asks again (Refresh).
    pub fn again(&mut self) {
        self.due = Some(self.due.unwrap_or(0));
    }

    /// A block was heard of. Lines that were answered at an earlier block
    /// than was asked for are read again once a later block than that
    /// answer's exists: as of the block that was asked for and not given.
    /// (Lines that are behind because the index had not taken a record are
    /// not: a later block does not bring a record that was not taken.)
    pub fn heard(&mut self, block: u32) -> bool {
        let Some((read_at, asked)) = self.behind else {
            return false;
        };
        if read_at >= asked || block <= read_at || self.due.is_some() {
            return false;
        }
        self.due = Some(asked);
        true
    }

    /// What to ask now, if anything; it is then under way.
    pub fn next(&mut self) -> Option<LineAsk> {
        if self.asked.is_some() {
            return None;
        }
        self.asked = if let Some(before) = self.walk {
            Some(LineAsk {
                before: Some(before),
                at: 0,
                market: None,
            })
        } else {
            self.due.take().map(|at| LineAsk {
                before: None,
                at,
                market: self.acted.map(|(market, _)| market),
            })
        };
        self.asked
    }

    /// The read did not come: it is due as it was.
    pub fn failed(&mut self) {
        if let Some(ask) = self.asked.take() {
            if ask.before.is_none() {
                self.due = Some(self.due.unwrap_or(0).max(ask.at));
            }
        }
    }

    /// The read asked for: its lines, newest first; the block it was
    /// answered at; and, with the newest lines, how the index stands in the
    /// market of the person's last action.
    pub fn page(&mut self, lines: Vec<Line>, block: u32, stand: Option<Stand>, now: u32) {
        let Some(asked) = self.asked.take() else {
            return;
        };
        let full = lines.len() >= LINES_PAGE;
        let low = lines.last().map(|l| l.n);
        if asked.before.is_none() {
            // THE NODE ANSWERED AT AN EARLIER BLOCK THAN WAS ASKED FOR (it did not have that block yet, and the
            // client gave what it had): what was noted may lack its line.
            let mut behind = block < asked.at;
            // HAS THE INDEX SAID THE PERSON'S LAST ACTION? It has when every record of the market handed over
            // was taken (the answer is of that action's block or a later one, so the action's record is one
            // of those handed over). Without an action to ask of, nothing is claimed either way.
            let asked_of = self
                .acted
                .filter(|(market, _)| asked.market == Some(*market));
            if let (Some(_), Some(stand)) = (asked_of, stand) {
                if stand.handed == stand.done {
                    self.acted = None;
                } else {
                    behind = true;
                }
            }
            self.behind = behind.then_some((block, asked.at));
            self.read = block;
            // What this read answered is due no more. (An action of ANOTHER market, noted while the read was
            // out, is: its market's stand was not asked.)
            let settled = self
                .acted
                .is_none_or(|(market, _)| asked.market == Some(market));
            if settled && self.due.is_some_and(|at| at <= block) {
                self.due = None;
            }
            // What is held from the page's oldest up and is not in the page was of a fork that is gone.
            let given: Vec<u64> = lines.iter().map(|l| l.n).collect();
            let from = low.unwrap_or(0);
            self.rows.retain(|n, _| *n < from || given.contains(n));
        }
        for l in &lines {
            let mut e = entry(l);
            e.is_final = now.saturating_sub(e.time) > FINAL_AGE_S;
            self.rows.insert(l.n, e);
        }
        // Down to what is held, or to the oldest line the exchange keeps: a page that is not full ends there.
        let joined =
            low.is_some_and(|low| low == 0 || (self.whole && self.rows.contains_key(&(low - 1))));
        if !full || joined {
            self.walk = None;
            self.whole = true;
        } else {
            self.walk = low;
        }
    }

    /// The chain switched forks: nothing of the other fork stands (a
    /// line's number may be another line's now), and the lines are read
    /// again from the newest.
    pub fn reset(&mut self) {
        self.rows.clear();
        self.asked = None;
        self.walk = None;
        self.whole = false;
        self.read = 0;
        self.due = Some(self.due.unwrap_or(0));
    }

    /// A read is due or under way: what is held is not yet the answer.
    pub fn reading(&self) -> bool {
        self.due.is_some() || self.asked.is_some() || self.walk.is_some()
    }

    /// Of the transfers only those NEWER than this time are shown while
    /// the walk down is unfinished: lines as old are unread, and one of
    /// them may belong above a transfer as old. 0: none are.
    pub fn shown_after(&self) -> u32 {
        match self.walk {
            Some(_) => self.rows.values().next().map_or(0, |oldest| oldest.time),
            None => 0,
        }
    }
}

/// THE ONE LIST: newest first, at most `last` lines before `before` (a
/// line's `seq`) that fit. Deposits and withdrawals from the transfers
/// walked, the person's trades and payouts from their own lines; and
/// `covers`, the lines of the forced covers of the person's loans
/// ([`cover_entry`]).
#[allow(clippy::too_many_arguments)]
pub fn select(
    transfers: &Reader,
    lines: &Lines,
    covers: &[Entry],
    market: Option<u32>,
    what: Option<&[String]>,
    order: Option<u64>,
    last: usize,
    before: Option<u64>,
) -> Vec<Entry> {
    let from = transfers.lines_from();
    let after = lines.shown_after();
    let own = lines
        .rows
        .values()
        .chain(covers)
        .filter(|e| e.time >= from)
        .cloned();
    // (Above an unfinished walk's gap every transfer is shown; below it only once it is closed.)
    let moved = transfers
        .rows
        .range(transfers.saved.resume..)
        .map(|(_, e)| e)
        .filter(|e| after == 0 || e.time > after)
        .map(|e| Entry {
            seq: order_key(e.time, false, e.seq),
            ..e.clone()
        });
    let mut out: Vec<Entry> = own
        .chain(moved)
        .filter(|e| {
            before.is_none_or(|b| e.seq < b)
                && market.is_none_or(|m| e.market == Some(m))
                && what.is_none_or(|w| w.iter().any(|w| *w == e.what))
                && order.is_none_or(|o| e.order == Some(o))
        })
        .collect();
    out.sort_by(|a, b| b.seq.cmp(&a.seq));
    out.truncate(last);
    out
}
