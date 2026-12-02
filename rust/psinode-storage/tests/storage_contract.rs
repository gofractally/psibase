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
        let mut top = w.get_top_root();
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
        assert_eq!(get(&w, &w.get_top_root(), b"stale"), b"<missing>");
    }
    assert!(!temporary.exists(), "temporary directory was not removed");
    assert!(stale.exists(), "temporary cleanup removed another store");
    let db = Database::open(&stale, &config(), OpenMode::ReadWrite).unwrap();
    let w = db.start_write_session();
    assert_eq!(get(&w, &w.get_top_root(), b"stale"), b"must survive");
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
        let mut top = w.get_top_root();
        let roots = [a.clone(), b.clone(), SharedRoot::null()];
        w.upsert_roots(&mut top, b"revision/one", &roots).unwrap();
        w.set_top_root(top.clone()).unwrap();
        put(&w, &mut a, b"a", b"unpublished");
        w.upsert_roots(&mut top, b"revision/two", &roots).unwrap();
        assert!(
            !w.get_into(&w.get_top_root(), b"revision/two", None, None)
                .unwrap(),
            "unpublished metadata escaped"
        );
    }
    {
        let db = Database::open(&path, &config(), OpenMode::ReadWrite).unwrap();
        let w = db.start_write_session();
        let mut roots = Vec::new();
        assert!(w
            .get_into(&w.get_top_root(), b"revision/one", None, Some(&mut roots))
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
            .get_into(&w.get_top_root(), b"revision/one", Some(&mut value), None)
            .unwrap());
        assert!(value.is_empty());
        assert!(!w
            .get_into(&w.get_top_root(), b"revision/two", None, None)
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
        .get_less_than(&r, b"b", Some(&mut key), Some(&mut value), None)
        .unwrap());
    assert_eq!(key, b"a\xff", "strict less-than");
    assert!(
        !w.get_less_than(&r, b"", Some(&mut key), Some(&mut value), None)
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
        .get_greater_equal(&r, b"a", Some(&mut key), Some(&mut value), None)
        .unwrap());
    assert_eq!(key, b"a");
    assert_eq!(value, b"a");
    assert!(w.is_empty(&r, b"a", b"a").unwrap(), "empty half-open range");
    assert!(!w.is_empty(&r, b"a", b"b").unwrap());
    assert!(!w.is_empty(&r, b"", b"").unwrap());
    assert!(w.is_empty(&SharedRoot::null(), b"", b"").unwrap());
    assert!(!w
        .get_greater_equal(&SharedRoot::null(), b"", Some(&mut key), None, None)
        .unwrap());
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
            message(w.get_greater_equal(&other, b"", Some(&mut key), None, None)),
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
        let mut top = w.get_top_root();
        w.upsert_roots(&mut top, b"large-root", &[r]).unwrap();
        w.set_top_root(top).unwrap();
    }
    let reopened = Database::open(&base.join("large"), &config(), OpenMode::ReadOnly).unwrap();
    assert!(reopened.read_only());
    let reader = reopened.start_write_session();
    let mut roots = Vec::new();
    assert!(reader
        .get_into(
            &reader.get_top_root(),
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
        message(reader.set_local_root(root.clone())),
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
        let mut top = w.get_top_root();
        put(&w, &mut top, b"head", b"one");
        w.set_top_root(top.clone()).unwrap();
        let clone = parent.clone_view();
        let cw = clone.start_write_session();
        assert!(clone.owns(&cw) && !parent.owns(&cw) && parent.owns(&w));
        let mut copy = cw.get_top_root();
        put(&cw, &mut copy, b"head", b"clone");
        cw.set_top_root(copy).unwrap();
        let mut local = cw.get_local_root();
        put(&cw, &mut local, b"local", b"clone");
        cw.set_local_root(local).unwrap();
        assert_eq!(
            get(&w, &w.get_top_root(), b"head"),
            b"one",
            "clone published parent root"
        );
        assert_eq!(get(&w, &w.get_local_root(), b"local"), b"<missing>");
        put(&w, &mut top, b"head", b"two");
        w.set_top_root(top).unwrap();
        assert_eq!(
            get(&cw, &cw.get_top_root(), b"head"),
            b"clone",
            "clone observed parent update"
        );
        assert_eq!(get(&cw, &cw.get_local_root(), b"local"), b"clone");
    }
    let db = Database::open(&path, &config(), OpenMode::ReadOnly).unwrap();
    let r = db.start_write_session();
    assert_eq!(
        get(&r, &r.get_top_root(), b"head"),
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
        w.set_local_root(local).unwrap();
        assert_eq!(get(&w, &w.get_top_root(), b"node"), b"<missing>");
        assert_eq!(get(&w, &w.get_top_root(), IDENTITY_KEY), IDENTITY);
    }
    let db = Database::open(&path, &config(), OpenMode::ReadWrite).unwrap();
    let w = db.start_write_session();
    assert_eq!(get(&w, &w.get_local_root(), b"node"), b"local");
    assert_eq!(get(&w, &w.get_top_root(), IDENTITY_KEY), IDENTITY);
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
        assert_eq!(db.clone_view().get_cache_root().sizes().unwrap().len(), 1);
        let w = db.start_write_session();
        assert_eq!(get(&w, &w.get_top_root(), b"other"), b"<missing>");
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
        let mut top = w.get_top_root();
        w.upsert_roots(&mut top, b"rev", &[SharedRoot::null(), tree])
            .unwrap();
        w.set_top_root(top).unwrap();
    }
    let db = Database::open(&path, &config(), OpenMode::ReadOnly).unwrap();
    let r = db.start_read_session();
    let w = db.start_write_session();
    let mut roots = Vec::new();
    assert!(r
        .get_into(&w.get_top_root(), b"rev", None, Some(&mut roots))
        .unwrap());
    assert!(roots[0].is_null());
    assert_eq!(get(&r, &roots[1], b"index/2"), b"two");
    assert_eq!(get(&r, &roots[1], b"index/1"), b"<missing>");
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
        let mut top = w.get_top_root();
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
        assert_eq!(get(&r, &w.get_top_root(), b"key"), b"value");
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
        assert_eq!(get(&w, &w.get_top_root(), IDENTITY_KEY), IDENTITY);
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
        let mut top = w.get_top_root();
        put(&w, &mut top, b"kept", b"yes");
        w.set_top_root(top).unwrap();
    }
    {
        let db = Database::open(&interrupted, &config(), OpenMode::Create).unwrap();
        let w = db.start_write_session();
        assert_eq!(get(&w, &w.get_top_root(), b"kept"), b"yes");
    }
    {
        let db = Database::open(&interrupted, &config(), OpenMode::Trunc).unwrap();
        let w = db.start_write_session();
        assert_eq!(get(&w, &w.get_top_root(), b"kept"), b"<missing>");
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
    // What the C++ configures for a flushed store (checksum_on_commit) the
    // Rust engine refuses; nothing is left behind by the refusal.
    let mut flushed = config();
    flushed.sync = Durability::Flush;
    let refused = Database::open(&base.join("checksummed"), &flushed, OpenMode::CreateNew);
    assert!(
        refused.is_err(),
        "the engine accepted checksum_on_commit: remove allow_sync_without_checksums"
    );
    assert!(!base.join("checksummed").exists());
    for (name, sync) in [("flush", Durability::Flush), ("full", Durability::Full)] {
        let mut cfg = config();
        cfg.sync = sync;
        cfg.allow_sync_without_checksums = true;
        let path = base.join(name);
        {
            let db = Database::open(&path, &cfg, OpenMode::CreateNew).unwrap();
            let w = db.start_write_session();
            let mut top = w.get_top_root();
            put(&w, &mut top, b"key", name.as_bytes());
            w.set_top_root(top).unwrap();
        }
        let db = Database::open(&path, &cfg, OpenMode::ReadWrite).unwrap();
        let w = db.start_write_session();
        assert_eq!(get(&w, &w.get_top_root(), b"key"), name.as_bytes());
    }
}

#[test]
fn a_full_store_refuses_the_write_tells_the_node_and_changes_nothing() {
    use std::cell::RefCell;
    use std::rc::Rc;
    let base = Scratch::new("full");
    let mut cfg = config();
    cfg.max_bytes = 256 << 20;
    cfg.min_free_bytes = 0;
    let db = Database::open(&base.join("db"), &cfg, OpenMode::CreateNew).unwrap();
    let told: Rc<RefCell<Vec<FullInfo>>> = Rc::default();
    let sink = told.clone();
    db.on_full(move |info| sink.borrow_mut().push(info.clone()));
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
    let told = told.borrow();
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
fn a_store_that_was_not_closed_is_refused_and_left_as_it_is() {
    // The C++ engine recovers such a store on a read-write open. The Rust
    // engine has no recovery: both opens are refused, and nothing is touched.
    let base = Scratch::new("unclean");
    let path = base.join("db");
    {
        let db = Database::open(&path, &config(), OpenMode::CreateNew).unwrap();
        let w = db.start_write_session();
        let mut top = w.get_top_root();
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
    let refused = Database::open(&path, &config(), OpenMode::ReadWrite);
    assert!(
        matches!(&refused, Err(Error::Engine(_))),
        "the engine recovered an unclean store: {}",
        message(refused)
    );
    assert_eq!(digest(&path), before, "a refused open changed the store");
}
