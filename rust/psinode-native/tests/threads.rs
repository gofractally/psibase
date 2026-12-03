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
fn a_thread_that_is_not_the_writer_cannot_write() {
    let scratch = Scratch::new("threads-refuse");
    let shared = SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    publish(&shared, &writer, 1);
    let share = shared.share();
    std::thread::spawn(move || {
        const REFUSED: &str = "this session only reads: the store is written by the thread that opened it";
        let shared = share.attach().unwrap();
        let session = shared.create_writer();
        assert!(session.is_detached());
        // The head cannot be moved, a revision cannot be written, a
        // node-local row cannot be put.
        let head = shared.get_head();
        assert_eq!(message(shared.set_head(&session, head.clone())), REFUSED);
        assert_eq!(
            message(shared.kv_put_subjective(&session, DbId::Subjective, b"x", b"y")),
            REFUSED
        );
        let db = Database::new(shared.clone(), head);
        let write = db.start_write(session.clone()).unwrap();
        assert_eq!(message(db.kv_put_raw(DbId::Service, b"x", b"y")), REFUSED);
        // It reads through the same session.
        assert_eq!(number(db.kv_get_raw(DbId::Service, b"n").unwrap()), 1);
        // A section that writes nothing is fine, and takes no lock (the
        // writer's sections go on); one that writes is refused at the write.
        db.checkout_subjective().unwrap();
        assert_eq!(number(db.kv_get_raw(DbId::Subjective, b"n").unwrap()), 1);
        assert!(db.commit_subjective().unwrap());
        db.checkout_subjective().unwrap();
        assert_eq!(message(db.kv_put_raw(DbId::Subjective, b"x", b"y")), REFUSED);
        db.abort_subjective().unwrap();
        assert_eq!(shared.subjective_stats().locked_sections, 0);
        drop(write);
    })
    .join()
    .expect("the thread failed");
    // Nothing of it reached the store.
    assert_eq!(
        shared.kv_get_subjective(&writer, DbId::Subjective, b"x").unwrap(),
        None
    );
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
