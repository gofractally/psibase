//! A PLUGIN'S TABLE CALLS BETWEEN THE BROKER AND A HOST THAT IS NOT RUST:
//! `table_get`, `table_scan` and `table_apply` are handed out PACKED and
//! are answered packed. No key and no row is hex text on that road, and
//! nothing of a table call is JSON. (`wasm` is the edge that uses this; a
//! host that is Rust reads the plugin's own records.)
//!
//! WHO DECLARES WHAT CROSSES: THE PLUGIN LIBRARY, AND NOBODY ELSE. Each of
//! the three calls is handed on as the plugin packed it, untouched
//! (`host::api::args`, `store::Write`, `page::ScanPage`), and each answer
//! is the library's too: a row or none (`Option<Vec<u8>>`), a page
//! (`page::ScanConnection`), whether a group was applied (`bool`). A key
//! is bytes both ways, a page's as a row's, so nothing is turned here and
//! this module declares no record of its own. (Every table call is read
//! once before it comes here, and held to its mosts: `table_bounds`.)
//!
//! WHAT THIS MODULE DOES is read a host's answer before the plugin is
//! handed it ([`answer`]): bytes that are not exactly the answer's record
//! never reach a plugin.
//!
//! The host's reader and writer of a get and of a group of writes is held
//! to them by bytes: `tests/data/packed-tables.json`, whose cases this
//! module's test packs by the library's types and the host's test reads.
//! A page's bytes are stated by the plugin library
//! (`rust/psibase_client_plugin/tests/data/packed-scan.json`) and by no
//! file here.

use crate::broker::strict;
use psibase_client_plugin::page::ScanConnection;

pub const TABLE_GET: &str = "table_get";
pub const TABLE_SCAN: &str = "table_scan";
pub const TABLE_APPLY: &str = "table_apply";

/// Why a packed table answer for a host call that is no table call is
/// refused.
const REPLY_FOR_A_TABLE_CALL: &str =
    "only a table call is answered by a packed record (table_reply): this host call is not one";

pub fn is_table(method: &str) -> bool {
    matches!(method, TABLE_GET | TABLE_SCAN | TABLE_APPLY)
}

/// What becomes of a host's packed answer to a table call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// The result, as the plugin that asked reads it: the very bytes the
    /// host handed over.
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
/// words of why; otherwise it is the result as the plugin library declares
/// it: a row or none, a page, or whether a group was applied. A page whose
/// row or end has a key over a key's most does not read: the bound is on
/// the library's type.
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
        TABLE_GET => strict::<Option<Vec<u8>>>(&body).map(drop),
        TABLE_APPLY => strict::<bool>(&body).map(drop),
        _ => strict::<ScanConnection>(&body).map(drop),
    };
    match read {
        Ok(()) => Answer::Result(body),
        Err(why) => Answer::NotAnAnswer(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase_client_plugin::host::api::args;
    use psibase_client_plugin::page::{ScanEdge, ScanPageInfo, MAX_KEY};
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

    /// A table call the vector file states: a get, or a group of writes.
    enum Call {
        Get(&'static str, Vec<u8>),
        Apply(Vec<Write>),
    }

    impl Call {
        fn method(&self) -> &'static str {
            match self {
                Call::Get(..) => TABLE_GET,
                Call::Apply(..) => TABLE_APPLY,
            }
        }
        /// The body of the host call, as the plugin library packs it: what
        /// a host is handed.
        fn packed(&self) -> Vec<u8> {
            match self {
                Call::Get(table, key) => psio::to_pssz(&args::table_get {
                    table: table.to_string(),
                    key: key.clone(),
                }),
                Call::Apply(writes) => psio::to_pssz(&args::table_apply {
                    writes: writes.clone(),
                }),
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
        ]
    }

    /// A host's answer the vector file states.
    enum Said {
        Row(Option<Vec<u8>>),
        Applied(bool),
        /// The words of a failure, and the call that failed.
        Failed(&'static str, &'static str),
    }

    impl Said {
        fn method(&self) -> &'static str {
            match self {
                Said::Row(_) => TABLE_GET,
                Said::Applied(_) => TABLE_APPLY,
                Said::Failed(method, _) => method,
            }
        }
        fn failed(&self) -> bool {
            matches!(self, Said::Failed(..))
        }
        fn packed(&self) -> Vec<u8> {
            match self {
                Said::Row(row) => psio::to_pssz(row),
                Said::Applied(applied) => psio::to_pssz(applied),
                Said::Failed(_, words) => psio::to_pssz(&words.to_string()),
            }
        }
        /// The members a host writes, as the vector file states them.
        fn members(&self) -> String {
            match self {
                Said::Row(row) => format!("\"row\": {}", hex_or_null(row)),
                Said::Applied(applied) => format!("\"applied\": {applied}"),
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
            // (Words that are not ASCII.)
            (
                "a-failure",
                Said::Failed(TABLE_APPLY, "storage unavailable \u{2014} \u{7121}"),
            ),
        ]
    }

    const ABOUT: &str = "A client plugin's table_get and table_apply as the broker hands them to a host that is not Rust, and that host's answers to them, packed (rust/psibase_broker/src/table_wire.rs). Every byte string is lower-case hex. calls: what a host is handed for one host call, in packed. table_get: table and key, as the plugin packed them (psibase_client_plugin host::api). table_apply: writes, as the plugin packed them; a value of null removes the row, and with check the group is applied only where the row is now expect (null: no row there, which is not a row of no bytes). answers: what a host hands back for one table call, in packed. failed false: the result. table_get: row (null: no row, which is not a row of no bytes). table_apply: applied. failed true: words, the packed text of why the call failed, for any table call. A table_scan, its page and its answer are stated by the plugin library's own file (rust/psibase_client_plugin/tests/data/packed-scan.json) and are not repeated here. WRITTEN BY the tests of rust/psibase_broker/src/table_wire.rs (UPDATE_VECTORS=1), which hold this file to the records there; read by the browser's host.";

    /// The whole file, as this module's cases make it.
    fn file() -> String {
        let calls: Vec<String> = calls()
            .iter()
            .map(|(name, call)| {
                format!(
                    "  {{\"name\": {}, \"method\": {}, {}, \"packed\": {}}}",
                    quoted(name),
                    quoted(call.method()),
                    call.members(),
                    quoted(&hex(&call.packed()))
                )
            })
            .collect();
        let answers: Vec<String> = answers()
            .iter()
            .map(|(name, said)| {
                format!(
                    "  {{\"name\": {}, \"method\": {}, \"failed\": {}, {}, \"packed\": {}}}",
                    quoted(name),
                    quoted(said.method()),
                    said.failed(),
                    said.members(),
                    quoted(&hex(&said.packed()))
                )
            })
            .collect();
        format!(
            "{{\n \"about\": {},\n \"calls\": [\n{}\n ],\n \"answers\": [\n{}\n ]\n}}\n",
            quoted(ABOUT),
            calls.join(",\n"),
            answers.join(",\n")
        )
    }

    const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/packed-tables.json");

    /// THE FILE IS WHAT THIS MODULE PACKS, WHOLE: a change to what the
    /// plugin library packs for a get, for a group of writes or for their
    /// answers changes these bytes and fails here until the file is
    /// written again on purpose, and the host's test then reads the new
    /// bytes. A case the file has and this module does not fails here too.
    #[test]
    fn the_gets_the_groups_of_writes_and_their_answers_a_host_reads_are_these_bytes() {
        let now = file();
        if std::env::var("UPDATE_VECTORS").is_ok() {
            std::fs::write(PATH, &now).unwrap();
        }
        assert_eq!(
            (
                calls().len(),
                answers().len(),
                std::fs::read_to_string(PATH).unwrap_or_default()
            ),
            (4, 6, now),
            "run once with UPDATE_VECTORS=1 if the change is meant"
        );
    }

    fn edge(node: &[u8], cursor: &[u8]) -> ScanEdge {
        ScanEdge {
            node: node.to_vec(),
            cursor: cursor.to_vec(),
        }
    }

    /// A page of the rows `edges`, its two ends the first and the last of
    /// their keys (none where there is no row), as a store answers one.
    fn page_of(edges: Vec<ScanEdge>, has_next_page: bool) -> ScanConnection {
        ScanConnection {
            page_info: ScanPageInfo {
                has_next_page,
                has_previous_page: false,
                start_cursor: edges.first().map(|edge| edge.cursor.clone()),
                end_cursor: edges.last().map(|edge| edge.cursor.clone()),
            },
            edges,
            block: 0,
        }
    }

    /// Pages as a host answers them, packed by the plugin library's own
    /// type: rows under keys that are no text; no rows, so no ends; the
    /// one row under the key of no bytes, whose ends are that key and not
    /// none; and a row under a key of exactly a key's most.
    fn pages() -> Vec<Vec<u8>> {
        vec![
            page_of(
                vec![
                    edge(&[0xff, 0, 0xee], &[0xab, 0xcd]),
                    edge(&[], &[0xab, 0xce]),
                ],
                true,
            ),
            page_of(vec![], false),
            page_of(vec![edge(&[0xc1], &[])], true),
            page_of(vec![edge(&[1], &[0x6b; MAX_KEY])], false),
        ]
        .iter()
        .map(psio::to_pssz)
        .collect()
    }

    #[test]
    fn each_answer_is_handed_to_the_plugin_as_the_very_bytes_the_host_gave() {
        let given: Vec<(&str, Vec<u8>)> = answers()
            .iter()
            .filter(|(_, said)| !said.failed())
            .map(|(_, said)| (said.method(), said.packed()))
            .chain(pages().into_iter().map(|page| (TABLE_SCAN, page)))
            .collect();
        let handed_on: Vec<Answer> = given
            .iter()
            .map(|(method, packed)| answer(method, false, packed.clone()))
            .collect();
        let as_given: Vec<Answer> = given
            .into_iter()
            .map(|(_, packed)| Answer::Result(packed))
            .collect();
        assert_eq!((as_given.len(), handed_on), (9, as_given));
    }

    #[test]
    fn a_failures_words_reach_the_plugin_as_they_are_for_each_of_the_three_calls() {
        let words = "storage unavailable \u{2014} \u{7121}";
        let packed = psio::to_pssz(&words.to_string());
        assert_eq!(
            [TABLE_GET, TABLE_SCAN, TABLE_APPLY].map(|method| answer(method, true, packed.clone())),
            [(); 3].map(|_| Answer::Failed(words.to_string()))
        );
    }

    #[test]
    fn what_is_no_answer_of_the_call_is_refused_and_so_is_an_answer_to_what_is_no_table_call() {
        let not_an_answer = |method: &str, failed: bool, body: Vec<u8>| {
            matches!(answer(method, failed, body), Answer::NotAnAnswer(_))
        };
        let page = psio::to_pssz(&page_of(vec![], false));
        let a_key_too_long = psio::to_pssz(&page_of(vec![edge(&[1], &[0x6b; MAX_KEY + 1])], false));
        let mut applied_and_more = psio::to_pssz(&true);
        applied_and_more.push(0);
        assert_eq!(
            (
                [
                    // A byte that is neither true nor false; text for a row;
                    // a page for whether a group was applied, and that for a
                    // page; a page cut short; a page with a row under a key
                    // one byte over a key's most; a result with a byte after
                    // it; a failure whose words are no text.
                    not_an_answer(TABLE_APPLY, false, vec![2]),
                    not_an_answer(TABLE_GET, false, b"null".to_vec()),
                    not_an_answer(TABLE_APPLY, false, page.clone()),
                    not_an_answer(TABLE_SCAN, false, psio::to_pssz(&true)),
                    not_an_answer(TABLE_SCAN, false, page[..page.len() - 1].to_vec()),
                    not_an_answer(TABLE_SCAN, false, a_key_too_long),
                    not_an_answer(TABLE_APPLY, false, applied_and_more),
                    not_an_answer(TABLE_GET, true, vec![0xff, 0xff, 0xff]),
                ],
                answer("sleep", false, Vec::new()),
                // The page call that was: no table call now.
                answer("table_range", true, psio::to_pssz(&"no".to_string())),
            ),
            (
                [true; 8],
                Answer::NotAnAnswer(REPLY_FOR_A_TABLE_CALL.to_string()),
                Answer::NotAnAnswer(REPLY_FOR_A_TABLE_CALL.to_string()),
            )
        );
    }
}
