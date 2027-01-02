//! Writing a snapshot file from a node database: the port of
//! `programs/snapshot/create-snapshot.cpp` (gap 12 of the parity list;
//! `SNAPSHOT-AND-BLOCKLOG.md` beside `NOTES.md` is the contract).
//!
//! In the C++ this is a wasm program that `psitest` runs (`psibase
//! create-snapshot [-b] [-z] [-s KEY]... DATABASE SNAPSHOT-FILE`). Here it
//! is native code against the node's database layer, offered as the binary
//! `psinoder-create-snapshot` (`src/bin/`). It reads what the C++ program
//! reads, in its order, and writes the same bytes but for the rows of the
//! write-only database (item 2 below), which the C++ program does not
//! write yet. The file has no time, no host name and nothing unordered in
//! it, so from one store the two programs write one file but for those
//! rows (`tests/create_snapshot.rs` compares them without them).
//!
//! What is written:
//!
//! 1. the header (magic, version);
//! 2. every row of `service`, then every row of `native`, at the state of
//!    the newest block whose `SnapshotRow` has enough signatures; the
//!    `KvMerkle` root of each is the `StateChecksum` of the footer.
//!    Between the two, the rows of the write-only database that state
//!    names: the bytes of every chunk of the file store's replicated tier
//!    (an app's pages, its client plugin), in the order of their keys,
//!    each checked against the hash that names it before it is written
//!    (`psinode_native::fork_db::named_write_only_rows`; the C++ program
//!    does not write them yet). A node that does not have the bytes of
//!    one of them, or has them wrong, makes no file and says which chunk:
//!    every one is read and checked before the header is written, so
//!    nothing goes out either, to a file, a pipe or standard output;
//! 3. block log rows: with `--blocks` all of them (as that state has them),
//!    without it the headers alone (no transactions) of the blocks that
//!    start, commit and end each consensus change, and every block from the
//!    start of a change that is still pending;
//! 4. block proof rows: with `--blocks` all, without it those of the blocks
//!    that end a change;
//! 5. block data rows (`nativeSubjective`): the `BlockDataRow` of the last
//!    header written when each change's end was reached (the BFT proof),
//!    with `--blocks` too: the same blocks, found by the same walk
//!    (gofractally/psibase#2505);
//! 6. the footer: the `StateChecksum`, then the signatures of the
//!    `SnapshotRow` in the order the node stored them.
//!
//! Not ported, on purpose: `-s KEY-FILE` (an extra signature made with a
//! private key read from a file on disk). See [`SIGN_REFUSED`].

use psibase as nt;
use psibase::snapshot::{SnapshotFooter, SnapshotHeader, SNAPSHOT_FOOTER_ID};
use psibase::{
    Block, BlockInfo, BlockNum, Checksum256, ConsensusChangeRow, ConsensusData, DbId, KvMerkle,
    SnapshotRow, StateChecksum, StatusRow,
};
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

/// Why no file was made: the C++ program's line on stderr, or the text of
/// the abort that ends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed(pub String);

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Failed {}

type Result<T> = std::result::Result<T, Failed>;

fn fail<T>(text: impl Into<String>) -> Result<T> {
    Err(Failed(text.into()))
}

fn native<T, E: std::fmt::Display>(result: std::result::Result<T, E>) -> Result<T> {
    result.map_err(|e| Failed(e.to_string()))
}

/// What is said when `-s` / `--sign` is given. The C++ program reads an
/// unencrypted PKCS #8 private key from the named file and adds its
/// signature to the footer. The Rust node keeps no private key in a file
/// (the owner's rule: no keys at rest), so the option is refused, not
/// ignored: a file the operator believes they signed must not be written
/// without the signature.
pub const SIGN_REFUSED: &str =
    "psinoder-create-snapshot does not sign: -s/--sign reads a private key from a file on disk, \
which the Rust node does not do. The snapshot holds the producers' signatures the node collected; \
to add another, use `psibase create-snapshot -s` of the C++ tools";

/// The options of the C++ program that are ported.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// `-b`, `--blocks`: the whole block log and every block proof.
    pub blocks: bool,
    /// `-z`, `--gzip`.
    pub gzip: bool,
}

/// What was written.
#[derive(Debug, Clone)]
pub struct Made {
    /// The block whose state the file holds.
    pub head: BlockInfo,
    pub state: StateChecksum,
    /// The signatures of the footer.
    pub signatures: usize,
    /// What `create-snapshot` asks for before it uses a snapshot, and
    /// `load-snapshot` of the producers' signatures.
    pub threshold: usize,
    /// Rows written per database number (`0xffffffff`: the footer).
    pub rows: BTreeMap<u32, u64>,
    /// The bytes of the values of the rows of the write-only database
    /// (1): the chunks of the file store's replicated tier.
    pub write_only_bytes: u64,
    /// Bytes before compression.
    pub bytes: u64,
}

/// The number of signatures `create-snapshot.cpp` asks for (`:302-315`):
/// for BFT `(n + 2) / 3`, one honest signer. The loaders and the node ask
/// for the same (`load_snapshot::weak_threshold`;
/// `doc/consensus/vectors/snapshot-signature-threshold.json`).
pub fn create_threshold(consensus: &ConsensusData) -> usize {
    match consensus {
        ConsensusData::BftConsensus(c) => (c.producers.len() + 2) / 3,
        ConsensusData::CftConsensus(_) => 1,
    }
}

/// The output, counted.
struct Out<'a> {
    stream: &'a mut dyn Write,
    rows: BTreeMap<u32, u64>,
    bytes: u64,
}

impl Out<'_> {
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.stream
            .write_all(bytes)
            .map_err(|e| Failed(format!("write: {e}")))?;
        self.bytes += bytes.len() as u64;
        Ok(())
    }
    /// C++ `write_row`.
    fn row(&mut self, db: u32, key: &[u8], value: &[u8]) -> Result<()> {
        // (C++: the sizes are truncated to 32 bits without a check. No key
        // or value of a store is that large.)
        let (Ok(key_size), Ok(value_size)) = (u32::try_from(key.len()), u32::try_from(value.len()))
        else {
            return fail("a row is larger than the snapshot format can hold");
        };
        self.write(&db.to_le_bytes())?;
        self.write(&key_size.to_le_bytes())?;
        self.write(key)?;
        self.write(&value_size.to_le_bytes())?;
        self.write(value)?;
        *self.rows.entry(db).or_default() += 1;
        Ok(())
    }
}

/// C++ `write_db` (with a merkle tree) and `write_rows` (without, for the
/// whole of a database).
fn write_db(
    database: &Database,
    db: DbId,
    out: &mut Out,
    mut merkle: Option<&mut KvMerkle>,
) -> Result<()> {
    let mut key = Vec::new();
    while let Some(row) = native(database.kv_greater_equal_raw(db, &key, 0))? {
        if db == DbId::BlockLog {
            out.row(db as u32, &row.key, &block_for_file(&row.key, &row.value)?)?;
        } else {
            out.row(db as u32, &row.key, &row.value)?;
        }
        if let Some(merkle) = merkle.as_deref_mut() {
            merkle
                .push(&row.key, &row.value)
                .map_err(|e| Failed(e.to_string()))?;
        }
        // Item::nextKey
        key = row.key;
        key.push(0);
    }
    Ok(())
}

/// The node-local rows whose key starts with `prefix`, in key order.
pub(crate) fn subjective_rows(
    shared: &SharedDatabase,
    prefix: &[u8],
) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
    let writer = shared.create_writer();
    let mut rows = Vec::new();
    native(
        shared.kv_scan_subjective(&writer, DbId::NativeSubjective, prefix, |key, value| {
            rows.push((key.to_vec(), value.to_vec()))
        }),
    )?;
    Ok(rows)
}

/// One step of `write_consensus_change_blocks`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeStep {
    /// `copy_block(num)` where it copies: the header of block `num` goes to
    /// the file, and its id becomes "the last id".
    Copy(BlockNum),
    /// `commit_required.push_back(lastId); signatures_required.push_back(num)`:
    /// the block data row of the last block copied and the block proof of
    /// `num` go to the file, if the node has them.
    Proof(BlockNum),
}

/// C++ `write_consensus_change_blocks` with `start = 0`, as the steps it
/// takes: which blocks of the log a snapshot of the state at block
/// `end - 1` needs. `changes`: the node's `ConsensusChangeRow`s in key
/// order (by `start`). (Block-log truncation keeps exactly these blocks:
/// `truncate_block_log.rs`.)
pub fn consensus_change_steps(
    changes: &[ConsensusChangeRow],
    status: &StatusRow,
    end: BlockNum,
) -> Vec<ChangeStep> {
    let mut steps = Vec::new();
    let mut last: BlockNum = 0;
    let mut copy_block = |num: BlockNum, steps: &mut Vec<ChangeStep>| {
        if num <= last || num >= end {
            return;
        }
        steps.push(ChangeStep::Copy(num));
        last = num;
    };
    for item in changes {
        // (C++ `read_next`: the first row that starts at or after `end`
        // ends the loop.)
        if item.start >= end {
            break;
        }
        if item.end < end {
            copy_block(item.start, &mut steps);
            copy_block(item.commit, &mut steps);
            copy_block(item.end, &mut steps);
            steps.push(ChangeStep::Proof(item.end));
        } else {
            for i in item.start..end {
                copy_block(i, &mut steps);
                steps.push(ChangeStep::Proof(i));
            }
        }
    }
    if let Some(next) = &status.consensus.next {
        for i in next.blockNum..end {
            copy_block(i, &mut steps);
            steps.push(ChangeStep::Proof(i));
        }
    }
    steps
}

/// The node's `ConsensusChangeRow`s, in key order.
pub fn consensus_changes(shared: &SharedDatabase) -> Result<Vec<ConsensusChangeRow>> {
    // (C++: `kvGreaterEqual` from `consensusChangeKey(0)` within the
    // table's prefix, then from each key found with a zero byte appended.)
    subjective_rows(shared, &psio::to_key(&nt::consensus_change_prefix()))?
        .iter()
        .map(|(_, value)| {
            psio::from_pssz(value).map_err(|e| Failed(format!("ConsensusChangeRow: {e}")))
        })
        .collect()
}

/// A block of the log without its transactions, as the C++ writes it
/// (`block = psio::to_pssz(psibase::Block{header})`), and its id.
pub fn header_only(num: BlockNum, row: &[u8]) -> Result<(Block, Checksum256)> {
    // (A row of the block log, in the stored form. Only the header is
    // read: nothing is decompressed.)
    let header = psibase::stored_header(row).map_err(|e| Failed(format!("block {num}: {e}")))?;
    let id = BlockInfo::new(header.clone()).blockId;
    // Drop transactions. We don't need them
    Ok((Block::header_only(header), id))
}

/// A row of the block log as a snapshot file carries it: the PSSZ of the
/// block, not the form it is stored in. The stored form is each node's
/// own (two nodes need not compress alike), and a file one node writes is
/// read, and compared byte for byte, by another.
fn block_for_file(key: &[u8], row: &[u8]) -> Result<Vec<u8>> {
    let block =
        psibase::from_stored(row).map_err(|e| Failed(format!("block log row {key:02x?}: {e}")))?;
    Ok(psio::to_pssz(&block))
}

/// C++ `write_consensus_change_blocks` with `start = 0`.
///
/// With `copy` false nothing is written: the walk is made for
/// `commit_required` alone, the blocks whose data a loader needs, where
/// the whole block log is in the file anyway (`--blocks`;
/// gofractally/psibase#2505).
fn write_consensus_change_blocks(
    shared: &SharedDatabase,
    database: &Database,
    status: &StatusRow,
    end: BlockNum,
    copy: bool,
    out: &mut Out,
    signatures_required: &mut Vec<BlockNum>,
    commit_required: &mut Vec<Checksum256>,
) -> Result<()> {
    // (C++: not initialized. It is set by the first block copied, and a
    // block is copied before it is first read.)
    let mut last_id = Checksum256::default();
    for step in consensus_change_steps(&consensus_changes(shared)?, status, end) {
        match step {
            ChangeStep::Copy(num) => {
                let block_key = psio::to_key(&num);
                let Some(bytes) = native(database.kv_get_raw(DbId::BlockLog, &block_key))? else {
                    return fail(format!("Block {num} is not in the block log"));
                };
                let (block, id) = header_only(num, &bytes)?;
                last_id = id;
                if copy {
                    out.row(DbId::BlockLog as u32, &block_key, &psio::to_pssz(&block))?;
                }
            }
            ChangeStep::Proof(num) => {
                commit_required.push(last_id);
                if copy {
                    signatures_required.push(num);
                }
            }
        }
    }
    Ok(())
}

/// C++ `write_block_signatures`.
fn write_block_signatures(
    database: &Database,
    signatures_required: &[BlockNum],
    out: &mut Out,
) -> Result<()> {
    for num in signatures_required {
        let key = psio::to_key(num);
        if let Some(value) = native(database.kv_get_raw(DbId::BlockProof, &key))? {
            out.row(DbId::BlockProof as u32, &key, &value)?;
        }
    }
    Ok(())
}

/// C++ `write_block_data`: for each id the first node-local row whose key
/// starts with the id's block data key (which is that key: it is whole).
fn write_block_data(
    shared: &SharedDatabase,
    commit_required: &[Checksum256],
    out: &mut Out,
) -> Result<()> {
    for id in commit_required {
        let prefix = psio::to_key(&nt::block_data_key(id));
        if let Some((key, value)) = subjective_rows(shared, &prefix)?.into_iter().next() {
            // The one kind of row of the node's own database a file may
            // hold, and the loader takes no other
            // (`load_snapshot::is_block_data_of`): the data of a block
            // whose header the file has, exactly. (`id` is the last
            // header copied.)
            if !crate::load_snapshot::is_block_data_of(
                &std::collections::BTreeSet::from([*id]),
                &key,
                &value,
            ) {
                return fail(format!(
                    "the node's own database has, under the key of a block's data, a row that is not the data of that block: key {}",
                    key.iter().map(|b| format!("{b:02X}")).collect::<String>()
                ));
            }
            out.row(DbId::NativeSubjective as u32, &key, &value)?;
        }
    }
    Ok(())
}

/// The snapshot `create-snapshot.cpp` chooses (`main`, `:282-327`): the
/// newest `SnapshotRow` (by block id, so by height) whose state has at
/// least [`create_threshold`] signatures, with the state stored for it.
struct Chosen {
    revision: ConstRevisionPtr,
    status: StatusRow,
    footer: SnapshotFooter,
    threshold: usize,
    /// What names the state delta of the block, from its entry in the
    /// fork database: a member of the checksum the producers signed.
    head_delta: Option<psibase::StateDeltaRef>,
}

fn choose(shared: &SharedDatabase) -> Result<Chosen> {
    let writer = shared.create_writer();
    // (C++: `kvMax` over the table's prefix, then `kvLessThan` from each
    // key: the rows in descending key order.)
    let rows = subjective_rows(shared, &psio::to_key(&nt::snapshot_prefix()))?;
    for (_, value) in rows.iter().rev() {
        let snapshot: SnapshotRow =
            psio::from_pssz(value).map_err(|e| Failed(format!("SnapshotRow: {e}")))?;
        // raw::getFork
        let Some(revision) = native(shared.get_revision(&writer, &snapshot.id))? else {
            return fail(format!(
                "Cannot find state for block {}",
                psio::hex::to_hex(&snapshot.id)
            ));
        };
        let database = Database::new(shared.clone(), revision.clone());
        let _session = native(database.start_read())?;
        let status: Option<StatusRow> = native(database.kv_get(StatusRow::DB, &nt::status_key()))?;
        // (C++: prints "No chain" and goes on to read through the empty
        // optional. Here it ends the program, as the same test does after
        // the loop.)
        let Some(status) = status.filter(|status| status.head.is_some()) else {
            return fail("No chain");
        };
        let threshold = create_threshold(&status.consensus.current.data);
        if let Some(state) = snapshot.state {
            // The producers that signed, each once, as whoever loads the
            // file counts them: the row holds the signatures as they
            // came, and a producer's can be there twice.
            let signers = crate::load_snapshot::producer_signers(
                &status.consensus.current,
                &state.signatures,
            );
            if signers.len() >= threshold {
                // A state does not hold what names the delta of its
                // block; the store does, and the file carries it
                // (doc/consensus/state-deltas.md, section 6a). A file
                // without it is refused by every node, so none is made:
                // not of block 1 either, the state before the chain's
                // first block, of which there is no delta.
                let head_delta = native(shared.get_delta_reference(&writer, &snapshot.id))?;
                if head_delta.is_none() {
                    if psibase::get_block_num(&snapshot.id) < 2 {
                        return fail(format!(
                            "No snapshot is made of block {}: it is before the chain's first block, so there is no state delta for the file to name, and a node takes no snapshot that names none",
                            psibase::get_block_num(&snapshot.id)
                        ));
                    }
                    return fail(format!(
                        "This database has no reference of the state delta of block {}",
                        psio::hex::to_hex(&snapshot.id)
                    ));
                }
                return Ok(Chosen {
                    head_delta,
                    revision,
                    status,
                    footer: SnapshotFooter {
                        // (C++: `footer.hash.emplace()`, then the roots of
                        // what is written; the row's checksum is not used.)
                        hash: None,
                        signatures: state.signatures,
                    },
                    threshold,
                });
            }
        }
    }
    fail("No verified snapshot available")
}

/// C++ `main` of `create-snapshot.cpp` from `write_header` on, and the
/// choice of the snapshot before it. Nothing is written to `out` when no
/// snapshot is chosen, or when the node lacks the bytes of a chunk the
/// state names or holds them wrong: both are known before the header.
/// (What fails after the header, a block missing from the log or a write
/// that fails, leaves in `out` what was written until then; the program
/// writes a named file beside its place and removes that.)
pub fn create_snapshot(
    shared: &SharedDatabase,
    options: Options,
    out: &mut dyn Write,
) -> Result<Made> {
    let Chosen {
        revision,
        status,
        mut footer,
        threshold,
        head_delta,
    } = choose(shared)?;
    let head = status.head.clone().expect("checked by choose");
    let database = Database::new(shared.clone(), revision);
    let _session = native(database.start_read())?;
    // Before one byte goes out: every chunk the state names is read and
    // held to its hash and length, by the walk that writes them below,
    // taking nothing here. `out` may be what nothing is taken back from
    // (standard output, a pipe, a path that is a link): a node that
    // cannot make the whole file writes none of it.
    native(psinode_native::fork_db::named_write_only_rows(
        &database,
        &mut |_, _| Ok(()),
    ))?;
    let mut out = Out {
        stream: out,
        rows: BTreeMap::new(),
        bytes: 0,
    };
    // write_header
    out.write(&SnapshotHeader::MAGIC.to_le_bytes())?;
    out.write(&SnapshotHeader::VERSION.to_le_bytes())?;
    let mut merkle = KvMerkle::new();
    write_db(&database, DbId::Service, &mut out, Some(&mut merkle))?;
    let service_root = merkle.root();
    // Rust only, until the C++ programs write them: the rows of the
    // write-only database the state names, after `service` and before
    // `native`: the bytes of every chunk of the file store's replicated
    // tier, each read and held to its hash and length here (a second
    // time: the same walk ran before the header, over the same state).
    // They are in no root: what holds them true for whoever loads the
    // file is the chunk's small row, a row of `service`.
    let mut write_only_bytes = 0u64;
    native(psinode_native::fork_db::named_write_only_rows(
        &database,
        &mut |key, value| {
            out.row(DbId::WriteOnly as u32, key, value)
                .map_err(|failed| psinode_native::error::Error::msg(failed.0))?;
            write_only_bytes += value.len() as u64;
            Ok(())
        },
    ))?;
    write_db(&database, DbId::Native, &mut out, Some(&mut merkle))?;
    let native_root = merkle.root();
    let mut need_signatures = Vec::new();
    let mut need_commit = Vec::new();
    if options.blocks {
        write_db(&database, DbId::BlockLog, &mut out, None)?;
    }
    // (With `--blocks` the walk writes nothing: it finds the blocks
    // whose data the file must have, which are the same either way.)
    {
        write_consensus_change_blocks(
            shared,
            &database,
            &status,
            head.header.blockNum + 1,
            !options.blocks,
            &mut out,
            &mut need_signatures,
            &mut need_commit,
        )?;
    }
    write_block_signatures(&database, &need_signatures, &mut out)?;
    if options.blocks {
        write_db(&database, DbId::BlockProof, &mut out, None)?;
    }
    // What can be proven: held by `stateRoot`
    write_db(&database, DbId::MerkleRows, &mut out, None)?;
    let state_root = native(psinode_native::state_tree::advance(&database))?.root;
    // Rust only: the `events` databases of index threads 1 to 3, after the
    // databases with lower numbers: every row the state holds. An empty
    // database writes nothing, so a chain without index requests has the
    // file it had.
    let mut events_roots = [Checksum256::default(); 3];
    let mut events_rows = [0u64; 3];
    for (i, db) in psinode_native::fork_db::SNAPSHOT_EVENTS_DBS
        .into_iter()
        .enumerate()
    {
        let mut merkle = KvMerkle::new();
        let mut failed = None;
        native(psinode_native::fork_db::events_rows(
            &database,
            db,
            &[],
            &mut |key, value| {
                if let Err(e) = out.row(db as u32, key, value) {
                    failed = Some(e);
                    return Ok(false);
                }
                merkle
                    .push(key, value)
                    .map_err(|e| psinode_native::error::Error::msg(e.to_string()))?;
                events_rows[i] += 1;
                Ok(true)
            },
        ))?;
        if let Some(e) = failed {
            return Err(e);
        }
        events_roots[i] = merkle.root();
    }
    let mut state =
        StateChecksum::with_events(service_root, native_root, events_roots, events_rows)
            .with_head_delta(head_delta);
    state.stateRoot = state_root;
    write_block_data(shared, &need_commit, &mut out)?;
    // write_footer
    out.row(SNAPSHOT_FOOTER_ID, &state.key(), &psio::to_pssz(&state))?;
    for signature in &footer.signatures {
        out.row(
            SNAPSHOT_FOOTER_ID,
            &signature.key(),
            &psio::to_pssz(signature),
        )?;
    }
    footer.hash = Some(state.clone());
    Ok(Made {
        head,
        state,
        signatures: footer.signatures.len(),
        threshold,
        rows: out.rows,
        write_only_bytes,
        bytes: out.bytes,
    })
}

/// The gzip stream `boost::iostreams::gzip_compressor{}` starts: no name,
/// no time, operating system "unknown". The compressed bytes after the
/// header are zlib's in the C++ and this crate's deflate here: the two
/// files differ, what they inflate to does not.
fn gzip(out: Box<dyn Write>) -> flate2::write::GzEncoder<Box<dyn Write>> {
    flate2::GzBuilder::new()
        .mtime(0)
        .operating_system(255)
        .write(out, flate2::Compression::default())
}

/// Where a file is written before it has its name: beside it, so that the
/// rename does not cross a filesystem.
fn partial_name(file: &Path) -> std::path::PathBuf {
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".partial-{}", std::process::id()));
    file.with_file_name(name)
}

/// The program: opens the database directory read-only, as the C++ does
/// (`TestChain chain(database_file, O_RDONLY)`), and writes the newest
/// signed snapshot to `file` (`-`: standard output).
///
/// Not as the C++: a named file that is not there yet, or is a regular
/// file, is written under another name beside it and renamed when it is
/// whole, so a run that fails leaves no file that looks like a snapshot
/// (the C++ truncates the target first and leaves what it had written).
/// Anything else (a pipe, a device) is written in place.
pub fn create_snapshot_file(database: &Path, file: &str, options: Options) -> Result<Made> {
    use psinode_storage::{DatabaseConfig, OpenMode};
    let config = DatabaseConfig::with_sizes(32 * 1024 * 1024);
    let shared = SharedDatabase::open(database, &config, OpenMode::ReadOnly)
        .map_err(|e| Failed(format!("{}: {e}", database.display())))?;
    // The choice first: "No verified snapshot available" must not cost the
    // file that was there. (C++ order too: the file is opened after.)
    choose(&shared)?;
    let path = Path::new(file);
    let in_place =
        file == "-" || std::fs::symlink_metadata(path).is_ok_and(|m| !m.file_type().is_file());
    let target = if in_place {
        path.to_path_buf()
    } else {
        partial_name(path)
    };
    // (the file again, to flush it to the disk when it is whole)
    let mut on_disk: Option<std::fs::File> = None;
    let raw: Box<dyn Write> = if file == "-" {
        Box::new(std::io::stdout().lock())
    } else {
        match std::fs::File::create(&target) {
            Ok(f) => {
                match f.try_clone() {
                    Ok(again) => on_disk = Some(again),
                    Err(e) => {
                        let _ = std::fs::remove_file(&target);
                        return fail(format!("{file}: {e}"));
                    }
                }
                Box::new(std::io::BufWriter::with_capacity(1 << 20, f))
            }
            Err(_) => return fail(format!("Failed to open {file}")),
        }
    };
    let result = (|| {
        if options.gzip {
            let mut encoder = gzip(raw);
            let made = create_snapshot(&shared, options, &mut encoder)?;
            let mut inner = encoder
                .finish()
                .map_err(|e| Failed(format!("write: {e}")))?;
            inner.flush().map_err(|e| Failed(format!("write: {e}")))?;
            Ok(made)
        } else {
            let mut raw = raw;
            let made = create_snapshot(&shared, options, &mut raw)?;
            raw.flush().map_err(|e| Failed(format!("write: {e}")))?;
            Ok(made)
        }
    })();
    if !in_place {
        match &result {
            Ok(_) => {
                // On the disk before it has its name, and the name on the
                // disk before the program says it is done: a machine that
                // stops right after does not leave a file that is named as
                // a snapshot and is not all there. (C++: neither.)
                let durable = (|| -> std::io::Result<()> {
                    if let Some(written) = &on_disk {
                        written.sync_all()?;
                    }
                    std::fs::rename(&target, path)?;
                    let parent = match path.parent() {
                        Some(parent) if !parent.as_os_str().is_empty() => parent,
                        _ => Path::new("."),
                    };
                    std::fs::File::open(parent)?.sync_all()
                })();
                if let Err(e) = durable {
                    let _ = std::fs::remove_file(&target);
                    return fail(format!("{file}: {e}"));
                }
            }
            Err(_) => {
                let _ = std::fs::remove_file(&target);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::{BftConsensus, CftConsensus, Producer};

    fn bft(n: usize) -> ConsensusData {
        ConsensusData::BftConsensus(BftConsensus {
            producers: vec![Producer::default(); n],
        })
    }

    /// The writer and the loader ask for the same number of signatures
    /// (they did not: gofractally/psibase#2424; the shared vector is read
    /// by `tests/snapshot_threshold_vector.rs`).
    #[test]
    fn the_writer_and_the_loader_ask_for_the_same_number_of_signatures() {
        for n in 1..=12 {
            for data in [
                bft(n),
                ConsensusData::CftConsensus(CftConsensus {
                    producers: vec![Producer::default(); n],
                }),
            ] {
                let consensus = psibase::Consensus {
                    data: data.clone(),
                    ..Default::default()
                };
                assert_eq!(
                    create_threshold(&data),
                    crate::load_snapshot::weak_threshold(&consensus),
                    "{n} producers"
                );
            }
        }
        assert_eq!(create_threshold(&bft(3)), 1);
        assert_eq!(create_threshold(&bft(4)), 2);
        assert_eq!(create_threshold(&bft(6)), 2);
        assert_eq!(create_threshold(&bft(7)), 3);
    }

    /// A store with the state of block `num` under BFT producers a to d,
    /// and a snapshot row of it with `signers`' signatures. What
    /// `choose` says of it.
    fn chosen(
        num: BlockNum,
        signers: &[&str],
        reference: bool,
    ) -> std::result::Result<usize, String> {
        let (_dir, shared) = store(num, signers, reference, &|_| ());
        choose(&shared)
            .map(|chosen| chosen.footer.signatures.len())
            .map_err(|failed| failed.0)
    }

    /// That store, in its directory. `more` writes more rows of the
    /// state.
    fn store(
        num: BlockNum,
        signers: &[&str],
        reference: bool,
        more: &dyn Fn(&Database),
    ) -> (tempfile::TempDir, SharedDatabase) {
        use psinode_storage::{DatabaseConfig, OpenMode};
        let dir = tempfile::tempdir().unwrap();
        let shared = SharedDatabase::open(
            dir.path(),
            &DatabaseConfig::with_sizes(1 << 26),
            OpenMode::CreateNew,
        )
        .unwrap();
        let writer = shared.create_writer();
        let producer = |name: &str| Producer {
            name: name.parse().unwrap(),
            auth: Default::default(),
            finality: None,
        };
        let mut head = BlockInfo::default();
        head.header.blockNum = num;
        head.blockId[..4].copy_from_slice(&num.to_be_bytes());
        let id = head.blockId;
        let mut status = status(None);
        status.head = Some(head);
        status.consensus.current.data = ConsensusData::BftConsensus(BftConsensus {
            producers: ["a", "b", "c", "d"].map(producer).to_vec(),
        });
        let database = Database::new(shared.clone(), shared.empty_revision());
        let session = database.start_write(writer.clone()).unwrap();
        database
            .kv_put(StatusRow::DB, &nt::status_key(), &status)
            .unwrap();
        more(&database);
        let revision = session.write_revision(&id).unwrap();
        shared.set_head(&writer, revision).unwrap();
        if reference {
            assert!(shared
                .set_delta_reference(
                    &writer,
                    &id,
                    &psibase::StateDeltaRef {
                        id: [7; 32].into(),
                        size: 9
                    }
                )
                .unwrap());
        }
        let row = SnapshotRow {
            id,
            state: Some(psibase::SnapshotStateItem {
                state: StateChecksum {
                    serviceRoot: [1; 32].into(),
                    nativeRoot: [2; 32].into(),
                    stateRoot: [0; 20],
                    eventsRoots: None,
                    headDelta: None,
                },
                signatures: signers
                    .iter()
                    .map(|name| psibase::StateSignature {
                        account: name.parse().unwrap(),
                        claim: Default::default(),
                        rawData: Vec::new(),
                    })
                    .collect(),
            }),
            other: Vec::new(),
        };
        shared
            .kv_put_subjective(
                &writer,
                SnapshotRow::DB,
                &psio::to_key(&nt::snapshot_key(&id)),
                &psio::to_pssz(&row),
            )
            .unwrap();
        (dir, shared)
    }

    /// A chunk as the file store keeps it, written by hand with the
    /// store's own format: its small row in `service`, and its bytes in
    /// the database of its tier.
    fn keep_chunk(database: &Database, bytes: &[u8], refs: u32, tier: u8) {
        use psibase::files_format::{self, stored_chunk};
        let ipfs = psibase::services::ipfs::SERVICE.value;
        let hash = files_format::sha256(bytes);
        database
            .kv_put_raw(
                DbId::Service,
                &stored_chunk::row_key(ipfs, &hash),
                &psio::to_pssz(&stored_chunk::Row {
                    hash,
                    size: bytes.len() as u32,
                    refs,
                    tier,
                }),
            )
            .unwrap();
        let db = if tier == files_format::REPLICATED {
            DbId::WriteOnly
        } else {
            DbId::Service
        };
        database
            .kv_put_raw(db, &stored_chunk::data_key(ipfs, &hash), bytes)
            .unwrap();
    }

    fn chunk_bytes_key(bytes: &[u8]) -> Vec<u8> {
        psibase::files_format::stored_chunk::data_key(
            psibase::services::ipfs::SERVICE.value,
            &psibase::files_format::sha256(bytes),
        )
    }

    /// The chunks of the tests below: one a transaction can read, and
    /// three replicated ones, of which one is held by nothing any more.
    fn chunks() -> [(Vec<u8>, u32, u8); 4] {
        use psibase::files_format::{pattern, OBJECTIVE, REPLICATED};
        [
            (b"bytes a transaction can read".to_vec(), 1, OBJECTIVE),
            (pattern(70_000), 1, REPLICATED),
            (b"a client plugin".to_vec(), 2, REPLICATED),
            (b"held by nothing, not yet released".to_vec(), 0, REPLICATED),
        ]
    }

    /// A file holds, between the rows of `service` and those of `native`,
    /// the bytes of every chunk its own state names in the file store's
    /// replicated tier, in the order of their keys, and no other row of
    /// the write-only database (gofractally/psibase#3522): without them a
    /// chain started from the file names pages it cannot serve.
    #[test]
    fn a_file_holds_the_bytes_of_the_replicated_chunks_its_state_names_between_service_and_native()
    {
        use psibase::files_format::{self, stored_chunk};
        use psinode_difftest::snapshot_file::SnapshotFile;
        let ipfs = psibase::services::ipfs::SERVICE.value;
        let (_dir, shared) = store(5, &["a", "b"], true, &|database| {
            for (bytes, refs, tier) in chunks() {
                keep_chunk(database, &bytes, refs, tier);
            }
            // Rows of the write-only database that are a node's own, and
            // one of another service at the key a chunk's bytes would
            // have under it.
            database
                .kv_put_raw(DbId::WriteOnly, &[0, 1, 2, 3], b"a node's own row")
                .unwrap();
            let page = &chunks()[1].0;
            database
                .kv_put_raw(
                    DbId::WriteOnly,
                    &stored_chunk::data_key(ipfs + 1, &files_format::sha256(page)),
                    page,
                )
                .unwrap();
        });
        let mut bytes = Vec::new();
        let made = create_snapshot(&shared, Options::default(), &mut bytes).unwrap();
        let file = SnapshotFile::parse(&bytes).unwrap();
        const WRITE_ONLY: u32 = DbId::WriteOnly as u32;
        let held: Vec<(Vec<u8>, Vec<u8>)> = file
            .rows
            .iter()
            .filter(|row| row.db == WRITE_ONLY)
            .map(|row| (row.key.clone(), row.value.clone()))
            .collect();
        // The three replicated chunks' rows, in the order of their keys.
        let mut expected: Vec<(Vec<u8>, Vec<u8>)> = chunks()
            .into_iter()
            .filter(|(_, _, tier)| *tier == files_format::REPLICATED)
            .map(|(bytes, _, _)| (chunk_bytes_key(&bytes), bytes))
            .collect();
        expected.sort();
        assert_eq!(expected.len(), 3);
        assert_eq!(held, expected);
        // They are the chunks the file's OWN rows of `service` name in
        // that tier, each with the bytes its hash names.
        let named: Vec<Vec<u8>> = file
            .rows
            .iter()
            .filter(|row| {
                row.db == DbId::Service as u32
                    && row.key.starts_with(&stored_chunk::row_prefix(ipfs))
            })
            .map(|row| stored_chunk::read_row(&row.value).expect("a chunk's small row"))
            .filter(|row| row.tier == files_format::REPLICATED)
            .map(|row| stored_chunk::data_key(ipfs, &row.hash))
            .collect();
        assert_eq!(
            held.iter().map(|(key, _)| key.clone()).collect::<Vec<_>>(),
            named
        );
        for (key, value) in &held {
            let hash = stored_chunk::hash_of_data_key(ipfs, key).unwrap();
            assert_eq!(stored_chunk::fault(&hash, value), None);
        }
        // Where they are in the file: after every row of `service` and
        // before every row of `native`.
        let mut order: Vec<u32> = file.rows.iter().map(|row| row.db).collect();
        order.dedup();
        assert_eq!(
            order,
            [
                DbId::Service as u32,
                WRITE_ONLY,
                DbId::Native as u32,
                SNAPSHOT_FOOTER_ID
            ]
        );
        // They are counted, rows and bytes.
        assert_eq!(made.rows.get(&WRITE_ONLY), Some(&3));
        assert_eq!(
            made.write_only_bytes,
            held.iter()
                .map(|(_, value)| value.len() as u64)
                .sum::<u64>()
        );
        // And they are in no root of the checksum: the roots are those of
        // the rows of `service` and of `native`, as before.
        let root = |db: DbId| {
            let mut merkle = KvMerkle::new();
            for row in file.rows.iter().filter(|row| row.db == db as u32) {
                merkle.push(&row.key, &row.value).unwrap();
            }
            merkle.root()
        };
        assert_eq!(
            (made.state.serviceRoot, made.state.nativeRoot),
            (root(DbId::Service), root(DbId::Native))
        );
    }

    /// A node that does not have the bytes of a chunk its state names, or
    /// has them wrong, makes no file: one that left them out, or held
    /// other bytes, would be refused by every node that loads it. The
    /// line says which chunk.
    #[test]
    fn no_file_is_made_by_a_node_without_the_bytes_of_a_chunk_its_state_names() {
        use psibase::files_format::{sha256, Cid};
        let page = chunks()[1].0.clone();
        let let_go = chunks()[3].0.clone();
        let id = |bytes: &[u8]| Cid::raw(sha256(bytes)).to_string();
        let mut changed = page.clone();
        changed[0] ^= 1;
        type Spoil<'a> = &'a dyn Fn(&Database);
        let cases: [(&str, Spoil, String); 3] = [
            (
                "the bytes of a chunk are not there",
                &|database| {
                    database
                        .kv_remove_raw(DbId::WriteOnly, &chunk_bytes_key(&page))
                        .unwrap()
                },
                format!(
                    "the state names chunk {} in the file store's replicated tier and this node does not have its bytes",
                    id(&page)
                ),
            ),
            (
                "nor those of a chunk nothing holds any more",
                &|database| {
                    database
                        .kv_remove_raw(DbId::WriteOnly, &chunk_bytes_key(&let_go))
                        .unwrap()
                },
                format!(
                    "the state names chunk {} in the file store's replicated tier and this node does not have its bytes",
                    id(&let_go)
                ),
            ),
            (
                "a byte of a chunk is changed",
                &|database| {
                    database
                        .kv_put_raw(DbId::WriteOnly, &chunk_bytes_key(&page), &changed)
                        .unwrap()
                },
                format!(
                    "this node's bytes for chunk {} are not that chunk's: a chunk's bytes do not have the hash given for them",
                    id(&page)
                ),
            ),
        ];
        for (what, spoil, words) in cases {
            let (dir, shared) = store(5, &["a", "b"], true, &|database| {
                for (bytes, refs, tier) in chunks() {
                    keep_chunk(database, &bytes, refs, tier);
                }
                spoil(database);
            });
            let mut written = Vec::new();
            let failed =
                create_snapshot(&shared, Options::default(), &mut written).expect_err(what);
            assert_eq!(failed.0, words, "{what}");
            // Nothing went out before the refusal. What the writer is
            // handed is all that standard output, a pipe or a path that
            // is a link gets: nothing is taken back from those.
            assert!(
                written.is_empty(),
                "{what}: {} bytes were written before the refusal",
                written.len()
            );
            // The program: the same line, and no file, whole or in part.
            drop(shared);
            let out = tempfile::tempdir().unwrap();
            let file = out.path().join("chain.snapshot");
            let failed =
                create_snapshot_file(dir.path(), file.to_str().unwrap(), Options::default())
                    .expect_err(what);
            assert_eq!(failed.0, words, "{what}");
            assert_eq!(
                std::fs::read_dir(out.path()).unwrap().count(),
                0,
                "{what}: a file was left"
            );
        }
        // (the store of these cases, unspoiled, gives a file by the program)
        let (dir, shared) = store(5, &["a", "b"], true, &|database| {
            for (bytes, refs, tier) in chunks() {
                keep_chunk(database, &bytes, refs, tier);
            }
        });
        drop(shared);
        let out = tempfile::tempdir().unwrap();
        let file = out.path().join("chain.snapshot");
        let made =
            create_snapshot_file(dir.path(), file.to_str().unwrap(), Options::default()).unwrap();
        assert_eq!(made.rows.get(&(DbId::WriteOnly as u32)), Some(&3));
        assert_eq!(std::fs::metadata(&file).unwrap().len(), made.bytes);
    }

    /// The threshold is a number of producers (four under BFT: two), as
    /// for whoever loads the file: one producer's signature twice, or the
    /// signature of an account that is no producer, is not two.
    #[test]
    fn a_snapshot_is_made_when_enough_producers_signed() {
        assert_eq!(chosen(5, &["a", "b"], true), Ok(2));
        assert_eq!(chosen(5, &["a", "a", "b"], true), Ok(3));
        let none = Err("No verified snapshot available".to_string());
        assert_eq!(chosen(5, &["a", "a"], true), none);
        assert_eq!(chosen(5, &["a", "a", "a"], true), none);
        assert_eq!(chosen(5, &["a", "mallory"], true), none);
        assert_eq!(chosen(5, &["a"], true), none);
    }

    /// No file is made that would not name the state delta of its block
    /// (section 6a of doc/consensus/state-deltas.md): no node takes one.
    #[test]
    fn no_snapshot_is_made_that_names_no_state_delta() {
        let error = chosen(5, &["a", "b"], false).unwrap_err();
        assert!(
            error
                .starts_with("This database has no reference of the state delta of block 00000005"),
            "{error}"
        );
        let error = chosen(1, &["a", "b"], false).unwrap_err();
        assert!(
            error.starts_with(
                "No snapshot is made of block 1: it is before the chain's first block"
            ),
            "{error}"
        );
    }

    fn status(next: Option<BlockNum>) -> StatusRow {
        let mut status = StatusRow {
            debug: None,
            chainId: Checksum256::default(),
            current: psibase::BlockHeader::default(),
            head: None,
            consensus: psibase::JointConsensus::default(),
        };
        status.consensus.next = next.map(|block_num| psibase::PendingConsensus {
            consensus: psibase::Consensus::default(),
            blockNum: block_num,
        });
        status
    }

    fn change(start: BlockNum, commit: BlockNum, end: BlockNum) -> ConsensusChangeRow {
        ConsensusChangeRow { start, commit, end }
    }

    #[test]
    fn the_blocks_a_snapshot_needs() {
        use ChangeStep::{Copy, Proof};
        // no change: nothing
        assert_eq!(consensus_change_steps(&[], &status(None), 51), []);
        // a change that started, committed and ended in three blocks, and
        // one whose three are one block
        let changes = [change(2, 3, 4), change(10, 10, 10)];
        assert_eq!(
            consensus_change_steps(&changes, &status(None), 51),
            [Copy(2), Copy(3), Copy(4), Proof(4), Copy(10), Proof(10)]
        );
        // blocks are copied once: a change that starts where the last ended
        let changes = [change(2, 3, 4), change(4, 5, 6)];
        assert_eq!(
            consensus_change_steps(&changes, &status(None), 51),
            [
                Copy(2),
                Copy(3),
                Copy(4),
                Proof(4),
                Copy(5),
                Copy(6),
                Proof(6)
            ]
        );
        // a change that ends at the snapshot block or after it: every block
        // from its start to the snapshot block
        let changes = [change(2, 3, 4), change(48, 49, 51)];
        assert_eq!(
            consensus_change_steps(&changes, &status(None), 51),
            [
                Copy(2),
                Copy(3),
                Copy(4),
                Proof(4),
                Copy(48),
                Proof(48),
                Copy(49),
                Proof(49),
                Copy(50),
                Proof(50)
            ]
        );
        // one that ended at the snapshot block itself: its three blocks
        let changes = [change(2, 3, 4), change(48, 49, 50)];
        assert_eq!(
            consensus_change_steps(&changes, &status(None), 51),
            [
                Copy(2),
                Copy(3),
                Copy(4),
                Proof(4),
                Copy(48),
                Copy(49),
                Copy(50),
                Proof(50)
            ]
        );
        // a change recorded after the snapshot block is not in it
        let changes = [change(2, 3, 4), change(60, 61, 62)];
        assert_eq!(
            consensus_change_steps(&changes, &status(None), 51),
            [Copy(2), Copy(3), Copy(4), Proof(4)]
        );
        // a change still pending in the snapshot's state
        assert_eq!(
            consensus_change_steps(&[change(2, 3, 4)], &status(Some(49)), 51),
            [
                Copy(2),
                Copy(3),
                Copy(4),
                Proof(4),
                Copy(49),
                Proof(49),
                Copy(50),
                Proof(50)
            ]
        );
    }

    #[test]
    fn a_header_only_block_keeps_its_id() {
        let mut block = Block::default();
        block.header.blockNum = 7;
        block.proofs = Some(Vec::new());
        block.push(psibase::SignedTransaction::default());
        let id = BlockInfo::new(block.header.clone()).blockId;
        let (read, header_id) = header_only(7, &psibase::to_stored(&block)).unwrap();
        assert_eq!(header_id, id);
        assert_eq!(read.header, block.header);
        assert!(read.transactions.is_empty());
        // and again: nothing changes
        assert_eq!(header_only(7, &psibase::to_stored(&read)).unwrap().0, read);
        // (a block as it was stored before is no row of the log)
        assert!(header_only(7, &psio::to_pssz(&block)).is_err());
        assert!(header_only(7, &[1, 2, 3]).is_err());
    }

    #[test]
    fn rows_are_written_as_the_cpp_write_row_writes_them() {
        let mut bytes = Vec::new();
        let mut out = Out {
            stream: &mut bytes,
            rows: BTreeMap::new(),
            bytes: 0,
        };
        out.write(&SnapshotHeader::MAGIC.to_le_bytes()).unwrap();
        out.write(&SnapshotHeader::VERSION.to_le_bytes()).unwrap();
        out.row(2, &[0, 1, 0], &[9; 5]).unwrap();
        let state = StateChecksum {
            serviceRoot: [1; 32].into(),
            nativeRoot: [2; 32].into(),
            stateRoot: [3; 20],
            eventsRoots: None,
            headDelta: None,
        };
        let packed = psio::to_pssz(&state);
        out.row(SNAPSHOT_FOOTER_ID, &state.key(), &packed).unwrap();
        assert_eq!(
            out.bytes as usize,
            8 + (12 + 3 + 5) + (12 + 3 + packed.len())
        );
        assert_eq!(out.rows.get(&2), Some(&1));
        assert_eq!(out.rows.get(&SNAPSHOT_FOOTER_ID), Some(&1));
        let mut expected = vec![0x00, 0xcf, 0x88, 0x73, 0, 0, 0, 0];
        expected.extend_from_slice(&[2, 0, 0, 0, 3, 0, 0, 0, 0, 1, 0, 5, 0, 0, 0, 9, 9, 9, 9, 9]);
        expected.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 3, 0, 0, 0, 0, 0, 0]);
        expected.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        expected.extend_from_slice(&packed);
        assert_eq!(bytes, expected);
        // and the reader of the difference tests reads it back
        assert!(packed.ends_with(&[3; 20]));
    }

    #[test]
    fn the_gzip_header_is_the_one_boost_writes() {
        let mut encoder = gzip(Box::new(Vec::new()));
        encoder.write_all(b"x").unwrap();
        drop(encoder);
        let mut sink = Vec::new();
        {
            let mut encoder = flate2::GzBuilder::new()
                .mtime(0)
                .operating_system(255)
                .write(&mut sink, flate2::Compression::default());
            encoder.write_all(&[0, 0xcf, 0x88, 0x73]).unwrap();
            encoder.finish().unwrap();
        }
        // magic, deflate, no flags, no time, (compression hint), os unknown
        assert_eq!(&sink[..8], &[0x1f, 0x8b, 8, 0, 0, 0, 0, 0]);
        assert_eq!(sink[9], 255);
        assert_eq!(
            crate::load_snapshot::read_input("x", &sink[..]).unwrap(),
            vec![0, 0xcf, 0x88, 0x73]
        );
    }

    #[test]
    fn a_partial_file_is_beside_its_target() {
        let partial = partial_name(Path::new("/a/b/chain.snapshot"));
        assert_eq!(partial.parent(), Some(Path::new("/a/b")));
        assert!(partial
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("chain.snapshot.partial-"));
    }
}
