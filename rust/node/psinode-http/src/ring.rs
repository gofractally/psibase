//! A bounded queue from one thread to one other thread (plan T32, phase 2):
//! the hand-over of a query to a query worker and of its reply back, of an
//! accepted connection to a service thread, and of the node thread's
//! replies.
//!
//! * **Bounded**: the capacity is fixed when the ring is made (rounded up
//!   to a power of two) and its slots are one allocation, made then. A push
//!   into a full ring fails and gives the value back: the caller's
//!   back-pressure (a `503`, a refused connection). Nothing grows.
//! * **One producer, one consumer**: [`ring`] gives a [`Producer`] and a
//!   [`Consumer`]; each is `Send` and neither is `Clone` or `Sync`, so the
//!   compiler keeps each end on one thread at a time.
//! * **No allocation, no lock, no system call per operation**: a push is
//!   one load of the consumer's position (only when the producer's cached
//!   copy says "full"), a write of the slot and one store; a pop the same.
//! * **No false sharing**: the producer's position and the consumer's are
//!   each alone in a 128-byte line; the slots are written by the producer
//!   and read by the consumer, which is the hand-over itself.
//!
//! Why not `std::sync::mpsc::sync_channel`: whether a send and a receive on
//! it allocate or lock would have to be shown from its implementation in
//! this machine's toolchain, and the toolchain here (stable 1.100.0) is
//! installed without the standard library's source. A ring of this shape
//! is a page of code whose every step can be read here, and
//! `tests/ring.rs` drives it from two threads at full speed.
//!
//! Waking the other side is not the ring's business: the service threads
//! use a `futures_util::task::AtomicWaker` and the workers park
//! (`threads.rs`).

use std::cell::{Cell, UnsafeCell};
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[repr(align(128))]
struct Line(AtomicUsize);

struct Shared<T> {
    /// The next position the consumer takes. Written by the consumer only.
    head: Line,
    /// The next position the producer fills. Written by the producer only.
    tail: Line,
    mask: usize,
    slots: Box<[UnsafeCell<MaybeUninit<T>>]>,
}

// SAFETY: a slot is accessed by exactly one thread at a time. The producer
// writes slot `tail & mask` only while `tail - head < capacity`, i.e. while
// the consumer has not been told the slot holds a value (it reads slots in
// `head..tail` only, and `tail` is stored after the write, with Release).
// The consumer reads slot `head & mask` only while `head != tail`, having
// loaded `tail` with Acquire, so it sees the write; it then stores `head`
// (Release), after which the producer may reuse the slot. There is one
// `Producer` and one `Consumer` per ring and neither is `Sync` or `Clone`.
// Values of `T` move from one thread to the other, hence `T: Send`.
unsafe impl<T: Send> Send for Shared<T> {}
unsafe impl<T: Send> Sync for Shared<T> {}

impl<T> Drop for Shared<T> {
    fn drop(&mut self) {
        // Both ends are gone (they hold the `Arc`): what was pushed and
        // never popped is dropped here.
        let tail = *self.tail.0.get_mut();
        let mut head = *self.head.0.get_mut();
        while head != tail {
            // SAFETY: slots in `head..tail` hold values (see above), and
            // nothing else can reach them any more.
            unsafe { (*self.slots[head & self.mask].get()).assume_init_drop() };
            head = head.wrapping_add(1);
        }
    }
}

/// The end that pushes. One thread at a time.
pub struct Producer<T> {
    shared: Arc<Shared<T>>,
    /// The producer's own copy of `tail` and its last reading of `head`.
    tail: Cell<usize>,
    head: Cell<usize>,
}

/// The end that pops. One thread at a time.
pub struct Consumer<T> {
    shared: Arc<Shared<T>>,
    head: Cell<usize>,
    tail: Cell<usize>,
}

// SAFETY: an end may move to another thread (it is then that thread's);
// the `Cell`s make it `!Sync`, so it is never used from two at once.
unsafe impl<T: Send> Send for Producer<T> {}
unsafe impl<T: Send> Send for Consumer<T> {}

/// A ring that holds at least `capacity` values (at least 1; rounded up to
/// a power of two).
pub fn ring<T: Send>(capacity: usize) -> (Producer<T>, Consumer<T>) {
    let capacity = capacity.max(1).next_power_of_two();
    let slots: Box<[UnsafeCell<MaybeUninit<T>>]> = (0..capacity)
        .map(|_| UnsafeCell::new(MaybeUninit::uninit()))
        .collect();
    let shared = Arc::new(Shared {
        head: Line(AtomicUsize::new(0)),
        tail: Line(AtomicUsize::new(0)),
        mask: capacity - 1,
        slots,
    });
    (
        Producer {
            shared: shared.clone(),
            tail: Cell::new(0),
            head: Cell::new(0),
        },
        Consumer {
            shared,
            head: Cell::new(0),
            tail: Cell::new(0),
        },
    )
}

impl<T: Send> Producer<T> {
    pub fn capacity(&self) -> usize {
        self.shared.mask + 1
    }

    /// Pushes `value`, or gives it back if the ring is full.
    #[inline]
    pub fn push(&self, value: T) -> Result<(), T> {
        let tail = self.tail.get();
        if tail.wrapping_sub(self.head.get()) > self.shared.mask {
            // Full by the last reading: look again.
            self.head.set(self.shared.head.0.load(Ordering::Acquire));
            if tail.wrapping_sub(self.head.get()) > self.shared.mask {
                return Err(value);
            }
        }
        // SAFETY: `tail - head < capacity` (just checked against a `head`
        // that can only have advanced since), so the consumer does not read
        // this slot until `tail` is stored below, and no other producer
        // exists. The slot holds no value: it was never written or its
        // value was moved out by the pop that advanced `head` past it.
        unsafe { (*self.shared.slots[tail & self.shared.mask].get()).write(value) };
        let next = tail.wrapping_add(1);
        self.tail.set(next);
        self.shared.tail.0.store(next, Ordering::Release);
        Ok(())
    }

    /// How many values are in the ring by the producer's reading (an upper
    /// bound: the consumer may have taken some since).
    pub fn len(&self) -> usize {
        self.head.set(self.shared.head.0.load(Ordering::Acquire));
        self.tail.get().wrapping_sub(self.head.get())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<T: Send> Consumer<T> {
    /// The oldest value, if there is one.
    #[inline]
    pub fn pop(&self) -> Option<T> {
        let head = self.head.get();
        if head == self.tail.get() {
            self.tail.set(self.shared.tail.0.load(Ordering::Acquire));
            if head == self.tail.get() {
                return None;
            }
        }
        // SAFETY: `head != tail` by a `tail` loaded with Acquire, so the
        // producer's write of this slot happened before and is visible, and
        // the producer does not touch the slot again until `head` is stored
        // below. The value is moved out exactly once: `head` advances.
        let value =
            unsafe { (*self.shared.slots[head & self.shared.mask].get()).assume_init_read() };
        let next = head.wrapping_add(1);
        self.head.set(next);
        self.shared.head.0.store(next, Ordering::Release);
        Some(value)
    }

    /// Whether the ring is empty by a fresh reading.
    pub fn is_empty(&self) -> bool {
        self.tail.set(self.shared.tail.0.load(Ordering::Acquire));
        self.head.get() == self.tail.get()
    }
}
