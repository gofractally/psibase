//! The plugin's picture of PowerPlay: what it has read of the chain,
//! kept in its own memory, and what the person did here that the chain
//! has not yet said. Every answer of a live query is made from it. It is
//! built as it is asked about and gone with the instance: nothing of it
//! is kept anywhere else, and nothing repairs it.
//!
//! IT IS HELD IN PARTS ([`Part`]), each read whole and each kept current
//! by the service's events: what mining runs by; the round of one window;
//! what the person holds in the round of one window; the person's own
//! (what they have earned, all they were ever paid, and the oldest
//! rounds they hold something in). A query selects parts; a part that is not held is read from the
//! node, once, and from then on the events say every change of it
//! (`powerplay_core::ui::PowerPlayUi`: each carries new values whole, so an
//! event applied twice changes nothing).
//!
//! HOW IT LEARNS OF A CHANGE.
//! - The person's own: at once, as an UNCONFIRMED change laid over what
//!   is held ([`Change`]). The chain's answer to a win is its weight,
//!   which only the chain works out: so a change stays laid over until
//!   the plugin has HEARD of the block it was applied in (the service's
//!   event to the person, or a read of the person's own, of that block
//!   or a later one). If the chain refuses, the change is dropped and
//!   what was held shows again.
//! - Anybody's, FOLLOWED: while a live query is open the plugin keeps ONE
//!   subscription to its service. An event of a part that is held
//!   replaces that part's values; an event of a part that is not held is
//!   dropped. Nothing is read, but: a pot set in another token than the
//!   one held (the token's name and places are the token service's, and
//!   were never read), and a round credited out of a full list of the
//!   person's rounds (the next one, never held, moves up).
//! - Anybody's, NOT FOLLOWED (the node has no place for another
//!   subscriber, the connection was lost and is not yet back): NOTHING IS
//!   READ AS TIME PASSES. What a query selects is read when the query is
//!   OPENED, and once after a change of the person's own was applied.
//!   Every answer says which of the two it is (`Live::followed`).
//!
//! THE SUBSCRIPTION ([`follow`]) is as psi's: when it ends the plugin
//! subscribes again at once and keeps no pause of its own (the host holds
//! the next one until the node can be asked); following counts as begun
//! with the first update after the subscription's answer; what is held as
//! of a block before that answer may have missed a change, and is read
//! once more.
//!
//! HOW THE NODE IS READ: GraphQL text answered as JSON ([`read_node`]),
//! as psi reads. A KNOWN GAP (the client-state audit's D5): a compiled
//! query is what the pattern wants.

use crate::api::live;
use powerplay_core::ui::PowerPlayUi;
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::{self as pcp, host, stamp::Stamp, Error, Result, Signal};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// The most rounds, and the most of the person's stakes, one query to
/// the service names: the query service's own limit.
const READ_AT_ONCE: usize = live::MAX_ROUNDS;
/// The most rounds held of the person's own: the query service's page.
pub const MAX_HELD: usize = live::MAX_HELD;
/// The most tokens held of what the person was paid: the query service's.
pub const MAX_PAID: usize = live::MAX_PAID;

/// A part of the picture: read whole, and kept current by its events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// What mining runs by.
    Head,
    /// The round of a window.
    Round(u32),
    /// What the signed-in person holds in the round of a window.
    Stake(u32),
    /// The signed-in person's own: what they have earned, all they were
    /// ever paid, and the oldest rounds they hold something in.
    Mine,
}

impl Part {
    /// Whether the part is of the signed-in person, and read as them.
    fn own(self) -> bool {
        matches!(self, Part::Stake(_) | Part::Mine)
    }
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

/// What mining runs by, as the service says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Head {
    pub token: u32,
    pub label: String,
    pub precision: u8,
    pub pot: u64,
    pub newest: u32,
}

/// A round, as the service says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Round {
    pub seed: Vec<u8>,
    pub difficulty: u8,
    pub program: Vec<u8>,
    pub token: u32,
    pub pot: u64,
    pub weight: u64,
    pub wins: u32,
    pub best: Vec<u8>,
    pub finder: String,
}

/// What the person holds in a round, with what its share is worked out
/// from: the round's token and pot, and the weight of all its wins.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stake {
    pub weight: u64,
    pub next: u64,
    pub token: u32,
    pub pot: u64,
    pub total: u64,
}

/// The person's own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mine {
    /// What is earned and not paid: its token (0: nothing) and amount.
    pub token: u32,
    pub earned: u64,
    /// By window: the oldest [`MAX_HELD`] rounds the person holds
    /// something in.
    pub held: BTreeMap<u32, Stake>,
    /// By token: all the person was ever paid of it, for the lowest
    /// [`MAX_PAID`] tokens.
    pub paid: BTreeMap<u32, u64>,
}

/// What the person did here and the chain has not yet said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Wins sent in a round: their count, and the least nonce the next
    /// win may have after them.
    Sending { window: u32, wins: u32, next: u64 },
    /// The person asked to be paid.
    Collecting,
    /// Something whose effect only the chain says (a round opened).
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

/// A change of the person's own, and the block the chain applied it in
/// once it has (0: it said none).
#[derive(Debug, Clone, Copy)]
struct Unconfirmed {
    id: u64,
    change: Change,
    applied: Option<u32>,
}

#[derive(Default)]
struct State {
    /// Whose `Part::Mine` and `Part::Stake`s are held.
    user: String,
    meta: BTreeMap<Part, Meta>,
    /// None: mining has not been started.
    head: Option<Head>,
    /// By window, of the `Part::Round`s that are held. None: there is no
    /// such round (never opened, or paid and gone).
    rounds: BTreeMap<u32, Option<Round>>,
    /// By window, of the `Part::Stake`s that are held. None: the person
    /// holds nothing in that round.
    stakes: BTreeMap<u32, Option<Stake>>,
    mine: Mine,
    /// Why the person's own could not be read, in the service's words.
    mine_failed: Option<String>,
    /// The block of the last word of the person's own: the service's
    /// event to them, or a read of what is theirs.
    heard: u32,
    /// In the order they were made.
    unconfirmed: Vec<Unconfirmed>,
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
    with(|s| *s = State::default());
}

// ------------------------------------------------------ what is held, read

/// The person the picture is for. Another person's stakes and earnings
/// are other rows: nothing held of one is the next one's.
pub fn user_is(user: &str) {
    let other = with(|s| {
        if s.user == user {
            return false;
        }
        s.user = user.to_string();
        s.meta.retain(|part, _| !part.own());
        s.stakes.clear();
        s.mine = Mine::default();
        s.mine_failed = None;
        s.heard = 0;
        s.unconfirmed.clear();
        true
    });
    if other {
        announce();
    }
}

/// The person's account as its number; none for nobody, and for a name
/// that is no account's.
pub fn number_of(user: &str) -> Option<u64> {
    pcp::names::AccountNumber::from_text(user).map(|account| account.value)
}

pub fn head() -> Option<Head> {
    with(|s| s.head.clone())
}

/// The round of a window as held; none: no such round, or not held.
pub fn round(window: u32) -> Option<Round> {
    with(|s| s.rounds.get(&window).cloned().flatten())
}

/// What the person holds in the round of a window, as held.
pub fn stake(window: u32) -> Option<Stake> {
    with(|s| s.stakes.get(&window).copied().flatten())
}

/// The person's own; or why it could not be read, in the service's words.
pub fn mine() -> std::result::Result<Mine, String> {
    with(|s| match &s.mine_failed {
        Some(why) => Err(why.clone()),
        None => Ok(s.mine.clone()),
    })
}

/// The person's unconfirmed changes, in the order made.
pub fn unconfirmed() -> Vec<Change> {
    with(|s| s.unconfirmed.iter().map(|u| u.change).collect())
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
        s.unconfirmed.push(Unconfirmed {
            id,
            change,
            applied: None,
        });
        id
    });
    announce();
    id
}

/// The chain refused it (or it never got there): what was held shows again.
pub fn drop_change(id: u64) {
    with(|s| s.unconfirmed.retain(|u| u.id != id));
    announce();
}

/// The chain applied it, in `block`. It stays laid over what is held
/// until the plugin has heard of that block: the service's event to the
/// person, which says what the chain made of it, or a read of the
/// person's own. Where that was heard already, it goes now.
///
/// While the service's events are not followed, what the open queries
/// select is then read from the node, once.
pub fn confirm(id: u64, block: Option<Stamp>) {
    let known = with(|s| {
        let block = block.as_ref().map_or(0, |b| b.number);
        let Some(change) = s.unconfirmed.iter_mut().find(|u| u.id == id) else {
            return false;
        };
        change.applied = Some(block);
        s.settle();
        true
    });
    announce();
    if known && !following() {
        pcp::spawn(read_selected());
    }
}

impl State {
    /// The changes the chain applied in a block the plugin has heard of
    /// are in what is held: they are laid over it no longer. (A change
    /// whose block the chain did not say waits for the next word.)
    fn settle(&mut self) {
        let heard = self.heard;
        self.unconfirmed
            .retain(|u| !u.applied.is_some_and(|block| block != 0 && block <= heard));
    }

    /// A word of the person's own, of `block` (0: it says no block, and
    /// is taken to have all the chain applied before it).
    fn hear(&mut self, block: u32) {
        self.heard = self.heard.max(block);
        if block == 0 {
            self.unconfirmed.retain(|u| u.applied.is_none());
        }
        self.settle();
    }

    /// Whether an event of `block` is still to be put into `part`: it is
    /// held, and not as of a later block.
    fn open_to(&self, part: Part, block: u32) -> bool {
        self.meta.get(&part).is_some_and(|m| block >= m.events_from)
    }

    /// An event of `block` changed what is held of `part`: it is as of
    /// that block now.
    fn took(&mut self, part: Part, block: u32) {
        if let Some(m) = self.meta.get_mut(&part) {
            m.events_from = block;
            m.block = m.block.max(block);
        }
    }

    /// Whether an event's `account` is the person the picture is for.
    /// Said by number: an event's account is a number, and the person's
    /// name is turned into one by the names coder. For nobody there is no
    /// number, and no event is theirs.
    fn is_the_persons(&self, account: AccountNumber) -> bool {
        number_of(&self.user) == Some(account.value)
    }

    /// One event of the service, of `block`, put into what is held.
    /// Whether anything held changed.
    fn hears(&mut self, event: PowerPlayUi, block: u32) -> bool {
        match event {
            PowerPlayUi::Pot { token, pot } => {
                if !self.open_to(Part::Head, block) {
                    return false;
                }
                match &mut self.head {
                    Some(head) if head.token == token => {
                        if head.pot == pot {
                            return false;
                        }
                        head.pot = pot;
                        self.took(Part::Head, block);
                        true
                    }
                    // A token whose name and places were never read (the
                    // token service's): what mining runs by is read.
                    _ => {
                        if let Some(m) = self.meta.get_mut(&Part::Head) {
                            m.stale = true;
                        }
                        true
                    }
                }
            }
            PowerPlayUi::Round {
                window,
                seed,
                difficulty,
                program,
                token,
                pot,
            } => {
                let mut changed = false;
                let mut newest = false;
                if self.open_to(Part::Head, block) {
                    if let Some(head) = &mut self.head {
                        if window > head.newest {
                            head.newest = window;
                            self.took(Part::Head, block);
                            changed = true;
                            newest = true;
                        }
                    }
                }
                let part = Part::Round(window);
                // The newest round is what `latest` selects from now on,
                // and this event says all of it: it is held from here,
                // with nothing read, where it was not held at all. Nobody
                // holds anything in a round at the event that opens it.
                let here = Meta {
                    block,
                    events_from: block,
                    stale: false,
                };
                if newest && !self.meta.contains_key(&part) {
                    self.meta.insert(part, here);
                    self.rounds.insert(window, None);
                    let stake = Part::Stake(window);
                    if !self.user.is_empty() && !self.meta.contains_key(&stake) {
                        self.meta.insert(stake, here);
                        self.stakes.insert(window, None);
                    }
                }
                if self.open_to(part, block) && self.rounds.get(&window) == Some(&None) {
                    self.rounds.insert(
                        window,
                        Some(Round {
                            seed: seed.to_vec(),
                            difficulty,
                            program: program.to_vec(),
                            token,
                            pot,
                            weight: 0,
                            wins: 0,
                            best: vec![0xff; 32],
                            finder: String::new(),
                        }),
                    );
                    self.took(part, block);
                    changed = true;
                }
                changed
            }
            PowerPlayUi::Total {
                window,
                weight,
                wins,
                best,
                finder,
            } => {
                let mut changed = false;
                let part = Part::Round(window);
                if self.open_to(part, block) {
                    if let Some(Some(round)) = self.rounds.get_mut(&window) {
                        let finder = account_text(finder);
                        if (round.weight, round.wins, &round.best[..], &round.finder)
                            != (weight, wins, &best[..], &finder)
                        {
                            round.weight = weight;
                            round.wins = wins;
                            round.best = best.to_vec();
                            round.finder = finder;
                            self.took(part, block);
                            changed = true;
                        }
                    }
                }
                // The weight of all the round's wins is what the
                // person's share of it is worked out from.
                let part = Part::Stake(window);
                if self.open_to(part, block) {
                    if let Some(Some(stake)) = self.stakes.get_mut(&window) {
                        if stake.total != weight {
                            stake.total = weight;
                            self.took(part, block);
                            changed = true;
                        }
                    }
                }
                if self.open_to(Part::Mine, block) {
                    if let Some(stake) = self.mine.held.get_mut(&window) {
                        if stake.total != weight {
                            stake.total = weight;
                            self.took(Part::Mine, block);
                            changed = true;
                        }
                    }
                }
                changed
            }
            PowerPlayUi::Gone { window } => {
                let part = Part::Round(window);
                if !self.open_to(part, block) || self.rounds.get(&window) == Some(&None) {
                    return false;
                }
                self.rounds.insert(window, None);
                self.took(part, block);
                true
            }
            PowerPlayUi::Held {
                window,
                account,
                weight,
                next,
                token,
                pot,
                total,
            } => {
                if !self.is_the_persons(account) {
                    return false;
                }
                let said = (weight != 0).then_some(Stake {
                    weight,
                    next,
                    token,
                    pot,
                    total,
                });
                let part = Part::Stake(window);
                if self.open_to(part, block) && self.stakes.get(&window) != Some(&said) {
                    self.stakes.insert(window, said);
                    self.took(part, block);
                }
                if self.open_to(Part::Mine, block) && self.mine_failed.is_none() {
                    let full = self.mine.held.len() >= MAX_HELD;
                    let was = self.mine.held.get(&window).copied();
                    match said {
                        Some(stake) if was.is_some() || !full => {
                            if was != Some(stake) {
                                self.mine.held.insert(window, stake);
                                self.took(Part::Mine, block);
                            }
                        }
                        // A round after the last of a full list: not
                        // among the oldest, so not held.
                        Some(_) => {}
                        None if was.is_some() => {
                            self.mine.held.remove(&window);
                            self.took(Part::Mine, block);
                            // One went from a full list: the next of the
                            // person's rounds, never held, moves up.
                            if full {
                                if let Some(m) = self.meta.get_mut(&Part::Mine) {
                                    m.stale = true;
                                }
                            }
                        }
                        None => {}
                    }
                }
                // What was laid over until this was heard shows no more:
                // the queries are answered again whatever else changed.
                self.hear(block);
                true
            }
            PowerPlayUi::Earned {
                account,
                token,
                amount,
            } => {
                if !self.is_the_persons(account) {
                    return false;
                }
                if self.open_to(Part::Mine, block) && self.mine_failed.is_none() {
                    let said = (token, amount);
                    if (self.mine.token, self.mine.earned) != said {
                        (self.mine.token, self.mine.earned) = said;
                        self.took(Part::Mine, block);
                    }
                }
                self.hear(block);
                true
            }
            PowerPlayUi::Paid {
                account,
                token,
                paid,
            } => {
                if !self.is_the_persons(account) {
                    return false;
                }
                if self.open_to(Part::Mine, block) && self.mine_failed.is_none() {
                    // (Nothing earned is in no token.)
                    (self.mine.token, self.mine.earned) = (0, 0);
                    self.mine.paid.insert(token, paid);
                    // (The lowest tokens are held, as the service lists them.)
                    while self.mine.paid.len() > MAX_PAID {
                        self.mine.paid.pop_last();
                    }
                    self.took(Part::Mine, block);
                }
                self.hear(block);
                true
            }
        }
    }
}

/// An account of an event as text: empty for no account.
fn account_text(account: AccountNumber) -> String {
    if account.value == 0 {
        String::new()
    } else {
        account.to_string()
    }
}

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

const HEAD: &str = " state { token label precision pot newest }";
const ROUND: &str = "{ window seed difficulty program token pot weight wins best finder }";
const STAKE: &str = "{ window weight next token pot total }";

/// A number of the answer: as a number, or as the digits a large one is written in.
fn n(value: &serde_json::Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|digits| digits.parse().ok()))
        .unwrap_or(0)
}

fn rows(value: &serde_json::Value) -> &[serde_json::Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// Bytes of the answer: written as text they are a list of their numbers.
fn bytes(value: &serde_json::Value) -> Vec<u8> {
    rows(value).iter().map(|byte| n(byte) as u8).collect()
}

fn stake_of(row: &serde_json::Value) -> Stake {
    Stake {
        weight: n(&row["weight"]),
        next: n(&row["next"]),
        token: n(&row["token"]) as u32,
        pot: n(&row["pot"]),
        total: n(&row["total"]),
    }
}

/// The query for `parts`: what anybody is told, or the person's own.
/// (Never both: the person's own, refused, fails alone.)
fn text(parts: &[Part], user: &str) -> String {
    let windows = |wanted: fn(&Part) -> Option<u32>| {
        parts
            .iter()
            .filter_map(wanted)
            .map(|window| window.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut query = String::from("query {");
    if parts.contains(&Part::Head) {
        query.push_str(HEAD);
    }
    let rounds = windows(|part| match part {
        Part::Round(window) => Some(*window),
        _ => None,
    });
    if !rounds.is_empty() {
        query.push_str(&format!(" rounds(windows: [{rounds}]) {ROUND}"));
    }
    let stakes = windows(|part| match part {
        Part::Stake(window) => Some(*window),
        _ => None,
    });
    if !stakes.is_empty() {
        query.push_str(&format!(
            r#" stakes(account: "{user}", windows: [{stakes}]) {STAKE}"#
        ));
    }
    if parts.contains(&Part::Mine) {
        query.push_str(&format!(
            r#" held(account: "{user}") {STAKE} earned(account: "{user}") {{ token amount }} paid(account: "{user}") {{ token amount }}"#
        ));
    }
    query.push_str(" }");
    query
}

/// Asks the node for `parts` and puts what it says into what is held.
/// Whether anything was put.
async fn read_node(parts: &[Part], user: &str) -> Result<bool> {
    let asked = text(parts, user);
    // Read with the block the answer is of. (A client without that
    // service: the plain query, whose answer says no block.)
    let read = match host::read(asked.clone()).await {
        Ok(read) => read,
        Err(_) => pcp::stamp::Stamped {
            body: host::query(asked).await?.into_bytes(),
            block: None,
        },
    };
    let answer: serde_json::Value = serde_json::from_slice(&read.body)
        .map_err(|e| Error::new(format!("PoWer Play's answer: {e}")))?;
    let Some(data) = answer.get("data").filter(|data| data.is_object()) else {
        return Err(Error::new(format!(
            "PoWer Play refused the query: {}",
            answer.get("errors").cloned().unwrap_or_default()
        )));
    };
    let own = parts.iter().any(|part| part.own());
    // The person's own, refused (the session is not theirs): said as the
    // failure of what is theirs.
    let refused = own
        && ["stakes", "held", "earned", "paid"]
            .iter()
            .any(|field| data.get(*field).is_some_and(serde_json::Value::is_null));
    let mine_failed = refused.then(|| {
        answer["errors"][0]["message"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    });
    let got = read.block.as_ref().map_or(0, |b| b.number);
    Ok(with(|s| {
        // The person changed while it was read: what came is nobody's here.
        let theirs = s.user == user;
        // An answer that was asked for before following began and is of a
        // block before the subscription's answer may have missed a change.
        let before = got != 0 && s.status == Status::Following && got < s.follow_from;
        let mut put = Reads::new();
        for part in parts {
            let missed = s.asked_before.remove(part) && before;
            if part.own() && !theirs {
                continue;
            }
            // An answer of an earlier block than what is held (an event,
            // since) is dropped.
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
            put.insert(*part);
        }
        if put.contains(&Part::Head) {
            let state = &data["state"];
            s.head = state.is_object().then(|| Head {
                token: n(&state["token"]) as u32,
                label: state["label"].as_str().unwrap_or_default().to_string(),
                precision: n(&state["precision"]) as u8,
                pot: n(&state["pot"]),
                newest: n(&state["newest"]) as u32,
            });
        }
        // In the order asked: nothing where there is no such round.
        let asked = parts.iter().filter_map(|part| match part {
            Part::Round(window) => Some(*window),
            _ => None,
        });
        for (window, row) in asked.zip(rows(&data["rounds"])) {
            if put.contains(&Part::Round(window)) {
                s.rounds.insert(
                    window,
                    row.is_object().then(|| Round {
                        seed: bytes(&row["seed"]),
                        difficulty: n(&row["difficulty"]) as u8,
                        program: bytes(&row["program"]),
                        token: n(&row["token"]) as u32,
                        pot: n(&row["pot"]),
                        weight: n(&row["weight"]),
                        wins: n(&row["wins"]) as u32,
                        best: bytes(&row["best"]),
                        finder: row["finder"].as_str().unwrap_or_default().to_string(),
                    }),
                );
            }
        }
        if own && theirs {
            s.mine_failed = mine_failed;
        }
        let asked: Vec<u32> = parts
            .iter()
            .filter_map(|part| match part {
                Part::Stake(window) => Some(*window),
                _ => None,
            })
            .collect();
        for (at, window) in asked.iter().enumerate() {
            if put.contains(&Part::Stake(*window)) {
                let row = &data["stakes"][at];
                s.stakes
                    .insert(*window, row.is_object().then(|| stake_of(row)));
            }
        }
        if put.contains(&Part::Mine) {
            s.mine = Mine::default();
            if s.mine_failed.is_none() {
                s.mine.held = rows(&data["held"])
                    .iter()
                    .map(|row| (n(&row["window"]) as u32, stake_of(row)))
                    .collect();
                let amount = n(&data["earned"]["amount"]);
                if amount != 0 {
                    s.mine.token = n(&data["earned"]["token"]) as u32;
                    s.mine.earned = amount;
                }
                s.mine.paid = rows(&data["paid"])
                    .iter()
                    .map(|row| (n(&row["token"]) as u32, n(&row["amount"])))
                    .collect();
            }
        }
        // What is the person's own, as of this block: what the chain
        // applied up to it is in it.
        if own && theirs && put.iter().any(|part| part.own()) && s.mine_failed.is_none() {
            s.hear(got);
        }
        !put.is_empty()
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
                .filter(|part| !part.own())
                .take(READ_AT_ONCE)
                .copied()
                .collect();
            let parts: Vec<Part> = if public.is_empty() {
                free.into_iter().take(READ_AT_ONCE).collect()
            } else {
                public
            };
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
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.readers.remove(&self.id);
            }
        });
    }
}

// ------------------------------------------------------ the service's events

/// The subscription's query: it is there to be answered, and the least
/// the service answers. (What the open queries select is read by itself.)
fn subscription() -> String {
    "query { state { newest } }".to_string()
}

/// One event of the service, as a subscriber is sent it, of `block`: put
/// into what is held. Whether anything held changed. An event of a part
/// that is not held, and what is no event of this service, change nothing.
fn fold(body: &[u8], block: u32) -> bool {
    let Some((service, index, data)) = event_wire::unpack_body(body) else {
        return false;
    };
    if number_of(&host::service()) != Some(service) {
        return false;
    }
    let Some(event) = PowerPlayUi::decode(1u64 << index, data) else {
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
