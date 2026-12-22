//! The Ethereum relay's client plugin (`/client/client-plugin.wasm`).
//!
//! It keeps ONE thing, the relay as a page shows it: its state
//! ([`api::Relay`]) and the execution headers it took last
//! ([`api::Header`], at most [`WINDOW`]). It answers live queries of them
//! (gofractally/psibase#2583): whoever shows the relay's finality (the
//! Ethereum bridge's plugin will, beside the bridge) opens a query here
//! and is handed the first answer at once and the next whenever it
//! changed. Nobody who shows it reads the relay again, follows the relay's
//! events, or keeps a timer.
//!
//! WHEN IT IS ANSWERED AGAIN, AND WHAT IS READ FOR IT. The relay's service
//! says its state WHOLE each time it changes (`ethrelay::ui::RelayUi`:
//! set up, finality moved on, a header more held, stopped) and EACH HEADER
//! as it takes it, to everybody. The plugin follows those events for a
//! signed-in account and puts each in place in what it kept, WITH NO READ.
//! The relay is read (from `ethrelay+1`, ../query: one read, the state and
//! the headers) only when nothing is kept: the first time a query selects
//! it, and again after the subscription was lost and made again (events
//! may have been missed). While the node sends this plugin no events (a
//! visitor, or a node that does not), opening a query anew is the one
//! moment it is read again.
//!
//! An event of a block at or before the one the relay was READ at says
//! nothing new, and is dropped. (Events of one block are each taken: an
//! action says its header and then the state.)
//!
//! A read that failed FAILS THE FIELD: it is null and its reason is among
//! the answer's errors. The failure is kept, and the read is made again
//! when a query is opened anew or the service says something.
//!
//! WHO MAY OPEN ONE: anybody, a view or another app's plugin. What is
//! answered is public (the relay's state is every node's to read), and
//! nothing here acts for an account.
//!
//! IT ALSO ATTACHES A PROOF to a transaction another app's plugin opened
//! (`attach`, gofractally/psibase#2954): the evidence for the relay's own
//! validator, which a client's host takes from this plugin and from no
//! other. It adds no action and sends nothing of its own; see
//! [`claim_of`] for what it refuses first.

pub use ethrelay_client_api as api;

mod queries;

use api::{ApiHandler, Header, Relay};
use ethrelay::ui::RelayUi;
use psibase::UiEvents;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::{self as pcp, host, Error, Result, Signal};
pub use queries::RELAY_QUERY;
use std::cell::{Cell, RefCell};

/// The most headers kept, and answered: the ones the relay took last.
pub const WINDOW: usize = 100;

/// The most bytes of a fact's text that `attach` takes (the bound the
/// Ethereum bridge's plugin holds a fact to before it hands one over).
pub const MAX_FACT: usize = 32_768;

/// WHAT `attach` ATTACHES FOR A FACT AND ITS WITNESS: the claim, which is
/// the fact's commitment by the code the relay's validator and every
/// service that looks for the claim use (`ethrelay_core::Fact`). Refused,
/// in words, before anything is attached: a fact or a witness over its
/// bound; text that is not a fact of the relay's, or bytes that are not a
/// witness of the relay's (each read whole, with no member it does not
/// know); a witness that is not of the fact's kind. WHETHER THE WITNESS
/// PROVES THE FACT IS NOT LOOKED AT HERE: that is the validator's work, on
/// the chain, and a transaction whose evidence fails it is refused there.
pub fn claim_of(fact: &str, witness: &[u8]) -> Result<Vec<u8>> {
    use ethrelay_core::{Fact, Witness};
    if fact.len() > MAX_FACT {
        return Err(Error::new(format!(
            "a fact is at most {MAX_FACT} bytes: this one is {}",
            fact.len()
        )));
    }
    if witness.len() > ethrelay_core::MAX_WITNESS {
        return Err(Error::new(format!(
            "a witness is at most {} bytes: this one is {}",
            ethrelay_core::MAX_WITNESS,
            witness.len()
        )));
    }
    let fact: Fact = serde_json::from_str(fact)
        .map_err(|e| Error::new(format!("this is not a fact of the relay's: {e}")))?;
    let witness: Witness = serde_json::from_slice(witness)
        .map_err(|e| Error::new(format!("this is not a witness of the relay's: {e}")))?;
    let one_kind = matches!(
        (&fact, &witness),
        (Fact::Bootstrap(_), Witness::Bootstrap(_))
            | (Fact::Update(_), Witness::Update(_))
            | (Fact::Header(_), Witness::Header(_))
            | (Fact::Receipt(_), Witness::Receipt(_))
            | (Fact::Account(_), Witness::Account(_))
    );
    if !one_kind {
        return Err(Error::new("the witness is not of the fact's kind"));
    }
    Ok(fact.commitment().to_vec())
}

/// An execution header of the relay's as it is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub number: u64,
    pub hash: String,
}

/// The relay as it is kept: its state, and the headers it took last, the
/// newest taken first (at most [`WINDOW`], and no more than the relay
/// itself holds).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub relay: Relay,
    pub blocks: Vec<Block>,
}

/// What is kept: the relay, or why it could not be read, and the block it
/// was READ at (0: the node did not say). What the service said since is
/// in it; an event of that block or an earlier one is in it already.
#[derive(Clone)]
struct Kept {
    read_at: u32,
    value: std::result::Result<Shown, String>,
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

/// How many headers are kept of a relay: the newest [`WINDOW`] taken, and
/// no more than the relay itself holds (with `capacity` held, each header
/// it takes puts the oldest taken out). A relay that is not set up says
/// no capacity yet.
fn room(relay: &Relay) -> usize {
    if relay.ready {
        WINDOW.min(relay.capacity as usize)
    } else {
        WINDOW
    }
}

/// What the query service's answer to [`RELAY_QUERY`] says. A relay that
/// is not set up is answered null: that is a state (`ready` false), not a
/// failure.
pub fn value_of(text: &str) -> Result<Shown> {
    let data = queries::data_of(text).map_err(Error::new)?;
    let relay = data.relay.map_or_else(Relay::default, |raw| Relay {
        ready: true,
        network: raw.network,
        slot: raw.slot,
        root: raw.root,
        time: raw.time,
        period: raw.period,
        kept: raw.kept,
        capacity: raw.capacity,
        stale_at: raw.stale_at,
        expires_at: raw.expires_at,
        paused: raw.paused,
        reason: raw.reason,
    });
    // (As answered: the newest taken first.)
    let mut blocks: Vec<Block> = data
        .headers
        .into_iter()
        .map(|raw| Block {
            number: raw.number,
            hash: raw.hash,
        })
        .collect();
    blocks.truncate(room(&relay));
    Ok(Shown { relay, blocks })
}

/// Makes the read: the relay and the block it was read at (0: the node
/// did not say).
async fn read() -> Result<(Shown, u32)> {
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
    Ok((
        value_of(&text)?,
        stamped.block.map_or(0, |block| block.number),
    ))
}

// ---------------------------------------------------------------------------
// WHAT THE SERVICE SAYS
// ---------------------------------------------------------------------------

/// What an event did to what is kept.
enum Took {
    /// Nothing a query selects changed.
    Nothing,
    /// What is kept is now otherwise.
    Changed,
    /// What is kept is no longer known to be so: it is read again.
    Unknown,
}

/// Puts what a UI event says in its place in `have`.
fn put(have: &mut Shown, event: RelayUi) -> Took {
    match event {
        // THE RELAY, WHOLE. (Set up since it was read, too: the one header
        // `init` takes was said before this.)
        RelayUi::State {
            network,
            slot,
            root,
            time,
            period,
            kept,
            capacity,
            stale_at,
            expires_at,
            paused,
            reason,
        } => {
            let said = Relay {
                ready: true,
                network: network.into_inner(),
                slot,
                root: root.into_inner(),
                time,
                period,
                kept,
                capacity,
                stale_at,
                expires_at,
                paused,
                reason: reason.into_inner(),
            };
            let before = have.blocks.len();
            have.blocks.truncate(room(&said));
            if have.relay == said && have.blocks.len() == before {
                return Took::Nothing;
            }
            have.relay = said;
            Took::Changed
        }
        // A HEADER THE RELAY TOOK: the newest taken, so the first. The
        // oldest kept leaves when there is no room for it: the relay put
        // it out, or it is no longer among the newest.
        RelayUi::Header { number, hash } => {
            let said = Block {
                number,
                hash: hash.into_inner(),
            };
            if have.blocks.first() == Some(&said) {
                return Took::Nothing;
            }
            have.blocks.retain(|block| block.hash != said.hash);
            have.blocks.insert(0, said);
            have.blocks.truncate(room(&have.relay));
            Took::Changed
        }
        // THE RELAY'S FORK SCHEDULE: nothing a query here selects (the
        // schema has no schedule). What is kept stays as it is, and stays
        // known: this is an event the plugin knows, not one of a newer
        // service (`took`).
        RelayUi::Forks { .. } => Took::Nothing,
    }
}

/// Puts a UI event of the service, of `block`, in its place in what is
/// kept. Returns whether anything a query selects changed.
pub fn took(block: u32, type_bits: u64, data: &[u8]) -> bool {
    let Some(event) = RelayUi::decode(type_bits, data) else {
        // (An event of a newer service than this plugin knows: what is
        // kept may no longer be so.)
        forget();
        return false;
    };
    let took = KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        match kept.as_mut() {
            // What was read at this block or a later one has it already.
            Some(Kept {
                read_at,
                value: Ok(_),
            }) if *read_at != 0 && *read_at >= block => Took::Nothing,
            Some(Kept {
                value: Ok(have), ..
            }) => put(have, event),
            // A read that failed is made again when the service says
            // something; and with nothing kept, a read on its way may be
            // from before this: it is not put over what came after.
            Some(Kept { value: Err(_), .. }) | None => Took::Unknown,
        }
    });
    match took {
        Took::Nothing => false,
        Took::Changed => {
            turned();
            true
        }
        Took::Unknown => {
            forget();
            false
        }
    }
}

// ---------------------------------------------------------------------------
// WHAT IS SELECTED
// ---------------------------------------------------------------------------

/// What one run of a query is answered from.
#[derive(Default)]
pub struct Root {
    /// This run selected the relay, and it is not kept.
    needs: Cell<bool>,
}

impl Root {
    /// What is kept, or why it could not be read; none (and this run
    /// needs it read) where nothing is kept.
    fn kept(&self) -> std::result::Result<Option<Shown>, String> {
        match KEPT.with(|kept| kept.borrow().as_ref().map(|k| k.value.clone())) {
            Some(Ok(shown)) => Ok(Some(shown)),
            Some(Err(why)) => Err(why),
            None => {
                self.needs.set(true);
                Ok(None)
            }
        }
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each field's
// description for whoever reads this plugin's query schema.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The Ethereum relay: whether it is set up on this network, which
    /// Ethereum network it follows, the beacon block it holds as final
    /// (its slot, its root, the slot's time), its sync-committee period,
    /// how many execution headers it holds of how many at most, when it
    /// goes stale and when it can no longer be moved on, and whether it
    /// is stopped. Anybody's to see. Answered again each time finality
    /// moves on, and when the relay is set up, takes a header or stops
    /// (the service says its state to everybody; no read).
    fn relay(&self) -> std::result::Result<Option<Relay>, String> {
        Ok(self.kept()?.map(|shown| shown.relay))
    }

    /// The execution headers the relay took last, the newest taken
    /// first: at most 100, and no more than the relay holds. Each with
    /// its block's number and hash. A header proven final is taken with
    /// the finality that proves it; the parent of a held header is taken
    /// when somebody brings it. Anybody's to see. Answered again as the
    /// relay takes each header (the service says each to everybody; no
    /// read).
    fn headers(&self) -> std::result::Result<Vec<Header>, String> {
        let Some(shown) = self.kept()? else {
            return Ok(Vec::new());
        };
        Ok(shown
            .blocks
            .into_iter()
            .map(|block| Header {
                number: block.number,
                hash: block.hash,
            })
            .collect())
    }
}

/// The most rounds of reading one answer takes: the relay is read, and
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
            Ok((shown, block)) => {
                at_block(block);
                Kept {
                    read_at: block,
                    value: Ok(shown),
                }
            }
            Err(e) => Kept {
                read_at: 0,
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
    if psibase::AccountNumber::from_exact(&host::service())
        .ok()
        .map(|s| s.value)
        != Some(service)
    {
        return None;
    }
    let ty = u64::from_le_bytes(body.get(10..18)?.try_into().ok()?);
    if ty & psibase::UI_EVENT_KIND_BIT == 0 {
        return None;
    }
    Some((
        ty & psibase::UI_EVENT_TYPE_BITS,
        body.get(2 + u16_at(18)?..)?,
    ))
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

    async fn attach(&self, tx: u64, fact: String, witness: Vec<u8>) -> Result<Vec<u8>> {
        // Read first: what is not the relay's is refused before the host
        // is asked anything.
        let claim = claim_of(&fact, &witness)?;
        // The evidence goes on the caller's transaction IN THE RELAY'S
        // NAME: the claim, for the relay's own validator, with the proof
        // as it was handed over (the validator reads those bytes). The
        // host refuses it unless this call serves a request the
        // transaction's opener made, and holds the transaction's bounds.
        host::join_transaction(tx)
            .evidence(api::VALIDATOR, claim.clone(), witness)
            .await?;
        Ok(claim)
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

    const SET_UP: &str = r#"{"data":{"relay":{"network":"0101","slot":"9020","root":"42d9","time":1700108240,"period":"1","kept":3,"capacity":2,"staleAt":"1700111324","expiresAt":"1700796380","paused":false,"reason":""},"headers":[{"number":"2","hash":"e446"},{"number":3,"hash":"48b8"},{"number":"1","hash":"3ac6"}]},"errors":[]}"#;

    #[test]
    fn a_relay_that_is_not_set_up_is_a_state_and_a_refusal_is_a_failure() {
        assert_eq!(
            value_of(r#"{"data":{"relay":null,"headers":[]}}"#).unwrap(),
            Shown::default()
        );
        let shown = value_of(SET_UP).unwrap();
        let relay = &shown.relay;
        // A 64-bit number is read as a number and as its digits.
        assert_eq!(
            (
                relay.ready,
                relay.network.as_str(),
                relay.slot,
                relay.root.as_str(),
                relay.time,
                relay.period,
                relay.kept,
                relay.capacity,
                relay.stale_at,
                relay.expires_at,
                relay.paused
            ),
            (
                true,
                "0101",
                9020,
                "42d9",
                1_700_108_240,
                1,
                3,
                2,
                1_700_111_324,
                1_700_796_380,
                false
            )
        );
        assert!(value_of(r#"{"errors":[{"message":"no"}]}"#).is_err());
        assert!(value_of("not json").is_err());
    }

    /// THE RELAY SAYS ITS FORK SCHEDULE when its own account changes the
    /// forks still ahead (`setForks`). No query here selects a schedule,
    /// so what is kept stays as it is and stays known.
    ///
    /// The faults this catches: the event read as one of a newer service
    /// (what is kept would be dropped and read again each time); what is
    /// kept changed by it.
    #[test]
    fn a_change_of_the_fork_schedule_changes_nothing_that_is_shown() {
        let said = RelayUi::Forks {
            network_hash: psio::pssz::BoundedString::try_from_string("ab".repeat(32)).unwrap(),
            forks: psio::pssz::BoundedList(vec![
                ethrelay::Fork {
                    epoch: 0,
                    version: [5, 0, 0, 0],
                    layout: ethrelay::ForkLayout::Electra,
                },
                ethrelay::Fork {
                    epoch: 282,
                    version: [7, 0, 0, 0],
                    layout: ethrelay::ForkLayout::Gloas,
                },
            ]),
        };
        // It is read as the event it is, by the reader `took` uses.
        let type_bits = 1u64 << said.ui_event_bit();
        assert_eq!(
            RelayUi::decode(type_bits, &said.clone().into_data()),
            Some(said.clone())
        );
        let mut have = value_of(SET_UP).unwrap();
        let before = have.clone();
        assert!(matches!(put(&mut have, said), Took::Nothing));
        assert_eq!(have, before);
    }

    #[test]
    fn the_headers_are_kept_as_answered_and_no_more_than_the_relay_holds() {
        // As answered (the newest taken first, whatever its number), and
        // only as many as the relay says it can hold.
        let shown = value_of(SET_UP).unwrap();
        assert_eq!(
            shown
                .blocks
                .iter()
                .map(|b| (b.number, b.hash.as_str()))
                .collect::<Vec<_>>(),
            [(2, "e446"), (3, "48b8")]
        );
        // A header said: the first, and the oldest kept leaves.
        let mut have = shown;
        let said = RelayUi::Header {
            number: 7,
            hash: psio::pssz::BoundedString::try_from_string("77".to_string()).unwrap(),
        };
        assert!(matches!(put(&mut have, said.clone()), Took::Changed));
        assert_eq!(
            have.blocks.iter().map(|b| b.number).collect::<Vec<_>>(),
            [7, 2]
        );
        // Said again as it is: nothing new.
        assert!(matches!(put(&mut have, said), Took::Nothing));
        // Never more than the window, however much the relay holds.
        have.relay.capacity = 8192;
        for number in 0..150u64 {
            let said = RelayUi::Header {
                number,
                hash: psio::pssz::BoundedString::try_from_string(format!("{number:064x}")).unwrap(),
            };
            put(&mut have, said);
        }
        assert_eq!(have.blocks.len(), WINDOW);
        assert_eq!(
            (have.blocks[0].number, have.blocks[WINDOW - 1].number),
            (149, 50)
        );
    }
}
