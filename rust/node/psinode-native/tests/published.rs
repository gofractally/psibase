//! `published.rs`: the lock-free publication the head is read through (plan
//! T32, phase 1). Readers load in a loop while one publisher publishes as
//! fast as it can and releases what it replaced.
//!
//! What is checked:
//!
//! * no reader ever holds a value the publisher has released. Released
//!   values are poisoned and kept (`Published::quarantined`), so this does
//!   not depend on what freed memory happens to contain. (AddressSanitizer
//!   needs a nightly toolchain; the project builds with stable only.)
//! * the versions one reader sees never go backwards, and the value it is
//!   lent is the value of that version;
//! * every value is dropped exactly once, by the publishing thread, and
//!   nothing is left when the readers have gone;
//! * the same with values freed for real (no quarantine): the test then
//!   only shows that nothing crashes and the counts are right;
//! * a reader that holds a value keeps exactly that one alive.

use psinode_native::published::{Published, Reader, MAX_READERS};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Barrier};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

/// What is published. `check` is derived from `version`, so that a reader
/// that got a torn or stale value notices.
struct Payload {
    version: u64,
    check: u64,
    drops: Arc<Drops>,
}

struct Drops {
    count: AtomicUsize,
    /// Set if a value was dropped by a thread other than the publisher.
    wrong_thread: AtomicBool,
    publisher: std::sync::Mutex<Option<ThreadId>>,
}

impl Drop for Payload {
    fn drop(&mut self) {
        self.drops.count.fetch_add(1, SeqCst);
        if let Some(publisher) = *self.drops.publisher.lock().unwrap() {
            if std::thread::current().id() != publisher {
                self.drops.wrong_thread.store(true, SeqCst);
            }
        }
    }
}

fn payload(version: u64, drops: &Arc<Drops>) -> Payload {
    Payload {
        version,
        check: version.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x5555,
        drops: drops.clone(),
    }
}

fn stress(quarantine: bool, readers: usize, run_for: Duration) {
    let drops = Arc::new(Drops {
        count: AtomicUsize::new(0),
        wrong_thread: AtomicBool::new(false),
        publisher: std::sync::Mutex::new(None),
    });
    let first = payload(1, &drops);
    let cell = Arc::new(if quarantine {
        Published::quarantined(first)
    } else {
        Published::new(first)
    });
    let stop = Arc::new(AtomicBool::new(false));
    let start = Arc::new(Barrier::new(readers + 1));
    let loads = Arc::new(AtomicU64::new(0));
    let changes = Arc::new(AtomicU64::new(0));

    let handles: Vec<_> = (0..readers)
        .map(|index| {
            let (cell, stop, start, loads, changes) = (
                cell.clone(),
                stop.clone(),
                start.clone(),
                loads.clone(),
                changes.clone(),
            );
            std::thread::spawn(move || {
                let mut reader = Reader::new(&cell).expect("a slot");
                start.wait();
                let mut last = 0u64;
                let (mut my_loads, mut my_changes) = (0u64, 0u64);
                while !stop.load(SeqCst) {
                    // What a query thread does: look, and take the new value
                    // only if there is one. Some readers always load, some
                    // release in between, so that every transition of a
                    // slot is exercised.
                    if index % 3 == 0 || reader.changed() {
                        let (value, version) = reader.load();
                        assert_eq!(value.version, version);
                        assert_eq!(
                            value.check,
                            version.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x5555
                        );
                        assert!(version >= last, "version went back: {last} then {version}");
                        if version != last {
                            my_changes += 1;
                        }
                        last = version;
                        my_loads += 1;
                    }
                    if quarantine {
                        // Hold it for a while, looking again and again:
                        // the publisher goes through many values meanwhile.
                        for _ in 0..(index % 5) * 20 {
                            assert!(reader.held_is_live(), "a reader holds a released value");
                            std::hint::spin_loop();
                        }
                        assert!(reader.held_is_live(), "a reader holds a released value");
                    }
                    if index % 4 == 1 && my_loads % 64 == 0 {
                        reader.release();
                    }
                }
                loads.fetch_add(my_loads, SeqCst);
                changes.fetch_add(my_changes, SeqCst);
                last
            })
        })
        .collect();

    *drops.publisher.lock().unwrap() = Some(std::thread::current().id());
    start.wait();
    let begun = Instant::now();
    let mut version = 1;
    while begun.elapsed() < run_for {
        for _ in 0..256 {
            version += 1;
            assert_eq!(cell.publish(payload(version, &drops)), version);
        }
    }
    stop.store(true, SeqCst);
    let mut greatest = 0;
    for handle in handles {
        greatest = greatest.max(handle.join().expect("a reader failed"));
    }
    assert!(greatest <= version);
    assert!(loads.load(SeqCst) > 0);
    // The readers are gone: nothing protects a replaced value.
    assert_eq!(
        cell.collect(),
        0,
        "replaced values are still held with no reader left"
    );
    // Everything but the current value has been dropped, each once.
    assert_eq!(drops.count.load(SeqCst) as u64, version - 1);
    assert!(
        !drops.wrong_thread.load(SeqCst),
        "a value was dropped by a thread that is not the publisher"
    );
    eprintln!(
        "published stress (quarantine {quarantine}): {readers} readers, {} publications in {:?}, {} loads, {} version changes seen",
        version - 1,
        begun.elapsed(),
        loads.load(SeqCst),
        changes.load(SeqCst)
    );
    drop(cell);
    assert_eq!(drops.count.load(SeqCst) as u64, version);
}

fn run_seconds() -> Duration {
    let seconds = std::env::var("PSINODE_PUBLISHED_STRESS_SECONDS")
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(2.0);
    Duration::from_secs_f64(seconds)
}

#[test]
fn readers_never_hold_a_released_value_and_versions_never_go_back() {
    stress(true, 8, run_seconds());
}

#[test]
fn the_same_with_values_freed_for_real() {
    stress(false, 8, run_seconds());
}

#[test]
fn more_readers_than_cores_is_no_different() {
    stress(true, 48, run_seconds());
}

#[test]
fn a_held_value_is_kept_and_only_that_one() {
    let drops = Arc::new(Drops {
        count: AtomicUsize::new(0),
        wrong_thread: AtomicBool::new(false),
        publisher: std::sync::Mutex::new(None),
    });
    let cell = Arc::new(Published::quarantined(payload(1, &drops)));
    let mut a = Reader::new(&cell).unwrap();
    let mut b = Reader::new(&cell).unwrap();
    assert!(a.changed());
    assert_eq!(a.load().1, 1);
    assert!(!a.changed());
    cell.publish(payload(2, &drops));
    assert!(a.changed());
    assert_eq!(b.load().1, 2);
    cell.publish(payload(3, &drops));
    cell.publish(payload(4, &drops));
    // 1 is held by a, 2 by b; 3 was replaced with nobody on it.
    assert_eq!(drops.count.load(SeqCst), 1);
    assert_eq!(cell.collect(), 2);
    assert!(a.held_is_live() && b.held_is_live());
    // a moves on: 1 goes at the next pass.
    assert_eq!(a.load().1, 4);
    assert_eq!(cell.collect(), 1);
    assert_eq!(drops.count.load(SeqCst), 2);
    // b lets go without loading.
    b.release();
    assert!(b.changed());
    assert_eq!(cell.collect(), 0);
    assert_eq!(drops.count.load(SeqCst), 3);
    drop(a);
    drop(b);
    drop(cell);
    assert_eq!(drops.count.load(SeqCst), 4);
}

#[test]
fn a_cell_has_a_bounded_number_of_readers_and_gives_slots_back() {
    let cell = Arc::new(Published::new(0u32));
    let mut readers: Vec<_> = (0..MAX_READERS)
        .map(|_| Reader::new(&cell).unwrap())
        .collect();
    assert!(Reader::new(&cell).is_none());
    readers.pop();
    let again = Reader::new(&cell);
    assert!(again.is_some());
}
