//! The merkle service's queries (gofractally/psibase#2447, `../DESIGN.md`;
//! the design book's events page, "The index of proof inputs").
//!
//! A merkle event is public by declaration: its sender chose to emit it
//! (privacy page). Its proof is given to anyone, with no session: its
//! readers are other chains and relayers, which cannot sign in.

use merkle::tables::{BlockTable, ByKeyTable, EventRow, EventTable, HashTable};
use merkle_core::{leaf_hash, Leaf, Receipt};
use psibase::{AccountNumber, Checksum256, DbId, KvHandle, KvMode, StatusRow, Table};

/// THE HEADER OF A BLOCK, as its packed bytes lie in the block log: read
/// with the `db` service's `blockHeader`, which gives any service a
/// block's header and nothing else of it.
fn header_bytes_of(block: u32) -> Option<Vec<u8>> {
    use psibase::ServiceWrapper;
    Some(
        psibase::services::db::Wrapper::call()
            .blockHeader(block)?
            .header
            .into(),
    )
}

/// The same, decoded: to read a member. Never packed again.
fn header_of(block: u32) -> Option<psibase::BlockHeader> {
    psio::from_pssz::<psibase::BlockHeader>(&header_bytes_of(block)?).ok()
}

/// The most events one answer names.
pub const MAX_LIST: usize = 100;

/// One event kept under a key: its full name (PB-E19).
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct EventName {
    pub block: u32,
    pub event: u32,
}

/// A block's merkle events: how many, and their root.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct BlockEvents {
    pub number: u32,
    pub count: u32,
    /// Hex: the `eventMerkleRoot` of the block's header.
    pub root: String,
    /// Of each event, in order: who emitted it and its leaf's hash.
    pub leaves: Vec<LeafSeen>,
}

/// A leaf of a block's tree: what a path is made from.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct LeafSeen {
    pub emitter: AccountNumber,
    /// Hex.
    pub hash: String,
}

fn events() -> EventTable {
    EventTable::with_service(merkle::SERVICE)
}

fn count_in(block: u32) -> u32 {
    BlockTable::with_service(merkle::SERVICE)
        .get_index_pk()
        .get(&block)
        .map_or(0, |row| row.count)
}

/// The emitters and leaf hashes of a block's merkle events, in order.
fn block_leaves(block: u32, count: u32) -> Option<Vec<(AccountNumber, Checksum256)>> {
    let table = HashTable::with_service(merkle::SERVICE);
    let index = table.get_index_pk();
    (0..count)
        .map(|event| {
            index
                .get(&(block, event))
                .map(|row| (row.emitter, row.hash))
        })
        .collect()
}

fn block_hashes(block: u32, count: u32) -> Option<Vec<Checksum256>> {
    Some(
        block_leaves(block, count)?
            .into_iter()
            .map(|(_, hash)| hash)
            .collect(),
    )
}

fn as_leaf(row: &EventRow) -> Leaf {
    Leaf {
        emitter: row.emitter,
        key: row.key.clone(),
        value: row.value.clone(),
    }
}

pub fn block_events(number: u32) -> BlockEvents {
    let count = count_in(number);
    let leaves = block_leaves(number, count).unwrap_or_default();
    let hashes: Vec<Checksum256> = leaves.iter().map(|(_, hash)| *hash).collect();
    let root = merkle_core::partition_root(count as u64, merkle_core::root(&hashes));
    BlockEvents {
        number,
        count,
        root: merkle_core::hex(&root),
        leaves: leaves
            .into_iter()
            .map(|(emitter, hash)| LeafSeen {
                emitter,
                hash: merkle_core::hex(&hash),
            })
            .collect(),
    }
}

/// One merkle event of a block, in full.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct EventSeen {
    pub event: u32,
    pub emitter: AccountNumber,
    /// Hex.
    pub key: String,
    /// Hex.
    pub value: String,
    /// Hex: the leaf's hash.
    pub hash: String,
    /// When its proof expires: seconds since 1970.
    pub expires: i64,
}

pub fn block_events_full(block: u32) -> Vec<EventSeen> {
    let table = events();
    let index = table.get_index_pk();
    (0..count_in(block))
        .filter_map(|event| index.get(&(block, event)))
        .map(|row| EventSeen {
            event: row.event,
            emitter: row.emitter,
            key: merkle_core::hex(&row.key),
            value: merkle_core::hex(&row.value),
            hash: merkle_core::hex(&leaf_hash(&as_leaf(&row))),
            expires: row.expires,
        })
        .collect()
}

/// The events kept under (emitter, key), oldest first; the last 100.
pub fn events_under(emitter: AccountNumber, key: &[u8]) -> Vec<EventName> {
    let mut names: Vec<EventName> = ByKeyTable::with_service(merkle::SERVICE)
        .get_index_pk()
        .range((emitter, key.to_vec(), 0, 0)..=(emitter, key.to_vec(), u32::MAX, u32::MAX))
        .rev()
        .take(MAX_LIST)
        .map(|row| EventName {
            block: row.block,
            event: row.event,
        })
        .collect();
    names.reverse();
    names
}

/// THE PROOF OF ONE EVENT, as a receipt's text: the event at
/// (`block`, `event`) if it is under (emitter, key). `Err` says why not,
/// in words for a person. A query reads the head, so the block is
/// published.
pub fn proof_at(
    emitter: AccountNumber,
    key: &[u8],
    block: u32,
    event: u32,
) -> Result<String, String> {
    const KEPT: &str = "the block's events are not kept on this node";
    let Some(row) = events().get_index_pk().get(&(block, event)) else {
        return Err("there is no such event under this emitter and key".into());
    };
    if row.emitter != emitter || row.key != key {
        return Err("there is no such event under this emitter and key".into());
    }
    if leaf_hash(&as_leaf(&row))
        != HashTable::with_service(merkle::SERVICE)
            .get_index_pk()
            .get(&(block, event))
            .map_or([0u8; 32], |hash| hash.hash)
    {
        return Err(KEPT.into());
    }
    let count = count_in(block);
    let hashes = block_hashes(block, count).ok_or(KEPT)?;
    let packed = header_bytes_of(block).ok_or("this node does not have the block's header")?;
    let header = psio::from_pssz::<psibase::BlockHeader>(&packed)
        .map_err(|_| "the block's header does not unpack")?;
    if merkle_core::partition_root(count as u64, merkle_core::root(&hashes))
        != header.eventMerkleRoot
    {
        return Err("the block's header does not carry the root of the events kept for it".into());
    }
    let path = merkle_core::path(&hashes, event as usize).ok_or(KEPT)?;
    let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
    let chain = psibase::kv_get::<StatusRow, _>(&native, &psibase::status_key())
        .unwrap()
        .unwrap()
        .chainId;
    Ok(
        Receipt::new(&chain, &packed, &as_leaf(&row), event, count, &path)
            .map_err(|why| why.to_string())?
            .to_json(),
    )
}

/// The proof of the latest event under (emitter, key).
pub fn proof(emitter: AccountNumber, key: &[u8]) -> Result<String, String> {
    let latest = events_under(emitter, key)
        .pop()
        .ok_or("there is no event under this emitter and key")?;
    proof_at(emitter, key, latest.block, latest.event)
}

/// An event asked for by key, found: where it is and which checkpoint
/// commits to it.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct EventFound {
    /// Hex.
    pub key: String,
    pub block: u32,
    pub event: u32,
    /// Hex: the event's bytes as emitted.
    pub value: String,
    /// The checkpoint block whose range root commits to the event's block.
    pub checkpoint: u32,
}

/// The events of one block among those asked for, as a relay claim and
/// its claim proof (relay.md "A proof").
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct EventsProven {
    pub block: u32,
    pub checkpoint: u32,
    /// Hex: the keys of the events the claim's leaves are, in order.
    pub keys: Vec<String>,
    /// Hex: the pssz bytes of the claim (`variant<CheckpointClaim, EventsClaim>`).
    pub claim: String,
    /// Hex: the pssz bytes of its proof (`variant<CheckpointProof, EventsProof>`).
    pub proof: String,
}

/// An event asked for that cannot be proven yet, and why.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct EventWaiting {
    /// Hex.
    pub key: String,
    pub why: String,
    /// The checkpoint block the event waits for; 0 if the event does not
    /// exist.
    pub checkpoint: u32,
}

/// The events part of what `proofs` answers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EventsAnswer {
    pub found: Vec<EventFound>,
    pub proven: Vec<EventsProven>,
    pub waiting: Vec<EventWaiting>,
}

/// A checkpoint as a relay claim and its claim proof.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct CheckpointProven {
    pub number: u32,
    /// Hex: the pssz bytes of the claim.
    pub claim: String,
    /// Hex: the pssz bytes of its proof.
    pub proof: String,
}

/// A checkpoint a carrier needs and this node cannot prove, and why.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct CheckpointWaiting {
    pub number: u32,
    pub why: String,
}

/// What `proofs` answers.
#[derive(Debug, Clone, PartialEq, Eq, Default, async_graphql::SimpleObject)]
pub struct ProofsAnswer {
    /// The events found, and the checkpoint of each.
    pub found: Vec<EventFound>,
    /// For each block that holds some: an events claim and its proof.
    pub proven: Vec<EventsProven>,
    /// The events that cannot be proven yet.
    pub waiting: Vec<EventWaiting>,
    /// For each checkpoint needed and not held: its claim and proof.
    pub checkpoints: Vec<CheckpointProven>,
    /// The checkpoints needed, not held, and not provable by this node.
    pub checkpoints_waiting: Vec<CheckpointWaiting>,
}

/// What registering this chain needs.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct Identity {
    /// Hex: the chain id, the id of the first block.
    pub chain: String,
    /// Hex: the first block's header, packed without `authCode`. Empty
    /// if this node does not have the first block.
    pub first: String,
    /// Hex: the pssz bytes of the `JointConsensus` now in force.
    pub consensus: String,
    /// Hex: its hash, the `consensusState` the head's header names.
    pub consensus_state: String,
    /// The head block's number.
    pub head: u32,
    /// The last block the head says is irreversible.
    pub irreversible: u32,
    /// The range length: a checkpoint block is a multiple of it.
    pub range: u32,
    /// A change of the producers, of a verify service or of the proof
    /// configuration has been announced and has not ended.
    pub change_pending: bool,
    /// The consensus now in office is BFT: only then can a block be
    /// proven final to another chain.
    pub bft: bool,
}

fn status() -> Result<StatusRow, String> {
    let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
    psibase::kv_get::<StatusRow, _>(&native, &psibase::status_key())
        .ok()
        .flatten()
        .ok_or_else(|| "the chain has no status yet".to_string())
}

/// A header packed as its block id is the hash of: without `authCode`
/// (`psibase::header_without_auth_code`, from the bytes as they are).
fn packed_header(block: u32) -> Option<Vec<u8>> {
    psibase::header_without_auth_code(&header_bytes_of(block)?)
        .ok()
        .map(std::borrow::Cow::into_owned)
}

pub fn identity() -> Result<Identity, String> {
    let status = status()?;
    let consensus = psio::to_pssz(&status.consensus);
    let head = status.head.map(|head| head.header);
    Ok(Identity {
        chain: merkle_core::hex(&status.chainId),
        first: first_block()
            .or_else(|| packed_header(2))
            .map_or(String::new(), |bytes| merkle_core::hex(&bytes)),
        consensus_state: merkle_core::hex(&psibase::sha256(&consensus)),
        consensus: merkle_core::hex(&consensus),
        head: head.as_ref().map_or(0, |head| head.blockNum),
        irreversible: head.as_ref().map_or(0, |head| head.commitNum),
        range: range_length_now(),
        change_pending: status.consensus.next.is_some(),
        bft: matches!(
            status.consensus.current.data,
            psibase::ConsensusData::BftConsensus(_)
        ),
    })
}

// THE NODE'S RECORDS FOR A LIGHT CLIENT
// (rust/node/psinode-native/LIGHT-RECORDS.md): the producers' commits for
// a block, each change of the producers with what proves it, and the first
// block's header. They are the node's own, not chain state: a node writes
// a row when its block is irreversible. A key is a block number, four
// bytes, most significant first.

/// Opened through the `db` service, which lets this service read them. A
/// node that does not keep these records refuses, and the query that
/// asked fails: such a node cannot prove a checkpoint or a registration.
fn records(db: DbId) -> KvHandle {
    use psibase::ServiceWrapper;
    unsafe {
        KvHandle::from_raw(KvHandle::import_raw(
            psibase::services::db::Wrapper::call().open(db, Vec::new(), KvMode::Read as u8),
        ))
    }
}

/// The first row of a record database at or after `block`.
fn record_from(db: DbId, block: u32) -> Option<Vec<u8>> {
    psibase::kv_first(&records(db), &block.to_be_bytes(), &[]).map(|(_, record)| record)
}

/// Every change of the producers this node has a record of from block
/// `from` on, in order. The first block's is the first (start 2).
pub fn producer_changes(from: u32) -> Vec<psibase::ProducerChangeRecord> {
    let mut out = Vec::new();
    let mut next = from;
    while let Some(bytes) = record_from(DbId::ProducerChange, next) {
        let Ok(record) = psio::from_pssz::<psibase::ProducerChangeRecord>(&bytes) else {
            break;
        };
        if record.start < next || out.len() >= 4096 {
            break;
        }
        next = match record.start.checked_add(1) {
            Some(next) => next,
            None => break,
        };
        out.push(record);
    }
    out
}

/// The first block's header, packed without `authCode`.
pub fn first_block() -> Option<Vec<u8>> {
    psibase::kv_get_bytes(&records(DbId::FirstBlock), &2u32.to_be_bytes())
}

/// The chain's line of producers, from the node's records: the first
/// consensus, and for each change since the first block its record and
/// the consensus it put in force.
struct Line {
    first: psibase::Consensus,
    changes: Vec<(psibase::ProducerChangeRecord, psibase::Consensus)>,
}

impl Line {
    fn read() -> Result<Line, String> {
        let first = first_block().ok_or("this node has no record of the chain's first block")?;
        let header: psibase::BlockHeader =
            psio::from_pssz(&first).map_err(|_| "the first block's header does not unpack")?;
        let first = header
            .newConsensus
            .ok_or("the first block names no producers")?;
        let mut changes = Vec::new();
        for record in producer_changes(3) {
            let header: psibase::BlockHeader = psio::from_pssz(&record.startHeader)
                .map_err(|_| "a producer change's header does not unpack")?;
            let to = header
                .newConsensus
                .ok_or("a producer change's header names no new producers")?;
            changes.push((record, to));
        }
        Ok(Line { first, changes })
    }

    /// The consensus in office after the first `count` changes.
    fn after(&self, count: usize) -> Option<&psibase::Consensus> {
        if count == 0 {
            Some(&self.first)
        } else {
            self.changes.get(count - 1).map(|(_, to)| to)
        }
    }

    /// The consensus block `block`'s header names, and how many changes
    /// had ended before it.
    fn at(&self, block: u32) -> (psibase::JointConsensus, usize) {
        let mut ended = 0;
        for (index, (record, to)) in self.changes.iter().enumerate() {
            if block > record.end {
                ended = index + 1;
            } else if block >= record.start {
                let from = self.after(index).cloned().unwrap_or_default();
                return (
                    psibase::JointConsensus {
                        current: from,
                        next: Some(psibase::PendingConsensus {
                            consensus: to.clone(),
                            blockNum: record.start,
                        }),
                    },
                    ended,
                );
            }
        }
        (
            psibase::JointConsensus {
                current: self.after(ended).cloned().unwrap_or_default(),
                next: None,
            },
            ended,
        )
    }

    /// A record as the proof of its change, with the proof that its last
    /// block is final where the node holds it.
    fn proof(record: &psibase::ProducerChangeRecord) -> Result<relay_core::ProducerChange, String> {
        let finality = match &record.finality {
            None => None,
            Some(part) => Some(relay_core::ChangeFinality {
                blockNum: part.blockNum,
                headers: part.headers.clone(),
                confirm: psio::from_pssz(&part.confirm)
                    .map_err(|_| "the confirm kept with a producer change does not unpack")?,
            }),
        };
        match record.proofKind {
            0 => Ok(relay_core::ProducerChange {
                started: record.startHeader.clone(),
                committed: Vec::new(),
                ended: record.endHeader.clone(),
                confirm: None,
                signature: Some(record.proof.clone()),
                finality,
            }),
            1 => Ok(relay_core::ProducerChange {
                started: record.startHeader.clone(),
                committed: record.commitHeader.clone(),
                ended: record.endHeader.clone(),
                confirm: Some(
                    psio::from_pssz(&record.proof)
                        .map_err(|_| "a producer change's confirm does not unpack")?,
                ),
                signature: None,
                finality,
            }),
            _ => Err("a producer change has a proof of a kind this service does not know".into()),
        }
    }
}

/// A producer change, as the node's record holds it. Bytes are hex.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct ProducerChangeSeen {
    pub start: u32,
    pub commit: u32,
    pub end: u32,
    pub start_header: String,
    pub commit_header: String,
    pub end_header: String,
    /// 0: `proof` is the block signature of `end`, out of a crash-tolerant
    /// set. 1: `proof` is the `BlockConfirm` of `commit`, out of a BFT set.
    pub proof_kind: u8,
    pub proof: String,
}

/// A claim and its claim proof, as hex.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct Proven {
    pub claim: String,
    pub proof: String,
}

/// THAT THIS CHAIN'S PRODUCERS DESCEND FROM ITS CHAIN ID: the claim and
/// claim proof a registration on another chain carries (relay.md
/// "Registering a chain"): the first block's header and every change of
/// the producers since.
pub fn descent() -> Result<Proven, String> {
    let line = Line::read()?;
    let status = status()?;
    let last = line.after(line.changes.len()).cloned().unwrap_or_default();
    let verifiers = relay_core::key_services(&last)?
        .into_iter()
        .map(|(service, code_hash)| relay_core::Verifier {
            service,
            codeHash: code_hash,
        })
        .collect();
    let claim = relay_core::DescentClaim {
        chain: status.chainId,
        consensus: relay_core::settled(&last),
        changes: line.changes.len() as u32,
        anyOneProducer: matches!(last.data, psibase::ConsensusData::CftConsensus(_)),
        verifiers,
    };
    let proof = relay_core::DescentProof {
        first: first_block().ok_or("this node has no record of the chain's first block")?,
        changes: line
            .changes
            .iter()
            .map(|(record, _)| Line::proof(record))
            .collect::<Result<_, _>>()?,
    };
    Ok(Proven {
        claim: merkle_core::hex(&psio::to_pssz(&relay_core::RelayClaim::Descent(claim))),
        proof: merkle_core::hex(&psio::to_pssz(&relay_core::RelayProof::Descent(proof))),
    })
}

/// THE CLAIM AND PROOF OF ONE CHECKPOINT (relay.md "A proof"), for a
/// chain that has followed `changes_known` changes of this chain's
/// producers: the changes since, the headers from the checkpoint block to
/// the first block at or after it that this node holds the producers'
/// commits for, those commits, and the range-root leaf's place in the
/// checkpoint block.
pub fn checkpoint_proven(number: u32, changes_known: u32) -> Result<CheckpointProven, String> {
    use relay_core::{CheckpointClaim, CheckpointProof, EventPath, RelayClaim, RelayProof};
    let status = status()?;
    // The range-root leaf: emitter merkle, key the checkpoint's number.
    let key = merkle_core::range::range_root_key(number);
    let row = events()
        .get_index_pk()
        .get(&(number, 0))
        .filter(|row| row.emitter == merkle::SERVICE && row.key == key)
        .ok_or("that block is not a checkpoint with a range root")?;
    let range_root: Checksum256 = row
        .value
        .clone()
        .try_into()
        .map_err(|_| "the range root kept is not a hash")?;
    let count = count_in(number);
    let hashes = block_hashes(number, count)
        .ok_or("the checkpoint block's events are not kept on this node")?;
    let siblings = merkle_core::path(&hashes, 0)
        .ok_or("the checkpoint block's events are not kept on this node")?;

    // The first block at or after the checkpoint with a confirm.
    let confirm_bytes = record_from(DbId::BlockConfirm, number)
        .ok_or("this node holds no proof yet that the checkpoint block is irreversible")?;
    let confirm: relay_core::BlockConfirm =
        psio::from_pssz(&confirm_bytes).map_err(|_| "the confirm kept does not unpack")?;
    if confirm.blockNum < number || confirm.blockNum - number >= 255 {
        return Err(
            "this node holds no proof yet that the checkpoint block is irreversible".into(),
        );
    }
    let mut headers = Vec::new();
    for block in number..=confirm.blockNum {
        headers.push(packed_header(block).ok_or(
            "this node does not have the headers from the checkpoint block to its finality point",
        )?);
    }
    if relay_core::read_header(&headers[0]).map(|header| header.eventMerkleRoot)
        != Some(merkle_core::partition_root(
            count as u64,
            merkle_core::root(&hashes),
        ))
    {
        return Err(
            "the checkpoint block's header does not carry the root of the events kept for it"
                .into(),
        );
    }

    let line = Line::read()?;
    let (joint, ended) = line.at(confirm.blockNum);
    let consensus = psio::to_pssz(&joint);
    if relay_core::read_header(headers.last().unwrap()).map(|header| header.consensusState)
        != Some(psibase::sha256(&consensus))
    {
        return Err("this node's records of the producers' changes do not give the consensus that block names".into());
    }
    let known = changes_known as usize;
    if known > ended {
        return Err(
            "that checkpoint is before a change of producers the asker has already followed".into(),
        );
    }
    let from = line
        .after(known)
        .ok_or("this chain has not had that many changes of producers")?;
    let changes: Vec<relay_core::ProducerChange> = line.changes[known..ended]
        .iter()
        .map(|(record, _)| Line::proof(record))
        .collect::<Result<_, _>>()?;
    let claim = CheckpointClaim {
        chain: status.chainId,
        fromConsensus: relay_core::settled(from),
        toConsensus: relay_core::settled(&joint.current),
        changes: changes.len() as u32,
        checkpoint: number,
        rangeRoot: range_root,
    };
    let proof = CheckpointProof {
        from: if changes.is_empty() {
            None
        } else {
            Some(psio::to_pssz(&psibase::JointConsensus {
                current: from.clone(),
                next: None,
            }))
        },
        changes,
        consensus,
        partitionRoots: vec![merkle_core::partition_root(
            count as u64,
            merkle_core::root(&hashes),
        )],
        headers,
        confirm,
        path: EventPath {
            event: 0,
            partition: 0,
            count,
            siblings,
        },
    };
    Ok(CheckpointProven {
        number,
        claim: merkle_core::hex(&psio::to_pssz(&RelayClaim::Checkpoint(claim))),
        proof: merkle_core::hex(&psio::to_pssz(&RelayProof::Checkpoint(proof))),
    })
}

/// THE CLAIM AND PROOF THAT ONE BLOCK IS FINAL AND WHAT EVENT ROOT ITS
/// HEADER CARRIES (`packages/user/Relay/RECENT-PROOF.md`), for a chain
/// that has followed `changes_known` changes of this chain's producers:
/// the changes since, the headers from the block to the first block at
/// or after it that this node holds the producers' commits for, and
/// those commits. A block with no merkle event has nothing to prove.
pub fn block_proven(number: u32, changes_known: u32) -> Result<CheckpointProven, String> {
    use relay_core::{BlockProof, CheckpointClaim, RelayClaim, RelayProof};
    let status = status()?;
    let count = count_in(number);
    let hashes = block_hashes(number, count)
        .filter(|hashes| !hashes.is_empty())
        .ok_or("that block's events are not kept on this node")?;
    let root = merkle_core::partition_root(count as u64, merkle_core::root(&hashes));

    // The first block at or after it with a confirm.
    let confirm_bytes = record_from(DbId::BlockConfirm, number)
        .ok_or("this node holds no proof yet that the block is irreversible")?;
    let confirm: relay_core::BlockConfirm =
        psio::from_pssz(&confirm_bytes).map_err(|_| "the confirm kept does not unpack")?;
    if confirm.blockNum < number || confirm.blockNum - number >= 255 {
        return Err("this node holds no proof yet that the block is irreversible".into());
    }
    let mut headers = Vec::new();
    for block in number..=confirm.blockNum {
        headers.push(
            packed_header(block).ok_or(
                "this node does not have the headers from the block to its finality point",
            )?,
        );
    }
    if relay_core::read_header(&headers[0]).map(|header| header.eventMerkleRoot) != Some(root) {
        return Err("the block's header does not carry the root of the events kept for it".into());
    }
    let line = Line::read()?;
    let (joint, ended) = line.at(confirm.blockNum);
    let consensus = psio::to_pssz(&joint);
    if relay_core::read_header(headers.last().unwrap()).map(|header| header.consensusState)
        != Some(psibase::sha256(&consensus))
    {
        return Err("this node's records of the producers' changes do not give the consensus that block names".into());
    }
    let known = changes_known as usize;
    if known > ended {
        return Err(
            "that block is before a change of producers the asker has already followed".into(),
        );
    }
    let from = line
        .after(known)
        .ok_or("this chain has not had that many changes of producers")?;
    let changes: Vec<relay_core::ProducerChange> = line.changes[known..ended]
        .iter()
        .map(|(record, _)| Line::proof(record))
        .collect::<Result<_, _>>()?;
    let claim = CheckpointClaim {
        chain: status.chainId,
        fromConsensus: relay_core::settled(from),
        toConsensus: relay_core::settled(&joint.current),
        changes: changes.len() as u32,
        checkpoint: number,
        rangeRoot: root,
    };
    let proof = BlockProof {
        from: if changes.is_empty() {
            None
        } else {
            Some(psio::to_pssz(&psibase::JointConsensus {
                current: from.clone(),
                next: None,
            }))
        },
        changes,
        consensus,
        headers,
        confirm,
    };
    Ok(CheckpointProven {
        number,
        claim: merkle_core::hex(&psio::to_pssz(&RelayClaim::Block(claim))),
        proof: merkle_core::hex(&psio::to_pssz(&RelayProof::Block(proof))),
    })
}

/// THE EVENTS UNDER THESE KEYS OF ONE EMITTER, PROVEN TO THEIR OWN
/// BLOCKS' EVENT ROOTS. For each block that holds some: an events claim
/// whose `checkpoint` is the block and whose `rangeRoot` is the block's
/// event root, and its proof: each leaf's path, and no path in a range.
/// Chain state only: whether the block is final is not said here.
pub fn block_events_proven(emitter: AccountNumber, keys: &[Vec<u8>]) -> EventsAnswer {
    use relay_core::{EventPath, EventsClaim, EventsProof, RelayClaim, RelayProof};
    let mut answer = EventsAnswer::default();
    let Ok(status) = status() else { return answer };
    let mut by_block: std::collections::BTreeMap<u32, Vec<(Vec<u8>, EventRow)>> =
        Default::default();
    for key in keys.iter().take(MAX_LIST) {
        let waiting = |why: &str| EventWaiting {
            key: merkle_core::hex(key),
            why: why.into(),
            checkpoint: 0,
        };
        let Some(name) = events_under(emitter, key).pop() else {
            answer
                .waiting
                .push(waiting("there is no event under this emitter and key yet"));
            continue;
        };
        let Some(row) = events().get_index_pk().get(&(name.block, name.event)) else {
            answer
                .waiting
                .push(waiting("the event is not kept on this node"));
            continue;
        };
        by_block
            .entry(name.block)
            .or_default()
            .push((key.clone(), row));
    }
    for (block, rows) in by_block {
        let count = count_in(block);
        let Some(hashes) = block_hashes(block, count).filter(|hashes| !hashes.is_empty()) else {
            for (key, _) in &rows {
                answer.waiting.push(EventWaiting {
                    key: merkle_core::hex(key),
                    why: "the block's events are not kept on this node".into(),
                    checkpoint: block,
                });
            }
            continue;
        };
        let root = merkle_core::partition_root(count as u64, merkle_core::root(&hashes));
        let mut claim = EventsClaim {
            chain: status.chainId,
            checkpoint: block,
            rangeRoot: root,
            leaves: Vec::new(),
        };
        let mut proof = EventsProof {
            block,
            siblings: Vec::new(),
            partitionRoots: vec![root],
            paths: Vec::new(),
        };
        let mut keys_proven = Vec::new();
        for (key, row) in &rows {
            let Some(siblings) = merkle_core::path(&hashes, row.event as usize) else {
                continue;
            };
            claim.leaves.push(leaf_hash(&as_leaf(row)));
            proof.paths.push(EventPath {
                event: row.event as u16,
                partition: 0,
                count,
                siblings,
            });
            keys_proven.push(merkle_core::hex(key));
            answer.found.push(EventFound {
                key: merkle_core::hex(key),
                block,
                event: row.event,
                value: merkle_core::hex(&row.value),
                checkpoint: block,
            });
        }
        answer.proven.push(EventsProven {
            block,
            checkpoint: block,
            keys: keys_proven,
            claim: merkle_core::hex(&psio::to_pssz(&RelayClaim::BlockEvents(claim))),
            proof: merkle_core::hex(&psio::to_pssz(&RelayProof::Events(proof))),
        });
    }
    answer
}

/// `proofs`, by each event's own block instead of its checkpoint: what a
/// carrier posts for a message whose checkpoint is not final yet. The
/// answer has the same members, with a block where `proofs` has a
/// checkpoint.
pub fn block_proofs(
    emitter: AccountNumber,
    keys: &[Vec<u8>],
    changes_known: u32,
    blocks_held: &[u32],
) -> ProofsAnswer {
    let events = block_events_proven(emitter, keys);
    let mut answer = ProofsAnswer {
        found: events.found,
        proven: events.proven,
        waiting: events.waiting,
        ..Default::default()
    };
    let mut needed: Vec<u32> = answer
        .proven
        .iter()
        .map(|proven| proven.block)
        .filter(|number| !blocks_held.contains(number))
        .collect();
    needed.sort();
    needed.dedup();
    for number in needed {
        match block_proven(number, changes_known) {
            Ok(proven) => answer.checkpoints.push(proven),
            Err(why) => answer
                .checkpoints_waiting
                .push(CheckpointWaiting { number, why }),
        }
    }
    answer
}

pub fn proofs(
    emitter: AccountNumber,
    keys: &[Vec<u8>],
    changes_known: u32,
    checkpoints_held: &[u32],
) -> ProofsAnswer {
    let events = events_proven(emitter, keys);
    let mut answer = ProofsAnswer {
        found: events.found,
        proven: events.proven,
        waiting: events.waiting,
        ..Default::default()
    };
    let mut needed: Vec<u32> = answer
        .proven
        .iter()
        .map(|proven| proven.checkpoint)
        .filter(|number| !checkpoints_held.contains(number))
        .collect();
    needed.sort();
    needed.dedup();
    for number in needed {
        match checkpoint_proven(number, changes_known) {
            Ok(proven) => answer.checkpoints.push(proven),
            Err(why) => answer
                .checkpoints_waiting
                .push(CheckpointWaiting { number, why }),
        }
    }
    answer
}

fn range_length_now() -> u32 {
    use merkle::tables::RangeLengthTable;
    match RangeLengthTable::with_service(merkle::SERVICE)
        .get_index_pk()
        .get(&())
    {
        Some(row) if merkle_core::range::is_range_length(row.length) => row.length,
        _ => merkle_core::range::DEFAULT_RANGE,
    }
}

/// THE EVENTS UNDER THESE KEYS OF ONE EMITTER, PROVEN TO THEIR RANGE
/// ROOTS (the events part of `proofs`). For each block
/// that holds some of them: an `EventsClaim` and its `EventsProof`: each
/// leaf's path to the block's event root, and the event root's path to
/// the range root of the checkpoint after the block. Chain state only:
/// whether that checkpoint is final is not said here.
pub fn events_proven(emitter: AccountNumber, keys: &[Vec<u8>]) -> EventsAnswer {
    use merkle::tables::{RangeLeafTable, RangeRootTable};
    use merkle_core::range::{checkpoint_after, range_path, range_root};
    use relay_core::{EventPath, EventsClaim, EventsProof, RelayClaim, RelayProof};

    let mut answer = EventsAnswer::default();
    let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
    let Some(status) = psibase::kv_get::<StatusRow, _>(&native, &psibase::status_key())
        .ok()
        .flatten()
    else {
        return answer;
    };
    let head = status.head.map_or(0, |head| head.header.blockNum);
    let length = range_length_now();

    // The events found, by block.
    let mut by_block: std::collections::BTreeMap<u32, Vec<(Vec<u8>, EventRow)>> =
        Default::default();
    for key in keys.iter().take(MAX_LIST) {
        let waiting = |why: &str, checkpoint: u32| EventWaiting {
            key: merkle_core::hex(key),
            why: why.into(),
            checkpoint,
        };
        let Some(name) = events_under(emitter, key).pop() else {
            answer.waiting.push(waiting(
                "there is no event under this emitter and key yet",
                0,
            ));
            continue;
        };
        let Some(row) = events().get_index_pk().get(&(name.block, name.event)) else {
            answer
                .waiting
                .push(waiting("the event is not kept on this node", 0));
            continue;
        };
        by_block
            .entry(name.block)
            .or_default()
            .push((key.clone(), row));
    }

    for (block, rows) in by_block {
        let wait = |answer: &mut EventsAnswer, why: &str, checkpoint: u32| {
            for (key, _) in &rows {
                answer.waiting.push(EventWaiting {
                    key: merkle_core::hex(key),
                    why: why.into(),
                    checkpoint,
                });
            }
        };
        let checkpoint = checkpoint_after(block, length);
        if checkpoint > u32::MAX as u64 {
            continue;
        }
        let checkpoint = checkpoint as u32;
        if head < checkpoint {
            wait(
                &mut answer,
                "the checkpoint after the event's block has not been produced yet",
                checkpoint,
            );
            continue;
        }
        let Some(root) = RangeRootTable::with_service(merkle::SERVICE)
            .get_index_pk()
            .get(&checkpoint)
        else {
            wait(
                &mut answer,
                "this node keeps no range root for the event's checkpoint",
                checkpoint,
            );
            continue;
        };
        if root.length != length || checkpoint < length {
            wait(
                &mut answer,
                "the range length changed during the event's range",
                checkpoint,
            );
            continue;
        }
        // The range's leaves: each block's event root; zero where none is kept.
        let first = checkpoint - length;
        let leaf_table = RangeLeafTable::with_service(merkle::SERVICE);
        let leaves: Vec<Checksum256> = (first..checkpoint)
            .map(|number| {
                leaf_table
                    .get_index_pk()
                    .get(&number)
                    .map_or([0u8; 32], |row| row.root)
            })
            .collect();
        let count = count_in(block);
        let hashes = block_hashes(block, count);
        let place = (block - first) as usize;
        let sound = hashes.as_ref().is_some_and(|hashes| {
            merkle_core::partition_root(count as u64, merkle_core::root(hashes)) == leaves[place]
        }) && range_root(&leaves) == root.root;
        let (Some(hashes), true) = (hashes, sound) else {
            wait(
                &mut answer,
                "the block's events are not kept on this node",
                checkpoint,
            );
            continue;
        };
        let mut claim = EventsClaim {
            chain: status.chainId,
            checkpoint,
            rangeRoot: root.root,
            leaves: Vec::new(),
        };
        let mut proof = EventsProof {
            block,
            siblings: range_path(&leaves, place).unwrap_or_default(),
            partitionRoots: vec![leaves[place]],
            paths: Vec::new(),
        };
        let mut keys_proven = Vec::new();
        for (key, row) in &rows {
            let Some(siblings) = merkle_core::path(&hashes, row.event as usize) else {
                continue;
            };
            claim.leaves.push(leaf_hash(&as_leaf(row)));
            proof.paths.push(EventPath {
                event: row.event as u16,
                partition: 0,
                count,
                siblings,
            });
            keys_proven.push(merkle_core::hex(key));
            answer.found.push(EventFound {
                key: merkle_core::hex(key),
                block,
                event: row.event,
                value: merkle_core::hex(&row.value),
                checkpoint,
            });
        }
        answer.proven.push(EventsProven {
            block,
            checkpoint,
            keys: keys_proven,
            claim: merkle_core::hex(&psio::to_pssz(&RelayClaim::Events(claim))),
            proof: merkle_core::hex(&psio::to_pssz(&RelayProof::Events(proof))),
        });
    }
    answer
}

#[psibase::service(name = "merkle+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use super::*;
    use async_graphql::*;
    use psibase::*;

    #[derive(Default)]
    struct Query;

    fn key_of(hex: &str) -> async_graphql::Result<Vec<u8>> {
        merkle_core::unhex(hex)
            .filter(|key| key.len() <= merkle_core::MAX_KEY)
            .ok_or_else(|| async_graphql::Error::new("a key is hex, at most 64 bytes"))
    }

    #[Object]
    impl Query {
        /// How many merkle events a block has, and their root.
        async fn block(&self, number: u32) -> BlockEvents {
            block_events(number)
        }

        /// A block's merkle events in full, in order: emitter, key and
        /// value (hex) and leaf hash. For an explorer. A merkle event is
        /// public: its sender chose to emit it.
        async fn block_events(&self, block: u32) -> Vec<EventSeen> {
            block_events_full(block)
        }

        /// The proof of the latest event under (emitter, key): the text
        /// of a receipt. `key` is hex.
        async fn proof(
            &self,
            emitter: AccountNumber,
            key: String,
        ) -> async_graphql::Result<String> {
            proof(emitter, &key_of(&key)?).map_err(async_graphql::Error::new)
        }

        /// The same for one exact event.
        async fn proof_at(
            &self,
            emitter: AccountNumber,
            key: String,
            block: u32,
            event: u32,
        ) -> async_graphql::Result<String> {
            proof_at(emitter, &key_of(&key)?, block, event).map_err(async_graphql::Error::new)
        }

        /// WHAT A CARRIER POSTS for the messages under these keys (hex) of
        /// the emitter `relay` (relay.md "The carrier"): each block's
        /// events as an events claim and its claim proof, with the
        /// checkpoint that commits to the block; and for each such
        /// checkpoint not among `checkpointsHeld`, its claim and proof,
        /// following the producer changes after the first
        /// `changesKnown`. At most 100 keys.
        async fn proofs(
            &self,
            relay: AccountNumber,
            keys: Vec<String>,
            changes_known: u32,
            checkpoints_held: Vec<u32>,
        ) -> async_graphql::Result<ProofsAnswer> {
            let keys: Vec<Vec<u8>> = keys
                .iter()
                .map(|key| key_of(key))
                .collect::<async_graphql::Result<_>>()?;
            Ok(proofs(relay, &keys, changes_known, &checkpoints_held))
        }

        /// As `proofs`, BY EACH EVENT'S OWN BLOCK
        /// (`packages/user/Relay/RECENT-PROOF.md`): each block's events
        /// as a claim of that block's event root, and for each such
        /// block not among `blocksHeld` the claim and proof that the
        /// block is final. It can be posted as soon as this node holds
        /// the producers' commits for the block or a later one, without
        /// waiting for the checkpoint; this node keeps those commits a
        /// limited time. `checkpoint` in the answer is the block.
        async fn block_proofs(
            &self,
            relay: AccountNumber,
            keys: Vec<String>,
            changes_known: u32,
            blocks_held: Vec<u32>,
        ) -> async_graphql::Result<ProofsAnswer> {
            let keys: Vec<Vec<u8>> = keys
                .iter()
                .map(|key| key_of(key))
                .collect::<async_graphql::Result<_>>()?;
            Ok(block_proofs(relay, &keys, changes_known, &blocks_held))
        }

        /// The claim and proof of one checkpoint (relay.md): that the
        /// range root under checkpoint block `number` is final, following
        /// the producer changes after the first `changesKnown`.
        async fn checkpoint(
            &self,
            number: u32,
            changes_known: u32,
        ) -> async_graphql::Result<CheckpointProven> {
            checkpoint_proven(number, changes_known).map_err(async_graphql::Error::new)
        }

        /// Every change of this chain's producers from block `from` on,
        /// as the node's record holds it (relay.md RL-R16). The first
        /// block's is the first.
        async fn producer_changes(&self, from: u32) -> Vec<ProducerChangeSeen> {
            producer_changes(from)
                .into_iter()
                .map(|record| ProducerChangeSeen {
                    start: record.start,
                    commit: record.commit,
                    end: record.end,
                    start_header: merkle_core::hex(&record.startHeader),
                    commit_header: merkle_core::hex(&record.commitHeader),
                    end_header: merkle_core::hex(&record.endHeader),
                    proof_kind: record.proofKind,
                    proof: merkle_core::hex(&record.proof),
                })
                .collect()
        }

        /// The claim and claim proof a registration of this chain on
        /// another carries: that its producers descend from its chain id.
        async fn descent(&self) -> async_graphql::Result<Proven> {
            descent().map_err(async_graphql::Error::new)
        }

        /// What registering this chain on another needs (relay.md
        /// RL-R16): its id, its first block's header, the consensus now
        /// in force and the head.
        async fn identity(&self) -> async_graphql::Result<Identity> {
            identity().map_err(async_graphql::Error::new)
        }

        /// The block and event numbers kept under a key, oldest first
        /// (the last 100).
        async fn events(
            &self,
            emitter: AccountNumber,
            key: String,
        ) -> async_graphql::Result<Vec<EventName>> {
            Ok(events_under(emitter, &key_of(&key)?))
        }
    }

    /// ANSWERED WITH NO SESSION (the `merkle` account makes its host
    /// public at install): a merkle event is public by declaration and its
    /// proof is fetched by other chains and relayers, which cannot sign
    /// in. So nothing but those queries is served here: no page, no file.
    #[action]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        serve_graphql(&request, Query)
    }
}
