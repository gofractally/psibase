//! LIVE QUERIES (`live(query)`): WHEN an open query is answered again.
//! What it is answered from is [`crate::query`].
//!
//! ONE SIGNAL wakes every open query, and each is evaluated again; the
//! library sends an item only where the answer is another
//! (`psibase_client_plugin::live::serve`). It is notified:
//!
//! - wherever something of a conversation is another than it was
//!   (`engine::changed`, [`touched`]), which also notes the conversation
//!   for the lists' order;
//! - wherever a view is told that the status is another
//!   (`engine::status_changed`), when an account is signed in, and when
//!   somebody knocked ([`say`]);
//! - when the work that waits for a transaction is another count than it
//!   was ([`settled`]). That count changes in many places. Nearly all
//!   hold the engine's lock, so it is looked at where the lock is let go
//!   of; the three that do not look at it themselves (`engine::refused`,
//!   `engine::put_back`, and `engine::on_event` where another device of
//!   the account acknowledged);
//! - when the node begins or stops sending this plugin the service's
//!   events ([`following`]).
//!
//! WHILE THE NODE SENDS NO EVENTS (`followed` is false in every item)
//! nothing of others arrives by itself and nothing is read because time
//! passed: what came meanwhile is read when the person acts or navigates
//! (`opened`, `refresh`: `engine::refresh`), and what that brings is said
//! here as an event's would be.
//!
//! AN ACCOUNT IS SAID BY ITS NAME in every answer: the names every plugin
//! keeps (`psibase_client_plugin::names::kept`, gofractally/psibase#2880),
//! and no memory of this plugin's own. The bytes of an item go to the
//! view as they are, so nobody after this plugin spells an account. The
//! answer is worded with the names that are had; the accounts it had none
//! for are asked of the host, all together, and it is worded again
//! ([`evaluate`]): NO ITEM IS SENT BEFORE THE HOST HAS ANSWERED, so a view
//! is never shown the text of a number and then the name. An account the
//! host has no name for is said by the text of its number, and is asked
//! again when the query is next evaluated. A host that fails the asking
//! fails the answer, in its own words.
//!
//! Nothing here reads a clock or starts a timer.

use crate::api::live::TOO_MUCH;
use crate::engine::{self, hex};
use crate::query::Asked;
use crate::{query, store};
use chat_core::Id;
use psibase_client_plugin::live::{Live, MAX_ITEM_BYTES};
use psibase_client_plugin::names::kept;
use psibase_client_plugin::{self as pcp, host, Error, Result, Signal};
use psio::graphql::Limits;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

thread_local! {
    /// Notified whenever what a query can select may be another.
    static CHANGED: Signal = Signal::new();
    /// The conversations a view was told to read again since the lists
    /// were last put in order (`query::Lists::settle`).
    static MOVED: RefCell<BTreeSet<Id>> = const { RefCell::new(BTreeSet::new()) };
    /// How much work waited for a transaction when that was last looked at ([`settled`]).
    static WAITED: Cell<u32> = const { Cell::new(0) };
    /// The node sends this plugin the service's events now.
    static FOLLOWED: Cell<bool> = const { Cell::new(false) };
    /// How often a view was told to read each conversation again. What an
    /// open query read of a conversation's lines stands for as long as
    /// this is the count it was read at ([`query::Reader`]).
    static COUNTS: RefCell<BTreeMap<Id, u64>> = const { RefCell::new(BTreeMap::new()) };
}

/// What a query can select may be another now.
pub fn say() {
    let _ = CHANGED.try_with(Signal::notify_all);
}

/// A view was told to read a conversation again.
pub fn touched(conv: &Id) {
    MOVED.with(|moved| moved.borrow_mut().insert(*conv));
    COUNTS.with(|counts| *counts.borrow_mut().entry(*conv).or_default() += 1);
    say();
}

/// How often a view was told to read `conv` again.
pub fn count_of(conv: &Id) -> u64 {
    COUNTS.with(|counts| counts.borrow().get(conv).copied().unwrap_or(0))
}

/// The conversations that were touched since this was last asked.
pub fn moved() -> BTreeSet<Id> {
    MOVED.take()
}

/// The work that waits for a transaction may be another count: the
/// engine's lock was let go of, or the count was changed without it.
pub fn settled() {
    let Some(waits) = engine::waiting_now() else {
        return;
    };
    if WAITED.try_with(|waited| waited.replace(waits) != waits) == Ok(true) {
        say();
    }
}

/// The node sends this plugin the service's events (or no longer does).
pub fn following(now: bool) {
    if FOLLOWED.replace(now) != now {
        say();
    }
}

/// Whether the node sends this plugin the service's events now.
pub fn followed() -> bool {
    FOLLOWED.get()
}

/// Serves the live query the running task was asked: an answer now, and
/// one more whenever it is another.
pub async fn serve(query: Vec<u8>) -> Result<Live> {
    let changed = CHANGED.with(Signal::clone);
    // (What this query read of the store, kept for as long as it is open.)
    let reader = Rc::new(RefCell::new(query::Reader::default()));
    pcp::live::serve(&changed, || evaluate(&query, &reader)).await
}

/// What an item is beside its answer, packed.
fn head() -> usize {
    psio::to_pssz(&Live::default()).len()
}

/// Whether an answer is more than one item carries. (The dispatcher stops
/// writing where it has more, and says so.)
fn too_large(answer: &[u8]) -> bool {
    let stopped = answer.split_first().is_some_and(|(refusal, why)| {
        *refusal == 1 && why == psio::graphql::exec::TOO_LARGE.0.as_bytes()
    });
    stopped || answer.len() > MAX_ITEM_BYTES - head()
}

/// The fields of a query, the one with the largest answer LAST: how much
/// each is of the answer is measured, by answering it alone.
fn by_size(
    query: &[u8],
    user: &str,
    device: &Option<String>,
    reader: &Rc<RefCell<query::Reader>>,
    fields: BTreeSet<Asked>,
) -> Vec<Asked> {
    let whole = Limits {
        max_response_bytes: usize::MAX,
        ..Limits::default()
    };
    let mut sized: Vec<(usize, Asked)> = fields
        .into_iter()
        .map(|one| {
            let root = query::Root::only(
                user.to_string(),
                device.clone(),
                reader.clone(),
                one.clone(),
            );
            (
                psio::graphql::service::answer(&root, query, &whole).len(),
                one,
            )
        })
        .collect();
    // (By size, then by the field itself: the same order whenever it is asked.)
    sized.sort();
    sized.into_iter().map(|(_, one)| one).collect()
}

/// One answer: the query run over what is held, every account in it said
/// by its name.
///
/// THE NAMES are the shared module's to have ([`kept::worded`]): the answer
/// is worded with those that are had ([`worded_once`]), the host is asked
/// for the accounts that had none, all of one wording together, and the
/// answer is worded again. An account is asked for once in one
/// evaluation: one the host has no name for is said by the text of its
/// number. What was read of the store for one wording stands for the next.
async fn evaluate(query: &[u8], reader: &Rc<RefCell<query::Reader>>) -> Result<Live> {
    let user = host::user();
    // What this evaluation read for the query: the device's row, once, and each chunk, once.
    let device: RefCell<Option<String>> = RefCell::new(None);
    let given: RefCell<BTreeSet<(Id, u32)>> = RefCell::new(BTreeSet::new());
    // BEFORE ANYTHING IS READ: what was read of a conversation stands unless THAT conversation changed.
    reader.borrow_mut().look();
    kept::worded(|| worded_once(query, &user, reader, &device, &given))
        .await?
        // (No field was left to fail: what is always answered is too large alone. It is said only of
        // the wording that is sent, never of one that still had names to ask for.)
        .ok_or_else(|| Error::new(TOO_MUCH))
}

/// THE ANSWER WORDED ONCE, with the names that are had now. A resolver
/// cannot wait, so what the query shows and is not in memory (a locked
/// device's id, the chunks of a conversation's lines) is noted by the
/// resolver, read here, and the query is run again, until a run lacks
/// nothing.
///
/// AN ANSWER THAT IS MORE THAN ONE ITEM CARRIES is never sent, and never
/// cut: the field whose answer is the largest fails with [`TOO_MUCH`],
/// then the next largest, until what is left fits. The other fields are
/// answered whole. How large a field is depends on how its accounts are
/// said, so it is measured anew by each wording. None: no field is left to
/// fail, and what is always answered is too large alone.
async fn worded_once(
    query: &[u8],
    user: &str,
    reader: &Rc<RefCell<query::Reader>>,
    device: &RefCell<Option<String>>,
    given: &RefCell<BTreeSet<(Id, u32)>>,
) -> Result<Option<Live>> {
    let limits = Limits {
        max_response_bytes: MAX_ITEM_BYTES,
        ..Limits::default()
    };
    let whole = Limits {
        max_response_bytes: usize::MAX,
        ..Limits::default()
    };
    // The fields that fail since the answer is too large with them, and those that can still be made
    // to (the largest last).
    let mut refused: BTreeSet<Asked> = BTreeSet::new();
    let mut largest: Option<Vec<Asked>> = None;
    loop {
        let had = device.borrow().clone();
        let root = query::Root::new(
            user.to_string(),
            had.clone(),
            reader.clone(),
            refused.clone(),
        );
        let answer = psio::graphql::service::answer(&root, query, &limits);
        let mut wants_device = root.wants_device.get();
        let mut chunks = root.wanted.take();
        if !wants_device && chunks.is_empty() {
            if !too_large(&answer) {
                return Ok(Some(Live {
                    block: 0,
                    pending: root.pending.get(),
                    followed: FOLLOWED.get(),
                    answer,
                }));
            }
            if largest.is_none() {
                // (Where the dispatcher stopped, the fields after that were not asked for: all of
                // them once, and what they lack is read before anything is measured.)
                let all = query::Root::new(
                    user.to_string(),
                    had.clone(),
                    reader.clone(),
                    BTreeSet::new(),
                );
                psio::graphql::service::answer(&all, query, &whole);
                wants_device = all.wants_device.get();
                chunks = all.wanted.take();
                if !wants_device && chunks.is_empty() {
                    largest = Some(by_size(query, user, &had, reader, all.asked.take()));
                }
            }
            if let Some(largest) = largest.as_mut() {
                match largest.pop() {
                    Some(field) => refused.insert(field),
                    None => return Ok(None),
                };
                continue;
            }
        }
        // A PASS IS GIVEN WHAT IT LACKED AND WAS NOT GIVEN BEFORE: the device's row, once, and each chunk,
        // once. A pass that lacks nothing but what an earlier one was given can be given nothing: the query
        // would be run for ever to the same end, so the evaluation ENDS, failing with words a view can show
        // (`STUCK`). Nothing counts the passes: as long as each is given something new the query is run again.
        let mut progress = false;
        if wants_device && had.is_none() {
            // (`status`, where the seed is not open: the device's id is kept from the first unlock on, in
            // one row of this device's own table.)
            let id = pcp::Table::<store::Device>::new()
                .get(&user.to_string())
                .await?
                .map(|row| hex(&row.id))
                .unwrap_or_default();
            *device.borrow_mut() = Some(id);
            progress = true;
        }
        let chunks: Vec<(Id, u32)> = chunks
            .into_iter()
            .filter(|chunk| given.borrow_mut().insert(*chunk))
            .collect();
        if !chunks.is_empty() {
            let identity = engine::identity()?;
            for (conv, n) in chunks {
                // (With the count its conversation stands at NOW, before the store is asked: a change
                // that comes while it is read makes what was read old, and the evaluation after this
                // one, which that change asks for, reads it again.)
                let count = count_of(&conv);
                let chunk = engine::read_chunk(&identity, &conv, n).await?;
                reader.borrow_mut().keep(conv, count, n, chunk);
            }
            progress = true;
        }
        if !progress {
            return Err(Error::new(crate::api::live::STUCK));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_is_its_answer_and_a_head_of_one_size() {
        for size in [0usize, 1, 1000] {
            let item = Live {
                block: 7,
                pending: true,
                followed: true,
                answer: vec![9; size],
            };
            assert_eq!(psio::to_pssz(&item).len(), head() + size);
        }
    }
}
