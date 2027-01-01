//! `psinode-replay`: see the library's documentation and `--help`.

use psinode_replay::{replay, Chain, Options};
use std::path::PathBuf;

const HELP: &str = "\
psinode-replay [options] FILE...

Executes the blocks of a chain produced by the C++ psinodec, from an empty
store, and compares block ids, signed state checksums, state rows and traces
with what the C++ node left.

FILE: *.snapshot (made with `psibase create-snapshot --blocks`): blocks, the
      state at the checkpoint, the signed checksum;
      *.p2pcap (a recording of p2p-tap or ws-relay): blocks and the signed
      state checksum of nearly every block;
      *.statedump (state-dump under the C++ psitestc): databases of a stopped
      node at its head. All dumps given must be of one node.
      Each may be gzip (.gz).

Options:
  --database DIR      where the store is made (default: a new directory under
                      $TMPDIR, removed afterwards)
  --keep              do not remove the store
  --until N           stop after block N
  --artifacts DIR     keep compiled services here between runs
  --traces-out FILE   write the trace of every transaction, one JSON per line
  --expect-traces F   compare with traces recorded from the C++ node
  --quiet             no line per block
Exit status: 0 equal everywhere, 1 a difference (reported with the block and
the first differing key), 2 a usage or input error.
";

fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    let mut files = Vec::new();
    let mut database: Option<PathBuf> = None;
    let mut keep = false;
    let mut until = None;
    let mut artifacts = None;
    let mut traces_out: Option<PathBuf> = None;
    let mut expect_traces: Option<PathBuf> = None;
    let mut quiet = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = |name: &str| {
            args.next().unwrap_or_else(|| {
                eprintln!("{name} needs a value");
                std::process::exit(2)
            })
        };
        match arg.as_str() {
            "--help" | "-h" => {
                print!("{HELP}");
                return 0;
            }
            "--database" => database = Some(value("--database").into()),
            "--keep" => keep = true,
            "--until" => match value("--until").parse() {
                Ok(n) => until = Some(n),
                Err(_) => {
                    eprintln!("--until needs a block number");
                    return 2;
                }
            },
            "--artifacts" => artifacts = Some(value("--artifacts").into()),
            "--traces-out" => traces_out = Some(value("--traces-out").into()),
            "--expect-traces" => expect_traces = Some(value("--expect-traces").into()),
            "--quiet" => quiet = true,
            other if other.starts_with("--") => {
                eprintln!("unknown option {other}\n{HELP}");
                return 2;
            }
            _ => files.push(PathBuf::from(arg)),
        }
    }
    if files.is_empty() {
        eprint!("{HELP}");
        return 2;
    }
    let mut chain = Chain::default();
    if let Err(e) = chain.add_files(&files) {
        eprintln!("{e}");
        return 2;
    }
    for note in &chain.notes {
        println!("{note}");
    }
    let (first, last) = match (chain.blocks.keys().next(), chain.blocks.keys().last()) {
        (Some(first), Some(last)) => (*first, *last),
        _ => {
            eprintln!("no blocks in the files given");
            return 2;
        }
    };
    println!(
        "blocks {first}..={last} ({}), {} signed state checksums, {} states to compare",
        chain.blocks.len(),
        chain.checksums.len(),
        chain.expected.len()
    );
    if first != 2 {
        eprintln!("the first block is {first}; a replay starts at the genesis block, 2");
        return 2;
    }

    let scratch = database.is_none();
    let database = database.unwrap_or_else(|| {
        std::env::temp_dir().join(format!("psinoder-exec-replay-{}", std::process::id()))
    });
    let recorded = match &expect_traces {
        Some(path) => match psinode_replay::traces::read_recorded(path) {
            Ok(recorded) => recorded,
            Err(e) => {
                eprintln!("{e}");
                return 2;
            }
        },
        None => Vec::new(),
    };
    let options = Options {
        database: database.clone(),
        until,
        artifacts,
        keep_traces: traces_out.is_some(),
        keep_events: false,
        progress: !quiet,
        recorded,
    };
    let result = replay(&chain, &options);
    if scratch && !keep {
        let _ = std::fs::remove_dir_all(&database);
    }
    let report = match result {
        Ok(report) => report,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    println!(
        "replayed {} blocks (to block {}), {} transactions, {} proofs verified; block signatures: {} verified, {} blocks unsigned",
        report.blocks_replayed,
        report.last_block,
        report.transactions,
        report.proofs_verified,
        report.block_signatures_verified,
        report.block_signatures_unsigned
    );
    println!(
        "state checksums equal: {}; states compared row for row: {}, {} rows {:?}",
        report.checksums_equal,
        report.states_compared,
        report.rows_compared,
        report.rows_by_database
    );
    for tolerated in &report.tolerated {
        println!("differs, not consensus: {tolerated}");
    }
    if let Some(path) = &traces_out {
        let mut out = String::new();
        for t in &report.traces {
            out.push_str(
                &serde_json::json!({
                    "block": t.block,
                    "index": t.index,
                    "id": psinode_replay::hex(&t.id[..]),
                    "trace": psinode_replay::traces::to_json(&t.trace),
                })
                .to_string(),
            );
            out.push('\n');
        }
        if let Err(e) = std::fs::write(path, out) {
            eprintln!("{}: {e}", path.display());
            return 2;
        }
    }
    let mut status = 0;
    if expect_traces.is_some() {
        let t = &report.trace_report;
        println!(
            "traces: {} recorded transactions; in blocks: {} of {} equal; not applied, answered with a trace: {} of {} equal; refused with a text: {} of {} equal; {} action traces compared in full, {} run-mode calls by return value",
            t.recorded,
            t.applied_equal,
            t.applied,
            t.failed_equal,
            t.failed,
            t.refused_equal,
            t.refused,
            t.actions_compared,
            t.subjective_calls
        );
        if t.later_head != 0 {
            println!(
                "  {} of the equal ones ran on a head later than the one the transaction was pushed at",
                t.later_head
            );
        }
        for skipped in &t.skipped {
            println!("trace not compared: {skipped}");
        }
        for difference in &t.differences {
            println!("TRACE DIFFERS: {difference}");
            status = 1;
        }
    }
    match &report.divergence {
        Some(divergence) => {
            println!("FIRST DIFFERENCE: {divergence}");
            1
        }
        None => {
            println!("no difference in block ids, state checksums or state rows");
            status
        }
    }
}
