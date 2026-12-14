//! `libraries/psibase/native/tests/storage/storage_contract.cpp`,
//! `identity_io_contract.cpp` and the storage part of
//! `PsitriDatabaseTests.cpp`: the cases one thread can run, with the same
//! assertions. The cases that need threads (many readers, cross-thread
//! teardown, the cache root's writer thread) wait for psitri's handles to be
//! `Send`.

mod common;
use common::Scratch;
use psinode_storage::*;

fn config() -> DatabaseConfig {
    DatabaseConfig::with_sizes(1 << 27)
}

fn get(reader: &ReadSession, root: &SharedRoot, key: &[u8]) -> Vec<u8> {
    reader
        .get(root, key)
        .unwrap()
        .unwrap_or_else(|| b"<missing>".to_vec())
}

fn put(writer: &WriteSession, root: &mut SharedRoot, key: &[u8], value: &[u8]) {
    writer.upsert(root, key, value).unwrap();
}

fn message<T>(result: Result<T>) -> String {
    match result {
        Ok(_) => "<no error>".into(),
        Err(e) => e.to_string(),
    }
}

#[test]
fn temporary_stores_never_adopt_a_stale_name() {
    let base = Scratch::new("temporary");
    let stale = base.join("psibase-temporary-stale");
    {
        let db = Database::open(&stale, &config(), OpenMode::CreateNew).unwrap();
        let w = db.start_write_session();
        let mut top = w.get_top_root().unwrap();
        put(&w, &mut top, b"stale", b"must survive");
        w.set_top_root(top).unwrap();
    }
    let temporary;
    {
        let db = Database::open(base.path(), &config(), OpenMode::Temporary).unwrap();
        temporary = db.directory().to_path_buf();
        assert_ne!(temporary, stale, "temporary adopted a stale database name");
        assert!(temporary
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("psibase-temporary-"));
        let w = db.start_write_session();
        assert_eq!(get(&w, &w.get_top_root().unwrap(), b"stale"), b"<missing>");
    }
    assert!(!temporary.exists(), "temporary directory was not removed");
    assert!(stale.exists(), "temporary cleanup removed another store");
    let db = Database::open(&stale, &config(), OpenMode::ReadWrite).unwrap();
    let w = db.start_write_session();
    assert_eq!(
        get(&w, &w.get_top_root().unwrap(), b"stale"),
        b"must survive"
    );
    assert!(db.is_slow().is_none(), "fabricated healthy pressure");
}

#[test]
fn a_temporary_store_lives_as_long_as_a_root_of_it() {
    let base = Scratch::new("temporary-lease");
    let (retained, writer, directory);
    {
        let db = Database::open(base.path(), &config(), OpenMode::Temporary).unwrap();
        directory = db.directory().to_path_buf();
        writer = db.start_write_session();
        let mut root = SharedRoot::null();
        put(&writer, &mut root, b"retained", b"alive");
        retained = root;
    }
    assert_eq!(get(&writer, &retained, b"retained"), b"alive");
    assert!(directory.exists());
    drop(retained);
    drop(writer);
    assert!(
        !directory.exists(),
        "temporary directory outlived its last handle"
    );
}

#[test]
fn owned_roots_nested_rollback_atomic_manifest_and_reopen() {
    let base = Scratch::new("manifest");
    let path = base.join("manifest");
    {
        let db = Database::open(&path, &config(), OpenMode::CreateNew).unwrap();
        let w = db.start_write_session();
        let (mut a, mut b) = (SharedRoot::null(), SharedRoot::null());
        put(&w, &mut a, b"a", b"before");
        put(&w, &mut b, b"b", b"before");
        let frame = [a.clone(), b.clone()];
        put(&w, &mut a, b"a", b"outer");
        let outer_a = a.clone();
        put(&w, &mut a, b"a", b"inner");
        put(&w, &mut b, b"b", b"inner");
        a = outer_a;
        b = frame[1].clone();
        assert_eq!(get(&w, &a, b"a"), b"outer");
        assert_eq!(get(&w, &b, b"b"), b"before");
        a = frame[0].clone();
        assert_eq!(get(&w, &a, b"a"), b"before");
        let mut top = w.get_top_root().unwrap();
        let roots = [a.clone(), b.clone(), SharedRoot::null()];
        w.upsert_roots(&mut top, b"revision/one", &roots).unwrap();
        w.set_top_root(top.clone()).unwrap();
        put(&w, &mut a, b"a", b"unpublished");
        w.upsert_roots(&mut top, b"revision/two", &roots).unwrap();
        assert!(
            !w.get_into(&w.get_top_root().unwrap(), b"revision/two", None, None)
                .unwrap(),
            "unpublished metadata escaped"
        );
    }
    {
        let db = Database::open(&path, &config(), OpenMode::ReadWrite).unwrap();
        let w = db.start_write_session();
        let mut roots = Vec::new();
        assert!(w
            .get_into(
                &w.get_top_root().unwrap(),
                b"revision/one",
                None,
                Some(&mut roots)
            )
            .unwrap());
        assert!(
            roots.len() == 3 && roots[2].is_null(),
            "root-list empty entry lost"
        );
        assert_eq!(get(&w, &roots[0], b"a"), b"before");
        assert_eq!(get(&w, &roots[1], b"b"), b"before");
        // a root list read as bytes is there, and has no byte value
        let mut value = b"junk".to_vec();
        assert!(w
            .get_into(
                &w.get_top_root().unwrap(),
                b"revision/one",
                Some(&mut value),
                None
            )
            .unwrap());
        assert!(value.is_empty());
        assert!(!w
            .get_into(&w.get_top_root().unwrap(), b"revision/two", None, None)
            .unwrap());
    }
}

#[test]
fn ordered_ranges_binary_keys_and_max_prefix() {
    let base = Scratch::new("ranges");
    let db = Database::open(&base.join("ranges"), &config(), OpenMode::CreateNew).unwrap();
    let w = db.start_write_session();
    let mut r = SharedRoot::null();
    for key in [&b""[..], b"a", b"a\0", b"a\xff", b"b", b"\xff"] {
        put(&w, &mut r, key, key);
    }
    let (mut key, mut value) = (Vec::new(), Vec::new());
    assert!(w
        .get_less_than(&r, b"b", 0, Some(&mut key), Some(&mut value), None)
        .unwrap());
    assert_eq!(key, b"a\xff", "strict less-than");
    assert!(
        !w.get_less_than(&r, b"", 0, Some(&mut key), Some(&mut value), None)
            .unwrap(),
        "empty lower bound"
    );
    assert!(w
        .get_max(&r, b"a", Some(&mut key), Some(&mut value), None)
        .unwrap());
    assert_eq!(key, b"a\xff", "max prefix");
    assert!(w
        .get_max(&r, b"\xff", Some(&mut key), Some(&mut value), None)
        .unwrap());
    assert_eq!(key, b"\xff", "unbounded prefix max");
    assert!(w
        .get_max(&r, b"", Some(&mut key), Some(&mut value), None)
        .unwrap());
    assert_eq!(key, b"\xff", "max of everything");
    assert!(!w.get_max(&r, b"c", Some(&mut key), None, None).unwrap());
    assert!(w
        .get_greater_equal(&r, b"a", 0, Some(&mut key), Some(&mut value), None)
        .unwrap());
    assert_eq!(key, b"a");
    assert_eq!(value, b"a");
    assert!(w.is_empty(&r, b"a", b"a").unwrap(), "empty half-open range");
    assert!(!w.is_empty(&r, b"a", b"b").unwrap());
    assert!(!w.is_empty(&r, b"", b"").unwrap());
    assert!(w.is_empty(&SharedRoot::null(), b"", b"").unwrap());
    assert!(!w
        .get_greater_equal(&SharedRoot::null(), b"", 0, Some(&mut key), None, None)
        .unwrap());
}

/// The seeks that take a number of bytes to agree on are the searches of a
/// range: `get_greater_equal(key, n)` the first key from `key` up to the end
/// of the prefix `key[..n]`, `get_less_than(key, n)` the last key from
/// `key[..n]` up to `key`. On a tree alone and through changes.
#[test]
fn a_seek_finds_a_key_that_agrees_on_as_many_bytes_as_asked_or_nothing() {
    let base = Scratch::new("agree");
    let db = Database::open(&base.join("agree"), &config(), OpenMode::CreateNew).unwrap();
    let w = db.start_write_session();
    let mut r = SharedRoot::null();
    for key in [&b"a"[..], b"ab", b"b\xff", b"b\xff\xff", b"c", b"\xff\xff"] {
        put(&w, &mut r, key, key);
    }
    // The same rows as changes over an empty tree, and as changes that put
    // half of them and remove rows the tree has between them
    let mut all = Delta::new();
    for key in [&b"a"[..], b"ab", b"b\xff", b"b\xff\xff", b"c", b"\xff\xff"] {
        all.put(key, key).unwrap();
    }
    let mut over = SharedRoot::null();
    let mut some = Delta::new();
    for key in [
        &b"a"[..],
        b"aa",
        b"b",
        b"b\xff\xff",
        b"bz",
        b"\xff\xff",
        b"\xff\xff\xff",
    ] {
        put(&w, &mut over, key, key);
    }
    for key in [&b"ab"[..], b"b\xff", b"c"] {
        some.put(key, key).unwrap();
    }
    for key in [&b"aa"[..], b"b", b"bz", b"\xff\xff\xff"] {
        some.erase(key);
    }
    let null = SharedRoot::null();
    let views: [(&str, &SharedRoot, Option<&Delta>); 3] = [
        ("a tree", &r, None),
        ("changes", &null, Some(&all)),
        ("a tree under changes", &over, Some(&some)),
    ];
    for (what, root, delta) in views {
        let ge = |key: &[u8], n: usize| {
            let mut k = Vec::new();
            match delta {
                Some(d) => w.get_greater_equal_through(root, d, key, n, Some(&mut k), None, None),
                None => w.get_greater_equal(root, key, n, Some(&mut k), None, None),
            }
            .unwrap()
            .then_some(k)
        };
        let lt = |key: &[u8], n: usize| {
            let mut k = Vec::new();
            match delta {
                Some(d) => w.get_less_than_through(root, d, key, n, Some(&mut k), None, None),
                None => w.get_less_than(root, key, n, Some(&mut k), None, None),
            }
            .unwrap()
            .then_some(k)
        };
        let key = |k: &[u8]| Some(k.to_vec());
        // the first key at or after
        assert_eq!(ge(b"aa", 0), key(b"ab"), "{what}");
        assert_eq!(ge(b"aa", 1), key(b"ab"), "{what}");
        assert_eq!(ge(b"aa", 2), None, "{what}: ab does not begin with aa");
        assert_eq!(ge(b"ac", 0), key(b"b\xff"), "{what}");
        assert_eq!(
            ge(b"ac", 1),
            None,
            "{what}: the next key is another prefix's"
        );
        assert_eq!(ge(b"b", 1), key(b"b\xff"), "{what}");
        assert_eq!(ge(b"b\xff", 2), key(b"b\xff"), "{what}");
        assert_eq!(ge(b"b\xff\x00", 2), key(b"b\xff\xff"), "{what}");
        assert_eq!(
            ge(b"b\xff\xff\x00", 2),
            None,
            "{what}: the prefix ends in 0xff"
        );
        assert_eq!(ge(b"b\xff\xff\x00", 0), key(b"c"), "{what}");
        assert_eq!(ge(b"d", 0), key(b"\xff\xff"), "{what}");
        assert_eq!(
            ge(b"\xff", 1),
            key(b"\xff\xff"),
            "{what}: a prefix with no end"
        );
        assert_eq!(ge(b"\xff\xff\x00", 2), None, "{what}");
        assert_eq!(ge(b"a", 2), None, "{what}: more bytes than the key has");
        // the last key before
        assert_eq!(lt(b"b", 0), key(b"ab"), "{what}");
        assert_eq!(
            lt(b"b", 1),
            None,
            "{what}: no key is less than b and begins with it"
        );
        assert_eq!(lt(b"ac", 1), key(b"ab"), "{what}");
        assert_eq!(lt(b"ab", 1), key(b"a"), "{what}");
        assert_eq!(lt(b"ab", 2), None, "{what}");
        assert_eq!(lt(b"a", 0), None, "{what}: nothing before the first key");
        assert_eq!(lt(b"b\xff\xff\xff", 1), key(b"b\xff\xff"), "{what}");
        assert_eq!(
            lt(b"bz", 1),
            None,
            "{what}: the last key before is another prefix's"
        );
        assert_eq!(
            lt(b"b\xff", 1),
            None,
            "{what}: the last key before is another prefix's"
        );
        assert_eq!(lt(b"b\xff", 0), key(b"ab"), "{what}");
        assert_eq!(lt(b"\xff\xff\xff", 1), key(b"\xff\xff"), "{what}");
        assert_eq!(lt(b"\xff\xff", 1), None, "{what}");
        assert_eq!(lt(b"\xff\xff", 0), key(b"c"), "{what}");
        assert_eq!(
            lt(b"", 0),
            None,
            "{what}: no key is less than the empty key"
        );
        assert_eq!(lt(b"b", 2), None, "{what}: more bytes than the key has");
    }
}

/// Three tables in a tree, one after another, and changes that remove every
/// row of the first and of the last. A search of the table between them looks
/// at nothing outside that table: the removals around it cost it nothing,
/// with nothing remembered from earlier searches.
///
/// The measure is the node's own: how often the merged cursor turned to the
/// tree's cursor in a search, which is what makes a search worth remembering
/// (`Walked::remember_after`, 32 turns). Each search is given an empty
/// `Walked`, and leaves it empty when it stayed below that. The tables around
/// have 300 rows each: a search that stepped over the removals of one of them
/// turned to the tree at least 300 times.
#[test]
fn the_removed_rows_of_the_tables_around_cost_a_search_nothing() {
    let base = Scratch::new("around");
    let db = Database::open(&base.join("around"), &config(), OpenMode::CreateNew).unwrap();
    let w = db.start_write_session();
    let row = |table: u8, n: u16| [table, (n >> 8) as u8, n as u8];
    let mut r = SharedRoot::null();
    for table in *b"ac" {
        for n in 0..300 {
            put(&w, &mut r, &row(table, n), b"row");
        }
    }
    for n in 0..5 {
        put(&w, &mut r, &row(b'b', n), b"row");
    }
    let mut delta = Delta::new();
    for table in *b"ac" {
        for n in 0..300 {
            delta.erase(&row(table, n));
        }
    }
    // The key found, and whether the search went far enough to be
    // remembered. Nothing is remembered before it.
    #[derive(Clone, Copy)]
    enum Kind {
        GreaterEqual(usize),
        LessThan(usize),
        Max,
    }
    let search = |delta: &Delta, kind: Kind, key: &[u8]| {
        let mut memory = Walked::default();
        assert_eq!(memory.remember_after, 32);
        let mut k = Vec::new();
        let found = match kind {
            Kind::GreaterEqual(n) => w.get_greater_equal_through(
                &r,
                delta,
                key,
                n,
                Some(&mut k),
                None,
                Some(&mut memory),
            ),
            Kind::LessThan(n) => {
                w.get_less_than_through(&r, delta, key, n, Some(&mut k), None, Some(&mut memory))
            }
            Kind::Max => w.get_max_through(&r, delta, key, Some(&mut k), None, Some(&mut memory)),
        }
        .unwrap();
        (found.then_some(k), !memory.empty())
    };
    let near = false;
    let far = true;
    let key = |table: u8, n: u16| Some(row(table, n).to_vec());

    // The table between has its rows: its first, its last, and the last
    // before its end
    assert_eq!(
        search(&delta, Kind::GreaterEqual(1), b"b"),
        (key(b'b', 0), near)
    );
    assert_eq!(search(&delta, Kind::Max, b"b"), (key(b'b', 4), near));
    assert_eq!(
        search(&delta, Kind::LessThan(0), b"c"),
        (key(b'b', 4), near)
    );
    assert_eq!(
        search(&delta, Kind::LessThan(1), b"b\xff\xff\xff"),
        (key(b'b', 4), near)
    );
    // The measure measures: the removals of a table that is searched are in
    // the way of that search
    assert_eq!(search(&delta, Kind::GreaterEqual(1), b"c"), (None, far));
    assert_eq!(search(&delta, Kind::Max, b"a"), (None, far));

    // The table between has lost its rows too: nothing to find, and the
    // search ends at the table's ends. (Without them the search for its
    // first row goes on over the 300 removals of the table after it, and the
    // searches from its end over those of the table before it.)
    for n in 0..5 {
        delta.erase(&row(b'b', n));
    }
    assert_eq!(search(&delta, Kind::GreaterEqual(1), b"b"), (None, near));
    assert_eq!(
        search(&delta, Kind::GreaterEqual(1), b"b\x00\x02"),
        (None, near)
    );
    assert_eq!(search(&delta, Kind::Max, b"b"), (None, near));
    assert_eq!(
        search(&delta, Kind::LessThan(1), b"b\xff\xff\xff"),
        (None, near)
    );
    assert_eq!(
        search(&delta, Kind::LessThan(1), b"b\x00\x02"),
        (None, near)
    );
    // and a search that is asked for no such end goes on, as it has to
    assert_eq!(search(&delta, Kind::GreaterEqual(0), b"b"), (None, far));
    assert_eq!(search(&delta, Kind::LessThan(0), b"c"), (None, far));
}

/// Rows that were put and removed in the same changes were never in the
/// tree, and a search steps over their removals all the same: in the changes
/// alone, when the tree has no row left in the range to compare them with,
/// so that the tree's cursor is not turned to at all. Such a search is one
/// that went far by the removals it stepped over (`MergedCursor::skipped`),
/// and is remembered as any other.
///
/// What is observed: `Walked::stepped_in_all`, the removals the searches
/// given that `Walked` stepped over, as the merged cursor counted them.
#[test]
fn a_search_over_removals_of_rows_the_tree_never_had_is_remembered() {
    let base = Scratch::new("never");
    let db = Database::open(&base.join("never"), &config(), OpenMode::CreateNew).unwrap();
    let w = db.start_write_session();
    let row = |table: u8, n: u16| [table, (n >> 8) as u8, n as u8];
    // A tree with a table before and one after, and no tree at all
    let mut around = SharedRoot::null();
    for table in *b"ac" {
        for n in 0..5 {
            put(&w, &mut around, &row(table, n), b"row");
        }
    }
    let rows = 500;
    for (what, root) in [("rows around", &around), ("no tree", &SharedRoot::null())] {
        let mut delta = Delta::new();
        for n in 0..rows {
            delta.put(&row(b'b', n), b"row").unwrap();
        }
        for n in 0..rows {
            delta.erase(&row(b'b', n));
        }
        // from the bottom
        let mut memory = Walked::default();
        assert_eq!(memory.remember_after, 32);
        let first = |memory: &mut Walked| {
            w.get_greater_equal_through(root, &delta, b"b", 1, None, None, Some(memory))
                .unwrap()
        };
        assert!(!first(&mut memory), "{what}");
        assert_eq!(
            memory.stepped_in_all(),
            u64::from(rows),
            "{what}: every removal, once"
        );
        assert!(!memory.empty(), "{what}: the search is not remembered");
        assert!(!first(&mut memory), "{what}");
        assert!(!first(&mut memory), "{what}");
        assert_eq!(
            memory.stepped_in_all(),
            u64::from(rows),
            "{what}: stepped over again"
        );
        // from the top
        let mut memory = Walked::default();
        let last = |memory: &mut Walked| {
            w.get_max_through(root, &delta, b"b", None, None, Some(memory))
                .unwrap()
        };
        assert!(!last(&mut memory), "{what}");
        assert_eq!(memory.stepped_in_all(), u64::from(rows), "{what}");
        assert!(
            !memory.empty(),
            "{what}: the search from the top is not remembered"
        );
        assert!(!last(&mut memory), "{what}");
        assert!(
            !w.get_less_than_through(
                root,
                &delta,
                b"b\xff\xff\xff",
                1,
                None,
                None,
                Some(&mut memory)
            )
            .unwrap(),
            "{what}"
        );
        assert_eq!(
            memory.stepped_in_all(),
            u64::from(rows),
            "{what}: stepped over again"
        );
        // A few removals are not worth it
        let mut few = Delta::new();
        for n in 0..5 {
            few.put(&row(b'b', n), b"row").unwrap();
            few.erase(&row(b'b', n));
        }
        let mut memory = Walked::default();
        assert!(!w
            .get_greater_equal_through(root, &few, b"b", 1, None, None, Some(&mut memory))
            .unwrap());
        assert_eq!(memory.stepped_in_all(), 5, "{what}");
        assert!(memory.empty(), "{what}");
    }
}

/// A queue filled and emptied in the same changes: 500 rows put, then the
/// first row searched for and removed until none is left. Each search has
/// the removals of the rows taken before it in front of the row it finds.
/// With what the searches remember they step over about two removals for a
/// row taken (996 in all here: the first 32 searches are not yet remembered,
/// and each one after steps over the one row taken since); without, over all
/// that were taken before, and the last search over all 500: 125,250.
#[test]
fn a_queue_filled_and_emptied_in_one_block_is_not_searched_from_its_start_each_time() {
    let base = Scratch::new("queue");
    let db = Database::open(&base.join("queue"), &config(), OpenMode::CreateNew).unwrap();
    let w = db.start_write_session();
    let row = |table: u8, n: u16| [table, (n >> 8) as u8, n as u8];
    let mut around = SharedRoot::null();
    for table in *b"ac" {
        for n in 0..5 {
            put(&w, &mut around, &row(table, n), b"row");
        }
    }
    let rows = 500u16;
    for (what, root) in [("rows around", &around), ("no tree", &SharedRoot::null())] {
        for front in [true, false] {
            let mut delta = Delta::new();
            for n in 0..rows {
                delta.put(&row(b'b', n), b"row").unwrap();
            }
            let mut memory = Walked::default();
            let mut taken = 0;
            loop {
                let mut key = Vec::new();
                let found = if front {
                    w.get_greater_equal_through(
                        root,
                        &delta,
                        b"b",
                        1,
                        Some(&mut key),
                        None,
                        Some(&mut memory),
                    )
                } else {
                    w.get_max_through(root, &delta, b"b", Some(&mut key), None, Some(&mut memory))
                }
                .unwrap();
                if !found {
                    break;
                }
                let expected = if front { taken } else { rows - 1 - taken };
                assert_eq!(key, row(b'b', expected), "{what}");
                delta.erase(&key);
                taken += 1;
            }
            assert_eq!(taken, rows, "{what}");
            let stepped = memory.stepped_in_all();
            assert!(
                stepped <= 4 * u64::from(rows),
                "{what}, from the {}: {stepped} removals stepped over for {rows} rows taken",
                if front { "front" } else { "back" }
            );
        }
    }
}

#[test]
fn large_opaque_value_foreign_roots_and_read_only_reopen() {
    let base = Scratch::new("large");
    let large = vec![b'x'; 16 * 1024 * 1024];
    {
        let db = Database::open(&base.join("large"), &config(), OpenMode::CreateNew).unwrap();
        let w = db.start_write_session();
        let mut r = SharedRoot::null();
        put(&w, &mut r, b"large", &large);
        assert!(get(&w, &r, b"large") == large, "large value");
        let foreign =
            Database::open(&base.join("foreign"), &config(), OpenMode::CreateNew).unwrap();
        let fw = foreign.start_write_session();
        let mut other = SharedRoot::null();
        put(&fw, &mut other, b"other", b"value");
        assert_eq!(
            message(w.upsert(&mut other, b"x", b"foreign")),
            "foreign storage root"
        );
        let mut key = Vec::new();
        assert_eq!(
            message(w.get_greater_equal(&other, b"", 0, Some(&mut key), None, None)),
            "foreign storage root"
        );
        assert_eq!(message(w.get(&other, b"other")), "foreign storage root");
        assert_eq!(
            get(&fw, &other, b"other"),
            b"value",
            "a refused write changed the root"
        );
        put(&w, &mut r, b"after", b"ok");
        assert_eq!(get(&w, &r, b"after"), b"ok");
        let mut top = w.get_top_root().unwrap();
        w.upsert_roots(&mut top, b"large-root", &[r]).unwrap();
        w.set_top_root(top).unwrap();
    }
    let reopened = Database::open(&base.join("large"), &config(), OpenMode::ReadOnly).unwrap();
    assert!(reopened.read_only());
    let reader = reopened.start_write_session();
    let mut roots = Vec::new();
    assert!(reader
        .get_into(
            &reader.get_top_root().unwrap(),
            b"large-root",
            None,
            Some(&mut roots)
        )
        .unwrap());
    assert_eq!(roots.len(), 1);
    assert!(
        get(&reader, &roots[0], b"large") == large,
        "large value read-only reopen"
    );
    // every mutating method refuses before touching storage
    let mut root = roots[0].clone();
    assert_eq!(
        message(reader.upsert(&mut root, b"k", b"v")),
        "database is read-only"
    );
    assert_eq!(
        message(reader.remove(&mut root, b"large")),
        "database is read-only"
    );
    assert_eq!(
        message(reader.set_top_root(root.clone())),
        "database is read-only"
    );
    assert_eq!(
        message(reader.begin_local().map(|_| ())),
        "database is read-only"
    );
    assert_eq!(message(reader.require_writable()), "database is read-only");
    assert_eq!(
        message(reopened.start_owned_writer()),
        "database is read-only"
    );
    let cache = reopened.get_cache_root();
    assert!(!cache.writable());
    cache.put(b"k", b"v").unwrap();
    assert_eq!(cache.get(b"k").unwrap(), None);
}

#[test]
fn clone_does_not_publish_or_observe_parent_changes() {
    let base = Scratch::new("clone");
    let path = base.join("clone");
    {
        let parent = Database::open(&path, &config(), OpenMode::CreateNew).unwrap();
        let w = parent.start_write_session();
        let mut top = w.get_top_root().unwrap();
        put(&w, &mut top, b"head", b"one");
        w.set_top_root(top.clone()).unwrap();
        let clone = parent.clone_view().unwrap();
        let cw = clone.start_write_session();
        assert!(clone.owns(&cw) && !parent.owns(&cw) && parent.owns(&w));
        let mut copy = cw.get_top_root().unwrap();
        put(&cw, &mut copy, b"head", b"clone");
        cw.set_top_root(copy).unwrap();
        let mut local = cw.get_local_root();
        put(&cw, &mut local, b"local", b"clone");
        let held = cw
            .begin_local()
            .unwrap()
            .expect("the clone's local root has no writer");
        cw.commit_local(held, local).unwrap();
        assert_eq!(
            get(&w, &w.get_top_root().unwrap(), b"head"),
            b"one",
            "clone published parent root"
        );
        assert_eq!(get(&w, &w.get_local_root(), b"local"), b"<missing>");
        put(&w, &mut top, b"head", b"two");
        w.set_top_root(top).unwrap();
        assert_eq!(
            get(&cw, &cw.get_top_root().unwrap(), b"head"),
            b"clone",
            "clone observed parent update"
        );
        assert_eq!(get(&cw, &cw.get_local_root(), b"local"), b"clone");
    }
    let db = Database::open(&path, &config(), OpenMode::ReadOnly).unwrap();
    let r = db.start_write_session();
    assert_eq!(
        get(&r, &r.get_top_root().unwrap(), b"head"),
        b"two",
        "a clone's publication reached the disk"
    );
}

#[test]
fn the_local_root_is_published_beside_the_top_root() {
    let base = Scratch::new("local");
    let path = base.join("local");
    {
        let db = Database::open(&path, &config(), OpenMode::CreateNew).unwrap();
        let w = db.start_write_session();
        let mut local = w.get_local_root();
        put(&w, &mut local, b"node", b"local");
        let held = w
            .begin_local()
            .unwrap()
            .expect("the local root has no writer");
        w.commit_local(held, local).unwrap();
        assert_eq!(get(&w, &w.get_top_root().unwrap(), b"node"), b"<missing>");
        assert_eq!(get(&w, &w.get_top_root().unwrap(), IDENTITY_KEY), IDENTITY);
    }
    let db = Database::open(&path, &config(), OpenMode::ReadWrite).unwrap();
    let w = db.start_write_session();
    assert_eq!(get(&w, &w.get_local_root(), b"node"), b"local");
    assert_eq!(get(&w, &w.get_top_root().unwrap(), IDENTITY_KEY), IDENTITY);
}

#[test]
fn the_cache_root_is_in_no_other_root_and_survives_reopen() {
    let base = Scratch::new("cache");
    let path = base.join("cache");
    {
        let db = Database::open(&path, &config(), OpenMode::CreateNew).unwrap();
        let cache = db.get_cache_root();
        assert!(cache.writable());
        assert_eq!(cache.get(b"module").unwrap(), None);
        cache.put(b"module", b"compiled").unwrap();
        cache.put(b"other", &vec![7u8; 100_000]).unwrap();
        assert_eq!(
            cache.get(b"module").unwrap().as_deref(),
            Some(&b"compiled"[..])
        );
        assert_eq!(
            cache.sizes().unwrap(),
            vec![(b"module".to_vec(), 8), (b"other".to_vec(), 100_000)]
        );
        cache.erase(b"module").unwrap();
        assert_eq!(cache.get(b"module").unwrap(), None);
        // a clone of the database sees the same one
        assert_eq!(
            db.clone_view()
                .unwrap()
                .get_cache_root()
                .sizes()
                .unwrap()
                .len(),
            1
        );
        let w = db.start_write_session();
        assert_eq!(get(&w, &w.get_top_root().unwrap(), b"other"), b"<missing>");
        assert_eq!(get(&w, &w.get_local_root(), b"other"), b"<missing>");
    }
    {
        let db = Database::open(&path, &config(), OpenMode::ReadWrite).unwrap();
        let cache = db.get_cache_root();
        assert_eq!(cache.sizes().unwrap(), vec![(b"other".to_vec(), 100_000)]);
        cache.clear().unwrap();
        assert!(cache.sizes().unwrap().is_empty());
    }
}

#[test]
fn an_owned_writers_tree_is_stored_in_a_root_list() {
    // (The node links such a tree whole, `upsert_tree`: see
    // a_tree_is_linked_whole_under_a_key. The root list is the adapter's
    // older way to store trees and still works.)
    let base = Scratch::new("owned");
    let path = base.join("owned");
    {
        let db = Database::open(&path, &config(), OpenMode::CreateNew).unwrap();
        let w = db.start_write_session();
        let owned = db.start_owned_writer().unwrap();
        let mut changes = Delta::new();
        changes.put(b"index/1", b"one").unwrap();
        changes.put(b"index/2", b"two").unwrap();
        let mut tree = SharedRoot::null();
        owned.apply(&mut tree, &changes).unwrap();
        changes.clear();
        changes.erase(b"index/1");
        let before = tree.clone();
        owned.apply(&mut tree, &changes).unwrap();
        assert_eq!(get(&w, &before, b"index/1"), b"one");
        assert_eq!(get(&w, &tree, b"index/1"), b"<missing>");
        let mut top = w.get_top_root().unwrap();
        w.upsert_roots(&mut top, b"rev", &[SharedRoot::null(), tree])
            .unwrap();
        w.set_top_root(top).unwrap();
    }
    let db = Database::open(&path, &config(), OpenMode::ReadOnly).unwrap();
    let r = db.start_read_session();
    let w = db.start_write_session();
    let mut roots = Vec::new();
    assert!(r
        .get_into(&w.get_top_root().unwrap(), b"rev", None, Some(&mut roots))
        .unwrap());
    assert!(roots[0].is_null());
    assert_eq!(get(&r, &roots[1], b"index/2"), b"two");
    assert_eq!(get(&r, &roots[1], b"index/1"), b"<missing>");
}

/// The v2 layout links a tree whole as the value of a key (a part of a
/// block's entry in the fork database) and reads it back as a tree.
#[test]
fn a_tree_is_linked_whole_under_a_key() {
    let base = Scratch::new("linked");
    let path = base.join("linked");
    {
        let db = Database::open(&path, &config(), OpenMode::CreateNew).unwrap();
        let w = db.start_write_session();
        let mut tree = SharedRoot::null();
        put(&w, &mut tree, b"a", b"1");
        put(&w, &mut tree, b"b", b"2");
        let mut top = w.get_top_root().unwrap();
        w.upsert_tree(&mut top, b"entry/tree", &tree).unwrap();
        // a null root is linked as an empty tree
        w.upsert_tree(&mut top, b"entry/empty", &SharedRoot::null())
            .unwrap();
        put(&w, &mut top, b"entry/value", b"bytes");
        // not published yet
        assert!(w
            .get_tree(&w.get_top_root().unwrap(), b"entry/tree")
            .unwrap()
            .is_none());
        w.set_top_root_unflushed(top).unwrap();
        // the tree goes on being edited without changing what was linked
        put(&w, &mut tree, b"a", b"changed");
        let linked = w
            .get_tree(&w.get_top_root().unwrap(), b"entry/tree")
            .unwrap()
            .unwrap();
        assert_eq!(get(&w, &linked, b"a"), b"1");
    }
    {
        let db = Database::open(&path, &config(), OpenMode::ReadOnly).unwrap();
        let r = db.start_read_session();
        let top = db.start_write_session().get_top_root().unwrap();
        let tree = r
            .get_tree(&top, b"entry/tree")
            .unwrap()
            .expect("a linked tree");
        assert_eq!(get(&r, &tree, b"a"), b"1");
        assert_eq!(get(&r, &tree, b"b"), b"2");
        let empty = r
            .get_tree(&top, b"entry/empty")
            .unwrap()
            .expect("an empty tree is a tree");
        assert!(r.is_empty(&empty, &[], &[]).unwrap());
        assert!(r.get_tree(&top, b"entry/none").unwrap().is_none());
        assert!(
            r.get_tree(&top, b"entry/value").is_err(),
            "bytes are not a tree"
        );
        // the key is there; it has no bytes
        assert!(r.get_into(&top, b"entry/tree", None, None).unwrap());
    }
    let db = Database::open(&path, &config(), OpenMode::ReadWrite).unwrap();
    let w = db.start_write_session();
    let mut top = w.get_top_root().unwrap();
    w.remove_range(&mut top, b"entry/", b"entry0").unwrap();
    w.set_top_root(top).unwrap();
    let top = w.get_top_root().unwrap();
    assert!(w.is_empty(&top, b"entry/", b"entry0").unwrap());
    assert_eq!(get(&w, &top, IDENTITY_KEY), IDENTITY);
}

/// What an exact read answers, case by case (gofractally/psibase#2402): the
/// read went from a positioned cursor to the store's point read, and nothing
/// a caller sees may differ. `PsitriDatabaseTests.cpp` has the same cases
/// ("an exact read answers what it always did").
#[test]
fn an_exact_read_answers_what_it_always_did() {
    let base = Scratch::new("point");
    let db = Database::open(&base.join("point"), &config(), OpenMode::CreateNew).unwrap();
    let w = db.start_write_session();
    let r = db.start_read_session();
    let large: Vec<u8> = (0..300_000u32).map(|i| (i * 31 % 251) as u8).collect();

    let mut leaf = SharedRoot::null();
    put(&w, &mut leaf, b"leaf", b"in the list");
    let mut root = SharedRoot::null();
    put(&w, &mut root, b"empty", b"");
    put(&w, &mut root, b"small", b"value");
    put(&w, &mut root, b"large", &large);
    put(&w, &mut root, b"key", b"k");
    put(&w, &mut root, b"\0", b"zero");
    w.upsert_roots(
        &mut root,
        b"list",
        &[leaf.clone(), SharedRoot::null(), leaf.clone()],
    )
    .unwrap();
    w.upsert_roots(&mut root, b"none", &[]).unwrap();

    // What each kind of caller is given: the answer, the value buffer and
    // the roots, each of which starts with something in it.
    let read = |s: &ReadSession, root: &SharedRoot, key: &[u8], value: bool, roots: bool| {
        let mut v = b"stale".to_vec();
        let mut l = vec![leaf.clone()];
        let found = s
            .get_into(root, key, value.then_some(&mut v), roots.then_some(&mut l))
            .unwrap();
        (found, v, l.iter().map(|x| x.is_null()).collect::<Vec<_>>())
    };
    let untouched = (b"stale".to_vec(), vec![false]);
    for s in [&r, &*w] {
        // bytes: the value replaces what the buffer held; roots are emptied
        for (key, expect) in [
            (&b"empty"[..], &b""[..]),
            (b"small", b"value"),
            (b"large", &large),
            (b"key", b"k"),
            (b"\0", b"zero"),
        ] {
            assert_eq!(
                read(s, &root, key, true, true),
                (true, expect.to_vec(), vec![])
            );
            assert_eq!(
                read(s, &root, key, true, false),
                (true, expect.to_vec(), vec![false])
            );
            assert_eq!(
                read(s, &root, key, false, true),
                (true, b"stale".to_vec(), vec![])
            );
            assert_eq!(
                read(s, &root, key, false, false),
                (true, b"stale".to_vec(), vec![false])
            );
            assert_eq!(s.get(&root, key).unwrap().as_deref(), Some(expect));
        }
        // no such key, also beside keys it is a prefix of or that it extends:
        // nothing the caller passed is touched
        for key in [
            &b"missing"[..],
            b"",
            b"ke",
            b"keys",
            b"key\0",
            b"smal",
            b"small\0",
            b"lis",
            b"list\0",
            b"list\0\0\0\0",
            b"listcount",
            b"\0\0",
            b"\xff",
        ] {
            for (value, roots) in [(true, true), (true, false), (false, true), (false, false)] {
                assert_eq!(
                    read(s, &root, key, value, roots),
                    (false, untouched.0.clone(), untouched.1.clone()),
                    "{key:?}"
                );
            }
            assert_eq!(s.get(&root, key).unwrap(), None);
        }
        // a null root has no keys
        assert_eq!(
            read(s, &SharedRoot::null(), b"small", true, true),
            (false, untouched.0.clone(), untouched.1.clone())
        );
        // a root list: there for every caller; a byte buffer is emptied, the
        // roots are given to who asks for them, empty entries included
        assert_eq!(
            read(s, &root, b"list", true, true),
            (true, vec![], vec![false, true, false])
        );
        assert_eq!(
            read(s, &root, b"list", false, true),
            (true, b"stale".to_vec(), vec![false, true, false])
        );
        assert_eq!(
            read(s, &root, b"list", true, false),
            (true, vec![], vec![false])
        );
        assert_eq!(
            read(s, &root, b"list", false, false),
            (true, b"stale".to_vec(), vec![false])
        );
        assert_eq!(s.get(&root, b"list").unwrap(), Some(vec![]));
        assert_eq!(read(s, &root, b"none", true, true), (true, vec![], vec![]));
        assert_eq!(
            read(s, &root, b"none", true, false),
            (true, vec![], vec![false])
        );
        let mut roots = Vec::new();
        assert!(s.get_into(&root, b"list", None, Some(&mut roots)).unwrap());
        assert_eq!(get(s, &roots[0], b"leaf"), b"in the list");
        assert_eq!(get(s, &roots[2], b"leaf"), b"in the list");
        // through changes kept aside: a key they do not name is read from
        // the tree, a root list as a key with no bytes
        let mut changes = Delta::new();
        changes.put(b"small", b"pending").unwrap();
        changes.put(b"new", b"").unwrap();
        changes.erase(b"large");
        let through = |key: &[u8]| {
            let mut v = b"stale".to_vec();
            let found = s.get_through(&root, &changes, key, Some(&mut v)).unwrap();
            assert_eq!(found, s.get_through(&root, &changes, key, None).unwrap());
            (found, v)
        };
        assert_eq!(through(b"small"), (true, b"pending".to_vec()));
        assert_eq!(through(b"new"), (true, vec![]));
        assert_eq!(through(b"large"), (false, b"stale".to_vec()));
        assert_eq!(through(b"key"), (true, b"k".to_vec()));
        assert_eq!(through(b"empty"), (true, vec![]));
        assert_eq!(through(b"ke"), (false, b"stale".to_vec()));
        assert_eq!(through(b"list"), (true, vec![]));
    }

    // Inside a write session, before anything is published: each change is
    // read back at once, and a root taken before it still reads as it did.
    let before = root.clone();
    put(&w, &mut root, b"added", b"1");
    assert_eq!(
        read(&w, &root, b"added", true, true),
        (true, b"1".to_vec(), vec![])
    );
    assert_eq!(
        read(&w, &before, b"added", true, true),
        (false, untouched.0.clone(), untouched.1.clone())
    );
    put(&w, &mut root, b"small", &large);
    assert_eq!(get(&w, &root, b"small"), large);
    assert_eq!(get(&w, &before, b"small"), b"value");
    put(&w, &mut root, b"large", b"");
    assert_eq!(
        read(&w, &root, b"large", true, false),
        (true, vec![], vec![false])
    );
    assert_eq!(get(&w, &before, b"large"), large);
    w.remove(&mut root, b"key").unwrap();
    assert_eq!(
        read(&w, &root, b"key", true, true),
        (false, untouched.0.clone(), untouched.1.clone())
    );
    assert_eq!(get(&w, &before, b"key"), b"k");
    w.remove(&mut root, b"list").unwrap();
    assert_eq!(
        read(&w, &root, b"list", true, true),
        (false, untouched.0.clone(), untouched.1.clone())
    );
    assert_eq!(
        read(&w, &before, b"list", true, true),
        (true, vec![], vec![false, true, false])
    );
    // a root list where bytes were, and bytes where a root list was
    w.upsert_roots(&mut root, b"empty", &[leaf.clone()])
        .unwrap();
    assert_eq!(
        read(&w, &root, b"empty", true, true),
        (true, vec![], vec![false])
    );
    put(&w, &mut root, b"none", b"bytes now");
    assert_eq!(
        read(&w, &root, b"none", true, true),
        (true, b"bytes now".to_vec(), vec![])
    );
    assert!(
        !w.get_into(&w.get_top_root().unwrap(), b"added", None, None)
            .unwrap(),
        "nothing was published"
    );
    // the reader that was open all along reads the same unpublished roots
    assert_eq!(
        read(&r, &root, b"added", true, true),
        (true, b"1".to_vec(), vec![])
    );
    assert_eq!(
        read(&r, &root, b"key", true, true),
        (false, untouched.0.clone(), untouched.1.clone())
    );
    assert_eq!(
        read(&r, &root, b"empty", true, true),
        (true, vec![], vec![false])
    );
}

/// The exact read against the read it replaced (gofractally/psibase#2402),
/// on a tree large enough to have many pages and to have had them split,
/// edited in place, emptied and given new prefixes. The old read is written
/// here from the range read, which still is what the exact read was: a lower
/// bound, a key compare and the value or the roots through the cursor. A
/// model (a `BTreeMap`) is the third opinion. `PsitriDatabaseTests.cpp` has
/// the same test ("an exact read agrees with the cursor read on a tree of
/// many pages").
#[test]
fn an_exact_read_agrees_with_the_cursor_read_on_a_tree_of_many_pages() {
    use common::Rng;
    use std::collections::{BTreeMap, BTreeSet};
    type Answer = (bool, Vec<u8>, String);

    let base = Scratch::new("point-many");
    let db = Database::open(&base.join("point-many"), &config(), OpenMode::CreateNew).unwrap();
    let w = db.start_write_session();
    let r = db.start_read_session();
    let mut rng = Rng(2402);
    fn random(rng: &mut Rng, n: usize) -> Vec<u8> {
        (0..n).map(|_| rng.next() as u8).collect()
    }
    fn text(rng: &mut Rng, n: usize, alphabet: u64) -> Vec<u8> {
        (0..n).map(|_| b'a' + rng.below(alphabet) as u8).collect()
    }
    fn shuffle<T>(rng: &mut Rng, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, rng.below(i as u64 + 1) as usize);
        }
    }

    // The trees the root lists hold: each says which it is.
    let leaves: Vec<SharedRoot> = (0..8)
        .map(|i| {
            let mut leaf = SharedRoot::null();
            put(&w, &mut leaf, b"id", i.to_string().as_bytes());
            leaf
        })
        .collect();
    let signature = |list: &[SharedRoot]| -> String {
        list.iter()
            .map(|x| {
                if x.is_null() {
                    "-,".to_string()
                } else {
                    String::from_utf8(get(&r, x, b"id")).unwrap() + ","
                }
            })
            .collect()
    };
    let random_list = |rng: &mut Rng| -> Vec<SharedRoot> {
        (0..rng.below(5))
            .map(|_| {
                if rng.below(4) != 0 {
                    leaves[rng.below(8) as usize].clone()
                } else {
                    SharedRoot::null()
                }
            })
            .collect()
    };

    // bytes, or the signature of a root list
    let mut model: BTreeMap<Vec<u8>, std::result::Result<Vec<u8>, String>> = BTreeMap::new();
    let mut root = SharedRoot::null();
    let mut large_left = 6;
    let mut random_value = |rng: &mut Rng| -> Vec<u8> {
        match rng.below(100) {
            0..=14 => Vec::new(),
            15..=84 => {
                let n = 1 + rng.below(60) as usize;
                random(rng, n)
            }
            99 if large_left > 0 => {
                large_left -= 1;
                random(rng, 300_000) // in several allocations
            }
            _ => {
                let n = 2000 + rng.below(4000) as usize;
                random(rng, n) // outside the page, one allocation
            }
        }
    };

    // Keys: the empty key; short ones over four letters, so most are a
    // strict prefix or an extension of others; a long prefix in common; 1024
    // bytes; a long tail after a short head; and binary ones.
    let mut made: BTreeSet<Vec<u8>> = BTreeSet::from([Vec::new()]);
    let common = text(&mut rng, 200, 26);
    let kilo = random(&mut rng, 1000);
    while made.len() < 5_000 {
        let n = 1 + rng.below(8) as usize;
        made.insert(text(&mut rng, n, 4));
    }
    while made.len() < 10_000 {
        let n = 1 + rng.below(7) as usize;
        made.insert([&common[..], &text(&mut rng, n, 5)].concat());
    }
    while made.len() < 10_300 {
        made.insert(if rng.below(2) == 1 {
            [&kilo[..], &random(&mut rng, 24)].concat()
        } else {
            random(&mut rng, 1024)
        });
    }
    while made.len() < 11_300 {
        made.insert([text(&mut rng, 2, 26), random(&mut rng, 500)].concat());
    }
    while made.len() < 21_000 {
        let n = 1 + rng.below(40) as usize;
        made.insert(random(&mut rng, n));
    }
    let mut keys: Vec<Vec<u8>> = made.into_iter().collect();
    shuffle(&mut rng, &mut keys);
    for key in &keys {
        let value = random_value(&mut rng);
        put(&w, &mut root, key, &value);
        model.insert(key.clone(), Ok(value));
    }
    // Root lists: under a 1024-byte key, under a key that is a prefix of
    // others, under one that extends others, and under ordinary ones.
    let mut lists = vec![
        [&kilo[..], &random(&mut rng, 24)].concat(),
        common.clone(),
        [&common[..], b"abcabcabc"].concat(),
        text(&mut rng, 3, 4),
    ];
    for _ in 0..4 {
        lists.push(random(&mut rng, 20));
    }
    for (i, key) in lists.iter().enumerate() {
        let list = if i == 0 {
            vec![leaves[1].clone(), SharedRoot::null(), leaves[2].clone()]
        } else {
            random_list(&mut rng)
        };
        w.upsert_roots(&mut root, key, &list).unwrap();
        model.insert(key.clone(), Err(signature(&list)));
    }
    let becomes_list = keys.remove(0);

    let stale = b"stale".to_vec();
    let stale_roots = signature(&leaves[..1]);
    let exact =
        |s: &ReadSession, root: &SharedRoot, key: &[u8], value: bool, roots: bool| -> Answer {
            let mut v = stale.clone();
            let mut l = vec![leaves[0].clone()];
            let found = s
                .get_into(root, key, value.then_some(&mut v), roots.then_some(&mut l))
                .unwrap();
            (found, v, signature(&l))
        };
    // The read as it was: the first key >= key, which must be the key, and
    // what `read_value` gives for the cursor's position.
    let cursor =
        |s: &ReadSession, root: &SharedRoot, key: &[u8], value: bool, roots: bool| -> Answer {
            let mut v = stale.clone();
            let mut l = vec![leaves[0].clone()];
            let mut at = Vec::new();
            let found = s
                .get_greater_equal(root, key, 0, Some(&mut at), None, None)
                .unwrap()
                && at == key;
            if found {
                s.get_greater_equal(
                    root,
                    key,
                    0,
                    Some(&mut at),
                    value.then_some(&mut v),
                    roots.then_some(&mut l),
                )
                .unwrap();
            }
            (found, v, signature(&l))
        };
    let mut compared = 0u64;
    let mut compare = |root: &SharedRoot,
                       model: &BTreeMap<Vec<u8>, std::result::Result<Vec<u8>, String>>,
                       key: &[u8]| {
        for s in [&r, &*w] {
            for (value, roots) in [(true, false), (true, true), (false, false), (false, true)] {
                let expected: Answer = match model.get(key) {
                    None => (false, stale.clone(), stale_roots.clone()),
                    Some(Ok(bytes)) => (
                        true,
                        if value { bytes.clone() } else { stale.clone() },
                        if roots {
                            String::new()
                        } else {
                            stale_roots.clone()
                        },
                    ),
                    Some(Err(list)) => (
                        true,
                        if value { Vec::new() } else { stale.clone() },
                        if roots {
                            list.clone()
                        } else {
                            stale_roots.clone()
                        },
                    ),
                };
                let got = exact(s, root, key, value, roots);
                assert!(
                    got == cursor(s, root, key, value, roots) && got == expected,
                    "the exact read differs at key {} bytes: {:02x?} (value {value}, roots {roots})",
                    key.len(),
                    &key[..key.len().min(48)]
                );
                compared += 1;
            }
        }
    };
    // Every key ever used, and each one byte shorter, one byte longer and
    // with its last byte changed.
    let mut used = keys.clone();
    used.extend(lists.iter().cloned());
    used.push(becomes_list.clone());
    let mut compare_all =
        |rng: &mut Rng,
         root: &SharedRoot,
         model: &BTreeMap<Vec<u8>, std::result::Result<Vec<u8>, String>>| {
            for key in &used {
                compare(root, model, key);
                let mut longer = key.clone();
                longer.push(rng.next() as u8);
                compare(root, model, &longer);
                if let Some((last, shorter)) = key.split_last() {
                    compare(root, model, shorter);
                    let mut flipped = key.clone();
                    *flipped.last_mut().unwrap() = last ^ (1 + rng.below(255) as u8);
                    compare(root, model, &flipped);
                }
            }
        };
    compare_all(&mut rng, &root, &model);

    // A third removed, a third written again, and the kind of value changed
    // both ways.
    shuffle(&mut rng, &mut keys);
    let third = keys.len() / 3;
    for key in &keys[..third] {
        w.remove(&mut root, key).unwrap();
        model.remove(key);
    }
    for key in &keys[third..2 * third] {
        let value = random_value(&mut rng);
        put(&w, &mut root, key, &value);
        model.insert(key.clone(), Ok(value));
    }
    w.remove(&mut root, &lists[2]).unwrap();
    model.remove(&lists[2]);
    put(&w, &mut root, &lists[3], b"bytes where a root list was");
    model.insert(
        lists[3].clone(),
        Ok(b"bytes where a root list was".to_vec()),
    );
    for (key, list) in [
        (
            &lists[4],
            vec![
                leaves[7].clone(),
                leaves[6].clone(),
                SharedRoot::null(),
                SharedRoot::null(),
                leaves[5].clone(),
            ],
        ),
        (&becomes_list, vec![SharedRoot::null(), leaves[3].clone()]),
    ] {
        w.upsert_roots(&mut root, key, &list).unwrap();
        model.insert(key.clone(), Err(signature(&list)));
    }
    assert!(model.len() > 13_000);
    compare_all(&mut rng, &root, &model);

    // Through changes kept aside: they answer for the keys they name, also
    // where the tree has a root list; any other key is the exact read.
    let mut changes = Delta::new();
    let mut pending: BTreeMap<Vec<u8>, Option<Vec<u8>>> = BTreeMap::new();
    let mut set = |key: &[u8], value: Option<Vec<u8>>| {
        match &value {
            Some(value) => changes.put(key, value).unwrap(),
            None => changes.erase(key),
        }
        pending.insert(key.to_vec(), value);
    };
    set(&lists[0], None); // removed over a root list
    set(&lists[1], Some(b"bytes over a list".to_vec())); // bytes over a root list
    for _ in 0..500 {
        set(&keys[rng.below(keys.len() as u64) as usize], None);
        let n = rng.below(80) as usize;
        let value = random(&mut rng, n);
        set(&keys[rng.below(keys.len() as u64) as usize], Some(value));
        let (k, n) = (1 + rng.below(12) as usize, rng.below(80) as usize);
        let (key, value) = (random(&mut rng, k), random(&mut rng, n));
        set(&key, Some(value));
    }
    // a root list over bytes, not named by the changes
    assert!(!pending.contains_key(&becomes_list) && !pending.contains_key(&lists[4]));
    for key in used.iter().chain(pending.keys()) {
        for s in [&r, &*w] {
            let mut v = stale.clone();
            let found = s.get_through(&root, &changes, key, Some(&mut v)).unwrap();
            let there = s.get_through(&root, &changes, key, None).unwrap();
            let want = match pending.get(key) {
                Some(named) => (named.is_some(), named.clone().unwrap_or(stale.clone())),
                None => {
                    let (found, value, _) = cursor(s, &root, key, true, false);
                    (found, value)
                }
            };
            assert!(
                (found, &v) == (want.0, &want.1) && there == want.0,
                "the exact read through changes differs at key {} bytes: {:02x?}",
                key.len(),
                &key[..key.len().min(48)]
            );
            compared += 1;
        }
    }
    println!("{compared} reads compared");
    assert!(compared > 1_000_000);
}

// ---- identity_io_contract.cpp ------------------------------------------------

fn digest(path: &std::path::Path) -> Vec<String> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let bytes = std::fs::read(&p).unwrap();
                let mut hash = 14695981039346656037u64;
                for b in &bytes {
                    hash ^= *b as u64;
                    hash = hash.wrapping_mul(1099511628211);
                }
                out.push(format!(
                    "{}:{}:{}",
                    p.strip_prefix(root).unwrap().display(),
                    bytes.len(),
                    hash
                ));
            }
        }
    }
    let mut result = Vec::new();
    walk(path, path, &mut result);
    result.sort();
    result
}

#[test]
fn read_only_open_and_rejected_opens_leave_every_file_unchanged() {
    let base = Scratch::new("unchanged");
    let path = base.join("db");
    {
        let db = Database::open(&path, &config(), OpenMode::CreateNew).unwrap();
        let w = db.start_write_session();
        let mut top = w.get_top_root().unwrap();
        put(&w, &mut top, b"key", b"value");
        w.set_top_root(top).unwrap();
    }
    assert_eq!(std::fs::read(path.join(FORMAT_FILE)).unwrap(), IDENTITY);
    assert!(!path.join(INIT_FILE).exists());
    let before = digest(&path);
    {
        let db = Database::open(&path, &config(), OpenMode::ReadOnly).unwrap();
        let r = db.start_read_session();
        let w = db.start_write_session();
        assert_eq!(get(&r, &w.get_top_root().unwrap(), b"key"), b"value");
    }
    assert_eq!(digest(&path), before, "a read-only open changed the store");
    assert_eq!(
        message(Database::open(&path, &config(), OpenMode::CreateNew)),
        "database already exists"
    );
    assert_eq!(digest(&path), before, "a rejected open changed the store");
}

#[test]
fn identity_and_initialization_markers() {
    let base = Scratch::new("identity");
    // missing
    assert_eq!(
        message(Database::open(
            &base.join("absent"),
            &config(),
            OpenMode::ReadWrite
        )),
        "database does not exist"
    );
    assert_eq!(
        message(Database::open(
            &base.join("absent"),
            &config(),
            OpenMode::ReadOnly
        )),
        "database does not exist"
    );
    assert!(
        !base.join("absent").exists(),
        "a refused open created the directory"
    );
    // a directory that holds something else
    let other = base.join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("file"), b"x").unwrap();
    assert_eq!(
        message(Database::open(&other, &config(), OpenMode::Create)),
        "unidentified database directory; use a fresh psitri database"
    );
    assert_eq!(std::fs::read(other.join("file")).unwrap(), b"x");
    // another format
    let foreign = base.join("format");
    std::fs::create_dir_all(&foreign).unwrap();
    std::fs::write(
        foreign.join(FORMAT_FILE),
        b"psibase.psitri.big.manifest.v0\n",
    )
    .unwrap();
    assert_eq!(
        message(Database::open(&foreign, &config(), OpenMode::Create)),
        "unsupported psibase storage format"
    );
    // an interrupted initialization: nothing was published from it
    let interrupted = base.join("interrupted");
    std::fs::create_dir_all(&interrupted).unwrap();
    std::fs::write(interrupted.join(INIT_FILE), b"").unwrap();
    std::fs::write(interrupted.join("segs"), b"half written").unwrap();
    assert_eq!(
        message(Database::open(&interrupted, &config(), OpenMode::ReadWrite)),
        "database does not exist: its initialization was interrupted"
    );
    assert_eq!(
        message(Database::open(&interrupted, &config(), OpenMode::ReadOnly)),
        "database does not exist: its initialization was interrupted"
    );
    assert!(interrupted.join("segs").exists());
    {
        let db = Database::open(&interrupted, &config(), OpenMode::Create).unwrap();
        let w = db.start_write_session();
        assert_eq!(get(&w, &w.get_top_root().unwrap(), IDENTITY_KEY), IDENTITY);
    }
    assert!(!interrupted.join(INIT_FILE).exists());
    assert_eq!(
        std::fs::read(interrupted.join(FORMAT_FILE)).unwrap(),
        IDENTITY
    );
    // only removing the marker was left to do
    std::fs::write(interrupted.join(INIT_FILE), b"").unwrap();
    {
        let _ = Database::open(&interrupted, &config(), OpenMode::ReadOnly).unwrap();
    }
    assert!(
        interrupted.join(INIT_FILE).exists(),
        "a read-only open removed the marker"
    );
    {
        let _ = Database::open(&interrupted, &config(), OpenMode::ReadWrite).unwrap();
    }
    assert!(!interrupted.join(INIT_FILE).exists());
    // create on an existing store opens it; trunc empties it
    {
        let db = Database::open(&interrupted, &config(), OpenMode::Create).unwrap();
        let w = db.start_write_session();
        let mut top = w.get_top_root().unwrap();
        put(&w, &mut top, b"kept", b"yes");
        w.set_top_root(top).unwrap();
    }
    {
        let db = Database::open(&interrupted, &config(), OpenMode::Create).unwrap();
        let w = db.start_write_session();
        assert_eq!(get(&w, &w.get_top_root().unwrap(), b"kept"), b"yes");
    }
    {
        let db = Database::open(&interrupted, &config(), OpenMode::Trunc).unwrap();
        let w = db.start_write_session();
        assert_eq!(get(&w, &w.get_top_root().unwrap(), b"kept"), b"<missing>");
    }
}

#[test]
fn a_manifest_without_the_identity_is_refused() {
    // The sidecar says the store is ours; the manifest must agree.
    let base = Scratch::new("mismatch");
    let path = base.join("db");
    {
        let db = Database::open(&path, &config(), OpenMode::CreateNew).unwrap();
        drop(db);
    }
    {
        // Somebody else's root 0, written with the engine directly.
        use psitri::big;
        let db = big::Database::open(
            &path,
            psitri::OpenMode::OpenExisting,
            &big::Config::default(),
        )
        .unwrap();
        let ws = db.start_write_session().unwrap();
        let mut tx = ws.start_transaction(0).unwrap();
        tx.remove(IDENTITY_KEY).unwrap();
        tx.commit().unwrap();
        drop(ws);
        db.close().unwrap();
    }
    assert_eq!(
        message(Database::open(&path, &config(), OpenMode::ReadWrite)),
        "psibase manifest identity mismatch"
    );
    assert_eq!(
        message(Database::open(&path, &config(), OpenMode::ReadOnly)),
        "psibase manifest identity mismatch"
    );
}

#[test]
fn durability_levels() {
    let base = Scratch::new("durability");
    // A flushed store is opened as the C++ configures it, with
    // checksum_on_commit (the engine refused that before psitri e52df935).
    for (name, sync) in [("flush", Durability::Flush), ("full", Durability::Full)] {
        let mut cfg = config();
        cfg.sync = sync;
        let path = base.join(name);
        {
            let db = Database::open(&path, &cfg, OpenMode::CreateNew).unwrap();
            let w = db.start_write_session();
            let mut top = w.get_top_root().unwrap();
            put(&w, &mut top, b"key", name.as_bytes());
            w.set_top_root(top).unwrap();
        }
        let db = Database::open(&path, &cfg, OpenMode::ReadWrite).unwrap();
        let w = db.start_write_session();
        assert_eq!(get(&w, &w.get_top_root().unwrap(), b"key"), name.as_bytes());
    }
}

/// An experiment's settings of the open store (psibrowser's recordings of
/// the segments): the compactor's thresholds and the read cache are changed
/// while the store is open, and are the node's own again at the next open.
#[test]
fn the_engines_settings_of_an_open_store() {
    let base = Scratch::new("engine-settings");
    let path = base.join("db");
    let cfg = config();
    let own = {
        let db = Database::open(&path, &cfg, OpenMode::CreateNew).unwrap();
        let own = db.store_sizes().unwrap();
        assert_eq!(db.read_cache(), Some((false, 0)), "the node's: off");

        db.set_compact_thresholds(32, 32).unwrap();
        let sizes = db.store_sizes().unwrap();
        assert_eq!(sizes.segment_size, 32 << 20);
        // The freed count of a segment in which nothing is live: all of it
        // but its footer (64 bytes), which is never freed. Not the segment
        // size, which no count reaches.
        let wholly_freed = (32 << 20) - 64;
        assert_eq!(
            (sizes.compact_threshold, sizes.compact_threshold_pinned),
            (wholly_freed, wholly_freed),
            "only a wholly freed segment"
        );
        db.set_compact_thresholds(8, 24).unwrap();
        let sizes = db.store_sizes().unwrap();
        assert_eq!(
            (sizes.compact_threshold, sizes.compact_threshold_pinned),
            (8 << 20, 24 << 20)
        );
        assert!(
            db.set_compact_thresholds(33, 8).is_err(),
            "more than a segment"
        );
        assert_eq!(
            db.store_sizes().unwrap(),
            sizes,
            "a refusal changes nothing"
        );

        db.set_read_cache(true, 256).unwrap();
        assert_eq!(db.read_cache(), Some((true, 256)));
        db.set_read_cache(false, 0).unwrap();
        assert_eq!(db.read_cache(), Some((false, 0)));
        db.set_read_cache(true, 64).unwrap();
        own
    };
    let db = Database::open(&path, &cfg, OpenMode::ReadWrite).unwrap();
    assert_eq!(db.store_sizes().unwrap(), own, "the next open");
    assert_eq!(db.read_cache(), Some((false, 0)), "the next open");
}

/// Only the publication of the top root (a block's commit) waits for the
/// device, in a store of any sync mode: the node-local root, the cache root
/// and the head cache are published in the engine's transaction on each and
/// committed with sync `none`, as is the top root when the head does not move (the owner's rule, 2026-12-06;
/// gofractally/psibase#2432 for what that leaves open after a power loss).
#[test]
fn only_the_top_root_is_flushed() {
    let base = Scratch::new("flushes");
    for (name, sync, flushed) in [
        ("none", Durability::None, false),
        ("flush", Durability::Flush, true),
        ("full", Durability::Full, true),
    ] {
        let mut cfg = config();
        cfg.sync = sync;
        let path = base.join(name);
        {
            let db = Database::open(&path, &cfg, OpenMode::CreateNew).unwrap();
            let w = db.start_write_session();
            let start = db.commit_flushes();

            let mut local = w.get_local_root();
            put(&w, &mut local, b"node", b"local");
            let held = w
                .begin_local()
                .unwrap()
                .expect("the local root has no writer");
            w.commit_local(held, local).unwrap();
            assert_eq!(db.commit_flushes(), start, "{name}: the node-local root");

            let cache = db.get_cache_root();
            cache.put(b"module", b"code").unwrap();
            assert_eq!(db.commit_flushes(), start, "{name}: the cache root");

            let owned = db.start_owned_writer().unwrap();
            let mut changes = Delta::new();
            changes.put(b"index/1", b"one").unwrap();
            let mut tree = SharedRoot::null();
            owned.apply(&mut tree, &changes).unwrap();
            assert_eq!(db.commit_flushes(), start, "{name}: an owned writer's tree");

            // The head cache, and a publication of the top root that does
            // not move the head (a block's entry, pruning).
            w.set_head_cache(&tree).unwrap();
            assert_eq!(db.commit_flushes(), start, "{name}: the head cache");
            assert_eq!(get(&w, &w.get_head_cache().unwrap(), b"index/1"), b"one");
            let mut top = w.get_top_root().unwrap();
            put(&w, &mut top, b"entry", b"block");
            w.set_top_root_unflushed(top).unwrap();
            assert_eq!(
                db.commit_flushes(),
                start,
                "{name}: the top root without the head"
            );

            let mut top = w.get_top_root().unwrap();
            put(&w, &mut top, b"head", b"block");
            w.set_top_root(top).unwrap();
            // (The engine counts two for one flushing commit at this pin:
            // what the session wrote before the root's record is exchanged,
            // and the record after.)
            assert_eq!(db.commit_flushes() > start, flushed, "{name}: the top root");
        }
        // All of it is there after a clean close, flushed or not.
        let db = Database::open(&path, &cfg, OpenMode::ReadWrite).unwrap();
        let w = db.start_write_session();
        assert_eq!(get(&w, &w.get_local_root(), b"node"), b"local");
        assert_eq!(get(&w, &w.get_top_root().unwrap(), b"head"), b"block");
        assert_eq!(get(&w, &w.get_top_root().unwrap(), b"entry"), b"block");
        assert_eq!(get(&w, &w.get_head_cache().unwrap(), b"index/1"), b"one");
        assert_eq!(
            db.get_cache_root().get(b"module").unwrap().as_deref(),
            Some(&b"code"[..])
        );
    }
}

#[test]
fn a_store_capped_below_its_configured_size_is_told_apart_and_named_in_one_warning() {
    const MIB: u64 = 1 << 20;
    const GIB: u64 = MIB << 10;
    let base = Scratch::new("capped");
    let path = base.join("db");
    let mut cfg = config();
    cfg.max_bytes = GIB; // database-max-size: the store asks for 64 GiB
    {
        let db = Database::open(&path, &cfg, OpenMode::CreateNew).unwrap();
        let a = db.address_space().unwrap();
        assert_eq!(
            (a.asked, a.granted, a.configured),
            (64 * GIB, 64 * GIB, GIB)
        );
        assert_eq!(capped_store_warning(&a), None);
    }
    {
        // The system refuses anything above 20 GiB (the engine's seam, for
        // stores opened on this thread): the store halves what it asks for.
        // 16 GiB still hold the 1 GiB limit, so this is not the condition.
        sal::testing_refuse_address_space_above(20 * GIB);
        let db = Database::open(&path, &cfg, OpenMode::ReadWrite);
        sal::testing_refuse_address_space_above(0);
        let a = db.unwrap().address_space().unwrap();
        assert_eq!((a.asked, a.granted), (64 * GIB, 16 * GIB));
        assert_eq!(capped_store_warning(&a), None);
    }
    {
        // Granted less than was asked and less than the configured size
        sal::testing_refuse_address_space_above(512 * MIB);
        let db = Database::open(&path, &cfg, OpenMode::ReadWrite);
        sal::testing_refuse_address_space_above(0);
        let db = db.unwrap();
        let a = db.address_space().unwrap();
        assert_eq!(
            (a.asked, a.granted, a.configured),
            (64 * GIB, 512 * MIB, GIB)
        );
        // The text is the C++ node's (PsitriDatabaseTests.cpp, the case of the same name)
        assert_eq!(
            capped_store_warning(&a).as_deref(),
            Some(
                "The database is capped below its configured size: the system granted 512 MiB of \
                 address space where 65536 MiB were asked for, and database-max-size is 1024 MiB. \
                 It cannot grow past 512 MiB while this node runs"
            )
        );
        // and the store works
        let w = db.start_write_session();
        let mut root = SharedRoot::null();
        w.upsert(&mut root, b"key", b"capped").unwrap();
        assert!(w.get(&root, b"key").unwrap().unwrap() == b"capped");
    }
    // Each half of the condition alone is not it
    let info = |asked, granted, configured| AddressSpaceInfo {
        asked,
        granted,
        configured,
    };
    assert_eq!(
        capped_store_warning(&info(8 * GIB, 8 * GIB, 32 * GIB)),
        None
    );
    assert_eq!(capped_store_warning(&info(8 * GIB, 4 * GIB, 4 * GIB)), None);
    assert!(capped_store_warning(&info(8 * GIB, 4 * GIB, 4 * GIB + 1)).is_some());
}

#[test]
fn a_full_store_refuses_the_write_tells_the_node_and_changes_nothing() {
    use std::sync::{Arc, Mutex};
    let base = Scratch::new("full");
    let mut cfg = config();
    cfg.max_bytes = 256 << 20;
    cfg.min_free_bytes = 0;
    let db = Database::open(&base.join("db"), &cfg, OpenMode::CreateNew).unwrap();
    let told: Arc<Mutex<Vec<FullInfo>>> = Arc::default();
    let sink = told.clone();
    db.on_full(move |info| sink.lock().unwrap().push(info.clone()));
    let w = db.start_write_session();
    let mut root = SharedRoot::null();
    let value = vec![0x5au8; 1 << 20];
    let mut stored = 0u32;
    let mut refused = None;
    for i in 0..4096u32 {
        let before = root.clone();
        match w.upsert(&mut root, &i.to_be_bytes(), &value) {
            Ok(()) => stored += 1,
            Err(e) => {
                assert!(e.is_storage_full(), "unexpected error: {e}");
                assert!(root.ptr_eq(&before), "a refused write replaced the root");
                refused = Some(e);
                break;
            }
        }
    }
    assert!(refused.is_some(), "a store bounded at 256 MiB took 4 GiB");
    assert!(stored > 0);
    let told = told.lock().unwrap();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].limit_bytes, 256 << 20);
    assert!(!told[0].disk_bound);
    // what was stored is still read
    assert!(w.get(&root, &0u32.to_be_bytes()).unwrap().unwrap() == value);
    assert!(w.get(&root, &(stored - 1).to_be_bytes()).unwrap().unwrap() == value);
    assert!(db.usage().size_bytes > 0);
}

#[test]
fn engine_environment_overrides_are_refused_before_a_store_is_opened() {
    // Only this test touches the variable; no other test of this binary
    // reads the environment for it between set and remove except through
    // Database::open, so it runs in a child process of its own.
    if std::env::var_os("PSINODE_STORAGE_TEST_CHILD").is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "engine_environment_overrides_are_refused_before_a_store_is_opened",
            ])
            .env("PSINODE_STORAGE_TEST_CHILD", "1")
            .env("HEART_READ_CACHE", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let base = Scratch::new("environment");
    let path = base.join("rejected");
    let error = message(Database::open(&path, &config(), OpenMode::CreateNew));
    assert!(
        error.starts_with("Unsupported psitri engine environment override HEART_READ_CACHE"),
        "{error}"
    );
    assert!(
        !path.exists(),
        "environment rejection touched the database directory"
    );
}

#[test]
fn a_store_that_was_not_closed_is_recovered_by_a_read_write_open() {
    // As the C++: a read-only open refuses such a store and changes nothing;
    // a read-write open recovers it.
    let base = Scratch::new("unclean");
    let path = base.join("db");
    {
        let db = Database::open(&path, &config(), OpenMode::CreateNew).unwrap();
        let w = db.start_write_session();
        let mut top = w.get_top_root().unwrap();
        put(&w, &mut top, b"key", b"value");
        w.set_top_root(top).unwrap();
    }
    // What a killed writer leaves: no record of a clean shutdown.
    std::fs::remove_file(path.join("shutdown")).unwrap();
    let before = digest(&path);
    assert_eq!(
        message(Database::open(&path, &config(), OpenMode::ReadOnly)),
        "database was not shut down cleanly; open it read-write once to recover it"
    );
    assert_eq!(digest(&path), before, "a refused open changed the store");
    {
        let db = Database::open(&path, &config(), OpenMode::ReadWrite).unwrap();
        let w = db.start_write_session();
        assert_eq!(get(&w, &w.get_top_root().unwrap(), b"key"), b"value");
    }
    // Closed cleanly now: a read-only open reads it.
    let db = Database::open(&path, &config(), OpenMode::ReadOnly).unwrap();
    drop(db);
}

/// The fork database has no thread of its own: every thread changes it in
/// the root's transaction on its own session, starting from what is
/// committed when the transaction opens. Threads that add entries at the
/// same time all end with their entries there (a tree prepared from an
/// earlier read and put back whole would lose the others').
#[test]
fn threads_each_append_to_the_fork_database() {
    const THREADS: usize = 4;
    const EACH: usize = 150;
    let base = Scratch::new("threads-append");
    let path = base.join("store");
    {
        let db = Database::open(&path, &config(), OpenMode::CreateNew).unwrap();
        let opener = db.start_write_session();
        std::thread::scope(|scope| {
            for thread in 0..THREADS {
                let db = &db;
                scope.spawn(move || {
                    let session = db.start_thread_session().unwrap();
                    assert!(session.is_detached());
                    for n in 0..EACH {
                        // a tree this thread built, linked by this thread
                        let mut tree = SharedRoot::null();
                        put(
                            &session,
                            &mut tree,
                            b"row",
                            format!("{thread}/{n}").as_bytes(),
                        );
                        let key = format!("entry/{thread}/{n:04}");
                        session
                            .edit_top_root(false, |top| {
                                session.upsert_tree(top, key.as_bytes(), &tree)?;
                                session.upsert(
                                    top,
                                    format!("last/{thread}").as_bytes(),
                                    key.as_bytes(),
                                )
                            })
                            .unwrap();
                    }
                });
            }
            // the opener at the same time, at the store's sync level
            for n in 0..EACH {
                opener
                    .edit_top_root(true, |top| {
                        opener.upsert(top, format!("opener/{n:04}").as_bytes(), b"x")
                    })
                    .unwrap();
            }
        });
        let top = opener.get_top_root().unwrap();
        for thread in 0..THREADS {
            for n in 0..EACH {
                let tree = opener
                    .get_tree(&top, format!("entry/{thread}/{n:04}").as_bytes())
                    .unwrap()
                    .unwrap_or_else(|| panic!("the entry {n} of thread {thread} is there"));
                assert_eq!(
                    get(&opener, &tree, b"row"),
                    format!("{thread}/{n}").as_bytes()
                );
            }
            assert_eq!(
                get(&opener, &top, format!("last/{thread}").as_bytes()),
                format!("entry/{thread}/{:04}", EACH - 1).as_bytes()
            );
        }
        for n in 0..EACH {
            assert_eq!(
                get(&opener, &top, format!("opener/{n:04}").as_bytes()),
                b"x"
            );
        }
        assert_eq!(get(&opener, &top, IDENTITY_KEY), IDENTITY);
        // a change that fails commits nothing and leaves the root free
        let failed: Result<()> = opener.edit_top_root(false, |top| {
            opener.upsert(top, b"never", b"x")?;
            opener.get_tree(&SharedRoot::null(), b"x")?;
            Err(psinode_storage::Error::Io(
                "made to fail".into(),
                std::io::Error::other("x"),
            ))
        });
        assert!(failed.is_err());
        assert_eq!(
            get(&opener, &opener.get_top_root().unwrap(), b"never"),
            b"<missing>"
        );
        opener
            .edit_top_root(false, |top| opener.upsert(top, b"after", b"y"))
            .unwrap();
    }
    // and it is all there after the store is opened again
    let db = Database::open(&path, &config(), OpenMode::ReadOnly).unwrap();
    let r = db.start_read_session();
    let top = r.get_top_root().unwrap();
    assert_eq!(get(&r, &top, b"after"), b"y");
    assert!(r
        .get_tree(
            &top,
            format!("entry/{}/{:04}", THREADS - 1, EACH - 1).as_bytes()
        )
        .unwrap()
        .is_some());
}

/// The module cache and a read outside a thread session, from threads that
/// did not open the store: each goes through an engine session of the
/// calling thread, and each cache change is made inside the root's
/// transaction, so threads that write at once all keep their changes.
#[test]
fn threads_write_the_module_cache_and_read_without_a_session() {
    const THREADS: usize = 4;
    const EACH: usize = 100;
    let base = Scratch::new("threads-cache");
    let path = base.join("store");
    let db = Database::open(&path, &config(), OpenMode::CreateNew).unwrap();
    let cache = db.get_cache_root();
    std::thread::scope(|scope| {
        for thread in 0..THREADS {
            let (db, cache) = (&db, cache.clone());
            scope.spawn(move || {
                for n in 0..EACH {
                    let key = format!("module/{thread}/{n:04}");
                    cache.put(key.as_bytes(), key.as_bytes()).unwrap();
                    assert_eq!(
                        cache.get(key.as_bytes()).unwrap().as_deref(),
                        Some(key.as_bytes())
                    );
                    // a read made with no thread session
                    let reader = db.start_read_session_here().unwrap();
                    reader.get_top_root().unwrap();
                }
            });
        }
        for n in 0..EACH {
            let key = format!("module/opener/{n:04}");
            cache.put(key.as_bytes(), b"x").unwrap();
        }
    });
    assert_eq!(cache.sizes().unwrap().len(), (THREADS + 1) * EACH);
}
