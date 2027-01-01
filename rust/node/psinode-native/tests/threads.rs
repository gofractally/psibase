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
    id.into()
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
    db.kv_put_raw(DbId::Service, b"n", &n.to_le_bytes())
        .unwrap();
    db.kv_put_raw(DbId::Native, b"n", &n.to_le_bytes()).unwrap();
    // Rows that make the trees different from block to block in more than
    // one place.
    db.kv_put_raw(DbId::Service, &(n % 97).to_be_bytes(), &n.to_le_bytes())
        .unwrap();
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
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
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
                        number(
                            db.kv_get_raw(DbId::Service, &(service % 97).to_be_bytes())
                                .unwrap()
                        ),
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
    assert_eq!(
        number(db.kv_get_raw(DbId::Subjective, b"n").unwrap()),
        blocks
    );
}

#[test]
fn a_thread_that_is_not_the_node_thread_writes_the_node_local_databases() {
    use psinode_native::db::NO_TREES_HERE;
    let scratch = Scratch::new("threads-write");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    publish(&shared, &writer, 1);
    let share = shared.share();
    let head_before = shared.head_version();
    std::thread::spawn(move || {
        let shared = share.attach().unwrap();
        let session = shared.create_writer();
        assert!(session.is_detached());
        // (The fork database is not the node thread's alone: any thread's
        // session opens the root's transaction. psinode-storage's
        // `threads_each_append_to_the_fork_database` has that.)
        let head = shared.get_head();
        // A node-local row is put directly, through the thread's own
        // write session.
        shared
            .kv_put_subjective(&session, DbId::Subjective, b"direct", b"1")
            .unwrap();
        assert_eq!(shared.subjective_stats().direct_writes, 1);

        // The row of one of the thread's own sockets stays in the thread:
        // it reads it, nobody else does.
        let socket_key = psio::to_key(&psibase::socket_key(1 << 20));
        shared
            .kv_put_subjective(&session, DbId::NativeSession, &socket_key, b"row")
            .unwrap();
        assert_eq!(shared.subjective_stats().direct_writes, 1);
        assert_eq!(
            shared
                .kv_get_subjective(&session, DbId::NativeSession, &socket_key)
                .unwrap()
                .as_deref(),
            Some(&b"row"[..])
        );

        let db = Database::new(shared.clone(), head.clone());
        let write = db.start_write(session.clone()).unwrap();
        assert_eq!(
            db.kv_get_raw(DbId::NativeSession, &socket_key)
                .unwrap()
                .as_deref(),
            Some(&b"row"[..])
        );
        // A change of the chain's state is kept aside, as on any thread,
        // and read back through the session; it is dropped with it.
        db.kv_put_raw(DbId::Service, b"x", b"y").unwrap();
        assert_eq!(
            db.kv_get_raw(DbId::Service, b"x").unwrap().as_deref(),
            Some(&b"y"[..])
        );
        assert_eq!(number(db.kv_get_raw(DbId::Service, b"n").unwrap()), 1);
        // Making trees of it is the block thread's.
        assert_eq!(
            message(db.get_modified_revision().map(|_| ())),
            NO_TREES_HERE
        );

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
        assert_eq!(
            db.kv_get_raw(DbId::Temporary, b"t0").unwrap().as_deref(),
            Some(&b"0"[..])
        );
        assert!(db.commit_subjective().unwrap());
        assert_eq!(
            db.kv_get_raw(DbId::Temporary, b"t1").unwrap().as_deref(),
            Some(&b"1"[..])
        );
        // A section that only reads, or writes `temporary`, is the root's
        // writer while it is open (a section is the engine's transaction
        // from its start) and publishes nothing.
        assert_eq!(
            shared.subjective_stats().locked_sections,
            shared.subjective_stats().sections
        );
        assert_eq!(shared.subjective_stats().published_sections, 0);

        // A section that writes node-local rows: this thread is their
        // writer from the first write, and its commit publishes. A direct
        // write inside it is refused. A nested section that is abandoned
        // takes its rows with it.
        db.checkout_subjective().unwrap();
        db.kv_put_raw(DbId::Subjective, b"x", b"y").unwrap();
        db.kv_put_raw(DbId::Session, b"s", b"t").unwrap();
        assert_eq!(
            message(shared.kv_put_subjective(&session, DbId::Subjective, b"a", b"b")),
            "the node-local database was written directly inside a section that is writing it"
        );
        db.checkout_subjective().unwrap();
        db.kv_put_raw(DbId::Subjective, b"gone", b"1").unwrap();
        db.abort_subjective().unwrap();
        assert!(db.commit_subjective().unwrap());
        assert_eq!(shared.subjective_stats().published_sections, 1);
        // A section that is abandoned after it wrote gives the root up.
        db.checkout_subjective().unwrap();
        db.kv_put_raw(DbId::Subjective, b"x", b"abandoned").unwrap();
        db.abort_subjective().unwrap();
        drop(write);
        shared
            .kv_remove_subjective(&session, DbId::NativeSession, &socket_key)
            .unwrap();
        assert_eq!(
            shared
                .kv_get_subjective(&session, DbId::NativeSession, &socket_key)
                .unwrap(),
            None
        );
    })
    .join()
    .expect("the thread failed");
    // The node thread reads what the thread published, and nothing else of
    // it: no socket row, no change of the chain's state.
    let get = |db: DbId, key: &[u8]| shared.kv_get_subjective(&writer, db, key).unwrap();
    assert_eq!(get(DbId::Subjective, b"direct").as_deref(), Some(&b"1"[..]));
    assert_eq!(get(DbId::Subjective, b"x").as_deref(), Some(&b"y"[..]));
    assert_eq!(get(DbId::Session, b"s").as_deref(), Some(&b"t"[..]));
    assert_eq!(get(DbId::Subjective, b"gone"), None);
    assert_eq!(get(DbId::Subjective, b"a"), None);
    let socket_key = psio::to_key(&psibase::socket_key(1 << 20));
    assert_eq!(get(DbId::NativeSession, &socket_key), None);
    assert_eq!(shared.head_version(), head_before);
    let db = Database::new(shared.clone(), shared.get_head());
    let _read = db.start_read().unwrap();
    assert_eq!(db.kv_get_raw(DbId::Service, b"x").unwrap(), None);
    // And the node thread writes after it.
    shared
        .kv_put_subjective(&writer, DbId::Subjective, b"x", b"node")
        .unwrap();
    assert_eq!(get(DbId::Subjective, b"x").as_deref(), Some(&b"node"[..]));
}

/// What a service's `PSIBASE_SUBJECTIVE_TX` loop does: the section is run
/// until its commit answers true.
fn section<T>(db: &Database, mut body: impl FnMut(&Database) -> T) -> (T, u32) {
    let mut runs = 0;
    db.checkout_subjective().unwrap();
    loop {
        // (a commit that answers false leaves the section open)
        let result = body(db);
        runs += 1;
        if db.commit_subjective().unwrap() {
            return (result, runs);
        }
    }
}

#[test]
fn sections_on_several_threads_lose_no_update_and_consume_a_one_use_row_once() {
    const THREADS: usize = 4;
    const ROUNDS: u64 = 300;
    let scratch = Scratch::new("threads-sections");
    let dir = scratch.join("node");
    {
        let shared = SharedDatabase::open(&dir, &config(), OpenMode::CreateNew).unwrap();
        let writer = shared.create_writer();
        publish(&shared, &writer, 1);
        // One one-use row per round, in a persistent and in a session
        // database by turns.
        let ticket_db = |round: u64| {
            if round % 2 == 0 {
                DbId::Subjective
            } else {
                DbId::Session
            }
        };
        for round in 0..ROUNDS {
            shared
                .kv_put_subjective(
                    &writer,
                    ticket_db(round),
                    &[b"ticket".as_slice(), &round.to_be_bytes()].concat(),
                    b"1",
                )
                .unwrap();
        }
        let start = Arc::new(Barrier::new(THREADS + 1));
        let handles: Vec<_> = (0..THREADS)
            .map(|_| {
                let share = shared.share();
                let start = start.clone();
                std::thread::spawn(move || {
                    let shared = share.attach().unwrap();
                    let session = shared.create_writer();
                    let db = Database::new(shared.clone(), shared.get_head());
                    let _write = db.start_write(session).unwrap();
                    start.wait();
                    let (mut won, mut reruns) = (0u64, 0u64);
                    for round in 0..ROUNDS {
                        // Check, then consume: both in one section.
                        let key = [b"ticket".as_slice(), &round.to_be_bytes()].concat();
                        let (took, runs) = section(&db, |db| {
                            let there = db.kv_get_raw(ticket_db(round), &key).unwrap().is_some();
                            if there {
                                db.kv_remove_raw(ticket_db(round), &key).unwrap();
                            }
                            there
                        });
                        won += took as u64;
                        reruns += (runs - 1) as u64;
                        // Read, then write what was read plus one.
                        let (_, runs) = section(&db, |db| {
                            let n = number(db.kv_get_raw(DbId::Subjective, b"counter").unwrap());
                            db.kv_put_raw(DbId::Subjective, b"counter", &(n + 1).to_le_bytes())
                                .unwrap();
                        });
                        reruns += (runs - 1) as u64;
                    }
                    (won, reruns)
                })
            })
            .collect();
        start.wait();
        // The node thread takes part: sections of its own, on the same rows.
        let db = Database::new(shared.clone(), shared.get_head());
        let write = db.start_write(writer.clone()).unwrap();
        for _ in 0..ROUNDS {
            section(&db, |db| {
                let n = number(db.kv_get_raw(DbId::Subjective, b"counter").unwrap());
                db.kv_put_raw(DbId::Subjective, b"counter", &(n + 1).to_le_bytes())
                    .unwrap();
            });
        }
        drop(write);
        let (mut won, mut reruns) = (0, 0u64);
        for handle in handles {
            let (w, r) = handle.join().expect("a thread failed");
            won += w;
            reruns += r;
        }
        // A section is the root's writer from its start: it waits for
        // the others and is never run again because of them.
        assert_eq!(reruns, 0, "a section was run again");
        // Every ticket was taken by exactly one thread.
        assert_eq!(won, ROUNDS);
        // No increment was lost.
        assert_eq!(
            number(
                shared
                    .kv_get_subjective(&writer, DbId::Subjective, b"counter")
                    .unwrap()
            ),
            (THREADS as u64 + 1) * ROUNDS
        );
    }
    // The persistent rows are what the store has after it is opened again.
    let shared = SharedDatabase::open(&dir, &config(), OpenMode::ReadWrite).unwrap();
    let writer = shared.create_writer();
    assert_eq!(
        number(
            shared
                .kv_get_subjective(&writer, DbId::Subjective, b"counter")
                .unwrap()
        ),
        (THREADS as u64 + 1) * ROUNDS
    );
    assert_eq!(
        shared
            .kv_get_subjective(
                &writer,
                DbId::Subjective,
                &[b"ticket".as_slice(), &0u64.to_be_bytes()].concat()
            )
            .unwrap(),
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

/// A speculative run's bound on the changes it holds
/// (`Database::set_change_limit`): the write that goes over it fails, with
/// the same text and after the same writes on the node thread and on a
/// thread that is not the writer; without the limit nothing fails (on such
/// a thread changes are never folded into trees, whatever their size).
#[test]
fn the_change_limit_fails_a_run_the_same_way_on_either_thread() {
    use psinode_native::db::CHANGE_LIMIT_EXCEEDED;
    let scratch = Scratch::new("threads-change-limit");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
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
            db.kv_put_raw(DbId::Service, &i.to_be_bytes(), &value)
                .unwrap();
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
        assert!(db
            .kv_get_raw(DbId::Service, &5u32.to_be_bytes())
            .unwrap()
            .is_some());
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
        fill(&shared, &session)
    })
    .join()
    .unwrap();
    assert_eq!(there, here);
}

/// `session` and `nativeSession` are in process memory
/// (`psinode_storage::memory`): what a section sees and what it publishes.
#[test]
fn the_memory_databases_are_read_through_a_sections_changes_and_published_at_its_commit() {
    let scratch = Scratch::new("threads-memory");
    let dir = scratch.join("node");
    {
        let shared = SharedDatabase::open(&dir, &config(), OpenMode::CreateNew).unwrap();
        let writer = shared.create_writer();
        publish(&shared, &writer, 1);
        let published = |db: DbId, key: &[u8]| shared.kv_get_subjective(&writer, db, key).unwrap();
        for (key, value) in [
            (&b"a"[..], &b"1"[..]),
            (b"b", b"2"),
            (b"b\0", b""),
            (b"c", b"3"),
        ] {
            shared
                .kv_put_subjective(&writer, DbId::Session, key, value)
                .unwrap();
        }
        let db = Database::new(shared.clone(), shared.get_head());
        let _write = db.start_write(writer.clone()).unwrap();
        let key_of = |found: Option<KvResult>| found.map(|r| r.key);

        // Outside a section: what is published, in byte order.
        assert_eq!(
            key_of(db.kv_greater_equal_raw(DbId::Session, b"b", 0).unwrap()),
            Some(b"b".to_vec())
        );
        assert_eq!(
            key_of(db.kv_greater_equal_raw(DbId::Session, b"b\0\0", 0).unwrap()),
            Some(b"c".to_vec())
        );
        assert_eq!(
            key_of(db.kv_greater_equal_raw(DbId::Session, b"b\0\0", 1).unwrap()),
            None
        );
        assert_eq!(
            key_of(db.kv_less_than_raw(DbId::Session, b"b", 0).unwrap()),
            Some(b"a".to_vec())
        );
        assert_eq!(
            key_of(db.kv_max_raw(DbId::Session, b"b").unwrap()),
            Some(b"b\0".to_vec())
        );
        assert_eq!(
            key_of(db.kv_max_raw(DbId::Session, b"").unwrap()),
            Some(b"c".to_vec())
        );
        assert_eq!(key_of(db.kv_max_raw(DbId::Session, b"d").unwrap()), None);
        assert!(db.kv_contains(DbId::Session, b"b\0").unwrap());
        // The other memory database is another database.
        assert_eq!(db.kv_get_raw(DbId::NativeSession, b"a").unwrap(), None);
        assert!(message(db.kv_put_raw(DbId::Session, b"x", b"y"))
            .contains("subjectiveCheckout is required"));

        // A section with a nested one that is abandoned: back to the mark.
        db.checkout_subjective().unwrap();
        db.kv_put_raw(DbId::Session, b"a", b"outer").unwrap();
        db.kv_remove_raw(DbId::Session, b"b").unwrap();
        db.kv_put_raw(DbId::Subjective, b"with", b"it").unwrap();
        db.checkout_subjective().unwrap();
        db.kv_put_raw(DbId::Session, b"a", b"inner").unwrap();
        db.kv_put_raw(DbId::Session, b"b", b"back").unwrap();
        db.kv_remove_raw(DbId::Session, b"c").unwrap();
        db.kv_put_raw(DbId::NativeSession, b"n", b"1").unwrap();
        assert_eq!(
            key_of(db.kv_max_raw(DbId::Session, b"").unwrap()),
            Some(b"b\0".to_vec())
        );
        db.checkout_subjective().unwrap();
        db.kv_put_raw(DbId::Session, b"z", b"kept").unwrap();
        assert!(db.commit_subjective().unwrap());
        assert_eq!(
            db.kv_get_raw(DbId::Session, b"z").unwrap().as_deref(),
            Some(&b"kept"[..])
        );
        db.abort_subjective().unwrap();
        assert_eq!(
            db.kv_get_raw(DbId::Session, b"a").unwrap().as_deref(),
            Some(&b"outer"[..])
        );
        assert_eq!(db.kv_get_raw(DbId::Session, b"b").unwrap(), None);
        assert_eq!(db.kv_get_raw(DbId::Session, b"z").unwrap(), None);
        assert_eq!(db.kv_get_raw(DbId::NativeSession, b"n").unwrap(), None);
        assert_eq!(
            key_of(db.kv_greater_equal_raw(DbId::Session, b"a\0", 0).unwrap()),
            Some(b"b\0".to_vec())
        );
        assert_eq!(
            key_of(db.kv_max_raw(DbId::Session, b"").unwrap()),
            Some(b"c".to_vec())
        );
        // Nothing of it is published before the commit, in either kind of
        // database: another thread reads what was there, and so does this
        // thread's own native code (as the C++ `kvGetSubjective`: only the
        // section reads its changes). A direct write inside the section is
        // refused.
        let share = shared.share();
        std::thread::spawn(move || {
            let shared = share.attach().unwrap();
            let session = shared.create_writer();
            assert_eq!(
                shared
                    .kv_get_subjective(&session, DbId::Session, b"a")
                    .unwrap()
                    .as_deref(),
                Some(&b"1"[..])
            );
            assert_eq!(
                shared
                    .kv_get_subjective(&session, DbId::Session, b"b")
                    .unwrap()
                    .as_deref(),
                Some(&b"2"[..])
            );
            assert_eq!(
                shared
                    .kv_get_subjective(&session, DbId::Subjective, b"with")
                    .unwrap(),
                None
            );
            let mut rows = Vec::new();
            shared
                .kv_scan_subjective(&session, DbId::Session, b"b", |k, _| rows.push(k.to_vec()))
                .unwrap();
            assert_eq!(rows, [b"b".to_vec(), b"b\0".to_vec()]);
        })
        .join()
        .expect("the thread failed");
        assert_eq!(published(DbId::Session, b"a").as_deref(), Some(&b"1"[..]));
        assert_eq!(
            db.kv_get_raw(DbId::Session, b"a").unwrap().as_deref(),
            Some(&b"outer"[..])
        );
        assert_eq!(published(DbId::Subjective, b"with"), None);
        assert!(
            message(shared.kv_put_subjective(&writer, DbId::NativeSession, b"k", b"v"))
                .contains("inside a section")
        );
        assert!(db.commit_subjective().unwrap());
        assert_eq!(
            published(DbId::Session, b"a").as_deref(),
            Some(&b"outer"[..])
        );
        assert_eq!(published(DbId::Session, b"b"), None);
        assert_eq!(published(DbId::Session, b"c").as_deref(), Some(&b"3"[..]));
        assert_eq!(
            published(DbId::Subjective, b"with").as_deref(),
            Some(&b"it"[..])
        );

        // A section that is abandoned whole leaves nothing, and gives the
        // databases up: another thread writes them at once.
        db.checkout_subjective().unwrap();
        db.kv_put_raw(DbId::Session, b"a", b"dropped").unwrap();
        db.kv_put_raw(DbId::Subjective, b"with", b"dropped")
            .unwrap();
        db.abort_subjective().unwrap();
        assert_eq!(
            published(DbId::Session, b"a").as_deref(),
            Some(&b"outer"[..])
        );
        assert_eq!(
            published(DbId::Subjective, b"with").as_deref(),
            Some(&b"it"[..])
        );
        let share = shared.share();
        std::thread::spawn(move || {
            let shared = share.attach().unwrap();
            let session = shared.create_writer();
            shared
                .kv_put_subjective(&session, DbId::Session, b"other", b"thread")
                .unwrap();
            let db = Database::new(shared.clone(), shared.get_head());
            let _write = db.start_write(session).unwrap();
            section(&db, |db| {
                db.kv_put_raw(DbId::Session, b"a", b"theirs").unwrap()
            });
        })
        .join()
        .expect("the thread failed");
        assert_eq!(
            published(DbId::Session, b"other").as_deref(),
            Some(&b"thread"[..])
        );
        assert_eq!(
            db.kv_get_raw(DbId::Session, b"a").unwrap().as_deref(),
            Some(&b"theirs"[..])
        );

        // A section on empty databases sees nothing published, reads its own
        // writes, and publishes nothing.
        let empty = Database::new(shared.clone(), shared.get_head());
        let _write = empty.start_write(writer.clone()).unwrap();
        empty.checkout_empty_subjective().unwrap();
        assert_eq!(empty.kv_get_raw(DbId::Session, b"a").unwrap(), None);
        empty.kv_put_raw(DbId::Session, b"a", b"mine").unwrap();
        empty.checkout_subjective().unwrap();
        empty.kv_remove_raw(DbId::Session, b"a").unwrap();
        assert_eq!(key_of(empty.kv_max_raw(DbId::Session, b"").unwrap()), None);
        empty.abort_subjective().unwrap();
        assert_eq!(
            empty.kv_get_raw(DbId::Session, b"a").unwrap().as_deref(),
            Some(&b"mine"[..])
        );
        assert!(empty.commit_subjective().unwrap());
        assert_eq!(
            published(DbId::Session, b"a").as_deref(),
            Some(&b"theirs"[..])
        );

        // The store has no tree for them: opened again, they are empty.
    }
    let shared = SharedDatabase::open(&dir, &config(), OpenMode::ReadWrite).unwrap();
    let writer = shared.create_writer();
    assert_eq!(
        shared
            .kv_get_subjective(&writer, DbId::Session, b"a")
            .unwrap(),
        None
    );
    assert_eq!(
        shared
            .kv_get_subjective(&writer, DbId::Subjective, b"with")
            .unwrap()
            .as_deref(),
        Some(&b"it"[..])
    );
}

/// Sections of three threads that touch the memory databases and the
/// persistent ones in either order: the order of the two locks (the memory
/// databases, then the store's node-local root) holds whatever a section
/// touches first, so nobody waits for ever; each section publishes at its
/// own commit and holds what it took for the section only, so no update is
/// lost.
#[test]
fn sections_of_several_threads_that_touch_both_kinds_of_database_do_not_wait_for_each_other_for_ever(
) {
    const ROUNDS: u64 = 400;
    let scratch = Scratch::new("threads-two-locks");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    publish(&shared, &writer, 1);
    let start = Arc::new(Barrier::new(3));
    let run = || {
        let (share, start) = (shared.share(), start.clone());
        std::thread::spawn(move || {
            let shared = share.attach().unwrap();
            let session = shared.create_writer();
            let db = Database::new(shared.clone(), shared.get_head());
            let _write = db.start_write(session.clone()).unwrap();
            start.wait();
            for round in 0..ROUNDS {
                // a section that only reads a memory database, ...
                section(&db, |db| db.kv_get_raw(DbId::Session, b"counter").unwrap());
                // ... one that only reads a persistent one, ...
                section(&db, |db| {
                    db.kv_get_raw(DbId::Subjective, b"counter").unwrap()
                });
                // ... and one that writes both, memory first or last.
                section(&db, |db| {
                    let order = if round % 2 == 0 {
                        [DbId::Session, DbId::Subjective]
                    } else {
                        [DbId::Subjective, DbId::Session]
                    };
                    for id in order {
                        let n = number(db.kv_get_raw(id, b"counter").unwrap());
                        db.kv_put_raw(id, b"counter", &(n + 1).to_le_bytes())
                            .unwrap();
                    }
                });
                // Between two sections the thread holds nothing: a direct
                // write of a native row is taken at once.
                shared
                    .kv_put_subjective(
                        &session,
                        DbId::NativeSession,
                        b"between",
                        &round.to_le_bytes(),
                    )
                    .unwrap();
            }
            ROUNDS
        })
    };
    let threads = [run(), run()];
    start.wait();
    let db = Database::new(shared.clone(), shared.get_head());
    let write = db.start_write(writer.clone()).unwrap();
    for _ in 0..ROUNDS {
        section(&db, |db| {
            for id in [DbId::Session, DbId::Subjective] {
                let n = number(db.kv_get_raw(id, b"counter").unwrap());
                db.kv_put_raw(id, b"counter", &(n + 1).to_le_bytes())
                    .unwrap();
            }
        });
    }
    drop(write);
    let published: u64 = threads
        .into_iter()
        .map(|t| t.join().expect("a thread failed"))
        .sum();
    for id in [DbId::Session, DbId::Subjective] {
        assert_eq!(
            number(shared.kv_get_subjective(&writer, id, b"counter").unwrap()),
            published + ROUNDS,
            "{id:?}"
        );
    }
}

/// Native code reads what is published, also on a thread that has a section
/// open and has written in it (C++ `SharedDatabase::kvGetSubjective`,
/// `usePsitri.cpp`: the published roots; a section's changes are in the
/// `Database` that opened it until its commit). For the memory databases
/// and the persistent ones alike; the section itself reads its own writes.
#[test]
fn native_code_reads_what_is_published_while_a_section_of_its_thread_is_open() {
    let scratch = Scratch::new("threads-native-read");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    publish(&shared, &writer, 1);
    let native = |id: DbId, key: &[u8]| shared.kv_get_subjective(&writer, id, key).unwrap();
    let scan = |id: DbId| {
        let mut keys = Vec::new();
        shared
            .kv_scan_subjective(&writer, id, b"k", |key, _| keys.push(key.to_vec()))
            .unwrap();
        keys
    };
    for id in [DbId::Session, DbId::NativeSession, DbId::Subjective] {
        shared
            .kv_put_subjective(&writer, id, b"k0", b"published")
            .unwrap();
    }
    let db = Database::new(shared.clone(), shared.get_head());
    let write = db.start_write(writer.clone()).unwrap();
    db.checkout_subjective().unwrap();
    for id in [DbId::Session, DbId::NativeSession, DbId::Subjective] {
        db.kv_put_raw(id, b"k0", b"section").unwrap();
        db.kv_put_raw(id, b"k1", b"new").unwrap();
        // The section reads its own writes; native code what is published.
        assert_eq!(
            db.kv_get_raw(id, b"k0").unwrap().as_deref(),
            Some(&b"section"[..]),
            "{id:?}"
        );
        assert_eq!(
            native(id, b"k0").as_deref(),
            Some(&b"published"[..]),
            "{id:?}"
        );
        assert_eq!(native(id, b"k1"), None, "{id:?}");
        assert_eq!(scan(id), vec![b"k0".to_vec()], "{id:?}");
    }
    // A nested level, and its abandonment, change nothing of that.
    db.checkout_subjective().unwrap();
    db.kv_remove_raw(DbId::Session, b"k0").unwrap();
    assert_eq!(
        native(DbId::Session, b"k0").as_deref(),
        Some(&b"published"[..])
    );
    db.abort_subjective().unwrap();
    assert!(db.commit_subjective().unwrap());
    // Committed: published.
    for id in [DbId::Session, DbId::NativeSession, DbId::Subjective] {
        assert_eq!(
            native(id, b"k0").as_deref(),
            Some(&b"section"[..]),
            "{id:?}"
        );
        assert_eq!(native(id, b"k1").as_deref(), Some(&b"new"[..]), "{id:?}");
        assert_eq!(scan(id), vec![b"k0".to_vec(), b"k1".to_vec()], "{id:?}");
    }
    // An abandoned section's writes were never read by native code.
    db.checkout_subjective().unwrap();
    db.kv_put_raw(DbId::Session, b"k2", b"gone").unwrap();
    assert_eq!(native(DbId::Session, b"k2"), None);
    db.abort_subjective().unwrap();
    assert_eq!(native(DbId::Session, b"k2"), None);
    drop(write);
}

/// The rule by which a section takes no writer of the store's node-local
/// root: it never touches a persistent node-local database. What a section
/// becomes the writer of is decided by what it touches, when it touches it.
#[test]
fn a_section_takes_the_root_only_if_it_touches_a_persistent_database() {
    let scratch = Scratch::new("threads-rule");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    publish(&shared, &writer, 1);
    shared
        .kv_put_subjective(&writer, DbId::Session, b"s", b"1")
        .unwrap();
    let db = Database::new(shared.clone(), shared.get_head());
    let _write = db.start_write(writer.clone()).unwrap();
    let taken = |f: &dyn Fn(&Database)| {
        let before = shared.subjective_stats();
        section(&db, |db| f(db));
        let after = shared.subjective_stats();
        assert_eq!(after.sections, before.sections + 1);
        (
            after.locked_sections - before.locked_sections,
            after.published_sections - before.published_sections,
        )
    };
    // (the root taken, something published)
    assert_eq!(taken(&|_| ()), (0, 0));
    assert_eq!(
        taken(&|db| db.kv_put_raw(DbId::Temporary, b"t", b"1").unwrap()),
        (0, 0)
    );
    assert_eq!(
        taken(&|db| assert!(db.kv_get_raw(DbId::Session, b"s").unwrap().is_some())),
        (0, 0)
    );
    assert_eq!(
        taken(&|db| db.kv_put_raw(DbId::Session, b"s", b"2").unwrap()),
        (0, 1)
    );
    assert_eq!(
        taken(&|db| db.kv_remove_raw(DbId::NativeSession, b"none").unwrap()),
        (0, 1)
    );
    assert_eq!(
        taken(&|db| assert!(db.kv_get_raw(DbId::Subjective, b"n").unwrap().is_some())),
        (1, 0)
    );
    assert_eq!(
        taken(&|db| assert!(!db.kv_contains(DbId::NativeSubjective, b"none").unwrap())),
        (1, 0)
    );
    assert_eq!(
        taken(&|db| {
            // the memory database first, the persistent one after it
            db.kv_put_raw(DbId::Session, b"s", b"3").unwrap();
            db.kv_put_raw(DbId::Subjective, b"p", b"3").unwrap();
        }),
        (1, 1)
    );

    // While this thread is the root's writer (and so the writer of the
    // memory databases), a section of another thread that touches neither
    // kind of database is not held up; one that touches either waits, and
    // reads what this one published.
    db.checkout_subjective().unwrap();
    db.kv_put_raw(DbId::Subjective, b"p", b"4").unwrap();
    let share = shared.share();
    let (free, waited) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let other = std::thread::spawn({
        let (free, waited) = (free.clone(), waited.clone());
        move || {
            let shared = share.attach().unwrap();
            let session = shared.create_writer();
            let db = Database::new(shared.clone(), shared.get_head());
            let _write = db.start_write(session).unwrap();
            section(&db, |db| {
                db.kv_put_raw(DbId::Temporary, b"t", b"2").unwrap()
            });
            assert_eq!(shared.subjective_stats().locked_sections, 0);
            free.store(true, SeqCst);
            let read = section(&db, |db| db.kv_get_raw(DbId::Session, b"s").unwrap()).0;
            waited.store(true, SeqCst);
            let persistent = section(&db, |db| db.kv_get_raw(DbId::Subjective, b"p").unwrap()).0;
            (read, persistent, shared.subjective_stats().locked_sections)
        }
    });
    while !free.load(SeqCst) {
        std::thread::yield_now();
    }
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert!(
        !waited.load(SeqCst),
        "a section read a memory database while another thread was its writer"
    );
    db.kv_put_raw(DbId::Session, b"s", b"4").unwrap();
    assert!(db.commit_subjective().unwrap());
    let (read, persistent, locked) = other.join().expect("the thread failed");
    assert_eq!(read.as_deref(), Some(&b"4"[..]));
    assert_eq!(persistent.as_deref(), Some(&b"4"[..]));
    assert_eq!(locked, 1);
}
