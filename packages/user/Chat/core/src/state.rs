//! Own-device state (read marks, drafts, deleted-for-me, accepted
//! requests, pins): one last-writer-wins map
//! `key -> { value, stamp: (lamport, device), deleted }`.
//!
//! Merge is commutative, associative and idempotent, so devices exchange
//! entries in any order, any number of times, and end up equal. A delete
//! leaves a tombstone, so it wins over older values elsewhere.
//!
//! ONE CLASS OF KEYS IS NOT LAST-WRITER-WINS: `seen/...`, WHEN A MESSAGE
//! WAS READ. Its value is a time (8 bytes, milliseconds, little endian) and
//! THE EARLIEST TIME HOLDS, whichever device wrote it and whenever: a
//! person reads a message once, on whichever of their devices was first,
//! and a clock that counts from that reading (a message that deletes itself
//! some time after it was read) must start once across all of them. Such
//! an entry is never deleted (a tombstone loses to any time). It is still
//! one total order on the entries of a key, so the merge keeps all three
//! properties.

use crate::keys::digest;
use crate::wire::{self, Entry, MAX_STATE_KEY, MAX_STATE_VALUE};
use crate::Id;
use std::cmp::Ordering;
use std::collections::BTreeMap;

pub const DOMAIN_STATE: &[u8] = b"psibase chat/1/state";

/// The total order on the entries of one key: the stamp first (lamport,
/// then device), then the content (which only matters if a broken device
/// uses a stamp twice).
pub fn compare(a: &Entry, b: &Entry) -> Ordering {
    if is_seen(&a.key) && is_seen(&b.key) {
        // The earlier time is the GREATER entry (it is the one kept); what
        // is no time at all (a tombstone, a value of another length) is
        // below every time. Then the stamp, so that the order is total.
        let rank = |e: &Entry| seen_at(e).map_or(0, |at| u64::MAX - at.min(u64::MAX - 1));
        return (rank(a), a.lamport, &a.device, a.deleted, &a.value).cmp(&(rank(b), b.lamport, &b.device, b.deleted, &b.value));
    }
    (a.lamport, &a.device, a.deleted, &a.value).cmp(&(b.lamport, &b.device, b.deleted, &b.value))
}

/// The keys whose EARLIEST value holds: when a message was read.
pub const SEEN: &str = "seen/";

pub fn is_seen(key: &str) -> bool {
    key.starts_with(SEEN)
}

/// The time a `seen/` entry says; none for a tombstone or a value that is no time.
pub fn seen_at(entry: &Entry) -> Option<u64> {
    if entry.deleted {
        return None;
    }
    <[u8; 8]>::try_from(&entry.value[..]).ok().map(u64::from_le_bytes)
}

/// A well-formed entry, in its one form: a lamport of at least 1, the key
/// and the value within their bounds, no value on a tombstone.
pub fn check(entry: &Entry) -> Option<Entry> {
    if entry.lamport == 0 || entry.key.len() > MAX_STATE_KEY || entry.value.len() > MAX_STATE_VALUE {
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
    let hash = digest(DOMAIN_STATE, &wire::pack(entry).expect("a checked entry is within its bounds"));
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
        StateMap { device, clock: 0, map: BTreeMap::new(), by_digest: BTreeMap::new() }
    }

    /// The lamport clock: the highest stamp seen or made.
    pub fn clock(&self) -> u64 {
        self.clock
    }

    /// The live value: none when absent or deleted.
    pub fn get(&self, key: &str) -> Option<&[u8]> {
        self.map.get(key).filter(|e| !e.deleted).map(|e| e.value.as_slice())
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
        self.write(Entry { key: key.to_string(), value: value.to_vec(), lamport: 0, device: self.device, deleted: false })
    }

    /// Deletes here, leaving a tombstone.
    pub fn delete(&mut self, key: &str) -> Option<Entry> {
        self.write(Entry { key: key.to_string(), value: Vec::new(), lamport: 0, device: self.device, deleted: true })
    }

    /// (For a `seen/` key the entry that HOLDS is returned: the earlier
    /// time, if this map had one already.)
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

    /// When the message of a `seen/` key was first read, on any device.
    pub fn seen(&self, key: &str) -> Option<u64> {
        self.map.get(key).and_then(seen_at)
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
            self.by_digest.insert(entry_digest(&entry), entry.key.clone());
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
