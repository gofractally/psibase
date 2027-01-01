//! A block that breaks a rule of its header is refused by the node it is
//! sent to, on real fork databases and real block contexts: where the
//! block arrives (`ForkDb::insert_block`, then the choice of a head) and
//! where a block is executed (`fork_db::execute_block`).
//!
//! Here: a block whose header carries a deployment root that is there but
//! is not the root of the tree the block's own writes leave
//! (doc/consensus/deployment-directory.md; doc/consensus/header-v2.md,
//! rules 5 and 6). A header WITHOUT the root is
//! `tests/deployment_root.rs`, `a_block_whose_header_has_no_root_is_not_taken`.
//!
//! And: a block whose header's bytes are not exactly a packed header, at
//! the door where a block's bytes come in (`ForkDb::insert`;
//! doc/consensus/header-v2.md, L2 and L3). That the forms are no headers
//! for the functions that take a header's bytes is
//! `psinode-net/tests/block_header_v2.rs`; here a whole block with such a
//! header is handed to a node.
//!
//! The chain is the one of `tests/deployment_root.rs`, cut down to what
//! these cases need: a first block whose one service is a `transact` with
//! the privilege that puts the row of the `native` database a transaction
//! names. The put of a code row goes through the node's write checks and
//! is in a transaction of its block, so a second node that is sent the
//! block makes the same write and ends the block with the same tree.
//! The producer has no key: the empty signature is its signature of any
//! block, so a block whose header a test changed is signed as it stands.

mod common;
use common::Scratch;
use psibase::{
    sha256, AccountNumber, Action, BlockTime, Checksum256, CodeRow, GenesisActionData,
    GenesisService, SignedBlock, SignedTransaction, Tapos, Transaction,
};
use psinode_native::db::SharedDatabase;
use psinode_native::fork_db::{execute_block, ForkDb, ForkError};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;

// ── The chain ───────────────────────────────────────────────────────────────

/// A `transact` that makes the one put a transaction carries after the
/// marker `PUT!`, on the `native` database: `klen key vlen(2) value`. A
/// transaction without the marker (the first block's, `startBlock`) does
/// nothing.
const TRANSACT: &str = r#"
(module
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (memory (export "memory") 2)
  ;; (the transaction is placed at 1024 for processTransaction)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "processTransaction") (param $at i32) (param $size i32)
    (local $p i32) (local $end i32) (local $klen i32) (local $v i32)
    (local.set $end (i32.add (i32.const 1024) (local.get $size)))
    (local.set $p (i32.const 1024))
    (block $found
      (loop $scan
        (if (i32.ge_u (i32.add (local.get $p) (i32.const 4)) (local.get $end)) (then (return)))
        (br_if $found (i32.eq (i32.load align=1 (local.get $p)) (i32.const 0x21545550)))
        (local.set $p (i32.add (local.get $p) (i32.const 1)))
        (br $scan)))
    (local.set $klen (i32.load8_u (i32.add (local.get $p) (i32.const 4))))
    (local.set $p (i32.add (local.get $p) (i32.const 5)))
    (local.set $v (i32.add (local.get $p) (local.get $klen)))
    ;; (the native database, no prefix, to read and to write)
    (drop (call $kvPut
      (call $kvOpen (i32.const 2) (i32.const 0) (i32.const 0) (i32.const 3))
      (local.get $p) (local.get $klen)
      (i32.add (local.get $v) (i32.const 2)) (i32.load16_u align=1 (local.get $v))
      (i32.const 0)))))
"#;

fn signed(transaction: Transaction) -> SignedTransaction {
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

/// The first block's transaction: `transact` and no other service.
fn genesis() -> SignedTransaction {
    let data = GenesisActionData {
        debug: None,
        memo: String::new(),
        services: vec![GenesisService::of_module(
            psibase::TRANSACTION_SERVICE,
            CodeRow::IS_PRIVILEGED,
            1,
            &wat::parse_str(TRANSACT).unwrap(),
        )],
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

/// A transaction that puts the code row of `account`, which gives the
/// account a leaf in the deployment tree.
fn puts_a_code_row(account: &str) -> SignedTransaction {
    let row = CodeRow {
        codeNum: AccountNumber::from_exact(account).unwrap(),
        flags: 0,
        codeHash: [0x11; 32].into(),
        vmType: 0,
        vmVersion: 1,
    };
    let (key, value) = (psio::to_key(&row.key()), psio::to_pssz(&row));
    let mut data = b"PUT!".to_vec();
    data.push(key.len() as u8);
    data.extend_from_slice(&key);
    data.extend_from_slice(&(value.len() as u16).to_le_bytes());
    data.extend_from_slice(&value);
    signed(Transaction {
        tapos: Tapos {
            expiration: psibase::TimePointSec::from_ticks(1),
            ..Default::default()
        },
        actions: vec![Action {
            rawData: data,
            ..Default::default()
        }],
        claims: Vec::new(),
    })
}

/// A node: a store and a fork database.
struct Node {
    system_context: Rc<SystemContext>,
    db: ForkDb,
    /// The last field: the folder is removed when the database in it has
    /// been closed.
    _scratch: Scratch,
}

impl Node {
    fn new(name: &str) -> Node {
        let scratch = Scratch::new(name);
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::CreateNew,
        )
        .unwrap();
        let system_context = Rc::new(SystemContext::new(
            shared,
            WasmCache::new(16, None).unwrap(),
        ));
        let mut db = ForkDb::new(system_context.clone()).unwrap();
        db.set_term(1);
        Node {
            system_context,
            db,
            _scratch: scratch,
        }
    }

    fn head(&self) -> Checksum256 {
        *self.db.get_head_state().block_id()
    }

    /// Produces the next block with these transactions (the first block
    /// with its own before them).
    fn produce(&mut self, transactions: Vec<SignedTransaction>) -> SignedBlock {
        let head = self.db.get_head_state().block_num();
        let producer: AccountNumber = "prod".parse().unwrap();
        let time = BlockTime::from_ticks(1_800_000_000 + head);
        self.db
            .start_block(time, producer, 1, if head < 2 { 0 } else { head })
            .unwrap();
        if head < 2 {
            let bc = self.db.get_block_context().unwrap().clone();
            let (trace, result) = bc.push_transaction(genesis(), true, true);
            result.unwrap_or_else(|e| panic!("the first block: {e}\n{trace}"));
        }
        for transaction in transactions {
            self.db.push_transaction(transaction).unwrap();
        }
        let state = self.db.finish_block().expect("a block");
        assert_eq!(self.db.store_failed(), None);
        let stored = self.db.get(state.block_id()).unwrap().expect("the block");
        (*stored.block).clone()
    }

    /// Takes a block from another node. What the fork database made of
    /// it: the id of the new head, if the head moved.
    fn receive(&mut self, block: &SignedBlock) -> Result<Option<Checksum256>, ForkError> {
        self.db
            .insert_block(block.clone())
            .map_err(ForkError::Other)?;
        self.chooses_a_head()
    }

    /// The fork database chooses a head among the blocks it has: the id
    /// of the new head, if the head moved.
    fn chooses_a_head(&mut self) -> Result<Option<Checksum256>, ForkError> {
        self.db
            .async_switch_fork(&mut |_, _| Ok(()))
            .map(|head| head.map(|info| info.blockId))
    }
}

fn id_of(block: &SignedBlock) -> Checksum256 {
    psibase::block_id(&block.block.header)
}

/// The first two blocks of a chain, from the node that made them: the
/// first, whose one service gives the tree its first leaf, and one more,
/// in which a second account gets a code row and so the tree a second
/// leaf. The root of the second is not the root of the first.
fn two_blocks(name: &str) -> (SignedBlock, SignedBlock) {
    let mut producer = Node::new(name);
    let first = producer.produce(Vec::new());
    let later = producer.produce(vec![puts_a_code_row("alice")]);
    assert_eq!(producer.head(), id_of(&later));
    assert_eq!(
        later.block.transactions.len(),
        2,
        "the put is in the block, after the node's own transaction"
    );
    let (before, after) = (
        first.block.header.deploymentRoot.expect("a root"),
        later.block.header.deploymentRoot.expect("a root"),
    );
    assert_ne!(before, after, "the put moved the root");
    (first, later)
}

// ── A deployment root that is there and is not the tree's ───────────────────

/// What a node says of a block whose header is not the header its own
/// execution of the block ends with. The root is never copied from the
/// header that came (`BlockContext::write_revision` computes it from the
/// tree), so a root that is not the tree's gives the block another id
/// than the one it arrived under.
const NOT_THE_BLOCKS_ID: &str = "blockId does not match";

/// A BLOCK WHOSE HEADER CARRIES A DEPLOYMENT ROOT THAT IS NOT THE ROOT OF
/// THE TREE ITS WRITES LEAVE IS NOT TAKEN. The header has the member, so
/// the rule that every header has a root lets it through; and the block
/// is otherwise as its producer made it, with a signature that holds for
/// the header as it stands. Three wrong roots: the right one with its
/// first byte changed, with its last byte changed, and the root of the
/// block before (what a producer that did not look at the block's writes
/// would send). For the first block of a chain and for a later one.
///
/// WHERE IT ARRIVES the block is known and has a header state, as any
/// block whose header reads; the node executes it, ends it with the root
/// of its own tree, finds another id than the block's, and rejects it in
/// those words: the head stays where it was, the block never has an
/// executed state, and sent again it is skipped. WHERE IT IS EXECUTED
/// (`fork_db::execute_block`, whoever hands it the block) the failure is
/// the same words. And the block as it was made is taken afterwards.
///
/// Why it matters: the root is what a light client holds a proof of an
/// account's code against. A node that took the header's word for it
/// would sign and pass on a root that no state has.
#[test]
fn a_block_whose_header_has_a_root_that_is_not_the_trees_is_not_taken() {
    let (first, later) = two_blocks("wrong-root-producer");
    let root_of = |block: &SignedBlock| block.block.header.deploymentRoot.expect("a root");
    let with_root = |block: &SignedBlock, root: Checksum256| {
        let mut block = block.clone();
        block.block.header.deploymentRoot = Some(root);
        block
    };
    let byte_changed = |block: &SignedBlock, at: usize| {
        let mut root = root_of(block);
        root[at] ^= 1;
        with_root(block, root)
    };
    let wrong_first = [
        ("its first byte changed", byte_changed(&first, 0)),
        ("its last byte changed", byte_changed(&first, 31)),
    ];
    let wrong_later = [
        ("its first byte changed", byte_changed(&later, 0)),
        ("its last byte changed", byte_changed(&later, 31)),
        (
            "the root of the block before",
            with_root(&later, root_of(&first)),
        ),
    ];

    let refused = |node: &mut Node, block: &SignedBlock, what: &str| {
        let (id, head) = (id_of(block), node.head());
        assert_eq!(node.receive(block), Ok(None), "{what}: the head moved");
        assert_eq!(
            node.db.last_rejected,
            Some((id, NOT_THE_BLOCKS_ID.to_string())),
            "{what}"
        );
        for sent_again in [false, true] {
            if sent_again {
                assert_eq!(node.receive(block), Ok(None), "{what}, sent again");
            }
            assert_eq!(node.head(), head, "{what}");
            assert!(
                node.db.get(&id).unwrap().is_some(),
                "{what}: the block is known"
            );
            assert!(
                node.db
                    .get_state(&id)
                    .is_some_and(|state| state.revision.is_none()),
                "{what}: the block has a header state and was never executed to a state"
            );
        }
    };
    // Where a block is executed: on the state of the node's head.
    let executes = |node: &Node, block: &SignedBlock, what: &str| {
        let head = node.head();
        let failure = execute_block(
            &node.system_context,
            node.db.writer(),
            &node.db.get_head_state().clone(),
            block,
        )
        .err()
        .unwrap_or_else(|| panic!("{what}: the block was executed to a state"));
        assert_eq!(failure.error.to_string(), NOT_THE_BLOCKS_ID, "{what}");
        assert_eq!(node.head(), head, "{what}");
    };

    // A node that is sent the blocks.
    let mut follower = Node::new("wrong-root-follower");
    for (how, block) in &wrong_first {
        assert_ne!(id_of(block), id_of(&first));
        refused(&mut follower, block, &format!("the first block, {how}"));
    }
    assert_eq!(follower.receive(&first), Ok(Some(id_of(&first))));
    for (how, block) in &wrong_later {
        assert_ne!(id_of(block), id_of(&later));
        refused(&mut follower, block, &format!("a later block, {how}"));
    }
    assert_eq!(follower.receive(&later), Ok(Some(id_of(&later))));
    assert_eq!(
        follower.db.get_head_state().info.header.deploymentRoot,
        Some(root_of(&later)),
        "the head has the root its producer gave it"
    );

    // Nodes that are handed the blocks to execute, each on a state that
    // nothing else was executed on.
    for (how, block) in &wrong_first {
        let node = Node::new("wrong-root-executes-first");
        executes(&node, block, &format!("the first block, {how}, executed"));
    }
    for (how, block) in &wrong_later {
        let mut node = Node::new("wrong-root-executes-later");
        assert_eq!(node.receive(&first), Ok(Some(id_of(&first))));
        executes(&node, block, &format!("a later block, {how}, executed"));
    }
}

// ── Header bytes that are not exactly a packed header ───────────────────────

/// What `ForkDb::insert` says of bytes that read as a signed block and
/// are not the packing of the block read from them
/// (doc/consensus/header-v2.md, L3; `psibase::NOT_EXACT` after the
/// door's own word).
const NOT_A_PACKING: &str = "block: its bytes are not exactly the packing of what they hold";

/// What it says of a block whose header has 33 bytes where its root is:
/// no reader makes a root of them, so the refusal is the reader's.
const NOT_A_ROOT: &str = "block: pssz: optional<fixed> span mismatch";

fn le32(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "odd hex length");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// The first member of a packed record whose first member is of variable
/// size: its bytes lie from where the fixed part ends to where the second
/// member begins. A signed block's block, and a block's header.
fn first_member(record: &[u8]) -> &[u8] {
    let body = &record[4..];
    assert_eq!(le32(body, 0), le32(record, 0), "the first member is first");
    &body[le32(body, 0)..le32(body, 4)]
}

/// The same record with `member` for its first member. `later`: where in
/// the fixed part the offsets of the members after it lie; each moves by
/// what the first member grew.
fn with_first_member(record: &[u8], later: &[usize], member: &[u8]) -> Vec<u8> {
    let (fixed, body) = (le32(record, 0), &record[4..]);
    let was = first_member(record).len();
    let mut out = record[..4 + fixed].to_vec();
    for &at in later.iter().filter(|at| **at + 4 <= fixed) {
        let moved = (le32(body, at) + member.len() - was) as u32;
        out[4 + at..8 + at].copy_from_slice(&moved.to_le_bytes());
    }
    out.extend_from_slice(member);
    out.extend_from_slice(&body[fixed + was..]);
    out
}

/// The header's bytes as they lie in a packed signed block.
fn header_in(signed: &[u8]) -> &[u8] {
    first_member(first_member(signed))
}

/// The packed signed block with these bytes where its header's lay, and
/// nothing else of it changed: a signed block has the offsets of its
/// signature and of its consensus data after the block's; a block those
/// of its transactions and subjective data, the 32 bytes of `proofHash`,
/// then those of the sections it has.
fn with_header(signed: &[u8], header: &[u8]) -> Vec<u8> {
    let block = with_first_member(first_member(signed), &[4, 8, 44, 48, 52], header);
    with_first_member(signed, &[4, 8], &block)
}

/// A packed header with one more place after its own, holding `tail`: as
/// a later program that knew one more member would pack it. The header's
/// own places come after its 152 bytes of fixed-size members; each points
/// four bytes later.
fn with_a_place(header: &[u8], tail: &[u8]) -> Vec<u8> {
    let fixed = le32(header, 0);
    let mut out = ((fixed + 4) as u32).to_le_bytes().to_vec();
    out.extend_from_slice(&header[4..4 + fixed]);
    for at in (152..fixed).step_by(4) {
        let moved = (le32(&out, 4 + at) + 4) as u32;
        out[4 + at..8 + at].copy_from_slice(&moved.to_le_bytes());
    }
    out.extend_from_slice(&(header.len() as u32).to_le_bytes());
    out.extend_from_slice(&header[4 + fixed..]);
    out.extend_from_slice(tail);
    out
}

/// One byte after the header's last.
fn with_a_byte(header: &[u8]) -> Vec<u8> {
    [header, &[0]].concat()
}

/// Three of the forms of `refused` in
/// doc/consensus/vectors/block-header-v2.json, each as what makes it of a
/// header that has a deployment root and nothing after it (which is what
/// the header of a block is): the form's name, whether a reader that
/// skips places it does not know reads the form (the file's
/// `aReaderThatSkipsReadsIt`), and the making. Each making is held to the
/// file: of the file's header it makes the file's bytes, and the file
/// says of the form that it is one of those it refuses.
///
/// * a sixth place, which no node knows, holding the number 7;
/// * a sixth place holding nothing;
/// * a root of 33 bytes: the 32 and one byte 00 more.
#[allow(clippy::type_complexity)]
fn forms_of_the_vectors() -> Vec<(&'static str, bool, Box<dyn Fn(&[u8]) -> Vec<u8>>)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/block-header-v2.json");
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let field = |of: &serde_json::Value, name: &str| unhex(of[name].as_str().unwrap());
    let named = |list: &str, name: &str| {
        file[list]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["name"] == name)
            .unwrap_or_else(|| panic!("{list} of the vectors has no {name}"))
            .clone()
    };
    // The header the three are forms of: one with a root after an empty
    // place, as a block's has. (The file makes the form with 33 bytes of
    // the same header without its root, by giving the root's place those
    // bytes: the same bytes as this header and one more.)
    let with_root = field(
        &named("deploymentCases", "deploymentRoot-previousDelta"),
        "header",
    );
    let forms: Vec<(&'static str, Box<dyn Fn(&[u8]) -> Vec<u8>>)> = vec![
        (
            "unknownSixthAfterDeploymentRoot",
            Box::new(|header: &[u8]| with_a_place(header, &[7, 0, 0, 0])),
        ),
        (
            "sixthEmptyAfterDeploymentRoot",
            Box::new(|header: &[u8]| with_a_place(header, &[])),
        ),
        ("deploymentRootOf33Bytes", Box::new(with_a_byte)),
    ];
    forms
        .into_iter()
        .map(|(name, make)| {
            let form = named("refused", name);
            assert_eq!(make(&with_root), field(&form, "bytes"), "{name}");
            let skipped = form["aReaderThatSkipsReadsIt"].as_bool().unwrap();
            (name, skipped, make)
        })
        .collect()
}

/// A BLOCK WHOSE HEADER BYTES ARE NOT EXACTLY A PACKED HEADER IS REFUSED
/// AT THE DOOR, AND A BLOCK'S ID IS OF THE BYTES RECEIVED. A node is
/// handed (`ForkDb::insert`, which is what a block message's bytes are
/// given to) a block its producer made, whole and signed, with one thing
/// changed: where the header's bytes lay, a form of that same header that
/// the vectors say is no header. Two of the forms a reader that skips
/// unknown places reads as the very block the producer made, from bytes
/// that hash to another id: those are the dangerous ones, and the door
/// refuses them in its own words. The third no reader takes, and the door
/// refuses it with the reader's words. Nothing of a refused block is
/// kept, under the block's id or under the hash of the bytes that came,
/// and the head stays.
///
/// The kept side: the same block with its exact bytes is taken, its id
/// is the hash of the header's bytes as they lie in what was received
/// (the header has no `authCode`, so those bytes are what is hashed),
/// with the block's number over its first four bytes, and the bytes the
/// node keeps for its peers are the bytes that came.
///
/// Why it matters: were the door to take such bytes, one block would
/// have two byte strings. A node that hashed what it received and a node
/// that hashed what it read would name the block by different ids, and a
/// node that named it by the header it read would still store and send
/// on bytes that hash to the other.
#[test]
fn a_block_whose_header_is_not_exactly_a_packed_header_is_refused_at_the_door() {
    let (first, later) = two_blocks("inexact-header-producer");
    let mut node = Node::new("inexact-header-follower");
    assert_eq!(node.receive(&first), Ok(Some(id_of(&first))));
    let head = node.head();

    let exact = psio::to_pssz(&later);
    let header = header_in(&exact).to_vec();
    assert_eq!(header, psio::to_pssz(&later.block.header));
    assert_eq!(with_header(&exact, &header), exact);
    assert!(later.block.header.authCode.is_none());
    let hash_of = |header: &[u8]| {
        let mut id = sha256(header);
        id[..4].copy_from_slice(&later.block.header.blockNum.to_be_bytes());
        id
    };
    let id = hash_of(&header);

    let forms = forms_of_the_vectors();
    assert_eq!(
        forms.iter().map(|form| form.1).collect::<Vec<_>>(),
        [true, true, false],
        "which of the forms a reader that skips reads"
    );
    for &(name, skipped, ref make) in &forms {
        let inexact = make(&header);
        let bytes = with_header(&exact, &inexact);
        assert_eq!(header_in(&bytes), inexact, "{name}");
        // What a reader that skips makes of the bytes, and with it what
        // the door has to say of them.
        let read = psio::from_pssz::<SignedBlock>(&bytes);
        let words = if skipped {
            assert_eq!(read, Ok(later.clone()), "{name}: the same block");
            NOT_A_PACKING
        } else {
            assert!(read.is_err(), "{name}: no reader takes it");
            NOT_A_ROOT
        };
        assert_ne!(hash_of(&inexact), id, "{name}");

        let error = node
            .db
            .insert(&bytes)
            .expect_err(&format!("{name}: the block was taken"));
        assert_eq!(error.to_string(), words, "{name}");
        for of in [id, hash_of(&inexact)] {
            assert!(node.db.get(&of).unwrap().is_none(), "{name}: a block");
            assert!(node.db.get_state(&of).is_none(), "{name}: a state");
        }
        assert_eq!(node.chooses_a_head(), Ok(None), "{name}");
        assert_eq!(node.head(), head, "{name}");
    }

    assert_eq!(node.db.insert(&exact), Ok((Some(id), true)));
    assert_eq!(node.chooses_a_head(), Ok(Some(id)));
    assert_eq!(node.head(), id);
    assert_eq!(id, id_of(&later));
    let kept = node.db.get(&id).unwrap().expect("the block");
    assert_eq!(
        *kept.packed, exact,
        "the bytes that came are the bytes kept"
    );
}
