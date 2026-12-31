//! The deployment root at the end of a block (gofractally/psibase#3374,
//! doc/consensus/deployment-directory.md), on real block contexts and real
//! fork databases: what the node makes of the code row and the row of
//! code entries of each account a block wrote, what it does when a row of
//! its own tree is damaged, what the end of a block looks at and costs, the
//! order it takes the accounts in, what a node has that was brought to a
//! state by state deltas or by a snapshot, what a node has that left a
//! fork, that the numbers whose primary is 0 are no account, and that a
//! block whose header has no root is not taken.
//!
//! The chain: a first block whose one service is a `transact` with the
//! privilege that puts and removes the rows of the `native` database a
//! transaction names. Every write of a code row and of a row of code
//! entries goes through the node's write checks, as `setcode`'s do on a
//! chain, and is in a transaction of the block, so a second node that is
//! sent the block makes the same writes.
//!
//! What a node must make of a state is said twice here, by code that
//! shares nothing with the node's tree or the library's: `leaf` and `tree`
//! build it from the rows upward, and `walk` reads a tree's rows from the
//! root row down. The file `doc/consensus/vectors/deployment-tree.json` is
//! made from the first, from fixed values:
//!
//! ```sh
//! PSIBASE_WRITE_DEPLOYMENT_TREE_VECTORS=1 cargo test --offline --locked -p psinode-native --test deployment_root the_vectors
//! ```
//!
//! Without the variable the test reads the file, requires it to be what
//! the fixed values give, and holds every case to the rule from the file's
//! bytes alone.

mod common;
use common::Scratch;
use psibase::deployments::{Deployment, Proof};
use psibase::{
    sha256, AccountNumber, Action, Block, BlockTime, Checksum256, Claim, CodeEntriesRow, CodeEntry,
    CodeRow, DbId, GenesisActionData, GenesisService, SignedBlock, SignedTransaction,
    StateChecksum, StateSignature, StatusRow, Tapos, Transaction,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::{Database, SharedDatabase};
use psinode_native::deployments::{work, Proved, Work};
use psinode_native::fork_db::{
    build_state_checksum, ForkDb, ForkError, SnapshotPart, SnapshotSender,
};
use psinode_native::state_delta::{self, Record};
use psinode_native::state_delta_merge;
use psinode_native::state_deltas::{self, StateDeltas};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_native::Error;
use psinode_storage::layout::{self, BlockPart};
use psinode_storage::{DatabaseConfig, OpenMode};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::rc::Rc;

type Hash = Checksum256;
type Table = BTreeMap<Vec<u8>, Vec<u8>>;

/// The code table (2), the tree's table (33) and the table of code entries
/// (34), as the first two bytes of a key of the `native` database.
const CODE: [u8; 2] = [0, 2];
const TREE: [u8; 2] = [0, 33];
const ENTRIES: [u8; 2] = [0, 34];

// ── The rule, from the rows upward ──────────────────────────────────────────

/// What a state holds for one account: the hash, vm type and vm version of
/// its code row, and the entries of its row of code entries in rising
/// order of kind.
#[derive(Clone, Default, Debug, PartialEq)]
struct Rows {
    code: Option<(Hash, u8, u8)>,
    entries: Vec<(u8, Hash)>,
}

/// An account's leaf, as (what is hashed, the leaf's row); `None` for an
/// account that has no leaf: one with no code hash and no row of entries.
/// And `None` for a number whose primary is 0, whatever rows it is given:
/// the numbers 0 to 255 are no account ([`leaf_of_any_number`] is the leaf
/// without that rule).
fn leaf(account: u64, rows: &Rows) -> Option<(Vec<u8>, Vec<u8>)> {
    if account >> 8 == 0 {
        return None;
    }
    leaf_of_any_number(account, rows)
}

/// What [`leaf`] is for an account, asked of any number.
///
/// The row: the hash of the entry of kind 1 (32 zero bytes where there is
/// none), the code hash, the vm type, the vm version (the three zero where
/// the code hash is), then each entry of another kind as its kind and its
/// hash, in rising order. What is hashed: `40`, the account number least
/// significant byte first, the row.
fn leaf_of_any_number(account: u64, rows: &Rows) -> Option<(Vec<u8>, Vec<u8>)> {
    let code = rows.code.filter(|(hash, _, _)| *hash != [0; 32]);
    if code.is_none() && rows.entries.is_empty() {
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
    let mut hashed = vec![0x40];
    hashed.extend_from_slice(&account.to_le_bytes());
    hashed.extend_from_slice(&row);
    Some((hashed, row))
}

/// The key of a node of the tree: `0021` `01`, the number of bits of the
/// prefix, the prefix most significant byte first (a leaf: 64 bits, the
/// account number).
fn node_key(len: u8, prefix: u64) -> Vec<u8> {
    let mut key = vec![TREE[0], TREE[1], 1, len];
    key.extend_from_slice(&prefix.to_be_bytes());
    key
}

/// What names a node where its parent, or the root row, holds it: the
/// prefix, its length in bits, the node's hash. 41 bytes.
fn link(prefix: u64, len: u8, hash: &Hash) -> Vec<u8> {
    let mut link = prefix.to_be_bytes().to_vec();
    link.push(len);
    link.extend_from_slice(&hash[..]);
    link
}

struct Tree {
    root: Hash,
    rows: Table,
}

/// The tree of these leaves (by account: the leaf's hash and its row): its
/// root and every row of table 33. No leaf: the root is the hash of `42`
/// and there is no row. One leaf: the root is its hash. Otherwise the
/// leaves part at the highest bit in which two of their accounts differ:
/// those with the bit clear to the left, and the node's hash is of `41`,
/// the bit (0 the least significant), the left hash, the right hash.
fn tree(leaves: &BTreeMap<u64, (Hash, Vec<u8>)>) -> Tree {
    fn node(leaves: &[(u64, Hash)], rows: &mut Table) -> (u64, u8, Hash) {
        let (first, last) = (leaves[0].0, leaves[leaves.len() - 1].0);
        if leaves.len() == 1 {
            return (first, 64, leaves[0].1);
        }
        let len = (first ^ last).leading_zeros() as u8;
        let bit = 63 - len;
        let right = leaves.partition_point(|(account, _)| (account >> bit) & 1 == 0);
        let (l, r) = (node(&leaves[..right], rows), node(&leaves[right..], rows));
        let mut hashed = vec![0x41, bit];
        hashed.extend_from_slice(&l.2[..]);
        hashed.extend_from_slice(&r.2[..]);
        let hash = sha256(&hashed);
        let prefix = if len == 0 {
            0
        } else {
            first >> (64 - len) << (64 - len)
        };
        let mut row = link(l.0, l.1, &l.2);
        row.extend_from_slice(&link(r.0, r.1, &r.2));
        rows.insert(node_key(len, prefix), row);
        (prefix, len, hash)
    }
    let mut rows = Table::new();
    if leaves.is_empty() {
        return Tree {
            root: sha256(&[0x42]),
            rows,
        };
    }
    for (account, (_, row)) in leaves {
        rows.insert(node_key(64, *account), row.clone());
    }
    let hashes: Vec<(u64, Hash)> = leaves.iter().map(|(a, (hash, _))| (*a, *hash)).collect();
    let (prefix, len, root) = node(&hashes, &mut rows);
    rows.insert(vec![TREE[0], TREE[1], 0], link(prefix, len, &root));
    Tree { root, rows }
}

// ── The rule, from the root row down ────────────────────────────────────────

/// The root of the tree these rows of table 33 are, read from the root row
/// down. It fails on a row that is not there, on one that does not hash to
/// what names it, and on one that nothing names.
fn walk(rows: &Table) -> Hash {
    fn visit(rows: &Table, link: &[u8], seen: &mut usize) -> Hash {
        assert_eq!(link.len(), 41, "a link is 41 bytes");
        let prefix = u64::from_be_bytes(link[..8].try_into().unwrap());
        let len = link[8];
        let named: Hash = link[9..].try_into().unwrap();
        let row = rows
            .get(&node_key(len, prefix))
            .unwrap_or_else(|| panic!("no row for the node {len} {prefix:016x}"));
        *seen += 1;
        let hashed = if len == 64 {
            let mut hashed = vec![0x40];
            hashed.extend_from_slice(&prefix.to_le_bytes());
            hashed.extend_from_slice(row);
            hashed
        } else {
            assert_eq!(row.len(), 82, "a fork's row is two links");
            let mut hashed = vec![0x41, 63 - len];
            hashed.extend_from_slice(&visit(rows, &row[..41], seen)[..]);
            hashed.extend_from_slice(&visit(rows, &row[41..], seen)[..]);
            hashed
        };
        assert_eq!(
            hex(&sha256(&hashed)[..]),
            hex(&named[..]),
            "the node {len} {prefix:016x} is not what names it"
        );
        named
    }
    let Some(root) = rows.get(&[TREE[0], TREE[1], 0][..]) else {
        assert!(rows.is_empty(), "rows without a root row");
        return sha256(&[0x42]);
    };
    let mut seen = 1;
    let hash = visit(rows, root, &mut seen);
    assert_eq!(seen, rows.len(), "a row that nothing names");
    hash
}

// ── The vectors ─────────────────────────────────────────────────────────────

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "odd hex length");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/deployment-tree.json")
}

/// One account and its rows: a case of the vectors.
struct Form {
    name: &'static str,
    /// The account's name, where the case names it by one.
    account_name: Option<&'static str>,
    account: u64,
    rows: Rows,
}

fn named(account: &str) -> u64 {
    AccountNumber::from_exact(account).unwrap().value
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

/// The trees of the vectors: the cases whose leaves each is of.
fn trees() -> Vec<(&'static str, Vec<&'static str>)> {
    let present: Vec<&'static str> = forms()
        .iter()
        .filter(|form| leaf(form.account, &form.rows).is_some())
        .map(|form| form.name)
        .collect();
    vec![
        ("no leaf", vec![]),
        ("one leaf", vec!["account 256"]),
        (
            "two that part at the lowest bit",
            vec!["account 256", "account 257"],
        ),
        (
            "two that part at the highest bit",
            vec!["account 256", "account with the highest bit alone"],
        ),
        (
            "the five by number",
            vec![
                "account 256",
                "account 257",
                "account 511",
                "account with the highest bit alone",
                "account of all ones",
            ],
        ),
        ("every case that has a leaf", present),
    ]
}

fn made() -> Value {
    let forms = forms();
    let leaves: Vec<Value> = forms
        .iter()
        .map(|form| {
            let made = leaf(form.account, &form.rows);
            let part = |part: fn(&(Vec<u8>, Vec<u8>)) -> Vec<u8>| {
                made.as_ref().map(|leaf| hex(&part(leaf)))
            };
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
                "hasLeaf": made.is_some(),
                "hashed": part(|leaf| leaf.0.clone()),
                "hash": part(|leaf| sha256(&leaf.0).to_vec()),
                "key": made.as_ref().map(|_| hex(&node_key(64, form.account))),
                "row": part(|leaf| leaf.1.clone()),
            })
        })
        .collect();
    let trees: Vec<Value> = trees()
        .into_iter()
        .map(|(name, of)| {
            let chosen: BTreeMap<u64, (Hash, Vec<u8>)> = of
                .iter()
                .map(|name| {
                    let form = forms.iter().find(|form| form.name == *name).unwrap();
                    let (hashed, row) = leaf(form.account, &form.rows).unwrap();
                    (form.account, (sha256(&hashed), row))
                })
                .collect();
            let tree = tree(&chosen);
            json!({
                "name": name,
                "leaves": of,
                "root": hex(&tree.root[..]),
                "rows": tree.rows.iter().map(|(key, value)| json!({
                    "key": hex(key),
                    "value": hex(value),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "comment": [
            "The deployment tree (gofractally/psibase#3374, doc/consensus/deployment-directory.md).",
            "Made by rust/node/psinode-native/tests/deployment_root.rs from fixed values; that file",
            "says how. Every string of bytes is hex. An account is its number in decimal.",
            "leaves: an account's code row (codeHash, vmType, vmVersion; null: no row) and the",
            "entries of its row of native table 34 (none: no row). hasLeaf false: the account has no",
            "leaf, and hashed, hash, key and row are null. Otherwise row is the leaf's row of native",
            "table 33 under key, hashed is 40, the account number least significant byte first, and",
            "the row, and hash is the SHA-256 of hashed.",
            "An account whose primary is 0 is no account: the numbers 0 to 255 (the primary is the",
            "number with its lowest 8 bits made zero). The cases account 0, account 1 and account",
            "255 are given a code row and have no leaf. No block and no state delta leaves such a",
            "row: a node refuses it where either writes it. A snapshot's rows are held only by the",
            "signed hash of the whole state.",
            "trees: the tree of the leaves of the cases named: the root a block header carries and",
            "every row of native table 33, in key order.",
        ],
        "empty": hex(&sha256(&[0x42])[..]),
        "leaves": leaves,
        "trees": trees,
    })
}

fn vectors() -> Value {
    serde_json::from_str(&std::fs::read_to_string(path()).unwrap()).unwrap()
}

/// The leaves of the file: by account, the leaf's hash and its row, or
/// `None` for an account that has no leaf.
fn file_leaves(file: &Value) -> BTreeMap<u64, Option<(Hash, Vec<u8>)>> {
    file["leaves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| {
            let account: u64 = case["account"].as_str().unwrap().parse().unwrap();
            let leaf = case["hasLeaf"].as_bool().unwrap().then(|| {
                let hash: Hash = unhex(case["hash"].as_str().unwrap()).try_into().unwrap();
                (hash, unhex(case["row"].as_str().unwrap()))
            });
            (account, leaf)
        })
        .collect()
}

#[test]
fn the_vectors_are_what_the_rule_gives() {
    if std::env::var_os("PSIBASE_WRITE_DEPLOYMENT_TREE_VECTORS").is_some() {
        let mut text = serde_json::to_string_pretty(&made()).unwrap();
        text.push('\n');
        std::fs::write(path(), text).unwrap();
    }
    let file = vectors();
    assert_eq!(
        file,
        made(),
        "run with PSIBASE_WRITE_DEPLOYMENT_TREE_VECTORS=1"
    );

    // From the file's bytes alone.
    let text = |case: &Value, name: &str| case[name].as_str().map(unhex);
    let mut with_leaf = 0;
    let mut further = 0;
    let mut no_account = Vec::new();
    for case in file["leaves"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let account: u64 = case["account"].as_str().unwrap().parse().unwrap();
        if let Some(account_name) = case["accountName"].as_str() {
            assert_eq!(named(account_name), account, "{name}");
        }
        let entries = case["entries"].as_array().unwrap();
        let hash_of_code = case["codeRow"]["codeHash"].as_str().map(unhex);
        let has_rows = hash_of_code.is_some_and(|hash| hash != [0; 32]) || !entries.is_empty();
        // (the primary: the number with its lowest 8 bits made zero)
        let has_leaf = account >> 8 != 0 && has_rows;
        assert_eq!(case["hasLeaf"].as_bool().unwrap(), has_leaf, "{name}");
        if account >> 8 == 0 {
            assert!(has_rows, "{name}: it is the number that leaves it no leaf");
            no_account.push(account);
        }
        if !has_leaf {
            for part in ["hashed", "hash", "key", "row"] {
                assert!(case[part].is_null(), "{name}: {part}");
            }
            continue;
        }
        with_leaf += 1;
        let (hashed, row) = (text(case, "hashed").unwrap(), text(case, "row").unwrap());
        assert_eq!(text(case, "hash").unwrap(), sha256(&hashed)[..], "{name}");
        let mut expected = vec![0x40];
        expected.extend_from_slice(&account.to_le_bytes());
        expected.extend_from_slice(&row);
        assert_eq!(hashed, expected, "{name}");
        assert_eq!(text(case, "key").unwrap(), node_key(64, account), "{name}");
        // The row: 66 bytes and 33 more for each entry of a kind above 1.
        let others = entries
            .iter()
            .filter(|entry| entry["kind"].as_u64().unwrap() != 1)
            .count();
        assert_eq!(row.len(), 66 + 33 * others, "{name}");
        further += usize::from(others != 0);
    }
    assert_eq!(
        (with_leaf, further),
        (13, 4),
        "cases with a leaf, and with an entry of a kind above 1"
    );
    assert_eq!(no_account, [0, 1, 255], "the numbers that are no account");
    let leaves = file_leaves(&file);
    for case in file["trees"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let rows: Table = case["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| (text(row, "key").unwrap(), text(row, "value").unwrap()))
            .collect();
        assert_eq!(
            hex(&walk(&rows)[..]),
            case["root"].as_str().unwrap(),
            "{name}"
        );
        // Its leaves are the leaves of the cases named, and no other.
        let of = case["leaves"].as_array().unwrap();
        let mut leaf_rows = 0;
        for leaf_name in of {
            let form = file["leaves"]
                .as_array()
                .unwrap()
                .iter()
                .find(|form| form["name"] == *leaf_name)
                .unwrap();
            let account: u64 = form["account"].as_str().unwrap().parse().unwrap();
            let (_, row) = leaves[&account].clone().expect("a case with a leaf");
            assert_eq!(rows.get(&node_key(64, account)), Some(&row), "{name}");
            leaf_rows += 1;
        }
        assert_eq!(
            rows.keys().filter(|key| key.get(3) == Some(&64)).count(),
            leaf_rows,
            "{name}"
        );
        if of.is_empty() {
            assert_eq!(case["root"], file["empty"], "{name}");
        }
    }
}

// ── The chain ───────────────────────────────────────────────────────────────

/// A `transact` that runs the script a transaction carries after the
/// marker `DPL!`, on the `native` database: `01 klen key vlen(2) value`
/// puts a row, `02 klen key` removes one, `03` fails, `04 llen lower ulen
/// upper` removes the rows from `lower` up to `upper` (`kvRemoveRange`, at
/// most 1024 of them), `00` ends. A transaction without the marker (the
/// first block's, `startBlock`) does nothing.
const TRANSACT: &str = r#"
(module
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "kvRemove" (func $kvRemove (param i32 i32 i32)))
  (import "env" "kvRemoveRange"
    (func $kvRemoveRange (param i32 i32 i32 i32 i32 i32 i32) (result i64)))
  (memory (export "memory") 2)
  ;; (the transaction is placed at 1024 for processTransaction)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "processTransaction") (param $at i32) (param $size i32)
    (local $p i32) (local $end i32) (local $h i32) (local $op i32)
    (local $klen i32) (local $vlen i32) (local $v i32)
    (local.set $end (i32.add (i32.const 1024) (local.get $size)))
    (local.set $p (i32.const 1024))
    (block $found
      (loop $scan
        (if (i32.ge_u (i32.add (local.get $p) (i32.const 4)) (local.get $end)) (then (return)))
        (br_if $found (i32.eq (i32.load align=1 (local.get $p)) (i32.const 0x214c5044)))
        (local.set $p (i32.add (local.get $p) (i32.const 1)))
        (br $scan)))
    (local.set $p (i32.add (local.get $p) (i32.const 4)))
    ;; (the native database, no prefix, to read and to write)
    (local.set $h (call $kvOpen (i32.const 2) (i32.const 0) (i32.const 0) (i32.const 3)))
    (loop $ops
      (local.set $op (i32.load8_u (local.get $p)))
      (if (i32.eqz (local.get $op)) (then (return)))
      (if (i32.eq (local.get $op) (i32.const 3)) (then (unreachable)))
      (local.set $klen (i32.load8_u (i32.add (local.get $p) (i32.const 1))))
      (local.set $p (i32.add (local.get $p) (i32.const 2)))
      (local.set $v (i32.add (local.get $p) (local.get $klen)))
      (if (i32.eq (local.get $op) (i32.const 2))
        (then
          (call $kvRemove (local.get $h) (local.get $p) (local.get $klen))
          (local.set $p (local.get $v))))
      (if (i32.eq (local.get $op) (i32.const 1))
        (then
          (local.set $vlen (i32.load16_u align=1 (local.get $v)))
          (drop (call $kvPut (local.get $h) (local.get $p) (local.get $klen)
            (i32.add (local.get $v) (i32.const 2)) (local.get $vlen) (i32.const 0)))
          (local.set $p (i32.add (i32.add (local.get $v) (i32.const 2)) (local.get $vlen)))))
      (if (i32.eq (local.get $op) (i32.const 4))
        (then
          (local.set $vlen (i32.load8_u (local.get $v)))
          (drop (call $kvRemoveRange (local.get $h) (local.get $p) (local.get $klen)
            (i32.add (local.get $v) (i32.const 1)) (local.get $vlen)
            (i32.const 0) (i32.const 1024)))
          (local.set $p (i32.add (i32.add (local.get $v) (i32.const 1)) (local.get $vlen)))))
      (br $ops))))
"#;

/// One step of a transaction's script.
#[derive(Clone)]
enum Op {
    Put(Vec<u8>, Vec<u8>),
    Remove(Vec<u8>),
    /// Every row from the first key up to the second, in one call.
    RemoveRange(Vec<u8>, Vec<u8>),
    /// The transaction fails here: what it wrote is undone and it is not
    /// in the block.
    Fail,
}

fn signed(transaction: Transaction) -> SignedTransaction {
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

fn genesis() -> SignedTransaction {
    genesis_with(&[])
}

/// The first block's transaction: `transact`, and the same module as the
/// service of each of these numbers.
fn genesis_with(more: &[u64]) -> SignedTransaction {
    let module = wat::parse_str(TRANSACT).unwrap();
    let mut services = vec![GenesisService::of_module(
        psibase::TRANSACTION_SERVICE,
        CodeRow::IS_PRIVILEGED,
        1,
        &module,
    )];
    for account in more {
        services.push(GenesisService::of_module(
            AccountNumber::new(*account),
            0,
            1,
            &module,
        ));
    }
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

/// A transaction that carries a script; `n` makes it another one.
fn script(n: u32, ops: &[Op]) -> SignedTransaction {
    let mut data = b"DPL!".to_vec();
    for op in ops {
        match op {
            Op::Put(key, value) => {
                data.extend_from_slice(&[1, key.len() as u8]);
                data.extend_from_slice(key);
                data.extend_from_slice(&(value.len() as u16).to_le_bytes());
                data.extend_from_slice(value);
            }
            Op::Remove(key) => {
                data.extend_from_slice(&[2, key.len() as u8]);
                data.extend_from_slice(key);
            }
            Op::RemoveRange(lower, upper) => {
                data.extend_from_slice(&[4, lower.len() as u8]);
                data.extend_from_slice(lower);
                data.push(upper.len() as u8);
                data.extend_from_slice(upper);
            }
            Op::Fail => data.push(3),
        }
    }
    data.push(0);
    signed(Transaction {
        tapos: Tapos {
            expiration: psibase::TimePointSec::from_ticks(i64::from(n)),
            ..Default::default()
        },
        actions: vec![Action {
            rawData: data,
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
    /// Writes the state of the head again with this row of the `native`
    /// database put (or removed): damage done to a node's own state while
    /// it is down, or its mending.
    fn with_row(self, key: &[u8], value: Option<&[u8]>) -> Down {
        let shared = store(&self.scratch, OpenMode::Resize);
        {
            let writer = shared.create_writer();
            let database = Database::new(shared.clone(), shared.get_head());
            let writing = database.start_write(writer.clone()).unwrap();
            match value {
                Some(value) => database.kv_put_raw(DbId::Native, key, value).unwrap(),
                None => database.kv_remove_raw(DbId::Native, key).unwrap(),
            }
            let revision = writing.write_revision(&self.head).unwrap();
            shared.set_head(&writer, revision).unwrap();
        }
        drop(shared);
        self
    }

    /// Starts the node. `Err`: why it does not start, and the node, still
    /// down.
    fn start(self) -> Result<Node, (Error, Down)> {
        match open(&self.scratch, OpenMode::Resize) {
            Ok((shared, system_context, db)) => {
                let node = Node {
                    shared,
                    system_context,
                    db,
                    scratch: self.scratch,
                };
                assert_eq!(node.head(), self.head, "the node starts at the head it had");
                Ok(node)
            }
            Err(error) => Err((error, self)),
        }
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

    /// Every row of the `native` database in the state of the head.
    fn native(&self) -> Table {
        let database = Database::new(self.shared.clone(), self.db.get_head_revision());
        let _reading = database.start_read().unwrap();
        common::scan(&database, DbId::Native).into_iter().collect()
    }

    /// Starts the next block (the first one with its transaction).
    fn start(&mut self) {
        let head = self.db.get_head_state().block_num();
        let producer: AccountNumber = "prod".parse().unwrap();
        self.db
            .start_block(time(head), producer, 1, if head < 2 { 0 } else { head })
            .unwrap();
        if head < 2 {
            let bc = self.db.get_block_context().unwrap().clone();
            let (trace, result) = bc.push_transaction(genesis(), true, true);
            result.unwrap_or_else(|e| panic!("the first block: {e}\n{trace}"));
        }
    }

    /// Produces the next block with these transactions, or produces none.
    /// A transaction whose script fails, or makes a write the node's
    /// write checks refuse, is not in the block.
    fn try_produce(&mut self, transactions: Vec<SignedTransaction>) -> Option<SignedBlock> {
        self.start();
        for transaction in transactions {
            let _ = self.db.push_transaction(transaction);
        }
        let state = self.db.finish_block()?;
        let stored = self.db.get(state.block_id()).unwrap().expect("the block");
        Some((*stored.block).clone())
    }

    fn produce(&mut self, transactions: Vec<SignedTransaction>) -> SignedBlock {
        let block = self.try_produce(transactions);
        assert_eq!(
            self.db.store_failed(),
            None,
            "the end of a block does not fail"
        );
        block.expect("a block")
    }

    /// Produces the next block, offered this one transaction, and what
    /// the transaction failed with: `None` where it is in the block.
    fn produce_one(&mut self, transaction: SignedTransaction) -> (SignedBlock, Option<String>) {
        self.start();
        let bc = self.db.get_block_context().unwrap().clone();
        let (_trace, result) = bc.push_transaction(transaction, true, true);
        let state = self.db.finish_block().expect("a block");
        assert_eq!(self.db.store_failed(), None);
        let stored = self.db.get(state.block_id()).unwrap().expect("the block");
        let block = (*stored.block).clone();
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

    /// The fork the root row names, in the state of the head: its key and
    /// its row. Every change of a leaf reads it.
    fn top_fork(&self) -> (Vec<u8>, Vec<u8>) {
        let native = self.native();
        let root = &native[&[TREE[0], TREE[1], 0][..]];
        let prefix = u64::from_be_bytes(root[..8].try_into().unwrap());
        assert!(root[8] < 64, "the tree has a fork");
        let key = node_key(root[8], prefix);
        let row = native[&key].clone();
        (key, row)
    }

    /// The fork under the top fork on the way to `account`: its key and
    /// its row. A change of that account's leaf reads it after the top
    /// fork.
    fn fork_under_top(&self, account: u64) -> (Vec<u8>, Vec<u8>) {
        let native = self.native();
        let (_, top) = self.top_fork();
        let (prefix, len) = [&top[..41], &top[41..]]
            .into_iter()
            .map(|link| (u64::from_be_bytes(link[..8].try_into().unwrap()), link[8]))
            .find(|(prefix, len)| *len == 0 || (account ^ prefix) >> (64 - u32::from(*len)) == 0)
            .expect("a child of the top fork on the way to the account");
        assert!((1..64).contains(&len), "a fork under the top fork");
        let key = node_key(len, prefix);
        let row = native[&key].clone();
        (key, row)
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

    /// Stops the node, writes the state of its head again with this row
    /// of the `native` database put (or removed), and starts it again:
    /// a node whose own state was damaged while it was down, or mended.
    fn with_row(self, key: &[u8], value: Option<&[u8]>) -> Node {
        match self.stop().with_row(key, value).start() {
            Ok(node) => node,
            Err((error, _)) => panic!("the node does not start: {error}"),
        }
    }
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

/// The leaves of a state: by account, the leaf's hash and its row.
fn leaves(native: &Table) -> BTreeMap<u64, (Hash, Vec<u8>)> {
    accounts(native)
        .iter()
        .filter_map(|(account, rows)| {
            let (hashed, row) = leaf(*account, rows)?;
            Some((*account, (sha256(&hashed), row)))
        })
        .collect()
}

/// The rows of table 33 in a state.
fn table(native: &Table) -> BTreeMap<String, String> {
    native
        .iter()
        .filter(|(key, _)| key.len() >= 2 && key[..2] == TREE)
        .map(|(key, value)| (hex(key), hex(value)))
        .collect()
}

/// The block a node just made or took, and the state it left, against the
/// rule: the header's root is the root of the tree of the state's code
/// rows and rows of code entries, and table 33 holds that tree's rows and
/// no other. The root.
fn check(node: &Node, block: &SignedBlock, what: &str) -> Hash {
    assert_eq!(node.head(), id_of(block), "{what}: the block is the head");
    let native = node.native();
    let expected = tree(&leaves(&native));
    assert_eq!(
        block.block.header.deploymentRoot.map(|root| hex(&root[..])),
        Some(hex(&expected.root[..])),
        "{what}: the root in the header"
    );
    let rows: BTreeMap<String, String> = expected
        .rows
        .iter()
        .map(|(key, value)| (hex(key), hex(value)))
        .collect();
    assert_eq!(table(&native), rows, "{what}: the rows of table 33");
    assert_eq!(
        hex(&walk(&expected.rows)[..]),
        hex(&expected.root[..]),
        "{what}"
    );
    expected.root
}

/// The writes that give each case of the vectors its rows: the put of its
/// code row and the put of its row of code entries.
///
/// The cases of the numbers that are no account are not written: the write
/// checks refuse their rows, and one refused write undoes its transaction.
fn written(forms: &[Form]) -> Vec<Op> {
    let mut ops = Vec::new();
    for form in forms.iter().filter(|form| form.account >> 8 != 0) {
        if let Some((hash, vm_type, vm_version)) = form.rows.code {
            ops.push(put_code(form.account, hash, vm_type, vm_version));
        }
        if !form.rows.entries.is_empty() {
            ops.push(put_entries(form.account, &form.rows.entries));
        }
    }
    ops
}

/// EACH CASE OF THE VECTORS ENDS ITS BLOCK, AND THE ROOT IS THE VECTORS'.
/// The cases are eighteen (`forms`): ten forms of the two rows, and eight
/// accounts by number. They are not every row the write checks admit: no
/// case has more than three entries, and the longest row of code entries
/// there is, one entry of each of the 255 kinds, is held to its form by
/// the library's tests (rust/psibase/src/native_tables.rs) and is in no
/// block here. Block 3 gives each case of the vectors its rows: no row of
/// entries; kind 1 alone; kinds 1, 2 and 7; kind 7 alone and with a code
/// row; kinds 2 and 255; a code row with no hash. Block 4 removes a code
/// row, a row of entries, and both, and changes which kinds a row has.
/// Block 5 puts every row back and block 6 removes every one. No block
/// fails to end; each leaf's row is the file's, byte for byte; the root in
/// each header is the root of the tree of the file's leaves and the one
/// leaf the first block left; and table 33 holds that tree's rows and no
/// other. Every row goes through the node's write checks in a transaction
/// of its block; block 7 shows the check of the rows of code entries is in
/// that way, with a row it does not admit.
///
/// A NODE THAT FOLLOWS ENDS EACH OF THOSE BLOCKS WITH THE SAME TREE. A
/// second node is sent every block as it is made. It takes each one, its
/// own rows give the root of the block's header, and its table 33 is the
/// producer's row for row: after the puts, after the removals of code
/// rows and of rows of code entries, and when every row is gone.
#[test]
fn every_form_of_code_row_and_entries_row_ends_its_block_with_the_root_of_the_vectors() {
    let file = vectors();
    let forms = forms();
    let account = |name: &str| forms.iter().find(|form| form.name == name).unwrap().account;
    let mut node = Node::new("forms");
    let mut follower = Node::new("forms-follower");
    let mut follow = |node: &Node, block: &SignedBlock, what: &str| {
        let what = format!("the node that follows, {what}");
        assert_eq!(
            follower.receive(block),
            Ok(Some(id_of(block))),
            "{what}: rejected: {:?}",
            follower.db.last_rejected
        );
        check(&follower, block, &what);
        assert_eq!(table(&follower.native()), table(&node.native()), "{what}");
    };

    // The first block's root is of the tree after the first block's
    // writes: the leaf of `transact`.
    let first = node.produce(Vec::new());
    let alone = check(&node, &first, "the first block");
    follow(&node, &first, "the first block");
    let first_table = table(&node.native());
    let own = leaves(&node.native());
    assert_eq!(own.len(), 1, "the first block's one service");
    assert_eq!(hex(&alone[..]), hex(&own.values().next().unwrap().0[..]));

    let ops = written(&forms);
    let third = node.produce(vec![script(1, &ops)]);
    assert_eq!(scripts(&third), 1, "the puts were taken");
    let all = check(&node, &third, "every form");
    follow(&node, &third, "every form");
    let all_table = table(&node.native());
    // Each leaf's row is the file's, and an account the file gives no
    // leaf has none.
    let native = node.native();
    let of_file = file_leaves(&file);
    assert_eq!(of_file.len(), forms.len());
    for (account, leaf) in &of_file {
        assert_eq!(
            native.get(&node_key(64, *account)).map(|row| hex(row)),
            leaf.as_ref().map(|(_, row)| hex(row)),
            "the leaf row of account {account}"
        );
    }
    // The root is the root of the file's leaves and the first block's.
    let mut with_file: BTreeMap<u64, (Hash, Vec<u8>)> = of_file
        .iter()
        .filter_map(|(account, leaf)| Some((*account, leaf.clone()?)))
        .collect();
    with_file.extend(own.clone());
    assert_eq!(hex(&all[..]), hex(&tree(&with_file).root[..]));

    // Block 4. A code row removed where there is a row of entries (the
    // leaf stays, without code); where there is none (the leaf goes); a
    // row of entries removed where there is a code row (the leaf is the
    // first form's: 66 bytes) and where there is none (the leaf goes);
    // both removed; a row of entries that gains a kind above 1, and one
    // that is left with kind 1 alone.
    let fourth = node.produce(vec![script(
        2,
        &[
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
        ],
    )]);
    assert_eq!(scripts(&fourth), 1, "the removals were taken");
    check(&node, &fourth, "rows removed");
    follow(&node, &fourth, "rows removed");
    let native = node.native();
    let leaf_row = |name: &str| native.get(&node_key(64, account(name))).map(Vec::len);
    assert_eq!(leaf_row("code row and kind 1"), Some(66));
    assert_eq!(leaf_row("code row alone"), None);
    assert_eq!(leaf_row("code row and kinds 1, 2 and 7"), Some(66));
    assert_eq!(leaf_row("kind 7 alone"), None);
    assert_eq!(leaf_row("code row and kind 7"), None);
    assert_eq!(leaf_row("kind 1 alone"), Some(99));
    assert_eq!(leaf_row("kinds 2 and 255"), Some(66));
    assert_eq!(leaf_row("code row with no hash"), None);

    // Block 5: every row as block 3 left it. The same tree.
    let fifth = node.produce(vec![script(3, &ops)]);
    assert_eq!(
        hex(&check(&node, &fifth, "every form again")[..]),
        hex(&all[..]),
        "the same rows have the same root"
    );
    assert_eq!(table(&node.native()), all_table);
    follow(&node, &fifth, "every form again");

    // Block 6: every row removed. The tree of the first block.
    let mut removals: Vec<Op> = Vec::new();
    for form in &forms {
        if form.rows.code.is_some() {
            removals.push(remove_code(form.account));
        }
        if !form.rows.entries.is_empty() {
            removals.push(put_entries(form.account, &[]));
        }
    }
    let sixth = node.produce(vec![script(4, &removals)]);
    assert_eq!(scripts(&sixth), 1, "the removals were taken");
    assert_eq!(
        hex(&check(&node, &sixth, "every row removed")[..]),
        hex(&alone[..])
    );
    assert_eq!(table(&node.native()), first_table);
    follow(&node, &sixth, "every row removed");

    // Block 7. The rows of code entries above went through the node's
    // write check: a row it does not admit (its kinds do not rise) fails
    // the transaction that puts it, and the block has the root it had.
    let falling = CodeEntriesRow {
        account: AccountNumber::new(account("kind 1 alone")),
        entries: vec![
            CodeEntry {
                kind: 2,
                hash: [0xc3; 32].into(),
            },
            CodeEntry {
                kind: 1,
                hash: [0xc2; 32].into(),
            },
        ],
    };
    let refused = Op::Put(entries_key(falling.account.value), psio::to_pssz(&falling));
    let seventh = node.produce(vec![script(5, &[refused])]);
    assert_eq!(scripts(&seventh), 0, "the write check refused the row");
    assert_eq!(
        hex(&check(&node, &seventh, "a row refused")[..]),
        hex(&alone[..])
    );
    follow(&node, &seventh, "a row refused");
}

/// A DAMAGED ROW IS THE NODE'S OWN FAILURE, AND NO BLOCK IS JUDGED BY IT.
/// In the state of a node's head, while the node is down, one row that the
/// end of the next block reads is damaged, each alone and in each of its
/// forms:
///
/// - the fork the root row names, and the fork under it on the way to the
///   leaf the block changes: changed, cut short, removed;
/// - the code row of an account whose row of code entries the block puts:
///   cut short, and no bytes at all;
/// - the row of code entries of an account whose code row the block puts:
///   cut short, and a row that is not of the table's form.
///
/// A node that is then sent the next block does not take it and does not
/// mark it: the call ends with the store's error, the fork database names
/// the block as what the store failed under (what a node stops on),
/// nothing is rejected and the block is not invalid. A node that produces
/// the next block produces none and stops the same way. With the row
/// mended each node goes on: it was the damage, not the block.
///
/// WHAT A NODE DOES NOT TELL FROM ANOTHER'S FAULT TODAY, here or anywhere
/// (each is read in the code; no test holds one):
///
/// - Damage that does not show. A code row with another hash that still
///   decodes gives its account another leaf. A status row whose members
///   still decode is believed: with its producers changed, a peer's
///   signature of the state is refused as "not a producer" and laid to
///   the peer.
/// - A stored head with no status row, or with a status row that has no
///   head, met at START: the store is taken for one with no chain
///   (`ForkDb::new`), though it holds every other row of the chain it
///   had, and nothing then says that the store is damaged. (Under a
///   running node the same damage is the store's failure:
///   `a_damaged_stored_state_met_while_running_is_the_stores_failure`.)
///   The first two of these were each run once by hand, on a store whose
///   head lost its status row while the node was down, and no test holds
///   them; the third is read:
///   - Sent blocks, the node drops each as one whose parent is missing
///     until it is sent the chain's first block. It runs that block over
///     the rows it has; the accounts of the block's services are there,
///     and the block is rejected ("account already created") and marked
///     invalid, and after it every block that builds on it. The node
///     holds its own chain to be invalid. (The end of the first block,
///     which stops a node on a root row that is not the empty tree's, is
///     not reached. That stop is of a store that holds a root row and
///     not the accounts of the first block's services:
///     `a_store_with_no_chain_that_holds_a_root_row_stops_the_node_at_its_first_block`.)
///   - Given state deltas again from the chain's first block
///     (`state_deltas::apply_block_delta`), each is put on top of the
///     rows that are there and the store's head moves to the delta's
///     block: whether a store has a state is read from the status row
///     alone, and the head and the root row that are checked came with
///     the delta. Each call then ends with a plain error, "Status row
///     missing in fork", where the fork database is pruned and the
///     entry of the damaged state is met. The state the store is left
///     at holds rows of later blocks and is the state of no block; a
///     node started on it starts, and took the next block it was sent.
///     (A delta set asks whether the store has a state in the same way,
///     `apply_set`: read, not run.)
///   - Brought up by a snapshot, the snapshot's rows are put on top of
///     the rows the store has. The status row and the root row come
///     with the snapshot, so the check of the head passes. The hash of
///     the whole state is the signed one only if every row the store
///     still has is a row of the snapshot's state; otherwise the
///     snapshot is refused in plain words ("State checksum does not
///     match") and laid to the peer.
/// - The root row damaged in the state that a node which follows by state
///   deltas is at, under a delta whose block changes no leaf: the delta
///   brings no root row, the state it makes fails the check of its root
///   in plain words (`state_deltas.rs`), and that delta and every later
///   one is refused as the peer's.
/// - A stored state older than the irreversible block is not asked at
///   start. A node with damage in one stops when a peer sends a signature
///   of that state, and again each time it is started. No peer can cause
///   the damage.
/// - Where the node answers a peer it does not tell the class of the
///   error (psinode `Node::recv` and `take_held`): what follows from that
///   is said at `fork_db::check_own_deployment_head`.
#[test]
fn a_damaged_row_of_the_tree_stops_the_node_and_judges_no_block() {
    let mut a = Node::new("damage-producer");
    let mut b = Node::new("damage-follower");
    let first = a.produce(Vec::new());
    let [one, two, three, high] = [0x100_u64, 0x200, 0x300, 1 << 63];
    let mut rows: Vec<Op> = [(one, 0x11), (two, 0x12), (three, 0x13), (high, 0x18)]
        .iter()
        .map(|(account, fill)| put_code(*account, [*fill; 32].into(), 0, 1))
        .collect();
    rows.push(put_entries(three, &[(1, [0x31; 32].into())]));
    let third = a.produce(vec![script(1, &rows)]);
    // The block that meets the damage: it changes the leaf of `one` (the
    // forks on the way to it are read), puts the row of code entries of
    // `two` (its code row is read) and the code row of `three` (its row
    // of code entries is read).
    let meets = |n: u32, fill: u8| {
        vec![script(
            n,
            &[
                put_code(one, [fill; 32].into(), 0, 1),
                put_entries(two, &[(1, [fill; 32].into())]),
                put_code(three, [fill; 32].into(), 0, 1),
            ],
        )]
    };
    let fourth = a.produce(meets(2, 0x77));
    assert_eq!(scripts(&fourth), 1);
    for block in [&first, &third] {
        assert_eq!(b.receive(block), Ok(Some(id_of(block))));
        check(&b, block, "a block the follower took");
    }
    check(&a, &fourth, "three accounts written");

    /// One row to damage: what it is, its key, the row as it is, its
    /// damaged forms, and what the store's text says of it.
    struct Damage {
        what: &'static str,
        key: Vec<u8>,
        row: Vec<u8>,
        forms: Vec<(&'static str, Option<Vec<u8>>)>,
        says: &'static str,
    }
    let damages = |node: &Node| -> Vec<Damage> {
        let fork = |what, (key, row): (Vec<u8>, Vec<u8>)| {
            let mut changed = row.clone();
            changed[81] ^= 1;
            Damage {
                what,
                key,
                forms: vec![
                    ("changed", Some(changed)),
                    ("cut short", Some(row[..81].to_vec())),
                    ("removed", None),
                ],
                row,
                says: "deployment tree: ",
            }
        };
        let native = node.native();
        let code = native[&code_key(two)].clone();
        let entries = native[&entries_key(three)].clone();
        let not_of_its_form = psio::to_pssz(&CodeEntriesRow {
            account: AccountNumber::new(three),
            entries: vec![CodeEntry {
                kind: 0,
                hash: [0x31; 32].into(),
            }],
        });
        vec![
            fork("the top fork", node.top_fork()),
            fork("the fork under the top fork", node.fork_under_top(one)),
            Damage {
                what: "a code row",
                key: code_key(two),
                forms: vec![
                    ("cut short", Some(code[..code.len() - 1].to_vec())),
                    ("no bytes", Some(Vec::new())),
                ],
                row: code,
                says: "deployment tree: the code row of account ",
            },
            Damage {
                what: "a row of code entries",
                key: entries_key(three),
                forms: vec![
                    ("cut short", Some(entries[..entries.len() - 1].to_vec())),
                    ("not of its form", Some(not_of_its_form)),
                ],
                row: entries,
                says: "deployment tree: the row of code entries of account ",
            },
        ]
    };

    // The follower.
    let cases = damages(&b);
    assert_ne!(cases[0].key, cases[1].key, "two forks");
    for damage in &cases {
        for (how, value) in &damage.forms {
            let how = format!("{}, {how}", damage.what);
            b = b.with_row(&damage.key, value.as_deref());
            let result = b.receive(&fourth);
            let Err(ForkError::Other(error)) = &result else {
                panic!(
                    "{how}: the block was judged or taken: {result:?}; rejected: {:?}",
                    b.db.last_rejected
                );
            };
            assert!(matches!(error, Error::Storage(_)), "{how}: {error:?}");
            assert!(
                error
                    .to_string()
                    .contains(": not executed, the store failed: deployment tree: "),
                "{how}: {error}"
            );
            let (what, why) =
                b.db.store_failed()
                    .cloned()
                    .expect("what the store failed under");
            assert!(
                what.starts_with("block 4 ") && what.ends_with(": not executed"),
                "{how}: {what}"
            );
            assert!(why.starts_with(damage.says), "{how}: {why}");
            assert!(b.db.last_rejected.is_none(), "{how}: nothing is rejected");
            let state = b.db.get_state(&id_of(&fourth)).expect("the block is held");
            assert!(!state.invalid && state.revision.is_none(), "{how}");
            assert_eq!(b.head(), id_of(&third), "{how}");
        }
        b = b.with_row(&damage.key, Some(&damage.row));
    }
    assert_eq!(b.receive(&fourth), Ok(Some(id_of(&fourth))));
    check(&b, &fourth, "the block, with every row mended");

    // The producer.
    for damage in &damages(&a) {
        for (how, value) in &damage.forms {
            let how = format!("{}, {how}", damage.what);
            a = a.with_row(&damage.key, value.as_deref());
            assert!(a.try_produce(meets(3, 0x78)).is_none(), "{how}");
            let (what, why) =
                a.db.store_failed()
                    .cloned()
                    .expect("what the store failed under");
            assert_eq!(what, "block 5: not produced", "{how}");
            assert!(why.starts_with(damage.says), "{how}: {why}");
            assert_eq!(a.head(), id_of(&fourth), "{how}");
        }
        a = a.with_row(&damage.key, Some(&damage.row));
    }
    let fifth = a.produce(meets(3, 0x78));
    assert_eq!(scripts(&fifth), 1);
    check(&a, &fifth, "the producer's block, with every row mended");
    assert_eq!(b.receive(&fifth), Ok(Some(id_of(&fifth))));
    check(&b, &fifth, "the follower, at the producer's head");
}

/// The key of the root row of the tree.
fn root_row() -> Vec<u8> {
    vec![TREE[0], TREE[1], 0]
}

/// A STORED HEAD WHOSE TREE IS NOT THE ONE ITS HEADER NAMES IS THE NODE'S
/// OWN DAMAGE, AND THE NODE DOES NOT START. The root row is changed, cut
/// short or removed in the state of a node's head while the node is down.
/// The node then does not start, and what stops it is its store's failure,
/// as any damage to its own state is: nobody's block and nobody's state
/// is refused by it. With the row mended it starts at the head it had and
/// goes on.
#[test]
fn a_damaged_root_row_keeps_the_node_from_starting_as_its_own_damage() {
    let mut node = Node::new("root-row");
    node.produce(Vec::new());
    let alice = named("alice");
    let third = node.produce(vec![script(1, &[put_code(alice, [0x11; 32].into(), 0, 1)])]);
    check(&node, &third, "two leaves");
    let key = root_row();
    let row = node.native()[&key].clone();
    assert_eq!(row.len(), 41, "the root row is a link");
    let mut changed = row.clone();
    changed[40] ^= 1;

    let mut down = node.stop();
    for (how, value) in [
        ("changed", Some(changed)),
        ("cut short", Some(row[..40].to_vec())),
        ("removed", None),
    ] {
        let (error, still) = match down.with_row(&key, value.as_deref()).start() {
            Ok(_) => panic!("{how}: the node started"),
            Err(stopped) => stopped,
        };
        assert!(matches!(error, Error::Storage(_)), "{how}: {error:?}");
        assert!(
            error.to_string().starts_with("deployment tree: "),
            "{how}: {error}"
        );
        down = still;
    }
    let mut node = match down.with_row(&key, Some(&row)).start() {
        Ok(node) => node,
        Err((error, _)) => panic!("with the row mended: {error}"),
    };
    let fourth = node.produce(vec![script(2, &[put_code(alice, [0x12; 32].into(), 0, 1)])]);
    assert_eq!(scripts(&fourth), 1);
    check(&node, &fourth, "the node goes on, with the row mended");
}

/// A STORED HEAD WHOSE HEADER HAS NO ROOT IS NO STATE THIS NODE MADE, AND
/// THE NODE DOES NOT START. The status row of a node's head is written
/// again, while the node is down, with the root taken out of the head's
/// header. The node does not start, it says the header has no root, and
/// it is its store's failure.
///
/// (A store that is opened is asked this twice, where the head is read
/// and where its state is taken: `ForkDb::new` and
/// `check_deployment_head` of `fork_db.rs`. Either alone refuses in these
/// words, so the words can fail this test only with both gone; the node
/// still does not start then, because the id of such a head is not its
/// header's. The class is the first place's: with its `.map_err(own)`
/// alone gone the refusal is a plain one, and this test fails for that.)
#[test]
fn a_stored_head_without_the_root_keeps_the_node_from_starting() {
    let mut node = Node::new("stored-head");
    node.produce(Vec::new());
    let alice = named("alice");
    let third = node.produce(vec![script(1, &[put_code(alice, [0x11; 32].into(), 0, 1)])]);
    check(&node, &third, "two leaves");
    let key = psio::to_key(&psibase::status_key());
    let row = node.native()[&key].clone();
    let mut status: StatusRow = psio::from_pssz(&row).unwrap();
    let head = status.head.as_mut().expect("the head");
    assert_eq!(head.blockId, id_of(&third));
    assert!(head.header.deploymentRoot.is_some());
    head.header.deploymentRoot = None;

    let down = node.stop().with_row(&key, Some(&psio::to_pssz(&status)));
    let (error, down) = match down.start() {
        Ok(_) => panic!("the node started"),
        Err(stopped) => stopped,
    };
    assert!(error.to_string().contains(NO_ROOT), "{error}");
    assert!(matches!(error, Error::Storage(_)), "{error:?}");
    let mut node = match down.with_row(&key, Some(&row)).start() {
        Ok(node) => node,
        Err((error, _)) => panic!("with the row mended: {error}"),
    };
    let fourth = node.produce(vec![script(2, &[put_code(alice, [0x12; 32].into(), 0, 1)])]);
    check(&node, &fourth, "the node goes on, with the row mended");
}

/// A STORE WITH NO CHAIN IS NOT ASKED FOR ITS TREE WHERE IT IS OPENED, AND
/// ONE THAT HOLDS A ROOT ROW STOPS THE NODE AT ITS FIRST BLOCK. A store
/// with no head has no header to hold its state to, so `ForkDb::new` does
/// not look at the rows of the tree. No road of this node leaves a row of
/// the tree in such a store: a row of the tree is written by the end of a
/// block, or comes with a state delta or with a snapshot, and each of the
/// three leaves a state with a head. So a store with no head that has one
/// is damaged, and the first block finds it where it reaches its end, as
/// it does on the store of this test, which holds the root row and
/// nothing else. The tree a chain's first block starts from is the one
/// with no leaf, the root row names another, and the block's end stops
/// with the store's failure. The node that is sent the first block does
/// not take it and does not mark it; the node that produces the first
/// block produces none. With the row removed each goes on.
///
/// (NOT held here: a store whose head lost its status row. It is taken
/// for one with no chain too, and it holds the rest of its chain, the
/// accounts of the first block's services among it. The chain's first
/// block does not reach its end on it: it is rejected in plain words
/// before, and nothing says the store is damaged. The list above.)
///
/// The root row put here is a link to a leaf that is not there. Were the
/// root row not compared, the block's end would put its own leaves beside
/// that link and end with a root no other node has: a block of the
/// producer's that nobody takes, and a node that lays its own damage to
/// the block it was sent.
///
/// (What is not found, with a head or without one: a row of the tree that
/// the root row does not lead to. The root row is all that is compared,
/// and a block's end reads only the forks on the way to the leaves it
/// changes.)
#[test]
fn a_store_with_no_chain_that_holds_a_root_row_stops_the_node_at_its_first_block() {
    const WHY: &str = "deployment tree: the root row is not the root of the header before";
    let mut source = Node::new("no-chain-source");
    let first = source.produce(Vec::new());
    let key = root_row();
    let row = link(named("alice"), 64, &[0x5a; 32].into());

    // The node that is sent the first block.
    let b = Node::new("no-chain-follower");
    let none = b.head();
    assert!(b.native().is_empty(), "a store with no chain has no row");
    let mut b = b.with_row(&key, Some(&row));
    assert_eq!(b.head(), none, "the store is taken for one with no chain");
    assert_eq!(b.native().len(), 1, "and holds the one row");
    let result = b.receive(&first);
    let Err(ForkError::Other(error)) = &result else {
        panic!(
            "the block was judged or taken: {result:?}; rejected: {:?}",
            b.db.last_rejected
        );
    };
    assert!(matches!(error, Error::Storage(_)), "{error:?}");
    let (what, why) =
        b.db.store_failed()
            .cloned()
            .expect("what the store failed under");
    assert!(
        what.starts_with("block 2 ") && what.ends_with(": not executed"),
        "{what}"
    );
    assert_eq!(why, WHY);
    assert!(b.db.last_rejected.is_none(), "nothing is rejected");
    let state = b.db.get_state(&id_of(&first)).expect("the block is held");
    assert!(!state.invalid && state.revision.is_none());
    assert_eq!(b.head(), none);
    let mut b = b.with_row(&key, None);
    assert_eq!(b.receive(&first), Ok(Some(id_of(&first))));
    check(&b, &first, "the first block, with the row removed");

    // The node that produces the first block.
    let mut a = Node::new("no-chain-producer").with_row(&key, Some(&row));
    assert!(
        a.try_produce(Vec::new()).is_none(),
        "a first block was produced"
    );
    let (what, why) =
        a.db.store_failed()
            .cloned()
            .expect("what the store failed under");
    assert_eq!(what, "block 2: not produced");
    assert_eq!(why, WHY);
    assert_eq!(a.head(), none);
    let mut a = a.with_row(&key, None);
    let made = a.produce(Vec::new());
    check(
        &a,
        &made,
        "the producer's first block, with the row removed",
    );
}

/// One way the stored state of a block is damaged: the row of the `native`
/// database, what is put for it (`None`: the row is removed), and how the
/// store's failure begins.
struct Damaged {
    how: &'static str,
    key: Vec<u8>,
    value: Option<Vec<u8>>,
    why: &'static str,
}

/// The damage that shows where a node reads the status of a state it
/// holds: to the root row of the tree, and to the status row.
fn damaged(node: &Node) -> Vec<Damaged> {
    let native = node.native();
    let root = native[&root_row()].clone();
    assert_eq!(root.len(), 41, "the root row is a link");
    let mut changed = root.clone();
    changed[40] ^= 1;
    let status_key = psio::to_key(&psibase::status_key());
    let status = native[&status_key].clone();
    let mut no_head: StatusRow = psio::from_pssz(&status).unwrap();
    assert!(no_head.head.is_some());
    no_head.head = None;
    let cut = status[..3].to_vec();
    assert!(psio::from_pssz::<StatusRow>(&cut).is_err());
    let tree = "deployment tree: ";
    let state = "stored state: ";
    fn case(how: &'static str, key: &[u8], value: Option<Vec<u8>>, why: &'static str) -> Damaged {
        Damaged {
            how,
            key: key.to_vec(),
            value,
            why,
        }
    }
    vec![
        case("the root row, changed", &root_row(), Some(changed), tree),
        case(
            "the root row, cut short",
            &root_row(),
            Some(root[..40].to_vec()),
            tree,
        ),
        case("the root row, removed", &root_row(), None, tree),
        case("the status row, removed", &status_key, None, state),
        case(
            "the status row, with no head",
            &status_key,
            Some(psio::to_pssz(&no_head)),
            state,
        ),
        case("the status row, cut short", &status_key, Some(cut), state),
    ]
}

impl Node {
    /// Puts (or removes) this row of the `native` database in the stored
    /// state of the head, under the node while it runs and through the
    /// storage interface alone, in the head's entry of the fork database:
    /// damage done to the store of a running node. (The node's own
    /// interface does not store a state whose status row it cannot read:
    /// it reads the row when the state becomes a revision.) What the node
    /// holds in memory of its head is as it was.
    fn damage_stored_head(&self, damage: &Damaged) {
        let writer = self.db.writer().clone();
        let entry = layout::block_part_key(&self.head(), BlockPart::Objective);
        let mut row = vec![DbId::Native as u32 as u8];
        row.extend_from_slice(&damage.key);
        writer
            .edit_top_root(false, |top| {
                let mut objective = writer.get_tree(top, &entry)?.expect("the head's state");
                match &damage.value {
                    Some(value) => writer.upsert(&mut objective, &row, value)?,
                    None => writer.remove(&mut objective, &row)?,
                }
                writer.upsert_tree(top, &entry, &objective)?;
                Ok::<_, psinode_storage::Error>(())
            })
            .unwrap();
    }
}

/// A node at its third block, which has two leaves.
fn at_third_block(name: &str) -> Node {
    let mut node = Node::new(name);
    node.produce(Vec::new());
    let third = node.produce(vec![script(
        1,
        &[put_code(named("alice"), [0x11; 32].into(), 0, 1)],
    )]);
    assert_eq!(node.head(), id_of(&third));
    node
}

fn a_state_signature() -> StateSignature {
    StateSignature {
        account: "prod".parse().unwrap(),
        claim: Claim::default(),
        rawData: Vec::new(),
    }
}

fn a_state_checksum() -> StateChecksum {
    StateChecksum {
        serviceRoot: [0x51; 32].into(),
        nativeRoot: [0x52; 32].into(),
        eventsRoots: None,
        headDelta: None,
    }
}

/// A STORED STATE THAT IS THERE AND IS DAMAGED, MET UNDER A RUNNING NODE,
/// IS THE STORE'S FAILURE. The stored state of a block is damaged under a
/// node that runs, in each way that shows where the node reads the state's
/// status: the root row of its tree changed, cut short or removed (the
/// state is not the state of its head), and its status row removed, left
/// with no head, or cut short so that it does not decode. A peer's
/// signature of that block's state, and the checksum of it that a commit
/// has the node sign, each end with the store's error and are named as
/// what the store failed under, which is what a node stops on (the stop
/// itself: psinode `tests/store_failure_stop.rs`). The fork database
/// rejects nothing for it.
///
/// What the node above the fork database does with the sender is not
/// held here. Today it disconnects the peer that sent the signature and
/// counts the error as that peer's, in the turn in which it then stops
/// (psinode `Node::recv`).
#[test]
fn a_damaged_stored_state_met_while_running_is_the_stores_failure() {
    let cases = damaged(&at_third_block("running")).len();
    assert_eq!(cases, 6);
    // Every case that is not as it should be, so that one run names them
    // all.
    let mut wrong = Vec::new();
    for (case, by_signature) in (0..cases).flat_map(|case| [(case, true), (case, false)]) {
        let mut node = at_third_block(&format!("running-{case}-{by_signature}"));
        let head = node.head();
        let damage = damaged(&node).swap_remove(case);
        node.damage_stored_head(&damage);
        assert_eq!(node.db.store_failed(), None);
        let (error, said) = if by_signature {
            let result =
                node.db
                    .on_state_signature(&head, &a_state_checksum(), &a_state_signature());
            let Err(ForkError::Other(error)) = result else {
                panic!("{}, a signature: {result:?}", damage.how);
            };
            (error, ": the signature of its state was not checked")
        } else {
            let result = node.db.on_state_checksum(&head, &a_state_checksum());
            let Err(ForkError::Other(error)) = result else {
                panic!("{}, a checksum: {result:?}", damage.how);
            };
            (error, ": its state was not signed")
        };
        let recorded = node.db.store_failed().cloned();
        let right = matches!(error, Error::Storage(_))
            && error.to_string().starts_with(damage.why)
            && recorded.as_ref().is_some_and(|(what, why)| {
                what.starts_with("block 3 ") && what.ends_with(said) && *why == error.to_string()
            })
            && node.db.last_rejected.is_none();
        if !right {
            wrong.push(format!(
                "{}{said}: {error:?}, named as what the store failed under: {recorded:?}",
                damage.how
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// WHAT READS A STORED STATE FOR A PEER GIVES THE STORE'S ERROR ON A
/// DAMAGED ONE. A peer that asks to be brought up by a snapshot is
/// answered from two readers of a stored state's status: the newest state
/// whose checksum this node has (`get_last_snapshot_id`) and the next
/// header a light validator needs (`get_next_light_header_num`). On each
/// kind of damage both end with the store's error, in the same words as
/// where a signature or a commit meets it. They hold the fork database to
/// read only, so nothing is named as what the store failed under: today
/// the node disconnects the peer that asked, counts the error as that
/// peer's, and runs on (`fork_db::check_own_deployment_head`).
///
/// The third reader of the same function, `delta_attest_changes_at_head`,
/// reads the state of the head that the node holds in memory. Damage done
/// to the store under a running node does not reach that state, so it
/// answers as it did before the damage. Nothing of the node calls it: its
/// callers are tests of the consensus simulator.
#[test]
fn what_reads_a_damaged_stored_state_for_a_peer_gives_the_stores_error() {
    let cases = damaged(&at_third_block("readers")).len();
    assert_eq!(cases, 6);
    // Every case that is not as it should be, so that one run names them
    // all.
    let mut wrong = Vec::new();
    for case in 0..cases {
        let mut node = at_third_block(&format!("readers-{case}"));
        let head = node.head();
        // The node has the checksum of the state of its head: a state it
        // looks at when it is asked for a snapshot.
        node.db
            .on_state_checksum(&head, &a_state_checksum())
            .unwrap();
        node.db.get_last_snapshot_id().unwrap();
        node.db.get_next_light_header_num(3, &head).unwrap();
        let at_head = node.db.delta_attest_changes_at_head().unwrap();

        let damage = damaged(&node).swap_remove(case);
        node.damage_stored_head(&damage);
        let readers = [
            (
                "the last snapshot",
                node.db.get_last_snapshot_id().map(|_| ()),
            ),
            (
                "the next header",
                node.db.get_next_light_header_num(3, &head).map(|_| ()),
            ),
        ];
        for (reader, result) in readers {
            let right = matches!(&result, Err(error @ Error::Storage(_))
                if error.to_string().starts_with(damage.why));
            if !right {
                wrong.push(format!("{}, {reader}: {result:?}", damage.how));
            }
        }
        assert_eq!(
            node.db.delta_attest_changes_at_head(),
            Ok(at_head),
            "{}: the head in memory",
            damage.how
        );
        assert_eq!(node.db.store_failed(), None, "{}", damage.how);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A STATE THE STORE DOES NOT HOLD IS NOT THE STORE'S FAILURE. A peer's
/// signature of the state of a block this node never had, and a checksum
/// for such a block, are refused in plain words: no state of this node's
/// is damaged, nothing is named as what the store failed under, and the
/// node does not stop for it.
#[test]
fn a_state_the_store_does_not_hold_is_refused_and_is_not_the_stores_failure() {
    let mut node = at_third_block("no-state");
    let mut never_held = node.head();
    never_held[..4].copy_from_slice(&9u32.to_be_bytes());
    let results = [
        node.db
            .on_state_signature(&never_held, &a_state_checksum(), &a_state_signature())
            .map(|_| ()),
        node.db
            .on_state_checksum(&never_held, &a_state_checksum())
            .map(|_| ()),
    ];
    for (result, how) in results.into_iter().zip(["a signature", "a checksum"]) {
        let Err(ForkError::Other(error)) = result else {
            panic!("{how}: {result:?}");
        };
        assert!(matches!(error, Error::Other(_)), "{how}: {error:?}");
        assert_eq!(
            error.to_string(),
            "Missing revision for state signature",
            "{how}"
        );
    }
    assert_eq!(node.db.store_failed(), None);
    assert!(node.db.last_rejected.is_none());
}

// ── What the end of a block looks at, and what it costs ─────────────────────

/// What the ends of blocks did on this thread since `before`.
fn since(before: Work) -> Work {
    let now = work();
    Work {
        candidates: now.candidates - before.candidates,
        row_reads: now.row_reads - before.row_reads,
        tree_reads: now.tree_reads - before.tree_reads,
        tree_writes: now.tree_writes - before.tree_writes,
    }
}

/// WHAT AN UNDONE TRANSACTION WROTE IS NOT LOOKED AT. A transaction that
/// puts a code row and a row of code entries, removes another account's
/// two rows and then fails is not in the block, and the end of the block
/// does nothing for it: no account's rows are read and no row of the tree.
/// Between two such transactions, one that is kept: its account is looked
/// at and no other.
#[test]
fn an_undone_transaction_leaves_no_account_to_look_at() {
    let mut node = Node::new("undone");
    node.produce(Vec::new());
    let [alice, bob, carol, dave] = ["alice", "bob", "carol", "dave"].map(named);
    let third = node.produce(vec![script(
        1,
        &[
            put_code(alice, [0x11; 32].into(), 0, 1),
            put_entries(alice, &[(1, [0x12; 32].into())]),
        ],
    )]);
    assert_eq!(scripts(&third), 1);
    let root = check(&node, &third, "one account");
    let rows = table(&node.native());

    let undone = |n: u32| {
        script(
            n,
            &[
                put_code(bob, [0x21; 32].into(), 0, 1),
                put_entries(carol, &[(1, [0x31; 32].into()), (7, [0x37; 32].into())]),
                remove_code(alice),
                put_entries(alice, &[]),
                Op::Fail,
            ],
        )
    };
    let before = work();
    let fourth = node.produce(vec![undone(2)]);
    assert_eq!(scripts(&fourth), 0, "a transaction that fails is not kept");
    assert_eq!(
        since(before),
        Work::default(),
        "the end of the block looked at nothing"
    );
    assert_eq!(
        hex(&check(&node, &fourth, "one undone")[..]),
        hex(&root[..])
    );
    assert_eq!(table(&node.native()), rows);

    let before = work();
    let fifth = node.produce(vec![
        undone(3),
        script(4, &[put_code(dave, [0x41; 32].into(), 0, 1)]),
        undone(5),
    ]);
    assert_eq!(scripts(&fifth), 1, "the one between is kept");
    let did = since(before);
    assert_eq!(
        (did.candidates, did.row_reads),
        (1, 2),
        "the kept transaction's account and no other: {did:?}"
    );
    check(&node, &fifth, "one kept between two undone");
    let native = node.native();
    let has_leaf = |account: u64| native.contains_key(&node_key(64, account));
    assert_eq!(
        [alice, bob, carol, dave].map(has_leaf),
        [true, false, false, true]
    );
}

/// A ROW THAT IS AS IT WAS WRITES NOTHING. A block that puts again, byte
/// for byte, the code rows and the rows of code entries it finds, and a
/// block that removes rows in one transaction and puts them back in the
/// next, look at those accounts (two reads each) and put or remove no row
/// of the tree: not the root row, not a fork, not a leaf. The header has
/// the root of the block before.
#[test]
fn a_row_put_back_as_it_was_writes_no_row_of_the_tree() {
    let mut node = Node::new("as-it-was");
    node.produce(Vec::new());
    let [alice, bob, carol, dave] = ["alice", "bob", "carol", "dave"].map(named);
    let rows = [
        put_code(alice, [0x11; 32].into(), 0, 1),
        put_entries(alice, &[(1, [0x12; 32].into()), (2, [0x13; 32].into())]),
        put_code(bob, [0x21; 32].into(), 0, 1),
        put_code(carol, [0x31; 32].into(), 0, 1),
        put_entries(dave, &[(7, [0x47; 32].into())]),
    ];
    let third = node.produce(vec![script(1, &rows)]);
    assert_eq!(scripts(&third), 1);
    let root = check(&node, &third, "four accounts");
    let tree_rows = table(&node.native());
    assert_eq!(
        tree_rows.len(),
        1 + 5 + 4,
        "five leaves with the first block's"
    );

    let before = work();
    let fourth = node.produce(vec![script(2, &rows)]);
    assert_eq!(scripts(&fourth), 1, "the same rows were put again");
    let did = since(before);
    assert_eq!(
        (did.candidates, did.row_reads, did.tree_writes),
        (4, 8, 0),
        "{did:?}"
    );
    assert_eq!(
        fourth.block.header.deploymentRoot,
        third.block.header.deploymentRoot
    );
    assert_eq!(hex(&check(&node, &fourth, "put again")[..]), hex(&root[..]));
    assert_eq!(table(&node.native()), tree_rows);

    let before = work();
    let fifth = node.produce(vec![
        script(
            3,
            &[
                remove_code(bob),
                put_entries(dave, &[]),
                put_entries(alice, &[(1, [0x12; 32].into())]),
            ],
        ),
        script(4, &[rows[2].clone(), rows[4].clone(), rows[1].clone()]),
    ]);
    assert_eq!(scripts(&fifth), 2, "removed, and put back");
    let did = since(before);
    assert_eq!(
        (did.candidates, did.row_reads, did.tree_writes),
        (3, 6, 0),
        "{did:?}"
    );
    assert_eq!(hex(&check(&node, &fifth, "put back")[..]), hex(&root[..]));
    assert_eq!(table(&node.native()), tree_rows);
}

/// THE END OF A BLOCK IS BOUNDED BY THE ACCOUNTS ITS KEPT TRANSACTIONS
/// WROTE. For the block: one read of the root row and at most one write
/// of it. For each account whose code row or row of code entries a kept
/// transaction wrote: two row reads, at most 64 reads of forks, one write
/// of the leaf's row and at most 64 of forks. A block that wrote no such
/// row does nothing at all. The deepest tree there can be shows the bound
/// is met and is not passed: the account of all ones beside the 64
/// accounts that part from it at one bit each, a fork at every bit.
#[test]
fn the_end_of_a_block_is_bounded_by_the_accounts_it_wrote() {
    let mut node = Node::new("bound");
    node.produce(Vec::new());
    let deep = u64::MAX;
    let beside: Vec<u64> = (0..64).map(|bit| deep ^ (1 << bit)).collect();
    let mut rows = vec![put_code(deep, [0xee; 32].into(), 0, 1)];
    rows.extend(
        beside
            .iter()
            .map(|account| put_code(*account, [0xe0; 32].into(), 0, 1)),
    );
    let third = node.produce(vec![script(1, &rows)]);
    assert_eq!(scripts(&third), 1);
    check(&node, &third, "the deepest tree");

    // A block that writes none of the rows.
    let before = work();
    let fourth = node.produce(Vec::new());
    assert_eq!(since(before), Work::default());
    assert_eq!(
        fourth.block.header.deploymentRoot,
        third.block.header.deploymentRoot
    );

    // One account, under 64 forks, changed: the root row and the 64 forks
    // read; the leaf, the 64 forks and the root row put.
    let full = Work {
        candidates: 1,
        row_reads: 2,
        tree_reads: 1 + 64,
        tree_writes: 1 + 64 + 1,
    };
    let before = work();
    let fifth = node.produce(vec![script(2, &[put_code(deep, [0xef; 32].into(), 0, 1)])]);
    assert_eq!(scripts(&fifth), 1);
    assert_eq!(since(before), full, "a leaf under 64 forks changed");
    check(&node, &fifth, "a leaf under 64 forks changed");

    // The same account written by three kept transactions is one account.
    let before = work();
    let sixth = node.produce(vec![
        script(3, &[put_code(deep, [0xe1; 32].into(), 0, 1)]),
        script(4, &[put_code(deep, [0xe2; 32].into(), 0, 1)]),
        script(5, &[put_code(deep, [0xe3; 32].into(), 0, 1)]),
    ]);
    assert_eq!(scripts(&sixth), 3);
    assert_eq!(since(before), full, "one account, written three times");
    check(&node, &sixth, "one account, written three times");

    // Its removal: the leaf's row and the fork above it removed, the 63
    // forks above that and the root row put.
    let before = work();
    let seventh = node.produce(vec![script(6, &[remove_code(deep)])]);
    assert_eq!(scripts(&seventh), 1);
    assert_eq!(since(before), full, "a leaf under 64 forks removed");
    check(&node, &seventh, "a leaf under 64 forks removed");

    // Five accounts in one block: within five times the bound for one.
    let before = work();
    let five: Vec<Op> = [deep, beside[0], beside[21], beside[42], beside[63]]
        .iter()
        .map(|account| put_code(*account, [0xf5; 32].into(), 0, 1))
        .collect();
    let eighth = node.produce(vec![script(7, &five)]);
    assert_eq!(scripts(&eighth), 1);
    let did = since(before);
    assert_eq!((did.candidates, did.row_reads), (5, 10), "{did:?}");
    assert!(
        did.tree_reads <= 1 + 5 * 64 && did.tree_writes <= 1 + 5 * 65,
        "{did:?}"
    );
    check(&node, &eighth, "five accounts in one block");
}

/// A ROW PUT AND REMOVED IN ONE BLOCK LEAVES THE TREE AS IT WAS. An account
/// that has no leaf is given a code row, and a row of code entries, and
/// loses them again before the block ends: in one transaction, and in two
/// transactions of the block. Its rows were written, so the end of the
/// block looks at it (one account, its two rows read), finds it has none,
/// and puts no row of the tree: the root is the root of the block before
/// and table 33 is as it was. The node that follows takes each block.
#[test]
fn a_row_put_and_removed_in_one_block_leaves_the_tree_as_it_was() {
    let mut node = Node::new("put-removed");
    let mut follower = Node::new("put-removed-follower");
    let first = node.produce(Vec::new());
    assert_eq!(follower.receive(&first), Ok(Some(id_of(&first))));
    let [alice, bob, carol] = ["alice", "bob", "carol"].map(named);
    // Two accounts with a leaf, so that the tree has a fork to read.
    let third = node.produce(vec![script(
        1,
        &[
            put_code(alice, [0xa1; 32].into(), 0, 1),
            put_code(bob, [0xb1; 32].into(), 0, 1),
        ],
    )]);
    assert_eq!(scripts(&third), 1);
    let root = check(&node, &third, "two accounts with a leaf");
    assert_eq!(follower.receive(&third), Ok(Some(id_of(&third))));
    let rows = table(&node.native());

    let put = [
        put_code(carol, [0xc1; 32].into(), 0, 1),
        put_entries(carol, &[(1, [0xc2; 32].into()), (7, [0xc7; 32].into())]),
    ];
    let removed = [remove_code(carol), put_entries(carol, &[])];
    let both: Vec<Op> = put.iter().chain(&removed).cloned().collect();
    for (what, transactions) in [
        ("in one transaction", vec![script(2, &both)]),
        (
            "in two transactions",
            vec![script(3, &put), script(4, &removed)],
        ),
    ] {
        let kept = transactions.len();
        let before = work();
        let block = node.produce(transactions);
        let did = since(before);
        assert_eq!(scripts(&block), kept, "{what}: the transactions were taken");
        assert_eq!(
            (did.candidates, did.row_reads, did.tree_writes),
            (1, 2, 0),
            "{what}: one account looked at, no row of the tree put: {did:?}"
        );
        assert_eq!(
            hex(&check(&node, &block, what)[..]),
            hex(&root[..]),
            "{what}"
        );
        assert_eq!(table(&node.native()), rows, "{what}");
        assert!(
            !node.native().contains_key(&code_key(carol))
                && !node.native().contains_key(&entries_key(carol)),
            "{what}: the account has neither row"
        );
        assert_eq!(
            follower.receive(&block),
            Ok(Some(id_of(&block))),
            "{what}: the node that follows"
        );
        check(&follower, &block, what);
    }
}

/// A RANGE REMOVAL OVER THE ROWS OF CODE ENTRIES TAKES EACH ACCOUNT'S LEAF
/// WITH ITS ROW. Three accounts have a row of code entries, one of them a
/// code row as well, and a fourth has a code row alone. One call of
/// `kvRemoveRange` over the whole of native table 34 removes the three
/// rows. The end of the block looks at those three accounts and no other:
/// the two that had the row alone have no leaf, the one with a code row
/// has the leaf of its code row (66 bytes), and the fourth is as it was.
/// The root in the header is the root of the tree of what is left, and
/// the node that follows takes the block and has the same table 33.
#[test]
fn a_range_removal_over_rows_of_code_entries_changes_each_accounts_leaf() {
    let mut node = Node::new("range");
    let mut follower = Node::new("range-follower");
    let first = node.produce(Vec::new());
    assert_eq!(follower.receive(&first), Ok(Some(id_of(&first))));
    let [alice, bob, carol, dave] = ["alice", "bob", "carol", "dave"].map(named);
    let third = node.produce(vec![script(
        1,
        &[
            put_entries(alice, &[(1, [0xa2; 32].into())]),
            put_entries(bob, &[(2, [0xb3; 32].into()), (255, [0xbf; 32].into())]),
            put_code(carol, [0xc1; 32].into(), 0, 1),
            put_entries(carol, &[(1, [0xc2; 32].into()), (7, [0xc7; 32].into())]),
            put_code(dave, [0xd1; 32].into(), 0, 1),
        ],
    )]);
    assert_eq!(scripts(&third), 1);
    check(&node, &third, "four accounts with a leaf");
    assert_eq!(follower.receive(&third), Ok(Some(id_of(&third))));
    let native = node.native();
    let leaf_row = |native: &Table, account: u64| native.get(&node_key(64, account)).map(Vec::len);
    assert_eq!(leaf_row(&native, carol), Some(66 + 33));
    let dave_leaf = native[&node_key(64, dave)].clone();

    // Every key of native table 34: from the table's prefix up to the
    // next prefix.
    let lower = entries_key(0)[..3].to_vec();
    let mut upper = lower.clone();
    upper[2] += 1;
    for account in [alice, bob, carol] {
        let key = entries_key(account);
        assert!(lower <= key && key < upper, "the range holds the row");
    }
    assert!(!(lower <= code_key(carol) && code_key(carol) < upper));

    let before = work();
    let fourth = node.produce(vec![script(2, &[Op::RemoveRange(lower, upper)])]);
    let did = since(before);
    assert_eq!(scripts(&fourth), 1, "the range removal was taken");
    assert_eq!(
        (did.candidates, did.row_reads),
        (3, 6),
        "the three accounts whose row went, and no other: {did:?}"
    );
    check(&node, &fourth, "the rows of code entries removed");
    let native = node.native();
    for account in [alice, bob, carol] {
        assert!(!native.contains_key(&entries_key(account)));
    }
    assert_eq!(leaf_row(&native, alice), None);
    assert_eq!(leaf_row(&native, bob), None);
    assert_eq!(leaf_row(&native, carol), Some(66));
    assert_eq!(native[&node_key(64, dave)], dave_leaf);
    assert_eq!(
        follower.receive(&fourth),
        Ok(Some(id_of(&fourth))),
        "the node that follows: rejected: {:?}",
        follower.db.last_rejected
    );
    check(&follower, &fourth, "the node that follows");
    assert_eq!(table(&follower.native()), table(&native));
}

// ── The order the accounts of a block are taken in ──────────────────────────

/// The records a block's state delta has of the rows of table 33, by key:
/// `put`, `remove` or `part`.
fn tree_records(deltas: &StateDeltas, block: &SignedBlock) -> BTreeMap<String, &'static str> {
    let bytes = deltas
        .bytes(&id_of(block))
        .unwrap()
        .expect("the block's delta");
    tree_kinds(&bytes)
}

/// The records a state delta has of the rows of table 33, by key.
fn tree_kinds(bytes: &[u8]) -> BTreeMap<String, &'static str> {
    let mut reader = state_delta::Reader::new(bytes).unwrap();
    let mut records = BTreeMap::new();
    while let Some(record) = reader.next().unwrap() {
        let (database, key, kind) = match record {
            Record::Put { database, key, .. } => (database, key, "put"),
            Record::Remove { database, key } => (database, key, "remove"),
            Record::Part { database, key, .. } => (database, key, "part"),
        };
        if database == state_delta::NATIVE && key.len() >= 2 && key[..2] == TREE {
            records.insert(hex(key), kind);
        }
    }
    records
}

/// THE ACCOUNTS A BLOCK WROTE ARE TAKEN IN RISING ORDER OF THEIR NUMBERS,
/// WHATEVER ORDER THE BLOCK WROTE THEM IN. The tree a block leaves is the
/// same in any order. The rows written on the way are not: a fork made for
/// one account and removed for the next is a row the block wrote, so the
/// block's state delta has a record of it (the removal of a row that was
/// not there), and the header of the next block names that delta. Two
/// nodes that took the accounts in different orders would make different
/// headers.
///
/// Two accounts that part at the lowest bit, `low` and `low + 1`, beside
/// the first block's one service, which is far from both. The fork of the
/// two is the node `(63, low)`.
///
/// A block that puts the higher one's code row and then removes the lower
/// one's. In rising order the lower leaf goes first, and the fork above
/// it with it; the higher leaf then takes the place it had. The fork of
/// the two is never made, and four rows of the tree are written. Falling
/// order, the order of the writes and "puts first" would each make that
/// fork and remove it again.
///
/// Then a block that removes the higher one's row and puts the lower
/// one's back. In rising order the lower leaf is put while the higher one
/// is there, so the fork of the two is made, and the removal of the higher
/// leaf takes it away: five rows, that fork among them as a removal.
/// Falling order, the order of the writes and "removals first" would none
/// of them write it.
#[test]
fn the_accounts_of_a_block_are_taken_in_rising_order() {
    let mut node = Node::new("order");
    let deltas = Rc::new(StateDeltas::new(node.shared.share(), None).unwrap());
    *node.system_context.state_deltas.borrow_mut() = Some(deltas.clone());
    node.produce(Vec::new());

    let service = psibase::TRANSACTION_SERVICE.value;
    let (low, high) = (0x1000_u64, 0x1001_u64);
    let len = (service ^ low).leading_zeros() as u8;
    assert!(
        (1..63).contains(&len) && (service ^ high).leading_zeros() as u8 == len,
        "the service parts from both accounts at one bit, above their last"
    );
    // The fork that parts the service from the two accounts, the fork of
    // the two, and the root row.
    let above = node_key(len, service >> (64 - len) << (64 - len));
    let both = node_key(63, low);
    let root_row = vec![TREE[0], TREE[1], 0];
    let records = |rows: &[(&[u8], &'static str)]| -> BTreeMap<String, &'static str> {
        rows.iter().map(|(key, kind)| (hex(key), *kind)).collect()
    };

    let third = node.produce(vec![script(1, &[put_code(low, [0x11; 32].into(), 0, 1)])]);
    assert_eq!(scripts(&third), 1);
    check(&node, &third, "the lower account");
    assert_eq!(hex(&node.top_fork().0), hex(&above));

    let fourth = node.produce(vec![script(
        2,
        &[put_code(high, [0x22; 32].into(), 0, 1), remove_code(low)],
    )]);
    assert_eq!(scripts(&fourth), 1);
    check(&node, &fourth, "the higher put, then the lower removed");
    assert_eq!(
        tree_records(&deltas, &fourth),
        records(&[
            (&node_key(64, low), "remove"),
            (&above, "part"),
            (&node_key(64, high), "put"),
            (&root_row, "part"),
        ]),
        "the lower account first: the fork of the two is never made"
    );

    let fifth = node.produce(vec![script(
        3,
        &[remove_code(high), put_code(low, [0x11; 32].into(), 0, 1)],
    )]);
    assert_eq!(scripts(&fifth), 1);
    check(&node, &fifth, "the higher removed, then the lower put");
    assert_eq!(
        tree_records(&deltas, &fifth),
        records(&[
            (&node_key(64, low), "put"),
            (&both, "remove"),
            (&above, "part"),
            (&node_key(64, high), "remove"),
            (&root_row, "part"),
        ]),
        "the lower account first: the fork of the two is made, and removed"
    );

    // Each of those deltas is what the header of the next block names.
    let sixth = node.produce(Vec::new());
    for (block, next) in [(&fourth, &fifth), (&fifth, &sixth)] {
        let bytes = deltas.bytes(&id_of(block)).unwrap().expect("the delta");
        assert_eq!(
            next.block.header.previousDelta,
            Some(state_delta::reference(&bytes)),
            "the next header names the delta"
        );
    }
}

// ── A tree that came by state deltas, and a fork that is left ───────────────

/// The two accounts that part at the lowest bit: their fork is the node
/// `(63, LOW)`.
const LOW: u64 = 0x1000;
const HIGH: u64 = 0x1001;

/// A chain of the blocks 2 to 8, made by a node that has state deltas:
/// the blocks, the delta of each, and every row of the `native` database
/// after each (index 0 is block 2).
///
/// Block 3 gives leaves to alice (a code row and two entries), bob, carol
/// (an entry alone) and `LOW`. Block 4 changes alice's code row, gives bob
/// an entry of kind 3 and puts `HIGH`, which makes the fork of `LOW` and
/// `HIGH`. Block 5 removes bob's code row (his leaf stays, for the
/// entry), carol's entry (her leaf goes) and `LOW`'s code row (its leaf
/// goes, and the fork of the two with it). Block 6 writes nothing. Blocks
/// 7 and 8 are for a node that was brought to block 6 and runs them:
/// block 7 changes `HIGH`'s leaf, puts `LOW` back (the fork of the two
/// again, beside a leaf that came), removes bob's leaf and gives carol a
/// code row; block 8 removes `HIGH` (the fork goes) and changes alice's
/// entries.
struct Served {
    blocks: Vec<SignedBlock>,
    deltas: Vec<Vec<u8>>,
    natives: Vec<Table>,
}

fn served(name: &str) -> Served {
    let mut producer = Node::new(name);
    let made = Rc::new(StateDeltas::new(producer.shared.share(), None).unwrap());
    *producer.system_context.state_deltas.borrow_mut() = Some(made.clone());
    let (alice, bob, carol) = (named("alice"), named("bob"), named("carol"));
    let writes = [
        Vec::new(),
        vec![
            put_code(alice, [0x11; 32].into(), 0, 1),
            put_entries(alice, &[(1, [0x12; 32].into()), (2, [0x13; 32].into())]),
            put_code(bob, [0x21; 32].into(), 0, 1),
            put_entries(carol, &[(1, [0x31; 32].into())]),
            put_code(LOW, [0x41; 32].into(), 0, 1),
        ],
        vec![
            put_code(alice, [0x14; 32].into(), 0, 1),
            put_entries(bob, &[(3, [0x22; 32].into())]),
            put_code(HIGH, [0x42; 32].into(), 0, 1),
        ],
        vec![remove_code(bob), put_entries(carol, &[]), remove_code(LOW)],
        Vec::new(),
        vec![
            put_code(HIGH, [0x43; 32].into(), 0, 1),
            put_code(LOW, [0x44; 32].into(), 0, 1),
            put_entries(bob, &[]),
            put_code(carol, [0x32; 32].into(), 0, 1),
        ],
        vec![
            remove_code(HIGH),
            put_entries(alice, &[(1, [0x15; 32].into())]),
        ],
    ];
    let mut served = Served {
        blocks: Vec::new(),
        deltas: Vec::new(),
        natives: Vec::new(),
    };
    for (n, ops) in writes.iter().enumerate() {
        let number = n + 2;
        let block = if ops.is_empty() {
            producer.produce(Vec::new())
        } else {
            producer.produce(vec![script(n as u32, ops)])
        };
        assert_eq!(block.block.header.blockNum as usize, number);
        assert_eq!(
            scripts(&block),
            usize::from(!ops.is_empty()),
            "block {number}: its writes are in it"
        );
        check(&producer, &block, &format!("the producer's block {number}"));
        let delta = made.bytes(&id_of(&block)).unwrap().expect("the delta");
        if let Some(before) = served.deltas.last() {
            assert_eq!(
                block.block.header.previousDelta,
                Some(state_delta::reference(before)),
                "block {number} names the delta of the block before"
            );
        }
        served.blocks.push(block);
        served.deltas.push(delta);
        served.natives.push(producer.native());
    }
    // What the deltas carry of the tree: forks and leaves that are put,
    // that are removed, and a block that brings no row of it.
    let kinds = |number: usize| tree_kinds(&served.deltas[number - 2]);
    let fork = hex(&node_key(63, LOW));
    assert_eq!(kinds(4).get(&fork), Some(&"put"));
    assert_eq!(kinds(5).get(&fork), Some(&"remove"));
    assert_eq!(kinds(5).get(&hex(&node_key(64, LOW))), Some(&"remove"));
    assert_eq!(kinds(5).get(&hex(&node_key(64, carol))), Some(&"remove"));
    assert!(kinds(6).is_empty(), "block 6 brings no row of the tree");
    served
}

/// Every row of the `native` database in the state of a store's head.
fn native_of(shared: &SharedDatabase) -> Table {
    let database = Database::new(shared.clone(), shared.get_head());
    let _reading = database.start_read().unwrap();
    common::scan(&database, DbId::Native).into_iter().collect()
}

/// What a state that CAME is held to, the state of `block` that was not
/// made by running the block: the tree its own code rows and rows of code
/// entries give has the root of the block's header; its rows of table 33
/// are that tree's and no other; and it is the producer's state of that
/// block row for row, table 33 and every other row of `native`.
fn came(native: &Table, block: &SignedBlock, producers: &Table, what: &str) {
    let expected = tree(&leaves(native));
    assert_eq!(
        block.block.header.deploymentRoot.map(|root| hex(&root[..])),
        Some(hex(&expected.root[..])),
        "{what}: the root in the header is the root of the tree its rows give"
    );
    let rows: BTreeMap<String, String> = expected
        .rows
        .iter()
        .map(|(key, value)| (hex(key), hex(value)))
        .collect();
    assert_eq!(table(native), rows, "{what}: the rows of table 33");
    assert_eq!(
        table(native),
        table(producers),
        "{what}: table 33, row for row with the producer's"
    );
    assert!(
        native == producers,
        "{what}: {} rows of native, the producer has {}, and they are not the same",
        native.len(),
        producers.len()
    );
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

/// A node that was brought to `blocks[at]` is sent the blocks after it,
/// which it runs. Each ends with the root of its header on the rows that
/// came, and leaves the producer's state row for row. (The node has state
/// deltas: it takes block 8 only if the delta it made of block 7 is the
/// one block 8's header names.)
fn runs_the_blocks_after(mut node: Node, served: &Served, at: usize, what: &str) {
    assert_eq!(
        node.head(),
        id_of(&served.blocks[at]),
        "{what}: the node starts at the block it was brought to"
    );
    check(&node, &served.blocks[at], what);
    for (block, producers) in served.blocks.iter().zip(&served.natives).skip(at + 1) {
        let number = block.block.header.blockNum;
        let result = node.receive(block);
        assert_eq!(
            result,
            Ok(Some(id_of(block))),
            "{what}: block {number}; rejected: {:?}; the store failed: {:?}",
            node.db.last_rejected.as_ref().map(|(_, why)| why),
            node.db.store_failed()
        );
        check(&node, block, &format!("{what}: block {number}"));
        assert!(
            node.native() == *producers,
            "{what}: after block {number} the rows of native are not the producer's"
        );
    }
    assert_eq!(node.db.store_failed(), None);
}

/// A NODE THAT WAS BROUGHT TO A BLOCK BY STATE DELTAS HAS THE TREE ROW FOR
/// ROW, AND ENDS THE NEXT BLOCK WITH ITS ROOT. The rows of the tree travel
/// in the deltas as any row does. Where a delta is applied the root row
/// alone is compared with the head's root (`state_deltas.rs`): the forks
/// and the leaves are held to their form and are not walked. So what
/// holds them is this: a store with no state is given the deltas of the
/// blocks 2 to 6 of [`served`], one by one, each with the header of the
/// block after it. After each, the state is the producer's row for row,
/// and its rows of table 33 are the tree its own code rows give, with the
/// root of that block's header: after the delta that puts a fork, the one
/// that removes a fork and two leaves, and the one that brings no row of
/// the tree. The store is then opened as a node and sent blocks 7 and 8.
/// The end of block 7 changes a leaf under forks that came by a delta,
/// makes a fork beside a leaf that came and removes a leaf that came; the
/// node takes both blocks, each with the root of its header.
#[test]
fn a_node_joined_by_state_deltas_has_the_tree_and_ends_the_next_block_with_its_root() {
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
            let number = i + 2;
            let joined = match state_deltas::apply_block_delta(
                &system_context,
                &writer,
                &served.deltas[i],
                &served.blocks[i + 1].block.header,
                Some(&kept),
            ) {
                Ok(joined) => joined,
                Err(error) => panic!("the delta of block {number}: {error}"),
            };
            assert_eq!(joined.head.blockId, id_of(&served.blocks[i]));
            came(
                &native_of(&shared),
                &served.blocks[i],
                &served.natives[i],
                &format!("after the delta of block {number}"),
            );
            head = Some(joined.head);
        }
        state_deltas::finish_join(&system_context, &writer, &head.expect("a head")).unwrap();
    }
    runs_the_blocks_after(open_joined(scratch), &served, TO, "joined by deltas");
}

/// THE SAME OF A NODE THAT WAS BROUGHT TO A BLOCK BY A DELTA SET. The set
/// at block 6 of [`served`] is made by the merge: the base, which is the
/// deltas of the blocks 2 to 4 merged, and the deltas of the blocks 5 and
/// 6 merged. The base has puts alone, the fork of `LOW` and `HIGH` among
/// them; the merged delta after it removes that fork and the two leaves
/// that go in block 5. A store with no state is given the set, with the
/// delta of block 6 and the header of block 7 that names it. Its state is
/// the producer's at block 6 row for row, its rows of table 33 are the
/// tree its own rows give, and the root row names the root of block 6's
/// header, which is what the set's check of its root row passes on. The
/// store is then opened as a node and sent blocks 7 and 8, as above.
#[test]
fn a_node_joined_by_a_delta_set_has_the_tree_and_ends_the_next_block_with_its_root() {
    const CHECKPOINT: usize = 4;
    let served = served("set-served");
    let of = |blocks: std::ops::RangeInclusive<usize>| -> Vec<&[u8]> {
        served.deltas[blocks].iter().map(Vec::as_slice).collect()
    };
    let base = state_delta_merge::merge(&of(0..=2), true).unwrap();
    let after = state_delta_merge::merge(&of(3..=CHECKPOINT), false).unwrap();
    let fork = hex(&node_key(63, LOW));
    let in_base = tree_kinds(&base);
    assert!(
        in_base.values().all(|kind| *kind == "put") && in_base.contains_key(&fork),
        "the base puts the rows of the tree, the fork among them: {in_base:?}"
    );
    assert_eq!(tree_kinds(&after).get(&fork), Some(&"remove"));

    let scratch = Scratch::new("set-joined");
    {
        let shared = store(&scratch, OpenMode::CreateNew);
        let system_context = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let writer = shared.create_writer();
        let kept = state_deltas::directory_of(&shared.directory());
        let joined = match state_deltas::apply_set_with_head_delta(
            &system_context,
            &writer,
            &[&base, &after],
            served.blocks[CHECKPOINT].block.header.blockNum,
            &state_deltas::HeadDelta {
                bytes: &served.deltas[CHECKPOINT],
                next_header: &served.blocks[CHECKPOINT + 1].block.header,
                store: Some(&kept),
            },
        ) {
            Ok(joined) => joined,
            Err(error) => panic!("the set: {error}"),
        };
        assert_eq!(joined.head.blockId, id_of(&served.blocks[CHECKPOINT]));
        came(
            &native_of(&shared),
            &served.blocks[CHECKPOINT],
            &served.natives[CHECKPOINT],
            "after the set",
        );
        state_deltas::finish_join(&system_context, &writer, &joined.head).unwrap();
    }
    runs_the_blocks_after(open_joined(scratch), &served, CHECKPOINT, "joined by a set");
}

/// A NODE THAT LEAVES A FORK FOR A LONGER ONE HAS THE TREE OF THE FORK IT
/// IS ON. Two producers have the same blocks 2 and 3 and each makes a
/// block 4 of its own, with other code rows for the same accounts: on one
/// fork alice's code row is one thing, bob gets a code row and dave's
/// entries change; on the other alice's code row is another thing, carol
/// gets a code row and dave loses both his rows, and its block 5 puts two
/// accounts that part at the lowest bit. A third node takes the first
/// fork's block 4 and has that fork's tree. It is then sent the other
/// fork's blocks 4 and 5 and goes over to it: the block's end starts from
/// the root of block 3, not from the root of the fork that is left; its
/// state is the other producer's row for row; bob and dave, whose leaves
/// were the left fork's, have none. A block more on that fork, which gives
/// bob a code row after all, is taken with the root of its header.
#[test]
fn a_node_that_leaves_a_fork_has_the_tree_of_the_fork_it_is_on() {
    let (alice, bob, carol, dave) = (named("alice"), named("bob"), named("carol"), named("dave"));
    let mut a = Node::new("fork-left");
    let first = a.produce(Vec::new());
    let third = a.produce(vec![script(
        1,
        &[
            put_code(alice, [0x11; 32].into(), 0, 1),
            put_code(dave, [0x41; 32].into(), 0, 1),
            put_entries(dave, &[(1, [0x42; 32].into())]),
        ],
    )]);
    assert_eq!(scripts(&third), 1);
    let mut b = Node::new("fork-taken");
    let mut c = Node::new("fork-follower");
    for node in [&mut b, &mut c] {
        for block in [&first, &third] {
            assert_eq!(node.receive(block), Ok(Some(id_of(block))));
        }
    }

    let left = a.produce(vec![script(
        2,
        &[
            put_code(alice, [0xa1; 32].into(), 0, 1),
            put_code(bob, [0xa2; 32].into(), 0, 1),
            put_entries(dave, &[(1, [0xa3; 32].into()), (2, [0xa4; 32].into())]),
        ],
    )]);
    let fourth = b.produce(vec![script(
        3,
        &[
            put_code(alice, [0xb1; 32].into(), 0, 1),
            put_code(carol, [0xb2; 32].into(), 0, 1),
            remove_code(dave),
            put_entries(dave, &[]),
        ],
    )]);
    let fifth = b.produce(vec![script(
        4,
        &[
            put_code(LOW, [0xb3; 32].into(), 0, 1),
            put_code(HIGH, [0xb4; 32].into(), 0, 1),
            put_entries(alice, &[(2, [0xb5; 32].into())]),
        ],
    )]);
    for block in [&left, &fourth, &fifth] {
        assert_eq!(scripts(block), 1);
    }
    assert_eq!(left.block.header.blockNum, fourth.block.header.blockNum);
    assert_eq!(left.block.header.previous, fourth.block.header.previous);
    assert_ne!(
        left.block.header.deploymentRoot,
        fourth.block.header.deploymentRoot
    );

    // The first fork.
    assert_eq!(c.receive(&left), Ok(Some(id_of(&left))));
    check(&c, &left, "on the first fork");
    assert!(c.native() == a.native());
    assert!(leaves(&c.native()).contains_key(&bob));

    // The other, which is longer. (Which block 4 is the head between the
    // two is the fork database's choice and is not held here.)
    let between = c.receive(&fourth);
    assert!(
        matches!(between, Ok(None)) || between == Ok(Some(id_of(&fourth))),
        "the other fork's block 4: {between:?}; the store failed: {:?}",
        c.db.store_failed()
    );
    let result = c.receive(&fifth);
    assert_eq!(
        result,
        Ok(Some(id_of(&fifth))),
        "the other fork's block 5; rejected: {:?}; the store failed: {:?}",
        c.db.last_rejected.as_ref().map(|(_, why)| why),
        c.db.store_failed()
    );
    check(&c, &fifth, "on the longer fork");
    assert!(
        c.native() == b.native(),
        "the rows of native are not the other producer's"
    );
    let on = leaves(&c.native());
    assert!(
        !on.contains_key(&bob) && !on.contains_key(&dave),
        "a leaf of the fork that was left is there"
    );
    assert!(on.contains_key(&carol) && on.contains_key(&HIGH));

    // A block on it.
    let sixth = b.produce(vec![script(
        5,
        &[
            put_code(bob, [0xb6; 32].into(), 0, 1),
            remove_code(HIGH),
            put_code(alice, [0xb7; 32].into(), 0, 1),
        ],
    )]);
    assert_eq!(scripts(&sixth), 1);
    assert_eq!(c.receive(&sixth), Ok(Some(id_of(&sixth))));
    check(&c, &sixth, "a block on the longer fork");
    assert!(c.native() == b.native());
    assert_eq!(c.db.store_failed(), None);
}

// ── A tree that came by a snapshot ──────────────────────────────────────────

/// A node that has state deltas, as the producer of [`served`] has. What
/// the producers of such a chain sign of a state names the state delta of
/// the state's block, and a node that has state deltas takes no snapshot
/// whose signed checksum does not.
fn with_deltas(name: &str) -> Node {
    let node = Node::new(name);
    let deltas = StateDeltas::new(node.shared.share(), None).unwrap();
    *node.system_context.state_deltas.borrow_mut() = Some(Rc::new(deltas));
    node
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
    let mut node = with_deltas(name);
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

/// A NODE THAT JOINED BY A SNAPSHOT HAS THE TREE ROW FOR ROW, AND ENDS THE
/// NEXT BLOCK WITH ITS ROOT. The rows of the tree travel in a snapshot as
/// any row of `native` does. Where a snapshot is applied two rows are
/// read first, the status row and the root row, which must name the root
/// of the head's header; the forks and the leaves are not walked. What
/// holds them is the checksum of the whole state that the producers
/// signed.
///
/// A node that ran the blocks 2 to 4 of [`served`] gives what a sender
/// gives: the headers of its block log, the parts of the state of its
/// head from the sender of a snapshot, and the checksum it computes of
/// that state. The state has the fork of `LOW` and `HIGH`. A new node
/// takes them through its light check, the loader and `apply_snapshot`.
/// Its state is then the producer's at block 4 row for row, and its rows
/// of table 33 are the tree its own code rows give, with the root of
/// block 4's header. It is sent the blocks 5 to 8 and runs them on the
/// rows that came: block 5 changes bob's leaf under forks that came and
/// removes two leaves, and with them the fork of the two; block 7 makes
/// that fork again and changes the leaf beside it, which came; block 8
/// removes it. Each is taken with the root of its header.
///
/// The same snapshot with one byte changed in the row of that fork (in
/// the hash by which it names its left child) is refused, for the
/// checksum, as what a peer sent: it is not the store's failure, and the
/// node is as it was, at no block and with no row.
#[test]
fn a_node_joined_by_a_snapshot_has_the_tree_and_ends_the_next_block_with_its_root() {
    const AT: usize = 2;
    let served = served("snapshot-served");
    let block = &served.blocks[AT];
    let mut source = with_deltas("snapshot-source");
    for given in &served.blocks[..=AT] {
        assert_eq!(source.receive(given), Ok(Some(id_of(given))));
    }
    assert!(source.native() == served.natives[AT]);
    let sent = sent(&source);
    assert_eq!(sent.head, id_of(block));
    assert_eq!(
        sent.hash.headDelta,
        Some(state_delta::reference(&served.deltas[AT])),
        "what is signed names the delta of block 4"
    );
    // What travels of the tree: every row of table 33 of that state, the
    // fork of the two among them.
    let fork = node_key(63, LOW);
    let travelled: Table = sent
        .parts
        .iter()
        .filter(|part| part.db == DbId::Native)
        .flat_map(|part| part.rows.iter().cloned())
        .collect();
    assert_eq!(table(&travelled), table(&served.natives[AT]));
    assert!(travelled.contains_key(&fork));

    let (node, taken) = takes("snapshot-joined", &sent);
    assert_eq!(taken, Ok(Some(id_of(block))), "the snapshot");
    came(
        &node.native(),
        block,
        &served.natives[AT],
        "after the snapshot",
    );
    runs_the_blocks_after(node, &served, AT, "joined by a snapshot");

    // One byte of the fork's row is another.
    let mut changed = sent.clone();
    let row = changed
        .parts
        .iter_mut()
        .flat_map(|part| part.rows.iter_mut())
        .find(|row| row.0 == fork)
        .expect("the fork's row");
    assert_eq!(row.1.len(), 82);
    row.1[40] ^= 1;
    let (node, taken) = takes("snapshot-changed", &changed);
    let Err(ForkError::Other(error)) = taken else {
        panic!("a snapshot with a changed row of the tree: {taken:?}");
    };
    assert!(
        error.to_string().contains("State checksum does not match"),
        "{error}"
    );
    assert!(matches!(error, Error::Other(_)), "{error:?}");
    assert_eq!(node.db.store_failed(), None);
    assert_eq!(node.db.get_head_state().block_num(), 1);
    assert!(node.native().is_empty());
}

// ── The numbers that are no account ─────────────────────────────────────────

/// What a node says of a code row whose account has primary 0.
const CODE_ROW_OF_NO_ACCOUNT: &str = "CodeRow is of no account: the primary of its account is 0";

/// What the library's check says of a row of code entries of one.
const CODE_ENTRIES_OF_NO_ACCOUNT: &str =
    "CodeEntriesRow is of an account whose primary is 0, which is no account";

/// What a node says of a first block with a service of such a number.
const NO_ACCOUNT: &str = "an account whose primary is 0 is no account";

/// AN ACCOUNT WHOSE PRIMARY IS 0 IS NO ACCOUNT, AND A CODE ROW OF ONE IS
/// REFUSED WHERE IT IS WRITTEN. The primary of a number is the number with
/// its lowest 8 bits made zero, so these are the numbers 0 to 255: no
/// name's spelling is one of them (1 to 255 have a text all the same, the
/// sub-numbers of the null primary: `#aaaaaaaaaaaaa+1` to
/// `#aaaaaaaaaaaaa+255`). A transaction that puts a code row of 0, of 1 or
/// of 255 fails with the node's word for it and is not in its block; the
/// block has the root of the block before and no row is left. The same
/// row for 256, the first number that is an account, is taken and has its
/// leaf.
#[test]
fn a_code_row_of_no_account_is_refused_at_the_write() {
    let mut node = Node::new("no-account-code");
    let first = node.produce(Vec::new());
    let root = check(&node, &first, "the first block");
    for (n, account) in [0_u64, 1, 255].into_iter().enumerate() {
        let put = script(n as u32 + 1, &[put_code(account, [0x11; 32].into(), 0, 1)]);
        let (block, failed) = node.produce_one(put);
        let failed = failed.unwrap_or_else(|| panic!("number {account}: the row was taken"));
        assert!(
            failed.contains(CODE_ROW_OF_NO_ACCOUNT),
            "number {account}: {failed}"
        );
        assert_eq!(
            hex(&check(&node, &block, "a row refused")[..]),
            hex(&root[..])
        );
        assert!(!node.native().contains_key(&code_key(account)));
    }
    let (block, failed) = node.produce_one(script(9, &[put_code(256, [0x11; 32].into(), 0, 1)]));
    assert_eq!(failed, None, "256 is an account");
    assert_ne!(
        hex(&check(&node, &block, "the row of 256")[..]),
        hex(&root[..])
    );
    assert!(node.native().contains_key(&node_key(64, 256)));
}

/// AND A ROW OF CODE ENTRIES OF ONE IS REFUSED WHERE IT IS WRITTEN. A
/// transaction that puts a row of code entries (native table 34) of 0, of
/// 1 or of 255, in every other way a row the check admits, fails with the
/// check's word for it and is not in its block; the same row for 256 is
/// taken and has its leaf. (The check and its words are the library's,
/// `CodeEntriesRow::canonical`: the one check the service that writes the
/// rows makes too.)
#[test]
fn a_row_of_code_entries_of_no_account_is_refused_at_the_write() {
    let mut node = Node::new("no-account-entries");
    let first = node.produce(Vec::new());
    let root = check(&node, &first, "the first block");
    let put = |n: u32, account: u64| {
        let row = CodeEntriesRow {
            account: AccountNumber::new(account),
            entries: vec![CodeEntry {
                kind: 1,
                hash: [0x12; 32].into(),
            }],
        };
        script(n, &[Op::Put(entries_key(account), psio::to_pssz(&row))])
    };
    for (n, account) in [0_u64, 1, 255].into_iter().enumerate() {
        let (block, failed) = node.produce_one(put(n as u32 + 1, account));
        let failed = failed.unwrap_or_else(|| panic!("number {account}: the row was taken"));
        assert!(
            failed.contains(CODE_ENTRIES_OF_NO_ACCOUNT),
            "number {account}: {failed}"
        );
        assert_eq!(
            hex(&check(&node, &block, "a row refused")[..]),
            hex(&root[..])
        );
        assert!(!node.native().contains_key(&entries_key(account)));
    }
    let (block, failed) = node.produce_one(put(9, 256));
    assert_eq!(failed, None, "256 is an account");
    assert_ne!(
        hex(&check(&node, &block, "the row of 256")[..]),
        hex(&root[..])
    );
    assert!(node.native().contains_key(&node_key(64, 256)));
}

/// THE FIRST BLOCK HAS NO SERVICE OF SUCH A NUMBER. A first block whose
/// transaction names a service of 0, of 1 or of 255 beside `transact`
/// fails with the node's word for it; one that names a service of 256 is
/// a chain's first block, and 256 has its leaf.
#[test]
fn the_first_block_refuses_a_service_of_no_account() {
    let first_block_with = |account: u64| -> (Node, Result<(), String>) {
        let mut node = Node::new(&format!("no-account-first-{account}"));
        let producer: AccountNumber = "prod".parse().unwrap();
        let head = node.db.get_head_state().block_num();
        node.db.start_block(time(head), producer, 1, 0).unwrap();
        let bc = node.db.get_block_context().unwrap().clone();
        let (_trace, result) = bc.push_transaction(genesis_with(&[account]), true, true);
        (node, result.map_err(|e| e.to_string()))
    };
    for account in [0, 1, 255] {
        let (_node, result) = first_block_with(account);
        let failed = result.expect_err("the first block was made");
        assert!(failed.contains(NO_ACCOUNT), "number {account}: {failed}");
    }
    let (mut node, result) = first_block_with(256);
    assert_eq!(result, Ok(()), "256 is an account");
    let state = node.db.finish_block().expect("the first block");
    let stored = node.db.get(state.block_id()).unwrap().expect("the block");
    check(&node, &stored.block, "a first block with a service of 256");
    assert!(node.native().contains_key(&node_key(64, 256)));
    assert_eq!(leaves(&node.native()).len(), 2);
}

/// The proof of `account` in the tree these rows of table 33 are: the
/// mask of the bits at which a fork is on the way to its leaf, and the
/// hash of the other child of each, from the leaf upward.
fn proof_path(rows: &Table, account: u64) -> (u64, Vec<Hash>) {
    let root = &rows[&[TREE[0], TREE[1], 0][..]];
    let (mut prefix, mut len) = (u64::from_be_bytes(root[..8].try_into().unwrap()), root[8]);
    let (mut mask, mut siblings) = (0_u64, Vec::new());
    while len < 64 {
        let fork = &rows[&node_key(len, prefix)];
        let bit = 63 - len;
        let (taken, other) = if (account >> bit) & 1 == 0 {
            (&fork[..41], &fork[41..])
        } else {
            (&fork[41..], &fork[..41])
        };
        mask |= 1 << bit;
        siblings.push(other[9..].try_into().unwrap());
        (prefix, len) = (u64::from_be_bytes(taken[..8].try_into().unwrap()), taken[8]);
    }
    assert_eq!(prefix, account, "the tree has the account's leaf");
    siblings.reverse();
    (mask, siblings)
}

/// IT IS THE TREE'S RULE THAT KEEPS THE NUMBERS 1 TO 255 OUT, NOT THE
/// FORM OF A PROOF. The form of a proof has a floor of its own, the
/// number 0; it has a place for any other number. So that no proof of a
/// number that is no account checks against the root of a chain is held
/// by the tree: the end of a block gives such a number no leaf, whatever
/// rows the state holds for it.
///
/// A node's state is given, while the node is down, a code row for 0, for
/// 1 and for 255: rows no write lets in. A block then has the end of the
/// block meet each (it removes the row of code entries none of them has)
/// and changes one account's code row. The end of the block looks at that
/// one account and at no other; the tree is the tree of the accounts, and
/// the node proves 1 and 255 absent. A proof of each made by hand, of the
/// tree the same rows would give if the number were an account, is a
/// right proof of that tree, and does not check against the root the
/// block's header carries.
#[test]
fn a_number_that_is_no_account_has_no_leaf_whatever_rows_it_has() {
    let mut node = Node::new("no-account-tree");
    node.produce(Vec::new());
    let alice = named("alice");
    let third = node.produce(vec![script(1, &[put_code(alice, [0x11; 32].into(), 0, 1)])]);
    check(&node, &third, "two leaves");
    let numbers = [0_u64, 1, 255];
    let code = Rows {
        code: Some(([0x55; 32].into(), 0, 1)),
        entries: Vec::new(),
    };
    for number in numbers {
        let row = CodeRow {
            codeNum: AccountNumber::new(number),
            flags: 0,
            codeHash: [0x55; 32].into(),
            vmType: 0,
            vmVersion: 1,
        };
        node = node.with_row(&code_key(number), Some(&psio::to_pssz(&row)));
    }

    let mut ops: Vec<Op> = numbers
        .iter()
        .map(|number| Op::Remove(entries_key(*number)))
        .collect();
    ops.push(put_code(alice, [0x12; 32].into(), 0, 1));
    let before = work();
    let fourth = node.produce(vec![script(2, &ops)]);
    assert_eq!(scripts(&fourth), 1);
    let did = since(before);
    assert_eq!(
        (did.candidates, did.row_reads),
        (1, 2),
        "the one account and no other: {did:?}"
    );
    let root = check(&node, &fourth, "rows of numbers that are no account");
    let native = node.native();
    assert_eq!(leaves(&native).len(), 2, "transact and alice");

    for number in [1_u64, 255] {
        assert!(native.contains_key(&code_key(number)), "the row is there");
        assert!(!native.contains_key(&node_key(64, number)));
        {
            let database = Database::new(node.shared.clone(), node.db.get_head_revision());
            let _reading = database.start_read().unwrap();
            let proved =
                psinode_native::deployments::proof(&database, AccountNumber::new(number)).unwrap();
            assert_eq!(proved, Proved::Absent, "number {number}");
        }
        // By hand: the tree the same rows give if the number is an account.
        let (hashed, row) = leaf_of_any_number(number, &code).unwrap();
        let mut with = leaves(&native);
        with.insert(number, (sha256(&hashed), row));
        let would = tree(&with);
        let (mask, siblings) = proof_path(&would.rows, number);
        let proof = Proof {
            deployment: Deployment {
                account: number,
                site: [0; 32].into(),
                code: [0x55; 32].into(),
                vm: [0, 1],
            },
            mask,
            siblings,
        };
        assert_eq!(hex(&proof.deployment.leaf()[..]), hex(&sha256(&hashed)[..]));
        assert!(
            proof.verify(number, &would.root),
            "number {number}: the form of a proof has a place for it"
        );
        assert!(
            !proof.verify(number, &root),
            "number {number}: the tree of the chain has no leaf for it"
        );
    }
}

// ── Every header has the root ───────────────────────────────────────────────

/// What a node says of a header without the member.
const NO_ROOT: &str = "the header has no deploymentRoot";

/// EVERY CHAIN HAS THE RULE FROM ITS FIRST BLOCK, AND A BLOCK WHOSE HEADER
/// HAS NO ROOT IS NOT TAKEN. Nothing is set for the node that makes the
/// chain here: its first block has the root of the tree that block's own
/// writes leave. A node that is sent a block with the member taken out of
/// its header refuses it where the header is read: the first block of a
/// chain and a later one alike. Such a block gets no state and is never
/// executed. (The fork database knows the block itself by then, as it
/// knows any block whose header it refuses; sent again it is skipped and
/// has no state still.) And the code that executes a block refuses such a
/// block itself, whoever hands it one, before it applies anything of it.
#[test]
fn a_block_whose_header_has_no_root_is_not_taken() {
    let mut a = Node::new("rule-producer");
    let first = a.produce(Vec::new());
    let root = check(&a, &first, "the first block");
    let own = leaves(&a.native());
    assert_eq!(own.len(), 1, "the first block's one service");
    assert_eq!(
        first.block.header.deploymentRoot,
        Some(own.values().next().unwrap().0),
        "the first block has the root of the tree its writes leave"
    );
    assert_eq!(hex(&root[..]), hex(&own.values().next().unwrap().0[..]));
    let third = a.produce(vec![script(
        1,
        &[put_code(named("alice"), [0x11; 32].into(), 0, 1)],
    )]);
    check(&a, &third, "a leaf more");

    let without = |block: &SignedBlock| {
        let mut block = block.clone();
        block.block.header.deploymentRoot = None;
        block
    };
    let refused = |node: &mut Node, block: &SignedBlock, what: &str| {
        let head = node.head();
        let result = node.receive(block);
        let Err(ForkError::Other(error)) = &result else {
            panic!("{what}: the block was taken: {result:?}");
        };
        assert!(error.to_string().contains(NO_ROOT), "{what}: {error}");
        for sent_again in [false, true] {
            if sent_again {
                assert_eq!(node.receive(block), Ok(None), "{what}, sent again");
            }
            assert_eq!(node.head(), head, "{what}");
            assert!(
                node.db.get(&id_of(block)).unwrap().is_some(),
                "{what}: the block is known"
            );
            assert!(
                node.db.get_state(&id_of(block)).is_none(),
                "{what}: the block has no state"
            );
        }
    };
    // Where a block is executed: a block context given such a block.
    let executes = |node: &Node, block: &SignedBlock, what: &str| {
        let context = BlockContext::new(
            &node.system_context,
            node.db.get_head_revision(),
            node.db.writer().clone(),
            false,
        )
        .unwrap();
        let error = context
            .start_block(block.block.clone())
            .expect_err("the block was started");
        assert!(matches!(error, Error::Other(_)), "{what}: {error:?}");
        assert!(error.to_string().contains(NO_ROOT), "{what}: {error}");
    };

    let mut b = Node::new("rule-follower");
    executes(&b, &without(&first), "the first block, executed");
    refused(&mut b, &without(&first), "the first block");
    assert_eq!(b.receive(&first), Ok(Some(id_of(&first))));
    check(&b, &first, "the first block, as it was made");
    executes(&b, &without(&third), "a later block, executed");
    refused(&mut b, &without(&third), "a later block");
    assert_eq!(b.receive(&third), Ok(Some(id_of(&third))));
    check(&b, &third, "the later block, as it was made");
}
