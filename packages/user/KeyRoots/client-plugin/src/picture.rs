//! What the plugin holds, in its own memory, for its live queries: the
//! keys that changed as this device knows them (`changedKeys`), and the
//! signed-in account's published keys as the directory last answered them
//! (`publishedKeys`). Every answer of a live query is made from it. It is
//! gone with the instance: what is kept is in the plugin's tables.
//!
//! NOTHING HERE IS DONE BECAUSE TIME PASSED.
//!
//! THE KEYS THAT CHANGED are listed from the plugin's tables on this
//! device (`crate::review`), with the directory's word on each noted key
//! AS THIS INSTANCE LAST READ IT (`reads`): the word `key_of` or
//! `key_reply` found the key changed by, or a read made for the list. The
//! list is made again, and the open queries answered again:
//! - when this instance notes a key as changed (`key_of`, `key_reply`),
//!   adopts one (`adopt_key`, `review_key`), dismisses an answer
//!   (`dismiss_key`), notes an app as full, or reads another word on a
//!   noted key than it held: FROM THE TABLES AND THE WORDS HELD, with no
//!   read of the node for a key whose word is held;
//! - when a query that selects it is opened: the same, and a noted key
//!   whose word this instance does not hold (noted before it started, or
//!   by another instance of the plugin on this device) is read once;
//! - on `refresh` and on the one-shot `changed_keys`: every noted key is
//!   read now.
//!
//! A read that fails is the field's error, with the reason, until a later
//! making of the list reads that key.
//!
//! THE PUBLISHED KEYS are the directory's (`myPublishedKeys` of its query
//! service, which answers the asking account every published key row of
//! its own by the primary keys of the three tables). What makes the
//! directory be asked:
//! - THE FIRST QUERY that selects them: while one is open the plugin keeps
//!   ONE subscription to its service, and the subscription's query is
//!   `myPublishedKeys`: its answer is the first read.
//! - AN EVENT ([`KeyRootsUi::KeyPublished`], read by the directory's own
//!   declaration, [`event`]) that names the signed-in account: asked
//!   again, once, at the block of the event or later. Several in one
//!   block are one read.
//! - `refresh`: once, now.
//! - A QUERY THAT IS OPENED while the directory's events are not
//!   followed, or while the last read is a failure: once, now.
//! - FOLLOWING BEGINS AGAIN after a break: the new subscription's own
//!   answer replaces what is held. Nothing more is read for it.
//!
//! WHAT IS HELD IS REPLACED WHOLE by an answer, unless the answer is of
//! an earlier block than what is held: that one is dropped.
//!
//! THE SUBSCRIPTION ([`follow`]). When it ends, for whatever reason, the
//! plugin subscribes again AT ONCE and keeps no pause of its own: the host
//! holds the next subscription until the node can be asked. A node that
//! is full ANSWERS the subscription's query and then ends it; so
//! following counts as begun only with the first update AFTER the answer,
//! and the answer of a subscription that is not the first is used only
//! then.

use crate::api::live::{ChangedKey, ChangedKeys, PublishedKey, PublishedKeys};
use crate::api::{self, AccountRead};
use crate::query::Held;
use key_roots_core::ui::KeyRootsUi;
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::{
    self as pcp, host, rt,
    stamp::{self, Stamp},
    Error, Result, Signal,
};
use serde::Deserialize;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// A noted key, as its row on the device is keyed: the account's NUMBER,
/// and the app's ([`api::NO_APP`]: the account's own key).
pub type Noted = (AccountNumber, AccountNumber);

/// How the list of changed keys is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// From the directory's word as this instance holds it; a noted key
    /// whose word it does not hold is read, once.
    Held,
    /// Every noted key is read now.
    Fresh,
}

/// Where the one subscription to the directory's events is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Status {
    /// No live query selects the published keys (or nobody is signed in).
    #[default]
    Idle,
    /// The first one was asked for, and its events have not begun.
    Starting,
    /// The node sends this plugin the directory's events.
    Following,
    /// It ended, and the next one has not begun to be followed.
    Ended,
}

#[derive(Default)]
struct State {
    /// The open live queries: whether each selects the changed keys, the
    /// published keys.
    readers: BTreeMap<u64, (bool, bool)>,
    next: u64,

    // ---- the keys that changed
    /// The directory's word on a noted key, as this instance last read it.
    reads: BTreeMap<Noted, AccountRead>,
    /// The list as last made, or why it could not be. None: not made.
    list: Option<std::result::Result<ChangedKeys, String>>,
    /// The making `list` is of (see [`begin`]).
    listed: u64,
    /// The makings begun.
    begun: u64,
    /// The list is to be made again, this way.
    stale: Option<Look>,
    /// It is being made by the plugin's own task.
    listing: bool,

    // ---- the published keys
    /// The account's rows as last answered. None: not read.
    rows: Option<PublishedKeys>,
    /// The block `rows` is as of.
    block: Option<Stamp>,
    /// The last read failed: why, in words.
    error: Option<String>,
    status: Status,
    /// The directory is being asked now.
    reading: bool,
}

impl State {
    fn watched(&self) -> bool {
        self.readers.values().any(|(changed, _)| *changed)
    }
    fn published(&self) -> bool {
        self.readers.values().any(|(_, published)| *published)
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// Something a live query may select changed.
    static CHANGED: Signal = Signal::new();
    /// The directory was heard from, a read of it ended, or the list was made.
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

// ------------------------------------------------- the keys that changed

/// The list of changed keys, for one run of a query.
pub fn changed_held() -> Held<ChangedKeys> {
    with(|s| match &s.list {
        Some(Ok(list)) => Held::Is(list.clone()),
        Some(Err(why)) => Held::Failed(why.clone()),
        None => Held::Nothing,
    })
}

/// The directory's word on a noted key, as this instance holds it.
pub fn read_of(key: &Noted) -> Option<AccountRead> {
    with(|s| s.reads.get(key).cloned())
}

/// A making of the list begins: its number. What a making that began
/// later found is never replaced by this one's ([`made`]).
pub fn begin() -> u64 {
    with(|s| {
        s.begun += 1;
        s.begun
    })
}

/// The list as live queries say it.
fn live_list(keys: &api::ChangedKeys) -> ChangedKeys {
    ChangedKeys {
        keys: keys
            .keys
            .iter()
            .map(|key| ChangedKey {
                account: key.account.clone(),
                app: key.app.clone(),
                was: key.was.clone(),
                now: key.now.clone(),
                answer: key.answer,
            })
            .collect(),
        more: keys.more,
        full: keys.full.clone(),
    }
}

/// What the making `number` found is what is held from now on, unless a
/// making that began later was held before it. The open queries are told
/// if that changed.
pub fn made(number: u64, found: &Result<crate::Reviewed>) {
    let list = match found {
        Ok(found) => match &found.unread {
            None => Ok(live_list(&found.keys)),
            Some(why) => Err(format!("the key roots directory could not be read: {why}")),
        },
        Err(error) => Err(error.text().to_string()),
    };
    let changed = with(|s| {
        if number < s.listed {
            return false;
        }
        s.listed = number;
        let changed = s.list.as_ref() != Some(&list);
        s.list = Some(list);
        changed
    });
    heard();
    if changed {
        announce();
    }
}

/// The list is being made by one task. When the task ends, or is dropped
/// where it waits, it no longer is, and whoever waits is told.
struct Listing;

impl Drop for Listing {
    fn drop(&mut self) {
        // (Not while the state is in use: a task dropped then is dropped
        // by the runtime, never from inside the plugin's own borrow.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.listing = false;
            }
        });
        let _ = HEARD.try_with(Signal::notify_all);
    }
}

/// Makes the list for as long as it is asked to be made again: one
/// making at a time, and what was asked meanwhile is one more.
async fn list() -> Result<()> {
    let listing = Listing;
    while let Some(look) = with(|s| s.stale.take()) {
        let number = begin();
        let found = crate::review(look).await;
        made(number, &found);
    }
    drop(listing);
    Ok(())
}

/// Has the list made again, by the plugin's own task.
fn relist(look: Look) {
    let start = with(|s| {
        s.stale = Some(match s.stale {
            Some(Look::Fresh) => Look::Fresh,
            _ => look,
        });
        !std::mem::replace(&mut s.listing, true)
    });
    if start {
        pcp::spawn(list());
    }
}

/// Returns when the list is as it was asked to be.
async fn listed() {
    loop {
        let heard = HEARD.with(Signal::wait);
        if with(|s| !s.listing && s.stale.is_none() && s.list.is_some()) {
            return;
        }
        heard.await;
    }
}

/// Has the list of changed keys, for a live query that is about to be
/// answered. A query that was just opened has it made again (the tables
/// may hold what another instance wrote).
pub async fn changed_current(just_opened: bool) {
    if just_opened || with(|s| s.list.is_none() && !s.listing) {
        relist(Look::Held);
    }
    listed().await;
}

/// The directory's word `read` on `key` was read by a making of the list.
pub fn learned(key: &Noted, read: &AccountRead) {
    with(|s| {
        s.reads.insert(*key, read.clone());
    });
}

/// The directory could not be read for `key`: nothing is held of it.
/// `key` is no longer noted (its row was dropped): the same.
pub fn forget(key: &Noted) {
    with(|s| {
        s.reads.remove(key);
    });
}

/// The whole table of noted keys was gone through, and these are its
/// rows: what is held of any other key is dropped.
pub fn only(noted: &BTreeSet<Noted>) {
    with(|s| s.reads.retain(|key, _| noted.contains(key)));
}

/// THIS INSTANCE NOTED `key` AS CHANGED (its row is written), by the
/// directory's word `read`. The open queries are answered again from the
/// tables and that word: the node is not read for it.
pub fn noted(key: Noted, read: &AccountRead) {
    let again = with(|s| s.reads.insert(key, read.clone()).as_ref() != Some(read) && s.watched());
    if again {
        relist(Look::Held);
    }
}

/// A call read the directory's word on `key` for its own purpose. If the
/// key is noted here and the word is another than held, the list is made
/// again from it.
pub fn looked(key: &Noted, read: &AccountRead) {
    let again = with(|s| match s.reads.get_mut(key) {
        Some(held) if held != read => {
            *held = read.clone();
            s.watched()
        }
        _ => false,
    });
    if again {
        relist(Look::Held);
    }
}

/// This instance wrote a table the list is made from (a key adopted, an
/// answer that differs kept or dismissed, an app noted as full): made
/// again, from the tables and the words held.
pub fn wrote() {
    if with(|s| s.watched()) {
        relist(Look::Held);
    }
}

/// The same, where what was written is of `key` and matters only if the
/// key is noted here.
pub fn wrote_of(key: &Noted) {
    if with(|s| s.reads.contains_key(key) && s.watched()) {
        relist(Look::Held);
    }
}

// ---------------------------------------------------- the published keys

/// What is held of the account's published keys, for one run of a query.
pub fn published_held() -> Held<PublishedKeys> {
    with(|s| match (&s.error, &s.rows) {
        (Some(why), _) => Held::Failed(why.clone()),
        (None, Some(rows)) => Held::Is(rows.clone()),
        (None, None) => Held::Nothing,
    })
}

/// The block the published keys held are as of (0: none says one).
pub fn as_of() -> u32 {
    with(|s| s.block.as_ref().map_or(0, |block| block.number))
}

/// What an answer says of itself (`Live::followed`): false once a
/// subscription has ended and until the next is followed. (The first one,
/// asked for and not yet followed, counts as followed: what is held then
/// was read just now; if it comes to nothing the answer is given again,
/// saying so.)
pub fn followed() -> bool {
    with(|s| matches!(s.status, Status::Starting | Status::Following))
}

/// The account `name`, if it is an account's name.
pub fn account(name: &str) -> Option<AccountNumber> {
    AccountNumber::from_exact(name)
        .ok()
        .filter(|account| account.value != 0)
}

/// The query the directory is asked: every published key row of the
/// asking account (its own row, its roots, its key for each app), and
/// whether it has more app keys than are listed.
pub const ASKED: &str = "query { myPublishedKeys { rows { app kind } more } }";

/// The rows of an answer of the directory, as it wrote them. A refusal is
/// the directory's own sentence; an answer that is not one, or a row that
/// is not a key, is a failure and never "no keys".
pub fn rows_of(answer: &[u8]) -> Result<PublishedKeys> {
    #[derive(Deserialize)]
    struct Row {
        app: String,
        kind: u32,
    }
    #[derive(Deserialize)]
    struct Rows {
        rows: Vec<Row>,
        more: bool,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        #[serde(default)]
        my_published_keys: Option<Rows>,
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
        .map_err(|_| Error::new("the key roots directory's answer could not be read"))?;
    if let Some(refusal) = answer.errors.as_ref().and_then(|errors| errors.first()) {
        return Err(Error::new(if refusal.message.is_empty() {
            "the key roots directory refused".to_string()
        } else {
            refusal.message.clone()
        }));
    }
    let said = answer
        .data
        .and_then(|data| data.my_published_keys)
        .ok_or_else(|| Error::new("the key roots directory's answer has no list of keys"))?;
    let mut keys = Vec::with_capacity(said.rows.len());
    for row in said.rows {
        // A key for an app names the app; the account's own row and its
        // roots name none. Any other kind is not one.
        let a_key = match u8::try_from(row.kind).unwrap_or(0) {
            key_roots_core::KIND_PLAIN | key_roots_core::KIND_EXTENDED => {
                account(&row.app).is_some()
            }
            key_roots_core::KIND_ACCOUNT | key_roots_core::KIND_ROOTS => row.app.is_empty(),
            _ => false,
        };
        if !a_key {
            return Err(Error::new(
                "the key roots directory's answer has a row that is not a key",
            ));
        }
        keys.push(PublishedKey {
            app: row.app,
            kind: row.kind,
        });
    }
    Ok(PublishedKeys {
        rows: keys,
        more: said.more,
    })
}

/// Puts an answer of the directory (the account's rows, of `block`), or
/// the failure to get one, into what is held. Whether anything held
/// changed.
///
/// AN ANSWER OF AN EARLIER BLOCK THAN WHAT IS HELD IS DROPPED (an answer
/// that was on its way while a later one arrived): what is held stays.
fn take(read: Result<PublishedKeys>, block: Option<Stamp>) -> bool {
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

/// The directory is being asked by one task. When the task ends, or is
/// dropped where it waits, it no longer is, and whoever waits is told.
struct Reading;

impl Drop for Reading {
    fn drop(&mut self) {
        // (Not while the state is in use: see `Listing`'s drop.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.reading = false;
            }
        });
        let _ = HEARD.try_with(Signal::notify_all);
    }
}

/// Asks the directory once: now, or (`at_least`) at that block or later.
/// What it says is put into what is held, and the open queries are told
/// if that changed. One read is out at a time, in the order asked: an
/// answer never comes after that of a read asked later.
async fn read(at_least: Option<u32>) {
    loop {
        let ended = HEARD.with(Signal::wait);
        if with(|s| !std::mem::replace(&mut s.reading, true)) {
            break;
        }
        ended.await;
    }
    let reading = Reading;
    let got = match at_least {
        Some(block) => host::read_at(ASKED, block).await,
        None => host::read(ASKED).await,
    };
    let (read, block) = match got {
        Ok(read) => (rows_of(&read.body), read.block),
        Err(error) => (Err(error), None),
    };
    let changed = take(read, block);
    drop(reading);
    if changed {
        announce();
    }
}

/// Has the published keys as the directory has them, for a live query
/// that is about to be answered: a query that was just opened asks the
/// directory once if its events are not followed or the last read failed;
/// nothing else is asked. Returns when something is held (rows, or why
/// there are none).
pub async fn published_current(just_opened: bool) {
    if just_opened && with(|s| s.status == Status::Ended || s.error.is_some()) {
        // (A read that is out now is this query's too: the pages of one
        // view as it opens are one read.)
        let ended = HEARD.with(Signal::wait);
        if with(|s| s.reading) {
            ended.await;
        } else {
            read(None).await;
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

/// THE PERSON'S PRESS: what the open live queries select is read once,
/// now. With none open nothing is read: nothing would be answered, and a
/// query reads when it is opened.
pub async fn refresh() {
    let (watched, published) = with(|s| (s.watched(), s.published()));
    if watched {
        relist(Look::Fresh);
    }
    if published {
        read(None).await;
    }
    if watched {
        listed().await;
    }
}

// ---------------------------------------------------- the open live queries

/// An open live query. While one that selects the published keys is open
/// (and somebody is signed in) the directory's events are followed.
/// Dropped (the query was withdrawn), it is forgotten.
pub struct Reader {
    id: u64,
    opened: Cell<bool>,
    selects: Cell<(bool, bool)>,
}

impl Reader {
    pub fn open() -> Reader {
        let id = with(|s| {
            s.next += 1;
            s.readers.insert(s.next, (false, false));
            s.next
        });
        Reader {
            id,
            opened: Cell::new(true),
            selects: Cell::new((false, false)),
        }
    }

    /// Whether the query was opened just now and has not been asked this
    /// before: once true, then false.
    pub fn just_opened(&self) -> bool {
        self.opened.replace(false)
    }

    /// What the query selects (the changed keys, the published keys), as
    /// was found when it was opened. With the first that selects the
    /// published keys, the directory's events begin to be followed.
    pub fn selects(&self, changed: bool, published: bool) {
        self.selects.set((changed, published));
        let user = host::user();
        let start = with(|s| {
            s.readers.insert(self.id, (changed, published));
            let start = published && s.status == Status::Idle && !user.is_empty();
            if start {
                s.status = Status::Starting;
            }
            start
        });
        if start {
            pcp::spawn(follow());
        }
    }

    pub fn changed(&self) -> bool {
        self.selects.get().0
    }

    pub fn published(&self) -> bool {
        self.selects.get().1
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // (Not while the state is in use: see `Listing`'s drop.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.readers.remove(&self.id);
            }
        });
    }
}

// ------------------------------------------------- the directory's events

/// The directory's event in what a subscriber is sent (a packed body: the
/// emitting service, which of its events, the data), read by the
/// directory's own declaration, if it is one of `service`'s.
pub fn event(body: &[u8], service: u64) -> Option<KeyRootsUi> {
    let (emitter, index, data) = event_wire::unpack_body(body)?;
    if emitter != service {
        return None;
    }
    KeyRootsUi::decode(1u64 << index, data)
}

/// Whether the event says that a published key of `user` changed.
fn names(event: &KeyRootsUi, user: AccountNumber) -> bool {
    match event {
        KeyRootsUi::KeyPublished { account, .. } => *account == user,
    }
}

/// No live query selects the published keys any more: the subscription is
/// let go of, and what was held with it (it would not be kept as the
/// directory has it).
fn over() -> bool {
    with(|s| {
        let over = !s.published();
        if over {
            s.status = Status::Idle;
            s.rows = None;
            s.block = None;
            s.error = None;
        }
        over
    })
}

/// Follows the directory's events for as long as a live query selects the
/// published keys: one subscription, and when it ends the next, at once.
/// THE HOST holds a subscription until the node can be asked; nothing
/// here pauses, and nothing here reads because time passed.
async fn follow() -> Result<()> {
    // WHO IS SIGNED IN, BY NUMBER, as the runtime says it
    // (`rt::user_number`): no text of the account is read here. (The
    // number of nobody: none, and no event is the user's.) The service
    // the runtime says by its name alone, so that one is read.
    let me = Some(rt::user_number()).filter(|me| me.value != 0);
    let service = account(&host::service());
    loop {
        // Whether this subscription's answer came, and the answer itself
        // where it waits for its events to begin.
        let mut answered = false;
        let mut kept: Option<(Result<PublishedKeys>, Stamp)> = None;
        let mut ended = Error::new("the subscription ended");
        let mut updates = host::subscribe(ASKED);
        loop {
            let update = updates.next().await;
            if over() {
                heard();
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
                read(Some(update.block)).await;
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
                    "the key roots directory could not be followed: {}",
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
