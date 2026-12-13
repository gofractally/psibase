//! `psinode-rs-delta-merge`: the delta sets of a chain, from a directory
//! of its block deltas alone (doc/consensus/state-deltas.md, sections 10
//! to 12). For comparing two nodes on the same files: the lines it
//! prints are a function of the files and the three parameters.
//!
//!   psinode-rs-delta-merge DIR [--fan-out F] [--lowest-level L] [--rate R]
//!       [--out DIR] [--report]
//!
//! `DIR` holds one file for each block's delta, from block 2 on with no
//! block missing; a file is a block delta if its name ends in `.delta`,
//! and its block is read from its bytes. For each checkpoint the files
//! reach, in order, one line on standard output:
//!
//!   checkpoint <block> set <set id> : <first>-<last> <delta id> <size> ...
//!
//! with the block and the sizes in decimal, the ids in lower-case hex,
//! `<first>-<last>` the entry's name in the set (`%08x-%08x`), the
//! entries in the order of their ranges. The merged deltas are written
//! to `--out` (default: a directory of this process under the system's
//! temporary directory) as `<delta id>.delta`, and the directory block
//! of each set as `<block, 8 hex digits>.set`. Nothing in `DIR` is
//! written.
//!
//! `--report` (standard error): where the time went, and the size of
//! each level-L delta beside the sum of its block deltas.
//!
//! Defaults: 16, 2 and 100,000,000 (the rate is provisional).
//!
//!   psinode-rs-delta-merge --check DELTAS
//!
//! `DELTAS` is a node's directory of deltas (`state/state-deltas` in
//! its database). Every file the sets it keeps name is read and held
//! to its name (`state_delta_prune::check`). One line a set,
//!
//!   set <block> <set id> <deltas> <bytes>
//!
//! then `unnamed <n>`: the merged deltas no kept set and not the merge
//! state names (a node that removes replaced files has none for long).
//! Status 1 with the reason if a file is missing or is not what its
//! name says.

use psinode_native::state_delta_merge::range_of;
use psinode_native::state_delta_set::{Merger, Params};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

fn fail(text: impl std::fmt::Display) -> ! {
    eprintln!("{text}");
    std::process::exit(1);
}

fn main() {
    let mut params = Params::default();
    let mut directory: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut report = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut number = |name: &str| -> u64 {
            args.next()
                .and_then(|v| v.parse().ok())
                .unwrap_or_else(|| fail(format!("{name}: a number is missing")))
        };
        match arg.as_str() {
            "--fan-out" => params.fan_out = number("--fan-out") as u32,
            "--lowest-level" => params.lowest_level = number("--lowest-level") as u32,
            "--rate" => params.rate = number("--rate"),
            "--out" => {
                out = Some(PathBuf::from(
                    args.next()
                        .unwrap_or_else(|| fail("--out: a directory is missing")),
                ))
            }
            "--report" => report = true,
            "--check" => {
                let deltas = PathBuf::from(
                    args.next()
                        .unwrap_or_else(|| fail("--check: a directory is missing")),
                );
                let (sets, unnamed) =
                    psinode_native::state_delta_prune::check(&deltas).unwrap_or_else(|e| fail(e));
                for set in sets {
                    println!(
                        "set {} {} {} {}",
                        set.checkpoint,
                        psibase::files_format::hex(&set.id),
                        set.deltas,
                        set.bytes
                    );
                }
                println!("unnamed {}", unnamed.len());
                return;
            }
            other if other.starts_with("--") => fail(format!("{other}: not an option")),
            other => directory = Some(PathBuf::from(other)),
        }
    }
    let Some(directory) = directory else {
        fail("usage: psinode-rs-delta-merge DIR [--fan-out F] [--lowest-level L] [--rate R] [--out DIR] [--report]")
    };
    let out = out.unwrap_or_else(|| {
        std::env::temp_dir().join(format!("psinode-rs-delta-merge-{}", std::process::id()))
    });
    params.check().unwrap_or_else(|e| fail(e));

    // The block deltas, by the block their bytes say.
    let mut blocks: BTreeMap<u32, (PathBuf, u64)> = BTreeMap::new();
    for file in std::fs::read_dir(&directory)
        .unwrap_or_else(|e| fail(format!("{}: {e}", directory.display())))
        .flatten()
    {
        let path = file.path();
        if path.extension().is_none_or(|e| e != "delta") {
            continue;
        }
        use std::io::Read;
        let mut head = [0u8; 13];
        let mut opened =
            std::fs::File::open(&path).unwrap_or_else(|e| fail(format!("{}: {e}", path.display())));
        if opened.read_exact(&mut head).is_err() {
            fail(format!("{}: not a state delta", path.display()));
        }
        let (first, last) =
            range_of(&head).unwrap_or_else(|e| fail(format!("{}: {e}", path.display())));
        if first != last {
            fail(format!("{}: not the delta of one block", path.display()));
        }
        let size = opened.metadata().map(|m| m.len()).unwrap_or(0);
        if blocks.insert(first, (path.clone(), size)).is_some() {
            fail(format!(
                "{}: a second delta of block {first}",
                path.display()
            ));
        }
    }
    let Some(last) = blocks.keys().next_back().copied() else {
        fail("no block delta")
    };
    for number in 2..=last {
        if !blocks.contains_key(&number) {
            fail(format!("no delta of block {number}"));
        }
    }

    let mut merger = Merger::open(params, &out, Some(&out), None).unwrap_or_else(|e| fail(e));
    let started = Instant::now();
    let mut level_rows = Vec::new();
    loop {
        let checkpoint = merger.schedule.next_checkpoint();
        if checkpoint > last as u64 {
            break;
        }
        let checkpoint = checkpoint as u32;
        let mut sum = 0u64;
        let set = merger
            .checkpoint(checkpoint, &mut |number| {
                let (path, size) = &blocks[&number];
                sum += size;
                std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
            })
            .unwrap_or_else(|e| fail(format!("checkpoint {checkpoint}: {e}")));
        println!("{}", set.line());
        let level = set.entries.last().expect("the level-L delta stands");
        level_rows.push((level.first, level.last, sum, level.made.reference.size));
    }
    if report {
        let wall = started.elapsed();
        let times = merger.times;
        let mb = |bytes: u64, time: std::time::Duration| {
            bytes as f64 / 1e6 / time.as_secs_f64().max(1e-9)
        };
        eprintln!(
            "{} merges, {} input bytes, {} output bytes, wall {:.3} s (reading the block deltas' files is in the wall time only)",
            times.merges,
            times.input_bytes,
            times.output_bytes,
            wall.as_secs_f64()
        );
        eprintln!(
            "merge {:.3} s ({:.0} MB/s of input); hash {:.3} s ({:.0} MB/s of output); write {:.3} s ({:.0} MB/s of output); all three {:.0} MB/s of input",
            times.merge.as_secs_f64(),
            mb(times.input_bytes, times.merge),
            times.hash.as_secs_f64(),
            mb(times.output_bytes, times.hash),
            times.write.as_secs_f64(),
            mb(times.output_bytes, times.write),
            mb(times.input_bytes, times.merge + times.hash + times.write),
        );
        eprintln!("level-L delta: first-last, sum of its block deltas, its size, ratio");
        for (first, last, sum, size) in &level_rows {
            eprintln!(
                "{first}-{last} {sum} {size} {:.3}",
                *size as f64 / (*sum).max(1) as f64
            );
        }
    }
}
