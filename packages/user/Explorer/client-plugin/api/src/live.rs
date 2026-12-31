//! What a query of Explorer's plugin selects from (`live(query)`,
//! `read(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest; its descriptions as text beside it,
//! `schema.graphql`). A view prepares its queries against it when it is
//! built, sends the prepared bytes and reads each answer with the reader
//! made for that query.
//!
//! ```graphql
//! type Query {
//!   recent: Recent!                                   # the newest blocks, kept current
//!   blocks(gt, lt, first, last): BlockPage            # a page of the block log
//!   block(blockNum: Int!): WholeBlock                 # one block's whole header
//!   consensusChanges(before, maxBlocks): ConsensusChanges
//!   timeGaps(before, maxBlocks): TimeGaps
//!   merkleEventBlocks(before, maxBlocks): EventRootBlocks
//! }
//! ```
//!
//! A number is a number and an id is its 32 bytes: nothing here is the
//! text of either. A time is seconds since 1970, as a block's header has
//! it. An account is the text of its number.
//!
//! `recent` is what a live query is for: it is answered again at each new
//! block. Every other field is read from the block log when its query is
//! opened, and says the log as of then.

use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// The most blocks `recent` holds.
pub const WINDOW: u32 = 720;

/// The most replaced blocks `recent` remembers.
pub const FORKS_KEPT: u32 = 100;

/// One block as a list shows it: what its header says, and its size.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Block {
    /// The block's id: 32 bytes.
    pub id: Vec<u8>,
    /// Its number.
    pub block_num: u32,
    /// The id of the block before it.
    pub previous: Vec<u8>,
    /// When it was produced: seconds since 1970.
    pub time: u32,
    /// The account that produced it.
    pub producer: String,
    /// The term it was produced in.
    pub term: u32,
    /// The newest block that was committed when it was produced.
    pub commit_num: u32,
    /// The root of the merkle events emitted in it: 32 bytes, all zero
    /// where none were.
    pub event_merkle_root: Vec<u8>,
    /// Bytes of the block as the node stores it.
    pub size: u32,
    /// How many of those bytes are the header.
    pub header_size: u32,
}

/// A block that was held at a height where another block is now.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct ForkBlock {
    /// The block's id: 32 bytes.
    pub id: Vec<u8>,
    /// The account that produced it.
    pub producer: String,
    /// When it was produced: seconds since 1970.
    pub time: u32,
}

/// One height at which the plugin held a block and the chain then had
/// another.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Fork {
    /// The height.
    pub block_num: u32,
    /// When the plugin saw the other block there: milliseconds since
    /// 1970, by this device's clock.
    pub seen_at: u64,
    /// The blocks that were held there and are not on the chain.
    pub abandoned: Vec<ForkBlock>,
    /// The block that is there now.
    pub adopted: ForkBlock,
}

/// The chain's newest blocks as the plugin holds them while a live query
/// is open.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Recent {
    /// The newest blocks, oldest first: at most 720.
    pub blocks: Vec<Block>,
    /// The block log has been read at least once.
    pub read: bool,
    /// Why the block log could not be read at the newest block the node
    /// said; empty: it was read. It is read again at the next block.
    pub failure: String,
    /// The heights at which a block that was held was replaced, newest
    /// first: at most 100, and only what this plugin saw since it began
    /// to watch, from the node it is connected to.
    pub forks: Vec<Fork>,
}

/// A page of the block log.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct BlockPage {
    /// The page's blocks, oldest first.
    pub blocks: Vec<Block>,
    /// The log has blocks before the first of these.
    pub has_previous_page: bool,
    /// The log has blocks after the last of these.
    pub has_next_page: bool,
}

/// The state delta of the block before, where a header names one.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Delta {
    /// The delta's id: 32 bytes.
    pub id: Vec<u8>,
    /// Its size in bytes.
    pub size: u64,
}

/// The code of a service that checks block signatures.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct ServiceCode {
    /// The service's account.
    pub code_num: String,
    /// The hash of its code: 32 bytes.
    pub code_hash: Vec<u8>,
    /// The kind of machine the code is for.
    pub vm_type: u32,
    /// That machine's version.
    pub vm_version: u32,
}

/// The chain's limits on service code.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct VmOptions {
    /// Bytes of mutable globals.
    pub max_mutable_global_bytes: u32,
    /// Linear memory, in 64 KiB pages.
    pub max_pages: u32,
    /// Table elements.
    pub max_table_elements: u32,
    /// The stack budget of a transaction, in bytes.
    pub max_stack_bytes: u32,
}

/// How services are run.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct WasmConfig {
    /// How many execution memories a node keeps.
    pub num_execution_memories: u32,
    /// The limits on service code.
    pub vm_options: VmOptions,
}

/// A consensus that a block's header announces.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct Consensus {
    /// The producers tolerate Byzantine faults (BFT); false: crash faults
    /// only (CFT).
    pub bft: bool,
    /// The producers' accounts.
    pub producers: Vec<String>,
    /// The services that check block signatures.
    pub services: Vec<ServiceCode>,
    /// How services are run.
    pub wasm_config: WasmConfig,
}

/// One block with its whole header.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct WholeBlock {
    /// What a list shows of it.
    pub block: Block,
    /// The hash of the consensus in force: 32 bytes.
    pub consensus_state: Vec<u8>,
    /// The hash of the block's transactions and what their subjective
    /// calls returned, with the hash of its proofs: 32 bytes.
    pub trx_hash: Vec<u8>,
    /// The state delta of the block before, where the header names one.
    pub previous_delta: Option<Delta>,
    /// The consensus the header announces, where it announces one.
    pub new_consensus: Option<Consensus>,
}

/// The blocks a walk back through the headers looked at.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct ScannedRange {
    /// The oldest block looked at.
    pub first: u32,
    /// The newest block looked at.
    pub last: u32,
    /// The block log has blocks before `first`.
    pub has_older: bool,
}

/// A block at which the consensus changed.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct ConsensusChange {
    /// The block's number.
    pub block_num: u32,
    /// Its id: 32 bytes.
    pub id: Vec<u8>,
    /// When it was produced: seconds since 1970.
    pub time: u32,
    /// The account that produced it.
    pub producer: String,
    /// The term it was produced in.
    pub term: u32,
    /// The newest block that was committed when it was produced.
    pub commit_num: u32,
    /// What changed, as the explorer service says it: a consensus was
    /// announced, one took over, or the term changed.
    pub kind: String,
    /// The term before, where the term changed.
    pub previous_term: Option<u32>,
    /// The hash of the consensus in force: 32 bytes.
    pub consensus_state: Vec<u8>,
    /// The consensus the header announces, where it announces one.
    pub new_consensus: Option<Consensus>,
}

/// The changes of consensus among the blocks a walk looked at.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct ConsensusChanges {
    /// The changes, newest first.
    pub changes: Vec<ConsensusChange>,
    /// The blocks looked at.
    pub scanned: ScannedRange,
}

/// A block that came later after the block before it than blocks usually do.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct TimeGap {
    /// The block's number.
    pub block_num: u32,
    /// When it was produced: seconds since 1970.
    pub time: u32,
    /// The account that produced it.
    pub producer: String,
    /// When the block before it was produced: seconds since 1970.
    pub previous_time: u32,
    /// The account that produced the block before it.
    pub previous_producer: String,
    /// The time between the two, in milliseconds.
    pub gap_ms: u32,
    /// How many blocks would have fit in it at the usual interval.
    pub missed_blocks: u32,
}

/// The gaps among the blocks a walk looked at.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct TimeGaps {
    /// The gaps, newest first; the longest ones if there were too many
    /// to list.
    pub gaps: Vec<TimeGap>,
    /// How many gaps there were.
    pub total: u32,
    /// The usual time between two blocks, in milliseconds.
    pub usual_interval_ms: u32,
    /// The longest gap, in milliseconds.
    pub longest_ms: u32,
    /// The blocks looked at.
    pub scanned: ScannedRange,
}

/// A block in which merkle events were emitted.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct EventRootBlock {
    /// The block's number.
    pub block_num: u32,
    /// Its id: 32 bytes.
    pub id: Vec<u8>,
    /// When it was produced: seconds since 1970.
    pub time: u32,
    /// The account that produced it.
    pub producer: String,
    /// The root of the merkle events emitted in it: 32 bytes.
    pub event_merkle_root: Vec<u8>,
}

/// The blocks with merkle events among the blocks a walk looked at.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
)]
pub struct EventRootBlocks {
    /// The blocks, newest first.
    pub blocks: Vec<EventRootBlock>,
    /// The blocks looked at.
    pub scanned: ScannedRange,
}
