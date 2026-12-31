//! What it costs to publish the state of an open block
//! (doc/consensus/block-stream.md, section 5): `Database::get_modified_revision`
//! on the open write session, and what the writes after it cost.
//!
//! A measurement, not a test of a rule. Ignored by default; run it in a
//! release build:
//!
//! ```sh
//! cargo test --release -p psinode-native --test publish_cost -- --ignored --nocapture
//! ```
//!
//! `PUBLISH_COST_ROWS` (default 1000000): the rows of the database.
//! `PUBLISH_COST_TRANSFERS` (default 2000): the transfers of a block.
//!
//! The database: rows of one service, each key the service (8 bytes) and
//! an account (8 bytes), each value 100 bytes. A transfer: a nested write
//! session that reads and rewrites two rows of accounts drawn at random,
//! and is committed, as a transaction of a block is. A block: one
//! top-level write session with the transfers in it, ended by
//! `write_revision`.

mod common;
use common::Scratch;
use psibase::{BlockInfo, Checksum256, DbId, StatusRow};
use psinode_native::db::*;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::time::{Duration, Instant};

const SERVICE: u64 = 0x0e70_0e81_4705_fc00;

fn env(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn key(account: u64) -> [u8; 16] {
    let mut key = [0u8; 16];
    key[..8].copy_from_slice(&SERVICE.to_be_bytes());
    // (spread over the key space, as account numbers are)
    key[8..].copy_from_slice(&account.wrapping_mul(0x9e37_79b9_7f4a_7c15).to_be_bytes());
    key
}

fn value(account: u64, version: u64) -> [u8; 100] {
    let mut value = [0u8; 100];
    value[..8].copy_from_slice(&account.to_le_bytes());
    value[8..16].copy_from_slice(&version.to_le_bytes());
    for (i, byte) in value[16..].iter_mut().enumerate() {
        *byte = (account as u8).wrapping_add(i as u8);
    }
    value
}

/// xorshift: the same accounts in every run.
struct Random(u64);
impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn block_id(number: u32, fork: u32) -> Checksum256 {
    let mut id = [0u8; 32];
    id[..4].copy_from_slice(&number.to_be_bytes());
    id[28..].copy_from_slice(&fork.to_be_bytes());
    id.into()
}

fn status(previous: Checksum256) -> StatusRow {
    let mut head = BlockInfo::default();
    head.header.previous = previous;
    StatusRow {
        debug: None,
        chainId: [0; 32].into(),
        current: Default::default(),
        head: Some(head),
        consensus: Default::default(),
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

struct Bench {
    _scratch: Scratch,
    shared: SharedDatabase,
    writer: WriterPtr,
    base: ConstRevisionPtr,
    rows: u64,
    fork: u32,
}

/// What one block took.
#[derive(Default, Clone, Copy)]
struct Times {
    /// The transfers (reads and writes into the open session).
    writes: Duration,
    /// Inside `get_modified_revision`, all calls.
    publish: Duration,
    publications: u32,
    /// The longest single publication.
    longest: Duration,
    /// `write_revision` at the end.
    close: Duration,
}

impl Times {
    fn total(&self) -> Duration {
        self.writes + self.publish + self.close
    }
}

impl Bench {
    fn new(rows: u64) -> Bench {
        let scratch = Scratch::new("publish-cost");
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 32),
            OpenMode::CreateNew,
        )
        .unwrap();
        let writer = shared.create_writer();
        let started = Instant::now();
        let db = Database::new(shared.clone(), shared.empty_revision());
        let session = db.start_write(writer.clone()).unwrap();
        for account in 0..rows {
            db.kv_put_raw(DbId::Service, &key(account), &value(account, 0))
                .unwrap();
        }
        db.kv_put(
            StatusRow::DB,
            &psibase::status_key(),
            &status([0; 32].into()),
        )
        .unwrap();
        let base = session.write_revision(&block_id(2, 0)).unwrap();
        println!(
            "{rows} rows loaded in {:.1} s",
            started.elapsed().as_secs_f64()
        );
        Bench {
            _scratch: scratch,
            shared,
            writer,
            base,
            rows,
            fork: 0,
        }
    }

    fn transfer(&self, db: &Database, random: &mut Random, version: u64) {
        let nested = db.start_write(self.writer.clone()).unwrap();
        for _ in 0..2 {
            let account = random.below(self.rows);
            let k = key(account);
            let old = db.kv_get_raw(DbId::Service, &k).unwrap().expect("the row");
            assert_eq!(old.len(), 100);
            db.kv_put_raw(DbId::Service, &k, &value(account, version))
                .unwrap();
        }
        nested.commit().unwrap();
    }

    /// A block of `transfers` on the base. `publish_every`: a publication
    /// after every so many transfers (0: none); `at_end`: one more before
    /// the block is closed. `hold`: the published revision is kept (as
    /// the pointer other threads read is) until the next one replaces it;
    /// otherwise it is dropped at once.
    fn block(&mut self, transfers: u64, publish_every: u64, at_end: bool, hold: bool) -> Times {
        self.fork += 1;
        let mut times = Times::default();
        let mut random = Random(0x1234_5678_9abc_def1 + u64::from(self.fork));
        let db = Database::new(self.shared.clone(), self.base.clone());
        let session = db.start_write(self.writer.clone()).unwrap();
        db.kv_put(
            StatusRow::DB,
            &psibase::status_key(),
            &status(block_id(2, 0)),
        )
        .unwrap();
        let mut published: Option<ConstRevisionPtr> = None;
        let mut publish = |db: &Database, times: &mut Times| {
            let started = Instant::now();
            let revision = db.get_modified_revision().unwrap();
            if hold {
                // (replacing the pointer drops the one before)
                published = Some(revision);
            } else {
                drop(revision);
            }
            let took = started.elapsed();
            times.publish += took;
            times.longest = times.longest.max(took);
            times.publications += 1;
        };
        let mut done = 0;
        while done < transfers {
            let batch = if publish_every == 0 {
                transfers - done
            } else {
                publish_every.min(transfers - done)
            };
            let started = Instant::now();
            for i in 0..batch {
                self.transfer(&db, &mut random, done + i + 1);
            }
            times.writes += started.elapsed();
            done += batch;
            if publish_every != 0 && done < transfers {
                publish(&db, &mut times);
            }
        }
        if at_end {
            publish(&db, &mut times);
        }
        let started = Instant::now();
        session.write_revision(&block_id(3, self.fork)).unwrap();
        times.close = started.elapsed();
        times
    }

    /// The median of three blocks (the machine is shared).
    fn median(&mut self, transfers: u64, publish_every: u64, at_end: bool, hold: bool) -> Times {
        let mut runs: Vec<Times> = (0..3)
            .map(|_| self.block(transfers, publish_every, at_end, hold))
            .collect();
        runs.sort_by_key(|t| t.total());
        runs[1]
    }
}

fn row(name: &str, n: u64, t: &Times) {
    println!(
        "{name:44} {:9.2} {:9.2} {:9.2} {:9.2} {:6} {:9.3} {:9.3} {:9.1}",
        ms(t.total()),
        ms(t.writes),
        ms(t.publish),
        ms(t.close),
        t.publications,
        if t.publications == 0 {
            0.0
        } else {
            ms(t.publish) / f64::from(t.publications)
        },
        ms(t.longest),
        t.total().as_secs_f64() * 1e6 / n as f64,
    );
}

#[test]
#[ignore = "a measurement: run in a release build with --ignored --nocapture"]
fn the_cost_of_publishing_the_open_block() {
    let rows = env("PUBLISH_COST_ROWS", 1_000_000);
    let n = env("PUBLISH_COST_TRANSFERS", 2000);
    let load = std::process::Command::new("uptime")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    println!("load when started: {load}");
    let mut bench = Bench::new(rows);
    // (once, to have the pages of the base in memory)
    bench.block(n, 0, false, false);

    println!("\na block of {n} transfers ({} row updates) on {rows} rows; milliseconds, the median block of three", 2 * n);
    println!(
        "{:44} {:>9} {:>9} {:>9} {:>9} {:>6} {:>9} {:>9} {:>9}",
        "", "total", "writes", "publish", "close", "pubs", "each", "longest", "us/transfer"
    );
    let none = bench.median(n, 0, false, false);
    row("(a) no publication", n, &none);
    let end = bench.median(n, 0, true, true);
    row("(b) one publication, at the end", n, &end);
    for every in [1000u64, 100, 10, 1] {
        if every >= n {
            continue;
        }
        let held = bench.median(n, every, true, true);
        row(&format!("(c) every {every} transfers, held"), n, &held);
        let dropped = bench.median(n, every, true, false);
        row(
            &format!("    every {every} transfers, dropped at once"),
            n,
            &dropped,
        );
    }

    // (d) One publication when the open session holds M changed rows,
    // and what the next 1000 transfers and their publication cost after
    // it: with the published state held, and with it dropped at once.
    println!("\n(d) a publication when the open session holds M changed rows; then 1000 more transfers and a second publication");
    println!(
        "{:>8} {:>6} {:>12} {:>13} {:>14} {:>12} {:>14}",
        "M", "held", "write M ms", "publish ms", "us/row", "next 1000 ms", "2nd publish ms"
    );
    for m in [1_000u64, 10_000, 100_000] {
        for hold in [true, false] {
            bench.fork += 1;
            let mut random = Random(77 + u64::from(bench.fork));
            let db = Database::new(bench.shared.clone(), bench.base.clone());
            let session = db.start_write(bench.writer.clone()).unwrap();
            db.kv_put(
                StatusRow::DB,
                &psibase::status_key(),
                &status(block_id(2, 0)),
            )
            .unwrap();
            let started = Instant::now();
            for i in 0..m / 2 {
                bench.transfer(&db, &mut random, i + 1);
            }
            let write = started.elapsed();
            let started = Instant::now();
            let first = db.get_modified_revision().unwrap();
            let publish = started.elapsed();
            let first = hold.then_some(first);
            let started = Instant::now();
            for i in 0..1000 {
                bench.transfer(&db, &mut random, m + i);
            }
            let next = started.elapsed();
            let started = Instant::now();
            let second = db.get_modified_revision().unwrap();
            let again = started.elapsed();
            println!(
                "{m:8} {:>6} {:12.2} {:13.2} {:14.2} {:12.2} {:14.2}",
                if hold { "yes" } else { "no" },
                ms(write),
                ms(publish),
                publish.as_secs_f64() * 1e6 / m as f64,
                ms(next),
                ms(again)
            );
            drop((first, second));
            session.write_revision(&block_id(4, bench.fork)).unwrap();
        }
    }

    // (e) A reader that holds a published revision: nothing of it changes
    // while the block goes on, is published again and again, and is
    // closed. The reader is a thread of its own with a Database of its
    // own on that revision, reading while the block thread writes.
    println!("\n(e) a reader holding a published revision");
    bench.fork += 1;
    let mut random = Random(4242);
    let db = Database::new(bench.shared.clone(), bench.base.clone());
    let session = db.start_write(bench.writer.clone()).unwrap();
    db.kv_put(
        StatusRow::DB,
        &psibase::status_key(),
        &status(block_id(2, 0)),
    )
    .unwrap();
    let mut touched = Vec::new();
    for i in 0..n / 2 {
        let before = Random(random.0);
        bench.transfer(&db, &mut random, i + 1);
        let mut again = before;
        touched.push(again.below(bench.rows));
        touched.push(again.below(bench.rows));
    }
    let held = db.get_modified_revision().unwrap();
    // What the revision holds now: every row the block touched so far
    // and as many it did not.
    let sample: Vec<u64> = touched
        .iter()
        .copied()
        .chain((0..n).map(|i| i * (bench.rows / n.max(1))))
        .collect();
    let read =
        |shared: &SharedDatabase, revision: &ConstRevisionPtr, sample: &[u64]| -> Vec<Vec<u8>> {
            let reader = Database::new(shared.clone(), revision.clone());
            let _session = reader.start_read().unwrap();
            sample
                .iter()
                .map(|account| {
                    reader
                        .kv_get_raw(DbId::Service, &key(*account))
                        .unwrap()
                        .expect("the row")
                })
                .collect()
        };
    let expected = read(&bench.shared, &held, &sample);
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let thread = {
        // What crosses: the store's `SharedDatabaseRef` and the revision
        // (an `Arc`); the thread attaches a handle of its own and reads
        // the revision behind handles of its own (`for_thread`).
        let (shared, held, sample, expected, stop) = (
            bench.shared.share(),
            held.clone(),
            sample.clone(),
            expected.clone(),
            stop.clone(),
        );
        std::thread::spawn(move || {
            let reader = Database::new(shared.attach().unwrap(), held.for_thread());
            let _session = reader.start_read().unwrap();
            let (mut passes, mut wrong) = (0u64, 0u64);
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                for (account, expected) in sample.iter().zip(&expected) {
                    let found = reader.kv_get_raw(DbId::Service, &key(*account)).unwrap();
                    wrong += u64::from(found.as_ref() != Some(expected));
                }
                passes += 1;
            }
            (passes, wrong)
        })
    };
    // The block goes on: every row of the sample is rewritten, with a
    // publication every 10 transfers, and the block is closed.
    let mut later = Vec::new();
    for (i, account) in sample.iter().enumerate() {
        let nested = db.start_write(bench.writer.clone()).unwrap();
        db.kv_put_raw(
            DbId::Service,
            &key(*account),
            &value(*account, 1_000_000 + i as u64),
        )
        .unwrap();
        nested.commit().unwrap();
        if i % 20 == 19 {
            later.push(db.get_modified_revision().unwrap());
            if later.len() > 2 {
                later.remove(0);
            }
        }
    }
    let closed = session.write_revision(&block_id(5, bench.fork)).unwrap();
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let (passes, wrong) = thread.join().unwrap();
    let after = read(&bench.shared, &held, &sample);
    let now = read(&bench.shared, &closed, &sample);
    let changed_in_block = now.iter().zip(&expected).filter(|(a, b)| a != b).count();
    println!(
        "{} rows read through the held revision: {} differ after the block went on and was closed ({} of them differ in the closed block); the reader thread read them {passes} times while the block thread wrote, {wrong} reads differed",
        sample.len(),
        after.iter().zip(&expected).filter(|(a, b)| a != b).count(),
        changed_in_block
    );
    assert_eq!(after, expected);
    assert_eq!(wrong, 0);
    assert_eq!(changed_in_block, sample.len());

    // (f) The history database of a block that is being indexed is kept
    // aside (`defer_fold`): a publication applies ALL of it to a copy,
    // every time.
    println!("\n(f) a publication with E rows of the history database kept aside (defer_fold), nothing else changed since the last one");
    println!(
        "{:>8} {:>14} {:>14}",
        "E", "1st publish ms", "2nd publish ms"
    );
    for e in [1_000u64, 10_000, 100_000] {
        bench.fork += 1;
        let db = Database::new(bench.shared.clone(), bench.base.clone());
        let session = db.start_write(bench.writer.clone()).unwrap();
        db.defer_fold(DbId::WriteOnly).unwrap();
        db.kv_put(
            StatusRow::DB,
            &psibase::status_key(),
            &status(block_id(2, 0)),
        )
        .unwrap();
        for i in 0..e {
            db.kv_put_raw(DbId::WriteOnly, &i.to_be_bytes(), &value(i, 0))
                .unwrap();
        }
        let started = Instant::now();
        let first = db.get_modified_revision().unwrap();
        let one = started.elapsed();
        let started = Instant::now();
        let second = db.get_modified_revision().unwrap();
        let two = started.elapsed();
        println!("{e:8} {:14.2} {:14.2}", ms(one), ms(two));
        drop((first, second));
        session.write_revision(&block_id(6, bench.fork)).unwrap();
    }
    let load = std::process::Command::new("uptime")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    println!("\nload when finished: {load}");
}
