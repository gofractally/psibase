//! The database half of `libraries/psibase/native/tests/PsitriDatabaseTests.cpp`:
//! the cases one thread can run, with the same assertions. Not ported: the
//! cases about sections on several threads (psitri's handles are not `Send`
//! yet), sockets and deferred cancellation of publications (T18 and the
//! watchdog).

mod common;
use common::*;
use psibase::{BlockInfo, Checksum256, DbId, StatusRow};
use psinode_native::db::*;
use psinode_storage::accounting::{Cancelled, Scope};
use psinode_storage::{DatabaseConfig, OpenMode};
use std::cell::Cell;
use std::rc::Rc;

const CHAIN: [DbId; 6] = [
    DbId::Service,
    DbId::WriteOnly,
    DbId::Native,
    DbId::BlockLog,
    DbId::BlockProof,
    DbId::PrevAuthServices,
];
const INDEPENDENT: [DbId; 4] = [
    DbId::Subjective,
    DbId::NativeSubjective,
    DbId::Session,
    DbId::NativeSession,
];

fn config() -> DatabaseConfig {
    DatabaseConfig::with_sizes(1 << 27)
}
fn value_at(db: &Database, id: DbId, key: &[u8]) -> Vec<u8> {
    db.kv_get_raw(id, key)
        .unwrap()
        .unwrap_or_else(|| b"<missing>".to_vec())
}
fn value(db: &Database, id: DbId) -> Vec<u8> {
    value_at(db, id, b"contract")
}
fn put(db: &Database, id: DbId, v: &[u8]) {
    db.kv_put_raw(id, b"contract", v).unwrap();
}
fn block_id(number: u32, fork: u8) -> Checksum256 {
    let mut id = [0u8; 32];
    id[..4].copy_from_slice(&number.to_be_bytes());
    id[31] = fork;
    id
}
fn status(previous: Checksum256) -> StatusRow {
    let mut head = BlockInfo::default();
    head.header.previous = previous;
    StatusRow {
        chainId: [0; 32],
        current: Default::default(),
        head: Some(head),
        consensus: Default::default(),
    }
}
fn revision(
    shared: &SharedDatabase,
    writer: &WriterPtr,
    id: Checksum256,
    previous: Checksum256,
    v: &[u8],
) -> ConstRevisionPtr {
    let db = Database::new(shared.clone(), shared.empty_revision());
    let session = db.start_write(writer.clone()).unwrap();
    put(&db, DbId::Service, v);
    db.kv_put(StatusRow::DB, &psibase::status_key(), &status(previous))
        .unwrap();
    session.write_revision(&id).unwrap()
}
fn message<T>(result: Result<T>) -> String {
    match result {
        Ok(_) => "<no error>".into(),
        Err(e) => e.to_string(),
    }
}

#[test]
fn the_database_preserves_complete_nested_root_frames() {
    let scratch = Scratch::new("nested");
    let path = scratch.join("node");
    {
        let shared = SharedDatabase::open(&path, &config(), OpenMode::CreateNew).unwrap();
        let writer = shared.create_writer();
        let db = Database::new(shared.clone(), shared.empty_revision());
        let outer = db.start_write(writer.clone()).unwrap();
        for id in CHAIN {
            put(&db, id, b"outer");
        }
        {
            let inner = db.start_write(writer.clone()).unwrap();
            for id in CHAIN {
                put(&db, id, b"inner");
            }
            inner.commit().unwrap();
        }
        {
            let _aborted = db.start_write(writer.clone()).unwrap();
            for id in CHAIN {
                put(&db, id, b"must-abort");
            }
        }
        for id in CHAIN {
            assert_eq!(value(&db, id), b"inner");
        }
        let retained = outer.write_revision(&block_id(1, 0)).unwrap();
        shared.set_head(&writer, retained.clone()).unwrap();
        {
            let branch = Database::new(shared.clone(), retained.clone());
            let _aborted = branch.start_write(writer.clone()).unwrap();
            {
                let inner = branch.start_write(writer.clone()).unwrap();
                put(&branch, DbId::Service, b"nested-commit");
                inner.commit().unwrap();
            }
        }
        let read = Database::new(shared.clone(), retained);
        let _session = read.start_read().unwrap();
        for id in CHAIN {
            assert_eq!(value(&read, id), b"inner");
        }
    }
    {
        let reopened = SharedDatabase::open(&path, &config(), OpenMode::ReadOnly).unwrap();
        let db = Database::new(reopened.clone(), reopened.get_head());
        let _session = db.start_read().unwrap();
        for id in CHAIN {
            assert_eq!(value(&db, id), b"inner");
        }
    }
}

#[test]
fn session_rules() {
    let scratch = Scratch::new("rules");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    let db = Database::new(shared.clone(), shared.empty_revision());
    assert_eq!(
        message(db.kv_get_raw(DbId::Service, b"k")),
        "no database sessions active"
    );
    assert_eq!(
        message(db.kv_put_raw(DbId::Service, b"k", b"v")),
        "no database write sessions active"
    );
    {
        let read = db.start_read().unwrap();
        assert_eq!(
            message(db.start_read().map(|_| ())),
            "startRead: database session already active"
        );
        assert_eq!(
            message(db.start_write(writer.clone()).map(|_| ())),
            "startWrite: can't mix read and write revisions"
        );
        assert_eq!(
            message(db.kv_put_raw(DbId::Service, b"k", b"v")),
            "no database write sessions active"
        );
        assert_eq!(
            message(db.set_revision(shared.empty_revision())),
            "setRevision: database session is active"
        );
        read.commit().unwrap();
    }
    let outer = db.start_write(writer.clone()).unwrap();
    assert_eq!(
        message(db.start_read().map(|_| ())),
        "startRead: database session already active"
    );
    assert_eq!(
        message(db.adopt_root(DbId::WriteOnly, &shared.empty_revision())),
        "adoptRoot needs deferFold"
    );
    db.kv_put_raw(DbId::Service, b"outer", b"kept").unwrap();
    {
        let inner = db.start_write(writer.clone()).unwrap();
        db.kv_put_raw(DbId::Service, b"inner", b"dropped").unwrap();
        assert_eq!(
            message(db.defer_fold(DbId::WriteOnly)),
            "deferFold needs the top-level write session"
        );
        // A nested session cannot be made a revision; the guard that failed
        // aborts its session, as the C++ `Session` does when it goes.
        assert_eq!(
            message(inner.write_revision(&block_id(1, 0))),
            "not final commit"
        );
    }
    assert_eq!(value_at(&db, DbId::Service, b"inner"), b"<missing>");
    assert_eq!(value_at(&db, DbId::Service, b"outer"), b"kept");
    // The outermost session ends with a revision; a commit is refused and
    // the session is aborted.
    assert_eq!(
        message(outer.commit()),
        "final commit needs writeRevision()"
    );
    assert_eq!(
        message(db.kv_get_raw(DbId::Service, b"outer")),
        "no database sessions active"
    );
    // a guard that has ended does nothing more
    let session = db.start_write(writer.clone()).unwrap();
    let revision = session.write_revision(&block_id(1, 0)).unwrap();
    assert!(revision.root(DbId::Service).is_null());
}

#[test]
fn a_fold_interrupted_at_any_point_leaves_every_nested_session_as_it_was() {
    // Asking for a revision folds the pending changes into the trees, one
    // edit per database and per open nested session, and the caller's budget
    // can stop it at any key. Stop it at every possible point in turn;
    // whatever was reached, the session and each nested session must still
    // read as before, through rollbacks and commits alike, and the block
    // must still be writable afterwards.
    let scratch = Scratch::new("fold");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    let ids = [DbId::Service, DbId::Native];
    let scanned = |db: &Database, id: DbId| -> Map {
        let rows = scan(db, id);
        for (k, v) in &rows {
            assert_eq!(&value_at(db, id, k), v);
        }
        rows.into_iter().collect()
    };
    let mut interrupted = true;
    let mut block = 0;
    let mut stop_at = 1u32;
    while interrupted && stop_at < 2000 {
        for commit_inner in [false, true] {
            let db = Database::new(shared.clone(), shared.empty_revision());
            let mut sessions = vec![db.start_write(writer.clone()).unwrap()];
            let mut levels: Vec<[Map; 2]> = vec![Default::default()];
            for level in 0..3u32 {
                if level > 0 {
                    sessions.push(db.start_write(writer.clone()).unwrap());
                    levels.push(levels.last().unwrap().clone());
                }
                for i in 0..6u32 {
                    for (which, id) in ids.into_iter().enumerate() {
                        // Each level adds keys, rewrites some of the level
                        // before and removes one of them.
                        let key = format!("k{}", (level * 4 + i) % 14).into_bytes();
                        let v = format!("l{level}i{i}").into_bytes();
                        if level > 0 && i == 0 {
                            db.kv_remove_raw(id, &key).unwrap();
                            levels.last_mut().unwrap()[which].remove(&key);
                        } else {
                            db.kv_put_raw(id, &key, &v).unwrap();
                            levels.last_mut().unwrap()[which].insert(key, v);
                        }
                    }
                }
            }
            let checks = Rc::new(Cell::new(0u32));
            let threw = {
                let counter = checks.clone();
                let _scope = Scope::new(move || {
                    counter.set(counter.get() + 1);
                    if counter.get() < stop_at {
                        Ok(())
                    } else {
                        Err(Cancelled("cancelled".into()))
                    }
                });
                match db.get_modified_revision() {
                    Ok(_) => false,
                    Err(Error::Storage(psinode_storage::Error::Cancelled(_))) => true,
                    Err(e) => panic!("{e}"),
                }
            };
            interrupted = threw;
            for which in 0..2 {
                assert_eq!(
                    scanned(&db, ids[which]),
                    levels[2][which],
                    "stop at {stop_at}"
                );
            }
            let inner = sessions.pop().unwrap();
            if commit_inner {
                inner.commit().unwrap();
                levels[1] = levels[2].clone();
            } else {
                drop(inner);
            }
            levels.pop();
            for which in 0..2 {
                assert_eq!(
                    scanned(&db, ids[which]),
                    levels[1][which],
                    "stop at {stop_at}"
                );
            }
            // Leave the middle session the other way round.
            let middle = sessions.pop().unwrap();
            if !commit_inner {
                middle.commit().unwrap();
                levels[0] = levels[1].clone();
            } else {
                drop(middle);
            }
            levels.pop();
            for which in 0..2 {
                assert_eq!(
                    scanned(&db, ids[which]),
                    levels[0][which],
                    "stop at {stop_at}"
                );
            }
            block += 1;
            let written = sessions
                .pop()
                .unwrap()
                .write_revision(&block_id(block, 0))
                .unwrap();
            let again = Database::new(shared.clone(), written);
            let _reading = again.start_read().unwrap();
            for which in 0..2 {
                assert_eq!(
                    scanned(&again, ids[which]),
                    levels[0][which],
                    "stop at {stop_at}"
                );
            }
        }
        stop_at += 1;
    }
    // The loop ended because a fold ran to completion, not because it gave up.
    assert!(!interrupted);
    assert!(stop_at > 20, "the fold was never interrupted");
}

#[test]
fn outside_a_section_reads_see_what_is_published_and_writes_are_refused() {
    let scratch = Scratch::new("no-section");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let db = Database::new(shared.clone(), shared.empty_revision());
    let _session = db.start_write(shared.create_writer()).unwrap();
    assert_eq!(value_at(&db, DbId::Subjective, b"a"), b"<missing>");
    assert_eq!(
        message(db.kv_put_raw(DbId::Subjective, b"a", b"x")),
        "subjectiveCheckout is required to write the subjective database"
    );
    assert_eq!(
        message(db.commit_subjective()),
        "commitSubjective requires checkoutSubjective"
    );
    assert_eq!(
        message(db.abort_subjective()),
        "abortSubjective requires checkoutSubjective"
    );
    db.checkout_subjective().unwrap();
    db.kv_put_raw(DbId::Subjective, b"a", b"one").unwrap();
    // native code that writes directly inside a section would wait for itself
    let writer = shared.create_writer();
    assert_eq!(
        message(shared.kv_put_subjective(&writer, DbId::Subjective, b"a", b"direct")),
        "the node-local database was written directly inside a section that is writing it"
    );
    assert!(db.commit_subjective().unwrap());
    assert_eq!(value_at(&db, DbId::Subjective, b"a"), b"one");
    // A row put natively is seen by the next read: there is no snapshot to
    // go stale.
    shared
        .kv_put_subjective(&writer, DbId::Subjective, b"a", b"two")
        .unwrap();
    assert_eq!(value_at(&db, DbId::Subjective, b"a"), b"two");
    assert_eq!(
        shared
            .kv_get_subjective(&writer, DbId::Subjective, b"a")
            .unwrap()
            .as_deref(),
        Some(&b"two"[..])
    );
    shared
        .kv_write_subjective(
            &writer,
            DbId::NativeSubjective,
            &[
                SubjectiveWrite {
                    key: b"p/1".to_vec(),
                    value: Some(b"1".to_vec()),
                },
                SubjectiveWrite {
                    key: b"p/2".to_vec(),
                    value: Some(b"2".to_vec()),
                },
                SubjectiveWrite {
                    key: b"q".to_vec(),
                    value: Some(b"3".to_vec()),
                },
                SubjectiveWrite {
                    key: b"p/1".to_vec(),
                    value: None,
                },
            ],
        )
        .unwrap();
    let mut seen = Vec::new();
    shared
        .kv_scan_subjective(&writer, DbId::NativeSubjective, b"p/", |k, v| {
            seen.push((k.to_vec(), v.to_vec()))
        })
        .unwrap();
    assert_eq!(seen, vec![(b"p/2".to_vec(), b"2".to_vec())]);
    shared
        .kv_remove_subjective(&writer, DbId::Subjective, b"a")
        .unwrap();
    assert_eq!(value_at(&db, DbId::Subjective, b"a"), b"<missing>");
}

#[test]
fn sections_nest_commit_and_abort() {
    let scratch = Scratch::new("sections");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    let first = Database::new(shared.clone(), shared.empty_revision());
    let second = Database::new(shared.clone(), shared.empty_revision());
    let _s1 = first.start_write(writer.clone()).unwrap();
    let _s2 = second.start_write(writer.clone()).unwrap();
    let put_at =
        |db: &Database, key: &[u8], v: &[u8]| db.kv_put_raw(DbId::Subjective, key, v).unwrap();

    first.checkout_subjective().unwrap();
    put_at(&first, b"a", b"first");
    // the lock is held: another writer's section cannot start on this thread
    assert_eq!(
        message(second.checkout_subjective()),
        "the node-local database was written directly inside a section that is writing it"
    );
    // nested: the inner one's changes are the outer one's when it commits
    first.checkout_subjective().unwrap();
    put_at(&first, b"n", b"nested");
    first
        .kv_put_raw(DbId::Temporary, b"t", b"temporary")
        .unwrap();
    assert!(first.commit_subjective().unwrap());
    first.checkout_subjective().unwrap();
    put_at(&first, b"n", b"must-abort");
    put_at(&first, b"x", b"must-abort");
    first
        .kv_put_raw(DbId::Temporary, b"t", b"must-abort")
        .unwrap();
    first.abort_subjective().unwrap();
    assert_eq!(value_at(&first, DbId::Subjective, b"n"), b"nested");
    assert_eq!(value_at(&first, DbId::Temporary, b"t"), b"temporary");
    // not published yet
    assert_eq!(value_at(&second, DbId::Subjective, b"a"), b"<missing>");
    assert!(first.commit_subjective().unwrap());
    assert_eq!(value_at(&first, DbId::Temporary, b"t"), b"temporary");
    assert_eq!(
        value_at(&second, DbId::Temporary, b"t"),
        b"<missing>",
        "temporary is per Database"
    );

    // another writer's next section sees the row
    second.checkout_subjective().unwrap();
    assert_eq!(value_at(&second, DbId::Subjective, b"a"), b"first");
    assert_eq!(value_at(&second, DbId::Subjective, b"n"), b"nested");
    assert_eq!(value_at(&second, DbId::Subjective, b"x"), b"<missing>");
    put_at(&second, b"b", b"aborted");
    put_at(&second, b"a", b"aborted");
    second.abort_subjective().unwrap();
    // nothing of the aborted section is there
    first.checkout_subjective().unwrap();
    assert_eq!(value_at(&first, DbId::Subjective, b"a"), b"first");
    assert_eq!(value_at(&first, DbId::Subjective, b"b"), b"<missing>");
    first.abort_subjective().unwrap();

    // the depth limit
    for _ in 0..8 {
        first.checkout_subjective().unwrap();
    }
    assert_eq!(
        message(first.checkout_subjective()),
        "checkoutSubjective nesting exceeded limit"
    );
    // save / restore: an action can only end sections it began
    let limit = first.save_subjective();
    assert_eq!(limit, 0);
    assert_eq!(
        message(first.commit_subjective()),
        "commitSubjective requires checkoutSubjective"
    );
    assert_eq!(
        message(first.abort_subjective()),
        "abortSubjective requires checkoutSubjective"
    );
    first.restore_subjective(limit).unwrap();
    // nothing was opened since the save: the caller's sections are as they were
    assert!(first.commit_subjective().unwrap());
    let limit = first.save_subjective();
    first.checkout_subjective().unwrap();
    put_at(&first, b"left-open", b"x");
    first.restore_subjective(limit).unwrap();
    assert_eq!(
        value_at(&first, DbId::Subjective, b"left-open"),
        b"<missing>"
    );
    assert_eq!(
        message(first.restore_subjective(1)),
        "Wrong subjective depth"
    );
    // At depth 0 (the context is over) every section ends and the lock is
    // released.
    first.restore_subjective(0).unwrap();
    second.checkout_subjective().unwrap();
    assert_eq!(value_at(&second, DbId::Subjective, b"n"), b"nested");
    second.abort_subjective().unwrap();

    // a section on empty databases is never published
    first.clear_temporary().unwrap();
    first.checkout_empty_subjective().unwrap();
    assert_eq!(value_at(&first, DbId::Subjective, b"a"), b"<missing>");
    put_at(&first, b"a", b"speculative");
    assert_eq!(
        message(first.clear_temporary()),
        "Cannot clear subjective db while a subjective transaction is pending"
    );
    assert!(first.commit_subjective().unwrap());
    assert_eq!(value_at(&first, DbId::Subjective, b"a"), b"first");

    // callbacks run after the outermost commit, once
    let ran = Rc::new(Cell::new(0));
    let counter = ran.clone();
    shared.set_callbacks(Some(Rc::new(DatabaseCallbacks {
        run_queue: Some(Box::new(move || counter.set(counter.get() + 1))),
        ..Default::default()
    })));
    first.checkout_subjective().unwrap();
    first.set_callback_flags(DatabaseCallbacks::RUN_QUEUE_FLAG | DatabaseCallbacks::SHUTDOWN_FLAG);
    first.checkout_subjective().unwrap();
    assert!(first.commit_subjective().unwrap());
    assert_eq!(ran.get(), 0);
    assert!(first.commit_subjective().unwrap());
    assert_eq!(ran.get(), 1);
    first.checkout_subjective().unwrap();
    first.set_callback_flags(DatabaseCallbacks::RUN_QUEUE_FLAG);
    first.abort_subjective().unwrap();
    first.checkout_subjective().unwrap();
    assert!(first.commit_subjective().unwrap());
    assert_eq!(ran.get(), 1, "an aborted section's callbacks ran");
}

#[test]
fn persistent_subjective_survives_while_session_databases_reset() {
    let scratch = Scratch::new("subjective");
    let path = scratch.join("node");
    {
        let shared = SharedDatabase::open(&path, &config(), OpenMode::CreateNew).unwrap();
        let writer = shared.create_writer();
        let db = Database::new(shared.clone(), shared.empty_revision());
        let _session = db.start_write(writer).unwrap();
        db.checkout_subjective().unwrap();
        for id in INDEPENDENT {
            put(&db, id, b"committed");
        }
        {
            db.checkout_subjective().unwrap();
            put(&db, DbId::Subjective, b"must-abort");
            db.abort_subjective().unwrap();
        }
        assert_eq!(value(&db, DbId::Subjective), b"committed");
        assert!(db.commit_subjective().unwrap());
        for id in INDEPENDENT {
            assert_eq!(value(&db, id), b"committed");
        }
    }
    {
        let shared = SharedDatabase::open(&path, &config(), OpenMode::ReadOnly).unwrap();
        let db = Database::new(shared.clone(), shared.get_head());
        let _session = db.start_read().unwrap();
        db.checkout_subjective().unwrap();
        assert_eq!(value(&db, DbId::Subjective), b"committed");
        assert_eq!(value(&db, DbId::NativeSubjective), b"committed");
        assert_eq!(value(&db, DbId::Session), b"<missing>");
        assert_eq!(value(&db, DbId::NativeSession), b"<missing>");
        db.abort_subjective().unwrap();
    }
}

#[test]
fn clones_isolate_metadata_head_subjective_and_writer_ownership() {
    let scratch = Scratch::new("clone");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    let parent = revision(&shared, &writer, block_id(1, 0), [0; 32], b"parent");
    shared.set_head(&writer, parent.clone()).unwrap();
    shared
        .kv_put_subjective(&writer, DbId::Subjective, b"key", b"parent")
        .unwrap();
    let clone = shared.clone_database();
    let cw = clone.create_writer();
    let fork = revision(&clone, &cw, block_id(2, 0), block_id(1, 0), b"clone");
    clone.set_head(&cw, fork).unwrap();
    clone
        .kv_put_subjective(&cw, DbId::Subjective, b"key", b"clone")
        .unwrap();
    assert!(shared
        .get_revision(&writer, &block_id(2, 0))
        .unwrap()
        .is_none());
    assert!(clone.get_revision(&cw, &block_id(1, 0)).unwrap().is_some());
    assert_eq!(
        shared
            .kv_get_subjective(&writer, DbId::Subjective, b"key")
            .unwrap()
            .as_deref(),
        Some(&b"parent"[..])
    );
    assert_eq!(
        message(clone.set_head(&writer, parent)),
        "writer belongs to another database view"
    );
    let invalid = Database::new(clone.clone(), clone.get_head());
    assert_eq!(
        message(invalid.start_write(writer.clone()).map(|_| ())),
        "writer belongs to another database view"
    );
    let next = revision(
        &shared,
        &writer,
        block_id(3, 0),
        block_id(1, 0),
        b"new-parent",
    );
    shared.set_head(&writer, next).unwrap();
    let clone_read = Database::new(clone.clone(), clone.get_head());
    let _read = clone_read.start_read().unwrap();
    assert_eq!(value(&clone_read, DbId::Service), b"clone");
}

#[test]
fn retained_revision_pruning_preserves_valid_descendants() {
    let scratch = Scratch::new("prune");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    let first = revision(&shared, &writer, block_id(1, 0), [0; 32], b"first");
    let _second = revision(&shared, &writer, block_id(2, 0), block_id(1, 0), b"second");
    let third = revision(&shared, &writer, block_id(3, 0), block_id(2, 0), b"third");
    let _orphan = revision(&shared, &writer, block_id(3, 1), block_id(1, 0), b"orphan");
    // a block at or below the irreversible one that has a saved snapshot is kept
    let _saved = revision(&shared, &writer, block_id(1, 9), [0; 32], b"saved");
    shared
        .kv_put_subjective(
            &writer,
            DbId::NativeSubjective,
            &psio::to_key(&psibase::snapshot_key(&block_id(1, 9))),
            b"row",
        )
        .unwrap();
    shared.set_head(&writer, third).unwrap();
    shared.remove_revisions(&writer, &block_id(2, 0)).unwrap();
    let has = |id| shared.get_revision(&writer, &id).unwrap().is_some();
    assert!(!has(block_id(1, 0)));
    assert!(has(block_id(1, 9)));
    assert!(has(block_id(2, 0)));
    assert!(has(block_id(3, 0)));
    assert!(!has(block_id(3, 1)));
    // An irreversible block that is not there: everything at or below its
    // number goes (but saved snapshots), nothing above it.
    shared.remove_revisions(&writer, &block_id(2, 5)).unwrap();
    assert!(!has(block_id(2, 0)) && has(block_id(3, 0)) && has(block_id(1, 9)));
    // a revision someone holds is still read after it left the store
    let retained = Database::new(shared.clone(), first);
    let _read = retained.start_read().unwrap();
    assert_eq!(value(&retained, DbId::Service), b"first");
}

#[test]
fn node_files_remain_outside_the_identified_native_store() {
    let scratch = Scratch::new("node-layout");
    let path = scratch.join("node");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join("config"), "database-cache-policy = disabled\n").unwrap();
    std::fs::write(path.join("node.log"), "existing node log\n").unwrap();
    {
        let shared = SharedDatabase::open(&path, &config(), OpenMode::CreateNew).unwrap();
        assert_eq!(shared.directory().file_name().unwrap(), "state");
        assert!(path.join("state").join("psibase-storage-format").exists());
        let writer = shared.create_writer();
        shared
            .kv_put_subjective(&writer, DbId::Subjective, b"layout", b"preserved")
            .unwrap();
    }
    {
        let reopened = SharedDatabase::open(&path, &config(), OpenMode::ReadOnly).unwrap();
        let writer = reopened.create_writer();
        assert!(reopened
            .kv_get_subjective(&writer, DbId::Subjective, b"layout")
            .unwrap()
            .is_some());
    }
    assert_eq!(
        std::fs::read_to_string(path.join("config")).unwrap(),
        "database-cache-policy = disabled\n"
    );
    assert_eq!(
        std::fs::read_to_string(path.join("node.log")).unwrap(),
        "existing node log\n"
    );
}

#[test]
fn prior_root_level_storage_layouts_are_refused_before_creating_state() {
    for marker in ["db", "psibase-storage-format", "roots", "segs"] {
        let scratch = Scratch::new("previous-layout");
        let path = scratch.join("node");
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join(marker), "preserved prior store\n").unwrap();
        assert_eq!(
            message(SharedDatabase::open(&path, &config(), OpenMode::Create)),
            "Database uses a previous storage layout; use a fresh chain directory"
        );
        assert!(!path.join("state").exists());
        assert_eq!(
            std::fs::read_to_string(path.join(marker)).unwrap(),
            "preserved prior store\n"
        );
    }
    let scratch = Scratch::new("small");
    assert_eq!(
        message(SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 24),
            OpenMode::Create
        )),
        "Requested database size is too small"
    );
}

#[test]
fn temporary_databases_clean_up_after_themselves() {
    let scratch = Scratch::new("temporary");
    let temporary;
    {
        let shared = SharedDatabase::open(scratch.path(), &config(), OpenMode::Temporary).unwrap();
        temporary = shared.directory();
        assert!(temporary.exists());
        let writer = shared.create_writer();
        let head = revision(&shared, &writer, block_id(1, 0), [0; 32], b"temporary");
        shared.set_head(&writer, head).unwrap();
        let db = Database::new(shared.clone(), shared.get_head());
        let _read = db.start_read().unwrap();
        assert_eq!(value(&db, DbId::Service), b"temporary");
    }
    assert!(
        !temporary.exists(),
        "the temporary database's directory was left behind"
    );
}

#[test]
fn prev_auth_services_holds_a_whole_native_tree() {
    let scratch = Scratch::new("prev-auth");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    let db = Database::new(shared.clone(), shared.empty_revision());
    let session = db.start_write(writer.clone()).unwrap();
    db.kv_put_raw(DbId::Native, b"code", b"one").unwrap();
    assert!(db.get_prev_auth_services().unwrap().is_none());
    let base = session.write_revision(&block_id(1, 0)).unwrap();
    assert!(db
        .get_base_revision()
        .root(DbId::Native)
        .ptr_eq(base.root(DbId::Native)));

    let session = db.start_write(writer.clone()).unwrap();
    db.kv_put_raw(DbId::Native, b"code", b"two").unwrap();
    db.set_prev_auth_services(Some(&db.get_base_revision()))
        .unwrap();
    let prev = db.get_prev_auth_services().unwrap().expect("set");
    {
        let reader = Database::new(shared.clone(), prev);
        let _read = reader.start_read().unwrap();
        assert_eq!(value_at(&reader, DbId::Native, b"code"), b"one");
    }
    assert_eq!(value_at(&db, DbId::PrevAuthServices, b"code"), b"one");
    assert_eq!(value_at(&db, DbId::Native, b"code"), b"two");
    // a write kept aside for it would not be seen by get_prev_auth_services
    db.kv_put_raw(DbId::PrevAuthServices, b"x", b"y").unwrap();
    assert_eq!(
        message(db.get_prev_auth_services()),
        "prevAuthServices has pending changes"
    );
    assert_eq!(
        message(db.set_prev_auth_services(None)),
        "prevAuthServices has pending changes"
    );
    drop(session);

    let session = db.start_write(writer.clone()).unwrap();
    db.set_prev_auth_services(Some(&db.get_base_revision()))
        .unwrap();
    let second = session.write_revision(&block_id(2, 0)).unwrap();
    let session = db.start_write(writer.clone()).unwrap();
    assert!(db.get_prev_auth_services().unwrap().is_some());
    db.set_prev_auth_services(None).unwrap();
    assert!(db.get_prev_auth_services().unwrap().is_none());
    drop(session);
    let reader = Database::new(shared.clone(), second);
    let _read = reader.start_read().unwrap();
    assert!(reader.get_prev_auth_services().unwrap().is_some());
}

#[test]
fn a_tree_built_by_an_owned_writer_is_adopted_into_the_block() {
    // gofractally/psibase#2311: the history index of a block is built in a
    // Database of its own on the same base revision, with a writer of its
    // own, while the block executes; the block adopts that tree and applies
    // its own few changes to `writeOnly` on top.
    let scratch = Scratch::new("adopt");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    let base = revision(&shared, &writer, block_id(1, 0), [0; 32], b"base");

    let block = Database::new(shared.clone(), base.clone());
    let session = block.start_write(writer.clone()).unwrap();
    block.defer_fold(DbId::WriteOnly).unwrap();
    block.kv_put_raw(DbId::WriteOnly, b"own", b"block").unwrap();
    block.kv_put_raw(DbId::Service, b"row", b"block").unwrap();
    assert_eq!(
        message(block.defer_fold(DbId::Service)),
        "deferFold comes before the first write"
    );

    let indexer = Database::new(shared.clone(), base.clone());
    indexer.set_owned_writer(DbId::WriteOnly, Some(shared.create_owned_writer().unwrap()));
    let indexing = indexer.start_write(writer.clone()).unwrap();
    for i in 0..100u32 {
        indexer
            .kv_put_raw(DbId::WriteOnly, &i.to_be_bytes(), b"indexed")
            .unwrap();
    }
    let index = indexer.get_modified_revision().unwrap();
    drop(indexing);

    // the trees handed out meanwhile hold the block's own changes all the same
    {
        let now = Database::new(shared.clone(), block.get_modified_revision().unwrap());
        let _read = now.start_read().unwrap();
        assert_eq!(value_at(&now, DbId::WriteOnly, b"own"), b"block");
        assert_eq!(
            value_at(&now, DbId::WriteOnly, &7u32.to_be_bytes()),
            b"<missing>"
        );
    }
    block.adopt_root(DbId::WriteOnly, &index).unwrap();
    assert_eq!(
        value_at(&block, DbId::WriteOnly, &7u32.to_be_bytes()),
        b"indexed"
    );
    assert_eq!(value_at(&block, DbId::WriteOnly, b"own"), b"block");
    let written = session.write_revision(&block_id(2, 0)).unwrap();
    let read = Database::new(shared.clone(), written);
    let _session = read.start_read().unwrap();
    assert_eq!(scan(&read, DbId::WriteOnly).len(), 101);
    assert_eq!(value_at(&read, DbId::WriteOnly, b"own"), b"block");
    assert_eq!(value_at(&read, DbId::Service, b"row"), b"block");
}

/// Service code epochs (gofractally/psibase#2402, `Database::code_epoch`):
/// two reads of the code tables at the same epoch, which is not 0, see the
/// same rows. What an open of a service found is remembered under it
/// (`execution_context.rs`), so an epoch that outlives a change of those
/// tables would be a wrong answer on every node that remembered. The C++
/// twin is "a code epoch ends with every write of the code tables that can
/// be seen" in `PsitriDatabaseTests.cpp`.
#[test]
fn a_code_epoch_ends_with_every_write_of_the_code_tables_that_can_be_seen() {
    // Keys of the two tables, a key of another table, and one too short to
    // name a table (which counts as one of the two).
    const CODE: &[u8] = &[0, 2, b'a'];
    const RECORD: &[u8] = &[0, 3, b'h'];
    const OTHER: &[u8] = &[0, 7, b'x'];
    const TINY: &[u8] = &[0];
    const NONE: &[u8] = &[0, 2, b'n'];
    let chain = DbId::Native;
    let local = DbId::NativeSubjective;
    type Write = Box<dyn Fn(&Database)>;
    fn is_new(seen: &mut Vec<u64>, e: u64) -> bool {
        let result = e != 0 && !seen.contains(&e);
        seen.push(e);
        result
    }

    // The chain's
    {
        let scratch = Scratch::new("code-epoch");
        let shared =
            SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
        let writer = shared.create_writer();
        let epoch_of = |r: &ConstRevisionPtr| {
            let db = Database::new(shared.clone(), r.clone());
            let _session = db.start_read().unwrap();
            db.code_epoch(chain)
        };
        // No session: no epoch (a read fails there, and goes on failing)
        {
            let db = Database::new(shared.clone(), shared.get_head());
            assert_eq!(db.code_epoch(chain), 0);
            assert_eq!(db.code_epoch(local), 0);
        }
        // A state of unknown origin has none; a state made of it has its own
        assert_eq!(epoch_of(&shared.empty_revision()), 0);
        let r1 = {
            let db = Database::new(shared.clone(), shared.empty_revision());
            let session = db.start_write(writer.clone()).unwrap();
            assert_eq!(db.code_epoch(chain), 0);
            db.kv_put_raw(chain, CODE, b"v1").unwrap();
            assert_eq!(db.code_epoch(chain), 0);
            session.write_revision(&block_id(1, 0)).unwrap()
        };
        let e1 = epoch_of(&r1);
        assert_ne!(e1, 0);
        assert_eq!(epoch_of(&r1), e1);

        // A block that writes other tables, other databases and the
        // node-local code tables keeps it
        let r2 = {
            let db = Database::new(shared.clone(), r1.clone());
            let session = db.start_write(writer.clone()).unwrap();
            assert_eq!(db.code_epoch(chain), e1);
            db.kv_put_raw(chain, OTHER, b"x").unwrap();
            db.kv_put_raw(DbId::Service, CODE, b"x").unwrap();
            db.kv_remove_raw(chain, OTHER).unwrap();
            db.checkout_subjective().unwrap();
            db.kv_put_raw(local, CODE, b"x").unwrap();
            db.abort_subjective().unwrap();
            assert_eq!(db.code_epoch(chain), e1);
            // (also as trees, and after its changes were made trees)
            assert_eq!(epoch_of(&db.get_modified_revision().unwrap()), e1);
            assert_eq!(db.code_epoch(chain), e1);
            session.write_revision(&block_id(2, 0)).unwrap()
        };
        assert_eq!(epoch_of(&r2), e1);

        // Each kind of write of the two tables ends it, for the session
        // from the write on and for the state the session makes
        let mut seen = vec![e1];
        let writes: Vec<Write> = vec![
            Box::new(move |db| db.kv_put_raw(chain, CODE, b"v2").unwrap()),
            Box::new(move |db| db.kv_put_raw(chain, CODE, b"v1").unwrap()), // the same value again
            Box::new(move |db| db.kv_put_raw(chain, RECORD, b"r").unwrap()),
            Box::new(move |db| db.kv_remove_raw(chain, CODE).unwrap()),
            Box::new(move |db| db.kv_remove_raw(chain, RECORD).unwrap()),
            Box::new(move |db| db.kv_remove_raw(chain, NONE).unwrap()), // of no row
            Box::new(move |db| db.kv_put_raw(chain, TINY, b"t").unwrap()),
        ];
        let mut n = 10;
        for write in &writes {
            let db = Database::new(shared.clone(), r2.clone());
            let session = db.start_write(writer.clone()).unwrap();
            assert_eq!(db.code_epoch(chain), e1);
            write(&db);
            assert_eq!(db.code_epoch(chain), 0);
            assert!(is_new(&mut seen, epoch_of(&db.get_modified_revision().unwrap())));
            assert_eq!(db.code_epoch(chain), 0);
            n += 1;
            let made = session.write_revision(&block_id(n, 0)).unwrap();
            assert!(is_new(&mut seen, epoch_of(&made)));
            // The state it was made on, and that one's base, keep theirs
            assert_eq!(epoch_of(&r2), e1);
            assert_eq!(epoch_of(&r1), e1);
        }

        // A write in a nested session that is rolled back: no epoch until
        // the top-level session ends, and the state it makes has a new one
        {
            let db = Database::new(shared.clone(), r2.clone());
            let session = db.start_write(writer.clone()).unwrap();
            {
                let _nested = db.start_write(writer.clone()).unwrap();
                assert_eq!(db.code_epoch(chain), e1);
                db.kv_put_raw(chain, CODE, b"v3").unwrap();
                assert_eq!(db.code_epoch(chain), 0);
            }
            assert_eq!(value_at(&db, chain, CODE), b"v1");
            assert_eq!(db.code_epoch(chain), 0);
            {
                let nested = db.start_write(writer.clone()).unwrap();
                assert_eq!(db.code_epoch(chain), 0);
                nested.commit().unwrap();
            }
            assert_eq!(db.code_epoch(chain), 0);
            n += 1;
            let made = session.write_revision(&block_id(n, 0)).unwrap();
            assert!(is_new(&mut seen, epoch_of(&made)));
        }
        // A top-level session that is rolled back: the next one on the same
        // database object reads at the base's again
        {
            let db = Database::new(shared.clone(), r2.clone());
            {
                let _session = db.start_write(writer.clone()).unwrap();
                db.kv_put_raw(chain, CODE, b"v3").unwrap();
                assert_eq!(db.code_epoch(chain), 0);
            }
            assert_eq!(db.code_epoch(chain), 0); // no session
            let _session = db.start_write(writer.clone()).unwrap();
            assert_eq!(db.code_epoch(chain), e1);
            assert_eq!(value_at(&db, chain, CODE), b"v1");
        }
        // Forks: two states made on one, of which one wrote code
        let a = {
            let db = Database::new(shared.clone(), r2.clone());
            let session = db.start_write(writer.clone()).unwrap();
            db.kv_put_raw(chain, CODE, b"fork").unwrap();
            session.write_revision(&block_id(30, 1)).unwrap()
        };
        let b = {
            let db = Database::new(shared.clone(), r2.clone());
            let session = db.start_write(writer.clone()).unwrap();
            put(&db, DbId::Service, b"fork");
            session.write_revision(&block_id(30, 2)).unwrap()
        };
        assert!(is_new(&mut seen, epoch_of(&a)));
        assert_eq!(epoch_of(&b), e1);
        // The tree of native replaced by another state's ends it; that of
        // another database does not
        {
            let db = Database::new(shared.clone(), r2.clone());
            let session = db.start_write(writer.clone()).unwrap();
            db.defer_fold(DbId::WriteOnly).unwrap();
            db.adopt_root(DbId::WriteOnly, &a).unwrap();
            assert_eq!(db.code_epoch(chain), e1);
            assert_eq!(epoch_of(&session.write_revision(&block_id(40, 0)).unwrap()), e1);
        }
        {
            let db = Database::new(shared.clone(), r2.clone());
            let session = db.start_write(writer.clone()).unwrap();
            db.defer_fold(chain).unwrap();
            assert_eq!(db.code_epoch(chain), e1);
            db.adopt_root(chain, &a).unwrap();
            assert_eq!(db.code_epoch(chain), 0);
            assert_eq!(value_at(&db, chain, CODE), b"fork");
            assert!(is_new(&mut seen, epoch_of(&db.get_modified_revision().unwrap())));
            let made = session.write_revision(&block_id(41, 0)).unwrap();
            assert!(is_new(&mut seen, epoch_of(&made)));
        }
        // A revision read from the store has an epoch of its own each time
        shared.set_head(&writer, b.clone()).unwrap();
        for _ in 0..2 {
            let loaded = shared.get_revision(&writer, &block_id(30, 2)).unwrap().unwrap();
            assert!(is_new(&mut seen, epoch_of(&loaded)));
        }
        // The head as another thread takes it (its own handles of the same
        // trees) has the head's epoch
        let handle = shared.share();
        let elsewhere = std::thread::spawn(move || {
            let shared = handle.attach().unwrap();
            let db = Database::new(shared.clone(), shared.get_head());
            let _session = db.start_read().unwrap();
            db.code_epoch(DbId::Native)
        })
        .join()
        .unwrap();
        assert_eq!(elsewhere, e1);
        // The auth services' tree, handed out as a revision, has none
        {
            let db = Database::new(shared.clone(), b.clone());
            let _session = db.start_write(writer.clone()).unwrap();
            db.set_prev_auth_services(Some(&a)).unwrap();
            let auth = db.get_prev_auth_services().unwrap().unwrap();
            assert_eq!(epoch_of(&auth), 0);
            assert_eq!(db.code_epoch(chain), e1);
        }
    }

    // The node's
    {
        let scratch = Scratch::new("code-epoch-local");
        let shared =
            SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
        let writer = shared.create_writer();
        let db = Database::new(shared.clone(), shared.empty_revision());
        let _session = db.start_write(writer.clone()).unwrap();
        let e1 = db.code_epoch(local);
        assert_ne!(e1, 0);
        assert_eq!(db.code_epoch(local), e1);
        let mut seen = vec![e1];
        // Sections and direct writes that write no key of the two tables
        // of nativeSubjective keep it
        db.checkout_subjective().unwrap();
        assert_eq!(db.code_epoch(local), e1);
        db.kv_put_raw(local, OTHER, b"x").unwrap();
        db.kv_put_raw(DbId::Subjective, CODE, b"x").unwrap();
        db.kv_put_raw(DbId::NativeSession, CODE, b"x").unwrap();
        assert_eq!(db.code_epoch(local), e1);
        assert!(db.commit_subjective().unwrap());
        assert_eq!(db.code_epoch(local), e1);
        shared.kv_put_subjective(&writer, local, OTHER, b"y").unwrap();
        shared.kv_put_subjective(&writer, DbId::Subjective, CODE, b"y").unwrap();
        shared.kv_remove_subjective(&writer, local, OTHER).unwrap();
        assert_eq!(db.code_epoch(local), e1);

        // A section that writes one has none from the write on; what it
        // publishes has a new one
        let mut e = e1;
        let writes: Vec<Write> = vec![
            Box::new(move |db| db.kv_put_raw(local, CODE, b"v1").unwrap()),
            Box::new(move |db| db.kv_put_raw(local, CODE, b"v1").unwrap()),
            Box::new(move |db| db.kv_put_raw(local, RECORD, b"r").unwrap()),
            Box::new(move |db| db.kv_remove_raw(local, CODE).unwrap()),
            Box::new(move |db| db.kv_remove_raw(local, RECORD).unwrap()),
            Box::new(move |db| db.kv_put_raw(local, TINY, b"t").unwrap()),
        ];
        for write in &writes {
            db.checkout_subjective().unwrap();
            assert_eq!(db.code_epoch(local), e);
            db.checkout_subjective().unwrap(); // nested
            write(&db);
            assert_eq!(db.code_epoch(local), 0);
            assert!(db.commit_subjective().unwrap());
            assert_eq!(db.code_epoch(local), 0);
            assert!(db.commit_subjective().unwrap());
            e = db.code_epoch(local);
            assert!(is_new(&mut seen, e));
        }
        // Abandoned: the epoch published stays, at the section's end
        db.checkout_subjective().unwrap();
        db.kv_put_raw(local, CODE, b"v2").unwrap();
        assert_eq!(db.code_epoch(local), 0);
        db.abort_subjective().unwrap();
        assert_eq!(db.code_epoch(local), e);
        // The write abandoned in a nested level: none until the section ends
        db.checkout_subjective().unwrap();
        db.checkout_subjective().unwrap();
        db.kv_put_raw(local, CODE, b"v2").unwrap();
        db.abort_subjective().unwrap();
        assert_eq!(db.code_epoch(local), 0);
        db.kv_put_raw(local, OTHER, b"x").unwrap();
        assert!(db.commit_subjective().unwrap());
        // (what was published had a write of the tables in its section: a
        // new epoch, although the rows are the same)
        e = db.code_epoch(local);
        assert!(is_new(&mut seen, e));
        // A section on empty databases has none and publishes nothing
        db.checkout_empty_subjective().unwrap();
        assert_eq!(db.code_epoch(local), 0);
        db.abort_subjective().unwrap();
        assert_eq!(db.code_epoch(local), e);
        // Direct writes of the two tables
        shared.kv_put_subjective(&writer, local, CODE, b"d").unwrap();
        assert!(is_new(&mut seen, db.code_epoch(local)));
        shared.kv_remove_subjective(&writer, local, CODE).unwrap();
        assert!(is_new(&mut seen, db.code_epoch(local)));
        let row = |key: &[u8]| SubjectiveWrite {
            key: key.to_vec(),
            value: Some(b"x".to_vec()),
        };
        e = db.code_epoch(local);
        shared.kv_write_subjective(&writer, local, &[row(OTHER)]).unwrap();
        assert_eq!(db.code_epoch(local), e);
        shared
            .kv_write_subjective(&writer, local, &[row(OTHER), row(RECORD)])
            .unwrap();
        assert!(is_new(&mut seen, db.code_epoch(local)));
        // Another database object sees the same epoch, and so does another
        // thread, before and after a publication; a section started before
        // a publication keeps what it started on
        e = db.code_epoch(local);
        let other = Database::new(shared.clone(), shared.empty_revision());
        let _read = other.start_read().unwrap();
        assert_eq!(other.code_epoch(local), e);
        other.checkout_subjective().unwrap(); // no write session: no lock, a snapshot
        use std::sync::mpsc::channel;
        let (to_thread, from_node) = channel::<()>();
        let (to_node, from_thread) = channel::<(u64, Vec<u8>)>();
        let handle = shared.share();
        let thread = std::thread::spawn(move || {
            let shared = handle.attach().unwrap();
            let db = Database::new(shared.clone(), shared.empty_revision());
            let _session = db.start_read().unwrap();
            let look = || {
                (
                    db.code_epoch(DbId::NativeSubjective),
                    value_at(&db, DbId::NativeSubjective, CODE),
                )
            };
            to_node.send(look()).unwrap();
            from_node.recv().unwrap();
            to_node.send(look()).unwrap();
        });
        assert_eq!(from_thread.recv().unwrap(), (e, b"<missing>".to_vec()));
        shared.kv_put_subjective(&writer, local, CODE, b"node").unwrap();
        to_thread.send(()).unwrap();
        let after = db.code_epoch(local);
        assert!(is_new(&mut seen, after));
        assert_eq!(from_thread.recv().unwrap(), (after, b"node".to_vec()));
        thread.join().unwrap();
        assert_eq!(other.code_epoch(local), e);
        assert_eq!(value_at(&other, local, CODE), b"<missing>");
        other.abort_subjective().unwrap();
        assert_eq!(other.code_epoch(local), after);
        assert_eq!(value_at(&other, local, CODE), b"node");
        // A copy of the database is published on its own
        let copy = shared.clone_database();
        let fourth = Database::new(copy.clone(), copy.empty_revision());
        let _s4 = fourth.start_read().unwrap();
        assert!(is_new(&mut seen, fourth.code_epoch(local)));
    }
}
