//! Benchmark (branch `claude/bench-block-finalize`): the native cost of the
//! block signature. Signs and verifies what a producer signs for a block
//! (`BlockSignatureInfo` of a block id) with a software key of each curve,
//! in native code (`k256` / `p256`), many times, and prints median, min,
//! p90 and max.
//!
//!     cargo run --release --offline --locked -p psinode-prover --example sig_bench [iterations]

use psibase::{BlockSignatureInfo, Checksum256, KeyType};
use psinode_prover::keys::{verify, PrivateKey};
use std::time::Instant;

fn stats(name: &str, mut ns: Vec<u64>) {
    ns.sort_unstable();
    let at = |q: f64| ns[((ns.len() - 1) as f64 * q) as usize] as f64 / 1000.0;
    println!(
        "{name}: n={} median={:.1} us min={:.1} us p90={:.1} us max={:.1} us",
        ns.len(),
        at(0.5),
        at(0.0),
        at(0.9),
        at(1.0)
    );
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(5000);
    for (name, key_type) in [("secp256k1", KeyType::Secp256k1), ("secp256r1", KeyType::Secp256r1)] {
        let key = PrivateKey::generate(key_type);
        let spki = key.public_key_der();
        let mut sign = Vec::with_capacity(n);
        let mut check = Vec::with_capacity(n);
        let mut id = [0u8; 32];
        for i in 0..n {
            id[..8].copy_from_slice(&(i as u64).to_be_bytes());
            let data = BlockSignatureInfo::new(&Checksum256::from(id)).data;
            let t = Instant::now();
            let signature = key.sign(&data);
            sign.push(t.elapsed().as_nanos() as u64);
            let t = Instant::now();
            verify(&spki, &data, &signature).expect("verifies");
            check.push(t.elapsed().as_nanos() as u64);
        }
        stats(&format!("{name} sign (sha256 + ECDSA, low-s)"), sign);
        stats(&format!("{name} verify native (sha256 + ECDSA)"), check);
    }
}
