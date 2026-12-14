//! `segment-sim <recording> [policy ...]`: replays a recording of a store's
//! segments (`../trace.rs`) under compaction policies and says what each
//! would have cost and kept.
//!
//! # What is replayed
//!
//! The recording has, four times a second, the bytes freed in every
//! segment. A segment's *life* runs from its being taken for writing to
//! its being free again; over a life the freed bytes only grow, and that
//! curve is what the data in it did, wherever a compactor might have put
//! it: when a byte dies does not depend on which segment holds it.
//!
//! A policy looks at every sealed segment at every frame and says "move it
//! now" or not. Moving costs a write of what is still live in it; the
//! survivors go to a segment of the compactor's own, where they keep dying
//! as their source's curve says (a survivor's share of its source's later
//! frees). Those segments are judged by the same policy in their turn. A
//! segment with nothing live in it is released at no cost by any policy.
//!
//! Every policy sits under the engine's gate, as the rule it stands for
//! does in the engine (`sal/src/compactor.rs`, `compact_threshold_pass`):
//! a pass of the compactor takes the 8 youngest of the segments the rule
//! names, and only if what is dead in them comes to a whole segment; a
//! wholly freed segment waits at that gate too. `--no-gate` lifts it, to
//! see what the gate costs or saves. (The engine adds to that sum the freed
//! bytes of a segment that a younger one then pushes out of the 8; this
//! program sums the 8 it takes.)
//!
//! # What comes out, per policy
//!
//! * **copied**: bytes the compactor wrote; and the write amplification,
//!   (written + copied) / written. `written` is what the sessions that are
//!   not the store's own put into the segments by the engine's counters
//!   (allocated, less the background sessions' part and what syncs left
//!   unused); in a recording without counters, the sealed segments, each
//!   taken to be full.
//! * **dead held**: bytes that were dead and still held, on average over
//!   the recording and at their peak; and as a share of what was held.
//! * **bloat**: what was held (segments, whole) over what was live in it,
//!   on average and at its peak. The unwritten rest of a segment that is
//!   being written counts as live, here as in the monitor.
//! * **segments held**: at the end and at the peak.
//!
//! # What went through
//!
//! Before the policies, the report says what the store was doing while it
//! was recorded, from the engine's counters in the first frame and in the
//! last (a recording of version 2 or later): what users read and wrote, what the
//! sessions allocated and what part of that the background sessions and
//! the syncs' padding were, and how well the read cache had parted what is
//! read from what is not: the share of the reads of objects that found
//! theirs in a pinned segment, against the share of the live bytes that is
//! pinned (their quotient is the lift, a rough figure: the reads count one
//! an object whatever its size, the bytes are all the live ones). The reads
//! are of objects of at most 4 KiB (those the cache may move) and are
//! estimates from the reads the cache samples; with the cache off there are
//! none.
//!
//! # What this cannot say
//!
//! The recording was made with a compactor running. A life that the real
//! compactor ended (it moved the survivors away) shows as "all freed" from
//! then on, which makes every policy look cheaper and the data look
//! shorter-lived than it was. A recording made with the compactor taking
//! only wholly freed segments (threshold = segment size) has no such
//! lives; the report counts the lives that ended with data in them so that
//! one can tell. (The option that sets the threshold is put on a store
//! that is already running: a pass the compactor had begun ends under the
//! thresholds it began with, so the first seconds of such a recording can
//! still have one.) The compactor is also taken to be instant and
//! unlimited, and a sealed segment is taken to be full: what a session left
//! unwritten of a segment it gave up is freed bytes in the recording, and
//! dead bytes here, from the frame the segment is sealed in.
//!
//! With the read cache on, an object the cache moves is freed where it was
//! and written where it goes: here that is a death and a new write like any
//! other. What a policy is said to copy is still what a compactor would
//! have copied; but what was "written" then includes what the cache wrote,
//! and some of what looks like data dying is data moving. Compare policies
//! on a recording made with the cache off first.

#[path = "../trace.rs"]
mod trace;

use std::collections::BTreeMap;
use trace::{
    Io, Reader, FLAG_USER_READ_NOT_COUNTED, STATE_ACTIVE, STATE_FREE, STATE_PENDING, STATE_PINNED,
    STATE_QUEUED, STATE_READ_ONLY,
};

/// What a policy is shown of a segment.
#[derive(Debug, Clone, Copy)]
struct Seen {
    /// Bytes dead in it now
    dead: f64,
    /// Bytes it held when it was sealed
    capacity: f64,
    /// Bytes freed a second lately (an average over [`Rates::fast_s`])
    fast: f64,
    /// and over [`Rates::slow_s`]
    slow: f64,
    /// Seconds since it was sealed
    sealed_for: f64,
    /// Seconds since its dead bytes last grew
    quiet_for: f64,
}

#[derive(Debug, Clone, Copy)]
enum Policy {
    /// Move a segment once this share of it is dead (today's rule: 0.5).
    Fixed { share: f64 },
    /// The share falls in a line from `from` to `to` over `over_s` seconds
    /// of quiet (no byte freed in it).
    Quiet { from: f64, to: f64, over_s: f64 },
    /// Move it when what is dead in it is more than its present rate of
    /// freeing would free in `patience_s` seconds, and at least `floor` of
    /// it is dead. The rate is the larger of two averages of what is freed
    /// in it a second, a fast one and a slow one ([`Rates`]).
    ///
    /// `from_sealing`: the averages begin when the segment is sealed, at
    /// the freed count it has then, and are the means of what they have
    /// seen since; and nothing is moved before it has been sealed for
    /// `warm_s` seconds (a rate has to be seen before it is acted on).
    /// Without it (`rate-from-zero`, as this program first had the rule) the
    /// averages run from the segment's first frame and from 0, so that all
    /// that is freed at sealing (the rest of a segment its session left
    /// unwritten) is a burst of freeing in that quarter of a second, and an
    /// average over an hour is next to nothing for most of its first hour.
    Rate {
        patience_s: f64,
        floor: f64,
        warm_s: f64,
        from_sealing: bool,
    },
}

impl Policy {
    fn moves(&self, s: &Seen) -> bool {
        let share = s.dead / s.capacity.max(1.0);
        match *self {
            Policy::Fixed { share: at } => share >= at,
            Policy::Quiet { from, to, over_s } => {
                let t = (s.quiet_for / over_s).clamp(0.0, 1.0);
                share >= from + (to - from) * t
            }
            Policy::Rate {
                patience_s,
                floor,
                warm_s,
                ..
            } => {
                s.sealed_for >= warm_s
                    && share >= floor
                    && s.dead >= patience_s * s.fast.max(s.slow)
            }
        }
    }

    /// Whether a segment's averages begin at its sealing (see
    /// [`Policy::Rate`]).
    fn rate_from_sealing(&self) -> bool {
        matches!(
            self,
            Policy::Rate {
                from_sealing: true,
                ..
            }
        )
    }

    fn parse(text: &str) -> Result<Policy, String> {
        let (name, rest) = text.split_once(':').unwrap_or((text, ""));
        let mut values = BTreeMap::new();
        for part in rest.split(',').filter(|p| !p.is_empty()) {
            let (key, value) = part
                .split_once('=')
                .ok_or(format!("{text}: {part} is not key=value"))?;
            values.insert(
                key,
                value
                    .parse::<f64>()
                    .map_err(|e| format!("{text}: {key}: {e}"))?,
            );
        }
        let mut take = |key: &str, default: f64| values.remove(key).unwrap_or(default);
        let policy = match name {
            "fixed" => Policy::Fixed {
                share: take("share", 0.5),
            },
            "quiet" => Policy::Quiet {
                from: take("from", 0.5),
                to: take("to", 0.05),
                over_s: take("over", 86400.0),
            },
            "rate" => Policy::Rate {
                patience_s: take("patience", 600.0),
                floor: take("floor", 0.05),
                warm_s: take("warm", 30.0),
                from_sealing: true,
            },
            "rate-from-zero" => Policy::Rate {
                patience_s: take("patience", 600.0),
                floor: take("floor", 0.05),
                warm_s: 0.0,
                from_sealing: false,
            },
            _ => {
                return Err(format!(
                    "{text}: no policy named {name} (fixed, quiet, rate, rate-from-zero)"
                ))
            }
        };
        match values.keys().next() {
            Some(key) => Err(format!("{text}: {name} has no {key}")),
            None => Ok(policy),
        }
    }
}

/// How the averages of the rate are kept.
#[derive(Debug, Clone, Copy)]
struct Rates {
    fast_s: f64,
    slow_s: f64,
}

/// One life of a recorded segment: its freed bytes at each frame from
/// `first` on (the last value holds after the recording's view of it ends).
struct Life {
    first: usize,
    freed: Vec<u32>,
    /// The frame it became read-only at, if it did
    sealed: Option<usize>,
    /// It was free again with data still in it by the recording's count:
    /// the real compactor moved its survivors.
    ended_live: bool,
}

impl Life {
    fn freed_at(&self, frame: usize, segment_bytes: f64) -> f64 {
        if frame < self.first {
            return 0.0;
        }
        match self.freed.get(frame - self.first) {
            Some(freed) => f64::from(*freed),
            // After its end: all of it is dead (it was released).
            None => segment_bytes,
        }
    }
}

/// What went through the store while it was recorded.
struct Through {
    /// The engine's counters at the first frame and at the last.
    first: Io,
    last: Io,
    /// Whether the engine that was recorded counted the bytes users read
    /// (the frames' flag): where it did not, that figure's 0 is no rate.
    read_counted: bool,
    /// Live bytes, and those of them in pinned segments, on average over
    /// the frames: a segment's size less what is freed in it, for every
    /// segment that holds data. (The recording has no more: the unwritten
    /// tail of a segment that is being written counts as live.)
    live: f64,
    pinned: f64,
    /// The estimated reads of each segment's place between the first frame
    /// and the last.
    reads: Vec<f64>,
}

impl Through {
    /// The share of the reads of objects that found theirs in a pinned
    /// segment, as the reads the read cache sampled have it (it samples
    /// reads of objects of at most 4 KiB, those it may move). `None` without
    /// samples.
    fn hot_share(&self) -> Option<f64> {
        let hot = self.last.hot_reads.saturating_sub(self.first.hot_reads) as f64;
        let cold = self.last.cold_reads.saturating_sub(self.first.cold_reads) as f64;
        (hot + cold > 0.0).then(|| hot / (hot + cold))
    }

    /// The hot share over the pinned share of the live bytes: how many
    /// times more of the reads the pinned segments took than they would
    /// have if reads fell on live bytes evenly. Rough: the reads are of
    /// objects of at most 4 KiB, one a read whatever the object's size, and
    /// the live bytes are all of them.
    fn lift(&self) -> Option<f64> {
        let share = self.hot_share()?;
        (self.live > 0.0 && self.pinned > 0.0).then(|| share / (self.pinned / self.live))
    }

    /// Bytes written into the segments for each byte the users gave.
    fn write_amplification(&self) -> Option<f64> {
        let users = self
            .last
            .user_write_bytes
            .saturating_sub(self.first.user_write_bytes);
        let allocated = self
            .last
            .allocated_bytes
            .saturating_sub(self.first.allocated_bytes);
        let padding = self
            .last
            .sync_padding_bytes
            .saturating_sub(self.first.sync_padding_bytes);
        (users > 0).then(|| allocated.saturating_sub(padding) as f64 / users as f64)
    }

    /// How many of the segments that were read the most make a tenth of
    /// the segments' places in the file (free ones are places too), and the
    /// share of all the estimated reads they took. `None` where nothing was
    /// read.
    fn most_read(&self) -> Option<(usize, f64)> {
        let all: f64 = self.reads.iter().sum();
        if all <= 0.0 {
            return None;
        }
        let mut reads = self.reads.clone();
        reads.sort_by(|a, b| b.total_cmp(a));
        let tenth = self.reads.len().div_ceil(10);
        Some((tenth, reads[..tenth].iter().sum::<f64>() / all))
    }
}

struct Recording {
    segment_bytes: f64,
    times_ms: Vec<u64>,
    lives: Vec<Life>,
    bytes_written: (u64, u64),
    /// `None`: a recording of version 1, which has no such figures.
    through: Option<Through>,
}

/// The most the segments' curves of one recording may take in memory: a
/// value (four bytes) for every frame of every life. A day at four frames a
/// second of a store of 3000 segments is this much; a damaged or made-up
/// file can ask for any amount in a few megabytes, and is refused here.
const MOST_CURVE_VALUES: usize = 1 << 30;

/// The part of a recording that is replayed: the frames whose time (Unix
/// milliseconds) is from the first of these to the second.
type Window = (u64, u64);
const ALL: Window = (0, u64::MAX);

fn read(path: &str, window: Window) -> Result<Recording, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let input = std::io::BufReader::with_capacity(1 << 20, file);
    read_within(path, input, window, MOST_CURVE_VALUES)
}

fn read_within(
    path: &str,
    input: impl std::io::Read,
    window: Window,
    most: usize,
) -> Result<Recording, String> {
    let mut reader = Reader::new(input).map_err(|e| format!("{path}: {e}"))?;
    let mut values = 0usize;
    let segment_bytes = reader.header.segment_bytes as f64;
    let mut times_ms = Vec::new();
    let mut lives: Vec<Life> = Vec::new();
    // The life each segment's place is in now.
    let mut current: Vec<Option<usize>> = Vec::new();
    let mut written = None;
    let mut last_written = 0;
    let mut through: Option<Through> = None;
    let mut reads_first: Vec<f64> = Vec::new();
    while let Some(store) = reader.next_frame().map_err(|e| format!("{path}: {e}"))? {
        // (a frame before the window is read all the same: the frames after
        // it say only what changed)
        if store.time_ms < window.0 {
            continue;
        }
        if store.time_ms > window.1 {
            break;
        }
        let frame = times_ms.len();
        times_ms.push(store.time_ms);
        written.get_or_insert(store.bytes_written);
        last_written = store.bytes_written;
        if reader.version >= 2 {
            let through = through.get_or_insert_with(|| {
                reads_first = reader.reads.clone();
                Through {
                    first: store.io,
                    last: store.io,
                    read_counted: store.flags & FLAG_USER_READ_NOT_COUNTED == 0,
                    live: 0.0,
                    pinned: 0.0,
                    reads: Vec::new(),
                }
            });
            through.last = store.io;
            for segment in &reader.segments {
                if segment.state & (STATE_FREE | STATE_PENDING | STATE_QUEUED) != 0 {
                    continue;
                }
                let live = (segment_bytes - f64::from(segment.freed)).max(0.0);
                through.live += live;
                if segment.state & STATE_PINNED != 0 {
                    through.pinned += live;
                }
            }
            through.reads.clear();
            through.reads.extend(
                reader
                    .reads
                    .iter()
                    .enumerate()
                    .map(|(place, now)| (now - reads_first.get(place).unwrap_or(&0.0)).max(0.0)),
            );
        }
        current.resize(reader.segments.len(), None);
        for (place, segment) in reader.segments.iter().enumerate() {
            let free = segment.state & STATE_FREE != 0;
            let emptied = segment.state & STATE_PENDING != 0;
            match current[place] {
                Some(life) if free || emptied => {
                    // The end of a life. With data in it by the count, the
                    // real compactor took the rest away.
                    let last = lives[life].freed.last().copied().unwrap_or(0);
                    lives[life].ended_live = f64::from(last) < segment_bytes * 0.999;
                    current[place] = None;
                }
                Some(life) => {
                    let life = &mut lives[life];
                    // Freed bytes do not shrink within a life; a smaller
                    // number is a new life the frames did not show the
                    // start of.
                    if life.freed.last().is_some_and(|last| segment.freed < *last) {
                        current[place] = None;
                    } else {
                        life.freed.push(segment.freed);
                        if life.sealed.is_none() && segment.state & STATE_READ_ONLY != 0 {
                            life.sealed = Some(frame);
                        }
                        continue;
                    }
                }
                None => {}
            }
            if current[place].is_none()
                && !free
                && !emptied
                && segment.state & (STATE_ACTIVE | STATE_READ_ONLY) != 0
            {
                current[place] = Some(lives.len());
                lives.push(Life {
                    first: frame,
                    freed: vec![segment.freed],
                    sealed: (segment.state & STATE_READ_ONLY != 0).then_some(frame),
                    ended_live: false,
                });
            }
        }
        // A life still running keeps its place in step with the frames.
        for life in current.iter().flatten() {
            let life = &mut lives[*life];
            if life.first + life.freed.len() <= frame {
                let last = *life.freed.last().expect("a life has a first value");
                life.freed.push(last);
            }
            values += 1;
        }
        if values > most {
            return Err(format!(
                "{path}: too much for this program: more than {most} values of segments' \
                 curves by frame {frame} (cut the recording, or record a shorter time)"
            ));
        }
    }
    // A life the recording ended in the middle of holds its last value.
    for life in current.iter().flatten() {
        let life = &mut lives[*life];
        let last = *life.freed.last().expect("a life has a first value");
        life.freed.resize(times_ms.len() - life.first + 1, last);
    }
    for (index, life) in lives.iter_mut().enumerate() {
        if !current.contains(&Some(index)) {
            continue;
        }
        // (marks a life that is still running at the end: its curve holds)
        let _ = life;
    }
    if times_ms.len() < 2 {
        return Err(format!("{path}: fewer than two frames"));
    }
    if let Some(through) = &mut through {
        // (sums over the frames, to averages)
        through.live /= times_ms.len() as f64;
        through.pinned /= times_ms.len() as f64;
    }
    Ok(Recording {
        segment_bytes,
        times_ms,
        lives,
        bytes_written: (written.unwrap_or(0), last_written),
        through,
    })
}

/// A share of a recorded life's survivors, wherever they are now.
#[derive(Clone, Copy)]
struct Part {
    life: usize,
    share: f64,
}

/// A segment the simulation holds: a recorded one that was not moved (one
/// part, the whole life), or one of the compactor's own.
struct Held {
    parts: Vec<Part>,
    /// What it held when it was sealed (live bytes then)
    capacity: f64,
    sealed_at: Option<usize>,
    fast: f64,
    slow: f64,
    /// What is left, in each average, of the 0 it began at: an average that
    /// began at a segment's sealing is divided by what is not ([`Held::rate`]).
    fast_start: f64,
    slow_start: f64,
    dead_before: f64,
    quiet_since: usize,
}

impl Held {
    fn new(parts: Vec<Part>, capacity: f64, sealed_at: Option<usize>, frame: usize) -> Held {
        Held {
            parts,
            capacity,
            sealed_at,
            fast: 0.0,
            slow: 0.0,
            fast_start: 1.0,
            slow_start: 1.0,
            dead_before: 0.0,
            quiet_since: frame,
        }
    }

    /// An average that began at 0 when the segment was sealed, as the mean
    /// of what it has seen: without this the average over an hour says
    /// almost nothing was freed for most of its first hour, whatever was.
    fn rate(average: f64, start: f64) -> f64 {
        if start < 1.0 {
            average / (1.0 - start)
        } else {
            0.0
        }
    }
}

#[derive(Debug, Default, Clone)]
struct Outcome {
    copied: f64,
    written: f64,
    dead_sum: f64,
    dead_peak: f64,
    live_sum: f64,
    /// The most that what was held was of what was live in it.
    bloat_peak: f64,
    held_sum: f64,
    held_peak: usize,
    held_end: usize,
    moves: u64,
    frames: usize,
}

/// The engine's footer of a segment (`sal::SEGMENT_FOOTER_SIZE`): never data
/// and never freed, so the freed bytes of a wholly freed segment are its
/// size less this.
const FOOTER_BYTES: f64 = 64.0;

/// How many segments one pass of the engine's compactor takes at most (its
/// pass over the segments that are not pinned: `compact_threshold_pass`).
const PASS_SEGMENTS: usize = 8;

/// Replays `recording` under `policy`. `gate`: the engine's compactor moves
/// nothing in a pass unless the segments it would take (the
/// [`PASS_SEGMENTS`] youngest of those the rule names) have a whole
/// segment's worth dead between them (`sal/src/compactor.rs`,
/// `compact_threshold_pass`); a wholly freed segment waits at that gate
/// like any other. Without it every segment the rule names is moved in the
/// frame it is named, and one with nothing live is released at once.
fn simulate(recording: &Recording, policy: Policy, rates: Rates, gate: bool) -> Outcome {
    // What a segment can hold: all of it but the footer.
    let size = (recording.segment_bytes - FOOTER_BYTES).max(1.0);
    let live_of = |part: &Part, frame: usize| {
        part.share * (size - recording.lives[part.life].freed_at(frame, size)).max(0.0)
    };
    let from_sealing = policy.rate_from_sealing();
    let mut held: Vec<Held> = Vec::new();
    let mut outcome = Outcome::default();
    // The compactor's segment being filled.
    let mut filling: Vec<Part> = Vec::new();
    let mut filled = 0.0;
    let mut next_life = 0;
    let mut by_start: Vec<usize> = (0..recording.lives.len()).collect();
    by_start.sort_by_key(|&life| recording.lives[life].first);
    for frame in 0..recording.times_ms.len() {
        let dt = if frame == 0 {
            0.25
        } else {
            // (the times are the wall clock's, which can be set back)
            recording.times_ms[frame].saturating_sub(recording.times_ms[frame - 1]) as f64 / 1000.0
        }
        .max(0.001);
        while next_life < by_start.len() && recording.lives[by_start[next_life]].first <= frame {
            let life = by_start[next_life];
            next_life += 1;
            held.push(Held::new(
                vec![Part { life, share: 1.0 }],
                size,
                None,
                frame,
            ));
        }
        // What each segment is now, and whether it is to go: (its place,
        // the frame it was sealed at, what is dead in it, what is live).
        let mut named: Vec<(usize, usize, f64, f64)> = Vec::new();
        let mut going = vec![false; held.len()];
        for (place, segment) in held.iter_mut().enumerate() {
            let live: f64 = segment.parts.iter().map(|part| live_of(part, frame)).sum();
            let dead = (segment.capacity - live).max(0.0);
            // A recorded segment is sealed when the recording says so.
            if segment.sealed_at.is_none() {
                let life = &recording.lives[segment.parts[0].life];
                if life.sealed.is_some_and(|at| at <= frame) {
                    segment.sealed_at = Some(frame);
                    outcome.written += size;
                    if from_sealing {
                        // The rate is of what is freed from here on: not of
                        // what was freed while it was written, nor of what
                        // its session left unwritten, which is freed bytes
                        // from this frame.
                        (segment.fast, segment.slow) = (0.0, 0.0);
                        (segment.fast_start, segment.slow_start) = (1.0, 1.0);
                        segment.dead_before = dead;
                        segment.quiet_since = frame;
                    }
                }
            }
            let rate = (dead - segment.dead_before).max(0.0) / dt;
            let (fast, slow) = ((dt / rates.fast_s).min(1.0), (dt / rates.slow_s).min(1.0));
            segment.fast += (rate - segment.fast) * fast;
            segment.slow += (rate - segment.slow) * slow;
            segment.fast_start *= 1.0 - fast;
            segment.slow_start *= 1.0 - slow;
            if dead > segment.dead_before {
                segment.quiet_since = frame;
            }
            segment.dead_before = dead;
            let Some(sealed_at) = segment.sealed_at else {
                // (still being written; with nothing live in it, it is gone)
                going[place] = live <= 0.5;
                continue;
            };
            if live <= 0.5 {
                // Nothing live: released at no cost, by any rule.
                named.push((place, sealed_at, dead, 0.0));
                continue;
            }
            // (wall clock times again: set back, a time is 0 s, not a panic
            // or eighteen thousand billion seconds)
            let seconds = |from: usize| {
                recording.times_ms[frame].saturating_sub(recording.times_ms[from]) as f64 / 1000.0
            };
            let seen = Seen {
                dead,
                capacity: segment.capacity,
                fast: if from_sealing {
                    Held::rate(segment.fast, segment.fast_start)
                } else {
                    segment.fast
                },
                slow: if from_sealing {
                    Held::rate(segment.slow, segment.slow_start)
                } else {
                    segment.slow
                },
                sealed_for: seconds(sealed_at),
                quiet_for: seconds(segment.quiet_since),
            };
            if dead > 0.0 && policy.moves(&seen) {
                named.push((place, sealed_at, dead, live));
            }
        }
        if gate {
            // The youngest first, a pass at a time, for as long as a pass
            // has a whole segment's worth dead in what it would take.
            named.sort_by(|a, b| (b.1, b.0).cmp(&(a.1, a.0)));
            for pass in named.chunks(PASS_SEGMENTS) {
                let dead: f64 = pass.iter().map(|&(_, _, dead, _)| dead).sum();
                if dead < recording.segment_bytes {
                    break;
                }
                for &(place, ..) in pass {
                    going[place] = true;
                }
            }
        } else {
            for &(place, ..) in &named {
                going[place] = true;
            }
        }
        let mut moved: Vec<Part> = Vec::new();
        for &(place, _, _, live) in &named {
            if going[place] && live > 0.5 {
                outcome.copied += live;
                outcome.moves += 1;
                moved.extend(held[place].parts.iter().copied());
            }
        }
        let mut place = 0;
        held.retain(|_| {
            place += 1;
            !going[place - 1]
        });
        // What was moved fills the compactor's segments, in order; a part
        // that does not fit is split.
        for part in moved {
            let mut left = part;
            loop {
                let live = live_of(&left, frame);
                if live <= 0.5 {
                    break;
                }
                let room = size - filled;
                if live <= room {
                    filling.push(left);
                    filled += live;
                    break;
                }
                let fits = room / live;
                filling.push(Part {
                    life: left.life,
                    share: left.share * fits,
                });
                left.share *= 1.0 - fits;
                held.push(Held::new(
                    std::mem::take(&mut filling),
                    size,
                    Some(frame),
                    frame,
                ));
                filled = 0.0;
            }
        }
        // What is held and how much of it is dead, this frame. The segment
        // being filled is held too.
        let (mut dead, mut live) = (0.0, 0.0);
        for segment in &held {
            let now: f64 = segment.parts.iter().map(|part| live_of(part, frame)).sum();
            dead += (segment.capacity - now).max(0.0);
            live += now;
        }
        // (A segment being filled whose every part has died is released too.)
        filling.retain(|part| live_of(part, frame) > 0.5);
        if filling.is_empty() {
            filled = 0.0;
        }
        let filling_live: f64 = filling.iter().map(|part| live_of(part, frame)).sum();
        dead += (filled - filling_live).max(0.0);
        live += filling_live;
        let count = held.len() + usize::from(!filling.is_empty());
        outcome.dead_sum += dead;
        outcome.dead_peak = outcome.dead_peak.max(dead);
        outcome.live_sum += live;
        if live > 0.0 {
            let bloat = count as f64 * recording.segment_bytes / live;
            outcome.bloat_peak = outcome.bloat_peak.max(bloat);
        }
        outcome.held_sum += count as f64;
        outcome.held_peak = outcome.held_peak.max(count);
        outcome.held_end = count;
        outcome.frames += 1;
    }
    outcome
}

fn mib(bytes: f64) -> String {
    format!("{:.1}", bytes / (1 << 20) as f64)
}

/// What went through the store, a second, over `seconds`.
fn through_text(through: &Through, seconds: f64) -> String {
    let (first, last) = (&through.first, &through.last);
    let moved = |of: fn(&Io) -> u64| of(last).saturating_sub(of(first)) as f64;
    // (a rate too small for a tenth of a KiB is said in bytes)
    let kib = |bytes: f64| match bytes / seconds.max(0.001) {
        rate if rate > 0.0 && rate < 102.4 => format!("{rate:.1} B/s"),
        rate => format!("{:.1} KiB/s", rate / 1024.0),
    };
    let of_100 = |part: f64, whole: f64| {
        if whole > 0.0 {
            format!("{:.1} %", 100.0 * part / whole)
        } else {
            "-".to_string()
        }
    };
    let or_none = |value: Option<f64>, digits: usize| match value {
        Some(value) => format!("{value:.digits$}"),
        None => "-".to_string(),
    };
    let allocated = moved(|io| io.allocated_bytes);
    let mut out = format!(
        "through the store while recorded:\n  \
         users {}, wrote {}\n  \
         allocated {} (the advance of the allocation positions, by all sessions): \
         {} of it by background sessions, {} left unused by syncs\n  \
         write amplification {} (allocated less that padding, for a byte users wrote)\n  \
         the read cache promoted {} ({} of it into segments that are not pinned); \
         the compactor copied {}\n",
        if through.read_counted {
            format!("read {}", kib(moved(|io| io.user_read_bytes)))
        } else {
            "read: not counted (the engine was built without that count)".to_string()
        },
        kib(moved(|io| io.user_write_bytes)),
        kib(allocated),
        of_100(moved(|io| io.background_allocated_bytes), allocated),
        of_100(moved(|io| io.sync_padding_bytes), allocated),
        or_none(through.write_amplification(), 2),
        kib(moved(|io| io.promoted_bytes)),
        of_100(
            moved(|io| io.promoted_to_cold_bytes),
            moved(|io| io.promoted_bytes),
        ),
        kib(moved(|io| io.compactor_bytes_copied)),
    );
    let samples = moved(|io| io.read_samples);
    match through.hot_share() {
        None => out.push_str(
            "  no read was sampled (the read cache is off, or nothing was read): \
             no hot share, no lift, no reads by segment\n",
        ),
        Some(share) => {
            out.push_str(&format!(
                "  hot share {:.1} % of the reads of objects of at most 4 KiB, as estimated from \
                 those sampled ({:.0} samples, {:.1} a second, standing for {:.0} reads in pinned \
                 segments and {:.0} in the others)\n",
                100.0 * share,
                samples,
                samples / seconds.max(0.001),
                moved(|io| io.hot_reads),
                moved(|io| io.cold_reads),
            ));
            out.push_str(&format!(
                "  pinned {} of the live bytes ({} of {} MiB on average; live is size less freed, \
                 the unwritten tail of a segment being written counted as live); lift {} \
                 (the hot share over that)\n",
                of_100(through.pinned, through.live),
                mib(through.pinned),
                mib(through.live),
                or_none(through.lift(), 2),
            ));
            if let Some((tenth, share)) = through.most_read() {
                out.push_str(&format!(
                    "  the tenth of the segments' places that was read the most ({tenth} of {}, free ones \
                     counted) took {:.1} % of the estimated reads\n",
                    through.reads.len(),
                    100.0 * share,
                ));
            }
        }
    }
    // (what was promoted into segments that are not pinned rewrites nothing
    // of the pinned set)
    let promoted = (moved(|io| io.promoted_bytes) - moved(|io| io.promoted_to_cold_bytes)).max(0.0);
    if promoted > 0.0 && through.pinned > 0.0 {
        out.push_str(&format!(
            "  promotions would refill the pinned set in {:.1} min (its live bytes over the rate \
             of promotion into pinned segments; while there is a pinned cache all that is \
             allocated goes into pinned segments too)\n",
            through.pinned / (promoted / seconds.max(0.001)) / 60.0,
        ));
    }
    out
}

/// What the sessions that are not the store's own put into the segments
/// while it was recorded, by the engine's counters: what was allocated, less
/// the background sessions' part and what syncs left unused. `None`: the
/// recording has no counters (version 1), or they did not move.
fn written_by_users(through: &Through) -> Option<f64> {
    let moved = |of: fn(&Io) -> u64| of(&through.last).saturating_sub(of(&through.first));
    let written = moved(|io| io.allocated_bytes)
        .saturating_sub(moved(|io| io.background_allocated_bytes))
        .saturating_sub(moved(|io| io.sync_padding_bytes));
    (written > 0).then_some(written as f64)
}

fn report(
    recording: &Recording,
    policies: &[(String, Policy)],
    rates: Rates,
    gate: bool,
) -> String {
    let size = recording.segment_bytes;
    let seconds = recording.times_ms[recording.times_ms.len() - 1]
        .saturating_sub(recording.times_ms[0]) as f64
        / 1000.0;
    let sealed = recording
        .lives
        .iter()
        .filter(|life| life.sealed.is_some())
        .count();
    let ended_live = recording
        .lives
        .iter()
        .filter(|life| life.ended_live)
        .count();
    let mut out = format!(
        "{} frames over {:.0} s; segments of {} MiB; {} lives, {} sealed; the store wrote {} MiB while recorded\n",
        recording.times_ms.len(),
        seconds,
        mib(size),
        recording.lives.len(),
        sealed,
        mib((recording.bytes_written.1.saturating_sub(recording.bytes_written.0)) as f64),
    );
    match &recording.through {
        Some(through) if seconds > 0.0 => out.push_str(&through_text(through, seconds)),
        Some(_) => out.push_str(
            "through the store while recorded: the last frame's time is not after the first's \
             (the clock was set back): no rates\n",
        ),
        None => {}
    }
    if ended_live > 0 {
        out.push_str(&format!(
            "NOTE: {ended_live} lives ended with data still in them: the recorded compactor moved their survivors, and from then on they count as dead here. Costs below are too low and data looks shorter-lived than it was; record with the compactor's threshold at the segment size to avoid it.\n"
        ));
    }
    let counted = recording.through.as_ref().and_then(written_by_users);
    out.push_str(&match counted {
        Some(written) => format!(
            "written, for the amplification: {} MiB (the engine's counters: allocated, less the \
             background sessions' part and what syncs left unused)\n",
            mib(written)
        ),
        None => "written, for the amplification: the sealed segments, each taken to be full (the \
                 recording has no counters)\n"
            .to_string(),
    });
    out.push_str(if gate {
        "the compactor's gate: as the engine has it (a pass takes the 8 youngest segments the \
         rule names, and only if a whole segment's worth is dead in them; a wholly freed segment \
         waits there too)\n"
    } else {
        "the compactor's gate: lifted (every segment the rule names is moved in the frame it is \
         named, and a wholly freed one is released at once)\n"
    });
    out.push_str(&format!(
        "\n{:<34} {:>11} {:>7} {:>7} {:>13} {:>13} {:>8} {:>10} {:>10} {:>9} {:>9}\n",
        "policy",
        "copied MiB",
        "moves",
        "amp",
        "dead avg MiB",
        "dead peak MiB",
        "dead %",
        "bloat avg",
        "bloat peak",
        "held end",
        "held peak"
    ));
    for (name, policy) in policies {
        let o = simulate(recording, *policy, rates, gate);
        let frames = o.frames.max(1) as f64;
        let written = counted.unwrap_or(o.written);
        let amp = if written > 0.0 {
            (written + o.copied) / written
        } else {
            1.0
        };
        let held_bytes = (o.held_sum / frames) * size;
        out.push_str(&format!(
            "{:<34} {:>11} {:>7} {:>7.3} {:>13} {:>13} {:>7.1}% {:>10.2} {:>10.2} {:>9} {:>9}\n",
            name,
            mib(o.copied),
            o.moves,
            amp,
            mib(o.dead_sum / frames),
            mib(o.dead_peak),
            if held_bytes > 0.0 {
                100.0 * (o.dead_sum / frames) / held_bytes
            } else {
                0.0
            },
            // what was held over what was live in it: on average, at most
            if o.live_sum > 0.0 {
                o.held_sum * size / o.live_sum
            } else {
                0.0
            },
            o.bloat_peak,
            o.held_end,
            o.held_peak,
        ));
    }
    out
}

const USAGE: &str = "\
Usage: segment-sim <recording> [options] [policy ...]

  A policy is a name and its numbers:
    fixed:share=0.5                    move a segment once this share of it is dead
    quiet:from=0.5,to=0.05,over=86400  the share falls with the seconds nothing was freed in it
    rate:patience=600,floor=0.05,warm=30
                                       move it when what is dead exceeds `patience` seconds of
                                       its present rate of freeing, and at least `floor` is dead;
                                       the rate is of what was freed since it was sealed, and
                                       nothing is moved in its first `warm` seconds sealed
    rate-from-zero:patience=600,floor=0.05
                                       the same with the rate kept from the segment's first
                                       frame and from 0 (what its session left unwritten is
                                       then a burst of freeing when it is sealed)
  --fast, --slow  the seconds the two averages of the rate look back over (30, 3600)
  --no-gate       lift the engine's gate: without this a pass of the compactor takes the 8
                  youngest segments the rule names, and only if a whole segment's worth is
                  dead in them
  --from-ms, --to-ms
                  replay the frames from and to these times only (Unix milliseconds)

  With no policy: never, fixed at 0.5, quiet, rate at four patiences, and rate-from-zero.
";

fn main() -> std::process::ExitCode {
    let mut args = std::env::args().skip(1);
    let (mut path, mut policies, mut rates) = (
        None,
        Vec::new(),
        Rates {
            fast_s: 30.0,
            slow_s: 3600.0,
        },
    );
    let (mut gate, mut window) = (true, ALL);
    while let Some(arg) = args.next() {
        let mut number = |name: &str| {
            args.next()
                .and_then(|v| v.parse::<f64>().ok())
                .ok_or(format!("{name} needs a number"))
        };
        let step = match arg.as_str() {
            "--help" | "-h" => {
                print!("{USAGE}");
                return std::process::ExitCode::SUCCESS;
            }
            "--fast" => number("--fast").map(|v| rates.fast_s = v.max(0.25)),
            "--slow" => number("--slow").map(|v| rates.slow_s = v.max(0.25)),
            "--no-gate" => {
                gate = false;
                Ok(())
            }
            "--from-ms" => number("--from-ms").map(|v| window.0 = v as u64),
            "--to-ms" => number("--to-ms").map(|v| window.1 = v as u64),
            _ if path.is_none() => {
                path = Some(arg);
                Ok(())
            }
            _ => Policy::parse(&arg).map(|policy| policies.push((arg.clone(), policy))),
        };
        if let Err(message) = step {
            eprintln!("segment-sim: {message}\n\n{USAGE}");
            return std::process::ExitCode::FAILURE;
        }
    }
    let Some(path) = path else {
        eprint!("{USAGE}");
        return std::process::ExitCode::FAILURE;
    };
    if policies.is_empty() {
        for text in [
            "fixed:share=1.0",
            "fixed:share=0.5",
            "quiet",
            "rate:patience=30",
            "rate:patience=120",
            "rate:patience=600",
            "rate:patience=3600",
            "rate-from-zero:patience=600",
        ] {
            policies.push((
                text.to_string(),
                Policy::parse(text).expect("a default policy"),
            ));
        }
    }
    match read(&path, window) {
        Ok(recording) => {
            print!("{}", report(&recording, &policies, rates, gate));
            std::process::ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("segment-sim: {message}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trace::{Header, Segment, Store, Writer};

    const SIZE: u32 = 32 << 20;

    /// A recording of `frames` frames, four a second, of segments whose
    /// freed bytes are `freed(segment, seconds)`; all are sealed from the
    /// second frame on.
    fn recording(frames: usize, segments: usize, freed: impl Fn(usize, f64) -> u32) -> Recording {
        let times: Vec<u64> = (0..frames as u64).map(|frame| frame * 250).collect();
        read_back(
            &recorded(&times, segments, freed),
            &format!("{frames}-{segments}"),
        )
    }

    /// The same, as the file's bytes, with the frames at `times_ms` (a wall
    /// clock's, which need not go forward).
    fn recorded(times_ms: &[u64], segments: usize, freed: impl Fn(usize, f64) -> u32) -> Vec<u8> {
        let mut file = Vec::new();
        let mut writer = Writer::new(
            &mut file,
            Header {
                interval_ms: 250,
                segment_bytes: u64::from(SIZE),
                started_ms: 0,
            },
        )
        .unwrap();
        for (frame, time_ms) in times_ms.iter().enumerate() {
            let now: Vec<Segment> = (0..segments)
                .map(|s| Segment {
                    freed: freed(s, frame as f64 / 4.0).min(SIZE),
                    state: if frame == 0 {
                        STATE_ACTIVE
                    } else {
                        STATE_READ_ONLY
                    },
                    age: 0,
                })
                .collect();
            writer
                .frame(
                    Store {
                        time_ms: *time_ms,
                        bytes_written: frame as u64,
                        ..Default::default()
                    },
                    &now,
                    &[],
                )
                .unwrap();
        }
        drop(writer);
        file
    }

    /// Reads a recording, by way of a file of its own (tests run at the
    /// same time, and two may ask for a recording of one name).
    fn read_back(file: &[u8], name: &str) -> Recording {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "segment-sim-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::write(&path, file).unwrap();
        let recording = read(path.to_str().unwrap(), ALL).unwrap();
        std::fs::remove_file(path).unwrap();
        recording
    }

    const RATES: Rates = Rates {
        fast_s: 5.0,
        slow_s: 60.0,
    };

    #[test]
    fn a_clock_that_was_set_back_is_no_time_passed() {
        // A segment a quarter dead from the first second on, sealed in the
        // second frame; at the fourth frame the wall clock is behind the
        // second's, and stays an hour's worth of frames near there.
        let mut times: Vec<u64> = vec![100_000, 100_250, 100_500];
        times.extend((0..40u64).map(|frame| 1_000 + frame * 250));
        let file = recorded(&times, 1, |_, s| if s < 0.5 { 0 } else { SIZE / 4 });
        let r = read_back(&file, "clock-back");
        // The quiet rule moves a segment a quarter dead only after its
        // seconds of quiet: there were ten here, not 2^64 milliseconds.
        let quiet = Policy::Quiet {
            from: 0.5,
            to: 0.05,
            over_s: 3600.0,
        };
        let outcome = simulate(&r, quiet, RATES, false);
        assert_eq!((outcome.moves, outcome.copied), (0, 0.0));
        assert_eq!(outcome.held_end, 1);
        // And where the last frame is not after the first, no rate is said.
        let text = report(&r, &[("quiet".to_string(), quiet)], RATES, false);
        assert!(text.contains("the clock was set back"), "{text}");
        assert!(!text.contains("/s"), "{text}");
        // (the same recording with a clock that goes forward says rates)
        let times: Vec<u64> = (0..43u64).map(|frame| frame * 250).collect();
        let forward = read_back(&recorded(&times, 1, |_, _| 0), "clock-forward");
        assert!(report(&forward, &[], RATES, false).contains("KiB/s"));
    }

    #[test]
    fn a_wholly_freed_segment_is_released_at_no_cost() {
        // As the engine counts it: all of a segment but its footer. It stays
        // sealed in the recording (the recorded compactor did not take it).
        let wholly = SIZE - 64;
        let r = recording(4 * 20, 2, |segment, s| match (segment, s < 5.0) {
            (_, true) => 0,
            (0, false) => wholly,
            (_, false) => SIZE / 8,
        });
        // A rule that never moves anything holds the other one alone.
        let never = Policy::Fixed { share: 2.0 };
        let outcome = simulate(&r, never, RATES, false);
        assert_eq!((outcome.moves, outcome.copied), (0, 0.0));
        assert_eq!((outcome.held_peak, outcome.held_end), (2, 1));
        // And a rule that would move it has nothing to copy for it.
        let outcome = simulate(&r, Policy::Fixed { share: 0.5 }, RATES, false);
        assert_eq!((outcome.moves, outcome.copied), (0, 0.0));
        assert_eq!(outcome.held_end, 1);
    }

    #[test]
    fn the_rate_is_of_what_is_freed_after_the_sealing() {
        // A session gave its segment up with 30 of its 32 MiB unwritten:
        // freed bytes from the frame it is sealed in, and nothing after.
        let r = recording(4 * 60, 1, |_, s| if s < 0.25 { 0 } else { 30 << 20 });
        let rule = |from_sealing| Policy::Rate {
            patience_s: 600.0,
            floor: 0.05,
            warm_s: if from_sealing { 5.0 } else { 0.0 },
            from_sealing,
        };
        // The rule that begins at the sealing has seen nothing freed: it
        // moves the segment when it has watched it for its five seconds.
        let new = simulate(&r, rule(true), RATES, false);
        assert_eq!(new.moves, 1);
        assert!(
            (new.copied - (2 << 20) as f64).abs() < 1024.0,
            "{}",
            new.copied
        );
        // (30 MiB dead in the twenty frames from the sealing to the move)
        assert_eq!(new.dead_sum, 20.0 * (30 << 20) as f64);
        // The rule as it was takes them for 30 MiB freed in a quarter of a
        // second and waits for that to be forgotten: a minute is not enough.
        let old = simulate(&r, rule(false), RATES, false);
        assert_eq!((old.moves, old.copied), (0, 0.0));
        assert_eq!(old.dead_sum, 239.0 * (30 << 20) as f64);
    }

    #[test]
    fn a_rate_since_the_sealing_is_the_mean_of_what_was_seen() {
        // Frees 8 MiB in its first 8 seconds and then nothing.
        let r = recording(4 * 600, 1, |_, s| (s.min(8.0) * (1 << 20) as f64) as u32);
        let rule = |from_sealing| Policy::Rate {
            patience_s: 60.0,
            floor: 0.05,
            warm_s: 0.0,
            from_sealing,
        };
        let new = simulate(&r, rule(true), RATES, false);
        let old = simulate(&r, rule(false), RATES, false);
        // Both move it once, after the freeing stopped, for the 24 MiB left.
        for outcome in [&new, &old] {
            assert_eq!(outcome.moves, 1);
            assert!((outcome.copied - 24.0 * (1 << 20) as f64).abs() < 1024.0);
        }
        // The rule as it was has forgotten the freeing some nine seconds
        // after it stopped: its average over a minute never got far from
        // the 0 it began at. From the sealing, that average is the mean of
        // what was seen, 8 MiB over the seconds so far, and a minute of it
        // is no more than the 8 MiB dead only some 45 s in: the 8 MiB are
        // held for about 37 s, not 9.
        let held_for = |outcome: &Outcome| {
            // (the frames at 8 MiB dead: what is over the ramp of the first
            // eight seconds, in seconds)
            (outcome.dead_sum / (8 << 20) as f64 - 16.0) / 4.0
        };
        let (new, old) = (held_for(&new), held_for(&old));
        assert!((7.0..12.0).contains(&old), "{old}");
        assert!((33.0..41.0).contains(&new), "{new}");
    }

    #[test]
    fn the_engines_gate_holds_back_what_does_not_give_a_segment() {
        let fixed = Policy::Fixed { share: 0.5 };
        // Three fifths of a segment dead from its second second on: the
        // rule names it, and a pass that would give back 19 MiB is not made.
        let dead = (SIZE / 5) * 3;
        let of = |segments| recording(4 * 10, segments, |_, s| if s < 1.0 { 0 } else { dead });
        let held = simulate(&of(1), fixed, RATES, true);
        assert_eq!((held.moves, held.copied, held.held_end), (0, 0.0, 1));
        assert_eq!(simulate(&of(1), fixed, RATES, false).moves, 1);
        // Two of them have 38 MiB dead between them: both go.
        assert_eq!(simulate(&of(2), fixed, RATES, true).moves, 2);
        // Nine: a pass takes eight, and the ninth is one alone again. What
        // the eight had live is 3.2 segments of the compactor's.
        let nine = simulate(&of(9), fixed, RATES, true);
        assert_eq!((nine.moves, nine.held_end), (8, 5));
        // A wholly freed segment waits at the gate too: one alone is held
        // to the end, two are released, and neither costs a byte.
        let wholly = SIZE - 64;
        let of = |segments| recording(4 * 10, segments, |_, s| if s < 1.0 { 0 } else { wholly });
        let alone = simulate(&of(1), fixed, RATES, true);
        assert_eq!((alone.held_end, alone.moves, alone.copied), (1, 0, 0.0));
        assert_eq!(simulate(&of(1), fixed, RATES, false).held_end, 0);
        let pair = simulate(&of(2), fixed, RATES, true);
        assert_eq!((pair.held_end, pair.moves, pair.copied), (0, 0, 0.0));
    }

    #[test]
    fn bloat_is_what_is_held_over_what_is_live_in_it() {
        // Three quarters of a segment dead from the first second on, under
        // a rule that never moves it: 32 MiB held for 8 live.
        let r = recording(4 * 10, 1, |_, s| if s < 1.0 { 0 } else { (SIZE / 4) * 3 });
        let never = Policy::Fixed { share: 2.0 };
        let outcome = simulate(&r, never, RATES, false);
        assert!(
            (outcome.bloat_peak - 4.0).abs() < 0.001,
            "{}",
            outcome.bloat_peak
        );
        // On average: forty frames of 32 MiB held, over four of 32 MiB live
        // and thirty-six of 8.
        let text = report(&r, &[("never".to_string(), never)], RATES, false);
        assert!(
            text.contains("bloat avg") && text.contains("bloat peak"),
            "{text}"
        );
        assert!(text.contains(" 3.08 ") && text.contains(" 4.00 "), "{text}");
        assert!(text.contains("the compactor's gate: lifted"), "{text}");
        assert!(report(&r, &[], RATES, true).contains("the compactor's gate: as the engine has it"));
    }

    #[test]
    fn a_window_of_a_recording_is_replayed_alone() {
        let times: Vec<u64> = (0..40u64).map(|frame| 1_000 + frame * 250).collect();
        let file = recorded(&times, 2, |_, s| (s * 1000.0) as u32);
        let all = read_within("f", file.as_slice(), ALL, 1 << 20).unwrap();
        assert_eq!(all.times_ms.len(), 40);
        // From the eleventh frame to the twenty-first, both of them in it.
        let part = read_within("f", file.as_slice(), (3_500, 6_000), 1 << 20).unwrap();
        assert_eq!(
            (part.times_ms[0], part.times_ms[part.times_ms.len() - 1]),
            (3_500, 6_000)
        );
        assert_eq!(part.times_ms.len(), 11);
        // The segments are as the frames before the window left them: lives
        // that begin at its first frame, with what was freed by then.
        assert_eq!(part.lives.len(), 2);
        assert_eq!((part.lives[0].first, part.lives[0].freed[0]), (0, 2500));
        assert_eq!(part.bytes_written, (10, 20));
        // A window with one frame in it is no more a recording than a file
        // with one.
        assert!(read_within("f", file.as_slice(), (3_500, 3_600), 1 << 20).is_err());
    }

    #[test]
    fn a_recording_too_long_to_hold_is_refused() {
        // Three segments, eight frames: 24 values of their curves.
        let times: Vec<u64> = (0..8u64).map(|frame| frame * 250).collect();
        let file = recorded(&times, 3, |_, _| 0);
        assert_eq!(
            read_within("f", file.as_slice(), ALL, 24)
                .unwrap()
                .lives
                .len(),
            3
        );
        let refused = read_within("f", file.as_slice(), ALL, 23)
            .err()
            .expect("refused");
        assert!(
            refused.contains("too much for this program") && refused.contains("frame 7"),
            "{refused}"
        );
    }

    #[test]
    fn a_segment_that_is_emptying_is_left_to_empty() {
        // Dies at 1 MiB a second: half dead after 16 s, all dead after 32 s.
        let r = recording(4 * 40, 1, |_, s| (s * (1 << 20) as f64) as u32);
        assert_eq!(r.lives.len(), 1);
        // Today's rule moves it at half, and writes 16 MiB for nothing.
        let fixed = simulate(&r, Policy::Fixed { share: 0.5 }, RATES, false);
        assert_eq!(fixed.moves, 1);
        assert!(
            (fixed.copied - 16.0 * (1 << 20) as f64).abs() < (1 << 20) as f64,
            "{}",
            fixed.copied
        );
        // The rate rule sees that 16 MiB dead is far less than a minute of
        // its rate would free, and waits: nothing is copied.
        let rate = simulate(
            &r,
            Policy::Rate {
                patience_s: 60.0,
                floor: 0.05,
                warm_s: 0.0,
                from_sealing: false,
            },
            RATES,
            false,
        );
        assert_eq!((rate.moves, rate.copied), (0, 0.0));
        // Both end with nothing held.
        assert_eq!((fixed.held_end, rate.held_end), (0, 0));
    }

    #[test]
    fn a_segment_that_went_quiet_is_moved_once_its_rate_has_fallen() {
        // Frees 8 MiB in the first 8 seconds and then nothing.
        let r = recording(4 * 600, 1, |_, s| (s.min(8.0) * (1 << 20) as f64) as u32);
        // A quarter dead: today's rule never moves it, and 8 MiB stay dead.
        let fixed = simulate(&r, Policy::Fixed { share: 0.5 }, RATES, false);
        assert_eq!(fixed.moves, 0);
        assert!((fixed.dead_peak - 8.0 * (1 << 20) as f64).abs() < 1024.0);
        // The rate rule moves it when the averages have decayed: after the
        // freeing stopped, not during it; once.
        let rate = simulate(
            &r,
            Policy::Rate {
                patience_s: 60.0,
                floor: 0.05,
                warm_s: 0.0,
                from_sealing: false,
            },
            RATES,
            false,
        );
        assert_eq!(rate.moves, 1);
        assert!(
            (rate.copied - 24.0 * (1 << 20) as f64).abs() < 1024.0,
            "{}",
            rate.copied
        );
        assert!(
            rate.dead_sum < fixed.dead_sum,
            "less dead space held over the recording"
        );
        // The survivors are in one segment of the compactor's, with nothing dead in it.
        assert_eq!(rate.held_end, 1);
        // The quiet rule does the same in its own time.
        let quiet = simulate(
            &r,
            Policy::Quiet {
                from: 0.5,
                to: 0.05,
                over_s: 300.0,
            },
            RATES,
            false,
        );
        assert_eq!(quiet.moves, 1);
    }

    #[test]
    fn survivors_keep_dying_where_they_were_moved_to() {
        // Two segments that each free half at once, sit, and then free the rest.
        let r = recording(4 * 200, 2, |_, s| {
            if s < 1.0 {
                0
            } else if s < 100.0 {
                SIZE / 2
            } else {
                SIZE
            }
        });
        let fixed = simulate(&r, Policy::Fixed { share: 0.5 }, RATES, false);
        // Both are moved at half: 32 MiB copied into one segment of the
        // compactor's, which is all dead at 100 s and is released.
        assert_eq!(fixed.moves, 2);
        assert!((fixed.copied - f64::from(SIZE)).abs() < 1024.0);
        assert_eq!(
            fixed.held_end, 0,
            "the compactor's segment died with its sources' curves"
        );
        assert_eq!(fixed.held_peak, 2);
        // Never moving costs nothing and holds both until they are dead.
        let never = simulate(&r, Policy::Fixed { share: 1.0 }, RATES, false);
        assert_eq!((never.moves, never.copied, never.held_end), (0, 0.0, 0));
        assert!(never.dead_sum > fixed.dead_sum);
    }

    #[test]
    fn what_went_through_is_the_last_frame_less_the_first() {
        let mut file = Vec::new();
        let mut writer = Writer::new(
            &mut file,
            Header {
                interval_ms: 250,
                segment_bytes: u64::from(SIZE),
                started_ms: 0,
            },
        )
        .unwrap();
        // A pinned segment of which more is freed with every frame (27 MiB
        // of it live on average, 22 at the end), 81 MiB live in three
        // others (one of them being written), and a free one: a quarter of
        // the live bytes is pinned, on average over the frames.
        let segments = |frame: u64| {
            [
                Segment {
                    freed: frame as u32 * (SIZE / 128),
                    state: STATE_READ_ONLY | STATE_PINNED,
                    age: 0,
                },
                Segment {
                    freed: 0,
                    state: STATE_READ_ONLY,
                    age: 0,
                },
                Segment {
                    freed: 0,
                    state: STATE_ACTIVE,
                    age: 0,
                },
                Segment {
                    freed: 15 << 20,
                    state: STATE_READ_ONLY,
                    age: 0,
                },
                Segment {
                    freed: 0,
                    state: STATE_FREE,
                    age: 0,
                },
            ]
        };
        // Ten seconds, four frames a second. What the store had counted
        // before the recording (each figure something) is not the
        // recording's, and each figure moves at a rate of its own.
        for frame in 0..=40u64 {
            let io = Io {
                user_read_bytes: 1000 + frame * 5120,
                user_write_bytes: 300 + frame * 1024,
                allocated_bytes: 7 + frame * 4096,
                background_allocated_bytes: 11 + frame * 2048,
                sync_padding_bytes: 13 + frame * 1024,
                compactor_bytes_copied: 17 + frame * 16,
                promoted_bytes: 19 + frame * 768,
                promoted_to_cold_bytes: 23 + frame * 192,
                read_samples: 29 + frame * 2,
                hot_reads: 31 + frame * 30,
                hot_read_bytes: 41 + frame * 100,
                cold_reads: 37 + frame * 10,
                cold_read_bytes: 43 + frame * 50,
                cache_difficulty: 1 << 40,
            };
            let reads = [
                500.0 + 30.0 * frame as f64,
                9.0 * frame as f64,
                frame as f64,
                0.0,
                0.0,
            ];
            writer
                .frame(
                    Store {
                        time_ms: frame * 250,
                        io,
                        ..Default::default()
                    },
                    &segments(frame),
                    &reads,
                )
                .unwrap();
        }
        drop(writer);
        let recorded = read_back(&file, "through");
        let through = recorded.through.as_ref().expect("a recording of version 2");
        assert_eq!(through.hot_share(), Some(0.75));
        let lift = through.lift().unwrap();
        assert!(
            (lift - 3.0).abs() < 1e-9,
            "{lift}: 75 % of the reads in 25 % of the bytes"
        );
        // 4096 allocated, 1024 of them left unused, for 1024 written.
        assert_eq!(through.write_amplification(), Some(3.0));
        // And 2048 of them the background sessions': 1024 a frame are the
        // users' sessions' own, over forty frames.
        assert_eq!(written_by_users(through), Some(40960.0));
        // 1200 of the 1600 reads were of the first segment, one of five.
        assert_eq!(through.reads, [1200.0, 360.0, 40.0, 0.0, 0.0]);
        assert_eq!(through.most_read(), Some((1, 0.75)));
        let text = report(&recorded, &[], RATES, false);
        for part in [
            "users read 20.0 KiB/s, wrote 4.0 KiB/s",
            "allocated 16.0 KiB/s",
            "50.0 % of it by background sessions, 25.0 % left unused by syncs",
            "write amplification 3.00",
            "the read cache promoted 3.0 KiB/s (25.0 % of it into segments that are not pinned); \
             the compactor copied 64.0 B/s",
            "hot share 75.0 % of the reads of objects of at most 4 KiB, as estimated from those \
             sampled (80 samples, 8.0 a second, standing for 1200 reads in pinned segments and \
             400 in the others)",
            "pinned 25.0 % of the live bytes (27.0 of 108.0 MiB on average",
            "lift 3.00",
            "the tenth of the segments' places that was read the most (1 of 5, free ones counted) \
             took 75.0 %",
            // 27 MiB at the 2304 bytes a second that went into pinned
            // segments (of 3072 promoted).
            "promotions would refill the pinned set in 204.8 min",
        ] {
            assert!(text.contains(part), "{part}\n{text}");
        }

        // Without samples (the read cache off) there is no share to state.
        let quiet = recording(3, 1, |_, _| 0);
        let text = report(&quiet, &[], RATES, false);
        assert!(text.contains("no read was sampled"), "{text}");
        assert!(!text.contains("of the live bytes"), "{text}");

        // An engine built without the count of the bytes users read: its 0
        // is not said as a rate.
        let mut file = Vec::new();
        let mut writer = Writer::new(
            &mut file,
            Header {
                interval_ms: 250,
                segment_bytes: u64::from(SIZE),
                started_ms: 0,
            },
        )
        .unwrap();
        for frame in 0..=4u64 {
            let store = Store {
                time_ms: frame * 250,
                flags: FLAG_USER_READ_NOT_COUNTED,
                io: Io {
                    user_write_bytes: frame * 1024,
                    ..Default::default()
                },
                ..Default::default()
            };
            writer.frame(store, &segments(frame), &[]).unwrap();
        }
        drop(writer);
        let text = report(&read_back(&file, "uncounted"), &[], RATES, false);
        assert!(
            text.contains(
                "users read: not counted (the engine was built without that count), wrote 4.0 KiB/s"
            ),
            "{text}"
        );
    }

    #[test]
    fn policies_are_read_from_their_names() {
        assert!(matches!(Policy::parse("fixed").unwrap(), Policy::Fixed { share } if share == 0.5));
        assert!(
            matches!(Policy::parse("rate:patience=30,floor=0.1").unwrap(), Policy::Rate { patience_s, floor, warm_s, from_sealing } if patience_s == 30.0 && floor == 0.1 && warm_s == 30.0 && from_sealing)
        );
        assert!(
            matches!(Policy::parse("quiet:over=60").unwrap(), Policy::Quiet { over_s, .. } if over_s == 60.0)
        );
        for bad in ["other", "fixed:share", "fixed:patience=1", "rate:floor=x"] {
            assert!(Policy::parse(bad).is_err(), "{bad}");
        }
        let r = recording(8, 1, |_, _| 0);
        let text = report(
            &r,
            &[("fixed".to_string(), Policy::parse("fixed").unwrap())],
            RATES,
            false,
        );
        assert!(
            text.contains("1 lives, 1 sealed") && text.contains("fixed"),
            "{text}"
        );
        assert!(!text.contains("NOTE"));
    }
}
