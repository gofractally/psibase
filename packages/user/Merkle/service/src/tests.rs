//! The merkle service on a simulated chain: the header's root is the root
//! of what it keeps, a proof is found by emitter and key, and it verifies.

use crate::Wrapper;
use merkle_core::{leaf_hash, verify, Leaf, Receipt};
use psibase::*;

const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");

fn head(chain: &Chain) -> BlockHeader {
    chain.kv_get::<StatusRow, _>(StatusRow::DB, &status_key()).unwrap().unwrap().head.unwrap().header
}

fn hex(bytes: &[u8]) -> String {
    merkle_core::hex(bytes)
}

fn emit(chain: &Chain, emitter: AccountNumber, key: &[u8], value: &[u8]) -> u32 {
    Wrapper::push_from(chain, emitter).emit(0, key.to_vec(), value.to_vec(), 1).get().unwrap()
}

fn query(chain: &Chain, query: &str) -> serde_json::Value {
    chain.graphql(Wrapper::SERVICE, &format!("query {{ {query} }}")).unwrap()
}

fn receipt(reply: &serde_json::Value, field: &str) -> Receipt {
    Receipt::from_json(reply["data"][field].as_str().unwrap_or_else(|| panic!("{reply}"))).unwrap()
}

/// THE HEADER'S ROOT IS THE ROOT OF WHAT THE SERVICE KEEPS, for blocks
/// with 0, 1, 2, 3 and many merkle events; every event of every block has
/// a proof that verifies against that block's header; and the leaf is
/// (emitter, key, value), the emitter being who called.
#[psibase::test_case(packages("Merkle"))]
fn the_headers_root_is_the_root_of_the_blocks_events(chain: psibase::Chain) -> Result<(), psibase::Error> {
    chain.new_account(ALICE)?;
    chain.new_account(BOB)?;
    let mut serial = 0u32;
    for count in [0u32, 1, 2, 3, 0, 17] {
        chain.start_block();
        let mut leaves = Vec::new();
        for n in 0..count {
            serial += 1;
            let leaf = Leaf { emitter: if n % 2 == 0 { ALICE } else { BOB }, key: serial.to_le_bytes().to_vec(), value: vec![n as u8; n as usize] };
            assert_eq!(emit(&chain, leaf.emitter, &leaf.key, &leaf.value), n, "the place in the block's tree comes back");
            leaves.push(leaf);
        }
        // The block is finished: it is the head, and a query reads it.
        chain.start_block();
        let header = head(&chain);
        let hashes: Vec<Checksum256> = leaves.iter().map(leaf_hash).collect();
        assert_eq!(header.eventMerkleRoot, merkle_core::partition_root(count as u64, merkle_core::root(&hashes)), "a block with {count} merkle events");
        assert_eq!(count == 0, header.eventMerkleRoot == [0u8; 32]);

        // What anyone sees of the block: the count, the root, and of each
        // event its emitter and its leaf's hash. No key, no value.
        let told = query(&chain, &format!("block(number: {}) {{ number count root leaves {{ emitter hash }} }}", header.blockNum));
        let seen: Vec<serde_json::Value> =
            leaves.iter().map(|leaf| serde_json::json!({ "emitter": leaf.emitter.to_string(), "hash": hex(&leaf_hash(leaf)) })).collect();
        assert_eq!(told["data"]["block"], serde_json::json!({ "number": header.blockNum, "count": count, "root": hex(&header.eventMerkleRoot), "leaves": seen }));

        for (n, leaf) in leaves.iter().enumerate() {
            let reply = query(&chain, &format!("proof(emitter: \"{}\", key: \"{}\")", leaf.emitter, hex(&leaf.key)));
            let receipt = receipt(&reply, "proof");
            let proven = verify(&receipt).unwrap();
            assert_eq!((&proven.leaf, proven.block, &proven.header), (leaf, header.blockNum, &header));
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
    let names = query(&chain, &format!("events(emitter: \"alice\", key: \"{key}\") {{ block event }}"));
    assert_eq!(
        names["data"]["events"],
        serde_json::json!([{ "block": first, "event": 0 }, { "block": first, "event": 2 }, { "block": second, "event": 0 }])
    );
    let latest = receipt(&query(&chain, &format!("proof(emitter: \"alice\", key: \"{key}\")")), "proof");
    assert_eq!(verify(&latest).unwrap().leaf.value, b"closed");
    let exact = receipt(&query(&chain, &format!("proofAt(emitter: \"alice\", key: \"{key}\", block: {first}, event: 2)")), "proofAt");
    let proven = verify(&exact).unwrap();
    assert_eq!((proven.leaf.value.as_slice(), proven.block, exact.event, exact.count), (b"filled".as_slice(), first, 2, 3));

    let refused = |q: &str| query(&chain, q)["errors"][0]["message"].as_str().map(str::to_string).unwrap_or_else(|| panic!("not refused: {q}"));
    assert_eq!(refused(&format!("proof(emitter: \"bob\", key: \"{key}\")")), "there is no event under this emitter and key");
    assert_eq!(refused(&format!("proof(emitter: \"alice\", key: \"{}\")", hex(b"order-8"))), "there is no event under this emitter and key");
    // An event that exists, asked for under a key that is not its own.
    assert_eq!(
        refused(&format!("proofAt(emitter: \"alice\", key: \"{}\", block: {first}, event: 1)", hex(b"other"))),
        "there is no such event under this emitter and key"
    );
    assert_eq!(query(&chain, &format!("events(emitter: \"bob\", key: \"{key}\") {{ block }}"))["data"]["events"], serde_json::json!([]));
    assert_eq!(refused("proof(emitter: \"alice\", key: \"xyz\")"), "a key is hex, at most 32 bytes");
    Ok(())
}

/// What the service will not take, and who may reach the block's tree.
#[psibase::test_case(packages("Merkle"))]
fn the_tree_takes_leaves_from_the_merkle_service_only(chain: psibase::Chain) -> Result<(), psibase::Error> {
    chain.new_account(ALICE)?;
    let refused = |thread: u8, key: Vec<u8>, days: u16| Wrapper::push_from(&chain, ALICE).emit(thread, key, vec![], days).get().unwrap_err().to_string();
    assert!(refused(1, vec![], 1).contains("thread 0"));
    assert!(refused(0, vec![0; 33], 1).contains("at most 32 bytes"));
    assert!(refused(0, vec![], 0).contains("1 to 30 days"));
    assert!(refused(0, vec![], 31).contains("1 to 30 days"));
    // A service cannot put a leaf of its own making under the root.
    let error = psibase::services::events::Wrapper::push_from(&chain, ALICE).merkleLeaf([7; 32]).get().unwrap_err();
    assert!(error.to_string().contains("wrong sender"), "{error}");
    // Nor emit a merkle event past the merkle service.
    let error = psibase::services::events::Wrapper::push_from(&chain, ALICE)
        .event(psibase::EventDb::MerkleEvent, MethodNumber::from("happened"), vec![])
        .get()
        .unwrap_err();
    assert!(error.to_string().contains("merkle.emit"), "{error}");
    chain.start_block();
    assert_eq!(head(&chain).eventMerkleRoot, [0u8; 32]);
    Ok(())
}

fn queued(chain: &Chain) -> Vec<(u32, u32)> {
    chain.open::<_, crate::tables::QueueTable>().get_index_pk().iter().map(|row| (row.block, row.event)).collect()
}

/// EXPIRY (the owner's rule): each `emit` first drops up to two events
/// whose expiry has passed, the earliest first, and nothing else ever
/// drops one. Nothing is dropped before its expiry; a dropped event's
/// proof reads as expired, and the other events of its block still prove.
#[psibase::test_case(packages("Merkle"))]
fn each_emit_drops_up_to_two_expired_proofs(chain: psibase::Chain) -> Result<(), psibase::Error> {
    chain.new_account(ALICE)?;
    let emit_for = |key: &[u8], days: u16| Wrapper::push_from(&chain, ALICE).emit(0, key.to_vec(), b"v".to_vec(), days).get().unwrap();
    let proof_at = |key: &[u8], block: u32, event: u32| {
        query(&chain, &format!("proofAt(emitter: \"alice\", key: \"{}\", block: {block}, event: {event})", hex(key)))
    };
    let error = |reply: serde_json::Value| reply["errors"][0]["message"].as_str().map(str::to_string).unwrap_or_else(|| panic!("no error: {reply}"));

    chain.start_block();
    for n in 0..5u8 {
        emit_for(&[b'k', n], 1);
    }
    emit_for(b"long", 30);
    chain.start_block();
    let first = head(&chain).blockNum;
    assert_eq!(queued(&chain), (0..6).map(|event| (first, event)).collect::<Vec<_>>());

    // Before anything has expired, an event that comes in drops nothing.
    emit_for(b"x", 1);
    chain.start_block();
    let second = head(&chain).blockNum;
    assert_eq!(queued(&chain).len(), 7);
    assert!(verify(&receipt(&proof_at(&[b'k', 0], first, 0), "proofAt")).is_ok());

    // Two days on, six are due (the five and `x`). Time alone drops none.
    chain.start_block_after(MicroSeconds::from_ticks(2 * 86_400 * 1_000_000));
    chain.start_block();
    assert_eq!(queued(&chain).len(), 7);
    assert!(verify(&receipt(&proof_at(&[b'k', 0], first, 0), "proofAt")).is_ok(), "expired and not yet dropped: still served");

    // One event comes in: exactly two go, the earliest expiries first,
    // and their rows in the queue with them.
    emit_for(b"y", 30);
    chain.start_block();
    let third = head(&chain).blockNum;
    assert_eq!(queued(&chain), vec![(first, 2), (first, 3), (first, 4), (second, 0), (first, 5), (third, 0)]);
    assert_eq!(error(proof_at(&[b'k', 0], first, 0)), r_merkle::EXPIRED);
    assert_eq!(error(proof_at(&[b'k', 1], first, 1)), r_merkle::EXPIRED);
    // Under the key alone nothing is left to say it was there.
    assert_eq!(error(query(&chain, &format!("proof(emitter: \"alice\", key: \"{}\")", hex(&[b'k', 0])))), "there is no event under this emitter and key");
    // The block's other events still prove: its leaf hashes are kept.
    let still = receipt(&proof_at(&[b'k', 2], first, 2), "proofAt");
    assert_eq!((verify(&still).unwrap().block, still.count), (first, 6));

    // Two more events: four more dropped, and then nothing is due. What
    // has not expired is never touched.
    emit_for(b"z", 30);
    emit_for(b"w", 30);
    emit_for(b"u", 30);
    chain.start_block();
    assert_eq!(queued(&chain).iter().filter(|(block, _)| *block == first || *block == second).collect::<Vec<_>>(), vec![&(first, 5)]);
    assert_eq!(queued(&chain).len(), 5, "long, y, z, w, u");
    assert!(verify(&receipt(&proof_at(b"long", first, 5), "proofAt")).is_ok());
    Ok(())
}
