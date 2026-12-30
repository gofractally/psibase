//! The validation side of `ForkDb.hpp` that executing a received block
//! needs (`:26-537`, `:1156-1252`): the producer schedule and auth state a
//! header chain implies (`ProducerSet`, `BlockAuthState`,
//! `BlockHeaderState`), the verification of a block's signature and of its
//! transactions' proofs, `execute_block`, and the state checksum.
//!
//! The fork database itself (the tree of states, fork choice, commit,
//! pruning) is plan T14 and is not here: [`execute_block`] takes the state
//! of the block before and returns the state of the block.

use crate::block_context::{BlockContext, StatedGas};
use crate::db::{ConstRevisionPtr, Database, WriterPtr};
use crate::error::{check, Error, Result};
use crate::header_validation::{check_announced_limits, copy_services, update_services};
use crate::prover::{CheckedProver, FixedProver, Prover};
use crate::system_context::SystemContext;
use crate::verify_prover::{ListedState, VerifyProver};
use psibase as nt;
use psibase::{
    AccountNumber, Block, BlockHeader, BlockHeaderAuthAccount, BlockHeaderWasmConfig, BlockInfo,
    BlockNum, BlockSignatureInfo, Checksum256, Claim, Consensus, ConsensusData, DbId,
    JointConsensus, KvMerkle, SignedBlock, SignedTransaction, StateChecksum, StatusRow,
    TransactionTrace,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::rc::Rc;

// Snapshots (plan T26): `LightHeaderState`, `SnapshotLoader`,
// `SnapshotSender` and the `ForkDb` members that use them. A child module
// in a file of its own: it uses this class's private members.
#[path = "fork_db_snapshot.rs"]
mod snapshot;
pub use snapshot::{
    check_named_write_only_row, consensus_state_hash, first_replicated_chunk_without_bytes,
    is_block_data_of, named_write_only_rows, replicated_bytes_db, replicated_chunk_count,
    verify_state_limits, KeyRange, KeyRanges, LightHeaderState, LightVerify, SnapshotLoader,
    SnapshotPart, SnapshotSender, HEADERS_OVER_BUDGET, HEADER_CARRIES_BODY, HEADER_DOES_NOT_LINK,
    LIMITS_NO_BLOCK_WROTE, MAX_UNVERIFIED_HEADER_BYTES, NOT_A_CHUNK_ROW, NOT_A_NAMED_CHUNK,
    NOT_BLOCK_DATA,
};

// The node's records for a light client (`LIGHT-RECORDS.md`). A child
// module for the same reason.
#[path = "fork_db_light_records.rs"]
mod light_records;
pub use light_records::{
    check_producer_change_shape, confirm_block_num, light_header_bytes, light_header_of,
    read_light_header, AggregateConfirmBytes, BlockConfirmBytes, BlockDataVerifyFn,
    ConfirmVerifyFn, LightVerifyFn, PendingLightRecords, ProducerConfirmBytes,
    DEFAULT_CONFIRM_RETENTION_SECS, MAX_FINALITY_DISTANCE,
};

/// C++ `getBlockNum(id)`: the number is the first four bytes of an id.
pub fn get_block_num(id: &Checksum256) -> BlockNum {
    psibase::get_block_num(id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsensusAlgorithm {
    Cft,
    Bft,
}

/// C++ `ProducerSet`: the producers of one consensus configuration, in
/// `AccountNumber` order (which is the order a BFT leader is chosen in), and
/// the services that verify their signatures.
pub struct ProducerSet {
    pub algorithm: ConsensusAlgorithm,
    pub active_producers: BTreeMap<AccountNumber, Claim>,
    /// Holds the services that can be used to verify producer signatures.
    pub auth_state: RefCell<Option<Rc<BlockAuthState>>>,
    /// The consensus the set is of (of a set made of producers alone:
    /// those, with no verify service). What a header's change is held
    /// against (header-v2.md, L5).
    pub consensus: Consensus,
}

impl Default for ProducerSet {
    fn default() -> ProducerSet {
        ProducerSet {
            // (The C++ leaves it uninitialized; nothing reads it for an
            // empty set.)
            algorithm: ConsensusAlgorithm::Cft,
            active_producers: BTreeMap::new(),
            auth_state: RefCell::new(None),
            consensus: Consensus::default(),
        }
    }
}

impl ProducerSet {
    pub fn new(data: &ConsensusData) -> ProducerSet {
        let (algorithm, prods) = match data {
            ConsensusData::CftConsensus(c) => (ConsensusAlgorithm::Cft, &c.producers),
            ConsensusData::BftConsensus(c) => (ConsensusAlgorithm::Bft, &c.producers),
        };
        // C++ `flat_map::adopt_sequence`: sorted, the first of equal names
        // kept.
        let mut active_producers = BTreeMap::new();
        for producer in prods {
            active_producers
                .entry(producer.name)
                .or_insert_with(|| producer.auth.clone());
        }
        ProducerSet {
            algorithm,
            active_producers,
            auth_state: RefCell::new(None),
            consensus: Consensus {
                data: data.clone(),
                ..Consensus::default()
            },
        }
    }
    pub fn of_consensus(consensus: &Consensus) -> ProducerSet {
        let mut result = ProducerSet::new(&consensus.data);
        result.consensus = consensus.clone();
        result
    }
    pub fn is_producer(&self, producer: AccountNumber) -> bool {
        self.active_producers.contains_key(&producer)
    }
    pub fn get_index(&self, producer: AccountNumber) -> Option<usize> {
        self.active_producers
            .keys()
            .position(|name| *name == producer)
    }
    pub fn get_index_with_claim(&self, producer: AccountNumber, claim: &Claim) -> Option<usize> {
        match self.active_producers.get(&producer) {
            Some(found) if found == claim => self.get_index(producer),
            _ => None,
        }
    }
    pub fn get_claim(&self, producer: AccountNumber) -> Option<Claim> {
        self.active_producers.get(&producer).cloned()
    }
    pub fn size(&self) -> usize {
        self.active_producers.len()
    }
    pub fn threshold(&self) -> usize {
        match self.algorithm {
            ConsensusAlgorithm::Cft => self.active_producers.len() / 2 + 1,
            #[cfg(feature = "consensus-mutations")]
            ConsensusAlgorithm::Bft if crate::clock::mutation::weak_quorum() => {
                self.active_producers.len() / 3 + 1
            }
            ConsensusAlgorithm::Bft => self.active_producers.len() * 2 / 3 + 1,
        }
    }
    pub fn weak_threshold(&self) -> usize {
        match self.algorithm {
            ConsensusAlgorithm::Cft => 1,
            // C++: (n + 2) / 3
            ConsensusAlgorithm::Bft => self.active_producers.len().div_ceil(3),
        }
    }
    fn auth_state(&self) -> Option<Rc<BlockAuthState>> {
        self.auth_state.borrow().clone()
    }
}

impl std::fmt::Display for ProducerSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.algorithm {
            ConsensusAlgorithm::Cft => "CFT:",
            ConsensusAlgorithm::Bft => "BFT:",
        })?;
        f.write_str("[")?;
        for (i, name) in self.active_producers.keys().enumerate() {
            if i != 0 {
                f.write_str(",")?;
            }
            write!(f, "{name}")?;
        }
        f.write_str("]")
    }
}

/// A state that is taken as the state of `head` (a store that is opened, a
/// snapshot, a state that is signed): the head's header has the root of
/// the deployment tree (`header_validation::deployment_root`), the head's
/// id is that header's, and the root row of the state's tree names that
/// root. The root row is all that is compared: the tree's other rows are
/// not walked here.
///
/// WHOSE FAULT A FAILURE IS depends on who put the rows there. Here it is
/// a plain refusal, which is right for a snapshot that is loaded, from a
/// peer or from a file: the state that is asked is this node's own rows
/// with the snapshot's put on top of them (a loader starts from the state
/// of the block the node had committed, `LightHeaderState::revision`), and
/// the refusal is laid to what came. A state that state deltas make is
/// the same kind, and is held to the same three conditions in plain words
/// by `state_deltas.rs`. A state of this node's own store, which nobody
/// else wrote, is asked through [`check_own_deployment_head`].
pub fn check_deployment_head(db: &Database, head: &BlockInfo) -> Result<()> {
    let root = crate::header_validation::deployment_root(&head.header)?;
    check(
        psibase::block_id(&head.header) == head.blockId,
        "deployment header differs from head id",
    )?;
    crate::deployments::check_root(db, root)
}

/// [`check_deployment_head`] of a state of this node's own store: what the
/// store has for a block it executed or took. Nobody else wrote that
/// state, so one that fails the check is damage to this node's own state,
/// whoever made the node look at it: it is the store's failure
/// ([`Error::Storage`]). What a node then does is not the same on every
/// road:
///
/// - At start it does not start.
/// - Met by a peer's signature of the state, or by the checksum a commit
///   has the node sign, the block is named as what the store failed under
///   ([`ForkDb::status_of_stored`]) and the node leaves its loop in that
///   turn (psinode `tests/store_failure_stop.rs` runs the loop on the
///   checksum). The node does not tell the class where it answers a peer
///   (psinode `Node::recv`): before it stops, the sender of the signature
///   is disconnected and the error is counted as that peer's.
/// - Met where a peer that asks to be brought up by a snapshot is
///   answered (`get_last_snapshot_id`, `get_next_light_header_num`),
///   nothing is named and the node does NOT stop: the peer that asked is
///   disconnected, the error is counted as its own, and so is the next
///   peer that asks.
fn check_own_deployment_head(db: &Database, head: &BlockInfo) -> Result<()> {
    check_deployment_head(db, head).map_err(crate::deployments::own)
}

/// What stops the reading of the status of a state of this node's own
/// store, where the state is there: it has no status row, or one that
/// does not decode or has no head. The node wrote that row at the end of
/// the block, so it is damage to this node's own state and leaves as the
/// store's failure ([`Error::Storage`]), as a state that is not the state
/// of its head does ([`check_own_deployment_head`], whose error is the
/// store's already and passes as it is).
///
/// EVERY plain error of that reading is turned, whatever its cause: also
/// one the database gives for what was ASKED of it (a session that is not
/// open, a key that may not be read), which is the doing of the one who
/// asked and no damage. The match is not made narrower by the cause,
/// because a row that does not decode comes with that same cause
/// (`Database::kv_get`). So this is right only for a reading that cannot
/// be refused for what it asks. The one today, [`ForkDb::get_status`],
/// opens its own read session and reads the one key the node names; a
/// reading that takes a key or a session from somebody else must not
/// pass its errors through here.
fn own_state(error: Error) -> Error {
    match error {
        Error::Other(text) => Error::Storage(format!("stored state: {}", &*text)),
        other => other,
    }
}

fn read_status(db: &Database) -> Result<Option<StatusRow>> {
    Ok(db.kv_get::<StatusRow, _>(StatusRow::DB, &nt::status_key())?)
}

/// C++ `BlockAuthState`: the auth-service database as of a header, and what
/// it was built from.
pub struct BlockAuthState {
    pub revision: ConstRevisionPtr,
    pub services: Vec<BlockHeaderAuthAccount>,
    pub wasm_config: BlockHeaderWasmConfig,
}

impl BlockAuthState {
    /// What a check of a producer's claim is handed: the state, and the
    /// list it was made from (doc/consensus/claims-build.md, 5.3).
    pub fn listed(&self) -> ListedState {
        ListedState::new(self.revision.clone(), &self.services)
    }

    /// Reads the next or current state out of a chain state (`db` has a
    /// session).
    pub fn read(system_context: &SystemContext, writer: &WriterPtr, db: &Database) -> Result<Self> {
        let mut result = BlockAuthState {
            revision: system_context.shared_database.empty_revision(),
            services: Vec::new(),
            wasm_config: BlockHeaderWasmConfig::default(),
        };
        if let Some(status) = read_status(db)? {
            let dst = Database::new(
                system_context.shared_database.clone(),
                result.revision.clone(),
            );
            let _session = dst.start_write(writer.clone())?;
            let consensus = match &status.consensus.next {
                Some(next) => &next.consensus,
                None => &status.consensus.current,
            };
            result.services = consensus.services.clone();
            result.wasm_config = consensus.wasmConfig.clone();
            copy_services(&dst, db, &result.services, &result.wasm_config)?;
            result.revision = dst.get_modified_revision()?;
        }
        Ok(result)
    }

    /// Loads the current state: `revision` is what `prevAuthServices` holds.
    /// The verify services and the limits for proofs are the current
    /// consensus's, so that a header which announces them again is no
    /// change of them (`get_updated_auth_services`).
    pub fn load_current(
        system_context: &SystemContext,
        db: &Database,
        revision: Option<ConstRevisionPtr>,
    ) -> Result<Self> {
        let mut result = BlockAuthState {
            revision: revision.unwrap_or_else(|| system_context.shared_database.empty_revision()),
            services: Vec::new(),
            wasm_config: BlockHeaderWasmConfig::default(),
        };
        if let Some(status) = read_status(db)? {
            let current = status.consensus.current;
            result.services = current.services;
            result.wasm_config = current.wasmConfig;
        }
        Ok(result)
    }

    pub fn get_updated_auth_services<'a>(&self, header: &'a BlockHeader) -> Option<&'a Consensus> {
        match &header.newConsensus {
            Some(result)
                if result.services != self.services || result.wasmConfig != self.wasm_config =>
            {
                Some(result)
            }
            _ => None,
        }
    }

    /// The state after `header`, which is `prev` unless the header changes
    /// the services or their wasm configuration; then the header must carry
    /// the code that is new.
    pub fn next(
        system_context: &SystemContext,
        writer: &WriterPtr,
        prev: &Rc<BlockAuthState>,
        header: &BlockHeader,
    ) -> Result<Rc<BlockAuthState>> {
        if let Some(new_consensus) = prev.get_updated_auth_services(header) {
            // The limits first, before the header is asked for its code:
            // a header that fails on both is refused in the words of its
            // limits, whether it carries too little code or none
            // (`update_services` asks them again, before it reads any).
            check_announced_limits(&prev.wasm_config, &new_consensus.wasmConfig)
                .map_err(Error::msg)?;
            let Some(auth_code) = &header.authCode else {
                return Err(Error::msg(
                    "code must be provided when changing auth services",
                ));
            };
            let db = Database::new(
                system_context.shared_database.clone(),
                prev.revision.clone(),
            );
            let _session = db.start_write(writer.clone())?;
            update_services(
                &db,
                &prev.services,
                &prev.wasm_config,
                &new_consensus.services,
                &new_consensus.wasmConfig,
                auth_code,
            )?;
            Ok(Rc::new(BlockAuthState {
                revision: db.get_modified_revision()?,
                services: new_consensus.services.clone(),
                wasm_config: new_consensus.wasmConfig.clone(),
            }))
        } else {
            check(header.authCode.is_none(), "authCode unexpected")?;
            Ok(prev.clone())
        }
    }
}

/// C++ `BuildStateChecksum`: the `KvMerkle` roots of `service` and `native`
/// of a revision: what producers sign at a checkpoint.
pub fn build_state_checksum(
    system_context: &SystemContext,
    revision: &ConstRevisionPtr,
) -> Result<StateChecksum> {
    let db = Database::new(system_context.shared_database.clone(), revision.clone());
    let _session = db.start_read()?;
    let events = hash_events(&db)?;
    Ok(StateChecksum::with_events(
        hash_database(&db, DbId::Service)?,
        hash_database(&db, DbId::Native)?,
        events.roots,
        events.rows,
    ))
}

/// The `events` databases a state checksum and a snapshot cover: those of
/// index threads 1 to 3, in this order. Not `events0` (`writeOnly`), which
/// is not the same on every node.
pub const SNAPSHOT_EVENTS_DBS: [DbId; 3] = [DbId::Events1, DbId::Events2, DbId::Events3];

/// The rows of an `events` database, from the first key at or after
/// `from`, in key order, until `each` says stop (false). Every row the
/// state holds: a row of the table of failed events is state until the
/// block that removes it (`index_threads::remove_erased`), the same block
/// on every node, so nothing is left out here.
pub fn events_rows(
    database: &Database,
    db: DbId,
    from: &[u8],
    each: &mut dyn FnMut(&[u8], &[u8]) -> Result<bool>,
) -> Result<()> {
    let mut key = from.to_vec();
    while let Some(kv) = database.kv_greater_equal_raw(db, &key, 0)? {
        if !each(&kv.key, &kv.value)? {
            break;
        }
        key = kv.key;
        key.push(0);
    }
    Ok(())
}

/// What [`hash_events`] found.
pub struct EventsHash {
    /// The root of each of [`SNAPSHOT_EVENTS_DBS`].
    pub roots: [Checksum256; 3],
    /// How many rows each has.
    pub rows: [u64; 3],
}

/// The `KvMerkle` root of each `events` database: of every row it holds,
/// in key order, as `hash_database` does for `service` and `native`.
pub fn hash_events(database: &Database) -> Result<EventsHash> {
    let mut found = EventsHash {
        roots: [Checksum256::default(); 3],
        rows: [0; 3],
    };
    for (i, db) in SNAPSHOT_EVENTS_DBS.into_iter().enumerate() {
        let mut merkle = KvMerkle::new();
        let mut rows = 0;
        events_rows(database, db, &[], &mut |key, value| {
            merkle
                .push(key, value)
                .map_err(|e| Error::msg(e.to_string()))?;
            rows += 1;
            Ok(true)
        })?;
        found.roots[i] = merkle.root();
        found.rows[i] = rows;
    }
    Ok(found)
}

/// `BuildStateChecksum::hash`: every row of `db` in key order.
pub fn hash_database(database: &Database, db: DbId) -> Result<Checksum256> {
    let mut merkle = KvMerkle::new();
    let mut key = Vec::new();
    while let Some(kv) = database.kv_greater_equal_raw(db, &key, 0)? {
        merkle
            .push(&kv.key, &kv.value)
            .map_err(|e| Error::msg(e.to_string()))?;
        key = kv.key;
        key.push(0);
    }
    Ok(merkle.root())
}

/// C++ `BlockHeaderState`: a block's header with the producer schedule and
/// auth state in force for it, and its state once it has been executed.
#[derive(Clone)]
pub struct BlockHeaderState {
    pub info: BlockInfo,
    /// `None` if the block has not been executed.
    pub revision: Option<ConstRevisionPtr>,
    /// The producer set for this block.
    pub producers: Rc<ProducerSet>,
    pub next_producers: Option<Rc<ProducerSet>>,
    /// Only valid if `next_producers` is set.
    pub next_producers_block_num: BlockNum,
    /// Set if this block or an ancestor failed validation.
    pub invalid: bool,
}

impl BlockHeaderState {
    /// The state before the first block of a chain. Follow with
    /// [`BlockHeaderState::load_auth_state`] once `revision` is set, as
    /// `ForkDb`'s constructor does.
    pub fn initial() -> BlockHeaderState {
        let mut info = BlockInfo::default();
        info.header.blockNum = 1;
        BlockHeaderState {
            info,
            revision: None,
            producers: Rc::new(ProducerSet::default()),
            next_producers: None,
            next_producers_block_num: 0,
            invalid: false,
        }
    }

    /// Loads a state from the database. Follow with `init_auth_state` or
    /// `load_auth_state`.
    pub fn from_revision(
        info: BlockInfo,
        system_context: &SystemContext,
        revision: ConstRevisionPtr,
    ) -> Result<BlockHeaderState> {
        // Reads the active producer set from the database
        let db = Database::new(system_context.shared_database.clone(), revision.clone());
        let _session = db.start_read()?;
        // (Every caller passes a state of this node's own store.)
        check_own_deployment_head(&db, &info)?;
        let mut result = BlockHeaderState {
            info,
            revision: Some(revision),
            producers: Rc::new(ProducerSet::default()),
            next_producers: None,
            next_producers_block_num: 0,
            invalid: false,
        };
        if let Some(status) = read_status(&db)? {
            result.producers = Rc::new(ProducerSet::of_consensus(&status.consensus.current));
            if let Some(next) = &status.consensus.next {
                result.next_producers = Some(Rc::new(ProducerSet::of_consensus(&next.consensus)));
                result.next_producers_block_num = next.blockNum;
            }
        }
        Ok(result)
    }

    /// The state of a block that follows `prev`, from its header alone.
    /// Handling of the producer schedule must match
    /// `BlockContext::write_revision`.
    pub fn next(
        system_context: &SystemContext,
        writer: &WriterPtr,
        prev: &BlockHeaderState,
        info: BlockInfo,
        revision: Option<ConstRevisionPtr>,
    ) -> Result<BlockHeaderState> {
        // Every header has the root of the deployment tree, the first
        // block's too: a block without it gets no state, and so is never
        // executed. (Where a block arrives, `insert_decoded`, the block
        // itself is kept before this is asked, as before any failure
        // here: it stays known, with no state, until it is collected.)
        crate::header_validation::deployment_root(&info.header)?;
        let mut result = BlockHeaderState {
            info,
            revision,
            producers: prev.producers.clone(),
            next_producers: prev.next_producers.clone(),
            next_producers_block_num: prev.next_producers_block_num,
            invalid: false,
        };
        if prev.ends_joint_consensus() {
            result.producers = result.next_producers.take().expect("ends joint consensus");
        }
        if let Some(new_consensus) = &result.info.header.newConsensus {
            // One change at a time (header-v2.md, L6), and it changes
            // one thing (L5).
            check(
                result.next_producers.is_none(),
                crate::header_validation::CHANGE_PENDING,
            )?;
            crate::header_validation::check_consensus_change(
                &result.producers.consensus,
                new_consensus,
            )?;
            // The state the header changes is the current set's, which
            // is what the producer compared with when it listed
            // `authCode` (`update_auth_services`).
            let base_auth_state = result.producers.auth_state();
            let next_producers = Rc::new(ProducerSet::of_consensus(new_consensus));
            result.next_producers = Some(next_producers.clone());
            if let Some(auth_state) = base_auth_state {
                *next_producers.auth_state.borrow_mut() = Some(BlockAuthState::next(
                    system_context,
                    writer,
                    &auth_state,
                    &result.info.header,
                )?);
            } else {
                result.load_auth_state(system_context, writer)?;
            }
            // N.B. joint consensus with two identical producer sets is
            // functionally indistinguishable from non-joint consensus.
            result.next_producers_block_num = result.info.header.blockNum;
        }
        Ok(result)
    }

    /// `init_auth_state` and `load_auth_state` are for states loaded from
    /// the database. `init_auth_state` is preferred because it saves space.
    pub fn init_auth_state(
        &self,
        system_context: &SystemContext,
        writer: &WriterPtr,
        prev: &BlockHeaderState,
    ) -> Result<()> {
        let inherited = if prev.ends_joint_consensus() {
            prev.next_producers
                .as_ref()
                .and_then(|next| next.auth_state())
        } else {
            prev.producers.auth_state()
        };
        *self.producers.auth_state.borrow_mut() = inherited;
        if let Some(next_producers) = &self.next_producers {
            if self.producers.auth_state().is_some() {
                let prev_auth_state = prev
                    .next_producers
                    .as_ref()
                    .unwrap_or(&prev.producers)
                    .auth_state()
                    .ok_or_else(|| Error::msg("Auth services not loaded"))?;
                *next_producers.auth_state.borrow_mut() = Some(BlockAuthState::next(
                    system_context,
                    writer,
                    &prev_auth_state,
                    &self.info.header,
                )?);
            } else {
                self.load_auth_state(system_context, writer)?;
            }
        } else {
            check(self.info.header.authCode.is_none(), "Unexpected authCode")?;
        }
        Ok(())
    }

    pub fn load_auth_state(
        &self,
        system_context: &SystemContext,
        writer: &WriterPtr,
    ) -> Result<()> {
        let Some(revision) = &self.revision else {
            return Err(Error::msg("the state of the block is not known"));
        };
        let db = Database::new(system_context.shared_database.clone(), revision.clone());
        let _session = db.start_read()?;
        let auth_state = Rc::new(BlockAuthState::read(system_context, writer, &db)?);
        match &self.next_producers {
            Some(next_producers) => {
                *next_producers.auth_state.borrow_mut() = Some(auth_state);
                *self.producers.auth_state.borrow_mut() =
                    Some(Rc::new(BlockAuthState::load_current(
                        system_context,
                        &db,
                        db.get_prev_auth_services()?,
                    )?));
            }
            None => *self.producers.auth_state.borrow_mut() = Some(auth_state),
        }
        Ok(())
    }

    pub fn read_state(&self, system_context: &SystemContext) -> Result<JointConsensus> {
        let Some(revision) = &self.revision else {
            return Err(Error::msg("the state of the block is not known"));
        };
        let db = Database::new(system_context.shared_database.clone(), revision.clone());
        let _session = db.start_read()?;
        Ok(read_status(&db)?.map(|s| s.consensus).unwrap_or_default())
    }

    pub fn ends_joint_consensus(&self) -> bool {
        self.next_producers.is_some() && self.info.header.commitNum >= self.next_producers_block_num
    }

    /// The claim for an immediate successor of this block.
    pub fn get_next_producer_claim(&self, producer: AccountNumber) -> Option<Claim> {
        // N.B. The producers that may confirm a block are not necessarily
        // the same as the producers that may produce a block. In
        // particular, new joint producers are included in the confirm set,
        // but NOT in the producer set.
        if self.next_producers.is_none()
            || self.info.header.commitNum < self.next_producers_block_num
        {
            if self.producers.size() == 0 && self.next_producers.is_none() {
                debug_assert_eq!(self.block_num(), 1);
                return Some(Claim::default());
            }
            if let Some(result) = self.producers.get_claim(producer) {
                return Some(result);
            }
        }
        if let Some(next_producers) = &self.next_producers {
            if let Some(result) = next_producers.get_claim(producer) {
                return Some(result);
            }
        }
        None
    }

    /// The auth state of the producers in office, with its list: what a
    /// check of one of their claims is handed.
    pub fn get_prods_auth_revision(&self) -> Result<ListedState> {
        match self.producers.auth_state() {
            Some(auth_state) => Ok(auth_state.listed()),
            None => Err(Error::msg(
                "Auth services not loaded (this should only be possible for blocks that are \
                 already committed, which we shouldn't need signatures for...)",
            )),
        }
    }

    /// The auth state the block after this one is signed under, with its
    /// list.
    pub fn get_next_auth_revision(&self) -> Result<ListedState> {
        if self.ends_joint_consensus() {
            self.next_producers
                .as_ref()
                .and_then(|next| next.auth_state())
                .map(|auth_state| auth_state.listed())
                .ok_or_else(|| Error::msg("Auth services not loaded"))
        } else {
            self.get_prods_auth_revision()
        }
    }

    /// The auth state, with its list, of the producer set in which
    /// `producer` has `claim`.
    pub fn get_auth_revision(&self, producer: AccountNumber, claim: &Claim) -> Result<ListedState> {
        if self
            .producers
            .get_index_with_claim(producer, claim)
            .is_some()
        {
            return self.get_prods_auth_revision();
        }
        if let Some(next_producers) = &self.next_producers {
            if next_producers
                .get_index_with_claim(producer, claim)
                .is_some()
            {
                return next_producers
                    .auth_state()
                    .map(|auth_state| auth_state.listed())
                    .ok_or_else(|| Error::msg("Auth services not loaded"));
            }
        }
        Err(Error::msg(format!(
            "{producer} is not an active producer at block {}",
            psio::hex::to_hex(self.info.blockId)
        )))
    }

    /// The block that finalizes a swap to a new producer set needs to
    /// contain proof that the block that started the switch is irreversible.
    pub fn needs_irreversible_signature(&self) -> bool {
        self.ends_joint_consensus()
    }

    pub fn single_producer(&self) -> bool {
        if self.producers.size() == 1 {
            self.next_producers.is_none()
        } else if self.producers.size() == 0 {
            match &self.next_producers {
                None => true,
                Some(next) => next.size() == 1 && next.is_producer(self.info.header.producer),
            }
        } else {
            false
        }
    }

    pub fn block_num(&self) -> BlockNum {
        self.info.header.blockNum
    }
    pub fn block_id(&self) -> &Checksum256 {
        &self.info.blockId
    }
}

/// C++ `ForkDb::validateBlockSignature`: the signature of a block is
/// verified by the listed code its producer's claim names, as the block
/// before it defines both, in the auth revision of that block and under
/// that revision's list. Returns the claim.
// TODO (C++): somehow prevent poisoning the cache if a malicious peer
// sends a correct block with the wrong signature.
pub fn validate_block_signature(
    system_context: &Rc<SystemContext>,
    prev: &BlockHeaderState,
    info: &BlockInfo,
    signature: &[u8],
) -> Result<Claim> {
    let prover = VerifyProver::new(
        system_context,
        &prev.get_next_auth_revision()?,
        signature.to_vec(),
    )?;
    let Some(claim) = prev.get_next_producer_claim(info.header.producer) else {
        return Err(Error::msg("Invalid producer for block"));
    };
    prover.prove(&BlockSignatureInfo::new(&info.blockId).data, &claim)?;
    log::debug!(
        target: "block",
        "{}: the producer's signature verifies: {} bytes, held to the claim of {} (code {}, {} bytes)",
        block_text(&info.header, &info.blockId),
        signature.len(),
        info.header.producer,
        psio::hex::to_hex(claim.verifier),
        claim.rawData.len()
    );
    Ok(claim)
}

/// The claim a commit to a delta set of `producer` is signed with, in a
/// block that follows `prev` (C1): the producer's key in the set the
/// block is made under, and in the next set if it is in that one only.
pub fn delta_commit_claim(prev: &BlockHeaderState, producer: AccountNumber) -> Option<Claim> {
    let next = prev
        .next_producers
        .as_ref()
        .and_then(|next| next.active_producers.get(&producer));
    if prev.ends_joint_consensus() {
        return next.cloned();
    }
    prev.producers
        .active_producers
        .get(&producer)
        .or(next)
        .cloned()
}

/// C1: the signature of a commit to a delta set, by the listed code the
/// producer's claim names, in the auth revision of the block before.
pub fn validate_delta_commit_signature(
    system_context: &Rc<SystemContext>,
    prev: &BlockHeaderState,
    commit: &psibase::DeltaCommit,
) -> Result<()> {
    let Some(claim) = delta_commit_claim(prev, commit.producer) else {
        return Err(Error::msg(format!(
            "delta commit of {}: not a producer of this block",
            commit.producer
        )));
    };
    let prover = VerifyProver::new(
        system_context,
        &prev.get_next_auth_revision()?,
        commit.proof.clone(),
    )?;
    prover
        .prove(
            &psibase::delta_commit_signed(commit.producer, commit.through, &commit.commit),
            &claim,
        )
        .map_err(|e| {
            Error::msg(format!(
                "delta commit of {} for block {}: its signature does not verify: {e}",
                commit.producer, commit.through
            ))
        })?;
    Ok(())
}

/// C++ `ForkDb::validateTransactionSignatures`: every proof of every
/// transaction of the block, against the state at the start of the block.
/// Returns the traces of the verifications that ran: none in a node that
/// runs no code of a claim (`SystemContext::verify_transaction_proofs`).
/// Such a node loads no code of a claim and runs none. Every rule that
/// reads only the transaction and the chain's rows
/// (doc/consensus/claims-build.md, 4.3: B1, or B0, B0a, B2 and B2a to
/// B2d, then V1 to V3 of each claim) is asked of each transaction there
/// too, by `check_before_runs`; what loading a claim's code says (V4, the
/// pages it is made with) and what a run of it says are not.
///
/// WITH THE TRACES IT ANSWERS WHAT THE CHECK OF EACH TRANSACTION'S PROOFS
/// LEFT, in the block's order, for `BlockContext::exec_all_in_block` to
/// hand to each transaction's run (4.2, G6): `None` where this node made
/// no check of proofs (it takes the producers' word, or the block came
/// without its proofs section).
///
/// THIS DOOR ASKS NOTHING OF A TRANSACTION ITSELF. Every check of 4.3,
/// the count of its proofs against its claims (B0a) among them, is asked
/// by the one function that has their order and their words
/// (`BlockContext::before_runs`, under `verify_proofs` and
/// `check_before_runs`), which is given how many proofs the transaction
/// came with. A door that asked the count first refused a transaction
/// that fails both B0 and B0a for its count, where the order has the
/// block it names first.
// TODO (C++): this can run concurrently.
pub fn validate_transaction_signatures(
    system_context: &Rc<SystemContext>,
    bc: &BlockContext,
    block: &Block,
    revision: &ConstRevisionPtr,
) -> Result<(
    Vec<TransactionTrace>,
    Option<Vec<crate::block_context::ProofsChecked>>,
)> {
    let verify_bc = BlockContext::new_read_only(system_context, revision.clone())?;
    verify_bc.start(Some(block.header.time), AccountNumber::default(), 0, 0)?;
    let mut traces = Vec::new();
    let mut checks = Vec::new();
    block
        .check_sections()
        .map_err(|e| Error::msg(e.to_string()))?;
    let Some(proofs) = &block.proofs else {
        // The block came without its proofs section. A node that verifies
        // proofs has nothing to verify them with and refuses the block; a
        // node that takes the producers' word for them
        // (`SystemContext::verify_transaction_proofs`) has asked for
        // exactly this.
        check(
            !system_context.verifies_transaction_proofs(),
            "block has no proofs section",
        )?;
        // What needs no proof is asked of each of its transactions all
        // the same. Two things cannot be, for want of the section: the
        // count of a transaction's proofs against its claims (B0a), and
        // the size of the block with its proofs (`maxBlockSize` counts
        // the bytes of the packed transactions and of the proofs: such a
        // node holds the block to the transactions' bytes only,
        // doc/consensus/block-sections.md, section 5).
        for transaction in &block.transactions {
            verify_bc.check_before_runs(transaction.bytes(), None)?;
        }
        return Ok((traces, None));
    };
    for (transaction, proofs) in block.transactions.iter().zip(proofs) {
        // Rust only: a node that takes the producers' word for the proofs
        // (`SystemContext::verify_transaction_proofs`). IT LOADS NO CODE
        // OF A CLAIM AND RUNS NONE. What reads only the transaction and
        // the chain's rows is asked as on every node, of every transaction
        // of the block (the next is not let off by this one passing): the
        // budget the transaction states, the block it names, that it has
        // as many proofs as claims, the
        // refusals that read only the chain's limits for proofs (the
        // stack setting, the room for a code, the first stage of
        // admission, the stack of the entry) and that each claim names
        // code the chain holds. What loading the code says (V4, the pages
        // it is made with) and what a run of it says are the producers'
        // word here.
        if !system_context.verifies_transaction_proofs() {
            verify_bc.check_before_runs(transaction.bytes(), Some(proofs.len()))?;
            continue;
        }
        // ALL THE PROOFS OF THE TRANSACTION (doc/consensus/
        // claims-build.md, 4.3), also where it has no claim (it then
        // states the budget 0). Each claim's code is run to its verdict:
        // a block is not held to this node's count of a run
        // (`StatedGas::NotHeld`), and a run has no limit of time or of
        // gas here. Both parts are borrowed from the block's sections.
        //
        // THE NODE'S OWN PRE-CHECK IS ASKED BY THE CHECK, for what it left
        // of these proofs, and only once everything the check asks before
        // any run has passed (`verify_proofs_asking`): a service of the
        // node is not run for a transaction that a count refuses. A
        // failure of that question is the node's own, and is this
        // function's error as it was.
        let (ran, checked) = verify_bc.verify_proofs_asking(
            transaction.bytes(),
            proofs,
            None,
            None,
            || bc.call_preverify(transaction, proofs),
            StatedGas::NotHeld,
        )?;
        traces.extend(ran);
        // What the check left is the transaction's when the block's
        // transactions are executed (G6): answered at the transaction's
        // place in the block, and handed to its run by that place.
        checks.push(checked?);
    }
    // (A node that takes the producers' word made no check and answers
    // none: each transaction it runs comes with none.)
    let checks = system_context
        .verifies_transaction_proofs()
        .then_some(checks);
    Ok((traces, checks))
}

/// How long a run of blocks is executed before the block in hand is
/// published and the thread is given back.
pub const CATCH_UP_SLICE: std::time::Duration = std::time::Duration::from_millis(500);

/// How old a block is for the node to take it on its hash link (catch-up).
pub const LINK_AGE_MICROS: i64 = 10_000_000;

fn of_the_past(info: &BlockInfo) -> bool {
    let now = crate::clock::system_now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_micros() as i64);
    old_enough(crate::block_context::block_micros(info.header.time), now)
}

/// A block made at `block_micros` is of the past at `now_micros`. (The
/// time is the header's own, not yet verified: it only selects which
/// blocks wait for the end of their run to be settled, never whether a
/// block is verified at all.)
pub fn old_enough(block_micros: i64, now_micros: i64) -> bool {
    now_micros.saturating_sub(block_micros) >= LINK_AGE_MICROS
}

/// Whether the block after `prev` leaves the consensus as `prev` left it:
/// the same hash of the consensus state (the producers, their keys, the
/// services that verify them, and no change under way), under CFT, where a
/// block of any producer speaks for the blocks it builds on. Then whoever
/// may sign the block after this one is whoever may sign this one, and a
/// verified signature on a block that builds on this one stands for this
/// one's: what a light client checks (`LightHeaderState::push`) is the
/// changes of the producers, not every header.
fn link_suffices(prev: &BlockHeaderState, info: &BlockInfo) -> bool {
    prev.producers.algorithm == ConsensusAlgorithm::Cft
        && prev.next_producers.is_none()
        && info.header.newConsensus.is_none()
        && info.header.consensusState == prev.info.header.consensusState
}

/// Catch-up ([`ForkDb::execute_fork`]) is for a path with at least this
/// many blocks that its last header says are irreversible.
pub const CATCH_UP_MIN: usize = 4;

thread_local! {
    /// Where the time of the received blocks this thread ran went, summed
    /// (a measurement: `psinode-rs-delta-bench`): the producer's
    /// signature; the start of the block; the proofs of its transactions;
    /// its transactions; the close (the status row, `onBlock`, the history
    /// index, and the revision); of the close, the revision alone (the
    /// block's changes folded into the trees, the light tree, the entry
    /// stored).
    pub static BLOCK_PHASES: std::cell::Cell<[std::time::Duration; 6]> = const { std::cell::Cell::new([std::time::Duration::ZERO; 6]) };
}
fn phase(i: usize, since: &mut std::time::Instant) {
    let now = std::time::Instant::now();
    BLOCK_PHASES.with(|phases| {
        let mut all = phases.get();
        all[i] += now - *since;
        phases.set(all);
    });
    *since = now;
}

/// What executing a block produced.
pub struct ExecutedBlock {
    /// The state of the block, its revision set.
    pub state: BlockHeaderState,
    /// The trace of each transaction, in block order.
    pub traces: Vec<TransactionTrace>,
    /// The traces of the proof verifications, in order.
    pub proof_traces: Vec<TransactionTrace>,
    pub events: Vec<crate::block_context::EmittedEvent>,
    /// Rust only: there if part of `events` was sent to subscribers as the
    /// block was executed. Whoever publishes the block as the head says so
    /// to it; dropped, it takes back what was sent.
    pub ui_stream: Option<crate::ui_event_stream::StreamedBlock>,
}

/// Why a block was not accepted, with what had been executed by then.
pub struct BlockFailure {
    pub error: Error,
    pub traces: Vec<TransactionTrace>,
}

/// C++ `ForkDb::execute_block` for one received block on top of `prev`
/// (whose `revision` is set): verify the block's signature against the
/// previous block's auth state; start the block; verify every
/// transaction's proofs against the state at the start of the block;
/// execute; write the revision with the received signature; and require the
/// id computed here to be the id of the block as received. That comparison
/// is the whole of state validation per block: a header carries no state
/// root.
pub fn execute_block(
    system_context: &Rc<SystemContext>,
    writer: &WriterPtr,
    prev: &BlockHeaderState,
    block: &SignedBlock,
) -> std::result::Result<ExecutedBlock, BlockFailure> {
    let info = BlockInfo::new(block.block.header.clone());
    // C++ `ForkDb::insert` makes the state from the header before the
    // block is executed.
    let state = (|| {
        check(
            info.header.previous == *prev.block_id() || prev.block_num() == 1,
            "block does not follow the block before",
        )?;
        BlockHeaderState::next(system_context, writer, prev, info, None)
    })();
    match state {
        Ok(state) => execute_block_state(
            system_context,
            writer,
            prev,
            state,
            block,
            true,
            true,
            false,
        ),
        Err(error) => Err(BlockFailure {
            error,
            traces: Vec::new(),
        }),
    }
}

/// What a request is answered when the block its answer was made in was
/// never this node's head (`packages/system/Transact/PUSH-LEVELS.md`):
/// a packed `HttpReply`.
pub fn lost_reply() -> Vec<u8> {
    psio::to_pssz(&psibase::HttpReply {
        status: 503,
        contentType: "application/json".into(),
        body: br#"{"outcome":"lost","error":"the block this was answered from did not become this node's head; nothing is confirmed. Push the same transaction again to learn what became of it."}"#
            .to_vec(),
        headers: Vec::new(),
    })
}

/// What names the state delta of the block `id`, on a node that has
/// state deltas (doc/consensus/state-deltas.md, section 6): the
/// reference in the block's entry in the fork database. If the entry has
/// none and this process ran the block, what the delta thread made of it
/// (waited for), which is then written to the entry (a block this node
/// produced: closing it waited for nothing). `None`: the node has no
/// reference of that delta.
pub fn delta_reference(
    system_context: &SystemContext,
    writer: &WriterPtr,
    deltas: &crate::state_deltas::StateDeltas,
    id: &Checksum256,
) -> Result<Option<psibase::StateDeltaRef>> {
    let shared = &system_context.shared_database;
    if let Some(reference) = shared.get_delta_reference(writer, id)? {
        return Ok(Some(reference));
    }
    let Some(reference) = deltas.made(id)? else {
        return Ok(None);
    };
    shared.set_delta_reference(writer, id, &reference)?;
    Ok(Some(reference))
}

/// On a node that has state deltas (`SystemContext::state_deltas`): what
/// the header of the block after `prev` names as the delta of `prev`.
/// `Some(None)`: `prev` is no block (the block after it is the first of
/// the chain). `None`: this context has no state deltas. Waits for the
/// delta thread if it has not finished `prev`. An error if the node has
/// no reference of the delta of `prev`: no check is skipped, and the
/// block after `prev` is neither run nor produced.
fn previous_delta(
    system_context: &SystemContext,
    writer: &WriterPtr,
    prev: &BlockHeaderState,
) -> Result<Option<Option<psibase::StateDeltaRef>>> {
    previous_delta_of(system_context, writer, prev.block_id())
}

/// [`previous_delta`] for whoever builds blocks on a head without a fork
/// database (the tester): `prev` is the id of the head.
pub fn previous_delta_of(
    system_context: &SystemContext,
    writer: &WriterPtr,
    prev: &Checksum256,
) -> Result<Option<Option<psibase::StateDeltaRef>>> {
    let Some(deltas) = system_context.state_deltas.borrow().clone() else {
        return Ok(None);
    };
    if get_block_num(prev) < 2 {
        return Ok(Some(None));
    }
    match delta_reference(system_context, writer, &deltas, prev)? {
        Some(reference) => Ok(Some(Some(reference))),
        None => Err(Error::msg(format!(
            "this node has no reference of the state delta of block {}",
            psio::hex::to_hex(prev)
        ))),
    }
}

/// Publishes as the head a block this node executed as it was given it.
/// On a node that has state deltas the block's delta is in its file
/// first (the delta thread is waited for here, as it would be when the
/// next block starts), and what names it is written to the block's entry
/// in the same publication: a node whose head is such a block names the
/// head's delta after any stop, whatever became of the file.
pub fn set_head_executed(
    system_context: &SystemContext,
    writer: &WriterPtr,
    revision: ConstRevisionPtr,
) -> Result<()> {
    let deltas = system_context.state_deltas.borrow().clone();
    if let (Some(deltas), Some(id)) = (deltas, revision.block_id()) {
        deltas.stored(&id)?;
        // (`None`: a block this process did not run, made the head again;
        // its entry has what it had.)
        if let Some(reference) = deltas.made(&id)? {
            return Ok(system_context
                .shared_database
                .set_head_with_delta(writer, revision, &reference)?);
        }
    }
    Ok(system_context.shared_database.set_head(writer, revision)?)
}

/// A block that is the head, as the node's event hub is given it.
fn published_block(
    header: &psibase::BlockHeader,
    id: &Checksum256,
    events: Vec<crate::block_context::EmittedEvent>,
) -> crate::ui_events::PublishedBlock {
    crate::ui_events::PublishedBlock {
        block_num: header.blockNum,
        block_id: *id,
        previous: header.previous,
        time_us: crate::block_context::block_micros(header.time),
        producer: header.producer,
        commit_num: header.commitNum,
        events,
    }
}

/// The body of C++ `ForkDb::execute_block` for a block whose header state
/// (`state`, made by [`BlockHeaderState::next`] when the block was inserted)
/// exists already.
pub fn execute_block_state(
    system_context: &Rc<SystemContext>,
    writer: &WriterPtr,
    prev: &BlockHeaderState,
    state: BlockHeaderState,
    block: &SignedBlock,
    // Rust only: whether the block's state is stored under its id (not in
    // catch-up: see [`ForkDb::execute_fork`]).
    store_revision: bool,
    // Rust only: false if the caller has verified the producer's signature
    // of this very block already, or has what stands for it
    // ([`ForkDb::verify_path`]).
    verify_signature: bool,
    // Rust only: each transaction's events go to the node's hub as the
    // transaction is applied (the block is published as the head as soon
    // as it is executed). If the block fails, the hub is told.
    stream_ui_events: bool,
) -> std::result::Result<ExecutedBlock, BlockFailure> {
    execute_checked_block_state(
        system_context,
        writer,
        prev,
        state,
        block,
        store_revision,
        verify_signature,
        stream_ui_events,
        false,
        None,
    )
}

/// [`execute_block_state`], with `body_checked`: the caller has held this
/// very body to the header's `trxHash` (`ForkDb::insert`), and the body
/// is not hashed again.
#[allow(clippy::too_many_arguments)]
fn execute_checked_block_state(
    system_context: &Rc<SystemContext>,
    writer: &WriterPtr,
    prev: &BlockHeaderState,
    mut state: BlockHeaderState,
    block: &SignedBlock,
    store_revision: bool,
    verify_signature: bool,
    stream_ui_events: bool,
    body_checked: bool,
    replay_parent_delta: Option<psibase::StateDeltaRef>,
) -> std::result::Result<ExecutedBlock, BlockFailure> {
    let mut traces = Vec::new();
    let result = (|| -> Result<ExecutedBlock> {
        let Some(prev_revision) = &prev.revision else {
            return Err(Error::msg("the block before has not been executed"));
        };
        let ctx = BlockContext::new(system_context, prev_revision.clone(), writer.clone(), false)?;
        ctx.store_revision.set(store_revision);
        // C++ `ctx.keepUiEvents = true`
        ctx.keep_ui_events.set(true);
        // (If the block fails, the context goes with what says so:
        // `ui_event_stream::StreamedBlock`.)
        ctx.stream_ui_events.set(stream_ui_events);
        let mut since = std::time::Instant::now();
        let claim = if verify_signature {
            validate_block_signature(system_context, prev, &state.info, &block.signature)?
        } else {
            prev.get_next_producer_claim(state.info.header.producer)
                .ok_or_else(|| Error::msg("Invalid producer for block"))?
        };
        // The one copy of the block's body made here: the context owns
        // what it executes and writes to the block log, and the block as
        // it was received stays with the fork database for its peers.
        phase(0, &mut since);
        // Replay can outlive the parent's entry. Check the header against
        // the reference saved at production, never against itself. With
        // no saved reference the ordinary parent lookup is used: every
        // block that is not a replay, and the replay of a head whose
        // parent has no delta (the chain's second block).
        let previous = match replay_parent_delta {
            Some(reference) => Some(Some(reference)),
            None => previous_delta(system_context, writer, prev)?,
        };
        match previous {
            // A node that has state deltas: the header names the delta of
            // the block before as this node made it, or the block is
            // refused.
            Some(expected) => {
                let named = block.block.header.previousDelta;
                if named != expected {
                    let show = |r: &Option<psibase::StateDeltaRef>| match r {
                        Some(r) => format!("{} of {} bytes", psio::hex::to_hex(&r.id), r.size),
                        None => "none".to_string(),
                    };
                    return Err(Error::msg(format!(
                        "the header of block {} names {} as the state delta of the block before it, and this node made {} for block {}, which it builds the block on",
                        state.info.header.blockNum,
                        show(&named),
                        show(&expected),
                        prev.block_num()
                    )));
                }
                ctx.make_state_delta(expected)?;
            }
            None => ctx.previous_delta.set(block.block.header.previousDelta),
        }
        // C1, always: `verify_signature` is false for a block whose own
        // signature was verified when it was inserted (every block a
        // node that follows takes), and that check does not cover the
        // commits. They are few: at most one a producer a checkpoint.
        for commit in block.block.deltaCommits.iter().flatten() {
            validate_delta_commit_signature(system_context, prev, commit)?;
        }
        ctx.start_block(block.block.clone())?;
        phase(1, &mut since);
        if body_checked {
            ctx.body_was_checked(block.block.header.trxHash);
        }
        let (proof_traces, checked) =
            validate_transaction_signatures(system_context, &ctx, &block.block, prev_revision)?;
        phase(2, &mut since);
        let executed = ctx.exec_all_in_block(checked);
        traces = std::mem::take(&mut *ctx.transaction_traces.borrow_mut());
        executed?;
        phase(3, &mut since);
        let (new_revision, id) = ctx.write_revision(
            &FixedProver::new(block.signature.clone()),
            &claim,
            Some(&state.get_prods_auth_revision()?.revision),
        )?;
        phase(4, &mut since);
        // TODO (C++): diff header fields
        check(id == *state.block_id(), "blockId does not match")?;
        state.revision = Some(new_revision);
        let events = std::mem::take(&mut *ctx.events.borrow_mut());
        Ok(ExecutedBlock {
            state,
            traces: std::mem::take(&mut traces),
            proof_traces,
            events,
            ui_stream: ctx.take_ui_stream(),
        })
    })();
    result.map_err(|error| BlockFailure { error, traces })
}

/// Test only (the feature `test-faults`, which `psinode`'s `crash-points`
/// turns on; a build without it has no trace of this): the store fails
/// once, not for lack of room, at a named place of the fork database.
/// `PSINODE_RS_STORE_FAULT=<where>:<n>`: the `n`th time the place `where`
/// is reached. The places: `start` (a leader starts a block), `produce`
/// (a leader finishes one), `produce-state` (the state of the header of
/// the block a leader finishes is made), `produce-proof` (the proof of
/// that block is read back), `execute` (a received block is executed),
/// `signature-arrival` (the signature of a block that arrives),
/// `signature-path` and `signature-settle` (those of blocks taken on
/// their hash links: before a path is executed, and when catch-up ends).
#[cfg(feature = "test-faults")]
pub mod store_fault {
    use std::sync::Mutex;
    /// What is armed: the place (with its kind), the number of the visit
    /// that fails, the visits so far.
    static ARMED: Mutex<Vec<(String, u64, u64)>> = Mutex::new(Vec::new());
    pub fn arm(place: &str, n: u64) {
        *ARMED.lock().unwrap() = vec![(place.to_string(), n, 0)];
    }
    /// One more place, beside what is armed.
    pub fn arm_also(place: &str, n: u64) {
        ARMED.lock().unwrap().push((place.to_string(), n, 0));
    }
    pub fn arm_from_env() {
        if let Ok(value) = std::env::var("PSINODE_RS_STORE_FAULT") {
            if let Some((place, n)) = value.split_once(':') {
                if let Ok(n) = n.parse() {
                    arm(place, n);
                }
            }
        }
    }
    /// (`<where>!engine`, `<where>!timeout`, `<where>!deferred` and
    /// `<where>!full` arm the same place with another failure of the
    /// node's own: the engine could not run, the time ran out, the work
    /// was put off, the store had no room.)
    pub(super) fn take(place: &str) -> super::Result<()> {
        let mut armed = ARMED.lock().unwrap();
        for i in 0..armed.len() {
            let text = armed[i].0.clone();
            let (at, kind) = text
                .split_once('!')
                .map_or((text.as_str(), ""), |(at, kind)| (at, kind));
            if at != place {
                continue;
            }
            armed[i].2 += 1;
            if armed[i].2 == armed[i].1 {
                let error = match kind {
                    "engine" => {
                        super::Error::Engine(format!("test fault: the engine fails at {place}"))
                    }
                    "full" => super::Error::StorageFull(format!(
                        "test fault: the store has no room at {place}"
                    )),
                    "timeout" => super::Error::Timeout,
                    "deferred" => super::Error::Deferred(format!("test fault: put off at {place}")),
                    _ => super::Error::Storage(format!("test fault: the store fails at {place}")),
                };
                armed.remove(i);
                return Err(error);
            }
        }
        Ok(())
    }
}

/// What the check of a row of consensus data answered
/// (`ForkDb::check_block_data`).
enum RowCheck {
    Holds,
    /// The check answered no.
    Fails,
    /// This node could not run the check: nothing is known of the row.
    NotRun,
}

/// A test's fault under the check of a block's consensus data
/// (`ForkDb::set_block_data_verify`, and psinode's check of the data a
/// block arrives with): the `n`th check on this thread fails with a
/// failure of the node's own, of the kind `engine`, `timeout`, `deferred`,
/// `full`, or (any other word) the store's. Of the thread, not of the
/// process: tests of one binary run side by side.
pub mod block_data_fault {
    #[cfg(feature = "test-faults")]
    thread_local! {
        static ARMED: std::cell::RefCell<Option<(String, u64)>> = const { std::cell::RefCell::new(None) };
    }
    #[cfg(feature = "test-faults")]
    pub fn arm(kind: &str, n: u64) {
        ARMED.with(|armed| *armed.borrow_mut() = Some((kind.to_string(), n)));
    }
    /// Nothing in a build without the feature.
    #[inline(always)]
    pub fn take() -> super::Result<()> {
        #[cfg(feature = "test-faults")]
        {
            let due = ARMED.with(|armed| {
                let mut armed = armed.borrow_mut();
                match armed.as_mut() {
                    Some((_, n)) if *n > 1 => {
                        *n -= 1;
                        None
                    }
                    Some(_) => armed.take().map(|(kind, _)| kind),
                    None => None,
                }
            });
            if let Some(kind) = due {
                return Err(match kind.as_str() {
                    "engine" => super::Error::Engine(
                        "test fault: the engine fails under the check of a block's data".into(),
                    ),
                    "timeout" => super::Error::Timeout,
                    "deferred" => super::Error::Deferred(
                        "test fault: put off under the check of a block's data".into(),
                    ),
                    "full" => super::Error::StorageFull(
                        "test fault: the store has no room under the check of a block's data"
                            .into(),
                    ),
                    _ => super::Error::Storage(
                        "test fault: the store fails under the check of a block's data".into(),
                    ),
                });
            }
        }
        Ok(())
    }
}

/// The place `place` of [`store_fault`]; nothing in a build without the
/// feature.
#[inline(always)]
fn store_fault_at(_place: &str) -> Result<()> {
    #[cfg(feature = "test-faults")]
    store_fault::take(_place)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// ForkDb (`ForkDb.hpp:824-2374`), validation side
// ---------------------------------------------------------------------------

/// C++ `consensus_failure`: not an error of a request or of a peer. Nothing
/// between where it is raised and `main` may swallow it; the node stops.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForkError {
    ConsensusFailure,
    /// What the C++ throws as a `std::exception`.
    Other(Error),
}

impl std::fmt::Display for ForkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ForkError::ConsensusFailure => f.write_str("consensus failure"),
            ForkError::Other(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for ForkError {}
impl From<Error> for ForkError {
    fn from(e: Error) -> ForkError {
        ForkError::Other(e)
    }
}
impl From<crate::db::Error> for ForkError {
    fn from(e: crate::db::Error) -> ForkError {
        ForkError::Other(e.into())
    }
}
pub type ForkResult<T> = std::result::Result<T, ForkError>;

/// What [`ForkDb::async_switch_fork`] ends with where the block it could
/// not make the head is the best block it holds once more: an error of
/// this program, not of a block.
pub const REFUSED_BLOCK_OFFERED_AGAIN: &str =
    "a refused block was offered again: it was not marked invalid";

/// C++ `ExtendedBlockId`: an id with its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xid {
    pub id: Checksum256,
    pub num: BlockNum,
}

impl Xid {
    pub fn of(id: Checksum256) -> Xid {
        Xid {
            id,
            num: get_block_num(&id),
        }
    }
}

/// C++ `BlockHeaderState::order()`: the order blocks are preferred in.
pub type BlockOrder = (psibase::TermNum, BlockNum, Checksum256);

pub fn order_to_xid(order: &BlockOrder) -> Xid {
    Xid {
        id: order.2,
        num: order.1,
    }
}

impl BlockHeaderState {
    pub fn order(&self) -> BlockOrder {
        (
            self.info.header.term,
            self.info.header.blockNum,
            self.info.blockId,
        )
    }
    pub fn xid(&self) -> Xid {
        Xid {
            id: self.info.blockId,
            num: self.block_num(),
        }
    }
}

/// A block as it is kept: the packed bytes as they were received (what is
/// sent on to peers) and the decoded block.
#[derive(Clone)]
pub struct StoredBlock {
    pub packed: Rc<Vec<u8>>,
    pub block: Rc<SignedBlock>,
    /// The body of this very block (these sections, in memory since) was
    /// held to its header's `trxHash` when it arrived
    /// (doc/consensus/block-sections.md, R7). Executing it does not hash
    /// the body again. False for a block read from the block log.
    pub body_checked: bool,
}

/// What a block whose body is not the one its header names is refused
/// with (doc/consensus/block-sections.md, R7).
pub const BODY_IS_NOT_THE_HEADERS: &str = "block body does not match trxHash";

impl StoredBlock {
    pub fn from_block(block: SignedBlock) -> StoredBlock {
        StoredBlock {
            packed: Rc::new(psio::to_pssz(&block)),
            block: Rc::new(block),
            body_checked: false,
        }
    }
}

/// C++ `ForkDb::ChecksumLog`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ChecksumLog {
    Never,
    Exact,
    Always,
}

/// For tests of fork choice without a booted chain: stands in for the
/// execution of a block. `Err` is a block that fails.
pub type TestExecutor = Box<dyn Fn(&BlockHeaderState, &SignedBlock) -> Result<ConstRevisionPtr>>;

/// What `async_switch_fork` calls for each block it executed (C++
/// `on_accept_block`). An error is logged and otherwise ignored, as in the
/// C++; a consensus failure stops everything.
pub type OnAcceptBlock<'a> = &'a mut dyn FnMut(&mut ForkDb, &BlockHeaderState) -> ForkResult<()>;

/// How the execution of one block ended ([`ForkDb::execute_block`]).
enum Executed {
    /// Executed (now or before): its state is set.
    Accepted,
    /// It failed as a block: it is to be marked invalid with what builds
    /// on it.
    Invalid,
    /// The store refused a write of this block's own execution for lack of
    /// room: the error is the typed one the write failed with
    /// ([`Error::StorageFull`]), carried here by the block's failure
    /// ([`BlockFailure`]). Nothing is known about the block.
    NoRoom(Error),
    /// The store failed under this block's own execution, and not for lack
    /// of room ([`Error::Storage`]: an I/O error, a damaged file). Nothing
    /// is known about the block; a node with a bad disk stops.
    StoreFailed(Error),
    /// This node could not run the block for another cause of its own
    /// ([`Error::Engine`], which is also how an index thread that could
    /// not do its work comes back, [`Error::Timeout`],
    /// [`Error::Deferred`]). Nothing is known about the block: it is left
    /// as it was and tried again ([`Untaken`]).
    Untaken(Error),
}

/// A block this node could not execute for a cause that is the node's
/// and not the store's ([`Executed::Untaken`]). It is not invalid and is
/// not in `last_rejected`; the head stays on the block before it. It is
/// executed again by a later `async_switch_fork`: when a block has
/// arrived that builds on it (no sooner than [`Untaken::FIRST_WAIT`] after
/// the last attempt), and when [`ForkDb::untaken_retry_at`] has passed,
/// which whoever runs the fork database waits for. The waits are the
/// block-start failure's (psinode `StartFailure`): 1 s, then twice the
/// wait before, 60 s at most. There is no count after which the block
/// becomes invalid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untaken {
    pub id: Checksum256,
    pub block_num: BlockNum,
    /// The error of the last attempt.
    pub error: String,
    /// When the first attempt failed.
    pub since: std::time::SystemTime,
    /// Attempts that failed, one after another.
    pub attempts: u64,
    /// Lines logged for them.
    pub logged: u64,
    first: std::time::Instant,
    last_attempt: std::time::Instant,
    /// The time from the last line to the next, and to the next attempt
    /// that nothing else causes.
    wait: std::time::Duration,
    retry_at: std::time::Instant,
    /// The end of the path the last attempt was made for.
    target: Checksum256,
}

impl Untaken {
    pub const FIRST_WAIT: std::time::Duration = std::time::Duration::from_secs(1);
    pub const LONGEST_WAIT: std::time::Duration = std::time::Duration::from_secs(60);
}

/// C++ `ForkDb`. Block production (plan T23) is the section "Block
/// production" below.
///
/// Single-threaded like everything in this crate: the states are owned
/// here and handed out as references or clones; callers name blocks by id.
pub struct ForkDb {
    system_context: Rc<SystemContext>,
    writer: WriterPtr,
    commit_index: BlockNum,
    log_start: BlockNum,
    current_term: psibase::TermNum,
    head: Checksum256,
    blocks: BTreeMap<Checksum256, StoredBlock>,
    states: BTreeMap<Checksum256, BlockHeaderState>,
    by_order_index: BTreeMap<BlockOrder, Checksum256>,
    by_blocknum_index: BTreeMap<BlockNum, Checksum256>,
    /// C++ `blocknet::self` as `onCommit` sees it: the producer this node
    /// signs state checksums as. A node that does not produce has none.
    me: AccountNumber,
    // ---- T23: block production ----
    /// C++ `ForkDb::prover` (a `CheckedProver` around the node's keys).
    prover: CheckedProver,
    /// C++ `ForkDb::blockContext`: the block being built, if this node is
    /// the leader.
    block_context: Option<Rc<BlockContext>>,
    /// C++ `proofWatchdogLimit` (`proof-timeout-ms`): how long the proof of
    /// a transaction taken from the queue may run. Admission policy only.
    proof_watchdog_limit: Option<std::time::Duration>,
    /// The state signatures this node made when a block with a scheduled
    /// snapshot became irreversible (`blocknet::load_producers`' commit
    /// callback multicasts each; here the node takes them after `commit`).
    pub state_signatures_made: Vec<(Checksum256, StateChecksum, nt::StateSignature)>,
    /// Attesting delta sets (doc/consensus/delta-set-attestation.md).
    /// The commits this node holds for the blocks it makes: its own and
    /// those other producers sent it, until a set at or after their
    /// checkpoint is revealed.
    pub delta_commits_held: Vec<psibase::DeltaCommit>,
    /// The claim each held commit verified with when it was taken (the
    /// producer, the checkpoint, the claim). A producer whose key
    /// changes signs its commits again: the one held under the claim it
    /// had gives way to one that verifies under the claim it has
    /// ([`Self::hold_delta_commit`]).
    delta_commits_held_under: Vec<(AccountNumber, BlockNum, Claim)>,
    /// The checkpoints within a change of the producers whose held
    /// commits this node has said it leaves out of its blocks.
    delta_within_change_said: Vec<BlockNum>,
    /// For tests: a leader that leaves out of its blocks what it holds
    /// (no commit, no reveal).
    pub delta_attest_left_out: bool,
    /// For tests: starting a block fails with this error.
    pub start_block_fails: Option<Error>,
    /// For a test: the execution of a received block fails with this
    /// error, as this node's own execution would give it.
    #[doc(hidden)]
    pub execute_block_fails: Option<Error>,
    /// Commits in a producer's name that came and did not verify since
    /// the last block (`delta_attest::MAX_UNVERIFIED_A_BLOCK`).
    delta_commits_unverified: Vec<(AccountNumber, u32)>,
    /// What the state at a head says of attesting (the head's id, the
    /// set revealed, the commits): read once a head for the checks of
    /// what arrives.
    delta_attest_of_head: RefCell<
        Option<(
            Checksum256,
            Option<psibase::DeltaSetRef>,
            Rc<Vec<psibase::DeltaCommitRow>>,
        )>,
    >,
    /// The sets this node knows the id of: those its merge thread made,
    /// and those a producer told it (`DeltaReveal`; held to the commits
    /// in the state by hashing before it is used).
    pub delta_sets_known: Vec<psibase::DeltaSetRef>,
    /// Sets that became attested (the block that reveals them became
    /// irreversible), with that block's number, for the node to report.
    pub delta_sets_attested: Vec<(BlockNum, psibase::DeltaSetRef)>,
    pub blocks_produced: u64,
    /// Node-local: the log lines of the chain's boot (`boot_watch`).
    pub boot_watch: crate::boot_watch::BootWatch,
    // ---- end T23 ----
    /// C++ `executedUiEvents`: the events of the block `execute_block` ran
    /// last, for `execute_fork`, which makes the block the head.
    executed_ui_events: Option<(Checksum256, Vec<crate::block_context::EmittedEvent>)>,
    /// Rust only: whether the block `execute_block` runs next hands each
    /// transaction's events to the hub as it is applied: it is published
    /// as the head as soon as it is executed, and so is the block before.
    stream_executed: bool,
    /// Rust only: `ExecutedBlock::ui_stream` of the block `execute_block`
    /// ran last, until that block is published as the head.
    executed_ui_stream: Option<(Checksum256, crate::ui_event_stream::StreamedBlock)>,
    test_executor: Option<TestExecutor>,
    /// Ids of irreversible blocks read from the block log
    /// ([`ForkDb::get_block_id`]). Not in the C++, which reads and unpacks
    /// the block after the one asked for each time: for a peer that synced
    /// from genesis that is the genesis block's successor, megabytes, on
    /// every fork switch. What is cached cannot change: only numbers below
    /// the commit index.
    block_id_cache: RefCell<BTreeMap<BlockNum, Checksum256>>,
    /// The last block that failed execution and why (the C++ only logs it).
    pub last_rejected: Option<(Checksum256, String)>,
    /// The last block that was not executed because the store refused a
    /// write of its own execution for lack of room (`Error::StorageFull`),
    /// and the engine's text. It is not invalid and the node cannot go on:
    /// whoever runs the fork database stops (psinode `storage_full.rs`).
    /// Read with [`ForkDb::refused_for_space`].
    refused_for_space: Option<(Checksum256, String)>,
    /// What the store last failed under, not for lack of room
    /// (`Error::Storage`): the execution of a received block, the check
    /// of its signature, or the block this node was producing ("block N
    /// ID was not executed", "block N was not produced"), and the store's
    /// text. A received block is not invalid for it; the node does not go
    /// on: whoever runs the fork database stops (psinode `run.rs`). Read
    /// with [`ForkDb::store_failed`].
    store_failed: Option<(String, String)>,
    /// The block this node could not execute for a cause of its own, if
    /// there is one. Read with [`ForkDb::untaken`].
    untaken: Option<Untaken>,
    /// Blocks that end a change of the producers and whose consensus data
    /// this node could not check when they came (a failure of its own):
    /// not taken yet. Nothing their headers ask for is done and they are
    /// not executed until the check has run ([`ForkDb::note_data_untaken`]).
    data_untaken: BTreeSet<Checksum256>,
    /// Counters for whoever reports on the node.
    pub blocks_executed: u64,
    /// Rust only: catch-up (see [`ForkDb::execute_fork`]). On unless a
    /// test compares with the node that stores every block.
    pub catch_up: bool,
    /// Executed blocks whose state is not stored under their id and was
    /// not published as the head: they are below the irreversible point,
    /// and their state is this process's memory only.
    unstored: BTreeSet<Checksum256>,
    /// Blocks whose producer's signature this process has verified
    /// (`insert`, [`ForkDb::verify_path`]) or that a verified block stands
    /// for: execution does not verify it again.
    signature_settled: BTreeSet<Checksum256>,
    /// Set by the node while it only follows (it is no producer): a block
    /// of the past may then be inserted without its signature being
    /// verified, for [`ForkDb::verify_path`] to settle before it is
    /// executed.
    pub follows: bool,
    /// Counters, for the status report and the tests.
    pub signatures_verified: u64,
    /// Received blocks whose body was held to the header's `trxHash` as
    /// they arrived (R7)
    pub bodies_checked: u64,
    pub signatures_by_link: u64,
    /// Signatures of blocks that arrived which this node could not check
    /// at that moment for a failure of its own (the engine, a time-out):
    /// the block was taken on its hash link and the check made later.
    pub signature_checks_put_off: u64,
    /// Blocks executed without their state being stored, for the status
    /// report and the tests.
    pub blocks_not_stored: u64,
    /// The time `blocks_executed` blocks took to execute and to commit,
    /// for the node to size its runs by.
    pub execute_time: std::time::Duration,
    /// Where `execute_fork` stopped if it executed a slice of its path.
    slice_end: Option<Checksum256>,
    /// Set when a slice ended with blocks of the path left to execute; the
    /// node takes it and switches forks again as soon as it has looked at
    /// what else waits for its thread.
    pub more_waits: bool,
    /// Whether the last fork switch left blocks of its path unexecuted (a
    /// slice ended), as against commits only.
    pub more_to_execute: bool,
    /// How many times the commits of a run were cut and left for the next
    /// call.
    pub commits_deferred: u64,
    /// Set by a caller around a fork switch whose rest it will come back
    /// for (psinode `blocknet::execute_what_waits`). Every other caller
    /// has the whole path executed, as before there were slices.
    pub may_slice: bool,
    /// How long a slice is ([`CATCH_UP_SLICE`]; zero in tests: a slice per
    /// block).
    pub slice_time: std::time::Duration,
    /// How long the commits of a run are paid in one call (the same; a
    /// test sets one and not the other).
    pub commit_time: std::time::Duration,
    /// State signatures of blocks whose state was not kept.
    pub state_signatures_not_taken: u64,
    /// The number of the block `execute_fork` is executing, when the path
    /// has more than one block (catch-up only), and the highest block that
    /// was asked to be committed meanwhile: see [`ForkDb::commit`].
    executing: Option<Checksum256>,
    /// (block to commit, the block that asked)
    commit_wanted: Vec<(BlockNum, Checksum256)>,
    /// Set by the node (psinode `blocknet::recv_block`) while it does what
    /// the header of a block it has inserted asks for: that block's number.
    /// See [`ForkDb::commit`].
    pub inserting: Option<Checksum256>,
    pub checksums_computed: u64,
    pub checksums_verified: u64,
    pub state_signatures: u64,
    // ---- the node's records for a light client (`light_records`) ----
    /// The light check a producer change record is passed through.
    light_verify: Option<LightVerifyFn>,
    confirm_verify: Option<ConfirmVerifyFn>,
    // ---- the consensus data the node stores for its blocks ----
    /// The check a stored `BlockDataRow` is held to
    /// ([`ForkDb::set_block_data_verify`]).
    block_data_verify: Option<BlockDataVerifyFn>,
    /// The blocks above the irreversible one whose row was written, in
    /// this run, from data this node verified (its own count of the
    /// block's commits; data a block carried that passed the check as it
    /// came). In memory only: after a restart every row is checked again
    /// when its block becomes irreversible.
    pub verified_block_data: BTreeSet<Checksum256>,
    /// Rows that did not pass the check and were replaced by data the
    /// node verified, and rows that did not pass and were removed.
    pub block_data_replaced: u64,
    pub block_data_removed: u64,
    /// How often a row of consensus data stored under a block's id was
    /// held to the check ([`ForkDb::set_block_data_verify`]).
    pub block_data_checks: std::cell::Cell<u64>,
    /// How often the node could not run that check (a failure of its
    /// own): the row was left as it was, to be checked again.
    pub block_data_checks_put_off: u64,
    /// Blocks that became irreversible with a row the node could not
    /// check then; checked again at the next commit.
    block_data_unsettled: Vec<BlockHeaderState>,
    awaiting_finality: Option<BTreeMap<BlockNum, BlockNum>>,
    /// The revealing blocks whose record has no proof yet
    /// (`fork_db_light_records`). Read once, then kept up to date.
    pub(crate) awaiting_reveal: Option<BTreeSet<BlockNum>>,
    /// How many records of a revealing block got their proof.
    pub delta_reveals_recorded: u64,
    pub producer_change_finalities_recorded: u64,
    /// `confirm-retention`; `None`: confirms are kept for good.
    confirm_retention: Option<std::time::Duration>,
    /// Below this number there is no confirm left to prune.
    confirm_prune_from: BlockNum,
    /// The blocks the producer change records name as `commit`, once read.
    change_commits: Option<BTreeSet<BlockNum>>,
    pub producer_changes_recorded: u64,
    pub confirms_pruned: u64,
    /// Records that could not be written, and why the last one could not.
    pub light_record_errors: u64,
    pub last_light_record_error: Option<String>,
}

fn id_text(id: &Checksum256) -> String {
    psio::hex::to_hex(id)
}

fn block_text(header: &BlockHeader, id: &Checksum256) -> String {
    format!("block {} {}", header.blockNum, id_text(id))
}

impl ForkDb {
    /// C++ `ForkDb::ForkDb`: a new chain state, or the blocks in
    /// `[irreversible, head]` of the store.
    pub fn new(system_context: Rc<SystemContext>) -> Result<ForkDb> {
        let writer = system_context.shared_database.create_writer();
        let mut this = ForkDb {
            system_context: system_context.clone(),
            writer,
            commit_index: 1,
            log_start: 0,
            current_term: 1,
            head: Checksum256::default(),
            blocks: BTreeMap::new(),
            states: BTreeMap::new(),
            by_order_index: BTreeMap::new(),
            by_blocknum_index: BTreeMap::new(),
            me: AccountNumber::default(),
            prover: CheckedProver { next: None },
            block_context: None,
            proof_watchdog_limit: None,
            state_signatures_made: Vec::new(),
            delta_commits_held: Vec::new(),
            delta_commits_held_under: Vec::new(),
            delta_within_change_said: Vec::new(),
            delta_attest_left_out: false,
            start_block_fails: None,
            execute_block_fails: None,
            delta_commits_unverified: Vec::new(),
            delta_attest_of_head: RefCell::new(None),
            delta_sets_known: Vec::new(),
            delta_sets_attested: Vec::new(),
            blocks_produced: 0,
            boot_watch: Default::default(),
            executed_ui_events: None,
            stream_executed: false,
            executed_ui_stream: None,
            test_executor: None,
            block_id_cache: RefCell::new(BTreeMap::new()),
            last_rejected: None,
            refused_for_space: None,
            store_failed: None,
            untaken: None,
            data_untaken: BTreeSet::new(),
            blocks_executed: 0,
            catch_up: true,
            unstored: BTreeSet::new(),
            signature_settled: BTreeSet::new(),
            follows: false,
            signatures_verified: 0,
            bodies_checked: 0,
            signatures_by_link: 0,
            signature_checks_put_off: 0,
            blocks_not_stored: 0,
            execute_time: std::time::Duration::ZERO,
            slice_end: None,
            more_waits: false,
            more_to_execute: false,
            commits_deferred: 0,
            may_slice: false,
            slice_time: CATCH_UP_SLICE,
            commit_time: CATCH_UP_SLICE,
            state_signatures_not_taken: 0,
            executing: None,
            commit_wanted: Vec::new(),
            inserting: None,
            checksums_computed: 0,
            checksums_verified: 0,
            state_signatures: 0,
            light_verify: None,
            confirm_verify: None,
            block_data_verify: None,
            block_data_checks: std::cell::Cell::new(0),
            block_data_checks_put_off: 0,
            block_data_unsettled: Vec::new(),
            verified_block_data: BTreeSet::new(),
            block_data_replaced: 0,
            block_data_removed: 0,
            awaiting_finality: None,
            awaiting_reveal: None,
            delta_reveals_recorded: 0,
            producer_change_finalities_recorded: 0,
            confirm_retention: Some(std::time::Duration::from_secs(
                DEFAULT_CONFIRM_RETENTION_SECS,
            )),
            confirm_prune_from: 0,
            change_commits: None,
            producer_changes_recorded: 0,
            confirms_pruned: 0,
            light_record_errors: 0,
            last_light_record_error: None,
        };
        let sc = &system_context;
        let head_revision = sc.shared_database.get_head();
        let db = Database::new(sc.shared_database.clone(), head_revision.clone());
        let session = db.start_read()?;
        let status = read_status(&db)?;
        let mut have_head = false;
        match status.and_then(|s| s.head) {
            None => {
                // Initialize new chain state
                // (A store with no head is not asked for its deployment
                // tree: there is no header to hold its state to. No road
                // of this node leaves a row of the tree in such a store;
                // one that holds a root row is damaged, and the end of
                // the first block stops on it with the store's failure
                // (`deployments::finish`: its tree is not the tree with no
                // leaf), where the first block reaches its end. A store
                // whose head lost its status row comes here too and is
                // taken for one with no chain, with every other row of
                // the chain it had: it is NOT told from an empty store
                // here, and the chain's first block does not reach its
                // end on it. What such a node does, by blocks, by state
                // deltas and by a snapshot, is in the list "WHAT A NODE
                // DOES NOT TELL FROM ANOTHER'S FAULT TODAY" of
                // tests/deployment_root.rs.)
                let mut state = BlockHeaderState::initial();
                state.revision = Some(head_revision);
                this.head = *state.block_id();
                this.by_blocknum_index
                    .insert(state.block_num(), *state.block_id());
                this.by_order_index.insert(state.order(), *state.block_id());
                this.states.insert(*state.block_id(), state);
            }
            Some(_) => {
                // Add blocks in [irreversible, head]
                // for now ignore other forks
                let mut revision = Some(head_revision);
                while let Some(rev) = revision {
                    // Initialize state
                    let info = this.read_head(&rev)?;
                    // A stored head without the root is no state this
                    // node made: the store's failure, as the check of
                    // the state is that follows (`from_revision`).
                    crate::header_validation::deployment_root(&info.header)
                        .map_err(crate::deployments::own)?;
                    let id = info.blockId;
                    let num = info.header.blockNum;
                    let previous = info.header.previous;
                    if !this.states.contains_key(&id) {
                        let state = BlockHeaderState::from_revision(info, sc, rev)?;
                        this.by_order_index.entry(state.order()).or_insert(id);
                        this.states.insert(id, state);
                    }
                    this.by_blocknum_index.entry(num).or_insert(id);
                    if !have_head {
                        have_head = true;
                        this.head = id;
                        log::debug!(target: "chain", "Read head block: block {} {}", num, id_text(&id));
                    }
                    // load block
                    let Some(block) = db.get_block(num)? else {
                        break;
                    };
                    let proof = db
                        .kv_get::<Vec<u8>, _>(DbId::BlockProof, &num)?
                        .unwrap_or_default();
                    // With the proof that was kept for it
                    // (`keep_block_proof`): the block is sent from this
                    // copy until it is irreversible.
                    let aux = this.get_block_data(&id)?;
                    this.blocks.entry(id).or_insert_with(|| {
                        StoredBlock::from_block(SignedBlock {
                            block,
                            signature: proof,
                            auxConsensusData: aux,
                        })
                    });
                    // Find the previous block
                    revision = sc.shared_database.get_revision(&this.writer, &previous)?;
                }
                if let Some((id, state)) = this.states.iter().next() {
                    log::debug!(target: "chain", "Read last committed block: block {} {}", state.block_num(), id_text(id));
                }
            }
        }
        drop(session);
        // Initialize AuthState. This is a separate step because it needs
        // to run forwards, while the blocks are loaded in reverse order.
        {
            let mut prev: Option<&BlockHeaderState> = None;
            for state in this.states.values() {
                match prev {
                    Some(prev) => state.init_auth_state(sc, &this.writer, prev)?,
                    None => state.load_auth_state(sc, &this.writer)?,
                }
                prev = Some(state);
            }
        }
        this.regenerate_head_delta()?;
        // TODO (C++): if this doesn't exist, the database is corrupt
        this.commit_index = *this
            .by_blocknum_index
            .keys()
            .next()
            .ok_or_else(|| Error::msg("the database has no head block"))?;
        this.current_term = this.head_state().info.header.term;

        // If the block log is truncated, find where it starts
        if let Some(row) = sc.shared_database.kv_get_subjective(
            &this.writer,
            nt::LogTruncateRow::DB,
            &psio::to_key(&nt::log_truncate_key()),
        )? {
            this.log_start = psio::from_pssz::<nt::LogTruncateRow>(&row)
                .map_err(|e| Error::msg(format!("LogTruncateRow: {e}")))?
                .start;
        }
        Ok(this)
    }

    /// A fork database whose blocks are not executed by the chain's
    /// services: see [`TestExecutor`]. Block signatures are not checked.
    pub fn new_for_test(
        system_context: Rc<SystemContext>,
        executor: TestExecutor,
    ) -> Result<ForkDb> {
        let mut this = ForkDb::new(system_context)?;
        this.test_executor = Some(executor);
        Ok(this)
    }

    /// The producer this node signs state checksums as (C++
    /// `blocknet::state_checksum_signer` in the `onCommit` callback of
    /// `load_producers`): the node's producer name, or none while that
    /// producer may not sign (it waits to start its consensus record, or
    /// cannot write it; psinode `consensus_record.rs`
    /// `state_checksum_signer`).
    pub fn set_me(&mut self, me: AccountNumber) {
        self.me = me;
    }

    /// Who state checksums are signed as now ([`ForkDb::set_me`]).
    pub fn me(&self) -> AccountNumber {
        self.me
    }

    pub fn system_context(&self) -> &Rc<SystemContext> {
        &self.system_context
    }
    pub fn writer(&self) -> &WriterPtr {
        &self.writer
    }

    /// \return the id of the block's header state, if it has one, and
    /// whether a new block was inserted.
    /// \post if the block was successfully inserted, a fork switch is
    /// required.
    pub fn insert(&mut self, packed: &[u8]) -> Result<(Option<Checksum256>, bool)> {
        let block: SignedBlock =
            psibase::exact_pssz(packed).map_err(|e| Error::msg(format!("block: {e}")))?;
        self.insert_decoded(Rc::new(packed.to_vec()), block)
    }

    pub fn insert_block(&mut self, block: SignedBlock) -> Result<(Option<Checksum256>, bool)> {
        let packed = Rc::new(psio::to_pssz(&block));
        self.insert_decoded(packed, block)
    }

    fn insert_decoded(
        &mut self,
        packed: Rc<Vec<u8>>,
        block: SignedBlock,
    ) -> Result<(Option<Checksum256>, bool)> {
        // P: the id is the hash of the header's bytes as they lie in the
        // block's bytes (received, or packed once by this node), not of
        // the header packed again.
        let info = BlockInfo {
            blockId: psibase::packed_signed_block_header_bytes(&packed)
                .and_then(psibase::packed_header_block_id)
                .map_err(|e| Error::msg(format!("block: {e}")))?,
            header: block.block.header.clone(),
        };
        let id = info.blockId;
        let text = block_text(&info.header, &id);
        if info.header.blockNum <= self.commit_index {
            log::debug!(target: "block", "{text}: Block ignored because it is before commitIndex");
            return Ok((None, false));
        }
        if self.blocks.contains_key(&id) {
            log::debug!(target: "block", "{text}: Block skipped because it is already known");
            return Ok((self.states.contains_key(&id).then_some(id), false));
        }
        let previous = info.header.previous;
        let Some(prev) = self.states.get(&previous) else {
            log::debug!(target: "block", "{text}: Block dropped because its parent is missing");
            return Ok((None, false));
        };
        if self.test_executor.is_none() {
            // A block without its proofs section is for a node that asked
            // for such blocks (doc/consensus/block-sections.md, section 4).
            // This node verifies proofs: it does not keep, execute or pass
            // on a block it cannot verify them for.
            if block.block.proofs.is_none() && self.system_context.verifies_transaction_proofs() {
                return Err(Error::msg(format!("{text}: block has no proofs section")));
            }
            // The body is the one the header names (R7): before the
            // signature is verified, and before anything of the block is
            // kept, executed or passed on.
            // (P: the part of commits is hashed as it lies in the bytes
            // received, not packed again.)
            let matches = psibase::packed_signed_block_block_bytes(&packed)
                .is_ok_and(|bytes| psibase::received_body_matches_header(&block.block, bytes));
            if !matches {
                return Err(Error::msg(format!("{text}: {BODY_IS_NOT_THE_HEADERS}")));
            }
            self.bodies_checked += 1;
            // Catch-up: a block of the past whose header changes nothing of
            // the consensus (the producers and their keys) is taken on its
            // hash link for now. Before it is executed, `verify_path`
            // verifies it or a block that builds on it.
            if self.catch_up && self.follows && link_suffices(prev, &info) && of_the_past(&info) {
                // not settled
            } else {
                let checked = store_fault_at("signature-arrival").and_then(|()| {
                    validate_block_signature(&self.system_context, prev, &info, &block.signature)
                });
                // A failure of the node's own under the check says
                // nothing of the signature, as under a block's execution
                // (`execute_fork`):
                match checked {
                    Ok(_) => {
                        self.signatures_verified += 1;
                        self.signature_settled.insert(id);
                    }
                    // The store failed, and not for lack of room: the
                    // node stops (`ForkDb::store_failed`).
                    Err(e @ Error::Storage(_)) => {
                        self.store_failed = Some((
                            format!("{text}: its signature was not checked"),
                            e.to_string(),
                        ));
                        return Err(e);
                    }
                    // The store had no room: the node is told so and
                    // stops as it does for a block it had no room to
                    // execute (`ForkDb::refused_for_space`). The block is
                    // not kept and not rejected.
                    Err(e @ Error::StorageFull(_)) => {
                        self.refused_for_space = Some((id, e.to_string()));
                        return Err(e);
                    }
                    // This node could not run the check (the engine, a
                    // time-out, a deferral): the block is taken on its
                    // hash link, as a block of the past is, and its
                    // signature is checked before it is executed
                    // (`settle_signatures`, `verify_path`, which leave a
                    // block they cannot check for the same cause untaken
                    // or let it come again). Its peer is not dropped.
                    Err(e @ (Error::Engine(_) | Error::Timeout | Error::Deferred(_))) => {
                        log::warn!(target: "block", "{text}: the signature could not be checked as the block arrived ({e}); it is checked before the block is executed");
                        self.signature_checks_put_off += 1;
                    }
                    // The signature is not the producer's.
                    Err(e @ Error::Other(_)) => return Err(e),
                }
            }
        }
        // (C++: the block is in `blocks` from here on, also if making the
        // state throws. See NOTES.md, "In the C++".)
        self.blocks.insert(
            id,
            StoredBlock {
                packed,
                block: Rc::new(block),
                body_checked: self.test_executor.is_none(),
            },
        );
        let mut state =
            BlockHeaderState::next(&self.system_context, &self.writer, prev, info, None)?;
        if prev.invalid {
            log::debug!(target: "block", "{text}: Block parent is invalid");
            state.invalid = true;
        } else if self.by_order_index.contains_key(&prev.order()) {
            self.by_order_index.insert(state.order(), id);
        } else {
            log::debug!(target: "block", "{text}: Block is outside current tree");
        }
        self.states.insert(id, state);
        Ok((Some(id), true))
    }

    /// \pre The block must not be in the current chain and must not have
    /// any children. Practically speaking, this function can only be called
    /// immediately after insert, before any fork switch.
    /// \post This removes the need for a fork switch if the erased block is
    /// the only reason why a fork switch is needed.
    pub fn erase(&mut self, id: &Checksum256) {
        if let Some(state) = self.states.remove(id) {
            debug_assert!(!self.in_best_chain(&state.xid()));
            self.by_order_index.remove(&state.order());
        }
        self.blocks.remove(id);
        self.signature_settled.remove(id);
        self.data_untaken.remove(id);
        // (The row under its id goes with it, as in `gc`; never the row
        // of a block of the node's chain.)
        if self.verified_block_data.remove(id)
            || self
                .get_block_id(get_block_num(id))
                .map_or(true, |on_chain| on_chain != *id)
        {
            if let Err(e) = self.remove_block_data(id) {
                log::warn!(target: "chain", "the consensus data stored under block {} {} was not removed: {e}", get_block_num(id), id_text(id));
            }
        }
    }

    /// Rust only (catch-up): [`ForkDb::erase`] for a block that other
    /// blocks may already build on (a block that waited in the node's
    /// queue while later ones were inserted behind it): they go with it.
    /// A block left without the block it builds on would be chosen as a
    /// head that cannot be reached. Returns how many blocks went.
    pub fn erase_with_descendants(&mut self, id: &Checksum256) -> usize {
        // (Ids sort by block number: one pass finds every descendant.)
        let mut gone: BTreeSet<Checksum256> = BTreeSet::new();
        gone.insert(*id);
        let ids: Vec<Checksum256> = self
            .states
            .iter()
            .filter_map(|(other, state)| {
                (other == id || gone.contains(&state.info.header.previous)).then(|| {
                    gone.insert(*other);
                    *other
                })
            })
            .collect();
        for other in ids.iter().rev() {
            self.erase(other);
        }
        // (A block that has no state yet only has its bytes.)
        self.erase(id);
        gone.len()
    }

    /// \pre A fork switch is not required
    pub fn get_head(&self) -> &BlockHeader {
        &self.head_state().info.header
    }
    /// \pre A fork switch is not required
    pub fn get_head_state(&self) -> &BlockHeaderState {
        self.head_state()
    }
    fn head_state(&self) -> &BlockHeaderState {
        self.states.get(&self.head).expect("the head has a state")
    }

    pub fn get(&self, id: &Checksum256) -> Result<Option<StoredBlock>> {
        if let Some(block) = self.blocks.get(id) {
            return Ok(Some(block.clone()));
        }
        let Some(revision) = self.head_state().revision.clone() else {
            return Ok(None);
        };
        let db = Database::new(self.system_context.shared_database.clone(), revision);
        let _session = db.start_read()?;
        let block_num = get_block_num(id);
        if let Some(block) = db.get_block(block_num)? {
            if db.stored_block_id(block_num)? == Some(*id) {
                let proof = db
                    .kv_get::<Vec<u8>, _>(DbId::BlockProof, &block_num)?
                    .unwrap_or_default();
                return Ok(Some(StoredBlock::from_block(SignedBlock {
                    block,
                    signature: proof,
                    auxConsensusData: self.get_block_data(id)?,
                })));
            }
        }
        Ok(None)
    }

    /// Block `id` as the block log has it, if it is there (on the head's
    /// chain, written): its row as it is, nothing inflated, with its
    /// signature and its consensus data.
    #[allow(clippy::type_complexity)]
    pub fn get_stored(
        &self,
        id: &Checksum256,
    ) -> Result<Option<(Vec<u8>, Vec<u8>, Option<Vec<u8>>)>> {
        let Some(revision) = self.head_state().revision.clone() else {
            return Ok(None);
        };
        let db = Database::new(self.system_context.shared_database.clone(), revision);
        let _session = db.start_read()?;
        let block_num = get_block_num(id);
        let Some(row) = db.kv_get_raw(DbId::BlockLog, &psio::to_key(&block_num))? else {
            return Ok(None);
        };
        match psibase::stored_block_id(&row) {
            Ok(stored) if stored == *id => {}
            _ => return Ok(None),
        }
        // A block still in memory goes out with the signature and the
        // consensus data it has there, as `get` gives them: a block this
        // node produced carries the commits of the block it commits
        // (`set_produced_block_data`), which no row holds. Without them a
        // BFT block that ends a joint consensus is refused by every peer
        // ("Missing irreversibility proof").
        if let Some(block) = self.blocks.get(id) {
            return Ok(Some((
                row,
                block.block.signature.clone(),
                block.block.auxConsensusData.clone(),
            )));
        }
        let proof = db
            .kv_get::<Vec<u8>, _>(DbId::BlockProof, &block_num)?
            .unwrap_or_default();
        Ok(Some((row, proof, self.get_block_data(id)?)))
    }

    /// \pre A fork switch is not required
    /// The zero id if there is no such block.
    pub fn get_block_id(&self, num: BlockNum) -> Result<Checksum256> {
        if let Some(id) = self.by_blocknum_index.get(&num) {
            return Ok(*id);
        }
        if let Some(id) = self.block_id_cache.borrow().get(&num) {
            return Ok(*id);
        }
        let Some(revision) = self.head_state().revision.clone() else {
            return Ok(Checksum256::default());
        };
        let db = Database::new(self.system_context.shared_database.clone(), revision);
        let _session = db.start_read()?;
        let mut found = true;
        // (Headers only: nothing of a stored block is decompressed.)
        let id = if let Some(next) = db.get_block_header(num.wrapping_add(1))? {
            next.previous
        } else if let Some(id) = db.stored_block_id(num)? {
            id
        } else {
            found = false;
            Checksum256::default()
        };
        // (`found`, not "the id is not zero": block 1, the state before
        // genesis, has the zero id, and it is what a peer that synced from
        // genesis and never sent a block is at (`last_received`). Without
        // this every new head unpacked the genesis block once per such
        // peer: 0.27 s per block on a producer with one C++ follower,
        // measured; T23.)
        if num < self.commit_index && found {
            let mut cache = self.block_id_cache.borrow_mut();
            if cache.len() >= 4096 {
                cache.clear();
            }
            cache.insert(num, id);
        }
        Ok(id)
    }

    /// \pre A fork switch is not required
    pub fn get_block_by_num(&self, num: BlockNum) -> Result<Option<StoredBlock>> {
        if let Some(id) = self.by_blocknum_index.get(&num) {
            return self.get(id);
        }
        let Some(revision) = self.head_state().revision.clone() else {
            return Ok(None);
        };
        let db = Database::new(self.system_context.shared_database.clone(), revision);
        let _session = db.start_read()?;
        match db.get_block(num)? {
            Some(block) => {
                let proof = db
                    .kv_get::<Vec<u8>, _>(DbId::BlockProof, &num)?
                    .unwrap_or_default();
                let id = db
                    .stored_block_id(num)?
                    .unwrap_or_else(|| BlockInfo::new(block.header.clone()).blockId);
                Ok(Some(StoredBlock::from_block(SignedBlock {
                    block,
                    signature: proof,
                    auxConsensusData: self.get_block_data(&id)?,
                })))
            }
            None => Ok(None),
        }
    }

    /// \pre id represents a known block (the C++ dereferences; here an
    /// unknown block is an error)
    pub fn get_prev_id(&self, id: &Checksum256) -> Result<Checksum256> {
        match self.get(id)? {
            Some(block) => Ok(block.block.block.header.previous),
            None => Err(Error::msg(format!("block {} is not known", id_text(id)))),
        }
    }

    pub fn set_term(&mut self, term: psibase::TermNum) {
        self.current_term = term;
    }
    pub fn current_term(&self) -> psibase::TermNum {
        self.current_term
    }

    /// \post fork switch needed
    /// \post only blocks that are descendents of root will be considered
    /// as the head block
    pub fn set_subtree(&mut self, root: &Checksum256, reason: &str) -> ForkResult<()> {
        let Some(root_state) = self.states.get(root) else {
            return Err(Error::msg("set_subtree: unknown block").into());
        };
        debug_assert!(root_state.info.header.term <= self.current_term);
        let text = block_text(&root_state.info.header, root);
        if root_state.invalid {
            log::error!(target: "chain", "{text}: Consensus failure: invalid block {reason}");
            return Err(ForkError::ConsensusFailure);
        }
        log::debug!(target: "chain", "{text}: Setting subtree {reason}");
        if !self.by_order_index.contains_key(&root_state.order()) {
            // The new root is not a descendant of the current root.
            // refill the index with all blocks
            self.by_order_index.clear();
            for (id, state) in &self.states {
                if !state.invalid {
                    self.by_order_index.insert(state.order(), *id);
                }
            }
        }
        // Prune blocks that are not descendants of root
        let mut ids = std::collections::BTreeSet::new();
        let states = &self.states;
        self.by_order_index.retain(|_, id| {
            if id == root
                || states
                    .get(id)
                    .is_some_and(|s| ids.contains(&s.info.header.previous))
            {
                ids.insert(*id);
                true
            } else {
                false
            }
        });
        debug_assert!(!self.by_order_index.is_empty());
        Ok(())
    }

    /// \pre root is in byOrderIndex
    fn blacklist_subtree(&mut self, root: &Checksum256) {
        let Some(root_state) = self.states.get_mut(root) else {
            return;
        };
        debug_assert!(!root_state.invalid);
        root_state.invalid = true;
        let from = root_state.order();
        if !self.by_order_index.contains_key(&from) {
            // The block is not a candidate itself: fork choice is confined
            // to the descendants of a later block (`set_subtree`: a block
            // that later headers made irreversible before this one was
            // executed). Everything on it is invalid all the same, that
            // block too; nothing is left to choose, and the caller ends
            // with a consensus failure. (Before: nothing was removed, and
            // `async_switch_fork` chose the same block and executed this
            // one again, without end. The C++ node:
            // `ForkDb::blacklist_subtree`, the same branch;
            // gofractally/psibase#2434.)
            let ids: Vec<Checksum256> = self.states.range(*root..).map(|(id, _)| *id).collect();
            // (ids are in order of height: a block comes after the block
            // it is on)
            for id in ids {
                let previous = self.states[&id].info.header.previous;
                if self.states.get(&previous).is_some_and(|p| p.invalid) {
                    self.states.get_mut(&id).expect("state").invalid = true;
                }
            }
            let states = &self.states;
            self.by_order_index
                .retain(|_, id| states.get(id).is_none_or(|s| !s.invalid));
            return;
        }
        let candidates: Vec<(BlockOrder, Checksum256)> = self
            .by_order_index
            .range(from..)
            .map(|(order, id)| (*order, *id))
            .collect();
        for (order, id) in candidates {
            let previous = self.states[&id].info.header.previous;
            if self.states.get(&previous).is_some_and(|p| p.invalid) {
                self.states.get_mut(&id).expect("state").invalid = true;
            }
            if self.states[&id].invalid {
                self.by_order_index.remove(&order);
            }
        }
    }

    /// C++ `async_switch_fork`: makes the best viable block the head,
    /// executing what has not been executed. Returns the new head if the
    /// head changed (the C++ `callback`).
    ///
    /// A block that cannot be made the head is not offered twice: the
    /// second offer ends the call with [`REFUSED_BLOCK_OFFERED_AGAIN`].
    pub fn async_switch_fork(
        &mut self,
        on_accept_block: OnAcceptBlock<'_>,
    ) -> ForkResult<Option<BlockInfo>> {
        let original_head = self.head;
        let original_order = self.head_state().order();
        // The block the turn before this one could not make the head
        let mut refused: Option<Checksum256> = None;
        loop {
            let limit: BlockOrder = (self.current_term.wrapping_add(1), 0, Checksum256::default());
            let Some((_, new_head)) = self.by_order_index.range(..limit).next_back() else {
                log::error!(target: "chain", "Consensus failure: failed to switch forks, because there is no viable head block");
                return Err(ForkError::ConsensusFailure);
            };
            let new_head = *new_head;
            // A block that could not be made the head has a block on its
            // path that was refused, and that block was marked invalid
            // with everything on it (`blacklist_subtree`), so the index
            // does not offer it again. If it does, the marking was left
            // out somewhere, and this loop would execute the same blocks
            // without end: an error of this program, said once. (A
            // node's own guard: it decides nothing between nodes.)
            if refused == Some(new_head) {
                return Err(Error::msg(REFUSED_BLOCK_OFFERED_AGAIN).into());
            }
            // T23: Also consider the block currently being built, if it exists
            if let Some(bc) = &self.block_context {
                let pending: BlockOrder = {
                    let current = bc.current.borrow();
                    (
                        current.header.term,
                        current.header.blockNum,
                        Checksum256::default(),
                    )
                };
                if
                // We should always abandon an unbooted chain
                !bc.need_genesis_action.get()
                    // If the previous head block is no longer viable, we need
                    // to abort the pending block regardless of block ordering.
                    && self.by_order_index.contains_key(&original_order)
                    // The block id of the pending block is still unknown. Only
                    // keep the pending block if it is definitely better than
                    // new_head.
                    && self.states[&new_head].order() < pending
                {
                    if original_head != self.head {
                        // We were already on this fork, so we know that it's
                        // definitely good.
                        let res = self.try_set_head(original_head, on_accept_block)?;
                        debug_assert!(res);
                    }
                    return Ok(None);
                }
            }
            if self.try_set_head(new_head, on_accept_block)? {
                break;
            }
            refused = Some(new_head);
        }
        if self.head != original_head {
            // Says nothing if the head is the last block published
            self.ui_events_head_is();
            Ok(Some(self.head_state().info.clone()))
        } else {
            Ok(None)
        }
    }

    /// State deltas, at start. A node names the delta of its head from
    /// the head's entry in the fork database. A head that this node
    /// produced may have no reference there, and no file, when the node
    /// was stopped before the delta thread finished (closing a block
    /// waits for nothing): the head is then run again on the state it
    /// was produced on, which the fork database kept beside it, to make
    /// the delta and what names it. Nothing of the run is stored but
    /// those; its block id must be the head's, and what it makes must be
    /// what the entry names if the entry names something.
    fn regenerate_head_delta(&mut self) -> Result<()> {
        let Some(deltas) = self.system_context.state_deltas.borrow().clone() else {
            return Ok(());
        };
        let head = self.head_state().clone();
        if head.block_num() < 2 {
            return Ok(());
        }
        let sc = self.system_context.clone();
        let stored = sc
            .shared_database
            .get_delta_reference(&self.writer, head.block_id())?;
        let has_bytes = deltas.has(head.block_id())?;
        if stored.is_some() && has_bytes {
            return Ok(());
        }
        let text = block_text(&head.info.header, head.block_id());
        let Some((before, parent_delta)) = sc
            .shared_database
            .get_before_head(&self.writer, &head.info.header.previous)?
        else {
            match stored {
                // The reference stands; the bytes are what a peer can
                // send again.
                Some(_) => {
                    log::warn!(target: "chain", "{text}: the bytes of the state delta of the head are not on this node (it names the delta from its store; a peer that asks for the bytes gets none)")
                }
                // (Not a state of this version: a block's entry has the
                // reference from the publication that made it the head,
                // and a snapshot without one is refused.)
                None => {
                    log::error!(target: "chain", "{text}: this node has no reference of the state delta of its head; it neither runs nor produces the next block")
                }
            }
            return Ok(());
        };
        let started = std::time::Instant::now();
        let info = self.read_head(&before)?;
        check(
            info.blockId == head.info.header.previous,
            "the state kept beside the head is not the state before the head",
        )?;
        let prev = match self.states.get(&info.blockId) {
            Some(prev) if prev.revision.is_some() => prev.clone(),
            _ => {
                let prev = BlockHeaderState::from_revision(info, &sc, before)?;
                prev.load_auth_state(&sc, &self.writer)?;
                prev
            }
        };
        let block = self
            .blocks
            .get(head.block_id())
            .map(|stored| stored.block.clone())
            .ok_or_else(|| Error::msg("the head block is not in the block log"))?;
        let mut again = head.clone();
        again.revision = None;
        execute_checked_block_state(
            &sc,
            &self.writer,
            &prev,
            again,
            &block,
            false,
            false,
            false,
            false,
            parent_delta,
        )
        .map_err(|failure| {
            Error::msg(format!(
                "{text}: making the state delta of the head again: {}",
                failure.error
            ))
        })?;
        deltas.stored(head.block_id())?;
        let reference = deltas.made(head.block_id())?.ok_or_else(|| {
            Error::msg(format!(
                "{text}: the head was run again and no state delta was made"
            ))
        })?;
        if let Some(stored) = stored {
            check(
                stored == reference,
                "the state delta of the head, made again, is not the one the head's entry names",
            )?;
        }
        sc.shared_database
            .set_delta_reference(&self.writer, head.block_id(), &reference)?;
        log::info!(
            target: "chain",
            "{text}: made the state delta of the head again ({} bytes, {:.3} ms)",
            reference.size,
            started.elapsed().as_secs_f64() * 1000.0
        );
        Ok(())
    }

    fn try_set_head(
        &mut self,
        new_head: Checksum256,
        on_accept_block: OnAcceptBlock<'_>,
    ) -> ForkResult<bool> {
        if self.head == new_head {
            // (Commits of a run that are still owed: `commit_what_the_run_asked_for`.)
            if !self.commit_wanted.is_empty() {
                self.commit_what_the_run_asked_for()?;
            }
            return Ok(true);
        }
        let new_num = self.states[&new_head].block_num();
        let head_num = self.head_state().block_num();
        let conflict = |this: &ForkDb| {
            let state = &this.states[&new_head];
            log::error!(target: "chain", "{}: Consensus failure: multiple conflicting forks confirmed", block_text(&state.info.header, &new_head));
            ForkError::ConsensusFailure
        };
        if new_num < head_num {
            if new_num < self.commit_index {
                return Err(conflict(self));
            }
            self.by_blocknum_index.split_off(&(new_num + 1));
        }
        let mut id = new_head;
        let mut i = new_num;
        while i > head_num {
            self.by_blocknum_index.entry(i).or_insert(id);
            id = self.get_prev_id(&id)?;
            i -= 1;
        }
        let mut n = new_num.min(head_num);
        loop {
            let Some((&num, &current)) = self.by_blocknum_index.range(..=n).next_back() else {
                // (C++: assert(iter != begin))
                return Err(Error::msg("no common block with the current chain").into());
            };
            if current == id {
                let executed = self.execute_fork(num, on_accept_block);
                if executed.is_err() {
                    self.executing = None;
                    self.slice_end = None;
                    self.commit_wanted.clear();
                }
                return if executed? {
                    // (The end of a slice of the path, if it was not all
                    // executed: `execute_fork`.)
                    self.head = self.slice_end.take().unwrap_or(new_head);
                    debug_assert!(self.head_state().revision.is_some());
                    self.forget_untaken_the_head_passed();
                    self.commit_what_the_run_asked_for()?;
                    Ok(true)
                } else {
                    self.commit_what_the_run_asked_for()?;
                    Ok(false)
                };
            }
            if num <= self.commit_index {
                return Err(conflict(self));
            }
            self.by_blocknum_index.insert(num, id);
            id = self.get_prev_id(&id)?;
            n = num - 1;
        }
    }

    /// The blocks with a scheduled snapshot that are executed and whose
    /// commit is owed (a catch-up run's commits are paid over several
    /// calls): a node that stops now leaves their state checksums
    /// uncomputed. For the line the node logs when it stops, and the tests.
    pub fn checkpoints_owed(&self) -> u64 {
        let owed = self
            .commit_wanted
            .iter()
            .filter(|(_, asker)| self.in_best_chain_id(asker))
            .map(|(num, _)| *num)
            .max()
            .unwrap_or(0)
            .min(self.head_state().block_num());
        (self.commit_index..owed)
            .filter_map(|num| self.by_blocknum_index.get(&num))
            .filter_map(|id| self.states.get(id))
            .filter(|state| self.should_make_snapshot(state).unwrap_or(false))
            .count() as u64
    }

    /// See [`ForkDb::commit`]: the head is now the last block of the run
    /// that was executed.
    fn commit_what_the_run_asked_for(&mut self) -> ForkResult<()> {
        self.executing = None;
        // Only what a block of the chain that won asked for: a commit is
        // by number, and a request of a block on another fork is about
        // that fork's block of the number.
        // (A request of a block that has not been executed yet is kept
        // for when it has: a slice of a run ends before such blocks, and
        // their headers asked when they were inserted.)
        let all = std::mem::take(&mut self.commit_wanted);
        let wanted = all
            .iter()
            .filter(|(_, asker)| self.in_best_chain_id(asker))
            .map(|(num, _)| *num)
            .max();
        self.commit_wanted = all
            .into_iter()
            .filter(|(_, asker)| {
                self.states
                    .get(asker)
                    .is_some_and(|state| state.revision.is_none() && !state.invalid)
            })
            .collect();
        let Some(wanted) = wanted else { return Ok(()) };
        let wanted = wanted.min(self.head_state().block_num());
        if !self.may_slice {
            if wanted > self.commit_index {
                self.commit(wanted)?;
            }
            return Ok(());
        }
        // For the caller that comes back for the rest, committing has a
        // budget of its own: a block with a scheduled snapshot has its
        // state checksum computed when it is committed, which can cost
        // many times what executing it did, and a slice that executed
        // half a second of blocks would otherwise commit them all before
        // it returned. One block at a time, the clock looked at between
        // them: past `slice_time`, what is left is asked for again by the
        // head (a block of this chain, executed) and `more_waits` is set.
        // So a call returns at most one block's execution and one block's
        // commit past two budgets. (A path with a block that fails is
        // tried again by `async_switch_fork` and can pay another budget of
        // commits in the same call: once per block that fails.)
        //
        // What is owed is one request, of the head. If the node then
        // follows another fork that leaves this head, the request goes
        // with it (the filter above): what that fork commits, its own
        // blocks ask for.
        //
        // What it costs to owe: the blocks that are executed and not yet
        // committed keep their state alive (each state holds its revision
        // until gc drops it behind the commit point). That is bounded by
        // how the node sizes its runs, about a second of execution and
        // commit at the pace of the run before, not by anything here: a
        // call executes up to `slice_time` of blocks before it pays
        // `slice_time` of commits.
        //
        // A node that is stopped with commits owed does not pay them: it
        // starts again from the head it published, and the blocks between
        // the old commit point and that head are behind the new one
        // without `on_commit` having run for them. For a block with a
        // scheduled snapshot that means its state checksum is not computed
        // or compared by this node (`checkpoints_owed` says how many when
        // the node stops; see NOTES.md). Paying them at a stop would hold
        // the stop for as long as they take.
        let started = std::time::Instant::now();
        while self.commit_index < wanted {
            self.commit(self.commit_index + 1)?;
            if self.commit_index < wanted && started.elapsed() >= self.commit_time {
                self.commit_wanted.push((wanted, self.head));
                self.more_waits = true;
                self.commits_deferred += 1;
                break;
            }
        }
        Ok(())
    }

    /// \pre the state of prev has been set
    fn execute_block(
        &mut self,
        prev: &Checksum256,
        id: &Checksum256,
        on_accept_block: OnAcceptBlock<'_>,
        store_revision: bool,
    ) -> ForkResult<Executed> {
        let state = self.states[id].clone();
        if state.revision.is_some() {
            return Ok(Executed::Accepted);
        }
        let text = block_text(&state.info.header, id);
        let prev_state = self.states[prev].clone();
        let Some(stored) = self.get(id)? else {
            return Err(Error::msg("the block of a state is missing").into());
        };
        let started = std::time::Instant::now();
        let result: Result<BlockHeaderState> = match &self.test_executor {
            _ if self.execute_block_fails.is_some() => {
                Err(self.execute_block_fails.clone().expect("checked"))
            }
            _ if store_fault_at("execute").is_err() => Err(Error::Storage(
                "test fault: the store fails at execute".to_string(),
            )),
            Some(executor) => executor(&prev_state, &stored.block).map(|revision| {
                let mut state = state.clone();
                // (a state a test made, of this block from here on: the
                // head's key names the block)
                state.revision = Some(revision.for_block(id));
                state
            }),
            None => {
                // P: the block log's row of a block that was received is
                // made of the bytes received (`block_context.rs` writes it).
                *self.system_context.received_row.borrow_mut() =
                    psibase::packed_signed_block_block_bytes(&stored.packed)
                        .and_then(psibase::stored_from_packed)
                        .ok()
                        .map(|row| (*id, std::sync::Arc::new(row)));
                let result = execute_checked_block_state(
                    &self.system_context,
                    &self.writer,
                    &prev_state,
                    state,
                    &stored.block,
                    store_revision,
                    // (Not in catch-up mode: as the C++, which verifies when
                    // it inserts and again here.)
                    !(self.catch_up && self.signature_settled.contains(id)),
                    self.stream_executed,
                    stored.body_checked,
                    None,
                )
                .map(|executed| {
                    // For execute_fork, which makes the block the head
                    self.executed_ui_events = Some((*id, executed.events));
                    // (one that was there, of a block never published, goes
                    // here and says so)
                    self.executed_ui_stream = executed.ui_stream.map(|stream| (*id, stream));
                    executed.state
                })
                .map_err(|failure| failure.error);
                self.system_context.received_row.borrow_mut().take();
                result
            }
        };
        match result {
            Ok(executed) => {
                let transactions = stored.block.block.transactions.len();
                if transactions != 0 {
                    log::info!(target: "block", "{text}: Validated block: {transactions} transactions, {:.3} ms", started.elapsed().as_secs_f64() * 1000.0);
                }
                self.states.get_mut(id).expect("state").revision = executed.revision.clone();
                self.blocks_executed += 1;
                self.boot_watch
                    .after_block(&self.system_context, executed.revision.as_ref());
                if self
                    .untaken
                    .as_ref()
                    .is_some_and(|untaken| untaken.id == *id)
                {
                    let untaken = self.untaken.take().expect("checked");
                    log::info!(target: "block",
                        "{text}: executed, after {} attempts failed in {} s. The last error was: {}",
                        untaken.attempts, crate::clock::now().saturating_duration_since(untaken.first).as_secs(), untaken.error);
                }
                self.execute_time += started.elapsed();
                if !store_revision && self.test_executor.is_none() {
                    // A block with a scheduled snapshot is kept after
                    // all: its state is read by id from when a signature
                    // of it comes (`on_state_signature`), which can be
                    // before this node commits the block.
                    let state = &self.states[id];
                    if self.should_make_snapshot(state).unwrap_or(true) {
                        let revision = state.revision.clone().expect("executed");
                        if let Err(e) = self
                            .system_context
                            .shared_database
                            .write_revision(&self.writer, id, &revision)
                            .map_err(Error::from)
                            .and_then(|()| self.head_delta_of(id).map(|_| ()))
                        {
                            log::error!(target: "chain", "{}: storing the state failed: {e}", id_text(id));
                            self.unstored.insert(*id);
                        }
                    } else {
                        self.unstored.insert(*id);
                        self.blocks_not_stored += 1;
                    }
                }
                // Node-local: the health sampler's counters (this thread's
                // own block of them; no lock, nothing shared is written).
                crate::health::counters::node().block_applied(
                    executed.block_num(),
                    started.elapsed().as_micros() as u64,
                    stored.packed.len() as u64,
                    transactions as u64,
                );
                match on_accept_block(self, &executed) {
                    Ok(()) => {}
                    Err(ForkError::ConsensusFailure) => return Err(ForkError::ConsensusFailure),
                    Err(ForkError::Other(e)) => {
                        log::error!(target: "block", "{text}: on_accept_block needs to handle any errors, but it failed with: {e}");
                    }
                }
                log::info!(target: "block", "{text}: Accepted block");
                Ok(Executed::Accepted)
            }
            Err(e) => {
                // The error is this block's own (`BlockFailure::error`, or
                // the test executor's), and what it says of the block is
                // its type: not a flag of the store, which a refused
                // write of anything else on any thread would set, and not
                // its text, which a service can make. Every kind of the
                // node's own failures (`index_threads::is_node_failure`,
                // the closed list) is kept apart from a block's failure:
                // such an error says nothing of the block.
                match e {
                    Error::StorageFull(_) => {
                        log::warn!(target: "block", "{text}: {e}");
                        Ok(Executed::NoRoom(e))
                    }
                    Error::Storage(_) => {
                        log::warn!(target: "block", "{text}: {e}");
                        Ok(Executed::StoreFailed(e))
                    }
                    // (logged where it is counted: `note_untaken`)
                    Error::Engine(_) | Error::Timeout | Error::Deferred(_) => {
                        Ok(Executed::Untaken(e))
                    }
                    Error::Other(_) => {
                        log::warn!(target: "block", "{text}: {e}");
                        self.last_rejected = Some((*id, e.to_string()));
                        Ok(Executed::Invalid)
                    }
                }
            }
        }
    }

    /// Stores the state of an executed block that was left unstored
    /// (catch-up) under its id and publishes it as the head, and gives the
    /// node's hub the events that waited for that.
    fn publish_unstored(
        &mut self,
        id: &Checksum256,
        events: &mut Vec<(Checksum256, Vec<crate::block_context::EmittedEvent>)>,
    ) -> ForkResult<()> {
        let revision = self.states[id].revision.clone().expect("executed");
        // The entry is stored with the head's move, in one publication of
        // the fork database (`SharedDatabase::set_head`): the head never
        // names a block without one.
        set_head_executed(&self.system_context, &self.writer, revision)?;
        self.release_block_hold(id);
        self.unstored.remove(id);
        for (id, events) in events.drain(..) {
            self.executed_ui_events = Some((id, events));
            self.publish_ui_events(&id);
        }
        Ok(())
    }

    /// Catch-up: settles the producers' signatures of a path whose blocks
    /// were inserted on their hash links. Verified are the last block, and
    /// every block at which the consensus state changes or that comes
    /// just before such a block; a block between is stood for by the
    /// settled block that builds on it ([`link_suffices`]). Returns the first block
    /// found with a signature that does not verify: nothing of the path
    /// has been executed then, and the caller rejects it and what builds
    /// on it (the path that is left is settled when it is executed).
    fn verify_path(
        &mut self,
        from: &Checksum256,
        path: &[(BlockNum, Checksum256)],
    ) -> Option<(BlockNum, Checksum256, Error)> {
        if self.test_executor.is_some() || !self.catch_up {
            return None;
        }
        // From the end: the last block is verified; a block is stood for
        // if the block after it is settled and left the consensus as this
        // one left it.
        let mut next_stands_for_this = false;
        let mut stood_for = Vec::new();
        for i in (0..path.len()).rev() {
            let (num, id) = path[i];
            let prev_id = if i == 0 { *from } else { path[i - 1].1 };
            let state = &self.states[&id];
            let prev = &self.states[&prev_id];
            let quiet = link_suffices(prev, &state.info);
            if !self.signature_settled.contains(&id) {
                if next_stands_for_this && quiet {
                    log::debug!(target: "block", "{}: the producer's signature is not verified: the settled block that builds on it stands for it", block_text(&state.info.header, &id));
                    stood_for.push(id);
                } else {
                    let signature = &self.blocks[&id].block.signature;
                    if let Err(e) = store_fault_at("signature-path").and_then(|()| {
                        validate_block_signature(&self.system_context, prev, &state.info, signature)
                    }) {
                        log::warn!(target: "block", "{}: {e}", block_text(&state.info.header, &id));
                        // What was to be stood for by this block or what
                        // follows it is not settled.
                        // (Only a failure of the block's own is a
                        // rejection: the caller keeps the node's own
                        // failures apart, as for an execution.)
                        if matches!(e, Error::Other(_)) {
                            self.last_rejected = Some((id, e.to_string()));
                        }
                        return Some((num, id, e));
                    }
                    self.signatures_verified += 1;
                    self.signature_settled.insert(id);
                }
            }
            // This block stands for the one before it if this one changed
            // nothing: then the one before it was signed under the same
            // consensus as this one.
            next_stands_for_this = quiet;
        }
        self.signatures_by_link += stood_for.len() as u64;
        self.signature_settled.extend(stood_for);
        None
    }

    /// Whether the producer's signature of a block is settled: verified,
    /// or stood for by a verified block that builds on it. Until it is,
    /// the node does nothing that the block's header asks for.
    pub fn signature_settled(&self, id: &Checksum256) -> bool {
        self.test_executor.is_some() || self.signature_settled.contains(id)
    }

    /// Catch-up: settles the signatures of blocks that were inserted on
    /// their hash links, `ids` in the order they were inserted (a block
    /// after the block it builds on). The rule is that of
    /// [`ForkDb::verify_path`], over whatever tree the blocks are: a block
    /// is stood for by a settled block that builds on it if neither
    /// changes the consensus; every other block is verified. A block whose
    /// signature does not verify is erased with the blocks of `ids` that
    /// build on it.
    ///
    /// A block whose check this node could not run (the engine, a
    /// timeout, work put off) is neither: it stays as it is, not settled,
    /// and is the block this node could not take ([`Untaken`]), tried
    /// again on that schedule, here and where a path is executed
    /// ([`ForkDb::verify_path`]). Returns the blocks that are settled, in
    /// order, up to the first such block, and then that block and what
    /// came after it, which the caller gives again: what a header asks
    /// for is done in the order the blocks came.
    pub fn settle_signatures(
        &mut self,
        ids: &[Checksum256],
    ) -> (Vec<Checksum256>, Vec<Checksum256>) {
        // Blocks that a settled block builds on without changing anything.
        let mut stood_for_by_a_child: BTreeSet<Checksum256> = BTreeSet::new();
        let mut bad: BTreeSet<Checksum256> = BTreeSet::new();
        let mut put_off: BTreeSet<Checksum256> = BTreeSet::new();
        for id in ids.iter().rev() {
            let Some(state) = self.states.get(id) else {
                continue;
            };
            let previous = state.info.header.previous;
            let Some(prev) = self.states.get(&previous) else {
                continue;
            };
            let quiet = link_suffices(prev, &state.info);
            if !self.signature_settled.contains(id) {
                if quiet && stood_for_by_a_child.contains(id) {
                    log::debug!(target: "block", "{}: the producer's signature is not verified: the settled block that builds on it stands for it", block_text(&state.info.header, id));
                    self.signatures_by_link += 1;
                } else if self.untaken_waits(id, id) {
                    // (too soon after the last attempt)
                    put_off.insert(*id);
                    continue;
                } else {
                    let signature = &self.blocks[id].block.signature;
                    if let Err(e) = store_fault_at("signature-settle").and_then(|()| {
                        validate_block_signature(&self.system_context, prev, &state.info, signature)
                    }) {
                        log::warn!(target: "block", "{}: {e}", block_text(&state.info.header, id));
                        match &e {
                            // Not a bad signature: the block goes (it is
                            // not marked, and comes again from a peer) and
                            // the node is told that it has no room.
                            Error::StorageFull(_) => {
                                self.refused_for_space = Some((*id, e.to_string()))
                            }
                            // The same for a store that failed otherwise:
                            // the node stops.
                            Error::Storage(_) => {
                                let text = block_text(&state.info.header, id);
                                self.store_failed = Some((
                                    format!("{text}: its signature was not checked"),
                                    e.to_string(),
                                ));
                            }
                            // This node could not run the check: the block
                            // stays, not settled, and is tried again as a
                            // block that could not be executed is.
                            Error::Engine(_) | Error::Timeout | Error::Deferred(_) => {
                                self.signature_checks_put_off += 1;
                                self.note_untaken(id, id, e);
                                put_off.insert(*id);
                                continue;
                            }
                            Error::Other(_) => self.last_rejected = Some((*id, e.to_string())),
                        }
                        bad.insert(*id);
                        continue;
                    }
                    self.signatures_verified += 1;
                }
                self.signature_settled.insert(*id);
            }
            if quiet {
                stood_for_by_a_child.insert(previous);
            }
        }
        // What builds on a block that is refused goes with it, whether
        // or not it is one of `ids`: a block that came later and was
        // verified when it came (it is young, or it changes the
        // consensus) would otherwise stay without the block it builds on,
        // and be chosen as a head that cannot be reached. (Ids sort by
        // block number, so one pass finds every descendant. None of them
        // stood for a block that stays: a block stands for what it builds
        // on, and what a refused block builds on was verified itself.)
        if !bad.is_empty() {
            let descendants: Vec<Checksum256> = self
                .states
                .iter()
                .filter_map(|(id, state)| {
                    (bad.contains(id) || bad.contains(&state.info.header.previous)).then(|| {
                        bad.insert(*id);
                        *id
                    })
                })
                .collect();
            for id in descendants.iter().rev() {
                self.erase(id);
            }
        }
        let mut left: Vec<Checksum256> = ids
            .iter()
            .filter(|id| !bad.contains(*id) && self.states.contains_key(*id))
            .copied()
            .collect();
        let again = match left.iter().position(|id| put_off.contains(id)) {
            Some(at) => left.split_off(at),
            None => Vec::new(),
        };
        (left, again)
    }

    // TODO (C++): run this in a separate thread and make it interruptable
    //
    // # Catch-up (Rust only)
    //
    // The headers of the path were validated when the blocks were inserted
    // (hash link and producer's signature), and the last of them says which
    // block was irreversible when it was made (`commitNum`). A block of the
    // path at or below that number cannot be forked away from: nothing will
    // ever ask for the state before it. So for such blocks the node keeps
    // no revision per block and does not publish each as the head: the
    // state moves on in memory, and it is stored under its id and published
    // as the head
    //
    // (That is under CFT. Under BFT, and while the producers change, every
    // block is stored as before.)
    //
    // * at the last such block of the path (after which every block is
    //   executed as it always was: a revision each, the head after each);
    // * at a block that has a scheduled snapshot (when it is committed:
    //   `on_commit`);
    // * at the block before one that fails.
    //
    // What a reader of the database sees meanwhile is the head that was
    // last published: a whole block's state, an older one. A node that is
    // stopped in the middle starts again from that block and is sent the
    // rest again. The blocks' events reach the hub when their state is
    // published, in order, so that state read after an event is at least
    // as new as the event.
    fn execute_fork(
        &mut self,
        from: BlockNum,
        on_accept_block: OnAcceptBlock<'_>,
    ) -> ForkResult<bool> {
        let Some(mut prev) = self.by_blocknum_index.get(&from).copied() else {
            return Ok(true);
        };
        debug_assert!(self.states[&prev].revision.is_some());
        let mut path: Vec<(BlockNum, Checksum256)> = self
            .by_blocknum_index
            .range(from + 1..)
            .map(|(num, id)| (*num, *id))
            .collect();
        // The end of the path: a block this node could not execute is
        // tried again when the path has grown ([`Untaken`]).
        let target = path.last().map_or(prev, |(_, id)| *id);
        // The path ends before a block this node could not run and that
        // it is too soon to try again: `cut` is that block's number. What
        // is before it is executed as always, and the call ends with the
        // head there, as the end of a slice does.
        let mut cut: Option<BlockNum> = None;
        // The same before a block that is not taken yet because its
        // consensus data was not checked (`data_untaken`): whatever the
        // time, until the caller that holds its header has had the check
        // run (`note_data_untaken`, `data_taken`).
        if let Some(at) = path
            .iter()
            .position(|(_, id)| self.untaken_waits(id, &target) || self.data_untaken.contains(id))
        {
            cut = Some(path[at].0);
            path.truncate(at);
        }
        // The last block of the path that is irreversible by the path's own
        // last header. Catch-up is for a run of them, not for the one block
        // a node at the head executes.
        //
        // Only under CFT, where the leader's header is what commits (psinode
        // `bft::on_accept_block`): a BFT header's commitNum is one
        // producer's word that nothing here checks, and a node that left
        // states unstored on it could be left, after a restart and a view
        // change, without the states the real chain builds on. And never
        // past the last block of the path (a single producer names its own
        // block; a number beyond it would leave the new head unpublished).
        let irreversible = match path.last() {
            Some((num, last)) if self.catch_up && self.test_executor.is_none() => {
                let state = &self.states[last];
                if state.producers.algorithm == ConsensusAlgorithm::Cft
                    && state.next_producers.is_none()
                {
                    state.info.header.commitNum.min(*num)
                } else {
                    0
                }
            }
            _ => 0,
        };
        let moving = path.iter().filter(|(num, _)| *num <= irreversible).count();
        let last_moving = if moving >= CATCH_UP_MIN {
            irreversible
        } else {
            0
        };
        // Signatures (catch-up): settled for the whole path before any of
        // it is executed.
        while let Some((num, id, error)) = self.verify_path(&prev, &path) {
            // (nothing of the path was executed: the head is as it was)
            match error {
                Error::StorageFull(_) => {
                    self.by_blocknum_index.split_off(&num);
                    return Err(self.no_room(&id, error));
                }
                Error::Storage(_) => {
                    self.by_blocknum_index.split_off(&num);
                    return Err(self.store_failed_under(
                        &id,
                        "its signature was not checked",
                        error,
                    ));
                }
                // This node could not run the check: the block is left
                // as an execution that failed so leaves it, and the path
                // before it is settled without it.
                Error::Engine(_) | Error::Timeout | Error::Deferred(_) => {
                    self.note_untaken(&id, &target, error);
                    let at = path
                        .iter()
                        .position(|(_, on_path)| *on_path == id)
                        .expect("a block of the path");
                    cut = Some(num);
                    path.truncate(at);
                }
                Error::Other(_) => {
                    self.by_blocknum_index.split_off(&num);
                    self.blacklist_subtree(&id);
                    return Ok(false);
                }
            }
        }
        let mut events: Vec<(Checksum256, Vec<crate::block_context::EmittedEvent>)> = Vec::new();
        let run = self.catch_up && self.test_executor.is_none() && path.len() > 1;
        let mut prev_published = true;
        let started = std::time::Instant::now();
        let blocks = path.len();
        for (i, (num, id)) in path.into_iter().enumerate() {
            if run {
                self.executing = Some(id);
            }
            // A caller that can come back for the rest (`may_slice`) has
            // a run executed a slice at a time: after `slice_time` the
            // block in hand is stored and published and the call returns,
            // with `more_waits` saying that there is more to execute. What
            // that buys is narrow: the node's loop looks at its signals
            // (a node told to stop is not kept for a run of heavy blocks)
            // and readers get a newer head; the rest of the run is due at
            // once and goes before everything else the loop has.
            let slice_ends =
                run && self.may_slice && i + 1 < blocks && started.elapsed() >= self.slice_time;
            // Below the last irreversible block of the path: not stored.
            let store = num >= last_moving || slice_ends;
            // (A block of a catch-up run is published later, with the
            // blocks before it: its events go then, whole, in order.)
            self.stream_executed = store && prev_published;
            match self.execute_block(&prev, &id, on_accept_block, store)? {
                Executed::Accepted => {}
                // The store failed under the block's own execution, and
                // not for lack of room: as for no room, the block is not
                // marked and no other fork is tried; the typed error goes
                // back to the node, which stops (psinode `run.rs`).
                Executed::StoreFailed(error) => {
                    self.by_blocknum_index.split_off(&num);
                    self.head = prev;
                    if !prev_published {
                        let _ = self.publish_unstored(&prev, &mut events);
                    }
                    return Err(self.store_failed_under(&id, "not executed", error));
                }
                // This node could not run the block, for a cause that is
                // neither the block's nor the store's: the block is left
                // as it is (not invalid, not rejected, no other fork
                // tried) and the call ends with the head on the block
                // before, as the end of a slice does. The node goes on;
                // the block is tried again later ([`Untaken`]).
                Executed::Untaken(error) => {
                    if !prev_published {
                        self.publish_unstored(&prev, &mut events)?;
                    }
                    self.by_blocknum_index.split_off(&num);
                    self.note_untaken(&id, &target, error);
                    self.executing = None;
                    self.slice_end = Some(prev);
                    return Ok(true);
                }
                // A block whose own execution the store refused for lack
                // of room is not known to be a bad block: it is not marked
                // invalid and no other fork is tried; the typed error goes
                // back to the node, which stops (psinode `run.rs`,
                // `storage_full.rs`). Only this arm does that: a block that
                // fails for any other reason is invalid as always, whether
                // or not the store is full or was ever found full.
                // (C++: it is marked, and a node with one way forward
                // ends with "no viable head block".)
                Executed::NoRoom(error) => {
                    self.by_blocknum_index.split_off(&num);
                    self.head = prev;
                    if !prev_published {
                        // (may be refused too: the node starts again from
                        // the head it had stored)
                        let _ = self.publish_unstored(&prev, &mut events);
                    }
                    return Err(self.no_room(&id, error));
                }
                Executed::Invalid => {
                    // The head is the block before: published now if it
                    // was not (whether or not its state was stored: a block
                    // with a scheduled snapshot is, without being
                    // published).
                    if !prev_published {
                        self.publish_unstored(&prev, &mut events)?;
                    }
                    self.by_blocknum_index.split_off(&num);
                    self.blacklist_subtree(&id);
                    self.head = prev;
                    return Ok(false);
                }
            }
            if store {
                let revision = self.states[&id].revision.clone().expect("executed");
                set_head_executed(&self.system_context, &self.writer, revision)?;
                self.release_block_hold(&id);
                // The events of the blocks before it that waited, then its own.
                let own = self.executed_ui_events.take();
                for (id, events) in events.drain(..) {
                    self.executed_ui_events = Some((id, events));
                    self.publish_ui_events(&id);
                }
                self.executed_ui_events = own;
                self.publish_ui_events(&id);
            } else if let Some((event_id, block_events)) = self.executed_ui_events.take() {
                events.push((event_id, block_events));
            }
            if slice_ends {
                self.by_blocknum_index.split_off(&(num + 1));
                self.slice_end = Some(id);
                self.more_waits = true;
                self.more_to_execute = true;
                return Ok(true);
            }
            prev = id;
            prev_published = store;
        }
        if let Some(num) = cut {
            // The path was ended before a block that waits to be tried
            // again: the head is the block before it.
            if !prev_published {
                self.publish_unstored(&prev, &mut events)?;
            }
            self.by_blocknum_index.split_off(&num);
            self.executing = None;
            self.slice_end = Some(prev);
        }
        Ok(true)
    }

    /// The end of a call that met a block the store failed under (not for
    /// lack of room): what failed is remembered ([`ForkDb::store_failed`])
    /// and the error that goes back is typed ([`Error::Storage`]).
    fn store_failed_under(&mut self, id: &Checksum256, what: &str, error: Error) -> ForkError {
        let text = block_text(&self.states[id].info.header, id);
        self.store_failed = Some((format!("{text}: {what}"), error.to_string()));
        ForkError::Other(Error::Storage(format!(
            "{text}: {what}, the store failed: {error}"
        )))
    }

    /// The end of a call that met a block the store had no room for: the
    /// block is remembered ([`ForkDb::refused_for_space`]) and the error
    /// that goes back is typed (`Error::is_storage_full`), with the
    /// engine's text after the block's.
    fn no_room(&mut self, id: &Checksum256, error: Error) -> ForkError {
        let text = block_text(&self.states[id].info.header, id);
        self.refused_for_space = Some((*id, error.to_string()));
        ForkError::Other(Error::StorageFull(format!(
            "{text}: not executed, the store is full: {error}"
        )))
    }

    /// The last block that was not executed because the store had no room
    /// for it, with the engine's text. Such a block is not invalid and is
    /// not skipped: the node has no way forward until it has room, and
    /// stops.
    pub fn refused_for_space(&self) -> Option<&(Checksum256, String)> {
        self.refused_for_space.as_ref()
    }

    /// What the store last failed under (not for lack of room), and the
    /// store's text. A received block it failed under is not invalid and
    /// is not skipped: a node with a bad disk stops.
    pub fn store_failed(&self) -> Option<&(String, String)> {
        self.store_failed.as_ref()
    }

    /// The block this node could not execute for a cause of its own, while
    /// the fork database still holds it as a block that is not invalid
    /// and the head is below its height. (A head at its height or above
    /// is on another branch, the block not being executed: the node is
    /// not waiting for it any more, and nothing of it is reported. That
    /// covers a block the irreversible chain leaves out: the last
    /// irreversible block is never above the head.)
    pub fn untaken(&self) -> Option<&Untaken> {
        self.untaken.as_ref().filter(|untaken| {
            self.head_state().block_num() < untaken.block_num
                && self
                    .states
                    .get(&untaken.id)
                    .is_some_and(|state| !state.invalid && state.revision.is_none())
        })
    }

    /// The head has moved: a block this node could not execute that the
    /// head has passed on another branch is forgotten, with one line. If
    /// its branch becomes the best again it is executed as any block is,
    /// and a failure then is a new one.
    fn forget_untaken_the_head_passed(&mut self) {
        let head = self.head_state().block_num();
        if let Some(untaken) = self.untaken.take_if(|untaken| head >= untaken.block_num) {
            log::info!(target: "block",
                "block {} {}: not executed by this node ({} attempts failed; the last error was: {}); the head is block {head} on another branch, and the block is not waited for any more",
                untaken.block_num, id_text(&untaken.id), untaken.attempts, untaken.error);
        }
    }

    /// When `async_switch_fork` is to be called for [`ForkDb::untaken`]
    /// whether or not anything else asks for it.
    pub fn untaken_retry_at(&self) -> Option<std::time::Instant> {
        self.untaken().map(|untaken| untaken.retry_at)
    }

    /// The caller has called `async_switch_fork` because
    /// [`ForkDb::untaken_retry_at`] had passed. If that made no attempt
    /// (the block is not on the best chain now), the next call is a wait
    /// away: the time that has passed is never asked for again.
    pub fn untaken_retry_done(&mut self) {
        let now = crate::clock::now();
        if let Some(untaken) = &mut self.untaken {
            if untaken.retry_at <= now {
                untaken.retry_at = now + untaken.wait;
            }
        }
    }

    /// Whether `id` is the block this node could not execute and it is
    /// too soon to try it again for the path that ends in `target`.
    fn untaken_waits(&self, id: &Checksum256, target: &Checksum256) -> bool {
        let now = crate::clock::now();
        self.untaken.as_ref().is_some_and(|untaken| {
            untaken.id == *id
                && now < untaken.retry_at
                && !(untaken.target != *target && now >= untaken.last_attempt + Untaken::FIRST_WAIT)
        })
    }

    /// The block `id`, which ends a change of the producers, came with
    /// consensus data this node could not check for a failure of its own:
    /// the block is not taken yet. It is the block this node could not
    /// take ([`Untaken`], with its schedule and its place in the node's
    /// status), and it is not executed, whatever asks for a fork switch,
    /// until [`ForkDb::data_taken`].
    pub fn note_data_untaken(&mut self, id: &Checksum256, target: &Checksum256, error: Error) {
        self.data_untaken.insert(*id);
        self.note_untaken(id, target, error);
    }

    /// Whether `id` is such a block.
    pub fn data_untaken(&self, id: &Checksum256) -> bool {
        self.data_untaken.contains(id)
    }

    /// Whether `id` is such a block and it is too soon to check its data
    /// again for the blocks that end in `target`.
    pub fn data_untaken_waits(&self, id: &Checksum256, target: &Checksum256) -> bool {
        self.data_untaken.contains(id) && self.untaken_waits(id, target)
    }

    /// The check of the data of `id` has run and held: the block is taken.
    pub fn data_taken(&mut self, id: &Checksum256) {
        if self.data_untaken.remove(id) {
            self.untaken.take_if(|untaken| untaken.id == *id);
        }
    }

    /// Counts a failed attempt to execute `id`, and logs it at the first
    /// and then at lengthening intervals.
    fn note_untaken(&mut self, id: &Checksum256, target: &Checksum256, error: Error) {
        let now = crate::clock::now();
        let state = &self.states[id];
        let text = block_text(&state.info.header, id);
        let block_num = state.block_num();
        match &mut self.untaken {
            Some(untaken) if untaken.id == *id => {
                untaken.error = error.to_string();
                untaken.attempts += 1;
                untaken.last_attempt = now;
                untaken.target = *target;
                if now >= untaken.retry_at {
                    untaken.logged += 1;
                    untaken.wait = (untaken.wait * 2).min(Untaken::LONGEST_WAIT);
                    untaken.retry_at = now + untaken.wait;
                    log::error!(target: "block",
                        "{text}: not executed, this node could not run it: {error} ({} attempts failed in {} s; the block is not invalid and is tried again)",
                        untaken.attempts, now.saturating_duration_since(untaken.first).as_secs());
                }
            }
            _ => {
                log::error!(target: "block",
                    "{text}: not executed, this node could not run it: {error}. The block is not invalid; it is tried again when a block that builds on it arrives and at lengthening intervals");
                self.untaken = Some(Untaken {
                    id: *id,
                    block_num,
                    error: error.to_string(),
                    since: crate::clock::system_now(),
                    attempts: 1,
                    logged: 1,
                    first: now,
                    last_attempt: now,
                    wait: Untaken::FIRST_WAIT,
                    retry_at: now + Untaken::FIRST_WAIT,
                    target: *target,
                });
            }
        }
    }

    /// Block `head` has just been published as the head: what its
    /// `onBlock`, and that of the blocks before it that were executed
    /// without being published, answered to requests is sent now
    /// (gofractally/psibase#2419; `Sockets::hold_for_block`). An answer
    /// held for a block that is not on this chain is replaced by
    /// [`lost_reply`].
    fn release_block_hold(&self, head: &Checksum256) {
        let Some(sockets) = self.system_context.sockets() else {
            return;
        };
        if sockets.block_hold_len() == 0 {
            return;
        }
        let Some(state) = self.states.get(head) else {
            return;
        };
        let head_num = state.block_num();
        let id_at = |num: BlockNum| -> Option<Checksum256> {
            // Walks back from the published block: the indexes by number
            // are of the best chain, which this block need not be on yet.
            let mut at = self.states.get(head)?;
            while at.block_num() > num {
                at = self.states.get(&at.info.header.previous)?;
            }
            (at.block_num() == num).then(|| *at.block_id())
        };
        sockets.release_block_hold(head_num, &id_at, &lost_reply);
    }

    /// C++ `publishUiEvents`. A block's events are given to the node's hub
    /// once the block is the head, so that state read after seeing them is
    /// at least as new as they are.
    ///
    /// The events of the block `execute_block` ran last. A block that was
    /// executed earlier (a fork that is switched back to) has none: its
    /// subscribers are told to read their state again.
    fn publish_ui_events(&mut self, id: &Checksum256) {
        let events = self.executed_ui_events.take();
        // (dropped at the end of this unless it is this block's and the
        // block is handed over: then what was sent of it is taken back)
        let stream = self.executed_ui_stream.take();
        let Some(hub) = self.system_context.ui_events.borrow().clone() else {
            return;
        };
        let Some(state) = self.states.get(id) else {
            return;
        };
        match events {
            Some((executed, events)) if executed == *id => {
                hub.publish(published_block(&state.info.header, id, events));
                if let Some((_, stream)) = stream.filter(|(of, _)| of == id) {
                    stream.published();
                }
            }
            _ => hub.head_changed(state.block_num(), *id),
        }
    }

    /// C++ `uiEventsHeadIs`: the head is `head`, however it got there. The
    /// hub says nothing if that is the last block published.
    fn ui_events_head_is(&self) {
        if let Some(hub) = self.system_context.ui_events.borrow().clone() {
            hub.head_changed(self.head_state().block_num(), self.head);
        }
    }

    pub fn get_state(&self, id: &Checksum256) -> Option<&BlockHeaderState> {
        self.states.get(id)
    }
    pub fn is_complete_chain(&self, id: &Checksum256) -> bool {
        self.states.contains_key(id)
    }

    /// The producers that are to confirm the block after the head, and the
    /// set that is to replace them if a change is pending.
    pub fn get_producers(&self) -> (Rc<ProducerSet>, Option<Rc<ProducerSet>>) {
        let head = self.head_state();
        if head.ends_joint_consensus() {
            (
                head.next_producers.clone().expect("ends joint consensus"),
                None,
            )
        } else {
            (head.producers.clone(), head.next_producers.clone())
        }
    }

    /// C++ `ForkDb::commit`. For each block passed, the commit callback of
    /// `blocknet::load_producers` runs here (see [`ForkDb::on_commit`]).
    pub fn commit(&mut self, num: BlockNum) -> ForkResult<bool> {
        // Rust only (catch-up). What is asked for is clamped to the head.
        // For a block that comes alone that loses nothing: the head is the
        // block before it. In a run of blocks the head is still the block
        // the run started from, both when their headers are inserted (they
        // wait to be executed: `inserting`) and when each is executed (the
        // accept callback: `executing`), and every request would be lost.
        // So the highest is kept and applied when the head is the end of
        // the run (`try_set_head`), each clamped as it would have been had
        // the blocks come one at a time: to the block before the one that
        // asks. (A single producer's block names itself as committed; it
        // is not until the next block is here.)
        //
        // One request is still lost in a run: a BFT block that a later
        // header proves committed is committed by that header when it is
        // already executed, and otherwise when it is executed (psinode
        // `bft::on_accept_block`), where the clamp leaves the block before
        // it. The commit point is then one block behind until the next
        // block comes.
        if let Some(asking) = self.executing.or(self.inserting) {
            let num = num.min(get_block_num(&asking).saturating_sub(1));
            if num > self.commit_index {
                self.commit_wanted.push((num, asking));
            }
        }
        let head_num = self.head_state().block_num();
        let new_commit_index = num.min(head_num).max(self.commit_index);
        let result = new_commit_index != self.commit_index;
        if result {
            log::debug!(target: "chain", "Committing block {new_commit_index}");
        }
        if result {
            self.settle_block_data_left()?;
        }
        for i in self.commit_index..new_commit_index {
            let id = self.get_block_id(i)?;
            let Some(state) = self.states.get(&id).cloned() else {
                return Err(Error::msg(format!("the state of block {i} is missing")).into());
            };
            // The block's stored consensus data is settled (for the
            // block that was irreversible already it was, when it became
            // so, below: a row that stands is not checked again).
            self.settle_block_data(&state)?;
            // (What committing costs is part of what a block costs: a
            // block with a scheduled snapshot has its state checksum
            // computed here. The node sizes its runs by this.)
            let started = std::time::Instant::now();
            self.on_commit(&state)?;
            self.execute_time += started.elapsed();
        }
        // The node's records for a light client: each block that is
        // irreversible from now on has its own written, and confirms that
        // are past their time go. Not consensus: a record that cannot be
        // written is reported and the node goes on.
        for i in self.commit_index + 1..=new_commit_index {
            let id = self.get_block_id(i)?;
            let Some(state) = self.states.get(&id).cloned() else {
                continue;
            };
            // The row of the block that becomes irreversible now is
            // settled before the block's record is written: a record
            // has a confirm only from a row that passed the check
            // (`record_irreversible`). (The blocks before it were
            // settled above.)
            if i == new_commit_index {
                self.settle_block_data(&state)?;
            }
            let recorded = self.record_irreversible(&state).and_then(|()| {
                if i == new_commit_index {
                    self.prune_confirms(&state).map(|_| ())
                } else {
                    Ok(())
                }
            });
            if let Err(e) = recorded {
                log::error!(target: "chain", "{}: the block's light records were not written: {e}", block_text(&state.info.header, &id));
                self.light_record_errors += 1;
                self.last_light_record_error = Some(e.to_string());
            }
        }
        if result {
            // (Blocks below the irreversible one, and blocks of forks
            // that were left behind. The mark of the irreversible block
            // itself stays: its row is looked at once more at the next
            // commit, and stands.)
            self.verified_block_data
                .retain(|id| get_block_num(id) >= new_commit_index);
        }
        // ensure that only descendants of the committed block
        // are considered when searching for the best block.
        // The subtree should not be changed if it is already ahead
        // of the committed block.
        if self
            .by_order_index
            .keys()
            .next()
            .is_some_and(|order| order.1 < new_commit_index)
        {
            // no error is possible, because the committed block is in the
            // current chain.
            let id = self.get_block_id(new_commit_index)?;
            self.set_subtree(&id, "commitIndex")?;
        }
        self.commit_index = new_commit_index;
        if result {
            self.ui_events_committed();
        }
        Ok(result)
    }

    /// Rust only (the C++ node has no outlet for marked events,
    /// gofractally/psibase#2857): the hub is told where the commit point
    /// is, with that block's id. The marked UI events of the blocks up to
    /// it leave the node from then on (`ui_events.rs`, "The outbox"). With
    /// the hand-off off this is one load.
    fn ui_events_committed(&self) {
        let hub = self.system_context.ui_events.borrow();
        let Some(hub) = hub.as_ref() else {
            return;
        };
        if !hub.marked_outlet_on() {
            return;
        }
        // (An id that is not known is not said: the outbox would take it
        // for another block's.)
        match self.get_block_id(self.commit_index) {
            Ok(id) if id != Checksum256::default() => hub.committed(self.commit_index, id),
            _ => {}
        }
    }

    /// What names the state delta of the block `id`, for the checksum of
    /// its state ([`delta_reference`]: the block's entry, or the delta
    /// thread, waited for and written to the entry). `None` in a context
    /// without state deltas; with them, an error if the node has no
    /// reference of that delta.
    pub fn head_delta_of(&self, id: &Checksum256) -> Result<Option<psibase::StateDeltaRef>> {
        let Some(deltas) = self.system_context.state_deltas.borrow().clone() else {
            return Ok(None);
        };
        if get_block_num(id) < 2 {
            return Ok(None);
        }
        match delta_reference(&self.system_context, &self.writer, &deltas, id)? {
            Some(reference) => Ok(Some(reference)),
            None => Err(Error::msg(format!(
                "this node has no reference of the state delta of block {}",
                psio::hex::to_hex(id)
            ))),
        }
    }

    /// The `onCommit` callback `blocknet::load_producers` installs
    /// (`blocknet.hpp:603-617`): a block with a scheduled snapshot gets its
    /// state checksum computed and recorded. A producer also signs it; the
    /// signature is left in `state_signatures_made` for the node to
    /// multicast (T23).
    fn on_commit(&mut self, state: &BlockHeaderState) -> ForkResult<()> {
        // C8: the set a block reveals is attested when the block is
        // irreversible.
        if let Some(set) = state.info.header.deltaSet {
            self.delta_sets_attested.push((state.block_num(), set));
        }
        if self.should_make_snapshot(state)? {
            log::info!(target: "chain", "{}: Calculating state checksum", block_text(&state.info.header, state.block_id()));
            let revision = state
                .revision
                .clone()
                .ok_or_else(|| Error::msg("no state"))?;
            // A block of a catch-up: its state is kept after all (the
            // checksum's signatures and a snapshot are read from it by id).
            if self.unstored.remove(state.block_id()) {
                self.system_context.shared_database.write_revision(
                    &self.writer,
                    state.block_id(),
                    &revision,
                )?;
            }
            // What producers sign names the block's state delta too: a
            // node loaded from a snapshot of this state holds the next
            // header to it (doc/consensus/state-deltas.md, section 6a).
            let checksum = build_state_checksum(&self.system_context, &revision)?
                .with_head_delta(self.head_delta_of(state.block_id())?);
            self.checksums_computed += 1;
            if let Some(sig) = self.on_state_checksum(state.block_id(), &checksum)? {
                self.state_signatures_made
                    .push((*state.block_id(), checksum, sig));
            }
        }
        Ok(())
    }

    /// The check a row of consensus data stored under a block's id is
    /// held to (`psinode::snapshot::verify_block_data_of`): exactly a
    /// `BlockConfirm`; of a block from the row's block's `commitNum` to
    /// the row's block; signed by the producers, and the next producers,
    /// of the row's block's own state, over the id of the block of that
    /// number in the row's block's own ancestry. Under CFT no data passes.
    pub fn set_block_data_verify(&mut self, verify: BlockDataVerifyFn) {
        self.block_data_verify = Some(verify);
    }

    /// Holds `data`, as the row of the block of `state`, to the check.
    /// `None`: no check is installed (a fork database without a node),
    /// and rows are left as they are. A row FAILS only where the check
    /// answers no ([`Error::Other`]); where this node could not run the
    /// check the answer is [`RowCheck::NotRun`], and a failure of the
    /// store is an error, with the node told to stop
    /// ([`ForkDb::block_data_not_checked`]).
    fn check_block_data(
        &mut self,
        state: &BlockHeaderState,
        data: &[u8],
    ) -> Result<Option<RowCheck>> {
        let Some(verify) = self.block_data_verify else {
            return Ok(None);
        };
        self.block_data_checks.set(self.block_data_checks.get() + 1);
        match block_data_fault::take().and_then(|()| verify(self, state, data)) {
            Ok(_) => Ok(Some(RowCheck::Holds)),
            Err(Error::Other(_)) => Ok(Some(RowCheck::Fails)),
            Err(e) => {
                self.block_data_not_checked(state, "its stored consensus data was not checked", e)?;
                Ok(Some(RowCheck::NotRun))
            }
        }
    }

    /// A check of the consensus data of the block of `state` ended with
    /// `error`, which is a failure of this node's own and no answer about
    /// the data: the engine, a timeout or work put off is logged and
    /// counted, and the caller leaves the data as not checked; a failure
    /// of the store is returned, with the node told to stop as it stops
    /// for any failure of its store.
    pub fn block_data_not_checked(
        &mut self,
        state: &BlockHeaderState,
        what: &str,
        error: Error,
    ) -> Result<()> {
        let text = block_text(&state.info.header, state.block_id());
        match error {
            Error::Storage(_) => {
                self.store_failed = Some((format!("{text}: {what}"), error.to_string()));
                Err(error)
            }
            Error::StorageFull(_) => {
                self.refused_for_space = Some((*state.block_id(), error.to_string()));
                Err(error)
            }
            error => {
                log::warn!(target: "chain", "{text}: {what}, this node could not run the check: {error}");
                self.block_data_checks_put_off += 1;
                Ok(())
            }
        }
    }

    fn remove_block_data(&mut self, id: &Checksum256) -> Result<()> {
        self.system_context.shared_database.kv_remove_subjective(
            &self.writer,
            nt::BlockDataRow::DB,
            &psio::to_key(&nt::block_data_key(id)),
        )?;
        Ok(())
    }

    /// Stores, under the id of a block, consensus data this node has
    /// verified for it: its own count of the block's commits, or data a
    /// block carried that passed the check as it came. It replaces any
    /// row. Two verified confirms of one block are rarely the same bytes
    /// (each holds the commits its maker counted), so a row that differs
    /// is nothing to report; one that does not pass the check is.
    pub fn set_verified_block_data(&mut self, id: &Checksum256, data: Vec<u8>) -> Result<()> {
        if !self.verified_block_data.contains(id) {
            if let (Some(old), Some(state)) =
                (self.get_block_data(id)?, self.states.get(id).cloned())
            {
                if old != data
                    && matches!(self.check_block_data(&state, &old)?, Some(RowCheck::Fails))
                {
                    log::warn!(target: "chain", "the stored consensus data of block {} was not what this node verified; replaced", state.block_num());
                    self.block_data_replaced += 1;
                }
            }
        }
        self.set_block_data(id, data)?;
        // (The irreversible block's own row is looked at once more, at
        // the next commit: its mark is kept until then.)
        if get_block_num(id) >= self.commit_index {
            self.verified_block_data.insert(*id);
        }
        Ok(())
    }

    /// A block becomes irreversible ([`ForkDb::commit`]). If the node
    /// wrote the row under its id from data it verified in this run, the
    /// row stands and is not checked. Any other row (one from before a
    /// restart, one that anything else put there) is held to the check:
    /// if it passes it is from then on a row the node verified; if the
    /// check answers no it is removed; if the node could not run the
    /// check it is left as it is, not as a row the node verified, and is
    /// checked again at the next commit. Then, for a block that ends a
    /// change of the producers and has no row, the data the block came
    /// with is stored if it passes.
    ///
    /// Called for a block more than once (when it becomes irreversible,
    /// before its light record is written; and at the commit after): a
    /// row that stands is not checked again.
    fn settle_block_data(&mut self, state: &BlockHeaderState) -> Result<()> {
        let id = *state.block_id();
        if !self.verified_block_data.contains(&id) {
            if let Some(row) = self.get_block_data(&id)? {
                match self.check_block_data(state, &row)? {
                    Some(RowCheck::Holds) | None => {
                        self.verified_block_data.insert(id);
                    }
                    Some(RowCheck::Fails) => {
                        log::warn!(target: "chain", "the stored consensus data of block {} does not verify; removed", state.block_num());
                        self.block_data_removed += 1;
                        self.remove_block_data(&id)?;
                    }
                    Some(RowCheck::NotRun) => {
                        if !self
                            .block_data_unsettled
                            .iter()
                            .any(|waiting| *waiting.block_id() == id)
                        {
                            self.block_data_unsettled.push(state.clone());
                        }
                    }
                }
            }
        }
        // A block that needs proof of irreversibility is not necessarily
        // committed itself.
        if state.needs_irreversible_signature() && self.get_block_data(&id)?.is_none() {
            if let Some(aux) = self
                .blocks
                .get(&id)
                .and_then(|block| block.block.auxConsensusData.clone())
            {
                if matches!(
                    self.check_block_data(state, &aux)?,
                    Some(RowCheck::Holds) | None
                ) {
                    self.set_block_data(&id, aux)?;
                    self.verified_block_data.insert(id);
                }
            }
        }
        Ok(())
    }

    /// The rows the node could not check when their blocks became
    /// irreversible are checked now ([`ForkDb::settle_block_data`]); one
    /// that passes gives its block's light record its confirm.
    fn settle_block_data_left(&mut self) -> Result<()> {
        for state in std::mem::take(&mut self.block_data_unsettled) {
            let id = *state.block_id();
            self.settle_block_data(&state)?;
            if self.verified_block_data.contains(&id) {
                if let Some(row) = self.get_block_data(&id)? {
                    self.record_late_confirm(&id, &row)?;
                }
            }
        }
        Ok(())
    }

    /// At start, once the check is installed: the blocks after the
    /// irreversible one were read with the row under their id as their
    /// data, and are sent from that copy. A row that does not pass the
    /// check is removed and the block is held without it.
    pub fn check_block_data_at_start(&mut self) -> Result<()> {
        let above: Vec<BlockHeaderState> = self
            .states
            .values()
            .filter(|state| state.block_num() > self.commit_index)
            .cloned()
            .collect();
        for state in above {
            let id = *state.block_id();
            let Some(row) = self.get_block_data(&id)? else {
                continue;
            };
            // (a row the node could not check now stays, and is checked
            // when its block becomes irreversible)
            if matches!(self.check_block_data(&state, &row)?, Some(RowCheck::Fails)) {
                log::warn!(target: "chain", "the stored consensus data of block {} does not verify; removed", state.block_num());
                self.block_data_removed += 1;
                self.remove_block_data(&id)?;
                if let Some(stored) = self.blocks.get(&id) {
                    if stored.block.auxConsensusData.as_ref() == Some(&row) {
                        let mut block = (*stored.block).clone();
                        block.auxConsensusData = None;
                        self.blocks.insert(id, StoredBlock::from_block(block));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn set_block_data(&mut self, id: &Checksum256, data: Vec<u8>) -> Result<()> {
        let row = nt::BlockDataRow {
            blockId: *id,
            auxConsensusData: Some(data),
        };
        self.system_context.shared_database.kv_put_subjective(
            &self.writer,
            nt::BlockDataRow::DB,
            &psio::to_key(&nt::block_data_key(id)),
            &psio::to_pssz(&row),
        )?;
        if let Some(confirm) = &row.auxConsensusData {
            self.record_late_confirm(id, confirm)?;
        }
        Ok(())
    }

    pub fn get_block_data(&self, id: &Checksum256) -> Result<Option<Vec<u8>>> {
        if let Some(data) = self.system_context.shared_database.kv_get_subjective(
            &self.writer,
            nt::BlockDataRow::DB,
            &psio::to_key(&nt::block_data_key(id)),
        )? {
            let row: nt::BlockDataRow =
                psio::from_pssz(&data).map_err(|e| Error::msg(format!("BlockDataRow: {e}")))?;
            return Ok(row.auxConsensusData);
        }
        Ok(None)
    }

    /// removes blocks and states before irreversible. Returns the ids of
    /// the blocks removed (C++: `f(id)` for each).
    pub fn gc(&mut self) -> Result<Vec<Checksum256>> {
        let mut removed = Vec::new();
        let ids: Vec<Checksum256> = self.blocks.keys().copied().collect();
        for id in ids {
            let block_num = get_block_num(&id);
            let msg = if block_num < self.commit_index {
                Some("block before irreversible")
            } else if (block_num == self.commit_index
                && !self.in_best_chain(&Xid { id, num: block_num }))
                || (block_num > self.commit_index
                    && !self
                        .states
                        .contains_key(&self.blocks[&id].block.block.header.previous))
            {
                Some("forked block")
            } else {
                None
            };
            if let Some(msg) = msg {
                log::debug!(target: "block", "block {} {}: GC {msg}", block_num, id_text(&id));
                // A block that never became irreversible takes the row
                // under its id with it: the row of a block is of a block
                // the node holds or of a block of its chain, never of a
                // fork that died (gofractally/psibase#2469).
                if msg == "forked block"
                    || self
                        .get_block_id(block_num)
                        .is_ok_and(|on_chain| on_chain != id)
                {
                    self.remove_block_data(&id)?;
                    self.verified_block_data.remove(&id);
                }
                removed.push(id);
                self.unstored.remove(&id);
                self.signature_settled.remove(&id);
                self.data_untaken.remove(&id);
                if let Some(state) = self.states.remove(&id) {
                    // TODO (C++): is removal from byOrderIndex still needed
                    // here now that commit updates byOrderIndex?
                    self.by_order_index.remove(&state.order());
                }
                self.blocks.remove(&id);
            }
        }
        debug_assert!(!self.by_order_index.is_empty());
        let kept = self.by_blocknum_index.split_off(&self.commit_index);
        self.by_blocknum_index = kept;
        if let Some(irreversible) = self.by_blocknum_index.get(&self.commit_index) {
            // What is left in `states` is the committed block and what
            // builds on it: none of it is a fork that died, whether or not
            // the state before it was stored (catch-up).
            self.system_context
                .shared_database
                .remove_revisions_keeping(&self.writer, irreversible, &|id| {
                    self.states.contains_key(id)
                })?;
        }
        Ok(removed)
    }

    pub fn commit_index(&self) -> BlockNum {
        self.commit_index
    }

    pub fn get_ancestor(&self, mut id: Checksum256, mut n: u32) -> Result<Checksum256> {
        while n > 0 {
            id = self.get_prev_id(&id)?;
            n -= 1;
        }
        Ok(id)
    }

    /// The last block of the best chain that `t` builds on (or is).
    pub fn get_common_ancestor(&self, t: &Xid) -> Result<Xid> {
        let mut id = t.id;
        let mut num = t.num;
        if !self.by_blocknum_index.contains_key(&t.num) {
            let (&last, _) = self
                .by_blocknum_index
                .iter()
                .next_back()
                .ok_or_else(|| Error::msg("no common ancestor"))?;
            if last < t.num {
                id = self.get_ancestor(id, t.num - last)?;
                num = last;
            } else {
                let existing = self.get_block_id(t.num)?;
                return if existing == t.id {
                    Ok(*t)
                } else if existing != Checksum256::default() {
                    Err(Error::msg(format!(
                        "Cannot find common ancestor for block {} because it has been irreversibly forked",
                        id_text(&t.id)
                    )))
                } else {
                    Err(Error::msg(format!(
                        "Cannot find common ancestor for block {} because it is not known",
                        id_text(&t.id)
                    )))
                };
            }
        }
        loop {
            let Some((&at, &current)) = self.by_blocknum_index.range(..=num).next_back() else {
                return Err(Error::msg("no common ancestor"));
            };
            if current == id {
                return Ok(Xid {
                    id: current,
                    num: at,
                });
            }
            if self.by_blocknum_index.keys().next() == Some(&at) {
                return Err(Error::msg("no common ancestor"));
            }
            num = at - 1;
            id = self.get_prev_id(&id)?;
        }
    }

    pub fn is_ancestor(&self, ancestor: &Xid, descendant: &Xid) -> Result<bool> {
        let mut tmp = descendant.id;
        let mut idx = descendant.num as i64;
        while idx >= ancestor.num as i64 {
            if tmp == ancestor.id {
                return Ok(true);
            }
            match self.get(&tmp)? {
                Some(block) => tmp = block.block.block.header.previous,
                None => return Ok(false),
            }
            idx -= 1;
        }
        Ok(false)
    }

    pub fn in_best_chain(&self, t: &Xid) -> bool {
        self.by_blocknum_index.get(&t.num) == Some(&t.id)
    }
    pub fn in_best_chain_id(&self, id: &Checksum256) -> bool {
        self.in_best_chain(&Xid::of(*id))
    }

    pub fn should_make_snapshot(&self, state: &BlockHeaderState) -> Result<bool> {
        let Some(revision) = state.revision.clone() else {
            return Ok(false);
        };
        let db = Database::new(self.system_context.shared_database.clone(), revision);
        let _session = db.start_read()?;
        Ok(db
            .kv_get::<nt::ScheduledSnapshotRow, _>(
                nt::ScheduledSnapshotRow::DB,
                &nt::scheduled_snapshot_key(state.info.header.blockNum),
            )?
            .is_some())
    }

    /// The status row of a state of this node's own store (`revision`:
    /// what the store has for a block), with the state held to the head
    /// the row names.
    ///
    /// A block the store has no state for is a plain refusal: nothing of
    /// this node's is damaged, and whoever named the block may have named
    /// one this node never had. A state that IS there was written by this
    /// node, so damage that shows in it is the store's failure
    /// ([`Error::Storage`]): no status row, a status row that does not
    /// decode or has no head ([`own_state`]), and a state that is not the
    /// state of its head ([`check_own_deployment_head`]).
    fn get_status(&self, revision: Option<ConstRevisionPtr>) -> Result<StatusRow> {
        let Some(revision) = revision else {
            return Err(Error::msg("Missing revision for state signature"));
        };
        self.status_held(revision, check_own_deployment_head)
            .map_err(own_state)
    }

    /// The status row of the state of a snapshot's loader (this node's own
    /// rows with the snapshot's put on top of them), with the state held
    /// to the head the row names. A state that fails that is refused, in
    /// plain words ([`check_deployment_head`]).
    fn taken_status(&self, revision: ConstRevisionPtr) -> Result<StatusRow> {
        self.status_held(revision, check_deployment_head)
    }

    fn status_held(
        &self,
        revision: ConstRevisionPtr,
        head_check: fn(&Database, &BlockInfo) -> Result<()>,
    ) -> Result<StatusRow> {
        // look up active producers
        let db = Database::new(self.system_context.shared_database.clone(), revision);
        let _session = db.start_read()?;
        let Some(status) = read_status(&db)? else {
            return Err(Error::msg("Missing status row"));
        };
        let head = status
            .head
            .as_ref()
            .ok_or_else(|| Error::msg("StatusRow missing head"))?;
        head_check(&db, head)?;
        Ok(status)
    }

    /// [`ForkDb::get_status`] of the stored state of block `id`, where a
    /// commit or a peer's message has this node look at it. The store's
    /// failure is remembered as what the store failed under
    /// ([`ForkDb::store_failed`]: the node stops) before it goes back.
    fn status_of_stored(
        &mut self,
        id: &Checksum256,
        revision: Option<ConstRevisionPtr>,
        what: &str,
    ) -> Result<StatusRow> {
        let result = self.get_status(revision);
        if let Err(e @ Error::Storage(_)) = &result {
            self.store_failed = Some((
                format!("block {} {}: {what}", get_block_num(id), id_text(id)),
                e.to_string(),
            ));
        }
        result
    }

    fn read_snapshot_row(&self, id: &Checksum256) -> Result<nt::SnapshotRow> {
        match self.system_context.shared_database.kv_get_subjective(
            &self.writer,
            nt::SnapshotRow::DB,
            &psio::to_key(&nt::snapshot_key(id)),
        )? {
            Some(bytes) => psio::from_pssz::<nt::SnapshotRow>(&bytes)
                .map_err(|_| Error::msg("Invalid snapshot row")),
            None => Ok(nt::SnapshotRow {
                id: *id,
                state: None,
                other: Vec::new(),
            }),
        }
    }

    fn write_snapshot_row(&self, row: &nt::SnapshotRow) -> Result<()> {
        self.system_context.shared_database.kv_put_subjective(
            &self.writer,
            nt::SnapshotRow::DB,
            &psio::to_key(&nt::snapshot_key(&row.id)),
            &psio::to_pssz(row),
        )?;
        Ok(())
    }

    /// The row a node keeps about the state checksum of a block.
    pub fn get_snapshot_info(&self, id: &Checksum256) -> Result<nt::SnapshotRow> {
        self.read_snapshot_row(id)
    }

    /// C++ `on_state_checksum`: this node computed the checksum of a
    /// block's state. Signatures that were received for another checksum
    /// stay in `other`, and a weak threshold of them is a consensus failure.
    ///
    /// If `me` is a producer of the block, this node signs the checksum
    /// (T23) and the new signature is returned, for the node to broadcast.
    pub fn on_state_checksum(
        &mut self,
        id: &Checksum256,
        checksum: &StateChecksum,
    ) -> ForkResult<Option<nt::StateSignature>> {
        let revision = self
            .system_context
            .shared_database
            .get_revision(&self.writer, id)?;
        let status = self.status_of_stored(id, revision, "its state was not signed")?;
        let producers = ProducerSet::new(&status.consensus.current.data);
        let mut row = self.read_snapshot_row(id)?;
        let text = status
            .head
            .as_ref()
            .map(|head| block_text(&head.header, id))
            .unwrap_or_default();
        // Check whether there are existing signatures for the same state
        match &row.state {
            Some(state) => {
                if state.state != *checksum {
                    log::error!(target: "chain", "{text}: The recorded state checksum ({:?}) does not match the newly computed checksum ({:?})", state.state, checksum);
                    row.state = Some(nt::SnapshotStateItem {
                        state: checksum.clone(),
                        signatures: Vec::new(),
                    });
                }
            }
            None => {
                if let Some(pos) = row.other.iter().position(|item| item.state == *checksum) {
                    row.state = Some(row.other.remove(pos));
                } else {
                    row.state = Some(nt::SnapshotStateItem {
                        state: checksum.clone(),
                        signatures: Vec::new(),
                    });
                }
            }
        }
        // Add my signature
        let mut inserted = None;
        if let Some(claim) = producers.get_claim(self.me) {
            let state = row.state.as_mut().expect("set above");
            if !state.signatures.iter().any(|s| s.account == self.me) {
                let sig = self.prover.prove(
                    psibase::snapshot::StateSignatureInfo::new(checksum).as_ref(),
                    &claim,
                )?;
                let signature = nt::StateSignature {
                    account: self.me,
                    claim,
                    rawData: sig,
                };
                state.signatures.push(signature.clone());
                inserted = Some(signature);
            }
        }
        self.write_snapshot_row(&row)?;
        self.verify_state_checksum(&text, &row, &producers, ChecksumLog::Always)?;
        Ok(inserted)
    }

    // This can lag significantly behind irreversibility, so we can't rely
    // on the BlockHeaderState being available
    /// Returns true if the signature is new
    pub fn on_state_signature(
        &mut self,
        id: &Checksum256,
        checksum: &StateChecksum,
        sig: &nt::StateSignature,
    ) -> ForkResult<bool> {
        let revision = self
            .system_context
            .shared_database
            .get_revision(&self.writer, id)?;
        // Rust only (catch-up): a block that this node is past and whose
        // state it did not keep (it was executed without being stored, or
        // the node started again after it: `execute_fork`). Whoever
        // relays a signature of it did nothing wrong, and there is
        // nothing to verify it against: it is not taken.
        if revision.is_none()
            && self.test_executor.is_none()
            && get_block_num(id) <= self.commit_index
        {
            log::debug!(target: "chain", "block {} {}: state signature not taken, the state of the block was not kept", get_block_num(id), id_text(id));
            self.state_signatures_not_taken += 1;
            return Ok(false);
        }
        let status = self.status_of_stored(
            id,
            revision.clone(),
            "the signature of its state was not checked",
        )?;
        let revision = revision.expect("checked by get_status");
        let producers = ProducerSet::new(&status.consensus.current.data);
        if producers
            .get_index_with_claim(sig.account, &sig.claim)
            .is_none()
        {
            return Err(Error::msg(format!(
                "{} is not a producer for block {}",
                sig.account,
                id_text(id)
            ))
            .into());
        }
        // A STATE SIGNATURE IS CHECKED ON THE AUTH SERVICES THE BLOCK'S
        // STATE KEEPS, AND NEVER ON THE WHOLE STATE
        // (doc/consensus/claims-build.md, 5.3): those of the producers in
        // office, whom the signer was held to above. Where a change is
        // pending they are the outgoing producers'; where none is, those
        // of the newest consensus of the block. The whole state holds
        // every code the chain stores and the chain's own limits, which
        // are not what a producer's check runs under. The list handed
        // with them is that of the record in office in the block's
        // status row.
        let auth_revision = {
            let db = Database::new(self.system_context.shared_database.clone(), revision);
            let _session = db.start_read()?;
            if status.consensus.next.is_some() {
                db.get_prev_auth_services()?
            } else {
                db.get_base_auth_services()?
            }
        };
        let Some(auth_revision) = auth_revision else {
            // (the node's own: closed, and not open)
            return Err(Error::msg("Missing auth services for state signature").into());
        };
        self.verify_revision(
            ListedState::new(auth_revision, &status.consensus.current.services),
            psibase::snapshot::StateSignatureInfo::new(checksum).as_ref(),
            &sig.claim,
            &sig.rawData,
        )?;
        self.state_signatures += 1;

        // Check whether we already have a signature from this producers
        // and insert it if we don't.
        let mut inserted = false;
        let mut log = ChecksumLog::Never;
        let mut row = self.read_snapshot_row(id)?;
        match &mut row.state {
            Some(state) if state.state == *checksum => {
                if !state.signatures.iter().any(|s| s.account == sig.account) {
                    state.signatures.push(sig.clone());
                    inserted = true;
                }
                log = ChecksumLog::Exact;
            }
            _ => match row.other.iter_mut().find(|item| item.state == *checksum) {
                None => {
                    row.other.push(nt::SnapshotStateItem {
                        state: checksum.clone(),
                        signatures: vec![sig.clone()],
                    });
                    inserted = true;
                }
                Some(item) => {
                    if !item.signatures.iter().any(|s| s.account == sig.account) {
                        item.signatures.push(sig.clone());
                        inserted = true;
                    }
                }
            },
        }
        if inserted {
            self.write_snapshot_row(&row)?;
            let text = status
                .head
                .as_ref()
                .map(|head| block_text(&head.header, id))
                .unwrap_or_default();
            self.verify_state_checksum(&text, &row, &producers, log)?;
        }
        Ok(inserted)
    }

    fn verify_state_checksum(
        &mut self,
        text: &str,
        row: &nt::SnapshotRow,
        prods: &ProducerSet,
        should_log: ChecksumLog,
    ) -> ForkResult<()> {
        let threshold = prods.weak_threshold();
        let mut total = 0usize;
        let mut max = 0usize;
        for item in &row.other {
            total += item.signatures.len();
            max = max.max(item.signatures.len());
        }
        match &row.state {
            Some(state) => {
                if total >= threshold {
                    log::error!(target: "chain", "{text}: Consensus failure: state does not match producers");
                    return Err(ForkError::ConsensusFailure);
                }
                if (should_log == ChecksumLog::Exact && state.signatures.len() == threshold)
                    || (should_log == ChecksumLog::Always && state.signatures.len() >= threshold)
                {
                    self.checksums_verified += 1;
                    log::info!(target: "chain", "{text}: Verified state checksum");
                } else if should_log == ChecksumLog::Always {
                    log::info!(target: "chain", "{text}: Finished state checksum");
                }
            }
            None => {
                if total - max >= threshold {
                    log::error!(target: "chain", "{text}: Consensus failure: producer state has diverged");
                    return Err(ForkError::ConsensusFailure);
                }
            }
        }
        Ok(())
    }

    /// Verifies a signature on a message associated with a block.
    pub fn verify_block(
        &self,
        block_id: &Checksum256,
        data: &[u8],
        producer: AccountNumber,
        claim: &Claim,
        signature: &[u8],
    ) -> Result<()> {
        let Some(state) = self.states.get(block_id) else {
            return Err(Error::msg("Unknown block"));
        };
        // TODO (C++): if the producer has the same key but the authServices
        // changed, should we check the signature twice?
        self.verify_revision(
            state.get_auth_revision(producer, claim)?,
            data,
            claim,
            signature,
        )
    }

    /// Verifies a signature of a message that names no block: at the
    /// head, in the auth state of the producer set in which `producer`
    /// has `claim` (the current set, or the next while a change is
    /// pending), as [`Self::verify_block`] does at a block. A producer or
    /// a claim that is in neither set is an error.
    pub fn verify_at_head(
        &self,
        data: &[u8],
        producer: AccountNumber,
        claim: &Claim,
        signature: &[u8],
    ) -> Result<()> {
        self.verify_revision(
            self.head_state().get_auth_revision(producer, claim)?,
            data,
            claim,
            signature,
        )
    }

    /// The one place a producer's signature is checked at: on the state
    /// and the list it stands for, handed as one value
    /// (doc/consensus/claims-build.md, 5.3).
    pub fn verify_revision(
        &self,
        on: ListedState,
        data: &[u8],
        claim: &Claim,
        signature: &[u8],
    ) -> Result<()> {
        let prover = VerifyProver::new(&self.system_context, &on, signature.to_vec())?;
        prover.prove(data, claim)?;
        Ok(())
    }

    // ---- T23: block production (ForkDb.hpp:1733-1747, :1968-2110, :2300-2307) ----

    /// The node's keys (C++: the `prover` argument of the constructor).
    pub fn set_prover(&mut self, prover: Rc<dyn Prover>) {
        self.prover = CheckedProver { next: Some(prover) };
    }

    /// C++ `setProofWatchdogLimit`. Admission policy only; never changes
    /// consensus proof verification.
    pub fn set_proof_watchdog_limit(&mut self, limit: std::time::Duration) -> Result<()> {
        check(!limit.is_zero(), "proof watchdog limit must be positive")?;
        self.proof_watchdog_limit = Some(limit);
        Ok(())
    }

    /// C++ `ForkDb::sign`: the proof of `claim` over `data` by this node's
    /// keys; an error if it holds no key for the claim.
    pub fn sign(&self, data: &[u8], claim: &Claim) -> Result<Vec<u8>> {
        self.prover.prove(data, claim)
    }

    /// A commit for the blocks this node makes (its own, or one that
    /// came from a peer: message 48 is not signed and any peer sends it).
    ///
    /// It is held only if it verifies now as C1 asks of a block that
    /// follows the head: the producer has a key there and the signature
    /// over the 60 bytes verifies with it. So what is held of a
    /// (producer, checkpoint) is that producer's own word, and a commit
    /// anybody made up cannot take the place of the real one. (A block
    /// checks C1 again when it takes the commit.) What does not verify
    /// now is not held, also when it would verify later (the producer's
    /// new key is not at this node's head yet): the producer offers its
    /// commit again until it is in an irreversible block
    /// (`psinode::delta_attest`), so nothing has to be kept on trust.
    ///
    /// A producer signs a commit again when its key changes before the
    /// commit is in the chain. So one held for the producer and the
    /// checkpoint gives way to another only when the held one was
    /// verified under a claim that is not the producer's at the head any
    /// more (it can enter no block now) and the new one verifies. A held
    /// commit that is still good is never replaced, whatever comes.
    ///
    /// `Ok(true)`: held. `Ok(false)`: one of this producer for this
    /// checkpoint is held already and is still good, or this is the one
    /// held (this one is not looked at). `Err`: refused, and why.
    pub fn hold_delta_commit(&mut self, commit: psibase::DeltaCommit) -> Result<bool> {
        let mut replaces = false;
        if let Some(held) = self
            .delta_commits_held
            .iter()
            .find(|c| c.producer == commit.producer && c.through == commit.through)
        {
            if *held == commit {
                return Ok(false);
            }
            let under = self
                .delta_commits_held_under
                .iter()
                .find(|(producer, through, _)| {
                    *producer == commit.producer && *through == commit.through
                })
                .map(|(_, _, claim)| claim);
            let now = delta_commit_claim(self.head_state(), commit.producer);
            if under.is_none() || now.is_none() || under == now.as_ref() {
                return Ok(false);
            }
            replaces = true;
        }
        // The checks that cost nothing first. What a reveal has closed is
        // of no use to any block; a checkpoint is a block that is
        // irreversible (C2), so one above this node's head is not one yet
        // (its producer offers the commit again).
        if self.delta_revealed_at_head()? >= commit.through {
            return Err(Error::msg(format!(
                "delta commit of {}: a set at or after block {} is revealed",
                commit.producer, commit.through
            )));
        }
        if commit.through > self.head_state().block_num() {
            return Err(Error::msg(format!(
                "delta commit of {}: block {} is above this node's head",
                commit.producer, commit.through
            )));
        }
        if delta_commit_claim(self.head_state(), commit.producer).is_none() {
            return Err(Error::msg(format!(
                "delta commit of {}: not a producer at this node's head",
                commit.producer
            )));
        }
        let unverified = self
            .delta_commits_unverified
            .iter()
            .find(|(name, _)| *name == commit.producer)
            .map_or(0, |(_, n)| *n);
        if unverified >= crate::delta_attest::MAX_UNVERIFIED_A_BLOCK {
            return Err(Error::msg(format!(
                "delta commit of {}: {unverified} in its name did not verify since the last block; no more are looked at until the next",
                commit.producer
            )));
        }
        // (for tests: a leader that includes what it was not to holds
        // what it is given)
        if crate::delta_attest::test_misbehaviour() != "bad-signature-in-block" {
            if let Err(e) =
                validate_delta_commit_signature(&self.system_context, self.head_state(), &commit)
            {
                match self
                    .delta_commits_unverified
                    .iter_mut()
                    .find(|(name, _)| *name == commit.producer)
                {
                    Some((_, n)) => *n += 1,
                    None => {
                        // (said once a producer a block)
                        log::warn!(target: "consensus", "A delta commit of {} for block {} is dropped: {e}", commit.producer, commit.through);
                        self.delta_commits_unverified.push((commit.producer, 1));
                    }
                }
                return Err(e);
            }
        }
        // What a node holds of a producer is bounded as the rows are: the
        // commits to its newest checkpoints. (While nothing is revealed
        // every checkpoint adds one of each producer.)
        let producer = commit.producer;
        if replaces {
            log::info!(target: "consensus",
                "The delta commit of {producer} for block {} held under the key it had is replaced by one under the key it has",
                commit.through);
            self.delta_commits_held
                .retain(|c| !(c.producer == producer && c.through == commit.through));
        }
        self.delta_commits_held_under
            .retain(|(name, through, _)| !(*name == producer && *through == commit.through));
        if let Some(claim) = delta_commit_claim(self.head_state(), producer) {
            self.delta_commits_held_under
                .push((producer, commit.through, claim));
        }
        self.delta_commits_held.push(commit);
        let mut own: Vec<BlockNum> = self
            .delta_commits_held
            .iter()
            .filter(|c| c.producer == producer)
            .map(|c| c.through)
            .collect();
        if own.len() > crate::delta_attest::MAX_OPEN_COMMITS {
            own.sort_unstable();
            let lowest = own[0];
            self.delta_commits_held
                .retain(|c| !(c.producer == producer && c.through == lowest));
        }
        Ok(true)
    }

    /// Whether the commit of `producer` for `through` needs no more
    /// offering: the state of the chain's irreversible block has it, or a
    /// reveal there has closed the checkpoint.
    pub fn delta_commit_is_settled(
        &self,
        producer: AccountNumber,
        through: BlockNum,
    ) -> Result<bool> {
        let id = self.get_block_id(self.commit_index)?;
        let Some(revision) = self.get_revision(&id)? else {
            return Ok(false);
        };
        let (revealed, commits) = self.delta_attest_at(revision)?;
        Ok(revealed.is_some_and(|set| set.through >= through)
            || commits
                .iter()
                .any(|c| c.producer == producer && c.through == through))
    }

    /// The checkpoint of the set revealed last in the state at the head
    /// (0: none).
    pub fn delta_revealed_at_head(&self) -> Result<BlockNum> {
        Ok(self.delta_attest_of_head()?.0.map_or(0, |set| set.through))
    }

    /// [`Self::delta_attest_at_head`], read once a head.
    fn delta_attest_of_head(
        &self,
    ) -> Result<(
        Option<psibase::DeltaSetRef>,
        Rc<Vec<psibase::DeltaCommitRow>>,
    )> {
        if let Some((head, revealed, rows)) = &*self.delta_attest_of_head.borrow() {
            if *head == self.head {
                return Ok((*revealed, rows.clone()));
            }
        }
        let (revealed, rows) = self.delta_attest_at_head()?;
        let rows = Rc::new(rows);
        *self.delta_attest_of_head.borrow_mut() = Some((self.head, revealed, rows.clone()));
        Ok((revealed, rows))
    }

    /// A set this node made: it knows the id. Nothing is checked (it is
    /// this node's own merge). False if it knew it already.
    pub fn know_delta_set(&mut self, set: psibase::DeltaSetRef) -> bool {
        if self.delta_sets_known.contains(&set) {
            return false;
        }
        self.delta_sets_known.push(set);
        self.bound_delta_sets_known();
        self.delta_sets_known.contains(&set)
    }

    /// The id of a set a peer says a block can reveal (message 49: not
    /// signed, from any peer). It is kept only if a producer's commit
    /// vouches for it: the checkpoint is above the revealed one, and a
    /// commit for it, in the state at the head or held here (so verified,
    /// C1), is the hash of this id with its producer and the checkpoint.
    /// A made-up checkpoint or id has no such commit and is not stored.
    /// Several ids for one checkpoint may be known (no more than it has
    /// commits): a wrong one does not take the place of the right one,
    /// and a block reveals the one C5 allows.
    ///
    /// `Ok(true)`: kept. `Ok(false)`: known already. `Err`: refused.
    pub fn learn_delta_set(&mut self, set: psibase::DeltaSetRef) -> Result<bool> {
        if self.delta_sets_known.contains(&set) {
            return Ok(false);
        }
        let (revealed, rows) = self.delta_attest_of_head()?;
        if revealed.is_some_and(|revealed| revealed.through >= set.through) {
            return Err(Error::msg(format!(
                "the id of the delta set at block {}: a set at or after it is revealed",
                set.through
            )));
        }
        let vouches = |producer: AccountNumber, commit: &Checksum256| {
            psibase::delta_commit_hash(&set.id, producer, set.through) == *commit
        };
        let vouched = rows
            .iter()
            .any(|row| row.through == set.through && vouches(row.producer, &row.commit))
            || self
                .delta_commits_held
                .iter()
                .any(|c| c.through == set.through && vouches(c.producer, &c.commit));
        if !vouched {
            return Err(Error::msg(format!(
                "the id of the delta set at block {}: no commit this node has is to it",
                set.through
            )));
        }
        self.delta_sets_known.push(set);
        self.bound_delta_sets_known();
        Ok(self.delta_sets_known.contains(&set))
    }

    /// The known sets are those of the newest `MAX_KNOWN_CHECKPOINTS`
    /// checkpoints.
    fn bound_delta_sets_known(&mut self) {
        let mut checkpoints: Vec<BlockNum> =
            self.delta_sets_known.iter().map(|s| s.through).collect();
        checkpoints.sort_unstable();
        checkpoints.dedup();
        if checkpoints.len() > crate::delta_attest::MAX_KNOWN_CHECKPOINTS {
            let lowest_kept =
                checkpoints[checkpoints.len() - crate::delta_attest::MAX_KNOWN_CHECKPOINTS];
            self.delta_sets_known.retain(|s| s.through >= lowest_kept);
        }
    }

    /// Forgets what is of no use to any block any more: commits and ids
    /// at or below the checkpoint revealed in the state at the head, and
    /// commits of an account that has no key to commit with at the head.
    /// Every node does this after each block, whether it makes blocks or
    /// not; what it holds is then at most 16 commits a producer and the
    /// ids of 16 checkpoints.
    pub fn forget_closed_delta_attest(&mut self) -> Result<()> {
        self.delta_commits_unverified.clear();
        if self.delta_commits_held.is_empty() && self.delta_sets_known.is_empty() {
            return Ok(());
        }
        let revealed = self.delta_revealed_at_head()?;
        self.delta_commits_held.retain(|c| c.through > revealed);
        self.delta_sets_known.retain(|s| s.through > revealed);
        let head = self.head_state().clone();
        self.delta_commits_held
            .retain(|c| delta_commit_claim(&head, c.producer).is_some());
        let held = &self.delta_commits_held;
        self.delta_commits_held_under
            .retain(|(producer, through, _)| {
                held.iter()
                    .any(|c| c.producer == *producer && c.through == *through)
            });
        self.delta_within_change_said
            .retain(|through| *through > revealed);
        Ok(())
    }

    /// This node's commit to the set `id` at `through`, as `producer`,
    /// signed with its key for `claim`.
    pub fn make_delta_commit(
        &self,
        producer: AccountNumber,
        claim: &Claim,
        through: BlockNum,
        id: &Checksum256,
    ) -> Result<psibase::DeltaCommit> {
        let commit = psibase::delta_commit_hash(id, producer, through);
        let proof = self.sign(
            &psibase::delta_commit_signed(producer, through, &commit),
            claim,
        )?;
        Ok(psibase::DeltaCommit {
            producer,
            through,
            commit,
            proof,
        })
    }

    /// The row of attested delta sets in the state at the head: the set
    /// revealed last, the set attested last, and the blocks that revealed
    /// them.
    pub fn delta_attest_row_at_head(&self) -> Result<psibase::DeltaAttestRow> {
        let bc = BlockContext::new_read_only(&self.system_context, self.get_head_revision())?;
        crate::delta_attest::state(&*bc.db)
    }

    /// What the state at the head holds of attesting delta sets: the set
    /// revealed last, and the commits.
    pub fn delta_attest_at_head(
        &self,
    ) -> Result<(Option<psibase::DeltaSetRef>, Vec<psibase::DeltaCommitRow>)> {
        self.delta_attest_at(self.get_head_revision())
    }

    /// The same at any revision (the irreversible one: the set attested
    /// last).
    pub fn delta_attest_at(
        &self,
        revision: ConstRevisionPtr,
    ) -> Result<(Option<psibase::DeltaSetRef>, Vec<psibase::DeltaCommitRow>)> {
        let bc = BlockContext::new_read_only(&self.system_context, revision)?;
        let rows: &dyn crate::delta_attest::Rows = &*bc.db;
        Ok((
            crate::delta_attest::revealed(rows)?,
            crate::delta_attest::commits(rows)?,
        ))
    }

    /// The accounts that can commit in a block that follows the head.
    pub fn producers_at_head(&self) -> Vec<AccountNumber> {
        let head = self.head_state();
        let mut names: Vec<AccountNumber> =
            head.producers.active_producers.keys().copied().collect();
        if let Some(next) = &head.next_producers {
            names.extend(next.active_producers.keys().copied());
        }
        names.sort_unstable();
        names.dedup();
        names
    }

    /// What C9 goes by, at the head: whether the state after the head
    /// block has a change of the producers pending (the status row as
    /// the block left it, before a block that follows promotes), and the
    /// ranges of blocks within a change that the state records.
    pub fn delta_attest_changes_at_head(
        &self,
    ) -> Result<(bool, Vec<psibase::ProducerChangeBlocks>)> {
        let revision = self.get_head_revision();
        let pending = self
            .get_status(Some(revision.clone()))?
            .consensus
            .next
            .is_some();
        let bc = BlockContext::new_read_only(&self.system_context, revision)?;
        let rows: &dyn crate::delta_attest::Rows = &*bc.db;
        Ok((pending, crate::delta_attest::state(rows)?.changes))
    }

    /// Whether the head leaves a change of the producers pending.
    pub fn head_state_pending_producers(&self) -> bool {
        self.head_state().next_producers.is_some()
    }

    /// [`delta_commit_claim`] for a block that follows the head.
    pub fn delta_commit_claim_at_head(&self, producer: AccountNumber) -> Option<Claim> {
        delta_commit_claim(self.head_state(), producer)
    }

    /// Whether the commits in the state at the head let a block reveal
    /// `set` (C5).
    pub fn delta_set_revealable(&self, set: &psibase::DeltaSetRef) -> Result<bool> {
        let bc = BlockContext::new_read_only(&self.system_context, self.get_head_revision())?;
        let rows: &dyn crate::delta_attest::Rows = &*bc.db;
        let head = self.head_state();
        let current: Vec<AccountNumber> = head.producers.active_producers.keys().copied().collect();
        let next: Option<Vec<AccountNumber>> = head
            .next_producers
            .as_ref()
            .map(|next| next.active_producers.keys().copied().collect());
        let producers = crate::delta_attest::Producers {
            current: &current,
            next: next.as_deref(),
        };
        Ok(crate::delta_attest::check_reveal(rows, &producers, set).is_ok())
    }

    /// What the block this node is about to make is offered: the held
    /// commits whose signature verifies with the producer's key as the
    /// head has it (C1), and the known sets. What a reveal has closed is
    /// forgotten here.
    fn delta_attest_for_block(
        &mut self,
        bc: &BlockContext,
    ) -> Result<(Vec<psibase::DeltaCommit>, Vec<psibase::DeltaSetRef>)> {
        if self.delta_attest_left_out
            || (self.delta_commits_held.is_empty() && self.delta_sets_known.is_empty())
        {
            return Ok((Vec::new(), Vec::new()));
        }
        let rows: &dyn crate::delta_attest::Rows = &*bc.db;
        if let Some(revealed) = crate::delta_attest::revealed(rows)? {
            self.delta_commits_held
                .retain(|c| c.through > revealed.through);
            self.delta_sets_known
                .retain(|s| s.through > revealed.through);
        }
        let head = self.head_state().clone();
        let mut commits = Vec::new();
        let mut refused = Vec::new();
        // C9: a checkpoint within a change of the producers is not
        // attested. The block would refuse a commit for it, so it is
        // left out; said once a checkpoint.
        let mut within: Vec<(BlockNum, psibase::ProducerChangeBlocks)> = Vec::new();
        for commit in &self.delta_commits_held {
            if within.iter().any(|(through, _)| *through == commit.through) {
                continue;
            }
            if let Some(change) = crate::delta_attest::change_around(rows, commit.through)? {
                within.push((commit.through, change));
            }
        }
        for (through, change) in &within {
            if !self.delta_within_change_said.contains(through) {
                let held = self
                    .delta_commits_held
                    .iter()
                    .filter(|c| c.through == *through)
                    .count();
                log::info!(target: "consensus",
                    "Delta commits for block {through} are left out of this node's blocks ({held} held): the block is within a change of the producers that began at block {}, so its set is not attested",
                    change.first);
                self.delta_within_change_said.push(*through);
            }
        }
        for commit in &self.delta_commits_held {
            if within.iter().any(|(through, _)| *through == commit.through) {
                continue;
            }
            // (one the chain has already: kept until a reveal closes it,
            // for another fork, and not verified again for this block)
            if rows
                .get(&psio::to_key(&nt::delta_commit_key(
                    commit.through,
                    commit.producer,
                )))?
                .is_some()
            {
                continue;
            }
            // (for tests: a leader that includes what it was not to)
            if crate::delta_attest::test_misbehaviour() == "bad-signature-in-block" {
                commits.push(commit.clone());
                continue;
            }
            match validate_delta_commit_signature(&self.system_context, &head, commit) {
                Ok(()) => commits.push(commit.clone()),
                Err(e) => {
                    log::warn!(target: "consensus", "A delta commit of {} for block {} is dropped: {e}", commit.producer, commit.through);
                    refused.push((commit.producer, commit.through));
                }
            }
        }
        self.delta_commits_held
            .retain(|c| !refused.contains(&(c.producer, c.through)));
        Ok((commits, self.delta_sets_known.clone()))
    }

    /// C++ `start_block`.
    /// \pre no pending block
    pub fn start_block(
        &mut self,
        time: psibase::BlockTime,
        producer: AccountNumber,
        term: psibase::TermNum,
        irreversible: BlockNum,
    ) -> Result<()> {
        let result = self.start_block_now(time, producer, term, irreversible);
        // The store failed under the start of the block, and not for
        // lack of room: a node with a bad disk stops, a leader that
        // starts a block as one that finishes it
        // ([`ForkDb::store_failed`]). Every other failure is the
        // caller's to try again.
        if let Err(e @ Error::Storage(_)) = &result {
            self.store_failed = Some((
                format!("block {}: not started", self.head_state().block_num() + 1),
                e.to_string(),
            ));
        }
        result
    }

    fn start_block_now(
        &mut self,
        time: psibase::BlockTime,
        producer: AccountNumber,
        term: psibase::TermNum,
        irreversible: BlockNum,
    ) -> Result<()> {
        debug_assert!(self.block_context.is_none());
        if let Some(error) = &self.start_block_fails {
            return Err(error.clone());
        }
        store_fault_at("start")?;
        let bc = BlockContext::new(
            &self.system_context,
            self.get_head_revision(),
            self.writer.clone(),
            true,
        )?;
        // C++ `blockContext->keepUiEvents = true`
        bc.keep_ui_events.set(true);
        // The block this node builds: each transaction's events go out
        // when it is applied. If the block is given up (this context goes
        // without `finish_block` having handed it over), the hub is told:
        // `ui_event_stream::StreamedBlock`.
        bc.stream_ui_events.set(true);
        if let Some(previous) =
            previous_delta(&self.system_context, &self.writer, self.head_state())?
        {
            bc.make_state_delta(previous)?;
        }
        let (commits, known) = self.delta_attest_for_block(&bc)?;
        bc.attest_delta_sets(commits, known)?;
        bc.start(Some(time), producer, term, irreversible)?;
        bc.call_start_block()?;
        self.block_context = Some(bc);
        Ok(())
    }

    /// C++ `abort_block`.
    pub fn abort_block(&mut self) {
        self.block_context = None;
    }

    /// C++ `getBlockContext`.
    pub fn get_block_context(&self) -> Option<&Rc<BlockContext>> {
        self.block_context.as_ref()
    }

    /// C++ `isProducing`.
    pub fn is_producing(&self) -> bool {
        self.block_context.is_some()
    }

    /// C++ `finish_block`, without `makeData`: the block is stored without
    /// `auxConsensusData`; the caller, which has the consensus state, adds
    /// it with [`ForkDb::set_produced_block_data`] before anything reads
    /// the block. `None`: no block was produced (and there is no pending
    /// block any more).
    pub fn finish_block(&mut self) -> Option<BlockHeaderState> {
        let bc = self.block_context.take()?;
        if bc.need_genesis_action.get() {
            return None;
        }
        let finish_started = std::time::Instant::now();
        let result = (|| -> Result<BlockHeaderState> {
            store_fault_at("produce")?;
            let head = self.head_state().clone();
            let producer = bc.current.borrow().header.producer;
            // If we're not a valid producer for the next block, then
            // we shouldn't have started block production.
            let claim = head
                .get_next_producer_claim(producer)
                .ok_or_else(|| Error::msg("not a producer of the next block"))?;
            // If the head block is changed, the pending block needs to be
            // cancelled.
            check(
                bc.current.borrow().header.previous == *head.block_id(),
                "the pending block does not follow the head block",
            )?;
            // The block's entry is stored with the head's move, in one
            // publication of the fork database (`SharedDatabase::set_head`).
            bc.store_revision.set(false);
            let (revision, id) = bc.write_revision(
                &self.prover,
                &claim,
                Some(&head.get_next_auth_revision()?.revision),
            )?;
            // WHAT CAN FAIL FOR THE BLOCK ITSELF COMES BEFORE THE STORE'S
            // HEAD MOVES (gofractally/psibase#3434): the state of its
            // header, which writes rows of its own and which every node
            // that is sent the block makes of it too, and the read of its
            // proof. A block that fails here is this node's head
            // nowhere: not the fork database's, and not the store's, which
            // is what a node that is started again reads. (The store's
            // head used to move first: a block whose header's state could
            // not be made was then the head of the store and not of the
            // fork database.)
            let info = BlockInfo {
                header: bc.current.borrow().header.clone(),
                blockId: id,
            };
            store_fault_at("produce-state")?;
            let state = BlockHeaderState::next(
                &self.system_context,
                &self.writer,
                &head,
                info,
                Some(revision.clone()),
            )?;
            store_fault_at("produce-proof")?;
            let proof = {
                let db = Database::new(
                    self.system_context.shared_database.clone(),
                    revision.clone(),
                );
                let _session = db.start_read()?;
                db.kv_get::<Vec<u8>, _>(DbId::BlockProof, &state.block_num())?
                    .unwrap_or_default()
            };
            // THE MOVE. ONE STEP THAT CAN FAIL IS INSIDE IT
            // (`SharedDatabase::set_head`): the store commits the head's
            // row with the block's entry, and then writes its copy of the
            // head's state on a root of its own (the head cache), which
            // can fail with the row moved. Then this call gives no block,
            // the fork database stays on the block before, and the
            // store's head row is the block. It is left so: the block is
            // whole and valid by then (its header's state is made, its
            // proof read); the failure is the store's own and has its
            // type, so the node stops (`store_failed` below; a full store
            // tells the node's full-store watch itself, at the write that
            // found no room); and a node that is started again has a
            // valid block as its head that nobody was sent, as after a
            // stop between the head's move and the block's sending. The
            // two are two publications of the store, and no order makes
            // them one.
            // State deltas: the delta thread may still be at this block,
            // and closing a block waits for nothing. The state the block
            // was produced on stays beside the head until the head moves
            // again: a node that was stopped before the delta's file was
            // written makes it again from that (`regenerate_head_delta`).
            match (
                &head.revision,
                self.system_context.state_deltas.borrow().is_some(),
            ) {
                (Some(before), true) => self.system_context.shared_database.set_head_produced(
                    &self.writer,
                    revision,
                    before,
                    bc.previous_delta.get(),
                )?,
                _ => self
                    .system_context
                    .shared_database
                    .set_head(&self.writer, revision)?,
            }
            // NOTHING BELOW LEAVES THIS CALL BY AN ERROR: the store's head
            // is the block, and the fork database's follows it. (Two
            // things below can go wrong and are dropped on purpose: the
            // hub's thread having no room for the block's events, and
            // the boot watch's own read, which is logged.)
            // The block is the head: its events go to the node's hub
            // (C++ `takeUiEvents`, `addBlockEvent`, `hub->publish`). The
            // hand-off is one move of the buffer; nothing is waited for.
            if let Some(hub) = self.system_context.ui_events.borrow().clone() {
                let events = std::mem::take(&mut *bc.events.borrow_mut());
                hub.publish(published_block(&bc.current.borrow().header, &id, events));
                if let Some(stream) = bc.take_ui_stream() {
                    stream.published();
                }
            }
            // The context is done with the block (it was taken from
            // `block_context` above and goes with this call): the block's
            // body is moved out of it, not copied. Its header stays, for
            // whoever still holds the context and asks what it built
            // (`tests/replaced_change.rs` reads it after a block that was
            // taken; a block that is refused does not come this far, and
            // its context keeps the whole block).
            let block = {
                let mut current = bc.current.borrow_mut();
                let header_only = psibase::Block::header_only(current.header.clone());
                std::mem::replace(&mut *current, header_only)
            };
            self.by_order_index.insert(state.order(), id);
            self.by_blocknum_index.insert(state.block_num(), id);
            self.states.insert(id, state.clone());
            self.head = id;
            self.forget_untaken_the_head_passed();
            self.release_block_hold(&id);
            let text = block_text(&block.header, &id);
            let (number, transactions) = (block.header.blockNum, block.transactions.len());
            let stored = StoredBlock::from_block(SignedBlock {
                block,
                signature: proof,
                auxConsensusData: None,
            });
            // Node-local: the health sampler's counters. For a block this
            // node produced the time is that of finishing it; its
            // transactions ran as they arrived.
            crate::health::counters::node().block_applied(
                number,
                finish_started.elapsed().as_micros() as u64,
                stored.packed.len() as u64,
                transactions as u64,
            );
            self.blocks.insert(id, stored);
            self.blocks_produced += 1;
            self.boot_watch
                .after_block(&self.system_context, state.revision.as_ref());
            // Counted above, not told (gofractally/psibase#2401).
            log::debug!(target: "block", "{text}: Produced block");
            Ok(state)
        })();
        match result {
            Ok(state) => Some(state),
            Err(e) => {
                log::error!(target: "chain", "{e}");
                // The store failed under the block (on the chain thread
                // or under an index thread's write), and not for lack of
                // room: a node with a bad disk stops, a producer as a
                // node that follows.
                if matches!(e, Error::Storage(_)) {
                    self.store_failed = Some((
                        format!("block {}: not produced", self.head_state().block_num() + 1),
                        e.to_string(),
                    ));
                }
                None
            }
        }
    }

    /// The `makeData(head)` of C++ `finish_block`: the `auxConsensusData`
    /// of the block this node just produced. (Also: the proof that came
    /// with a later copy of a block that the node holds without one.)
    pub fn set_produced_block_data(
        &mut self,
        id: &Checksum256,
        data: Option<Vec<u8>>,
    ) -> Result<()> {
        if data.is_none() {
            return Ok(());
        }
        if let Some(stored) = self.blocks.get(id) {
            let mut block = (*stored.block).clone();
            block.auxConsensusData = data;
            self.blocks.insert(*id, StoredBlock::from_block(block));
        }
        self.keep_block_proof(id)
    }

    /// The block the node holds is held, and sent on, without the
    /// consensus data it came with: the block's and the signature's bytes
    /// as they came (`psibase::packed_signed_block_without_data`).
    pub fn drop_block_data(&mut self, id: &Checksum256) -> Result<()> {
        let Some(stored) = self.blocks.get(id) else {
            return Ok(());
        };
        if stored.block.auxConsensusData.is_none() {
            return Ok(());
        }
        let packed = psibase::packed_signed_block_without_data(&stored.packed)
            .map_err(|e| Error::msg(format!("block: {e}")))?;
        let mut block = (*stored.block).clone();
        block.auxConsensusData = None;
        let body_checked = stored.body_checked;
        self.blocks.insert(
            *id,
            StoredBlock {
                packed: Rc::new(packed),
                block: Rc::new(block),
                body_checked,
            },
        );
        Ok(())
    }

    /// Whether the node holds the block in memory, and if so whether with
    /// an `auxConsensusData`.
    pub fn held_block_has_proof(&self, id: &Checksum256) -> Option<bool> {
        self.blocks
            .get(id)
            .map(|stored| stored.block.auxConsensusData.is_some())
    }

    /// Writes the `auxConsensusData` of a block that must carry one (the
    /// block that ends a change of the producers,
    /// `needs_irreversible_signature`) to the database, with the block's
    /// id, as soon as the node has the block and has verified the proof,
    /// or has made it.
    ///
    /// Before, it was written when the block became irreversible
    /// ([`ForkDb::commit`]) from the copy in memory, and a node that was
    /// stopped in between started with the block and without the proof
    /// ([`ForkDb::new`] read the block log only): it wrote nothing at the
    /// commit and sent the block without its proof ever after, which every
    /// node refuses ("Missing irreversibility proof"). When every node
    /// that had the block was restarted in that moment, nobody could take
    /// the chain past it. (The C++ `ForkDb` reads and writes in the same
    /// places.)
    ///
    /// gofractally/psibase#2469.
    ///
    /// A row that is there is left: it is this proof, or the proof that
    /// the block itself is irreversible, which serves as well.
    pub fn keep_block_proof(&mut self, id: &Checksum256) -> Result<()> {
        let Some(state) = self.states.get(id) else {
            return Ok(());
        };
        if !state.needs_irreversible_signature() {
            return Ok(());
        }
        let Some(aux) = self
            .blocks
            .get(id)
            .and_then(|stored| stored.block.auxConsensusData.clone())
        else {
            return Ok(());
        };
        // (the data the block came with was verified as it came: this
        // is called for nothing else)
        match self.get_block_data(id)? {
            None => self.set_verified_block_data(id, aux)?,
            Some(row) if row == aux => {
                self.verified_block_data.insert(*id);
            }
            // Another row: left if it passes the check, replaced if not.
            Some(row) => {
                let state = self.states.get(id).cloned().expect("looked up above");
                if !self.verified_block_data.contains(id)
                    && matches!(self.check_block_data(&state, &row)?, Some(RowCheck::Fails))
                {
                    self.set_verified_block_data(id, aux)?;
                }
            }
        }
        Ok(())
    }

    /// Whether the block being produced may take this transaction as well
    /// (ConfigRow::maxBlockSize). False means it belongs in the next block.
    /// A transaction no block can take (BlockContext::fitsAlone) is not
    /// made to wait either: pushTransaction fails it.
    pub fn fits_in_block(&self, trx: &SignedTransaction) -> bool {
        match &self.block_context {
            Some(bc) => bc.fits(trx) || !bc.fits_alone(trx),
            None => false,
        }
    }

    /// When the block being produced must be closed, for the index
    /// threads' budget (`BlockContext::set_index_deadline`).
    pub fn set_index_deadline(&self, deadline: std::time::Instant) {
        if let Some(bc) = &self.block_context {
            bc.set_index_deadline(deadline);
        }
    }

    /// C++ `ForkDb::pushTransaction`: applies a transaction from the
    /// producer's queue to the block being produced. What became of it
    /// (applied, failed) reaches whoever waits through the transaction
    /// callbacks. Returns the transaction if it was deferred instead: the
    /// block has no room left for its events (`BlockContext::emit_event`;
    /// the C++ also defers for service code it has not compiled, which
    /// this node compiles where it runs). Nothing of it was applied and
    /// nobody was told anything; the caller offers it again in a later
    /// block.
    pub fn push_transaction(
        &mut self,
        trx: SignedTransaction,
    ) -> Result<Option<SignedTransaction>> {
        let Some(bc) = self.block_context.clone() else {
            return Err(Error::msg("no block is being produced"));
        };
        bc.defer_uncompiled_code.set(true);
        let result = self.push_transaction_deferring(&bc, trx);
        bc.defer_uncompiled_code.set(false);
        result
    }

    fn push_transaction_deferring(
        &mut self,
        bc: &Rc<BlockContext>,
        trx: SignedTransaction,
    ) -> Result<Option<SignedTransaction>> {
        let revision_at_block_start = self.get_head_revision();
        if bc.need_genesis_action.get() {
            // trace.error = "Node is not connected to any psibase network."
            return Ok(None);
        }
        // (Nothing is asked of the transaction's proofs or claims here:
        // the check below asks all of it, in 4.3's order, and answers a
        // refusal as a transaction that was not taken, with its trace
        // for whoever waits. An error of this function is a failure of
        // the producer, which a refused transaction is not.)
        if !bc.fits_alone(&trx) {
            // No block can take it. It is failed here, with a trace
            // for whoever waits on it, instead of being held for a
            // block it will not fit either (gofractally/psibase#2319).
            let id = psibase::sha256(trx.transaction.bytes());
            let error = format!(
                "transaction is {} bytes with its proofs; a block holds at most {} (maxBlockSize)",
                BlockContext::block_bytes(&trx),
                u64::from(bc.max_block_size.get()).wrapping_sub(bc.start_bytes.get()),
            );
            log::info!(target: "chain", "Transaction failed: {error} {}", id_text(&id));
            crate::health::counters::node().transaction_failed();
            let trace = TransactionTrace {
                action_traces: Vec::new(),
                error: Some(error.into()),
                cause: Some(12),
            };
            bc.call_on_transaction(&id, &trace)?;
            return Ok(None);
        }
        let proof_bc = BlockContext::new_read_only(&self.system_context, revision_at_block_start)?;
        let time = bc.current.borrow().header.time;
        proof_bc.start(Some(time), AccountNumber::default(), 0, 0)?;
        // One transaction, shared by the verification of its proofs and
        // its execution, and moved into the block when it is applied.
        let trx = Rc::new(trx);
        // All its proofs, under the gas it states (claims-build.md, 4.3),
        // also where the transaction has no claim: this producer's own
        // threshold (`StatedGas::Held`), which a node that applies the
        // block does not ask. Its time limit for a proof, where it has
        // set one, declines a transaction the same way and is no rule of
        // the chain either.
        //
        // THE NODE'S OWN PRE-CHECK IS ASKED BY THE CHECK, and only once
        // everything the check asks before any run has passed
        // (`verify_proofs_asking`). A failure of that question is this
        // producer's own, the one error of the check that is this
        // function's error: a transaction the check refuses before any
        // run cannot reach it.
        let (_traces, checked) = proof_bc.verify_proofs_asking(
            trx.transaction.bytes(),
            &trx.proofs,
            self.proof_watchdog_limit,
            Some(&bc),
            || bc.call_preverify(&trx.transaction, &trx.proofs),
            StatedGas::Held,
        )?;
        let checked = match checked {
            Ok(checked) => checked,
            // The trace has the error and the rejection was notified
            // ("Don't give a false positive").
            Err(_) => return Ok(None),
        };
        // What the check left goes with the transaction into its run. A
        // failure is in the trace, and the rejection was notified.
        match bc.push_shared(trx, Some(checked), true, true) {
            // Nothing was applied and the transaction is as it was taken.
            (_trace, Err(Error::Deferred(why)), Some(trx)) => {
                let id = psibase::sha256(trx.transaction.bytes());
                log::info!(target: "chain", "Transaction deferred: {why} {}", id_text(&id));
                Ok(Some(
                    Rc::try_unwrap(trx).unwrap_or_else(|shared| (*shared).clone()),
                ))
            }
            _ => Ok(None),
        }
    }

    /// C++ `ForkDb::nextTransaction`.
    pub fn next_transaction(&mut self) -> Result<Option<SignedTransaction>> {
        let Some(bc) = self.block_context.clone() else {
            return Ok(None);
        };
        if bc.need_genesis_action.get() {
            return Ok(None);
        }
        let session = bc.db.start_write(self.writer.clone())?;
        let result = bc.call_next_transaction()?;
        session.commit()?;
        Ok(result)
    }

    // ---- end T23 ----

    fn read_head(&self, revision: &ConstRevisionPtr) -> Result<BlockInfo> {
        let db = Database::new(
            self.system_context.shared_database.clone(),
            revision.clone(),
        );
        let _session = db.start_read()?;
        match read_status(&db)?.and_then(|status| status.head) {
            Some(head) => Ok(head),
            None => Err(Error::msg("Missing head")),
        }
    }

    pub fn get_log_start(&self) -> BlockNum {
        self.log_start
    }

    pub fn get_head_revision(&self) -> ConstRevisionPtr {
        self.head_state()
            .revision
            .clone()
            .expect("the head is executed")
    }

    /// The state of a block, for readers: the revision of any block this
    /// node has executed and not yet pruned.
    pub fn get_revision(&self, id: &Checksum256) -> Result<Option<ConstRevisionPtr>> {
        if let Some(state) = self.states.get(id) {
            if state.revision.is_some() {
                return Ok(state.revision.clone());
            }
        }
        Ok(self
            .system_context
            .shared_database
            .get_revision(&self.writer, id)?)
    }

    /// Every state, in id order (which is block-number order): for tests
    /// and reports.
    pub fn states(&self) -> impl Iterator<Item = &BlockHeaderState> {
        self.states.values()
    }
    pub fn num_blocks(&self) -> usize {
        self.blocks.len()
    }
}
