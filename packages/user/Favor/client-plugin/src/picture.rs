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
//! The chain's time changes with every block and no event says it. It is
//! ASKED FOR WITH THE REQUESTS, in the same query, each time they are read
//! from the node, and it is used for two things: the secrets this device
//! keeps of requests that have run out by it are erased (`crate::Kept`),
//! and it is held with the requests as the time they are as of
//! ([`requests_time`]), which the answer of the requests says: a view
//! says "ran out" of a request by that time and by no other. The device's
//! clock is never asked.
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
//!   a live query says which of the two it is (`Live::followed`), and a
//!   query that selects `notFollowed` is told why: what the subscription
//!   ended with, as the host said it ([`not_followed`]).
//!
//! WHO READS. A part is read where a query that selects it is evaluated
//! ([`ensure`]), and nowhere else: what may have missed a change is MARKED
//! (stale) and ANNOUNCED, and each open query then reads what it selects.
//! So a read the node refuses is the failure of the query that needed it,
//! said to its view; no task of this module reads for the queries and
//! keeps the failure to itself.
//!
//! WHAT MOVED IS ADDED ONCE. `Recorded` and `Returned` carry what moved,
//! not how a tie stands, so each is put into a tie exactly once:
//! - BY THE ACCOUNT'S OWN ENTRY NUMBER. The ties and the history are read
//!   with the number of the account's newest entry IN THE SAME ANSWER
//!   (`newestEntry`): they are as of that entry. Of the events that carry
//!   an entry's number (`Recorded`, `Returned`, `Invited`) the next one is
//!   folded, one that is not newer is dropped, and a gap marks the part
//!   as to be read (see `crate::held`'s words on why that holds);
//! - a tie that was read is as of the block it was read at, and takes an
//!   `Extended` (the tie said whole, which has no number) of later
//!   blocks only ([`Tie::events_from`]). An answer the host did not stamp
//!   with its block is as of none: it is a failure, and nothing of it is
//!   held ([`UNSTAMPED`]);
//! - while a part is being read, the events about it wait
//!   ([`State::waiting`]) and are folded into what the read brought, those
//!   of later blocks than the read's;
//! - an answer of the node that is of an earlier block than an event
//!   already folded into the part is not taken: the part is read again;
//! - while the events are followed, neither is an answer of an earlier
//!   block than the subscription's answer (a read that was on its way
//!   when following began): the events come from the block after that
//!   one, and what was said between the two is in neither;
//! - what is held is not kept across a break of the subscription: when
//!   following begins (again), every part that may have missed an event,
//!   or that events were folded into before, is read once.
//!
//! ONE TIE BEYOND THE TIES HELD. The ties are held up to a bound. Where a
//! query asks for one tie by its key (`tie(peer, unit)`), that tie is not
//! among those held and there are more than are held, the node is asked
//! for that ONE tie, and it is held by itself ([`crate::held::Single`]):
//! kept by the service's events as the others are, asked for again where
//! the ties are (a new following, a read of the ties), and let go of when
//! more than a bound of them were asked for. That the node says there is
//! no such tie is held too, until an event for the key says otherwise.
//!
//! THE SUBSCRIPTION ([`follow`]). When it ends, for whatever reason, the
//! plugin subscribes again AT ONCE and keeps no pause of its own: the host
//! holds the next subscription until the node can be asked. Following
//! counts as begun with the first update AFTER the subscription's answer.

use crate::answers;
use crate::api;
use crate::held::MAX_SINGLES;
pub use crate::held::{account, Change, Ended, Entry, Name, Part, Reads, Request, Tie, TieKey};
use crate::held::{entry_held, request_held, tie_held, Brought, Pending, State, Status};
use favor_core::ui::FavorUi;
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::{self as pcp, host, Error, Result, Signal};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;
use std::task::Poll;

/// The rows one request of the node asks for (the query service's most).
const ROWS: usize = 50;
/// How often a part is read again because the node's answer was of an
/// earlier block than an event already folded, or than the answer of the
/// subscription whose events are followed.
const TRIES: usize = 4;

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// Something a live query may select changed.
    static CHANGED: Signal = Signal::new();
    /// A read of the node ended.
    static READ: Signal = Signal::new();
    /// Another account is signed in than the picture was of.
    static USER: Signal = Signal::new();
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

/// What is said of why the service's events are not followed where
/// ANOTHER ACCOUNT IS SIGNED IN than the subscription was made as.
pub const ANOTHER_ACCOUNT: &str =
    "another account is signed in: its events are followed once the node answers a subscription made as it";

/// What is said of why the service's events are not followed where the
/// account that was signed in SIGNED OUT: there is nobody whose events
/// would be followed.
pub const NOBODY: &str = "nobody is signed in";

/// Whose picture this is from now on: `user`, the name the host says is
/// signed in. Another account's is not kept, AND NOTHING OF THE FOLLOWING
/// IS: the subscription there is was made as the account before, and
/// sends that account's events. So the fresh picture is NOT FOLLOWED
/// (where a query is open; it says why: [`ANOTHER_ACCOUNT`], or
/// [`NOBODY`] where the account signed out) until [`follow`], which is
/// woken here, has let go of that subscription and the node sends the
/// events of one made as the account now.
pub fn user_is(user: &str) {
    let account = account(user);
    let another = with(|s| {
        if s.user == account {
            return false;
        }
        // (Not idle: there is a subscription, or one is being made.)
        let subscribed = s.status != Status::Idle;
        let fresh = State {
            user: account,
            epoch: s.epoch + 1,
            readers: std::mem::take(&mut s.readers),
            status: if subscribed {
                Status::Ended
            } else {
                Status::Idle
            },
            ended: subscribed.then(|| Ended {
                kind: String::new(),
                text: if account.is_some() {
                    ANOTHER_ACCOUNT
                } else {
                    NOBODY
                }
                .to_string(),
            }),
            next: s.next,
            ..State::default()
        };
        *s = fresh;
        true
    });
    if another {
        USER.with(Signal::notify_all);
    }
}

// ------------------------------------------------------ what is held, read

/// The latest block what is held of `selected` is as of.
pub fn as_of(selected: &Reads) -> u32 {
    with(|s| {
        let parts = selected
            .parts
            .iter()
            .map(|part| s.meta[*part as usize].block);
        let singles = selected
            .singles
            .keys()
            .filter_map(|key| s.singles.get(key))
            .map(|single| single.block);
        parts.chain(singles).max().unwrap_or(0)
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

/// Why the service's events are not followed now: what the subscription
/// that ended last ended with. None while they are followed.
pub fn not_followed() -> Option<Ended> {
    with(|s| s.ended.clone())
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

/// The tie `key` that is held by itself, beyond the ties held, and noted
/// as asked about now. None: it is not held. Some(None): the node said
/// there is no such tie.
pub fn single(key: TieKey) -> Option<Option<Tie>> {
    with(|s| s.single(key))
}

/// The receiving setting, and whether quotes can be sealed.
pub fn settings() -> (bool, bool) {
    with(|s| (s.request_only, s.ready))
}

/// The chain's own time the requests are as of: that of the answer they
/// were last read from (0: they were never read). The chain's time now
/// is this or later.
pub fn requests_time() -> u32 {
    with(|s| s.requests_time)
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

/// What the host said these accounts are called, in the order asked: kept
/// as it was given (a spelling never changes). An answer that does not
/// name each account asked about, or names one with nothing, is not what
/// the host's call answers: it is a failure, and nothing of it is kept.
pub fn learn(accounts: &[AccountNumber], names: Vec<String>) -> Result<()> {
    if names.len() != accounts.len() {
        return Err(Error::new(format!(
            "the host named {} of the {} accounts it was asked about",
            names.len(),
            accounts.len()
        )));
    }
    if names.iter().any(String::is_empty) {
        return Err(Error::new(
            "the host gave no name for an account it was asked about",
        ));
    }
    with(|s| {
        for (account, name) in accounts.iter().zip(names) {
            s.names.insert(account.value, name);
        }
    });
    Ok(())
}

/// Of `wanted`, what is not held, may have missed a change, or (the
/// history) is held less deep than is wanted and can be read deeper.
pub fn to_read(wanted: &Reads) -> Reads {
    with(|s| s.to_read(wanted))
}

/// What is held of `wanted` is read before it is next answered from. (A
/// read of it that is on its way now is that read.)
pub fn stale(wanted: &Reads) {
    with(|s| {
        for part in &wanted.parts {
            s.meta[*part as usize].stale = true;
        }
        for key in wanted.singles.keys() {
            if let Some(single) = s.singles.get_mut(key) {
                single.stale = true;
            }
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
/// handle is given to [`confirm`], [`drop_change`] or [`unknown`].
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

/// NOBODY SAID WHETHER THE CHAIN APPLIED IT (no reply came, the module
/// that was asked ended): it may have applied all the same, and no
/// outcome is guessed. The change shows no more. While the service's
/// events are followed, the chain's word of it comes by itself if there
/// is one. While they are not, no event will say: the parts it shows in
/// are marked as to be read, and each open query that selects one reads
/// it when it is evaluated now, once (the others when they are next
/// selected).
pub fn unknown(id: u64) {
    with(|s| {
        let Some(at) = s.pending.iter().position(|p| p.id == id) else {
            return;
        };
        let parts = s.pending[at].change.parts();
        s.pending.remove(at);
        if s.status == Status::Following {
            return;
        }
        for part in parts {
            s.mark(*part);
        }
    });
    announce();
}

/// The chain applied it, in `block`. If its event was heard already, the
/// change is gone and this does nothing. Otherwise it stays laid over
/// what is held until the chain's word of it arrives: its event, or a
/// read of the part made at that block or later.
///
/// While the service's events are not followed no event will come: the
/// parts it shows in are then marked as to be read, and each open query
/// that selects one reads it when it is evaluated now, once (the others
/// when they are next selected).
///
/// `block` is none where THE HOST DID NOT SAY THE BLOCK (the browser's
/// host, where the node's reply named none; the terminal's always says
/// it). No block is guessed: there is none to hold the change against, so
/// the change is done with here, and every part it shows in is marked as
/// to be read. The host reads at or after what it said was applied, so
/// that read is the chain's word of the change; one that was already on
/// its way is not taken for it ([`State::mark`]).
pub fn confirm(id: u64, block: Option<u32>) {
    with(|s| {
        let Some(at) = s.pending.iter().position(|p| p.id == id) else {
            return;
        };
        let parts = s.pending[at].change.parts();
        match block {
            Some(block) => {
                s.pending[at].applied_in = Some(block);
                // (Followed: its event takes the change off.)
                if s.status == Status::Following {
                    return;
                }
            }
            None => {
                s.pending.remove(at);
            }
        }
        for part in parts {
            s.mark(*part);
        }
    });
    announce();
}

// ------------------------------------------------------- reading the node

/// What a read fails with where the host did not say which block the
/// node's answer is of. What is held is held as of a block, so that the
/// events of later blocks, and only those, are put into it.
pub const UNSTAMPED: &str =
    "the host did not say which block the node's answer is of: nothing of it is held";

/// One request of the node: the data, and the block it is of. An answer
/// the host did not stamp with its block fails ([`UNSTAMPED`]): nothing
/// of it is held or handed on.
pub(crate) async fn ask(fields: String) -> Result<(serde_json::Value, u32)> {
    let read = host::read(answers::query(&fields)).await?;
    let data = answers::data(&read.body)?;
    let stamp = read.block.as_ref().ok_or_else(|| Error::new(UNSTAMPED))?;
    Ok((data, stamp.number))
}

/// The rows of a page of the list `list`, as they are held: all of them.
/// A row that cannot be held as what it is (an entry that is none of
/// Favor's, an account that is no account's name) is the read's failure,
/// never left out of the page.
fn rows<R, T>(
    read: &pcp::Connection<R>,
    list: &str,
    mut held: impl FnMut(&R) -> std::result::Result<T, String>,
) -> Result<Vec<T>> {
    read.edges
        .iter()
        .map(|edge| held(&edge.node))
        .collect::<std::result::Result<_, _>>()
        .map_err(|why| Error::new(format!("the favor service's answer, {list}: {why}")))
}

/// The entries of a page of the history, as they are held.
fn entries(
    read: &pcp::Connection<api::Entry>,
    names: &mut Vec<(u64, String)>,
) -> Result<Vec<Entry>> {
    rows(read, "history", |row| entry_held(row, names))
}

/// Reads `parts` whole from the node, and the history as deep as `depth`
/// where only that is wanted (`deeper`). Whether anything held changed.
async fn read_node(parts: &BTreeSet<Part>, deeper: bool, depth: usize) -> Result<bool> {
    let epoch = with(|s| s.epoch);
    let mut names = Vec::new();
    let mut brought = Vec::new();
    // The least and the latest block of what was read (none: nothing
    // was read whole).
    let mut blocks: Option<(u32, u32)> = None;
    let mut note = |block: u32| {
        blocks = Some(blocks.map_or((block, block), |(low, high): (u32, u32)| {
            (low.min(block), high.max(block))
        }))
    };
    let page = |first: usize| pcp::Page::first(first as u32);
    if !parts.is_empty() {
        // The first page of every part, in one request: of one block.
        // The requests are asked for WITH THE CHAIN'S OWN TIME at that
        // block (`settings`' `serverTime`, in the one `settings` field
        // the query has).
        let with_time = parts.contains(&Part::Requests);
        // The ties and the history are asked for WITH THE NUMBER OF THE
        // ACCOUNT'S NEWEST ENTRY at that block: what they are as of.
        let numbered = parts.contains(&Part::Ties) || parts.contains(&Part::History);
        let mut fields = Vec::new();
        if numbered {
            fields.push(answers::NEWEST_ENTRY.to_string());
        }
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
        let entry = if numbered {
            answers::the_newest_entry(&data)?
        } else {
            0
        };
        // The chain's own time at the block of this answer.
        let mut chain_time = 0;
        if with_time {
            chain_time = answers::the_settings(&data)?.server_time;
            // A secret that opens nothing any more is not kept: by the
            // time of the answer the requests are read from, whether or
            // not the chain lists the request, and by nothing else (see
            // `crate::Kept`). Before anything of this answer is held: a
            // read whose erasing failed is made again.
            crate::forget_run_out(chain_time).await?;
        }
        for part in parts {
            match part {
                Part::Ties => {
                    let mut read = answers::people_of(&data, 0)?;
                    let mut ties = Vec::new();
                    // (Each page is an answer of its own block, with the
                    // account's newest entry at that block: its rows are
                    // as of those.)
                    let (mut at, mut as_of) = (block, entry);
                    loop {
                        ties.extend(rows(&read, "people", |row| {
                            tie_held(row, at, as_of, &mut names)
                        })?);
                        if !read.page_info.has_next_page || ties.len() >= api::live::MAX_TIES {
                            break;
                        }
                        let next = pcp::Page::after(ROWS as u32, &read.page_info.end_cursor);
                        let fields =
                            format!("{} {}", answers::NEWEST_ENTRY, answers::people(&next));
                        let (data, block) = ask(fields).await?;
                        note(block);
                        (at, as_of) = (block, answers::the_newest_entry(&data)?);
                        read = answers::people_of(&data, 0)?;
                    }
                    brought.push(Brought::Ties {
                        rows: ties,
                        more: read.page_info.has_next_page,
                        entry,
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
                    let mut requests = Vec::new();
                    loop {
                        requests.extend(rows(&read, "requests", |row| {
                            request_held(row, &mut names)
                        })?);
                        if !read.page_info.has_next_page
                            || requests.len() >= api::live::MAX_REQUESTS
                        {
                            break;
                        }
                        let next = pcp::Page::after(ROWS as u32, &read.page_info.end_cursor);
                        let (data, block) = ask(answers::requests(&next)).await?;
                        note(block);
                        read = answers::requests_of(&data, 0)?;
                    }
                    brought.push(Brought::Requests {
                        rows: requests,
                        more: read.page_info.has_next_page,
                        // (Of the first page's answer: the earliest of
                        // them, so the chain's time is this or later.)
                        time: chain_time,
                    });
                }
                Part::History => {
                    let read = answers::history_of(&data, 0)?;
                    brought.push(Brought::History {
                        rows: entries(&read, &mut names)?,
                        more: read.page_info.has_next_page,
                        before: read.page_info.end_cursor,
                        entry,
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
        blocks.is_some_and(|blocks| s.take(brought, blocks))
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
                    s.missed.remove(part);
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

/// The single ties one task is asking the node for now. When the task
/// ends, or is dropped where it waits, they are no longer being asked
/// for, and whoever waits for them asks for itself.
struct AskingSingles {
    keys: Vec<(TieKey, String)>,
}

impl Drop for AskingSingles {
    fn drop(&mut self) {
        // (Not while the state is in use: see `Reader`'s drop.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                for (key, _) in &self.keys {
                    s.asking.remove(key);
                }
            }
        });
        let _ = READ.try_with(Signal::notify_all);
    }
}

/// What a query fails with that asks for more single ties beyond the
/// ties held than are held at a time.
pub const TOO_MANY_SINGLE_TIES: &str =
    "a query asks for more single ties beyond the ties held than are held at a time";

/// Asks the node for each of these ties by its key, one request a tie,
/// and holds what it says: the tie as of the answer's block, or that
/// there is none. Whether anything held changed.
async fn read_singles(keys: &[(TieKey, String)]) -> Result<bool> {
    let epoch = with(|s| s.epoch);
    let mut changed = false;
    for (key, name) in keys {
        // (With the account's newest entry in the same answer: what the
        // tie is as of.)
        let fields = format!("{} {}", answers::NEWEST_ENTRY, answers::tie(name, key.0));
        let (data, block) = ask(fields).await?;
        let entry = answers::the_newest_entry(&data)?;
        let mut names = Vec::new();
        let tie = match answers::the_tie(&data)? {
            None => None,
            Some(row) => {
                let (said, tie) = tie_held(&row, block, entry, &mut names)
                    .map_err(|why| Error::new(format!("the favor service's answer, tie: {why}")))?;
                if said != *key {
                    return Err(Error::new(format!(
                        "the favor service's answer, tie: asked for the tie with {name}, it answered another"
                    )));
                }
                Some(tie)
            }
        };
        changed |= with(|s| {
            if s.epoch != epoch {
                return false;
            }
            s.names.extend(names);
            s.take_single(*key, tie, block, entry)
        });
    }
    Ok(changed)
}

/// Has `wanted` held and not stale, asking the node for what is not (once,
/// whoever else wants the same just now). Whether anything held changed.
pub async fn ensure(wanted: &Reads) -> Result<bool> {
    if wanted.singles.len() > MAX_SINGLES {
        return Err(Error::new(TOO_MANY_SINGLE_TIES));
    }
    let mut changed = false;
    let mut tries = 0;
    let mut asked = 0;
    loop {
        let missing = to_read(wanted);
        if missing.is_empty() {
            return Ok(changed);
        }
        if missing.parts.is_empty() {
            // The ties are held, and of the single ties asked for some
            // are not: the node is asked for each that nobody is asking
            // for now.
            let read = READ.with(Signal::wait);
            let keys: Vec<(TieKey, String)> = with(|s| {
                let keys: Vec<(TieKey, String)> = missing
                    .singles
                    .iter()
                    .filter(|(key, _)| !s.asking.contains_key(key))
                    .map(|(key, name)| (*key, name.clone()))
                    .collect();
                s.asking.extend(keys.iter().map(|(key, _)| (*key, 0)));
                keys
            });
            if keys.is_empty() {
                read.await;
                continue;
            }
            // (Noted as no longer asked for when this ends, however it ends.)
            let asking = AskingSingles { keys };
            asked += 1;
            if asked > TRIES {
                return Err(Error::new(
                    "the node's answers were older than what it had said already",
                ));
            }
            let result = read_singles(&asking.keys).await;
            drop(asking);
            changed |= result?;
            continue;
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
            s.readers.insert(id);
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

/// What is said where a subscription ended and the host gave no failure.
pub const NO_REASON: &str =
    "the subscription to the service's events ended, and no reason was given";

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
/// again: neither is kept. It is marked, and NOTHING IS READ HERE: each
/// open query reads what it selects of it when it is evaluated next
/// ([`ensure`]), which the caller's announcement brings about; the rest is
/// read when it is next asked for.
fn begin_following(answered: u32) {
    with(|s| {
        s.status = Status::Following;
        s.ended = None;
        s.follow_from = answered;
        for part in crate::held::PARTS {
            let meta = &mut s.meta[part as usize];
            if meta.events_from <= answered || meta.heard != 0 {
                meta.stale = true;
            }
        }
        // (The ties held by themselves, like the rest.)
        s.singles_stale();
    });
}

/// Follows the service's events for as long as a live query is open: one
/// subscription, and when it ends the next, at once. THE HOST holds a
/// subscription until the node can be asked; nothing here pauses, and
/// nothing here reads because time passed.
///
/// A subscription is made AS THE ACCOUNT SIGNED IN THEN. When another
/// account is signed in ([`user_is`] counts the picture's epoch up and
/// wakes this), the subscription is the account before's: it is let go of
/// (dropped, which tells the host), and one is made as the account now.
async fn follow() -> Result<()> {
    loop {
        // Whose subscription this is: the account of this epoch's.
        let epoch = with(|s| s.epoch);
        // The block of this subscription's answer, once it came.
        let mut answered = None;
        let mut updates = host::subscribe(subscription());
        let mut another = USER.with(Signal::wait);
        // (The loop ends with why the subscription did; none: another
        // account is signed in, and the picture says so already.)
        let why = loop {
            // The subscription's next update, or (none) another account.
            let update = std::future::poll_fn(|cx| {
                if Pin::new(&mut another).poll(cx).is_ready() {
                    return Poll::Ready(None);
                }
                let mut next = updates.next();
                Pin::new(&mut next).poll(cx).map(Some)
            })
            .await;
            // No query is open any more: the subscription is let go of.
            let over = with(|s| {
                let over = s.readers.is_empty();
                if over {
                    s.status = Status::Idle;
                    s.follow_from = 0;
                    s.ended = None;
                }
                over
            });
            if over {
                return Ok(());
            }
            // Another account is signed in: whatever this subscription
            // sent or ended with is not that account's.
            let update = match update {
                Some(update) if with(|s| s.epoch) == epoch => update,
                _ => break None,
            };
            let update = match update {
                Some(Ok(update)) => update,
                // The end, and why: the host's failure as it said it
                // (one of the kinds a subscription is documented to end
                // with, or any other), or no reason at all.
                Some(Err(why)) => {
                    break Some(Ended {
                        kind: why.kind().to_string(),
                        text: why.text().to_string(),
                    })
                }
                None => {
                    break Some(Ended {
                        kind: String::new(),
                        text: NO_REASON.to_string(),
                    })
                }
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
            // (Following began: what it made stale is announced, and each
            // open query reads what it selects of it for itself.)
            let mut changed = began;
            for body in &update.events {
                changed |= fold(body, update.block);
            }
            if changed {
                announce();
            }
        };
        // (Let go of before the next is made: the host is told.)
        drop(updates);
        let Some(why) = why else {
            // Another account is signed in. Its picture says it is not
            // followed, and why ([`user_is`]); every open query is
            // answered again, as that account.
            announce();
            continue;
        };
        // It ended (the node has no place, the connection was lost, the
        // chain went another way, nobody is signed in): the open queries
        // say so, and why. What is held stays as it is and is not read.
        let said = with(|s| {
            s.follow_from = 0;
            // The chain went another way: nothing held is the chain's any
            // more, and it is read again whatever block it is read at.
            if why.kind == pcp::kind::RESET {
                s.chain_reset();
            }
            let why = Some(why);
            let said = s.status == Status::Ended && s.ended == why;
            (s.status, s.ended) = (Status::Ended, why);
            said
        });
        if !said {
            announce();
        }
    }
}
