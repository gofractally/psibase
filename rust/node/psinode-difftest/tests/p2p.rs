//! T05 against what the nodes of the capture sent each other (the Rust node
//! since 2026-12-09, `NOTES.md`; fixture F2: the recordings
//! `p2p-tap` and `ws-relay` make), and T02's ids and signature preimages
//! against the same traffic.
//!
//! Runs over the fixtures stored in `fixtures/` and, when
//! `PSINODE_DIFFTEST_CORPUS` names a directory, over a full capture too.
#![allow(non_snake_case)]

use psibase::snapshot::StateSignatureInfo;
use psibase::*;
use psinode_difftest::capture::{self, Dir, Record};
use psinode_difftest::corpus;
use psinode_difftest::sig::{verify_k1, Verdict};
use psinode_difftest::snapshot_file::SnapshotFile;
use psinode_net::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn recordings() -> Vec<(PathBuf, Vec<Record>)> {
    let files: Vec<PathBuf> = corpus::roots()
        .iter()
        .flat_map(|root| corpus::p2p_recordings(root))
        .collect();
    assert!(
        !files.is_empty(),
        "no recordings under {:?}",
        corpus::roots()
    );
    files
        .into_iter()
        .map(|path| {
            let records = capture::read(&path).unwrap();
            (path, records)
        })
        .collect()
}

/// Every frame of every recording, with where it came from.
fn frames() -> Vec<(String, Dir, Vec<u8>)> {
    let mut result = Vec::new();
    for (path, records) in recordings() {
        for (i, record) in records.into_iter().enumerate() {
            if record.is_frame() {
                result.push((
                    format!("{} record {}", path.display(), i),
                    record.dir,
                    record.payload,
                ));
            }
        }
    }
    result
}

/// The native messages of a frame, with the content of routing envelopes
/// (and of envelopes inside them) unwrapped.
fn flatten(message: Message, out: &mut Vec<Message>) {
    if let Message::RoutingEnvelope(envelope) = &message {
        if let Ok(Some(inner)) = decode_native(&envelope.data) {
            flatten(inner, out);
        }
    }
    out.push(message);
}

fn native_messages() -> Vec<(String, Message)> {
    let mut result = Vec::new();
    for (what, _, frame) in frames() {
        if let Ok(Frame::Native(message)) = decode_frame(&frame) {
            let mut all = Vec::new();
            flatten(message, &mut all);
            result.extend(all.into_iter().map(|m| (what.clone(), m)));
        }
    }
    result
}

/// Every captured frame decodes, and encodes back to the same bytes. A
/// frame the dispatch table ignores, or one that does not decode, fails:
/// C++ nodes do not send such frames to each other.
#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: the signed messages of the recordings hold claims of the form before that (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "pssz: header cuts a known field")]
fn every_frame_round_trips() {
    let mut counts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut total = 0;
    for (what, _, frame) in frames() {
        let decoded = decode_frame(&frame).unwrap_or_else(|e| panic!("{}: {}", what, e));
        let name = match &decoded {
            Frame::Native(m) => m.name().to_string(),
            Frame::Service(m) => m.name().to_string(),
            Frame::Ignored(t) => panic!("{}: type {} has no handler", what, t),
        };
        let again = decoded.encode().unwrap();
        assert!(again == frame, "{}: {} re-encodes differently", what, name);
        let entry = counts.entry(name).or_default();
        entry.0 += 1;
        entry.1 += frame.len();
        total += 1;
    }
    for (name, (count, bytes)) in &counts {
        println!("{:>28} {:>6} frames {:>11} bytes", name, count, bytes);
    }
    println!("{} frames round-trip", total);
    assert!(total > 0);
}

/// What travels inside: the content of a routing envelope is a framed
/// message; a signed message's `data` is the message; a block message's
/// `block` is a signed block. Each decodes and packs back to the bytes
/// that were carried.
#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: the signed messages of the recordings hold claims of the form before that (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "pssz: header cuts a known field")]
fn nested_content_round_trips() {
    let mut envelopes = 0;
    let mut signed = 0;
    let mut blocks = 0;
    let mut confirms = 0;
    fn inner<T: NeedsSignature>(what: &str, m: &SignedMessage<T>) {
        let value = m
            .unpack()
            .unwrap_or_else(|e| panic!("{}: signed data: {}", what, e));
        assert!(
            psio::to_pssz(&value) == m.data.bytes(),
            "{}: signed data re-encodes differently",
            what
        );
        assert_eq!(
            serialize_unsigned_message(&value),
            m.signed_bytes(),
            "{}",
            what
        );
    }
    for (what, message) in native_messages() {
        match &message {
            Message::RoutingEnvelope(envelope) => {
                let content = decode_native(&envelope.data)
                    .unwrap_or_else(|e| panic!("{}: envelope content: {}", what, e))
                    .unwrap_or_else(|| panic!("{}: envelope content has no handler", what));
                assert!(
                    content.encode() == envelope.data,
                    "{}: envelope content",
                    what
                );
                envelopes += 1;
            }
            Message::Confirm(m) => inner(&what, m),
            Message::RequestVoteRequest(m) => inner(&what, m),
            Message::RequestVoteResponse(m) => inner(&what, m),
            Message::Prepare(m) => inner(&what, m),
            Message::Commit(m) => inner(&what, m),
            Message::ViewChange(m) => inner(&what, m),
            Message::WasmProducer(m) => inner(&what, m),
            Message::Block(BlockMessage { block })
            | Message::BlockHeader(BlockHeaderMessage { block }) => {
                psio::pssz::validate_strict::<psio::pssz::Pssz, SignedBlock>(block.bytes())
                    .unwrap_or_else(|e| panic!("{}: block: {}", what, e));
                let value = block.decode().unwrap();
                assert!(
                    psio::to_pssz(&value) == block.bytes(),
                    "{}: block re-encodes differently",
                    what
                );
                if let Some(aux) = &value.auxConsensusData {
                    let confirm: BlockConfirm = psio::from_pssz(aux)
                        .unwrap_or_else(|e| panic!("{}: auxConsensusData: {}", what, e));
                    assert!(psio::to_pssz(&confirm) == *aux, "{}: BlockConfirm", what);
                    confirms += 1;
                }
                if matches!(message, Message::BlockHeader(_)) {
                    assert!(value.block.transactions.is_empty(), "{}", what);
                }
                blocks += 1;
            }
            _ => {}
        }
        if message.is_signed() {
            signed += 1;
        }
    }
    println!(
        "envelopes {}, signed messages {}, blocks {} (with BlockConfirm {})",
        envelopes, signed, blocks, confirms
    );
}

/// A listening peer is sent the chain: one `BlockMessage` per block from 2
/// to the head, each linking to the one before by the id Rust computes; the
/// hellos and the state checksums name ids Rust computes too.
#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: a header that announces a change of consensus holds claims of the form before that (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "pssz: header cuts a known field")]
fn a_tap_receives_the_chain_in_order() {
    let mut taps = 0;
    for (path, records) in recordings() {
        if !path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("tap-")
        {
            continue;
        }
        taps += 1;
        let name = path.display().to_string();
        let mut ids: BTreeMap<u32, Checksum256> = BTreeMap::new();
        let mut elided = 0;
        let mut expected = 2;
        let mut hellos = Vec::new();
        let mut checksums = Vec::new();
        for record in &records {
            if record.dir != Dir::ToClient {
                continue;
            }
            if let Some(e) = record.elided() {
                // A stored fixture leaves large blocks out; they keep their
                // place in the sequence.
                assert_eq!(e.type_, 34, "{}: only blocks are large", name);
                expected += 1;
                elided += 1;
                continue;
            }
            if !record.is_frame() {
                continue;
            }
            match decode_frame(&record.payload).unwrap() {
                Frame::Native(Message::Block(m)) => {
                    let signed = m.block.decode().unwrap();
                    let header = &signed.block.header;
                    assert_eq!(
                        header.blockNum, expected,
                        "{}: blocks arrive in order",
                        name
                    );
                    if let Some(previous) = ids.get(&(header.blockNum - 1)) {
                        assert_eq!(
                            header.previous, *previous,
                            "{}: block {}",
                            name, header.blockNum
                        );
                    }
                    assert!(
                        psibase::body_matches_header(&signed.block),
                        "{}: block {}",
                        name,
                        header.blockNum
                    );
                    ids.insert(header.blockNum, block_id(header));
                    expected += 1;
                }
                Frame::Native(Message::Hello(m)) => hellos.push(m),
                Frame::Native(Message::StateChecksum(m)) => checksums.push(m),
                _ => {}
            }
        }
        assert!(!ids.is_empty(), "{}: no blocks", name);
        for hello in &hellos {
            assert_eq!(get_block_num(&hello.xid._id), hello.xid._num, "{}", name);
            if let Some(id) = ids.get(&hello.xid._num) {
                assert_eq!(
                    hello.xid._id, *id,
                    "{}: hello for block {}",
                    name, hello.xid._num
                );
            }
        }
        let mut named = 0;
        for checksum in &checksums {
            if let Some(id) = ids.get(&get_block_num(&checksum.blockId)) {
                assert_eq!(checksum.blockId, *id, "{}: state checksum", name);
                named += 1;
            }
        }
        println!(
            "{}: blocks 2..={} ({} decoded, {} elided), {} hellos, {} state checksums ({} for decoded blocks)",
            name,
            expected - 1,
            ids.len(),
            elided,
            hellos.len(),
            checksums.len(),
            named
        );
    }
    assert!(taps > 0, "no tap recording");
}

/// The ids Rust computes for captured blocks are the ids the nodes of the
/// capture logged ("Produced block", "Accepted block", ...): `block-ids.txt` beside
/// the recordings.
#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: a header that announces a change of consensus holds claims of the form before that (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "pssz: header cuts a known field")]
fn block_ids_are_the_ids_the_nodes_logged() {
    let mut compared = 0;
    let mut dirs: BTreeSet<PathBuf> = BTreeSet::new();
    for (path, _) in recordings() {
        dirs.insert(path.parent().unwrap().to_path_buf());
    }
    for dir in dirs {
        let Ok(text) = std::fs::read_to_string(dir.join("block-ids.txt")) else {
            continue;
        };
        let logged: BTreeSet<String> = text
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split_whitespace().nth(1).map(str::to_string))
            .collect();
        assert!(!logged.is_empty(), "{}: empty block-ids.txt", dir.display());
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut check = |what: &str, header: &BlockHeader| {
            let id = checksum_to_string(&block_id(header));
            assert!(
                logged.contains(&id),
                "{}: block {} has id {}, which no C++ node logged",
                what,
                header.blockNum,
                id
            );
            seen.insert(id);
        };
        for path in corpus::p2p_recordings(&dir) {
            for record in capture::read(&path).unwrap() {
                if !record.is_frame() {
                    continue;
                }
                if let Ok(Frame::Native(Message::Block(m))) = decode_frame(&record.payload) {
                    check(
                        &path.display().to_string(),
                        &m.block.decode().unwrap().block.header,
                    );
                }
            }
        }
        for path in corpus::snapshot_files(&dir) {
            let file = SnapshotFile::read(&path).unwrap();
            for row in file.db(DbId::BlockLog) {
                let block: Block = psio::from_pssz(&row.value).unwrap();
                check(&path.display().to_string(), &block.header);
            }
        }
        println!(
            "{}: {} distinct block ids computed, all among the {} the C++ nodes logged",
            dir.display(),
            seen.len(),
            logged.len()
        );
        compared += seen.len();
    }
    assert!(compared > 0, "no block-ids.txt beside any recording");
}

/// Every producer key that appears in any captured block header.
fn producer_claims() -> BTreeMap<AccountNumber, Vec<Claim>> {
    let mut result: BTreeMap<AccountNumber, Vec<Claim>> = BTreeMap::new();
    for (_, message) in native_messages() {
        let block = match &message {
            Message::Block(m) => &m.block,
            Message::BlockHeader(m) => &m.block,
            _ => continue,
        };
        let signed = block.decode().unwrap();
        if let Some(consensus) = &signed.block.header.newConsensus {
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

fn any_valid(claims: &[Claim], data: &[u8], signature: &[u8]) -> bool {
    claims
        .iter()
        .any(|claim| verify_k1(claim, data, signature) == Verdict::Valid)
}

/// The signatures C++ nodes made verify over the bytes Rust builds:
///
/// * a block: `00 ce a8 'B' || blockId`;
/// * a state checksum: `00 ce a8 'C' || sha256(pssz(StateChecksum))`;
/// * a signed message: `[type] || data` as carried;
/// * a commit in an irreversibility proof (`BlockConfirm`) and a prepare in
///   a view change, which carry only `(producer, signature)`: the message
///   rebuilt from `(block_id, producer, claim)` and re-encoded (2.9).
#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: the producers' claims are read from headers that hold them in the form before that, so none is found for a signature (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "signature of block")]
fn signatures_verify_over_rust_bytes() {
    let claims = producer_claims();
    let mut counts: BTreeMap<&'static str, (usize, usize)> = BTreeMap::new();
    let mut tally = |what: &'static str, valid: bool| {
        let entry = counts.entry(what).or_default();
        entry.0 += valid as usize;
        entry.1 += 1;
    };
    fn check<T: NeedsSignature>(what: &str, m: &SignedMessage<T>) -> Option<bool> {
        let value = m.unpack().unwrap();
        match verify_k1(value.signer(), &m.signed_bytes(), &m.signature) {
            Verdict::Valid => Some(true),
            Verdict::Invalid => panic!("{}: signature does not verify", what),
            Verdict::NotChecked => None,
        }
    }
    for (what, message) in native_messages() {
        match &message {
            Message::Block(BlockMessage { block })
            | Message::BlockHeader(BlockHeaderMessage { block }) => {
                let signed = block.decode().unwrap();
                let header = &signed.block.header;
                let id = block_id(header);
                if !signed.signature.is_empty() {
                    let preimage = BlockSignatureInfo::new(&id);
                    let keys = claims.get(&header.producer).cloned().unwrap_or_default();
                    let valid = any_valid(&keys, preimage.as_ref(), &signed.signature);
                    assert!(valid, "{}: signature of block {}", what, header.blockNum);
                    tally("block", valid);
                }
                if let Some(aux) = &signed.auxConsensusData {
                    let confirm: BlockConfirm = psio::from_pssz(aux).unwrap();
                    // The proof is for the block that began the consensus
                    // change, which this block makes irreversible; its id
                    // is not in this message. It is checked where the block
                    // is known: see `block_confirms_verify`.
                    let _ = confirm;
                }
            }
            Message::StateChecksum(m) => {
                let preimage = StateSignatureInfo::new(&m.state);
                match verify_k1(&m.signature.claim, preimage.as_ref(), &m.signature.rawData) {
                    Verdict::Valid => tally("state checksum", true),
                    Verdict::Invalid => panic!("{}: state signature", what),
                    Verdict::NotChecked => {}
                }
            }
            Message::SnapshotVerify(m) => {
                let preimage = StateSignatureInfo::new(&m.hash);
                for signature in &m.signatures {
                    match verify_k1(&signature.claim, preimage.as_ref(), &signature.rawData) {
                        Verdict::Valid => tally("snapshot verify", true),
                        Verdict::Invalid => panic!("{}: snapshot signature", what),
                        Verdict::NotChecked => {}
                    }
                }
            }
            Message::Confirm(m) => {
                if let Some(v) = check(&what, m) {
                    tally("ConfirmMessage", v)
                }
            }
            Message::RequestVoteRequest(m) => {
                if let Some(v) = check(&what, m) {
                    tally("RequestVoteRequest", v)
                }
            }
            Message::RequestVoteResponse(m) => {
                if let Some(v) = check(&what, m) {
                    tally("RequestVoteResponse", v)
                }
            }
            Message::Prepare(m) => {
                if let Some(v) = check(&what, m) {
                    tally("PrepareMessage", v)
                }
                // The reconstruction rule: the signed bytes are those of
                // the message rebuilt from its three members.
                let value = m.unpack().unwrap();
                assert_eq!(
                    prepare_signed_bytes(&value.block_id, value.producer, &value.signer),
                    m.signed_bytes(),
                    "{}",
                    what
                );
            }
            Message::Commit(m) => {
                if let Some(v) = check(&what, m) {
                    tally("CommitMessage", v)
                }
                let value = m.unpack().unwrap();
                assert_eq!(
                    commit_signed_bytes(&value.block_id, value.producer, &value.signer),
                    m.signed_bytes(),
                    "{}",
                    what
                );
            }
            Message::ViewChange(m) => {
                if let Some(v) = check(&what, m) {
                    tally("ViewChangeMessage", v)
                }
                let value = m.unpack().unwrap();
                let lists = [Some(&value.prepares), value.nextPrepares.as_ref()];
                for confirm in lists.into_iter().flatten().flatten() {
                    let keys = claims.get(&confirm.producer).cloned().unwrap_or_default();
                    let valid = keys.iter().any(|claim| {
                        let bytes =
                            prepare_signed_bytes(&value.best_prepared, confirm.producer, claim);
                        verify_k1(claim, &bytes, &confirm.signature) == Verdict::Valid
                    });
                    assert!(
                        valid,
                        "{}: prepare by {} in a view change",
                        what, confirm.producer
                    );
                    tally("prepare in ViewChangeMessage", valid);
                }
            }
            Message::WasmProducer(m) => {
                if let Some(v) = check(&what, m) {
                    tally("WasmProducerMessage", v)
                }
            }
            _ => {}
        }
    }
    for (what, (valid, total)) in &counts {
        println!("{:>30}: {} of {} signatures verify", what, valid, total);
        assert_eq!(valid, total);
    }
    assert!(counts.contains_key("state checksum"));
}

/// An irreversibility proof (`BlockConfirm` in `auxConsensusData`) holds
/// `(producer, signature)` pairs. Each signature verifies over the
/// `CommitMessage` rebuilt for the block the proof names by number, with
/// that producer's claim; and the producers are in strictly ascending
/// order.
#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: the producers' claims are read from headers that hold them in the form before that, so none is found for a commit (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "commit by a for block")]
fn block_confirms_verify() {
    let claims = producer_claims();
    // Ids by number, for every fork seen.
    let mut ids: BTreeMap<u32, BTreeSet<Checksum256>> = BTreeMap::new();
    let mut proofs: Vec<(String, BlockConfirm)> = Vec::new();
    for (what, message) in native_messages() {
        let block = match &message {
            Message::Block(m) => &m.block,
            Message::BlockHeader(m) => &m.block,
            _ => continue,
        };
        let signed = block.decode().unwrap();
        ids.entry(signed.block.header.blockNum)
            .or_default()
            .insert(block_id(&signed.block.header));
        if let Some(aux) = &signed.auxConsensusData {
            proofs.push((what, psio::from_pssz(aux).unwrap()));
        }
    }
    let mut verified = 0;
    let mut unknown_block = 0;
    for (what, proof) in &proofs {
        let Some(candidates) = ids.get(&proof.blockNum) else {
            unknown_block += 1;
            continue;
        };
        let lists = [Some(&proof.commits), proof.nextCommits.as_ref()];
        for list in lists.into_iter().flatten() {
            for pair in list.windows(2) {
                assert!(
                    pair[0].producer < pair[1].producer,
                    "{}: commits out of order",
                    what
                );
            }
            for confirm in list {
                let keys = claims.get(&confirm.producer).cloned().unwrap_or_default();
                let valid = candidates.iter().any(|id| {
                    keys.iter().any(|claim| {
                        let bytes = commit_signed_bytes(id, confirm.producer, claim);
                        verify_k1(claim, &bytes, &confirm.signature) == Verdict::Valid
                    })
                });
                assert!(
                    valid,
                    "{}: commit by {} for block {}",
                    what, confirm.producer, proof.blockNum
                );
                verified += 1;
            }
        }
    }
    println!(
        "{} irreversibility proofs, {} commit signatures verify over rebuilt CommitMessages ({} proofs for blocks not captured)",
        proofs.len(),
        verified,
        unknown_block
    );
}

/// The text Rust prints for a message is the text the C++ node logged for
/// it (`messages-logged.txt` beside the recordings: every "Sending
/// message:" and "Received message:" line of the nodes' logs).
#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: a block whose header holds claims of the form before that is logged as one that is not read (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "its header is not a header")]
fn log_strings_are_the_ones_cpp_logged() {
    let mut dirs: BTreeSet<PathBuf> = BTreeSet::new();
    for (path, _) in recordings() {
        dirs.insert(path.parent().unwrap().to_path_buf());
    }
    let mut compared = 0;
    for dir in dirs {
        let Ok(text) = std::fs::read_to_string(dir.join("messages-logged.txt")) else {
            continue;
        };
        let logged: BTreeSet<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
        let mut by_type: BTreeMap<&'static str, usize> = BTreeMap::new();
        for path in corpus::p2p_recordings(&dir) {
            // What a tap sends is logged by no node at debug level as sent;
            // what it receives was logged as sent by the node. Relays carry
            // only what nodes sent.
            for record in capture::read(&path).unwrap() {
                if !record.is_frame() {
                    continue;
                }
                let Ok(Frame::Native(message)) = decode_frame(&record.payload) else {
                    continue;
                };
                let text = message.to_log_string();
                assert!(
                    logged.contains(text.as_str()),
                    "{}: no C++ node logged {:?}",
                    path.display(),
                    text
                );
                *by_type.entry(message.name()).or_default() += 1;
                compared += 1;
            }
        }
        println!("{}: {:?}", dir.display(), by_type);
    }
    assert!(compared > 0, "no messages-logged.txt beside any recording");
}

/// The types a capture must hold for the codec to count as exercised. With
/// a full capture: every type of the plan's catalogue (4.4) that the
/// capture scenarios are known to produce. `ProducerMessage` (2) is not
/// used by psinode.
#[test]
fn message_type_coverage() {
    // WITH A FULL CAPTURE (PSINODE_DIFFTEST_CORPUS, written by a node of this tree) the
    // types are all there: the plain test.
    if corpus::full_corpus().is_some() {
        message_types_are_covered();
        return;
    }
    // THE STORED FIXTURES ALONE wait to be captured again by a Rust node whose packages
    // name code by its whole hash: the signed messages of the recordings hold claims of
    // the form before that and are not read (gofractally/psibase#3275), so type 42 is
    // not seen. That is held here as it is, and a pass is red. It was a should_panic
    // mark on the whole test, which went red wherever a full capture was there too.
    // Take this half out in the commit that lands the capture.
    let said = std::panic::catch_unwind(message_types_are_covered)
        .err()
        .map(|e| {
            e.downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default()
        });
    match said {
        None => panic!(
            "the stored fixtures alone hold every required type now: take the half of this \
             test that waits for the capture out"
        ),
        Some(said) => assert!(
            said.contains("no message of type 42"),
            "the stored fixtures fail in another way than the one waited for: {said}"
        ),
    }
}

fn message_types_are_covered() {
    let mut seen: BTreeSet<u8> = BTreeSet::new();
    let mut service: BTreeSet<u8> = BTreeSet::new();
    for (_, _, frame) in frames() {
        if let Ok(Frame::Service(m)) = decode_frame(&frame) {
            service.insert(m.type_());
        }
    }
    for (_, message) in native_messages() {
        seen.insert(message.type_());
    }
    // Elided frames of the stored fixtures still count for their type.
    for (_, records) in recordings() {
        for record in records {
            if let Some(e) = record.elided() {
                seen.insert(e.type_);
            }
        }
    }
    let missing: Vec<u8> = NATIVE_MESSAGE_TYPES
        .iter()
        .copied()
        .filter(|t| !seen.contains(t))
        .collect();
    println!(
        "native types seen {:?}; never seen {:?}; service types seen {:?}",
        seen, missing, service
    );
    // Init, route update, request routes, hello, block, state checksum:
    // any connection between two nodes of a chain with checkpoints.
    for required in [1u8, 4, 6, 32, 34, 42] {
        assert!(seen.contains(&required), "no message of type {}", required);
    }
    for required in [64u8, 66] {
        assert!(
            service.contains(&required),
            "no service message of type {}",
            required
        );
    }
    // The cluster scenario adds routing envelopes, CFT and BFT traffic and a
    // snapshot transfer.
    let cluster = recordings()
        .iter()
        .any(|(path, _)| path.components().any(|c| c.as_os_str() == "cluster"));
    if cluster {
        for required in [3u8, 35, 36, 37, 38, 39, 40, 43, 44, 45] {
            assert!(
                seen.contains(&required),
                "no message of type {} in a cluster capture",
                required
            );
        }
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Malformed frames are errors, not panics: truncations, byte flips, bit
/// flips, type-byte swaps and splices of captured frames, at least 100,000
/// of them. A frame that still decodes must also encode and print.
#[test]
fn mutated_frames_never_panic() {
    // Small frames whole; large ones (blocks of megabytes) by their first
    // bytes, where the structure is.
    let mut seeds: Vec<Vec<u8>> = Vec::new();
    let mut distinct: BTreeSet<Vec<u8>> = BTreeSet::new();
    for (_, _, frame) in frames() {
        let frame = if frame.len() > 4096 {
            frame[..4096].to_vec()
        } else {
            frame
        };
        if distinct.insert(frame.clone()) {
            seeds.push(frame);
        }
    }
    assert!(!seeds.is_empty());
    let mut rng = Rng(0x7e57);
    let mut total = 0u64;
    let mut ok = 0u64;
    let mut ignored = 0u64;
    let mut malformed = 0u64;
    let mut other = 0u64;
    let mut exercise = |bytes: &[u8]| {
        total += 1;
        match decode_frame(bytes) {
            Ok(Frame::Native(message)) => {
                ok += 1;
                let _ = message.encode();
                let _ = message.to_log_string();
                if let Message::RoutingEnvelope(envelope) = &message {
                    let _ = decode_native(&envelope.data);
                    let _ = message_to_string(&envelope.data);
                }
            }
            Ok(Frame::Service(message)) => {
                ok += 1;
                let _ = message.encode();
            }
            Ok(Frame::Ignored(_)) => ignored += 1,
            Err(DecodeError::Malformed { .. }) => malformed += 1,
            Err(_) => other += 1,
        }
        // The same bytes through the envelope path.
        let _ = decode_native(bytes);
        let _ = decode_service(bytes);
    };
    exercise(&[]);
    // Every truncation of every small seed.
    for seed in &seeds {
        if seed.len() <= 512 {
            for len in 0..seed.len() {
                exercise(&seed[..len]);
            }
        }
    }
    // Every type byte over every distinct seed shape (first 200 seeds).
    for seed in seeds.iter().take(200) {
        let mut copy = seed.clone();
        for type_ in 0..=255u8 {
            copy[0] = type_;
            exercise(&copy);
        }
    }
    let rounds = 150_000;
    for round in 0..rounds {
        let mut bytes = seeds[rng.below(seeds.len())].clone();
        match round % 6 {
            0 => {
                // truncate
                let len = rng.below(bytes.len() + 1);
                bytes.truncate(len);
            }
            1 => {
                // flip one byte
                let i = rng.below(bytes.len());
                bytes[i] ^= (rng.next() as u8) | 1;
            }
            2 => {
                // flip one bit
                let i = rng.below(bytes.len());
                bytes[i] ^= 1 << rng.below(8);
            }
            3 => {
                // several byte flips, biased to the head (offsets, sizes)
                for _ in 0..1 + rng.below(4) {
                    let i = rng.below(bytes.len().min(64));
                    bytes[i] = rng.next() as u8;
                }
            }
            4 => {
                // extend with junk
                for _ in 0..1 + rng.below(16) {
                    bytes.push(rng.next() as u8);
                }
            }
            _ => {
                // splice the tail of another frame
                let other = &seeds[rng.below(seeds.len())];
                let cut = rng.below(bytes.len() + 1);
                bytes.truncate(cut);
                let from = rng.below(other.len() + 1);
                bytes.extend_from_slice(&other[from..]);
            }
        }
        exercise(&bytes);
    }
    println!(
        "{} mutated frames from {} distinct seeds: {} decoded, {} ignored, {} malformed, {} other errors; no panic",
        total,
        seeds.len(),
        ok,
        ignored,
        malformed,
        other
    );
    assert!(total >= 100_000);
    assert!(malformed > 0);
}

/// The framing rules of the plan's 4.2, on hand-made frames.
#[test]
fn framing_rules() {
    assert_eq!(decode_frame(&[]), Err(DecodeError::Empty));
    // Types with no handler are ignored, whatever follows.
    // (48 and 49 are the two messages of attesting delta sets)
    for type_ in [0u8, 2, 7, 31, 33, 50, 63] {
        assert_eq!(decode_frame(&[type_, 1, 2, 3]), Ok(Frame::Ignored(type_)));
    }
    // Every native type of the table is handled, and 2 is not in it.
    for type_ in 0..64u8 {
        let handled = !matches!(decode_frame(&[type_]), Ok(Frame::Ignored(_)));
        assert_eq!(
            handled,
            NATIVE_MESSAGE_TYPES.contains(&type_),
            "type {}",
            type_
        );
    }
    // A bare frame of type 64 is the service's IdMessage, not a
    // WasmProducerMessage.
    let id = ServiceMessage::Id(IdMessage {
        nodeId: 7,
        connectionId: -1,
    });
    assert_eq!(decode_frame(&id.encode()), Ok(Frame::Service(id.clone())));
    assert!(matches!(
        decode_frame(&[200]),
        Err(DecodeError::UnknownService(200))
    ));
    let init = Message::Init(InitMessage {
        version: 2,
        proofs: true,
        compressed: false,
    });
    let frame = init.encode();
    assert_eq!(frame[0], 1);
    assert_eq!(decode_frame(&frame), Ok(Frame::Native(init)));
    let error = decode_frame(&frame[..frame.len() - 1]).unwrap_err();
    assert!(error.disconnects());
    assert!(!DecodeError::UnknownService(200).disconnects());
}
