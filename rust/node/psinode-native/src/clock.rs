//! The clock of the node's thread: where the consensus code, the block
//! production and the fork database read the time.
//!
//! In a node this is the system's clock and nothing else: [`now`] is
//! `Instant::now()`, [`system_now`] is `SystemTime::now()`, and
//! [`mock_random`] is `None` (the caller draws from the system's
//! generator).
//!
//! A test that runs several nodes on one thread ([`mock::install`], the
//! consensus simulation of `psinode/tests/consensus_sim`) replaces it for
//! that thread with a clock that moves only when the test moves it, and
//! with a seeded generator: every timer of every node of the thread is
//! then on the same virtual time, and a run is reproducible from its seed.
//! The C++ twin is `mock_clock` / `global_random` of
//! `libraries/net/include/psibase/mock_timer.hpp`, which the C++ nodes take
//! as a template parameter; here the node is not generic and the
//! substitution is this thread-local.
//!
//! Nothing here changes what a node does with the time it reads.

use std::cell::Cell;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy)]
struct Mock {
    /// The real instant the mock was installed at: virtual instants are
    /// this plus the virtual time that has passed.
    base: Instant,
    /// Virtual time since the epoch when the mock was installed.
    start: Duration,
    /// Virtual time that has passed since.
    elapsed: Duration,
    /// splitmix64 state.
    random: u64,
}

thread_local! {
    static MOCK: Cell<Option<Mock>> = const { Cell::new(None) };
}

/// The monotonic clock (timers, deadlines).
#[inline]
pub fn now() -> Instant {
    match MOCK.get() {
        None => Instant::now(),
        Some(mock) => mock.base + mock.elapsed,
    }
}

/// The wall clock (the time of a block).
#[inline]
pub fn system_now() -> SystemTime {
    match MOCK.get() {
        None => SystemTime::now(),
        Some(mock) => UNIX_EPOCH + mock.start + mock.elapsed,
    }
}

/// A number uniformly distributed in `[lo, hi]` from the generator of a
/// test, or `None` in a node (no mock on this thread): the caller then
/// draws from the system's generator.
pub fn mock_random(lo: u64, hi: u64) -> Option<u64> {
    let mut mock = MOCK.get()?;
    mock.random = mock.random.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = mock.random;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    MOCK.set(Some(mock));
    let span = hi.wrapping_sub(lo).wrapping_add(1);
    Some(if hi < lo || span == 0 {
        z
    } else {
        lo + z % span
    })
}

/// A deliberate fault in the consensus, for one thread (feature
/// `consensus-mutations`, which no node is built with): the test of the
/// simulation that shows that its fuzzer notices a rule that does not hold.
#[cfg(feature = "consensus-mutations")]
pub mod mutation {
    use std::cell::Cell;

    thread_local! {
        static WEAK_QUORUM: Cell<bool> = const { Cell::new(false) };
    }

    /// A BFT quorum is f+1 producers (`ProducerSet::threshold`), not 2f+1:
    /// one byzantine producer and one honest one prepare, commit and start
    /// a view.
    pub fn set_weak_quorum(on: bool) {
        WEAK_QUORUM.set(on);
    }

    pub fn weak_quorum() -> bool {
        WEAK_QUORUM.get()
    }
}

/// The clock of a test. Only tests call anything here.
pub mod mock {
    use super::*;

    /// Removes the mock of this thread when dropped.
    pub struct Guard(());

    impl Drop for Guard {
        fn drop(&mut self) {
            MOCK.set(None);
        }
    }

    /// From now on this thread's clock is virtual: it reads `start` since
    /// the epoch and stands still until [`advance`]. `seed` seeds
    /// [`mock_random`](super::mock_random).
    pub fn install(start: Duration, seed: u64) -> Guard {
        MOCK.set(Some(Mock {
            base: Instant::now(),
            start,
            elapsed: Duration::ZERO,
            random: seed,
        }));
        Guard(())
    }

    pub fn installed() -> bool {
        MOCK.get().is_some()
    }

    /// Moves the clock forward.
    pub fn advance(by: Duration) {
        let mut mock = MOCK.get().expect("no mock clock on this thread");
        mock.elapsed += by;
        MOCK.set(Some(mock));
    }

    /// Virtual time since the mock was installed.
    pub fn elapsed() -> Duration {
        MOCK.get().expect("no mock clock on this thread").elapsed
    }

    /// The virtual time since the epoch.
    pub fn since_epoch() -> Duration {
        let mock = MOCK.get().expect("no mock clock on this thread");
        mock.start + mock.elapsed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mock_clock_moves_only_when_it_is_moved() {
        let before = now();
        {
            let _guard = mock::install(Duration::from_secs(1), 7);
            let t0 = now();
            assert_eq!(now(), t0);
            assert_eq!(system_now(), UNIX_EPOCH + Duration::from_secs(1));
            mock::advance(Duration::from_millis(1500));
            assert_eq!(now() - t0, Duration::from_millis(1500));
            assert_eq!(system_now(), UNIX_EPOCH + Duration::from_millis(2500));
            let a = mock_random(10, 20).unwrap();
            assert!((10..=20).contains(&a));
        }
        assert!(mock_random(0, 1).is_none());
        assert!(now() >= before);
    }

    #[test]
    fn the_generator_of_a_seed_is_reproducible() {
        let draw = |seed| {
            let _guard = mock::install(Duration::ZERO, seed);
            (0..8)
                .map(|_| mock_random(0, u64::MAX).unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(draw(1), draw(1));
        assert_ne!(draw(1), draw(2));
    }
}
