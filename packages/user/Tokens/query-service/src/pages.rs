//! Paging: every list this service answers is a connection, asked for a
//! page at a time (`first` rows after `after`, or `last` rows before
//! `before`), and no page is longer than [`crate::MAX_IDS`] rows.
//!
//! A cursor is the row's key in its list, as text. So a page asked for
//! again later starts where it started before, whatever was added to or
//! taken from the list in between; and a list has one order, its key's.
//! Nothing here can be sorted or filtered by anything else: that would be
//! a read of the whole list.

use core::ops::Bound;
use psibase::AccountNumber;
use psio::graphql::Connection;
use tokens_core::ledger::{RowKey, Rows, Slice};
use tokens_core::Tid;

/// The rows of a page when neither `first` nor `last` is given.
pub const DEFAULT_ROWS: usize = crate::MAX_IDS;

/// The later of two starts of a stretch.
fn later<K: Ord + Copy>(a: Bound<K>, b: Bound<K>) -> Bound<K> {
    let rank = |bound: &Bound<K>| match bound {
        Bound::Unbounded => None,
        Bound::Included(k) => Some((*k, 0)),
        Bound::Excluded(k) => Some((*k, 1)),
    };
    if rank(&a) >= rank(&b) {
        a
    } else {
        b
    }
}

/// The earlier of two ends of a stretch.
fn earlier<K: Ord + Copy>(a: Bound<K>, b: Bound<K>) -> Bound<K> {
    let rank = |bound: &Bound<K>| match bound {
        Bound::Excluded(k) => (0, Some((*k, 0))),
        Bound::Included(k) => (0, Some((*k, 1))),
        Bound::Unbounded => (1, None),
    };
    if rank(&a) <= rank(&b) {
        a
    } else {
        b
    }
}

/// What was asked of a list, as a slice of it. `within` is the stretch
/// the list is held to before any cursor (one token's rows, or all).
/// `after` and `before` are cursors already read as keys.
///
/// `first`: that many rows from the start of the stretch, after `after`.
/// `last`: that many from its end, before `before`. Both: refused ("give
/// `first` or `last`, not both"). Neither: the first [`DEFAULT_ROWS`].
/// A size above [`crate::MAX_IDS`] is taken as that, and one below 0 as
/// 0. A cursor leaves its own row out, and both cursors may be given
/// with either size: the page is then taken from between them.
pub fn slice<K: Ord + Copy>(
    first: Option<i32>,
    last: Option<i32>,
    after: Option<K>,
    before: Option<K>,
    within: (Bound<K>, Bound<K>),
) -> Result<Slice<K>, &'static str> {
    if first.is_some() && last.is_some() {
        return Err("give `first` or `last`, not both");
    }
    let rows = |asked: i32| (asked.max(0) as usize).min(crate::MAX_IDS);
    let (limit, from_end) = match (first, last) {
        (_, Some(last)) => (rows(last), true),
        (Some(first), None) => (rows(first), false),
        (None, None) => (DEFAULT_ROWS, false),
    };
    Ok(Slice {
        from: later(within.0, after.map_or(Bound::Unbounded, Bound::Excluded)),
        to: earlier(within.1, before.map_or(Bound::Unbounded, Bound::Excluded)),
        limit,
        from_end,
    })
}

/// A page as a connection. Rows are in the list's order whichever end
/// they were taken from. "More" on the side the page was not read toward
/// is told by whether a cursor was given on that side.
///
/// So for a page read forward (`first`, or neither), `hasNextPage` is
/// whether the stretch has rows after the page, and `hasPreviousPage` is
/// whether `after` was given. For a page read from the end (`last`),
/// `hasPreviousPage` is whether it has rows before the page, and
/// `hasNextPage` whether `before` was given. `cursor` writes a row's
/// key as its cursor; `node` makes what the edge carries.
pub fn connection<K, T, N>(
    rows: Rows<K, T>,
    from_end: bool,
    had_after: bool,
    had_before: bool,
    cursor: impl Fn(&K) -> String,
    node: impl Fn(K, T) -> N,
) -> Connection<N> {
    let (previous, next) = if from_end {
        (rows.more, had_before)
    } else {
        (had_after, rows.more)
    };
    Connection::new(
        rows.rows
            .into_iter()
            .map(|(key, row)| (cursor(&key), node(key, row))),
        previous,
        next,
    )
}

// ---- cursors: a row's key, as text ----

/// The cursor of a token in a list of tokens (`issuedTokens`): its
/// number in decimal digits, "7".
pub fn token_cursor(token: &Tid) -> String {
    token.to_string()
}

/// A token's number from its cursor. `None` (not a cursor) for anything
/// but 1 to 10 decimal digits that fit 32 bits: no sign, no space.
pub fn token_from_cursor(text: &str) -> Option<Tid> {
    // Digits only: `parse` alone would take a sign.
    if text.is_empty() || text.len() > 10 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// An account from its name in a cursor, as its number. `None` where the
/// text is not exactly an account's name as the chain writes it ("Bob"
/// is not).
fn account_from_cursor(text: &str) -> Option<u64> {
    let account = AccountNumber::from_exact(text).ok()?;
    Some(account.value)
}

/// `token/account/kind/tag`: a row in one of its two accounts' lists;
/// the account is the other one of the address.
///
/// So in `mine` (the beneficiary's list) the account is the row's
/// trustee, and in `heldByMe` (the trustee's list) its beneficiary. The
/// token, the kind and the tag are decimal numbers, the account its
/// name: `7/bob/2/0` has no tag (0 is "none", and the only one).
pub fn row_cursor(key: &RowKey) -> String {
    format!(
        "{}/{}/{}/{}",
        key.0,
        AccountNumber::new(key.1),
        key.2,
        key.3
    )
}

/// A tag from its part of a cursor: 1 to 20 decimal digits that fit 64
/// bits, written the one way a number is (no sign, no space, no leading
/// zero but "0" itself).
fn tag_from_cursor(text: &str) -> Option<u64> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if !digits || (text.len() > 1 && text.starts_with('0')) {
        return None;
    }
    text.parse().ok()
}

/// A row's key from its cursor (`row_cursor`). `None` (not a cursor)
/// unless the text is exactly four parts divided by `/`: a token's
/// number, an account's name, a kind from 0 to 255, and a tag in decimal
/// digits. The key need not be of a row that exists.
pub fn row_from_cursor(text: &str) -> Option<RowKey> {
    let mut parts = text.split('/');
    let key = (
        token_from_cursor(parts.next()?)?,
        account_from_cursor(parts.next()?)?,
        parts.next()?.parse::<u8>().ok()?,
        tag_from_cursor(parts.next()?)?,
    );
    parts.next().is_none().then_some(key)
}

/// A cursor a caller gave, read with `read`; one that is not a key of
/// the list is refused, not taken for the list's start.
pub fn cursor<K>(
    given: &Option<String>,
    read: impl Fn(&str) -> Option<K>,
) -> Result<Option<K>, &'static str> {
    match given {
        None => Ok(None),
        Some(text) => read(text).map(Some).ok_or("not a cursor of this list"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_is_the_rows_key_and_reads_back() {
        let bob = psibase::account!("bob").value;
        let tag = 0xfeed_0000_0000_0007_u64;
        assert_eq!(token_from_cursor(&token_cursor(&7)), Some(7));
        // No tag is 0, written as 0: there is no other "none".
        assert_eq!(row_cursor(&(7, bob, 2, 0)), "7/bob/2/0");
        assert_eq!(row_from_cursor("7/bob/2/0"), Some((7, bob, 2, 0)));
        assert_eq!(
            row_cursor(&(7, bob, 33, tag)),
            "7/bob/33/18369338455114121223"
        );
        assert_eq!(
            row_from_cursor("7/bob/33/18446744073709551615"),
            Some((7, bob, 33, u64::MAX))
        );
        assert_eq!(
            row_from_cursor(&row_cursor(&(7, bob, 33, tag))),
            Some((7, bob, 33, tag))
        );
        // What is not a key is not a cursor.
        for bad in [
            "",
            "x",
            "-1",
            "+1",
            "7/bob",
            "7/bob/2",
            // The empty text was "no tag" once: it is no tag's text now.
            "7/bob/2/",
            "7/bob/2/0/",
            "7/Bob/2/0",
            "7/bob/300/0",
            "7/bob/2/zz",
            "7/bob/2/ff",
            "7/bob/2/+1",
            "7/bob/2/007",
            // One more than 64 bits hold.
            "7/bob/2/18446744073709551616",
            "99999999999/bob/2/0",
        ] {
            assert_eq!(row_from_cursor(bad), None, "{bad}");
        }
        assert_eq!(token_from_cursor("+1"), None);
        assert_eq!(
            cursor(&Some("nope".to_string()), token_from_cursor),
            Err("not a cursor of this list")
        );
        assert_eq!(cursor(&None, token_from_cursor), Ok(None));
    }

    #[test]
    fn a_page_is_a_slice_of_the_list_held_to_its_stretch_and_its_size() {
        let all = (Bound::Unbounded, Bound::Unbounded);
        // Nothing asked: the first rows, as many as one page may have.
        assert_eq!(
            slice::<u32>(None, None, None, None, all),
            Ok(Slice::first(crate::MAX_IDS))
        );
        assert_eq!(
            slice(Some(10), None, Some(4u32), None, all),
            Ok(Slice::after(4, 10))
        );
        // No page is longer than the most a query may return, or shorter than nothing.
        assert_eq!(
            slice::<u32>(Some(100_000), None, None, None, all)
                .unwrap()
                .limit,
            crate::MAX_IDS
        );
        assert_eq!(
            slice::<u32>(Some(-5), None, None, None, all).unwrap().limit,
            0
        );
        assert_eq!(
            slice::<u32>(Some(1), Some(1), None, None, all),
            Err("give `first` or `last`, not both")
        );
        // From the end, before a cursor.
        let back = slice(None, Some(3), None, Some(9u32), all).unwrap();
        assert_eq!(
            (back.from, back.to, back.limit, back.from_end),
            (Bound::Unbounded, Bound::Excluded(9), 3, true)
        );
        // One token's stretch holds whatever the cursors say.
        let one = (Bound::Included(20u32), Bound::Included(29u32));
        let s = slice(Some(5), None, Some(3), Some(100), one).unwrap();
        assert_eq!((s.from, s.to), (Bound::Included(20), Bound::Included(29)));
        let s = slice(Some(5), None, Some(24), Some(27), one).unwrap();
        assert_eq!((s.from, s.to), (Bound::Excluded(24), Bound::Excluded(27)));
        // A cursor at the stretch's own first key still leaves that row out.
        let s = slice(Some(5), None, Some(20), None, one).unwrap();
        assert_eq!(s.from, Bound::Excluded(20));
        let s = slice(None, Some(5), None, Some(29), one).unwrap();
        assert_eq!(s.to, Bound::Excluded(29));
    }
}
