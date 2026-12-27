//! THE PICTURE: what the plugin holds of `producers` in its own memory,
//! for the signed-in account.
//!
//! NOT BUILT YET, but for what a picture IS: the record below, how the
//! service's whole answer becomes one ([`Picture::of`]) and how what is
//! held is answered as the query service answers it (the `*_view`
//! functions). The node a test plays answers through these. How a picture
//! is followed by the service's events, read where an event does not
//! carry what changed, and answered from, is not here: the tests beside
//! this crate say what that has to do.
#![allow(non_snake_case)]

use crate::fill::{self, Whole};
use crate::query;
use crate::views::{
    Candidate, CardView, ChangeView, Decision, Ended, Limit, Me, Network, Pending, ReleaseView,
    Seat, Settings,
};
use producers_core::{max_producers_bounds, Change};
use psibase::AccountNumber;
use std::collections::BTreeMap;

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

/// What is held, as of a block.
// (Two members are read by the fold only, which is not built yet.)
#[allow(dead_code)]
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
}

/// The state as a newly loaded module has it: what a RELOAD of the plugin
/// does to it. For a test that starts the plugin more than once in one
/// program.
#[doc(hidden)]
pub fn as_new() {
    client_picture::as_new();
    query::as_new();
}

/// What a change is as it is answered: for a test that says one.
#[doc(hidden)]
pub fn change_view(change: Change) -> ChangeView {
    change.into()
}
