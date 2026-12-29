//! AN UNLOCK OF THE VAULT THAT LANDS WHILE THE NODE STARTS IS ACTED ON, in
//! the node's own start and loop (`psinode::run::run`; nothing of it is
//! copied here and no test hook is used).
//!
//! A node decides twice whether it has its key. Once when it is made
//! (`run.rs`, `run_with`): with a locked vault it is made nobody, without
//! its producer's name. And once more when its loop starts
//! (`event_loop`): what the loop remembers as "the node has no key" is
//! what it compares the vault's gate with at the end of every turn, and a
//! difference is what gives the node its name.
//!
//! THE FAULT THIS TEST FAILS FROM (gofractally/psibase#3474). The loop
//! read the gate again at its start. An unlock that landed between the
//! two readings left a node that was made nobody and a loop that
//! remembered "it has its key": no turn ever saw a difference, the node
//! never took its name, and it made no block until somebody locked and
//! unlocked its vault again or restarted it.
//!
//! HOW THE UNLOCK IS MADE TO LAND THERE, with certainty and without
//! waiting for anything: a subsystem is started on the node's thread
//! after the node is made and before its loop reads the gate
//! (`Subsystem::start`, "after the database is open and before the first
//! event"), and the vault of an open database is one for the whole
//! process (`psinode_vault::shared`), so the test's subsystem has the
//! node's own vault in its hands at that moment and unlocks it there,
//! from a thread that is not the node's. (In a node that runs, the place
//! a sign-in can land is later in the same stretch: after the HTTP
//! server's start, a few lines before the loop's reading.)
//!
//! WHAT THIS TEST CAN AND CANNOT FAIL FROM. It is red when the term's
//! first line is not in the node's log within [`BOUND`] of that unlock:
//! which is so for a loop that forgets what the node was made as, and
//! also for one that remembers it but waits for something else to happen
//! before it looks. The node is run with nothing that would give its loop
//! a turn for another reason (`usage-metering = off`; the status line is
//! off unless asked for), and the test hands the loop no task until the
//! watch is over. It does not show that an unlock later in the stretch
//! (after the gate's listener is hung, before the loop's first wait) is
//! acted on: that is read in `run.rs`.
//!
//! The process's logger is one and the loop takes the process's signals,
//! so this is one test in a test target of its own
//! (`unlock_wakes_loop.rs` and `store_failure_stop.rs`, the same). The
//! chain is made as `unlock_wakes_loop.rs` makes it.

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
use psinode_vault::Unlock;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// How long after the unlock the term may start. A node that acts on the
/// unlock in its loop's first turn needs a small part of it; the fault
/// never starts the term.
const BOUND: Duration = Duration::from_secs(2);

/// The first words of the line a producer says when its term starts
/// (`cft.rs`, `check_votes`).
const TERM_STARTS: &str = "Starting block production for term ";

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "psinode-rs-integ-unlock-before-loop-{}-{}",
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

/// The first block's transactions: the bare `transact` of the consensus
/// tests, and `prod` alone as the chain's producers, signing with no key
/// (`unlock_wakes_loop.rs`, the same).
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

/// Makes the chain in the node's database and closes the database: blocks
/// of term 1 by `prod`, until `prod` alone is the producer set of the
/// head. Returns the database's directory as the store names it, which is
/// what the process's one vault of that database is kept under.
fn make_chain(settings: &Settings) -> PathBuf {
    let (system_context, shared) = open_database(settings).unwrap();
    let directory = shared.directory();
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
    directory
}

/// What the test's subsystem and its watching thread saw.
#[derive(Debug)]
struct Seen {
    /// The gate when the subsystem was started: the node had been made.
    closed_when_the_node_was_made: bool,
    /// The node's log had a term's first line before the unlock.
    a_term_before: bool,
    /// What the vault answered the unlock.
    unlock: Result<Unlock, String>,
    /// The gate right after the unlock, before the loop's first turn.
    closed_after_the_unlock: bool,
    /// How long after the unlock the term's first line was in the log,
    /// if it was inside [`BOUND`].
    term_after: Option<Duration>,
    /// Asked of the loop when the watch was over: the vault that was
    /// unlocked is the node's own, and what the node's gate says.
    /// `None`: the node had stopped.
    the_nodes_own_vault_and_its_gate_closed: Option<(bool, bool)>,
}

/// The subsystem of the test: at its start, which is after the node is
/// made and before the loop reads the vault's gate, it unlocks the node's
/// vault; a thread of its own then reads the node's log.
struct Admin {
    database: PathBuf,
    seen: mpsc::Sender<Result<Seen, String>>,
    log: PathBuf,
    ended: Arc<AtomicBool>,
}

impl Subsystem for Admin {
    fn name(&self) -> &'static str {
        "admin"
    }
    fn start(self: Box<Self>, node: NodeHandle) -> Result<Box<dyn Running>, String> {
        let Admin {
            database,
            seen,
            log,
            ended,
        } = *self;
        let (vault, unusable) = psinode_vault::shared(&database);
        if let Some(why) = unusable {
            return Err(format!("the vault cannot be used: {why}"));
        }
        let gate = vault.lock().unwrap_or_else(|e| e.into_inner()).gate();
        let closed_when_the_node_was_made = gate.closed();
        let said = move || std::fs::read_to_string(&log).unwrap_or_default();
        let a_term_before = said().contains(TERM_STARTS);
        let at = Instant::now();
        // The first sign-in of a first admin: it makes the vault and leaves
        // it unlocked (`NodeVault::unlock_with_secret`, "for tests"). From
        // a thread that is not the node's, as a sign-in is.
        let unlocking = vault.clone();
        let unlock = std::thread::spawn(move || {
            unlocking
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .unlock_with_secret(b"the test's admin", "test", &[7; 32])
        })
        .join()
        .map_err(|_| "the thread that unlocks ended in a panic".to_string())?;
        let closed_after_the_unlock = gate.closed();
        std::thread::spawn(move || {
            let mut term_after = None;
            while unlock.is_ok() && at.elapsed() < BOUND {
                if said().contains(TERM_STARTS) {
                    term_after = Some(at.elapsed());
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            // Only now is anything asked of the loop: a task is a turn of
            // it, and the watch was for what the loop does unasked.
            let the_nodes_own_vault_and_its_gate_closed =
                node.blocking_call(move |node: &mut Node| {
                    let context = node.chain.system_context();
                    let own = context
                        .vault
                        .borrow()
                        .as_ref()
                        .is_some_and(|its| Arc::ptr_eq(its, &vault));
                    (own, context.vault_gate.closed())
                });
            let _ = seen.send(Ok(Seen {
                closed_when_the_node_was_made,
                a_term_before,
                unlock,
                closed_after_the_unlock,
                term_after,
                the_nodes_own_vault_and_its_gate_closed,
            }));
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
fn an_unlock_between_the_nodes_making_and_its_loop_gives_the_node_its_name() {
    let scratch = Scratch::new("term");
    let env = Environment {
        current_dir: scratch.0.clone(),
        prefix: scratch.0.join("no-installation"),
        passphrase: None,
    };
    // (The wait of a producer without a consensus record is set to
    // nothing, as in `unlock_wakes_loop.rs`: the chain was made here and
    // not by this producer's node. The usage counters are off: their
    // first writing is a turn of the loop at its very start, and this
    // test is about what the loop does when nothing else gives it one.)
    let argv = [
        "db",
        "--producer",
        "prod",
        "--consensus-record-wait-min",
        "0",
        "--consensus-record-wait-max",
        "0",
        "--usage-metering",
        "off",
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
    assert_eq!(
        settings.status_interval, 0,
        "the status line gives the loop a turn"
    );
    let database = make_chain(&settings);

    let (seen, answers) = mpsc::channel();
    let ended = Arc::new(AtomicBool::new(false));
    let code = psinode::run::run(
        &options,
        &startup,
        &settings,
        &scratch.0.join("no-template"),
        vec![Box::new(Admin {
            database,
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
        .unwrap_or_else(|why: String| panic!("{why}; the run ended with {code:?}\n{log}"));
    // The node was made with its vault locked: nobody, and no term.
    assert!(seen.closed_when_the_node_was_made, "{seen:?}\n{log}");
    assert!(!seen.a_term_before, "{seen:?}\n{log}");
    // The unlock made the vault and left it unlocked, and it was the
    // node's own vault: the node's gate is open.
    assert_eq!(seen.unlock, Ok(Unlock::Made), "\n{log}");
    assert!(!seen.closed_after_the_unlock, "{seen:?}\n{log}");
    assert_eq!(
        seen.the_nodes_own_vault_and_its_gate_closed,
        Some((true, false)),
        "the vault that was unlocked, as the node has it\n{log}"
    );
    // The node took its name for it, in its loop's first turn.
    assert!(
        seen.term_after.is_some(),
        "the node did not start its term within {BOUND:?} of an unlock of its vault that landed between its making and its loop's start\n{log}"
    );
    // The node ran until the test ended it.
    assert_eq!(code, Ok(0), "\n{log}");
    // (For whoever reads a run's output: how far under the bound it was.)
    println!(
        "the term's first line was in the log {:?} after the unlock",
        seen.term_after.expect("asserted above")
    );
}
