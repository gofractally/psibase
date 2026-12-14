//! A value one thread publishes and many threads read, without a lock and
//! without a reference count that the readers share (plan T32: "the head,
//! without a lock").
//!
//! Not in the C++, which reads the head under `headMutex` and the node-local
//! databases under `subjectiveMutex` and keeps each alive with a
//! `shared_ptr`: one lock and two writes of a shared count per request, on
//! lines every HTTP thread writes.
//!
//! # What it is
//!
//! [`Published<T>`] holds the current value behind one atomic pointer, with
//! the version number of that value beside it. The two are in a line of
//! their own that is written only when a new value is published (once a
//! block for the head). A [`Reader`] belongs to one thread. It remembers the
//! version it last took and the value of that version:
//!
//! * [`Reader::changed`] is one load of that line. Between two publications
//!   nobody writes the line, so every core keeps it in its cache and a
//!   request costs no cache miss and no write to shared memory;
//! * [`Reader::load`] moves the reader to the newest value and lends it. It
//!   writes only the reader's own **slot**: a word in a 128-byte line that
//!   no other reader writes, and that the publisher only reads.
//!
//! The publisher frees a value it has replaced when no slot protects it
//! any longer: every value is released by the publishing thread, never by a
//! reader. (The node thread publishes; what a revision holds, trees of the
//! store, is given back to the store by the thread that drops the last
//! reference, and that is work a query thread should not be given.)
//!
//! # The protocol
//!
//! A slot holds one of: `FREE` (no reader), `IDLE` (a reader that holds
//! nothing), `PIN(v)` ("I am taking the pointer and may use any value of
//! version `v` or later"), `HOLD(v)` ("I use the value of version `v` and no
//! other").
//!
//! ```text
//! reader, to move to the newest value        publisher, to publish `new`
//!   R1  v = version.load()                     W1  old = ptr.swap(new)
//!   R2  slot.store(PIN(v))                     W2  version.store(new.version)
//!   R3  p = ptr.load()                         W3  retire(old)
//!   R4  slot.store(HOLD(p.version))            W4  for every slot: s = slot.load()
//!   ... uses *p until its next R2 ...          W5  free each retired value r unless
//!                                                  some s is HOLD(r.version) or
//!                                                  PIN(x) with x <= r.version
//! ```
//!
//! # Why a reader never uses a freed value (the reclamation argument)
//!
//! R2, R3, W1 and W4 are `SeqCst`, so they have one order that every thread
//! agrees on. Take a reader that got `p` at R3 and a pass W4..W5 of the
//! publisher that could free `p`, which means `p` was retired before the
//! pass: its W1 (the swap that took `p` out) is before the pass's W4.
//!
//! * If the pass read the reader's slot **after** R2: it read `PIN(v)`, or
//!   `HOLD(p.version)` if R4 was already done (a later R2 of the same reader
//!   would mean the reader had stopped using `p`). `p.version >= v`: the
//!   reader saw version `v` at R1, the publisher stores a version (W2) only
//!   after it has stored that value's pointer (W1), and pointers are only
//!   ever replaced by newer ones, so R3, which comes after R1, reads the
//!   value of version `v` or a newer one. Either way W5 keeps `p`.
//! * If the pass read the slot **before** R2: then R3 is after that read,
//!   which is after the swap that took `p` out, so R3 cannot have read `p`.
//!   (It may read a new value that was allocated where a freed one was;
//!   that is a live value.)
//!
//! The step from `PIN(v)` to `HOLD(n)` (R4) is one store; a pass sees one or
//! the other, and both protect `n`. A value that a pass has to keep is
//! looked at again by the next pass, so it is freed one publication after
//! its last reader moved on, or by [`Published::collect`].
//!
//! # Why versions never go backwards for a reader (the ordering argument)
//!
//! Versions are given by the one publisher, under its lock, in increasing
//! order, and `ptr` is only ever swapped from a value to a newer one. A
//! reader's R3 loads are ordered among themselves and with the swaps
//! (`SeqCst`), so each load sees a value at least as new as the load before
//! it. `changed()` uses `Acquire` on the version: it is a hint (a reader
//! that misses a publication by a moment sees it at its next request), and
//! `Acquire` is what makes R1's `v` a version whose pointer is already in
//! place (W1 happens before W2, W2 synchronizes with R1).
//!
//! # What is tested
//!
//! `tests/published.rs`: readers loading in a loop while a publisher
//! publishes as fast as it can, with freed values poisoned and kept
//! ([`Published::quarantined`]) so that a reader holding one is caught
//! without relying on what freed memory happens to contain; versions per
//! reader never decreasing; every value dropped exactly once, by the
//! publishing thread. (The sanitizers need a nightly toolchain, which this
//! project does not use.)

use std::cell::Cell;
use std::marker::PhantomData;
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release, SeqCst};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize};
use std::sync::{Arc, Mutex};

/// The most readers one [`Published`] has at a time: as many as the store
/// has sessions.
pub const MAX_READERS: usize = 64;

/// A line of its own: 128 bytes, the unit the prefetcher of the M-series
/// cores works in and two lines of x86-64.
#[repr(align(128))]
struct Padded<T>(T);

const FREE: u64 = u64::MAX;
const IDLE: u64 = u64::MAX - 1;
const fn pin(version: u64) -> u64 {
    version << 1 | 1
}
const fn hold(version: u64) -> u64 {
    version << 1
}

struct Node<T> {
    version: u64,
    /// Set when the publisher has released the node. Only looked at when
    /// released nodes are kept ([`Published::quarantined`]).
    released: AtomicBool,
    /// `None` only in a released node that is kept.
    value: Option<T>,
}

struct Current<T> {
    ptr: AtomicPtr<Node<T>>,
    version: AtomicU64,
}

struct Retired<T> {
    list: Vec<*mut Node<T>>,
    /// Released nodes that are kept (see [`Published::quarantined`]).
    kept: Vec<*mut Node<T>>,
    next_version: u64,
}

/// See the module documentation.
pub struct Published<T> {
    /// Read by every reader, written only by a publication.
    current: Padded<Current<T>>,
    /// One per reader; a reader writes its own and nobody else's.
    slots: Box<[Padded<AtomicU64>]>,
    /// How many of the slots have ever been taken (the publisher looks at
    /// no more).
    used: Padded<AtomicUsize>,
    /// The publisher's own: taken by `publish` and `collect`, never by a
    /// reader.
    retired: Padded<Mutex<Retired<T>>>,
    quarantine: bool,
}

// SAFETY: a `Published<T>` owns values of `T` (in nodes it allocated) and
// hands `&T` to readers on other threads, so it is `Send`/`Sync` exactly
// when `T` is both: the raw pointers in `current` and `retired` are owned
// boxes, reached only as the module documentation describes.
unsafe impl<T: Send + Sync> Send for Published<T> {}
// SAFETY: as above.
unsafe impl<T: Send + Sync> Sync for Published<T> {}

impl<T> Published<T> {
    pub fn new(value: T) -> Published<T> {
        Self::make(value, false)
    }

    /// For tests: a value the publisher releases is dropped, and its node is
    /// marked and kept allocated until the `Published` goes, so that
    /// [`Reader::held_is_live`] can tell a reader that holds a released
    /// value without reading freed memory.
    pub fn quarantined(value: T) -> Published<T> {
        Self::make(value, true)
    }

    fn make(value: T, quarantine: bool) -> Published<T> {
        let first = Box::into_raw(Box::new(Node {
            version: 1,
            released: AtomicBool::new(false),
            value: Some(value),
        }));
        Published {
            current: Padded(Current {
                ptr: AtomicPtr::new(first),
                version: AtomicU64::new(1),
            }),
            slots: (0..MAX_READERS)
                .map(|_| Padded(AtomicU64::new(FREE)))
                .collect(),
            used: Padded(AtomicUsize::new(0)),
            retired: Padded(Mutex::new(Retired {
                list: Vec::new(),
                kept: Vec::new(),
                next_version: 2,
            })),
            quarantine,
        }
    }

    fn retired(&self) -> std::sync::MutexGuard<'_, Retired<T>> {
        self.retired.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The version of the newest value. One load of a line that only a
    /// publication writes.
    pub fn version(&self) -> u64 {
        self.current.0.version.load(Acquire)
    }

    /// Replaces the value; returns its version. Values it replaced that no
    /// reader protects are dropped here, on the calling thread.
    ///
    /// Meant for one thread (the node thread). A second publisher waits for
    /// the first; no reader ever waits for either.
    pub fn publish(&self, value: T) -> u64 {
        let mut retired = self.retired();
        let version = retired.next_version;
        retired.next_version += 1;
        let node = Box::into_raw(Box::new(Node {
            version,
            released: AtomicBool::new(false),
            value: Some(value),
        }));
        // W1, then W2: a reader that sees `version` finds its pointer.
        let old = self.current.0.ptr.swap(node, SeqCst);
        self.current.0.version.store(version, SeqCst);
        retired.list.push(old);
        self.release_unprotected(&mut retired);
        version
    }

    /// Drops the replaced values that no reader protects any more. A
    /// publication does this too; this is for a publisher that wants a value
    /// gone before its next publication. Returns how many are still held.
    pub fn collect(&self) -> usize {
        let mut retired = self.retired();
        self.release_unprotected(&mut retired);
        retired.list.len()
    }

    /// W4 and W5.
    fn release_unprotected(&self, retired: &mut Retired<T>) {
        if retired.list.is_empty() {
            return;
        }
        let used = self.used.0.load(Acquire).min(MAX_READERS);
        let mut held = [0u64; MAX_READERS];
        let mut held_count = 0;
        let mut least_pin = u64::MAX;
        for slot in &self.slots[..used] {
            let state = slot.0.load(SeqCst);
            if state == FREE || state == IDLE {
                continue;
            }
            if state & 1 == 1 {
                least_pin = least_pin.min(state >> 1);
            } else {
                held[held_count] = state >> 1;
                held_count += 1;
            }
        }
        let held = &held[..held_count];
        let quarantine = self.quarantine;
        let mut kept = Vec::new();
        retired.list.retain(|&node| {
            // SAFETY: a retired node is a box this cell allocated and has
            // not freed (it is freed only below, and then leaves the list).
            // Its `version` is never written after the node is made.
            let version = unsafe { (*node).version };
            if version >= least_pin || held.contains(&version) {
                return true;
            }
            if quarantine {
                // SAFETY: no reader protects the node (the module's
                // argument), so no `&T` into it exists and nobody else
                // writes it: the publisher's lock is held. The node stays
                // allocated; only its value goes.
                unsafe {
                    (*node).released.store(true, Release);
                    drop((*node).value.take());
                }
                kept.push(node);
            } else {
                // SAFETY: the node came from `Box::into_raw`, is in the list
                // once, and no reader protects it: no reference into it
                // exists or can be made (a reader takes pointers from
                // `current` only, where this node no longer is).
                drop(unsafe { Box::from_raw(node) });
            }
            false
        });
        retired.kept.append(&mut kept);
    }
}

impl<T> Drop for Published<T> {
    fn drop(&mut self) {
        // Every reader holds an `Arc` of the cell: there is none left.
        let current = *self.current.0.ptr.get_mut();
        let retired = self.retired.0.get_mut().unwrap_or_else(|e| e.into_inner());
        for node in std::iter::once(current)
            .chain(retired.list.drain(..))
            .chain(retired.kept.drain(..))
        {
            // SAFETY: each is a box of this cell, in exactly one of the
            // three places, and nothing else refers to the cell any more.
            drop(unsafe { Box::from_raw(node) });
        }
    }
}

/// One thread's way to read a [`Published`]. Not `Send`: the thread that
/// made it uses it. It takes one of the cell's slots for as long as it
/// lives.
pub struct Reader<T> {
    cell: Arc<Published<T>>,
    slot: usize,
    held: Cell<*const Node<T>>,
    seen: Cell<u64>,
    _not_send: PhantomData<*const ()>,
}

impl<T> Reader<T> {
    /// `None`: the cell has [`MAX_READERS`] readers already.
    pub fn new(cell: &Arc<Published<T>>) -> Option<Reader<T>> {
        let slot = cell
            .slots
            .iter()
            .position(|slot| slot.0.compare_exchange(FREE, IDLE, SeqCst, Relaxed).is_ok())?;
        cell.used.0.fetch_max(slot + 1, SeqCst);
        Some(Reader {
            cell: cell.clone(),
            slot,
            held: Cell::new(std::ptr::null()),
            seen: Cell::new(0),
            _not_send: PhantomData,
        })
    }

    pub fn cell(&self) -> &Arc<Published<T>> {
        &self.cell
    }

    /// Whether a value newer than the one this reader last loaded has been
    /// published (always true before the first load). One load of a line
    /// nobody writes between publications.
    #[inline]
    pub fn changed(&self) -> bool {
        self.cell.current.0.version.load(Acquire) != self.seen.get()
    }

    /// The version this reader last loaded (0: none).
    pub fn seen(&self) -> u64 {
        self.seen.get()
    }

    /// Moves to the newest value and lends it, with its version. The value
    /// stays alive, and is not released by the publisher, until this reader
    /// loads again, releases, or is dropped.
    pub fn load(&mut self) -> (&T, u64) {
        let current = &self.cell.current.0;
        let slot = &self.cell.slots[self.slot].0;
        // R1..R4 of the module documentation. From R2 on the value held
        // before is no longer used: `&mut self` ended every borrow of it.
        let version = current.version.load(SeqCst);
        slot.store(pin(version), SeqCst);
        let node = current.ptr.load(SeqCst);
        // SAFETY: `node` was the current node at R3, after this reader's
        // slot said PIN(version) with `version <= node.version`; the
        // publisher frees no node that a slot protects (module
        // documentation, "Why a reader never uses a freed value"). The
        // reference lives until the next `load`/`release`, which `&mut self`
        // makes the end of this borrow, and through all of that time the
        // slot says PIN(<= node.version) or HOLD(node.version).
        let node_ref = unsafe { &*node };
        debug_assert!(node_ref.version >= version);
        slot.store(hold(node_ref.version), SeqCst);
        self.held.set(node);
        self.seen.set(node_ref.version);
        (
            node_ref
                .value
                .as_ref()
                .expect("a value that a reader protects was released"),
            node_ref.version,
        )
    }

    /// Stops holding a value: the publisher may release it. The next
    /// [`Reader::changed`] is true.
    pub fn release(&mut self) {
        self.held.set(std::ptr::null());
        self.seen.set(0);
        self.cell.slots[self.slot].0.store(IDLE, SeqCst);
    }

    /// For tests with [`Published::quarantined`]: whether the value this
    /// reader holds has not been released by the publisher. Always true if
    /// the protocol is right.
    pub fn held_is_live(&self) -> bool {
        let node = self.held.get();
        if node.is_null() {
            return true;
        }
        // SAFETY: with a quarantined cell a node is never freed while the
        // cell lives, and this reader keeps the cell alive.
        debug_assert!(self.cell.quarantine);
        !unsafe { &*node }.released.load(Acquire)
    }
}

impl<T> Drop for Reader<T> {
    fn drop(&mut self) {
        self.cell.slots[self.slot].0.store(FREE, SeqCst);
    }
}

const _: () = assert!(std::mem::align_of::<Padded<AtomicU64>>() == 128);
const _: () = assert!(std::mem::size_of::<Padded<AtomicU64>>() == 128);
