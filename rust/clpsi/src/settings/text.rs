//! A settings screen as text: what a screen is made of ([`Block`]), and
//! how it is laid out at a width and written, with colour or without.
//!
//! As the web's frame gathers a section's rows into cards (a head over a
//! card, a note outside it), a screen here is a list of blocks: a head, a
//! row (its mark, its title, its small words, what a press does, and the
//! command that is the press), a choice of one among a few, a note, facts.
//!
//! COLOUR IS THE TERMINAL'S. Nothing here paints a background or picks a
//! palette: a tone is bold, dim, or one of the terminal's own red, green
//! and yellow, and with [`Paint::Plain`] not one escape is written.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Bold,
    Dim,
    Good,
    Bad,
    Warn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub tone: Tone,
}

pub type Line = Vec<Span>;

pub fn span(text: impl Into<String>, tone: Tone) -> Span {
    Span {
        text: text.into(),
        tone,
    }
}

pub fn width_of(line: &Line) -> usize {
    line.iter().map(|span| span.text.width()).sum()
}

/// What stands in front of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// A switch.
    On,
    Off,
    /// It leads somewhere, or does something.
    Go,
    /// It only says something.
    Item,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub mark: Mark,
    pub title: String,
    pub small: String,
    pub small_tone: Tone,
    /// What a press does, at the row's end ("Remove"), and whether it takes something away.
    pub end: String,
    pub danger: bool,
    /// The command that is the press.
    pub command: String,
}

impl Row {
    pub fn new(mark: Mark, title: impl Into<String>, small: impl Into<String>) -> Row {
        Row {
            mark,
            title: title.into(),
            small: small.into(),
            small_tone: Tone::Dim,
            end: String::new(),
            danger: false,
            command: String::new(),
        }
    }
    pub fn switch(on: bool, title: impl Into<String>, small: impl Into<String>) -> Row {
        Row::new(if on { Mark::On } else { Mark::Off }, title, small)
    }
    pub fn command(mut self, command: impl Into<String>) -> Row {
        self.command = command.into();
        self
    }
    pub fn end(mut self, end: impl Into<String>, danger: bool) -> Row {
        self.end = end.into();
        self.danger = danger;
        self
    }
    pub fn small_tone(mut self, tone: Tone) -> Row {
        self.small_tone = tone;
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// A group's title.
    Head(String),
    Row(Row),
    /// One of a few: the label, each option and whether it is the one, and the command.
    Choice {
        label: String,
        options: Vec<(String, bool)>,
        command: String,
    },
    /// Plain words outside a card.
    Said(String, Tone),
    /// Nothing is here, and why.
    Empty(String),
    /// Words with a lead in bold: "Not available yet." and what will stand
    /// here; "Not in force yet." and what that means.
    Lead(&'static str, String),
    /// Facts: a name and what it is.
    Facts(Vec<(String, String)>),
    /// A measure: its words, and how full (0 to 1).
    Meter {
        label: String,
        words: String,
        part: f64,
        reached: bool,
    },
    /// Text as it is (a refusal in the node's words, an action's arguments).
    Mono(String),
    /// Quiet words under the row before them.
    Under(String),
    /// ONE LINE OF ANOTHER'S WORDS, kept as it is behind a bar: its spaces are not run
    /// together (two of them are a table cell's edge: `said.rs`), and where it is too
    /// long it goes on behind a broken bar, so that a long line is not read as two.
    Quoted(String),
}

pub fn said(words: impl Into<String>) -> Block {
    Block::Said(words.into(), Tone::Plain)
}
/// "Not available yet." and what will stand here.
pub fn later(words: impl Into<String>) -> Block {
    Block::Lead(NOT_YET, words.into())
}
pub const NOT_YET: &str = "Not available yet.";
pub const NOT_IN_FORCE: &str = "Not in force yet.";
pub fn head(words: impl Into<String>) -> Block {
    Block::Head(words.into())
}

/// Breaks `text` into lines no wider than `width` columns, at spaces; a
/// word wider than a line is cut. A line break in the text is kept.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut out = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut used = 0;
        for word in paragraph.split(' ').filter(|word| !word.is_empty()) {
            let mut word = word.to_string();
            loop {
                let need = word.width();
                if used > 0 && used + 1 + need <= width {
                    line.push(' ');
                    line.push_str(&word);
                    used += 1 + need;
                    break;
                }
                if used == 0 && need <= width {
                    line.push_str(&word);
                    used = need;
                    break;
                }
                if used > 0 {
                    out.push(std::mem::take(&mut line));
                    used = 0;
                    continue;
                }
                // (A word wider than a whole line: as much as fits, and the rest goes on.)
                let mut fits = 0;
                let mut at = 0;
                for (i, c) in word.char_indices() {
                    let w = c.width().unwrap_or(0);
                    if fits + w > width {
                        break;
                    }
                    fits += w;
                    at = i + c.len_utf8();
                }
                out.push(word[..at].to_string());
                word = word[at..].to_string();
                if word.is_empty() {
                    break;
                }
            }
        }
        out.push(line);
    }
    out
}

/// Words from the left edge, in one tone: a title, or what stands under it.
pub fn words(text: &str, width: usize, tone: Tone) -> Vec<Line> {
    wrap(text, width)
        .into_iter()
        .map(|line| vec![span(line, tone)])
        .collect()
}

/// A line cut into parts no wider than `width`, with every character of it kept: it is
/// cut before a run of spaces where there is one (the run then begins the next part,
/// so that two spaces are still seen as two), else where it must be.
pub fn cut(text: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut out = Vec::new();
    let mut rest: Vec<char> = text.chars().collect();
    loop {
        let mut used = 0;
        let mut fits = 0;
        for c in &rest {
            used += c.width().unwrap_or(0);
            if used > width {
                break;
            }
            fits += 1;
        }
        if fits == rest.len() {
            out.push(rest.into_iter().collect());
            return out;
        }
        // (The last run of spaces that starts after something that is no space.)
        let lead = rest.iter().take_while(|c| **c == ' ').count();
        let mut at = fits.max(1);
        if let Some(space) = (lead + 1..=fits).rev().find(|i| rest[*i] == ' ') {
            at = space;
            while at > lead + 1 && rest[at - 1] == ' ' {
                at -= 1;
            }
        }
        let tail = rest.split_off(at);
        out.push(rest.into_iter().collect());
        rest = tail;
    }
}

fn wrapped(text: &str, indent: usize, width: usize, tone: Tone) -> Vec<Line> {
    wrap(text, width.saturating_sub(indent))
        .into_iter()
        .map(|line| vec![span(" ".repeat(indent), Tone::Plain), span(line, tone)])
        .collect()
}

fn mark_of(mark: Mark) -> (&'static str, Tone) {
    match mark {
        Mark::On => ("[x]", Tone::Good),
        Mark::Off => ("[ ]", Tone::Dim),
        Mark::Go => (">", Tone::Dim),
        Mark::Item => ("-", Tone::Dim),
    }
}

/// The blocks, as lines no wider than `width`.
pub fn lay(blocks: &[Block], width: usize) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for (n, block) in blocks.iter().enumerate() {
        match block {
            Block::Head(title) => {
                if n > 0 {
                    out.push(vec![]);
                }
                out.extend(words(title, width, Tone::Bold));
            }
            Block::Row(row) => {
                let (mark, tone) = mark_of(row.mark);
                let end_width = if row.end.is_empty() {
                    0
                } else {
                    row.end.width() + 2
                };
                // (The words under a row stand under its title: after the mark, whichever it is.)
                let indent = 2 + mark.len() + 1;
                let titles = wrap(&row.title, width.saturating_sub(indent + end_width));
                for (i, title) in titles.iter().enumerate() {
                    let mut line = vec![
                        span("  ", Tone::Plain),
                        span(
                            if i == 0 {
                                mark.to_string()
                            } else {
                                " ".repeat(mark.len())
                            },
                            tone,
                        ),
                        span(" ", Tone::Plain),
                        span(title.clone(), Tone::Plain),
                    ];
                    if i == 0 && !row.end.is_empty() {
                        let gap = width
                            .saturating_sub(width_of(&line) + row.end.width())
                            .max(2);
                        line.push(span(" ".repeat(gap), Tone::Plain));
                        line.push(span(
                            row.end.clone(),
                            if row.danger { Tone::Bad } else { Tone::Bold },
                        ));
                    }
                    out.push(line);
                }
                if !row.small.is_empty() {
                    out.extend(wrapped(&row.small, indent, width, row.small_tone));
                }
                if !row.command.is_empty() {
                    out.extend(wrapped(
                        &format!("$ {}", row.command),
                        indent,
                        width,
                        Tone::Dim,
                    ));
                }
            }
            Block::Choice {
                label,
                options,
                command,
            } => {
                // (The options go on to a next line, under the first, where they do not fit on one.)
                let lead = if label.is_empty() {
                    "  ".to_string()
                } else {
                    format!("  {label}  ")
                };
                let lead = if lead.width() + 16 > width {
                    "  ".to_string()
                } else {
                    lead
                };
                if lead.trim().is_empty() && !label.is_empty() {
                    out.extend(wrapped(label, 2, width, Tone::Plain));
                }
                let mut line = vec![span(lead.clone(), Tone::Plain)];
                let mut first = true;
                for (name, on) in options {
                    let room = width.saturating_sub(lead.width() + 4);
                    for (i, part) in wrap(name, room).into_iter().enumerate() {
                        let gap = if first { 0 } else { 3 };
                        if i > 0 || (!first && width_of(&line) + gap + 4 + part.width() > width) {
                            out.push(std::mem::replace(
                                &mut line,
                                vec![span(" ".repeat(lead.width()), Tone::Plain)],
                            ));
                        } else if !first {
                            line.push(span("   ", Tone::Plain));
                        }
                        first = false;
                        line.push(span(
                            if i > 0 {
                                "    "
                            } else if *on {
                                "(*) "
                            } else {
                                "( ) "
                            },
                            if *on { Tone::Good } else { Tone::Dim },
                        ));
                        line.push(span(part, if *on { Tone::Bold } else { Tone::Plain }));
                    }
                }
                out.push(line);
                if !command.is_empty() {
                    out.extend(wrapped(&format!("$ {command}"), 2, width, Tone::Dim));
                }
            }
            Block::Said(words, tone) => out.extend(wrapped(words, 2, width, *tone)),
            Block::Empty(words) => out.extend(wrapped(words, 2, width, Tone::Dim)),
            Block::Lead(lead, words) => {
                let lines = wrap(&format!("{lead} {words}"), width.saturating_sub(2));
                for (i, line) in lines.into_iter().enumerate() {
                    if i == 0 && line.starts_with(lead) {
                        out.push(vec![
                            span("  ", Tone::Plain),
                            span(*lead, Tone::Bold),
                            span(line[lead.len()..].to_string(), Tone::Plain),
                        ]);
                    } else {
                        out.push(vec![span("  ", Tone::Plain), span(line, Tone::Plain)]);
                    }
                }
            }
            Block::Facts(facts) => {
                let names = facts
                    .iter()
                    .map(|(name, _)| name.width())
                    .max()
                    .unwrap_or(0)
                    .min(24);
                for (name, value) in facts {
                    // (One long word, an id: whole on a line of its own where that holds it, so that it can be copied.)
                    if !value.contains(' ')
                        && value.width() > width.saturating_sub(names + 4)
                        && value.width() + 4 <= width
                    {
                        out.push(vec![span("  ", Tone::Plain), span(name.clone(), Tone::Dim)]);
                        out.push(vec![
                            span("    ", Tone::Plain),
                            span(value.clone(), Tone::Plain),
                        ]);
                        continue;
                    }
                    let lines = wrap(value, width.saturating_sub(names + 4));
                    for (i, text) in lines.into_iter().enumerate() {
                        let shown: String = if i == 0 {
                            wrap(name, names).into_iter().next().unwrap_or_default()
                        } else {
                            String::new()
                        };
                        let pad = names.saturating_sub(shown.width());
                        out.push(vec![
                            span("  ", Tone::Plain),
                            span(format!("{shown}{}  ", " ".repeat(pad)), Tone::Dim),
                            span(text, Tone::Plain),
                        ]);
                    }
                }
            }
            Block::Meter {
                label,
                words,
                part,
                reached,
            } => {
                const CELLS: usize = 20;
                let part = part.clamp(0.0, 1.0);
                // (Something used shows at least one cell, nothing used shows none, and only all of it shows them all.)
                let full = if part >= 1.0 {
                    CELLS
                } else if part > 0.0 {
                    ((part * CELLS as f64).round() as usize).clamp(1, CELLS - 1)
                } else {
                    0
                };
                let tone = if *reached { Tone::Bad } else { Tone::Good };
                let mut line = vec![
                    span("  ", Tone::Plain),
                    span("[", Tone::Dim),
                    span("#".repeat(full), tone),
                    span(".".repeat(CELLS - full), Tone::Dim),
                    span("] ", Tone::Dim),
                ];
                let room = width.saturating_sub(width_of(&line));
                let text = if label.is_empty() || words.is_empty() {
                    format!("{label}{words}")
                } else {
                    format!("{label} · {words}")
                };
                let mut lines = wrap(&text, room).into_iter();
                line.push(span(lines.next().unwrap_or_default(), Tone::Plain));
                out.push(line);
                for rest in lines {
                    out.push(vec![
                        span(" ".repeat(CELLS + 5), Tone::Plain),
                        span(rest, Tone::Plain),
                    ]);
                }
            }
            Block::Mono(text) => out.extend(wrapped(text, 4, width, Tone::Plain)),
            Block::Under(text) => out.extend(wrapped(text, 4, width, Tone::Dim)),
            Block::Quoted(text) => {
                for (n, part) in cut(text, width.saturating_sub(6)).into_iter().enumerate() {
                    out.push(vec![
                        span(
                            if n == 0 {
                                "    \u{2502} "
                            } else {
                                "    \u{254e} "
                            },
                            Tone::Dim,
                        ),
                        span(part, Tone::Plain),
                    ]);
                }
            }
        }
    }
    out
}

/// Two columns side by side: `left` in `left_width` columns, a gap, then `right`.
pub fn beside(left: Vec<Line>, left_width: usize, right: Vec<Line>) -> Vec<Line> {
    let rows = left.len().max(right.len());
    let mut left = left.into_iter();
    let mut right = right.into_iter();
    (0..rows)
        .map(|_| {
            let mut line = left.next().unwrap_or_default();
            let there = right.next().unwrap_or_default();
            if !there.is_empty() {
                let pad = left_width.saturating_sub(width_of(&line));
                line.push(span(format!("{}  ", " ".repeat(pad)), Tone::Plain));
                line.extend(there);
            }
            line
        })
        .collect()
}

/// Whether colour is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    Plain,
    Colour,
}

/// THE TERMINAL'S WORD ON COLOUR: none where output is not a terminal,
/// none where `NO_COLOR` is set to anything but nothing
/// (https://no-color.org), none on a terminal that says it is dumb.
pub fn paint_for(is_terminal: bool, no_color: Option<&str>, term: Option<&str>) -> Paint {
    if is_terminal && no_color.is_none_or(str::is_empty) && term != Some("dumb") {
        Paint::Colour
    } else {
        Paint::Plain
    }
}

fn code(tone: Tone) -> &'static str {
    match tone {
        Tone::Plain => "",
        Tone::Bold => "\x1b[1m",
        Tone::Dim => "\x1b[2m",
        Tone::Good => "\x1b[32m",
        Tone::Bad => "\x1b[31m",
        Tone::Warn => "\x1b[33m",
    }
}

/// What a view or a network said is shown as text: a control character in
/// it (an escape above all) is never written to the terminal.
pub fn safe(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect()
}

/// The lines as text, each ended by a line feed, with no space at a line's end.
pub fn write(lines: &[Line], paint: Paint) -> String {
    let mut out = String::new();
    for line in lines {
        let mut text = String::new();
        // (Trailing blanks are dropped: find the last span that has something in it.)
        let last = line.iter().rposition(|span| !span.text.trim().is_empty());
        for (i, span) in line.iter().enumerate() {
            let Some(last) = last else { break };
            if i > last {
                break;
            }
            let shown = safe(if i == last {
                span.text.trim_end()
            } else {
                &span.text
            });
            if paint == Paint::Colour && span.tone != Tone::Plain && !shown.trim().is_empty() {
                text.push_str(code(span.tone));
                text.push_str(&shown);
                text.push_str("\x1b[0m");
            } else {
                text.push_str(&shown);
            }
        }
        out.push_str(&text);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // FAULT CAUGHT: colour written into a pipe or a file, or in spite of
    // NO_COLOR. (An empty NO_COLOR does not turn colour off: that is the
    // convention's own rule.) Shown failing: with the `no_color` test
    // dropped from `paint_for`, the second assertion fails.
    #[test]
    fn colour_is_only_for_a_terminal_that_did_not_say_no() {
        assert_eq!(paint_for(true, None, Some("xterm-256color")), Paint::Colour);
        assert_eq!(paint_for(true, Some("1"), Some("xterm")), Paint::Plain);
        assert_eq!(paint_for(true, Some(""), Some("xterm")), Paint::Colour);
        assert_eq!(paint_for(false, None, Some("xterm")), Paint::Plain);
        assert_eq!(paint_for(true, None, Some("dumb")), Paint::Plain);
    }

    fn every_block() -> Vec<Block> {
        vec![
            head("A head"),
            Block::Row(
                Row::switch(true, "A switch that is on", "small words")
                    .command("clpsi x")
                    .end("Remove", true),
            ),
            Block::Row(Row::new(Mark::Go, "Leads on", "").small_tone(Tone::Bad)),
            Block::Choice {
                label: "Pick".into(),
                options: vec![("One".into(), true), ("Two".into(), false)],
                command: "clpsi y".into(),
            },
            Block::Said("a note".into(), Tone::Warn),
            Block::Empty("nothing".into()),
            later("later words"),
            Block::Facts(vec![("Name".into(), "value".into())]),
            Block::Meter {
                label: "@app".into(),
                words: "1 of 2".into(),
                part: 0.5,
                reached: true,
            },
            Block::Mono("{}".into()),
            Block::Under("under".into()),
            Block::Quoted("another's  words".into()),
        ]
    }

    // FAULT CAUGHT: an escape sequence left in plain output by any kind of
    // block (a tone painted without asking `Paint`), which is what a file
    // or a NO_COLOR terminal would be given. And the two outputs differing
    // in anything but the escapes: colour must not change the words.
    // Shown failing: with `paint == Paint::Colour &&` dropped in `write`.
    #[test]
    fn plain_output_has_no_escape_and_the_same_words_as_coloured() {
        let lines = lay(&every_block(), 60);
        let plain = write(&lines, Paint::Plain);
        let coloured = write(&lines, Paint::Colour);
        assert!(!plain.contains('\x1b'), "{plain:?}");
        assert!(coloured.contains("\x1b[1m") && coloured.contains("\x1b[31m"));
        let mut stripped = String::new();
        let mut rest = coloured.as_str();
        while let Some(at) = rest.find('\x1b') {
            stripped.push_str(&rest[..at]);
            rest = &rest[at + rest[at..].find('m').unwrap() + 1..];
        }
        stripped.push_str(rest);
        assert_eq!(stripped, plain);
    }

    // FAULT CAUGHT: an app's name, a host or a node's refusal that holds an
    // escape sequence moving the cursor or recolouring the terminal: what
    // others wrote reaches the terminal as text only.
    // Shown failing: with `safe` made the identity.
    #[test]
    fn what_others_wrote_cannot_drive_the_terminal() {
        let lines = lay(
            &[
                Block::Row(Row::new(Mark::Item, "evil\x1b[2Jname", "bell\x07")),
                Block::Mono("a\rb".into()),
            ],
            60,
        );
        for paint in [Paint::Plain, Paint::Colour] {
            let text = write(&lines, paint);
            let ours = text.replace("\x1b[2m", "").replace("\x1b[0m", "");
            assert!(
                !ours.contains('\x1b') && !ours.contains('\x07') && !ours.contains('\r'),
                "{text:?}"
            );
            assert!(text.contains("evil") && text.contains("name"));
        }
    }

    // FAULT CAUGHT: a line wider than the terminal (it would wrap in the
    // emulator and break every column after it), for every kind of block,
    // with long words, wide characters and a word longer than a line; and
    // words lost by the wrapping. Shown failing: with the `end_width`
    // taken out of the title's room in `lay`.
    #[test]
    fn no_line_is_wider_than_asked_and_no_word_is_lost() {
        let long = "The quick brown fox jumps over the lazy dog and keeps running until the words run out of the line";
        let mut blocks = every_block();
        blocks.push(Block::Row(
            Row::switch(false, long, long)
                .command(long)
                .end("Publish again", false),
        ));
        blocks.push(Block::Facts(vec![(
            "A name that is long".into(),
            long.into(),
        )]));
        blocks.push(Block::Meter {
            label: "@a-long-app-name".into(),
            words: long.into(),
            part: 1.0,
            reached: false,
        });
        blocks.push(said(
            "日本語のテキスト 日本語のテキスト 日本語のテキスト 日本語のテキスト",
        ));
        blocks.push(said("x".repeat(300)));
        blocks.push(Block::Choice {
            label: "A label".into(),
            options: (0..9).map(|n| (format!("@an-app-{n}"), n == 3)).collect(),
            command: long.into(),
        });
        blocks.push(Block::Choice {
            label: long.into(),
            options: vec![(long.into(), true), ("b".into(), false)],
            command: String::new(),
        });
        blocks.push(Block::Facts(vec![(
            "Transaction".into(),
            "c41d7be09a6f2f53e18a7d0b94c6e5a1f3027b8d9c64e0a1b2c3d4e5f60718293a".into(),
        )]));
        blocks.push(Block::Under(long.into()));
        blocks.push(head(long));
        for width in [40, 61, 80, 120] {
            let lines = lay(&blocks, width);
            for line in &lines {
                assert!(
                    width_of(line) <= width,
                    "{width}: {:?}",
                    write(&[line.clone()], Paint::Plain)
                );
            }
            let text = write(&lines, Paint::Plain).replace('\n', " ");
            let words: Vec<&str> = text.split_whitespace().collect();
            let mut at = 0;
            for word in long.split(' ') {
                at += words[at..]
                    .iter()
                    .position(|w| *w == word)
                    .unwrap_or_else(|| panic!("{width}: lost {word}"))
                    + 1;
            }
            assert_eq!(text.matches('x').count() >= 300, true);
        }
    }

    // FAULT CAUGHT: a meter that shows nothing for a little use, a bar for
    // no use (the web: "nothing used draws no line at all"), or a full bar
    // for an app that has not reached its limit (0.1999 of 0.20 rounds to
    // every cell: it did, before the cap). Shown failing: with the cap
    // `CELLS - 1` made `CELLS`.
    #[test]
    fn a_meter_shows_a_cell_for_any_use_and_none_for_none() {
        let cells = |part: f64| {
            let lines = lay(
                &[Block::Meter {
                    label: String::new(),
                    words: String::new(),
                    part,
                    reached: false,
                }],
                60,
            );
            write(&lines, Paint::Plain).matches('#').count()
        };
        assert_eq!(
            (
                cells(0.0),
                cells(0.001),
                cells(0.5),
                cells(0.9995),
                cells(1.0),
                cells(7.0)
            ),
            (0, 1, 10, 19, 20, 20)
        );
    }

    // FAULT CAUGHT: the two columns of the wide frame running into each
    // other where the left one is shorter or longer than the right.
    #[test]
    fn beside_keeps_the_right_column_at_its_place() {
        let left = vec![
            vec![span("ab", Tone::Plain)],
            vec![span("abcdef", Tone::Plain)],
            vec![span("x", Tone::Plain)],
        ];
        let right = vec![vec![span("R1", Tone::Plain)], vec![span("R2", Tone::Plain)]];
        assert_eq!(
            write(&beside(left, 6, right), Paint::Plain),
            "ab      R1\nabcdef  R2\nx\n"
        );
    }
}
