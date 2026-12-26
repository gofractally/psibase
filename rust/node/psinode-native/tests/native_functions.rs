//! The host functions, table-driven (plan T09): every case is a script of
//! host calls run by the conformance service (`rust/node/conformance`), and
//! what it must return, or the error it must end with, is recorded in
//! `doc/consensus/host-api-vectors/conformance.json`, which this node
//! writes (`PSIBASE_WRITE_VECTORS=1`) and every node must answer alike.
//! The scripts are `tests/data/conformance-scripts.json`: those the C++
//! `psinode` was first measured with, in the forms of
//! `doc/consensus/host-api.md`.
//!
//! There is no chain around a case: a genesis block with a `transact` that
//! does nothing (it has to exist: it is the service a chain starts with)
//! and the conformance service, and each script is a root action in
//! `transaction` mode on a producing block context, which is how a node
//! first runs a transaction it is given.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, Claim, CodeRow, GenesisActionData, GenesisService, MethodNumber,
    SignedTransaction, Transaction, TransactionTrace,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::{ConstRevisionPtr, SharedDatabase, WriterPtr};
use psinode_native::db_mode::DbMode;
use psinode_native::prover::FixedProver;
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::TransactionContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;

const CONFORMANCE_WASM: &[u8] = include_bytes!("../../conformance/native-conformance.wasm");
/// The same service with `writeConsole`: what a debug chain admits.
const CONFORMANCE_DEBUG_WASM: &[u8] =
    include_bytes!("../../conformance/native-conformance-debug.wasm");
const SCRIPTS: &str = include_str!("data/conformance-scripts.json");
const MAGIC: &[u8] = b"PSICONF\x02";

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
    /// The cause of the last run's failure: 0 the service's own abort,
    /// otherwise the node's code (`causes` of host-api.json; a failure
    /// whose place gave none is the node's, 12). `None`: it succeeded.
    last_cause: Option<u32>,
    revision: ConstRevisionPtr,
}

fn conf() -> AccountNumber {
    "conformcap".parse().unwrap()
}

impl Chain {
    fn new(name: &str) -> Chain {
        Chain::with(name, None, CONFORMANCE_WASM).unwrap_or_else(|e| panic!("genesis: {e}"))
    }

    /// A chain whose genesis record has this debug status and this code
    /// for the conformance service, or what its genesis failed with.
    fn with(name: &str, debug: Option<bool>, conformance: &[u8]) -> Result<Chain, String> {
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
        let mut chain = Chain {
            _scratch: scratch,
            system_context,
            writer,
            last_cause: None,
            revision,
        };
        chain.genesis(debug, conformance)?;
        Ok(chain)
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

    fn finish(&mut self, bc: Rc<BlockContext>) {
        let (revision, _) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .unwrap();
        self.revision = revision;
    }

    fn genesis(&mut self, debug: Option<bool>, conformance: &[u8]) -> Result<(), String> {
        let transact = wat::parse_str(TRANSACT_WAT).unwrap();
        let service = |name: AccountNumber, flags: u64, code: &[u8]| GenesisService {
            service: name,
            flags,
            vmType: 0,
            vmVersion: 1,
            code: code.to_vec(),
        };
        let data = GenesisActionData {
            debug,
            memo: String::new(),
            services: vec![
                service(
                    psibase::TRANSACTION_SERVICE,
                    CodeRow::IS_PRIVILEGED,
                    &transact,
                ),
                // It calls itself in both run modes (gofractally/psibase#2416)
                service(
                    conf(),
                    CodeRow::ALLOW_SUBJECTIVE_MODE | CodeRow::ALLOW_CALLBACK_MODE,
                    conformance,
                ),
            ],
        };
        let transaction = Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&data),
                ..Default::default()
            }],
            claims: Vec::new(),
        };
        let trx = SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction).unwrap(),
            proofs: Vec::new(),
            subjectiveData: None,
        };
        let bc = self.block();
        let (trace, result) = bc.push_transaction(trx, false, true);
        let _ = trace;
        result.map_err(|e| e.what())?;
        self.finish(bc);
        Ok(())
    }

    /// Gives or takes the conformance service's privilege, as `setcode`
    /// does on a chain: by rewriting its code row.
    fn set_privileged(&mut self, privileged: bool) {
        let bc = self.block();
        let mut row: CodeRow = bc
            .db
            .kv_get(CodeRow::DB, &psibase::code_key(conf()))
            .unwrap()
            .unwrap();
        // (isVerify as well, so that the service can run in verify mode.)
        // It calls itself in both run modes, which its row allows with and
        // without the privilege, as on the chain of the capture
        // (gofractally/psibase#2416).
        let run_modes = CodeRow::ALLOW_SUBJECTIVE_MODE | CodeRow::ALLOW_CALLBACK_MODE;
        row.flags = if privileged {
            CodeRow::IS_PRIVILEGED | CodeRow::IS_VERIFY | run_modes
        } else {
            run_modes
        };
        bc.db.kv_put(CodeRow::DB, &row.key(), &row).unwrap();
        self.finish(bc);
    }

    fn run(&mut self, data: Vec<u8>) -> TransactionTrace {
        self.run_usage(data).0
    }

    /// Runs one action as a C++ node runs a posted speculative run
    /// (`BlockContext::callRun`), keeps what it wrote if it succeeded, and
    /// makes a block of it. Also what the run's writes were billed.
    fn run_usage(&mut self, data: Vec<u8>) -> (TransactionTrace, psibase::StorageUsage) {
        let bc = self.block();
        let tc = TransactionContext::new(
            &bc,
            Rc::new(SignedTransaction::default()),
            DbMode::transaction(),
        );
        let session = bc.db.start_write(self.writer.clone()).unwrap();
        let result = tc.exec_non_trx_action(
            0,
            Action {
                sender: conf(),
                service: conf(),
                method: MethodNumber::from("run"),
                rawData: data,
            },
        );
        let mut trace = tc.take_trace();
        self.last_cause = match &result {
            Ok(()) => None,
            Err(e) => Some(match e.cause() {
                Some(cause) => cause as u32,
                None if tc.service_abort.get() => 0,
                None => 12,
            }),
        };
        match result {
            Ok(()) => session.commit().unwrap(),
            Err(e) => {
                tc.set_failed();
                psinode_native::error::fail_trace(&mut trace, &e);
                // The trace says who failed it as the context does
                assert_eq!(trace.cause.map(u32::from), self.last_cause, "{}", e.what());
                drop(session);
            }
        }
        let usage = tc.storage_usage.get();
        drop(tc);
        self.finish(bc);
        (trace, usage)
    }
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

#[test]
fn every_case_ends_as_recorded() {
    let scripts: serde_json::Value = serde_json::from_str(SCRIPTS).unwrap();
    let scripts = scripts.as_array().unwrap();
    assert!(scripts.len() >= 100, "{} scripts", scripts.len());
    let mut chain = Chain::new("conformance");
    let mut privileged = false;
    let mut cases = Vec::new();
    let mut errors = 0;
    for script in scripts {
        if script["privileged"].as_bool().unwrap() != privileged {
            privileged = !privileged;
            chain.set_privileged(privileged);
        }
        let data = script["data"].as_str().unwrap();
        let trace = chain.run(unhex(data));
        let error = trace.error_text();
        errors += usize::from(error.is_some());
        // (the return value of an action that failed is what it had set
        // before it failed)
        cases.push(serde_json::json!({
            "name": script["name"],
            "privileged": privileged,
            "data": data,
            "cause": chain.last_cause,
            "error": error,
            "retval": hex(&trace.action_traces[0].raw_retval),
        }));
    }
    let text = serde_json::to_string_pretty(&serde_json::json!({
        "what": "Scripts of the host API conformance service (rust/node/conformance: the operations are in the head of its src/lib.rs) and what a node answers for each: the action's return value, or the error it ends with: `cause` is 0 for the service's own abort and otherwise the node's code (`causes` of host-api.json), and `error` is the text, which a release node does not hand out for a node cause. The chain is a genesis block with a transact that does nothing and the service as account conformcap; each script is the arguments of one action conformcap::run sent by conformcap, run as a transaction, in the order given on the one chain (a row a script wrote is there for the next); `privileged` says whether the service's code row has the privileged flag (and isVerify) for it. Written by the Rust node (PSIBASE_WRITE_VECTORS=1).",
        "cases": cases,
    }))
    .unwrap()
        + "\n";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../doc/consensus/host-api-vectors/conformance.json");
    if std::env::var_os("PSIBASE_WRITE_VECTORS").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let recorded = std::fs::read_to_string(&path).unwrap_or_default();
    println!("{} cases, {errors} of them end with an error", cases.len());
    assert!(
        recorded == text,
        "doc/consensus/host-api-vectors/conformance.json is not what the node does (PSIBASE_WRITE_VECTORS=1 writes it)"
    );
}

/// The chain's debug status (host-api.md, section 6): the genesis record's,
/// copied to the status row, changed by no write; `writeConsole` is
/// imported by the services of a debug chain only.
#[test]
fn write_console_is_imported_on_a_debug_chain_only() {
    const REFUSED: &str =
        "native WASM imports env.writeConsole, which only a service of a debug chain may";
    const FIXED: &str = "the chain's debug status does not change";
    let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
    let bytes = |data: &mut Vec<u8>, b: &[u8]| {
        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        data.extend_from_slice(b);
    };
    // kvOpen native (2), read and write, then one put
    let put = |key: &[u8], value: &[u8]| {
        let mut data = MAGIC.to_vec();
        word(&mut data, 11);
        word(&mut data, 2);
        bytes(&mut data, &[]);
        word(&mut data, 3);
        word(&mut data, 16);
        word(&mut data, 0);
        bytes(&mut data, key);
        bytes(&mut data, value);
        word(&mut data, 0);
        data
    };
    let status = |chain: &Chain| -> psibase::StatusRow {
        let bc = chain.block();
        bc.db
            .kv_get(psibase::StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap()
    };
    let status_key = psio::to_key(&psibase::status_key());
    let code_row = psibase::CodeByHashRow {
        codeHash: psibase::sha256(CONFORMANCE_DEBUG_WASM),
        vmType: 0,
        vmVersion: 1,
        code: CONFORMANCE_DEBUG_WASM.to_vec(),
    };
    let set_code = put(&psio::to_key(&code_row.key()), &psio::to_pssz(&code_row));

    // A genesis service that imports it, on a chain that is not one
    for debug in [None, Some(false)] {
        let refused = Chain::with("debug-refused", debug, CONFORMANCE_DEBUG_WASM).err();
        assert_eq!(refused.as_deref(), Some(REFUSED), "{debug:?}");
    }

    // A chain that is not a debug chain: the row says so, code that
    // imports writeConsole is not set, and no write makes it one
    let mut chain = Chain::new("debug-off");
    chain.set_privileged(true);
    assert!(!status(&chain).is_debug());
    assert_eq!(
        chain.run(set_code.clone()).error_text().as_deref(),
        Some(REFUSED)
    );
    let mut row = status(&chain);
    assert_eq!(
        chain
            .run(put(&status_key, &psio::to_pssz(&row)))
            .error_text(),
        None
    );
    row.debug = Some(false);
    assert_eq!(
        chain
            .run(put(&status_key, &psio::to_pssz(&row)))
            .error_text(),
        None,
        "absent is false"
    );
    row.debug = Some(true);
    assert_eq!(
        chain
            .run(put(&status_key, &psio::to_pssz(&row)))
            .error_text()
            .as_deref(),
        Some(FIXED)
    );
    assert!(!status(&chain).is_debug());

    // A debug chain: the genesis service is admitted and writes to the
    // console, code that imports it is set, and no write ends the status
    let mut chain = Chain::with("debug-on", Some(true), CONFORMANCE_DEBUG_WASM).unwrap();
    chain.set_privileged(true);
    assert!(status(&chain).is_debug());
    let mut console = MAGIC.to_vec();
    word(&mut console, 3);
    bytes(&mut console, b"hello");
    assert_eq!(chain.run(console).error_text(), None);
    assert_eq!(chain.run(set_code).error_text(), None);
    let mut row = status(&chain);
    assert_eq!(
        chain
            .run(put(&status_key, &psio::to_pssz(&row)))
            .error_text(),
        None
    );
    for debug in [None, Some(false)] {
        row.debug = debug;
        assert_eq!(
            chain
                .run(put(&status_key, &psio::to_pssz(&row)))
                .error_text()
                .as_deref(),
            Some(FIXED)
        );
    }
    assert!(status(&chain).is_debug());
}

/// What the C++ answers do not cover, because a chain service cannot reach
/// it: the checks behind `isLocal`, and the modes other than `transaction`.
#[test]
fn modes_and_local_checks() {
    let mut chain = Chain::new("modes");
    chain.set_privileged(true);
    let script = |ops: &[(u32, Vec<Arg>)]| {
        let mut data = MAGIC.to_vec();
        for (op, args) in ops {
            data.extend_from_slice(&op.to_le_bytes());
            for arg in args {
                match arg {
                    Arg::U32(v) => data.extend_from_slice(&v.to_le_bytes()),
                    Arg::Bytes(b) => {
                        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
                        data.extend_from_slice(b);
                    }
                }
            }
        }
        data
    };
    enum Arg {
        U32(u32),
        Bytes(Vec<u8>),
    }
    use Arg::*;
    let run_in = |chain: &Chain, mode: DbMode, data: Vec<u8>| -> Option<String> {
        let bc = chain.block();
        let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        tc.exec_non_trx_action(
            0,
            Action {
                sender: conf(),
                service: conf(),
                method: MethodNumber::from("run"),
                rawData: data,
            },
        )
        .err()
        .map(|e| e.what())
    };
    let open = |db: u32, mode: u32| script(&[(11, vec![U32(db), Bytes(vec![]), U32(mode)])]);
    // (mode, script, the error or None), from plan 2.6 and
    // NativeFunctions.cpp:868-932.
    let table: Vec<(&str, DbMode, Vec<u8>, Option<&str>)> = vec![
        // A verify service keeps no flag but isVerify in verify mode, so it
        // is never privileged there: the check "database access disabled
        // during proof verification" behind the privilege check cannot be
        // reached (NOTES.md).
        (
            "verify: native",
            DbMode::verify(),
            open(2, 1),
            Some("service may not open databases"),
        ),
        (
            "verify: service",
            DbMode::verify(),
            open(0, 1),
            Some("service may not open databases"),
        ),
        (
            "verify: clockTimeGet",
            DbMode::verify(),
            script(&[(5, vec![U32(0)])]),
            Some("clockGetTime cannot be called in a deterministic context"),
        ),
        (
            "verify: emitEvent",
            DbMode::verify(),
            script(&[(29, vec![U32(0), Bytes(vec![1])])]),
            Some("events can only be emitted by a transaction"),
        ),
        ("rpc: read service", DbMode::rpc(), open(0, 1), None),
        (
            "rpc: write service",
            DbMode::rpc(),
            open(0, 2),
            Some("database cannot be written in subjective context"),
        ),
        (
            "callback: write native",
            DbMode::callback(),
            open(2, 3),
            Some("database cannot be written in subjective context"),
        ),
        (
            "speculative: write service",
            DbMode::speculative(),
            open(0, 3),
            None,
        ),
        ("rpc: read writeOnly", DbMode::rpc(), open(1, 1), None),
        (
            "rpc: write writeOnly",
            DbMode::rpc(),
            open(1, 2),
            Some("database cannot be written in async context"),
        ),
        (
            "callback: write writeOnly",
            DbMode::callback(),
            open(1, 3),
            None,
        ),
        ("rpc: read blockLog", DbMode::rpc(), open(3, 1), None),
        (
            "rpc: subjective, not local",
            DbMode::rpc(),
            open(64, 1),
            Some("service may not open this db"),
        ),
        (
            "callback: nativeSession, not local",
            DbMode::callback(),
            open(67, 3),
            Some("service may not open this db"),
        ),
        (
            "rpc: prevAuthServices",
            DbMode::rpc(),
            open(5, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        // blockProof and the node's records (LIGHT-RECORDS.md): read
        // where the block log is read, written by no service. Not the
        // C++ node's answer for blockProof, which refuses it.
        ("rpc: read blockProof", DbMode::rpc(), open(4, 1), None),
        (
            "callback: read blockProof",
            DbMode::callback(),
            open(4, 1),
            None,
        ),
        ("rpc: read blockConfirm", DbMode::rpc(), open(96, 1), None),
        ("rpc: read producerChange", DbMode::rpc(), open(97, 1), None),
        ("rpc: read firstBlock", DbMode::rpc(), open(98, 1), None),
        (
            "callback: read producerChange",
            DbMode::callback(),
            open(97, 1),
            None,
        ),
        ("rpc: read deltaReveal", DbMode::rpc(), open(99, 1), None),
        (
            "transaction: read deltaReveal",
            DbMode::transaction(),
            open(99, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        (
            "callback: write deltaReveal",
            DbMode::callback(),
            open(99, 3),
            Some("database is written by the node only"),
        ),
        (
            "rpc: no database 100",
            DbMode::rpc(),
            open(100, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        (
            "transaction: read blockProof",
            DbMode::transaction(),
            open(4, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        (
            "transaction: read blockConfirm",
            DbMode::transaction(),
            open(96, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        (
            "speculative: read producerChange",
            DbMode::speculative(),
            open(97, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        (
            "speculative: read firstBlock",
            DbMode::speculative(),
            open(98, 1),
            Some("service may not read this db, or must use another intrinsic"),
        ),
        (
            "rpc: write blockProof",
            DbMode::rpc(),
            open(4, 2),
            Some("database is written by the node only"),
        ),
        (
            "callback: write blockConfirm",
            DbMode::callback(),
            open(96, 3),
            Some("database is written by the node only"),
        ),
        (
            "transaction: write producerChange",
            DbMode::transaction(),
            open(97, 2),
            Some("database is written by the node only"),
        ),
        (
            "speculative: write firstBlock",
            DbMode::speculative(),
            open(98, 3),
            Some("database is written by the node only"),
        ),
        (
            "rpc: clockTimeGet",
            DbMode::rpc(),
            script(&[
                (5, vec![U32(0)]),
                (5, vec![U32(1)]),
                (5, vec![U32(2)]),
                (5, vec![U32(9)]),
            ]),
            None,
        ),
        (
            "rpc: getRandom",
            DbMode::rpc(),
            script(&[(6, vec![U32(16)])]),
            None,
        ),
        (
            "rpc: socketOpen, not local",
            DbMode::rpc(),
            script(&[(25, vec![Bytes(vec![])])]),
            Some("Service is not allowed to open sockets"),
        ),
        (
            "rpc: socketSend, not local",
            DbMode::rpc(),
            script(&[(26, vec![U32(3), Bytes(vec![1]), U32(0)])]),
            Some("Service is not allowed to write to socket"),
        ),
        (
            "rpc: readFile, not local",
            DbMode::rpc(),
            script(&[(28, vec![Bytes(b"/x".to_vec()), U32(64)])]),
            Some("Service is not allowed to read files"),
        ),
        (
            "rpc: emitEvent",
            DbMode::rpc(),
            script(&[(29, vec![U32(0), Bytes(vec![1])])]),
            Some("events can only be emitted by a transaction"),
        ),
        (
            "speculative: emitEvent",
            DbMode::speculative(),
            script(&[(29, vec![U32(0), Bytes(vec![1])])]),
            None,
        ),
        (
            "rpc: run mode call",
            DbMode::rpc(),
            script(&[(
                9,
                vec![
                    U32(conf().value as u32),
                    U32((conf().value >> 32) as u32),
                    U32(conf().value as u32),
                    U32((conf().value >> 32) as u32),
                    U32(0),
                    U32(0),
                    Bytes(vec![]),
                    U32(1),
                    U32(0),
                    U32(64),
                ],
            )]),
            Some("Can only change run mode in a transaction"),
        ),
    ];
    let mut failures = Vec::new();
    for (name, mode, data, expected) in &table {
        let error = run_in(&chain, *mode, data.clone());
        if error.as_deref() != *expected {
            failures.push(format!("{name}: expected {expected:?}, got {error:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    println!("{} cases", table.len());
}

const STORAGE_BILLING: &str =
    include_str!("../../../../doc/consensus/vectors/storage-billing.json");

/// Storage billing (gofractally/psibase#2437, #2509): the sequences of
/// doc/consensus/vectors/storage-billing.json, each run as one execution of
/// the conformance service, end with the counters the vectors give.
#[test]
fn storage_usage_is_as_the_vectors_say() {
    fn script(prefix: &[u8], ops: &serde_json::Value) -> Vec<u8> {
        let mut data = MAGIC.to_vec();
        let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
        let bytes = |data: &mut Vec<u8>, b: &[u8]| {
            data.extend_from_slice(&(b.len() as u32).to_le_bytes());
            data.extend_from_slice(b);
        };
        // kvOpen: handle 0 the service database (read and write), handle 1
        // the write-only database (write)
        for (db, mode) in [(0, 3), (1, 2)] {
            word(&mut data, 11);
            word(&mut data, db);
            bytes(&mut data, prefix);
            word(&mut data, mode);
        }
        for op in ops.as_array().unwrap() {
            let handle = match op["db"].as_str().unwrap() {
                "service" => 0,
                "writeOnly" => 1,
                other => panic!("{other}"),
            };
            let key_len = op["keyLen"].as_u64().unwrap() as usize;
            let mut key = op["row"].as_str().unwrap().as_bytes().to_vec();
            assert!(prefix.len() + key.len() <= key_len);
            key.resize(key_len - prefix.len(), 0);
            match op["op"].as_str().unwrap() {
                "put" => {
                    // kvPut filled
                    word(&mut data, 31);
                    word(&mut data, handle);
                    bytes(&mut data, &key);
                    word(&mut data, op["valueLen"].as_u64().unwrap() as u32);
                    word(&mut data, 0x5a);
                }
                "remove" => {
                    word(&mut data, 17);
                    word(&mut data, handle);
                    bytes(&mut data, &key);
                }
                other => panic!("{other}"),
            }
        }
        data
    }
    let vectors: serde_json::Value = serde_json::from_str(STORAGE_BILLING).unwrap();
    let cases = vectors["sequences"].as_array().unwrap();
    assert!(cases.len() >= 30);
    let mut chain = Chain::new("storage-billing");
    chain.set_privileged(true);
    let mut failures = Vec::new();
    for (index, case) in cases.iter().enumerate() {
        let name = case["name"].as_str().unwrap();
        // every case has rows of its own
        let prefix = format!("case{index:04}");
        if !case["setup"].as_array().unwrap().is_empty() {
            let trace = chain.run(script(prefix.as_bytes(), &case["setup"]));
            assert_eq!(trace.error_text(), None, "{name}: setup");
        }
        let (trace, usage) = chain.run_usage(script(prefix.as_bytes(), &case["ops"]));
        assert_eq!(trace.error_text(), None, "{name}");
        let expect = &case["expect"];
        let expected = psibase::StorageUsage {
            objectiveAdded: expect["objectiveAdded"].as_u64().unwrap(),
            objectiveRemoved: expect["objectiveRemoved"].as_u64().unwrap(),
            writeOnlyAdded: expect["writeOnlyAdded"].as_u64().unwrap(),
            writeOnlyRemoved: expect["writeOnlyRemoved"].as_u64().unwrap(),
        };
        if usage != expected {
            failures.push(format!("{name}: {usage:?}, the vectors say {expected:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A chain whose stored config row has the two members that
/// gofractally/psibase#2509 removed (`storageRowOverhead`,
/// `storageMinObject`: the last two of four optional members). Such a row
/// can only be there from before: a write of it is refused
/// (`config_row_tests` in src/native_functions.rs). The node reads it as
/// the row without the two: a block starts, a write is counted by the
/// curve, and the member before them is the stored one.
#[test]
fn a_stored_config_row_with_the_removed_storage_members_is_read_without_them() {
    let mut chain = Chain::new("old-config-row");
    chain.set_privileged(true);
    // maxCallDepth 8, storageRowOverhead 64, storageMinObject 32
    let old = unhex("188000000000008000000040000020000000e00000181c1c20080000004000000020000000");
    let key = psio::to_key(&psibase::config_key());
    {
        let bc = chain.block();
        // The node's own write: not `kvPut`, so not checked.
        bc.db
            .kv_put_raw(psibase::ConfigRow::DB, &key, &old)
            .unwrap();
        chain.finish(bc);
    }
    {
        let bc = chain.block();
        assert_eq!(
            bc.db.kv_get_raw(psibase::ConfigRow::DB, &key).unwrap(),
            Some(old.clone())
        );
        let row: psibase::ConfigRow = bc
            .db
            .kv_get_or_default(psibase::ConfigRow::DB, &psibase::config_key())
            .unwrap();
        assert_eq!(
            row,
            psibase::ConfigRow {
                maxCallDepth: Some(8),
                ..Default::default()
            }
        );
    }
    // One new row of the service database, key of 16 bytes and value of
    // 25: counted by the curve (41 -> 59), not 64 + max(41, 32).
    let mut data = MAGIC.to_vec();
    let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
    let bytes = |data: &mut Vec<u8>, b: &[u8]| {
        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        data.extend_from_slice(b);
    };
    let prefix = b"oldrow";
    word(&mut data, 11);
    word(&mut data, 0);
    bytes(&mut data, prefix);
    word(&mut data, 3);
    word(&mut data, 31);
    word(&mut data, 0);
    bytes(&mut data, &[0u8; 16 - 6]);
    word(&mut data, 25);
    word(&mut data, 0x5a);
    let (trace, usage) = chain.run_usage(data);
    assert_eq!(trace.error_text(), None);
    assert_eq!(usage.objectiveAdded, psibase::storage_cost(16, 25));
    assert_eq!(usage.objectiveAdded, 59);
}

/// The tables of `native` a service may not write, it may not remove from
/// either (doc/consensus/delta-set-attestation.md, section 9: the rows of
/// the commits to delta sets, tables 25 and 26, are written by the node,
/// "neither put nor remove" by a service). Every table of `native` is
/// asked: a privileged service puts a row and removes a row the node wrote.
/// A table a service writes keeps its own checks of the value; here only
/// whether the table is refused as a whole.
#[test]
fn a_service_removes_no_row_of_a_table_the_node_alone_writes() {
    use psibase::DbId;
    const REFUSED: &str = "Unrecognized key in nativeConstrained";
    let mut chain = Chain::new("node-only-tables");
    chain.set_privileged(true);
    let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
    let bytes = |data: &mut Vec<u8>, b: &[u8]| {
        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        data.extend_from_slice(b);
    };
    // kvOpen native (2), read and write, then one put or one remove
    let script = |key: &[u8], value: Option<&[u8]>| {
        let mut data = MAGIC.to_vec();
        word(&mut data, 11);
        word(&mut data, 2);
        bytes(&mut data, &[]);
        word(&mut data, 3);
        word(&mut data, if value.is_some() { 16 } else { 17 });
        word(&mut data, 0);
        bytes(&mut data, key);
        if let Some(value) = value {
            bytes(&mut data, value);
            word(&mut data, 0);
        }
        data
    };
    let node_writes = |chain: &mut Chain, key: &[u8], value: &[u8]| {
        let bc = chain.block();
        bc.db.kv_put_raw(DbId::Native, key, value).unwrap();
        chain.finish(bc);
    };
    let stored = |chain: &Chain, key: &[u8]| {
        let bc = chain.block();
        bc.db.kv_get_raw(DbId::Native, key).unwrap()
    };

    // The two rows themselves, as the node writes them
    let producer: AccountNumber = "prod".parse().unwrap();
    let commit_row = psibase::DeltaCommitRow {
        producer,
        through: 7,
        commit: [9u8; 32].into(),
    };
    let commit_key = psio::to_key(&psibase::delta_commit_key(7, producer));
    let attest_row = psibase::DeltaAttestRow {
        changes: vec![psibase::ProducerChangeBlocks { first: 2, last: 2 }],
        ..Default::default()
    };
    let attest_key = psio::to_key(&psibase::delta_attest_key());
    let rows = [
        (
            "the commit row",
            commit_key.clone(),
            psio::to_pssz(&commit_row),
        ),
        (
            "the attest row",
            attest_key.clone(),
            psio::to_pssz(&attest_row),
        ),
    ];
    let mut failures = Vec::new();
    for (name, key, value) in &rows {
        node_writes(&mut chain, key, value);
        let error = chain.run(script(key, None)).error_text();
        if error.as_deref() != Some(REFUSED) || stored(&chain, key).as_ref() != Some(value) {
            failures.push(format!(
                "remove of {name}: ended with {error:?}, the row after: {:?}",
                stored(&chain, key).map(|v| v.len())
            ));
        }
        let mut other = value.clone();
        *other.last_mut().unwrap() ^= 1;
        let error = chain.run(script(key, Some(&other))).error_text();
        if error.as_deref() != Some(REFUSED) || stored(&chain, key).as_ref() != Some(value) {
            failures.push(format!("put of {name}: ended with {error:?}"));
        }
    }
    // Of a key with no row nothing is asked: it ends as it did before, in
    // any table (the answer in conformance.json, "native:
    // notify row is not checked, remove", removes such a key of table 99).
    for (name, key) in [
        (
            "a commit row that is not there",
            psio::to_key(&psibase::delta_commit_key(8, producer)),
        ),
        ("a key of one byte", vec![0u8]),
    ] {
        let error = chain.run(script(&key, None)).error_text();
        if error.is_some() {
            failures.push(format!("remove of {name}: ended with {error:?}"));
        }
    }
    // A key of one byte cannot be put, so a row of the node's there (there
    // is none on a chain) is refused as any other of its rows.
    node_writes(&mut chain, &[0u8], b"a row of the node");
    let error = chain.run(script(&[0u8], None)).error_text();
    if error.as_deref() != Some(REFUSED) {
        failures.push(format!(
            "remove of a row at a key of one byte: ended with {error:?}"
        ));
    }

    // Every table: (number, whether a service's put and remove are refused
    // for the whole table). 1 status, 2 code, 3 codeByHash, 5 and 6 the
    // wasm configurations, 7 the configuration, 8 notify, 12 scheduled
    // snapshots and 24 the index threads' settings are written by services
    // (each put has its own check of the value). 25 and 26 are the node's.
    // The other numbers are tables of other databases or of none.
    let service_written = [1u16, 2, 3, 5, 6, 7, 8, 12, 24];
    for table in 0u16..=28 {
        // (not the key of a row the chain has: three more bytes)
        let mut key = table.to_be_bytes().to_vec();
        key.extend_from_slice(&[0, 0xEE, 0xEE, 0xEE]);
        node_writes(&mut chain, &key, b"a row of the node");
        let error = chain.run(script(&key, None)).error_text();
        let refused = !service_written.contains(&table);
        let now = stored(&chain, &key);
        let as_expected = if refused {
            error.as_deref() == Some(REFUSED) && now.is_some()
        } else {
            error.is_none() && now.is_none()
        };
        if !as_expected {
            failures.push(format!(
                "remove in table {table}: ended with {error:?}, the row is {}",
                if now.is_some() { "there" } else { "gone" }
            ));
        }
        // The put of a value no table's check accepts ends with the
        // table's own error where a service writes the table, and with
        // the refusal of the table where it does not.
        let error = chain.run(script(&key, Some(b"\xff"))).error_text();
        let put_refused = error.as_deref() == Some(REFUSED);
        // (notify takes any value)
        if put_refused != refused || (error.is_none() && table != 8) {
            failures.push(format!("put in table {table}: ended with {error:?}"));
        }
        if now.is_some() || error.is_none() {
            let bc = chain.block();
            bc.db.kv_remove_raw(DbId::Native, &key).unwrap();
            chain.finish(bc);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `serviceWrites` of doc/consensus/vectors/delta-attest-rules.json: what
/// a service's put and remove in the two tables of attesting delta sets end
/// with, and the row after. The outcomes are the file's, written by hand in
/// its model; this holds the node to them.
#[test]
fn a_services_writes_to_the_rows_of_attesting_are_as_the_vectors_say() {
    use psibase::DbId;
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/delta-attest-rules.json"
    ))
    .unwrap();
    let cases = vectors["serviceWrites"].as_array().unwrap();
    assert!(cases.len() >= 9);
    let mut chain = Chain::new("delta-attest-service-writes");
    chain.set_privileged(true);
    let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
    let bytes = |data: &mut Vec<u8>, b: &[u8]| {
        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        data.extend_from_slice(b);
    };
    let optional = |v: &serde_json::Value| v.as_str().map(unhex);
    let mut failures = Vec::new();
    let (mut refused, mut nothing) = (0, 0);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let key = unhex(case["key"].as_str().unwrap());
        let before = optional(&case["rowBefore"]);
        // The state before: the row as the node wrote it, or none
        let bc = chain.block();
        match &before {
            Some(row) => bc.db.kv_put_raw(DbId::Native, &key, row).unwrap(),
            None => bc.db.kv_remove_raw(DbId::Native, &key).unwrap(),
        }
        chain.finish(bc);
        // kvOpen native (2) for reading and writing, then the one call
        let mut data = MAGIC.to_vec();
        word(&mut data, 11);
        word(&mut data, 2);
        bytes(&mut data, &[]);
        word(&mut data, 3);
        match case["op"].as_str().unwrap() {
            "put" => {
                word(&mut data, 16);
                word(&mut data, 0);
                bytes(&mut data, &key);
                bytes(&mut data, &optional(&case["value"]).unwrap());
                word(&mut data, 0);
            }
            "remove" => {
                assert!(case["value"].is_null());
                word(&mut data, 17);
                word(&mut data, 0);
                bytes(&mut data, &key);
            }
            other => panic!("{other}"),
        }
        let error = chain.run(data).error_text();
        let after = chain.block().db.kv_get_raw(DbId::Native, &key).unwrap();
        let expected = match case["outcome"].as_str().unwrap() {
            "refused" => {
                refused += 1;
                Some(case["why"].as_str().unwrap().to_string())
            }
            "nothing" => {
                nothing += 1;
                assert!(case["why"].is_null());
                None
            }
            other => panic!("{other}"),
        };
        if error != expected {
            failures.push(format!(
                "{name}: ended with {error:?}, the file: {expected:?}"
            ));
        }
        if after != optional(&case["rowAfter"]) {
            failures.push(format!(
                "{name}: the row after is {:?}",
                after.map(|r| hex(&r))
            ));
        }
    }
    println!(
        "{} cases: {refused} refused, {nothing} that change nothing",
        cases.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// L4 of doc/consensus/header-v2.md, for a transaction: a claim that
/// names no service is refused whatever its proof, the empty one too. A
/// transaction's claim is checked by calling the service it names, and
/// there is none (doc/consensus/vectors/claim-without-service.json).
#[test]
fn a_transactions_claim_that_names_no_service_is_refused() {
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/claim-without-service.json"
    ))
    .unwrap();
    let chain = Chain::new("claim-without-service");
    let mut cases = 0;
    for case in vectors["cases"].as_array().unwrap() {
        if case["where"] != "a transaction's claim" {
            continue;
        }
        cases += 1;
        assert_eq!(case["outcome"], "refused");
        let transaction = Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                sender: conf(),
                service: conf(),
                ..Default::default()
            }],
            claims: vec![Claim::default()],
        };
        let trx = Rc::new(SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction).unwrap(),
            proofs: vec![unhex(case["proof"].as_str().unwrap())],
            subjectiveData: None,
        });
        let bc = chain.block();
        let (_trace, result) = bc.verify_proof(&trx, 0, None, &[0u8; 32]);
        assert!(result.is_err(), "a proof of {:?} was taken", case["proof"]);
    }
    assert_eq!(cases, 2);
}

/// A service that calls `getSequence` once.
const SEQUENCE_WAT: &str = r#"
(module
  (import "env" "getSequence" (func $getSequence (result i64)))
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (drop (call $getSequence))))
"#;

/// `getSequence` (gofractally/psibase#2580) by the kind of run: a
/// transaction and a trial run may call it, a query, a callback and proof
/// verification may not; and the call that would pass 2^24 - 1 for a
/// block fails.
#[test]
fn get_sequence_is_a_transactions_and_a_block_has_2_to_the_24() {
    use psinode_native::native_functions::MAX_SEQUENCE_COUNT;
    let mut chain = Chain::with("sequence", None, &wat::parse_str(SEQUENCE_WAT).unwrap())
        .unwrap_or_else(|e| panic!("genesis: {e}"));
    // (a verify service, so that it runs in proof verification at all;
    // in a transaction it may call like any other)
    chain.set_privileged(true);
    let run = |bc: &Rc<BlockContext>, mode: DbMode| -> Option<String> {
        let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), mode);
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        tc.exec_non_trx_action(
            0,
            Action {
                sender: conf(),
                service: conf(),
                method: MethodNumber::from("run"),
                rawData: Vec::new(),
            },
        )
        .err()
        .map(|e| e.what())
    };
    const REFUSED: &str = "getSequence can only be called by a transaction";
    let bc = chain.block();
    for (name, mode, expected) in [
        ("transaction", DbMode::transaction(), None),
        ("speculative", DbMode::speculative(), None),
        ("rpc", DbMode::rpc(), Some(REFUSED)),
        ("callback", DbMode::callback(), Some(REFUSED)),
        ("verify", DbMode::verify(), Some(REFUSED)),
    ] {
        assert_eq!(run(&bc, mode).as_deref(), expected, "{name}");
    }
    // Only the two calls that were answered counted
    assert_eq!(bc.sequence_count.get(), 2);
    // The last number of a block, and the call after it
    bc.sequence_count.set(MAX_SEQUENCE_COUNT);
    assert_eq!(run(&bc, DbMode::transaction()), None);
    assert_eq!(
        run(&bc, DbMode::transaction()).as_deref(),
        Some("getSequence: the block has no more sequence numbers")
    );
    // A new block counts from 0
    assert_eq!(chain.block().sequence_count.get(), 0);
}

/// A transaction has a share of a block's sequence numbers
/// (gofractally/psibase#2655): the call after its 1,024th fails that
/// transaction alone, the next transaction of the block is answered as
/// before, and a trial run counts as the real one does. So a block's
/// 2^24 numbers are not one transaction's to take: that takes
/// 2^24 / 1,024 = 16,384 transactions in one block.
#[test]
fn a_transaction_takes_no_more_than_its_share_of_sequence_numbers() {
    use psinode_native::native_functions::{MAX_SEQUENCE_COUNT, SEQUENCE_SHARE};
    assert_eq!(SEQUENCE_SHARE, 1024);
    assert_eq!((MAX_SEQUENCE_COUNT + 1) / SEQUENCE_SHARE, 16_384);
    // A service that calls `getSequence` as many times as it is built for.
    let looping = |times: u32| {
        wat::parse_str(format!(
            r#"(module
  (import "env" "getSequence" (func $getSequence (result i64)))
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (local $i i32)
    (local.set $i (i32.const {times}))
    (loop $l
      (drop (call $getSequence))
      (local.set $i (i32.sub (local.get $i) (i32.const 1)))
      (br_if $l (local.get $i)))))"#
        ))
        .unwrap()
    };
    const PAST: &str = "getSequence: this transaction has no more sequence numbers";
    for (times, mode, expected) in [
        (SEQUENCE_SHARE, DbMode::transaction(), None),
        (SEQUENCE_SHARE + 1, DbMode::transaction(), Some(PAST)),
        (SEQUENCE_SHARE, DbMode::speculative(), None),
        (SEQUENCE_SHARE + 1, DbMode::speculative(), Some(PAST)),
    ] {
        let mut chain = Chain::with("sequence", None, &looping(times))
            .unwrap_or_else(|e| panic!("genesis: {e}"));
        chain.set_privileged(true);
        let bc = chain.block();
        let run = || -> Option<String> {
            let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
            let _session = bc.db.start_write(chain.writer.clone()).unwrap();
            tc.exec_non_trx_action(
                0,
                Action {
                    sender: conf(),
                    service: conf(),
                    method: MethodNumber::from("run"),
                    rawData: Vec::new(),
                },
            )
            .err()
            .map(|e| e.what())
        };
        assert_eq!(run().as_deref(), expected, "{times} calls");
        // The next transaction of the block has a share of its own: it is
        // answered or refused as the first was, whatever the first took.
        let before = bc.sequence_count.get();
        assert_eq!(run().as_deref(), expected, "{times} calls, again");
        // (what a run took before it failed is put back by whoever runs
        // the transaction, `push_transaction`; here the count shows that
        // no run was answered more than its share)
        assert!(bc.sequence_count.get() - before <= SEQUENCE_SHARE);
        assert!(bc.sequence_count.get() <= 2 * SEQUENCE_SHARE);
    }
}

/// The time of a block (gofractally/psibase#2580, gofractally/psibase#2581):
/// later than its parent's, so no two blocks have the same second, which
/// is what `getSequence` numbers by, and at most 2^32 - 2 seconds since
/// 1970.
#[test]
fn a_blocks_time_is_later_than_its_parents_and_within_range() {
    let mut chain = Chain::new("block-time");
    // (a block's time is a whole number of seconds from 0, so the chain is
    // taken on until its head has a second before it: a time earlier than
    // the parent's has to be one a block can be given)
    while chain.block().current.borrow().header.time.ticks() < 3 {
        let bc = chain.block();
        chain.finish(bc);
    }
    // (a block without a time is one second after its parent)
    let next = chain.block().current.borrow().header.time;
    assert!(next.ticks() >= 3);
    let start_at = |time: psibase::BlockTime| -> Option<String> {
        let bc = BlockContext::new(
            &chain.system_context,
            chain.revision.clone(),
            chain.writer.clone(),
            true,
        )
        .unwrap();
        bc.start(Some(time), AccountNumber::default(), 0, 0)
            .err()
            .map(|e| e.what())
    };
    let start = |seconds_offset: i64| -> Option<String> {
        start_at(
            psibase::block_time_from_seconds(i64::from(next.ticks()) + seconds_offset).unwrap(),
        )
    };
    assert_eq!(start(0), None);
    assert_eq!(start(5), None);
    // In its parent's second, and before it
    assert_eq!(start(-1).as_deref(), Some("block is in the past"));
    assert_eq!(start(-2).as_deref(), Some("block is in the past"));
    // The last time a block can have is 2^32 - 2 seconds
    assert_eq!(
        start_at(psibase::BlockTime::from_ticks(u32::MAX)).as_deref(),
        Some("a block's time must be within 1970 to 2106")
    );
    assert_eq!(start_at(psibase::BlockTime::from_ticks(u32::MAX - 1)), None);
}

/// WHAT THE TESTS OF A CALL IN THE CALLBACK MODE ON A NODE THAT APPLIES A
/// BLOCK SHARE (gofractally/psibase#3326): one chain, nodes on it, and the
/// code a node may run in place of the chain's.
///
/// The chain's services. `transact` reads the transaction it is handed.
/// For one that holds the marker `CALL` it calls `cb` in the callback mode
/// (the value 2 of `call`'s flags) and keeps what it was answered: two
/// host calls after the call. For one that holds `GOTO` and an account it
/// calls that account with no flag, and where it is told of an abort
/// there it aborts in its turn with the bytes it was given. `cb` returns
/// "ok". `aborts` aborts with "no" and `denies` with "theirs", whoever
/// calls them. `goeson` and `traps` call `cb` in the callback mode
/// themselves, and then: `goeson` calls `denies`, is told of its abort,
/// and goes on; `traps` traps.
mod callback_mode {
    use super::*;
    use psibase::{Block, Checksum256, DbId, Tapos};
    pub use psinode_native::error::Cause;

    pub fn account(name: &str) -> AccountNumber {
        name.parse().unwrap()
    }

    const CALL_IMPORT: &str = r#"(import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))"#;

    fn transact() -> Vec<u8> {
        wat::parse_str(format!(
            r#"(module
  {CALL_IMPORT}
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "answer")
  ;; (the transaction is placed at 1024 for processTransaction)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  ;; Where these four bytes are in the transaction, or 0
  (func $find (param $p i32) (param $end i32) (param $marker i32) (result i32)
    (loop $scan
      (if (i32.gt_u (i32.add (local.get $p) (i32.const 4)) (local.get $end))
        (then (return (i32.const 0))))
      (if (i32.eq (i32.load align=1 (local.get $p)) (local.get $marker))
        (then (return (local.get $p))))
      (local.set $p (i32.add (local.get $p) (i32.const 1)))
      (br $scan))
    (unreachable))
  (func (export "processTransaction") (param $at i32) (param $size i32)
    (local $end i32) (local $p i32) (local $told i64)
    (local.set $end (i32.add (local.get $at) (local.get $size)))
    ;; CALL: `call`'s result (8 bytes) and the first 8 bytes of its
    ;; destination go under the key `answer` of the `service` database
    (if (call $find (local.get $at) (local.get $end) (i32.const 0x4c4c4143))
      (then
        (i64.store (i32.const 512)
          (call $call (i64.const {transact}) (i64.const {cb}) (i64.const 0)
            (i32.const 0) (i32.const 0) (i64.const 2) (i32.const 520) (i32.const 8)))
        (drop (call $kvPut
          (call $kvOpen (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 3))
          (i32.const 16) (i32.const 6) (i32.const 512) (i32.const 16) (i32.const 0)))
        (return)))
    ;; GOTO, then the 8 bytes of an account
    (local.set $p (call $find (local.get $at) (local.get $end) (i32.const 0x4f544f47)))
    (if (i32.eqz (local.get $p)) (then (return)))
    (local.set $told
      (call $call (i64.const {transact})
        (i64.load align=1 (i32.add (local.get $p) (i32.const 4)))
        (i64.const 0) (i32.const 0) (i32.const 0) (i64.const 0)
        (i32.const 2048) (i32.const 64)))
    ;; -size - 1: the bytes of the abort are at the destination
    (if (i64.lt_s (local.get $told) (i64.const 0))
      (then (call $abort (i32.const 2048)
        (i32.wrap_i64 (i64.sub (i64.const -1) (local.get $told))))))))"#,
            transact = psibase::TRANSACTION_SERVICE.value as i64,
            cb = account("cb").value as i64
        ))
        .unwrap()
    }

    /// Code that says `text` and nothing else: with the import
    /// `abortMessage` it aborts with it, with `setRetval` it returns it.
    pub fn says(import: &str, text: &str) -> Vec<u8> {
        wat::parse_str(format!(
            r#"(module
  (import "env" "{import}" (func $say (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "{text}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $say (i32.const 0) (i32.const {}))))"#,
            text.len()
        ))
        .unwrap()
    }

    /// Code that calls `callee`, as itself and with this value of `flags`,
    /// and then does `then`. What `call` returned is in `$told`, and the
    /// bytes it was given are at address 64.
    fn calls(callee: &str, flags: u64, then: &str) -> Vec<u8> {
        wat::parse_str(format!(
            r#"(module
  {CALL_IMPORT}
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64) (param $service i64) (param i64 i32 i32)
    (local $told i64)
    (local.set $told
      (call $call (local.get $service) (i64.const {callee}) (i64.const 0)
        (i32.const 0) (i32.const 0) (i64.const {flags}) (i32.const 64) (i32.const 16)))
    {then}))"#,
            callee = account(callee).value as i64
        ))
        .unwrap()
    }

    /// What a node runs in place of the chain's `cb`: code that calls the
    /// chain's `aborts`, is told of its abort, and aborts in its turn with
    /// the bytes it was given (-size - 1: they are at the destination).
    pub fn told_and_aborts() -> Vec<u8> {
        calls(
            "aborts",
            0,
            "(call $abort (i32.const 64) \
             (i32.wrap_i64 (i64.sub (i64.const -1) (local.get $told))))",
        )
    }

    /// The same, but told of the abort it returns: it goes on.
    pub fn told_and_returns() -> Vec<u8> {
        calls("aborts", 0, "")
    }

    pub fn signed(transaction: &Transaction) -> SignedTransaction {
        SignedTransaction {
            transaction: psio::pssz::Nested::new(transaction).unwrap(),
            proofs: Vec::new(),
            subjectiveData: None,
        }
    }

    /// A transaction of the chain after its first block, with these bytes
    /// for `transact` to read: `CALL`, or [`goto`] an account.
    pub fn transaction(data: &[u8]) -> Transaction {
        Transaction {
            tapos: Tapos {
                refBlockSuffix: 1,
                ..Default::default()
            },
            actions: vec![Action {
                sender: conf(),
                service: conf(),
                rawData: data.to_vec(),
                ..Default::default()
            }],
            claims: Vec::new(),
        }
    }

    pub fn goto(callee: &str) -> Vec<u8> {
        [b"GOTO".as_slice(), &account(callee).value.to_le_bytes()].concat()
    }

    fn genesis() -> SignedTransaction {
        let service = |name: &str, flags: u64, code: Vec<u8>| GenesisService {
            service: account(name),
            flags,
            vmType: 0,
            vmVersion: 1,
            code,
        };
        let then_told_and_goes_on = format!(
            "(drop (call $call (local.get $service) (i64.const {}) (i64.const 0) \
             (i32.const 0) (i32.const 0) (i64.const 0) (i32.const 64) (i32.const 16))) \
             (call $setRetval (i32.const 0) (i32.const 1))",
            account("denies").value as i64
        );
        signed(&Transaction {
            tapos: Default::default(),
            actions: vec![Action {
                rawData: psio::to_pssz(&GenesisActionData {
                    debug: None,
                    memo: String::new(),
                    services: vec![
                        GenesisService {
                            service: psibase::TRANSACTION_SERVICE,
                            flags: CodeRow::IS_PRIVILEGED,
                            vmType: 0,
                            vmVersion: 1,
                            code: transact(),
                        },
                        service("cb", CodeRow::ALLOW_CALLBACK_MODE, says("setRetval", "ok")),
                        service("aborts", 0, says("abortMessage", "no")),
                        service("denies", 0, says("abortMessage", "theirs")),
                        service("goeson", 0, calls("cb", 2, &then_told_and_goes_on)),
                        service("traps", 0, calls("cb", 2, "(unreachable)")),
                    ],
                }),
                ..Default::default()
            }],
            claims: Vec::new(),
        })
    }

    pub struct Node {
        _scratch: Scratch,
        system_context: Rc<SystemContext>,
        writer: WriterPtr,
        revision: ConstRevisionPtr,
        /// The traces of the transactions of the last block this node
        /// applied, or began to apply
        pub traces: Vec<TransactionTrace>,
    }

    impl Node {
        fn new(name: &str) -> Node {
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
            Node {
                _scratch: scratch,
                system_context,
                writer,
                revision,
                traces: Vec::new(),
            }
        }
        fn context(&self, producing: bool) -> Rc<BlockContext> {
            BlockContext::new(
                &self.system_context,
                self.revision.clone(),
                self.writer.clone(),
                producing,
            )
            .unwrap()
        }
        /// This node runs `module` in place of the chain's code of
        /// `account` wherever a node may run its own (a call in the
        /// callback mode): a node-local service that stands for a
        /// chain's, as the node's own packages are stored.
        fn runs_its_own(&self, account: AccountNumber, module: &[u8]) {
            let hash = psibase::sha256(module);
            let row = CodeRow {
                codeNum: account,
                flags: CodeRow::IS_REPLACEMENT,
                codeHash: hash,
                vmType: 0,
                vmVersion: 0,
            };
            let by_hash = psibase::CodeByHashRow {
                codeHash: hash,
                vmType: 0,
                vmVersion: 0,
                code: module.to_vec(),
            };
            let shared = &self.system_context.shared_database;
            shared
                .kv_put_subjective(
                    &self.writer,
                    DbId::NativeSubjective,
                    &psio::to_key(&row.key()),
                    &psio::to_pssz(&row),
                )
                .unwrap();
            shared
                .kv_put_subjective(
                    &self.writer,
                    DbId::NativeSubjective,
                    &psio::to_key(&by_hash.key()),
                    &psio::to_pssz(&by_hash),
                )
                .unwrap();
        }
        /// Produces a block of these transactions, or says why the first
        /// that was refused was refused.
        pub fn produce(
            &mut self,
            transactions: Vec<SignedTransaction>,
            undo: bool,
        ) -> Result<(Block, Checksum256), String> {
            let bc = self.context(true);
            bc.start(None, AccountNumber::default(), 0, 0).unwrap();
            for transaction in transactions {
                let (_trace, result) = bc.push_transaction(transaction, undo, true);
                result.map_err(|e| e.what())?;
            }
            let (revision, id) = bc
                .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
                .unwrap();
            self.revision = revision;
            let block = bc.current.borrow().clone();
            Ok((block, id))
        }
        /// Applies a block another node produced: its id here.
        pub fn apply(&mut self, block: &Block) -> Result<Checksum256, String> {
            let bc = self.context(false);
            bc.make_state_delta(block.header.previousDelta)
                .map_err(|e| e.what())?;
            bc.start_block(block.clone()).map_err(|e| e.what())?;
            let executed = bc.exec_all_in_block();
            self.traces = bc.transaction_traces.borrow().clone();
            executed.map_err(|e| e.what())?;
            let (revision, id) = bc
                .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
                .map_err(|e| e.what())?;
            self.revision = revision;
            Ok(id)
        }
        /// What this node refuses a block with that no node could have
        /// produced: `like`, a block this node could apply, with
        /// `transaction` for its transactions and these answers recorded
        /// for it. The text, and the cause in the transaction's trace.
        /// Nothing of the block is kept.
        pub fn refuses(
            &mut self,
            like: &Block,
            transaction: &Transaction,
            recorded: &[&[u8]],
        ) -> Result<(), (String, Option<u8>)> {
            let mut block = like.clone();
            block.transactions = vec![psio::pssz::Nested::new(transaction).unwrap()];
            block.subjectiveData = vec![recorded.iter().map(|answer| answer.to_vec()).collect()];
            block.proofs = block.proofs.map(|_| vec![Vec::new()]);
            let bc = self.context(false);
            bc.make_state_delta(block.header.previousDelta).unwrap();
            bc.start_block(block).unwrap();
            let executed = bc.exec_all_in_block();
            self.traces = bc.transaction_traces.borrow().clone();
            let cause = self.traces.last().and_then(|trace| trace.cause);
            executed.map_err(|e| (e.what(), cause))
        }
        /// The row the chain's `transact` keeps, as this node's head has it
        pub fn answer(&self) -> Option<Vec<u8>> {
            let database = psinode_native::db::Database::new(
                self.system_context.shared_database.clone(),
                self.revision.clone(),
            );
            let _reading = database.start_read().unwrap();
            database
                .kv_get_raw(DbId::Service, b"answer")
                .unwrap()
                .map(|row| row.to_vec())
        }
        /// The error the trace of the last block's first transaction has
        /// at the first call its first action made: for a transaction
        /// with `CALL`, at the call in the callback mode.
        pub fn error_at_the_call(&self) -> Option<String> {
            self.traces[0].action_traces[0]
                .inner_traces
                .iter()
                .find_map(|inner| match &inner.inner {
                    psibase::InnerTraceEnum::ActionTrace(trace) => Some(trace.error_text()),
                    _ => None,
                })
                .expect("the action made a call")
        }
    }

    /// The chain: its first block, and the node that produced it.
    pub struct CallbackChain {
        name: String,
        pub producer: Node,
        first: Block,
        first_id: Checksum256,
    }

    impl CallbackChain {
        pub fn new(name: &str) -> CallbackChain {
            let mut producer = Node::new(&format!("{name}-producer"));
            let (first, first_id) = producer.produce(vec![genesis()], false).unwrap();
            CallbackChain {
                name: name.to_string(),
                producer,
                first,
                first_id,
            }
        }
        /// One more node, which has applied the first block. `own`: what
        /// it runs in place of the chain's `cb`.
        pub fn node(&self, name: &str, own: Option<&[u8]>) -> Node {
            let mut node = Node::new(&format!("{}-{name}", self.name));
            assert_eq!(node.apply(&self.first), Ok(self.first_id));
            if let Some(own) = own {
                node.runs_its_own(account("cb"), own);
            }
            node
        }
    }

    /// What `transact` keeps of a call that was answered "ok": the size 2,
    /// and the bytes in a destination of 8.
    pub fn told_ok() -> Option<Vec<u8>> {
        Some([2i64.to_le_bytes().to_vec(), b"ok\0\0\0\0\0\0".to_vec()].concat())
    }
}

/// A NODE THAT APPLIES A BLOCK DROPS THE FAILURE OF A CALL IN THE CALLBACK
/// MODE, WHATEVER THE FAILURE WAS. What a service does in the callback mode
/// is a node's own business: a node may run code of its own in place of
/// the chain's there, and what the call answers a transaction is what the
/// block recorded. So the node that produced the block ran the call, it
/// returned, and the transaction is in the block; a node that applies the
/// block runs the call for itself, and where it fails there the failure is
/// dropped and the transaction goes on with the recorded answer.
///
/// Here the call fails on the applying node in two ways. The service
/// called aborts: dropped, and the node agrees with the block. The service
/// called is told of the abort of a service IT called, and aborts in its
/// turn: that has to be dropped the same way. (As the node was, the second
/// left the transaction aborting on that node, which then refused a block
/// the producer had made: gofractally/psibase#3326.)
#[test]
fn a_node_that_applies_a_block_drops_a_callbacks_failure_that_began_in_its_callee() {
    use callback_mode::*;
    // What a node runs in place of the chain's `cb`. One aborts with
    // "mine". The other calls the chain's `aborts`, is told of its abort,
    // and aborts in its turn with the bytes it was given.
    let aborts_itself = says("abortMessage", "mine");
    let told_and_aborts = told_and_aborts();
    // A transaction for which `transact` makes the call
    let calling = signed(&transaction(b"CALL"));

    // Four nodes on one chain. Two run the chain's `cb`; the two others
    // run code of their own in its place.
    let mut chain = CallbackChain::new("callback-abort");
    let mut plain = chain.node("plain", None);
    let mut direct = chain.node("direct", Some(&aborts_itself));
    let mut nested = chain.node("nested", Some(&told_and_aborts));

    // THE NODE THAT PRODUCES runs the chain's `cb`: the call returns "ok",
    // the transaction is in the block, and the block records the answer.
    let (block, id_here) = chain.producer.produce(vec![calling.clone()], true).unwrap();
    assert_eq!(block.transactions.len(), 1);
    assert_eq!(block.subjectiveData, vec![vec![b"ok".to_vec()]]);
    assert_eq!(chain.producer.answer(), told_ok());
    // A node that applies it and runs the chain's `cb` too agrees
    assert_eq!(plain.apply(&block), Ok(id_here));
    assert_eq!(plain.answer(), told_ok());

    // WHERE A NODE THAT RUNS SUCH CODE OF ITS OWN PRODUCES, the failure is
    // not dropped: the caller of the call is told of the abort as of any
    // callee's, so the transaction fails on that node and is in no block
    // of its making. With either code.
    for (name, own) in [
        ("produces-1", &aborts_itself),
        ("produces-2", &told_and_aborts),
    ] {
        let mut node = chain.node(name, Some(own));
        let refused = node.produce(vec![calling.clone()], true).err();
        assert!(
            refused.as_deref().is_some_and(
                |text| text.starts_with("a service went on after it was told of an abort")
            ),
            "{refused:?}"
        );
    }

    // A NODE WHOSE OWN `cb` ABORTS. The failure is dropped: the
    // transaction is answered what the block recorded, and the node
    // agrees with the block. THAT THE NODE RAN ITS OWN CODE FOR THE CALL,
    // AND THAT THE RUN FAILED, is in the node's own trace: the error at
    // the call is that code's abort, beside the recorded answer. (A node
    // that did not run the call at all would agree with the block too.)
    assert_eq!(direct.apply(&block), Ok(id_here));
    assert_eq!(direct.answer(), told_ok());
    assert_eq!(direct.error_at_the_call().as_deref(), Some("mine"));

    // A NODE WHOSE OWN `cb` IS TOLD OF AN ABORT AND ABORTS IN ITS TURN.
    // The same: the failure of the call is this node's own business. The
    // error at the call is "no": the node's code aborted with the bytes
    // it was told, which are those of the abort of the chain's `aborts`.
    assert_eq!(nested.apply(&block), Ok(id_here));
    assert_eq!(nested.answer(), told_ok());
    assert_eq!(nested.error_at_the_call().as_deref(), Some("no"));
}

/// THE SAME WHERE THE SERVICE CALLED IS TOLD OF AN ABORT AND RETURNS. A
/// service that was told of an abort and goes on has failed, by the node's
/// rule; in the callback mode on a node that applies a block that failure
/// is dropped as every other is. The node's own trace shows it at the
/// call, beside the answer the block recorded.
#[test]
fn a_callback_that_was_told_of_an_abort_and_returned_is_dropped_as_one_that_failed() {
    use callback_mode::*;
    let mut chain = CallbackChain::new("callback-returns");
    let mut plain = chain.node("plain", None);
    let mut returns = chain.node("returns", Some(&told_and_returns()));
    let (block, id_here) = chain
        .producer
        .produce(vec![signed(&transaction(b"CALL"))], true)
        .unwrap();

    assert_eq!(plain.apply(&block), Ok(id_here));
    assert_eq!(plain.error_at_the_call(), None);

    assert_eq!(returns.apply(&block), Ok(id_here));
    assert_eq!(returns.answer(), told_ok());
    assert_eq!(
        returns.error_at_the_call().as_deref(),
        Some("a service went on after it was told of an abort: no")
    );
}

/// AN ABORT THAT IS THE TRANSACTION'S OWN STILL ENDS IT, after a failure
/// of a call in the callback mode that the node dropped. The chain's
/// `goeson` makes the call in the callback mode, then calls `denies`, is
/// told of its abort ("theirs"), and goes on. No node takes that
/// transaction: not one that produces, and not one that applies a block
/// with it, whatever the node ran for the call before and however that
/// failed. And the abort that is named is the transaction's own, not one
/// that was dropped with the call.
#[test]
fn an_abort_of_the_transactions_own_still_ends_it_after_a_dropped_callback_failure() {
    use callback_mode::*;
    const WENT_ON: &str = "a service went on after it was told of an abort: theirs";
    let told_and_goes_on = transaction(&goto("goeson"));
    let mut chain = CallbackChain::new("callback-then-told");
    let own: [(&str, Option<Vec<u8>>); 4] = [
        ("plain", None),
        ("direct", Some(says("abortMessage", "mine"))),
        ("nested", Some(told_and_aborts())),
        ("returns", Some(told_and_returns())),
    ];
    let mut nodes: Vec<Node> = own
        .iter()
        .map(|(name, own)| chain.node(name, own.as_deref()))
        .collect();

    // The node that produces refuses the transaction
    assert_eq!(
        chain
            .producer
            .produce(vec![signed(&told_and_goes_on)], true)
            .err()
            .as_deref(),
        Some(WENT_ON)
    );
    // A block the chain can have next, for its header
    let (like, _) = chain
        .producer
        .produce(vec![signed(&transaction(b"CALL"))], true)
        .unwrap();
    // Every node that applies a block with it refuses the block, for the
    // same reason
    for ((name, _), node) in own.iter().zip(&mut nodes) {
        assert_eq!(
            node.refuses(&like, &told_and_goes_on, &[b"ok"]),
            Err((WENT_ON.to_string(), Some(Cause::Refused as u8))),
            "{name}"
        );
    }
}

/// NOTHING OF A DROPPED FAILURE IS TOLD TO THE TRANSACTION LATER. Where a
/// node's own code aborted in the callback mode and the failure was
/// dropped, what the node raises afterwards is the node's failure still: a
/// trap of the transaction's own code is a trap, and its caller is not
/// told of an abort, with the bytes of the dropped one, to run on with. The
/// chain's `traps` makes the call in the callback mode and traps; and a
/// block that records no answer for the call is refused for that.
#[test]
fn a_trap_after_a_dropped_callback_abort_is_a_trap_and_no_abort() {
    use callback_mode::*;
    const TRAP: &str = "wasm trap: wasm `unreachable` instruction executed";
    const NO_ANSWER: &str = "missing subjective data";
    let then_traps = transaction(&goto("traps"));
    let calling = transaction(b"CALL");
    let mut chain = CallbackChain::new("callback-then-trap");
    let own: [(&str, Option<Vec<u8>>); 3] = [
        ("plain", None),
        ("direct", Some(says("abortMessage", "mine"))),
        ("nested", Some(told_and_aborts())),
    ];
    let mut nodes: Vec<Node> = own
        .iter()
        .map(|(name, own)| chain.node(name, own.as_deref()))
        .collect();

    assert_eq!(
        chain
            .producer
            .produce(vec![signed(&then_traps)], true)
            .err()
            .as_deref(),
        Some(TRAP)
    );
    let (like, _) = chain
        .producer
        .produce(vec![signed(&calling)], true)
        .unwrap();
    for ((name, _), node) in own.iter().zip(&mut nodes) {
        // The trap of the transaction's own code, after the call
        assert_eq!(
            node.refuses(&like, &then_traps, &[b"ok"]),
            Err((TRAP.to_string(), Some(Cause::Trap as u8))),
            "{name}"
        );
        // No answer recorded for the call: the node's refusal, raised
        // where the call would be answered
        assert_eq!(
            node.refuses(&like, &calling, &[]),
            Err((NO_ANSWER.to_string(), Some(Cause::Node as u8))),
            "{name}"
        );
    }
}
