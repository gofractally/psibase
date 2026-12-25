//! A TOKEN'S PICTURE THAT IS A DRAWING (gofractally/psibase#2848): the
//! allow list an SVG is held to before the wallet stores it as a token's
//! icon, and again before the wallet shows it.
//!
//! A token's picture is DATA: a file in the content store, which its
//! issuer registers with the token service by the file's content id
//! (`setIcon`). Nobody's code draws it: no issuer's client plugin is
//! asked for anything when a token is shown. The file may be a png, a
//! jpeg, a webp, or an SVG document; this module is about the last.
//!
//! WHAT GUARDS A PAGE IS THE `<img>`. A view shows a drawing ONLY as an
//! image (`<img src="data:image/svg+xml;base64,...">`, in a box whose
//! size is the view's own), never as inline SVG and never as markup. An
//! SVG shown as an image runs no script and loads nothing from outside
//! itself, in every engine we support.
//!
//! [`allowed`] IS THE SECOND LOCK: an allow list. What it does not name
//! is refused, and a drawing that does not pass is refused WHOLE.
//!
//! - WHEN IT IS STORED (`set_icon`): the issuer is told the rule their
//!   file breaks, and nothing is stored.
//! - WHEN IT IS SHOWN: this is the check that counts, because an issuer
//!   can register any file by an action of its own and never pass the
//!   first. A file that does not pass is not shown: the token has the
//!   wallet's own plain disc, and the person who looks is told nothing.
//!
//! A drawing cannot say whose it is. An issuer WILL register a picture
//! that looks like another token's, so a picture is never what identifies
//! a token: the wallet writes the token's unique name beside every coin,
//! in its own words, and reads nothing of a drawing as text.

/// The type a drawing is uploaded as.
pub const TYPE: &str = "image/svg+xml";

/// The most bytes of a drawing: half of what the token service takes as
/// an icon (`MAX_ICON_BYTES`, 32,768), so that a list of a hundred coins
/// is an answer of bounded size.
pub const MAX_BYTES: usize = 16 * 1024;

/// The namespace of the root.
pub const NAMESPACE: &str = "http://www.w3.org/2000/svg";

/// How a drawing begins: its first bytes. What does not begin so is not
/// a drawing (it may be an image of another kind), and is never held to
/// the list.
pub const BEGINS: &str = "<svg";

/// Whether these bytes are a drawing's, by how they begin.
pub fn begins(bytes: &[u8]) -> bool {
    bytes.starts_with(BEGINS.as_bytes())
}

/// Whether a file's type, as a view says it, is a drawing's.
pub fn is_type(mime: &str) -> bool {
    mime.trim().eq_ignore_ascii_case(TYPE)
}

// ---------------------------------------------------------------------
// The allow list

/// The elements a drawing is made of. Every other is refused: no
/// `script`, no `style`, no `image`, no `use`, no `foreignObject`, no
/// `a`, no `filter`, no animation.
pub const ELEMENTS: [&str; 19] = [
    "svg",
    "g",
    "path",
    "circle",
    "ellipse",
    "rect",
    "line",
    "polyline",
    "polygon",
    "text",
    "tspan",
    "textPath",
    "defs",
    "linearGradient",
    "radialGradient",
    "stop",
    "clipPath",
    "mask",
    "title",
];

/// The elements that hold text. Anywhere else only white space stands
/// between two tags.
const WORDED: [&str; 4] = ["text", "tspan", "textPath", "title"];

/// The attributes an element of a drawing has. Every other is refused:
/// no `style`, no `class`, nothing that begins `on`, no `xlink:href`.
pub const ATTRIBUTES: [&str; 57] = [
    // The root's two
    "xmlns",
    "viewBox",
    // A name, and a reference to one (`#name`)
    "id",
    "href",
    // Shapes
    "d",
    "points",
    "x",
    "y",
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "width",
    "height",
    "dx",
    "dy",
    "transform",
    // Paint
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
    "opacity",
    // Gradients
    "offset",
    "stop-color",
    "stop-opacity",
    "gradientUnits",
    "gradientTransform",
    "spreadMethod",
    "fx",
    "fy",
    // What is cut out
    "clip-path",
    "clip-rule",
    "clipPathUnits",
    "mask",
    "maskUnits",
    "maskContentUnits",
    // Text
    "font-family",
    "font-size",
    "font-weight",
    "font-style",
    "letter-spacing",
    "text-anchor",
    "dominant-baseline",
    "startOffset",
    "textLength",
];

/// The functions a value may call: colours and the moves of a `transform`.
/// `url` is not among them: it stands only as a whole value, a reference
/// to a name inside the same document ([`reference`]).
const FUNCTIONS: [&str; 10] = [
    "rgb",
    "rgba",
    "hsl",
    "hsla",
    "translate",
    "scale",
    "rotate",
    "skewX",
    "skewY",
    "matrix",
];

// The rule a drawing breaks, as its issuer is told when they upload it.
// (A person who only looks at a token is told none of these.)
pub const TOO_LONG: &str = "An icon that is an SVG drawing may be at most 16 KiB.";
pub const NOT_A_DOCUMENT: &str = "An SVG icon is one whole svg document and nothing else: it begins <svg, every tag is closed, and it has no declaration, doctype or comment.";
pub const NOT_AN_ELEMENT: &str = "The SVG has an element an icon may not have: an icon is made of shapes, paths, text, gradients, clip paths and masks (no script, style, image, use, link, filter or animation).";
pub const NOT_AN_ATTRIBUTE: &str = "The SVG has an attribute an icon may not have (style, class, an event, or a name with a colon among them): say paint and shape with plain attributes.";
pub const NOT_A_VALUE: &str = "An attribute of the SVG has a value an icon may not have.";
pub const NOT_A_REFERENCE: &str = "The SVG refers to something outside itself: an icon may refer only to a name inside its own document.";
pub const NOT_THE_ROOT: &str = "The root of an SVG icon is one svg element in the SVG namespace with a viewBox of four numbers, and no other svg is inside it.";
pub const NOT_TEXT: &str =
    "The SVG has text outside a text element, or a character that is not text.";

fn name_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic()
}

fn name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'
}

/// A name inside the document: a letter, then letters, digits, `-`, `_`.
fn is_name(text: &str) -> bool {
    let bytes = text.as_bytes();
    !bytes.is_empty() && name_start(bytes[0]) && bytes.iter().all(|b| name_byte(*b))
}

/// `url(#name)`: a reference to a name inside the same document.
fn reference(value: &str) -> bool {
    value
        .strip_prefix("url(#")
        .and_then(|rest| rest.strip_suffix(')'))
        .is_some_and(is_name)
}

/// A value that refers to nothing: letters, digits, spaces and the few
/// marks a number, a colour, a path, a list of fonts and a transform are
/// written with; and where it calls a function, one of [`FUNCTIONS`].
fn plain_value(value: &str) -> bool {
    let bytes = value.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        match byte {
            b'(' => {
                let start = bytes[..at]
                    .iter()
                    .rposition(|b| !b.is_ascii_alphabetic())
                    .map_or(0, |before| before + 1);
                if !FUNCTIONS.contains(&&value[start..at]) {
                    return false;
                }
            }
            b' ' | b'#' | b'%' | b')' | b',' | b'.' | b'+' | b'-' | b'_' => {}
            other if other.is_ascii_alphanumeric() => {}
            _ => return false,
        }
    }
    true
}

/// A plain number: an optional sign, digits with at most one point, at
/// most 12 bytes. (No exponent: a box is not written with one.)
fn number(text: &str) -> Option<f64> {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    let plain = !digits.is_empty()
        && text.len() <= 12
        && digits.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && digits.bytes().filter(|b| *b == b'.').count() <= 1
        && digits.bytes().any(|b| b.is_ascii_digit());
    plain.then(|| text.parse().ok()).flatten()
}

/// The root's `viewBox`: four plain numbers, the last two (the width and
/// the height) above zero. Whatever they are, the box a drawing is shown
/// in is the view's own, and the drawing is fitted into it.
fn view_box(value: &str) -> bool {
    let numbers: Vec<Option<f64>> = value
        .split([' ', ','])
        .filter(|part| !part.is_empty())
        .map(number)
        .collect();
    matches!(
        numbers.as_slice(),
        [Some(_), Some(_), Some(width), Some(height)] if *width > 0.0 && *height > 0.0
    )
}

fn value_allowed(name: &str, value: &str, root: bool) -> Result<(), &'static str> {
    match name {
        "xmlns" => (root && value == NAMESPACE)
            .then_some(())
            .ok_or(NOT_THE_ROOT),
        "viewBox" => (root && view_box(value)).then_some(()).ok_or(NOT_THE_ROOT),
        "id" => is_name(value).then_some(()).ok_or(NOT_A_VALUE),
        "href" => value
            .strip_prefix('#')
            .is_some_and(is_name)
            .then_some(())
            .ok_or(NOT_A_REFERENCE),
        "fill" | "stroke" | "clip-path" | "mask" if value.contains("url") => {
            reference(value).then_some(()).ok_or(NOT_A_REFERENCE)
        }
        _ if value.contains("url") => Err(NOT_A_REFERENCE),
        _ => plain_value(value).then_some(()).ok_or(NOT_A_VALUE),
    }
}

/// The text between two tags: any character that is written, `&` only as
/// one of the five named references of XML or as a character's number.
fn text_allowed(text: &str, worded: bool) -> bool {
    if !worded {
        return text
            .bytes()
            .all(|b| matches!(b, b' ' | b'\n' | b'\r' | b'\t'));
    }
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return false;
    }
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        let after = &rest[at + 1..];
        let Some(end) = after.find(';') else {
            return false;
        };
        let entity = &after[..end];
        let numbered =
            entity
                .strip_prefix('#')
                .is_some_and(|digits| match digits.strip_prefix('x') {
                    Some(hex) => {
                        !hex.is_empty()
                            && hex.len() <= 6
                            && hex.bytes().all(|b| b.is_ascii_hexdigit())
                    }
                    None => {
                        !digits.is_empty()
                            && digits.len() <= 7
                            && digits.bytes().all(|b| b.is_ascii_digit())
                    }
                });
        if !(numbered || matches!(entity, "amp" | "lt" | "gt" | "quot" | "apos")) {
            return false;
        }
        rest = &after[end + 1..];
    }
    true
}

fn skip_space(bytes: &[u8], mut at: usize) -> usize {
    while at < bytes.len() && matches!(bytes[at], b' ' | b'\n' | b'\r' | b'\t') {
        at += 1;
    }
    at
}

/// Whether `svg` is a drawing a token's picture may be: the allow list.
/// Ok, or the first rule it breaks.
///
/// - at most [`MAX_BYTES`] long;
/// - ONE document: it begins `<svg`, its tags close in the order they
///   opened, and nothing but white space follows its end. No declaration,
///   no doctype, no comment, no processing instruction, no CDATA: nothing
///   that begins `<!` or `<?`;
/// - the root is `svg`, in the svg namespace, with a `viewBox` of four
///   plain numbers (a width and a height above zero), and no other
///   element is an `svg`;
/// - every element is one of [`ELEMENTS`] and every attribute one of
///   [`ATTRIBUTES`];
/// - a value REFERS to something only as a name inside the same document:
///   `href="#name"`, and `url(#name)` as the whole value of `fill`,
///   `stroke`, `clip-path` or `mask`. Every other value is plain: letters,
///   digits, spaces, `#%(),.+-_`, and no function but a colour's and a
///   transform's;
/// - text stands only inside `text`, `tspan`, `textPath` and `title`.
pub fn allowed(svg: &str) -> Result<(), &'static str> {
    if svg.len() > MAX_BYTES {
        return Err(TOO_LONG);
    }
    let bytes = svg.as_bytes();
    if !begins(bytes) {
        return Err(NOT_A_DOCUMENT);
    }
    // The elements that are open, outermost first.
    let mut open: Vec<&str> = Vec::new();
    let mut closed = false;
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'<' {
            let end = svg[at..].find('<').map_or(bytes.len(), |next| at + next);
            let worded = open.last().is_some_and(|element| WORDED.contains(element));
            if !text_allowed(&svg[at..end], worded) {
                return Err(if open.is_empty() {
                    NOT_A_DOCUMENT
                } else {
                    NOT_TEXT
                });
            }
            at = end;
            continue;
        }
        if closed {
            return Err(NOT_A_DOCUMENT);
        }
        at += 1;
        // A closing tag
        if bytes.get(at) == Some(&b'/') {
            let start = at + 1;
            let mut end = start;
            while end < bytes.len() && name_byte(bytes[end]) {
                end += 1;
            }
            let after = skip_space(bytes, end);
            if bytes.get(after) != Some(&b'>') || open.pop() != Some(&svg[start..end]) {
                return Err(NOT_A_DOCUMENT);
            }
            closed = open.is_empty();
            at = after + 1;
            continue;
        }
        // An opening tag: its name
        let start = at;
        if !bytes.get(at).is_some_and(|b| name_start(*b)) {
            return Err(NOT_A_DOCUMENT);
        }
        while at < bytes.len() && name_byte(bytes[at]) {
            at += 1;
        }
        let element = &svg[start..at];
        if !ELEMENTS.contains(&element) {
            return Err(NOT_AN_ELEMENT);
        }
        let root = open.is_empty();
        if (element == "svg") != root {
            return Err(NOT_THE_ROOT);
        }
        // Its attributes
        let (mut namespaced, mut boxed) = (false, false);
        let mut seen: Vec<&str> = Vec::new();
        let ends_itself = loop {
            let spaced = skip_space(bytes, at);
            match bytes.get(spaced) {
                Some(b'>') => {
                    at = spaced + 1;
                    break false;
                }
                Some(b'/') if bytes.get(spaced + 1) == Some(&b'>') => {
                    at = spaced + 2;
                    break true;
                }
                Some(byte) if name_start(*byte) && spaced > at => {}
                _ => return Err(NOT_A_DOCUMENT),
            }
            let mut end = spaced;
            while end < bytes.len() && name_byte(bytes[end]) {
                end += 1;
            }
            let attribute = &svg[spaced..end];
            if !ATTRIBUTES.contains(&attribute) {
                return Err(NOT_AN_ATTRIBUTE);
            }
            if seen.contains(&attribute) {
                return Err(NOT_A_DOCUMENT);
            }
            seen.push(attribute);
            let equals = skip_space(bytes, end);
            if bytes.get(equals) != Some(&b'=') {
                return Err(NOT_A_DOCUMENT);
            }
            let quote_at = skip_space(bytes, equals + 1);
            let quote = match bytes.get(quote_at) {
                Some(quote @ (b'"' | b'\'')) => *quote,
                _ => return Err(NOT_A_DOCUMENT),
            };
            let value_start = quote_at + 1;
            let Some(length) = bytes[value_start..].iter().position(|b| *b == quote) else {
                return Err(NOT_A_DOCUMENT);
            };
            value_allowed(attribute, &svg[value_start..value_start + length], root)?;
            namespaced |= attribute == "xmlns";
            boxed |= attribute == "viewBox";
            at = value_start + length + 1;
        };
        if root && !(namespaced && boxed) {
            return Err(NOT_THE_ROOT);
        }
        if ends_itself {
            closed = root;
        } else {
            open.push(element);
        }
    }
    if closed {
        Ok(())
    } else {
        Err(NOT_A_DOCUMENT)
    }
}

/// The drawing that these bytes of a file are, where they are one that
/// may be shown: UTF-8, and [`allowed`]. Otherwise the rule it breaks.
pub fn read(bytes: &[u8]) -> Result<&str, &'static str> {
    if bytes.len() > MAX_BYTES {
        return Err(TOO_LONG);
    }
    // (What does not begin as a drawing is told so, whatever else it is.)
    if !begins(bytes) {
        return Err(NOT_A_DOCUMENT);
    }
    let svg = core::str::from_utf8(bytes).map_err(|_| NOT_TEXT)?;
    allowed(svg).map(|()| svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(inner: &str) -> String {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">{inner}</svg>"#)
    }

    #[test]
    fn a_drawing_of_the_listed_elements_and_attributes_is_allowed() {
        let drawings = [
            document(""),
            document(
                r##"<circle cx="32" cy="32" r="31.2" fill="hsl(228 55% 24%)" stroke="#fff" stroke-width="1.6"/>"##,
            ),
            document(
                r##"<defs><radialGradient id="c1g" cx="32%" cy="24%" r="85%"><stop offset="0" stop-color="#fff" stop-opacity=".2"/></radialGradient></defs><circle cx="32" cy="32" r="32" fill="url(#c1g)"/>"##,
            ),
            document(
                r##"<path id="t" d="M12.4 32A19.6 19.6 0 0 1 51.6 32" fill="none"/><text font-size="6.1" font-family="ui-sans-serif,system-ui,Helvetica,Arial,sans-serif" font-weight="700" letter-spacing=".5" fill="#eee"><textPath href="#t" startOffset="50%" text-anchor="middle">13 DEC 2027 &amp; &#169;</textPath></text>"##,
            ),
            document(
                r#"<g transform="translate(32 32) scale(1.3) translate(-32 -32.6)"><path d='M1 2L3 4Z'/></g>"#,
            ),
            document("\n  <title>psi</title>\n  <g>\n  </g>\n"),
            format!("{}\n", document("")),
            document(
                r##"<clipPath id="k"><rect x="0" y="0" width="64" height="64"/></clipPath><g clip-path="url(#k)" mask="url(#k)"/>"##,
            ),
            // The box is the drawing's own to say: four plain numbers.
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"/>"#.to_string(),
            r#"<svg width="24" height="24" viewBox="-12,-12,24,24.5" fill="none" xmlns="http://www.w3.org/2000/svg"/>"#.to_string(),
        ];
        for drawing in &drawings {
            assert_eq!(allowed(drawing), Ok(()), "{drawing}");
            assert_eq!(read(drawing.as_bytes()), Ok(drawing.as_str()));
        }
    }

    #[test]
    fn what_the_allow_list_does_not_name_is_refused() {
        // A drawing and the rule it breaks.
        let refused = [
            // Elements
            (document("<script>alert(1)</script>"), NOT_AN_ELEMENT),
            (
                document(r#"<image href="https://x/y.png"/>"#),
                NOT_AN_ELEMENT,
            ),
            (document(r##"<use href="#a"/>"##), NOT_AN_ELEMENT),
            (
                document("<foreignObject><div/></foreignObject>"),
                NOT_AN_ELEMENT,
            ),
            (document("<style>circle{fill:red}</style>"), NOT_AN_ELEMENT),
            (
                document(r##"<a href="#x"><circle r="1"/></a>"##),
                NOT_AN_ELEMENT,
            ),
            (document(r#"<animate attributeName="r"/>"#), NOT_AN_ELEMENT),
            (document(r#"<filter id="f"/>"#), NOT_AN_ELEMENT),
            (document("<Circle/>"), NOT_AN_ELEMENT),
            (
                document(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"/>"#),
                NOT_THE_ROOT,
            ),
            (document("<svg/>"), NOT_THE_ROOT),
            (document("<g><svg></svg></g>"), NOT_THE_ROOT),
            // Attributes
            (document(r#"<circle onload="alert(1)"/>"#), NOT_AN_ATTRIBUTE),
            (
                document(r#"<circle style="fill:url(https://x)"/>"#),
                NOT_AN_ATTRIBUTE,
            ),
            (document(r#"<circle class="a"/>"#), NOT_AN_ATTRIBUTE),
            (
                document(r#"<circle aria-label="Verified"/>"#),
                NOT_AN_ATTRIBUTE,
            ),
            // (a name with a colon is no name at all)
            (
                document(r##"<textPath xlink:href="#a"/>"##),
                NOT_AN_ATTRIBUTE,
            ),
            // References
            (
                document(r#"<textPath href="https://x/a.svg#t"/>"#),
                NOT_A_REFERENCE,
            ),
            (
                document(r#"<textPath href="javascript:alert(1)"/>"#),
                NOT_A_REFERENCE,
            ),
            (
                document(r#"<textPath href="data:image/png;base64,AA"/>"#),
                NOT_A_REFERENCE,
            ),
            (
                document(r#"<circle fill="url(https://x/y.svg#g)"/>"#),
                NOT_A_REFERENCE,
            ),
            (
                document(r##"<circle fill="url(#g) url(//x)"/>"##),
                NOT_A_REFERENCE,
            ),
            (
                document(r##"<circle opacity="url(#g)"/>"##),
                NOT_A_REFERENCE,
            ),
            (
                document(r##"<circle clip-path="url( #k )"/>"##),
                NOT_A_REFERENCE,
            ),
            // Values
            (document(r#"<circle fill="expression(1)"/>"#), NOT_A_VALUE),
            (document(r#"<circle fill="image(x)"/>"#), NOT_A_VALUE),
            (document(r#"<circle fill="red;x:y"/>"#), NOT_A_VALUE),
            (document(r#"<circle font-family="a\62"/>"#), NOT_A_VALUE),
            (document(r#"<circle id="1a"/>"#), NOT_A_VALUE),
            (document(r#"<circle r="&#49;"/>"#), NOT_A_VALUE),
            // The root
            (r#"<svg viewBox="0 0 64 64"/>"#.to_string(), NOT_THE_ROOT),
            (
                r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#.to_string(),
                NOT_THE_ROOT,
            ),
            (
                r#"<svg xmlns="http://www.w3.org/1999/xhtml" viewBox="0 0 64 64"/>"#.to_string(),
                NOT_THE_ROOT,
            ),
            (document(r#"<g viewBox="0 0 64 64"/>"#), NOT_THE_ROOT),
            // (a box is four plain numbers, with a width and a height)
            (
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64"/>"#.to_string(),
                NOT_THE_ROOT,
            ),
            (
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64 64"/>"#.to_string(),
                NOT_THE_ROOT,
            ),
            (
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 0 64"/>"#.to_string(),
                NOT_THE_ROOT,
            ),
            (
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 -64"/>"#.to_string(),
                NOT_THE_ROOT,
            ),
            (
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1e9 64"/>"#.to_string(),
                NOT_THE_ROOT,
            ),
            (
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 inf 64"/>"#.to_string(),
                NOT_THE_ROOT,
            ),
            (
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 url(#a) 64"/>"#.to_string(),
                NOT_THE_ROOT,
            ),
            // One document
            ("".to_string(), NOT_A_DOCUMENT),
            (format!(" {}", document("")), NOT_A_DOCUMENT),
            (
                format!("<?xml version=\"1.0\"?>{}", document("")),
                NOT_A_DOCUMENT,
            ),
            (document("<!-- a -->"), NOT_A_DOCUMENT),
            (document("<![CDATA[<script/>]]>"), NOT_A_DOCUMENT),
            (document("<!DOCTYPE svg [<!ENTITY a 'b'>]>"), NOT_A_DOCUMENT),
            (document("<?php x ?>"), NOT_A_DOCUMENT),
            (document("<g>"), NOT_A_DOCUMENT),
            (document("</g>"), NOT_A_DOCUMENT),
            (document("<g></path>"), NOT_A_DOCUMENT),
            (format!("{}<g/>", document("")), NOT_A_DOCUMENT),
            (format!("{}x", document("")), NOT_A_DOCUMENT),
            (document(r#"<circle r="1" r="2"/>"#), NOT_A_DOCUMENT),
            (document(r#"<circle r=1/>"#), NOT_A_DOCUMENT),
            (document(r#"<circle r="1"cx="2"/>"#), NOT_A_DOCUMENT),
            (document(r#"<circle r="1"#), NOT_A_DOCUMENT),
            (
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">"#.to_string(),
                NOT_A_DOCUMENT,
            ),
            // Text
            (document("psi"), NOT_TEXT),
            (document("<g>psi</g>"), NOT_TEXT),
            (document("<text>&bogus;</text>"), NOT_TEXT),
            (document("<text>a & b</text>"), NOT_TEXT),
            (document("<text>a\u{0}b</text>"), NOT_TEXT),
        ];
        let wrong: Vec<(&str, Result<(), &str>, &str)> = refused
            .iter()
            .map(|(drawing, rule)| (drawing.as_str(), allowed(drawing), *rule))
            .filter(|(_, got, rule)| *got != Err(*rule))
            .collect();
        assert_eq!(wrong, [], "drawings the list takes for what they are not");
    }

    #[test]
    fn a_drawing_is_at_most_sixteen_kibibytes_and_is_text() {
        let of = |bytes: usize| {
            let empty = document("").len();
            document(&" ".repeat(bytes - empty))
        };
        assert_eq!(allowed(&of(MAX_BYTES)), Ok(()));
        assert_eq!(allowed(&of(MAX_BYTES + 1)), Err(TOO_LONG));
        assert_eq!(read(of(MAX_BYTES + 1).as_bytes()), Err(TOO_LONG));
        // Bytes that are no text are no drawing.
        let mut bytes = document("").into_bytes();
        bytes.insert(BEGINS.len() + 1, 0xff);
        assert!(begins(&bytes));
        assert_eq!(read(&bytes), Err(NOT_TEXT));
        // What an image of another kind begins with is not a drawing's.
        assert!(!begins(b"\x89PNG\r\n\x1a\n"));
        assert!(!begins(b" <svg"));
        assert!(is_type("image/svg+xml") && is_type(" Image/SVG+XML "));
        assert!(!is_type("image/png") && !is_type("image/svg"));
    }
}
