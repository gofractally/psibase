//! `psinode-rs-truncate-block-log [--start BLOCK] [--dry-run] DATABASE`:
//! removes the old blocks from the block log of a stopped node. See
//! `psinode::truncate_block_log`; the C++ tools have no such command.
//!
//! Exit status 0 when the log was truncated or there was nothing to
//! truncate; 1 and the reason when it is refused or fails (the reason says
//! whether anything was changed); 2 for a wrong command line.
//!
//! Installed beside the node (component ServerBin of the build). Nothing
//! starts it, and the node's help does not name it: an operator runs it by
//! name, on a node that is stopped.

use psinode::truncate_block_log::{truncate_block_log_dir, Options};
use std::path::PathBuf;

const USAGE: &str = "Usage: psinode-rs-truncate-block-log [--start BLOCK] [--dry-run] DATABASE

Removes the blocks below BLOCK from the block log of a stopped node. The
blocks that prove the changes of producers stay as headers. BLOCK may be at
most the block of the newest snapshot signed by the producers (peers that are
behind the node are sent that snapshot) and at most the last irreversible
block; the lower of the two is the default.

Options:
  --start BLOCK   The first block to keep
  --dry-run       Say what would be removed and change nothing
  -h, --help      Prints a help message
";

fn usage() -> ! {
    eprint!("{USAGE}");
    std::process::exit(2)
}

fn main() {
    let mut positional: Vec<String> = Vec::new();
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dry-run" => options.dry_run = true,
            "--start" => match args.next().and_then(|v| v.parse().ok()) {
                Some(start) => options.start = Some(start),
                None => usage(),
            },
            "-h" | "--help" => usage(),
            other => match other.strip_prefix("--start=") {
                Some(value) => match value.parse() {
                    Ok(start) => options.start = Some(start),
                    Err(_) => usage(),
                },
                None if other.starts_with('-') => usage(),
                None => positional.push(arg),
            },
        }
    }
    if positional.len() != 1 {
        usage();
    }
    // For the test of a kill in the middle only: `row`, `state:N` or `head`.
    if let Ok(point) = std::env::var("PSINODE_RS_TRUNCATE_ABORT_AFTER") {
        use psinode::truncate_block_log::AbortAfter;
        options.abort_after = match point.split_once(':') {
            None if point == "row" => Some(AbortAfter::Row),
            None if point == "head" => Some(AbortAfter::HeadState),
            Some(("state", n)) => n.parse().ok().map(AbortAfter::States),
            _ => None,
        };
        if options.abort_after.is_none() {
            eprintln!("PSINODE_RS_TRUNCATE_ABORT_AFTER: row, state:N or head");
            std::process::exit(2);
        }
    }
    match truncate_block_log_dir(&PathBuf::from(&positional[0]), options) {
        Ok(truncated) => eprintln!("{}", truncated.summary()),
        Err(refused) => {
            eprintln!("{refused}");
            std::process::exit(1);
        }
    }
}
