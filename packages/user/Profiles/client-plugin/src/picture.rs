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
//! - Anybody else's: the profiles service says nothing when a profile
//!   changes, and the node pushes nothing. So what is held is ASKED FOR
//!   AGAIN when it is older than [`FRESH_MS`] and is read: by a call, by a
//!   live query as it is evaluated, and, while live queries are open, by
//!   one task that wakes every [`FRESH_MS`] and reads, in one query, the
//!   rows those queries select and that have become that old.

use crate::api::Words;
use psibase_client_plugin::{self as pcp, host, stamp::Stamp, Error, Result, Signal};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// For how long a row that was read is answered from before the node is
/// asked again.
pub const FRESH_MS: u64 = 60_000;

/// For how long an answer that says the SIGNED-IN USER has NO profile (or
/// names no provider) is held: about two blocks, enough for what one page
/// asks as it opens, and no more.
///
/// It is the one answer that must not be held as [`FRESH_MS`] long. A
/// plugin that has just started holds nothing, so the node's first answer
/// is all it has; "you have no profile" is what a node says that is a block
/// behind the user's own first save (made in another session of theirs a
/// moment ago), and it is the answer the user ACTS on: the form is shown
/// empty, and saving it writes over what they had. Another account's
/// missing profile, and any profile that is there, are held as long as any.
pub const NONE_OF_MINE_FRESH_MS: u64 = 2_000;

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
    pub read_at: u64,
    /// The block this is as of: what is of an earlier block never replaces it.
    pub block: Option<Stamp>,
}

/// An account's preferred provider as last read (empty: it names none).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Provider {
    pub origin: String,
    pub read_at: u64,
    pub block: Option<Stamp>,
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

/// What the rows an open live query selected last time were.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reads {
    pub profiles: BTreeSet<String>,
    pub providers: BTreeSet<String>,
}

#[derive(Default)]
struct State {
    rows: BTreeMap<String, Row>,
    providers: BTreeMap<String, Provider>,
    /// In the order they were made.
    unconfirmed: Vec<(u64, Change)>,
    /// The latest block anything held is as of.
    head: u32,
    /// The open live queries, and what each selected last.
    readers: BTreeMap<u64, Reads>,
    /// What is being asked of the node now.
    reading: Reads,
    /// Whether the task that asks again is running.
    refreshing: bool,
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

/// The latest block anything held is as of.
pub fn head() -> u32 {
    with(|s| s.head)
}

fn fresh_for(account: &str, nothing: bool) -> u64 {
    if nothing && account == host::user() {
        NONE_OF_MINE_FRESH_MS
    } else {
        FRESH_MS
    }
}

fn row_is_fresh(account: &str, row: &Row, now: u64) -> bool {
    now.saturating_sub(row.read_at) < fresh_for(account, !row.found)
}

fn provider_is_fresh(account: &str, held: &Provider, now: u64) -> bool {
    now.saturating_sub(held.read_at) < fresh_for(account, held.origin.is_empty())
}

/// The row held of `account`, whatever its age.
pub fn row(account: &str) -> Option<Row> {
    with(|s| s.rows.get(account).cloned())
}

/// The provider held of `account`, whatever its age.
pub fn provider(account: &str) -> Option<String> {
    with(|s| s.providers.get(account).map(|held| held.origin.clone()))
}

/// Of `wanted`, what is not held or is held for longer than it is answered from.
pub fn to_read(wanted: &Reads) -> Reads {
    let now = pcp::now_ms();
    with(|s| Reads {
        profiles: wanted
            .profiles
            .iter()
            .filter(|account| {
                !s.rows
                    .get(*account)
                    .is_some_and(|row| row_is_fresh(account, row, now))
            })
            .cloned()
            .collect(),
        providers: wanted
            .providers
            .iter()
            .filter(|account| {
                !s.providers
                    .get(*account)
                    .is_some_and(|held| provider_is_fresh(account, held, now))
            })
            .cloned()
            .collect(),
    })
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
/// puts the old back.
pub fn confirm(id: u64, user: &str, block: Option<Stamp>) {
    let now = pcp::now_ms();
    with(|s| {
        let Some(at) = s.unconfirmed.iter().position(|(held, _)| *held == id) else {
            return;
        };
        let (_, change) = s.unconfirmed.remove(at);
        let number = block.as_ref().map_or(0, |b| b.number);
        s.head = s.head.max(number);
        if let Some(words) = change.words {
            // (Its picture is not changed by this: it is the one held, if any.)
            let row = s.rows.entry(user.to_string()).or_default();
            row.found = true;
            row.display_name = words.display_name;
            row.bio = words.bio;
            row.read_at = now;
            row.block = block.clone();
        }
        if let Some(picture) = change.picture {
            // (An account of which nothing is held has nothing to change:
            // it is read when it is asked about.)
            if let Some(row) = s.rows.get_mut(user) {
                row.picture = match picture {
                    PictureChange::Set { .. } => format!("/avatar/{user}"),
                    PictureChange::Removed => String::new(),
                };
                row.picture_block = number;
                row.read_at = now;
                row.block = block.clone();
            }
        }
        if let Some(origin) = change.provider {
            s.providers.insert(
                user.to_string(),
                Provider {
                    origin,
                    read_at: now,
                    block,
                },
            );
        }
    });
    announce();
}

// ------------------------------------------------------- reading the node

/// One query for all of it: `p<i>`/`a<i>` an account's profile and where
/// its picture is, `v<i>` an account's provider.
fn text(profiles: &[String], providers: &[String]) -> String {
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
async fn read_node(profiles: &[String], providers: &[String]) -> Result<bool> {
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
    let now = pcp::now_ms();
    let got = read.block;
    let number = got.as_ref().map_or(0, |b| b.number);
    Ok(with(|s| {
        s.head = s.head.max(number);
        let mut changed = false;
        for (i, name) in profiles.iter().enumerate() {
            let held = s.rows.get(name);
            // An answer of an earlier block than what is held (the user's
            // own change, applied since; an answer that was on its way) is
            // dropped: what is held stays.
            if held.is_some_and(|held| {
                pcp::stamp::order(held.block.as_ref(), got.as_ref()) == pcp::stamp::Order::Older
            }) {
                // (It was asked about now, and what is held is later.)
                if let Some(held) = s.rows.get_mut(name) {
                    held.read_at = now;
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
                read_at: now,
                block: got.clone(),
            };
            changed |= held.is_none_or(|held| {
                (held.found, &held.display_name, &held.bio, &held.picture)
                    != (row.found, &row.display_name, &row.bio, &row.picture)
            });
            s.rows.insert(name.clone(), row);
        }
        for (i, name) in providers.iter().enumerate() {
            let held = s.providers.get(name);
            if held.is_some_and(|held| {
                pcp::stamp::order(held.block.as_ref(), got.as_ref()) == pcp::stamp::Order::Older
            }) {
                if let Some(held) = s.providers.get_mut(name) {
                    held.read_at = now;
                }
                continue;
            }
            let origin = word(data.get(format!("v{i}")));
            changed |= held.is_none_or(|held| held.origin != origin);
            s.providers.insert(
                name.clone(),
                Provider {
                    origin,
                    read_at: now,
                    block: got.clone(),
                },
            );
        }
        changed
    }))
}

/// Has `wanted` held and no older than it is answered from, asking the
/// node for what is not (once, whoever else wants the same just now).
/// Whether anything held changed.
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
            let profiles: Vec<String> = missing
                .profiles
                .iter()
                .filter(|name| !s.reading.profiles.contains(*name))
                .take(READ_AT_ONCE)
                .cloned()
                .collect();
            let providers: Vec<String> = missing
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
        let result = read_node(&profiles, &providers).await;
        with(|s| {
            for name in &profiles {
                s.reading.profiles.remove(name);
            }
            for name in &providers {
                s.reading.providers.remove(name);
            }
        });
        READ.with(Signal::notify_all);
        changed |= result?;
    }
}

// ---------------------------------------------------- the open live queries

/// An open live query: what it selects is asked for again as it ages.
/// Dropped (the query was withdrawn), it is forgotten.
pub struct Reader(u64);

impl Reader {
    pub fn open() -> Reader {
        let (id, start) = with(|s| {
            s.next += 1;
            let id = s.next;
            s.readers.insert(id, Reads::default());
            (id, !std::mem::replace(&mut s.refreshing, true))
        });
        if start {
            pcp::spawn(refresh());
        }
        Reader(id)
    }

    /// What the query selected this time.
    pub fn selected(&self, reads: Reads) {
        with(|s| {
            s.readers.insert(self.0, reads);
        });
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // (Not while the state is in use: a task dropped then is dropped
        // by the runtime, never from inside the plugin's own borrow.)
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.readers.remove(&self.0);
            }
        });
    }
}

/// While live queries are open: every [`FRESH_MS`], what they select and
/// has become that old is read again, in one query; they are answered
/// again if it changed. It ends when no query is open.
async fn refresh() -> Result<()> {
    loop {
        let slept = host::sleep(FRESH_MS as u32).await;
        let wanted = with(|s| {
            if s.readers.is_empty() || slept.is_err() {
                s.refreshing = false;
                return None;
            }
            let mut all = Reads::default();
            for reads in s.readers.values() {
                all.profiles.extend(reads.profiles.iter().cloned());
                all.providers.extend(reads.providers.iter().cloned());
            }
            Some(all)
        });
        let Some(wanted) = wanted else {
            return Ok(());
        };
        // (The node not answering now is not the end of it: next time.)
        if let Ok(true) = ensure(&wanted).await {
            announce();
        }
    }
}
