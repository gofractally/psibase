//! THE UNLOCK OF THE NODE'S VAULT WAKES THE NODE'S LOOP, in the node's own
//! loop (`psinode::run::run`, the loop of `run.rs`; nothing of it is
//! copied here and no test hook is used).
//!
//! A chain whose one producer is `prod` is made in a store. The node is
//! then run on it as the program runs it, with the name `prod` and with a
//! vault that is locked, as every node's is at its start: it is nobody
//! and makes no block. Once the loop runs and has been left alone for a
//! second, the vault is unlocked from a thread that is not the node's, as
//! an admin's sign-in unlocks it from the HTTP thread. With its key the
//! node is `prod`, the one producer of its chain, and it is to start its
//! term NOW: within [`BOUND`] of the unlock.
//!
//! THE FAULT THIS TEST FAILS FROM (gofractally/psibase#3474). The loop
//! read the vault's gate once per turn and nothing it waited on was the
//! unlock, so the unlock was seen at the loop's next turn for something
//! else: on an idle node the writing of the usage counters, every ten
//! seconds. An admin page's hand-over of the producer account, pressed in
//! those seconds, was refused by the chain, for the node had made no
//! block since its start.
//!
//! WHAT THIS TEST CAN AND CANNOT FAIL FROM. It is red when the term's
//! first line comes later than [`BOUND`] after the unlock or not at all,
//! which is what a loop does that nothing wakes. It is green with any
//! wake inside the bound, whatever its cause: a loop that looked at the
//! gate on a timer of a second would pass it too. That no such timer is
//! there is read in `run.rs`, not shown here. After the unlock the test
//! asks nothing of the node (a task handed to the loop would be the wake
//! itself): it reads the node's log file, which is written record by
//! record, and ends the node by a signal, as an operator does.
//!
//! The process's logger is one and the loop takes the process's signals,
//! so this is one test in a test target of its own
//! (`store_failure_stop.rs`, the same).

use psibase::{
    AccountNumber, Action, BlockTime, CftConsensus, Claim, CodeRow, ConsensusData,
    GenesisActionData, GenesisService, MethodNumber, Producer, SignedTransaction, Tapos,
    TimePointSec, Transaction,
};
use psinode::node::Node;
use psinode::options::{self, Environment, Outcome};
use psinode::run::{open_database, NodeHandle, Running, Subsystem};
use psinode::settings::Settings;
use psinode::startup::prepare;
use psinode_config::log::config::Config;
use psinode_native::fork_db::ForkDb;
use psinode_vault::{NodeVault, Unlock};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// How long the loop is left alone before the unlock: the turn of the
/// task that told the test the loop runs is over, and the loop waits.
const IDLE: Duration = Duration::from_secs(1);

/// How long after the unlock the term may start. Far under the ten
/// seconds of the fault; far over what a woken loop needs (one turn).
const BOUND: Duration = Duration::from_secs(2);

/// The first words of the line a producer says when its term starts
/// (`cft.rs`, `check_votes`).
const TERM_STARTS: &str = "Starting block production for term ";

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "psinode-rs-integ-unlock-wakes-{}-{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("db")).unwrap();
        Scratch(std::fs::canonicalize(dir).unwrap())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn prod() -> AccountNumber {
    "prod".parse().unwrap()
}

fn unsigned(transaction: &Transaction) -> SignedTransaction {
    SignedTransaction {
        transaction: psio::pssz::Nested::new(transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

/// The first block's transactions: the chain's `transact` is the bare one
/// of the consensus tests (`consensus_sim/mock-transact`), which takes
/// `producers::setConsensus` as what it asks of the status row; and the
/// chain's producers are `prod` alone, which signs with no key (a test
/// chain: the node's own boot would refuse it, `Node::keyless_boot`).
fn boot() -> Vec<SignedTransaction> {
    let transact = include_bytes!("consensus_sim/MockTransact.wasm");
    let data = GenesisActionData {
        debug: None,
        memo: String::new(),
        services: vec![GenesisService::of_module(
            psibase::TRANSACTION_SERVICE,
            CodeRow::IS_PRIVILEGED,
            0,
            transact,
        )],
    };
    let producers = ConsensusData::CftConsensus(CftConsensus {
        producers: vec![Producer {
            name: prod(),
            auth: Claim::default(),
            finality: None,
        }],
    });
    let account: AccountNumber = "producers".parse().unwrap();
    vec![
        unsigned(&Transaction {
            tapos: Tapos::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&data),
                ..Default::default()
            }],
            claims: Vec::new(),
        }),
        unsigned(&Transaction {
            tapos: Tapos {
                expiration: TimePointSec::from_ticks(2),
                ..Default::default()
            },
            actions: vec![Action {
                sender: account,
                service: account,
                method: MethodNumber::from("setConsensus"),
                rawData: psio::to_pssz(&(producers,)),
            }],
            claims: Vec::new(),
        }),
    ]
}

/// Makes the chain in the node's database, with the node's own system
/// context, and closes the database: blocks of term 1 by `prod`, until
/// `prod` alone is the producer set of the head and none is pending.
fn make_chain(settings: &Settings) {
    let (system_context, shared) = open_database(settings).unwrap();
    let mut db = ForkDb::new(system_context.clone()).unwrap();
    db.set_term(1);
    for _ in 0..4 {
        let head = db.get_head_state().block_num();
        db.start_block(
            BlockTime::from_ticks(1_800_000_000 + head),
            prod(),
            1,
            if head < 2 { 0 } else { head },
        )
        .unwrap();
        if head < 2 {
            let bc = db.get_block_context().unwrap().clone();
            for transaction in boot() {
                let (trace, result) = bc.push_transaction(transaction, true, true);
                result.unwrap_or_else(|e| panic!("the first block: {e}\n{trace}"));
            }
        }
        db.finish_block().expect("a block");
        assert_eq!(db.store_failed(), None);
    }
    let head = db.get_head_state();
    assert!(
        head.producers.is_producer(prod())
            && head.producers.size() == 1
            && head.next_producers.is_none(),
        "the chain that was made does not have prod alone as its producers at block {}",
        head.block_num()
    );
    drop(db);
    drop(system_context);
    drop(shared);
}

/// What the watching thread saw.
#[derive(Debug)]
struct Seen {
    /// The gate, read in the loop before anything was unlocked.
    closed_in_the_loop: bool,
    /// The node's log had a term's first line before the unlock.
    a_term_before: bool,
    /// What the vault answered the unlock.
    unlock: Result<Unlock, String>,
    /// How long after the unlock the term's first line was in the log,
    /// if it was inside [`BOUND`].
    term_after: Option<Duration>,
}

/// The node's vault and what its gate said, as the loop hands them out.
type Handed = (Option<Arc<Mutex<NodeVault>>>, bool);

/// On a thread that is not the node's: waits for the loop to say it
/// runs, leaves it alone, unlocks the vault and reads the node's log
/// until the term has started or the bound is over.
fn unlock_and_watch(handed: &mpsc::Receiver<Handed>, log: &Path) -> Result<Seen, String> {
    let (vault, closed_in_the_loop) = handed
        .recv_timeout(Duration::from_secs(60))
        .map_err(|e| format!("the loop ran no task: {e}"))?;
    let vault = vault.ok_or("the node has no vault")?;
    std::thread::sleep(IDLE);
    let said = || std::fs::read_to_string(log).unwrap_or_default();
    let a_term_before = said().contains(TERM_STARTS);
    let at = Instant::now();
    // The first sign-in of a first admin: it makes the vault and leaves it
    // unlocked (`NodeVault::unlock_with_secret`, "for tests").
    let unlock = vault
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .unlock_with_secret(b"the test's admin", "test", &[7; 32]);
    let mut term_after = None;
    while unlock.is_ok() && at.elapsed() < BOUND {
        if said().contains(TERM_STARTS) {
            term_after = Some(at.elapsed());
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(Seen {
        closed_in_the_loop,
        a_term_before,
        unlock,
        term_after,
    })
}

/// The subsystem of the test: one task for the node, which says that the
/// loop runs and hands out the node's vault; everything after it is done
/// on a thread of the test's own.
struct Admin {
    seen: mpsc::Sender<Result<Seen, String>>,
    log: PathBuf,
    ended: Arc<AtomicBool>,
}

impl Subsystem for Admin {
    fn name(&self) -> &'static str {
        "admin"
    }
    fn start(self: Box<Self>, node: NodeHandle) -> Result<Box<dyn Running>, String> {
        let (hand, handed) = mpsc::channel::<Handed>();
        tokio::spawn(async move {
            node.call(move |node: &mut Node| {
                let context = node.chain.system_context();
                let _ = hand.send((context.vault.borrow().clone(), context.vault_gate.closed()));
            })
            .await;
            drop(node);
        });
        let Admin { seen, log, ended } = *self;
        std::thread::spawn(move || {
            let _ = seen.send(unlock_and_watch(&handed, &log));
            // The node is ended as an operator ends one, whatever was
            // seen (a run that has ended by itself is left alone: the
            // signal would end the test's process).
            if !ended.load(Ordering::Acquire) {
                let _ = std::process::Command::new("kill")
                    .args(["-TERM", &std::process::id().to_string()])
                    .status();
            }
        });
        Ok(Box::new(Started))
    }
}

struct Started;

impl Running for Started {
    fn stop(self: Box<Self>) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async {})
    }
}

#[test]
fn a_node_whose_vault_is_unlocked_starts_its_term_at_once() {
    let scratch = Scratch::new("term");
    let env = Environment {
        current_dir: scratch.0.clone(),
        prefix: scratch.0.join("no-installation"),
        passphrase: None,
    };
    // (The wait of a producer without a consensus record is set to
    // nothing: the chain was made here and not by this producer's node, so
    // the node has no record of what `prod` signed, and a name it is given
    // after its start waits five to ten minutes before it signs. A node
    // that booted its chain, or produced on it before, has the record and
    // does not wait. `main` passes the two options on as below.)
    let argv = [
        "db",
        "--producer",
        "prod",
        "--consensus-record-wait-min",
        "0",
        "--consensus-record-wait-max",
        "0",
    ];
    let Outcome::Run(options) = options::parse(&argv.map(String::from), &env) else {
        panic!("the command line is not read");
    };
    psinode::consensus_record::set_wait_bounds(
        options.consensus_record_wait_min,
        options.consensus_record_wait_max,
    );
    let startup = prepare(&options, &env.current_dir, None, None).unwrap();
    // Every record at `info` and above, to a file.
    let loggers = Config::from_options(
        [
            ("logger.f.filename", "node.log"),
            ("logger.f.filter", "Severity >= info"),
            ("logger.f.format", "{TimeStamp} {Severity}: {Message}"),
            ("logger.f.type", "file"),
        ],
        &scratch.0,
    )
    .unwrap();
    psinode::logging::configure(&loggers, &scratch.0).unwrap();
    let settings = Settings::new(&options, &startup, None).unwrap();
    make_chain(&settings);

    let (seen, answers) = mpsc::channel();
    let ended = Arc::new(AtomicBool::new(false));
    let code = psinode::run::run(
        &options,
        &startup,
        &settings,
        &scratch.0.join("no-template"),
        vec![Box::new(Admin {
            seen,
            log: scratch.0.join("node.log"),
            ended: ended.clone(),
        })],
    );
    ended.store(true, Ordering::Release);
    psinode::logging::shutdown();
    let log = std::fs::read_to_string(scratch.0.join("node.log")).unwrap_or_default();

    let seen = answers
        .recv_timeout(Duration::from_secs(90))
        .unwrap_or_else(|none| {
            panic!("the test's thread said nothing ({none}); the run ended with {code:?}\n{log}")
        })
        .unwrap_or_else(|why| panic!("{why}; the run ended with {code:?}\n{log}"));
    // The node was locked, and nobody: it had started no term.
    assert!(seen.closed_in_the_loop, "{seen:?}\n{log}");
    assert!(!seen.a_term_before, "{seen:?}\n{log}");
    // The unlock made the vault and left it unlocked.
    assert_eq!(seen.unlock, Ok(Unlock::Made), "\n{log}");
    // The term started for it, and not for the loop's next turn.
    assert!(
        seen.term_after.is_some(),
        "the node did not start its term within {BOUND:?} of the unlock of its vault\n{log}"
    );
    // The node ran until the test ended it.
    assert_eq!(code, Ok(0), "\n{log}");
    // (For whoever reads a run's output: how far under the bound it was.)
    println!(
        "the term's first line was in the log {:?} after the unlock",
        seen.term_after.expect("asserted above")
    );
}
