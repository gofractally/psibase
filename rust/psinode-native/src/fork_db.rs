//! The validation side of `ForkDb.hpp` that executing a received block
//! needs (`:26-537`, `:1156-1252`): the producer schedule and auth state a
//! header chain implies (`ProducerSet`, `BlockAuthState`,
//! `BlockHeaderState`), the verification of a block's signature and of its
//! transactions' proofs, `execute_block`, and the state checksum.
//!
//! The fork database itself (the tree of states, fork choice, commit,
//! pruning) is plan T14 and is not here: [`execute_block`] takes the state
//! of the block before and returns the state of the block.

use crate::block_context::BlockContext;
use crate::db::{ConstRevisionPtr, Database, WriterPtr};
use crate::error::{check, Error, Result};
use crate::header_validation::{copy_services, update_services};
use crate::prover::{FixedProver, Prover};
use crate::system_context::SystemContext;
use crate::verify_prover::VerifyProver;
use psibase as nt;
use psibase::{
    AccountNumber, Block, BlockHeader, BlockHeaderAuthAccount, BlockHeaderWasmConfig, BlockInfo,
    BlockNum, BlockSignatureInfo, Checksum256, Claim, Consensus, ConsensusData, DbId,
    JointConsensus, KvMerkle, SignedBlock, SignedTransaction, StateChecksum, StatusRow,
    TransactionTrace,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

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
}

impl Default for ProducerSet {
    fn default() -> ProducerSet {
        ProducerSet {
            // (The C++ leaves it uninitialized; nothing reads it for an
            // empty set.)
            algorithm: ConsensusAlgorithm::Cft,
            active_producers: BTreeMap::new(),
            auth_state: RefCell::new(None),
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
        }
    }
    pub fn of_consensus(consensus: &Consensus) -> ProducerSet {
        ProducerSet::new(&consensus.data)
    }
    pub fn is_producer(&self, producer: AccountNumber) -> bool {
        self.active_producers.contains_key(&producer)
    }
    pub fn get_index(&self, producer: AccountNumber) -> Option<usize> {
        self.active_producers.keys().position(|name| *name == producer)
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
            result.services = status.consensus.current.services;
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
            let Some(auth_code) = &header.authCode else {
                return Err(Error::msg(
                    "code must be provided when changing auth services",
                ));
            };
            let db = Database::new(system_context.shared_database.clone(), prev.revision.clone());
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
    Ok(StateChecksum {
        serviceRoot: hash_database(&db, DbId::Service)?,
        nativeRoot: hash_database(&db, DbId::Native)?,
    })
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
            let next_producers = Rc::new(ProducerSet::of_consensus(new_consensus));
            result.next_producers = Some(next_producers.clone());
            let prods_auth_state = result.producers.auth_state();
            if let Some(auth_state) = prods_auth_state {
                // (As the C++: the state the header changes is taken to be
                // the current producers', also when a change is already
                // pending. See NOTES.md, "Looks like a bug".)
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

    pub fn load_auth_state(&self, system_context: &SystemContext, writer: &WriterPtr) -> Result<()> {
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
        if self.next_producers.is_none() || self.info.header.commitNum < self.next_producers_block_num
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

    pub fn get_prods_auth_revision(&self) -> Result<ConstRevisionPtr> {
        match self.producers.auth_state() {
            Some(auth_state) => Ok(auth_state.revision.clone()),
            None => Err(Error::msg(
                "Auth services not loaded (this should only be possible for blocks that are \
                 already committed, which we shouldn't need signatures for...)",
            )),
        }
    }

    pub fn get_next_auth_revision(&self) -> Result<ConstRevisionPtr> {
        if self.ends_joint_consensus() {
            self.next_producers
                .as_ref()
                .and_then(|next| next.auth_state())
                .map(|auth_state| auth_state.revision.clone())
                .ok_or_else(|| Error::msg("Auth services not loaded"))
        } else {
            self.get_prods_auth_revision()
        }
    }

    pub fn get_auth_revision(&self, producer: AccountNumber, claim: &Claim) -> Result<ConstRevisionPtr> {
        if self.producers.get_index_with_claim(producer, claim).is_some() {
            return self.get_prods_auth_revision();
        }
        if let Some(next_producers) = &self.next_producers {
            if next_producers.get_index_with_claim(producer, claim).is_some() {
                return next_producers
                    .auth_state()
                    .map(|auth_state| auth_state.revision.clone())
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
/// verified by the verify service of its producer's claim, as the block
/// before it defines both, in the auth revision of that block. Returns the
/// claim.
// TODO (C++): somehow prevent poisoning the cache if a malicious peer
// sends a correct block with the wrong signature.
pub fn validate_block_signature(
    system_context: &Rc<SystemContext>,
    prev: &BlockHeaderState,
    info: &BlockInfo,
    signature: &[u8],
) -> Result<Claim> {
    let verify_bc = BlockContext::new_read_only(system_context, prev.get_next_auth_revision()?)?;
    let prover = VerifyProver::new(verify_bc, signature.to_vec());
    let Some(claim) = prev.get_next_producer_claim(info.header.producer) else {
        return Err(Error::msg("Invalid producer for block"));
    };
    prover.prove(&BlockSignatureInfo::new(&info.blockId).data, &claim)?;
    Ok(claim)
}

/// C++ `ForkDb::validateTransactionSignatures`: every proof of every
/// transaction of the block, against the state at the start of the block.
/// Returns the traces of the verifications that ran.
// TODO (C++): this can run concurrently.
pub fn validate_transaction_signatures(
    system_context: &Rc<SystemContext>,
    bc: &BlockContext,
    block: &Block,
    revision: &ConstRevisionPtr,
) -> Result<Vec<TransactionTrace>> {
    let verify_bc = BlockContext::new_read_only(system_context, revision.clone())?;
    verify_bc.start(Some(block.header.time), AccountNumber::default(), 0, 0)?;
    let mut traces = Vec::new();
    for trx in &block.transactions {
        let claims = psio::pssz::try_from_pssz_trusted::<psibase::Transaction>(
            trx.transaction.bytes(),
        )
        .map_err(|e| Error::msg(format!("invalid transaction: {e}")))?
        .claims
        .len();
        check(
            trx.proofs.len() == claims,
            "proofs and claims must have same size",
        )?;
        if !trx.proofs.is_empty() {
            let verify_tokens = bc.call_preverify(trx)?;
            let shared: Rc<SignedTransaction> = Rc::new(trx.clone());
            for (i, token) in verify_tokens.iter().enumerate().take(trx.proofs.len()) {
                let (trace, result) = verify_bc.verify_proof(&shared, i, None, token);
                traces.push(trace);
                result?;
            }
        }
    }
    Ok(traces)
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
    let mut traces = Vec::new();
    let result = (|| -> Result<ExecutedBlock> {
        let Some(prev_revision) = &prev.revision else {
            return Err(Error::msg("the block before has not been executed"));
        };
        let info = BlockInfo::new(block.block.header.clone());
        // C++ `ForkDb::insert` makes the state from the header before the
        // block is executed.
        check(
            info.header.previous == *prev.block_id() || prev.block_num() == 1,
            "block does not follow the block before",
        )?;
        let mut state = BlockHeaderState::next(system_context, writer, prev, info, None)?;

        let ctx = BlockContext::new(system_context, prev_revision.clone(), writer.clone(), false)?;
        let claim = validate_block_signature(system_context, prev, &state.info, &block.signature)?;
        ctx.start_block(block.block.clone())?;
        let current = ctx.current.borrow().clone();
        let proof_traces =
            validate_transaction_signatures(system_context, &ctx, &current, prev_revision)?;
        let executed = ctx.exec_all_in_block();
        traces = std::mem::take(&mut *ctx.transaction_traces.borrow_mut());
        executed?;
        let (new_revision, id) = ctx.write_revision(
            &FixedProver::new(block.signature.clone()),
            &claim,
            Some(&state.get_prods_auth_revision()?),
        )?;
        // TODO (C++): diff header fields
        check(id == *state.block_id(), "blockId does not match")?;
        state.revision = Some(new_revision);
        let events = std::mem::take(&mut *ctx.events.borrow_mut());
        Ok(ExecutedBlock {
            state,
            traces: std::mem::take(&mut traces),
            proof_traces,
            events,
        })
    })();
    result.map_err(|error| BlockFailure { error, traces })
}
