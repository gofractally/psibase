#[crate::service(name = "db", dispatch = false, psibase_mod = "crate")]
#[allow(unused_variables)]
mod service {
    use crate::DbId;
    #[action]
    fn open(db: DbId, prefix: Vec<u8>, mode: u8) -> u32 {
        unimplemented!()
    }

    /// The header of block `blockNum`, or nothing if the block log does
    /// not hold that block. In a query only.
    #[action]
    fn blockHeader(blockNum: u32) -> Option<crate::services::db::BlockHeaderRead> {
        unimplemented!()
    }

    /// The headers of up to `count` blocks from `first` on, in order. It
    /// stops at the first block the log does not hold. In a query only.
    #[action]
    fn blockHeaders(first: u32, count: u32) -> Vec<crate::services::db::BlockHeaderRead> {
        unimplemented!()
    }

    /// The oldest and the newest block the block log holds, or nothing if
    /// it is empty. In a query only.
    #[action]
    fn blockRange() -> Option<crate::services::db::BlockLogRange> {
        unimplemented!()
    }
}

/// What any service may have of a block in the block log (C++
/// `SystemService::BlockHeaderRead`): its id, its packed header and how
/// large the block's row is.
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
pub struct BlockHeaderRead {
    pub id: crate::Checksum256,
    pub header: Vec<u8>,
    pub size: u32,
}

/// The oldest and the newest block the block log holds (C++
/// `SystemService::BlockLogRange`).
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
pub struct BlockLogRange {
    pub first: u32,
    pub last: u32,
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
