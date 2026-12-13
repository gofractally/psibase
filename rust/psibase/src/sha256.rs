use sha2::{Digest, Sha256};

use crate::Checksum256;
pub fn sha256(data: &[u8]) -> Checksum256 {
    Checksum256::from(<[u8; 32]>::from(Sha256::digest(data)))
}

/// The SHA-256 of `data`, by the node (the host function `sha256`) where
/// the code runs as a service, and by this library anywhere else. The
/// same bytes as [`sha256`], several times faster in a service, and far
/// cheaper in gas on an index thread.
///
/// A service that calls this imports `sha256`, and **only a node that has
/// that host function admits it** (the Rust node from 2026-12-09; not the
/// C++ node yet). That is why [`sha256`] itself still hashes in the
/// service: a service that must run on every node keeps to it.
pub fn host_sha256(data: &[u8]) -> Checksum256 {
    #[cfg(target_family = "wasm")]
    {
        let mut out = [0u8; 32];
        // SAFETY: `data` is `data.len()` readable bytes and `out` 32
        // writable ones.
        unsafe { crate::native_raw::sha256(data.as_ptr(), data.len() as u32, out.as_mut_ptr()) };
        Checksum256::from(out)
    }
    #[cfg(not(target_family = "wasm"))]
    {
        sha256(data)
    }
}

#[cfg(test)]
mod speed {
    /// How fast this build hashes 302,342 bytes (a block of a thousand
    /// transactions). Printed, not asserted: `cargo test --release -p
    /// psibase how_fast_this_build_hashes -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn how_fast_this_build_hashes() {
        const LEN: usize = 302_342;
        let bytes: Vec<u8> = (0..LEN).map(|i| (i * 31 + i / 7) as u8).collect();
        let us = (0..200)
            .map(|_| {
                let started = std::time::Instant::now();
                std::hint::black_box(super::sha256(std::hint::black_box(&bytes)));
                started.elapsed().as_secs_f64() * 1e6
            })
            .fold(f64::MAX, f64::min);
        println!(
            "psibase::sha256, {LEN} bytes: {us:.0} us, {:.0} MB/s",
            LEN as f64 / us
        );
    }
}
