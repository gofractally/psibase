//! The plugin's picture of profiles: what it has read of the chain, kept in
//! its own memory, and what the user did here that the chain has not yet
//! said. Every answer (a call's, a live query's) is made from it. It is
//! built as it is asked about and gone with the instance: nothing of it is
//! kept anywhere else, and nothing repairs it.
//!
//! HOW IT LEARNS OF A CHANGE.
//! - The user's own (words, provider, picture): at once, as an UNCONFIRMED
//!   change laid over what is held; when the chain has applied it, what is
//!   held is replaced as of that block; if the chain refuses, the change is
//!   dropped and what was held shows again.
//! - Anybody's, FOLLOWED: the service says every change of a profile to
//!   everybody (`profiles_core::ui::ProfilesUi::Changed`, with the new
//!   values). While a live query is open the plugin keeps ONE subscription
//!   to its service; an event for an account whose row is held replaces
//!   that row's parts, and the open queries are answered again. An event
//!   for an account that is not held is dropped. Nothing is read. (An
//!   event that says a picture changed: when its block is the chain's
//!   head, see below.)
//!
//! WHOSE A ROW IS. An account is a NUMBER, and what is held of an account
//! is held by its number: the service's event names the account by its
//! number, a query by one of its texts, the host says who is signed in by
//! the NAME, and for an account whose name does not fit the number (a
//! hashed account) the text of the number is `#…` and never the name
//! (`psibase_client_plugin::names`, gofractally/psibase#2718). Held by a
//! text, the signed-in account's own row was not the one its own events
//! and its own profile as anybody asks for it are of.
//! - Anybody's, NOT FOLLOWED (the node has no place for another
//!   subscriber, nobody is signed in, the connection was lost and is not
//!   yet back): NOTHING IS READ AS TIME PASSES. What a query selects is
//!   read from the node when the query is OPENED, and once after a change
//!   of the user's own was applied; a call (`profile`, `profiles`,
//!   `provider`) reads what it is asked for. Every answer of a live query
//!   says which of the two it is (`Live::followed`).
//!
//! A PICTURE'S NEW ADDRESS WAITS FOR THE HEAD ([`head_is`]). The node sends
//! a transaction's events when the transaction is applied, before its
//! block is the chain's head, and the service's host answers a picture's
//! bytes from the head: a view told at once of a picture changed in block
//! N asks the picture's address while the head is N-1, is answered the
//! picture from before (or none) and keeps it. So an update of the
//! subscription that says the picture of a held account changed (set or
//! taken down) is put into what is held only when the host says the head
//! is its block or a later one (`host::subscribe_head`, let go of as soon
//! as it has said so): ALL of that update, and every update after it in
//! its turn, so that the name, the words and whether there is a picture
//! never run ahead of the address. Nothing is read for it and no time is
//! counted. The user's own change needs no such wait: the host answers a
//! transaction when its block is published. THIS IS THE PLUGIN'S OWN CURE
//! UNTIL A READ CAN NAME ITS BLOCK IN THE ADDRESS (gofractally/psibase#3129:
//! the node then waits for that block itself, as it does for the reads the
//! host makes, gofractally/psibase#2425). It is taken out then, and not
//! kept as a second way.
//!
//! THE SUBSCRIPTION ([`follow`]). When it ends, for whatever reason, the
//! plugin subscribes again AT ONCE and keeps no pause of its own: the host
//! holds the next subscription until the node can be asked (see
//! `psibase_client_plugin::host::Update`). A node that is full ANSWERS the
//! subscription's query and then ends it, again and again; so following
//! counts as begun only with the first update AFTER the answer (the next
//! block), and an answer alone changes nothing and reads nothing. When
//! following begins, what is held as of a block before the subscription's
//! answer may have missed a change: of that, what the open queries select
//! is read once, and the rest when it is next asked for.

use crate::api::Words;
use profiles_core::ui::ProfilesUi;
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::{self as pcp, host, stamp::Stamp, Error, Result, Signal};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// The most accounts one query to the service names.
const READ_AT_ONCE: usize = 50;

/// An account's profile as last read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    /// Whether the account has made a profile.
    pub found: bool,
    pub display_name: String,
    pub bio: String,
    /// Where its picture is; empty: it has none.
    pub picture: String,
    /// The block in which the picture was last seen to change (0: not
    /// since it was first read).
    pub picture_block: u32,
    /// The block this is as of: what is of an earlier block never replaces it.
    pub block: Option<Stamp>,
    /// The first block whose events are not yet in this: the block after
    /// the one it was read at; the block of the user's own change or of
    /// the last event put into it (more of that block may follow).
    pub events_from: u32,
    /// It may have missed a change: it is read before it is answered from.
    pub stale: bool,
}

/// An account's preferred provider as last read (empty: it names none).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Provider {
    pub origin: String,
    pub block: Option<Stamp>,
    /// As [`Row::events_from`].
    pub events_from: u32,
    /// As [`Row::stale`].
    pub stale: bool,
}

/// What the user did to their picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PictureChange {
    Set {
        content_type: String,
        image: Vec<u8>,
    },
    Removed,
}

/// What the user did here and the chain has not yet said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub words: Option<Words>,
    pub provider: Option<String>,
    pub picture: Option<PictureChange>,
}

/// What the rows an open live query selected last time were: the
/// accounts, each by its number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reads {
    pub profiles: BTreeSet<AccountNumber>,
    pub providers: BTreeSet<AccountNumber>,
}

impl Reads {
    pub fn is_empty(&self) -> bool {
        self.profiles.is_empty() && self.providers.is_empty()
    }
}

/// Where the one subscription to the service's events is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Status {
    /// No live query is open: there is none.
    #[default]
    Idle,
    /// Asked for, and the host has not yet said how it went.
    Starting,
    /// The node sends this plugin the service's events.
    Following,
    /// It ended, and the next one has not begun to be followed.
    Ended,
}

#[derive(Default)]
struct State {
    rows: BTreeMap<AccountNumber, Row>,
    providers: BTreeMap<AccountNumber, Provider>,
    /// In the order they were made.
    unconfirmed: Vec<(u64, Change)>,
    /// The open live queries, and what each selected last.
    readers: BTreeMap<u64, Reads>,
    /// What is being asked of the node now.
    reading: Reads,
    /// Of what is being asked of the node: what was asked before following
    /// began, whose answer may be of a block before it.
    asked_before: Reads,
    status: Status,
    /// While following: the block of the subscription's answer. The
    /// events of every block after it are delivered.
    follow_from: u32,
    next: u64,
}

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

/// The signal every live query waits on.
pub fn changed() -> Signal {
    CHANGED.with(Signal::clone)
}

/// Says that something a live query may select changed: each open query is
/// evaluated again, and answered again if its answer differs.
pub fn announce() {
    CHANGED.with(Signal::notify_all);
}

/// The latest block what is held of `selected` is as of: the block an
/// answer made from it is as of. (0: nothing of it says a block.)
pub fn as_of(selected: &Reads) -> u32 {
    let number = |block: &Option<Stamp>| block.as_ref().map_or(0, |b| b.number);
    with(|s| {
        let rows = selected
            .profiles
            .iter()
            .filter_map(|account| s.rows.get(account))
            .map(|row| number(&row.block));
        let providers = selected
            .providers
            .iter()
            .filter_map(|account| s.providers.get(account))
            .map(|held| number(&held.block));
        rows.chain(providers).max().unwrap_or(0)
    })
}

/// Whether the node sends this plugin the service's events now: what is
/// held and not stale is as the chain has it, and is answered from.
pub fn following() -> bool {
    with(|s| s.status == Status::Following)
}

/// What an answer says of itself ([`pcp::live::Live::followed`]): false
/// once a subscription has ended and until the next is followed. (Asked
/// for and not yet heard of counts as followed: what is held then was
/// read just now, and what it missed until following begins is read
/// then; if the subscription comes to nothing the answer is given again,
/// saying so.)
pub fn followed() -> bool {
    with(|s| matches!(s.status, Status::Starting | Status::Following))
}

/// The row held of `account`.
pub fn row(account: AccountNumber) -> Option<Row> {
    with(|s| s.rows.get(&account).cloned())
}

/// The provider held of `account`.
pub fn provider(account: AccountNumber) -> Option<String> {
    with(|s| s.providers.get(&account).map(|held| held.origin.clone()))
}

/// Of `wanted`, what is not held or may have missed a change.
pub fn to_read(wanted: &Reads) -> Reads {
    with(|s| Reads {
        profiles: wanted
            .profiles
            .iter()
            .filter(|account| !s.rows.get(*account).is_some_and(|row| !row.stale))
            .cloned()
            .collect(),
        providers: wanted
            .providers
            .iter()
            .filter(|account| !s.providers.get(*account).is_some_and(|held| !held.stale))
            .cloned()
            .collect(),
    })
}

/// What is held of `wanted` is read before it is next answered from.
pub fn stale(wanted: &Reads) {
    with(|s| {
        for account in &wanted.profiles {
            if let Some(row) = s.rows.get_mut(account) {
                row.stale = true;
            }
        }
        for account in &wanted.providers {
            if let Some(held) = s.providers.get_mut(account) {
                held.stale = true;
            }
        }
    })
}

/// Has `wanted` held as the node has it: from what is held while the
/// service's events are followed, and read from the node otherwise.
/// Whether anything held changed.
pub async fn current(wanted: &Reads) -> Result<bool> {
    if !following() {
        stale(wanted);
    }
    ensure(wanted).await
}

// ------------------------------------------------- the user's own changes

/// The user's unconfirmed changes, laid over one another in the order made.
pub fn unconfirmed() -> Option<Change> {
    with(|s| {
        if s.unconfirmed.is_empty() {
            return None;
        }
        let mut all = Change::default();
        for (_, change) in &s.unconfirmed {
            if let Some(words) = &change.words {
                all.words = Some(words.clone());
            }
            if let Some(origin) = &change.provider {
                all.provider = Some(origin.clone());
            }
            if let Some(picture) = &change.picture {
                all.picture = Some(picture.clone());
            }
        }
        Some(all)
    })
}

/// The user did this now: it shows at once, marked as not yet confirmed.
/// The handle is given to [`confirm`] or [`drop_change`].
pub fn begin(change: Change) -> u64 {
    let id = with(|s| {
        s.next += 1;
        let id = s.next;
        s.unconfirmed.push((id, change));
        id
    });
    announce();
    id
}

/// The chain refused it (or it never got there): what was held shows again.
pub fn drop_change(id: u64) {
    with(|s| s.unconfirmed.retain(|(held, _)| *held != id));
    announce();
}

/// The chain applied it, in `block`: what is held of the user is what they
/// said, as of that block, and a read answered at an earlier block never
/// puts the old back. (What is already held as of that block or a later
/// one has it: the service's event of it, or a read, came first.)
///
/// While the service's events are not followed, what the open queries
/// select is then read from the node, once.
///
/// `user` is the name the host says is signed in. What is held of that
/// account is held by its NUMBER, as the service's event of this same
/// change names it, and its picture is at the text of the number, where
/// the service serves it.
pub fn confirm(id: u64, user: &str, block: Option<Stamp>) {
    let account = AccountNumber::from_exact(user)
        .ok()
        .filter(|account| account.value != 0);
    let known = with(|s| {
        let Some(at) = s.unconfirmed.iter().position(|(held, _)| *held == id) else {
            return false;
        };
        let (_, change) = s.unconfirmed.remove(at);
        // (A name that is no account's: there is nothing to hold it under.)
        let Some(account) = account else {
            return true;
        };
        let number = block.as_ref().map_or(0, |b| b.number);
        let has_it = |held: &Option<Stamp>| {
            block.is_some() && held.as_ref().is_some_and(|held| held.number >= number)
        };
        if !s.rows.get(&account).is_some_and(|row| has_it(&row.block)) {
            if let Some(words) = change.words {
                // (Its picture is not changed by this: it is the one held, if any.)
                let row = s.rows.entry(account).or_default();
                row.found = true;
                row.display_name = words.display_name;
                row.bio = words.bio;
                row.block = block.clone();
                row.events_from = number;
            }
            if let Some(picture) = change.picture {
                // (An account of which nothing is held has nothing to change:
                // it is read when it is asked about.)
                if let Some(row) = s.rows.get_mut(&account) {
                    row.picture = match picture {
                        PictureChange::Set { .. } => format!("/avatar/{account}"),
                        PictureChange::Removed => String::new(),
                    };
                    row.picture_block = number;
                    row.block = block.clone();
                    row.events_from = number;
                }
            }
        }
        if let Some(origin) = change.provider {
            if !s
                .providers
                .get(&account)
                .is_some_and(|held| has_it(&held.block))
            {
                s.providers.insert(
                    account,
                    Provider {
                        origin,
                        block,
                        events_from: number,
                        stale: false,
                    },
                );
            }
        }
        true
    });
    announce();
    if known && !following() {
        pcp::spawn(read_selected());
    }
}

/// What the open live queries select, all of it.
fn selected() -> Reads {
    with(|s| {
        let mut all = Reads::default();
        for reads in s.readers.values() {
            all.profiles.extend(reads.profiles.iter().cloned());
            all.providers.extend(reads.providers.iter().cloned());
        }
        all
    })
}

/// What the open live queries select is read from the node, once; they
/// are answered again if it changed.
async fn read_selected() -> Result<()> {
    let wanted = selected();
    stale(&wanted);
    if ensure(&wanted).await? {
        announce();
    }
    Ok(())
}

// ------------------------------------------------------- reading the node

/// One query for all of it: `p<i>`/`a<i>` an account's profile and where
/// its picture is, `v<i>` an account's provider. (An account is named by
/// the text of its number.)
fn text(profiles: &[AccountNumber], providers: &[AccountNumber]) -> String {
    let mut text = String::from("query {");
    for (i, name) in profiles.iter().enumerate() {
        // (Whether the account has a picture is the service's to say: the
        // address of a picture that is not there answers "not found".)
        text.push_str(&format!(
            r#" p{i}: profile(account: "{name}") {{ displayName bio }} a{i}: avatar(account: "{name}")"#
        ));
    }
    for (i, name) in providers.iter().enumerate() {
        text.push_str(&format!(r#" v{i}: provider(account: "{name}")"#));
    }
    text.push_str(" }");
    text
}

/// Asks the node and puts what it says into what is held. Whether anything
/// held changed.
async fn read_node(profiles: &[AccountNumber], providers: &[AccountNumber]) -> Result<bool> {
    let asked = text(profiles, providers);
    // Read with the block the answer is of. (A client without that
    // service: the plain query, whose answer says no block.)
    let read = match host::read(asked.clone()).await {
        Ok(read) => read,
        Err(_) => pcp::stamp::Stamped {
            body: host::query(asked).await?.into_bytes(),
            block: None,
        },
    };
    let answer: serde_json::Value = serde_json::from_slice(&read.body)
        .map_err(|e| Error::new(format!("the profiles service's answer: {e}")))?;
    let Some(data) = answer.get("data").filter(|data| data.is_object()) else {
        return Err(Error::new(format!(
            "the profiles service refused the query: {}",
            answer.get("errors").cloned().unwrap_or_default()
        )));
    };
    let word = |value: Option<&serde_json::Value>| {
        value
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    };
    let got = read.block;
    let number = got.as_ref().map_or(0, |b| b.number);
    Ok(with(|s| {
        // An answer that was asked for before following began and is of a
        // block before the subscription's answer may have missed a change:
        // it is read once more.
        let before = got.is_some() && s.status == Status::Following && number < s.follow_from;
        let events_from = if got.is_some() { number + 1 } else { 0 };
        let mut changed = false;
        for (i, name) in profiles.iter().enumerate() {
            let missed = s.asked_before.profiles.remove(name) && before;
            let held = s.rows.get(name);
            // An answer of an earlier block than what is held (the user's
            // own change, applied since; an answer that was on its way) is
            // dropped: what is held stays.
            if held.is_some_and(|held| {
                pcp::stamp::order(held.block.as_ref(), got.as_ref()) == pcp::stamp::Order::Older
            }) {
                // (It was asked about now, and what is held is later.)
                if let Some(held) = s.rows.get_mut(name) {
                    held.stale = false;
                }
                continue;
            }
            let profile = data.get(format!("p{i}")).filter(|p| p.is_object());
            let picture = word(data.get(format!("a{i}")));
            let row = Row {
                found: profile.is_some(),
                display_name: word(profile.and_then(|p| p.get("displayName"))),
                bio: word(profile.and_then(|p| p.get("bio"))),
                picture_block: match held {
                    Some(held) if held.picture != picture => number,
                    Some(held) => held.picture_block,
                    None => 0,
                },
                picture,
                block: got.clone(),
                events_from,
                stale: missed,
            };
            changed |= held.is_none_or(|held| {
                (held.found, &held.display_name, &held.bio, &held.picture)
                    != (row.found, &row.display_name, &row.bio, &row.picture)
            });
            s.rows.insert(*name, row);
        }
        for (i, name) in providers.iter().enumerate() {
            let missed = s.asked_before.providers.remove(name) && before;
            let held = s.providers.get(name);
            if held.is_some_and(|held| {
                pcp::stamp::order(held.block.as_ref(), got.as_ref()) == pcp::stamp::Order::Older
            }) {
                if let Some(held) = s.providers.get_mut(name) {
                    held.stale = false;
                }
                continue;
            }
            let origin = word(data.get(format!("v{i}")));
            changed |= held.is_none_or(|held| held.origin != origin);
            s.providers.insert(
                *name,
                Provider {
                    origin,
                    block: got.clone(),
                    events_from,
                    stale: missed,
                },
            );
        }
        changed
    }))
}

/// What one task is asking the node now. When the task ends, or is
/// dropped where it waits (its query was withdrawn), these are no longer
/// being read, and whoever waits for them asks for itself.
struct Asking {
    profiles: Vec<AccountNumber>,
    providers: Vec<AccountNumber>,
}

impl Drop for Asking {
    fn drop(&mut self) {
        // (Not while the state is in use: see `Reader`'s drop.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                for name in &self.profiles {
                    s.reading.profiles.remove(name);
                    s.asked_before.profiles.remove(name);
                }
                for name in &self.providers {
                    s.reading.providers.remove(name);
                    s.asked_before.providers.remove(name);
                }
            }
        });
        let _ = READ.try_with(Signal::notify_all);
    }
}

/// Has `wanted` held and not stale, asking the node for what is not (once,
/// whoever else wants the same just now). Whether anything held changed.
pub async fn ensure(wanted: &Reads) -> Result<bool> {
    let mut changed = false;
    loop {
        let missing = to_read(wanted);
        if missing.profiles.is_empty() && missing.providers.is_empty() {
            return Ok(changed);
        }
        // What another task is reading now is waited for, not read twice.
        let read = READ.with(Signal::wait);
        let (profiles, providers) = with(|s| {
            let profiles: Vec<AccountNumber> = missing
                .profiles
                .iter()
                .filter(|name| !s.reading.profiles.contains(*name))
                .take(READ_AT_ONCE)
                .cloned()
                .collect();
            let providers: Vec<AccountNumber> = missing
                .providers
                .iter()
                .filter(|name| !s.reading.providers.contains(*name))
                .take(READ_AT_ONCE)
                .cloned()
                .collect();
            s.reading.profiles.extend(profiles.iter().cloned());
            s.reading.providers.extend(providers.iter().cloned());
            (profiles, providers)
        });
        if profiles.is_empty() && providers.is_empty() {
            read.await;
            continue;
        }
        // (Noted as no longer being read when this ends, however it ends.)
        let asking = Asking {
            profiles,
            providers,
        };
        let result = read_node(&asking.profiles, &asking.providers).await;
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

// ------------------------------------------------- the service's events

/// The subscription's query: it is there to be answered, and the least
/// the service answers. (What the open queries select is read by itself.)
fn subscription() -> String {
    format!(r#"query {{ provider(account: "{}") }}"#, host::service())
}

/// What `body` says, if it is an event of this service, as a subscriber
/// is sent it.
fn event_of(body: &[u8]) -> Option<ProfilesUi> {
    let (service, index, data) = event_wire::unpack_body(body)?;
    if AccountNumber::from_exact(&host::service())
        .ok()
        .map(|s| s.value)
        != Some(service)
    {
        return None;
    }
    ProfilesUi::decode(1u64 << index, data)
}

/// One event of the service, as a subscriber is sent it, of `block`: put
/// into what is held of the account it names. Whether anything held
/// changed. An event of an account of which nothing is held, an event
/// that is already in what is held, and what is no event of this service
/// change nothing.
fn fold(body: &[u8], block: u32) -> bool {
    let Some(ProfilesUi::Changed {
        account,
        display_name,
        bio,
        picture,
        provider,
    }) = event_of(body)
    else {
        return false;
    };
    let as_of = |held: &mut Option<Stamp>| {
        if !held.as_ref().is_some_and(|held| held.number >= block) {
            *held = Some(Stamp {
                number: block,
                id: String::new(),
            });
        }
    };
    with(|s| {
        let mut changed = false;
        if let Some(row) = s
            .rows
            .get_mut(&account)
            .filter(|row| block >= row.events_from)
        {
            let before = row.clone();
            if let Some(display_name) = display_name {
                row.found = true;
                row.display_name = display_name.into_inner();
            }
            if let Some(bio) = bio {
                row.found = true;
                row.bio = bio.into_inner();
            }
            if let Some(has) = picture {
                row.picture = if has {
                    format!("/avatar/{account}")
                } else {
                    String::new()
                };
                row.picture_block = block;
            }
            if *row != before {
                row.events_from = block;
                as_of(&mut row.block);
                changed = true;
            }
        }
        if let Some(origin) = provider.map(|origin| origin.into_inner()) {
            if let Some(held) = s
                .providers
                .get_mut(&account)
                .filter(|held| block >= held.events_from)
            {
                if held.origin != origin {
                    held.origin = origin;
                    held.events_from = block;
                    as_of(&mut held.block);
                    changed = true;
                }
            }
        }
        changed
    })
}

/// The node sends the service's events of every block after `answered`
/// from now on: what is held as of an earlier block may have missed a
/// change. Of that, what the open queries select is read, once.
async fn begin_following(answered: u32) -> bool {
    with(|s| {
        s.status = Status::Following;
        s.follow_from = answered;
        s.asked_before = s.reading.clone();
        // (Read at that block or later, it has all of the blocks before
        // the events that come. Changed by an event or by the user in a
        // block, it may lack what came later in that same block.)
        for row in s.rows.values_mut() {
            row.stale |= row.events_from <= answered;
        }
        for held in s.providers.values_mut() {
            held.stale |= held.events_from <= answered;
        }
    });
    // (The node not answering now: what is stale is read when a query is
    // next evaluated.)
    let _ = ensure(&selected()).await;
    true
}

/// Whether `update` says that the picture of an account whose row is
/// held changed (set or taken down): what is waited with until its block
/// is the head ([`head_is`]).
fn says_picture(update: &host::Update) -> bool {
    update.events.iter().any(|body| {
        let Some(ProfilesUi::Changed {
            account,
            picture: Some(_),
            ..
        }) = event_of(body)
        else {
            return false;
        };
        with(|s| {
            s.rows
                .get(&account)
                .is_some_and(|row| update.block >= row.events_from)
        })
    })
}

/// A PICTURE'S NEW ADDRESS WAITS FOR THE HEAD (the notes at the top):
/// returns when the host says the chain's head is `block` or a later
/// one, and follows the head no longer than that. Nothing is read and no
/// time is counted. False: the head cannot be followed (the connection
/// it came on is gone), and nothing said that `block` is the head.
///
/// The plugin's own cure until a read can name its block in the address
/// (gofractally/psibase#3129): taken out then, not kept as a second way.
async fn head_is(block: u32) -> bool {
    let mut heads = host::subscribe_head();
    loop {
        match heads.next().await {
            Some(Ok(head)) if head.block >= block => return true,
            Some(Ok(_)) => {}
            _ => return false,
        }
    }
}

/// No query is open any more: the subscription is let go of. Whether so.
fn let_go() -> bool {
    with(|s| {
        let over = s.readers.is_empty();
        if over {
            s.status = Status::Idle;
            s.follow_from = 0;
        }
        over
    })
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
            if let_go() {
                return Ok(());
            }
            let Some(Ok(update)) = update else {
                break;
            };
            // A PICTURE'S NEW ADDRESS WAITS FOR THE HEAD: an update that
            // says a held account's picture changed is kept back, all of
            // it and so every update after it, until the host says its
            // block is the head: only then can the host answer the bytes
            // the view will ask for. (The plugin's own cure until a read
            // can name its block in the address, gofractally/psibase#3129:
            // taken out then, not kept as a second way.)
            if says_picture(&update) {
                // The head cannot be followed: nothing says the block is
                // the head, so nothing of it is said. As the
                // subscription's own end: what is held is read when
                // following begins again.
                if !head_is(update.block).await {
                    break;
                }
                // The last query was closed meanwhile: nobody is told.
                if let_go() {
                    return Ok(());
                }
            }
            let mut changed = false;
            for body in &update.events {
                changed |= fold(body, update.block);
            }
            match (update.answer.is_some(), answered) {
                (true, _) => answered = Some(update.block),
                // The first update after the answer: the events come.
                (false, Some(from)) if !following() => changed |= begin_following(from).await,
                _ => {}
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
