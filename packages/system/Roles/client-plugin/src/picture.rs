//! The plugin's picture of the registry: what `roles+1` last answered when
//! asked for the signed-in person's roles (`rolesOf`), kept in the
//! plugin's own memory. Every answer of a live query is made from it. It
//! is there while a live query is open and gone with the instance: nothing
//! of it is kept anywhere else.
//!
//! WHAT MAKES THE REGISTRY BE ASKED. Never the clock.
//! - THE FIRST QUERY: while a live query is open the plugin keeps ONE
//!   subscription to its service, and the subscription's query is
//!   `rolesOf` of the signed-in person: its answer is the first read.
//! - AN EVENT ([`roles_core::RolesUi`], `Set` or `Removed`: read by the
//!   registry's own declaration, [`event`]) that names the signed-in
//!   person: `rolesOf` is asked again, once, at the block of the event or
//!   later. (An event says the row; `via`, `deeper`, `public`, `waiting`
//!   and `ready` are the query's.)
//! - [`refresh`]: once, now.
//! - A QUERY THAT IS OPENED while the registry's events are not followed,
//!   or while the last read is a failure: once, now.
//! - FOLLOWING BEGINS AGAIN after a break: the new subscription's own
//!   answer replaces what is held (it is the state the events that follow
//!   start from). Nothing more is read for it.
//!
//! A READ THAT FAILS is kept as the reason, in words, and every open query
//! says it. It is not asked again until one of the above happens.
//!
//! WHAT IS HELD IS REPLACED WHOLE by an answer, unless the answer is of an
//! earlier block than what is held: that one is dropped.
//!
//! THE SUBSCRIPTION ([`follow`]). When it ends, for whatever reason, the
//! plugin subscribes again AT ONCE and keeps no pause of its own: the host
//! holds the next subscription until the node can be asked (see
//! `psibase_client_plugin::host::Update`). A node that is full ANSWERS the
//! subscription's query and then ends it, again and again; so following
//! counts as begun only with the first update AFTER the answer (the next
//! block), and the answer of a subscription that is not the first is used
//! only then.

use crate::api::live::Role;
use crate::query::Held;
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::{
    self as pcp, host,
    stamp::{self, Stamp},
    Error, Result, Signal,
};
use roles_core::RolesUi;
use serde::Deserialize;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

/// Where the one subscription to the registry's events is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Status {
    /// No live query is open (or nobody is signed in): there is none.
    #[default]
    Idle,
    /// The first one was asked for, and its events have not begun.
    Starting,
    /// The node sends this plugin the registry's events.
    Following,
    /// It ended, and the next one has not begun to be followed.
    Ended,
}

#[derive(Default)]
struct State {
    /// The registry's rows as last answered, all of them. None: not read.
    rows: Option<Vec<Role>>,
    /// The block `rows` is as of.
    block: Option<Stamp>,
    /// The last read failed: why, in words.
    error: Option<String>,
    /// The open live queries.
    readers: BTreeSet<u64>,
    status: Status,
    /// The registry is being asked now.
    reading: bool,
    next: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// Something a live query may select changed.
    static CHANGED: Signal = Signal::new();
    /// The registry was heard from, or a read of it ended.
    static HEARD: Signal = Signal::new();
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// The signal every live query waits on.
pub fn changed() -> Signal {
    CHANGED.with(Signal::clone)
}

/// Says that what a live query selects may have changed: each open query
/// is evaluated again, and answered again if its answer differs.
fn announce() {
    CHANGED.with(Signal::notify_all);
}

fn heard() {
    HEARD.with(Signal::notify_all);
}

/// What is held, for one run of a query.
pub fn held() -> Held {
    with(|s| match (&s.error, &s.rows) {
        (Some(why), _) => Held::Failed(why.clone()),
        (None, Some(rows)) => Held::Rows(rows.clone()),
        (None, None) => Held::Nothing,
    })
}

/// The block what is held is as of (0: none says one).
pub fn as_of() -> u32 {
    with(|s| s.block.as_ref().map_or(0, |block| block.number))
}

/// What an answer says of itself ([`pcp::live::Live::followed`]): false
/// once a subscription has ended and until the next is followed. (The
/// first one, asked for and not yet followed, counts as followed: what is
/// held then was read just now; if it comes to nothing the answer is given
/// again, saying so.)
pub fn followed() -> bool {
    with(|s| matches!(s.status, Status::Starting | Status::Following))
}

// ------------------------------------------------- the registry's answer

/// The account `name`, if it is an account's name as the chain writes one
/// (a service's sub-account, `roles+1`, is one; the empty name is none,
/// and neither is a sub-account of it, `+1`).
pub fn account(name: &str) -> Option<AccountNumber> {
    AccountNumber::from_exact(name)
        .ok()
        .filter(|account| account.base().value != 0)
}

/// The query the registry is asked: every field of a row.
fn asked(user: &str) -> Result<String> {
    if account(user).is_none() {
        return Err(Error::new(format!("{user} is not an account")));
    }
    Ok(format!(
        r#"query {{ rolesOf(who: "{user}") {{ account authService level slot public owned via deeper waiting ready more }} }}"#
    ))
}

/// The rows of an answer of the registry, as it wrote them. A refusal is
/// the registry's own sentence; an answer that is not one, or a row that
/// is not a role, is a failure and never "no roles".
pub fn rows_of(answer: &[u8]) -> Result<Vec<Role>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Row {
        account: String,
        auth_service: String,
        level: String,
        slot: String,
        public: bool,
        owned: bool,
        #[serde(default)]
        via: Option<String>,
        deeper: bool,
        waiting: u32,
        ready: u32,
        #[serde(default)]
        more: Option<bool>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        #[serde(default)]
        roles_of: Option<Vec<Row>>,
    }
    #[derive(Deserialize)]
    struct Refusal {
        #[serde(default)]
        message: String,
    }
    #[derive(Deserialize)]
    struct Answer {
        #[serde(default)]
        data: Option<Data>,
        #[serde(default)]
        errors: Option<Vec<Refusal>>,
    }
    let answer: Answer = serde_json::from_slice(answer)
        .map_err(|_| Error::new("the roles registry's answer could not be read"))?;
    if let Some(refusal) = answer.errors.as_ref().and_then(|errors| errors.first()) {
        return Err(Error::new(if refusal.message.is_empty() {
            "the roles registry refused".to_string()
        } else {
            refusal.message.clone()
        }));
    }
    let rows = answer
        .data
        .and_then(|data| data.roles_of)
        .ok_or_else(|| Error::new("the roles registry's answer has no list of roles"))?;
    let is_account = |name: &str| account(name).is_some();
    let mut roles = Vec::with_capacity(rows.len());
    for row in rows {
        if !is_account(&row.account)
            || !is_account(&row.auth_service)
            || !row.via.as_deref().is_none_or(is_account)
            || !matches!(row.level.as_str(), "view" | "propose" | "approve")
            || !matches!(row.slot.as_str(), "both" | "owner" | "manager")
        {
            return Err(Error::new(
                "the roles registry's answer has a row that is not a role",
            ));
        }
        roles.push(Role {
            account: row.account,
            auth_service: row.auth_service,
            level: row.level,
            slot: row.slot,
            public: row.public,
            owned: row.owned,
            via: row.via,
            deeper: row.deeper,
            waiting: row.waiting,
            ready: row.ready,
            more: row.more,
        });
    }
    Ok(roles)
}

/// Puts an answer of the registry (its rows, of `block`), or the failure
/// to get one, into what is held. Whether anything held changed.
///
/// AN ANSWER OF AN EARLIER BLOCK THAN WHAT IS HELD IS DROPPED (an answer
/// that was on its way while a later one arrived): what is held stays.
fn take(read: Result<Vec<Role>>, block: Option<Stamp>) -> bool {
    with(|s| match read {
        Ok(rows) => {
            if s.rows.is_some()
                && stamp::order(s.block.as_ref(), block.as_ref()) == stamp::Order::Older
            {
                return false;
            }
            let changed = s.error.is_some() || s.rows.as_ref() != Some(&rows) || s.block != block;
            s.rows = Some(rows);
            s.block = block;
            s.error = None;
            changed
        }
        Err(why) => {
            let why = why.text().to_string();
            let changed = s.error.as_ref() != Some(&why);
            s.error = Some(why);
            changed
        }
    })
}

/// The registry is being asked by one task. When the task ends, or is
/// dropped where it waits, it no longer is, and whoever waits is told.
struct Reading;

impl Drop for Reading {
    fn drop(&mut self) {
        // (Not while the state is in use: a task dropped then is dropped
        // by the runtime, never from inside the plugin's own borrow.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.reading = false;
            }
        });
        let _ = HEARD.try_with(Signal::notify_all);
    }
}

/// Asks the registry once: now, or (`at_least`) at that block or later.
/// What it says is put into what is held, and the open queries are told
/// if that changed. One read is out at a time, in the order asked: an
/// answer never comes after that of a read asked later.
async fn read(user: &str, at_least: Option<u32>) -> Result<()> {
    loop {
        let ended = HEARD.with(Signal::wait);
        if with(|s| !std::mem::replace(&mut s.reading, true)) {
            break;
        }
        ended.await;
    }
    let reading = Reading;
    let got = match asked(user) {
        Ok(text) => match at_least {
            Some(block) => host::read_at(text, block).await,
            None => host::read(text).await,
        },
        Err(error) => Err(error),
    };
    let (read, block) = match got {
        Ok(read) => (rows_of(&read.body), read.block),
        Err(error) => (Err(error), None),
    };
    let failed = read.as_ref().err().cloned();
    let changed = take(read, block);
    drop(reading);
    if changed {
        announce();
    }
    failed.map_or(Ok(()), Err)
}

/// Has the picture as the registry has it, for a live query that is about
/// to be answered: a query that was just opened asks the registry once if
/// its events are not followed or the last read failed; nothing else is
/// asked. Returns when something is held (rows, or why there are none).
pub async fn current(user: &str, just_opened: bool) {
    if just_opened && with(|s| s.status == Status::Ended || s.error.is_some()) {
        // (A read that is out now is this query's too: the pages of one
        // view as it opens are one read.)
        let ended = HEARD.with(Signal::wait);
        if with(|s| s.reading) {
            ended.await;
        } else {
            // (A failure is held, and is what the query says.)
            let _ = read(user, None).await;
        }
    }
    loop {
        let heard = HEARD.with(Signal::wait);
        if with(|s| s.rows.is_some() || s.error.is_some()) {
            return;
        }
        heard.await;
    }
}

/// Asks the registry again now, if a live query is open: with none open
/// nothing would be answered, and a query reads when it is opened.
pub async fn refresh(user: &str) -> Result<()> {
    if with(|s| s.readers.is_empty()) {
        return Ok(());
    }
    read(user, None).await
}

// ---------------------------------------------------- the open live queries

/// An open live query. While any is open (and somebody is signed in) the
/// registry's events are followed. Dropped (the query was withdrawn), it
/// is forgotten.
pub struct Reader {
    id: u64,
    opened: Cell<bool>,
}

impl Reader {
    pub fn open() -> Reader {
        let user = host::user();
        let (id, start) = with(|s| {
            s.next += 1;
            let id = s.next;
            s.readers.insert(id);
            let start = s.status == Status::Idle && !user.is_empty();
            if start {
                s.status = Status::Starting;
            }
            (id, start)
        });
        if start {
            pcp::spawn(follow(user));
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
        // (Not while the state is in use: see `Reading`'s drop.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.readers.remove(&self.id);
            }
        });
    }
}

// ------------------------------------------------- the registry's events

/// The registry's event in what a subscriber is sent (a packed body: the
/// emitting service, which of its events, the data), read by the
/// registry's own declaration, if it is one of `service`'s.
pub fn event(body: &[u8], service: u64) -> Option<RolesUi> {
    let (emitter, index, data) = event_wire::unpack_body(body)?;
    if emitter != service {
        return None;
    }
    RolesUi::decode(1u64 << index, data)
}

/// Whether the event says that a row of `user` changed.
fn names(event: &RolesUi, user: AccountNumber) -> bool {
    match event {
        RolesUi::Set { user: named, .. } | RolesUi::Removed { user: named, .. } => *named == user,
    }
}

/// No live query is open any more: the subscription is let go of, and what
/// was held with it (it would not be kept as the registry has it).
fn over() -> bool {
    with(|s| {
        let over = s.readers.is_empty();
        if over {
            s.status = Status::Idle;
            s.rows = None;
            s.block = None;
            s.error = None;
        }
        over
    })
}

/// Follows the registry's events for as long as a live query is open: one
/// subscription, and when it ends the next, at once. THE HOST holds a
/// subscription until the node can be asked; nothing here pauses, and
/// nothing here reads because time passed.
async fn follow(user: String) -> Result<()> {
    let me = account(&user);
    let service = account(&host::service());
    loop {
        // Whether this subscription's answer came, and the answer itself
        // where it waits for its events to begin.
        let mut answered = false;
        let mut kept: Option<(Result<Vec<Role>>, Stamp)> = None;
        let mut ended = Error::new("the subscription ended");
        let mut updates = match asked(&user) {
            Ok(text) => host::subscribe(text),
            Err(error) => {
                // (The broker's word for the user is an account: not reached.)
                take(Err(error), None);
                with(|s| s.status = Status::Ended);
                heard();
                announce();
                return Ok(());
            }
        };
        loop {
            let update = updates.next().await;
            if over() {
                return Ok(());
            }
            let update = match update {
                Some(Ok(update)) => update,
                Some(Err(error)) => {
                    ended = error;
                    break;
                }
                None => break,
            };
            let mut changed = false;
            if let Some(answer) = &update.answer {
                answered = true;
                let read = rows_of(answer);
                let block = Stamp {
                    number: update.block,
                    id: String::new(),
                };
                if with(|s| s.rows.is_none() && s.error.is_none()) {
                    // The first read.
                    changed |= take(read, Some(block));
                    heard();
                } else {
                    kept = Some((read, block));
                }
            } else if answered && with(|s| s.status != Status::Following) {
                // The first update after the answer: the events come. What
                // is held from before may have missed a change: the answer
                // these events follow replaces it.
                with(|s| s.status = Status::Following);
                changed = true;
                if let Some((read, block)) = kept.take() {
                    take(read, Some(block));
                    heard();
                }
            }
            if changed {
                announce();
            }
            let mine = service.zip(me).is_some_and(|(service, me)| {
                update
                    .events
                    .iter()
                    .any(|body| event(body, service.value).is_some_and(|event| names(&event, me)))
            });
            if mine {
                // (A failure is held, and is what the open queries say.)
                let _ = read(&user, Some(update.block)).await;
            }
        }
        // It ended (the node has no place, the connection was lost, the
        // chain went another way): the open queries say so. What is held
        // stays as it is and is not read. If nothing was ever read, that
        // is why there is nothing.
        let (was, failed) = with(|s| {
            let failed = s.rows.is_none() && s.error.is_none();
            if failed {
                s.error = Some(format!(
                    "the roles registry could not be followed: {}",
                    ended.text()
                ));
            }
            (std::mem::replace(&mut s.status, Status::Ended), failed)
        });
        heard();
        if was != Status::Ended || failed {
            announce();
        }
    }
}
