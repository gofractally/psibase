//! `psinode-rs-truncate-block-log [--start BLOCK] [--dry-run] DATABASE`:
//! removes the old blocks from the block log of a stopped node. See
//! `psinode::truncate_block_log`; the C++ tools have no such command.
//!
//! Exit status 0 when the log was truncated or there was nothing to
//! truncate; 1 and the reason when it is refused (nothing was changed); 2
//! for a wrong command line.

use psinode::truncate_block_log::{truncate_block_log_dir, Options};
use std::path::PathBuf;

const USAGE: &str = "Usage: psinode-rs-truncate-block-log [--start BLOCK] [--dry-run] DATABASE

Removes the blocks below BLOCK from the block log of a stopped node. The
blocks that prove the changes of producers stay as headers. BLOCK may be at
most the block of the newest snapshot signed by the producers, which is the
default: peers that are behind the node are sent that snapshot.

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
    match truncate_block_log_dir(&PathBuf::from(&positional[0]), options) {
        Ok(truncated) => eprintln!("{}", truncated.summary()),
        Err(refused) => {
            eprintln!("{refused}");
            std::process::exit(1);
        }
    }
}
