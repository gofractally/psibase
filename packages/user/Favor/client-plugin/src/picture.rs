//! The plugin's picture of Favor: what the signed-in account has there,
//! held in the plugin's own memory, and what the person did here that the
//! chain has not yet said. Every answer of a live query is made from it.
//! It is built as it is asked about and gone with the instance: nothing
//! of it is kept anywhere else.
//!
//! WHAT IS HELD, in four parts ([`Part`]): the account's ties; its
//! receiving setting and whether quotes can be sealed; its requests; the
//! newest part of its history. An account is held by its NUMBER, a unit
//! by its code, an amount as a whole number, a request by its 32 bytes.
//! The chain's time is not held: it changes with every block and no event
//! says it. It is ASKED FOR WITH THE REQUESTS, in the same query, each
//! time they are read from the node, and used once: the secrets this
//! device keeps of requests that have run out by it are erased
//! (`crate::Kept`). The device's clock is never asked.
//!
//! HOW IT LEARNS OF A CHANGE.
//! - A part is READ from the node when a query first selects it, whole
//!   (the ties and the requests a page at a time, up to a bound).
//! - FOLLOWED: the service says every change to exactly the accounts it
//!   changed something for (`favor_core::ui::FavorUi`). While a live query
//!   is open the plugin keeps ONE subscription to its service; an event is
//!   folded into the part it is about ([`State::apply`]) and the open
//!   queries are answered again. NOTHING IS READ AFTER AN EVENT. An event
//!   about a tie that is not held, or a part that is not held, is dropped.
//! - The person's own (extending good will, the receiving setting, a
//!   request made or withdrawn, a favor returned): at once, as a PENDING
//!   change laid over what is held where an answer is made; when the
//!   chain's own word of it arrives (its event, or a read of the part made
//!   after it was applied) the change is taken off; if the chain refuses,
//!   it is dropped and what was held shows again.
//! - NOT FOLLOWED (the node has no place for another subscriber, the
//!   connection was lost and is not yet back): nothing is read as time
//!   passes. What a query selects is read when the query is opened, and
//!   once after a change of the person's own was applied. Every answer of
//!   a live query says which of the two it is (`Live::followed`).
//!
//! WHAT MOVED IS ADDED ONCE. `Recorded` and `Returned` carry what moved,
//! not how a tie stands, so each is put into a tie exactly once:
//! - a tie that was read is as of the block it was read at, and takes the
//!   events of later blocks only ([`Tie::events_from`]);
//! - while a part is being read, the events about it wait
//!   ([`State::waiting`]) and are folded into what the read brought, those
//!   of later blocks than the read's;
//! - an answer of the node that is of an earlier block than an event
//!   already folded into the part is not taken: the part is read again;
//! - what is held is not kept across a break of the subscription: when
//!   following begins (again), every part that may have missed an event,
//!   or that events were folded into before, is read once.
//!
//! THE SUBSCRIPTION ([`follow`]). When it ends, for whatever reason, the
//! plugin subscribes again AT ONCE and keeps no pause of its own: the host
//! holds the next subscription until the node can be asked. Following
//! counts as begun with the first update AFTER the subscription's answer.

use crate::answers;
use crate::api;
pub use crate::held::{account, Change, Entry, Name, Part, Reads, Request, Tie, TieKey};
use crate::held::{entry_held, request_held, tie_held, Brought, Pending, State, Status};
use favor_core::ui::FavorUi;
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::{self as pcp, host, Error, Result, Signal};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

/// The rows one request of the node asks for (the query service's most).
const ROWS: usize = 50;
/// How often a part is read again because the node's answer was of an
/// earlier block than an event already folded.
const TRIES: usize = 4;

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// Something a live query may select changed.
    static CHANGED: Signal = Signal::new();
    /// A read of the node ended.
    static READ: Signal = Signal::new();
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// What is held, for a test of a view of this plugin: it puts there what
/// a read brings and gives the fold the service's events, and then
/// answers the view's queries with [`crate::query::Root`].
#[doc(hidden)]
pub fn held<R>(f: impl FnOnce(&mut State) -> R) -> R {
    with(f)
}

/// What a reload of the module does to the picture: nothing is held.
#[doc(hidden)]
pub fn as_new() {
    with(|s| *s = State::default());
}

/// The signal every live query waits on.
pub fn changed() -> Signal {
    CHANGED.with(Signal::clone)
}

/// Says that something a live query may select changed: each open query is
/// evaluated again, and answered again if its answer differs.
pub fn announce() {
    CHANGED.with(Signal::notify_all);
}

/// Whose picture this is from now on: `user`, the name the host says is
/// signed in. Another account's is not kept.
pub fn user_is(user: &str) {
    let account = account(user);
    with(|s| {
        if s.user != account {
            let fresh = State {
                user: account,
                epoch: s.epoch + 1,
                readers: std::mem::take(&mut s.readers),
                status: s.status,
                follow_from: s.follow_from,
                next: s.next,
                ..State::default()
            };
            *s = fresh;
        }
    })
}

// ------------------------------------------------------ what is held, read

/// The latest block what is held of `selected` is as of.
pub fn as_of(selected: &Reads) -> u32 {
    with(|s| {
        selected
            .parts
            .iter()
            .map(|part| s.meta[*part as usize].block)
            .max()
            .unwrap_or(0)
    })
}

/// Whether the node sends this plugin the service's events now.
pub fn following() -> bool {
    with(|s| s.status == Status::Following)
}

/// What an answer says of itself (`Live::followed`): false once a
/// subscription has ended and until the next is followed.
pub fn followed() -> bool {
    with(|s| matches!(s.status, Status::Starting | Status::Following))
}

/// The ties held, in the query service's order, and whether there are more.
pub fn ties() -> (Vec<(TieKey, Tie)>, bool) {
    with(|s| {
        (
            s.ties.iter().map(|(key, tie)| (*key, *tie)).collect(),
            s.ties_more,
        )
    })
}

pub fn tie(key: TieKey) -> Option<Tie> {
    with(|s| s.ties.get(&key).copied())
}

/// The receiving setting, and whether quotes can be sealed.
pub fn settings() -> (bool, bool) {
    with(|s| (s.request_only, s.ready))
}

pub fn requests() -> (Vec<(Name, Request)>, bool) {
    with(|s| {
        (
            s.requests.iter().map(|(name, row)| (*name, *row)).collect(),
            s.requests_more,
        )
    })
}

/// The newest `first` entries held, and whether there are older ones.
pub fn history(first: usize) -> (Vec<Entry>, bool) {
    with(|s| {
        (
            s.history.iter().take(first).cloned().collect(),
            s.history_more || s.history.len() > first,
        )
    })
}

/// What `account` is called, if that is known without asking: a name
/// that its number spells, or what the node or the host said of a hashed
/// account.
pub fn name(account: AccountNumber) -> Option<String> {
    if !account.is_hashed() {
        return Some(account.to_string());
    }
    with(|s| s.names.get(&account.value).cloned())
}

/// What the host said these accounts are called.
pub fn learn(accounts: &[AccountNumber], names: Vec<String>) {
    with(|s| {
        for (account, name) in accounts.iter().zip(names) {
            // (An account the host could not name is called by the text
            // of its number, and is not asked about again.)
            let name = if name.is_empty() {
                account.to_string()
            } else {
                name
            };
            s.names.insert(account.value, name);
        }
    })
}

/// Of `wanted`, what is not held, may have missed a change, or (the
/// history) is held less deep than is wanted and can be read deeper.
pub fn to_read(wanted: &Reads) -> Reads {
    with(|s| s.to_read(wanted))
}

/// What is held of `wanted` is read before it is next answered from.
pub fn stale(wanted: &Reads) {
    with(|s| {
        for part in &wanted.parts {
            s.meta[*part as usize].stale = true;
        }
    })
}

// ------------------------------------------------- the person's own changes

/// The person's changes that show in `part` now, in the order made: those
/// the picture does not yet have from the chain.
pub fn pending(part: Part) -> Vec<Change> {
    with(|s| {
        s.pending
            .iter()
            .filter(|p| p.change.parts().contains(&part) && s.shows(p, part))
            .map(|p| p.change.clone())
            .collect()
    })
}

/// The person did this now: it shows at once, marked as pending. The
/// handle is given to [`confirm`] or [`drop_change`].
pub fn begin(change: Change) -> u64 {
    let id = with(|s| {
        s.next += 1;
        let id = s.next;
        s.pending.push(Pending {
            id,
            change,
            applied_in: None,
        });
        id
    });
    announce();
    id
}

/// The chain refused it (or it never got there): what was held shows again.
pub fn drop_change(id: u64) {
    with(|s| s.pending.retain(|p| p.id != id));
    announce();
}

/// The chain applied it, in `block`. If its event was heard already, the
/// change is gone and this does nothing. Otherwise it stays laid over
/// what is held until the chain's word of it arrives: its event, or a
/// read of the part made at that block or later.
///
/// While the service's events are not followed no event will come: the
/// parts it shows in are then read from the node, once (those an open
/// query selects now; the others when they are next selected).
pub fn confirm(id: u64, block: Option<u32>) {
    let read = with(|s| {
        let Some(at) = s.pending.iter().position(|p| p.id == id) else {
            return false;
        };
        let following = s.status == Status::Following;
        // (A host that does not say the block: followed, the event takes
        // the change off; not followed, the read that is made now does.)
        s.pending[at].applied_in = Some(block.unwrap_or(if following { u32::MAX } else { 0 }));
        if following {
            return false;
        }
        for part in s.pending[at].change.parts() {
            s.meta[*part as usize].stale = true;
        }
        true
    });
    announce();
    if read {
        pcp::spawn(read_selected());
    }
}

/// What the open live queries select, all of it.
fn selected() -> Reads {
    with(|s| {
        let mut all = Reads::default();
        for reads in s.readers.values() {
            all.parts.extend(reads.parts.iter().copied());
            all.history = all.history.max(reads.history);
        }
        all
    })
}

/// What the open live queries select and is stale is read from the node,
/// once; they are answered again if it changed.
async fn read_selected() -> Result<()> {
    if ensure(&selected()).await? {
        announce();
    }
    Ok(())
}

// ------------------------------------------------------- reading the node

/// One request of the node: the data, and the block it is of (none: the
/// host did not say).
async fn ask(fields: String) -> Result<(serde_json::Value, Option<u32>)> {
    let read = host::read(answers::query(&fields)).await?;
    let block = read.block.as_ref().map(|block| block.number);
    Ok((answers::data(&read.body)?, block))
}

/// The entries of a page of the history, as they are held: all of them.
/// An entry that is none of Favor's is the read's failure, never left out
/// of the page.
fn entries(
    read: &pcp::Connection<api::Entry>,
    names: &mut Vec<(u64, String)>,
) -> Result<Vec<Entry>> {
    read.edges
        .iter()
        .map(|edge| entry_held(&edge.node, names))
        .collect::<std::result::Result<_, _>>()
        .map_err(|why| Error::new(format!("the favor service's answer, history: {why}")))
}

/// Reads `parts` whole from the node, and the history as deep as `depth`
/// where only that is wanted (`deeper`). Whether anything held changed.
async fn read_node(parts: &BTreeSet<Part>, deeper: bool, depth: usize) -> Result<bool> {
    let epoch = with(|s| s.epoch);
    let mut names = Vec::new();
    let mut brought = Vec::new();
    // The least and the latest block of what was read (none: the host
    // said none).
    let mut blocks: Option<(u32, u32)> = None;
    let mut stamped = true;
    let mut note = |block: Option<u32>| match block {
        Some(block) => {
            blocks = Some(blocks.map_or((block, block), |(low, high): (u32, u32)| {
                (low.min(block), high.max(block))
            }))
        }
        None => stamped = false,
    };
    let page = |first: usize| pcp::Page::first(first as u32);
    if !parts.is_empty() {
        // The first page of every part, in one request: of one block.
        // The requests are asked for WITH THE CHAIN'S OWN TIME at that
        // block (`settings`' `serverTime`, in the one `settings` field
        // the query has).
        let with_time = parts.contains(&Part::Requests);
        let mut fields = Vec::new();
        for part in parts {
            match part {
                Part::Ties => fields.push(answers::people(&page(ROWS))),
                Part::Settings if with_time => {}
                Part::Settings => fields.push("settings { requestOnly routingReady }".to_string()),
                Part::Requests => fields.push(answers::requests_at_the_chains_time(&page(ROWS))),
                Part::History => fields.push(answers::history(&page(ROWS))),
            }
        }
        let (data, block) = ask(fields.join(" ")).await?;
        note(block);
        if with_time {
            // A secret that opens nothing any more is not kept: by the
            // time of the answer the requests are read from, whether or
            // not the chain lists the request, and by nothing else (see
            // `crate::Kept`). Before anything of this answer is held: a
            // read whose erasing failed is made again.
            crate::forget_run_out(answers::the_settings(&data)?.server_time).await?;
        }
        for part in parts {
            match part {
                Part::Ties => {
                    let mut read = answers::people_of(&data, 0)?;
                    let mut rows = Vec::new();
                    let mut at = block;
                    loop {
                        rows.extend(
                            read.edges
                                .iter()
                                .filter_map(|edge| tie_held(&edge.node, at, &mut names)),
                        );
                        if !read.page_info.has_next_page || rows.len() >= api::live::MAX_TIES {
                            break;
                        }
                        let next = pcp::Page::after(ROWS as u32, &read.page_info.end_cursor);
                        let (data, block) = ask(answers::people(&next)).await?;
                        note(block);
                        at = block;
                        read = answers::people_of(&data, 0)?;
                    }
                    brought.push(Brought::Ties {
                        rows,
                        more: read.page_info.has_next_page,
                    });
                }
                Part::Settings => {
                    let said = |name: &str| {
                        data.get("settings")
                            .and_then(|settings| settings.get(name))
                            .and_then(serde_json::Value::as_bool)
                            .ok_or_else(|| {
                                Error::new(format!(
                                    "the favor service's answer, settings: no {name}"
                                ))
                            })
                    };
                    brought.push(Brought::Settings {
                        request_only: said("requestOnly")?,
                        ready: said("routingReady")?,
                    });
                }
                Part::Requests => {
                    let mut read = answers::requests_of(&data, 0)?;
                    let mut rows = Vec::new();
                    loop {
                        rows.extend(
                            read.edges
                                .iter()
                                .filter_map(|edge| request_held(&edge.node, &mut names)),
                        );
                        if !read.page_info.has_next_page || rows.len() >= api::live::MAX_REQUESTS {
                            break;
                        }
                        let next = pcp::Page::after(ROWS as u32, &read.page_info.end_cursor);
                        let (data, block) = ask(answers::requests(&next)).await?;
                        note(block);
                        read = answers::requests_of(&data, 0)?;
                    }
                    brought.push(Brought::Requests {
                        rows,
                        more: read.page_info.has_next_page,
                    });
                }
                Part::History => {
                    let read = answers::history_of(&data, 0)?;
                    brought.push(Brought::History {
                        rows: entries(&read, &mut names)?,
                        more: read.page_info.has_next_page,
                        before: read.page_info.end_cursor,
                    });
                }
            }
        }
    }
    let mut changed = with(|s| {
        if s.epoch != epoch {
            return false;
        }
        s.names.extend(names.drain(..));
        s.take(brought, blocks.filter(|_| stamped))
    });
    // Older history, a page at a time: what is older than what is held
    // never changes, so each page is added as it comes.
    if deeper || parts.contains(&Part::History) {
        let depth = depth.min(api::live::MAX_HISTORY);
        loop {
            let before = with(|s| {
                let open = s.epoch == epoch
                    && s.meta[Part::History as usize].held
                    && s.history_more
                    && s.history.len() < depth;
                open.then(|| s.history_before.clone())
            });
            let Some(before) = before else { break };
            let older = pcp::Page::after(ROWS as u32, &before);
            let (data, _) = ask(answers::history(&older)).await?;
            let read = answers::history_of(&data, 0)?;
            let mut names = Vec::new();
            let rows = entries(&read, &mut names)?;
            changed |= with(|s| {
                // (Asked for before what is held was replaced: not its.)
                if s.epoch != epoch || s.history_before != before {
                    return false;
                }
                s.names.extend(names);
                let oldest = s.history.last().map_or(u64::MAX, |entry| entry.id);
                let before = s.history.len();
                s.history
                    .extend(rows.into_iter().filter(|entry| entry.id < oldest));
                s.history_more = read.page_info.has_next_page;
                s.history_before = read.page_info.end_cursor.clone();
                s.history.len() != before
            });
        }
    }
    Ok(changed)
}

/// What one task is asking the node now. When the task ends, or is
/// dropped where it waits (its query was withdrawn), these are no longer
/// being read, and whoever waits for them asks for itself.
struct Asking {
    parts: BTreeSet<Part>,
    deeper: bool,
}

impl Drop for Asking {
    fn drop(&mut self) {
        // (Not while the state is in use: see `Reader`'s drop.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                for part in &self.parts {
                    s.reading.remove(part);
                }
                if self.deeper {
                    s.deepening = false;
                }
                // The events that waited for a read that brought nothing
                // are in nothing held: the part is read again.
                let s = &mut *s;
                let (meta, parts) = (&mut s.meta, &self.parts);
                s.waiting.retain(|(part, block, _)| {
                    if !parts.contains(part) {
                        return true;
                    }
                    let meta = &mut meta[*part as usize];
                    meta.heard = meta.heard.max(*block);
                    meta.stale = true;
                    false
                });
            }
        });
        let _ = READ.try_with(Signal::notify_all);
    }
}

/// Has `wanted` held and not stale, asking the node for what is not (once,
/// whoever else wants the same just now). Whether anything held changed.
pub async fn ensure(wanted: &Reads) -> Result<bool> {
    let mut changed = false;
    let mut tries = 0;
    loop {
        let missing = to_read(wanted);
        if missing.is_empty() {
            return Ok(changed);
        }
        // What another task is reading now is waited for, not read twice.
        let read = READ.with(Signal::wait);
        let (parts, deeper) = with(|s| {
            let parts: BTreeSet<Part> = missing
                .parts
                .iter()
                .filter(|part| s.needs_whole(**part) && !s.reading.contains(part))
                .copied()
                .collect();
            // Only deeper history is wanted, and nobody reads it now.
            let deeper = missing.parts.contains(&Part::History)
                && !s.needs_whole(Part::History)
                && !s.deepening;
            s.reading.extend(parts.iter().copied());
            s.deepening |= deeper;
            (parts, deeper)
        });
        if parts.is_empty() && !deeper {
            read.await;
            continue;
        }
        tries += 1;
        if tries > TRIES {
            with(|s| {
                for part in &parts {
                    s.reading.remove(part);
                }
                s.deepening &= !deeper;
            });
            return Err(Error::new(
                "the node's answers were older than what it had said already",
            ));
        }
        // (Noted as no longer being read when this ends, however it ends.)
        let asking = Asking { parts, deeper };
        let result = read_node(&asking.parts, asking.deeper, wanted.history).await;
        drop(asking);
        changed |= result?;
    }
}

// ---------------------------------------------------- the open live queries

/// An open live query. While any is open the service's events are
/// followed. Dropped (the query was withdrawn), it is forgotten.
pub struct Reader {
    id: u64,
    opened: Cell<bool>,
}

impl Reader {
    pub fn open() -> Reader {
        let (id, start) = with(|s| {
            s.next += 1;
            let id = s.next;
            s.readers.insert(id, Reads::default());
            let start = s.status == Status::Idle;
            if start {
                s.status = Status::Starting;
            }
            (id, start)
        });
        if start {
            pcp::spawn(follow());
        }
        Reader {
            id,
            opened: Cell::new(true),
        }
    }

    /// Whether the query was opened just now and has not been asked this
    /// before: once true, then false.
    pub fn just_opened(&self) -> bool {
        self.opened.replace(false)
    }

    /// What the query selected this time.
    pub fn selected(&self, reads: Reads) {
        with(|s| {
            s.readers.insert(self.id, reads);
        });
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // (Not while the state is in use: a task dropped then is dropped
        // by the runtime, never from inside the plugin's own borrow.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.readers.remove(&self.id);
            }
        });
    }
}

/// The subscription's query: it is there to be answered, and the least
/// the service answers the signed-in account. (What the open queries
/// select is read by itself.)
fn subscription() -> String {
    answers::query("settings { routingReady }")
}

/// One event of the service, as a subscriber is sent it, of `block`.
/// Whether anything a query may select changed. What is no event of this
/// plugin's own service changes nothing.
pub fn fold(body: &[u8], block: u32) -> bool {
    let Some((service, index, data)) = event_wire::unpack_body(body) else {
        return false;
    };
    if account(&host::service()).map(|service| service.value) != Some(service) {
        return false;
    }
    let Some(event) = 1u64
        .checked_shl(u32::from(index))
        .and_then(|bit| FavorUi::decode(bit, data))
    else {
        return false;
    };
    with(|s| s.hears(&event, block))
}

/// The node sends the service's events of every block after `answered`
/// from now on. What is held as of an earlier block may have missed a
/// change, and what events were folded into before may be sent them
/// again: neither is kept. Of that, what the open queries select is
/// read, once ([`ensure`]); the rest when it is next asked for.
fn begin_following(answered: u32) {
    with(|s| {
        s.status = Status::Following;
        s.follow_from = answered;
        for meta in &mut s.meta {
            meta.stale |= meta.events_from <= answered || meta.heard != 0;
        }
    });
}

/// Follows the service's events for as long as a live query is open: one
/// subscription, and when it ends the next, at once. THE HOST holds a
/// subscription until the node can be asked; nothing here pauses, and
/// nothing here reads because time passed.
async fn follow() -> Result<()> {
    loop {
        // The block of this subscription's answer, once it came.
        let mut answered = None;
        let mut updates = host::subscribe(subscription());
        loop {
            let update = updates.next().await;
            // No query is open any more: the subscription is let go of.
            let over = with(|s| {
                let over = s.readers.is_empty();
                if over {
                    s.status = Status::Idle;
                    s.follow_from = 0;
                }
                over
            });
            if over {
                return Ok(());
            }
            let Some(Ok(update)) = update else {
                break;
            };
            if update.answer.is_some() {
                answered = Some(update.block);
                continue;
            }
            // (Before the answer nothing is promised.)
            let Some(from) = answered else {
                continue;
            };
            // The first update after the answer: the events come.
            let began = !following();
            if began {
                begin_following(from);
            }
            let mut changed = began;
            for body in &update.events {
                changed |= fold(body, update.block);
            }
            if began {
                // (The node not answering now: what is stale is read when
                // a query is next evaluated.)
                let _ = ensure(&selected()).await;
            }
            if changed {
                announce();
            }
        }
        // It ended (the node has no place, the connection was lost, the
        // chain went another way, nobody is signed in): the open queries
        // say so. What is held stays as it is and is not read.
        let was = with(|s| {
            s.follow_from = 0;
            std::mem::replace(&mut s.status, Status::Ended)
        });
        if was != Status::Ended {
            announce();
        }
    }
}
