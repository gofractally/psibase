//! A post's text (Markdown) as HTML a page may put into its document.
//!
//! The text is somebody else's. It is read by `pulldown-cmark` (CommonMark)
//! and what comes out is cleaned by `ammonia`, which keeps the few elements
//! and attributes named in [`cleaner`] and nothing else: neither is written
//! here. What IS decided here is the small set a post may use, between the
//! two:
//!
//! - HTML IN THE TEXT IS TEXT. A `<` somebody typed is drawn as they typed
//!   it; no element of theirs reaches the page.
//! - A LINK leads to an `http` or `https` address, whole, or it is no link
//!   (its words stay). Every link opens apart from the page and tells the
//!   other side nothing (`rel="noopener noreferrer nofollow"`).
//! - NO PICTURE is fetched: `![words](address)` is a link with those words.
//! - A line break in a paragraph is a line break, as it was typed.
//! - `@name` IS AN ACCOUNT ONLY WHERE THE POST CARRIES IT (`mentions`: what
//!   the composer inserted and the chain checked). No other `@word` is
//!   looked for: text cannot make itself look like an account.
//! - A QUOTE ([`quote`]) is a block quote whose first line is one link to a
//!   post of the same topic. WHO SAID IT IS NOT READ FROM THE TEXT: the
//!   name over the quote is the author of the post the link leads to, as
//!   the caller knows it (`authors`); where the caller does not know, the
//!   quote names the post's number and nobody.

use ammonia::{Builder, UrlRelative};
use pulldown_cmark::{html, CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::collections::{HashMap, HashSet};

/// What is known of the topic a text is drawn in.
#[derive(Debug, Clone, Default)]
pub struct Topic<'a> {
    /// The address of the topic's posts, to which a post's number is added
    /// (`https://home.<network>/@forum/c/<slug>/t/<topic>/`); empty: no
    /// link is a quote's.
    pub link: &'a str,
    /// The author of each post the caller has: its number, its account.
    pub authors: &'a [(u16, String)],
}

/// How deep block quotes and lists nest, one in another: what is nested
/// deeper is drawn in the one around it.
pub const MAX_DEPTH: usize = 6;

/// Text inside an element or a quoted attribute.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// An address a link may have: http or https, whole, and nothing else.
pub fn safe_href(href: &str) -> bool {
    let lower = href.to_ascii_lowercase();
    let rest = match lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    {
        Some(rest) => rest,
        None => return false,
    };
    !rest.is_empty()
        && !href
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "<>\"'`".contains(c))
        && ammonia::Url::parse(href)
            .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
}

/// A name as an account is drawn.
fn account(name: &str) -> String {
    let name = escape(name);
    format!(r#"<span class="account" data-account="{name}">@{name}</span>"#)
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `text` with each `@name` of `mentions` as an account: the whole name
/// only (not after a letter, a digit, `_`, `.` or `-`; not before a letter,
/// a digit, `_` or `-`), the longest name first.
fn with_mentions<'a>(text: &str, mentions: &[&str], out: &mut Vec<Event<'a>>) {
    let mut plain = String::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let before = text[..at].chars().next_back();
        let found = rest
            .strip_prefix('@')
            .filter(|_| !before.is_some_and(|c| is_word(c) || c == '.' || c == '-'))
            .and_then(|after| {
                mentions.iter().find(|name| {
                    after.strip_prefix(**name).is_some_and(|tail| {
                        !tail.chars().next().is_some_and(|c| is_word(c) || c == '-')
                    })
                })
            });
        match found {
            Some(name) => {
                if !plain.is_empty() {
                    out.push(Event::Text(std::mem::take(&mut plain).into()));
                }
                out.push(Event::InlineHtml(account(name).into()));
                at += 1 + name.len();
            }
            None => {
                let ch = rest.chars().next().unwrap();
                plain.push(ch);
                at += ch.len_utf8();
            }
        }
    }
    if !plain.is_empty() {
        out.push(Event::Text(plain.into()));
    }
}

/// The number of the post of this topic `dest` leads to, if it is one.
fn quoted_post(dest: &str, topic: &Topic) -> Option<u16> {
    if topic.link.is_empty() {
        return None;
    }
    let number = dest.strip_prefix(topic.link)?;
    if number.is_empty() || number.len() > 5 || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    number.parse().ok().filter(|n| *n >= 1)
}

/// Where a quote's first line ends, if the block quote that starts at
/// `events[at]` is a quote: the index after the link, and the post.
fn quote_head(events: &[Event], at: usize, topic: &Topic) -> Option<(usize, u16, String)> {
    let Some(Event::Start(Tag::Paragraph)) = events.get(at + 1) else {
        return None;
    };
    let Some(Event::Start(Tag::Link { dest_url, .. })) = events.get(at + 2) else {
        return None;
    };
    let post = quoted_post(dest_url, topic)?;
    let end = (at + 3..events.len()).find(|i| matches!(events[*i], Event::End(TagEnd::Link)))?;
    // The link is the whole of the first line.
    match events.get(end + 1) {
        Some(Event::End(TagEnd::Paragraph) | Event::SoftBreak | Event::HardBreak) => {
            Some((end + 1, post, dest_url.to_string()))
        }
        _ => None,
    }
}

fn heading(level: HeadingLevel) -> (&'static str, u8) {
    // (The page's own headings are h1 and h2: a post's begin under them.)
    match level {
        HeadingLevel::H1 => ("h3", 1),
        HeadingLevel::H2 => ("h3", 2),
        HeadingLevel::H3 => ("h4", 3),
        HeadingLevel::H4 => ("h5", 4),
        HeadingLevel::H5 => ("h6", 5),
        HeadingLevel::H6 => ("h6", 6),
    }
}

/// What `ammonia` lets through: the elements and attributes this file
/// writes, and nothing else. Whatever the lines above let slip is cut here.
fn cleaner() -> Builder<'static> {
    let set = |names: &[&'static str]| names.iter().copied().collect::<HashSet<_>>();
    let mut builder = Builder::empty();
    builder
        .tags(set(&[
            "p",
            "br",
            "strong",
            "em",
            "code",
            "pre",
            "a",
            "blockquote",
            "ul",
            "ol",
            "li",
            "h3",
            "h4",
            "h5",
            "h6",
            "span",
        ]))
        .clean_content_tags(set(&["script", "style"]))
        .tag_attributes(HashMap::from([
            ("a", set(&["href"])),
            ("ol", set(&["start"])),
            ("h3", set(&["data-level"])),
            ("h4", set(&["data-level"])),
            ("h5", set(&["data-level"])),
            ("h6", set(&["data-level"])),
            ("span", set(&["data-account"])),
        ]))
        .allowed_classes(HashMap::from([
            ("span", set(&["account"])),
            ("blockquote", set(&["quote"])),
            ("p", set(&["quote-by"])),
        ]))
        .url_schemes(set(&["http", "https"]))
        .url_relative(UrlRelative::Deny)
        .link_rel(Some("noopener noreferrer nofollow"))
        .set_tag_attribute_value("a", "target", "_blank")
        .strip_comments(true);
    builder
}

/// `text` as HTML for a page. `mentions`: the post's own; the only names
/// drawn as accounts in it.
pub fn render(text: &str, mentions: &[String], topic: &Topic) -> String {
    let mut names: Vec<&str> = mentions
        .iter()
        .map(String::as_str)
        .filter(|name| !name.is_empty())
        .collect();
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));

    // (No extension: no tables, no footnotes, no strikethrough.)
    let read: Vec<(Event, std::ops::Range<usize>)> = Parser::new_ext(text, Options::empty())
        .into_offset_iter()
        .collect();
    // A rule (`---`) is not among what a post may use: its own characters, as a paragraph.
    let mut events: Vec<Event> = Vec::with_capacity(read.len());
    for (event, range) in read {
        match event {
            Event::Rule => {
                events.push(Event::Start(Tag::Paragraph));
                events.push(Event::Text(CowStr::from(text[range].trim().to_string())));
                events.push(Event::End(TagEnd::Paragraph));
            }
            other => events.push(other),
        }
    }
    let events: Vec<Event> = pulldown_cmark::TextMergeStream::new(events.into_iter()).collect();

    let mut out: Vec<Event> = Vec::with_capacity(events.len() + 8);
    // Each open block quote: whether it is a quote of a post.
    let mut quotes: Vec<bool> = Vec::new();
    // Inside code, or a link's words: an `@name` there is not an account.
    let (mut in_code, mut in_link) = (0u32, 0u32);
    // The links that are none: their words stay, without the link.
    let mut dropped: Vec<bool> = Vec::new();
    // Each open block quote or list: whether it is drawn. One nested deeper
    // than [`MAX_DEPTH`] is not: its words stay, in the one around it.
    let mut nested: Vec<bool> = Vec::new();
    let mut at = 0;
    while at < events.len() {
        let event = events[at].clone();
        at += 1;
        match event {
            // ---- HTML somebody typed: text ----
            Event::Start(Tag::HtmlBlock) => out.push(Event::Start(Tag::Paragraph)),
            Event::End(TagEnd::HtmlBlock) => {
                if matches!(out.last(), Some(Event::HardBreak)) {
                    out.pop();
                }
                out.push(Event::End(TagEnd::Paragraph));
            }
            Event::Html(raw) => {
                for line in raw.lines() {
                    out.push(Event::Text(line.to_string().into()));
                    out.push(Event::HardBreak);
                }
            }
            Event::InlineHtml(raw) => out.push(Event::Text(raw)),
            // ---- a quote of a post ----
            Event::Start(Tag::BlockQuote(_)) if nested.len() >= MAX_DEPTH => nested.push(false),
            Event::Start(Tag::List(_)) if nested.len() >= MAX_DEPTH => nested.push(false),
            Event::Start(Tag::List(first)) => {
                nested.push(true);
                out.push(Event::Start(Tag::List(first)));
            }
            Event::End(TagEnd::List(ordered)) => {
                if nested.pop() == Some(true) {
                    out.push(Event::End(TagEnd::List(ordered)));
                }
            }
            Event::Start(Tag::Item) | Event::End(TagEnd::Item) if nested.last() == Some(&false) => {
                // (An item of a list that is not drawn: a line of its own.)
                if matches!(event, Event::End(_)) && !matches!(out.last(), Some(Event::HardBreak)) {
                    out.push(Event::HardBreak);
                }
            }
            Event::End(TagEnd::BlockQuote(_)) if nested.last() == Some(&false) => {
                nested.pop();
            }
            Event::Start(Tag::BlockQuote(_)) => match quote_head(&events, at - 1, topic) {
                Some((after, post, dest)) => {
                    nested.push(true);
                    quotes.push(true);
                    let who = topic
                        .authors
                        .iter()
                        .find(|(number, author)| *number == post && !author.is_empty())
                        .map(|(_, author)| format!("{} said:", account(author)))
                        .unwrap_or_else(|| format!("From post #{post}:"));
                    out.push(Event::Html(
                        format!(
                            r#"<blockquote class="quote"><p class="quote-by"><a href="{}">{who}</a></p>"#,
                            escape(&dest)
                        )
                        .into(),
                    ));
                    // What follows on the next line is the quote's own first paragraph.
                    match events[after] {
                        Event::End(TagEnd::Paragraph) => at = after + 1,
                        _ => {
                            out.push(Event::Start(Tag::Paragraph));
                            at = after + 1;
                        }
                    }
                }
                None => {
                    nested.push(true);
                    quotes.push(false);
                    out.push(Event::Start(Tag::BlockQuote(None)));
                }
            },
            Event::End(TagEnd::BlockQuote(kind)) => {
                nested.pop();
                match quotes.pop() {
                    Some(true) => out.push(Event::Html("</blockquote>\n".into())),
                    _ => out.push(Event::End(TagEnd::BlockQuote(kind))),
                }
            }
            // ---- headings, under the page's own ----
            Event::Start(Tag::Heading { level, .. }) => {
                let (tag, said) = heading(level);
                out.push(Event::Html(
                    format!(r#"<{tag} data-level="{said}">"#).into(),
                ));
            }
            Event::End(TagEnd::Heading(level)) => {
                out.push(Event::Html(format!("</{}>\n", heading(level).0).into()));
            }
            // ---- links; a picture is a link ----
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                id,
                ..
            })
            | Event::Start(Tag::Image {
                link_type,
                dest_url,
                id,
                ..
            }) => {
                let keep = safe_href(&dest_url);
                dropped.push(!keep);
                in_link += 1;
                if keep {
                    out.push(Event::Start(Tag::Link {
                        link_type,
                        dest_url,
                        title: CowStr::Borrowed(""),
                        id,
                    }));
                }
            }
            Event::End(TagEnd::Link) | Event::End(TagEnd::Image) => {
                in_link = in_link.saturating_sub(1);
                if dropped.pop() == Some(false) {
                    out.push(Event::End(TagEnd::Link));
                }
            }
            // ---- text ----
            Event::Start(Tag::CodeBlock(kind)) => {
                in_code += 1;
                out.push(Event::Start(Tag::CodeBlock(kind)));
            }
            Event::End(TagEnd::CodeBlock) => {
                in_code = in_code.saturating_sub(1);
                out.push(Event::End(TagEnd::CodeBlock));
            }
            Event::Text(words) if in_code == 0 && in_link == 0 && !names.is_empty() => {
                with_mentions(&words, &names, &mut out)
            }
            // A line break in a paragraph is a line break.
            Event::SoftBreak => out.push(Event::HardBreak),
            other => out.push(other),
        }
    }

    let mut written = String::with_capacity(text.len() * 3 / 2 + 64);
    html::push_html(&mut written, out.into_iter());
    cleaner().clean(&written).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "https://home.psibase.io/@forum/c/rust/t/12/";

    fn plain(text: &str) -> String {
        render(text, &[], &Topic::default())
    }
    fn with(text: &str, mentions: &[&str]) -> String {
        let mentions: Vec<String> = mentions.iter().map(|m| m.to_string()).collect();
        render(text, &mentions, &Topic::default())
    }
    fn in_topic(text: &str, authors: &[(u16, &str)]) -> String {
        let authors: Vec<(u16, String)> =
            authors.iter().map(|(n, a)| (*n, a.to_string())).collect();
        render(
            text,
            &[],
            &Topic {
                link: LINK,
                authors: &authors,
            },
        )
    }
    /// A quote's first line, as the page writes it (ui/src/lib/quote.ts).
    fn quote_first_line(author: &str, link: &str) -> String {
        format!("> [@{author} said:]({link})")
    }
    fn account(name: &str) -> String {
        format!(r#"<span class="account" data-account="{name}">@{name}</span>"#)
    }
    /// The elements of `html`, each as it is written between `<` and `>`.
    fn tags(html: &str) -> Vec<String> {
        html.split('<')
            .skip(1)
            .map(|tag| tag.split('>').next().unwrap_or("").to_ascii_lowercase())
            .collect()
    }
    /// No element, attribute or address that runs anything is in `html`.
    fn inert(html: &str) {
        const ALLOWED: [&str; 16] = [
            "p",
            "br",
            "strong",
            "em",
            "code",
            "pre",
            "a",
            "blockquote",
            "ul",
            "ol",
            "li",
            "h3",
            "h4",
            "h5",
            "h6",
            "span",
        ];
        for tag in tags(html) {
            let name = tag
                .trim_start_matches('/')
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or("");
            assert!(ALLOWED.contains(&name), "<{tag}> in {html}");
            for bad in [
                " on",
                "javascript:",
                "vbscript:",
                "data:",
                " style",
                " src",
                " id=",
                " name=",
            ] {
                assert!(!tag.contains(bad), "{bad:?} in <{tag}> of {html}");
            }
            if name == "a" && !tag.starts_with('/') {
                assert!(
                    tag.contains("rel=\"noopener noreferrer nofollow\"")
                        && tag.contains("target=\"_blank\""),
                    "<{tag}> in {html}"
                );
                if let Some(href) = tag.split("href=\"").nth(1) {
                    assert!(
                        href.starts_with("https://") || href.starts_with("http://"),
                        "<{tag}> in {html}"
                    );
                }
            }
        }
        assert!(!html.contains("<!--"), "{html}");
    }
    /// Every element of `html` that was opened is closed, in order: nothing
    /// after it can end up inside it.
    fn closed(html: &str) {
        let mut open: Vec<String> = Vec::new();
        for tag in tags(html) {
            let name = tag
                .trim_start_matches('/')
                .split(|c: char| c.is_whitespace())
                .next()
                .unwrap_or("")
                .to_string();
            if name == "br" {
                continue;
            }
            if tag.starts_with('/') {
                assert_eq!(open.pop(), Some(name), "{html}");
            } else {
                open.push(name);
            }
        }
        assert!(open.is_empty(), "left open: {open:?} in {html}");
    }

    // ------------------------------------------------ what a post may use

    #[test]
    fn paragraphs_and_line_breaks() {
        assert_eq!(
            plain("one\ntwo\n\nthree"),
            "<p>one<br>\ntwo</p>\n<p>three</p>\n"
        );
    }

    #[test]
    fn bold_italic_and_code() {
        assert_eq!(
            plain("**b** *i* _u_ `c*d*`"),
            "<p><strong>b</strong> <em>i</em> <em>u</em> <code>c*d*</code></p>\n"
        );
        assert_eq!(
            plain("members_only and reply_to, 2 * 3 * 4"),
            "<p>members_only and reply_to, 2 * 3 * 4</p>\n"
        );
    }

    #[test]
    fn fenced_code_is_as_it_was_typed() {
        assert_eq!(
            with("```\n<b>x</b> **no**\n@alice\n```", &["alice"]),
            "<pre><code>&lt;b&gt;x&lt;/b&gt; **no**\n@alice\n</code></pre>\n"
        );
        assert_eq!(
            plain("```\nnever closed"),
            "<pre><code>never closed</code></pre>\n"
        );
        // (The language named on a fence is not a class of the page's.)
        assert_eq!(
            plain("```rust\nfn x() {}\n```"),
            "<pre><code>fn x() {}\n</code></pre>\n"
        );
    }

    #[test]
    fn quotes_lists_and_headings() {
        assert_eq!(
            plain("> said\n> more"),
            "<blockquote>\n<p>said<br>\nmore</p>\n</blockquote>\n"
        );
        assert_eq!(plain("- a\n- b"), "<ul>\n<li>a</li>\n<li>b</li>\n</ul>\n");
        assert_eq!(plain("1. a\n2. b"), "<ol>\n<li>a</li>\n<li>b</li>\n</ol>\n");
        assert_eq!(
            plain("# Title\n## Sub\n### Third\n###### Sixth"),
            "<h3 data-level=\"1\">Title</h3>\n<h3 data-level=\"2\">Sub</h3>\n<h4 data-level=\"3\">Third</h4>\n<h6 data-level=\"6\">Sixth</h6>\n"
        );
        // A rule is not among them: its characters, as text.
        assert_eq!(plain("a\n\n***\n\nb"), "<p>a</p>\n<p>***</p>\n<p>b</p>\n");
        assert!(!plain("---").contains("<hr"));
    }

    #[test]
    fn links_are_http_and_https_only_and_open_apart() {
        assert_eq!(
            plain("[site](https://example.com/a?b=1)"),
            "<p><a href=\"https://example.com/a?b=1\" target=\"_blank\" rel=\"noopener noreferrer nofollow\">site</a></p>\n"
        );
        assert!(plain("[x](http://example.com)").contains("href=\"http://example.com\""));
        for bad in [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "java\tscript:alert(1)",
            "data:text/html,x",
            "//example.com",
            "/c/x",
            "vbscript:x",
            "https://",
            "mailto:a@b.example",
            "ftp://example.com/x",
            "https://a.example/\"onmouseover=\"x",
        ] {
            let out = plain(&format!("[words]({bad})"));
            assert!(!out.contains("<a"), "{bad}: {out}");
            assert!(!safe_href(bad), "{bad}");
            inert(&out);
        }
        // The words of a link that is none stay.
        assert_eq!(plain("[words](javascript:alert(1))"), "<p>words</p>\n");
        // A title is not kept; a picture is a link, and nothing is fetched.
        assert!(!plain("[x](https://a.example \"t\")").contains("title"));
        assert_eq!(
            plain("![a cat](https://a.example/cat.png)"),
            "<p><a href=\"https://a.example/cat.png\" target=\"_blank\" rel=\"noopener noreferrer nofollow\">a cat</a></p>\n"
        );
        // A bare address is not made a link.
        assert!(!plain("https://example.com").contains("<a"));
    }

    // ------------------------------------------------------ hostile text

    #[test]
    fn a_script_is_text() {
        let out = plain("<script>alert(1)</script>\n\nafter");
        inert(&out);
        assert!(
            out.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
            "{out}"
        );
        assert!(out.contains("<p>after</p>"), "{out}");
        let out = plain("before <script>alert(1)</script> after");
        inert(&out);
        assert!(
            out.contains("&lt;script&gt;alert(1)&lt;/script&gt; after"),
            "{out}"
        );
    }

    #[test]
    fn a_javascript_link_is_no_link() {
        for text in [
            "[x](javascript:alert(1))",
            "[x](JAVASCRIPT:alert(1))",
            "[x](&#106;avascript:alert(1))",
            "[x](<javascript:alert(1)>)",
            "<javascript:alert(1)>",
            "[x]: javascript:alert(1)\n\n[x]",
            "<a href=\"javascript:alert(1)\">x</a>",
            "[x](https://ok.example)\n<a href='javascript:alert(1)'>y</a>",
        ] {
            let out = plain(text);
            inert(&out);
            assert!(
                tags(&out).iter().all(|tag| !tag.contains("javascript")),
                "{text}: {out}"
            );
        }
    }

    #[test]
    fn an_onerror_attribute_is_text() {
        for text in [
            "<img src=x onerror=\"alert(1)\">",
            "hello <img src=x onerror=alert(1)> there",
            "<p onclick=\"alert(1)\">x</p>",
            "<a href=\"https://a.example\" onmouseover=\"alert(1)\">x</a>",
            "[x](https://a.example\" onmouseover=\"alert(1))",
            "<svg/onload=alert(1)>",
        ] {
            let out = plain(text);
            inert(&out);
        }
        assert!(plain("<img src=x onerror=\"alert(1)\">")
            .contains("&lt;img src=x onerror=\"alert(1)\"&gt;"));
    }

    #[test]
    fn a_raw_iframe_is_text() {
        for text in [
            "<iframe src=\"https://evil.example\"></iframe>",
            "text\n\n<iframe src=\"https://evil.example\">\n\nmore",
            "<object data=\"x\"></object><embed src=x>",
            "<form action=\"https://evil.example\"><input name=x></form>",
            "<style>body{display:none}</style>",
            "<base href=\"https://evil.example/\">",
            "<meta http-equiv=\"refresh\" content=\"0;url=https://evil.example\">",
        ] {
            let out = plain(text);
            inert(&out);
            assert!(out.contains("&lt;"), "{text}: {out}");
        }
    }

    #[test]
    fn an_unclosed_tag_swallows_nothing() {
        for open in [
            "<div>",
            "<b>",
            "<textarea>",
            "<title>",
            "<plaintext>",
            "<xmp>",
            "<!--",
            "<style>",
            "<script>",
            "<noscript>",
            "<![CDATA[",
            "<a href=\"https://a.example\">",
            "<pre>",
            "<svg><desc>",
        ] {
            let out = plain(&format!("{open}\nafter the tag\n\nA last paragraph."));
            inert(&out);
            // What follows is still there to read, and nothing is left open for
            // the rest of the page to fall into.
            assert!(out.contains("after the tag"), "{open}: {out}");
            assert!(out.contains("A last paragraph."), "{open}: {out}");
            closed(&out);
            // The same inside the other forms.
            for around in [
                "> {}\n\nafter",
                "- {}\n\nafter",
                "**{}** after",
                "# {}\n\nafter",
            ] {
                let out = plain(&around.replace("{}", open));
                inert(&out);
                closed(&out);
                assert!(out.contains("after"), "{open} in {around}: {out}");
            }
        }
    }

    #[test]
    fn no_html_gets_through_inside_the_other_forms() {
        for text in [
            "**<i>x</i>**",
            "> <i>x</i>",
            "- <i>x</i>",
            "# <i>x</i>",
            "`<i>x</i>`",
            "[<i>x</i>](https://a.example)",
            "```\n<i>x</i>\n```",
            "    <i>x</i>",
        ] {
            let out = plain(text);
            assert!(!out.contains("<i>"), "{text}: {out}");
            assert!(out.contains("&lt;i&gt;x&lt;/i&gt;"), "{text}: {out}");
        }
    }

    #[test]
    fn nothing_nests_deeper_than_the_page_can_draw() {
        let out = plain(&format!("{} deep", ">".repeat(50)));
        assert_eq!(out.matches("<blockquote>").count(), MAX_DEPTH, "{out}");
        assert!(out.contains("deep"), "{out}");
        closed(&out);
        let list: String = (0..40)
            .map(|n| format!("{}- item {n}\n", "  ".repeat(n)))
            .collect();
        let out = plain(&list);
        assert_eq!(out.matches("<ul>").count(), MAX_DEPTH, "{out}");
        assert!(out.contains("item 39"), "{out}");
        closed(&out);
        // Quotes and lists count together, and a quote of a post in them still closes.
        let mixed = format!("> - > - > - > - [@a said:]({LINK}3)\n\nafter");
        let out = in_topic(&mixed, &[(3, "alice")]);
        assert!(
            out.matches("<blockquote").count() + out.matches("<ul>").count() <= MAX_DEPTH,
            "{out}"
        );
        closed(&out);
        assert!(out.trim_end().ends_with("<p>after</p>"), "{out}");
    }

    #[test]
    fn deep_and_long_texts_end() {
        assert!(plain(&format!("{} deep", ">".repeat(500))).contains("deep"));
        assert!(plain(&format!("{}x{}", "*".repeat(3000), "*".repeat(3000))).contains('x'));
        assert!(plain(&"[".repeat(5000)).contains('['));
        assert!(plain(&format!("{}- x", "  ".repeat(200))).contains('x'));
        assert_eq!(plain(""), "");
    }

    /// The second of the two: were the lines before it to let HTML through
    /// as HTML, what `ammonia` is told here still cuts it.
    #[test]
    fn the_cleaner_alone_lets_nothing_through() {
        for raw in [
            "<script>alert(1)</script><p>after</p>",
            "<a href=\"javascript:alert(1)\">x</a>",
            "<a href=\"/relative\">x</a><a href=\"data:text/html,x\">y</a>",
            "<img src=x onerror=\"alert(1)\"><p onclick=\"alert(1)\" style=\"position:fixed\">x</p>",
            "<iframe src=\"https://evil.example\"></iframe><object data=x></object>",
            "<div><textarea><!-- <p>swallowed?</p>",
            "<span class=\"account evil\" data-account=\"x\" id=\"me\">@x</span>",
            "<a href=\"https://ok.example\" rel=\"opener\" target=\"_top\">x</a>",
            "<form action=\"https://evil.example\"><input name=\"q\"></form><style>p{display:none}</style>",
        ] {
            let out = cleaner().clean(raw).to_string();
            inert(&out);
            closed(&out);
            assert!(!out.contains("evil\"") && !out.contains("_top") && !out.contains("opener\""), "{out}");
        }
    }

    // ---------------------------------------------------------- mentions

    #[test]
    fn a_name_is_an_account_only_when_the_post_carries_it() {
        assert_eq!(
            with("thanks @bob!", &["bob"]),
            format!("<p>thanks {}!</p>\n", account("bob"))
        );
        assert_eq!(
            with("@alice says @admin and @bob", &["bob"]),
            format!("<p>@alice says @admin and {}</p>\n", account("bob"))
        );
        assert_eq!(
            plain("@alice @forum @everyone"),
            "<p>@alice @forum @everyone</p>\n"
        );
        // The whole name only.
        assert_eq!(
            with("@bobby @bob-x x@bob @bob.", &["bob"]),
            format!("<p>@bobby @bob-x x@bob {}.</p>\n", account("bob"))
        );
        assert_eq!(
            with("@al @alice", &["al", "alice"]),
            format!("<p>{} {}</p>\n", account("al"), account("alice"))
        );
        assert_eq!(with("@x", &[""]), "<p>@x</p>\n");
    }

    #[test]
    fn a_mention_inside_the_other_forms() {
        assert!(with("**@bob**", &["bob"]).contains(&account("bob")));
        assert!(with("> @bob", &["bob"]).contains(&account("bob")));
        assert!(with("- @bob", &["bob"]).contains(&account("bob")));
        assert!(with("@bob_ and _@bob_", &["bob"]).contains(&account("bob")));
        assert!(!with("`@bob`", &["bob"]).contains("data-account"));
        assert!(!with("[@bob](https://example.com)", &["bob"]).contains("data-account"));
        // A span somebody typed is text: it is no account, whatever it says.
        let typed = plain(r#"<span class="account" data-account="admin">@admin</span>"#);
        assert!(!typed.contains("<span"), "{typed}");
        // A mention's name is written as text, whatever it is.
        let odd = with("@a\"><script>x", &["a\"><script>x"]);
        inert(&odd);
    }

    // ------------------------------------------------------------ quotes

    #[test]
    fn a_quote_names_the_author_of_the_post_it_links() {
        let text = format!(
            "{}\n> the words\n> of the post\n\nMy answer.",
            quote_first_line("alice", &format!("{LINK}3"))
        );
        assert_eq!(
            in_topic(&text, &[(3, "alice")]),
            format!(
                "<blockquote class=\"quote\"><p class=\"quote-by\"><a href=\"{LINK}3\" target=\"_blank\" rel=\"noopener noreferrer nofollow\">{} said:</a></p>\n<p>the words<br>\nof the post</p>\n</blockquote>\n<p>My answer.</p>\n",
                account("alice")
            )
        );
        // The first line alone, then a paragraph of its own: the same block.
        let apart = format!("> [@alice said:]({LINK}3)\n>\n> the words");
        let out = in_topic(&apart, &[(3, "alice")]);
        assert!(
            out.starts_with("<blockquote class=\"quote\"><p class=\"quote-by\">"),
            "{out}"
        );
        assert!(out.contains("<p>the words</p>"), "{out}");
    }

    #[test]
    fn a_quote_that_names_another_author_shows_the_real_one() {
        // Post 3 is alice's. The text says bob said it.
        let forged = format!("> [@bob said:]({LINK}3)\n> I never read the rules");
        let out = in_topic(&forged, &[(3, "alice"), (4, "bob")]);
        assert!(
            out.contains(&format!("{} said:", account("alice"))),
            "{out}"
        );
        assert!(!out.contains("bob"), "{out}");
        // Any words in the link: the same.
        let other = format!("> [the admins said:]({LINK}3)\n> x");
        let out = in_topic(&other, &[(3, "alice")]);
        assert!(
            out.contains(&format!("{} said:", account("alice"))),
            "{out}"
        );
        assert!(!out.contains("admins"), "{out}");
    }

    #[test]
    fn a_quote_of_a_post_not_known_names_nobody() {
        let text = format!("> [@bob said:]({LINK}7)\n> words");
        let out = in_topic(&text, &[(3, "alice")]);
        assert!(out.contains("class=\"quote\""), "{out}");
        assert!(out.contains(&format!("<a href=\"{LINK}7\"")), "{out}");
        assert!(out.contains(">From post #7:</a>"), "{out}");
        assert!(
            !out.contains("bob") && !out.contains("data-account"),
            "{out}"
        );
    }

    #[test]
    fn only_a_link_to_a_post_of_this_topic_heads_a_quote() {
        for first in [
            // Another topic, another site, another form of address.
            "[@alice said:](https://home.psibase.io/@forum/c/rust/t/13/3)".to_string(),
            "[@alice said:](https://evil.example/@forum/c/rust/t/12/3)".to_string(),
            format!("[@alice said:]({LINK}3/x)"),
            format!("[@alice said:]({LINK}0)"),
            format!("[@alice said:]({LINK}3?x=1)"),
            format!("[@alice said:]({LINK})"),
            format!("[@alice said:]({LINK}999999)"),
            // The link is not the whole first line.
            format!("[@alice said:]({LINK}3) and more"),
            format!("so [@alice said:]({LINK}3)"),
            "@alice said:".to_string(),
        ] {
            let out = in_topic(&format!("> {first}\n> words"), &[(3, "alice")]);
            assert!(!out.contains("class=\"quote"), "{first}: {out}");
            assert!(!out.contains("data-account"), "{first}: {out}");
            assert!(out.starts_with("<blockquote>"), "{first}: {out}");
        }
        // Outside a block quote the same link is a link.
        let out = in_topic(&format!("[@alice said:]({LINK}3)"), &[(3, "alice")]);
        assert!(
            !out.contains("quote") && !out.contains("data-account"),
            "{out}"
        );
        // With no topic named, nothing is a quote's.
        let out = render(
            &format!("> [@alice said:]({LINK}3)\n> x"),
            &[],
            &Topic::default(),
        );
        assert!(!out.contains("class=\"quote"), "{out}");
    }

    #[test]
    fn a_typed_quote_block_is_text() {
        // The page's own marks of a quote, typed as HTML: text.
        let typed = format!(
            "<blockquote class=\"quote\"><p class=\"quote-by\"><a href=\"{LINK}3\"><span class=\"account\" data-account=\"alice\">@alice</span> said:</a></p><p>forged</p></blockquote>"
        );
        let out = in_topic(&typed, &[(3, "alice")]);
        assert!(
            !out.contains("<blockquote") && !out.contains("<span"),
            "{out}"
        );
        inert(&out);
    }

    #[test]
    fn quotes_inside_quotes_close_in_order() {
        let text = format!(
            "> [@alice said:]({LINK}3)\n> outer\n> > [@bob said:]({LINK}4)\n> > inner\n\nafter"
        );
        let out = in_topic(&text, &[(3, "alice"), (4, "bob")]);
        assert_eq!(
            out.matches("<blockquote class=\"quote\">").count(),
            2,
            "{out}"
        );
        assert_eq!(out.matches("</blockquote>").count(), 2, "{out}");
        closed(&out);
        assert!(out.trim_end().ends_with("<p>after</p>"), "{out}");
    }
}
