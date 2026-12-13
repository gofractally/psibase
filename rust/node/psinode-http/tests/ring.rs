//! The stress test of `psinode_http::ring` (plan T32, phase 2): one
//! producer and one consumer at full speed.
//!
//! What it would catch: a value read before it was written or read twice
//! (the sequence check and the checksum in every value), a value lost or
//! dropped twice (the drop counter), a slot reused while it is being read
//! (the payload is a heap allocation whose contents are checked, so a torn
//! or freed value shows as a wrong sum or under a sanitizer).

use psinode_http::ring::ring;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

struct Item {
    seq: u64,
    payload: Box<[u64; 4]>,
    drops: Arc<AtomicU64>,
}

impl Item {
    fn new(seq: u64, drops: &Arc<AtomicU64>) -> Item {
        Item {
            seq,
            payload: Box::new([
                seq,
                !seq,
                seq.wrapping_mul(0x9e37_79b9_7f4a_7c15),
                seq ^ 0x5555,
            ]),
            drops: drops.clone(),
        }
    }
    fn check(&self) {
        let s = self.seq;
        assert_eq!(
            *self.payload,
            [s, !s, s.wrapping_mul(0x9e37_79b9_7f4a_7c15), s ^ 0x5555]
        );
    }
}

impl Drop for Item {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::Relaxed);
    }
}

fn run(capacity: usize, count: u64, slow_consumer: bool) {
    let drops = Arc::new(AtomicU64::new(0));
    let (tx, rx) = ring::<Item>(capacity);
    let full = Arc::new(AtomicU64::new(0));
    let producer = {
        let (drops, full) = (drops.clone(), full.clone());
        std::thread::spawn(move || {
            for seq in 0..count {
                let mut item = Item::new(seq, &drops);
                loop {
                    match tx.push(item) {
                        Ok(()) => break,
                        Err(back) => {
                            // Full: the value comes back whole.
                            back.check();
                            assert_eq!(back.seq, seq);
                            item = back;
                            full.fetch_add(1, Ordering::Relaxed);
                            std::hint::spin_loop();
                        }
                    }
                }
            }
        })
    };
    let consumer = std::thread::spawn(move || {
        let mut expected = 0u64;
        let mut empty = 0u64;
        while expected < count {
            match rx.pop() {
                Some(item) => {
                    item.check();
                    assert_eq!(item.seq, expected, "in order, each once");
                    expected += 1;
                    if slow_consumer && expected.is_multiple_of(1024) {
                        std::thread::yield_now();
                    }
                }
                None => {
                    empty += 1;
                    std::hint::spin_loop();
                }
            }
        }
        assert!(rx.pop().is_none());
        empty
    });
    producer.join().unwrap();
    consumer.join().unwrap();
    assert_eq!(
        drops.load(Ordering::Relaxed),
        count,
        "every value dropped exactly once"
    );
}

#[test]
fn one_producer_one_consumer_at_full_speed() {
    let count = if cfg!(debug_assertions) {
        2_000_000
    } else {
        20_000_000
    };
    run(1, count / 20, false);
    run(2, count / 4, false);
    run(64, count, false);
    run(1024, count, true);
}

#[test]
fn capacity_is_a_bound_and_leftovers_are_dropped() {
    let drops = Arc::new(AtomicU64::new(0));
    let (tx, rx) = ring::<Item>(5);
    assert_eq!(tx.capacity(), 8);
    for seq in 0..8 {
        assert!(tx.push(Item::new(seq, &drops)).is_ok());
    }
    let Err(back) = tx.push(Item::new(8, &drops)) else {
        panic!("full");
    };
    assert_eq!(back.seq, 8);
    drop(back);
    assert_eq!(rx.pop().unwrap().seq, 0);
    assert!(tx.push(Item::new(9, &drops)).is_ok());
    assert_eq!(tx.len(), 8);
    // 0 and the refused 8 are dropped; seven of the first eight and 9 stay.
    assert_eq!(drops.load(Ordering::Relaxed), 2);
    drop(tx);
    drop(rx);
    assert_eq!(drops.load(Ordering::Relaxed), 10);
}

/// Each end can move to another thread between operations.
#[test]
fn ends_move_between_threads() {
    let drops = Arc::new(AtomicU64::new(0));
    let (tx, rx) = ring::<Item>(4);
    tx.push(Item::new(0, &drops)).ok().unwrap();
    let tx = std::thread::spawn(move || {
        tx.push(Item::new(1, &drops)).ok().unwrap();
        tx
    })
    .join()
    .unwrap();
    let rx = std::thread::spawn(move || {
        assert_eq!(rx.pop().unwrap().seq, 0);
        rx
    })
    .join()
    .unwrap();
    assert_eq!(rx.pop().unwrap().seq, 1);
    assert!(rx.pop().is_none());
    drop(tx);
}
