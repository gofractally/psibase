//! Own-device state (read marks, drafts, deleted-for-me, accepted
//! requests, pins): one last-writer-wins map
//! `key -> { value, stamp: (lamport, device), deleted }`.
//!
//! Merge is commutative, associative and idempotent, so devices exchange
//! entries in any order, any number of times, and end up equal. A delete
//! leaves a tombstone, so it wins over older values elsewhere.
//!
//! TWO CLASSES OF KEYS ARE NOT LAST-WRITER-WINS, because what they say did
//! not happen on the device that wrote it down, so "whichever device wrote
//! last" would be an accident of which device heard what first:
//!
//! - WHEN SOMETHING FIRST HAPPENED ([`EARLIEST`]): `seen/` (when this
//!   account read a message), `got/` and `readby/` (when another account
//!   had, and read, a message of this account's: the ticks under it) and
//!   `at/` (when a message whose sender's clock ran ahead first arrived).
//!   The value is a time (8 bytes, milliseconds, little endian) and THE
//!   EARLIEST TIME HOLDS, whichever device wrote it and whenever: a thing
//!   happens once, and a clock that counts from it (a message that deletes
//!   itself some time after it was read) must start once on all devices.
//! - WHAT SOMEBODY LAST SAID ([`LATEST`]): `react/`, a reaction of one
//!   account with one emoji to one message. The value is a packed
//!   [`Reacted`] (`{ at_ms, on }`: put or taken back, and when its author
//!   did so) and THE LATEST `at_ms` HOLDS: a reaction that was put and then
//!   taken back is taken back on every device, in whatever order the two
//!   were heard.
//!
//! An entry of either class is never deleted (a tombstone, or a value that
//! is not of its form, loses to any that is). Each is still one total order
//! on the entries of a key, so the merge keeps all three properties.

use crate::keys::digest;
use crate::wire::{self, Entry, Reacted, MAX_STATE_KEY, MAX_STATE_VALUE};
use crate::Id;
use std::cmp::Ordering;
use std::collections::BTreeMap;

pub const DOMAIN_STATE: &[u8] = b"psibase chat/1/state";

/// The total order on the entries of one key: for a key of a class, what
/// its value says first (the earlier time, the later saying); then the
/// stamp (lamport, then device), then the content (which only matters if a
/// broken device uses a stamp twice).
pub fn compare(a: &Entry, b: &Entry) -> Ordering {
    // (Two entries that are compared are of one key; the rank is of the class of each all the same.)
    (rank(a), a.lamport, &a.device, a.deleted, &a.value).cmp(&(
        rank(b),
        b.lamport,
        &b.device,
        b.deleted,
        &b.value,
    ))
}

/// What an entry's value says, as a number of which the GREATER holds: an
/// earlier time for an [`EARLIEST`] key, a later one for a [`LATEST`] key;
/// 0 for what is of no class, and for what is not of its class's form (a
/// tombstone, a value of another shape), which so loses to any that is.
fn rank(entry: &Entry) -> u64 {
    if is_earliest(&entry.key) {
        time_of(entry).map_or(0, |at| u64::MAX - at.min(u64::MAX - 1))
    } else if is_latest(&entry.key) {
        reacted(entry).map_or(0, |said| said.at_ms.saturating_add(1))
    } else if entry.key.starts_with(CALL) {
        call_log(entry).map_or(0, |log| {
            ((log.outcome as u64) << 32 | log.secs as u64).saturating_add(1)
        })
    } else {
        0
    }
}

/// When this account first read a message, on any device: `seen/<conv>/<message>`.
pub const SEEN: &str = "seen/";
/// When another account first had a message of this account's: `got/<conv>/<message>/<account>`.
pub const GOT: &str = "got/";
/// When another account first read one: `readby/<conv>/<message>/<account>`.
pub const READ_BY: &str = "readby/";
/// When a message whose sender's clock ran ahead first arrived at this account: `at/<conv>/<message>`.
pub const AT: &str = "at/";
/// The keys whose EARLIEST time holds.
pub const EARLIEST: [&str; 4] = [SEEN, GOT, READ_BY, AT];
/// A reaction: `react/<conv>/<message>/<account>/<emoji>`.
pub const REACT: &str = "react/";
/// The keys whose LATEST saying holds.
pub const LATEST: [&str; 1] = [REACT];

/// What became of a call (`call/<conv>/<call>` = pssz `wire::CallLog`): THE
/// GREATER OUTCOME HOLDS, and of two answered ones the longer (a device
/// that only rang says "missed"; the one that answered says for how long).
pub const CALL: &str = "call/";

/// What a [`CALL`] entry says; none for a tombstone or a value that is no `CallLog`.
pub fn call_log(entry: &Entry) -> Option<wire::CallLog> {
    if entry.deleted {
        return None;
    }
    wire::unpack::<wire::CallLog>(&entry.value)
        .ok()
        .filter(|log| (1..=wire::call_outcome::ANSWERED).contains(&log.outcome))
}

pub fn is_earliest(key: &str) -> bool {
    EARLIEST.iter().any(|class| key.starts_with(class))
}

pub fn is_latest(key: &str) -> bool {
    LATEST.iter().any(|class| key.starts_with(class))
}

/// The time an [`EARLIEST`] entry says; none for a tombstone or a value that is no time.
pub fn time_of(entry: &Entry) -> Option<u64> {
    if entry.deleted {
        return None;
    }
    <[u8; 8]>::try_from(&entry.value[..])
        .ok()
        .map(u64::from_le_bytes)
}

/// What a [`LATEST`] entry says; none for a tombstone or a value that is no [`Reacted`].
pub fn reacted(entry: &Entry) -> Option<Reacted> {
    if entry.deleted {
        return None;
    }
    wire::unpack::<Reacted>(&entry.value).ok()
}

/// A well-formed entry, in its one form: a lamport of at least 1, the key
/// and the value within their bounds, no value on a tombstone.
pub fn check(entry: &Entry) -> Option<Entry> {
    if entry.lamport == 0 || entry.key.len() > MAX_STATE_KEY || entry.value.len() > MAX_STATE_VALUE
    {
        return None;
    }
    let mut clean = entry.clone();
    if clean.deleted {
        clean.value.clear();
    }
    Some(clean)
}

/// The id an entry is reconciled by: the first 16 bytes of
/// SHA-256("psibase chat/1/state" | pssz(Entry)). For an entry `check` passed;
/// panics for one over its wire bounds.
pub fn entry_digest(entry: &Entry) -> Id {
    let hash = digest(
        DOMAIN_STATE,
        &wire::pack(entry).expect("a checked entry is within its bounds"),
    );
    let mut out = [0u8; 16];
    out.copy_from_slice(&hash[..16]);
    out
}

/// The pure merge of two entries of one key.
pub fn merge_entry<'a>(current: Option<&'a Entry>, incoming: &'a Entry) -> &'a Entry {
    match current {
        Some(current) if compare(incoming, current) != Ordering::Greater => current,
        _ => incoming,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateMap {
    device: Id,
    clock: u64,
    map: BTreeMap<String, Entry>,
    by_digest: BTreeMap<Id, String>,
}

impl StateMap {
    /// `device`: the stable id of this device, the tie-breaker in stamps.
    pub fn new(device: Id) -> StateMap {
        StateMap {
            device,
            clock: 0,
            map: BTreeMap::new(),
            by_digest: BTreeMap::new(),
        }
    }

    /// The lamport clock: the highest stamp seen or made.
    pub fn clock(&self) -> u64 {
        self.clock
    }

    /// The live value: none when absent or deleted.
    pub fn get(&self, key: &str) -> Option<&[u8]> {
        self.map
            .get(key)
            .filter(|e| !e.deleted)
            .map(|e| e.value.as_slice())
    }

    /// Every entry, tombstones included, by key.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.map.values()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Sets a value here. Returns the entry to push to the other devices;
    /// none if the key or the value is over its bound.
    pub fn set(&mut self, key: &str, value: &[u8]) -> Option<Entry> {
        self.write(Entry {
            key: key.to_string(),
            value: value.to_vec(),
            lamport: 0,
            device: self.device,
            deleted: false,
        })
    }

    /// Deletes here, leaving a tombstone.
    pub fn delete(&mut self, key: &str) -> Option<Entry> {
        self.write(Entry {
            key: key.to_string(),
            value: Vec::new(),
            lamport: 0,
            device: self.device,
            deleted: true,
        })
    }

    /// (For a key of a class the entry that HOLDS is returned: the earlier
    /// time, or the later saying, if this map had one already.)
    fn write(&mut self, mut entry: Entry) -> Option<Entry> {
        entry.lamport = self.clock.checked_add(1)?;
        let entry = check(&entry)?;
        self.merge(std::slice::from_ref(&entry));
        self.map.get(&entry.key).cloned()
    }

    /// The entry of a key as it is, a tombstone included.
    pub fn entry_of(&self, key: &str) -> Option<&Entry> {
        self.map.get(key)
    }

    /// The time an [`EARLIEST`] key holds: when it first happened, on any device.
    pub fn time(&self, key: &str) -> Option<u64> {
        self.map.get(key).and_then(time_of)
    }

    /// What a [`LATEST`] key holds: what was last said.
    pub fn said(&self, key: &str) -> Option<Reacted> {
        self.map.get(key).and_then(reacted)
    }

    /// The entries whose key begins with `prefix`, tombstones included, by key.
    pub fn prefix<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = &'a Entry> + 'a {
        self.map
            .range(prefix.to_string()..)
            .take_while(move |(key, _)| key.starts_with(prefix))
            .map(|(_, entry)| entry)
    }

    /// Merges entries from anywhere (another device, the disk). Returns
    /// those that changed this map: what to write to the store. An entry
    /// that is not well formed is skipped.
    pub fn merge(&mut self, entries: &[Entry]) -> Vec<Entry> {
        let mut changed = Vec::new();
        for entry in entries {
            let Some(entry) = check(entry) else { continue };
            // A stamp at the top of the range would stop this device's
            // clock: such an entry is not one a device makes.
            if entry.lamport == u64::MAX {
                continue;
            }
            self.clock = self.clock.max(entry.lamport);
            let current = self.map.get(&entry.key);
            if let Some(current) = current {
                if compare(&entry, current) != Ordering::Greater {
                    continue;
                }
                self.by_digest.remove(&entry_digest(current));
            }
            self.by_digest
                .insert(entry_digest(&entry), entry.key.clone());
            self.map.insert(entry.key.clone(), entry.clone());
            changed.push(entry);
        }
        changed
    }

    /// The digests of every current entry, sorted: the ids of the state
    /// space in a reconciliation.
    pub fn digests(&self) -> Vec<Id> {
        self.by_digest.keys().copied().collect()
    }

    /// The entry with a digest: what answers a `Want`.
    pub fn entry(&self, digest: &Id) -> Option<&Entry> {
        self.by_digest.get(digest).and_then(|key| self.map.get(key))
    }

    /// Equal on two devices exactly when their state is the same: the
    /// SHA-256 of the digests in order.
    pub fn snapshot(&self) -> [u8; 32] {
        let mut all = Vec::with_capacity(self.by_digest.len() * 16);
        for d in self.by_digest.keys() {
            all.extend_from_slice(d);
        }
        digest(DOMAIN_STATE, &all)
    }
}
