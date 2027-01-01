//! Writes and checks `doc/consensus/vectors/peer-messages.json`, the peer
//! and consensus vectors that the Rust tests (`psinode-net/tests/golden.rs`)
//! and the C++ tests (`libraries/net/test/test_vectors.cpp`) both read.
//!
//! What the file holds comes from two places:
//!
//! * the `frame` entries marked `captured`: frames a node sent (the Rust
//!   node, 2026-12-18, under the current account coding; they are frames
//!   of this crate's stored captures). Their `message`, `enveloped`,
//!   `frame` and `log` members are the input and are never rewritten;
//!   everything else of the file is derived from them here;
//! * the stored cluster capture of this crate (`fixtures/cluster`), for the
//!   block signature and the irreversibility proof;
//! * fixed values and fixed test keys, for the irreversibility proof by
//!   one aggregated signature (`bft-proof-aggregate`), which no node has
//!   sent yet: its block, its commits and its signatures are made here,
//!   and a capture taken again does not move them.
//!
//! `peer_vectors_are_current` fails when the file is not what all of that
//! gives, and `the_aggregated_proofs_are_current` when its three cases are
//! not what the last gives. Run them with `PSIBASE_WRITE_PEER_VECTORS=1`
//! to rewrite the file (the second rewrites its three cases and leaves the
//! rest of the file as it is); a rewrite belongs in a commit that also
//! keeps both readers passing (`doc/consensus/vectors/README.md`).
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
        assert_eq!(
            seed["source"], "captured",
            "a frame vector is a captured frame"
        );
        let name = seed["name"].as_str().unwrap().to_string();
        let enveloped = seed["enveloped"].as_bool().unwrap();
        let frame = unhex(seed["frame"].as_str().unwrap());
        let log = seed["log"].as_str().unwrap();
        let decoded = vectors::decode(&frame, enveloped);
        assert_eq!(
            decoded.message,
            seed["message"].as_str().unwrap(),
            "{}",
            name
        );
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
                    ("sha256", J::hex(&sha256(&signed.preimage)[..])),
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
        ("blockId", J::hex(&block.id[..])),
        ("preimage", J::hex(preimage.as_ref())),
        ("sha256", J::hex(&sha256(preimage.as_ref())[..])),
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
        ("blockId", J::hex(&m.blockId[..])),
        ("serviceRoot", J::hex(&m.state.serviceRoot[..])),
        ("nativeRoot", J::hex(&m.state.nativeRoot[..])),
        vectors::state_checksum_extras(&m.state)[0].clone(),
        vectors::state_checksum_extras(&m.state)[1].clone(),
        ("state", J::hex(&state)),
        ("stateSha256", J::hex(&sha256(&state)[..])),
        ("preimage", J::hex(preimage.as_ref())),
        ("sha256", J::hex(&sha256(preimage.as_ref())[..])),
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
                ("sha256", J::hex(&sha256(&bytes)[..])),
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
                ("blockId", J::hex(&block.id[..])),
                ("commits", commits),
                ("nextCommits", next),
            ]));
            return;
        }
    }
    panic!("no irreversibility proof in the cluster capture names a captured block");
}

/// THE BLOCK THE AGGREGATED PROOFS ARE FOR: a header made here from fixed
/// values, its id, and a commit of it by each of a, b and c, signed with
/// fixed secp256k1 keys under a claim that names the code of
/// `vectors::K1_CODE`. Nothing of it is captured.
fn aggregate_block() -> (BlockHeader, Checksum256, Vec<ProducerConfirm>) {
    let header = BlockHeader {
        previous: {
            let mut id = sha256(b"psibase aggregate proof vector: the block before");
            id[..4].copy_from_slice(&86u32.to_be_bytes());
            id
        },
        blockNum: 87,
        time: BlockTime::from_ticks(1_800_000_000),
        producer: "a".parse().unwrap(),
        term: 3,
        commitNum: 85,
        consensusState: sha256(b"psibase aggregate proof vector: consensus"),
        // (of a block without transactions: no root, and the hash of no
        // proofs; doc/consensus/block-sections.md, section 2)
        trxHash: sha256(&sha256(b"")[..]),
        eventMerkleRoot: [0; 32].into(),
        newConsensus: None,
        authCode: None,
        previousDelta: Some(StateDeltaRef {
            id: sha256(b"psibase aggregate proof vector: the delta before"),
            size: 0,
        }),
        deltaSet: None,
        deploymentRoot: Some(sha256(b"psibase aggregate proof vector: deployment")),
    };
    let id = block_id(&header);
    let mut commits: Vec<ProducerConfirm> = ["a", "b", "c"]
        .iter()
        .map(|name| {
            let producer: AccountNumber = name.parse().unwrap();
            let secret = secp256k1::SecretKey::from_slice(
                &sha256(format!("psibase aggregate proof vector: block key of {name}").as_bytes())
                    [..],
            )
            .unwrap();
            let public = secp256k1::PublicKey::from_secret_key(secp256k1::SECP256K1, &secret);
            let mut spki = unhex("3036301006072a8648ce3d020106052b8104000a032200");
            spki.extend_from_slice(&public.serialize());
            let signer = Claim {
                verifier: vectors::K1_CODE,
                rawData: spki.into(),
            };
            let bytes = commit_signed_bytes(&id, producer, &signer);
            let signature = secp256k1::SECP256K1
                .sign_ecdsa(
                    &secp256k1::Message::from_slice(&sha256(&bytes)[..]).unwrap(),
                    &secret,
                )
                .serialize_compact()
                .to_vec();
            assert_eq!(verify_k1(&signer, &bytes, &signature), Some(true));
            ProducerConfirm {
                producer,
                signature: signature.into(),
            }
        })
        .collect();
    commits.sort_by_key(|commit| commit.producer);
    (header, id, commits)
}

/// A proof in its other form (gofractally/psibase#2399): one signature,
/// the sum of the producers', and a bitmap of who signed. Nothing was
/// captured in this form: the three vectors are constructed, for the block
/// of [`aggregate_block`], with the fixed test keys of `vectors::bls`. A
/// claim for finality names the code of `vectors::bls_code`.
///
/// * `bft-proof-aggregate`: producers a, b, c, d, of whom a, c and d signed.
/// * `bft-proof-aggregate-ten`: ten producers (two bytes of bitmap), eight
///   signed; the producers are in ascending order of their account
///   NUMBERS, which is not the order of their names as text.
/// * `bft-proof-aggregate-next`: a commit of each of a, b and c, one
///   signature each, for the producers; one signature for the next
///   producers b and e, as during a change to the aggregated form.
fn bft_proof_aggregate_vectors(out: &mut Vec<J>) {
    use vectors::bls;
    let (header, id, commits) = aggregate_block();
    let (header, id) = (&header, &id);
    let block_num = header.blockNum;
    let preimage = aggregate_commit_preimage(id);
    let hash = sha256(&preimage);
    let verifier = vectors::bls_code();
    // The producers, in ascending order of their account numbers (the
    // value, not the text), and who signed
    let side = |producers: &[(&str, bool)]| -> (AggregateConfirm, J) {
        let mut names: Vec<(AccountNumber, bool)> = producers
            .iter()
            .map(|(name, signed)| (name.parse().unwrap(), *signed))
            .collect();
        names.sort();
        let mut sum = Vec::new();
        let mut keys = Vec::new();
        let mut list = Vec::new();
        for (name, signed) in &names {
            let sk = bls::secret(&name.to_string());
            let signature = bls::sign(&sk, &hash[..]);
            if *signed {
                sum.push(signature);
                keys.push(bls::public(&sk).to_vec());
            }
            list.push(J::Obj(vec![
                ("producer", J::account(*name)),
                (
                    "finality",
                    claim(&Claim {
                        verifier,
                        rawData: bls::public(&sk).to_vec().into(),
                    }),
                ),
                ("signed", J::Bool(*signed)),
                ("signature", J::hex(&signature)),
            ]));
        }
        let signed: Vec<bool> = names.iter().map(|(_, signed)| *signed).collect();
        let confirm = AggregateConfirm {
            signers: bls::bitmap(&signed),
            signature: bls::aggregate(&sum).to_vec(),
        };
        assert!(bls::verify_aggregate(&keys, &hash[..], &confirm.signature));
        let described = J::Obj(vec![
            ("producers", J::Arr(list)),
            ("signers", J::hex(&confirm.signers)),
            ("signature", J::hex(&confirm.signature)),
        ]);
        (confirm, described)
    };
    let mut vector =
        |name: &'static str, what: &str, record: BlockConfirm, aggregate: J, next: J| {
            out.push(J::Obj(vec![
                ("name", J::str(name)),
                ("kind", J::str("bft-proof-aggregate")),
                ("source", J::str(format!("constructed: {}", what))),
                ("auxConsensusData", J::hex(&psio::to_pssz(&record))),
                ("header", J::hex(&psio::to_pssz(header))),
                ("blockNum", J::Num(record.blockNum as u64)),
                ("blockId", J::hex(&id[..])),
                ("preimage", J::hex(&preimage)),
                ("sha256", J::hex(&hash[..])),
                ("commits", J::Num(record.commits.len() as u64)),
                ("aggregate", aggregate),
                ("nextAggregate", next),
            ]));
        };
    let (aggregate, described) = side(&[("a", true), ("b", false), ("c", true), ("d", true)]);
    vector(
        "bft-proof-aggregate",
        "a block made here, proved by one signature of a, c and d out of a, b, c, d",
        BlockConfirm {
            blockNum: block_num,
            commits: Vec::new(),
            nextCommits: None,
            aggregate: Some(aggregate),
            nextAggregate: None,
        },
        described,
        J::Null,
    );
    // More producers than one byte of bitmap holds, and names whose order
    // as account numbers (the order the bitmap goes by) is not their order
    // as text.
    let ten = [
        ("zoe", true),
        ("b", true),
        ("alice", false),
        ("z", true),
        ("bob-2", true),
        ("a1", true),
        ("prod+10", false),
        ("prod+9", true),
        ("aa", true),
        ("y-y", true),
    ];
    {
        let mut by_value: Vec<AccountNumber> =
            ten.iter().map(|(n, _)| n.parse().unwrap()).collect();
        by_value.sort();
        let mut by_text: Vec<String> = ten.iter().map(|(n, _)| n.to_string()).collect();
        by_text.sort();
        assert_ne!(
            by_value.iter().map(|a| a.to_string()).collect::<Vec<_>>(),
            by_text
        );
    }
    let (aggregate, described) = side(&ten);
    assert_eq!(aggregate.signers.len(), 2);
    vector(
        "bft-proof-aggregate-ten",
        "the same block, proved by one signature of eight of ten producers, whose order as account numbers is not their order as text",
        BlockConfirm {
            blockNum: block_num,
            commits: Vec::new(),
            nextCommits: None,
            aggregate: Some(aggregate),
            nextAggregate: None,
        },
        described,
        J::Null,
    );
    let (next, described) = side(&[("b", true), ("e", true)]);
    vector(
        "bft-proof-aggregate-next",
        "the same block with a commit of each of a, b and c, made here with fixed keys, and one signature of the next producers b and e",
        BlockConfirm {
            blockNum: block_num,
            commits,
            nextCommits: None,
            aggregate: None,
            nextAggregate: Some(next),
        },
        J::Null,
        described,
    );
}

/// One of the two tests reads and writes the file at a time. (The one
/// that waits for a capture ends by a panic while it holds this, so what
/// a holder left is taken as it is.)
static FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The objects of the file, each as the text the writer gave it: the file
/// is an array, one object after another at one level.
fn objects_of(text: &str) -> Vec<String> {
    let body = text
        .strip_prefix("[\n  {\n")
        .and_then(|rest| rest.strip_suffix("\n]\n"))
        .expect("the file is an array of objects, as its writer writes it");
    body.split(",\n  {\n")
        .map(|object| format!("  {{\n{object}"))
        .collect()
}

/// THE THREE CASES MADE HERE ARE WHAT THE FILE HAS. They need no capture,
/// so they are held while the rest of the file waits for one.
#[test]
fn the_aggregated_proofs_are_current() {
    let _one = FILE.lock().unwrap_or_else(|held| held.into_inner());
    let path = vectors::path();
    let text = std::fs::read_to_string(&path).unwrap();
    let mut made = Vec::new();
    bft_proof_aggregate_vectors(&mut made);
    let made: Vec<String> = made
        .iter()
        .map(|object| {
            let mut text = "  ".to_string();
            object.write(1, &mut text);
            text
        })
        .collect();
    assert_eq!(made.len(), 3);
    let aggregated = |object: &String| {
        let value: serde_json::Value = serde_json::from_str(object).unwrap();
        value["kind"] == "bft-proof-aggregate"
    };
    let (stored, others): (Vec<String>, Vec<String>) =
        objects_of(&text).into_iter().partition(aggregated);
    // (the file's text is its objects and nothing more)
    assert_eq!(
        format!("[\n{}\n]\n", objects_of(&text).join(",\n")),
        text,
        "{}",
        path.display()
    );
    if std::env::var_os("PSIBASE_WRITE_PEER_VECTORS").is_some() {
        let all: Vec<String> = others.into_iter().chain(made).collect();
        std::fs::write(&path, format!("[\n{}\n]\n", all.join(",\n"))).unwrap();
        println!("wrote the aggregated proofs of {}", path.display());
        return;
    }
    assert!(
        stored == made,
        "the aggregated proofs of {} are not what this test makes; see doc/consensus/vectors/README.md",
        path.display()
    );
}

#[test]
// Waits for the capture to be taken again by a Rust node whose packages name code by its
// whole hash: the frames and the fixtures hold claims of the form before that
// (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "pssz: header cuts a known field")]
fn peer_vectors_are_current() {
    let _one = FILE.lock().unwrap_or_else(|held| held.into_inner());
    let path = vectors::path();
    let text = std::fs::read_to_string(&path).unwrap();
    let seeds: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    let blocks = captured_blocks();
    let mut entries = Vec::new();
    frame_vectors(&seeds, &mut entries);
    block_signature_vector(&blocks, &mut entries);
    state_signature_vector(&seeds, &mut entries);
    bft_proof_vector(&blocks, &mut entries);
    bft_proof_aggregate_vectors(&mut entries);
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
