//! The shared database on several threads (plan T32, phase 1): the node
//! thread writes and publishes, other threads attach and read the head and
//! the node-local databases without a lock.
//!
//! The C++ cases about sections on several threads
//! (`PsitriDatabaseTests.cpp`, `serialized_contract.cpp`) are about its
//! mutexes and its writer's gate, which this port does not have; what is
//! tested here is what replaces them.

mod common;
use common::*;
use psibase::{Checksum256, DbId};
use psinode_native::db::*;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Barrier};

fn config() -> DatabaseConfig {
    DatabaseConfig::with_sizes(1 << 27)
}
fn block_id(number: u32) -> Checksum256 {
    let mut id = [0u8; 32];
    id[..4].copy_from_slice(&number.to_be_bytes());
    id
}
fn number(bytes: Option<Vec<u8>>) -> u64 {
    match bytes {
        Some(bytes) => u64::from_le_bytes(bytes.try_into().expect("8 bytes")),
        None => 0,
    }
}
fn message<T>(result: Result<T>) -> String {
    match result {
        Ok(_) => "<no error>".into(),
        Err(e) => e.to_string(),
    }
}

/// Block `n`: the same number in two chain databases (a reader that saw
/// them differ read two revisions at once), published as the head, and the
/// number in a node-local row.
fn publish(shared: &SharedDatabase, writer: &WriterPtr, n: u64) {
    let db = Database::new(shared.clone(), shared.get_head());
    let session = db.start_write(writer.clone()).unwrap();
    db.kv_put_raw(DbId::Service, b"n", &n.to_le_bytes()).unwrap();
    db.kv_put_raw(DbId::Native, b"n", &n.to_le_bytes()).unwrap();
    // Rows that make the trees different from block to block in more than
    // one place.
    db.kv_put_raw(DbId::Service, &(n % 97).to_be_bytes(), &n.to_le_bytes()).unwrap();
    let revision = session.write_revision(&block_id(n as u32)).unwrap();
    shared.set_head(writer, revision).unwrap();
    shared
        .kv_put_subjective(writer, DbId::Subjective, b"n", &n.to_le_bytes())
        .unwrap();
}

#[test]
fn threads_read_the_head_and_the_node_local_databases_while_the_writer_publishes() {
    const READERS: usize = 6;
    let scratch = Scratch::new("threads");
    let shared = SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    assert!(shared.is_writer());
    let writer = shared.create_writer();
    publish(&shared, &writer, 1);

    let stop = Arc::new(AtomicBool::new(false));
    let start = Arc::new(Barrier::new(READERS + 1));
    let reads = Arc::new(AtomicU64::new(0));
    let handles: Vec<_> = (0..READERS)
        .map(|index| {
            let share = shared.share();
            let (stop, start, reads) = (stop.clone(), start.clone(), reads.clone());
            std::thread::spawn(move || {
                let shared = share.attach().unwrap();
                assert!(!shared.is_writer());
                start.wait();
                let (mut last, mut last_local, mut count) = (0u64, 0u64, 0u64);
                while !stop.load(SeqCst) {
                    // What a query does: the head, a database on it, reads.
                    let db = Database::new(shared.clone(), shared.get_head());
                    let session = db.start_read().unwrap();
                    let service = number(db.kv_get_raw(DbId::Service, b"n").unwrap());
                    let native = number(db.kv_get_raw(DbId::Native, b"n").unwrap());
                    assert_eq!(service, native, "a reader saw two revisions at once");
                    assert!(service >= last, "the head went back: {last} then {service}");
                    assert_eq!(
                        number(db.kv_get_raw(DbId::Service, &(service % 97).to_be_bytes()).unwrap()),
                        service
                    );
                    last = service;
                    // Node-local rows: what was published last, never older
                    // than what this thread saw before.
                    let local = number(db.kv_get_raw(DbId::Subjective, b"n").unwrap());
                    assert!(local >= last_local, "the node-local row went back");
                    last_local = local;
                    session.commit().unwrap();
                    count += 1;
                    if index == 0 && count % 50 == 0 {
                        // A thread that is going to be idle lets go.
                        drop(db);
                        shared.release_published();
                    }
                }
                reads.fetch_add(count, SeqCst);
                let stats = shared.subjective_stats();
                (last, stats.publications)
            })
        })
        .collect();

    start.wait();
    let blocks = 400u64;
    for n in 2..=blocks {
        publish(&shared, &writer, n);
    }
    stop.store(true, SeqCst);
    for handle in handles {
        let (last, publications) = handle.join().expect("a reader failed");
        assert!(last >= 1 && last <= blocks);
        // A reader takes a published value at most once per publication
        // (two values, and the releases of reader 0 on top).
        assert!(publications > 0);
    }
    assert!(reads.load(SeqCst) > 0);
    // The writer reads its own last publication.
    let db = Database::new(shared.clone(), shared.get_head());
    let _session = db.start_read().unwrap();
    assert_eq!(number(db.kv_get_raw(DbId::Service, b"n").unwrap()), blocks);
    assert_eq!(number(db.kv_get_raw(DbId::Subjective, b"n").unwrap()), blocks);
}

#[test]
fn what_a_thread_that_is_not_the_writer_writes_stays_in_the_thread() {
    use psinode_native::db::NEEDS_NODE_THREAD;
    let scratch = Scratch::new("threads-refuse");
    let shared = SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    publish(&shared, &writer, 1);
    let share = shared.share();
    let head_before = shared.head_version();
    std::thread::spawn(move || {
        const REFUSED: &str = "this session only reads: the store is written by the thread that opened it";
        let shared = share.attach().unwrap();
        let session = shared.create_writer();
        assert!(session.is_detached());
        // The head cannot be moved.
        let head = shared.get_head();
        assert_eq!(message(shared.set_head(&session, head.clone())), REFUSED);
        // A node-local row cannot be put: that is the node thread's, and
        // the handle says so.
        assert!(!shared.needs_node());
        assert_eq!(
            message(shared.kv_put_subjective(&session, DbId::Subjective, b"x", b"y")),
            NEEDS_NODE_THREAD
        );
        assert!(shared.needs_node());
        shared.clear_needs_node();

        // The row of one of the thread's own sockets stays in the thread:
        // it reads it, nobody else does.
        let socket_key = psio::to_key(&psibase::socket_key(1 << 20));
        shared
            .kv_put_subjective(&session, DbId::NativeSession, &socket_key, b"row")
            .unwrap();
        assert!(!shared.needs_node());
        assert_eq!(
            shared.kv_get_subjective(&session, DbId::NativeSession, &socket_key).unwrap().as_deref(),
            Some(&b"row"[..])
        );

        let db = Database::new(shared.clone(), head.clone());
        let write = db.start_write(session.clone()).unwrap();
        assert_eq!(db.kv_get_raw(DbId::NativeSession, &socket_key).unwrap().as_deref(), Some(&b"row"[..]));
        // A change of the chain's state is kept aside, as on any thread,
        // and read back through the session; it is dropped with it.
        db.kv_put_raw(DbId::Service, b"x", b"y").unwrap();
        assert_eq!(db.kv_get_raw(DbId::Service, b"x").unwrap().as_deref(), Some(&b"y"[..]));
        assert_eq!(number(db.kv_get_raw(DbId::Service, b"n").unwrap()), 1);
        // Making trees of it is the writer's.
        assert_eq!(message(db.get_modified_revision().map(|_| ())), NEEDS_NODE_THREAD);
        assert!(shared.needs_node());
        shared.clear_needs_node();

        // `temporary` is the context's: written and read here, with the
        // nesting of sections, and never in the store.
        db.kv_put_raw(DbId::Temporary, b"t0", b"0").unwrap();
        db.checkout_subjective().unwrap();
        assert_eq!(number(db.kv_get_raw(DbId::Subjective, b"n").unwrap()), 1);
        db.kv_put_raw(DbId::Temporary, b"t1", b"1").unwrap();
        db.checkout_subjective().unwrap();
        db.kv_put_raw(DbId::Temporary, b"t2", b"2").unwrap();
        db.kv_remove_raw(DbId::Temporary, b"t0").unwrap();
        assert_eq!(db.kv_get_raw(DbId::Temporary, b"t0").unwrap(), None);
        db.abort_subjective().unwrap();
        assert_eq!(db.kv_get_raw(DbId::Temporary, b"t2").unwrap(), None);
        assert_eq!(db.kv_get_raw(DbId::Temporary, b"t0").unwrap().as_deref(), Some(&b"0"[..]));
        assert!(db.commit_subjective().unwrap());
        assert_eq!(db.kv_get_raw(DbId::Temporary, b"t1").unwrap().as_deref(), Some(&b"1"[..]));
        // A section that is abandoned takes its rows with it.
        db.checkout_subjective().unwrap();
        db.kv_put_raw(DbId::Temporary, b"t3", b"3").unwrap();
        db.abort_subjective().unwrap();
        assert_eq!(db.kv_get_raw(DbId::Temporary, b"t3").unwrap(), None);
        assert!(!shared.needs_node());

        // A section that writes a node-local row fails at the write and
        // marks the run; no lock was taken for any of these sections.
        db.checkout_subjective().unwrap();
        assert_eq!(message(db.kv_put_raw(DbId::Subjective, b"x", b"y")), NEEDS_NODE_THREAD);
        assert!(shared.needs_node());
        db.abort_subjective().unwrap();
        assert_eq!(shared.subjective_stats().locked_sections, 0);
        assert_eq!(shared.subjective_stats().published_sections, 0);
        assert_eq!(shared.subjective_stats().direct_writes, 0);
        drop(write);
        shared
            .kv_remove_subjective(&session, DbId::NativeSession, &socket_key)
            .unwrap();
        assert_eq!(shared.kv_get_subjective(&session, DbId::NativeSession, &socket_key).unwrap(), None);
    })
    .join()
    .expect("the thread failed");
    // Nothing of it reached the store or any other thread: no node-local
    // row, no socket row, no change of the chain's state, no publication.
    assert_eq!(
        shared.kv_get_subjective(&writer, DbId::Subjective, b"x").unwrap(),
        None
    );
    let socket_key = psio::to_key(&psibase::socket_key(1 << 20));
    assert_eq!(
        shared.kv_get_subjective(&writer, DbId::NativeSession, &socket_key).unwrap(),
        None
    );
    assert_eq!(shared.head_version(), head_before);
    let db = Database::new(shared.clone(), shared.get_head());
    let _read = db.start_read().unwrap();
    assert_eq!(db.kv_get_raw(DbId::Service, b"x").unwrap(), None);
    assert_eq!(shared.subjective_stats().published_sections, 0);
}

#[test]
fn the_store_closes_cleanly_when_other_threads_had_sessions() {
    let scratch = Scratch::new("threads-close");
    let dir = scratch.join("node");
    {
        let shared = SharedDatabase::open(&dir, &config(), OpenMode::CreateNew).unwrap();
        let writer = shared.create_writer();
        publish(&shared, &writer, 1);
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let share = shared.share();
                std::thread::spawn(move || {
                    let shared = share.attach().unwrap();
                    let db = Database::new(shared.clone(), shared.get_head());
                    let _session = db.start_read().unwrap();
                    number(db.kv_get_raw(DbId::Service, b"n").unwrap())
                })
            })
            .collect();
        for thread in threads {
            assert_eq!(thread.join().unwrap(), 1);
        }
    }
    assert!(!psinode_storage::needs_recovery(&dir.join("state")));
    // And it opens again with what was written.
    let shared = SharedDatabase::open(&dir, &config(), OpenMode::ReadWrite).unwrap();
    let db = Database::new(shared.clone(), shared.get_head());
    let _session = db.start_read().unwrap();
    assert_eq!(number(db.kv_get_raw(DbId::Service, b"n").unwrap()), 1);
}

/// A speculative run's bound on the changes it holds
/// (`Database::set_change_limit`): the write that goes over it fails, with
/// the same text and after the same writes on the node thread and on a
/// thread that is not the writer; without the limit nothing fails (on such
/// a thread changes are never folded into trees, whatever their size).
#[test]
fn the_change_limit_fails_a_run_the_same_way_on_either_thread() {
    use psinode_native::db::CHANGE_LIMIT_EXCEEDED;
    let scratch = Scratch::new("threads-change-limit");
    let shared = SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    publish(&shared, &writer, 1);
    // How many rows of 1,000 bytes are written before the failure with a
    // limit of 64 kB, and that the session reads on afterwards.
    fn fill(shared: &SharedDatabase, writer: &WriterPtr) -> (usize, String) {
        let db = Database::new(shared.clone(), shared.get_head());
        let _write = db.start_write(writer.clone()).unwrap();
        let value = vec![7u8; 1000];
        // Without a limit: no failure.
        for i in 0..200u32 {
            db.kv_put_raw(DbId::Service, &i.to_be_bytes(), &value).unwrap();
        }
        db.set_change_limit(Some(64 << 10));
        let mut written = 0;
        let failure = loop {
            match db.kv_put_raw(DbId::WriteOnly, &(written as u32).to_be_bytes(), &value) {
                Ok(()) => written += 1,
                Err(e) => break e.to_string(),
            }
            assert!(written < 10_000, "the limit never applied");
        };
        // The limit is per database, and what was written is still read.
        assert!(db.kv_get_raw(DbId::Service, &5u32.to_be_bytes()).unwrap().is_some());
        db.set_change_limit(None);
        db.kv_put_raw(DbId::WriteOnly, b"after", &value).unwrap();
        (written, failure)
    }
    let here = fill(&shared, &writer);
    assert_eq!(here.1, CHANGE_LIMIT_EXCEEDED);
    assert!(here.0 > 30 && here.0 < 70, "{}", here.0);
    let share = shared.share();
    let there = std::thread::spawn(move || {
        let shared = share.attach().unwrap();
        let session = shared.create_writer();
        let result = fill(&shared, &session);
        assert!(!shared.needs_node());
        result
    })
    .join()
    .unwrap();
    assert_eq!(there, here);
}
