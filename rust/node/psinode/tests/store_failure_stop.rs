//! A STORE'S FAILURE STOPS THE NODE, in the node's own loop
//! (`psinode::run::run`, the loop of `run.rs`; nothing of it is copied
//! here and no test hook is used).
//!
//! A chain of three blocks is made in a store. The node is then run on it
//! as the program runs it. In the loop, a task that a subsystem hands the
//! node damages the stored state of the head (its status row is removed,
//! through the storage interface) and gives the fork database the checksum
//! of that state to sign, as a commit does. The fork database names what
//! the store failed under (`ForkDb::store_failed`), and the loop must be
//! left for it: the run ends with exit status 1, the critical line that
//! names the block and the store's error is said once, and so is the
//! node's last line.
//!
//! WHAT THIS TEST CAN AND CANNOT FAIL FROM. The loop asks whether the
//! store has failed twice in a turn: right after the event of the turn,
//! and at the end of the turn. A failure that arises in the event itself,
//! as here, is seen by the first; with the first taken out, the second
//! sees it in the same turn. So this test is green with either `break
//! Exit::StoreFailed` taken out alone, and red with both taken out: the
//! node then runs on, the test ends it by a signal after a bound, and the
//! exit status is 0. The second is the first to see a failure only when
//! the failure arises after the first in a turn: in the turn of the
//! services' peers, or in `flush_production`. No test reaches that.
//!
//! The process's logger is one and the loop takes the process's signals,
//! so this is one test in a test target of its own.
//!
//! The same stop on five other roads (a block that is executed, a
//! signature that arrives, the signatures of blocks taken on their hash
//! links, a block that is finished, a block that is started) is held by a
//! test of the node as a process: `live/delta_join_live.py`, phase `s`,
//! which needs a node built with `crash-points` and the packages. It is
//! not among the cargo tests, and it has no place on the road of this
//! test: a stored state that is damaged, met by the checksum of it. (A
//! peer's signature of such a state names the failure through the same
//! function, `ForkDb::status_of_stored`; that road is not run through the
//! loop here.)

use psibase::{
    AccountNumber, Action, BlockTime, Checksum256, CodeRow, GenesisActionData, GenesisService,
    SignedTransaction, StateChecksum, StatusRow, Transaction,
};
use psinode::node::Node;
use psinode::options::{self, Environment, Outcome};
use psinode::run::{
    open_database, store_failed_message, NodeHandle, Running, Subsystem, STORE_FAILED,
};
use psinode::settings::Settings;
use psinode::startup::prepare;
use psinode_config::log::config::Config;
use psinode_native::fork_db::ForkDb;
use psinode_storage::layout::{self, BlockPart};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::mpsc;
use std::time::Duration;

/// How long the node may run on after the damage was met before the test
/// ends it by a signal: the loop is left in the turn of the task, so any
/// bound a run of the loop fits in will do.
const BOUND: Duration = Duration::from_secs(10);

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "psinoder-integ-store-failure-{}-{}",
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

/// A `transact` that does nothing.
const TRANSACT: &str = r#"
(module
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "processTransaction") (param i32 i32)))
"#;

fn genesis() -> SignedTransaction {
    let data = GenesisActionData {
        debug: None,
        memo: String::new(),
        services: vec![GenesisService::of_module(
            psibase::TRANSACTION_SERVICE,
            CodeRow::IS_PRIVILEGED,
            1,
            &wat::parse_str(TRANSACT).unwrap(),
        )],
    };
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&data),
                ..Default::default()
            }],
            claims: Vec::new(),
        })
        .unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

/// Makes a chain of three blocks in the node's database, with the node's
/// own system context, and closes the database. The id of the head.
fn make_chain(settings: &Settings) -> Checksum256 {
    let (system_context, shared) = open_database(settings).unwrap();
    let mut db = ForkDb::new(system_context.clone()).unwrap();
    db.set_term(1);
    let producer: AccountNumber = "prod".parse().unwrap();
    for _ in 0..2 {
        let head = db.get_head_state().block_num();
        db.start_block(
            BlockTime::from_ticks(1_800_000_000 + head),
            producer,
            1,
            if head < 2 { 0 } else { head },
        )
        .unwrap();
        if head < 2 {
            let bc = db.get_block_context().unwrap().clone();
            let (trace, result) = bc.push_transaction(genesis(), true, true);
            result.unwrap_or_else(|e| panic!("the first block: {e}\n{trace}"));
        }
        db.finish_block().expect("a block");
        assert_eq!(db.store_failed(), None);
    }
    let head = *db.get_head_state().block_id();
    assert_eq!(db.get_head_state().block_num(), 3);
    drop(db);
    drop(system_context);
    drop(shared);
    head
}

/// On the node's thread, between two events of the loop: removes the
/// status row of the stored state of the head, through the storage
/// interface alone (in the head's entry of the fork database), and gives
/// the fork database the checksum of that state to sign. What the fork
/// database answered, and the block.
fn damage_and_meet(node: &mut Node) -> (Checksum256, String) {
    let head = *node.chain.get_head_state().block_id();
    let writer = node.chain.writer().clone();
    let entry = layout::block_part_key(&head, BlockPart::Objective);
    let mut row = vec![StatusRow::DB as u32 as u8];
    row.extend_from_slice(&psio::to_key(&psibase::status_key()));
    writer
        .edit_top_root(false, |top| {
            let mut objective = writer.get_tree(top, &entry)?.expect("the head's state");
            writer.remove(&mut objective, &row)?;
            writer.upsert_tree(top, &entry, &objective)?;
            Ok::<_, psinode_storage::Error>(())
        })
        .unwrap();
    let checksum = StateChecksum {
        serviceRoot: [0x51; 32].into(),
        nativeRoot: [0x52; 32].into(),
        stateRoot: [0; 20],
        eventsRoots: None,
        headDelta: None,
    };
    let answer = node.chain.on_state_checksum(&head, &checksum);
    (head, format!("{answer:?}"))
}

/// The subsystem of the test: one task for the node, and the bound.
struct Damage {
    met: mpsc::Sender<(Checksum256, String)>,
}

impl Subsystem for Damage {
    fn name(&self) -> &'static str {
        "damage"
    }
    fn start(self: Box<Self>, node: NodeHandle) -> Result<Box<dyn Running>, String> {
        let met = self.met;
        tokio::spawn(async move {
            // The answer is handed to the test on the node's thread, in
            // the turn that meets the damage. The loop is left in that
            // same turn, and nothing says a task of the loop's runtime
            // runs again after it: an answer sent from this task once the
            // call has returned can be lost with the task.
            node.call(move |node: &mut Node| {
                let _ = met.send(damage_and_meet(node));
            })
            .await;
            drop(node);
            // The node is to have left its loop long before this; the task
            // goes with the loop's runtime. A node that runs on is ended
            // here, as an operator ends one, and its exit status says so.
            tokio::time::sleep(BOUND).await;
            let _ = std::process::Command::new("kill")
                .args(["-TERM", &std::process::id().to_string()])
                .status();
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
fn a_node_whose_store_fails_leaves_its_loop_and_says_so_once() {
    let scratch = Scratch::new("stop");
    let env = Environment {
        current_dir: scratch.0.clone(),
        prefix: scratch.0.join("no-installation"),
        passphrase: None,
    };
    let Outcome::Run(options) = options::parse(&["db".to_string()], &env) else {
        panic!("the command line is not read");
    };
    let startup = prepare(&options, &env.current_dir, None, None).unwrap();
    // Every record at `info` and above, to a file.
    let loggers = Config::from_options(
        [
            ("logger.f.filename", "node.log"),
            ("logger.f.filter", "Severity >= info"),
            ("logger.f.format", "{Severity}: {Message}"),
            ("logger.f.type", "file"),
        ],
        &scratch.0,
    )
    .unwrap();
    psinode::logging::configure(&loggers, &scratch.0).unwrap();
    let settings = Settings::new(&options, &startup, None).unwrap();
    let head = make_chain(&settings);

    let (met, answers) = mpsc::channel();
    let code = psinode::run::run(
        &options,
        &startup,
        &settings,
        &scratch.0.join("no-template"),
        vec![Box::new(Damage { met })],
    );
    psinode::logging::shutdown();
    let log = std::fs::read_to_string(scratch.0.join("node.log")).unwrap_or_default();

    // The damage was met, in the loop, and it was the store's failure.
    let (block, answer) = answers.try_recv().unwrap_or_else(|none| {
        panic!("the task did not run in the loop ({none}); the run ended with {code:?}\n{log}")
    });
    assert_eq!(block, head, "the node ran on the chain that was made");
    let why = "stored state: Missing status row";
    assert_eq!(answer, format!("Err(Other(Storage({why:?})))"), "\n{log}");
    // The node left its loop for it.
    assert_eq!(code, Ok(1), "\n{log}");
    let critical: Vec<&str> = log
        .lines()
        .filter(|line| line.starts_with("critical: "))
        .collect();
    let id: String = head.iter().map(|byte| format!("{byte:02X}")).collect();
    let what = format!("block 3 {id}: its state was not signed");
    assert_eq!(
        critical,
        [
            format!("critical: {}", store_failed_message(&what, why)),
            format!("critical: {STORE_FAILED}"),
        ],
        "\n{log}"
    );
}
