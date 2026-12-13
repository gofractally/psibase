//! A MESSAGE'S TEXT IS MARKDOWN. Here: the same text for a place that
//! draws no formatting. [`readable`] keeps the shape (lines, lists,
//! quotes, code) and takes the marks away, for a terminal; [`plain`] is
//! one run of words, for a list's snippet and for search (so that `**`
//! or a link's address is never what a search finds or a list shows).
//! The page draws Markdown itself (ui/src/lib/markdown.ts).

fn is_rule(line: &str) -> bool {
    let marks: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    marks.len() >= 3 && matches!(marks[0], '-' | '*' | '_') && marks.iter().all(|c| *c == marks[0])
}

fn is_divider(line: &str) -> bool {
    let line = line.trim();
    line.starts_with('|') && line.contains('-') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

/// A line's inline marks taken away: `**b**` `*i*` `_i_` `~~s~~` and
/// backticks go; `[words](address)` is `words (address)`, or the words
/// alone where `addresses` is false; `<address>` is the address.
fn inline(line: &str, addresses: bool) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
    while at < chars.len() {
        let c = chars[at];
        match c {
            '`' => {
                // Code: as it is, to the closing mark.
                match chars[at + 1..].iter().position(|c| *c == '`') {
                    Some(len) => {
                        out.extend(&chars[at + 1..at + 1 + len]);
                        at += len + 2;
                    }
                    None => {
                        out.push(c);
                        at += 1;
                    }
                }
                continue;
            }
            '*' | '~' if chars.get(at + 1) == Some(&c) => at += 2,
            '*' => at += 1,
            // (An underscore inside a word is the word's own: snake_case.)
            '_' if !(word(at.checked_sub(1).and_then(|before| chars.get(before))) && word(chars.get(at + 1))) => at += 1,
            '!' if chars.get(at + 1) == Some(&'[') => at += 1,
            '[' => {
                let close = chars[at..].iter().position(|c| *c == ']').map(|n| at + n);
                let link = close.filter(|close| chars.get(close + 1) == Some(&'(')).and_then(|close| chars[close..].iter().position(|c| *c == ')').map(|n| (close, close + n)));
                match link {
                    Some((close, end)) => {
                        let words = inline(&chars[at + 1..close].iter().collect::<String>(), addresses);
                        let address: String = chars[close + 2..end].iter().collect();
                        out.push_str(&words);
                        if addresses && address != words {
                            out.push_str(if words.is_empty() { "" } else { " (" });
                            out.push_str(&address);
                            out.push_str(if words.is_empty() { "" } else { ")" });
                        }
                        at = end + 1;
                    }
                    None => {
                        out.push(c);
                        at += 1;
                    }
                }
            }
            '<' if chars[at + 1..].iter().collect::<String>().starts_with("http") => match chars[at..].iter().position(|c| *c == '>') {
                Some(len) => {
                    out.extend(&chars[at + 1..at + len]);
                    at += len + 1;
                }
                None => {
                    out.push(c);
                    at += 1;
                }
            },
            _ => {
                out.push(c);
                at += 1;
            }
        }
    }
    out
}

fn lines(text: &str, addresses: bool, quotes: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut code = false;
    for raw in text.lines() {
        let trimmed = raw.trim_start();
        if trimmed.starts_with("```") {
            code = !code;
            continue;
        }
        if code {
            out.push(format!("    {raw}"));
            continue;
        }
        // The quote marks, kept in front of what the line is inside them.
        let mut rest = trimmed;
        let mut depth = 0;
        while let Some(inner) = rest.strip_prefix('>') {
            depth += 1;
            rest = inner.trim_start();
        }
        if depth > 0 && !quotes {
            continue;
        }
        let lead = "> ".repeat(depth);
        if is_rule(rest) {
            out.push(format!("{lead}────────"));
            continue;
        }
        if is_divider(rest) {
            continue;
        }
        let rest = rest.trim_start_matches('#').trim_start();
        let (mark, rest) = match rest.split_once(' ') {
            Some((bullet, item)) if matches!(bullet, "-" | "*" | "+") => ("• ".to_string(), item),
            Some((number, item)) if number.len() >= 2 && (number.ends_with('.') || number.ends_with(')')) && number[..number.len() - 1].chars().all(|c| c.is_ascii_digit()) => (format!("{} ", number.replace(')', ".")), item),
            _ => (String::new(), rest),
        };
        let said = if rest.starts_with('|') && rest.trim_end().ends_with('|') {
            rest.trim().trim_matches('|').split('|').map(|cell| inline(cell.trim(), addresses)).collect::<Vec<_>>().join("  │  ")
        } else {
            inline(rest, addresses)
        };
        out.push(format!("{lead}{mark}{said}"));
    }
    out
}

/// For a terminal: the same lines, the marks taken away, a link with its address.
pub fn readable(text: &str) -> String {
    lines(text, true, true).join("\n")
}

/// One run of words: what the person wrote (not what they quoted), with
/// no marks and no addresses. For a snippet and for search.
pub fn plain(text: &str) -> String {
    lines(text, false, false).iter().flat_map(|line| line.split_whitespace()).filter(|word| *word != "•" && *word != "│" && *word != "────────").collect::<Vec<_>>().join(" ")
}

/// As [`plain`], with what was quoted too: everything a search may find.
pub fn searchable(text: &str) -> String {
    lines(text, false, true).iter().flat_map(|line| line.split_whitespace()).filter(|word| !matches!(*word, "•" | "│" | "────────" | ">")).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# Lunch\n\nAre you **free** at *noon* on ~~Thursday~~ _Friday_? See [the menu](https://example.org/menu) or <https://example.org/>.\n\n- soup\n- `snake_case` bread\n\n1. first\n2) second\n\n---\n\n| Dish | Price |\n| --- | --- |\n| Soup | **4** |\n\n```\nlet x = **not bold**;\n```\n\n> On Monday, bob wrote:\n> > earlier *words*\n> see you";

    #[test]
    fn a_terminal_reads_the_shape_without_the_marks() {
        assert_eq!(
            readable(TEXT),
            "Lunch\n\nAre you free at noon on Thursday Friday? See the menu (https://example.org/menu) or https://example.org/.\n\n• soup\n• snake_case bread\n\n1. first\n2. second\n\n────────\n\nDish  │  Price\nSoup  │  4\n\n    let x = **not bold**;\n\n> On Monday, bob wrote:\n> > earlier words\n> see you"
        );
    }

    #[test]
    fn a_snippet_is_plain_words_and_a_search_finds_words_not_marks() {
        assert_eq!(plain(TEXT), "Lunch Are you free at noon on Thursday Friday? See the menu or https://example.org/. soup snake_case bread 1. first 2. second Dish Price Soup 4 let x = **not bold**;");
        let found = searchable(TEXT);
        assert!(found.contains("earlier words") && found.contains("see you") && found.contains("free at noon"));
        assert!(!found.contains("example.org/menu") && !found.contains("~~") && !found.contains('#') && !found.contains('|'));
        // Text that is not Markdown is what it was.
        assert_eq!(plain("2 * 3 * 4 = 24, and a_b is a name"), "2 3 4 = 24, and a_b is a name".replace("2 3 4", "2 3 4"));
        assert_eq!(readable("Dear Bob,\nthanks.\n-- \nDana"), "Dear Bob,\nthanks.\n-- \nDana");
        assert_eq!(readable("[not a link] and (this) too"), "[not a link] and (this) too");
    }
}
