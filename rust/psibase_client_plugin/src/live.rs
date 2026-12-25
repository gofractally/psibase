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
//!         Ok(Live { block: head(), pending: has_pending(), followed: followed(), answer: evaluate(&query)? })
//!     })
//!     .await
//! }
//! ```
//!
//! and the module is exported with `contract: 2` (see `export!`): a client
//! carries more than one answer only between modules that say so.
//!
//! The asker's side is [`watch`] (a view: every answer is handed to a
//! closure, for as long as the [`Watch`] is kept) or [`open`] (a task that
//! reads a [`Stream`] of [`Live`] itself). Letting go of either withdraws
//! the query: the plugin's task that serves it is dropped, and with it
//! whatever that task held open.

// (Every function here that is not generic is `inline`: it is built only
// into a module that uses it.)

use crate::envelope::{CANCEL, HOST};
use crate::rt::{self, Incoming};
use crate::{Result, Signal, Stream};
use psio::pssz::Pssz;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::future::Future;
use std::pin::Pin;
use std::task::Poll;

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
    /// true: the node pushes this plugin its events, so changes by others
    /// arrive by themselves; false: the answer is as of the last action or
    /// navigation.
    pub followed: bool,
    /// What the query selects, packed.
    pub answer: Vec<u8>,
}

/// Serves the request the running task is serving as a stream: `evaluate`
/// is run now and again after every `signal.notify_all()`, and its result
/// is sent as the next item when its packed bytes differ from those of the
/// item sent last for this request (the first is always sent). What was
/// announced and changed nothing this query reads is not said again; a
/// value that returns to an earlier one is sent, since only the item sent
/// last is compared with. A change that is announced while an item is being
/// evaluated is answered by the item after it.
///
/// `evaluate` is run again, too, when the HOST says that one of the
/// module's kept tables changed under it (another instance of the plugin
/// wrote it: see [`crate::table`]), after the module's own `table_changed`
/// took the change in. A query that reads its tables each time needs
/// nothing more to show another tab's write.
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
    let mut last: Option<Vec<u8>> = None;
    loop {
        let mut changed = signal.wait();
        let mut under = crate::table::told();
        let item = psio::to_pssz(&evaluate().await?);
        if last.as_ref() != Some(&item) {
            rt::next(item.clone())?;
            last = Some(item);
        }
        // The module's own announcement, or the host's word that a kept
        // table changed under it: whichever comes first.
        std::future::poll_fn(|cx| {
            let own = Pin::new(&mut changed).poll(cx).is_ready();
            let host = Pin::new(&mut under).poll(cx).is_ready();
            match own || host {
                true => Poll::Ready(()),
                false => Poll::Pending,
            }
        })
        .await;
    }
}

/// Opens a live query on the plugin of `app`: its answers, as they come.
/// Dropped before its end, the query is withdrawn.
#[inline]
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

/// A live query that is kept open: see [`watch`]. Dropped, the query is
/// withdrawn and `each` is not called again.
#[must_use = "the query is withdrawn when this is dropped"]
pub struct Watch(Signal);

impl Drop for Watch {
    #[inline]
    fn drop(&mut self) {
        self.0.notify_all();
    }
}

/// Opens a live query on the plugin of `app` and hands every answer to
/// `each` as it comes, in a task of its own: `Ok` for an answer; `Err`,
/// once, if the query ends without having been withdrawn (the plugin's
/// failure, the client's, or the plugin ended it), and nothing after.
///
/// A view keeps the [`Watch`] for as long as it shows the answer.
pub fn watch(app: &str, query: Vec<u8>, mut each: impl FnMut(Result<Live>) + 'static) -> Watch {
    let closed = Signal::new();
    let mut gone = closed.wait();
    let mut stream = open(app, query);
    rt::spawn(async move {
        loop {
            let item = std::future::poll_fn(|cx| {
                if Pin::new(&mut gone).poll(cx).is_ready() {
                    return Poll::Ready(None);
                }
                let mut next = stream.next();
                Pin::new(&mut next).poll(cx).map(Some)
            })
            .await;
            match item {
                // Let go of: the stream is dropped here, which says so.
                None => return Ok(()),
                Some(Some(Ok(live))) => each(Ok(live)),
                Some(Some(Err(error))) => {
                    each(Err(error));
                    return Ok(());
                }
                Some(None) => {
                    each(Err(crate::Error::new("the query ended")));
                    return Ok(());
                }
            }
        }
    });
    Watch(closed)
}

/// What a module of contract 2 does with a message before its own
/// dispatcher sees it (`export!` calls this): the client's word that a
/// request this module is serving was withdrawn drops the tasks that serve
/// it. Whether the message was that.
#[inline]
pub fn withdrawn(message: &Incoming) -> bool {
    if message.from != HOST || message.method != CANCEL {
        return false;
    }
    if let Ok(request) = psio::from_pssz::<u64>(&message.body) {
        rt::stop_serving(request);
    }
    true
}
