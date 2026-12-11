//! `snapshot-file`: reads the snapshot files `psibase create-snapshot`
//! writes.
//!
//! * `check FILE`: parses every row and requires that writing the rows back
//!   gives the same bytes.
//! * `info FILE`: rows and bytes per database, the block range, the footer.
//! * `reduce IN OUT [--max-row BYTES]`: writes a small file for the
//!   repository: no `service` rows, and no row whose value is larger than
//!   `--max-row` (default 65536). What is left is still a snapshot file, but
//!   its state checksum no longer describes it; name it `*.reduced.snapshot.gz`.
//! * `blocks-as-pssz IN OUT`: for a dump of a node's databases (the
//!   `state-dump` program writes a row as the node stored it): every row of
//!   the block log becomes the PSSZ of its block, as the Rust node's
//!   `--dump-state` writes it, so that two dumps can be compared.

use anyhow::{bail, Result};
use psibase::snapshot::SNAPSHOT_FOOTER_ID;
use psibase::DbId;
use psinode_difftest::snapshot_file::{maybe_gunzip, SnapshotFile};
use std::collections::BTreeMap;
use std::path::Path;

fn usage() -> ! {
    eprintln!(
        "usage: snapshot-file check FILE\n       snapshot-file info FILE\n       snapshot-file reduce IN OUT [--max-row BYTES]\n       snapshot-file blocks-as-pssz IN OUT"
    );
    std::process::exit(2)
}

fn db_name(db: u32) -> String {
    match db {
        SNAPSHOT_FOOTER_ID => "footer".to_string(),
        _ => match DbId::from_u32(db) {
            Some(id) => format!("{:?}", id),
            None => format!("db {}", db),
        },
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("check") if args.len() == 2 => {
            let raw = maybe_gunzip(std::fs::read(&args[1])?)?;
            let file = SnapshotFile::parse(&raw)?;
            if file.to_bytes() != raw {
                bail!("{}: writing the rows back does not give the file", args[1]);
            }
            println!("{}: {} rows, {} bytes, identical", args[1], file.rows.len(), raw.len());
        }
        Some("info") if args.len() == 2 => {
            let file = SnapshotFile::read(Path::new(&args[1]))?;
            let mut per_db: BTreeMap<u32, (usize, usize)> = BTreeMap::new();
            for row in &file.rows {
                let entry = per_db.entry(row.db).or_default();
                entry.0 += 1;
                entry.1 += row.key.len() + row.value.len();
            }
            for (db, (rows, bytes)) in per_db {
                println!("{:>18}: {:>7} rows {:>11} bytes", db_name(db), rows, bytes);
            }
            let blocks: Vec<u32> = file
                .db(DbId::BlockLog)
                .filter(|r| r.key.len() == 4)
                .map(|r| u32::from_be_bytes(r.key[..].try_into().unwrap()))
                .collect();
            if let (Some(first), Some(last)) = (blocks.first(), blocks.last()) {
                println!("blocks {}..={} ({} rows)", first, last, blocks.len());
            }
            let footer = file.footer()?;
            if let Some(hash) = &footer.hash {
                println!("serviceRoot {}", psio::to_hex(hash.serviceRoot));
                println!("nativeRoot  {}", psio::to_hex(hash.nativeRoot));
            }
            for signature in &footer.signatures {
                println!(
                    "signed by {} ({} {} bytes, signature {} bytes)",
                    signature.account,
                    signature.claim.service,
                    signature.claim.rawData.len(),
                    signature.rawData.len()
                );
            }
        }
        Some("reduce") if args.len() >= 3 => {
            let mut max_row = 65536usize;
            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "--max-row" if i + 1 < args.len() => {
                        max_row = args[i + 1].parse()?;
                        i += 2;
                    }
                    _ => usage(),
                }
            }
            let mut file = SnapshotFile::read(Path::new(&args[1]))?;
            let before = file.rows.len();
            file.rows
                .retain(|r| r.db != DbId::Service as u32 && r.value.len() <= max_row);
            file.write(Path::new(&args[2]), args[2].ends_with(".gz"))?;
            println!(
                "{}: kept {} of {} rows, {} bytes",
                args[2],
                file.rows.len(),
                before,
                std::fs::metadata(&args[2])?.len()
            );
        }
        Some("blocks-as-pssz") if args.len() == 3 => {
            let mut file = SnapshotFile::read(Path::new(&args[1]))?;
            let rows = file.blocks_as_pssz()?;
            file.write(Path::new(&args[2]), false)?;
            println!("{}: {} rows of the block log written as their blocks", args[2], rows);
        }
        _ => usage(),
    }
    Ok(())
}
