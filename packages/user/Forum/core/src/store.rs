//! What the rules need of a database: point reads and writes, and the
//! neighbour of a key within a prefix. The service gives the node's; the
//! tests give a map.

use psio::pssz::{PsszPack, PsszUnpack};
use psio::Pssz;
use std::collections::BTreeMap;

pub trait Read {
    fn get(&self, key: &[u8]) -> Option<Vec<u8>>;
    /// The first row at or after `from` whose key starts with `from[..prefix]`.
    fn next(&self, from: &[u8], prefix: usize) -> Option<(Vec<u8>, Vec<u8>)>;
    /// The last row before `before` whose key starts with `before[..prefix]`.
    fn prev(&self, before: &[u8], prefix: usize) -> Option<(Vec<u8>, Vec<u8>)>;
}

pub trait Store: Read {
    fn put(&mut self, key: &[u8], value: &[u8]);
    fn remove(&mut self, key: &[u8]);
}

pub fn get<V: PsszPack<Pssz> + PsszUnpack<Pssz>>(store: &impl Read, key: &[u8]) -> Option<V> {
    store
        .get(key)
        .map(|bytes| psio::from_pssz::<V>(&bytes).expect("a stored row"))
}

pub fn put<V: PsszPack<Pssz>>(store: &mut impl Store, key: &[u8], value: &V) {
    store.put(key, &psio::to_pssz(value));
}

/// A fact that is its key: no value.
pub fn set(store: &mut impl Store, key: &[u8]) {
    store.put(key, &[]);
}

pub fn has(store: &impl Read, key: &[u8]) -> bool {
    store.get(key).is_some()
}

/// What was asked of a list: where to start, where to stop, how many, and
/// from which end. `after` and `before` are whole keys.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Slice {
    pub after: Option<Vec<u8>>,
    pub before: Option<Vec<u8>>,
    pub limit: usize,
    pub from_end: bool,
}

/// Rows in the list's order, whichever end they were taken from, and
/// whether there are more on the side that was read toward.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rows {
    pub rows: Vec<(Vec<u8>, Vec<u8>)>,
    pub more: bool,
}

/// A page of the rows under `prefix`. Reads at most `limit + 1` rows.
pub fn page(store: &impl Read, prefix: &[u8], slice: &Slice) -> Rows {
    let mut rows = Vec::new();
    let mut more = false;
    let inside = |key: &[u8]| {
        slice
            .after
            .as_ref()
            .is_none_or(|after| key > after.as_slice())
            && slice
                .before
                .as_ref()
                .is_none_or(|before| key < before.as_slice())
    };
    if slice.from_end {
        let mut at = match &slice.before {
            Some(before) if before.starts_with(prefix) => before.clone(),
            _ => match psio::key::key_prefix_upper_bound(prefix) {
                Some(end) => end,
                None => return Rows::default(),
            },
        };
        // `prev` matches on the prefix of the key it is given: the end of
        // the prefix does not start with it, so the prefix is given apart.
        while let Some((key, value)) = prev_in(store, &at, prefix) {
            if !inside(&key) {
                break;
            }
            if rows.len() == slice.limit {
                more = true;
                break;
            }
            at = key.clone();
            rows.push((key, value));
        }
        rows.reverse();
    } else {
        let mut at = match &slice.after {
            Some(after) if after.starts_with(prefix) => following(after),
            _ => prefix.to_vec(),
        };
        while let Some((key, value)) = store.next(&at, prefix.len()) {
            if !inside(&key) {
                break;
            }
            if rows.len() == slice.limit {
                more = true;
                break;
            }
            at = following(&key);
            rows.push((key, value));
        }
    }
    Rows { rows, more }
}

/// The smallest key after `key`.
fn following(key: &[u8]) -> Vec<u8> {
    let mut next = key.to_vec();
    next.push(0);
    next
}

fn prev_in(store: &impl Read, before: &[u8], prefix: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    if before.starts_with(prefix) {
        return store.prev(before, prefix.len());
    }
    // `before` is the end of the prefix: the row before it, if it is of the prefix.
    store
        .prev(before, 0)
        .filter(|(key, _)| key.starts_with(prefix))
}

/// A database in memory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mem(pub BTreeMap<Vec<u8>, Vec<u8>>);

impl Read for Mem {
    fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.0.get(key).cloned()
    }
    fn next(&self, from: &[u8], prefix: usize) -> Option<(Vec<u8>, Vec<u8>)> {
        let (key, value) = self.0.range(from.to_vec()..).next()?;
        key.starts_with(&from[..prefix])
            .then(|| (key.clone(), value.clone()))
    }
    fn prev(&self, before: &[u8], prefix: usize) -> Option<(Vec<u8>, Vec<u8>)> {
        let (key, value) = self.0.range(..before.to_vec()).next_back()?;
        key.starts_with(&before[..prefix])
            .then(|| (key.clone(), value.clone()))
    }
}

impl Store for Mem {
    fn put(&mut self, key: &[u8], value: &[u8]) {
        self.0.insert(key.to_vec(), value.to_vec());
    }
    fn remove(&mut self, key: &[u8]) {
        self.0.remove(key);
    }
}
