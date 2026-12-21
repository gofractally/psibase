//! WHAT THE PLUGIN HOLDS of Favor for the signed-in account, and how what
//! the chain says is put into it: plain state and plain functions, with no
//! host in them. [`crate::picture`] keeps one of these for the instance,
//! reads the node into it and follows the service's events with it; the
//! service's chain tests compile this file too, and hold what it makes of
//! the service's real events to what the query service answers.
//!
//! An account is held by its NUMBER, a unit by its code, an amount as a
//! whole number, a request by its 32 bytes.

use crate::api;
use favor_core::entry::{Kind, NO_SUCH_KIND};
use favor_core::ui::FavorUi;
use psibase::AccountNumber;
use std::collections::{BTreeMap, BTreeSet};

/// The parts of the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Ties,
    Settings,
    Requests,
    History,
}

pub const PARTS: [Part; 4] = [Part::Ties, Part::Settings, Part::Requests, Part::History];

/// What a run of a query selected: the parts, how many history entries
/// (the newest), and the single ties it asked for that are not among the
/// ties held while there are more than are held ([`Single`]): each by its
/// key, with the peer's name as the query gave it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reads {
    pub parts: BTreeSet<Part>,
    pub history: usize,
    pub singles: BTreeMap<TieKey, String>,
}

impl Reads {
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.singles.is_empty()
    }
}

/// Where a part is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Meta {
    /// It was read: what is held of it is the account's.
    pub held: bool,
    /// The block the last read of it was of.
    pub read_at: u32,
    /// The latest block it is as of: the read's, or a later event's.
    pub block: u32,
    /// The first block whose events are not in what the read brought.
    pub events_from: u32,
    /// It may have missed a change: it is read before it is answered from.
    pub stale: bool,
    /// The block of the latest event about it that was folded or dropped
    /// since it was last read (0: none).
    pub heard: u32,
}

/// A tie as it is held: the account's own side, the other's, and how it
/// stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tie {
    pub you_extend: u64,
    pub they_extend: u64,
    pub your_fee_ppm: u32,
    pub their_fee_ppm: u32,
    pub your_forwarding: bool,
    pub their_forwarding: bool,
    /// How far it stands in the account's favor (negative: in the other's).
    pub standing: i64,
    /// The first block whose events are not yet in this: the block after
    /// the one it was read at, or the block of the last event put into it
    /// (more of that block may follow).
    pub events_from: u32,
}

/// How many single ties are held beyond the ties held ([`Single`]).
pub const MAX_SINGLES: usize = 64;

/// ONE TIE THAT WAS ASKED FOR BY ITSELF: the account has more ties than
/// are held ([`State::ties_more`]), and this one is not among those. The
/// node was asked for it by its key, once, and it is kept as the others
/// are, by the service's events: an `Extended` for its key replaces it,
/// what moves over it is added to it. At most [`MAX_SINGLES`] are held;
/// the one asked about least recently is let go of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Single {
    /// The tie. None: THE NODE SAID THERE IS NO SUCH TIE, which is held
    /// too (the node is not asked again each time the query is answered)
    /// until an event for the key says otherwise.
    pub tie: Option<Tie>,
    /// Of a tie that is none: the first block whose events are not in the
    /// node's word that there is none. (A tie that is there says its own,
    /// [`Tie::events_from`].)
    pub none_from: u32,
    /// The latest block it is as of: the read's, or a later event's.
    pub block: u32,
    /// It may have missed a change: the node is asked for it again before
    /// it is next answered from.
    pub stale: bool,
    /// When it was last asked about, in the order of [`State::next`].
    pub asked: u64,
}

impl Single {
    /// The first block whose events are not in it.
    pub fn events_from(&self) -> u32 {
        self.tie.map_or(self.none_from, |tie| tie.events_from)
    }
}

/// A request as it is held: one the chain lists (it can be used, or it
/// ran out). One that was used or withdrawn is not held: the chain
/// deletes its row, and its event takes it out of here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Request {
    pub unit: u16,
    pub amount: u64,
    pub expires_at: u32,
    pub from: Option<AccountNumber>,
}

/// A history entry as it is held: what its receipt holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The entry's number: the account's own, counted up from 1 in the
    /// order its entries were made. Another account's entry of the same
    /// favor has another number.
    pub id: u64,
    pub kind: Kind,
    pub unit: u16,
    /// Who it reached the account from, and who it went on to.
    pub incoming: Option<AccountNumber>,
    pub outgoing: Option<AccountNumber>,
    /// What reached the account, and what went on from it. Of a favor
    /// shown to the account (it recorded it, or is an invite's newcomer):
    /// the favor's size, and what was put on its side.
    pub received: u64,
    pub sent: u64,
    pub memo: String,
    pub time: u32,
}

/// A request's name.
pub type Name = [u8; 32];

/// A tie's key: the unit's code and the other account's number, which is
/// the order the query service lists ties in.
pub type TieKey = (u16, u64);

/// What the person did here whose effect is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The good will extended to `peer`, with what is kept and whether
    /// favors are passed on.
    Extend {
        peer: AccountNumber,
        unit: u16,
        amount: u64,
        fee_ppm: u32,
        forwarding: bool,
    },
    Receiving {
        request_only: bool,
    },
    Ask {
        name: Name,
        unit: u16,
        amount: u64,
        expires_at: u32,
        from: Option<AccountNumber>,
    },
    Withdraw {
        name: Name,
    },
    /// `peer` returned `amount` of the favors the account has shown it.
    Return {
        peer: AccountNumber,
        unit: u16,
        amount: u64,
    },
}

impl Change {
    /// The parts it shows in.
    pub fn parts(&self) -> &'static [Part] {
        match self {
            Change::Extend { .. } => &[Part::Ties],
            Change::Receiving { .. } => &[Part::Settings],
            Change::Ask { .. } | Change::Withdraw { .. } => &[Part::Requests],
            Change::Return { .. } => &[Part::Ties, Part::History],
        }
    }

    /// Whether `event` is the chain's word of this change of `user`'s.
    fn is(&self, user: AccountNumber, event: &FavorUi) -> bool {
        match (self, event) {
            (
                Change::Extend {
                    peer,
                    unit,
                    amount,
                    fee_ppm,
                    forwarding,
                },
                FavorUi::Extended {
                    by,
                    to,
                    unit: said,
                    by_limit,
                    by_fee_ppm,
                    by_forwarding,
                    ..
                },
            ) => {
                (*by, *to, said.0, *by_limit, *by_fee_ppm, *by_forwarding)
                    == (user, *peer, *unit, *amount, *fee_ppm, *forwarding)
            }
            (
                Change::Receiving { request_only },
                FavorUi::Receiving {
                    account,
                    request_only: said,
                },
            ) => *account == user && said == request_only,
            (
                Change::Ask { name, .. },
                FavorUi::Asked {
                    account, request, ..
                },
            ) => *account == user && request == name,
            (Change::Withdraw { name }, FavorUi::Withdrawn { account, request }) => {
                *account == user && request == name
            }
            (
                Change::Return { peer, unit, amount },
                FavorUi::Returned {
                    account,
                    unit: said,
                    by,
                    to,
                    amount: moved,
                    ..
                },
            ) => (*account, *to, *by, said.0, *moved) == (user, user, *peer, *unit, *amount),
            _ => false,
        }
    }
}

/// A change of the person's own that the picture has not yet from the chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub id: u64,
    pub change: Change,
    /// The block the chain applied it in, once the chain said so.
    pub applied_in: Option<u32>,
}

/// Where the one subscription to the service's events is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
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

/// Why the service's events are not followed: the failure a subscription
/// ended with, as the host said it (its kind and its words).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ended {
    /// The failure's kind; empty where no failure was said.
    pub kind: String,
    pub text: String,
}

#[derive(Default)]
pub struct State {
    /// Whose picture this is.
    pub user: Option<AccountNumber>,
    /// Counted up when the user changes: an answer asked for before is
    /// somebody else's.
    pub epoch: u64,
    pub ties: BTreeMap<TieKey, Tie>,
    pub ties_more: bool,
    /// The ties asked for by themselves, beyond those held. Never one
    /// that is among `ties`.
    pub singles: BTreeMap<TieKey, Single>,
    /// The single ties the node is being asked for now, each with the
    /// block of the latest event about its key that was heard meanwhile
    /// (0: none; the greatest there is: asked again whatever comes).
    pub asking: BTreeMap<TieKey, u32>,
    pub request_only: bool,
    pub ready: bool,
    pub requests: BTreeMap<Name, Request>,
    pub requests_more: bool,
    /// THE CHAIN'S OWN TIME the requests are as of: that of the answer
    /// they were last read from (seconds since 1970; 0: never read). The
    /// chain's time now is this or later. No event says the time, so it
    /// is not moved on by one; and no clock of the device is asked.
    pub requests_time: u32,
    /// The newest first.
    pub history: Vec<Entry>,
    pub history_more: bool,
    /// The service's cursor of the oldest entry held: older ones are
    /// asked for before it.
    pub history_before: String,
    pub meta: [Meta; 4],
    /// What hashed accounts are called, as the node or the host said it.
    pub names: BTreeMap<u64, String>,
    /// In the order they were made.
    pub pending: Vec<Pending>,
    /// The open live queries.
    pub readers: BTreeSet<u64>,
    /// The parts being read whole now.
    pub reading: BTreeSet<Part>,
    /// The parts that were marked as to be read while they were being
    /// read ([`State::mark`]): what that read brings is read once more.
    pub missed: BTreeSet<Part>,
    /// Older history is being read now.
    pub deepening: bool,
    /// The events about a part that is being read, in the order heard.
    pub waiting: Vec<(Part, u32, FavorUi)>,
    pub status: Status,
    /// Why the events are not followed now: what the subscription that
    /// ended last ended with. None while they are followed, and while
    /// there has been no subscription.
    pub ended: Option<Ended>,
    /// While following: the block of the subscription's answer.
    pub follow_from: u32,
    pub next: u64,
}

/// The account of a name, by its number.
pub fn account(name: &str) -> Option<AccountNumber> {
    AccountNumber::from_exact(name)
        .ok()
        .filter(|account| account.value != 0)
}

pub(crate) fn amount(steps: u64) -> i64 {
    i64::try_from(steps).unwrap_or(i64::MAX)
}

pub(crate) fn seconds(time: i64) -> u32 {
    time.clamp(0, i64::from(u32::MAX)) as u32
}

/// What a read of a part brought, with the block each row is as of.
pub enum Brought {
    Ties {
        rows: Vec<(TieKey, Tie)>,
        more: bool,
    },
    Settings {
        request_only: bool,
        ready: bool,
    },
    Requests {
        rows: Vec<(Name, Request)>,
        more: bool,
        /// The chain's own time at the block the first page was read at.
        time: u32,
    },
    History {
        rows: Vec<Entry>,
        more: bool,
        before: String,
    },
}

/// The account `text` names, which a row of an answer gives as `what`:
/// noted with its spelling where its number is a hash of it. Text that is
/// no account's name is not left out of the list it came in, and is not
/// taken for nobody: it is the failure of the read that brought the row,
/// in words that say what could not be read.
pub(crate) fn named(
    names: &mut Vec<(u64, String)>,
    text: &str,
    what: &str,
) -> Result<AccountNumber, String> {
    let account = account(text).ok_or_else(|| format!("{what} {text:?} is no account's name"))?;
    if account.is_hashed() {
        names.push((account.value, text.to_string()));
    }
    Ok(account)
}

/// The same, of a member that may name nobody: it is empty then.
pub(crate) fn named_if_any(
    names: &mut Vec<(u64, String)>,
    text: &str,
    what: &str,
) -> Result<Option<AccountNumber>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    named(names, text, what).map(Some)
}

/// A tie of an answer of `block`, as it is held. One whose peer is no
/// account's name is the failure of the read that brought it.
pub(crate) fn tie_held(
    row: &api::Tie,
    block: u32,
    names: &mut Vec<(u64, String)>,
) -> Result<(TieKey, Tie), String> {
    let peer = named(names, &row.peer, "a tie's peer")?;
    Ok((
        (row.unit, peer.value),
        Tie {
            you_extend: row.you_extend,
            they_extend: row.they_extend,
            your_fee_ppm: row.your_fee_ppm,
            their_fee_ppm: row.their_fee_ppm,
            your_forwarding: row.your_forwarding,
            their_forwarding: row.their_forwarding,
            // (Of the two at most one is not zero.)
            standing: amount(row.shown_by_you) - amount(row.shown_to_you),
            events_from: block + 1,
        },
    ))
}

/// A request of an answer, as it is held. One that is for nobody in
/// particular names nobody; one whose `from` is there and is no account's
/// name is the failure of the read that brought it.
pub(crate) fn request_held(
    row: &api::Request,
    names: &mut Vec<(u64, String)>,
) -> Result<(Name, Request), String> {
    Ok((
        row.hash,
        Request {
            unit: row.unit,
            amount: row.amount,
            expires_at: row.expires_at,
            from: named_if_any(names, &row.from, "a request's from")?,
        },
    ))
}

/// An entry of an answer, as it is held. One whose kind is none of the
/// seven is no entry of Favor's: it is not held as some other kind, and
/// it is not left out of the list it came in. It is the failure
/// ([`NO_SUCH_KIND`]) of the read that brought it. So is one whose `from`
/// or `to` is there and is no account's name.
pub(crate) fn entry_held(
    row: &api::Entry,
    names: &mut Vec<(u64, String)>,
) -> Result<Entry, String> {
    Ok(Entry {
        id: row.id,
        kind: Kind::of_number(row.kind).ok_or_else(|| NO_SUCH_KIND.to_string())?,
        unit: row.unit,
        incoming: named_if_any(names, &row.from, "an entry's from")?,
        outgoing: named_if_any(names, &row.to, "an entry's to")?,
        received: row.received,
        sent: row.sent,
        memo: row.memo.clone(),
        time: row.time,
    })
}

impl State {
    /// `part` may have missed a change: it is read before it is next
    /// answered from. Marked while it is being read, what that read brings
    /// may be from before the change: it is taken, and read once more.
    pub fn mark(&mut self, part: Part) {
        self.meta[part as usize].stale = true;
        if self.reading.contains(&part) {
            self.missed.insert(part);
        }
        if part == Part::Ties {
            self.singles_stale();
        }
    }

    /// The single ties may have missed a change, as the ties may have:
    /// each is asked for again before it is next answered from, and one
    /// the node is being asked for now is asked for once more.
    pub fn singles_stale(&mut self) {
        for single in self.singles.values_mut() {
            single.stale = true;
        }
        for heard in self.asking.values_mut() {
            *heard = u32::MAX;
        }
    }

    /// Whether the node is to be asked for the tie `key` by itself: the
    /// ties are held, there are more than are held, this one is not among
    /// them, and it is not held as a single tie (or that one is stale).
    pub fn single_needed(&self, key: TieKey) -> bool {
        !self.needs_whole(Part::Ties)
            && self.ties_more
            && !self.ties.contains_key(&key)
            && self.singles.get(&key).is_none_or(|single| single.stale)
    }

    /// The single tie `key` as it is held, and noted as asked about now.
    /// None: it is not held. Some(None): the node said there is none.
    pub fn single(&mut self, key: TieKey) -> Option<Option<Tie>> {
        self.next += 1;
        let asked = self.next;
        self.singles.get_mut(&key).map(|single| {
            single.asked = asked;
            single.tie
        })
    }

    /// Puts what the node answered of the one tie `key` at `block` (none:
    /// there is no such tie) into what is held. Whether anything held
    /// changed. Where an event about the key of a later block was heard
    /// while the node was asked, the answer is held and asked for again.
    pub fn take_single(&mut self, key: TieKey, tie: Option<Tie>, block: u32) -> bool {
        let heard = self.asking.remove(&key).unwrap_or(0);
        // The ties themselves hold it now (an event began it, they were
        // read again), or all of them are held: theirs is the answer.
        if self.needs_whole(Part::Ties) || !self.ties_more || self.ties.contains_key(&key) {
            return self.singles.remove(&key).is_some();
        }
        self.next += 1;
        let single = Single {
            tie,
            none_from: block + 1,
            block,
            stale: heard > block,
            asked: self.next,
        };
        let before = self.singles.insert(key, single);
        // (The one asked about least recently is let go of.)
        while self.singles.len() > MAX_SINGLES {
            let oldest = self
                .singles
                .iter()
                .min_by_key(|(_, single)| single.asked)
                .map(|(key, _)| *key);
            let Some(oldest) = oldest else { break };
            self.singles.remove(&oldest);
        }
        let figures = |tie: Option<Tie>| {
            tie.map(|tie| Tie {
                events_from: 0,
                ..tie
            })
        };
        before.is_none_or(|before| figures(before.tie) != figures(tie))
    }

    pub fn needs_whole(&self, part: Part) -> bool {
        let meta = &self.meta[part as usize];
        !meta.held || meta.stale
    }

    pub fn to_read(&self, wanted: &Reads) -> Reads {
        let deeper =
            self.history_more && self.history.len() < wanted.history.min(api::live::MAX_HISTORY);
        Reads {
            parts: wanted
                .parts
                .iter()
                .filter(|part| self.needs_whole(**part) || (**part == Part::History && deeper))
                .copied()
                .collect(),
            history: wanted.history,
            // (Which ties are beyond those held is known once those are.)
            singles: wanted
                .singles
                .iter()
                .filter(|(key, _)| self.single_needed(**key))
                .map(|(key, name)| (*key, name.clone()))
                .collect(),
        }
    }

    /// Whether a pending change shows in `part`: until the chain's word
    /// of it is in what is held there (a read of the part at the block it
    /// was applied in, or later; its event takes the change off whole).
    pub fn shows(&self, pending: &Pending, part: Part) -> bool {
        let meta = &self.meta[part as usize];
        !pending
            .applied_in
            .is_some_and(|block| meta.held && !meta.stale && meta.read_at >= block)
    }

    /// Puts what a read brought into what is held, as of `blocks` (the
    /// least and the latest block read: every answer that is held says
    /// its block), and then the events that waited for it. Whether
    /// anything held changed. An answer of an earlier block than an event
    /// already folded into a part is not taken: the part stays to be read.
    pub fn take(&mut self, brought: Vec<Brought>, blocks: (u32, u32)) -> bool {
        let (least, latest) = blocks;
        let mut changed = false;
        for brought in brought {
            let part = match &brought {
                Brought::Ties { .. } => Part::Ties,
                Brought::Settings { .. } => Part::Settings,
                Brought::Requests { .. } => Part::Requests,
                Brought::History { .. } => Part::History,
            };
            let waited: Vec<(u32, FavorUi)> = {
                let mut waited = Vec::new();
                self.waiting.retain(|(of, block, event)| {
                    if *of == part {
                        waited.push((*block, event.clone()));
                    }
                    *of != part
                });
                waited
            };
            // (Marked as to be read while this read was on its way: what
            // it brought is held, and the part is read once more.)
            let again = self.missed.remove(&part);
            let meta = &mut self.meta[part as usize];
            if least < meta.heard {
                // (What waited is in nothing held either.)
                meta.heard = waited
                    .iter()
                    .fold(meta.heard, |at, (block, _)| at.max(*block));
                meta.stale = true;
                continue;
            }
            *meta = Meta {
                held: true,
                read_at: least,
                block: latest,
                events_from: least + 1,
                stale: again,
                heard: 0,
            };
            match brought {
                Brought::Ties { rows, more } => {
                    let rows: BTreeMap<TieKey, Tie> = rows.into_iter().collect();
                    changed |= self.ties != rows || self.ties_more != more;
                    self.ties = rows;
                    self.ties_more = more;
                    // The single ties: one that is among the ties now (or
                    // all, where all ties are held) is theirs to answer;
                    // the rest may have missed what made the ties be read
                    // again, and are asked for again when asked about.
                    let (ties, all) = (&self.ties, !more);
                    self.singles
                        .retain(|key, _| !all && !ties.contains_key(key));
                    self.singles_stale();
                }
                Brought::Settings {
                    request_only,
                    ready,
                } => {
                    changed |= (self.request_only, self.ready) != (request_only, ready);
                    self.request_only = request_only;
                    self.ready = ready;
                }
                Brought::Requests { rows, more, time } => {
                    let rows: BTreeMap<Name, Request> = rows.into_iter().collect();
                    changed |= self.requests != rows
                        || self.requests_more != more
                        || self.requests_time != time;
                    self.requests = rows;
                    self.requests_more = more;
                    self.requests_time = time;
                }
                Brought::History { rows, more, before } => {
                    changed |= self.history != rows || self.history_more != more;
                    self.history = rows;
                    self.history_more = more;
                    self.history_before = before;
                }
            }
            for (block, event) in waited {
                changed |= self.apply(part, &event, block);
            }
        }
        // A change whose word from the chain is now in every part it
        // shows in is done with.
        let done: Vec<u64> = self
            .pending
            .iter()
            .filter(|p| {
                p.applied_in.is_some()
                    && !p
                        .change
                        .parts()
                        .iter()
                        .any(|part| self.meta[*part as usize].held && self.shows(p, *part))
            })
            .map(|p| p.id)
            .collect();
        changed |= !done.is_empty();
        self.pending.retain(|p| !done.contains(&p.id));
        changed
    }

    // --------------------------------------------- the service's events

    /// The parts an event is about.
    pub fn parts_of(event: &FavorUi) -> &'static [Part] {
        match event {
            FavorUi::Extended { .. } => &[Part::Ties],
            FavorUi::Recorded { .. } => &[Part::Ties, Part::History, Part::Requests],
            FavorUi::Returned { .. } => &[Part::Ties, Part::History],
            FavorUi::Invited { .. } => &[Part::History],
            FavorUi::Receiving { .. } | FavorUi::Ready {} => &[Part::Settings],
            FavorUi::Asked { .. } | FavorUi::Withdrawn { .. } => &[Part::Requests],
        }
    }

    /// One event of the service, of `block`: the chain's word of a change
    /// of the person's own takes that change off; then it is folded into
    /// each part it is about, or waits for the part's read. Whether
    /// anything a query may select changed.
    pub fn hears(&mut self, event: &FavorUi, block: u32) -> bool {
        let Some(user) = self.user else {
            return false;
        };
        let mut changed = false;
        if let Some(at) = self.pending.iter().position(|p| p.change.is(user, event)) {
            self.pending.remove(at);
            changed = true;
        }
        for part in Self::parts_of(event) {
            if self.reading.contains(part) {
                self.waiting.push((*part, block, event.clone()));
            } else {
                changed |= self.apply(*part, event, block);
            }
        }
        changed
    }

    /// An event about the tie `key` of `block` is heard: noted where the
    /// node is being asked for that one tie now (its answer may be of an
    /// earlier block).
    fn heard_of(&mut self, key: TieKey, block: u32) {
        if let Some(heard) = self.asking.get_mut(&key) {
            *heard = (*heard).max(block);
        }
    }

    /// Adds what moved to the tie with `peer`, once: a tie that is held
    /// (among the ties, or as a single tie) and is as of an earlier
    /// block. A tie that is not held is not made by what moved (its two
    /// sides are not in the event).
    pub fn moved(&mut self, unit: u16, peer: AccountNumber, by: i64, block: u32) -> bool {
        let key = (unit, peer.value);
        self.heard_of(key, block);
        let tie = match self.ties.get_mut(&key) {
            Some(tie) => Some(tie),
            None => match self.singles.get_mut(&key) {
                Some(single) if single.tie.is_some() => {
                    if block >= single.events_from() {
                        single.block = single.block.max(block);
                    }
                    single.tie.as_mut()
                }
                Some(single) => {
                    // Something moved over a tie the node said is not
                    // there: it is there now, and how it stands is the
                    // node's to say. (That is a change: the query that
                    // asks about it is evaluated again, and asks.)
                    if block >= single.none_from && !single.stale {
                        single.stale = true;
                        return true;
                    }
                    None
                }
                None => None,
            },
        };
        let Some(tie) = tie.filter(|tie| block >= tie.events_from) else {
            return false;
        };
        tie.standing = tie.standing.saturating_add(by);
        tie.events_from = block;
        by != 0
    }

    /// A new entry of the history: the newest. One that is held already
    /// (it was read, or said before) is not added again.
    pub fn entered(&mut self, entry: Entry) -> bool {
        if self
            .history
            .first()
            .is_some_and(|newest| entry.id <= newest.id)
        {
            return false;
        }
        self.history.insert(0, entry);
        if self.history.len() > api::live::MAX_HISTORY {
            // (The oldest held is no longer where older ones are asked
            // for from: no deeper read goes on from here.)
            self.history.truncate(api::live::MAX_HISTORY);
            self.history_more = true;
        }
        true
    }

    /// Folds an event of `block` into `part`. Whether anything held
    /// changed. NOTHING IS ASKED OF THE NODE.
    pub fn apply(&mut self, part: Part, event: &FavorUi, block: u32) -> bool {
        let Some(user) = self.user else {
            return false;
        };
        let at = part as usize;
        self.meta[at].heard = self.meta[at].heard.max(block);
        // A part that is not held is read when it is asked about; what
        // was read at this block or a later one has this already.
        if !self.meta[at].held || block < self.meta[at].events_from {
            return false;
        }
        let changed = match (part, event) {
            (
                Part::Ties,
                FavorUi::Extended {
                    by,
                    to,
                    unit,
                    by_limit,
                    by_fee_ppm,
                    by_forwarding,
                    to_limit,
                    to_fee_ppm,
                    to_forwarding,
                    balance,
                },
            ) => {
                let mine = *by == user;
                if !mine && *to != user {
                    return false;
                }
                let key = (unit.0, if mine { to.value } else { by.value });
                self.heard_of(key, block);
                if self
                    .ties
                    .get(&key)
                    .is_some_and(|tie| block < tie.events_from)
                    || self
                        .singles
                        .get(&key)
                        .is_some_and(|single| block < single.events_from())
                {
                    return false;
                }
                fn pick<T>(mine: bool, by: T, to: T) -> (T, T) {
                    if mine {
                        (by, to)
                    } else {
                        (to, by)
                    }
                }
                let (you_extend, they_extend) = pick(mine, *by_limit, *to_limit);
                let (your_fee_ppm, their_fee_ppm) = pick(mine, *by_fee_ppm, *to_fee_ppm);
                let (your_forwarding, their_forwarding) =
                    pick(mine, *by_forwarding, *to_forwarding);
                let tie = Tie {
                    you_extend,
                    they_extend,
                    your_fee_ppm,
                    their_fee_ppm,
                    your_forwarding,
                    their_forwarding,
                    // (Positive: `by` has shown `to` that much.)
                    standing: if mine {
                        *balance
                    } else {
                        balance.saturating_neg()
                    },
                    events_from: block,
                };
                // (A tie held by itself, beyond the ties held, is
                // replaced where it is held.)
                let before = match self.singles.get_mut(&key) {
                    Some(single) => {
                        single.block = single.block.max(block);
                        single.tie.replace(tie)
                    }
                    None => self.ties.insert(key, tie),
                };
                before.is_none_or(|before| {
                    Tie {
                        events_from: block,
                        ..before
                    } != tie
                })
            }
            (
                Part::Ties,
                FavorUi::Recorded {
                    account,
                    unit,
                    from,
                    received,
                    to,
                    sent,
                    ..
                },
            ) if *account == user => {
                // What reached the account, it showed the one it came
                // from; what went on, the one it went to showed it.
                let came =
                    from.is_some_and(|from| self.moved(unit.0, from, amount(*received), block));
                let went = to.is_some_and(|to| self.moved(unit.0, to, -amount(*sent), block));
                came || went
            }
            (
                Part::Ties,
                FavorUi::Returned {
                    account,
                    unit,
                    by,
                    to,
                    amount: returned,
                    ..
                },
            ) if *account == user => {
                // (One event for each of the two, each with its own
                // account: the other's is not this account's to add.)
                // What `to` has shown `by` is that much less.
                if *to == user {
                    self.moved(unit.0, *by, -amount(*returned), block)
                } else if *by == user {
                    self.moved(unit.0, *to, amount(*returned), block)
                } else {
                    false
                }
            }
            (
                Part::History,
                FavorUi::Recorded {
                    account,
                    id,
                    unit,
                    time,
                    from,
                    received,
                    to,
                    sent,
                    payer,
                    payee,
                    note,
                    ..
                },
            ) if *account == user => self.entered(Entry {
                id: *id,
                kind: if payee.is_some() {
                    Kind::ShownToYou
                } else if payer.is_some() {
                    Kind::ShownByYou
                } else {
                    Kind::PassedOn
                },
                unit: unit.0,
                // (The receipt of an end names the other end.)
                incoming: payer.or(*from),
                outgoing: payee.or(*to),
                received: *received,
                sent: *sent,
                memo: note.0.clone(),
                time: seconds(*time),
            }),
            (
                Part::History,
                FavorUi::Returned {
                    account,
                    id,
                    unit,
                    time,
                    by,
                    to,
                    amount: returned,
                },
            ) if *account == user && (*to == user || *by == user) => self.entered(Entry {
                id: *id,
                kind: if *to == user {
                    Kind::ReturnRecorded
                } else {
                    Kind::Returned
                },
                unit: unit.0,
                incoming: Some(if *to == user { *by } else { *to }),
                outgoing: None,
                received: *returned,
                sent: 0,
                memo: String::new(),
                time: seconds(*time),
            }),
            (
                Part::History,
                FavorUi::Invited {
                    account,
                    id,
                    unit,
                    time,
                    newcomer,
                    inviter,
                    amount: shown,
                },
            ) if *account == user && (*newcomer == user || *inviter == user) => {
                let came = *newcomer == user;
                self.entered(Entry {
                    id: *id,
                    kind: if came {
                        Kind::InviteShownToYou
                    } else {
                        Kind::InviteShownByYou
                    },
                    unit: unit.0,
                    incoming: (!came).then_some(*newcomer),
                    outgoing: came.then_some(*inviter),
                    // (As the service's two records of it: the favor's
                    // size reached both, and it was put on the
                    // newcomer's side.)
                    received: *shown,
                    sent: if came { *shown } else { 0 },
                    memo: String::new(),
                    time: seconds(*time),
                })
            }
            (
                Part::Requests,
                FavorUi::Recorded {
                    account,
                    request: Some(name),
                    ..
                },
            ) if *account == user => {
                // A request is used once: the chain deleted its row with
                // the favor recorded against it, and it is not held.
                self.requests.remove(name).is_some()
            }
            (
                Part::Requests,
                FavorUi::Asked {
                    account,
                    request,
                    unit,
                    amount,
                    expires_at,
                    payer,
                },
            ) if *account == user => {
                if self.requests.contains_key(request) {
                    return false;
                }
                self.requests.insert(
                    *request,
                    Request {
                        unit: unit.0,
                        amount: *amount,
                        expires_at: seconds(*expires_at),
                        from: *payer,
                    },
                );
                true
            }
            (Part::Requests, FavorUi::Withdrawn { account, request }) if *account == user => {
                // (The chain deleted its row.)
                self.requests.remove(request).is_some()
            }
            (
                Part::Settings,
                FavorUi::Receiving {
                    account,
                    request_only,
                },
            ) if *account == user => {
                std::mem::replace(&mut self.request_only, *request_only) != *request_only
            }
            (Part::Settings, FavorUi::Ready {}) => !std::mem::replace(&mut self.ready, true),
            _ => false,
        };
        if changed {
            self.meta[at].block = self.meta[at].block.max(block);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use favor_core::Unit;
    use psibase::account;

    const ME: AccountNumber = account!("alice");
    const BOB: AccountNumber = account!("bob");
    const CAROL: AccountNumber = account!("carol");
    const USD: u16 = 840;

    fn held(block: u32) -> State {
        let mut s = State {
            user: Some(ME),
            ..State::default()
        };
        for meta in &mut s.meta {
            *meta = Meta {
                held: true,
                read_at: block,
                block,
                events_from: block + 1,
                ..Meta::default()
            };
        }
        s
    }

    fn extended(by: AccountNumber, to: AccountNumber, by_limit: u64, balance: i64) -> FavorUi {
        FavorUi::Extended {
            by,
            to,
            unit: Unit(USD),
            by_limit,
            by_fee_ppm: 100,
            by_forwarding: true,
            to_limit: 7,
            to_fee_ppm: 200,
            to_forwarding: false,
            balance,
        }
    }

    fn recorded(
        id: u64,
        from: Option<(AccountNumber, u64)>,
        to: Option<(AccountNumber, u64)>,
    ) -> FavorUi {
        FavorUi::Recorded {
            account: ME,
            id,
            unit: Unit(USD),
            time: 1_800_000_000,
            from: from.map(|(account, _)| account),
            received: from.map_or(0, |(_, amount)| amount),
            to: to.map(|(account, _)| account),
            sent: to.map_or(0, |(_, amount)| amount),
            payer: None,
            payee: None,
            note: psio::pssz::BoundedString(String::new()),
            request: None,
        }
    }

    #[test]
    fn a_tie_is_held_whole_from_either_side_and_what_moved_is_added_once() {
        let mut s = held(10);
        // The other side set its good will: the tie begins to be held, as
        // the account sees it.
        assert!(s.hears(&extended(BOB, ME, 500, 30), 11));
        let tie = s.ties[&(USD, BOB.value)];
        assert_eq!(
            (tie.you_extend, tie.they_extend, tie.standing),
            (7, 500, -30)
        );
        assert_eq!((tie.your_fee_ppm, tie.their_fee_ppm), (200, 100));
        assert!(!tie.your_forwarding && tie.their_forwarding);
        // Said again, it changes nothing.
        assert!(!s.hears(&extended(BOB, ME, 500, 30), 11));
        // A favor by way of the account: it reached it from bob (the
        // account showed bob 101 more) and went on to carol, who is not
        // held: that half is dropped.
        assert!(s.hears(&recorded(5, Some((BOB, 101)), Some((CAROL, 100))), 12));
        assert_eq!(s.ties[&(USD, BOB.value)].standing, 71);
        assert!(!s.ties.contains_key(&(USD, CAROL.value)));
        let entry = &s.history[0];
        assert_eq!((entry.id, entry.kind), (5, Kind::PassedOn));
        assert_eq!((entry.incoming, entry.outgoing), (Some(BOB), Some(CAROL)));
        // An event of a block the tie already has is not added again.
        assert!(!s.apply(Part::Ties, &recorded(4, Some((BOB, 9)), None), 11));
        assert_eq!(s.ties[&(USD, BOB.value)].standing, 71);
        // A second event of the same block is.
        assert!(s.apply(Part::Ties, &recorded(6, Some((BOB, 9)), None), 12));
        assert_eq!(s.ties[&(USD, BOB.value)].standing, 80);
        // The same entry is never held twice.
        assert!(!s.apply(Part::History, &recorded(5, None, None), 13));
        assert_eq!(s.history.len(), 1);
    }

    /// The one who records a favor is told its size as `received`, with
    /// no `from`: it is their history's, and no tie moves by it. What
    /// moves is `sent`, on the tie with the neighbour it went on to.
    #[test]
    fn the_favors_size_told_to_the_one_who_recorded_it_moves_no_tie() {
        let mut s = held(10);
        s.hears(&extended(ME, BOB, 500, 0), 11);
        s.hears(&extended(ME, CAROL, 500, 0), 11);
        // A favor of 100 that carol showed the account, by way of bob:
        // 103 was put on the account's side, with bob.
        let mut said = recorded(5, None, Some((BOB, 103)));
        if let FavorUi::Recorded {
            received, payee, ..
        } = &mut said
        {
            (*received, *payee) = (100, Some(CAROL));
        }
        assert!(s.hears(&said, 12));
        assert_eq!(s.ties[&(USD, BOB.value)].standing, -103);
        assert_eq!(s.ties[&(USD, CAROL.value)].standing, 0);
        assert_eq!(s.ties.len(), 2);
        let entry = &s.history[0];
        assert_eq!((entry.id, entry.kind), (5, Kind::ShownToYou));
        assert_eq!((entry.incoming, entry.outgoing), (None, Some(CAROL)));
        assert_eq!((entry.received, entry.sent), (100, 103));
        // Its telling: the favor's size, and nothing kept by the account.
        let told = favor_core::entry::told(
            entry.kind,
            entry.incoming,
            entry.outgoing,
            entry.received,
            entry.sent,
        );
        assert_eq!((told.peer, told.amount, told.earned), (Some(CAROL), 100, 0));
    }

    /// An invite's favor is the entry of two histories, each as the
    /// service's record of it is: the newcomer's has the favor's size as
    /// what reached them and as what was put on their side.
    #[test]
    fn an_invites_entry_is_the_records_for_the_newcomer_and_for_the_inviter() {
        let invited = |account, newcomer, inviter| FavorUi::Invited {
            account,
            id: 3,
            unit: Unit(USD),
            time: 1_800_000_000,
            newcomer,
            inviter,
            amount: 200,
        };
        let mut s = held(10);
        assert!(s.hears(&invited(ME, ME, BOB), 11));
        let entry = &s.history[0];
        assert_eq!(entry.kind, Kind::InviteShownToYou);
        assert_eq!((entry.incoming, entry.outgoing), (None, Some(BOB)));
        assert_eq!((entry.received, entry.sent), (200, 200));
        let mut s = held(10);
        assert!(s.hears(&invited(ME, BOB, ME), 11));
        let entry = &s.history[0];
        assert_eq!(entry.kind, Kind::InviteShownByYou);
        assert_eq!((entry.incoming, entry.outgoing), (Some(BOB), None));
        assert_eq!((entry.received, entry.sent), (200, 0));
        // It moves nothing: no tie is held, and none begins.
        assert!(s.ties.is_empty());
        // The other's event of the same favor (its number is the other's
        // own) is not this account's entry, whichever of the two it is.
        for (newcomer, inviter) in [(ME, BOB), (BOB, ME)] {
            let mut s = held(10);
            assert!(!s.hears(&invited(BOB, newcomer, inviter), 11));
            assert!(s.history.is_empty());
        }
    }

    /// Fault caught: an entry whose kind is none of the seven is held as
    /// some other kind, or is left out of the history without a word.
    #[test]
    fn an_entry_of_no_kind_is_the_reads_failure_and_is_not_held() {
        let row = |kind: u8| api::Entry {
            id: 3,
            kind,
            unit: USD,
            from: "bob".into(),
            received: 5,
            ..Default::default()
        };
        let mut names = Vec::new();
        for kind in favor_core::entry::KINDS {
            let held = entry_held(&row(kind.number()), &mut names).expect("one of the seven");
            assert_eq!((held.id, held.kind, held.incoming), (3, kind, Some(BOB)));
        }
        for number in [0, 8, 200] {
            assert_eq!(
                entry_held(&row(number), &mut names),
                Err(NO_SUCH_KIND.to_string())
            );
        }
        // A page with one such entry is no page: the others are not held
        // without it.
        let page = [row(1), row(0), row(2)];
        let held: Result<Vec<Entry>, String> =
            page.iter().map(|row| entry_held(row, &mut names)).collect();
        assert_eq!(held, Err(NO_SUCH_KIND.to_string()));
    }

    #[test]
    fn an_event_about_what_is_not_held_is_dropped_and_asks_nothing() {
        let mut s = State {
            user: Some(ME),
            ..State::default()
        };
        assert!(!s.hears(&extended(ME, BOB, 500, 0), 11));
        assert!(!s.hears(&recorded(5, Some((BOB, 101)), None), 12));
        assert!(!s.hears(&FavorUi::Ready {}, 12));
        assert!(s.ties.is_empty() && s.history.is_empty() && !s.ready);
        // It is remembered that the chain said something of each part:
        // an answer of an earlier block is not taken.
        assert_eq!(s.meta[Part::Ties as usize].heard, 12);
        let taken = s.take(
            vec![Brought::Ties {
                rows: vec![],
                more: false,
            }],
            (11, 11),
        );
        assert!(!taken && !s.meta[Part::Ties as usize].held);
        s.take(
            vec![Brought::Ties {
                rows: vec![],
                more: false,
            }],
            (12, 12),
        );
        assert!(s.meta[Part::Ties as usize].held);
        // Somebody else's part of a favor is not this account's.
        let mut s = held(10);
        let mut other = recorded(5, Some((BOB, 101)), None);
        if let FavorUi::Recorded { account, .. } = &mut other {
            *account = CAROL;
        }
        assert!(!s.hears(&other, 12));
    }

    #[test]
    fn what_is_heard_while_a_part_is_read_is_folded_into_what_the_read_brought() {
        let mut s = held(10);
        s.hears(&extended(ME, BOB, 500, 0), 11);
        s.meta[Part::Ties as usize].stale = true;
        s.reading.insert(Part::Ties);
        // Heard while the ties are read: of block 12 (which the read has)
        // and of block 14 (which it has not).
        s.hears(&recorded(5, Some((BOB, 10)), None), 12);
        s.hears(&recorded(6, Some((BOB, 5)), None), 14);
        assert_eq!(s.waiting.len(), 2);
        assert_eq!(s.ties[&(USD, BOB.value)].standing, 0);
        // (The history is not being read: it has both at once.)
        assert_eq!(s.history.len(), 2);
        let row = Tie {
            you_extend: 500,
            they_extend: 7,
            standing: 10,
            events_from: 14,
            ..Tie::default()
        };
        s.reading.remove(&Part::Ties);
        assert!(s.take(
            vec![Brought::Ties {
                rows: vec![((USD, BOB.value), row)],
                more: false,
            }],
            (13, 13),
        ));
        assert_eq!(s.ties[&(USD, BOB.value)].standing, 15);
        assert!(s.waiting.is_empty());
        let meta = s.meta[Part::Ties as usize];
        assert_eq!((meta.read_at, meta.block, meta.stale), (13, 14, false));
    }

    /// A tie held by itself, beyond the ties held: asked of the node
    /// once, kept by the events as the others are, and asked for again
    /// only where it may have missed one.
    #[test]
    fn a_single_tie_is_kept_by_the_events_and_asked_again_where_it_may_have_missed_one() {
        let mut s = held(10);
        let key = (USD, BOB.value);
        let row = |standing: i64, read_at: u32| Tie {
            you_extend: 500,
            they_extend: 7,
            standing,
            events_from: read_at + 1,
            ..Tie::default()
        };
        // All the ties are held: no tie is asked for by itself.
        assert!(!s.single_needed(key));
        s.ties_more = true;
        assert!(s.single_needed(key));
        s.asking.insert(key, 0);
        assert!(s.take_single(key, Some(row(10, 20)), 20));
        assert!(!s.single_needed(key) && s.asking.is_empty());
        // An event of a block the answer had is not added; a later one
        // is, once; the tie said whole replaces it.
        assert!(!s.apply(Part::Ties, &recorded(5, Some((BOB, 9)), None), 20));
        assert!(s.apply(Part::Ties, &recorded(6, Some((BOB, 5)), None), 21));
        assert_eq!(s.single(key).unwrap().unwrap().standing, 15);
        assert!(s.hears(&extended(ME, BOB, 900, 40), 22));
        let tie = s.single(key).unwrap().unwrap();
        assert_eq!((tie.you_extend, tie.standing), (900, 40));
        // (It is not put among the ties: it is held where it was.)
        assert!(s.ties.is_empty() && s.singles[&key].block == 22);
        assert!(!s.single_needed(key));
        // Heard while the node is asked for it again, of a later block
        // than the node's answer: the answer is held, and asked for again.
        s.asking.insert(key, 0);
        s.hears(&recorded(7, Some((BOB, 1)), None), 25);
        s.take_single(key, Some(row(40, 23)), 23);
        assert!(s.single_needed(key));
        // Of a block the answer has: it is not asked for again.
        s.asking.insert(key, 0);
        s.hears(&recorded(8, Some((BOB, 1)), None), 26);
        s.take_single(key, Some(row(42, 26)), 26);
        assert!(!s.single_needed(key));
        assert_eq!(s.single(key).unwrap().unwrap().standing, 42);

        // The node said there is no such tie: that is held, and not asked
        // again, until an event for the key says otherwise.
        let none = (USD, CAROL.value);
        s.asking.insert(none, 0);
        assert!(s.take_single(none, None, 26));
        assert_eq!(s.single(none), Some(None));
        assert!(!s.single_needed(none));
        // Something moved over it: it is there now, and how it stands is
        // the node's to say.
        assert!(s.apply(Part::Ties, &recorded(9, Some((CAROL, 3)), None), 27));
        assert!(s.single_needed(none));
        s.asking.insert(none, 0);
        s.take_single(none, None, 27);
        // The tie said whole: held from the event alone.
        assert!(s.hears(&extended(CAROL, ME, 77, 0), 28));
        assert_eq!(s.single(none).unwrap().unwrap().they_extend, 77);
        assert!(!s.single_needed(none));

        // What makes the ties be read again makes these be asked again;
        // one that is being asked for now is asked for once more.
        s.asking.insert(none, 0);
        s.mark(Part::Ties);
        assert!(s.singles.values().all(|single| single.stale));
        assert_eq!(s.asking[&none], u32::MAX);
        // The ties are read: a single tie that is among them now is
        // theirs; the rest stay, to be asked for again.
        assert!(s.take(
            vec![Brought::Ties {
                rows: vec![(key, row(42, 30))],
                more: true,
            }],
            (30, 30),
        ));
        assert!(!s.singles.contains_key(&key) && s.singles.contains_key(&none));
        assert!(s.single_needed(none) && !s.single_needed(key));
        // An answer that was on its way meanwhile is held, and asked for again.
        s.take_single(none, None, 29);
        assert!(s.single_needed(none));
        // All the ties are held: none is held by itself.
        s.take(
            vec![Brought::Ties {
                rows: vec![(key, row(42, 31))],
                more: false,
            }],
            (31, 31),
        );
        assert!(s.singles.is_empty() && !s.single_needed(none));
    }

    /// At most [`MAX_SINGLES`] single ties are held: the one asked about
    /// least recently is let go of.
    #[test]
    fn the_single_tie_asked_about_least_recently_is_let_go_of() {
        let mut s = held(10);
        s.ties_more = true;
        for peer in 1..=MAX_SINGLES as u64 {
            s.take_single((USD, peer), None, 20);
        }
        assert_eq!(s.singles.len(), MAX_SINGLES);
        // The first is asked about; then one more is held.
        assert_eq!(s.single((USD, 1)), Some(None));
        s.take_single((USD, 1000), None, 20);
        assert_eq!(s.singles.len(), MAX_SINGLES);
        assert!(s.singles.contains_key(&(USD, 1)) && !s.singles.contains_key(&(USD, 2)));
    }

    #[test]
    fn a_change_of_the_persons_own_shows_until_the_chain_says_it() {
        let mut s = held(10);
        s.hears(&extended(ME, BOB, 500, 40), 11);
        let change = Change::Return {
            peer: BOB,
            unit: USD,
            amount: 15,
        };
        s.pending.push(Pending {
            id: 1,
            change: change.clone(),
            applied_in: None,
        });
        assert!(s.shows(&s.pending[0], Part::Ties));
        // Its event takes it off, and is what is held from then on.
        let returned = |account, id| FavorUi::Returned {
            account,
            id,
            unit: Unit(USD),
            time: 1_800_000_000,
            by: BOB,
            to: ME,
            amount: 15,
        };
        // The other's event of the same return (bob's own entry, under
        // bob's own number) is not this account's word of it: it takes
        // nothing off, moves no tie and is no entry here.
        assert!(!change.is(ME, &returned(BOB, 4)));
        assert!(!s.hears(&returned(BOB, 4), 12));
        assert_eq!(s.pending.len(), 1);
        assert_eq!(s.ties[&(USD, BOB.value)].standing, 40);
        assert!(s.history.is_empty());
        let said = returned(ME, 9);
        assert!(change.is(ME, &said));
        assert!(s.hears(&said, 12));
        assert!(s.pending.is_empty());
        assert_eq!(s.ties[&(USD, BOB.value)].standing, 25);
        assert_eq!(
            (s.history[0].id, s.history[0].kind),
            (9, Kind::ReturnRecorded)
        );
        // Somebody else's return of the same size is not this change.
        let other = FavorUi::Returned {
            account: ME,
            id: 9,
            unit: Unit(USD),
            time: 0,
            by: ME,
            to: BOB,
            amount: 15,
        };
        assert!(!change.is(ME, &other));
        // Not followed: applied in block 20, it shows until each part it
        // is in was read at that block or later.
        s.pending.push(Pending {
            id: 2,
            change,
            applied_in: Some(20),
        });
        assert!(s.shows(&s.pending[0], Part::Ties) && s.shows(&s.pending[0], Part::History));
        s.take(
            vec![Brought::Ties {
                rows: vec![],
                more: false,
            }],
            (20, 20),
        );
        assert!(!s.shows(&s.pending[0], Part::Ties) && s.shows(&s.pending[0], Part::History));
        s.take(
            vec![Brought::History {
                rows: vec![],
                more: false,
                before: String::new(),
            }],
            (21, 21),
        );
        assert!(s.pending.is_empty());
    }

    #[test]
    fn a_request_and_the_settings_follow_what_the_chain_says() {
        let mut s = held(10);
        let name = [7u8; 32];
        assert!(s.hears(
            &FavorUi::Asked {
                account: ME,
                request: name,
                unit: Unit(USD),
                amount: 150,
                expires_at: 1_800_000_000,
                payer: Some(BOB),
            },
            11
        ));
        assert_eq!(s.requests[&name].from, Some(BOB));
        let mut used = recorded(5, Some((BOB, 150)), None);
        if let FavorUi::Recorded { request, payer, .. } = &mut used {
            *request = Some(name);
            *payer = Some(CAROL);
        }
        // A favor recorded against it: the chain deleted the request, and
        // it is not held any more. Said again, it changes nothing.
        assert!(s.hears(&used, 12));
        assert!(s.requests.is_empty());
        assert!(!s.apply(Part::Requests, &used, 12));
        // The entry of the one it was for names who recorded it.
        assert_eq!(s.history[0].kind, Kind::ShownByYou);
        assert_eq!(s.history[0].incoming, Some(CAROL));
        // Another, withdrawn: gone as well. Somebody else's withdrawal
        // of a request of the same name takes nothing of this account's.
        let asked = |account| FavorUi::Asked {
            account,
            request: name,
            unit: Unit(USD),
            amount: 0,
            expires_at: 1_800_000_000,
            payer: None,
        };
        assert!(s.hears(&asked(ME), 13));
        assert!(!s.hears(
            &FavorUi::Withdrawn {
                account: BOB,
                request: name
            },
            13
        ));
        assert_eq!(s.requests.len(), 1);
        assert!(s.hears(
            &FavorUi::Withdrawn {
                account: ME,
                request: name
            },
            13
        ));
        assert!(s.requests.is_empty());
        assert!(s.hears(
            &FavorUi::Receiving {
                account: ME,
                request_only: true
            },
            13
        ));
        assert!(s.hears(&FavorUi::Ready {}, 13));
        assert!(!s.hears(&FavorUi::Ready {}, 14));
        assert_eq!((s.request_only, s.ready), (true, true));
    }
}
