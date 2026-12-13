//! The two host functions that write the `events` databases of index
//! threads 1 to 3 on a test chain, `clearEvents` and `putEventsRow`
//! (`psitest/NOTES.md`): for a state that is not made by running its
//! blocks. What they write is read back with `kvGet`, is in the chain's
//! head after `commitState`, and is in the state checksum's `eventsRoots`;
//! what they refuse, and that `kvPut` and `kvRemove` go on refusing these
//! databases.

use psibase::{
    Action, CodeRow, DbId, EventsRoots, GenesisActionData, GenesisService, KvMerkle,
    SignedTransaction, Transaction,
};
use psinode_native::db::{Database, SharedDatabase};
use psinode_native::fork_db::{build_state_checksum, events_rows, SNAPSHOT_EVENTS_DBS};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::io::Read;
use std::process::{Command, Stdio};
use std::rc::Rc;

type Rows = Vec<(Vec<u8>, Vec<u8>)>;

/// A test module, step by step. Its chain is a new one: in `directory`,
/// or a temporary one.
struct Module {
    data: String,
    body: String,
    next: usize,
    step: u32,
}

impl Module {
    fn new(directory: Option<&std::path::Path>) -> Module {
        let mut module = Module {
            data: String::new(),
            body: String::new(),
            next: 1024,
            step: 10,
        };
        module.body = match directory {
            None => "    (local.set $c (call $createChain (i64.const 134217728) (i64.const 134217728) (i64.const 134217728) (i64.const 134217728)))\n".into(),
            Some(directory) => {
                let (path, len) = module.bytes(directory.to_str().unwrap().as_bytes());
                let (sizes, _) = module.bytes(&[0, 0, 0, 8, 0, 0, 0, 0].repeat(4));
                // (create | excl; read | write)
                format!("    (local.set $c (call $openChain (i32.const {path}) (i32.const {len}) (i32.const 5) (i64.const 66) (i32.const {sizes})))\n")
            }
        };
        module
    }

    fn bytes(&mut self, bytes: &[u8]) -> (usize, usize) {
        let at = self.next;
        let text: String = bytes.iter().map(|b| format!("\\{b:02x}")).collect();
        self.data += &format!("  (data (i32.const {at}) \"{text}\")\n");
        self.next += bytes.len() + 16;
        assert!(self.next < 4 * 65536);
        (at, bytes.len())
    }

    /// The chain's first block: a `transact` that does nothing. (A state
    /// is committed on a chain that has a block.)
    fn boot(&mut self) {
        const TRANSACT: &str = r#"(module (memory 1) (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024)) (func (export "called") (param i64 i64 i64 i32 i32)))"#;
        let data = GenesisActionData {
            debug: None,
            memo: String::new(),
            services: vec![GenesisService {
                service: psibase::TRANSACTION_SERVICE,
                flags: CodeRow::IS_PRIVILEGED,
                vmType: 0,
                vmVersion: 1,
                code: wat::parse_str(TRANSACT).unwrap(),
            }],
        };
        let transaction = Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&data),
                ..Default::default()
            }],
            claims: Vec::new(),
        };
        let signed = SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction).unwrap(),
            proofs: Vec::new(),
            subjectiveData: None,
        };
        let (at, len) = self.bytes(&psio::to_pssz(&signed));
        self.start_block();
        self.body += &format!(
            "    (drop (call $pushTransaction (local.get $c) (i32.const {at}) (i32.const {len})))\n    (call $finishBlock (local.get $c))\n"
        );
    }

    fn start_block(&mut self) {
        self.body += "    (call $startBlock (local.get $c) (i64.const 1700000000000000) (i64.const 0) (i32.const 0) (i32.const 0))\n";
    }

    fn commit(&mut self) {
        self.body += "    (call $commitState (local.get $c))\n";
    }

    fn clear(&mut self) {
        self.body += "    (call $clearEvents (local.get $c))\n";
    }

    fn put_row(&mut self, db: u32, key: &[u8], value: &[u8]) {
        self.write("putEventsRow", db, key, value);
    }

    fn kv_put(&mut self, db: u32, key: &[u8], value: &[u8]) {
        self.write("kvPut", db, key, value);
    }

    fn write(&mut self, call: &str, db: u32, key: &[u8], value: &[u8]) {
        let (key, key_len) = self.bytes(key);
        let (value, value_len) = self.bytes(value);
        self.body += &format!(
            "    (call ${call} (local.get $c) (i32.const {db}) (i32.const {key}) (i32.const {key_len}) (i32.const {value}) (i32.const {value_len}))\n"
        );
    }

    fn kv_remove(&mut self, db: u32, key: &[u8]) {
        let (key, len) = self.bytes(key);
        self.body += &format!("    (call $kvRemove (local.get $c) (i32.const {db}) (i32.const {key}) (i32.const {len}))\n");
    }

    /// `kvGet` gives `value` (none: no row), or the module ends with the
    /// number of this step, which is returned.
    fn holds(&mut self, db: DbId, key: &[u8], value: Option<&[u8]>) -> u32 {
        self.step += 1;
        let step = self.step;
        let (key, len) = self.bytes(key);
        let size = value.map_or(-1, |value| value.len() as i64 as i32);
        self.body += &format!(
            "    (if (i32.ne (call $kvGet (local.get $c) (i32.const {}) (i32.const {key}) (i32.const {len})) (i32.const {size})) (then (call $exit (i32.const {step}))))\n",
            db as u32
        );
        if let Some(value) = value {
            let (expected, len) = self.bytes(value);
            self.body += &format!(
                "    (drop (call $getResult (i32.const 131072) (i32.const {len}) (i32.const 0)))\n    (if (call $differ (i32.const 131072) (i32.const {expected}) (i32.const {len})) (then (call $exit (i32.const {step}))))\n"
            );
        }
        step
    }

    fn text(&self) -> String {
        format!(
            r#"(module
  (import "psibase" "createChain" (func $createChain (param i64 i64 i64 i64) (result i32)))
  (import "psibase" "openChain" (func $openChain (param i32 i32 i32 i64 i32) (result i32)))
  (import "psibase" "startBlock" (func $startBlock (param i32 i64 i64 i32 i32)))
  (import "psibase" "finishBlock" (func $finishBlock (param i32)))
  (import "psibase" "pushTransaction" (func $pushTransaction (param i32 i32 i32) (result i32)))
  (import "psibase" "commitState" (func $commitState (param i32)))
  (import "psibase" "clearEvents" (func $clearEvents (param i32)))
  (import "psibase" "putEventsRow" (func $putEventsRow (param i32 i32 i32 i32 i32 i32)))
  (import "psibase" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32)))
  (import "psibase" "kvRemove" (func $kvRemove (param i32 i32 i32 i32)))
  (import "psibase" "kvGet" (func $kvGet (param i32 i32 i32 i32) (result i32)))
  (import "psibase" "getResult" (func $getResult (param i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 4)
{data}
  ;; Whether two runs of bytes differ
  (func $differ (param $a i32) (param $b i32) (param $n i32) (result i32)
    (block $same
      (loop $more
        (br_if $same (i32.eqz (local.get $n)))
        (if (i32.ne (i32.load8_u (local.get $a)) (i32.load8_u (local.get $b))) (then (return (i32.const 1))))
        (local.set $a (i32.add (local.get $a) (i32.const 1)))
        (local.set $b (i32.add (local.get $b) (i32.const 1)))
        (local.set $n (i32.sub (local.get $n) (i32.const 1)))
        (br $more)))
    (i32.const 0))
  (func (export "_start") (local $c i32)
{body}    (call $exit (i32.const 0))))
"#,
            data = self.data,
            body = self.body,
        )
    }

    /// Runs the module in the tester: its exit status and what it wrote to
    /// the standard error.
    fn run(&self, name: &str) -> (i32, String) {
        let path = std::env::temp_dir().join(format!(
            "psitest-events-rows-{}-{name}.wat",
            std::process::id()
        ));
        std::fs::write(&path, self.text()).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_psitest-rs"))
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .env_remove("PSITEST_TIMEOUT")
            .env_remove("PSITEST_DEBUG_MODULE")
            .spawn()
            .expect("psitest-rs starts");
        let mut stderr = String::new();
        child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut stderr)
            .unwrap();
        let status = child.wait().unwrap().code().unwrap_or(-1);
        let _ = std::fs::remove_file(&path);
        (status, stderr)
    }
}

fn directory(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("psitest-events-rows-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The rows of the three databases in the head of the chain a module left
/// in `chain`, and the head's state checksum's `eventsRoots`.
fn left_in(chain: &std::path::Path) -> ([Rows; 3], Option<EventsRoots>) {
    let shared = SharedDatabase::open(
        chain,
        &DatabaseConfig::with_sizes(1 << 27),
        OpenMode::ReadWrite,
    )
    .unwrap();
    let head = shared.get_head();
    let system_context = Rc::new(SystemContext::new(
        shared.clone(),
        WasmCache::new(16, None).unwrap(),
    ));
    let checksum = build_state_checksum(&system_context, &head).unwrap();
    let database = Database::new(shared.clone(), head);
    let _session = database.start_read().unwrap();
    let rows = SNAPSHOT_EVENTS_DBS.map(|db| {
        let mut rows = Rows::new();
        events_rows(&database, db, &[], &mut |key, value| {
            rows.push((key.to_vec(), value.to_vec()));
            Ok(true)
        })
        .unwrap();
        rows
    });
    (rows, checksum.eventsRoots)
}

fn root_of(rows: &Rows) -> psibase::Checksum256 {
    let mut merkle = KvMerkle::new();
    for (key, value) in rows {
        merkle.push(key, value).unwrap();
    }
    merkle.root()
}

/// What each test writes: two rows of thread 1, one of thread 2 (one of
/// its keys is thread 1's too), none of thread 3.
fn written() -> [Rows; 3] {
    [
        vec![
            (b"a key".to_vec(), b"a value".to_vec()),
            (vec![0, 1, 2], Vec::new()),
        ],
        vec![(b"a key".to_vec(), b"another value".to_vec())],
        Vec::new(),
    ]
}

fn put_written(module: &mut Module) {
    for (db, rows) in SNAPSHOT_EVENTS_DBS.into_iter().zip(written()) {
        for (key, value) in rows {
            module.put_row(db as u32, &key, &value);
        }
    }
}

/// `putEventsRow` writes a row of the database it names and of no other;
/// the test reads it back; after `commitState` the rows are in the chain's
/// head, in key order, and the head's state checksum has the root of each
/// of the three databases.
#[test]
fn rows_written_with_put_events_row_are_read_back_and_are_in_the_state_checksum() {
    let dir = directory("put");
    let chain = dir.join("chain");
    let mut module = Module::new(Some(&chain));
    module.boot();
    put_written(&mut module);
    // (a second write of a key replaces its row)
    module.put_row(18, b"a key", b"a first value");
    module.put_row(18, b"a key", b"another value");
    module.holds(DbId::Events1, b"a key", Some(b"a value"));
    module.holds(DbId::Events1, &[0, 1, 2], Some(b""));
    module.holds(DbId::Events2, b"a key", Some(b"another value"));
    module.holds(DbId::Events2, &[0, 1, 2], None);
    module.holds(DbId::Events3, b"a key", None);
    // (not a row of the database beside them)
    module.holds(DbId::WriteOnly, b"a key", None);
    module.commit();
    module.holds(DbId::Events1, b"a key", Some(b"a value"));
    assert_eq!(module.run("put"), (0, String::new()));

    let (rows, roots) = left_in(&chain);
    let mut expected = written();
    expected[0].sort();
    assert_eq!(rows, expected);
    let [events1, events2, events3] = expected.each_ref().map(root_of);
    assert_eq!(
        roots,
        Some(EventsRoots {
            events1,
            events2,
            events3
        })
    );
    assert_ne!(events1, events3);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `clearEvents` leaves the three databases without a row, and the state
/// checksum without `eventsRoots` (as of a chain that never had a row
/// there); rows put after it are the only ones.
#[test]
fn clear_events_leaves_the_three_databases_without_a_row() {
    let dir = directory("clear");
    let chain = dir.join("chain");
    let mut module = Module::new(Some(&chain));
    module.boot();
    put_written(&mut module);
    module.put_row(19, b"third", b"3");
    module.commit();
    module.holds(DbId::Events3, b"third", Some(b"3"));
    module.clear();
    for db in SNAPSHOT_EVENTS_DBS {
        for key in [&b"a key"[..], &[0, 1, 2], b"third"] {
            module.holds(db, key, None);
        }
    }
    module.commit();
    assert_eq!(module.run("clear"), (0, String::new()));
    assert_eq!(
        left_in(&chain),
        ([Rows::new(), Rows::new(), Rows::new()], None)
    );

    // And a chain that is cleared and then given rows has those rows.
    let chain = dir.join("again");
    let mut module = Module::new(Some(&chain));
    module.boot();
    put_written(&mut module);
    module.commit();
    module.clear();
    module.put_row(19, b"third", b"3");
    module.commit();
    assert_eq!(module.run("again"), (0, String::new()));
    let only: Rows = vec![(b"third".to_vec(), b"3".to_vec())];
    let (rows, roots) = left_in(&chain);
    assert_eq!(rows, [Rows::new(), Rows::new(), only.clone()]);
    let empty = root_of(&Rows::new());
    assert_eq!(
        roots,
        Some(EventsRoots {
            events1: empty,
            events2: empty,
            events3: root_of(&only)
        })
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the module's last call is refused with.
fn refused(name: &str, module: Module) -> String {
    let (status, stderr) = module.run(name);
    assert_ne!(status, 0, "{name}: {stderr}");
    stderr
}

/// Neither is called while a block is being built.
#[test]
fn neither_is_called_while_a_block_is_being_built() {
    const TEXT: &str = "may not write this db while building a block";
    let mut module = Module::new(None);
    module.start_block();
    module.clear();
    let stderr = refused("clear-in-block", module);
    assert!(stderr.contains(TEXT), "{stderr}");

    let mut module = Module::new(None);
    module.start_block();
    module.put_row(17, b"k", b"v");
    let stderr = refused("put-in-block", module);
    assert!(stderr.contains(TEXT), "{stderr}");
    // (a database that is not one of the three: the block is named first)
    let mut module = Module::new(None);
    module.start_block();
    module.put_row(1, b"k", b"v");
    let stderr = refused("put-other-in-block", module);
    assert!(stderr.contains(TEXT), "{stderr}");
}

/// `putEventsRow` writes the databases of index threads 1 to 3 only: not
/// `events0` (`writeOnly`, 16), not a database of the state, not a number
/// that is no database.
#[test]
fn put_events_row_writes_no_other_database() {
    for db in [0u32, 1, 2, 16, 20, 255, u32::MAX] {
        let mut module = Module::new(None);
        module.put_row(db, b"k", b"v");
        let stderr = refused(&format!("put-{db}"), module);
        assert!(
            stderr.contains("not the events database of an index thread"),
            "{db}: {stderr}"
        );
    }
}

/// `kvPut` and `kvRemove` go on refusing the three databases, also where
/// the row is one `putEventsRow` wrote.
#[test]
fn kv_put_and_kv_remove_refuse_the_events_databases() {
    const TEXT: &str = "may not write this db, or must use another intrinsic";
    for db in [17u32, 18, 19] {
        let mut module = Module::new(None);
        module.kv_put(db, b"k", b"v");
        let stderr = refused(&format!("kvput-{db}"), module);
        assert!(stderr.contains(TEXT), "{db}: {stderr}");

        let mut module = Module::new(None);
        module.put_row(db, b"k", b"v");
        module.kv_remove(db, b"k");
        let stderr = refused(&format!("kvremove-{db}"), module);
        assert!(stderr.contains(TEXT), "{db}: {stderr}");
    }
}
