//! Paging: every list is a Relay connection, asked for a page at a time
//! (`first` rows after `after`, or `last` rows before `before`), and no
//! page is longer than [`MAX_ROWS`].
//!
//! A list has one order: its key's. A cursor is a row's key within its
//! list, as hex: opaque to the asker, and still the same place in the list
//! whatever was added or removed since. Nothing can be sorted or filtered
//! by anything else; that would be a read of the whole list.
//!
//! The list of the people somebody has a tie with is kept in TWO indexes
//! of one table (the ties in which the account is the lower of the two
//! names, and those in which it is the higher), each in the list's order
//! `(unit, peer)`. A page of it is read by MERGING the two from the
//! cursor ([`merged`]): at most two rows more than the page has are read,
//! however many ties there are.
//!
//! Nothing here reads a table: the service hands in the rows as iterators.

use psio::graphql::Connection;
use std::ops::Bound;

/// The most rows one page has.
pub const MAX_ROWS: usize = 50;
/// The rows of a page when neither `first` nor `last` is given.
pub const DEFAULT_ROWS: usize = 25;

pub const NOT_A_CURSOR: &str = "not a cursor of this list";
pub const FIRST_OR_LAST: &str = "give `first` or `last`, not both";

/// What was asked of a list whose keys are `K`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slice<K> {
    pub after: Option<K>,
    pub before: Option<K>,
    pub limit: usize,
    /// The rows are the LAST `limit` of the range, not the first.
    pub from_end: bool,
}

/// The page that was asked for. `key`: the key a cursor of this list
/// names, or none if the text is not such a cursor.
pub fn slice<K>(
    first: Option<i32>,
    last: Option<i32>,
    before: &Option<String>,
    after: &Option<String>,
    key: impl Fn(&str) -> Option<K>,
) -> Result<Slice<K>, &'static str> {
    if first.is_some() && last.is_some() {
        return Err(FIRST_OR_LAST);
    }
    let rows = |asked: i32| (asked.max(0) as usize).min(MAX_ROWS);
    let (limit, from_end) = match (first, last) {
        (_, Some(last)) => (rows(last), true),
        (Some(first), None) => (rows(first), false),
        (None, None) => (DEFAULT_ROWS, false),
    };
    let named = |given: &Option<String>| {
        given
            .as_ref()
            .map(|text| key(text).ok_or(NOT_A_CURSOR))
            .transpose()
    };
    Ok(Slice {
        after: named(after)?,
        before: named(before)?,
        limit,
        from_end,
    })
}

impl<K: Ord> Slice<K> {
    /// The range of an index this page lies in: after `after` and before
    /// `before`, within `min..=max` (the whole list). `full`: the index's
    /// key of a list key. None: the two cursors leave nothing between them.
    pub fn bounds<F>(
        &self,
        min: F,
        max: F,
        full: impl Fn(&K) -> F,
    ) -> Option<(Bound<F>, Bound<F>)> {
        if let (Some(after), Some(before)) = (&self.after, &self.before) {
            if after >= before {
                return None;
            }
        }
        Some((
            self.after
                .as_ref()
                .map_or(Bound::Included(min), |key| Bound::Excluded(full(key))),
            self.before
                .as_ref()
                .map_or(Bound::Included(max), |key| Bound::Excluded(full(key))),
        ))
    }
}

/// The rows of a page, in the list's order, and whether the range has more
/// on the side the page was read toward.
#[derive(Debug, PartialEq, Eq)]
pub struct Rows<K, T> {
    pub rows: Vec<(K, T)>,
    pub more: bool,
}

impl<K, T> Rows<K, T> {
    /// The same page with each row made into what is answered, by
    /// something that can fail: the first failure is the page's (a field
    /// that cannot say one of its rows says none of them).
    pub fn each<N, E>(self, mut node: impl FnMut(T) -> Result<N, E>) -> Result<Rows<K, N>, E> {
        Ok(Rows {
            more: self.more,
            rows: self
                .rows
                .into_iter()
                .map(|(key, row)| Ok((key, node(row)?)))
                .collect::<Result<_, E>>()?,
        })
    }
}

/// One page out of two sorted runs of the same list. `a` and `b` each give
/// their rows IN THE DIRECTION OF READING (ascending keys, or descending
/// when `from_end`), from the cursor on. Rows are taken from whichever run
/// is next in that direction until the page is full; one row more on
/// either run is "more". At most `limit + 2` rows are pulled.
pub fn merged<K: Ord, T>(
    a: impl Iterator<Item = (K, T)>,
    b: impl Iterator<Item = (K, T)>,
    limit: usize,
    from_end: bool,
) -> Rows<K, T> {
    let (mut a, mut b) = (a.peekable(), b.peekable());
    let mut rows = Vec::with_capacity(limit.min(MAX_ROWS));
    let mut more = false;
    loop {
        let from_a = match (a.peek(), b.peek()) {
            (None, None) => break,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            // Ascending: the smaller key is next. Descending: the larger.
            (Some(x), Some(y)) => (x.0 <= y.0) != from_end,
        };
        if rows.len() == limit {
            more = true;
            break;
        }
        rows.extend(if from_a { a.next() } else { b.next() });
    }
    if from_end {
        rows.reverse();
    }
    Rows { rows, more }
}

/// One page of a list that is one run.
pub fn taken<K: Ord, T>(
    run: impl Iterator<Item = (K, T)>,
    limit: usize,
    from_end: bool,
) -> Rows<K, T> {
    merged(run, std::iter::empty(), limit, from_end)
}

/// A page as a connection. "More" on the side the page was not read toward
/// is told by whether a cursor was given on that side.
pub fn connection<K, T, N>(
    rows: Rows<K, T>,
    asked: &Slice<K>,
    cursor: impl Fn(&K) -> String,
    mut node: impl FnMut(T) -> N,
) -> Connection<N> {
    let (previous, next) = if asked.from_end {
        (rows.more, asked.before.is_some())
    } else {
        (asked.after.is_some(), rows.more)
    };
    Connection::new(
        rows.rows
            .into_iter()
            .map(|(key, row)| (cursor(&key), node(row))),
        previous,
        next,
    )
}

/// A page with nothing in it.
pub fn nothing<K, N>(asked: &Slice<K>) -> Connection<N> {
    Connection::new(
        std::iter::empty(),
        asked.after.is_some() && !asked.from_end,
        asked.before.is_some() && asked.from_end,
    )
}

// ---------------------------------------------------------------------
// The cursors of the three lists

fn hex(bytes: &[u8]) -> String {
    psio::hex::to_hex_lower(bytes)
}

/// A tie's place among somebody's ties: its unit's code, then the other
/// account's number. (Two bytes, then eight: the order of the indexes.)
pub fn person_cursor(key: &(u16, u64)) -> String {
    let mut bytes = key.0.to_be_bytes().to_vec();
    bytes.extend_from_slice(&key.1.to_be_bytes());
    hex(&bytes)
}

pub fn person_key(cursor: &str) -> Option<(u16, u64)> {
    if cursor.len() != 20 {
        return None;
    }
    let bytes = psio::hex::from_hex(cursor).ok()?;
    if bytes.len() != 10 {
        return None;
    }
    let (unit, peer) = bytes.split_at(2);
    Some((
        u16::from_be_bytes(unit.try_into().ok()?),
        u64::from_be_bytes(peer.try_into().ok()?),
    ))
}

/// A history entry's place: its number.
pub fn id_cursor(id: &u64) -> String {
    hex(&id.to_be_bytes())
}

pub fn id_key(cursor: &str) -> Option<u64> {
    if cursor.len() != 16 {
        return None;
    }
    Some(u64::from_be_bytes(
        psio::hex::from_hex(cursor).ok()?.try_into().ok()?,
    ))
}

/// A request's place: its name (32 bytes).
pub fn hash_cursor(hash: &[u8; 32]) -> String {
    hex(hash)
}

pub fn hash_key(cursor: &str) -> Option<[u8; 32]> {
    if cursor.len() != 64 {
        return None;
    }
    psio::hex::from_hex(cursor).ok()?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    type Key = (u16, u64);

    // Three units, by their codes: the list's order is the codes' order.
    const JPY: u16 = 392;
    const USD: u16 = 840;
    const PSI: u16 = 1002;

    fn k(unit: u16, peer: u64) -> Key {
        (unit, peer)
    }

    /// A list of ties split over two indexes as the table splits it: a tie
    /// is in `low` when the peer's number is above the asker's (the asker
    /// is the lower name), in `high` otherwise.
    struct Ties {
        low: Vec<Key>,
        high: Vec<Key>,
        /// How many rows the last page pulled from the two indexes.
        pulled: std::cell::Cell<usize>,
    }

    const ME: u64 = 500;

    impl Ties {
        fn of(all: &[Key]) -> Ties {
            let mut low: Vec<Key> = all.iter().filter(|key| key.1 > ME).cloned().collect();
            let mut high: Vec<Key> = all.iter().filter(|key| key.1 < ME).cloned().collect();
            low.sort();
            high.sort();
            Ties {
                low,
                high,
                pulled: Default::default(),
            }
        }

        /// The page, read as the service reads it: each index from the
        /// cursor on, in the direction asked, merged.
        fn page(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<&str>,
            after: Option<&str>,
        ) -> Result<Connection<Key>, &'static str> {
            let asked = slice(
                first,
                last,
                &before.map(str::to_string),
                &after.map(str::to_string),
                person_key,
            )?;
            let Some((from, to)) = asked.bounds(k(0, 0), k(u16::MAX, u64::MAX), Key::clone) else {
                return Ok(nothing(&asked));
            };
            self.pulled.set(0);
            let within = |index: &[Key]| -> Vec<(Key, Key)> {
                let inside = |key: &&Key| {
                    (match &from {
                        Bound::Included(min) => *key >= min,
                        Bound::Excluded(min) => *key > min,
                        Bound::Unbounded => true,
                    }) && (match &to {
                        Bound::Included(max) => *key <= max,
                        Bound::Excluded(max) => *key < max,
                        Bound::Unbounded => true,
                    })
                };
                index
                    .iter()
                    .filter(inside)
                    .map(|key| (key.clone(), key.clone()))
                    .collect()
            };
            let counted = |rows: Vec<(Key, Key)>, back: bool| {
                let rows: Box<dyn Iterator<Item = (Key, Key)>> = if back {
                    Box::new(rows.into_iter().rev())
                } else {
                    Box::new(rows.into_iter())
                };
                rows.inspect(|_| self.pulled.set(self.pulled.get() + 1))
            };
            let rows = merged(
                counted(within(&self.low), asked.from_end),
                counted(within(&self.high), asked.from_end),
                asked.limit,
                asked.from_end,
            );
            Ok(connection(rows, &asked, person_cursor, |key| key))
        }
    }

    fn keys(page: &Connection<Key>) -> Vec<Key> {
        page.edges.iter().map(|edge| edge.node.clone()).collect()
    }

    fn sample() -> (Vec<Key>, Ties) {
        // Three units; peers on both sides of the asker in each.
        let mut all = Vec::new();
        for unit in [JPY, USD, PSI] {
            for peer in [3, 120, 499, 501, 777, 9_000_000_000_000_000_000] {
                all.push(k(unit, peer));
            }
        }
        all.sort();
        let ties = Ties::of(&all);
        assert!(!ties.low.is_empty() && !ties.high.is_empty());
        (all, ties)
    }

    #[test]
    fn the_two_indexes_are_read_as_one_list_in_key_order() {
        let (all, ties) = sample();
        let page = ties.page(Some(50), None, None, None).unwrap();
        assert_eq!(keys(&page), all);
        assert_eq!(
            (
                page.page_info.has_previous_page,
                page.page_info.has_next_page
            ),
            (false, false)
        );
        let page = ties.page(None, Some(50), None, None).unwrap();
        assert_eq!(keys(&page), all);
        assert_eq!(
            (
                page.page_info.has_previous_page,
                page.page_info.has_next_page
            ),
            (false, false)
        );
    }

    #[test]
    fn pages_follow_one_another_forward_without_a_gap_or_a_repeat() {
        let (all, ties) = sample();
        for size in [1, 2, 5, 7, 18, 19] {
            let (mut seen, mut after) = (Vec::new(), None::<String>);
            loop {
                let page = ties.page(Some(size), None, None, after.as_deref()).unwrap();
                assert!(
                    ties.pulled.get() <= size as usize + 2,
                    "a page of {size} pulled {}",
                    ties.pulled.get()
                );
                assert_eq!(page.page_info.has_previous_page, after.is_some());
                seen.extend(keys(&page));
                if !page.page_info.has_next_page {
                    break;
                }
                assert_eq!(page.edges.len(), size as usize);
                after = page.page_info.end_cursor.clone();
            }
            assert_eq!(seen, all, "pages of {size}");
        }
    }

    #[test]
    fn pages_follow_one_another_backward_without_a_gap_or_a_repeat() {
        let (all, ties) = sample();
        for size in [1, 2, 5, 7, 18, 19] {
            let (mut seen, mut before) = (Vec::new(), None::<String>);
            loop {
                let page = ties
                    .page(None, Some(size), before.as_deref(), None)
                    .unwrap();
                assert!(ties.pulled.get() <= size as usize + 2);
                assert_eq!(page.page_info.has_next_page, before.is_some());
                // Each page is in the list's order; the pages go toward the start.
                let mut rows = keys(&page);
                rows.extend(seen);
                seen = rows;
                if !page.page_info.has_previous_page {
                    break;
                }
                before = page.page_info.start_cursor.clone();
            }
            assert_eq!(seen, all, "pages of {size}");
        }
    }

    #[test]
    fn a_cursor_is_a_place_even_when_its_row_is_gone() {
        let (all, ties) = sample();
        // The cursor of a tie that is in neither index any more.
        let gone = person_cursor(&k(USD, 300));
        let after: Vec<Key> = all
            .iter()
            .filter(|key| **key > k(USD, 300))
            .cloned()
            .collect();
        assert_eq!(
            keys(&ties.page(Some(50), None, None, Some(&gone)).unwrap()),
            after
        );
        let before: Vec<Key> = all
            .iter()
            .filter(|key| **key < k(USD, 300))
            .cloned()
            .collect();
        assert_eq!(
            keys(&ties.page(None, Some(50), Some(&gone), None).unwrap()),
            before
        );
        // Between two cursors; and two cursors with nothing between them.
        let (from, to) = (person_cursor(&k(JPY, 501)), person_cursor(&k(USD, 120)));
        let between: Vec<Key> = all
            .iter()
            .filter(|key| **key > k(JPY, 501) && **key < k(USD, 120))
            .cloned()
            .collect();
        assert_eq!(
            keys(&ties.page(Some(50), None, Some(&to), Some(&from)).unwrap()),
            between
        );
        assert!(keys(&ties.page(Some(50), None, Some(&from), Some(&to)).unwrap()).is_empty());
    }

    #[test]
    fn a_page_is_held_to_its_size() {
        let none = None;
        let asked = slice(None, None, &none, &none, person_key).unwrap();
        assert_eq!((asked.limit, asked.from_end), (DEFAULT_ROWS, false));
        assert_eq!(
            slice(Some(100_000), None, &none, &none, person_key)
                .unwrap()
                .limit,
            MAX_ROWS
        );
        assert_eq!(
            slice(Some(-5), None, &none, &none, person_key)
                .unwrap()
                .limit,
            0
        );
        assert!(
            slice(None, Some(3), &none, &none, person_key)
                .unwrap()
                .from_end
        );
        assert_eq!(
            slice(Some(1), Some(1), &none, &none, person_key),
            Err(FIRST_OR_LAST)
        );
        // A page of none still says whether there is anything.
        let (_, ties) = sample();
        let page = ties.page(Some(0), None, None, None).unwrap();
        assert!(page.edges.is_empty() && page.page_info.has_next_page);
        // More rows than a page: 60 ties, 50 and then 10.
        let many: Vec<Key> = (0..60)
            .map(|n| k(PSI, 470 + n))
            .filter(|key| key.1 != ME)
            .collect();
        let ties = Ties::of(&many);
        let first = ties.page(Some(1000), None, None, None).unwrap();
        assert_eq!(
            (first.edges.len(), first.page_info.has_next_page),
            (MAX_ROWS, true)
        );
        let rest = ties
            .page(
                Some(1000),
                None,
                None,
                first.page_info.end_cursor.as_deref(),
            )
            .unwrap();
        assert_eq!(
            (rest.edges.len(), rest.page_info.has_next_page),
            (many.len() - MAX_ROWS, false)
        );
    }

    #[test]
    fn only_a_cursor_of_the_list_is_taken() {
        let key = k(USD, 0x0102030405060708);
        assert_eq!(person_cursor(&key), "03480102030405060708");
        assert_eq!(person_key("03480102030405060708"), Some(key));
        // Any ten bytes are a place in the list, whether a unit has that
        // code or not: the lowest and the highest there can be.
        assert_eq!(person_key(&"00".repeat(10)), Some(k(0, 0)));
        assert_eq!(person_key(&"ff".repeat(10)), Some(k(u16::MAX, u64::MAX)));
        for bad in [
            "",
            "00",
            "zz",
            "03480102030405060708ff",
            "034801020304050607",
            "0348010203040506070",
            "0348010203040506070g",
            "5053490102030405060708",
            &"41".repeat(21),
        ] {
            assert_eq!(person_key(bad), None, "{bad}");
            assert_eq!(
                slice(Some(1), None, &None, &Some(bad.to_string()), person_key),
                Err(NOT_A_CURSOR),
                "{bad}"
            );
        }
        assert_eq!(id_cursor(&258), "0000000000000102");
        assert_eq!(id_key("0000000000000102"), Some(258));
        for bad in [
            "",
            "102",
            "garbage",
            "000000000000010g",
            "00000000000001020",
        ] {
            assert_eq!(id_key(bad), None, "{bad}");
        }
        let hash = [0xab; 32];
        assert_eq!(hash_cursor(&hash), "ab".repeat(32));
        assert_eq!(hash_key(&hash_cursor(&hash)), Some(hash));
        for bad in [
            "",
            "ab",
            &"ab".repeat(31),
            &"ab".repeat(33),
            &"zz".repeat(32),
        ] {
            assert_eq!(hash_key(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_single_run_is_paged_from_either_end() {
        let ids: Vec<(u64, u64)> = (1..=7).map(|id| (id, id)).collect();
        let page = |first, last, before: Option<u64>, after: Option<u64>| {
            let asked = slice(
                first,
                last,
                &before.map(|id| id_cursor(&id)),
                &after.map(|id| id_cursor(&id)),
                id_key,
            )
            .unwrap();
            let inside = |id: u64| {
                asked.after.map_or(true, |after| id > after)
                    && asked.before.map_or(true, |before| id < before)
            };
            let run: Vec<(u64, u64)> = ids.iter().copied().filter(|(id, _)| inside(*id)).collect();
            let rows = if asked.from_end {
                taken(run.into_iter().rev(), asked.limit, true)
            } else {
                taken(run.into_iter(), asked.limit, false)
            };
            let page = connection(rows, &asked, id_cursor, |id| id);
            (
                page.edges.iter().map(|edge| edge.node).collect::<Vec<_>>(),
                page.page_info.has_previous_page,
                page.page_info.has_next_page,
            )
        };
        // The newest three, then the three before them, then the last one.
        assert_eq!(
            page(None, Some(3), None, None),
            (vec![5, 6, 7], true, false)
        );
        assert_eq!(
            page(None, Some(3), Some(5), None),
            (vec![2, 3, 4], true, true)
        );
        assert_eq!(page(None, Some(3), Some(2), None), (vec![1], false, true));
        assert_eq!(
            page(Some(3), None, None, Some(5)),
            (vec![6, 7], true, false)
        );
    }

    /// A page whose rows are made into what is answered by something that
    /// can fail: all of them, in order, with what the page said of "more";
    /// or the first failure, and then no row.
    #[test]
    fn a_page_one_of_whose_rows_cannot_be_said_fails_whole() {
        let rows = || Rows {
            rows: vec![(1u64, 10u64), (2, 20), (3, 30)],
            more: true,
        };
        assert_eq!(
            rows().each(|row| Ok::<_, &str>(row + 1)),
            Ok(Rows {
                rows: vec![(1, 11), (2, 21), (3, 31)],
                more: true
            })
        );
        let mut asked = Vec::new();
        assert_eq!(
            rows().each(|row| {
                asked.push(row);
                if row == 20 {
                    Err("the second cannot be said")
                } else {
                    Ok(row)
                }
            }),
            Err("the second cannot be said")
        );
        assert_eq!(asked, [10, 20], "nothing is asked past the failure");
    }
}
