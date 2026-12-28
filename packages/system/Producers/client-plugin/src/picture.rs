//! THE PICTURE: what the plugin holds of `producers` in its own memory,
//! for the signed-in account, and how it is kept as the chain has it.
//!
//! IT IS READ ONCE AND THEN FOLLOWED. One subscription to the service's
//! events ([`follow`]): its query is the whole picture
//! (`fill::whole_request`), answered at a block; after it the node sends
//! each block that follows with the service's events in it that the
//! account may read, and each event is folded into what is held
//! ([`Picture::fold`]). Nothing is read because time passed or a block
//! did.
//!
//! WHAT AN EVENT DOES NOT CARRY IS READ, ONCE, WHEN THE EVENT COMES:
//!
//! - a candidate's key. `CandidateSet` carries the key's id (a key may be
//!   larger than an event): where the plugin does not hold the key of
//!   that id for the account, it asks for that one candidate;
//! - a release. `ReleaseNamed` carries its id and its label (a release
//!   does not fit an event): the plugin asks for that one release.
//!
//! Such a read is made BECAUSE of a block and is of that block or a later
//! one. Where it is of a later one, the events between the two are
//! already in what it answered: they are not folded into what was read
//! ([`Picture::covered`]), and until the events have come as far as the
//! read nothing is answered from memory ([`Picture::caught_up`]).
//!
//! WHAT NO EVENT SAYS: THE MOMENT A DECIDED SET TAKES OVER. The service
//! says that a change of the set was decided (`Decided`, `KeyTaken`), and
//! nothing when the node puts it in force. So from the block a set is
//! decided until the plugin has seen that none waits any more, what
//! depends on the producers in force is held as NOT SURE
//! ([`Picture::set_is_sure`]): it is answered from memory only as of the
//! block it was read at, and asked of the service again
//! (`fill::set_request`, [`read_set`]) when somebody asks for it after
//! that. One read for one asking; no timer, and no read for a block that
//! passed with nobody asking.
//!
//! WHAT ENDS THE PICTURE. An event this build does not know, a kind of
//! change it does not know, more candidates than one page of the service
//! (they are not held by halves): nothing is held from then on, and every
//! query is the service's, until the subscription is made again. A read
//! the node refuses ends the subscription, and it is made again at once
//! (the host holds it until the node can be asked).
//!
//! ONE ACCOUNT. The picture is of the account that was signed in when its
//! subscription was made, and answers nobody else.
#![allow(non_snake_case)]

use crate::fill::{self, Set, Whole};
use crate::query::{self, Run};
use crate::views::{
    card_view, Candidate, CardView, ChangeView, Decision, Ended, Limit, Me, Network, Pending,
    ReleaseView, Seat, Settings,
};
use producers_core::{max_producers_bounds, Change, ProducersUi, APPLIED, MAX_RESULTS, NO, YES};
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::{self as pcp, host, kind, Error, Result, Signal};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// The most candidates held: one page of the service, which is what the
/// picture is read with. A chain with more is asked, not held.
pub const MAX_HELD: usize = fill::PAGE as usize;

/// What a read made because of an event is of: one candidate, or one
/// named release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Entity {
    Candidate(u64),
    Release([u8; 32]),
}

/// What the service answered about an [`Entity`], and the block the
/// answer is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    Candidate(Option<Candidate>),
    Release(Option<ReleaseView>),
}

/// What became of a block's events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fold {
    /// Folded; whether anything held changed.
    Kept(bool),
    /// An event the picture cannot follow: it is no picture any more.
    Lost(&'static str),
}

/// What is held, as of a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// Whose it is.
    pub me: AccountNumber,
    /// The block all of it is as of, once the events have caught up.
    pub block: u32,
    /// The block it was read whole at: the events of that block and of
    /// those before it are in it.
    whole_at: u32,

    // ---- what depends on the producers in force ----
    /// The set in force and the one that waits. (A seat's `card` is not
    /// kept here: see `cards`.)
    network: Network,
    /// The open decisions in the order of their numbers; or, for an
    /// account that is no producer in force, the words the service
    /// refused them in.
    pub decisions: std::result::Result<Vec<Decision>, String>,
    /// What the account itself is.
    pub who: Me,
    /// The block those three were read at.
    set_at: u32,
    /// The service said, after that block, that a change of the set was
    /// decided.
    set_decided: bool,

    // ---- what does not ----
    /// The candidates by their accounts' numbers, all of them. (A
    /// candidate's `producer` and `card` are not kept here: the one is
    /// of the set in force, the other is in `cards`.)
    pub candidates: BTreeMap<u64, Candidate>,
    /// What each account says of its node: every card there is (an
    /// account says one only while it is registered).
    pub cards: BTreeMap<u64, CardView>,
    /// How the last decisions ended, the highest number first.
    pub results: Vec<Ended>,
    /// The named releases, in the order of their ids.
    pub releases: Vec<ReleaseView>,
    /// The settings as the service's decisions leave them. (The bounds
    /// of the most producers are of the set in force: made when asked.)
    settings: Settings,

    /// What was read because of an event, with the block the answer is
    /// of, while the events have not come that far.
    ahead: BTreeMap<Entity, u32>,
}

fn seat_without_card(mut seat: Seat) -> Seat {
    seat.card = None;
    seat
}

fn network_without_cards(mut network: Network) -> Network {
    network.producers = network
        .producers
        .into_iter()
        .map(seat_without_card)
        .collect();
    if let Some(pending) = network.pending.as_mut() {
        pending.producers = std::mem::take(&mut pending.producers)
            .into_iter()
            .map(seat_without_card)
            .collect();
    }
    network
}

/// A candidate as it is held: without what is kept elsewhere.
fn row_of(mut candidate: Candidate) -> Candidate {
    candidate.producer = false;
    candidate.card = None;
    candidate
}

impl Picture {
    /// The picture the service's whole answer is, as of `block`. `Err`:
    /// it is not one the plugin holds (more candidates than a page).
    pub fn of(
        me: AccountNumber,
        block: u32,
        whole: Whole,
    ) -> std::result::Result<Picture, &'static str> {
        if whole.candidates.next.is_some() {
            return Err("more candidates than the plugin holds");
        }
        // Every card there is: an account says one only while it is
        // registered, so the candidates' are all of them.
        let mut cards = BTreeMap::new();
        let mut candidates = BTreeMap::new();
        for candidate in whole.candidates.candidates {
            if let Some(card) = candidate.card.clone() {
                cards.insert(candidate.account.value, card);
            }
            candidates.insert(candidate.account.value, row_of(candidate));
        }
        Ok(Picture {
            me,
            block,
            whole_at: block,
            network: network_without_cards(whole.network),
            decisions: whole.decisions,
            who: whole.me,
            set_at: block,
            set_decided: false,
            candidates,
            cards,
            results: whole.results,
            releases: whole.releases,
            settings: whole.settings,
            ahead: BTreeMap::new(),
        })
    }

    /// Whether what depends on the producers in force is as the chain
    /// has it at `self.block`. It is while no set waits. While one does,
    /// only as of the block it was read at: the next block may be the
    /// one the set took over in, and nothing says so.
    pub fn set_is_sure(&self) -> bool {
        !self.set_decided && (self.network.pending.is_none() || self.set_at == self.block)
    }

    /// Whether the events have come as far as every read that was made
    /// since the picture was read whole: until then the parts are of
    /// different blocks, and nothing is answered.
    pub fn caught_up(&self) -> bool {
        self.set_at <= self.block && self.ahead.values().all(|at| *at <= self.block)
    }

    /// Whether an event of `block` about `entity` is already in what was
    /// read of it.
    fn covered(&self, entity: Entity, block: u32) -> bool {
        self.ahead.get(&entity).is_some_and(|at| block <= *at)
    }

    fn seats(&self, seats: &[Seat]) -> Vec<Seat> {
        seats
            .iter()
            .map(|seat| Seat {
                card: self.cards.get(&seat.account.value).cloned(),
                ..seat.clone()
            })
            .collect()
    }

    fn in_force(&self, account: AccountNumber) -> bool {
        self.network
            .producers
            .iter()
            .any(|seat| seat.account == account)
    }

    /// `network`, as the query service answers it.
    pub fn network_view(&self) -> Network {
        Network {
            bft: self.network.bft,
            needed: self.network.needed,
            maxProducers: self.network.maxProducers,
            producers: self.seats(&self.network.producers),
            pending: self.network.pending.as_ref().map(|pending| Pending {
                sinceBlock: pending.sinceBlock,
                bft: pending.bft,
                producers: self.seats(&pending.producers),
            }),
        }
    }

    /// A candidate, as the query service answers it.
    pub fn candidate_view(&self, row: &Candidate) -> Candidate {
        Candidate {
            producer: self.in_force(row.account),
            card: self.cards.get(&row.account.value).cloned(),
            ..row.clone()
        }
    }

    /// `settings`, as the query service answers it.
    pub fn settings_view(&self) -> Settings {
        let (least, most) = max_producers_bounds(self.network.producers.len());
        Settings {
            maxProducers: Limit {
                value: self.network.maxProducers,
                least,
                most,
            },
            ..self.settings.clone()
        }
    }

    /// Takes what depends on the producers in force as the service
    /// answered it at `block`. Whether anything held changed.
    fn take_set(&mut self, set: Set, block: u32) -> bool {
        let network = network_without_cards(set.network);
        let changed = self.network != network
            || self.decisions != set.decisions
            || self.who != set.me
            || self.set_decided;
        self.network = network;
        self.decisions = set.decisions;
        self.who = set.me;
        self.set_at = block;
        self.set_decided = false;
        changed
    }

    /// What the events of `block` say changed that they do not carry and
    /// the picture does not hold: each is read before the block is
    /// folded.
    pub fn wants(&self, block: u32, events: &[Vec<u8>]) -> Vec<Entity> {
        let mut wants = Vec::new();
        if block <= self.whole_at {
            return wants;
        }
        let mut gone = BTreeSet::new();
        for body in events {
            let entity = match event(body) {
                Some(ProducersUi::CandidateGone { account }) => {
                    gone.insert(account.value);
                    continue;
                }
                Some(ProducersUi::CandidateSet { account, keyId, .. }) => {
                    let held = self.candidates.get(&account.value);
                    if !gone.contains(&account.value)
                        && held.is_some_and(|held| held.keyId == keyId)
                    {
                        continue;
                    }
                    Entity::Candidate(account.value)
                }
                Some(ProducersUi::ReleaseNamed { id, .. }) => Entity::Release(id),
                _ => continue,
            };
            if !self.covered(entity, block) && !wants.contains(&entity) {
                wants.push(entity);
            }
        }
        wants
    }

    /// Folds the events of `block` in, with what was read because of
    /// them (`read`: each answer and the block it is of).
    pub fn fold(&mut self, block: u32, events: &[Vec<u8>], read: Vec<(Entity, Read, u32)>) -> Fold {
        if block <= self.whole_at {
            return Fold::Kept(false);
        }
        let mut changed = false;
        // What was read is taken first: it is of this block or a later
        // one, and the events about it up to that block are in it.
        for (entity, read, at) in read {
            changed = true;
            self.ahead.insert(entity, at.max(block));
            match (entity, read) {
                (Entity::Candidate(account), Read::Candidate(candidate)) => {
                    self.cards.remove(&account);
                    self.candidates.remove(&account);
                    if let Some(candidate) = candidate {
                        if let Some(card) = candidate.card.clone() {
                            self.cards.insert(account, card);
                        }
                        self.candidates.insert(account, row_of(candidate));
                    }
                }
                (Entity::Release(id), Read::Release(release)) => {
                    self.releases.retain(|named| named.id != id);
                    if let Some(release) = release {
                        let at = self.releases.partition_point(|named| named.id < release.id);
                        self.releases.insert(at, release);
                    }
                }
                _ => return Fold::Lost("a read was answered as another"),
            }
        }
        // (What depends on the set in force was read at `set_at`: an
        // event of that block or an earlier one is in it.)
        let of_set = block > self.set_at;
        for body in events {
            let Some(event) = event(body) else {
                return Fold::Lost("an event this plugin does not know");
            };
            match event {
                ProducersUi::CandidateSet {
                    account,
                    endpoint,
                    keyVerifier,
                    keyId,
                    proven,
                    finality,
                } => {
                    if of_set && account == self.me {
                        changed |= !std::mem::replace(&mut self.who.candidate, true);
                    }
                    if self.covered(Entity::Candidate(account.value), block) {
                        continue;
                    }
                    // (A key the picture does not hold was read: this is
                    // the same key, under the registration as it is now.)
                    let Some(held) = self.candidates.get_mut(&account.value) else {
                        return Fold::Lost("a candidate's key was not read");
                    };
                    if held.keyId != keyId {
                        return Fold::Lost("a candidate's key was not read");
                    }
                    held.endpoint = endpoint.0;
                    held.keyVerifier = keyVerifier.to_vec();
                    held.proven = proven;
                    held.finality = finality;
                    changed = true;
                }
                ProducersUi::CandidateGone { account } => {
                    if of_set && account == self.me {
                        changed |= std::mem::replace(&mut self.who.candidate, false);
                        // (the service erases, with the registration, the
                        // time its account last took a key of its own)
                        changed |= self.who.ownKeyNotBefore.take().is_some();
                    }
                    if !self.covered(Entity::Candidate(account.value), block) {
                        changed |= self.candidates.remove(&account.value).is_some();
                    }
                }
                ProducersUi::Proposed {
                    id,
                    kind,
                    change,
                    proposer,
                    proposed,
                    expires,
                } => {
                    let Ok(change) = change.decode() else {
                        return Fold::Lost("a kind of change this plugin does not know");
                    };
                    let needed = self.network.needed;
                    if let (true, Ok(open)) = (of_set, self.decisions.as_mut()) {
                        let at = open.partition_point(|open| open.id < id);
                        if open.get(at).is_none_or(|open| open.id != id) {
                            open.insert(
                                at,
                                Decision {
                                    id,
                                    kind: kind.into(),
                                    change: change.into(),
                                    proposer,
                                    proposed,
                                    expires,
                                    // (Opened with its proposer's yes.)
                                    yes: vec![proposer],
                                    no: Vec::new(),
                                    needed,
                                },
                            );
                            changed = true;
                        }
                    }
                }
                ProducersUi::Voted { id, voter, vote } => {
                    if let (true, Ok(open)) = (of_set, self.decisions.as_mut()) {
                        if let Some(open) = open.iter_mut().find(|open| open.id == id) {
                            open.yes.retain(|account| *account != voter);
                            open.no.retain(|account| *account != voter);
                            // (Each list in the order of the accounts'
                            // numbers, as the service keeps them.)
                            let list = match vote {
                                YES => Some(&mut open.yes),
                                NO => Some(&mut open.no),
                                _ => None,
                            };
                            if let Some(list) = list {
                                let at =
                                    list.partition_point(|account| account.value < voter.value);
                                list.insert(at, voter);
                            }
                            changed = true;
                        }
                    }
                }
                ProducersUi::Decided {
                    id,
                    kind,
                    change,
                    outcome,
                    yes,
                    no,
                    block: ended,
                    at,
                } => {
                    let Ok(change) = change.decode() else {
                        return Fold::Lost("a kind of change this plugin does not know");
                    };
                    if let (true, Ok(open)) = (of_set, self.decisions.as_mut()) {
                        open.retain(|open| open.id != id);
                    }
                    if outcome == APPLIED {
                        self.made(&change, of_set);
                    }
                    // The results: the highest number first, and as many
                    // as the service keeps.
                    self.results.retain(|result| result.id != id);
                    let place = self.results.partition_point(|result| result.id > id);
                    self.results.insert(
                        place,
                        Ended {
                            id,
                            kind: kind.into(),
                            change: change.into(),
                            outcome: outcome.into(),
                            yes: yes.into(),
                            no: no.into(),
                            block: ended,
                            at,
                        },
                    );
                    self.results.truncate(MAX_RESULTS);
                    changed = true;
                }
                ProducersUi::KeyTaken { .. } => {
                    // The set with that key in its seat waits from now.
                    if of_set {
                        changed |= !std::mem::replace(&mut self.set_decided, true);
                    }
                }
                ProducersUi::CardSet { account, card } => {
                    if !self.covered(Entity::Candidate(account.value), block) {
                        self.cards.insert(account.value, card_view(card));
                        changed = true;
                    }
                }
                ProducersUi::CardGone { account } => {
                    if !self.covered(Entity::Candidate(account.value), block) {
                        changed |= self.cards.remove(&account.value).is_some();
                    }
                }
                ProducersUi::ReleaseNamed { id, .. } => {
                    // (Read, whole: see `wants`.)
                    if !self.covered(Entity::Release(id), block) {
                        return Fold::Lost("a named release was not read");
                    }
                }
                ProducersUi::ReleaseGone { id } => {
                    if !self.covered(Entity::Release(id), block) {
                        let before = self.releases.len();
                        self.releases.retain(|named| named.id != id);
                        changed |= self.releases.len() != before;
                    }
                }
                ProducersUi::ReleaseHeld { id } => {
                    if !self.covered(Entity::Release(id), block) {
                        if let Some(named) = self.releases.iter_mut().find(|named| named.id == id) {
                            // A decision for it is open: it has no time
                            // at which it is past.
                            changed |= named.until.take().is_some();
                        }
                    }
                }
            }
        }
        if self.candidates.len() > MAX_HELD {
            return Fold::Lost("more candidates than the plugin holds");
        }
        if block > self.block {
            self.block = block;
            // (The events have come as far as what was read ahead.)
            self.ahead.retain(|_, at| *at > block);
        }
        Fold::Kept(changed)
    }

    /// A change the producers decided was made: what of it the picture
    /// holds.
    fn made(&mut self, change: &Change, of_set: bool) {
        match change {
            // A change of the set: it waits from this block, and nothing
            // will say when it is in force.
            Change::Admit(_) | Change::Remove(_) | Change::Set { .. } => {
                if of_set {
                    self.set_decided = true;
                }
            }
            Change::MaxProducers(most) => {
                if of_set {
                    self.network.maxProducers = (*most).into();
                }
            }
            Change::MaxBlockSize(bytes) => self.settings.maxBlockSize.value = *bytes,
            Change::MaxCallDepth(depth) => self.settings.maxCallDepth.value = *depth,
            Change::MaxServices(services) => self.settings.maxServices.value = *services,
            Change::MaxUiEvents(events) => self.settings.maxUiEvents.value = *events,
            // (Nothing of these is held: the time between snapshots is
            // Transact's record; an upgrade, a going back and a frozen
            // account are asked of the service.)
            Change::SnapshotInterval(_)
            | Change::Upgrade { .. }
            | Change::GoBack(_)
            | Change::Freeze(_)
            | Change::Unfreeze(_) => {}
        }
    }
}

/// The service's event in what a subscriber is sent (a packed body: the
/// emitting service, which of its events, the data), read by the
/// service's own declaration. `None`: none this build knows.
pub fn event(body: &[u8]) -> Option<ProducersUi> {
    let (emitter, index, data) = event_wire::unpack_body(body)?;
    if emitter != service() {
        return None;
    }
    ProducersUi::decode(1u64.checked_shl(index.into())?, data)
}

// ------------------------------------------------------------ the state

/// How the picture is followed.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Status {
    /// No subscription was made yet, or the last ended having said
    /// nothing.
    Idle,
    /// A subscription is made and its query is not answered yet.
    Asked,
    /// The node sends the service's events.
    Following,
    /// Nothing is held: why. The subscription, if there is one, is let
    /// run to its end.
    NotHeld(String),
}

struct State {
    status: Status,
    /// The task that follows is running.
    running: bool,
    picture: Option<Rc<Picture>>,
    /// What is held changed, or how it is followed did.
    changed: Signal,
    /// The subscription said something: whoever waits for its first word.
    heard: Signal,
    /// What depends on the set in force is being read: by one asker at a
    /// time; the others wait for it.
    reading_set: bool,
    set_read: Signal,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::new());
}

impl State {
    fn new() -> State {
        State {
            status: Status::Idle,
            running: false,
            picture: None,
            changed: Signal::new(),
            heard: Signal::new(),
            reading_set: false,
            set_read: Signal::new(),
        }
    }

    /// The picture of `user`, if one is held and followed.
    fn of(&self, user: u64) -> Option<&Rc<Picture>> {
        self.picture
            .as_ref()
            .filter(|held| self.status == Status::Following && user != 0 && held.me.value == user)
    }

    fn of_mut(&mut self, user: u64) -> Option<&mut Picture> {
        let following = self.status == Status::Following;
        self.picture
            .as_mut()
            .filter(|held| following && user != 0 && held.me.value == user)
            .map(Rc::make_mut)
    }
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// The state as a newly loaded module has it: what a RELOAD of the plugin
/// does to it. For a test that starts the plugin more than once in one
/// program.
#[doc(hidden)]
pub fn as_new() {
    client_picture::as_new();
    query::as_new();
    with(|s| *s = State::new());
}

/// What a live query waits on: whenever what is held changed, or how it
/// is followed did.
pub fn changed() -> Signal {
    with(|s| s.changed.clone())
}

fn announce() {
    with(|s| s.changed.clone()).notify_all();
}

/// Whether the node sends this plugin the service's events.
pub fn followed() -> bool {
    with(|s| s.status == Status::Following)
}

/// The signed-in account's number; 0 for nobody.
fn me() -> u64 {
    AccountNumber::from_exact(&host::user()).map_or(0, |account| account.value)
}

fn service() -> u64 {
    AccountNumber::from_exact(&host::service()).map_or(0, |account| account.value)
}

// ---------------------------------------------------------- following

/// The service's events are followed from now on, if they are not: by
/// the host's sign-in, and by whoever asks a query.
pub fn start() {
    // (Nobody is signed in: there is no account to follow as.)
    if me() == 0 {
        return;
    }
    let start = with(|s| {
        if s.running {
            return false;
        }
        s.running = true;
        s.status = Status::Asked;
        true
    });
    if start {
        pcp::spawn(follow());
    }
}

/// One read made because of an event of `block`: what the service says
/// of `entity`, and the block its answer is of.
async fn ask(entity: Entity, block: u32) -> Result<(Entity, Read, u32)> {
    let request = match entity {
        Entity::Candidate(account) => fill::candidate_request(AccountNumber::new(account)),
        Entity::Release(id) => fill::release_request(id),
    };
    let got = host::proxy()
        .read_at(host::Query::pql(request), block)
        .await?;
    // (Of which block the answer is, is what places it among the events.)
    let at = got
        .block
        .ok_or_else(|| Error::new("the node did not say which block its answer is of"))?
        .number;
    let read = match entity {
        Entity::Candidate(_) => Read::Candidate(fill::read_candidate(&got.body)?),
        Entity::Release(_) => Read::Release(fill::read_release(&got.body)?),
    };
    Ok((entity, read, at))
}

/// One block of the subscription, after its answer. `Err`: a read the
/// block needed could not be made.
async fn step(user: u64, update: &host::Update) -> Result<()> {
    let wants = with(|s| {
        s.of(user)
            .map(|held| held.wants(update.block, &update.events))
            .unwrap_or_default()
    });
    let mut read = Vec::new();
    for entity in wants {
        read.push(ask(entity, update.block).await?);
    }
    let changed = with(|s| {
        let Some(held) = s.of_mut(user) else {
            return false;
        };
        match held.fold(update.block, &update.events, read) {
            Fold::Kept(changed) => changed,
            Fold::Lost(why) => {
                s.picture = None;
                s.status = Status::NotHeld(why.to_string());
                true
            }
        }
    });
    if changed {
        announce();
    }
    Ok(())
}

/// The subscription's answer: the picture, whole, as of `block`.
fn answered(user: u64, answer: &[u8], block: u32) {
    let read = fill::read_whole(answer).and_then(|whole| {
        Picture::of(AccountNumber::new(user), block, whole).map_err(str::to_string)
    });
    with(|s| match read {
        Ok(picture) => {
            s.picture = Some(Rc::new(picture));
            s.status = Status::Following;
        }
        Err(why) => {
            pcp::log(&format!("the producers are not held: {why}"));
            s.picture = None;
            s.status = Status::NotHeld(why);
        }
    });
}

/// One subscription, and when it ends the next, at once: THE HOST holds a
/// subscription until the node can be asked. Nothing here pauses, and
/// nothing here reads because time passed. A subscription that ended
/// without having said anything is not made again until [`start`].
async fn follow() -> Result<()> {
    loop {
        let user = me();
        let mut said = false;
        if user != 0 {
            let mut updates = host::subscribe_pql(fill::whole_request());
            loop {
                let update = match updates.next().await {
                    Some(Ok(update)) => update,
                    Some(Err(error)) => {
                        if error.kind() != kind::LOST {
                            pcp::log(&format!("the producers are not followed: {error}"));
                        }
                        break;
                    }
                    None => break,
                };
                said = true;
                // (Another account signed in: the picture is not theirs.)
                if me() != user {
                    break;
                }
                match &update.answer {
                    Some(answer) => {
                        answered(user, answer, update.block);
                        with(|s| s.heard.clone()).notify_all();
                        announce();
                    }
                    None => {
                        if let Err(error) = step(user, &update).await {
                            pcp::log(&format!("the producers could not be read: {error}"));
                            break;
                        }
                    }
                }
            }
        }
        // It ended (the connection was lost, the node has no place, a
        // read failed, nobody is signed in): what was held is behind
        // from now on, and is not answered from. Until the next
        // subscription is answered every query is the service's.
        let was = with(|s| {
            s.picture = None;
            s.running = said;
            let now = match said {
                true => Status::NotHeld("the subscription ended".to_string()),
                false => Status::Idle,
            };
            std::mem::replace(&mut s.status, now)
        });
        with(|s| s.heard.clone()).notify_all();
        if was == Status::Following {
            announce();
        }
        if !said {
            return Ok(());
        }
    }
}

/// Returns once the subscription's query was answered, or will not be.
async fn first_word() {
    loop {
        let waiting = with(|s| (s.status == Status::Asked).then(|| s.heard.wait()));
        match waiting {
            Some(waiting) => waiting.await,
            None => return,
        }
    }
}

// ------------------------------------------------------------ answering

/// An answer to a query, and the block it is as of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    pub answer: Vec<u8>,
    pub block: u32,
}

/// The mark that what depends on the set is being read, for as long as
/// this is held. Dropped (the read came, or whoever made it was let go of
/// where it waited for the node: a live query withdrawn), the mark is
/// off and whoever waited for the read goes on.
struct ReadingSet;

impl Drop for ReadingSet {
    fn drop(&mut self) {
        // (`try_with`: a task dropped when the thread itself ends.)
        let waiting = STATE.try_with(|s| {
            let mut s = s.borrow_mut();
            s.reading_set = false;
            s.set_read.clone()
        });
        if let Ok(waiting) = waiting {
            waiting.notify_all();
        }
    }
}

/// What depends on the producers in force, asked of the service again:
/// by whoever was asked for it while it is not sure. One read at a time;
/// whoever comes while it is made waits for it.
async fn read_set(user: u64) {
    let waiting = with(|s| s.reading_set.then(|| s.set_read.wait()));
    if let Some(waiting) = waiting {
        return waiting.await;
    }
    let Some(from) = with(|s| {
        let from = s.of(user).map(|held| held.block)?;
        s.reading_set = true;
        Some(from)
    }) else {
        return;
    };
    let reading = ReadingSet;
    let got = host::proxy()
        .read_at(host::Query::pql(fill::set_request()), from)
        .await;
    let changed = with(|s| {
        let (Ok(got), Some(held)) = (got, s.of_mut(user)) else {
            return false;
        };
        let (Ok(set), Some(at)) = (fill::read_set(&got.body), got.block) else {
            return false;
        };
        // (An answer of before the block the picture is at says nothing
        // of the events since: it is not taken.)
        if at.number < held.block {
            return false;
        }
        // (Where it is of a later block than the events have come to,
        // nothing is answered from memory until they have: `caught_up`.)
        held.take_set(set, at.number)
    });
    // (The mark off, and whoever waited for this read goes on.)
    drop(reading);
    if changed {
        announce();
    }
}

/// THE ANSWER TO A COMPILED QUERY (`query`: a pql request, as it would be
/// posted to the service's `/pql`): from the picture where it holds all
/// the query selects, and the service's otherwise. `own_view`: the
/// Producers app's own view asks; anybody else is refused a query that
/// selects a field answered by who asks.
pub async fn answer(query: &[u8], own_view: bool) -> Result<Answered> {
    let user = me();
    if user != 0 {
        start();
        first_word().await;
    }
    let mut asked_set = false;
    loop {
        let held = with(|s| s.of(user).filter(|held| held.caught_up()).cloned());
        let block = held.as_ref().map_or(0, |held| held.block);
        match query::run(held, query, own_view) {
            Run::Refused => return Err(Error::new(crate::api::live::OWN_VIEW)),
            Run::Answered(answer) => return Ok(Answered { answer, block }),
            // What depends on the set in force is not sure: asked again,
            // once, and the query is run again.
            Run::Missed { set_not_sure: true } if !asked_set => {
                asked_set = true;
                read_set(user).await;
            }
            Run::Missed { .. } => break,
        }
    }
    // THE WHOLE QUERY, to the service: its answer is the caller's.
    let got = host::proxy().read(host::Query::pql(query.to_vec())).await?;
    Ok(Answered {
        answer: got.body,
        block: got.block.map_or(0, |block| block.number),
    })
}

/// The picture of the signed-in account, if one is held and followed: for
/// a test that reads what is held.
#[doc(hidden)]
pub fn held() -> Option<Rc<Picture>> {
    let user = me();
    with(|s| s.of(user).cloned())
}

/// What a change is as it is answered: for a test that says one.
#[doc(hidden)]
pub fn change_view(change: Change) -> ChangeView {
    change.into()
}
