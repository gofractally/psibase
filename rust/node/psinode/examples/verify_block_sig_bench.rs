//! Benchmark (branch `claude/bench-block-finalize`): what verifying ONE
//! block signature costs a node, end to end, through the verify service in
//! wasm, as `fork_db::validate_block_signature` does it: a read-only block
//! context on the producers' auth revision, a transaction context in verify
//! mode, and the claim's service called at `verifySys`
//! (`VerifyProver::prove`). `ForkDb::verify_head` is that same sequence on
//! the head's auth revision, and it is what is timed here, on the head
//! block's own signature.
//!
//!     verify_block_sig_bench <database dir of a STOPPED node (a copy)> [--artifacts DIR] [-n N]
//!
//! Prints the first call (cold in this process: the module is compiled, or
//! loaded from --artifacts if it is there), then the statistics of the next
//! N (warm: the module is in the process's cache; an instance is still made
//! for every call), and the native check of the same signature.

use psibase::BlockSignatureInfo;
use psinode_native::db::SharedDatabase;
use psinode_native::fork_db::ForkDb;
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

fn stats(name: &str, mut ns: Vec<u64>) {
    ns.sort_unstable();
    let at = |q: f64| ns[((ns.len() - 1) as f64 * q) as usize] as f64 / 1000.0;
    println!(
        "{name}: n={} median={:.1} us min={:.1} us p10={:.1} us p90={:.1} us max={:.1} us",
        ns.len(),
        at(0.5),
        at(0.0),
        at(0.1),
        at(0.9),
        at(1.0)
    );
}

fn main() {
    let mut dir: Option<PathBuf> = None;
    let mut artifacts: Option<PathBuf> = None;
    let mut n = 2000usize;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--artifacts" => artifacts = args.next().map(PathBuf::from),
            "-n" => n = args.next().and_then(|s| s.parse().ok()).expect("-n N"),
            _ => dir = Some(arg.into()),
        }
    }
    let dir = dir.expect("the database directory");
    let config = DatabaseConfig::with_sizes(32 * 1024 * 1024);
    let shared = SharedDatabase::open(&dir, &config, OpenMode::Resize).expect("open");
    let cache = artifacts.as_ref().map(psizam::engine::ArtifactCache::in_directory);
    let wasm_cache = WasmCache::new(128, cache).expect("wasm cache");
    let context = Rc::new(SystemContext::new(shared.clone(), wasm_cache));
    let chain = ForkDb::new(context).expect("fork database");

    let state = chain.get_head_state().clone();
    let id = *state.block_id();
    let block = chain.get(&id).expect("get").expect("the head block");
    let header = &block.block.block.header;
    let signature = block.block.signature.clone();
    let claim = state
        .get_next_producer_claim(header.producer)
        .expect("the producer's claim");
    let data = BlockSignatureInfo::new(&id).data;
    println!(
        "head block {} producer {} claim service {} key {} bytes, signature {} bytes, {} transactions",
        header.blockNum,
        header.producer,
        claim.service,
        claim.rawData.len(),
        signature.len(),
        block.block.block.transactions.len()
    );

    let t = Instant::now();
    chain.verify_head(&data, &claim, &signature).expect("the head's signature verifies");
    let first = t.elapsed();
    println!(
        "first call in this process ({}): {:.3} ms",
        if artifacts.is_some() { "with --artifacts" } else { "no artifact cache: compiled here" },
        first.as_secs_f64() * 1000.0
    );

    let mut warm = Vec::with_capacity(n);
    for _ in 0..n {
        let t = Instant::now();
        chain.verify_head(&data, &claim, &signature).expect("verifies");
        warm.push(t.elapsed().as_nanos() as u64);
    }
    stats("warm, through the verify service (wasm)", warm);

    // A wrong signature must fail: the service is really run.
    let mut bad = signature.clone();
    let last = bad.len() - 1;
    bad[last] ^= 1;
    assert!(chain.verify_head(&data, &claim, &bad).is_err(), "a wrong signature is refused");

    let mut native = Vec::with_capacity(n);
    for _ in 0..n {
        let t = Instant::now();
        psinode_prover::keys::verify(&claim.rawData, &data, &signature).expect("verifies natively");
        native.push(t.elapsed().as_nanos() as u64);
    }
    stats("native (psinode-prover keys::verify, same key and signature)", native);
}
