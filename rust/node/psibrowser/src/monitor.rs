//! The storage monitor: the store's segments, drawn as they are.
//!
//! The node of this process holds the store, and the storage engine keeps
//! each segment's meta (its state, the bytes freed in it, its age) and its
//! own counters in the mapped header, where a `HealthReader` reads them
//! without a lock a writer or the compactor takes. So this window asks
//! nothing of the node's thread and parses nothing: every frame it copies
//! the meta (16 bytes a segment) and draws it, and what changed since the
//! frame before is lit for a moment, so that allocation and compaction are
//! seen as they happen and not as a number that moved between two polls.
//!
//! Beside the segments it says what goes through the store, from the
//! engine's own totals (`sal::session_io`), which it turns into rates: the
//! bytes users read and write, the bytes the sessions allocate (and what
//! part of that the compactor and the read cache's promotions are), and
//! how well the read cache has parted what is read from what is not. That
//! last is an estimate, from the reads the cache samples, and is empty
//! while the read cache is off.
//!
//! What is drawn is what the header holds and no more: a segment's state
//! (whether the store keeps it in RAM among it: a pinned segment has a
//! bright frame) and freed bytes, not what is in it. The figures of one frame are loaded
//! one after another and may disagree by what happened in between.

use psinode_storage::{HealthReader, SegmentHealth, StoreHealth, USER_READ_BYTES_COUNTED};
use std::collections::VecDeque;
use std::time::Instant;

/// `segment_meta::segment_flags`
const READ_ONLY: u32 = 1;
/// Pinned: where the store puts what is new and what the read cache found
/// hot, while it has a pinned cache. (Locked in RAM, `mlock`, only in a
/// store that is told to lock them: the node's is not.)
const PINNED: u32 = 2;
const ACTIVE: u32 = 4;
const PENDING: u32 = 8;
const FREE: u32 = 16;
const QUEUED: u32 = 32;

/// The engine's segment size (`sal::SEGMENT_SIZE`).
const SEGMENT_BYTES: u64 = 32 << 20;

const BACKGROUND: u32 = 0x15171b;
const TEXT: u32 = 0xc8ccd4;
const DIM: u32 = 0x6b7280;
const FREE_COLOUR: u32 = 0x2a2e36;
const ACTIVE_COLOUR: u32 = 0xf2a93b;
const PENDING_COLOUR: u32 = 0x9b6ef3;
const QUEUED_COLOUR: u32 = 0x4f8ef7;
/// A read-only segment full of live data, and one that is all freed.
const LIVE_COLOUR: u32 = 0x2f9e6b;
const FREED_COLOUR: u32 = 0x8a4b3a;
/// The frame of a segment that is pinned in RAM.
const PINNED_COLOUR: u32 = 0x7fd4ff;
const RATE_COLOUR: u32 = 0x5fb3a1;
const WRITE_COLOUR: u32 = 0xf2a93b;
/// The strips: a segment that is read, and one in which bytes are freed.
const READS_COLOUR: u32 = 0xffd166;
const FREEING_COLOUR: u32 = 0xe8735a;
const STRIP_COLOUR: u32 = 0x1c1f25;

/// How many frames of rates the graph keeps.
const HISTORY: usize = 360;
/// The numbers are put up anew every this many seconds.
const SAY_EVERY: f32 = 0.5;
/// The seconds a rate that is put up looks back over.
const SMOOTH_SECONDS: f32 = 1.0;
/// And a ratio of two rates (the write amplification, the hot share): ten,
/// or it would be read off a handful of events.
const SLOW_SECONDS: f32 = 10.0;
/// No more steps than this are kept for them: ten seconds of the shortest
/// steps there are (4 ms).
const STEPS: usize = 2500;
/// The seconds a segment's own rates (the strips) are averaged over, and
/// the seconds between two readings of them: the reads of the segments are
/// a sum over every session's table, and a strip needs no more.
const STRIP_SECONDS: f32 = 3.0;
const STRIP_EVERY: f32 = 0.25;
/// How much of a change's light goes each frame (of 255): gone in about a
/// third of a second at 60 frames a second.
const FADE: u8 = 12;

fn mix(a: u32, b: u32, t: u32) -> u32 {
    let t = t.min(255);
    let channel = |shift: u32| {
        let (x, y) = ((a >> shift) & 0xff, (b >> shift) & 0xff);
        ((x * (255 - t) + y * t) / 255) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// The colour of a segment by its state, before any light of a change.
pub fn colour_of(segment: &SegmentHealth) -> u32 {
    let flags = segment.flags;
    if flags & FREE != 0 {
        FREE_COLOUR
    } else if flags & ACTIVE != 0 {
        ACTIVE_COLOUR
    } else if flags & PENDING != 0 {
        PENDING_COLOUR
    } else if flags & QUEUED != 0 {
        QUEUED_COLOUR
    } else if flags & READ_ONLY != 0 {
        let freed = (u64::from(segment.freed) * 255 / SEGMENT_BYTES).min(255) as u32;
        mix(LIVE_COLOUR, FREED_COLOUR, freed)
    } else {
        DIM
    }
}

/// A 3 by 5 letter, its rows from the top, three bits each.
fn glyph(c: char) -> [u8; 5] {
    match c.to_ascii_uppercase() {
        '0' | 'O' => [7, 5, 5, 5, 7],
        '1' => [2, 6, 2, 2, 7],
        '2' | 'Z' => [7, 1, 7, 4, 7],
        '3' => [7, 1, 7, 1, 7],
        '4' => [5, 5, 7, 1, 1],
        '5' | 'S' => [7, 4, 7, 1, 7],
        '6' => [7, 4, 7, 5, 7],
        '7' => [7, 1, 1, 1, 1],
        '8' => [7, 5, 7, 5, 7],
        '9' => [7, 5, 7, 1, 7],
        'A' => [7, 5, 7, 5, 5],
        'B' => [6, 5, 6, 5, 6],
        'C' => [7, 4, 4, 4, 7],
        'D' => [6, 5, 5, 5, 6],
        'E' => [7, 4, 7, 4, 7],
        'F' => [7, 4, 7, 4, 4],
        'G' => [7, 4, 5, 5, 7],
        'H' => [5, 5, 7, 5, 5],
        'I' => [7, 2, 2, 2, 7],
        'J' => [1, 1, 1, 5, 7],
        'K' => [5, 5, 6, 5, 5],
        'L' => [4, 4, 4, 4, 7],
        'M' => [5, 7, 7, 5, 5],
        'N' => [6, 5, 5, 5, 5],
        'P' => [7, 5, 7, 4, 4],
        'Q' => [7, 5, 5, 7, 1],
        'R' => [7, 5, 6, 5, 5],
        'T' => [7, 2, 2, 2, 2],
        'U' => [5, 5, 5, 5, 7],
        'V' => [5, 5, 5, 5, 2],
        'W' => [5, 5, 7, 7, 5],
        'X' => [5, 5, 2, 5, 5],
        'Y' => [5, 5, 2, 2, 2],
        '.' | ',' => [0, 0, 0, 0, 2],
        ':' => [0, 2, 0, 2, 0],
        '-' => [0, 0, 7, 0, 0],
        '/' => [1, 1, 2, 4, 4],
        '%' => [5, 1, 2, 4, 5],
        '>' => [4, 2, 1, 2, 4],
        _ => [0; 5],
    }
}

/// The letters of the monitor: a font of the system's, and the 3 by 5
/// letters above where there is none to be had.
pub struct Typeface {
    font: Option<fontdue::Font>,
    /// A letter at a size, drawn once: its metrics and its coverage.
    drawn: std::collections::HashMap<(char, u32), (fontdue::Metrics, Vec<u8>)>,
}

impl Typeface {
    /// The system's interface font, if this system has one of those known.
    pub fn system() -> Typeface {
        const FILES: [&str; 6] = [
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
            "/System/Library/Fonts/Menlo.ttc",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
        ];
        let font = FILES.iter().find_map(|path| {
            let bytes = std::fs::read(path).ok()?;
            fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()
        });
        Typeface {
            font,
            drawn: Default::default(),
        }
    }

    /// The 3 by 5 letters only.
    #[cfg(test)]
    pub fn plain() -> Typeface {
        Typeface {
            font: None,
            drawn: Default::default(),
        }
    }

    /// The size the font is asked for so that its capitals are `height` tall.
    fn em(height: usize) -> f32 {
        height as f32 / 0.72
    }

    /// The room a digit is given at this size: the widest digit's.
    fn digit(&self, em: f32) -> f32 {
        match &self.font {
            Some(font) => ('0'..='9')
                .map(|c| font.metrics(c, em).advance_width)
                .fold(0.0, f32::max),
            None => 0.0,
        }
    }

    /// How wide `text` is with capitals `height` pixels tall.
    pub fn width(&self, text: &str, height: usize) -> usize {
        let em = Self::em(height);
        match &self.font {
            Some(font) => text
                .chars()
                .map(|c| {
                    if c.is_ascii_digit() {
                        self.digit(em)
                    } else {
                        font.metrics(c, em).advance_width
                    }
                })
                .sum::<f32>()
                .ceil() as usize,
            None => text.chars().count() * 4 * (height / 5).max(1),
        }
    }
}

/// A picture: `width * height` pixels, `0x00RRGGBB`, rows from the top.
pub struct Canvas<'a> {
    pub pixels: &'a mut [u32],
    pub width: usize,
    pub height: usize,
    pub face: &'a mut Typeface,
}

impl Canvas<'_> {
    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, colour: u32) {
        let (x1, y1) = ((x + w).min(self.width), (y + h).min(self.height));
        for row in y.min(y1)..y1 {
            let line = row * self.width;
            for pixel in &mut self.pixels[line + x.min(x1)..line + x1] {
                *pixel = colour;
            }
        }
    }

    /// Writes `text` with capitals `height` pixels tall, their top at `y`;
    /// returns where it ends.
    fn text(&mut self, x: usize, y: usize, height: usize, colour: u32, text: &str) -> usize {
        if self.face.font.is_none() {
            let scale = (height / 5).max(1);
            let mut at = x;
            for c in text.chars() {
                for (row, bits) in glyph(c).iter().enumerate() {
                    for column in 0..3 {
                        if bits & (4 >> column) != 0 {
                            self.fill(at + column * scale, y + row * scale, scale, scale, colour);
                        }
                    }
                }
                at += 4 * scale;
            }
            return at;
        }
        let em = Typeface::em(height);
        let mut pen = x as f32;
        let baseline = (y + height) as i64;
        for c in text.chars() {
            let key = (c, em.to_bits());
            if !self.face.drawn.contains_key(&key) {
                let drawn = self.face.font.as_ref().expect("checked").rasterize(c, em);
                self.face.drawn.insert(key, drawn);
            }
            let (metrics, coverage) = &self.face.drawn[&key];
            // Every digit takes the room of the widest, and sits in the
            // middle of it: a number that changes does not move what follows.
            let room = if c.is_ascii_digit() {
                self.face.digit(em)
            } else {
                metrics.advance_width
            };
            let left = (pen + (room - metrics.advance_width) / 2.0).round() as i64
                + i64::from(metrics.xmin);
            let top = baseline - i64::from(metrics.ymin) - metrics.height as i64;
            for row in 0..metrics.height {
                let py = top + row as i64;
                if py < 0 || py >= self.height as i64 {
                    continue;
                }
                for column in 0..metrics.width {
                    let px = left + column as i64;
                    let alpha = u32::from(coverage[row * metrics.width + column]);
                    if alpha == 0 || px < 0 || px >= self.width as i64 {
                        continue;
                    }
                    let pixel = &mut self.pixels[py as usize * self.width + px as usize];
                    *pixel = mix(*pixel, colour, alpha);
                }
            }
            pen += room;
        }
        pen.ceil() as usize
    }
}

/// `1.5 GiB` and the like.
fn bytes_text(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// `1,234,567`
fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// What the window says of its own figures, so that none is taken for
/// another: two measures of what is written, what counts as live, and what
/// the hot share is a share of (the reads of objects that the read cache
/// may move, those of at most 4 KiB, as estimated from the reads it
/// samples).
const NOTES: [&str; 2] = [
    "Allocated: the advance of the allocation positions, by all sessions. Synced: the bytes that syncs closed.",
    "Live: size less freed, the unwritten tail of an active segment counted as live. Hot share and lift: of the reads of objects of at most 4 KiB, estimated from the sampled ones.",
];

/// What goes through the store, a second: the rates of the engine's totals.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Flow {
    /// Operations of the public interface.
    pub operations: f32,
    /// Bytes synced (`bytes_written`): what the syncs of commits closed.
    pub synced: f32,
    /// Bytes of keys and values handed to the users, and given by them.
    pub user_read: f32,
    pub user_write: f32,
    /// The advance of the segments' allocation positions, by all sessions;
    /// the background sessions' part of it (the compactor's copies and the
    /// read cache's promotions); and what syncs left unused of it.
    pub allocated: f32,
    pub background: f32,
    pub padding: f32,
    /// Bytes the read cache moved, and those of them that it moved into a
    /// segment that is pinned.
    pub promoted: f32,
    pub promoted_pinned: f32,
    /// Reads that won the read cache's draw, and the reads of objects in
    /// pinned segments and in the others that they stand for.
    pub samples: f32,
    pub hot: f32,
    pub cold: f32,
}

/// How far each total moved from `before` to `now`. A total that went back
/// (another store behind the reader) moved nothing.
fn moved(before: &[u64; FLOWS], now: &[u64; FLOWS]) -> [u64; FLOWS] {
    let mut moved = [0; FLOWS];
    for (moved, (before, now)) in moved.iter_mut().zip(before.iter().zip(now)) {
        *moved = now.saturating_sub(*before);
    }
    moved
}

/// The engine's totals behind a [`Flow`], in its order.
const FLOWS: usize = 12;

fn totals(health: &StoreHealth) -> [u64; FLOWS] {
    [
        health.operations.iter().sum(),
        health.bytes_written,
        health.io.user_read_bytes,
        health.io.user_write_bytes,
        health.io.allocated_bytes,
        health.io.background_allocated_bytes,
        health.sync_padding_bytes,
        health.read_cache.promoted_bytes,
        health
            .read_cache
            .promoted_bytes
            .saturating_sub(health.read_cache.promoted_to_cold_bytes),
        health.io.read_samples,
        health.io.hot_reads,
        health.io.cold_reads,
    ]
}

impl Flow {
    fn of(v: [f32; FLOWS]) -> Flow {
        Flow {
            operations: v[0],
            synced: v[1],
            user_read: v[2],
            user_write: v[3],
            allocated: v[4],
            background: v[5],
            padding: v[6],
            promoted: v[7],
            promoted_pinned: v[8],
            samples: v[9],
            hot: v[10],
            cold: v[11],
        }
    }

    /// The rates of what `moved` in `seconds`.
    fn per_second(moved: &[u64; FLOWS], seconds: f32) -> Flow {
        let mut rates = [0.0; FLOWS];
        for (rate, moved) in rates.iter_mut().zip(moved) {
            *rate = *moved as f32 / seconds;
        }
        Flow::of(rates)
    }

    /// Bytes written into the segments for each byte the users gave: the
    /// advance of the allocation positions, less what syncs left unused of
    /// it. `None` where the users wrote nothing in the time these rates are
    /// of.
    pub fn write_amplification(&self) -> Option<f32> {
        (self.user_write > 0.0).then(|| (self.allocated - self.padding).max(0.0) / self.user_write)
    }

    /// The part of the reads of objects that found theirs in a pinned
    /// segment, of 1, as the reads the read cache samples have it (it
    /// samples reads of objects of at most 4 KiB, those it may move).
    /// `None` without samples in the time these rates are of (the read cache
    /// is off, or nothing is read).
    pub fn hot_share(&self) -> Option<f32> {
        let reads = self.hot + self.cold;
        (reads > 0.0).then(|| self.hot / reads)
    }
}

/// Bytes of live data in the segments, and of them in pinned segments:
/// a segment's size less what is freed in it, for every segment that holds
/// data. (The header has no more: the unwritten tail of a segment that is
/// being written counts as live.)
pub fn live_bytes(segments: &[SegmentHealth]) -> (u64, u64) {
    let (mut live, mut pinned) = (0, 0);
    for segment in segments {
        if segment.flags & (FREE | PENDING | QUEUED) != 0 {
            continue;
        }
        let bytes = SEGMENT_BYTES.saturating_sub(u64::from(segment.freed));
        live += bytes;
        if segment.flags & PINNED != 0 {
            pinned += bytes;
        }
    }
    (live, pinned)
}

/// The hot share of the reads over the pinned share of the live bytes: how
/// many times more of the reads the pinned segments take than they would if
/// reads fell on live bytes evenly. A rough figure, as its two halves are
/// not of the same things: the reads are of objects of at most 4 KiB, one
/// a read whatever the object's size, and the live bytes are all of them,
/// larger objects and the unwritten tails of active segments too.
pub fn lift(hot_share: Option<f32>, live: u64, pinned: u64) -> Option<f32> {
    let share = hot_share?;
    (live > 0 && pinned > 0).then(|| share / (pinned as f32 / live as f32))
}

/// What the window says, as of when it was last put up.
#[derive(Clone, Copy)]
struct Said {
    health: StoreHealth,
    /// The rates over the last second, and over the last ten.
    now: Flow,
    slow: Flow,
    /// [`live_bytes`].
    live: u64,
    pinned: u64,
}

/// A number the window says: its label, its value, and the widest value it
/// can have (the room it is given, so that nothing after it moves).
type Figure = (&'static str, String, &'static str);

/// A ratio, with room for four digits before the point: ten seconds in which
/// a user wrote one byte have one of any size.
fn ratio_text(value: Option<f32>) -> String {
    match value {
        Some(value) if value < 9999.95 => format!("{value:.1}"),
        Some(_) => ">9999".to_string(),
        None => "-".to_string(),
    }
}

/// How long writing at `rate` bytes a second takes to write `bytes`: the
/// promotions into pinned segments, as much as is live in the pinned ones;
/// and all that is allocated, as many segments as are pinned (while there
/// is a pinned cache every session allocates into pinned segments, so that
/// is how long the pinned set takes to turn over).
fn rewritten_text(bytes: u64, rate: f32) -> String {
    if rate > 0.0 && bytes > 0 {
        match bytes as f32 / rate / 60.0 {
            minutes if minutes < 99999.95 => format!("{minutes:.1} min"),
            _ => ">99999 min".to_string(),
        }
    } else {
        "-".to_string()
    }
}

/// The three rows of numbers the window says. `read_counted`: whether the
/// engine counts the bytes users read (`USER_READ_BYTES_COUNTED`); where it
/// does not, its 0 is not a rate.
fn figures(shown: &Said, read_counted: bool) -> [Vec<Figure>; 3] {
    let Said {
        health: said,
        now: flow,
        slow,
        live,
        pinned: pinned_live,
    } = *shown;
    // The store:
    let fields = [
        (
            "Store",
            format!(
                "{} of {}",
                bytes_text(said.store_bytes),
                bytes_text(said.limit_bytes)
            ),
            "0000.0 MiB of 0000.0 MiB",
        ),
        (
            "Reclaimable",
            bytes_text(said.reclaimable_bytes),
            "0000.0 MiB",
        ),
        ("Segments", said.segment_count.to_string(), "000000"),
        (
            "Compactor",
            format!(
                "{}{}",
                if said.compactor_running {
                    "running"
                } else {
                    "idle"
                },
                if said.cannot_grow {
                    ", cannot grow"
                } else {
                    ""
                }
            ),
            "running, cannot grow",
        ),
        (
            "Sessions",
            format!(
                "{} read, {} write, {} background",
                said.read_sessions, said.write_sessions, said.background_sessions
            ),
            "00 read, 00 write, 00 background",
        ),
    ];

    // What goes through, a second: the bytes users read and gave, the
    // bytes the sessions allocated in the segments and the read cache
    // moved, and what that makes of a byte a user wrote (over the last
    // ten seconds, as are the parts of what is allocated that the
    // background sessions allocated and that syncs left unused).
    let rate = |bytes: f32| format!("{}/s", bytes_text(bytes as u64));
    let of_100 = |part: f32, whole: f32| {
        if whole > 0.0 {
            format!("{:.0} %", (part / whole * 100.0).clamp(0.0, 100.0))
        } else {
            "-".to_string()
        }
    };
    let through = [
        (
            "Read by users",
            if read_counted {
                rate(flow.user_read)
            } else {
                "not counted".to_string()
            },
            "0000.0 MiB/s",
        ),
        ("Written by users", rate(flow.user_write), "0000.0 MiB/s"),
        ("Allocated", rate(flow.allocated), "0000.0 MiB/s"),
        ("Promoted", rate(flow.promoted), "0000.0 MiB/s"),
        (
            "Write amp",
            ratio_text(slow.write_amplification()),
            "0000.0",
        ),
        (
            "Background",
            of_100(slow.background, slow.allocated),
            "100 %",
        ),
        (
            "Sync padding",
            of_100(slow.padding, slow.allocated),
            "100 %",
        ),
    ];

    // Whether what is read is what is pinned: the part of the reads of
    // objects that found theirs in a pinned segment (an estimate from
    // the sampled ones), against the part of the live bytes that is
    // pinned. And how long the promotions into pinned segments take to
    // write as much as is pinned, at their rate of the last ten seconds;
    // and how long all that is allocated takes to fill as many segments
    // as are pinned, which is how long a segment stays pinned: while
    // there is a pinned cache every session allocates into pinned
    // segments, and the oldest gives way.
    let hot_share = slow.hot_share();
    let rewritten = rewritten_text(pinned_live, slow.promoted_pinned);
    let turnover = rewritten_text(
        u64::from(said.segments_pinned) * SEGMENT_BYTES,
        slow.allocated,
    );
    let cache = [
        (
            "Hot share",
            match hot_share {
                Some(share) => format!("{:.1} % of object reads", share * 100.0),
                None => "-".to_string(),
            },
            "100.0 % of object reads",
        ),
        (
            "Samples",
            format!("{} /s", thousands(flow.samples as u64)),
            "0,000,000 /s",
        ),
        (
            "Pinned",
            if live > 0 {
                format!(
                    "{:.1} % of live bytes",
                    pinned_live as f32 / live as f32 * 100.0
                )
            } else {
                "-".to_string()
            },
            "100.0 % of live bytes",
        ),
        (
            "Lift",
            ratio_text(lift(hot_share, live, pinned_live)),
            "0000.0",
        ),
        ("Promotions refill pinned in", rewritten, "00000.0 min"),
        ("Pinned turns over in", turnover, "00000.0 min"),
    ];
    [fields.into(), through.into(), cache.into()]
}

/// What the monitor knows and draws; no store behind it.
#[derive(Default)]
pub struct View {
    pub segments: Vec<SegmentHealth>,
    /// The light of a change, per segment: 255 when it changed, fading.
    pub light: Vec<u8>,
    /// Operations a second and bytes written a second, a value a frame.
    pub operations: VecDeque<f32>,
    pub written: VecDeque<f32>,
    /// How far the oldest read lock a session holds is behind the end of
    /// the recycle queue (the engine's `oldest_reader_lag`), a value a
    /// frame: emptied segments behind it cannot be reused, so a reader
    /// that stays (a long query, a pause) shows here as a plateau.
    pub lag: VecDeque<f32>,
    /// What the numbers on the window say. The graphs and the squares
    /// follow every frame; a number that did would be unreadable, so a rate
    /// is of the last second, a ratio of two rates of the last ten, and
    /// every number is put up anew twice a second. For that: the last steps,
    /// newest last, each with the seconds it took and what moved in it.
    steps: VecDeque<(f32, [u64; FLOWS])>,
    said: Option<Said>,
    /// The seconds of steps since the numbers were put up.
    unsaid: f32,
    /// What each segment is read, a second (the engine's estimate from the
    /// reads its cache samples), and the bytes freed in it, a second: both
    /// averaged over a few seconds.
    pub heat: Vec<f32>,
    pub freeing: Vec<f32>,
    /// The reads and the freed bytes of each segment at the frame before.
    heat_before: Vec<(f64, u32)>,
}

impl View {
    /// Takes the segments of a new frame: what differs from the frame
    /// before is lit, and the light of earlier changes fades.
    pub fn update(&mut self, now: &[SegmentHealth]) {
        self.light.resize(now.len(), 0);
        for (index, segment) in now.iter().enumerate() {
            let changed = match self.segments.get(index) {
                Some(before) => before.flags != segment.flags || before.freed != segment.freed,
                // A segment the file did not have: new, unless this is the
                // first frame (when everything would be).
                None => !self.segments.is_empty(),
            };
            self.light[index] = if changed {
                255
            } else {
                self.light[index].saturating_sub(FADE)
            };
        }
        self.segments.clear();
        self.segments.extend_from_slice(now);
    }

    /// Notes a frame's figures for the numbers the window says.
    pub fn say(&mut self, health: &StoreHealth) {
        self.lag.push_back(health.oldest_reader_lag as f32);
        while self.lag.len() > HISTORY {
            self.lag.pop_front();
        }
        if self.said.is_none() || self.unsaid >= SAY_EVERY {
            self.unsaid = 0.0;
            let (live, pinned) = live_bytes(&self.segments);
            self.said = Some(Said {
                health: *health,
                now: self.over(SMOOTH_SECONDS),
                slow: self.over(SLOW_SECONDS),
                live,
                pinned,
            });
        }
    }

    /// The rates over the newest steps that together took `seconds` (the
    /// oldest of them whole, so a little more; fewer where the view has not
    /// seen that long, and then over what it has seen). Sums over time, not
    /// averages of the steps' rates: a step counts by its length, and what
    /// has not moved in that time is 0, not a remainder of what once did.
    fn over(&self, seconds: f32) -> Flow {
        let (mut time, mut sum) = (0.0, [0u64; FLOWS]);
        for (step, moved) in self.steps.iter().rev() {
            if time >= seconds {
                break;
            }
            time += step;
            for (sum, moved) in sum.iter_mut().zip(moved) {
                *sum += moved;
            }
        }
        if time > 0.0 {
            Flow::per_second(&sum, time)
        } else {
            Flow::default()
        }
    }

    /// Takes a step: what `moved` (the totals' advance) in `seconds`.
    pub fn rate(&mut self, moved: &[u64; FLOWS], seconds: f32) {
        // (no rate over no time)
        if seconds.is_nan() || seconds <= 0.0 {
            return;
        }
        self.unsaid += seconds;
        self.steps.push_back((seconds, *moved));
        // Kept: the newest steps that cover the longest time asked of them.
        let mut held: f32 = self.steps.iter().map(|(step, _)| step).sum();
        while let Some((oldest, _)) = self.steps.front() {
            if self.steps.len() <= STEPS && held - oldest < SLOW_SECONDS {
                break;
            }
            held -= oldest;
            self.steps.pop_front();
        }
        let now = Flow::per_second(moved, seconds);
        for (history, value) in [
            (&mut self.operations, now.operations),
            (&mut self.written, now.synced),
        ] {
            history.push_back(value);
            while history.len() > HISTORY {
                history.pop_front();
            }
        }
    }

    /// Takes the reads of each segment as the engine has them now (totals;
    /// a segment without a value has none), `seconds` after the frame
    /// before: with the segments this view has (`update` comes first), what
    /// each is read and what is freed in each, a second.
    pub fn warm(&mut self, reads: &[f64], seconds: f32) {
        let count = self.segments.len();
        self.heat.resize(count, 0.0);
        self.freeing.resize(count, 0.0);
        let first = self.heat_before.is_empty();
        // (the first frame has nothing to compare with: no rate, not one
        // of everything since the store was opened)
        self.heat_before.resize(count, (0.0, 0));
        let part = (seconds / STRIP_SECONDS).clamp(0.0, 1.0);
        for index in 0..count {
            let now = (
                reads.get(index).copied().unwrap_or(0.0),
                self.segments[index].freed,
            );
            let before = std::mem::replace(&mut self.heat_before[index], now);
            if first || seconds <= 0.0 {
                continue;
            }
            // A total that went down is another use of the segment (it was
            // emptied and given out again): nothing was freed in this one.
            let read = (now.0 - before.0).max(0.0) as f32 / seconds;
            let freed = now.1.saturating_sub(before.1) as f32 / seconds;
            self.heat[index] += (read - self.heat[index]) * part;
            self.freeing[index] += (freed - self.freeing[index]) * part;
        }
    }

    /// The side of a segment's square, and how many go in a row, for
    /// `count` segments in `width` by `height`.
    pub fn grid(count: usize, width: usize, height: usize, largest: usize) -> (usize, usize) {
        let mut cell = largest.max(3);
        while cell > 3 {
            let columns = width / cell;
            if columns > 0 && count.div_ceil(columns) * cell <= height {
                break;
            }
            cell -= 1;
        }
        (cell, (width / cell).max(1))
    }

    fn graph(
        canvas: &mut Canvas,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        history: &VecDeque<f32>,
        colour: u32,
    ) {
        let step = (w / HISTORY).max(1);
        // The newest values that have room: all that are kept, but in a
        // box narrower than they are many.
        let shown = history.len().min(w / step);
        let newest = || history.iter().skip(history.len() - shown);
        let top = newest().copied().fold(1.0f32, f32::max);
        let first = x + w - shown * step;
        for (index, value) in newest().enumerate() {
            let bar = ((value / top) * h as f32) as usize;
            canvas.fill(
                first + index * step,
                y + h - bar.min(h),
                step,
                bar.min(h),
                colour,
            );
        }
    }

    /// A strip of the segments in the file's order, each as bright as its
    /// `rate` is against the largest of them (by the square root, so that
    /// a tenth of the most is still seen); a pinned segment has a bright
    /// line above it. Where there are more segments than pixels, a pixel is
    /// the most of its segments.
    #[allow(clippy::too_many_arguments)]
    fn strip(
        canvas: &mut Canvas,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        rates: &[f32],
        segments: &[SegmentHealth],
        colour: u32,
    ) {
        canvas.fill(x, y, w, h, STRIP_COLOUR);
        let count = segments.len();
        if count == 0 || w == 0 {
            return;
        }
        let most = rates.iter().copied().fold(0.0f32, f32::max);
        let cell = (w / count).clamp(1, 4 * h.max(1));
        let line = (h / 5).max(1);
        let columns = if cell > 1 { count } else { w.min(count) };
        for column in 0..columns {
            // The segments this column stands for.
            let (from, to) = if cell > 1 {
                (column, column + 1)
            } else {
                (column * count / columns, (column + 1) * count / columns)
            };
            let mut rate = 0.0f32;
            let mut pinned = false;
            for index in from..to.max(from + 1).min(count) {
                rate = rate.max(rates.get(index).copied().unwrap_or(0.0));
                pinned |= segments[index].flags & PINNED != 0;
            }
            let gap = usize::from(cell >= 4);
            let left = x + column * cell;
            if most > 0.0 && rate > 0.0 {
                let bright = ((rate / most).sqrt() * 255.0) as u32;
                canvas.fill(left, y, cell - gap, h, mix(STRIP_COLOUR, colour, bright));
            }
            if pinned {
                canvas.fill(left, y, cell - gap, line, PINNED_COLOUR);
            }
        }
    }

    /// Draws the whole window. `scale`: how many pixels of the picture
    /// one point of the screen is (2 on a dense display).
    pub fn draw(&self, health: &StoreHealth, canvas: &mut Canvas, scale: usize) {
        let (width, height) = (canvas.width, canvas.height);
        canvas.fill(0, 0, width, height, BACKGROUND);
        let k = scale.clamp(1, 4);
        let margin = 14 * k;
        if width < 4 * margin || height < 200 * k {
            return;
        }
        let inner = width - 2 * margin;
        let mut y = margin;
        // The tallest capitals, from `most` points down to 7, at which
        // `text` fits `room`.
        fn fit(face: &Typeface, text: &str, room: usize, most: usize, k: usize) -> usize {
            (7..=most)
                .rev()
                .map(|points| points * k)
                .find(|height| face.width(text, *height) <= room)
                .unwrap_or(7 * k)
        }

        // What the store is made of, by bytes: data that is live, bytes
        // freed inside segments that still hold data, segments being
        // written, segments the compactor emptied, and free ones.
        let total = u64::from(health.segment_count).max(1) * SEGMENT_BYTES;
        let held = u64::from(health.segments_read_only) * SEGMENT_BYTES;
        let parts = [
            (held.saturating_sub(health.reclaimable_bytes), LIVE_COLOUR),
            (health.reclaimable_bytes.min(held), FREED_COLOUR),
            (
                u64::from(health.segments_active) * SEGMENT_BYTES,
                ACTIVE_COLOUR,
            ),
            (
                u64::from(health.segments_pending) * SEGMENT_BYTES,
                PENDING_COLOUR,
            ),
            (
                u64::from(health.segments_queued) * SEGMENT_BYTES,
                QUEUED_COLOUR,
            ),
        ];
        let bar = 16 * k;
        canvas.fill(margin, y, inner, bar, FREE_COLOUR);
        let mut x = margin;
        for (bytes, colour) in parts {
            let w = (bytes as u128 * inner as u128 / total as u128) as usize;
            canvas.fill(x, y, w.min(margin + inner - x), bar, colour);
            x += w;
        }
        y += bar + 8 * k;
        // The numbers: what was last put up (`say`), not this frame's. Each
        // has a place that does not depend on its value: a label, then room
        // for the widest value it can have.
        let shown = self.said.unwrap_or(Said {
            health: *health,
            now: Flow::default(),
            slow: Flow::default(),
            live: 0,
            pinned: 0,
        });
        let (said, flow) = (shown.health, shown.now);
        let rows = figures(&shown, USER_READ_BYTES_COUNTED);
        // One size of letters for the three rows: the largest at which the
        // longest of them fits.
        let tall = rows
            .iter()
            .map(|fields| {
                let whole: String = fields
                    .iter()
                    .map(|(label, _, widest)| format!("{label} {widest}MM"))
                    .collect();
                fit(canvas.face, &whole, inner, 13, k)
            })
            .min()
            .unwrap_or(7 * k);
        for fields in &rows {
            let mut x = margin;
            for (label, value, widest) in fields {
                let after = canvas.text(x, y, tall, DIM, label) + tall / 2;
                canvas.text(after, y, tall, TEXT, value);
                x = after + canvas.face.width(widest, tall) + tall;
            }
            y += tall + 9 * k;
        }

        // Which figure is which, in small letters.
        let small = NOTES
            .iter()
            .map(|note| fit(canvas.face, note, inner, 9, k))
            .min()
            .unwrap_or(7 * k);
        for note in NOTES {
            canvas.text(margin, y, small, DIM, note);
            y += small + 5 * k;
        }
        y += 9 * k;

        // What the sessions do: operations and bytes synced, a second.
        // And what holds memory back: how far the oldest reader is behind.
        let third = (inner - 2 * margin) / 3;
        let graph = (height / 7).clamp(44 * k, 160 * k);
        let mut below = y;
        let graphs = [
            (
                &self.operations,
                RATE_COLOUR,
                "Operations / s",
                thousands(flow.operations as u64),
                "00,000,000",
            ),
            (
                &self.written,
                WRITE_COLOUR,
                "Synced / s",
                bytes_text(flow.synced as u64),
                "0000.0 MiB",
            ),
            (
                &self.lag,
                PENDING_COLOUR,
                "Oldest reader behind",
                format!(
                    "{} of {} emptied",
                    said.oldest_reader_lag, said.recycled_queue_depth
                ),
                "0000 of 0000 emptied",
            ),
        ];
        // One size for the three: the largest at which the longest fits.
        let tall = graphs
            .iter()
            .map(|(_, _, name, _, widest)| {
                fit(canvas.face, &format!("{name} {widest}"), third, 12, k)
            })
            .min()
            .unwrap_or(7 * k);
        for (index, (history, colour, name, value, _)) in graphs.into_iter().enumerate() {
            let x = margin + index * (third + margin);
            let after = canvas.text(x, y, tall, DIM, name) + tall / 2;
            canvas.text(after, y, tall, TEXT, &value);
            let top = y + tall + 8 * k;
            canvas.fill(x, top, third, graph, 0x1c1f25);
            Self::graph(canvas, x, top, third, graph, history, colour);
            below = top + graph + 12 * k;
        }
        y = below;

        // What the colours are.
        let legend = [
            (ACTIVE_COLOUR, "Active", said.segments_active),
            (LIVE_COLOUR, "Read-only", said.segments_read_only),
            (FREED_COLOUR, "Compactable", said.segments_compactable),
            (PENDING_COLOUR, "Pending", said.segments_pending),
            (QUEUED_COLOUR, "Queued", said.segments_queued),
            (FREE_COLOUR, "Free", said.segments_free),
            (PINNED_COLOUR, "Pinned", said.segments_pinned),
        ];
        let all: String = legend
            .iter()
            .map(|(_, name, _)| format!("MM{name} 00000MM"))
            .collect();
        let tall = fit(canvas.face, &all, inner, 11, k);
        let mut x = margin;
        for (colour, name, count) in legend {
            canvas.fill(x, y, tall, tall, colour);
            if colour == PINNED_COLOUR {
                // Pinned is a frame around a segment of any state.
                let edge = (tall / 5).max(1);
                canvas.fill(
                    x + edge,
                    y + edge,
                    tall - 2 * edge,
                    tall - 2 * edge,
                    BACKGROUND,
                );
            }
            let after = canvas.text(x + tall + tall / 2, y, tall, DIM, name) + tall / 2;
            canvas.text(after, y, tall, TEXT, &count.to_string());
            x = after + canvas.face.width("00000", tall) + tall;
        }
        y += tall + 14 * k;

        // The segments in the file's order, twice: by how much each is read
        // (an estimate, from the reads the cache samples) and by how much
        // is freed in each. Where reads and pins meet, the cache has parted
        // what is read from the rest; a bright cell without a pin is read
        // and was not promoted, a pin over a dark one is RAM held for
        // nothing.
        let strips = [
            (
                &self.heat,
                READS_COLOUR,
                "Reads / s by segment, most",
                false,
            ),
            (
                &self.freeing,
                FREEING_COLOUR,
                "Freed / s by segment, most",
                true,
            ),
        ];
        let tall = fit(
            canvas.face,
            "Freed / s by segment, most 0000.0 MiB",
            inner / 3,
            10,
            k,
        );
        for (rates, colour, name, bytes) in strips {
            let most = rates.iter().copied().fold(0.0f32, f32::max);
            let after = canvas.text(margin, y, tall, DIM, name) + tall / 2;
            let value = if bytes {
                bytes_text(most as u64)
            } else {
                thousands(most as u64)
            };
            canvas.text(after, y, tall, TEXT, &value);
            let from = margin + inner / 3;
            Self::strip(
                canvas,
                from,
                y,
                inner - inner / 3,
                tall.max(10 * k),
                rates,
                &self.segments,
                colour,
            );
            y += tall.max(10 * k) + 5 * k;
        }
        y += 8 * k;

        // The segments, in the file's order, as large as the window lets
        // them be. A square large enough shows how much of its segment is
        // freed (from the top) and which segment it is.
        let room = height.saturating_sub(y + margin);
        let (cell, columns) = Self::grid(self.segments.len(), inner, room, 160 * k);
        let side = if cell >= 4 {
            cell - cell.div_ceil(12)
        } else {
            cell
        };
        for (index, segment) in self.segments.iter().enumerate() {
            // Lit, not whited out: a segment that changes every frame (one
            // being written) keeps the colour of its state.
            let light = u32::from(self.light.get(index).copied().unwrap_or(0)) * 150 / 255;
            let (x, top) = (
                margin + (index % columns) * cell,
                y + (index / columns) * cell,
            );
            let pinned = segment.flags & PINNED != 0;
            if cell < 14 * k {
                canvas.fill(x, top, side, side, mix(colour_of(segment), 0xffffff, light));
                // Too small for a frame: a pinned segment has a bright corner.
                if pinned {
                    canvas.fill(x, top, side.div_ceil(2), side.div_ceil(2), PINNED_COLOUR);
                }
                continue;
            }
            let holds_data = segment.flags & FREE == 0;
            let base = if segment.flags & (ACTIVE | PENDING | QUEUED | FREE) == 0
                && segment.flags & READ_ONLY != 0
            {
                LIVE_COLOUR
            } else {
                colour_of(segment)
            };
            canvas.fill(x, top, side, side, mix(base, 0xffffff, light));
            if holds_data {
                let freed = (u64::from(segment.freed).min(SEGMENT_BYTES) * side as u64
                    / SEGMENT_BYTES) as usize;
                canvas.fill(x, top, side, freed, mix(FREED_COLOUR, 0xffffff, light));
            }
            if pinned {
                let edge = (cell / 16).max(2 * k);
                canvas.fill(x, top, side, edge, PINNED_COLOUR);
                canvas.fill(x, top + side - edge, side, edge, PINNED_COLOUR);
                canvas.fill(x, top, edge, side, PINNED_COLOUR);
                canvas.fill(x + side - edge, top, edge, side, PINNED_COLOUR);
            }
            if cell >= 36 * k {
                let tall = (cell / 7).clamp(7 * k, 14 * k);
                canvas.text(
                    x + tall / 2,
                    top + tall / 2,
                    tall,
                    BACKGROUND,
                    &index.to_string(),
                );
            }
        }
    }
}

/// The view with its store: a frame is one passive read.
pub struct Monitor {
    reader: HealthReader,
    pub view: View,
    buffer: Vec<SegmentHealth>,
    reads: Vec<f64>,
    last: Option<(Instant, [u64; FLOWS])>,
    /// When the segments' reads were last read.
    warmed: Option<Instant>,
}

impl Monitor {
    pub fn new(reader: HealthReader) -> Monitor {
        Monitor {
            reader,
            view: View::default(),
            buffer: Vec::new(),
            reads: Vec::new(),
            last: None,
            warmed: None,
        }
    }

    /// Reads the store for one frame. `None`: the store is gone.
    pub fn step(&mut self, now: Instant) -> Option<StoreHealth> {
        let health = self.reader.sample()?;
        self.buffer
            .resize(health.segment_count as usize, SegmentHealth::default());
        let read = self.reader.segments(&mut self.buffer)?;
        self.buffer.truncate(read);
        self.view.update(&self.buffer);
        let totals = totals(&health);
        if let Some((at, before)) = self.last {
            let seconds = now.duration_since(at).as_secs_f32();
            // A rate over less than a frame says nothing.
            if seconds >= 0.004 {
                self.view.rate(&moved(&before, &totals), seconds);
                self.last = Some((now, totals));
            }
        } else {
            self.last = Some((now, totals));
        }
        let since = self.warmed.map(|at| now.duration_since(at).as_secs_f32());
        if since.is_none_or(|seconds| seconds >= STRIP_EVERY) {
            self.reads.clear();
            self.reads.resize(read, 0.0);
            self.reader.segment_reads(&mut self.reads);
            self.view.warm(&self.reads, since.unwrap_or(0.0));
            self.warmed = Some(now);
        }
        self.view.say(&health);
        Some(health)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(flags: u32, freed: u32) -> SegmentHealth {
        SegmentHealth {
            vage: 0,
            freed,
            flags,
        }
    }

    #[test]
    fn a_segments_colour_is_its_state() {
        assert_eq!(colour_of(&segment(FREE, 0)), FREE_COLOUR);
        assert_eq!(colour_of(&segment(ACTIVE, 0)), ACTIVE_COLOUR);
        // Emptied by the compactor: pending, though the word keeps read-only.
        assert_eq!(colour_of(&segment(READ_ONLY | PENDING, 0)), PENDING_COLOUR);
        assert_eq!(colour_of(&segment(QUEUED, 0)), QUEUED_COLOUR);
        assert_eq!(colour_of(&segment(READ_ONLY, 0)), LIVE_COLOUR);
        assert_eq!(
            colour_of(&segment(READ_ONLY, SEGMENT_BYTES as u32)),
            FREED_COLOUR
        );
        let half = colour_of(&segment(READ_ONLY, (SEGMENT_BYTES / 2) as u32));
        assert!(half != LIVE_COLOUR && half != FREED_COLOUR);
    }

    #[test]
    fn what_changed_is_lit_and_the_light_fades() {
        let mut view = View::default();
        view.update(&[segment(ACTIVE, 0), segment(FREE, 0)]);
        assert_eq!(view.light, [0, 0], "the first frame lights nothing");
        view.update(&[segment(READ_ONLY, 0), segment(FREE, 0), segment(ACTIVE, 0)]);
        assert_eq!(
            view.light,
            [255, 0, 255],
            "a change of state, and a new segment"
        );
        view.update(&[
            segment(READ_ONLY, 100),
            segment(FREE, 0),
            segment(ACTIVE, 0),
        ]);
        assert_eq!(
            view.light,
            [255, 0, 255 - FADE],
            "bytes freed are a change too"
        );
        for _ in 0..30 {
            view.update(&[
                segment(READ_ONLY, 100),
                segment(FREE, 0),
                segment(ACTIVE, 0),
            ]);
        }
        assert_eq!(view.light, [0, 0, 0]);
    }

    #[test]
    fn every_segment_has_a_place() {
        for (count, width, height) in [
            (1, 800, 400),
            (38, 800, 400),
            (2000, 800, 400),
            (32768, 1200, 700),
            (0, 800, 400),
        ] {
            let (cell, columns) = View::grid(count, width, height, 160);
            assert!(cell >= 3 && columns >= 1);
            if cell > 3 {
                assert!(
                    count.div_ceil(columns) * cell <= height,
                    "{count} segments in {width}x{height}"
                );
            }
        }
        assert_eq!(
            View::grid(38, 800, 400, 22).0,
            22,
            "few segments: large squares"
        );
        assert_eq!(
            View::grid(9, 1000, 400, 160).0,
            160,
            "nine: as large as a square may be"
        );
        assert_eq!(
            View::grid(9, 500, 400, 160).0,
            133,
            "nine in a narrower window: three rows of three"
        );
    }

    #[test]
    fn a_frame_is_drawn_within_its_picture() {
        // A view that has seen nothing, of a store without a segment.
        let (width, height) = (900usize, 600usize);
        let mut pixels = vec![0xdeadbeef_u32; width * height];
        View::default().draw(
            &StoreHealth::default(),
            &mut Canvas {
                pixels: &mut pixels,
                width,
                height,
                face: &mut Typeface::plain(),
            },
            1,
        );
        assert!(pixels.iter().all(|p| *p != 0xdeadbeef));
        let mut view = View::default();
        let segments: Vec<SegmentHealth> = (0..500)
            .map(|i| {
                segment(
                    [FREE, ACTIVE, READ_ONLY | PINNED, READ_ONLY | PENDING][i % 4],
                    (i * 60000) as u32,
                )
            })
            .collect();
        view.update(&segments);
        view.update(&segments[..499]);
        let reads: Vec<f64> = (0..500).map(|i| (i % 7 * 100) as f64).collect();
        view.warm(&[], 0.5);
        view.warm(&reads, 0.5);
        for i in 0..400 {
            view.rate(
                &[
                    i,
                    i * 1000,
                    3000,
                    1000,
                    5000,
                    2000,
                    500,
                    800,
                    600,
                    40,
                    300,
                    100,
                ],
                1.0 / 64.0,
            );
        }
        assert_eq!(view.operations.len(), HISTORY);
        view.say(&StoreHealth::default());
        let health = StoreHealth {
            store_bytes: 500 * SEGMENT_BYTES,
            limit_bytes: 2000 * SEGMENT_BYTES,
            reclaimable_bytes: 100 * SEGMENT_BYTES,
            segment_count: 500,
            ..Default::default()
        };
        for (width, height) in [(900usize, 600usize), (320, 240), (40, 40), (1, 1)] {
            let mut pixels = vec![0xdeadbeef_u32; width * height];
            view.draw(
                &health,
                &mut Canvas {
                    pixels: &mut pixels,
                    width,
                    height,
                    face: &mut Typeface::plain(),
                },
                1,
            );
            view.draw(
                &health,
                &mut Canvas {
                    pixels: &mut pixels,
                    width,
                    height,
                    face: &mut Typeface::system(),
                },
                1,
            );
            assert!(
                pixels.iter().all(|p| *p != 0xdeadbeef),
                "every pixel of {width}x{height} is drawn"
            );
        }
        // The segments' colours are in the picture.
        let (width, height) = (900usize, 600usize);
        let mut pixels = vec![0u32; width * height];
        view.draw(
            &health,
            &mut Canvas {
                pixels: &mut pixels,
                width,
                height,
                face: &mut Typeface::plain(),
            },
            2,
        );
        for colour in [
            FREE_COLOUR,
            ACTIVE_COLOUR,
            PENDING_COLOUR,
            LIVE_COLOUR,
            PINNED_COLOUR,
            // The segment that is read the most, in the strip.
            READS_COLOUR,
        ] {
            assert!(pixels.contains(&colour), "{colour:06x}");
        }
    }

    #[test]
    fn a_graph_stays_in_its_box() {
        // As many values as are kept, rising: the newest is the tallest.
        let history: VecDeque<f32> = (0..HISTORY).map(|i| 1.0 + i as f32).collect();
        let (width, height) = (800usize, 50usize);
        let (y, h) = (5usize, 40usize);
        // A box narrower than the values are many (a third of the window
        // as it opens is), one as wide, wider ones.
        for (x, w) in [
            (20usize, 100usize),
            (20, 314),
            (20, 360),
            (5, 390),
            (3, 790),
        ] {
            let mut pixels = vec![0u32; width * height];
            View::graph(
                &mut Canvas {
                    pixels: &mut pixels,
                    width,
                    height,
                    face: &mut Typeface::plain(),
                },
                x,
                y,
                w,
                h,
                &history,
                0xffffff,
            );
            for (at, pixel) in pixels.iter().enumerate() {
                let (column, row) = (at % width, at / width);
                assert!(
                    *pixel == 0 || (x..x + w).contains(&column) && (y..y + h).contains(&row),
                    "{column}, {row} is outside the box at {x} of {w}"
                );
            }
            assert_eq!(
                pixels[y * width + x + w - 1],
                0xffffff,
                "the newest value is at the box's right edge, {x} of {w}"
            );
        }
    }

    #[test]
    fn rates_are_what_the_totals_moved_by_in_a_second() {
        let mut health = StoreHealth::default();
        let before = totals(&health);
        health.operations[0] = 30;
        health.operations[1] = 20;
        health.bytes_written = 4096;
        health.sync_padding_bytes = 1000;
        health.read_cache.promoted_bytes = 600;
        health.read_cache.promoted_to_cold_bytes = 150;
        health.io.user_read_bytes = 8000;
        health.io.user_write_bytes = 2000;
        health.io.allocated_bytes = 11_000;
        health.io.background_allocated_bytes = 5000;
        health.io.read_samples = 10;
        health.io.hot_reads = 60;
        health.io.cold_reads = 20;
        let flow = Flow::per_second(&moved(&before, &totals(&health)), 0.5);
        assert_eq!(
            flow,
            Flow {
                operations: 100.0,
                synced: 8192.0,
                user_read: 16_000.0,
                user_write: 4000.0,
                allocated: 22_000.0,
                background: 10_000.0,
                padding: 2000.0,
                promoted: 1200.0,
                // (what went into segments that are not pinned is not of it)
                promoted_pinned: 900.0,
                samples: 20.0,
                hot: 120.0,
                cold: 40.0,
            }
        );
        // (11,000 allocated - 1000 left unused) for 2000 that users wrote.
        assert_eq!(flow.write_amplification(), Some(5.0));
        assert_eq!(flow.hot_share(), Some(0.75));
        // A total that went back (another store behind the reader) is no
        // rate, and without writes or samples there is no ratio to state.
        let none = Flow::per_second(&moved(&totals(&health), &before), 0.5);
        assert_eq!(none, Flow::default());
        assert_eq!(none.write_amplification(), None);
        assert_eq!(none.hot_share(), None);
    }

    #[test]
    fn live_is_size_less_freed_and_lift_is_the_hot_share_over_the_pinned_share() {
        let quarter = (SEGMENT_BYTES / 4) as u32;
        let segments = [
            segment(READ_ONLY | PINNED, quarter),
            segment(READ_ONLY, 0),
            segment(READ_ONLY, 2 * quarter),
            // Being written: all of it counts, its unwritten tail too.
            segment(ACTIVE, 0),
            // Hold nothing that is live.
            segment(FREE, 0),
            segment(READ_ONLY | PENDING, 3 * quarter),
            segment(QUEUED, 0),
        ];
        let (live, pinned) = live_bytes(&segments);
        assert_eq!(live, 13 * SEGMENT_BYTES / 4);
        assert_eq!(pinned, 3 * SEGMENT_BYTES / 4);
        // 3/13 of the live bytes are pinned and take 60 % of the reads.
        let lifted = lift(Some(0.6), live, pinned).unwrap();
        assert!((lifted - 2.6).abs() < 1e-4, "{lifted}");
        // Pinned by chance: as many of the reads as of the bytes.
        let chance = lift(Some(3.0 / 13.0), live, pinned).unwrap();
        assert!((chance - 1.0).abs() < 1e-4, "{chance}");
        assert_eq!(lift(None, live, pinned), None, "no samples");
        assert_eq!(lift(Some(0.0), live, 0), None, "nothing pinned");
        assert_eq!(live_bytes(&[]), (0, 0));
    }

    #[test]
    fn a_segments_heat_is_the_rate_of_its_reads_not_their_total() {
        let mut view = View::default();
        view.update(&[segment(READ_ONLY, 0), segment(READ_ONLY, 1000)]);
        // The first frame: totals since the store was opened are no rate.
        view.warm(&[5000.0, 70.0], 1.0);
        assert_eq!(view.heat, [0.0, 0.0]);
        assert_eq!(view.freeing, [0.0, 0.0]);
        // Then, for as long as the average looks back, 300 reads a second
        // of the second segment and 2000 bytes a second freed in the first.
        let mut freed = 0;
        for frame in 1..=40 {
            freed += 1000;
            view.update(&[segment(READ_ONLY, freed), segment(READ_ONLY, 1000)]);
            view.warm(&[5000.0, 70.0 + 150.0 * frame as f64], 0.5);
        }
        assert_eq!(view.heat[0], 0.0, "read long ago, not now");
        assert!((view.heat[1] - 300.0).abs() < 1.0, "{}", view.heat[1]);
        assert!(
            (view.freeing[0] - 2000.0).abs() < 5.0,
            "{}",
            view.freeing[0]
        );
        assert_eq!(view.freeing[1], 0.0);
        // Emptied and given out again: its count starts over, which is not
        // a rate below nothing; and a segment more has a place.
        view.update(&[
            segment(ACTIVE, 0),
            segment(READ_ONLY, 1000),
            segment(ACTIVE, 0),
        ]);
        view.warm(&[0.0, 6070.0], 0.5);
        assert!(view.heat[0] == 0.0 && view.freeing[0] < 2000.0 && view.freeing[0] >= 0.0);
        assert_eq!((view.heat.len(), view.freeing.len()), (3, 3));
        assert_eq!((view.heat[2], view.freeing[2]), (0.0, 0.0));
    }

    /// What moved in a step, for the tests: the totals' order.
    fn step(
        operations: u64,
        user_write: u64,
        allocated: u64,
        background: u64,
        padding: u64,
    ) -> [u64; FLOWS] {
        let mut moved = [0; FLOWS];
        moved[0] = operations;
        moved[3] = user_write;
        moved[4] = allocated;
        moved[5] = background;
        moved[6] = padding;
        moved
    }

    // (a 64th of a second: sums of them are exact)
    const FRAME: f32 = 1.0 / 64.0;

    #[test]
    fn the_numbers_are_of_the_last_seconds_and_put_up_twice_a_second() {
        let mut view = View::default();
        let health = |segments: u32| StoreHealth {
            segment_count: segments,
            ..Default::default()
        };
        let busy = step(100, 10, 30, 0, 0);
        view.rate(&busy, FRAME);
        view.say(&health(1));
        let first = view.said.unwrap();
        assert_eq!(first.health.segment_count, 1);
        // The rate itself from the first step on, not one that creeps up to
        // it: over what the view has seen, while that is less than asked.
        assert_eq!(first.now.operations, 6400.0);
        assert_eq!(first.slow.operations, 6400.0);
        assert_eq!(first.slow.write_amplification(), Some(3.0));
        for frame in 1..32 {
            view.rate(&busy, FRAME);
            view.say(&health(frame + 1));
            assert_eq!(
                view.said.unwrap().health.segment_count,
                1,
                "not put up anew before half a second went by"
            );
        }
        view.rate(&busy, FRAME);
        view.say(&health(99));
        assert_eq!(view.said.unwrap().health.segment_count, 99);
        // Whatever the length of a frame: one of half a second is put up.
        view.rate(&busy, 0.5);
        view.say(&health(7));
        assert_eq!(view.said.unwrap().health.segment_count, 7);
        // A step counts by its length: a short busy one and a long quiet one
        // are what moved in both over the time of both, not the mean of two
        // rates (which would be 200).
        let mut view = View::default();
        view.rate(&busy, 0.25);
        view.rate(&[0; FLOWS], 0.75);
        assert_eq!(view.over(SMOOTH_SECONDS).operations, 100.0);
        // The rate of a second is of the newest steps that make a second.
        view.rate(&step(50, 0, 0, 0, 0), 0.5);
        view.rate(&step(150, 0, 0, 0, 0), 0.5);
        assert_eq!(view.over(SMOOTH_SECONDS).operations, 200.0);
        assert_eq!(view.over(SLOW_SECONDS).operations, 150.0, "300 in 2 s");
        // No time, no rate.
        view.rate(&busy, 0.0);
        view.rate(&busy, f32::NAN);
        view.rate(&busy, -1.0);
        assert_eq!(view.steps.len(), 4);
        assert_eq!(View::default().over(SLOW_SECONDS), Flow::default());
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1234567), "1,234,567");
    }

    #[test]
    fn what_has_stopped_is_not_said_to_go_on() {
        let mut view = View::default();
        // Ten seconds in which users write and the read cache samples and
        // promotes.
        let mut busy = step(100, 10, 30, 10, 5);
        busy[7] = 8; // promoted
        busy[8] = 6; // of it into pinned segments
        busy[9] = 4; // samples
        busy[10] = 3; // hot
        busy[11] = 1; // cold
        for _ in 0..640 {
            view.rate(&busy, FRAME);
        }
        let slow = view.over(SLOW_SECONDS);
        assert_eq!(slow.write_amplification(), Some(2.5));
        assert_eq!(slow.hot_share(), Some(0.75));
        assert_eq!(slow.promoted_pinned, 384.0);
        // The users stop and the compactor goes on. While one step with a
        // write of theirs is within the ten seconds, the ratio is that of
        // those ten seconds, large as it is:
        let compactor = step(0, 0, 30, 30, 0);
        for _ in 0..639 {
            view.rate(&compactor, FRAME);
        }
        let slow = view.over(SLOW_SECONDS);
        assert_eq!(slow.write_amplification(), Some(1919.5));
        // and then there is none, however much is allocated.
        view.rate(&compactor, FRAME);
        let slow = view.over(SLOW_SECONDS);
        assert_eq!(slow.allocated, 1920.0);
        assert_eq!(slow.write_amplification(), None);
        assert_eq!(slow.hot_share(), None);
        assert_eq!(slow.promoted_pinned, 0.0);
        assert_eq!(rewritten_text(SEGMENT_BYTES, slow.promoted_pinned), "-");
        assert_eq!(view.steps.len(), 640, "ten seconds of steps are kept");
        // Everything stops, for a long time: nothing is said to move.
        for _ in 0..70_000 {
            view.rate(&[0; FLOWS], FRAME);
        }
        assert_eq!(view.over(SMOOTH_SECONDS), Flow::default());
        assert_eq!(view.over(SLOW_SECONDS), Flow::default());
        assert_eq!(view.steps.len(), 640);
        // Steps shorter than any the monitor takes: no more than STEPS kept.
        for _ in 0..3 * STEPS {
            view.rate(&busy, 1e-6);
        }
        assert_eq!(view.steps.len(), STEPS);
    }

    #[test]
    fn each_number_is_under_its_own_label() {
        let health = StoreHealth {
            store_bytes: 3 << 30,
            limit_bytes: 64 << 30,
            reclaimable_bytes: 5 << 20,
            segment_count: 96,
            compactor_running: true,
            read_sessions: 2,
            write_sessions: 1,
            background_sessions: 3,
            segments_pinned: 3,
            ..Default::default()
        };
        let now = Flow {
            user_read: 2048.0,
            user_write: 3072.0,
            allocated: 4096.0,
            promoted: 5120.0,
            samples: 1234.0,
            ..Default::default()
        };
        let slow = Flow {
            user_write: 1000.0,
            allocated: 5000.0,
            background: 1000.0,
            padding: 500.0,
            promoted: (1 << 20) as f32,
            promoted_pinned: (1 << 19) as f32,
            hot: 60.0,
            cold: 20.0,
            ..Default::default()
        };
        let rows = figures(
            &Said {
                health,
                now,
                slow,
                live: 8 * SEGMENT_BYTES,
                pinned: 2 * SEGMENT_BYTES,
            },
            true,
        );
        let said: Vec<(&str, &str)> = rows
            .iter()
            .flatten()
            .map(|(label, value, _)| (*label, value.as_str()))
            .collect();
        assert_eq!(
            said,
            [
                ("Store", "3.0 GiB of 64.0 GiB"),
                ("Reclaimable", "5.0 MiB"),
                ("Segments", "96"),
                ("Compactor", "running"),
                ("Sessions", "2 read, 1 write, 3 background"),
                ("Read by users", "2.0 KiB/s"),
                ("Written by users", "3.0 KiB/s"),
                ("Allocated", "4.0 KiB/s"),
                ("Promoted", "5.0 KiB/s"),
                // (5000 allocated - 500 unused) for 1000 written
                ("Write amp", "4.5"),
                ("Background", "20 %"),
                ("Sync padding", "10 %"),
                ("Hot share", "75.0 % of object reads"),
                ("Samples", "1,234 /s"),
                ("Pinned", "25.0 % of live bytes"),
                ("Lift", "3.0"),
                // 64 MiB pinned, half a MiB a second into pinned segments
                ("Promotions refill pinned in", "2.1 min"),
                // three segments pinned, 5000 bytes a second allocated
                ("Pinned turns over in", "335.5 min"),
            ]
        );
        // Every value has the room it is given, in letters of one width for
        // the digits.
        let face = Typeface::system();
        for (label, value, widest) in rows.iter().flatten() {
            assert!(
                face.width(value, 13) <= face.width(widest, 13),
                "{label}: {value} in the room of {widest}"
            );
        }
        // Nothing to say: no number, not a 0 that would be one.
        let rows = figures(
            &Said {
                health: StoreHealth::default(),
                now: Flow::default(),
                slow: Flow::default(),
                live: 0,
                pinned: 0,
            },
            false,
        );
        let dash = |label: &str| {
            let (_, value, _) = rows
                .iter()
                .flatten()
                .find(|figure| figure.0 == label)
                .unwrap();
            assert_eq!(value, "-", "{label}");
        };
        // (and this build's engine does not count the bytes users read)
        let (_, read, room) = rows
            .iter()
            .flatten()
            .find(|figure| figure.0 == "Read by users")
            .unwrap();
        assert_eq!(read, "not counted", "not a rate of 0");
        assert!(face.width(read, 13) <= face.width(room, 13));
        for label in [
            "Write amp",
            "Background",
            "Sync padding",
            "Hot share",
            "Pinned",
            "Lift",
            "Promotions refill pinned in",
            "Pinned turns over in",
        ] {
            dash(label);
        }
        // A ratio or a time too long for its room says so, and stays in it.
        for face in [Typeface::system(), Typeface::plain()] {
            assert!(face.width(">9999", 13) <= face.width("0000.0", 13));
            assert!(face.width(">99999 min", 13) <= face.width("00000.0 min", 13));
        }
        assert_eq!(ratio_text(Some(9999.9)), "9999.9");
        assert_eq!(ratio_text(Some(9999.96)), ">9999");
        assert_eq!(ratio_text(Some(f32::INFINITY)), ">9999");
        assert_eq!(ratio_text(None), "-");
        assert_eq!(rewritten_text(SEGMENT_BYTES, 1.0), ">99999 min");
        assert_eq!(rewritten_text(0, 1.0), "-");
        assert_eq!(rewritten_text(6000, 10.0), "10.0 min");
    }

    #[test]
    fn a_number_that_changes_moves_nothing_after_it() {
        let face = Typeface::system();
        for height in [14, 26] {
            assert_eq!(face.width("1111111", height), face.width("8888888", height));
            assert_eq!(face.width("491,414", height), face.width("100,000", height));
        }
    }

    #[test]
    fn sizes_in_the_monitors_letters() {
        assert_eq!(bytes_text(0), "0 B");
        assert_eq!(bytes_text(1536), "1.5 KiB");
        assert_eq!(bytes_text(3 << 30), "3.0 GiB");
        // Every letter the monitor writes has a shape where there is no font.
        let written = "Store of Reclaimable Segments Compactor running, idle cannot grow \
            Sessions read write background Read by users not counted Written by users Allocated \
            Write amp Background Sync padding Hot share % of object reads Samples /s \
            Pinned % of live bytes Lift Promoted Promotions refill pinned in min - > \
            Pinned turns over in \
            Operations / s Synced / s Oldest reader behind emptied Active Read-only \
            Compactable Pending Queued Free Pinned Reads / s by segment, most \
            Freed / s by segment, most B KiB MiB GiB TiB 0123456789.";
        for c in written
            .chars()
            .chain(NOTES.iter().flat_map(|note| note.chars()))
        {
            assert!(c == ' ' || glyph(c) != [0; 5], "{c}");
        }
    }
}
