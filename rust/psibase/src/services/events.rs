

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

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}

/// How a package's install script (`postinstall`, JSON packed by the
/// service's schema) writes a group's members: lists of column NUMBERS.
#[test]
fn group_members_in_an_install_script_are_lists_of_numbers() {
    use crate::ToServiceSchema;
    let mut schemas = crate::SchemaMap::new();
    schemas.insert(SERVICE, std::sync::Arc::new(Wrapper::schema()));
    let pack = |members: &str| {
        let text = format!(
            r#"{{"sender":"tokens","service":"events","method":"addGroupIndex","data":{{"db":0,"service":"tokens","event":"transferred","name":"any_address","members":{members},"second":0}}}}"#
        );
        let action: crate::PrettyAction = psio::from_ijson(&text).unwrap();
        action.to_action(&schemas)
    };
    let action = pack("[[1,2,5,7],[3,4,6,8]]").unwrap();
    let args = psio::from_pssz::<action_structs::addGroupIndex>(&action.rawData).unwrap();
    assert_eq!(args.members, vec![vec![1u16, 2, 5, 7], vec![3, 4, 6, 8]]);
    assert_eq!(args.name, "any_address");
    assert_eq!(args.second, 0);
    // Hex text is bytes' form, and these are not bytes: refused
    assert!(pack(r#"["01020507","03040608"]"#).is_err());
}
