//! The snapshot side of `ForkDb.hpp` (plan T26): `LightHeaderState`
//! (`:539-634`), `SnapshotLoader` (`:643-758`), `SnapshotSender`
//! (`:760-812`), and the `ForkDb` members that use them: `light_validate`,
//! `push_light_header`, `get_next_light_header_num`, `start_snapshot`,
//! `add_to_snapshot`, `apply_snapshot`, `get_last_snapshot_id`,
//! `send_snapshot` (`:1306-1493`), and the constructor
//! `BlockHeaderState(SystemContext*, SnapshotLoader&&)` (`ForkDb.cpp:6-21`).
//!
//! A child module of `fork_db` (declared there with `#[path]`), because it
//! is part of the same C++ class and uses its private members.
//!
//! How a snapshot is checked, in the order the C++ checks it:
//!
//! 1. every light header: `sha256(JointConsensus)` as the header chain so
//!    far implies it must equal the header's `consensusState`; a header
//!    that ends joint consensus is verified by the consensus algorithm
//!    (`light_verify`, in the `psinode` crate: CFT the block signature, BFT
//!    the `BlockConfirm` against both producer sets);
//! 2. every part: only `service` and `native`, key ranges must not overlap;
//! 3. the verify message: both key ranges complete; every signature from a
//!    producer of the validated set, with that producer's key, verified by
//!    the verify service in the validated auth state; at least the weak
//!    threshold of signatures; the `KvMerkle` roots of what was loaded equal
//!    to the signed checksum; the status row's head id equal to the
//!    snapshot id.

use super::*;
use psibase::StateSignature;

/// What a snapshot is refused with whose state holds limits that no block
/// could have written, from a file or from a peer; the words of the check
/// follow.
pub const LIMITS_NO_BLOCK_WROTE: &str = "Snapshot holds limits no block could have written: ";

/// THE LIMITS OF A SNAPSHOT'S STATE, held to what a block could have
/// written.
///
/// 1. THE TWO ROWS OF LIMITS, those for services and those for proofs,
///    each as the bytes the snapshot has, through the check of a
///    service's write of such a row: its form, its key, then the limits
///    (`native_functions::check_limits`). A state with no such row has
///    the default of that table, which passes that check.
/// 2. THE LIMITS FOR PROOFS ITS CONSENSUS ANNOUNCES (the status row's
///    `consensus`), those in office and those of a change that is
///    pending, each as a change from the limits a chain starts with
///    (`header_validation::check_announced_limits`). The headers that
///    come with a snapshot are asked this where a change ends, so the
///    limits of a change still pending at the snapshot's block were
///    asked by nothing; and nothing holds the status row of a peer's
///    snapshot to the headers that came before it. A node that took such
///    a state failed later, where it wrote the state as its own
///    (`header_validation::copy_services`, of the newest consensus
///    alone), as its own failure and with a part of the snapshot already
///    its own. A state with no status row has nothing to ask here; each
///    loader refuses it in its own words.
///
/// The rows of a snapshot are stored as they come, with no write of a
/// service, from a file (the node program's `load_snapshot`) and from a
/// peer ([`SnapshotLoader::add`]). What says they are the chain's is the
/// producers' signatures over the checksum of the state; this is the
/// node's own check of the limits it will run code under, the same one
/// wherever it takes limits from (a service's write, a row of a state
/// delta, a header, a snapshot). BOTH LOADERS ASK IT BY THIS FUNCTION,
/// after the state's checksum and before anything of the snapshot is
/// the node's ([`ForkDb::apply_snapshot`] for a peer's). No other row of
/// `native` is held to the check of its write here.
///
/// `database`: the snapshot's state, with a session open that reads it.
pub fn verify_state_limits(database: &Database) -> Result<()> {
    for table in [
        nt::TRANSACTION_WASM_CONFIG_TABLE,
        nt::PROOF_WASM_CONFIG_TABLE,
    ] {
        let key = psio::to_key(&nt::WasmConfigRow::key(table));
        if let Some(value) = database.kv_get_raw(DbId::Native, &key)? {
            crate::native_functions::verify_wasm_config_row(table, &key, &value)
                .map_err(|e| Error::msg(format!("{LIMITS_NO_BLOCK_WROTE}{e}")))?;
        }
    }
    if let Some(status) = read_status(database)? {
        let consensus = &status.consensus;
        let pending = consensus.next.as_ref().map(|next| &next.consensus);
        for announced in std::iter::once(&consensus.current).chain(pending) {
            crate::header_validation::check_announced_limits(
                &BlockHeaderWasmConfig::default(),
                &announced.wasmConfig,
            )
            .map_err(|words| Error::msg(format!("{LIMITS_NO_BLOCK_WROTE}{words}")))?;
        }
    }
    Ok(())
}

/// What a node says of a row of its own database (`nativeSubjective`,
/// 65) that a snapshot holds and it does not take, whether the snapshot
/// is a file or comes from a peer: the text is followed by the row's key
/// in upper-case hex.
pub const NOT_BLOCK_DATA: &str = "the snapshot holds a row of the node's own database that is not the data of one of its blocks: key ";

/// The one kind of row of the node's own database a snapshot file may
/// hold: the data of a block of the file's own block log. (A snapshot
/// from a peer holds none: [`SnapshotLoader::add`]; the data of its
/// blocks come in their headers, [`ForkDb::push_light_header`].) `key` is the
/// key of the `BlockDataRow` of a block whose id is in `log_ids`, and
/// `value` is exactly a `BlockDataRow` of that id (no byte more or less,
/// in its one encoding).
///
/// Nothing signed covers that database (the state checksum is of
/// `service`, `native` and the events databases), and it holds what a
/// node runs by its own word: the code of its local services, its run
/// queue, its configuration. So no other row is taken from a file,
/// whoever signed the file's state.
pub fn is_block_data_of(log_ids: &BTreeSet<Checksum256>, key: &[u8], value: &[u8]) -> bool {
    let Ok(row) = psibase::exact_pssz::<psibase::BlockDataRow>(value) else {
        return false;
    };
    log_ids.contains(&row.blockId)
        && key == psio::to_key(&psibase::block_data_key(&row.blockId)).as_slice()
        && psio::to_pssz(&row).as_slice() == value
}

/// What a node says of a row of the write-only database (1) that a
/// snapshot holds and it does not take: the text is followed by the row's
/// key in upper-case hex.
pub const NOT_A_NAMED_CHUNK: &str = "the snapshot holds a row of the write-only database that is not the bytes of a chunk its state names: key ";

/// What a node says of a row of the file store's table of chunks, in the
/// state of a snapshot or in its own, that is not a row of that table
/// (no write of the store made it): the text is followed by the row's key
/// in upper-case hex.
pub const NOT_A_CHUNK_ROW: &str =
    "the state holds, in the file store's table of chunks, a row that is not a chunk's: key ";

// THE ROWS OF THE WRITE-ONLY DATABASE A SNAPSHOT HOLDS
// (gofractally/psibase#3522): the bytes of every chunk that the
// snapshot's own state names in the file store's replicated tier, and no
// other row of that database.
//
// The pages of every app, and the client plugins, are files of that tier:
// a chunk's small row (its hash, size, count and tier) is a row of
// `service`, under the state checksum the producers sign, and its bytes
// are a row of the write-only database, which no transaction reads and
// which the checksum does not cover. A state without those bytes names
// files it cannot serve. So a snapshot carries them, and what holds them
// true is the state itself: each is the bytes of a chunk a signed row
// names, by its hash.
//
// Every other row of that database is a node's own (its history index):
// never written to a snapshot, never taken from one.
//
// What the store's rows are is the store's own format
// (`psibase::files_format::stored_chunk`): which rows a chunk has, their
// keys, how the small row is read, which database the bytes of a tier are
// in, and the check of bytes against their hash. Nothing of it is written
// in the node a second time. (In the tree the small row is declared
// twice: by the format's reader, which the node uses, and by the
// service's table of chunks. A test of the service that needs no chain,
// and the format's vectors, hold the two together.)

/// The account of the file store, as the store's format takes it.
fn file_store() -> u64 {
    psibase::services::ipfs::SERVICE.value
}

/// The database the bytes of a chunk of the replicated tier are in: the
/// one the store's format names for that tier.
pub fn replicated_bytes_db() -> DbId {
    use psibase::files_format::{stored_chunk, REPLICATED};
    DbId::from_u32(stored_chunk::data_db(REPLICATED))
        .expect("the store's format names its databases by the chain's numbers")
}

fn key_in_hex(key: &[u8]) -> String {
    key.iter().map(|b| format!("{b:02X}")).collect()
}

fn chunk_id(hash: &Checksum256) -> psibase::files_format::Cid {
    psibase::files_format::Cid::raw((*hash).into())
}

/// The row of the store's table of chunks that `value` is, under `key`.
fn chunk_row_of(key: &[u8], value: &[u8]) -> Result<psibase::files_format::stored_chunk::Row> {
    use psibase::files_format::stored_chunk;
    stored_chunk::read_row(value)
        .filter(|row| stored_chunk::row_key(file_store(), &row.hash) == key)
        .ok_or_else(|| Error::msg(format!("{NOT_A_CHUNK_ROW}{}", key_in_hex(key))))
}

/// The chunks the state names in the file store's replicated tier: every
/// row of the store's table of chunks with that tier, WHATEVER ITS COUNT
/// (a chunk nothing holds any more has its rows until the store releases
/// it, in a later block, on every node alike), in the order of the keys.
/// `each` is given the row and says whether to go on.
fn replicated_chunks(
    database: &Database,
    each: &mut dyn FnMut(&psibase::files_format::stored_chunk::Row) -> Result<bool>,
) -> Result<()> {
    use psibase::files_format::{stored_chunk, REPLICATED};
    let prefix = stored_chunk::row_prefix(file_store());
    let mut key = prefix.clone();
    while let Some(kv) = database.kv_greater_equal_raw(DbId::Service, &key, prefix.len())? {
        let row = chunk_row_of(&kv.key, &kv.value)?;
        if row.tier == REPLICATED && !each(&row)? {
            break;
        }
        key = kv.key;
        key.push(0);
    }
    Ok(())
}

/// What is wrong with `value` as the bytes of the chunk of `row`: the
/// length the state gives first, then the store's own check.
fn not_its_bytes(row: &psibase::files_format::stored_chunk::Row, value: &[u8]) -> Option<String> {
    if value.len() as u64 != u64::from(row.size) {
        return Some(format!(
            "the state says it has {} bytes and these are {}",
            row.size,
            value.len()
        ));
    }
    psibase::files_format::stored_chunk::fault(&row.hash, value).map(str::to_string)
}

/// FOR WHOEVER WRITES A SNAPSHOT: the rows of the write-only database
/// the state of `database` names, in the order of their keys, each read
/// from this node's database and checked before `each` is given its key
/// and value. A chunk the state names whose bytes this node does not
/// have, or has wrong, is an error that names the chunk: no snapshot can
/// be made of such a node.
///
/// `database`: the state, with a session open that reads it.
pub fn named_write_only_rows(
    database: &Database,
    each: &mut dyn FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<()> {
    replicated_chunks(database, &mut |row| {
        let key = psibase::files_format::stored_chunk::data_key(file_store(), &row.hash);
        let Some(value) = database.kv_get_raw(replicated_bytes_db(), &key)? else {
            return Err(Error::msg(format!(
                "the state names chunk {} in the file store's replicated tier and this node does not have its bytes",
                chunk_id(&row.hash.into())
            )));
        };
        if let Some(words) = not_its_bytes(row, &value) {
            return Err(Error::msg(format!(
                "this node's bytes for chunk {} are not that chunk's: {words}",
                chunk_id(&row.hash.into())
            )));
        }
        each(&key, &value)?;
        Ok(true)
    })
}

/// FOR WHOEVER LOADS A SNAPSHOT: whether a row of the write-only database
/// the snapshot holds is one its state names. `key` is the whole key of a
/// chunk's bytes in the file store, the state's `service` rows (in
/// `database` by now) hold that chunk's small row with the replicated
/// tier, and `value` is that chunk's bytes: of the length the row gives
/// and with the hash that names them. Anything else is refused, in words
/// that give the key or name the chunk.
pub fn check_named_write_only_row(database: &Database, key: &[u8], value: &[u8]) -> Result<()> {
    use psibase::files_format::{stored_chunk, REPLICATED};
    let not_named = || Error::msg(format!("{NOT_A_NAMED_CHUNK}{}", key_in_hex(key)));
    let hash = stored_chunk::hash_of_data_key(file_store(), key).ok_or_else(not_named)?;
    let row_key = stored_chunk::row_key(file_store(), &hash);
    let row = match database.kv_get_raw(DbId::Service, &row_key)? {
        Some(value) => chunk_row_of(&row_key, &value)?,
        None => return Err(not_named()),
    };
    if row.tier != REPLICATED {
        return Err(not_named());
    }
    match not_its_bytes(&row, value) {
        Some(words) => Err(Error::msg(format!(
            "the snapshot's bytes for chunk {} are not that chunk's: {words}",
            chunk_id(&hash.into())
        ))),
        None => Ok(()),
    }
}

/// How many rows of the write-only database the state names.
pub fn replicated_chunk_count(database: &Database) -> Result<u64> {
    let mut count = 0;
    replicated_chunks(database, &mut |_| {
        count += 1;
        Ok(true)
    })?;
    Ok(count)
}

/// The first chunk, in the order of the keys, that the state names in the
/// replicated tier and for which `database` has NO ROW of bytes; none when
/// it has a row for each. It finds a row that is not there, not a row
/// that is wrong: the bytes are not read. That is enough for a load, which
/// held each row to its chunk as it came ([`check_named_write_only_row`]).
/// Whoever must know that the bytes are the chunk's asks
/// [`named_write_only_rows`], which reads and checks every one.
pub fn first_replicated_chunk_without_bytes(database: &Database) -> Result<Option<Checksum256>> {
    let mut first = None;
    replicated_chunks(database, &mut |row| {
        let key = psibase::files_format::stored_chunk::data_key(file_store(), &row.hash);
        if database.kv_contains(replicated_bytes_db(), &key)? {
            return Ok(true);
        }
        first = Some(row.hash);
        Ok(false)
    })?;
    Ok(first.map(Into::into))
}

/// What a node says of a header given with a snapshot (a file's block
/// log, the headers a peer sends before the parts, the headers of the
/// proof a join by deltas comes with) that is the neighbour of another
/// block it was given, or of one the node holds, or of the snapshot's
/// block, and is not the block before it: the text is followed by the
/// number of the block that the next one does not build on.
///
/// Only neighbours can be held to this: a header carries the id of the
/// block before it and nothing of the blocks further back, and the
/// headers given are not every block (gofractally/psibase#2502).
pub const HEADER_DOES_NOT_LINK: &str =
    "a header of the snapshot does not link to the block after it: block ";

/// The block of a header given with a snapshot is its header and nothing
/// else: `transactions` and `subjectiveData` the empty list, `proofHash`
/// 32 zero bytes, `proofs`, `failedEvents` and `deltaCommits` absent (not
/// present and empty either). Packed, such a block is its header and
/// [`HEADER_ONLY_BLOCK_BYTES`] more. Both senders send exactly that
/// (gofractally/psibase#2503).
pub const HEADER_CARRIES_BODY: &str = "a header of a snapshot transfer carries a block's body";
/// The size of a packed block with nothing but its header, without the
/// header: the size of its fixed part (4), three offsets (12) and the
/// hash of the proofs (32).
pub const HEADER_ONLY_BLOCK_BYTES: usize = 48;

/// What one light validator may hold for the headers pushed since the
/// last end of a change it verified
/// ([`LightHeaderState::bytes_since_verified`]): for each header, its
/// packed header, its signature, and its consensus data if that is kept
/// (data that is dropped counts nothing).
pub const MAX_UNVERIFIED_HEADER_BYTES: u64 = 32 << 20;
pub const HEADERS_OVER_BUDGET: &str = "the headers of this snapshot transfer since the last verified change are more than a transfer may hold";

/// C++ `LightHeaderState`: what a node that has only headers knows about
/// the producers: enough to follow consensus changes up to a snapshot.
pub struct LightHeaderState {
    pub prev_block_num: BlockNum,
    pub producers: Rc<ProducerSet>,
    pub next_producers: Option<Rc<ProducerSet>>,
    pub pending_blocks: Vec<Xid>,

    pub state: JointConsensus,
    pub state_hash: Checksum256,
    pub consensus_change_ready: bool,

    /// The chain state the headers (and then the snapshot's rows) are
    /// written on: the state of the block the node had committed.
    pub revision: ConstRevisionPtr,

    /// Rust only: the node's light records as the headers accepted so far
    /// give them (`LIGHT-RECORDS.md`). Written if the snapshot is applied.
    pub records: PendingLightRecords,

    /// Rust only: the last block the validator knows the id of (the block
    /// it started from, then the last header pushed): the header of the
    /// next number must build on it ([`HEADER_DOES_NOT_LINK`]). `None`:
    /// nothing is known (a validator made for one record).
    pub last_header: Option<(BlockNum, Checksum256)>,

    /// Rust and C++ alike: what is held for the headers pushed since the
    /// last end of a change that was verified (from the start, before the
    /// first): each one's packed header, signature and kept consensus
    /// data. Never above [`MAX_UNVERIFIED_HEADER_BYTES`].
    pub bytes_since_verified: u64,
}

impl LightHeaderState {
    /// Holds the header of block `num` whose `previous` is `previous` to
    /// the last block known, if it is the next number.
    pub fn check_link(&self, num: BlockNum, previous: &Checksum256) -> Result<()> {
        match &self.last_header {
            Some((last, id)) if last.checked_add(1) == Some(num) && id != previous => {
                Err(Error::msg(format!("{HEADER_DOES_NOT_LINK}{last}")))
            }
            _ => Ok(()),
        }
    }
}

/// C++ `sha256(JointConsensus)`: what a header's `consensusState` commits to.
pub fn consensus_state_hash(state: &JointConsensus) -> Checksum256 {
    psibase::sha256(&psio::to_pssz(state))
}

/// What `LightHeaderState::push` asks the consensus algorithm (C++
/// `consensus.light_verify(state, info, block)`): verify the header that
/// ends joint consensus and return the block it commits.
pub type LightVerify<'a> =
    &'a mut dyn FnMut(&ForkDb, &LightHeaderState, &BlockInfo, &SignedBlock) -> Result<BlockNum>;

impl LightHeaderState {
    pub fn new(context: &SystemContext, base: &BlockHeaderState) -> Result<LightHeaderState> {
        let mut state = base.read_state(context)?;
        let mut state_hash = consensus_state_hash(&state);
        if let Some(next) = &state.next {
            if base.info.header.commitNum >= next.blockNum {
                state.current = state.next.take().expect("checked").consensus;
                state_hash = consensus_state_hash(&state);
            }
        }
        Ok(LightHeaderState {
            prev_block_num: base.block_num(),
            producers: base.producers.clone(),
            next_producers: base.next_producers.clone(),
            pending_blocks: Vec::new(),
            state,
            state_hash,
            consensus_change_ready: false,
            revision: base
                .revision
                .clone()
                .ok_or_else(|| Error::msg("the state of the block is not known"))?,
            records: PendingLightRecords::default(),
            last_header: Some((base.block_num(), *base.block_id())),
            bytes_since_verified: 0,
        })
    }

    pub fn maybe_advance(&mut self) {
        if self.consensus_change_ready {
            // (C++: `state.next` is dereferenced; it is set whenever
            // `consensusChangeReady` is.)
            if let Some(next) = self.state.next.take() {
                self.state.current = next.consensus;
            }
            self.state_hash = consensus_state_hash(&self.state);
            self.pending_blocks.clear();
            if let Some(next_producers) = self.next_producers.take() {
                self.producers = next_producers;
            }
            self.consensus_change_ready = false;
        }
    }
}

/// C++ `SnapshotLoader::KeyRange`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRange {
    pub low: Vec<u8>,
    pub high: Vec<u8>,
}

/// C++ `SnapshotLoader::KeyRanges`: sorted, non-overlapping. An empty
/// `high` is the end of the database.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyRanges {
    pub ranges: Vec<KeyRange>,
}

impl KeyRanges {
    /// returns false if the new range overlaps with an existing range
    pub fn add(&mut self, low: Vec<u8>, high: Vec<u8>) -> bool {
        // std::ranges::lower_bound(ranges, low, blob_less{}, &KeyRange::low)
        let pos = self.ranges.partition_point(|r| r.low < low);
        if pos != 0 {
            let prev = pos - 1;
            if self.ranges[prev].high.is_empty() {
                return false;
            }
            match low.cmp(&self.ranges[prev].high) {
                std::cmp::Ordering::Equal => {
                    if pos != self.ranges.len() {
                        if high.is_empty() {
                            return false;
                        }
                        match high.cmp(&self.ranges[pos].low) {
                            std::cmp::Ordering::Equal => {
                                // merge both
                                // (C++: `prev->high = std::move(pos->high)`,
                                // erase, and then falls through to "merge
                                // left", which sets `prev->high = high`: the
                                // merged range ends at the new part's end
                                // instead of at the right neighbour's. See
                                // the crate's NOTES.md, "In the C++".)
                                let right = self.ranges.remove(pos);
                                self.ranges[prev].high = right.high;
                            }
                            std::cmp::Ordering::Greater => return false,
                            std::cmp::Ordering::Less => {}
                        }
                    }
                    // merge left
                    self.ranges[prev].high = high;
                    return true;
                }
                std::cmp::Ordering::Less => return false,
                std::cmp::Ordering::Greater => {}
            }
        }
        if pos != self.ranges.len() {
            if high.is_empty() {
                return false;
            }
            match high.cmp(&self.ranges[pos].low) {
                std::cmp::Ordering::Equal => {
                    // merge right
                    self.ranges[pos].low = low;
                    return true;
                }
                std::cmp::Ordering::Greater => return false,
                std::cmp::Ordering::Less => {}
            }
        }
        // insert new range
        self.ranges.insert(pos, KeyRange { low, high });
        true
    }

    pub fn complete(&self) -> bool {
        self.ranges.len() == 1 && self.ranges[0].low.is_empty() && self.ranges[0].high.is_empty()
    }
}

/// C++ `SnapshotLoader`: the rows of a snapshot as they arrive, written on
/// the light validator's revision.
pub struct SnapshotLoader {
    pub block_id: Checksum256,
    pub revision: ConstRevisionPtr,
    pub service_keys: KeyRanges,
    pub native_keys: KeyRanges,
    pub merkle_keys: KeyRanges,
    /// Rust only: the `events` databases of index threads 1 to 3
    /// (`SNAPSHOT_EVENTS_DBS`). One that is empty has no part.
    pub events_keys: [KeyRanges; 3],
    /// (C++ `std::unique_ptr<LightHeaderState> validator`. `None` only
    /// after the connection took it back, `start_receive_fast_forward`.)
    pub validator: Option<Box<LightHeaderState>>,
    /// Whether this node's own merkle rows and tree are gone from `revision`.
    merkle_cleared: bool,
    /// Rust only, for reports.
    pub rows: u64,
    pub bytes: u64,
}

impl SnapshotLoader {
    pub fn new(state: Box<LightHeaderState>, block_id: Checksum256) -> SnapshotLoader {
        SnapshotLoader {
            block_id,
            revision: state.revision.clone(),
            service_keys: KeyRanges::default(),
            native_keys: KeyRanges::default(),
            merkle_keys: KeyRanges::default(),
            events_keys: Default::default(),
            validator: Some(state),
            merkle_cleared: false,
            rows: 0,
            bytes: 0,
        }
    }

    fn get_ranges(&mut self, db: u32) -> Result<(DbId, &mut KeyRanges)> {
        match DbId::from_u32(db) {
            Some(DbId::Service) => Ok((DbId::Service, &mut self.service_keys)),
            Some(DbId::Native) => Ok((DbId::Native, &mut self.native_keys)),
            Some(DbId::MerkleRows) => Ok((DbId::MerkleRows, &mut self.merkle_keys)),
            Some(db @ (DbId::Events1 | DbId::Events2 | DbId::Events3)) => {
                let thread = db.events_thread().expect("an events database") as usize;
                Ok((db, &mut self.events_keys[thread - 1]))
            }
            _ => Err(Error::msg("Wrong database in snapshot")),
        }
    }

    /// A part of the node's own database: no part of it is a part of a
    /// snapshot (nothing signed covers it). Said with the words of the
    /// loader of a snapshot file, of the first row of the part.
    fn refuse_own_rows<'a>(
        db: u32,
        low: &[u8],
        mut rows: impl Iterator<Item = (&'a [u8], &'a [u8])>,
    ) -> Result<()> {
        if db == DbId::NativeSubjective as u32 {
            let key = rows.next().map_or(low, |(key, _)| key);
            let hex: String = key.iter().map(|b| format!("{b:02X}")).collect();
            return Err(Error::msg(format!("{NOT_BLOCK_DATA}{hex}")));
        }
        Ok(())
    }

    /// `db` is the number as it is in the message: anything but `service`
    /// and `native` is refused here, as in the C++.
    pub fn add<'a>(
        &mut self,
        system_context: &SystemContext,
        writer: &WriterPtr,
        db: u32,
        low: Vec<u8>,
        high: Vec<u8>,
        rows: impl Iterator<Item = (&'a [u8], &'a [u8])>,
    ) -> Result<()> {
        let mut rows = rows.peekable();
        Self::refuse_own_rows(db, &low, rows.peek().copied().into_iter())?;
        // TODO (C++): consider allowing overlapping ranges, but verify that
        // the contents are identical.
        let (db, ranges) = self.get_ranges(db)?;
        if !ranges.add(low, high) {
            return Err(Error::msg("Snapshot parts overlap"));
        }
        let database = Database::new(
            system_context.shared_database.clone(),
            self.revision.clone(),
        );
        let _session = database.start_write(writer.clone())?;
        // With a tree of this node's own, the state root would be made from
        // that tree and the few paths written since, and no other row that
        // came would be looked at. Without one it is made from all rows.
        if !std::mem::replace(&mut self.merkle_cleared, true) {
            for db in [DbId::MerkleRows, DbId::MerkleTree] {
                while let Some(row) = database.kv_greater_equal_raw(db, &[], 0)? {
                    database.kv_remove_raw(db, &row.key)?;
                }
            }
        }
        for (key, value) in rows {
            database.kv_put_raw(db, key, value)?;
            self.rows += 1;
            self.bytes += (key.len() + value.len()) as u64;
        }
        self.revision = database.get_modified_revision()?;
        Ok(())
    }

    pub fn complete(&self) -> bool {
        // (an `events` database that is empty is not sent: no part of it,
        // or all of it. What is missing shows in the checksum.)
        self.service_keys.complete()
            && self.native_keys.complete()
            && self.merkle_keys.complete()
            && self
                .events_keys
                .iter()
                .all(|keys| keys.ranges.is_empty() || keys.complete())
    }
}

/// One `SnapshotPartMessage` worth of rows (C++ the out-parameters of
/// `SnapshotSender::next`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotPart {
    pub db: DbId,
    pub low: Vec<u8>,
    pub high: Vec<u8>,
    pub rows: Vec<(Vec<u8>, Vec<u8>)>,
}

/// C++ `SnapshotSender`: walks `service` and then `native` of a revision in
/// parts of about a mebibyte.
pub struct SnapshotSender {
    pub current_key: Vec<u8>,
    /// `None`: C++ `nullDb`, everything was sent.
    pub current_db: Option<DbId>,
    database: Database,
}

impl SnapshotSender {
    pub const LIMIT: usize = 1024 * 1024;

    pub fn new(context: &SystemContext, revision: ConstRevisionPtr) -> SnapshotSender {
        SnapshotSender {
            current_key: Vec::new(),
            current_db: Some(DbId::Service),
            database: Database::new(context.shared_database.clone(), revision),
        }
    }

    /// The database after `db`: `service`, `native`, the merkle rows, then each `events`
    /// database of index threads 1 to 3 that has a row.
    fn after(&self, db: DbId) -> Result<Option<DbId>> {
        let rest: &[DbId] = match db {
            DbId::Service => return Ok(Some(DbId::Native)),
            DbId::Native => return Ok(Some(DbId::MerkleRows)),
            DbId::MerkleRows => &SNAPSHOT_EVENTS_DBS,
            DbId::Events1 => &SNAPSHOT_EVENTS_DBS[1..],
            DbId::Events2 => &SNAPSHOT_EVENTS_DBS[2..],
            _ => &[],
        };
        for db in rest {
            let mut any = false;
            events_rows(&self.database, *db, &[], &mut |_, _| {
                any = true;
                Ok(false)
            })?;
            if any {
                return Ok(Some(*db));
            }
        }
        Ok(None)
    }

    // (not an Iterator: reading can fail)
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<Option<SnapshotPart>> {
        let Some(db) = self.current_db else {
            return Ok(None);
        };
        let low = self.current_key.clone();
        let mut rows = Vec::new();
        let mut total_size = 0usize;
        {
            let _session = self.database.start_read()?;
            while total_size < Self::LIMIT {
                let mut found = None;
                if db.events_thread().is_some() {
                    events_rows(&self.database, db, &self.current_key, &mut |key, value| {
                        found = Some((key.to_vec(), value.to_vec()));
                        Ok(false)
                    })?;
                } else if let Some(row) =
                    self.database
                        .kv_greater_equal_raw(db, &self.current_key, 0)?
                {
                    found = Some((row.key, row.value));
                }
                if let Some((key, value)) = found {
                    self.current_key.clone_from(&key);
                    total_size += key.len() + value.len() + 16;
                    rows.push((key, value));
                } else {
                    self.current_key.clear();
                    self.current_db = self.after(db)?;
                    break;
                }
                self.current_key.push(0);
            }
        }
        Ok(Some(SnapshotPart {
            db,
            low,
            high: self.current_key.clone(),
            rows,
        }))
    }
}

impl BlockHeaderState {
    /// C++ `BlockHeaderState(SystemContext*, SnapshotLoader&&)`: the state
    /// of the block a snapshot holds.
    fn from_snapshot(
        system_context: &SystemContext,
        loader: &SnapshotLoader,
    ) -> Result<BlockHeaderState> {
        let validator = loader
            .validator
            .as_ref()
            .ok_or_else(|| Error::msg("the snapshot has no validator"))?;
        let db = Database::new(
            system_context.shared_database.clone(),
            loader.revision.clone(),
        );
        let _session = db.start_read()?;
        let head = read_status(&db)?.and_then(|status| status.head);
        let Some(info) = head else {
            return Err(Error::msg("Invalid status row in snapshot"));
        };
        Ok(BlockHeaderState {
            info,
            revision: Some(loader.revision.clone()),
            producers: validator.producers.clone(),
            next_producers: validator.next_producers.clone(),
            next_producers_block_num: validator
                .state
                .next
                .as_ref()
                .map_or(0, |next| next.blockNum),
            invalid: false,
        })
    }
}

impl ForkDb {
    /// C++ `light_validate`: a validator that starts at the committed block.
    pub fn light_validate(&self) -> Result<LightHeaderState> {
        let id = self.get_block_id(self.commit_index)?;
        let base = self
            .states
            .get(&id)
            .ok_or_else(|| Error::msg("the committed block has no state"))?;
        LightHeaderState::new(&self.system_context, base)
    }

    /// C++ `push_light_header` → `LightHeaderState::push`. `packed`: the
    /// `SignedBlock` as it arrived (its transactions are empty).
    pub fn push_light_header(
        &self,
        state: &mut LightHeaderState,
        block: &SignedBlock,
        packed: &[u8],
        light_verify: LightVerify<'_>,
    ) -> Result<()> {
        // P: `packed` is the signed block as it came (`block` was read from
        // it, exactly: L3). The id, the light record's header and the
        // block log's row are of those bytes, not of the block packed
        // again.
        let received_header = psibase::packed_signed_block_header_bytes(packed)
            .map_err(|e| Error::msg(format!("block header: {e}")))?;
        let info = BlockInfo {
            blockId: psibase::packed_header_block_id(received_header)
                .map_err(|e| Error::msg(format!("block header: {e}")))?,
            header: block.block.header.clone(),
        };
        // The initial state used to contruct the light validator
        // might be ahead of the point that the peer starts sending.
        let body = &block.block;
        let block_bytes = psibase::packed_signed_block_block_bytes(packed)
            .map_err(|e| Error::msg(format!("block header: {e}")))?;
        check(
            body.transactions.is_empty()
                && body.subjectiveData.is_empty()
                && body.proofHash == Checksum256::default()
                && body.proofs.is_none()
                && body.failedEvents.is_none()
                && body.deltaCommits.is_none()
                && block_bytes.len() == received_header.len() + HEADER_ONLY_BLOCK_BYTES,
            HEADER_CARRIES_BODY,
        )?;
        if info.header.blockNum <= state.prev_block_num {
            return Ok(());
        }
        state.check_link(info.header.blockNum, &info.header.previous)?;
        state.maybe_advance();
        if let Some(new_consensus) = &info.header.newConsensus {
            check(
                state.next_producers.is_none(),
                crate::header_validation::CHANGE_PENDING,
            )?;
            crate::header_validation::check_consensus_change(&state.state.current, new_consensus)?;
            let next_producers = Rc::new(ProducerSet::of_consensus(new_consensus));
            // (C++ dereferences `producers->authState`.)
            let auth_state = state
                .producers
                .auth_state()
                .ok_or_else(|| Error::msg("Auth services not loaded"))?;
            *next_producers.auth_state.borrow_mut() = Some(BlockAuthState::next(
                &self.system_context,
                &self.writer,
                &auth_state,
                &info.header,
            )?);
            state.next_producers = Some(next_producers);
            state.state.next = Some(nt::PendingConsensus {
                consensus: new_consensus.clone(),
                blockNum: info.header.blockNum,
            });
            state.state_hash = consensus_state_hash(&state.state);
        }
        check(
            state.state_hash == info.header.consensusState,
            "consensus state does not match",
        )?;
        // Rust only: the node's light records (`light_records`).
        let header_bytes = psibase::header_without_auth_code(received_header)
            .map_err(|e| Error::msg(format!("block header: {e}")))?
            .into_owned();
        if info.header.blockNum == 2 {
            state.records.first_block = Some(header_bytes.clone());
        }
        if state.state.next.is_some() {
            state.pending_blocks.push(Xid {
                id: info.blockId,
                num: info.header.blockNum,
            });
            state
                .records
                .headers
                .insert(info.header.blockNum, header_bytes);
        }
        // Whether the header's consensus data has passed the check the
        // data of the end of a change gets: under BFT, a `BlockConfirm`
        // of one of the blocks of the pending change by the producers
        // before and the producers after. Only such data is kept (below).
        let bft = state.producers.algorithm == ConsensusAlgorithm::Bft;
        let mut data_holds = false;
        if let Some(start) = state.state.next.as_ref().map(|next| next.blockNum) {
            if info.header.commitNum < start {
                // A header of a change that is pending and that does not
                // end it (the block that announces it, the block that is
                // committed, every block up to a snapshot taken inside
                // the change): its data is held to the same check, and
                // dropped if it does not pass. It never refuses the
                // header.
                data_holds = bft
                    && block.auxConsensusData.is_some()
                    && light_verify(self, state, &info, block).is_ok();
            }
            if info.header.commitNum >= start {
                let commit = light_verify(self, state, &info, block)?;
                data_holds = bft;
                self.derive_producer_change(state, start, commit, &info, block)?;
                state.consensus_change_ready = true;
                let change_row = nt::ConsensusChangeRow {
                    start,
                    commit,
                    end: info.header.blockNum,
                };
                // (kept with the validator; written when what the
                // headers lead to is verified)
                state
                    .records
                    .own_rows
                    .push((psio::to_key(&change_row.key()), psio::to_pssz(&change_row)));
            }
        }
        // What is held for this header, in memory and on the validator's
        // own revision: the header, the signature and the data if it is
        // kept. A verified end starts the count again.
        if state.consensus_change_ready {
            state.bytes_since_verified = 0;
        } else {
            let kept = block
                .auxConsensusData
                .as_ref()
                .filter(|_| data_holds)
                .map_or(0, Vec::len);
            state.bytes_since_verified = state
                .bytes_since_verified
                .saturating_add((received_header.len() + block.signature.len() + kept) as u64);
            check(
                state.bytes_since_verified <= MAX_UNVERIFIED_HEADER_BYTES,
                HEADERS_OVER_BUDGET,
            )?;
        }
        state.prev_block_num = info.header.blockNum;
        state.last_header = Some((info.header.blockNum, info.blockId));
        let block_num_key = psio::to_key(&info.header.blockNum);
        let database = Database::new(
            self.system_context.shared_database.clone(),
            state.revision.clone(),
        );
        let _session = database.start_write(self.writer.clone())?;
        let row = psibase::packed_signed_block_block_bytes(packed)
            .and_then(psibase::stored_from_packed)
            .map_err(|e| Error::msg(format!("block header: {e}")))?;
        database.put_block_row(info.header.blockNum, &row)?;
        if !block.signature.is_empty() {
            database.kv_put_raw(
                DbId::BlockProof,
                &block_num_key,
                &psio::to_pssz(&block.signature),
            )?;
        }
        // The consensus data of a header is kept only if it passed that
        // check: the end of a change (verified above, as always), and a
        // header of a pending change whose data is a confirm of one of
        // its blocks. A joiner needs the second kind: the block it makes
        // next carries the data of the block it commits, which after a
        // snapshot inside a change is the snapshot's block, and a block
        // that ends the change without it is refused by every node.
        // Every other header's data is dropped here, when the header is
        // pushed: nothing a peer sends is held unverified, and what is
        // held does not grow with the headers it sends
        // (gofractally/psibase#2502, #2503).
        if let Some(aux) = block.auxConsensusData.as_ref().filter(|_| data_holds) {
            let row = nt::BlockDataRow {
                blockId: info.blockId,
                auxConsensusData: Some(aux.clone()),
            };
            // The data of this header's block, under its key, and no
            // other row of the node's own database: the rule of a
            // snapshot file ([`is_block_data_of`]) holds by how the row
            // is made. Kept with the validator until what the headers
            // lead to is verified.
            state
                .records
                .own_rows
                .push((psio::to_key(&row.key()), psio::to_pssz(&row)));
        }
        state.revision = database.get_modified_revision()?;
        Ok(())
    }

    /// Rust only: the record of the producer change the light check has
    /// just accepted the end of, from the headers that were pushed (or,
    /// for a header from before the validator started, the node's own).
    fn derive_producer_change(
        &self,
        state: &mut LightHeaderState,
        start: BlockNum,
        commit: BlockNum,
        end: &BlockInfo,
        block: &SignedBlock,
    ) -> Result<()> {
        let header_of = |num: BlockNum| -> Result<Vec<u8>> {
            if let Some(bytes) = state.records.headers.get(&num) {
                return Ok(bytes.clone());
            }
            match self.get_block_by_num(num)? {
                Some(own) => light_header_of(&own),
                None => Err(Error::msg(format!(
                    "Missing header of block {num} of the producer change {start}..{}",
                    end.header.blockNum
                ))),
            }
        };
        let (proof_kind, proof) = match state.producers.algorithm {
            ConsensusAlgorithm::Bft => (
                psibase::ProducerChangeRecord::BLOCK_CONFIRM,
                block
                    .auxConsensusData
                    .clone()
                    .ok_or_else(|| Error::msg("Consensus data missing for producer change"))?,
            ),
            ConsensusAlgorithm::Cft => (
                psibase::ProducerChangeRecord::END_SIGNATURE,
                block.signature.clone(),
            ),
        };
        let record = psibase::ProducerChangeRecord {
            start,
            commit,
            end: end.header.blockNum,
            startHeader: header_of(start)?,
            commitHeader: header_of(commit)?,
            endHeader: header_of(end.header.blockNum)?,
            proofKind: proof_kind,
            proof,
            // (The headers a snapshot comes with end at the change.)
            finality: None,
        };
        check_producer_change_shape(&record)?;
        if record.proofKind == psibase::ProducerChangeRecord::BLOCK_CONFIRM {
            state.records.confirms.push((commit, record.proof.clone()));
        }
        state.records.changes.push(record);
        state.records.headers.clear();
        Ok(())
    }

    /// Every `ConsensusChangeRow` this node has, by `start`.
    fn consensus_changes(&self) -> Result<Vec<nt::ConsensusChangeRow>> {
        let mut rows = Vec::new();
        let mut bad = false;
        self.system_context.shared_database.kv_scan_subjective(
            &self.writer,
            nt::ConsensusChangeRow::DB,
            &psio::to_key(&nt::consensus_change_prefix()),
            |_, value| match psio::from_pssz::<nt::ConsensusChangeRow>(value) {
                Ok(row) => rows.push(row),
                Err(_) => bad = true,
            },
        )?;
        check(!bad, "ConsensusChangeRow has invalid format")?;
        Ok(rows)
    }

    /// C++ `get_next_light_header_num`: the next block after `prev` whose
    /// header a light validator needs: the start, the committed block or
    /// the end of a consensus change.
    pub fn get_next_light_header_num(
        &self,
        prev: BlockNum,
        snapshot_id: &Checksum256,
    ) -> Result<Option<BlockNum>> {
        // If the snapshot is in joint consensus, send all the headers after
        // the new producers were set.
        {
            let revision = self
                .system_context
                .shared_database
                .get_revision(&self.writer, snapshot_id)?;
            let status = self.get_status(revision)?;
            if let Some(next) = &status.consensus.next {
                if next.blockNum <= prev {
                    return Ok(Some(prev + 1));
                }
            }
        }
        // (C++: `kvLessThanRaw` and `kvGreaterEqualRaw` at the key of
        // `prev + 1`; the rows are few, so they are all read.)
        let rows = self.consensus_changes()?;
        if let Some(value) = rows.iter().rev().find(|row| row.start <= prev) {
            if value.start > prev {
                return Ok(Some(value.start));
            }
            if value.commit > prev {
                return Ok(Some(value.commit));
            }
            if value.end > prev {
                return Ok(Some(value.end));
            }
        }
        if let Some(value) = rows.iter().find(|row| row.start > prev) {
            return Ok(Some(value.start));
        }
        Ok(None)
    }

    /// C++ `start_snapshot`.
    pub fn start_snapshot(
        &self,
        mut state: Box<LightHeaderState>,
        block_id: &Checksum256,
    ) -> SnapshotLoader {
        if get_block_num(block_id) > state.prev_block_num {
            state.maybe_advance();
        }
        SnapshotLoader::new(state, *block_id)
    }

    /// C++ `add_to_snapshot`.
    pub fn add_to_snapshot<'a>(
        &self,
        loader: &mut SnapshotLoader,
        db: u32,
        low: Vec<u8>,
        high: Vec<u8>,
        rows: impl Iterator<Item = (&'a [u8], &'a [u8])>,
    ) -> Result<()> {
        loader.add(&self.system_context, &self.writer, db, low, high, rows)
    }

    /// The node's directory (`--database`, C++ `db_path`): where the node
    /// keeps the files that are its own and not chain state (the config,
    /// the secrets, the producer's consensus record). The store itself is
    /// its `state` subdirectory (`SharedDatabaseImpl::open`); a temporary
    /// database is a directory of its own.
    pub fn database_directory(&self) -> std::path::PathBuf {
        let store = self.system_context.shared_database.directory();
        match (store.file_name(), store.parent()) {
            (Some(name), Some(parent)) if name == "state" => parent.to_path_buf(),
            _ => store,
        }
    }

    /// The database's sync level (`database-sync`): what else the node
    /// keeps in its directory is forced to the disk where the database is.
    pub fn database_sync(&self) -> psinode_storage::Durability {
        self.system_context.shared_database.sync()
    }

    /// C++ `ForkDb::chainId`: the id of the chain (the id of its first
    /// block, `StatusRow::chainId`), or zero while this node has no block
    /// of it. A node that started from a snapshot has it with the
    /// snapshot's state.
    pub fn chain_id(&self) -> Result<Checksum256> {
        let head = self.head_state();
        if *head.block_id() == Checksum256::default() {
            return Ok(Checksum256::default());
        }
        if let Some(revision) = head.revision.clone() {
            let db = Database::new(self.system_context.shared_database.clone(), revision);
            let _session = db.start_read()?;
            if let Some(status) = read_status(&db)? {
                return Ok(status.chainId);
            }
        }
        // (Only a chain that is not executed has no status row:
        // `new_for_test`. Its first block is block 2.)
        self.get_block_id(2)
    }

    /// C++ `ForkDb::verifySnapshotSignatures`: the signatures that come
    /// with a snapshot, each one valid and by a producer of `producers`,
    /// and together from at least the weak threshold of them.
    ///
    /// The threshold is a number of distinct producers, so they are
    /// counted, not the signatures: one producer's signature repeated must
    /// not verify a snapshot. No order is required. The list is the
    /// `SnapshotRow` of the sender, which holds the signatures in the order
    /// they arrived (`on_state_checksum`, `on_state_signature`), or in the
    /// order of a snapshot file, where a producer can also appear twice
    /// (`psibase create-snapshot -s`). `load-snapshot` counts the same way.
    pub fn verify_snapshot_signatures(
        &self,
        producers: &ProducerSet,
        hash: &StateChecksum,
        signatures: &[StateSignature],
    ) -> Result<()> {
        let preimage = psibase::snapshot::StateSignatureInfo::new(hash);
        let mut signers: Vec<AccountNumber> = Vec::with_capacity(signatures.len());
        for sig in signatures {
            if producers
                .get_index_with_claim(sig.account, &sig.claim)
                .is_none()
            {
                return Err(Error::msg(format!("Not a producer {}", sig.account)));
            }
            let auth_state = producers
                .auth_state()
                .ok_or_else(|| Error::msg("Auth services not loaded"))?
                .listed();
            self.verify_revision(auth_state, preimage.as_ref(), &sig.claim, &sig.rawData)?;
            signers.push(sig.account);
        }
        signers.sort();
        signers.dedup();
        check(
            signers.len() >= producers.weak_threshold(),
            "Not enough signatures on snapshot",
        )
    }

    /// The time of the block a snapshot being received lands on, as its
    /// rows say so far (nothing of them is verified before
    /// [`ForkDb::apply_snapshot`]). `None`: the rows do not say, or could
    /// not be read, which [`ForkDb::apply_snapshot`] then meets itself.
    ///
    /// The status row is read and nothing is asked of it: a state that is
    /// wrong in another way still says its time, so a snapshot dated
    /// ahead is refused as dated ahead whatever else it fails.
    pub fn snapshot_head_time(&self, loader: &SnapshotLoader) -> Option<psibase::BlockTime> {
        let db = Database::new(
            self.system_context.shared_database.clone(),
            loader.revision.clone(),
        );
        let _session = db.start_read().ok()?;
        Some(read_status(&db).ok()??.head?.header.time)
    }

    /// C++ `apply_snapshot`.
    ///
    /// \post fork switch needed to execute any post-snapshot blocks
    /// returns the id of the state for the snapshot, or `None` if the
    /// snapshot was ignored.
    pub fn apply_snapshot(
        &mut self,
        loader: SnapshotLoader,
        hash: &StateChecksum,
        signatures: &[StateSignature],
    ) -> ForkResult<Option<Checksum256>> {
        check(loader.complete(), "Incomplete snapshot")?;
        // THE HEAD CHECK COMES FIRST: the state that came has a head, whose
        // header is the header of the head's id. One row is read, before
        // any signature is verified and before the state is hashed: a peer
        // cannot have this node do that work for a snapshot one row refuses. The state is this
        // node's own rows (but for the merkle ones) with the snapshot's put
        // on top of them, so it
        // is a plain refusal, laid to what came.
        //
        // ONE CHECK. From here to where this state is written as the
        // state of its block (`write_revision`, below) nothing writes a
        // row of it: the loader is owned by this call, and what follows
        // reads.
        let status = self.taken_status(loader.revision.clone())?;
        let validator = loader
            .validator
            .as_ref()
            .ok_or_else(|| Error::msg("the snapshot has no validator"))?;
        // verify signatures
        log::info!(target: "chain", "Verifying snapshot with producers: {}", validator.producers);
        self.verify_snapshot_signatures(&validator.producers, hash, signatures)?;
        // verify hash
        let revision = loader.revision.clone();
        check(hash.is_canonical(), "State checksum is not in its one form")?;
        // (A state does not hold what names the delta of its head: the
        // checksum's word for it is under the signatures verified above.)
        let actual_hash =
            build_state_checksum(&self.system_context, &revision)?.with_head_delta(hash.headDelta);
        check(actual_hash == *hash, "State checksum does not match")?;
        // THE LIMITS OF THE STATE: its two rows of limits, and the
        // limits for proofs its consensus announces, are held to what a
        // block could have written, as those of a file's state are. The
        // rows were stored as they came. The state is the one
        // the producers signed by now; whether this node runs code under
        // its limits is the node's own to say, and it says so here,
        // before anything of the snapshot is its own.
        {
            let state = Database::new(
                self.system_context.shared_database.clone(),
                revision.clone(),
            );
            let _session = state.start_read()?;
            verify_state_limits(&state)?;
        }
        // A node that has state deltas holds the header of the next block
        // to this, and names it in the next block it produces: without
        // it the snapshot is refused.
        let head_delta = match (
            self.system_context.state_deltas.borrow().is_some(),
            hash.headDelta,
        ) {
            (true, None) if get_block_num(&loader.block_id) >= 2 => {
                return Err(
                    Error::msg("The snapshot does not name the state delta of its head").into(),
                );
            }
            (true, named) => named,
            (false, _) => None,
        };
        // Rust only: the node's light records. The first block the headers
        // gave must be the chain's, and a node must not end without it.
        let records = validator.records.clone();
        {
            let head = status.head.as_ref().expect("checked at the top");
            check(head.blockId == loader.block_id, "Wrong id in snapshot")?;
            // The last header given, if it is the snapshot's block or the
            // one before it, is that block or the one it builds on.
            if let Some((last, last_id)) = &validator.last_header {
                let linked = if *last == head.header.blockNum {
                    *last_id == head.blockId
                } else {
                    validator
                        .check_link(head.header.blockNum, &head.header.previous)
                        .is_ok()
                };
                check(linked, &format!("{HEADER_DOES_NOT_LINK}{last}"))?;
            }
            let chain_id = status.chainId;
            match &records.first_block {
                Some(first) => check(
                    read_light_header(first)?.blockId == chain_id,
                    "The first block that came with the snapshot is not the first block of the chain",
                )?,
                None => check(
                    self.light_record(DbId::FirstBlock, 2)?.is_some(),
                    "The snapshot came without the first block of the chain",
                )?,
            }
        }
        // Load state
        let id = loader.block_id;
        let inserted = !self.states.contains_key(&id);
        if inserted {
            let state = BlockHeaderState::from_snapshot(&self.system_context, &loader)?;
            if id != *state.block_id() {
                // (C++: the state is erased and then read for the message.)
                return Err(Error::msg(format!(
                    "Wrong id in snapshot: {} != {}",
                    id_text(&id),
                    id_text(state.block_id())
                ))
                .into());
            }
            if state.block_num() < self.commit_index {
                return Ok(None);
            }
            self.states.insert(id, state);
        } else {
            let existing = self.states.get_mut(&id).expect("checked");
            if existing.revision.is_some() {
                // We've already executed the block. The snapshot isn't needed
                return Ok(None);
            } else if existing.invalid {
                log::error!(target: "chain", "{}: Received verified snapshot for invalid block", block_text(&existing.info.header, &id));
                return Err(ForkError::ConsensusFailure);
            } else {
                existing.revision = Some(revision.clone());
            }
        }
        let (term, num) = {
            let state = &self.states[&id];
            (state.info.header.term, state.block_num())
        };
        self.current_term = self.current_term.max(term);
        self.set_subtree(&id, "received snapshot")?;
        let revision = {
            let database = Database::new(self.system_context.shared_database.clone(), revision);
            let session = database.start_write(self.writer.clone())?;
            session.write_revision(&id)?
        };
        // The reference is a part of the head's entry, written with it.
        match &head_delta {
            Some(reference) => self.system_context.shared_database.set_head_with_delta(
                &self.writer,
                revision.clone(),
                reference,
            )?,
            None => self
                .system_context
                .shared_database
                .set_head(&self.writer, revision.clone())?,
        }
        self.states.get_mut(&id).expect("inserted").revision = Some(revision);
        self.head = id;
        // Do not call commit(). It tries to step forward over blocks that
        // we don't have.
        self.commit_index = num;
        self.by_blocknum_index.clear();
        self.by_blocknum_index.insert(num, id);
        self.block_id_cache.borrow_mut().clear();
        // Record the snapshot
        self.write_snapshot_row(&nt::SnapshotRow {
            id,
            state: Some(nt::SnapshotStateItem {
                state: hash.clone(),
                signatures: signatures.to_vec(),
            }),
            other: Vec::new(),
        })?;
        self.log_start = num;
        let log_truncate_row = nt::LogTruncateRow {
            start: self.log_start,
        };
        self.system_context.shared_database.kv_put_subjective(
            &self.writer,
            nt::LogTruncateRow::DB,
            &psio::to_key(&log_truncate_row.key()),
            &psio::to_pssz(&log_truncate_row),
        )?;
        self.write_pending_light_records(&records)?;
        Ok(Some(id))
    }

    /// C++ `get_last_snapshot_id`: the newest block whose state checksum
    /// this node has with a weak threshold of producer signatures; the zero
    /// id if there is none.
    pub fn get_last_snapshot_id(&self) -> Result<Checksum256> {
        // (C++: `kvMaxRaw` then `kvLessThanRaw` over the snapshot rows.)
        let mut rows: Vec<Vec<u8>> = Vec::new();
        self.system_context.shared_database.kv_scan_subjective(
            &self.writer,
            nt::SnapshotRow::DB,
            &psio::to_key(&nt::snapshot_prefix()),
            |_, value| rows.push(value.to_vec()),
        )?;
        for bytes in rows.iter().rev() {
            let Ok(value) = psio::from_pssz::<nt::SnapshotRow>(bytes) else {
                return Err(Error::msg("SnapshotRow has invalid format"));
            };
            match &value.state {
                Some(state) => {
                    let revision = self
                        .system_context
                        .shared_database
                        .get_revision(&self.writer, &value.id)?;
                    let status = self.get_status(revision)?;
                    let producers = ProducerSet::new(&status.consensus.current.data);
                    if state.signatures.len() >= producers.weak_threshold() {
                        return Ok(value.id);
                    }
                    log::debug!(target: "chain", "Snapshot {} cannot be sent because it does not have enough producer signatures {}/{}", id_text(&value.id), state.signatures.len(), producers.size());
                }
                None => {
                    log::debug!(target: "chain", "Snapshot {} cannot be sent, because its checksum is not available", id_text(&value.id));
                }
            }
        }
        Ok(Checksum256::default())
    }

    /// C++ `send_snapshot`.
    pub fn send_snapshot(&self, id: &Checksum256) -> Result<SnapshotSender> {
        let revision = self
            .system_context
            .shared_database
            .get_revision(&self.writer, id)?
            .ok_or_else(|| {
                Error::msg(format!("the state of snapshot {} is missing", id_text(id)))
            })?;
        Ok(SnapshotSender::new(&self.system_context, revision))
    }
}

#[cfg(test)]
mod tests {
    use super::KeyRanges;

    fn k(text: &str) -> Vec<u8> {
        text.as_bytes().to_vec()
    }

    #[test]
    fn key_ranges_in_order() {
        let mut r = KeyRanges::default();
        assert!(!r.complete());
        assert!(r.add(k(""), k("b")));
        assert!(!r.complete());
        assert!(r.add(k("b"), k("d")));
        assert_eq!(r.ranges.len(), 1);
        assert!(r.add(k("d"), k("")));
        assert!(r.complete());
        // anything more overlaps
        assert!(!r.add(k("x"), k("y")));
        assert!(!r.add(k(""), k("a")));
    }

    #[test]
    fn key_ranges_out_of_order_and_overlaps() {
        let mut r = KeyRanges::default();
        assert!(r.add(k("d"), k("f")));
        // overlaps on either side
        assert!(!r.add(k("c"), k("e")));
        assert!(!r.add(k("e"), k("g")));
        assert!(!r.add(k("e"), k("")));
        assert!(!r.add(k("a"), k("")));
        // the same range again
        assert!(!r.add(k("d"), k("f")));
        // merge right
        assert!(r.add(k("b"), k("d")));
        assert_eq!(r.ranges.len(), 1);
        assert_eq!(r.ranges[0].low, k("b"));
        // a gap, then the last part
        assert!(r.add(k("h"), k("")));
        assert_eq!(r.ranges.len(), 2);
        assert!(!r.complete());
        assert!(r.add(k(""), k("b")));
        assert_eq!(r.ranges.len(), 2);
    }

    /// As the C++ is written: a part that closes the gap between two
    /// ranges leaves one range that ends at the *part's* end, not at the
    /// right neighbour's, so the loader can never become complete after
    /// it (the part after it "overlaps"). Parts arrive in order from a C++
    /// sender, where this cannot happen.
    #[test]
    fn key_ranges_merge_both_as_in_the_cpp() {
        let mut r = KeyRanges::default();
        assert!(r.add(k(""), k("b")));
        assert!(r.add(k("d"), k("")));
        assert!(r.add(k("b"), k("d")));
        assert_eq!(r.ranges.len(), 1);
        assert_eq!(r.ranges[0].low, k(""));
        assert_eq!(r.ranges[0].high, k("d"));
        assert!(!r.complete());
    }
}
