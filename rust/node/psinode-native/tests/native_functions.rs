//! The native functions, table-driven and differential (plan T09): every
//! case is a script of native calls run by the conformance service
//! (`rust/node/psinode-replay/conformance`), and what it must return, or the
//! error it must end with, is **what the C++ `psinode` answered** for the
//! same script (`tests/data/conformance-cases.json`, extracted from a
//! capture by `conformance/extract_cases.py`; `NOTES.md` says how to remake
//! it).
//!
//! The C++ node ran each script inside a transaction of a real chain. Here
//! there is no chain: a genesis block with a `transact` that does nothing
//! (it has to exist: it is the service a chain starts with) and the
//! conformance service, and each script is a root action in `transaction`
//! mode on a producing block context, which is how the C++ node first runs
//! a transaction it is given. A case whose answer depends on the chain
//! around it is named in `CHAIN_DEPENDENT` with the reason and is only
//! required to run to the same kind of end.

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

const CONFORMANCE_WASM: &[u8] =
    include_bytes!("../../psinode-replay/conformance/native-conformance.wasm");
const CASES: &str = include_str!("data/conformance-cases.json");

/// A `transact` that accepts every call and does nothing.
const TRANSACT_WAT: &str = r#"
(module
  (memory 1)
  (func (export "start") (param i64))
  (func (export "called") (param i64 i64)))
"#;

/// Cases whose answer depends on the chain the C++ node ran them in.
const CHAIN_DEPENDENT: &[(&str, &str)] = &[
    (
        "native: read",
        "returns the sizes of the chain's status and configuration rows",
    ),
    (
        "call: run mode rpc",
        "a block was applied: the callee's result came from the block; here the callee runs",
    ),
    (
        "call: run mode callback",
        "as above",
    ),
];

struct Chain {
    _scratch: Scratch,
    system_context: Rc<SystemContext>,
    writer: WriterPtr,
    revision: ConstRevisionPtr,
}

fn conf() -> AccountNumber {
    "conformcap".parse().unwrap()
}

impl Chain {
    fn new(name: &str) -> Chain {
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
            revision,
        };
        chain.genesis();
        chain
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

    fn genesis(&mut self) {
        let transact = wat::parse_str(TRANSACT_WAT).unwrap();
        let service = |name: AccountNumber, flags: u64, code: &[u8]| GenesisService {
            service: name,
            flags,
            vmType: 0,
            vmVersion: 1,
            code: code.to_vec(),
        };
        let data = GenesisActionData {
            memo: String::new(),
            services: vec![
                service(psibase::TRANSACTION_SERVICE, CodeRow::IS_PRIVILEGED, &transact),
                // It calls itself in both run modes (gofractally/psibase#2416)
                service(
                    conf(),
                    CodeRow::ALLOW_SUBJECTIVE_MODE | CodeRow::ALLOW_CALLBACK_MODE,
                    CONFORMANCE_WASM,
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
        result.unwrap_or_else(|e| panic!("genesis: {e}\n{trace}"));
        self.finish(bc);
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
        match result {
            Ok(()) => session.commit().unwrap(),
            Err(e) => {
                tc.set_failed();
                trace.error = Some(e.what().into());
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

fn console(trace: &TransactionTrace) -> String {
    let mut out = String::new();
    for inner in &trace.action_traces[0].inner_traces {
        if let psibase::InnerTraceEnum::ConsoleTrace(c) = &inner.inner {
            out.push_str(&String::from_utf8_lossy(&c.console.0));
        }
    }
    out
}

/// Every case the C++ node answered, in the order it was asked: the error
/// (which check fires first, with its text) and the return value (what each
/// call returned and put in the result and key buffers) are the C++ node's.
#[test]
fn every_case_ends_as_in_the_cpp_node() {
    let cases: serde_json::Value = serde_json::from_str(CASES).unwrap();
    let cases = cases.as_array().unwrap();
    assert!(cases.len() >= 100, "{} cases", cases.len());
    let mut chain = Chain::new("conformance");
    let mut privileged = false;
    let (mut equal, mut errors, mut dependent) = (0, 0, 0);
    let mut failures = Vec::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        if case["privileged"].as_bool().unwrap() != privileged {
            privileged = !privileged;
            chain.set_privileged(privileged);
        }
        let trace = chain.run(unhex(case["data"].as_str().unwrap()));
        let cpp_error = case["error"].as_str().map(str::to_string);
        let here_error = trace.error_text();
        let here_retval = hex(&trace.action_traces[0].raw_retval);
        let cpp_retval = case["retval"].as_str().unwrap().to_uppercase();
        if let Some((_, _why)) = CHAIN_DEPENDENT.iter().find(|(n, _)| *n == name) {
            dependent += 1;
            if cpp_error.is_some() != here_error.is_some() {
                failures.push(format!(
                    "{name}: C++ ended with {cpp_error:?}, here with {here_error:?}"
                ));
            }
            continue;
        }
        if cpp_error != here_error {
            failures.push(format!(
                "{name}: error: C++ {cpp_error:?} / here {here_error:?}"
            ));
            continue;
        }
        if cpp_error.is_some() {
            errors += 1;
        }
        // The return value of an action that failed is what it had set
        // before it failed.
        if cpp_retval != here_retval {
            failures.push(format!(
                "{name}: return value: C++ {cpp_retval} / here {here_retval}"
            ));
            continue;
        }
        if case["console"].as_str().unwrap() != console(&trace) {
            failures.push(format!(
                "{name}: console: C++ {:?} / here {:?}",
                case["console"],
                console(&trace)
            ));
            continue;
        }
        equal += 1;
    }
    println!(
        "{} cases: {equal} equal to the C++ node's answer ({errors} of them errors), {dependent} chain-dependent",
        cases.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(equal + dependent, cases.len());
}

/// What the C++ answers do not cover, because a chain service cannot reach
/// it: the checks behind `isLocal`, and the modes other than `transaction`.
#[test]
fn modes_and_local_checks() {
    let mut chain = Chain::new("modes");
    chain.set_privileged(true);
    let script = |ops: &[(u32, Vec<Arg>)]| {
        let mut data = b"PSICONF\x01".to_vec();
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
        ("verify: native", DbMode::verify(), open(2, 1), Some("service 'conformcap' aborted with message: service may not open databases")),
        ("verify: service", DbMode::verify(), open(0, 1), Some("service 'conformcap' aborted with message: service may not open databases")),
        ("verify: clockTimeGet", DbMode::verify(), script(&[(5, vec![U32(0)])]), Some("clockGetTime cannot be called in a deterministic context")),
        ("verify: emitEvent", DbMode::verify(), script(&[(29, vec![U32(0), Bytes(vec![1])])]), Some("events can only be emitted by a transaction")),
        ("rpc: read service", DbMode::rpc(), open(0, 1), None),
        ("rpc: write service", DbMode::rpc(), open(0, 2), Some("database cannot be written in subjective context")),
        ("callback: write native", DbMode::callback(), open(2, 3), Some("database cannot be written in subjective context")),
        ("speculative: write service", DbMode::speculative(), open(0, 3), None),
        ("rpc: read writeOnly", DbMode::rpc(), open(1, 1), None),
        ("rpc: write writeOnly", DbMode::rpc(), open(1, 2), Some("database cannot be written in async context")),
        ("callback: write writeOnly", DbMode::callback(), open(1, 3), None),
        ("rpc: read blockLog", DbMode::rpc(), open(3, 1), None),
        ("rpc: subjective, not local", DbMode::rpc(), open(64, 1), Some("service may not open this db")),
        ("callback: nativeSession, not local", DbMode::callback(), open(67, 3), Some("service may not open this db")),
        ("rpc: prevAuthServices", DbMode::rpc(), open(5, 1), Some("service may not read this db, or must use another intrinsic")),
        // blockProof and the node's records (LIGHT-RECORDS.md): read
        // where the block log is read, written by no service. Not the
        // C++ node's answer for blockProof, which refuses it.
        ("rpc: read blockProof", DbMode::rpc(), open(4, 1), None),
        ("callback: read blockProof", DbMode::callback(), open(4, 1), None),
        ("rpc: read blockConfirm", DbMode::rpc(), open(96, 1), None),
        ("rpc: read producerChange", DbMode::rpc(), open(97, 1), None),
        ("rpc: read firstBlock", DbMode::rpc(), open(98, 1), None),
        ("callback: read producerChange", DbMode::callback(), open(97, 1), None),
        ("rpc: read deltaReveal", DbMode::rpc(), open(99, 1), None),
        ("transaction: read deltaReveal", DbMode::transaction(), open(99, 1), Some("service may not read this db, or must use another intrinsic")),
        ("callback: write deltaReveal", DbMode::callback(), open(99, 3), Some("database is written by the node only")),
        ("rpc: no database 100", DbMode::rpc(), open(100, 1), Some("service may not read this db, or must use another intrinsic")),
        ("transaction: read blockProof", DbMode::transaction(), open(4, 1), Some("service may not read this db, or must use another intrinsic")),
        ("transaction: read blockConfirm", DbMode::transaction(), open(96, 1), Some("service may not read this db, or must use another intrinsic")),
        ("speculative: read producerChange", DbMode::speculative(), open(97, 1), Some("service may not read this db, or must use another intrinsic")),
        ("speculative: read firstBlock", DbMode::speculative(), open(98, 1), Some("service may not read this db, or must use another intrinsic")),
        ("rpc: write blockProof", DbMode::rpc(), open(4, 2), Some("database is written by the node only")),
        ("callback: write blockConfirm", DbMode::callback(), open(96, 3), Some("database is written by the node only")),
        ("transaction: write producerChange", DbMode::transaction(), open(97, 2), Some("database is written by the node only")),
        ("speculative: write firstBlock", DbMode::speculative(), open(98, 3), Some("database is written by the node only")),
        ("rpc: clockTimeGet", DbMode::rpc(), script(&[(5, vec![U32(0)]), (5, vec![U32(1)]), (5, vec![U32(2)]), (5, vec![U32(9)])]), None),
        ("rpc: getRandom", DbMode::rpc(), script(&[(6, vec![U32(16)])]), None),
        ("rpc: socketOpen, not local", DbMode::rpc(), script(&[(25, vec![Bytes(vec![])])]), Some("Service is not allowed to open sockets")),
        ("rpc: socketSend, not local", DbMode::rpc(), script(&[(26, vec![U32(3), Bytes(vec![1]), U32(0)])]), Some("Service is not allowed to write to socket")),
        ("rpc: readFile, not local", DbMode::rpc(), script(&[(28, vec![Bytes(b"/x".to_vec())])]), Some("Service is not allowed to read files")),
        ("rpc: emitEvent", DbMode::rpc(), script(&[(29, vec![U32(0), Bytes(vec![1])])]), Some("events can only be emitted by a transaction")),
        ("speculative: emitEvent", DbMode::speculative(), script(&[(29, vec![U32(0), Bytes(vec![1])])]), None),
        ("rpc: run mode call", DbMode::rpc(), script(&[(9, vec![Bytes(psio::to_pssz(&Action { sender: conf(), service: conf(), ..Default::default() })), U32(1), U32(0)])]), Some("Can only change run mode in a transaction")),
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

const STORAGE_BILLING: &str = include_str!("../../../../doc/consensus/vectors/storage-billing.json");

/// Storage billing (gofractally/psibase#2437, #2509): the sequences of
/// doc/consensus/vectors/storage-billing.json, each run as one execution of
/// the conformance service, end with the counters the vectors give.
#[test]
fn storage_usage_is_as_the_vectors_say() {
    fn script(prefix: &[u8], ops: &serde_json::Value) -> Vec<u8> {
        let mut data = b"PSICONF\x01".to_vec();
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
        bc.db.kv_put_raw(psibase::ConfigRow::DB, &key, &old).unwrap();
        chain.finish(bc);
    }
    {
        let bc = chain.block();
        assert_eq!(bc.db.kv_get_raw(psibase::ConfigRow::DB, &key).unwrap(), Some(old.clone()));
        let row: psibase::ConfigRow =
            bc.db.kv_get_or_default(psibase::ConfigRow::DB, &psibase::config_key()).unwrap();
        assert_eq!(
            row,
            psibase::ConfigRow { maxCallDepth: Some(8), ..Default::default() }
        );
    }
    // One new row of the service database, key of 16 bytes and value of
    // 25: counted by the curve (41 -> 59), not 64 + max(41, 32).
    let mut data = b"PSICONF\x01".to_vec();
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
        let mut data = b"PSICONF\x01".to_vec();
        word(&mut data, 11);
        word(&mut data, 2);
        bytes(&mut data, &[]);
        word(&mut data, 3);
        word(&mut data, if value.is_some() { 16 } else { 17 });
        word(&mut data, 0);
        bytes(&mut data, key);
        if let Some(value) = value {
            bytes(&mut data, value);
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
    let commit_row = psibase::DeltaCommitRow { producer, through: 7, commit: [9u8; 32].into() };
    let commit_key = psio::to_key(&psibase::delta_commit_key(7, producer));
    let attest_row = psibase::DeltaAttestRow {
        changes: vec![psibase::ProducerChangeBlocks { first: 2, last: 2 }],
        ..Default::default()
    };
    let attest_key = psio::to_key(&psibase::delta_attest_key());
    let rows = [
        ("the commit row", commit_key.clone(), psio::to_pssz(&commit_row)),
        ("the attest row", attest_key.clone(), psio::to_pssz(&attest_row)),
    ];
    let mut failures = Vec::new();
    for (name, key, value) in &rows {
        node_writes(&mut chain, key, value);
        let error = chain.run(script(key, None)).error_text();
        if error.as_deref() != Some(REFUSED) || stored(&chain, key).as_ref() != Some(value) {
            failures.push(format!("remove of {name}: ended with {error:?}, the row after: {:?}", stored(&chain, key).map(|v| v.len())));
        }
        let mut other = value.clone();
        *other.last_mut().unwrap() ^= 1;
        let error = chain.run(script(key, Some(&other))).error_text();
        if error.as_deref() != Some(REFUSED) || stored(&chain, key).as_ref() != Some(value) {
            failures.push(format!("put of {name}: ended with {error:?}"));
        }
    }
    // Of a key with no row nothing is asked: it ends as it did before, in
    // any table (the C++ node's answer in conformance-cases.json, "native:
    // notify row is not checked, remove", removes such a key of table 99).
    for (name, key) in [
        ("a commit row that is not there", psio::to_key(&psibase::delta_commit_key(8, producer))),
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
        failures.push(format!("remove of a row at a key of one byte: ended with {error:?}"));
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
            failures.push(format!("remove in table {table}: ended with {error:?}, the row is {}", if now.is_some() { "there" } else { "gone" }));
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
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../../doc/consensus/vectors/delta-attest-rules.json")).unwrap();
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
        let mut data = b"PSICONF\x01".to_vec();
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
            failures.push(format!("{name}: ended with {error:?}, the file: {expected:?}"));
        }
        if after != optional(&case["rowAfter"]) {
            failures.push(format!("{name}: the row after is {:?}", after.map(|r| hex(&r))));
        }
    }
    println!("{} cases: {refused} refused, {nothing} that change nothing", cases.len());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// L4 of doc/consensus/header-v2.md, for a transaction: a claim that
/// names no service is refused whatever its proof, the empty one too. A
/// transaction's claim is checked by calling the service it names, and
/// there is none (doc/consensus/vectors/claim-without-service.json).
#[test]
fn a_transactions_claim_that_names_no_service_is_refused() {
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../../doc/consensus/vectors/claim-without-service.json")).unwrap();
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
            actions: vec![Action { sender: conf(), service: conf(), ..Default::default() }],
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
