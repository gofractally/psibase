//! The plugin's picture of the signed-in account at auth-sig: what it has
//! read of the chain, kept in its own memory, each part with the block it
//! is as of (gofractally/psibase#2712). It is gone with the instance:
//! nothing of it is kept anywhere else, and nothing repairs it.
//!
//! THREE PARTS ([`Part`]) ARE THE SIGNED-IN ACCOUNT'S OWN, each read by the
//! request `auth-sig-record` makes for it and by that crate's reader, and
//! by nothing else:
//! - the account's OWN record, with the ids of the sets of new keys that
//!   wait for its partner (one request);
//! - every account whose recovery partner it is (a list, page after page);
//! - those of them that wait for it (the other list).
//!
//! A part is read WHEN IT IS FIRST ASKED FOR ([`ensure`]), not before: who
//! is nobody's recovery partner, or never looks, has no list read.
//!
//! TWO MORE THINGS ARE HELD FOR WHOEVER ANSWERS FROM THE PICTURE:
//! - THE RECORD OF ANOTHER ACCOUNT ([`Part::Other`]), by the same one
//!   request, for as long as a live query that selects it is open
//!   ([`Reader`]) and no longer. The service tells of an account only that
//!   account and its recovery partner. So where the signed-in account is
//!   its partner an event names it and it is read again like the rest;
//!   where it is not, NO EVENT COMES: the record is as of when a query on
//!   it was last opened, a query that is opened reads it again, and every
//!   answer made of it says that it is not followed ([`kept`]).
//! - THE NODE'S LIST OF CHECKERS ([`Part::Checkers`]): which account holds
//!   which checker's code now, for the name a key's checker is shown under.
//!   It has no event and no block. It is read when a key is first to be
//!   shown, and again whenever a record or a list that is read is ANOTHER
//!   than what was held and has a key in it (a key that is new may be
//!   checked by code that is new), when following begins again and when the
//!   chain went another way. A checker account whose code is replaced while
//!   nothing else changes keeps its name beside the keys until then: the
//!   name is for showing only.
//!
//! HOW IT IS KEPT. The plugin follows auth-sig's events from the host's
//! sign-in on ([`start`]): one subscription, whose query is the request for
//! the account's own record, so its answer is that part. The service has
//! ONE event, `Changed { account }` (read by `auth-sig-record`, the one
//! reader of it), sent to the account and to its recovery partner:
//! - it names the signed-in account: the own record is to be read again;
//! - it names another account: the signed-in account is told as that
//!   account's partner (now, or until now), so both lists are to be read
//!   again, whether that account is in what is held of them or not;
//! - it is not that event (another service's, another bit): nothing.
//!
//! THE EVENT CARRIES NOTHING OF THE RECORD, and that is on purpose: an
//! event's data is at most 2048 bytes, and a record with its 8 sets of new
//! keys does not fit. In this auth-sig differs from auth-multi, whose
//! events carry what changed and are put into what is held. Here an event
//! only says WHICH part is no longer as the chain has it, and as of which
//! block: the part is read again, by its one request, at that block or
//! later ([`ensure`]), when it is next asked for. Do not "complete" the
//! event so that it could be put into what is held: see the service.
//!
//! NOTHING IS READ BECAUSE TIME PASSED. A pause that runs out, the change
//! that takes effect with it and a replaced owner key that expires are no
//! action and no event: an answer carries the times ("paused until",
//! "takes effect at", "expires at") and a view shows them. A block that
//! brings no event of the service reads nothing, however many pass.
//!
//! WHEN THE EVENTS ARE NOT FOLLOWED (the node has no place for another
//! subscriber, the connection was lost): every answer says so
//! ([`followed`]), what is held stays as it is, and nothing is read for it.
//! The plugin subscribes again at once and keeps no pause of its own (the
//! host holds a subscription until the node can be asked). A node that is
//! full answers the subscription's query and ends it, again and again: so
//! following counts as begun only with the first update AFTER the answer.
//! WHEN FOLLOWING BEGINS, with an answer of block B: the answer is the own
//! record, and whatever else is held as of a block before B may lack a
//! change no event will say, so it is to be read again at B or later.
//!
//! WHEN THE CHAIN WENT ANOTHER WAY (a subscription ends as `reset`): what
//! is held may be of blocks that are no more. All of it is to be read
//! again, and its blocks are forgotten, so that an answer of a lower block
//! number replaces it.
//!
//! AN ANSWER OF AN EARLIER BLOCK THAN WHAT IS HELD IS DROPPED (it was on
//! its way while a later one arrived). A READ THAT FAILS is kept as the
//! reason, and is what is said of the part until it is read again: by an
//! event that names it, by following that begins, or by whoever marks it
//! ([`stale`]: a query that is opened, the person's own action).
//!
//! ACCOUNTS ARE NUMBERS HERE. The event names an account by its number and
//! so do the records; the host says who is signed in by name, and for an
//! account whose name is hashed that is another text than the text of its
//! number. Nothing here compares two texts.

use crate::api::SERVICE;
use crate::Checker;
use auth_sig_record::{List, Listed, Listing, WithIds};
use psibase_client_plugin::{
    self as pcp, host, kind,
    stamp::{self, Stamp},
    AccountNumber, Error, Result, Signal,
};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// A part of the picture. (In the order they are read in: the node's list
/// of checkers after every record, since a record that changed has it read
/// again.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// The signed-in account's own record, with the ids of the sets of new
    /// keys that wait for its partner.
    Own,
    /// Every account whose recovery partner the signed-in account is.
    Accounts,
    /// Those of them that wait for it: paused, or frozen.
    Waiting,
    /// The record of another account, by its number, with the ids of its
    /// sets of new keys: held while a live query that selects it is open.
    Other(u64),
    /// The node's list of checkers.
    Checkers,
}

impl Part {
    /// The three parts that are the signed-in account's own.
    pub const SIGNED_IN: [Part; 3] = [Part::Own, Part::Accounts, Part::Waiting];
}

/// What was answered for a part.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Read {
    /// An account's record. None: the service holds no record of it.
    Record(Option<WithIds>),
    /// The list, whole, in the order of the accounts' numbers.
    List(Vec<Listed>),
    /// The node's list of checkers, in the node's order.
    Checkers(Vec<Checker>),
}

impl Read {
    /// Whether it has a key in it, whose checker's name is shown: a record
    /// there is, a list that is not empty.
    fn has_keys(&self) -> bool {
        match self {
            Read::Record(record) => record.is_some(),
            Read::List(listed) => !listed.is_empty(),
            Read::Checkers(_) => false,
        }
    }
}

/// What is held of a part, for one answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held<T> {
    /// Nothing was read yet.
    Nothing,
    /// The last read failed: why.
    Failed(Error),
    /// What the service answered.
    Read(T),
}

#[derive(Default)]
struct Slot {
    /// What the service last answered. None: nothing was read.
    read: Option<Read>,
    /// The block `read` is as of. None: the node did not say, or the chain
    /// went another way since.
    block: Option<Stamp>,
    /// The last read failed: why. It is said in place of what is held.
    error: Option<Error>,
    /// It is to be read again before it is answered from, at this block or
    /// later (0: at whatever block the node is at).
    again: Option<u32>,
}

impl Slot {
    fn holds(&self) -> bool {
        self.read.is_some() || self.error.is_some()
    }

    /// Whether it is to be read before it is answered from.
    fn wanted(&self) -> bool {
        self.again.is_some() || !self.holds()
    }

    /// Something of `block` changed it (0: it may lack something, of
    /// whatever block). Whether that was not known.
    fn mark(&mut self, block: u32) -> bool {
        let has_it = self.error.is_none()
            && self.read.is_some()
            && block > 0
            && self.block.as_ref().is_some_and(|at| at.number >= block);
        if has_it || self.again.is_some_and(|need| need >= block) {
            return false;
        }
        self.again = Some(block);
        true
    }

    /// What is held is as of `self.block` now: whether that is enough for
    /// what it was to be read again for. (A node that says no block is
    /// taken at its word.)
    fn settle(&mut self) {
        self.again = match (&self.block, self.again) {
            (Some(at), Some(need)) if at.number < need => Some(need),
            _ => None,
        };
    }
}

/// Where the one subscription to the service's events is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Status {
    /// None was asked for.
    #[default]
    Idle,
    /// Asked for, and its events have not begun.
    Starting,
    /// The node sends this plugin the service's events.
    Following,
    /// It ended, and the next one has not begun to be followed.
    Ended,
}

/// What is held of the record of an account no query was opened on.
static NOTHING: Slot = Slot {
    read: None,
    block: None,
    error: None,
    again: None,
};

#[derive(Default)]
struct State {
    /// Whose picture this is: the account's number (0: nobody's).
    user: u64,
    /// The three parts that are the signed-in account's own, in the order
    /// of [`Part::SIGNED_IN`].
    slots: [Slot; 3],
    /// The records of other accounts, by number: those an open live query
    /// selects.
    others: BTreeMap<u64, Slot>,
    /// The node's list of checkers.
    checkers: Slot,
    /// The live queries that are open, and the other accounts each selects.
    readers: BTreeMap<u64, Vec<u64>>,
    /// The number the last live query was opened under.
    opened: u64,
    status: Status,
    /// The task that subscribes is alive.
    running: bool,
    /// A subscription was asked for and has said nothing yet: its answer
    /// is the read of the own record that is waited for.
    awaiting_answer: bool,
    /// The service is being asked now, by one task.
    reading: bool,
}

impl State {
    fn slot(&self, part: Part) -> &Slot {
        match part {
            Part::Own => &self.slots[0],
            Part::Accounts => &self.slots[1],
            Part::Waiting => &self.slots[2],
            Part::Other(account) => self.others.get(&account).unwrap_or(&NOTHING),
            Part::Checkers => &self.checkers,
        }
    }

    fn slot_mut(&mut self, part: Part) -> &mut Slot {
        match part {
            Part::Own => &mut self.slots[0],
            Part::Accounts => &mut self.slots[1],
            Part::Waiting => &mut self.slots[2],
            Part::Other(account) => self.others.entry(account).or_default(),
            Part::Checkers => &mut self.checkers,
        }
    }

    /// Everything that is held, of whatever part.
    fn every_slot(&mut self) -> impl Iterator<Item = &mut Slot> {
        self.slots
            .iter_mut()
            .chain(self.others.values_mut())
            .chain(std::iter::once(&mut self.checkers))
    }

    /// The record of another account is held for the open queries that
    /// select it: one that none selects any more is dropped.
    fn forget_unselected(&mut self) {
        let readers = &self.readers;
        self.others
            .retain(|account, _| readers.values().any(|selected| selected.contains(account)));
    }

    /// Whether the service's events are sent to this plugin now. (Asked
    /// for and not yet heard of counts: see [`followed`].)
    fn followed(&self) -> bool {
        matches!(self.status, Status::Starting | Status::Following)
    }

    /// Whether a change of `part` made elsewhere arrives by itself: the
    /// events are followed, and the service tells `user` of that part. It
    /// tells an account of itself, and a recovery partner of its accounts;
    /// of another account it tells nobody else. (The node's list of
    /// checkers has no event, followed or not, and is never what makes an
    /// answer "not followed": see the head.)
    fn told(&self, part: Part, user: u64) -> bool {
        match part {
            Part::Checkers => true,
            _ if !self.followed() => false,
            Part::Own | Part::Accounts | Part::Waiting => true,
            Part::Other(_) => match &self.slot(part).read {
                Some(Read::Record(Some(other))) => other.record.partner == Some(user),
                _ => false,
            },
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// Something an answer is made of changed, or is to be read again.
    static CHANGED: Signal = Signal::new();
    /// The service said something that was waited for, or will not.
    static HEARD: Signal = Signal::new();
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// The signal whoever answers from the picture waits on.
pub fn changed() -> Signal {
    CHANGED.with(Signal::clone)
}

/// Says that what is held changed or is to be read again: whoever answers
/// from it does so again.
pub fn announce() {
    CHANGED.with(Signal::notify_all);
}

fn heard() {
    HEARD.with(Signal::notify_all);
}

/// Whether changes made elsewhere arrive by themselves: false once a
/// subscription has ended and until the next is followed. (Asked for and
/// not yet heard of counts as followed: what is held then was read just
/// now; if it comes to nothing the answer is given again, saying so.)
pub fn followed() -> bool {
    with(|s| s.followed())
}

/// Whether changes of `parts` made elsewhere arrive by themselves: what an
/// answer made of them says of itself. False while the events are not
/// followed, and for the record of another account whose recovery partner
/// the signed-in account is not: the service tells this plugin nothing of
/// it.
pub fn kept(parts: &[Part]) -> bool {
    let user = me();
    with(|s| s.followed() && s.user == user && parts.iter().all(|part| s.told(*part, user)))
}

/// Those of `parts` that a query that is OPENED has read again: a part no
/// event keeps (see [`kept`]; the node's list of checkers is not among
/// them), and a part whose last read failed.
pub fn unkept(parts: &[Part]) -> Vec<Part> {
    let user = me();
    with(|s| {
        parts
            .iter()
            .copied()
            .filter(|part| s.slot(*part).error.is_some() || !s.told(*part, user))
            .collect()
    })
}

/// The signed-in account's number (0: nobody is signed in).
fn me() -> u64 {
    pcp::rt::user_number().value
}

fn service() -> u64 {
    AccountNumber::from_text(SERVICE).map_or(0, |service| service.value)
}

/// The picture is `user`'s: another account's is dropped.
fn of_user(s: &mut State, user: u64) {
    if s.user != user {
        s.user = user;
        s.slots = Default::default();
        s.others.clear();
        s.checkers = Slot::default();
    }
}

fn held_of(part: Part) -> Held<Read> {
    let user = me();
    with(|s| {
        if s.user != user || user == 0 {
            return Held::Nothing;
        }
        let slot = s.slot(part);
        match (&slot.error, &slot.read) {
            (Some(why), _) => Held::Failed(why.clone()),
            (None, Some(read)) => Held::Read(read.clone()),
            (None, None) => Held::Nothing,
        }
    })
}

/// The signed-in account's own record as it is held, with the ids of the
/// sets of new keys that wait for its partner. `Read(None)`: the service
/// holds no record of it (it does not sign with a key).
pub fn own() -> Held<Option<WithIds>> {
    record(Part::Own)
}

/// The record of another account as it is held, by the account's number,
/// with the ids of its sets of new keys. `Read(None)`: the service holds
/// no record of it.
pub fn other(account: u64) -> Held<Option<WithIds>> {
    record(Part::Other(account))
}

fn record(part: Part) -> Held<Option<WithIds>> {
    match held_of(part) {
        Held::Read(Read::Record(record)) => Held::Read(record),
        Held::Failed(why) => Held::Failed(why),
        _ => Held::Nothing,
    }
}

/// The node's list of checkers as it is held, in the node's order.
pub fn checkers() -> Held<Vec<Checker>> {
    match held_of(Part::Checkers) {
        Held::Read(Read::Checkers(list)) => Held::Read(list),
        Held::Failed(why) => Held::Failed(why),
        _ => Held::Nothing,
    }
}

/// One of the signed-in account's two lists as it is held: each account
/// with its record and its sets of new keys, in the order of their
/// numbers.
pub fn list(list: List) -> Held<Vec<Listed>> {
    let part = match list {
        List::Accounts => Part::Accounts,
        List::Waiting => Part::Waiting,
    };
    match held_of(part) {
        Held::Read(Read::List(listed)) => Held::Read(listed),
        Held::Failed(why) => Held::Failed(why),
        _ => Held::Nothing,
    }
}

/// The block an answer made of `parts` is as of: the earliest of the
/// blocks they are held as of (0: none of them says one; the node's list
/// of checkers never does).
pub fn as_of(parts: &[Part]) -> u32 {
    let user = me();
    with(|s| {
        if s.user != user {
            return 0;
        }
        parts
            .iter()
            .filter_map(|part| s.slot(*part).block.as_ref().map(|at| at.number))
            .min()
            .unwrap_or(0)
    })
}

/// Those of `parts` that are to be read before they are answered from.
pub fn to_read(parts: &[Part]) -> Vec<Part> {
    let user = me();
    with(|s| {
        parts
            .iter()
            .copied()
            .filter(|part| s.user != user || s.slot(*part).wanted())
            .collect()
    })
}

/// What is held of `parts` may lack something: each is read again when it
/// is next asked for. `block`: what it lacks is of that block (0: of
/// whatever block). For whoever knows what no event says: a query that is
/// opened while the events are not followed, the person's own action.
pub fn stale(parts: &[Part], block: u32) {
    let user = me();
    let marked = with(|s| {
        if s.user != user {
            return false;
        }
        let mut marked = false;
        for part in parts {
            // (Asked first, and not by `slot_mut`: nothing is made for the
            // record of an account that is not held.)
            if s.slot(*part).holds() {
                marked |= s.slot_mut(*part).mark(block);
            }
        }
        marked
    });
    if marked {
        announce();
    }
}

// ---------------------------------------------------- the open live queries

/// A live query that is open. While it is, the records of the other
/// accounts it selects are held; dropped (the query was withdrawn), it is
/// forgotten, and a record no open query selects any more with it.
pub struct Reader {
    id: u64,
    opened: Cell<bool>,
}

impl Reader {
    /// A query is opened. The service's events are followed from now on,
    /// if they are not.
    pub fn open() -> Reader {
        start();
        let id = with(|s| {
            s.opened += 1;
            s.readers.insert(s.opened, Vec::new());
            s.opened
        });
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

    /// What the query selects, said BEFORE any of it is read: the records
    /// of other accounts among `parts` are held from now on, and one the
    /// query no longer selects is not held for it.
    pub fn selected(&self, parts: &[Part]) {
        let others = parts
            .iter()
            .filter_map(|part| match part {
                Part::Other(account) => Some(*account),
                _ => None,
            })
            .collect();
        with(|s| {
            s.readers.insert(self.id, others);
            s.forget_unselected();
        });
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // (Not while the state is in use: a query's task is dropped by the
        // runtime, never from inside the plugin's own borrow.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.readers.remove(&self.id);
                s.forget_unselected();
            }
        });
    }
}

// --------------------------------------------------------- the service's answer

/// One request of the service's query side, with the block its answer was
/// read at: now, or (`at_least`) at that block or later.
async fn post(request: Vec<u8>, at_least: Option<u32>) -> Result<stamp::Stamped> {
    let query = host::Query::pql(request);
    match at_least {
        Some(block) => host::proxy().read_at(query, block).await,
        None => host::proxy().read(query).await,
    }
}

/// The record of `account` an answer says, as the one reader reads it.
fn record_of(account: u64, answer: &[u8]) -> Result<Read> {
    auth_sig_record::read_with_ids(account, answer)
        .map(Read::Record)
        .map_err(|why| crate::not_read(why, account))
}

/// Asks the service for the record of `account`, by its one request.
async fn ask_record(account: u64, at_least: Option<u32>) -> (Result<Read>, Option<Stamp>) {
    match post(auth_sig_record::with_ids_request(account), at_least).await {
        Ok(got) => (record_of(account, &got.body), got.block),
        Err(error) => (Err(error), None),
    }
}

/// The earlier of two blocks; none where either is not said.
fn earlier(a: Option<Stamp>, b: Option<Stamp>) -> Option<Stamp> {
    match (a, b) {
        (Some(a), Some(b)) if a.number <= b.number => Some(a),
        (Some(_), Some(b)) => Some(b),
        _ => None,
    }
}

/// Asks for `part` of `user`: what is answered, and the block that is as
/// of. A LIST IS AS OF THE EARLIEST BLOCK ANY OF ITS PAGES WAS READ AT: an
/// event of a later block that names an account of an earlier page has it
/// read again. The node's list of checkers is asked of the node, as
/// nobody, and says no block.
async fn ask(part: Part, user: u64, at_least: Option<u32>) -> (Result<Read>, Option<Stamp>) {
    let list = match part {
        Part::Own => return ask_record(user, at_least).await,
        Part::Other(account) => return ask_record(account, at_least).await,
        Part::Checkers => return (crate::current_checkers().await.map(Read::Checkers), None),
        Part::Accounts => List::Accounts,
        Part::Waiting => List::Waiting,
    };
    let mut page = auth_sig_record::first_page(list, user, auth_sig_record::PAGE);
    let mut block: Option<Option<Stamp>> = None;
    loop {
        let got = match post(page.request().to_vec(), at_least).await {
            Ok(got) => got,
            Err(error) => return (Err(error), None),
        };
        block = Some(match block {
            None => got.block,
            Some(before) => earlier(before, got.block),
        });
        match page.answered(&got.body) {
            Ok(Listing::More(next)) => page = next,
            Ok(Listing::Whole(listed)) => return (Ok(Read::List(listed)), block.flatten()),
            Err(why) => return (Err(crate::not_read(why, user)), None),
        }
    }
}

/// Puts an answer (as of `block`), or the failure to get one, into what is
/// held of `part`. Whether anything held changed.
///
/// A record or a list that is ANOTHER than what was held, and has a key in
/// it, has the node's list of checkers read again where one is held: a key
/// that is new may be checked by code that is new.
fn take(part: Part, user: u64, read: Result<Read>, block: Option<Stamp>) -> bool {
    with(|s| {
        // (Another account signed in while it was asked: not its picture.)
        if s.user != user {
            return false;
        }
        let slot = s.slot_mut(part);
        let (changed, new_keys) = match read {
            Ok(read) => {
                // (It was answered: a failure held from before is over,
                // also where what is held is newer than this answer.)
                let failed = slot.error.take().is_some();
                if slot.read.is_some()
                    && stamp::order(slot.block.as_ref(), block.as_ref()) == stamp::Order::Older
                {
                    slot.settle();
                    return failed;
                }
                let another = slot.read.as_ref() != Some(&read);
                let new_keys = another && read.has_keys();
                let changed = failed || another || slot.block != block;
                slot.read = Some(read);
                slot.block = block;
                slot.settle();
                (changed, new_keys)
            }
            Err(why) => {
                let changed = slot.error.as_ref() != Some(&why) || slot.again.is_some();
                slot.error = Some(why);
                slot.again = None;
                (changed, false)
            }
        };
        if new_keys && s.checkers.holds() {
            s.checkers.again = Some(0);
        }
        changed
    })
}

/// The service is being asked by one task. When the task ends, or is
/// dropped where it waits, it no longer is, and whoever waits asks for
/// itself.
struct Asking;

impl Drop for Asking {
    fn drop(&mut self) {
        // (Not while the state is in use: a task dropped then is dropped
        // by the runtime, never from inside the plugin's own borrow.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.reading = false;
            }
        });
        let _ = HEARD.try_with(Signal::notify_all);
    }
}

/// Has `parts` held as the chain has them, as far as the plugin can know:
/// each that was never read, or that is to be read again, is read ONCE,
/// one request out at a time. The own record is not asked for while the
/// first subscription's answer is on its way: that answer is it. Whether
/// anything held changed.
///
/// A read that fails is held as the failure of its part ([`Held::Failed`])
/// and is not asked again here. A part that an event names while it is
/// being read stays to be read: the event was announced, so whoever
/// answers from the picture comes here again.
///
/// Nobody signed in: nothing is asked.
pub async fn ensure(parts: &[Part]) -> bool {
    let user = me();
    if user == 0 {
        return false;
    }
    enum Next {
        Done,
        Wait,
        Read(Option<u32>),
    }
    let mut changed = false;
    for part in parts.iter().copied() {
        loop {
            let said = HEARD.with(Signal::wait);
            let next = with(|s| {
                of_user(s, user);
                let slot = s.slot(part);
                let (wanted, holds, again) = (slot.wanted(), slot.holds(), slot.again);
                if !wanted {
                    Next::Done
                } else if s.reading || (part == Part::Own && s.awaiting_answer && !holds) {
                    Next::Wait
                } else {
                    s.reading = true;
                    Next::Read(again.filter(|block| *block > 0))
                }
            });
            match next {
                Next::Done => break,
                Next::Wait => said.await,
                Next::Read(at_least) => {
                    let asking = Asking;
                    let (read, block) = ask(part, user, at_least).await;
                    changed |= take(part, user, read, block);
                    drop(asking);
                    break;
                }
            }
        }
    }
    changed
}

// ------------------------------------------------------ the service's events

/// The events of one block, as a subscriber is sent them: each part an
/// event says changed is to be read again, at that block or later. Whether
/// any part was marked.
fn fold(events: &[Vec<u8>], block: u32, user: u64) -> bool {
    let service = service();
    with(|s| {
        if s.user != user {
            return false;
        }
        let mut marked = false;
        for body in events {
            let Some(account) = auth_sig_record::changed_account(body, service) else {
                continue;
            };
            if account == user {
                marked |= s.slot_mut(Part::Own).mark(block);
            } else {
                // Told of another account: as its recovery partner, now or
                // until now. It came into the lists, left them, or what
                // they show of it changed; and its record, where a query
                // that is open selects it, is no longer as the chain has it.
                marked |= s.slot_mut(Part::Accounts).mark(block);
                marked |= s.slot_mut(Part::Waiting).mark(block);
                if let Some(other) = s.others.get_mut(&account) {
                    marked |= other.mark(block);
                }
            }
        }
        marked
    })
}

/// The service's events are followed from now on, if they are not: by the
/// host's sign-in, and by whoever opens a query that is answered from the
/// picture.
pub fn start() {
    // (Nobody is signed in: there is no account to follow as, and nothing
    // counts as asked for.)
    if me() == 0 {
        return;
    }
    let start = with(|s| {
        if s.running {
            return false;
        }
        s.running = true;
        s.status = Status::Starting;
        s.awaiting_answer = true;
        true
    });
    if start {
        pcp::spawn(follow());
    }
}

/// One subscription, and when it ends the next, at once: THE HOST holds a
/// subscription until the node can be asked. Nothing here pauses, and
/// nothing here reads because time passed. A subscription that ended
/// without having said anything is not asked for again until [`start`].
async fn follow() -> Result<()> {
    loop {
        let user = me();
        let mut said = false;
        let mut ended = None;
        if user != 0 {
            with(|s| of_user(s, user));
            // This subscription's answer, from when it came until its
            // events begin: the block it is of, and the own record it says
            // where that was not put into what is held at once.
            let mut answered: Option<u32> = None;
            let mut kept: Option<Result<Read>> = None;
            let mut updates = host::subscribe_pql(auth_sig_record::with_ids_request(user));
            loop {
                let update = match updates.next().await {
                    Some(Ok(update)) => update,
                    Some(Err(error)) => {
                        ended = Some(error);
                        break;
                    }
                    None => break,
                };
                said = true;
                let mut changed = false;
                if let Some(answer) = &update.answer {
                    answered = Some(update.block);
                    let read = record_of(user, answer);
                    if with(|s| s.user == user && !s.slot(Part::Own).holds()) {
                        // The first read of the own record.
                        changed |= take(Part::Own, user, read, Some(stamp_of(update.block)));
                    } else {
                        kept = Some(read);
                    }
                    with(|s| s.awaiting_answer = false);
                    heard();
                } else if let Some(from) = answered.take() {
                    // The first update after the answer: the events come.
                    changed |= began(user, from, kept.take());
                }
                changed |= fold(&update.events, update.block, user);
                if changed {
                    announce();
                }
            }
        }
        // It ended (the node has no place, the connection was lost, the
        // chain went another way, nobody is signed in): whoever answers
        // from the picture says so. What is held stays as it is and is not
        // read, unless the chain went another way.
        let reset = ended.is_some_and(|error| error.kind() == kind::RESET);
        let was = with(|s| {
            s.awaiting_answer = false;
            s.running = said;
            if reset && s.user == user {
                for slot in s.every_slot() {
                    slot.block = None;
                    if slot.holds() {
                        slot.again = Some(0);
                    }
                }
            }
            std::mem::replace(&mut s.status, Status::Ended)
        });
        heard();
        if was != Status::Ended || reset {
            announce();
        }
        if !said {
            return Ok(());
        }
    }
}

fn stamp_of(block: u32) -> Stamp {
    Stamp {
        number: block,
        id: String::new(),
    }
}

/// Following begins: the events of every block after `from`, the block of
/// the subscription's answer, are sent from now on. `kept`: the own record
/// that answer said, where it was not put into what is held when it came.
/// Whatever else is held as of a block before `from`, or of no block, may
/// lack a change that no event will say: it is to be read again at `from`
/// or later (the two lists, the record of another account, the node's list
/// of checkers). Whether anything held changed or is to be read.
fn began(user: u64, from: u32, kept: Option<Result<Read>>) -> bool {
    let mut changed = with(|s| {
        if s.user != user {
            return false;
        }
        let mut changed = std::mem::replace(&mut s.status, Status::Following) != Status::Following;
        // (All but the first, the own record: the answer is it.)
        for slot in s.every_slot().skip(1) {
            if slot.holds() {
                changed |= slot.mark(from);
            }
        }
        changed
    });
    if let Some(read) = kept {
        changed |= take(Part::Own, user, read, Some(stamp_of(from)));
        heard();
    }
    changed
}
