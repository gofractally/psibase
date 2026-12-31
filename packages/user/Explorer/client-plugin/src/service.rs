use crate::api::live::{
    Block, BlockPage, Consensus, ConsensusChange, ConsensusChanges, Delta, EventRootBlock,
    EventRootBlocks, ScannedRange, ServiceCode, TimeGap, TimeGaps, VmOptions, WasmConfig,
    WholeBlock,
};
use psibase_client_plugin::{host, Error, Result};
use serde::{Deserialize, Deserializer};

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Range {
    pub gt: Option<u32>,
    pub lt: Option<u32>,
    pub le: Option<u32>,
    pub first: Option<u32>,
    pub last: Option<u32>,
}

const LISTED: &str = "previous blockNum time producer term commitNum eventMerkleRoot";

const ANNOUNCED: &str = "newConsensus { data { \
     ... on CftConsensus { cft: producers { name } } \
     ... on BftConsensus { bft: producers { name } } } \
     services { codeNum codeHash vmType vmVersion } \
     wasmConfig { numExecutionMemories vmOptions { max_mutable_global_bytes max_pages \
     max_table_elements max_stack_bytes } } }";

const SCANNED: &str = "scanned { first last hasOlder }";

fn arguments(given: &[(&str, Option<u32>)]) -> String {
    let said: Vec<String> = given
        .iter()
        .filter_map(|(name, value)| value.map(|value| format!("{name}: {value}")))
        .collect();
    if said.is_empty() {
        String::new()
    } else {
        format!("({})", said.join(", "))
    }
}

fn walk(before: Option<u32>, max_blocks: Option<u32>) -> String {
    arguments(&[("before", before), ("maxBlocks", max_blocks)])
}

fn hash<'de, D: Deserializer<'de>>(from: D) -> std::result::Result<Vec<u8>, D::Error> {
    let text = String::deserialize(from)?;
    psio::from_hex_array::<32>(&text)
        .map(|bytes| bytes.to_vec())
        .map_err(|_| serde::de::Error::custom(format!("not the hex text of 32 bytes: {text}")))
}

fn seconds<'de, D: Deserializer<'de>>(from: D) -> std::result::Result<u32, D::Error> {
    let text = String::deserialize(from)?;
    psio::time::time_ticks_of_text(&text, 0, 32, false)
        .map(|ticks| ticks as u32)
        .map_err(|_| serde::de::Error::custom(format!("not a time in whole seconds: {text}")))
}

fn count<'de, D: Deserializer<'de>>(from: D) -> std::result::Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Count {
        Number(u64),
        Text(String),
    }
    match Count::deserialize(from)? {
        Count::Number(number) => Ok(number),
        Count::Text(text) => text
            .parse()
            .map_err(|_| serde::de::Error::custom(format!("not a count: {text}"))),
    }
}

#[derive(Deserialize)]
struct Refusal {
    message: String,
}

#[derive(Deserialize)]
struct Answer<T> {
    data: Option<T>,
    #[serde(default)]
    errors: Vec<Refusal>,
}

fn data_of<'a, T: Deserialize<'a>>(answer: &'a [u8]) -> Result<T> {
    let answer: Answer<T> = serde_json::from_slice(answer)
        .map_err(|error| Error::new(format!("The explorer service's answer: {error}")))?;
    if let Some(refusal) = answer.errors.into_iter().next() {
        return Err(Error::new(refusal.message));
    }
    answer
        .data
        .ok_or_else(|| Error::new("The explorer service gave no answer."))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Header {
    #[serde(deserialize_with = "hash")]
    previous: Vec<u8>,
    block_num: u32,
    #[serde(deserialize_with = "seconds")]
    time: u32,
    producer: String,
    term: u32,
    commit_num: u32,
    #[serde(deserialize_with = "hash")]
    event_merkle_root: Vec<u8>,
}

fn listed(id: Vec<u8>, header: Header, size: u32, header_size: u32) -> Block {
    Block {
        id,
        block_num: header.block_num,
        previous: header.previous,
        time: header.time,
        producer: header.producer,
        term: header.term,
        commit_num: header.commit_num,
        event_merkle_root: header.event_merkle_root,
        size,
        header_size,
    }
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct Sides {
    cft: Option<Vec<Named>>,
    bft: Option<Vec<Named>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Code {
    code_num: String,
    #[serde(deserialize_with = "hash")]
    code_hash: Vec<u8>,
    vm_type: u32,
    vm_version: u32,
}

#[derive(Deserialize)]
struct Options {
    max_mutable_global_bytes: u32,
    max_pages: u32,
    max_table_elements: u32,
    max_stack_bytes: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    num_execution_memories: u32,
    vm_options: Options,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Announced {
    data: Sides,
    services: Vec<Code>,
    wasm_config: Config,
}

fn consensus(announced: Announced) -> Consensus {
    let bft = announced.data.bft.is_some();
    let producers = announced
        .data
        .bft
        .or(announced.data.cft)
        .unwrap_or_default();
    Consensus {
        bft,
        producers: producers
            .into_iter()
            .map(|producer| producer.name)
            .collect(),
        services: announced
            .services
            .into_iter()
            .map(|code| ServiceCode {
                code_num: code.code_num,
                code_hash: code.code_hash,
                vm_type: code.vm_type,
                vm_version: code.vm_version,
            })
            .collect(),
        wasm_config: WasmConfig {
            num_execution_memories: announced.wasm_config.num_execution_memories,
            vm_options: VmOptions {
                max_mutable_global_bytes: announced.wasm_config.vm_options.max_mutable_global_bytes,
                max_pages: announced.wasm_config.vm_options.max_pages,
                max_table_elements: announced.wasm_config.vm_options.max_table_elements,
                max_stack_bytes: announced.wasm_config.vm_options.max_stack_bytes,
            },
        },
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Scanned {
    first: u32,
    last: u32,
    has_older: bool,
}

fn scanned(range: Scanned) -> ScannedRange {
    ScannedRange {
        first: range.first,
        last: range.last,
        has_older: range.has_older,
    }
}

pub fn blocks_request(range: &Range) -> String {
    format!(
        "query {{ blocks{} {{ pageInfo {{ hasPreviousPage hasNextPage }} \
         edges {{ node {{ id header {{ {LISTED} }} size headerSize }} }} }} }}",
        arguments(&[
            ("gt", range.gt),
            ("lt", range.lt),
            ("le", range.le),
            ("first", range.first),
            ("last", range.last),
        ])
    )
}

pub fn blocks_in(answer: &[u8]) -> Result<BlockPage> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Node {
        #[serde(deserialize_with = "hash")]
        id: Vec<u8>,
        header: Header,
        size: u32,
        header_size: u32,
    }
    #[derive(Deserialize)]
    struct Edge {
        node: Node,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct PageInfo {
        has_previous_page: bool,
        has_next_page: bool,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Page {
        page_info: PageInfo,
        edges: Vec<Edge>,
    }
    #[derive(Deserialize)]
    struct Data {
        blocks: Option<Page>,
    }
    let data: Data = data_of(answer)?;
    let Some(page) = data.blocks else {
        return Err(Error::new("The explorer service gave no page."));
    };
    Ok(BlockPage {
        blocks: page
            .edges
            .into_iter()
            .map(|edge| {
                listed(
                    edge.node.id,
                    edge.node.header,
                    edge.node.size,
                    edge.node.header_size,
                )
            })
            .collect(),
        has_previous_page: page.page_info.has_previous_page,
        has_next_page: page.page_info.has_next_page,
    })
}

pub fn block_request(number: u32) -> String {
    format!(
        "query {{ block(blockNum: {number}) {{ id header {{ {LISTED} consensusState trxHash \
         previousDelta {{ id size }} {ANNOUNCED} }} size headerSize }} }}"
    )
}

pub fn block_in(answer: &[u8]) -> Result<Option<WholeBlock>> {
    #[derive(Deserialize)]
    struct Previous {
        #[serde(deserialize_with = "hash")]
        id: Vec<u8>,
        #[serde(deserialize_with = "count")]
        size: u64,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Whole {
        #[serde(flatten)]
        listed: Header,
        #[serde(deserialize_with = "hash")]
        consensus_state: Vec<u8>,
        #[serde(deserialize_with = "hash")]
        trx_hash: Vec<u8>,
        previous_delta: Option<Previous>,
        new_consensus: Option<Announced>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Node {
        #[serde(deserialize_with = "hash")]
        id: Vec<u8>,
        header: Whole,
        size: u32,
        header_size: u32,
    }
    #[derive(Deserialize)]
    struct Data {
        block: Option<Node>,
    }
    let data: Data = data_of(answer)?;
    Ok(data.block.map(|node| WholeBlock {
        block: listed(node.id, node.header.listed, node.size, node.header_size),
        consensus_state: node.header.consensus_state,
        trx_hash: node.header.trx_hash,
        previous_delta: node.header.previous_delta.map(|delta| Delta {
            id: delta.id,
            size: delta.size,
        }),
        new_consensus: node.header.new_consensus.map(consensus),
    }))
}

pub fn consensus_changes_request(before: Option<u32>, max_blocks: Option<u32>) -> String {
    format!(
        "query {{ consensusChanges{} {{ changes {{ blockNum id time producer term commitNum kind \
         previousTerm consensusState {ANNOUNCED} }} {SCANNED} }} }}",
        walk(before, max_blocks)
    )
}

pub fn consensus_changes_in(answer: &[u8]) -> Result<ConsensusChanges> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Change {
        block_num: u32,
        #[serde(deserialize_with = "hash")]
        id: Vec<u8>,
        #[serde(deserialize_with = "seconds")]
        time: u32,
        producer: String,
        term: u32,
        commit_num: u32,
        kind: String,
        previous_term: Option<u32>,
        #[serde(deserialize_with = "hash")]
        consensus_state: Vec<u8>,
        new_consensus: Option<Announced>,
    }
    #[derive(Deserialize)]
    struct Found {
        changes: Vec<Change>,
        scanned: Scanned,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        consensus_changes: Found,
    }
    let found = data_of::<Data>(answer)?.consensus_changes;
    Ok(ConsensusChanges {
        changes: found
            .changes
            .into_iter()
            .map(|change| ConsensusChange {
                block_num: change.block_num,
                id: change.id,
                time: change.time,
                producer: change.producer,
                term: change.term,
                commit_num: change.commit_num,
                kind: change.kind,
                previous_term: change.previous_term,
                consensus_state: change.consensus_state,
                new_consensus: change.new_consensus.map(consensus),
            })
            .collect(),
        scanned: scanned(found.scanned),
    })
}

pub fn time_gaps_request(before: Option<u32>, max_blocks: Option<u32>) -> String {
    format!(
        "query {{ timeGaps{} {{ gaps {{ blockNum time producer previousTime previousProducer \
         gapMs missedBlocks }} total usualIntervalMs longestMs {SCANNED} }} }}",
        walk(before, max_blocks)
    )
}

pub fn time_gaps_in(answer: &[u8]) -> Result<TimeGaps> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Gap {
        block_num: u32,
        #[serde(deserialize_with = "seconds")]
        time: u32,
        producer: String,
        #[serde(deserialize_with = "seconds")]
        previous_time: u32,
        previous_producer: String,
        gap_ms: u32,
        missed_blocks: u32,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Found {
        gaps: Vec<Gap>,
        total: u32,
        usual_interval_ms: u32,
        longest_ms: u32,
        scanned: Scanned,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        time_gaps: Found,
    }
    let found = data_of::<Data>(answer)?.time_gaps;
    Ok(TimeGaps {
        gaps: found
            .gaps
            .into_iter()
            .map(|gap| TimeGap {
                block_num: gap.block_num,
                time: gap.time,
                producer: gap.producer,
                previous_time: gap.previous_time,
                previous_producer: gap.previous_producer,
                gap_ms: gap.gap_ms,
                missed_blocks: gap.missed_blocks,
            })
            .collect(),
        total: found.total,
        usual_interval_ms: found.usual_interval_ms,
        longest_ms: found.longest_ms,
        scanned: scanned(found.scanned),
    })
}

pub fn merkle_event_blocks_request(before: Option<u32>, max_blocks: Option<u32>) -> String {
    format!(
        "query {{ merkleEventBlocks{} {{ blocks {{ blockNum id time producer eventMerkleRoot }} \
         {SCANNED} }} }}",
        walk(before, max_blocks)
    )
}

pub fn merkle_event_blocks_in(answer: &[u8]) -> Result<EventRootBlocks> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Found {
        blocks: Vec<Rooted>,
        scanned: Scanned,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Rooted {
        block_num: u32,
        #[serde(deserialize_with = "hash")]
        id: Vec<u8>,
        #[serde(deserialize_with = "seconds")]
        time: u32,
        producer: String,
        #[serde(deserialize_with = "hash")]
        event_merkle_root: Vec<u8>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        merkle_event_blocks: Found,
    }
    let found = data_of::<Data>(answer)?.merkle_event_blocks;
    Ok(EventRootBlocks {
        blocks: found
            .blocks
            .into_iter()
            .map(|block| EventRootBlock {
                block_num: block.block_num,
                id: block.id,
                time: block.time,
                producer: block.producer,
                event_merkle_root: block.event_merkle_root,
            })
            .collect(),
        scanned: scanned(found.scanned),
    })
}

async fn ask(text: String, at_least: u32) -> Result<Vec<u8>> {
    let read = if at_least == 0 {
        host::read(text).await?
    } else {
        host::read_at(text, at_least).await?
    };
    Ok(read.body)
}

pub async fn blocks(range: &Range, at_least: u32) -> Result<BlockPage> {
    blocks_in(&ask(blocks_request(range), at_least).await?)
}

pub async fn block(number: u32) -> Result<Option<WholeBlock>> {
    block_in(&ask(block_request(number), 0).await?)
}

pub async fn consensus_changes(
    before: Option<u32>,
    max_blocks: Option<u32>,
) -> Result<ConsensusChanges> {
    consensus_changes_in(&ask(consensus_changes_request(before, max_blocks), 0).await?)
}

pub async fn time_gaps(before: Option<u32>, max_blocks: Option<u32>) -> Result<TimeGaps> {
    time_gaps_in(&ask(time_gaps_request(before, max_blocks), 0).await?)
}

pub async fn merkle_event_blocks(
    before: Option<u32>,
    max_blocks: Option<u32>,
) -> Result<EventRootBlocks> {
    merkle_event_blocks_in(&ask(merkle_event_blocks_request(before, max_blocks), 0).await?)
}
