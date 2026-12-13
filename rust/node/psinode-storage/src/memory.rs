//! Not in the C++: an ordered key/value engine in process memory, behind the
//! `adb` traits (psitri's abstract database: `KvDatabase`, `KvWriteSession`,
//! `KvTransaction`, `AbortableTransaction`, `KvCursor`, `MergeableCursor`).
//!
//! The node keeps `session` and `nativeSession` here: the databases that are
//! gone when the process is. They are not trees of the persistent store.
//!
//! # The map
//!
//! The engine is written against the calls of `std::collections::BTreeMap`
//! and nothing else ([`Map`], [`Changes`]). A crate `artr` (libartpp's
//! adaptive radix tree for Rust) that mirrors the std maps replaces the two
//! aliases when it is ready; nothing else in this file names the map type.
//!
//! # The scheme
//!
//! * a root is its **published** map behind a read/write lock. A read outside
//!   a transaction takes the read guard for the one operation
//!   ([`MemReadSession::view`]);
//! * a **transaction** is the root's one writer from `start_transaction` to
//!   its commit or abort (a second transaction of another thread waits; one
//!   of the same thread is refused, [`Error::WriterIsThisThread`]). It keeps
//!   its changes aside (upserts and tombstones) and reads through them. A
//!   nested section is a [`MemTransaction::mark`] in the changes, abandoned
//!   by [`MemTransaction::rollback`]. Commit takes the write guard only to
//!   apply the changes; abort drops them;
//! * no copy of the map is made by any of that. A frozen snapshot
//!   ([`KvWriteSession::get_root`], a read session's cursor) shares the
//!   published map, and a commit while one is alive copies the map once
//!   (`Arc::make_mut`): snapshots are for tests and tools, not for the path
//!   of a request.
//!
//! Keys order as unsigned bytes, a prefix before its extensions; the empty
//! key and the empty value are ordinary (`adb`'s contract, and what the
//! persistent store gives: `tests/memory_model.rs` compares the two).

/// The traits this engine is behind, for its users.
pub use adb;
use adb::{
    AbortableTransaction, KvCursor, KvDatabase, KvEngine, KvReadSession, KvTransaction, KvTree,
    KvWriteSession, KvWriter, MergeableCursor,
};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Bound;
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread::ThreadId;

/// The ordered map of a root. (`artr`'s map, when that crate exists.)
pub type Map = BTreeMap<Vec<u8>, Vec<u8>>;
/// Changes kept aside: a value, or `None` for "removed".
pub type Changes = BTreeMap<Vec<u8>, Option<Vec<u8>>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The database has no such root.
    NoSuchRoot(u32),
    /// The root's writer is a transaction the calling thread started: the
    /// wait would never end.
    WriterIsThisThread,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NoSuchRoot(root) => write!(f, "the memory database has no root {root}"),
            Error::WriterIsThisThread => {
                f.write_str("the root's writer is a transaction of the calling thread")
            }
        }
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Who is the writer of a root. Held across the caller's code (a section of
/// a service), so it is not a guard of a `Mutex`.
#[derive(Default)]
struct WriterLock {
    owner: Mutex<Option<ThreadId>>,
    freed: Condvar,
}

impl WriterLock {
    fn acquire(&self) -> Result<()> {
        let me = std::thread::current().id();
        let mut owner = locked(&self.owner);
        if *owner == Some(me) {
            return Err(Error::WriterIsThisThread);
        }
        while owner.is_some() {
            owner = self.freed.wait(owner).unwrap_or_else(|e| e.into_inner());
        }
        *owner = Some(me);
        Ok(())
    }
    fn release(&self) {
        *locked(&self.owner) = None;
        self.freed.notify_one();
    }
}

#[derive(Default)]
struct Root {
    published: RwLock<Arc<Map>>,
    writer: WriterLock,
}

impl Root {
    fn read(&self) -> std::sync::RwLockReadGuard<'_, Arc<Map>> {
        self.published.read().unwrap_or_else(|e| e.into_inner())
    }
    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Arc<Map>> {
        self.published.write().unwrap_or_else(|e| e.into_inner())
    }
}

struct Inner {
    roots: Box<[Root]>,
}

impl Inner {
    fn root(&self, root: u32) -> Result<&Root> {
        self.roots.get(root as usize).ok_or(Error::NoSuchRoot(root))
    }
}

// ── reads through layers of changes ────────────────────────────────────────────

/// The value of `key` in `base` seen through `layers` (the first layer is the
/// newest).
pub fn get<'a>(base: &'a Map, layers: &[&'a Changes], key: &[u8]) -> Option<&'a [u8]> {
    for layer in layers {
        if let Some(entry) = layer.get(key) {
            return entry.as_deref();
        }
    }
    base.get(key).map(Vec::as_slice)
}

/// The first entry from `from` on that is before `to`.
fn forward<'a: 'k, 'k>(
    base: &'a Map,
    layers: &[&'a Changes],
    mut from: Bound<&'k [u8]>,
    to: Bound<&'k [u8]>,
) -> Option<(&'a [u8], &'a [u8])> {
    loop {
        let mut best: Option<(&'a [u8], Option<&'a [u8]>)> = None;
        for layer in layers {
            if let Some((k, v)) = layer.range::<[u8], _>((from, to)).next() {
                if best.is_none_or(|(b, _)| k.as_slice() < b) {
                    best = Some((k, v.as_deref()));
                }
            }
        }
        if let Some((k, v)) = base.range::<[u8], _>((from, to)).next() {
            if best.is_none_or(|(b, _)| k.as_slice() < b) {
                best = Some((k, Some(v)));
            }
        }
        match best? {
            (k, Some(v)) => return Some((k, v)),
            // Removed: the next key after it.
            (k, None) => from = Bound::Excluded(k),
        }
    }
}

/// The last entry before `to` that is at or after `from`.
fn backward<'a: 'k, 'k>(
    base: &'a Map,
    layers: &[&'a Changes],
    from: Bound<&'k [u8]>,
    mut to: Bound<&'k [u8]>,
) -> Option<(&'a [u8], &'a [u8])> {
    loop {
        let mut best: Option<(&'a [u8], Option<&'a [u8]>)> = None;
        for layer in layers {
            if let Some((k, v)) = layer.range::<[u8], _>((from, to)).next_back() {
                if best.is_none_or(|(b, _)| k.as_slice() > b) {
                    best = Some((k, v.as_deref()));
                }
            }
        }
        if let Some((k, v)) = base.range::<[u8], _>((from, to)).next_back() {
            if best.is_none_or(|(b, _)| k.as_slice() > b) {
                best = Some((k, Some(v)));
            }
        }
        match best? {
            (k, Some(v)) => return Some((k, v)),
            (k, None) => to = Bound::Excluded(k),
        }
    }
}

/// The three seeks of the node (`psitri_storage.rs`, `position`). Each is
/// the search of a range of keys, from one of its ends ([`Seek::range`]):
/// nothing outside the range is looked at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seek {
    /// The first key `>= key` that agrees with `key` on this many bytes
    /// (`kvGreaterEqual`'s `matchKeySize`; 0: the first key `>= key`).
    Lower(usize),
    /// The last key `< key` that agrees with `key` on this many bytes
    /// (`kvLessThan`'s `matchKeySize`; 0: the last key `< key`).
    Less(usize),
    /// The last key that starts with `key`.
    Max,
}

impl Seek {
    /// From the top of its range, or from the bottom.
    pub fn from_the_top(self) -> bool {
        !matches!(self, Seek::Lower(_))
    }
    /// What a seek for `key` may find: the keys `k` with `lower <= k <
    /// upper`, and an empty `upper` is no upper bound (the form of
    /// `adb::MergeableCursor::first` and `last`). `None`: no key at all.
    ///
    /// | | lower | upper |
    /// |---|---|---|
    /// | `Lower(n)` | `key` | the end of the prefix `key[..n]` |
    /// | `Less(n)` | `key[..n]` | `key` |
    /// | `Max` | `key` | the end of the prefix `key` |
    ///
    /// The end of a prefix is [`crate::prefix_end`]: the least key greater
    /// than every key that starts with it, and none (empty) for the empty
    /// prefix and for one of 0xff bytes only. No key is less than the empty
    /// key, and none agrees with `key` on more bytes than `key` has.
    pub fn range(self, key: &[u8]) -> Option<(&[u8], Cow<'_, [u8]>)> {
        match self {
            Seek::Lower(n) => Some((key, Cow::Owned(crate::prefix_end(key.get(..n)?)))),
            Seek::Less(n) => {
                let lower = key.get(..n)?;
                (lower < key).then_some((lower, Cow::Borrowed(key)))
            }
            Seek::Max => Some((key, Cow::Owned(crate::prefix_end(key)))),
        }
    }
}

/// A seek in `base` seen through `layers` (the first layer is the newest).
pub fn seek<'a>(
    base: &'a Map,
    layers: &[&'a Changes],
    key: &[u8],
    kind: Seek,
) -> Option<(&'a [u8], &'a [u8])> {
    let (lower, upper) = kind.range(key)?;
    let from = Bound::Included(lower);
    let to = if upper.is_empty() {
        Bound::Unbounded
    } else {
        Bound::Excluded(&upper[..])
    };
    if kind.from_the_top() {
        backward(base, layers, from, to)
    } else {
        forward(base, layers, from, to)
    }
}

// ── the database and its sessions ──────────────────────────────────────────────

/// `adb::KvDatabase` in memory. A handle: copies are the same database.
#[derive(Clone)]
pub struct MemDatabase {
    inner: Arc<Inner>,
}

impl MemDatabase {
    /// A database of `roots` empty roots.
    pub fn new(roots: u32) -> MemDatabase {
        MemDatabase {
            inner: Arc::new(Inner {
                roots: (0..roots).map(|_| Root::default()).collect(),
            }),
        }
    }
}

impl KvDatabase for MemDatabase {
    type Error = Error;
    type WriteSession = MemWriteSession;
    type ReadSession = MemReadSession;
    fn start_write_session(&self) -> Result<MemWriteSession> {
        Ok(MemWriteSession {
            inner: self.inner.clone(),
        })
    }
    fn start_read_session(&self) -> Result<MemReadSession> {
        Ok(MemReadSession {
            inner: self.inner.clone(),
        })
    }
}

#[derive(Clone)]
pub struct MemWriteSession {
    inner: Arc<Inner>,
}

impl KvWriteSession for MemWriteSession {
    type Error = Error;
    type Transaction = MemTransaction;
    type Tree = MemTree;
    /// Waits while a transaction of another thread is the root's writer.
    fn start_transaction(&self, root: u32) -> Result<MemTransaction> {
        self.inner.root(root)?.writer.acquire()?;
        Ok(MemTransaction {
            inner: self.inner.clone(),
            root: root as usize,
            overlay: Overlay::default(),
            holds: true,
        })
    }
    fn get_root(&self, root: u32) -> Result<MemTree> {
        Ok(MemTree(self.inner.root(root)?.read().clone()))
    }
}

#[derive(Clone)]
pub struct MemReadSession {
    inner: Arc<Inner>,
}

impl MemReadSession {
    /// One operation on what is published: the read guard is held while `f`
    /// runs and no longer. `f` must not start a transaction.
    pub fn view<R>(&self, root: u32, f: impl FnOnce(&Map) -> R) -> Result<R> {
        Ok(f(&self.inner.root(root)?.read()))
    }
}

impl KvReadSession for MemReadSession {
    type Error = Error;
    type Cursor = MemCursor<'static>;
    fn create_cursor(&self, root: u32) -> Result<MemCursor<'static>> {
        Ok(MemCursor::new(self.inner.root(root)?.read().clone(), None))
    }
}

/// A frozen snapshot of a root's committed state.
#[derive(Clone)]
pub struct MemTree(Arc<Map>);

impl KvTree for MemTree {
    type Error = Error;
    type Cursor = MemCursor<'static>;
    fn snapshot_cursor(&self) -> Result<MemCursor<'static>> {
        Ok(MemCursor::new(self.0.clone(), None))
    }
}

// ── the transaction ────────────────────────────────────────────────────────────

/// Changes kept aside with the order they were made in, so that they can be
/// taken back to a [`Mark`]: what a transaction holds, and what a caller
/// holds whose changes are never published (a section on empty databases).
#[derive(Default)]
pub struct Overlay {
    changes: Changes,
    /// What each write replaced in `changes`, in order: a mark is a length
    /// of this.
    undo: Vec<(Vec<u8>, Option<Option<Vec<u8>>>)>,
}

/// [`Overlay::mark`].
pub type Mark = usize;

impl Overlay {
    pub fn changes(&self) -> &Changes {
        &self.changes
    }
    /// Whether nothing is changed.
    pub fn is_clean(&self) -> bool {
        self.changes.is_empty()
    }
    pub fn upsert(&mut self, key: &[u8], value: &[u8]) {
        let before = self.changes.insert(key.to_vec(), Some(value.to_vec()));
        self.undo.push((key.to_vec(), before));
    }
    /// `0` if the key was there (in `base` seen through the changes) and is
    /// removed, `-1` if it was absent.
    pub fn remove(&mut self, base: &Map, key: &[u8]) -> i32 {
        if get(base, &[&self.changes], key).is_none() {
            return -1;
        }
        let before = if base.contains_key(key) {
            self.changes.insert(key.to_vec(), None)
        } else {
            // Only these changes ever had it: no tombstone is needed.
            self.changes.remove(key)
        };
        self.undo.push((key.to_vec(), before));
        0
    }
    /// Where the changes are now: for [`Overlay::rollback`].
    pub fn mark(&self) -> Mark {
        self.undo.len()
    }
    /// The changes as they were at `mark` (a nested section abandoned).
    pub fn rollback(&mut self, mark: Mark) {
        while self.undo.len() > mark {
            let (key, before) = self.undo.pop().expect("longer than the mark");
            match before {
                Some(entry) => {
                    self.changes.insert(key, entry);
                }
                None => {
                    self.changes.remove(&key);
                }
            }
        }
    }
    pub fn clear(&mut self) {
        self.changes.clear();
        self.undo.clear();
    }
}

/// The one writer of a root. Dropped without a commit, it is aborted.
pub struct MemTransaction {
    inner: Arc<Inner>,
    root: usize,
    overlay: Overlay,
    holds: bool,
}

impl MemTransaction {
    fn root(&self) -> &Root {
        &self.inner.roots[self.root]
    }
    /// One operation on the transaction's view: what is published (nobody
    /// else can publish while this transaction is the writer) and the
    /// changes to see it through.
    pub fn view<R>(&self, f: impl FnOnce(&Map, &Changes) -> R) -> R {
        f(&self.root().read(), &self.overlay.changes)
    }
    /// Whether the transaction would change nothing.
    pub fn is_clean(&self) -> bool {
        self.overlay.is_clean()
    }
    /// Where the changes are now: for [`MemTransaction::rollback`].
    pub fn mark(&self) -> Mark {
        self.overlay.mark()
    }
    /// The changes as they were at `mark` (a nested section abandoned).
    pub fn rollback(&mut self, mark: Mark) {
        self.overlay.rollback(mark)
    }
    fn apply(&mut self, keep_inverse: bool) -> Changes {
        let mut inverse = Changes::new();
        self.overlay.undo.clear();
        if self.overlay.changes.is_empty() {
            return inverse;
        }
        let changes = std::mem::take(&mut self.overlay.changes);
        let mut published = self.inner.roots[self.root].write();
        let map = Arc::make_mut(&mut published);
        for (key, entry) in changes {
            match entry {
                Some(value) => {
                    if keep_inverse {
                        let before = map.insert(key.clone(), value);
                        inverse.insert(key, before);
                    } else {
                        map.insert(key, value);
                    }
                }
                None => {
                    let before = map.remove(&key);
                    if keep_inverse {
                        inverse.insert(key, before);
                    }
                }
            }
        }
        inverse
    }
    /// Publishes the changes and stays the root's writer: for a commit that
    /// is one half of a pair. [`Applied::revert`] takes it back if the other
    /// half fails; dropped, the root is given up with the changes published.
    pub fn commit_held(mut self) -> Applied {
        self.overlay.changes = self.apply(true);
        Applied { tx: self }
    }
}

impl Drop for MemTransaction {
    fn drop(&mut self) {
        if std::mem::take(&mut self.holds) {
            self.root().writer.release();
        }
    }
}

/// A transaction whose changes are published and that is still the root's
/// writer ([`MemTransaction::commit_held`]).
pub struct Applied {
    /// Its changes are what the publication replaced.
    tx: MemTransaction,
}

impl Applied {
    /// What was published before is published again; the root is given up.
    pub fn revert(mut self) {
        self.tx.apply(false);
    }
}

impl KvWriter for MemTransaction {
    type Error = Error;
    fn upsert(&mut self, key: &[u8], value: &[u8]) -> Result<()> {
        self.overlay.upsert(key, value);
        Ok(())
    }
    fn remove(&mut self, key: &[u8]) -> Result<i32> {
        let published = self.inner.roots[self.root].read();
        Ok(self.overlay.remove(&published, key))
    }
}

impl KvTransaction for MemTransaction {
    fn commit(mut self) -> Result<()> {
        self.apply(false);
        Ok(())
    }
    fn get_with(&self, key: &[u8], callback: impl FnOnce(&[u8])) -> Result<bool> {
        Ok(self.view(|base, changes| match get(base, &[changes], key) {
            Some(value) => {
                callback(value);
                true
            }
            None => false,
        }))
    }
}

impl AbortableTransaction for MemTransaction {
    fn abort(self) -> Result<()> {
        Ok(())
    }
}

/// "Another transaction" as a tree: a cursor over the transaction's view.
/// It borrows the transaction, which therefore cannot be written while the
/// cursor lives.
impl<'t> KvTree for &'t MemTransaction {
    type Error = Error;
    type Cursor = MemCursor<'t>;
    fn snapshot_cursor(&self) -> Result<MemCursor<'t>> {
        Ok(MemCursor::new(
            self.root().read().clone(),
            Some(&self.overlay.changes),
        ))
    }
}

// ── the cursor ─────────────────────────────────────────────────────────────────

enum At {
    REnd,
    Key(Vec<u8>),
    End,
}

/// A cursor over a snapshot of a root, or over a transaction's view.
pub struct MemCursor<'t> {
    base: Arc<Map>,
    changes: Option<&'t Changes>,
    at: At,
}

impl<'t> MemCursor<'t> {
    fn new(base: Arc<Map>, changes: Option<&'t Changes>) -> MemCursor<'t> {
        MemCursor {
            base,
            changes,
            at: At::End,
        }
    }
    fn go(&mut self, forwards: bool, bound: Bound<&[u8]>) -> bool {
        let layers: &[&Changes] = match &self.changes {
            Some(changes) => std::slice::from_ref(changes),
            None => &[],
        };
        let found = if forwards {
            forward(&self.base, layers, bound, Bound::Unbounded)
        } else {
            backward(&self.base, layers, Bound::Unbounded, bound)
        }
        .map(|(k, _)| k.to_vec());
        match found {
            Some(key) => {
                self.at = At::Key(key);
                true
            }
            None => {
                self.at = if forwards { At::End } else { At::REnd };
                false
            }
        }
    }
    fn current(&self) -> Option<&[u8]> {
        let At::Key(key) = &self.at else {
            return None;
        };
        let layers: &[&Changes] = match &self.changes {
            Some(changes) => std::slice::from_ref(changes),
            None => &[],
        };
        get(&self.base, layers, key)
    }
}

impl KvCursor for MemCursor<'_> {
    type Error = Error;
    fn seek_begin(&mut self) -> Result<bool> {
        Ok(self.go(true, Bound::Unbounded))
    }
    fn lower_bound(&mut self, key: &[u8]) -> Result<bool> {
        Ok(self.go(true, Bound::Included(key)))
    }
    fn next(&mut self) -> Result<bool> {
        Ok(match std::mem::replace(&mut self.at, At::End) {
            At::REnd => self.go(true, Bound::Unbounded),
            At::Key(key) => self.go(true, Bound::Excluded(&key)),
            At::End => false,
        })
    }
    fn is_end(&self) -> bool {
        matches!(self.at, At::End)
    }
    fn key(&self) -> &[u8] {
        match &self.at {
            At::Key(key) => key,
            _ => &[],
        }
    }
    fn value(&mut self) -> Result<Option<Vec<u8>>> {
        Ok(self.current().map(<[u8]>::to_vec))
    }
}

impl MergeableCursor for MemCursor<'_> {
    fn seek_last(&mut self) -> Result<bool> {
        Ok(self.go(false, Bound::Unbounded))
    }
    fn upper_bound(&mut self, key: &[u8]) -> Result<bool> {
        Ok(self.go(false, Bound::Included(key)))
    }
    fn prev(&mut self) -> Result<bool> {
        Ok(match std::mem::replace(&mut self.at, At::REnd) {
            At::End => self.go(false, Bound::Unbounded),
            At::Key(key) => self.go(false, Bound::Excluded(&key)),
            At::REnd => false,
        })
    }
    fn is_rend(&self) -> bool {
        matches!(self.at, At::REnd)
    }
    fn is_subtree(&mut self) -> Result<bool> {
        Ok(false)
    }
    fn get_value(&mut self, callback: impl FnOnce(&[u8])) -> Result<bool> {
        Ok(match self.current() {
            Some(value) => {
                callback(value);
                true
            }
            None => false,
        })
    }
    fn get_with(&mut self, key: &[u8], callback: impl FnOnce(&[u8])) -> Result<bool> {
        let layers: &[&Changes] = match &self.changes {
            Some(changes) => std::slice::from_ref(changes),
            None => &[],
        };
        Ok(match get(&self.base, layers, key) {
            Some(value) => {
                callback(value);
                true
            }
            None => false,
        })
    }
}

/// The bundle, as `adb::KvEngine` ties it together.
pub struct Memory;
impl KvEngine for Memory {
    type Error = Error;
    type Database = MemDatabase;
    type WriteSession = MemWriteSession;
    type ReadSession = MemReadSession;
    type Transaction = MemTransaction;
    type Cursor = MemCursor<'static>;
}

const _: fn() = || {
    fn send_sync<T: Send + Sync>() {}
    fn send<T: Send>() {}
    send_sync::<MemDatabase>();
    send_sync::<MemTree>();
    send::<MemTransaction>();
};

#[cfg(test)]
mod tests {
    use super::*;

    fn db_with(rows: &[(&[u8], &[u8])]) -> MemDatabase {
        let db = MemDatabase::new(2);
        let mut tx = db
            .start_write_session()
            .unwrap()
            .start_transaction(0)
            .unwrap();
        for (k, v) in rows {
            tx.upsert(k, v).unwrap();
        }
        tx.commit().unwrap();
        db
    }

    #[test]
    fn the_cursor_keeps_the_contract_of_adb() {
        let db = db_with(&[
            (b"a", b"1"),
            (b"c", b"3"),
            (b"e", b"5"),
            (b"", b"empty key"),
            (b"c\0", b""),
        ]);
        let mut c = db.start_read_session().unwrap().create_cursor(0).unwrap();
        assert!(c.seek_begin().unwrap());
        assert_eq!(c.key(), b"");
        assert_eq!(c.value().unwrap().as_deref(), Some(b"empty key".as_slice()));
        assert!(c.lower_bound(b"b").unwrap());
        assert_eq!(c.key(), b"c");
        assert!(c.next().unwrap());
        // a prefix before its extensions; the empty value is a value
        assert_eq!(c.key(), b"c\0");
        assert_eq!(c.value().unwrap().as_deref(), Some(b"".as_slice()));
        // upper_bound is a floor: the last key <= key
        assert!(c.upper_bound(b"b").unwrap());
        assert_eq!(c.key(), b"a");
        assert!(c.upper_bound(b"c").unwrap());
        assert_eq!(c.key(), b"c");
        assert!(c.seek_last().unwrap());
        assert_eq!(c.key(), b"e");
        assert!(!c.next().unwrap());
        assert!(c.is_end());
        assert!(c.prev().unwrap());
        assert_eq!(c.key(), b"e");
        assert!(c.seek_begin().unwrap());
        assert!(!c.prev().unwrap());
        assert!(c.is_rend());
        assert!(c.next().unwrap());
        assert_eq!(c.key(), b"");
        assert_eq!(c.get(b"e").unwrap().as_deref(), Some(b"5".as_slice()));
        assert_eq!(c.get(b"d").unwrap(), None);
        assert!(!c.lower_bound(b"f").unwrap());
        // root 1 is another database
        assert!(!db
            .start_read_session()
            .unwrap()
            .create_cursor(1)
            .unwrap()
            .seek_begin()
            .unwrap());
        assert_eq!(
            db.start_read_session().unwrap().create_cursor(2).err(),
            Some(Error::NoSuchRoot(2))
        );
    }

    #[test]
    fn a_transaction_reads_its_own_writes_and_nobody_else_does_before_the_commit() {
        let db = db_with(&[(b"a", b"1"), (b"b", b"2"), (b"c", b"3")]);
        let ws = db.start_write_session().unwrap();
        let rs = db.start_read_session().unwrap();
        let snapshot = ws.get_root(0).unwrap();
        let mut tx = ws.start_transaction(0).unwrap();
        tx.upsert(b"b", b"two").unwrap();
        assert_eq!(tx.remove(b"a").unwrap(), 0);
        assert_eq!(tx.remove(b"a").unwrap(), -1);
        assert_eq!(tx.remove(b"zz").unwrap(), -1);
        tx.upsert(b"d", b"4").unwrap();
        assert_eq!(tx.get(b"b").unwrap().as_deref(), Some(b"two".as_slice()));
        assert_eq!(tx.get(b"a").unwrap(), None);
        {
            let mut c = (&tx).snapshot_cursor().unwrap();
            let mut keys = Vec::new();
            let mut more = c.seek_begin().unwrap();
            while more {
                keys.push(c.key().to_vec());
                more = c.next().unwrap();
            }
            assert_eq!(keys, [b"b".to_vec(), b"c".to_vec(), b"d".to_vec()]);
            assert!(c.seek_last().unwrap());
            assert!(c.prev().unwrap() && c.prev().unwrap());
            assert_eq!(c.key(), b"b");
            assert!(!c.prev().unwrap());
        }
        assert_eq!(
            rs.view(0, |m| m.get(b"b".as_slice()).cloned())
                .unwrap()
                .as_deref(),
            Some(b"2".as_slice())
        );
        tx.commit().unwrap();
        assert_eq!(
            rs.view(0, |m| m.keys().cloned().collect::<Vec<_>>())
                .unwrap(),
            [b"b".to_vec(), b"c".to_vec(), b"d".to_vec()]
        );
        // the snapshot taken before is as it was
        let mut c = snapshot.snapshot_cursor().unwrap();
        assert!(c.seek_begin().unwrap());
        assert_eq!(c.key(), b"a");
        assert_eq!(c.get(b"b").unwrap().as_deref(), Some(b"2".as_slice()));
    }

    #[test]
    fn a_nested_section_is_a_mark_and_its_abort_goes_back_to_it() {
        let db = db_with(&[(b"a", b"1"), (b"b", b"2")]);
        let ws = db.start_write_session().unwrap();
        let mut tx = ws.start_transaction(0).unwrap();
        tx.upsert(b"a", b"outer").unwrap();
        tx.upsert(b"n", b"new").unwrap();
        let outer = tx.mark();
        tx.upsert(b"a", b"inner").unwrap();
        assert_eq!(tx.remove(b"b").unwrap(), 0);
        assert_eq!(tx.remove(b"n").unwrap(), 0);
        let inner = tx.mark();
        tx.upsert(b"b", b"innermost").unwrap();
        tx.upsert(b"n", b"again").unwrap();
        tx.rollback(inner);
        assert_eq!(tx.get(b"a").unwrap().as_deref(), Some(b"inner".as_slice()));
        assert_eq!(tx.get(b"b").unwrap(), None);
        assert_eq!(tx.get(b"n").unwrap(), None);
        tx.rollback(outer);
        assert_eq!(tx.get(b"a").unwrap().as_deref(), Some(b"outer".as_slice()));
        assert_eq!(tx.get(b"b").unwrap().as_deref(), Some(b"2".as_slice()));
        assert_eq!(tx.get(b"n").unwrap().as_deref(), Some(b"new".as_slice()));
        tx.rollback(0);
        assert!(tx.is_clean());
        tx.upsert(b"z", b"26").unwrap();
        // abort: nothing of it is published
        tx.abort().unwrap();
        let rs = db.start_read_session().unwrap();
        assert_eq!(rs.view(0, |m| m.len()).unwrap(), 2);
    }

    #[test]
    fn a_held_commit_can_be_taken_back() {
        let db = db_with(&[(b"a", b"1"), (b"b", b"2")]);
        let ws = db.start_write_session().unwrap();
        let rs = db.start_read_session().unwrap();
        let rows = || rs.view(0, |m| m.clone()).unwrap();
        let before = rows();
        let mut tx = ws.start_transaction(0).unwrap();
        tx.upsert(b"a", b"one").unwrap();
        tx.remove(b"b").unwrap();
        tx.upsert(b"c", b"3").unwrap();
        let applied = tx.commit_held();
        assert_eq!(
            rows().get(b"a".as_slice()).map(Vec::as_slice),
            Some(b"one".as_slice())
        );
        assert_eq!(rows().len(), 2);
        // still the writer
        assert_eq!(
            ws.start_transaction(0).err(),
            Some(Error::WriterIsThisThread)
        );
        applied.revert();
        assert_eq!(rows(), before);
        let mut tx = ws.start_transaction(0).unwrap();
        tx.upsert(b"c", b"3").unwrap();
        drop(tx.commit_held());
        assert_eq!(rows().len(), 3);
        ws.start_transaction(0).unwrap().abort().unwrap();
    }

    #[test]
    fn two_threads_on_one_key_take_it_once() {
        // A one-use row: each round one thread puts it, two threads try to
        // consume it (read, then remove) in a transaction of their own.
        const ROUNDS: usize = 2000;
        let db = MemDatabase::new(1);
        let taken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let round = Arc::new(std::sync::Barrier::new(3));
        let consumers: Vec<_> = (0..2)
            .map(|_| {
                let (db, taken, round) = (db.clone(), taken.clone(), round.clone());
                std::thread::spawn(move || {
                    let ws = db.start_write_session().unwrap();
                    let mut mine = 0;
                    for _ in 0..ROUNDS {
                        round.wait();
                        let mut tx = ws.start_transaction(0).unwrap();
                        if tx.get(b"ticket").unwrap().is_some() {
                            assert_eq!(tx.remove(b"ticket").unwrap(), 0);
                            taken.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            mine += 1;
                        }
                        tx.commit().unwrap();
                        round.wait();
                    }
                    mine
                })
            })
            .collect();
        let ws = db.start_write_session().unwrap();
        for i in 0..ROUNDS {
            let mut tx = ws.start_transaction(0).unwrap();
            tx.upsert(b"ticket", &i.to_be_bytes()).unwrap();
            tx.commit().unwrap();
            round.wait();
            round.wait();
            assert_eq!(
                taken.load(std::sync::atomic::Ordering::Relaxed),
                i + 1,
                "round {i}"
            );
        }
        let each: Vec<usize> = consumers.into_iter().map(|t| t.join().unwrap()).collect();
        assert_eq!(each.iter().sum::<usize>(), ROUNDS);
        assert!(db
            .start_read_session()
            .unwrap()
            .view(0, |m| m.is_empty())
            .unwrap());
    }
}
