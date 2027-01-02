//! T01 and T02 against what the node of the capture stored (the Rust node
//! since 2026-12-09, `NOTES.md`; fixture F1: the snapshot files
//! `create-snapshot --blocks` writes).
//!
//! Runs over the fixtures stored in `fixtures/` and, when
//! `PSINODE_DIFFTEST_CORPUS` names a directory, over a full capture too.
//! A file named `*.reduced.*` has had its large rows removed: everything is
//! checked on it except the state root, which needs every row.
#![allow(non_snake_case)]

use psibase::snapshot::{StateSignatureInfo, SNAPSHOT_FOOTER_ID};
use psibase::*;
use psinode_difftest::corpus;
use psinode_difftest::sig::{verify_k1, Verdict};
use psinode_difftest::snapshot_file::{maybe_gunzip, Row, SnapshotFile};
use psio::pssz::{Pssz, PsszPack, PsszUnpack, PsszValidate};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn files() -> Vec<PathBuf> {
    let files: Vec<PathBuf> = corpus::roots()
        .iter()
        .flat_map(|root| corpus::snapshot_files(root))
        .collect();
    assert!(
        !files.is_empty(),
        "no snapshot files under {:?}",
        corpus::roots()
    );
    files
}

/// A snapshot made without `--blocks` holds only the blocks that begin,
/// commit or end a consensus change, with their transactions removed (the
/// header keeps the Merkle root of the transactions it had), and only the
/// proofs a light client needs.
fn is_light(path: &Path) -> bool {
    path.file_name()
        .unwrap()
        .to_string_lossy()
        .contains(".light.")
}

fn is_reduced(path: &Path) -> bool {
    path.file_name()
        .unwrap()
        .to_string_lossy()
        .contains(".reduced.")
}

/// Decodes `bytes` as `T` the way the node does for a native write
/// (`validate_strict`), and requires that packing the value gives the same
/// bytes.
fn round_trip<T>(what: &str, bytes: &[u8]) -> T
where
    T: PsszPack<Pssz> + PsszUnpack<Pssz> + PsszValidate<Pssz>,
{
    if let Err(e) = psio::pssz::validate_strict::<Pssz, T>(bytes) {
        panic!("{}: not strictly valid: {}", what, e);
    }
    let value: T = psio::from_pssz(bytes).unwrap_or_else(|e| panic!("{}: {}", what, e));
    let again = psio::to_pssz(&value);
    assert!(again == bytes, "{}: re-encoding differs", what);
    value
}

/// Decodes a key as the tuple `K` and requires that it packs to the same
/// bytes.
fn key_round_trip<K: psio::key::KeyUnpack + psio::key::KeyPack>(what: &str, key: &[u8]) -> K {
    let value: K = psio::from_key(key).unwrap_or_else(|e| panic!("{}: key: {}", what, e));
    assert_eq!(
        psio::to_key(&value),
        key,
        "{}: key re-encoding differs",
        what
    );
    value
}

fn be32(key: &[u8]) -> u32 {
    assert_eq!(key.len(), 4, "a block log key is a u32");
    u32::from_be_bytes(key.try_into().unwrap())
}

struct Chain {
    blocks: BTreeMap<u32, Block>,
    proofs: BTreeMap<u32, Vec<u8>>,
}

fn read_chain(name: &str, file: &SnapshotFile) -> Chain {
    let mut blocks = BTreeMap::new();
    for row in file.db(DbId::BlockLog) {
        let num = be32(&row.key);
        let block: Block = round_trip(&format!("{} block {}", name, num), &row.value);
        assert_eq!(block.header.blockNum, num, "{}: block log key", name);
        blocks.insert(num, block);
    }
    let mut proofs = BTreeMap::new();
    for row in file.db(DbId::BlockProof) {
        let num = be32(&row.key);
        let proof: Vec<u8> = round_trip(&format!("{} proof {}", name, num), &row.value);
        proofs.insert(num, proof);
    }
    Chain { blocks, proofs }
}

#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: a snapshot's footer holds its signers' claims in the form before that (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "footer StateChecksum: pssz: header cuts a known field")]
fn snapshot_files_round_trip() {
    for path in files() {
        let raw = maybe_gunzip(std::fs::read(&path).unwrap()).unwrap();
        let file = SnapshotFile::parse(&raw).unwrap();
        assert!(file.to_bytes() == raw, "{}", path.display());
        // The footer is last and holds one checksum.
        let footer_start = file
            .rows
            .iter()
            .position(|r| r.db == SNAPSHOT_FOOTER_ID)
            .unwrap_or_else(|| panic!("{}: no footer", path.display()));
        assert!(file.rows[footer_start..]
            .iter()
            .all(|r| r.db == SNAPSHOT_FOOTER_ID));
        assert!(file.footer().unwrap().hash.is_some());
        println!("{}: {} rows", path.display(), file.rows.len());
    }
}

/// Every block decodes and re-encodes to the same bytes; every transaction
/// in it does too; ids link; Merkle roots match.
#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: a header that announces a change of consensus holds claims of the form before that (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "not strictly valid: pssz: header cuts a known field")]
fn blocks_decode_link_and_hash() {
    let mut total_blocks = 0;
    let mut total_links = 0;
    let mut total_trx = 0;
    let mut total_actions = 0;
    let mut with_auth_code = 0;
    let mut with_new_consensus = 0;
    let mut header_only = 0;
    let mut total_roots = 0;
    for path in files() {
        let name = path.display().to_string();
        let file = SnapshotFile::read(&path).unwrap();
        let chain = read_chain(&name, &file);
        assert!(!chain.blocks.is_empty(), "{}: no blocks", name);
        for (num, block) in &chain.blocks {
            total_blocks += 1;
            // (a) previous-id links: the id Rust computes for block n is the
            // `previous` the C++ node wrote into block n + 1.
            if let Some(next) = chain.blocks.get(&(num + 1)) {
                assert_eq!(
                    block_id(&block.header),
                    next.header.previous,
                    "{}: id of block {}",
                    name,
                    num
                );
                assert_eq!(get_block_num(&next.header.previous), *num);
                total_links += 1;
            }
            // (b) the hashes of the block's body.
            if is_light(&path) && block.transactions.is_empty() {
                header_only += 1;
            } else {
                assert!(
                    psibase::body_matches_header(block),
                    "{}: trxHash and proofHash of block {}",
                    name,
                    num
                );
                total_roots += 1;
            }
            for (i, signed) in block.transactions.iter().enumerate() {
                total_trx += 1;
                let what = format!("{} block {} transaction {}", name, num, i);
                let trx: Transaction = round_trip(&what, signed.bytes());
                total_actions += trx.actions.len();
            }
            with_auth_code += block.header.authCode.is_some() as u32;
            with_new_consensus += block.header.newConsensus.is_some() as u32;
        }
    }
    println!(
        "blocks {} (links {}, Merkle roots {}, header-only {}), transactions {}, actions {}, headers with authCode {}, with newConsensus {}",
        total_blocks, total_links, total_roots, header_only, total_trx, total_actions, with_auth_code, with_new_consensus
    );
    assert!(total_links > 0);
    assert!(total_trx > 0);
}

/// Every row of `native` (and of the subjective native tables a snapshot
/// carries) decodes as the type its table number names, strictly, and
/// re-encodes to the same bytes; so does its key, and the key is the one
/// the row's `key()` gives. A table number with no type fails the test.
#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: the status row holds claims of the form before that, and the
// code rows are of the form before a row stated its code's size (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "table 1: not strictly valid: pssz: header cuts a known field")]
fn native_rows_decode_as_their_tables() {
    let mut counts: BTreeMap<(u32, u16), usize> = BTreeMap::new();
    let dumps: Vec<PathBuf> = corpus::roots()
        .iter()
        .flat_map(|root| corpus::state_dumps(root))
        .collect();
    for path in files().into_iter().chain(dumps) {
        let name = path.display().to_string();
        let file = SnapshotFile::read(&path).unwrap();
        for row in &file.rows {
            let db = match DbId::from_u32(row.db) {
                Some(db @ (DbId::Native | DbId::NativeSubjective | DbId::PrevAuthServices)) => db,
                _ => continue,
            };
            let table = check_native_row(&name, db, row);
            *counts.entry((row.db, table)).or_default() += 1;
        }
    }
    for ((db, table), count) in &counts {
        println!("db {:>2} table {:>2}: {} rows", db, table, count);
    }
    // What a booted chain always has.
    let tables: BTreeSet<u16> = counts
        .keys()
        .filter(|(db, _)| *db == DbId::Native as u32)
        .map(|(_, t)| *t)
        .collect();
    for required in [STATUS_TABLE, CODE_TABLE, CODE_BY_HASH_TABLE, NOTIFY_TABLE] {
        assert!(tables.contains(&required), "no row of table {}", required);
    }
}

fn check_native_row(name: &str, db: DbId, row: &Row) -> u16 {
    assert!(row.key.len() >= 3, "{}: short native key", name);
    let table = u16::from_be_bytes([row.key[0], row.key[1]]);
    assert_eq!(
        row.key[2], NATIVE_TABLE_PRIMARY_INDEX,
        "{}: index byte",
        name
    );
    // (the table is last, beside what is said of the row: a failure's words then name
    // the table and the fault in one piece)
    let what = format!(
        "{} db {:?} key {} table {}",
        name,
        db,
        psio::to_hex(&row.key),
        table
    );
    let v = &row.value;
    let k = &row.key;
    // `prevAuthServices` holds a copy of part of `native` (the code of the
    // verify services as of the last irreversible block): the same tables.
    let db = if db == DbId::PrevAuthServices {
        DbId::Native
    } else {
        db
    };
    match (db, table) {
        (DbId::Native, STATUS_TABLE) => {
            let r: StatusRow = round_trip(&what, v);
            key_round_trip::<(u16, u8)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
        }
        (DbId::Native, CODE_TABLE) => {
            let r: CodeRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, AccountNumber)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
            assert_eq!(psio::to_key(&code_key(r.codeNum)), *k, "{}", what);
            assert_eq!(r.flags & !CodeRow::ALL_FLAGS, 0, "{}: unknown flags", what);
        }
        (DbId::Native, CODE_BY_HASH_TABLE) => {
            let r: CodeByHashRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, Checksum256, u8, u8)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
            assert_eq!(sha256(&r.code), r.codeHash, "{}: codeHash", what);
        }
        (DbId::Native, TRANSACTION_WASM_CONFIG_TABLE | PROOF_WASM_CONFIG_TABLE) => {
            let _: WasmConfigRow = round_trip(&what, v);
            key_round_trip::<(u16, u8)>(&what, k);
            assert_eq!(psio::to_key(&wasm_config_key(table)), *k, "{}", what);
        }
        (DbId::Native, CONFIG_TABLE) => {
            let r: ConfigRow = round_trip(&what, v);
            key_round_trip::<(u16, u8)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
        }
        // The record of recent blocks: one row for each slot written
        (DbId::Native, RECENT_BLOCK_TABLE) => {
            let r: RecentBlockRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, u8)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
        }
        (DbId::Native, NOTIFY_TABLE) => {
            let r: NotifyRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, u32)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
        }
        (DbId::Native, SCHEDULED_SNAPSHOT_TABLE) => {
            let r: ScheduledSnapshotRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, u32)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
        }
        (DbId::Native, INDEX_CONFIG_TABLE) => {
            let _: IndexConfigRow = round_trip(&what, v);
            key_round_trip::<(u16, u8)>(&what, k);
            assert_eq!(psio::to_key(&index_config_key()), *k, "{}", what);
        }
        (DbId::Native, DELTA_COMMIT_TABLE) => {
            let r: DeltaCommitRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, u32, AccountNumber)>(&what, k);
            assert_eq!(
                psio::to_key(&delta_commit_key(r.through, r.producer)),
                *k,
                "{}",
                what
            );
        }
        (DbId::Native, DELTA_ATTEST_TABLE) => {
            let _: DeltaAttestRow = round_trip(&what, v);
            key_round_trip::<(u16, u8)>(&what, k);
            assert_eq!(psio::to_key(&delta_attest_key()), *k, "{}", what);
        }
        (DbId::NativeSubjective, BLOCK_DATA_TABLE) => {
            let r: BlockDataRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, Checksum256)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
        }
        (DbId::NativeSubjective, CONSENSUS_CHANGE_TABLE) => {
            let r: ConsensusChangeRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, u32)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
        }
        (DbId::NativeSubjective, SNAPSHOT_TABLE) => {
            let r: SnapshotRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, Checksum256)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
        }
        (DbId::NativeSubjective, LOG_TRUNCATE_TABLE) => {
            let r: LogTruncateRow = round_trip(&what, v);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
        }
        // Local services have their code in the subjective database.
        (DbId::NativeSubjective, CODE_TABLE) => {
            let r: CodeRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, AccountNumber)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
            assert_eq!(r.flags & !CodeRow::ALL_FLAGS, 0, "{}: unknown flags", what);
        }
        (DbId::NativeSubjective, CODE_BY_HASH_TABLE) => {
            let r: CodeByHashRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, Checksum256, u8, u8)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
            assert_eq!(sha256(&r.code), r.codeHash, "{}: codeHash", what);
        }
        (DbId::NativeSubjective, NOTIFY_TABLE) => {
            let r: NotifyRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, u32)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
        }
        (DbId::NativeSubjective, RUN_TABLE) => {
            let r: RunRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, u64)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
        }
        (DbId::NativeSubjective, USAGE_TABLE) => {
            let r: UsageRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, u8, String)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
        }
        // The node's own record of which node-local packages it brought to
        // its build (one row; after the table and the index its key has
        // the byte of the record by handle).
        (DbId::NativeSubjective, LOCAL_BUILD_TABLE) => {
            let r: LocalBuildRow = round_trip(&what, v);
            key_round_trip::<(u16, u8, u8)>(&what, k);
            assert_eq!(psio::to_key(&r.key()), *k, "{}", what);
        }
        _ => panic!("{}: no type for this table", what),
    }
    table
}

/// The status row describes the head: its id is the id Rust computes, the
/// header's `consensusState` is the hash of the row's `consensus`, the
/// chain id is the id of the first block.
#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: a header that announces a change of consensus holds claims of the form before that (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "not strictly valid: pssz: header cuts a known field")]
fn status_row_matches_the_chain() {
    for path in files() {
        let name = path.display().to_string();
        let file = SnapshotFile::read(&path).unwrap();
        let chain = read_chain(&name, &file);
        let key = psio::to_key(&status_key());
        let row = file
            .db(DbId::Native)
            .find(|r| r.key == key)
            .unwrap_or_else(|| panic!("{}: no status row", name));
        let status: StatusRow = round_trip(&name, &row.value);
        let head = status.head.as_ref().expect("a booted chain has a head");
        // The id the C++ node stored for its head is the id Rust computes
        // from the stored header.
        assert_eq!(block_id(&head.header), head.blockId, "{}: head id", name);
        assert_eq!(BlockInfo::new(head.header.clone()), *head);
        assert_eq!(get_block_num(&head.blockId), head.header.blockNum);
        // (d) consensusState.
        assert_eq!(
            sha256(&psio::to_pssz(&status.consensus)),
            head.header.consensusState,
            "{}: consensusState",
            name
        );
        // The stored head is the block in the log, without authCode.
        if let Some(block) = chain.blocks.get(&head.header.blockNum) {
            let mut header = block.header.clone();
            header.authCode = None;
            assert_eq!(header, head.header, "{}: head header", name);
        }
        if let Some(next) = chain.blocks.get(&(head.header.blockNum + 1)) {
            assert_eq!(next.header.previous, head.blockId, "{}", name);
        }
        // The next block's header is prepared in `current`.
        assert_eq!(status.current.previous, head.blockId, "{}", name);
        assert_eq!(status.current.blockNum, head.header.blockNum + 1);
        if let Some(genesis) = chain.blocks.get(&2) {
            assert_eq!(
                status.chainId,
                block_id(&genesis.header),
                "{}: chainId",
                name
            );
            assert_eq!(genesis.header.previous, [0u8; 32]);
        }
        println!(
            "{}: head {} {}",
            name,
            head.header.blockNum,
            psio::to_hex(head.blockId)
        );
    }
}

/// (c) The state root: `KvMerkle` over the file's `service` rows and over
/// its `native` rows is the `StateChecksum` the C++ tool wrote in the
/// footer, which the producers signed.
#[test]
fn state_root_matches_the_signed_checksum() {
    let mut checked = 0;
    for path in files() {
        if is_reduced(&path) {
            continue;
        }
        let name = path.display().to_string();
        let file = SnapshotFile::read(&path).unwrap();
        let expected = file.footer().unwrap().hash.unwrap();
        let root = |db: DbId| {
            kv_merkle_root(file.db(db).map(|r| (r.key.as_slice(), r.value.as_slice()))).unwrap()
        };
        let rows = file.db(DbId::MerkleRows).map(|r| {
            (
                r.key[..].try_into().unwrap(),
                r.value[..].try_into().unwrap(),
            )
        });
        let actual = StateChecksum {
            serviceRoot: root(DbId::Service),
            nativeRoot: root(DbId::Native),
            stateRoot: psibase::provable::root(&rows.collect()),
            eventsRoots: None,
            // (Not of the rows: what names the state delta of the
            // file's block is the footer's word.)
            headDelta: expected.headDelta,
        };
        assert_eq!(actual, expected, "{}", name);
        println!(
            "{}: service {} rows, native {} rows: roots match",
            name,
            file.db(DbId::Service).count(),
            file.db(DbId::Native).count()
        );
        checked += 1;
    }
    if corpus::full_corpus().is_some() {
        assert!(checked > 0, "the full corpus has no complete snapshot file");
    } else {
        println!(
            "state roots need a full capture (PSINODE_DIFFTEST_CORPUS); {} checked",
            checked
        );
    }
}

/// Every producer key that ever appears in the chain, by producer.
fn producer_claims(
    chain: &Chain,
    status: Option<&StatusRow>,
) -> BTreeMap<AccountNumber, Vec<Claim>> {
    let mut result: BTreeMap<AccountNumber, Vec<Claim>> = BTreeMap::new();
    let mut add = |consensus: &Consensus| {
        for producer in consensus.data.producers() {
            let claims = result.entry(producer.name).or_default();
            if !claims.contains(&producer.auth) {
                claims.push(producer.auth.clone());
            }
        }
    };
    for block in chain.blocks.values() {
        if let Some(consensus) = &block.header.newConsensus {
            add(consensus);
        }
    }
    if let Some(status) = status {
        add(&status.consensus.current);
        if let Some(next) = &status.consensus.next {
            add(&next.consensus);
        }
    }
    result
}

/// The signature preimages: a signature the C++ node made verifies over the
/// preimage Rust builds. For a block: `00 ce a8 'B' || blockId`. For a state
/// checksum: `00 ce a8 'C' || sha256(pssz(StateChecksum))`.
#[test]
// Waits for the stored fixtures to be captured again by a Rust node whose packages name
// code by its whole hash: a header that announces a change of consensus holds claims of the form before that (gofractally/psibase#3275).
// Take this mark out in the commit that lands the capture: a pass is red.
#[should_panic(expected = "not strictly valid: pssz: header cuts a known field")]
fn signatures_verify_over_rust_preimages() {
    let mut blocks_verified = 0;
    let mut blocks_unsigned = 0;
    let mut states_verified = 0;
    for path in files() {
        let name = path.display().to_string();
        let file = SnapshotFile::read(&path).unwrap();
        let chain = read_chain(&name, &file);
        let key = psio::to_key(&status_key());
        let status: Option<StatusRow> = file
            .db(DbId::Native)
            .find(|r| r.key == key)
            .map(|r| psio::from_pssz(&r.value).unwrap());
        let claims = producer_claims(&chain, status.as_ref());
        for (num, block) in &chain.blocks {
            let Some(signature) = chain.proofs.get(num) else {
                assert!(is_light(&path), "{}: no proof for block {}", name, num);
                continue;
            };
            if signature.is_empty() {
                blocks_unsigned += 1;
                continue;
            }
            let preimage = BlockSignatureInfo::new(&block_id(&block.header));
            let keys = claims
                .get(&block.header.producer)
                .cloned()
                .unwrap_or_default();
            let verdicts: Vec<Verdict> = keys
                .iter()
                .map(|claim| verify_k1(claim, preimage.as_ref(), signature))
                .collect();
            assert!(
                verdicts.contains(&Verdict::Valid),
                "{}: signature of block {} by {}: {:?}",
                name,
                num,
                block.header.producer,
                verdicts
            );
            blocks_verified += 1;
        }
        let footer = file.footer().unwrap();
        let preimage = StateSignatureInfo::new(footer.hash.as_ref().unwrap());
        for signature in &footer.signatures {
            assert_eq!(
                verify_k1(&signature.claim, preimage.as_ref(), &signature.rawData),
                Verdict::Valid,
                "{}: state signature by {}",
                name,
                signature.account
            );
            assert_eq!(signature.key(), StateSignature::key_for(signature.account));
            states_verified += 1;
        }
    }
    println!(
        "block signatures verified {} (unsigned blocks {}), state signatures verified {}",
        blocks_verified, blocks_unsigned, states_verified
    );
    assert!(blocks_verified > 0);
    assert!(states_verified > 0);
}
