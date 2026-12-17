//! Live queries: one request answered again whenever what it reads changes.
//!
//! A plugin declares `fn live(query: Vec<u8>) -> Live;` in its interface.
//! `query` is the bytes of a prepared request (psio's `pql_query!`); the
//! `answer` of each item is the bytes of what the query selects. Neither is
//! read on the way: the plugin evaluates, the view reads the answer typed.
//!
//! The plugin's side is [`serve`]:
//!
//! ```ignore
//! async fn live(&self, query: Vec<u8>) -> Result<Live> {
//!     live::serve(&CHANGED, || async {
//!         Ok(Live { block: head(), pending: has_pending(), answer: evaluate(&query)? })
//!     })
//!     .await
//! }
//! ```
//!
//! and the module is exported with `contract: 2` (see `export!`): a client
//! carries more than one answer only between modules that say so.
//!
//! The asker's side is [`open`] (or the plugin's own typed proxy with
//! [`Streaming`](crate::Streaming)): a [`Stream`] of [`Live`]. Dropping the
//! stream withdraws the query: the plugin's task that serves it is dropped,
//! and with it whatever that task held open.

use crate::envelope::{CANCEL, HOST};
use crate::rt::{self, Incoming};
use crate::{Result, Signal, Stream};
use psio::pssz::Pssz;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::future::Future;

/// The method a live query is asked by.
pub const METHOD: &str = "live";

/// The most one item of a stream may be, packed. A larger one is not sent
/// ([`rt::next`] fails) and not carried (the client ends the stream).
pub const MAX_ITEM_BYTES: usize = 8 * 1024 * 1024;

/// One answer of a live query.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Live {
    /// The block the answer is as of.
    pub block: u32,
    /// The answer includes what the user did and the chain has not yet
    /// said: it is replaced when the chain does.
    pub pending: bool,
    /// What the query selects, packed.
    pub answer: Vec<u8>,
}

/// Serves the request the running task is serving as a stream: `evaluate`
/// is run and its result sent as the next item, now and again after every
/// `signal.notify_all()`. A change that is announced while an item is being
/// evaluated is answered by the item after it.
///
/// It returns only with the failure of `evaluate` or of sending (which ends
/// the stream with that failure). Otherwise it ends when the asker lets go:
/// the task is dropped where it waits.
pub async fn serve<T, F, Fut>(signal: &Signal, mut evaluate: F) -> Result<T>
where
    T: psio::pssz::PsszPack<Pssz>,
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T>>,
{
    loop {
        let changed = signal.wait();
        let item = evaluate().await?;
        rt::next(psio::to_pssz(&item))?;
        changed.await;
    }
}

/// Opens a live query on the plugin of `app`: its answers, as they come.
/// Dropped before its end, the query is withdrawn.
pub fn open(app: &str, query: Vec<u8>) -> Stream<Live> {
    Stream::of(
        rt::send_request(
            app,
            METHOD,
            psio::to_pssz(&(query,)),
            rt::DEFAULT_TIMEOUT_MS,
        ),
        psio::from_pssz::<Live>,
    )
}

/// What a module of contract 2 does with a message before its own
/// dispatcher sees it (`export!` calls this): the client's word that a
/// request this module is serving was withdrawn drops the tasks that serve
/// it. Whether the message was that.
pub fn withdrawn(message: &Incoming) -> bool {
    if message.from != HOST || message.method != CANCEL {
        return false;
    }
    if let Ok(request) = psio::from_pssz::<u64>(&message.body) {
        rt::stop_serving(request);
    }
    true
}
