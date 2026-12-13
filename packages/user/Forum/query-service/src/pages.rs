//! Paging: every list is a Relay connection, asked for a page at a time
//! (`first` rows after `after`, or `last` rows before `before`), and no
//! page is longer than [`MAX_ROWS`].
//!
//! A list is a range of keys, and has one order: its key's. A cursor is a
//! row's key within its list, as hex: opaque to the asker, and still the
//! same place in the list whatever was added or removed since. Nothing
//! can be sorted or filtered by anything else; that would be a read of
//! the whole list. No list has a count for the same reason: the counters
//! are rows of their own (`Stats`, `TopicStats`).

use forum_core::store::{page, Read, Rows, Slice};
use psio::graphql::Connection;

/// The most rows one page has.
pub const MAX_ROWS: usize = 50;
/// The rows of a page when neither `first` nor `last` is given.
pub const DEFAULT_ROWS: usize = 25;

pub const NOT_A_CURSOR: &str = "not a cursor of this list";

/// A cursor: what follows the list's prefix in the row's key.
pub fn cursor(key: &[u8], prefix: &[u8]) -> String {
    psio::hex::to_hex_lower(&key[prefix.len()..])
}

/// The key a cursor names. `width`: the bytes a key of this list has after
/// its prefix; a cursor of any other length is not one of this list.
fn key_of(
    given: &Option<String>,
    prefix: &[u8],
    width: usize,
) -> Result<Option<Vec<u8>>, &'static str> {
    let Some(text) = given else { return Ok(None) };
    if text.len() != width * 2 {
        return Err(NOT_A_CURSOR);
    }
    let rest = psio::hex::from_hex(text).map_err(|_| NOT_A_CURSOR)?;
    let mut key = prefix.to_vec();
    key.extend_from_slice(&rest);
    Ok(Some(key))
}

/// What was asked of a list, as a slice of it.
pub fn slice(
    prefix: &[u8],
    width: usize,
    first: Option<i32>,
    last: Option<i32>,
    before: &Option<String>,
    after: &Option<String>,
) -> Result<Slice, &'static str> {
    if first.is_some() && last.is_some() {
        return Err("give `first` or `last`, not both");
    }
    let rows = |asked: i32| (asked.max(0) as usize).min(MAX_ROWS);
    let (limit, from_end) = match (first, last) {
        (_, Some(last)) => (rows(last), true),
        (Some(first), None) => (rows(first), false),
        (None, None) => (DEFAULT_ROWS, false),
    };
    Ok(Slice {
        after: key_of(after, prefix, width)?,
        before: key_of(before, prefix, width)?,
        limit,
        from_end,
    })
}

/// A page as a connection. Rows are in the list's order whichever end
/// they were taken from. "More" on the side the page was not read toward
/// is told by whether a cursor was given on that side. A row `node` makes
/// nothing of is left out.
pub fn connection<N>(
    rows: Rows,
    asked: &Slice,
    prefix: &[u8],
    mut node: impl FnMut(&[u8], &[u8]) -> Option<N>,
) -> Connection<N> {
    let (previous, next) = if asked.from_end {
        (rows.more, asked.before.is_some())
    } else {
        (asked.after.is_some(), rows.more)
    };
    Connection::new(
        rows.rows
            .iter()
            .filter_map(|(key, value)| Some((cursor(key, prefix), node(key, value)?))),
        previous,
        next,
    )
}

/// The page of the rows under `prefix` that was asked for, as a connection.
pub fn list<N>(
    store: &impl Read,
    prefix: &[u8],
    width: usize,
    first: Option<i32>,
    last: Option<i32>,
    before: &Option<String>,
    after: &Option<String>,
    node: impl FnMut(&[u8], &[u8]) -> Option<N>,
) -> Result<Connection<N>, &'static str> {
    let asked = slice(prefix, width, first, last, before, after)?;
    Ok(connection(
        page(store, prefix, &asked),
        &asked,
        prefix,
        node,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_is_the_rows_key_in_its_list() {
        let prefix = [0u8, 25, 0];
        let key = [0u8, 25, 0, 0, 0, 0, 7, 0, 3];
        assert_eq!(cursor(&key, &prefix), "000000070003");
        assert_eq!(
            key_of(&Some("000000070003".into()), &prefix, 6),
            Ok(Some(key.to_vec()))
        );
        for bad in ["", "00", "zz0000070003", "00000007000300"] {
            assert_eq!(
                key_of(&Some(bad.into()), &prefix, 6),
                Err(NOT_A_CURSOR),
                "{bad}"
            );
        }
        assert_eq!(key_of(&None, &prefix, 6), Ok(None));
    }

    #[test]
    fn a_page_is_held_to_its_size() {
        let none = None;
        let s = slice(&[], 4, None, None, &none, &none).unwrap();
        assert_eq!((s.limit, s.from_end), (DEFAULT_ROWS, false));
        assert_eq!(
            slice(&[], 4, Some(100_000), None, &none, &none)
                .unwrap()
                .limit,
            MAX_ROWS
        );
        assert_eq!(
            slice(&[], 4, Some(-5), None, &none, &none).unwrap().limit,
            0
        );
        assert!(slice(&[], 4, None, Some(3), &none, &none).unwrap().from_end);
        assert_eq!(
            slice(&[], 4, Some(1), Some(1), &none, &none),
            Err("give `first` or `last`, not both")
        );
    }
}
