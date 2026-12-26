//! The node's records for a light client of the chain (see
//! `LIGHT-RECORDS.md`; the C++ node's twin has the same tables): three node-local tables that a privileged service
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
use psibase::{DeltaRevealRecord, ProducerChangeFinality, ProducerChangeRecord};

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
pub type LightVerifyFn =
    fn(&ForkDb, &LightHeaderState, &BlockInfo, &SignedBlock) -> Result<BlockNum>;

/// `psinode::snapshot::verify_block_confirm`: verifies a `BlockConfirm` of
/// the block of a state against the producers of that state (and, if a
/// change is pending at that block, the producers that take over).
pub type ConfirmVerifyFn = fn(&ForkDb, &BlockHeaderState, &[u8]) -> Result<()>;

/// `psinode::snapshot::verify_block_data_of`: the check a row of consensus
/// data stored under the id of the block of a state is held to
/// ([`ForkDb::set_block_data_verify`]). Returns the number of the block
/// the data confirms.
pub type BlockDataVerifyFn = fn(&ForkDb, &BlockHeaderState, &[u8]) -> Result<BlockNum>;

/// How far after the end of a producer change the block of the `finality`
/// part of its record may be: the part holds every header in between. A
/// node whose first confirm is further on leaves the part out.
pub const MAX_FINALITY_DISTANCE: BlockNum = 256;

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
    psio::from_pssz::<BlockConfirmBytes>(confirm)
        .ok()
        .map(|c| c.blockNum)
}

/// A header as the records hold it: `pssz(BlockHeader)` with `authCode`
/// absent. The SHA-256 of these bytes, with the block number written over
/// its first four bytes, is the block's id (`BlockInfo::make_block_id`).
///
/// The rule is `psibase::header_without_auth_code`'s
/// (doc/consensus/header-v2.md, sections 2 and 4, L1).
///
/// This packs the header: for a header this node made, or holds only as
/// a value. A block that was received has [`light_header_of`] (P: the
/// bytes received).
pub fn light_header_bytes(header: &BlockHeader) -> Vec<u8> {
    psibase::header_without_auth_code(&psio::to_pssz(header))
        .expect("a header this node packed")
        .into_owned()
}

/// P: the header of a block the node holds, as the records hold it, from
/// the bytes the block came as: `header_without_auth_code` of the header
/// as it lies in them, not of the header packed again.
pub fn light_header_of(block: &super::StoredBlock) -> Result<Vec<u8>> {
    psibase::packed_signed_block_header_bytes(&block.packed)
        .and_then(psibase::header_without_auth_code)
        .map(|bytes| bytes.into_owned())
        .map_err(|e| not_the_bytes_received(block, e))
}

/// L2: where the bytes a block is held as do not give its header, nothing
/// is packed in their place. (After L3 at insert this does not happen: a
/// block is held only as bytes that were read as exactly a signed block.)
fn not_the_bytes_received(block: &super::StoredBlock, e: psibase::PackedHeaderError) -> Error {
    Error::msg(format!(
        "block {}: the bytes this node holds for it do not give its header ({}); a header is not packed again in their place",
        block.block.block.header.blockNum, e.0
    ))
}

/// P: the id of a block the node holds, of the bytes it came as.
pub fn block_info_of(block: &super::StoredBlock) -> Result<BlockInfo> {
    let id = psibase::packed_signed_block_header_bytes(&block.packed)
        .and_then(psibase::packed_header_block_id)
        .map_err(|e| not_the_bytes_received(block, e))?;
    Ok(BlockInfo {
        blockId: id,
        header: block.block.block.header.clone(),
    })
}

impl ForkDb {
    /// [`light_header_of`] the block of a state, where the fork database
    /// holds the block; of the header packed otherwise (a state made
    /// from a snapshot or by this node).
    pub(super) fn light_header_of_state(&self, state: &BlockHeaderState) -> Result<Vec<u8>> {
        match self.blocks.get(state.block_id()) {
            Some(block) => light_header_of(block),
            None => Ok(light_header_bytes(&state.info.header)),
        }
    }
}

/// The header and id of a header a record holds.
pub fn read_light_header(bytes: &[u8]) -> Result<BlockInfo> {
    // L1 and P: the id is the hash of the bytes the record holds.
    let info = BlockInfo::from_packed(bytes)
        .map_err(|e| Error::msg(format!("header of a light record: {}", e.0)))?;
    check(
        info.header.authCode.is_none(),
        "a header of a light record has authCode",
    )?;
    Ok(info)
}

/// What a [`ProducerChangeRecord`] must be whatever chain it is of: what a
/// reader can check without knowing any producer. The signatures are not
/// checked here; before a record is written they are, by the light check.
pub fn check_producer_change_shape(record: &ProducerChangeRecord) -> Result<()> {
    let start = read_light_header(&record.startHeader)?;
    let commit = read_light_header(&record.commitHeader)?;
    let end = read_light_header(&record.endHeader)?;
    let mode = Some(start.header.deploymentRoot.is_some());
    check_deployment_mode(mode, &commit.header)?;
    check_deployment_mode(mode, &end.header)?;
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
        check(
            record.commitHeader == record.startHeader,
            "two headers of one block differ",
        )?;
    }
    if record.commit == record.end {
        check(
            record.commitHeader == record.endHeader,
            "two headers of one block differ",
        )?;
    }
    match record.proofKind {
        ProducerChangeRecord::END_SIGNATURE => {}
        ProducerChangeRecord::BLOCK_CONFIRM => check(
            confirm_block_num(&record.proof) == Some(record.commit),
            "the BlockConfirm of a producer change is not of its commit block",
        )?,
        _ => return Err(Error::msg("unknown proof kind in a producer change record")),
    }
    if let Some(finality) = &record.finality {
        check(
            finality.blockNum >= record.end
                && finality.blockNum - record.end <= MAX_FINALITY_DISTANCE
                && finality.headers.len() == (finality.blockNum - record.end) as usize,
            "the finality part of a producer change record does not hold the headers from its end to its block",
        )?;
        let mut previous = end;
        for bytes in &finality.headers {
            let next = read_light_header(bytes)?;
            check_deployment_mode(mode, &next.header)?;
            check(
                next.header.blockNum == previous.header.blockNum + 1 && next.header.previous == previous.blockId,
                "the headers of the finality part of a producer change record are not a chain from its end",
            )?;
            previous = next;
        }
        check(
            confirm_block_num(&finality.confirm) == Some(finality.blockNum),
            "the BlockConfirm of the finality part of a producer change record is not of its block",
        )?;
    }
    Ok(())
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
    /// Rows of the node's own database (`nativeSubjective`) that the
    /// headers gave, in order: the `ConsensusChangeRow` of each change
    /// that was verified, and the `BlockDataRow` of each header that came
    /// with consensus data (its key is the key of that header's block).
    /// Nothing of them is in the store until what the headers lead to is
    /// verified ([`ForkDb::write_pending_own_rows`]): a transfer that is
    /// refused leaves no row.
    pub own_rows: Vec<(Vec<u8>, Vec<u8>)>,
}

impl PendingLightRecords {
    /// The bytes held for the headers pushed so far (what the tests of
    /// the bound on a validator read).
    pub fn held_bytes(&self) -> usize {
        self.first_block.as_ref().map_or(0, Vec::len)
            + self
                .confirms
                .iter()
                .map(|(_, bytes)| bytes.len())
                .sum::<usize>()
            + self.headers.values().map(Vec::len).sum::<usize>()
            + self
                .own_rows
                .iter()
                .map(|(key, value)| key.len() + value.len())
                .sum::<usize>()
    }
}

impl ForkDb {
    /// The light check a producer change record is passed through before
    /// it is written. Without one no such record is written (a fork
    /// database that a test runs without the consensus code).
    pub fn set_light_verify(&mut self, verify: LightVerifyFn) {
        self.light_verify = Some(verify);
    }

    /// The check a `BlockConfirm` is passed through before it becomes the
    /// `finality` part of a producer change record. Without one no record
    /// gets that part.
    pub fn set_confirm_verify(&mut self, verify: ConfirmVerifyFn) {
        self.confirm_verify = Some(verify);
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
        Ok(self.system_context.shared_database.kv_get_subjective(
            &self.writer,
            db,
            &psio::to_key(&num),
        )?)
    }

    /// Every row of a record database, in order of block number.
    pub fn light_records(&self, db: DbId) -> Result<Vec<(BlockNum, Vec<u8>)>> {
        let mut rows = Vec::new();
        self.system_context.shared_database.kv_scan_subjective(
            &self.writer,
            db,
            &[],
            |key, value| {
                if let Ok(key) = <[u8; 4]>::try_from(key) {
                    rows.push((BlockNum::from_be_bytes(key), value.to_vec()));
                }
            },
        )?;
        Ok(rows)
    }

    fn put_light_record(&self, db: DbId, num: BlockNum, value: &[u8]) -> Result<()> {
        Ok(self.system_context.shared_database.kv_put_subjective(
            &self.writer,
            db,
            &psio::to_key(&num),
            value,
        )?)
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
            self.put_light_record(DbId::FirstBlock, num, &self.light_header_of_state(state)?)?;
        }
        let mut own_confirm = None;
        if state.producers.algorithm == ConsensusAlgorithm::Bft {
            // A confirm is taken only from a row that is settled
            // (`ForkDb::settle_block_data`, called for this block before
            // this): data this node verified in this run, or a row that
            // passed the check. A row that did not is gone; one the node
            // could not check is left out, and gives the record its
            // confirm when it has passed (`settle_block_data_left`).
            let settled = self.verified_block_data.contains(&id);
            if let Some(confirm) = self.get_block_data(&id)?.filter(|_| settled) {
                // (The row of a block that ends a producer change can hold
                // the confirm that block carried, of an earlier block.)
                if confirm_block_num(&confirm) == Some(num) {
                    self.put_light_record(DbId::BlockConfirm, num, &confirm)?;
                    own_confirm = Some(confirm);
                }
            }
        }
        // A change that ended before this block and has no `finality`
        // part yet gets it from this block's confirm. (Before the record
        // of a change this block ends is written: this block is still
        // under the producers the earlier change brought in.)
        let mut earlier = Ok(());
        if let Some(confirm) = &own_confirm {
            earlier = self.record_finality(state, confirm);
        }
        // (rule L1 of delta-set-attestation.md)
        let reveals = self.record_delta_reveal(state, own_confirm.as_deref());
        if earlier.is_ok() {
            earlier = reveals;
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
            // From the next block on the producers are this change's: no
            // later confirm is by the set an earlier change brought in.
            let waiting = self.awaiting_finality()?;
            waiting.clear();
            waiting.insert(record.end, record.start);
            if let Some(confirm) = &own_confirm {
                self.record_finality(state, confirm)?;
            }
        }
        earlier
    }

    /// The revealing blocks from `from` on whose record has no proof.
    fn awaiting_reveal(&mut self, from: BlockNum) -> Result<&mut BTreeSet<BlockNum>> {
        if self.awaiting_reveal.is_none() {
            let mut waiting = BTreeSet::new();
            let mut at = from;
            while let Some(num) = self.next_light_record(DbId::DeltaReveal, at)? {
                let unproven = self
                    .light_record(DbId::DeltaReveal, num)?
                    .and_then(|bytes| psio::from_pssz::<DeltaRevealRecord>(&bytes).ok())
                    .is_some_and(|record| record.proofKind == DeltaRevealRecord::NONE);
                if unproven {
                    waiting.insert(num);
                }
                at = num + 1;
            }
            self.awaiting_reveal = Some(waiting);
        }
        Ok(self.awaiting_reveal.as_mut().expect("set above"))
    }

    /// Rule L1 (`doc/consensus/delta-set-attestation.md`): the block of
    /// `state` is irreversible. If its header reveals a delta set it gets
    /// a record; and every revealing block that has no proof yet gets
    /// this block's, if this block proves it: no change of the producers
    /// is pending from the revealing block to this one, and the node
    /// holds a `BlockConfirm` of this block that passes the check (BFT;
    /// `own_confirm`), or this block's header commits the revealing block
    /// (CFT: the proof is this block's signature).
    fn record_delta_reveal(
        &mut self,
        state: &BlockHeaderState,
        own_confirm: Option<&[u8]>,
    ) -> Result<()> {
        let num = state.block_num();
        // (key 0 is not a record: `psinode::delta_proof::inherited_key`)
        let from = num.saturating_sub(MAX_FINALITY_DISTANCE).max(1);
        if let Some(set) = &state.info.header.deltaSet {
            let record = DeltaRevealRecord {
                reveal: num,
                through: set.through,
                id: set.id,
                headers: Vec::new(),
                proofKind: DeltaRevealRecord::NONE,
                proof: Vec::new(),
            };
            self.put_light_record(DbId::DeltaReveal, num, &psio::to_pssz(&record))?;
            self.awaiting_reveal(from)?.insert(num);
        }
        let due: Vec<BlockNum> = self.awaiting_reveal(from)?.iter().copied().collect();
        let mut result = Ok(());
        for reveal in due {
            if reveal > num {
                continue;
            }
            if num - reveal > MAX_FINALITY_DISTANCE {
                // (a reveal inside a change of the producers, or a node
                // that never held a confirm: no proof is kept for it)
                self.awaiting_reveal(from)?.remove(&reveal);
                continue;
            }
            match self.delta_reveal_proof(reveal, state, own_confirm) {
                Ok(Some(record)) => {
                    self.put_light_record(DbId::DeltaReveal, reveal, &psio::to_pssz(&record))?;
                    self.awaiting_reveal(from)?.remove(&reveal);
                    self.delta_reveals_recorded += 1;
                }
                Ok(None) => {}
                Err(e) => result = Err(e),
            }
        }
        result
    }

    /// The record of the revealing block `reveal` with the proof the
    /// irreversible block of `state` gives, if it gives one.
    fn delta_reveal_proof(
        &self,
        reveal: BlockNum,
        state: &BlockHeaderState,
        own_confirm: Option<&[u8]>,
    ) -> Result<Option<DeltaRevealRecord>> {
        let num = state.block_num();
        if state.next_producers.is_some() {
            return Ok(None);
        }
        let Some(bytes) = self.light_record(DbId::DeltaReveal, reveal)? else {
            return Ok(None);
        };
        let mut record: DeltaRevealRecord =
            psio::from_pssz(&bytes).map_err(|e| Error::msg(format!("DeltaRevealRecord: {e}")))?;
        if record.proofKind != DeltaRevealRecord::NONE {
            return Ok(None);
        }
        let mut headers = Vec::new();
        let mut previous: Option<Checksum256> = None;
        for between in reveal..=num {
            let (header, id, bytes) = if between == num {
                (
                    state.info.header.clone(),
                    state.info.blockId,
                    self.light_header_of_state(state)?,
                )
            } else {
                match self.get_block_by_num(between)? {
                    Some(block) => (
                        block.block.block.header.clone(),
                        block_info_of(&block)?.blockId,
                        light_header_of(&block)?,
                    ),
                    None => return Ok(None),
                }
            };
            // (a change of the producers between the two: no proof)
            if header.consensusState != state.info.header.consensusState
                || previous.is_some_and(|id| id != header.previous)
            {
                return Ok(None);
            }
            previous = Some(id);
            headers.push(bytes);
        }
        match state.producers.algorithm {
            ConsensusAlgorithm::Bft => {
                let (Some(confirm), Some(verify)) = (own_confirm, self.confirm_verify) else {
                    return Ok(None);
                };
                verify(self, state, confirm)?;
                record.proofKind = DeltaRevealRecord::BLOCK_CONFIRM;
                record.proof = confirm.to_vec();
            }
            ConsensusAlgorithm::Cft => {
                if state.info.header.commitNum < reveal {
                    return Ok(None);
                }
                let Some(block) = self.get(state.block_id())? else {
                    return Ok(None);
                };
                record.proofKind = DeltaRevealRecord::END_SIGNATURE;
                record.proof = block.block.signature.clone();
            }
        }
        record.headers = headers;
        Ok(Some(record))
    }

    /// The changes whose record has no `finality` part: end block ->
    /// start block. Read once, then kept up to date.
    fn awaiting_finality(&mut self) -> Result<&mut BTreeMap<BlockNum, BlockNum>> {
        if self.awaiting_finality.is_none() {
            let mut waiting = BTreeMap::new();
            // Only the newest change can still get the part.
            if let Some((_, value)) = self.light_records(DbId::ProducerChange)?.pop() {
                let record: ProducerChangeRecord = psio::from_pssz(&value)
                    .map_err(|e| Error::msg(format!("ProducerChangeRecord: {e}")))?;
                if record.finality.is_none() {
                    waiting.insert(record.end, record.start);
                }
            }
            self.awaiting_finality = Some(waiting);
        }
        Ok(self.awaiting_finality.as_mut().expect("set above"))
    }

    /// `confirm` is the `BlockConfirm` the node holds of the irreversible
    /// block of `state`: a producer change that ended at or before that
    /// block and whose record has no `finality` part gets it, once. The
    /// confirm is checked against the producers of `state` first; one that
    /// fails leaves the record as it is.
    fn record_finality(&mut self, state: &BlockHeaderState, confirm: &[u8]) -> Result<()> {
        let num = state.block_num();
        let due: Vec<(BlockNum, BlockNum)> = self
            .awaiting_finality()?
            .range(..=num)
            .map(|(end, start)| (*end, *start))
            .collect();
        let mut result = Ok(());
        for (end, start) in due {
            // The first confirm at or after the end that passes the check.
            self.awaiting_finality()?.remove(&end);
            match self.with_finality(start, end, state, confirm) {
                Ok(Some(record)) => {
                    self.put_light_record(DbId::ProducerChange, start, &psio::to_pssz(&record))?;
                    // Kept for good, as the confirm of `commit` is.
                    self.put_light_record(DbId::BlockConfirm, num, confirm)?;
                    if let Some(kept) = &mut self.change_commits {
                        kept.insert(num);
                    }
                    self.producer_change_finalities_recorded += 1;
                }
                Ok(None) => {}
                Err(e) => {
                    // Not this confirm; a later one may do.
                    self.awaiting_finality()?.insert(end, start);
                    result = Err(e);
                }
            }
        }
        result
    }

    /// The record of the change `start..end` with its `finality` part made
    /// of the confirm of the block of `state`. `None`: the record has the
    /// part, the block is too far from the end, or the node does not have
    /// the headers in between (it joined from a snapshot after the end).
    fn with_finality(
        &self,
        start: BlockNum,
        end: BlockNum,
        state: &BlockHeaderState,
        confirm: &[u8],
    ) -> Result<Option<ProducerChangeRecord>> {
        let num = state.block_num();
        let Some(verify) = self.confirm_verify else {
            return Ok(None);
        };
        let Some(bytes) = self.light_record(DbId::ProducerChange, start)? else {
            return Ok(None);
        };
        let mut record: ProducerChangeRecord = psio::from_pssz(&bytes)
            .map_err(|e| Error::msg(format!("ProducerChangeRecord: {e}")))?;
        if record.finality.is_some()
            || record.end != end
            || num < end
            || num - end > MAX_FINALITY_DISTANCE
        {
            return Ok(None);
        }
        let mut headers = Vec::new();
        for between in end + 1..=num {
            if between == num {
                headers.push(self.light_header_of_state(state)?);
            } else {
                match self.get_block_by_num(between)? {
                    Some(block) => headers.push(light_header_of(&block)?),
                    None => return Ok(None),
                }
            }
        }
        verify(self, state, confirm)?;
        record.finality = Some(ProducerChangeFinality {
            blockNum: num,
            headers,
            confirm: confirm.to_vec(),
        });
        // (That the headers are a chain from the end to this block.)
        check_producer_change_shape(&record)?;
        if let Some(last) = record.finality.as_ref().and_then(|f| f.headers.last()) {
            check(
                read_light_header(last)?.blockId == *state.block_id(),
                "the headers after the end of a producer change do not lead to the confirmed block",
            )?;
        } else {
            check(
                read_light_header(&record.endHeader)?.blockId == *state.block_id(),
                "the end of a producer change is not the confirmed block",
            )?;
        }
        Ok(Some(record))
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
        self.put_light_record(DbId::BlockConfirm, num, confirm)?;
        // (A block whose state the node has let go gives no `finality`
        // part: there is nothing to check its confirm against.)
        if let Some(state) = self.states.get(id).cloned() {
            if state.producers.algorithm == ConsensusAlgorithm::Bft {
                self.record_finality(&state, confirm)?;
            }
        }
        Ok(())
    }

    /// The record of the producer change that `state`, an irreversible
    /// block of this node's chain, ends: built from the node's own headers
    /// and passed through the light check.
    fn producer_change_record(
        &self,
        state: &BlockHeaderState,
        verify: LightVerifyFn,
    ) -> Result<ProducerChangeRecord> {
        let start = state.next_producers_block_num;
        let end = state.block_num();
        let missing = |num: BlockNum| {
            Error::msg(format!(
                "producer change {start}..{end}: block {num} is missing"
            ))
        };
        let end_block = self.get(state.block_id())?.ok_or_else(|| missing(end))?;
        // (P: the headers of the record are of the bytes the blocks came as)
        let start_bytes = if start == end {
            self.light_header_of_state(state)?
        } else {
            light_header_of(
                &self
                    .get_block_by_num(start)?
                    .ok_or_else(|| missing(start))?,
            )?
        };
        let revision = state
            .revision
            .clone()
            .ok_or_else(|| Error::msg("the state of the block is not known"))?;
        let xid_of = |num: BlockNum| -> Result<Xid> {
            Ok(Xid {
                id: if num == end {
                    *state.block_id()
                } else {
                    self.get_block_id(num)?
                },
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
                last_header: None,
                deployment_mode: Some(state.info.header.deploymentRoot.is_some()),
                bytes_since_verified: 0,
            })
        };
        let signed = |aux: Option<Vec<u8>>| SignedBlock {
            block: Block::header_only(state.info.header.clone()),
            signature: end_block.block.signature.clone(),
            auxConsensusData: aux,
        };
        let (commit, proof_kind, proof) = match state.producers.algorithm {
            ConsensusAlgorithm::Cft => {
                let commit = verify(self, &light_state(None)?, &state.info, &signed(None))?;
                (
                    commit,
                    ProducerChangeRecord::END_SIGNATURE,
                    end_block.block.signature.clone(),
                )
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
                    match verify(
                        self,
                        &light_state(Some(of))?,
                        &state.info,
                        &signed(Some(aux.clone())),
                    ) {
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
        let commit_bytes = if commit == end {
            self.light_header_of_state(state)?
        } else if commit == start {
            start_bytes.clone()
        } else {
            light_header_of(
                &self
                    .get_block_by_num(commit)?
                    .ok_or_else(|| missing(commit))?,
            )?
        };
        let record = ProducerChangeRecord {
            start,
            commit,
            end,
            startHeader: start_bytes,
            commitHeader: commit_bytes,
            endHeader: self.light_header_of_state(state)?,
            proofKind: proof_kind,
            proof,
            finality: None,
        };
        check_producer_change_shape(&record)?;
        Ok(record)
    }

    /// The records a light validator derived, written when the snapshot its
    /// headers led to has been verified ([`ForkDb::apply_snapshot`]).
    /// Writes [`PendingLightRecords::own_rows`]: called when the snapshot
    /// the headers came with is verified (`apply_snapshot`), or the proof
    /// they are a part of (psinode `delta_proof::verify`).
    pub fn write_pending_own_rows(&self, records: &PendingLightRecords) -> Result<()> {
        for (key, value) in &records.own_rows {
            self.system_context.shared_database.kv_put_subjective(
                &self.writer,
                DbId::NativeSubjective,
                key,
                value,
            )?;
        }
        Ok(())
    }

    pub(super) fn write_pending_light_records(
        &mut self,
        records: &PendingLightRecords,
    ) -> Result<()> {
        self.write_pending_own_rows(records)?;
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
        self.awaiting_finality = None;
        self.awaiting_reveal = None;
        self.confirm_prune_from = 0;
        Ok(())
    }

    /// The time a block of this node's chain was made, if the node has its
    /// header.
    fn block_time_micros(&self, num: BlockNum) -> Result<Option<i64>> {
        if let Some(state) = self
            .by_blocknum_index
            .get(&num)
            .and_then(|id| self.states.get(id))
        {
            return Ok(Some(crate::block_context::block_micros(
                state.info.header.time,
            )));
        }
        let Some(revision) = self.head_state().revision.clone() else {
            return Ok(None);
        };
        let db = Database::new(self.system_context.shared_database.clone(), revision);
        let _session = db.start_read()?;
        // The row is a stored block: its header is read, nothing inflated.
        Ok(db
            .get_block_header(num)?
            .map(|header| crate::block_context::block_micros(header.time)))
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
                if let Some(finality) = &record.finality {
                    kept.insert(finality.blockNum);
                }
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
        let cutoff = crate::block_context::block_micros(newest.info.header.time)
            .saturating_sub(i64::try_from(retention.as_micros()).unwrap_or(i64::MAX));
        // (A change that `newest` itself ends has its record by now.)
        let pending_from = (newest.next_producers.is_some() && !newest.ends_joint_consensus())
            .then_some(newest.next_producers_block_num);
        let mut removed = 0;
        for _ in 0..PRUNE_BATCH {
            let Some(num) = self.next_light_record(DbId::BlockConfirm, self.confirm_prune_from)?
            else {
                break;
            };
            if num >= newest.block_num() || pending_from.is_some_and(|from| num >= from) {
                break;
            }
            if self
                .block_time_micros(num)?
                .is_some_and(|time| time >= cutoff)
            {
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

#[cfg(test)]
mod held_bytes {
    use super::*;
    use std::rc::Rc;

    /// L2: the header and the id of a block the node holds are of the
    /// bytes it holds it as. Where those bytes do not give a header there
    /// is an error, and no header packed in their place.
    #[test]
    fn a_header_is_not_packed_again_where_the_held_bytes_are_refused() {
        let mut signed = psibase::SignedBlock::default();
        signed.block.header.blockNum = 9;
        let packed = psio::to_pssz(&signed);
        let held = |packed: Vec<u8>| crate::fork_db::StoredBlock {
            packed: Rc::new(packed),
            block: Rc::new(signed.clone()),
            body_checked: false,
        };
        let good = held(packed.clone());
        assert_eq!(
            light_header_of(&good).unwrap(),
            light_header_bytes(&signed.block.header)
        );
        assert_eq!(
            block_info_of(&good).unwrap().blockId,
            psibase::block_id(&signed.block.header)
        );
        for bad in [Vec::new(), packed[..40].to_vec()] {
            let bad = held(bad);
            let refused = light_header_of(&bad)
                .expect_err("not a header packed again")
                .to_string();
            assert!(
                refused
                    .contains("block 9: the bytes this node holds for it do not give its header"),
                "{refused}"
            );
            assert!(block_info_of(&bad).is_err());
        }
    }
}
