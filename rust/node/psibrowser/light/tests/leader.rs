//! A crash-tolerant chain: a block is final by its leader's word
//! (`chain::leader_final_block`), and what that check refuses.
//!
//! The chains here are made by the test, with keys of its own: the
//! headers are the node's type packed, the signatures are over what a
//! producer signs (`relay_core::block_signing_hash`). Light mode against a
//! real crash-tolerant chain is `dev/light-demo.sh`.

use k256::ecdsa::signature::hazmat::PrehashSigner;
use psibase::{AccountNumber, BftConsensus, BlockHeader, CftConsensus, Checksum256, Claim, Consensus, ConsensusData, JointConsensus, PendingConsensus, Producer};
use psibrowser_light::chain::{self, LeaderProof, Line};
use relay_core::{CheckpointClaim, ProducerChange, RelayClaim};

const CHAIN: [u8; 32] = [7; 32];
const K1_COMPRESSED: &[u8] = &[0x30, 0x36, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x22, 0x00];

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

fn key(seed: u8) -> k256::ecdsa::SigningKey {
    k256::ecdsa::SigningKey::from_slice(&[seed; 32]).unwrap()
}

fn claim_of(seed: u8) -> Claim {
    let mut raw = K1_COMPRESSED.to_vec();
    raw.extend_from_slice(&key(seed).verifying_key().to_sec1_bytes());
    Claim { service: account("verify-k1"), rawData: raw }
}

fn sign(seed: u8, id: &Checksum256) -> Vec<u8> {
    let signature: k256::ecdsa::Signature = key(seed).sign_prehash(&relay_core::block_signing_hash(id)).unwrap();
    signature.normalize_s().unwrap_or(signature).to_bytes().to_vec()
}

fn producers(of: &[(&str, u8)]) -> Vec<Producer> {
    of.iter().map(|(name, seed)| Producer { name: account(name), auth: claim_of(*seed), finality: None }).collect()
}

fn consensus(data: ConsensusData) -> Consensus {
    Consensus { data, services: vec![psibase::BlockHeaderAuthAccount { codeNum: account("verify-k1"), codeHash: [3; 32], vmType: 0, vmVersion: 0 }], ..Default::default() }
}

fn cft(of: &[(&str, u8)]) -> Consensus {
    consensus(ConsensusData::CftConsensus(CftConsensus { producers: producers(of) }))
}

fn state(joint: &JointConsensus) -> Checksum256 {
    psibase::sha256(&psio::to_pssz(joint))
}

/// A chain of headers made as it goes.
struct Made {
    headers: Vec<BlockHeader>,
}

impl Made {
    fn new() -> Made {
        Made { headers: Vec::new() }
    }
    /// Adds block `10 + n`: by `producer` in `term`, naming `commit` committed, under `joint`.
    fn add(&mut self, producer: &str, term: u32, commit: u32, joint: &JointConsensus, new: Option<Consensus>) -> u32 {
        let number = 10 + self.headers.len() as u32;
        let previous = self.headers.last().map_or([1; 32], psibase::block_id);
        self.headers.push(BlockHeader { previous, blockNum: number, producer: account(producer), term, commitNum: commit, consensusState: state(joint), eventMerkleRoot: [number as u8; 32], newConsensus: new, ..Default::default() });
        number
    }
    fn header(&self, number: u32) -> &BlockHeader {
        &self.headers[(number - 10) as usize]
    }
    fn bytes(&self, from: u32, to: u32) -> Vec<Vec<u8>> {
        (from..=to).map(|number| psio::to_pssz(self.header(number))).collect()
    }
    fn id(&self, number: u32) -> Checksum256 {
        psibase::block_id(self.header(number))
    }
}

fn held(consensus: &Consensus) -> Line {
    Line::first(relay_core::settled(consensus), true)
}

fn claim(from: &Consensus, to: &Consensus, changes: u32, made: &Made, block: u32) -> Vec<u8> {
    psio::to_pssz(&RelayClaim::Block(CheckpointClaim { chain: CHAIN, fromConsensus: relay_core::settled(from), toConsensus: relay_core::settled(to), changes, checkpoint: block, rangeRoot: made.header(block).eventMerkleRoot }))
}

/// One producer: each block names itself committed (as the node does
/// with a single producer). Three blocks.
fn one_producer() -> (Consensus, Made) {
    let set = cft(&[("prod", 1)]);
    let joint = JointConsensus { current: set.clone(), next: None };
    let mut made = Made::new();
    for number in 10..13 {
        made.add("prod", 1, number, &joint, None);
    }
    (set, made)
}

fn simple(set: &Consensus, made: &Made, block: u32, signed: u32, seed: u8) -> LeaderProof {
    LeaderProof { changes: vec![], from: None, consensus: psio::to_pssz(&JointConsensus { current: set.clone(), next: None }), headers: made.bytes(block, signed), signature: sign(seed, &made.id(signed)) }
}

fn check(held: &Line, seen: Option<(u32, u32)>, claim: &[u8], proof: &LeaderProof) -> Result<(chain::Final, Line, (u32, u32)), psibrowser_light::Refused> {
    chain::leader_final_block(&CHAIN, held, seen, claim, &psio::to_pssz(proof))
}

#[test]
fn one_producer_one_header_one_signature() {
    let (set, made) = one_producer();
    let proof = simple(&set, &made, 11, 11, 1);
    let (block, after, leader) = check(&held(&set), None, &claim(&set, &set, 0, &made, 11), &proof).unwrap();
    assert_eq!((block.number, block.id, block.event_root), (11, made.id(11), [11; 32]));
    assert_eq!(after, held(&set));
    assert_eq!(leader, (11, 1));
}

#[test]
fn a_later_signed_header_names_the_block_committed() {
    // Three producers: the leader's commit index trails its head.
    let set = cft(&[("a", 1), ("b", 2), ("c", 3)]);
    let joint = JointConsensus { current: set.clone(), next: None };
    let mut made = Made::new();
    made.add("a", 4, 9, &joint, None); // 10
    made.add("a", 4, 9, &joint, None); // 11
    made.add("a", 4, 10, &joint, None); // 12: names 10 committed
    let good = simple(&set, &made, 10, 12, 1);
    let (block, _, leader) = check(&held(&set), None, &claim(&set, &set, 0, &made, 10), &good).unwrap();
    assert_eq!((block.number, leader), (10, (12, 4)));
    // Block 11 is not committed by anything here: header 12 says 10.
    let short = simple(&set, &made, 11, 12, 1);
    let refused = check(&held(&set), None, &claim(&set, &set, 0, &made, 11), &short).unwrap_err();
    assert!(refused.0.contains("does not say the block is committed"), "{refused}");
    // Nor by its own header alone.
    assert!(check(&held(&set), None, &claim(&set, &set, 0, &made, 10), &simple(&set, &made, 10, 10, 1)).is_err());
}

#[test]
fn what_is_refused() {
    let (set, made) = one_producer();
    let held = held(&set);
    let claim11 = claim(&set, &set, 0, &made, 11);
    let good = simple(&set, &made, 11, 11, 1);
    let refuse = |what: &str, claim: &[u8], proof: &LeaderProof| assert!(check(&held, None, claim, proof).is_err(), "{what}");

    // A signature by a key that is not the producer's.
    refuse("another key", &claim11, &simple(&set, &made, 11, 11, 2));
    // One byte of the signature, anywhere.
    for at in 0..64 {
        let mut proof = good.clone();
        proof.signature[at] ^= 1;
        refuse("a changed signature", &claim11, &proof);
    }
    // One byte of the header, anywhere: another id, or no header.
    for at in 0..good.headers[0].len() {
        let mut proof = good.clone();
        proof.headers[0][at] ^= 1;
        refuse("a changed header", &claim11, &proof);
    }
    // The signature of another block.
    let mut proof = good.clone();
    proof.signature = sign(1, &made.id(12));
    refuse("another block's signature", &claim11, &proof);
    // Headers that are not a chain: 10 then 12.
    let mut proof = simple(&set, &made, 10, 12, 1);
    proof.headers.remove(1);
    refuse("a broken link", &claim(&set, &set, 0, &made, 10), &proof);
    // A producer that is not of the set: a block by "eve", signed by eve.
    let joint = JointConsensus { current: set.clone(), next: None };
    let mut forged = Made::new();
    forged.add("eve", 1, 10, &joint, None);
    refuse("not a producer", &claim(&set, &set, 0, &forged, 10), &simple(&set, &forged, 10, 10, 9));
    // Another consensus given: its hash is not what the header names, nor what the client holds.
    let other = cft(&[("prod", 2)]);
    let mut proof = good.clone();
    proof.consensus = psio::to_pssz(&JointConsensus { current: other.clone(), next: None });
    refuse("another consensus", &claim11, &proof);
    refuse("a claim to another consensus", &claim(&set, &other, 0, &made, 11), &proof);
    // Another event root claimed for the block.
    let RelayClaim::Block(mut wrong) = psio::from_pssz::<RelayClaim>(&claim11).unwrap() else { panic!() };
    wrong.rangeRoot = [9; 32];
    refuse("another event root", &psio::to_pssz(&RelayClaim::Block(wrong.clone())), &good);
    // Another network.
    wrong.rangeRoot = [11; 32];
    wrong.chain = [8; 32];
    refuse("another network", &psio::to_pssz(&RelayClaim::Block(wrong)), &good);
    // A client that holds other producers.
    let elsewhere = Line::first([5; 32], true);
    assert!(check(&elsewhere, None, &claim11, &good).is_err());
    // No header; too many.
    let mut proof = good.clone();
    proof.headers.clear();
    refuse("no header", &claim11, &proof);
}

/// A BFT chain is not proven by one signature, whatever a provider sends:
/// the kind of consensus is read from the bytes the signed header names.
#[test]
fn a_bft_chain_is_not_taken_on_one_producers_word() {
    let set = consensus(ConsensusData::BftConsensus(BftConsensus { producers: producers(&[("a", 1), ("b", 2), ("c", 3), ("d", 4)]) }));
    let joint = JointConsensus { current: set.clone(), next: None };
    let mut made = Made::new();
    made.add("a", 1, 10, &joint, None);
    let proof = simple(&set, &made, 10, 10, 1);
    let held = Line::first(relay_core::settled(&set), false);
    let refused = check(&held, None, &claim(&set, &set, 0, &made, 10), &proof).unwrap_err();
    assert!(refused.0.contains("not crash-tolerant"), "{refused}");
}

#[test]
fn a_producer_without_a_key_proves_nothing() {
    let mut set = cft(&[("prod", 1)]);
    let ConsensusData::CftConsensus(inner) = &mut set.data else { panic!() };
    inner.producers[0].auth = Default::default();
    let joint = JointConsensus { current: set.clone(), next: None };
    let mut made = Made::new();
    made.add("prod", 1, 10, &joint, None);
    let mut proof = simple(&set, &made, 10, 10, 1);
    for signature in [proof.signature.clone(), Vec::new()] {
        proof.signature = signature;
        let refused = check(&held(&set), None, &claim(&set, &set, 0, &made, 10), &proof).unwrap_err();
        assert!(refused.0.contains("has no key"), "{refused}");
    }
}

/// A CHANGE OF PRODUCERS IN THE MIDDLE: {a} hands over to {b, c, d}. The
/// change is proven under the set before it (a's signature of the block
/// that ends it); a block after it is then b's word.
fn with_a_change() -> (Consensus, Consensus, Made, ProducerChange) {
    let old = cft(&[("a", 1)]);
    let new = cft(&[("b", 2), ("c", 3), ("d", 4)]);
    let before = JointConsensus { current: old.clone(), next: None };
    let during = JointConsensus { current: old.clone(), next: Some(PendingConsensus { consensus: new.clone(), blockNum: 11 }) };
    let after = JointConsensus { current: new.clone(), next: None };
    let mut made = Made::new();
    made.add("a", 1, 10, &before, None); // 10
    made.add("a", 1, 10, &during, Some(new.clone())); // 11: announces the new set
    made.add("a", 1, 11, &during, None); // 12: commits 11, ends the change
    made.add("b", 2, 12, &after, None); // 13
    made.add("b", 2, 13, &after, None); // 14
    let change = ProducerChange { started: psio::to_pssz(made.header(11)), committed: Vec::new(), ended: psio::to_pssz(made.header(12)), confirm: None, signature: Some(sign(1, &made.id(12))), finality: None };
    (old, new, made, change)
}

fn across(old: &Consensus, new: &Consensus, made: &Made, change: ProducerChange) -> LeaderProof {
    LeaderProof { changes: vec![change], from: Some(psio::to_pssz(&JointConsensus { current: old.clone(), next: None })), consensus: psio::to_pssz(&JointConsensus { current: new.clone(), next: None }), headers: made.bytes(13, 14), signature: sign(2, &made.id(14)) }
}

#[test]
fn a_block_after_a_change_of_producers_follows_the_change() {
    let (old, new, made, change) = with_a_change();
    let proof = across(&old, &new, &made, change.clone());
    let (block, after, leader) = check(&held(&old), None, &claim(&old, &new, 1, &made, 13), &proof).unwrap();
    assert_eq!((block.number, leader), (13, (14, 2)));
    assert_eq!((after.changes(), after.newest().consensus, after.newest().crash_tolerant, after.newest().since), (1, relay_core::settled(&new), true, 13));
    assert_eq!(after.eras()[0], held(&old).eras()[0]);
    // And from there on, with no change to follow.
    let direct = LeaderProof { changes: vec![], from: None, ..proof.clone() };
    check(&after, Some(leader), &claim(&new, &new, 0, &made, 13), &direct).unwrap();

    // WITHOUT the change, a client that holds the old set does not take the new set's word.
    assert!(check(&held(&old), None, &claim(&old, &new, 0, &made, 13), &direct).is_err());
    assert!(check(&held(&old), None, &claim(&new, &new, 0, &made, 13), &direct).is_err());

    // A "CHANGE" SIGNED BY A PRODUCER OF THE NEW SET ONLY: b signs the block that ends it.
    // REFUSED UNDER TODAY'S RULE (nothing else authenticates the announcing header). This is not a rule the
    // node's owners asked for: a legitimate chain can end a change so (gofractally/psibase#2516). Under their
    // option 1 this becomes "refused unless the announcing header is itself signed by a producer of the old set".
    let mut by_new = change.clone();
    by_new.signature = Some(sign(2, &made.id(12)));
    assert!(check(&held(&old), None, &claim(&old, &new, 1, &made, 13), &across(&old, &new, &made, by_new)).is_err());
    // …or the block that ends it is made by b (not a producer of the set before).
    let during = JointConsensus { current: old.clone(), next: Some(PendingConsensus { consensus: new.clone(), blockNum: 11 }) };
    let mut ended = made.header(12).clone();
    ended.producer = account("b");
    assert_eq!(ended.consensusState, state(&during));
    let forged = ProducerChange { ended: psio::to_pssz(&ended), signature: Some(sign(2, &psibase::block_id(&ended))), ..change.clone() };
    let refused = check(&held(&old), None, &claim(&old, &new, 1, &made, 13), &across(&old, &new, &made, forged)).unwrap_err();
    assert!(refused.0.contains("not a producer of the consensus held"), "{refused}");
    // A change to OTHER producers than the announced ones: the announcing header is changed.
    let mut started = made.header(11).clone();
    started.newConsensus = Some(cft(&[("eve", 9)]));
    let other = ProducerChange { started: psio::to_pssz(&started), ..change.clone() };
    assert!(check(&held(&old), None, &claim(&old, &new, 1, &made, 13), &across(&old, &new, &made, other)).is_err());
    // No signature at all.
    let unsigned = ProducerChange { signature: None, ..change };
    assert!(check(&held(&old), None, &claim(&old, &new, 1, &made, 13), &across(&old, &new, &made, unsigned)).is_err());
}

/// THE TERM: terms never go down along a chain.
#[test]
fn a_lower_term_above_what_is_held_is_refused_and_an_ancestor_is_not() {
    let set = cft(&[("a", 1), ("b", 2), ("c", 3)]);
    let joint = JointConsensus { current: set.clone(), next: None };
    let mut made = Made::new();
    made.add("a", 3, 10, &joint, None); // 10, term 3
    made.add("a", 3, 11, &joint, None); // 11, term 3
    made.add("b", 5, 12, &joint, None); // 12, term 5: b was elected
    made.add("b", 5, 13, &joint, None); // 13
    let held = held(&set);
    // The client took b's word at block 12, term 5.
    let (_, _, seen) = check(&held, None, &claim(&set, &set, 0, &made, 12), &simple(&set, &made, 12, 12, 2)).unwrap();
    assert_eq!(seen, (12, 5));
    // AN ANCESTOR, in a lower term, is still proven (a provider that serves older blocks is no deposed leader).
    check(&held, Some(seen), &claim(&set, &set, 0, &made, 10), &simple(&set, &made, 10, 10, 1)).unwrap();
    check(&held, Some(seen), &claim(&set, &set, 0, &made, 13), &simple(&set, &made, 13, 13, 2)).unwrap();
    // A FORK BY THE DEPOSED LEADER: a, still in term 3, makes its own blocks 12 and 13 and signs them truly.
    let mut fork = Made::new();
    fork.add("a", 3, 10, &joint, None);
    fork.add("a", 3, 11, &joint, None);
    fork.add("a", 3, 12, &joint, None);
    fork.add("a", 3, 13, &joint, None);
    assert_eq!(fork.id(11), made.id(11));
    assert_ne!(fork.id(13), made.id(13));
    let late = simple(&set, &fork, 13, 13, 1);
    // A client that has seen nothing takes it (one producer's word is all there is)…
    check(&held, None, &claim(&set, &set, 0, &fork, 13), &late).unwrap();
    // …one that holds term 5 at block 12 does not.
    let refused = check(&held, Some(seen), &claim(&set, &set, 0, &fork, 13), &late).unwrap_err();
    assert!(refused.0.contains("term"), "{refused}");
    // Nor another block 12 in another term, nor an older block in a higher term.
    assert!(check(&held, Some(seen), &claim(&set, &set, 0, &fork, 12), &simple(&set, &fork, 12, 12, 1)).is_err());
    assert!(check(&held, Some((13, 3)), &claim(&set, &set, 0, &made, 12), &simple(&set, &made, 12, 12, 2)).is_err());
}

// ---- the term is kept: the program started again ----

use std::io::{Read, Write};

/// A provider that answers the three questions the follower asks of a
/// crash-tolerant chain: who it is, its producers from the chain id (it
/// has no answer: the program starts from what it kept), and one block's
/// leader proof.
fn provider_saying(irreversible: u32, claim: Vec<u8>, proof: LeaderProof) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut bytes = Vec::new();
            let mut byte = [0u8; 1];
            while !bytes.ends_with(b"\r\n\r\n") {
                if stream.read(&mut byte).unwrap_or(0) == 0 {
                    break;
                }
                bytes.push(byte[0]);
            }
            let head = String::from_utf8_lossy(&bytes).into_owned();
            let length = head.split("\r\n").find_map(|line| line.split_once(':').filter(|(key, _)| key.eq_ignore_ascii_case("content-length")).and_then(|(_, value)| value.trim().parse::<usize>().ok())).unwrap_or(0);
            let mut body = vec![0u8; length];
            let _ = stream.read_exact(&mut body);
            let asked = String::from_utf8_lossy(&body).into_owned();
            let said = if asked.contains("identity") {
                serde_json::json!({ "data": { "identity": { "chain": psibrowser_light::hex(&CHAIN), "head": irreversible, "irreversible": irreversible, "range": 64, "bft": false, "changePending": false } } })
            } else if asked.contains(&format!("blockSigned(number:{irreversible},")) {
                serde_json::json!({ "data": { "blockSigned": { "claim": psibrowser_light::hex(&claim), "proof": psibrowser_light::hex(&psio::to_pssz(&proof)) } } })
            } else {
                serde_json::json!({ "data": null, "errors": [{ "message": "not this provider's to answer" }] })
            };
            let said = said.to_string();
            let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}", said.len()).as_bytes());
        }
    });
    port
}

/// The data directory of a program that has followed the network to
/// `set` and taken no block yet (the two files are this program's own).
fn followed(name: &str, set: &Consensus) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("psibrowser-leader-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("anchor.json"), serde_json::json!({ "chain": psibrowser_light::hex(&CHAIN), "verifiers": [] }).to_string()).unwrap();
    std::fs::write(dir.join("chain.json"), serde_json::json!({ "line": [[psibrowser_light::hex(&relay_core::settled(set)), true, 2]], "proven": null }).to_string()).unwrap();
    dir
}

fn started(dir: &std::path::Path, port: u16) -> std::sync::Arc<psibrowser_light::serve::Light> {
    let provider = psibrowser_light::provider::Provider::of_peer(&format!("http://127.0.0.1:{port}"), "net.localhost").unwrap();
    psibrowser_light::serve::Light::start(psibrowser_light::serve::Config { directory: dir.to_path_buf(), names: vec!["net.localhost".to_string()], show_unverified: false }, vec![provider], None, Vec::new()).unwrap()
}

fn kept_leader(dir: &std::path::Path) -> serde_json::Value {
    serde_json::from_slice::<serde_json::Value>(&std::fs::read(dir.join("chain.json")).unwrap()).unwrap()["leader"].clone()
}

/// THE TERM SURVIVES A RESTART: what was taken on a leader's word (the
/// block and its term) is written beside the consensus held, and a
/// program started again refuses a deposed leader's fork as the one that
/// took it would have.
#[test]
fn the_term_held_survives_a_restart() {
    let set = cft(&[("a", 1), ("b", 2), ("c", 3)]);
    let joint = JointConsensus { current: set.clone(), next: None };
    let mut made = Made::new();
    made.add("a", 3, 10, &joint, None);
    made.add("a", 3, 11, &joint, None);
    made.add("b", 5, 12, &joint, None); // b was elected: term 5
    let mut fork = Made::new();
    for number in 10..14 {
        fork.add("a", 3, number, &joint, None); // a goes on alone, in term 3
    }
    let honest = provider_saying(12, claim(&set, &set, 0, &made, 12), simple(&set, &made, 12, 12, 2));
    let deposed = provider_saying(13, claim(&set, &set, 0, &fork, 13), simple(&set, &fork, 13, 13, 1));

    // The first run takes block 12 in term 5, and keeps that.
    let dir = followed("restart", &set);
    let light = started(&dir, honest);
    light.turn();
    assert_eq!(light.status().proven.map(|(block, _)| block), Some(12));
    assert_eq!(kept_leader(&dir), serde_json::json!([12, 5]));
    drop(light);

    // Started again, against the deposed leader's node: its block 13 (truly signed, term 3) is not taken.
    let light = started(&dir, deposed);
    assert_eq!(kept_leader(&dir), serde_json::json!([12, 5]), "a start keeps what was kept");
    light.turn();
    assert_eq!(light.status().proven, None, "nothing is proven final in this run");
    assert_eq!(kept_leader(&dir), serde_json::json!([12, 5]));
    drop(light);

    // (The same node's word IS taken by a program that has held nothing: one producer's word is all there is.)
    let fresh = followed("restart-fresh", &set);
    let light = started(&fresh, deposed);
    light.turn();
    assert_eq!(light.status().proven.map(|(block, _)| block), Some(13));
    assert_eq!(kept_leader(&fresh), serde_json::json!([13, 3]));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&fresh);
}

/// AGAINST A RUNNING CRASH-TOLERANT CHAIN (not run by default: `cargo
/// test -- --ignored`, with `PSIBROWSER_LIGHT_LIVE=http://<network>:<port>`):
/// the `merkle` query service's `blockSigned` answers for old and new
/// blocks, each answer proves, and none with a byte of its signature
/// changed does.
#[test]
#[ignore]
fn a_running_chains_door() {
    let peer = std::env::var("PSIBROWSER_LIGHT_LIVE").expect("PSIBROWSER_LIGHT_LIVE=http://<network>:<port>");
    let network = peer.trim_start_matches("http://").split(':').next().unwrap().to_string();
    let provider = psibrowser_light::provider::Provider::of_peer(&peer, &network).unwrap();
    let identity = provider.identity().unwrap();
    let descent = provider.descent().unwrap();
    let (held, _) = chain::descent(&identity.chain, &descent.claim, &descent.proof).unwrap();
    assert!(held.newest().crash_tolerant, "the chain is not crash-tolerant");
    let mut seen = None;
    for number in [identity.irreversible - 2, identity.irreversible - 1, identity.irreversible] {
        let proven = provider.leader(number, held.at(number)).unwrap();
        let (block, after, leader) = chain::leader_final_block(&identity.chain, &held, seen, &proven.claim, &proven.proof).unwrap_or_else(|refused| panic!("block {number}: {refused}"));
        assert_eq!((block.number, &after), (number, &held));
        assert!(leader.0 >= number);
        seen = Some(seen.map_or(leader, |had: (u32, u32)| if leader.0 > had.0 { leader } else { had }));
        let mut proof: LeaderProof = psio::from_pssz(&proven.proof).unwrap();
        for at in 0..proof.signature.len() {
            proof.signature[at] ^= 1;
            assert!(chain::leader_final_block(&identity.chain, &held, None, &proven.claim, &psio::to_pssz(&proof)).is_err(), "block {number}, signature byte {at}");
            proof.signature[at] ^= 1;
        }
        // From the chain id, with no change followed: the proof carries the changes itself.
        let all = provider.leader(number, 0).unwrap();
        let claim: RelayClaim = psio::from_pssz(&all.claim).unwrap();
        let RelayClaim::Block(claim) = claim else { panic!() };
        assert_eq!(claim.changes, held.changes());
        chain::leader_final_block(&identity.chain, &held, None, &all.claim, &all.proof).unwrap_or_else(|refused| panic!("block {number} from the first consensus: {refused}"));
    }
    // A BLOCK OF EACH EARLIER TIME: the last block before each change this
    // client followed is proven from the consensus in office then, and is
    // not proven to a client told to start from the newest.
    for (index, era) in held.eras().iter().enumerate().skip(1) {
        let number = era.since - 1;
        // (A change can end at the block after the one before: no block of that time then.)
        if held.at(number) as usize != index - 1 && number > 2 {
            continue;
        }
        let Ok(proven) = provider.leader(number, held.at(number)) else { continue };
        let (block, after, _) = chain::leader_final_block(&identity.chain, &held, None, &proven.claim, &proven.proof).unwrap_or_else(|refused| panic!("block {number}, before change {index}: {refused}"));
        assert_eq!((block.number, &after), (number, &held));
        println!("block {number} (before change {index}) proven under the consensus of its time");
    }
    if held.changes() > 0 {
        assert!(provider.leader(2, held.changes()).is_err(), "the door proves forward from what the asker says it knows");
    }
    // A block the chain has not made.
    assert!(provider.leader(identity.head + 1000, held.changes()).is_err());
}
