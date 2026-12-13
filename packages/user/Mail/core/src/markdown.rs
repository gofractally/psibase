//! A MESSAGE'S TEXT IS MARKDOWN. Here: the same text for a place that
//! draws no formatting. [`readable`] keeps the shape (lines, lists,
//! quotes, code) and takes the marks away, for a terminal; [`plain`] is
//! one run of words, for a list's snippet and for search (so that `**`
//! or a link's address is never what a search finds or a list shows).
//! The page draws Markdown itself (shared-ui, components/markdown.tsx).
//!
//! THE PARSER IS NOT OURS: `pulldown-cmark` (CommonMark, with tables,
//! strikethrough and task lists), and this module is the one place it is
//! named. What is here only walks its events and writes text; raw HTML in
//! a message is written as the characters it is.
//!
//! (This module is app-independent. It should live in a crate of its own
//! beside `psibase_client_plugin`, `rust/psibase_markdown`, when a second
//! app wants it: the move is this file.)

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

/// How the text is written.
#[derive(Clone, Copy)]
struct How {
    /// The shape is kept: bullets, a rule, a table's columns, code set in.
    shape: bool,
    /// A link's address follows its words.
    addresses: bool,
    /// What was quoted is written too.
    quotes: bool,
}

#[derive(Default)]
struct Writer {
    lines: Vec<String>,
    line: String,
    /// The line has something written, or was begun (a bullet).
    begun: bool,
    quote: usize,
    /// The lists that are open: the next number of an ordered one.
    lists: Vec<Option<u64>>,
    code: bool,
    cells: Vec<String>,
    /// The links that are open: (address, where its words begin).
    links: Vec<(String, usize)>,
}

impl Writer {
    fn prefix(&self) -> String {
        "> ".repeat(self.quote)
    }

    fn flush(&mut self) {
        if self.begun || !self.line.is_empty() {
            let line = std::mem::take(&mut self.line);
            self.lines.push(format!("{}{}", self.prefix(), line.trim_end()));
        }
        self.begun = false;
    }

    /// A blank line between blocks (one, and none at the top).
    fn blank(&mut self) {
        self.flush();
        if self.lines.last().is_some_and(|last| !last.trim_end_matches(['>', ' ']).is_empty()) {
            let gap = self.prefix();
            self.lines.push(gap.trim_end().to_string());
        }
    }

    fn write(&mut self, text: &str) {
        self.line.push_str(text);
        self.begun = true;
    }
}

/// AN UNDERLINE MAKES NO HEADING IN MAIL. In CommonMark a line of `-` or
/// `=` under text makes that text a heading ("setext"), so `-- ` under the
/// last line of a letter would turn it into one. The page turns that
/// construct off in its parser (shared-ui, `setextHeadings: false`);
/// pulldown-cmark has no such switch, so the same is done to the text
/// before it is parsed: such a line under a line of text gets a blank line
/// above it where it is a rule (three or more `-`), and is escaped
/// otherwise, which is what the page's parser makes of it. Lines inside a
/// fenced code block are left alone.
fn without_setext(text: &str) -> String {
    let underline = |line: &str| {
        let inset = line.len() - line.trim_start_matches(' ').len();
        let marks = line.trim();
        inset <= 3 && !marks.is_empty() && (marks.bytes().all(|b| b == b'-') || marks.bytes().all(|b| b == b'='))
    };
    let fence_of = |line: &str| {
        let marks = line.trim_start();
        (line.len() - marks.len() <= 3).then_some(marks).and_then(|marks| ["```", "~~~"].into_iter().find(|fence| marks.starts_with(fence)))
    };
    let mut out = String::with_capacity(text.len() + 16);
    let (mut fence, mut above) = (None::<&str>, false);
    for line in text.split('\n') {
        match (fence, fence_of(line)) {
            (None, Some(opened)) => fence = Some(opened),
            (Some(open), Some(closed)) if open == closed => fence = None,
            _ => {}
        }
        if fence.is_none() && fence_of(line).is_none() && above && underline(line) {
            let marks = line.trim();
            if marks.starts_with('-') && marks.len() >= 3 {
                out.push('\n');
                out.push_str(line);
            } else {
                let inset = line.len() - line.trim_start_matches(' ').len();
                out.push_str(&line[..inset]);
                out.push('\\');
                out.push_str(&line[inset..]);
            }
        } else {
            out.push_str(line);
        }
        out.push('\n');
        above = !line.trim().is_empty();
    }
    out.pop();
    out
}

fn walk(text: &str, how: How) -> Vec<String> {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    let mut w = Writer::default();
    // (How deep inside a quote that is left out.)
    let mut skipped = 0usize;
    let text = without_setext(text);
    for event in Parser::new_ext(&text, options) {
        if !how.quotes {
            match &event {
                Event::Start(Tag::BlockQuote(_)) => {
                    skipped += 1;
                    continue;
                }
                Event::End(TagEnd::BlockQuote(_)) => {
                    skipped -= 1;
                    continue;
                }
                _ if skipped > 0 => continue,
                _ => {}
            }
        }
        match event {
            Event::Start(tag) => match tag {
                Tag::BlockQuote(_) => {
                    w.flush();
                    w.quote += 1;
                }
                Tag::CodeBlock(_) => {
                    w.flush();
                    w.code = true;
                }
                Tag::List(first) => {
                    w.flush();
                    w.lists.push(first);
                }
                Tag::Item => {
                    w.flush();
                    let inset = "  ".repeat(w.lists.len().saturating_sub(1));
                    let mark = match w.lists.last_mut() {
                        Some(Some(n)) => {
                            *n += 1;
                            format!("{}. ", *n - 1)
                        }
                        _ if how.shape => "• ".to_string(),
                        _ => String::new(),
                    };
                    w.write(&if how.shape { format!("{inset}{mark}") } else { mark });
                }
                Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => w.links.push((dest_url.to_string(), w.line.len())),
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::HtmlBlock => {
                    if w.lists.is_empty() {
                        w.blank();
                    } else {
                        w.flush();
                    }
                }
                TagEnd::BlockQuote(_) => {
                    w.flush();
                    while w.lines.last().is_some_and(|last| last.trim_end() == w.prefix().trim_end()) {
                        w.lines.pop();
                    }
                    w.quote = w.quote.saturating_sub(1);
                    w.blank();
                }
                TagEnd::CodeBlock => {
                    w.code = false;
                    w.blank();
                }
                TagEnd::Item => w.flush(),
                TagEnd::List(_) => {
                    w.lists.pop();
                    if w.lists.is_empty() {
                        w.blank();
                    }
                }
                TagEnd::TableCell => {
                    let cell = std::mem::take(&mut w.line);
                    w.cells.push(cell.trim().to_string());
                    w.begun = false;
                }
                TagEnd::TableHead | TagEnd::TableRow => {
                    let row = std::mem::take(&mut w.cells).join(if how.shape { "  │  " } else { " " });
                    w.write(&row);
                    w.flush();
                }
                TagEnd::Table => w.blank(),
                TagEnd::Link | TagEnd::Image => {
                    if let Some((address, from)) = w.links.pop() {
                        let words = w.line.get(from..).unwrap_or("").to_string();
                        if how.addresses && !address.is_empty() && words != address && words != address.trim_start_matches("mailto:") {
                            w.write(&format!(" ({address})"));
                        }
                    }
                }
                _ => {}
            },
            Event::Text(text) if w.code => {
                for line in text.lines() {
                    w.write(&if how.shape { format!("    {line}") } else { line.to_string() });
                    w.flush();
                }
            }
            // (Raw HTML is the characters it is.)
            Event::Text(text) | Event::Code(text) | Event::Html(text) | Event::InlineHtml(text) | Event::InlineMath(text) | Event::DisplayMath(text) => {
                let mut parts = text.split('\n');
                if let Some(first) = parts.next() {
                    w.write(first);
                }
                for more in parts {
                    w.flush();
                    if !more.is_empty() {
                        w.write(more);
                    }
                }
            }
            Event::FootnoteReference(name) => w.write(&format!("[^{name}]")),
            // A line end inside a paragraph is a line end: how people write mail.
            Event::SoftBreak | Event::HardBreak => w.flush(),
            Event::Rule => {
                w.flush();
                if how.shape {
                    w.lines.push(format!("{}────────", w.prefix()));
                }
                w.blank();
            }
            Event::TaskListMarker(done) => w.write(if done { "☑ " } else { "☐ " }),
        }
    }
    w.flush();
    while w.lines.last().is_some_and(|last| last.is_empty()) {
        w.lines.pop();
    }
    w.lines
}

/// For a terminal: the same lines, the marks taken away, a link with its address.
pub fn readable(text: &str) -> String {
    walk(text, How { shape: true, addresses: true, quotes: true }).join("\n")
}

fn words(text: &str, quotes: bool) -> String {
    walk(text, How { shape: false, addresses: false, quotes }).iter().flat_map(|line| line.split_whitespace()).collect::<Vec<_>>().join(" ")
}

/// One run of words: what the person wrote (not what they quoted), with
/// no marks and no addresses. For a snippet and for search.
pub fn plain(text: &str) -> String {
    words(text, false)
}

/// As [`plain`], with what was quoted too: everything a search may find.
pub fn searchable(text: &str) -> String {
    words(text, true).replace("> ", "")
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# Lunch\n\nAre you **free** at *noon* on ~~Thursday~~ _Friday_? See [the menu](https://example.org/menu) or <https://example.org/>.\n\n- soup\n- `snake_case` bread\n\n1. first\n2. second\n\n---\n\n| Dish | Price |\n| --- | --- |\n| Soup | **4** |\n\n```\nlet x = **not bold**;\n```\n\n> On Monday, bob wrote:\n> > earlier *words*\n> see you";

    #[test]
    fn a_terminal_reads_the_shape_without_the_marks() {
        assert_eq!(
            readable(TEXT),
            "Lunch\n\nAre you free at noon on Thursday Friday? See the menu (https://example.org/menu) or https://example.org/.\n\n• soup\n• snake_case bread\n\n1. first\n2. second\n\n────────\n\nDish  │  Price\nSoup  │  4\n\n    let x = **not bold**;\n\n> On Monday, bob wrote:\n>\n> > earlier words\n> > see you"
        );
    }

    #[test]
    fn a_snippet_is_plain_words_and_a_search_finds_words_not_marks() {
        assert_eq!(plain(TEXT), "Lunch Are you free at noon on Thursday Friday? See the menu or https://example.org/. soup snake_case bread 1. first 2. second Dish Price Soup 4 let x = **not bold**;");
        let found = searchable(TEXT);
        assert!(found.contains("earlier words") && found.contains("see you") && found.contains("free at noon"));
        assert!(!found.contains("example.org/menu") && !found.contains("~~") && !found.contains('#') && !found.contains('|'));
        // Text that is not Markdown is what it was.
        assert_eq!(plain("2 * 3 * 4 = 24, and a_b is a name"), "2 * 3 * 4 = 24, and a_b is a name");
        assert_eq!(readable("Dear Bob,\nthanks.\n\n-- \nDana"), "Dear Bob,\nthanks.\n\n--\nDana");
        // An underline makes no heading: a signature typed with no blank line above stays the letter's lines.
        assert_eq!(readable("Dear Bob,\nthanks.\n-- \nDana"), "Dear Bob,\nthanks.\n--\nDana");
        assert_eq!(readable("Totals\n===\nnext"), "Totals\n===\nnext");
        assert_eq!(readable("above\n---\nbelow"), "above\n\n────────\n\nbelow");
        assert_eq!(readable("```\nx\n--\n```"), "    x\n    --");
        assert_eq!(plain("thanks.\n-- \nDana"), "thanks. -- Dana");
        // Raw HTML is the characters it is.
        assert_eq!(plain("a <b>bold</b> <script>x()</script>"), "a <b>bold</b> <script>x()</script>");
        assert_eq!(readable("[not a link] and (this) too"), "[not a link] and (this) too");
    }
}
