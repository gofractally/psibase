//! What ties an attested delta set to the chain's first block
//! (`doc/consensus/delta-set-attestation.md`, section 5, steps 1 to 3, and
//! section 10): the node that serves makes a [`DeltaSetProof`] from its
//! records and its block log ([`build`]); the node that joins checks it
//! with nothing but the id of the chain's first block ([`verify`]) and
//! then knows the id of a block and the delta set its header names.
//!
//! | Step | [`verify`] |
//! |---|---|
//! | 1. The headers that change the producers | The first is block 2 and has the id the operator gave. Each is pushed through the light validator a snapshot's headers go through (`ForkDb::push_light_header`, `snapshot::light_verify`): a change is accepted by the signatures of the producers before it |
//! | 2. The header with `deltaSet` and its proof | The headers from the revealing block to the proven one link by `previous`, each has the `consensusState` of the producers of step 1 with no change pending (so no change was left out, and none is under way), and the last is proven: under BFT by a `BlockConfirm` of it with commits of two thirds, under CFT by its producer's signature with `commitNum` at or after the revealing block |
//! | 3. The set's block | Not here: `delta_sync::Join` takes only the set of that checkpoint and that id (`JoinOptions::attested`) |

use crate::node::hex;
use psibase::{
    Block, BlockInfo, BlockNum, BlockSignatureInfo, Checksum256, DbId, DeltaRevealRecord, DeltaSetProof,
    DeltaSetRef, ProducerChangeRecord, SignedBlock,
};
use psinode_native::db::{Database, SharedDatabase};
use psinode_native::fork_db::{read_light_header, ConsensusAlgorithm, ForkDb, MAX_FINALITY_DISTANCE};
use psinode_net::BlockConfirm;

/// The newest revealing block this node holds a proof of, with the
/// headers of every change of the producers before it. `None`: the node
/// has no such record (nothing is attested yet, or it has no proof).
/// An error: it has one and cannot give the headers before it (it joined
/// after a change of the producers and has not that part of the block
/// log).
pub fn build(shared: &SharedDatabase) -> Result<Option<DeltaSetProof>, String> {
    let database = Database::new(shared.clone(), shared.get_head());
    let _reading = database.start_read().map_err(|e| e.to_string())?;
    // The newest record that has its proof.
    let mut found = database.kv_max_raw(DbId::DeltaReveal, &[]).map_err(|e| e.to_string())?;
    let mut reveal = None;
    let mut looked = 0;
    while let Some(row) = found {
        let record: DeltaRevealRecord = psio::from_pssz(&row.value).map_err(|e| format!("DeltaRevealRecord: {e}"))?;
        if record.proofKind != DeltaRevealRecord::NONE {
            reveal = Some(record);
            break;
        }
        looked += 1;
        if looked > 4 * MAX_FINALITY_DISTANCE {
            break;
        }
        found = database.kv_less_than_raw(DbId::DeltaReveal, &row.key, 0).map_err(|e| e.to_string())?;
    }
    let Some(reveal) = reveal else {
        return Ok(None);
    };
    // The changes of the producers that ended before it.
    let mut changes = Vec::new();
    let mut last: BlockNum = 0;
    let mut from = Vec::new();
    while let Some(row) = database.kv_greater_equal_raw(DbId::ProducerChange, &from, 0).map_err(|e| e.to_string())? {
        from = row.key.clone();
        from.push(0);
        let record: ProducerChangeRecord =
            psio::from_pssz(&row.value).map_err(|e| format!("ProducerChangeRecord: {e}"))?;
        if record.end >= reveal.reveal {
            break;
        }
        for num in [record.start, record.commit, record.end] {
            if num <= last {
                continue;
            }
            last = num;
            let Some(stored) = database.kv_get_raw(DbId::BlockLog, &psio::to_key(&num)).map_err(|e| e.to_string())? else {
                return Err(format!(
                    "block {num}, of the change of the producers that began at block {}, is not in this node's block log",
                    record.start
                ));
            };
            let header = psibase::stored_header(&stored).map_err(|e| format!("block {num}: {e}"))?;
            let mut block = SignedBlock { block: Block::header_only(header), signature: Vec::new(), auxConsensusData: None };
            if num == record.end {
                match record.proofKind {
                    ProducerChangeRecord::BLOCK_CONFIRM => block.auxConsensusData = Some(record.proof.clone()),
                    _ => block.signature = record.proof.clone(),
                }
            }
            changes.push(psio::to_pssz(&block));
        }
    }
    if last == 0 {
        return Err("this node has no record of the chain's first producers (it joined after them)".to_string());
    }
    Ok(Some(DeltaSetProof { changes, reveal }))
}

/// What [`verify`] found: the revealing block and the set its header
/// names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attested {
    pub reveal: BlockNum,
    pub reveal_id: Checksum256,
    pub set: DeltaSetRef,
    /// The block the proof is of (the revealing block or a later one).
    pub proven: BlockNum,
    /// How many changes of the producers lead to it.
    pub changes: usize,
}

/// Checks `proof` from the chain's first block, whose id is `genesis`.
/// `chain`: a fork database on a database with no state (the headers are
/// given to its light validator, which writes them nowhere a node reads
/// its state from).
pub fn verify(chain: &ForkDb, genesis: &Checksum256, proof: &DeltaSetProof) -> Result<Attested, String> {
    let text = |e: psinode_native::Error| e.to_string();
    let mut state = chain.light_validate().map_err(text)?;
    if state.prev_block_num != 1 {
        return Err("the database has a state: the headers are checked from the chain's first block".to_string());
    }
    // Step 1.
    let mut previous: BlockNum = 1;
    for (i, bytes) in proof.changes.iter().enumerate() {
        let block: SignedBlock = psio::from_pssz(bytes).map_err(|e| format!("header {i} of the proof: {e}"))?;
        let num = block.block.header.blockNum;
        if i == 0 {
            let id = psibase::block_id(&block.block.header);
            if num != 2 || id != *genesis {
                return Err(format!(
                    "the proof begins at block {num} {}, not at the chain's first block {}",
                    hex(&id),
                    hex(genesis)
                ));
            }
        }
        if num <= previous {
            return Err(format!("the headers of the proof are out of order at block {num}"));
        }
        previous = num;
        chain
            .push_light_header(&mut state, &block, &mut |c, s, i, b| crate::snapshot::light_verify(c, s, i, b))
            .map_err(|e| format!("the header of block {num}: {e}"))?;
    }
    if proof.changes.is_empty() {
        return Err("the proof has no header of the chain's first block".to_string());
    }
    state.maybe_advance();
    if state.next_producers.is_some() || state.state.next.is_some() {
        return Err("the headers of the proof end inside a change of the producers".to_string());
    }
    // Step 2.
    let record = &proof.reveal;
    if record.headers.is_empty() || record.headers.len() as u64 > MAX_FINALITY_DISTANCE as u64 + 1 {
        return Err("the proof has no headers from its revealing block, or too many".to_string());
    }
    let mut headers: Vec<BlockInfo> = Vec::new();
    for bytes in &record.headers {
        let info = read_light_header(bytes).map_err(text)?;
        match headers.last() {
            None => {
                if info.header.blockNum != record.reveal || record.reveal <= state.prev_block_num {
                    return Err(format!(
                        "the revealing block {} is not after the last change of the producers (block {})",
                        record.reveal, state.prev_block_num
                    ));
                }
                let named = DeltaSetRef { through: record.through, id: record.id };
                if info.header.deltaSet.as_ref() != Some(&named) {
                    return Err(format!("the header of block {} does not name the delta set the proof is for", record.reveal));
                }
            }
            Some(before) => {
                if info.header.blockNum != before.header.blockNum + 1 || info.header.previous != before.blockId {
                    return Err(format!("the header of block {} does not build on the one before it", info.header.blockNum));
                }
            }
        }
        if info.header.consensusState != state.state_hash {
            return Err(format!(
                "the header of block {} is not under the producers the proof's headers lead to: a change of the producers is missing or under way",
                info.header.blockNum
            ));
        }
        headers.push(info);
    }
    let first = &headers[0];
    let last = headers.last().expect("not empty");
    let revision = state
        .producers
        .auth_state
        .borrow()
        .as_ref()
        .map(|auth| auth.revision.clone())
        .ok_or_else(|| "Auth services not loaded".to_string())?;
    match (state.producers.algorithm, record.proofKind) {
        (ConsensusAlgorithm::Bft, DeltaRevealRecord::BLOCK_CONFIRM) => {
            let confirm: BlockConfirm = psio::from_pssz(&record.proof).map_err(|e| format!("BlockConfirm: {e}"))?;
            if confirm.blockNum != last.header.blockNum {
                return Err("the BlockConfirm of the proof is of another block".to_string());
            }
            crate::bft::verify_msig(chain, false, revision, &last.blockId, &confirm.commits, &state.producers)
                .map_err(|e| format!("the BlockConfirm of block {}: {e}", last.header.blockNum))?;
        }
        (ConsensusAlgorithm::Cft, DeltaRevealRecord::END_SIGNATURE) => {
            if last.header.commitNum < record.reveal {
                return Err(format!(
                    "block {} does not commit the revealing block {}",
                    last.header.blockNum, record.reveal
                ));
            }
            let Some(claim) = state.producers.get_claim(last.header.producer) else {
                return Err(format!("{} is not a producer at block {}", last.header.producer, last.header.blockNum));
            };
            chain
                .verify_revision(revision, &BlockSignatureInfo::new(&last.blockId).data, &claim, &record.proof)
                .map_err(|e| format!("the signature of block {}: {e}", last.header.blockNum))?;
        }
        _ => return Err("the proof is not of the kind the producers' consensus gives".to_string()),
    }
    Ok(Attested {
        reveal: record.reveal,
        reveal_id: first.blockId,
        set: DeltaSetRef { through: record.through, id: record.id },
        proven: last.header.blockNum,
        changes: state.records.changes.len(),
    })
}
