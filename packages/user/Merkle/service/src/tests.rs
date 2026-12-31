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
fn the_tree_takes_leaves_from_the_merkle_service_only(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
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
    // A service cannot put a leaf of its own making under the root.
    let error = psibase::services::events::Wrapper::push_from(&chain, ALICE)
        .merkleLeaf([7; 32].into())
        .get()
        .unwrap_err();
    assert!(error.to_string().contains("wrong sender"), "{error}");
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

/// A CHAIN'S BLOCKS START WHATEVER IS AT THE MERKLE ACCOUNT. The events
/// service calls a service at the start of a block only if that service
/// asked to be called, which the merkle service does when it is installed
/// with the action. Here the account `merkle` holds code that fails on
/// every call and never asked (a merkle service from before the range
/// tree would not have): the chain goes on making blocks.
#[psibase::test_case(packages("TestDefault"))]
fn a_block_starts_without_a_merkle_service_that_asked(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // The entry point of doc/consensus/host-api.md, section 9 (wat2wasm):
    // (module (memory (export "memory") 1)
    //         (func (export "start") (param i64))
    //         (func (export "called") (param i64 i64 i64 i32 i32) unreachable)
    //         (func (export "psibase_alloc") (param i32) (result i32) i32.const 1024))
    let fails: Vec<u8> = vec![
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x12, 0x03, 0x60, 0x01, 0x7e, 0x00,
        0x60, 0x05, 0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0x00, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x03, 0x04,
        0x03, 0x00, 0x01, 0x02, 0x05, 0x03, 0x01, 0x00, 0x01, 0x07, 0x2b, 0x04, 0x06, 0x6d, 0x65,
        0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00, 0x05, 0x73, 0x74, 0x61, 0x72, 0x74, 0x00, 0x00, 0x06,
        0x63, 0x61, 0x6c, 0x6c, 0x65, 0x64, 0x00, 0x01, 0x0d, 0x70, 0x73, 0x69, 0x62, 0x61, 0x73,
        0x65, 0x5f, 0x61, 0x6c, 0x6c, 0x6f, 0x63, 0x00, 0x02, 0x0a, 0x0e, 0x03, 0x02, 0x00, 0x0b,
        0x03, 0x00, 0x00, 0x0b, 0x05, 0x00, 0x41, 0x80, 0x08, 0x0b,
    ];
    chain.new_account(ALICE)?;
    // The chain of this test has the merkle service installed, and it
    // asked. It asks to be called no more: the state of a chain whose
    // merkle service never asked.
    psibase::services::events::Wrapper::push_from(&chain, Wrapper::SERVICE)
        .callAtBlockStart(false)
        .get()?;
    chain.deploy_service(Wrapper::SERVICE, &fails)?;
    // It does fail when called.
    assert!(Wrapper::push_from(&chain, ALICE)
        .emit(0, vec![], vec![], 1)
        .get()
        .is_err());
    let before = head(&chain).blockNum;
    for _ in 0..5 {
        chain.start_block();
    }
    assert_eq!(head(&chain).blockNum, before + 5);
    // And nobody but the merkle account can ask the events service to
    // call it.
    let error = psibase::services::events::Wrapper::push_from(&chain, ALICE)
        .callAtBlockStart(true)
        .get()
        .unwrap_err();
    assert!(error.to_string().contains("wrong sender"), "{error}");
    Ok(())
}

/// WHAT THE CALL AT THE START OF A BLOCK COSTS, on a quiet chain: the time
/// of an empty block with the merkle service called at its start, and
/// with it asked to be called no more, in turns (seven rounds of 500
/// blocks each way), so that the machine's other work falls on both.
/// Printed, not held to a number: the tester's clock is the machine's.
#[psibase::test_case(packages("Merkle"))]
fn the_cost_of_the_call_at_block_start(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let mut chain = chain;
    chain.set_auto_block_start(false);
    let blocks = 500u32;
    let run = |chain: &psibase::Chain| {
        let started = std::time::Instant::now();
        for _ in 0..blocks {
            chain.start_block();
        }
        started.elapsed().as_micros() as f64 / blocks as f64
    };
    let ask = |chain: &psibase::Chain, enable: bool| {
        psibase::services::events::Wrapper::push_from(chain, Wrapper::SERVICE)
            .callAtBlockStart(enable)
            .get()
            .unwrap();
        chain.start_block();
    };
    // The call is made on this chain: an event, and the checkpoint after
    // it (a multiple of 128) carries the range-root leaf.
    chain.new_account(ALICE)?;
    chain.start_block();
    emit(&chain, ALICE, b"k", b"v");
    chain.start_block();
    let checkpoint = (head(&chain).blockNum / 128 + 1) * 128;
    while head(&chain).blockNum < checkpoint {
        chain.start_block();
    }
    assert_ne!(
        head(&chain).eventMerkleRoot,
        [0u8; 32],
        "the checkpoint block has its range-root leaf"
    );
    run(&chain);
    let (mut with, mut without) = (Vec::new(), Vec::new());
    for _ in 0..7 {
        with.push(run(&chain));
        ask(&chain, false);
        without.push(run(&chain));
        ask(&chain, true);
    }
    let summary = |times: &mut Vec<f64>| {
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        (times[0], times[times.len() / 2])
    };
    let ((with_least, with_middle), (without_least, without_middle)) =
        (summary(&mut with), summary(&mut without));
    println!(
        "BLOCK START, microseconds an empty block: with merkle.blockStart least {with_least:.1} middle {with_middle:.1}; without least {without_least:.1} middle {without_middle:.1}; the call costs {:.1} (least) {:.1} (middle)",
        with_least - without_least,
        with_middle - without_middle
    );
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
