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
//! What is drawn is what the header holds and no more: a segment's state
//! (whether the store keeps it in RAM among it: a pinned segment has a
//! bright frame) and freed bytes, not what is in it. The figures of one frame are loaded
//! one after another and may disagree by what happened in between.

use psinode_storage::{HealthReader, SegmentHealth, StoreHealth};
use std::collections::VecDeque;
use std::time::Instant;

/// `segment_meta::segment_flags`
const READ_ONLY: u32 = 1;
/// Kept in RAM by the store (`mlock`): it is not paged out.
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

/// How many frames of rates the graph keeps.
const HISTORY: usize = 360;
/// The numbers are put up anew every this many frames (twice a second).
const SAY_EVERY: u32 = 30;
/// The frames an averaged rate looks back over.
const SMOOTH_FRAMES: f32 = 60.0;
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
    /// follow every frame; a number that did would be unreadable, so the
    /// rates are averaged over about a second and every number is put up
    /// anew twice a second.
    smooth: (f32, f32),
    said: Option<(StoreHealth, f32, f32)>,
    frames: u32,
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
        if self.said.is_none() || self.frames.is_multiple_of(SAY_EVERY) {
            self.said = Some((*health, self.smooth.0, self.smooth.1));
        }
        self.frames = self.frames.wrapping_add(1);
    }

    pub fn rate(&mut self, operations: f32, written: f32) {
        // An average that forgets in about a second (at 60 frames a second).
        self.smooth.0 += (operations - self.smooth.0) / SMOOTH_FRAMES;
        self.smooth.1 += (written - self.smooth.1) / SMOOTH_FRAMES;
        for (history, value) in [
            (&mut self.operations, operations),
            (&mut self.written, written),
        ] {
            history.push_back(value);
            while history.len() > HISTORY {
                history.pop_front();
            }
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
        let top = history.iter().copied().fold(1.0f32, f32::max);
        let step = (w / HISTORY).max(1);
        let first = x + w.saturating_sub(history.len() * step);
        for (index, value) in history.iter().enumerate() {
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
        let (said, operations_said, written_said) = self.said.unwrap_or((*health, 0.0, 0.0));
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
        ];
        let whole: String = fields
            .iter()
            .map(|(label, _, widest)| format!("{label} {widest}MM"))
            .collect();
        let tall = fit(canvas.face, &whole, inner, 13, k);
        let mut x = margin;
        for (label, value, widest) in &fields {
            let after = canvas.text(x, y, tall, DIM, label) + tall / 2;
            canvas.text(after, y, tall, TEXT, value);
            x = after + canvas.face.width(widest, tall) + tall;
        }
        y += tall + 14 * k;

        // What the sessions do: operations and bytes written, a second.
        // And what holds memory back: how far the oldest reader is behind.
        let third = (inner - 2 * margin) / 3;
        let graph = (height / 7).clamp(44 * k, 160 * k);
        let mut below = y;
        let graphs = [
            (
                &self.operations,
                RATE_COLOUR,
                "Operations / s",
                thousands(operations_said as u64),
                "00,000,000",
            ),
            (
                &self.written,
                WRITE_COLOUR,
                "Written / s",
                bytes_text(written_said as u64),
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
            (PINNED_COLOUR, "Pinned in RAM", said.segments_pinned),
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
    last: Option<(Instant, u64, u64)>,
}

impl Monitor {
    pub fn new(reader: HealthReader) -> Monitor {
        Monitor {
            reader,
            view: View::default(),
            buffer: Vec::new(),
            last: None,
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
        let operations: u64 = health.operations.iter().sum();
        if let Some((at, operations_before, written_before)) = self.last {
            let seconds = now.duration_since(at).as_secs_f32();
            // A rate over less than a frame says nothing.
            if seconds >= 0.004 {
                self.view.rate(
                    operations.saturating_sub(operations_before) as f32 / seconds,
                    health.bytes_written.saturating_sub(written_before) as f32 / seconds,
                );
                self.last = Some((now, operations, health.bytes_written));
            }
        } else {
            self.last = Some((now, operations, health.bytes_written));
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
        for i in 0..400 {
            view.rate(i as f32, (i * 1000) as f32);
        }
        assert_eq!(view.operations.len(), HISTORY);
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
        ] {
            assert!(pixels.contains(&colour), "{colour:06x}");
        }
    }

    #[test]
    fn the_numbers_are_averaged_and_put_up_twice_a_second() {
        let mut view = View::default();
        let health = |segments: u32| StoreHealth {
            segment_count: segments,
            ..Default::default()
        };
        view.rate(6000.0, 0.0);
        view.say(&health(1));
        let (first, operations, _) = view.said.unwrap();
        assert_eq!(first.segment_count, 1);
        assert_eq!(operations, 100.0, "one frame of 6000 in an average over 60");
        for frame in 1..SAY_EVERY {
            view.rate(6000.0, 0.0);
            view.say(&health(frame + 1));
            assert_eq!(
                view.said.unwrap().0.segment_count,
                1,
                "not put up anew before its time"
            );
        }
        view.rate(6000.0, 0.0);
        view.say(&health(99));
        let (now, operations, _) = view.said.unwrap();
        assert_eq!(now.segment_count, 99);
        assert!(
            operations > 2000.0 && operations < 6000.0,
            "{operations}: nearing 6000, smoothly"
        );
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1234567), "1,234,567");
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
        for c in "Store of Reclaimable Segments Compactor running idle cannot grow Operations / s Written / s Oldest reader behind emptied Active Read-only Compactable Pending Queued Free Pinned in RAM KiB MiB GiB TiB 0123456789.".chars() {
            assert!(c == ' ' || glyph(c) != [0; 5], "{c}");
        }
    }
}
