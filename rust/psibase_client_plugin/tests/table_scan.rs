//! A table read a page at a time: the host is asked with `table_scan`,
//! whose cursors are the rows' KEYS as bytes, and never with the call it
//! replaced (`table_range`, whose cursors were text). A key is at most
//! 1024 bytes wherever one is handed over.
//!
//! The records are held to the bytes they pack to, written out here (how a
//! record packs is said at the top of `contract_shapes.rs`; a record whose
//! every member is bounded is small enough that its places are 2 bytes
//! wide, not 4). What the library does with them is run against the played
//! host (`rt::testing`).
//!
//! The packed forms are also in ONE FILE that every side reads
//! (`tests/data/packed-scan.json`). THE FILE IS COMPARED BEFORE IT IS
//! WRITTEN (`data_file::held_to`): with `UPDATE_VECTORS` set a file that
//! differs is written, and the run that wrote it fails all the same. Run
//! it once more without the variable.

use pcp::envelope::{Envelope, ERROR, HOST, OK};
use pcp::page::{
    cursor_of, key_out_of_bounds, name_out_of_bounds, table_call_too_long, value_out_of_bounds,
    ScanConnection, ScanEdge, ScanPage, ScanPageInfo, MAX_KEY, MAX_PAGE, MAX_PAGE_BYTES,
    MAX_TABLE_CALL, MAX_TABLE_NAME, MAX_VALUE, MAX_WRITES,
};
use pcp::rt::testing as host;
use pcp::store::{writes_out_of_bounds, Store, Write};
use pcp::table::Row;
use pcp::{host as broker, interface, table, Batch, Connection, Page, Result, Table};
use psibase_client_plugin as pcp;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

mod data_file;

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

/// A row found by text: its key is as long as its name makes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Named {
    pub name: String,
}
table!(Named, persistent, String, |row| row.name.clone());

/// The same, kept in the module's own memory.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Held {
    pub name: String,
}
table!(Held, transient, String, |row| row.name.clone());

/// A row of a table whose NAME is one byte over the most a name may be,
/// kept by the host; the same in the module's own memory; and a table
/// whose name is exactly the most.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OverNamed {
    pub id: u32,
}
table!(OverNamed as "nnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn", persistent, u32, |row| row.id);

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OverHeld {
    pub id: u32,
}
table!(OverHeld as "hhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhh", transient, u32, |row| row.id);

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MostNamed {
    pub id: u32,
}
table!(MostNamed as "mmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmm", persistent, u32, |row| row.id);

/// A row as long as its `data` makes it, kept by the host; and the same
/// in the module's own memory.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Big {
    pub id: u32,
    pub data: Vec<u8>,
}
table!(Big, persistent, u32, |row| row.id);

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct BigHeld {
    pub id: u32,
    pub data: Vec<u8>,
}
table!(BigHeld, transient, u32, |row| row.id);

/// A row of a table in the module's own memory, to write many of.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Many {
    pub id: u32,
}
table!(Many, transient, u32, |row| row.id);

/// Which call of a table `over_named` and `over_held` make.
const GET: u8 = 0;
const PUT: u8 = 1;
const ERASE: u8 = 2;
const SCAN: u8 = 3;

interface! {
    pub trait Api = "test" {
        fn kept(page: Page) -> Connection<Kept>;
        fn kept_by_keys(page: ScanPage) -> ScanConnection;
        fn named(name: String) -> Option<Named>;
        fn name(name: String);
        fn unname(name: String);
        fn name_both(first: String, second: String) -> bool;
        fn named_after(name: String) -> ScanConnection;
        fn named_before(name: String) -> ScanConnection;
        fn hold(name: String) -> u32;
        fn held_by_keys(page: ScanPage) -> ScanConnection;
        fn held_after(name: String) -> ScanConnection;
        fn over_named(call: u8) -> bool;
        fn over_held(call: u8) -> bool;
        fn most_named() -> bool;
        fn keep_big(data: u32);
        fn hold_big(data: u32) -> u32;
        fn expect_big(data: u32) -> bool;
        fn keep_many(count: u32) -> bool;
        fn hold_many(count: u32) -> u32;
        fn keep_group(lengths: Vec<u32>) -> bool;
        fn hold_group(lengths: Vec<u32>) -> u32;
    }
}

/// One of the four calls of a table, on a row of id 1: `true` when the
/// table took it.
async fn call_of<R: Row<Key = u32>>(call: u8, row: R) -> Result<bool> {
    let table = Table::<R>::new();
    match call {
        GET => table.get(&1).await.map(|_| true),
        PUT => table.put(&row).await.map(|()| true),
        ERASE => table.erase(&1).await.map(|()| true),
        _ => table.scan(ScanPage::first(1)).await.map(|_| true),
    }
}

struct Plugin;

impl ApiHandler for Plugin {
    async fn kept(&self, page: Page) -> Result<Connection<Kept>> {
        Table::<Kept>::new().range(page).await
    }
    async fn kept_by_keys(&self, page: ScanPage) -> Result<ScanConnection> {
        Table::<Kept>::new().scan(page).await
    }
    async fn named(&self, name: String) -> Result<Option<Named>> {
        Table::<Named>::new().get(&name).await
    }
    async fn name(&self, name: String) -> Result<()> {
        Table::<Named>::new().put(&Named { name }).await
    }
    async fn unname(&self, name: String) -> Result<()> {
        Table::<Named>::new().erase(&name).await
    }
    async fn name_both(&self, first: String, second: String) -> Result<bool> {
        Batch::new()
            .put(&Named { name: first })
            .put(&Named { name: second })
            .commit()
            .await
    }
    // The page is made HERE, from a name: a scan that a plugin's own
    // caller hands it is held to a key's length where it is unpacked.
    async fn named_after(&self, name: String) -> Result<ScanConnection> {
        let page = ScanPage {
            after: Some(psio::to_key(&name)),
            ..ScanPage::first(1)
        };
        Table::<Named>::new().scan(page).await
    }
    async fn named_before(&self, name: String) -> Result<ScanConnection> {
        let page = ScanPage {
            before: Some(psio::to_key(&name)),
            ..ScanPage::last(1)
        };
        Table::<Named>::new().scan(page).await
    }
    async fn hold(&self, name: String) -> Result<u32> {
        let table = Table::<Held>::new();
        let put = table.put(&Held { name }).await;
        put.map(|()| table.len() as u32)
    }
    async fn held_by_keys(&self, page: ScanPage) -> Result<ScanConnection> {
        Table::<Held>::new().scan(page).await
    }
    async fn held_after(&self, name: String) -> Result<ScanConnection> {
        let page = ScanPage {
            after: Some(psio::to_key(&name)),
            ..ScanPage::first(1)
        };
        Table::<Held>::new().scan(page).await
    }
    async fn over_named(&self, call: u8) -> Result<bool> {
        call_of(call, OverNamed { id: 1 }).await
    }
    async fn over_held(&self, call: u8) -> Result<bool> {
        call_of(call, OverHeld { id: 1 }).await
    }
    async fn most_named(&self) -> Result<bool> {
        call_of(GET, MostNamed { id: 1 }).await
    }
    // The rows are made HERE, as long as asked: a row is its `data` and
    // the 12 bytes that every row of this shape has around it.
    async fn keep_big(&self, data: u32) -> Result<()> {
        let data = vec![0x5a; data as usize];
        Table::<Big>::new().put(&Big { id: 1, data }).await
    }
    async fn hold_big(&self, data: u32) -> Result<u32> {
        let table = Table::<BigHeld>::new();
        let data = vec![0x5a; data as usize];
        let put = table.put(&BigHeld { id: 1, data }).await;
        put.map(|()| table.len() as u32)
    }
    async fn expect_big(&self, data: u32) -> Result<bool> {
        let expected = Big {
            id: 1,
            data: vec![0x5a; data as usize],
        };
        let row = Big {
            id: 1,
            data: vec![1],
        };
        Table::<Big>::new().put_if(&row, Some(&expected)).await
    }
    async fn keep_many(&self, count: u32) -> Result<bool> {
        let mut batch = Batch::new();
        for id in 0..count {
            batch = batch.put(&Kept { id, count: 1 });
        }
        batch.commit().await
    }
    async fn hold_many(&self, count: u32) -> Result<u32> {
        let mut batch = Batch::new();
        for id in 0..count {
            batch = batch.put(&Many { id });
        }
        let applied = batch.commit().await;
        applied.map(|_| Table::<Many>::new().len() as u32)
    }
    // One group of rows made HERE, each with `data` as long as asked: a
    // group for the host, and the same group for the module's own memory.
    async fn keep_group(&self, lengths: Vec<u32>) -> Result<bool> {
        let mut batch = Batch::new();
        for (id, length) in lengths.into_iter().enumerate() {
            batch = batch.put(&Big {
                id: id as u32,
                data: vec![0x5a; length as usize],
            });
        }
        batch.commit().await
    }
    async fn hold_group(&self, lengths: Vec<u32>) -> Result<u32> {
        let mut batch = Batch::new();
        for (id, length) in lengths.into_iter().enumerate() {
            batch = batch.put(&BigHeld {
                id: id as u32,
                data: vec![0x5a; length as usize],
            });
        }
        let applied = batch.commit().await;
        applied.map(|_| Table::<BigHeld>::new().len() as u32)
    }
}

pcp::export! {
    interfaces: [api::Tag],
    tables: [Kept, Named, Held],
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

/// Asks the plugin `method` as its own view does, and hands back the one
/// message the plugin then sent: its question to the host, or its answer.
fn ask(number: u64, method: &str, body: Vec<u8>) -> Envelope {
    host::request(__dispatcher, "test/view", number, method, body);
    one(host::sent())
}

/// The one message was the plugin's refusal to its caller, in these words:
/// so the host was asked nothing.
fn refused(sent: Envelope) -> String {
    assert_eq!(
        (sent.to.as_str(), sent.method.as_str()),
        ("test/view", ERROR),
        "the one message is the refusal to the caller: {sent:?}"
    );
    psio::from_pssz::<String>(&sent.body).unwrap()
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
    let packed = bytes(SCAN_PAGE_AFTER_LEAST);
    assert_eq!(hex(&psio::to_pssz(&from_least)), hex(&packed));
    assert_eq!(psio::from_pssz::<ScanPage>(&packed).unwrap(), from_least);
    let packed = bytes(SCAN_PAGE_FIRST);
    assert_eq!(hex(&psio::to_pssz(&ScanPage::first(2))), hex(&packed));
    assert_eq!(
        psio::from_pssz::<ScanPage>(&packed).unwrap(),
        ScanPage::first(2)
    );
}

/// 4 bytes of fixed part, said in 2 (the two members that are none, and
/// last, are not written): where `first` is, where `after` is; then 2, and
/// the key behind the byte that says it is there.
const SCAN_PAGE_AFTER: &str = "0400 0400 0800 02000000 01 00000007";
/// All four members: `first` is none (nothing where it would be), `after`
/// is none (the one byte 0), `last` is 3, `before` is the one byte ff.
const SCAN_PAGE_BEFORE: &str = "0800 0800 0800 0900 0d00 00 03000000 01 ff";
const SCAN_PAGE_FIRST: &str = "0200 0200 02000000";
/// After the EMPTY key: the byte that says a key is there, and no key
/// bytes behind it.
const SCAN_PAGE_AFTER_LEAST: &str = "0400 0400 0800 02000000 01";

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
            start_cursor: Some(vec![0, 0, 0, 8]),
            end_cursor: Some(vec![0, 0, 0, 9]),
        },
        block: 0x0102_0304,
    }
}

/// A page whose one row is under the empty key.
fn the_least_row() -> ScanConnection {
    ScanConnection {
        edges: vec![ScanEdge {
            node: vec![0xc1],
            cursor: Vec::new(),
        }],
        page_info: ScanPageInfo {
            has_next_page: true,
            has_previous_page: false,
            start_cursor: Some(Vec::new()),
            end_cursor: Some(Vec::new()),
        },
        block: 0,
    }
}

/// THE FAULT THIS CATCHES: a page answered with its members in another
/// order, a row's bytes and its key changed about, or a page of no rows
/// that reads as a page whose row is under the empty key.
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
    // The standing: the two flags, then the keys of the two ends, each
    // behind the byte that says it is there.
    assert_eq!(
        hex(&psio::to_pssz(&two_rows().page_info)),
        hex(&bytes(SCAN_PAGE_INFO))
    );

    // NO ROWS: the two ends are none, and nothing is written for them.
    let none = ScanConnection::default();
    assert_eq!(none.page_info.start_cursor, None);
    assert_eq!(none.page_info.end_cursor, None);
    let packed = bytes(SCAN_CONNECTION_NO_ROWS);
    assert_eq!(hex(&psio::to_pssz(&none)), hex(&packed));
    assert_eq!(psio::from_pssz::<ScanConnection>(&packed).unwrap(), none);
    assert_eq!(
        hex(&psio::to_pssz(&none.page_info)),
        hex(&bytes(SCAN_PAGE_INFO_NO_ROWS))
    );

    // THE EMPTY KEY'S ROW: its ends are there and empty, and are not the
    // bytes of "no rows".
    let least = the_least_row();
    let packed = bytes(SCAN_PAGE_INFO_LEAST);
    assert_eq!(hex(&psio::to_pssz(&least.page_info)), hex(&packed));
    assert_eq!(
        psio::from_pssz::<ScanPageInfo>(&packed).unwrap(),
        least.page_info
    );
    assert_ne!(packed, bytes(SCAN_PAGE_INFO_NO_ROWS));
    assert_eq!(
        psio::from_pssz::<ScanConnection>(&psio::to_pssz(&least)).unwrap(),
        least
    );
}

/// The fixed part (12: the rows at 12, the standing at 55, the block);
/// the two rows, each found by where it begins among them (8 and 26); the
/// standing.
const SCAN_CONNECTION: &str = "0c000000 0c000000 37000000 04030201 \
     08000000 1a000000 \
     08000000 08000000 0a000000 a1a2 00000008 \
     08000000 08000000 09000000 b1 00000009 \
     0600 01 00 0600 0b00 01 00000008 01 00000009";
const SCAN_EDGE: &str = "08000000 08000000 0a000000 a1a2 00000008";
/// 6 bytes of fixed part, said in 2: the two flags, where the first key
/// is, where the last key is; then each key behind its byte.
const SCAN_PAGE_INFO: &str = "0600 01 00 0600 0b00 01 00000008 01 00000009";
/// The two flags and nothing else: the ends are none, and are left out.
const SCAN_PAGE_INFO_NO_ROWS: &str = "0200 00 00";
const SCAN_PAGE_INFO_LEAST: &str = "0600 01 00 0600 0700 01 01";
const SCAN_CONNECTION_NO_ROWS: &str = "0c000000 0c000000 0c000000 00000000 0200 00 00";

/// THE FAULT THIS CATCHES: a persistent table still read by the call that
/// is gone (no host answers it: every page of every persistent table would
/// fail), or read with a cursor that is not the key.
#[test]
fn a_persistent_table_is_read_by_table_scan_with_the_keys_as_bytes() {
    start();
    let after = Page::after(2, cursor_of(&key(7)));
    let asked = ask(1, "kept", psio::to_pssz(&(after,)));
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
            start_cursor: Some(key(8)),
            end_cursor: Some(key(9)),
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
    let asked = ask(2, "kept", psio::to_pssz(&(before,)));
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
    // A page of no rows: its ends are none, and as text they are empty.
    host::reply(
        __dispatcher,
        asked.request,
        OK,
        psio::to_pssz(&ScanConnection::default()),
    );
    let page: Connection<Kept> = psio::from_pssz(&one(host::sent()).body).unwrap();
    assert!(page.edges.is_empty());
    assert_eq!(
        (
            page.page_info.start_cursor.as_str(),
            page.page_info.end_cursor.as_str()
        ),
        ("", "")
    );
}

/// The table's name (`Kept`), then the scan as it packs alone
/// (`SCAN_PAGE_AFTER`).
const TABLE_SCAN_ARGS: &str = "08000000 08000000 0c000000 4b657074 \
     0400 0400 0800 02000000 01 00000007";

/// THE FAULT THIS CATCHES: text that is no cursor sent to the host as some
/// key or other, so that a page of the wrong rows comes back with nothing
/// to say so; a second text taken for a key that has one already (upper
/// case); the empty text taken for a cursor at all.
#[test]
fn a_cursor_that_is_no_keys_hex_fails_before_the_host_is_asked() {
    start();
    for cursor in ["zz", "abc", "0g", "0A", "FF", ""] {
        for page in [Page::after(2, cursor), Page::before(2, cursor)] {
            let said = refused(ask(1, "kept", psio::to_pssz(&(page,))));
            assert_eq!(said, "not a cursor", "{cursor:?}");
        }
    }
    // The lower-case text of the same key is a cursor.
    let asked = ask(2, "kept", psio::to_pssz(&(Page::after(2, "0a"),)));
    assert_eq!(asked.method, "table_scan");
    // And a page with no size, as before.
    let said = refused(ask(3, "kept", psio::to_pssz(&(Page::default(),))));
    assert_eq!(said, "a page needs a size: `first` or `last`");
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
    assert!(store.apply(&writes).unwrap());
    store
}

fn keys(page: &ScanConnection) -> Vec<Vec<u8>> {
    page.edges.iter().map(|e| e.cursor.clone()).collect()
}

/// THE FAULT THIS CATCHES: a bound taken as inclusive (a row shown twice,
/// at the end of one page and the start of the next), an empty key taken
/// for no bound (the first row never passed), a page that says no more
/// rows follow when they do, or a scan whose bounds are the wrong way
/// round stopping the host that answers it.
#[test]
fn a_store_is_scanned_between_two_keys_that_are_both_left_out() {
    // The empty key is a row like any other, and the least.
    let rows: [&[u8]; 5] = [b"", b"a", b"b", b"b\0", b"c"];
    let store = store(&rows);
    let scan = |page: ScanPage| store.scan("t", &page).unwrap();

    let first = scan(ScanPage::first(2));
    assert_eq!(keys(&first), [b"".to_vec(), b"a".to_vec()]);
    assert!(first.page_info.has_next_page && !first.page_info.has_previous_page);
    assert_eq!(first.page_info.start_cursor, Some(b"".to_vec()));
    assert_eq!(first.page_info.end_cursor, Some(b"a".to_vec()));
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
    // Before the EMPTY key there is nothing, whatever the table holds.
    let before_least = scan(ScanPage {
        before: Some(Vec::new()),
        ..ScanPage::last(2)
    });
    assert!(before_least.edges.is_empty());
    assert_eq!(before_least.page_info.end_cursor, None);
    assert!(before_least.page_info.has_next_page && !before_least.page_info.has_previous_page);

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
    // THE BOUNDS THE WRONG WAY ROUND (`after` above `before`): no rows, in
    // either direction, and the host that answers is not stopped by it.
    // Both flags are false, though rows lie on both sides.
    for size in [ScanPage::first(2), ScanPage::last(2)] {
        let crossed = scan(ScanPage {
            after: Some(b"b\0".to_vec()),
            before: Some(b"a".to_vec()),
            ..size
        });
        assert_eq!(crossed, ScanConnection::default());
    }

    // A page of NO SIZE that is asked for by saying 0: no rows, and what
    // follows is told.
    let nothing = scan(ScanPage::first(0));
    assert!(nothing.edges.is_empty());
    assert!(nothing.page_info.has_next_page);
    // More than a page holds is a page's most: here, all there is.
    let most = scan(ScanPage::first(1000));
    assert_eq!(keys(&most).len(), 5);
    assert!(!most.page_info.has_next_page);
    let many: Vec<Vec<u8>> = (0..150u16).map(|i| i.to_be_bytes().to_vec()).collect();
    let many: Vec<&[u8]> = many.iter().map(Vec::as_slice).collect();
    let big = self::store(&many);
    for size in [ScanPage::first(1000), ScanPage::last(1000)] {
        let page = big.scan("t", &size).unwrap();
        assert_eq!(page.edges.len(), MAX_PAGE as usize);
    }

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
    let by_text = ScanPage::try_from(&Page::after(2, cursor_of(b"a"))).unwrap();
    assert_eq!(scan(by_text), next);
    let as_text = next.into_connection();
    assert_eq!(
        as_text
            .edges
            .iter()
            .map(|e| e.cursor.as_str())
            .collect::<Vec<_>>(),
        ["62", "6200"]
    );
    assert_eq!(as_text.page_info.end_cursor, "6200");
}

/// THE FAULT THIS CATCHES (the bytes form): a page of no rows whose end is
/// written as EMPTY BYTES. A reader that pages on "after the end" would
/// then ask after the empty key, and the row under it is never seen.
#[test]
fn a_page_of_no_rows_has_no_ends_so_the_empty_keys_row_is_not_passed_by() {
    let rows: [&[u8]; 2] = [b"", b"a"];
    let store = store(&rows);
    let nothing = store.scan("t", &ScanPage::first(0)).unwrap();
    assert!(nothing.edges.is_empty());
    assert!(nothing.page_info.has_next_page);
    assert_eq!(
        (
            &nothing.page_info.start_cursor,
            &nothing.page_info.end_cursor
        ),
        (&None, &None),
        "a page with no rows has no ends"
    );
    // Paging on from that end is paging on from no bound: the empty key's
    // row is the first one answered.
    let on = store
        .scan(
            "t",
            &ScanPage {
                after: nothing.page_info.end_cursor.clone(),
                ..ScanPage::first(1)
            },
        )
        .unwrap();
    assert_eq!(keys(&on), [b"".to_vec()]);
    // Its end IS there, and is the empty key: the next page passes it.
    assert_eq!(on.page_info.end_cursor, Some(Vec::new()));
    let last = store
        .scan(
            "t",
            &ScanPage {
                after: on.page_info.end_cursor.clone(),
                ..ScanPage::first(1)
            },
        )
        .unwrap();
    assert_eq!(keys(&last), [b"a".to_vec()]);
    assert!(!last.page_info.has_next_page);
}

/// A played host's answer to the scan the plugin asked: from `store`,
/// whatever table the plugin named.
fn answer_from(store: &Store, asked: &Envelope) -> ScanConnection {
    assert_eq!(
        (asked.to.as_str(), asked.method.as_str()),
        (HOST, "table_scan")
    );
    let args: broker::api::args::table_scan = psio::from_pssz(&asked.body).unwrap();
    let page = store.scan("t", &args.page).unwrap();
    host::reply(__dispatcher, asked.request, OK, psio::to_pssz(&page));
    page
}

/// A store whose table has a row under the EMPTY key and one under `7`,
/// each a packed `Kept`.
fn with_the_least_row() -> Store {
    let mut store = Store::default();
    let row = |key: Vec<u8>, id: u32| Write {
        table: "t".to_string(),
        key,
        value: Some(psio::to_pssz(&Kept { id, count: 1 })),
        check: false,
        expect: None,
    };
    assert!(store.apply(&[row(Vec::new(), 0), row(key(7), 7)]).unwrap());
    store
}

/// THE FAULT THIS CATCHES (the text form): the empty text read back as "no
/// cursor". The empty key's row has the empty text for its cursor, so a
/// plugin that pages on after it would be answered the same row again.
#[test]
fn text_never_names_the_empty_key_so_its_row_is_not_answered_twice() {
    start();
    let store = with_the_least_row();
    let asked = ask(1, "kept", psio::to_pssz(&(Page::first(1),)));
    answer_from(&store, &asked);
    let page: Connection<Kept> = psio::from_pssz(&one(host::sent()).body).unwrap();
    assert_eq!(page.nodes().map(|row| row.id).collect::<Vec<_>>(), [0]);
    assert!(page.page_info.has_next_page);
    // Its cursor is the empty text: text has no name for the empty key.
    assert_eq!(page.page_info.end_cursor, "");
    // Paging on after it is REFUSED; the same row does not come again.
    let on = Page::after(1, page.page_info.end_cursor.clone());
    let said = refused(ask(2, "kept", psio::to_pssz(&(on,))));
    assert_eq!(said, "not a cursor");

    // BY KEYS the same table is paged through, each row once.
    let asked = ask(3, "kept_by_keys", psio::to_pssz(&(ScanPage::first(1),)));
    answer_from(&store, &asked);
    let first: ScanConnection = psio::from_pssz(&one(host::sent()).body).unwrap();
    assert_eq!(keys(&first), [Vec::<u8>::new()]);
    assert_eq!(first.page_info.end_cursor, Some(Vec::new()));
    let on = ScanPage {
        after: first.page_info.end_cursor.clone(),
        ..ScanPage::first(1)
    };
    let asked = ask(4, "kept_by_keys", psio::to_pssz(&(on,)));
    answer_from(&store, &asked);
    let second: ScanConnection = psio::from_pssz(&one(host::sent()).body).unwrap();
    assert_eq!(keys(&second), [key(7)]);
    assert!(!second.page_info.has_next_page);
}

/// THE FAULT THIS CATCHES: a table read by keys through text after all
/// (the bounds made hex on the way), or the rows unpacked and packed again
/// on the way back: what the host is asked is the page as it was given,
/// and what the caller is handed is what the host answered.
#[test]
fn a_table_is_scanned_by_keys_and_hands_back_the_rows_as_bytes() {
    start();
    let page = ScanPage {
        after: Some(key(7)),
        before: Some(key(10)),
        ..ScanPage::first(2)
    };
    let asked = ask(1, "kept_by_keys", psio::to_pssz(&(page.clone(),)));
    assert_eq!(
        (asked.to.as_str(), asked.method.as_str()),
        (HOST, "table_scan")
    );
    let args: broker::api::args::table_scan = psio::from_pssz(&asked.body).unwrap();
    assert_eq!((args.table.as_str(), &args.page), ("Kept", &page));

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
            has_next_page: false,
            has_previous_page: true,
            start_cursor: Some(key(8)),
            end_cursor: Some(key(9)),
        },
        block: 41,
    };
    host::reply(__dispatcher, asked.request, OK, psio::to_pssz(&answer));
    let reply = one(host::sent());
    assert_eq!(reply.method, OK);
    assert_eq!(hex(&reply.body), hex(&psio::to_pssz(&answer)));
    let handed: ScanConnection = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(
        psio::from_pssz::<Kept>(&handed.edges[1].node).unwrap(),
        rows[1]
    );

    // A transient table is read the same way, and asks nobody.
    host::request(
        __dispatcher,
        "test/view",
        2,
        "hold",
        psio::to_pssz(&("b".to_string(),)),
    );
    host::request(
        __dispatcher,
        "test/view",
        3,
        "hold",
        psio::to_pssz(&("a".to_string(),)),
    );
    host::sent();
    let reply = ask(4, "held_by_keys", psio::to_pssz(&(ScanPage::last(1),)));
    assert_eq!(
        (reply.to.as_str(), reply.method.as_str()),
        ("test/view", OK)
    );
    let held: ScanConnection = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(keys(&held), [psio::to_key(&"b".to_string())]);
    assert!(held.page_info.has_previous_page && !held.page_info.has_next_page);
    assert_eq!(
        psio::from_pssz::<Held>(&held.edges[0].node).unwrap().name,
        "b"
    );
}

/// THE FAULT THIS CATCHES: a host that answers more rows than were asked
/// for (how much a module holds would be the host's to decide), a row
/// that is not the table's, or bytes that are no page: each handed on to
/// the plugin's caller as if it were the page.
#[test]
fn an_answer_of_too_many_rows_or_of_rows_that_are_not_the_tables_is_refused() {
    let rows = [Kept { id: 8, count: 80 }, Kept { id: 9, count: 90 }];
    let two = ScanConnection {
        edges: rows
            .iter()
            .map(|row| ScanEdge {
                node: psio::to_pssz(row),
                cursor: key(row.id),
            })
            .collect(),
        page_info: ScanPageInfo {
            has_next_page: false,
            has_previous_page: false,
            start_cursor: Some(key(8)),
            end_cursor: Some(key(9)),
        },
        block: 0,
    };
    let mut not_a_row = two.clone();
    not_a_row.edges[1].node = vec![1];

    let calls = [
        ("kept", psio::to_pssz(&(Page::first(1),))),
        ("kept_by_keys", psio::to_pssz(&(ScanPage::first(1),))),
        ("kept", psio::to_pssz(&(Page::last(1),))),
    ];
    for (method, body) in calls {
        start();
        // Two rows where one was asked for.
        let asked = ask(1, method, body);
        assert_eq!(asked.method, "table_scan");
        host::reply(__dispatcher, asked.request, OK, psio::to_pssz(&two));
        assert_eq!(
            refused(one(host::sent())),
            "table scan exceeded the requested page size",
            "{method}"
        );
    }
    for method in ["kept", "kept_by_keys"] {
        start();
        let two_asked = |number: u64| {
            let body = if method == "kept" {
                psio::to_pssz(&(Page::first(2),))
            } else {
                psio::to_pssz(&(ScanPage::first(2),))
            };
            ask(number, method, body)
        };
        // As many as were asked for: taken.
        let asked = two_asked(1);
        host::reply(__dispatcher, asked.request, OK, psio::to_pssz(&two));
        assert_eq!(one(host::sent()).method, OK, "{method}");
        // A row that does not unpack as the table's row: the page is
        // refused whole.
        let asked = two_asked(2);
        host::reply(__dispatcher, asked.request, OK, psio::to_pssz(&not_a_row));
        let said = refused(one(host::sent()));
        assert!(said.starts_with("pssz"), "{method}: {said}");
        // Bytes that are no page at all.
        let asked = two_asked(3);
        host::reply(__dispatcher, asked.request, OK, vec![0, 1]);
        let said = refused(one(host::sent()));
        assert!(said.starts_with("pssz"), "{method}: {said}");
    }
}

/// THE FAULT THIS CATCHES: a store that came to hold a row under a key
/// over the most (its rows are a public member, and a host loads them from
/// a file that anything may have written) handing that row out, under a
/// cursor no reader takes.
#[test]
fn a_store_does_not_hand_out_a_row_whose_key_is_over_the_most() {
    let mut store = store(&[b"a", b"b"]);
    let rows = store.tables.get_mut("t").expect("the table");
    rows.insert(vec![b'k'; MAX_KEY + 1], vec![1]);
    for page in [ScanPage::first(10), ScanPage::last(1)] {
        let refused = store.scan("t", &page).expect_err("the long key's row");
        assert_eq!(refused.to_string(), KEY_TOO_LONG, "{page:?}");
    }
    // A page that does not reach the row is answered.
    let two = store.scan("t", &ScanPage::first(2)).unwrap();
    assert_eq!(keys(&two), [b"a".to_vec(), b"b".to_vec()]);
    assert!(two.page_info.has_next_page);
}

/// THE FAULT THIS CATCHES: a store that a host LOADED (a file another
/// build wrote, or another program) taken as it is, with a table's name,
/// a key or a row over its most in it. The calls hold what they are
/// handed and do not look at what a store already has. And the rule for
/// such a store answering in another rule's words, passing by a table
/// that has a name and no rows, or refusing what is exactly at a most.
#[test]
fn a_store_that_is_loaded_is_held_to_the_mosts_of_what_it_holds() {
    // Nothing held, and tables of no rows: within every most.
    assert_eq!(Store::default().out_of_bounds(), None);
    let mut no_rows = Store::default();
    for name in [String::new(), "t".to_string(), "n".repeat(MAX_TABLE_NAME)] {
        no_rows.tables.insert(name, Default::default());
    }
    assert_eq!(no_rows.len("t"), 0);
    assert_eq!(no_rows.out_of_bounds(), None);
    // A table of NO ROWS has a name too.
    no_rows
        .tables
        .insert("n".repeat(MAX_TABLE_NAME + 1), Default::default());
    assert_eq!(no_rows.out_of_bounds(), Some(NAME_TOO_LONG));

    // A store as a file fills one: beside two rows that a call wrote, one
    // row PUT IN PLACE, under a name, a key and a value of these lengths.
    let holding = |name: usize, key: usize, value: usize| {
        let mut store = store(&[b"a", b"b"]);
        store
            .tables
            .entry("n".repeat(name))
            .or_default()
            .insert(vec![b'k'; key], vec![0x5a; value]);
        store
    };
    // All three exactly AT their mosts: within them.
    let at = holding(MAX_TABLE_NAME, MAX_KEY, MAX_VALUE);
    assert_eq!(at.out_of_bounds(), None);
    // ONE BYTE OVER one of them, the other two at theirs: refused, in
    // that rule's own words.
    for (name, key, value, words) in [
        (MAX_TABLE_NAME + 1, MAX_KEY, MAX_VALUE, NAME_TOO_LONG),
        (MAX_TABLE_NAME, MAX_KEY + 1, MAX_VALUE, KEY_TOO_LONG),
        (MAX_TABLE_NAME, MAX_KEY, MAX_VALUE + 1, VALUE_TOO_LONG),
    ] {
        let over = holding(name, key, value);
        assert_eq!(over.out_of_bounds(), Some(words), "{name} {key} {value}");
    }
    // The words are the rules' own: what a call is refused in.
    assert_eq!(
        name_out_of_bounds(&"n".repeat(MAX_TABLE_NAME + 1)),
        Some(NAME_TOO_LONG)
    );
    assert_eq!(key_out_of_bounds(&[0; MAX_KEY + 1]), Some(KEY_TOO_LONG));

    // AS A HOST LOADS ONE: packed and unpacked. The unpack takes the
    // store as it is (its rows have no bound on the type); the rule
    // refuses it.
    let over = holding(MAX_TABLE_NAME, MAX_KEY, MAX_VALUE + 1);
    let loaded: Store = psio::from_pssz(&psio::to_pssz(&over)).expect("a store unpacks");
    assert!(loaded == over);
    assert_eq!(loaded.out_of_bounds(), Some(VALUE_TOO_LONG));
    let loaded: Store = psio::from_pssz(&psio::to_pssz(&at)).expect("a store unpacks");
    assert_eq!(loaded.out_of_bounds(), None);

    // THE FIRST OF a name, a key, a value, wherever in the store each
    // is: here the long row comes first in the store's order, the long
    // key after it and the long name last.
    let mut all = Store::default();
    let rows = |store: &mut Store, table: &str, key: Vec<u8>, value: Vec<u8>| {
        store
            .tables
            .entry(table.to_string())
            .or_default()
            .insert(key, value);
    };
    rows(&mut all, "a", vec![0], vec![0x5a; MAX_VALUE + 1]);
    rows(&mut all, "b", vec![b'k'; MAX_KEY + 1], vec![1]);
    let long_name = "z".repeat(MAX_TABLE_NAME + 1);
    all.tables.insert(long_name.clone(), Default::default());
    assert_eq!(all.out_of_bounds(), Some(NAME_TOO_LONG));
    all.tables.remove(&long_name);
    assert_eq!(all.out_of_bounds(), Some(KEY_TOO_LONG));
    all.tables.remove("b");
    assert_eq!(all.out_of_bounds(), Some(VALUE_TOO_LONG));
    all.tables.remove("a");
    assert_eq!(all.out_of_bounds(), None);
}

/// THE FAULT THIS CATCHES: an answer of more rows than any page holds,
/// unpacked whole by a module (or by a host that reads one) before
/// anything looks at how many rows were asked for.
#[test]
fn an_answer_of_more_rows_than_a_page_holds_is_refused_as_it_is_unpacked() {
    let rows = |count: u32| {
        let edges: Vec<ScanEdge> = (0..count)
            .map(|id| ScanEdge {
                node: psio::to_pssz(&Kept { id, count: 1 }),
                cursor: key(id),
            })
            .collect();
        ScanConnection {
            page_info: ScanPageInfo {
                has_next_page: false,
                has_previous_page: false,
                start_cursor: edges.first().map(|edge| edge.cursor.clone()),
                end_cursor: edges.last().map(|edge| edge.cursor.clone()),
            },
            edges,
            block: 0,
        }
    };
    // The most rows: written (by the write that looks) and read.
    let most = rows(MAX_PAGE);
    let packed = psio::try_to_pssz(&most).expect("a page of the most rows");
    assert_eq!(packed, psio::to_pssz(&most));
    assert_eq!(psio::from_pssz::<ScanConnection>(&packed).unwrap(), most);
    // One more: no reader takes it, and the write that looks refuses.
    let over = rows(MAX_PAGE + 1);
    let why = psio::from_pssz::<ScanConnection>(&psio::to_pssz(&over))
        .expect_err("one row too many")
        .to_string();
    assert_eq!(why, "pssz: BoundedList overflow");
    assert!(psio::try_to_pssz(&over).is_err());

    // A module that asked for the most rows: 100 are taken, and 101 are
    // refused by the unpacking itself.
    start();
    let whole_page = || psio::to_pssz(&(ScanPage::first(MAX_PAGE),));
    let asked = ask(1, "kept_by_keys", whole_page());
    host::reply(__dispatcher, asked.request, OK, psio::to_pssz(&most));
    assert_eq!(one(host::sent()).method, OK);
    let asked = ask(2, "kept_by_keys", whole_page());
    host::reply(__dispatcher, asked.request, OK, psio::to_pssz(&over));
    let said = refused(one(host::sent()));
    assert!(said.contains("BoundedList overflow"), "{said}");
}

/// The longest name whose key is a key's most bytes, and that key.
fn longest_name() -> (String, Vec<u8>) {
    let name = (1..=MAX_KEY)
        .map(|length| "n".repeat(length))
        .find(|name| psio::to_key(name).len() == MAX_KEY)
        .expect("a text whose key is exactly the most bytes");
    let key = psio::to_key(&name);
    (name, key)
}

const KEY_TOO_LONG: &str = "a table's key is at most 1024 bytes";

/// THE FAULT THIS CATCHES: a key's bound taken off one of the types a key
/// is a member of, or put at another figure than `MAX_KEY`: a host that
/// unpacks a page, a row or a write would hold a key of any length.
#[test]
fn a_key_is_at_most_1024_bytes_wherever_one_is_handed_over() {
    assert_eq!(key_out_of_bounds(&[]), None);
    assert_eq!(key_out_of_bounds(&vec![7; MAX_KEY]), None);
    let said = key_out_of_bounds(&vec![7; MAX_KEY + 1]).expect("one byte too many");
    assert_eq!(said, KEY_TOO_LONG);
    // The words say the constant's figure.
    assert!(said.contains(&format!("at most {MAX_KEY} bytes")), "{said}");

    /// A record with a key of `length` bytes is written (by the write
    /// that looks) and read back at the most, and one byte over is packed
    /// by the plain write, refused by every reader, and refused by the
    /// write that looks.
    fn held<T>(what: &str, with_key: impl Fn(Vec<u8>) -> T)
    where
        T: psio::pssz::PsszPack<psio::Pssz>
            + psio::pssz::PsszUnpack<psio::Pssz>
            + PartialEq
            + std::fmt::Debug,
    {
        let most = with_key(vec![7; MAX_KEY]);
        let packed = psio::try_to_pssz(&most).unwrap_or_else(|why| panic!("{what}: {why}"));
        assert_eq!(packed, psio::to_pssz(&most), "{what}");
        assert_eq!(psio::from_pssz::<T>(&packed).unwrap(), most, "{what}");
        let over = with_key(vec![7; MAX_KEY + 1]);
        let packed = psio::to_pssz(&over);
        let why = psio::from_pssz::<T>(&packed).expect_err(what).to_string();
        assert_eq!(why, "pssz: BoundedList overflow", "{what}");
        assert!(psio::try_to_pssz(&over).is_err(), "{what}");
    }
    held("a scan's `after`", |key| ScanPage {
        after: Some(key),
        ..ScanPage::first(1)
    });
    held("a scan's `before`", |key| ScanPage {
        before: Some(key),
        ..ScanPage::last(1)
    });
    held("a row's key", |key| ScanEdge {
        node: vec![1],
        cursor: key,
    });
    held("a page's first key", |key| ScanPageInfo {
        start_cursor: Some(key),
        ..ScanPageInfo::default()
    });
    held("a page's last key", |key| ScanPageInfo {
        start_cursor: Some(vec![1]),
        end_cursor: Some(key),
        ..ScanPageInfo::default()
    });
    held("a write's key", |key| Write {
        table: "t".to_string(),
        key,
        value: Some(vec![1]),
        check: false,
        expect: None,
    });
    // And inside what crosses: a whole answer, and the bodies of the two
    // calls that carry a key in a record.
    let scan_body = |key: Vec<u8>| {
        psio::to_pssz(&broker::api::args::table_scan {
            table: "t".to_string(),
            page: ScanPage {
                after: Some(key),
                ..ScanPage::first(1)
            },
        })
    };
    let apply_body = |key: Vec<u8>| {
        psio::to_pssz(&broker::api::args::table_apply {
            writes: vec![Write {
                table: "t".to_string(),
                key,
                value: None,
                check: false,
                expect: None,
            }],
        })
    };
    let most = vec![7; MAX_KEY];
    let over = vec![7; MAX_KEY + 1];
    assert!(psio::from_pssz::<broker::api::args::table_scan>(&scan_body(most.clone())).is_ok());
    assert!(psio::from_pssz::<broker::api::args::table_apply>(&apply_body(most)).is_ok());
    let why = psio::from_pssz::<broker::api::args::table_scan>(&scan_body(over.clone()))
        .err()
        .expect("a scan after a key too long");
    assert_eq!(why.to_string(), "pssz: BoundedList overflow");
    let why = psio::from_pssz::<broker::api::args::table_apply>(&apply_body(over))
        .err()
        .expect("a write under a key too long");
    assert_eq!(why.to_string(), "pssz: BoundedList overflow");
    held("a scan's answer", |key| ScanConnection {
        edges: vec![ScanEdge {
            node: vec![1],
            cursor: key,
        }],
        ..ScanConnection::default()
    });

    // A store that is handed a scan with a longer bound refuses it in the
    // rule's words, as a table does before it asks.
    let rows: [&[u8]; 1] = [b"a"];
    let store = store(&rows);
    for page in [
        ScanPage {
            after: Some(vec![7; MAX_KEY + 1]),
            ..ScanPage::first(1)
        },
        ScanPage {
            before: Some(vec![7; MAX_KEY + 1]),
            ..ScanPage::last(1)
        },
    ] {
        assert_eq!(page.out_of_bounds(), Some(KEY_TOO_LONG));
        let said = store.scan("t", &page).expect_err("a bound too long");
        assert_eq!(said.to_string(), KEY_TOO_LONG);
    }
    let at_most = ScanPage {
        after: Some(vec![7; MAX_KEY]),
        before: Some(vec![8; MAX_KEY]),
        ..ScanPage::first(1)
    };
    assert_eq!(at_most.out_of_bounds(), None);
    assert!(store.scan("t", &at_most).is_ok());
}

/// THE FAULT THIS CATCHES: a store that looks up a key of any length and
/// answers "no row" (a host that answers `table_get` from it then never
/// refuses: the key is an argument by itself and no type holds it), or
/// one that writes a group with a longer key in it, or writes part of the
/// group before it finds the key.
#[test]
fn a_store_refuses_a_longer_key_in_a_get_and_in_a_group_of_writes_and_writes_none_of_it() {
    let write = |key: Vec<u8>, value: Option<Vec<u8>>| Write {
        table: "t".to_string(),
        key,
        value,
        check: false,
        expect: None,
    };
    let (most, over) = (vec![7u8; MAX_KEY], vec![7u8; MAX_KEY + 1]);
    let mut store = Store::default();

    // A key of the most bytes is a key: no row yet, then its row.
    assert_eq!(store.get("t", &most).unwrap(), None);
    assert!(store.apply(&[write(most.clone(), Some(vec![1]))]).unwrap());
    assert_eq!(store.get("t", &most).unwrap(), Some(vec![1]));

    // One byte more is refused in the rule's words: it is not "no row".
    let said = store.get("t", &over).expect_err("a key too long");
    assert_eq!(said.to_string(), KEY_TOO_LONG);

    // A group with such a key anywhere in it is refused whole: the write
    // before it is not made, and neither is the one after.
    let before = store.clone();
    let group = [
        write(b"a".to_vec(), Some(vec![2])),
        write(over.clone(), Some(vec![3])),
        write(b"b".to_vec(), Some(vec![4])),
    ];
    let said = store
        .apply(&group)
        .expect_err("a write under a key too long");
    assert_eq!(said.to_string(), KEY_TOO_LONG);
    assert_eq!(store, before, "nothing of the group was written");
    assert_eq!(store.len("t"), 1);

    // An erasure names a key too, and so does a write that only checks:
    // refused before the condition is looked at (it is not "false").
    let said = store
        .apply(&[write(over.clone(), None)])
        .expect_err("an erasure under a key too long");
    assert_eq!(said.to_string(), KEY_TOO_LONG);
    let checked = Write {
        check: true,
        expect: Some(vec![9]),
        ..write(over, Some(vec![5]))
    };
    let said = store
        .apply(&[checked])
        .expect_err("a checked write under a key too long");
    assert_eq!(said.to_string(), KEY_TOO_LONG);
    assert_eq!(store, before);

    // A condition that fails is still "false", and is no refusal.
    let unmet = Write {
        check: true,
        expect: Some(vec![9]),
        ..write(most, Some(vec![5]))
    };
    assert_eq!(store.apply(&[unmet]).unwrap(), false);
    assert_eq!(store, before);
}

/// THE FAULT THIS CATCHES: a get, a put, an erase or a scan that sends a
/// key of any length to the host (which then holds it, or refuses it in
/// words of its own), or a group of writes sent with one such key in it.
#[test]
fn a_longer_key_fails_before_anything_is_sent() {
    let (name, most) = longest_name();
    let long = format!("{name}n");
    assert_eq!(most.len(), MAX_KEY);
    assert_eq!(psio::to_key(&long).len(), MAX_KEY + 1);
    let text = |name: &str| psio::to_pssz(&(name.to_string(),));

    // AT THE MOST the host is asked, with the key whole.
    start();
    let asked = ask(1, "named", text(&name));
    assert_eq!(
        (asked.to.as_str(), asked.method.as_str()),
        (HOST, "table_get")
    );
    let args: broker::api::args::table_get = psio::from_pssz(&asked.body).unwrap();
    assert_eq!(args.key, most);
    assert_eq!(key_out_of_bounds(&args.key), None);
    let asked = ask(2, "name", text(&name));
    assert_eq!(asked.method, "table_apply");
    let args: broker::api::args::table_apply = psio::from_pssz(&asked.body).unwrap();
    assert_eq!(args.writes[0].key, most);
    let asked = ask(3, "unname", text(&name));
    assert_eq!(asked.method, "table_apply");
    let asked = ask(4, "named_after", text(&name));
    assert_eq!(asked.method, "table_scan");
    let args: broker::api::args::table_scan = psio::from_pssz(&asked.body).unwrap();
    assert_eq!(args.page.after, Some(most.clone()));
    let asked = ask(5, "named_before", text(&name));
    assert_eq!(asked.method, "table_scan");
    let args: broker::api::args::table_scan = psio::from_pssz(&asked.body).unwrap();
    assert_eq!(args.page.before, Some(most.clone()));

    // ONE BYTE MORE: the one message is the refusal to the caller.
    start();
    let over = psio::to_key(&long);
    let calls = [
        ("named", text(&long)),
        ("name", text(&long)),
        ("unname", text(&long)),
        ("named_after", text(&long)),
        ("named_before", text(&long)),
        // A group with one such key in it, whichever it is: none is sent.
        ("name_both", psio::to_pssz(&(long.clone(), "a".to_string()))),
        ("name_both", psio::to_pssz(&("a".to_string(), long.clone()))),
        // By text cursors too: the hex of a key that is too long.
        ("kept", psio::to_pssz(&(Page::after(1, cursor_of(&over)),))),
        ("kept", psio::to_pssz(&(Page::before(1, cursor_of(&over)),))),
        // A table in the module's own memory is held to the same rule.
        ("hold", text(&long)),
        ("held_after", text(&long)),
    ];
    for (at, (method, body)) in calls.into_iter().enumerate() {
        let said = refused(ask(10 + at as u64, method, body));
        assert_eq!(said, KEY_TOO_LONG, "{method}");
    }
    // Nothing was kept in memory by the refused put: the next row put is
    // the table's only one. (A put that is taken also tells the host that
    // the module's state changed: the answer is found among the two.)
    host::request(__dispatcher, "test/view", 30, "hold", text("a"));
    let sent = host::sent();
    let reply = sent
        .iter()
        .find(|message| message.to == "test/view")
        .expect("the answer to the put");
    assert_eq!(psio::from_pssz::<u32>(&reply.body).unwrap(), 1);

    // A scan that a plugin's own CALLER hands it never reaches the table
    // with a longer key: the type refuses it where it is unpacked.
    let handed = psio::to_pssz(&(ScanPage {
        after: Some(over),
        ..ScanPage::first(1)
    },));
    let said = refused(ask(31, "kept_by_keys", handed));
    assert!(said.ends_with("pssz: BoundedList overflow"), "{said}");
}

const NAME_TOO_LONG: &str = "a table's name is at most 64 bytes";
const VALUE_TOO_LONG: &str = "a table row's value is at most 8 MiB";
const TOO_MANY_WRITES: &str = "one group of table writes holds at most 1024 writes";
const CALL_TOO_LONG: &str = "the packed arguments of one table call are at most 32 MiB";

/// A write of one small row under `key` in the table `table`.
fn write_in(table: &str, key: Vec<u8>) -> Write {
    Write {
        table: table.to_string(),
        key,
        value: Some(vec![1]),
        check: false,
        expect: None,
    }
}

/// The one message a call left is the plugin's question to the host, by
/// this method: so the library sent it.
fn asked_the_host(sent: Envelope, method: &str) -> Envelope {
    assert_eq!(
        (sent.to.as_str(), sent.method.as_str()),
        (HOST, method),
        "{sent:?}"
    );
    sent
}

/// THE FAULT THIS CATCHES: a table's name of any length handed to a host
/// (a get, a scan or a write names its table, and no type holds a name),
/// or looked up or written by a store.
#[test]
fn a_tables_name_is_at_most_64_bytes() {
    let (most, over) = ("m".repeat(MAX_TABLE_NAME), "n".repeat(MAX_TABLE_NAME + 1));
    assert_eq!(name_out_of_bounds(""), None);
    assert_eq!(name_out_of_bounds(&most), None);
    let said = name_out_of_bounds(&over).expect("one byte too many");
    assert_eq!(said, NAME_TOO_LONG);
    // The words say the constant's figure.
    assert!(said.contains(&format!("at most {MAX_TABLE_NAME} bytes")));
    // The tables of this file that the calls below go to.
    assert_eq!(<MostNamed as Row>::NAME, most);
    assert_eq!(<OverNamed as Row>::NAME, over);
    assert_eq!(<OverHeld as Row>::NAME.len(), MAX_TABLE_NAME + 1);

    // A STORE: a row is written, read and paged under a name of the most
    // bytes, and none of the three is done under one byte more.
    let mut store = Store::default();
    assert!(store.apply(&[write_in(&most, vec![1])]).unwrap());
    assert_eq!(store.get(&most, &[1]).unwrap(), Some(vec![1]));
    assert_eq!(
        store.scan(&most, &ScanPage::first(1)).unwrap().edges.len(),
        1
    );
    let before = store.clone();
    let said = store.get(&over, &[1]).expect_err("a get");
    assert_eq!(said.to_string(), NAME_TOO_LONG);
    let said = store.scan(&over, &ScanPage::first(1)).expect_err("a scan");
    assert_eq!(said.to_string(), NAME_TOO_LONG);
    let group = [write_in(&most, vec![2]), write_in(&over, vec![1])];
    assert_eq!(writes_out_of_bounds(&group), Some(NAME_TOO_LONG));
    let said = store.apply(&group).expect_err("a group of writes");
    assert_eq!(said.to_string(), NAME_TOO_LONG);
    assert_eq!(store, before, "nothing of the group was written");

    // A TABLE: under the most bytes the host is asked, by that name.
    start();
    let no_arguments = psio::to_pssz(&api::args::most_named {});
    let asked = asked_the_host(ask(1, "most_named", no_arguments), "table_get");
    let args: broker::api::args::table_get = psio::from_pssz(&asked.body).unwrap();
    assert_eq!(args.table, most);
    // One byte more: the one message is the refusal to the caller, for
    // each call of a table, kept by the host or in the module's memory.
    start();
    let mut number = 10;
    for method in ["over_named", "over_held"] {
        for call in [GET, PUT, ERASE, SCAN] {
            number += 1;
            let said = refused(ask(number, method, psio::to_pssz(&(call,))));
            assert_eq!(said, NAME_TOO_LONG, "{method} {call}");
        }
    }
}

/// THE FAULT THIS CATCHES: a write's members in another order, or a bound
/// on its members that made its places narrower than 4 bytes: a host and
/// a module built apart would read each other's writes wrongly. (The
/// table's name has no bound on the type, so the places stay 4 wide
/// whatever the key's and the values' bounds are.)
#[test]
fn a_write_packs_as_these_bytes() {
    let put = Write {
        table: "Kept".to_string(),
        key: key(7),
        value: Some(vec![1, 2]),
        check: true,
        expect: None,
    };
    assert_eq!(hex(&psio::to_pssz(&put)), hex(&bytes(WRITE_PUT)));
    assert_eq!(psio::from_pssz::<Write>(&bytes(WRITE_PUT)).unwrap(), put);
    let put_if = Write {
        expect: Some(vec![9]),
        ..put.clone()
    };
    assert_eq!(hex(&psio::to_pssz(&put_if)), hex(&bytes(WRITE_PUT_IF)));
    assert_eq!(
        psio::from_pssz::<Write>(&bytes(WRITE_PUT_IF)).unwrap(),
        put_if
    );
    // An erasure that expects nothing ends with its `check`: the value is
    // there as "none", the expected value is left out.
    let erase = Write {
        value: None,
        check: false,
        ..put.clone()
    };
    assert_eq!(hex(&psio::to_pssz(&erase)), hex(&bytes(WRITE_ERASE)));
    assert_eq!(
        psio::from_pssz::<Write>(&bytes(WRITE_ERASE)).unwrap(),
        erase
    );
    // The body of `table_apply` is the list of them, each whole.
    let body = psio::to_pssz(&broker::api::args::table_apply {
        writes: vec![put, put_if],
    });
    assert!(body.ends_with(&[bytes(WRITE_PUT), bytes(WRITE_PUT_IF)].concat()));
}

/// 13 bytes of fixed part: where the name, the key and the value begin,
/// and `check`. Then the name, the key, and the value behind the byte that
/// says it is there. (`expect` is none and last: left out.)
const WRITE_PUT: &str = "0d000000 0d000000 11000000 15000000 01 4b657074 00000007 01 0102";
/// 17 bytes of fixed part: the same, and where the expected value begins.
const WRITE_PUT_IF: &str =
    "11000000 11000000 15000000 19000000 01 1c000000 4b657074 00000007 01 0102 01 09";
/// The value is none: the byte that says so, and nothing after it.
const WRITE_ERASE: &str = "0d000000 0d000000 11000000 15000000 00 4b657074 00000007 00";

/// THE FAULT THIS CATCHES: a row of any length handed to a host in a
/// write (as the row, or as the row a conditional write expects), or
/// written by a store; or the bound put at another figure on the type
/// than the constant.
#[test]
fn a_rows_value_is_at_most_eight_mebibytes() {
    assert_eq!(MAX_VALUE, 8 << 20);
    assert_eq!(
        MAX_VALUE,
        pcp::live::MAX_ITEM_BYTES,
        "the crate's one 8 MiB"
    );
    let (most, over) = (vec![0x5au8; MAX_VALUE], vec![0x5au8; MAX_VALUE + 1]);
    assert_eq!(value_out_of_bounds(&[]), None);
    assert_eq!(value_out_of_bounds(&most), None);
    let said = value_out_of_bounds(&over).expect("one byte too many");
    assert_eq!(said, VALUE_TOO_LONG);
    // The words say the constant's figure, in mebibytes.
    assert!(said.contains(&format!("at most {} MiB", MAX_VALUE >> 20)));

    // ON THE TYPE: a write with a value, or an expected value, of the
    // most bytes is read back; one byte more is packed by the plain write,
    // refused by the reader and refused by the write that looks.
    let valued = |value: &[u8]| Write {
        value: Some(value.to_vec()),
        ..write_in("t", vec![1])
    };
    let expecting = |expect: &[u8]| Write {
        check: true,
        expect: Some(expect.to_vec()),
        ..write_in("t", vec![1])
    };
    for (what, within, beyond) in [
        ("a value", valued(&most), valued(&over)),
        ("an expected value", expecting(&most), expecting(&over)),
    ] {
        assert_eq!(within.out_of_bounds(), None, "{what}");
        let packed = psio::try_to_pssz(&within).expect(what);
        assert!(
            psio::from_pssz::<Write>(&packed).unwrap() == within,
            "{what}"
        );
        assert_eq!(beyond.out_of_bounds(), Some(VALUE_TOO_LONG), "{what}");
        let why = psio::from_pssz::<Write>(&psio::to_pssz(&beyond))
            .expect_err(what)
            .to_string();
        assert_eq!(why, "pssz: BoundedList overflow", "{what}");
        assert!(psio::try_to_pssz(&beyond).is_err(), "{what}");
    }

    // A STORE writes a row of the most bytes, and refuses a group with a
    // longer row or a longer expected row in it, whole.
    let mut store = Store::default();
    assert!(store.apply(&[valued(&most)]).unwrap());
    assert_eq!(
        store.get("t", &[1]).unwrap().map(|row| row.len()),
        Some(MAX_VALUE)
    );
    for beyond in [valued(&over), expecting(&over)] {
        let group = [write_in("t", vec![2]), beyond];
        let said = store.apply(&group).expect_err("a row too long");
        assert_eq!(said.to_string(), VALUE_TOO_LONG);
        assert_eq!(store.len("t"), 1, "nothing of the group was written");
    }
    drop((store, most, over));

    // A TABLE: a row that packs to exactly the most bytes goes to the
    // host; one byte more fails before anything is sent.
    let around = psio::to_pssz(&Big::default()).len();
    let data = |packed: usize| psio::to_pssz(&((packed - around) as u32,));
    start();
    let asked = asked_the_host(ask(1, "keep_big", data(MAX_VALUE)), "table_apply");
    let args: broker::api::args::table_apply = psio::from_pssz(&asked.body).unwrap();
    assert_eq!(args.writes[0].value.as_ref().map(Vec::len), Some(MAX_VALUE));
    start();
    let said = refused(ask(2, "keep_big", data(MAX_VALUE + 1)));
    assert_eq!(said, VALUE_TOO_LONG);
    // The row a conditional write expects is a row too.
    let asked = asked_the_host(ask(3, "expect_big", data(MAX_VALUE)), "table_apply");
    let args: broker::api::args::table_apply = psio::from_pssz(&asked.body).unwrap();
    assert_eq!(
        args.writes[0].expect.as_ref().map(Vec::len),
        Some(MAX_VALUE)
    );
    start();
    let said = refused(ask(4, "expect_big", data(MAX_VALUE + 1)));
    assert_eq!(said, VALUE_TOO_LONG);
    // A table in the module's own memory is held to the same rule: the
    // longer row is refused and not kept, the row of the most bytes is.
    let said = refused(ask(5, "hold_big", data(MAX_VALUE + 1)));
    assert_eq!(said, VALUE_TOO_LONG);
    host::request(__dispatcher, "test/view", 6, "hold_big", data(MAX_VALUE));
    let sent = host::sent();
    let reply = sent
        .iter()
        .find(|message| message.to == "test/view")
        .expect("the answer to the put");
    assert_eq!(reply.method, OK);
    assert_eq!(psio::from_pssz::<u32>(&reply.body).unwrap(), 1);
}

/// THE FAULT THIS CATCHES: a group of any number of writes handed to a
/// host in one `table_apply`, or applied by a store (what a host answers
/// the call from). And the count taken for a rule of the module's own
/// memory too: a plugin writes its whole picture of the chain to its
/// transient tables in one group, which no host is handed.
#[test]
fn a_group_is_at_most_1024_writes() {
    let group = |count: usize| -> Vec<Write> {
        (0..count as u32).map(|id| write_in("t", key(id))).collect()
    };
    assert_eq!(writes_out_of_bounds(&[]), None);
    assert_eq!(writes_out_of_bounds(&group(MAX_WRITES)), None);
    let said = writes_out_of_bounds(&group(MAX_WRITES + 1)).expect("one too many");
    assert_eq!(said, TOO_MANY_WRITES);
    // The words say the constant's figure.
    assert!(said.contains(&format!("at most {MAX_WRITES} writes")));

    // A STORE applies a group of the most writes, and none of a group
    // that is one longer.
    let mut store = Store::default();
    let said = store
        .apply(&group(MAX_WRITES + 1))
        .expect_err("one too many");
    assert_eq!(said.to_string(), TOO_MANY_WRITES);
    assert_eq!(store.len("t"), 0, "nothing of the group was written");
    assert!(store.apply(&group(MAX_WRITES)).unwrap());
    assert_eq!(store.len("t"), MAX_WRITES);

    // A TABLE KEPT BY THE HOST: a batch of the most writes is one
    // `table_apply`; one write more fails before anything is sent.
    let count = |count: usize| psio::to_pssz(&(count as u32,));
    start();
    let asked = asked_the_host(ask(1, "keep_many", count(MAX_WRITES)), "table_apply");
    let args: broker::api::args::table_apply = psio::from_pssz(&asked.body).unwrap();
    assert_eq!(args.writes.len(), MAX_WRITES);
    start();
    let said = refused(ask(2, "keep_many", count(MAX_WRITES + 1)));
    assert_eq!(said, TOO_MANY_WRITES);

    // A TABLE IN THE MODULE'S OWN MEMORY IS NOT COUNTED: the same batch
    // of one write more is applied, every row of it.
    host::request(
        __dispatcher,
        "test/view",
        3,
        "hold_many",
        count(MAX_WRITES + 1),
    );
    let sent = host::sent();
    let reply = sent
        .iter()
        .find(|message| message.to == "test/view")
        .expect("the answer to the batch");
    assert_eq!(reply.method, OK);
    assert_eq!(
        psio::from_pssz::<u32>(&reply.body).unwrap() as usize,
        MAX_WRITES + 1
    );
}

/// THE FAULT THIS CATCHES: a group in which every write is within its own
/// most, and the count within its, and which is gigabytes all the same
/// (1024 writes of 8 MiB each): sent whole by a module, or written whole
/// by a store. And a count of the group that is not what it packs to.
#[test]
fn one_table_call_is_at_most_32_mebibytes_packed() {
    assert_eq!(MAX_TABLE_CALL, 32 << 20);
    assert_eq!(MAX_TABLE_CALL, 33_554_432);
    // What a host calls on the length of the body that came.
    assert_eq!(table_call_too_long(0), None);
    assert_eq!(table_call_too_long(MAX_TABLE_CALL), None);
    let said = table_call_too_long(MAX_TABLE_CALL + 1).expect("one byte too many");
    assert_eq!(said, CALL_TOO_LONG);
    assert_eq!(table_call_too_long(usize::MAX), Some(CALL_TOO_LONG));
    // The words say the constant's figure, in mebibytes.
    assert!(said.contains(&format!("at most {} MiB", MAX_TABLE_CALL >> 20)));

    // FOUR ROWS, each within a row's most, that pack to EXACTLY one
    // call's most as the arguments of `table_apply`: three rows of the
    // most bytes a row is, and a fourth as long as the call has left.
    // (What the call is beyond its rows' data is found from the same
    // group with no data in it.)
    let group = |lengths: &[usize]| -> Vec<Write> {
        lengths
            .iter()
            .enumerate()
            .map(|(id, length)| {
                Table::<Big>::new().write(&Big {
                    id: id as u32,
                    data: vec![0x5a; *length],
                })
            })
            .collect()
    };
    let around_all = psio::to_pssz(&broker::api::args::table_apply {
        writes: group(&[0; 4]),
    })
    .len();
    let full = MAX_VALUE - psio::to_pssz(&Big::default()).len();
    let last = MAX_TABLE_CALL - around_all - 3 * full;
    let (most, over) = ([full, full, full, last], [full, full, full, last + 1]);
    for write in group(&over) {
        assert_eq!(write.out_of_bounds(), None, "each row is within its own");
    }
    assert_eq!(writes_out_of_bounds(&group(&most)), None);
    assert_eq!(writes_out_of_bounds(&group(&over)), Some(CALL_TOO_LONG));

    // A STORE writes the group of exactly the most, and none of the
    // group that is one byte more.
    let mut store = Store::default();
    let said = store.apply(&group(&over)).expect_err("one byte too many");
    assert_eq!(said.to_string(), CALL_TOO_LONG);
    assert_eq!(store.len("Big"), 0, "nothing of the group was written");
    assert!(store.apply(&group(&most)).unwrap());
    assert_eq!(store.len("Big"), 4);
    drop(store);

    // A TABLE KEPT BY THE HOST: the group of exactly the most is one
    // `table_apply`, whose body IS that many bytes (so the library's
    // count is what the group packs to, and a host that looks at the
    // length that came takes it); one byte more fails before anything is
    // sent.
    let lengths = |lengths: &[usize]| {
        let lengths: Vec<u32> = lengths.iter().map(|length| *length as u32).collect();
        psio::to_pssz(&(lengths,))
    };
    start();
    let asked = asked_the_host(ask(1, "keep_group", lengths(&most)), "table_apply");
    assert_eq!(asked.body.len(), MAX_TABLE_CALL);
    assert_eq!(table_call_too_long(asked.body.len()), None);
    drop(asked);
    start();
    let said = refused(ask(2, "keep_group", lengths(&over)));
    assert_eq!(said, CALL_TOO_LONG);

    // A TABLE IN THE MODULE'S OWN MEMORY IS NO CALL: five rows of the
    // most bytes each (a quarter more than a call's most) are applied.
    host::request(
        __dispatcher,
        "test/view",
        3,
        "hold_group",
        lengths(&[full; 5]),
    );
    let sent = host::sent();
    let reply = sent
        .iter()
        .find(|message| message.to == "test/view")
        .expect("the answer to the batch");
    assert_eq!(reply.method, OK);
    assert_eq!(psio::from_pssz::<u32>(&reply.body).unwrap(), 5);
}

/// THE FAULT THIS CATCHES: a page of 100 rows of 8 MiB each handed back
/// whole, every row within its own most; a page that ends early and does
/// not say that rows lie beyond it, or says it of the wrong side; a page
/// that comes back EMPTY because its first row alone is over the most (a
/// reader would stand still); going backward, the rows cut from the wrong
/// end.
///
/// The rule is run here with rows of 3 bytes and small mosts
/// (`Store::scan_within`); the constant's own figure is run once, with
/// rows of megabytes, by the cases of the file (the test of the vectors).
#[test]
fn a_page_ends_before_the_row_that_would_pass_its_most_and_says_rows_lie_beyond() {
    assert_eq!(MAX_PAGE_BYTES, 32 << 20);
    assert_eq!(MAX_PAGE_BYTES, 33_554_432);

    // Four rows of 3 bytes each, under the keys a, b, c and d.
    let mut store = Store::default();
    let rows: Vec<Write> = [b"a", b"b", b"c", b"d"]
        .iter()
        .map(|key| Write {
            value: Some(vec![7; 3]),
            ..write_in("t", key.to_vec())
        })
        .collect();
    assert!(store.apply(&rows).unwrap());
    // A page read with a most: the keys of its rows run together, whether
    // rows lie after it, whether rows lie before it. Its two ends are
    // always those of the rows it holds.
    let read = |store: &Store, page: &ScanPage, most: usize| {
        let got = store.scan_within("t", page, most).unwrap();
        let keys = keys(&got);
        assert_eq!(got.page_info.start_cursor, keys.first().cloned());
        assert_eq!(got.page_info.end_cursor, keys.last().cloned());
        let info = &got.page_info;
        (
            String::from_utf8(keys.concat()).unwrap(),
            info.has_next_page,
            info.has_previous_page,
        )
    };
    let said = |keys: &str, next: bool, previous: bool| (keys.to_string(), next, previous);
    let after = |key: &[u8]| ScanPage {
        after: Some(key.to_vec()),
        ..ScanPage::first(10)
    };
    let before = |key: &[u8]| ScanPage {
        before: Some(key.to_vec()),
        ..ScanPage::last(10)
    };
    let (first, last) = (ScanPage::first(10), ScanPage::last(10));

    // FORWARD. Two rows are 6 bytes: within a most of 6, and the third
    // would pass it. The page ends there and says rows lie after it; the
    // page asked from its end has the rest.
    assert_eq!(read(&store, &first, 6), said("ab", true, false));
    assert_eq!(read(&store, &after(b"b"), 6), said("cd", false, true));
    // One byte less: the second row would pass it.
    assert_eq!(read(&store, &first, 5), said("a", true, false));
    // Exactly all four, and one byte less than all four.
    assert_eq!(read(&store, &first, 12), said("abcd", false, false));
    assert_eq!(read(&store, &first, 11), said("abc", true, false));
    // BACKWARD: the rows are kept from the END of the list, and what the
    // page says is that rows lie BEFORE it.
    assert_eq!(read(&store, &last, 6), said("cd", false, true));
    assert_eq!(read(&store, &before(b"c"), 6), said("ab", true, false));
    assert_eq!(read(&store, &last, 5), said("d", false, true));
    assert_eq!(read(&store, &last, 11), said("bcd", false, true));
    // Between two bounds: rows lie on both sides, one side by the bound
    // and the other by the most.
    let between = |page: ScanPage| ScanPage {
        after: Some(b"a".to_vec()),
        before: Some(b"d".to_vec()),
        ..page
    };
    assert_eq!(
        read(&store, &between(first.clone()), 3),
        said("b", true, true)
    );
    assert_eq!(
        read(&store, &between(last.clone()), 3),
        said("c", true, true)
    );
    // The size asked for still ends a page, as it did.
    assert_eq!(
        read(&store, &ScanPage::first(1), 100),
        said("a", true, false)
    );

    // AT LEAST ONE ROW, whatever the most: a most of nothing hands the
    // rows out one at a time, each once, in both directions.
    let mut seen = String::new();
    let mut page = first.clone();
    loop {
        let (keys, next, _) = read(&store, &page, 0);
        assert_eq!(keys.len(), 1, "one row a page");
        seen += &keys;
        if !next {
            break;
        }
        page = after(keys.as_bytes());
    }
    assert_eq!(seen, "abcd");
    let mut seen = String::new();
    let mut page = last.clone();
    loop {
        let (keys, _, previous) = read(&store, &page, 0);
        assert_eq!(keys.len(), 1, "one row a page");
        seen += &keys;
        if !previous {
            break;
        }
        page = before(keys.as_bytes());
    }
    assert_eq!(seen, "dcba");
    // A row that is alone over the most is handed out, alone.
    let long = Write {
        value: Some(vec![7; 10]),
        ..write_in("t", b"e".to_vec())
    };
    assert!(store.apply(&[long]).unwrap());
    assert_eq!(read(&store, &after(b"d"), 4), said("e", false, true));
    assert_eq!(read(&store, &last, 4), said("e", false, true));

    // The public scan is the one of the constant, and no figure given is
    // more than the constant.
    for page in [&first, &last] {
        let whole = store.scan("t", page).unwrap();
        assert_eq!(whole.edges.len(), 5);
        assert_eq!(store.scan_within("t", page, MAX_PAGE_BYTES).unwrap(), whole);
        assert_eq!(store.scan_within("t", page, usize::MAX).unwrap(), whole);
    }

    // A MODULE TAKES A PAGE THAT ENDED EARLY AS IT IS: fewer rows than it
    // asked for, with the word that more lie beyond, go on to its caller,
    // by keys and by text.
    let mut kept = Store::default();
    let rows: Vec<Write> = (1..=3u32)
        .map(|id| Write {
            value: Some(psio::to_pssz(&Kept { id, count: 1 })),
            ..write_in("Kept", key(id))
        })
        .collect();
    assert!(kept.apply(&rows).unwrap());
    let row_bytes = psio::to_pssz(&Kept::default()).len();
    let short = kept
        .scan_within("Kept", &ScanPage::first(3), 2 * row_bytes)
        .unwrap();
    assert_eq!(short.edges.len(), 2);
    assert!(short.page_info.has_next_page);
    start();
    let asked = ask(1, "kept_by_keys", psio::to_pssz(&(ScanPage::first(3),)));
    host::reply(__dispatcher, asked.request, OK, psio::to_pssz(&short));
    let answer = one(host::sent());
    assert_eq!(answer.method, OK);
    assert_eq!(
        psio::from_pssz::<ScanConnection>(&answer.body).unwrap(),
        short
    );
    let asked = ask(2, "kept", psio::to_pssz(&(Page::first(3),)));
    host::reply(__dispatcher, asked.request, OK, psio::to_pssz(&short));
    let answer = one(host::sent());
    assert_eq!(answer.method, OK);
    let by_text: Connection<Kept> = psio::from_pssz(&answer.body).unwrap();
    assert_eq!(by_text.edges.len(), 2);
    assert!(by_text.page_info.has_next_page);
    assert_eq!(by_text.page_info.end_cursor, cursor_of(&key(2)));
}

// ---------------------------------------------------------------------
// The file every side reads

fn quoted(text: &str) -> String {
    format!("\"{text}\"")
}

fn number_or_null(number: Option<u32>) -> String {
    number.map_or("null".to_string(), |n| quoted(&n.to_string()))
}

fn bytes_or_null(bytes: &Option<Vec<u8>>) -> String {
    bytes
        .as_ref()
        .map_or("null".to_string(), |b| quoted(&hex(b)))
}

/// The scans the file holds, each with what a store says of it (`None`:
/// it is answered; else the fixed words it is refused in).
fn pages() -> Vec<(&'static str, ScanPage, Option<&'static str>)> {
    let after = |n: u32, key: Vec<u8>| ScanPage {
        after: Some(key),
        ..ScanPage::first(n)
    };
    let before = |n: u32, key: Vec<u8>| ScanPage {
        before: Some(key),
        ..ScanPage::last(n)
    };
    vec![
        ("first-two-no-bound", ScanPage::first(2), None),
        ("first-two-after-a-key", after(2, vec![0, 0, 0, 7]), None),
        ("last-three-before-a-key", before(3, vec![0xff]), None),
        ("first-two-after-the-empty-key", after(2, Vec::new()), None),
        ("last-two-before-the-empty-key", before(2, Vec::new()), None),
        (
            "between-two-keys",
            ScanPage {
                before: Some(b"c".to_vec()),
                ..after(MAX_PAGE, b"a".to_vec())
            },
            None,
        ),
        ("first-none", ScanPage::first(0), None),
        (
            "more-than-a-page-holds",
            ScanPage::last(1000),
            None, // answered: at most 100 rows
        ),
        (
            "after-a-key-of-the-most-bytes",
            after(1, vec![0x6b; MAX_KEY]),
            None,
        ),
        (
            "no-size",
            ScanPage::default(),
            Some("a page needs a size: `first` or `last`"),
        ),
        (
            "both-sizes",
            ScanPage {
                last: Some(1),
                ..ScanPage::first(1)
            },
            Some("a page is `first` (+ `after`) or `last` (+ `before`), not both"),
        ),
        (
            "after-a-key-one-byte-too-long",
            after(1, vec![0x6b; MAX_KEY + 1]),
            Some(KEY_TOO_LONG),
        ),
        (
            "before-a-key-one-byte-too-long",
            before(1, vec![0x6b; MAX_KEY + 1]),
            Some(KEY_TOO_LONG),
        ),
    ]
}

/// The answers the file holds.
fn connections() -> Vec<(&'static str, ScanConnection)> {
    let both_sides = ScanConnection {
        edges: vec![ScanEdge {
            node: psio::to_pssz(&Kept { id: 8, count: 80 }),
            cursor: key(8),
        }],
        page_info: ScanPageInfo {
            has_next_page: true,
            has_previous_page: true,
            start_cursor: Some(key(8)),
            end_cursor: Some(key(8)),
        },
        block: 0,
    };
    vec![
        ("two-rows", two_rows()),
        ("no-rows", ScanConnection::default()),
        (
            "no-rows-and-rows-after",
            ScanConnection {
                page_info: ScanPageInfo {
                    has_next_page: true,
                    ..ScanPageInfo::default()
                },
                ..ScanConnection::default()
            },
        ),
        ("the-empty-keys-row", the_least_row()),
        ("one-row-with-rows-on-both-sides", both_sides),
    ]
}

/// The table the file's cut pages are read from: each row's key, and the
/// LENGTH of its value in bytes. Six rows, a byte over a page's most
/// together: three of a row's most bytes, one a byte short of it, and two
/// of one byte.
fn cut_rows() -> Vec<(Vec<u8>, usize)> {
    vec![
        (vec![0], MAX_VALUE),
        (vec![1], MAX_VALUE),
        (vec![2], MAX_VALUE),
        (vec![3], MAX_VALUE - 1),
        (vec![4], 1),
        (vec![5], 1),
    ]
}

/// The pages of that table the file holds: the scan, the keys of the rows
/// it is answered with (the first and the last of them), whether rows lie
/// after, whether rows lie before.
fn cut_pages() -> Vec<(&'static str, ScanPage, (u8, u8), bool, bool)> {
    vec![
        // The first five rows are exactly the most; the sixth would pass it.
        (
            "forward-ends-before-the-row-that-would-pass-the-most",
            ScanPage::first(100),
            (0, 4),
            true,
            false,
        ),
        // The last five rows are a byte short of the most; the first
        // would pass it.
        (
            "backward-ends-before-the-row-that-would-pass-the-most",
            ScanPage::last(100),
            (1, 5),
            false,
            true,
        ),
        (
            "forward-on-from-the-end-of-the-page-that-ended-early",
            ScanPage {
                after: Some(vec![4]),
                ..ScanPage::first(100)
            },
            (5, 5),
            false,
            true,
        ),
        (
            "backward-on-from-the-start-of-the-page-that-ended-early",
            ScanPage {
                before: Some(vec![1]),
                ..ScanPage::last(100)
            },
            (0, 0),
            true,
            false,
        ),
    ]
}

const ABOUT: &str = "The packed forms of a table read a page at a time by keys (psibase_client_plugin::page::ScanPage, ScanConnection; the host call table_scan). Every number is decimal digits in a string; every byte string is lower-case hex, and the empty string is the EMPTY byte string, which is a key like any other; null is none. bounds: the most bytes of a key (a bound of a scan, the key of a row, an end of a page, the key of a get or of a write), the most rows of a page, whatever size is asked, the most bytes of a table's name (in a get, a scan and each write), the most bytes of a row's value (in a write, and of the value a conditional write expects), the most writes of one table_apply, and the most bytes the packed arguments of one table call are (maxCall: of table_get, table_scan and table_apply alike; a host holds a call to it by the length of the body that came, before it unpacks any of it), and the most bytes the rows of one page are, their values together (maxPageBytes: a page is not refused for it, it ENDS before the row that would pass it, holds at least one row where the scan selects one, and says that rows lie beyond). refusals: the fixed words in which a host refuses a key, a table's name, a value, a group of writes or a call that is over its most. pages: one ScanPage each (first, after, last, before; both bounds are left out of what is answered), as it packs alone (packed), and refused: null where a store answers it, else the fixed words it is refused in. A reader that unpacks by the types is refused a key that is too long before any words of this file: at the unpack. call: the whole body of table_scan for the table named, with the page named. connections: one ScanConnection each (the rows as bytes with their keys, whether rows lie after and before, the keys of the two ends, which are null where the page has no rows, and the block), as it packs (packed). cutPages: a table given by rows, each a key and the LENGTH of its value in bytes (any bytes of that length), and pages of it that maxPageBytes ends early or that page on from one that ended early: handed is the keys of the rows the page holds, in order, with whether rows lie after and before and the keys of its two ends. A page of fewer rows than were asked for is not the end of the table: hasNextPage and hasPreviousPage say that, and nothing else does. PLACE WIDTHS: how long a record's fixed part is, and where each of its members begins, is said in 2 bytes in a ScanPage and in the pageInfo of a connection, and in 4 bytes in every other record of this file (the call's arguments, a connection, a row with its key). That follows from maxKey: a record whose every member is bounded has a greatest size, and its places are 1 byte wide where that is at most 255 bytes, 2 where it is at most 65535, and 4 beyond that or where a member has no bound; with keys of at most 1024 bytes those two records are over 255 bytes and under 65535. A maxKey that takes one of them past such a step changes the widths, and with them every packed form here that holds one. WRITTEN BY rust/psibase_client_plugin/tests/table_scan.rs (UPDATE_VECTORS=1), which holds this file to its own cases; for the hosts' tests to read.";

/// The whole file, as this crate's cases make it.
fn file() -> String {
    let mut out = String::from("{\n");
    out += &format!(" \"about\": {},\n", quoted(ABOUT));
    out += &format!(
        " \"bounds\": {{\"maxKey\": {}, \"maxPage\": {}, \"maxTableName\": {}, \"maxValue\": {}, \"maxWrites\": {}, \"maxCall\": {}, \"maxPageBytes\": {}}},\n",
        quoted(&MAX_KEY.to_string()),
        quoted(&MAX_PAGE.to_string()),
        quoted(&MAX_TABLE_NAME.to_string()),
        quoted(&MAX_VALUE.to_string()),
        quoted(&MAX_WRITES.to_string()),
        quoted(&MAX_TABLE_CALL.to_string()),
        quoted(&MAX_PAGE_BYTES.to_string())
    );
    out += &format!(
        " \"refusals\": {{\"key\": {}, \"tableName\": {}, \"value\": {}, \"writes\": {}, \"call\": {}}},\n",
        quoted(KEY_TOO_LONG),
        quoted(NAME_TOO_LONG),
        quoted(VALUE_TOO_LONG),
        quoted(TOO_MANY_WRITES),
        quoted(CALL_TOO_LONG)
    );
    out += " \"pages\": [\n";
    let rows: Vec<String> = pages()
        .iter()
        .map(|(name, page, refused)| {
            format!(
                "  {{\"name\": {}, \"first\": {}, \"after\": {}, \"last\": {}, \"before\": {}, \"packed\": {}, \"refused\": {}}}",
                quoted(name),
                number_or_null(page.first),
                bytes_or_null(&page.after),
                number_or_null(page.last),
                bytes_or_null(&page.before),
                quoted(&hex(&psio::to_pssz(page))),
                refused.map_or("null".to_string(), quoted)
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ],\n";
    let all = pages();
    let (name, page, _) = &all[1];
    out += &format!(
        " \"call\": {{\"table\": \"Kept\", \"page\": {}, \"body\": {}}},\n",
        quoted(name),
        quoted(&hex(&psio::to_pssz(&broker::api::args::table_scan {
            table: "Kept".to_string(),
            page: page.clone(),
        })))
    );
    out += " \"connections\": [\n";
    let rows: Vec<String> = connections()
        .iter()
        .map(|(name, page)| {
            let edges: Vec<String> = page
                .edges
                .iter()
                .map(|edge| {
                    format!(
                        "{{\"node\": {}, \"cursor\": {}}}",
                        quoted(&hex(&edge.node)),
                        quoted(&hex(&edge.cursor))
                    )
                })
                .collect();
            format!(
                "  {{\"name\": {}, \"edges\": [{}], \"hasNextPage\": {}, \"hasPreviousPage\": {}, \"startCursor\": {}, \"endCursor\": {}, \"block\": {}, \"packed\": {}}}",
                quoted(name),
                edges.join(", "),
                page.page_info.has_next_page,
                page.page_info.has_previous_page,
                bytes_or_null(&page.page_info.start_cursor),
                bytes_or_null(&page.page_info.end_cursor),
                quoted(&page.block.to_string()),
                quoted(&hex(&psio::to_pssz(page)))
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ],\n";
    let rows: Vec<String> = cut_rows()
        .iter()
        .map(|(key, length)| {
            format!(
                "{{\"key\": {}, \"length\": {}}}",
                quoted(&hex(key)),
                quoted(&length.to_string())
            )
        })
        .collect();
    out += &format!(
        " \"cutPages\": {{\"rows\": [{}], \"pages\": [\n",
        rows.join(", ")
    );
    let rows: Vec<String> = cut_pages()
        .iter()
        .map(|(name, page, (start, end), next, previous)| {
            let handed: Vec<String> = (*start..=*end).map(|key| quoted(&hex(&[key]))).collect();
            format!(
                "  {{\"name\": {}, \"first\": {}, \"after\": {}, \"last\": {}, \"before\": {}, \"handed\": [{}], \"hasNextPage\": {}, \"hasPreviousPage\": {}, \"startCursor\": {}, \"endCursor\": {}}}",
                quoted(name),
                number_or_null(page.first),
                bytes_or_null(&page.after),
                number_or_null(page.last),
                bytes_or_null(&page.before),
                handed.join(", "),
                next,
                previous,
                quoted(&hex(&[*start])),
                quoted(&hex(&[*end]))
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ]}\n}\n";
    out
}

const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/packed-scan.json");

/// THE FILE IS WHAT THIS CRATE PACKS, AND WHAT IT REFUSES: a change to a
/// member of a scan's records, to a bound or to a refusal's words changes
/// the file's text and fails here until the file is written again on
/// purpose; every other side's test then reads the new bytes.
///
/// The cases are held to the code first: each page that is answered is
/// read back from its bytes and answered by a store, each refused one is
/// refused by a store in exactly the file's words, and the cases whose
/// bytes are written out above are those bytes.
#[test]
fn the_scan_vectors_every_side_reads_are_these_bytes() {
    let rows: [&[u8]; 3] = [b"", b"a", b"b"];
    let store = store(&rows);
    for (name, page, refused) in pages() {
        let said = store.scan("t", &page).map_err(|why| why.to_string());
        match refused {
            None => {
                assert!(said.is_ok(), "{name}: {said:?}");
                let packed = psio::try_to_pssz(&page).expect(name);
                assert_eq!(psio::from_pssz::<ScanPage>(&packed).unwrap(), page);
            }
            Some(words) => assert_eq!(said, Err(words.to_string()), "{name}"),
        }
    }
    let packed_page = |name: &str| {
        let (_, page, _) = pages()
            .into_iter()
            .find(|(n, _, _)| *n == name)
            .expect("a page of that name");
        hex(&psio::to_pssz(&page))
    };
    for (name, written_out) in [
        ("first-two-no-bound", SCAN_PAGE_FIRST),
        ("first-two-after-a-key", SCAN_PAGE_AFTER),
        ("last-three-before-a-key", SCAN_PAGE_BEFORE),
        ("first-two-after-the-empty-key", SCAN_PAGE_AFTER_LEAST),
    ] {
        assert_eq!(packed_page(name), hex(&bytes(written_out)), "{name}");
    }
    for (name, page) in connections() {
        let packed = psio::try_to_pssz(&page).expect(name);
        assert_eq!(psio::from_pssz::<ScanConnection>(&packed).unwrap(), page);
        let written_out = match name {
            "two-rows" => SCAN_CONNECTION,
            "no-rows" => SCAN_CONNECTION_NO_ROWS,
            _ => continue,
        };
        assert_eq!(hex(&packed), hex(&bytes(written_out)), "{name}");
    }

    // THE PAGES THE MOST CUTS, run with the constant's own figure: a
    // table of the file's six rows (megabytes: written in two groups,
    // each within one call's most), and each page of it answered with the
    // rows, the flags and the ends the file says.
    let rows: Vec<Write> = cut_rows()
        .into_iter()
        .map(|(key, length)| Write {
            value: Some(vec![0x5a; length]),
            ..write_in("t", key)
        })
        .collect();
    let together: usize = cut_rows().iter().map(|(_, length)| length).sum();
    assert_eq!(together, MAX_PAGE_BYTES + 1, "a byte over one page's most");
    let mut large = Store::default();
    assert!(large.apply(&rows[..3]).unwrap());
    assert!(large.apply(&rows[3..]).unwrap());
    drop(rows);
    for (name, page, (start, end), next, previous) in cut_pages() {
        let got = large.scan("t", &page).expect(name);
        let handed: Vec<Vec<u8>> = (start..=end).map(|key| vec![key]).collect();
        assert_eq!(keys(&got), handed, "{name}");
        let info = &got.page_info;
        assert_eq!(
            (info.has_next_page, info.has_previous_page),
            (next, previous),
            "{name}"
        );
        assert_eq!(info.start_cursor, Some(vec![start]), "{name}");
        assert_eq!(info.end_cursor, Some(vec![end]), "{name}");
        let bytes: usize = got.edges.iter().map(|edge| edge.node.len()).sum();
        assert!(bytes <= MAX_PAGE_BYTES, "{name}: {bytes}");
        // No figure handed to the scan is more than the constant: asked
        // with the largest there is, the page ends where it did.
        let asked_more = large.scan_within("t", &page, usize::MAX).expect(name);
        assert_eq!(keys(&asked_more), handed, "{name}");
    }
    drop(large);

    let now = file();
    assert!(now.contains(&format!("\"body\": \"{}\"", hex(&bytes(TABLE_SCAN_ARGS)))));
    data_file::held_to(PATH, &now);
}

/// The host's interface as a host that is not Rust holds it (the broker's
/// `host_schema`: every method's argument list and its result), and the
/// two records whose places are 2 bytes wide by their own names too.
fn host_schema() -> psio::pssz::schema_ir::Schema {
    let mut builder = psio::pssz::schema_ir::SchemaBuilder::new();
    builder
        .insert_interface::<broker::api::Tag>()
        .expect("the host's interface");
    builder
        .insert_argument_lists::<broker::api::Tag>()
        .expect("the host's interface");
    builder
        .insert_named::<ScanPage>("ScanPage")
        .expect("the scan");
    builder
        .insert_named::<ScanPageInfo>("ScanPageInfo")
        .expect("where a page stands");
    builder.finish()
}

/// A key or a row in the schema's JSON: hex digits in text, null for none.
fn text_or_null(bytes: &Option<Vec<u8>>, digits: fn(&[u8]) -> String) -> String {
    bytes
        .as_ref()
        .map_or("null".to_string(), |b| quoted(&digits(b)))
}

/// Hex in upper case: as psio's schema-driven JSON writes bytes.
fn upper(bytes: &[u8]) -> String {
    hex(bytes).to_uppercase()
}

/// A scan's answer as the JSON a host's page hands back.
fn connection_json(page: &ScanConnection, digits: fn(&[u8]) -> String) -> String {
    let edges: Vec<String> = page
        .edges
        .iter()
        .map(|edge| {
            format!(
                "{{\"node\":{},\"cursor\":{}}}",
                quoted(&digits(&edge.node)),
                quoted(&digits(&edge.cursor))
            )
        })
        .collect();
    format!(
        "{{\"edges\":[{}],\"pageInfo\":{{\"hasNextPage\":{},\"hasPreviousPage\":{},\"startCursor\":{},\"endCursor\":{}}},\"block\":{}}}",
        edges.join(","),
        page.page_info.has_next_page,
        page.page_info.has_previous_page,
        text_or_null(&page.page_info.start_cursor, digits),
        text_or_null(&page.page_info.end_cursor, digits),
        page.block
    )
}

/// THE FAULT THIS CATCHES: THE SECOND WRITER OF A SCAN'S RECORDS. A host
/// that is not Rust (the broker built as a wasm for a browser) does not
/// pack with the derive: it reads a host call's arguments into JSON BY THE
/// SCHEMA, and packs the answer from JSON by the schema (psio's
/// schema-driven conversion, in the JSON whose bytes are hex text). A
/// schema that said another bound than the type, or none, would write
/// places of another width than the derive's 2 bytes; one with other
/// member names would not take the JSON the page hands back.
///
/// WHAT THE PAGE SEES is held here too: no bound and no end are `null`,
/// the EMPTY key is the empty text, and a key is hex digits, which psio
/// WRITES IN UPPER CASE and reads in either.
#[test]
fn a_scans_records_packed_by_schema_are_the_bytes_the_derive_writes() {
    use psio::pssz_dynamic::json::{json_to_pssz, pssz_to_json};
    use psio::IJson;
    let schema = host_schema();
    let arguments = schema.get("host.table_scan").expect("the scan's arguments");
    let result = schema
        .interfaces
        .iter()
        .flat_map(|interface| &interface.funcs)
        .find(|func| func.name == "table_scan")
        .and_then(|func| func.result.as_ref())
        .expect("the scan's result");
    let number = |n: Option<u32>| n.map_or("null".to_string(), |n| n.to_string());

    // THE ARGUMENTS, every case of the file: read by the schema into the
    // JSON a host is handed, and packed from that JSON by the schema to
    // the derive's bytes.
    let mut refused = 0;
    for (name, page, _) in pages() {
        let derived = psio::to_pssz(&broker::api::args::table_scan {
            table: "Kept".to_string(),
            page: page.clone(),
        });
        let read = pssz_to_json::<IJson>(&schema, arguments, &derived);
        if page.out_of_bounds().is_some() {
            // The schema carries a key's most: its reader refuses too.
            let why = read.expect_err(name).to_string();
            assert!(why.contains("bound exceeded"), "{name}: {why}");
            refused += 1;
            continue;
        }
        let (json, _) = read.expect(name);
        let expected = format!(
            "{{\"table\":\"Kept\",\"page\":{{\"first\":{},\"after\":{},\"last\":{},\"before\":{}}}}}",
            number(page.first),
            text_or_null(&page.after, upper),
            number(page.last),
            text_or_null(&page.before, upper)
        );
        assert_eq!(json, expected, "{name}");
        let packed = json_to_pssz::<IJson>(&schema, arguments, json.as_bytes()).expect(name);
        assert_eq!(hex(&packed), hex(&derived), "{name}");
    }
    assert_eq!(refused, 2, "the two cases of a key one byte too long");

    // THE ANSWER, every case of the file: packed by the schema from the
    // JSON a page hands back (hex in lower case here, as a page may write
    // it) to the derive's bytes, and read by the schema as the same JSON
    // with the hex in upper case.
    for (name, page) in connections() {
        let json = connection_json(&page, hex);
        let packed = json_to_pssz::<IJson>(&schema, result, json.as_bytes()).expect(name);
        assert_eq!(hex(&packed), hex(&psio::to_pssz(&page)), "{name}");
        let (read, _) = pssz_to_json::<IJson>(&schema, result, &packed).expect(name);
        assert_eq!(read, connection_json(&page, upper), "{name}");
    }

    // THE BYTES WRITTEN OUT IN THIS FILE, each from JSON by the schema:
    // the call whole, the answer whole, and the two records of 2-byte
    // places alone.
    let by_schema = |root: &psio::pssz::schema_ir::AnyType, json: &str| {
        hex(&json_to_pssz::<IJson>(&schema, root, json.as_bytes()).expect(json))
    };
    assert_eq!(
        by_schema(
            arguments,
            r#"{"table":"Kept","page":{"first":2,"after":"00000007","last":null,"before":null}}"#
        ),
        hex(&bytes(TABLE_SCAN_ARGS))
    );
    assert_eq!(
        by_schema(result, &connection_json(&two_rows(), hex)),
        hex(&bytes(SCAN_CONNECTION))
    );
    assert_eq!(
        by_schema(result, &connection_json(&ScanConnection::default(), hex)),
        hex(&bytes(SCAN_CONNECTION_NO_ROWS))
    );
    let scan = schema.get("ScanPage").expect("the scan by its name");
    for (json, written_out) in [
        (
            r#"{"first":2,"after":"00000007","last":null,"before":null}"#,
            SCAN_PAGE_AFTER,
        ),
        (
            r#"{"first":null,"after":null,"last":3,"before":"ff"}"#,
            SCAN_PAGE_BEFORE,
        ),
        (
            r#"{"first":2,"after":null,"last":null,"before":null}"#,
            SCAN_PAGE_FIRST,
        ),
        (
            r#"{"first":2,"after":"","last":null,"before":null}"#,
            SCAN_PAGE_AFTER_LEAST,
        ),
    ] {
        assert_eq!(by_schema(scan, json), hex(&bytes(written_out)), "{json}");
    }
    let standing = schema
        .get("ScanPageInfo")
        .expect("the standing by its name");
    for (json, written_out) in [
        (
            r#"{"hasNextPage":true,"hasPreviousPage":false,"startCursor":"00000008","endCursor":"00000009"}"#,
            SCAN_PAGE_INFO,
        ),
        (
            r#"{"hasNextPage":false,"hasPreviousPage":false,"startCursor":null,"endCursor":null}"#,
            SCAN_PAGE_INFO_NO_ROWS,
        ),
        (
            r#"{"hasNextPage":true,"hasPreviousPage":false,"startCursor":"","endCursor":""}"#,
            SCAN_PAGE_INFO_LEAST,
        ),
    ] {
        assert_eq!(
            by_schema(standing, json),
            hex(&bytes(written_out)),
            "{json}"
        );
    }

    // The writer by schema holds a key's most as the reader does: an end
    // one byte over is not packed.
    let mut long = two_rows();
    long.page_info.end_cursor = Some(vec![b'k'; MAX_KEY]);
    assert!(json_to_pssz::<IJson>(&schema, result, connection_json(&long, hex).as_bytes()).is_ok());
    long.page_info.end_cursor = Some(vec![b'k'; MAX_KEY + 1]);
    let why = json_to_pssz::<IJson>(&schema, result, connection_json(&long, hex).as_bytes())
        .expect_err("an end one byte too long")
        .to_string();
    assert!(why.contains("exceeds its bound"), "{why}");
}
