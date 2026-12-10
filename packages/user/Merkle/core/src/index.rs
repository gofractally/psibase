//! THE MERKLE INDEX'S OWN BOOK-KEEPING: what is kept for each event and
//! when it is dropped (gofractally/psibase#2447; the design book's events
//! page, "How long a proof is kept").
//!
//! It needs one thing: an ordered key-value store that is the index's own
//! ([`Store`]). That is what an index service on an index thread has
//! (gofractally/psibase#2405), and what the service that runs inside a
//! transaction today does not: there its rows are write-only and cannot
//! be read back, so nothing there keeps an expiry table or drops
//! anything. This module is where the index will call when it runs; until
//! then it is exercised by its tests alone.
//!
//! THE RULE (the owner's): before a new event is inserted, up to two
//! events whose expiry has passed are dropped, the earliest expiry
//! first. No sweep, no timer, no action of its own: dropping rides on the
//! events that come in, so its cost to any one of them is bounded.

use crate::Leaf;
use psibase::AccountNumber;

/// How many expired events one incoming event drops, at most.
pub const DROPS_PER_INSERT: usize = 2;

/// The index's own database: ordered by key, read and written by the
/// index alone.
pub trait Store {
    fn get(&self, key: &[u8]) -> Option<Vec<u8>>;
    fn put(&mut self, key: &[u8], value: &[u8]);
    fn remove(&mut self, key: &[u8]);
    /// The first row whose key is at or after `key` and starts with
    /// `prefix`.
    fn first_from(&self, key: &[u8], prefix: &[u8]) -> Option<(Vec<u8>, Vec<u8>)>;
    /// The last row whose key starts with `prefix`.
    fn last_under(&self, prefix: &[u8]) -> Option<(Vec<u8>, Vec<u8>)>;
}

// The tables, by the first byte of a key. Numbers are big-endian in keys,
// so that the store's order is theirs.
const EVENT: u8 = 0; // (block, event) -> expires, emitter, key, value
const BY_KEY: u8 = 1; // (emitter, key length, key, block, event) -> nothing
const QUEUE: u8 = 2; // (expires, block, event) -> emitter, key
// 3 and up: the handler's own rows (`crate::handler`).

fn event_key(block: u32, event: u32) -> Vec<u8> {
    let mut k = vec![EVENT];
    k.extend_from_slice(&block.to_be_bytes());
    k.extend_from_slice(&event.to_be_bytes());
    k
}

fn by_key_prefix(emitter: AccountNumber, key: &[u8]) -> Vec<u8> {
    let mut k = vec![BY_KEY];
    k.extend_from_slice(&emitter.value.to_be_bytes());
    // A key is at most 64 bytes: its length first, so that one key's
    // range holds no longer key that starts with it.
    k.push(key.len() as u8);
    k.extend_from_slice(key);
    k
}

fn queue_key(expires: i64, block: u32, event: u32) -> Vec<u8> {
    let mut k = vec![QUEUE];
    // Order of signed time: flip the sign bit.
    k.extend_from_slice(&((expires as u64) ^ (1 << 63)).to_be_bytes());
    k.extend_from_slice(&block.to_be_bytes());
    k.extend_from_slice(&event.to_be_bytes());
    k
}

fn numbers(tail: &[u8]) -> (u32, u32) {
    let n = tail.len();
    if n < 8 {
        return (0, 0);
    }
    (u32::from_be_bytes(tail[n - 8..n - 4].try_into().unwrap()), u32::from_be_bytes(tail[n - 4..].try_into().unwrap()))
}

#[derive(psio::PsszPack, psio::PsszUnpack)]
struct Kept {
    expires: i64,
    emitter: AccountNumber,
    key: Vec<u8>,
    value: Vec<u8>,
}

#[derive(psio::PsszPack, psio::PsszUnpack)]
struct Queued {
    emitter: AccountNumber,
    key: Vec<u8>,
}

/// What a lookup finds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The event, with its expiry still ahead.
    Kept(Leaf),
    /// The event's expiry has passed and it has not been dropped yet. It
    /// is answered as expired all the same: what a node says of an event
    /// does not depend on how many events came in since.
    Expired,
    /// Nothing is kept there: no such event, or one dropped.
    Nothing,
}

/// One event dropped: where it was, and whose it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    pub block: u32,
    pub event: u32,
    pub emitter: AccountNumber,
    pub key: Vec<u8>,
}

/// DROPS up to two events whose expiry is at or before `now`, the
/// earliest first: the event, its row under (emitter, key) and its row
/// in the queue. It cannot fail on any content of the store: a row of the
/// queue that cannot be read is removed and counts as one of the two.
pub fn drop_expired<S: Store>(store: &mut S, now: i64) -> Vec<Dropped> {
    let mut dropped = Vec::new();
    for _ in 0..DROPS_PER_INSERT {
        let Some((key, value)) = store.first_from(&[QUEUE], &[QUEUE]) else { break };
        if key.len() != 17 {
            store.remove(&key);
            continue;
        }
        let at = (u64::from_be_bytes(key[1..9].try_into().unwrap()) ^ (1 << 63)) as i64;
        if at > now {
            break;
        }
        let (block, event) = numbers(&key);
        store.remove(&event_key(block, event));
        store.remove(&key);
        if let Ok(queued) = psio::from_pssz::<Queued>(&value) {
            let mut by_key = by_key_prefix(queued.emitter, &queued.key);
            by_key.extend_from_slice(&key[9..]);
            store.remove(&by_key);
            dropped.push(Dropped { block, event, emitter: queued.emitter, key: queued.key });
        }
    }
    dropped
}

/// KEEPS AN EVENT at (block, event) with its expiry, under (emitter, key,
/// block, event) and in the queue of expiries.
pub fn keep<S: Store>(store: &mut S, block: u32, event: u32, leaf: &Leaf, expires: i64) {
    let kept = Kept { expires, emitter: leaf.emitter, key: leaf.key.clone(), value: leaf.value.clone() };
    store.put(&event_key(block, event), &psio::to_pssz(&kept));
    let mut by_key = by_key_prefix(leaf.emitter, &leaf.key);
    by_key.extend_from_slice(&block.to_be_bytes());
    by_key.extend_from_slice(&event.to_be_bytes());
    store.put(&by_key, &[]);
    store.put(&queue_key(expires, block, event), &psio::to_pssz(&Queued { emitter: leaf.emitter, key: leaf.key.clone() }));
}

/// INSERTS AN EVENT: first drops up to two whose expiry is at or before
/// `now`, the earliest first ([`drop_expired`]); then keeps the event
/// ([`keep`]). `now` is the time of the event's block and `expires` that
/// time plus the life of a proof: both come from the block, so every
/// index holds the same events at the same block. Returns where the
/// dropped events were.
pub fn insert<S: Store>(store: &mut S, now: i64, block: u32, event: u32, leaf: &Leaf, expires: i64) -> Vec<(u32, u32)> {
    let dropped = drop_expired(store, now).into_iter().map(|gone| (gone.block, gone.event)).collect();
    keep(store, block, event, leaf, expires);
    dropped
}

/// The event at (block, event), as of `now`.
pub fn lookup<S: Store>(store: &S, now: i64, block: u32, event: u32) -> Found {
    match store.get(&event_key(block, event)).and_then(|bytes| psio::from_pssz::<Kept>(&bytes).ok()) {
        None => Found::Nothing,
        Some(kept) if kept.expires <= now => Found::Expired,
        Some(kept) => Found::Kept(Leaf { emitter: kept.emitter, key: kept.key, value: kept.value }),
    }
}

/// The event at (block, event) with its expiry, whether or not the expiry
/// has passed: what a query lists.
pub fn kept<S: Store>(store: &S, block: u32, event: u32) -> Option<(Leaf, i64)> {
    let kept = store.get(&event_key(block, event)).and_then(|bytes| psio::from_pssz::<Kept>(&bytes).ok())?;
    Some((Leaf { emitter: kept.emitter, key: kept.key, value: kept.value }, kept.expires))
}

/// The events kept under (emitter, key), oldest first: at most `most`,
/// the latest ones.
pub fn all_under<S: Store>(store: &S, emitter: AccountNumber, key: &[u8], most: usize) -> Vec<(u32, u32)> {
    let prefix = by_key_prefix(emitter, key);
    let mut found = Vec::new();
    let mut from = prefix.clone();
    // (Bounded: a key's events are walked from the oldest kept.)
    for _ in 0..100_000 {
        let Some((at, _)) = store.first_from(&from, &prefix) else { break };
        found.push(numbers(&at));
        if found.len() > most {
            found.remove(0);
        }
        from = at;
        from.push(0);
    }
    found
}

/// The latest event kept under (emitter, key): its block and event number.
pub fn latest<S: Store>(store: &S, emitter: AccountNumber, key: &[u8]) -> Option<(u32, u32)> {
    store.last_under(&by_key_prefix(emitter, key)).map(|(found, _)| numbers(&found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::account;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Mem(BTreeMap<Vec<u8>, Vec<u8>>);
    impl Store for Mem {
        fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
            self.0.get(key).cloned()
        }
        fn put(&mut self, key: &[u8], value: &[u8]) {
            self.0.insert(key.to_vec(), value.to_vec());
        }
        fn remove(&mut self, key: &[u8]) {
            self.0.remove(key);
        }
        fn first_from(&self, key: &[u8], prefix: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
            self.0.range(key.to_vec()..).next().filter(|(k, _)| k.starts_with(prefix)).map(|(k, v)| (k.clone(), v.clone()))
        }
        fn last_under(&self, prefix: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
            self.0.iter().rev().find(|(k, _)| k.starts_with(prefix)).map(|(k, v)| (k.clone(), v.clone()))
        }
    }

    const DAY: i64 = 86_400;

    fn leaf(key: &[u8]) -> Leaf {
        Leaf { emitter: account!("alice"), key: key.to_vec(), value: b"v".to_vec() }
    }

    fn rows(store: &Mem, table: u8) -> usize {
        store.0.keys().filter(|k| k[0] == table).count()
    }

    #[test]
    fn nothing_is_dropped_before_its_expiry() {
        let mut store = Mem::default();
        for n in 0..5u32 {
            assert!(insert(&mut store, 1000, 7, n, &leaf(&[n as u8]), 1000 + DAY).is_empty());
        }
        // One second before the expiry: still nothing, and all are kept.
        assert!(insert(&mut store, 1000 + DAY - 1, 8, 0, &leaf(b"x"), 1000 + 2 * DAY).is_empty());
        assert_eq!((rows(&store, EVENT), rows(&store, BY_KEY), rows(&store, QUEUE)), (6, 6, 6));
        assert_eq!(lookup(&store, 1000 + DAY - 1, 7, 0), Found::Kept(leaf(&[0])));
    }

    #[test]
    fn each_insert_drops_at_most_two_the_earliest_first() {
        let mut store = Mem::default();
        // Expiries out of order of arrival: the queue is by expiry.
        insert(&mut store, 0, 1, 0, &leaf(b"c"), 3 * DAY);
        insert(&mut store, 0, 1, 1, &leaf(b"a"), DAY);
        insert(&mut store, 0, 1, 2, &leaf(b"b"), 2 * DAY);
        insert(&mut store, 0, 1, 3, &leaf(b"d"), 4 * DAY);
        insert(&mut store, 0, 1, 4, &leaf(b"long"), 30 * DAY);
        // All of a, b, c, d are due. Time alone drops none of them.
        let now = 5 * DAY;
        assert_eq!(rows(&store, EVENT), 5);
        // An expired event that has not been dropped yet reads as expired.
        assert_eq!(lookup(&store, now, 1, 1), Found::Expired);
        assert_eq!(lookup(&store, now, 1, 4), Found::Kept(leaf(b"long")));

        assert_eq!(insert(&mut store, now, 2, 0, &leaf(b"e"), now + DAY), vec![(1, 1), (1, 2)]);
        assert_eq!(lookup(&store, now, 1, 1), Found::Nothing);
        assert_eq!(latest(&store, account!("alice"), b"a"), None);
        assert_eq!(latest(&store, account!("alice"), b"c"), Some((1, 0)));
        // Every row of a dropped event is gone, its row in the queue too.
        assert_eq!((rows(&store, EVENT), rows(&store, BY_KEY), rows(&store, QUEUE)), (4, 4, 4));

        assert_eq!(insert(&mut store, now, 2, 1, &leaf(b"f"), now + DAY), vec![(1, 0), (1, 3)]);
        // Nothing more is due: what has not expired is never touched.
        assert!(insert(&mut store, now, 2, 2, &leaf(b"g"), now + DAY).is_empty());
        assert_eq!(lookup(&store, now, 1, 4), Found::Kept(leaf(b"long")));
        assert_eq!((rows(&store, EVENT), rows(&store, BY_KEY), rows(&store, QUEUE)), (4, 4, 4));
    }

    #[test]
    fn a_key_used_again_is_a_separate_event_and_the_latest_is_found() {
        let mut store = Mem::default();
        insert(&mut store, 0, 1, 0, &leaf(b"k"), DAY);
        insert(&mut store, 0, 1, 5, &leaf(b"k"), DAY);
        insert(&mut store, 0, 3, 2, &leaf(b"k"), DAY);
        // A longer key that starts with it is another key.
        insert(&mut store, 0, 9, 0, &leaf(b"kk"), DAY);
        assert_eq!(latest(&store, account!("alice"), b"k"), Some((3, 2)));
        assert_eq!(latest(&store, account!("bob"), b"k"), None);
    }
}
