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

#[psibase::service(name = "merkle+1")]
#[allow(non_snake_case)]
mod service {
    use super::*;
    use async_graphql::*;
    use psibase::*;

    struct Query;

    fn key_of(hex: &str) -> async_graphql::Result<Vec<u8>> {
        merkle_core::unhex(hex).filter(|key| key.len() <= merkle_core::MAX_KEY).ok_or_else(|| async_graphql::Error::new("a key is hex, at most 32 bytes"))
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
