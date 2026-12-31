//! A persistent table read a page at a time: the host is asked with
//! `table_scan`, whose cursors are the rows' KEYS as bytes, and never with
//! the call it replaced (`table_range`, whose cursors were text).
//!
//! The records are held to the bytes they pack to, written out here (how a
//! record packs is said at the top of `contract_shapes.rs`); what the
//! library does with them is run against the played host (`rt::testing`).

use pcp::envelope::{Envelope, ERROR, HOST, OK};
use pcp::page::{cursor_of, ScanConnection, ScanEdge, ScanPage, ScanPageInfo};
use pcp::rt::testing as host;
use pcp::store::{Store, Write};
use pcp::{host as broker, interface, table, Connection, Page, Result, Table};
use psibase_client_plugin as pcp;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The bytes a line of hex digits stands for; spaces only set its parts
/// apart for the reader.
fn bytes(digits: &str) -> Vec<u8> {
    let digits: String = digits.split_whitespace().collect();
    assert!(digits.len() % 2 == 0, "{digits}");
    (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).expect("hex"))
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Kept {
    pub id: u32,
    pub count: u64,
}
table!(Kept, persistent, u32, |row| row.id);

interface! {
    pub trait Api = "test" {
        fn kept(page: Page) -> Connection<Kept>;
    }
}

struct Plugin;

impl ApiHandler for Plugin {
    async fn kept(&self, page: Page) -> Result<Connection<Kept>> {
        Table::<Kept>::new().range(page).await
    }
}

pcp::export! {
    interfaces: [api::Tag],
    tables: [Kept],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Plugin, &m.method, &m.body).await },
}

fn start() {
    host::reset();
    host::login(__dispatcher, "alice", "test", "c0ffee");
    assert!(host::sent().is_empty());
}

fn one(sent: Vec<Envelope>) -> Envelope {
    assert_eq!(sent.len(), 1, "{sent:?}");
    sent.into_iter().next().unwrap()
}

/// The key a row of `Kept` is under: what its cursor is, in bytes.
fn key(id: u32) -> Vec<u8> {
    psio::to_key(&id)
}

/// THE FAULT THIS CATCHES: a page asked for with its members in another
/// order (`after` read as `before` turns a list round), or a cursor that is
/// anything but the key's own bytes.
#[test]
fn a_scan_asks_by_keys_as_bytes_and_packs_as_these_bytes() {
    let page = ScanPage {
        first: Some(2),
        after: Some(vec![0, 0, 0, 7]),
        last: None,
        before: None,
    };
    let packed = bytes(SCAN_PAGE_AFTER);
    assert_eq!(hex(&psio::to_pssz(&page)), hex(&packed));
    assert_eq!(psio::from_pssz::<ScanPage>(&packed).unwrap(), page);
    // The key is the last four bytes, as they are: no digits, no length.
    assert_eq!(packed[packed.len() - 4..], [0, 0, 0, 7]);

    let back = ScanPage {
        first: None,
        after: None,
        last: Some(3),
        before: Some(vec![0xff]),
    };
    let packed = bytes(SCAN_PAGE_BEFORE);
    assert_eq!(hex(&psio::to_pssz(&back)), hex(&packed));
    assert_eq!(psio::from_pssz::<ScanPage>(&packed).unwrap(), back);

    // A bound that is there and EMPTY is a key (the least there is), and
    // is not "no bound": the two are told apart on the wire.
    let from_least = ScanPage {
        after: Some(Vec::new()),
        ..ScanPage::first(2)
    };
    assert_ne!(
        psio::to_pssz(&from_least),
        psio::to_pssz(&ScanPage::first(2))
    );
    assert_eq!(
        psio::from_pssz::<ScanPage>(&psio::to_pssz(&from_least)).unwrap(),
        from_least
    );
    assert_eq!(
        hex(&psio::to_pssz(&ScanPage::first(2))),
        hex(&bytes(SCAN_PAGE_FIRST))
    );
}

/// 8 bytes of fixed part (the two members that are none, and last, are
/// not written): where `first` is, where `after` is; then 2, and the key
/// behind the byte that says it is there.
const SCAN_PAGE_AFTER: &str = "08000000 08000000 0c000000 02000000 01 00000007";
/// All four members: `first` is none (nothing where it would be), `after`
/// is none (the one byte 0), `last` is 3, `before` is the one byte ff.
const SCAN_PAGE_BEFORE: &str = "10000000 10000000 10000000 11000000 15000000 00 03000000 01 ff";
const SCAN_PAGE_FIRST: &str = "04000000 04000000 02000000";

fn two_rows() -> ScanConnection {
    ScanConnection {
        edges: vec![
            ScanEdge {
                node: vec![0xa1, 0xa2],
                cursor: vec![0, 0, 0, 8],
            },
            ScanEdge {
                node: vec![0xb1],
                cursor: vec![0, 0, 0, 9],
            },
        ],
        page_info: ScanPageInfo {
            has_next_page: true,
            has_previous_page: false,
            start_cursor: vec![0, 0, 0, 8],
            end_cursor: vec![0, 0, 0, 9],
        },
        block: 0x0102_0304,
    }
}

/// THE FAULT THIS CATCHES: a page answered with its members in another
/// order, or a row's bytes and its key changed about.
#[test]
fn a_scans_answer_packs_as_the_rows_with_their_keys_then_where_the_page_stands() {
    let packed = bytes(SCAN_CONNECTION);
    assert_eq!(hex(&psio::to_pssz(&two_rows())), hex(&packed));
    assert_eq!(
        psio::from_pssz::<ScanConnection>(&packed).unwrap(),
        two_rows()
    );
    // 12 bytes of fixed part: where the rows begin, where the page's
    // standing begins, the block.
    assert_eq!(packed[..4], 12u32.to_le_bytes());
    assert_eq!(packed[12..16], [4, 3, 2, 1]);
    // A row is its bytes and then its key, each whole.
    assert_eq!(
        hex(&psio::to_pssz(&two_rows().edges[0])),
        hex(&bytes(SCAN_EDGE))
    );
    // The standing: the two flags, then the keys of the two ends.
    assert_eq!(
        hex(&psio::to_pssz(&two_rows().page_info)),
        hex(&bytes(SCAN_PAGE_INFO))
    );
}

/// The fixed part (12: the rows at 12, the standing at 55, the block);
/// the two rows, each found by where it begins among them (8 and 26); the
/// standing.
const SCAN_CONNECTION: &str = "0c000000 0c000000 37000000 04030201 \
     08000000 1a000000 \
     08000000 08000000 0a000000 a1a2 00000008 \
     08000000 08000000 09000000 b1 00000009 \
     0a000000 01 00 0a000000 0e000000 00000008 00000009";
const SCAN_EDGE: &str = "08000000 08000000 0a000000 a1a2 00000008";
const SCAN_PAGE_INFO: &str = "0a000000 01 00 0a000000 0e000000 00000008 00000009";

/// THE FAULT THIS CATCHES: a persistent table still read by the call that
/// is gone (no host answers it: every page of every persistent table would
/// fail), or read with a cursor that is not the key.
#[test]
fn a_persistent_table_is_read_by_table_scan_with_the_keys_as_bytes() {
    start();
    let after = Page::after(2, cursor_of(&key(7)));
    host::request(
        __dispatcher,
        "test/view",
        1,
        "kept",
        psio::to_pssz(&(after,)),
    );
    let asked = one(host::sent());
    assert_eq!(
        (asked.to.as_str(), asked.method.as_str()),
        (HOST, "table_scan")
    );
    // The body, whole: the table's name and the scan, as these bytes.
    assert_eq!(hex(&asked.body), hex(&bytes(TABLE_SCAN_ARGS)));
    let args: broker::api::args::table_scan = psio::from_pssz(&asked.body).unwrap();
    assert_eq!(args.table, "Kept");
    assert_eq!(
        args.page,
        ScanPage {
            first: Some(2),
            after: Some(key(7)),
            last: None,
            before: None,
        }
    );

    // The host answers the rows with their keys.
    let rows = [Kept { id: 8, count: 80 }, Kept { id: 9, count: 90 }];
    let answer = ScanConnection {
        edges: rows
            .iter()
            .map(|row| ScanEdge {
                node: psio::to_pssz(row),
                cursor: key(row.id),
            })
            .collect(),
        page_info: ScanPageInfo {
            has_next_page: true,
            has_previous_page: true,
            start_cursor: key(8),
            end_cursor: key(9),
        },
        block: 0,
    };
    host::reply(__dispatcher, asked.request, OK, psio::to_pssz(&answer));
    let reply = one(host::sent());
    assert_eq!(reply.method, OK);
    let page: Connection<Kept> = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(page.nodes().cloned().collect::<Vec<_>>(), rows);
    // What the plugin's own caller pages on by is each row's key, as the
    // cursor a `Page` takes: the next page is asked from the last of them.
    assert_eq!(
        page.edges
            .iter()
            .map(|e| e.cursor.as_str())
            .collect::<Vec<_>>(),
        ["00000008", "00000009"]
    );
    assert_eq!(
        (
            page.page_info.start_cursor.as_str(),
            page.page_info.end_cursor.as_str()
        ),
        ("00000008", "00000009")
    );
    assert!(page.page_info.has_next_page && page.page_info.has_previous_page);

    // Backwards: `before` is the key, and `after` is none.
    let before = Page::before(5, page.page_info.start_cursor.clone());
    host::request(
        __dispatcher,
        "test/view",
        2,
        "kept",
        psio::to_pssz(&(before,)),
    );
    let asked = one(host::sent());
    let args: broker::api::args::table_scan = psio::from_pssz(&asked.body).unwrap();
    assert_eq!(
        args.page,
        ScanPage {
            first: None,
            after: None,
            last: Some(5),
            before: Some(key(8)),
        }
    );
    // An empty page: no rows, and cursors that are empty.
    host::reply(
        __dispatcher,
        asked.request,
        OK,
        psio::to_pssz(&ScanConnection::default()),
    );
    let page: Connection<Kept> = psio::from_pssz(&one(host::sent()).body).unwrap();
    assert!(page.edges.is_empty());
    assert_eq!(page.page_info.start_cursor, "");

    // A page asked from an empty page's end is asked from the START: an
    // empty cursor is no key (the empty key is a key, and has a row).
    let from_empty = Page::after(2, page.page_info.end_cursor.clone());
    host::request(
        __dispatcher,
        "test/view",
        3,
        "kept",
        psio::to_pssz(&(from_empty,)),
    );
    let args: broker::api::args::table_scan = psio::from_pssz(&one(host::sent()).body).unwrap();
    assert_eq!(args.page, ScanPage::first(2));
}

/// The table's name (`Kept`), then the scan as it packs alone
/// (`SCAN_PAGE_AFTER`).
const TABLE_SCAN_ARGS: &str = "08000000 08000000 0c000000 4b657074 \
     08000000 08000000 0c000000 02000000 01 00000007";

/// THE FAULT THIS CATCHES: text that is no cursor sent to the host as some
/// key or other, so that a page of the wrong rows comes back with nothing
/// to say so.
#[test]
fn a_cursor_that_is_no_keys_hex_fails_before_the_host_is_asked() {
    start();
    for cursor in ["zz", "abc", "0g"] {
        host::request(
            __dispatcher,
            "test/view",
            1,
            "kept",
            psio::to_pssz(&(Page::after(2, cursor),)),
        );
        let reply = one(host::sent());
        assert_eq!(
            (reply.to.as_str(), reply.method.as_str()),
            ("test/view", ERROR),
            "{cursor}: the one message is the refusal to the caller"
        );
        assert_eq!(
            psio::from_pssz::<String>(&reply.body).unwrap(),
            "not a cursor"
        );
    }
    // And a page with no size, as before.
    host::request(
        __dispatcher,
        "test/view",
        2,
        "kept",
        psio::to_pssz(&(Page::default(),)),
    );
    assert_eq!(one(host::sent()).method, ERROR);
}

fn store(keys: &[&[u8]]) -> Store {
    let mut store = Store::default();
    let writes: Vec<Write> = keys
        .iter()
        .map(|key| Write {
            table: "t".to_string(),
            key: key.to_vec(),
            value: Some(vec![key.len() as u8]),
            check: false,
            expect: None,
        })
        .collect();
    assert!(store.apply(&writes));
    store
}

fn keys(page: &ScanConnection) -> Vec<Vec<u8>> {
    page.edges.iter().map(|e| e.cursor.clone()).collect()
}

/// THE FAULT THIS CATCHES: a bound taken as inclusive (a row shown twice,
/// at the end of one page and the start of the next), an empty key taken
/// for no bound (the first row never passed), or a page that says no more
/// rows follow when they do.
#[test]
fn a_store_is_scanned_between_two_keys_that_are_both_left_out() {
    // The empty key is a row like any other, and the least.
    let rows: [&[u8]; 5] = [b"", b"a", b"b", b"b\0", b"c"];
    let store = store(&rows);
    let scan = |page: ScanPage| store.scan("t", &page).unwrap();

    let first = scan(ScanPage::first(2));
    assert_eq!(keys(&first), [b"".to_vec(), b"a".to_vec()]);
    assert!(first.page_info.has_next_page && !first.page_info.has_previous_page);
    assert_eq!(first.page_info.start_cursor, b"");
    assert_eq!(first.page_info.end_cursor, b"a");
    // A row carries its bytes, not its key's.
    assert_eq!(first.edges[1].node, [1]);

    // After a key: that row is left out, and the rows before it are told.
    let next = scan(ScanPage {
        after: Some(b"a".to_vec()),
        ..ScanPage::first(2)
    });
    assert_eq!(keys(&next), [b"b".to_vec(), b"b\0".to_vec()]);
    assert!(next.page_info.has_next_page && next.page_info.has_previous_page);

    // After the EMPTY key: the empty key's row is passed. With no bound it
    // is the first row.
    let after_least = scan(ScanPage {
        after: Some(Vec::new()),
        ..ScanPage::first(1)
    });
    assert_eq!(keys(&after_least), [b"a".to_vec()]);
    assert!(after_least.page_info.has_previous_page);

    // From the back, before a key: that row is left out too.
    let last = scan(ScanPage {
        before: Some(b"c".to_vec()),
        ..ScanPage::last(2)
    });
    assert_eq!(keys(&last), [b"b".to_vec(), b"b\0".to_vec()]);
    assert!(last.page_info.has_next_page && last.page_info.has_previous_page);
    let whole_back = scan(ScanPage::last(10));
    assert_eq!(keys(&whole_back).len(), 5);
    assert!(!whole_back.page_info.has_next_page && !whole_back.page_info.has_previous_page);

    // Between two keys, both left out; and nothing between a key and itself.
    let between = scan(ScanPage {
        after: Some(b"a".to_vec()),
        before: Some(b"c".to_vec()),
        ..ScanPage::first(10)
    });
    assert_eq!(keys(&between), [b"b".to_vec(), b"b\0".to_vec()]);
    let none = scan(ScanPage {
        after: Some(b"b".to_vec()),
        before: Some(b"b".to_vec()),
        ..ScanPage::first(10)
    });
    assert_eq!(none, ScanConnection::default());

    // A table nobody wrote is an empty page, and a scan with no size, or
    // with both, is refused.
    assert_eq!(
        store.scan("other", &ScanPage::first(3)).unwrap(),
        ScanConnection::default()
    );
    assert!(store.scan("t", &ScanPage::default()).is_err());
    assert!(store
        .scan(
            "t",
            &ScanPage {
                last: Some(1),
                ..ScanPage::first(1)
            }
        )
        .is_err());

    // The page a `Page` asks for is the same rows, with each key as its
    // hex: the one windowing serves both.
    let by_text = store.range("t", &Page::after(2, cursor_of(b"a"))).unwrap();
    assert_eq!(by_text, next.into_connection());
    // And an EMPTY text cursor is none: the page is from the start, with
    // the empty key's row in it.
    let from_start = store.range("t", &Page::after(2, "")).unwrap();
    assert_eq!(from_start, first.into_connection());
}
