//! THE MOSTS OF A PLUGIN'S TABLE CALL, held in one place for every host.
//!
//! A table call (`table_get`, `table_scan`, `table_apply`) is the one way
//! a plugin has anything kept on the device, and what a host keeps it in is
//! one store for every app. So the call is read HERE, once, by the broker,
//! before any host is handed it: one that is over a most is refused whole,
//! to the module that made it, in words that hold nothing of the call
//! (they name the most and its figure where a figure or a function holds
//! it, and say that the arguments do not read where a record's type does:
//! which is which, below). No host is handed it, so nothing of it is
//! written. Every host is behind the broker, so every host refuses the
//! same call with the same words.
//!
//! THE WHOLE CALL HAS A MOST, [`MAX_CALL`], AND IT IS HELD FIRST: the
//! length of the packed arguments is compared with it before anything of
//! them is read, so what is read below, and packed again to be compared,
//! is never longer than it. The other mosts bound each member of a call;
//! this one bounds the call.
//!
//! A CALL THAT DOES NOT READ IS REFUSED HERE TOO. A most holds what was
//! read. Bytes that are not the call's record as the plugin library packs
//! it (they read as it and pack again to the very same bytes) could be read
//! otherwise by a host, and nothing here would then have bounded what that
//! host wrote.
//!
//! A KEY'S MOST AND A ROW'S MOST ARE THE PLUGIN LIBRARY'S (`page::MAX_KEY`,
//! `page::MAX_VALUE`), and no figure for either is here. The library's
//! `Table` refuses a longer key or row before it sends a call, but a
//! module need not be built on the library, so the broker's check is the
//! check. Which function refuses where:
//!   - a scan's two bounds, a write's key, the value a write puts and the
//!     value a write expects to find are members of the library's records,
//!     whose types carry the most (a row's most is of EACH of a write's
//!     two values, not of them together): psio refuses a longer one at the
//!     unpack (in `strict`), and the call is refused as every call that
//!     does not read is;
//!   - a get's key is an argument by itself, which no type holds: the
//!     library's `page::key_out_of_bounds` is asked in [`refusal`], and
//!     the refusal is in its words.
//!
//! THE OTHER FIGURES are this module's own:
//!   - a table's name, [`MAX_TABLE_NAME`]: its LENGTH alone is held here
//!     (a name of no bytes passes, and so does every character). It is the
//!     figure of the longest name an app has data sealed under (the plugin
//!     library's `host::is_seal_name`, which holds more than a length);
//!   - the writes of one group, [`MAX_WRITES`]: the most rows the browser
//!     host's store asks of its database in one request (`MAX_ROWS` of
//!     idb-table-reads.ts). Not the 64 actions of one transaction
//!     ([`crate::broker::MAX_ACTIONS`]) nor the 100 rows of one page: a
//!     plugin that writes back the page it read, with one row more, is over
//!     both.
//!
//! A PAGE'S SIZE is not held here: a size over a page's most is not
//! refused by anybody, a store takes it as the most (`page::MAX_PAGE`).
//!
//! They bound one call. What one app may have kept altogether is no
//! figure here: that is a count somebody keeps, and nothing keeps one.

use crate::broker::strict;
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::page::key_out_of_bounds;

/// The most bytes of one table call's packed arguments, all of them
/// together: 32 MiB. (Seen by the crate: the most of an envelope a module
/// sends is made from it, `send_bounds`.)
pub(crate) const MAX_CALL: usize = 32 << 20;
/// The most bytes of a table's name.
const MAX_TABLE_NAME: usize = 64;
/// The most writes that are applied together.
const MAX_WRITES: usize = 1024;

/// Which most a call is over.
enum Over {
    Name,
    /// A key that no type holds: the plugin library's words for it.
    Key(&'static str),
    Writes,
}

fn over(len: usize, most: usize, which: Over) -> Option<Over> {
    (len > most).then_some(which)
}

fn name(table: &str) -> Option<Over> {
    over(table.len(), MAX_TABLE_NAME, Over::Name)
}

/// WHY THE TABLE CALL `method` WITH THE PACKED ARGUMENTS `body` IS NOT
/// HANDED TO A HOST, in words for the module that made it. `None`: it is
/// handed on, as every call that is no table call is (none of those is
/// looked at here). The words name the call and either the most with its
/// figure or that the arguments do not read, and hold nothing the module
/// passed.
pub fn refusal(method: &str, body: &[u8]) -> Option<String> {
    // The whole call's most, by the length alone: nothing of a call that
    // is over it is read.
    let a_table_call = matches!(method, "table_get" | "table_scan" | "table_apply");
    if a_table_call && body.len() > MAX_CALL {
        return Some(format!(
            "{method}: a table call's arguments are at most {MAX_CALL} bytes"
        ));
    }
    let read = match method {
        "table_get" => strict::<args::table_get>(body)
            .map(|get| name(&get.table).or(key_out_of_bounds(&get.key).map(Over::Key))),
        "table_scan" => strict::<args::table_scan>(body).map(|scan| name(&scan.table)),
        "table_apply" => strict::<args::table_apply>(body).map(|apply| {
            over(apply.writes.len(), MAX_WRITES, Over::Writes)
                .or_else(|| apply.writes.iter().find_map(|write| name(&write.table)))
        }),
        _ => return None,
    };
    let why = match read {
        Ok(None) => return None,
        Ok(Some(Over::Name)) => format!("a table's name is at most {MAX_TABLE_NAME} bytes"),
        Ok(Some(Over::Key(words))) => words.to_string(),
        Ok(Some(Over::Writes)) => format!("at most {MAX_WRITES} writes are applied together"),
        Err(_) => "unreadable arguments".to_string(),
    };
    Some(format!("{method}: {why}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase_client_plugin::page::{ScanPage, MAX_KEY, MAX_VALUE};
    use psibase_client_plugin::store::Write;

    fn get(table: usize, key: usize) -> Vec<u8> {
        psio::to_pssz(&args::table_get {
            table: "t".repeat(table),
            key: vec![0xab; key],
        })
    }

    /// A page asked after a key of `after` bytes and before one of
    /// `before` bytes.
    fn scan(table: usize, after: usize, before: usize) -> Vec<u8> {
        psio::to_pssz(&args::table_scan {
            table: "t".repeat(table),
            page: ScanPage {
                first: Some(1),
                after: Some(vec![0xab; after]),
                last: None,
                before: Some(vec![0xcd; before]),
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

    /// One over each most that is a figure or a function here, in each
    /// place a call has the bounded thing: in a write that is not the first
    /// of its group too. THE WORDS ARE WRITTEN OUT HERE, whole: each names
    /// its call, its most and the figure, and holds nothing of what the
    /// call carried (not the table's name, not a byte of a key or of a
    /// row). A get's key is refused in the plugin library's own words.
    #[test]
    fn one_over_a_most_is_refused_in_words_that_name_the_most_and_nothing_of_the_call() {
        let name = |method: &str| format!("{method}: a table's name is at most 64 bytes");
        let cases: Vec<(&str, &str, Vec<u8>, String)> = vec![
            ("a get's table", "table_get", get(65, 1), name("table_get")),
            (
                "a get's key",
                "table_get",
                get(1, MAX_KEY + 1),
                "table_get: a table's key is at most 1024 bytes".to_string(),
            ),
            (
                "a page's table",
                "table_scan",
                scan(65, 1, 1),
                name("table_scan"),
            ),
            (
                "a write's table",
                "table_apply",
                apply(vec![small(), write(65, 1, Some(1), None)]),
                name("table_apply"),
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

    /// A KEY THAT IS A MEMBER OF A RECORD IS HELD BY THE RECORD'S TYPE: one
    /// byte over a key's most, a scan's bound (either of the two) and a
    /// write's key (in a write that is not the first of its group) do not
    /// read, and the call is refused as every call that does not read is.
    #[test]
    fn a_scans_bound_and_a_writes_key_one_byte_over_a_keys_most_do_not_read() {
        let unreadable = |method: &str| Some(format!("{method}: unreadable arguments"));
        assert_eq!(
            [
                (
                    "the key a page is after",
                    refusal("table_scan", &scan(1, MAX_KEY + 1, 1))
                ),
                (
                    "the key a page is before",
                    refusal("table_scan", &scan(1, 1, MAX_KEY + 1))
                ),
                (
                    "a write's key",
                    refusal(
                        "table_apply",
                        &apply(vec![small(), write(1, MAX_KEY + 1, None, None)])
                    )
                ),
            ],
            [
                ("the key a page is after", unreadable("table_scan")),
                ("the key a page is before", unreadable("table_scan")),
                ("a write's key", unreadable("table_apply")),
            ]
        );
    }

    /// A ROW IS HELD BY THE RECORD'S TYPE TOO: one byte over a row's most,
    /// the value a write puts and the value a write expects to find (each
    /// in a write that is not the first of its group) do not read, and the
    /// call is refused as every call that does not read is. (A row of
    /// exactly the most is handed on: the case below.)
    #[test]
    fn a_row_a_write_puts_or_expects_one_byte_over_a_rows_most_does_not_read() {
        let unreadable = Some("table_apply: unreadable arguments".to_string());
        let one = |write: Write| refusal("table_apply", &apply(vec![small(), write]));
        assert_eq!(
            [
                (
                    "the row a write puts",
                    one(write(1, 1, Some(MAX_VALUE + 1), None))
                ),
                (
                    "the row a write expects",
                    one(write(1, 1, None, Some(MAX_VALUE + 1)))
                ),
            ],
            [
                ("the row a write puts", unreadable.clone()),
                ("the row a write expects", unreadable),
            ]
        );
    }

    /// Exactly each most, each in a call of its own (a key of exactly a
    /// key's most in each of the three calls), and all of them in one
    /// group of writes.
    #[test]
    fn a_call_that_is_exactly_at_a_most_is_handed_on() {
        let one = |write: Write| apply(vec![small(), write]);
        let mut every = vec![small(); 1024];
        every[1023] = write(64, MAX_KEY, Some(8 << 20), Some(8 << 20));
        let cases: Vec<(&str, &str, Vec<u8>)> = vec![
            ("a get's table", "table_get", get(64, 1)),
            ("a get's key", "table_get", get(1, MAX_KEY)),
            ("a page's table", "table_scan", scan(64, 1, 1)),
            ("the key a page is after", "table_scan", scan(1, MAX_KEY, 1)),
            (
                "the key a page is before",
                "table_scan",
                scan(1, 1, MAX_KEY),
            ),
            (
                "a write's table",
                "table_apply",
                one(write(64, 1, Some(1), None)),
            ),
            (
                "a write's key",
                "table_apply",
                one(write(1, MAX_KEY, Some(1), None)),
            ),
            (
                "the row a write puts",
                "table_apply",
                one(write(1, 1, Some(8 << 20), None)),
            ),
            (
                "the row a write expects",
                "table_apply",
                one(write(1, 1, None, Some(8 << 20))),
            ),
            (
                "the writes of a group",
                "table_apply",
                apply(vec![small(); 1024]),
            ),
            ("every most in one group", "table_apply", apply(every)),
        ];
        let said: Vec<(&str, Option<String>)> = cases
            .iter()
            .map(|(case, method, body)| (*case, refusal(method, body)))
            .collect();
        let expected: Vec<(&str, Option<String>)> =
            cases.iter().map(|(case, _, _)| (*case, None)).collect();
        assert_eq!(said, expected);
    }

    /// THE WHOLE CALL'S MOST IS HELD BY THE LENGTH, BEFORE ANYTHING IS
    /// READ. A group of writes whose packed arguments are exactly the most
    /// is read on and, within every other most, handed on; with one byte
    /// more it is refused in the most's words. Bytes that are no record of
    /// a call show that the length is asked first: at exactly the most they
    /// are read (and do not read), one byte over they are refused for
    /// their length, for each of the three calls. What is no table call is
    /// not looked at, however long it is.
    #[test]
    fn a_call_is_read_at_exactly_the_whole_calls_most_and_refused_unread_one_byte_over() {
        // Two writes, three of whose four values are at a row's most; the
        // fourth takes what is left of the call's most.
        let group = |last: usize| {
            apply(vec![
                write(1, 1, Some(8 << 20), Some(8 << 20)),
                write(1, 1, Some(8 << 20), Some(last)),
            ])
        };
        let left = MAX_CALL - group(0).len();
        let (exactly, one_over) = (group(left), group(left + 1));
        let no_record = vec![0xff_u8; MAX_CALL + 1];
        let over = |method: &str| {
            Some(format!(
                "{method}: a table call's arguments are at most 33554432 bytes"
            ))
        };
        let unreadable = |method: &str| Some(format!("{method}: unreadable arguments"));
        assert_eq!(
            (exactly.len(), one_over.len(), left <= MAX_VALUE),
            (MAX_CALL, MAX_CALL + 1, true)
        );
        let mut said = vec![
            ("exactly the most", refusal("table_apply", &exactly)),
            ("one byte over", refusal("table_apply", &one_over)),
        ];
        let mut expected = vec![
            ("exactly the most", None),
            ("one byte over", over("table_apply")),
        ];
        for method in ["table_get", "table_scan", "table_apply"] {
            said.push((
                "no record, exactly the most",
                refusal(method, &no_record[..MAX_CALL]),
            ));
            said.push(("no record, one byte over", refusal(method, &no_record)));
            expected.push(("no record, exactly the most", unreadable(method)));
            expected.push(("no record, one byte over", over(method)));
        }
        said.push(("no table call", refusal("query", &no_record)));
        expected.push(("no table call", None));
        assert_eq!(said, expected);
    }

    /// WHAT DOES NOT READ AS THE CALL IS NOT HANDED ON: bytes that are no
    /// record of it, another call's record, and the same call in another
    /// form (here with a member more, which the record does not have: it
    /// reads, and packs again to other bytes). What is no table call is not
    /// looked at, whatever its bytes are: the page call that was is none.
    #[test]
    fn what_does_not_read_as_the_call_is_refused_and_what_is_no_table_call_is_not_looked_at() {
        let unreadable = |method: &str| Some(format!("{method}: unreadable arguments"));
        let with_a_member_more = psio::to_pssz(&("t".to_string(), vec![7u8], Some(9u32)));
        assert_eq!(
            [
                ("no record", refusal("table_get", &[7])),
                ("no record", refusal("table_scan", &[7])),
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
                ("no table call", refusal("submit", &get(65, MAX_KEY + 1))),
                ("no table call", refusal("table_range", &[7])),
            ],
            [
                ("no record", unreadable("table_get")),
                ("no record", unreadable("table_scan")),
                ("no record", unreadable("table_apply")),
                (
                    "a get's record as a group of writes",
                    unreadable("table_apply")
                ),
                ("a get with a member more", unreadable("table_get")),
                ("no table call", None),
                ("no table call", None),
                ("no table call", None),
            ]
        );
    }
}
