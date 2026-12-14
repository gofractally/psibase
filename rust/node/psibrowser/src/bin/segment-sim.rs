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
//! does in the engine (`sal/src/compactor.rs`, `compact_threshold_pass`),
//! and the gate is replayed as the engine makes it. A pass scans the
//! segments in the order of their places in the file and keeps a list of
//! the 8 youngest that the rule names (by the engine's age of a segment,
//! which the recording has); it adds up the dead bytes of every segment
//! that was put on the list, also of one a younger segment then pushed off
//! it; and it moves the 8 on the list only if that sum is a whole segment.
//! (So the sum can be far more than is dead in the 8 it takes: in a store
//! that grew by appending, where the older segment has the lower place,
//! it is of all the segments the rule names.) Passes follow one another
//! until one moves nothing. A wholly freed segment waits at that gate too.
//! A segment of the simulated compactor's own has the age of what was moved
//! into it, the mean of its sources' ages by the bytes each gave. The
//! engine's age of such a segment is near that and not the same: it ages
//! each survivor by the sync before it in its source, so its mean is of the
//! survivors' own times where this one is of all that was written into the
//! sources (the two agree where the survivors are spread evenly over their
//! source); and where a source is itself a segment the compactor wrote, the
//! engine has most of its bytes at the time of that first move (the
//! compactor syncs after every source), so there the engine's segment is
//! younger than this one. Its place in the file is not known, and the scan
//! comes to it after the recorded segments. And the engine copies pass by pass, the youngest
//! first, where the survivors of all the passes of a frame are packed here
//! in the scan's order. `--no-gate` lifts the gate, to see what it costs or
//! saves; the ages are of no account then.
//!
//! # What comes out, per policy
//!
//! * **copied**: bytes the compactor wrote; the part of them that was in
//!   segments already sealed in the recording's first frame (**old**: a
//!   store older than its recording has a backlog that a rule other than
//!   the recorded one works off first, which is no cost of the writes that
//!   were recorded); the write amplification, (written + copied) / written;
//!   and the compactor's **share** of all that was written, copied /
//!   (written + copied). `written` is what the sessions that are not the
//!   store's own put into the segments by the engine's counters (allocated,
//!   less the background sessions' part and what syncs left unused; the
//!   background sessions' own padding is in both of those and so is taken
//!   off twice: 64 bytes a sync where a sync is not padded to a page, and
//!   the unwritten end of every segment such a session closes); in a
//!   recording without counters, the segments sealed while it was recorded,
//!   each taken to be full.
//! * **dead held**: bytes that were dead and still held, on average over
//!   the recording and at their peak; and as a share of what was held.
//! * **bloat**: what was held (segments, whole) over what was live in it,
//!   on average and at its peak. The unwritten rest of a recorded segment
//!   that is being written counts as live, here as in the monitor; the
//!   segment the simulated compactor is filling is held whole, and what is
//!   not yet in it is not live (it adds to the bloat, a segment at most).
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
//! and written where it goes: here that is a death and a new life like any
//! other, and a policy copies what is live in the segments the cache wrote
//! as it does any segment. But the cache's writes are a background
//! session's, so they are not in `written` (the counters'): what is copied
//! and what it is divided by are then not of the same bytes, and some of
//! what looks like data dying is data moving. Compare policies on a
//! recording made with the cache off first.
//!
//! Of the engine's compactor only the pass over the segments that are not
//! pinned is replayed, and every recorded segment goes through it, also one
//! the recording has as pinned (the report says how many were): not
//! replayed are the engine's pass over the pinned ones (16 a pass, a
//! threshold of their own) and the pass of a store that cannot grow (the
//! 64 deadest, whatever the rule says). A node's store has nothing pinned
//! while its read cache is off.
//!
//! `--from-ms` chooses the first frame that is counted, not the first that
//! is replayed: the replay runs from the recording's first frame, so that
//! at the window's start the segments are as the simulated rule left them
//! and not as the recorded one did. `--to-ms` ends both.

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
    /// Bytes it can hold: a segment less its footer
    capacity: f64,
    /// Bytes freed a second lately (an average over [`Rates::fast_s`])
    fast: f64,
    /// and over [`Rates::slow_s`]
    slow: f64,
    /// Whether anything went into those averages since they began: a rate
    /// that was never looked at is not 0.
    observed: bool,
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
    /// seen since; nothing is moved before it has been sealed for `warm_s`
    /// seconds, nor before the rate was looked at once (a rate has to be
    /// seen before it is acted on).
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
                // (over 0 seconds: at once)
                let t = if over_s > 0.0 {
                    (s.quiet_for / over_s).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                share >= from + (to - from) * t
            }
            Policy::Rate {
                patience_s,
                floor,
                warm_s,
                from_sealing,
            } => {
                (s.observed || !from_sealing)
                    && s.sealed_for >= warm_s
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
            let number = value
                .parse::<f64>()
                .map_err(|e| format!("{text}: {key}: {e}"))?;
            // (infinity is a number here: a share or a time never reached)
            if number.is_nan() || number < 0.0 {
                return Err(format!("{text}: {key}: 0 or more"));
            }
            if values.insert(key, number).is_some() {
                return Err(format!("{text}: {key} is there twice"));
            }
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
    /// The segment's place in the file: the order the engine's compactor
    /// scans the segments in.
    place: usize,
    /// The engine's age of the segment (`vage`: when what is in it was
    /// written; the larger number is the younger segment), as the life's
    /// last frame had it. A segment has its age from its sealing on.
    age: u64,
    /// The recording had it as pinned at some frame.
    pinned: bool,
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
    /// The first frame that is counted (the window's first): the frames
    /// before it are replayed, so that the segments are at it as the rule
    /// left them, and nothing of them is in a sum.
    from: usize,
    lives: Vec<Life>,
    /// Over the counted frames: the sealed segments that were pinned, and
    /// all the sealed segments (each once a frame it was there in).
    sealed_pinned: (u64, u64),
    /// The store's synced bytes at the first counted frame and at the last.
    bytes_written: (u64, u64),
    /// `None`: a recording of version 1, which has no such figures.
    through: Option<Through>,
}

/// The most the segments' curves of one recording may take in memory: a
/// value (four bytes) for every frame of every life. A day at four frames a
/// second of a store of 3000 segments is this much; a damaged or made-up
/// file can ask for any amount in a few megabytes, and is refused here.
const MOST_CURVE_VALUES: usize = 1 << 30;

/// The part of a recording that is counted: the frames whose time (Unix
/// milliseconds) is from the first of these to the second. The frames
/// before it are replayed too ([`Recording::from`]); those after it are not
/// read.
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
    // The first frame in the window, once there is one.
    let mut from: Option<usize> = None;
    let mut sealed_pinned = (0u64, 0u64);
    while let Some(store) = reader.next_frame().map_err(|e| format!("{path}: {e}"))? {
        if store.time_ms > window.1 {
            break;
        }
        let frame = times_ms.len();
        times_ms.push(store.time_ms);
        // (a frame before the window is replayed and not counted)
        let counted = from.is_some() || store.time_ms >= window.0;
        if counted {
            from.get_or_insert(frame);
            written.get_or_insert(store.bytes_written);
            last_written = store.bytes_written;
        }
        if reader.version >= 2 && counted {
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
            if counted && !free && !emptied && segment.state & STATE_READ_ONLY != 0 {
                sealed_pinned.1 += 1;
                sealed_pinned.0 += u64::from(segment.state & STATE_PINNED != 0);
            }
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
                        life.age = segment.age;
                        life.pinned |= segment.state & STATE_PINNED != 0;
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
                    place,
                    age: segment.age,
                    pinned: segment.state & STATE_PINNED != 0,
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
    let from = from.unwrap_or(times_ms.len());
    if times_ms.len() - from < 2 {
        return Err(if window == ALL {
            format!("{path}: fewer than two frames")
        } else {
            format!(
                "{path}: fewer than two frames between --from-ms and --to-ms ({} of its {} up to \
                 there)",
                times_ms.len() - from,
                times_ms.len()
            )
        });
    }
    if let Some(through) = &mut through {
        // (sums over the counted frames, to averages)
        through.live /= (times_ms.len() - from) as f64;
        through.pinned /= (times_ms.len() - from) as f64;
    }
    Ok(Recording {
        segment_bytes,
        times_ms,
        from,
        lives,
        sealed_pinned,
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
    /// What it can hold: a segment less its footer. A sealed segment is
    /// taken to be full, so what is not live in it is dead.
    capacity: f64,
    sealed_at: Option<usize>,
    /// Where the engine's scan comes to it: a recorded segment's place in
    /// the file; one of the compactor's own after all of those, in the order
    /// they were made ([`MADE_AFTER`]).
    scan: usize,
    /// The engine's age of it (the larger is the younger): a recorded
    /// segment's as recorded, one of the compactor's own the mean of its
    /// sources' ages by the bytes each gave.
    age: f64,
    fast: f64,
    slow: f64,
    /// What is left, in each average, of the 0 it began at: an average that
    /// began at a segment's sealing is divided by what is not ([`Held::rate`]).
    fast_start: f64,
    slow_start: f64,
    dead_before: f64,
    quiet_since: usize,
}

/// The scan's order of the simulated compactor's own segments: after any
/// place a recording can have.
const MADE_AFTER: usize = usize::MAX / 2;

impl Held {
    /// `dead`: what is dead in it now, from which its rate is counted (a
    /// segment that is sealed as it is made, the compactor's own).
    fn new(
        parts: Vec<Part>,
        capacity: f64,
        sealed_at: Option<usize>,
        frame: usize,
        (scan, age): (usize, f64),
        dead: f64,
    ) -> Held {
        Held {
            parts,
            capacity,
            sealed_at,
            scan,
            age,
            fast: 0.0,
            slow: 0.0,
            fast_start: 1.0,
            slow_start: 1.0,
            dead_before: dead,
            quiet_since: frame,
        }
    }

    /// The segment is sealed with `dead` bytes dead in it: its averages
    /// begin here, at nothing seen, and what is dead by now is none of what
    /// they will see.
    fn seal(&mut self, dead: f64, frame: usize) {
        (self.fast, self.slow) = (0.0, 0.0);
        (self.fast_start, self.slow_start) = (1.0, 1.0);
        self.dead_before = dead;
        self.quiet_since = frame;
    }

    /// A look at the segment `dt` seconds after the last: what was freed in
    /// between goes into the averages.
    fn observe(&mut self, dead: f64, dt: f64, rates: Rates, frame: usize) {
        let rate = (dead - self.dead_before).max(0.0) / dt;
        let (fast, slow) = ((dt / rates.fast_s).min(1.0), (dt / rates.slow_s).min(1.0));
        self.fast += (rate - self.fast) * fast;
        self.slow += (rate - self.slow) * slow;
        self.fast_start *= 1.0 - fast;
        self.slow_start *= 1.0 - slow;
        if dead > self.dead_before {
            self.quiet_since = frame;
        }
        self.dead_before = dead;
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
    /// The part of `copied` that was in segments already sealed in the
    /// recording's first frame: what the store held before it was recorded.
    copied_old: f64,
    written: f64,
    dead_sum: f64,
    dead_peak: f64,
    live_sum: f64,
    /// The most that what was held was of what was live in it.
    bloat_peak: f64,
    /// Segments were held at some counted frame with nothing live in them
    /// (wholly freed ones waiting at the gate): no multiple of nothing.
    bloat_unbounded: bool,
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

/// A segment the rule names at a frame (or one with nothing live in it).
#[derive(Debug, Clone, Copy)]
struct Named {
    /// Its index among the held segments
    place: usize,
    scan: usize,
    age: f64,
    dead: f64,
    live: f64,
}

/// One pass of the engine's compactor over `named` (in the scan's order),
/// less those already `taken`: the indices in `named` of the segments it
/// moves, none if its gate is shut. As `compact_threshold_pass`: the list
/// of the [`PASS_SEGMENTS`] youngest is kept while scanning, the dead bytes
/// of every segment that is put on it are added up, also of one that a
/// younger then pushes off, and the list is moved if that sum is a segment.
fn pass(named: &[Named], taken: &[bool], segment_bytes: f64) -> Vec<usize> {
    // (youngest first; among equals the one scanned first)
    let mut list: Vec<usize> = Vec::with_capacity(PASS_SEGMENTS + 1);
    let mut potential = 0.0;
    for (index, segment) in named.iter().enumerate() {
        if taken[index] {
            continue;
        }
        if list.len() < PASS_SEGMENTS || segment.age > named[list[list.len() - 1]].age {
            let at = list.partition_point(|&other| named[other].age >= segment.age);
            list.insert(at, index);
            list.truncate(PASS_SEGMENTS);
            potential += segment.dead;
        }
    }
    if potential >= segment_bytes {
        list
    } else {
        Vec::new()
    }
}

/// Replays `recording` under `policy`, and counts from the frame
/// [`Recording::from`] on. `gate`: the engine's compactor moves nothing in a
/// pass unless its sum of dead bytes comes to a whole segment ([`pass`]); a
/// wholly freed segment waits at that gate like any other. Without it every
/// segment the rule names is moved in the frame it is named, and one with
/// nothing live is released at once.
fn simulate(recording: &Recording, policy: Policy, rates: Rates, gate: bool) -> Outcome {
    // What a segment can hold: all of it but the footer.
    let size = (recording.segment_bytes - FOOTER_BYTES).max(1.0);
    let live_of = |part: &Part, frame: usize| {
        part.share * (size - recording.lives[part.life].freed_at(frame, size)).max(0.0)
    };
    // A life that was sealed before the recording began: what a rule copies
    // of it is the store's backlog, not the cost of what was recorded.
    let old = |part: &Part| {
        let life = &recording.lives[part.life];
        life.first == 0 && life.sealed == Some(0)
    };
    let from_sealing = policy.rate_from_sealing();
    let mut held: Vec<Held> = Vec::new();
    let mut outcome = Outcome::default();
    // The compactor's segment being filled: its parts, the bytes put into
    // it, and those bytes times the ages of the segments they came from.
    let mut filling: Vec<Part> = Vec::new();
    let (mut filled, mut filled_age) = (0.0, 0.0);
    let mut made = 0;
    let mut next_life = 0;
    let mut by_start: Vec<usize> = (0..recording.lives.len()).collect();
    by_start.sort_by_key(|&life| recording.lives[life].first);
    for frame in 0..recording.times_ms.len() {
        let counting = frame >= recording.from;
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
            let recorded = &recording.lives[life];
            held.push(Held::new(
                vec![Part { life, share: 1.0 }],
                size,
                None,
                frame,
                (recorded.place.min(MADE_AFTER - 1), recorded.age as f64),
                0.0,
            ));
        }
        // What the rule names at this frame, and whether each held segment
        // is to go.
        let mut named: Vec<Named> = Vec::new();
        let mut going = vec![false; held.len()];
        for (place, segment) in held.iter_mut().enumerate() {
            let live: f64 = segment.parts.iter().map(|part| live_of(part, frame)).sum();
            let dead = (segment.capacity - live).max(0.0);
            // A recorded segment is sealed when the recording says so.
            let mut sealed_now = false;
            if segment.sealed_at.is_none() {
                let life = &recording.lives[segment.parts[0].life];
                if life.sealed.is_some_and(|at| at <= frame) {
                    segment.sealed_at = Some(frame);
                    sealed_now = true;
                    // (one that was sealed in the first frame was written
                    // before the recording began)
                    if counting && life.sealed != Some(0) {
                        outcome.written += size;
                    }
                }
            }
            if sealed_now && from_sealing {
                // The rate is of what is freed from here on: not of what
                // was freed while it was written, nor of what its session
                // left unwritten, which is freed bytes from this frame. And
                // this frame is no look at its rate.
                segment.seal(dead, frame);
            } else {
                segment.observe(dead, dt, rates, frame);
            }
            let Some(sealed_at) = segment.sealed_at else {
                // (still being written; with nothing live in it, it is gone)
                going[place] = live <= 0.5;
                continue;
            };
            let (scan, age) = (segment.scan, segment.age);
            if live <= 0.5 {
                // Nothing live: released at no cost, by any rule.
                named.push(Named {
                    place,
                    scan,
                    age,
                    dead,
                    live: 0.0,
                });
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
                observed: segment.slow_start < 1.0,
                sealed_for: seconds(sealed_at),
                quiet_for: seconds(segment.quiet_since),
            };
            if dead > 0.0 && policy.moves(&seen) {
                named.push(Named {
                    place,
                    scan,
                    age,
                    dead,
                    live,
                });
            }
        }
        if gate {
            // The engine's passes, one after another until one moves nothing.
            named.sort_by_key(|segment| segment.scan);
            let mut taken = vec![false; named.len()];
            loop {
                let list = pass(&named, &taken, recording.segment_bytes);
                if list.is_empty() {
                    break;
                }
                for index in list {
                    taken[index] = true;
                    going[named[index].place] = true;
                }
            }
        } else {
            for segment in &named {
                going[segment.place] = true;
            }
        }
        // (a part that is moved, and the age of the segment it leaves)
        let mut moved: Vec<(Part, f64)> = Vec::new();
        for segment in &named {
            if going[segment.place] && segment.live > 0.5 {
                let parts = &held[segment.place].parts;
                if counting {
                    outcome.copied += segment.live;
                    outcome.copied_old += parts
                        .iter()
                        .filter(|part| old(part))
                        .map(|part| live_of(part, frame))
                        .sum::<f64>();
                    outcome.moves += 1;
                }
                moved.extend(parts.iter().map(|part| (*part, segment.age)));
            }
        }
        let mut place = 0;
        held.retain(|_| {
            place += 1;
            !going[place - 1]
        });
        // What was moved fills the compactor's segments, in order; a part
        // that does not fit is split.
        for (part, age) in moved {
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
                    filled_age += live * age;
                    break;
                }
                let fits = room / live;
                filling.push(Part {
                    life: left.life,
                    share: left.share * fits,
                });
                filled_age += room * age;
                left.share *= 1.0 - fits;
                // It is full and sealed. What died in it while it was being
                // filled is dead at its sealing, and none of its rate.
                let parts = std::mem::take(&mut filling);
                let live_now: f64 = parts.iter().map(|part| live_of(part, frame)).sum();
                held.push(Held::new(
                    parts,
                    size,
                    Some(frame),
                    frame,
                    (MADE_AFTER + made, filled_age / size),
                    if from_sealing {
                        (size - live_now).max(0.0)
                    } else {
                        0.0
                    },
                ));
                made += 1;
                (filled, filled_age) = (0.0, 0.0);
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
            (filled, filled_age) = (0.0, 0.0);
        }
        let filling_live: f64 = filling.iter().map(|part| live_of(part, frame)).sum();
        dead += (filled - filling_live).max(0.0);
        live += filling_live;
        let count = held.len() + usize::from(!filling.is_empty());
        outcome.held_end = count;
        if !counting {
            continue;
        }
        outcome.dead_sum += dead;
        outcome.dead_peak = outcome.dead_peak.max(dead);
        outcome.live_sum += live;
        if live > 0.0 {
            let bloat = count as f64 * recording.segment_bytes / live;
            outcome.bloat_peak = outcome.bloat_peak.max(bloat);
        } else if count > 0 {
            outcome.bloat_unbounded = true;
        }
        outcome.held_sum += count as f64;
        outcome.held_peak = outcome.held_peak.max(count);
        outcome.frames += 1;
    }
    outcome
}

fn mib(bytes: f64) -> String {
    format!("{:.1}", bytes / (1 << 20) as f64)
}

/// What went through the store, a second, over `seconds`; `synced`: the
/// bytes the sessions' syncs closed in that time (the store's
/// `bytes_written`).
fn through_text(through: &Through, seconds: f64, synced: f64) -> String {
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
         synced {} (what the sessions' syncs closed: {} for a byte users wrote; a session \
         that is not synced has allocated what is not in this)\n  \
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
        kib(synced),
        or_none(
            Some(moved(|io| io.user_write_bytes))
                .filter(|users| *users > 0.0)
                .map(|users| synced / users),
            2
        ),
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
/// the background sessions' part and what syncs left unused. (The padding
/// is of all sessions, and the background sessions' is in their part too:
/// it is taken off twice. The frame does not have it apart; where a sync is
/// not padded to a page it is 64 bytes a sync of theirs, and the unwritten
/// end of every segment such a session closes.) `None`: nothing is left
/// (the counters did not move, or went back, or the background sessions'
/// part and the padding are all that was allocated).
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
        .saturating_sub(recording.times_ms[recording.from]) as f64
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
    let synced = recording
        .bytes_written
        .1
        .saturating_sub(recording.bytes_written.0) as f64;
    let mut out = format!(
        "{} frames over {:.0} s; segments of {} MiB; {} lives, {} sealed; the store wrote {} MiB while recorded\n",
        recording.times_ms.len() - recording.from,
        seconds,
        mib(size),
        recording.lives.len(),
        sealed,
        mib(synced),
    );
    if recording.from > 0 {
        out.push_str(&format!(
            "a window: the {} frames before it are replayed and not counted (the lives and the \
             sealed segments above are of all the frames read)\n",
            recording.from
        ));
    }
    match &recording.through {
        Some(through) if seconds > 0.0 => out.push_str(&through_text(through, seconds, synced)),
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
    // (With any pinned cache the engine pins every segment it hands out and
    // unpins the oldest when over its budget: every life is pinned at some
    // time, so what tells a small cache from a large one is the part of the
    // sealed segments that was pinned, frame by frame.)
    let pinned = recording.lives.iter().filter(|life| life.pinned).count();
    if pinned > 0 {
        let (were, all) = recording.sealed_pinned;
        out.push_str(&format!(
            "NOTE: {:.0} % of the sealed segments were pinned while recorded (frame by frame; \
             {pinned} of the {} lives at some time): the engine's compactor has another pass \
             for a pinned segment (16 a pass, a threshold of their own); here they are judged \
             as the others are, as in a store with nothing pinned.\n",
            100.0 * were as f64 / all.max(1) as f64,
            recording.lives.len()
        ));
    }
    let counted = recording.through.as_ref().and_then(written_by_users);
    out.push_str(&match counted {
        Some(written) => format!(
            "written, for the amplification: {} MiB (the engine's counters: allocated, less the \
             background sessions' part and what syncs left unused)\n",
            mib(written)
        ),
        None => format!(
            "written, for the amplification: the segments sealed while recorded, each taken to \
             be full ({})\n",
            if recording.through.is_some() {
                "the engine's counters leave nothing for the users' sessions while recorded"
            } else {
                "the recording has no counters"
            }
        ),
    });
    out.push_str(if gate {
        "the compactor's gate: as the engine has it (a pass takes the 8 youngest of the segments \
         the rule names, if the dead bytes of those its scan put on its list come to a whole \
         segment; a wholly freed segment waits there too)\n"
    } else {
        "the compactor's gate: lifted (every segment the rule names is moved in the frame it is \
         named, and a wholly freed one is released at once)\n"
    });
    out.push_str(&format!(
        "\n{:<34} {:>11} {:>9} {:>7} {:>7} {:>7} {:>13} {:>13} {:>8} {:>10} {:>10} {:>9} {:>9}\n",
        "policy",
        "copied MiB",
        "of it old",
        "moves",
        "amp",
        "share",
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
        // (nothing written: what was copied is not a multiple of it)
        let amp = if written > 0.0 {
            format!("{:.3}", (written + o.copied) / written)
        } else {
            "-".to_string()
        };
        let held_bytes = (o.held_sum / frames) * size;
        // what was held over what was live in it: on average, at most
        let bloat = if o.live_sum > 0.0 {
            format!("{:.2}", o.held_sum * size / o.live_sum)
        } else if o.held_sum > 0.0 {
            "-".to_string()
        } else {
            "0.00".to_string()
        };
        let bloat_peak = if o.bloat_unbounded {
            "-".to_string()
        } else {
            format!("{:.2}", o.bloat_peak)
        };
        out.push_str(&format!(
            "{:<34} {:>11} {:>9} {:>7} {:>7} {:>6.1}% {:>13} {:>13} {:>7.1}% {:>10} {:>10} {:>9} {:>9}\n",
            name,
            mib(o.copied),
            mib(o.copied_old),
            o.moves,
            amp,
            // the compactor's share of all that was written
            if written + o.copied > 0.0 {
                100.0 * o.copied / (written + o.copied)
            } else {
                0.0
            },
            mib(o.dead_sum / frames),
            mib(o.dead_peak),
            if held_bytes > 0.0 {
                100.0 * (o.dead_sum / frames) / held_bytes
            } else {
                0.0
            },
            bloat,
            bloat_peak,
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
  --fast, --slow  the seconds the two averages of the rate look back over (30, 3600; from
                  0.25 to 1e9)
  --no-gate       lift the engine's gate: without this a pass of the compactor takes the 8
                  youngest segments the rule names, and only if the dead bytes of those its
                  scan put on its list come to a whole segment
  --from-ms, --to-ms
                  count the frames from and to these times only (Unix milliseconds); the
                  replay still begins at the recording's first frame, and ends at --to-ms

  Columns: copied (by the simulated compactor) and the part of it that was in segments already
  sealed in the first frame (old); amp = (written + copied) / written, `-` where nothing was
  written; share = copied / (written + copied); dead and bloat (held over live, `-` where
  segments were held with nothing live in them) on average and at the peak.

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
                .filter(|v| !v.is_nan() && *v >= 0.0)
                .ok_or(format!("{name} needs a number, 0 or more"))
        };
        let step = match arg.as_str() {
            "--help" | "-h" => {
                print!("{USAGE}");
                return std::process::ExitCode::SUCCESS;
            }
            // (an average over more than thirty years is none)
            "--fast" => number("--fast").map(|v| rates.fast_s = v.clamp(0.25, 1e9)),
            "--slow" => number("--slow").map(|v| rates.slow_s = v.clamp(0.25, 1e9)),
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
        recorded_as(times_ms, segments, |segment, frame| Segment {
            freed: freed(segment, frame as f64 / 4.0).min(SIZE),
            state: if frame == 0 {
                STATE_ACTIVE
            } else {
                STATE_READ_ONLY
            },
            age: 0,
        })
    }

    /// A recording, four frames a second, of segments that are each what
    /// `of(segment, frame)` says: freed bytes, state and the engine's age.
    fn recording_as(
        frames: usize,
        segments: usize,
        of: impl Fn(usize, usize) -> Segment,
    ) -> Recording {
        let times: Vec<u64> = (0..frames as u64).map(|frame| frame * 250).collect();
        read_back(&recorded_as(&times, segments, of), "as")
    }

    fn recorded_as(
        times_ms: &[u64],
        segments: usize,
        of: impl Fn(usize, usize) -> Segment,
    ) -> Vec<u8> {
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
            let now: Vec<Segment> = (0..segments).map(|s| of(s, frame)).collect();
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
        // With averages that look back over far more than the recording
        // the mean is the plain one: 7.75 MiB freed since the sealing (a
        // quarter of a second in) over the seconds since, and a minute of
        // that is the 8 MiB dead 58.125 s after the sealing. The first
        // frame at or past that is 58.25 s after it, 58.5 s in; the 8 MiB
        // were all dead from 8 s in.
        let long = Rates {
            fast_s: 1e9,
            slow_s: 1e9,
        };
        let plain = held_for(&simulate(&r, rule(true), long, false));
        assert!((plain - 50.5).abs() < 0.3, "{plain}");
    }

    #[test]
    fn a_segments_averages_are_of_what_was_seen_since_its_sealing() {
        let mut segment = Held::new(Vec::new(), 1000.0, None, 0, (0, 0.0), 0.0);
        // While it was written, much was freed in it.
        segment.observe(400.0, 0.25, RATES, 1);
        assert!(segment.fast > 0.0 && segment.fast_start < 1.0);
        // Sealed with 500 dead: nothing has been seen, and what is dead by
        // now is none of what will be.
        segment.seal(500.0, 2);
        let rates = |s: &Held| {
            (
                Held::rate(s.fast, s.fast_start),
                Held::rate(s.slow, s.slow_start),
            )
        };
        assert_eq!(rates(&segment), (0.0, 0.0));
        assert_eq!((segment.fast_start, segment.slow_start), (1.0, 1.0));
        // One look, a quarter of a second on, 3 bytes more dead: both means
        // are 12 a second, exactly, whatever they look back over (the frame
        // of the sealing was no look at a rate of 0).
        segment.observe(503.0, 0.25, RATES, 3);
        let (fast, slow) = rates(&segment);
        assert!(
            (fast - 12.0).abs() < 1e-9 && (slow - 12.0).abs() < 1e-9,
            "{fast} {slow}"
        );
        segment.observe(506.0, 0.25, RATES, 4);
        let (fast, slow) = rates(&segment);
        assert!(
            (fast - 12.0).abs() < 1e-9 && (slow - 12.0).abs() < 1e-9,
            "{fast} {slow}"
        );
        // A look that sees nothing freed: the mean of 12, 12 and 0 where
        // the three weigh nearly the same (a minute), less where the last
        // weighs more (five seconds).
        segment.observe(506.0, 0.25, RATES, 5);
        let (fast, slow) = rates(&segment);
        assert!((slow - 8.0).abs() < 0.05, "{slow}");
        assert!(fast < slow && fast > 7.0, "{fast}");
        assert_eq!(segment.quiet_since, 4);
    }

    #[test]
    fn a_rate_that_was_never_looked_at_moves_nothing() {
        // Sealed a quarter dead in the second frame and nothing freed
        // after: with no seconds to wait, the rule moves it at the first
        // look after the sealing, not in the frame it is sealed in.
        let r = recording(8, 1, |_, s| if s < 0.25 { 0 } else { SIZE / 4 });
        let rule = Policy::Rate {
            patience_s: 60.0,
            floor: 0.05,
            warm_s: 0.0,
            from_sealing: true,
        };
        let outcome = simulate(&r, rule, RATES, false);
        assert_eq!(outcome.moves, 1);
        // (held a quarter dead in the frame of its sealing only)
        assert_eq!(outcome.dead_sum, f64::from(SIZE / 4));
        // A segment that is sealed in the recording's first frame, half
        // dead: what is dead in it then is no burst of freeing. It is moved
        // after its five seconds, and what is copied is the store's backlog.
        let r = recording_as(4 * 10, 1, |_, _| Segment {
            freed: SIZE / 2,
            state: STATE_READ_ONLY,
            age: 0,
        });
        let rule = Policy::Rate {
            patience_s: 600.0,
            floor: 0.05,
            warm_s: 5.0,
            from_sealing: true,
        };
        let outcome = simulate(&r, rule, RATES, false);
        assert_eq!(outcome.moves, 1);
        assert_eq!(outcome.dead_sum, 20.0 * f64::from(SIZE / 2));
        assert_eq!(outcome.copied, f64::from(SIZE / 2) - 64.0);
        assert_eq!(outcome.copied_old, outcome.copied);
        // (a segment the recording saw being written is not the backlog)
        let r = recording(4 * 10, 1, |_, s| if s < 1.0 { 0 } else { SIZE / 2 });
        let outcome = simulate(&r, Policy::Fixed { share: 0.5 }, RATES, false);
        assert_eq!((outcome.moves, outcome.copied_old), (1, 0.0));
    }

    #[test]
    fn what_died_in_the_compactors_segment_before_it_was_full_is_none_of_its_rate() {
        let mib = |n: u32| n << 20;
        // A is given up 16 MiB unwritten and loses 4 MiB more at 10 s; B
        // loses 12 MiB at 100 s. Nothing else is ever freed.
        let r = recording(4 * 150, 2, |segment, s| match segment {
            0 if s < 0.25 => 0,
            0 if s < 10.0 => mib(16),
            0 => mib(20),
            _ if s < 100.0 => 0,
            _ => mib(12),
        });
        let rule = Policy::Rate {
            patience_s: 60.0,
            floor: 0.05,
            warm_s: 5.0,
            from_sealing: true,
        };
        // A is moved after its five seconds (16 MiB into the compactor's
        // segment, of which 4 die there); B some seconds after its burst,
        // and 16 of its 20 MiB fill that segment, which is sealed with
        // 4 MiB dead in it and frees nothing after: it is moved in its turn
        // five seconds on, for the 28 MiB live in it. (Taken for 4 MiB
        // freed in its first quarter of a second, it would be held for
        // some forty seconds, past this recording's end.)
        let outcome = simulate(&r, rule, RATES, false);
        assert_eq!(outcome.moves, 3);
        let copied = f64::from(mib(16 + 20 + 28));
        assert!(
            (outcome.copied - copied).abs() < 1024.0,
            "{}",
            outcome.copied
        );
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
    fn a_pass_is_the_engines() {
        let named = |ages_and_dead: &[(f64, f64)]| -> Vec<Named> {
            ages_and_dead
                .iter()
                .enumerate()
                .map(|(place, &(age, dead))| Named {
                    place,
                    scan: place,
                    age,
                    dead,
                    live: 1.0,
                })
                .collect()
        };
        let segment = f64::from(SIZE);
        let mib = |n: f64| n * (1 << 20) as f64;
        // Four old segments with 20 MiB dead each at the lower places, then
        // eight young ones with 2 MiB each: the scan puts all twelve on its
        // list at one time or another (the young push the old off), its sum
        // is 96 MiB, and the eight young are moved, for 16 MiB.
        let mut all: Vec<(f64, f64)> = vec![(10.0, mib(20.0)); 4];
        all.extend((0..8).map(|i| (100.0 + f64::from(i), mib(2.0))));
        let segments = named(&all);
        let mut taken = vec![false; 12];
        let first = pass(&segments, &taken, segment);
        // (youngest first)
        assert_eq!(first, [11, 10, 9, 8, 7, 6, 5, 4]);
        for index in first {
            taken[index] = true;
        }
        // The next pass has the four old ones, 80 MiB; and then none.
        assert_eq!(pass(&segments, &taken, segment), [0, 1, 2, 3]);
        assert!(pass(&segments, &[true; 12], segment).is_empty());
        // The same twelve with the young at the lower places: when the scan
        // comes to the old ones its list is full of younger segments, they
        // are never on it, the sum is the 16 MiB of the eight, and nothing
        // is moved.
        let mut all: Vec<(f64, f64)> = (0..8).map(|i| (100.0 + f64::from(i), mib(2.0))).collect();
        all.extend([(10.0, mib(20.0)); 4]);
        assert!(pass(&named(&all), &[false; 12], segment).is_empty());
        // Of equals, those the scan came to first; and a list that is not
        // full is moved too if it has a segment's worth.
        let equal = named(&[(5.0, mib(20.0)); 9]);
        assert_eq!(pass(&equal, &[false; 9], segment), [0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(
            pass(&named(&[(5.0, mib(16.0)); 2]), &[false; 2], segment),
            [0, 1]
        );
        assert!(pass(&named(&[(5.0, mib(31.0))]), &[false], segment).is_empty());
        // One that is as old as the last of a full list is not put on it,
        // and what is dead in it is not in the sum: eight with 3 MiB each
        // and a ninth of their age with 20 are 24 MiB to the pass, not 44.
        let mut equal = vec![(5.0, mib(3.0)); 8];
        equal.push((5.0, mib(20.0)));
        assert!(pass(&named(&equal), &[false; 9], segment).is_empty());
        // A younger ninth goes on, for 44 MiB, and pushes off the last of
        // the equals the scan came to.
        equal[8].0 = 6.0;
        assert_eq!(
            pass(&named(&equal), &[false; 9], segment),
            [8, 0, 1, 2, 3, 4, 5, 6]
        );
    }

    #[test]
    fn the_scan_is_in_the_order_of_the_file() {
        // Eight young segments with 2 MiB dead each and four old ones with
        // 20 MiB each. With the young at the lower places the scan's list
        // is full of them when it comes to the old, the sum is 16 MiB, and
        // nothing is moved; with the old at the lower places every one of
        // the twelve is on the list at one time or another, and all go, in
        // two passes. Which of them were taken for writing first (the
        // others' places are free in the first frame), and so are the first
        // this program holds, is of no account: nor is their age, but for
        // who is pushed off the list.
        let of = |young_low: bool, young_first: bool| {
            recording_as(4 * 5, 12, move |segment, frame| {
                let young = if young_low { segment < 8 } else { segment >= 4 };
                Segment {
                    freed: match (frame < 8, young) {
                        (true, _) => 0,
                        (false, true) => 2 << 20,
                        (false, false) => 20 << 20,
                    },
                    state: match frame {
                        0 if young != young_first => STATE_FREE,
                        0 | 1 => STATE_ACTIVE,
                        _ => STATE_READ_ONLY,
                    },
                    age: if young { 100 + segment as u64 } else { 10 },
                }
            })
        };
        let rule = Policy::Fixed { share: 0.05 };
        let r = of(true, false);
        assert_eq!((r.lives[0].place, r.lives[0].first), (8, 0));
        for (young_low, young_first, moves) in [
            (true, false, 0),
            (true, true, 0),
            (false, false, 12),
            (false, true, 12),
        ] {
            assert_eq!(
                simulate(&of(young_low, young_first), rule, RATES, true).moves,
                moves,
                "{young_low} {young_first}"
            );
        }
    }

    #[test]
    fn the_youngest_are_those_the_engine_calls_young() {
        // Nine segments sealed in the same frame, three fifths dead from
        // the first second on; the engine's age of the one at place 1 is
        // the least, and it has more dead than the others (three quarters).
        let dead = |segment: usize| {
            if segment == 1 {
                (SIZE / 4) * 3
            } else {
                (SIZE / 5) * 3
            }
        };
        let r = recording_as(4 * 10, 9, |segment, frame| Segment {
            freed: if frame < 4 { 0 } else { dead(segment) },
            state: if frame == 0 {
                STATE_ACTIVE
            } else {
                STATE_READ_ONLY
            },
            age: if segment == 1 {
                1
            } else {
                1000 - segment as u64
            },
        });
        // A pass takes the eight youngest: all but the one at place 1,
        // which is then alone with 24 MiB dead and stays.
        let outcome = simulate(&r, Policy::Fixed { share: 0.5 }, RATES, true);
        assert_eq!(outcome.moves, 8);
        let live = 8.0 * (f64::from(SIZE - dead(0)) - 64.0);
        assert!((outcome.copied - live).abs() < 1.0, "{}", outcome.copied);

        // A segment of the compactor's own is as old as what was moved into
        // it. Three old segments (age 10) lose three fifths at 1 s, and the
        // 38.4 MiB live in them fill one segment of the compactor's and
        // part of the next; at 5 s they lose a fifth more, which leaves the
        // compactor's full segment half dead; and eight young segments (age
        // 100) lose three quarters at 5 s. The pass at 5 s takes the eight
        // young (8 MiB live each); the compactor's segment, older than all
        // of them, is then alone with 16 MiB dead and stays.
        let r = recording_as(4 * 10, 11, |segment, frame| Segment {
            freed: match (segment < 3, frame) {
                (_, 0..4) => 0,
                (true, 4..20) => (SIZE / 5) * 3,
                (true, _) => (SIZE / 5) * 4,
                (false, 4..20) => 0,
                (false, _) => (SIZE / 4) * 3,
            },
            state: if frame == 0 {
                STATE_ACTIVE
            } else {
                STATE_READ_ONLY
            },
            age: if segment < 3 { 10 } else { 100 },
        });
        let outcome = simulate(&r, Policy::Fixed { share: 0.5 }, RATES, true);
        assert_eq!(outcome.moves, 3 + 8);
        let copied = 3.0 * (f64::from(SIZE / 5) * 2.0 - 64.0) + 8.0 * (f64::from(SIZE / 4) - 64.0);
        assert!(
            (outcome.copied - copied).abs() < 64.0,
            "{} {copied}",
            outcome.copied
        );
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
    fn a_window_of_a_recording_is_counted_alone() {
        let times: Vec<u64> = (0..40u64).map(|frame| 1_000 + frame * 250).collect();
        let file = recorded(&times, 2, |_, s| (s * 1000.0) as u32);
        let all = read_within("f", file.as_slice(), ALL, 1 << 20).unwrap();
        assert_eq!((all.times_ms.len(), all.from), (40, 0));
        // From the eleventh frame to the twenty-first, both of them in it:
        // the frames before the window are kept, to be replayed, and those
        // after it are not read.
        let part = read_within("f", file.as_slice(), (3_500, 6_000), 1 << 20).unwrap();
        assert_eq!((part.times_ms.len(), part.from), (21, 10));
        assert_eq!(
            (
                part.times_ms[part.from],
                part.times_ms[part.times_ms.len() - 1]
            ),
            (3_500, 6_000)
        );
        // The lives are whole, from the recording's first frame.
        assert_eq!(part.lives.len(), 2);
        assert_eq!((part.lives[0].first, part.lives[0].freed[0]), (0, 0));
        assert_eq!(part.lives[0].freed[10], 2500);
        // What the store synced is of the window.
        assert_eq!(part.bytes_written, (10, 20));
        // A window with one frame in it is no more a recording than a file
        // with one.
        assert!(read_within("f", file.as_slice(), (3_500, 3_600), 1 << 20).is_err());
        assert!(read_within("f", file.as_slice(), (60_000, 70_000), 1 << 20).is_err());

        // A segment half dead from its first second on: today's rule moves
        // it then. In a window that begins after that, the move is not
        // counted, and the segments are as the rule left them: the 16 MiB
        // live, in a segment of the compactor's with nothing dead in it.
        let times: Vec<u64> = (0..40u64).map(|frame| frame * 250).collect();
        let file = recorded(&times, 1, |_, s| if s < 1.0 { 0 } else { SIZE / 2 });
        let fixed = Policy::Fixed { share: 0.5 };
        let whole = read_within("f", file.as_slice(), ALL, 1 << 20).unwrap();
        let outcome = simulate(&whole, fixed, RATES, false);
        assert_eq!((outcome.moves, outcome.frames), (1, 40));
        let late = read_within("f", file.as_slice(), (5_000, u64::MAX), 1 << 20).unwrap();
        let outcome = simulate(&late, fixed, RATES, false);
        assert_eq!(
            (outcome.moves, outcome.copied, outcome.frames),
            (0, 0.0, 20)
        );
        assert_eq!(
            (outcome.dead_sum, outcome.held_end, outcome.written),
            (0.0, 1, 0.0)
        );
        let text = report(&late, &[("fixed".to_string(), fixed)], RATES, false);
        assert!(text.starts_with("20 frames over 5 s"), "{text}");
        // (nothing was written in the window: no amplification)
        let row: Vec<&str> = text.lines().last().unwrap().split_whitespace().collect();
        assert_eq!(
            row[..6],
            ["fixed", "0.0", "0.0", "0", "-", "0.0%"],
            "{text}"
        );
        // What is held and what is dead in it are of the window too: the
        // same segment under a rule that never moves it holds 16 MiB dead
        // in each of the window's 20 frames, and of the 16 frames it was
        // dead in before the window none is counted.
        let never = simulate(&late, Policy::Fixed { share: 1.0 }, RATES, false);
        assert_eq!(
            (never.frames, never.held_sum, never.held_peak),
            (20, 20.0, 1)
        );
        assert_eq!(never.dead_sum, 20.0 * f64::from(SIZE / 2));
        assert_eq!(never.live_sum, 20.0 * (f64::from(SIZE / 2) - 64.0));
        // A recording without counters takes what was sealed while it was
        // recorded for what was written: not a segment that was sealed
        // before its first frame.
        // One that was taken and sealed between two frames, and so is first
        // seen sealed, was written while recorded.
        let file = recorded_as(&times, 3, |segment, frame| Segment {
            freed: 0,
            state: match (segment, frame) {
                (0, _) => STATE_READ_ONLY,
                (1, 0) => STATE_ACTIVE,
                (1, _) => STATE_READ_ONLY,
                (_, 0..4) => STATE_FREE,
                _ => STATE_READ_ONLY,
            },
            age: 0,
        });
        let three = read_within("f", file.as_slice(), ALL, 1 << 20).unwrap();
        assert_eq!(
            simulate(&three, fixed, RATES, false).written,
            2.0 * (f64::from(SIZE) - 64.0)
        );
        // Copied with nothing written (a segment sealed before the window
        // that is half dead inside it): no amplification, and all that was
        // written is the compactor's.
        let file = recorded(&times, 1, |_, s| if s < 6.0 { 0 } else { SIZE / 2 });
        let late = read_within("f", file.as_slice(), (5_000, u64::MAX), 1 << 20).unwrap();
        let text = report(&late, &[("fixed".to_string(), fixed)], RATES, false);
        let row: Vec<&str> = text.lines().last().unwrap().split_whitespace().collect();
        assert_eq!(
            row[..6],
            ["fixed", "16.0", "0.0", "1", "-", "100.0%"],
            "{text}"
        );
        // Held with nothing live in it (one wholly freed segment alone at
        // the gate): no bloat to state, on average or at the peak.
        let file = recorded(&times, 1, |_, s| if s < 1.0 { 0 } else { SIZE - 64 });
        let late = read_within("f", file.as_slice(), (5_000, u64::MAX), 1 << 20).unwrap();
        let text = report(&late, &[("fixed".to_string(), fixed)], RATES, true);
        let row: Vec<&str> = text.lines().last().unwrap().split_whitespace().collect();
        assert_eq!(row[9..13], ["-", "-", "1", "1"], "{text}");
        let refused = read_within("f", file.as_slice(), (60_000, 70_000), 1 << 20)
            .err()
            .expect("refused");
        assert!(
            refused.contains("between --from-ms and --to-ms (0 of its 40"),
            "{refused}"
        );
        assert!(
            text.contains("the 20 frames before it are replayed and not counted"),
            "{text}"
        );
        assert!(!report(&whole, &[], RATES, false).contains("a window"));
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

        // A policy's row is over what the counters say was written (the
        // 40960 bytes), not over the sealed segments: a rule that moves a
        // segment a quarter dead copies the 17 MiB live in the one that has
        // 15 MiB freed and, when 8 MiB of it are freed, the 24 MiB of the
        // first, each less its footer. Both were sealed before the
        // recording began: all of it is old.
        let quarter = Policy::Fixed { share: 0.25 };
        let outcome = simulate(&recorded, quarter, RATES, false);
        let copied = f64::from(41u32 << 20) - 128.0;
        assert_eq!(
            (outcome.moves, outcome.copied, outcome.copied_old),
            (2, copied, copied)
        );
        let text = report(&recorded, &[("quarter".to_string(), quarter)], RATES, false);
        let row = text
            .lines()
            .find(|line| line.starts_with("quarter"))
            .expect("its row");
        let words: Vec<&str> = row.split_whitespace().collect();
        assert_eq!(words[1..4], ["41.0", "41.0", "2"], "{row}");
        assert_eq!(
            words[4],
            format!("{:.3}", (40960.0 + copied) / 40960.0),
            "{row}"
        );
        assert_eq!(words[5], "99.9%", "{row}");
        assert!(text.contains("written, for the amplification: 0.0 MiB (the engine's counters"));

        // Without samples (the read cache off) there is no share to state.
        // The store's synced bytes are said, and for a byte users wrote
        // only where users wrote; counters that did not move are not "no
        // counters".
        let quiet = recording(3, 1, |_, _| 0);
        let text = report(&quiet, &[], RATES, false);
        assert!(text.contains("no read was sampled"), "{text}");
        assert!(!text.contains("of the live bytes"), "{text}");
        assert!(
            text.contains("synced 4.0 B/s (what the sessions' syncs closed: - for a byte"),
            "{text}"
        );
        assert!(
            text.contains(
                "(the engine's counters leave nothing for the users' sessions while recorded)"
            ),
            "{text}"
        );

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
        assert!(
            matches!(Policy::parse("rate:warm=5").unwrap(), Policy::Rate { patience_s, warm_s, from_sealing, .. } if patience_s == 600.0 && warm_s == 5.0 && from_sealing)
        );
        assert!(
            matches!(Policy::parse("rate-from-zero:patience=120").unwrap(), Policy::Rate { patience_s, floor, warm_s, from_sealing } if patience_s == 120.0 && floor == 0.05 && warm_s == 0.0 && !from_sealing)
        );
        for bad in [
            "other",
            "fixed:share",
            "fixed:patience=1",
            "rate:floor=x",
            "rate-from-zero:warm=5",
            "rate:patience=1,patience=2",
            "rate:patience=nan",
            "rate:floor=-0.1",
        ] {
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
        // (infinity: never; and a quiet rule over no time at all is at its end)
        assert!(
            matches!(Policy::parse("fixed:share=inf").unwrap(), Policy::Fixed { share } if share.is_infinite())
        );
        let quiet = Policy::parse("quiet:from=0.5,to=0.1,over=0").unwrap();
        let seen = Seen {
            dead: 0.2,
            capacity: 1.0,
            fast: 0.0,
            slow: 0.0,
            observed: true,
            sealed_for: 0.0,
            quiet_for: 0.0,
        };
        assert!(quiet.moves(&seen));
        // Two sealed segments, one of them pinned in the second half of the
        // frames: a quarter of the sealed segments, frame by frame (8 of
        // the 2 x 16 frames they are sealed in), and one life of the two.
        let r = recording_as(17, 2, |segment, frame| Segment {
            freed: 0,
            state: match (segment, frame) {
                (_, 0) => STATE_ACTIVE,
                (1, 9..) => STATE_READ_ONLY | STATE_PINNED,
                _ => STATE_READ_ONLY,
            },
            age: 0,
        });
        let text = report(&r, &[], RATES, false);
        assert!(
            text.contains("NOTE: 25 % of the sealed segments were pinned while recorded (frame by frame; 1 of the 2 lives at some time)"),
            "{text}"
        );
    }
}
