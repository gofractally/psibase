//! Every list is a connection: the GraphQL pagination protocol, the same in
//! a plugin's methods, in a table's ranges and toward the node.

use crate::{Error, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::collections::BTreeMap;
use std::ops::Bound;

/// The most rows of one page, whatever is asked for.
pub const MAX_PAGE: u32 = 100;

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
    pub after: Option<Vec<u8>>,
    pub last: Option<u32>,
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
}

/// The scan a [`Page`] asks for: its cursors, which are the hex of keys
/// ([`cursor_of`]), as the keys. An empty cursor is none, as it is
/// wherever a `Page` is read; text that is no cursor is refused.
impl TryFrom<&Page> for ScanPage {
    type Error = Error;
    fn try_from(page: &Page) -> Result<Self> {
        page.size()?;
        let cursor = |text: &Option<String>| {
            text.as_deref()
                .filter(|c| !c.is_empty())
                .map(key_of)
                .transpose()
        };
        Ok(Self {
            first: page.first,
            after: cursor(&page.after)?,
            last: page.last,
            before: cursor(&page.before)?,
        })
    }
}

/// A table row and its binary key.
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
    pub cursor: Vec<u8>,
}

/// Pagination flags and the binary keys at each end of the result.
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
    pub start_cursor: Vec<u8>,
    pub end_cursor: Vec<u8>,
}

/// The packed response of a binary table scan.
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
    pub edges: Vec<ScanEdge>,
    pub page_info: ScanPageInfo,
    pub block: u32,
}

impl ScanConnection {
    /// The same page as a plugin's own methods hand one on: each key as
    /// the cursor a [`Page`] takes ([`cursor_of`]), nothing else changed.
    pub fn into_connection(self) -> Connection<Vec<u8>> {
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
                start_cursor: cursor_of(&self.page_info.start_cursor),
                end_cursor: cursor_of(&self.page_info.end_cursor),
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

/// A cursor over keys that are bytes: their hex.
pub fn cursor_of(key: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(key.len() * 2);
    for byte in key {
        text.push(DIGITS[(byte >> 4) as usize] as char);
        text.push(DIGITS[(byte & 15) as usize] as char);
    }
    text
}

pub fn key_of(cursor: &str) -> Result<Vec<u8>> {
    let bytes = cursor.as_bytes();
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    if bytes.len() % 2 != 0 {
        return Err(Error::new("not a cursor"));
    }
    bytes
        .chunks(2)
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect::<Option<Vec<u8>>>()
        .ok_or_else(|| Error::new("not a cursor"))
}

/// A page of a map ordered by key bytes. The cursor of a row is the hex of
/// its key, so a cursor stays good while rows come and go around it.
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
    fn nodes(c: &Connection<u8>) -> Vec<u8> {
        c.nodes().copied().collect()
    }

    #[test]
    fn forward_pages_cover_the_list_once() {
        let m = map(7);
        let a = page_of(&m, &Page::first(3), |_, v| *v).unwrap();
        assert_eq!(nodes(&a), [0, 1, 2]);
        assert!(a.page_info.has_next_page && !a.page_info.has_previous_page);
        let b = page_of(&m, &Page::after(3, &a.page_info.end_cursor), |_, v| *v).unwrap();
        assert_eq!(nodes(&b), [3, 4, 5]);
        assert!(b.page_info.has_next_page && b.page_info.has_previous_page);
        let c = page_of(&m, &Page::after(3, &b.page_info.end_cursor), |_, v| *v).unwrap();
        assert_eq!(nodes(&c), [6]);
        assert!(!c.page_info.has_next_page);
    }

    #[test]
    fn backward_pages() {
        let m = map(5);
        let a = page_of(&m, &Page::last(2), |_, v| *v).unwrap();
        assert_eq!(nodes(&a), [3, 4]);
        assert!(a.page_info.has_previous_page && !a.page_info.has_next_page);
        let b = page_of(&m, &Page::before(10, &a.page_info.start_cursor), |_, v| *v).unwrap();
        assert_eq!(nodes(&b), [0, 1, 2]);
        assert!(!b.page_info.has_previous_page && b.page_info.has_next_page);
    }

    #[test]
    fn a_page_has_a_size_and_a_cap() {
        let m = map(3);
        assert!(page_of(&m, &Page::default(), |_, v| *v).is_err());
        let big: BTreeMap<Vec<u8>, u8> =
            (0..150u16).map(|i| (i.to_be_bytes().to_vec(), 0)).collect();
        assert_eq!(
            page_of(&big, &Page::first(1000), |_, v| *v)
                .unwrap()
                .edges
                .len(),
            MAX_PAGE as usize
        );
        assert!(page_of(&m, &Page::after(1, "zz"), |_, v| *v).is_err());
    }
}
