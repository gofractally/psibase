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
//! One `Database` for all the blocks of a pass: a block that is written
//! leaves it on the new state, one that is abandoned on the old one, and
//! nothing of a block may outlive it.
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
    id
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
        .map(|s| s.parse().unwrap_or_else(|_| panic!("{name} is not a number")))
        .unwrap_or(default)
}

/// How the stream is run once.
struct Pass {
    name: &'static str,
}
const PASSES: [Pass; 1] = [Pass { name: "as the node has it" }];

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
        let found = db.kv_greater_equal_raw(IDS[which], key, match_size).unwrap();
        let expected = model_ge(model, key, match_size);
        self.agree("kvGreaterEqual", which, key, match_size, found, expected, model.len())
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
        self.agree("kvLessThan", which, key, match_size, found, expected, model.len())
    }
    fn max(&mut self, db: &Database, which: usize, model: &Map, prefix: &[u8]) -> Option<Vec<u8>> {
        let found = db.kv_max_raw(IDS[which], prefix).unwrap();
        let expected = model_max(model, prefix);
        self.agree("kvMax", which, prefix, prefix.len(), found, expected, model.len())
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
    let shared =
        SharedDatabase::open(&scratch.join("node"), &DatabaseConfig::with_sizes(1 << 28), OpenMode::CreateNew).unwrap();
    let writer = shared.create_writer();
    let base = {
        let db = Database::new(shared.clone(), shared.empty_revision());
        let session = db.start_write(writer.clone()).unwrap();
        for table in [b'a', b'b'] {
            for n in 0..ROWS {
                db.kv_put_raw(DbId::Service, &row(table, n), b"value").unwrap();
            }
        }
        session.write_revision(&block_id(1)).unwrap()
    };
    let service = DbId::Service;
    let first_a = |db: &Database| db.kv_greater_equal_raw(service, b"a", 1).unwrap().map(|r| r.key);
    let last_a = |db: &Database| db.kv_max_raw(service, b"a").unwrap().map(|r| r.key);
    let below_b = |db: &Database| db.kv_less_than_raw(service, b"b", 0).unwrap().map(|r| r.key);
    let block = || Database::new(shared.clone(), base.clone());
    let profile = if cfg!(debug_assertions) { "debug" } else { "release" };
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
