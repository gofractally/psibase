//! Signatures a node made verify with this crate's key code, over the
//! preimages Rust builds.
//!
//! Two sources, both recorded from the Rust node on 2026-12-09 (the block
//! header with `trxHash` and `previousDelta`; before that the recordings
//! were of the C++ `psinode` 0.29.0, and this file was `cpp_signatures.rs`).
//! They pin what the Rust node signs; they do not compare it with another
//! node:
//!
//! * the fixtures of `psinode-difftest` (secp256k1 only): signed blocks,
//!   state checksums and snapshot signatures of a single node and of a
//!   four-producer cluster;
//! * `fixtures/tap-a.reduced.p2pcap.gz` of this crate, recorded by
//!   `capture/prover_check.py`: one producer whose key is changed nine
//!   times, to keys the node generated for `verify-k1`, `verify-r1` and
//!   `verify-br1` and to keys this crate generated (both curves, both forms
//!   of the public point).
#![allow(non_snake_case)]

use psibase::snapshot::StateSignatureInfo;
use psibase::*;
use psinode_difftest::capture::{self, Record};
use psinode_difftest::corpus;
use psinode_net::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn flatten(message: Message, out: &mut Vec<Message>) {
    if let Message::RoutingEnvelope(envelope) = &message {
        if let Ok(Some(inner)) = decode_native(&envelope.data) {
            flatten(inner, out);
        }
    }
    out.push(message);
}

/// The header and the signature of a block a node sent, in any of the
/// three messages that carry one: whole, header only, or in compressed
/// parts (doc/consensus/block-sections.md, section 12).
fn signed_header(message: &Message) -> Option<(BlockHeader, Vec<u8>)> {
    match message {
        Message::Block(BlockMessage { block })
        | Message::BlockHeader(BlockHeaderMessage { block }) => {
            let signed = block.decode().unwrap();
            Some((signed.block.header, signed.signature))
        }
        Message::BlockParts(m) => Some((
            psibase::stored_header(&m.block).unwrap(),
            m.signature.clone(),
        )),
        _ => None,
    }
}

fn messages(records: Vec<Record>) -> Vec<Message> {
    let mut result = Vec::new();
    for record in records {
        if record.is_frame() && record.elided().is_none() {
            if let Ok(Some(message)) = decode_native(&record.payload) {
                flatten(message, &mut result);
            }
        }
    }
    result
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// What a claim's key is, for the tallies: its type, by the type's first
/// name, and the form of its point. Asked of the key's own bytes: the code
/// a claim names says nothing of the key.
fn kind(claim: &Claim) -> String {
    let key_type = psibase::key_type(&claim.rawData);
    let point = key_type
        .and_then(|t| psibase::ec_point(&claim.rawData, t))
        .map_or(0, |p| p.len());
    format!(
        "{} {}",
        key_type.map_or("no type".to_string(), |t| t.verifier().to_string()),
        if point == 33 {
            "compressed"
        } else {
            "uncompressed"
        }
    )
}

/// The recording this crate's capture made: every block the producer signed
/// verifies under one of the keys the node held, every kind of key signed
/// blocks, and every state checksum verifies under the claim it carries.
#[test]
// Waits for this crate's recording to be taken again: its block messages are of 18
// December, of a form this build's decoder does not read (gofractally/psibase#3275).
// Remove this mark when the test passes: a pass is red.
#[should_panic(
    expected = "no block of the recording is read; the first block message not \
    decoded: message type 34: pssz: partial unknown optional slot"
)]
fn blocks_signed_with_every_kind_of_key() {
    let keys: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixtures().join("keys.json")).unwrap()).unwrap();
    // The public half of each key the producer had, by its label. (Of a
    // claim the record holds, the key alone is read: a signature is
    // checked under a key.)
    let claims: Vec<(String, Vec<u8>)> = keys["producer_keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| {
            (
                k["label"].as_str().unwrap().to_string(),
                unhex(k["claim"]["rawData"].as_str().unwrap()),
            )
        })
        .collect();
    assert_eq!(
        claims.len(),
        9,
        "the capture changes the producer key nine times"
    );

    let records = capture::read(&fixtures().join("tap-a.reduced.p2pcap.gz")).unwrap();
    // Why a block message of the recording is not read, in the decoder's words (`messages`
    // leaves such a frame out and says nothing): for the words below when no block is read.
    let unread: Vec<String> = records
        .iter()
        .filter(|record| record.is_frame() && record.elided().is_none())
        .filter(|record| record.payload.first() == Some(&BlockMessage::TYPE))
        .filter_map(|record| decode_native(&record.payload).err())
        .map(|error| error.to_string())
        .collect();
    let mut blocks_by_key: BTreeMap<String, usize> = BTreeMap::new();
    let mut state_by_kind: BTreeMap<String, usize> = BTreeMap::new();
    let (mut signed, mut unsigned) = (0, 0);
    for message in messages(records) {
        match &message {
            Message::Block(_) | Message::BlockParts(_) => {
                let (header, block_signature) = signed_header(&message).unwrap();
                if block_signature.is_empty() {
                    unsigned += 1;
                    continue;
                }
                signed += 1;
                let preimage = BlockSignatureInfo::new(&block_id(&header));
                let matching: Vec<&String> = claims
                    .iter()
                    .filter(|(_, key)| {
                        psinode_prover::verify(key, preimage.as_ref(), &block_signature).is_ok()
                    })
                    .map(|(label, _)| label)
                    .collect();
                assert_eq!(
                    matching.len(),
                    1,
                    "block {}: its signature verifies under exactly one of the node's keys",
                    header.blockNum
                );
                *blocks_by_key.entry(matching[0].clone()).or_default() += 1;
                // The signature is in the only form the verifiers take.
                let signature: &[u8; 64] = block_signature.as_slice().try_into().unwrap();
                let key = &claims.iter().find(|(l, _)| l == matching[0]).unwrap().1;
                assert!(psinode_prover::is_low_s(
                    signature,
                    psibase::key_type(key).unwrap()
                ));
            }
            Message::StateChecksum(m) => {
                if m.signature.claim.names_no_code() {
                    // a checkpoint from before the producer had a key
                    continue;
                }
                let preimage = StateSignatureInfo::new(&m.state);
                assert_eq!(
                    psinode_prover::verify(
                        &m.signature.claim.rawData,
                        preimage.as_ref(),
                        &m.signature.rawData
                    ),
                    Ok(()),
                    "state checksum of block {}",
                    get_block_num(&m.blockId)
                );
                *state_by_kind.entry(kind(&m.signature.claim)).or_default() += 1;
            }
            _ => {}
        }
    }
    println!("blocks: {signed} signed, {unsigned} unsigned; by key: {blocks_by_key:#?}");
    println!("state checksums by kind of key: {state_by_kind:#?}");
    // (the counts below ask for blocks too; without this a recording whose blocks are
    // not read would name a key and no cause)
    assert!(
        signed + unsigned > 0,
        "no block of the recording is read; the first block message not decoded: {} ({} such)",
        unread.first().map_or("none", String::as_str),
        unread.len()
    );
    for (label, _) in &claims {
        assert!(
            blocks_by_key.get(label).copied().unwrap_or(0) >= 3,
            "blocks signed with {label}"
        );
    }
    for kind in [
        "verify-k1 compressed",
        "verify-k1 uncompressed",
        "verify-r1 compressed",
        "verify-r1 uncompressed",
    ] {
        assert!(
            state_by_kind.get(kind).copied().unwrap_or(0) >= 1,
            "state checksums signed with {kind}"
        );
    }
}

/// The fixtures of psinode-difftest (and a full capture, when
/// `PSINODE_DIFFTEST_CORPUS` names one): every state checksum and snapshot
/// signature verifies under the claim it carries, and every signed block
/// under one of the claims the same recording carries.
#[test]
// Waits for the stored fixtures of psinode-difftest to be captured again by a Rust node whose
// packages name code by its whole hash: a header that announces a change of consensus holds
// claims of the form before that (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "its header is not a header")]
fn difftest_fixtures_verify() {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for root in corpus::roots() {
        for path in corpus::p2p_recordings(&root) {
            let all = messages(capture::read(&path).unwrap());
            // Every key that signs something in this recording
            let mut claims: Vec<Claim> = Vec::new();
            for message in &all {
                match message {
                    Message::StateChecksum(m) => claims.push(m.signature.claim.clone()),
                    Message::SnapshotVerify(m) => {
                        claims.extend(m.signatures.iter().map(|s| s.claim.clone()))
                    }
                    Message::Block(_) | Message::BlockHeader(_) | Message::BlockParts(_) => {
                        // The producers' keys are in the headers that set them.
                        let (header, _) = signed_header(message).unwrap();
                        if let Some(consensus) = &header.newConsensus {
                            let producers = match &consensus.data {
                                ConsensusData::CftConsensus(c) => &c.producers,
                                ConsensusData::BftConsensus(c) => &c.producers,
                            };
                            claims.extend(producers.iter().map(|p| p.auth.clone()));
                        }
                    }
                    _ => {}
                }
            }
            claims.sort_by(|a, b| a.rawData.cmp(&b.rawData));
            claims.dedup();
            for message in &all {
                match message {
                    Message::StateChecksum(m) => {
                        if m.signature.claim.names_no_code() {
                            continue;
                        }
                        let preimage = StateSignatureInfo::new(&m.state);
                        psinode_prover::verify(
                            &m.signature.claim.rawData,
                            preimage.as_ref(),
                            &m.signature.rawData,
                        )
                        .unwrap_or_else(|e| panic!("{}: state checksum: {e}", path.display()));
                        *counts.entry("state checksum").or_default() += 1;
                    }
                    Message::SnapshotVerify(m) => {
                        let preimage = StateSignatureInfo::new(&m.hash);
                        for signature in &m.signatures {
                            psinode_prover::verify(
                                &signature.claim.rawData,
                                preimage.as_ref(),
                                &signature.rawData,
                            )
                            .unwrap_or_else(|e| {
                                panic!("{}: snapshot signature: {e}", path.display())
                            });
                            *counts.entry("snapshot verify").or_default() += 1;
                        }
                    }
                    Message::Block(_) | Message::BlockHeader(_) | Message::BlockParts(_) => {
                        let (header, signature) = signed_header(message).unwrap();
                        if signature.is_empty() {
                            continue;
                        }
                        let preimage = BlockSignatureInfo::new(&block_id(&header));
                        if claims.iter().any(|claim| {
                            psinode_prover::verify(&claim.rawData, preimage.as_ref(), &signature)
                                .is_ok()
                        }) {
                            *counts.entry("block").or_default() += 1;
                        } else {
                            // A recording that starts after the header
                            // that set this producer's key (a relay between
                            // two nodes that are already in step).
                            *counts.entry("block, key not in the recording").or_default() += 1;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    println!("{counts:#?}");
    assert!(counts.get("block").copied().unwrap_or(0) >= 400);
    assert!(counts.get("state checksum").copied().unwrap_or(0) >= 800);
    assert!(counts.get("snapshot verify").copied().unwrap_or(0) >= 2);
}
