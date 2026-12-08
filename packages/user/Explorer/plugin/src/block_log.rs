use serde::Deserialize;
use serde_json::Value;

use crate::bindings::explorer::plugin::types::{BlockHeader, BlockRange};
use crate::bindings::host::http::api::post_graphql_get_json;
use crate::errors::ErrorType;
use psibase_plugin::Error;

// Explorer shows block headers and nothing of a block's body
// (gofractally/psibase#2446): the explorer service has no query for a
// transaction, an action or a count of either, and neither has this plugin.

const HEADER_FIELDS: &str = "previous blockNum time producer term commitNum";

/// Fields for list views.
const BLOCK_SUMMARY_FIELDS: &str = "
    id
    header { previous blockNum time producer term commitNum eventMerkleRoot }
    size
    headerSize
";

/// A consensus announced by a header.
const CONSENSUS_FIELDS: &str = "
    data {
        ... on CftConsensus { cft: producers { name auth { service rawData } } }
        ... on BftConsensus { bft: producers { name auth { service rawData } } }
    }
    services { codeNum codeHash vmType vmVersion }
    wasmConfig {
        numExecutionMemories
        vmOptions {
            max_mutable_global_bytes
            max_pages
            max_table_elements
            max_stack_bytes
        }
    }
";

const SCANNED_FIELDS: &str = "scanned { first last hasOlder }";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeaderJson {
    previous: String,
    block_num: u32,
    time: String,
    producer: String,
    term: u32,
    commit_num: u32,
}

impl From<HeaderJson> for BlockHeader {
    fn from(header: HeaderJson) -> Self {
        BlockHeader {
            previous: header.previous,
            block_num: header.block_num,
            time: header.time,
            producer: header.producer,
            term: header.term,
            commit_num: header.commit_num,
        }
    }
}

fn query(graphql: &str) -> Result<Value, Error> {
    let json = post_graphql_get_json(graphql)?;
    let mut root: Value =
        serde_json::from_str(&json).map_err(|e| ErrorType::JsonError(e.to_string()))?;
    Ok(root["data"].take())
}

fn to_json(value: &Value) -> String {
    serde_json::to_string(value).unwrap()
}

fn non_null(value: Value) -> Option<Value> {
    (!value.is_null()).then_some(value)
}

fn parse_header(value: Value) -> Result<Option<BlockHeader>, Error> {
    let Some(value) = non_null(value) else {
        return Ok(None);
    };
    let header: HeaderJson =
        serde_json::from_value(value).map_err(|e| ErrorType::JsonError(e.to_string()))?;
    Ok(Some(header.into()))
}

fn range_args(range: BlockRange) -> String {
    let numbers = [
        ("gt", range.gt),
        ("ge", range.ge),
        ("lt", range.lt),
        ("le", range.le),
        ("first", range.first),
        ("last", range.last),
    ];
    let strings = [("before", range.before), ("after", range.after)];

    numbers
        .into_iter()
        .filter_map(|(name, value)| value.map(|v| format!("{name}: {v}")))
        .chain(strings.into_iter().filter_map(|(name, value)| {
            value
                .filter(|v| !v.is_empty())
                .map(|v| format!("{name}: {}", serde_json::to_string(&v).unwrap()))
        }))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The arguments of a query that walks back through headers.
fn scan_args(before: Option<u32>, max_blocks: Option<u32>) -> String {
    let args = [("before", before), ("maxBlocks", max_blocks)]
        .into_iter()
        .filter_map(|(name, value)| value.map(|v| format!("{name}: {v}")))
        .collect::<Vec<_>>()
        .join(", ");
    if args.is_empty() {
        args
    } else {
        format!("({args})")
    }
}

pub fn get_blocks(range: BlockRange) -> Result<String, Error> {
    let args = range_args(range);
    let data = query(&format!(
        "{{ blocks({args}) {{
            pageInfo {{ hasPreviousPage hasNextPage startCursor endCursor }}
            edges {{ cursor node {{ {BLOCK_SUMMARY_FIELDS} }} }}
        }} }}"
    ))?;
    Ok(to_json(&data["blocks"]))
}

pub fn get_block(block_num: u32) -> Result<Option<String>, Error> {
    let mut data = query(&format!(
        "{{ block(blockNum: {block_num}) {{
            id
            header {{
                previous
                blockNum
                time
                producer
                term
                commitNum
                consensusState
                trxHash
                eventMerkleRoot
                previousDelta {{ id size }}
                newConsensus {{ {CONSENSUS_FIELDS} }}
            }}
            size
            headerSize
        }} }}"
    ))?;
    Ok(non_null(data["block"].take()).map(|block| to_json(&block)))
}

pub fn get_block_header(block_num: u32) -> Result<Option<BlockHeader>, Error> {
    let mut data = query(&format!(
        "{{ block(blockNum: {block_num}) {{ header {{ {HEADER_FIELDS} }} }} }}"
    ))?;
    parse_header(data["block"]["header"].take())
}

pub fn get_head() -> Result<Option<BlockHeader>, Error> {
    let mut data = query(&format!("{{ head {{ {HEADER_FIELDS} }} }}"))?;
    parse_header(data["head"].take())
}

pub fn get_consensus_changes(
    before: Option<u32>,
    max_blocks: Option<u32>,
) -> Result<String, Error> {
    let args = scan_args(before, max_blocks);
    let data = query(&format!(
        "{{ consensusChanges{args} {{
            changes {{
                blockNum id time producer term commitNum kind previousTerm consensusState
                newConsensus {{ {CONSENSUS_FIELDS} }}
            }}
            {SCANNED_FIELDS}
        }} }}"
    ))?;
    Ok(to_json(&data["consensusChanges"]))
}

pub fn get_time_gaps(before: Option<u32>, max_blocks: Option<u32>) -> Result<String, Error> {
    let args = scan_args(before, max_blocks);
    let data = query(&format!(
        "{{ timeGaps{args} {{
            gaps {{ blockNum time producer previousTime previousProducer gapMs missedBlocks }}
            total usualIntervalMs longestMs
            {SCANNED_FIELDS}
        }} }}"
    ))?;
    Ok(to_json(&data["timeGaps"]))
}

pub fn get_merkle_event_blocks(
    before: Option<u32>,
    max_blocks: Option<u32>,
) -> Result<String, Error> {
    let args = scan_args(before, max_blocks);
    let data = query(&format!(
        "{{ merkleEventBlocks{args} {{
            blocks {{ blockNum id time producer eventMerkleRoot }}
            {SCANNED_FIELDS}
        }} }}"
    ))?;
    Ok(to_json(&data["merkleEventBlocks"]))
}

/// Whether the chain has the `merkle` service, which answers for a block's
/// merkle events and their proofs.
pub fn merkle_service_installed() -> Result<bool, Error> {
    let data = query("{ merkleServiceInstalled }")?;
    Ok(data["merkleServiceInstalled"].as_bool().unwrap_or(false))
}
