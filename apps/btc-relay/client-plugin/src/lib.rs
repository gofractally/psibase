//! The Bitcoin relay's client plugin (`/client/client-plugin.wasm`).
//!
//! It keeps ONE thing, the relay's state as a page shows it
//! ([`api::Relay`]), and answers live queries of it
//! (gofractally/psibase#2583): whoever shows the relay's newest block (the
//! Bitcoin app's plugin does, beside the bridge) opens a query here and is
//! handed the first answer at once and the next whenever the state
//! changed. Nobody who shows it reads the relay again, follows the relay's
//! events, or keeps a timer.
//!
//! WHEN IT IS ANSWERED AGAIN, AND WHAT IS READ FOR IT. The relay's service
//! says its state WHOLE each time it changes (`btcrelay::ui::RelayUi`:
//! set up, a new newest block, another number of confirmations, stopped),
//! to everybody. The plugin follows those events for a signed-in account
//! and puts each in place of what it kept, WITH NO READ. The state is read
//! (from `btcrelay+1`, ../query) only when nothing is kept: the first time
//! a query selects it, and again after the subscription was lost and made
//! again (events may have been missed). While the node sends this plugin
//! no events (a visitor, or a node that does not), opening a query anew is
//! the one moment it is read again.
//!
//! An event of a block at or before the one the state was read at says
//! nothing new, and is dropped.
//!
//! A read that failed FAILS THE FIELD: it is null and its reason is among
//! the answer's errors. The failure is kept, and the read is made again
//! when a query is opened anew or the service says something.
//!
//! WHO MAY OPEN ONE: anybody, a view or another app's plugin. What is
//! answered is public (the relay's state is every node's to read), and
//! nothing here acts for an account.

pub use btcrelay_client_api as api;

mod queries;

use api::{ApiHandler, Relay};
use btcrelay::ui::RelayUi;
use psibase::UiEvents;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::{self as pcp, host, Error, Result, Signal};
pub use queries::RELAY_QUERY;
use serde::Deserialize;
use std::cell::{Cell, RefCell};

/// What is kept: the relay's state, or why it could not be read, and the
/// block it is as of (0: the node did not say).
#[derive(Clone)]
struct Kept {
    block: u32,
    value: std::result::Result<Relay, String>,
}

thread_local! {
    /// What a live query selects changed.
    static CHANGED: Signal = Signal::new();
    static KEPT: RefCell<Option<Kept>> = const { RefCell::new(None) };
    /// The node sends this plugin its service's events now.
    static FOLLOWED: Cell<bool> = const { Cell::new(false) };
    /// The newest block what is kept is known to be as of.
    static BLOCK: Cell<u32> = const { Cell::new(0) };
    /// How many times what is kept was replaced or dropped: a read that
    /// was on its way meanwhile is not put over what came after it was
    /// asked.
    static TURNS: Cell<u64> = const { Cell::new(0) };
    /// The one subscription is being kept.
    static LISTENING: Cell<bool> = const { Cell::new(false) };
    /// The read is on its way, and the word that it came back: a second
    /// query waits for it, and does not make it again.
    static READING: Cell<bool> = const { Cell::new(false) };
    static READ: Signal = Signal::new();
}

/// A new client: nothing is kept, followed or on its way. For this
/// crate's tests, which start more than one client on a thread.
#[doc(hidden)]
pub fn reset() {
    KEPT.with(|kept| *kept.borrow_mut() = None);
    FOLLOWED.with(|f| f.set(false));
    BLOCK.with(|b| b.set(0));
    TURNS.with(|t| t.set(0));
    LISTENING.with(|l| l.set(false));
    READING.with(|r| r.set(false));
}

fn tell() {
    CHANGED.with(Signal::notify_all);
}

fn turned() {
    TURNS.with(|t| t.set(t.get() + 1));
}

fn at_block(block: u32) {
    BLOCK.with(|b| b.set(b.get().max(block)));
}

/// What is kept is no longer known to be so: it is read again when a
/// query selects it.
fn forget() {
    KEPT.with(|kept| *kept.borrow_mut() = None);
    turned();
    tell();
}

// ---------------------------------------------------------------------------
// READING THE RELAY'S QUERY SERVICE
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct RawRelay {
    network: String,
    height: u32,
    time: u32,
    required: u32,
    paused: bool,
    reason: String,
}

#[derive(Deserialize)]
struct Data {
    relay: Option<RawRelay>,
}

#[derive(Deserialize)]
struct Answer {
    data: Option<Data>,
    errors: Option<serde_json::Value>,
}

/// What the query service's answer to [`RELAY_QUERY`] says. A relay that
/// is not set up is answered null: that is a state (`ready` false), not a
/// failure.
pub fn value_of(text: &str) -> Result<Relay> {
    let answer: Answer = serde_json::from_str(text)
        .map_err(|_| Error::new("the relay's answer could not be read"))?;
    match (answer.data, answer.errors) {
        (Some(data), None) => Ok(data.relay.map_or_else(Relay::default, |raw| Relay {
            ready: true,
            network: raw.network,
            height: raw.height,
            time: raw.time,
            required: raw.required,
            paused: raw.paused,
            reason: raw.reason,
        })),
        (_, errors) => Err(Error::new(format!(
            "the relay refused: {}",
            errors.unwrap_or_default()
        ))),
    }
}

/// Makes the read: the state and the block it was read at (0: the node
/// did not say).
async fn read() -> Result<(Relay, u32)> {
    let stamped = match host::read(RELAY_QUERY.to_string()).await {
        Ok(read) => read,
        // (A client without that service: the plain query, whose answer
        // says no block.)
        Err(e) if e.is_unknown_method() => psibase_client_plugin::stamp::Stamped {
            body: host::query(RELAY_QUERY.to_string()).await?.into_bytes(),
            block: None,
        },
        Err(e) => return Err(e),
    };
    let text = String::from_utf8(stamped.body)
        .map_err(|_| Error::new("the relay's answer could not be read"))?;
    Ok((value_of(&text)?, stamped.block.map_or(0, |block| block.number)))
}

// ---------------------------------------------------------------------------
// WHAT THE SERVICE SAYS
// ---------------------------------------------------------------------------

/// Puts a UI event of the service, of `block`, in place of what is kept.
/// Returns whether anything a query selects changed.
pub fn took(block: u32, type_bits: u64, data: &[u8]) -> bool {
    let Some(RelayUi::State {
        network,
        height,
        time,
        required,
        paused,
        reason,
    }) = RelayUi::decode(type_bits, data)
    else {
        // (An event of a newer service than this plugin knows: what is
        // kept may no longer be so.)
        forget();
        return false;
    };
    let said = Relay {
        ready: true,
        network: network.into_inner(),
        height,
        time,
        required,
        paused,
        reason: reason.into_inner(),
    };
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        match kept.as_ref() {
            // What was read at this block or a later one has it already.
            Some(Kept {
                block: read_at,
                value: Ok(_),
            }) if *read_at != 0 && *read_at >= block => false,
            Some(Kept { value: Ok(have), .. }) if *have == said => {
                *kept = Some(Kept {
                    block,
                    value: Ok(said),
                });
                false
            }
            _ => {
                *kept = Some(Kept {
                    block,
                    value: Ok(said),
                });
                turned();
                true
            }
        }
    })
}

// ---------------------------------------------------------------------------
// WHAT IS SELECTED
// ---------------------------------------------------------------------------

/// What one run of a query is answered from.
#[derive(Default)]
pub struct Root {
    /// This run selected the state, and it is not kept.
    needs: Cell<bool>,
}

// THE `///` LINES OF THE RESOLVER BELOW ARE PUBLISHED: its field's
// description for whoever reads this plugin's query schema.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The Bitcoin relay: whether it is set up on this network, the
    /// Bitcoin network it follows, the newest block of the chain it
    /// selected (its height and its own time), the confirmations a proof
    /// needs, and whether it is stopped. Anybody's to see. Answered again
    /// each time the relay takes a new newest block, and when it is set
    /// up, stopped or told another number of confirmations (the service
    /// says its state to everybody; no read).
    fn relay(&self) -> std::result::Result<Option<Relay>, String> {
        match KEPT.with(|kept| kept.borrow().as_ref().map(|k| k.value.clone())) {
            Some(Ok(relay)) => Ok(Some(relay)),
            Some(Err(why)) => Err(why),
            None => {
                self.needs.set(true);
                Ok(None)
            }
        }
    }
}

/// The most rounds of reading one answer takes: the state is read, and
/// read once more if the service said something while it was on its way.
const MAX_ROUNDS: usize = 6;

/// The read is on its way: no longer so when this is dropped (it came
/// back, or the query that made it was let go), and whoever waits for it
/// is told.
struct Reading;

impl Drop for Reading {
    fn drop(&mut self) {
        let _ = READING.try_with(|reading| reading.set(false));
        let _ = READ.try_with(Signal::notify_all);
    }
}

/// One answer of a live query: the query run over what is kept, which is
/// read first if it is not.
pub async fn evaluate(query: &[u8]) -> Result<Live> {
    for _ in 0..MAX_ROUNDS {
        let (answer, needs) = {
            let root = Root::default();
            let answer =
                psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
            (answer, root.needs.get())
        };
        if !needs {
            return Ok(Live {
                block: BLOCK.with(Cell::get),
                pending: false,
                followed: FOLLOWED.with(Cell::get),
                answer,
            });
        }
        // (Made before anything is asked: a read that comes back while
        // this is being decided is not missed.)
        let came_back = READ.with(Signal::wait);
        // Another open query is reading it: its answer is waited for.
        if READING.with(|reading| reading.replace(true)) {
            came_back.await;
            continue;
        }
        let _reading = Reading;
        let turns = TURNS.with(Cell::get);
        let read = read().await;
        // (The service said something, or what is kept was dropped, while
        // the read was on its way: what came after is not put under it.)
        if turns != TURNS.with(Cell::get) {
            continue;
        }
        let kept = match read {
            Ok((relay, block)) => {
                at_block(block);
                Kept {
                    block,
                    value: Ok(relay),
                }
            }
            Err(e) => Kept {
                block: 0,
                value: Err(e.text().to_string()),
            },
        };
        KEPT.with(|k| *k.borrow_mut() = Some(kept));
    }
    Err(Error::new("the relay's state could not be read"))
}

/// Serves the live query the running task was asked: see the module.
///
/// An item's `block` is the newest block the plugin knew of when this
/// answer was FIRST given: an answer that is the same as the one before
/// is the same item, and is not sent again because blocks went by.
pub async fn serve(query: Vec<u8>) -> Result<Live> {
    // OPENED (ANEW): a read that failed is made again (this is what a
    // view's "Try again" does; nothing else retries). While the node
    // sends no events, opening is also the one moment anything is read
    // again.
    let followed = FOLLOWED.with(Cell::get);
    let again = KEPT.with(|kept| {
        kept.borrow()
            .as_ref()
            .is_some_and(|k| k.value.is_err() || !followed)
    });
    if again {
        forget();
    }
    start();
    let changed = CHANGED.with(Signal::clone);
    let last: RefCell<Option<Live>> = RefCell::new(None);
    pcp::live::serve(&changed, || async {
        let mut item = evaluate(&query).await?;
        let mut last = last.borrow_mut();
        if let Some(was) = last.as_ref() {
            if (was.pending, was.followed, &was.answer)
                == (item.pending, item.followed, &item.answer)
            {
                item.block = was.block;
            }
        }
        *last = Some(item.clone());
        Ok(item)
    })
    .await
}

// ---------------------------------------------------------------------------
// THE SERVICE'S EVENTS
// ---------------------------------------------------------------------------

/// The type bits and the data of a UI event of the service in what a
/// subscriber is sent (a packed body: the service, the type, the data),
/// if that is what the body is: a UI event is the kind bit 56.
pub fn ui_event(body: &[u8]) -> Option<(u64, &[u8])> {
    let u16_at =
        |at: usize| Some(u16::from_le_bytes(body.get(at..at + 2)?.try_into().ok()?) as usize);
    if u16_at(0)? < 18 {
        return None;
    }
    let service = u64::from_le_bytes(body.get(2..10)?.try_into().ok()?);
    if psibase::AccountNumber::from_exact(&host::service()).ok().map(|s| s.value) != Some(service) {
        return None;
    }
    let ty = u64::from_le_bytes(body.get(10..18)?.try_into().ok()?);
    if ty & psibase::UI_EVENT_KIND_BIT == 0 {
        return None;
    }
    Some((ty & psibase::UI_EVENT_TYPE_BITS, body.get(2 + u16_at(18)?..)?))
}

fn followed(now: bool) {
    if FOLLOWED.with(|f| f.replace(now)) != now {
        tell();
    }
}

/// One subscription to the service as `user`: every event it is sent is
/// put in place of what is kept. Returns when the stream ends.
async fn listen(user: &str, again: bool) -> Result<()> {
    let mut updates = host::subscribe(RELAY_QUERY);
    let mut first = true;
    while let Some(update) = updates.next().await {
        let update = update?;
        // (Another account signed in: this subscription is the one before's.)
        if host::user() != user {
            return Ok(());
        }
        at_block(update.block);
        if std::mem::take(&mut first) {
            // FOLLOWED from here on. After a subscription that was lost,
            // events may have been missed: the state is read again.
            followed(true);
            if again {
                forget();
            }
        }
        let mut changed = false;
        for body in &update.events {
            if let Some((type_bits, data)) = ui_event(body) {
                changed |= took(update.block, type_bits, data);
            }
        }
        if changed {
            tell();
        }
    }
    Ok(())
}

/// Follows the service's events for as long as somebody is signed in:
/// subscribe, listen, and when the stream ends subscribe again (the host
/// holds the next subscription until the node can be asked; nothing here
/// pauses, and nothing here reads because time passed).
async fn follow() -> Result<()> {
    let mut again = false;
    loop {
        let user = host::user();
        if user.is_empty() {
            LISTENING.with(|l| l.set(false));
            followed(false);
            return Ok(());
        }
        let heard = listen(&user, again).await;
        // (The stream ended: nothing is sent until it is made again.)
        followed(false);
        again = true;
        if let Err(error) = heard {
            pcp::log(&format!("the relay's events are not being heard: {error}"));
            // Refused (the query is not this node's): nothing to listen
            // to until the next sign-in or the next query opened.
            if error.kind() == pcp::kind::REFUSED {
                LISTENING.with(|l| l.set(false));
                return Ok(());
            }
        }
    }
}

/// Starts following the service's events, once, where somebody is signed
/// in. A visitor follows nothing.
pub fn start() {
    if host::user().is_empty() {
        return;
    }
    if !LISTENING.with(|l| l.replace(true)) {
        pcp::spawn(follow());
    }
}

// ---------------------------------------------------------------------------
// THE INTERFACE
// ---------------------------------------------------------------------------

struct RelayPlugin;

impl ApiHandler for RelayPlugin {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // Another account: the service's events are followed for them.
        // (What is kept is public and stays.)
        start();
        Ok(())
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        serve(query).await
    }
}

psibase_client_plugin::export! {
    // (It answers live queries: a request answered more than once.)
    contract: 2,
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&RelayPlugin, &m.method, &m.body).await
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relay_that_is_not_set_up_is_a_state_and_a_refusal_is_a_failure() {
        assert_eq!(value_of(r#"{"data":{"relay":null}}"#).unwrap(), Relay::default());
        let relay = value_of(
            r#"{"data":{"relay":{"network":"regtest","height":14,"time":1700000000,"required":2,"paused":false,"reason":""}}}"#,
        )
        .unwrap();
        assert_eq!(
            (relay.ready, relay.network.as_str(), relay.height, relay.time, relay.required),
            (true, "regtest", 14, 1_700_000_000, 2)
        );
        assert!(value_of(r#"{"errors":[{"message":"no"}]}"#).is_err());
        assert!(value_of("not json").is_err());
    }
}
