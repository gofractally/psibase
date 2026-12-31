//! Every list is a connection: the GraphQL pagination protocol, the same in
//! a plugin's methods, in a table's ranges and toward the node.
//!
//! # Every most of a table call, in one list
//!
//! Nothing a module hands a host is without a bound. Nothing a host
//! hands back is either, FROM A STORE THAT IS WITHIN THE BOUNDS: one
//! written only through this crate's calls, or one its host held to them
//! when it loaded it (WHAT A HOST HOLDS FOR A STORE IT LOADS, below).
//! Each most is a constant of this module, with the function that says
//! in fixed words when it is passed:
//!
//! - A table's NAME: at most 64 bytes. [`MAX_TABLE_NAME`];
//!   [`name_out_of_bounds`].
//! - A KEY: at most 1024 bytes. [`MAX_KEY`]; [`key_out_of_bounds`].
//! - A ROW's value: at most 8,388,608 bytes. [`MAX_VALUE`];
//!   [`value_out_of_bounds`].
//! - The WRITES of one `table_apply`: at most 1024. [`MAX_WRITES`];
//!   [`crate::store::writes_out_of_bounds`], which holds a whole group:
//!   its count, each write's name, key, value and expected value, and
//!   what the group packs to.
//! - One CALL's packed arguments: at most 33,554,432 bytes.
//!   [`MAX_TABLE_CALL`]; [`table_call_too_long`], which takes a length.
//! - The rows of one PAGE, their values together: at most 33,554,432
//!   bytes. [`MAX_PAGE_BYTES`]; no words, because a page is not refused
//!   for it: it ENDS before the row that would pass it
//!   ([`crate::store::Store::scan`]).
//!
//! (And the rows of one page are at most [`MAX_PAGE`], 100, whatever is
//! asked.)
//!
//! WHO HOLDS THEM. [`crate::Table`] before anything is sent, and
//! [`crate::store::Store`] before anything is read or written, so a host
//! that answers `table_get`, `table_scan` and `table_apply` from a `Store`
//! refuses unasked. A host that keeps its rows otherwise calls the
//! functions, and refuses in their words. The name, the key and the value
//! are of a table of EITHER kind (a table that changes kind takes the same
//! rows). The count and the call's most are of one `table_apply`, the host
//! call: a group for a transient table never leaves the module's own
//! memory and is held to neither.
//!
//! WHAT ONLY A HOST CAN HOLD: the call's most BEFORE the arguments are
//! unpacked. This crate does not see a body arrive at a host; the host
//! calls [`table_call_too_long`] on the length that came, first.
//!
//! WHAT A HOST HOLDS FOR A STORE IT LOADS. The calls hold what they are
//! handed; they do not look at the rows a store already has. A store
//! written only through [`crate::store::Store::apply`] never holds a
//! name, a key or a value over its most. A store that a host LOADS (from
//! a file, or from anywhere it did not write in this run) may: the host
//! calls [`crate::store::Store::out_of_bounds`] once, at the load, and
//! refuses the store in the words it is answered.

use crate::{Error, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::BTreeMap;
use std::ops::Bound;

/// The most rows of one page, whatever is asked for.
pub const MAX_PAGE: u32 = 100;

// (Every most of a table call is listed in this module's doc, at the top.)

/// The most bytes of a table's NAME.
pub const MAX_TABLE_NAME: usize = 64;

/// Why a table's name is out of bounds, in fixed words; `None`: within
/// it. No type carries a name's bound (it is an argument by itself in
/// `table_get` and `table_scan`): this function is the rule.
pub fn name_out_of_bounds(name: &str) -> Option<&'static str> {
    // The words say MAX_TABLE_NAME's figure a second time: a test holds
    // the two together (`a_tables_name_is_at_most_64_bytes`).
    (name.len() > MAX_TABLE_NAME).then_some("a table's name is at most 64 bytes")
}

/// The most bytes of a table row's VALUE (the row as it packs), and of
/// the value a conditional write expects: the crate's one 8 MiB, which is
/// also the most a stream's item is ([`crate::live::MAX_ITEM_BYTES`]). It
/// is that constant, named here beside the other three: not a second
/// figure.
///
/// On [`crate::store::Write`] the two members carry
/// `#[psio(max = 8388608)]` (the attribute takes a figure, not a name; a
/// test holds it to this constant), so whoever unpacks a write is refused
/// a longer value by psio.
pub const MAX_VALUE: usize = crate::live::MAX_ITEM_BYTES;

/// Why a row's value is out of bounds, in fixed words; `None`: within it.
pub fn value_out_of_bounds(value: &[u8]) -> Option<&'static str> {
    // The words say MAX_VALUE's figure a second time: a test holds the
    // two together (`a_rows_value_is_at_most_eight_mebibytes`).
    (value.len() > MAX_VALUE).then_some("a table row's value is at most 8 MiB")
}

/// The most writes of one `table_apply`: of one group handed to a host.
/// No type carries it (the list is the call's argument by itself):
/// [`crate::store::writes_out_of_bounds`] is the rule, over a whole group.
pub const MAX_WRITES: usize = 1024;

/// The most bytes the packed ARGUMENTS of one table call are
/// (`table_get`, `table_scan`, `table_apply`): the body of the call as it
/// crosses to the host. 32 MiB.
///
/// A MOST OF THE WHOLE, because the members' own mosts do not bound it: a
/// group may be [`MAX_WRITES`] writes of [`MAX_VALUE`] each, gigabytes
/// with every write within its bounds. (A get and a scan cannot pass it
/// while their members are within theirs; a group of writes can.)
///
/// WHO HOLDS IT. A HOST, on the length of the body that came, BEFORE it
/// unpacks or copies any of it: [`table_call_too_long`]. Only the host
/// can do that: this crate does not see a body arrive. What the crate
/// holds by itself is a GROUP as it would pack
/// ([`crate::store::writes_out_of_bounds`] counts it; nothing is packed
/// for the count): [`crate::Table`] before anything is sent, and
/// [`crate::store::Store::apply`] before anything is written, which is
/// after its host unpacked the group.
pub const MAX_TABLE_CALL: usize = 32 << 20;

/// The most bytes the rows of ONE PAGE are, their values together (the
/// keys are not counted): what a host hands back for one `table_scan`.
/// 32 MiB. Without it a page within every other most is 100 rows of
/// 8 MiB.
///
/// A PAGE IS NOT REFUSED FOR IT: IT ENDS EARLY. [`crate::store::Store::scan`]
/// ends the page before the row that would pass the most, hands at least
/// one row where the scan selects one, and says truly that rows lie
/// beyond: a next page going forward, a previous one going backward, with
/// the two ends of what it handed. SO A PAGE OF FEWER ROWS THAN WERE
/// ASKED FOR IS NOT THE END OF THE LIST: whether more rows lie beyond is
/// what `has_next_page` and `has_previous_page` say, and nothing else. A
/// host that keeps its rows otherwise ends its pages by the same rule.
///
/// ONE ROW IS ALWAYS WITHIN THE MOST in a store written through `apply`,
/// which takes no row over [`MAX_VALUE`], and in a store its host held to
/// [`crate::store::Store::out_of_bounds`] when it loaded it. A store that
/// was loaded and NOT held to it may hold a longer row, and the scan
/// hands that row out, alone: a scan looks at a row's length only to end
/// a page.
pub const MAX_PAGE_BYTES: usize = 32 << 20;

/// Why a table call whose arguments are `packed` bytes is too long, in
/// fixed words; `None`: it is within [`MAX_TABLE_CALL`]. For a host, on
/// the length of the body that came, BEFORE it unpacks any of it; a group
/// it has unpacked, or one a module is about to send, is held by
/// [`crate::store::writes_out_of_bounds`], which says the same words.
pub fn table_call_too_long(packed: usize) -> Option<&'static str> {
    // The words say MAX_TABLE_CALL's figure a second time: a test holds
    // the two together (`one_table_call_is_at_most_32_mebibytes_packed`).
    (packed > MAX_TABLE_CALL).then_some("the packed arguments of one table call are at most 32 MiB")
}

/// The most bytes of a table row's KEY, in a table of either kind. A key
/// is what a row is found by and what a page is asked from.
///
/// WHERE IT IS HELD. On the types, wherever a key is a member: the two
/// bounds of a [`ScanPage`], the key of a [`ScanEdge`], the two ends of a
/// [`ScanPageInfo`] and the key of a [`crate::store::Write`] carry
/// `#[psio(max = 1024)]`, so whoever unpacks one is refused a longer key
/// by psio. (The attribute takes a figure and not a name: it is this
/// constant's, and a test holds them together.) Where a key is an argument
/// by itself (`table_get`) no type carries it: [`crate::store::Store`]
/// holds it in a get, a page and a group of writes, so a host that
/// answers from one refuses unasked, and a host that keeps its rows
/// otherwise MUST CALL [`key_out_of_bounds`]. A module is refused before
/// anything is sent: [`crate::Table`] holds every key of a get, a put, an
/// erase and a scan to it.
pub const MAX_KEY: usize = 1024;

/// Why a key is out of bounds, in fixed words; `None`: within it. The one
/// statement of the rule's words: for a module before it sends, and for a
/// host that takes a key no type holds (see [`MAX_KEY`]).
pub fn key_out_of_bounds(key: &[u8]) -> Option<&'static str> {
    // The words say MAX_KEY's figure a second time: a test holds the two
    // together (`a_key_is_at_most_1024_bytes_wherever_one_is_handed_over`).
    (key.len() > MAX_KEY).then_some("a table's key is at most 1024 bytes")
}

/// Which page: `first` rows after the cursor `after`, or `last` rows before
/// the cursor `before`. A size is always given. Cursors are opaque: only
/// what an earlier answer handed out.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Page {
    /// How many rows to return from the front of the list, or from after
    /// the cursor `after`; at most 100. Not given together with `last`.
    pub first: Option<u32>,
    /// A cursor an earlier answer handed out: the page asked with `first`
    /// starts after that row. Absent: from the start of the list.
    pub after: Option<String>,
    /// How many rows to return from the back of the list, or from before
    /// the cursor `before`; at most 100. Not given together with `first`.
    pub last: Option<u32>,
    /// A cursor an earlier answer handed out: the page asked with `last`
    /// ends before that row. Absent: from the end of the list.
    pub before: Option<String>,
}

impl Page {
    pub fn first(n: u32) -> Page {
        Page {
            first: Some(n),
            ..Page::default()
        }
    }
    pub fn after(n: u32, cursor: impl Into<String>) -> Page {
        Page {
            first: Some(n),
            after: Some(cursor.into()),
            ..Page::default()
        }
    }
    pub fn last(n: u32) -> Page {
        Page {
            last: Some(n),
            ..Page::default()
        }
    }
    pub fn before(n: u32, cursor: impl Into<String>) -> Page {
        Page {
            last: Some(n),
            before: Some(cursor.into()),
            ..Page::default()
        }
    }
    /// The size and direction asked for: `(n, true)` from the front,
    /// `(n, false)` from the back. Refuses a page with no size or with both.
    pub fn size(&self) -> Result<(usize, bool)> {
        page_size(self.first, self.last)
    }
}

fn page_size(first: Option<u32>, last: Option<u32>) -> Result<(usize, bool)> {
    match (first, last) {
        (Some(n), None) => Ok((n.min(MAX_PAGE) as usize, true)),
        (None, Some(n)) => Ok((n.min(MAX_PAGE) as usize, false)),
        (None, None) => Err(Error::new("a page needs a size: `first` or `last`")),
        _ => Err(Error::new(
            "a page is `first` (+ `after`) or `last` (+ `before`), not both",
        )),
    }
}

/// A bounded table scan. Both bounds are exclusive. A present empty
/// byte string is a real key, distinct from a missing bound.
///
/// WHAT A PERSISTENT TABLE IS READ BY (`table_scan`): the cursors are the
/// rows' KEYS, as bytes. Nothing is text on the way to the host or back.
///
/// A bound is a key and is at most [`MAX_KEY`] bytes, held on the type.
/// (All of this record is bounded, so its places are 2 bytes wide, not 4.)
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    psio::PsszView,
    ToPsszSchema,
    JsonText,
)]
pub struct ScanPage {
    pub first: Option<u32>,
    #[psio(max = 1024)]
    pub after: Option<Vec<u8>>,
    pub last: Option<u32>,
    #[psio(max = 1024)]
    pub before: Option<Vec<u8>>,
}

impl ScanPage {
    pub fn first(n: u32) -> Self {
        Self {
            first: Some(n),
            ..Self::default()
        }
    }

    pub fn last(n: u32) -> Self {
        Self {
            last: Some(n),
            ..Self::default()
        }
    }

    pub fn size(&self) -> Result<(usize, bool)> {
        page_size(self.first, self.last)
    }

    /// Why one of the two bounds is out of a key's bounds
    /// ([`key_out_of_bounds`]); `None`: both are within them, or absent.
    pub fn out_of_bounds(&self) -> Option<&'static str> {
        [&self.after, &self.before]
            .into_iter()
            .flatten()
            .find_map(|key| key_out_of_bounds(key))
    }
}

/// The scan a [`Page`] asks for: its cursors, which are the hex of keys
/// ([`cursor_of`]), as the keys. Text that is no cursor is refused
/// ([`key_of`]), AND SO IS THE EMPTY TEXT: it is not "no cursor" (that is
/// said by giving none) and it is not the empty key, which text cannot
/// name at all.
impl TryFrom<&Page> for ScanPage {
    type Error = Error;
    fn try_from(page: &Page) -> Result<Self> {
        page.size()?;
        let cursor = |text: &Option<String>| text.as_deref().map(key_of).transpose();
        Ok(Self {
            first: page.first,
            after: cursor(&page.after)?,
            last: page.last,
            before: cursor(&page.before)?,
        })
    }
}

/// A table row and its binary key (at most [`MAX_KEY`] bytes, held on the
/// type).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    psio::PsszView,
    ToPsszSchema,
    JsonText,
)]
pub struct ScanEdge {
    pub node: Vec<u8>,
    #[psio(max = 1024)]
    pub cursor: Vec<u8>,
}

/// Pagination flags and the binary keys at each end of the result.
///
/// THE TWO ENDS ARE OPTIONAL: none says the page has no rows. An end that
/// is there and empty is the EMPTY KEY's row, a row like any other; so a
/// reader that pages on from an end never asks "after the empty key" by
/// mistake for "from where an empty page stood".
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    psio::PsszView,
    ToPsszSchema,
    JsonText,
)]
#[psio(rename_all = "camelCase")]
pub struct ScanPageInfo {
    pub has_next_page: bool,
    pub has_previous_page: bool,
    /// The key of the page's first row. None: the page has no rows.
    #[psio(max = 1024)]
    pub start_cursor: Option<Vec<u8>>,
    /// The key of the page's last row. None: the page has no rows.
    #[psio(max = 1024)]
    pub end_cursor: Option<Vec<u8>>,
}

/// The packed response of a binary table scan.
///
/// The rows are at most [`MAX_PAGE`], held on the type
/// (`#[psio(max = 100)]`: the attribute takes a figure, and a test holds
/// it to the constant): whoever unpacks an answer is refused a longer one
/// by psio, before any row of it is looked at. (A row's bytes have no
/// bound on this type, so the record's places stay 4 wide and its bytes
/// are as they were.)
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    psio::PsszView,
    ToPsszSchema,
    JsonText,
)]
#[psio(rename_all = "camelCase")]
pub struct ScanConnection {
    #[psio(max = 100)]
    pub edges: Vec<ScanEdge>,
    pub page_info: ScanPageInfo,
    pub block: u32,
}

impl ScanConnection {
    /// The same page as a plugin's own methods hand one on: each key as
    /// the cursor a [`Page`] takes ([`cursor_of`]), nothing else changed.
    /// An end that is none (a page of no rows) is the empty text, as a
    /// [`PageInfo`] says it.
    ///
    /// TEXT CANNOT NAME THE EMPTY KEY: its row's cursor comes out as the
    /// empty text too, which no `Page` takes ([`key_of`] refuses it). A
    /// table that has a row under the empty key is paged by keys
    /// ([`crate::Table::scan`]).
    pub fn into_connection(self) -> Connection<Vec<u8>> {
        let text = |end: Option<Vec<u8>>| end.as_deref().map(cursor_of).unwrap_or_default();
        Connection {
            edges: self
                .edges
                .into_iter()
                .map(|edge| Edge {
                    node: edge.node,
                    cursor: cursor_of(&edge.cursor),
                })
                .collect(),
            page_info: PageInfo {
                has_next_page: self.page_info.has_next_page,
                has_previous_page: self.page_info.has_previous_page,
                start_cursor: text(self.page_info.start_cursor),
                end_cursor: text(self.page_info.end_cursor),
            },
            block: self.block,
        }
    }
}

/// Where a page stands in its list: whether there are rows after it and
/// before it, and the cursors of its first and last rows.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(rename_all = "camelCase")]
pub struct PageInfo {
    /// Whether the list has rows after the last row of this page.
    pub has_next_page: bool,
    /// Whether the list has rows before the first row of this page.
    pub has_previous_page: bool,
    /// The cursor of the first row of this page; empty for a page with no
    /// rows.
    pub start_cursor: String,
    /// The cursor of the last row of this page; empty for a page with no
    /// rows.
    pub end_cursor: String,
}

/// One row of a page, with the cursor that names its place in the list.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Edge<T> {
    /// The row itself.
    pub node: T,
    /// The cursor of this row: what `after` or `before` of a later call
    /// takes to continue from it.
    pub cursor: String,
}

/// A page of a list. `block` is the block it was read at where it comes
/// from the chain, and 0 where it does not.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(rename_all = "camelCase")]
pub struct Connection<T> {
    /// The rows of the page, in the list's order, each with its cursor.
    pub edges: Vec<Edge<T>>,
    /// Whether there are rows after and before this page, and the cursors
    /// of its two ends.
    pub page_info: PageInfo,
    /// The block the page was read at where it comes from the chain; 0
    /// where it does not.
    pub block: u32,
}

impl<T> Default for Connection<T> {
    fn default() -> Self {
        Connection {
            edges: Vec::new(),
            page_info: PageInfo::default(),
            block: 0,
        }
    }
}

impl<T> Connection<T> {
    /// The same page of something else.
    pub fn map<U>(self, mut f: impl FnMut(T) -> U) -> Connection<U> {
        Connection {
            edges: self
                .edges
                .into_iter()
                .map(|e| Edge {
                    node: f(e.node),
                    cursor: e.cursor,
                })
                .collect(),
            page_info: self.page_info,
            block: self.block,
        }
    }
    pub fn try_map<U>(self, mut f: impl FnMut(T) -> Result<U>) -> Result<Connection<U>> {
        let mut edges = Vec::with_capacity(self.edges.len());
        for e in self.edges {
            edges.push(Edge {
                node: f(e.node)?,
                cursor: e.cursor,
            });
        }
        Ok(Connection {
            edges,
            page_info: self.page_info,
            block: self.block,
        })
    }
    pub fn nodes(&self) -> impl Iterator<Item = &T> {
        self.edges.iter().map(|e| &e.node)
    }
    pub fn at_block(mut self, block: u32) -> Self {
        self.block = block;
        self
    }
}

/// A cursor over keys that are bytes: their hex, in `0-9` and `a-f`.
pub fn cursor_of(key: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(key.len() * 2);
    for byte in key {
        text.push(DIGITS[(byte >> 4) as usize] as char);
        text.push(DIGITS[(byte & 15) as usize] as char);
    }
    text
}

/// The key a text cursor stands for. STRICT, so that one key has one text
/// and `cursor_of(&key_of(c)?) == c` for every text taken: an even number
/// of the digits `0-9` and `a-f` (no upper case), and AT LEAST ONE byte.
/// The empty text is not a cursor: it is what a page with no rows has for
/// its ends, and taken for the empty key it would ask "after the least
/// row" where "from the start" was meant. Anything else is refused as
/// "not a cursor".
pub fn key_of(cursor: &str) -> Result<Vec<u8>> {
    let bytes = cursor.as_bytes();
    let digit = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    };
    if bytes.is_empty() || bytes.len() % 2 != 0 {
        return Err(Error::new("not a cursor"));
    }
    bytes
        .chunks(2)
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect::<Option<Vec<u8>>>()
        .ok_or_else(|| Error::new("not a cursor"))
}

/// A page of a map ordered by key bytes, by TEXT cursors: what a plugin
/// hands its own caller of a list it holds in memory that is no table (the
/// wallet's plugin pages a token's accounts so). The cursor of a row is
/// the hex of its key, so a cursor stays good while rows come and go
/// around it.
///
/// THE SAME READ AS A TABLE'S PAGE, not another: the page's cursors become
/// keys ([`key_of`]: strict, and the empty text is no cursor), the one
/// windowing selects the rows, and each key is made its text again. So
/// text cannot name a row under the empty key here either, and a bound
/// over a key's length is refused as a table's is.
///
/// A MAP MAY HOLD A KEY NO CURSOR CAN BE ([`MAX_KEY`]: nothing holds a map
/// that is no table to it). A page that would hand such a row out is
/// refused in the key's words ([`key_out_of_bounds`]): its cursor would be
/// one the next page is refused with.
pub fn page_of<V, T>(
    map: &BTreeMap<Vec<u8>, V>,
    page: &Page,
    mut node: impl FnMut(&[u8], &V) -> T,
) -> Result<Connection<T>> {
    let window = window(map, &ScanPage::try_from(page)?)?;
    let edges: Vec<_> = window
        .rows
        .into_iter()
        .map(|(k, v)| Edge {
            node: node(k, v),
            cursor: cursor_of(k),
        })
        .collect();
    Ok(Connection {
        page_info: PageInfo {
            has_next_page: window.has_next_page,
            has_previous_page: window.has_previous_page,
            start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
            end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
        },
        edges,
        block: 0,
    })
}

/// The rows of a map that a scan selects, and whether rows lie beyond them.
///
/// `after` at or above `before` selects nothing AND SAYS NOTHING LIES ON
/// EITHER SIDE (both flags false), though rows may: a scan between two
/// bounds that leave no room is not a place in the list to page on from.
/// A scan with no size, with both, or with a bound over a key's length
/// ([`key_out_of_bounds`]) is refused in words; and so is one that SELECTS
/// a row whose own key is over that length: a row is handed out with its
/// key as its cursor, and that one could not be paged on from.
pub(crate) struct Window<'a, V> {
    pub rows: Vec<(&'a Vec<u8>, &'a V)>,
    pub has_next_page: bool,
    pub has_previous_page: bool,
}

pub(crate) fn window<'a, V>(
    map: &'a BTreeMap<Vec<u8>, V>,
    page: &ScanPage,
) -> Result<Window<'a, V>> {
    let (size, forward) = page.size()?;
    if let Some(words) = page.out_of_bounds() {
        return Err(Error::new(words));
    }
    let after = page.after.as_deref();
    let before = page.before.as_deref();
    if matches!((after, before), (Some(a), Some(b)) if a >= b) {
        return Ok(Window {
            rows: Vec::new(),
            has_next_page: false,
            has_previous_page: false,
        });
    }
    let low = after.map_or(Bound::Unbounded, Bound::Excluded);
    let high = before.map_or(Bound::Unbounded, Bound::Excluded);
    let range = map.range::<[u8], _>((low, high));
    let mut rows: Vec<(&Vec<u8>, &V)>;
    let more;
    if forward {
        rows = range.take(size + 1).collect();
        more = rows.len() > size;
        rows.truncate(size);
    } else {
        rows = range.rev().take(size + 1).collect();
        more = rows.len() > size;
        rows.truncate(size);
        rows.reverse();
    }
    if let Some(words) = rows.iter().find_map(|(key, _)| key_out_of_bounds(key)) {
        return Err(Error::new(words));
    }
    Ok(Window {
        rows,
        has_next_page: if forward {
            more
        } else {
            before.is_some_and(|b| map.last_key_value().is_some_and(|(k, _)| k.as_slice() >= b))
        },
        has_previous_page: if forward {
            after.is_some_and(|a| {
                map.first_key_value()
                    .is_some_and(|(k, _)| k.as_slice() <= a)
            })
        } else {
            more
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(n: u8) -> BTreeMap<Vec<u8>, u8> {
        (0..n).map(|i| (vec![i], i)).collect()
    }
    fn nodes(w: &Window<u8>) -> Vec<u8> {
        w.rows.iter().map(|(_, v)| **v).collect()
    }
    fn end(w: &Window<u8>) -> Vec<u8> {
        w.rows.last().expect("a row").0.clone()
    }
    fn start(w: &Window<u8>) -> Vec<u8> {
        w.rows.first().expect("a row").0.clone()
    }
    fn after(n: u32, key: Vec<u8>) -> ScanPage {
        ScanPage {
            after: Some(key),
            ..ScanPage::first(n)
        }
    }

    #[test]
    fn forward_pages_cover_the_list_once() {
        let m = map(7);
        let a = window(&m, &ScanPage::first(3)).unwrap();
        assert_eq!(nodes(&a), [0, 1, 2]);
        assert!(a.has_next_page && !a.has_previous_page);
        let b = window(&m, &after(3, end(&a))).unwrap();
        assert_eq!(nodes(&b), [3, 4, 5]);
        assert!(b.has_next_page && b.has_previous_page);
        let c = window(&m, &after(3, end(&b))).unwrap();
        assert_eq!(nodes(&c), [6]);
        assert!(!c.has_next_page);
    }

    #[test]
    fn backward_pages() {
        let m = map(5);
        let a = window(&m, &ScanPage::last(2)).unwrap();
        assert_eq!(nodes(&a), [3, 4]);
        assert!(a.has_previous_page && !a.has_next_page);
        let b = window(
            &m,
            &ScanPage {
                before: Some(start(&a)),
                ..ScanPage::last(10)
            },
        )
        .unwrap();
        assert_eq!(nodes(&b), [0, 1, 2]);
        assert!(!b.has_previous_page && b.has_next_page);
    }

    #[test]
    fn a_page_has_a_size_and_a_cap() {
        let m = map(3);
        assert!(window(&m, &ScanPage::default()).is_err());
        let big: BTreeMap<Vec<u8>, u8> =
            (0..150u16).map(|i| (i.to_be_bytes().to_vec(), 0)).collect();
        assert_eq!(
            window(&big, &ScanPage::first(1000)).unwrap().rows.len(),
            MAX_PAGE as usize
        );
        // Text that is no cursor never becomes a scan.
        assert!(ScanPage::try_from(&Page::after(1, "zz")).is_err());
    }

    /// THE FAULT THIS CATCHES: a map paged by text through another
    /// windowing than a table's (a bound taken as inclusive, the empty
    /// text taken for a cursor), or with cursors that are not the keys.
    #[test]
    fn a_maps_page_by_text_is_the_scans_rows_with_each_key_as_its_hex() {
        let m = map(5);
        let cursors = |c: &Connection<u8>| -> Vec<String> {
            c.edges.iter().map(|e| e.cursor.clone()).collect()
        };
        let a = page_of(&m, &Page::first(2), |_, v| *v).unwrap();
        assert_eq!(a.nodes().copied().collect::<Vec<_>>(), [0, 1]);
        assert_eq!(cursors(&a), ["00", "01"]);
        assert_eq!(
            (
                a.page_info.start_cursor.as_str(),
                a.page_info.end_cursor.as_str()
            ),
            ("00", "01")
        );
        assert!(a.page_info.has_next_page && !a.page_info.has_previous_page);
        // After a row's cursor: that row is left out.
        let b = page_of(&m, &Page::after(2, &a.page_info.end_cursor), |_, v| *v).unwrap();
        assert_eq!(b.nodes().copied().collect::<Vec<_>>(), [2, 3]);
        assert!(b.page_info.has_next_page && b.page_info.has_previous_page);
        let back = page_of(&m, &Page::before(10, "03"), |k, _| k.to_vec()).unwrap();
        assert_eq!(back.nodes().cloned().collect::<Vec<_>>(), [[0], [1], [2]]);
        // A page of no rows has the empty text for its ends, and the
        // empty text is NOT a cursor to page on from.
        let none = page_of(&m, &Page::after(2, "04"), |_, v| *v).unwrap();
        assert!(none.edges.is_empty());
        assert_eq!(none.page_info.end_cursor, "");
        for text in ["", "zz", "0A", "0"] {
            let refused = page_of(&m, &Page::after(2, text), |_, v| *v).expect_err(text);
            assert_eq!(refused.to_string(), "not a cursor", "{text:?}");
        }
        assert!(page_of(&m, &Page::default(), |_, v| *v).is_err());
    }

    /// THE FAULT THIS CATCHES: a row handed out under a cursor that the
    /// same function refuses when the next page is asked from it.
    #[test]
    fn a_page_that_would_hand_out_a_key_over_the_most_is_refused() {
        let words = "a table's key is at most 1024 bytes";
        // A key of the most bytes is handed out, and paged on from.
        let mut m: BTreeMap<Vec<u8>, u8> = map(3);
        m.insert(vec![9; MAX_KEY], 9);
        let all = page_of(&m, &Page::first(10), |_, v| *v).unwrap();
        assert_eq!(all.nodes().copied().collect::<Vec<_>>(), [0, 1, 2, 9]);
        let on = page_of(&m, &Page::after(10, &all.page_info.end_cursor), |_, v| *v).unwrap();
        assert!(on.edges.is_empty() && !on.page_info.has_next_page);
        // One byte more: the page that would hand the row out is refused,
        // by text and by keys, forward and backward.
        m.insert(vec![9; MAX_KEY + 1], 10);
        for page in [Page::first(10), Page::last(1), Page::after(10, "02")] {
            let refused = page_of(&m, &page, |_, v| *v).expect_err("the long key's row");
            assert_eq!(refused.to_string(), words, "{page:?}");
        }
        for page in [ScanPage::first(10), ScanPage::last(1)] {
            let refused = window(&m, &page).err().expect("the long key's row");
            assert_eq!(refused.to_string(), words, "{page:?}");
        }
        // A page that does not reach the row is answered, and says truly
        // that rows lie after it.
        let before = page_of(&m, &Page::first(4), |_, v| *v).unwrap();
        assert_eq!(before.nodes().copied().collect::<Vec<_>>(), [0, 1, 2, 9]);
        assert!(before.page_info.has_next_page);
    }

    #[test]
    fn one_key_has_one_text() {
        for key in [vec![0u8], vec![0x0a, 0xff], vec![0xab; 40]] {
            let text = cursor_of(&key);
            assert_eq!(key_of(&text).unwrap(), key);
            assert_eq!(cursor_of(&key_of(&text).unwrap()), text);
        }
        // Upper case would be a second text for the same key; the empty
        // text would be a text for the empty key.
        for text in ["0A", "FF", "aB", "", "a", "0g", "é1"] {
            let refused = key_of(text).expect_err(text);
            assert_eq!(refused.to_string(), "not a cursor", "{text:?}");
        }
        assert_eq!(key_of("0a").unwrap(), [0x0a]);
    }
}
