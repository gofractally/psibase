//! What a service says an action means, as text for a terminal.
//!
//! ONE DESCRIPTION, ONE STORED STRING. A service's plugin describes its
//! action once, and what is kept is what the allow-list let through: text,
//! lists and tables in a handful of tags, with five class names and no
//! other attribute (Home: `ui/src/settings/describe.ts`, `TAGS` and
//! `CLASSES`). The web shows that string in a frame that can do nothing.
//! A terminal shows its TEXT, read here: a line for each paragraph, list
//! item and table row, a row's cells two spaces apart.
//!
//! WHAT THIS IS NOT. It is not the allow-list: that is the supervisor's,
//! and it is to be an established sanitiser. This reads what the
//! allow-list WROTE, and it trusts none of it: the string is taken apart
//! by html5ever's tokenizer (the workspace has it already, for mdbook),
//! never by hand, and whatever is not the allow-list's own writing (another
//! tag, another attribute, a comment, a tag left open, a table in a table)
//! is refused WHOLE, with no line of it shown: the screen then says to read
//! it in Home. Nothing here guesses what an unknown part meant.
//!
//! WHAT REACHES THE TERMINAL. Words. No tag as text, no control character
//! (an escape above all), no character that turns the reading order round
//! or hides. Two spaces in a row are a cell's edge and nothing else: the
//! service's own spaces, however many and of whatever kind, are one.
//!
//! The three things the frame's own sheet writes for a class are written
//! here too, or the two would read differently: "@" before an `account`,
//! quotation marks round a `memo`, and "! " before each line of a `warn`.

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use std::cell::RefCell;

/// The longest string read: more than the 8 KiB the allow-list is given can become.
pub const MOST: usize = 64 * 1024;

/// What stands between two cells of a row.
pub const CELL_EDGE: &str = "  ";

/// The class names the allow-list keeps.
const CLASSES: [&str; 5] = ["amount", "account", "memo", "warn", "table"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Starts and ends a line.
    Block,
    /// Changes nothing but what its class writes.
    Inline,
    /// A list, numbered or not.
    List(bool),
    Item,
    Row,
    Cell,
    Break,
}

/// The tags the allow-list keeps, and what each is to a reader of text.
fn kind(tag: &str) -> Option<Kind> {
    Some(match tag {
        "div" | "p" | "table" | "tbody" | "thead" => Kind::Block,
        "ul" => Kind::List(false),
        "ol" => Kind::List(true),
        "li" => Kind::Item,
        "tr" => Kind::Row,
        "td" | "th" => Kind::Cell,
        "br" => Kind::Break,
        "span" | "b" | "i" | "em" | "strong" | "small" | "code" => Kind::Inline,
        _ => return None,
    })
}

/// A character that is not seen and changes how the others are: the marks
/// and overrides of reading order, the joiners and other zero-width ones,
/// the soft hyphen, the language tags.
fn hidden(c: char) -> bool {
    matches!(c,
        '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

/// Text as it may be shown: every kind of space is a space, and what must
/// never reach a terminal is gone.
fn shown(text: &str) -> String {
    text.chars()
        .filter_map(|c| match c {
            c if c.is_whitespace() => Some(' '),
            c if c.is_control() || hidden(c) => None,
            c => Some(c),
        })
        .collect()
}

/// One line's words with one space between them.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct Open {
    tag: String,
    kind: Kind,
    memo: bool,
    warn: bool,
}

#[derive(Default)]
struct Reader {
    lines: Vec<String>,
    /// The line being read, outside a table's cell.
    line: String,
    /// What a list item's first line begins with.
    lead: Option<String>,
    open: Vec<Open>,
    /// The lists that are open: the next number of a numbered one.
    lists: Vec<Option<u32>>,
    row: Option<Vec<String>>,
    cell: Option<String>,
    wrong: Option<&'static str>,
}

const NOT_ITS_WRITING: &str = "it has a part the allow-list does not write";
const NOT_CLOSED: &str = "a part of it is opened and not closed, or closed and not opened";
const TABLE_IN_TABLE: &str = "it has a table inside a table, or a cell outside a row";

impl Reader {
    fn put(&mut self, text: &str) {
        match &mut self.cell {
            Some(cell) => cell.push_str(text),
            None => self.line.push_str(text),
        }
    }
    /// The line ends here. (In a cell nothing ends: a row is one line.)
    fn end_line(&mut self) {
        if let Some(cell) = &mut self.cell {
            cell.push(' ');
            return;
        }
        let text = one_line(&std::mem::take(&mut self.line));
        if !text.is_empty() {
            self.push(text);
        }
    }
    fn push(&mut self, text: String) {
        let lead = self
            .lead
            .take()
            .unwrap_or_else(|| "  ".repeat(self.lists.len()));
        let warn = if self.open.iter().any(|open| open.warn) {
            "! "
        } else {
            ""
        };
        self.lines.push(format!("{lead}{warn}{text}"));
    }
    fn start(&mut self, tag: &Tag) -> Result<(), &'static str> {
        let name = tag.name.to_string();
        let kind = kind(&name).ok_or(NOT_ITS_WRITING)?;
        let mut classes: Vec<String> = Vec::new();
        for attr in &tag.attrs {
            if &*attr.name.local != "class" {
                return Err(NOT_ITS_WRITING);
            }
            classes.extend(attr.value.split_whitespace().map(str::to_string));
        }
        if classes
            .iter()
            .any(|class| !CLASSES.contains(&class.as_str()))
            || (tag.self_closing && kind != Kind::Break)
        {
            return Err(NOT_ITS_WRITING);
        }
        let has = |class: &str| classes.iter().any(|c| c == class);
        let (memo, warn, account) = (has("memo"), has("warn"), has("account"));
        match kind {
            Kind::Break => {
                self.end_line();
                return Ok(());
            }
            Kind::Inline => {}
            Kind::Block => self.end_line(),
            Kind::List(numbered) => {
                self.end_line();
                if self.cell.is_none() {
                    self.lists.push(numbered.then_some(1));
                }
            }
            Kind::Item => {
                self.end_line();
                if self.cell.is_none() {
                    let depth = self.lists.len().saturating_sub(1);
                    let mark = match self.lists.last_mut() {
                        Some(Some(n)) => {
                            *n += 1;
                            format!("{}. ", *n - 1)
                        }
                        _ => "- ".to_string(),
                    };
                    self.lead = Some(format!("{}{mark}", "  ".repeat(depth)));
                }
            }
            Kind::Row => {
                if self.row.is_some() || self.cell.is_some() {
                    return Err(TABLE_IN_TABLE);
                }
                self.end_line();
                self.row = Some(Vec::new());
            }
            Kind::Cell => {
                if self.row.is_none() || self.cell.is_some() {
                    return Err(TABLE_IN_TABLE);
                }
                self.cell = Some(String::new());
            }
        }
        if warn {
            self.end_line();
        }
        self.open.push(Open {
            tag: name,
            kind,
            memo,
            warn,
        });
        if account {
            self.put("@");
        }
        if memo {
            self.put("\u{201c}");
        }
        Ok(())
    }
    fn end(&mut self, tag: &Tag) -> Result<(), &'static str> {
        if self.open.last().map(|open| open.tag.as_str()) != Some(&*tag.name) {
            return Err(NOT_CLOSED);
        }
        let (kind, memo, warn) = {
            let open = self.open.last().expect("looked at just above");
            (open.kind, open.memo, open.warn)
        };
        if memo {
            self.put("\u{201d}");
        }
        // (A warning's last line ends while the warning is still open: it is marked as one.)
        if warn {
            self.end_line();
        }
        match kind {
            Kind::Inline | Kind::Break => {}
            Kind::Block | Kind::Item => self.end_line(),
            Kind::List(_) => {
                self.end_line();
                if self.cell.is_none() {
                    self.lists.pop();
                }
            }
            Kind::Cell => {
                let cell = one_line(&self.cell.take().unwrap_or_default());
                self.row.get_or_insert_with(Vec::new).push(cell);
            }
            Kind::Row => {
                self.end_line();
                let cells = self.row.take().unwrap_or_default();
                if cells.iter().any(|cell| !cell.is_empty()) {
                    let row = cells.join(CELL_EDGE);
                    self.open.pop();
                    self.push(row.trim_end().to_string());
                    return Ok(());
                }
            }
        }
        self.open.pop();
        Ok(())
    }
    fn token(&mut self, token: Token) -> Result<(), &'static str> {
        match token {
            Token::CharacterTokens(text) => self.put(&shown(&text)),
            Token::TagToken(tag) if tag.kind == TagKind::StartTag => self.start(&tag)?,
            Token::TagToken(tag) => self.end(&tag)?,
            Token::EOFToken => {
                if !self.open.is_empty() {
                    return Err(NOT_CLOSED);
                }
                self.end_line();
            }
            Token::DoctypeToken(_)
            | Token::CommentToken(_)
            | Token::NullCharacterToken
            | Token::ParseError(_) => return Err(NOT_ITS_WRITING),
        }
        Ok(())
    }
}

struct Sink(RefCell<Reader>);

impl TokenSink for Sink {
    type Handle = ();
    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        let mut reader = self.0.borrow_mut();
        if reader.wrong.is_none() {
            if let Err(why) = reader.token(token) {
                reader.wrong = Some(why);
            }
        }
        TokenSinkResult::Continue
    }
}

/// The text of a description the allow-list wrote: its lines, or why it
/// is not shown (in words that end "…: read it in Home").
pub fn text(clean: &str) -> Result<Vec<String>, &'static str> {
    if clean.len() > MOST {
        return Err("it is too long for a terminal");
    }
    let tokenizer = Tokenizer::new(Sink(RefCell::default()), TokenizerOpts::default());
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(clean));
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    let reader = tokenizer.sink.0.into_inner();
    match reader.wrong {
        Some(why) => Err(why),
        None => Ok(reader.lines),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing that must not reach a terminal is in these lines.
    fn fit_for_a_terminal(lines: &[String]) -> bool {
        lines
            .iter()
            .all(|line| !line.chars().any(|c| c.is_control() || hidden(c)))
    }

    // FAULT CAUGHT: MARKUP SHOWN AS WORDS, or a part the allow-list never
    // writes read as if it were harmless: a tag's own letters on the
    // screen ("<b>"), a link's or a script's inside shown as the service's
    // text, an attribute passed over, a comment's words shown.
    // Shown failing: with an unknown tag read as an inline one (the link
    // and the script then come out as words).
    #[test]
    fn tags_are_never_words_and_what_the_allow_list_does_not_write_is_refused_whole() {
        assert_eq!(
            text(
                r#"<p>Send <b>2.0000</b> <span class="amount">PSI</span> to <span class="account">bob</span></p><div><small>for <span class="memo">lunch</span></small></div>"#
            ),
            Ok(vec![
                "Send 2.0000 PSI to @bob".to_string(),
                "for \u{201c}lunch\u{201d}".to_string()
            ])
        );
        // (What the allow-list ESCAPED is the service's own text, and is shown as text: it is no tag.)
        assert_eq!(
            text("<p>a &lt;b&gt; c &amp; d</p>"),
            Ok(vec!["a <b> c & d".to_string()])
        );
        for not_its in [
            r#"<p>Pay <a href="https://evil.example">here</a></p>"#,
            "<p>x</p><script>alert(1)</script>",
            "<style>p{}</style>",
            r#"<p style="color:red">x</p>"#,
            r#"<p onclick="x()">x</p>"#,
            r#"<p class="amount evil">x</p>"#,
            "<p>x<!-- and a comment --></p>",
            "<!doctype html><p>x</p>",
            "<img src=x>",
            "<p>open",
            "closed</p>",
            "<b><i>crossed</b></i>",
            "<div/>",
            "<td>a cell of no row</td>",
            "<table><tr><td><table><tr><td>x</td></tr></table></td></tr></table>",
        ] {
            assert!(text(not_its).is_err(), "{not_its}: {:?}", text(not_its));
        }
    }

    // FAULT CAUGHT: A CELL'S EDGE LOST OR FORGED. Two cells run together
    // with one space (the amount then reads as part of its label); a row's
    // cells on lines of their own, or two rows on one line; and a service
    // writing two spaces (or two no-break spaces, or a line break) inside
    // a cell so that one cell reads as two.
    // Shown failing: with cells joined by one space; and with a cell's own
    // spaces left as the service wrote them.
    #[test]
    fn a_rows_cells_are_two_spaces_apart_and_nothing_else_is() {
        assert_eq!(
            text(
                r#"<table class="table"><tbody><tr><th>Token</th><td>PSI</td></tr> <tr><td>Amount</td><td><b>2.0000</b></td><td>now</td></tr></tbody></table>"#
            ),
            Ok(vec![
                "Token  PSI".to_string(),
                "Amount  2.0000  now".to_string()
            ])
        );
        let forged = text("<table><tr><td>To   bob &nbsp;&nbsp; and<br>carol<p>too</p></td><td>x</td></tr></table>").unwrap();
        assert_eq!(forged, ["To bob and carol too  x"]);
        // (Outside a table too, a service's spaces are one: no line of plain words has a cell's edge in it.)
        assert_eq!(
            text("<p>a  \u{a0}\u{a0} b\n\n\tc</p>"),
            Ok(vec!["a b c".to_string()])
        );
    }

    // FAULT CAUGHT: SOMETHING THAT DRIVES THE TERMINAL REACHING IT from a
    // service's words: an escape sequence (colour, the cursor moved, the
    // title set, the screen cleared), a bell, a carriage return that lets
    // one text overwrite another, the 8-bit CSI, and the characters that
    // turn the reading order round ("bob" shown where "evil" is paid) or
    // hide. Written plainly and as character references: each is either
    // gone, or the description is refused; none is shown.
    // Shown failing: with `shown` passing every character that is no space.
    #[test]
    fn nothing_that_drives_a_terminal_or_turns_the_reading_round_comes_through() {
        assert_eq!(
            text("<p>Pay \u{1b}[31m\u{1b}]0;title\u{7}bob\r\u{9b}2J \u{202e}live\u{202c} \u{2066}x\u{2069}\u{200b}\u{feff}</p>"),
            Ok(vec!["Pay [31m]0;titlebob 2J live x".to_string()])
        );
        for sneaked in [
            "<p>a&#27;[2Jb</p>",
            "<p>a&#x1b;[2Jb</p>",
            "<p>a&#x9b;2Jb</p>",
            "<p>a&#x202e;b</p>",
            "<p>a&#8238;b&#13;c&#7;</p>",
            "<p>a&#0;b</p>",
            "<table><tr><td>a\u{1b}[1m</td><td>\u{202e}b</td></tr></table>",
            "<ul><li>\u{1b}c</li></ul>",
        ] {
            match text(sneaked) {
                Ok(lines) => assert!(fit_for_a_terminal(&lines), "{sneaked:?}: {lines:?}"),
                Err(_) => {}
            }
        }
        // (Not every one of those may be refused, or the test above would say nothing of the references.)
        assert!(text("<p>a&#x202e;b</p>").is_ok_and(|lines| lines == ["ab"]));
    }

    // FAULT CAUGHT: a list read as one run of words, its numbers not
    // counted, an inner list's items standing as the outer's, and a
    // warning's lines unmarked (the one thing a service flags as a warning
    // reading like any other line).
    // Shown failing: with the number of a numbered list never moved on.
    #[test]
    fn lists_are_a_line_an_item_and_a_warning_is_marked_on_each_of_its_lines() {
        assert_eq!(
            text(
                r#"<ol><li>first</li><li>second<ul><li>inner</li></ul></li><li>third<br>and more</li></ol><div class="warn">This cannot be undone.<br>Not by anyone.</div><p>after</p>"#
            ),
            Ok([
                "1. first",
                "2. second",
                "  - inner",
                "3. third",
                "  and more",
                "! This cannot be undone.",
                "! Not by anyone.",
                "after"
            ]
            .map(str::to_string)
            .to_vec())
        );
    }
}
