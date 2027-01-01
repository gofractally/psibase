//! The storage-full stop (gap 12; `SNAPSHOT-AND-BLOCKLOG.md`, "Storage
//! full"), on a store of this test's own with a small `database-max-size`:
//! the write that has no room is refused and the node's watch sees it; the
//! numbers it is told are the engine's; the store is closed and opens again
//! with everything that was stored; the engine's verification passes; with
//! the limit raised the writes go on; with the same limit the next write
//! that needs room is refused again and still nothing is lost.
//!
//! The node as a process (the two critical lines, exit status 1, the
//! restart) is the live phase `storage-full` of `live/sync_live.py`.

use psibase::{BlockInfo, Checksum256, DbId, StatusRow};
use psinode::storage_full::{message, Watch};
use psinode_native::db::{Database, SharedDatabase};
use psinode_storage::{DatabaseConfig, FullInfo, OpenMode};
use std::path::Path;
use std::sync::{Arc, Mutex};

const LIMIT: u64 = 256 << 20;
const VALUE: usize = 1 << 20;

fn config(max_bytes: u64) -> DatabaseConfig {
    let mut config = DatabaseConfig::with_sizes(1 << 27);
    config.max_bytes = max_bytes;
    config.min_free_bytes = 0;
    config
}

fn block_id(num: u32) -> Checksum256 {
    let mut id = [0x5a; 32];
    id[..4].copy_from_slice(&num.to_be_bytes());
    id.into()
}

/// One "block": a row of a mebibyte and the status row, stored as the
/// state of block `num` and made the head.
fn write_block(shared: &SharedDatabase, num: u32) -> Result<(), psinode_native::Error> {
    let writer = shared.create_writer();
    let database = Database::new(shared.clone(), shared.get_head());
    let session = database.start_write(writer.clone())?;
    database.kv_put_raw(DbId::Service, &num.to_be_bytes(), &vec![num as u8; VALUE])?;
    let mut head = BlockInfo::default();
    head.header.blockNum = num;
    head.blockId = block_id(num);
    let status = StatusRow {
        debug: None,
        chainId: block_id(1),
        current: head.header.clone(),
        head: Some(head),
        consensus: psibase::JointConsensus::default(),
    };
    database.kv_put(StatusRow::DB, &psibase::status_key(), &status)?;
    let revision = session.write_revision(&block_id(num))?;
    shared.set_head(&writer, revision)?;
    Ok(())
}

/// The blocks whose row is in the head state, in order.
fn stored(dir: &Path) -> Vec<u32> {
    let shared = SharedDatabase::open(dir, &config(0), OpenMode::ReadOnly).unwrap();
    let database = Database::new(shared.clone(), shared.get_head());
    let _session = database.start_read().unwrap();
    let mut blocks = Vec::new();
    let mut key = Vec::new();
    while let Some(row) = database
        .kv_greater_equal_raw(DbId::Service, &key, 0)
        .unwrap()
    {
        let num = u32::from_be_bytes(row.key[..].try_into().unwrap());
        assert!(
            row.value == vec![num as u8; VALUE],
            "the row of block {num} is whole"
        );
        blocks.push(num);
        key = row.key;
        key.push(0);
    }
    let status: StatusRow = database
        .kv_get(StatusRow::DB, &psibase::status_key())
        .unwrap()
        .unwrap();
    assert_eq!(
        status.head.unwrap().header.blockNum,
        *blocks.last().unwrap(),
        "the head is the last block stored"
    );
    blocks
}

/// Writes blocks from `from` until one is refused (or `limit` are
/// written). The first block that was not stored.
fn fill(shared: &SharedDatabase, from: u32, limit: u32) -> (u32, Option<psinode_native::Error>) {
    for num in from..from + limit {
        if let Err(e) = write_block(shared, num) {
            return (num, Some(e));
        }
    }
    (from + limit, None)
}

#[test]
fn a_full_store_refuses_the_write_stops_the_node_and_loses_nothing() {
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();

    // ---- the store fills ----
    let told: Arc<Mutex<Vec<FullInfo>>> = Arc::default();
    let refused_at;
    {
        let shared = SharedDatabase::open(dir, &config(LIMIT), OpenMode::CreateNew).unwrap();
        let sink = told.clone();
        shared.on_storage_full(move |info| sink.lock().unwrap().push(info.clone()));
        let (next, error) = fill(&shared, 1, 4096);
        let error = error.expect("a store bounded at 256 MiB took 4 GiB");
        refused_at = next;
        assert!(refused_at > 16, "the store took only {refused_at} MiB");
        let told = told.lock().unwrap();
        assert!(!told.is_empty(), "the node was not told: {error}");
        let info = &told[0];
        // The numbers are the engine's.
        assert!(!info.disk_bound, "{info:?}");
        assert_eq!(info.limit_bytes, LIMIT, "{info:?}");
        assert!(info.size_bytes > 0 && info.size_bytes <= LIMIT, "{info:?}");
        assert_eq!(info.min_free_bytes, 0, "{info:?}");
        let line = message(info);
        assert_eq!(
            line,
            format!(
                "The database has reached database-max-size: {} MiB of 256 MiB. Stopping.",
                info.size_bytes >> 20
            )
        );
        eprintln!("block {refused_at} refused: {line} ({})", info.what);
        // The head is still the last block that was stored whole, and
        // reads go on.
        let database = Database::new(shared.clone(), shared.get_head());
        let _session = database.start_read().unwrap();
        assert!(database
            .kv_get_raw(DbId::Service, &(refused_at - 1).to_be_bytes())
            .unwrap()
            .is_some());
        assert!(database
            .kv_get_raw(DbId::Service, &refused_at.to_be_bytes())
            .unwrap()
            .is_none());
    }

    // ---- it was closed cleanly, and holds what it held ----
    assert!(!psinode_storage::needs_recovery(&dir.join("state")));
    assert_eq!(stored(dir), (1..refused_at).collect::<Vec<_>>());
    let verified = psinode::verify_store::verify_store(dir).unwrap();
    assert_eq!(verified.head, refused_at - 1);
    eprintln!("after the refusal: {}", verified.summary());

    // ---- the same limit: it opens as it is, and stops again ----
    {
        let shared = SharedDatabase::open(dir, &config(LIMIT), OpenMode::Resize).unwrap();
        let watch = Watch::install(&shared);
        assert!(!watch.seen(), "opening a full store is not a refused write");
        let (next, error) = fill(&shared, refused_at, 4096);
        assert!(error.is_some());
        assert!(watch.seen(), "the watch saw the refusal");
        // (the compactor may have made room for a few more)
        assert!(next >= refused_at);
        // The end of a run that saw a refusal: status 1, whatever it
        // returned.
        assert_eq!(watch.finish(&shared, Ok(0)), Ok(1));
        assert_eq!(
            watch.finish(&shared, Err("the refused write".to_string())),
            Ok(1)
        );
        // and the store no longer reports to this watch
        let refused_again = next;
        drop(shared);
        assert_eq!(stored(dir), (1..refused_again).collect::<Vec<_>>());
    }
    let before_raise = stored(dir);

    // ---- the limit raised: the node goes on ----
    {
        let shared = SharedDatabase::open(dir, &config(LIMIT * 2), OpenMode::Resize).unwrap();
        let watch = Watch::install(&shared);
        let from = *before_raise.last().unwrap() + 1;
        let (next, error) = fill(&shared, from, 32);
        assert!(error.is_none(), "with the limit raised: {}", error.unwrap());
        assert_eq!(next, from + 32);
        assert!(!watch.seen());
        // A run that saw none ends as it ended.
        assert_eq!(watch.finish(&shared, Ok(0)), Ok(0));
        assert_eq!(
            watch.finish(&shared, Err("x".to_string())),
            Err("x".to_string())
        );
    }
    let after = stored(dir);
    assert_eq!(
        after,
        (1..=*before_raise.last().unwrap() + 32).collect::<Vec<_>>()
    );
    let verified = psinode::verify_store::verify_store(dir).unwrap();
    assert_eq!(verified.head, *after.last().unwrap());
    eprintln!("after the limit was raised: {}", verified.summary());
}
