#![allow(non_snake_case)]

use crate::{
    AccountNumber, Action, BlockHeader, BlockHeaderAuthAccount, BlockInfo, BlockNum, Checksum256,
    Claim, DbId, DeltaSetRef, JointConsensus, MethodNumber, MicroSeconds,
};
use async_graphql::{InputObject, SimpleObject};

pub type NativeTable = u16;
pub type NativeIndex = u8;

/// Execution policy versions (`CodeRow::vmVersion`). A service keeps the
/// version it was deployed under until it is next deployed. Strict is the
/// WebAssembly deterministic profile; performance fuses relaxed SIMD
/// multiply-add. Both are deterministic on every engine.
pub const VM_VERSION_STRICT: u8 = 0;
pub const VM_VERSION_PERFORMANCE: u8 = 1;
/// Performance and the two tail-call instructions (doc/consensus/tail-calls.md).
pub const VM_VERSION_TAIL_CALLS: u8 = 2;
/// What genesis services get. SetCode stamps its own default on later
/// deployments that do not ask for a version.
pub const DEFAULT_VM_VERSION: u8 = VM_VERSION_PERFORMANCE;

pub const STATUS_TABLE: NativeTable = 1;
pub const CODE_TABLE: NativeTable = 2;
pub const CODE_BY_HASH_TABLE: NativeTable = 3;
// pub const DATABASE_STATUS_TABLE: NativeTable = 4;
pub const TRANSACTION_WASM_CONFIG_TABLE: NativeTable = 5;
pub const PROOF_WASM_CONFIG_TABLE: NativeTable = 6; // Also for first auth
pub const CONFIG_TABLE: NativeTable = 7;
pub const NOTIFY_TABLE: NativeTable = 8;
pub const BLOCK_DATA_TABLE: NativeTable = 9;
pub const CONSENSUS_CHANGE_TABLE: NativeTable = 10;
pub const SNAPSHOT_TABLE: NativeTable = 11;
pub const SCHEDULED_SNAPSHOT_TABLE: NativeTable = 12;
pub const LOG_TRUNCATE_TABLE: NativeTable = 13;
pub const SOCKET_TABLE: NativeTable = 14;
pub const RUN_TABLE: NativeTable = 15;
pub const ENV_TABLE: NativeTable = 16;
pub const HOST_CONFIG_TABLE: NativeTable = 17;
pub const PENDING_SHUTDOWN_TABLE: NativeTable = 18;
pub const TIMER_TABLE: NativeTable = 19;
pub const USAGE_TABLE: NativeTable = 20;
pub const USAGE_CONFIG_TABLE: NativeTable = 21;
pub const SOCKET_IDENTITY_TABLE: NativeTable = 22;
pub const RUN_ORIGIN_TABLE: NativeTable = 23;
/// [`IndexConfigRow`]: objective, in the `native` database.
pub const INDEX_CONFIG_TABLE: NativeTable = 24;

/// [`DeltaCommitRow`]: objective, in the `native` database
/// (doc/consensus/delta-set-attestation.md, C3).
pub const DELTA_COMMIT_TABLE: NativeTable = 25;
/// [`DeltaAttestRow`]: objective, in the `native` database.
pub const DELTA_ATTEST_TABLE: NativeTable = 26;
/// [`AdminSocketRow`]: subjective, a message in `nativeSession`.
pub const ADMIN_SOCKET_TABLE: NativeTable = 27;
/// [`LocalBuildRow`]: subjective, in `nativeSubjective`; the node's own.
pub const LOCAL_BUILD_TABLE: NativeTable = 28;
/// [`MarkedOutletRow`]: subjective, in `nativeSubjective`; x-notify's.
pub const MARKED_OUTLET_TABLE: NativeTable = 29;

/// The record of recent blocks ([`RecentBlockRow`]): the node's alone.
pub const RECENT_BLOCK_TABLE: NativeTable = 30;

// (31 is the number of no table: no code is bound to a name shorter than
// its hash, doc/consensus/claims-build.md, H.4.)

/// The limit for a transaction's proofs and the charge for making verify
/// code ready ([`ClaimGasRow`]): objective, in the `native` database; one
/// row, which a service writes.
pub const CLAIM_GAS_TABLE: NativeTable = 32;

/// Of the last block that had merkle events: its event root
/// ([`EventRootRow`], index 0) and, from the end of the block after it, both
/// its roots ([`ProvenRootsRow`], index 1). Objective, in the `native`
/// database; one row each, the node's alone.
pub const EVENT_ROOT_TABLE: NativeTable = 33;

/// The further code entries of accounts ([`CodeEntriesRow`]): objective,
/// in the `native` database; one row an account, beside its code row,
/// which a service writes (`setcode`) and the node holds to its canonical
/// form ([`CodeEntriesRow::canonical`]).
pub const CODE_ENTRY_TABLE: NativeTable = 34;

pub const NATIVE_TABLE_PRIMARY_INDEX: NativeIndex = 0;

pub fn event_root_key() -> (NativeTable, NativeIndex) {
    (EVENT_ROOT_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}

/// The event root (`psibase_provable::Ordered::Events`) of the last block
/// that had merkle events. The node puts it at the end of such a block, so
/// the next block reads it from its start on. If `blockNum` is not the
/// head's, the head had no event and its event root is 20 zero bytes.
/// Proven by the `merkleRoot` of header `blockNum + 1`. 24 bytes packed.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct EventRootRow {
    pub blockNum: BlockNum,
    pub eventRoot: [u8; 20],
}
impl EventRootRow {
    pub const DB: DbId = DbId::Native;
}

pub fn proven_roots_key() -> (NativeTable, NativeIndex) {
    (EVENT_ROOT_TABLE, 1)
}

/// Both parts of the `merkleRoot` of header `blockNum + 1`
/// (`psibase_provable::merkle_root`), where block `blockNum` had merkle
/// events: what a proof of one of them needs besides the event tree. The
/// node puts it at the end of block `blockNum + 1`, so a service that keeps
/// it for later reads it in the block after that. 44 bytes packed.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct ProvenRootsRow {
    pub blockNum: BlockNum,
    pub stateRoot: [u8; 20],
    pub eventRoot: [u8; 20],
}
impl ProvenRootsRow {
    pub const DB: DbId = DbId::Native;
}

/// The key of the row of one slot of the record of recent blocks: the
/// table (2 bytes), the index (1 byte), the slot (1 byte).
pub fn recent_block_key(slot: u8) -> (NativeTable, NativeIndex, u8) {
    (RECENT_BLOCK_TABLE, NATIVE_TABLE_PRIMARY_INDEX, slot)
}

/// The record of recent blocks (`doc/consensus/claims-build.md`, 2.2): the
/// id of the block a transaction names with `Tapos::refBlockIndex`, by
/// slot. A block that becomes the head is written to each slot its number
/// writes ([`crate::recent_block_slots`]), where the status row is written
/// at the end of the block. Written by the node, never by a service, and
/// never removed. 33 bytes packed.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct RecentBlockRow {
    pub slot: u8,
    pub blockId: Checksum256,
}

impl RecentBlockRow {
    pub const DB: crate::DbId = crate::DbId::Native;

    pub fn key(&self) -> (NativeTable, NativeIndex, u8) {
        recent_block_key(self.slot)
    }

    /// Whether the block this row's id names is one that writes the row's
    /// slot. An id begins with its block's number, most significant byte
    /// first; no block has a number under the chain's first.
    pub fn block_writes_its_slot(&self) -> bool {
        let num = u32::from_be_bytes([
            self.blockId[0],
            self.blockId[1],
            self.blockId[2],
            self.blockId[3],
        ]);
        let (recent, old) = crate::recent_block_slots(num);
        num >= crate::FIRST_BLOCK && (self.slot == recent || old == Some(self.slot))
    }
}

/// The one key of the table of the claim gas record: the table (2 bytes)
/// and the index (1 byte): 3 bytes.
pub fn claim_gas_key() -> (NativeTable, NativeIndex) {
    (CLAIM_GAS_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}

/// The claim gas record (`doc/consensus/claims.md`, section 7;
/// `claims-build.md`, 4.2): the chain's limit for the proofs of one
/// transaction and its charge for making one verify code ready, the pair
/// that was in force before, and the number of the block that changed it
/// ([`crate::claim_gas::Record`]). One row of the `native` database, table
/// [`CLAIM_GAS_TABLE`] (32), key [`claim_gas_key`]. 36 bytes packed.
///
/// Absent: [`ClaimGasRow::default`], the record of a chain that never set
/// a pair ([`crate::claim_gas::DEFAULT_RECORD`]). A service with a write
/// handle to `native` writes it; the node holds each put to the record's
/// rule ([`crate::claim_gas::written`]), whoever makes it, and the row is
/// never removed.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct ClaimGasRow {
    /// The pair in force.
    pub limit: u64,
    pub setup: u64,
    /// The pair before it: what a transaction is held to that names a
    /// block before `changeBlock`.
    pub previousLimit: u64,
    pub previousSetup: u64,
    /// The block in which the pair changed; 0 where it never did.
    pub changeBlock: BlockNum,
}

impl ClaimGasRow {
    pub const DB: DbId = DbId::Native;

    pub fn key(&self) -> (NativeTable, NativeIndex) {
        claim_gas_key()
    }

    /// The row of a record.
    pub fn of_record(record: &crate::claim_gas::Record) -> Self {
        ClaimGasRow {
            limit: record.current.limit,
            setup: record.current.setup,
            previousLimit: record.previous.limit,
            previousSetup: record.previous.setup,
            changeBlock: record.change_block,
        }
    }

    /// The record the row holds.
    pub fn record(&self) -> crate::claim_gas::Record {
        use crate::claim_gas::{Pair, Record};
        Record {
            current: Pair {
                limit: self.limit,
                setup: self.setup,
            },
            previous: Pair {
                limit: self.previousLimit,
                setup: self.previousSetup,
            },
            change_block: self.changeBlock,
        }
    }
}

impl Default for ClaimGasRow {
    fn default() -> Self {
        ClaimGasRow::of_record(&crate::claim_gas::DEFAULT_RECORD)
    }
}

/// The key of a producer's commit to the delta set at a checkpoint: the
/// table (2 bytes), the index (1 byte), the checkpoint (4 bytes) and the
/// producer (8 bytes), every number big-endian as keys are: 15 bytes. The
/// rows of one checkpoint are together, in the order of the producers'
/// numbers, and the checkpoints are in order.
pub fn delta_commit_key(
    through: BlockNum,
    producer: AccountNumber,
) -> (NativeTable, NativeIndex, BlockNum, AccountNumber) {
    (
        DELTA_COMMIT_TABLE,
        NATIVE_TABLE_PRIMARY_INDEX,
        through,
        producer,
    )
}

/// What every key of a commit begins with (3 bytes).
pub fn delta_commit_prefix() -> (NativeTable, NativeIndex) {
    (DELTA_COMMIT_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}

pub fn delta_attest_key() -> (NativeTable, NativeIndex) {
    (DELTA_ATTEST_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}

/// A commit a block included (`Block::deltaCommits`), without its proof:
/// what a reveal is counted against. Written by the node when it applies
/// the block, never by a service; removed by the block that reveals a set
/// at or after `through`.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct DeltaCommitRow {
    pub producer: AccountNumber,
    pub through: BlockNum,
    pub commit: Checksum256,
}

/// Blocks `first` to `last`, each of which left a change of the producers
/// pending (the state after it has `consensus.next`).
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct ProducerChangeBlocks {
    pub first: BlockNum,
    pub last: BlockNum,
}

/// What the chain knows of attested delta sets besides the commits: the
/// set revealed last and the block that revealed it, the set attested
/// last (C8) and the block that revealed that one, and the blocks that
/// are within a change of the producers (C9: no commit for such a block
/// is valid). Written by the node, never by a service. Absent until a
/// block is within a change or reveals a set.
///
/// `attested` follows `revealed` in the first block whose `commitNum`,
/// as the node sets it when it starts the block, is at least
/// `revealedAt`: so the state of any block names the newest set that is
/// attested in that block's chain, at most one block late.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct DeltaAttestRow {
    pub revealed: Option<DeltaSetRef>,
    /// The block whose header revealed `revealed` (0 with none).
    pub revealedAt: BlockNum,
    pub attested: Option<DeltaSetRef>,
    /// The block whose header revealed `attested` (0 with none).
    pub attestedAt: BlockNum,
    /// In order, none touching the next. Those that end at or before a
    /// revealed checkpoint are dropped by the block that reveals it.
    pub changes: Vec<ProducerChangeBlocks>,
}

pub fn status_key() -> (NativeTable, NativeIndex) {
    (STATUS_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct StatusRow {
    pub chainId: Checksum256,
    pub current: BlockHeader,
    pub head: Option<BlockInfo>,
    pub consensus: JointConsensus,
    /// The chain's debug status, the node's copy of the genesis record's
    /// (`GenesisActionData::debug`). Absent is false. A write that changes
    /// it is refused.
    pub debug: Option<bool>,
}

impl StatusRow {
    /// Whether this is a debug chain: its services may import
    /// `writeConsole`.
    pub fn is_debug(&self) -> bool {
        self.debug == Some(true)
    }

    pub const DB: DbId = DbId::Native;

    pub fn key(&self) -> (NativeTable, NativeIndex) {
        status_key()
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ConfigRow {
    #[psio(default = 128)]
    pub maxKeySize: u32,
    #[psio(default = 8388608)]
    pub maxValueSize: u32,
    /// The most bytes of transactions a block may hold.
    #[psio(default = 4194304)]
    pub maxBlockSize: u32,
    /// The most UI events a block may emit.
    #[psio(default = 8192)]
    pub maxUiEvents: u32,
    /// The most history events a block may emit.
    #[psio(default = 57344)]
    pub maxHistoryEvents: u32,
    /// How many calls may be open below the action the node started, one
    /// inside another (gofractally/psibase#2409): the depth of the chain,
    /// not the number of calls. Counted in one top-level execution: a
    /// transaction, and equally a callback, a verification, a query or a
    /// trial run. At most [`ConfigRow::CALL_DEPTH_CEILING`].
    ///
    /// This and the next are optional members at the end of the row, which
    /// is how the encoding takes a member a stored row may not have: absent
    /// means the default, and a row that sets neither is the bytes it
    /// always was. Read them through [`ConfigRow::call_depth_limit`] and
    /// [`ConfigRow::services_limit`].
    pub maxCallDepth: Option<u32>,
    /// How many distinct services a transaction may call: the count is
    /// defined in doc/consensus/service-count.md.
    pub maxServicesPerTransaction: Option<u32>,
}

/// What the writes of one execution added to and removed from the billed
/// databases, in billed bytes ([`storage_cost`]): what the native
/// function `kvGetStorageUsage` returns, as its 32 bytes (four u64, little
/// endian, in this order). Defined in doc/consensus/storage-billing.md.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct StorageUsage {
    pub objectiveAdded: u64,
    pub objectiveRemoved: u64,
    pub writeOnlyAdded: u64,
    pub writeOnlyRemoved: u64,
}

/// The three integers of [`storage_cost`]. They are fixed in code: no row of
/// a chain holds them and no action changes them
/// (doc/consensus/storage-billing.md).
pub const STORAGE_COST_BASE: u64 = 12;
pub const STORAGE_COST_DIVISOR: u64 = 256;
pub const STORAGE_COST_CAP: u64 = 136;
/// The last `n` of the curve: the largest for which
/// `STORAGE_COST_BASE + n * n / STORAGE_COST_DIVISOR` is under
/// `STORAGE_COST_CAP`. It follows from the three; the test beside
/// [`storage_cost`] holds it to them.
pub const STORAGE_COST_LAST_OF_CURVE: u64 = 178;

/// What a stored row is counted as (gofractally/psibase#2509,
/// doc/consensus/storage-billing.md): with `n = key_len + value_len`,
///
/// ```text
/// n + 12 + floor(n * n / 256)    for n <= 178
/// n + 136                        for n >= 179
/// ```
///
/// which is `n + min(136, 12 + floor(n * n / 256))` without the square of a
/// large `n`. `key_len` is the length of the WHOLE stored key: what a
/// service passes with the prefix of the handle it writes through, which
/// for a table of a service is the service's account and the table's
/// number.
///
/// This is the one function: the node calls it for every write it counts
/// (`kvPut`, `kvRemove`), and a service that wants to know what a row will
/// be counted as calls it too. A new row adds `storage_cost(new)`, a row
/// that is replaced the difference of the two, a row that is removed takes
/// off `storage_cost(old)`.
///
/// A sum that does not fit 64 bits stays at `u64::MAX`, for the two
/// lengths and for `n + 136`. No write reaches that: the node refuses a
/// key over `maxKeySize` (at most 128) and a value over `maxValueSize` (at
/// most 15 MiB) before it counts.
pub const fn storage_cost(key_len: u64, value_len: u64) -> u64 {
    let n = key_len.saturating_add(value_len);
    if n <= STORAGE_COST_LAST_OF_CURVE {
        n + STORAGE_COST_BASE + n * n / STORAGE_COST_DIVISOR
    } else {
        n.saturating_add(STORAGE_COST_CAP)
    }
}

impl ConfigRow {
    pub const DB: DbId = DbId::Native;
    /// The deepest `maxCallDepth` whose trace still has an encoding: a
    /// trace nests one ActionTrace for each open call, four levels of the
    /// encoding each, and the encoding has 64 levels (psio `MAX_DEPTH`).
    /// With the action the node started that is 15 ActionTraces; the test
    /// `deepest_trace_packs` builds it.
    pub const CALL_DEPTH_CEILING: u32 = 14;
    /// The least it may be: what the transaction that sets it again needs.
    pub const CALL_DEPTH_FLOOR: u32 = 8;
    pub const SERVICES_PER_TRANSACTION_FLOOR: u32 = 16;
    /// The most it may be: what every node can give memory to
    /// ([`WasmConfigRow::EXECUTION_MEMORY_SLOTS`]). Also the limit of the
    /// node's own transaction at the start of a block.
    pub const SERVICES_PER_TRANSACTION_CEILING: u32 = 64;
    pub const DEFAULT_SERVICES_PER_TRANSACTION: u32 = 32;

    /// Why the two limits on calls are not ones a chain may have: checked
    /// by the node whenever the row is written, whoever writes it. C++
    /// `ConfigRow::callLimitsError`.
    pub fn call_limits_error(&self) -> Option<&'static str> {
        if self.call_depth_limit() < Self::CALL_DEPTH_FLOOR {
            Some("maxCallDepth too small for the transaction that sets it")
        } else if self.call_depth_limit() > Self::CALL_DEPTH_CEILING {
            Some("maxCallDepth too big for a trace to be encoded")
        } else if self.services_limit() < Self::SERVICES_PER_TRANSACTION_FLOOR {
            Some("maxServicesPerTransaction too small for the transaction that sets it")
        } else if self.services_limit() > Self::SERVICES_PER_TRANSACTION_CEILING {
            Some("maxServicesPerTransaction too big")
        } else {
            None
        }
    }

    pub fn call_depth_limit(&self) -> u32 {
        self.maxCallDepth.unwrap_or(Self::CALL_DEPTH_CEILING)
    }

    pub fn services_limit(&self) -> u32 {
        self.maxServicesPerTransaction
            .unwrap_or(Self::DEFAULT_SERVICES_PER_TRANSACTION)
    }

    pub fn key(&self) -> (NativeTable, NativeIndex) {
        (CONFIG_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct VMOptions {
    #[psio(default = 1024)]
    pub max_mutable_global_bytes: u32,
    #[psio(default = 512)]
    pub max_pages: u32,
    #[psio(default = 8192)]
    pub max_table_elements: u32,
    #[psio(default = 1048576)]
    pub max_stack_bytes: u32,
    #[psio(default = 8388608)]
    pub max_module_bytes: u32,
    #[psio(default = 4096)]
    pub max_type_section_elements: u32,
    #[psio(default = 256)]
    pub max_import_section_elements: u32,
    #[psio(default = 20000)]
    pub max_function_section_elements: u32,
    #[psio(default = 1)]
    pub max_table_section_elements: u32,
    #[psio(default = 1)]
    pub max_memory_section_elements: u32,
    #[psio(default = 1024)]
    pub max_global_section_elements: u32,
    #[psio(default = 256)]
    pub max_export_section_elements: u32,
    #[psio(default = 256)]
    pub max_element_section_elements: u32,
    #[psio(default = 16384)]
    pub max_data_section_elements: u32,
    #[psio(default = 65536)]
    pub max_element_segment_elements: u32,
    #[psio(default = 8388608)]
    pub max_data_segment_bytes: u32,
    #[psio(default = 1024)]
    pub max_symbol_bytes: u32,
    #[psio(default = 100000)]
    pub max_type_size: u32,
    #[psio(default = 64)]
    pub max_function_params: u32,
    #[psio(default = 16)]
    pub max_function_results: u32,
    #[psio(default = 2048)]
    pub max_function_locals: u32,
    #[psio(default = 65536)]
    pub max_func_local_bytes: u32,
    #[psio(default = 1048576)]
    pub max_code_bytes: u32,
    #[psio(default = 4096)]
    pub max_br_table_elements: u32,
    #[psio(default = 1024)]
    pub max_nested_structures: u32,
    #[psio(default = 16)]
    pub max_block_params: u32,
    #[psio(default = 524288)]
    pub max_branch_local_pairs: u32,
    #[psio(default = 4194304)]
    pub max_module_branch_local_pairs: u32,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct WasmConfigRow {
    #[psio(default = 32)]
    pub numExecutionMemories: u32,
    pub vmOptions: VMOptions,
}

impl WasmConfigRow {
    pub const DB: DbId = DbId::Native;
    /// The range `numExecutionMemories` may have, checked by the node
    /// whenever the row is written, whoever writes it (C++
    /// `WasmConfigRow::executionMemoriesError`).
    pub const MIN_EXECUTION_MEMORIES: u32 = 1;
    pub const MAX_EXECUTION_MEMORIES: u32 = 64;
    /// The services one execution context can have running at once: an
    /// execution's own and those of calls in another run mode inside it,
    /// each at its largest (C++ `WasmConfigRow::executionMemorySlots`,
    /// which has the arithmetic of the address space).
    pub const EXECUTION_MEMORY_SLOTS: u32 =
        ConfigRow::SERVICES_PER_TRANSACTION_CEILING + Self::MAX_EXECUTION_MEMORIES;

    pub fn execution_memories_error(&self) -> Option<&'static str> {
        if self.numExecutionMemories < Self::MIN_EXECUTION_MEMORIES {
            Some("numExecutionMemories too small for a service to run")
        } else if self.numExecutionMemories > Self::MAX_EXECUTION_MEMORIES {
            Some("numExecutionMemories too big")
        } else {
            None
        }
    }
    pub fn key(table: NativeTable) -> (NativeTable, NativeIndex) {
        (table, NATIVE_TABLE_PRIMARY_INDEX)
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct CodeRow {
    pub codeNum: AccountNumber,
    pub flags: u64,

    pub codeHash: Checksum256,
    pub vmType: u8,
    pub vmVersion: u8,
}

impl CodeRow {
    pub const DB: DbId = DbId::Native;
    pub const IS_PRIVILEGED: u64 = 1u64 << 0;
    pub const IS_VERIFY: u64 = 1u64 << 1;
    /// The service may be named in the call that changes the run mode to
    /// subjective mode (`runModeRpc`); see C++ `CodeRow::allowSubjectiveMode`
    /// (gofractally/psibase#2416). Only that call is gated: a service
    /// reached by a plain call from inside it runs in the mode whatever
    /// its flags.
    pub const ALLOW_SUBJECTIVE_MODE: u64 = 1u64 << 2;
    /// The service may be named in the call that changes the run mode to
    /// callback mode (`runModeCallback`).
    pub const ALLOW_CALLBACK_MODE: u64 = 1u64 << 3;
    /// An index service that cannot fail (events.md PB-E12; index threads
    /// prototype, `rust/node/psinode-native/INDEX-THREADS.md`): its index
    /// requests run without a limit and are never in the record of failed
    /// events. Read
    /// by the node from the row; not a flag the service's code is given.
    pub const INDEX_CANNOT_FAIL: u64 = 1u64 << 4;
    pub const IS_REPLACEMENT: u64 = 1u64 << 32;
    pub fn key(&self) -> (NativeTable, NativeIndex, AccountNumber) {
        (CODE_TABLE, NATIVE_TABLE_PRIMARY_INDEX, self.codeNum)
    }
}

/// The kind of the entry that names the folder of an app's pages and
/// plugins ([`CodeEntry::kind`]). The node gives no kind any meaning: it
/// stores the hashes and never opens, runs or judges what they name.
pub const SITE_KIND: u8 = 1;

/// One further code entry of an account: something of the kind `kind`
/// whose hash is `hash`. Kind 0 is no entry's kind: it stands for the
/// account's own program, which is in its code row ([`CodeRow`]).
///
/// AN ENTRY PACKS TO AT MOST 255 BYTES, now and with whatever members
/// follow these: that is stated here (the cap), not left to follow from
/// the members, because it is what makes the size before each entry's
/// fixed part ONE byte. An entry is 34 bytes today (that byte, the kind,
/// the hash). With the cap stated, a member more does not widen that
/// size: it stays one byte, and an entry such a member takes past 255
/// bytes is refused where it is packed and where it is read. Only a
/// change of the stated cap itself to more than 255 widens the size (to 2
/// bytes, or to 4), and that changes every stored row: a hard fork.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[pssz(max_dynamic_data = 255)]
pub struct CodeEntry {
    pub kind: u8,
    pub hash: Checksum256,
}

/// The further code entries of one account (gofractally/psibase#3374): one
/// row of the `native` database, table [`CODE_ENTRY_TABLE`] (34), key
/// [`code_entries_key`], beside the account's code row. Written by a
/// service with a write handle to `native` (`setcode`); the node holds
/// every put to the canonical form, whoever makes it
/// ([`CodeEntriesRow::canonical`]). An account with no entry has no row.
/// A row of one entry packs to 54 bytes and each entry more is 38 bytes
/// more, so a row is at most [`CodeEntriesRow::MAX_PACKED`] bytes.
///
/// THE FORM IS OPEN AND THE CHECK IS CLOSED: the row and its entries are
/// packed so that a later member can follow the ones here (an entry has
/// room to grow to 255 bytes, [`CodeEntry`]), and the check refuses a row
/// that carries a member this node does not know, so a later member is a
/// change of the rule made on purpose, never bytes that pass.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct CodeEntriesRow {
    pub account: AccountNumber,
    pub entries: Vec<CodeEntry>,
}

/// Why bytes under a key are not a row of [`CODE_ENTRY_TABLE`]
/// ([`CodeEntriesRow::canonical`]): one rule each. THE ORDER THEY ARE
/// LOOKED AT, which decides the answer for bytes that break more than
/// one: the format; the key; the account; that there is an entry; and
/// then ENTRY BY ENTRY, in the row's order, of each entry its kind 0, its
/// hash of zeros, and its kind against the entry's before it. So a row of
/// an account whose primary is 0 is refused for the account whatever its
/// entries, and under another key than its own for the key. And the first
/// entry that breaks a rule gives the answer, by the first rule it breaks:
/// the kinds 2, 1, 0 are "kinds do not strictly rise" (the second entry),
/// not "kind 0" (the third).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotCodeEntries {
    /// The bytes are not exactly the packing of a row: they do not read
    /// as one, or they hold a byte that packing the row would not write.
    Format,
    /// The key is not the key of the row's account.
    Key,
    /// The row is of an account whose primary is 0, which is no account:
    /// account 0, or one of the numbers 1 to 255.
    NoAccount,
    /// The row has no entry: an account with no entry has no row.
    NoEntry,
    /// An entry has kind 0.
    KindZero,
    /// An entry's hash is 32 zero bytes.
    ZeroHash,
    /// An entry's kind is not above the kind of the entry before it.
    KindsNotRising,
}

impl std::fmt::Display for NotCodeEntries {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            NotCodeEntries::Format => "CodeEntriesRow has invalid format",
            NotCodeEntries::Key => "CodeEntriesRow has incorrect key",
            NotCodeEntries::NoAccount => {
                "CodeEntriesRow is of an account whose primary is 0, which is no account"
            }
            NotCodeEntries::NoEntry => {
                "CodeEntriesRow has no entry: an account with no entry has no row"
            }
            NotCodeEntries::KindZero => {
                "CodeEntriesRow has an entry of kind 0: an account's own program is in its code row"
            }
            NotCodeEntries::ZeroHash => "CodeEntriesRow has an entry whose hash is all zeros",
            NotCodeEntries::KindsNotRising => "CodeEntriesRow's kinds do not strictly rise",
        })
    }
}

impl std::error::Error for NotCodeEntries {}

impl CodeEntriesRow {
    pub const DB: DbId = DbId::Native;

    /// The most bytes a row in canonical form packs to: 16 bytes and 38
    /// for each of 255 entries, one of every kind there is.
    pub const MAX_PACKED: usize = 16 + 38 * 255;

    pub fn key(&self) -> (NativeTable, NativeIndex, AccountNumber) {
        code_entries_key(self.account)
    }

    /// The hash of the row's entry of the kind `kind`, if it has one. Of a
    /// row in canonical form: the kinds rise, so it is found by halving.
    /// Of any other row the answer is not defined. The members are public,
    /// so a row made by writing its members out has passed no check: only
    /// what [`Self::canonical`] returned is known to be in that form.
    pub fn entry(&self, kind: u8) -> Option<&Checksum256> {
        self.entries
            .binary_search_by_key(&kind, |entry| entry.kind)
            .ok()
            .map(|at| &self.entries[at])
            .map(|entry| &entry.hash)
    }

    /// THE CANONICAL FORM of a row of [`CODE_ENTRY_TABLE`]: the row that
    /// `value` under `key` is, or the first rule it breaks. The one check:
    /// the node makes it at every put of a row of the table, the service
    /// that writes the rows makes it of what it reads and of what it puts,
    /// and the tests call it.
    ///
    /// 1. `value` is exactly the packing of a row ([`crate::exact_pssz`]):
    ///    nothing the type does not have, and no byte too many.
    /// 2. `key` is the key of the row's account ([`code_entries_key`]).
    /// 3. The account's primary is not 0 ([`AccountNumber::base`]: the
    ///    number with its last byte made zero). An account whose primary
    ///    is 0 is no account, and it has no row. That is account 0 (the
    ///    sender of what a node runs by itself) and the numbers 1 to 255,
    ///    which would be its numbered accounts: no name spells one, and
    ///    for each of them "the sender is the account's primary" would
    ///    be asked of account 0.
    /// 4. The row has at least one entry. An account with no entry has no
    ///    row: whoever removes the last entry removes the row.
    /// 5. No entry has kind 0, and none a hash of 32 zero bytes.
    /// 6. The kinds strictly rise: one entry a kind, in one order.
    ///
    /// So a row has at most 255 entries, and an account's entries have
    /// exactly one row of bytes. Bytes longer than the longest row
    /// ([`Self::MAX_PACKED`]) are not looked into: they are refused for
    /// their format before anything is decoded (a decoder sets room aside
    /// by what the bytes say).
    pub fn canonical(key: &[u8], value: &[u8]) -> Result<CodeEntriesRow, NotCodeEntries> {
        if value.len() > Self::MAX_PACKED {
            return Err(NotCodeEntries::Format);
        }
        let row: CodeEntriesRow = crate::exact_pssz(value).map_err(|_| NotCodeEntries::Format)?;
        if key != psio::to_key(&code_entries_key(row.account)).as_slice() {
            return Err(NotCodeEntries::Key);
        }
        if row.account.base().value == 0 {
            return Err(NotCodeEntries::NoAccount);
        }
        if row.entries.is_empty() {
            return Err(NotCodeEntries::NoEntry);
        }
        let mut before = 0u8;
        for entry in &row.entries {
            if entry.kind == 0 {
                return Err(NotCodeEntries::KindZero);
            }
            if entry.hash == [0u8; 32] {
                return Err(NotCodeEntries::ZeroHash);
            }
            if entry.kind <= before {
                return Err(NotCodeEntries::KindsNotRising);
            }
            before = entry.kind;
        }
        Ok(row)
    }
}

/// where code is actually stored, duplicate services are reused
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct CodeByHashRow {
    /// SHA-256 of `code`, the COMPRESSED bytes
    pub codeHash: Checksum256,
    pub vmType: u8,
    pub vmVersion: u8,
    /// What `code` inflates to, in bytes, as whoever stored it stated.
    /// The node checks it when the row is written
    /// (doc/consensus/claims.md, section 5).
    pub inflatedSize: u32,

    /// The module, compressed: one Brotli stream
    pub code: Vec<u8>,
}

impl CodeByHashRow {
    pub const DB: DbId = DbId::Native;

    /// The row of `code`, which is a module already compressed and
    /// inflates to `inflated_size` bytes. Nothing is checked here: the
    /// node checks the row when it is written.
    pub fn of_code(code: Vec<u8>, inflated_size: u32, vm_type: u8, vm_version: u8) -> Self {
        CodeByHashRow {
            codeHash: crate::sha256(&code),
            vmType: vm_type,
            vmVersion: vm_version,
            inflatedSize: inflated_size,
            code,
        }
    }

    /// The row of a module that is compressed here, quickly
    /// ([`crate::compress_code_quick`]): for NATIVE code, a test's service
    /// or a service of the node's own. Published code is compressed once,
    /// by its builder, and comes here through [`CodeByHashRow::of_code`].
    /// A SERVICE does not call this (it would carry the whole compressor,
    /// about 900 KB of a module): it puts a module in a stream with
    /// [`crate::code_not_compressed`] and calls `of_code`.
    pub fn of_module(module: &[u8], vm_type: u8, vm_version: u8) -> Self {
        let size = u32::try_from(module.len()).expect("a module is under 4 GiB");
        Self::of_code(
            crate::compress_code_quick(module),
            size,
            vm_type,
            vm_version,
        )
    }

    /// The module the row holds: `code` inflated, which must come to
    /// exactly `inflatedSize` bytes.
    pub fn module(&self) -> Result<Vec<u8>, crate::NotCode> {
        crate::stored_module(&self.code, self.inflatedSize)
    }
    pub fn key(&self) -> (NativeTable, NativeIndex, Checksum256, u8, u8) {
        (
            CODE_BY_HASH_TABLE,
            NATIVE_TABLE_PRIMARY_INDEX,
            self.codeHash.clone(),
            self.vmType,
            self.vmVersion,
        )
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct NotifyRow {
    #[serde(rename = "type")]
    pub type_: u32,
    pub actions: Vec<Action>,
}

impl NotifyRow {
    pub const DB: DbId = DbId::Native;
    pub fn key(&self) -> (NativeTable, NativeIndex, u32) {
        (NOTIFY_TABLE, NATIVE_TABLE_PRIMARY_INDEX, self.type_)
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct BlockDataRow {
    pub blockId: Checksum256,
    pub auxConsensusData: Option<Vec<u8>>,
}

impl BlockDataRow {
    pub const DB: DbId = DbId::NativeSubjective;
    pub fn key(&self) -> (NativeTable, NativeIndex, Checksum256) {
        (
            BLOCK_DATA_TABLE,
            NATIVE_TABLE_PRIMARY_INDEX,
            self.blockId.clone(),
        )
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ConsensusChangeRow {
    pub start: BlockNum,
    pub commit: BlockNum,
    pub end: BlockNum,
}

impl ConsensusChangeRow {
    pub const DB: DbId = DbId::NativeSubjective;
    pub fn key(&self) -> (NativeTable, NativeIndex, BlockNum) {
        (
            CONSENSUS_CHANGE_TABLE,
            NATIVE_TABLE_PRIMARY_INDEX,
            self.start,
        )
    }
}

/// One change of the producers, with what proves it to someone who knows
/// the producers before it: a row of [`DbId::ProducerChange`], under the
/// key `start` (a `u32` key, as a block number in `BlockLog`).
///
/// * `start`: the block whose header carries `newConsensus`, the set that
///   takes over. If a change was replaced before it ended (the header of a
///   later block carried `newConsensus` again), this is the later block.
/// * `end`: the first block whose `commitNum` is at least `start`. The
///   block after it is made under the new set alone.
/// * `commit`: the block the proof says is irreversible, `start <= commit
///   <= end`.
/// * the three headers, each `pssz(BlockHeader)` with `authCode` absent:
///   the bytes whose SHA-256, with the block number written over its first
///   four bytes, is the block's id.
/// * `proofKind` [`ProducerChangeRecord::END_SIGNATURE`]: the outgoing
///   set is CFT; `proof` is the signature of the `end` block by its
///   producer, a producer of the outgoing set (empty for the chain's first
///   block, whose outgoing set has no producers, and for a producer whose
///   key names no service).
/// * `proofKind` [`ProducerChangeRecord::BLOCK_CONFIRM`]: the outgoing
///   set is BFT; `proof` is the `BlockConfirm` of block `commit`, with
///   `commits` by a quorum of the outgoing set and `nextCommits` by a
///   quorum of the new set.
/// * `finality`: optional, may be absent. See [`ProducerChangeFinality`].
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ProducerChangeRecord {
    pub start: BlockNum,
    pub commit: BlockNum,
    pub end: BlockNum,
    pub startHeader: Vec<u8>,
    pub commitHeader: Vec<u8>,
    pub endHeader: Vec<u8>,
    pub proofKind: u8,
    pub proof: Vec<u8>,
    pub finality: Option<ProducerChangeFinality>,
}

/// The optional last part of a [`ProducerChangeRecord`]: what shows that
/// the `end` block of the change, or a block after it, is irreversible.
/// Added to the record when the node first holds a `BlockConfirm` of a
/// block at or after `end`; absent until then, and for good on a node that
/// never holds one (the new set is CFT; the node joined from a snapshot).
///
/// * `blockNum`: the block the confirm is of, `end` or later.
/// * `headers`: the headers of the blocks `end + 1 ..= blockNum`, in
///   order, each as the record's other headers (without `authCode`): each
///   names the id of the one before it as `previous`, the first the id of
///   `endHeader`. Empty when `blockNum` is `end`.
/// * `confirm`: the `BlockConfirm` of block `blockNum`. Of `end` itself:
///   `commits` by a quorum of the outgoing set and `nextCommits` by a
///   quorum of the new set. Of a later block: `commits` by a quorum of the
///   new set alone (with `nextCommits` by a quorum of the set a further
///   change announced in `headers`, if there is one).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ProducerChangeFinality {
    pub blockNum: BlockNum,
    pub headers: Vec<Vec<u8>>,
    pub confirm: Vec<u8>,
}

/// A block that reveals a delta set, with what proves it irreversible to
/// someone who knows the producers of that block: a row of
/// [`DbId::DeltaReveal`], under the key `reveal`
/// (`doc/consensus/delta-set-attestation.md`, rule L1 and section 10).
///
/// * `reveal`: the block whose header has `deltaSet`; `through` and `id`
///   are that member's.
/// * `headers`: the headers of the blocks `reveal ..= proven`, in order,
///   each `pssz(BlockHeader)` with `authCode` absent (the bytes a block's
///   id is the hash of); each names the id of the one before it as
///   `previous`. Empty until the node has the proof.
/// * `proofKind` [`DeltaRevealRecord::NONE`]: the node has no proof yet
///   (or the reveal is inside a change of the producers, of which none is
///   kept). [`DeltaRevealRecord::END_SIGNATURE`]: the producers are CFT;
///   the last header's `commitNum` is at least `reveal` and `proof` is
///   that block's signature by its producer.
///   [`DeltaRevealRecord::BLOCK_CONFIRM`]: the producers are BFT; `proof`
///   is the `BlockConfirm` of the last header's block.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct DeltaRevealRecord {
    pub reveal: BlockNum,
    pub through: BlockNum,
    pub id: Checksum256,
    pub headers: Vec<Vec<u8>>,
    pub proofKind: u8,
    pub proof: Vec<u8>,
}

impl DeltaRevealRecord {
    pub const DB: DbId = DbId::DeltaReveal;
    /// No proof is held.
    pub const NONE: u8 = 0;
    /// `proof` is the signature of the last header's block.
    pub const END_SIGNATURE: u8 = 1;
    /// `proof` is the `BlockConfirm` of the last header's block.
    pub const BLOCK_CONFIRM: u8 = 2;
}

/// What a node gives a node that joins by an attested delta set
/// (`doc/consensus/delta-set-attestation.md`, section 5, steps 1 and 2):
///
/// * `changes`: every header that starts, commits or ends a change of
///   the producers from the chain's first block to before the reveal, in
///   order: each a `SignedBlock` without transactions, with the block's
///   signature and the `BlockConfirm` the node holds for it, and with
///   `authCode` where the header has it (the verify services of the
///   producers it brings in).
/// * `reveal`: the record of the revealing block.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct DeltaSetProof {
    pub changes: Vec<Vec<u8>>,
    pub reveal: DeltaRevealRecord,
}

impl ProducerChangeRecord {
    pub const DB: DbId = DbId::ProducerChange;
    /// `proof` is the `end` block's signature.
    pub const END_SIGNATURE: u8 = 0;
    /// `proof` is the `BlockConfirm` of block `commit`.
    pub const BLOCK_CONFIRM: u8 = 1;
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct StateChecksum {
    pub serviceRoot: Checksum256,
    pub nativeRoot: Checksum256,
    /// The state root over what can be proven (`psibase_provable::root` of
    /// the merkle rows): with the event root in `native` it gives the
    /// `merkleRoot` of the next header.
    pub stateRoot: [u8; 20],
    /// The roots of the `events` databases of index threads 1 to 3 (the
    /// owner, 2026-12-09: "Add the events databases to the signed state
    /// checksum, yes"). Absent when all three are empty, and only then
    /// ([`StateChecksum::is_canonical`]): a chain that makes no index
    /// request signs the bytes it signed before. `events0` (`writeOnly`)
    /// is not covered: it is not the same on every node.
    pub eventsRoots: Option<EventsRoots>,
    /// What names the state delta of the block this is the state of
    /// (`doc/consensus/state-deltas.md`, section 6a): what the header of
    /// the next block carries as `previousDelta`. A state does not hold
    /// it, so a snapshot carries it here, under the producers'
    /// signatures. Present on every chain whose headers carry
    /// `previousDelta`, which is every chain a node runs; a node refuses
    /// a snapshot without it.
    pub headDelta: Option<crate::StateDeltaRef>,
}

/// The `KvMerkle` root of every row of each `events` database, as
/// `serviceRoot` is of `service`, in the order of the threads. Every row
/// the state holds counts: an erased row of the table of failed events
/// ([`FailedIndexEventRow::is_erased`]) is state until a block removes it.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct EventsRoots {
    pub events1: Checksum256,
    pub events2: Checksum256,
    pub events3: Checksum256,
}

impl StateChecksum {
    /// The checksum of a state whose `events` databases are empty.
    pub fn without_events(serviceRoot: Checksum256, nativeRoot: Checksum256) -> StateChecksum {
        StateChecksum {
            serviceRoot,
            nativeRoot,
            stateRoot: [0; 20],
            eventsRoots: None,
            headDelta: None,
        }
    }

    /// The checksum of a state whose `events` databases have these roots
    /// and (in the same order) these many rows: `eventsRoots` is absent
    /// when there is no row at all.
    pub fn with_events(
        serviceRoot: Checksum256,
        nativeRoot: Checksum256,
        roots: [Checksum256; 3],
        rows: [u64; 3],
    ) -> StateChecksum {
        let [events1, events2, events3] = roots;
        StateChecksum {
            serviceRoot,
            nativeRoot,
            stateRoot: [0; 20],
            eventsRoots: (rows != [0, 0, 0]).then_some(EventsRoots {
                events1,
                events2,
                events3,
            }),
            headDelta: None,
        }
    }

    /// This checksum, of the state of a block whose state delta
    /// `headDelta` names.
    pub fn with_head_delta(mut self, headDelta: Option<crate::StateDeltaRef>) -> StateChecksum {
        self.headDelta = headDelta;
        self
    }

    /// The one form of a state's checksum: `eventsRoots` is not there
    /// with the three roots of empty databases. A checksum that is not
    /// canonical is refused wherever one is taken from outside.
    pub fn is_canonical(&self) -> bool {
        let empty = crate::KvMerkle::new().root();
        !matches!(&self.eventsRoots, Some(roots) if roots.events1 == empty && roots.events2 == empty && roots.events3 == empty)
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct StateSignature {
    pub account: AccountNumber,
    pub claim: Claim,
    pub rawData: Vec<u8>,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct SnapshotStateItem {
    pub state: StateChecksum,
    pub signatures: Vec<StateSignature>,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct SnapshotRow {
    pub id: Checksum256,
    pub state: Option<SnapshotStateItem>,
    pub other: Vec<SnapshotStateItem>,
}

impl SnapshotRow {
    pub const DB: DbId = DbId::NativeSubjective;
    pub fn key(&self) -> (NativeTable, NativeIndex, Checksum256) {
        (SNAPSHOT_TABLE, NATIVE_TABLE_PRIMARY_INDEX, self.id.clone())
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ScheduledSnapshotRow {
    pub blockNum: BlockNum,
}

impl ScheduledSnapshotRow {
    pub const DB: DbId = DbId::Native;
    pub fn key(&self) -> (NativeTable, NativeIndex, BlockNum) {
        (
            SCHEDULED_SNAPSHOT_TABLE,
            NATIVE_TABLE_PRIMARY_INDEX,
            self.blockNum,
        )
    }
}

// If this row is present it indicates the height the block log starts at.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct LogTruncateRow {
    pub start: BlockNum,
}

impl LogTruncateRow {
    pub const DB: DbId = DbId::NativeSubjective;
    pub fn key(&self) -> (NativeTable, NativeIndex) {
        (LOG_TRUNCATE_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct IPV4Address {
    pub bytes: [u8; 4],
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct IPV6Address {
    pub bytes: [u8; 16],
    pub zone: u32,
}

/// An IP address. Packed, it is the variant; its text, which is its JSON,
/// is one string: `"127.0.0.1"`, `"::1"` (C++ `psibase::IPAddress`, the
/// authority; `ip_text.rs` has the printer and the parser).
#[derive(
    Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::Serde,
)]
#[psio(custom = "IPAddress")]
pub enum IPAddress {
    IPV4Address(IPV4Address),
    IPV6Address(IPV6Address),
}

impl psio::json::TextForm for IPAddress {
    fn to_text(&self, out: &mut String) {
        crate::ip_text::write_address(self, out)
    }
    fn from_text(text: &str) -> Option<Self> {
        crate::ip_text::parse_address(text)
    }
}
psio::json_text_form!(IPAddress);

impl std::fmt::Display for IPAddress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut text = String::new();
        crate::ip_text::write_address(self, &mut text);
        f.write_str(&text)
    }
}

impl std::str::FromStr for IPAddress {
    type Err = &'static str;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        crate::ip_text::parse_address(text).ok_or("IPAddress: not an IP address")
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct IPV4Endpoint {
    pub address: IPV4Address,
    pub port: u16,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct IPV6Endpoint {
    pub address: IPV6Address,
    pub port: u16,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct LocalEndpoint {
    pub path: psio::pssz::RawString,
}

/// The address of a socket. Packed, it is the variant; its text, which is
/// its JSON, is one string: `"127.0.0.1:8080"`, `"[::1]:8080"`, and any
/// other text is the path of a local socket (C++ `psibase::SocketEndpoint`,
/// the authority).
#[derive(
    Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::Serde,
)]
#[psio(custom = "SocketEndpoint")]
pub enum SocketEndpoint {
    IPV4Endpoint(IPV4Endpoint),
    IPV6Endpoint(IPV6Endpoint),
    LocalEndpoint(LocalEndpoint),
}

impl psio::json::TextForm for SocketEndpoint {
    fn to_text(&self, out: &mut String) {
        crate::ip_text::write_endpoint(self, out)
    }
    fn from_text(text: &str) -> Option<Self> {
        Some(crate::ip_text::parse_endpoint(text))
    }
}
psio::json_text_form!(SocketEndpoint);

impl std::fmt::Display for SocketEndpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut text = String::new();
        crate::ip_text::write_endpoint(self, &mut text);
        f.write_str(&text)
    }
}

impl std::str::FromStr for SocketEndpoint {
    type Err = std::convert::Infallible;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Ok(crate::ip_text::parse_endpoint(text))
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct TLSInfo {}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ProducerMulticastSocketInfo {}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct LogSocketInfo {}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct HttpSocketInfo {
    pub endpoint: Option<SocketEndpoint>,
    pub tls: Option<TLSInfo>,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct HttpClientSocketInfo {
    pub endpoint: Option<SocketEndpoint>,
    pub tls: Option<TLSInfo>,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct WebSocketInfo {
    pub endpoint: Option<SocketEndpoint>,
    pub tls: Option<TLSInfo>,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct P2PSocketInfo {
    pub endpoint: Option<SocketEndpoint>,
    pub tls: Option<TLSInfo>,
}

/// What a socket is. The alternatives and their order are those of the
/// C++ variant (`psibase/SocketInfo.hpp`).
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub enum SocketInfo {
    ProducerMulticastSocketInfo(ProducerMulticastSocketInfo),
    LogSocketInfo(LogSocketInfo),
    HttpSocketInfo(HttpSocketInfo),
    HttpClientSocketInfo(HttpClientSocketInfo),
    WebSocketInfo(WebSocketInfo),
    P2PSocketInfo(P2PSocketInfo),
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct LogMessage {
    #[psio(default = 1)]
    pub severity: u32,
    pub message: String,
    pub service: Option<AccountNumber>,
}

impl LogMessage {
    pub const DEBUG: u32 = 0;
    pub const INFO: u32 = 1;
    pub const NOTICE: u32 = 2;
    pub const WARNING: u32 = 3;
    pub const ERROR: u32 = 4;
    pub const CRITICAL: u32 = 5;
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct SocketRow {
    pub fd: i32,
    pub info: SocketInfo,
}

impl SocketRow {
    // Well-known fds
    pub const PRODUCER_MULTICAST: i32 = 0;
    pub const LOG: i32 = 1;
    pub const UNRESERVED_START: i32 = 2;

    // C++ `SocketRow::db` is `DbId::nativeSession` (nativeTables.hpp); this
    // said `NativeSubjective` before the node port.
    pub const DB: DbId = DbId::NativeSession;
    pub fn key(&self) -> (NativeTable, NativeIndex, i32) {
        (SOCKET_TABLE, NATIVE_TABLE_PRIMARY_INDEX, self.fd)
    }
}

/// How an action is run. In every format it is its number, as the C++
/// `enum class RunMode : std::uint8_t` is (the legacy derive already packs
/// a struct of one unnamed member as that member).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[psio(transparent)]
#[repr(transparent)]
pub struct RunMode(pub u8);

impl RunMode {
    pub const VERIFY: RunMode = RunMode(0);
    pub const SPECULATIVE: RunMode = RunMode(1);
    pub const RPC: RunMode = RunMode(2);
    pub const CALLBACK: RunMode = RunMode(3);
    /// The node's own check of all the claims of one pushed transaction,
    /// under the budget the transaction states. The row's action is not
    /// run: its `rawData` is the packed `SignedTransaction`, and nothing
    /// else of it is read. The token its continuation is given is the
    /// tokens of the claims' runs in the order of the claims, 32 bytes
    /// each; no byte where the transaction was refused.
    pub const VERIFY_TRANSACTION: RunMode = RunMode(4);
}

pub type RunToken = Vec<u8>;

/// Identify a service and method
#[derive(
    Copy,
    Clone,
    PartialEq,
    Eq,
    Debug,
    SimpleObject,
    InputObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[graphql(input_name = "ServiceMethodInput")]
#[psio(custom = "ServiceMethod")]
pub struct ServiceMethod {
    pub service: AccountNumber,
    pub method: MethodNumber,
}

impl ServiceMethod {
    pub fn new(service: AccountNumber, method: MethodNumber) -> Self {
        Self { service, method }
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct RunRow {
    pub id: u64,
    pub mode: RunMode,
    pub maxTime: MicroSeconds,
    pub action: Action,
    pub continuation: ServiceMethod,
}

impl RunRow {
    pub const DB: DbId = DbId::NativeSubjective;
    pub fn key(&self) -> (NativeTable, NativeIndex, u64) {
        (RUN_TABLE, NATIVE_TABLE_PRIMARY_INDEX, self.id)
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct EnvRow {
    pub name: psio::pssz::RawString,
    pub value: psio::pssz::RawString,
}

impl EnvRow {
    pub const DB: DbId = DbId::NativeSession;
    pub fn key(&self) -> (NativeTable, NativeIndex, psio::pssz::RawString) {
        (ENV_TABLE, NATIVE_TABLE_PRIMARY_INDEX, self.name.clone())
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct HostConfigRow {
    pub hostVersion: String,
    pub config: String,
}

impl HostConfigRow {
    pub const DB: DbId = DbId::NativeSession;
    pub fn key(&self) -> (NativeTable, NativeIndex) {
        (HOST_CONFIG_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct PendingShutdownRow {
    pub args: String,
}

impl PendingShutdownRow {
    pub const DB: DbId = DbId::NativeSession;
    pub fn key(&self) -> (NativeTable, NativeIndex) {
        (PENDING_SHUTDOWN_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
    }
}

// ---------------------------------------------------------------------------
// Added for the node port (doc/rust-node-port-plan.md, T01): the tables the
// C++ `nativeTables.hpp` has and this file lacked, defaults, and the key
// constructors of `nativeTables.cpp`.
// ---------------------------------------------------------------------------

/// A monotonic (steady clock) time in microseconds. It has no epoch another
/// node shares (C++ `MonotonicTimePointUSec`).
pub type MonotonicTimePointUSec = psio::time::MonotonicPoint<psio::time::Micros>;

impl VMOptions {
    /// C++ `VMOptions::stack_usage_for_call`.
    pub const STACK_USAGE_FOR_CALL: u32 = 4096;
    /// The number of members: every one is a `u32` (C++ `vmOptionCount`).
    pub const COUNT: usize = 28;

    /// Every member set to `value` (C++ `uniformVMOptions`).
    pub const fn uniform(value: u32) -> Self {
        VMOptions {
            max_mutable_global_bytes: value,
            max_pages: value,
            max_table_elements: value,
            max_stack_bytes: value,
            max_module_bytes: value,
            max_type_section_elements: value,
            max_import_section_elements: value,
            max_function_section_elements: value,
            max_table_section_elements: value,
            max_memory_section_elements: value,
            max_global_section_elements: value,
            max_export_section_elements: value,
            max_element_section_elements: value,
            max_data_section_elements: value,
            max_element_segment_elements: value,
            max_data_segment_bytes: value,
            max_symbol_bytes: value,
            max_type_size: value,
            max_function_params: value,
            max_function_results: value,
            max_function_locals: value,
            max_func_local_bytes: value,
            max_code_bytes: value,
            max_br_table_elements: value,
            max_nested_structures: value,
            max_block_params: value,
            max_branch_local_pairs: value,
            max_module_branch_local_pairs: value,
        }
    }

    /// The members in declaration order (the order of the C++
    /// `PSIO_REFLECT`), which is also the order they are packed in.
    pub const fn as_array(&self) -> [u32; Self::COUNT] {
        [
            self.max_mutable_global_bytes,
            self.max_pages,
            self.max_table_elements,
            self.max_stack_bytes,
            self.max_module_bytes,
            self.max_type_section_elements,
            self.max_import_section_elements,
            self.max_function_section_elements,
            self.max_table_section_elements,
            self.max_memory_section_elements,
            self.max_global_section_elements,
            self.max_export_section_elements,
            self.max_element_section_elements,
            self.max_data_section_elements,
            self.max_element_segment_elements,
            self.max_data_segment_bytes,
            self.max_symbol_bytes,
            self.max_type_size,
            self.max_function_params,
            self.max_function_results,
            self.max_function_locals,
            self.max_func_local_bytes,
            self.max_code_bytes,
            self.max_br_table_elements,
            self.max_nested_structures,
            self.max_block_params,
            self.max_branch_local_pairs,
            self.max_module_branch_local_pairs,
        ]
    }
}

/// The C++ member initializers of `VMOptions` (`block.hpp`).
impl Default for VMOptions {
    fn default() -> Self {
        VMOptions {
            max_mutable_global_bytes: 1024,
            max_pages: 512,
            max_table_elements: 8192,
            max_stack_bytes: 1024 * 1024,
            max_module_bytes: 8 * 1024 * 1024,
            max_type_section_elements: 4096,
            max_import_section_elements: 256,
            max_function_section_elements: 20000,
            max_table_section_elements: 1,
            max_memory_section_elements: 1,
            max_global_section_elements: 1024,
            max_export_section_elements: 256,
            max_element_section_elements: 256,
            max_data_section_elements: 16384,
            max_element_segment_elements: 65536,
            max_data_segment_bytes: 8 * 1024 * 1024,
            max_symbol_bytes: 1024,
            max_type_size: 100000,
            max_function_params: 64,
            max_function_results: 16,
            max_function_locals: 2048,
            max_func_local_bytes: 65536,
            max_code_bytes: 1024 * 1024,
            max_br_table_elements: 4096,
            max_nested_structures: 1024,
            max_block_params: 16,
            max_branch_local_pairs: 524_288,
            max_module_branch_local_pairs: 4_194_304,
        }
    }
}

impl Default for WasmConfigRow {
    fn default() -> Self {
        WasmConfigRow {
            numExecutionMemories: 32,
            vmOptions: VMOptions::default(),
        }
    }
}

impl WasmConfigRow {
    /// The most handles a transaction context holds at once. A member of the
    /// C++ struct that is not reflected, so it is not in the row.
    pub const MAX_HANDLES: u32 = 64;

    /// The pages of memory the limits for proofs allow where a chain has
    /// written none (doc/consensus/claims-build.md, 4.1, "Memory"): 512
    /// KiB for the instance of a claim's code.
    pub const DEFAULT_PROOF_PAGES: u32 = 8;

    /// THE LIMITS OF `table` WHERE A CHAIN HOLDS NO ROW OF IT: what the
    /// node runs code under then, and what `Transact` writes where a
    /// chain's boot ends. For the limits for transactions the defaults of
    /// the type ([`Default`]); for the limits for proofs the same but for
    /// the pages of memory ([`DEFAULT_PROOF_PAGES`](Self::DEFAULT_PROOF_PAGES)).
    ///
    /// The default is of the TABLE and outside the type: the type is one
    /// for both tables and for what a block's header says of the limits,
    /// and its packed form holds every member whatever its value.
    pub fn default_for(table: NativeTable) -> WasmConfigRow {
        let mut row = WasmConfigRow::default();
        if table == PROOF_WASM_CONFIG_TABLE {
            row.vmOptions.max_pages = Self::DEFAULT_PROOF_PAGES;
        }
        row
    }
}

/// What a chain sets for its index threads
/// (`rust/node/psinode-native/INDEX-THREADS.md`). One row of the `native`
/// database, table [`INDEX_CONFIG_TABLE`] (24), key [`index_config_key`].
///
/// A row of its own, and not members at the end of [`ConfigRow`]: a
/// service that reads `ConfigRow` with an older form of it, changes a
/// member and writes it back would drop them.
///
/// Absent: [`IndexConfigRow::default`] (7, 1,000, no service). The node
/// checks the row when it is written, whoever writes it. It reads the two
/// limits at the start of each block: a change holds from the next block.
/// It reads `eventRootService` when it is asked: a change holds at once.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct IndexConfigRow {
    /// The most index requests a transaction may make to the index thread
    /// of the services that cannot fail (thread
    /// [`IndexConfigRow::CANNOT_FAIL_INDEX_THREAD`]). The transaction
    /// that makes one more fails.
    pub maxCannotFailEventsPerTransaction: u32,
    /// The most a block may make. A producer puts off the transaction
    /// that would pass it; a block that passes it is not valid.
    pub maxCannotFailEventsPerBlock: u32,
    /// The one service that may give `merkleEvent` another account as the
    /// emitter: the service that takes the events of a chain and emits
    /// each in its sender's name. Account 0: none. Every service may emit
    /// in its own name without being named here.
    pub eventRootService: AccountNumber,
}

impl IndexConfigRow {
    pub const DB: DbId = DbId::Native;
    /// The index thread of the index services that cannot fail
    /// ([`CodeRow::INDEX_CANNOT_FAIL`]): only they are indexed there, and
    /// they nowhere else.
    pub const CANNOT_FAIL_INDEX_THREAD: u32 = 1;
    /// The owner's, 2026-12-08.
    pub const DEFAULT_CANNOT_FAIL_EVENTS_PER_TRANSACTION: u32 = 7;
    /// The owner's, 2026-12-09: "1000 is fine."
    pub const DEFAULT_CANNOT_FAIL_EVENTS_PER_BLOCK: u32 = 1000;
    /// The most bytes of value an index request to the thread of the
    /// services that cannot fail may have (the owner, 2026-12-09: "value
    /// size of 1024"). A request with more fails its transaction. A
    /// constant, not in the row.
    pub const MAX_CANNOT_FAIL_EVENT_VALUE: u32 = 1024;

    pub fn key(&self) -> (NativeTable, NativeIndex) {
        index_config_key()
    }

    /// The service that emits merkle events for others, if the chain names
    /// one.
    pub fn root_service(&self) -> Option<AccountNumber> {
        (self.eventRootService.value != 0).then_some(self.eventRootService)
    }
}

impl Default for IndexConfigRow {
    fn default() -> Self {
        IndexConfigRow {
            maxCannotFailEventsPerTransaction: Self::DEFAULT_CANNOT_FAIL_EVENTS_PER_TRANSACTION,
            maxCannotFailEventsPerBlock: Self::DEFAULT_CANNOT_FAIL_EVENTS_PER_BLOCK,
            eventRootService: AccountNumber::new(0),
        }
    }
}

pub fn index_config_key() -> (NativeTable, NativeIndex) {
    (INDEX_CONFIG_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}

impl Default for ConfigRow {
    fn default() -> Self {
        ConfigRow {
            maxKeySize: 128,
            maxValueSize: 8 << 20,
            maxBlockSize: 4 << 20,
            maxUiEvents: 8192,
            maxHistoryEvents: 57344,
            maxCallDepth: None,
            maxServicesPerTransaction: None,
        }
    }
}

impl CodeRow {
    pub const CHAIN_SERVICE_FLAGS: u64 = Self::IS_PRIVILEGED
        | Self::IS_VERIFY
        | Self::ALLOW_SUBJECTIVE_MODE
        | Self::ALLOW_CALLBACK_MODE;
    pub const LOCAL_SERVICE_FLAGS: u64 = Self::IS_PRIVILEGED | Self::IS_REPLACEMENT;
    pub const ALL_FLAGS: u64 = Self::CHAIN_SERVICE_FLAGS | Self::LOCAL_SERVICE_FLAGS;
}

/// The values of `NotifyRow::type_` (C++ `enum class NotifyType : uint32_t`).
pub mod notify_type {
    pub const ACCEPT_BLOCK: u32 = 0;
    pub const ACCEPT_TRANSACTION: u32 = 1;
    pub const REJECT_TRANSACTION: u32 = 2;
    pub const NEXT_TRANSACTION: u32 = 3;
    pub const PREVERIFY_TRANSACTION: u32 = 4;
}

pub type KeyPrefixType = (NativeTable, NativeIndex);

// The key constructors of nativeTables.cpp. Each returns the tuple; the key
// bytes are `psio::to_key(&tuple)`: the table number big-endian, the index
// byte, then the members in key form.
pub fn code_prefix() -> KeyPrefixType {
    (CODE_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn code_key(codeNum: AccountNumber) -> (NativeTable, NativeIndex, AccountNumber) {
    (CODE_TABLE, NATIVE_TABLE_PRIMARY_INDEX, codeNum)
}
/// The key of the row of an account's further code entries
/// ([`CodeEntriesRow`]): the table (2 bytes), the index (1 byte), the
/// account (8 bytes) as the key of its code row has it ([`code_key`]): 11
/// bytes.
pub fn code_entries_key(account: AccountNumber) -> (NativeTable, NativeIndex, AccountNumber) {
    (CODE_ENTRY_TABLE, NATIVE_TABLE_PRIMARY_INDEX, account)
}
pub fn code_by_hash_key(
    codeHash: &Checksum256,
    vmType: u8,
    vmVersion: u8,
) -> (NativeTable, NativeIndex, Checksum256, u8, u8) {
    (
        CODE_BY_HASH_TABLE,
        NATIVE_TABLE_PRIMARY_INDEX,
        *codeHash,
        vmType,
        vmVersion,
    )
}

/// What stored code inflates to, as its row states it: read from the head
/// of the row, without the code (the four bytes at 38 of the packed
/// `CodeByHashRow`; doc/consensus/claims.md, section 5). `None` where no
/// code is stored under this hash, type and version. For a service:
/// `native` is its handle of the `native` database. (C++:
/// `storedCodeSize`, psibase/nativeTables.hpp.)
pub fn stored_code_size(
    native: &crate::KvHandle,
    codeHash: &Checksum256,
    vmType: u8,
    vmVersion: u8,
) -> Option<u32> {
    const AT: usize = 4 + 32 + 1 + 1;
    let mut head = [0u8; AT + 4];
    let key = psio::to_key(&code_by_hash_key(codeHash, vmType, vmVersion));
    let size = crate::kv_get_into(native, &key, &mut head, 0)?;
    if size < head.len() {
        crate::abort_message("CodeByHashRow has invalid format")
    }
    Some(u32::from_le_bytes([
        head[AT],
        head[AT + 1],
        head[AT + 2],
        head[AT + 3],
    ]))
}
/// The names under an account that run code: the account itself and its
/// sub-accounts `+1` to `+255`, each one whose code row names code, in
/// the order of their numbers. A name runs code whether or not the
/// accounts service has a row for it, and a code row that names no code
/// (flags alone) is passed over. `account` is a PRIMARY account: the
/// pass begins at the row of `account` itself and reaches no name below
/// the one it is asked of.
///
/// The key of a code row ends in the account's number, most significant
/// byte first ([`code_key`]), so these rows lie together and no other
/// account's lies among them: one pass. Each step searches again from
/// behind the row it gave last, so the caller may change or remove that
/// row before it asks for the next. For a service: `native` is its
/// handle of the `native` database.
pub fn running_code_under(
    native: &crate::KvHandle,
    account: AccountNumber,
) -> impl Iterator<Item = AccountNumber> + '_ {
    let mut from = psio::to_key(&code_key(account));
    let past_the_last = crate::prefix_end(&from[..from.len() - 1]);
    std::iter::from_fn(move || loop {
        let (reached, row) = crate::kv_first(native, &from, &past_the_last)?;
        from = reached;
        from.push(0);
        let code: CodeRow = psio::from_pssz(&row).unwrap();
        if code.codeHash != Checksum256::default() {
            return Some(code.codeNum);
        }
    })
}
/// The keys of the code of `services`, sorted and without duplicates
/// (C++ `getCodeKeys`).
pub fn get_code_keys(
    services: &[BlockHeaderAuthAccount],
) -> Vec<(NativeTable, NativeIndex, Checksum256, u8, u8)> {
    let mut result: Vec<_> = services
        .iter()
        .map(|s| code_by_hash_key(&s.codeHash, s.vmType, s.vmVersion))
        .collect();
    result.sort();
    result.dedup();
    result
}
pub fn config_key() -> KeyPrefixType {
    (CONFIG_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn wasm_config_key(table: NativeTable) -> KeyPrefixType {
    (table, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn notify_key(type_: u32) -> (NativeTable, NativeIndex, u32) {
    (NOTIFY_TABLE, NATIVE_TABLE_PRIMARY_INDEX, type_)
}
pub fn block_data_prefix() -> KeyPrefixType {
    (BLOCK_DATA_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn block_data_key(id: &Checksum256) -> (NativeTable, NativeIndex, Checksum256) {
    (BLOCK_DATA_TABLE, NATIVE_TABLE_PRIMARY_INDEX, *id)
}
pub fn consensus_change_prefix() -> KeyPrefixType {
    (CONSENSUS_CHANGE_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn consensus_change_key(start: BlockNum) -> (NativeTable, NativeIndex, BlockNum) {
    (CONSENSUS_CHANGE_TABLE, NATIVE_TABLE_PRIMARY_INDEX, start)
}
pub fn snapshot_prefix() -> KeyPrefixType {
    (SNAPSHOT_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn snapshot_key(id: &Checksum256) -> (NativeTable, NativeIndex, Checksum256) {
    (SNAPSHOT_TABLE, NATIVE_TABLE_PRIMARY_INDEX, *id)
}
pub fn scheduled_snapshot_key(num: BlockNum) -> (NativeTable, NativeIndex, BlockNum) {
    (SCHEDULED_SNAPSHOT_TABLE, NATIVE_TABLE_PRIMARY_INDEX, num)
}
pub fn log_truncate_key() -> KeyPrefixType {
    (LOG_TRUNCATE_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn socket_prefix() -> KeyPrefixType {
    (SOCKET_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn socket_key(fd: i32) -> (NativeTable, NativeIndex, i32) {
    (SOCKET_TABLE, NATIVE_TABLE_PRIMARY_INDEX, fd)
}
pub fn run_prefix() -> KeyPrefixType {
    (RUN_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn run_key(id: u64) -> (NativeTable, NativeIndex, u64) {
    (RUN_TABLE, NATIVE_TABLE_PRIMARY_INDEX, id)
}
pub fn env_prefix() -> KeyPrefixType {
    (ENV_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn host_config_key() -> KeyPrefixType {
    (HOST_CONFIG_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn pending_shutdown_key() -> KeyPrefixType {
    (PENDING_SHUTDOWN_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn timer_key() -> KeyPrefixType {
    (TIMER_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn usage_prefix() -> KeyPrefixType {
    (USAGE_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn usage_kind_prefix(kind: u8) -> (NativeTable, NativeIndex, u8) {
    (USAGE_TABLE, NATIVE_TABLE_PRIMARY_INDEX, kind)
}
pub fn usage_config_key() -> KeyPrefixType {
    (USAGE_CONFIG_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}
pub fn socket_identity_key(fd: i32) -> (NativeTable, NativeIndex, i32) {
    (SOCKET_IDENTITY_TABLE, NATIVE_TABLE_PRIMARY_INDEX, fd)
}
pub fn run_origin_key(run: u64) -> (NativeTable, NativeIndex, u64) {
    (RUN_ORIGIN_TABLE, NATIVE_TABLE_PRIMARY_INDEX, run)
}
pub fn admin_socket_key(fd: i32) -> (NativeTable, NativeIndex, i32) {
    (ADMIN_SOCKET_TABLE, NATIVE_TABLE_PRIMARY_INDEX, fd)
}
/// Where [`LocalBuildRow`] is: the table, the index, and
/// [`LOCAL_BUILD_BY_HANDLE`] (4 bytes).
pub fn local_build_key() -> (NativeTable, NativeIndex, u8) {
    (
        LOCAL_BUILD_TABLE,
        NATIVE_TABLE_PRIMARY_INDEX,
        LOCAL_BUILD_BY_HANDLE,
    )
}
/// The last byte of [`local_build_key`]: the record that names each
/// package by the IPFS handle of its file.
pub const LOCAL_BUILD_BY_HANDLE: u8 = 1;
/// Where the builds from before the handle kept their record (a sha256
/// where the handle is): the table and the index, nothing after (3
/// bytes). No build writes there now. A row found there was written by
/// one of those builds, whatever its bytes are, and this build does not
/// read it: the node refuses to start on such a database.
pub fn earlier_local_build_key() -> KeyPrefixType {
    (LOCAL_BUILD_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}

/// Where [`MarkedOutletRow`] is: the table and the index, nothing after.
pub fn marked_outlet_key() -> KeyPrefixType {
    (MARKED_OUTLET_TABLE, NATIVE_TABLE_PRIMARY_INDEX)
}

/// The timer a node wakes a service for (table 19, `nativeSession`).
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct TimerRow {
    pub expiration: MonotonicTimePointUSec,
    pub service: AccountNumber,
    pub method: MethodNumber,
}

impl TimerRow {
    pub const DB: DbId = DbId::NativeSession;
    pub fn key(&self) -> KeyPrefixType {
        timer_key()
    }
}

/// The values of `UsageRow::kind` (C++ `enum class UsageKind : uint8_t`).
pub mod usage_kind {
    pub const LOCAL: u8 = 0;
    pub const IP: u8 = 1;
    pub const ACCOUNT: u8 = 2;
    pub const PEER: u8 = 3;
    pub const GUEST: u8 = 4;
    pub const HOST: u8 = 5;
    pub const VISITOR: u8 = 6;
    pub const EXPIRED: u8 = 254;
    pub const OVERFLOW: u8 = 255;
}

/// What one identity used (C++ `psibase::UsageCounters`, `usage.hpp`).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct UsageCounters {
    pub requests: u64,
    pub bytesIn: u64,
    pub bytesOut: u64,
    pub messagesIn: u64,
    pub messagesOut: u64,
    pub requestNs: u64,
    pub trxPushed: u64,
    pub trialOk: u64,
    pub trialFailed: u64,
    pub trialNs: u64,
    pub compileNs: u64,
    pub verifyRuns: u64,
    pub verifyNs: u64,
    pub callbackNs: u64,
}

/// Table 20, `nativeSubjective`. Subjective: not part of consensus.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct UsageRow {
    pub kind: u8,
    pub id: String,
    pub firstSeen: u64,
    pub lastSeen: u64,
    pub keepUntil: u64,
    pub total: UsageCounters,
    pub window: u64,
    pub current: UsageCounters,
    pub previous: UsageCounters,
}

impl UsageRow {
    pub const DB: DbId = DbId::NativeSubjective;
    pub fn key(&self) -> (NativeTable, NativeIndex, u8, String) {
        (
            USAGE_TABLE,
            NATIVE_TABLE_PRIMARY_INDEX,
            self.kind,
            self.id.clone(),
        )
    }
}

/// Table 21, `nativeSession`.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct UsageConfigRow {
    pub maxRecords: u64,
    pub windowSeconds: u64,
    pub flushSeconds: u64,
    pub retentionBase: u64,
    pub retentionPerUnit: u64,
    pub retentionMax: u64,
    // C++ `std::vector<std::string>` with no utf8 attribute: bytes.
    pub trustedProxies: Vec<psio::pssz::RawString>,
}

impl UsageConfigRow {
    pub const DB: DbId = DbId::NativeSession;
    pub fn key(&self) -> KeyPrefixType {
        usage_config_key()
    }
}

/// Table 22, `nativeSession`. Consumed by native code when written; never
/// stored.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct SocketIdentityRow {
    pub fd: i32,
    pub account: AccountNumber,
    pub host: AccountNumber,
    pub visitor: String,
}

impl SocketIdentityRow {
    pub const DB: DbId = DbId::NativeSession;
    pub fn key(&self) -> (NativeTable, NativeIndex, i32) {
        socket_identity_key(self.fd)
    }
}

/// Table 23, `nativeSession` (gofractally/psibase#2368). A message to native
/// code, not a stored row: writing it says that run `run` was posted for
/// `account`. Native consumes the write; nothing is stored and nothing can
/// be read back. It is taken only from the code of the local service
/// `x-run`, for an account that is a valid name, while the `RunRow` of `run`
/// exists as the writer sees it.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct RunOriginRow {
    pub run: u64,
    pub account: AccountNumber,
}

impl RunOriginRow {
    pub const DB: DbId = DbId::NativeSession;
    pub fn key(&self) -> (NativeTable, NativeIndex, u64) {
        run_origin_key(self.run)
    }
}

/// Table 27, `nativeSession`. A message to native code, not a stored row:
/// writing it says that the request on socket `fd` is an admin's. The node
/// answers a request for one of its own addresses (`/native/...`) only
/// when the request was said to be. Native consumes the write; nothing is
/// stored and nothing can be read back. It is taken only from the code of
/// the local service `x-admin`, which writes it once its check of the
/// request has passed.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct AdminSocketRow {
    pub fd: i32,
}

impl AdminSocketRow {
    pub const DB: DbId = DbId::NativeSession;
    pub fn key(&self) -> (NativeTable, NativeIndex, i32) {
        admin_socket_key(self.fd)
    }
}

/// One node-local package as the node installed it: what it is called,
/// its version, the IPFS handle of its file (`package_handle`), and the files it put on its
/// accounts' hosts (account, path).
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct LocalBuildPackage {
    pub name: String,
    pub version: String,
    pub handle: crate::PackageHandle,
    pub files: Vec<(AccountNumber, String)>,
}

/// Table 28, `nativeSubjective`: the node-local packages the node itself
/// installed from its package directory (the database template and what
/// it depends on), as of its last start. The node's own: it writes the
/// row in the section that installs, and no service writes it. A package
/// an administrator installed beside them is not here.
///
/// The row is at [`local_build_key`]. It is not the row of the builds
/// from before the handle, and is not at their key
/// ([`earlier_local_build_key`]).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct LocalBuildRow {
    pub packages: Vec<LocalBuildPackage>,
}

impl LocalBuildRow {
    pub const DB: DbId = DbId::NativeSubjective;
    pub fn key(&self) -> (NativeTable, NativeIndex, u8) {
        local_build_key()
    }
}

/// Whether the node hands the UI events that carry the notify mark
/// (`ui_events.rs`, `UI_EVENT_NOTIFY_BIT`) to the node-local service
/// `x-notify`, once their block is irreversible (table 29,
/// `nativeSubjective`; gofractally/psibase#2856).
///
/// One writer and one reader. The node takes a put or a removal of the
/// row from the code of the local service `x-notify` only, whatever else
/// holds a handle to the database, and it alone reads the row: at start,
/// and when the row is written. No row, or `on` false: the node keeps no
/// marked event aside and calls nothing. The C++ node holds a write of the
/// row to the same rule and does nothing with the row (it has no outlet:
/// gofractally/psibase#2857).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct MarkedOutletRow {
    pub on: bool,
}

impl MarkedOutletRow {
    pub const DB: DbId = DbId::NativeSubjective;
    pub fn key(&self) -> KeyPrefixType {
        marked_outlet_key()
    }
}

/// Table 0 of an `events` database (`DbId::events`): the index requests of
/// a block that were not indexed, one row for each bit set in the block's
/// record of failed events (`rust/node/psinode-native/INDEX-THREADS.md`).
/// Written by the node, in the database of the thread the request was for;
/// a service reads it and cannot write it. Everything in a row follows from
/// the block.
///
/// A row is erased [`FAILED_INDEX_EVENT_LIFETIME`] after its block: from
/// then on no read by a service returns it, on any node, whether or not
/// the node has dropped it from its store yet.
pub const FAILED_INDEX_EVENT_TABLE: NativeTable = 0;

/// How long a row of the table of failed events can be read: one hour of
/// block time, in seconds. A row is erased for a block whose time is
/// more than this after the time of the row's block. The same on every
/// node: it decides what a service reads.
pub const FAILED_INDEX_EVENT_LIFETIME: i64 = 3_600;

/// How many erased rows of the table of failed events a block removes
/// from one `events` database, besides
/// [`FAILED_INDEX_EVENT_REMOVALS_PER_FAILURE`] for each row the block
/// itself added to that table. The removals are writes of the block, the
/// same on every node (INDEX-THREADS.md, "The table of failed events").
pub const FAILED_INDEX_EVENT_REMOVALS: u64 = 64;
/// See [`FAILED_INDEX_EVENT_REMOVALS`]: a block that adds rows removes
/// twice as many more, so a table that is filled fast is emptied as fast.
pub const FAILED_INDEX_EVENT_REMOVALS_PER_FAILURE: u64 = 2;

/// The table is under account 0 (8 zero bytes): the rows of an `events`
/// database are each under the account of the index service that wrote
/// them, and no service has account 0.
pub fn failed_index_event_prefix() -> (AccountNumber, NativeTable, NativeIndex) {
    (
        AccountNumber::new(0),
        FAILED_INDEX_EVENT_TABLE,
        NATIVE_TABLE_PRIMARY_INDEX,
    )
}
pub fn failed_index_event_key(
    blockNum: BlockNum,
    eventNum: u32,
) -> (AccountNumber, NativeTable, NativeIndex, BlockNum, u32) {
    (
        AccountNumber::new(0),
        FAILED_INDEX_EVENT_TABLE,
        NATIVE_TABLE_PRIMARY_INDEX,
        blockNum,
        eventNum,
    )
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct FailedIndexEventRow {
    pub blockNum: BlockNum,
    /// The time of the block: what the row's erasure is counted from.
    pub blockTime: crate::BlockTime,
    /// The event's number in its block.
    pub eventNum: u32,
    /// The index service the request was for.
    pub service: AccountNumber,
    /// The service that made the request.
    pub emitter: AccountNumber,
    pub key: Vec<u8>,
    /// The request's value; `None` for a tombstone.
    pub value: Option<Vec<u8>>,
    /// The gas the request stated.
    pub gas: u64,
}

impl FailedIndexEventRow {
    /// Whether the row is erased for a block of time `now`.
    pub fn is_erased(&self, now: crate::BlockTime) -> bool {
        // (in 64 signed bits: a row of a later block than `now` is not erased)
        i64::from(now.ticks()) - i64::from(self.blockTime.ticks()) > FAILED_INDEX_EVENT_LIFETIME
    }
    pub fn key(&self) -> (AccountNumber, NativeTable, NativeIndex, BlockNum, u32) {
        failed_index_event_key(self.blockNum, self.eventNum)
    }
}

#[cfg(test)]
mod storage_cost_tests {
    use super::*;

    #[test]
    fn the_check_values() {
        for (n, cost) in [
            (0, 12),
            (1, 13),
            (16, 29),
            (41, 59),
            (64, 92),
            (128, 204),
            (178, 313),
            (179, 315),
            (1000, 1136),
        ] {
            assert_eq!(storage_cost(0, n), cost, "n = {n}");
            assert_eq!(storage_cost(n, 0), cost, "n = {n}");
            assert_eq!(storage_cost(n / 3, n - n / 3), cost, "n = {n}");
        }
    }

    #[test]
    fn the_two_cases_are_one_function() {
        // n + min(cap, base + n * n / divisor), for every n where the
        // square is small
        for n in 0..100_000u64 {
            let curve = STORAGE_COST_BASE + n * n / STORAGE_COST_DIVISOR;
            assert_eq!(
                storage_cost(n, 0),
                n + curve.min(STORAGE_COST_CAP),
                "n = {n}"
            );
        }
        // the break is where the curve reaches the cap
        let curve = |n: u64| STORAGE_COST_BASE + n * n / STORAGE_COST_DIVISOR;
        assert!(curve(STORAGE_COST_LAST_OF_CURVE) < STORAGE_COST_CAP);
        assert!(curve(STORAGE_COST_LAST_OF_CURVE + 1) >= STORAGE_COST_CAP);
        assert_eq!(storage_cost(100, 78), 313);
        assert_eq!(storage_cost(100, 79), 315);
        assert_eq!(storage_cost(100, 80), 316);
    }

    #[test]
    fn one_more_byte_costs_more() {
        for n in 0..10_000u64 {
            assert!(storage_cost(n + 1, 0) > storage_cost(n, 0), "n = {n}");
        }
    }

    #[test]
    fn sums_that_do_not_fit_stay_at_the_most() {
        let most = u64::MAX;
        assert_eq!(storage_cost(1 << 32, 0), (1 << 32) + 136);
        assert_eq!(storage_cost(most - 137, 0), most - 1);
        assert_eq!(storage_cost(most - 136, 0), most);
        assert_eq!(storage_cost(most - 135, 0), most);
        assert_eq!(storage_cost(most, 0), most);
        assert_eq!(storage_cost(most, 1), most);
        assert_eq!(storage_cost(1 << 63, 1 << 63), most);
        assert_eq!(storage_cost(most, most), most);
    }

    #[test]
    fn it_is_a_constant_function() {
        const COST: u64 = storage_cost(28, 100);
        assert_eq!(COST, 204);
    }
}

#[cfg(test)]
mod code_entries_tests {
    use super::*;

    fn alice() -> AccountNumber {
        "alice".parse().unwrap()
    }

    fn hash(byte: u8) -> Checksum256 {
        [byte; 32].into()
    }

    fn row(account: AccountNumber, entries: &[(u8, u8)]) -> CodeEntriesRow {
        CodeEntriesRow {
            account,
            entries: entries
                .iter()
                .map(|(kind, byte)| CodeEntry {
                    kind: *kind,
                    hash: hash(*byte),
                })
                .collect(),
        }
    }

    fn key_of(account: AccountNumber) -> Vec<u8> {
        psio::to_key(&code_entries_key(account))
    }

    /// What the check says of `row` packed, under its own account's key.
    fn checked(row: &CodeEntriesRow) -> Result<CodeEntriesRow, NotCodeEntries> {
        CodeEntriesRow::canonical(&key_of(row.account), &psio::to_pssz(row))
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn unhex(text: &str) -> Vec<u8> {
        assert!(text.len() % 2 == 0, "{text}");
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    /// `doc/consensus/vectors/code-entries.json`: the rows and what each is
    /// held to, written by a program that packs and reads the row by itself
    /// (`code_entries_vectors.py`, beside it). The node program written in
    /// C++ is to read the same file.
    fn vectors() -> serde_json::Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../doc/consensus/vectors/code-entries.json"
        );
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// The row a vector case states as members (`account`, `entries`).
    fn row_of(members: &serde_json::Value) -> CodeEntriesRow {
        CodeEntriesRow {
            account: AccountNumber::new(members["account"].as_str().unwrap().parse().unwrap()),
            entries: members["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| CodeEntry {
                    kind: u8::try_from(entry["kind"].as_u64().unwrap()).unwrap(),
                    hash: unhex(entry["hash"].as_str().unwrap()).try_into().unwrap(),
                })
                .collect(),
        }
    }

    const ALL_REFUSALS: [(&str, NotCodeEntries); 7] = [
        ("format", NotCodeEntries::Format),
        ("key", NotCodeEntries::Key),
        ("noAccount", NotCodeEntries::NoAccount),
        ("noEntry", NotCodeEntries::NoEntry),
        ("kindZero", NotCodeEntries::KindZero),
        ("zeroHash", NotCodeEntries::ZeroHash),
        ("kindsNotRising", NotCodeEntries::KindsNotRising),
    ];

    /// THE VECTOR FILE, row by row: what the check says of each is what
    /// the file says, in the file's words; the members a case states pack
    /// to the case's bytes; and the cases with a member this node does not
    /// know are rows that a reader which skips such members takes.
    #[test]
    fn every_row_of_the_vectors_is_judged_as_the_file_says() {
        use psio::pssz::{Pssz, PsszPack};
        let file = vectors();
        assert_eq!(file["table"].as_u64(), Some(CODE_ENTRY_TABLE as u64));
        assert_eq!(file["siteKind"].as_u64(), Some(SITE_KIND as u64));
        assert_eq!(
            file["maxPacked"].as_u64(),
            Some(CodeEntriesRow::MAX_PACKED as u64)
        );
        assert_eq!(file["maxEntries"].as_u64(), Some(255));
        assert_eq!(
            file["entryCap"].as_u64().map(|cap| cap as usize),
            <CodeEntry as PsszPack<Pssz>>::MAX_DYNAMIC_DATA,
            "the cap the type states is the file's"
        );
        let words = file["refusals"].as_object().unwrap();
        assert_eq!(words.len(), ALL_REFUSALS.len());
        for (name, refusal) in ALL_REFUSALS {
            assert_eq!(words[name].as_str(), Some(refusal.to_string().as_str()));
        }
        assert_eq!(
            file["accounts"]["alice"].as_str(),
            Some(alice().value.to_string().as_str())
        );

        let mut failures = Vec::new();
        let mut met = std::collections::BTreeMap::new();
        let mut skipped = 0;
        for case in file["rows"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            let key = unhex(case["key"].as_str().unwrap());
            let value = unhex(case["value"].as_str().unwrap());
            let said = CodeEntriesRow::canonical(&key, &value);
            let expected = match case["outcome"].as_str().unwrap() {
                "accepted" => None,
                "refused" => Some(case["why"].as_str().unwrap().to_string()),
                other => panic!("{name}: outcome {other}"),
            };
            if said.as_ref().err().map(|why| why.to_string()) != expected {
                failures.push(format!("{name}: {said:?}, the file: {expected:?}"));
            }
            if case.get("entries").is_some() {
                let row = row_of(case);
                if psio::to_pssz(&row) != value {
                    failures.push(format!("{name}: its members pack to other bytes"));
                }
                if expected.is_none() && said.as_ref().ok() != Some(&row) {
                    failures.push(format!("{name}: taken as another row"));
                }
            } else if expected.is_none() {
                failures.push(format!("{name}: an accepted case states its members"));
            }
            if let Some(members) = case.get("skipping") {
                skipped += 1;
                let read = psio::from_pssz::<CodeEntriesRow>(&value).ok();
                if read != Some(row_of(members)) {
                    failures.push(format!("{name}: a skipping reader reads {read:?}"));
                }
                if expected.as_deref() != Some("CodeEntriesRow has invalid format") {
                    failures.push(format!("{name}: a member more is a matter of the format"));
                }
            }
            *met.entry(expected.unwrap_or_else(|| "accepted".into()))
                .or_insert(0) += 1;
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        assert_eq!(
            met.len(),
            8,
            "every refusal and a row that is taken: {met:?}"
        );
        assert!(met["accepted"] >= 9 && skipped >= 4, "{met:?}, {skipped}");
    }

    /// EVERY NEAR NEIGHBOUR OF A ROW (the vector file's `sweep`): the row,
    /// each byte of it changed four ways, each beginning of it and the row
    /// with four tails, and the row under each neighbour of its key. What
    /// the check says of each is the letter the file has for it, and
    /// whatever the check takes is exactly its own packing. The last of
    /// the file's rows is one the check refuses, of account 0: no near
    /// neighbour of an account's row is such a row under its own key.
    #[test]
    fn every_near_neighbour_of_a_row_is_judged_as_the_vectors_say() {
        let file = vectors();
        let sweep = &file["sweep"];
        let letter = |said: &Result<CodeEntriesRow, NotCodeEntries>| match said {
            Ok(_) => 'a',
            Err(NotCodeEntries::Format) => 'f',
            Err(NotCodeEntries::Key) => 'k',
            Err(NotCodeEntries::NoAccount) => 'o',
            Err(NotCodeEntries::NoEntry) => 'n',
            Err(NotCodeEntries::KindZero) => 'z',
            Err(NotCodeEntries::ZeroHash) => 'h',
            Err(NotCodeEntries::KindsNotRising) => 'r',
        };
        // The letters are the file's.
        let letters = sweep["letters"].as_object().unwrap();
        assert_eq!(letters.len(), 8);
        assert_eq!(letters["a"].as_str(), Some("accepted"));
        for (_, refusal) in ALL_REFUSALS {
            let one = letter(&Err(refusal)).to_string();
            assert_eq!(letters[&one].as_str(), Some(refusal.to_string().as_str()));
        }
        let changes: Vec<u8> = sweep["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|change| u8::try_from(change.as_u64().unwrap()).unwrap())
            .collect();
        let tails: Vec<Vec<u8>> = sweep["tails"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tail| unhex(tail.as_str().unwrap()))
            .collect();
        assert_eq!((changes.len(), tails.len()), (4, 4));
        // Each byte of `bytes` with each change in it, byte by byte.
        let changed = |bytes: &[u8]| -> Vec<Vec<u8>> {
            let mut all = Vec::new();
            for at in 0..bytes.len() {
                for change in &changes {
                    let mut other = bytes.to_vec();
                    other[at] ^= change;
                    all.push(other);
                }
            }
            all
        };
        let mut met = std::collections::BTreeSet::new();
        let cases = sweep["of"].as_array().unwrap();
        assert!(cases.len() >= 4);
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let key = unhex(case["key"].as_str().unwrap());
            let value = unhex(case["value"].as_str().unwrap());
            let mut inputs = vec![value.clone()];
            inputs.extend(changed(&value));
            inputs.extend((0..value.len()).map(|cut| value[..cut].to_vec()));
            for tail in &tails {
                let mut longer = value.clone();
                longer.extend_from_slice(tail);
                inputs.push(longer);
            }
            let verdicts: String = inputs
                .iter()
                .map(|bytes| {
                    let said = CodeEntriesRow::canonical(&key, bytes);
                    if let Ok(row) = &said {
                        assert_eq!(&psio::to_pssz(row), bytes, "{name}: taken, not its packing");
                    }
                    letter(&said)
                })
                .collect();
            let expected = case["verdicts"].as_str().unwrap();
            assert_eq!(verdicts.len(), expected.len(), "{name}");
            let differ: Vec<usize> = (0..expected.len())
                .filter(|at| verdicts.as_bytes()[*at] != expected.as_bytes()[*at])
                .collect();
            assert!(
                differ.is_empty(),
                "{name}: the inputs numbered {differ:?} are judged otherwise:\n{verdicts}\n{expected}"
            );
            let keys: String = changed(&key)
                .iter()
                .map(|other| letter(&CodeEntriesRow::canonical(other, &value)))
                .collect();
            assert_eq!(keys, case["keys"].as_str().unwrap(), "{name}: the keys");
            met.extend(verdicts.chars());
        }
        assert_eq!(met.len(), 8, "every answer the check has is met: {met:?}");
    }

    #[test]
    fn the_key_is_the_table_the_index_and_the_account_as_the_code_rows() {
        // alice is 0x0917_8f00_0000_0000 as a number; a key has it most
        // significant byte first, after the table (34 = 0x0022) and the
        // index (0).
        assert_eq!(alice().value, 0x0917_8f00_0000_0000);
        assert_eq!(hex(&key_of(alice())), "00220009178f0000000000");
        // The code row's key of the same account differs in the table only.
        let code = psio::to_key(&code_key(alice()));
        assert_eq!(hex(&code), "00020009178f0000000000");
        assert_eq!(key_of(alice())[2..], code[2..]);
    }

    // THIS LITERAL IS WHAT HOLDS THE ENTRY'S HEADER AT ONE BYTE (the "21"
    // before each entry: the size of its fixed part). `CodeEntry` states
    // that an entry packs to at most 255 bytes, and the first assert below
    // holds that statement itself: without it the header would rest on
    // what the members happen to add up to. A member more does not widen
    // the header (an entry it takes past 255 bytes is refused). A change
    // of the stated cap to more than 255 does: it changes every stored row
    // and is a hard fork, and these bytes then no longer come out.
    #[test]
    fn a_row_in_canonical_form_is_taken_and_its_bytes_are_these() {
        use psio::pssz::{Pssz, PsszPack};
        assert_eq!(<CodeEntry as PsszPack<Pssz>>::MAX_DYNAMIC_DATA, Some(255));
        let one = row(alice(), &[(SITE_KIND, 0xab)]);
        let packed = psio::to_pssz(&one);
        assert_eq!(hex(&packed), WORKED_EXAMPLE);
        assert_eq!(packed.len(), 54);
        assert_eq!(checked(&one), Ok(one.clone()));
        // Two entries, written out from the rules as the one is.
        let two = row(alice(), &[(SITE_KIND, 0xab), (2, 0xcd)]);
        let packed = psio::to_pssz(&two);
        assert_eq!(hex(&packed), TWO_ENTRIES);
        assert_eq!(packed.len(), 92);
        assert_eq!(checked(&two), Ok(two.clone()));
        // Every kind there is, in rising order: the most a row holds.
        let all: Vec<(u8, u8)> = (1..=255u8).map(|kind| (kind, kind)).collect();
        let full = row(alice(), &all);
        assert_eq!(full.entries.len(), 255);
        assert_eq!(psio::to_pssz(&full).len(), 16 + 38 * 255);
        assert_eq!(psio::to_pssz(&full).len(), CodeEntriesRow::MAX_PACKED);
        assert_eq!(checked(&full), Ok(full.clone()));
        // Kinds need not be next to each other.
        let some = row(alice(), &[(1, 9), (7, 9), (255, 1)]);
        assert_eq!(checked(&some), Ok(some.clone()));
    }

    /// `{ account: alice, entries: [{ kind: 1, hash: 32 bytes of 0xab }] }`,
    /// packed: 54 bytes. Each entry more is 38 bytes more: its place in
    /// the list (4), the size of its fixed part (1), its kind (1) and its
    /// hash (32).
    const WORKED_EXAMPLE: &str = concat!(
        // the row's fixed part is 12 bytes
        "0c000000",
        // account: alice, least significant byte first
        "00000000008f1709",
        // entries: they begin 12 bytes after the start of the fixed part
        "0c000000",
        // the list, a place for each entry: the first begins at byte 4
        "04000000",
        // the entry's fixed part is 33 bytes
        "21",
        // kind
        "01",
        // hash
        "abababababababababababababababababababababababababababababababab",
    );

    /// `{ account: alice, entries: [{ kind: 1, hash: 32 bytes of 0xab },
    /// { kind: 2, hash: 32 bytes of 0xcd }] }`, packed: 92 bytes, the 54 of
    /// a row of one entry and 38 for the second.
    const TWO_ENTRIES: &str = concat!(
        // the row's fixed part is 12 bytes
        "0c000000",
        // account: alice, least significant byte first
        "00000000008f1709",
        // entries: they begin 12 bytes after the start of the fixed part
        "0c000000",
        // the list, a place for each entry, counted from the list's start:
        // the first begins at byte 8 (after the two places), the second at
        // byte 42 (after the first entry's 34 bytes)
        "08000000",
        "2a000000",
        // the first entry: its fixed part is 33 bytes; kind; hash
        "21",
        "01",
        "abababababababababababababababababababababababababababababababab",
        // the second entry: the same
        "21",
        "02",
        "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd",
    );

    // (Not the test of the exact reader: a reader that skips what it does
    // not know refuses these three by itself. The two tests of a member
    // this node does not know, below, are the ones that need it.)
    #[test]
    fn bytes_that_are_not_exactly_a_packed_row_are_refused() {
        let packed = psio::to_pssz(&row(alice(), &[(1, 0xab), (2, 0xcd)]));
        let key = key_of(alice());
        let format = Err(NotCodeEntries::Format);
        assert_eq!(CodeEntriesRow::canonical(&key, &[]), format);
        // One byte too many, and one too few.
        let mut longer = packed.clone();
        longer.push(0);
        assert_eq!(CodeEntriesRow::canonical(&key, &longer), format);
        let shorter = &packed[..packed.len() - 1];
        assert_eq!(CodeEntriesRow::canonical(&key, shorter), format);
    }

    /// `row` packed as a writer would pack it whose `CodeEntriesRow` has
    /// one member more, after `entries`: one more place in the row's fixed
    /// part, and the member's byte at the end.
    fn with_a_member_more_in_the_row(row: &CodeEntriesRow) -> Vec<u8> {
        let packed = psio::to_pssz(row);
        let fixed = u32::from_le_bytes(packed[..4].try_into().unwrap()) as usize;
        let (head, entries) = packed.split_at(4 + fixed);
        let mut wider = ((fixed + 4) as u32).to_le_bytes().to_vec();
        wider.extend_from_slice(&head[4..4 + 8]);
        wider.extend_from_slice(&((fixed + 4) as u32).to_le_bytes());
        wider.extend_from_slice(&((fixed + 4 + entries.len()) as u32).to_le_bytes());
        wider.extend_from_slice(entries);
        wider.push(7);
        wider
    }

    /// `row` packed as a writer would pack it whose `CodeEntry` has one
    /// member more, after `hash`: in every entry one more place in its
    /// fixed part (34 bytes, not 33), and the member's byte after it: 36
    /// bytes an entry, not 34.
    fn with_a_member_more_in_each_entry(row: &CodeEntriesRow) -> Vec<u8> {
        let mut list = Vec::new();
        let places = 4 * row.entries.len();
        for (at, _) in row.entries.iter().enumerate() {
            list.extend_from_slice(&((places + at * 36) as u32).to_le_bytes());
        }
        for entry in &row.entries {
            list.push(34);
            list.push(entry.kind);
            list.extend_from_slice(&entry.hash[..]);
            list.push(34);
            list.push(7);
        }
        let mut wider = 12u32.to_le_bytes().to_vec();
        wider.extend_from_slice(&row.account.value.to_le_bytes());
        wider.extend_from_slice(&12u32.to_le_bytes());
        wider.extend_from_slice(&list);
        wider
    }

    // The form is open, the check is closed (two tests: one for a member
    // more in the row, one for a member more in an entry). A reader that
    // skips what it does not know reads the same row from either; the
    // check takes neither, so a later member cannot come in as bytes that
    // happen to pass.
    #[test]
    fn a_row_with_a_member_this_node_does_not_know_is_refused() {
        let known = row(alice(), &[(1, 0xab), (2, 0xcd)]);
        let wider = with_a_member_more_in_the_row(&known);
        assert_eq!(wider.len(), psio::to_pssz(&known).len() + 4 + 1);
        assert_eq!(
            psio::from_pssz::<CodeEntriesRow>(&wider).ok(),
            Some(known.clone()),
            "the bytes built here are the row with one member more"
        );
        let refused = CodeEntriesRow::canonical(&key_of(alice()), &wider);
        assert_eq!(refused, Err(NotCodeEntries::Format));
        assert_eq!(
            refused.unwrap_err().to_string(),
            "CodeEntriesRow has invalid format"
        );
    }

    #[test]
    fn an_entry_with_a_member_this_node_does_not_know_is_refused() {
        let known = row(alice(), &[(1, 0xab), (2, 0xcd)]);
        let wider = with_a_member_more_in_each_entry(&known);
        assert_eq!(wider.len(), psio::to_pssz(&known).len() + 2 * 2);
        assert_eq!(
            psio::from_pssz::<CodeEntriesRow>(&wider).ok(),
            Some(known.clone()),
            "the bytes built here are the row with one member more in each entry"
        );
        let refused = CodeEntriesRow::canonical(&key_of(alice()), &wider);
        assert_eq!(refused, Err(NotCodeEntries::Format));
        assert_eq!(
            refused.unwrap_err().to_string(),
            "CodeEntriesRow has invalid format"
        );
        // One entry with a member more AMONG ENTRIES WITHOUT is no better:
        // the same row of two entries, the first alone with the member.
        let mixed = unhex(FIRST_ENTRY_WITH_A_MEMBER_MORE);
        assert_eq!(mixed.len(), psio::to_pssz(&known).len() + 2);
        assert_eq!(
            psio::from_pssz::<CodeEntriesRow>(&mixed).ok(),
            Some(known.clone()),
            "the bytes written out here are the row with one member more in its first entry"
        );
        assert_eq!(
            CodeEntriesRow::canonical(&key_of(alice()), &mixed),
            Err(NotCodeEntries::Format)
        );
        // Nor is the one entry of a row.
        let one = row(alice(), &[(1, 0xab)]);
        let wider = with_a_member_more_in_each_entry(&one);
        assert_eq!(
            psio::from_pssz::<CodeEntriesRow>(&wider).ok(),
            Some(one.clone())
        );
        assert_eq!(
            CodeEntriesRow::canonical(&key_of(alice()), &wider),
            Err(NotCodeEntries::Format)
        );
    }

    /// `{ account: alice, entries: [{ kind: 1, hash: 32 bytes of 0xab },
    /// { kind: 2, hash: 32 bytes of 0xcd }] }` as a writer packs it whose
    /// entry has one member more, after `hash`, and who gave that member to
    /// the FIRST entry only: 94 bytes, the 92 of the row and 2.
    const FIRST_ENTRY_WITH_A_MEMBER_MORE: &str = concat!(
        // the row's fixed part, the account and the place of the entries,
        // as in every row
        "0c000000",
        "00000000008f1709",
        "0c000000",
        // the list's two places: the first entry begins at byte 8, the
        // second at byte 44 (after the first entry's 36 bytes, not 34)
        "08000000",
        "2c000000",
        // the first entry: its fixed part is 34 bytes (not 33): kind, hash,
        // and the place of the member this node does not know, which
        // follows the fixed part (34 bytes from its start); then the
        // member's one byte
        "22",
        "01",
        "abababababababababababababababababababababababababababababababab",
        "22",
        "07",
        // the second entry, as this node packs it
        "21",
        "02",
        "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd",
    );

    #[test]
    fn a_row_under_another_key_than_its_accounts_is_refused() {
        let one = row(alice(), &[(1, 0xab)]);
        let packed = psio::to_pssz(&one);
        let wrong = Err(NotCodeEntries::Key);
        let bob = key_of("bob".parse().unwrap());
        assert_eq!(CodeEntriesRow::canonical(&bob, &packed), wrong);
        // The account's key in the code table is not its key in this one.
        let code = psio::to_key(&code_key(alice()));
        assert_eq!(CodeEntriesRow::canonical(&code, &packed), wrong);
        // Nor is a key that goes on after the account.
        let mut longer = key_of(alice());
        longer.push(0);
        assert_eq!(CodeEntriesRow::canonical(&longer, &packed), wrong);
        assert_eq!(CodeEntriesRow::canonical(&[], &packed), wrong);
    }

    /// AN ACCOUNT WHOSE PRIMARY IS 0 IS NO ACCOUNT. An account's primary
    /// is its number with the last byte made zero (`AccountNumber::base`),
    /// so these are account 0 and the numbers 1 to 255, which would be its
    /// numbered accounts. A row of one of them is refused under its own
    /// key, the one key it could stand under, whatever its entries. NO
    /// OTHER NUMBER: 256 is a primary, and its row, the rows of its
    /// numbered accounts and the row of 2^64 - 1 are rows as any. WHERE
    /// THE ACCOUNT IS LOOKED AT: after the format and the key (a row of
    /// such an account under another key is refused for the key), before
    /// anything of the entries (with no entry, with an entry of kind 0,
    /// with a hash of zeros, with a kind twice, the answer is the account).
    #[test]
    fn a_row_of_an_account_whose_primary_is_0_is_refused_after_its_key_and_before_its_entries() {
        const WORDS: &str =
            "CodeEntriesRow is of an account whose primary is 0, which is no account";
        let said = |row: &CodeEntriesRow| checked(row).map_err(|why| why.to_string());
        let refused = |key: &[u8], value: &[u8]| {
            CodeEntriesRow::canonical(key, value).map_err(|why| why.to_string())
        };
        let zeros = [0, 0x22, 0, 0, 0, 0, 0, 0, 0, 0];
        for number in [0u64, 1, 2, 128, 254, 255] {
            let no_account = AccountNumber::new(number);
            assert_eq!(no_account.base().value, 0, "account {number}");
            assert_eq!(key_of(no_account), [&zeros[..], &[number as u8]].concat());
            for entries in [&[(1u8, 0xabu8)][..], &[(1, 0xab), (2, 0xcd)], &[(255, 1)]] {
                assert_eq!(
                    said(&row(no_account, entries)),
                    Err(WORDS.to_string()),
                    "account {number}"
                );
            }
            // after the format: bytes that are no row, under its key
            assert_eq!(
                refused(&key_of(no_account), &[1, 2, 3]),
                Err("CodeEntriesRow has invalid format".to_string())
            );
            // after the key: its row under alice's key, and under the key
            // of another number whose primary is 0
            let packed = psio::to_pssz(&row(no_account, &[(1, 0xab)]));
            for other in [alice(), AccountNumber::new(number ^ 1)] {
                assert_eq!(
                    refused(&key_of(other), &packed),
                    Err("CodeEntriesRow has incorrect key".to_string()),
                    "account {number} under the key of {}",
                    other.value
                );
            }
            // before "no entry", and before every rule of an entry
            for entries in [
                &[][..],
                &[(0u8, 0xabu8)],
                &[(0, 0)],
                &[(1, 0)],
                &[(1, 0xab), (1, 0xab)],
            ] {
                assert_eq!(
                    said(&row(no_account, entries)),
                    Err(WORDS.to_string()),
                    "account {number}: {entries:?}"
                );
            }
        }
        // no other number
        for number in [256u64, 257, 511, 512, 1 << 56, u64::MAX] {
            let one = row(AccountNumber::new(number), &[(1, 0xab)]);
            assert_ne!(one.account.base().value, 0, "account {number}");
            assert_eq!(said(&one), Ok(one.clone()), "account {number}");
        }
    }

    #[test]
    fn a_row_with_no_entry_is_refused() {
        assert_eq!(checked(&row(alice(), &[])), Err(NotCodeEntries::NoEntry));
    }

    #[test]
    fn an_entry_of_kind_0_is_refused() {
        let zero = Err(NotCodeEntries::KindZero);
        assert_eq!(checked(&row(alice(), &[(0, 0xab)])), zero);
        assert_eq!(checked(&row(alice(), &[(0, 0xab), (1, 0xab)])), zero);
    }

    #[test]
    fn an_entry_whose_hash_is_all_zeros_is_refused() {
        let zero = Err(NotCodeEntries::ZeroHash);
        assert_eq!(checked(&row(alice(), &[(1, 0)])), zero);
        assert_eq!(checked(&row(alice(), &[(1, 0xab), (2, 0)])), zero);
        // One byte that is not zero is a hash.
        let mut almost = row(alice(), &[(1, 0)]);
        almost.entries[0].hash[31] = 1;
        assert_eq!(checked(&almost), Ok(almost.clone()));
    }

    #[test]
    fn kinds_that_do_not_strictly_rise_are_refused() {
        let order = Err(NotCodeEntries::KindsNotRising);
        // A kind twice, with the same hash and with another.
        assert_eq!(checked(&row(alice(), &[(1, 0xab), (1, 0xab)])), order);
        assert_eq!(checked(&row(alice(), &[(1, 0xab), (1, 0xcd)])), order);
        // Falling.
        assert_eq!(checked(&row(alice(), &[(2, 0xab), (1, 0xcd)])), order);
        assert_eq!(checked(&row(alice(), &[(1, 1), (3, 3), (2, 2)])), order);
    }

    #[test]
    fn each_rule_is_refused_in_words_of_its_own() {
        // The words are what a node answers and what a service aborts
        // with: they are fixed, each one exactly this.
        let all = [
            (NotCodeEntries::Format, "CodeEntriesRow has invalid format"),
            (NotCodeEntries::Key, "CodeEntriesRow has incorrect key"),
            (
                NotCodeEntries::NoAccount,
                "CodeEntriesRow is of an account whose primary is 0, which is no account",
            ),
            (
                NotCodeEntries::NoEntry,
                "CodeEntriesRow has no entry: an account with no entry has no row",
            ),
            (
                NotCodeEntries::KindZero,
                "CodeEntriesRow has an entry of kind 0: an account's own program is in its code row",
            ),
            (
                NotCodeEntries::ZeroHash,
                "CodeEntriesRow has an entry whose hash is all zeros",
            ),
            (
                NotCodeEntries::KindsNotRising,
                "CodeEntriesRow's kinds do not strictly rise",
            ),
        ];
        for (refusal, words) in all {
            assert_eq!(refusal.to_string(), words);
        }
        let texts: std::collections::BTreeSet<String> =
            all.iter().map(|(refusal, _)| refusal.to_string()).collect();
        assert_eq!(texts.len(), all.len());
    }

    /// BYTES THAT BREAK TWO RULES are answered by the one looked at first:
    /// the format, the key, the account, that there is an entry, and then
    /// entry by entry, of each its kind 0, its hash of zeros, its kind
    /// against the one before. One case for each two rules next to each
    /// other, and the case that tells "entry by entry" from "rule by
    /// rule". (The account's place among them has a test of its own:
    /// `a_row_of_an_account_whose_primary_is_0_is_refused_after_its_key_and_
    /// before_its_entries`.)
    #[test]
    fn a_row_that_breaks_two_rules_is_refused_by_the_first_looked_at() {
        let bob = key_of("bob".parse().unwrap());
        let packed = |row: &CodeEntriesRow| psio::to_pssz(row);
        // the format before the key: bytes that are no row, under a key
        // that is no account's row's
        assert_eq!(
            CodeEntriesRow::canonical(&[], &[1, 2, 3]),
            Err(NotCodeEntries::Format)
        );
        // the key before "no entry": alice's row with no entry, under bob's key
        assert_eq!(
            CodeEntriesRow::canonical(&bob, &packed(&row(alice(), &[]))),
            Err(NotCodeEntries::Key)
        );
        // "no entry" has no rule of an entry to come before. Kind 0 before
        // the hash of zeros, in one entry
        assert_eq!(
            checked(&row(alice(), &[(0, 0)])),
            Err(NotCodeEntries::KindZero)
        );
        // the hash of zeros before the order, in one entry: the second
        // entry here has both
        assert_eq!(
            checked(&row(alice(), &[(2, 0xab), (1, 0)])),
            Err(NotCodeEntries::ZeroHash)
        );
        assert_eq!(
            checked(&row(alice(), &[(2, 0xab), (2, 0)])),
            Err(NotCodeEntries::ZeroHash)
        );
        // ENTRY BY ENTRY: an earlier entry's breach of a later rule comes
        // before a later entry's breach of an earlier one
        assert_eq!(
            checked(&row(alice(), &[(2, 0xab), (1, 0xab), (0, 0xab)])),
            Err(NotCodeEntries::KindsNotRising)
        );
        assert_eq!(
            checked(&row(alice(), &[(1, 0), (0, 0xab)])),
            Err(NotCodeEntries::ZeroHash)
        );
        assert_eq!(
            checked(&row(alice(), &[(2, 0xab), (2, 0xab), (3, 0)])),
            Err(NotCodeEntries::KindsNotRising)
        );
    }

    /// Bytes longer than the longest row are refused for their format,
    /// before they are looked into: here they are a row of 256 entries
    /// that packs well and breaks the order of kinds, which is what would
    /// be answered if they were decoded.
    #[test]
    fn bytes_longer_than_the_longest_row_are_refused_before_they_are_decoded() {
        let mut kinds: Vec<(u8, u8)> = (1..=255u8).map(|kind| (kind, kind)).collect();
        kinds.push((255, 1));
        let long = row(alice(), &kinds);
        let packed = psio::to_pssz(&long);
        assert_eq!(packed.len(), CodeEntriesRow::MAX_PACKED + 38);
        assert_eq!(
            psio::from_pssz::<CodeEntriesRow>(&packed).ok(),
            Some(long.clone()),
            "the bytes are a row that packs"
        );
        assert_eq!(checked(&long), Err(NotCodeEntries::Format));
        // (one entry fewer is looked into, and is refused for what it is)
        kinds.remove(0);
        let at_most = row(alice(), &kinds);
        assert_eq!(psio::to_pssz(&at_most).len(), CodeEntriesRow::MAX_PACKED);
        assert_eq!(checked(&at_most), Err(NotCodeEntries::KindsNotRising));
    }

    #[test]
    fn an_entry_is_found_by_its_kind() {
        let some = row(alice(), &[(1, 9), (7, 8), (255, 1)]);
        assert_eq!(some.entry(1), Some(&hash(9)));
        assert_eq!(some.entry(7), Some(&hash(8)));
        assert_eq!(some.entry(255), Some(&hash(1)));
        assert_eq!(some.entry(0), None);
        assert_eq!(some.entry(2), None);
        assert_eq!(some.entry(254), None);
    }
}
