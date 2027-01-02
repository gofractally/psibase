//! The merkle service on a simulated chain: the header's root is the root
//! of what it keeps, a proof is found by emitter and key, and it verifies.

use crate::Wrapper;
use merkle_core::{leaf_hash, verify, Leaf, Receipt};
use psibase::*;

const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");

fn head(chain: &Chain) -> BlockHeader {
    chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap()
        .head
        .unwrap()
        .header
}

fn hex(bytes: &[u8]) -> String {
    merkle_core::hex(bytes)
}

fn emit(chain: &Chain, emitter: AccountNumber, key: &[u8], value: &[u8]) -> u32 {
    Wrapper::push_from(chain, emitter)
        .emit(0, key.to_vec(), value.to_vec(), 1)
        .get()
        .unwrap()
}

fn query(chain: &Chain, query: &str) -> serde_json::Value {
    chain
        .graphql(Wrapper::SERVICE, &format!("query {{ {query} }}"))
        .unwrap()
}

fn receipt(reply: &serde_json::Value, field: &str) -> Receipt {
    Receipt::from_json(
        reply["data"][field]
            .as_str()
            .unwrap_or_else(|| panic!("{reply}")),
    )
    .unwrap()
}

/// THE HEADER'S ROOT IS THE ROOT OF WHAT THE SERVICE KEEPS, for blocks
/// with 0, 1, 2, 3 and many merkle events; every event of every block has
/// a proof that verifies against that block's header; and the leaf is
/// (emitter, key, value), the emitter being who called.
#[psibase::test_case(packages("Merkle"))]
fn the_headers_root_is_the_root_of_the_blocks_events(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // Blocks are ended by this test, so that it says which events share one.
    let mut chain = chain;
    chain.set_auto_block_start(false);
    chain.new_account(ALICE)?;
    chain.new_account(BOB)?;
    let mut serial = 0u32;
    for count in [0u32, 1, 2, 3, 0, 17] {
        chain.start_block();
        let mut leaves = Vec::new();
        for n in 0..count {
            serial += 1;
            let leaf = Leaf {
                emitter: if n % 2 == 0 { ALICE } else { BOB },
                key: serial.to_le_bytes().to_vec(),
                value: vec![n as u8; n as usize],
            };
            assert_eq!(
                emit(&chain, leaf.emitter, &leaf.key, &leaf.value),
                n,
                "the place in the block's tree comes back"
            );
            leaves.push(leaf);
        }
        // The block is finished: it is the head, and a query reads it.
        chain.start_block();
        let header = head(&chain);
        let hashes: Vec<Checksum256> = leaves.iter().map(leaf_hash).collect();
        assert_eq!(
            header.eventMerkleRoot,
            merkle_core::partition_root(count as u64, merkle_core::root(&hashes)),
            "a block with {count} merkle events"
        );
        assert_eq!(count == 0, header.eventMerkleRoot == [0u8; 32]);

        // The block: the count, the root, and each leaf's emitter and hash.
        let told = query(
            &chain,
            &format!(
                "block(number: {}) {{ number count root leaves {{ emitter hash }} }}",
                header.blockNum
            ),
        );
        let seen: Vec<serde_json::Value> =
            leaves.iter().map(|leaf| serde_json::json!({ "emitter": leaf.emitter.to_string(), "hash": hex(&leaf_hash(leaf)[..]) })).collect();
        assert_eq!(
            told["data"]["block"],
            serde_json::json!({ "number": header.blockNum, "count": count, "root": hex(&header.eventMerkleRoot[..]), "leaves": seen })
        );

        for (n, leaf) in leaves.iter().enumerate() {
            let reply = query(
                &chain,
                &format!(
                    "proof(emitter: \"{}\", key: \"{}\")",
                    leaf.emitter,
                    hex(&leaf.key)
                ),
            );
            let receipt = receipt(&reply, "proof");
            let proven = verify(&receipt).unwrap();
            assert_eq!(
                (&proven.leaf, proven.block, &proven.header),
                (leaf, header.blockNum, &header)
            );
            assert_eq!(proven.block_id, psibase::block_id(&header));
            assert_eq!((receipt.event, receipt.count), (n as u32, count));
        }
    }
    Ok(())
}

/// THE KEY INDEX (events.md PB-E20): a key used again is a separate
/// event; both are kept; `proof` gives the latest, `proofAt` one exactly,
/// `events` their names, oldest first. And a proof is found by the
/// emitter and the key together: the same key under another emitter, or
/// another key, finds nothing.
#[psibase::test_case(packages("Merkle"))]
fn a_proof_is_found_by_emitter_and_key(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // Blocks are ended by this test, so that it says which events share one.
    let mut chain = chain;
    chain.set_auto_block_start(false);
    chain.new_account(ALICE)?;
    chain.new_account(BOB)?;
    chain.start_block();
    emit(&chain, ALICE, b"order-7", b"opened");
    emit(&chain, BOB, b"other", b"x");
    emit(&chain, ALICE, b"order-7", b"filled");
    chain.start_block();
    let first = head(&chain).blockNum;
    emit(&chain, ALICE, b"order-7", b"closed");
    chain.start_block();
    let second = head(&chain).blockNum;

    let key = hex(b"order-7");
    let names = query(
        &chain,
        &format!("events(emitter: \"alice\", key: \"{key}\") {{ block event }}"),
    );
    assert_eq!(
        names["data"]["events"],
        serde_json::json!([{ "block": first, "event": 0 }, { "block": first, "event": 2 }, { "block": second, "event": 0 }])
    );
    let refused = |q: &str| {
        query(&chain, q)["errors"][0]["message"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| panic!("not refused: {q}"))
    };
    let latest = receipt(
        &query(
            &chain,
            &format!("proof(emitter: \"alice\", key: \"{key}\")"),
        ),
        "proof",
    );
    let proven = verify(&latest).unwrap();
    assert_eq!(
        (
            proven.leaf.value.as_slice(),
            proven.block,
            latest.event,
            latest.count
        ),
        (b"closed".as_slice(), second, 0, 1)
    );
    // AN OLDER BLOCK'S EVENT: proven against that block's header, which
    // is not the head's.
    let exact = receipt(
        &query(
            &chain,
            &format!("proofAt(emitter: \"alice\", key: \"{key}\", block: {first}, event: 2)"),
        ),
        "proofAt",
    );
    let proven = verify(&exact).unwrap();
    assert_eq!(
        (
            proven.leaf.value.as_slice(),
            proven.block,
            exact.event,
            exact.count
        ),
        (b"filled".as_slice(), first, 2, 3)
    );
    assert_ne!(proven.header, head(&chain));
    // NOTHING OF A BLOCK'S BODY comes out of any query: a receipt's
    // header is the block's header alone (it packs to exactly what the
    // receipt carries, and has no transactions), and the service's schema
    // has no field that could hold one.
    assert_eq!(
        merkle_core::unhex(&exact.block.header).unwrap(),
        psio::to_pssz(&proven.header)
    );
    let fields = query(&chain, "__schema { types { name fields { name } } }").to_string();
    // (`proofs` is not in this list: it is the name of the query a carrier
    // asks, relay.md's, which gives the proofs of events and checkpoints,
    // nothing of a transaction's.)
    for body in [
        "transactions",
        "actions",
        "signedTransaction",
        "subjectiveData",
    ] {
        assert!(!fields.contains(body), "{body}");
    }
    assert_eq!(
        refused(&format!("proof(emitter: \"bob\", key: \"{key}\")")),
        "there is no event under this emitter and key"
    );
    assert_eq!(
        refused(&format!(
            "proof(emitter: \"alice\", key: \"{}\")",
            hex(b"order-8")
        )),
        "there is no event under this emitter and key"
    );
    // An event that exists, asked for under a key that is not its own.
    assert_eq!(
        refused(&format!(
            "proofAt(emitter: \"alice\", key: \"{}\", block: {second}, event: 0)",
            hex(b"other")
        )),
        "there is no such event under this emitter and key"
    );
    assert_eq!(
        query(
            &chain,
            &format!("events(emitter: \"bob\", key: \"{key}\") {{ block }}")
        )["data"]["events"],
        serde_json::json!([])
    );
    assert_eq!(
        refused("proof(emitter: \"alice\", key: \"xyz\")"),
        "a key is hex, at most 64 bytes"
    );
    Ok(())
}

/// What the service will not take, and who may reach the block's tree.
#[psibase::test_case(packages("Merkle"))]
fn the_tree_is_reached_through_emit_only(chain: psibase::Chain) -> Result<(), psibase::Error> {
    // Blocks are ended by this test, so that it says which events share one.
    let mut chain = chain;
    chain.set_auto_block_start(false);
    chain.new_account(ALICE)?;
    let refused = |thread: u8, key: Vec<u8>, days: u16| {
        Wrapper::push_from(&chain, ALICE)
            .emit(thread, key, vec![], days)
            .get()
            .unwrap_err()
            .to_string()
    };
    assert!(refused(1, vec![], 1).contains("thread 0"));
    assert!(refused(0, vec![0; 65], 1).contains("at most 64 bytes"));
    assert!(refused(0, vec![], 0).contains("1 to 30 days"));
    assert!(refused(0, vec![], 31).contains("1 to 30 days"));
    // Nobody but transact starts the tree's block or asks for its root,
    // and nobody but the merkle account opens it.
    let error = Wrapper::push_from(&chain, ALICE)
        .startBlock()
        .get()
        .unwrap_err();
    assert!(error.to_string().contains("only transact says"), "{error}");
    let error = Wrapper::push_from(&chain, ALICE)
        .saveMerkle()
        .get()
        .unwrap_err();
    assert!(error.to_string().contains("only transact asks"), "{error}");
    // Nobody but transact says whether it is the chain's event indexer.
    for indexer in [false, true] {
        let error = Wrapper::push_from(&chain, ALICE)
            .indexerSet(indexer)
            .get()
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("only transact says who the event indexer is"),
            "{error}"
        );
    }
    assert!(kept_tree(&chain).indexer);
    let error = Wrapper::push_from(&chain, ALICE).init().get().unwrap_err();
    assert!(
        error.to_string().contains("only the merkle account"),
        "{error}"
    );
    // Nor emit a merkle event past the merkle service.
    let error = psibase::services::events::Wrapper::push_from(&chain, ALICE)
        .event(
            psibase::EventDb::MerkleEvent,
            MethodNumber::from("happened"),
            vec![],
        )
        .get()
        .unwrap_err();
    assert!(error.to_string().contains("merkle.emit"), "{error}");
    chain.start_block();
    assert_eq!(head(&chain).eventMerkleRoot, [0u8; 32]);
    Ok(())
}

/// PROOFS ARE GIVEN WITH NO SESSION, on a node that otherwise sends a
/// signed-out visitor to sign in: a merkle event is public by declaration
/// and its proof is fetched by other chains and relayers, which cannot
/// sign in. Another service's query stays refused.
#[psibase::test_case(packages("Merkle"))]
fn a_proof_is_fetched_with_no_session_on_a_gated_node(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // Blocks are ended by this test, so that it says which events share one.
    let mut chain = chain;
    chain.set_auto_block_start(false);
    chain.new_account(ALICE)?;
    chain.start_block();
    emit(&chain, ALICE, b"k", b"v");
    chain.start_block();
    let block = head(&chain).blockNum;

    // Only a test node's own connection may say so: its vault is unlocked as a test node's is.
    chain.unlock_vault();
    let reply = chain.http(&HttpRequest {
        host: "x-http.psibase.io".into(),
        method: "PUT".into(),
        target: "/identity_gate".into(),
        contentType: "application/json".into(),
        body: br#"{"required":true}"#.to_vec().into(),
        headers: Vec::new(),
    })?;
    assert_eq!(reply.status, 200);

    // Another service's query: refused for nobody.
    let other = chain.post(
        account!("accounts"),
        "/graphql",
        HttpBody::graphql("query { __typename }"),
    )?;
    assert_eq!(other.status, 401, "the gate is on");

    // The merkle service's: answered, and the proof verifies.
    let found = receipt(
        &query(
            &chain,
            &format!("proof(emitter: \"alice\", key: \"{}\")", hex(b"k")),
        ),
        "proof",
    );
    assert_eq!(verify(&found).unwrap().block, block);
    let listed = query(
        &chain,
        &format!("blockEvents(block: {block}) {{ event emitter key value hash }}"),
    );
    assert_eq!(
        listed["data"]["blockEvents"],
        serde_json::json!([{ "event": 0, "emitter": "alice", "key": hex(b"k"), "value": hex(b"v"), "hash": hex(&leaf_hash(&Leaf { emitter: ALICE, key: b"k".to_vec(), value: b"v".to_vec() })[..]) }])
    );
    // It serves no page.
    assert_eq!(chain.get(Wrapper::SERVICE, "/")?.status, 404);
    Ok(())
}

/// THE NODE'S RECORD OF PRODUCER CHANGES, ASKED FROM A BLOCK IT HAS NO ROW
/// AT OR AFTER, IS AN EMPTY LIST (`producerChanges(from)`, which finds
/// "the first row at or after" a block): from a block far past the
/// chain's head, and from the greatest block number there is. The query
/// answers: opening the records and searching them is not refused.
///
/// (Only the empty search is reached here. The tester keeps none of these
/// records, which a node writes when a block is irreversible, and lets no
/// test write them, so the rows at the ends are read on a node only: the
/// relay's live runs.)
#[psibase::test_case(packages("Merkle"))]
fn producer_changes_from_past_the_last_record_are_none(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    chain.new_account(ALICE)?;
    chain.start_block();
    for from in [1_000_000u32, u32::MAX - 1, u32::MAX] {
        let reply = query(
            &chain,
            &format!("producerChanges(from: {from}) {{ start }}"),
        );
        assert_eq!(
            reply["data"]["producerChanges"],
            serde_json::json!([]),
            "from {from}: {reply}"
        );
    }
    Ok(())
}

/// One transaction of `emitter` that emits each of `keys`, in order.
fn emit_all(chain: &Chain, emitter: AccountNumber, keys: &[&[u8]]) {
    let mut trx = Transaction {
        tapos: Default::default(),
        actions: keys
            .iter()
            .map(|key| Wrapper::pack_from(emitter).emit(0, key.to_vec(), b"several".to_vec(), 1))
            .collect(),
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    assert_eq!(
        trace.error_text(),
        None,
        "{} events in one transaction",
        keys.len()
    );
}

/// THE ROOTS OF A FIXED RUN, BLOCK BY BLOCK. The header of every block
/// the run finishes, to block 770, is read, and the blocks whose event
/// root is not zero are the ones listed, with these roots. The run has a
/// block with three transactions of one event each, a block with one, a
/// checkpoint block (384) with no transaction, a checkpoint block (512)
/// with events of its own, a transaction with five events, and a range
/// (640 to 767) whose only event is a range-root leaf, so that its
/// checkpoint (768) carries none.
///
/// The roots listed were printed by this same run on the modules of
/// 72fe9cbebd, where the `events` service held the tree.
#[psibase::test_case(packages("Merkle"))]
fn the_roots_of_a_fixed_run_block_by_block(chain: psibase::Chain) -> Result<(), psibase::Error> {
    const ROOTS: [(u32, &str); 7] = [
        (
            300,
            "a709a6a18a4e9f2f7715fe1df5ae81e913c39255724de4a9153b8bad3ed78506",
        ),
        (
            302,
            "7265ff7c0a2da35ce35270d23f6e3f645dbbac5f2d7669460f3e86e64fb05abd",
        ),
        (
            384,
            "14fd410e1602a0c90ac830239cd2153af38c850088d33b8276f93d5dd855bdaf",
        ),
        (
            385,
            "0a9bd005fd316d4c01f333e9e09b6da5484a842f0c9a1ece5779c2863a79f2bb",
        ),
        (
            512,
            "556269675dc9331c258ae0713800b1c80111d09e99006ea4c1f7532758d397ba",
        ),
        (
            513,
            "2190031f47433ce74a68b81aa7ff35073d6d904a0ad691f3d5e63ae67ad72edd",
        ),
        (
            640,
            "1a723c7b7fd1aaf12d87b9e45e7f1cff657145cd8a60e5c001005acdf06f1297",
        ),
    ];
    let mut chain = chain;
    chain.set_auto_block_start(false);
    chain.new_account(ALICE)?;
    chain.new_account(BOB)?;
    // Every block this test finishes whose event root is not zero.
    let mut seen = Vec::new();
    let mut to = |block: u32| {
        while head(&chain).blockNum + 1 < block {
            chain.start_block();
            let header = head(&chain);
            if header.eventMerkleRoot != [0u8; 32] {
                seen.push((header.blockNum, hex(&header.eventMerkleRoot[..])));
            }
        }
        assert_eq!(head(&chain).blockNum + 1, block, "the block being built");
    };
    to(300);
    assert_eq!(emit(&chain, ALICE, b"one", b"1"), 0);
    assert_eq!(emit(&chain, BOB, b"two", b"22"), 1);
    assert_eq!(emit(&chain, ALICE, b"three", b"333"), 2);
    to(302);
    assert_eq!(emit(&chain, BOB, b"alone", b""), 0);
    to(385);
    assert_eq!(emit(&chain, ALICE, b"after a checkpoint", b"v"), 0);
    to(512);
    // The range-root leaf is the checkpoint block's first.
    assert_eq!(emit(&chain, ALICE, b"in a checkpoint", b"v"), 1);
    assert_eq!(emit(&chain, BOB, b"in a checkpoint", b"w"), 2);
    to(513);
    emit_all(&chain, ALICE, &[b"a", b"b", b"c", b"d", b"e"]);
    assert_eq!(emit(&chain, BOB, b"sixth", b"v"), 5);
    to(772);
    println!("ROOTS {seen:?}");
    let listed: Vec<(u32, String)> = ROOTS
        .iter()
        .map(|(block, root)| (*block, root.to_string()))
        .collect();
    assert_eq!(seen, listed);
    Ok(())
}

/// Every call a transaction's trace holds, in the order made.
fn every_call(trace: &TransactionTrace) -> Vec<(AccountNumber, MethodNumber)> {
    fn within(trace: &ActionTrace, out: &mut Vec<(AccountNumber, MethodNumber)>) {
        out.push((trace.action.service, trace.action.method));
        for inner in &trace.inner_traces {
            if let InnerTraceEnum::ActionTrace(inner) = &inner.inner {
                within(inner, out);
            }
        }
    }
    let mut out = Vec::new();
    for action in &trace.action_traces {
        within(action, &mut out);
    }
    out
}

fn names(calls: &[(AccountNumber, MethodNumber)]) -> Vec<String> {
    calls
        .iter()
        .map(|(service, method)| format!("{service}.{method}"))
        .collect()
}

/// The tree's row as the chain holds it.
fn kept_tree(chain: &Chain) -> crate::tables::Tree {
    use crate::tables::{Tree, TreeTable};
    chain
        .open::<Tree, TreeTable>()
        .get_index_pk()
        .get(&())
        .expect("the tree's row is there from init on")
}

/// Writes the tree's row as a test wants to find it, past the service.
fn set_kept_tree(chain: &mut Chain, row: &crate::tables::Tree) {
    use crate::tables::TreeTable;
    chain.kv_put(
        DbId::Service,
        &(Wrapper::SERVICE, TreeTable::TABLE_INDEX, 0u8),
        row,
    );
}

/// NOTHING IS WRITTEN FOR THE TREE AT A QUIET BLOCK: a block with no
/// merkle event that does not follow a block with one. The test marks the
/// empty row with a block number no block of the run has; after five
/// blocks, each with a transaction that emits nothing, the mark is still
/// there: no block's start and no save wrote the row.
#[psibase::test_case(packages("Merkle"))]
fn nothing_is_written_for_the_tree_at_a_quiet_block(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use crate::tables::Tree;
    const MARK: u32 = 4_000_000_000;
    let mut chain = chain;
    chain.set_auto_block_start(false);
    chain.new_account(ALICE)?;
    chain.start_block();
    set_kept_tree(
        &mut chain,
        &Tree {
            block: MARK,
            tree: Default::default(),
            indexer: true,
        },
    );
    let before = head(&chain).blockNum;
    for quiet in [
        account!("quieta"),
        account!("quietb"),
        account!("quietc"),
        account!("quietd"),
        account!("quiete"),
    ] {
        chain.start_block();
        // A transaction that emits nothing.
        chain.new_account(quiet)?;
    }
    assert_eq!(head(&chain).blockNum, before + 5);
    assert_eq!(head(&chain).eventMerkleRoot, [0u8; 32]);
    assert_eq!(
        (kept_tree(&chain).block, kept_tree(&chain).tree.i),
        (MARK, 0)
    );
    Ok(())
}

/// THE ONE WRITE AT A BLOCK'S START, AND NO LEAF OF AN OLDER BLOCK COMES
/// BACK. After a block with two merkle events the row holds that block's
/// tree; the start of the next block writes it empty. And where an older
/// block's tree is still in the row in a later block (no start emptied
/// it: put there by this test, as it would stand where the service had
/// not been told of the block's start), a transaction that emits nothing
/// leaves the zero root in the header, and the block's next event is its
/// first, alone under the root.
#[psibase::test_case(packages("Merkle"))]
fn the_tree_of_an_older_block_is_emptied_and_never_comes_back(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut chain = chain;
    chain.set_auto_block_start(false);
    chain.new_account(ALICE)?;
    chain.new_account(BOB)?;
    chain.start_block();
    let with = head(&chain).blockNum + 1;
    assert_eq!(emit(&chain, ALICE, b"k", b"v"), 0);
    assert_eq!(emit(&chain, ALICE, b"k", b"w"), 1);
    let old = kept_tree(&chain);
    assert_eq!((old.block, old.tree.i), (with, 2));
    chain.start_block();
    assert_ne!(head(&chain).eventMerkleRoot, [0u8; 32]);
    assert_eq!((kept_tree(&chain).block, kept_tree(&chain).tree.i), (0, 0));

    // The older tree back in the row, two blocks later.
    chain.start_block();
    set_kept_tree(&mut chain, &old);
    // A transaction that emits nothing: the header's root stays zero.
    Wrapper::push_from(&chain, Wrapper::SERVICE)
        .setRange(128)
        .get()?;
    chain.start_block();
    assert_eq!(head(&chain).eventMerkleRoot, [0u8; 32]);
    // (That start emptied the row again.)
    assert_eq!((kept_tree(&chain).block, kept_tree(&chain).tree.i), (0, 0));
    set_kept_tree(&mut chain, &old);
    assert_eq!(emit(&chain, BOB, b"new", b"x"), 0);
    chain.start_block();
    let leaf = Leaf {
        emitter: BOB,
        key: b"new".to_vec(),
        value: b"x".to_vec(),
    };
    assert_eq!(head(&chain).eventMerkleRoot, leaf_hash(&leaf));
    Ok(())
}

const SECOND: AccountNumber = account!("merkleb");
const TRANSACT: AccountNumber = psibase::services::transact::SERVICE;

/// The row of `transact` that names the chain's event indexer.
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
struct IndexerRow {
    service: AccountNumber,
}

// The place of that row among transact's tables.
const INDEXER_TABLE: u16 = 5;

fn indexer(chain: &Chain) -> Option<AccountNumber> {
    chain
        .kv_get::<IndexerRow, _>(DbId::Service, &(TRANSACT, INDEXER_TABLE, 0u8))
        .unwrap()
        .map(|row| row.service)
}

/// Writes the row past transact: the indexer a test wants to find there.
fn set_indexer(chain: &mut Chain, service: AccountNumber) {
    chain.kv_put(
        DbId::Service,
        &(TRANSACT, INDEXER_TABLE, 0u8),
        &IndexerRow { service },
    );
}

fn register(chain: &Chain, service: AccountNumber) -> Result<(), psibase::Error> {
    psibase::services::transact::Wrapper::push_from(chain, TRANSACT)
        .regEvIdx(service)
        .get()
}

fn open(chain: &Chain, service: AccountNumber) -> bool {
    Wrapper::push_from_to(chain, ALICE, service)
        .merkleOpen()
        .get()
        .unwrap()
}

/// Gives the account SECOND the code the `merkle` account runs, as the
/// chain stores it. Its tree is not opened.
fn second_with_merkles_code(chain: &Chain) -> Result<(), psibase::Error> {
    let hash = chain.code_hash_of(Wrapper::SERVICE).unwrap();
    let stored = chain
        .kv_get::<CodeByHashRow, _>(CodeByHashRow::DB, &code_by_hash_key(&hash, 0, 0))
        .unwrap()
        .unwrap();
    chain.new_account(SECOND)?;
    psibase::services::setcode::Wrapper::push_from(chain, SECOND)
        .setCode(SECOND, 0, 0, stored.inflatedSize, stored.code.into())
        .get()
}

/// AN INDEXER THAT IS REPLACED TAKES NO EVENT, AND STARTS CLEAN WHEN IT IS
/// REGISTERED AGAIN. A second account runs the same code. An account
/// whose tree is not open is not registered, and nothing changes. Once
/// the second is registered `merkle` says it is not open, refuses an emit
/// in words, and the leaf it took earlier in the block is under no root.
/// The second's events are what headers carry. Registered again, `merkle`
/// numbers its next event 0 and the header's root is that one leaf.
#[psibase::test_case(packages("Merkle"))]
fn a_replaced_indexer_takes_no_event_and_starts_clean(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut chain = chain;
    chain.set_auto_block_start(false);
    chain.new_account(ALICE)?;
    chain.new_account(BOB)?;
    chain.start_block();
    assert_eq!(indexer(&chain), Some(Wrapper::SERVICE));
    assert!(open(&chain, Wrapper::SERVICE));
    second_with_merkles_code(&chain)?;

    // Before its init the second is not open and cannot be registered.
    assert!(!open(&chain, SECOND));
    let error = register(&chain, SECOND).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("the merkle service is not initialized"),
        "{error}"
    );
    assert_eq!(indexer(&chain), Some(Wrapper::SERVICE));
    assert!(open(&chain, Wrapper::SERVICE));
    Wrapper::push_from_to(&chain, SECOND, SECOND).init().get()?;
    // Open, but not the indexer: still no.
    assert!(!open(&chain, SECOND));

    chain.start_block();
    assert_eq!(emit(&chain, ALICE, b"k", b"v"), 0);
    assert_eq!(kept_tree(&chain).tree.i, 1);
    register(&chain, SECOND)?;
    assert_eq!(indexer(&chain), Some(SECOND));
    assert!(!open(&chain, Wrapper::SERVICE));
    assert!(open(&chain, SECOND));
    let row = kept_tree(&chain);
    assert_eq!((row.indexer, row.tree.i), (false, 0));
    let error = Wrapper::push_from(&chain, ALICE)
        .emit(0, b"k".to_vec(), b"w".to_vec(), 1)
        .get()
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("merkle is not the chain's event indexer"),
        "{error}"
    );
    chain.start_block();
    // The block's root is the second's, which took no event.
    assert_eq!(head(&chain).eventMerkleRoot, [0u8; 32]);

    // The second's event is what the header carries.
    assert_eq!(
        Wrapper::push_from_to(&chain, BOB, SECOND)
            .emit(0, b"s".to_vec(), b"t".to_vec(), 1)
            .get()?,
        0
    );
    chain.start_block();
    let leaf = Leaf {
        emitter: BOB,
        key: b"s".to_vec(),
        value: b"t".to_vec(),
    };
    assert_eq!(head(&chain).eventMerkleRoot, leaf_hash(&leaf));

    // `merkle` again: its next event is the block's first.
    assert_eq!(
        Wrapper::push_from_to(&chain, BOB, SECOND)
            .emit(0, b"s".to_vec(), b"u".to_vec(), 1)
            .get()?,
        0
    );
    register(&chain, Wrapper::SERVICE)?;
    assert!(open(&chain, Wrapper::SERVICE));
    assert!(!open(&chain, SECOND));
    assert_eq!(emit(&chain, BOB, b"new", b"x"), 0);
    chain.start_block();
    let leaf = Leaf {
        emitter: BOB,
        key: b"new".to_vec(),
        value: b"x".to_vec(),
    };
    assert_eq!(head(&chain).eventMerkleRoot, leaf_hash(&leaf));
    Ok(())
}

/// WHO IS TOLD WHEN THE INDEXER IS REPLACED. The row is written past
/// transact to name the indexer the test wants replaced. One that has no
/// code cannot be told and is replaced all the same. One that has code
/// and refuses stops the registration: the row names it still.
#[psibase::test_case(packages("Merkle"))]
fn an_indexer_with_no_code_is_replaced_and_one_that_refuses_is_not(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let mut chain = chain;
    chain.set_auto_block_start(false);
    chain.new_account(ALICE)?;
    chain.start_block();
    const NO_CODE: AccountNumber = account!("nocode");
    assert_eq!(chain.code_hash_of(NO_CODE), None);
    set_indexer(&mut chain, NO_CODE);
    register(&chain, Wrapper::SERVICE)?;
    assert_eq!(indexer(&chain), Some(Wrapper::SERVICE));
    assert!(open(&chain, Wrapper::SERVICE));

    // `events` has code and no action `indexerSet`: a call of it fails.
    const REFUSES: AccountNumber = psibase::services::events::SERVICE;
    assert!(chain.code_hash_of(REFUSES).is_some());
    set_indexer(&mut chain, REFUSES);
    let error = register(&chain, Wrapper::SERVICE).unwrap_err();
    assert!(error.to_string().contains("indexerset"), "{error}");
    assert_eq!(indexer(&chain), Some(REFUSES));
    Ok(())
}

/// WHAT A TRANSACTION CALLS FOR THE BLOCK'S TREE. An emit calls no
/// service but the one that opens the chain's status row for it (`db`),
/// the root is asked of `merkle` as the last thing of every transaction,
/// one that emitted nothing among them, and `events` is called by
/// none. The calls are printed for the figures of a change.
#[psibase::test_case(packages("Merkle"))]
fn what_a_transaction_calls_for_the_tree(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut chain = chain;
    chain.set_auto_block_start(false);
    chain.new_account(ALICE)?;
    chain.start_block();
    let emitted = Wrapper::push_from(&chain, ALICE).emit(0, b"k".to_vec(), b"v".to_vec(), 1);
    emitted.get()?;
    let quiet = Wrapper::push_from(&chain, Wrapper::SERVICE).setRange(128);
    quiet.get()?;
    // And a transaction with no event in a block with none.
    chain.start_block();
    chain.start_block();
    let calm = Wrapper::push_from(&chain, Wrapper::SERVICE).setRange(128);
    calm.get()?;
    let (emitted, quiet, calm) = (
        every_call(&emitted.trace),
        every_call(&quiet.trace),
        every_call(&calm.trace),
    );
    println!("CALLS of an emit: {:?}", names(&emitted));
    println!(
        "CALLS of a transaction with no event, after one in its block: {:?}",
        names(&quiet)
    );
    println!(
        "CALLS of a transaction with no event in a block with none: {:?}",
        names(&calm)
    );
    let events = psibase::services::events::SERVICE;
    let db = account!("db");
    let save = (Wrapper::SERVICE, MethodNumber::from("saveMerkle"));
    let open = (db, MethodNumber::from("open"));
    for calls in [&emitted, &quiet, &calm] {
        assert!(calls.iter().all(|(service, _)| *service != events));
        assert_eq!(calls.iter().filter(|call| **call == save).count(), 1);
    }
    // The emit and what it calls: from the emit to the save.
    let at = |calls: &[(AccountNumber, MethodNumber)], call| {
        calls.iter().position(|c| *c == call).unwrap()
    };
    let emit = (Wrapper::SERVICE, MethodNumber::from("emit"));
    let within = &emitted[at(&emitted, emit) + 1..at(&emitted, save)];
    assert!(
        within.iter().all(|call| *call == open),
        "an emit calls only db.open: {:?}",
        names(within)
    );
    // The save is the last thing: after it only transact's own open of
    // the status row it writes the root into. A save opens nothing itself
    // after an emit of its transaction, nor where the tree's row is empty
    // (nearly every transaction); it opens the status row where the row
    // holds leaves it has to tell the block of.
    assert_eq!(emitted[at(&emitted, save) + 1..], [open]);
    assert_eq!(calm[at(&calm, save) + 1..], [open]);
    assert_eq!(quiet[at(&quiet, save) + 1..], [open, open]);
    Ok(())
}
