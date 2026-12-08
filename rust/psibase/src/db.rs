

pub use crate::services::events::EventDb;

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
    /// Individual nodes may modify this database, expire data from this
    /// database, or wipe it entirely at will.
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
}

const BEGIN_INDEPENDENT: u32 = 64;
const BEGIN_NODE_RECORDS: u32 = 96;


impl DbId {
    /// The number of databases a chain revision holds (C++
    /// `numChainDatabases`): `Service` .. `PrevAuthServices`.
    pub const NUM_CHAIN_DATABASES: u32 = 6;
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
    pub const END_NODE_RECORDS: u32 = BEGIN_NODE_RECORDS + 3;

    /// The database with this number, if there is one.
    pub fn from_u32(value: u32) -> Option<DbId> {
        Some(match value {
            0 => DbId::Service,
            1 => DbId::WriteOnly,
            2 => DbId::Native,
            3 => DbId::BlockLog,
            4 => DbId::BlockProof,
            5 => DbId::PrevAuthServices,
            64 => DbId::Subjective,
            65 => DbId::NativeSubjective,
            66 => DbId::Session,
            67 => DbId::NativeSession,
            68 => DbId::Temporary,
            96 => DbId::BlockConfirm,
            97 => DbId::ProducerChange,
            98 => DbId::FirstBlock,
            _ => return None,
        })
    }

    /// Whether the database is part of a chain revision.
    pub fn is_chain_database(self) -> bool {
        (self as u32) < Self::NUM_CHAIN_DATABASES
    }

    /// Whether the database is one of the node's records.
    pub fn is_node_record(self) -> bool {
        (self as u32) >= Self::BEGIN_NODE_RECORDS && (self as u32) < Self::END_NODE_RECORDS
    }
}
