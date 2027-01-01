//! `pushStoredBlock`: a test pushes a block to a chain given the row a
//! block log stores it in (what `kvGetRaw` of the block log returns on
//! another chain). The row goes the way a row of a node's block log does:
//! held to its exact packing (L3 of doc/consensus/header-v2.md), its id
//! the hash of the header's bytes in the row (L2), and run on the head.
//!
//! The rows are of a chain this test makes with the node's library: a
//! genesis block with a `transact` that does nothing, and an empty block.
//! A module then pushes them to a chain of the tester.

use psibase::{
    AccountNumber, Action, Claim, CodeRow, DbId, GenesisActionData, GenesisService,
    SignedTransaction, Transaction,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::{Database, SharedDatabase};
use psinode_native::prover::FixedProver;
use psinode_native::state_deltas::{self, StateDeltas};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::io::Read;
use std::process::{Command, Stdio};
use std::rc::Rc;

const TRANSACT_WAT: &str = r#"
(module
  (memory 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)))
"#;

/// The stored rows of blocks 2 (genesis) and 3 (empty) of a new chain,
/// made as a node makes its blocks: with state deltas, so the header of
/// block 3 names the delta of block 2. And the last block's id with what
/// names its delta.
fn rows_and_last(
    dir: &std::path::Path,
) -> (Vec<Vec<u8>>, psibase::Checksum256, psibase::StateDeltaRef) {
    let shared = SharedDatabase::open(
        &dir.join("source"),
        &DatabaseConfig::with_sizes(1 << 27),
        OpenMode::CreateNew,
    )
    .unwrap();
    let system_context = Rc::new(SystemContext::new(
        shared.clone(),
        WasmCache::new(16, None).unwrap(),
    ));
    let deltas = Rc::new(StateDeltas::new(shared.share(), None).unwrap());
    *system_context.state_deltas.borrow_mut() = Some(deltas.clone());
    let writer = shared.create_writer();
    let mut revision = shared.get_head();
    let mut rows = Vec::new();
    let mut last = None;
    for num in 2u32..=3 {
        let bc =
            BlockContext::new(&system_context, revision.clone(), writer.clone(), true).unwrap();
        bc.make_state_delta(last.map(|(_, reference)| reference))
            .unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        if num == 2 {
            let data = GenesisActionData {
                debug: None,
                memo: String::new(),
                services: vec![GenesisService::of_module(
                    psibase::TRANSACTION_SERVICE,
                    CodeRow::IS_PRIVILEGED,
                    1,
                    &wat::parse_str(TRANSACT_WAT).unwrap(),
                )],
            };
            let transaction = Transaction {
                tapos: Default::default(),
                actions: vec![Action {
                    rawData: psio::to_pssz(&data),
                    ..Default::default()
                }],
                claims: Vec::new(),
            };
            let trx = SignedTransaction {
                transaction: psio::pssz::Nested::new(&transaction).unwrap(),
                proofs: Vec::new(),
                subjectiveData: None,
            };
            let (trace, result) = bc.push_transaction(trx, false, true);
            result.unwrap_or_else(|e| panic!("genesis: {e}\n{trace}"));
        }
        let (next, id) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .unwrap();
        revision = next;
        let db = Database::new(shared.clone(), revision.clone());
        let _session = db.start_read().unwrap();
        let row = db
            .kv_get_raw(DbId::BlockLog, &psio::to_key(&num))
            .unwrap()
            .expect("the block's row");
        assert_eq!(psibase::stored_block_id(&row).unwrap(), id);
        rows.push(row);
        last = Some((id, deltas.reference(&id).unwrap()));
    }
    let (id, reference) = last.unwrap();
    (rows, id, reference)
}

fn rows(dir: &std::path::Path) -> Vec<Vec<u8>> {
    rows_and_last(dir).0
}

fn data(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("\\{b:02x}")).collect()
}

/// A module that makes a chain and pushes the rows in order. After each
/// it reads the id back and holds its first four bytes to the block's
/// number; at the end it reads the last block's row from the chain's own
/// block log and holds its length to the row pushed. Exits 0, or with the
/// number of the step that failed.
fn module(rows: &[Vec<u8>]) -> String {
    module_at(rows, None)
}

/// [`module`] with the chain in a directory (`openChain`, a new one)
/// instead of a temporary one.
fn module_at(rows: &[Vec<u8>], directory: Option<&std::path::Path>) -> String {
    let mut wat = String::from(
        r#"(module
  (import "psibase" "createChain" (func $create (param i64 i64 i64 i64) (result i32)))
  (import "psibase" "openChain" (func $open (param i32 i32 i32 i64 i32) (result i32)))
  (import "psibase" "pushStoredBlock" (func $push (param i32 i32 i32) (result i32)))
  (import "psibase" "kvGet" (func $get (param i32 i32 i32 i32) (result i32)))
  (import "psibase" "getResult" (func $result (param i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 4)
"#,
    );
    let mut at = 1024usize;
    let mut places = Vec::new();
    for row in rows {
        wat.push_str(&format!("  (data (i32.const {at}) \"{}\")\n", data(row)));
        places.push((at, row.len()));
        at += row.len() + 16;
    }
    // the directory's path, and the four sizes of a new database
    let path = directory
        .map(|d| d.to_str().unwrap().as_bytes().to_vec())
        .unwrap_or_default();
    wat.push_str(&format!("  (data (i32.const {at}) \"{}\")\n", data(&path)));
    let (path_at, sizes_at) = (at, at + path.len() + 16);
    wat.push_str(&format!(
        "  (data (i32.const {sizes_at}) \"{}\")\n",
        data(&[0, 0, 0, 8, 0, 0, 0, 0].repeat(4))
    ));
    at = sizes_at + 32;
    assert!(at < 4 * 65536);
    // the key of the last block in the block log: its number, big-endian
    let last = 1 + rows.len() as u32;
    wat.push_str(&format!(
        "  (data (i32.const 64) \"{}\")\n",
        data(&last.to_be_bytes())
    ));
    wat.push_str("  (func (export \"_start\") (local $c i32)\n");
    match directory {
        None => wat.push_str(
            r#"    (local.set $c (call $create (i64.const 134217728) (i64.const 134217728)
                                (i64.const 134217728) (i64.const 134217728)))
"#,
        ),
        // (create | excl; read | write)
        Some(_) => wat.push_str(&format!(
            "    (local.set $c (call $open (i32.const {path_at}) (i32.const {}) (i32.const 5) (i64.const 66) (i32.const {sizes_at})))\n",
            path.len()
        )),
    }
    for (i, (at, len)) in places.iter().enumerate() {
        let num = 2 + i as u32;
        let step = 10 * (i as u32 + 1);
        // the id's first four bytes are the number, most significant first
        let first_word = u32::from_le_bytes(num.to_be_bytes());
        wat.push_str(&format!(
            r#"    (if (i32.ne (call $push (local.get $c) (i32.const {at}) (i32.const {len})) (i32.const 32))
      (then (call $exit (i32.const {step}))))
    (if (i32.ne (call $result (i32.const 128) (i32.const 32) (i32.const 0)) (i32.const 32))
      (then (call $exit (i32.const {}))))
    (if (i32.ne (i32.load (i32.const 128)) (i32.const {first_word}))
      (then (call $exit (i32.const {}))))
"#,
            step + 1,
            step + 2
        ));
    }
    let (_, len) = places.last().copied().unwrap_or((0, 0));
    wat.push_str(&format!(
        r#"    ;; DbId::blockLog is 3
    (if (i32.ne (call $get (local.get $c) (i32.const 3) (i32.const 64) (i32.const 4)) (i32.const {len}))
      (then (call $exit (i32.const 99))))
    (call $exit (i32.const 0))))
"#
    ));
    wat
}

fn psitest(module: &std::path::Path) -> (i32, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_psitestr"))
        .arg(module)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .env_remove("PSITEST_TIMEOUT")
        .env_remove("PSITEST_DEBUG_MODULE")
        .spawn()
        .expect("psitestr starts");
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    (child.wait().unwrap().code().unwrap_or(-1), stderr)
}

#[test]
fn a_test_pushes_blocks_given_their_stored_rows() {
    let dir = std::env::temp_dir().join(format!("psitest-stored-block-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let rows = rows(&dir);
    let run = |name: &str, rows: &[Vec<u8>]| {
        let path = dir.join(name);
        std::fs::write(&path, module(rows)).unwrap();
        psitest(&path)
    };

    // The rows as they are: both blocks are pushed, each id carries its
    // number, and the chain's block log has the last row at its length.
    let (status, stderr) = run("as-stored.wat", &rows);
    assert_eq!((status, stderr.as_str()), (0, ""));

    // The second block first: it does not follow the chain's head.
    let (status, stderr) = run("out-of-order.wat", &rows[1..]);
    assert_eq!(status, 1, "{stderr}");
    // (The first thing it fails: its header names the delta of block 2,
    // and the chain has no block before it.)
    assert!(
        stderr.contains("the header of block 3 names ")
            && stderr.contains(
                "as the state delta of the block before it, and this node made none for block 1"
            ),
        "{stderr}"
    );

    // The first block's header has five places after its fixed members:
    // the last is that of deploymentRoot, which every header a node takes
    // has, and its 32 bytes are the header's last. The row with other
    // bytes where its header is:
    let header = psibase::stored_header_bytes(&rows[0]).unwrap().to_vec();
    let fixed = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
    assert_eq!(fixed, 152 + 4 * 5, "the places of the first block's header");
    assert!(psibase::from_stored(&rows[0])
        .unwrap()
        .header
        .deploymentRoot
        .is_some());
    let row_with = |other: &[u8]| -> Vec<u8> {
        let mut row = vec![1u8];
        row.extend_from_slice(&(other.len() as u32).to_le_bytes());
        row.extend_from_slice(other);
        row.extend_from_slice(&rows[0][5 + header.len()..]);
        row
    };

    // A malformed header (not L3): without the 32 bytes of the root the
    // fifth place holds nothing, and a member that is absent at the end
    // has no place, so no reader takes these bytes as a header (as
    // `fourPlacesFourthEmpty` of the vectors, one member later).
    let malformed = header[..header.len() - 32].to_vec();
    assert!(
        psio::from_pssz::<psibase::BlockHeader>(&malformed).is_err(),
        "no reader takes it"
    );
    let (status, stderr) = run("malformed-header.wat", &[row_with(&malformed)]);
    assert_eq!(status, 1, "{stderr}");
    assert!(
        stderr.contains("not a stored block: its header is not a header"),
        "{stderr}"
    );

    // L3: one more place that holds nothing, a sixth, which no node knows
    // (`sixthEmptyAfterDeploymentRoot` of the vectors is the form). A
    // reader that skips reads it as the first block's header; it is not
    // exactly that header's packing, and the row is refused.
    let mut not_exact = ((fixed + 4) as u32).to_le_bytes().to_vec();
    not_exact.extend_from_slice(&header[4..4 + 152]);
    for at in (4 + 152..4 + fixed).step_by(4) {
        let n = u32::from_le_bytes(header[at..at + 4].try_into().unwrap()) + 4;
        not_exact.extend_from_slice(&n.to_le_bytes());
    }
    not_exact.extend_from_slice(&(header.len() as u32).to_le_bytes());
    not_exact.extend_from_slice(&header[4 + fixed..]);
    let read: psibase::BlockHeader =
        psio::from_pssz(&not_exact).expect("a reader that skips reads it");
    assert_eq!(psio::to_pssz(&read), header, "as the first block's header");
    assert!(psibase::exact_pssz::<psibase::BlockHeader>(&not_exact).is_err());
    let (status, stderr) = run("not-exact.wat", &[row_with(&not_exact)]);
    assert_eq!(status, 1, "{stderr}");
    assert!(
        stderr.contains("not a stored block: its header is not a header"),
        "{stderr}"
    );

    // And so is a row with a byte after its last part.
    let mut trailing = rows[0].clone();
    trailing.push(7);
    let (status, stderr) = run("trailing.wat", &[trailing]);
    assert_eq!(status, 1, "{stderr}");
    assert!(stderr.contains("not a stored block: "), "{stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A chain a test writes to a directory is one a node starts on: the
/// head's entry in the fork database names the head's state delta (what
/// the header of the next block carries), and the delta is in its file
/// beside the database.
#[test]
fn the_head_of_a_chain_a_test_wrote_names_its_state_delta() {
    let dir = std::env::temp_dir().join(format!("psitest-head-delta-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (rows, id, reference) = rows_and_last(&dir);
    assert!(psibase::from_stored(&rows[1])
        .unwrap()
        .header
        .previousDelta
        .is_some());
    let chain = dir.join("chain");
    let path = dir.join("to-a-directory.wat");
    std::fs::write(&path, module_at(&rows, Some(&chain))).unwrap();
    let (status, stderr) = psitest(&path);
    assert_eq!((status, stderr.as_str()), (0, ""));

    let shared = SharedDatabase::open(
        &chain,
        &DatabaseConfig::with_sizes(1 << 27),
        OpenMode::ReadWrite,
    )
    .unwrap();
    let writer = shared.create_writer();
    assert_eq!(shared.get_head().block_id(), Some(&id));
    // (the same block run on the same state: the same delta)
    assert_eq!(
        shared.get_delta_reference(&writer, &id).unwrap(),
        Some(reference)
    );
    let deltas = StateDeltas::new(
        shared.share(),
        Some(state_deltas::directory_of(&shared.directory())),
    )
    .unwrap();
    assert!(
        deltas.has(&id).unwrap(),
        "the delta of the head is in its file"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A module that pushes the rows to a new chain and then: reads what
/// names the delta of the last block (`getDeltaRef`) and holds it to
/// `expected`; asks for a block the chain does not have; commits the
/// state with `other` as the head's reference (`commitStateWithDelta`,
/// `len` bytes of it) and reads that back. Exits 0, or with the number of
/// the step that failed.
fn delta_ref_module(rows: &[Vec<u8>], expected: &[u8], other: &[u8], len: usize) -> String {
    let mut wat = String::from(
        r#"(module
  (import "psibase" "createChain" (func $create (param i64 i64 i64 i64) (result i32)))
  (import "psibase" "pushStoredBlock" (func $push (param i32 i32 i32) (result i32)))
  (import "psibase" "getDeltaRef" (func $ref (param i32 i32) (result i32)))
  (import "psibase" "commitStateWithDelta" (func $commit (param i32 i32 i32)))
  (import "psibase" "getResult" (func $result (param i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 4)
  ;; 128: the id of the last block; 192: what getResult gave; 256: the
  ;; expected reference; 320: the other one; 384: 32 bytes of nothing
"#,
    );
    wat.push_str(&format!(
        "  (data (i32.const 256) \"{}\")\n",
        data(expected)
    ));
    wat.push_str(&format!("  (data (i32.const 320) \"{}\")\n", data(other)));
    let mut at = 1024usize;
    let mut places = Vec::new();
    for row in rows {
        wat.push_str(&format!("  (data (i32.const {at}) \"{}\")\n", data(row)));
        places.push((at, row.len()));
        at += row.len() + 16;
    }
    assert!(at < 4 * 65536);
    wat.push_str(
        r#"  ;; whether the 40 bytes at 192 are the 40 bytes at $p
  (func $same (param $p i32) (result i32) (local $i i32)
    (block $no
      (loop $next
        (br_if $no (i64.ne (i64.load (i32.add (i32.const 192) (local.get $i)))
                           (i64.load (i32.add (local.get $p) (local.get $i)))))
        (local.set $i (i32.add (local.get $i) (i32.const 8)))
        (br_if $next (i32.lt_u (local.get $i) (i32.const 40))))
      (return (i32.const 1)))
    (i32.const 0))
  (func (export "_start") (local $c i32)
    (local.set $c (call $create (i64.const 134217728) (i64.const 134217728)
                                (i64.const 134217728) (i64.const 134217728)))
"#,
    );
    for (i, (at, len)) in places.iter().enumerate() {
        wat.push_str(&format!(
            "    (if (i32.ne (call $push (local.get $c) (i32.const {at}) (i32.const {len})) (i32.const 32)) (then (call $exit (i32.const {}))))\n",
            10 + i
        ));
    }
    wat.push_str(&format!(
        r#"    (drop (call $result (i32.const 128) (i32.const 32) (i32.const 0)))
    ;; the head's reference: 40 bytes, the ones the chain that made the block has
    (if (i32.ne (call $ref (local.get $c) (i32.const 128)) (i32.const 40)) (then (call $exit (i32.const 20))))
    (if (i32.ne (call $result (i32.const 192) (i32.const 40) (i32.const 0)) (i32.const 40)) (then (call $exit (i32.const 21))))
    (if (i32.eqz (call $same (i32.const 256))) (then (call $exit (i32.const 22))))
    ;; a block the chain does not have: no reference, and nothing to read
    (if (i32.ne (call $ref (local.get $c) (i32.const 384)) (i32.const -1)) (then (call $exit (i32.const 30))))
    (if (i32.ne (call $result (i32.const 192) (i32.const 40) (i32.const 0)) (i32.const 0)) (then (call $exit (i32.const 31))))
    ;; the state is committed with another reference for the head
    (call $commit (local.get $c) (i32.const 320) (i32.const {len}))
    (if (i32.ne (call $ref (local.get $c) (i32.const 128)) (i32.const 40)) (then (call $exit (i32.const 40))))
    (drop (call $result (i32.const 192) (i32.const 40) (i32.const 0)))
    (if (i32.eqz (call $same (i32.const 320))) (then (call $exit (i32.const 41))))
    (call $exit (i32.const 0))))
"#
    ));
    wat
}

/// `getDeltaRef` and `commitStateWithDelta`: a test reads what names the
/// state delta of a block from the chain's fork database, and commits a
/// state with a reference for the head (what a tool that loads a
/// snapshot does: doc/consensus/state-deltas.md, section 6a).
#[test]
fn a_test_reads_and_writes_the_reference_of_a_blocks_state_delta() {
    let dir = std::env::temp_dir().join(format!("psitest-delta-ref-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (rows, _, reference) = rows_and_last(&dir);
    // The packed reference: the id, then the size (40 bytes)
    let packed = psio::to_pssz(&reference);
    let mut expected = reference.id.to_vec();
    expected.extend_from_slice(&reference.size.to_le_bytes());
    assert_eq!(packed, expected);
    let other = psio::to_pssz(&psibase::StateDeltaRef {
        id: [0xab; 32].into(),
        size: 0x0102_0304,
    });
    let run = |name: &str, len: usize| {
        let path = dir.join(name);
        std::fs::write(&path, delta_ref_module(&rows, &packed, &other, len)).unwrap();
        psitest(&path)
    };
    let (status, stderr) = run("delta-ref.wat", 40);
    assert_eq!((status, stderr.as_str()), (0, ""));
    // A reference is exactly 40 bytes
    for len in [39, 41, 0] {
        let (status, stderr) = run("delta-ref-length.wat", len);
        assert_eq!(status, 1, "{len}: {stderr}");
        assert!(
            stderr.contains("commitStateWithDelta: a state delta reference is 40 bytes"),
            "{len}: {stderr}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The `state-dump` program (`psinode-difftest/state-dump`, a wasm program
/// a tester runs on a node's directory) writes a row of the block log as
/// the PSSZ of its block, whatever form the row has: the same bytes the
/// node's own dump writes (`psinode --dump-state`).
#[test]
fn the_dump_of_a_block_log_row_is_the_block() {
    let wasm = std::env::var_os("PSINODE_STATE_DUMP_WASM").map_or_else(
        || {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../psinode-difftest/state-dump/target/wasm32-wasip1/release/state-dump.wasm")
        },
        std::path::PathBuf::from,
    );
    if !wasm.exists() {
        assert!(
            std::env::var_os("PSINODE_REQUIRE").is_none_or(|v| v != "1"),
            "PSINODE_REQUIRE=1: {} is not built",
            wasm.display()
        );
        eprintln!("SKIPPED: {} is not built (cargo build --manifest-path psinode-difftest/state-dump/Cargo.toml --target wasm32-wasip1 --release)", wasm.display());
        return;
    }
    let dir = std::env::temp_dir().join(format!("psitest-state-dump-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let rows = rows(&dir);
    let chain = dir.join("chain");
    let path = dir.join("to-a-directory.wat");
    std::fs::write(&path, module_at(&rows, Some(&chain))).unwrap();
    assert_eq!(psitest(&path), (0, String::new()));

    let out = dir.join("block-log.statedump");
    let status = Command::new(env!("CARGO_BIN_EXE_psitestr"))
        .arg(&wasm)
        .arg(&chain)
        .arg(&out)
        .arg("3")
        .stdin(Stdio::null())
        .env_remove("PSITEST_TIMEOUT")
        .env_remove("PSITEST_DEBUG_MODULE")
        .status()
        .unwrap();
    assert!(status.success());
    // magic, version, then: db, key size, key, value size, value
    let bytes = std::fs::read(&out).unwrap();
    let mut dumped = std::collections::BTreeMap::new();
    let mut at = 8;
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    while at < bytes.len() {
        assert_eq!(u32_at(at), 3);
        let key_size = u32_at(at + 4);
        let key = bytes[at + 8..at + 8 + key_size].to_vec();
        at += 8 + key_size;
        let value_size = u32_at(at);
        dumped.insert(key, bytes[at + 4..at + 4 + value_size].to_vec());
        at += 4 + value_size;
    }
    assert_eq!(at, bytes.len());
    assert!(dumped.len() >= rows.len());
    for (key, value) in &dumped {
        let block: psibase::Block =
            psibase::exact_pssz(value).expect("the dump of a block log row is a block");
        assert_eq!(psio::to_key(&block.header.blockNum), *key);
    }
    for row in &rows {
        assert_eq!(row[0], 1, "the pushed row is a stored block");
        let block = psibase::from_stored(row).unwrap();
        let pssz = psio::to_pssz(&block);
        assert_ne!(&pssz, row);
        assert_eq!(
            dumped.get(&psio::to_key(&block.header.blockNum)),
            Some(&pssz),
            "block {}",
            block.header.blockNum
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
