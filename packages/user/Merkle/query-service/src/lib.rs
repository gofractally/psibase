//! The merkle service's queries (gofractally/psibase#2447, `../DESIGN.md`;
//! the design book's events page, "The index of proof inputs").
//!
//! A merkle event is public by declaration: its sender chose to emit it
//! (privacy page). Its proof is given to anyone, with no session: its
//! readers are other chains and relayers, which cannot sign in.

use merkle::tables::{BlockTable, ByKeyTable, EventRow, EventTable, HashTable};
use merkle_core::{leaf_hash, Leaf, Receipt};
use psibase::{AccountNumber, Checksum256, DbId, KvHandle, KvMode, StatusRow, Table};

/// THE HEADER OF A BLOCK, AND NOTHING ELSE OF IT. The one place this
/// service reads the block log, which the `db` service opens for it as a
/// trusted system utility (`packages/system/Db/src/Db.cpp`): a proof
/// carries its block's header. The row holds the block's transactions
/// too; only the header leaves this function, and no query returns
/// anything else of a block. (When `db` has a read of a header by number
/// that any service may call, this function calls it and the allowance
/// goes; the stored row's coming format is that read's to know.)
fn header_of(block: u32) -> Option<psibase::BlockHeader> {
    let log = KvHandle::new(DbId::BlockLog, &[], KvMode::Read);
    psibase::kv_get::<psibase::Block, _>(&log, &block).ok().flatten().map(|row| row.header)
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
    BlockTable::with_service(merkle::SERVICE).get_index_pk().get(&block).map_or(0, |row| row.count)
}

/// The emitters and leaf hashes of a block's merkle events, in order.
fn block_leaves(block: u32, count: u32) -> Option<Vec<(AccountNumber, Checksum256)>> {
    let table = HashTable::with_service(merkle::SERVICE);
    let index = table.get_index_pk();
    (0..count).map(|event| index.get(&(block, event)).map(|row| (row.emitter, row.hash))).collect()
}

fn block_hashes(block: u32, count: u32) -> Option<Vec<Checksum256>> {
    Some(block_leaves(block, count)?.into_iter().map(|(_, hash)| hash).collect())
}

fn as_leaf(row: &EventRow) -> Leaf {
    Leaf { emitter: row.emitter, key: row.key.clone(), value: row.value.clone() }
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
        leaves: leaves.into_iter().map(|(emitter, hash)| LeafSeen { emitter, hash: merkle_core::hex(&hash) }).collect(),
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
        .map(|row| EventName { block: row.block, event: row.event })
        .collect();
    names.reverse();
    names
}

/// THE PROOF OF ONE EVENT, as a receipt's text: the event at
/// (`block`, `event`) if it is under (emitter, key). `Err` says why not,
/// in words for a person. A query reads the head, so the block is
/// published.
pub fn proof_at(emitter: AccountNumber, key: &[u8], block: u32, event: u32) -> Result<String, String> {
    const KEPT: &str = "the block's events are not kept on this node";
    let Some(row) = events().get_index_pk().get(&(block, event)) else {
        return Err("there is no such event under this emitter and key".into());
    };
    if row.emitter != emitter || row.key != key {
        return Err("there is no such event under this emitter and key".into());
    }
    if leaf_hash(&as_leaf(&row)) != HashTable::with_service(merkle::SERVICE).get_index_pk().get(&(block, event)).map_or([0u8; 32], |hash| hash.hash) {
        return Err(KEPT.into());
    }
    let count = count_in(block);
    let hashes = block_hashes(block, count).ok_or(KEPT)?;
    let header = header_of(block).ok_or("this node does not have the block's header")?;
    if merkle_core::partition_root(count as u64, merkle_core::root(&hashes)) != header.eventMerkleRoot {
        return Err("the block's header does not carry the root of the events kept for it".into());
    }
    let path = merkle_core::path(&hashes, event as usize).ok_or(KEPT)?;
    let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
    let chain = psibase::kv_get::<StatusRow, _>(&native, &psibase::status_key()).unwrap().unwrap().chainId;
    Ok(Receipt::new(&chain, &header, &as_leaf(&row), event, count, &path).to_json())
}

/// The proof of the latest event under (emitter, key).
pub fn proof(emitter: AccountNumber, key: &[u8]) -> Result<String, String> {
    let latest = events_under(emitter, key).pop().ok_or("there is no event under this emitter and key")?;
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
}

fn status() -> Result<StatusRow, String> {
    let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
    psibase::kv_get::<StatusRow, _>(&native, &psibase::status_key()).ok().flatten().ok_or_else(|| "the chain has no status yet".to_string())
}

/// A header packed as its block id is the hash of: without `authCode`.
fn packed_header(block: u32) -> Option<Vec<u8>> {
    header_of(block).map(|header| psio::to_pssz(&psibase::BlockHeader { authCode: None, ..header }))
}

pub fn identity() -> Result<Identity, String> {
    let status = status()?;
    let consensus = psio::to_pssz(&status.consensus);
    let head = status.head.map(|head| head.header);
    Ok(Identity {
        chain: merkle_core::hex(&status.chainId),
        first: packed_header(2).map_or(String::new(), |bytes| merkle_core::hex(&bytes)),
        consensus_state: merkle_core::hex(&psibase::sha256(&consensus)),
        consensus: merkle_core::hex(&consensus),
        head: head.as_ref().map_or(0, |head| head.blockNum),
        irreversible: head.as_ref().map_or(0, |head| head.commitNum),
        range: range_length_now(),
    })
}

/// THE CLAIM AND PROOF OF ONE CHECKPOINT. It needs the node's record of
/// which blocks a deciding share of the producers committed, with their
/// signatures, and of each change of producers (relay.md "Where a node
/// keeps the proof inputs"). No node makes that record readable by a
/// query yet: until one does, this says so, and a checkpoint's proof is
/// put together by whoever holds the signatures.
pub fn checkpoint_proven(_number: u32, _changes_known: u32) -> Result<CheckpointProven, String> {
    Err("this node does not yet let a query read the proof that a block is final".into())
}

pub fn proofs(emitter: AccountNumber, keys: &[Vec<u8>], changes_known: u32, checkpoints_held: &[u32]) -> ProofsAnswer {
    let events = events_proven(emitter, keys);
    let mut answer = ProofsAnswer { found: events.found, proven: events.proven, waiting: events.waiting, ..Default::default() };
    let mut needed: Vec<u32> = answer.proven.iter().map(|proven| proven.checkpoint).filter(|number| !checkpoints_held.contains(number)).collect();
    needed.sort();
    needed.dedup();
    for number in needed {
        match checkpoint_proven(number, changes_known) {
            Ok(proven) => answer.checkpoints.push(proven),
            Err(why) => answer.checkpoints_waiting.push(CheckpointWaiting { number, why }),
        }
    }
    answer
}

fn range_length_now() -> u32 {
    use merkle::tables::RangeLengthTable;
    match RangeLengthTable::with_service(merkle::SERVICE).get_index_pk().get(&()) {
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
    let Some(status) = psibase::kv_get::<StatusRow, _>(&native, &psibase::status_key()).ok().flatten() else {
        return answer;
    };
    let head = status.head.map_or(0, |head| head.header.blockNum);
    let length = range_length_now();

    // The events found, by block.
    let mut by_block: std::collections::BTreeMap<u32, Vec<(Vec<u8>, EventRow)>> = Default::default();
    for key in keys.iter().take(MAX_LIST) {
        let waiting = |why: &str, checkpoint: u32| EventWaiting { key: merkle_core::hex(key), why: why.into(), checkpoint };
        let Some(name) = events_under(emitter, key).pop() else {
            answer.waiting.push(waiting("there is no event under this emitter and key yet", 0));
            continue;
        };
        let Some(row) = events().get_index_pk().get(&(name.block, name.event)) else {
            answer.waiting.push(waiting("the event is not kept on this node", 0));
            continue;
        };
        by_block.entry(name.block).or_default().push((key.clone(), row));
    }

    for (block, rows) in by_block {
        let wait = |answer: &mut EventsAnswer, why: &str, checkpoint: u32| {
            for (key, _) in &rows {
                answer.waiting.push(EventWaiting { key: merkle_core::hex(key), why: why.into(), checkpoint });
            }
        };
        let checkpoint = checkpoint_after(block, length);
        if checkpoint > u32::MAX as u64 {
            continue;
        }
        let checkpoint = checkpoint as u32;
        if head < checkpoint {
            wait(&mut answer, "the checkpoint after the event's block has not been produced yet", checkpoint);
            continue;
        }
        let Some(root) = RangeRootTable::with_service(merkle::SERVICE).get_index_pk().get(&checkpoint) else {
            wait(&mut answer, "this node keeps no range root for the event's checkpoint", checkpoint);
            continue;
        };
        if root.length != length || checkpoint < length {
            wait(&mut answer, "the range length changed during the event's range", checkpoint);
            continue;
        }
        // The range's leaves: each block's event root; zero where none is kept.
        let first = checkpoint - length;
        let leaf_table = RangeLeafTable::with_service(merkle::SERVICE);
        let leaves: Vec<Checksum256> = (first..checkpoint).map(|number| leaf_table.get_index_pk().get(&number).map_or([0u8; 32], |row| row.root)).collect();
        let count = count_in(block);
        let hashes = block_hashes(block, count);
        let place = (block - first) as usize;
        let sound = hashes.as_ref().is_some_and(|hashes| merkle_core::partition_root(count as u64, merkle_core::root(hashes)) == leaves[place]) && range_root(&leaves) == root.root;
        let (Some(hashes), true) = (hashes, sound) else {
            wait(&mut answer, "the block's events are not kept on this node", checkpoint);
            continue;
        };
        let mut claim = EventsClaim { chain: status.chainId, checkpoint, rangeRoot: root.root, leaves: Vec::new() };
        let mut proof = EventsProof { block, siblings: range_path(&leaves, place).unwrap_or_default(), partitionRoots: vec![leaves[place]], paths: Vec::new() };
        let mut keys_proven = Vec::new();
        for (key, row) in &rows {
            let Some(siblings) = merkle_core::path(&hashes, row.event as usize) else { continue };
            claim.leaves.push(leaf_hash(&as_leaf(row)));
            proof.paths.push(EventPath { event: row.event as u16, partition: 0, count, siblings });
            keys_proven.push(merkle_core::hex(key));
            answer.found.push(EventFound { key: merkle_core::hex(key), block, event: row.event, value: merkle_core::hex(&row.value), checkpoint });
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

#[psibase::service(name = "merkle+1")]
#[allow(non_snake_case)]
mod service {
    use super::*;
    use async_graphql::*;
    use psibase::*;

    struct Query;

    fn key_of(hex: &str) -> async_graphql::Result<Vec<u8>> {
        merkle_core::unhex(hex).filter(|key| key.len() <= merkle_core::MAX_KEY).ok_or_else(|| async_graphql::Error::new("a key is hex, at most 64 bytes"))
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
        async fn proof(&self, emitter: AccountNumber, key: String) -> async_graphql::Result<String> {
            proof(emitter, &key_of(&key)?).map_err(async_graphql::Error::new)
        }

        /// The same for one exact event.
        async fn proof_at(&self, emitter: AccountNumber, key: String, block: u32, event: u32) -> async_graphql::Result<String> {
            proof_at(emitter, &key_of(&key)?, block, event).map_err(async_graphql::Error::new)
        }

        /// WHAT A CARRIER POSTS for the messages under these keys (hex) of
        /// the emitter `relay` (relay.md "The carrier"): each block's
        /// events as an events claim and its claim proof, with the
        /// checkpoint that commits to the block; and for each such
        /// checkpoint not among `checkpointsHeld`, its claim and proof,
        /// following the producer changes after the first
        /// `changesKnown`. At most 100 keys.
        async fn proofs(&self, relay: AccountNumber, keys: Vec<String>, changes_known: u32, checkpoints_held: Vec<u32>) -> async_graphql::Result<ProofsAnswer> {
            let keys: Vec<Vec<u8>> = keys.iter().map(|key| key_of(key)).collect::<async_graphql::Result<_>>()?;
            Ok(proofs(relay, &keys, changes_known, &checkpoints_held))
        }

        /// The claim and proof of one checkpoint (relay.md): that the
        /// range root under checkpoint block `number` is final, following
        /// the producer changes after the first `changesKnown`.
        async fn checkpoint(&self, number: u32, changes_known: u32) -> async_graphql::Result<CheckpointProven> {
            checkpoint_proven(number, changes_known).map_err(async_graphql::Error::new)
        }

        /// What registering this chain on another needs (relay.md
        /// RL-R16): its id, its first block's header, the consensus now
        /// in force and the head.
        async fn identity(&self) -> async_graphql::Result<Identity> {
            identity().map_err(async_graphql::Error::new)
        }

        /// The block and event numbers kept under a key, oldest first
        /// (the last 100).
        async fn events(&self, emitter: AccountNumber, key: String) -> async_graphql::Result<Vec<EventName>> {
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
