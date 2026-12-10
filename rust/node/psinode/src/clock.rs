//! The clock and the random numbers of the node's thread
//! (`psinode_native::clock`): the system's in a node; virtual and seeded on
//! a thread where a test installed a mock (`tests/consensus_sim`).

pub use psinode_native::clock::{mock, now, system_now};

/// A number uniformly distributed in `[lo, hi]`.
pub fn random_range(lo: u64, hi: u64) -> u64 {
    match psinode_native::clock::mock_random(lo, hi) {
        Some(value) => value,
        None => rand::random_range(lo..=hi),
    }
}

pub fn random_u64() -> u64 {
    match psinode_native::clock::mock_random(0, u64::MAX) {
        Some(value) => value,
        None => rand::random::<u64>(),
    }
}
