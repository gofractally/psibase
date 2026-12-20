//! A token's coin: its picture, drawn by its issuer's client plugin.
//!
//! The wallet shows every token as a coin with two sides: the front is the
//! token's own picture, the back is its issuer's mark. What a coin looks
//! like is the issuer's own to say, so the wallet's client plugin asks the
//! issuer's client plugin, through the broker like any call between
//! plugins:
//!
//! ```text
//! coin(token: u32, name: String, side: u8, detail: u8) -> Coin { svg, halves }
//! ```
//!
//! This is a CONVENTION, optional for a plugin, like [`crate::card`]: a
//! method named `coin`, declared in the plugin's own interface with this
//! module's [`Coin`] as its result. A plugin that has none answers the call
//! with an error (an unknown method), and the wallet draws its own plain
//! disc. Nothing of a coin is on the chain: an issuer who wants another
//! coin ships another plugin.
//!
//! - `token`: the token's number.
//! - `name`: the token's name within its issuer ("b271213"), and "" for a
//!   token that has none. It is passed so that the plugin NEEDS NO READ to
//!   draw: a bond's coin is made of its name (the date on its rim).
//! - `side`: [`FRONT`] (the token) or [`BACK`] (the issuer). Any other is
//!   refused.
//! - `detail`: [`LIST`] (drawn in a box of 28 to 56 px) or [`LARGE`] (up to
//!   320 px: what a press on the coin opens). Any other is refused. One
//!   drawing may serve both.
//! - `svg`: one whole `<svg>` document that [`allowed`] passes: at most
//!   [`LIST_MAX_BYTES`] or [`LARGE_MAX_BYTES`], `viewBox="0 0 64 64"`, made
//!   of the few elements and attributes listed there.
//! - `halves`: in place of a drawing, "THIS COIN IS HALF OF EACH OF TWO
//!   OTHER TOKENS' COINS" ([`Halves`]: two token numbers, and no picture).
//!   For a token that stands for a pair (a share of a pool of A and B):
//!   its issuer cannot have A's and B's coins, which are other issuers'
//!   to draw, so it only says which two, and THE WALLET puts them
//!   together: the left half of the one's coin beside the right half of
//!   the other's, the same side at the same size, under a rim of the
//!   wallet's own. The pair is in the token's name, as everything a coin
//!   is made of. A coin is a drawing or halves, never both.
//!
//! # The rules of the form
//!
//! THE PLUGIN'S SIDE. A coin is A FUNCTION OF ITS FOUR ARGUMENTS AND OF THE
//! PLUGIN'S OWN CODE:
//!
//! - NO QUERY. The plugin asks its host nothing while it draws: no query of
//!   its own service or of any other, no call to another plugin, no table
//!   of its own read or written, no clock. [`answer`] takes a drawing
//!   function that cannot wait for anything, and [`testing::asked`] refuses
//!   a plugin that sends anything but its answer.
//! - ANSWERED THE SAME TO EVERY CALLER, with no question to anybody: the
//!   same bytes whoever is signed in and whoever asks.
//! - WHAT THE CALLER'S ACCOUNT IS: today a plugin that is called runs as
//!   the person who is signed in ([`crate::host::user`] says who), so a
//!   plugin that is asked for a coin could learn that this person's wallet
//!   showed its token. A PLUGIN MUST NOT USE IT: not read it, not keep it,
//!   not send it anywhere. (A host call "as nobody", where the asked plugin
//!   has no user at all, is gofractally/psibase#2866; when it is built the
//!   wallet asks that way, and a plugin that follows these rules answers
//!   the same there. Reading the plugin's own service's PUBLIC state may be
//!   allowed then; it is not allowed now.)
//! - A plugin that draws nothing for a token answers with an error.
//!
//! THE WALLET'S SIDE ([`ask`]). The wallet's plugin passes the token's
//! number and its name within its issuer and NOTHING ELSE: never the
//! holder, a balance or a count. What comes back is UNTRUSTED:
//!
//! - WHAT GUARDS THE PAGE IS THE `<img>`. A view shows a coin ONLY as an
//!   image (`<img src="data:image/svg+xml;base64,...">`, in a box of fixed
//!   size), never as inline SVG and never as markup. An SVG shown as an
//!   image runs no script and loads nothing from outside itself, in every
//!   engine we support.
//! - [`allowed`] is the SECOND lock: an allow list. What it does not name
//!   is refused, and a coin that does not pass is refused WHOLE: nothing of
//!   it is kept or shown.
//! - HALVES ARE TWO NUMBERS AND NOTHING THE WALLET SHOWS AS THEY CAME.
//!   Each half is that token's own coin, which the wallet has only under
//!   the rule it asks for ANY coin by (its issuer is asked or is not, as
//!   for a token in the list); a half it has no coin for is the wallet's
//!   own plain half. A half whose own coin is halves is NOT followed (the
//!   wallet's plain half): nothing here goes round. The cut and the rim
//!   are the wallet's.
//! - A coin cannot say whose it is. An issuer WILL draw a coin that looks
//!   like another token's, so a coin is never what identifies a token: the
//!   wallet writes the token's unique name beside every coin, in its own
//!   words, and reads nothing an issuer drew as text.

use crate::{Error, Remote, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The method's name.
pub const METHOD: &str = "coin";

/// The side that is the token's own picture.
pub const FRONT: u8 = 0;
/// The side that is the issuer's mark.
pub const BACK: u8 = 1;

/// A coin as it is drawn in a list: in a box of 28 to 56 px.
pub const LIST: u8 = 0;
/// A coin as a press on it opens it: up to 320 px, with more in it.
pub const LARGE: u8 = 1;

/// How long a coin's document is at most, in bytes, at [`LIST`].
pub const LIST_MAX_BYTES: usize = 4 * 1024;
/// How long a coin's document is at most, in bytes, at [`LARGE`].
pub const LARGE_MAX_BYTES: usize = 16 * 1024;

/// The box every coin is drawn in: the root's `viewBox`.
pub const VIEW_BOX: &str = "0 0 64 64";
/// The root's `xmlns`: without it a document shown as an image is no
/// picture at all.
pub const NAMESPACE: &str = "http://www.w3.org/2000/svg";

/// How long the wallet waits for an issuer's plugin, in milliseconds. A
/// plugin that is asked for the first time is fetched and built first.
pub const WAIT_MS: u64 = 10_000;

/// One side of a token's coin.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Coin {
    /// One whole `<svg>` document that [`allowed`] passes; empty where
    /// the coin is `halves`.
    pub svg: String,
    /// In place of a drawing: the coin is half of each of two other
    /// tokens' coins, which the wallet puts together. None: the coin is
    /// `svg`.
    pub halves: Option<Halves>,
}

/// A coin that is half of each of two other tokens' coins: the left half
/// of `left`'s beside the right half of `right`'s, the same side at the
/// same size. Two tokens' numbers: neither is 0, they differ, and neither
/// is the token the coin is of ([`halves_allowed`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Halves {
    pub left: u32,
    pub right: u32,
}

/// A coin that is halves and comes with a drawing, or whose halves are
/// not two other tokens.
pub const NOT_HALVES: &str = "coin: halves are of two other tokens, and no drawing comes with them";

/// Whether `halves` can be the coin of the token `token`.
pub fn halves_allowed(token: u32, halves: &Halves) -> core::result::Result<(), &'static str> {
    let (left, right) = (halves.left, halves.right);
    if left == 0 || right == 0 || left == right || left == token || right == token {
        return Err(NOT_HALVES);
    }
    Ok(())
}

/// WHETHER `coin` IS A COIN OF THE TOKEN `token` AT `detail`: a drawing
/// that is allowed ([`allowed`]), or halves of two other tokens with no
/// drawing ([`halves_allowed`]). The one check of an answer: a plugin's
/// own ([`answer`], [`halves`]), the wallet's ([`ask`]), and of what a
/// wallet kept.
pub fn held_to(coin: &Coin, token: u32, detail: u8) -> core::result::Result<(), &'static str> {
    match &coin.halves {
        Some(halves) if coin.svg.is_empty() => halves_allowed(token, halves),
        Some(_) => Err(NOT_HALVES),
        None => allowed(&coin.svg, detail),
    }
}

/// How long a document is at most at `detail`; None: no such detail.
pub fn max_bytes(detail: u8) -> Option<usize> {
    match detail {
        LIST => Some(LIST_MAX_BYTES),
        LARGE => Some(LARGE_MAX_BYTES),
        _ => None,
    }
}

// ---------------------------------------------------------------------
// The allow list

/// The elements a coin is made of. Every other is refused: no `script`, no
/// `style`, no `image`, no `use`, no `foreignObject`, no `a`, no `filter`,
/// no animation.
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

/// The attributes an element of a coin has. Every other is refused: no
/// `style`, no `class`, nothing that begins `on`, no `xlink:href`.
pub const ATTRIBUTES: [&str; 57] = [
    // The root's two, each with the one value it has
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

pub const TOO_LONG: &str = "coin: the drawing is longer than a coin may be";
pub const NO_SUCH_DETAIL: &str = "coin: there is no such detail";
pub const NO_SUCH_SIDE: &str = "coin: a coin has a front and a back and no other side";
pub const NOT_A_DOCUMENT: &str = "coin: the drawing is not one whole svg document";
pub const NOT_AN_ELEMENT: &str = "coin: the drawing has an element a coin is not made of";
pub const NOT_AN_ATTRIBUTE: &str = "coin: the drawing has an attribute a coin's element has not";
pub const NOT_A_VALUE: &str = "coin: an attribute of the drawing has a value a coin's has not";
pub const NOT_A_REFERENCE: &str =
    "coin: the drawing refers to something that is not a name inside itself";
pub const NOT_THE_ROOT: &str =
    "coin: the root is an svg in the svg namespace with the viewBox 0 0 64 64";
pub const NOT_TEXT: &str =
    "coin: the drawing has text where a coin has none, or a character that is not text";
pub const NOT_DRAWN: &str = "coin: this plugin draws no coin for that";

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

fn value_allowed(name: &str, value: &str, root: bool) -> core::result::Result<(), &'static str> {
    match name {
        "xmlns" => (root && value == NAMESPACE)
            .then_some(())
            .ok_or(NOT_THE_ROOT),
        "viewBox" => (root && value == VIEW_BOX)
            .then_some(())
            .ok_or(NOT_THE_ROOT),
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

/// Whether `svg` is a coin's drawing at `detail`: the allow list. Ok, or
/// the first rule it breaks.
///
/// - at most [`max_bytes`] long;
/// - ONE document: it begins `<svg`, its tags close in the order they
///   opened, and nothing but white space follows its end. No declaration,
///   no doctype, no comment, no processing instruction, no CDATA: nothing
///   that begins `<!` or `<?`;
/// - the root is `svg`, in the svg namespace, with `viewBox="0 0 64 64"`,
///   and no other element is an `svg`;
/// - every element is one of [`ELEMENTS`] and every attribute one of
///   [`ATTRIBUTES`];
/// - a value REFERS to something only as a name inside the same document:
///   `href="#name"`, and `url(#name)` as the whole value of `fill`,
///   `stroke`, `clip-path` or `mask`. Every other value is plain: letters,
///   digits, spaces, `#%(),.+-_`, and no function but a colour's and a
///   transform's;
/// - text stands only inside `text`, `tspan`, `textPath` and `title`.
///
/// It is the reader's second lock and a plugin's own test of what it
/// draws ([`answer`] holds every drawing to it). What guards a page is
/// that a coin is shown only as an image: see the module.
pub fn allowed(svg: &str, detail: u8) -> core::result::Result<(), &'static str> {
    let max = max_bytes(detail).ok_or(NO_SUCH_DETAIL)?;
    if svg.len() > max {
        return Err(TOO_LONG);
    }
    let bytes = svg.as_bytes();
    if !svg.starts_with("<svg") {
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

// ---------------------------------------------------------------------
// The two sides of the call

/// What a plugin's method `coin` returns: what `draw` makes of `side` and
/// `detail`, held to the form.
///
/// `draw` is a plain function: it cannot wait for anything, so it asks no
/// host and reads no table. It is given the side and the detail, and gives
/// the document, or None where the plugin draws nothing for that token.
///
/// A failure: a side that is neither [`FRONT`] nor [`BACK`], a detail that
/// is neither [`LIST`] nor [`LARGE`], nothing drawn, and A DRAWING THAT IS
/// NOT ALLOWED ([`allowed`]): a plugin's own fault, which its tests see
/// here and not in somebody's wallet.
pub fn answer(side: u8, detail: u8, draw: impl FnOnce(u8, u8) -> Option<String>) -> Result<Coin> {
    if side != FRONT && side != BACK {
        return Err(Error::new(NO_SUCH_SIDE));
    }
    if max_bytes(detail).is_none() {
        return Err(Error::new(NO_SUCH_DETAIL));
    }
    let svg = draw(side, detail).ok_or_else(|| Error::new(NOT_DRAWN))?;
    allowed(&svg, detail).map_err(Error::new)?;
    Ok(Coin { svg, halves: None })
}

/// What a plugin's method `coin` returns for a token that stands for a
/// pair: "half of the coin of `left`, half of the coin of `right`"
/// ([`Halves`]), held to the form. `token`: the token the coin is of.
///
/// As for [`answer`], the pair is made of the method's arguments (the
/// token's name says it) and of nothing that is read.
pub fn halves(token: u32, side: u8, detail: u8, left: u32, right: u32) -> Result<Coin> {
    if side != FRONT && side != BACK {
        return Err(Error::new(NO_SUCH_SIDE));
    }
    if max_bytes(detail).is_none() {
        return Err(Error::new(NO_SUCH_DETAIL));
    }
    let halves = Halves { left, right };
    halves_allowed(token, &halves).map_err(Error::new)?;
    Ok(Coin {
        svg: String::new(),
        halves: Some(halves),
    })
}

/// The wallet's side: asks the client plugin of the app `issuer` for one
/// side of the coin of its token `token`, called `name` within the issuer.
///
/// NOTHING ELSE IS PASSED: not who holds the token, not a balance, not a
/// count.
///
/// A failure is "no coin of the issuer's", whatever it was: an account
/// that is no app a host loads, an app with no client plugin, a plugin
/// without the method, a plugin that draws none for this token, one that
/// did not answer in [`WAIT_MS`], and an answer that is no coin of this
/// token ([`held_to`]: a drawing that is not allowed, halves that are not
/// two other tokens), which is refused whole. The caller draws its own
/// disc.
///
/// ASKED ON THE WALLET'S OWN, OUTSIDE EVERY VIEW'S CALL, whichever task
/// asks ([`Remote::on_its_own`]): the request names no request the wallet's
/// plugin is serving. An issuer's plugin is any account's code, and while
/// it serves a request it may ask the host for anything. What a host does
/// for a plugin it ties to the VIEW'S open call at the root of the chain:
/// it signs a transaction, brings a view to the front and contacts an
/// outside host only for one. Asked inside the wallet's page's call, an
/// issuer's plugin could have had a transaction of its own service signed
/// as the person on its own word that a standing permission covers it,
/// and its own page put over the wallet's in the dock. Asked on its own,
/// there is no view's call at the root, and each of those is refused.
pub async fn ask(issuer: &str, token: u32, name: &str, side: u8, detail: u8) -> Result<Coin> {
    let body = psio::to_pssz(&(token, name.to_string(), side, detail));
    let answer = Remote::to(issuer.to_string())
        .on_its_own()
        .timeout(WAIT_MS)
        .call_raw(METHOD, body)
        .await?;
    let coin: Coin =
        psio::from_pssz(&answer).map_err(|_| Error::new("coin: the answer is not a coin"))?;
    held_to(&coin, token, detail).map_err(Error::new)?;
    Ok(coin)
}

/// A plugin's own test of its coins: the form's rules, held by a played
/// host.
#[cfg(any(not(target_arch = "wasm32"), feature = "test-host"))]
pub mod testing {
    use super::*;
    use crate::envelope::{Envelope, ERROR, OK};
    use crate::rt::{self, Dispatcher};

    /// Asks the plugin of `service` (a module's `__dispatcher`) for a coin
    /// as a wallet's plugin would, and holds it to the rules of the form.
    ///
    /// The plugin is started three times and asked each time: with one
    /// person signed in, with another, and with nobody, by two different
    /// callers. Ok(Some): the coin, the same bytes all three times, and
    /// [`allowed`]. Ok(None): the plugin draws no coin for that, and said
    /// so all three times. Err, with the rule that is broken:
    ///
    /// - the plugin SENT something while it drew (a query, a call to
    ///   another plugin, a table of its own read or written, an event): a
    ///   coin is made of its arguments and of the plugin's own code;
    /// - it did not answer at once;
    /// - its answer differs with who is signed in or who asks;
    /// - its drawing is not allowed.
    ///
    /// It leaves the module as new ([`crate::rt::testing::reset`]).
    pub fn asked(
        dispatcher: Dispatcher,
        service: &str,
        token: u32,
        name: &str,
        side: u8,
        detail: u8,
    ) -> core::result::Result<Option<Coin>, String> {
        let body = psio::to_pssz(&(token, name.to_string(), side, detail));
        let Some(answer) = same_to_all(dispatcher, service, METHOD, &body)
            .map_err(|broken| format!("coin: {broken}"))?
        else {
            return Ok(None);
        };
        let coin: Coin =
            psio::from_pssz(&answer).map_err(|_| "coin: the answer is not a coin".to_string())?;
        held_to(&coin, token, detail).map_err(str::to_string)?;
        Ok(Some(coin))
    }

    /// What a plugin answers `method` with, where the answer must be the
    /// same to everybody and made of nothing but the arguments: the module
    /// is started three times (one person signed in, another, nobody; two
    /// different callers) and asked each time. Some: the packed result.
    /// None: a failure, the same all three times. Err: the rule broken.
    /// It leaves the module as new.
    pub(crate) fn same_to_all(
        dispatcher: Dispatcher,
        service: &str,
        method: &str,
        body: &[u8],
    ) -> core::result::Result<Option<Vec<u8>>, String> {
        let settings = [
            ("alice-4821", "tokens"),
            ("bobby-7302", "tokens"),
            ("", "someapp"),
        ];
        let mut first: Option<(bool, Vec<u8>)> = None;
        for (user, from) in settings {
            let got = asked_once(dispatcher, service, user, from, method, body);
            rt::testing::reset();
            let got = got?;
            match &first {
                None => first = Some(got),
                Some(before) if *before != got => {
                    return Err("the answer differs with who is signed in or who asks".to_string())
                }
                Some(_) => {}
            }
        }
        Ok(first.and_then(|(ok, body)| ok.then_some(body)))
    }

    /// The one reply among what a module sent for the request `request`.
    fn only_reply(
        sent: Vec<Envelope>,
        request: u64,
    ) -> core::result::Result<(bool, Vec<u8>), String> {
        if let Some(other) = sent
            .iter()
            .find(|envelope| envelope.in_reply_to != Some(request))
        {
            return Err(format!(
                "the plugin sent `{}` to `{}` while it answered: the answer is made of the arguments and of the plugin's own code, and nothing is asked of a host for it",
                other.method, other.to
            ));
        }
        match sent.as_slice() {
            [reply] if reply.method == OK => Ok((true, reply.body.clone())),
            [reply] if reply.method == ERROR => Ok((false, reply.body.clone())),
            [] => Err("the plugin did not answer at once".to_string()),
            _ => Err("the plugin answered more than once".to_string()),
        }
    }

    /// A module as new, signed in as `user`, asked `method` by `from`.
    fn asked_once(
        dispatcher: Dispatcher,
        service: &str,
        user: &str,
        from: &str,
        method: &str,
        body: &[u8],
    ) -> core::result::Result<(bool, Vec<u8>), String> {
        const REQUEST: u64 = 7;
        rt::testing::reset();
        rt::testing::login(dispatcher, user, service, "c0ffee");
        // What a plugin does when it starts is its own business.
        rt::testing::sent();
        rt::testing::request(dispatcher, from, REQUEST, method, body.to_vec());
        only_reply(rt::testing::sent(), REQUEST)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(inner: &str) -> String {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">{inner}</svg>"#)
    }

    #[test]
    fn a_drawing_of_the_listed_elements_and_attributes_is_a_coin() {
        let coins = [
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
        ];
        for coin in &coins {
            assert_eq!(allowed(coin, LIST), Ok(()), "{coin}");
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
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 64"/>"#.to_string(),
                NOT_THE_ROOT,
            ),
            (
                r#"<svg xmlns="http://www.w3.org/1999/xhtml" viewBox="0 0 64 64"/>"#.to_string(),
                NOT_THE_ROOT,
            ),
            (document(r#"<g viewBox="0 0 64 64"/>"#), NOT_THE_ROOT),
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
        let wrong: Vec<(&str, core::result::Result<(), &str>, &str)> = refused
            .iter()
            .map(|(coin, rule)| (coin.as_str(), allowed(coin, LIST), *rule))
            .filter(|(_, got, rule)| *got != Err(*rule))
            .collect();
        assert_eq!(wrong, [], "drawings the list takes for what they are not");
    }

    #[test]
    fn a_coin_is_at_most_four_kibibytes_in_a_list_and_sixteen_large() {
        let of = |bytes: usize| {
            let empty = document("").len();
            document(&" ".repeat(bytes - empty))
        };
        assert_eq!(allowed(&of(LIST_MAX_BYTES), LIST), Ok(()));
        assert_eq!(allowed(&of(LIST_MAX_BYTES + 1), LIST), Err(TOO_LONG));
        assert_eq!(allowed(&of(LIST_MAX_BYTES + 1), LARGE), Ok(()));
        assert_eq!(allowed(&of(LARGE_MAX_BYTES), LARGE), Ok(()));
        assert_eq!(allowed(&of(LARGE_MAX_BYTES + 1), LARGE), Err(TOO_LONG));
        assert_eq!(allowed(&document(""), 2), Err(NO_SUCH_DETAIL));
    }

    #[test]
    fn the_builder_refuses_a_side_and_a_detail_there_is_not_and_a_drawing_that_is_not_allowed() {
        let drawn = |_: u8, _: u8| Some(document(r#"<circle r="3"/>"#));
        assert_eq!(
            answer(FRONT, LIST, drawn).unwrap().svg,
            document(r#"<circle r="3"/>"#)
        );
        assert!(answer(BACK, LARGE, drawn).is_ok());
        assert_eq!(answer(2, LIST, drawn).unwrap_err().message(), NO_SUCH_SIDE);
        assert_eq!(
            answer(FRONT, 2, drawn).unwrap_err().message(),
            NO_SUCH_DETAIL
        );
        assert_eq!(
            answer(FRONT, LIST, |_, _| None).unwrap_err().message(),
            NOT_DRAWN
        );
        assert_eq!(
            answer(FRONT, LIST, |_, _| Some(document("<script/>")))
                .unwrap_err()
                .message(),
            NOT_AN_ELEMENT
        );
        // HALVES: two other tokens, on a side and at a size there is.
        assert_eq!(
            halves(9, FRONT, LIST, 3, 4).unwrap(),
            Coin {
                svg: String::new(),
                halves: Some(Halves { left: 3, right: 4 })
            }
        );
        for (left, right) in [(9, 4), (3, 9), (3, 3), (0, 4), (3, 0)] {
            assert_eq!(
                halves(9, FRONT, LIST, left, right).unwrap_err().message(),
                NOT_HALVES
            );
        }
        assert_eq!(
            halves(9, 2, LIST, 3, 4).unwrap_err().message(),
            NO_SUCH_SIDE
        );
        assert_eq!(
            halves(9, FRONT, 2, 3, 4).unwrap_err().message(),
            NO_SUCH_DETAIL
        );
        // One check of every answer: a drawing, or halves, never both.
        let both = Coin {
            svg: document(""),
            halves: Some(Halves { left: 3, right: 4 }),
        };
        assert_eq!(held_to(&both, 9, LIST), Err(NOT_HALVES));
        let neither = Coin::default();
        assert_eq!(held_to(&neither, 9, LIST), Err(NOT_A_DOCUMENT));
        // The side and the detail are handed to the drawing as they were asked.
        let which =
            |side: u8, detail: u8| Some(document(&format!(r#"<circle r="{side}{detail}"/>"#)));
        assert!(answer(BACK, LARGE, which)
            .unwrap()
            .svg
            .contains(r#"r="11""#));
    }
}
