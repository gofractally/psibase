//! `segment-load <dir> <recording> [options]`: writes a bare store of the
//! storage engine, with no node around it, and records its segments as
//! `psibrowser --record-segments` records a node's (`../trace.rs`, the same
//! recorder), for `segment-sim`.
//!
//! A node at one block a second fills a segment in a minute or more, and a
//! recording of an hour has some forty: thin, for judging a compaction
//! rule. This writes at the engine's speed or at a pace of one's choosing,
//! and what makes the bytes is all here:
//!
//! * `insert`: every writer thread, each with a write session and a root of
//!   its own, inserts its keys (8 bytes) with values of one size, a commit
//!   every batch.
//! * `update`: for the seconds asked, each thread upserts keys of its own
//!   again, a batch to a commit. A part of the keys is hot: it takes a
//!   share of the writes (by default a tenth of the keys takes nine tenths
//!   of them), the rest are taken evenly. A value that is written again
//!   frees the one before it and the nodes on the way to it, so a segment
//!   loses what was hot in it soon and what was cold in it slowly, which is
//!   what a compaction rule has to tell apart. With `--reads` each batch
//!   also reads that many keys, picked the same way, so that a read cache
//!   has something to sample.
//!
//! The phases' times are printed as `name start end` (Unix milliseconds),
//! as the chain driver writes them, so that a recording can be cut by them
//! (`segment-sim --from-ms --to-ms`).
//!
//! The store is made new in `<dir>`, which must not exist, and is removed
//! at the end unless `--keep` is given. The run ends early if the store
//! grows past `--max-store-gb`: with the compactor left only the wholly
//! freed segments a store grows by all that is written.

#[path = "../trace.rs"]
mod trace;

use psitri::{big, EngineConfig, OpenMode, SyncMode};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const USAGE: &str = "\
Usage: segment-load <dir> <recording> [options]

  <dir>            where the store is made (must not exist; removed at the end)
  <recording>      the file the segments are recorded to, four times a second

  --seconds <s>        how long the keys are written again (default 60)
  --keys <n>           keys of each thread (default 1000000)
  --value <bytes>      the size of a value (default 200)
  --threads <n>        writer threads, each with its own root (default 1, at most 8)
  --batch <n>          upserts to a commit (default 1000)
  --rate <n>           upserts a second of each thread in the update; 0: as fast as
                       they go (default 20000)
  --hot <part>:<share> this part of the keys takes this share of the writes and of
                       the reads (default 0.1:0.9; 1:1 is every key alike)
  --reads <n>          keys read in each batch of the update (default 0)
  --compact-mb <n>     the freed space (MiB, 0 to 32) at which the compactor takes a
                       segment; 32 leaves it only the wholly freed ones (default: the
                       engine's own)
  --read-cache-mb <n>  the read cache on, with a pinned cache of this size (MiB, a
                       multiple of 32; default: off)
  --max-store-gb <n>   end the run when the store is larger than this (default 16)
  --keep               do not remove the store at the end
";

struct Options {
    dir: PathBuf,
    recording: PathBuf,
    seconds: f64,
    keys: u64,
    value: usize,
    threads: u64,
    batch: u64,
    rate: f64,
    hot_part: f64,
    hot_share: f64,
    reads: u64,
    compact_mb: Option<u32>,
    read_cache_mb: Option<u64>,
    max_store_bytes: u64,
    keep: bool,
}

fn options(args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut o = Options {
        dir: PathBuf::new(),
        recording: PathBuf::new(),
        seconds: 60.0,
        keys: 1_000_000,
        value: 200,
        threads: 1,
        batch: 1000,
        rate: 20_000.0,
        hot_part: 0.1,
        hot_share: 0.9,
        reads: 0,
        compact_mb: None,
        read_cache_mb: None,
        max_store_bytes: 16 << 30,
        keep: false,
    };
    let mut places = Vec::new();
    let mut args = args;
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        fn number<T: std::str::FromStr>(name: &str, text: String) -> Result<T, String>
        where
            T::Err: std::fmt::Display,
        {
            text.parse::<T>().map_err(|e| format!("{name}: {e}"))
        }
        match arg.as_str() {
            "--help" | "-h" => return Ok(None),
            "--seconds" => o.seconds = number(&arg, value(&arg)?)?,
            "--keys" => o.keys = number(&arg, value(&arg)?)?,
            "--value" => o.value = number(&arg, value(&arg)?)?,
            "--threads" => o.threads = number(&arg, value(&arg)?)?,
            "--batch" => o.batch = number(&arg, value(&arg)?)?,
            "--rate" => o.rate = number(&arg, value(&arg)?)?,
            "--reads" => o.reads = number(&arg, value(&arg)?)?,
            "--hot" => {
                let text = value(&arg)?;
                let (part, share) = text
                    .split_once(':')
                    .ok_or("--hot: <part>:<share>, as 0.1:0.9")?;
                o.hot_part = number(&arg, part.to_string())?;
                o.hot_share = number(&arg, share.to_string())?;
            }
            "--compact-mb" => o.compact_mb = Some(number(&arg, value(&arg)?)?),
            "--read-cache-mb" => o.read_cache_mb = Some(number(&arg, value(&arg)?)?),
            "--max-store-gb" => {
                let gb: u64 = number(&arg, value(&arg)?)?;
                o.max_store_bytes = gb.saturating_mul(1 << 30);
            }
            "--keep" => o.keep = true,
            _ if arg.starts_with("--") => return Err(format!("no option {arg}")),
            _ => places.push(arg),
        }
    }
    let [dir, recording] = places.as_slice() else {
        return Err("a directory for the store and a file for the recording".into());
    };
    (o.dir, o.recording) = (PathBuf::from(dir), PathBuf::from(recording));
    let within = |ok: bool, what: &str| if ok { Ok(()) } else { Err(what.to_string()) };
    within(
        o.seconds.is_finite() && o.seconds >= 0.0,
        "--seconds: 0 or more",
    )?;
    within(o.keys >= 1, "--keys: at least 1")?;
    within(o.value <= 1 << 20, "--value: at most 1048576")?;
    within((1..=8).contains(&o.threads), "--threads: 1 to 8")?;
    within(o.batch >= 1, "--batch: at least 1")?;
    within(o.rate.is_finite() && o.rate >= 0.0, "--rate: 0 or more")?;
    within(
        o.hot_part > 0.0 && o.hot_part <= 1.0 && (0.0..=1.0).contains(&o.hot_share),
        "--hot: a part over 0 and to 1, a share from 0 to 1",
    )?;
    within(
        o.compact_mb.is_none_or(|mb| mb <= 32),
        "--compact-mb: 0 to 32 (the size of a segment)",
    )?;
    within(
        o.read_cache_mb
            .is_none_or(|mb| mb >= 32 && mb % 32 == 0 && mb <= 32 << 20),
        "--read-cache-mb: a multiple of 32 (the pinned cache is whole segments)",
    )?;
    Ok(Some(o))
}

/// The keys of a thread are spread over the key space, as the engine's own
/// writer benchmark spreads them.
fn key(thread: u64, index: u64) -> [u8; 8] {
    ((thread << 56) | index)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .to_be_bytes()
}

/// xorshift64*: the same keys in the same order for the same options.
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// One of `keys` keys: with a chance of `share` one of the first `hot`,
    /// else one of the others (of all, where there are no others).
    fn pick(&mut self, keys: u64, hot: u64, share: f64) -> u64 {
        let chance = (self.next() >> 11) as f64 / (1u64 << 53) as f64;
        let place = self.next();
        if chance < share || hot >= keys {
            place % hot.min(keys)
        } else {
            hot + place % (keys - hot)
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn run(o: &Options) -> Result<(), Box<dyn std::error::Error>> {
    if o.dir.exists() {
        return Err(format!("{}: is there already", o.dir.display()).into());
    }
    let mut config = big::Config::default();
    config.set_sync_mode(SyncMode::None);
    let db = big::Database::open(&o.dir, OpenMode::CreateOnly, &config)?;
    if let Some(mb) = o.compact_mb {
        db.set_compact_thresholds(mb, mb)?;
        println!("segment-load: the compactor takes a segment at {mb} MiB freed");
    }
    if let Some(mb) = o.read_cache_mb {
        let mut settings = db.read_cache_settings()?;
        settings.enabled = true;
        settings.pinned_cache_mb = mb;
        db.set_read_cache_settings(settings)?;
        println!(
            "segment-load: the read cache is on, with a pinned cache of {mb} MiB ({} segments)",
            mb / 32
        );
    }
    let health = db.health_reader()?;
    let recorder = trace::record(health.clone(), &o.recording)?;
    let hot = ((o.keys as f64 * o.hot_part).ceil() as u64).clamp(1, o.keys);
    println!(
        "segment-load: {} thread(s), {} keys each ({} of them hot, taking {:.0} % of the \
         writes), values of {} bytes, {} upserts to a commit, {}",
        o.threads,
        o.keys,
        hot,
        o.hot_share * 100.0,
        o.value,
        o.batch,
        if o.rate > 0.0 {
            format!("{} upserts a second each in the update", o.rate)
        } else {
            "unpaced".to_string()
        }
    );
    let too_large = AtomicBool::new(false);
    for phase in ["insert", "update"] {
        let (stop, done, read) = (AtomicBool::new(false), AtomicU64::new(0), AtomicU64::new(0));
        let (start_ms, started) = (now_ms(), Instant::now());
        std::thread::scope(|scope| -> Result<(), String> {
            let mut writers = Vec::new();
            for thread in 0..o.threads {
                let (db, stop, done, read) = (&db, &stop, &done, &read);
                writers.push(scope.spawn(move || -> Result<(), String> {
                    let fail = |e: psitri::Error| e.to_string();
                    let session = db.start_write_session().map_err(fail)?;
                    let mut draw = Draw(0x9E37_79B9_7F4A_7C15 ^ (thread + 1));
                    let mut value = vec![0u8; o.value];
                    let (mut next, mut written, mut batches) = (0u64, 0u64, 0u64);
                    let begun = Instant::now();
                    while !stop.load(Relaxed) && (phase == "update" || next < o.keys) {
                        let mut tx = session.start_transaction(thread as u32).map_err(fail)?;
                        for _ in 0..o.batch {
                            let index = if phase == "insert" {
                                if next == o.keys {
                                    break;
                                }
                                next += 1;
                                next - 1
                            } else {
                                draw.pick(o.keys, hot, o.hot_share)
                            };
                            // (a value that differs from the one before it)
                            let stamp = draw.next().to_le_bytes();
                            let n = stamp.len().min(value.len());
                            value[..n].copy_from_slice(&stamp[..n]);
                            tx.upsert(&key(thread, index), &value).map_err(fail)?;
                            written += 1;
                        }
                        if phase == "update" {
                            for _ in 0..o.reads {
                                let index = draw.pick(o.keys, hot, o.hot_share);
                                tx.get_with(&key(thread, index), |_| ()).map_err(fail)?;
                            }
                            read.fetch_add(o.reads, Relaxed);
                        }
                        tx.commit().map_err(fail)?;
                        done.fetch_add(o.batch.min(written), Relaxed);
                        written = 0;
                        if phase == "update" && o.rate > 0.0 {
                            // The pace is of the whole phase, not of the
                            // last batch: when the next one is due to begin.
                            batches += 1;
                            let due = begun
                                + Duration::from_secs_f64(batches as f64 * o.batch as f64 / o.rate);
                            if let Some(wait) = due.checked_duration_since(Instant::now()) {
                                std::thread::sleep(wait.min(Duration::from_secs(1)));
                            }
                        }
                    }
                    Ok(())
                }));
            }
            // This thread watches the time and the store's size.
            let limit = (phase == "update").then(|| Duration::from_secs_f64(o.seconds));
            while writers.iter().any(|writer| !writer.is_finished()) {
                std::thread::sleep(Duration::from_millis(50));
                if limit.is_some_and(|limit| started.elapsed() >= limit) {
                    stop.store(true, Relaxed);
                }
                if health
                    .sample()
                    .is_some_and(|health| health.store_bytes > o.max_store_bytes)
                {
                    too_large.store(true, Relaxed);
                    stop.store(true, Relaxed);
                }
            }
            for writer in writers {
                writer.join().map_err(|_| "a writer panicked")??;
            }
            Ok(())
        })?;
        let seconds = started.elapsed().as_secs_f64();
        let store = health.sample().map_or(0, |health| health.store_bytes);
        println!(
            "{phase} {start_ms} {} {} upserts and {} reads in {seconds:.1} s ({:.0} upserts/s); \
             the store is {:.1} MiB",
            now_ms(),
            done.load(Relaxed),
            read.load(Relaxed),
            done.load(Relaxed) as f64 / seconds.max(0.001),
            store as f64 / (1 << 20) as f64
        );
        if too_large.load(Relaxed) {
            println!(
                "segment-load: the store is larger than {} GiB: ended here",
                o.max_store_bytes >> 30
            );
            break;
        }
    }
    // The recorder ends when the store is gone.
    drop(db);
    recorder.join().map_err(|_| "the recorder panicked")?;
    if !o.keep {
        std::fs::remove_dir_all(&o.dir)?;
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    match options(std::env::args().skip(1)) {
        Ok(Some(o)) => match run(&o) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("segment-load: {e}");
                std::process::ExitCode::FAILURE
            }
        },
        Ok(None) => {
            print!("{USAGE}");
            std::process::ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("segment-load: {message}\n\n{USAGE}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Option<Options>, String> {
        options(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn the_options_are_what_the_engine_and_the_run_can_take() {
        let o = parsed(&["store", "file"]).unwrap().unwrap();
        assert_eq!(
            (o.dir.to_str(), o.recording.to_str()),
            (Some("store"), Some("file"))
        );
        assert_eq!(
            (o.keys, o.value, o.threads, o.batch),
            (1_000_000, 200, 1, 1000)
        );
        assert_eq!((o.compact_mb, o.read_cache_mb, o.keep), (None, None, false));
        let o = parsed(&[
            "--hot",
            "0.25:0.5",
            "s",
            "--compact-mb",
            "32",
            "--read-cache-mb",
            "64",
            "f",
            "--max-store-gb",
            "2",
            "--keep",
            "--rate",
            "0",
        ])
        .unwrap()
        .unwrap();
        assert_eq!((o.hot_part, o.hot_share), (0.25, 0.5));
        assert_eq!((o.compact_mb, o.read_cache_mb), (Some(32), Some(64)));
        assert_eq!((o.max_store_bytes, o.keep, o.rate), (2 << 30, true, 0.0));
        assert!(parsed(&["--help"]).unwrap().is_none());
        for bad in [
            &["store"][..],
            &["a", "b", "c"],
            &["a", "b", "--threads", "9"],
            &["a", "b", "--threads", "0"],
            &["a", "b", "--compact-mb", "33"],
            &["a", "b", "--read-cache-mb", "48"],
            &["a", "b", "--read-cache-mb", "0"],
            &["a", "b", "--hot", "0:1"],
            &["a", "b", "--hot", "0.5"],
            &["a", "b", "--keys", "0"],
            &["a", "b", "--seconds"],
            &["a", "b", "--nothing"],
        ] {
            assert!(parsed(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_hot_keys_take_their_share() {
        let mut draw = Draw(7);
        let (keys, hot) = (1000u64, 100u64);
        let mut in_hot = 0;
        let mut seen = vec![false; keys as usize];
        for _ in 0..100_000 {
            let index = draw.pick(keys, hot, 0.9);
            assert!(index < keys);
            seen[index as usize] = true;
            in_hot += u64::from(index < hot);
        }
        assert!((89_000..91_000).contains(&in_hot), "{in_hot}");
        assert!(seen.iter().all(|seen| *seen), "every key is written");
        // Every key alike: no key is out of reach, and none is "the others".
        let mut draw = Draw(7);
        assert!((0..10_000).all(|_| draw.pick(10, 10, 1.0) < 10));
        assert!((0..10_000).all(|_| draw.pick(10, 20, 0.0) < 10));
        // One thread's keys are not another's.
        assert_ne!(key(0, 5), key(1, 5));
        assert_ne!(key(0, 5), key(0, 6));
    }
}
