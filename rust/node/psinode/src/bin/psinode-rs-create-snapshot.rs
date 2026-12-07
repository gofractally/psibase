//! `psinode-rs-create-snapshot [-b] [-z] DATABASE SNAPSHOT-FILE`: the native
//! equivalent of `psibase create-snapshot` (a wasm program that the C++
//! `psitest` runs). See `psinode::create_snapshot`.
//!
//! Exit status 0 when the file is written; 1 and the C++ program's reason
//! when it is not (the file is then not there, or as it was); 2 for a wrong
//! command line, for `--help`, and for `-s` (not ported: it reads a private
//! key from a file).
//!
//! The C++ program prints nothing on success. This one prints one line on
//! standard error, and a warning when the snapshot it wrote has fewer
//! signatures than `load-snapshot` asks for.

use psinode::create_snapshot::{create_snapshot_file, Options, SIGN_REFUSED};
use std::path::PathBuf;

const USAGE_BRIEF: &str = "Usage: psinode-rs-create-snapshot [-b] [-z] DATABASE SNAPSHOT-FILE";

const USAGE_FULL: &str = "
Writes a snapshot of the chain to a file. The snapshot will hold the the most
recent state that is signed by the block producers.

Options:
  -b, --blocks          Include the block log
  -z, --gzip            Compress the snapshot with gzip
  -h, --help            Prints a help message
";

fn usage() -> ! {
    eprintln!("{USAGE_BRIEF}");
    std::process::exit(2)
}

fn main() {
    let mut positional: Vec<String> = Vec::new();
    let mut options = Options::default();
    let mut help = false;
    let mut sign = false;
    let mut args = std::env::args().skip(1);
    let mut only_positional = false;
    while let Some(arg) = args.next() {
        if only_positional || arg == "-" || !arg.starts_with('-') {
            positional.push(arg);
            continue;
        }
        match arg.as_str() {
            "--" => only_positional = true,
            "--blocks" => options.blocks = true,
            "--gzip" => options.gzip = true,
            "--help" => help = true,
            "--sign" => {
                sign = true;
                args.next();
            }
            long if long.starts_with("--sign=") => sign = true,
            long if long.starts_with("--") => usage(),
            // Short options may be joined (`-bz`); `-s` takes the rest of
            // the argument or the next one.
            short => {
                let mut flags = short[1..].chars();
                while let Some(flag) = flags.next() {
                    match flag {
                        'b' => options.blocks = true,
                        'z' => options.gzip = true,
                        'h' => help = true,
                        's' => {
                            sign = true;
                            if flags.as_str().is_empty() {
                                args.next();
                            }
                            break;
                        }
                        _ => usage(),
                    }
                }
            }
        }
    }
    if help {
        eprint!("{USAGE_BRIEF}\n{USAGE_FULL}");
        std::process::exit(2);
    }
    if sign {
        eprintln!("{SIGN_REFUSED}");
        std::process::exit(2);
    }
    if positional.len() != 2 {
        usage();
    }
    let database = PathBuf::from(&positional[0]);
    match create_snapshot_file(&database, &positional[1], options) {
        Ok(made) => {
            eprintln!(
                "Snapshot of block {} written: {} bytes{}, {} signatures",
                made.head.header.blockNum,
                made.bytes,
                if options.gzip { " before compression" } else { "" },
                made.signatures
            );
            if made.signatures < made.load_threshold {
                eprintln!(
                    "Warning: the snapshot has {} signatures and load-snapshot asks for {} of this producer set; it may be refused",
                    made.signatures, made.load_threshold
                );
            }
        }
        Err(failed) => {
            eprintln!("{failed}");
            std::process::exit(1);
        }
    }
}
