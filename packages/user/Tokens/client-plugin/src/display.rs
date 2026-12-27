//! WHAT IS REGISTERED TO BE SHOWN OF A TOKEN (gofractally/psibase#2848,
//! the token service's display data, #2987): what its issuer SAID of it
//! (a display name, a description, the words on its coin's rim, and the
//! two tokens it stands for), its issuer's MARK (the back of its coins),
//! and what a trustee calls a KIND of account it keeps.
//!
//! ALL OF IT IS DATA, read from the token service. NO ISSUER'S AND NO
//! TRUSTEE'S CODE IS RUN OR ASKED to show a token or an account.
//!
//! WHAT IS HELD HERE IS AS IT IS SHOWN: every text passes the wallet's
//! own rule on its way in (`api::words`: what turns the direction of
//! writing and what draws nothing is taken out; a text over its bound or
//! of more than a line is dropped whole), whatever the service let
//! through, and whether the node answered it or an event carried it. The
//! node is believed about nothing: an answer that is not of the shape
//! asked for is a failed read, and two halves that are not two other
//! tokens are no halves.
//!
//! ASKED ONCE, THEN KEPT CURRENT BY THE SERVICE'S EVENTS. What a view
//! comes to show is asked of the node the first time, together (one
//! query for up to 64 tokens, 64 issuers and 64 trustees: the service's
//! bounds). After that the public events fold in (`MarkSet`,
//! `MarkRemoved`, `KindNamed` and `HalvesSet` carry what changed;
//! `TokenRemoved` takes a token's words and halves), and nothing is read
//! again, with one exception the service made on purpose: `Described`
//! names the token and none of the words, so that token's words are
//! asked once more.
//!
//! A TASK READS ([`read_in`]) whatever is wanted when it runs, in one
//! request (for every 64 keys of a kind), and then what became wanted
//! meanwhile. Nothing is asked for twice at a time: what a read is on
//! its way for is left to that read.
//!
//! WHO WAITS FOR THE FIRST ANSWER. Of a token's words and an issuer's
//! mark ([`said`], [`mark`]): NOBODY. A list of tokens is answered at
//! once from what is held, and the open queries are answered again when
//! the node has answered (`live::announce_display`). Of a trustee's
//! names of its kinds of account ([`name_kinds`]): THE READ OF A TOKEN'S
//! ROWS, which asks the node for those rows anyway and words them once;
//! it is not made again for a name it could have waited for.
//!
//! WHICH BLOCK: an answer of the node says the block it is of where the
//! host says it, and an event of that block or an earlier one changes
//! nothing that was read then. An event about something whose read is on
//! its way has it read once more when that answer is in.
//!
//! A READ THAT FAILS is not tried because time passed: what it asked for
//! and nothing is held of is as if never asked, what is held and was
//! read again is still to be read, and either is asked when a view next
//! selects it (which the next change brings). A subscription that had to
//! begin again may have missed events: everything here is let go
//! ([`as_new`]) and asked again as it is shown; an answer asked for
//! before is not taken.
//!
//! Nothing is kept on the device: all of it is public, small, and
//! changes by events this plugin follows only while it runs.

use crate::api::words;
use crate::live;
use crate::logic;
use crate::plugin;
use psibase_client_plugin::{self as pcp, Result, Signal};
use std::cell::RefCell;
use std::collections::BTreeMap;
use tokens_core::events::Event;

/// A file's content id as the token service holds it: the 36 bytes.
pub type Id = Vec<u8>;

/// What a token's issuer said of it, as the wallet shows it. Any of the
/// texts may be empty: none was said, or nothing of it is shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Said {
    pub display_name: String,
    pub description: String,
    pub rim: String,
    /// The two tokens the token stands for (a pool's share): two tokens
    /// other than itself. None: it stands for none.
    pub halves: Option<(u32, u32)>,
}

impl Said {
    /// Nothing is said: it is the same as no entry.
    fn nothing(&self) -> bool {
        *self == Said::default()
    }
}

/// The halves as they are held: two tokens, neither of them 0 or the
/// token itself. Anything else is no halves.
fn halves_of(token: u32, a: u32, b: u32) -> Option<(u32, u32)> {
    (a != 0 && b != 0 && a != token && b != token).then_some((a, b))
}

/// What the node answered of a token, as it is held.
fn said_of(token: u32, raw: &logic::SaidOfToken) -> Option<Said> {
    let said = Said {
        display_name: words::display_name(&raw.display_name),
        description: words::description(&raw.description),
        rim: words::rim(&raw.rim),
        halves: raw.halves.and_then(|(a, b)| halves_of(token, a, b)),
    };
    (!said.nothing()).then_some(said)
}

/// One thing asked of the node, and what is known of it.
#[derive(Debug, Clone)]
struct Entry<T> {
    /// What is known; none: it was not read yet.
    value: Option<T>,
    /// The block `value` is of; 0: the node said none (or nothing is
    /// read yet).
    of: u32,
    /// It is to be read (the first time, or again).
    wanted: bool,
    /// A read of it is on its way.
    asked: bool,
}

impl<T> Entry<T> {
    /// Never asked: to be read by the task that reads ([`read_in`]).
    fn new() -> Entry<T> {
        Entry {
            value: None,
            of: 0,
            wanted: true,
            asked: false,
        }
    }

    /// An event of `block` says this changed: whether it is to be folded
    /// into what is held. Where a read is on its way, or nothing is held
    /// yet, the read is made (again) instead, once that answer is in.
    fn folds(&mut self, block: u32) -> bool {
        if self.asked || self.value.is_none() {
            self.wanted = true;
            return false;
        }
        block > self.of
    }
}

#[derive(Default)]
struct Known {
    /// By token: what its issuer said of it (none: nothing).
    said: BTreeMap<u32, Entry<Option<Said>>>,
    /// By issuer (its number): its mark (none: it has none).
    marks: BTreeMap<u64, Entry<Option<Id>>>,
    /// By trustee (its number): its names of its kinds of account.
    kinds: BTreeMap<u64, Entry<BTreeMap<u8, String>>>,
    /// A task that reads was started and did not run yet: what is noted
    /// until it does is asked with what it was started for, and no task
    /// is started for it. (No test tells this from a task started for
    /// each thing noted, of which all but the first find nothing to ask:
    /// the played host does not count tasks.)
    starting: bool,
    /// Counts every time all of it was let go: an answer asked for
    /// before is not taken after.
    life: u64,
}

thread_local! {
    static KNOWN: RefCell<Known> = RefCell::new(Known::default());
    /// A read has ended: whoever waits for a trustee's names looks again
    /// ([`name_kinds`]).
    static NAMED: Signal = Signal::new();
}

/// EVENTS MAY HAVE BEEN MISSED (a subscription's answer is no event:
/// its first, and that of one that began again): all of it is let go,
/// and asked again as it is shown. (The open queries are answered again
/// for that answer anyway. And whoever waits for a trustee's names goes
/// on when the read it waits for ends, whose answer is not taken.)
pub fn as_new() {
    KNOWN.with(|known| {
        let mut known = known.borrow_mut();
        let life = known.life.wrapping_add(1);
        *known = Known {
            life,
            ..Known::default()
        };
    });
}

/// Looks one thing up; what was never asked is noted to be read.
fn look<K: Ord + Copy, T: Clone>(
    of: impl FnOnce(&mut Known) -> &mut BTreeMap<K, Entry<T>>,
    key: K,
) -> Option<T> {
    let value = KNOWN.with(|known| {
        let mut known = known.borrow_mut();
        of(&mut known)
            .entry(key)
            .or_insert_with(Entry::new)
            .value
            .clone()
    });
    read_what_is_wanted();
    value
}

/// WHAT THE ISSUER OF `token` SAID OF IT, as far as it is held now: none
/// where it said nothing, and where the node was not heard yet (it is
/// asked, and the open queries are answered again: the module's head).
pub fn said(token: u32) -> Option<Said> {
    look(|known| &mut known.said, token).flatten()
}

/// THE MARK OF THE ACCOUNT OF THIS NUMBER, as far as it is held now: the
/// content id of its file. None as [`said`].
pub fn mark(issuer: u64) -> Option<Id> {
    look(|known| &mut known.marks, issuer).flatten()
}

/// WHAT THE TRUSTEE OF THIS NUMBER CALLS ITS ACCOUNTS OF `kind`, as it
/// is held now: none where it named none, and where its names are not
/// held ([`name_kinds`] holds them). Nothing is asked from here.
pub fn kind_name(trustee: u64, kind: u8) -> Option<String> {
    KNOWN.with(|known| {
        known
            .borrow()
            .kinds
            .get(&trustee)
            .and_then(|entry| entry.value.as_ref())
            .and_then(|names| names.get(&kind).cloned())
    })
}

/// The names of the answer that are `trustee`'s, as they are shown.
fn names_of(trustee: u64, kinds: &[(u64, u8, String)]) -> BTreeMap<u8, String> {
    kinds
        .iter()
        .filter(|(of, ..)| *of == trustee)
        .filter_map(|(_, kind, name)| {
            let name = words::kind_name(name);
            (!name.is_empty()).then_some((*kind, name))
        })
        .collect()
}

/// HOLDS WHAT THESE TRUSTEES CALL THEIR KINDS OF ACCOUNT, before a
/// token's rows are worded: those that were never asked are noted for
/// the task that reads, and the names not held yet are waited for. IT
/// FAILS NOTHING: a read that fails leaves its trustees unnamed for this
/// wording (what was asked is then as if never asked: its entry is
/// gone), and they are asked again when rows of theirs are next read.
pub async fn name_kinds(trustees: &[u64]) {
    let mine: Vec<u64> = KNOWN.with(|known| {
        let mut known = known.borrow_mut();
        trustees
            .iter()
            .copied()
            .filter(|trustee| {
                known
                    .kinds
                    .entry(*trustee)
                    .or_insert_with(Entry::new)
                    .value
                    .is_none()
            })
            .collect()
    });
    read_what_is_wanted();
    while KNOWN.with(|known| {
        let known = known.borrow();
        mine.iter().any(|trustee| {
            known
                .kinds
                .get(trustee)
                .is_some_and(|entry| entry.value.is_none())
        })
    }) {
        NAMED.with(Signal::wait).await;
    }
}

/// Starts a task that reads, if something is to be read and none was
/// started that did not run yet. (It runs when whoever noted what is
/// wanted has gone on: what one evaluation of a query notes is asked
/// together.)
fn read_what_is_wanted() {
    let start = KNOWN.with(|known| {
        let mut known = known.borrow_mut();
        let wanted = known.said.values().any(|entry| entry.wanted)
            || known.marks.values().any(|entry| entry.wanted)
            || known.kinds.values().any(|entry| entry.wanted);
        if !wanted || known.starting {
            return false;
        }
        known.starting = true;
        true
    });
    if start {
        pcp::spawn(read_in());
    }
}

/// The first of what is wanted of one map and no read is on its way
/// for, at most the service's bound of them: each is now asked.
fn take<K: Ord + Copy, T>(map: &mut BTreeMap<K, Entry<T>>) -> Vec<K> {
    let mut keys = Vec::new();
    for (key, entry) in map.iter_mut() {
        if keys.len() == logic::MAX_DISPLAY_KEYS {
            break;
        }
        if entry.wanted && !entry.asked {
            entry.wanted = false;
            entry.asked = true;
            keys.push(*key);
        }
    }
    keys
}

/// What was asked of one map is answered: taken in, with its block.
/// Whether the open queries are to be answered again. `first`: whether a
/// first answer is a reason (a view was answered before it); it is none
/// where whoever shows it waited for it ([`name_kinds`]).
fn put<K: Ord + Copy, T: PartialEq>(
    map: &mut BTreeMap<K, Entry<T>>,
    answers: impl IntoIterator<Item = (K, T)>,
    block: u32,
    first: bool,
) -> bool {
    let mut changed = false;
    for (key, value) in answers {
        if let Some(entry) = map.get_mut(&key) {
            entry.asked = false;
            entry.of = block;
            changed |= match entry.value.take() {
                Some(was) => was != value,
                None => first,
            };
            entry.value = Some(value);
        }
    }
    changed
}

/// The read of these failed: what nothing is held of is as if never
/// asked, and what is held and was being read again is still to be
/// read.
fn give_up<K: Ord + Copy, T>(map: &mut BTreeMap<K, Entry<T>>, keys: &[K]) {
    for key in keys {
        match map.get_mut(key) {
            Some(entry) if entry.value.is_some() => {
                entry.asked = false;
                entry.wanted = true;
            }
            _ => {
                map.remove(key);
            }
        }
    }
}

/// Reads what is wanted, a request at a time, until nothing is (the
/// module's head). A read that fails ends it, and so does an answer to
/// what was asked before all of it was let go; nothing is tried again
/// from here.
async fn read_in() -> Result<()> {
    loop {
        let asked = KNOWN.with(|known| {
            let mut known = known.borrow_mut();
            known.starting = false;
            let asked = (
                take(&mut known.said),
                take(&mut known.marks),
                take(&mut known.kinds),
            );
            if asked.0.is_empty() && asked.1.is_empty() && asked.2.is_empty() {
                return None;
            }
            Some((known.life, asked))
        });
        let Some((life, (tokens, issuers, trustees))) = asked else {
            return Ok(());
        };
        let read =
            match plugin::read_stamped(logic::display_query(&tokens, &issuers, &trustees)).await {
                Ok((answer, stamp)) => {
                    logic::display_from_json(&answer, tokens.len(), issuers.len(), &trustees)
                        .map(|display| (display, stamp.map_or(0, |stamp| stamp.number)))
                        .map_err(pcp::Error::from)
                }
                Err(error) => Err(error),
            };
        let ended = KNOWN.with(|known| {
            let mut known = known.borrow_mut();
            // (All of it was let go meanwhile: an answer asked for
            // before is of before whatever was missed, and is not taken.
            // What is wanted since has a task of its own.)
            if known.life != life {
                return None;
            }
            Some(match read {
                Ok((display, block)) => {
                    let said = tokens
                        .iter()
                        .zip(&display.said)
                        .map(|(token, raw)| {
                            (*token, raw.as_ref().and_then(|raw| said_of(*token, raw)))
                        })
                        .collect::<Vec<_>>();
                    let marks = issuers
                        .iter()
                        .zip(&display.marks)
                        .map(|(issuer, mark)| (*issuer, mark.map(|handle| handle.to_vec())))
                        .collect::<Vec<_>>();
                    let kinds = trustees
                        .iter()
                        .map(|trustee| (*trustee, names_of(*trustee, &display.kinds)))
                        .collect::<Vec<_>>();
                    let mut changed = put(&mut known.said, said, block, true);
                    changed |= put(&mut known.marks, marks, block, true);
                    let kinds = put(&mut known.kinds, kinds, block, false);
                    Ok((changed || kinds, kinds))
                }
                Err(error) => {
                    pcp::log(&format!(
                        "what is registered to be shown of a token could not be read: {error}"
                    ));
                    give_up(&mut known.said, &tokens);
                    give_up(&mut known.marks, &issuers);
                    give_up(&mut known.kinds, &trustees);
                    Err(())
                }
            })
        });
        NAMED.with(Signal::notify_all);
        match ended {
            Some(Ok((true, kinds))) => live::announce_display(kinds),
            Some(Ok((false, _))) => {}
            Some(Err(())) | None => return Ok(()),
        }
    }
}

/// THE EVENTS OF ONE BLOCK, folded into what is held (the module's
/// head). What nothing is held of is passed over: it is read when it is
/// first shown. And what an event says is to be read again (`Described`)
/// is read when it is next shown: the open queries are evaluated after
/// every block that is taken in.
pub fn fold(block: u32, events: &[Event]) {
    let changed = KNOWN.with(|known| {
        let mut known = known.borrow_mut();
        let (mut changed, mut kinds) = (false, false);
        for event in events {
            match event {
                // (The words are not in the event: they are read.)
                Event::Described { token } => {
                    if let Some(entry) = known.said.get_mut(token) {
                        if entry.folds(block) {
                            entry.wanted = true;
                        }
                    }
                }
                Event::HalvesSet { token, a, b } => {
                    if let Some(entry) = known.said.get_mut(token) {
                        if entry.folds(block) {
                            let mut said = entry.value.clone().flatten().unwrap_or_default();
                            said.halves = halves_of(*token, *a, *b);
                            let said = (!said.nothing()).then_some(said);
                            changed |= entry.value.as_ref() != Some(&said);
                            entry.value = Some(said);
                        }
                    }
                }
                // (A record that was removed took its words and its
                // halves with it.)
                Event::TokenRemoved { token } => {
                    if let Some(entry) = known.said.get_mut(token) {
                        if entry.folds(block) {
                            changed |= entry.value != Some(None);
                            entry.value = Some(None);
                        }
                    }
                }
                Event::MarkSet { issuer, handle } => {
                    if let Some(entry) = known.marks.get_mut(issuer) {
                        if entry.folds(block) {
                            let mark = Some(handle.to_vec());
                            changed |= entry.value.as_ref() != Some(&mark);
                            entry.value = Some(mark);
                        }
                    }
                }
                Event::MarkRemoved { issuer } => {
                    if let Some(entry) = known.marks.get_mut(issuer) {
                        if entry.folds(block) {
                            changed |= entry.value != Some(None);
                            entry.value = Some(None);
                        }
                    }
                }
                Event::KindNamed {
                    trustee,
                    kind,
                    name,
                } => {
                    if let Some(entry) = known.kinds.get_mut(trustee) {
                        if entry.folds(block) {
                            let names = entry.value.get_or_insert_with(BTreeMap::new);
                            let name = words::kind_name(name);
                            let was = if name.is_empty() {
                                names.remove(kind)
                            } else {
                                names.insert(*kind, name.clone())
                            };
                            kinds |= was.unwrap_or_default() != name;
                        }
                    }
                }
                _ => {}
            }
        }
        (changed || kinds, kinds)
    });
    if changed.0 {
        live::announce_display(changed.1);
    }
}
