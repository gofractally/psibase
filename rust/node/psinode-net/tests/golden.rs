//! The shared peer and consensus vectors,
//! `doc/consensus/vectors/peer-messages.json`: frames a C++ psinode 0.29.0
//! sent, one of each message type (the smallest of a capture made by
//! `psinode-difftest`, cluster scenario; see
//! `rust/node/psinode-difftest/NOTES.md`), and what was signed in them.
//!
//! The C++ tests read the same file (`libraries/net/test/test_vectors.cpp`),
//! so the two nodes are held to the same bytes. The file is written by
//! `psinode-difftest/tests/peer_vectors.rs`; its format and the rule for
//! changing it are in `doc/consensus/vectors/README.md`.
//!
//! For each frame: the Rust codec decodes it, encodes it back to the same
//! bytes, finds the members the vector lists, and prints it the way the C++
//! node logged it. For each signed message: the bytes that were signed are
//! the type byte and the PSSZ of the unsigned message, and the captured
//! signature verifies over them. The larger tests, over whole captures, are
//! in `psinode-difftest`.
#![allow(non_snake_case)]

mod vectors;

use psibase::snapshot::StateSignatureInfo;
use psibase::{
    block_id, sha256, AccountNumber, BlockHeader, BlockSignatureInfo, Claim, EventsRoots,
    StateChecksum, StateDeltaRef,
};
use psinode_net::*;
use serde_json::Value;
use vectors::{hex, unhex, verify_k1};

fn load() -> Vec<Value> {
    let path = vectors::path();
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
    serde_json::from_str(&text).unwrap()
}

fn of_kind(kind: &str) -> Vec<Value> {
    let all: Vec<Value> = load().into_iter().filter(|v| v["kind"] == kind).collect();
    assert!(!all.is_empty(), "no vector of kind {}", kind);
    all
}

fn text<'a>(vector: &'a Value, member: &str) -> &'a str {
    vector[member]
        .as_str()
        .unwrap_or_else(|| panic!("{}: no text member {}", vector["name"], member))
}

fn bytes(vector: &Value, member: &str) -> Vec<u8> {
    unhex(text(vector, member))
}

/// A claim of a vector: the hash of its code, 64 hex digits, and its
/// data.
fn claim(value: &Value) -> Claim {
    Claim {
        verifier: bytes(value, "verifier")
            .try_into()
            .expect("a claim's `verifier` is the 32 bytes of a hash"),
        rawData: bytes(value, "rawData"),
    }
}

/// A `frame` vector.
struct FrameVector {
    name: String,
    /// The C++ struct name.
    message: String,
    type_: u8,
    /// Whether the frame was the content of a routing envelope.
    enveloped: bool,
    signed: bool,
    frame: Vec<u8>,
    /// The C++ log text, or "" for service messages.
    log: String,
    fields: Value,
    signature: Option<Vec<u8>>,
}

fn frames() -> Vec<FrameVector> {
    of_kind("frame")
        .iter()
        .map(|v| FrameVector {
            name: text(v, "name").to_string(),
            message: text(v, "message").to_string(),
            type_: v["type"].as_u64().unwrap() as u8,
            enveloped: v["enveloped"].as_bool().unwrap(),
            signed: v["signed"].as_bool().unwrap(),
            frame: bytes(v, "frame"),
            log: text(v, "log").to_string(),
            fields: v["fields"].clone(),
            signature: v.get("signature").map(|_| bytes(v, "signature")),
        })
        .collect()
}

#[test]
fn every_vector_has_a_known_kind_and_its_own_name() {
    let mut names = std::collections::BTreeSet::new();
    for vector in load() {
        let kind = text(&vector, "kind");
        assert!(
            [
                "frame",
                "signed-preimage",
                "block-signature",
                "state-signature",
                "bft-proof",
                "bft-proof-aggregate"
            ]
            .contains(&kind),
            "{}: kind {}",
            vector["name"],
            kind
        );
        assert!(
            names.insert(text(&vector, "name").to_string()),
            "{} twice",
            vector["name"]
        );
    }
}

/// THE FRAMES THAT HOLD A CLAIM, by their names in the file: the header
/// that announces a change of consensus, the messages that travel signed
/// (and the envelope whose content is one, which its log text reads), and
/// the two that carry a signature of a state. They were captured
/// before a claim named its code by the whole hash, and a claim of that
/// form is no claim to this build: each is read again when the capture is
/// taken again (`WAITS` below). The other frames of the file hold none.
const HOLD_A_CLAIM: [&str; 13] = [
    "BlockHeaderMessage",
    "CommitMessage",
    "CommitMessage/enveloped",
    "ConfirmMessage/enveloped",
    "PrepareMessage",
    "PrepareMessage/enveloped",
    "RequestVoteRequest/enveloped",
    "RequestVoteResponse/enveloped",
    "RoutingEnvelope",
    "SnapshotVerifyMessage",
    "StateChecksumMessage",
    "ViewChangeMessage",
    "WasmProducerMessage/enveloped",
];

/// The frames of the file that hold no claim, and those that hold one.
fn frames_by_claim() -> (Vec<FrameVector>, Vec<FrameVector>) {
    let frames = frames();
    assert_eq!(frames.len(), 23);
    let (with, without): (Vec<_>, Vec<_>) = frames
        .into_iter()
        .partition(|f| HOLD_A_CLAIM.contains(&f.name.as_str()));
    assert_eq!(
        with.len(),
        HOLD_A_CLAIM.len(),
        "a frame of the list is gone"
    );
    (without, with)
}

#[test]
fn golden_frames_round_trip() {
    let (frames, _) = frames_by_claim();
    assert_eq!(frames.len(), 10);
    round_trip(&frames);
}

/// The same of the frames that hold a claim.
#[test]
// Waits for the capture to be taken again by a Rust node whose packages name code by its
// whole hash: these frames hold claims of the form before that (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "pssz: header cuts a known field")]
fn golden_frames_that_hold_a_claim_round_trip() {
    let (_, frames) = frames_by_claim();
    round_trip(&frames);
}

fn round_trip(frames: &[FrameVector]) {
    for vector in frames {
        let name = &vector.name;
        let frame = &vector.frame;
        if vector.enveloped {
            // The content of an envelope goes through the native table
            // whatever its type.
            let message = decode_native(frame).unwrap().unwrap();
            assert_eq!(message.name(), vector.message);
            assert_eq!(message.encode(), *frame, "{}", name);
            assert_eq!(message.to_log_string(), vector.log, "{}", name);
            assert_eq!(message.type_(), frame[0]);
        } else {
            match decode_frame(frame).unwrap() {
                Frame::Native(message) => {
                    assert_eq!(message.name(), vector.message);
                    assert_eq!(message.encode(), *frame, "{}", name);
                    assert_eq!(message.to_log_string(), vector.log, "{}", name);
                    assert_eq!(message.type_(), frame[0]);
                }
                Frame::Service(message) => {
                    assert_eq!(message.name(), vector.message);
                    assert_eq!(message.encode(), *frame, "{}", name);
                    assert_eq!(message.type_(), frame[0]);
                    assert_eq!(vector.log, "", "{}", name);
                }
                Frame::Ignored(type_) => panic!("{}: type {} ignored", name, type_),
            }
        }
        // What the vector says the frame holds.
        let decoded = vectors::decode(frame, vector.enveloped);
        assert_eq!(decoded.type_, vector.type_, "{}", name);
        assert_eq!(decoded.fields.to_value(), vector.fields, "{}", name);
        assert_eq!(decoded.signed.is_some(), vector.signed, "{}", name);
        assert_eq!(
            decoded.signed.map(|s| s.signature),
            vector.signature,
            "{}",
            name
        );
    }
}

/// The messages that travel signed, each with a vector.
const SIGNED_TYPES: [(&str, u8); 7] = [
    ("ConfirmMessage", 35),
    ("RequestVoteRequest", 36),
    ("RequestVoteResponse", 37),
    ("PrepareMessage", 38),
    ("CommitMessage", 39),
    ("ViewChangeMessage", 40),
    ("WasmProducerMessage", 64),
];

/// The preimage of a signed frame, rebuilt from the frame two ways: `data`
/// as carried behind the type byte (what a receiver verifies) and the
/// decoded message packed again (what a sender signs).
fn preimages(frame: &[u8]) -> (Vec<u8>, Vec<u8>, Claim, Vec<u8>) {
    fn of<T: NeedsSignature>(m: &SignedMessage<T>) -> (Vec<u8>, Vec<u8>, Claim, Vec<u8>) {
        let value = m.unpack().unwrap();
        (
            m.signed_bytes(),
            signature_preimage(&value),
            value.signer().clone(),
            m.signature.clone(),
        )
    }
    match decode_native(frame).unwrap().unwrap() {
        Message::Confirm(m) => of(&m),
        Message::RequestVoteRequest(m) => of(&m),
        Message::RequestVoteResponse(m) => of(&m),
        Message::Prepare(m) => {
            let v = m.unpack().unwrap();
            assert_eq!(
                prepare_signed_bytes(&v.block_id, v.producer, &v.signer),
                m.signed_bytes()
            );
            of(&m)
        }
        Message::Commit(m) => {
            let v = m.unpack().unwrap();
            assert_eq!(
                commit_signed_bytes(&v.block_id, v.producer, &v.signer),
                m.signed_bytes()
            );
            of(&m)
        }
        Message::ViewChange(m) => of(&m),
        Message::WasmProducer(m) => of(&m),
        other => panic!("{} is not signed", other.name()),
    }
}

#[test]
// Waits for the capture to be taken again by a Rust node whose packages name code by its
// whole hash: every signed message of the file holds its signer's claim in the form before
// that (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "pssz: header cuts a known field")]
fn signed_preimages_are_the_type_byte_and_the_unsigned_message() {
    let mut seen = std::collections::BTreeSet::new();
    for vector in of_kind("signed-preimage") {
        let name = text(&vector, "name");
        let frame = bytes(&vector, "frame");
        let preimage = bytes(&vector, "preimage");
        let type_ = vector["type"].as_u64().unwrap() as u8;
        assert_eq!(frame[0], type_, "{}", name);
        assert_eq!(preimage[0], type_, "{}", name);
        let (carried, packed, signer, signature) = preimages(&frame);
        assert_eq!(carried, preimage, "{}: data as carried", name);
        assert_eq!(packed, preimage, "{}: the message packed", name);
        assert_eq!(
            hex(&sha256(&preimage)[..]),
            text(&vector, "sha256"),
            "{}",
            name
        );
        assert_eq!(signer, claim(&vector["signer"]), "{}", name);
        assert_eq!(signature, bytes(&vector, "signature"), "{}", name);
        assert_eq!(
            verify_k1(&signer, &preimage, &signature),
            Some(true),
            "{}: the signature verifies over the preimage",
            name
        );
        // And over nothing else: one bit of the preimage changed.
        let mut other = preimage.clone();
        other[1] ^= 1;
        assert_eq!(
            verify_k1(&signer, &other, &signature),
            Some(false),
            "{}",
            name
        );
        let message = text(&vector, "message").to_string();
        assert!(
            SIGNED_TYPES.contains(&(message.as_str(), type_)),
            "{}",
            name
        );
        seen.insert(message);
    }
    for (message, _) in SIGNED_TYPES {
        assert!(
            seen.contains(message),
            "no signed-preimage vector for {}",
            message
        );
    }
    // Every signed frame vector has its preimage vector.
    let with_preimage: Vec<Vec<u8>> = of_kind("signed-preimage")
        .iter()
        .map(|v| bytes(v, "frame"))
        .collect();
    for frame in frames().iter().filter(|f| f.signed) {
        assert!(with_preimage.contains(&frame.frame), "{}", frame.name);
    }
}

/// A block is signed as `00 ce a8 'B'` then its id.
#[test]
// Waits for the capture to be taken again by a Rust node whose packages name code by its
// whole hash: the case names its signer's code by an account (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "no text member verifier")]
fn block_signature_preimage() {
    for vector in of_kind("block-signature") {
        let name = text(&vector, "name");
        let packed = bytes(&vector, "header");
        let header: BlockHeader = psio::from_pssz(&packed).unwrap();
        assert_eq!(psio::to_pssz(&header), packed, "{}", name);
        assert_eq!(header.blockNum as u64, vector["blockNum"].as_u64().unwrap());
        assert_eq!(header.producer.to_string(), text(&vector, "producer"));
        let id = block_id(&header);
        assert_eq!(hex(&id[..]), text(&vector, "blockId"), "{}", name);
        let preimage = BlockSignatureInfo::new(&id);
        assert_eq!(preimage.as_ref(), bytes(&vector, "preimage"), "{}", name);
        assert_eq!(&preimage.as_ref()[..4], &[0x00, 0xce, 0xa8, b'B']);
        assert_eq!(
            hex(&sha256(preimage.as_ref())[..]),
            text(&vector, "sha256"),
            "{}",
            name
        );
        assert_eq!(
            verify_k1(
                &claim(&vector["signer"]),
                preimage.as_ref(),
                &bytes(&vector, "signature")
            ),
            Some(true),
            "{}",
            name
        );
    }
}

/// A state checksum is signed as `00 ce a8 'C'` then the SHA-256 of its
/// PSSZ.
#[test]
// Waits for the capture to be taken again by a Rust node whose packages name code by its
// whole hash: the frame holds its signer's claim in the form before that
// (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "state-signature: not a StateChecksumMessage")]
fn state_signature_preimage() {
    for vector in of_kind("state-signature") {
        let name = text(&vector, "name");
        let frame = bytes(&vector, "frame");
        let Ok(Frame::Native(Message::StateChecksum(message))) = decode_frame(&frame) else {
            panic!("{}: not a StateChecksumMessage", name);
        };
        assert_eq!(
            hex(&message.blockId[..]),
            text(&vector, "blockId"),
            "{}",
            name
        );
        let state = StateChecksum {
            serviceRoot: bytes(&vector, "serviceRoot").try_into().unwrap(),
            nativeRoot: bytes(&vector, "nativeRoot").try_into().unwrap(),
            stateRoot: [0; 20],
            eventsRoots: (!vector["eventsRoots"].is_null()).then(|| EventsRoots {
                events1: bytes(&vector["eventsRoots"], "events1").try_into().unwrap(),
                events2: bytes(&vector["eventsRoots"], "events2").try_into().unwrap(),
                events3: bytes(&vector["eventsRoots"], "events3").try_into().unwrap(),
            }),
            headDelta: (!vector["headDelta"].is_null()).then(|| StateDeltaRef {
                id: bytes(&vector["headDelta"], "id").try_into().unwrap(),
                size: vector["headDelta"]["size"].as_u64().unwrap(),
            }),
        };
        assert_eq!(message.state, state, "{}", name);
        let packed = psio::to_pssz(&state);
        assert_eq!(packed, bytes(&vector, "state"), "{}", name);
        assert_eq!(
            hex(&sha256(&packed)[..]),
            text(&vector, "stateSha256"),
            "{}",
            name
        );
        let preimage = StateSignatureInfo::new(&state);
        assert_eq!(preimage.as_ref(), bytes(&vector, "preimage"), "{}", name);
        assert_eq!(&preimage.as_ref()[..4], &[0x00, 0xce, 0xa8, b'C']);
        assert_eq!(
            hex(&sha256(preimage.as_ref())[..]),
            text(&vector, "sha256"),
            "{}",
            name
        );
        assert_eq!(
            message.signature.account.to_string(),
            text(&vector, "account")
        );
        assert_eq!(
            message.signature.claim,
            claim(&vector["signer"]),
            "{}",
            name
        );
        assert_eq!(
            message.signature.rawData,
            bytes(&vector, "signature"),
            "{}",
            name
        );
        assert_eq!(
            verify_k1(
                &message.signature.claim,
                preimage.as_ref(),
                &message.signature.rawData
            ),
            Some(true),
            "{}",
            name
        );
    }
}

/// An irreversibility proof holds `(producer, signature)` pairs; each
/// signature is over the `CommitMessage` rebuilt from the block's id, the
/// producer and the producer's claim (C++ `bft.hpp`, `verifyMsig`).
#[test]
// Waits for the capture to be taken again by a Rust node whose packages name code by its
// whole hash: the proven block's header announces a change of consensus, whose claims are
// of the form before that (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "pssz: header cuts a known field")]
fn bft_proof_commits() {
    for vector in of_kind("bft-proof") {
        let name = text(&vector, "name");
        let aux = bytes(&vector, "auxConsensusData");
        let proof: BlockConfirm = psio::from_pssz(&aux).unwrap();
        assert_eq!(psio::to_pssz(&proof), aux, "{}", name);
        assert_eq!(
            proof.blockNum as u64,
            vector["blockNum"].as_u64().unwrap(),
            "{}",
            name
        );
        let packed = bytes(&vector, "header");
        let header: BlockHeader = psio::from_pssz(&packed).unwrap();
        assert_eq!(header.blockNum, proof.blockNum, "{}", name);
        let id = block_id(&header);
        assert_eq!(hex(&id[..]), text(&vector, "blockId"), "{}", name);
        let check = |confirms: &[ProducerConfirm], expected: &Value| {
            let expected = expected.as_array().unwrap();
            assert_eq!(confirms.len(), expected.len(), "{}", name);
            for pair in confirms.windows(2) {
                assert!(
                    pair[0].producer < pair[1].producer,
                    "{}: commits out of order",
                    name
                );
            }
            for (confirm, expected) in confirms.iter().zip(expected) {
                assert_eq!(
                    confirm.producer.to_string(),
                    text(expected, "producer"),
                    "{}",
                    name
                );
                assert_eq!(confirm.signature, bytes(expected, "signature"), "{}", name);
                let signer = claim(&expected["signer"]);
                let preimage = commit_signed_bytes(&id, confirm.producer, &signer);
                assert_eq!(preimage, bytes(expected, "preimage"), "{}", name);
                assert_eq!(preimage[0], 39);
                assert_eq!(
                    hex(&sha256(&preimage)[..]),
                    text(expected, "sha256"),
                    "{}",
                    name
                );
                assert_eq!(
                    verify_k1(&signer, &preimage, &confirm.signature),
                    Some(true),
                    "{}: commit by {}",
                    name,
                    confirm.producer
                );
            }
        };
        assert!(!proof.commits.is_empty(), "{}", name);
        check(&proof.commits, &vector["commits"]);
        match &proof.nextCommits {
            Some(next) => check(next, &vector["nextCommits"]),
            None => assert!(vector["nextCommits"].is_null(), "{}", name),
        }
    }
}

/// An irreversibility proof by one aggregated signature
/// (gofractally/psibase#2399): a bitmap over the producers in ascending
/// order of their account numbers (the value, not the text of the name), and the sum of the signatures that the producers
/// named each made, with their finality keys, of the SHA-256 of
/// `00 ce a8 'F'` and the block's id.
#[test]
fn bft_proof_aggregate() {
    use vectors::bls;
    let mut seen = 0;
    for vector in of_kind("bft-proof-aggregate") {
        let name = text(&vector, "name");
        let aux = bytes(&vector, "auxConsensusData");
        let proof: BlockConfirm = psio::from_pssz(&aux).unwrap();
        assert_eq!(psio::to_pssz(&proof), aux, "{}", name);
        assert_eq!(
            proof.blockNum as u64,
            vector["blockNum"].as_u64().unwrap(),
            "{}",
            name
        );
        let packed = bytes(&vector, "header");
        let header: BlockHeader = psio::from_pssz(&packed).unwrap();
        assert_eq!(header.blockNum, proof.blockNum, "{}", name);
        let id = block_id(&header);
        assert_eq!(hex(&id[..]), text(&vector, "blockId"), "{}", name);
        let preimage = aggregate_commit_preimage(&id);
        assert_eq!(preimage.to_vec(), bytes(&vector, "preimage"), "{}", name);
        assert_eq!(preimage[..4], [0x00, 0xce, 0xa8, b'F']);
        let hash = sha256(&preimage);
        assert_eq!(hex(&hash[..]), text(&vector, "sha256"), "{}", name);
        assert_eq!(
            proof.commits.len() as u64,
            vector["commits"].as_u64().unwrap(),
            "{}",
            name
        );
        assert!(proof.nextCommits.is_none(), "{}", name);

        let check = |confirm: &Option<AggregateConfirm>, expected: &Value| {
            let Some(confirm) = confirm else {
                assert!(expected.is_null(), "{}", name);
                return;
            };
            assert_eq!(confirm.signers, bytes(expected, "signers"), "{}", name);
            assert_eq!(confirm.signature, bytes(expected, "signature"), "{}", name);
            let producers = expected["producers"].as_array().unwrap();
            let names: Vec<AccountNumber> = producers
                .iter()
                .map(|p| text(p, "producer").parse().unwrap())
                .collect();
            // Ascending by account NUMBER: the value, not the text
            for pair in names.windows(2) {
                assert!(
                    pair[0].value < pair[1].value,
                    "{}: producers out of order",
                    name
                );
            }
            if name == "bft-proof-aggregate-ten" {
                assert_eq!(names.len(), 10);
                assert_eq!(confirm.signers.len(), 2);
                let text: Vec<String> = names.iter().map(|n| n.to_string()).collect();
                let mut sorted = text.clone();
                sorted.sort();
                assert_ne!(
                    text, sorted,
                    "{}: the order by number is the order by text",
                    name
                );
            }
            // The bitmap is the one encoding of who signed
            let signed = bls::signers(&confirm.signers, producers.len()).unwrap();
            let mut keys = Vec::new();
            for (producer, signed) in producers.iter().zip(&signed) {
                assert_eq!(producer["signed"].as_bool().unwrap(), *signed, "{}", name);
                let finality = claim(&producer["finality"]);
                assert_eq!(finality.verifier, vectors::bls_code(), "{}", name);
                // Each producer's own signature of the common bytes
                assert!(
                    bls::verify(&finality.rawData, &hash[..], &bytes(producer, "signature")),
                    "{}: {}",
                    name,
                    producer["producer"]
                );
                if *signed {
                    keys.push(finality.rawData.to_vec());
                }
            }
            assert!(
                bls::verify_aggregate(&keys, &hash[..], &confirm.signature),
                "{}",
                name
            );
            // Not of the keys of all, unless all signed
            if signed.iter().any(|s| !s) {
                let all: Vec<Vec<u8>> = producers
                    .iter()
                    .map(|p| claim(&p["finality"]).rawData.to_vec())
                    .collect();
                assert!(
                    !bls::verify_aggregate(&all, &hash[..], &confirm.signature),
                    "{}",
                    name
                );
            }
        };
        check(&proof.aggregate, &vector["aggregate"]);
        check(&proof.nextAggregate, &vector["nextAggregate"]);
        assert!(
            proof.aggregate.is_some() || proof.nextAggregate.is_some(),
            "{}",
            name
        );
        seen += 1;
    }
    assert_eq!(seen, 3);
}

/// A proof in the form of one signature of each producer has the bytes it
/// had before the aggregated form existed: the captured proof decodes with
/// the two new members absent.
#[test]
fn bft_proof_commit_list_is_unchanged() {
    for vector in of_kind("bft-proof") {
        let proof: BlockConfirm = psio::from_pssz(&bytes(&vector, "auxConsensusData")).unwrap();
        assert!(proof.aggregate.is_none() && proof.nextAggregate.is_none());
    }
}

/// Every type of the native dispatch table has a golden frame, except the
/// snapshot part (the smallest captured is a megabyte), which is built here.
#[test]
fn every_native_type_is_covered() {
    let mut seen: Vec<u8> = frames()
        .iter()
        .map(|f| f.frame[0])
        .filter(|t| NATIVE_MESSAGE_TYPES.contains(t))
        .collect();
    let part = Message::SnapshotPart(SnapshotPartMessage {
        blockId: [7; 32].into(),
        db: 2,
        lowKey: vec![0, 1],
        highKey: vec![],
        rows: vec![SnapshotItem {
            key: vec![0, 1, 0],
            value: vec![1, 2, 3],
        }],
    });
    let frame = part.encode();
    assert_eq!(frame[0], 43);
    assert_eq!(decode_frame(&frame), Ok(Frame::Native(part.clone())));
    assert_eq!(
        part.to_log_string(),
        format!(
            "snapshot part: blockid={} nrows=1 db=2 [0001,)",
            "07".repeat(32)
        )
    );
    seen.push(43);
    // The leave message has a file of its own (`the_leave_message_is_as_the_vectors_say`).
    seen.push(46);
    // The block parts message has its frames in `block-sections.json`
    // (`block_sections.rs`: `frame`, `frameWithoutProofs`, `framePlain`).
    seen.push(47);
    // The two messages of attesting a delta set have theirs in
    // `delta-attest.json` (`delta_attest_vectors.rs`).
    seen.push(48);
    seen.push(49);
    seen.sort();
    seen.dedup();
    assert_eq!(seen, NATIVE_MESSAGE_TYPES);
}

/// The first golden frames, byte by byte: what the framing and PSSZ rules
/// give for the simplest messages.
#[test]
fn simplest_frames_by_hand() {
    let frames = frames();
    // type 1; an extensible record: fixed size 4 in one byte... as captured.
    let init = Message::Init(InitMessage {
        version: PROTOCOL_VERSION,
        proofs: true,
        compressed: true,
    })
    .encode();
    let captured = frames.iter().find(|f| f.message == "InitMessage").unwrap();
    assert_eq!(init, captured.frame);
    let routes = Message::RequestRoutes(RequestRoutesMessage {}).encode();
    let captured = frames
        .iter()
        .find(|f| f.message == "RequestRoutesMessage")
        .unwrap();
    assert_eq!(routes, captured.frame);
    let view = Message::RequestView(RequestViewMessage {}).encode();
    let captured = frames
        .iter()
        .find(|f| f.message == "RequestViewMessage")
        .unwrap();
    assert_eq!(view, captured.frame);
    // A node with no chain says hello with a zero id and block number 1.
    let hello = Message::Hello(HelloRequest {
        xid: ExtendedBlockId {
            _id: [0; 32].into(),
            _num: 1,
        },
        committed: true,
    });
    assert_eq!(hello.encode().len(), 41);
    assert_eq!(
        hello.to_log_string(),
        format!("hello: id={} blocknum=1", "0".repeat(64))
    );
}

#[test]
fn sequence_numbers_are_cyclic() {
    let a = SequenceNumber { value: 0xffff };
    let b = a.add(1);
    assert_eq!(b.value, 0);
    assert!(a.less(&b));
    assert!(!b.less(&a));
    assert!(!a.less(&a));
    let far = SequenceNumber { value: 0x8000 };
    assert!(!SequenceNumber { value: 0 }.less(&far));
    assert_eq!(
        RouteMetric { value: 0xfff0 }.add(&RouteMetric { value: 0x100 }),
        RouteMetric::INFINITE
    );
    assert_eq!(
        RouteMetric { value: 1 }
            .add(&RouteMetric { value: 2 })
            .value,
        3
    );
}

/// `doc/consensus/vectors/leaving.json`: the leave message
/// (`doc/consensus/leaving.md`), which no C++ node of the captures sent.
/// Made here with a fixed key; run with `PSIBASE_WRITE_LEAVE_VECTORS=1` to
/// rewrite the file.
#[test]
fn the_leave_message_is_as_the_vectors_say() {
    use vectors::{claim, J};
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/vectors/leaving.json");
    let secret =
        secp256k1::SecretKey::from_slice(&psibase::sha256(b"psibase leave vector key")[..])
            .unwrap();
    let public = secp256k1::PublicKey::from_secret_key(secp256k1::SECP256K1, &secret);
    let mut spki = unhex("3036301006072a8648ce3d020106052b8104000a032200");
    spki.extend_from_slice(&public.serialize());
    let signer = Claim {
        verifier: vectors::K1_CODE,
        rawData: spki,
    };
    let head: psibase::Checksum256 = {
        let mut id = psibase::sha256(b"psibase leave vector block");
        id[..4].copy_from_slice(&41u32.to_be_bytes());
        id
    };
    let message = LeaveMessage {
        term: 7,
        producer: AccountNumber::from_exact("prod").unwrap(),
        head,
        signer: signer.clone(),
    };
    let preimage = signature_preimage(&message);
    let digest = psibase::sha256(&preimage);
    let signature = secp256k1::SECP256K1
        .sign_ecdsa(
            &secp256k1::Message::from_slice(&digest[..]).unwrap(),
            &secret,
        )
        .serialize_compact()
        .to_vec();
    assert_eq!(verify_k1(&signer, &preimage, &signature), Some(true));
    let signed = Message::Leave(SignedMessage::new(&message, signature.clone()));
    let frame = signed.encode();
    let envelope = Message::RoutingEnvelope(RoutingEnvelope {
        destination: AccountNumber::from_exact("other").unwrap(),
        data: frame.clone(),
    })
    .encode();

    // What the frame is, whatever the file says.
    assert_eq!(frame[0], 46);
    assert_eq!(preimage[0], 46);
    assert_eq!(decode_frame(&frame), Ok(Frame::Native(signed.clone())));
    assert_eq!(signed.name(), "LeaveMessage");
    assert!(signed.is_signed());
    let log = format!(
        "leave: term=7 producer=prod head={}",
        hex(&head[..]).to_uppercase()
    );
    assert_eq!(signed.to_log_string(), log);
    let decoded = vectors::decode(&frame, false);
    assert_eq!(
        decoded.signed.as_ref().map(|s| s.preimage.clone()),
        Some(preimage.clone())
    );

    let made = J::Arr(vec![J::Obj(vec![
        ("name", J::str("LeaveMessage")),
        ("kind", J::str("frame")),
        ("source", J::str("made")),
        ("message", J::str("LeaveMessage")),
        ("type", J::Num(46)),
        ("signed", J::Bool(true)),
        ("frame", J::hex(&frame)),
        ("log", J::str(log)),
        ("fields", decoded.fields),
        ("preimage", J::hex(&preimage)),
        ("sha256", J::hex(&digest[..])),
        ("signer", claim(&signer)),
        ("signature", J::hex(&signature)),
        ("envelopeTo", J::str("other")),
        ("envelope", J::hex(&envelope)),
    ])]);
    let mut text = String::new();
    made.write(0, &mut text);
    text.push('\n');
    if std::env::var_os("PSIBASE_WRITE_LEAVE_VECTORS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let file =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
    assert_eq!(file, text, "{} is not what this test makes", path.display());

    // and the file read as a reader of another node reads it
    let vectors: Value = serde_json::from_str(&file).unwrap();
    let vector = &vectors[0];
    let frame = bytes(vector, "frame");
    let Ok(Frame::Native(Message::Leave(read))) = decode_frame(&frame) else {
        panic!("not a leave message");
    };
    let value = read.unpack().unwrap();
    assert_eq!(
        u64::from(value.term),
        vector["fields"]["term"].as_u64().unwrap()
    );
    assert_eq!(
        value.producer.to_string(),
        vector["fields"]["producer"].as_str().unwrap()
    );
    assert_eq!(
        hex(&value.head[..]),
        vector["fields"]["head"].as_str().unwrap()
    );
    assert_eq!(read.signed_bytes(), bytes(vector, "preimage"));
    assert_eq!(read.signature, bytes(vector, "signature"));
    assert_eq!(
        verify_k1(&value.signer, &read.signed_bytes(), &read.signature),
        Some(true)
    );
    let Ok(Frame::Native(Message::RoutingEnvelope(outer))) =
        decode_frame(&bytes(vector, "envelope"))
    else {
        panic!("not an envelope");
    };
    assert_eq!(outer.data, frame);
}
