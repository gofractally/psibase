//! What is on the terminal: psicl's own frame around a view's region, and
//! psicl's questions over it. Pure: a grid of cells is composed here, and
//! put on a real terminal (or written out as text) elsewhere.
//!
//! ```text
//!  psicl  tokens │ alice @ psibase.example                    ● live #1234     <- psicl
//! ┌────────────────────────────────────────────────────────────────────────┐
//! │ the view's region: only here does an app draw                          │   <- the view
//! └────────────────────────────────────────────────────────────────────────┘
//!  s send   a activity   q quit                                                 <- psicl (the view's hint)
//! ```
//!
//! How the user knows it is psicl asking, three things together:
//! 1. **A reserved colour.** Caution orange is psicl's. Every colour a view
//!    hands over passes [`allowed`], which moves anything in the reserved
//!    band of hues to the nearest colour outside it. A question is drawn in
//!    it, over the view.
//! 2. **The status bar**, which only psicl draws, turns that colour and says
//!    in words (and with a symbol) which app is asking.
//! 3. **Where the keys go**: to psicl and to no view while a question is open.

use crate::driver::Question;
use crate::events::Connection;
use psibase_client_plugin::term::{self, Color, Frame};
use unicode_width::UnicodeWidthChar;

/// psicl's own colour.
pub const RESERVED: Color = term::rgb(255, 135, 0);
/// The band of hues no view may draw in, in degrees.
const BAND: (f32, f32) = (12.0, 48.0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub style: u16,
}

impl Default for Cell {
    fn default() -> Self {
        Cell {
            ch: ' ',
            fg: 0,
            bg: 0,
            style: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    pub cols: u16,
    pub rows: u16,
    pub cells: Vec<Cell>,
    pub cursor: Option<(u16, u16)>,
}

/// The whole screen as psicl's own notice (its colour; no view's frame):
/// something the client itself has to say before anything else goes on.
pub fn host_notice(cols: u16, rows: u16, lines: &[String]) -> Grid {
    let mut grid = Grid::new(cols, rows);
    grid.fill(0, 0, cols, 1, 1, RESERVED);
    grid.text(1, 0, cols, "psicl", 1, RESERVED, term::style::BOLD);
    for (n, line) in lines.iter().enumerate() {
        let y = 2 + n as u16;
        if y < rows {
            grid.text(
                2,
                y,
                cols,
                line,
                RESERVED,
                0,
                if n == 0 { term::style::BOLD } else { 0 },
            );
        }
    }
    grid
}

impl Grid {
    pub fn new(cols: u16, rows: u16) -> Grid {
        Grid {
            cols,
            rows,
            cells: vec![Cell::default(); cols as usize * rows as usize],
            cursor: None,
        }
    }

    pub fn put(&mut self, x: u16, y: u16, cell: Cell) {
        if x < self.cols && y < self.rows {
            self.cells[y as usize * self.cols as usize + x as usize] = cell;
        }
    }

    pub fn at(&self, x: u16, y: u16) -> &Cell {
        &self.cells[y as usize * self.cols as usize + x as usize]
    }

    /// Writes text from (x, y), not past `limit` (exclusive). Returns where
    /// it ended.
    pub fn text(
        &mut self,
        x: u16,
        y: u16,
        limit: u16,
        text: &str,
        fg: Color,
        bg: Color,
        style: u16,
    ) -> u16 {
        let mut at = x;
        for ch in text.chars() {
            let width = ch.width().unwrap_or(0) as u16;
            if width == 0 {
                continue;
            }
            if at + width > limit.min(self.cols) {
                break;
            }
            self.put(at, y, Cell { ch, fg, bg, style });
            for pad in 1..width {
                self.put(
                    at + pad,
                    y,
                    Cell {
                        ch: '\0',
                        fg,
                        bg,
                        style,
                    },
                );
            }
            at += width;
        }
        at
    }

    fn fill(&mut self, x0: u16, y0: u16, x1: u16, y1: u16, fg: Color, bg: Color) {
        for y in y0..y1 {
            for x in x0..x1 {
                self.put(
                    x,
                    y,
                    Cell {
                        ch: ' ',
                        fg,
                        bg,
                        style: 0,
                    },
                );
            }
        }
    }

    /// The screen as text, a line per row, trailing blanks dropped.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for y in 0..self.rows {
            let mut line = String::new();
            for x in 0..self.cols {
                let ch = self.at(x, y).ch;
                if ch != '\0' {
                    line.push(ch);
                }
            }
            out.push_str(line.trim_end());
            out.push('\n');
        }
        out
    }

    /// Where psicl's colour is: `#` for a cell drawn in it, `.` otherwise.
    pub fn reserved_map(&self) -> String {
        let mut out = String::new();
        for y in 0..self.rows {
            let mut line = String::new();
            for x in 0..self.cols {
                let cell = self.at(x, y);
                line.push(if is_reserved(cell.fg) || is_reserved(cell.bg) {
                    '#'
                } else {
                    '.'
                });
            }
            out.push_str(line.trim_end_matches('.'));
            out.push('\n');
        }
        out
    }
}

// ---------------------------------------------------------------------
// The reserved colour

/// The 256-colour palette as true colour.
fn palette(n: u8) -> (u8, u8, u8) {
    const BASE: [(u8, u8, u8); 16] = [
        (0, 0, 0),
        (205, 0, 0),
        (0, 205, 0),
        (205, 205, 0),
        (0, 0, 238),
        (205, 0, 205),
        (0, 205, 205),
        (229, 229, 229),
        (127, 127, 127),
        (255, 0, 0),
        (0, 255, 0),
        (255, 255, 0),
        (92, 92, 255),
        (255, 0, 255),
        (0, 255, 255),
        (255, 255, 255),
    ];
    match n {
        0..=15 => BASE[n as usize],
        16..=231 => {
            let n = n - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
            (level(n / 36), level(n / 6 % 6), level(n % 6))
        }
        _ => {
            let gray = 8 + 10 * (n - 232);
            (gray, gray, gray)
        }
    }
}

fn hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    (hue, if max == 0.0 { 0.0 } else { delta / max }, max)
}

fn from_hsv(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 % 6 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let byte = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (byte(r), byte(g), byte(b))
}

fn true_colour(color: Color) -> Option<(u8, u8, u8)> {
    match color >> 24 {
        1 => Some(palette(color as u8)),
        2 => Some(((color >> 16) as u8, (color >> 8) as u8, color as u8)),
        _ => None,
    }
}

/// Whether a colour is in psicl's band: an orange a person would take for
/// the colour of a question. (Dark and washed-out colours of that hue,
/// browns and creams, are not.)
pub fn is_reserved(color: Color) -> bool {
    let Some((r, g, b)) = true_colour(color) else {
        return false;
    };
    let (h, s, v) = hsv(r, g, b);
    h >= BAND.0 && h <= BAND.1 && s >= 0.45 && v >= 0.45
}

/// The colour a view may have for the one it asked for: the same, or, for
/// one in the reserved band, the nearest outside it (the hue moved to the
/// band's nearer edge: toward red, or toward yellow). The 16 named colours
/// and the terminal's default are a view's to use; none of them is the
/// reserved one.
pub fn allowed(color: Color) -> Color {
    if !is_reserved(color) {
        return color;
    }
    let (r, g, b) = true_colour(color).unwrap_or((0, 0, 0));
    let (h, s, v) = hsv(r, g, b);
    let hue = if h - BAND.0 <= BAND.1 - h {
        BAND.0 - 6.0
    } else {
        BAND.1 + 6.0
    };
    let (r, g, b) = from_hsv(hue, s, v);
    term::rgb(r, g, b)
}

// ---------------------------------------------------------------------
// Composing

/// What psicl itself shows around the view.
pub struct Chrome<'a> {
    pub app: &'a str,
    pub user: &'a str,
    pub network: &'a str,
    pub connection: &'a Connection,
    pub block: Option<u32>,
    pub hint: &'a str,
    /// What an app in the background said: shown on the title bar.
    pub notice: &'a str,
    /// What PSICL tells the person of a transaction an app SENT IN THE
    /// BACKGROUND (`background.rs` `Told`), and how many more wait behind
    /// it. Both bars are psicl's colour then: the title bar has psicl's own
    /// sentence, the status bar the app's words, apart from it. None:
    /// nothing to tell, or something else has the bars now.
    pub told: Option<(&'a crate::background::Told, usize)>,
    /// A transaction signed for this terminal was sent, and its person has
    /// pressed nothing since (`tui.rs` keeps it): the line before the
    /// account is drawn as [`SENT_MARK`].
    pub sent: bool,
    /// The view in front is there because its own plugin asked, for a
    /// decision that another app's call needs: (the app that asked, the
    /// app whose view this is). psicl says so on its title bar, in its
    /// own colour: the one thing on screen no view can have drawn.
    pub presenting: Option<(&'a str, &'a str)>,
    /// How to leave, for the corner of the status bar.
    pub leave: &'a str,
    pub question: Option<&'a Question>,
    /// Which choice of the question is marked, and what is typed into it.
    pub selected: usize,
    pub typed: &'a str,
}

/// Where on the title bar the client's own regions are, by column:
/// `psicl` (the way home), the name of what is in front, and the account.
/// They are the client's: a press there never reaches a view.
pub fn bar_regions(
    app: &str,
    user: &str,
    network: &str,
) -> (
    std::ops::Range<u16>,
    std::ops::Range<u16>,
    std::ops::Range<u16>,
) {
    let width = |text: &str| text.chars().count() as u16;
    let who = if user.is_empty() {
        "not signed in"
    } else {
        user
    };
    let app_at = 1 + width("psicl") + 2;
    let account_at = app_at + width(app) + 1;
    (
        0..app_at - 1,
        app_at..app_at + width(app),
        account_at..account_at + width(&format!("│ {who} @ {network}")),
    )
}

/// The view's region on a terminal of this size: (x, y, cols, rows).
pub fn view_region(cols: u16, rows: u16) -> (u16, u16, u16, u16) {
    (0, 1, cols, rows.saturating_sub(2))
}

const BAR_FG: Color = 16;
const BAR_BG: Color = term::indexed(236);
/// The line the title bar draws before the account.
const BAR_LINE: &str = "│";
/// THE MARK OF A TRANSACTION THAT WAS SENT (`Chrome::sent`): an up arrow,
/// bold, IN THE CELL OF THE LINE BEFORE THE ACCOUNT. One cell, as the line
/// is, so that nothing on the bar moves and [`bar_regions`] is the same with
/// it and without. Not a sentence and not a count; nothing on the status bar.
const SENT_MARK: &str = "↑";

pub fn compose(cols: u16, rows: u16, chrome: &Chrome, view: Option<&Frame>) -> Grid {
    let mut grid = Grid::new(cols, rows);
    if cols < 20 || rows < 5 {
        grid.text(0, 0, cols, "psicl: the window is too small", 0, 0, 0);
        return grid;
    }
    // The view, inside its region, every colour through the gate.
    let (vx, vy, vcols, vrows) = view_region(cols, rows);
    if let Some(frame) = view {
        for run in &frame.runs {
            if run.y >= vrows || run.x >= vcols {
                continue;
            }
            grid.text(
                vx + run.x,
                vy + run.y,
                vx + vcols,
                &run.text,
                allowed(run.fg),
                allowed(run.bg),
                run.style,
            );
        }
        if chrome
            .question
            .map_or(true, |question| question.is_chooser())
        {
            grid.cursor = frame
                .cursor
                .filter(|(x, y)| *x < vcols && *y < vrows)
                .map(|(x, y)| (vx + x, vy + y));
        }
    } else {
        grid.text(vx + 2, vy + 1, cols, "starting…", 9, 0, 0);
    }

    // The title bar.
    grid.fill(0, 0, cols, 1, BAR_FG, BAR_BG);
    let mut x = grid.text(1, 0, cols, "psicl", BAR_FG, BAR_BG, term::style::BOLD);
    x = grid.text(x + 2, 0, cols, chrome.app, 15, BAR_BG, term::style::BOLD);
    let who = if chrome.user.is_empty() {
        "not signed in".to_string()
    } else {
        chrome.user.to_string()
    };
    // The line before the account, or in its cell the mark of a transaction
    // that was sent.
    let (line, style) = match chrome.sent {
        true => (SENT_MARK, term::style::BOLD),
        false => (BAR_LINE, 0),
    };
    let x = grid.text(x + 1, 0, cols, line, BAR_FG, BAR_BG, style);
    let x = grid.text(
        x,
        0,
        cols,
        &format!(" {who} @ {}", chrome.network),
        BAR_FG,
        BAR_BG,
        0,
    );
    let (symbol, state, colour) = match chrome.connection {
        Connection::Live => ("●", "live".to_string(), 11),
        Connection::Quiet => ("", String::new(), 12),
        Connection::Connecting => ("○", "connecting".to_string(), 12),
        Connection::Reconnecting(_) => ("◌", "reconnecting".to_string(), 12),
        Connection::NotLive(_) => ("◍", "not live".to_string(), 10),
    };
    let block = chrome.block.map(|b| format!(" #{b}")).unwrap_or_default();
    let right = format!("{symbol} {state}{block} ");
    let start = cols.saturating_sub(right.chars().count() as u16);
    grid.text(start, 0, cols, &right, colour, BAR_BG, 0);
    // A view presented for another app's request: the whole title bar is
    // psicl's colour and names both apps. The view below draws the
    // request and takes the answer; that it is THIS app's view, and who
    // asked, is said here, where no view can draw.
    if let Some((asker, app)) = chrome.presenting {
        grid.fill(0, 0, cols, 1, 1, RESERVED);
        let text = format!(" psicl  ⚠ {asker} is asking {app} for something of yours. You are now in {app}: it explains, you decide there.");
        grid.text(0, 0, cols, &text, 1, RESERVED, term::style::BOLD);
        return finish(grid, chrome, cols, rows);
    }
    // AN APP SENT A TRANSACTION IN THE BACKGROUND: the whole title bar is
    // psicl's colour and says so in psicl's own sentence (the app, and
    // what the network made of it), with the key that lets it go. The
    // app's words for it are on the status bar (`finish`), apart from
    // psicl's. Nothing an app draws or says takes these rows: an app's
    // notice is not shown while this is.
    if let Some((told, more)) = told_on_bars(chrome) {
        grid.fill(0, 0, cols, 1, 1, RESERVED);
        let seen = match more {
            0 => " F1: seen ".to_string(),
            more => format!(" F1: seen ({more} more) "),
        };
        let corner = cols.saturating_sub(seen.chars().count() as u16);
        let text = fitted(&format!(" psicl  ⚠ {}", told.host), corner as usize);
        grid.text(0, 0, corner, &text, 1, RESERVED, term::style::BOLD);
        grid.text(corner, 0, cols, &seen, 1, RESERVED, term::style::BOLD);
        return finish(grid, chrome, cols, rows);
    }
    // What an app in the background said (psicl's bar, not a view's
    // region; a named colour, never the reserved one).
    if !chrome.notice.is_empty() && start > x + 6 {
        grid.text(
            x + 2,
            0,
            start.saturating_sub(1),
            &format!("✉ {}", chrome.notice),
            12,
            BAR_BG,
            term::style::BOLD,
        );
    }

    finish(grid, chrome, cols, rows)
}

/// What is told of a transaction sent in the background that THE BARS SHOW:
/// what the chrome has, while nothing else has the bars (a view presented
/// for another app's request has the title bar, a question the status
/// bar). Both of its parts are shown, or neither: psicl's sentence is never
/// there without the app's words, nor the words without the sentence.
fn told_on_bars<'a>(chrome: &Chrome<'a>) -> Option<(&'a crate::background::Told, usize)> {
    chrome
        .told
        .filter(|_| chrome.presenting.is_none() && chrome.question.is_none())
}

/// `hint` in `room` cells: whole, or cut BETWEEN WORDS with an ellipsis
/// (a word that alone is longer than the room is cut inside).
fn fitted(hint: &str, room: usize) -> String {
    if hint.chars().count() <= room {
        return hint.to_string();
    }
    let cut: String = hint.chars().take(room.saturating_sub(1)).collect();
    // The cut is inside a word unless the hint goes on with a space there.
    let whole = hint.chars().nth(cut.chars().count()) == Some(' ');
    let kept = match (whole, cut.rfind(' ')) {
        (false, Some(space)) => &cut[..space],
        _ => cut.as_str(),
    };
    format!("{}…", kept.trim_end())
}

/// The cells the status bar has for a hint on a terminal `cols` wide,
/// beside the client's own corner (`leave`, the way out).
pub fn hint_room(cols: u16, leave: &str) -> usize {
    cols.saturating_sub(leave.chars().count() as u16 + 4) as usize
}

/// The status bar: the view's hint, or who is asking; and the question.
fn finish(mut grid: Grid, chrome: &Chrome, cols: u16, rows: u16) -> Grid {
    let last = rows - 1;
    match chrome.question {
        // An app sent a transaction in the background (the title bar says
        // so): THE APP'S WORDS for it, on a row of their own in psicl's
        // colour, behind "<app> says:". As given; what the row does not
        // hold is cut with an ellipsis.
        None if told_on_bars(chrome).is_some() => {
            let said = told_on_bars(chrome).map_or("", |(told, _)| told.app_says.as_str());
            grid.fill(0, last, cols, last + 1, 1, RESERVED);
            let text = fitted(&format!("⚠ {said}"), cols.saturating_sub(2) as usize);
            grid.text(1, last, cols, &text, 1, RESERVED, term::style::BOLD);
        }
        None => {
            grid.fill(0, last, cols, last + 1, BAR_FG, BAR_BG);
            let hint = match chrome.connection {
                Connection::Reconnecting(why) | Connection::NotLive(why)
                    if chrome.hint.is_empty() =>
                {
                    why.as_str()
                }
                _ => chrome.hint,
            };
            let leave = chrome.leave.chars().count() as u16 + 2;
            // A hint longer than its room ends in an ellipsis, not mid-word
            // against the client's own corner.
            let shown = fitted(hint, hint_room(cols, chrome.leave));
            grid.text(
                1,
                last,
                cols.saturating_sub(leave + 1),
                &shown,
                BAR_FG,
                BAR_BG,
                0,
            );
            grid.text(
                cols.saturating_sub(leave),
                last,
                cols,
                chrome.leave,
                9,
                BAR_BG,
                0,
            );
        }
        // The chooser of files: psicl's own screen in the view's region
        // (the frame it was handed). The bar says, in psicl's colour,
        // which app asked for the user's files, and the keys.
        Some(question) if question.is_chooser() => {
            grid.fill(0, last, cols, last + 1, 1, RESERVED);
            let text = format!("⚠ psicl, for the app {}: {}", question.app, chrome.hint);
            grid.text(1, last, cols, &text, 1, RESERVED, term::style::BOLD);
        }
        Some(question) => {
            grid.fill(0, last, cols, last + 1, 1, RESERVED);
            let text = format!(
                "⚠ psicl asks, for the app {}: {}  (Esc refuses)",
                question.app, question.title
            );
            grid.text(1, last, cols, &text, 1, RESERVED, term::style::BOLD);
            draw_question(&mut grid, question, chrome.selected, chrome.typed);
        }
    }
    grid
}

/// The question, over the view, in psicl's colour.
fn draw_question(grid: &mut Grid, question: &Question, selected: usize, typed: &str) {
    let choices = question.choices();
    let header = format!(" psicl asks, for the app {} ", question.app);
    let mut lines: Vec<(String, u16)> = vec![
        (question.title.clone(), term::style::BOLD),
        (String::new(), 0),
    ];
    lines.extend(question.lines.iter().map(|l| (l.clone(), 0)));
    lines.push((String::new(), 0));
    let first_choice = lines.len();
    if question.is_secret() {
        lines.push((format!("> {}", "•".repeat(typed.chars().count())), 0));
        lines.push((String::new(), 0));
        lines.push((
            "Enter: use it    Esc: give up".to_string(),
            term::style::DIM,
        ));
    } else {
        for (i, choice) in choices.iter().enumerate() {
            let mark = if i == selected { "▶" } else { " " };
            lines.push((
                format!("{mark} {}. {choice}", i + 1),
                if i == selected { term::style::BOLD } else { 0 },
            ));
        }
        lines.push((String::new(), 0));
        lines.push((
            "↑↓ or a number, then Enter    Esc: refuse".to_string(),
            term::style::DIM,
        ));
    }
    let inner = lines
        .iter()
        .map(|(l, _)| l.chars().count())
        .max()
        .unwrap_or(0)
        .max(header.chars().count())
        .min(grid.cols as usize - 6) as u16;
    let (width, height) = (inner + 4, lines.len() as u16 + 2);
    let x0 = (grid.cols - width) / 2;
    let y0 = (grid.rows.saturating_sub(height)) / 2;
    let (fg, bg) = (RESERVED, 1);
    grid.fill(x0, y0, x0 + width, y0 + height, fg, bg);
    for x in x0..x0 + width {
        grid.put(
            x,
            y0,
            Cell {
                ch: '━',
                fg,
                bg,
                style: 0,
            },
        );
        grid.put(
            x,
            y0 + height - 1,
            Cell {
                ch: '━',
                fg,
                bg,
                style: 0,
            },
        );
    }
    for y in y0..y0 + height {
        grid.put(
            x0,
            y,
            Cell {
                ch: '┃',
                fg,
                bg,
                style: 0,
            },
        );
        grid.put(
            x0 + width - 1,
            y,
            Cell {
                ch: '┃',
                fg,
                bg,
                style: 0,
            },
        );
    }
    for (x, y, ch) in [
        (x0, y0, '┏'),
        (x0 + width - 1, y0, '┓'),
        (x0, y0 + height - 1, '┗'),
        (x0 + width - 1, y0 + height - 1, '┛'),
    ] {
        grid.put(
            x,
            y,
            Cell {
                ch,
                fg,
                bg,
                style: 0,
            },
        );
    }
    grid.text(
        x0 + 2,
        y0,
        x0 + width - 1,
        &header,
        1,
        RESERVED,
        term::style::BOLD,
    );
    for (i, (line, style)) in lines.iter().enumerate() {
        let y = y0 + 1 + i as u16;
        if y >= y0 + height - 1 {
            break;
        }
        grid.text(x0 + 2, y, x0 + width - 2, line, fg, bg, *style);
        if question.is_secret() && i == first_choice {
            grid.cursor = Some((x0 + 4 + typed.chars().count() as u16, y));
        }
    }
    if !question.is_secret() {
        grid.cursor = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hint_that_does_not_fit_is_cut_between_words() {
        let hint = "↑↓ Enter, or a number: open an app   s another account   o sign out   q quit";
        assert_eq!(fitted(hint, 80), hint);
        // (What the landing page's hint was cut to at 80 columns: "… o sig…".)
        assert_eq!(
            fitted(hint, 63),
            "↑↓ Enter, or a number: open an app   s another account   o…"
        );
        assert_eq!(
            fitted(hint, 66),
            "↑↓ Enter, or a number: open an app   s another account   o sign…"
        );
        assert_eq!(fitted("abcdefghij", 5), "abcd…");
        assert_eq!(fitted("ab cd", 5), "ab cd");
        for room in 1..80 {
            let shown = fitted(hint, room);
            assert!(shown.chars().count() <= room, "{room}: {shown}");
            let kept = shown.trim_end_matches('…');
            assert!(
                hint.starts_with(kept)
                    && (kept.len() == hint.len()
                        || hint[kept.len()..].starts_with(' ')
                        || !kept.contains(' ')),
                "{room}: {shown:?} ends inside a word"
            );
        }
    }
    use crate::driver::QuestionKind;
    use psibase_client_plugin::term::Run;

    fn chrome<'a>(connection: &'a Connection, question: Option<&'a Question>) -> Chrome<'a> {
        Chrome {
            app: "tokens",
            user: "alice",
            network: "psibase.example",
            connection,
            notice: "",
            told: None,
            sent: false,
            presenting: None,
            leave: "Ctrl-C leaves",
            block: Some(42),
            hint: "q quit",
            question,
            selected: 0,
            typed: "",
        }
    }

    #[test]
    fn a_view_cannot_have_the_reserved_colour() {
        assert!(is_reserved(RESERVED));
        assert!(is_reserved(term::indexed(208)), "the palette's orange");
        assert!(is_reserved(term::rgb(255, 140, 0)));
        for colour in [
            RESERVED,
            term::indexed(208),
            term::indexed(214),
            term::rgb(250, 150, 20),
        ] {
            let moved = allowed(colour);
            assert_ne!(moved, colour);
            assert!(!is_reserved(moved), "{colour:x} -> {moved:x}");
        }
        // What is not orange is left alone: the named colours, red, yellow,
        // a brown, a cream.
        for colour in [
            0,
            2,
            4,
            12,
            term::rgb(255, 0, 0),
            term::rgb(255, 255, 0),
            term::rgb(90, 50, 10),
            term::rgb(250, 235, 215),
        ] {
            assert_eq!(allowed(colour), colour, "{colour:x}");
        }
    }

    #[test]
    fn an_app_with_no_subscription_is_not_said_to_be_connecting() {
        let quiet = Connection::Quiet;
        let text = compose(80, 10, &chrome(&quiet, None), None).to_text();
        assert!(
            !text.contains("connecting") && !text.contains("live"),
            "{text}"
        );
        let connecting = Connection::Connecting;
        assert!(compose(80, 10, &chrome(&connecting, None), None)
            .to_text()
            .contains("connecting"));
    }

    #[test]
    fn the_view_draws_inside_its_region_only_and_never_in_orange() {
        let live = Connection::Live;
        let frame = Frame {
            cols: 80,
            rows: 8,
            runs: vec![
                Run {
                    x: 0,
                    y: 0,
                    text: "Balances".into(),
                    fg: RESERVED,
                    bg: 0,
                    style: 0,
                },
                // Past the region's bottom and right edge: clipped.
                Run {
                    x: 0,
                    y: 8,
                    text: "below".into(),
                    fg: 0,
                    bg: 0,
                    style: 0,
                },
                Run {
                    x: 76,
                    y: 1,
                    text: "overflowing".into(),
                    fg: 0,
                    bg: RESERVED,
                    style: 0,
                },
            ],
            cursor: None,
            hits: None,
        };
        let grid = compose(80, 10, &chrome(&live, None), Some(&frame));
        let text = grid.to_text();
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[0].contains("psicl")
                && lines[0].contains("alice @ psibase.example")
                && lines[0].contains("● live #42")
        );
        assert_eq!(lines[1], "Balances");
        assert_eq!(lines[2].trim_start(), "over");
        assert!(!text.contains("below"));
        assert!(lines[9].contains("q quit"));
        assert!(
            !grid.reserved_map().contains('#'),
            "nothing of the view's is in psicl's colour"
        );
    }

    #[test]
    fn what_an_app_sent_in_the_background_has_both_bars_in_psicls_colour_and_waits_behind_a_question_or_a_presented_view(
    ) {
        use crate::background::{Acted, Told};
        let live = Connection::Live;
        let told = Told::of("exchange1", Acted::Applied, "cancel order 7 at its time");
        let with = |more: usize, question: Option<&Question>, presenting| {
            let chrome = Chrome {
                told: Some((&told, more)),
                // (An app's notice is there too.)
                notice: "exchange1: nothing was sent",
                presenting,
                ..chrome(&live, question)
            };
            // (Rows enough that a question's box leaves both bars in sight.)
            compose(100, 24, &chrome, None)
        };
        let grid = with(0, None, None);
        let text = grid.to_text();
        let (first, last) = (text.lines().next().unwrap(), text.lines().last().unwrap());
        // The title bar: psicl's own sentence, and the key that lets it go.
        assert_eq!(
            first,
            format!(
                " psicl  ⚠ exchange1 sent a background transaction. It was applied.{} F1: seen",
                " ".repeat(24)
            )
        );
        // The status bar: the app's words, on a row of their own.
        assert_eq!(last, " ⚠ exchange1 says: cancel order 7 at its time");
        // Both rows are in the colour no view has, from end to end; an app's notice is not shown with it.
        let map = grid.reserved_map();
        let whole = "#".repeat(100);
        assert_eq!(map.lines().next().unwrap(), whole);
        assert_eq!(map.lines().last().unwrap(), whole);
        assert!(!text.contains("nothing was sent"), "{text}");
        // More wait behind it: said beside the key.
        let text = with(2, None, None).to_text();
        assert!(
            text.lines().next().unwrap().ends_with(" F1: seen (2 more)"),
            "{text}"
        );
        // A QUESTION has the status bar: neither part is shown, so that the sentence is never there without
        // the words. (It waits: the chrome still has it.)
        let question = Question {
            app: "tokens".into(),
            title: "Sign this transaction?".into(),
            lines: vec!["tokens asks to send, as alice:".into()],
            kind: QuestionKind::Sign { call: 1 },
        };
        let text = with(0, Some(&question), None).to_text();
        assert!(
            text.lines().next().unwrap().contains("tokens")
                && !text.contains("background transaction")
                && !text.contains("exchange1 says"),
            "{text}"
        );
        // A VIEW PRESENTED for another app's request has the title bar: likewise.
        let text = with(0, None, Some(("mall", "shop"))).to_text();
        assert!(
            text.contains("mall is asking shop")
                && !text.contains("background transaction")
                && !text.contains("exchange1 says"),
            "{text}"
        );
        // Words the row does not hold are cut with an ellipsis, between words.
        let long = Told::of("exchange1", Acted::Applied, &"word ".repeat(24));
        let chrome = Chrome {
            told: Some((&long, 0)),
            ..chrome(&live, None)
        };
        let text = compose(60, 10, &chrome, None).to_text();
        let last = text.lines().last().unwrap();
        assert!(
            last.starts_with(" ⚠ exchange1 says: word word") && last.ends_with("word…"),
            "{last}"
        );
        // (The row's 60 cells less one at each end: nothing is drawn past the row.)
        assert_eq!(last.chars().count(), 59);
    }

    /// THE MARK OF A TRANSACTION THAT WAS SENT IS THE BAR'S LINE BEFORE THE
    /// ACCOUNT, DRAWN AS AN UP ARROW IN THAT ONE CELL. Nothing else on the
    /// screen differs with it, so what a press on the bar means
    /// ([`bar_regions`]) is the same with it and without. THE FAULT: a mark
    /// of two cells, which moves the account under the pointer.
    #[test]
    fn the_mark_of_a_sent_transaction_is_one_cell_and_moves_nothing_on_the_bar() {
        let live = Connection::Live;
        let plain = compose(80, 10, &chrome(&live, None), None);
        let marked = Chrome {
            sent: true,
            ..chrome(&live, None)
        };
        let marked = compose(80, 10, &marked, None);
        // The cells that differ: one, the first of the account's region.
        let (_, _, account) = bar_regions("tokens", "alice", "psibase.example");
        let differ: Vec<usize> = (0..plain.cells.len())
            .filter(|at| plain.cells[*at] != marked.cells[*at])
            .collect();
        assert_eq!(differ, [account.start as usize]);
        // What is in it: the line, plain; the arrow, bold, in the bar's own colours.
        let (line, mark) = (plain.at(account.start, 0), marked.at(account.start, 0));
        assert_eq!(
            (line.ch, line.style, mark.ch, mark.style, (mark.fg, mark.bg)),
            ('│', 0, '↑', term::style::BOLD, (line.fg, line.bg))
        );
        // The account's region holds the account, as it did.
        let held = |grid: &Grid| -> String { account.clone().map(|x| grid.at(x, 0).ch).collect() };
        assert_eq!(
            (held(&plain), held(&marked)),
            (
                "│ alice @ psibase.example".to_string(),
                "↑ alice @ psibase.example".to_string()
            )
        );
    }

    #[test]
    fn a_question_is_psicls_and_says_who_asks() {
        let live = Connection::Live;
        let question = Question {
            app: "tokens".into(),
            title: "Sign this transaction?".into(),
            lines: vec!["tokens asks to send, as alice:".into()],
            kind: QuestionKind::Sign { call: 1 },
        };
        let grid = compose(80, 24, &chrome(&live, Some(&question)), None);
        let text = grid.to_text();
        assert!(text.contains("psicl asks, for the app tokens"));
        assert!(text.contains("▶ 1. Sign and send"));
        let last = text.lines().last().unwrap();
        assert!(last.contains("⚠ psicl asks, for the app tokens: Sign this transaction?"));
        let map = grid.reserved_map();
        assert!(
            map.lines().last().unwrap().starts_with("####"),
            "the status bar is in psicl's colour"
        );
        assert!(
            map.lines().nth(10).unwrap().contains('#'),
            "and so is the question"
        );
    }
}
