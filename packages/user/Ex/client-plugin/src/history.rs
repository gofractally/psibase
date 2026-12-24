//! THE HISTORY (`plugin.schema`, "History reader"). Pure: what is held,
//! what to ask next, and what an answer changes. The asking and the
//! device's table are the caller's.
//!
//! A LINE OF THE HISTORY IS READ FROM ONE OF THREE PLACES, and from nowhere
//! else; NO KIND OF LINE HAS TWO SOURCES, and none falls back on the other:
//!
//! - THE PERSON'S TRANSFERS WITH `ex`, from the wallet's record of the
//!   person's own history ([`Reader`]; `seam_transfers.rs`, the wallet's
//!   live `transfersWith`): a deposit and a withdrawal (DEPOSIT,
//!   WITHDRAW), the proceeds of an order paid to them (PAYOUT, one line an
//!   order), funds moved into or out of a margin account (MOVE), and a
//!   pool entered or left (ENTER, EXIT). Which transfer is which line is
//!   `memo.rs`'s to say, and each line is ONE transfer: every other
//!   transfer (the legs of a trade, a cancel's give-back, a loan and its
//!   payment) is walked past and kept nowhere, and nothing is put
//!   together from legs. The wallet keeps a person's transfers for 548
//!   days.
//! - THE EXCHANGE'S OWN LINES OF THE PERSON, `me.history` ([`Lines`]):
//!   what only the exchange knows. The trades they made as the taker, with
//!   the price and the fee (FILL); a loan taken when an order was posted
//!   (BORROW); a loan paid back by a payout or by a move into the margin
//!   account, with the interest in it (REPAY). The exchange's index keeps
//!   the newest of them, a line an action of the person's own, and answers
//!   them to the person alone. ITS LINES OF A PAYOUT, A MOVE AND A POOL
//!   ARE NOT SHOWN: the transfer says each of those. Of such a line only
//!   what the transfer cannot say is shown, as a line of its own: what it
//!   paid back of a loan and the interest in that (REPAY).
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
//! THE TRANSFERS. The wallet gives them NEWEST FIRST, a page at a time:
//! what it kept of the entries of the person's history that it read, the
//! number of the last entry it READ (`up_to`: where the next page goes on
//! from) and whether older entries were not read (`more`). A PAGE MAY HOLD
//! FEW TRANSFERS, OR NONE, WITH `more` TRUE (the person's other transfers
//! are read past by the wallet): a walk asks from the newest, then after
//! `up_to` while `more` is true, and STOPS when a page reaches the newest
//! seq the device already holds whole, or `more` is false. It never judges
//! by a page's length. A walk that is interrupted leaves a gap between
//! what is new and what was held: the seq walked down to is kept
//! ([`Saved::resume`]) and the walk goes on from there next time, before
//! the cache is called whole. A record is FINAL (kept on the device, never
//! read again) when a later read gave it again unchanged, or when it is
//! older than [`FINAL_AGE_S`] by the device's clock.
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
//! lines that is older than the oldest entry the wallet read is shown (an
//! unread page may hold a deposit that belongs above it): the view asks
//! for the older page first. Below the gap of an unfinished walk no
//! transfer is shown until the gap is closed. THE EXCHANGE KEEPS FEWER
//! LINES THAN THE WALLET KEEPS TRANSFERS: once its lines are read down to
//! the oldest it keeps, every transfer walked is shown, however old.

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
    /// Every entry of the person's history with a number in `(bottom,
    /// whole]` was read, and what is a line of it is held. 0: nothing.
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

/// What to ask of the wallet's `transfersWith` next.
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
/// is one ([`crate::memo::decode`]); none: a transfer that is walked past.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Walked {
    pub seq: u64,
    pub time: u32,
    pub line: Option<Entry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reader {
    /// The lines held that are a transfer's, by the transfer's seq.
    pub rows: BTreeMap<u64, Entry>,
    pub saved: Saved,
    /// Something says newer records may exist (the app opened; an event of
    /// the person's own transaction): a walk from the newest is due.
    pub due: bool,
    /// A walk is under way: its page was asked for and has not come.
    pub asked: Option<Ask>,
    /// A page came since the app was opened: what is held is what the
    /// wallet said of the person's transfers, be it none. (Until then
    /// only what the device kept is held, and of a new device nothing:
    /// that is not "no transfers".)
    pub read: bool,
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
    /// line not yet said), `up_to` (the number of the last entry of the
    /// person's history the wallet READ: the next `before`; it is past the
    /// page's last transfer where the wallet left entries out, and a page
    /// may hold no transfer at all), `low_time` (the time of that entry),
    /// `more`.
    pub fn page(
        &mut self,
        rows: Vec<Walked>,
        up_to: u64,
        low_time: u32,
        more: bool,
        now: u32,
    ) -> Changed {
        let Some(asked) = self.asked.take() else {
            return Changed::default();
        };
        self.read = true;
        let before = self.saved.clone();
        let hi = asked.before().unwrap_or(u64::MAX);
        let mut keep = Vec::new();
        // What is held in the page's range and not final, and is not in the
        // page: it was of a fork that is gone.
        let lo = if more { up_to } else { 0 };
        let given: Vec<u64> = rows.iter().map(|r| r.seq).collect();
        self.rows
            .retain(|seq, e| e.is_final || *seq < lo || *seq >= hi || given.contains(seq));
        // How far down the page reached, in time: the last entry the wallet read, which is as old as the
        // page's last transfer or older. (A page that read nothing says no time.)
        let low_time = (up_to != 0).then_some(low_time);
        // The page read down to what is held whole: by the last entry READ, though none of the entries down
        // there is a transfer of the page (the person's other transfers are read past).
        let mut reached = up_to != 0 && up_to <= self.saved.whole;
        for row in rows {
            reached |= row.seq <= self.saved.whole;
            // (A transfer that is no line is walked past.)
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
        // The newest transfer of a walk from the top: what is whole reaches up to it when the walk ends. (Of a
        // newest page that holds no transfer: up to the last entry it read. Every entry from the newest down
        // to there was read, and none is a transfer with the exchange.)
        if asked == Ask::Newer(None) {
            self.top = given.first().copied().unwrap_or(up_to);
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

/// The line as the views are given it, of a line that only the exchange
/// can say; of every other line an entry of no kind ([`what::NONE`]),
/// which is held for its number and its time and never shown.
///
/// A trade (FILL): what the person got (a buy: the base; a sell: the
/// quote), both sides of the deal, its fee, and its average price; the
/// order the placing left resting; of a MARGIN order, what the action
/// borrowed, paid back, and the interest in that. A loan at an order's
/// posting (BORROW): what was borrowed, of the token the order offers. A
/// LOAN PAID BACK BY A PAYOUT OR BY A MOVE INTO THE MARGIN ACCOUNT (REPAY):
/// how much of the token owed, and the interest in that; the payout's one
/// order, or that it was a move (`to`).
///
/// NOT SHOWN, because the person's transfer says each (`memo.rs`): a
/// payout, a move, a pool entered or left. A payout's and a move's line is
/// read only for what it paid back of a loan; one that paid nothing back
/// says nothing here.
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
    match l.kind {
        Kind::Borrowed => Entry {
            what: what::BORROW.into(),
            side: Some(l.side.clone()),
            // (The loan's token is the exchange's to say: a loan's line has it.)
            token: l.loan_token.unwrap_or_default(),
            amount: l.borrowed,
            ..common
        },
        Kind::Took => {
            let buy = l.side == BUY;
            Entry {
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
            }
        }
        // The loan's part of a payout or of a move, where it has one. (What was paid out or moved, and to
        // where, is the transfer's line.)
        Kind::Paid | Kind::Moved if l.margin && (l.repaid != 0 || l.borrowed != 0) => Entry {
            what: what::REPAY.into(),
            token: l.loan_token.unwrap_or_default(),
            amount: l.repaid,
            incoming: false,
            to: (l.kind == Kind::Moved).then(|| l.to.clone()).flatten(),
            ..common
        },
        Kind::Paid | Kind::Moved | Kind::Entered | Kind::Exited => Entry {
            seq: common.seq,
            time: l.time,
            what: what::NONE.into(),
            ..Entry::default()
        },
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
/// by its time; within a second a line that is a transfer (by the
/// transfer's seq) under the exchange's own lines (by their number).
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
/// line's `seq`) that fit. From the transfers walked, the lines a transfer
/// is; from the exchange's own lines of the person, those that only the
/// exchange can say ([`entry`]): a line it keeps of something a transfer
/// says is not shown a second time; and `covers`, the lines of the forced
/// covers of the person's loans ([`cover_entry`]).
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
        .filter(|e| e.what != what::NONE && e.time >= from)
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
