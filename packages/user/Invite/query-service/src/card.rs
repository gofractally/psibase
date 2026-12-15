//! The picture a link to an invite is previewed with: 1200 by 630, drawn
//! from the invite's record and nothing else.
//!
//! WHAT IS ON IT is exactly: the network's name, the inviter's account name
//! and identicon, the words "invited you", and the amounts of fuel and of
//! the gift; or, for an invite that can no longer be used, what became of
//! it. The inviter chooses none of it but the two amounts and their own
//! account's name: there is no text, picture or colour of theirs.
//!
//! HOW: a canvas of palette indexes. The background is a few bands of one
//! gradient; lettering is coverage from a glyph atlas made at build time
//! (`font/atlas.bin`, Manrope under the SIL Open Font License; see
//! `font/make-atlas.mjs`), in three steps of coverage over whatever band
//! lies under it. Every colour the picture can show is one palette entry,
//! so the file is one byte a pixel before it is compressed (`png.rs`).

use crate::png;

pub const WIDTH: u32 = 1200;
pub const HEIGHT: u32 = 630;
/// Counted up when the drawing changes, so that a picture kept by a
/// browser or a preview robot is not taken for the new one (it is part of
/// the `ETag`).
pub const VERSION: u32 = 1;

/// What the picture says. `state` is the query's word: `open`, `used`,
/// `expired`, `cancelled`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub network: String,
    pub inviter: String,
    /// A host's sign-up made the invite, not a person: the picture then
    /// says the host's gift, by the network's own name, and draws and
    /// letters no account (`inviter` is the account that host signs people
    /// up as: nobody to the one who is shown the picture).
    pub from_host: bool,
    /// The amounts with their token's label, as a person reads them: `100 PSI`.
    pub fuel: String,
    pub gift: String,
    pub state: String,
}

// ------------------------------------------------------------ the identicon

/// FNV-1a over the name's UTF-16 units: the hash the apps' own identicon
/// is made from (`packages/user/Forum/ui/src/lib/format.ts`).
pub fn identicon_hash(account: &str) -> u32 {
    account.encode_utf16().fold(2166136261u32, |h, unit| {
        (h ^ unit as u32).wrapping_mul(16777619)
    })
}

/// The identicon of an account, as the apps draw it: a hue (degrees) and
/// which cells of a 5 by 5 pattern, mirrored left to right, are filled
/// (`cells[row][column]`). The same function as `identicon` of
/// `packages/user/Forum/ui/src/lib/format.ts`; `packages/user/Invite/ui`
/// draws from it too.
pub fn identicon(account: &str) -> (u32, [[bool; 5]; 5]) {
    let h = identicon_hash(account);
    let mut cells = [[false; 5]; 5];
    for y in 0..5 {
        for x in 0..3 {
            // (JavaScript's `>>` takes the shift modulo 32 and keeps the sign; the low bit is the same.)
            if (h >> (y * 3 + x)) & 1 == 1 {
                cells[y][x] = true;
                cells[y][4 - x] = true;
            }
        }
    }
    (h % 360, cells)
}

/// `hsl(hue 65% 62%)`, the colour the apps fill the cells with.
pub fn identicon_colour(hue: u32) -> [u8; 3] {
    hsl(hue, 65, 62)
}

fn hsl(hue: u32, saturation: u32, lightness: u32) -> [u8; 3] {
    // In thousandths.
    let (s, l) = (saturation as i64 * 10, lightness as i64 * 10);
    let c = (1000 - (2 * l - 1000).abs()) * s / 1000;
    let h = (hue % 360) as i64;
    let x = c * (1000 - ((h * 1000 / 60) % 2000 - 1000).abs()) / 1000;
    let m = l - c / 2;
    let (r, g, b) = match h / 60 {
        0 => (c, x, 0),
        1 => (x, c, 0),
        2 => (0, c, x),
        3 => (0, x, c),
        4 => (x, 0, c),
        _ => (c, 0, x),
    };
    let byte = |v: i64| (((v + m) * 255 + 500) / 1000).clamp(0, 255) as u8;
    [byte(r), byte(g), byte(b)]
}

// ---------------------------------------------------------------- the font

const ATLAS: &[u8] = include_bytes!("../font/atlas.bin");
/// The size the atlas was made at.
const ATLAS_PX: u32 = 72;

struct Glyph {
    advance: u32,
    left: i32,
    top: u32,
    width: u32,
    height: u32,
    /// Coverage 0 to 15, rows top to bottom.
    coverage: Vec<u8>,
}

fn atlas_u16(at: usize) -> u32 {
    u16::from_le_bytes([ATLAS[at], ATLAS[at + 1]]) as u32
}
fn ascent() -> u32 {
    atlas_u16(4)
}

/// The glyph of a character; one the atlas does not have is drawn as `?`.
fn glyph(ch: char) -> Glyph {
    let count = atlas_u16(0) as usize;
    let code = if (' '..='~').contains(&ch) {
        ch as u8
    } else {
        b'?'
    };
    let index = (0..count).find(|i| ATLAS[6 + i * 10] == code).unwrap_or(0);
    let at = 6 + index * 10;
    let (width, height) = (ATLAS[at + 4] as u32, ATLAS[at + 5] as u32);
    let mut from =
        6 + count * 10 + u32::from_le_bytes(ATLAS[at + 6..at + 10].try_into().unwrap()) as usize;
    let mut coverage = Vec::with_capacity((width * height) as usize);
    while coverage.len() < (width * height) as usize {
        let run = ATLAS[from];
        from += 1;
        coverage.extend(std::iter::repeat(run & 15).take((run >> 4) as usize + 1));
    }
    Glyph {
        advance: ATLAS[at + 1] as u32,
        left: ATLAS[at + 2] as i8 as i32,
        top: ATLAS[at + 3] as u32,
        width,
        height,
        coverage,
    }
}

/// How wide `text` is at `px`.
pub fn text_width(text: &str, px: u32) -> u32 {
    text.chars().map(|ch| glyph(ch).advance).sum::<u32>() * px / ATLAS_PX
}

// ------------------------------------------------------------- the palette

const BANDS: usize = 20;
/// What is laid over the background, each in three steps of coverage over
/// each band: white lettering, the inviter's name, a chip's fill.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ink {
    White = 0,
    Name = 1,
    Chip = 2,
}
const STEPS: usize = 3;
const INKS: usize = 3;
const OVER_CHIP: usize = BANDS + INKS * STEPS * BANDS;
const IDENT_BACK: usize = OVER_CHIP + STEPS;
const IDENT_FILL: usize = IDENT_BACK + 1;
const MARK: usize = IDENT_FILL + 1;
const OVER_MARK: usize = MARK + 1;
const COLOURS: usize = OVER_MARK + STEPS;

struct Theme {
    /// The gradient's stops: at the corner, at 45%, at the far edge.
    stops: [[u8; 3]; 3],
    white: [u8; 3],
    name: [u8; 3],
    chip: [u8; 3],
    mark: [u8; 3],
    ident_back: [u8; 3],
}

/// An invite that can be used: the network's colours.
const OPEN: Theme = Theme {
    stops: [[0x4b, 0x3f, 0xd6], [0x1a, 0x1f, 0x4d], [0x0b, 0x0d, 0x1c]],
    white: [0xff, 0xff, 0xff],
    name: [0xc9, 0xe2, 0x65],
    chip: [0x3a, 0x3f, 0x7a],
    mark: [0x5b, 0x6c, 0xff],
    ident_back: [0x27, 0x27, 0x2a],
};
/// One that cannot: the same picture with the colour taken out.
const OVER: Theme = Theme {
    stops: [[0x3a, 0x3c, 0x44], [0x1f, 0x21, 0x27], [0x0e, 0x0f, 0x12]],
    white: [0xb4, 0xb8, 0xc2],
    name: [0xd8, 0xdb, 0xe2],
    chip: [0x4a, 0x4d, 0x57],
    mark: [0x5a, 0x5e, 0x69],
    ident_back: [0x27, 0x27, 0x2a],
};

fn mix(under: [u8; 3], over: [u8; 3], step: usize) -> [u8; 3] {
    let part = |i: usize| {
        ((under[i] as usize * (STEPS - step) + over[i] as usize * step + STEPS / 2) / STEPS) as u8
    };
    [part(0), part(1), part(2)]
}

fn palette(theme: &Theme, ident_fill: [u8; 3]) -> Vec<[u8; 3]> {
    let mut colours = vec![[0u8; 3]; COLOURS];
    for band in 0..BANDS {
        // The middle of the band, in thousandths of the way out.
        let t = (band * 1000 + 500) / BANDS;
        let (from, to, part) = if t < 450 {
            (theme.stops[0], theme.stops[1], t * 1000 / 450)
        } else {
            (theme.stops[1], theme.stops[2], (t - 450) * 1000 / 550)
        };
        let channel = |i: usize| {
            ((from[i] as usize * (1000 - part) + to[i] as usize * part + 500) / 1000) as u8
        };
        colours[band] = [channel(0), channel(1), channel(2)];
        for (ink, colour) in [
            (Ink::White, theme.white),
            (Ink::Name, theme.name),
            (Ink::Chip, theme.chip),
        ] {
            for step in 1..=STEPS {
                colours[over(band, ink, step)] = mix(colours[band], colour, step);
            }
        }
    }
    for step in 1..=STEPS {
        colours[OVER_CHIP + step - 1] = mix(theme.chip, theme.white, step);
        colours[OVER_MARK + step - 1] = mix(theme.mark, theme.white, step);
    }
    colours[IDENT_BACK] = theme.ident_back;
    colours[IDENT_FILL] = ident_fill;
    colours[MARK] = theme.mark;
    colours
}

/// The index of `ink` at `step` of coverage (1 to 3) over a band.
fn over(band: usize, ink: Ink, step: usize) -> usize {
    BANDS + (ink as usize * STEPS + step - 1) * BANDS + band
}

// -------------------------------------------------------------- the canvas

struct Canvas {
    pixels: Vec<u8>,
    /// The background's band at each pixel: what lettering is laid over.
    bands: Vec<u8>,
}

fn isqrt(n: u64) -> u64 {
    let mut x = (n as f64).sqrt() as u64;
    while x * x > n {
        x -= 1;
    }
    while (x + 1) * (x + 1) <= n {
        x += 1;
    }
    x
}

impl Canvas {
    /// The background: bands of a gradient that spreads from the top left
    /// corner, 120% of the width and 140% of the height in reach.
    fn new() -> Canvas {
        let (w, h) = (WIDTH as u64, HEIGHT as u64);
        let mut bands = Vec::with_capacity((w * h) as usize);
        // Thresholds of the squared distance, the reach being 1 << 12.
        let edge: Vec<u64> = (1..=BANDS as u64)
            .map(|b| (b * 4096 / BANDS as u64).pow(2))
            .collect();
        for y in 0..h {
            let dy = y * 4096 * 10 / (h * 14);
            for x in 0..w {
                let dx = x * 4096 * 10 / (w * 12);
                let d2 = dx * dx + dy * dy;
                bands.push(
                    edge.iter()
                        .position(|limit| d2 < *limit)
                        .unwrap_or(BANDS - 1) as u8,
                );
            }
        }
        Canvas {
            pixels: bands.clone(),
            bands,
        }
    }

    /// Lays `ink` at `step` of coverage (0 to 3) on a pixel, over what is there.
    fn lay(&mut self, x: i32, y: i32, ink: Ink, step: usize) {
        if step == 0 || x < 0 || y < 0 || x >= WIDTH as i32 || y >= HEIGHT as i32 {
            return;
        }
        let at = y as usize * WIDTH as usize + x as usize;
        let now = self.pixels[at] as usize;
        let band = self.bands[at] as usize;
        let chip_full = over(band, Ink::Chip, STEPS);
        self.pixels[at] = if ink == Ink::White && now == chip_full {
            OVER_CHIP + step - 1
        } else if ink == Ink::White && (OVER_CHIP..OVER_CHIP + STEPS).contains(&now) {
            now.max(OVER_CHIP + step - 1)
        } else if ink == Ink::White && now == MARK {
            OVER_MARK + step - 1
        } else if ink == Ink::White && (OVER_MARK..OVER_MARK + STEPS).contains(&now) {
            now.max(OVER_MARK + step - 1)
        } else if now < BANDS {
            over(band, ink, step)
        } else if (over(band, ink, 1)..=over(band, ink, STEPS)).contains(&now)
            && now % BANDS == band % BANDS
        {
            // The same ink already: glyphs that touch keep the fuller of the two.
            now.max(over(band, ink, step))
        } else {
            now
        } as u8;
    }

    /// `text` with its baseline at `baseline`, its first glyph's origin at `x`, `px` high (at most the atlas's size).
    fn text(&mut self, x: i32, baseline: i32, text: &str, px: u32, ink: Ink) {
        let px = px.min(ATLAS_PX);
        let top = baseline - (ascent() * px / ATLAS_PX) as i32;
        // Positions are kept in 1/256 of a pixel so that glyphs do not drift.
        let mut pen = (x as i64) << 8;
        for ch in text.chars() {
            let glyph = glyph(ch);
            if glyph.width > 0 {
                let (gx, gy) = (
                    ((pen >> 8) as i32) + glyph.left * px as i32 / ATLAS_PX as i32,
                    top + (glyph.top * px / ATLAS_PX) as i32,
                );
                let (w, h) = (
                    (glyph.width * px).div_ceil(ATLAS_PX),
                    (glyph.height * px).div_ceil(ATLAS_PX),
                );
                for dy in 0..h {
                    // The source rows and columns this pixel covers.
                    let (y0, y1) = (
                        dy * ATLAS_PX / px,
                        (((dy + 1) * ATLAS_PX).div_ceil(px)).min(glyph.height),
                    );
                    for dx in 0..w {
                        let (x0, x1) = (
                            dx * ATLAS_PX / px,
                            (((dx + 1) * ATLAS_PX).div_ceil(px)).min(glyph.width),
                        );
                        let (mut sum, mut count) = (0u32, 0u32);
                        for sy in y0..y1.max(y0 + 1).min(glyph.height) {
                            for sx in x0..x1.max(x0 + 1).min(glyph.width) {
                                sum += glyph.coverage[(sy * glyph.width + sx) as usize] as u32;
                                count += 1;
                            }
                        }
                        if count > 0 {
                            // 0 to 15, to 0 to 3.
                            let step = (sum * STEPS as u32 * 2 + 15 * count) / (30 * count);
                            self.lay(gx + dx as i32, gy + dy as i32, ink, step as usize);
                        }
                    }
                }
            }
            pen += ((glyph.advance * px) as i64 * 256) / ATLAS_PX as i64;
        }
    }

    /// How much of the pixel at (`x`, `y`) a rectangle with rounded corners covers, 0 to 3.
    fn rounded(x: i32, y: i32, left: i32, top: i32, width: i32, height: i32, radius: i32) -> usize {
        if x < left || y < top || x >= left + width || y >= top + height {
            return 0;
        }
        // The centre of the corner's circle nearest to the pixel, if the pixel is in a corner.
        let cx = if x < left + radius {
            left + radius
        } else if x >= left + width - radius {
            left + width - radius - 1
        } else {
            x
        };
        let cy = if y < top + radius {
            top + radius
        } else if y >= top + height - radius {
            top + height - radius - 1
        } else {
            y
        };
        if cx == x || cy == y {
            return STEPS;
        }
        // Distances in 1/4 of a pixel.
        let (dx, dy) = ((x - cx) as i64 * 4, (y - cy) as i64 * 4);
        let beyond = isqrt((dx * dx + dy * dy) as u64) as i64 - radius as i64 * 4;
        match beyond {
            i64::MIN..=-2 => STEPS,
            -1..=0 => 2,
            1..=2 => 1,
            _ => 0,
        }
    }

    fn chip(&mut self, left: i32, top: i32, width: i32, height: i32) {
        for y in top..top + height {
            for x in left..left + width {
                let step = Canvas::rounded(x, y, left, top, width, height, height / 2);
                self.lay(x, y, Ink::Chip, step);
            }
        }
    }

    /// A square of one colour with rounded corners (not smoothed: its colour has no steps).
    fn block(&mut self, left: i32, top: i32, size: i32, radius: i32, index: usize) {
        for y in top..top + size {
            for x in left..left + size {
                if Canvas::rounded(x, y, left, top, size, size, radius) >= 2 {
                    self.pixels[y as usize * WIDTH as usize + x as usize] = index as u8;
                }
            }
        }
    }
}

// ------------------------------------------------------------- the picture

const MARGIN: i32 = 84;

/// The words on the chip of an invite that cannot be used.
pub fn over_words(state: &str) -> Option<&'static str> {
    match state {
        "open" => None,
        "used" => Some("Already used"),
        "expired" => Some("Expired"),
        "cancelled" => Some("Cancelled"),
        _ => Some("Not available"),
    }
}

/// The picture's pixels (palette indexes) and its palette.
pub fn draw(card: &Card) -> (Vec<[u8; 3]>, Vec<u8>) {
    let open = card.state == "open";
    // (A host's invite takes its colour from the network's name: no account's.)
    let (hue, cells) = identicon(if card.from_host {
        &card.network
    } else {
        &card.inviter
    });
    let fill = if open {
        identicon_colour(hue)
    } else {
        hsl(hue, 0, 62)
    };
    let colours = palette(if open { &OPEN } else { &OVER }, fill);
    let mut canvas = Canvas::new();

    // The network: its mark (the first letter of its name) and its name.
    let mut network: String = card.network.chars().take(28).collect();
    // A name too long for the line loses its end, not the picture's edge.
    while text_width(&network, 46) as i32 > WIDTH as i32 - 2 * MARGIN - 80 {
        network.pop();
    }
    let initial: String = network
        .chars()
        .find(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('P')
        .to_string();
    canvas.block(MARGIN, 66, 60, 14, MARK);
    canvas.text(
        MARGIN + (60 - text_width(&initial, 40) as i32) / 2,
        66 + 44,
        &initial,
        40,
        Ink::White,
    );
    canvas.text(MARGIN + 80, 66 + 46, &network, 46, Ink::White);

    let (face_left, face_top) = (MARGIN, 226);
    if card.from_host {
        // A HOST'S GIFT, in the words of the invite's page: "A welcome gift
        // from <host>". No identicon and no account's name.
        let from = format!("from {network}");
        let room = WIDTH as i32 - 2 * MARGIN;
        // As large as fits the line.
        let size = (ATLAS_PX * room as u32 / text_width(&from, ATLAS_PX).max(1))
            .min(ATLAS_PX)
            .max(24);
        canvas.text(MARGIN, face_top + 74, HOST_GIFT, ATLAS_PX, Ink::White);
        canvas.text(MARGIN, face_top + 74 + 84, &from, size, Ink::Name);
    } else {
        draw_inviter(&mut canvas, &card.inviter, &cells, face_left, face_top);
    }
    draw_chips(&mut canvas, card);
    (colours, canvas.pixels)
}

/// The first line of a host's picture: the page's own words for it.
pub const HOST_GIFT: &str = "A welcome gift";

/// The inviter: the identicon the apps show for the account, and its name.
fn draw_inviter(
    canvas: &mut Canvas,
    inviter: &str,
    cells: &[[bool; 5]; 5],
    face_left: i32,
    face_top: i32,
) {
    const FACE: i32 = 168;
    canvas.block(face_left, face_top, FACE, 36, IDENT_BACK);
    let cell = FACE / 7;
    let inset = (FACE - cell * 7) / 2;
    for (row, line) in cells.iter().enumerate() {
        for (column, filled) in line.iter().enumerate() {
            if *filled {
                let (left, top) = (
                    face_left + inset + (column as i32 + 1) * cell,
                    face_top + inset + (row as i32 + 1) * cell,
                );
                for y in top..top + cell {
                    for x in left..left + cell {
                        canvas.pixels[y as usize * WIDTH as usize + x as usize] = IDENT_FILL as u8;
                    }
                }
            }
        }
    }
    let text_left = face_left + FACE + 36;
    let room = WIDTH as i32 - MARGIN - text_left;
    let name = format!("@{inviter}");
    // As large as fits beside the identicon.
    let size = (ATLAS_PX * room as u32 / text_width(&name, ATLAS_PX).max(1))
        .min(ATLAS_PX)
        .max(24);
    canvas.text(text_left, face_top + 74, &name, size, Ink::Name);
    canvas.text(
        text_left,
        face_top + 74 + 84,
        "invited you",
        ATLAS_PX,
        Ink::White,
    );
}

/// What comes with it, or what became of it.
fn draw_chips(canvas: &mut Canvas, card: &Card) {
    let chips: Vec<String> = match over_words(&card.state) {
        Some(words) => vec![words.to_string()],
        None => [(&card.fuel, "fuel"), (&card.gift, "gift")]
            .iter()
            .filter(|(amount, _)| !amount.is_empty())
            .map(|(amount, what)| format!("{amount} {what}"))
            .collect(),
    };
    let (mut left, top, height, size) = (MARGIN, 478, 68, 34);
    for words in chips {
        let width = text_width(&words, size) as i32 + 56;
        if left + width > WIDTH as i32 - MARGIN {
            break;
        }
        canvas.chip(left, top, width, height);
        canvas.text(left + 28, top + 46, &words, size, Ink::White);
        left += width + 18;
    }
}

/// The picture as a PNG file.
pub fn png(card: &Card) -> Vec<u8> {
    let (colours, pixels) = draw(card);
    png::encode(WIDTH, HEIGHT, &colours, &pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::png::read;

    fn card(state: &str) -> Card {
        Card {
            network: "psibase".into(),
            inviter: "dantheman".into(),
            from_host: false,
            fuel: "100 PSI".into(),
            gift: "100 PSI".into(),
            state: state.into(),
        }
    }

    /// A HOST'S INVITE: the picture says the host's gift and draws no
    /// account. Whichever account the host signs people up as, the picture
    /// is the same, byte for byte; where a person's invite has the
    /// identicon's block there is background, and the two lines are
    /// lettered from the left margin.
    #[test]
    fn a_hosts_picture_says_the_hosts_gift_and_draws_no_account() {
        let host = |account: &str| Card {
            inviter: account.into(),
            from_host: true,
            ..card("open")
        };
        assert_eq!(png(&host("signupsvc")), png(&host("dantheman")));
        assert_ne!(png(&host("dantheman")), png(&card("open")));
        let picture = read::decode(&png(&host("dantheman")));
        // The identicon's block (a person's invite: `[0x27, 0x27, 0x2a]` there) is not drawn.
        assert_eq!(
            read::decode(&png(&card("open"))).at(MARGIN as u32 + 84, 226 + 4),
            [0x27, 0x27, 0x2a]
        );
        assert!(
            (226..226 + 168).all(|y| (MARGIN as u32..MARGIN as u32 + 168)
                .all(|x| picture.at(x, y) != [0x27, 0x27, 0x2a])),
            "the identicon's block is drawn"
        );
        // "A welcome gift" in white and "from psibase" in the name's colour, both beginning where the block was.
        let on_line = |y: u32, colour: [u8; 3]| {
            (MARGIN as u32..MARGIN as u32 + 168).any(|x| picture.at(x, y) == colour)
        };
        assert!(
            on_line(226 + 74 - 30, [0xff, 0xff, 0xff]),
            "the gift's line"
        );
        assert!(
            on_line(226 + 74 + 84 - 30, [0xc9, 0xe2, 0x65]),
            "the host's line"
        );
        // The first line is as wide as its words and no wider.
        let end = MARGIN as u32 + text_width(HOST_GIFT, ATLAS_PX);
        assert!(
            (end + 8..1200).all(|x| picture.at(x, 226 + 74 - 30) != [0xff, 0xff, 0xff]),
            "lettering after the gift's line"
        );
        // What comes with it is still said, and a host's invite that is over still looks over.
        assert_eq!(picture.at(MARGIN as u32 + 12, 478 + 34), [0x3a, 0x3f, 0x7a]);
        let mut used = host("dantheman");
        used.state = "used".into();
        assert_ne!(png(&used), png(&host("dantheman")));
    }

    /// The identicon is the apps' own: these values are what
    /// `identicon("dantheman")` and `identicon("alice")` of
    /// `packages/user/Forum/ui/src/lib/format.ts` give (run in Node).
    #[test]
    fn the_identicon_is_the_one_the_apps_draw() {
        assert_eq!(identicon_hash("dantheman"), IDENT_DANTHEMAN.0);
        let (hue, cells) = identicon("dantheman");
        assert_eq!(hue, IDENT_DANTHEMAN.1);
        let drawn: Vec<String> = cells
            .iter()
            .map(|row| row.iter().map(|c| if *c { '#' } else { '.' }).collect())
            .collect();
        assert_eq!(drawn, IDENT_DANTHEMAN.2);
        assert_eq!(identicon("alice").0, IDENT_ALICE_HUE);
        // Mirrored left to right, whatever the name.
        for name in ["a", "satstack", "x-y-z", "zzzzzzzzzz"] {
            let (_, cells) = identicon(name);
            assert!(
                cells.iter().all(|row| row[0] == row[4] && row[1] == row[3]),
                "{name}"
            );
        }
    }
    include!("identicon_expected.rs");

    #[test]
    fn hsl_is_css_hsl() {
        assert_eq!(hsl(0, 100, 50), [255, 0, 0]);
        assert_eq!(hsl(120, 100, 50), [0, 255, 0]);
        assert_eq!(hsl(240, 100, 50), [0, 0, 255]);
        assert_eq!(hsl(0, 0, 62), [158, 158, 158]);
        // hsl(210 65% 62%) is rgb(95, 158, 221) in a browser.
        assert_eq!(hsl(210, 65, 62), [95, 158, 221]);
    }

    #[test]
    fn the_picture_is_1200_by_630_and_reads_back() {
        let file = png(&card("open"));
        let picture = read::decode(&file);
        assert_eq!((picture.width, picture.height), (1200, 630));
        assert!(picture.palette.len() <= 256);
        println!(
            "the open picture: {} bytes, {} colours",
            file.len(),
            picture.palette.len()
        );
        // Small enough to send as it is: a tenth of one byte a pixel.
        assert!(file.len() < 1200 * 630 / 10, "{} bytes", file.len());

        // The corner the gradient spreads from, and the far corner.
        assert_eq!(picture.at(0, 0), picture.palette[0]);
        let (near, far) = (picture.at(2, 2), picture.at(1197, 627));
        assert!(
            near[2] > 190 && near[0] < 90,
            "the near corner is the network's violet: {near:?}"
        );
        assert!(
            far.iter().all(|c| *c < 40),
            "the far corner is nearly black: {far:?}"
        );
        // The network's mark.
        assert_eq!(picture.at(MARGIN as u32 + 6, 66 + 30), [0x5b, 0x6c, 0xff]);
        // The identicon: its ground at its edge, and a filled cell in the account's colour.
        let (hue, cells) = identicon("dantheman");
        assert_eq!(picture.at(MARGIN as u32 + 84, 226 + 4), [0x27, 0x27, 0x2a]);
        let cell = 168 / 7;
        let (row, column) = (0..5)
            .flat_map(|r| (0..5).map(move |c| (r, c)))
            .find(|(r, c)| cells[*r][*c])
            .unwrap();
        let (x, y) = (
            MARGIN as u32 + (column as u32 + 1) * cell + cell / 2,
            226 + (row as u32 + 1) * cell + cell / 2,
        );
        assert_eq!(picture.at(x, y), identicon_colour(hue));
        let (row, column) = (0..5)
            .flat_map(|r| (0..5).map(move |c| (r, c)))
            .find(|(r, c)| !cells[*r][*c])
            .unwrap();
        let (x, y) = (
            MARGIN as u32 + (column as u32 + 1) * cell + cell / 2,
            226 + (row as u32 + 1) * cell + cell / 2,
        );
        assert_eq!(picture.at(x, y), [0x27, 0x27, 0x2a]);
        // The inviter's name is lettered in its own colour, "invited you" in white, somewhere on their lines.
        let on_line = |y: u32, colour: [u8; 3]| (300..1100).any(|x| picture.at(x, y) == colour);
        assert!(on_line(226 + 50, [0xc9, 0xe2, 0x65]), "the name");
        assert!(
            on_line(226 + 74 + 84 - 30, [0xff, 0xff, 0xff]),
            "invited you"
        );
        // Two chips: their fill left of their lettering, and white lettering in them.
        assert_eq!(picture.at(MARGIN as u32 + 12, 478 + 34), [0x3a, 0x3f, 0x7a]);
        let second = MARGIN as u32 + text_width("100 PSI fuel", 34) + 56 + 18;
        assert_eq!(picture.at(second + 12, 478 + 34), [0x3a, 0x3f, 0x7a]);
        assert!((MARGIN as u32..second).any(|x| picture.at(x, 478 + 34) == [0xff, 0xff, 0xff]));
        // Between the chips: the background.
        assert!(picture.pixels[((478 + 34) * 1200 + second - 9) as usize] < BANDS as u8);
    }

    #[test]
    fn an_invite_that_cannot_be_used_looks_different() {
        let open = read::decode(&png(&card("open")));
        for state in ["used", "expired", "cancelled"] {
            let over = read::decode(&png(&card(state)));
            // No colour: every entry of the palette is grey, or close to it.
            let near = over.at(2, 2);
            assert!(
                near.iter().max().unwrap() - near.iter().min().unwrap() < 16,
                "{state}: {near:?}"
            );
            assert_ne!(over.at(2, 2), open.at(2, 2));
            let (hue, _) = identicon("dantheman");
            assert!(
                !over.palette.contains(&identicon_colour(hue)),
                "{state}: the identicon has lost its colour"
            );
            assert!(!over.palette.contains(&[0xc9, 0xe2, 0x65]), "{state}");
            // One chip, which says what became of it; where the second chip was there is background.
            assert_eq!(over.at(MARGIN as u32 + 12, 478 + 34), [0x4a, 0x4d, 0x57]);
            let end = MARGIN as u32 + text_width(over_words(state).unwrap(), 34) + 56;
            assert!(
                over.pixels[((478 + 34) * 1200 + end + 30) as usize] < BANDS as u8,
                "{state}"
            );
            assert_ne!(over.pixels, open.pixels);
        }
        // Each state's picture is its own.
        assert_ne!(png(&card("used")), png(&card("expired")));
        assert_ne!(png(&card("expired")), png(&card("cancelled")));
    }

    #[test]
    fn only_the_record_is_drawn() {
        // The same record, the same file, byte for byte.
        assert_eq!(png(&card("open")), png(&card("open")));
        // Another inviter, other amounts: another picture.
        let mut other = card("open");
        other.inviter = "satstack".into();
        assert_ne!(png(&other), png(&card("open")));
        let mut other = card("open");
        other.gift = "5 PSI".into();
        assert_ne!(png(&other), png(&card("open")));
        // A name as long as an account's can be still fits beside the identicon, and nothing is drawn outside the picture.
        let mut long = card("open");
        long.inviter = "wwwwwwwwwwwwwwwwww".into();
        long.network = "W".repeat(200);
        long.fuel = "9000000000000000.00000000 MMMMMMM".into();
        let picture = read::decode(&png(&long));
        assert_eq!((picture.width, picture.height), (1200, 630));
        for y in 0..630 {
            assert!(
                picture.pixels[(y * 1200 + 1199) as usize] < BANDS as u8,
                "the right edge is background at row {y}"
            );
        }
        // Characters the atlas does not have are drawn as a question mark, not left out and not a failure.
        let mut odd = card("open");
        odd.network = "пси\u{202e}base<script>".into();
        assert_eq!(read::decode(&png(&odd)).width, 1200);
    }

    /// Writes each state's picture into the directory `INVITE_CARD_OUT`
    /// names and prints its size and the time one takes natively:
    /// `INVITE_CARD_OUT=/tmp/cards cargo test ... -- --ignored --nocapture pictures_to_look_at`.
    #[test]
    #[ignore]
    fn pictures_to_look_at() {
        let Ok(out) = std::env::var("INVITE_CARD_OUT") else {
            return;
        };
        for state in ["open", "used", "expired", "cancelled"] {
            let started = std::time::Instant::now();
            let file = png(&card(state));
            println!("{state}: {} bytes, {:?}", file.len(), started.elapsed());
            std::fs::write(format!("{out}/{state}.png"), file).unwrap();
        }
        let host = Card {
            network: "psibase.io".into(),
            from_host: true,
            ..card("open")
        };
        std::fs::write(format!("{out}/host.png"), png(&host)).unwrap();
    }

    #[test]
    fn lettering_is_measured_as_it_is_drawn() {
        assert_eq!(text_width("", 72), 0);
        assert!(
            text_width("invited you", 72) > 300 && text_width("invited you", 72) < 520,
            "{}",
            text_width("invited you", 72)
        );
        assert_eq!(text_width("mm", 36), text_width("mm", 72) / 2);
    }
}
