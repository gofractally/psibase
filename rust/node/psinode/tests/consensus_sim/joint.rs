//! `libraries/net/test/test_consensus.cpp`: changes of the producers and of
//! the consensus algorithm (joint consensus).

use crate::harness::*;
use psibase::{BlockHeader, BlockInfo, Checksum256, ConsensusData, DbId, ProducerChangeRecord};
use psinode_native::fork_db::confirm_block_num;
use psinode_native::fork_db::ProducerSet;
use std::collections::BTreeSet;

type Set = (bool, &'static [&'static str]);

const fn c(names: &'static [&'static str]) -> Set {
    (false, names)
}
const fn b(names: &'static [&'static str]) -> Set {
    (true, names)
}

fn consensus(set: Set) -> ConsensusData {
    if set.0 {
        bft(set.1)
    } else {
        cft(set.1)
    }
}

/// C++ `transitions`.
const TRANSITIONS: &[(Set, Set)] = &[
    (c(&["a"]), c(&["b"])),
    (c(&["a"]), c(&["a", "b", "c"])),
    (c(&["a"]), c(&["b", "c", "d"])),
    (c(&["a"]), b(&["b"])),
    (c(&["a"]), b(&["a"])),
    (c(&["a"]), b(&["a", "b", "c", "d"])),
    (c(&["a"]), b(&["b", "c", "d", "e"])),
    (c(&["a", "b", "c"]), c(&["a"])),
    (c(&["a", "b", "c"]), c(&["d"])),
    (c(&["a", "b", "c"]), c(&["a", "b", "d"])),
    (c(&["a", "b", "c"]), c(&["a", "d", "e"])),
    (c(&["a", "b", "c"]), c(&["d", "e", "f"])),
    (c(&["a", "b", "c"]), c(&["a", "b", "c", "d", "e"])),
    (c(&["a", "b", "c"]), c(&["a", "b", "d", "e", "f"])),
    (c(&["a", "b", "c"]), c(&["a", "d", "e", "f", "g"])),
    (c(&["a", "b", "c"]), c(&["d", "e", "f", "g", "h"])),
    (c(&["a", "b", "c"]), b(&["a"])),
    (c(&["a", "b", "c"]), b(&["d"])),
    (c(&["a", "b", "c"]), b(&["a", "b", "c", "d"])),
    (c(&["a", "b", "c"]), b(&["a", "b", "d", "e"])),
    (c(&["a", "b", "c"]), b(&["a", "d", "e", "f"])),
    (c(&["a", "b", "c"]), b(&["d", "e", "f", "g"])),
    (c(&["a", "b", "c", "d", "e"]), c(&["a", "b", "c"])),
    (c(&["a", "b", "c", "d", "e"]), c(&["a", "b", "f"])),
    (c(&["a", "b", "c", "d", "e"]), c(&["a", "f", "g"])),
    (c(&["a", "b", "c", "d", "e"]), c(&["f", "g", "h"])),
    (c(&["a", "b", "c", "d", "e"]), b(&["a", "b", "c", "d"])),
    (c(&["a", "b", "c", "d", "e"]), b(&["a", "b", "c", "f"])),
    (c(&["a", "b", "c", "d", "e"]), b(&["a", "b", "f", "g"])),
    (c(&["a", "b", "c", "d", "e"]), b(&["a", "f", "g", "h"])),
    (c(&["a", "b", "c", "d", "e"]), b(&["f", "g", "h", "i"])),
    (
        c(&["a", "b", "c", "d", "e", "f", "g"]),
        b(&["a", "b", "c", "d", "e", "f", "g"]),
    ),
    (b(&["a"]), c(&["a"])),
    (b(&["a"]), c(&["b"])),
    (b(&["a"]), c(&["a", "b", "c"])),
    (b(&["a"]), c(&["b", "c", "d"])),
    (b(&["a"]), b(&["b"])),
    (b(&["a"]), b(&["a", "b", "c", "d"])),
    (b(&["a"]), b(&["b", "c", "d", "e"])),
    (b(&["a", "b", "c", "d"]), c(&["a"])),
    (b(&["a", "b", "c", "d"]), c(&["b"])),
    (b(&["a", "b", "c", "d"]), c(&["a", "b", "c"])),
    (b(&["a", "b", "c", "d"]), c(&["a", "b", "e"])),
    (b(&["a", "b", "c", "d"]), c(&["a", "e", "f"])),
    (b(&["a", "b", "c", "d"]), c(&["e", "f", "g"])),
    (b(&["a", "b", "c", "d"]), c(&["a", "b", "c", "d", "e"])),
    (b(&["a", "b", "c", "d"]), c(&["a", "b", "c", "e", "f"])),
    (b(&["a", "b", "c", "d"]), c(&["a", "b", "e", "f", "g"])),
    (b(&["a", "b", "c", "d"]), c(&["a", "e", "f", "g", "h"])),
    (b(&["a", "b", "c", "d"]), c(&["e", "f", "g", "h", "i"])),
    (b(&["a", "b", "c", "d"]), b(&["a"])),
    (b(&["a", "b", "c", "d"]), b(&["e"])),
    (b(&["a", "b", "c", "d"]), b(&["a", "b", "c", "e"])),
    (b(&["a", "b", "c", "d"]), b(&["a", "b", "e", "f"])),
    (b(&["a", "b", "c", "d"]), b(&["a", "e", "f", "g"])),
    (b(&["a", "b", "c", "d"]), b(&["e", "f", "g", "h"])),
    (
        b(&["a", "b", "c", "d"]),
        b(&["a", "b", "c", "d", "e", "f", "g"]),
    ),
    (
        b(&["a", "b", "c", "d"]),
        b(&["a", "b", "c", "e", "f", "g", "h"]),
    ),
    (
        b(&["a", "b", "c", "d"]),
        b(&["a", "b", "e", "f", "g", "h", "i"]),
    ),
    (
        b(&["a", "b", "c", "d"]),
        b(&["a", "e", "f", "g", "h", "i", "j"]),
    ),
    (
        b(&["a", "b", "c", "d"]),
        b(&["e", "f", "g", "h", "i", "j", "k"]),
    ),
    (
        b(&["a", "b", "c", "d", "e", "f", "g"]),
        c(&["a", "b", "c", "d", "e", "f", "g"]),
    ),
    (
        b(&["a", "b", "c", "d", "e", "f", "g"]),
        b(&["a", "b", "c", "d"]),
    ),
    (
        b(&["a", "b", "c", "d", "e", "f", "g"]),
        b(&["a", "b", "c", "h"]),
    ),
    (
        b(&["a", "b", "c", "d", "e", "f", "g"]),
        b(&["a", "b", "h", "i"]),
    ),
    (
        b(&["a", "b", "c", "d", "e", "f", "g"]),
        b(&["a", "h", "i", "j"]),
    ),
    (
        b(&["a", "b", "c", "d", "e", "f", "g"]),
        b(&["h", "i", "j", "k"]),
    ),
];

/// The rows to run: all of them, or `SIM_ROW=<n>` alone.
fn rows() -> Vec<usize> {
    match std::env::var("SIM_ROW") {
        Ok(text) => vec![text.parse().expect("SIM_ROW is a row number")],
        Err(_) => (0..TRANSITIONS.len()).collect(),
    }
}

fn describe_row(index: usize) -> String {
    let (start, change) = TRANSITIONS[index];
    let text = |set: Set| format!("{}: {}", if set.0 { "BFT" } else { "CFT" }, set.1.join(" "));
    format!(
        "row {index} (SIM_ROW={index}): {} -> {}",
        text(start),
        text(change)
    )
}

/// The same producers and algorithm (C++ `removeServices(...) == ProducerSet(change)`).
fn same_set(set: &ProducerSet, data: &ConsensusData) -> bool {
    let expected = ProducerSet::new(data);
    set.algorithm == expected.algorithm && set.active_producers == expected.active_producers
}

fn id_of_header(header: &[u8]) -> Checksum256 {
    BlockInfo::new(psio::from_pssz::<BlockHeader>(header).expect("a header")).blockId
}

/// What the C++ cases check of the chain at their end.
fn assert_final(sim: &Sim, row: &str) {
    sim.assert_one_head();
    sim.assert_head_is_current(0, secs(0));
    let state = sim.node(0).chain.get_head_state();
    let head = &state.info.header;
    assert!(
        head.commitNum >= head.blockNum - 2,
        "{row}\n{}",
        sim.describe()
    );
    assert!(state.next_producers.is_none(), "{row}\n{}", sim.describe());
}

/// C++ "joint consensus", every row.
#[test]
fn joint_consensus() {
    for index in rows() {
        joint_consensus_row(index);
    }
}

fn joint_consensus_row(index: usize) {
    let row = describe_row(index);
    note(&row);
    let (start, change) = (
        consensus(TRANSITIONS[index].0),
        consensus(TRANSITIONS[index].1),
    );
    let mut sim = Sim::new(seed_or(31));
    sim.add_producers(&start);
    sim.connect_all();
    sim.boot(0, &start);
    sim.run_for(secs(15));

    sim.add_producers(&change);
    let producing = sim
        .producing()
        .unwrap_or_else(|| panic!("{row}: nobody is producing\n{}", sim.describe()));
    sim.set_producers(producing, &change);
    sim.connect_all();
    sim.run_for(secs(15));

    assert_final(&sim, &row);
    let state = sim.node(0).chain.get_head_state();
    assert!(
        same_set(&state.producers, &change),
        "{row}: the producers are {}\n{}",
        state.producers,
        sim.describe()
    );

    // The node's records for a light client (LIGHT-RECORDS.md): the first
    // block, and one record for each change of the producers, the first
    // block's and this one, with this chain's own headers and a proof of
    // the kind the outgoing set gives.
    let chain = &sim.node(0).chain;
    let first = chain
        .light_record(DbId::FirstBlock, 2)
        .unwrap()
        .expect("the record of the first block");
    assert_eq!(
        id_of_header(&first),
        chain.get_block_id(2).unwrap(),
        "{row}"
    );
    assert_eq!(
        chain.light_records(DbId::FirstBlock).unwrap().len(),
        1,
        "{row}"
    );
    assert_eq!(
        chain.light_record_errors, 0,
        "{row}: {:?}",
        chain.last_light_record_error
    );

    let changes = chain.light_records(DbId::ProducerChange).unwrap();
    assert_eq!(changes.len(), 2, "{row}");
    {
        let record: ProducerChangeRecord = psio::from_pssz(&changes[0].1).unwrap();
        assert_eq!(changes[0].0, 2, "{row}");
        assert_eq!(
            (record.start, record.commit, record.end),
            (2, 2, 2),
            "{row}"
        );
        assert_eq!(record.startHeader, first, "{row}");
        assert_eq!(record.commitHeader, first, "{row}");
        assert_eq!(record.endHeader, first, "{row}");
        assert_eq!(
            record.proofKind,
            ProducerChangeRecord::END_SIGNATURE,
            "{row}"
        );
    }
    {
        let record: ProducerChangeRecord = psio::from_pssz(&changes[1].1).unwrap();
        assert_eq!(changes[1].0, record.start, "{row}");
        assert!(record.start > 2, "{row}");
        assert!(
            record.start <= record.commit && record.commit <= record.end,
            "{row}"
        );
        assert_eq!(
            id_of_header(&record.startHeader),
            chain.get_block_id(record.start).unwrap(),
            "{row}"
        );
        assert_eq!(
            id_of_header(&record.commitHeader),
            chain.get_block_id(record.commit).unwrap(),
            "{row}"
        );
        assert_eq!(
            id_of_header(&record.endHeader),
            chain.get_block_id(record.end).unwrap(),
            "{row}"
        );
        let start_header: BlockHeader = psio::from_pssz(&record.startHeader).unwrap();
        let end_header: BlockHeader = psio::from_pssz(&record.endHeader).unwrap();
        assert!(start_header.newConsensus.is_some(), "{row}");
        assert!(start_header.authCode.is_none(), "{row}");
        assert!(end_header.commitNum >= record.start, "{row}");
        if is_bft(&start) {
            assert_eq!(
                record.proofKind,
                ProducerChangeRecord::BLOCK_CONFIRM,
                "{row}"
            );
            assert_eq!(
                confirm_block_num(&record.proof),
                Some(record.commit),
                "{row}"
            );
            // the same bytes are the row of blockConfirm
            assert_eq!(
                chain
                    .light_record(DbId::BlockConfirm, record.commit)
                    .unwrap(),
                Some(record.proof.clone()),
                "{row}"
            );
        } else {
            assert_eq!(
                record.proofKind,
                ProducerChangeRecord::END_SIGNATURE,
                "{row}"
            );
        }
        // The finality part: there if the new set is BFT (this node then
        // holds a confirm of a block at or after the end).
        if is_bft(&change) {
            assert!(record.finality.is_some(), "{row}: no finality part");
        }
        if let Some(finality) = &record.finality {
            assert!(finality.blockNum >= record.end, "{row}");
            assert_eq!(
                finality.headers.len() as u32,
                finality.blockNum - record.end,
                "{row}"
            );
            let mut previous = id_of_header(&record.endHeader);
            for header in &finality.headers {
                assert_eq!(
                    psio::from_pssz::<BlockHeader>(header).unwrap().previous,
                    previous,
                    "{row}"
                );
                previous = id_of_header(header);
            }
            assert_eq!(
                previous,
                chain.get_block_id(finality.blockNum).unwrap(),
                "{row}"
            );
            assert_eq!(
                confirm_block_num(&finality.confirm),
                Some(finality.blockNum),
                "{row}"
            );
            // The row of that block is kept. (Its bytes may be a later
            // confirm of the same block with more signatures.)
            let kept = chain
                .light_record(DbId::BlockConfirm, finality.blockNum)
                .unwrap()
                .expect("the confirm");
            assert_eq!(confirm_block_num(&kept), Some(finality.blockNum), "{row}");
        }
    }
    // a confirm is only of the block it is the row of
    for (num, confirm) in chain.light_records(DbId::BlockConfirm).unwrap() {
        assert_eq!(confirm_block_num(&confirm), Some(num), "{row}");
    }
}

/// C++ "joint consensus crash", every row: the nodes are partitioned at
/// random while the change is made.
#[test]
fn joint_consensus_crash() {
    for index in rows() {
        joint_consensus_crash_row(index);
    }
}

fn joint_consensus_crash_row(index: usize) {
    let row = describe_row(index);
    note(&row);
    let (start, change) = (
        consensus(TRANSITIONS[index].0),
        consensus(TRANSITIONS[index].1),
    );
    let mut sim = Sim::new(seed_or(32));
    sim.add_producers(&start);
    sim.connect_all();
    sim.boot(0, &start);
    sim.run_for(secs(15));

    let producing = sim
        .producing()
        .unwrap_or_else(|| panic!("{row}: nobody is producing\n{}", sim.describe()));
    sim.set_producers(producing, &change);
    sim.add_producers(&change);
    sim.partition_subset(0.5);
    for _ in 0..12 {
        sim.run_for(secs(10));
        sim.partition_subset(0.5);
    }

    sim.connect_all();
    sim.run_for(secs(30));

    assert_final(&sim, &row);
    // Whether the change actually happens depends on how the network is partitioned
    // TODO (C++): Once we have better transaction handling, the change should always
    // take effect.
    let state = sim.node(0).chain.get_head_state();
    assert!(
        same_set(&state.producers, &start) || same_set(&state.producers, &change),
        "{row}: the producers are {}\n{}",
        state.producers,
        sim.describe()
    );
}

/// C++ "fork at commit consensus change".
#[test]
fn fork_at_commit_consensus_change() {
    let mut node = SingleNode::new(&["a", "b", "c", "d"]);
    let boot = node.head_arg();
    let transition = make_block_trx(&boot, "d", 3, set_producers_trx(&cft(&["e", "f", "g"])));
    let block1 = make_block(&transition, "b", 5);
    let block2 = make_block_confirming(
        &transition,
        "c",
        6,
        make_block_confirm(&transition, &["b", "c", "d"], Some(&["e", "f"])),
    );
    let block3 = make_block_committing(&block2, "e", 7, &block2);
    node.send_block(&transition);
    node.send_block(&block1);
    for producer in ["b", "c", "d"] {
        node.send(make_prepare(&block1, producer));
    }
    node.send_block(&block2);
    node.send_block(&block3);
    assert_eq!(node.head_id(), block3.id(), "{}", node.sim.describe());
}

/// C++ "confirms are dropped after the retention, except those a change
/// rests on": a row of blockConfirm is dropped once its block's time is
/// more than the retention behind the newest irreversible block, except
/// the confirms a producer change record names. A pruning mistake would
/// delete proofs for good.
#[test]
fn confirms_are_dropped_after_the_retention_except_those_a_change_rests_on() {
    let start = bft(&["a", "b", "c", "d"]);
    let change = bft(&["a", "b", "c", "e"]);
    let mut sim = Sim::new(seed_or(33));
    sim.add_producers(&start);
    sim.connect_all();
    sim.boot(0, &start);
    let retention = secs(5);
    sim.nodes[0]
        .node_mut()
        .chain
        .set_confirm_retention(Some(retention));
    sim.nodes[1].node_mut().chain.set_confirm_retention(None);
    sim.run_for(secs(15));
    sim.add_producers(&change);
    let producing = sim.producing().unwrap();
    sim.set_producers(producing, &change);
    sim.connect_all();
    sim.run_for(secs(60));

    let pruned = &sim.node(0).chain;
    let whole = &sim.node(1).chain;
    // (in microseconds, as the retention is)
    let time_of = |chain: &psinode_native::fork_db::ForkDb, num: u32| {
        let time = chain
            .get_block_by_num(num)
            .unwrap()
            .expect("the block")
            .block
            .block
            .header
            .time;
        psinode_native::block_context::block_micros(time)
    };

    let changes = pruned.light_records(DbId::ProducerChange).unwrap();
    assert_eq!(changes.len(), 2);
    let record: ProducerChangeRecord = psio::from_pssz(&changes[1].1).unwrap();
    assert_eq!(record.proofKind, ProducerChangeRecord::BLOCK_CONFIRM);
    // What is never dropped: the confirm each record names as its proof
    // and the one of its finality part (the first block's record has one
    // too: the first confirm the node held).
    let mut kept = BTreeSet::new();
    for (_, bytes) in &changes {
        let r: ProducerChangeRecord = psio::from_pssz(bytes).unwrap();
        if r.proofKind == ProducerChangeRecord::BLOCK_CONFIRM {
            kept.insert(r.commit);
        }
        if let Some(finality) = &r.finality {
            kept.insert(finality.blockNum);
        }
    }
    assert!(kept.contains(&record.commit));

    let limit = time_of(pruned, pruned.commit_index()) - retention.as_micros() as i64;
    // the change is older than the retention, so sparing its confirm matters
    assert!(time_of(pruned, record.commit) < limit);
    for num in &kept {
        let row = pruned
            .light_record(DbId::BlockConfirm, *num)
            .unwrap()
            .unwrap_or_else(|| panic!("kept: {num}"));
        assert_eq!(confirm_block_num(&row), Some(*num));
    }
    let rows = pruned.light_records(DbId::BlockConfirm).unwrap();
    let mut recent = 0;
    for (num, _) in &rows {
        if kept.contains(num) {
            continue;
        }
        assert!(time_of(pruned, *num) >= limit, "row: {num}");
        recent += 1;
    }
    // something newer than the retention is there
    assert!(recent > 0);
    // A node that keeps everything has the old ones too
    let all = whole.light_records(DbId::BlockConfirm).unwrap();
    assert!(all.len() > rows.len());
    assert!(time_of(whole, all[0].0) < limit);
    assert_eq!(pruned.light_record_errors, 0);
}

/// The code of a verify service: a module that accepts whatever it is
/// asked, by answering `true` (the one byte 01: a claim's code accepts in
/// no other way), different for each `tag`. (The C++ case installs
/// VerifyK1.wasm and VerifyR1.wasm; what the code checks is not what is
/// tested.)
fn verify_code(tag: u8) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const 1)))
  (func (export "tag") (result i32) (i32.const {tag})))"#
    ))
    .unwrap()
}

/// The verify services change again while a change of them is pending:
/// the second change is announced when the first has ended
/// (header-v2.md, L5), by the first block after it.
#[test]
fn a_change_of_the_verify_services_while_one_is_pending_waits() {
    // true: the second verify service is installed in the block after the
    // first, while that change is pending. false (the control): after the
    // first change has ended.
    for replaced in [true, false] {
        let mut sim = Sim::new(seed_or(34));
        sim.add("a");
        sim.add("client");
        sim.connect_all();
        sim.boot(0, &cft(&["a"]));
        sim.run_for(secs(3));

        sim.set_verify(0, "verify-x", verify_code(1));
        let first = sim.nodes[0].head().header.blockNum + 1;
        sim.run_for(secs(if replaced { 1 } else { 4 }));
        sim.set_verify(0, "verify-y", verify_code(2));
        let second = sim.nodes[0].head().header.blockNum + 1;
        if replaced {
            assert_eq!(second, first + 1);
        }
        sim.run_for(secs(6));
        // each change has its own header; the second is not in the block
        // that installed its service where the first was pending then
        let announced: Vec<(u32, Vec<psibase::AccountNumber>)> =
            (2..=sim.nodes[0].head().header.blockNum)
                .filter(|num| *num >= first)
                .filter_map(|num| {
                    Some((
                        num,
                        header_of(&sim, 0, num)
                            .newConsensus?
                            .services
                            .iter()
                            .map(|service| service.codeNum)
                            .collect(),
                    ))
                })
                .collect();
        assert_eq!(announced.len(), 2, "replaced={replaced}: {announced:?}");
        assert_eq!(
            announced[0],
            (first, vec![account("verify-x")]),
            "replaced={replaced}"
        );
        // The service list is sorted by ID, independent of spelling.
        let mut both = [account("verify-x"), account("verify-y")];
        both.sort_unstable();
        assert_eq!(announced[1].1, both, "replaced={replaced}");
        if replaced {
            assert!(
                announced[1].0 > second,
                "replaced={replaced}: {announced:?}"
            );
        } else {
            assert_eq!(announced[1].0, second);
        }

        let state = sim.node(0).chain.get_head_state();
        // the producer went on from its own block
        assert!(
            state.block_num() >= second + 3,
            "replaced={replaced}\n{}",
            sim.describe()
        );
        // and the node that follows it has the same chain
        sim.assert_one_head();
        assert!(state.next_producers.is_none(), "replaced={replaced}");
        // both services are the chain's verify services
        let auth = state.producers.auth_state.borrow();
        let auth = auth.as_ref().expect("the auth state");
        let names: Vec<_> = auth
            .services
            .iter()
            .map(|service| service.codeNum)
            .collect();
        assert_eq!(names, both, "replaced={replaced}");
    }
}

// ---- producers that take claims under a verify service ----

/// The hash a claim names to be checked by the code of `verify-x`, and
/// by the code of `verify-y`.
fn x_code() -> psibase::Checksum256 {
    verify_hash(&verify_code(1))
}
fn y_code() -> psibase::Checksum256 {
    verify_hash(&verify_code(2))
}

/// A prover with a key for every claim of `verify-x`'s code.
struct KeysOfVerifyX;

impl psinode_prover::Prover for KeysOfVerifyX {
    fn prove(
        &self,
        _data: &[u8],
        claim: &psibase::Claim,
    ) -> Result<Vec<u8>, psinode_prover::Error> {
        Ok(if claim.verifier == x_code() {
            b"signed".to_vec()
        } else {
            Vec::new()
        })
    }
    fn remove(&self, _claim: &psibase::Claim) -> bool {
        false
    }
    fn get_keys(&self, _out: &mut Vec<psinode_prover::HeldKey>) {}
    fn get_claim_keys(&self, _out: &mut Vec<psibase::ClaimKey>) {}
}

fn keyed(names: &[&str], bft: bool) -> ConsensusData {
    let producers = names
        .iter()
        .map(|name| psibase::Producer {
            name: account(name),
            auth: psibase::Claim {
                verifier: x_code(),
                rawData: format!("the key of {name}").into_bytes().into(),
            },
            finality: None,
        })
        .collect();
    if bft {
        ConsensusData::BftConsensus(psibase::BftConsensus { producers })
    } else {
        ConsensusData::CftConsensus(psibase::CftConsensus { producers })
    }
}

fn has_service(set: &ProducerSet, service: &str) -> bool {
    set.consensus
        .services
        .iter()
        .any(|s| s.codeNum == account(service))
}

/// Installs the verify service `verify-x` and waits until it is one of
/// the consensus of the first `nodes` nodes, with no change pending.
fn install_verify_x(sim: &mut Sim, nodes: usize) {
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let leader = sim.producing().expect("a block is being built");
    sim.set_verify(leader, "verify-x", verify_code(1));
    let there = sim.run_until(secs(60), millis(100), |sim| {
        (0..nodes).all(|index| {
            let state = sim.node(index).chain.get_head_state();
            state.next_producers.is_none() && has_service(&state.producers, "verify-x")
        })
    });
    assert!(
        there,
        "the verify service did not become one of the consensus:\n{}",
        sim.describe()
    );
}

/// A chain takes a verify service, and when that change has ended moves
/// its producers to claims under it (two changes: header-v2.md,
/// L5). While the second is pending, the producers sign under their next
/// claims what names no block (view changes, confirmations, votes), and
/// the chain goes on.
fn a_change_to_claims_under_a_verify_service(
    before: ConsensusData,
    after: ConsensusData,
    names: &[&str],
    seed: u64,
) {
    let mut sim = Sim::new(seed_or(seed));
    // (every node of `names`, whether `before` has it as a producer or not)
    sim.add_all(names);
    sim.connect_all();
    sim.boot(0, &before);
    for index in 0..names.len() {
        sim.with_node(index, |node| {
            let prover = psinode_prover::CompoundProver::new();
            prover.add(std::sync::Arc::new(KeysOfVerifyX));
            node.set_prover(std::sync::Arc::new(prover));
        });
    }
    sim.run_for(secs(5));
    sim.assert_progress(secs(10), 2);
    install_verify_x(&mut sim, names.len());
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let leader = sim.producing().expect("a block is being built");
    sim.set_producers(leader, &after);
    let changed_at = sim.nodes[leader].head().header.blockNum + 1;
    let ended = sim.run_until(secs(120), millis(500), |sim| {
        (0..names.len()).all(|index| {
            let state = sim.node(index).chain.get_head_state();
            state.block_num() > changed_at + 3
                && state.next_producers.is_none()
                && state
                    .producers
                    .get_claim(account(names[0]))
                    .is_some_and(|claim| claim.verifier == x_code())
        })
    });
    assert!(
        ended,
        "the change begun at block {changed_at} did not end:\n{}",
        sim.describe()
    );
    sim.assert_progress(secs(20), 3);
    sim.assert_one_head();
}

#[test]
fn bft_producers_take_keys_under_a_verify_service() {
    let names = ["a", "b", "c", "d"];
    a_change_to_claims_under_a_verify_service(bft(&names), keyed(&names, true), &names, 501);
}

#[test]
fn cft_producers_take_keys_under_a_verify_service() {
    let names = ["a", "b", "c"];
    a_change_to_claims_under_a_verify_service(cft(&names), keyed(&names, false), &names, 502);
}

/// The same with producers that are in the next set alone: one producer,
/// then three with keys. The two new ones have no claim but their next
/// one, so every confirmation and vote of theirs is under it.
#[test]
fn cft_producers_of_the_next_set_alone_take_part_in_a_change_to_keys() {
    let names = ["a", "b", "c"];
    a_change_to_claims_under_a_verify_service(cft(&["a"]), keyed(&names, false), &names, 503);
}

// ---- the producers move to another checker ----

/// The code of a verify service that accepts a proof whose last byte is
/// `mark`, and no other. (The proof is the last of what a claim's code is
/// handed: `psibase::make_verify`.)
fn verify_code_marked(mark: u8) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (if (i32.eq (i32.const {mark}) (i32.load8_u (i32.sub
          (i32.add (local.get 3) (local.get 4)) (i32.const 1))))
      (then (call $setRetval (i32.const 0) (i32.const 1))))))"#
    ))
    .unwrap()
}

/// A prover with a key for every claim under each code of the list: its
/// signature ends in the mark that code accepts.
struct MarkedKeys(Vec<(Checksum256, u8)>);

impl psinode_prover::Prover for MarkedKeys {
    fn prove(
        &self,
        _data: &[u8],
        claim: &psibase::Claim,
    ) -> Result<Vec<u8>, psinode_prover::Error> {
        Ok(self
            .0
            .iter()
            .find(|(code, _)| *code == claim.verifier)
            .map(|(_, mark)| vec![b's', *mark])
            .unwrap_or_default())
    }
    fn remove(&self, _claim: &psibase::Claim) -> bool {
        false
    }
    fn get_keys(&self, _out: &mut Vec<psinode_prover::HeldKey>) {}
    fn get_claim_keys(&self, _out: &mut Vec<psibase::ClaimKey>) {}
}

/// What the block being built makes of `transact::setVerify(service,
/// code)`: the account is given the code and the flag of a verify
/// service.
fn try_set_verify(sim: &mut Sim, service: &str, code: Vec<u8>) -> Result<(), String> {
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let leader = sim.producing().expect("a block is being built");
    sim.try_push_transaction(
        leader,
        vec![psibase::Action {
            sender: account("transact"),
            service: account("transact"),
            method: psibase::MethodNumber::from("setVerify"),
            rawData: psio::to_pssz(&(account(service), code)),
        }],
    )
}

/// Waits until `service` is an entry of the consensus of the first
/// `nodes` nodes with the code `code`, and no change is pending.
fn listed_with(sim: &mut Sim, nodes: usize, service: &str, code: &[u8]) {
    let hash = verify_hash(code);
    let there = sim.run_until(secs(60), millis(100), |sim| {
        (0..nodes).all(|index| {
            let state = sim.node(index).chain.get_head_state();
            state.next_producers.is_none()
                && state
                    .producers
                    .consensus
                    .services
                    .iter()
                    .any(|entry| entry.codeNum == account(service) && entry.codeHash == hash)
        })
    });
    assert!(
        there,
        "{service} did not become an entry of the consensus with that code:\n{}",
        sim.describe()
    );
}

/// Asks for the producers `names` under claims that name `code`, and
/// waits until they are in office in each of their nodes.
fn moves_under(sim: &mut Sim, names: &[&str], code: Checksum256, bft: bool) {
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let leader = sim.producing().expect("a block is being built");
    let producers = names
        .iter()
        .map(|name| claim_under(code, name, "key"))
        .collect();
    let set = if bft {
        ConsensusData::BftConsensus(psibase::BftConsensus { producers })
    } else {
        ConsensusData::CftConsensus(psibase::CftConsensus { producers })
    };
    sim.set_producers(leader, &set);
    let changed_at = sim.nodes[leader].head().header.blockNum + 1;
    let ended = sim.run_until(secs(120), millis(500), |sim| {
        (0..names.len()).all(|index| {
            let state = sim.node(index).chain.get_head_state();
            state.block_num() > changed_at + 3
                && state.next_producers.is_none()
                && names.iter().all(|name| {
                    state
                        .producers
                        .get_claim(account(name))
                        .is_some_and(|claim| claim.verifier == code)
                })
        })
    });
    assert!(
        ended,
        "the change begun at block {changed_at} did not end:\n{}",
        sim.describe()
    );
}

/// Test 16 of 5.10 (doc/consensus/claims-build.md, 5.2). THE CODE THAT
/// CHECKS THE PRODUCERS' SIGNATURES IS REPLACED IN THREE STEPS, AND NEVER
/// UNDER A CLAIM. Each checker accepts a signature that ends in its own
/// mark and no other, and each node signs for a claim with the mark of
/// the code the claim names: a signature checked by other code than its
/// claim names is refused, of a block, of a confirmation and of a vote,
/// and the chain would stop.
///
/// The producers take claims under the first checker. While their claims
/// name it, other code for its account is refused, in the words of the
/// rule. Then: 1. a second account is flagged with the new code, and is an
/// entry of the consensus; 2. the producers are set again under claims
/// that name the new code, signing under both while that change is
/// pending; 3. once that is in office the first account's code changes,
/// and from then on it is the new account's code that stays.
fn the_producers_move_to_another_checker(names: &[&str], bft_set: bool, seed: u64) {
    use psinode_native::header_validation::SERVICE_OF_A_CLAIM;
    let (old, new, third) = (
        verify_code_marked(b'1'),
        verify_code_marked(b'2'),
        verify_code_marked(b'3'),
    );
    let (old_hash, new_hash) = (verify_hash(&old), verify_hash(&new));
    let mut sim = Sim::new(seed_or(seed));
    sim.add_all(names);
    sim.connect_all();
    sim.boot(0, &if bft_set { bft(names) } else { cft(names) });
    for index in 0..names.len() {
        sim.with_node(index, |node| {
            let prover = psinode_prover::CompoundProver::new();
            prover.add(std::sync::Arc::new(MarkedKeys(vec![
                (old_hash, b'1'),
                (new_hash, b'2'),
            ])));
            node.set_prover(std::sync::Arc::new(prover));
        });
    }
    sim.run_for(secs(5));
    sim.assert_progress(secs(10), 2);
    // The chain takes the first checker, and its producers take claims
    // under it
    assert_eq!(try_set_verify(&mut sim, "verify-x", old.clone()), Ok(()));
    listed_with(&mut sim, names.len(), "verify-x", &old);
    moves_under(&mut sim, names, old_hash, bft_set);
    sim.assert_progress(secs(20), 3);
    // Under the claims the code stays
    let refused = try_set_verify(&mut sim, "verify-x", third.clone())
        .expect_err("other code for the account whose code the producers' claims name");
    assert!(refused.contains(SERVICE_OF_A_CLAIM), "{refused}");
    // 1. another account is flagged with the new code
    assert_eq!(try_set_verify(&mut sim, "verify-y", new.clone()), Ok(()));
    listed_with(&mut sim, names.len(), "verify-y", &new);
    // 2. the producers are set again, under claims that name it
    moves_under(&mut sim, names, new_hash, bft_set);
    sim.assert_progress(secs(20), 3);
    // 3. the first account's code changes, and the new account's stays
    let refused = try_set_verify(&mut sim, "verify-y", third.clone())
        .expect_err("other code for the account whose code the new claims name");
    assert!(refused.contains(SERVICE_OF_A_CLAIM), "{refused}");
    assert_eq!(try_set_verify(&mut sim, "verify-x", third.clone()), Ok(()));
    listed_with(&mut sim, names.len(), "verify-x", &third);
    sim.assert_progress(secs(20), 3);
    sim.assert_one_head();
}

#[test]
fn cft_producers_move_to_another_checker_in_three_steps() {
    the_producers_move_to_another_checker(&["a", "b", "c"], false, 511);
}

#[test]
fn bft_producers_move_to_another_checker_in_three_steps() {
    the_producers_move_to_another_checker(&["a", "b", "c", "d"], true, 512);
}

/// One block is asked for a verify service and for producers with claims
/// under it: the service is taken, the change of the producers is not
/// (the transaction fails), and is taken when asked for again after the
/// change of the services has ended.
#[test]
fn producers_are_not_moved_to_claims_under_a_verify_service_in_the_block_that_installs_it() {
    let names = ["a", "b", "c"];
    let mut sim = Sim::new(seed_or(505));
    sim.add_all(&names);
    sim.connect_all();
    sim.boot(0, &cft(&names));
    for index in 0..names.len() {
        sim.with_node(index, |node| {
            let prover = psinode_prover::CompoundProver::new();
            prover.add(std::sync::Arc::new(KeysOfVerifyX));
            node.set_prover(std::sync::Arc::new(prover));
        });
    }
    sim.run_for(secs(5));
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let leader = sim.producing().expect("a block is being built");
    sim.set_verify(leader, "verify-x", verify_code(1));
    let refused = sim
        .try_set_producers(leader, &keyed(&names, false))
        .expect_err("the two in one block");
    assert!(
        refused.contains(psinode_native::header_validation::CLAIM_WITHOUT_SERVICE),
        "{refused}"
    );
    let changed_at = sim.nodes[leader].head().header.blockNum + 1;
    let ended = sim.run_until(secs(60), millis(100), |sim| {
        (0..names.len()).all(|index| {
            let state = sim.node(index).chain.get_head_state();
            state.block_num() > changed_at
                && state.next_producers.is_none()
                && has_service(&state.producers, "verify-x")
        })
    });
    assert!(ended, "{}", sim.describe());
    let state = sim.node(0).chain.get_head_state();
    assert_eq!(
        state.producers.get_claim(account("a")),
        Some(psibase::Claim::default())
    );
    let header = header_of(&sim, 0, changed_at);
    let announced = header
        .newConsensus
        .expect("the block announces the service");
    assert_eq!(announced.data, cft(&names));
    // asked for again, it is taken
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let leader = sim.producing().expect("a block is being built");
    sim.set_producers(leader, &keyed(&names, false));
    let ended = sim.run_until(secs(60), millis(100), |sim| {
        (0..names.len()).all(|index| {
            let state = sim.node(index).chain.get_head_state();
            state.next_producers.is_none()
                && state
                    .producers
                    .get_claim(account("a"))
                    .is_some_and(|claim| claim.verifier == x_code())
        })
    });
    assert!(ended, "{}", sim.describe());
    sim.assert_progress(secs(20), 3);
    sim.assert_one_head();
}

fn header_of(sim: &Sim, index: usize, num: u32) -> BlockHeader {
    let block = sim
        .node(index)
        .chain
        .get_block_by_num(num)
        .expect("the block log")
        .expect("the block");
    block.block.block.header.clone()
}

/// One block is asked for new producers and then for a verify service:
/// it announces the producers alone. The service is announced by the
/// first block after that change has ended, and that block takes no
/// change of the producers.
#[test]
fn a_verify_service_installed_in_the_block_that_changes_the_producers_waits() {
    let names = ["a", "b", "c"];
    let mut sim = Sim::new(seed_or(506));
    sim.add_all(&names);
    sim.connect_all();
    sim.boot(0, &cft(&names));
    sim.run_for(secs(5));
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let leader = sim.producing().expect("a block is being built");
    sim.set_producers(leader, &cft(&["a", "b"]));
    sim.set_verify(leader, "verify-x", verify_code(1));
    let changed_at = sim.nodes[leader].head().header.blockNum + 1;
    // the block that announces the service is being built: it takes no
    // change of the producers
    let due = sim.run_until(secs(60), millis(20), |sim| {
        sim.producing().is_some_and(|index| {
            sim.node(index)
                .chain
                .get_block_context()
                .is_some_and(|bc| bc.services_change_due.get())
        })
    });
    assert!(due, "{}", sim.describe());
    let leader = sim.producing().expect("a block is being built");
    let announced_at = sim.nodes[leader].head().header.blockNum + 1;
    let refused = sim
        .try_set_producers(leader, &cft(&names))
        .expect_err("the block announces the services");
    assert!(
        refused.contains(psinode_native::header_validation::CHANGES_BOTH),
        "{refused}"
    );
    let ended = sim.run_until(secs(60), millis(100), |sim| {
        (0..names.len()).all(|index| {
            let state = sim.node(index).chain.get_head_state();
            state.block_num() > announced_at
                && state.next_producers.is_none()
                && has_service(&state.producers, "verify-x")
        })
    });
    assert!(ended, "{}", sim.describe());
    let first = header_of(&sim, 0, changed_at)
        .newConsensus
        .expect("the block announces the producers");
    assert_eq!(first.data, cft(&["a", "b"]));
    assert!(first.services.is_empty());
    assert!(announced_at > changed_at);
    let second = header_of(&sim, 0, announced_at)
        .newConsensus
        .expect("the block announces the service");
    assert_eq!(second.data, cft(&["a", "b"]));
    assert_eq!(second.services.len(), 1);
    for num in changed_at + 1..announced_at {
        assert!(
            header_of(&sim, 0, num).newConsensus.is_none(),
            "block {num}"
        );
    }
    sim.assert_progress(secs(20), 3);
    sim.assert_one_head();
}

fn with_keys_of_verify_x(sim: &mut Sim, nodes: usize) {
    for index in 0..nodes {
        sim.with_node(index, |node| {
            let prover = psinode_prover::CompoundProver::new();
            prover.add(std::sync::Arc::new(KeysOfVerifyX));
            node.set_prover(std::sync::Arc::new(prover));
        });
    }
}

fn claim_under(code: psibase::Checksum256, name: &str, key: &str) -> psibase::Producer {
    psibase::Producer {
        name: account(name),
        auth: psibase::Claim {
            verifier: code,
            rawData: format!("the {key} of {name}").into_bytes().into(),
        },
        finality: None,
    }
}

/// Three CFT producers a, b, c with keys for verify-x; verify-y is made
/// a verify service, and then the producers are asked to change to a
/// set in which b and c have claims under verify-y, which no node holds
/// a key for. The sim, and the block that announces the change.
fn a_change_to_claims_whose_keys_no_node_holds(seed: u64) -> (Sim, u32) {
    let names = ["a", "b", "c"];
    let mut sim = Sim::new(seed_or(seed));
    sim.add_all(&names);
    sim.connect_all();
    sim.boot(0, &cft(&names));
    with_keys_of_verify_x(&mut sim, names.len());
    sim.run_for(secs(5));
    // (verify-y is a verify service; the nodes have keys for verify-x)
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let leader = sim.producing().expect("a block is being built");
    sim.set_verify(leader, "verify-y", verify_code(2));
    let there = sim.run_until(secs(60), millis(100), |sim| {
        (0..names.len()).all(|index| {
            let state = sim.node(index).chain.get_head_state();
            state.next_producers.is_none() && has_service(&state.producers, "verify-y")
        })
    });
    assert!(there, "{}", sim.describe());
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let leader = sim.producing().expect("a block is being built");
    let next = ConsensusData::CftConsensus(psibase::CftConsensus {
        producers: vec![
            psibase::Producer {
                name: account("a"),
                auth: psibase::Claim::default(),
                finality: None,
            },
            claim_under(y_code(), "b", "key"),
            claim_under(y_code(), "c", "key"),
        ],
    });
    sim.set_producers(leader, &next);
    let changed_at = sim.nodes[leader].head().header.blockNum + 1;
    (sim, changed_at)
}

/// CFT counts what a producer confirms for a set when it is signed under
/// the claim that set has for the producer. Two of three producers are
/// given claims that no node holds a key for: what they sign under the
/// claims they have does not count for the next set, and the change does
/// not end.
#[test]
fn a_cft_change_to_claims_whose_keys_no_node_holds_does_not_end() {
    let names = ["a", "b", "c"];
    let (mut sim, changed_at) = a_change_to_claims_whose_keys_no_node_holds(507);
    sim.run_for(secs(40));
    let rows: Vec<String> = (0..names.len())
        .map(|index| {
            let state = sim.node(index).chain.get_head_state();
            format!(
                "{}: head {}, irreversible {}, the change is {}",
                names[index],
                state.block_num(),
                sim.nodes[index].commit_index(),
                if state.next_producers.is_some() {
                    "pending"
                } else {
                    "ended"
                }
            )
        })
        .collect();
    eprintln!(
        "the change was announced by block {changed_at}; 40 s later: {}",
        rows.join("; ")
    );
    for index in 0..names.len() {
        let state = sim.node(index).chain.get_head_state();
        assert!(
            state.next_producers.is_some(),
            "the change ended:\n{}",
            rows.join("\n")
        );
        assert!(
            sim.nodes[index].commit_index() < changed_at,
            "{}",
            rows.join("\n")
        );
    }
}

/// The same for votes. When the leader has given up (it stops building
/// blocks: the change does not end), the producers hold elections, and
/// nobody is elected: a vote counts for the next set when it is signed
/// under the claim that set has for the voter, and no node can sign under
/// the claims b and c have there.
#[test]
fn nobody_is_elected_under_claims_whose_keys_no_node_holds() {
    let names = ["a", "b", "c"];
    let (mut sim, changed_at) = a_change_to_claims_whose_keys_no_node_holds(509);
    sim.run_for(secs(40));
    eprintln!("after 40 s:\n{}", sim.describe());
    let terms = |sim: &Sim| -> Vec<u32> {
        (0..names.len())
            .map(|index| sim.node(index).current_term)
            .collect()
    };
    let before = terms(&sim);
    let heads: Vec<u32> = (0..names.len())
        .map(|index| sim.nodes[index].head().header.blockNum)
        .collect();
    let mut leaders = 0;
    for _ in 0..240 {
        sim.run_for(millis(500));
        leaders += (0..names.len())
            .filter(|&index| sim.is_leader(index))
            .count();
    }
    let after = terms(&sim);
    eprintln!(
        "after 120 s more: terms {before:?} -> {after:?}, a leader was seen {leaders} times\n{}",
        sim.describe()
    );
    let elections = after.iter().max().unwrap() - before.iter().max().unwrap();
    assert!(
        elections >= 3,
        "{elections} elections: terms {before:?} -> {after:?}"
    );
    assert_eq!(leaders, 0, "a producer was elected");
    for index in 0..names.len() {
        assert_eq!(
            sim.nodes[index].head().header.blockNum,
            heads[index],
            "a block was made"
        );
        assert!(sim
            .node(index)
            .chain
            .get_head_state()
            .next_producers
            .is_some());
        assert!(sim.nodes[index].commit_index() < changed_at);
    }
}

/// The control: the producers go from one key to another and every node
/// holds its new key. Each signs under both claims while the change is
/// pending, and the change ends.
#[test]
fn cft_producers_that_hold_their_new_keys_change_keys() {
    let names = ["a", "b", "c"];
    let mut sim = Sim::new(seed_or(508));
    sim.add_all(&names);
    sim.connect_all();
    sim.boot(0, &cft(&names));
    with_keys_of_verify_x(&mut sim, names.len());
    sim.run_for(secs(5));
    install_verify_x(&mut sim, names.len());
    for key in ["first key", "second key"] {
        sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
        let leader = sim.producing().expect("a block is being built");
        let next = ConsensusData::CftConsensus(psibase::CftConsensus {
            producers: names
                .iter()
                .map(|name| claim_under(x_code(), name, key))
                .collect(),
        });
        sim.set_producers(leader, &next);
        let expected = claim_under(x_code(), "a", key).auth;
        let ended = sim.run_until(secs(120), millis(500), |sim| {
            (0..names.len()).all(|index| {
                let state = sim.node(index).chain.get_head_state();
                state.next_producers.is_none()
                    && state.producers.get_claim(account("a")).as_ref() == Some(&expected)
            })
        });
        assert!(
            ended,
            "the change to the {key} did not end:\n{}",
            sim.describe()
        );
        sim.assert_progress(secs(20), 3);
    }
    sim.assert_one_head();
}

/// A line a - r - b that a and b come to after they were connected to
/// each other: the relay r was there all the time, or was away and comes
/// back when the link between a and b is gone; and the producers took
/// new claims meanwhile, or did not. In each case a and b get routes to
/// each other through r and the chain goes on. (A relay that was away
/// during a change of claims does not carry what is signed under the new
/// claims until it has the blocks of the change; it gets them from a and
/// b themselves.)
#[test]
fn a_line_through_a_relay_goes_on() {
    for (away, change) in [(false, false), (false, true), (true, false), (true, true)] {
        let what = format!(
            "the relay was {}, {}",
            if away { "away" } else { "there" },
            if change {
                "a change of claims"
            } else {
                "no change"
            }
        );
        let names = ["a", "b"];
        let mut sim = Sim::new(seed_or(504));
        sim.add_all(&["a", "b", "r"]);
        sim.connect_all();
        sim.boot(0, &cft(&names));
        for index in 0..2 {
            sim.with_node(index, |node| {
                let prover = psinode_prover::CompoundProver::new();
                prover.add(std::sync::Arc::new(KeysOfVerifyX));
                node.set_prover(std::sync::Arc::new(prover));
            });
        }
        sim.run_for(secs(5));
        sim.assert_progress(secs(10), 2);
        if away {
            sim.crash(2);
        }
        if change {
            install_verify_x(&mut sim, 2);
            sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
            let leader = sim.producing().expect("a block is being built");
            sim.set_producers(leader, &keyed(&names, false));
            let ended = sim.run_until(secs(60), millis(500), |sim| {
                (0..2).all(|index| {
                    let state = sim.node(index).chain.get_head_state();
                    state.next_producers.is_none()
                        && state
                            .producers
                            .get_claim(account("a"))
                            .is_some_and(|claim| claim.verifier == x_code())
                })
            });
            assert!(ended, "{what}: the change did not end:\n{}", sim.describe());
        }
        sim.assert_progress(secs(10), 2);
        sim.disconnect(0, 1);
        if away {
            // (a and b have no peer at all for a while)
            sim.run_for(secs(3));
            sim.restart(2, Record::Kept);
            sim.connect(0, 2);
            sim.connect(1, 2);
        }
        let behind = sim.node(2).chain.get_head_state().block_num();
        let (from, started) = (sim.max_commit(), sim.now());
        let went_on = sim.run_until(secs(60), millis(100), |sim| {
            sim.nodes[0].commit_index() >= from + 3 && sim.nodes[1].commit_index() >= from + 3
        });
        eprintln!(
            "{what}: the relay was at block {behind}, the others had block {from} irreversible; three more were irreversible {:?} later; the relay dropped {} signed messages and carried {} envelopes on",
            sim.now() - started,
            sim.node(2).stats.signed_dropped,
            sim.node(2).stats.envelopes_forwarded
        );
        assert!(
            went_on,
            "{what}: the chain did not go on through the relay:\n{}",
            sim.describe()
        );
        assert!(
            sim.node(0).is_reachable(account("b")) && sim.node(1).is_reachable(account("a")),
            "{what}"
        );
        sim.assert_one_head();
    }
}

// ---- a node that follows a BFT chain is made one of its producers ----
// (https://github.com/gofractally/psibase/issues/2679)

/// A BFT chain of `start` and one more node, the one name of `change` that
/// `start` has not, which follows the chain and is no producer. Its peers
/// are the nodes `peers` names, or every node if that is empty. The view is
/// moved on until `leads` leads it, and then the producers are set to
/// `change`. Returns the lines "invalid view change" that were logged from
/// the change on, and the words that say what the run was.
fn a_follower_joins_a_bft_set(
    seed: u64,
    start: &[&str],
    change: &[&str],
    leads: &str,
    peers: &[&str],
) -> (Vec<String>, String) {
    let joiner = change
        .iter()
        .find(|name| !start.contains(name))
        .expect("a name that joins");
    let mut sim = Sim::new(seed_or(seed));
    sim.add_producers(&bft(start));
    let joining = sim.add(joiner);
    let count = sim.nodes.len();
    let connect = |sim: &mut Sim| {
        sim.connect_all();
        if peers.is_empty() {
            return;
        }
        for index in (0..count).filter(|&index| index != joining) {
            if !peers.contains(&sim.nodes[index].name.to_string().as_str()) {
                sim.disconnect(index, joining);
            }
        }
    };
    connect(&mut sim);
    sim.boot(0, &bft(start));
    sim.run_for(secs(15));
    let leader_now =
        |sim: &Sim| -> Option<usize> { (0..count).find(|&index| sim.is_leader(index)) };
    for round in 0.. {
        let leader = leader_now(&sim).unwrap_or_else(|| panic!("nobody leads\n{}", sim.describe()));
        if sim.nodes[leader].name == account(leads) {
            break;
        }
        assert!(round < 8, "{leads} never led\n{}", sim.describe());
        // The leader is cut off until the others are in the next view.
        let term = sim.node(leader).current_term;
        sim.partition_by(|index| (index != leader).then_some(0));
        let moved = sim.run_until(secs(120), millis(100), |sim| {
            (0..count)
                .filter(|&index| index != leader)
                .all(|index| sim.node(index).current_term > term)
        });
        assert!(moved, "the view did not move on\n{}", sim.describe());
        connect(&mut sim);
        sim.run_for(secs(15));
    }
    sim.assert_one_head();
    let term = sim.node(0).current_term;
    let what = format!(
        "BFT {} -> BFT {}: {joiner} joins in term {term}, which {leads} leads; its peers: {}",
        start.join(" "),
        change.join(" "),
        if peers.is_empty() {
            "every node".to_string()
        } else {
            peers.join(" ")
        }
    );
    note(&what);
    let before = warned().len();
    sim.run_until(secs(10), millis(50), |sim| sim.producing().is_some());
    let producing = sim
        .producing()
        .unwrap_or_else(|| panic!("{what}: nobody is producing\n{}", sim.describe()));
    sim.set_producers(producing, &bft(change));
    sim.run_for(secs(15));
    assert_final(&sim, &what);
    let state = sim.node(0).chain.get_head_state();
    assert!(
        same_set(&state.producers, &bft(change)),
        "{what}: the producers are {}\n{}",
        state.producers,
        sim.describe()
    );
    let lines = warned()[before..]
        .iter()
        .filter(|line| line.contains("invalid view change"))
        .cloned()
        .collect();
    (lines, what)
}

fn assert_none(lines: &[String], what: &str) {
    assert!(
        lines.is_empty(),
        "{what}: {} lines, the first (the node that logged it is in brackets):\n{}",
        lines.len(),
        lines[..lines.len().min(8)].join("\n")
    );
}

/// The sets of the run in the issue, in the order of their account
/// numbers: the old set's last producer leads and leaves, and the one that
/// joins is second in the new set. (There the names are ra rb ca cb and
/// ra rc rb ca, and they have that order only with long names; these
/// have it without.)
const ISSUE_2679: (&[&str], &[&str], &str) = (&["a", "c", "d", "e"], &["a", "b", "c", "d"], "e");

/// The producer that joins announces its view at once, and the block it
/// names is the last one it knows to be irreversible (a later block's
/// data said so), with the prepares it happens to hold. A node that is
/// no producer is sent no votes but those a peer holds when it passes
/// the block on. Here its only peer is the leader, so it holds the
/// leader's prepare and no other. A node checks the prepares of every
/// view change of the term for as long as the term is not ready for the
/// new set, and the node that joins keeps its own: when the first view
/// change of another producer comes in it says "invalid view change ...
/// Not enough confirmations: 1/3" about itself. No producer did anything
/// wrong, and nothing above info is to be logged.
#[test]
fn no_node_refuses_the_view_change_of_a_producer_that_joins_a_bft_set() {
    let (start, change, leads) = ISSUE_2679;
    let (lines, what) = a_follower_joins_a_bft_set(2679, start, change, leads, &["e"]);
    assert_none(&lines, &what);
}

/// Every node is its peer: each producer that passes the block on gives
/// its votes with it, and the view change of the one that joins carries a
/// quorum. (This is why the order of the names alone does not show the
/// fault: what it takes is a node that is sent the block by fewer
/// producers than a quorum.)
#[test]
fn no_node_refuses_the_view_change_of_a_producer_all_nodes_are_peers_of() {
    let (start, change, leads) = ISSUE_2679;
    let (lines, what) = a_follower_joins_a_bft_set(2679, start, change, leads, &[]);
    assert_none(&lines, &what);
}
