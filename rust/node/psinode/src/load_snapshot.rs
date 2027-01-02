//! Loading a snapshot file into a node database: the port of
//! `programs/snapshot/load-snapshot.cpp` and `LightValidator.hpp` (plan
//! T26).
//!
//! In the C++ these are a wasm program that `psitest` runs (`psibase
//! load-snapshot DATABASE SNAPSHOT-FILE`). `psitest` is not ported, so this
//! is native code against the node's database layer, offered as the binary
//! `psinoder-load-snapshot` (`src/bin/`). It does what the C++ program
//! does, in its order, and refuses a file with the C++ program's words:
//! every message a refusal can end with is a line the C++ writes to stderr
//! or the text of the `check` that aborts it.
//!
//! What is verified before anything is kept (nothing is written to the
//! store unless every step passes):
//!
//! 1. the header (magic, version) and the order and kind of the databases;
//! 2. the `KvMerkle` roots of the `service` and `native` rows read against
//!    the `StateChecksum` of the footer ("Snapshot checksum failed");
//!    and the rows of the write-only database (1), which are under no
//!    root, against the `service` rows: each is the bytes of a chunk the
//!    state names in the file store's replicated tier, of the length the
//!    state gives and with the hash that names them, the keys ascend, and
//!    every such chunk came ([`NOT_A_NAMED_CHUNK`], "the snapshot's bytes
//!    for chunk ... are not that chunk's", "the snapshot leaves out the
//!    bytes of ..."; `psinode-native/src/fork_db_snapshot.rs` has the
//!    rule, and the store's own format has what a chunk's rows are). A
//!    file of a state that names such chunks and does not hold their
//!    bytes is refused: a chain started from it could not serve its
//!    pages (gofractally/psibase#3522). This is not of the C++ program
//!    yet, which refuses a file with any row of 1;
//! 3. the chain: an existing database must be of the same chain; a new one
//!    needs the block log to start at the chain id's block;
//! 4. the state against its own head (`verifyState`): the head's id is the
//!    id of its header, `sha256(consensus)` is the header's
//!    `consensusState`, the verify services in the state are the ones the
//!    consensus names; and the two rows of limits of the state, those for
//!    services and those for proofs, with the limits for proofs its
//!    consensus announces, in office and pending, are limits a block
//!    could have written ([`LIMITS_NO_BLOCK_WROTE`]; this last is not of
//!    the C++ program);
//! 5. the producer set chain (`verifyHeaders`, `LightValidator::push`):
//!    every block of the block log below the head, in order; each consensus
//!    change must be announced by a header whose `consensusState` matches,
//!    and ended by a header that proves the announcing block irreversible
//!    under the *old* producers (CFT: the block signature; BFT: a
//!    `BlockConfirm` of both sets). The producers this arrives at must be
//!    the state's ("Verification of current producers failed");
//! 6. the signatures of the footer over the checksum, by the verify
//!    services the header chain established; a weak threshold of the
//!    current producers.
//!
//! Then the `SnapshotRow` (so the node can serve and re-create the
//! snapshot), the `LogTruncateRow`, the `ConsensusChangeRow`s and, in joint
//! consensus, `prevAuthServices` are written, and the state becomes the
//! head revision, stored under the head's block id.

use psibase as nt;
use psibase::snapshot::{SnapshotFooter, SnapshotHeader, StateSignatureInfo, SNAPSHOT_FOOTER_ID};
use psibase::{
    AccountNumber, Block, BlockHeader, BlockHeaderAuthAccount, BlockHeaderCode, BlockInfo,
    BlockNum, BlockSignatureInfo, Checksum256, Claim, CodeRow, Consensus, ConsensusChangeRow,
    ConsensusData, DbId, JointConsensus, KvMerkle, Producer, SignedBlock, StateChecksum,
    StateSignature, StatusRow,
};
use psinode_native::db::{ConstRevisionPtr, Database, SubjectiveWrite};
use psinode_native::header_validation::{copy_services, update_services};
use psinode_native::prover::Prover;
use psinode_native::system_context::SystemContext;
use psinode_native::verify_prover::{ListedState, VerifyProver};
use psinode_net::BlockConfirm;
use std::collections::BTreeMap;
use std::io::Read;
use std::rc::Rc;

/// Why a file was refused: the C++ program's last line on stderr, or the
/// text of the `check` that aborted it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Refused {}

type Result<T> = std::result::Result<T, Refused>;

fn refuse<T>(text: impl Into<String>) -> Result<T> {
    Err(Refused(text.into()))
}

fn check(condition: bool, text: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        refuse(text)
    }
}

fn native<T, E: std::fmt::Display>(result: std::result::Result<T, E>) -> Result<T> {
    result.map_err(|e| Refused(e.to_string()))
}

/// What a load did.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub chain_id: Checksum256,
    pub head: BlockInfo,
    pub log_start: BlockNum,
    /// Rows written per database number (the footer is not written).
    pub rows: BTreeMap<u32, u64>,
    /// Of the rows of the write-only database (1), the bytes of the file
    /// store's replicated chunks: the bytes of their values, and how long
    /// it took to hold them to the state (a lookup of each chunk's row,
    /// one sha-256 over its bytes, and the count at the end).
    pub write_only_bytes: u64,
    pub write_only_check: std::time::Duration,
}

fn to_hex_upper(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

impl Loaded {
    /// What the load took of the write-only database: a line of this
    /// program's own (the C++ program takes no such row).
    pub fn write_only_line(&self) -> String {
        format!(
            "Of the write-only database: the bytes of {} replicated chunks of the file store, {} bytes, held to the state in {} ms",
            self.rows.get(&(DbId::WriteOnly as u32)).copied().unwrap_or(0),
            self.write_only_bytes,
            self.write_only_check.as_millis()
        )
    }

    /// The C++ program's last lines.
    pub fn summary(&self) -> String {
        format!(
            "Snapshot successfully loaded\nChain: {}\nHead: {}",
            to_hex_upper(&self.chain_id[..]),
            to_hex_upper(&self.head.blockId[..])
        )
    }
}

fn producers_of(consensus: &Consensus) -> &Vec<Producer> {
    match &consensus.data {
        ConsensusData::CftConsensus(c) => &c.producers,
        ConsensusData::BftConsensus(c) => &c.producers,
    }
}

fn strong_threshold(consensus: &Consensus) -> usize {
    match &consensus.data {
        ConsensusData::CftConsensus(c) => c.producers.len() / 2 + 1,
        ConsensusData::BftConsensus(c) => c.producers.len() * 2 / 3 + 1,
    }
}

/// C++ `snapshot::signatureThreshold` (`psibase/SnapshotThreshold.hpp`):
/// how many distinct current producers must have signed the state
/// checksum, enough that one of them is honest. For BFT `(n + 2) / 3`, the
/// number the node asks for (`ProducerSet::weak_threshold`) and
/// `create-snapshot` writes for. (Both loaders asked for `n / 3 + 1`, one
/// more when `n` is a multiple of 3: gofractally/psibase#2424.)
/// `doc/consensus/vectors/snapshot-signature-threshold.json` pins it.
pub fn weak_threshold(consensus: &Consensus) -> usize {
    match &consensus.data {
        ConsensusData::CftConsensus(_) => 1,
        ConsensusData::BftConsensus(c) => (c.producers.len() + 2) / 3,
    }
}

/// The producers of `consensus` that `signatures` are of, each once: a
/// signature counts for the producer whose name and claim it carries.
/// What the threshold of a snapshot's signatures is a number of, for
/// whoever loads a snapshot and for whoever makes one (a node's row
/// holds the signatures as they came, and a producer's can be there
/// twice).
pub fn producer_signers<'a>(
    consensus: &Consensus,
    signatures: impl IntoIterator<Item = &'a StateSignature>,
) -> Vec<Producer> {
    let mut signers: Vec<Producer> = signatures
        .into_iter()
        .filter(|sig| is_producer(consensus, sig))
        .map(|sig| Producer {
            name: sig.account,
            auth: sig.claim.clone(),
            finality: None,
        })
        .collect();
    signers.sort_by(|a, b| {
        (a.name, a.auth.verifier, &a.auth.rawData).cmp(&(b.name, b.auth.verifier, &b.auth.rawData))
    });
    signers.dedup();
    signers
}

fn is_producer(consensus: &Consensus, sig: &StateSignature) -> bool {
    producers_of(consensus)
        .iter()
        .any(|prod| prod.name == sig.account && prod.auth == sig.claim)
}

fn consensus_state_hash(state: &JointConsensus) -> Checksum256 {
    psibase::sha256(&psio::to_pssz(state))
}

/// C++ `LightValidator` (`programs/snapshot/LightValidator.hpp`): follows
/// the producer sets through headers, keeping the verify services in a
/// database of its own (C++ a temporary chain; here a revision that is
/// never stored). It keeps THE LIST THAT STATE WAS MADE FROM beside it, as
/// a block's auth state does: a signature is checked on the two as one
/// value, the list asked before the state (doc/consensus/claims-build.md,
/// 5.3).
#[derive(Clone)]
struct LightValidator<'a> {
    system_context: &'a Rc<SystemContext>,
    state: JointConsensus,
    pending_code: Vec<BlockHeaderCode>,
    state_hash: Checksum256,
    current: BlockHeader,
    pending_blocks: Vec<(BlockNum, Checksum256)>,
    auth_services: ListedState,
}

impl<'a> LightValidator<'a> {
    /// `src`: the database being loaded into, before it is cleared.
    fn new(
        system_context: &'a Rc<SystemContext>,
        src: &Database,
        status: &Option<StatusRow>,
    ) -> Result<LightValidator<'a>> {
        let mut this = LightValidator {
            system_context,
            state: JointConsensus::default(),
            pending_code: Vec::new(),
            // (C++: not initialized when there is no status row; the first
            // header of a chain announces a consensus, which sets it. Here
            // it is the hash of the state it stands for.)
            state_hash: consensus_state_hash(&JointConsensus::default()),
            current: BlockHeader::default(),
            pending_blocks: Vec::new(),
            auth_services: ListedState::new(system_context.shared_database.empty_revision(), &[]),
        };
        if let Some(status) = status {
            this.state = status.consensus.clone();
            this.state_hash = consensus_state_hash(&this.state);
            let consensus = match &this.state.next {
                Some(next) => &next.consensus,
                None => &status.consensus.current,
            };
            let Some(head) = &status.head else {
                return refuse("Missing head");
            };
            this.current = head.header.clone();
            let dest = Database::new(
                system_context.shared_database.clone(),
                this.auth_services.revision.clone(),
            );
            let _session =
                native(dest.start_write(system_context.shared_database.create_writer()))?;
            native(copy_services(
                &dest,
                src,
                &consensus.services,
                &consensus.wasmConfig,
            ))?;
            this.auth_services =
                ListedState::new(native(dest.get_modified_revision())?, &consensus.services);
        }
        Ok(this)
    }

    /// Requires up to three blocks for each consensus change:
    /// - The block that starts joint consensus
    /// - The block in joint consensus that is made irreversible
    /// - The block that ends joint consensus
    ///
    /// Note that all these blocks are required, but they are
    /// not necessarily distinct.
    fn push(&mut self, block: &SignedBlock) -> Result<Option<ConsensusChangeRow>> {
        let header = &block.block.header;
        check(
            header.blockNum > self.current.blockNum,
            "Blocks must be added in order",
        )?;
        if let Some(new_consensus) = &header.newConsensus {
            check(
                self.state.next.is_none(),
                psinode_native::header_validation::CHANGE_PENDING,
            )?;
            native(psinode_native::header_validation::check_consensus_change(
                &self.state.current,
                new_consensus,
            ))?;
            self.state.next = Some(nt::PendingConsensus {
                consensus: new_consensus.clone(),
                blockNum: header.blockNum,
            });
            self.state_hash = consensus_state_hash(&self.state);
            if let Some(auth_code) = &header.authCode {
                self.pending_code = auth_code.clone();
            }
        }
        check(
            self.state_hash == header.consensusState,
            "consensus state does not match",
        )?;
        if self.state.next.is_some() {
            self.pending_blocks
                .push((header.blockNum, BlockInfo::new(header.clone()).blockId));
        }
        if let Some(start) = self.state.next.as_ref().map(|next| next.blockNum) {
            if header.commitNum >= start {
                let commit = self.verify_irreversible(block)?;
                if let Some(next) = self.state.next.take() {
                    self.state.current = next.consensus;
                }
                self.state_hash = consensus_state_hash(&self.state);
                self.pending_blocks.clear();
                return Ok(Some(ConsensusChangeRow {
                    start,
                    commit,
                    end: header.blockNum,
                }));
            }
        }
        Ok(None)
    }

    /// Whether the consensus data of `block` passes the check the data of
    /// the end of a change gets, while a change is pending: under BFT, a
    /// `BlockConfirm` of one of the blocks of the change by the producers
    /// before and the producers after. Changes nothing of the validator
    /// (the check runs on a copy: verifying the producers after loads
    /// their verify services).
    fn data_holds(&self, block: &SignedBlock) -> bool {
        matches!(self.state.current.data, ConsensusData::BftConsensus(_))
            && self.state.next.is_some()
            && block.auxConsensusData.is_some()
            && self.clone().verify_irreversible(block).is_ok()
    }

    fn get_producer_key(producers: &[Producer], prod: AccountNumber) -> Result<Claim> {
        if producers.is_empty() {
            return Ok(Claim::default());
        }
        for producer in producers {
            if producer.name == prod {
                return Ok(producer.auth.clone());
            }
        }
        refuse(format!("{prod} is not an active producer"))
    }

    fn verify_irreversible(&mut self, block: &SignedBlock) -> Result<BlockNum> {
        let header = &block.block.header;
        match self.state.current.data.clone() {
            ConsensusData::CftConsensus(consensus) => {
                let info = BlockSignatureInfo::new(&BlockInfo::new(header.clone()).blockId);
                let key = Self::get_producer_key(&consensus.producers, header.producer)?;
                self.verify_signature(&info.data, &key, &block.signature)?;
                self.update_verify_state()?;
                Ok(header.commitNum)
            }
            ConsensusData::BftConsensus(consensus) => {
                let Some(aux) = &block.auxConsensusData else {
                    return refuse("BFT requires auxConsensusData to prove irreversibility");
                };
                let confirms: BlockConfirm =
                    psibase::exact_pssz(aux).map_err(|e| Refused(format!("BlockConfirm: {e}")))?;
                // (the range a block's data is held to as it arrives:
                // `validate_aux_consensus_data`)
                check(
                    confirms.blockNum >= header.commitNum && confirms.blockNum <= header.blockNum,
                    "blockNum out of range",
                )?;
                let block_id = self.get_block_id(confirms.blockNum)?;
                check(
                    confirms.commits.len() >= strong_threshold(&self.state.current),
                    "Not enough confirmations",
                )?;
                // verify old producers
                let mut prev_account = AccountNumber::default();
                for msg in &confirms.commits {
                    check(
                        prev_account < msg.producer,
                        "Confirmations must be ordered by producer",
                    )?;
                    let key = Self::get_producer_key(&consensus.producers, msg.producer)?;
                    let data = psinode_net::commit_signed_bytes(&block_id, msg.producer, &key);
                    self.verify_signature(&data, &key, &msg.signature)?;
                    prev_account = msg.producer;
                }
                self.update_verify_state()?;
                // verify new producers
                if let Some(next) = self.state.next.clone() {
                    let Some(next_commits) = &confirms.nextCommits else {
                        return refuse("Missing commits");
                    };
                    let producers = producers_of(&next.consensus);
                    check(
                        next_commits.len() >= strong_threshold(&next.consensus),
                        "Not enough confirmations",
                    )?;
                    let mut prev_account = AccountNumber::default();
                    for msg in next_commits {
                        check(
                            prev_account < msg.producer,
                            "Confirmations must be ordered by producer",
                        )?;
                        let key = Self::get_producer_key(producers, msg.producer)?;
                        let data = psinode_net::commit_signed_bytes(&block_id, msg.producer, &key);
                        self.verify_signature(&data, &key, &msg.signature)?;
                        prev_account = msg.producer;
                    }
                }
                Ok(confirms.blockNum)
            }
        }
    }

    fn update_verify_state(&mut self) -> Result<()> {
        let Some(next) = &self.state.next else {
            return refuse("no consensus change is pending");
        };
        let db = Database::new(
            self.system_context.shared_database.clone(),
            self.auth_services.revision.clone(),
        );
        let _session = native(db.start_write(self.system_context.shared_database.create_writer()))?;
        native(update_services(
            &db,
            &self.state.current.services,
            &self.state.current.wasmConfig,
            &next.consensus.services,
            &next.consensus.wasmConfig,
            &self.pending_code,
        ))?;
        self.auth_services = ListedState::new(
            native(db.get_modified_revision())?,
            &next.consensus.services,
        );
        self.pending_code.clear();
        Ok(())
    }

    fn get_block_id(&self, num: BlockNum) -> Result<Checksum256> {
        for (block_num, block_id) in &self.pending_blocks {
            if *block_num == num {
                return Ok(*block_id);
            }
        }
        refuse(format!("Block {num} not known"))
    }

    /// `data`: what was signed, before hashing.
    fn verify_signature(&self, data: &[u8], claim: &Claim, signature: &[u8]) -> Result<()> {
        if let Err(e) = verify_on(
            self.system_context,
            &self.auth_services,
            data,
            claim,
            signature,
        ) {
            return refuse(format!("Signature verification failed: {e}"));
        }
        Ok(())
    }
}

/// C++ `tester::runAction(authServices, RunMode::verify, false, verifySys)`:
/// the claim's code, in the database that holds only the listed code, and
/// asked of the list that database stands for before it. A claim that
/// names no code has exactly the empty proof (L4 of
/// doc/consensus/header-v2.md): `VerifyProver::prove` holds every proof to
/// its claim, here as for a block of a node.
fn verify_on(
    system_context: &Rc<SystemContext>,
    on: &ListedState,
    data: &[u8],
    claim: &Claim,
    signature: &[u8],
) -> std::result::Result<(), psinode_native::Error> {
    VerifyProver::new(system_context, on, signature.to_vec())?.prove(data, claim)?;
    Ok(())
}

/// A cursor over the uncompressed file: the C++ `stream.read` calls.
struct Stream<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Stream<'a> {
    /// C++ `read_u32(result, stream)`: false at the end of the file (also
    /// when fewer than four bytes are left).
    fn try_u32(&mut self) -> Option<u32> {
        let end = self
            .pos
            .checked_add(4)
            .filter(|end| *end <= self.bytes.len())?;
        let value = u32::from_le_bytes(self.bytes[self.pos..end].try_into().expect("four bytes"));
        self.pos = end;
        Some(value)
    }
    /// C++ `read_u32(stream)` / `Item::fromStream`: `check(false, "read")`.
    fn u32(&mut self) -> Result<u32> {
        match self.try_u32() {
            Some(value) => Ok(value),
            None => {
                self.pos = self.bytes.len();
                refuse("read")
            }
        }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        match self
            .pos
            .checked_add(n)
            .filter(|end| *end <= self.bytes.len())
        {
            Some(end) => {
                let result = &self.bytes[self.pos..end];
                self.pos = end;
                Ok(result)
            }
            None => refuse("read"),
        }
    }
}

/// The node-local rows (`nativeSubjective`) as the load sees them: the
/// store, and over it what the load is going to write.
struct Subjective<'a> {
    system_context: &'a Rc<SystemContext>,
    writer: psinode_native::db::WriterPtr,
    pending: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Subjective<'_> {
    fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        if let Some(value) = self.pending.get(key) {
            return Ok(Some(value.clone()));
        }
        native(self.system_context.shared_database.kv_get_subjective(
            &self.writer,
            DbId::NativeSubjective,
            key,
        ))
    }
    fn put(&mut self, key: Vec<u8>, value: Vec<u8>) {
        self.pending.insert(key, value);
    }
    /// The first row whose key starts with `prefix`.
    fn first_with_prefix(&self, prefix: &[u8]) -> Result<Option<Vec<u8>>> {
        let mut found: Option<(Vec<u8>, Vec<u8>)> = None;
        native(self.system_context.shared_database.kv_scan_subjective(
            &self.writer,
            DbId::NativeSubjective,
            prefix,
            |key, value| {
                if found.is_none() {
                    found = Some((key.to_vec(), value.to_vec()));
                }
            },
        ))?;
        let pending = self
            .pending
            .range(prefix.to_vec()..)
            .next()
            .filter(|(key, _)| key.starts_with(prefix));
        Ok(match (found, pending) {
            (Some((key, value)), Some((pending_key, pending_value))) => {
                if *pending_key <= key {
                    Some(pending_value.clone())
                } else {
                    Some(value)
                }
            }
            (Some((_, value)), None) => Some(value),
            (None, Some((_, value))) => Some(value.clone()),
            (None, None) => None,
        })
    }
}

fn clear_db(database: &Database, db: DbId) -> Result<()> {
    while let Some(row) = native(database.kv_greater_equal_raw(db, &[], 0))? {
        native(database.kv_remove_raw(db, &row.key))?;
    }
    Ok(())
}

fn read_footer_row(footer: &mut SnapshotFooter, key: &[u8], value: &[u8]) -> Result<()> {
    if key.len() == 3 && key[0] == 0 && key[1] as u16 == StateChecksum::TABLE && key[2] == 0 {
        footer.hash = Some(
            psibase::exact_pssz::<StateChecksum>(value)
                .map_err(|e| Refused(format!("StateChecksum: {e}")))?,
        );
    } else if key.len() >= 3 && key[0] == 0 && key[1] as u16 == StateSignature::TABLE && key[2] == 0
    {
        footer.signatures.push(
            psibase::exact_pssz::<StateSignature>(value)
                .map_err(|e| Refused(format!("StateSignature: {e}")))?,
        );
    }
    Ok(())
}

pub use psinode_native::fork_db::{
    is_block_data_of, HEADER_DOES_NOT_LINK, NOT_A_NAMED_CHUNK, NOT_BLOCK_DATA,
};

/// What a load took of the file's rows of the write-only database.
#[derive(Default)]
struct WriteOnlyTaken {
    rows: u64,
    bytes: u64,
    /// The key of the last one: the keys ascend, so no key comes twice.
    last: Option<Vec<u8>>,
    check: std::time::Duration,
}

/// The rows of the write-only database a file gave are all of those its
/// state names: every chunk the state has in the file store's replicated
/// tier has its bytes in the database now. (Each row taken is the bytes
/// of such a chunk, and none came twice: so this is the same as "as many
/// rows as the state names chunks".) The database held no row of 1 before
/// the file's (`load_snapshot` empties it first).
fn verify_write_only_rows(database: &Database, taken: &mut WriteOnlyTaken) -> Result<()> {
    let started = std::time::Instant::now();
    let first = native(psinode_native::fork_db::first_replicated_chunk_without_bytes(database))?;
    if let Some(first) = first {
        let named = native(psinode_native::fork_db::replicated_chunk_count(database))?;
        return refuse(format!(
            "the snapshot leaves out the bytes of {} of the chunks its state names; the first is {}",
            named.saturating_sub(taken.rows),
            psibase::files_format::Cid::raw(first.into())
        ));
    }
    taken.check += started.elapsed();
    Ok(())
}

/// The blocks the file gives are a chain wherever they are neighbours:
/// each builds on the block before it if the log has that block (one the
/// file gave or one the node had), and a block at the number of the
/// state's head, or just before it, is that block or the one it builds
/// on ([`HEADER_DOES_NOT_LINK`]). Blocks that are not neighbours cannot
/// be held to one another: a header names only the block before it.
fn verify_links(database: &Database, blocks: &[BlockNum], status: &StatusRow) -> Result<()> {
    let header_of = |num: BlockNum| -> Result<Option<BlockInfo>> {
        match native(database.kv_get_raw(DbId::BlockLog, &psio::to_key(&num)))? {
            Some(row) => Ok(Some(BlockInfo::new(
                psibase::stored_header(&row).map_err(|e| Refused(format!("block {num}: {e}")))?,
            ))),
            None => Ok(None),
        }
    };
    for &num in blocks {
        let Some(info) = header_of(num)? else {
            return refuse(format!("Missing block {num}"));
        };
        if let Some(before) = num.checked_sub(1).map(header_of).transpose()?.flatten() {
            if before.blockId != info.header.previous {
                return refuse(format!("{HEADER_DOES_NOT_LINK}{}", num - 1));
            }
        }
        if let Some(head) = &status.head {
            let linked = if num == head.header.blockNum {
                info.blockId == head.blockId
            } else if num.checked_add(1) == Some(head.header.blockNum) {
                info.blockId == head.header.previous
            } else {
                true
            };
            if !linked {
                return refuse(format!("{HEADER_DOES_NOT_LINK}{num}"));
            }
        }
    }
    Ok(())
}

/// C++ `read`: every row of the file, into the database.
#[allow(clippy::too_many_arguments)]
fn read_rows(
    database: &Database,
    subjective: &mut Subjective,
    stream: &mut Stream,
    footer: &mut SnapshotFooter,
    hash: &mut StateChecksum,
    blocks: &mut Vec<BlockNum>,
    rows: &mut BTreeMap<u32, u64>,
    write_only: &mut WriteOnlyTaken,
) -> Result<()> {
    const SERVICE: u32 = DbId::Service as u32;
    // Rust only so far: the bytes of the file store's replicated chunks
    const WRITE_ONLY: u32 = DbId::WriteOnly as u32;
    const NATIVE: u32 = DbId::Native as u32;
    const MERKLE_ROWS: u32 = DbId::MerkleRows as u32;
    const BLOCK_LOG: u32 = DbId::BlockLog as u32;
    const BLOCK_PROOF: u32 = DbId::BlockProof as u32;
    const NATIVE_SUBJECTIVE: u32 = DbId::NativeSubjective as u32;
    // Rust only: the `events` databases of index threads 1 to 3
    const EVENTS: [u32; 3] = [
        DbId::Events1 as u32,
        DbId::Events2 as u32,
        DbId::Events3 as u32,
    ];
    let mut events = [KvMerkle::new(), KvMerkle::new(), KvMerkle::new()];
    let mut events_rows = [0u64; 3];
    let mut current_db = 0u32;
    let mut merkle = KvMerkle::new();
    // The ids of the blocks of the file's block log, as the log has them
    // once the file's row is handled (the rows of the block log come
    // before those of the node's own database: the order is checked).
    let mut log_ids: std::collections::BTreeSet<Checksum256> = std::collections::BTreeSet::new();
    while let Some(db) = stream.try_u32() {
        match db {
            SERVICE | WRITE_ONLY | NATIVE | BLOCK_LOG | BLOCK_PROOF | MERKLE_ROWS
            | NATIVE_SUBJECTIVE | SNAPSHOT_FOOTER_ID => {}
            db if EVENTS.contains(&db) => {}
            _ => return refuse(format!("Unexpected database id: {db}")),
        }
        if db != current_db {
            if db < current_db {
                return refuse("Databases are in the wrong order");
            }
            if current_db == SERVICE {
                hash.serviceRoot = std::mem::replace(&mut merkle, KvMerkle::new()).root();
            } else if current_db == NATIVE {
                hash.nativeRoot = std::mem::replace(&mut merkle, KvMerkle::new()).root();
            }
            current_db = db;
        }
        // Item::fromStream
        let key_size = stream.u32()? as usize;
        let key = stream.take(key_size)?;
        let value_size = stream.u32()? as usize;
        let value = stream.take(value_size)?;
        match db {
            SNAPSHOT_FOOTER_ID => read_footer_row(footer, key, value)?,
            // (held by `stateRoot`, which is made of the rows once all are
            // there: a row that is no path and hash has no such root)
            MERKLE_ROWS => {
                native(database.kv_put_raw(DbId::MerkleRows, key, value))?;
                *rows.entry(db).or_default() += 1;
            }
            BLOCK_LOG => {
                check(key.len() == 4, "wrong key size in blockLog")?;
                blocks.push(BlockNum::from_be_bytes(key.try_into().expect("four bytes")));
                // Only insert entries in the block log if they are missing.
                match native(database.kv_get_raw(DbId::BlockLog, key))? {
                    None => {
                        // (The file has the PSSZ of the block; the log has
                        // its stored form.)
                        let block: Block = psibase::exact_pssz(value)
                            .map_err(|e| Refused(format!("blockLog: {e}")))?;
                        check(
                            psio::to_key(&block.header.blockNum) == key,
                            "wrong key in blockLog",
                        )?;
                        native(database.put_block(&block))?;
                        log_ids.insert(BlockInfo::new(block.header).blockId);
                        *rows.entry(db).or_default() += 1;
                    }
                    // (the block the log keeps is the one it had)
                    Some(stored) => {
                        let block: Block = psibase::from_stored(&stored)
                            .map_err(|e| Refused(format!("blockLog: {e}")))?;
                        log_ids.insert(BlockInfo::new(block.header).blockId);
                    }
                }
            }
            BLOCK_PROOF => {
                if native(database.kv_get_raw(DbId::BlockProof, key))?.is_none() {
                    native(database.kv_put_raw(DbId::BlockProof, key, value))?;
                    *rows.entry(db).or_default() += 1;
                }
            }
            WRITE_ONLY => {
                // The bytes of a chunk that the file's own state names in
                // the file store's replicated tier, and nothing else
                // (`check_named_write_only_row`): the rows of `service`
                // are in the database by now, since the databases
                // ascend. These rows are under no root; what holds them
                // true is the row of `service` that names each by its
                // hash, which is under the checksum verified below.
                let started = std::time::Instant::now();
                if write_only.last.as_deref().is_some_and(|last| key <= last) {
                    return refuse("Keys must be inserted in increasing order");
                }
                native(psinode_native::fork_db::check_named_write_only_row(
                    database, key, value,
                ))?;
                write_only.check += started.elapsed();
                // (into the database the store's format names for
                // that tier: the one this arm is of)
                native(database.kv_put_raw(
                    psinode_native::fork_db::replicated_bytes_db(),
                    key,
                    value,
                ))?;
                write_only.last = Some(key.to_vec());
                write_only.rows += 1;
                write_only.bytes += value.len() as u64;
                *rows.entry(db).or_default() += 1;
            }
            NATIVE_SUBJECTIVE => {
                // The data of one of the file's blocks and nothing
                // else ([`is_block_data_of`]); whether or not the node
                // has the row.
                if !is_block_data_of(&log_ids, key, value) {
                    return refuse(format!("{NOT_BLOCK_DATA}{}", to_hex_upper(key)));
                }
                if subjective.get(key)?.is_none() {
                    subjective.put(key.to_vec(), value.to_vec());
                    *rows.entry(db).or_default() += 1;
                }
            }
            db if EVENTS.contains(&db) => {
                let i = EVENTS
                    .iter()
                    .position(|events| *events == db)
                    .expect("one of the three");
                events[i].push(key, value).map_err(|_| {
                    Refused("Keys must be inserted in increasing order".to_string())
                })?;
                events_rows[i] += 1;
                native(database.kv_put_raw(
                    psinode_native::fork_db::SNAPSHOT_EVENTS_DBS[i],
                    key,
                    value,
                ))?;
                *rows.entry(db).or_default() += 1;
            }
            _ => {
                merkle.push(key, value).map_err(|_| {
                    Refused("Keys must be inserted in increasing order".to_string())
                })?;
                let db_id = if db == SERVICE {
                    DbId::Service
                } else {
                    DbId::Native
                };
                native(database.kv_put_raw(db_id, key, value))?;
                *rows.entry(db).or_default() += 1;
            }
        }
    }
    // The roots of the `events` databases as the file has them; none when
    // it has no such row.
    let [mut events1, mut events2, mut events3] = events;
    *hash = StateChecksum::with_events(
        hash.serviceRoot,
        hash.nativeRoot,
        [events1.root(), events2.root(), events3.root()],
        events_rows,
    );
    hash.stateRoot = native(psinode_native::state_tree::advance(database))?.root;
    Ok(())
}

fn get_block(database: &Database, num: BlockNum) -> Result<Option<Block>> {
    match native(database.kv_get_raw(DbId::BlockLog, &psio::to_key(&num)))? {
        Some(bytes) => Ok(Some(
            psibase::from_stored(&bytes).map_err(|e| Refused(format!("block {num}: {e}")))?,
        )),
        None => Ok(None),
    }
}

/// C++ `verifyChainId`.
fn verify_chain_id(database: &Database, blocks: &[BlockNum], status: &StatusRow) -> Result<()> {
    let Some(first) = blocks.first() else {
        // special case: the head block counts
        if status
            .head
            .as_ref()
            .is_some_and(|head| head.blockId == status.chainId)
        {
            return Ok(());
        }
        return refuse("Snapshot cannot be loaded in a new database");
    };
    let Some(block) = get_block(database, *first)? else {
        return refuse(format!("Missing block {first}"));
    };
    let info = BlockInfo::new(block.header);
    if info.blockId != status.chainId {
        if psibase::get_block_num(&status.chainId) < info.header.blockNum {
            return refuse("Snapshot cannot be loaded in a new database");
        }
        return refuse("Snapshot chainId is inconsistent with block log");
    }
    Ok(())
}

/// C++ `getAuthServices`: the verify services of the loaded state.
fn get_auth_services(database: &Database) -> Result<Vec<BlockHeaderAuthAccount>> {
    let mut result = Vec::new();
    let mut key = psio::to_key(&nt::code_prefix());
    let match_size = key.len();
    while let Some(kv) = native(database.kv_greater_equal_raw(DbId::Native, &key, match_size))? {
        let row: CodeRow =
            psio::from_pssz(&kv.value).map_err(|e| Refused(format!("CodeRow: {e}")))?;
        if row.flags & CodeRow::IS_VERIFY != 0 {
            result.push(BlockHeaderAuthAccount {
                codeNum: row.codeNum,
                codeHash: row.codeHash,
                vmType: row.vmType,
                vmVersion: row.vmVersion,
            });
        }
        // increment key
        key = kv.key;
        key.push(0);
    }
    Ok(result)
}

/// C++ `verifyState`.
fn verify_state(database: &Database, status: &StatusRow) -> Result<()> {
    let Some(head) = &status.head else {
        return refuse("Head block missing");
    };
    check(
        BlockInfo::new(head.header.clone()).blockId == head.blockId,
        "Head block id does not match header",
    )?;
    check(
        consensus_state_hash(&status.consensus) == head.header.consensusState,
        "Consensus state does not match block header",
    )?;
    native(psinode_native::fork_db::check_head_id(head))?;
    let auth_services = get_auth_services(database)?;
    let expected = match &status.consensus.next {
        Some(next) => &next.consensus.services,
        None => &status.consensus.current.services,
    };
    check(
        auth_services == *expected,
        "Auth services in chain state do not match block header",
    )
}

/// What a snapshot is refused with whose state holds limits that no
/// block could have written; the words of the check follow.
pub use psinode_native::fork_db::LIMITS_NO_BLOCK_WROTE;

/// THE LIMITS OF THE FILE'S STATE, held to what a block could have
/// written: its two rows of limits, those for services and those for
/// proofs, and the limits for proofs its consensus announces, in office
/// and pending. The one function a snapshot's state is asked this by,
/// whether it came in a file or from a peer
/// (`fork_db::verify_state_limits`, which says what is asked and why).
/// The file's headers are followed after this, and ask the limits of a
/// change where it ends: those of a change still pending at the file's
/// block are asked here and nowhere else before the store changes.
fn verify_limits(database: &Database) -> Result<()> {
    native(psinode_native::fork_db::verify_state_limits(database))
}

/// C++ `verifyHeaders`.
fn verify_headers(
    database: &Database,
    subjective: &mut Subjective,
    validator: &mut LightValidator,
    blocks: &[BlockNum],
    status: &StatusRow,
) -> Result<()> {
    let Some(head) = &status.head else {
        return refuse("Missing head");
    };
    let max_num = head.header.blockNum;
    // The rows of block data the file gave that are kept: those whose
    // data passed the check of the end of a change (the row of an end,
    // which `push` verifies; the row of a block of a change that is
    // pending when it is pushed, or at the snapshot's block). The others
    // are dropped below: nothing of a file is stored unverified. A node
    // that joins inside a change needs the second kind (the block it
    // makes next carries the data of the snapshot's block).
    let mut kept: std::collections::BTreeSet<Vec<u8>> = std::collections::BTreeSet::new();
    for &num in blocks {
        // Skip blocks that are already known
        if num <= validator.current.blockNum {
            continue;
        }
        // Only process consensus changes up to but not including head.
        if num >= max_num {
            break;
        }
        let Some(block) = get_block(database, num)? else {
            return refuse(format!("Missing block {num}"));
        };
        let info = BlockInfo::new(block.header.clone());
        let signature = match native(database.kv_get_raw(DbId::BlockProof, &psio::to_key(&num)))? {
            Some(bytes) => psio::from_pssz::<Vec<u8>>(&bytes)
                .map_err(|e| Refused(format!("block proof {num}: {e}")))?,
            None => Vec::new(),
        };
        let block_data = |bytes: Vec<u8>| -> Result<Option<Vec<u8>>> {
            Ok(psio::from_pssz::<nt::BlockDataRow>(&bytes)
                .map_err(|e| Refused(format!("BlockDataRow: {e}")))?
                .auxConsensusData)
        };
        let own_key = psio::to_key(&nt::block_data_key(&info.blockId));
        let own = subjective.get(&own_key)?.is_some();
        let bft = matches!(validator.state.current.data, ConsensusData::BftConsensus(_));
        let aux_consensus_data = if let Some(bytes) = subjective.get(&own_key)? {
            block_data(bytes)?
        } else {
            // (C++: the first block data row of a block numbered
            // `commitNum`.)
            let mut key = psio::to_key(&nt::block_data_prefix());
            key.extend_from_slice(&info.header.commitNum.to_be_bytes());
            match subjective.first_with_prefix(&key)? {
                Some(bytes) => block_data(bytes)?,
                None => None,
            }
        };
        let signed = SignedBlock {
            block,
            signature,
            auxConsensusData: aux_consensus_data,
        };
        if let Some(consensus_change) = validator.push(&signed)? {
            subjective.put(
                psio::to_key(&consensus_change.key()),
                psio::to_pssz(&consensus_change),
            );
            // (the end of a change: its own row, if that is what was
            // verified)
            if own && bft {
                kept.insert(own_key);
            }
        } else if own && validator.data_holds(&signed) {
            kept.insert(own_key);
        }
    }
    // The snapshot's block, inside a change that is pending: its header
    // is the state's, and its data is held to the same check.
    if validator.state.next.is_some() && head.header.blockNum > validator.current.blockNum {
        let own_key = psio::to_key(&nt::block_data_key(&head.blockId));
        if let Some(bytes) = subjective.pending.get(&own_key).cloned() {
            let aux = psio::from_pssz::<nt::BlockDataRow>(&bytes)
                .ok()
                .and_then(|row| row.auxConsensusData);
            let mut at_head = validator.clone();
            if !at_head
                .pending_blocks
                .iter()
                .any(|(_, id)| *id == head.blockId)
            {
                at_head
                    .pending_blocks
                    .push((head.header.blockNum, head.blockId));
            }
            let signed = SignedBlock {
                block: Block::header_only(head.header.clone()),
                signature: Vec::new(),
                auxConsensusData: aux,
            };
            if at_head.data_holds(&signed) {
                kept.insert(own_key);
            }
        }
    }
    let prefix = psio::to_key(&nt::block_data_prefix());
    subjective
        .pending
        .retain(|key, _| !key.starts_with(&prefix) || kept.contains(key));
    Ok(())
}

/// C++ `keyId`.
fn key_id(claim: &Claim) -> String {
    let fingerprint = psibase::sha256(&claim.rawData);
    fingerprint
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// C++ `verifySignatures`. THE LIST A SIGNATURE OF THE FOOTER IS HELD TO
/// is that of the record IN OFFICE of the status row that was loaded
/// (doc/consensus/claims-build.md, 5.3): the state's producers sign it,
/// and the loader's auth state at the footer is theirs.
fn verify_signatures(
    system_context: &Rc<SystemContext>,
    auth_services: &ConstRevisionPtr,
    footer: &SnapshotFooter,
    consensus: &JointConsensus,
    notes: &mut Vec<String>,
) -> Result<()> {
    let Some(hash) = &footer.hash else {
        return refuse("Snapshot is not signed");
    };
    let on = ListedState::new(auth_services.clone(), &consensus.current.services);
    let mut failed = false;
    let info = StateSignatureInfo::new(hash);
    let mut verified: Vec<&StateSignature> = Vec::new();
    for sig in &footer.signatures {
        // A producer without a key signs a state as it signs a block:
        // with the empty signature and no other (L4).
        match verify_on(system_context, &on, info.as_ref(), &sig.claim, &sig.rawData) {
            Ok(()) => {
                if is_producer(&consensus.current, sig) {
                    verified.push(sig);
                } else {
                    notes.push(format!(
                        "Good signature from unverified key {}",
                        key_id(&sig.claim)
                    ));
                }
            }
            Err(e) => {
                notes.push(format!("Signature verification failed: {e}"));
                failed = true;
            }
        }
    }
    let producer_signatures = producer_signers(&consensus.current, verified);
    if !producer_signatures.is_empty() {
        if producer_signatures.len() >= weak_threshold(&consensus.current) {
            notes.push("Verified signature".to_string());
        } else {
            for prod in &producer_signatures {
                notes.push(format!("Good signature from {}", prod.name));
            }
            return refuse("Not enough block producer signatures on snapshot");
        }
    } else {
        return refuse("Snapshot is not signed by the block producers");
    }
    // (C++: `return result`: a signature that does not verify refuses the
    // file also when the producers' signatures are enough. Its last line
    // on stderr is then "Verified signature".)
    if failed {
        return refuse("Signature verification failed");
    }
    Ok(())
}

/// C++ `writeLogTruncateRow`: the block log is whole from `start` to the
/// head if the file's blocks end in a run up to the head.
fn log_truncate_start(status: &StatusRow, blocks: &[BlockNum]) -> BlockNum {
    let mut start = status.head.as_ref().map_or(0, |head| head.header.blockNum);
    for &num in blocks.iter().rev() {
        if num.wrapping_add(1) == start {
            start = num;
        } else if num < start.wrapping_sub(1) {
            break;
        }
    }
    start
}

/// The uncompressed bytes of a snapshot file, as the C++ `setup_input`
/// decides: a first byte of zero is the file itself (the magic's low
/// byte), `1f` is gzip, anything else is not a snapshot file.
pub fn read_input(name: &str, mut input: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    input
        .read_to_end(&mut bytes)
        .map_err(|e| Refused(format!("Failed to open {name}: {e}")))?;
    match bytes.first() {
        Some(0) => Ok(bytes),
        Some(0x1f) => {
            let mut out = Vec::new();
            // (C++ `boost::iostreams::gzip_decompressor`: a stream that
            // ends early ends the input; what was inflated is used.)
            let _ = flate2::read::MultiGzDecoder::new(&bytes[..]).read_to_end(&mut out);
            Ok(out)
        }
        _ => refuse(format!("{name} is not a snapshot file")),
    }
}

/// C++ `main` of `load-snapshot.cpp` from `read_header` on. `bytes`: the
/// uncompressed file. On a refusal the store is as it was.
///
/// `notes`: the lines the C++ program writes to stderr on the way
/// ("Verified signature", "Good signature from ...", "Signature
/// verification failed: ..."), also when the file is then refused.
pub fn load_snapshot(
    system_context: &Rc<SystemContext>,
    bytes: &[u8],
    notes: &mut Vec<String>,
) -> Result<Loaded> {
    let shared = &system_context.shared_database;
    let writer = shared.create_writer();
    let database = Database::new(shared.clone(), shared.get_head());
    let session = native(database.start_write(writer.clone()))?;
    let old_status: Option<StatusRow> = native(database.kv_get(StatusRow::DB, &nt::status_key()))?;

    let mut stream = Stream { bytes, pos: 0 };
    // read_header
    check(
        stream.u32()? == SnapshotHeader::MAGIC,
        "Not a snapshot file",
    )?;
    check(
        stream.u32()? == SnapshotHeader::VERSION,
        "Unexpected snapshot version",
    )?;

    let mut validator = LightValidator::new(system_context, &database, &old_status)?;
    clear_db(&database, DbId::Service)?;
    clear_db(&database, DbId::Native)?;
    clear_db(&database, DbId::WriteOnly)?;
    for db in psinode_native::fork_db::SNAPSHOT_EVENTS_DBS {
        clear_db(&database, db)?;
    }
    // (without a tree it is made from the rows)
    clear_db(&database, DbId::MerkleRows)?;
    clear_db(&database, DbId::MerkleTree)?;
    let mut footer = SnapshotFooter::default();
    // (C++: not initialized; a root that is never computed is whatever was
    // on the stack. Zero here.)
    let mut hash = StateChecksum {
        serviceRoot: Checksum256::default(),
        nativeRoot: Checksum256::default(),
        stateRoot: [0; 20],
        eventsRoots: None,
        headDelta: None,
    };
    let mut blocks = Vec::new();
    let mut rows = BTreeMap::new();
    let mut subjective = Subjective {
        system_context,
        writer: writer.clone(),
        pending: BTreeMap::new(),
    };
    let mut write_only = WriteOnlyTaken::default();
    read_rows(
        &database,
        &mut subjective,
        &mut stream,
        &mut footer,
        &mut hash,
        &mut blocks,
        &mut rows,
        &mut write_only,
    )?;
    verify_write_only_rows(&database, &mut write_only)?;
    match &footer.hash {
        Some(footer_hash) => {
            if !footer_hash.is_canonical() {
                return refuse("Snapshot checksum is not in its one form");
            }
            // (The rows give the roots. What names the state delta of
            // the head is not in the rows: the footer's word for it is
            // under the signatures checked below.)
            if *footer_hash != hash.clone().with_head_delta(footer_hash.headDelta) {
                return refuse("Snapshot checksum failed");
            }
        }
        // (The C++ takes such a file with a warning. Without a checksum
        // nothing names the state delta of the head.)
        None => return refuse("Snapshot does not include a checksum"),
    }
    let new_status: Option<StatusRow> = native(database.kv_get(StatusRow::DB, &nt::status_key()))?;
    let Some(new_status) = new_status else {
        return refuse("Missing status row");
    };
    match &old_status {
        Some(old_status) => {
            if old_status.chainId != new_status.chainId {
                return refuse("Snapshot is for a different chain");
            }
        }
        None => verify_chain_id(&database, &blocks, &new_status)?,
    }
    verify_links(&database, &blocks, &new_status)?;
    verify_state(&database, &new_status)?;
    verify_limits(&database)?;
    verify_headers(
        &database,
        &mut subjective,
        &mut validator,
        &blocks,
        &new_status,
    )?;
    if validator.state.current != new_status.consensus.current {
        return refuse("Verification of current producers failed");
    }
    if !footer.signatures.is_empty() {
        verify_signatures(
            system_context,
            &validator.auth_services.revision,
            &footer,
            &new_status.consensus,
            notes,
        )?;
    } else {
        return refuse("Snapshot is not signed");
    }
    let head = new_status.head.clone().expect("checked by verify_state");
    // The node holds the header of the next block to this, and names it
    // in the next block it produces (doc/consensus/state-deltas.md,
    // section 6a): it is a part of the head's entry.
    let Some(head_delta) = footer.hash.as_ref().and_then(|hash| hash.headDelta) else {
        return refuse("Snapshot does not name the state delta of its head");
    };
    if new_status.consensus.next.is_some() {
        // validator.writePrevAuthServices
        native(database.set_prev_auth_services(Some(&validator.auth_services.revision)))?;
    }
    // writeSnapshotRow
    let snapshot_row = nt::SnapshotRow {
        id: head.blockId,
        state: Some(nt::SnapshotStateItem {
            state: footer.hash.clone().expect("set above"),
            signatures: footer.signatures.clone(),
        }),
        other: Vec::new(),
    };
    subjective.put(
        psio::to_key(&snapshot_row.key()),
        psio::to_pssz(&snapshot_row),
    );
    // writeLogTruncateRow
    let log_truncate_row = nt::LogTruncateRow {
        start: log_truncate_start(&new_status, &blocks),
    };
    subjective.put(
        psio::to_key(&log_truncate_row.key()),
        psio::to_pssz(&log_truncate_row),
    );
    // commitSubjective, commitState. From here on the store changes.
    let writes: Vec<SubjectiveWrite> = subjective
        .pending
        .iter()
        .map(|(key, value)| SubjectiveWrite {
            key: key.clone(),
            value: Some(value.clone()),
        })
        .collect();
    native(shared.kv_write_subjective(&writer, DbId::NativeSubjective, &writes))
        .map_err(|e| Refused(format!("Failed to commit database changes: {e}")))?;
    let revision = native(session.write_revision(&head.blockId))?;
    native(shared.set_head_with_delta(&writer, revision, &head_delta))?;
    Ok(Loaded {
        chain_id: new_status.chainId,
        head,
        log_start: log_truncate_row.start,
        rows,
        write_only_bytes: write_only.bytes,
        write_only_check: write_only.check,
    })
}

/// The program: opens (or creates) the database directory as the node
/// does and loads the file (`-`: standard input) into it.
///
/// A load that fails leaves nothing of its own: a directory this call
/// made is removed, and in a directory that was there before, what this
/// call added to it is removed (a database that was in it is as it was:
/// `load_snapshot`).
pub fn load_snapshot_file(
    database: &std::path::Path,
    file: &str,
    artifacts: Option<&std::path::Path>,
    notes: &mut Vec<String>,
) -> Result<Loaded> {
    let bytes = if file == "-" {
        read_input(file, std::io::stdin().lock())?
    } else {
        match std::fs::File::open(file) {
            Ok(input) => read_input(file, input)?,
            Err(_) => return refuse(format!("Failed to open {file}")),
        }
    };
    // What was in the directory before; None: there was no directory.
    let found: Option<Vec<std::ffi::OsString>> = database.exists().then(|| entries_of(database));
    let result = load_into(database, &bytes, artifacts, notes);
    if result.is_err() {
        match &found {
            None => {
                let _ = std::fs::remove_dir_all(database);
            }
            Some(found) => {
                for name in entries_of(database) {
                    if !found.contains(&name) {
                        let path = database.join(&name);
                        let _ = match std::fs::symlink_metadata(&path) {
                            Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(&path),
                            _ => std::fs::remove_file(&path),
                        };
                    }
                }
            }
        }
    }
    result
}

fn entries_of(directory: &std::path::Path) -> Vec<std::ffi::OsString> {
    std::fs::read_dir(directory)
        .map(|entries| entries.flatten().map(|entry| entry.file_name()).collect())
        .unwrap_or_default()
}

/// The database is closed when this returns.
fn load_into(
    database: &std::path::Path,
    bytes: &[u8],
    artifacts: Option<&std::path::Path>,
    notes: &mut Vec<String>,
) -> Result<Loaded> {
    use psinode_native::db::SharedDatabase;
    use psinode_native::vm_engine::WasmCache;
    use psinode_storage::{DatabaseConfig, OpenMode};
    std::fs::create_dir_all(database)
        .map_err(|e| Refused(format!("{}: {e}", database.display())))?;
    let config = DatabaseConfig::with_sizes(32 * 1024 * 1024);
    let shared = SharedDatabase::open(database, &config, OpenMode::Resize)
        .map_err(|e| Refused(format!("{}: {e}", database.display())))?;
    let cache = artifacts.map(psizam::engine::ArtifactCache::in_directory);
    let wasm_cache = native(WasmCache::new(128, cache))?;
    let system_context = Rc::new(SystemContext::new(shared, wasm_cache));
    load_snapshot(&system_context, bytes, notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_truncate_start_is_the_start_of_the_run_that_ends_at_the_head() {
        let status = |num: BlockNum| {
            let mut head = BlockInfo::default();
            head.header.blockNum = num;
            StatusRow {
                debug: None,
                chainId: Checksum256::default(),
                current: BlockHeader::default(),
                head: Some(head),
                consensus: JointConsensus::default(),
            }
        };
        // no blocks: the log starts at the head
        assert_eq!(log_truncate_start(&status(50), &[]), 50);
        // only the consensus change headers
        assert_eq!(log_truncate_start(&status(50), &[2, 3, 10, 12]), 50);
        // the whole log (create-snapshot --blocks holds the head too)
        let all: Vec<BlockNum> = (2..=50).collect();
        assert_eq!(log_truncate_start(&status(50), &all), 2);
        // a run that ends below the head
        assert_eq!(log_truncate_start(&status(50), &[2, 3, 47, 48, 49]), 47);
    }

    #[test]
    fn the_stream_reads_as_the_cpp_stream_does() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&7u32.to_le_bytes());
        bytes.extend_from_slice(&[1, 2]);
        let mut stream = Stream {
            bytes: &bytes,
            pos: 0,
        };
        assert_eq!(stream.try_u32(), Some(7));
        // fewer than four bytes: the row loop ends without a complaint
        assert_eq!(stream.try_u32(), None);
        // inside a row it is the abort "read"
        assert_eq!(stream.u32(), Err(Refused("read".to_string())));
        let mut stream = Stream {
            bytes: &bytes,
            pos: 4,
        };
        assert_eq!(stream.take(3), Err(Refused("read".to_string())));
        assert_eq!(stream.take(2).unwrap(), &[1, 2]);
    }

    /// The footer of a snapshot of a chain with the one producer `prod`,
    /// whose claim is `claim`, signed by it with `proof`.
    fn footer_check(claim: &Claim, proof: &[u8]) -> (Result<()>, Vec<String>) {
        use psinode_native::db::SharedDatabase;
        use psinode_native::vm_engine::WasmCache;
        use psinode_storage::{DatabaseConfig, OpenMode};
        let dir = tempfile::tempdir().unwrap();
        let config = DatabaseConfig::with_sizes(32 * 1024 * 1024);
        let shared = SharedDatabase::open(dir.path(), &config, OpenMode::CreateNew).unwrap();
        let system_context = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let prod: AccountNumber = "prod".parse().unwrap();
        let mut consensus = JointConsensus::default();
        consensus.current.data = ConsensusData::CftConsensus(psibase::CftConsensus {
            producers: vec![Producer {
                name: prod,
                auth: claim.clone(),
                finality: None,
            }],
        });
        let footer = SnapshotFooter {
            hash: Some(psibase::StateChecksum {
                serviceRoot: [1; 32].into(),
                nativeRoot: [2; 32].into(),
                stateRoot: [0; 20],
                eventsRoots: None,
                headDelta: None,
            }),
            signatures: vec![psibase::StateSignature {
                account: prod,
                claim: claim.clone(),
                rawData: proof.to_vec(),
            }],
        };
        let mut notes = Vec::new();
        let result = verify_signatures(
            &system_context,
            &shared.empty_revision(),
            &footer,
            &consensus,
            &mut notes,
        );
        (result, notes)
    }

    /// L4 of doc/consensus/header-v2.md in a snapshot's footer: the state
    /// signature of a producer without a key is the empty one and no
    /// other, as its block's signature is.
    #[test]
    fn the_state_signature_of_a_producer_without_a_key() {
        let vector: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../doc/consensus/vectors/claim-without-service.json"
        ))
        .unwrap();
        let text = |v: &serde_json::Value| v.as_str().unwrap().to_string();
        let bytes = |v: &serde_json::Value| psio::from_hex(&text(v)).unwrap();
        let claim: Claim = psio::from_pssz(&bytes(&vector["claim"])).unwrap();
        assert_eq!(claim, Claim::default());
        let signature = psibase::StateSignature {
            account: "prod".parse().unwrap(),
            claim: claim.clone(),
            rawData: Vec::new(),
        };
        assert_eq!(
            psio::to_hex_lower(&psio::to_pssz(&signature)),
            text(&vector["stateSignature"])
        );
        let mut seen = 0;
        for case in vector["cases"].as_array().unwrap() {
            if case["where"] != "a state signature of a snapshot" {
                continue;
            }
            seen += 1;
            let (result, notes) = footer_check(&claim, &bytes(&case["proof"]));
            if case["outcome"] == "accepted" {
                assert_eq!(result, Ok(()), "{notes:?}");
                assert_eq!(notes, vec!["Verified signature".to_string()]);
            } else {
                assert_eq!(
                    result,
                    Err(Refused(
                        "Snapshot is not signed by the block producers".to_string()
                    ))
                );
                assert_eq!(
                    notes,
                    vec![format!(
                        "Signature verification failed: {}",
                        text(&vector["why"])
                    )]
                );
            }
        }
        assert_eq!(seen, 3);
        // A producer with a key: its claim's code is asked of the list
        // (here the record lists none, so the signature does not verify).
        let key = Claim {
            verifier: psibase::sha256(b"a checker's code"),
            rawData: vec![1, 2, 3],
        };
        for proof in [&[][..], &[7u8][..]] {
            let (result, notes) = footer_check(&key, proof);
            assert_eq!(
                result,
                Err(Refused(
                    "Snapshot is not signed by the block producers".to_string()
                ))
            );
            assert_eq!(notes.len(), 1, "{notes:?}");
            assert_eq!(
                notes[0],
                format!(
                    "Signature verification failed: {}",
                    psinode_native::execution_context::CLAIM_CODE_NOT_LISTED
                )
            );
        }
    }

    #[test]
    fn input_kinds() {
        assert_eq!(
            read_input("x", &b"hello"[..]),
            Err(Refused("x is not a snapshot file".to_string()))
        );
        assert_eq!(read_input("x", &[0u8, 0xcf][..]).unwrap(), vec![0, 0xcf]);
        assert!(read_input("x", &b""[..]).is_err());
    }
}
