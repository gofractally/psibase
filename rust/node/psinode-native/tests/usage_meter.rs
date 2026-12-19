//! The two rows of `nativeSession` that are messages to native code: who
//! may write them and what a write must be (`usage_meter`, C++
//! `applyRunOrigin` and `checkSocketIdentityWriter`).
//!
//! The cases are those of the C++ `UsageMeterTests.cpp` that concern the
//! row and its checks:
//!
//! * "a run posted for an account is charged to it, not to the node": the
//!   write is taken inside the section that posts the run, nothing is
//!   stored, and the run, and what it posts, is the account's.
//! * "only x-run's code may say which account a run is posted for"
//! * "only x-http's code may say whose a socket's requests are"
//! * "a run origin for a run that does not exist is refused"
//! * "a run origin names an account, under its own key, or is refused"
//!   (with its last part: the same with metering off or no meter).
//!
//! The meter's other cases are in `tests/usage.rs`.
//!
//! The last test goes through `kvPut` with real local services, which the
//! C++ tests do not: it is what tells that the writer the checks are given
//! is the service whose code is running.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, Claim, CodeByHashRow, CodeRow, DbId, GenesisActionData, GenesisService,
    MethodNumber, RunMode, RunOriginRow, RunRow, ServiceMethod, SignedTransaction,
    SocketIdentityRow, Transaction,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase, WriterPtr};
use psinode_native::db_mode::DbMode;
use psinode_native::prover::FixedProver;
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::TransactionContext;
use psinode_native::usage::{UsageField, UsageIdentity};
use psinode_native::usage_meter::{
    apply_run_origin, check_socket_identity_writer, UsageMeter, UsageSettings,
};
use psinode_native::vm_engine::WasmCache;
use psinode_native::Result;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}
fn x_run() -> AccountNumber {
    account("x-run")
}
fn message<T>(result: Result<T>) -> String {
    match result {
        Ok(_) => "<ok>".into(),
        Err(e) => e.what(),
    }
}

fn run_row(run: u64) -> RunRow {
    RunRow {
        id: run,
        mode: RunMode::RPC,
        maxTime: psibase::MicroSeconds::from_ticks(1000),
        action: Action {
            sender: account("r-transact"),
            service: account("r-transact"),
            ..Default::default()
        },
        continuation: ServiceMethod::new(account("r-transact"), MethodNumber::from("onRelease")),
    }
}

/// What `x-run::post` does: the run's row, and, as native notes on that
/// write, the origin of whoever is executing (a timer callback is nobody:
/// the node).
fn post(meter: &UsageMeter, db: &Database, run: u64) {
    db.kv_put(
        DbId::NativeSubjective,
        &psibase::run_key(run),
        &run_row(run),
    )
    .unwrap();
    meter.set_run_origin(run, meter.node().as_ref());
}

fn write(
    meter: &UsageMeter,
    db: &Database,
    row: &RunOriginRow,
    writer: AccountNumber,
    local: bool,
) -> Result<()> {
    apply_run_origin(
        Some(meter),
        db,
        writer,
        local,
        &psio::to_key(&row.key()),
        &psio::to_pssz(row),
    )
}

/// Whom run `run` is charged to.
fn who(meter: &UsageMeter, run: u64) -> String {
    meter.run_origin(run).unwrap().identity.to_string()
}

/// What `BlockContext::call_run` charges a speculative run and its verify
/// runs with: to the run's origin.
fn charge(meter: &UsageMeter, run: u64) {
    let who = meter.run_origin(run).unwrap();
    who.add(UsageField::TrxPushed, 1);
    who.add(UsageField::TrialOk, 1);
    who.add(UsageField::TrialNs, 1000);
    who.add(UsageField::VerifyRuns, 2);
}

fn origin(run: u64, name: &str) -> RunOriginRow {
    RunOriginRow {
        run,
        account: account(name),
    }
}

struct Fixture {
    _scratch: Scratch,
    shared: SharedDatabase,
    writer: WriterPtr,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let scratch = Scratch::new(name);
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::CreateNew,
        )
        .unwrap();
        let writer = shared.create_writer();
        Fixture {
            _scratch: scratch,
            shared,
            writer,
        }
    }
    fn db(&self) -> Database {
        Database::new(self.shared.clone(), self.shared.empty_revision())
    }
}

#[test]
fn a_run_origin_is_taken_in_the_section_that_posts_the_run_and_is_not_stored() {
    let f = Fixture::new("origin-taken");
    let db = f.db();
    let meter = UsageMeter::new(UsageSettings::default());
    let _session = db.start_write(f.writer.clone()).unwrap();
    // In the section that posts the run, before it commits: x-run::postFor
    db.checkout_subjective().unwrap();
    post(&meter, &db, 7);
    post(&meter, &db, 8);
    assert_eq!(who(&meter, 7), "local:node");
    write(&meter, &db, &origin(7, "alice"), x_run(), true).unwrap();
    assert!(db.commit_subjective().unwrap());
    assert_eq!(who(&meter, 7), "account:alice");
    // Exactly that run
    assert_eq!(who(&meter, 8), "local:node");
    // Nothing was stored: the write is a message
    assert_eq!(
        db.kv_get_raw(
            DbId::NativeSession,
            &psio::to_key(&psibase::run_origin_key(7))
        )
        .unwrap(),
        None
    );
    charge(&meter, 7);
    // A run that the run posts inherits its origin (call_run makes the
    // origin the identity that is executing; the write of the run's row
    // copies it)
    meter.set_run_origin(9, meter.run_origin(7).as_ref());
    charge(&meter, 9);
    let changes = meter.collect();
    let row = |text: &str| {
        let identity = UsageIdentity::parse(text).unwrap();
        changes
            .rows
            .iter()
            .find(|row| row.kind == identity.kind as u8 && row.id == identity.id)
    };
    let alice = row("account:alice").unwrap();
    assert_eq!(alice.total.trxPushed, 2);
    assert_eq!(alice.total.trialOk, 2);
    assert_eq!(alice.total.trialNs, 2000);
    assert_eq!(alice.total.verifyRuns, 4);
    assert!(row("local:node").is_none());
    // An account the meter has not seen is created as by any first use
    assert!(row("account:bob").is_none());
    write(&meter, &db, &origin(8, "bob"), x_run(), true).unwrap();
    assert_eq!(who(&meter, 8), "account:bob");
    // The origin goes with the run's row
    meter.clear_run_origin(7);
    assert_eq!(who(&meter, 7), "local:unknown");
}

#[test]
fn only_x_runs_code_may_say_which_account_a_run_is_posted_for() {
    let f = Fixture::new("origin-writer");
    let db = f.db();
    let meter = UsageMeter::new(UsageSettings::default());
    let _session = db.start_write(f.writer.clone()).unwrap();
    db.checkout_subjective().unwrap();
    post(&meter, &db, 7);
    assert!(db.commit_subjective().unwrap());
    let row = origin(7, "alice");
    const REFUSED: &str = "Only x-run may say which account a run is posted for";
    // Other local services that can write nativeSession, and the one that
    // asks x-run for its runs
    for other in [
        "x-http",
        "x-admin",
        "x-timer",
        "r-transact",
        "transact",
        "x-ru",
        "x-runn",
    ] {
        assert_eq!(
            message(write(&meter, &db, &row, account(other), true)),
            REFUSED,
            "{other}"
        );
    }
    assert_eq!(
        message(write(&meter, &db, &row, AccountNumber::default(), true)),
        REFUSED
    );
    // A chain service that has the name is not the node's x-run
    assert_eq!(message(write(&meter, &db, &row, x_run(), false)), REFUSED);
    // The writer is checked before the row: what is not a row at all is
    // refused for its writer
    assert_eq!(
        message(apply_run_origin(
            Some(&meter),
            &db,
            account("x-http"),
            true,
            b"",
            b""
        )),
        REFUSED
    );
    assert_eq!(who(&meter, 7), "local:node");
    assert!(meter.collect().rows.is_empty());
    write(&meter, &db, &row, x_run(), true).unwrap();
    assert_eq!(who(&meter, 7), "account:alice");
}

#[test]
fn only_x_https_code_may_say_whose_a_sockets_requests_are() {
    const REFUSED: &str = "Only x-http may say whose a socket's requests are";
    check_socket_identity_writer(account("x-http"), true).unwrap();
    // Other local services that can write nativeSession, and near names
    for other in [
        "x-run",
        "x-admin",
        "x-timer",
        "r-transact",
        "http-server",
        "x-htt",
        "x-httpp",
    ] {
        assert_eq!(
            message(check_socket_identity_writer(account(other), true)),
            REFUSED,
            "{other}"
        );
    }
    assert_eq!(
        message(check_socket_identity_writer(AccountNumber::default(), true)),
        REFUSED
    );
    // A chain service that has the name is not the node's x-http
    assert_eq!(
        message(check_socket_identity_writer(account("x-http"), false)),
        REFUSED
    );
}

#[test]
fn a_run_origin_for_a_run_that_does_not_exist_is_refused() {
    let f = Fixture::new("origin-no-run");
    let db = f.db();
    let meter = UsageMeter::new(UsageSettings::default());
    let _session = db.start_write(f.writer.clone()).unwrap();
    const REFUSED: &str = "RunOriginRow names a run that does not exist";
    // Never posted
    assert_eq!(
        message(write(&meter, &db, &origin(7, "alice"), x_run(), true)),
        REFUSED
    );
    // Posted in a section that was given up
    db.checkout_subjective().unwrap();
    post(&meter, &db, 7);
    db.abort_subjective().unwrap();
    assert_eq!(
        message(write(&meter, &db, &origin(7, "alice"), x_run(), true)),
        REFUSED
    );
    // Posted, and finished (x-run::finish removes the row)
    db.checkout_subjective().unwrap();
    post(&meter, &db, 8);
    assert!(db.commit_subjective().unwrap());
    write(&meter, &db, &origin(8, "alice"), x_run(), true).unwrap();
    db.checkout_subjective().unwrap();
    db.kv_remove_raw(DbId::NativeSubjective, &psio::to_key(&psibase::run_key(8)))
        .unwrap();
    assert!(db.commit_subjective().unwrap());
    meter.clear_run_origin(8);
    assert_eq!(
        message(write(&meter, &db, &origin(8, "alice"), x_run(), true)),
        REFUSED
    );
    // Nothing is left waiting for a run with that number: when it is
    // posted, by a timer, it is the node's; the row is taken again and
    // still nothing is stored
    assert_eq!(who(&meter, 8), "local:unknown");
    db.checkout_subjective().unwrap();
    post(&meter, &db, 8);
    assert!(db.commit_subjective().unwrap());
    assert_eq!(who(&meter, 8), "local:node");
    assert_eq!(
        db.kv_get_raw(
            DbId::NativeSession,
            &psio::to_key(&psibase::run_origin_key(8))
        )
        .unwrap(),
        None
    );
    write(&meter, &db, &origin(8, "alice"), x_run(), true).unwrap();
}

#[test]
fn a_run_origin_names_an_account_under_its_own_key_or_is_refused() {
    let f = Fixture::new("origin-form");
    let db = f.db();
    let meter = UsageMeter::new(UsageSettings::default());
    let _session = db.start_write(f.writer.clone()).unwrap();
    db.checkout_subjective().unwrap();
    post(&meter, &db, 7);
    assert!(db.commit_subjective().unwrap());
    // No account
    let nobody = RunOriginRow {
        run: 7,
        account: AccountNumber::default(),
    };
    assert_eq!(
        message(write(&meter, &db, &nobody, x_run(), true)),
        "RunOriginRow does not name an account"
    );
    // The largest untagged payload is noncanonical. All tagged hashes
    // (including u64::MAX) have a valid numeric spelling.
    let tagged = AccountNumber::new(u64::MAX);
    assert!(tagged.is_hashed());
    assert!(UsageIdentity::account(tagged).is_valid());
    assert!(UsageIdentity::host(tagged).is_valid());
    let not_a_name = AccountNumber::new((1u64 << 63) - 1);
    assert!(!not_a_name.is_hashed());
    assert!(not_a_name.to_string().starts_with('#'));
    assert_eq!(
        not_a_name.to_string().parse::<AccountNumber>().unwrap(),
        not_a_name
    );
    assert_eq!(
        message(write(
            &meter,
            &db,
            &RunOriginRow {
                run: 7,
                account: not_a_name
            },
            x_run(),
            true
        )),
        "RunOriginRow does not name an account"
    );
    // Under another run's key
    assert_eq!(
        message(apply_run_origin(
            Some(&meter),
            &db,
            x_run(),
            true,
            &psio::to_key(&psibase::run_origin_key(8)),
            &psio::to_pssz(&origin(7, "alice"))
        )),
        "RunOriginRow has incorrect key"
    );
    // Not a RunOriginRow: a SocketIdentityRow, which can name a host or a
    // visitor
    let other = SocketIdentityRow {
        fd: 7,
        account: AccountNumber::default(),
        host: account("homepage"),
        visitor: String::new(),
    };
    assert_eq!(
        message(apply_run_origin(
            Some(&meter),
            &db,
            x_run(),
            true,
            &psio::to_key(&psibase::run_origin_key(7)),
            &psio::to_pssz(&other)
        )),
        "RunOriginRow has invalid format"
    );
    assert_eq!(who(&meter, 7), "local:node");

    // With metering off, or no meter, the write is checked the same and
    // records nothing
    let none = UsageMeter::new(UsageSettings {
        enabled: false,
        ..Default::default()
    });
    let apply = |meter: Option<&UsageMeter>, row: &RunOriginRow, writer: AccountNumber| {
        message(apply_run_origin(
            meter,
            &db,
            writer,
            true,
            &psio::to_key(&row.key()),
            &psio::to_pssz(row),
        ))
    };
    assert_eq!(
        apply(Some(&none), &origin(7, "alice"), account("x-http")),
        "Only x-run may say which account a run is posted for"
    );
    assert_eq!(
        apply(None, &origin(9, "alice"), x_run()),
        "RunOriginRow names a run that does not exist"
    );
    assert_eq!(apply(None, &origin(7, "alice"), x_run()), "<ok>");
    assert_eq!(apply(Some(&none), &origin(7, "alice"), x_run()), "<ok>");
    assert!(none.run_origin(7).is_none());
    assert_eq!(who(&meter, 7), "local:node");
}

// ── Through kvPut ───────────────────────────────────────────────────────────

const CONFORMANCE_WASM: &[u8] = include_bytes!("../../conformance/native-conformance.wasm");

/// A `transact` that accepts every call and does nothing.
const TRANSACT_WAT: &str = r#"
(module
  (memory 1)
  (func (export "called") (param i64 i64 i64 i32 i32)))
"#;

struct Chain {
    _scratch: Scratch,
    system_context: Rc<SystemContext>,
    writer: WriterPtr,
    revision: ConstRevisionPtr,
}

impl Chain {
    /// A chain whose genesis has the conformance service under each name of
    /// `chain`, and a node that has it as a privileged local service under
    /// each name of `local`.
    fn new(name: &str, chain: &[&str], local: &[&str]) -> Chain {
        let scratch = Scratch::new(name);
        let shared = SharedDatabase::open(
            &scratch.join("node"),
            &DatabaseConfig::with_sizes(1 << 27),
            OpenMode::CreateNew,
        )
        .unwrap();
        let system_context = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let writer = shared.create_writer();
        let revision = shared.get_head();
        let mut result = Chain {
            _scratch: scratch,
            system_context,
            writer,
            revision,
        };
        let transact = wat::parse_str(TRANSACT_WAT).unwrap();
        let service = |name: AccountNumber, flags: u64, code: &[u8]| GenesisService {
            service: name,
            flags,
            vmType: 0,
            vmVersion: 1,
            code: code.to_vec(),
        };
        let mut services = vec![service(
            psibase::TRANSACTION_SERVICE,
            CodeRow::IS_PRIVILEGED,
            &transact,
        )];
        for name in chain {
            services.push(service(
                account(name),
                CodeRow::IS_PRIVILEGED,
                CONFORMANCE_WASM,
            ));
        }
        let transaction = Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&GenesisActionData {
                    debug: None,
                    memo: String::new(),
                    services,
                }),
                ..Default::default()
            }],
            claims: Vec::new(),
        };
        let trx = SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction).unwrap(),
            proofs: Vec::new(),
            subjectiveData: None,
        };
        let bc = result.block();
        let (trace, pushed) = bc.push_transaction(trx, false, true);
        pushed.unwrap_or_else(|e| panic!("genesis: {e}\n{trace}"));
        // The node's own services: code rows in nativeSubjective
        let code_hash = psibase::sha256(CONFORMANCE_WASM);
        bc.db.checkout_subjective().unwrap();
        let code = CodeByHashRow {
            codeHash: code_hash.clone(),
            vmType: 0,
            vmVersion: 1,
            code: CONFORMANCE_WASM.to_vec(),
        };
        bc.db
            .kv_put(DbId::NativeSubjective, &code.key(), &code)
            .unwrap();
        for name in local {
            let row = CodeRow {
                codeNum: account(name),
                flags: CodeRow::IS_PRIVILEGED,
                codeHash: code_hash.clone(),
                vmType: 0,
                vmVersion: 1,
            };
            bc.db
                .kv_put(
                    DbId::NativeSubjective,
                    &psibase::code_key(row.codeNum),
                    &row,
                )
                .unwrap();
        }
        assert!(bc.db.commit_subjective().unwrap());
        let (revision, _) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .unwrap();
        result.revision = revision;
        result
    }

    fn block(&self) -> Rc<BlockContext> {
        let bc = BlockContext::new(
            &self.system_context,
            self.revision.clone(),
            self.writer.clone(),
            true,
        )
        .unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        bc
    }

    /// Runs a script of native calls as `service`, in `mode`, and returns
    /// the error it ended with.
    fn run(&self, service: &str, mode: DbMode, data: Vec<u8>) -> Option<String> {
        let bc = self.block();
        let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
        let _session = bc.db.start_write(self.writer.clone()).unwrap();
        tc.exec_non_trx_action(
            0,
            Action {
                sender: account(service),
                service: account(service),
                method: MethodNumber::from("run"),
                rawData: data,
            },
        )
        .err()
        .map(|e| e.what())
    }
}

enum Arg {
    U32(u32),
    Bytes(Vec<u8>),
}
use Arg::*;

/// A script of the conformance service (`rust/node/conformance`).
fn script(ops: &[(u32, Vec<Arg>)]) -> Vec<u8> {
    let mut data = b"PSICONF\x02".to_vec();
    for (op, args) in ops {
        data.extend_from_slice(&op.to_le_bytes());
        for arg in args {
            match arg {
                U32(v) => data.extend_from_slice(&v.to_le_bytes()),
                Bytes(b) => {
                    data.extend_from_slice(&(b.len() as u32).to_le_bytes());
                    data.extend_from_slice(b);
                }
            }
        }
    }
    data
}

const KV_OPEN: u32 = 11;
const KV_PUT: u32 = 16;
const KV_GET: u32 = 18;
const CHECKOUT_SUBJECTIVE: u32 = 22;
const COMMIT_SUBJECTIVE: u32 = 23;
const WRITE: u32 = 3;

/// What `x-run::postFor` does: in one section, the run's row and then the
/// row that says whom it is for. `post_run`: whether the run's row is
/// written. Then the row is read back, which finds nothing.
fn post_for(run: u64, name: &str, post_run: bool) -> Vec<u8> {
    let mut ops = vec![
        (
            KV_OPEN,
            vec![
                U32(DbId::NativeSubjective as u32),
                Bytes(vec![]),
                U32(WRITE),
            ],
        ),
        (
            KV_OPEN,
            vec![U32(DbId::NativeSession as u32), Bytes(vec![]), U32(WRITE)],
        ),
        (CHECKOUT_SUBJECTIVE, vec![]),
    ];
    if post_run {
        ops.push((
            KV_PUT,
            vec![
                U32(0),
                Bytes(psio::to_key(&psibase::run_key(run))),
                Bytes(psio::to_pssz(&run_row(run))),
                U32(0),
            ],
        ));
    }
    let row = origin(run, name);
    ops.push((
        KV_PUT,
        vec![
            U32(1),
            Bytes(psio::to_key(&row.key())),
            Bytes(psio::to_pssz(&row)),
            U32(0),
        ],
    ));
    ops.push((
        KV_GET,
        vec![U32(1), Bytes(psio::to_key(&row.key())), U32(64), U32(0)],
    ));
    ops.push((COMMIT_SUBJECTIVE, vec![]));
    script(&ops)
}

/// What `x-http` does when it has verified a request's login token.
fn identify(fd: i32, name: &str) -> Vec<u8> {
    let row = SocketIdentityRow {
        fd,
        account: account(name),
        host: AccountNumber::default(),
        visitor: String::new(),
    };
    script(&[
        (
            KV_OPEN,
            vec![U32(DbId::NativeSession as u32), Bytes(vec![]), U32(WRITE)],
        ),
        (
            KV_PUT,
            vec![
                U32(0),
                Bytes(psio::to_key(&row.key())),
                Bytes(psio::to_pssz(&row)),
                U32(0),
            ],
        ),
    ])
}

/// The writer the checks are given is the service whose code makes the
/// `kvPut`, and whether that code is the node's own.
#[test]
fn kv_put_takes_each_message_from_its_local_service_only() {
    let chain = Chain::new(
        "origin-kvput",
        &[],
        &["x-run", "x-http", "x-admin", "r-transact"],
    );
    let aborted = |text: &str| Some(text.to_string());

    // x-run::postFor: taken, in rpc and in callback mode (a timer's callback)
    assert_eq!(
        chain.run("x-run", DbMode::rpc(), post_for(7, "alice", true)),
        None
    );
    assert_eq!(
        chain.run("x-run", DbMode::callback(), post_for(7, "alice", true)),
        None
    );
    // x-run, for a run that was not posted (run 7 was: its section
    // committed, and the row is taken again while the run's row is there)
    assert_eq!(
        chain.run("x-run", DbMode::rpc(), post_for(7, "alice", false)),
        None
    );
    assert_eq!(
        chain.run("x-run", DbMode::rpc(), post_for(9, "alice", false)),
        aborted("RunOriginRow names a run that does not exist")
    );
    // Other local services that hold a handle to nativeSession
    for other in ["x-http", "x-admin", "r-transact"] {
        assert_eq!(
            chain.run(other, DbMode::rpc(), post_for(7, "alice", true)),
            aborted("Only x-run may say which account a run is posted for"),
            "{other}"
        );
    }

    // x-http says whose a socket's requests are; nobody else does
    assert_eq!(
        chain.run("x-http", DbMode::rpc(), identify(5, "alice")),
        None
    );
    for other in ["x-run", "x-admin", "r-transact"] {
        assert_eq!(
            chain.run(other, DbMode::rpc(), identify(5, "alice")),
            aborted("Only x-http may say whose a socket's requests are"),
            "{other}"
        );
    }
}
