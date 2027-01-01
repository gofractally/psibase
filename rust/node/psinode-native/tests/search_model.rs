//! "ordered searches agree with a plain model through removals kept aside"
//! of `libraries/psibase/native/tests/PsitriDatabaseTests.cpp`, and what the
//! removals in a search's way cost.
//!
//! The search for the first row at or after a key, for the last row before
//! one and for the last row of a prefix, with every length of matched
//! prefix, against a `BTreeMap`: a seeded stream of puts, removals, takes
//! from either end of a prefix (the search for the row there and its
//! removal, over and over: a run of removals in front of the next search),
//! whole prefixes removed, nested sessions that commit or are abandoned,
//! folds while they are open, and blocks that are written or abandoned.
//! Seven databases at once, three of them in one tree: there the keys of one
//! database follow those of another, as a service's rows follow another's.
//! The others are a tree each: writeOnly and the three events databases.
//!
//! The stream runs four times: as the node has it, where a search that
//! stepped over removals is remembered once it went far (`storage::Walked`);
//! with every search remembered; with every search remembered and room for
//! two stretches a tree, so that they are dropped and made all the time; and
//! with every search remembered and the changes of a tree folded into it
//! early, at 1,500 bytes of them and not at 256 MiB (the fold in a put, which
//! the others never reach: theirs is the fold of a revision asked for).
//!
//! One `Database` for all the blocks of a pass: a block that is written
//! leaves it on the new state, one that is abandoned on the old one, and
//! nothing a block's searches remembered may outlive the block. (What is
//! remembered is the `Database`'s, for the length of its write session.)
//!
//! What no stream reaches is in
//! `a_tree_replaced_or_edited_in_place_takes_what_its_searches_remembered_with_it`:
//! a tree adopted, the light tree's rows replaced, keys longer than a tree
//! takes, and what is remembered with the node's own limits.
//!
//! A search may answer nothing but what the model answers. What it costs to
//! step over removals is not that test's business: the test that prints it
//! is `what_removed_rows_cost_a_search` (ignored; `--ignored --nocapture`).
//!
//! It is here and not in `psinode-storage` because sessions that nest, the
//! fold under them, blocks and the databases that share a tree are the
//! `Database`'s: the storage crate has the cursor alone.
//!
//! `PSIBASE_SEARCH_MODEL_SEED` and `PSIBASE_SEARCH_MODEL_OPERATIONS` choose
//! another stream and another length; a failure names the seed. (The stream
//! of a seed is not the C++ test's: the generator is another.)

mod common;
use common::*;
use psibase::{Checksum256, DbId};
use psinode_native::db::*;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::time::Instant;

// service, native and blockLog are one tree; the others a tree each
const IDS: [DbId; 7] = [
    DbId::Service,
    DbId::Native,
    DbId::BlockLog,
    DbId::WriteOnly,
    DbId::Events1,
    DbId::Events2,
    DbId::Events3,
];
const NATIVE: usize = 1;
const ALPHABET: [u8; 5] = [0x00, 0x01, b'm', 0xfe, 0xff];

type Models = [Map; 7];

fn config() -> DatabaseConfig {
    DatabaseConfig::with_sizes(1 << 27)
}
fn block_id(number: u32) -> Checksum256 {
    let mut id = [0u8; 32];
    id[..4].copy_from_slice(&number.to_be_bytes());
    id.into()
}
fn hex(bytes: &[u8]) -> String {
    let mut result = String::from("'");
    for b in bytes {
        result += &format!("{b:02x}");
    }
    result + "'"
}
fn shown(found: &Option<KvResult>) -> String {
    match found {
        Some(found) => format!("{} = {}", hex(&found.key), hex(&found.value)),
        None => "nothing".into(),
    }
}
fn env_number(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .map(|s| {
            s.parse()
                .unwrap_or_else(|_| panic!("{name} is not a number"))
        })
        .unwrap_or(default)
}

/// How the stream is run once: what a search has to do to be remembered and
/// how many stretches a tree keeps (`Database::testing_remembered`; `None`:
/// as the node has it), and at how many bytes of changes a tree is folded
/// early (`None`: 256 MiB, which no pass reaches).
struct Pass {
    name: &'static str,
    remembered: Option<(u32, u32)>,
    fold_bytes: Option<u64>,
}
const PASSES: [Pass; 4] = [
    Pass {
        name: "as the node has it",
        remembered: None,
        fold_bytes: None,
    },
    Pass {
        name: "every search remembered",
        remembered: Some((0, 16)),
        fold_bytes: None,
    },
    Pass {
        name: "every search remembered, two stretches a tree",
        remembered: Some((0, 2)),
        fold_bytes: None,
    },
    Pass {
        name: "every search remembered, early folds",
        remembered: Some((0, 16)),
        fold_bytes: Some(1500),
    },
];

struct Stream {
    seed: u64,
    pass: &'static str,
    rng: Rng,
    block: u64,
    step: u64,
    puts: u64,
    removes: u64,
    searches: u64,
    opened: u64,
    committed: u64,
    abandoned: u64,
    folds: u64,
    written: u64,
    dropped: u64,
}

impl Stream {
    fn below(&mut self, n: usize) -> usize {
        self.rng.below(n as u64) as usize
    }
    /// Keys of no to four bytes out of five, 0x00 and 0xff among them: 781
    /// keys, so that every key has neighbours, is a prefix of others, is hit
    /// again and again, and prefixes end in 0xff. (The keys of `native`
    /// begin with a letter, clear of the rows the node keeps there.)
    fn key(&mut self, which: usize, longest: usize) -> Vec<u8> {
        let len = self.below(longest + 1);
        let mut key = Vec::with_capacity(len + 1);
        if which == NATIVE {
            key.push(b'k');
        }
        for _ in 0..len {
            let byte = ALPHABET[self.below(ALPHABET.len())];
            key.push(byte);
        }
        key
    }
    /// What a search starts from: a key as above, or one of the ends.
    fn search_key(&mut self, which: usize) -> Vec<u8> {
        match self.below(16) {
            0 => Vec::new(),
            1 => vec![0xff; 6],
            2 => {
                let mut key = self.key(which, 4);
                key.truncate(1);
                key
            }
            _ => self.key(which, 4),
        }
    }
    /// The key a search found, if the model has that and nothing else there.
    fn agree(
        &mut self,
        what: &str,
        which: usize,
        key: &[u8],
        match_size: usize,
        found: Option<KvResult>,
        expected: Option<KvResult>,
        rows: usize,
    ) -> Option<Vec<u8>> {
        self.searches += 1;
        assert!(
            found == expected,
            "seed {}, {}, block {}, step {}: {what} of database {which} ({:?}) from {} matching \
             {match_size} bytes found {}, the model has {} ({rows} rows)",
            self.seed,
            self.pass,
            self.block,
            self.step,
            IDS[which],
            hex(key),
            shown(&found),
            shown(&expected),
        );
        found.map(|found| found.key)
    }
    fn greater_equal(
        &mut self,
        db: &Database,
        which: usize,
        model: &Map,
        key: &[u8],
        match_size: usize,
    ) -> Option<Vec<u8>> {
        let found = db
            .kv_greater_equal_raw(IDS[which], key, match_size)
            .unwrap();
        let expected = model_ge(model, key, match_size);
        self.agree(
            "kvGreaterEqual",
            which,
            key,
            match_size,
            found,
            expected,
            model.len(),
        )
    }
    fn less_than(
        &mut self,
        db: &Database,
        which: usize,
        model: &Map,
        key: &[u8],
        match_size: usize,
    ) -> Option<Vec<u8>> {
        let found = db.kv_less_than_raw(IDS[which], key, match_size).unwrap();
        let expected = model_lt(model, key, match_size);
        self.agree(
            "kvLessThan",
            which,
            key,
            match_size,
            found,
            expected,
            model.len(),
        )
    }
    fn max(&mut self, db: &Database, which: usize, model: &Map, prefix: &[u8]) -> Option<Vec<u8>> {
        let found = db.kv_max_raw(IDS[which], prefix).unwrap();
        let expected = model_max(model, prefix);
        self.agree(
            "kvMax",
            which,
            prefix,
            prefix.len(),
            found,
            expected,
            model.len(),
        )
    }
    fn search(&mut self, db: &Database, which: usize, model: &Map) {
        let key = self.search_key(which);
        match self.below(3) {
            0 => {
                let match_size = self.below(key.len() + 1);
                self.greater_equal(db, which, model, &key, match_size);
            }
            1 => {
                let match_size = self.below(key.len() + 1);
                self.less_than(db, which, model, &key, match_size);
            }
            _ => {
                let len = self.below(4).min(key.len());
                self.max(db, which, model, &key[..len]);
            }
        }
    }
    fn remove(&mut self, db: &Database, which: usize, model: &mut Map, key: &[u8]) {
        db.kv_remove_raw(IDS[which], key).unwrap();
        model.remove(key);
        self.removes += 1;
    }
    fn done(&self) -> u64 {
        self.puts
            + self.removes
            + self.searches
            + self.opened
            + self.committed
            + self.abandoned
            + self.folds
    }
}

/// The stream of `seed`, `wanted` operations in each pass.
fn run(seed: u64, wanted: u64) {
    let scratch = Scratch::new("search-model");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    let mut s = Stream {
        seed,
        pass: "",
        rng: Rng(seed),
        block: 0,
        step: 0,
        puts: 0,
        removes: 0,
        searches: 0,
        opened: 0,
        committed: 0,
        abandoned: 0,
        folds: 0,
        written: 0,
        dropped: 0,
    };
    let started = Instant::now();
    for pass in &PASSES {
        s.pass = pass.name;
        let before = s.done();
        let mut base = shared.empty_revision();
        let mut kept = Models::default();
        // One Database for all the blocks of a pass
        let db = Database::new(shared.clone(), base.clone());
        if let Some((after, capacity)) = pass.remembered {
            db.testing_remembered(after, capacity);
        }
        if let Some(bytes) = pass.fold_bytes {
            db.testing_fold_bytes(bytes);
        }
        while s.done() - before < wanted {
            s.block += 1;
            s.step = 0;
            let mut sessions = vec![db.start_write(writer.clone()).unwrap()];
            let mut levels: Vec<Models> = vec![kept.clone()];
            // Before anything is written a search reads the trees alone
            for which in 0..IDS.len() {
                s.search(&db, which, &levels[0][which]);
            }
            let steps = 500 + s.below(3000) as u64;
            for step in 1..=steps {
                s.step = step;
                let which = s.below(IDS.len());
                let roll = s.below(1000);
                let depth = levels.len();
                let model = &mut levels[depth - 1][which];
                if roll < 300 {
                    let key = s.key(which, 4);
                    let value = format!("v{}", s.puts).into_bytes();
                    db.kv_put_raw(IDS[which], &key, &value).unwrap();
                    model.insert(key, value);
                    s.puts += 1;
                } else if roll < 480 {
                    let key = s.key(which, 4);
                    s.remove(&db, which, model, &key);
                } else if roll < 560 {
                    // Takes from one end of a prefix, each the search for
                    // the row there and its removal
                    let front = s.below(2) == 1;
                    let prefix = s.key(which, 2);
                    for _ in 0..1 + s.below(40) {
                        let found = if front {
                            s.greater_equal(&db, which, model, &prefix, prefix.len())
                        } else {
                            s.max(&db, which, model, &prefix)
                        };
                        let Some(found) = found else {
                            break;
                        };
                        s.remove(&db, which, model, &found);
                    }
                } else if roll < 580 {
                    // Every row of a prefix, from either end
                    let prefix = s.key(which, 2);
                    let mut keys: Vec<Vec<u8>> = model
                        .range(prefix.clone()..)
                        .take_while(|(k, _)| k.starts_with(&prefix))
                        .map(|(k, _)| k.clone())
                        .collect();
                    if s.below(2) == 1 {
                        keys.reverse();
                    }
                    for key in keys {
                        s.remove(&db, which, model, &key);
                    }
                } else if roll < 630 && depth < 5 {
                    sessions.push(db.start_write(writer.clone()).unwrap());
                    levels.push(levels[depth - 1].clone());
                    s.opened += 1;
                } else if roll < 670 && depth > 1 {
                    sessions.pop().unwrap().commit().unwrap();
                    let top = levels.pop().unwrap();
                    levels[depth - 2] = top;
                    s.committed += 1;
                } else if roll < 710 && depth > 1 {
                    drop(sessions.pop());
                    levels.pop();
                    s.abandoned += 1;
                } else if roll < 725 {
                    // The changes become trees, under whatever sessions are
                    // open
                    db.get_modified_revision().unwrap();
                    s.folds += 1;
                }
                // What was just changed, and the databases around it
                let top = levels.last().unwrap();
                s.search(&db, which, &top[which]);
                for _ in 0..2 {
                    let other = s.below(IDS.len());
                    s.search(&db, other, &top[other]);
                }
            }
            s.step = steps + 1;
            while levels.len() > 1 {
                let session = sessions.pop().unwrap();
                let top = levels.pop().unwrap();
                if s.below(2) == 1 {
                    session.commit().unwrap();
                    *levels.last_mut().unwrap() = top;
                    s.committed += 1;
                } else {
                    drop(session);
                    s.abandoned += 1;
                }
                for which in 0..IDS.len() {
                    s.search(&db, which, &levels.last().unwrap()[which]);
                }
            }
            let outer = sessions.pop().unwrap();
            if s.below(4) == 0 {
                drop(outer); // an abandoned block leaves nothing behind
                s.dropped += 1;
            } else {
                base = outer.write_revision(&block_id(s.block as u32)).unwrap();
                kept = levels.pop().unwrap();
                s.written += 1;
            }
            let again = Database::new(shared.clone(), base.clone());
            let _reading = again.start_read().unwrap();
            for which in 0..IDS.len() {
                for _ in 0..8 {
                    s.search(&again, which, &kept[which]);
                }
            }
        }
    }
    eprintln!(
        "search model: seed {seed}, {} pass(es): {} searches, {} puts, {} removals, nested \
         sessions {} opened {} committed {} abandoned, {} folds, blocks {} written {} abandoned, \
         in {:.1} s",
        PASSES.len(),
        s.searches,
        s.puts,
        s.removes,
        s.opened,
        s.committed,
        s.abandoned,
        s.folds,
        s.written,
        s.dropped,
        started.elapsed().as_secs_f64()
    );
    assert!(s.done() >= PASSES.len() as u64 * wanted);
    assert!(s.searches >= PASSES.len() as u64 * wanted / 2);
    assert!(s.removes > 0);
    assert!(s.abandoned > 0);
    assert!(s.folds > 0);
    assert!(s.written > 0);
}

#[test]
fn ordered_searches_agree_with_a_plain_model_through_removals_kept_aside() {
    run(
        env_number("PSIBASE_SEARCH_MODEL_SEED", 20261212),
        env_number("PSIBASE_SEARCH_MODEL_OPERATIONS", 1_000_000),
    );
}

/// The other seeds the C++ test was run with, a shorter stream each.
const OTHER_SEEDS: [u64; 6] = [1, 2, 3, 77, 20261213, 987654321];

#[test]
fn ordered_searches_agree_with_a_plain_model_for_other_seeds() {
    for seed in OTHER_SEEDS {
        run(seed, 150_000);
    }
}

/// The same seeds at the whole length.
#[test]
#[ignore = "long: six seeds of a million operations a pass"]
fn ordered_searches_agree_with_a_plain_model_for_other_seeds_at_length() {
    for seed in OTHER_SEEDS {
        run(seed, 1_000_000);
    }
}

// ---- what the stream does not reach ----------------------------------------

fn put(db: &Database, id: DbId, value: &str, key: &[u8]) {
    db.kv_put_raw(id, key, value.as_bytes()).unwrap();
}
fn text(found: Option<KvResult>) -> String {
    match found {
        Some(found) => String::from_utf8_lossy(&found.key).into_owned(),
        None => "<none>".into(),
    }
}
/// The first key at or after `from`.
fn first(db: &Database, id: DbId, from: &[u8]) -> String {
    text(db.kv_greater_equal_raw(id, from, 0).unwrap())
}
/// The last key before `bound`.
fn before(db: &Database, id: DbId, bound: &[u8]) -> String {
    text(db.kv_less_than_raw(id, bound, 0).unwrap())
}

/// The searches through a tree's changes remember the stretches of keys they
/// found nothing in (`storage::Walked`). A put inside one, an abandoned
/// nested session and the end of the session are in the stream of the model
/// above. Here what is remembered with the node's limits, keys longer than a
/// tree takes, and the ways a tree changes under its changes without a put
/// of a database: the history index adopted (`adopt_root`), an events
/// database adopted (`adopt_events`), and the outgoing auth services of the
/// light tree replaced (`set_prev_auth_services`). After each a search has
/// to find the rows that came with it.
#[test]
fn a_tree_replaced_or_edited_in_place_takes_what_its_searches_remembered_with_it() {
    let scratch = Scratch::new("walked");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    let rows = ["a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9"];
    // A state with rows a1 to a9 and z in two databases, and a light tree
    let base = {
        let db = Database::new(shared.clone(), shared.empty_revision());
        let session = db.start_write(writer.clone()).unwrap();
        for id in [DbId::WriteOnly, DbId::Events1] {
            for key in rows {
                put(&db, id, "old", key.as_bytes());
            }
            put(&db, id, "old", b"z");
        }
        let status = psibase::StatusRow {
            debug: None,
            chainId: [0; 32].into(),
            current: Default::default(),
            head: Some(Default::default()),
            consensus: Default::default(),
        };
        db.kv_put(psibase::StatusRow::DB, &psibase::status_key(), &status)
            .unwrap();
        session.write_revision(&block_id(1)).unwrap()
    };
    // The state after it: a row before them all in both, and a row of
    // `native`
    let next = {
        let db = Database::new(shared.clone(), base.clone());
        let session = db.start_write(writer.clone()).unwrap();
        put(&db, DbId::WriteOnly, "new", b"a0");
        put(&db, DbId::Events1, "new", b"a0");
        put(&db, DbId::Native, "new", b"k1");
        session.write_revision(&block_id(2)).unwrap()
    };

    // What is remembered, as the node has it
    {
        // A hundred rows r000 to r099 that stand in the tree, one before
        // them and one after
        let many: Vec<String> = (0..100).map(|i| format!("r{i:03}")).collect();
        let standing = {
            let db = Database::new(shared.clone(), base.clone());
            let session = db.start_write(writer.clone()).unwrap();
            for key in &many {
                put(&db, DbId::Service, "old", key.as_bytes());
            }
            put(&db, DbId::Service, "old", b"p");
            put(&db, DbId::Service, "old", b"s");
            session.write_revision(&block_id(3)).unwrap()
        };
        let db = Database::new(shared.clone(), standing);
        let service = DbId::Service;
        let remembered = || db.testing_remembered_count(service);
        {
            let _session = db.start_write(writer.clone()).unwrap();
            // Three removals stepped over are not worth remembering
            for key in &many[..3] {
                db.kv_remove_raw(service, key.as_bytes()).unwrap();
            }
            assert_eq!(first(&db, service, b"r"), "r003");
            assert_eq!(remembered(), 0);
            // a hundred are: nothing from "r" up to "s"
            for key in &many {
                db.kv_remove_raw(service, key.as_bytes()).unwrap();
            }
            // (Not when the search is asked from a key longer than a tree
            // takes: the stretch would keep that key, and a search key has
            // no limit of its own. From either side.)
            let tail = "z".repeat(psinode_storage::Walked::LONGEST);
            assert_eq!(first(&db, service, format!("q{tail}").as_bytes()), "s");
            assert_eq!(before(&db, service, format!("r1{tail}").as_bytes()), "p");
            assert_eq!(remembered(), 0);
            assert_eq!(first(&db, service, b"r"), "s");
            assert_eq!(remembered(), 1);
            {
                // A put of such a key inside the stretch: the stretch goes
                // and nothing of the key is kept, nor when a search finds
                // it. (In a nested session that is abandoned: no tree would
                // take the row.)
                let _nested = db.start_write(writer.clone()).unwrap();
                let long = format!("r0{tail}");
                put(&db, service, "new", long.as_bytes());
                assert_eq!(remembered(), 0);
                assert_eq!(first(&db, service, b"r"), long);
                assert_eq!(before(&db, service, b"s"), long);
                assert_eq!(remembered(), 0);
            }
            // What the nested session forgot is not back with the row gone
            assert_eq!(remembered(), 0);
            assert_eq!(first(&db, service, b"r"), "s");
            assert_eq!(remembered(), 1);
            assert_eq!(first(&db, service, b"r0"), "s");
            assert_eq!(before(&db, service, b"s"), "p");
            assert_eq!(remembered(), 1);
            // A row put inside it splits it, and is found from either side
            put(&db, service, "new", b"r050");
            assert_eq!(remembered(), 2);
            assert_eq!(first(&db, service, b"r"), "r050");
            assert_eq!(before(&db, service, b"s"), "r050");
            assert_eq!(first(&db, service, b"r051"), "s");
            {
                // Removed again in a nested session that is abandoned: it is
                // back
                let _nested = db.start_write(writer.clone()).unwrap();
                db.kv_remove_raw(service, b"r050").unwrap();
                assert_eq!(first(&db, service, b"r"), "s");
                assert_eq!(remembered(), 1);
            }
            assert_eq!(first(&db, service, b"r"), "r050");
            assert_eq!(before(&db, service, b"s"), "r050");
            // The changes become trees: what was remembered is as true as
            // before
            let was = remembered();
            db.get_modified_revision().unwrap();
            assert_eq!(remembered(), was);
            put(&db, service, "new", b"t");
            assert_eq!(first(&db, service, b"r"), "r050");
            assert_eq!(first(&db, service, b"r051"), "s");
            // Rows that were never in the tree, put and removed after every
            // other row of the database: remembered too, up to the end of
            // the database. (The tree has no row left in that range, and
            // its cursor is not turned to once: it is the removals stepped
            // over in the changes that make this search one that went far.)
            for key in &many {
                put(&db, service, "new", format!("u{key}").as_bytes());
            }
            for key in &many {
                db.kv_remove_raw(service, format!("u{key}").as_bytes())
                    .unwrap();
            }
            let was = remembered();
            assert_eq!(first(&db, service, b"u"), "<none>");
            assert_eq!(remembered(), was + 1);
            assert_eq!(first(&db, service, b"u"), "<none>");
            assert_eq!(before(&db, service, b"v"), "t");
        }
        // The end of the session leaves nothing
        assert_eq!(remembered(), 0);
    }
    // In the rest every search is remembered, so that nine removals are
    // enough
    // The history index adopted
    {
        let db = Database::new(shared.clone(), base.clone());
        let _session = db.start_write(writer.clone()).unwrap();
        db.testing_remembered(0, 16);
        db.defer_fold(DbId::WriteOnly).unwrap();
        for key in rows {
            db.kv_remove_raw(DbId::WriteOnly, key.as_bytes()).unwrap();
        }
        // nothing from "a" up to "z", nothing before "z"
        assert_eq!(first(&db, DbId::WriteOnly, b"a"), "z");
        assert_eq!(first(&db, DbId::WriteOnly, b"a"), "z");
        assert_eq!(before(&db, DbId::WriteOnly, b"z"), "<none>");
        assert_eq!(before(&db, DbId::WriteOnly, b"z"), "<none>");
        assert!(db.testing_remembered_count(DbId::WriteOnly) > 0);
        // The tree of `next` under the same nine removals
        db.adopt_root(DbId::WriteOnly, &next).unwrap();
        assert_eq!(first(&db, DbId::WriteOnly, b"a"), "a0", "after adopt_root");
        assert_eq!(before(&db, DbId::WriteOnly, b"z"), "a0", "after adopt_root");
    }
    // An events database adopted
    {
        let db = Database::new(shared.clone(), base.clone());
        let _session = db.start_write(writer.clone()).unwrap();
        db.testing_remembered(0, 16);
        for key in rows {
            db.kv_remove_raw(DbId::Events1, key.as_bytes()).unwrap();
        }
        assert_eq!(first(&db, DbId::Events1, b"a"), "z");
        assert_eq!(before(&db, DbId::Events1, b"z"), "<none>");
        assert!(db.testing_remembered_count(DbId::Events1) > 0);
        // The changes become the tree, which is then replaced by the one of
        // `next`: all ten rows and a0
        db.get_modified_revision().unwrap();
        db.adopt_events(1, &next).unwrap();
        // (through changes again: a search of a tree alone looks nothing up)
        put(&db, DbId::Events1, "new", b"zz");
        assert_eq!(first(&db, DbId::Events1, b"a"), "a0", "after adopt_events");
        assert_eq!(before(&db, DbId::Events1, b"z"), "a9", "after adopt_events");
    }
    // The outgoing auth services of the light tree replaced
    {
        let db = Database::new(shared.clone(), base.clone());
        let _session = db.start_write(writer.clone()).unwrap();
        db.testing_remembered(0, 16);
        let light = DbId::PrevAuthServices;
        put(&db, light, "old", b"a1");
        db.kv_remove_raw(light, b"a1").unwrap();
        assert_eq!(first(&db, light, b"a"), "<none>");
        assert_eq!(before(&db, light, b"z"), "<none>");
        assert!(db.testing_remembered_count(light) > 0);
        // The rows of `next`'s native database become the set: k1 among
        // them
        db.set_prev_auth_services(Some(&next)).unwrap();
        assert_eq!(
            first(&db, light, b"a"),
            "k1",
            "after set_prev_auth_services"
        );
        assert_eq!(
            before(&db, light, b"z"),
            "k1",
            "after set_prev_auth_services"
        );
        // and once more with the changes made the tree in between
        // (the set has the other rows of `next`'s native database too, all
        // before "a")
        db.kv_remove_raw(light, b"k1").unwrap();
        assert_eq!(first(&db, light, b"a"), "<none>");
        assert_ne!(before(&db, light, b"z"), "k1");
        db.get_modified_revision().unwrap();
        db.set_prev_auth_services(Some(&next)).unwrap();
        assert_eq!(
            first(&db, light, b"a"),
            "k1",
            "after a fold and set_prev_auth_services"
        );
        assert_eq!(
            before(&db, light, b"z"),
            "k1",
            "after a fold and set_prev_auth_services"
        );
    }
}

// ---- the rows a search has no business with --------------------------------

/// The host's searches are searches of a range of keys, and the range goes
/// down to the tree's cursor with them: kvGreaterEqual from its key to the
/// end of the prefix it is to match, kvLessThan from that prefix up to its
/// key, kvMax a prefix from end to end (`psinode_storage::memory::Seek`).
/// Three tables of a service, one after another, in the tree; a block
/// removes every row of all three. A search of the table between the others
/// then finds nothing, and looks at nothing outside that table: with the
/// node's own limits it does not go far enough to be remembered (32 turns to
/// the tree's cursor), where the tables around it lost 300 rows each. A
/// search without such an end has those removals in its way, and is
/// remembered.
///
/// (`storage_contract.rs` of `psinode-storage` has the same on a tree and
/// its changes alone. Here it is the databases of one tree, whose byte in
/// front of the key is one more that has to agree.)
#[test]
fn a_search_of_a_table_looks_at_no_removed_row_of_the_tables_around_it() {
    let scratch = Scratch::new("search-around");
    let shared =
        SharedDatabase::open(&scratch.join("node"), &config(), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    let service = DbId::Service;
    let tables: [(u8, u32); 3] = [(b'a', 300), (b'b', 5), (b'c', 300)];
    let base = {
        let db = Database::new(shared.clone(), shared.empty_revision());
        let session = db.start_write(writer.clone()).unwrap();
        for (table, rows) in tables {
            for n in 0..rows {
                db.kv_put_raw(service, &row(table, n), b"value").unwrap();
            }
        }
        // (and rows of the database that follows in the same tree)
        for n in 0..300 {
            db.kv_put_raw(DbId::Native, &row(b'k', n), b"value")
                .unwrap();
        }
        session.write_revision(&block_id(1)).unwrap()
    };
    let db = Database::new(shared.clone(), base);
    let _session = db.start_write(writer.clone()).unwrap();
    for (table, rows) in tables {
        for n in 0..rows {
            db.kv_remove_raw(service, &row(table, n)).unwrap();
        }
    }
    for n in 0..300 {
        db.kv_remove_raw(DbId::Native, &row(b'k', n)).unwrap();
    }
    let remembered = || db.testing_remembered_count(service);
    let end_of_b = [b'b', 0xff, 0xff, 0xff, 0xff, 0xff];
    assert_eq!(db.kv_greater_equal_raw(service, b"b", 1).unwrap(), None);
    assert_eq!(
        db.kv_greater_equal_raw(service, &row(b'b', 2), 1).unwrap(),
        None
    );
    assert_eq!(db.kv_max_raw(service, b"b").unwrap(), None);
    assert_eq!(db.kv_less_than_raw(service, &end_of_b, 1).unwrap(), None);
    assert_eq!(
        db.kv_less_than_raw(service, &row(b'b', 2), 1).unwrap(),
        None
    );
    assert_eq!(
        remembered(),
        0,
        "a search of the table between went as far as the tables around it"
    );
    // Those that are asked for no such end: over the removals of the table
    // after, to the end of the database; and of the table before, to its
    // start. Neither goes on into the next database's removals.
    assert_eq!(db.kv_greater_equal_raw(service, b"b", 0).unwrap(), None);
    assert_eq!(remembered(), 1);
    assert_eq!(db.kv_less_than_raw(service, b"c", 0).unwrap(), None);
    assert_eq!(
        remembered(),
        1,
        "nothing from the start of the database to its end: one stretch"
    );
}

// ---- what the removals cost -------------------------------------------------

const ROWS: u32 = 20_000;

fn row(table: u8, n: u32) -> [u8; 5] {
    let n = n.to_be_bytes();
    [table, n[0], n[1], n[2], n[3]]
}

/// Microseconds for one call of `f`, the mean of `rounds`.
fn timed<R>(rounds: u32, mut f: impl FnMut() -> R) -> f64 {
    let started = Instant::now();
    for _ in 0..rounds {
        std::hint::black_box(f());
    }
    started.elapsed().as_secs_f64() * 1e6 / f64::from(rounds)
}

/// Prints; asserts no time. Two tables of a service, 'a' and then 'b', of
/// 20,000 rows each in the tree. One write session is opened (a block),
/// puts one row after both tables, so that every search is one through
/// changes, and removes k rows; searches are timed while it is open, the
/// mean of 50 where k is 1,000 or more:
///
/// * the last row before the end of 'a' and the last row of 'a', after the
///   first k rows of 'b' (the table that FOLLOWS) were removed: nothing a
///   search from the top has business with;
/// * the first row of 'a' after its first k rows were removed, and its last
///   row after its last k were: the removals are in the range asked for, in
///   front of the row that is found.
///
/// Then the first row of 'a' taken 10,000 times in one block, and the last;
/// and the searches of 'a' when it lost nothing and 'b' lost 10,000 rows and
/// was searched.
#[test]
#[ignore = "a measurement: prints, asserts no time"]
fn what_removed_rows_cost_a_search() {
    let scratch = Scratch::new("search-cost");
    let shared = SharedDatabase::open(
        &scratch.join("node"),
        &DatabaseConfig::with_sizes(1 << 28),
        OpenMode::CreateNew,
    )
    .unwrap();
    let writer = shared.create_writer();
    let base = {
        let db = Database::new(shared.clone(), shared.empty_revision());
        let session = db.start_write(writer.clone()).unwrap();
        for table in [b'a', b'b'] {
            for n in 0..ROWS {
                db.kv_put_raw(DbId::Service, &row(table, n), b"value")
                    .unwrap();
            }
        }
        session.write_revision(&block_id(1)).unwrap()
    };
    let service = DbId::Service;
    let first_a = |db: &Database| {
        db.kv_greater_equal_raw(service, b"a", 1)
            .unwrap()
            .map(|r| r.key)
    };
    let last_a = |db: &Database| db.kv_max_raw(service, b"a").unwrap().map(|r| r.key);
    let below_b = |db: &Database| {
        db.kv_less_than_raw(service, b"b", 0)
            .unwrap()
            .map(|r| r.key)
    };
    let block = || Database::new(shared.clone(), base.clone());
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    eprintln!("removed rows and a search ({profile}); microseconds for one search");
    eprintln!(
        "{:>8} | {:>10} {:>10} | {:>14} {:>10} {:>10}",
        "removed", "kvLessThan", "kvMax", "kvGreaterEqual", "kvMax", "kvLessThan"
    );
    eprintln!(
        "{:>8} | {:>21} | {:>36}",
        "", "table BEFORE them", "their table, they in front"
    );
    for k in [0u32, 100, 1_000, 10_000] {
        let rounds = if k >= 1_000 { 50 } else { 2_000 };
        let end_a = Some(row(b'a', ROWS - 1).to_vec());
        // The removals are in the table after the one searched
        let (less, max) = {
            let db = block();
            let _session = db.start_write(writer.clone()).unwrap();
            db.kv_put_raw(service, b"c", b"value").unwrap();
            for n in 0..k {
                db.kv_remove_raw(service, &row(b'b', n)).unwrap();
            }
            let less = timed(rounds, || assert_eq!(below_b(&db), end_a));
            let max = timed(rounds, || assert_eq!(last_a(&db), end_a));
            (less, max)
        };
        // The removals are in the range that is searched, at its front
        let greater = {
            let db = block();
            let _session = db.start_write(writer.clone()).unwrap();
            db.kv_put_raw(service, b"c", b"value").unwrap();
            for n in 0..k {
                db.kv_remove_raw(service, &row(b'a', n)).unwrap();
            }
            let first = Some(row(b'a', k).to_vec());
            timed(rounds, || assert_eq!(first_a(&db), first))
        };
        // and at its back
        let (max_back, less_back) = {
            let db = block();
            let _session = db.start_write(writer.clone()).unwrap();
            db.kv_put_raw(service, b"c", b"value").unwrap();
            for n in 0..k {
                db.kv_remove_raw(service, &row(b'a', ROWS - 1 - n)).unwrap();
            }
            let last = Some(row(b'a', ROWS - 1 - k).to_vec());
            let max = timed(rounds, || assert_eq!(last_a(&db), last));
            let less = timed(rounds, || assert_eq!(below_b(&db), last));
            (max, less)
        };
        eprintln!(
            "{k:>8} | {less:>10.2} {max:>10.2} | {greater:>14.2} {max_back:>10.2} {less_back:>10.2}"
        );
    }
    // Nothing removed: what a search through changes costs, in nanoseconds
    {
        let db = block();
        let _session = db.start_write(writer.clone()).unwrap();
        db.kv_put_raw(service, b"c", b"value").unwrap();
        let rounds = 200_000;
        let ge = timed(rounds, || first_a(&db)) * 1e3;
        let max = timed(rounds, || last_a(&db)) * 1e3;
        let less = timed(rounds, || below_b(&db)) * 1e3;
        eprintln!(
            "nothing removed, nanoseconds: kvGreaterEqual {ge:.0}, kvMax {max:.0}, kvLessThan {less:.0}"
        );
    }
    // The row at one end taken 10,000 times in one block
    for front in [true, false] {
        let db = block();
        let _session = db.start_write(writer.clone()).unwrap();
        db.kv_put_raw(service, b"c", b"value").unwrap();
        let started = Instant::now();
        for _ in 0..10_000 {
            let found = if front { first_a(&db) } else { last_a(&db) };
            db.kv_remove_raw(service, &found.unwrap()).unwrap();
        }
        eprintln!(
            "10,000 takes from the {} of a table in one block: {:.3} s",
            if front { "front" } else { "back" },
            started.elapsed().as_secs_f64()
        );
    }
    // A table that lost nothing, beside one that did and was searched
    {
        let db = block();
        let _session = db.start_write(writer.clone()).unwrap();
        db.kv_put_raw(service, b"c", b"value").unwrap();
        for n in 0..10_000 {
            db.kv_remove_raw(service, &row(b'b', n)).unwrap();
        }
        for _ in 0..3 {
            let found = db.kv_greater_equal_raw(service, b"b", 1).unwrap();
            assert_eq!(found.unwrap().key, row(b'b', 10_000));
        }
        let rounds = 200_000;
        let ge = timed(rounds, || first_a(&db)) * 1e3;
        let max = timed(rounds, || last_a(&db)) * 1e3;
        eprintln!(
            "a table that lost nothing, beside one that lost 10,000 rows and was searched, \
             nanoseconds: kvGreaterEqual {ge:.0}, kvMax {max:.0}"
        );
    }
}
