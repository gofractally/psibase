//! The plugin's picture of psi: what it has read of the chain, kept in its
//! own memory, and what the person did here that the chain has not yet
//! said. Every answer of a live query is made from it. It is built as it
//! is asked about and gone with the instance: nothing of it is kept
//! anywhere else, and nothing repairs it.
//!
//! IT IS HELD IN PARTS ([`Part`]), each read whole and each kept current
//! by the service's events: what psi runs by with its totals, its budget
//! lines and what rolled over; the pools of one closing; one day's btc pool; one maturity's
//! bond token; what falls due at a span of closings; the person's own
//! payments. A query selects parts; a part
//! that is not held is read from the node, once, and from then on the
//! events say every change of it (`psi_core::ui::PsiUi`: each carries new
//! values whole, so an event applied twice changes nothing).
//!
//! HOW IT LEARNS OF A CHANGE.
//! - The person's own: at once, as an UNCONFIRMED change laid over what
//!   is held ([`Change`]); when the chain has applied it, it is put into
//!   what is held as of that block; if the chain refuses, the change is
//!   dropped and what was held shows again.
//! - Anybody's, FOLLOWED: while a live query is open the plugin keeps ONE
//!   subscription to its service. An event of a part that is held replaces
//!   that part's rows; an event of a part that is not held is dropped.
//!   Nothing is read.
//! - Anybody's, NOT FOLLOWED (the node has no place for another
//!   subscriber, the connection was lost and is not yet back): NOTHING IS
//!   READ AS TIME PASSES. What a query selects is read when the query is
//!   OPENED, and once after a change of the person's own was applied.
//!   Every answer says which of the two it is (`Live::followed`).
//!
//! THE SUBSCRIPTION ([`follow`]) is as Profiles': when it ends the plugin
//! subscribes again at once and keeps no pause of its own (the host holds
//! the next one until the node can be asked); following counts as begun
//! with the first update after the subscription's answer; what is held as
//! of a block before that answer may have missed a change, and is read
//! once more.
//!
//! WHAT THE PERSON HOLDS AT PSI is not psi's to say: the token service
//! keeps it, and the wallet's plugin says it, live ([`watch_wallet`]).
//!
//! HOW THE NODE IS READ: GraphQL text answered as JSON ([`text`],
//! [`read_node`]), as Profiles reads. A KNOWN GAP (the client-state
//! audit's D5): a compiled query is what the pattern wants.

use crate::api::{self, live};
use crate::wallet;
use psi_core::ui::PsiUi;
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::{self as pcp, host, live::Live, stamp::Stamp, Error, Result, Signal};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// The most parts one query to the service names.
const READ_AT_ONCE: usize = 48;
/// The most of the person's payments held of each kind: the query service's page.
pub const MAX_ROWS: usize = 64;
/// The closings one [`Part::Due`] spans: the most the query service reads
/// in one `maturing`.
pub const DUE_SPAN: u32 = 128;

/// A part of the picture: read whole, and kept current by its events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// What psi runs by, its totals, its budget lines, and from which
    /// pool on each kind of pool has its amount still for sale.
    Head,
    /// The pools of a closing.
    Closing(u32),
    /// A day's btc pool.
    Day(u32),
    /// The token of the bond that matures at a closing.
    Bond(u32),
    /// The bonds that have a token: the first [`MAX_ROWS`] by maturity.
    Bonds,
    /// What falls due at the closings `n * DUE_SPAN` to
    /// `n * DUE_SPAN + 127`: the bonds that mature at each.
    Due(u32),
    /// The signed-in person's own payments.
    Mine,
}

/// The parts a query selected.
pub type Reads = BTreeSet<Part>;

/// What is known of a part that is held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Meta {
    /// The block it is as of (0: none was said).
    block: u32,
    /// The first block whose events are not yet all in it: the block
    /// after the one it was read at; the block of the last event put into
    /// it (more of that block may follow).
    events_from: u32,
    /// It may have missed a change: it is read before it is answered from.
    stale: bool,
}

/// What psi runs by, as the service says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Config {
    pub token: u32,
    pub btc: u32,
    pub anchor: u32,
    pub period: u32,
    pub day: u32,
    pub for_sale: u64,
    pub btc_rate: u64,
    pub precision: u8,
    pub btc_precision: u8,
}

impl Config {
    pub fn calendar(&self) -> psi_core::Calendar {
        psi_core::Calendar {
            anchor: self.anchor,
            period: self.period,
            day: self.day,
        }
    }
}

/// The service's totals.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    pub reserves: u64,
    pub sold: u64,
    pub redeemed: u64,
    pub paid_lines: u64,
    pub paid_btc: u64,
    pub minted_lines: u64,
    pub minted_redeem: u64,
    pub minted_btc: u64,
    pub btc: u64,
}

/// One of the person's payments into a pool, with the pool's own totals.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BidRow {
    pub paid: u64,
    pub pool_paid: u64,
    pub pool_bonds: u64,
}

/// One of the person's payments into a day, with the day's own totals.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BtcBidRow {
    pub paid: u64,
    pub day_btc: u64,
    pub day_psi: u64,
}

/// The person's own payments as held.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mine {
    pub bids: BTreeMap<(u32, u8), BidRow>,
    pub more_bids: bool,
    pub btc_bids: BTreeMap<u32, BtcBidRow>,
    pub more_btc_bids: bool,
}

/// What the person did here and the chain has not yet said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// `amount` more of psi into a pool.
    Bid { closing: u32, term: u8, amount: u64 },
    /// `amount` more of btc into a day.
    BtcBid { day: u32, amount: u64 },
    /// A payment into a pool taken (as tokens, or redeemed): its row goes.
    BidGone { closing: u32, term: u8 },
    /// A day's psi taken: its row goes.
    BtcBidGone { day: u32 },
    /// Something whose effect only the chain says (a budget line paid,
    /// tokens redeemed or moved in the token service).
    Other,
}

/// Where the one subscription to the service's events is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Status {
    /// No live query is open: there is none.
    #[default]
    Idle,
    /// Asked for, and the host has not yet said how it went.
    Starting,
    /// The node sends this plugin the service's events.
    Following,
    /// It ended, and the next one has not begun to be followed.
    Ended,
}

/// Where the live query on the wallet's plugin is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Asked {
    #[default]
    No,
    Open,
    /// It ended by itself: not opened again for the same tokens until a
    /// view opens a query anew.
    Ended,
}

/// What the wallet's plugin said the person holds at psi.
#[derive(Debug, Default)]
struct Wallet {
    status: Asked,
    /// The tokens the open query names.
    tokens: Vec<u32>,
    /// By token; none: the wallet has not answered yet.
    rows: Option<BTreeMap<u32, u64>>,
    /// Why it could not say; empty otherwise.
    failed: String,
    followed: bool,
}

/// What the wallet's plugin said of psi's token: how much was issued and
/// how much retired.
#[derive(Debug, Default)]
struct Issued {
    status: Asked,
    /// The token the open query names.
    token: u32,
    /// (issued, retired); none: the wallet has not answered yet.
    said: Option<(u64, u64)>,
    /// Why it could not say; empty otherwise.
    failed: String,
    followed: bool,
}

/// The pools and days the events of one block said: a payment's own event
/// comes after its pool's, and takes the pool's totals from here where
/// the pool's closing is not held.
#[derive(Debug, Default)]
struct Said {
    block: u32,
    pools: BTreeMap<(u32, u8), (u64, u64)>,
    days: BTreeMap<u32, (u64, u64)>,
}

#[derive(Default)]
struct State {
    /// Whose `Part::Mine` is held.
    user: String,
    meta: BTreeMap<Part, Meta>,
    config: Option<Config>,
    totals: Totals,
    lines: BTreeMap<u8, live::Line>,
    /// WHAT ROLLED OVER, of `Part::Head`: term (0: the day's btc pool) ->
    /// the first closing (day) whose pool of that kind has not sold. A
    /// kind that is not among them carries nothing.
    carry: BTreeMap<u8, u32>,
    /// (closing, term) -> (paid, bonds).
    pools: BTreeMap<(u32, u8), (u64, u64)>,
    /// day -> (btc, psi).
    days: BTreeMap<u32, (u64, u64)>,
    /// maturity -> token.
    bonds: BTreeMap<u32, u32>,
    /// `Part::Bonds`: maturity -> token of the first [`MAX_ROWS`] bonds
    /// that have one, and whether there are others after them.
    listed: BTreeMap<u32, u32>,
    more_listed: bool,
    /// maturity -> (sold, redeemed) of the bonds that mature then.
    due: BTreeMap<u32, (u64, u64)>,
    mine: Mine,
    /// Why the person's own could not be read, in the service's words.
    mine_failed: Option<String>,
    /// The wallet said the person has accepted psi (`accepted_by`).
    accepted: bool,
    said: Said,
    wallet: Wallet,
    issued: Issued,
    /// In the order they were made.
    unconfirmed: Vec<(u64, Change)>,
    /// The open live queries, and what each selected last.
    readers: BTreeMap<u64, Reads>,
    /// What is being asked of the node now.
    reading: Reads,
    /// Of that: what was asked before following began, whose answer may
    /// be of a block before it.
    asked_before: Reads,
    status: Status,
    /// While following: the block of the subscription's answer.
    follow_from: u32,
    next: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// Something a live query may select changed.
    static CHANGED: Signal = Signal::new();
    /// A read of the node ended.
    static READ: Signal = Signal::new();
    /// The live query on the wallet's plugin; dropped, it is withdrawn.
    static WATCH: RefCell<Option<pcp::live::Watch>> = const { RefCell::new(None) };
    /// The one for how much psi there is.
    static ISSUED: RefCell<Option<pcp::live::Watch>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// The signal every live query waits on.
pub fn changed() -> Signal {
    CHANGED.with(Signal::clone)
}

/// Says that something a live query may select changed: each open query is
/// evaluated again, and answered again if its answer differs.
pub fn announce() {
    CHANGED.with(Signal::notify_all);
}

/// The module as it is when it starts: nothing held. For this crate's
/// tests, which start it again in one process (a real module starts with
/// new memory).
#[doc(hidden)]
pub fn start_again_for_tests() {
    WATCH.with(|w| w.borrow_mut().take());
    ISSUED.with(|w| w.borrow_mut().take());
    with(|s| *s = State::default());
}

// ------------------------------------------------------ what is held, read

/// The wallet said `user` has accepted psi. It is kept while the picture
/// is still that person's (the answer may come after somebody else signed in).
pub fn accepted_by(user: &str) {
    let news = with(|s| {
        let news = s.user == user && !s.accepted;
        s.accepted |= news;
        news
    });
    if news {
        announce();
    }
}

/// Whether the person is known to have accepted psi.
pub fn accepted() -> bool {
    with(|s| s.accepted)
}

/// The person the picture is for. Another person's payments and holdings
/// are other rows: nothing held of one is the next one's.
pub fn user_is(user: &str) {
    let other = with(|s| {
        if s.user == user {
            return false;
        }
        s.user = user.to_string();
        s.meta.remove(&Part::Mine);
        s.mine = Mine::default();
        s.mine_failed = None;
        s.accepted = false;
        s.unconfirmed.clear();
        s.wallet = Wallet::default();
        // (The wallet says a token's totals to a signed-in person: who asks matters.)
        s.issued = Issued::default();
        true
    });
    if other {
        WATCH.with(|w| w.borrow_mut().take());
        ISSUED.with(|w| w.borrow_mut().take());
        announce();
    }
}

pub fn config() -> Option<Config> {
    with(|s| s.config)
}

pub fn totals() -> Totals {
    with(|s| s.totals)
}

pub fn lines() -> Vec<live::Line> {
    with(|s| s.lines.values().cloned().collect())
}

/// WHAT THE POOL OF `term` AT `closing` SELLS WHILE IT HAS TAKEN NO
/// PAYMENT: what one pool sells, and what rolled over into it from the
/// closings before at which that term's pool sold nothing (as the service
/// counts it at the pool's first payment). Of `Part::Head`.
pub fn for_sale(closing: u32, term: u8) -> u64 {
    with(|s| s.for_sale(closing, term))
}

/// The same of the day's btc pool: the psi `day` sells while nobody has
/// paid in.
pub fn day_psi(day: u32) -> u64 {
    with(|s| s.day_psi(day))
}

/// The pools held of the closings `from` to `to`: (closing, term) -> (paid, bonds).
pub fn pools(from: u32, to: u32) -> BTreeMap<(u32, u8), (u64, u64)> {
    with(|s| {
        s.pools
            .range((from, 0)..=(to, u8::MAX))
            .map(|(k, v)| (*k, *v))
            .collect()
    })
}

/// The days held of `from` to `to`: day -> (btc, psi).
pub fn days(from: u32, to: u32) -> BTreeMap<u32, (u64, u64)> {
    with(|s| s.days.range(from..=to).map(|(k, v)| (*k, *v)).collect())
}

pub fn bond(maturity: u32) -> Option<u32> {
    with(|s| s.bonds.get(&maturity).copied())
}

/// The bonds that have a token, as far as they are listed (maturity ->
/// token), and whether psi has made others after them.
pub fn bonds_listed() -> (BTreeMap<u32, u32>, bool) {
    with(|s| (s.listed.clone(), s.more_listed))
}

/// What is held of the bonds that mature at the closings `from` to `to`:
/// maturity -> (sold, redeemed).
pub fn due(from: u32, to: u32) -> BTreeMap<u32, (u64, u64)> {
    if to < from {
        return BTreeMap::new();
    }
    with(|s| s.due.range(from..=to).map(|(k, v)| (*k, *v)).collect())
}

/// The person's own payments as held; the service's words where they
/// could not be read.
pub fn mine() -> std::result::Result<Mine, String> {
    with(|s| match &s.mine_failed {
        Some(why) => Err(why.clone()),
        None => Ok(s.mine.clone()),
    })
}

/// What the wallet said the person holds at psi: by token (none: it has
/// not answered yet), and why it could not say.
pub fn held_at_psi() -> (Option<BTreeMap<u32, u64>>, String) {
    with(|s| (s.wallet.rows.clone(), s.wallet.failed.clone()))
}

/// The person's unconfirmed changes, in the order made.
pub fn unconfirmed() -> Vec<Change> {
    with(|s| s.unconfirmed.iter().map(|(_, change)| *change).collect())
}

/// The latest block what is held of `selected` is as of: the block an
/// answer made from it is as of. (0: nothing of it says a block.)
pub fn as_of(selected: &Reads) -> u32 {
    with(|s| {
        selected
            .iter()
            .filter_map(|part| s.meta.get(part))
            .map(|m| m.block)
            .max()
            .unwrap_or(0)
    })
}

/// Whether the node sends this plugin the service's events now.
pub fn following() -> bool {
    with(|s| s.status == Status::Following)
}

/// What an answer says of itself (`Live::followed`): false once a
/// subscription has ended and until the next is followed. (Asked for and
/// not yet heard of counts as followed: what is held then was read just
/// now, and what it missed until following begins is read then.)
pub fn followed() -> bool {
    with(|s| matches!(s.status, Status::Starting | Status::Following))
}

/// Whether the wallet's plugin says its answer is followed too.
pub fn wallet_followed() -> bool {
    with(|s| s.wallet.rows.is_none() || s.wallet.followed)
}

/// What the wallet said of psi's token: (issued, retired) (none: it has
/// not answered yet), and why it could not say.
pub fn issued() -> (Option<(u64, u64)>, String) {
    with(|s| (s.issued.said, s.issued.failed.clone()))
}

/// Whether the wallet's plugin says that answer is followed.
pub fn issued_followed() -> bool {
    with(|s| s.issued.said.is_none() || s.issued.followed)
}

/// Of `wanted`, what is not held or may have missed a change.
pub fn to_read(wanted: &Reads) -> Reads {
    with(|s| {
        wanted
            .iter()
            .filter(|part| !s.meta.get(*part).is_some_and(|m| !m.stale))
            .copied()
            .collect()
    })
}

/// What is held of `wanted` is read before it is next answered from.
pub fn stale(wanted: &Reads) {
    with(|s| {
        for part in wanted {
            if let Some(m) = s.meta.get_mut(part) {
                m.stale = true;
            }
        }
    })
}

// ------------------------------------------------ the person's own changes

/// The person did this now: it shows at once, marked as not yet confirmed.
/// The handle is given to [`confirm`] or [`drop_change`].
pub fn begin(change: Change) -> u64 {
    let id = with(|s| {
        s.next += 1;
        let id = s.next;
        s.unconfirmed.push((id, change));
        id
    });
    announce();
    id
}

/// The chain refused it (or it never got there): what was held shows again.
pub fn drop_change(id: u64) {
    with(|s| s.unconfirmed.retain(|(held, _)| *held != id));
    announce();
}

/// The chain applied it, in `block`: it is put into what is held, as of
/// that block. What is already held as of that block or a later one has
/// it (the service's events of it, or a read, came first) and is left as
/// it is. The events of that block, which say the same values whole, still
/// apply after this.
///
/// While the service's events are not followed, what the open queries
/// select is then read from the node, once.
pub fn confirm(id: u64, block: Option<Stamp>) {
    let known = with(|s| {
        let Some(at) = s.unconfirmed.iter().position(|(held, _)| *held == id) else {
            return false;
        };
        let (_, change) = s.unconfirmed.remove(at);
        s.applied(change, block.as_ref().map_or(0, |b| b.number));
        true
    });
    announce();
    if known && !following() {
        pcp::spawn(read_selected());
    }
}

impl State {
    fn for_sale(&self, closing: u32, term: u8) -> u64 {
        let each = self.config.map_or(0, |c| c.for_sale);
        let since = self.carry.get(&term).copied().unwrap_or(closing);
        psi_core::rolled(each, since, closing)
    }

    fn day_psi(&self, day: u32) -> u64 {
        let each = self.config.map_or(0, |c| c.btc_rate);
        let since = self.carry.get(&psi_core::DAY_POOL).copied().unwrap_or(day);
        psi_core::rolled(each, since, day)
    }

    /// Whether what is held of `part` lacks what was applied in `block`:
    /// it is held, and not as of that block or later.
    fn lacks(&self, part: Part, block: u32) -> bool {
        self.meta
            .get(&part)
            .is_some_and(|m| block == 0 || m.block < block)
    }

    /// What is held of `part` now has something of `block` in it.
    fn touch(&mut self, part: Part, block: u32) {
        if let Some(m) = self.meta.get_mut(&part) {
            if block != 0 {
                m.block = m.block.max(block);
                m.events_from = block;
            }
        }
    }

    fn mine_held(&self) -> bool {
        self.mine_failed.is_none()
    }

    /// The person's own change, applied by the chain in `block`.
    fn applied(&mut self, change: Change, block: u32) {
        match change {
            Change::Bid {
                closing,
                term,
                amount,
            } => {
                let closing_part = Part::Closing(closing);
                if self.lacks(closing_part, block) {
                    let for_sale = self.for_sale(closing, term);
                    self.pools.entry((closing, term)).or_insert((0, for_sale)).0 += amount;
                    self.touch(closing_part, block);
                }
                if self.mine_held() && self.lacks(Part::Mine, block) {
                    match self.mine.bids.get_mut(&(closing, term)) {
                        Some(row) => {
                            row.paid += amount;
                            row.pool_paid += amount;
                        }
                        // A first payment into the pool: its totals are
                        // the pool's as held; where the closing is not
                        // held they are not known, and the rows are read.
                        None => match self
                            .pools
                            .get(&(closing, term))
                            .filter(|_| self.meta.contains_key(&closing_part))
                        {
                            Some(&(pool_paid, pool_bonds)) => self.put_bid(
                                (closing, term),
                                BidRow {
                                    paid: amount,
                                    pool_paid,
                                    pool_bonds,
                                },
                            ),
                            None => self.meta.entry(Part::Mine).or_default().stale = true,
                        },
                    }
                    self.touch(Part::Mine, block);
                }
            }
            Change::BtcBid { day, amount } => {
                let day_part = Part::Day(day);
                if self.lacks(day_part, block) {
                    let psi = self.day_psi(day);
                    self.days.entry(day).or_insert((0, psi)).0 += amount;
                    self.touch(day_part, block);
                }
                if self.mine_held() && self.lacks(Part::Mine, block) {
                    match self.mine.btc_bids.get_mut(&day) {
                        Some(row) => {
                            row.paid += amount;
                            row.day_btc += amount;
                        }
                        None => match self
                            .days
                            .get(&day)
                            .filter(|_| self.meta.contains_key(&day_part))
                        {
                            Some(&(day_btc, day_psi)) => self.put_btc_bid(
                                day,
                                BtcBidRow {
                                    paid: amount,
                                    day_btc,
                                    day_psi,
                                },
                            ),
                            None => self.meta.entry(Part::Mine).or_default().stale = true,
                        },
                    }
                    self.touch(Part::Mine, block);
                }
            }
            Change::BidGone { closing, term } => {
                if self.mine_held() && self.lacks(Part::Mine, block) {
                    self.take_bid((closing, term));
                    self.touch(Part::Mine, block);
                }
            }
            Change::BtcBidGone { day } => {
                if self.mine_held() && self.lacks(Part::Mine, block) {
                    self.take_btc_bid(day);
                    self.touch(Part::Mine, block);
                }
            }
            Change::Other => {}
        }
    }

    // THE PERSON'S ROWS ARE THE FIRST `MAX_ROWS` BY KEY, as the query
    // service pages them. A row that comes in among them pushes the last
    // out; a row past the last, while there are more, is not held; a row
    // that goes while there are more leaves a place only a read can fill.

    fn put_bid(&mut self, key: (u32, u8), row: BidRow) {
        let mine = &mut self.mine;
        if mine.more_bids
            && !mine.bids.contains_key(&key)
            && mine.bids.keys().next_back().is_some_and(|last| key > *last)
        {
            return;
        }
        mine.bids.insert(key, row);
        if mine.bids.len() > MAX_ROWS {
            mine.bids.pop_last();
            mine.more_bids = true;
        }
    }

    fn take_bid(&mut self, key: (u32, u8)) {
        if self.mine.bids.remove(&key).is_some() && self.mine.more_bids {
            self.meta.entry(Part::Mine).or_default().stale = true;
        }
    }

    fn put_btc_bid(&mut self, day: u32, row: BtcBidRow) {
        let mine = &mut self.mine;
        if mine.more_btc_bids
            && !mine.btc_bids.contains_key(&day)
            && mine
                .btc_bids
                .keys()
                .next_back()
                .is_some_and(|last| day > *last)
        {
            return;
        }
        mine.btc_bids.insert(day, row);
        if mine.btc_bids.len() > MAX_ROWS {
            mine.btc_bids.pop_last();
            mine.more_btc_bids = true;
        }
    }

    fn take_btc_bid(&mut self, day: u32) {
        if self.mine.btc_bids.remove(&day).is_some() && self.mine.more_btc_bids {
            self.meta.entry(Part::Mine).or_default().stale = true;
        }
    }

    /// THE CHAIN SAID THE PERSON'S OWN CHANGE BEFORE THE TRANSACTION'S
    /// ANSWER CAME: the event of it (which only that person is sent)
    /// arrived while the change is still laid over what is held. The
    /// event's whole values have it, so the oldest such change is no
    /// longer laid over them, nor put in again when the answer comes (it
    /// stays as [`Change::Other`]: the answer is still awaited). Whether
    /// there was one.
    fn chain_said(&mut self, is_it: impl Fn(&Change) -> bool) -> bool {
        match self
            .unconfirmed
            .iter_mut()
            .find(|(_, change)| is_it(change))
        {
            Some((_, change)) => {
                *change = Change::Other;
                true
            }
            None => false,
        }
    }

    /// Whether an event of `block` is put into what is held of `part`:
    /// the part is held, and the block is not one a read already covers.
    fn open_to(&self, part: Part, block: u32) -> bool {
        self.meta.get(&part).is_some_and(|m| block >= m.events_from)
    }

    /// Whether an event's `account` is the person the picture is for.
    ///
    /// SAID BY NUMBER. An event's account is a number; `user` is the NAME
    /// the person signed in with. Where the name does not fit the number
    /// (a hashed account) the number's text is `#` and 13 characters and
    /// never that name, so an account's text is not compared with `user`
    /// (`psibase_client_plugin::names`, gofractally/psibase#2718). The
    /// number is that of the person the picture is for, by the names
    /// coder: nothing is asked. For nobody there is no number, and no
    /// event is theirs.
    fn is_the_persons(&self, account: AccountNumber) -> bool {
        pcp::names::AccountNumber::of_account(&self.user)
            .is_some_and(|me| me.value == account.value)
    }

    /// An event of `block` changed what is held of `part`: it is as of
    /// that block now. (An event that says what is already held changes
    /// nothing, and says no new block.)
    fn took(&mut self, part: Part, block: u32) {
        if let Some(m) = self.meta.get_mut(&part) {
            m.events_from = block;
            m.block = m.block.max(block);
        }
    }

    /// One event of the service, of `block`, put into what is held.
    /// Whether anything held changed. Nothing is read.
    fn hears(&mut self, event: PsiUi, block: u32) -> bool {
        if self.said.block != block {
            self.said = Said {
                block,
                ..Said::default()
            };
        }
        match event {
            PsiUi::Config {
                token,
                btc,
                anchor,
                period,
                day,
                for_sale,
                btc_rate,
                precision,
                btc_precision,
            } => {
                let config = Some(Config {
                    token,
                    btc,
                    anchor,
                    period,
                    day,
                    for_sale,
                    btc_rate,
                    precision,
                    btc_precision,
                });
                if !self.open_to(Part::Head, block) || self.config == config {
                    return false;
                }
                self.config = config;
                self.took(Part::Head, block);
                true
            }
            PsiUi::Totals {
                reserves,
                sold,
                redeemed,
                paid_lines,
                paid_btc,
                minted_lines,
                minted_redeem,
                minted_btc,
                btc,
            } => {
                let totals = Totals {
                    reserves,
                    sold,
                    redeemed,
                    paid_lines,
                    paid_btc,
                    minted_lines,
                    minted_redeem,
                    minted_btc,
                    btc,
                };
                if !self.open_to(Part::Head, block) || self.totals == totals {
                    return false;
                }
                self.totals = totals;
                self.took(Part::Head, block);
                true
            }
            PsiUi::Line {
                id,
                to,
                rate,
                since,
                carried,
                paid_since,
                paid,
                minted,
            } => {
                let line = live::Line {
                    id,
                    trustee: to.trustee.to_string(),
                    beneficiary: to.beneficiary.to_string(),
                    kind: to.kind.value(),
                    tag: to.tag.value(),
                    rate,
                    since,
                    carried,
                    paid_since,
                    paid,
                    minted,
                };
                if !self.open_to(Part::Head, block) || self.lines.get(&id) == Some(&line) {
                    return false;
                }
                self.lines.insert(id, line);
                self.took(Part::Head, block);
                true
            }
            PsiUi::Pool {
                closing,
                term,
                paid,
                bonds,
            } => {
                self.said.pools.insert((closing, term), (paid, bonds));
                let mut changed = false;
                if self.open_to(Part::Closing(closing), block)
                    && self.pools.insert((closing, term), (paid, bonds)) != Some((paid, bonds))
                {
                    self.took(Part::Closing(closing), block);
                    changed = true;
                }
                // The pool's totals are also in the person's own payment into it.
                if self.mine_held() && self.open_to(Part::Mine, block) {
                    if let Some(row) = self
                        .mine
                        .bids
                        .get_mut(&(closing, term))
                        .filter(|row| (row.pool_paid, row.pool_bonds) != (paid, bonds))
                    {
                        row.pool_paid = paid;
                        row.pool_bonds = bonds;
                        self.took(Part::Mine, block);
                        changed = true;
                    }
                }
                changed
            }
            PsiUi::Bid {
                account,
                closing,
                term,
                paid,
            } => {
                if !self.is_the_persons(account) {
                    return false;
                }
                let said = self.chain_said(|change| match (change, paid) {
                    (
                        Change::Bid {
                            closing: c,
                            term: t,
                            ..
                        },
                        1..,
                    )
                    | (
                        Change::BidGone {
                            closing: c,
                            term: t,
                        },
                        0,
                    ) => (*c, *t) == (closing, term),
                    _ => false,
                });
                if !self.mine_held() || !self.open_to(Part::Mine, block) {
                    return said;
                }
                let before = (self.mine.clone(), self.meta.get(&Part::Mine).copied());
                if paid == 0 {
                    self.take_bid((closing, term));
                } else {
                    // The pool's event was said before this one, in the same action.
                    let pool = self.said.pools.get(&(closing, term)).copied().or_else(|| {
                        self.mine
                            .bids
                            .get(&(closing, term))
                            .map(|row| (row.pool_paid, row.pool_bonds))
                    });
                    match pool {
                        Some((pool_paid, pool_bonds)) => self.put_bid(
                            (closing, term),
                            BidRow {
                                paid,
                                pool_paid,
                                pool_bonds,
                            },
                        ),
                        None => self.meta.entry(Part::Mine).or_default().stale = true,
                    }
                }
                let changed = before != (self.mine.clone(), self.meta.get(&Part::Mine).copied());
                if changed {
                    self.took(Part::Mine, block);
                }
                changed || said
            }
            PsiUi::Day { day, btc, psi } => {
                self.said.days.insert(day, (btc, psi));
                let mut changed = false;
                if self.open_to(Part::Day(day), block)
                    && self.days.insert(day, (btc, psi)) != Some((btc, psi))
                {
                    self.took(Part::Day(day), block);
                    changed = true;
                }
                if self.mine_held() && self.open_to(Part::Mine, block) {
                    if let Some(row) = self
                        .mine
                        .btc_bids
                        .get_mut(&day)
                        .filter(|row| (row.day_btc, row.day_psi) != (btc, psi))
                    {
                        row.day_btc = btc;
                        row.day_psi = psi;
                        self.took(Part::Mine, block);
                        changed = true;
                    }
                }
                changed
            }
            PsiUi::BtcBid { account, day, paid } => {
                if !self.is_the_persons(account) {
                    return false;
                }
                let said = self.chain_said(|change| match (change, paid) {
                    (Change::BtcBid { day: d, .. }, 1..) | (Change::BtcBidGone { day: d }, 0) => {
                        *d == day
                    }
                    _ => false,
                });
                if !self.mine_held() || !self.open_to(Part::Mine, block) {
                    return said;
                }
                let before = (self.mine.clone(), self.meta.get(&Part::Mine).copied());
                if paid == 0 {
                    self.take_btc_bid(day);
                } else {
                    let of_day = self.said.days.get(&day).copied().or_else(|| {
                        self.mine
                            .btc_bids
                            .get(&day)
                            .map(|row| (row.day_btc, row.day_psi))
                    });
                    match of_day {
                        Some((day_btc, day_psi)) => self.put_btc_bid(
                            day,
                            BtcBidRow {
                                paid,
                                day_btc,
                                day_psi,
                            },
                        ),
                        None => self.meta.entry(Part::Mine).or_default().stale = true,
                    }
                }
                let changed = before != (self.mine.clone(), self.meta.get(&Part::Mine).copied());
                if changed {
                    self.took(Part::Mine, block);
                }
                changed || said
            }
            PsiUi::Bond { maturity, token } => {
                let mut changed = false;
                if self.open_to(Part::Bond(maturity), block)
                    && self.bonds.insert(maturity, token) != Some(token)
                {
                    self.took(Part::Bond(maturity), block);
                    changed = true;
                }
                // The list is the first bonds by maturity: one past the
                // last of a full list is among the others, as it would be
                // had the list been read now.
                let listed = self.open_to(Part::Bonds, block)
                    && (!self.more_listed
                        || self
                            .listed
                            .keys()
                            .next_back()
                            .is_some_and(|last| maturity < *last));
                if listed && self.listed.insert(maturity, token) != Some(token) {
                    if self.listed.len() > MAX_ROWS {
                        self.listed.pop_last();
                        self.more_listed = true;
                    }
                    self.took(Part::Bonds, block);
                    changed = true;
                }
                changed
            }
            PsiUi::Maturing {
                maturity,
                sold,
                redeemed,
            } => {
                let part = Part::Due(maturity / DUE_SPAN);
                if !self.open_to(part, block)
                    || self.due.insert(maturity, (sold, redeemed)) == Some((sold, redeemed))
                {
                    return false;
                }
                self.took(part, block);
                true
            }
            PsiUi::Carry { term, since } => {
                if !self.open_to(Part::Head, block) || self.carry.insert(term, since) == Some(since)
                {
                    return false;
                }
                self.took(Part::Head, block);
                true
            }
        }
    }
}

/// What the open live queries select, all of it.
fn selected() -> Reads {
    with(|s| s.readers.values().flatten().copied().collect())
}

/// What the open live queries select is read from the node, once; they
/// are answered again if anything was read.
async fn read_selected() -> Result<()> {
    let wanted = selected();
    stale(&wanted);
    if ensure(&wanted).await? {
        announce();
    }
    Ok(())
}

// ------------------------------------------------------- reading the node

const HEAD: &str = " config { token btc anchor period day forSale btcRate precision btcPrecision } totals { reserves sold redeemed paidLines paidBtc mintedLines mintedRedeem mintedBtc btc } lines { id trustee beneficiary kind tag rate since carried paidSince paid minted } carry { term since }";

/// The runs of consecutive numbers in `numbers` (sorted), each at most `most` long.
fn runs(numbers: &[u32], most: u32) -> Vec<(u32, u32)> {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for &n in numbers {
        match runs.last_mut() {
            Some((from, to)) if n == *to + 1 && n - *from < most => *to = n,
            _ => runs.push((n, n)),
        }
    }
    runs
}

/// The closings a [`Part::Due`] spans: the first and the last.
fn closings_of(span: u32) -> (u32, u32) {
    let from = span.saturating_mul(DUE_SPAN);
    (from, from.saturating_add(DUE_SPAN - 1))
}

/// What one query asks, and under which names.
#[derive(Debug, Default)]
struct Plan {
    head: bool,
    /// `c<i>`: the pools of these closings, both ends included.
    closings: Vec<(u32, u32)>,
    /// `d<i>`: these days.
    days: Vec<(u32, u32)>,
    /// `bonds`: these maturities, in this order.
    bonds: Vec<u32>,
    /// `allBonds`: the first page of the bonds that have a token.
    listed: bool,
    /// `m<i>`: what falls due at these spans of closings.
    due: Vec<u32>,
    mine: bool,
}

impl Plan {
    fn of(parts: &[Part]) -> Plan {
        let mut closings = Vec::new();
        let mut days = Vec::new();
        let mut plan = Plan::default();
        for part in parts {
            match *part {
                Part::Head => plan.head = true,
                Part::Closing(c) => closings.push(c),
                Part::Day(d) => days.push(d),
                Part::Bond(m) => plan.bonds.push(m),
                Part::Bonds => plan.listed = true,
                Part::Due(span) => plan.due.push(span),
                Part::Mine => plan.mine = true,
            }
        }
        plan.closings = runs(&closings, live::MAX_CLOSINGS);
        plan.days = runs(&days, live::MAX_DAYS);
        plan
    }

    /// One query for all of it.
    fn text(&self, user: &str) -> String {
        let mut text = String::from("query {");
        if self.head {
            text.push_str(HEAD);
        }
        for (i, (from, to)) in self.closings.iter().enumerate() {
            text.push_str(&format!(
                " c{i}: pools(from: {from}, to: {to}) {{ closing term paid bonds }}"
            ));
        }
        for (i, (from, to)) in self.days.iter().enumerate() {
            text.push_str(&format!(
                " d{i}: days(from: {from}, to: {to}) {{ day btc psi }}"
            ));
        }
        if !self.bonds.is_empty() {
            let list: Vec<String> = self.bonds.iter().map(u32::to_string).collect();
            text.push_str(&format!(
                " bonds(maturities: [{}]) {{ maturity token }}",
                list.join(", ")
            ));
        }
        if self.listed {
            text.push_str(" allBonds { rows { maturity token } more }");
        }
        for (i, span) in self.due.iter().enumerate() {
            let (from, to) = closings_of(*span);
            text.push_str(&format!(
                " m{i}: maturing(from: {from}, to: {to}) {{ maturity sold redeemed }}"
            ));
        }
        if self.mine {
            text.push_str(&format!(
                r#" bids(account: "{user}") {{ rows {{ closing term paid poolPaid poolBonds }} more }} btcBids(account: "{user}") {{ rows {{ day paid dayBtc dayPsi }} more }}"#
            ));
        }
        text.push_str(" }");
        text
    }
}

/// A number of the answer: as a number, or as the digits a large one is written in.
fn n(value: &serde_json::Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|digits| digits.parse().ok()))
        .unwrap_or(0)
}

fn word(value: &serde_json::Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

fn rows(value: &serde_json::Value) -> &[serde_json::Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// Asks the node for `parts` and puts what it says into what is held.
/// Whether anything was put.
async fn read_node(parts: &[Part], user: &str) -> Result<bool> {
    let plan = Plan::of(parts);
    let asked = plan.text(user);
    // Read with the block the answer is of. (A client without that
    // service: the plain query, whose answer says no block.)
    let read = match host::read(asked.clone()).await {
        Ok(read) => read,
        Err(_) => pcp::stamp::Stamped {
            body: host::query(asked).await?.into_bytes(),
            block: None,
        },
    };
    let answer: serde_json::Value =
        serde_json::from_slice(&read.body).map_err(|e| Error::new(format!("psi's answer: {e}")))?;
    let Some(data) = answer.get("data").filter(|data| data.is_object()) else {
        return Err(Error::new(format!(
            "psi refused the query: {}",
            answer.get("errors").cloned().unwrap_or_default()
        )));
    };
    // The person's own, refused (the session is not theirs): said as that field's failure.
    let mine_failed = (plan.mine && (data["bids"].is_null() || data["btcBids"].is_null()))
        .then(|| word(&answer["errors"][0]["message"]));
    let got = read.block.as_ref().map_or(0, |b| b.number);
    Ok(with(|s| {
        // The person changed while it was read: what came is nobody's here.
        let mine_is_theirs = s.user == user;
        // An answer that was asked for before following began and is of a
        // block before the subscription's answer may have missed a change.
        let before = got != 0 && s.status == Status::Following && got < s.follow_from;
        let mut put = false;
        for part in parts {
            let missed = s.asked_before.remove(part) && before;
            if *part == Part::Mine && !mine_is_theirs {
                continue;
            }
            // An answer of an earlier block than what is held (the
            // person's own change, applied since; an event) is dropped.
            if let Some(m) = s.meta.get_mut(part) {
                if got != 0 && m.block > got {
                    m.stale = false;
                    continue;
                }
            }
            s.meta.insert(
                *part,
                Meta {
                    block: got,
                    events_from: if got != 0 { got + 1 } else { 0 },
                    stale: missed,
                },
            );
            put = true;
        }
        let takes = |s: &State, part: Part| {
            s.meta
                .get(&part)
                .is_some_and(|m| m.block == got && parts.contains(&part))
        };
        if plan.head && takes(s, Part::Head) {
            let c = &data["config"];
            s.config = c.is_object().then(|| Config {
                token: n(&c["token"]) as u32,
                btc: n(&c["btc"]) as u32,
                anchor: n(&c["anchor"]) as u32,
                period: n(&c["period"]) as u32,
                day: n(&c["day"]) as u32,
                for_sale: n(&c["forSale"]),
                btc_rate: n(&c["btcRate"]),
                precision: n(&c["precision"]) as u8,
                btc_precision: n(&c["btcPrecision"]) as u8,
            });
            let t = &data["totals"];
            s.totals = Totals {
                reserves: n(&t["reserves"]),
                sold: n(&t["sold"]),
                redeemed: n(&t["redeemed"]),
                paid_lines: n(&t["paidLines"]),
                paid_btc: n(&t["paidBtc"]),
                minted_lines: n(&t["mintedLines"]),
                minted_redeem: n(&t["mintedRedeem"]),
                minted_btc: n(&t["mintedBtc"]),
                btc: n(&t["btc"]),
            };
            s.lines = rows(&data["lines"])
                .iter()
                .map(|l| {
                    let line = live::Line {
                        id: n(&l["id"]) as u8,
                        trustee: word(&l["trustee"]),
                        beneficiary: word(&l["beneficiary"]),
                        kind: n(&l["kind"]) as u8,
                        tag: n(&l["tag"]),
                        rate: n(&l["rate"]),
                        since: n(&l["since"]) as u32,
                        carried: n(&l["carried"]),
                        paid_since: n(&l["paidSince"]),
                        paid: n(&l["paid"]),
                        minted: n(&l["minted"]),
                    };
                    (line.id, line)
                })
                .collect();
            s.carry = rows(&data["carry"])
                .iter()
                .map(|c| (n(&c["term"]) as u8, n(&c["since"]) as u32))
                .collect();
        }
        for (i, (from, to)) in plan.closings.iter().enumerate() {
            let said: Vec<((u32, u8), (u64, u64))> = rows(&data[format!("c{i}")])
                .iter()
                .map(|p| {
                    (
                        (n(&p["closing"]) as u32, n(&p["term"]) as u8),
                        (n(&p["paid"]), n(&p["bonds"])),
                    )
                })
                .collect();
            for closing in *from..=*to {
                if !takes(s, Part::Closing(closing)) {
                    continue;
                }
                s.pools.retain(|key, _| key.0 != closing);
                s.pools
                    .extend(said.iter().filter(|(key, _)| key.0 == closing).copied());
            }
        }
        for (i, (from, to)) in plan.days.iter().enumerate() {
            let said: Vec<(u32, (u64, u64))> = rows(&data[format!("d{i}")])
                .iter()
                .map(|d| (n(&d["day"]) as u32, (n(&d["btc"]), n(&d["psi"]))))
                .collect();
            for day in *from..=*to {
                if !takes(s, Part::Day(day)) {
                    continue;
                }
                s.days.remove(&day);
                s.days
                    .extend(said.iter().filter(|(d, _)| *d == day).copied());
            }
        }
        for (at, maturity) in plan.bonds.iter().enumerate() {
            if !takes(s, Part::Bond(*maturity)) {
                continue;
            }
            match rows(&data["bonds"]).get(at).filter(|b| b.is_object()) {
                Some(b) => s.bonds.insert(*maturity, n(&b["token"]) as u32),
                None => s.bonds.remove(maturity),
            };
        }
        if plan.listed && takes(s, Part::Bonds) {
            let all = &data["allBonds"];
            s.listed = rows(&all["rows"])
                .iter()
                .map(|b| (n(&b["maturity"]) as u32, n(&b["token"]) as u32))
                .collect();
            s.more_listed = all["more"].as_bool().unwrap_or(false);
        }
        for (i, span) in plan.due.iter().enumerate() {
            if !takes(s, Part::Due(*span)) {
                continue;
            }
            let (from, to) = closings_of(*span);
            s.due.retain(|maturity, _| !(from..=to).contains(maturity));
            s.due.extend(rows(&data[format!("m{i}")]).iter().map(|due| {
                (
                    n(&due["maturity"]) as u32,
                    (n(&due["sold"]), n(&due["redeemed"])),
                )
            }));
        }
        if plan.mine && takes(s, Part::Mine) {
            s.mine_failed = mine_failed;
            s.mine = Mine::default();
            if s.mine_failed.is_none() {
                let bids = &data["bids"];
                s.mine.bids = rows(&bids["rows"])
                    .iter()
                    .map(|b| {
                        (
                            (n(&b["closing"]) as u32, n(&b["term"]) as u8),
                            BidRow {
                                paid: n(&b["paid"]),
                                pool_paid: n(&b["poolPaid"]),
                                pool_bonds: n(&b["poolBonds"]),
                            },
                        )
                    })
                    .collect();
                s.mine.more_bids = bids["more"].as_bool().unwrap_or(false);
                let btc = &data["btcBids"];
                s.mine.btc_bids = rows(&btc["rows"])
                    .iter()
                    .map(|b| {
                        (
                            n(&b["day"]) as u32,
                            BtcBidRow {
                                paid: n(&b["paid"]),
                                day_btc: n(&b["dayBtc"]),
                                day_psi: n(&b["dayPsi"]),
                            },
                        )
                    })
                    .collect();
                s.mine.more_btc_bids = btc["more"].as_bool().unwrap_or(false);
            }
        }
        put
    }))
}

/// What one task is asking the node now. When the task ends, or is
/// dropped where it waits (its query was withdrawn), these are no longer
/// being read, and whoever waits for them asks for itself.
struct Asking(Vec<Part>);

impl Drop for Asking {
    fn drop(&mut self) {
        // (Not while the state is in use: see `Reader`'s drop.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                for part in &self.0 {
                    s.reading.remove(part);
                    s.asked_before.remove(part);
                }
            }
        });
        let _ = READ.try_with(Signal::notify_all);
    }
}

/// Has `wanted` held and not stale, asking the node for what is not (once,
/// whoever else wants the same just now). Whether anything was read.
pub async fn ensure(wanted: &Reads) -> Result<bool> {
    let mut changed = false;
    loop {
        let missing = to_read(wanted);
        if missing.is_empty() {
            return Ok(changed);
        }
        // What another task is reading now is waited for, not read twice.
        let read = READ.with(Signal::wait);
        let (parts, user) = with(|s| {
            let free: Vec<Part> = missing
                .iter()
                .filter(|part| !s.reading.contains(*part))
                .copied()
                .collect();
            // What anybody may read in one query; the person's own in a
            // query of its own (refused, it fails alone).
            let public: Vec<Part> = free
                .iter()
                .filter(|part| **part != Part::Mine)
                .take(READ_AT_ONCE)
                .copied()
                .collect();
            let parts = if public.is_empty() { free } else { public };
            s.reading.extend(parts.iter().copied());
            (parts, s.user.clone())
        });
        if parts.is_empty() {
            read.await;
            continue;
        }
        // (Noted as no longer being read when this ends, however it ends.)
        let asking = Asking(parts);
        let result = read_node(&asking.0, &user).await;
        drop(asking);
        changed |= result?;
    }
}

// ---------------------------------------------------- the open live queries

/// An open live query. While any is open the service's events are
/// followed. Dropped (the query was withdrawn), it is forgotten.
pub struct Reader {
    id: u64,
    opened: Cell<bool>,
}

impl Reader {
    pub fn open() -> Reader {
        let (id, start) = with(|s| {
            s.next += 1;
            let id = s.next;
            s.readers.insert(id, Reads::default());
            let start = s.status == Status::Idle;
            if start {
                s.status = Status::Starting;
            }
            // (A wallet's query that ended is asked again for a view that opens anew.)
            if s.wallet.status == Asked::Ended {
                s.wallet.status = Asked::No;
            }
            if s.issued.status == Asked::Ended {
                s.issued.status = Asked::No;
            }
            (id, start)
        });
        if start {
            pcp::spawn(follow());
        }
        Reader {
            id,
            opened: Cell::new(true),
        }
    }

    /// Whether the query was opened just now and has not been asked this
    /// before: once true, then false.
    pub fn just_opened(&self) -> bool {
        self.opened.replace(false)
    }

    /// What the query selected this time.
    pub fn selected(&self, reads: Reads) {
        with(|s| {
            s.readers.insert(self.id, reads);
        });
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // (Not while the state is in use: a task dropped then is dropped
        // by the runtime, never from inside the plugin's own borrow.)
        let last = STATE
            .try_with(|s| {
                s.try_borrow_mut().is_ok_and(|mut s| {
                    s.readers.remove(&self.id);
                    let last = s.readers.is_empty();
                    if last {
                        // What the wallet said is good while its query is
                        // open: a view that opens later is told nothing of
                        // it until the wallet has answered anew.
                        s.wallet = Wallet::default();
                        s.issued = Issued::default();
                    }
                    last
                })
            })
            .unwrap_or(false);
        // Nobody shows what the person holds any more: the wallet's query is withdrawn.
        if last {
            let _ = WATCH.try_with(|w| w.try_borrow_mut().map(|mut w| w.take()));
            let _ = ISSUED.try_with(|w| w.try_borrow_mut().map(|mut w| w.take()));
        }
    }
}

// -------------------------------------------------- the wallet's live query

/// The tokens the person may hold at psi, as far as the picture knows
/// them: psi, btc, and the bonds whose tokens are held (those a query
/// named by their maturity, and those listed).
fn wallet_tokens() -> Vec<u32> {
    with(|s| {
        let Some(c) = s.config else {
            return Vec::new();
        };
        let mut tokens: BTreeSet<u32> =
            s.bonds.values().chain(s.listed.values()).copied().collect();
        tokens.insert(c.token);
        tokens.insert(c.btc);
        tokens.remove(&0);
        tokens.into_iter().take(wallet::MAX_TOKENS).collect()
    })
}

/// A query selects what the person holds at psi: the wallet's plugin is
/// asked, live, for the tokens known now (again when they are others).
pub fn watch_wallet() {
    let tokens = wallet_tokens();
    let open = with(|s| {
        if tokens.is_empty() || (s.wallet.status != Asked::No && s.wallet.tokens == tokens) {
            return false;
        }
        s.wallet.status = Asked::Open;
        s.wallet.tokens = tokens.clone();
        true
    });
    if !open {
        return;
    }
    match wallet::request(&tokens) {
        Err(why) => with(|s| {
            s.wallet.status = Asked::Ended;
            s.wallet.failed = why;
        }),
        Ok(request) => {
            let watch =
                pcp::live::watch(api::WALLET, request, move |item| wallet_said(&tokens, item));
            WATCH.with(|w| *w.borrow_mut() = Some(watch));
        }
    }
}

/// What the wallet's query said: its rows replace what was held. A query
/// that ended, or a field that failed, leaves what was held standing, not
/// followed, and says why.
fn wallet_said(asked: &[u32], item: Result<Live>) {
    let ours = with(|s| {
        // (A late answer of a query that was since replaced.)
        if s.wallet.tokens != asked {
            return false;
        }
        match item {
            Err(error) => {
                s.wallet.status = Asked::Ended;
                s.wallet.followed = false;
                s.wallet.failed = error.text().to_string();
            }
            Ok(live) => match wallet::read(&live.answer) {
                // Not read yet: the wallet answers again when it has.
                Ok(None) => {}
                Ok(Some(rows)) => {
                    s.wallet.rows = Some(rows);
                    s.wallet.followed = live.followed;
                    s.wallet.failed.clear();
                }
                Err(why) => {
                    s.wallet.followed = false;
                    s.wallet.failed = why;
                }
            },
        }
        true
    });
    if ours {
        announce();
    }
}

/// A query selects how much psi there is: the wallet's plugin is asked,
/// live, for the token's totals.
pub fn watch_issued() {
    let token = with(|s| s.config.map_or(0, |c| c.token));
    let open = with(|s| {
        if token == 0 || (s.issued.status != Asked::No && s.issued.token == token) {
            return false;
        }
        s.issued = Issued {
            status: Asked::Open,
            token,
            ..Issued::default()
        };
        true
    });
    if !open {
        return;
    }
    match wallet::totals_request(token) {
        Err(why) => with(|s| {
            s.issued.status = Asked::Ended;
            s.issued.failed = why;
        }),
        Ok(request) => {
            let watch =
                pcp::live::watch(api::WALLET, request, move |item| issued_said(token, item));
            ISSUED.with(|w| *w.borrow_mut() = Some(watch));
        }
    }
}

/// What the wallet's query said of the token. A query that ended, or a
/// field that failed, leaves what was held standing, not followed, and
/// says why.
fn issued_said(asked: u32, item: Result<Live>) {
    let ours = with(|s| {
        // (A late answer of a query that was since replaced.)
        if s.issued.token != asked || s.issued.status == Asked::No {
            return false;
        }
        match item {
            Err(error) => {
                s.issued.status = Asked::Ended;
                s.issued.followed = false;
                s.issued.failed = error.text().to_string();
            }
            Ok(live) => match wallet::totals_read(asked, &live.answer) {
                Ok(totals) => {
                    s.issued.said = Some(totals);
                    s.issued.followed = live.followed;
                    s.issued.failed.clear();
                }
                Err(why) => {
                    s.issued.followed = false;
                    s.issued.failed = why;
                }
            },
        }
        true
    });
    if ours {
        announce();
    }
}

// ------------------------------------------------- the service's events

/// The subscription's query: it is there to be answered, and the least
/// the service answers. (What the open queries select is read by itself.)
fn subscription() -> String {
    "query { totals { btc } }".to_string()
}

/// One event of the service, as a subscriber is sent it, of `block`: put
/// into what is held. Whether anything held changed. An event of a part
/// that is not held, and what is no event of this service, change nothing.
fn fold(body: &[u8], block: u32) -> bool {
    let Some((service, index, data)) = event_wire::unpack_body(body) else {
        return false;
    };
    if AccountNumber::from_exact(&host::service())
        .ok()
        .map(|s| s.value)
        != Some(service)
    {
        return false;
    }
    let Some(event) = PsiUi::decode(1u64 << index, data) else {
        return false;
    };
    with(|s| s.hears(event, block))
}

/// The node sends the service's events of every block after `answered`
/// from now on: what is held as of an earlier block may have missed a
/// change. Of that, what the open queries select is read, once.
async fn begin_following(answered: u32) -> bool {
    with(|s| {
        s.status = Status::Following;
        s.follow_from = answered;
        s.asked_before = s.reading.clone();
        // (Read at that block or later, a part has all of the blocks
        // before the events that come.)
        for m in s.meta.values_mut() {
            m.stale |= m.events_from <= answered;
        }
    });
    // (The node not answering now: what is stale is read when a query is
    // next evaluated.)
    let _ = ensure(&selected()).await;
    true
}

/// Follows the service's events for as long as a live query is open: one
/// subscription, and when it ends the next, at once. THE HOST holds a
/// subscription until the node can be asked; nothing here pauses, and
/// nothing here reads because time passed.
async fn follow() -> Result<()> {
    loop {
        // The block of this subscription's answer, once it came.
        let mut answered = None;
        let mut updates = host::subscribe(subscription());
        loop {
            let update = updates.next().await;
            // No query is open any more: the subscription is let go of.
            let over = with(|s| {
                let over = s.readers.is_empty();
                if over {
                    s.status = Status::Idle;
                    s.follow_from = 0;
                }
                over
            });
            if over {
                return Ok(());
            }
            let Some(Ok(update)) = update else {
                break;
            };
            let mut changed = false;
            for body in &update.events {
                changed |= fold(body, update.block);
            }
            match (update.answer.is_some(), answered) {
                (true, _) => answered = Some(update.block),
                // The first update after the answer: the events come.
                (false, Some(from)) if !following() => changed |= begin_following(from).await,
                _ => {}
            }
            if changed {
                announce();
            }
        }
        // It ended (the node has no place, the connection was lost, the
        // chain went another way): the open queries say so. What is held
        // stays as it is and is not read.
        let was = with(|s| {
            s.follow_from = 0;
            std::mem::replace(&mut s.status, Status::Ended)
        });
        if was != Status::Ended {
            announce();
        }
    }
}
