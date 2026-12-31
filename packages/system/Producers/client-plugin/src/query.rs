//! A COMPILED QUERY ANSWERED FROM THE PICTURE.
//!
//! The root below has the fields of the query service's root
//! (`../../query-service/src/lib.rs`): the same names, arguments and
//! types, in the same places, answering with the same records
//! (`views`, that service's own file). A compiled query names a field by
//! its place and carries a signature of the definitions it was compiled
//! for, so the two roots publish one schema: `tests/schema.rs` holds this
//! one to the file the query service's test holds its own to.
//!
//! A query is run over it by the dispatcher the query service answers
//! with (`client_picture::answer_from_picture`). A resolver reads the
//! picture where the service's reads its tables, and nothing else: it
//! never waits and asks nobody.
//!
//! WHAT A RESOLVER SAYS BESIDE ITS ANSWER, for whoever ran the query
//! ([`run`]):
//!
//! - a MISS: what it was asked is not held. The answer made so far is
//!   thrown away and the whole query goes to the query service.
//! - the set is NOT SURE: the miss is of something that depends on the
//!   producers in force while a decided set waits to take over. The
//!   picture reads that part of the service again, once, and the query
//!   is run again.
//! - FOR THE OWN VIEW: the field is answered by who asks (`decision`,
//!   `decisions`, `me`) and another app's plugin asked. The query is
//!   refused whole and goes nowhere.
//!
//! The service's own refusals are the service's words, held as it said
//! them (an account that is no producer holds, for `decisions`, the
//! sentence the service refused it with): no rule of the service is
//! written a second time here. An argument the service would refuse (a
//! page of more than a hundred, an id that is not 32 bytes) is a miss:
//! the service says why.
#![allow(non_snake_case)]

use crate::picture::Picture;
use crate::views::{
    Answer, Candidate, CandidatePage, CardView, Decision, Ended, Frozen, Me, Network, ReleaseView,
    Running, Settings, UpgradeMade,
};
use psibase::AccountNumber;
use std::cell::Cell;
use std::ops::Bound;
use std::rc::Rc;

thread_local! {
    /// A field answered by who asks was selected by another app.
    static OWN_VIEW_ONLY: Cell<bool> = const { Cell::new(false) };
    /// A miss was of what depends on the set in force, which is not sure.
    static SET_NOT_SURE: Cell<bool> = const { Cell::new(false) };
    /// A resolver said that what it was asked is not held.
    static NOT_HELD: Cell<bool> = const { Cell::new(false) };
}

/// What a module newly loaded has of this file's state.
#[doc(hidden)]
pub fn as_new() {
    OWN_VIEW_ONLY.with(|c| c.set(false));
    SET_NOT_SURE.with(|c| c.set(false));
    NOT_HELD.with(|c| c.set(false));
}

/// The root: what is held, for one run of a query.
pub struct Query {
    held: Option<Rc<Picture>>,
    /// The Producers app's own view asks.
    own_view: bool,
    /// What is held is taken as the service's state whole, whatever it
    /// says of a set that waits: for the node a test plays.
    whole: bool,
}

impl Query {
    /// The root a query of the plugin is run over.
    pub fn over(held: Option<Rc<Picture>>, own_view: bool) -> Query {
        Query {
            held,
            own_view,
            whole: false,
        }
    }

    /// A root that answers as the query service would from the state
    /// `state` says: for the node a test plays. Nothing of it misses but
    /// what the plugin never holds.
    pub fn of_state(state: Rc<Picture>) -> Query {
        Query {
            held: Some(state),
            own_view: true,
            whole: true,
        }
    }

    /// What is held, for a field that does not depend on the set in force.
    fn any(&self) -> Option<&Picture> {
        let held = self.held.as_deref();
        if held.is_none() {
            client_picture::miss();
        }
        held
    }

    /// What is held, for a field that depends on the set in force.
    fn of_set(&self) -> Option<&Picture> {
        let held = self.any()?;
        if !self.whole && !held.set_is_sure() {
            SET_NOT_SURE.with(|c| c.set(true));
            client_picture::miss();
            return None;
        }
        Some(held)
    }

    /// Whether who asks may select a field answered by who asks.
    fn by_who_asks(&self) -> bool {
        if !self.own_view {
            OWN_VIEW_ONLY.with(|c| c.set(true));
            client_picture::miss();
        }
        self.own_view
    }
}

/// Not held: the run's answer is thrown away, whatever this is.
fn not_held<T>() -> Answer<T> {
    NOT_HELD.with(|c| c.set(true));
    client_picture::miss();
    Err(String::new())
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its
// field's description for whoever reads the schema, and says what the
// query service says of the same field. How the plugin answers it is
// written with `//`.
#[psio::graphql_object]
impl Query {
    /// The producers in force with their form of consensus, how many
    /// yes a change needs, the most producers a set may name, and
    /// the set that is decided and has not taken over. Answered to
    /// any account that is signed in.
    fn network(&self) -> Answer<Network> {
        match self.of_set() {
            Some(held) => Ok(held.network_view()),
            None => not_held(),
        }
    }

    /// One candidate. None: the account is not registered. Answered
    /// to any account that is signed in.
    ///
    /// - `account`: the candidate's account.
    fn candidate(&self, account: AccountNumber) -> Answer<Option<Candidate>> {
        match self.of_set() {
            Some(held) => Ok(held
                .candidates
                .get(&account.value)
                .map(|row| held.candidate_view(row))),
            None => not_held(),
        }
    }

    /// The candidates, in the order of their accounts' numbers, a
    /// page at a time. Answered to any account that is signed in.
    ///
    /// - `first`: how many, 100 at most; 100 when not given.
    /// - `after`: the page begins after this account (the `next` of
    ///   the page before).
    fn candidates(
        &self,
        first: Option<u32>,
        after: Option<AccountNumber>,
    ) -> Answer<CandidatePage> {
        let first = first.unwrap_or(crate::fill::PAGE);
        // (More than a page: the service's to refuse, in its words.)
        if first > crate::fill::PAGE {
            return not_held();
        }
        let Some(held) = self.of_set() else {
            return not_held();
        };
        let begin = match after {
            Some(after) => match after.value.checked_add(1) {
                Some(next) => next,
                None => {
                    return Ok(CandidatePage {
                        candidates: Vec::new(),
                        next: None,
                    })
                }
            },
            None => 0,
        };
        let mut rows = held
            .candidates
            .range((Bound::Included(begin), Bound::Unbounded));
        let candidates: Vec<Candidate> = rows
            .by_ref()
            .take(first as usize)
            .map(|(_, row)| held.candidate_view(row))
            .collect();
        let next = match (rows.next(), candidates.last()) {
            (Some(_), Some(last)) => Some(last.account),
            _ => None,
        };
        Ok(CandidatePage { candidates, next })
    }

    /// One open decision, with its votes as they count now. None:
    /// no decision of that number is open. Answered to a producer in
    /// force, and to the candidate the decision would admit; anybody
    /// else is refused, whether or not the number is open.
    ///
    /// - `id`: the decision's number.
    fn decision(&self, id: u32) -> Answer<Option<Decision>> {
        if !self.by_who_asks() {
            return not_held();
        }
        // (An account that is no producer holds no decision: whether it
        // is the candidate this one would admit is the service's to say.)
        match self.of_set().map(|held| &held.decisions) {
            Some(Ok(open)) => Ok(open.iter().find(|open| open.id == id).cloned()),
            _ => not_held(),
        }
    }

    /// The open decisions, in the order of their numbers (32 at
    /// most), each with its votes as they count now. Answered to a
    /// producer in force; anybody else is refused.
    fn decisions(&self) -> Answer<Vec<Decision>> {
        if !self.by_who_asks() {
            return not_held();
        }
        match self.of_set() {
            Some(held) => held.decisions.clone(),
            None => not_held(),
        }
    }

    /// How the last decisions ended (32 at most), the highest number
    /// first. Counts, no accounts. Answered to any account that is
    /// signed in.
    fn results(&self) -> Answer<Vec<Ended>> {
        match self.any() {
            Some(held) => Ok(held.results.clone()),
            None => not_held(),
        }
    }

    /// One release that is named, whole. None: no release of this
    /// id is named (it was decided, or its time passed, or it never
    /// was). Answered to any account that is signed in.
    ///
    /// - `id`: the release's id, 32 bytes.
    fn release(&self, id: Vec<u8>) -> Answer<Option<ReleaseView>> {
        // (An id of another length: the service's to refuse.)
        if id.len() != 32 {
            return not_held();
        }
        match self.any() {
            Some(held) => Ok(held.releases.iter().find(|named| named.id == id).cloned()),
            None => not_held(),
        }
    }

    /// The releases that are named (8 at most), each whole, in the
    /// order of their ids. Answered to any account that is signed
    /// in.
    fn releases(&self) -> Answer<Vec<ReleaseView>> {
        match self.any() {
            Some(held) => Ok(held.releases.clone()),
            None => not_held(),
        }
    }

    /// An upgrade that was made, or a going back: what each of its
    /// accounts ran before. None: no upgrade of this number is kept
    /// (the number is no upgrade's, or eight upgrades were made
    /// after it). Answered to any account that is signed in.
    ///
    /// - `result`: the number of the upgrade's decision.
    // (Never held: the service's to answer.)
    fn upgrade(&self, result: u32) -> Answer<Option<UpgradeMade>> {
        let _ = result;
        not_held()
    }

    /// What an account runs by a decision of the producers, and the
    /// folder it ran before that. None: no decision has made
    /// anything for the account. Answered to any account that is
    /// signed in.
    ///
    /// - `account`: the account asked about.
    // (Never held: the service's to answer.)
    fn running(&self, account: AccountNumber) -> Answer<Option<Running>> {
        let _ = account;
        not_held()
    }

    /// What the producers set by a decision, each with the value in
    /// force and the least and the most a decision may set now.
    /// Answered to any account that is signed in.
    fn settings(&self) -> Answer<Settings> {
        match self.of_set() {
            Some(held) => Ok(held.settings_view()),
            None => not_held(),
        }
    }

    /// What an account says of the node it offers or runs. None: it
    /// has said nothing. Answered to any account that is signed in.
    ///
    /// - `account`: the account asked about.
    fn card(&self, account: AccountNumber) -> Answer<Option<CardView>> {
        match self.any() {
            Some(held) => Ok(held.cards.get(&account.value).cloned()),
            None => not_held(),
        }
    }

    /// An account a decision of the producers froze. None: no
    /// decision froze it (that nobody can act as an account is not
    /// this: an account may have been made so, and no decision
    /// unfreezes it). The hold is a mark in the account's own row,
    /// which the accounts service keeps; the account's auth
    /// service stays what it was. That service's own query lists
    /// the frozen accounts, each with its auth service, a page at
    /// a time (`frozenAccounts(first: N)`: see `Frozen`); it has
    /// no read by one account yet. Answered to any account that
    /// is signed in.
    ///
    /// - `account`: the account asked about.
    // (Never held: the service's to answer.)
    fn frozen(&self, account: AccountNumber) -> Answer<Option<Frozen>> {
        let _ = account;
        not_held()
    }

    /// What the account that asks is: a producer in force, a
    /// registered candidate, both or neither.
    fn me(&self) -> Answer<Me> {
        if !self.by_who_asks() {
            return not_held();
        }
        match self.of_set() {
            Some(held) => Ok(held.who.clone()),
            None => not_held(),
        }
    }

    /// The account under which the chain's consensus record lists
    /// the code of a hash: the record in force, or else the one
    /// that is decided and has not taken over. None: neither lists
    /// such code. For a reader that wants a name for the code of a
    /// key (`keyVerifier`): the record is asked at the time of the
    /// answer, and what it lists changes with it. Answered to any
    /// account that is signed in.
    ///
    /// - `hash`: the code's hash, 32 bytes.
    // (Never held: the chain's record is the service's to read.)
    fn codeAccount(&self, hash: Vec<u8>) -> Answer<Option<AccountNumber>> {
        let _ = hash;
        not_held()
    }
}

/// What became of a query run over the picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Run {
    /// Every field it selects is held: the bytes the query service
    /// answers the same query with, as of the picture's block.
    Answered(Vec<u8>),
    /// Something it selects is not held: the whole query is the
    /// service's. `set_not_sure`: what was missing depends on the set in
    /// force, which the picture can read again.
    Missed { set_not_sure: bool },
    /// Another app selected a field answered by who asks.
    Refused,
}

/// Runs `query` (a pql request, as it would be posted to the service's
/// `/pql`) over `held`, for the Producers app's own view or for another
/// app's plugin. (Through `client_picture`: the dispatcher, the miss, and,
/// where the host asked for it, the word to the host of what was
/// answered.)
pub fn run(held: Option<Rc<Picture>>, query: &[u8], own_view: bool) -> Run {
    as_new();
    let block = held.as_ref().map_or(0, |held| held.block);
    let answer = client_picture::answer_from_picture(&Query::over(held, own_view), query, block);
    let (refused, set_not_sure) = (
        OWN_VIEW_ONLY.with(|c| c.replace(false)),
        SET_NOT_SURE.with(|c| c.replace(false)),
    );
    match answer {
        _ if refused => Run::Refused,
        Some(answer) => Run::Answered(answer),
        None => Run::Missed { set_not_sure },
    }
}

/// What the query service answers `query` with where its state is
/// `state`, as the Producers app's own view is answered: for the node a
/// test plays. `None`: the query selects what a state does not say.
pub fn service_says(state: Rc<Picture>, query: &[u8]) -> Option<Vec<u8>> {
    as_new();
    let answer = psio::graphql::service::answer(
        &Query::of_state(state),
        query,
        &psio::graphql::Limits::default(),
    );
    // (What the plugin never holds, a state does not say either.)
    let not_said = NOT_HELD.with(|c| c.replace(false));
    (!not_said && answer.first() == Some(&0)).then_some(answer)
}
