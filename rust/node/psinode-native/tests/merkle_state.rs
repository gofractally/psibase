//! The header's `merkleRoot` and what it is of (doc/consensus/provable-state.md),
//! on real block contexts and real fork databases: the header of block N + 1
//! has the root of the entries block N left and of the events it emitted.
//! Here: what services keep and remove with `merkleSet`, what they emit with
//! `merkleEvent`, the leaf the node makes of each account's code row and row
//! of code entries; what a failed transaction leaves (nothing); a node that
//! follows, leaves a fork, is started again, or is brought to a state by
//! state deltas, a delta set or a snapshot.
//!
//! What a header must have is said by this file's own record of what was
//! written ([`check_with`]), with the hash rules of `psibase_provable`, whose
//! own vectors are made by another program. The node's tree is never asked.
//!
//! The leaf of an account's code is in
//! `doc/consensus/vectors/deployment-tree.json`, made here from fixed values:
//!
//! ```sh
//! PSIBASE_WRITE_DEPLOYMENT_TREE_VECTORS=1 cargo test --offline --locked -p psinode-native --test merkle_state the_vectors
//! ```

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, Block, BlockTime, Checksum256, Claim, CodeEntriesRow, CodeEntry,
    CodeRow, DbId, GenesisActionData, GenesisService, SignedBlock, SignedTransaction,
    StateChecksum, StateSignature, Tapos, Transaction,
};
use psibase_provable::{self as rule, Kind, Ordered};
use psinode_native::block_context::BlockContext;
use psinode_native::bucket_set::call_flags;
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase};
use psinode_native::db_mode::DbMode;
use psinode_native::fork_db::{
    build_state_checksum, ForkDb, ForkError, SnapshotPart, SnapshotSender,
};
use psinode_native::state_delta_merge;
use psinode_native::state_deltas::{self, StateDeltas};
use psinode_native::state_tree;
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::TransactionContext;
use psinode_native::vm_engine::WasmCache;
use psinode_native::Error;
use psinode_storage::{DatabaseConfig, OpenMode};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

type Hash = Checksum256;
type Table = BTreeMap<Vec<u8>, Vec<u8>>;

/// The code table (2) and the table of code entries (34), as the first two
/// bytes of a key of the `native` database.
const CODE: [u8; 2] = [0, 2];
const ENTRIES: [u8; 2] = [0, 34];

// ── The leaf of an account's code, from its rows ────────────────────────────

/// What a state holds for one account: the hash, vm type and vm version of
/// its code row, and the entries of its row of code entries in rising
/// order of kind.
#[derive(Clone, Default, Debug, PartialEq)]
struct Rows {
    code: Option<(Hash, u8, u8)>,
    entries: Vec<(u8, Hash)>,
}

/// What is hashed for an account's leaf; `None` for an account that has
/// none: one with no code hash and no row of entries, and a number whose
/// primary is 0, which is no account.
///
/// The hash of the entry of kind 1 (32 zero bytes where there is none), the
/// code hash, the vm type, the vm version (the three zero where the code
/// hash is), then each entry of another kind as its kind and its hash, in
/// rising order.
fn leaf(account: u64, rows: &Rows) -> Option<Vec<u8>> {
    let code = rows.code.filter(|(hash, _, _)| *hash != [0; 32]);
    if account >> 8 == 0 || (code.is_none() && rows.entries.is_empty()) {
        return None;
    }
    let site = rows
        .entries
        .iter()
        .find(|(kind, _)| *kind == 1)
        .map_or([0; 32], |(_, hash)| (*hash).into());
    let (hash, vm_type, vm_version) = code.unwrap_or(([0; 32].into(), 0, 0));
    let mut row = Vec::new();
    row.extend_from_slice(&site);
    row.extend_from_slice(&hash[..]);
    row.extend_from_slice(&[vm_type, vm_version]);
    for (kind, hash) in rows.entries.iter().filter(|(kind, _)| *kind != 1) {
        row.push(*kind);
        row.extend_from_slice(&hash[..]);
    }
    Some(row)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/deployment-tree.json")
}

fn named(account: &str) -> u64 {
    AccountNumber::from_exact(account).unwrap().value
}

/// One account and its rows: a case of the vectors.
struct Form {
    name: &'static str,
    /// The account's name, where the case names it by one.
    account_name: Option<&'static str>,
    account: u64,
    rows: Rows,
}

/// The cases of the vectors, eighteen: ten forms of code row and of row
/// of code entries that the write checks admit, each on an account of
/// its own (not every row they admit: none here has more than three
/// entries); five accounts by number, which part at the lowest bit, at
/// the highest, and in between (256 is the first number that is an
/// account, 257 and 511 its sub-numbers 1 and 255); and the numbers 0, 1
/// and 255, whose primary is 0: no account. Each of those three is given
/// a code row here and has no leaf. (No block and no state delta leaves
/// such a row: the write checks refuse it,
/// `a_code_row_of_no_account_is_refused_at_the_write`. A snapshot's rows
/// are held only by the signed hash of the whole state.)
fn forms() -> Vec<Form> {
    let code =
        |fill: u8, vm_type: u8, vm_version: u8| Some(([fill; 32].into(), vm_type, vm_version));
    let form = |name, account: &'static str, code, entries: &[(u8, u8)]| Form {
        name,
        account_name: Some(account),
        account: named(account),
        rows: Rows {
            code,
            entries: entries
                .iter()
                .map(|(kind, fill)| (*kind, [*fill; 32].into()))
                .collect(),
        },
    };
    let numbered = |name, account: u64, fill: u8| Form {
        name,
        account_name: None,
        account,
        rows: Rows {
            code: code(fill, 0, 1),
            entries: Vec::new(),
        },
    };
    vec![
        form("code row alone", "alice", code(0xa1, 0, 1), &[]),
        form("code row and kind 1", "bob", code(0xb1, 0, 1), &[(1, 0xb2)]),
        form("kind 1 alone", "carol", None, &[(1, 0xc2)]),
        form(
            "code row and kinds 1, 2 and 7",
            "dave",
            code(0xd1, 0, 2),
            &[(1, 0xd2), (2, 0xd3), (7, 0xd4)],
        ),
        form("kind 7 alone", "erin", None, &[(7, 0xe4)]),
        form(
            "code row and kind 7",
            "frank",
            code(0xf1, 7, 9),
            &[(7, 0xf4)],
        ),
        form("kinds 2 and 255", "grace", None, &[(2, 0x23), (255, 0x2f)]),
        form(
            "code row with no hash, and kind 1",
            "heidi",
            Some(([0; 32].into(), 0, 1)),
            &[(1, 0x52)],
        ),
        form("no row", "ivan", None, &[]),
        form(
            "code row with no hash",
            "judy",
            Some(([0; 32].into(), 0, 1)),
            &[],
        ),
        numbered("account 0", 0, 0x0a),
        numbered("account 1", 1, 0x01),
        numbered("account 255", 255, 0x0f),
        numbered("account 256", 0x100, 0x10),
        numbered("account 257", 0x101, 0x11),
        numbered("account 511", 0x1ff, 0x1f),
        numbered("account with the highest bit alone", 1 << 63, 0x80),
        numbered("account of all ones", u64::MAX, 0xff),
    ]
}

fn made() -> Value {
    let leaves: Vec<Value> = forms()
        .iter()
        .map(|form| {
            let row = leaf(form.account, &form.rows);
            // (written out: 50, the kind, the account least significant
            // byte first, no key; 51, the value)
            let path = [&[0x50, 0], &form.account.to_le_bytes()[..]].concat();
            let value = row.as_ref().map(|row| [&[0x51], &row[..]].concat());
            let short = |bytes: &[u8]| hex(&psibase::sha256(bytes)[..20]);
            json!({
                "name": form.name,
                "account": form.account.to_string(),
                "accountName": form.account_name,
                "codeRow": form.rows.code.map(|(hash, vm_type, vm_version)| json!({
                    "codeHash": hex(&hash[..]),
                    "vmType": vm_type,
                    "vmVersion": vm_version,
                })),
                "entries": form.rows.entries.iter().map(|(kind, hash)| json!({
                    "kind": kind,
                    "hash": hex(&hash[..]),
                })).collect::<Vec<_>>(),
                "hasLeaf": row.is_some(),
                "row": row.as_ref().map(|row| hex(row)),
                "path": row.as_ref().map(|_| short(&path)),
                "valueHash": value.map(|value| short(&value)),
            })
        })
        .collect();
    json!({
        "comment": [
            "The leaf of an account's code in the state tree (doc/consensus/provable-state.md).",
            "Made by rust/node/psinode-native/tests/merkle_state.rs from fixed values; that file",
            "says how. Every string of bytes is hex. An account is its number in decimal.",
            "leaves: an account's code row (codeHash, vmType, vmVersion; null: no row) and the",
            "entries of its row of native table 34 (none: no row). hasLeaf false: the account has no",
            "leaf, and row, path and valueHash are null. Otherwise row is the leaf's value, path is",
            "the first 20 bytes of SHA-256( 50, 00, the account number least significant byte first )",
            "and valueHash the first 20 bytes of SHA-256( 51, row ).",
            "An account whose primary is 0 is no account: the numbers 0 to 255 (the primary is the",
            "number with its lowest 8 bits made zero). The cases account 0, account 1 and account",
            "255 are given a code row and have no leaf. No block and no state delta leaves such a",
            "row: a node refuses it where either writes it. A snapshot's rows are held only by the",
            "signed hash of the whole state.",
        ],
        "leaves": leaves,
    })
}

/// The file is what the fixed values give, and has 13 accounts with a leaf,
/// 4 of them with an entry of a kind above 1, and 5 without.
#[test]
fn the_vectors_are_what_the_rule_gives() {
    if std::env::var_os("PSIBASE_WRITE_DEPLOYMENT_TREE_VECTORS").is_some() {
        let mut text = serde_json::to_string_pretty(&made()).unwrap();
        text.push('\n');
        std::fs::write(path(), text).unwrap();
    }
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path()).unwrap()).unwrap();
    assert_eq!(
        file,
        made(),
        "run with PSIBASE_WRITE_DEPLOYMENT_TREE_VECTORS=1"
    );
    let sizes: Vec<_> = file["leaves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| case["row"].as_str().map_or(0, |row| row.len() / 2))
        .collect();
    let of = |from: usize, to: usize| sizes.iter().filter(|n| (from..to).contains(n)).count();
    assert_eq!((of(0, 1), of(66, 67), of(67, 1000)), (5, 9, 4));
}

// ── The chain ───────────────────────────────────────────────────────────────

/// A `transact` that runs the script a transaction carries after the marker
/// `DPL!`. On the `native` database: `01 klen key vlen(2) value` puts a row,
/// `02 klen key` removes one, `04 llen lower ulen upper` removes the rows
/// from `lower` up to `upper`. `05 klen key vlen(2) value` is `merkleSet`,
/// `06 klen key` the same with the length -1, `07 klen key vlen(2) value
/// emitter(8)` is `merkleEvent`, `08 n` fails unless `merkleCount` is n,
/// `09 db` opens a database by its number, `0a 0` asks for a proof, `0b 10`
/// and 16 bytes fails unless they are what `kvGetStorageUsage` begins with,
/// `0c n` unless the last `merkleEvent` gave n, `0d 10 service(8) flags(8)
/// vlen(2) script` calls a service (the same module, which runs the script it
/// is given, marker and all) with these flags. `03` fails, `00` ends. A
/// transaction without the marker (the first block's, `startBlock`) does
/// nothing. An action of sender [`ASKS`] is a query: its arguments are the
/// two last of `merkleProve` but the destination (`vlen(4) klen(4) key value`),
/// and its answer is that of the call.
const TRANSACT: &str = r#"
(module
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "kvRemove" (func $kvRemove (param i32 i32 i32)))
  (import "env" "kvRemoveRange"
    (func $kvRemoveRange (param i32 i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "merkleSet" (func $merkleSet (param i32 i32 i32 i32)))
  (import "env" "merkleEvent" (func $merkleEvent (param i64 i32 i32 i32 i32) (result i32)))
  (import "env" "merkleCount" (func $merkleCount (result i32)))
  (import "env" "merkleProve"
    (func $merkleProve (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "kvGetStorageUsage" (func $usage (param i32 i32) (result i64)))
  (memory (export "memory") 3)
  ;; (the transaction is placed at 1024 for processTransaction)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param $sender i64) (param i64 i64) (param $at i32) (param $size i32)
    (local $key i32) (local $klen i32)
    (if (i64.ne (local.get $sender) (i64.const 65536))
      (then (call $run (local.get $at) (local.get $size)) (return)))
    (local.set $key (i32.add (local.get $at) (i32.const 8)))
    (local.set $klen (i32.load offset=4 align=1 (local.get $at)))
    (call $setRetval (i32.const 65536)
      (i32.wrap_i64 (call $merkleProve (local.get $key) (local.get $klen)
        (i32.add (local.get $key) (local.get $klen)) (i32.load align=1 (local.get $at))
        (i32.const 65536) (i32.const 65536)))))
  (func $run (export "processTransaction") (param $at i32) (param $size i32)
    (local $p i32) (local $end i32) (local $op i32)
    (local $klen i32) (local $vlen i32) (local $v i32) (local $place i32)
    (local.set $end (i32.add (i32.const 1024) (local.get $size)))
    (local.set $p (i32.const 1024))
    (block $found
      (loop $scan
        (if (i32.ge_u (i32.add (local.get $p) (i32.const 4)) (local.get $end)) (then (return)))
        (br_if $found (i32.eq (i32.load align=1 (local.get $p)) (i32.const 0x214c5044)))
        (local.set $p (i32.add (local.get $p) (i32.const 1)))
        (br $scan)))
    (local.set $p (i32.add (local.get $p) (i32.const 4)))
    (loop $ops
      (local.set $op (i32.load8_u (local.get $p)))
      (if (i32.eqz (local.get $op)) (then (return)))
      (if (i32.eq (local.get $op) (i32.const 3)) (then (unreachable)))
      (local.set $klen (i32.load8_u (i32.add (local.get $p) (i32.const 1))))
      (local.set $p (i32.add (local.get $p) (i32.const 2)))
      (if (i32.eq (local.get $op) (i32.const 8))
        (then
          (if (i32.ne (call $merkleCount) (local.get $klen)) (then (unreachable)))
          (br $ops)))
      (if (i32.eq (local.get $op) (i32.const 9))
        (then
          (drop (call $kvOpen (local.get $klen) (i32.const 0) (i32.const 0) (i32.const 3)))
          (br $ops)))
      (if (i32.eq (local.get $op) (i32.const 10))
        (then
          (drop (call $merkleProve (local.get $p) (i32.const 0) (i32.const 0) (i32.const -1)
            (i32.const 65536) (i32.const 65536)))
          (br $ops)))
      (if (i32.eq (local.get $op) (i32.const 12))
        (then
          (if (i32.ne (local.get $place) (local.get $klen)) (then (unreachable)))
          (br $ops)))
      (local.set $v (i32.add (local.get $p) (local.get $klen)))
      (if (i32.eq (local.get $op) (i32.const 11))
        (then
          ;; (the 32 bytes before the script)
          (drop (call $usage (i32.const 992) (i32.const 32)))
          (if (i64.ne (i64.load (i32.const 992)) (i64.load align=1 (local.get $p)))
            (then (unreachable)))
          (if (i64.ne (i64.load (i32.const 1000)) (i64.load offset=8 align=1 (local.get $p)))
            (then (unreachable)))
          (local.set $p (local.get $v))
          (br $ops)))
      (if (i32.eq (local.get $op) (i32.const 2))
        (then
          (call $kvRemove (call $native) (local.get $p) (local.get $klen))
          (local.set $p (local.get $v))
          (br $ops)))
      (if (i32.eq (local.get $op) (i32.const 6))
        (then
          (call $merkleSet (local.get $p) (local.get $klen) (i32.const 0) (i32.const -1))
          (local.set $p (local.get $v))
          (br $ops)))
      (if (i32.eq (local.get $op) (i32.const 4))
        (then
          (local.set $vlen (i32.load8_u (local.get $v)))
          (drop (call $kvRemoveRange (call $native) (local.get $p) (local.get $klen)
            (i32.add (local.get $v) (i32.const 1)) (local.get $vlen)
            (i32.const 0) (i32.const 1024)))
          (local.set $p (i32.add (i32.add (local.get $v) (i32.const 1)) (local.get $vlen)))
          (br $ops)))
      (local.set $vlen (i32.load16_u align=1 (local.get $v)))
      (local.set $v (i32.add (local.get $v) (i32.const 2)))
      (if (i32.eq (local.get $op) (i32.const 1))
        (then
          (drop (call $kvPut (call $native) (local.get $p) (local.get $klen)
            (local.get $v) (local.get $vlen) (i32.const 0)))))
      (if (i32.eq (local.get $op) (i32.const 5))
        (then
          (call $merkleSet (local.get $p) (local.get $klen) (local.get $v) (local.get $vlen))))
      (if (i32.eq (local.get $op) (i32.const 7))
        (then
          (local.set $place (call $merkleEvent
            (i64.load align=1 (i32.add (local.get $v) (local.get $vlen)))
            (local.get $p) (local.get $klen) (local.get $v) (local.get $vlen)))
          (local.set $v (i32.add (local.get $v) (i32.const 8)))))
      (if (i32.eq (local.get $op) (i32.const 13))
        (then
          (drop (call $call (i64.const TRANSACT_ACCOUNT) (i64.load align=1 (local.get $p))
            (i64.const 0) (local.get $v) (local.get $vlen)
            (i64.load offset=8 align=1 (local.get $p)) (i32.const 65536) (i32.const 16)))))
      (local.set $p (i32.add (local.get $v) (local.get $vlen)))
      (br $ops)))
  ;; (the native database, no prefix, to read and to write)
  (func $native (result i32)
    (call $kvOpen (i32.const 2) (i32.const 0) (i32.const 0) (i32.const 3))))
"#;

const ASKS: u64 = 65536;

/// One step of a transaction's script.
#[derive(Clone)]
enum Op {
    Put(Vec<u8>, Vec<u8>),
    Remove(Vec<u8>),
    /// Every row from the first key up to the second, in one call.
    RemoveRange(Vec<u8>, Vec<u8>),
    Set(Vec<u8>, Vec<u8>),
    Unset(Vec<u8>),
    /// The emitter, the key and the value.
    Event(u64, Vec<u8>, Vec<u8>),
    /// Fails unless `merkleCount` is this.
    Count(u8),
    Open(u8),
    /// `merkleProve`, in a transaction.
    Prove,
    /// Fails unless the storage added and removed so far are these.
    Usage(u64, u64),
    /// Fails unless the last event was given this place.
    Place(u8),
    /// The service runs these steps, called with these flags.
    Call(u64, u64, Vec<Op>),
    /// The transaction fails here: what it wrote is undone and it is not
    /// in the block.
    Fail,
}

fn set(key: &str, value: &str) -> Op {
    Op::Set(key.into(), value.into())
}
fn unset(key: &str) -> Op {
    Op::Unset(key.into())
}
fn event(emitter: u64, key: &str, value: &str) -> Op {
    Op::Event(emitter, key.into(), value.into())
}

/// The put of the row that names the service which may give an event another
/// account as its emitter.
fn names(service: u64) -> Op {
    let row = psibase::IndexConfigRow {
        eventRootService: AccountNumber::new(service),
        ..Default::default()
    };
    Op::Put(psio::to_key(&row.key()), psio::to_pssz(&row))
}

fn signed(transaction: Transaction) -> SignedTransaction {
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

fn genesis() -> SignedTransaction {
    genesis_with(CodeRow::IS_PRIVILEGED, &[])
}

/// The first block's transaction: `transact` with these flags, and the same
/// module as the service of each of these numbers, with the flags beside it.
fn genesis_with(flags: u64, more: &[(u64, u64)]) -> SignedTransaction {
    let own = (OWN as i64).to_string();
    let module = wat::parse_str(TRANSACT.replace("TRANSACT_ACCOUNT", &own)).unwrap();
    let service = |account, flags| GenesisService::of_module(account, flags, 1, &module);
    let mut services = vec![service(psibase::TRANSACTION_SERVICE, flags)];
    services.extend(
        more.iter()
            .map(|(n, flags)| service(AccountNumber::new(*n), *flags)),
    );
    let data = GenesisActionData {
        debug: None,
        memo: String::new(),
        services,
    };
    signed(Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            rawData: psio::to_pssz(&data),
            ..Default::default()
        }],
        claims: Vec::new(),
    })
}

/// The bytes of a script: the marker, each step, the end.
fn steps(ops: &[Op]) -> Vec<u8> {
    let mut data = b"DPL!".to_vec();
    let with_key = |data: &mut Vec<u8>, op: u8, key: &[u8]| {
        data.extend_from_slice(&[op, key.len() as u8]);
        data.extend_from_slice(key);
    };
    let with_value = |data: &mut Vec<u8>, op: u8, key: &[u8], value: &[u8]| {
        with_key(data, op, key);
        data.extend_from_slice(&(value.len() as u16).to_le_bytes());
        data.extend_from_slice(value);
    };
    for op in ops {
        match op {
            Op::Put(key, value) => with_value(&mut data, 1, key, value),
            Op::Remove(key) => with_key(&mut data, 2, key),
            Op::RemoveRange(lower, upper) => {
                with_key(&mut data, 4, lower);
                data.push(upper.len() as u8);
                data.extend_from_slice(upper);
            }
            Op::Set(key, value) => with_value(&mut data, 5, key, value),
            Op::Unset(key) => with_key(&mut data, 6, key),
            Op::Event(emitter, key, value) => {
                with_value(&mut data, 7, key, value);
                data.extend_from_slice(&emitter.to_le_bytes());
            }
            Op::Count(n) => data.extend_from_slice(&[8, *n]),
            Op::Open(db) => data.extend_from_slice(&[9, *db]),
            Op::Prove => data.extend_from_slice(&[10, 0]),
            Op::Usage(added, removed) => {
                let both = [added.to_le_bytes(), removed.to_le_bytes()].concat();
                with_key(&mut data, 11, &both);
            }
            Op::Place(n) => data.extend_from_slice(&[12, *n]),
            Op::Call(service, flags, ops) => {
                let how = [service.to_le_bytes(), flags.to_le_bytes()].concat();
                with_value(&mut data, 13, &how, &steps(ops));
            }
            Op::Fail => data.push(3),
        }
    }
    data.push(0);
    data
}

/// A transaction that carries a script; `n` makes it another one.
fn script(n: u32, ops: &[Op]) -> SignedTransaction {
    signed(Transaction {
        tapos: Tapos {
            expiration: psibase::TimePointSec::from_ticks(i64::from(n)),
            ..Default::default()
        },
        actions: vec![Action {
            rawData: steps(ops).into(),
            ..Default::default()
        }],
        claims: Vec::new(),
    })
}

fn time(n: u32) -> BlockTime {
    BlockTime::from_ticks(1_800_000_000 + n)
}

fn code_key(account: u64) -> Vec<u8> {
    psio::to_key(&psibase::code_key(AccountNumber::new(account)))
}

fn entries_key(account: u64) -> Vec<u8> {
    psio::to_key(&psibase::code_entries_key(AccountNumber::new(account)))
}

/// The put of an account's code row.
fn put_code(account: u64, hash: Hash, vm_type: u8, vm_version: u8) -> Op {
    let row = CodeRow {
        codeNum: AccountNumber::new(account),
        flags: 0,
        codeHash: hash,
        vmType: vm_type,
        vmVersion: vm_version,
    };
    Op::Put(psio::to_key(&row.key()), psio::to_pssz(&row))
}

/// The removal of an account's code row.
fn remove_code(account: u64) -> Op {
    Op::Remove(code_key(account))
}

/// The write of an account's row of code entries (native table 34): the
/// put of the row with these entries, or its removal where there are none.
/// The row is one the node's write check admits
/// (`CodeEntriesRow::canonical`).
fn put_entries(account: u64, entries: &[(u8, Hash)]) -> Op {
    let key = entries_key(account);
    if entries.is_empty() {
        return Op::Remove(key);
    }
    let row = CodeEntriesRow {
        account: AccountNumber::new(account),
        entries: entries
            .iter()
            .map(|(kind, hash)| CodeEntry {
                kind: *kind,
                hash: *hash,
            })
            .collect(),
    };
    let value = psio::to_pssz(&row);
    assert_eq!(CodeEntriesRow::canonical(&key, &value), Ok(row));
    Op::Put(key, value)
}

/// A node: a store and a fork database.
struct Node {
    shared: SharedDatabase,
    system_context: Rc<SystemContext>,
    db: ForkDb,
    /// The last field: the folder is removed when the database in it has
    /// been closed.
    scratch: Scratch,
}

fn store(scratch: &Scratch, mode: OpenMode) -> SharedDatabase {
    SharedDatabase::open(
        &scratch.join("node"),
        &DatabaseConfig::with_sizes(1 << 27),
        mode,
    )
    .unwrap()
}

/// Opens the store and starts a fork database on it. `Err`: why the node
/// does not start; the store is closed again.
fn open(
    scratch: &Scratch,
    mode: OpenMode,
) -> Result<(SharedDatabase, Rc<SystemContext>, ForkDb), Error> {
    let shared = store(scratch, mode);
    let system_context = Rc::new(SystemContext::new(
        shared.clone(),
        WasmCache::new(16, None).unwrap(),
    ));
    let mut db = ForkDb::new(system_context.clone())?;
    db.set_term(1);
    Ok((shared, system_context, db))
}

/// A node that is down: its store, closed, and the head it had.
struct Down {
    head: Checksum256,
    scratch: Scratch,
}

impl Down {
    /// Writes the state of the head again with this row put (or removed):
    /// damage done to a node's own state while it is down.
    fn with_row(self, db: DbId, key: &[u8], value: Option<&[u8]>) -> Down {
        let shared = store(&self.scratch, OpenMode::Resize);
        {
            let writer = shared.create_writer();
            let database = Database::new(shared.clone(), shared.get_head());
            let writing = database.start_write(writer.clone()).unwrap();
            match value {
                Some(value) => database.kv_put_raw(db, key, value).unwrap(),
                None => database.kv_remove_raw(db, key).unwrap(),
            }
            let revision = writing.write_revision(&self.head).unwrap();
            shared.set_head(&writer, revision).unwrap();
        }
        drop(shared);
        self
    }

    fn start(self) -> Node {
        let (shared, system_context, db) =
            open(&self.scratch, OpenMode::Resize).expect("the node starts");
        let node = Node {
            shared,
            system_context,
            db,
            scratch: self.scratch,
        };
        assert_eq!(node.head(), self.head, "the node starts at the head it had");
        node
    }
}

/// What a state has of the chain: the rows of `native`, and the entries.
#[derive(PartialEq, Debug)]
struct State {
    native: Table,
    merkle: Table,
}

/// The rows of one database in the state of a store's head.
fn rows_of(shared: &SharedDatabase, db: DbId) -> Table {
    let database = Database::new(shared.clone(), shared.get_head());
    let _reading = database.start_read().unwrap();
    common::scan(&database, db).into_iter().collect()
}

fn state_of(shared: &SharedDatabase) -> State {
    State {
        native: rows_of(shared, DbId::Native),
        merkle: rows_of(shared, DbId::MerkleRows),
    }
}

impl Node {
    fn new(name: &str) -> Node {
        let scratch = Scratch::new(name);
        let (shared, system_context, db) = open(&scratch, OpenMode::CreateNew).unwrap();
        Node {
            shared,
            system_context,
            db,
            scratch,
        }
    }

    fn head(&self) -> Checksum256 {
        *self.db.get_head_state().block_id()
    }

    /// The rows of one database in the state of the head.
    fn rows(&self, db: DbId) -> Table {
        let database = Database::new(self.shared.clone(), self.db.get_head_revision());
        let _reading = database.start_read().unwrap();
        common::scan(&database, db).into_iter().collect()
    }

    fn native(&self) -> Table {
        self.rows(DbId::Native)
    }

    fn state(&self) -> State {
        State {
            native: self.native(),
            merkle: self.rows(DbId::MerkleRows),
        }
    }

    /// Starts the next block (the first one with its transaction).
    fn start(&mut self) {
        self.start_with(genesis())
    }

    fn start_with(&mut self, genesis: SignedTransaction) {
        let head = self.db.get_head_state().block_num();
        let producer: AccountNumber = "prod".parse().unwrap();
        self.db
            .start_block(time(head), producer, 1, if head < 2 { 0 } else { head })
            .unwrap();
        if head < 2 {
            let bc = self.db.get_block_context().unwrap().clone();
            let (trace, result) = bc.push_transaction(genesis, true, true);
            result.unwrap_or_else(|e| panic!("the first block: {e}\n{trace}"));
        }
    }

    fn finish(&mut self) -> SignedBlock {
        let state = self.db.finish_block();
        assert_eq!(
            self.db.store_failed(),
            None,
            "the end of a block does not fail"
        );
        let id = *state.expect("a block").block_id();
        (*self.db.get(&id).unwrap().expect("the block").block).clone()
    }

    /// Produces the next block with these transactions. One whose script
    /// fails, or makes a write the node refuses, is not in the block.
    fn produce(&mut self, transactions: Vec<SignedTransaction>) -> SignedBlock {
        self.start();
        for transaction in transactions {
            let _ = self.db.push_transaction(transaction);
        }
        self.finish()
    }

    /// Produces the next block, offered this one transaction, and what
    /// the transaction failed with: `None` where it is in the block.
    fn produce_one(&mut self, transaction: SignedTransaction) -> (SignedBlock, Option<String>) {
        self.start();
        let bc = self.db.get_block_context().unwrap().clone();
        let (_trace, result) = bc.push_transaction(transaction, true, true);
        let block = self.finish();
        let failed = result.err().map(|e| e.to_string());
        assert_eq!(scripts(&block), usize::from(failed.is_none()));
        (block, failed)
    }

    /// Takes a block from another node. What the fork database made of
    /// it: the id of the new head, if the head moved.
    fn receive(&mut self, block: &SignedBlock) -> Result<Option<Checksum256>, ForkError> {
        self.db
            .insert_block(block.clone())
            .map_err(ForkError::Other)?;
        self.db
            .async_switch_fork(&mut |_, _| Ok(()))
            .map(|head| head.map(|info| info.blockId))
    }

    /// The same of a block that must become the head.
    fn follows(&mut self, block: &SignedBlock, what: &str) {
        let result = self.receive(block);
        assert_eq!(
            result,
            Ok(Some(id_of(block))),
            "{what}: rejected: {:?}; the store failed: {:?}",
            self.db.last_rejected,
            self.db.store_failed()
        );
    }

    /// Stops the node.
    fn stop(self) -> Down {
        let head = self.head();
        let Node {
            shared,
            system_context,
            db,
            scratch,
        } = self;
        drop(db);
        drop(system_context);
        drop(shared);
        Down { head, scratch }
    }
}

/// A query of `transact` on this state: what `merkleProve` answers it for
/// this key and value, or the text it fails with.
fn ask(
    system_context: &Rc<SystemContext>,
    state: ConstRevisionPtr,
    key: &str,
    value: Option<&str>,
) -> Result<(rule::Hash, rule::Proof), String> {
    let mut args = value
        .map_or(u32::MAX, |v| v.len() as u32)
        .to_le_bytes()
        .to_vec();
    args.extend_from_slice(&(key.len() as u32).to_le_bytes());
    args.extend_from_slice(key.as_bytes());
    args.extend_from_slice(value.unwrap_or_default().as_bytes());
    // (a query's run has a writer, for what it may keep on this node alone)
    let writer = system_context.shared_database.create_writer();
    let bc = BlockContext::new(system_context, state, writer, true).unwrap();
    let query = Rc::new(SignedTransaction::default());
    let tc = TransactionContext::new(&bc, query, DbMode::rpc());
    let action = Action {
        sender: AccountNumber::new(ASKS),
        service: psibase::TRANSACTION_SERVICE,
        rawData: args,
        ..Default::default()
    };
    tc.exec_non_trx_action(0, action).map_err(|e| e.what())?;
    let answer: Vec<u8> = tc.take_trace().action_traces[0].raw_retval.clone().into();
    let (events, proof) = answer.split_first_chunk().unwrap();
    Ok((*events, rule::Proof::from_bytes(proof).unwrap()))
}

/// What the answer to [`ask`] shows a verifier that has this header.
fn shows(
    header: &psibase::BlockHeader,
    key: &str,
    value: Option<&str>,
    (events, proof): &(rule::Hash, rule::Proof),
) -> bool {
    rule::state_holds(
        &header.merkleRoot.into(),
        (Kind::Row, OWN, key.as_bytes()),
        value.map(str::as_bytes),
        proof,
        events,
    )
}

fn id_of(block: &SignedBlock) -> Checksum256 {
    psibase::block_id(&block.block.header)
}

/// How many transactions that carry a script a block after the first
/// holds: all but the node's own `startBlock`, which each begins with.
fn scripts(block: &SignedBlock) -> usize {
    block.block.transactions.len() - 1
}

/// What the rows of a state say of each account that has a code row or a
/// row of code entries.
fn accounts(native: &Table) -> BTreeMap<u64, Rows> {
    let mut accounts: BTreeMap<u64, Rows> = BTreeMap::new();
    for (key, value) in native {
        if key.len() != 11 || key[2] != 0 {
            continue;
        }
        let account = u64::from_be_bytes(key[3..].try_into().unwrap());
        if key[..2] == CODE {
            let row: CodeRow = psio::from_pssz(value).unwrap();
            assert_eq!(row.codeNum.value, account);
            accounts.entry(account).or_default().code =
                Some((row.codeHash, row.vmType, row.vmVersion));
        } else if key[..2] == ENTRIES {
            let row = CodeEntriesRow::canonical(key, value).unwrap();
            accounts.entry(account).or_default().entries = row
                .entries
                .iter()
                .map(|entry| (entry.kind, entry.hash))
                .collect();
        }
    }
    accounts
}

thread_local! {
    /// By block: the `merkleRoot` the header of a block after it must have.
    /// One for all the nodes of a test: the state of a block is one.
    static AFTER: RefCell<BTreeMap<Vec<u8>, [u8; 32]>> = RefCell::default();
}

/// The entries `transact` is to have kept after a block, and the events the
/// block emitted, each `(emitter, key, value)`.
#[derive(Default)]
struct Kept {
    entries: BTreeMap<String, String>,
    events: Vec<(u64, String, String)>,
}

const OWN: u64 = psibase::TRANSACTION_SERVICE.value;

/// The leaves of a state: of the code of each account, and of `kept`.
fn leaves(native: &Table, kept: &Kept) -> rule::Leaves {
    let code = accounts(native).into_iter().filter_map(|(account, rows)| {
        let value = leaf(account, &rows)?;
        Some((
            rule::path(Kind::Code, account, &[]),
            rule::value_hash(&value),
        ))
    });
    let own = kept.entries.iter().map(|(key, value)| {
        (
            rule::path(Kind::Row, OWN, key.as_bytes()),
            rule::value_hash(value.as_bytes()),
        )
    });
    code.chain(own).collect()
}

fn event_leaves(kept: &Kept) -> Vec<rule::Hash> {
    kept.events
        .iter()
        .map(|(emitter, key, value)| rule::event(*emitter, key.as_bytes(), value.as_bytes()))
        .collect()
}

fn event_root(kept: &Kept) -> rule::Hash {
    if kept.events.is_empty() {
        rule::EMPTY
    } else {
        Ordered::Events.root(&event_leaves(kept))
    }
}

/// The block that is a node's head, and the state it left: the entries are
/// those of `kept` and of the code of the state's accounts and no other;
/// and the header has the root of what the block BEFORE left, which the
/// check of that block said, on this node or on another. Returns the root
/// the header of the next block must have.
fn check_with(node: &Node, block: &SignedBlock, kept: &Kept, what: &str) -> [u8; 32] {
    assert_eq!(node.head(), id_of(block), "{what}: the block is the head");
    let leaves = leaves(&node.native(), kept);
    let rows: rule::Leaves = node
        .rows(DbId::MerkleRows)
        .into_iter()
        .map(|(key, value)| (key.try_into().unwrap(), value.try_into().unwrap()))
        .collect();
    assert_eq!(rows, leaves, "{what}: the entries");
    let header = &block.block.header;
    let before = if header.blockNum == 2 {
        rule::merkle_root(&rule::root(&Default::default()), &rule::EMPTY)
    } else {
        AFTER
            .with_borrow(|after| after.get(&header.previous[..]).copied())
            .unwrap_or_else(|| panic!("{what}: the block before was not checked"))
    };
    assert_eq!(
        hex(&header.merkleRoot[..]),
        hex(&before),
        "{what}: the header"
    );
    let after = rule::merkle_root(&rule::root(&leaves), &event_root(kept));
    AFTER.with_borrow_mut(|all| {
        let said = all.insert(id_of(block).to_vec(), after);
        assert!(said.is_none_or(|said| said == after), "{what}");
    });
    after
}

fn check(node: &Node, block: &SignedBlock, what: &str) -> [u8; 32] {
    check_with(node, block, &Kept::default(), what)
}

/// WHAT A HEADER COMMITS: the entries and the events of the block BEFORE it.
/// Seven blocks that keep an entry, change it, set one twice, remove one,
/// keep an empty value, set and remove one in one transaction, emit events
/// (one in another account's name) and do nothing; in each block a
/// transaction that fails after the same kinds of writes, which leaves
/// nothing. A node that follows agrees on every block, and so does one that
/// is stopped and started between two. Every key that was ever set is then
/// proven against the next block's header: its value, or that it has none;
/// by the node's tree, and by a query of the service, which is refused what
/// is not so and what only the header after that will prove. The row of the
/// two roots is of the last block before that had events.
#[test]
fn a_header_has_the_root_of_what_the_block_before_kept_and_emitted() {
    let other = named("bob");
    let long = "v".repeat(5000);
    let blocks: Vec<(Vec<Op>, Vec<Op>)> = vec![
        (
            vec![
                Op::Count(0),
                set("a", "1"),
                set("b", "2"),
                Op::Count(2),
                Op::Usage(432, 0),
                names(OWN),
            ],
            vec![set("a", "9"), set("z", "9"), event(OWN, "z", "9")],
        ),
        (
            vec![
                set("a", "3"),
                set("c", ""),
                set("c", ""),
                Op::Count(3),
                Op::Usage(216, 0),
            ],
            vec![unset("b"), unset("a")],
        ),
        (
            vec![
                event(OWN, "e", "1"),
                unset("b"),
                unset("never"),
                Op::Usage(0, 216),
                Op::Place(0),
                event(other, "e", "1"),
                event(OWN, "e", "1"),
                Op::Count(2),
                Op::Place(2),
            ],
            vec![event(OWN, "lost", ""), set("b", "9")],
        ),
        (vec![], vec![]),
        (
            vec![
                set("d", "1"),
                unset("d"),
                set("long", &long),
                set("", "no key"),
            ],
            vec![set("c", "9")],
        ),
        (vec![unset("a"), unset("c")], vec![]),
        (vec![unset("long"), unset(""), event(OWN, "", "")], vec![]),
    ];
    let mut node = Node::new("commits");
    let mut follower = Node::new("commits-follower");
    let mut kept = Kept::default();
    let mut keys = BTreeSet::from(["never".to_string()]);
    let mut n = 0;

    let first = node.produce(vec![]);
    check_with(&node, &first, &kept, "the first block");
    follower.follows(&first, "the first block");
    let mut with_code = leaves(&node.native(), &kept);
    let mut events = vec![];
    let mut proven_roots = None;
    let code = accounts(&node.native());
    let code = leaf(OWN, &code[&OWN]).unwrap();

    for (at, (taken, failing)) in blocks.iter().enumerate() {
        let what = format!("block {}", at + 3);
        kept.events.clear();
        for op in taken {
            match op {
                Op::Set(key, value) => {
                    let text = |bytes: &Vec<u8>| String::from_utf8(bytes.clone()).unwrap();
                    keys.insert(text(key));
                    kept.entries.insert(text(key), text(value));
                }
                Op::Unset(key) => {
                    kept.entries.remove(std::str::from_utf8(key).unwrap());
                }
                Op::Event(emitter, key, value) => kept.events.push((
                    *emitter,
                    String::from_utf8(key.clone()).unwrap(),
                    String::from_utf8(value.clone()).unwrap(),
                )),
                _ => {}
            }
        }
        let mut transactions = vec![];
        for (ops, fails) in [(failing, true), (taken, false), (failing, true)] {
            let mut ops = ops.clone();
            if fails {
                ops.push(Op::Fail);
            }
            n += 1;
            transactions.push(script(n, &ops));
        }
        let block = node.produce(transactions);
        assert_eq!(scripts(&block), 1, "{what}: one of the three is in it");
        check_with(&node, &block, &kept, &what);
        follower.follows(&block, &what);
        check_with(&follower, &block, &kept, &format!("{what}, followed"));
        if at == 2 {
            follower = follower.stop().start();
        }

        // What the block BEFORE left, proven against this block's header
        let header: [u8; 32] = block.block.header.merkleRoot.into();
        let tree = Database::new(node.shared.clone(), node.db.get_head_revision());
        let _reading = tree.start_read().unwrap();
        let event_root = if events.is_empty() {
            rule::EMPTY
        } else {
            Ordered::Events.root(&events)
        };
        let holds = |kind, account, key: &str, value: Option<&[u8]>| {
            let path = rule::path(kind, account, key.as_bytes());
            let proof = state_tree::prove(&tree, &path).unwrap();
            rule::state_holds(
                &header,
                (kind, account, key.as_bytes()),
                value,
                &proof,
                &event_root,
            )
        };
        assert!(holds(Kind::Code, OWN, "", Some(&code)), "{what}: the code");
        assert!(holds(Kind::Code, other, "", None), "{what}: no code");
        for key in &keys {
            let hash = with_code.get(&rule::path(Kind::Row, OWN, key.as_bytes()));
            let value = ["1", "2", "3", "", &long, "no key"]
                .into_iter()
                .find(|value| hash == Some(&rule::value_hash(value.as_bytes())))
                .map(str::as_bytes);
            assert_eq!(value.is_some(), hash.is_some(), "{what}: {key:?}");
            assert!(holds(Kind::Row, OWN, key, value), "{what}: {key:?}");
            assert!(!holds(Kind::Row, OWN, key, Some(b"9")), "{what}: {key:?}");
            assert_eq!(holds(Kind::Row, OWN, key, None), value.is_none());
            assert!(holds(Kind::Row, other, key, None), "{what}: another's");

            let what = format!("{what}: asked for {key:?}");
            let ask = |value: Option<&str>| {
                ask(
                    &node.system_context,
                    node.db.get_head_revision(),
                    key,
                    value,
                )
            };
            let value = value.map(|value| std::str::from_utf8(value).unwrap());
            let answer = ask(value).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert!(shows(&block.block.header, key, value, &answer), "{what}");
            assert_eq!(answer.0, event_root, "{what}");
            let now = kept.entries.get(key).map(|value| &value[..]);
            for asked in [now, Some("8"), None] {
                if asked == value {
                    continue;
                }
                let refused = ask(asked).expect_err(&what);
                let why = if asked == now {
                    state_tree::NEXT_HEADER_PROVES
                } else {
                    state_tree::NOT_THE_VALUE
                };
                assert!(refused.contains(why), "{what}, {asked:?}: {refused}");
            }
        }
        if !events.is_empty() {
            let number = block.block.header.blockNum - 1;
            proven_roots = Some(
                [
                    &number.to_le_bytes()[..],
                    &rule::root(&with_code),
                    &event_root,
                ]
                .concat(),
            );
        }
        assert_eq!(
            node.native().get(&[0, 33, 1][..]),
            proven_roots.as_ref(),
            "{what}"
        );
        with_code = leaves(&node.native(), &kept);
        events = event_leaves(&kept);
    }
    assert!(kept.entries.is_empty(), "every entry was removed again");
    assert!(proven_roots.is_some());

    let (_, failed) = node.produce_one(script(n + 1, &[Op::Prove]));
    let failed = failed.expect("a transaction asked for a proof");
    assert!(failed.contains("for a query only"), "{failed}");
}

/// A TRANSACTION GETS NO PROOF BY A CALL in subjective mode either, which
/// only its producer runs, in the mode of a query.
#[test]
fn a_transactions_subjective_call_gets_no_proof() {
    let carol = named("carol");
    let mut node = Node::new("subjective");
    node.start_with(genesis_with(
        CodeRow::IS_PRIVILEGED,
        &[(carol, CodeRow::ALLOW_SUBJECTIVE_MODE)],
    ));
    node.finish();
    let calls = |ops: &[Op]| Op::Call(carol, call_flags::RUN_MODE_RPC, ops.to_vec());
    let (_, failed) = node.produce_one(script(1, &[calls(&[])]));
    assert_eq!(failed, None, "the call itself is allowed");
    let (_, failed) = node.produce_one(script(2, &[calls(&[Op::Prove])]));
    let failed = failed.expect("a transaction's call was given a proof");
    assert!(failed.contains("for a query only"), "{failed}");
}

/// A SERVICE SPEAKS IN ITS OWN NAME, the privileged one too. Another account
/// is the emitter only where the caller is the one service that
/// `eventRootService` names, from the moment the row is written until it
/// names another. And no service reaches the entries or the tree as a
/// database, the privileged one included.
#[test]
fn a_service_writes_nothing_provable_in_anothers_name() {
    let bob = named("bob");
    for flags in [0, CodeRow::IS_PRIVILEGED] {
        let mut node = Node::new("own-name");
        node.start_with(genesis_with(flags, &[]));
        let first = node.finish();
        check(&node, &first, "the first block");
        let refused = |node: &mut Node, n: u32, ops: &[Op], what: &str| {
            let (block, failed) = node.produce_one(script(n, ops));
            let failed = failed.unwrap_or_else(|| panic!("{flags}, {what}: taken"));
            assert!(failed.contains("in its own name only"), "{what}: {failed}");
            check(node, &block, what);
        };
        let taken = |node: &mut Node, n: u32, ops: &[Op], emitter: u64, what: &str| {
            let (block, failed) = node.produce_one(script(n, ops));
            assert_eq!(failed, None, "{flags}, {what}");
            let kept = Kept {
                events: vec![(emitter, "k".into(), "v".into())],
                ..Default::default()
            };
            check_with(node, &block, &kept, what);
        };
        let for_bob = event(bob, "k", "v");
        refused(&mut node, 1, &[for_bob.clone()], "no service is named");
        taken(&mut node, 2, &[event(OWN, "k", "v")], OWN, "its own");
        if flags == 0 {
            continue;
        }
        // (only a privileged service writes the row)
        let ops = [names(OWN), for_bob.clone()];
        taken(&mut node, 3, &ops, bob, "named in the same transaction");
        taken(
            &mut node,
            4,
            &[for_bob.clone()],
            bob,
            "named in a block before",
        );
        let ops = [names(bob), for_bob.clone()];
        refused(&mut node, 5, &ops, "another is named");
        taken(
            &mut node,
            6,
            &[for_bob.clone()],
            bob,
            "what named bob failed",
        );
        taken(
            &mut node,
            7,
            &[names(bob), event(OWN, "k", "v")],
            OWN,
            "bob is named",
        );
        refused(&mut node, 8, &[for_bob], "bob is named, and did not call");
    }

    // THE SERVICE THAT IS NAMED NEEDS NO PRIVILEGE, and has none here. A
    // service beside it with the flag, and not named, is refused.
    let (carol, dave) = (named("carol"), named("dave"));
    let mut node = Node::new("named-unprivileged");
    node.start_with(genesis_with(
        CodeRow::IS_PRIVILEGED,
        &[(carol, 0), (dave, CodeRow::IS_PRIVILEGED)],
    ));
    let first = node.finish();
    check(&node, &first, "the first block");
    let by = |service: u64| Op::Call(service, 0, vec![event(bob, "k", "v")]);
    let refused = |failed: Option<String>, what: &str| {
        let failed = failed.unwrap_or_else(|| panic!("{what}: taken"));
        assert!(failed.contains("in its own name only"), "{what}: {failed}");
    };
    let (block, failed) = node.produce_one(script(1, &[by(carol)]));
    check(&node, &block, "carol is not named");
    refused(failed, "carol before the row names it");
    let (block, failed) = node.produce_one(script(2, &[names(carol), by(carol)]));
    assert_eq!(failed, None, "carol is named");
    let kept = Kept {
        events: vec![(bob, "k".into(), "v".into())],
        ..Default::default()
    };
    check_with(&node, &block, &kept, "carol is named");
    let (_, failed) = node.produce_one(script(3, &[by(dave)]));
    refused(failed, "dave has the flag and is not named");

    let mut node = Node::new("no-database");
    node.produce(vec![]);
    for db in [DbId::MerkleRows, DbId::MerkleTree] {
        let (_, failed) = node.produce_one(script(db as u32, &[Op::Open(db as u8)]));
        failed.unwrap_or_else(|| panic!("{db:?} was opened"));
    }
    let (_, failed) = node.produce_one(script(9, &[Op::Open(DbId::Native as u8)]));
    assert_eq!(failed, None, "the script opens what may be opened");
}

/// A BLOCK TAKES 10,000 ENTRIES AND NO MORE, whoever's transaction has the
/// last. The transaction that goes past it is undone; the block is whole.
#[test]
fn a_block_takes_ten_thousand_entries_and_no_more() {
    let sets = |from: u32, to: u32| -> Vec<Op> {
        (from..to)
            .map(|i| Op::Set(i.to_le_bytes().to_vec(), vec![1]))
            .collect()
    };
    let mut node = Node::new("limit");
    node.produce(vec![]);
    for (over, in_the_block) in [(0, 2), (1, 1)] {
        let transactions = vec![
            script(1, &sets(0, 6_000)),
            script(2, &sets(6_000, 10_000 + over)),
        ];
        let block = node.produce(transactions);
        assert_eq!(scripts(&block), in_the_block, "{over} over");
        let rows = node.rows(DbId::MerkleRows).len();
        assert_eq!(rows, 10_001, "with the leaf of transact's code");
    }
}

/// A BLOCK OVER A LIMIT IS REFUSED BY WHO IS SENT IT, for the limit and not
/// for what the header says: here a producer's full block whose last
/// transaction was put in the place of a smaller one, under its own hash.
#[test]
fn a_follower_refuses_a_block_over_the_limit() {
    let of = |what: &str, n: usize| match what {
        "entries" => vec![set("k", "v"); n],
        _ => vec![event(OWN, "k", "v"); n],
    };
    for what in ["entries", "events"] {
        let mut source = Node::new("over-source");
        let first = source.produce(vec![]);
        let full = source.produce(vec![
            script(1, &of(what, 6_000)),
            script(2, &of(what, 4_000)),
        ]);
        assert_eq!(scripts(&full), 2, "{what}");
        let mut over = full.clone();
        *over.block.transactions.last_mut().unwrap() = script(2, &of(what, 4_001)).transaction;
        over.block.header.trxHash = psibase::trx_hash(&over.block).unwrap();

        let mut node = Node::new("over-follower");
        node.follows(&first, "the first block");
        let result = node.receive(&over);
        assert!(!matches!(result, Ok(Some(_))), "{what}: taken");
        let why = format!("{:?}", node.db.last_rejected);
        assert!(why.contains("provable"), "{what}: {why}");

        let mut node = Node::new("full-follower");
        node.follows(&first, "the first block");
        node.follows(&full, "a full block");
    }
}

/// A TRANSACTION THE BLOCK HAS NO ROOM FOR WAITS for the next one where it
/// came from the producer's queue; one that no block has room for does not.
/// The same for entries and for events, each under a limit of its own: a
/// block full of the one takes the other.
#[test]
fn a_transaction_a_full_block_has_no_room_for_is_offered_again() {
    let sets = |n: usize| vec![set("k", "v"); n];
    let events = |n: usize| vec![event(OWN, "k", "v"); n];
    let mut node = Node::new("no-room");
    node.produce(vec![]);
    for (what, of, other) in [
        (
            "entries",
            &sets as &dyn Fn(usize) -> Vec<Op>,
            event(OWN, "k", "v"),
        ),
        ("events", &events, set("k", "v")),
    ] {
        node.start();
        let push =
            |node: &mut Node, n: u32, ops: &[Op]| node.db.push_transaction(script(n, ops)).unwrap();
        assert!(push(&mut node, 1, &of(6_000)).is_none());
        let waits = push(&mut node, 2, &of(4_001)).expect(what);
        assert!(push(&mut node, 3, &of(4_000)).is_none());
        assert!(push(&mut node, 4, &[other]).is_none());
        assert_eq!(scripts(&node.finish()), 3, "{what}");
        assert_eq!(scripts(&node.produce(vec![waits])), 1, "{what}: the next");
        // (in a block with no other before it, where it is the one over the limit)
        node.start();
        assert!(push(&mut node, 5, &of(10_001)).is_none(), "{what}: alone");
        assert_eq!(scripts(&node.finish()), 0, "{what}: alone");
    }
}

/// EACH FORM OF CODE ROW AND OF ROW OF CODE ENTRIES GIVES ITS LEAF. Block 3
/// gives every case of the vectors that has an account its rows; block 4
/// removes a code row, a row of entries, and both, and changes the kinds a
/// row has; block 5 puts all back; block 6 removes all. What each leaf must
/// be, [`check`] makes from the rows alone. A node that follows agrees.
#[test]
fn every_form_of_code_row_and_entries_row_gives_its_leaf() {
    let forms = forms();
    let account = |name: &str| forms.iter().find(|form| form.name == name).unwrap().account;
    let mut ops = vec![];
    let mut none = vec![];
    for form in forms.iter().filter(|form| form.account >> 8 != 0) {
        if let Some((hash, vm_type, vm_version)) = form.rows.code {
            ops.push(put_code(form.account, hash, vm_type, vm_version));
        }
        if !form.rows.entries.is_empty() {
            ops.push(put_entries(form.account, &form.rows.entries));
        }
        none.extend([remove_code(form.account), put_entries(form.account, &[])]);
    }
    let some = vec![
        remove_code(account("code row and kind 1")),
        remove_code(account("code row alone")),
        remove_code(account("code row and kind 7")),
        remove_code(account("code row with no hash")),
        put_entries(account("code row and kinds 1, 2 and 7"), &[]),
        put_entries(account("kind 7 alone"), &[]),
        put_entries(account("code row and kind 7"), &[]),
        put_entries(
            account("kind 1 alone"),
            &[(1, [0xc2; 32].into()), (2, [0xc3; 32].into())],
        ),
        put_entries(account("kinds 2 and 255"), &[(1, [0x21; 32].into())]),
    ];
    let mut node = Node::new("forms");
    let mut follower = Node::new("forms-follower");
    let first = node.produce(vec![]);
    let alone = check(&node, &first, "the first block");
    follower.follows(&first, "the first block");
    let mut roots = vec![];
    // (how many leaves: 13 of the cases and the first block's; then three
    // accounts lose theirs)
    for (n, (ops, leaves)) in [(&ops, 14), (&some, 11), (&ops, 14), (&none, 1)]
        .into_iter()
        .enumerate()
    {
        let what = format!("block {}", n + 3);
        let block = node.produce(vec![script(n as u32, ops)]);
        assert_eq!(scripts(&block), 1, "{what}: the rows were taken");
        roots.push(check(&node, &block, &what));
        assert_eq!(node.rows(DbId::MerkleRows).len(), leaves, "{what}");
        follower.follows(&block, &what);
        check(&follower, &block, &what);
    }
    assert_eq!(roots[0], roots[2], "the same rows, the same root");
    assert_eq!(roots[3], alone);
}

/// ROWS PUT BACK, PUT AND REMOVED, AND REMOVED AS A RANGE. A block that puts
/// the rows it finds again, one that removes rows and puts them back, and
/// one that puts and removes rows of an account that had none, leave the
/// root as it was. One `kvRemoveRange` over every row of code entries
/// changes the leaf of each account that had one.
#[test]
fn a_leaf_follows_its_rows_however_a_block_wrote_them() {
    let mut node = Node::new("as-it-was");
    let first = node.produce(vec![]);
    check(&node, &first, "the first block");
    let [alice, bob, carol, dave] = ["alice", "bob", "carol", "dave"].map(named);
    let rows = [
        put_code(alice, [0x11; 32].into(), 0, 1),
        put_entries(alice, &[(1, [0x12; 32].into()), (2, [0x13; 32].into())]),
        put_code(bob, [0x21; 32].into(), 0, 1),
        put_entries(dave, &[(7, [0x47; 32].into())]),
    ];
    let root = {
        let block = node.produce(vec![script(1, &rows)]);
        assert_eq!(scripts(&block), 1);
        check(&node, &block, "three accounts")
    };
    let passing = [
        put_code(carol, [0xc1; 32].into(), 0, 1),
        put_entries(carol, &[(1, [0xc2; 32].into())]),
        remove_code(carol),
        put_entries(carol, &[]),
    ];
    for (what, transactions) in [
        ("put again", vec![script(2, &rows)]),
        (
            "removed and put back",
            vec![
                script(3, &[remove_code(bob), put_entries(dave, &[])]),
                script(4, &[rows[2].clone(), rows[3].clone()]),
            ],
        ),
        ("put and removed", vec![script(5, &passing)]),
        (
            "put, and removed by another",
            vec![script(6, &passing[..2]), script(7, &passing[2..])],
        ),
    ] {
        let taken = transactions.len();
        let block = node.produce(transactions);
        assert_eq!(scripts(&block), taken, "{what}");
        assert_eq!(check(&node, &block, what), root, "{what}");
    }
    let lower = entries_key(0)[..3].to_vec();
    let mut upper = lower.clone();
    upper[2] += 1;
    let block = node.produce(vec![script(8, &[Op::RemoveRange(lower, upper)])]);
    assert_eq!(scripts(&block), 1);
    assert_ne!(check(&node, &block, "the range removed"), root);
    assert_eq!(
        node.rows(DbId::MerkleRows).len(),
        3,
        "alice's and bob's code, and the first block's; dave's is gone"
    );
}

// ── A node that did not run every block ─────────────────────────────────────

/// Two accounts that part at the lowest bit.
const LOW: u64 = 0x1000;
const HIGH: u64 = 0x1001;

/// A chain of the blocks 2 to 8, made by a node that has state deltas: the
/// blocks, the delta of each, what each left, and what of it was kept and
/// emitted (index 0 is block 2).
struct Served {
    blocks: Vec<SignedBlock>,
    deltas: Vec<Vec<u8>>,
    states: Vec<State>,
    kept: Vec<Kept>,
}

/// Each block changes code and entries. Block 4 emits an event, block 6
/// writes nothing, and block 7 changes and removes what came before it.
fn served(name: &str) -> Served {
    let mut producer = with_deltas(name);
    let (alice, bob, carol) = (named("alice"), named("bob"), named("carol"));
    let entries = |of: &[(&str, &str)]| {
        of.iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect::<BTreeMap<_, _>>()
    };
    let writes = [
        (vec![], entries(&[])),
        (
            vec![
                put_code(alice, [0x11; 32].into(), 0, 1),
                put_entries(alice, &[(1, [0x12; 32].into()), (2, [0x13; 32].into())]),
                put_entries(carol, &[(1, [0x31; 32].into())]),
                put_code(LOW, [0x41; 32].into(), 0, 1),
                set("a", "1"),
                set("b", "2"),
            ],
            entries(&[("a", "1"), ("b", "2")]),
        ),
        (
            vec![
                put_code(HIGH, [0x42; 32].into(), 0, 1),
                set("a", "3"),
                set("c", "4"),
                event(OWN, "e", "5"),
            ],
            entries(&[("a", "3"), ("b", "2"), ("c", "4")]),
        ),
        (
            vec![put_entries(carol, &[]), remove_code(LOW), unset("b")],
            entries(&[("a", "3"), ("c", "4")]),
        ),
        (vec![], entries(&[("a", "3"), ("c", "4")])),
        (
            vec![
                put_code(HIGH, [0x43; 32].into(), 0, 1),
                put_code(bob, [0x32; 32].into(), 0, 1),
                set("a", "6"),
                unset("c"),
            ],
            entries(&[("a", "6")]),
        ),
        (
            vec![remove_code(HIGH), set("c", "7")],
            entries(&[("a", "6"), ("c", "7")]),
        ),
    ];
    let mut served = Served {
        blocks: vec![],
        deltas: vec![],
        states: vec![],
        kept: vec![],
    };
    for (n, (ops, entries)) in writes.into_iter().enumerate() {
        let kept = Kept {
            entries,
            events: ops
                .iter()
                .filter(|op| matches!(op, Op::Event(..)))
                .map(|_| (OWN, "e".into(), "5".into()))
                .collect(),
        };
        let transactions = match &ops[..] {
            [] => vec![],
            ops => vec![script(n as u32, ops)],
        };
        let taken = transactions.len();
        let block = producer.produce(transactions);
        let what = format!("the producer's block {}", n + 2);
        assert_eq!(scripts(&block), taken, "{what}");
        check_with(&producer, &block, &kept, &what);
        let made = producer.system_context.state_deltas.borrow().clone();
        let delta = made.unwrap().bytes(&id_of(&block)).unwrap();
        served.deltas.push(delta.expect("the delta"));
        served.states.push(producer.state());
        served.blocks.push(block);
        served.kept.push(kept);
    }
    served
}

/// A node that has state deltas.
fn with_deltas(name: &str) -> Node {
    let node = Node::new(name);
    let deltas = StateDeltas::new(node.shared.share(), None).unwrap();
    *node.system_context.state_deltas.borrow_mut() = Some(Rc::new(deltas));
    node
}

/// Opens a store that was brought to a block by state deltas as a node
/// that has state deltas, kept as files where the join kept them.
fn open_joined(scratch: Scratch) -> Node {
    let shared = store(&scratch, OpenMode::Resize);
    let system_context = Rc::new(SystemContext::new(
        shared.clone(),
        WasmCache::new(16, None).unwrap(),
    ));
    let deltas = StateDeltas::new(
        shared.share(),
        Some(state_deltas::directory_of(&shared.directory())),
    )
    .unwrap();
    *system_context.state_deltas.borrow_mut() = Some(Rc::new(deltas));
    let mut db = match ForkDb::new(system_context.clone()) {
        Ok(db) => db,
        Err(error) => panic!("the node does not start on the state that came: {error}"),
    };
    db.set_term(1);
    Node {
        shared,
        system_context,
        db,
        scratch,
    }
}

/// A node that was brought to `blocks[at]` has the producer's state, and is
/// sent the blocks after it, which it runs on the rows that came.
fn runs_the_blocks_after(mut node: Node, served: &Served, at: usize, what: &str) {
    for i in at..served.blocks.len() {
        let block = &served.blocks[i];
        let what = format!("{what}: block {}", block.block.header.blockNum);
        if i > at {
            node.follows(block, &what);
        }
        check_with(&node, block, &served.kept[i], &what);
        assert!(node.state() == served.states[i], "{what}: the state");
    }
}

fn with_merkle_root(header: &psibase::BlockHeader, root: [u8; 32]) -> psibase::BlockHeader {
    let mut header = header.clone();
    header.merkleRoot = root.into();
    header
}

/// BROUGHT TO BLOCK 6 BY THE DELTAS OF THE BLOCKS 2 TO 6, a node has the
/// producer's rows after each, and runs blocks 7 and 8 on them. A delta
/// under a next header with another root, or with the root of the block
/// before, is refused and leaves the state as it was. Between two deltas a
/// node has the tree of the head's own rows: a query has a proof where that
/// is the one under the head's header (block 6 wrote nothing), and none else.
#[test]
fn a_node_joined_by_state_deltas_ends_the_next_block_with_its_root() {
    const TO: usize = 4;
    let served = served("deltas-served");
    let scratch = Scratch::new("deltas-joined");
    {
        let shared = store(&scratch, OpenMode::CreateNew);
        let system_context = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let writer = shared.create_writer();
        let kept = state_deltas::directory_of(&shared.directory());
        let mut head = None;
        for i in 0..=TO {
            let next = &served.blocks[i + 1].block.header;
            let apply = |next: &psibase::BlockHeader| {
                state_deltas::apply_block_delta(
                    &system_context,
                    &writer,
                    &served.deltas[i],
                    next,
                    Some(&kept),
                )
            };
            let before = state_of(&shared);
            let mut wrong: [u8; 32] = next.merkleRoot.into();
            wrong[31] ^= 1;
            let stale = served.blocks[i].block.header.merkleRoot.into();
            for root in [wrong, stale] {
                if root == <[u8; 32]>::from(next.merkleRoot) {
                    // (block 5 wrote nothing: the root is the same)
                    continue;
                }
                let error = apply(&with_merkle_root(next, root)).err();
                let error = error.expect("a delta under another root").to_string();
                assert!(
                    error.contains("does not have the merkleRoot of the next header"),
                    "{error}"
                );
                assert!(state_of(&shared) == before, "delta {i}: nothing is left");
            }
            let joined = apply(next).unwrap_or_else(|e| panic!("the delta {i}: {e}"));
            assert_eq!(joined.head.blockId, id_of(&served.blocks[i]));
            assert!(state_of(&shared) == served.states[i], "after delta {i}");
            let value = served.kept[i].entries.get("a").map(|value| &value[..]);
            let answer = ask(&system_context, shared.get_head(), "a", value);
            if i == 4 {
                let header = &served.blocks[i].block.header;
                assert!(shows(header, "a", value, &answer.unwrap()), "delta {i}");
            } else {
                let refused = answer.expect_err("a proof under no header");
                assert!(
                    refused.contains(state_tree::NEXT_HEADER_PROVES),
                    "{refused}"
                );
            }
            head = Some(joined.head);
        }
        state_deltas::finish_join(&system_context, &writer, &head.expect("a head")).unwrap();
    }
    runs_the_blocks_after(open_joined(scratch), &served, TO, "joined by deltas");
}

/// THE SAME BY A DELTA SET: the deltas of the blocks 2 to 4 merged to a
/// base, and those of 5 and 6 merged after it, which removes an entry and
/// two leaves of code the base has.
#[test]
fn a_node_joined_by_a_delta_set_ends_the_next_block_with_its_root() {
    const TO: usize = 4;
    let served = served("set-served");
    let of = |blocks: std::ops::RangeInclusive<usize>| -> Vec<&[u8]> {
        served.deltas[blocks].iter().map(Vec::as_slice).collect()
    };
    let base = state_delta_merge::merge(&of(0..=2), true).unwrap();
    let after = state_delta_merge::merge(&of(3..=TO), false).unwrap();
    let scratch = Scratch::new("set-joined");
    {
        let shared = store(&scratch, OpenMode::CreateNew);
        let system_context = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let writer = shared.create_writer();
        let kept = state_deltas::directory_of(&shared.directory());
        let next = &served.blocks[TO + 1].block.header;
        let apply = |next: &psibase::BlockHeader| {
            state_deltas::apply_set_with_head_delta(
                &system_context,
                &writer,
                &[&base, &after],
                served.blocks[TO].block.header.blockNum,
                &state_deltas::HeadDelta {
                    bytes: &served.deltas[TO],
                    next_header: next,
                    store: Some(&kept),
                },
            )
        };
        let error = apply(&with_merkle_root(next, [7; 32])).err();
        let error = error.expect("a set under another root").to_string();
        assert!(
            error.contains("does not have the merkleRoot of the next header"),
            "{error}"
        );
        assert!(state_of(&shared).native.is_empty());
        let joined = apply(next).unwrap_or_else(|e| panic!("the set: {e}"));
        assert_eq!(joined.head.blockId, id_of(&served.blocks[TO]));
        state_deltas::finish_join(&system_context, &writer, &joined.head).unwrap();
    }
    runs_the_blocks_after(open_joined(scratch), &served, TO, "joined by a set");
}

fn a_state_signature() -> StateSignature {
    StateSignature {
        account: "prod".parse().unwrap(),
        claim: Claim::default(),
        rawData: Vec::new(),
    }
}

/// What a node gives of its head to a node that joins by a snapshot.
#[derive(Clone)]
struct Sent {
    /// The block the state is of: the sender's head.
    head: Checksum256,
    /// Each block of its block log from the chain's first, the header
    /// alone.
    headers: Vec<SignedBlock>,
    /// The state of its head, as the sender of a snapshot gives it.
    parts: Vec<SnapshotPart>,
    /// What the producers sign of that state: its checksum, with what
    /// names the state delta of its block.
    hash: StateChecksum,
}

fn sent(source: &Node) -> Sent {
    let head = source.head();
    let headers = (2..=source.db.get_head_state().block_num())
        .map(|number| {
            let stored = source.db.get_block_by_num(number).unwrap();
            let stored = stored.unwrap_or_else(|| panic!("the sender has no block {number}"));
            SignedBlock {
                block: Block::header_only(stored.block.block.header.clone()),
                signature: stored.block.signature.clone(),
                auxConsensusData: stored.block.auxConsensusData.clone(),
            }
        })
        .collect();
    let revision = source.db.get_head_revision();
    let mut sender = SnapshotSender::new(&source.system_context, revision.clone());
    let mut parts = Vec::new();
    while let Some(part) = sender.next().unwrap() {
        parts.push(part);
    }
    let hash = build_state_checksum(&source.system_context, &revision)
        .unwrap()
        .with_head_delta(source.db.head_delta_of(&head).unwrap());
    Sent {
        head,
        headers,
        parts,
        hash,
    }
}

/// A new node is given what was [`sent`], as a node takes it from a peer:
/// the headers through its light check, the parts through the loader, and
/// then the snapshot is applied with the signed checksum and the one
/// producer's signature. The node, and what applying the snapshot gave.
///
/// (The check of the header that ends a change of the producers belongs
/// to the consensus algorithm, above the fork database. Here it answers
/// what the algorithm of this chain answers for a producer that has no
/// key: the block the header commits.)
fn takes(name: &str, sent: &Sent) -> (Node, Result<Option<Checksum256>, ForkError>) {
    takes_on(with_deltas(name), sent)
}

/// [`takes`], by a node that may have blocks already.
fn takes_on(mut node: Node, sent: &Sent) -> (Node, Result<Option<Checksum256>, ForkError>) {
    let mut validator = Box::new(node.db.light_validate().unwrap());
    for header in &sent.headers {
        let number = header.block.header.blockNum;
        if let Err(error) = node.db.push_light_header(
            &mut validator,
            header,
            &psio::to_pssz(header),
            &mut |_, _, info, _| Ok(info.header.commitNum),
        ) {
            panic!("the header of block {number}: {error}");
        }
    }
    let mut loader = node.db.start_snapshot(validator, &sent.head);
    for part in &sent.parts {
        let rows = part
            .rows
            .iter()
            .map(|(key, value)| (key.as_slice(), value.as_slice()));
        node.db
            .add_to_snapshot(
                &mut loader,
                part.db as u32,
                part.low.clone(),
                part.high.clone(),
                rows,
            )
            .unwrap();
    }
    let taken = node
        .db
        .apply_snapshot(loader, &sent.hash, &[a_state_signature()]);
    (node, taken)
}

/// A NODE THAT HAS A STATE AND A TREE IS HELD TO EVERY ROW of a snapshot, as
/// an empty one is. It takes the producers' state, whatever keys changed
/// since its own last block (block 4 after block 3), and goes on. It refuses
/// one with a row more, in a place its own last block did not write, also
/// where no row changed (block 6 after block 5).
#[test]
fn a_node_with_a_state_is_held_to_every_row_of_a_snapshot() {
    let served = served("snapshot-onto-served");
    for (has, at) in [(1, 2), (3, 4)] {
        let having = |name: &str, last: usize| {
            let mut node = with_deltas(&format!("snapshot-{name}-{at}"));
            for block in &served.blocks[..=last] {
                node.follows(block, name);
            }
            // (a snapshot is put on the state of the block that is final here)
            let head = node.db.get_head_state().block_num();
            assert!(node.db.commit(head).unwrap());
            assert_eq!(node.db.commit_index(), head);
            node
        };
        let sent = sent(&having("onto-source", at));
        let (node, taken) = takes_on(having("onto", has), &sent);
        assert_eq!(taken, Ok(Some(id_of(&served.blocks[at]))), "block {at}");
        runs_the_blocks_after(node, &served, at, "a snapshot onto a state");

        let mut planted = sent.clone();
        let mut parts = planted.parts.iter_mut().rev();
        let part = parts.find(|part| part.db == DbId::MerkleRows).unwrap();
        part.rows.push((vec![0xff; 20], vec![7; 20]));
        let (node, taken) = takes_on(having("planted", has), &planted);
        let Err(ForkError::Other(error)) = taken else {
            panic!("a planted row: {taken:?}");
        };
        let error = error.to_string();
        assert!(error.contains("State checksum does not match"), "{error}");
        assert!(node.state() == served.states[has], "its own state stays");
    }
}

/// THE SAME BY A SNAPSHOT of block 4. The entries travel in it and the
/// node's tree does not. What the producers sign of the state names the
/// state root, so the snapshot with one byte of an entry changed is
/// refused, and so is one with an entry left out: the new node is as it
/// was.
#[test]
fn a_node_joined_by_a_snapshot_ends_the_next_block_with_its_root() {
    const AT: usize = 2;
    let served = served("snapshot-served");
    let mut source = with_deltas("snapshot-source");
    for block in &served.blocks[..=AT] {
        source.follows(block, "the source");
    }
    let sent = sent(&source);
    let travelled: Table = sent
        .parts
        .iter()
        .filter(|part| part.db == DbId::MerkleRows)
        .flat_map(|part| part.rows.iter().cloned())
        .collect();
    assert_eq!(travelled, served.states[AT].merkle);
    assert!(sent.parts.iter().all(|part| part.db != DbId::MerkleTree));
    let leaves = leaves(&served.states[AT].native, &served.kept[AT]);
    assert_eq!(sent.hash.stateRoot, rule::root(&leaves));

    let (node, taken) = takes("snapshot-joined", &sent);
    assert_eq!(taken, Ok(Some(id_of(&served.blocks[AT]))), "the snapshot");
    runs_the_blocks_after(node, &served, AT, "joined by a snapshot");

    let changes: [(&str, fn(&mut Vec<(Vec<u8>, Vec<u8>)>)); 2] = [
        ("changed", |rows| rows[1].1[7] ^= 1),
        ("left-out", |rows| {
            rows.pop();
        }),
    ];
    for (name, change) in changes {
        let mut changed = sent.clone();
        let part = changed
            .parts
            .iter_mut()
            .find(|part| part.db == DbId::MerkleRows && part.rows.len() > 2)
            .expect("the entries");
        change(&mut part.rows);
        let (node, taken) = takes(&format!("snapshot-{name}"), &changed);
        let Err(ForkError::Other(error)) = taken else {
            panic!("{name}: {taken:?}");
        };
        assert!(
            error.to_string().contains("State checksum does not match"),
            "{name}: {error}"
        );
        assert!(matches!(error, Error::Other(_)), "{error:?}");
        assert_eq!(node.db.store_failed(), None);
        assert_eq!(node.db.get_head_state().block_num(), 1);
        assert!(node.native().is_empty());
    }
}

/// A NODE THAT LEAVES A FORK for a longer one ends a block there with the
/// root of that fork, and not with one of what the other fork wrote.
#[test]
fn a_node_that_leaves_a_fork_has_the_root_of_the_fork_it_is_on() {
    let kept = |of: &[(&str, &str)]| Kept {
        entries: of
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
        events: vec![],
    };
    let mut a = Node::new("fork-left");
    let mut b = Node::new("fork-taken");
    let mut c = Node::new("fork-follower");
    let first = a.produce(vec![]);
    check(&a, &first, "the first block");
    let third = a.produce(vec![script(1, &[set("x", "1"), set("y", "1")])]);
    check_with(&a, &third, &kept(&[("x", "1"), ("y", "1")]), "block 3");
    for node in [&mut b, &mut c] {
        node.follows(&first, "block 2");
        node.follows(&third, "block 3");
    }
    let left = a.produce(vec![script(2, &[set("x", "2"), unset("y"), set("z", "2")])]);
    check_with(&a, &left, &kept(&[("x", "2"), ("z", "2")]), "the left fork");
    c.follows(&left, "the left fork");

    let on = [
        (vec![set("x", "3")], kept(&[("x", "3"), ("y", "1")])),
        (
            vec![set("w", "3")],
            kept(&[("w", "3"), ("x", "3"), ("y", "1")]),
        ),
        (vec![unset("x")], kept(&[("w", "3"), ("y", "1")])),
    ];
    for (n, (ops, kept)) in on.iter().enumerate() {
        let what = format!("the longer fork's block {}", n + 4);
        let block = b.produce(vec![script(n as u32 + 3, ops)]);
        check_with(&b, &block, kept, &what);
        if n == 0 {
            // (which of two forks of one length is the head is the fork
            // database's choice and is not held here)
            c.receive(&block).unwrap();
        } else {
            c.follows(&block, &what);
            check_with(&c, &block, kept, &what);
        }
    }
    assert_eq!(c.db.store_failed(), None);
}

/// DAMAGE TO THE NODE'S OWN TREE IS THE STORE'S FAILURE, not the block's: a
/// fork of the tree is gone. A node sent the next block takes nothing and
/// rejects nothing. The same node with its tree gone as a whole makes it
/// again from the rows, and takes the block, which writes the same path as the
/// one before, and the one after it.
#[test]
fn a_damaged_tree_is_the_stores_failure_and_judges_no_block() {
    let mut producer = Node::new("damage-producer");
    let first = producer.produce(vec![]);
    let third = producer.produce(vec![script(1, &[set("a", "1"), set("b", "2")])]);
    let fourth = producer.produce(vec![script(2, &[set("a", "3")])]);
    let fifth = producer.produce(vec![script(3, &[set("a", "4")])]);
    let sixth = producer.produce(vec![]);
    let node = |name: &str| {
        let mut node = Node::new(name);
        for block in [&first, &third, &fourth] {
            node.follows(block, name);
        }
        node
    };
    let damaged = node("damage-fork");
    let top = damaged.rows(DbId::MerkleTree)[&state_tree::TOP[..]].clone();
    // (the number of leaves, then the top's link: its bits, how many)
    let fork = [&[2, top[28]], &top[8..28]].concat();
    assert!(damaged.rows(DbId::MerkleTree).contains_key(&fork));
    let mut damaged = damaged
        .stop()
        .with_row(DbId::MerkleTree, &fork, None)
        .start();
    let head = damaged.head();
    let result = damaged.receive(&fifth);
    assert!(result.is_err(), "{result:?}");
    assert_eq!(damaged.db.last_rejected, None);
    assert_eq!(damaged.head(), head);

    let gone = node("damage-top");
    let mut gone = gone
        .stop()
        .with_row(DbId::MerkleTree, &state_tree::TOP, None)
        .start();
    gone.follows(&fifth, "the tree made again");
    gone.follows(&sixth, "the block after it");
}

// ── The numbers that are no account ─────────────────────────────────────────

/// A NUMBER WHOSE PRIMARY IS 0 IS NO ACCOUNT: a transaction that puts a code
/// row or a row of code entries of 0, 1 or 255 fails, and so does a first
/// block with a service of one. The same for 256 is taken and has its leaf.
#[test]
fn a_row_of_no_account_is_refused_where_it_is_written() {
    const CODE_ROW: &str = "CodeRow is of no account: the primary of its account is 0";
    const ENTRIES_ROW: &str =
        "CodeEntriesRow is of an account whose primary is 0, which is no account";
    let mut node = Node::new("no-account");
    let first = node.produce(vec![]);
    let root = check(&node, &first, "the first block");
    let entries = |account: u64| {
        let row = CodeEntriesRow {
            account: AccountNumber::new(account),
            entries: vec![CodeEntry {
                kind: 1,
                hash: [0x12; 32].into(),
            }],
        };
        Op::Put(entries_key(account), psio::to_pssz(&row))
    };
    let mut n = 0;
    for (why, put) in [
        (
            CODE_ROW,
            &(|account| put_code(account, [0x11; 32].into(), 0, 1)) as &dyn Fn(u64) -> Op,
        ),
        (ENTRIES_ROW, &entries),
    ] {
        for account in [0, 1, 255, 256] {
            n += 1;
            let (block, failed) = node.produce_one(script(n, &[put(account)]));
            let after = check(&node, &block, why);
            if account == 256 {
                assert_eq!(failed, None, "256 is an account");
                assert_ne!(after, root);
            } else {
                let failed = failed.unwrap_or_else(|| panic!("{account}: taken"));
                assert!(failed.contains(why), "{account}: {failed}");
            }
        }
    }
    for account in [0, 1, 255, 256] {
        let node = Node::new(&format!("no-account-first-{account}"));
        let producer: AccountNumber = "prod".parse().unwrap();
        let mut node = node;
        node.db.start_block(time(1), producer, 1, 0).unwrap();
        let bc = node.db.get_block_context().unwrap().clone();
        let genesis = genesis_with(CodeRow::IS_PRIVILEGED, &[(account, 0)]);
        let (_trace, result) = bc.push_transaction(genesis, true, true);
        if account == 256 {
            result.unwrap();
            drop(bc);
            let block = node.finish();
            check(&node, &block, "a first block with a service of 256");
            assert_eq!(node.rows(DbId::MerkleRows).len(), 2);
        } else {
            let failed = result.expect_err("the first block was made").to_string();
            let why = "an account whose primary is 0 is no account";
            assert!(failed.contains(why), "{account}: {failed}");
        }
    }
}
