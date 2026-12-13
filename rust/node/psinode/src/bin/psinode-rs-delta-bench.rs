//! `psinode-rs-delta-bench`: how long a database with no state takes to
//! reach the head of a chain, by running every block and by applying
//! every block's state delta (doc/consensus/state-deltas.md). A
//! measurement, not a part of the node.
//!
//! The chain is read from the directory of a node that is stopped: its
//! block log and its delta files. Nothing is fetched: what a transfer
//! costs is measured elsewhere (`psinode-rs-delta-sync`).
//!
//!   psinode-rs-delta-bench --source NODE-DIR --work DIR --mode MODE
//!       [--sync none|flush|full] [--artifacts DIR] [--make-deltas]
//!       [--batch N] [--csv FILE] [--ranges A-B,C-D,...] [--without-proofs]
//!
//! | Mode | |
//! |---|---|
//! | `replay` | Every block is run as a received block is (`ForkDb`, one block at a time, its state stored and made the head): the producer's signature, the proofs of the transactions, the transactions, the close. `--make-deltas`: with the state delta service, as a node has it |
//! | `replay --without-proofs`, `replay-run --without-proofs` | The same with every block given without its proofs section to a context that takes the producers' word for the proofs of the transactions (what a node started with `--block-proofs none` does, doc/consensus/block-sections.md): no signature of a transaction is verified; the producer's signature of the block still is. The store is one no producer may run on; here it is thrown away |
//! | `replay-run` | The same blocks given to `ForkDb` as a peer that is behind gets them, in runs (catch-up): the total only |
//! | `set` | The chain's delta sets are made first (not timed; `--fan-out`, `--lowest-level`, `--rate`, as `psinode-rs-delta-merge`). Then, timed: the deltas of the last set, each chunk hashed and each file's id checked against the set, applied in one transaction (`state_deltas::apply_set`); then the block deltas after the checkpoint as in `deltas` |
//! | `deltas` | Every delta applied (`state_deltas::apply_block_deltas`), `--batch` of them to a publication of the store, each checked against the header after it |

use psibase::{BlockInfo, Checksum256, DbId, SignedBlock};
use psinode_native::db::{Database, SharedDatabase};
use psinode_native::fork_db::{ForkDb, BLOCK_PHASES};
use psinode_native::state_deltas::{self, StateDeltas};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, Durability, OpenMode};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn fail(text: impl std::fmt::Display) -> ! {
    eprintln!("{text}");
    std::process::exit(1);
}

struct Row {
    num: u32,
    transactions: usize,
    block_bytes: usize,
    delta_bytes: usize,
    total: Duration,
    parts: Vec<Duration>,
}

fn main() {
    let mut source = None;
    let mut work = None;
    let mut mode = String::new();
    let mut sync = Durability::None;
    let mut artifacts: Option<PathBuf> = None;
    let mut make_deltas = false;
    let mut without_proofs = false;
    let mut batch = 1usize;
    let mut csv: Option<PathBuf> = None;
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    let mut params = psinode_native::state_delta_set::Params::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| fail("a value is missing"));
        match arg.as_str() {
            "--source" => source = Some(PathBuf::from(value())),
            "--work" => work = Some(PathBuf::from(value())),
            "--mode" => mode = value(),
            "--sync" => {
                sync = match value().as_str() {
                    "none" => Durability::None,
                    "flush" => Durability::Flush,
                    "full" => Durability::Full,
                    other => fail(format!("--sync {other}")),
                }
            }
            "--artifacts" => artifacts = Some(PathBuf::from(value())),
            "--make-deltas" => make_deltas = true,
            "--without-proofs" => without_proofs = true,
            "--batch" => batch = value().parse().unwrap_or_else(|_| fail("--batch")),
            "--csv" => csv = Some(PathBuf::from(value())),
            "--fan-out" => params.fan_out = value().parse().unwrap_or_else(|_| fail("--fan-out")),
            "--lowest-level" => {
                params.lowest_level = value().parse().unwrap_or_else(|_| fail("--lowest-level"))
            }
            "--rate" => params.rate = value().parse().unwrap_or_else(|_| fail("--rate")),
            "--ranges" => {
                for range in value().split(',') {
                    let (a, b) = range
                        .split_once('-')
                        .unwrap_or_else(|| fail("--ranges A-B,..."));
                    ranges.push((
                        a.parse().unwrap_or_else(|_| fail("--ranges")),
                        b.parse().unwrap_or_else(|_| fail("--ranges")),
                    ));
                }
            }
            other => fail(format!("{other}: not an option")),
        }
    }
    let (Some(source), Some(work)) = (source, work) else {
        fail("--source and --work are required")
    };

    // The chain: every block of the source's block log, with its proof,
    // and its delta. Read before anything is timed.
    let source_config = DatabaseConfig::with_sizes(32 << 20);
    let source_db = SharedDatabase::open(&source, &source_config, OpenMode::ReadOnly)
        .unwrap_or_else(|e| fail(format!("{}: {e}", source.display())));
    let deltas_dir = state_deltas::directory_of(&source_db.directory());
    let mut chain: Vec<(SignedBlock, Checksum256, Option<Vec<u8>>)> = Vec::new();
    {
        let db = Database::new(source_db.clone(), source_db.get_head());
        let _reading = db.start_read().unwrap_or_else(|e| fail(e));
        let mut num = 2u32;
        while let Some(block) = db.get_block(num).unwrap_or_else(|e| fail(e)) {
            let signature = db
                .kv_get::<Vec<u8>, _>(DbId::BlockProof, &num)
                .unwrap_or_else(|e| fail(e))
                .unwrap_or_default();
            let id = psibase::block_id(&block.header);
            let delta = state_deltas::read_stored(&deltas_dir, &id).unwrap_or_else(|e| fail(e));
            chain.push((
                SignedBlock {
                    block,
                    signature,
                    auxConsensusData: None,
                },
                id,
                delta,
            ));
            num += 1;
        }
    }
    drop(source_db);
    if chain.is_empty() {
        fail("the source has no block");
    }

    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap_or_else(|e| fail(e));
    let mut config = DatabaseConfig::with_sizes(32 << 20);
    config.sync = sync;
    let shared = SharedDatabase::open(&work, &config, OpenMode::Resize).unwrap_or_else(|e| fail(e));
    let cache = artifacts
        .as_ref()
        .map(psizam::engine::ArtifactCache::in_directory);
    let system_context = Rc::new(SystemContext::new(
        shared.clone(),
        WasmCache::new(128, cache).unwrap_or_else(|e| fail(e)),
    ));
    if make_deltas {
        let deltas = StateDeltas::new(
            shared.share(),
            Some(state_deltas::directory_of(&shared.directory())),
        )
        .unwrap_or_else(|e| fail(e));
        *system_context.state_deltas.borrow_mut() = Some(Rc::new(deltas));
    }

    let mut rows: Vec<Row> = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    let started = Instant::now();
    match mode.as_str() {
        "replay" | "replay-run" => {
            if without_proofs {
                system_context.trust_producers_for_transaction_proofs();
                for (block, _, _) in chain.iter_mut() {
                    block.block.proofs = None;
                }
            }
            let mut db = ForkDb::new(system_context.clone()).unwrap_or_else(|e| fail(e));
            db.set_term(u32::MAX - 1);
            let run = mode == "replay-run";
            db.catch_up = run;
            names = vec![
                "signature",
                "start",
                "proofs",
                "transactions",
                "close",
                "of it: revision",
            ];
            let step = if run { 256 } else { 1 };
            for group in chain.chunks(step) {
                let before = BLOCK_PHASES.with(|p| p.get());
                let at = Instant::now();
                for (block, _, _) in group {
                    db.insert_block(block.clone()).unwrap_or_else(|e| fail(e));
                }
                loop {
                    db.async_switch_fork(&mut |_, _| Ok(()))
                        .unwrap_or_else(|e| fail(e));
                    if *db.get_head_state().block_id() == group.last().expect("not empty").1 {
                        break;
                    }
                    if !run {
                        fail(format!(
                            "block {} was not accepted",
                            group[0].0.block.header.blockNum
                        ));
                    }
                }
                let total = at.elapsed();
                let after = BLOCK_PHASES.with(|p| p.get());
                let (block, _, delta) = group.last().expect("not empty");
                rows.push(Row {
                    num: block.block.header.blockNum,
                    transactions: group.iter().map(|g| g.0.block.transactions.len()).sum(),
                    block_bytes: group.iter().map(|g| psio::to_pssz(&g.0).len()).sum(),
                    delta_bytes: if run {
                        0
                    } else {
                        delta.as_ref().map_or(0, Vec::len)
                    },
                    total,
                    parts: after.iter().zip(before).map(|(a, b)| *a - b).collect(),
                });
            }
            drop(db);
        }
        "deltas" | "set" => {
            names = vec![
                "id (hashing)",
                "records",
                "file kept",
                "revision",
                "publication",
            ];
            let writer = shared.create_writer();
            let store = state_deltas::directory_of(&shared.directory());
            // The set of the last checkpoint that has a block after it
            // whose delta a header names: made before the clock starts.
            let mut from = 0usize;
            let mut set_started = started;
            if mode == "set" {
                use psinode_native::state_delta_set::{file_of, made_of, Mapped, Merger};
                let merged = work.with_extension("merged");
                let _ = std::fs::remove_dir_all(&merged);
                let mut merger =
                    Merger::open(params, &merged, None, None).unwrap_or_else(|e| fail(e));
                let first = chain[0].0.block.header.blockNum;
                let last_named = first + chain.len() as u32 - 2;
                while merger.schedule.next_checkpoint() <= last_named as u64 {
                    let checkpoint = merger.schedule.next_checkpoint() as u32;
                    merger
                        .checkpoint(checkpoint, &mut |n| {
                            chain[(n - first) as usize]
                                .2
                                .clone()
                                .ok_or_else(|| format!("no delta of block {n}"))
                        })
                        .unwrap_or_else(|e| fail(e));
                }
                let Some(set) = merger.set() else {
                    fail("the chain does not reach a checkpoint")
                };
                println!("the set at block {}: {}", set.checkpoint, set.line());
                set_started = Instant::now();
                let at = Instant::now();
                let mut maps = Vec::new();
                let mut bytes = 0usize;
                for entry in &set.entries {
                    let map = Mapped::open(&file_of(&merged, &entry.made.reference.id))
                        .unwrap_or_else(|e| fail(e));
                    let chunks: Vec<_> = map
                        .as_ref()
                        .chunks(1 << 20)
                        .map(|c| (psibase::sha256(c), c.len() as u32))
                        .collect();
                    if made_of(&chunks) != entry.made {
                        fail("a delta is not the one the set names");
                    }
                    bytes += map.as_ref().len();
                    maps.push(map);
                }
                let hashing = at.elapsed();
                let slices: Vec<&[u8]> = maps.iter().map(|m| m.as_ref()).collect();
                let joined =
                    state_deltas::apply_set(&system_context, &writer, &slices, set.checkpoint)
                        .unwrap_or_else(|e| fail(e));
                let mut parts = joined.times.to_vec();
                parts[0] = hashing;
                from = (set.checkpoint - first + 1) as usize;
                rows.push(Row {
                    num: set.checkpoint,
                    transactions: chain[..from]
                        .iter()
                        .map(|g| g.0.block.transactions.len())
                        .sum(),
                    block_bytes: 0,
                    delta_bytes: bytes,
                    total: at.elapsed(),
                    parts,
                });
                println!(
                    "the set's {} deltas, {bytes} bytes: {:.3} s",
                    set.entries.len(),
                    at.elapsed().as_secs_f64()
                );
            }
            let chain = &chain[from..];
            // (the last block's delta has no header that names it)
            let steps: Vec<(&[u8], &psibase::BlockHeader, &SignedBlock)> = chain
                .windows(2)
                .map(|pair| {
                    let delta = pair[0].2.as_deref().unwrap_or_else(|| {
                        fail(format!(
                            "no delta of block {}",
                            pair[0].0.block.header.blockNum
                        ))
                    });
                    (delta, &pair[1].0.block.header, &pair[0].0)
                })
                .collect();
            let mut head: Option<BlockInfo> = None;
            for group in steps.chunks(batch) {
                let at = Instant::now();
                let input: Vec<(&[u8], &psibase::BlockHeader)> =
                    group.iter().map(|g| (g.0, g.1)).collect();
                let joined = state_deltas::apply_block_deltas(
                    &system_context,
                    &writer,
                    &input,
                    Some(&store),
                )
                .unwrap_or_else(|e| fail(e));
                let total = at.elapsed();
                let block = group.last().expect("not empty").2;
                rows.push(Row {
                    num: block.block.header.blockNum,
                    transactions: group.iter().map(|g| g.2.block.transactions.len()).sum(),
                    block_bytes: group.iter().map(|g| psio::to_pssz(g.2).len()).sum(),
                    delta_bytes: group.iter().map(|g| g.0.len()).sum(),
                    total,
                    parts: joined.times.to_vec(),
                });
                head = Some(joined.head);
            }
            if let Some(head) = &head {
                state_deltas::finish_join(&system_context, &writer, head)
                    .unwrap_or_else(|e| fail(e));
            }
            if mode == "set" {
                println!(
                    "from the set to the head: {:.3} s",
                    set_started.elapsed().as_secs_f64()
                );
            }
        }
        other => fail(format!("--mode {other}")),
    }
    let wall = started.elapsed();
    // (what is left to do when the store is closed is part of it)
    let delta_totals = system_context
        .state_deltas
        .borrow()
        .as_ref()
        .map(|deltas| deltas.totals());
    let closing = Instant::now();
    drop(system_context);
    drop(shared);
    let closing = closing.elapsed();

    if let Some(path) = &csv {
        let mut out = format!(
            "block,transactions,block_bytes,delta_bytes,total_us,{}\n",
            names.join(",")
        );
        for row in &rows {
            out += &format!(
                "{},{},{},{},{}",
                row.num,
                row.transactions,
                row.block_bytes,
                row.delta_bytes,
                row.total.as_micros()
            );
            for part in &row.parts {
                out += &format!(",{}", part.as_micros());
            }
            out.push('\n');
        }
        std::fs::write(path, out).unwrap_or_else(|e| fail(e));
    }
    let first = chain[0].0.block.header.blockNum;
    let last = rows.last().map_or(first, |r| r.num);
    if ranges.is_empty() {
        ranges.push((first, last));
    }
    println!(
        "mode {mode}{}{} sync {sync:?} batch {batch}; wall {:.3} s, closing the store {:.3} s",
        if make_deltas { " +deltas" } else { "" },
        if without_proofs {
            " without proofs"
        } else {
            ""
        },
        wall.as_secs_f64(),
        closing.as_secs_f64()
    );
    if let Some(totals) = delta_totals {
        println!(
            "state deltas made: {} blocks, {} bytes; the delta thread worked {:.3} s; the executing thread waited for it {:.3} s",
            totals.blocks,
            totals.delta_bytes,
            totals.thread_time.as_secs_f64(),
            totals.waited.as_secs_f64()
        );
    }
    let step = if mode == "replay-run" {
        256
    } else if mode == "deltas" || mode == "set" {
        batch as u32
    } else {
        1
    };
    for (a, b) in ranges {
        let within: Vec<&Row> = rows.iter().filter(|r| r.num >= a && r.num <= b).collect();
        if within.is_empty() {
            continue;
        }
        let blocks = within.len() as u32 * step;
        let seconds: f64 = within.iter().map(|r| r.total.as_secs_f64()).sum();
        let transactions: usize = within.iter().map(|r| r.transactions).sum();
        let block_bytes: usize = within.iter().map(|r| r.block_bytes).sum();
        let delta_bytes: usize = within.iter().map(|r| r.delta_bytes).sum();
        let mut sorted: Vec<f64> = within
            .iter()
            .map(|r| r.total.as_secs_f64() * 1e3 / step as f64)
            .collect();
        sorted.sort_by(f64::total_cmp);
        println!(
            "blocks {a}-{b}: ~{blocks} blocks, {transactions} transactions, {block_bytes} block bytes, {delta_bytes} delta bytes: {seconds:.3} s; {:.0} blocks/s, {:.0} transactions/s, {:.2} MB/s of blocks, {:.2} MB/s of deltas; a block {:.3} ms median, {:.3} ms p99, {:.3} ms worst",
            blocks as f64 / seconds,
            transactions as f64 / seconds,
            block_bytes as f64 / 1e6 / seconds,
            delta_bytes as f64 / 1e6 / seconds,
            sorted[sorted.len() / 2],
            sorted[(sorted.len() * 99 / 100).min(sorted.len() - 1)],
            sorted[sorted.len() - 1],
        );
        for (i, name) in names.iter().enumerate() {
            let part: f64 = within.iter().map(|r| r.parts[i].as_secs_f64()).sum();
            println!("    {name}: {part:.3} s ({:.0}%)", 100.0 * part / seconds);
        }
    }
}
