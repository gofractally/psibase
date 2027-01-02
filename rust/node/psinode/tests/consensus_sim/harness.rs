//! The simulation: several real nodes on one thread, a virtual clock, and a
//! network that is a queue of this struct.
//!
//! * A node is a `psinode::node::Node` over a real `ForkDb` on a database of
//!   its own (a temporary directory, kept across a restart of the node),
//!   executing blocks with the chain's services. The chain's `transact` is
//!   the test service `MockTransact`, the Rust form (`mock-transact/`) of
//!   the one the C++ suites boot with (`packages/psibase_tests`): it does
//!   `setConsensus` and `setVerify` and nothing else.
//! * The clock is `psinode::clock::mock`: every timer of every node reads
//!   it. [`Sim::run_for`] moves it from one due time to the next (a queued
//!   delivery, a node's deadline) and never sleeps.
//! * A connection is a [`Link`] between two ends, each a node or a
//!   [`Puppet`] (a scripted peer: what the test sends through it arrives as
//!   from any peer, and it keeps what the node sends it). Frames are
//!   delivered after the link's latency and a random delay in
//!   `[0, jitter]` each, and are dropped when the link is cut. One
//!   direction of one link keeps its order, as a TCP connection does (a
//!   node relies on it: it sends a peer the blocks after those it has sent
//!   it); what jitter reorders is the frames of different links.
//! * Random numbers: the nodes draw from the mock's seeded generator; the
//!   harness has a generator of its own from the same seed ([`Rng`]).
//!   Nothing reads the wall clock or the system's generator, so a run is
//!   reproduced by its seed.
//!
//! After every call into a node [`Sim`] checks what must always hold
//! ([`Sim::check_invariants`]): a node's irreversible block never moves
//! back, and no two nodes have different irreversible blocks at one height.

#![allow(dead_code)]

use psibase::{
    AccountNumber, Action, BftConsensus, BlockHeader, BlockInfo, BlockTime, CftConsensus,
    Checksum256, Claim, CodeRow, ConsensusData, GenesisActionData, GenesisService, JointConsensus,
    MethodNumber, PendingConsensus, Producer, SignedBlock, SignedTransaction, Tapos, TermNum,
    TimePointSec, Transaction,
};
use psinode::blocknet::ProducerState;
use psinode::clock;
use psinode::node::{Action as NodeAction, Node};
use psinode_native::db::SharedDatabase;
use psinode_native::fork_db::{BlockHeaderState, ForkDb, ForkError, ForkResult};
use psinode_native::system_context::SystemContext;
use psinode_native::ui_events::{Counters, EventLimits, MarkedOutlet, UiEventHub};
use psinode_native::vm_engine::WasmCache;
use psinode_net::{
    BlockConfirm, BlockMessage, CommitMessage, Message, PeerId, PrepareMessage, ProducerConfirm,
    SignedMessage, ViewChangeMessage,
};
use psinode_storage::{DatabaseConfig, OpenMode};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

// ---------------------------------------------------------------------------
// Names, the service, the log
// ---------------------------------------------------------------------------

pub fn account(name: &str) -> AccountNumber {
    if let [role @ b'a'..=b'g'] = name.as_bytes() {
        if let Some(ids) = SCRIPTED_ROLES.get() {
            return ids[usize::from(*role - b'a')];
        }
    }
    name.parse().unwrap()
}

pub fn accounts(names: &[&str]) -> Vec<AccountNumber> {
    names.iter().map(|name| account(name)).collect()
}

pub fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

pub fn millis(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// `MockTransact.wasm`: the copy beside this file, built from
/// `mock-transact/` (its `build.sh`), the Rust form of
/// `packages/psibase_tests/src/MockTransact.cpp`.
pub fn mock_transact() -> Vec<u8> {
    include_bytes!("MockTransact.wasm").to_vec()
}

/// `MockTransactMarked.wasm`: `mock-transact` built with its feature
/// `marked`. As [`mock_transact`], and the start of every block emits one
/// UI event that names `alice` and carries the notify mark: every block
/// of a chain booted with it has a marked event
/// (gofractally/psibase#2856).
pub fn mock_transact_marked() -> Vec<u8> {
    include_bytes!("MockTransactMarked.wasm").to_vec()
}

/// What a node's outlet of marked events was handed, over all the lives
/// of the node: each block, and how many blocks it had waited for final
/// (the outbox's `marked_lag` as that block left).
#[derive(Default)]
pub struct MarkedTaken {
    counters: Mutex<Option<Arc<Counters>>>,
    blocks: Mutex<Vec<(u32, Checksum256, u64)>>,
}

impl MarkedOutlet for MarkedTaken {
    fn marked(&self, block: psibase::MarkedBlock) -> bool {
        let lag = self
            .counters
            .lock()
            .unwrap()
            .as_ref()
            .map_or(0, |c| c.marked_lag.load(Ordering::Relaxed));
        self.blocks
            .lock()
            .unwrap()
            .push((block.block, block.id, lag));
        true
    }
}

thread_local! {
    // SingleNode scripts use a..g as roles in increasing producer-ID order.
    // Leave real names alone in the network simulations and the fuzzer.
    static SCRIPTED_ROLES: Cell<Option<[AccountNumber; 7]>> = const { Cell::new(None) };
    /// Who the thread is running (a node's name, or "main").
    static HOST: RefCell<String> = const { RefCell::new(String::new()) };
    /// The last lines logged, for the report of a failure.
    static RECENT: RefCell<VecDeque<String>> = const { RefCell::new(VecDeque::new()) };
    /// Every line a node logged above info since the simulation started
    /// (`warned`).
    static WARNED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

const RECENT_LINES: usize = 300;

struct SimLog;

impl log::Log for SimLog {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::max_level()
    }
    fn log(&self, record: &log::Record) {
        if record.level() > log::max_level() || !clock::mock::installed() {
            return;
        }
        let line = format!(
            "{:>10.3} [{}] [{}] {}",
            clock::mock::elapsed().as_secs_f64(),
            HOST.with(|h| h.borrow().clone()),
            record.target(),
            record.args()
        );
        if std::env::var_os("SIM_LOG").is_some() {
            eprintln!("{line}");
        }
        if record.level() <= log::Level::Warn {
            WARNED.with(|warned| warned.borrow_mut().push(line.clone()));
        }
        RECENT.with(|recent| {
            let mut recent = recent.borrow_mut();
            if recent.len() == RECENT_LINES {
                recent.pop_front();
            }
            recent.push_back(line);
        });
    }
    fn flush(&self) {}
}

fn install_log() {
    static LOG: SimLog = SimLog;
    let _ = log::set_logger(&LOG);
    // `SIM_LOG=debug`: the nodes' debug lines too (every message).
    log::set_max_level(match std::env::var("SIM_LOG").as_deref() {
        Ok("debug") => log::LevelFilter::Debug,
        _ => log::LevelFilter::Info,
    });
    RECENT.with(|recent| recent.borrow_mut().clear());
    WARNED.with(|warned| warned.borrow_mut().clear());
}

fn set_host(name: &str) {
    HOST.with(|h| {
        let mut h = h.borrow_mut();
        h.clear();
        h.push_str(name);
    });
}

/// What the harness itself says, in the nodes' log.
pub fn note(text: impl AsRef<str>) {
    set_host("main");
    log::info!(target: "sim", "{}", text.as_ref());
}

/// The lines logged above info so far, each as the log has it: the
/// virtual time, the node in brackets, the target in brackets, the text.
/// What the live tests ask of a C++ node's log ("logged nothing above
/// info about a peer, a block or consensus"), for a case here.
pub fn warned() -> Vec<String> {
    WARNED.with(|warned| warned.borrow().clone())
}

/// Those of [`warned`] that contain `text`.
pub fn warnings(text: &str) -> Vec<String> {
    warned()
        .into_iter()
        .filter(|line| line.contains(text))
        .collect()
}

fn recent_log() -> String {
    RECENT.with(|recent| {
        recent
            .borrow()
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    })
}

// ---------------------------------------------------------------------------
// The harness's own random numbers
// ---------------------------------------------------------------------------

/// splitmix64.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed ^ 0xA5A5_5A5A_DEAD_BEEF)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in `[0, n)`.
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    pub fn chance(&mut self, p: f64) -> bool {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64 <= p
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
}

// ---------------------------------------------------------------------------
// Consensus data, transactions, scripted blocks (C++ test_util)
// ---------------------------------------------------------------------------

fn producers_of(names: &[&str]) -> Vec<Producer> {
    names
        .iter()
        .map(|name| Producer {
            name: account(name),
            auth: Claim::default(),
            finality: None,
        })
        .collect()
}

pub fn cft(names: &[&str]) -> ConsensusData {
    ConsensusData::CftConsensus(CftConsensus {
        producers: producers_of(names),
    })
}

pub fn bft(names: &[&str]) -> ConsensusData {
    ConsensusData::BftConsensus(BftConsensus {
        producers: producers_of(names),
    })
}

pub fn producer_names(data: &ConsensusData) -> Vec<AccountNumber> {
    match data {
        ConsensusData::CftConsensus(c) => c.producers.iter().map(|p| p.name).collect(),
        ConsensusData::BftConsensus(c) => c.producers.iter().map(|p| p.name).collect(),
    }
}

pub fn is_bft(data: &ConsensusData) -> bool {
    matches!(data, ConsensusData::BftConsensus(_))
}

fn sign_trx(transaction: &Transaction) -> SignedTransaction {
    SignedTransaction {
        transaction: psio::pssz::Nested::new(transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

/// The same transaction stating the budget `budget` for its claims
/// (`claimBudget`), with no proof.
pub fn stating(trx: &SignedTransaction, budget: u16) -> SignedTransaction {
    let mut transaction =
        psio::pssz::try_from_pssz_trusted::<Transaction>(trx.transaction.bytes()).unwrap();
    transaction.tapos.claimBudget = budget;
    sign_trx(&transaction)
}

fn set_consensus_action(producers: &ConsensusData) -> Action {
    Action {
        sender: account("producers"),
        service: account("producers"),
        method: MethodNumber::from("setConsensus"),
        rawData: psio::to_pssz(&(producers.clone(),)),
    }
}

/// C++ `makeBoot`.
pub fn make_boot(producers: &ConsensusData) -> Vec<SignedTransaction> {
    make_boot_with(producers, mock_transact())
}

/// The verify service for secp256k1 keys, as the node's own tests have it
/// (built from `packages/system/VerifyK1/service-rs`).
pub fn verify_k1() -> Vec<u8> {
    include_bytes!("../../../psinode-native/tests/data/verify-k1-service.wasm").to_vec()
}

/// What a transaction's claim names to be checked by that code on a chain
/// of [`make_boot_keyed`]: the hash of the code as the first block stores
/// it (doc/consensus/claims-build.md, H.2).
pub fn verify_k1_hash() -> psibase::Checksum256 {
    psibase::CodeByHashRow::of_module(&verify_k1(), 0, 0).codeHash
}

/// What a claim names to be checked by the module `code` once
/// [`Sim::set_verify`] has made it a verify service's: the hash of the
/// code as the mock `transact` stores it, which is the module itself in a
/// stream that is not compressed.
pub fn verify_hash(code: &[u8]) -> psibase::Checksum256 {
    psibase::sha256(&psibase::code_not_compressed(code))
}

/// [`make_boot`] of a chain whose `transact` is `transact`.
pub fn make_boot_with(producers: &ConsensusData, transact: Vec<u8>) -> Vec<SignedTransaction> {
    make_boot_of(producers, transact, false)
}

/// C++ `makeBoot(producers, true)`: the chain has the verify service
/// `verify-k1` from its first block, so a transaction's claim can be
/// checked.
pub fn make_boot_keyed(producers: &ConsensusData) -> Vec<SignedTransaction> {
    make_boot_of(producers, mock_transact(), true)
}

fn make_boot_of(
    producers: &ConsensusData,
    transact: Vec<u8>,
    keyed: bool,
) -> Vec<SignedTransaction> {
    let mut services = vec![GenesisService::of_module(
        account("transact"),
        CodeRow::IS_PRIVILEGED,
        0,
        &transact,
    )];
    if keyed {
        services.push(GenesisService::of_module(
            psibase::VERIFY_K1,
            CodeRow::IS_VERIFY,
            0,
            &verify_k1(),
        ));
    }
    let data = GenesisActionData {
        debug: None,
        memo: String::new(),
        services,
    };
    vec![
        sign_trx(&Transaction {
            tapos: Tapos::default(),
            actions: vec![Action {
                sender: account("psibase"),
                service: account("psibase"),
                method: MethodNumber::from("boot"),
                rawData: psio::to_pssz(&data),
            }],
            claims: Vec::new(),
        }),
        sign_trx(&Transaction {
            tapos: Tapos {
                expiration: TimePointSec::from_ticks(2),
                ..Default::default()
            },
            actions: vec![set_consensus_action(producers)],
            claims: Vec::new(),
        }),
    ]
}

/// C++ `setProducers(const ConsensusData&)`: the transaction of a scripted
/// block.
pub fn set_producers_trx(producers: &ConsensusData) -> Transaction {
    Transaction {
        tapos: Tapos::default(),
        actions: vec![set_consensus_action(producers)],
        claims: Vec::new(),
    }
}

/// A transaction `MockTransact` refuses ("wrong service"): a block that
/// holds it is invalid.
pub fn invalid_trx() -> Transaction {
    Transaction {
        tapos: Tapos::default(),
        actions: vec![Action::default()],
        claims: Vec::new(),
    }
}

fn tapos_after(info: &BlockInfo) -> Tapos {
    Tapos {
        expiration: TimePointSec::from_ticks(i64::from(info.header.time.ticks()) + 2),
        flags: 0,
        refBlockIndex: psibase::recent_block_slots(info.header.blockNum).0,
        claimBudget: 0,
    }
}

/// A block a test made (C++ `TestBlock`), with the consensus state after it.
#[derive(Clone)]
pub struct TestBlock {
    pub block: SignedBlock,
    pub state: JointConsensus,
}

impl TestBlock {
    pub fn info(&self) -> BlockInfo {
        BlockInfo::new(self.block.block.header.clone())
    }
    pub fn id(&self) -> Checksum256 {
        self.info().blockId
    }
    pub fn num(&self) -> u32 {
        self.block.block.header.blockNum
    }
    pub fn message(&self) -> Message {
        Message::Block(BlockMessage {
            block: psio::pssz::Nested::unchecked(psio::to_pssz(&self.block)),
        })
    }
    pub fn arg(&self) -> BlockArg {
        BlockArg {
            info: self.info(),
            state: self.state.clone(),
        }
    }
}

/// What a scripted block is built on (C++ `BlockArg`).
#[derive(Clone)]
pub struct BlockArg {
    pub info: BlockInfo,
    pub state: JointConsensus,
}

impl From<&TestBlock> for BlockArg {
    fn from(block: &TestBlock) -> BlockArg {
        block.arg()
    }
}

impl From<&BlockArg> for BlockArg {
    fn from(arg: &BlockArg) -> BlockArg {
        arg.clone()
    }
}

/// What the test changes in a scripted block.
#[derive(Default)]
pub struct BlockOptions {
    pub transactions: Vec<Transaction>,
    /// Transactions put in as they are, header and proofs: after
    /// `transactions`.
    pub signed: Vec<SignedTransaction>,
    /// `None`: the `commitNum` of the block before.
    pub commit_num: Option<u32>,
    pub confirm: Option<BlockConfirm>,
}

thread_local! {
    /// The `merkleRoot` of a block after the first of the chain booted last.
    static AFTER_BOOT: Cell<Option<Checksum256>> = const { Cell::new(None) };
}

/// The `merkleRoot` after a first block with these transactions: the state
/// tree has the code of its services and nothing else.
fn merkle_root_after(boot: &[SignedTransaction]) -> Checksum256 {
    use psibase::provable::{merkle_root, path, root, value_hash, Kind, Leaves, EMPTY};
    let boot: Transaction =
        psio::from_pssz(boot[0].transaction.bytes()).expect("the boot transaction");
    let data: GenesisActionData = psio::from_pssz(&boot.actions[0].rawData).expect("a boot");
    let leaves: Leaves = data
        .services
        .iter()
        .map(|service| {
            let code = CodeRow {
                codeNum: service.service,
                flags: service.flags,
                codeHash: psibase::sha256(&service.code),
                vmType: service.vmType,
                vmVersion: service.vmVersion,
            };
            let leaf = psibase::deployments::Leaf::of_rows(service.service, Some(&code), None);
            (
                path(Kind::Code, service.service.value, &[]),
                value_hash(&leaf.expect("it has code").row()),
            )
        })
        .collect();
    merkle_root(&root(&leaves), &EMPTY).into()
}

/// C++ `makeBlock` (test_util.cpp): a block of `producer` in `view` on
/// `prev`, one second later, as a producer of the chain would have made it.
pub fn make_block_with<'a>(
    prev: impl Into<BlockArg>,
    producer: &str,
    view: TermNum,
    options: BlockOptions,
) -> TestBlock {
    let prev: BlockArg = prev.into();
    let info = &prev.info;
    let mut state = prev.state.clone();
    let commit_num = options.commit_num.unwrap_or(info.header.commitNum);
    let mut header = BlockHeader {
        previous: info.blockId,
        blockNum: info.header.blockNum + 1,
        time: BlockTime::from_ticks(info.header.time.ticks() + 1),
        producer: account(producer),
        term: view,
        commitNum: commit_num,
        // The node executes it. No block here but the first writes what the
        // state tree holds, so the root changes once.
        merkleRoot: if info.header.blockNum == 2 {
            AFTER_BOOT.get().expect("the chain was booted")
        } else {
            info.header.merkleRoot
        },
        ..Default::default()
    };
    if state
        .next
        .as_ref()
        .is_some_and(|next| next.blockNum <= info.header.commitNum)
    {
        state.current = state.next.take().expect("checked").consensus;
    }
    // (header v2: the body is in sections, doc/consensus/block-sections.md)
    let mut body = psibase::Block {
        proofs: Some(Vec::new()),
        ..Default::default()
    };
    for mut trx in options.transactions {
        trx.tapos = tapos_after(info);
        for action in &trx.actions {
            if action.service == account("producers")
                && action.method == MethodNumber::from("setConsensus")
            {
                let (data,): (ConsensusData,) =
                    psio::from_pssz(&action.rawData).expect("setConsensus arguments");
                let mut consensus = state.current.clone();
                consensus.data = data;
                header.newConsensus = Some(consensus.clone());
                assert!(state.next.is_none(), "Joint consensus is already running");
                state.next = Some(PendingConsensus {
                    consensus,
                    blockNum: header.blockNum,
                });
            }
        }
        let mut signed = sign_trx(&trx);
        // (what the system's RPC calls returned during execution; none here)
        signed.subjectiveData = Some(Vec::new());
        body.push(signed);
    }
    for mut signed in options.signed {
        signed.subjectiveData = Some(Vec::new());
        body.push(signed);
    }
    header.consensusState = psibase::sha256(&psio::to_pssz(&state));
    body.proofHash = psibase::proof_hash(body.proofs.as_ref().expect("made with proofs"));
    header.trxHash = psibase::trx_hash(&body).expect("sections of one length");
    body.header = header;
    let mut block = SignedBlock::default();
    block.block = body;
    block.auxConsensusData = options.confirm.map(|confirm| psio::to_pssz(&confirm));
    TestBlock { block, state }
}

pub fn make_block(prev: impl Into<BlockArg>, producer: &str, view: TermNum) -> TestBlock {
    make_block_with(prev, producer, view, BlockOptions::default())
}

pub fn make_block_trx(
    prev: impl Into<BlockArg>,
    producer: &str,
    view: TermNum,
    trx: Transaction,
) -> TestBlock {
    make_block_with(
        prev,
        producer,
        view,
        BlockOptions {
            transactions: vec![trx],
            ..Default::default()
        },
    )
}

/// A block that holds `signed` as it is: its header and its proofs are the
/// test's.
pub fn make_block_signed(
    prev: impl Into<BlockArg>,
    producer: &str,
    view: TermNum,
    signed: SignedTransaction,
) -> TestBlock {
    make_block_with(
        prev,
        producer,
        view,
        BlockOptions {
            signed: vec![signed],
            ..Default::default()
        },
    )
}

/// A block that says `irreversible` is irreversible (`commitNum`).
pub fn make_block_committing(
    prev: impl Into<BlockArg>,
    producer: &str,
    view: TermNum,
    irreversible: &TestBlock,
) -> TestBlock {
    make_block_with(
        prev,
        producer,
        view,
        BlockOptions {
            commit_num: Some(irreversible.num()),
            ..Default::default()
        },
    )
}

/// A block that carries a proof of irreversibility.
pub fn make_block_confirming(
    prev: impl Into<BlockArg>,
    producer: &str,
    view: TermNum,
    confirm: BlockConfirm,
) -> TestBlock {
    make_block_with(
        prev,
        producer,
        view,
        BlockOptions {
            commit_num: Some(confirm.blockNum),
            confirm: Some(confirm),
            ..Default::default()
        },
    )
}

/// C++ `makeSibling`: another block of the same producer, view and height,
/// with a greater id (the one fork choice prefers of the two).
const ROUTING_TIMER_SLACK: Duration = Duration::from_micros(1);

pub fn make_sibling(block: &TestBlock) -> TestBlock {
    let id = block.id();
    for i in 1..1000 {
        let mut copy = block.clone();
        copy.block.block.header.time =
            BlockTime::from_ticks(block.block.block.header.time.ticks() + i);
        if copy.id() > id {
            return copy;
        }
    }
    panic!(
        "no sibling with a greater id than {id:?} (block {}, time {:?})",
        block.num(),
        block.block.block.header.time
    );
}

pub fn confirms_of(names: &[&str]) -> Vec<ProducerConfirm> {
    names
        .iter()
        .map(|name| ProducerConfirm {
            producer: account(name),
            signature: Vec::new(),
        })
        .collect()
}

/// C++ `makeBlockConfirm`.
pub fn make_block_confirm(
    committed: &TestBlock,
    producers: &[&str],
    next_producers: Option<&[&str]>,
) -> BlockConfirm {
    BlockConfirm {
        blockNum: committed.num(),
        commits: confirms_of(producers),
        nextCommits: next_producers.map(confirms_of),
        aggregate: None,
        nextAggregate: None,
    }
}

// The producers of these chains have no key: a claim that names no service
// needs no signature, and the empty proof is the producer's valid signature
// (as in the C++ suites). So a message "signed with the producer's key" is
// the message with the producer's name.

pub fn make_prepare_id(id: &Checksum256, producer: &str) -> Message {
    let msg = PrepareMessage {
        block_id: *id,
        producer: account(producer),
        signer: Claim::default(),
    };
    Message::Prepare(SignedMessage::new(&msg, Vec::new()))
}

pub fn make_prepare(block: &TestBlock, producer: &str) -> Message {
    make_prepare_id(&block.id(), producer)
}

pub fn make_commit_id(id: &Checksum256, producer: &str) -> Message {
    let msg = CommitMessage {
        block_id: *id,
        producer: account(producer),
        signer: Claim::default(),
    };
    Message::Commit(SignedMessage::new(&msg, Vec::new()))
}

pub fn make_commit(block: &TestBlock, producer: &str) -> Message {
    make_commit_id(&block.id(), producer)
}

pub fn view_change(producer: &str, view: TermNum) -> ViewChangeMessage {
    ViewChangeMessage {
        term: view,
        producer: account(producer),
        signer: Claim::default(),
        best_prepared: Checksum256::default(),
        best_prepared_term: 0,
        prepares: Vec::new(),
        nextPrepares: None,
    }
}

pub fn view_change_prepared(
    producer: &str,
    view: TermNum,
    prepared: &BlockInfo,
    preparers: &[&str],
) -> ViewChangeMessage {
    ViewChangeMessage {
        best_prepared: prepared.blockId,
        best_prepared_term: prepared.header.term,
        prepares: confirms_of(preparers),
        ..view_change(producer, view)
    }
}

pub fn signed_view_change(msg: &ViewChangeMessage) -> Message {
    Message::ViewChange(SignedMessage::new(msg, Vec::new()))
}

pub fn make_view_change(producer: &str, view: TermNum) -> Message {
    signed_view_change(&view_change(producer, view))
}

pub fn make_view_change_prepared(
    producer: &str,
    view: TermNum,
    prepared: &BlockInfo,
    preparers: &[&str],
) -> Message {
    signed_view_change(&view_change_prepared(producer, view, prepared, preparers))
}

// ---------------------------------------------------------------------------
// Nodes, puppets, links
// ---------------------------------------------------------------------------

/// What a node that starts again finds of its consensus record.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Record {
    /// The record is there, as after any restart.
    Kept,
    /// The record is lost and the node waits as a producer without a
    /// record does (`consensus_record.rs`).
    LostWaits,
    /// The record is lost and the operator says, wrongly, that this
    /// producer has signed nothing that is undecided
    /// (`--consensus-record-skip-wait`): a forgetful producer. It may sign
    /// against what it signed before, so it counts as a faulty producer.
    LostSkipsWait,
}

pub struct SimNode {
    pub name: AccountNumber,
    dir: tempfile::TempDir,
    /// `None` while the node is down.
    pub node: Option<Node>,
    next_peer: PeerId,
    /// The consensus failure the node stopped on (a real node exits).
    pub failed: bool,
    /// The irreversible block the harness last saw the node at.
    seen_commit: u32,
    /// Not held to the invariants (a node the test knows to be faulty).
    pub faulty: bool,
    /// The irreversible block when the node was last stopped.
    commit_at_stop: u32,
    /// How many times the node started with an older irreversible block
    /// than it had in memory when it was killed.
    pub restarts_behind: u32,
}

impl SimNode {
    pub fn node(&self) -> &Node {
        self.node.as_ref().expect("the node is down")
    }
    pub fn node_mut(&mut self) -> &mut Node {
        self.node.as_mut().expect("the node is down")
    }
    pub fn up(&self) -> bool {
        self.node.is_some() && !self.failed
    }
    pub fn head(&self) -> BlockInfo {
        self.node().chain.get_head_state().info.clone()
    }
    pub fn head_id(&self) -> Checksum256 {
        *self.node().chain.get_head_state().block_id()
    }
    pub fn commit_index(&self) -> u32 {
        self.node().chain.commit_index()
    }
    /// The head with its consensus state: what a scripted block is built on.
    pub fn head_arg(&self) -> BlockArg {
        self.arg_of(self.node().chain.get_head_state())
    }
    pub fn arg_of(&self, state: &BlockHeaderState) -> BlockArg {
        BlockArg {
            info: state.info.clone(),
            state: state
                .read_state(self.node().chain.system_context())
                .expect("the block's state"),
        }
    }
    pub fn record_file(&self) -> PathBuf {
        self.dir.path().join(psinode::consensus_record::FILE_NAME)
    }
}

/// A scripted peer.
pub struct Puppet {
    pub name: String,
    /// Every message a node sent it, with the link it came on.
    pub received: Vec<(usize, Message)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum End {
    Node(usize),
    Puppet(usize),
}

pub struct Link {
    pub ends: [(End, PeerId); 2],
    pub up: bool,
    pub latency: Duration,
    /// Each frame is delayed by a further random time up to this. Frames
    /// of different links then overtake each other; those of one direction
    /// of one link do not (`last_due`).
    pub jitter: Duration,
    /// When the last frame towards each side is due.
    last_due: [Duration; 2],
}

enum Event {
    /// A frame arrives at side `to` of the link.
    Deliver {
        link: usize,
        to: usize,
        frame: Vec<u8>,
    },
    /// A write the node waits for is done.
    Sent {
        node: usize,
        peer: PeerId,
        epoch: u64,
        ok: bool,
    },
}

/// How many simulations run at once in this process (`SIM_PARALLEL`).
///
/// An open store keeps about 145 MB resident whatever sizes it is given
/// (`DatabaseConfig`: "they do not reserve memory"; measured here: one node
/// 185 MB for the process, three 460, four 608, the ten of a row of
/// `joint_consensus` 1.5 GB). The test runner starts one thread for each
/// processor, and each test here has up to ten nodes: without a limit the
/// suite asks for tens of GB at its peak, on a machine that others use
/// too. Four at once is at most 6 GB, and the suite is hardly slower: one
/// test takes most of its time. (This is not what made opens fail: that
/// was the address space, `open_node`.)
const SIM_PARALLEL_DEFAULT: usize = 4;

struct Permit;

static PERMITS: (std::sync::Mutex<usize>, std::sync::Condvar) =
    (std::sync::Mutex::new(0), std::sync::Condvar::new());

impl Permit {
    fn take() -> Permit {
        let limit = std::env::var("SIM_PARALLEL")
            .ok()
            .and_then(|text| text.parse().ok())
            .filter(|n| *n > 0)
            .unwrap_or(SIM_PARALLEL_DEFAULT);
        let (count, freed) = &PERMITS;
        // (a test that panicked while it held the lock has released its
        // permit all the same: the count is right)
        let mut running = count.lock().unwrap_or_else(|e| e.into_inner());
        while *running >= limit {
            running = freed.wait(running).unwrap_or_else(|e| e.into_inner());
        }
        *running += 1;
        Permit
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        let (count, freed) = &PERMITS;
        *count.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        freed.notify_one();
    }
}

pub struct Sim {
    pub seed: u64,
    pub rng: Rng,
    pub nodes: Vec<SimNode>,
    pub puppets: Vec<Puppet>,
    pub links: Vec<Link>,
    by_peer: HashMap<(usize, PeerId), usize>,
    queue: BTreeMap<(Duration, u64), Event>,
    sequence: u64,
    /// Counts the starts of each node: an event for an earlier life of a
    /// node is dropped.
    epochs: Vec<u64>,
    /// The irreversible block of each height, by the first node that had it.
    committed: BTreeMap<u32, (Checksum256, AccountNumber)>,
    wasm_cache: WasmCache,
    /// Latency of the links `connect_all` and `partition` make.
    pub default_latency: Duration,
    pub default_jitter: Duration,
    /// The nodes whose queued actions have not been carried out.
    dirty: VecDeque<usize>,
    /// Calls into nodes so far.
    pub steps: u64,
    /// With [`Sim::new_marked`]: every node has an event hub whose
    /// hand-off of marked events is on, and this is what each node's
    /// outlet was handed (with the node's hub of now).
    marked: Option<RefCell<HashMap<AccountNumber, (Arc<MarkedTaken>, Arc<UiEventHub>)>>>,
    // Declared last: the nodes are dropped before the clock is.
    _clock: clock::mock::Guard,
    _permit: Permit,
}

/// The mock clock starts here, as the C++ `mock_clock` does: "The fake
/// block 00000000000000000000 has a timestamp of zero which prevents the
/// first real block from having a timestamp less than 1."
const START: Duration = Duration::from_secs(1);

impl Sim {
    pub fn new(seed: u64) -> Sim {
        let permit = Permit::take();
        let clock = clock::mock::install(START, seed);
        install_log();
        note(format!("seed {seed}"));
        Sim {
            seed,
            rng: Rng::new(seed),
            nodes: Vec::new(),
            puppets: Vec::new(),
            links: Vec::new(),
            by_peer: HashMap::new(),
            queue: BTreeMap::new(),
            sequence: 0,
            epochs: Vec::new(),
            committed: BTreeMap::new(),
            wasm_cache: WasmCache::new(16, None).expect("wasm cache"),
            default_latency: Duration::ZERO,
            default_jitter: Duration::ZERO,
            dirty: VecDeque::new(),
            steps: 0,
            marked: None,
            _clock: clock,
            _permit: permit,
        }
    }

    /// A simulation whose chain has a marked UI event in every block
    /// ([`mock_transact_marked`]) and whose nodes hand them over
    /// (gofractally/psibase#2856): each node has an event hub, with its
    /// own dispatch thread, and an outlet that keeps what it is handed
    /// ([`Sim::marked_taken`]).
    pub fn new_marked(seed: u64) -> Sim {
        let mut sim = Sim::new(seed);
        sim.marked = Some(RefCell::new(HashMap::new()));
        sim
    }

    /// What the outlet of node `index` was handed so far, in order: the
    /// block's number and id, and how many blocks it had waited for final.
    pub fn marked_taken(&self, index: usize) -> Vec<(u32, Checksum256, u64)> {
        let marked = self.marked.as_ref().expect("Sim::new_marked").borrow();
        let (taken, hub) = marked
            .get(&self.nodes[index].name)
            .expect("the node's outlet");
        hub.drain();
        let blocks = taken.blocks.lock().unwrap().clone();
        blocks
    }

    /// The counters of the hub node `index` has now.
    pub fn marked_counters(&self, index: usize) -> Arc<Counters> {
        let marked = self.marked.as_ref().expect("Sim::new_marked").borrow();
        let (_, hub) = marked
            .get(&self.nodes[index].name)
            .expect("the node's outlet");
        hub.drain();
        hub.counters.clone()
    }

    /// The irreversible block of a height, as the first node that had it
    /// irreversible has it (every other node is held to the same block).
    pub fn irreversible_id(&self, num: u32) -> Option<Checksum256> {
        self.committed.get(&num).map(|(id, _)| *id)
    }

    /// Virtual time since the simulation started.
    pub fn now(&self) -> Duration {
        clock::mock::elapsed()
    }

    /// The virtual time since the epoch, in microseconds (a block's time).
    pub fn now_micros(&self) -> i64 {
        clock::mock::since_epoch().as_micros() as i64
    }

    pub fn fail(&self, what: impl AsRef<str>) -> ! {
        panic!(
            "{}\n(seed {}, virtual time {:.3} s, {} steps)\n---- the last log lines ----\n{}",
            what.as_ref(),
            self.seed,
            self.now().as_secs_f64(),
            self.steps,
            recent_log()
        );
    }

    // ---- nodes ----

    fn open_node(
        &self,
        name: AccountNumber,
        dir: &std::path::Path,
        mode: OpenMode,
        skip_wait: bool,
    ) -> Node {
        // `max_bytes`: a store reserves address space for the largest size
        // its file may reach, and that is 32 TiB when no limit is given
        // (`sal::max_database_size`). A process has 128 TiB: the fourth
        // store open at once got less than it asked for, and one of the
        // tens that this suite has open at once got none: "Cannot allocate
        // memory" at open, or a store of "0 MiB" that "cannot give a write
        // the 1 segment(s) it may need" (StorageFull), in whichever test
        // came then. A node's chain here is a few MB.
        let config = DatabaseConfig {
            max_bytes: 1 << 30,
            ..DatabaseConfig::with_sizes(1 << 27)
        };
        let shared = SharedDatabase::open(dir, &config, mode)
            .unwrap_or_else(|e| panic!("open {}: {e:?}", dir.display()));
        let system_context = Rc::new(SystemContext::new(shared, self.wasm_cache.clone()));
        if let Some(marked) = &self.marked {
            // A hub that sheds nobody for being late (its thread reads
            // the wall clock), with the hand-off on. A node that starts
            // again has a new hub and the outlet it had.
            let limits = EventLimits::default();
            limits.lag_budget_ms.store(u32::MAX, Ordering::Relaxed);
            let hub = UiEventHub::new(limits);
            hub.start();
            let mut marked = marked.borrow_mut();
            let entry = marked
                .entry(name)
                .or_insert_with(|| (Arc::new(MarkedTaken::default()), hub.clone()));
            entry.1 = hub.clone();
            *entry.0.counters.lock().unwrap() = Some(hub.counters.clone());
            hub.set_marked_outlet(Some(entry.0.clone()));
            *system_context.ui_events.borrow_mut() = Some(hub);
        }
        let mut chain = ForkDb::new(system_context).expect("fork database");
        // A run of blocks is never cut by the wall clock (`may_slice`).
        chain.slice_time = Duration::MAX;
        chain.commit_time = Duration::MAX;
        set_host(&name.to_string());
        Node::new_as(chain, name, |node| {
            node.set_prover(Arc::new(psinode_prover::CompoundProver::new()));
            node.cft.record.skip_wait = skip_wait;
            // (the notice of a producer that waits goes to the log only)
            node.cft.record.notice = |_| {};
        })
        .expect("node")
    }

    /// A new node with an empty database. Its directory is new, so it
    /// starts its consensus record without the wait of a producer that may
    /// have signed before.
    pub fn add(&mut self, name: &str) -> usize {
        let name = account(name);
        let dir = tempfile::tempdir().expect("tempdir");
        let node = self.open_node(name, dir.path(), OpenMode::CreateNew, true);
        self.nodes.push(SimNode {
            name,
            dir,
            node: Some(node),
            next_peer: 0,
            failed: false,
            seen_commit: 0,
            faulty: false,
            commit_at_stop: 0,
            restarts_behind: 0,
        });
        self.epochs.push(0);
        let index = self.nodes.len() - 1;
        self.after(index, Ok(()));
        index
    }

    pub fn add_all(&mut self, names: &[&str]) {
        for name in names {
            self.add(name);
        }
    }

    pub fn index_of(&self, name: AccountNumber) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }

    /// Adds a node for every producer that has none (C++ `add_producers`).
    pub fn add_producers(&mut self, consensus: &ConsensusData) {
        for name in producer_names(consensus) {
            if self.index_of(name).is_none() {
                self.add(&name.to_string());
            }
        }
    }

    pub fn node(&self, index: usize) -> &Node {
        self.nodes[index].node()
    }

    /// Stops a node as a killed process stops: nothing is finished, nothing
    /// is said. Its database and its consensus record stay.
    pub fn crash(&mut self, index: usize) {
        note(format!("crash {}", self.nodes[index].name));
        self.cut_all_of(End::Node(index));
        let sim_node = &mut self.nodes[index];
        if let Some(node) = sim_node.node.take() {
            sim_node.commit_at_stop = node.chain.commit_index();
            drop(node);
        }
        self.epochs[index] += 1;
        self.drain();
    }

    /// Starts a node that is down on the database it had.
    pub fn restart(&mut self, index: usize, record: Record) {
        assert!(self.nodes[index].node.is_none(), "the node is running");
        note(format!("restart {} ({record:?})", self.nodes[index].name));
        if record != Record::Kept {
            let file = self.nodes[index].record_file();
            if let Err(e) = std::fs::remove_file(&file) {
                assert_eq!(
                    e.kind(),
                    std::io::ErrorKind::NotFound,
                    "{}: {e}",
                    file.display()
                );
            }
        }
        if record == Record::LostSkipsWait {
            self.nodes[index].faulty = true;
        }
        let name = self.nodes[index].name;
        let node = self.open_node(
            name,
            self.nodes[index].dir.path(),
            OpenMode::ReadWrite,
            record == Record::LostSkipsWait,
        );
        let commit = node.chain.commit_index();
        let sim_node = &mut self.nodes[index];
        sim_node.node = Some(node);
        sim_node.failed = false;
        // The irreversible block a node starts with is the oldest block
        // whose state its database still has (`ForkDb::new`, as in the
        // C++), which can be behind the one it had in memory when it was
        // killed. That is not a block undone: when the node comes to the
        // height again, `check_invariants` holds it to the block every
        // node has there. It is counted, for the tests that are about it.
        if commit < sim_node.commit_at_stop {
            sim_node.restarts_behind += 1;
            let was = sim_node.commit_at_stop;
            note(format!(
                "{name} had block {was} irreversible when it stopped and starts with {commit}"
            ));
        }
        sim_node.seen_commit = commit.min(sim_node.seen_commit);
        self.after(index, Ok(()));
    }

    /// Stops a node cleanly, as `run.rs` does on a signal: a leader
    /// finishes its block and says that it is leaving. The node stays
    /// connected and does nothing more.
    pub fn shutdown(&mut self, index: usize) {
        note(format!("shutdown {}", self.nodes[index].name));
        set_host(&self.nodes[index].name.to_string());
        let node = self.nodes[index].node_mut();
        let result = (|| -> ForkResult<()> {
            let finished = node.finish_open_block_for_stop()?;
            let leaving = node.send_leave()?;
            if finished || leaving {
                node.flush_production()?;
            }
            Ok(())
        })();
        self.after(index, result);
        set_host(&self.nodes[index].name.to_string());
        self.nodes[index].node_mut().async_shutdown();
        self.after(index, Ok(()));
    }

    // ---- puppets ----

    pub fn add_puppet(&mut self, name: &str) -> usize {
        self.puppets.push(Puppet {
            name: name.to_string(),
            received: Vec::new(),
        });
        self.puppets.len() - 1
    }

    /// Sends a message from a puppet to the node at the other end of
    /// `link`; it arrives after the link's latency.
    pub fn puppet_send_on(&mut self, link: usize, message: &Message) {
        let side = self.links[link]
            .ends
            .iter()
            .position(|(end, _)| matches!(end, End::Puppet(_)))
            .expect("a link of a puppet");
        self.transmit(link, 1 - side, message.encode());
    }

    /// Sends a message from a puppet to every node it is connected to.
    pub fn puppet_broadcast(&mut self, puppet: usize, message: &Message) {
        for link in self.links_of(End::Puppet(puppet)) {
            self.puppet_send_on(link, message);
        }
    }

    // ---- links ----

    fn next_peer(&mut self, end: End) -> PeerId {
        match end {
            End::Node(index) => {
                let peer = self.nodes[index].next_peer;
                self.nodes[index].next_peer += 1;
                peer
            }
            End::Puppet(_) => 0,
        }
    }

    pub fn link_between(&self, a: End, b: End) -> Option<usize> {
        self.links.iter().position(|link| {
            link.up
                && ((link.ends[0].0 == a && link.ends[1].0 == b)
                    || (link.ends[0].0 == b && link.ends[1].0 == a))
        })
    }

    fn links_of(&self, end: End) -> Vec<usize> {
        (0..self.links.len())
            .filter(|&i| self.links[i].up && self.links[i].ends.iter().any(|(e, _)| *e == end))
            .collect()
    }

    pub fn connected(&self, a: usize, b: usize) -> bool {
        self.link_between(End::Node(a), End::Node(b)).is_some()
    }

    pub fn has_peers(&self, index: usize) -> bool {
        !self.links_of(End::Node(index)).is_empty()
    }

    /// Connects two ends. Returns the link.
    pub fn connect_ends(&mut self, a: End, b: End, latency: Duration, jitter: Duration) -> usize {
        let pa = self.next_peer(a);
        let pb = self.next_peer(b);
        self.links.push(Link {
            ends: [(a, pa), (b, pb)],
            up: true,
            latency,
            jitter,
            last_due: [Duration::ZERO; 2],
        });
        let link = self.links.len() - 1;
        for (end, peer) in [(a, pa), (b, pb)] {
            if let End::Node(index) = end {
                self.by_peer.insert((index, peer), link);
            }
        }
        for (end, peer) in [(a, pa), (b, pb)] {
            if let End::Node(index) = end {
                if self.nodes[index].up() {
                    set_host(&self.nodes[index].name.to_string());
                    // (what the link does when the peer's `InitMessage`
                    // has come: the peer takes proofs, and blocks as they
                    // are, since no node here has a block compressor)
                    let result = self.nodes[index].node_mut().connect_peer(peer, true);
                    self.after(index, result);
                }
            }
        }
        link
    }

    pub fn connect(&mut self, a: usize, b: usize) -> usize {
        self.connect_ends(
            End::Node(a),
            End::Node(b),
            self.default_latency,
            self.default_jitter,
        )
    }

    pub fn connect_puppet(&mut self, puppet: usize, node: usize) -> usize {
        self.connect_ends(
            End::Puppet(puppet),
            End::Node(node),
            Duration::ZERO,
            Duration::ZERO,
        )
    }

    /// Cuts a link: both ends are told, what is on its way is lost.
    pub fn cut(&mut self, link: usize) {
        if !self.links[link].up {
            return;
        }
        self.links[link].up = false;
        for (end, peer) in self.links[link].ends {
            if let End::Node(index) = end {
                self.by_peer.remove(&(index, peer));
                if self.nodes[index].up() {
                    set_host(&self.nodes[index].name.to_string());
                    self.nodes[index].node_mut().disconnect(peer);
                    self.after(index, Ok(()));
                }
            }
        }
    }

    fn cut_all_of(&mut self, end: End) {
        for link in self.links_of(end) {
            self.cut(link);
        }
    }

    pub fn disconnect(&mut self, a: usize, b: usize) {
        while let Some(link) = self.link_between(End::Node(a), End::Node(b)) {
            self.cut(link);
        }
    }

    /// C++ `NodeSet::partition`: two nodes are connected exactly when the
    /// function gives both the same group. A node that is down has no
    /// links.
    pub fn partition_by(&mut self, group: impl Fn(usize) -> Option<usize>) {
        let mut text = String::new();
        for i in 0..self.nodes.len() {
            if let Some(g) = group(i) {
                text.push_str(&format!(" {}:{g}", self.nodes[i].name));
            }
            for j in i + 1..self.nodes.len() {
                let together = self.nodes[i].up()
                    && self.nodes[j].up()
                    && matches!((group(i), group(j)), (Some(a), Some(b)) if a == b);
                match (self.connected(i, j), together) {
                    (true, false) => self.disconnect(i, j),
                    (false, true) => {
                        self.connect(i, j);
                    }
                    _ => {}
                }
            }
        }
        note(format!("connected nodes:{text}"));
        self.drain();
    }

    pub fn connect_all(&mut self) {
        self.partition_by(|_| Some(0));
    }

    pub fn isolate_all(&mut self) {
        self.partition_by(|_| None);
    }

    /// The named nodes are connected to each other; the others to nobody.
    pub fn partition_names(&mut self, names: &[&str]) {
        let members: Vec<usize> = names
            .iter()
            .filter_map(|name| self.index_of(account(name)))
            .collect();
        self.partition_by(|i| members.contains(&i).then_some(0));
    }

    /// C++ `NetworkPartition::subset`: one connected subset, each node in
    /// it with probability `p`.
    pub fn partition_subset(&mut self, p: f64) {
        let members: Vec<bool> = (0..self.nodes.len()).map(|_| self.rng.chance(p)).collect();
        self.partition_by(|i| members[i].then_some(0));
    }

    /// C++ `NetworkPartition::split`: two disjoint connected subsets of
    /// about equal size.
    pub fn partition_split(&mut self) {
        let mut n = self.nodes.len() as u64;
        let mut count = n / 2;
        let mut groups = Vec::new();
        for _ in 0..self.nodes.len() {
            if self.rng.below(n) < count {
                groups.push(0);
                count -= 1;
            } else {
                groups.push(1);
            }
            n -= 1;
        }
        self.partition_by(|i| Some(groups[i]));
    }

    // ---- the queue ----

    fn schedule(&mut self, after: Duration, event: Event) {
        self.sequence += 1;
        self.queue
            .insert((self.now() + after, self.sequence), event);
    }

    /// Puts a frame on a link, towards side `to`.
    fn transmit(&mut self, link: usize, to: usize, frame: Vec<u8>) {
        let (latency, jitter) = (self.links[link].latency, self.links[link].jitter);
        let extra = if jitter.is_zero() {
            Duration::ZERO
        } else {
            Duration::from_nanos(self.rng.below(jitter.as_nanos() as u64 + 1))
        };
        // (not before the frame sent before it on this connection)
        let due = (self.now() + latency + extra).max(self.links[link].last_due[to]);
        self.links[link].last_due[to] = due;
        self.schedule(due - self.now(), Event::Deliver { link, to, frame });
    }

    /// What every call into a node is followed by: its result, what
    /// `run.rs` does after every event, and the node's queued actions.
    fn after(&mut self, index: usize, result: ForkResult<()>) {
        self.steps += 1;
        let name = self.nodes[index].name;
        set_host(&name.to_string());
        let mut result = result;
        if result.is_ok() {
            if let Some(node) = self.nodes[index].node.as_mut() {
                // T23: one transaction of the queue at a time
                while result.is_ok() && node.transaction_loop_running() {
                    result = node.process_transactions();
                }
                if result.is_ok() {
                    result = node.flush_production();
                }
                if result.is_ok() && node.take_production_failure() {
                    result = Err(ForkError::ConsensusFailure);
                }
            }
        }
        match result {
            Ok(()) => {}
            Err(ForkError::ConsensusFailure) => {
                // (a real node exits: "Exiting because of consensus failure")
                log::error!(target: "sim", "consensus failure: the node stops");
                self.nodes[index].failed = true;
            }
            // Not from a peer's message (those are handled in the node).
            Err(ForkError::Other(e)) => log::error!(target: "sim", "{e}"),
        }
        self.dirty.push_back(index);
        self.drain();
        self.check_invariants(index);
    }

    /// Carries out what the nodes queued.
    fn drain(&mut self) {
        while let Some(index) = self.dirty.pop_front() {
            let epoch = self.epochs[index];
            loop {
                let Some(node) = self.nodes[index].node.as_mut() else {
                    break;
                };
                let Some(action) = node.actions.pop_front() else {
                    break;
                };
                match action {
                    NodeAction::Send {
                        peer,
                        frame,
                        notify,
                    } => {
                        let link = self.by_peer.get(&(index, peer)).copied();
                        if let Some(link) = link {
                            let side = self.links[link]
                                .ends
                                .iter()
                                .position(|(end, p)| *end == End::Node(index) && *p == peer)
                                .expect("the link of the peer");
                            self.transmit(link, 1 - side, frame);
                        }
                        if notify {
                            self.schedule(
                                Duration::ZERO,
                                Event::Sent {
                                    node: index,
                                    peer,
                                    epoch,
                                    ok: link.is_some(),
                                },
                            );
                        }
                    }
                    NodeAction::Disconnect { peer } => {
                        if let Some(link) = self.by_peer.get(&(index, peer)).copied() {
                            // (the node has forgotten the peer already)
                            self.by_peer.remove(&(index, peer));
                            self.links[link].up = false;
                            for (end, other_peer) in self.links[link].ends {
                                if let End::Node(other) = end {
                                    if other != index {
                                        self.by_peer.remove(&(other, other_peer));
                                        if self.nodes[other].up() {
                                            set_host(&self.nodes[other].name.to_string());
                                            self.nodes[other].node_mut().disconnect(other_peer);
                                            self.dirty.push_back(other);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Deliver { link, to, frame } => {
                if !self.links[link].up {
                    return;
                }
                let (end, peer) = self.links[link].ends[to];
                let message = match psinode_net::decode_frame(&frame) {
                    Ok(psinode_net::Frame::Native(message)) => message,
                    // (the link's own frames, and what no node handles)
                    Ok(_) => return,
                    Err(e) => {
                        // C++: the peer is disconnected.
                        note(format!("a frame that does not decode: {e:?}"));
                        self.cut(link);
                        return;
                    }
                };
                match end {
                    End::Puppet(puppet) => self.puppets[puppet].received.push((link, message)),
                    End::Node(index) => {
                        if !self.nodes[index].up() {
                            return;
                        }
                        set_host(&self.nodes[index].name.to_string());
                        let result = self.nodes[index].node_mut().recv(peer, message);
                        self.after(index, result);
                    }
                }
            }
            Event::Sent {
                node,
                peer,
                epoch,
                ok,
            } => {
                if epoch != self.epochs[node] || !self.nodes[node].up() {
                    return;
                }
                set_host(&self.nodes[node].name.to_string());
                let result = self.nodes[node].node_mut().on_sent(peer, ok);
                self.after(node, result);
            }
        }
    }

    /// When node `index` next wants to be called, in virtual time.
    fn deadline_of(&self, index: usize) -> Option<Duration> {
        let sim_node = &self.nodes[index];
        if !sim_node.up() {
            return None;
        }
        let node = sim_node.node();
        // The routing timer is taken a microsecond late: at the very
        // instant it is set for (`last + MIN_SEQNO_UPDATE_INTERVAL`),
        // `increment_seqno` finds the interval not yet over (`>`), and sets
        // it for the same instant again. A node's clock has moved by the
        // time it looks again; this one would not.
        let at = match (
            node.next_deadline(),
            node.next_timer().map(|at| at + ROUTING_TIMER_SLACK),
        ) {
            (Some(a), Some(b)) => a.min(b),
            (a, b) => a.or(b)?,
        };
        let now = clock::now();
        Some(self.now() + at.saturating_duration_since(now))
    }

    fn run_timers(&mut self, index: usize) {
        set_host(&self.nodes[index].name.to_string());
        let node = self.nodes[index].node_mut();
        let now = clock::now();
        let result = if node.next_deadline().is_some_and(|at| at <= now) {
            node.on_deadline()
        } else {
            Ok(())
        };
        if node
            .next_timer()
            .is_some_and(|at| at + ROUTING_TIMER_SLACK <= now)
        {
            node.poll_timers();
        }
        self.after(index, result);
    }

    /// Runs everything that is due now, until nothing is (C++ `ctx.poll()`).
    pub fn settle(&mut self) {
        let mut turns = 0u32;
        loop {
            let now = self.now();
            let mut progressed = false;
            while let Some(entry) = self.queue.first_entry() {
                if entry.key().0 > now {
                    break;
                }
                let event = entry.remove();
                self.handle(event);
                progressed = true;
            }
            for index in 0..self.nodes.len() {
                if self.deadline_of(index).is_some_and(|at| at <= now) {
                    self.run_timers(index);
                    progressed = true;
                }
            }
            if !progressed {
                break;
            }
            turns += 1;
            if turns > 100_000 {
                let now = clock::now();
                let mut due = Vec::new();
                for index in 0..self.nodes.len() {
                    if !self.nodes[index].up() {
                        continue;
                    }
                    let node = self.nodes[index].node();
                    if node.next_deadline().is_some_and(|at| at <= now) {
                        due.push(format!("{}: deadline", self.nodes[index].name));
                    }
                    if node
                        .next_timer()
                        .is_some_and(|at| at + ROUTING_TIMER_SLACK <= now)
                    {
                        due.push(format!("{}: timer", self.nodes[index].name));
                    }
                }
                let queued = self
                    .queue
                    .keys()
                    .filter(|(at, _)| *at <= self.now())
                    .count();
                self.fail(format!(
                    "the nodes do not come to rest: something is due again and again without time passing (due: {due:?}; {queued} frames in flight)"
                ));
            }
        }
    }

    /// When the next thing is due.
    fn next_due(&self) -> Option<Duration> {
        let mut next = self.queue.keys().next().map(|(at, _)| *at);
        for index in 0..self.nodes.len() {
            if let Some(at) = self.deadline_of(index) {
                next = Some(next.map_or(at, |n| n.min(at)));
            }
        }
        next
    }

    /// C++ `runFor`: lets `time` pass, running everything as it falls due.
    pub fn run_for(&mut self, time: Duration) {
        let end = self.now() + time;
        loop {
            self.settle();
            match self.next_due() {
                Some(at) if at <= end => clock::mock::advance(at.saturating_sub(self.now())),
                _ => break,
            }
        }
        clock::mock::advance(end.saturating_sub(self.now()));
        self.settle();
    }

    /// Runs until `done` says so, for at most `limit`, a step of `step` at
    /// a time. Returns whether it did.
    pub fn run_until(
        &mut self,
        limit: Duration,
        step: Duration,
        mut done: impl FnMut(&Sim) -> bool,
    ) -> bool {
        let end = self.now() + limit;
        loop {
            if done(self) {
                return true;
            }
            if self.now() >= end {
                return false;
            }
            self.run_for(step.min(end - self.now()));
        }
    }

    /// C++ `mock_clock::advance` to the next timer, then `stall`: the
    /// thread is busy for `stall` when the next thing falls due, so what is
    /// due runs that much late.
    pub fn stall_at_next_due(&mut self, limit: Duration, stall: Duration) {
        self.settle();
        let end = self.now() + limit;
        match self.next_due() {
            Some(at) if at <= end => clock::mock::advance(at.saturating_sub(self.now())),
            _ => clock::mock::advance(end.saturating_sub(self.now())),
        }
        clock::mock::advance(stall);
        self.settle();
    }

    // ---- the chain ----

    /// C++ `boot(node, producers)`.
    pub fn boot(&mut self, index: usize, producers: &ConsensusData) {
        set_host(&self.nodes[index].name.to_string());
        let transact = match self.marked {
            Some(_) => mock_transact_marked(),
            None => mock_transact(),
        };
        self.boot_of(index, make_boot_with(producers, transact));
    }

    /// [`Sim::boot`] of a chain that has `verify-k1` ([`make_boot_keyed`]).
    pub fn boot_keyed(&mut self, index: usize, producers: &ConsensusData) {
        set_host(&self.nodes[index].name.to_string());
        self.boot_of(index, make_boot_keyed(producers));
    }

    fn boot_of(&mut self, index: usize, boot: Vec<SignedTransaction>) {
        AFTER_BOOT.set(Some(merkle_root_after(&boot)));
        let trace = self.nodes[index]
            .node_mut()
            .push_boot(boot)
            .unwrap_or_else(|e| panic!("boot: {e}"));
        if let Some(error) = &trace.error {
            panic!("boot: {error}\n{trace}");
        }
        self.after(index, Ok(()));
    }

    /// [`Sim::boot`] that may be refused: the reason, if it was.
    pub fn try_boot(&mut self, index: usize, producers: &ConsensusData) -> Option<String> {
        self.try_boot_of(index, make_boot(producers))
    }

    /// [`Sim::try_boot`] with these boot transactions.
    pub fn try_boot_of(&mut self, index: usize, boot: Vec<SignedTransaction>) -> Option<String> {
        set_host(&self.nodes[index].name.to_string());
        let trace = self.nodes[index]
            .node_mut()
            .push_boot(boot)
            .unwrap_or_else(|e| panic!("boot: {e}"));
        trace.error.map(|e| e.to_string())
    }

    /// C++ `setup`: a node for each producer, all connected, the chain
    /// booted on the first.
    pub fn setup(&mut self, producers: &ConsensusData) {
        self.add_producers(producers);
        self.connect_all();
        self.boot(0, producers);
    }

    /// The node that is building a block (C++ `NodeSet::getBlockContext`).
    pub fn producing(&self) -> Option<usize> {
        (0..self.nodes.len()).find(|&i| {
            self.nodes[i].up() && self.nodes[i].node().chain.get_block_context().is_some()
        })
    }

    /// Pushes a transaction into the block being built by `index`, as the
    /// C++ tests do (`pushTransaction(ctx, trx)`): not through the queue of
    /// a service.
    pub fn push_transaction(&mut self, index: usize, actions: Vec<Action>) {
        if let Err(e) = self.try_push_transaction(index, actions) {
            panic!("transaction: {e}");
        }
    }

    /// The same; a transaction that fails gives its error (and leaves
    /// nothing in the block).
    pub fn try_push_transaction(
        &mut self,
        index: usize,
        actions: Vec<Action>,
    ) -> Result<(), String> {
        let node = self.nodes[index].node();
        let bc = node
            .chain
            .get_block_context()
            .expect("a block is being built")
            .clone();
        let tapos = {
            let current = bc.current.borrow();
            Tapos {
                expiration: TimePointSec::from_ticks(i64::from(current.header.time.ticks()) + 1),
                flags: 0,
                refBlockIndex: psibase::recent_block_slots(current.header.blockNum - 1).0,
                claimBudget: 0,
            }
        };
        let trx = sign_trx(&Transaction {
            tapos,
            actions,
            claims: Vec::new(),
        });
        set_host(&self.nodes[index].name.to_string());
        let (trace, result) = bc.push_transaction(trx, true, true);
        result.map_err(|e| format!("{e}\n{trace}"))
    }

    /// `set_producers`, of a transaction that may fail.
    pub fn try_set_producers(
        &mut self,
        index: usize,
        producers: &ConsensusData,
    ) -> Result<(), String> {
        self.try_push_transaction(index, vec![set_consensus_action(producers)])
    }

    /// Calls into a node as an event of the simulation does: what the
    /// node queued is carried out and the invariants are checked.
    pub fn with_node(&mut self, index: usize, f: impl FnOnce(&mut Node)) {
        set_host(&self.nodes[index].name.to_string());
        f(self.nodes[index].node_mut());
        self.after(index, Ok(()));
    }

    /// C++ `setProducers(ctx, producers)`.
    pub fn set_producers(&mut self, index: usize, producers: &ConsensusData) {
        self.push_transaction(index, vec![set_consensus_action(producers)]);
    }

    /// C++ `setVerify(ctx, service, code)`.
    pub fn set_verify(&mut self, index: usize, service: &str, code: Vec<u8>) {
        self.push_transaction(
            index,
            vec![Action {
                sender: account("transact"),
                service: account("transact"),
                method: MethodNumber::from("setVerify"),
                rawData: psio::to_pssz(&(account(service), code)),
            }],
        );
    }

    // ---- what must always hold ----

    /// Safety, after every call into a node: its irreversible block has not
    /// moved back, and every block that became irreversible for it is the
    /// block every other node has irreversible at that height.
    fn check_invariants(&mut self, index: usize) {
        let sim_node = &self.nodes[index];
        let Some(node) = sim_node.node.as_ref() else {
            return;
        };
        if sim_node.faulty {
            return;
        }
        let name = sim_node.name;
        let commit = node.chain.commit_index();
        let seen = sim_node.seen_commit;
        if commit < seen {
            self.fail(format!("irreversibility moved back: {name} had block {seen} irreversible and now has {commit}"));
        }
        if commit == seen {
            return;
        }
        let mut found: Vec<(u32, Checksum256)> = Vec::new();
        // (the first block of a chain is block 2)
        for num in (seen + 1).max(2)..=commit {
            match node.chain.get_block_id(num) {
                Ok(id) if id != Checksum256::default() => found.push((num, id)),
                // A node that came by a snapshot or dropped its log does
                // not have every block; none does here.
                Ok(_) => {}
                Err(e) => self.fail(format!(
                    "{name}: block {num} is irreversible and not known: {e}"
                )),
            }
        }
        for (num, id) in found {
            match self.committed.get(&num) {
                Some((other, by)) if *other != id => {
                    let by = *by;
                    let other = *other;
                    self.fail(format!(
                        "SAFETY: two irreversible blocks at height {num}: {name} has {} and {by} has {}",
                        psio::hex::to_hex(&id),
                        psio::hex::to_hex(&other)
                    ));
                }
                Some(_) => {}
                None => {
                    self.committed.insert(num, (id, name));
                }
            }
        }
        self.nodes[index].seen_commit = commit;
    }

    /// The highest irreversible block of any node.
    pub fn max_commit(&self) -> u32 {
        self.committed.keys().next_back().copied().unwrap_or(0)
    }

    /// The lowest irreversible block among the nodes that are up.
    pub fn min_commit(&self) -> u32 {
        self.nodes
            .iter()
            .filter(|n| n.up())
            .map(|n| n.commit_index())
            .min()
            .unwrap_or(0)
    }

    /// Liveness as a bounded assertion: within `limit` of virtual time
    /// every node that is up has an irreversible block at least `blocks`
    /// above the highest one any node has now.
    pub fn assert_progress(&mut self, limit: Duration, blocks: u32) {
        let target = self.max_commit() + blocks;
        let reached = self.run_until(limit, millis(500), |sim| sim.min_commit() >= target);
        if !reached {
            let state = self.describe();
            self.fail(format!(
                "LIVENESS: no node set reached irreversible block {target} within {} s\n{state}",
                limit.as_secs()
            ));
        }
    }

    /// One line per node.
    pub fn describe(&self) -> String {
        let mut text = String::new();
        for (i, sim_node) in self.nodes.iter().enumerate() {
            match &sim_node.node {
                None => text.push_str(&format!("  {}: down\n", sim_node.name)),
                Some(node) => {
                    let head = node.chain.get_head();
                    let peers: Vec<String> = (0..self.nodes.len())
                        .filter(|&j| j != i && self.connected(i, j))
                        .map(|j| self.nodes[j].name.to_string())
                        .collect();
                    text.push_str(&format!(
                        "  {}: {:?}{} term {} head {} (term {}, by {}) {} irreversible {} peers [{}]\n",
                        sim_node.name,
                        node.state,
                        if sim_node.failed { " FAILED" } else { "" },
                        node.current_term,
                        head.blockNum,
                        head.term,
                        head.producer,
                        &psio::hex::to_hex(node.chain.get_head_state().block_id())[..16],
                        node.chain.commit_index(),
                        peers.join(" ")
                    ));
                }
            }
        }
        text
    }

    /// Every node that is up has the head of node 0.
    pub fn assert_one_head(&self) {
        let up: Vec<&SimNode> = self.nodes.iter().filter(|n| n.up()).collect();
        let expected = up[0].head_id();
        if up.iter().any(|n| n.head_id() != expected) {
            self.fail(format!("the heads differ\n{}", self.describe()));
        }
    }

    /// C++: "Verify that the final block looks sane": its time is the
    /// clock's, within `slack` + 2 s.
    pub fn assert_head_is_current(&self, index: usize, slack: Duration) {
        let head = self.nodes[index].head();
        let time = psinode_native::block_context::block_micros(head.header.time);
        let now = self.now_micros();
        if !(time <= now && time >= now - 2_000_000 - slack.as_micros() as i64) {
            self.fail(format!(
                "the head of {} is of {:.3} s and the clock says {:.3} s\n{}",
                self.nodes[index].name,
                time as f64 / 1e6,
                now as f64 / 1e6,
                self.describe()
            ));
        }
    }

    pub fn is_leader(&self, index: usize) -> bool {
        self.nodes[index].up() && self.nodes[index].node().state == ProducerState::Leader
    }
}

/// The seed of a test: `SIM_SEED` if it is set (to rerun a failure),
/// otherwise the test's own.
pub fn seed_or(default: u64) -> u64 {
    match std::env::var("SIM_SEED") {
        Ok(text) => text
            .parse()
            .unwrap_or_else(|_| panic!("SIM_SEED={text} is not a number")),
        Err(_) => default,
    }
}

/// C++ `SingleNode`: node `a` of a BFT chain whose other producers are
/// this test, which speaks for them through a scripted peer.
pub struct SingleNode {
    pub sim: Sim,
    pub link: usize,
    client: Option<usize>,
    _roles: ScriptedRoles,
}

struct ScriptedRoles;

impl ScriptedRoles {
    fn enter() -> Self {
        // Both a..d and b..e are scripted BFT sets. Assign the ranks once,
        // before creating any blocks. A proof's supplied order (including
        // deliberate duplicates and inversions) must stay exactly as written.
        assert!(SCRIPTED_ROLES.get().is_none());
        let mut ids = ["a", "b", "c", "d", "e", "f", "g"].map(account);
        ids.sort_unstable();
        SCRIPTED_ROLES.set(Some(ids));
        Self
    }
}

impl Drop for ScriptedRoles {
    fn drop(&mut self) {
        SCRIPTED_ROLES.set(None);
    }
}

impl SingleNode {
    pub fn new(producers: &[&str]) -> SingleNode {
        SingleNode::named("a", producers)
    }

    /// The same with another name for the node: one that is not among
    /// `producers` follows the chain it boots.
    pub fn named(name: &str, producers: &[&str]) -> SingleNode {
        SingleNode::booted(name, producers, false)
    }

    /// C++ `KeyedNode`: node `a` on a chain that has the verify service
    /// `verify-k1` from its first block.
    pub fn keyed(producers: &[&str]) -> SingleNode {
        SingleNode::booted("a", producers, true)
    }

    fn booted(name: &str, producers: &[&str], keyed: bool) -> SingleNode {
        let roles = ScriptedRoles::enter();
        let mut sim = Sim::new(seed_or(1));
        sim.add(name);
        let puppet = sim.add_puppet("main");
        let link = sim.connect_puppet(puppet, 0);
        if keyed {
            sim.boot_keyed(0, &bft(producers));
        } else {
            sim.boot(0, &bft(producers));
        }
        sim.run_for(secs(1));
        SingleNode {
            sim,
            link,
            client: None,
            _roles: roles,
        }
    }

    /// A real node that follows `a`.
    pub fn add_client(&mut self) {
        let client = self.sim.add("client");
        self.sim.connect(0, client);
        self.sim.settle();
        self.client = Some(client);
    }

    /// Sends and lets the node handle it (C++ `send`).
    pub fn send(&mut self, message: Message) {
        self.send0(message);
        self.sim.settle();
    }

    pub fn send_block(&mut self, block: &TestBlock) {
        self.send(block.message());
    }

    /// Sends without letting anything run (C++ `send0`). On a new
    /// connection if the node closed the last one (it does when a peer
    /// sends it what is not valid).
    pub fn send0(&mut self, message: Message) {
        if !self.sim.links[self.link].up {
            self.link = self.sim.connect_puppet(0, 0);
            self.sim.settle();
        }
        self.sim.puppet_send_on(self.link, &message);
    }

    pub fn poll(&mut self) {
        self.sim.settle();
    }

    pub fn node(&self) -> &Node {
        self.sim.node(0)
    }

    pub fn head(&self) -> BlockInfo {
        self.sim.nodes[0].head()
    }

    pub fn head_id(&self) -> Checksum256 {
        self.sim.nodes[0].head_id()
    }

    pub fn head_arg(&self) -> BlockArg {
        self.sim.nodes[0].head_arg()
    }

    pub fn client_head_id(&self) -> Checksum256 {
        self.sim.nodes[self.client.expect("a client")].head_id()
    }

    pub fn failed(&self) -> bool {
        self.sim.nodes[0].failed
    }
}
