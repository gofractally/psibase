//! `psinoder-delta-sync DATABASE ADDRESS`: brings a database to one
//! block below the head of the node at `ADDRESS` (`host:port` of its HTTP
//! listener, or the path of its unix socket) by taking every block's state delta from the node's stream and applying it. No
//! service runs. See `psinode::delta_sync`.
//!
//! Exit status 0 and a summary on success; 1 and the reason otherwise (the
//! database then holds the deltas applied so far, each whole, and the
//! command can be run again); 2 for a wrong command line.

use std::path::PathBuf;

const USAGE: &str =
    "Usage: psinoder-delta-sync [--host NAME] [--trusted-head BLOCK-ID] [--batch DELTAS] [--fetch-each] [--block-deltas] DATABASE ADDRESS";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn main() {
    let mut positional: Vec<String> = Vec::new();
    let mut host: Option<String> = None;
    let mut trusted: Option<psibase::Checksum256> = None;
    let mut batch = psinode::delta_sync::Batch::default();
    // For measuring against the stream: one request for each header and
    // each delta (`/native/admin/rs/state-delta/`).
    let mut fetch_each = false;
    // Every block's delta from the first block, even where the node has
    // a delta set: what joining was before there were sets.
    let mut block_deltas = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--host" => host = Some(args.next().unwrap_or_else(|| usage())),
            "--trusted-head" => {
                let text = args.next().unwrap_or_else(|| usage());
                let bytes = psio::hex::from_hex(&text)
                    .ok()
                    .and_then(|b| <[u8; 32]>::try_from(b).ok());
                trusted = Some(bytes.unwrap_or_else(|| usage()).into());
            }
            "--batch" => {
                batch.deltas = args
                    .next()
                    .and_then(|n| n.parse().ok())
                    .filter(|n| *n > 0)
                    .unwrap_or_else(|| usage());
            }
            "--fetch-each" => fetch_each = true,
            "--block-deltas" => block_deltas = true,
            "-h" | "--help" => usage(),
            _ => positional.push(arg),
        }
    }
    let [database, address] = &positional[..] else {
        usage()
    };
    // (the admin targets are x-admin's)
    let host = host.unwrap_or_else(|| "x-admin.psibase.localhost".to_string());
    let mut notes = Vec::new();
    let mut fetch = |rest: &str| {
        psinode::delta_sync::http_get(
            address,
            &host,
            &format!("{}{rest}", psinode::http::STATE_DELTA_TARGET),
        )
    };
    let started = std::time::Instant::now();
    let result = if fetch_each {
        psinode::delta_sync::delta_sync(&PathBuf::from(database), &mut fetch, trusted, &mut notes)
    } else {
        psinode::delta_sync::delta_sync_stream(
            &PathBuf::from(database),
            address,
            &host,
            !block_deltas,
            trusted,
            batch,
            &mut notes,
            &mut |head, deltas| {
                eprintln!("at block {head}: {deltas} state deltas applied");
                // (for the test that kills this command part way)
                if let Some(ms) = std::env::var("PSINODE_RS_TEST_DELTA_SYNC_PAUSE_MS")
                    .ok()
                    .and_then(|ms| ms.parse().ok())
                {
                    std::thread::sleep(std::time::Duration::from_millis(ms));
                }
            },
        )
    };
    let took = started.elapsed();
    for note in &notes {
        eprintln!("{note}");
    }
    match result {
        Ok(synced) => {
            if let Some(set) = &synced.set {
                println!(
                    "Delta set at block {} {}: {} deltas, {} bytes ({} put, {} remove, {} part records); checking {:?}, applying {:?}",
                    set.checkpoint,
                    psio::hex::to_hex(&set.id).to_lowercase(),
                    set.deltas,
                    set.bytes,
                    set.records[0],
                    set.records[1],
                    set.records[2],
                    set.checking,
                    set.applying
                );
            }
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
            println!(
                "{}: {:?} in all, {:.0} deltas/s, {:.1} MB/s",
                if fetch_each {
                    "One request each"
                } else {
                    "Stream"
                },
                took,
                synced.deltas as f64 / took.as_secs_f64(),
                synced.delta_bytes as f64 / 1e6 / took.as_secs_f64()
            );
            match synced.head {
                Some((number, id)) => println!(
                    "Head: block {number} {}",
                    psio::hex::to_hex(&id).to_uppercase()
                ),
                None => println!("Head: none"),
            }
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
