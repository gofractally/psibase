

use crate as psibase;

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

/// An event as the node's indexer hands it over: who emitted it, its name
/// and its packed argument list
#[derive(
    Debug,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct IndexedEvent {
    pub service: crate::AccountNumber,
    pub r#type: crate::MethodNumber,
    pub data: Vec<u8>,
}

#[crate::service(name = "events", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use super::{EventDb, IndexedEvent};
    use crate::{AccountNumber, Checksum256, MethodNumber};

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
        members: Vec<Vec<u8>>,
        second: u8,
    ) {
        unimplemented!()
    }

    /// Writes an event to the event log
    #[action]
    fn event(db: EventDb, r#type: MethodNumber, rawData: Vec<u8>) -> u64 {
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

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
