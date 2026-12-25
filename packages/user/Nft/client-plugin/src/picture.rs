//! The plugin's picture of the nft service: what ONE account, the
//! signed-in one, has there (the NFTs it owns, the offers to it and by it,
//! the issuers whose NFTs it accepts at once), kept in the plugin's own
//! memory, and what the user did here that the chain has not yet said.
//! Every answer of a live query is made from it. It is gone with the
//! instance: nothing of it is kept anywhere else, and nothing repairs it.
//!
//! AN ACCOUNT IS HELD AS ITS NUMBER, and what is the user's is told by
//! comparing numbers (`names`). A name is asked for only where an answer is
//! worded for a person (`query`).
//!
//! WHERE IT COMES FROM. While a live query is open the plugin keeps ONE
//! subscription to its service, whose query is the service's
//! `accountView` of the account ([`follow`]). Its ANSWER is the start; the
//! service's EVENTS of every block after it are folded in ([`Held::apply`]:
//! an event only adds, replaces and removes; one about something that is
//! not held changes nothing, and so does one that comes twice). Every
//! event names its NFT's issuer, so an NFT that is seen for the first time
//! in an event is held whole: THE NODE IS NOT ASKED BECAUSE AN EVENT CAME,
//! and not again for any of what the start said.
//!
//! THE USER'S OWN CHANGES ([`begin`], [`drop_change`], [`confirm`]). An
//! intent shows at once, laid over what is held and marked as not yet
//! confirmed. It is taken off again when the chain has said what became
//! of it: by the service's event of it, which is folded like any other
//! (what an action did is the service's to say: the id of a new NFT, for
//! one; whether an NFT that was sent was accepted at once, for another),
//! or when the chain refused it. Nothing is written into what is held on
//! the plugin's own word.
//!
//! NOT FOLLOWED (the node has no place for another subscriber; the
//! connection was lost and is not yet back): NOTHING IS READ AS TIME
//! PASSES. Every answer says so (`Live::followed`); the start is read from
//! the node when a query is OPENED and once after a change of the user's
//! own was applied. When a subscription ends the plugin subscribes again
//! AT ONCE and keeps no pause of its own: the host holds the next one
//! until the node can be asked. A node that is full ANSWERS the query and
//! then ends the subscription, again and again: such an answer alone
//! changes nothing that is held; it becomes what is held when the events
//! after it come (following has begun).

use crate::events;
use crate::names;
use crate::node::{self, Start};
use nft_core::ui::NftUi;
use psibase::AccountNumber;
use psibase_client_plugin::{self as pcp, host, kind, stamp::Stamp, Error, Result, Signal};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// An offer of an NFT that has not been accepted or taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    /// The account that made the NFT.
    pub issuer: AccountNumber,
    /// The account that offers it: its owner.
    pub creditor: AccountNumber,
    /// The account it is offered to.
    pub debitor: AccountNumber,
}

/// What the account has, as the chain has it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    /// The NFTs the account owns, including those it has on offer: each
    /// with the account that made it.
    pub owned: BTreeMap<u32, AccountNumber>,
    /// The offers the account is either side of, by NFT.
    pub offers: BTreeMap<u32, Offer>,
    /// The issuers whose NFTs the account accepts at once when one is sent
    /// to it. An issuer that is not here: its NFTs wait to be accepted.
    pub auto_accept: BTreeSet<AccountNumber>,
    /// The account has more than this (the service cut the start).
    pub more: bool,
    /// The block this is as of: the block it was read at, then the block
    /// of the last event that changed it.
    pub block: u32,
    /// The block it was read at: only the events of later blocks are put
    /// into it.
    read_at: u32,
}

impl Held {
    fn of(start: Start, block: u32) -> Held {
        Held {
            owned: start.owned,
            offers: start.offers,
            auto_accept: start.auto_accept,
            more: start.more,
            block,
            read_at: block,
        }
    }

    /// THE FOLD: one event of the service put into what is held of the
    /// account `me`. Whether anything changed. It only adds, replaces and
    /// removes, and decides nothing the service decided; an event about
    /// something that is not held changes nothing, and neither does an
    /// event that was put in before.
    ///
    /// AN EVENT ALSO REACHES THE ACCOUNT THAT MADE THE NFT (`Burned`,
    /// `Accepted`: who holds what it made changed). That alone changes
    /// nothing here: what is held is the account's OWN, so an event is put
    /// in only where the account is the owner, the creditor or the debitor
    /// in it.
    pub fn apply(&mut self, me: AccountNumber, event: &NftUi) -> bool {
        match event {
            NftUi::Minted { nft, issuer } => {
                *issuer == me && self.owned.insert(*nft, *issuer) != Some(*issuer)
            }
            NftUi::Burned { nft, owner, .. } => *owner == me && self.owned.remove(nft).is_some(),
            NftUi::Offered {
                nft,
                issuer,
                creditor,
                debitor,
                ..
            } => {
                let offer = Offer {
                    issuer: *issuer,
                    creditor: *creditor,
                    debitor: *debitor,
                };
                (*creditor == me || *debitor == me)
                    && self.offers.insert(*nft, offer) != Some(offer)
            }
            NftUi::Accepted {
                nft,
                issuer,
                creditor,
                debitor,
                ..
            } => {
                if *creditor != me && *debitor != me {
                    return false;
                }
                let owned = self.owned.get(nft).copied();
                let offered = self.offers.remove(nft).is_some();
                if *creditor == me {
                    self.owned.remove(nft);
                }
                if *debitor == me {
                    self.owned.insert(*nft, *issuer);
                }
                offered || owned != self.owned.get(nft).copied()
            }
            NftUi::TakenBack {
                nft,
                creditor,
                debitor,
                ..
            } => (*creditor == me || *debitor == me) && self.offers.remove(nft).is_some(),
            NftUi::AutoDebitSet {
                account,
                issuer,
                autodebit,
            } => {
                *account == me
                    && if *autodebit {
                        self.auto_accept.insert(*issuer)
                    } else {
                        self.auto_accept.remove(issuer)
                    }
            }
        }
    }

    /// What the user did and the chain has not yet said, laid over what is
    /// held: what the action does if the chain takes it.
    fn lay(&mut self, me: AccountNumber, change: &Change) {
        match *change {
            // (Its id is the service's to give: it shows when the chain says.)
            Change::Mint => {}
            // (Sent, it is on offer. Whether `to` accepts this issuer's
            // NFTs at once is `to`'s alone to know: if it does, the
            // service says so in the same block, and the NFT is gone.)
            Change::Give { nft, to } => {
                if let Some(issuer) = self.owned.get(&nft).copied() {
                    self.offers.insert(
                        nft,
                        Offer {
                            issuer,
                            creditor: me,
                            debitor: to,
                        },
                    );
                }
            }
            Change::Take { nft } => {
                if let Some(offer) = self.offers.get(&nft).copied() {
                    if offer.debitor == me {
                        self.offers.remove(&nft);
                        self.owned.insert(nft, offer.issuer);
                    }
                }
            }
            Change::TakeBack { nft } => {
                if self
                    .offers
                    .get(&nft)
                    .is_some_and(|offer| offer.creditor == me)
                {
                    self.offers.remove(&nft);
                }
            }
            Change::Burn { nft } => {
                self.owned.remove(&nft);
            }
            Change::AutoAccept { issuer, on } => {
                if on {
                    self.auto_accept.insert(issuer);
                } else {
                    self.auto_accept.remove(&issuer);
                }
            }
        }
    }
}

/// What the user did here: one action of the service, in a transaction of
/// its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Mint,
    /// The NFT is sent to `to` (the service's `transfer`).
    Give {
        nft: u32,
        to: AccountNumber,
    },
    Take {
        nft: u32,
    },
    TakeBack {
        nft: u32,
    },
    Burn {
        nft: u32,
    },
    /// The NFTs of `issuer` are accepted at once (`on`), or wait.
    AutoAccept {
        issuer: AccountNumber,
        on: bool,
    },
}

/// Whether `event` is the service's word of what became of `change`, made
/// by the account `me`.
fn settles(change: &Change, me: AccountNumber, event: &NftUi) -> bool {
    match (change, event) {
        (Change::Mint, NftUi::Minted { issuer, .. }) => *issuer == me,
        // (An NFT that was sent is OFFERED first, whatever comes of it: if
        // `to` accepts it at once, the service's `Accepted` follows in the
        // same block and is folded like any other.)
        (
            Change::Give { nft, to },
            NftUi::Offered {
                nft: of,
                creditor,
                debitor,
                ..
            },
        ) => of == nft && *creditor == me && debitor == to,
        (
            Change::Take { nft },
            NftUi::Accepted {
                nft: of, debitor, ..
            },
        ) => of == nft && *debitor == me,
        (
            Change::TakeBack { nft },
            NftUi::TakenBack {
                nft: of, creditor, ..
            },
        ) => of == nft && *creditor == me,
        (Change::Burn { nft }, NftUi::Burned { nft: of, owner, .. }) => of == nft && *owner == me,
        (
            Change::AutoAccept { issuer, on },
            NftUi::AutoDebitSet {
                account,
                issuer: of,
                autodebit,
            },
        ) => *account == me && of == issuer && autodebit == on,
        _ => false,
    }
}

struct Unconfirmed {
    id: u64,
    change: Change,
    /// The block the chain applied it in, once the host said so: the
    /// service's event of it is in that block.
    applied: Option<u32>,
}

/// Where the one subscription to the service's events is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Status {
    /// No live query is open: there is none.
    #[default]
    Idle,
    /// Asked for, and the events after its answer have not begun to come.
    Starting,
    /// The node sends this plugin the service's events.
    Following,
    /// It ended, and the next one has not begun to be followed.
    Ended,
}

#[derive(Default)]
struct State {
    /// None: not read yet.
    held: Option<Held>,
    /// In the order they were made.
    unconfirmed: Vec<Unconfirmed>,
    /// The open live queries.
    readers: BTreeSet<u64>,
    status: Status,
    /// A subscription's answer that is not what is held: it becomes that
    /// when the events after it come.
    candidate: Option<Held>,
    /// While following: the latest block the node sent.
    through: u32,
    /// The start is being read from the node now, not by the subscription.
    reading: bool,
    /// Why the service would not give the account's NFTs: every open query
    /// ends with it; one opened anew asks again.
    refused: Option<String>,
    next: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// Something a live query may select changed.
    static CHANGED: Signal = Signal::new();
    /// A read of the start ended.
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

/// The block what is held is as of (0: nothing is held).
pub fn as_of() -> u32 {
    with(|s| s.held.as_ref().map_or(0, |held| held.block))
}

/// What an answer says of itself ([`pcp::live::Live::followed`]): false
/// once a subscription has ended and until the next is followed. (Asked
/// for and not yet followed counts as followed: what is held then is the
/// subscription's own answer, of just now; if it comes to nothing the
/// answer is given again, saying so.)
pub fn followed() -> bool {
    with(|s| matches!(s.status, Status::Starting | Status::Following))
}

/// What a live query is answered from.
pub struct Shown {
    /// What is held, with the user's unconfirmed changes laid over it.
    pub held: Held,
    /// The user did something here that the chain has not yet said.
    pub pending: bool,
}

/// What the account `me` has, as it is shown; none: it is not read yet.
pub fn shown(me: AccountNumber) -> Option<Shown> {
    with(|s| {
        let mut held = s.held.clone()?;
        for unconfirmed in &s.unconfirmed {
            held.lay(me, &unconfirmed.change);
        }
        Some(Shown {
            held,
            pending: !s.unconfirmed.is_empty(),
        })
    })
}

/// Whether a query has to wait for [`ready`] before it is answered:
/// nothing is held yet, or it was just opened (`navigated`) while the
/// service's events are not followed.
pub fn to_read(navigated: bool) -> bool {
    with(|s| s.held.is_none() || (navigated && s.status == Status::Ended))
}

/// Has the account's NFTs held: the subscription's answer is waited for;
/// where no subscription is being answered they are read from the node.
/// `navigated`: the query that asks was just opened, which while the
/// service's events are not followed is when what is held is read again.
pub async fn ready(navigated: bool) -> Result<()> {
    if navigated && with(|s| s.status == Status::Ended && s.held.is_some()) {
        read_start().await?;
    }
    loop {
        let changed = CHANGED.with(Signal::wait);
        match with(|s| (s.held.is_some(), s.status, s.refused.clone())) {
            (true, _, _) => return Ok(()),
            (false, _, Some(why)) => return Err(Error::of(kind::REFUSED, why)),
            (false, Status::Starting, _) => changed.await,
            (false, _, _) => {
                read_start().await?;
            }
        }
    }
}

// ------------------------------------------------- the user's own changes

/// The user did this now: it shows at once, marked as not yet confirmed.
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
    with(|s| s.unconfirmed.retain(|own| own.id != id));
    announce();
}

/// The chain applied it, in `block`. WHAT BECAME OF IT IS THE SERVICE'S TO
/// SAY: its event of it, in that block, is folded like any other, and
/// takes the change off (it may have come already: then there is nothing
/// to do). Until then the change stays laid over what is held, marked.
/// Should the block pass without that event, the change is taken off when
/// a later block comes.
///
/// While the service's events are not followed there is no such event:
/// the start is then read from the node, once, and the change taken off.
pub fn confirm(id: u64, block: Option<Stamp>) {
    let read = with(|s| {
        let Some(at) = s.unconfirmed.iter().position(|own| own.id == id) else {
            return false;
        };
        // (A host that does not say the block: it is no earlier than the
        // latest block the node sent.)
        let number = block.map_or(s.through, |block| block.number);
        match s.status {
            // (A later block came already: its event is not coming.)
            Status::Following if s.through > number => {
                s.unconfirmed.remove(at);
                false
            }
            Status::Starting | Status::Following => {
                s.unconfirmed[at].applied = Some(number);
                false
            }
            // (Nobody is shown it.)
            Status::Idle | Status::Ended if s.readers.is_empty() => {
                s.unconfirmed.remove(at);
                false
            }
            Status::Idle | Status::Ended => {
                s.unconfirmed[at].applied = Some(number);
                true
            }
        }
    });
    announce();
    if read {
        pcp::spawn(refresh());
    }
}

/// A change of the user's own was applied and no event will say what
/// became of it: the start is read from the node, once, and what the
/// chain applied is no longer laid over it.
async fn refresh() -> Result<()> {
    // (A read that was already on its way may be of before the change:
    // this one's own is waited for.)
    let mut outcome = read_start().await;
    while let Ok(false) = outcome {
        outcome = read_start().await;
    }
    with(|s| {
        if !matches!(s.status, Status::Starting | Status::Following) {
            s.unconfirmed.retain(|own| own.applied.is_none());
        }
    });
    announce();
    outcome.map(|_| ())
}

// ------------------------------------------------------- reading the node

/// `start`, read at `block`, is what is held from now on. What the chain
/// had applied by then of the user's own changes is in it.
fn install(s: &mut State, start: Held) {
    let block = start.block;
    s.unconfirmed
        .retain(|own| !own.applied.is_some_and(|applied| applied <= block));
    s.held = Some(start);
}

/// The start is being read by one task. When the task ends, or is dropped
/// where it waits (its query was withdrawn), it is no longer being read,
/// and whoever waits for it asks for itself.
struct Reading;

impl Drop for Reading {
    fn drop(&mut self) {
        // (Not while the state is in use: a task dropped then is dropped
        // by the runtime, never from inside the plugin's own borrow.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.reading = false;
            }
        });
        let _ = READ.try_with(Signal::notify_all);
    }
}

/// Reads the start from the node, once, not by the subscription: for when
/// no subscription is being answered. Whether this call read it (false:
/// another task was reading it, and that was waited for).
async fn read_start() -> Result<bool> {
    let read = READ.with(Signal::wait);
    if with(|s| std::mem::replace(&mut s.reading, true)) {
        read.await;
        return Ok(false);
    }
    let _reading = Reading;
    let asked = node::start_text(&host::user());
    // Read with the block the answer is of. (A client without that
    // service: the plain query, whose answer says no block.)
    let got = match host::read(asked.clone()).await {
        Ok(got) => got,
        Err(error) if error.is_unknown_method() => pcp::stamp::Stamped {
            body: host::query(asked).await?.into_bytes(),
            block: None,
        },
        Err(error) => return Err(error),
    };
    let start = node::start(&got.body)?;
    let block = got.block.map(|block| block.number);
    let changed = with(|s| {
        // While the service's events are followed, what is held is as the
        // chain has it. And an answer of an earlier block than what is
        // held is dropped. (An answer that does not say its block is taken
        // to be no older than what is held.)
        let held = s.held.as_ref().map_or(0, |held| held.block);
        if s.status == Status::Following || block.is_some_and(|block| held > block) {
            return false;
        }
        install(s, Held::of(start, block.unwrap_or(held)));
        true
    });
    if changed {
        announce();
    }
    Ok(true)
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
        // (Nobody signed in: there is no account to follow.)
        let user = host::user();
        let (id, start) = with(|s| {
            s.next += 1;
            let id = s.next;
            s.readers.insert(id);
            let start = s.status == Status::Idle && !user.is_empty();
            if start {
                s.status = Status::Starting;
                s.refused = None;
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
}

impl Drop for Reader {
    fn drop(&mut self) {
        // (Not while the state is in use: see `Reading`'s drop.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.readers.remove(&self.id);
            }
        });
    }
}

// ------------------------------------------------- the service's events

/// Nothing is followed and nothing is held any more.
fn idle(s: &mut State) {
    s.status = Status::Idle;
    s.held = None;
    s.candidate = None;
    s.through = 0;
    // (What the chain applied has nobody to be shown to.)
    s.unconfirmed.retain(|own| own.applied.is_none());
}

/// The answer of a subscription, read at `block`. Whether what is held
/// changed. It is what is held where nothing was; otherwise it waits for
/// the events after it: an answer alone refreshes nothing (see the head of
/// this file).
fn answer_came(start: Start, block: u32) -> bool {
    with(|s| {
        let start = Held::of(start, block);
        if s.held.is_some() {
            s.candidate = Some(start);
            return false;
        }
        install(s, start);
        true
    })
}

/// The first block after the answer of `answered` came: the node sends the
/// service's events from now on, and they are folded into that answer.
fn begin_following(answered: u32) {
    with(|s| {
        if let Some(start) = s.candidate.take() {
            install(s, start);
        }
        s.status = Status::Following;
        s.through = answered;
    })
}

/// The events of `block`, as the node sent them (all of the block's, or
/// some): each is folded into what is held, and takes off the user's own
/// change it is the chain's word of. Whether anything changed.
fn fold(me: AccountNumber, block: u32, events: &[NftUi]) -> bool {
    with(|s| {
        let State {
            held,
            unconfirmed,
            through,
            ..
        } = s;
        let mut changed = false;
        if let Some(held) = held.as_mut().filter(|start| block > start.read_at) {
            for event in events {
                if held.apply(me, event) {
                    held.block = held.block.max(block);
                    changed = true;
                }
                if let Some(at) = unconfirmed
                    .iter()
                    .position(|own| settles(&own.change, me, event))
                {
                    unconfirmed.remove(at);
                    changed = true;
                }
            }
        }
        // What the chain applied in an earlier block, and whose event did
        // not come with that block.
        let before = unconfirmed.len();
        unconfirmed.retain(|own| !own.applied.is_some_and(|applied| applied < block));
        *through = (*through).max(block);
        changed || before != unconfirmed.len()
    })
}

/// Follows the service's events for as long as a live query is open: one
/// subscription, and when it ends the next, at once. THE HOST holds a
/// subscription until the node can be asked; nothing here pauses, and
/// nothing here reads because time passed.
async fn follow() -> Result<()> {
    let user = host::user();
    let me = names::me();
    // (The plugin's own service, as the node names the emitter of an event.)
    let service = names::number_of(&host::service()).unwrap_or_default();
    loop {
        // The block of this subscription's answer, once it came.
        let mut answered = None;
        let mut updates = host::subscribe(node::start_text(&user));
        loop {
            let update = updates.next().await;
            // No query is open any more: the subscription is let go of,
            // and what was held with it.
            let over = with(|s| {
                let over = s.readers.is_empty();
                if over {
                    idle(s);
                }
                over
            });
            if over {
                return Ok(());
            }
            let Some(Ok(update)) = update else {
                break;
            };
            let changed = match (&update.answer, answered) {
                (Some(answer), _) => match node::start(answer) {
                    Ok(start) => {
                        answered = Some(update.block);
                        answer_came(start, update.block)
                    }
                    Err(error) => {
                        // The service would not say what the account has:
                        // there is nothing to follow. Every open query
                        // ends with its reason, and one opened anew asks
                        // again: nothing here asks again by itself.
                        with(|s| {
                            idle(s);
                            s.refused = Some(error.to_string());
                        });
                        announce();
                        return Ok(());
                    }
                },
                (None, Some(from)) => {
                    // The first update after the answer: the events come.
                    let began = with(|s| s.status != Status::Following);
                    if began {
                        begin_following(from);
                    }
                    let events: Vec<NftUi> = update
                        .events
                        .iter()
                        .filter_map(|body| events::decode(body, service))
                        .collect();
                    fold(me, update.block, &events) || began
                }
                (None, None) => false,
            };
            if changed {
                announce();
            }
        }
        // It ended (the node has no place, the connection was lost, the
        // chain went another way): the open queries say so. What is held
        // stays as it is and is not read; but a change of the user's own
        // that the chain applied, and whose event will not come now, is
        // read for, once.
        let (was, owed) = with(|s| {
            s.candidate = None;
            s.through = 0;
            (
                std::mem::replace(&mut s.status, Status::Ended),
                s.unconfirmed.iter().any(|own| own.applied.is_some()),
            )
        });
        if was != Status::Ended {
            announce();
        }
        if owed {
            pcp::spawn(refresh());
        }
    }
}
