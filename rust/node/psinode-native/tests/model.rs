//! Acceptance 3: the database layer against a model.
//!
//! Random sequences of block-like sessions: start from the head, from an
//! older revision (a fork) or from nothing; writes and removes in every
//! chain database, kept aside; nested sessions (the savepoints of
//! speculative transactions) that are kept or rolled back; sections on the
//! node-local databases with their own nesting; the `temporary` database;
//! direct node-local writes; `prevAuthServices`; the session as trees while
//! it is open (which folds the changes under open nested sessions); the
//! block written as a revision or abandoned; the head moved; old revisions
//! dropped (`removeRevisions`, with saved snapshots); the store closed and
//! opened again. Every read is compared with maps.
//!
//! There are no sequential (event) databases to model: at this commit
//! `emitEvent` counts events in the block context and hands them to the UI
//! event ring; nothing of an event reaches a database (see NOTES.md).

mod common;
use common::*;
use psibase::{BlockInfo, Checksum256, DbId, StatusRow};
use psinode_native::db::*;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::collections::BTreeMap;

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

type Chain = [Map; 6];
type Local = [Map; 4];

#[derive(Default)]
struct Model {
    /// The revisions the store holds by block id.
    revisions: BTreeMap<Checksum256, Chain>,
    parents: BTreeMap<Checksum256, Checksum256>,
    head: Chain,
    head_id: Checksum256,
    /// The node-local databases as published.
    local: Local,
    /// Every id a revision was ever written for.
    ever: Vec<Checksum256>,
}

fn number(id: &Checksum256) -> u32 {
    u32::from_be_bytes(id[..4].try_into().unwrap())
}

fn status(previous: Checksum256, id: Checksum256) -> StatusRow {
    let mut head = BlockInfo::default();
    head.header.previous = previous;
    head.header.blockNum = number(&id);
    head.blockId = id;
    StatusRow {
        debug: None,
        chainId: [0; 32].into(),
        current: Default::default(),
        head: Some(head),
        consensus: Default::default(),
    }
}

impl Model {
    /// `SharedDatabase::removeRevisions` on maps. The head's entry stays
    /// whatever the rules say (v2 layout: the head is the entry the head's
    /// key names, not a copy of its own).
    fn remove_revisions(&mut self, irreversible: &Checksum256) {
        let ids: Vec<Checksum256> = self.revisions.keys().copied().collect();
        let mut has_irreversible = false;
        let mut rest = ids.len();
        for (i, id) in ids.iter().enumerate() {
            if id[..4] > irreversible[..4] {
                rest = i;
                break;
            }
            if id == irreversible {
                has_irreversible = true;
            } else if *id != self.head_id
                && !self.local[1].contains_key(&psio::to_key(&psibase::snapshot_key(id)))
            {
                self.revisions.remove(id);
            }
        }
        if has_irreversible {
            for id in &ids[rest..] {
                if *id != self.head_id && !self.revisions.contains_key(&self.parents[id]) {
                    self.revisions.remove(id);
                }
            }
        }
    }
}

struct Run {
    rng: Rng,
    model: Model,
    operations: u64,
    reads: u64,
    blocks: u64,
    written: u64,
    abandoned: u64,
    forks: u64,
    reopened: u64,
    pruned: u64,
    rolled_back: u64,
    sections: u64,
    store_bytes: u64,
}

fn config() -> DatabaseConfig {
    DatabaseConfig::with_sizes(1 << 27)
}

impl Run {
    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.rng.below(from.len() as u64) as usize]
    }

    /// Everything the store holds, against the model.
    fn check_store(&mut self, shared: &SharedDatabase, writer: &WriterPtr, what: &str) {
        {
            let db = Database::new(shared.clone(), shared.get_head());
            let _read = db.start_read().unwrap();
            for (i, id) in CHAIN.into_iter().enumerate() {
                self.reads += check_scan(&db, id, &self.model.head[i], what);
            }
            for (i, id) in INDEPENDENT.into_iter().enumerate() {
                self.reads += check_scan(&db, id, &self.model.local[i], what);
            }
        }
        for id in &self.model.ever {
            let found = shared.get_revision(writer, id).unwrap();
            assert_eq!(
                found.is_some(),
                self.model.revisions.contains_key(id),
                "{what}: revision {id:x?}"
            );
            self.reads += 1;
        }
    }

    fn block(&mut self, shared: &SharedDatabase, writer: &WriterPtr, what: &str) {
        self.blocks += 1;
        // Where the block starts from.
        let (base, mut work, parent) = match self.rng.below(100) {
            0..=64 => (
                shared.get_head(),
                self.model.head.clone(),
                self.model.head_id,
            ),
            65..=94 if !self.model.revisions.is_empty() => {
                let ids: Vec<_> = self.model.revisions.keys().copied().collect();
                let id = self.pick(&ids);
                self.forks += 1;
                let revision = shared
                    .get_revision(writer, &id)
                    .unwrap()
                    .expect("a stored revision");
                (revision, self.model.revisions[&id].clone(), id)
            }
            _ => (shared.empty_revision(), Chain::default(), [0; 32].into()),
        };
        let base_native = work[DbId::Native as usize].clone();
        let mut id = [0u8; 32];
        id[..4].copy_from_slice(&(number(&parent) + 1).to_be_bytes());
        for chunk in id[4..].chunks_mut(8) {
            let bytes = self.rng.next().to_le_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }

        let db = Database::new(shared.clone(), base.clone());
        let mut sessions = vec![db.start_write(writer.clone()).unwrap()];
        // The session's state under each open nested session.
        let mut frames: Vec<Chain> = Vec::new();
        let mut temporary = Map::new();
        // An open section: what the node-local databases and `temporary`
        // are at each level; [0] is what the section started from.
        let mut section: Vec<(Local, Map)> = Vec::new();

        let steps = 4 + self.rng.below(60);
        for step in 0..steps {
            let what = format!("{what} step {step}");
            self.operations += 1;
            let writable = [
                DbId::Service,
                DbId::WriteOnly,
                DbId::Native,
                DbId::BlockLog,
                DbId::BlockProof,
            ];
            match self.rng.below(100) {
                0..=27 => {
                    let (id, key, value) = (self.pick(&writable), self.rng.key(), self.rng.value());
                    db.kv_put_raw(id, &key, &value).unwrap();
                    work[id as usize].insert(key, value);
                }
                28..=38 => {
                    let (id, key) = (self.pick(&writable), self.rng.key());
                    db.kv_remove_raw(id, &key).unwrap();
                    work[id as usize].remove(&key);
                }
                39..=44 => {
                    if sessions.len() < 5 {
                        sessions.push(db.start_write(writer.clone()).unwrap());
                        frames.push(work.clone());
                    }
                }
                45..=48 => {
                    if sessions.len() > 1 {
                        sessions.pop().unwrap().commit().unwrap();
                        frames.pop();
                    }
                }
                49..=52 => {
                    if sessions.len() > 1 {
                        drop(sessions.pop());
                        work = frames.pop().unwrap();
                        self.rolled_back += 1;
                    }
                }
                53..=70 => {
                    let (id, key, m) = (
                        self.pick(&CHAIN),
                        self.rng.key(),
                        self.rng.below(4) as usize,
                    );
                    self.reads += check_at(&db, id, &work[id as usize], &key, m, &what);
                }
                71..=72 => {
                    let id = self.pick(&CHAIN);
                    self.reads += check_scan(&db, id, &work[id as usize], &what);
                }
                73..=75 => {
                    // The session as trees, while it is open: folds what is
                    // kept aside, under every open nested session.
                    let now = db.get_modified_revision().unwrap();
                    let reader = Database::new(shared.clone(), now);
                    let _read = reader.start_read().unwrap();
                    let id = self.pick(&CHAIN);
                    self.reads += check_scan(&reader, id, &work[id as usize], &what);
                }
                76..=77 => {
                    // prevAuthServices is only ever replaced whole
                    if self.rng.chance(60) {
                        db.set_prev_auth_services(Some(&base)).unwrap();
                        work[DbId::PrevAuthServices as usize] = base_native.clone();
                    } else {
                        db.set_prev_auth_services(None).unwrap();
                        work[DbId::PrevAuthServices as usize].clear();
                    }
                    let expected = !work[DbId::PrevAuthServices as usize].is_empty();
                    assert_eq!(
                        db.get_prev_auth_services().unwrap().is_some(),
                        expected,
                        "{what}"
                    );
                }
                78..=80 => {
                    // `temporary` outside a section, or inside one
                    let (key, value) = (self.rng.key(), self.rng.value());
                    db.kv_put_raw(DbId::Temporary, &key, &value).unwrap();
                    match section.last_mut() {
                        Some(top) => top.1.insert(key, value),
                        None => temporary.insert(key, value),
                    };
                }
                81 => {
                    if section.is_empty() {
                        if self.rng.chance(30) {
                            db.clear_temporary().unwrap();
                            temporary.clear();
                        }
                    } else {
                        assert!(db.clear_temporary().is_err(), "{what}");
                    }
                }
                82..=83 => {
                    // native code writing one node-local row directly
                    let (id, key, value) =
                        (self.pick(&INDEPENDENT), self.rng.key(), self.rng.value());
                    let remove = self.rng.chance(30);
                    let result = if remove {
                        shared.kv_remove_subjective(writer, id, &key)
                    } else {
                        shared.kv_put_subjective(writer, id, &key, &value)
                    };
                    if section.is_empty() {
                        result.unwrap();
                        let map = &mut self.model.local[id as usize - 64];
                        if remove {
                            map.remove(&key);
                        } else {
                            map.insert(key, value);
                        }
                    } else {
                        // inside a section that would wait for itself
                        assert!(result.is_err(), "{what}");
                    }
                }
                84..=86 => {
                    // open a section, or nest one
                    if section.len() < 5 {
                        db.checkout_subjective().unwrap();
                        if section.is_empty() {
                            section.push((self.model.local.clone(), temporary.clone()));
                            self.sections += 1;
                        }
                        section.push(section.last().unwrap().clone());
                    }
                }
                87..=92 => {
                    let (id, key, value) =
                        (self.pick(&INDEPENDENT), self.rng.key(), self.rng.value());
                    let remove = self.rng.chance(30);
                    let result = if remove {
                        db.kv_remove_raw(id, &key)
                    } else {
                        db.kv_put_raw(id, &key, &value)
                    };
                    match section.last_mut() {
                        None => assert!(
                            result.is_err(),
                            "{what}: a node-local write outside a section"
                        ),
                        Some(top) => {
                            result.unwrap();
                            if remove {
                                top.0[id as usize - 64].remove(&key);
                            } else {
                                top.0[id as usize - 64].insert(key, value);
                            }
                        }
                    }
                }
                93..=94 => {
                    if section.is_empty() {
                        assert!(db.commit_subjective().is_err(), "{what}");
                    } else {
                        assert!(db.commit_subjective().unwrap());
                        let top = section.pop().unwrap();
                        if section.len() > 1 {
                            *section.last_mut().unwrap() = top;
                        } else {
                            section.clear();
                            self.model.local = top.0;
                            temporary = top.1;
                        }
                    }
                }
                95 => {
                    if section.is_empty() {
                        assert!(db.abort_subjective().is_err(), "{what}");
                    } else {
                        db.abort_subjective().unwrap();
                        section.pop();
                        if section.len() == 1 {
                            section.clear();
                        }
                    }
                }
                _ => {
                    // node-local reads: the section's view, or what is published
                    let key = self.rng.key();
                    let m = self.rng.below(3) as usize;
                    let (local, temp) = match section.last() {
                        Some(top) => (&top.0, &top.1),
                        None => (&self.model.local, &temporary),
                    };
                    let which = self.rng.below(5) as usize;
                    if which < 4 {
                        self.reads +=
                            check_at(&db, INDEPENDENT[which], &local[which], &key, m, &what);
                        if self.rng.chance(10) {
                            self.reads += check_scan(&db, INDEPENDENT[which], &local[which], &what);
                        }
                    } else {
                        self.reads += check_at(&db, DbId::Temporary, temp, &key, m, &what);
                        if self.rng.chance(10) {
                            self.reads += check_scan(&db, DbId::Temporary, temp, &what);
                        }
                    }
                }
            }
        }

        // The context ends: what is left of a section is abandoned.
        if !section.is_empty() {
            db.restore_subjective(0).unwrap();
            section.clear();
        }
        // Each open nested session is kept or rolled back.
        while sessions.len() > 1 {
            let session = sessions.pop().unwrap();
            let before = frames.pop().unwrap();
            if self.rng.chance(50) {
                session.commit().unwrap();
            } else {
                drop(session);
                work = before;
                self.rolled_back += 1;
            }
        }
        let outer = sessions.pop().unwrap();
        if self.rng.chance(25) {
            // A speculative execution, or a block that failed: nothing of it
            // reaches the store.
            drop(outer);
            self.abandoned += 1;
            assert!(shared.get_revision(writer, &id.into()).unwrap().is_none());
            return;
        }
        let row = status(parent, id.into());
        db.kv_put(StatusRow::DB, &psibase::status_key(), &row)
            .unwrap();
        work[DbId::Native as usize]
            .insert(psio::to_key(&psibase::status_key()), psio::to_pssz(&row));
        let revision = outer.write_revision(&id.into()).unwrap();
        assert!(std::sync::Arc::ptr_eq(&revision, &db.get_base_revision()));
        self.written += 1;
        self.model.ever.push(id.into());
        self.model.parents.insert(id.into(), parent);
        if self.rng.chance(65) {
            shared.set_head(writer, revision).unwrap();
            self.model.head = work.clone();
            self.model.head_id = id.into();
        }
        self.model.revisions.insert(id.into(), work);
    }

    fn read_a_revision(&mut self, shared: &SharedDatabase, writer: &WriterPtr, what: &str) {
        let ids: Vec<_> = self.model.revisions.keys().copied().collect();
        if ids.is_empty() {
            return;
        }
        let id = self.pick(&ids);
        let revision = shared
            .get_revision(writer, &id)
            .unwrap()
            .expect("a stored revision");
        let db = Database::new(shared.clone(), revision);
        let read = db.start_read().unwrap();
        let which = self.pick(&CHAIN);
        self.reads += check_scan(&db, which, &self.model.revisions[&id][which as usize], what);
        for _ in 0..8 {
            let (key, m) = (self.rng.key(), self.rng.below(4) as usize);
            self.reads += check_at(
                &db,
                which,
                &self.model.revisions[&id][which as usize],
                &key,
                m,
                what,
            );
        }
        read.commit().unwrap();
        self.operations += 1;
    }

    fn prune(&mut self, shared: &SharedDatabase, writer: &WriterPtr, what: &str) {
        let ids: Vec<_> = self.model.revisions.keys().copied().collect();
        if ids.is_empty() {
            return;
        }
        // A block someone saved a snapshot of is kept.
        if self.rng.chance(40) {
            let saved = self.pick(&ids);
            let key = psio::to_key(&psibase::snapshot_key(&saved));
            shared
                .kv_put_subjective(writer, DbId::NativeSubjective, &key, b"snapshot")
                .unwrap();
            self.model.local[1].insert(key, b"snapshot".to_vec());
        }
        // Usually a block the store has, low in the chain; sometimes one it
        // does not have.
        let mut irreversible = ids[self.rng.below(ids.len().div_ceil(2) as u64) as usize];
        if self.rng.chance(15) {
            irreversible[31] ^= 1;
        }
        shared.remove_revisions(writer, &irreversible).unwrap();
        self.model.remove_revisions(&irreversible);
        self.pruned += 1;
        self.operations += 1;
        self.check_store(shared, writer, what);
    }
}

fn run(seed: u64, target: u64) -> Run {
    let scratch = Scratch::new("model");
    let node = scratch.join("node");
    let mut run = Run {
        rng: Rng(seed),
        model: Model::default(),
        operations: 0,
        reads: 0,
        blocks: 0,
        written: 0,
        abandoned: 0,
        forks: 0,
        reopened: 0,
        pruned: 0,
        rolled_back: 0,
        sections: 0,
        store_bytes: 0,
    };
    let mut mode = OpenMode::CreateNew;
    while run.operations < target {
        let shared = SharedDatabase::open(&node, &config(), mode).unwrap();
        mode = OpenMode::ReadWrite;
        let writer = shared.create_writer();
        // What does not outlive the process: the session databases.
        run.model.local[2].clear();
        run.model.local[3].clear();
        let what = format!("seed {seed} open {}", run.reopened);
        run.check_store(&shared, &writer, &what);
        let blocks = 20 + run.rng.below(120);
        for block in 0..blocks {
            let what = format!("seed {seed} open {} block {block}", run.reopened);
            run.block(&shared, &writer, &what);
            match run.rng.below(40) {
                0 => run.prune(&shared, &writer, &what),
                1..=4 => run.read_a_revision(&shared, &writer, &what),
                _ => {}
            }
            if run.operations >= target {
                break;
            }
        }
        run.check_store(&shared, &writer, &what);
        run.store_bytes = shared.storage_usage().size_bytes;
        run.reopened += 1;
    }
    run
}

#[test]
fn the_database_layer_agrees_with_a_model() {
    let mut operations = 0;
    let mut reads = 0;
    for seed in [11, 12, 13, 14, 0x5eed] {
        let r = run(seed, 22_000);
        eprintln!(
            "seed {seed}: {} operations in {} blocks ({} written, {} abandoned, {} from an older revision), \
             {} nested sessions rolled back, {} sections, {} prunings, {} reopenings, {} revisions kept of {}, {} reads compared; the store is {} MiB",
            r.operations, r.blocks, r.written, r.abandoned, r.forks, r.rolled_back, r.sections, r.pruned,
            r.reopened, r.model.revisions.len(), r.model.ever.len(), r.reads,
            r.store_bytes >> 20
        );
        assert!(r.written > 100 && r.abandoned > 20 && r.forks > 20 && r.rolled_back > 50);
        assert!(r.pruned > 2 && r.reopened > 1 && r.sections > 50);
        operations += r.operations;
        reads += r.reads;
    }
    assert!(operations >= 100_000);
    eprintln!("database model: 5 seeds, {operations} operations, {reads} reads compared");
}
