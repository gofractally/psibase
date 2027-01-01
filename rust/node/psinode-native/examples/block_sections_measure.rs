//! Measures, on the block log of a chain made BEFORE blocks had sections
//! (`Block { header, transactions: Vec<SignedTransaction> }`, the header's
//! `trxMerkleRoot`), what doc/consensus/block-sections.md changes:
//!
//! - what the bytes of a block are made of (header, transaction bodies,
//!   claims, proofs, subjective data, encoding);
//! - the size of the same block in the new layout, with and without its
//!   proofs section;
//! - the time to make the header's hash of the transactions: the Merkle
//!   root as it was, and the tree, the proof hash and `trxHash` as they
//!   are.
//!
//! ```sh
//! cargo run --offline --locked --release -p psinode-native --example block_sections_measure -- <a COPY of a node's database directory> [first block] [last block]
//! ```
//!
//! The store is opened read-only; give it a copy all the same.
//!
//! With `PSIBASE_DUMP_SECTIONS=<directory>` it also writes, for each block,
//! the block in sections with and without its proofs and each section alone
//! (`<block number>.full`, `.stripped`, `.transactions`, `.subjective`,
//! `.proofs`), for measuring codecs on them.
#![allow(non_snake_case)]

use psibase::{
    sha256, Block, BlockHashes, BlockHeader, Checksum256, DbId, Merkle, SignedTransaction,
    Transaction,
};
use psinode_native::db::{Database, SharedDatabase};
use psinode_storage::{DatabaseConfig, OpenMode};
use std::time::{Duration, Instant};

/// The block as it was.
#[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack)]
struct BlockBefore {
    header: BlockHeader,
    transactions: Vec<SignedTransaction>,
}

/// The leaf of the Merkle tree as it was.
#[derive(psio::PsszPack)]
struct TransactionInfo {
    transactionId: Checksum256,
    signatureHash: Checksum256,
    subjectiveDataHash: Checksum256,
}

fn merkle_root(transactions: &[SignedTransaction]) -> Checksum256 {
    let mut merkle = Merkle::default();
    for trx in transactions {
        merkle.push(&TransactionInfo {
            transactionId: sha256(trx.transaction.bytes()),
            signatureHash: sha256(&psio::to_pssz(&trx.proofs)),
            subjectiveDataHash: sha256(&psio::to_pssz(
                trx.subjectiveData.as_ref().expect("in a block"),
            )),
        });
    }
    merkle.root()
}

#[derive(Default)]
struct Totals {
    blocks: u64,
    transactions: u64,
    user_transactions: u64,
    before: u64,
    full: u64,
    stripped: u64,
    header: u64,
    transaction_bytes: u64,
    actions: u64,
    claims: u64,
    proofs: u64,
    proof_items: u64,
    subjective: u64,
    subjective_items: u64,
    merkle: Duration,
    hashes: Duration,
    hash_of_wire: Duration,
    close: Duration,
    arrival: Duration,
    stored_full: u64,
    stored_stripped: u64,
    store: Duration,
    store_plain: Duration,
    recompress: Duration,
    plain_row: u64,
    load: Duration,
    by_level: [(u64, Duration); 2],
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(args.get(1).expect("a database directory"));
    let first: u32 = args.get(2).map_or(2, |a| a.parse().unwrap());
    let last: u32 = args.get(3).map_or(u32::MAX, |a| a.parse().unwrap());
    let shared = SharedDatabase::open(
        &dir,
        &DatabaseConfig::with_sizes(1 << 30),
        OpenMode::ReadOnly,
    )
    .expect("the store");
    let database = Database::new(shared.clone(), shared.get_head());
    let _session = database.start_read().expect("a read session");

    let mut all = Totals::default();
    // Blocks with at least one transaction a client pushed
    let mut busy = Totals::default();
    let mut subjective_sizes: std::collections::BTreeMap<(usize, usize), u64> = Default::default();
    let mut largest = 0usize;
    let mut key = psio::to_key(&first);
    while let Some(kv) = database
        .kv_greater_equal_raw(DbId::BlockLog, &key, 0)
        .expect("a row")
    {
        key = kv.key.clone();
        key.push(0);
        let Ok(before) = psio::from_pssz::<BlockBefore>(&kv.value) else {
            eprintln!(
                "a row of the block log is not a block as it was ({} bytes)",
                kv.value.len()
            );
            continue;
        };
        if before.header.blockNum > last {
            break;
        }
        // The same block in sections.
        let mut block = Block {
            header: before.header.clone(),
            proofs: Some(Vec::new()),
            ..Default::default()
        };
        for trx in before.transactions.iter().cloned() {
            block.push(trx);
        }
        block.proofHash = psibase::proof_hash(block.proofs.as_ref().unwrap());
        let full = psio::to_pssz(&block);
        let stripped = psio::to_pssz(&block.clone().without_proofs());

        // For measuring codecs on them (doc/consensus/block-sections.md,
        // section 10): the block's two forms and each section alone.
        if let Some(out) = std::env::var_os("PSIBASE_DUMP_SECTIONS") {
            let out = std::path::PathBuf::from(out);
            let signed = before
                .transactions
                .iter()
                .filter(|t| !t.proofs.is_empty())
                .count();
            let name = |part: &str| out.join(format!("{:06}.{part}", before.header.blockNum));
            std::fs::write(name("full"), &full).unwrap();
            std::fs::write(name("stripped"), &stripped).unwrap();
            std::fs::write(name("transactions"), psio::to_pssz(&block.transactions)).unwrap();
            std::fs::write(name("subjective"), psio::to_pssz(&block.subjectiveData)).unwrap();
            std::fs::write(
                name("proofs"),
                psio::to_pssz(block.proofs.as_ref().unwrap()),
            )
            .unwrap();
            println!(
                "block {} transactions {} signed {} bytes {}",
                before.header.blockNum,
                before.transactions.len(),
                signed,
                full.len()
            );
        }

        let mut t = Totals {
            blocks: 1,
            ..Default::default()
        };
        t.transactions = before.transactions.len() as u64;
        t.before = kv.value.len() as u64;
        t.full = full.len() as u64;
        t.stripped = stripped.len() as u64;
        t.header = psio::to_pssz(&before.header).len() as u64;
        for (index, trx) in before.transactions.iter().enumerate() {
            let decoded: Transaction =
                psio::from_pssz(trx.transaction.bytes()).expect("a transaction");
            t.transaction_bytes += trx.transaction.len() as u64;
            t.actions += psio::to_pssz(&decoded.actions).len() as u64;
            t.claims += psio::to_pssz(&decoded.claims).len() as u64;
            t.proofs += trx.proofs.iter().map(|p| p.len() as u64).sum::<u64>();
            t.proof_items += trx.proofs.len() as u64;
            let subjective = trx.subjectiveData.as_ref().expect("in a block");
            t.subjective += subjective.iter().map(|s| s.len() as u64).sum::<u64>();
            t.subjective_items += subjective.len() as u64;
            *subjective_sizes
                .entry((index.min(1), subjective.len()))
                .or_default() += 1;
            if !trx.proofs.is_empty() {
                t.user_transactions += 1;
            }
        }
        largest = largest.max(before.transactions.len());

        // The header's hash, as it was and as it is. Each is run several
        // times and the fastest kept (the machine is shared).
        let fastest = |f: &mut dyn FnMut()| {
            (0..5)
                .map(|_| {
                    let started = Instant::now();
                    f();
                    started.elapsed()
                })
                .min()
                .unwrap()
        };
        let mut root = [0u8; 32];
        t.merkle =
            fastest(&mut || root = merkle_root(std::hint::black_box(&before.transactions)).into());
        assert_eq!(
            root,
            before.header.trxMerkleRootWas(),
            "block {}",
            before.header.blockNum
        );
        // Fed a transaction at a time, as a producer and a validator do.
        let mut hashes = BlockHashes::new(block.header.previous);
        t.hashes = fastest(&mut || {
            hashes = BlockHashes::new(block.header.previous);
            for trx in std::hint::black_box(&before.transactions) {
                hashes.push(trx);
            }
        });
        let mut trx_hash = [0u8; 32];
        t.close = fastest(&mut || trx_hash = std::hint::black_box(&hashes).trx_hash().into());
        assert_eq!(psibase::trx_hash(&block), Some(trx_hash).map(Into::into));
        // What a node does when a block arrives (R7): the body held to
        // the header, in one pass over the sections.
        block.header.trxHash = trx_hash.into();
        t.arrival =
            fastest(&mut || assert!(psibase::body_matches_header(std::hint::black_box(&block))));
        // The block log's row (section 11): its size with and without the
        // proofs, and the time to make it and to read it back.
        let mut row = Vec::new();
        t.store = fastest(&mut || row = psibase::to_stored(std::hint::black_box(&block)));
        let mut plain = Vec::new();
        t.store_plain =
            fastest(&mut || plain = psibase::to_stored_with(std::hint::black_box(&block), None));
        t.plain_row = plain.len() as u64;
        t.recompress = fastest(&mut || {
            std::hint::black_box(psibase::compress_stored(std::hint::black_box(&plain)).ok());
        });
        t.load = fastest(&mut || assert!(psibase::from_stored(std::hint::black_box(&row)).is_ok()));
        t.stored_full = row.len() as u64;
        // Every part at one level, without the writer's own choices.
        for (i, level) in [1, 3].into_iter().enumerate() {
            let mut at_level = Vec::new();
            let took = fastest(&mut || {
                at_level = psibase::to_stored_with(std::hint::black_box(&block), Some(level))
            });
            t.by_level[i] = (at_level.len() as u64, took);
        }
        t.stored_stripped = psibase::to_stored(&block.clone().without_proofs()).len() as u64;
        // For comparison: SHA-256 once over the block's packed bytes, the
        // least any hash of the body as it travels could cost.
        t.hash_of_wire = fastest(&mut || {
            std::hint::black_box(sha256(std::hint::black_box(&full)));
        });

        for (total, only_signed) in [(&mut all, false), (&mut busy, true)] {
            if only_signed && t.user_transactions == 0 {
                continue;
            }
            total.blocks += 1;
            total.transactions += t.transactions;
            total.user_transactions += t.user_transactions;
            total.before += t.before;
            total.full += t.full;
            total.stripped += t.stripped;
            total.header += t.header;
            total.transaction_bytes += t.transaction_bytes;
            total.actions += t.actions;
            total.claims += t.claims;
            total.proofs += t.proofs;
            total.proof_items += t.proof_items;
            total.subjective += t.subjective;
            total.subjective_items += t.subjective_items;
            total.merkle += t.merkle;
            total.hashes += t.hashes;
            total.hash_of_wire += t.hash_of_wire;
            total.close += t.close;
            total.arrival += t.arrival;
            total.stored_full += t.stored_full;
            total.stored_stripped += t.stored_stripped;
            total.store += t.store;
            total.load += t.load;
            total.store_plain += t.store_plain;
            total.recompress += t.recompress;
            total.plain_row += t.plain_row;
            for i in 0..2 {
                total.by_level[i].0 += t.by_level[i].0;
                total.by_level[i].1 += t.by_level[i].1;
            }
        }
    }

    for (name, t) in [
        ("every block", &all),
        ("blocks with a signed transaction", &busy),
    ] {
        if t.blocks == 0 {
            continue;
        }
        let per = |n: u64, d: u64| n as f64 / d.max(1) as f64;
        let share = |n: u64| 100.0 * n as f64 / t.before.max(1) as f64;
        println!(
            "== {name}: {} blocks, {} transactions ({} with proofs)",
            t.blocks, t.transactions, t.user_transactions
        );
        println!("block bytes as it was          {:>12}  {:>9.1} per block  {:>7.1} per transaction with proofs", t.before, per(t.before, t.blocks), per(t.before, t.user_transactions));
        println!(
            "  header                       {:>12}  {:>5.1} %",
            t.header,
            share(t.header)
        );
        println!(
            "  packed transactions          {:>12}  {:>5.1} %",
            t.transaction_bytes,
            share(t.transaction_bytes)
        );
        println!(
            "    of which actions           {:>12}  {:>5.1} %",
            t.actions,
            share(t.actions)
        );
        println!(
            "    of which claims            {:>12}  {:>5.1} %",
            t.claims,
            share(t.claims)
        );
        println!(
            "  proofs ({} items)       {:>12}  {:>5.1} %",
            t.proof_items,
            t.proofs,
            share(t.proofs)
        );
        println!(
            "  subjective data ({} items) {:>9}  {:>5.1} %",
            t.subjective_items,
            t.subjective,
            share(t.subjective)
        );
        let encoding = t.before - t.header - t.transaction_bytes - t.proofs - t.subjective;
        println!(
            "  offsets and lengths          {:>12}  {:>5.1} %",
            encoding,
            share(encoding)
        );
        println!("in sections, with proofs       {:>12}  {:>9.1} per block  {:>7.1} per transaction with proofs", t.full, per(t.full, t.blocks), per(t.full, t.user_transactions));
        println!("in sections, without proofs    {:>12}  {:>9.1} per block  {:>7.1} per transaction with proofs  ({:.1} % of with)", t.stripped, per(t.stripped, t.blocks), per(t.stripped, t.user_transactions), 100.0 * t.stripped as f64 / t.full as f64);
        println!("block log row, with proofs     {:>12}  {:>9.1} per block  {:>7.1} per transaction with proofs  ({:.1} % of the block)", t.stored_full, per(t.stored_full, t.blocks), per(t.stored_full, t.user_transactions), 100.0 * t.stored_full as f64 / t.full as f64);
        println!("block log row, without proofs  {:>12}  {:>9.1} per block  {:>7.1} per transaction with proofs  ({:.1} % of the block without)", t.stored_stripped, per(t.stored_stripped, t.blocks), per(t.stored_stripped, t.user_transactions), 100.0 * t.stored_stripped as f64 / t.stripped as f64);
        let micros = |d: Duration, n: u64| d.as_secs_f64() * 1e6 / n.max(1) as f64;
        println!(
            "Merkle root as it was          {:>9.2} us per block  {:>7.3} us per transaction",
            micros(t.merkle, t.blocks),
            micros(t.merkle, t.transactions)
        );
        println!(
            "the tree and the proofs, fed   {:>9.2} us per block  {:>7.3} us per transaction",
            micros(t.hashes, t.blocks),
            micros(t.hashes, t.transactions)
        );
        println!(
            "the root and trxHash, at the end {:>7.2} us per block",
            micros(t.close, t.blocks)
        );
        println!(
            "body held to the header (R7)   {:>9.2} us per block  {:>7.3} us per transaction",
            micros(t.arrival, t.blocks),
            micros(t.arrival, t.transactions)
        );
        println!(
            "block to its row (deflate)     {:>9.2} us per block  {:>7.3} us per transaction",
            micros(t.store, t.blocks),
            micros(t.store, t.transactions)
        );
        for (i, level) in [1, 3].into_iter().enumerate() {
            println!("  every part at deflate {level}      {:>9.2} us per block  {:>12} bytes ({:.1} % of the block)", micros(t.by_level[i].1, t.blocks), t.by_level[i].0, 100.0 * t.by_level[i].0 as f64 / t.full as f64);
        }
        println!(
            "block to its row as it is      {:>9.2} us per block  {:>12} bytes (the block thread)",
            micros(t.store_plain, t.blocks),
            t.plain_row
        );
        println!(
            "that row to the deflated row   {:>9.2} us per block  (the worker)",
            micros(t.recompress, t.blocks)
        );
        println!(
            "row to its block (inflate)     {:>9.2} us per block  {:>7.3} us per transaction",
            micros(t.load, t.blocks),
            micros(t.load, t.transactions)
        );
        println!(
            "SHA-256 of the packed block    {:>9.2} us per block",
            micros(t.hash_of_wire, t.blocks)
        );
    }
    println!("most transactions in a block: {largest}");
    println!(
        "subjective data items per transaction (first of block / later; items; transactions):"
    );
    for ((later, items), count) in subjective_sizes {
        println!(
            "  {} {items} items: {count}",
            if later == 0 { "first" } else { "later" }
        );
    }
}

trait Was {
    fn trxMerkleRootWas(&self) -> Checksum256;
}
impl Was for BlockHeader {
    /// The member has the place and the size it had.
    fn trxMerkleRootWas(&self) -> Checksum256 {
        self.trxHash
    }
}
