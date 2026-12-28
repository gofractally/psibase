//! `psinode-rs-load-snapshot DATABASE SNAPSHOT-FILE`: the native equivalent
//! of `psibase load-snapshot` (a wasm program that the C++ `psitest` runs;
//! `psitest` is not ported). See `psinode::load_snapshot`.
//!
//! Exit status 0 and the C++ program's three lines on success, after a
//! line of this program's own on what it took of the write-only database
//! (the bytes of the file store's replicated chunks); 1 and the reason
//! when the file is refused (the database is then as it was); 2 for a
//! wrong command line.

use std::path::PathBuf;

const USAGE: &str = "Usage: psinode-rs-load-snapshot [--artifacts DIR|none] DATABASE SNAPSHOT-FILE";

fn main() {
    let mut positional: Vec<String> = Vec::new();
    let mut artifacts: Option<Option<PathBuf>> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--artifacts" => match args.next() {
                Some(value) if value == "none" => artifacts = Some(None),
                Some(value) => artifacts = Some(Some(PathBuf::from(value))),
                None => {
                    eprintln!("{USAGE}");
                    std::process::exit(2);
                }
            },
            "-h" | "--help" => {
                eprintln!("{USAGE}");
                std::process::exit(2);
            }
            _ => positional.push(arg),
        }
    }
    if positional.len() != 2 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let database = PathBuf::from(&positional[0]);
    let artifacts = artifacts.unwrap_or_else(|| Some(database.join("native-aot-rs")));
    let mut notes = Vec::new();
    let result = psinode::load_snapshot::load_snapshot_file(
        &database,
        &positional[1],
        artifacts.as_deref(),
        &mut notes,
    );
    for note in &notes {
        eprintln!("{note}");
    }
    match result {
        Ok(loaded) => {
            eprintln!("{}", loaded.write_only_line());
            eprintln!("{}", loaded.summary());
        }
        Err(refused) => {
            // (The C++ program ends without another line when the reason
            // is a signature it has already reported.)
            if refused.0 != "Signature verification failed" {
                eprintln!("{refused}");
            }
            std::process::exit(1);
        }
    }
}
