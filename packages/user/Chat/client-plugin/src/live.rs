//! LIVE QUERIES (`live(query)`): WHEN an open query is answered again.
//! What it is answered from is [`crate::query`].
//!
//! ONE SIGNAL wakes every open query, and each is evaluated again; the
//! library sends an item only where the answer is another
//! (`psibase_client_plugin::live::serve`). It is notified:
//!
//! - wherever a view is told to read a conversation again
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
//! AN ACCOUNT IS SAID BY ITS NAME in every answer (`crate::names`). The
//! bytes of an item go to the view as they are, so nobody after this
//! plugin spells an account. A pass of the query writes each account by
//! the spelling the host gave; the hashed accounts it had none for are
//! asked of the host, all together, and the query is run again
//! ([`evaluate`]): NO ITEM IS SENT BEFORE THE HOST HAS ANSWERED, so a view
//! is never shown the text of a number and then the name. An account the
//! host has no name for is said by the text of its number, and is asked
//! again when the query is next evaluated.
//!
//! Nothing here reads a clock or starts a timer.

use crate::engine::{self, hex};
use crate::{names, query, store};
use chat_core::wire::Account;
use chat_core::Id;
use psibase_client_plugin::{self as pcp, host, live::Live, Error, Result, Signal};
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

/// One answer: the query run over what is held. A resolver cannot wait,
/// so what the query shows and is not in memory (a locked device's id, the
/// chunks of a conversation's lines, the spelling of a hashed account) is
/// noted by the resolver, read or asked for here, and the query is run
/// again, until a run lacks nothing.
async fn evaluate(query: &[u8], reader: &Rc<RefCell<query::Reader>>) -> Result<Live> {
    let user = host::user();
    let limits = psio::graphql::Limits::default();
    let mut device = None;
    // What this evaluation read for the query: each chunk once.
    let mut given: BTreeSet<(Id, u32)> = BTreeSet::new();
    // The hashed accounts this evaluation asked the host to spell: each once.
    let mut asked: BTreeSet<Account> = BTreeSet::new();
    // BEFORE ANYTHING IS READ: what was read of a conversation stands unless THAT conversation changed.
    reader.borrow_mut().look();
    loop {
        names::begin();
        let root = query::Root::new(user.clone(), device.clone(), reader.clone());
        let answer = psio::graphql::service::answer(&root, query, &limits);
        let chunks = root.wanted.take();
        let unnamed = names::wanted(&mut asked);
        if !root.wants_device.get() && chunks.is_empty() && unnamed.is_empty() {
            return Ok(Live {
                block: 0,
                pending: root.pending.get(),
                followed: FOLLOWED.get(),
                answer,
            });
        }
        // A PASS IS GIVEN WHAT IT LACKED AND WAS NOT GIVEN BEFORE: the device's row, once, each chunk, once,
        // and what the host says of each account, once (one it has no name for is not asked for again here,
        // and is no lack). A pass that lacks nothing but what an earlier one was given can be given nothing: the query
        // would be run for ever to the same end, so the evaluation ENDS, failing with words a view can show
        // (`STUCK`). Nothing counts the passes: as long as each is given something new the query is run again.
        let mut progress = false;
        if root.wants_device.get() && device.is_none() {
            // (`status`, where the seed is not open: the device's id is kept from the first unlock on, in
            // one row of this device's own table.)
            device = Some(
                pcp::Table::<store::Device>::new()
                    .get(&user)
                    .await?
                    .map(|row| hex(&row.id))
                    .unwrap_or_default(),
            );
            progress = true;
        }
        let chunks: Vec<(Id, u32)> = chunks
            .into_iter()
            .filter(|chunk| given.insert(*chunk))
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
        if !unnamed.is_empty() {
            // (All of one pass together: one call of the host for every 64.)
            names::learn(unnamed).await?;
            progress = true;
        }
        if !progress {
            return Err(Error::new(crate::api::live::STUCK));
        }
    }
}
