//! The memory engine (`memory.rs`) against the persistent store on the same
//! data: `session` and `nativeSession` were trees of the store, and the
//! services' seeks must get from the memory engine what they got from a
//! tree: `get`, the first key `>=`, the last key `<`, the last key with a
//! prefix, and iteration in both directions; on what is published, and
//! inside a transaction through its changes, with nested marks.

mod common;
use adb::{AbortableTransaction, KvDatabase, KvTransaction, KvWriteSession, KvWriter};
use common::{Rng, Scratch};
use psinode_storage::memory::{self, MemDatabase, Seek};
use psinode_storage::*;

type Found = Option<(Vec<u8>, Vec<u8>)>;

fn own(found: Option<(&[u8], &[u8])>) -> Found {
    found.map(|(k, v)| (k.to_vec(), v.to_vec()))
}

/// The store's answer.
fn tree(
    session: &ReadSession,
    root: &SharedRoot,
    delta: Option<&Delta>,
    kind: Seek,
    key: &[u8],
) -> Found {
    let (mut k, mut v) = (Vec::new(), Vec::new());
    let found = match (delta, kind) {
        (Some(d), Seek::Lower(n)) => {
            session.get_greater_equal_through(root, d, key, n, Some(&mut k), Some(&mut v), None)
        }
        (Some(d), Seek::Less(n)) => {
            session.get_less_than_through(root, d, key, n, Some(&mut k), Some(&mut v), None)
        }
        (Some(d), Seek::Max) => {
            session.get_max_through(root, d, key, Some(&mut k), Some(&mut v), None)
        }
        (None, Seek::Lower(n)) => {
            session.get_greater_equal(root, key, n, Some(&mut k), Some(&mut v), None)
        }
        (None, Seek::Less(n)) => {
            session.get_less_than(root, key, n, Some(&mut k), Some(&mut v), None)
        }
        (None, Seek::Max) => session.get_max(root, key, Some(&mut k), Some(&mut v), None),
    }
    .unwrap();
    found.then_some((k, v))
}
fn tree_get(
    session: &ReadSession,
    root: &SharedRoot,
    delta: Option<&Delta>,
    key: &[u8],
) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    match delta {
        Some(d) => session.get_through(root, d, key, Some(&mut v)),
        None => session.get_into(root, key, Some(&mut v), None),
    }
    .unwrap()
    .then_some(v)
}

/// The three seeks of `key`, the first two with some number of its bytes to
/// agree on (now and then one more than it has: nothing).
fn kinds(rng: &mut Rng, key: &[u8]) -> [Seek; 3] {
    let mut size = || {
        let more = if rng.below(16) == 0 { 2 } else { 1 };
        rng.below(key.len() as u64 + more) as usize
    };
    [Seek::Lower(size()), Seek::Less(size()), Seek::Max]
}

fn probes(rng: &mut Rng) -> Vec<Vec<u8>> {
    let mut keys: Vec<Vec<u8>> = (0..24).map(|_| rng.key()).collect();
    keys.extend([
        vec![],
        vec![0],
        vec![0xff],
        vec![0xff, 0xff],
        vec![0xff, 0xff, 0xff, 0xff, 0xff],
    ]);
    keys
}

#[test]
fn seeks_in_memory_get_what_the_same_seeks_got_from_a_tree_of_the_store() {
    let scratch = Scratch::new("memory-model");
    let db = Database::open(
        &scratch.join("db"),
        &DatabaseConfig::with_sizes(1 << 27),
        OpenMode::CreateNew,
    )
    .unwrap();
    let writer = db.start_write_session();
    let mem = MemDatabase::new(1);
    let mem_writer = mem.start_write_session().unwrap();
    let mem_reader = mem.start_read_session().unwrap();
    let mut compared = 0u64;

    for seed in 1..=6u64 {
        let mut rng = Rng(seed);
        let mut root = SharedRoot::null();
        // what is published in memory starts empty for each seed
        let mut clear = mem_writer.start_transaction(0).unwrap();
        for key in mem_reader
            .view(0, |m| m.keys().cloned().collect::<Vec<_>>())
            .unwrap()
        {
            clear.remove(&key).unwrap();
        }
        clear.commit().unwrap();

        for round in 0..40 {
            let what = format!("seed {seed} round {round}");
            // A transaction: writes with nested marks, some rolled back; the
            // store's side is a delta over the tree with the same marks.
            let mut tx = mem_writer.start_transaction(0).unwrap();
            let mut delta = Delta::new();
            let mut marks: Vec<(memory::Mark, Mark)> = Vec::new();
            for _ in 0..rng.below(30) {
                match rng.below(10) {
                    0..=4 => {
                        let (k, v) = (rng.key(), rng.value());
                        tx.upsert(&k, &v).unwrap();
                        delta.put(&k, &v).unwrap();
                    }
                    5..=6 => {
                        let k = rng.key();
                        let present = tree_get(&writer, &root, Some(&delta), &k).is_some();
                        assert_eq!(
                            tx.remove(&k).unwrap(),
                            if present { 0 } else { -1 },
                            "{what}: remove {k:x?}"
                        );
                        delta.erase(&k);
                    }
                    7 => marks.push((tx.mark(), delta.save())),
                    8 => {
                        // abandon the innermost open section
                        if let Some((m, d)) = marks.pop() {
                            tx.rollback(m);
                            delta.restore(&d);
                        }
                    }
                    _ => {
                        // keep it
                        marks.pop();
                    }
                }
                // inside the transaction, through its changes
                for key in probes(&mut rng) {
                    assert_eq!(
                        tx.get(&key).unwrap(),
                        tree_get(&writer, &root, Some(&delta), &key),
                        "{what}: get {key:x?}"
                    );
                    for kind in kinds(&mut rng, &key) {
                        let got = tx
                            .view(|base, changes| own(memory::seek(base, &[changes], &key, kind)));
                        assert_eq!(
                            got,
                            tree(&writer, &root, Some(&delta), kind, &key),
                            "{what}: {kind:?} {key:x?} in the transaction"
                        );
                        compared += 1;
                    }
                }
            }
            if rng.below(4) == 0 {
                tx.abort().unwrap();
            } else {
                tx.commit().unwrap();
                writer.apply(&mut root, &delta, None).unwrap();
            }
            // what is published
            for key in probes(&mut rng) {
                assert_eq!(
                    mem_reader
                        .view(0, |m| m.get(key.as_slice()).cloned())
                        .unwrap(),
                    tree_get(&writer, &root, None, &key),
                    "{what}: published get {key:x?}"
                );
                for kind in kinds(&mut rng, &key) {
                    let got = mem_reader
                        .view(0, |m| own(memory::seek(m, &[], &key, kind)))
                        .unwrap();
                    assert_eq!(
                        got,
                        tree(&writer, &root, None, kind, &key),
                        "{what}: published {kind:?} {key:x?}"
                    );
                    compared += 1;
                }
            }
            // prefix iteration the way the node does it (the next key in
            // order is the key with a zero byte appended), both stores
            let (mut key, mut rows_mem, mut rows_tree) = (Vec::new(), Vec::new(), Vec::new());
            while let Some((k, v)) = mem_reader
                .view(0, |m| own(memory::seek(m, &[], &key, Seek::Lower(0))))
                .unwrap()
            {
                key = k.clone();
                key.push(0);
                rows_mem.push((k, v));
            }
            key.clear();
            while let Some((k, v)) = tree(&writer, &root, None, Seek::Lower(0), &key) {
                key = k.clone();
                key.push(0);
                rows_tree.push((k, v));
            }
            assert_eq!(rows_mem, rows_tree, "{what}: iteration");
        }
    }
    assert!(compared > 100_000, "{compared}");
}
