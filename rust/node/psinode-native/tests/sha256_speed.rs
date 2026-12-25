//! How fast this build hashes. Printed, not asserted:
//! `cargo test --release -p psinode-native --test sha256_speed -- --ignored --nocapture`.
//!
//! The bytes are those of a block of a thousand transactions (302,342).
//! `psibase::sha256` is what block ids, delta file ids, merkle nodes and
//! the checks of a snapshot use; `BlockHashes` is `trxHash`; sha2 0.11 is
//! the host function `sha256` (`native_functions.rs`).

use std::time::Instant;

fn best_of(rounds: usize, mut f: impl FnMut()) -> f64 {
    (0..rounds)
        .map(|_| {
            let started = Instant::now();
            f();
            started.elapsed().as_secs_f64() * 1e6
        })
        .fold(f64::MAX, f64::min)
}

#[test]
#[ignore]
fn how_fast_this_build_hashes() {
    const LEN: usize = 302_342;
    let bytes: Vec<u8> = (0..LEN).map(|i| (i * 31 + i / 7) as u8).collect();
    let rate = |us: f64, len: usize| len as f64 / us;

    let us = best_of(200, || {
        std::hint::black_box(psibase::sha256(std::hint::black_box(&bytes)));
    });
    println!(
        "psibase::sha256, {LEN} bytes: {us:.0} us, {:.0} MB/s",
        rate(us, LEN)
    );

    let us = best_of(200, || {
        use sha2_11::Digest;
        std::hint::black_box(sha2_11::Sha256::digest(std::hint::black_box(&bytes)));
    });
    println!(
        "sha2 0.11 (the host function sha256), {LEN} bytes: {us:.0} us, {:.0} MB/s",
        rate(us, LEN)
    );

    // trxHash: a thousand transactions of 302 bytes, no subjective data.
    let transactions: Vec<&[u8]> = bytes.chunks(302).collect();
    let before = psibase::sha256(b"the block before");
    let us = best_of(200, || {
        let mut hashes = psibase::BlockHashes::new(before);
        for transaction in &transactions {
            hashes.push_transaction(transaction, &[]);
        }
        std::hint::black_box(hashes.trx_hash());
    });
    println!(
        "BlockHashes (trxHash) over {} transactions: {us:.0} us, {:.0} MB/s",
        transactions.len(),
        rate(us, LEN)
    );

    // A merkle node: 64 bytes, one at a time.
    let nodes = LEN / 64;
    let us = best_of(200, || {
        for node in bytes.chunks_exact(64) {
            std::hint::black_box(psibase::sha256(std::hint::black_box(node)));
        }
    });
    println!(
        "psibase::sha256, {nodes} inputs of 64 bytes: {us:.0} us, {:.0} ns each",
        us * 1000.0 / nodes as f64
    );
}
