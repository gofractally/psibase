//! Writes and checks `doc/consensus/vectors/peer-messages.json`, the peer
//! and consensus vectors that the Rust tests (`psinode-net/tests/golden.rs`)
//! and the C++ tests (`libraries/net/test/test_vectors.cpp`) both read.
//!
//! What the file holds comes from two places:
//!
//! * the `frame` entries marked `captured`: frames a C++ psinode 0.29.0
//!   sent. Their `message`, `enveloped`, `frame` and `log` members are the
//!   input and are never rewritten; everything else of the file is derived
//!   from them here;
//! * the stored cluster capture of this crate (`fixtures/cluster`), for the
//!   block signature and the irreversibility proof.
//!
//! This test fails when the file is not what that gives. Run it with
//! `PSIBASE_WRITE_PEER_VECTORS=1` to rewrite the file; a rewrite belongs in
//! a commit that also keeps both readers passing
//! (`doc/consensus/vectors/README.md`).
#![allow(non_snake_case)]

#[path = "../../psinode-net/tests/vectors/mod.rs"]
mod vectors;

use psibase::snapshot::StateSignatureInfo;
use psibase::*;
use psinode_difftest::{capture, corpus};
use psinode_net::*;
use std::collections::BTreeMap;
use vectors::{claim, hex, unhex, verify_k1, J};

/// A block a C++ node sent, from the stored cluster capture.
struct Captured {
    /// The recording's file name and the record's index.
    origin: String,
    signed: SignedBlock,
    id: Checksum256,
}

/// Every block of the stored cluster capture, in the order of the
/// recordings' names and of their records. The full capture
/// (`PSINODE_DIFFTEST_CORPUS`) is not used: the file must not depend on it.
fn captured_blocks() -> Vec<Captured> {
    let mut result = Vec::new();
    let root = corpus::stored_fixtures().join("cluster");
    for path in corpus::p2p_recordings(&root) {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        for (i, record) in capture::read(&path).unwrap().into_iter().enumerate() {
            if !record.is_frame() {
                continue;
            }
            let block = match decode_frame(&record.payload) {
                Ok(Frame::Native(Message::Block(m))) => m.block,
                Ok(Frame::Native(Message::BlockHeader(m))) => m.block,
                _ => continue,
            };
            let signed = block.decode().unwrap();
            let id = block_id(&signed.block.header);
            result.push(Captured {
                origin: format!("fixtures/cluster/{} record {}", name, i),
                signed,
                id,
            });
        }
    }
    assert!(!result.is_empty(), "no block in {}", root.display());
    result
}

/// The keys of the producers, from the `newConsensus` of captured headers.
fn producer_claims(blocks: &[Captured]) -> BTreeMap<AccountNumber, Vec<Claim>> {
    let mut result: BTreeMap<AccountNumber, Vec<Claim>> = BTreeMap::new();
    for block in blocks {
        if let Some(consensus) = &block.signed.block.header.newConsensus {
            for producer in consensus.data.producers() {
                let claims = result.entry(producer.name).or_default();
                if !claims.contains(&producer.auth) {
                    claims.push(producer.auth.clone());
                }
            }
        }
    }
    result
}

fn frame_vectors(seeds: &[serde_json::Value], out: &mut Vec<J>) {
    let mut preimages: Vec<J> = Vec::new();
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for seed in seeds {
        if seed["kind"] != "frame" {
            continue;
        }
        assert_eq!(seed["source"], "captured", "a frame vector is a captured frame");
        let name = seed["name"].as_str().unwrap().to_string();
        let enveloped = seed["enveloped"].as_bool().unwrap();
        let frame = unhex(seed["frame"].as_str().unwrap());
        let log = seed["log"].as_str().unwrap();
        let decoded = vectors::decode(&frame, enveloped);
        assert_eq!(decoded.message, seed["message"].as_str().unwrap(), "{}", name);
        assert_eq!(decoded.log, log, "{}", name);
        assert_eq!(decoded.encoded, frame, "{}", name);
        let mut entry = vec![
            ("name", J::str(name.clone())),
            ("kind", J::str("frame")),
            ("source", J::str("captured")),
            ("message", J::str(decoded.message)),
            ("type", J::Num(decoded.type_ as u64)),
            ("enveloped", J::Bool(enveloped)),
            ("signed", J::Bool(decoded.signed.is_some())),
            ("frame", J::hex(&frame)),
            ("log", J::str(log)),
            ("fields", decoded.fields),
        ];
        if let Some(signed) = &decoded.signed {
            entry.push(("signature", J::hex(&signed.signature)));
            // The same frame sent directly and in an envelope is one
            // signed message.
            if !seen.contains(&frame) {
                seen.push(frame.clone());
                assert_eq!(
                    verify_k1(&signed.signer, &signed.preimage, &signed.signature),
                    Some(true),
                    "{}: the captured signature verifies over the preimage",
                    name
                );
                preimages.push(J::Obj(vec![
                    ("name", J::str(format!("{}/preimage", name))),
                    ("kind", J::str("signed-preimage")),
                    ("source", J::str("captured")),
                    ("message", J::str(decoded.message)),
                    ("type", J::Num(decoded.type_ as u64)),
                    ("frame", J::hex(&frame)),
                    ("preimage", J::hex(&signed.preimage)),
                    ("sha256", J::hex(&sha256(&signed.preimage))),
                    ("signer", claim(&signed.signer)),
                    ("signature", J::hex(&signed.signature)),
                ]));
            }
        }
        out.push(J::Obj(entry));
    }
    out.extend(preimages);
}

/// The first captured block that carries a signature.
fn block_signature_vector(blocks: &[Captured], out: &mut Vec<J>) {
    let claims = producer_claims(blocks);
    let block = blocks
        .iter()
        .find(|b| !b.signed.signature.is_empty())
        .expect("a signed block in the cluster capture");
    let header = &block.signed.block.header;
    let preimage = BlockSignatureInfo::new(&block.id);
    let signer = claims[&header.producer]
        .iter()
        .find(|claim| verify_k1(claim, preimage.as_ref(), &block.signed.signature) == Some(true))
        .expect("the block's signature verifies with a key of its producer");
    out.push(J::Obj(vec![
        ("name", J::str("block-signature")),
        ("kind", J::str("block-signature")),
        ("source", J::str(format!("captured: {}", block.origin))),
        ("header", J::hex(&psio::to_pssz(header))),
        ("blockNum", J::Num(header.blockNum as u64)),
        ("producer", J::account(header.producer)),
        ("blockId", J::hex(&block.id)),
        ("preimage", J::hex(preimage.as_ref())),
        ("sha256", J::hex(&sha256(preimage.as_ref()))),
        ("signer", claim(signer)),
        ("signature", J::hex(&block.signed.signature)),
    ]));
}

/// The state checksum of the captured `StateChecksumMessage` frame.
fn state_signature_vector(seeds: &[serde_json::Value], out: &mut Vec<J>) {
    let seed = seeds
        .iter()
        .find(|s| s["kind"] == "frame" && s["message"] == "StateChecksumMessage")
        .expect("a StateChecksumMessage frame");
    let frame = unhex(seed["frame"].as_str().unwrap());
    let Ok(Frame::Native(Message::StateChecksum(m))) = decode_frame(&frame) else {
        panic!("not a StateChecksumMessage");
    };
    let preimage = StateSignatureInfo::new(&m.state);
    assert_eq!(
        verify_k1(&m.signature.claim, preimage.as_ref(), &m.signature.rawData),
        Some(true)
    );
    let state = psio::to_pssz(&m.state);
    out.push(J::Obj(vec![
        ("name", J::str("state-signature")),
        ("kind", J::str("state-signature")),
        ("source", J::str("captured: the StateChecksumMessage frame")),
        ("frame", J::hex(&frame)),
        ("blockId", J::hex(&m.blockId)),
        ("serviceRoot", J::hex(&m.state.serviceRoot)),
        ("nativeRoot", J::hex(&m.state.nativeRoot)),
        ("state", J::hex(&state)),
        ("stateSha256", J::hex(&sha256(&state))),
        ("preimage", J::hex(preimage.as_ref())),
        ("sha256", J::hex(&sha256(preimage.as_ref()))),
        ("account", J::account(m.signature.account)),
        ("signer", claim(&m.signature.claim)),
        ("signature", J::hex(&m.signature.rawData)),
    ]));
}

/// The first captured irreversibility proof (`BlockConfirm` in a block's
/// `auxConsensusData`) for a block whose header was captured too.
fn bft_proof_vector(blocks: &[Captured], out: &mut Vec<J>) {
    let claims = producer_claims(blocks);
    for carrier in blocks {
        let Some(aux) = &carrier.signed.auxConsensusData else {
            continue;
        };
        let proof: BlockConfirm = psio::from_pssz(aux).unwrap();
        assert_eq!(psio::to_pssz(&proof), *aux);
        // The block the proof is for: the one of that number whose id the
        // commits were signed over.
        let commit = |confirm: &ProducerConfirm, id: &Checksum256| -> Option<J> {
            let claim_ = claims.get(&confirm.producer)?.iter().find(|claim| {
                let bytes = commit_signed_bytes(id, confirm.producer, claim);
                verify_k1(claim, &bytes, &confirm.signature) == Some(true)
            })?;
            let bytes = commit_signed_bytes(id, confirm.producer, claim_);
            Some(J::Obj(vec![
                ("producer", J::account(confirm.producer)),
                ("signer", claim(claim_)),
                ("signature", J::hex(&confirm.signature)),
                ("preimage", J::hex(&bytes)),
                ("sha256", J::hex(&sha256(&bytes))),
            ]))
        };
        let list = |confirms: &[ProducerConfirm], id: &Checksum256| -> Option<J> {
            confirms
                .iter()
                .map(|c| commit(c, id))
                .collect::<Option<Vec<J>>>()
                .map(J::Arr)
        };
        for block in blocks {
            let header = &block.signed.block.header;
            if header.blockNum != proof.blockNum || proof.commits.is_empty() {
                continue;
            }
            let Some(commits) = list(&proof.commits, &block.id) else {
                continue;
            };
            let next = match &proof.nextCommits {
                None => J::Null,
                Some(confirms) => match list(confirms, &block.id) {
                    Some(next) => next,
                    None => continue,
                },
            };
            out.push(J::Obj(vec![
                ("name", J::str("bft-proof")),
                ("kind", J::str("bft-proof")),
                (
                    "source",
                    J::str(format!(
                        "captured: auxConsensusData of block {} ({}); the proven block from {}",
                        carrier.signed.block.header.blockNum, carrier.origin, block.origin
                    )),
                ),
                ("auxConsensusData", J::hex(aux)),
                ("header", J::hex(&psio::to_pssz(header))),
                ("blockNum", J::Num(proof.blockNum as u64)),
                ("blockId", J::hex(&block.id)),
                ("commits", commits),
                ("nextCommits", next),
            ]));
            return;
        }
    }
    panic!("no irreversibility proof in the cluster capture names a captured block");
}

#[test]
fn peer_vectors_are_current() {
    let path = vectors::path();
    let text = std::fs::read_to_string(&path).unwrap();
    let seeds: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    let blocks = captured_blocks();
    let mut entries = Vec::new();
    frame_vectors(&seeds, &mut entries);
    block_signature_vector(&blocks, &mut entries);
    state_signature_vector(&seeds, &mut entries);
    bft_proof_vector(&blocks, &mut entries);
    let mut expected = String::new();
    J::Arr(entries).write(0, &mut expected);
    expected.push('\n');
    if std::env::var_os("PSIBASE_WRITE_PEER_VECTORS").is_some() {
        std::fs::write(&path, &expected).unwrap();
        println!("wrote {}", path.display());
        return;
    }
    assert!(
        text == expected,
        "{} is not what the captured frames and fixtures give; see doc/consensus/vectors/README.md",
        path.display()
    );
    let _ = hex(&[]);
}
