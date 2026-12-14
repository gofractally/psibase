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
//!   has something to sample. With `--cycle <write>:<quiet>` the threads
//!   write for the first of those seconds and are still for the second,
//!   again and again: a burst and then nothing.
//!
//! A value that with the end of its key is at most 128 bytes is kept in the
//! leaf page beside other keys' (the engine's `max_inline_entry`), so that
//! hot and cold bytes share pages and a page with one hot key in it is
//! written again whole; a larger value is an object of its own. The default
//! value is of the second kind.
//!
//! The phases' times are printed as `name start end` (Unix milliseconds),
//! as the chain driver writes them, so that a recording can be cut by them
//! (`segment-sim --from-ms --to-ms`).
//!
//! The store is opened as a node opens its own: nothing pinned, the read
//! cache off (`--read-cache-mb` turns it on, with a pinned cache).
//!
//! The store is made new in `<dir>`, which the run itself makes (it must
//! not exist, the directory it is in must) and removes at the end, also
//! when the run failed, unless `--keep` is given. The recording must not
//! exist either, and the directory it goes to must, before the store's is
//! made: so it cannot lie in `<dir>`. A run that failed leaves what it had
//! recorded, and says so; one that is killed leaves its store too. The run
//! ends early
//! if the store grows past `--max-store-gb`: with the compactor left only
//! the wholly freed segments a store grows by all that is written. A writer
//! that fails stops the others, and a recording that could not be written
//! is a failed run.

#[path = "../trace.rs"]
mod trace;

use psitri::{big, EngineConfig, OpenMode, SyncMode};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const USAGE: &str = "\
Usage: segment-load <dir> <recording> [options]

  <dir>            where the store is made (must not exist, its parent must;
                   removed at the end)
  <recording>      the file the segments are recorded to, four times a second
                   (must not exist, nor <recording>.sessions; its directory must)

  --seconds <s>        how long the keys are written again (default 60)
  --keys <n>           keys of each thread (default 1000000)
  --value <bytes>      the size of a value (default 200; with the end of its key
                       at most 128, it is kept in the leaf page beside others)
  --threads <n>        writer threads, each with its own root (default 1, at most 8)
  --batch <n>          upserts to a commit (default 1000)
  --rate <n>           upserts a second of each thread in the update, while it
                       writes; 0: as fast as they go (default 20000)
  --cycle <w>:<q>      in the update, write for w seconds, then be still for q, and
                       again (default: write all the time)
  --hot <part>:<share> this part of the keys takes this share of the writes and of
                       the reads (default 0.1:0.9; 1:1 is every key alike)
  --reads <n>          keys read in each batch of the update (default 0)
  --compact-mb <n>     the freed space (MiB, 0 to 32) at which the compactor takes a
                       segment; 32 leaves it only the wholly freed ones (default: the
                       engine's own)
  --sealed-ms <n>      the compactor takes a segment only when it has been sealed
                       for this long, in milliseconds (default: the engine's own, 0)
  --read-cache-mb <n>  the read cache on, with a pinned cache of this size (MiB, a
                       multiple of 32; default: off and no segment pinned, as a
                       node's store is)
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
    /// Seconds of writing and of stillness, in turn.
    cycle: Option<(f64, f64)>,
    hot_part: f64,
    hot_share: f64,
    reads: u64,
    compact_mb: Option<u32>,
    sealed_ms: Option<u64>,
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
        cycle: None,
        hot_part: 0.1,
        hot_share: 0.9,
        reads: 0,
        compact_mb: None,
        sealed_ms: None,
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
            "--cycle" => {
                let text = value(&arg)?;
                let (write, quiet) = text
                    .split_once(':')
                    .ok_or("--cycle: <write>:<quiet>, as 30:120")?;
                o.cycle = Some((
                    number(&arg, write.to_string())?,
                    number(&arg, quiet.to_string())?,
                ));
            }
            "--hot" => {
                let text = value(&arg)?;
                let (part, share) = text
                    .split_once(':')
                    .ok_or("--hot: <part>:<share>, as 0.1:0.9")?;
                o.hot_part = number(&arg, part.to_string())?;
                o.hot_share = number(&arg, share.to_string())?;
            }
            "--compact-mb" => o.compact_mb = Some(number(&arg, value(&arg)?)?),
            "--sealed-ms" => o.sealed_ms = Some(number(&arg, value(&arg)?)?),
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
        (0.0..=1e9).contains(&o.seconds),
        "--seconds: 0 to 1000000000",
    )?;
    within(o.keys >= 1, "--keys: at least 1")?;
    within(o.value <= 1 << 20, "--value: at most 1048576")?;
    within((1..=8).contains(&o.threads), "--threads: 1 to 8")?;
    within(o.batch >= 1, "--batch: at least 1")?;
    within(o.rate.is_finite() && o.rate >= 0.0, "--rate: 0 or more")?;
    within(
        o.cycle.is_none_or(|(write, quiet)| {
            (0.001..=1e9).contains(&write) && (0.0..=1e9).contains(&quiet)
        }),
        "--cycle: seconds of writing (over 0) and of stillness (0 or more)",
    )?;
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

/// Of `elapsed` seconds of a phase, those in which the threads write: all
/// of them, or with a cycle the first `write` seconds of every `write +
/// quiet`.
fn writing_seconds(elapsed: f64, cycle: Option<(f64, f64)>) -> f64 {
    match cycle {
        None => elapsed,
        Some((write, quiet)) => {
            let whole = (elapsed / (write + quiet)).floor();
            whole * write + (elapsed - whole * (write + quiet)).min(write)
        }
    }
}

/// How long a thread that has made `upserts` at `rate` a second of writing
/// is to wait, `elapsed` seconds into the phase, before its next batch: not
/// at all, or until it is in a second of writing and its upserts so far are
/// no more than the rate allows. (As seconds from now; with a cycle it is
/// asked again after waiting, a still time may lie in between.)
fn wait_for(upserts: u64, rate: f64, elapsed: f64, cycle: Option<(f64, f64)>) -> f64 {
    let still = match cycle {
        Some((write, quiet)) => {
            let at = elapsed % (write + quiet);
            if at >= write {
                write + quiet - at
            } else {
                0.0
            }
        }
        None => 0.0,
    };
    let ahead = if rate > 0.0 {
        upserts as f64 / rate - writing_seconds(elapsed, cycle)
    } else {
        0.0
    };
    still.max(ahead).max(0.0)
}

fn run(o: &Options) -> Result<(), Box<dyn std::error::Error>> {
    // The recorder makes its files anew: neither may be there (nor a link
    // that leads nowhere, which a file made in its place would follow).
    for file in [o.recording.clone(), trace::sessions_path(&o.recording)] {
        if file.symlink_metadata().is_ok() {
            return Err(format!("{}: is there already", file.display()).into());
        }
    }
    // The directory the recording goes to has to be there before the
    // store's is made: what is there by then is not inside a directory
    // that is not, however the two are written (`..`, links, the case of
    // a letter).
    let beside = match o.recording.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => std::path::Path::new("."),
    };
    if !beside.is_dir() {
        return Err(format!(
            "{}: no such directory, for the recording (it cannot be inside the store's \
             directory, which is made by the run and removed at its end)",
            beside.display()
        )
        .into());
    }
    // The store's directory is made here and not by the engine, which
    // makes every directory that is missing on the way: after that
    // `missing/../there` would name a directory that was there. What this
    // call made, by the name the system has for it, is what is removed.
    std::fs::create_dir(&o.dir).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => format!("{}: is there already", o.dir.display()),
        _ => format!("{}: {e}", o.dir.display()),
    })?;
    let dir = match o.dir.canonicalize() {
        Ok(dir) => dir,
        Err(e) => {
            let _ = std::fs::remove_dir(&o.dir);
            return Err(format!("{}: {e}", o.dir.display()).into());
        }
    };
    let mut outcome = load(o, &dir);
    if !o.keep {
        match (std::fs::remove_dir_all(&dir), &outcome) {
            (Err(e), _) if e.kind() == std::io::ErrorKind::NotFound => {}
            (Err(e), Ok(())) => return Err(format!("{}: {e}", dir.display()).into()),
            (Err(e), Err(failed)) => {
                outcome =
                    Err(format!("{failed} (and the store is left: {}: {e})", dir.display()).into())
            }
            (Ok(()), _) => {}
        }
    }
    if let Err(e) = &outcome {
        let left: Vec<String> = [o.recording.clone(), trace::sessions_path(&o.recording)]
            .iter()
            .filter(|file| file.symlink_metadata().is_ok())
            .map(|file| file.display().to_string())
            .collect();
        if !left.is_empty() {
            outcome = Err(format!(
                "{e} (what was recorded until then is left: {}: remove it before this run is \
                 made again)",
                left.join(", ")
            )
            .into());
        }
    }
    outcome
}

/// The run in `dir`, the store's directory, which is there and empty.
fn load(o: &Options, dir: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut config = big::Config::default();
    config.set_sync_mode(SyncMode::None);
    // As a node opens its store: no segment is pinned and the read cache is
    // off (the engine's own default is a pinned cache of 8 GiB, in which
    // every segment of a store smaller than that is pinned, and the
    // compactor has a threshold of its own for those).
    config.enable_read_cache = 0;
    config.max_pinned_cache_size_mb = 0;
    let db = big::Database::open(dir, OpenMode::CreateOnly, &config)?;
    if let Some(mb) = o.compact_mb {
        db.set_compact_thresholds(mb, mb)?;
        println!("segment-load: the compactor takes a segment at {mb} MiB freed");
    }
    if let Some(ms) = o.sealed_ms {
        db.set_compact_min_sealed_ms(ms)?;
        println!("segment-load: the compactor takes a segment sealed for {ms} ms or more");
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
    // (the error is of one of the recorder's two files, and does not say which)
    let recorder = trace::record(health.clone(), &o.recording)
        .map_err(|e| format!("{} or its .sessions: {e}", o.recording.display()))?;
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
        match (o.rate > 0.0, o.cycle) {
            (true, None) => format!("{} upserts a second each in the update", o.rate),
            (true, Some((write, quiet))) => format!(
                "{} upserts a second each in the update while writing ({write} s of writing, \
                 then {quiet} s still)",
                o.rate
            ),
            (false, None) => "unpaced".to_string(),
            (false, Some((write, quiet))) =>
                format!("unpaced, {write} s of writing, then {quiet} s still"),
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
                    // (a writer that fails stops the others: a recording of
                    // fewer threads than were asked for is not this run's)
                    let fail = |e: psitri::Error| {
                        stop.store(true, Relaxed);
                        e.to_string()
                    };
                    let session = db.start_write_session().map_err(fail)?;
                    let mut draw = Draw(0x9E37_79B9_7F4A_7C15 ^ (thread + 1));
                    let mut value = vec![0u8; o.value];
                    let (mut next, mut written, mut upserts) = (0u64, 0u64, 0u64);
                    let begun = Instant::now();
                    while !stop.load(Relaxed) && (phase == "update" || next < o.keys) {
                        if phase == "update" {
                            // The pace is of the whole phase, not of the
                            // last batch; and the wait is in short pieces,
                            // so that the end of the run is not slept past.
                            let wait =
                                wait_for(upserts, o.rate, begun.elapsed().as_secs_f64(), o.cycle);
                            if wait > 0.0 {
                                std::thread::sleep(Duration::from_secs_f64(wait.min(0.05)));
                                continue;
                            }
                        }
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
                        done.fetch_add(written, Relaxed);
                        upserts += written;
                        written = 0;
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
    // The recorder ends when the store is gone; a recording it could not
    // write is no recording of this run.
    drop(db);
    recorder
        .join()
        .map_err(|_| "the recorder panicked")?
        .map_err(|e| format!("{} or its .sessions: {e}", o.recording.display()))?;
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
            &["a", "b", "--seconds", "1e19"],
            &["a", "b", "--seconds", "nan"],
            &["a", "b", "--cycle", "30"],
            &["a", "b", "--cycle", "0:30"],
            &["a", "b", "--nothing"],
        ] {
            assert!(parsed(bad).is_err(), "{bad:?}");
        }
        let o = parsed(&["a", "b", "--cycle", "30:120"]).unwrap().unwrap();
        assert_eq!(o.cycle, Some((30.0, 120.0)));
    }

    #[test]
    fn the_pace_is_kept_whatever_the_batch() {
        // 100 upserts a second and batches of 1000: after the first batch
        // the next is due ten seconds into the phase, not one.
        assert_eq!(wait_for(0, 100.0, 0.0, None), 0.0);
        assert_eq!(wait_for(1000, 100.0, 0.5, None), 9.5);
        assert_eq!(wait_for(1000, 100.0, 10.0, None), 0.0);
        assert_eq!(wait_for(1000, 100.0, 12.0, None), 0.0);
        // Unpaced: never.
        assert_eq!(wait_for(1 << 40, 0.0, 1.0, None), 0.0);
        // Thirty seconds of writing, then two minutes still.
        let cycle = Some((30.0, 120.0));
        assert_eq!(writing_seconds(10.0, cycle), 10.0);
        assert_eq!(writing_seconds(30.0, cycle), 30.0);
        assert_eq!(writing_seconds(100.0, cycle), 30.0);
        assert_eq!(writing_seconds(160.0, cycle), 40.0);
        assert_eq!(writing_seconds(310.0, cycle), 70.0);
        assert_eq!(writing_seconds(7.0, None), 7.0);
        // In the still time a thread waits for its end, whatever its pace;
        assert_eq!(wait_for(0, 100.0, 40.0, cycle), 110.0);
        assert_eq!(wait_for(0, 0.0, 149.0, cycle), 1.0);
        // while writing, for its pace: 2000 upserts are 20 s of writing.
        assert_eq!(wait_for(2000, 100.0, 5.0, cycle), 15.0);
        assert_eq!(wait_for(2000, 100.0, 25.0, cycle), 0.0);
        // (4000 are 40 s of writing: the ten that are left of them come
        // after the still time, which the next asking finds)
        assert_eq!(wait_for(4000, 100.0, 25.0, cycle), 15.0);
        assert_eq!(wait_for(4000, 100.0, 40.0, cycle), 110.0);
        assert_eq!(wait_for(4000, 100.0, 150.0, cycle), 10.0);
    }

    #[test]
    fn a_run_takes_nothing_that_is_there() {
        let base = std::env::temp_dir().join(format!("segment-load-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let o = |dir: &str, recording: &str| {
            let mut o = parsed(&[
                "a",
                "b",
                "--keys",
                "2000",
                "--seconds",
                "0.5",
                "--rate",
                "4000",
            ])
            .unwrap()
            .unwrap();
            (o.dir, o.recording) = (base.join(dir), base.join(recording));
            o
        };
        let refused = |o: &Options| run(o).err().expect("refused").to_string();
        // A recording that is there is not written over, nor its sessions.
        std::fs::write(base.join("old"), b"a recording").unwrap();
        assert!(refused(&o("store", "old")).ends_with("old: is there already"));
        std::fs::write(base.join("new.sessions"), b"its sessions").unwrap();
        assert!(refused(&o("store", "new")).ends_with("new.sessions: is there already"));
        assert_eq!(std::fs::read(base.join("old")).unwrap(), b"a recording");
        assert_eq!(
            std::fs::read(base.join("new.sessions")).unwrap(),
            b"its sessions"
        );
        assert!(!base.join("store").exists() && !base.join("new").exists());
        std::fs::create_dir(base.join("there")).unwrap();
        std::fs::write(base.join("there/file"), b"kept").unwrap();
        // One inside the store's directory would be removed with it: the
        // directory a recording goes to has to be there before the store's
        // is, however the two are written.
        for inside in ["store/r", "store/../store/r", "there/../store/r"] {
            let said = refused(&o("store", inside));
            assert!(
                said.contains("no such directory, for the recording"),
                "{said}"
            );
            assert!(!base.join("store").exists());
        }
        // A directory that is there is not a new store's, and nothing in it
        // is touched: not by its own name, not by a name that only leads to
        // it once the directories missing on the way were made, and not a
        // link that leads nowhere.
        assert!(refused(&o("there", "r")).ends_with("there: is there already"));
        let said = refused(&o("missing/../there", "r"));
        assert!(said.contains("missing/../there: "), "{said}");
        assert!(!base.join("missing").exists());
        let said = refused(&o("fresh/..", "r"));
        assert!(said.contains("fresh/..: "), "{said}");
        assert!(!base.join("fresh").exists());
        std::os::unix::fs::symlink(base.join("nowhere"), base.join("link")).unwrap();
        assert!(refused(&o("link", "r")).ends_with("link: is there already"));
        // (nor is a recording written through such a link, or its sessions)
        assert!(refused(&o("store", "link")).ends_with("link: is there already"));
        std::os::unix::fs::symlink(base.join("nowhere"), base.join("linked.sessions")).unwrap();
        assert!(refused(&o("store", "linked")).ends_with("linked.sessions: is there already"));
        assert!(base.join("link").symlink_metadata().is_ok() && !base.join("nowhere").exists());
        assert_eq!(std::fs::read(base.join("there/file")).unwrap(), b"kept");
        assert_eq!(std::fs::read(base.join("old")).unwrap(), b"a recording");
        assert!(!base.join("store").exists() && !base.join("r").exists());
        // A recording that cannot be made (its directory takes no file):
        // the run fails, and the store it had made by then is removed.
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir(base.join("closed")).unwrap();
        std::fs::set_permissions(base.join("closed"), std::fs::Permissions::from_mode(0o555))
            .unwrap();
        // (To one who may write anywhere no directory is closed: there the
        // case cannot be made, and is left out.)
        let closed = std::fs::File::create(base.join("closed/probe")).is_err();
        let failed = closed.then(|| refused(&o("store", "closed/r")));
        std::fs::set_permissions(base.join("closed"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
        if let Some(failed) = failed {
            assert!(
                failed.contains("closed/r or its .sessions: ") && !base.join("store").exists(),
                "{failed}"
            );
        }
        // A run: the store is gone at the end, the recording and the
        // sessions' file are there, and it took about its half second.
        let begun = Instant::now();
        run(&o("store", "r")).unwrap();
        assert!(begun.elapsed() < Duration::from_secs(20));
        assert!(!base.join("store").exists());
        assert!(std::fs::metadata(base.join("r")).unwrap().len() > 100);
        let sessions = std::fs::read_to_string(base.join("r.sessions")).unwrap();
        assert!(sessions.starts_with(trace::SESSIONS_HEADER), "{sessions}");
        assert!(
            sessions.lines().any(|line| line.contains(" write ")),
            "{sessions}"
        );
        // With --keep the store stays.
        let mut kept = o("kept", "k");
        kept.keep = true;
        run(&kept).unwrap();
        assert!(base.join("kept").is_dir());
        std::fs::remove_dir_all(&base).unwrap();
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
