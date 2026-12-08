//! `psinode-rs-delta-sync DATABASE ADDRESS`: brings a database to one
//! block below the head of the node at `ADDRESS` (`host:port` of its HTTP
//! listener, or the path of its unix socket) by fetching every block's state delta and applying it. No
//! service runs. See `psinode::delta_sync`.
//!
//! Exit status 0 and a summary on success; 1 and the reason otherwise (the
//! database then holds the deltas applied so far, each whole, and the
//! command can be run again); 2 for a wrong command line.

use std::path::PathBuf;

const USAGE: &str =
    "Usage: psinode-rs-delta-sync [--host NAME] [--trusted-head BLOCK-ID] DATABASE ADDRESS";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn main() {
    let mut positional: Vec<String> = Vec::new();
    let mut host: Option<String> = None;
    let mut trusted: Option<psibase::Checksum256> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--host" => host = Some(args.next().unwrap_or_else(|| usage())),
            "--trusted-head" => {
                let text = args.next().unwrap_or_else(|| usage());
                let bytes = psio::hex::from_hex(&text).ok().and_then(|b| <[u8; 32]>::try_from(b).ok());
                trusted = Some(bytes.unwrap_or_else(|| usage()));
            }
            "-h" | "--help" => usage(),
            _ => positional.push(arg),
        }
    }
    let [database, address] = &positional[..] else { usage() };
    // (the admin targets are x-admin's)
    let host = host.unwrap_or_else(|| "x-admin.psibase.localhost".to_string());
    let mut notes = Vec::new();
    let mut fetch = |rest: &str| {
        psinode::delta_sync::http_get(address, &host, &format!("{}{rest}", psinode::http::STATE_DELTA_TARGET))
    };
    let result = psinode::delta_sync::delta_sync(&PathBuf::from(database), &mut fetch, trusted, &mut notes);
    for note in &notes {
        eprintln!("{note}");
    }
    match result {
        Ok(synced) => {
            println!(
                "Applied {} state deltas, {} bytes ({} put, {} remove, {} part records); fetching {:?}, applying {:?}",
                synced.deltas,
                synced.delta_bytes,
                synced.records[0],
                synced.records[1],
                synced.records[2],
                synced.fetching,
                synced.applying
            );
            match synced.head {
                Some((number, id)) => println!("Head: block {number} {}", psio::hex::to_hex(&id).to_uppercase()),
                None => println!("Head: none"),
            }
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
