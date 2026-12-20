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
//! Nothing here reads a clock or starts a timer.

use crate::engine::{self, hex};
use crate::{query, store};
use chat_core::Id;
use psibase_client_plugin::{self as pcp, host, live::Live, Result, Signal};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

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
}

/// What a query can select may be another now.
pub fn say() {
    let _ = CHANGED.try_with(Signal::notify_all);
}

/// A view was told to read a conversation again.
pub fn touched(conv: &Id) {
    MOVED.with(|moved| moved.borrow_mut().insert(*conv));
    say();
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

/// Serves the live query the running task was asked: an answer now, and
/// one more whenever it is another.
pub async fn serve(query: Vec<u8>) -> Result<Live> {
    let changed = CHANGED.with(Signal::clone);
    pcp::live::serve(&changed, || evaluate(&query)).await
}

/// One answer: the query run over what is held.
async fn evaluate(query: &[u8]) -> Result<Live> {
    let user = host::user();
    let limits = psio::graphql::Limits::default();
    let mut root = query::Root::new(user.clone(), None);
    let mut answer = psio::graphql::service::answer(&root, query, &limits);
    if root.wants_device.get() {
        // (`status`, where the seed is not open: the device's id is kept from the first unlock on, in
        // one row of this device's own table. It is read, and the query is run once more.)
        let device = pcp::Table::<store::Device>::new()
            .get(&user)
            .await?
            .map(|row| hex(&row.id))
            .unwrap_or_default();
        root = query::Root::new(user, Some(device));
        answer = psio::graphql::service::answer(&root, query, &limits);
    }
    Ok(Live {
        block: 0,
        pending: root.pending.get(),
        followed: FOLLOWED.get(),
        answer,
    })
}
