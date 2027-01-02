/// An event as the node's indexer hands it over: who emitted it, its name
/// and its packed argument list
#[derive(
    Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde,
)]
pub struct IndexedEvent {
    pub service: crate::AccountNumber,
    pub r#type: crate::MethodNumber,
    pub data: Vec<u8>,
}

#[crate::service(name = "events", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use super::IndexedEvent;
    use crate::{AccountNumber, Checksum256, EventDb, MethodNumber};

    #[action]
    fn init() {
        unimplemented!()
    }

    #[action]
    fn addIndex(db: EventDb, service: AccountNumber, event: MethodNumber, column: u8) {
        unimplemented!()
    }

    /// Requests an index over two columns (see Events.hpp): what
    /// `any_account = ? AND second = ?` is answered from.
    #[action]
    fn addCompositeIndex(
        db: EventDb,
        service: AccountNumber,
        event: MethodNumber,
        column: u8,
        second: u8,
    ) {
        unimplemented!()
    }

    /// Declares a column group (see Events.hpp): a name for "any of
    /// these tuples of columns". `<name>_0 = ? AND ... AND <name>_{k-1} = ?
    /// AND <second> = ?` is answered from the members' indexes, merged in
    /// row order; until they are built it is refused.
    #[action]
    fn addGroupIndex(
        db: EventDb,
        service: AccountNumber,
        event: MethodNumber,
        name: String,
        members: Vec<Vec<u16>>,
        second: u8,
    ) {
        unimplemented!()
    }

    /// Writes an event to the event log
    #[action]
    fn event(db: EventDb, r#type: MethodNumber, rawData: Vec<u8>) -> u64 {
        unimplemented!()
    }

    /// Appends a leaf to the block's merkle tree and returns its place in
    /// it. From the merkle service and nobody else.
    #[action]
    fn merkleLeaf(leaf: Checksum256) -> u32 {
        unimplemented!()
    }

    /// Whether a merkle event can be emitted now: false only in the
    /// transactions of a boot that come before this service's `init` and
    /// its first block.
    #[action]
    fn merkleOpen() -> bool {
        unimplemented!()
    }

    #[action]
    fn saveMerkle() -> Checksum256 {
        unimplemented!();
    }

    #[action]
    fn startBlock() {
        unimplemented!()
    }

    /// Asks to be called at the start of each block, or no more. From the
    /// merkle service and nobody else.
    #[action]
    fn callAtBlockStart(enable: bool) {
        unimplemented!()
    }

    #[action]
    fn sync() {
        unimplemented!()
    }

    /// History events of the block being built or validated, from the
    /// node's indexer thread and nobody else
    #[action]
    #[pssz(max_dynamic_data = 4294967295)]
    fn deliver(blockNum: u32, first: u32, events: Vec<IndexedEvent>) {
        unimplemented!()
    }
}
