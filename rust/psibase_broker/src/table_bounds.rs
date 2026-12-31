//! THE MOSTS OF A PLUGIN'S TABLE CALL, held in one place for every host.
//!
//! A table call (`table_get`, `table_range`, `table_apply`) is the one way
//! a plugin has anything kept on the device, and what a host keeps it in is
//! one store for every app. So the call is read HERE, once, by the broker,
//! before any host is handed it: one that is over a most is refused whole,
//! to the module that made it, in words that name the most and its figure
//! and nothing of the call. No host is handed it, so nothing of it is
//! written. Every host is behind the broker, so every host refuses the
//! same call with the same words.
//!
//! A CALL THAT DOES NOT READ IS REFUSED HERE TOO. A most holds what was
//! read. Bytes that are not the call's record as the plugin library packs
//! it (they read as it and pack again to the very same bytes) could be read
//! otherwise by a host, and nothing here would then have bounded what that
//! host wrote.
//!
//! THE FIGURES. A key's is the plugin library's; each other is the one the
//! tree has for the like thing:
//!   - a key, [`MAX_KEY`]: the plugin library's figure for a table key. The
//!     library refuses a longer key before it sends the call; a call a
//!     plugin builds by hand is refused here;
//!   - a row, [`MAX_ROW`]: the most a chain holds a service's row to
//!     (`maxValueSize`), which is also the most bytes the broker takes
//!     beside one call (`reflect::MAX_BESIDE_BYTES`);
//!   - a table's name, [`MAX_TABLE_NAME`]: the most of a name an app has
//!     data sealed under (the plugin library's `host::is_seal_name`);
//!   - the writes of one group, [`MAX_WRITES`]: the most rows the browser
//!     host's store asks of its database in one request (`MAX_ROWS` of
//!     idb-table-reads.ts). Not the 64 actions of one transaction
//!     ([`crate::broker::MAX_ACTIONS`]) nor the 100 rows of one page: a
//!     plugin that writes back the page it read, with one row more, is over
//!     both.
//!
//! They bound one call. What one app may have kept altogether is no
//! figure here: that is a count somebody keeps, and nothing keeps one.

use crate::broker::strict;
use psibase_client_plugin::host::api::args;

/// The most bytes of a table's name.
const MAX_TABLE_NAME: usize = 64;
/// The most bytes of a row's key, and of the key a cursor stands for: the
/// plugin library's figure for a table key.
const MAX_KEY: usize = 1024;
/// The most bytes of a row: of the value a write puts, and of the value a
/// write expects to find.
const MAX_ROW: usize = 8 << 20;
/// The most writes that are applied together.
const MAX_WRITES: usize = 1024;

/// Which most a call is over.
enum Over {
    Name,
    Key,
    Row,
    Writes,
}

fn over(len: usize, most: usize, which: Over) -> Option<Over> {
    (len > most).then_some(which)
}

fn name(table: &str) -> Option<Over> {
    over(table.len(), MAX_TABLE_NAME, Over::Name)
}

fn key(key: &[u8]) -> Option<Over> {
    over(key.len(), MAX_KEY, Over::Key)
}

/// A cursor is the hex of a key (the plugin library's `page::cursor_of`):
/// two characters for each byte.
fn cursor(cursor: &Option<String>) -> Option<Over> {
    over(
        cursor.as_ref().map_or(0, String::len),
        2 * MAX_KEY,
        Over::Key,
    )
}

fn row(row: &Option<Vec<u8>>) -> Option<Over> {
    over(row.as_ref().map_or(0, Vec::len), MAX_ROW, Over::Row)
}

/// WHY THE TABLE CALL `method` WITH THE PACKED ARGUMENTS `body` IS NOT
/// HANDED TO A HOST, in words for the module that made it. `None`: it is
/// handed on, as every call that is no table call is (none of those is
/// looked at here). The words name the call, the most and its figure, and
/// hold nothing the module passed.
pub fn refusal(method: &str, body: &[u8]) -> Option<String> {
    let read = match method {
        "table_get" => {
            strict::<args::table_get>(body).map(|get| name(&get.table).or(key(&get.key)))
        }
        "table_range" => strict::<args::table_range>(body).map(|range| {
            name(&range.table)
                .or(cursor(&range.page.after))
                .or(cursor(&range.page.before))
        }),
        "table_apply" => strict::<args::table_apply>(body).map(|apply| {
            over(apply.writes.len(), MAX_WRITES, Over::Writes).or_else(|| {
                apply.writes.iter().find_map(|write| {
                    name(&write.table)
                        .or(key(&write.key))
                        .or(row(&write.value))
                        .or(row(&write.expect))
                })
            })
        }),
        _ => return None,
    };
    let why = match read {
        Ok(None) => return None,
        Ok(Some(Over::Name)) => format!("a table's name is at most {MAX_TABLE_NAME} bytes"),
        Ok(Some(Over::Key)) => format!("a key is at most {MAX_KEY} bytes"),
        Ok(Some(Over::Row)) => format!("a row is at most {MAX_ROW} bytes"),
        Ok(Some(Over::Writes)) => format!("at most {MAX_WRITES} writes are applied together"),
        Err(_) => "unreadable arguments".to_string(),
    };
    Some(format!("{method}: {why}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase_client_plugin::page::Page;
    use psibase_client_plugin::store::Write;

    fn get(table: usize, key: usize) -> Vec<u8> {
        psio::to_pssz(&args::table_get {
            table: "t".repeat(table),
            key: vec![0xab; key],
        })
    }

    /// A page asked with cursors of `after` and `before` characters.
    fn range(table: usize, after: usize, before: usize) -> Vec<u8> {
        psio::to_pssz(&args::table_range {
            table: "t".repeat(table),
            page: Page {
                first: Some(1),
                after: Some("ab".repeat(after / 2)),
                last: None,
                before: Some("cd".repeat(before / 2)),
            },
        })
    }

    fn write(table: usize, key: usize, value: Option<usize>, expect: Option<usize>) -> Write {
        Write {
            table: "t".repeat(table),
            key: vec![0xab; key],
            value: value.map(|len| vec![0xcd; len]),
            check: expect.is_some(),
            expect: expect.map(|len| vec![0xef; len]),
        }
    }

    fn apply(writes: Vec<Write>) -> Vec<u8> {
        psio::to_pssz(&args::table_apply { writes })
    }

    /// A write that is within every most.
    fn small() -> Write {
        write(1, 1, Some(1), None)
    }

    /// One over each most, in each place a call has the bounded thing: in
    /// a write that is not the first of its group too. THE WORDS ARE
    /// WRITTEN OUT HERE, whole: each names its call, its most and the
    /// figure, and holds nothing of what the call carried (not the table's
    /// name, not a byte of a key or of a row).
    #[test]
    fn one_over_a_most_is_refused_in_words_that_name_the_most_and_nothing_of_the_call() {
        let name = |method: &str| format!("{method}: a table's name is at most 64 bytes");
        let key = |method: &str| format!("{method}: a key is at most 1024 bytes");
        let row = "table_apply: a row is at most 8388608 bytes".to_string();
        let cases: Vec<(&str, &str, Vec<u8>, String)> = vec![
            ("a get's table", "table_get", get(65, 1), name("table_get")),
            ("a get's key", "table_get", get(1, 1025), key("table_get")),
            (
                "a page's table",
                "table_range",
                range(65, 2, 2),
                name("table_range"),
            ),
            (
                "the cursor a page is after",
                "table_range",
                range(1, 2050, 2),
                key("table_range"),
            ),
            (
                "the cursor a page is before",
                "table_range",
                range(1, 2, 2050),
                key("table_range"),
            ),
            (
                "a write's table",
                "table_apply",
                apply(vec![small(), write(65, 1, Some(1), None)]),
                name("table_apply"),
            ),
            (
                "a write's key",
                "table_apply",
                apply(vec![small(), write(1, 1025, None, None)]),
                key("table_apply"),
            ),
            (
                "the row a write puts",
                "table_apply",
                apply(vec![small(), write(1, 1, Some((8 << 20) + 1), None)]),
                row.clone(),
            ),
            (
                "the row a write expects",
                "table_apply",
                apply(vec![small(), write(1, 1, None, Some((8 << 20) + 1))]),
                row,
            ),
            (
                "the writes of a group",
                "table_apply",
                apply(vec![small(); 1025]),
                "table_apply: at most 1024 writes are applied together".to_string(),
            ),
        ];
        let said: Vec<(&str, Option<String>)> = cases
            .iter()
            .map(|(case, method, body, _)| (*case, refusal(method, body)))
            .collect();
        let expected: Vec<(&str, Option<String>)> = cases
            .iter()
            .map(|(case, _, _, words)| (*case, Some(words.clone())))
            .collect();
        assert_eq!(said, expected);
    }

    /// Exactly each most, all of them in one call of each kind.
    #[test]
    fn a_call_that_is_exactly_at_every_most_is_handed_on() {
        let mut writes = vec![small(); 1024];
        writes[1023] = write(64, 1024, Some(8 << 20), Some(8 << 20));
        assert_eq!(
            [
                ("table_get", refusal("table_get", &get(64, 1024))),
                (
                    "table_range",
                    refusal("table_range", &range(64, 2048, 2048))
                ),
                ("table_apply", refusal("table_apply", &apply(writes))),
            ],
            [
                ("table_get", None),
                ("table_range", None),
                ("table_apply", None)
            ]
        );
    }

    /// WHAT DOES NOT READ AS THE CALL IS NOT HANDED ON: bytes that are no
    /// record of it, another call's record, and the same call in another
    /// form (here with a member more, which the record does not have: it
    /// reads, and packs again to other bytes). What is no table call is not
    /// looked at, whatever its bytes are.
    #[test]
    fn what_does_not_read_as_the_call_is_refused_and_what_is_no_table_call_is_not_looked_at() {
        let unreadable = |method: &str| Some(format!("{method}: unreadable arguments"));
        let with_a_member_more = psio::to_pssz(&("t".to_string(), vec![7u8], Some(9u32)));
        assert_eq!(
            [
                ("no record", refusal("table_get", &[7])),
                ("no record", refusal("table_range", &[7])),
                ("no record", refusal("table_apply", &[7])),
                (
                    "a get's record as a group of writes",
                    refusal("table_apply", &get(1, 1))
                ),
                (
                    "a get with a member more",
                    refusal("table_get", &with_a_member_more)
                ),
                ("no table call", refusal("query", &[7])),
                ("no table call", refusal("submit", &get(65, 1025))),
            ],
            [
                ("no record", unreadable("table_get")),
                ("no record", unreadable("table_range")),
                ("no record", unreadable("table_apply")),
                (
                    "a get's record as a group of writes",
                    unreadable("table_apply")
                ),
                ("a get with a member more", unreadable("table_get")),
                ("no table call", None),
                ("no table call", None),
            ]
        );
    }
}
