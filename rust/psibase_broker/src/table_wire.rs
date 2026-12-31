//! A PLUGIN'S TABLE CALLS BETWEEN THE BROKER AND A HOST THAT IS NOT RUST:
//! `table_get`, `table_range` and `table_apply` are handed out PACKED and
//! are answered packed. No key, row or cursor is hex text on that road, and
//! nothing of a table call is JSON. (`wasm` is the edge that uses this; a
//! host that is Rust reads the plugin's own records.)
//!
//! WHO DECLARES WHAT CROSSES. A `table_get` and a `table_apply` are handed
//! on as the plugin packed them, untouched: their form is the plugin
//! library's (`host::api::args`, `store::Write`), and so is the form of
//! their answers (`Option<Vec<u8>>`, `bool`). (Every table call is read
//! once before it comes here, and held to its mosts: `table_bounds`.) A
//! `table_range` is the one call this module reads. A plugin holds a
//! cursor as TEXT (the page protocol's: opaque, what an earlier answer
//! handed out), and a host's store holds a key as BYTES. So the page a
//! host is handed ([`Range`], [`Page`]) and the page it answers ([`Rows`])
//! have each cursor as the key's bytes, and the text is made and read
//! here, at the plugin's edge, by the plugin library's own two functions
//! (`page::key_of`, `page::cursor_of`). A cursor of no text is no cursor,
//! as the library's own store reads it (`page::page_of`).
//!
//! The host's reader and writer of these forms is held to them by bytes:
//! `tests/data/packed-tables.json`, which this module's test writes from
//! the records here and the host's test reads.

use crate::broker::strict;
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::page::{cursor_of, key_of, Connection, Edge, PageInfo};
use psio::{PsszPack, PsszUnpack};

pub const TABLE_GET: &str = "table_get";
pub const TABLE_RANGE: &str = "table_range";
pub const TABLE_APPLY: &str = "table_apply";

/// Why a packed table answer for a host call that is no table call is
/// refused.
const REPLY_FOR_A_TABLE_CALL: &str =
    "only a table call is answered by a packed record (table_reply): this host call is not one";

/// `table_range` as a host is handed it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Range {
    pub table: String,
    pub page: Page,
}

/// The plugin library's `Page` with each cursor as the key's bytes. None:
/// no cursor. (A size that is absent, or given twice, is handed on as it
/// is: what a page of no size is, is the store's to say.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Page {
    pub first: Option<u32>,
    pub after: Option<Vec<u8>>,
    pub last: Option<u32>,
    pub before: Option<Vec<u8>>,
}

/// A page as a host answers it: the plugin library's `Connection<Vec<u8>>`
/// with each cursor as the key's bytes. A page with no rows has no bytes
/// for both of its cursors.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Rows {
    pub edges: Vec<Row>,
    pub page_info: Info,
    pub block: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Row {
    pub node: Vec<u8>,
    pub cursor: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Info {
    pub has_next_page: bool,
    pub has_previous_page: bool,
    pub start_cursor: Vec<u8>,
    pub end_cursor: Vec<u8>,
}

pub fn is_table(method: &str) -> bool {
    matches!(method, TABLE_GET | TABLE_RANGE | TABLE_APPLY)
}

/// A cursor's text as the key's bytes. `Some(None)`: no cursor (none was
/// given, or one of no text). `None`: the text is no cursor.
fn key(cursor: Option<String>) -> Option<Option<Vec<u8>>> {
    match cursor.filter(|text| !text.is_empty()) {
        None => Some(None),
        Some(text) => key_of(&text).ok().map(Some),
    }
}

/// THE TABLE CALL `method` AS A HOST IS HANDED IT, from the body the plugin
/// packed. None: it cannot be handed on (the bytes are no `table_range`, or
/// a cursor is not one an answer handed out); the host is then handed no
/// record, and refuses the call.
pub fn call(method: &str, body: Vec<u8>) -> Option<Vec<u8>> {
    if method != TABLE_RANGE {
        return Some(body);
    }
    let args::table_range { table, page } = psio::from_pssz(&body).ok()?;
    Some(psio::to_pssz(&Range {
        table,
        page: Page {
            first: page.first,
            after: key(page.after)?,
            last: page.last,
            before: key(page.before)?,
        },
    }))
}

/// What becomes of a host's packed answer to a table call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// The result, as the plugin that asked reads it.
    Result(Vec<u8>),
    /// The call failed at the host: its words, for the plugin.
    Failed(String),
    /// What the host handed over is no answer of the call: why. The plugin
    /// is failed, and the host is told.
    NotAnAnswer(String),
}

/// THE HOST'S ANSWER TO THE TABLE CALL `method`, read STRICTLY (it reads as
/// the answer and packs again to the very same bytes, as every packed
/// record a host gives the broker is read). `failed`: `body` is the packed
/// words of why; otherwise it is the result: a row or none, whether a group
/// was applied, or a page ([`Rows`]), which is handed to the plugin with
/// each cursor as its text.
pub fn answer(method: &str, failed: bool, body: Vec<u8>) -> Answer {
    if !is_table(method) {
        return Answer::NotAnAnswer(REPLY_FOR_A_TABLE_CALL.to_string());
    }
    if failed {
        return match strict::<String>(&body) {
            Ok(words) => Answer::Failed(words),
            Err(why) => Answer::NotAnAnswer(format!("the words of a failure: {why}")),
        };
    }
    let read = match method {
        TABLE_GET => strict::<Option<Vec<u8>>>(&body).map(|_| body),
        TABLE_APPLY => strict::<bool>(&body).map(|_| body),
        _ => strict::<Rows>(&body).map(|rows| {
            psio::to_pssz(&Connection {
                edges: rows
                    .edges
                    .into_iter()
                    .map(|row| Edge {
                        node: row.node,
                        cursor: cursor_of(&row.cursor),
                    })
                    .collect(),
                page_info: PageInfo {
                    has_next_page: rows.page_info.has_next_page,
                    has_previous_page: rows.page_info.has_previous_page,
                    start_cursor: cursor_of(&rows.page_info.start_cursor),
                    end_cursor: cursor_of(&rows.page_info.end_cursor),
                },
                block: rows.block,
            })
        }),
    };
    match read {
        Ok(body) => Answer::Result(body),
        Err(why) => Answer::NotAnAnswer(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase_client_plugin::page::Page as Asked;
    use psibase_client_plugin::store::Write;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn quoted(text: &str) -> String {
        format!("\"{text}\"")
    }

    fn hex_or_null(bytes: &Option<Vec<u8>>) -> String {
        bytes
            .as_ref()
            .map_or("null".to_string(), |bytes| quoted(&hex(bytes)))
    }

    fn number_or_null(number: Option<u32>) -> String {
        number.map_or("null".to_string(), |number| number.to_string())
    }

    /// A table call: what the plugin packs, and what a host is handed.
    enum Call {
        Get(&'static str, Vec<u8>),
        Apply(Vec<Write>),
        /// The page as the plugin asks it (its cursors text) and as a host
        /// is handed it (their keys' bytes), each stated by itself.
        Range(&'static str, Asked, Page),
    }

    impl Call {
        fn method(&self) -> &'static str {
            match self {
                Call::Get(..) => TABLE_GET,
                Call::Apply(..) => TABLE_APPLY,
                Call::Range(..) => TABLE_RANGE,
            }
        }
        /// The body of the host call, as the plugin library packs it.
        fn packed_by_the_plugin(&self) -> Vec<u8> {
            match self {
                Call::Get(table, key) => psio::to_pssz(&args::table_get {
                    table: table.to_string(),
                    key: key.clone(),
                }),
                Call::Apply(writes) => psio::to_pssz(&args::table_apply {
                    writes: writes.clone(),
                }),
                Call::Range(table, asked, _) => psio::to_pssz(&args::table_range {
                    table: table.to_string(),
                    page: asked.clone(),
                }),
            }
        }
        /// What a host is handed for it.
        fn handed_to_a_host(&self) -> Vec<u8> {
            match self {
                Call::Range(table, _, page) => psio::to_pssz(&Range {
                    table: table.to_string(),
                    page: page.clone(),
                }),
                untouched => untouched.packed_by_the_plugin(),
            }
        }
        /// The members a host reads, as the vector file states them.
        fn members(&self) -> String {
            match self {
                Call::Get(table, key) => format!(
                    "\"table\": {}, \"key\": {}",
                    quoted(table),
                    quoted(&hex(key))
                ),
                Call::Apply(writes) => {
                    let each: Vec<String> = writes
                        .iter()
                        .map(|w| {
                            format!(
                                "{{\"table\": {}, \"key\": {}, \"value\": {}, \"check\": {}, \"expect\": {}}}",
                                quoted(&w.table),
                                quoted(&hex(&w.key)),
                                hex_or_null(&w.value),
                                w.check,
                                hex_or_null(&w.expect)
                            )
                        })
                        .collect();
                    format!("\"writes\": [{}]", each.join(", "))
                }
                Call::Range(table, _, page) => format!(
                    "\"table\": {}, \"page\": {{\"first\": {}, \"after\": {}, \"last\": {}, \"before\": {}}}",
                    quoted(table),
                    number_or_null(page.first),
                    hex_or_null(&page.after),
                    number_or_null(page.last),
                    hex_or_null(&page.before)
                ),
            }
        }
    }

    fn write(table: &str, key: &[u8], value: Option<&[u8]>) -> Write {
        Write {
            table: table.to_string(),
            key: key.to_vec(),
            value: value.map(<[u8]>::to_vec),
            check: false,
            expect: None,
        }
    }

    /// The write, applied only where the row is now `expect` (None: where
    /// there is no row).
    fn checked(write: Write, expect: Option<&[u8]>) -> Write {
        Write {
            check: true,
            expect: expect.map(<[u8]>::to_vec),
            ..write
        }
    }

    fn calls() -> Vec<(&'static str, Call)> {
        let text = |cursor: &str| Some(cursor.to_string());
        vec![
            (
                "a-row-by-a-key-that-is-no-text",
                Call::Get("T", vec![0xff, 0, 0x80]),
            ),
            ("a-row-by-the-key-of-no-bytes", Call::Get("T", vec![])),
            // A row; a row of no bytes, written only where there is no row;
            // and a row removed only where it is a row of no bytes. Absent
            // is not empty, for a value and for what is expected.
            (
                "a-group-of-writes",
                Call::Apply(vec![
                    write("T", &[1], Some(&[0xc3, 0x28])),
                    checked(write("T", &[], Some(&[])), None),
                    checked(write("U", &[0xff, 0], None), Some(&[])),
                ]),
            ),
            ("a-group-of-no-writes", Call::Apply(vec![])),
            (
                "the-first-page",
                Call::Range(
                    "T",
                    Asked::first(2),
                    Page {
                        first: Some(2),
                        ..Page::default()
                    },
                ),
            ),
            (
                "a-page-after-a-cursor",
                Call::Range(
                    "T",
                    Asked::after(2, "0b80"),
                    Page {
                        first: Some(2),
                        after: Some(vec![0x0b, 0x80]),
                        ..Page::default()
                    },
                ),
            ),
            // (A cursor's text in capitals is the same key.)
            (
                "a-page-before-a-cursor",
                Call::Range(
                    "T",
                    Asked::before(3, "AF00"),
                    Page {
                        last: Some(3),
                        before: Some(vec![0xaf, 0]),
                        ..Page::default()
                    },
                ),
            ),
            // A cursor of no text is no cursor: the host is handed none.
            (
                "cursors-of-no-text",
                Call::Range(
                    "T",
                    Asked {
                        first: Some(5),
                        after: text(""),
                        last: None,
                        before: text(""),
                    },
                    Page {
                        first: Some(5),
                        ..Page::default()
                    },
                ),
            ),
            // What a page of no size is, is the store's to say.
            (
                "a-page-of-no-size",
                Call::Range("T", Asked::default(), Page::default()),
            ),
        ]
    }

    /// A host's answer: what it hands over, and what the plugin is handed.
    enum Said {
        Row(Option<Vec<u8>>),
        Applied(bool),
        /// The page as a host answers it (its cursors bytes) and as the
        /// plugin reads it (their text), each stated by itself.
        Page(Rows, Connection<Vec<u8>>),
        /// The words of a failure, and the call that failed.
        Failed(&'static str, &'static str),
    }

    impl Said {
        fn method(&self) -> &'static str {
            match self {
                Said::Row(_) => TABLE_GET,
                Said::Applied(_) => TABLE_APPLY,
                Said::Page(..) => TABLE_RANGE,
                Said::Failed(method, _) => method,
            }
        }
        fn failed(&self) -> bool {
            matches!(self, Said::Failed(..))
        }
        fn packed_by_the_host(&self) -> Vec<u8> {
            match self {
                Said::Row(row) => psio::to_pssz(row),
                Said::Applied(applied) => psio::to_pssz(applied),
                Said::Page(rows, _) => psio::to_pssz(rows),
                Said::Failed(_, words) => psio::to_pssz(&words.to_string()),
            }
        }
        /// What comes of it for the plugin that asked.
        fn handed_to_the_plugin(&self) -> Answer {
            match self {
                Said::Page(_, read) => Answer::Result(psio::to_pssz(read)),
                Said::Failed(_, words) => Answer::Failed(words.to_string()),
                untouched => Answer::Result(untouched.packed_by_the_host()),
            }
        }
        /// The members a host writes, as the vector file states them.
        fn members(&self) -> String {
            match self {
                Said::Row(row) => format!("\"row\": {}", hex_or_null(row)),
                Said::Applied(applied) => format!("\"applied\": {applied}"),
                Said::Page(rows, _) => {
                    let edges: Vec<String> = rows
                        .edges
                        .iter()
                        .map(|row| {
                            format!(
                                "{{\"node\": {}, \"cursor\": {}}}",
                                quoted(&hex(&row.node)),
                                quoted(&hex(&row.cursor))
                            )
                        })
                        .collect();
                    format!(
                        "\"connection\": {{\"edges\": [{}], \"pageInfo\": {{\"hasNextPage\": {}, \"hasPreviousPage\": {}, \"startCursor\": {}, \"endCursor\": {}}}, \"block\": {}}}",
                        edges.join(", "),
                        rows.page_info.has_next_page,
                        rows.page_info.has_previous_page,
                        quoted(&hex(&rows.page_info.start_cursor)),
                        quoted(&hex(&rows.page_info.end_cursor)),
                        rows.block
                    )
                }
                Said::Failed(_, words) => format!("\"words\": {}", quoted(words)),
            }
        }
    }

    fn answers() -> Vec<(&'static str, Said)> {
        vec![
            ("a-row", Said::Row(Some(vec![0xc3, 0x28]))),
            ("no-row", Said::Row(None)),
            ("a-row-of-no-bytes", Said::Row(Some(vec![]))),
            ("a-group-applied", Said::Applied(true)),
            ("a-group-its-check-refused", Said::Applied(false)),
            // Rows after it and none before it, two cursors that differ,
            // and a row of no bytes: every member is told from its
            // neighbour.
            (
                "a-page",
                Said::Page(
                    Rows {
                        edges: vec![
                            Row {
                                node: vec![0xff, 0, 0xee],
                                cursor: vec![0xab, 0xcd],
                            },
                            Row {
                                node: vec![],
                                cursor: vec![0xab, 0xce],
                            },
                        ],
                        page_info: Info {
                            has_next_page: true,
                            has_previous_page: false,
                            start_cursor: vec![0xab, 0xcd],
                            end_cursor: vec![0xab, 0xce],
                        },
                        block: 3,
                    },
                    Connection {
                        edges: vec![
                            Edge {
                                node: vec![0xff, 0, 0xee],
                                cursor: "abcd".to_string(),
                            },
                            Edge {
                                node: vec![],
                                cursor: "abce".to_string(),
                            },
                        ],
                        page_info: PageInfo {
                            has_next_page: true,
                            has_previous_page: false,
                            start_cursor: "abcd".to_string(),
                            end_cursor: "abce".to_string(),
                        },
                        block: 3,
                    },
                ),
            ),
            // No rows: no bytes for both cursors, and no text for the plugin.
            (
                "a-page-of-no-rows",
                Said::Page(Rows::default(), Connection::default()),
            ),
            // (Words that are not ASCII.)
            (
                "a-failure",
                Said::Failed(TABLE_APPLY, "storage unavailable \u{2014} \u{7121}"),
            ),
        ]
    }

    const ABOUT: &str = "A client plugin's table calls as the broker hands them to a host that is not Rust, and that host's answers, packed (rust/psibase_broker/src/table_wire.rs). Every byte string is lower-case hex; a number is a number of 32 bits. calls: what a host is handed for one host call, in packed. table_get: table and key, as the plugin packed them (psibase_client_plugin host::api). table_apply: writes, as the plugin packed them; a value of null removes the row, and with check the group is applied only where the row is now expect (null: no row there, which is not a row of no bytes). table_range: table and page; a cursor (after, before) is the bytes of a row's key, where the plugin holds it as text; null: no cursor, which a cursor of no text is too. answers: what a host hands back for one table call, in packed. failed false: the result. table_get: row (null: no row, which is not a row of no bytes). table_apply: applied. table_range: connection, each cursor the bytes of a row's key and none for a page of no rows. failed true: words, the packed text of why the call failed, for any of the three. WRITTEN BY the tests of rust/psibase_broker/src/table_wire.rs (UPDATE_VECTORS=1), which hold this file to the records there; read by the browser's host.";

    /// The whole file, as this module's cases make it.
    fn file() -> String {
        let mut out = String::from("{\n");
        out += &format!(" \"about\": {},\n", quoted(ABOUT));
        out += " \"calls\": [\n";
        let rows: Vec<String> = calls()
            .iter()
            .map(|(name, call)| {
                format!(
                    "  {{\"name\": {}, \"method\": {}, {}, \"packed\": {}}}",
                    quoted(name),
                    quoted(call.method()),
                    call.members(),
                    quoted(&hex(&call.handed_to_a_host()))
                )
            })
            .collect();
        out += &rows.join(",\n");
        out += "\n ],\n \"answers\": [\n";
        let rows: Vec<String> = answers()
            .iter()
            .map(|(name, said)| {
                format!(
                    "  {{\"name\": {}, \"method\": {}, \"failed\": {}, {}, \"packed\": {}}}",
                    quoted(name),
                    quoted(said.method()),
                    said.failed(),
                    said.members(),
                    quoted(&hex(&said.packed_by_the_host()))
                )
            })
            .collect();
        out += &rows.join(",\n");
        out += "\n ]\n}\n";
        out
    }

    const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/packed-tables.json");

    /// THE FILE IS WHAT THIS MODULE PACKS: a change to a record's members
    /// or their order changes these bytes and fails here until the file is
    /// written again on purpose, and the host's test then reads the new
    /// bytes.
    #[test]
    fn the_table_calls_and_answers_a_host_reads_are_these_bytes() {
        let now = file();
        if std::env::var("UPDATE_VECTORS").is_ok() {
            std::fs::write(PATH, &now).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(PATH).unwrap_or_default(),
            now,
            "run once with UPDATE_VECTORS=1 if the change is meant"
        );
    }

    /// Of each case that is a page (`pages`), or of each that is not: its
    /// name, what `call` hands on for what the plugin packed, and what a
    /// host is to be handed.
    fn handed(pages: bool) -> Vec<(&'static str, Option<Vec<u8>>, Option<Vec<u8>>)> {
        calls()
            .iter()
            .filter(|(_, case)| matches!(case, Call::Range(..)) == pages)
            .map(|(name, case)| {
                (
                    *name,
                    call(case.method(), case.packed_by_the_plugin()),
                    Some(case.handed_to_a_host()),
                )
            })
            .collect()
    }

    #[test]
    fn a_get_and_a_group_of_writes_are_handed_on_as_the_plugin_packed_them() {
        let cases = handed(false);
        let names: Vec<&str> = cases.iter().map(|(name, ..)| *name).collect();
        let handed_on: Vec<Option<Vec<u8>>> = cases.iter().map(|(_, got, _)| got.clone()).collect();
        let as_packed: Vec<Option<Vec<u8>>> =
            cases.into_iter().map(|(.., wanted)| wanted).collect();
        assert_eq!(
            (names.len(), handed_on),
            (4, as_packed),
            "the cases: {names:?}"
        );
    }

    #[test]
    fn a_pages_cursors_are_handed_on_as_their_keys_bytes_and_a_cursor_of_no_text_as_none() {
        let pages = handed(true);
        let names: Vec<&str> = pages.iter().map(|(name, ..)| *name).collect();
        let handed_on: Vec<Option<Vec<u8>>> = pages.iter().map(|(_, got, _)| got.clone()).collect();
        let stated: Vec<Option<Vec<u8>>> = pages.into_iter().map(|(.., wanted)| wanted).collect();
        assert_eq!(
            (names.len(), handed_on),
            (5, stated),
            "the cases: {names:?}"
        );
    }

    #[test]
    fn a_page_whose_cursor_is_no_cursor_and_bytes_that_are_no_page_are_not_handed_on() {
        let asked = |page: Asked| {
            call(
                TABLE_RANGE,
                psio::to_pssz(&args::table_range {
                    table: "T".to_string(),
                    page,
                }),
            )
        };
        let whole = Call::Range("T", Asked::first(2), Page::default()).packed_by_the_plugin();
        assert_eq!(
            [
                // Half a byte; no hex digits; a digit that is none, in the
                // cursor a page ends before.
                asked(Asked::after(2, "abc")),
                asked(Asked::after(2, "zz")),
                asked(Asked::before(2, "0g")),
                // Text, and a call cut short.
                call(TABLE_RANGE, b"{\"table\":\"T\"}".to_vec()),
                call(TABLE_RANGE, whole[..whole.len() - 1].to_vec()),
            ],
            [None, None, None, None, None]
        );
    }

    #[test]
    fn each_answer_is_handed_to_the_plugin_as_the_library_reads_it() {
        let cases = answers();
        let names: Vec<&str> = cases.iter().map(|(name, _)| *name).collect();
        let handed_on: Vec<Answer> = cases
            .iter()
            .filter(|(_, said)| !said.failed())
            .map(|(_, said)| answer(said.method(), false, said.packed_by_the_host()))
            .collect();
        let stated: Vec<Answer> = cases
            .iter()
            .filter(|(_, said)| !said.failed())
            .map(|(_, said)| said.handed_to_the_plugin())
            .collect();
        assert_eq!(
            (stated.len(), handed_on),
            (7, stated),
            "the cases: {names:?}"
        );
    }

    #[test]
    fn a_failures_words_reach_the_plugin_as_they_are_for_each_of_the_three_calls() {
        let words = "storage unavailable \u{2014} \u{7121}";
        let packed = psio::to_pssz(&words.to_string());
        assert_eq!(
            [TABLE_GET, TABLE_RANGE, TABLE_APPLY].map(|method| answer(
                method,
                true,
                packed.clone()
            )),
            [(); 3].map(|_| Answer::Failed(words.to_string()))
        );
    }

    #[test]
    fn what_is_no_answer_of_the_call_is_refused_and_so_is_an_answer_to_what_is_no_table_call() {
        let not_an_answer = |method: &str, failed: bool, body: Vec<u8>| {
            matches!(answer(method, failed, body), Answer::NotAnAnswer(_))
        };
        let page = Said::Page(Rows::default(), Connection::default()).packed_by_the_host();
        let mut applied_and_more = psio::to_pssz(&true);
        applied_and_more.push(0);
        assert_eq!(
            (
                [
                    // A byte that is neither true nor false; text for a row;
                    // a page for whether a group was applied, and that for a
                    // page; a page cut short; a result with a byte after it;
                    // a failure whose words are no text.
                    not_an_answer(TABLE_APPLY, false, vec![2]),
                    not_an_answer(TABLE_GET, false, b"null".to_vec()),
                    not_an_answer(TABLE_APPLY, false, page.clone()),
                    not_an_answer(TABLE_RANGE, false, psio::to_pssz(&true)),
                    not_an_answer(TABLE_RANGE, false, page[..page.len() - 1].to_vec()),
                    not_an_answer(TABLE_APPLY, false, applied_and_more),
                    not_an_answer(TABLE_GET, true, vec![0xff, 0xff, 0xff]),
                ],
                answer("sleep", false, Vec::new()),
                answer("table_scan", true, psio::to_pssz(&"no".to_string())),
            ),
            (
                [true; 7],
                Answer::NotAnAnswer(REPLY_FOR_A_TABLE_CALL.to_string()),
                Answer::NotAnAnswer(REPLY_FOR_A_TABLE_CALL.to_string()),
            )
        );
    }
}
