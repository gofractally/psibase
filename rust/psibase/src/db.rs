/// Identify database to operate on
///
/// Native functions expose a set of databases which serve
/// various purposes. This enum identifies which database to
/// use when invoking those functions.
#[repr(u32)]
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
#[serde(rename_all = "camelCase")]
pub enum DbId {
    /// Services should store their tables here
    ///
    /// The first 64 bits of the key match the service.
    Service,

    /// Data for RPC
    ///
    /// Write-only during transactions, and read-only during RPC.
    ///
    /// Two kinds of rows live here. What is a node's own (its history
    /// index) an individual node may modify, expire or wipe at will. The
    /// bytes of the chunks the file store keeps in its replicated tier
    /// are not a node's own: a node that followed the chain from its
    /// first block, or was started from an image (a snapshot file), holds
    /// them whole; a snapshot file carries them, and a load checks each
    /// against the state that names it. OPEN: a snapshot that comes from
    /// a peer, and a state delta, carry none of them yet, so a node that
    /// joined by either has the rows that name them and not the bytes.
    ///
    /// The first 64 bits of the key match the service.
    WriteOnly,

    /// Tables used by native code
    ///
    /// This database enforces constraints during write. Only
    /// writable by privileged services, but readable by all
    /// services.
    ///
    /// Some writes to this database indicate chain upgrades. If a
    /// privileged service writes to a table that an older
    /// node version doesn't know about, or writes new fields
    /// to an existing table that an older node doesn't know about,
    /// then that node will reject the write. If the producers
    /// accepted the write into a block, then the node will stop
    /// following the chain until it's upgraded to a newer version.
    Native,

    /// Block log
    ///
    /// Transactions don't have access to this, but RPC does.
    BlockLog,

    /// block signatures
    BlockProof,

    /// Not accessible to WASM. During joint consensus, this holds a
    /// subset of native as of the last irreversible block. Outside
    /// joint consensus, it is empty.
    #[doc(hidden)]
    PrevAuthServices,

    /// What services and the node committed to (`psibase_provable`): a path,
    /// 20 bytes, to the hash of its value, 20 bytes. Not accessible to
    /// WASM: a service adds to it with `merkleSet`, and a query asks the
    /// node for a proof. It is state: in state deltas and in snapshots.
    #[doc(hidden)]
    MerkleRows,

    /// The tree over `MerkleRows` as a node stores it. Not accessible to
    /// WASM, and in no delta and no snapshot: a node can make it from the
    /// rows.
    #[doc(hidden)]
    MerkleTree,

    /// The `events` database of index thread 1
    /// (`rust/node/psinode-native/INDEX-THREADS.md`). Written only by the
    /// index services that run on that thread, which see it as their
    /// standard database and never by this number; read by everything
    /// else, by this number, as the block before left it.
    ///
    /// The number of the database of thread `t` in `indexEvent(gas, t,
    /// ...)` is `16 + t`, for `t` from 1 to 3 (the owner, 2026-12-09:
    /// "mapped to fixed indexes that can be opened by thread number").
    /// [`DbId::events`] and [`DbId::events_thread`] are the one place
    /// that maps a thread to its database. Thread 0 is the history index
    /// and its database is [`DbId::WriteOnly`]; 16 is not a database.
    Events1 = EVENTS_BASE + 1,
    /// The `events` database of index thread 2.
    Events2,
    /// The `events` database of index thread 3.
    Events3,

    /// Data that is not part of consensus
    ///
    /// Only accessible to subjective services during transactions,
    /// but readable by all services during RPC. Doesn't undo
    /// from aborting transactions, aborting blocks, or forking
    /// blocks. Individual nodes may modify this database or wipe
    //  it entirely at will.
    ///
    /// The first 64 bits of the key match the service.
    Subjective = BEGIN_INDEPENDENT,

    /// Subjective tables used by native code
    ///
    /// Not fully implemented yet and not available to services. Doesn't
    /// undo from aborting transactions, aborting blocks, or forking
    /// blocks.
    NativeSubjective,

    /// Data that is not part of consensus and is not preserved when the
    /// server exits
    Session,

    /// Native subjective tables that are not preserved when the server
    /// exits
    NativeSession,

    /// Subjective tables that are local to the transaction/query/callback
    /// context.
    Temporary,

    /// Node records: proofs that blocks are irreversible
    ///
    /// Written by the node when a block becomes irreversible on it; never
    /// by a service. Not part of consensus and not part of the chain's
    /// state. Readable by privileged services in RPC and callback modes.
    ///
    /// Key: the number of the block a proof is of, as in `BlockLog`.
    /// Value: the node's `BlockConfirm` of that block, as it holds it.
    /// A node has a row only for a block it holds a proof of, and drops
    /// rows after a time, except a proof that a producer change rests on.
    /// See `rust/node/psinode-native/LIGHT-RECORDS.md`.
    BlockConfirm = BEGIN_NODE_RECORDS,

    /// Node records: one row for each change of the producers
    ///
    /// Key: the number of the block that started the change. Value:
    /// [`crate::ProducerChangeRecord`]. Kept for good. Written and read as
    /// `BlockConfirm` is.
    ProducerChange,

    /// Node records: the header of the chain's first block (block 2)
    ///
    /// One row; its key is the block's number. Value: the header packed
    /// without `authCode`; its id is the chain id. Written and read as
    /// `BlockConfirm` is.
    FirstBlock,

    /// Node records: one row for each block that reveals a delta set
    ///
    /// Key: the number of the block whose header has `deltaSet`. Value:
    /// [`crate::DeltaRevealRecord`]: the headers from that block to one
    /// the node holds a proof of finality of, and the proof. Kept for
    /// good (`doc/consensus/delta-set-attestation.md`, rule L1). Written
    /// and read as `BlockConfirm` is.
    DeltaReveal,
}

const BEGIN_INDEPENDENT: u32 = 64;
/// The number `events0` would have beside `events1..`; it is not a
/// database of its own (`events0` is `WriteOnly`, 1). The database of
/// index thread `t` (1 to 3) is `EVENTS_BASE + t`.
const EVENTS_BASE: u32 = 16;
const BEGIN_NODE_RECORDS: u32 = 96;

impl DbId {
    /// The number of databases a chain revision holds (C++
    /// `numChainDatabases`): `Service` .. `MerkleTree`.
    pub const NUM_CHAIN_DATABASES: u32 = 8;
    /// The first database that is independent of any revision (C++
    /// `beginIndependent`).
    pub const BEGIN_INDEPENDENT: u32 = BEGIN_INDEPENDENT;
    /// One past the last independent database that outlives the process
    /// (C++ `endPersistent`).
    pub const END_PERSISTENT: u32 = BEGIN_INDEPENDENT + 2;
    /// One past the last independent database (C++ `endIndependent`);
    /// `Temporary` has this number.
    pub const END_INDEPENDENT: u32 = BEGIN_INDEPENDENT + 4;
    /// The first of the node's record databases: written by the node
    /// alone, read by privileged services outside blocks.
    pub const BEGIN_NODE_RECORDS: u32 = BEGIN_NODE_RECORDS;
    /// One past the last of the node's record databases.
    pub const END_NODE_RECORDS: u32 = BEGIN_NODE_RECORDS + 4;

    /// The database with this number, if there is one.
    pub fn from_u32(value: u32) -> Option<DbId> {
        Some(match value {
            0 => DbId::Service,
            1 => DbId::WriteOnly,
            2 => DbId::Native,
            3 => DbId::BlockLog,
            4 => DbId::BlockProof,
            5 => DbId::PrevAuthServices,
            6 => DbId::MerkleRows,
            7 => DbId::MerkleTree,
            17 => DbId::Events1,
            18 => DbId::Events2,
            19 => DbId::Events3,
            64 => DbId::Subjective,
            65 => DbId::NativeSubjective,
            66 => DbId::Session,
            67 => DbId::NativeSession,
            68 => DbId::Temporary,
            96 => DbId::BlockConfirm,
            97 => DbId::ProducerChange,
            98 => DbId::FirstBlock,
            99 => DbId::DeltaReveal,
            _ => return None,
        })
    }

    /// Whether the database is part of a chain revision.
    pub fn is_chain_database(self) -> bool {
        (self as u32) < Self::NUM_CHAIN_DATABASES || self.events_thread().is_some()
    }

    /// How many index threads, and so `events` databases, a chain has:
    /// `events0` to `events3`.
    pub const NUM_INDEX_THREADS: u32 = 4;

    /// The `events` database of index thread `thread`. THE mapping from a
    /// thread to its database (with [`DbId::events_thread`]).
    pub fn events(thread: u32) -> Option<DbId> {
        Some(match thread {
            0 => DbId::WriteOnly,
            1 => DbId::Events1,
            2 => DbId::Events2,
            3 => DbId::Events3,
            _ => return None,
        })
    }

    /// The index thread whose `events` database this is.
    pub fn events_thread(self) -> Option<u32> {
        Some(match self {
            DbId::WriteOnly => 0,
            DbId::Events1 => 1,
            DbId::Events2 => 2,
            DbId::Events3 => 3,
            _ => return None,
        })
    }

    /// Whether the database is one of the node's records.
    pub fn is_node_record(self) -> bool {
        (self as u32) >= Self::BEGIN_NODE_RECORDS && (self as u32) < Self::END_NODE_RECORDS
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(transparent)]
pub struct EventDb(u8);

#[allow(non_upper_case_globals)]
impl EventDb {
    pub const HistoryEvent: EventDb = EventDb(0);
    pub const MerkleEvent: EventDb = EventDb(1);
    pub fn is_history(&self) -> bool {
        self.0 == 0
    }
}
