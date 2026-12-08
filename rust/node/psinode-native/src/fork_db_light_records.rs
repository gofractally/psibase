//! The node's records for a light client of the chain (Rust only; see
//! `LIGHT-RECORDS.md`): three node-local tables that a privileged service
//! reads outside blocks (`db_mode::check_db_access`) and only this module
//! writes.
//!
//! * [`DbId::BlockConfirm`]: the `BlockConfirm` the node holds of an
//!   irreversible block, under the block's number;
//! * [`DbId::ProducerChange`]: one [`ProducerChangeRecord`] for each change
//!   of the producers, under the number of the block that started it;
//! * [`DbId::FirstBlock`]: the header of block 2, whose id is the chain id.
//!
//! None of it is consensus or chain state: nothing here is in a revision,
//! in a state checksum or in a snapshot's rows. A row is written when its
//! block becomes irreversible on this node ([`ForkDb::commit`]), or when a
//! snapshot is applied, from the headers the light validator accepted
//! ([`ForkDb::push_light_header`], [`ForkDb::apply_snapshot`]). A producer
//! change is never taken on anybody's word: the record is built here from
//! the node's own headers and passed through the same light check a
//! snapshot's headers are (`psinode::snapshot::light_verify`, installed with
//! [`ForkDb::set_light_verify`]) before it is written.
//!
//! A child module of `fork_db` (declared there with `#[path]`): it uses the
//! fork database's private members.

use super::*;
use psibase::ProducerChangeRecord;

/// How long a `BlockConfirm` that no producer change rests on is kept,
/// unless the node is told otherwise (`confirm-retention`): 30 days.
pub const DEFAULT_CONFIRM_RETENTION_SECS: u64 = 30 * 24 * 60 * 60;

/// How many rows one call of [`ForkDb::commit`] prunes at most: pruning
/// keeps up with a chain that confirms every block, and a node that starts
/// with a long backlog pays it over many blocks.
const PRUNE_BATCH: usize = 64;

/// `psinode::snapshot::light_verify`: verifies the header that ends a
/// producer change against the producers a [`LightHeaderState`] holds and
/// returns the number of the block it proves irreversible.
pub type LightVerifyFn = fn(&ForkDb, &LightHeaderState, &BlockInfo, &SignedBlock) -> Result<BlockNum>;

/// One producer's signature in a [`BlockConfirmBytes`].
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct ProducerConfirmBytes {
    pub producer: AccountNumber,
    pub signature: Vec<u8>,
}

/// One aggregated signature in a [`BlockConfirmBytes`].
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct AggregateConfirmBytes {
    pub signers: Vec<u8>,
    pub signature: Vec<u8>,
}

/// The encoding of `psinode_net::BlockConfirm` (C++ `BlockConfirm`,
/// `bft.hpp`), which this crate cannot name: the content of
/// `SignedBlock::auxConsensusData` under BFT and the value of a row of
/// [`DbId::BlockConfirm`]. Read here only for `blockNum`; the bytes are
/// stored as the node holds them. (`psinode` has a test that the two types
/// have the same bytes.)
#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct BlockConfirmBytes {
    pub blockNum: BlockNum,
    pub commits: Vec<ProducerConfirmBytes>,
    pub nextCommits: Option<Vec<ProducerConfirmBytes>>,
    pub aggregate: Option<AggregateConfirmBytes>,
    pub nextAggregate: Option<AggregateConfirmBytes>,
}

/// The number of the block a `BlockConfirm` is of, if the bytes are one.
pub fn confirm_block_num(confirm: &[u8]) -> Option<BlockNum> {
    psio::from_pssz::<BlockConfirmBytes>(confirm).ok().map(|c| c.blockNum)
}

/// A header as the records hold it: `pssz(BlockHeader)` with `authCode`
/// absent. The SHA-256 of these bytes, with the block number written over
/// its first four bytes, is the block's id (`BlockInfo::make_block_id`).
pub fn light_header_bytes(header: &BlockHeader) -> Vec<u8> {
    let mut header = header.clone();
    header.authCode = None;
    psio::to_pssz(&header)
}

/// The header and id of a header a record holds.
pub fn read_light_header(bytes: &[u8]) -> Result<BlockInfo> {
    let header: BlockHeader =
        psio::from_pssz(bytes).map_err(|e| Error::msg(format!("header of a light record: {e}")))?;
    check(header.authCode.is_none(), "a header of a light record has authCode")?;
    Ok(BlockInfo::new(header))
}

/// What a [`ProducerChangeRecord`] must be whatever chain it is of: what a
/// reader can check without knowing any producer. The signatures are not
/// checked here; before a record is written they are, by the light check.
pub fn check_producer_change_shape(record: &ProducerChangeRecord) -> Result<()> {
    let start = read_light_header(&record.startHeader)?;
    let commit = read_light_header(&record.commitHeader)?;
    let end = read_light_header(&record.endHeader)?;
    check(
        start.header.blockNum == record.start
            && commit.header.blockNum == record.commit
            && end.header.blockNum == record.end,
        "a producer change record names other blocks than its headers are of",
    )?;
    check(
        record.start <= record.commit && record.commit <= record.end,
        "a producer change record's blocks are out of order",
    )?;
    check(
        start.header.newConsensus.is_some(),
        "the start of a producer change has no newConsensus",
    )?;
    check(
        end.header.commitNum >= record.start,
        "the end of a producer change does not commit its start",
    )?;
    check(
        start.header.consensusState == commit.header.consensusState
            && start.header.consensusState == end.header.consensusState,
        "the headers of a producer change name different consensus states",
    )?;
    if record.commit == record.start {
        check(record.commitHeader == record.startHeader, "two headers of one block differ")?;
    }
    if record.commit == record.end {
        check(record.commitHeader == record.endHeader, "two headers of one block differ")?;
    }
    match record.proofKind {
        ProducerChangeRecord::END_SIGNATURE => Ok(()),
        ProducerChangeRecord::BLOCK_CONFIRM => check(
            confirm_block_num(&record.proof) == Some(record.commit),
            "the BlockConfirm of a producer change is not of its commit block",
        ),
        _ => Err(Error::msg("unknown proof kind in a producer change record")),
    }
}

/// What a light validator has derived from the headers it accepted, kept
/// with it until the snapshot they lead to is verified
/// ([`ForkDb::apply_snapshot`] writes them) or dropped with the connection.
#[derive(Debug, Clone, Default)]
pub struct PendingLightRecords {
    /// The header of block 2, if it was pushed. Whether it is the chain's
    /// is known when the snapshot's state is: its id must be the chain id.
    pub first_block: Option<Vec<u8>>,
    pub changes: Vec<ProducerChangeRecord>,
    /// (the block a confirm is of, the `BlockConfirm`)
    pub confirms: Vec<(BlockNum, Vec<u8>)>,
    /// The headers pushed since the pending change started, by number.
    pub(super) headers: BTreeMap<BlockNum, Vec<u8>>,
}

impl ForkDb {
    /// The light check a producer change record is passed through before
    /// it is written. Without one no such record is written (a fork
    /// database that a test runs without the consensus code).
    pub fn set_light_verify(&mut self, verify: LightVerifyFn) {
        self.light_verify = Some(verify);
    }

    /// `confirm-retention`: how long a `BlockConfirm` that no producer
    /// change rests on is kept after its block was made, by the time of the
    /// newest irreversible block. `None`: for good.
    pub fn set_confirm_retention(&mut self, retention: Option<std::time::Duration>) {
        self.confirm_retention = retention;
        self.confirm_prune_from = 0;
    }

    /// One row of a record database.
    pub fn light_record(&self, db: DbId, num: BlockNum) -> Result<Option<Vec<u8>>> {
        Ok(self
            .system_context
            .shared_database
            .kv_get_subjective(&self.writer, db, &psio::to_key(&num))?)
    }

    /// Every row of a record database, in order of block number.
    pub fn light_records(&self, db: DbId) -> Result<Vec<(BlockNum, Vec<u8>)>> {
        let mut rows = Vec::new();
        self.system_context
            .shared_database
            .kv_scan_subjective(&self.writer, db, &[], |key, value| {
                if let Ok(key) = <[u8; 4]>::try_from(key) {
                    rows.push((BlockNum::from_be_bytes(key), value.to_vec()));
                }
            })?;
        Ok(rows)
    }

    fn put_light_record(&self, db: DbId, num: BlockNum, value: &[u8]) -> Result<()> {
        Ok(self
            .system_context
            .shared_database
            .kv_put_subjective(&self.writer, db, &psio::to_key(&num), value)?)
    }

    /// The first row of `db` at or after `num`.
    fn next_light_record(&self, db: DbId, num: BlockNum) -> Result<Option<BlockNum>> {
        let found = self
            .system_context
            .shared_database
            .kv_greater_equal_subjective(&self.writer, db, &psio::to_key(&num))?;
        Ok(found
            .and_then(|(key, _)| <[u8; 4]>::try_from(&key[..]).ok())
            .map(BlockNum::from_be_bytes))
    }

    /// A block became irreversible on this node ([`ForkDb::commit`]): its
    /// records are written. An error is the store's, or a record that could
    /// not be made; the caller logs it and goes on (the records are no part
    /// of following the chain).
    pub(super) fn record_irreversible(&mut self, state: &BlockHeaderState) -> Result<()> {
        let num = state.block_num();
        let id = *state.block_id();
        if num == 2 {
            // The chain's first block. (There is no block 1.)
            self.put_light_record(DbId::FirstBlock, num, &light_header_bytes(&state.info.header))?;
        }
        if state.producers.algorithm == ConsensusAlgorithm::Bft {
            if let Some(confirm) = self.get_block_data(&id)? {
                // (The row of a block that ends a producer change can hold
                // the confirm that block carried, of an earlier block.)
                if confirm_block_num(&confirm) == Some(num) {
                    self.put_light_record(DbId::BlockConfirm, num, &confirm)?;
                }
            }
        }
        if state.ends_joint_consensus() {
            let Some(verify) = self.light_verify else {
                log::debug!(target: "chain", "{}: no producer change record: no light check", block_text(&state.info.header, &id));
                return Ok(());
            };
            let record = self.producer_change_record(state, verify)?;
            self.put_light_record(DbId::ProducerChange, record.start, &psio::to_pssz(&record))?;
            if record.proofKind == ProducerChangeRecord::BLOCK_CONFIRM {
                // Kept for good, whether or not the node saw the commits of
                // that block itself.
                self.put_light_record(DbId::BlockConfirm, record.commit, &record.proof)?;
            }
            if let Some(kept) = &mut self.change_commits {
                kept.insert(record.commit);
            }
            self.producer_changes_recorded += 1;
        }
        Ok(())
    }

    /// A `BlockConfirm` was stored for a block ([`ForkDb::set_block_data`]).
    /// If the block is irreversible already, the record is written now: a
    /// single producer commits its block before it has signed the commit.
    pub(super) fn record_late_confirm(&mut self, id: &Checksum256, confirm: &[u8]) -> Result<()> {
        let num = get_block_num(id);
        if num > self.commit_index || num < 2 || confirm_block_num(confirm) != Some(num) {
            return Ok(());
        }
        if self.get_block_id(num)? != *id {
            return Ok(());
        }
        self.put_light_record(DbId::BlockConfirm, num, confirm)
    }

    /// The record of the producer change that `state`, an irreversible
    /// block of this node's chain, ends: built from the node's own headers
    /// and passed through the light check.
    fn producer_change_record(&self, state: &BlockHeaderState, verify: LightVerifyFn) -> Result<ProducerChangeRecord> {
        let start = state.next_producers_block_num;
        let end = state.block_num();
        let missing = |num: BlockNum| Error::msg(format!("producer change {start}..{end}: block {num} is missing"));
        let end_block = self.get(state.block_id())?.ok_or_else(|| missing(end))?;
        let start_header = if start == end {
            state.info.header.clone()
        } else {
            self.get_block_by_num(start)?.ok_or_else(|| missing(start))?.block.block.header.clone()
        };
        let revision = state
            .revision
            .clone()
            .ok_or_else(|| Error::msg("the state of the block is not known"))?;
        let xid_of = |num: BlockNum| -> Result<Xid> {
            Ok(Xid {
                id: if num == end { *state.block_id() } else { self.get_block_id(num)? },
                num,
            })
        };
        // What the light check is given: the producers of the end block
        // (the outgoing set, and the set that takes over), and the blocks a
        // confirm may be of.
        let light_state = |commit: Option<BlockNum>| -> Result<LightHeaderState> {
            let mut pending_blocks = vec![xid_of(start)?];
            if let Some(commit) = commit {
                pending_blocks.push(xid_of(commit)?);
            }
            pending_blocks.push(xid_of(end)?);
            Ok(LightHeaderState {
                prev_block_num: end - 1,
                producers: state.producers.clone(),
                next_producers: state.next_producers.clone(),
                pending_blocks,
                state: JointConsensus::default(),
                state_hash: Checksum256::default(),
                consensus_change_ready: false,
                revision: revision.clone(),
                records: PendingLightRecords::default(),
            })
        };
        let signed = |aux: Option<Vec<u8>>| SignedBlock {
            block: Block {
                header: state.info.header.clone(),
                transactions: Vec::new(),
            },
            signature: end_block.block.signature.clone(),
            auxConsensusData: aux,
        };
        let (commit, proof_kind, proof) = match state.producers.algorithm {
            ConsensusAlgorithm::Cft => {
                let commit = verify(self, &light_state(None)?, &state.info, &signed(None))?;
                (commit, ProducerChangeRecord::END_SIGNATURE, end_block.block.signature.clone())
            }
            ConsensusAlgorithm::Bft => {
                // The confirm the end block carried is what every node that
                // was sent the block has. A node that started again since
                // has the block without it: then what it stored for the end
                // block, or for the block the end block's header commits.
                let mut candidates: Vec<Vec<u8>> = Vec::new();
                candidates.extend(end_block.block.auxConsensusData.clone());
                candidates.extend(self.get_block_data(state.block_id())?);
                let committed = state.info.header.commitNum;
                if committed >= start && committed < end {
                    candidates.extend(self.get_block_data(&self.get_block_id(committed)?)?);
                }
                let mut found = None;
                let mut last_error = Error::msg(format!(
                    "producer change {start}..{end}: the node holds no BlockConfirm for it"
                ));
                for aux in candidates {
                    let Some(of) = confirm_block_num(&aux) else {
                        continue;
                    };
                    if of < start || of > end {
                        continue;
                    }
                    match verify(self, &light_state(Some(of))?, &state.info, &signed(Some(aux.clone()))) {
                        Ok(commit) => {
                            found = Some((commit, ProducerChangeRecord::BLOCK_CONFIRM, aux));
                            break;
                        }
                        Err(e) => last_error = e,
                    }
                }
                found.ok_or(last_error)?
            }
        };
        check(
            commit >= start && commit <= end,
            "the block a producer change commits is outside the change",
        )?;
        let commit_header = if commit == end {
            state.info.header.clone()
        } else if commit == start {
            start_header.clone()
        } else {
            self.get_block_by_num(commit)?.ok_or_else(|| missing(commit))?.block.block.header.clone()
        };
        let record = ProducerChangeRecord {
            start,
            commit,
            end,
            startHeader: light_header_bytes(&start_header),
            commitHeader: light_header_bytes(&commit_header),
            endHeader: light_header_bytes(&state.info.header),
            proofKind: proof_kind,
            proof,
        };
        check_producer_change_shape(&record)?;
        Ok(record)
    }

    /// The records a light validator derived, written when the snapshot its
    /// headers led to has been verified ([`ForkDb::apply_snapshot`]).
    pub(super) fn write_pending_light_records(&mut self, records: &PendingLightRecords) -> Result<()> {
        if let Some(first) = &records.first_block {
            self.put_light_record(DbId::FirstBlock, 2, first)?;
        }
        for record in &records.changes {
            self.put_light_record(DbId::ProducerChange, record.start, &psio::to_pssz(record))?;
            self.producer_changes_recorded += 1;
        }
        for (num, confirm) in &records.confirms {
            self.put_light_record(DbId::BlockConfirm, *num, confirm)?;
        }
        self.change_commits = None;
        self.confirm_prune_from = 0;
        Ok(())
    }

    /// The time a block of this node's chain was made, if the node has its
    /// header.
    fn block_time_micros(&self, num: BlockNum) -> Result<Option<i64>> {
        if let Some(state) = self.by_blocknum_index.get(&num).and_then(|id| self.states.get(id)) {
            return Ok(Some(state.info.header.time.ticks()));
        }
        let Some(revision) = self.head_state().revision.clone() else {
            return Ok(None);
        };
        let db = Database::new(self.system_context.shared_database.clone(), revision);
        let _session = db.start_read()?;
        Ok(db
            .kv_get::<Block, _>(DbId::BlockLog, &num)?
            .map(|block| block.header.time.ticks()))
    }

    /// The blocks a producer change record names as `commit`: their
    /// confirms are kept for good. Read once, then kept up to date.
    fn change_commits(&mut self) -> Result<&mut BTreeSet<BlockNum>> {
        if self.change_commits.is_none() {
            let mut kept = BTreeSet::new();
            for (_, value) in self.light_records(DbId::ProducerChange)? {
                let record: ProducerChangeRecord = psio::from_pssz(&value)
                    .map_err(|e| Error::msg(format!("ProducerChangeRecord: {e}")))?;
                kept.insert(record.commit);
            }
            self.change_commits = Some(kept);
        }
        Ok(self.change_commits.as_mut().expect("set above"))
    }

    /// Drops the confirms that are older than the retention, by the time
    /// of `newest`, the newest irreversible block. Kept whatever their age:
    /// the confirm of a block a producer change record names as `commit`,
    /// and every confirm from the start of a change that is still pending
    /// at `newest` (its record is not written yet). A confirm of a block
    /// whose header the node no longer has (a truncated block log) is
    /// dropped as old. At most [`PRUNE_BATCH`] rows in one call. Returns how
    /// many rows went.
    pub(super) fn prune_confirms(&mut self, newest: &BlockHeaderState) -> Result<usize> {
        let Some(retention) = self.confirm_retention else {
            return Ok(0);
        };
        let cutoff = newest
            .info
            .header
            .time
            .ticks()
            .saturating_sub(i64::try_from(retention.as_micros()).unwrap_or(i64::MAX));
        // (A change that `newest` itself ends has its record by now.)
        let pending_from = (newest.next_producers.is_some() && !newest.ends_joint_consensus())
            .then_some(newest.next_producers_block_num);
        let mut removed = 0;
        for _ in 0..PRUNE_BATCH {
            let Some(num) = self.next_light_record(DbId::BlockConfirm, self.confirm_prune_from)? else {
                break;
            };
            if num >= newest.block_num() || pending_from.is_some_and(|from| num >= from) {
                break;
            }
            if self.block_time_micros(num)?.is_some_and(|time| time >= cutoff) {
                // Not old enough, and what follows is newer.
                break;
            }
            if !self.change_commits()?.contains(&num) {
                self.system_context.shared_database.kv_remove_subjective(
                    &self.writer,
                    DbId::BlockConfirm,
                    &psio::to_key(&num),
                )?;
                removed += 1;
            }
            self.confirm_prune_from = num + 1;
        }
        self.confirms_pruned += removed as u64;
        Ok(removed)
    }
}
