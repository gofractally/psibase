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

/// What names the code of [`conf`] where code is named by its id (verify
/// mode for a transaction's claim): the id of the stored code the account
/// holds, as the number its 8 bytes are.
fn conf_id(chain: &Chain) -> AccountNumber {
    let code: CodeRow = chain
        .block()
        .db
        .kv_get(CodeRow::DB, &psibase::code_key(conf()))
        .unwrap()
        .expect("the service's code row");
    AccountNumber::new(u64::from_le_bytes(psibase::code_id(&code.codeHash)))
}

impl Chain {
    fn new(name: &str) -> Chain {
        Chain::with(name, None, CONFORMANCE_WASM).unwrap_or_else(|e| panic!("genesis: {e}"))
    }

    /// A chain whose genesis record has this debug status and this code
    /// for the conformance service, or what its genesis failed with.
    fn with(name: &str, debug: Option<bool>, conformance: &[u8]) -> Result<Chain, String> {
        Chain::with_service(name, debug, Chain::conformance_service(conformance))
    }

    /// The conformance service of a chain's first block, with this module:
    /// it calls itself in both run modes (gofractally/psibase#2416).
    fn conformance_service(module: &[u8]) -> GenesisService {
        GenesisService::of_module(
            conf(),
            CodeRow::ALLOW_SUBJECTIVE_MODE | CodeRow::ALLOW_CALLBACK_MODE,
            1,
            module,
        )
    }

    /// A chain whose first block has this record for the conformance
    /// service, or what its genesis failed with.
    fn with_service(
        name: &str,
        debug: Option<bool>,
        conformance: GenesisService,
    ) -> Result<Chain, String> {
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

    fn genesis(&mut self, debug: Option<bool>, conformance: GenesisService) -> Result<(), String> {
        let transact = wat::parse_str(TRANSACT_WAT).unwrap();
        let data = GenesisActionData {
            debug,
            memo: String::new(),
            services: vec![
                GenesisService::of_module(
                    psibase::TRANSACTION_SERVICE,
                    CodeRow::IS_PRIVILEGED,
                    1,
                    &transact,
                ),
                conformance,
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
    let code_row = psibase::CodeByHashRow::of_module(CONFORMANCE_DEBUG_WASM, 0, 1);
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

/// The data of a run of the conformance service that opens the native
/// database to read and write and puts one row.
fn native_put(key: &[u8], value: &[u8]) -> Vec<u8> {
    let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
    let bytes = |data: &mut Vec<u8>, b: &[u8]| {
        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        data.extend_from_slice(b);
    };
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
}

/// Stored code (doc/consensus/claims.md, section 5): a code row holds one
/// Brotli stream that inflates to exactly the size the row states, within
/// the limit, or the write fails and its transaction with it. The cases
/// are those of `stored-code.json`, which the C++ node reads too. The
/// first block's code is held to the same.
#[test]
fn a_code_row_is_held_to_the_size_stated_for_it() {
    const ABOVE: &str = "the code states a size above the limit for a module";
    const OTHER_SIZE: &str = "the code does not inflate to the size stated for it";
    const NOT_A_STREAM: &str = "the code is not one complete Brotli stream";
    const AFTER_THE_END: &str = "bytes follow the end of the code's Brotli stream";
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/stored-code.json"
    ))
    .unwrap();
    // The limit: the file's, the library's, and the ceiling of the
    // engine's own limit for a module are one number.
    let ceiling = psizam::admission::VmOptions::MEMBERS
        .iter()
        .find(|member| member.name == "max_module_bytes")
        .unwrap()
        .ceiling;
    assert_eq!(psibase::MAX_INFLATED_CODE, ceiling);
    assert_eq!(file["limit"].as_u64(), Some(u64::from(ceiling)));
    let mut chain = Chain::new("stored-code");
    chain.set_privileged(true);
    let row_of = |code: &[u8], stated: u32, vm_type: u8| {
        let row = psibase::CodeByHashRow {
            codeHash: psibase::sha256(code),
            vmType: vm_type,
            vmVersion: 1,
            inflatedSize: stated,
            code: code.to_vec(),
        };
        native_put(&psio::to_key(&row.key()), &psio::to_pssz(&row))
    };

    // The vector's cases, as rows of a kind of code the chain does not run
    // (vmType 1): held to the stream and the size, and to nothing else.
    let (mut taken, mut refused) = (0, 0);
    for case in file["stated"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let code = unhex(case["code"].as_str().unwrap());
        let stated = u32::try_from(case["inflatedSize"].as_u64().unwrap()).unwrap();
        let error = chain.run(row_of(&code, stated, 1)).error_text();
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                assert_eq!(error, None, "{name}");
                taken += 1;
            }
            "refused" => {
                // The text is the file's: the same in both nodes.
                assert_eq!(error.as_deref(), case["why"].as_str(), "{name}");
                assert!(case["why"].is_string(), "{name}");
                refused += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert!(taken >= 4 && refused >= 18, "{taken} accepted, {refused} refused");

    // A row's own checks come first, in their order: its form, its hash,
    // its key, the limit; then its code. Every refused row of the file is
    // wrong in one of them and holds code that is no stream.
    let mut texts = std::collections::BTreeSet::new();
    for case in file["rows"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let key = unhex(case["key"].as_str().unwrap());
        let value = unhex(case["value"].as_str().unwrap());
        let error = chain.run(native_put(&key, &value)).error_text();
        match case["outcome"].as_str().unwrap() {
            "accepted" => assert_eq!(error, None, "{name}"),
            "refused" => {
                assert_eq!(error.as_deref(), case["why"].as_str(), "{name}");
                texts.insert(error.unwrap());
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert_eq!(texts.len(), 5, "form, hash, key, limit, stream: {texts:?}");

    // The file's streams, good and damaged, as such rows: a stream that is
    // code is taken at its size, and one that is not is taken at no size
    // (the sizes tried: nothing, those of the file's two small modules,
    // the stream's own length).
    let (mut taken, mut refused) = (0, 0);
    for case in file["streams"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let code = unhex(case["code"].as_str().unwrap());
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                let size = u32::try_from(case["inflatedSize"].as_u64().unwrap()).unwrap();
                assert_eq!(chain.run(row_of(&code, size, 1)).error_text(), None, "{name}");
                taken += 1;
            }
            "refused" => {
                for stated in [0, 16, 41, code.len() as u32] {
                    let error = chain.run(row_of(&code, stated, 1)).error_text();
                    assert!(
                        matches!(error.as_deref(), Some(OTHER_SIZE | NOT_A_STREAM | AFTER_THE_END)),
                        "{name}, stated {stated}: {error:?}"
                    );
                }
                refused += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert!(taken >= 13 && refused >= 13, "{taken} accepted, {refused} refused");

    // The limit itself may be stated (the stream is then held to it), and
    // one byte above it is refused before anything is inflated.
    let empty = unhex("06");
    assert_eq!(
        chain
            .run(row_of(&empty, psibase::MAX_INFLATED_CODE, 1))
            .error_text()
            .as_deref(),
        Some(OTHER_SIZE)
    );
    assert_eq!(
        chain
            .run(row_of(&empty, psibase::MAX_INFLATED_CODE + 1, 1))
            .error_text()
            .as_deref(),
        Some(ABOVE)
    );

    // The file's row: code the chain runs, under version 1. The node
    // takes exactly that key and value.
    let (key, value) = (
        unhex(file["row"]["key"].as_str().unwrap()),
        unhex(file["row"]["value"].as_str().unwrap()),
    );
    assert_eq!(chain.run(native_put(&key, &value)).error_text(), None);
    let stored: psibase::CodeByHashRow = psio::from_pssz(&value).unwrap();
    assert_eq!((stored.vmType, stored.vmVersion), (0, 1));
    assert_eq!(psio::to_key(&stored.key()), key);

    // A module the chain runs: the same, and then the admission rule.
    let module = CONFORMANCE_WASM;
    let size = module.len() as u32;
    let code = psibase::compress_code_quick(module);
    assert_eq!(chain.run(row_of(&code, size, 0)).error_text(), None);
    for wrong in [size - 1, size + 1, 0] {
        assert_eq!(
            chain.run(row_of(&code, wrong, 0)).error_text().as_deref(),
            Some(OTHER_SIZE),
            "{wrong} stated for {size}"
        );
    }
    assert_eq!(
        chain
            .run(row_of(&code, psibase::MAX_INFLATED_CODE + 1, 0))
            .error_text()
            .as_deref(),
        Some(ABOVE)
    );
    // The module as it was built, not compressed, is not code.
    let plain = chain.run(row_of(module, size, 0)).error_text();
    assert!(
        matches!(plain.as_deref(), Some(NOT_A_STREAM) | Some(OTHER_SIZE)),
        "{plain:?}"
    );
    // Bytes that are no module, compressed and at their size: the stream
    // and the size are right, and admission refuses them.
    let no_module = psibase::compress_code_quick(b"not a module");
    let admission = chain
        .run(row_of(&no_module, 12, 0))
        .error_text()
        .expect("bytes that are no module are not admitted");
    assert!(
        ![ABOVE, OTHER_SIZE, NOT_A_STREAM].contains(&admission.as_str()),
        "{admission}"
    );
    assert_eq!(chain.run(row_of(&no_module, 12, 1)).error_text(), None);

    // The first block: its services' code is held to the same.
    let service = |stated: u32| GenesisService {
        inflatedSize: stated,
        ..Chain::conformance_service(module)
    };
    assert!(Chain::with_service("stored-code-first", None, service(size)).is_ok());
    for (wrong, why) in [
        (size + 1, OTHER_SIZE),
        (size - 1, OTHER_SIZE),
        (psibase::MAX_INFLATED_CODE + 1, ABOVE),
    ] {
        let refused = Chain::with_service("stored-code-first-refused", None, service(wrong)).err();
        assert_eq!(refused.as_deref(), Some(why), "{wrong} stated for {size}");
    }
    let plain = GenesisService {
        code: module.to_vec(),
        ..Chain::conformance_service(module)
    };
    let refused = Chain::with_service("stored-code-first-plain", None, plain).err();
    assert!(
        matches!(refused.as_deref(), Some(NOT_A_STREAM) | Some(OTHER_SIZE)),
        "{refused:?}"
    );
}

/// The data of a run of the conformance service that opens the native
/// database to read and write and removes one row.
fn native_remove(key: &[u8]) -> Vec<u8> {
    let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
    let bytes = |data: &mut Vec<u8>, b: &[u8]| {
        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        data.extend_from_slice(b);
    };
    let mut data = MAGIC.to_vec();
    word(&mut data, 11);
    word(&mut data, 2);
    bytes(&mut data, &[]);
    word(&mut data, 3);
    word(&mut data, 17);
    word(&mut data, 0);
    bytes(&mut data, key);
    data
}

/// Storage billing of stored code (doc/consensus/claims.md, section 5;
/// storage-billing.md): a code row is counted as its key and the larger of
/// its value's length and 4 times the size its code inflates to, when it
/// is written where no row was, and nothing is taken off when it is
/// removed or written over. A stream that
/// carries bytes which give no output is counted by its length: nothing is
/// stored for less than its bytes.
#[test]
fn a_code_row_is_counted_as_four_times_what_it_inflates_to() {
    let mut chain = Chain::new("stored-code-counted");
    chain.set_privileged(true);
    let none = psibase::StorageUsage {
        objectiveAdded: 0,
        objectiveRemoved: 0,
        writeOnlyAdded: 0,
        writeOnlyRemoved: 0,
    };
    // The sizes and what each is counted as are the vector file's: the
    // node's count is held to numbers a third reading of the rule wrote.
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/stored-code.json"
    ))
    .unwrap();
    let cases = file["counted"].as_array().unwrap();
    assert!(cases.len() >= 13);
    let (mut by_value, mut by_size) = (0, 0);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let size = case["inflatedSize"].as_u64().unwrap() as usize;
        // (a kind of code the chain does not run: no admission rule)
        let stored = match case["code"].as_str() {
            // the stream is the file's
            Some(code) => psibase::CodeByHashRow::of_code(unhex(code), size as u32, 1, 1),
            // a larger module: any stream that is not longer than 4 times it
            None => psibase::CodeByHashRow::of_module(&vec![7u8; size], 1, 1),
        };
        let key = psio::to_key(&stored.key());
        let value = psio::to_pssz(&stored);
        assert_eq!(case["keyLen"].as_u64(), Some(key.len() as u64), "{name}");
        match case["valueLen"].as_u64() {
            Some(len) => assert_eq!(len, value.len() as u64, "{name}"),
            None => assert!(value.len() <= 4 * size, "{name}"),
        }
        if value.len() >= 4 * size {
            by_value += 1;
        } else {
            by_size += 1;
        }
        let by_its_size = value.len() < 4 * size;
        let size = name;
        let counted = case["counted"].as_u64().unwrap();
        // (where 4 times the size is the larger, the row's own length
        // would count less)
        assert_eq!(
            counted != psibase::storage_cost(key.len() as u64, value.len() as u64),
            by_its_size,
            "{size}"
        );
        let (trace, usage) = chain.run_usage(native_put(&key, &value));
        assert_eq!(trace.error_text(), None, "{size}");
        assert_eq!(
            usage,
            psibase::StorageUsage {
                objectiveAdded: counted,
                ..none.clone()
            },
            "{size}: written"
        );
        // the same row again: nothing is added
        let (trace, usage) = chain.run_usage(native_put(&key, &value));
        assert_eq!(trace.error_text(), None, "{size}");
        assert_eq!(usage, none, "{size}: written again");
        // REMOVED: NOTHING IS COUNTED. Code is shared between the accounts
        // that run it, and the one that lets go of it last is not counted
        // the removal of what another's upload was counted for (the file's
        // `removed`, which is 0 for every row of code).
        let removed = case["removed"].as_u64().unwrap();
        assert_eq!(removed, 0, "{size}");
        let (trace, usage) = chain.run_usage(native_remove(&key));
        assert_eq!(trace.error_text(), None, "{size}");
        assert_eq!(
            usage,
            psibase::StorageUsage {
                objectiveRemoved: removed,
                ..none.clone()
            },
            "{size}: removed"
        );
        // (and it is gone: written again, it is counted again)
        let (trace, usage) = chain.run_usage(native_put(&key, &value));
        assert_eq!(trace.error_text(), None, "{size}");
        assert_eq!(usage.objectiveAdded, counted, "{size}: written after it was removed");
        assert_eq!(chain.run(native_remove(&key)).error_text(), None, "{size}");
    }
    // Both sides of the rule were among the cases.
    assert!(by_value >= 6 && by_size >= 6, "{by_value} by value, {by_size} by size");
    // CODE OF THE KIND THE CHAIN RUNS (vmType 0). The rows above are of a
    // kind it does not run and pass no admission; this one is admitted
    // before it is counted, which is another path through the write. It
    // is counted once by its size, and the same row written again, in a
    // later block, over the row that is there, is counted nothing more.
    // (The node program written in C++ read the old row's count after the
    // checks on exactly this path; found by reading, and this is the case
    // its test is a twin of.) The module is the chain's own service, which
    // a chain that is not a debug chain admits, compressed the other way:
    // other bytes, so another id, and a row the first block did not store.
    let run = psibase::CodeByHashRow::of_code(
        psibase::compress_code(CONFORMANCE_WASM),
        CONFORMANCE_WASM.len() as u32,
        0,
        1,
    );
    let first_block = psibase::CodeByHashRow::of_module(CONFORMANCE_WASM, 0, 1);
    assert_ne!(run.codeHash, first_block.codeHash);
    let (key, value) = (psio::to_key(&run.key()), psio::to_pssz(&run));
    let counted = psibase::storage_cost(
        key.len() as u64,
        (value.len() as u64).max(4 * CONFORMANCE_WASM.len() as u64),
    );
    let (trace, usage) = chain.run_usage(native_put(&key, &value));
    assert_eq!(trace.error_text(), None);
    assert_eq!(
        usage,
        psibase::StorageUsage {
            objectiveAdded: counted,
            ..none.clone()
        },
        "code the chain runs: written"
    );
    for _ in 0..2 {
        let (trace, usage) = chain.run_usage(native_put(&key, &value));
        assert_eq!(trace.error_text(), None);
        assert_eq!(usage, none, "code the chain runs: written again");
    }
    let (trace, usage) = chain.run_usage(native_remove(&key));
    assert_eq!(trace.error_text(), None);
    assert_eq!(usage, none, "code the chain runs: removed");
    // A row that is not code is counted when it is removed, as ever: the
    // account's code row (table 2) beside it.
    let account = psibase::CodeRow {
        codeNum: psibase::AccountNumber::new(0x7777),
        flags: 0,
        codeHash: Default::default(),
        vmType: 0,
        vmVersion: 0,
    };
    let (key, value) = (psio::to_key(&account.key()), psio::to_pssz(&account));
    let cost = psibase::storage_cost(key.len() as u64, value.len() as u64);
    let (trace, usage) = chain.run_usage(native_put(&key, &value));
    assert_eq!(trace.error_text(), None);
    assert_eq!(usage.objectiveAdded, cost);
    let (trace, usage) = chain.run_usage(native_remove(&key));
    assert_eq!(trace.error_text(), None);
    assert_eq!(
        usage,
        psibase::StorageUsage {
            objectiveRemoved: cost,
            ..none.clone()
        }
    );
}

/// The data of a run of the conformance service that opens the native
/// database to read and write and removes every row from `lower` up to
/// `upper` (kvRemoveRange).
fn native_remove_range(lower: &[u8], upper: &[u8]) -> Vec<u8> {
    let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
    let bytes = |data: &mut Vec<u8>, b: &[u8]| {
        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        data.extend_from_slice(b);
    };
    let mut data = MAGIC.to_vec();
    word(&mut data, 11);
    word(&mut data, 2);
    bytes(&mut data, &[]);
    word(&mut data, 3);
    word(&mut data, 19);
    word(&mut data, 0);
    bytes(&mut data, lower);
    bytes(&mut data, upper);
    word(&mut data, 0);
    word(&mut data, 100);
    data
}

/// The data of a run of the conformance service that opens the native
/// database to read and write and puts these rows, one after the other,
/// each under its condition (`flags` of kvPut: 0 always, 1 where there is
/// no row, 2 where there is one).
fn native_puts(rows: &[(&[u8], &[u8], u32)]) -> Vec<u8> {
    let word = |data: &mut Vec<u8>, n: u32| data.extend_from_slice(&n.to_le_bytes());
    let bytes = |data: &mut Vec<u8>, b: &[u8]| {
        data.extend_from_slice(&(b.len() as u32).to_le_bytes());
        data.extend_from_slice(b);
    };
    let mut data = MAGIC.to_vec();
    word(&mut data, 11);
    word(&mut data, 2);
    bytes(&mut data, &[]);
    word(&mut data, 3);
    for (key, value, flags) in rows {
        word(&mut data, 16);
        word(&mut data, 0);
        bytes(&mut data, key);
        bytes(&mut data, value);
        word(&mut data, *flags);
    }
    data
}

/// THE BINDING OF CODE IDS (doc/consensus/claims-build.md, 3.1; native
/// table 31). A claim is to name its checker by the first 8 bytes of the
/// hash of its code, and two codes with the same 8 bytes are cheap to
/// make: so the chain binds each id to the first code stored under it, for
/// good. The node writes the binding when a service puts a code row (and
/// for each code of the first block); other code that meets a bound id is
/// refused, with its transaction; removing the code leaves the binding; a
/// service neither puts nor removes a row of the table; the row is not
/// counted. The rule's own cases are the vector file's, which the C++ node
/// reads too.
#[test]
fn a_code_row_binds_the_id_of_its_code_for_good() {
    use psibase::{CodeByHashRow, CodeIdRow, DbId};
    const TAKEN: &str = "the code's id is bound to other code";
    const ZERO: &str = "the code's id is zero, which names no code";
    const NODE_ONLY: &str = "Unrecognized key in nativeConstrained";
    const OTHER_SIZE: &str = "the code does not inflate to the size stated for it";
    let mut chain = Chain::new("code-id");
    chain.set_privileged(true);
    // Every row of table 31, in the order of its keys: each under the key
    // of its id.
    let bindings = |chain: &Chain| -> Vec<CodeIdRow> {
        let bc = chain.block();
        let mut rows = Vec::new();
        let mut key = vec![0u8, 31, 0];
        while let Some(found) = bc.db.kv_greater_equal_raw(DbId::Native, &key, 3).unwrap() {
            let row: CodeIdRow = psio::from_pssz(&found.value).unwrap();
            assert_eq!(psio::to_key(&row.key()), found.key);
            rows.push(row);
            key = found.key;
            key.push(0);
        }
        rows
    };
    let stored = |chain: &Chain, key: &[u8]| {
        let bc = chain.block();
        bc.db.kv_get_raw(DbId::Native, key).unwrap()
    };
    let node_writes = |chain: &mut Chain, key: &[u8], value: Option<&[u8]>| {
        let bc = chain.block();
        match value {
            Some(value) => bc.db.kv_put_raw(DbId::Native, key, value).unwrap(),
            None => bc.db.kv_remove_raw(DbId::Native, key).unwrap(),
        }
        chain.finish(bc);
    };
    let pair = |row: &CodeByHashRow| (psio::to_key(&row.key()), psio::to_pssz(row));
    let binding_pair = |row: &CodeIdRow| (psio::to_key(&row.key()), psio::to_pssz(row));

    // THE FIRST BLOCK bound the code of each of its services.
    let transact = wat::parse_str(TRANSACT_WAT).unwrap();
    let first_block = [
        GenesisService::of_module(
            psibase::TRANSACTION_SERVICE,
            CodeRow::IS_PRIVILEGED,
            1,
            &transact,
        ),
        Chain::conformance_service(CONFORMANCE_WASM),
    ];
    let first: Vec<CodeIdRow> = first_block
        .iter()
        .map(|service| CodeIdRow::of_code(&psibase::sha256(&service.code)))
        .collect();
    let with = |more: &[CodeIdRow]| {
        let mut all = first.clone();
        all.extend_from_slice(more);
        all.sort_by_key(|row| row.codeId);
        all
    };
    assert_eq!(bindings(&chain), with(&[]));
    assert_eq!(bindings(&chain).len(), 2);
    // Two services of a first block with the same code bind once.
    let twice = Chain::with_service(
        "code-id-twice",
        None,
        GenesisService::of_module(conf(), 0, 1, &transact),
    )
    .unwrap();
    assert_eq!(bindings(&twice), [first[0]]);

    // Code of a kind the chain does not run (vmType 1): no admission rule.
    let code_a = CodeByHashRow::of_module(b"code a, which a service stores", 1, 1);
    let (key_a, value_a) = pair(&code_a);
    let bound_a = CodeIdRow::of_code(&code_a.codeHash);
    assert_eq!(binding_pair(&bound_a).0.len(), 11);
    assert_eq!(binding_pair(&bound_a).1.len(), 40);

    // A PUT WHOSE CONDITION DOES NOT HOLD writes nothing and binds nothing.
    assert_eq!(
        chain.run(native_puts(&[(&key_a, &value_a, 2)])).error_text(),
        None
    );
    assert_eq!(stored(&chain, &key_a), None);
    assert_eq!(bindings(&chain), with(&[]));

    // STORED: its id is bound to its hash. THE BINDING IS NOT COUNTED: the
    // counters are what the code row alone gives.
    let (trace, usage) = chain.run_usage(native_put(&key_a, &value_a));
    assert_eq!(trace.error_text(), None);
    let counted = (value_a.len() as u64).max(4 * u64::from(code_a.inflatedSize));
    assert_eq!(
        (usage.objectiveAdded, usage.objectiveRemoved),
        (psibase::storage_cost(key_a.len() as u64, counted), 0)
    );
    assert_eq!(bindings(&chain), with(&[bound_a]));
    assert_eq!(
        stored(&chain, &binding_pair(&bound_a).0),
        Some(binding_pair(&bound_a).1)
    );

    // The same code again, and under another version (another code row of
    // the same hash): taken, and the id is bound as it was.
    let version_2 = CodeByHashRow {
        vmVersion: 2,
        ..code_a.clone()
    };
    let (key_a2, value_a2) = pair(&version_2);
    assert_ne!(key_a2, key_a);
    assert_eq!(chain.run(native_put(&key_a, &value_a)).error_text(), None);
    assert_eq!(chain.run(native_put(&key_a2, &value_a2)).error_text(), None);
    assert_eq!(bindings(&chain), with(&[bound_a]));

    // REMOVING THE CODE LEAVES THE BINDING, and the same code is stored
    // again under it.
    for key in [&key_a, &key_a2] {
        assert_eq!(chain.run(native_remove(key)).error_text(), None);
        assert_eq!(stored(&chain, key), None);
    }
    assert_eq!(bindings(&chain), with(&[bound_a]));
    assert_eq!(chain.run(native_put(&key_a, &value_a)).error_text(), None);
    assert!(stored(&chain, &key_a).is_some());
    assert_eq!(bindings(&chain), with(&[bound_a]));

    // OTHER CODE THAT MEETS A BOUND ID IS REFUSED. Two codes of one id are
    // not made for a test (2^32 hashes): the node's own hand writes the
    // binding of code b's id to a hash that is made up, as if other code
    // had been stored first.
    let code_b = CodeByHashRow::of_module(b"code b, whose id is taken", 1, 1);
    let (key_b, value_b) = pair(&code_b);
    let mut made_up = code_b.codeHash;
    made_up[31] ^= 1;
    let taken = CodeIdRow::of_code(&made_up);
    assert_eq!(taken.codeId, psibase::code_id(&code_b.codeHash));
    let (taken_key, taken_value) = binding_pair(&taken);
    node_writes(&mut chain, &taken_key, Some(&taken_value));
    assert_eq!(
        chain.run(native_put(&key_b, &value_b)).error_text().as_deref(),
        Some(TAKEN)
    );
    assert_eq!(stored(&chain, &key_b), None);
    assert_eq!(bindings(&chain), with(&[bound_a, taken]));
    // WITH ITS TRANSACTION: code c, which the same transaction stored
    // before it, is not stored and its id is not bound.
    let code_c = CodeByHashRow::of_module(b"code c, stored beside it", 1, 1);
    let (key_c, value_c) = pair(&code_c);
    let bound_c = CodeIdRow::of_code(&code_c.codeHash);
    assert_eq!(
        chain
            .run(native_puts(&[(&key_c, &value_c, 0), (&key_b, &value_b, 0)]))
            .error_text()
            .as_deref(),
        Some(TAKEN)
    );
    assert_eq!(stored(&chain, &key_c), None);
    assert_eq!(bindings(&chain), with(&[bound_a, taken]));
    // THE ID IS LOOKED AT AFTER THE ROW'S OTHER CHECKS: code b, whose id
    // is taken, with a stated size one more than it inflates to is refused
    // for its size.
    let wrong_size = CodeByHashRow {
        inflatedSize: code_b.inflatedSize + 1,
        ..code_b.clone()
    };
    let refused = chain.run(native_put(&key_b, &psio::to_pssz(&wrong_size)));
    assert_eq!(refused.error_text().as_deref(), Some(OTHER_SIZE));
    assert_eq!(bindings(&chain), with(&[bound_a, taken]));
    // By itself c is stored and bound, where no row was (flags 1).
    assert_eq!(
        chain.run(native_puts(&[(&key_c, &value_c, 1)])).error_text(),
        None
    );
    assert!(stored(&chain, &key_c).is_some());
    assert_eq!(bindings(&chain), with(&[bound_a, taken, bound_c]));

    // A SERVICE WRITES NO ROW OF THE TABLE AND REMOVES NONE, privileged or
    // not: a new binding (whether or not the put's condition holds),
    // another hash over one that is there, a removal, a removal of a range
    // that holds rows. The removal of a key that has no row is nothing, as
    // in every table of `native` (delta-set-attestation.md).
    let bound_d = CodeIdRow::of_code(&psibase::sha256(b"code d, which nobody stored"));
    let (key_d, value_d) = binding_pair(&bound_d);
    let (bound_a_key, bound_a_value) = binding_pair(&bound_a);
    let mut other_hash = bound_a;
    other_hash.codeHash[31] ^= 1;
    for privileged in [true, false] {
        chain.set_privileged(privileged);
        let refused = |error: Option<String>| {
            // (a service without the privilege does not open `native` to
            // write at all)
            if privileged {
                assert_eq!(error.as_deref(), Some(NODE_ONLY));
            } else {
                assert!(error.is_some());
            }
        };
        refused(chain.run(native_put(&key_d, &value_d)).error_text());
        for condition in [1, 2] {
            let put = native_puts(&[(&key_d, &value_d, condition)]);
            refused(chain.run(put).error_text());
        }
        refused(
            chain
                .run(native_put(&bound_a_key, &psio::to_pssz(&other_hash)))
                .error_text(),
        );
        refused(chain.run(native_remove(&bound_a_key)).error_text());
        refused(
            chain
                .run(native_remove_range(&[0, 31, 0], &[0, 32]))
                .error_text(),
        );
        if privileged {
            assert_eq!(chain.run(native_remove(&key_d)).error_text(), None);
            let none = native_remove_range(&[0, 31, 1], &[0, 32]);
            assert_eq!(chain.run(none).error_text(), None);
        }
        assert_eq!(stored(&chain, &key_d), None);
        assert_eq!(stored(&chain, &bound_a_key), Some(bound_a_value.clone()));
        assert_eq!(bindings(&chain), with(&[bound_a, taken, bound_c]));
    }

    // THE RULE ITSELF, by the vector file's cases, through the one function
    // that a code row's put and the first block both call: what the id is
    // bound to before (the node's own hand puts it there, or removes it),
    // the hash of the code that is stored, whether it is taken, and what
    // the id is bound to after.
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/code-id.json"
    ))
    .unwrap();
    let lower = |text: &serde_json::Value| unhex(text.as_str().unwrap());
    let row_of = |binding: &serde_json::Value| -> Option<CodeIdRow> {
        (!binding.is_null()).then(|| CodeIdRow {
            codeId: lower(&binding["codeId"]).try_into().unwrap(),
            codeHash: lower(&binding["codeHash"]).try_into().unwrap(),
        })
    };
    let mut texts = std::collections::BTreeSet::new();
    for case in file["binding"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let put: psibase::Checksum256 = lower(&case["put"]).try_into().unwrap();
        let key = psio::to_key(&psibase::code_id_key(psibase::code_id(&put)));
        let before = row_of(&case["bound"]);
        node_writes(
            &mut chain,
            &key,
            before.as_ref().map(|row| psio::to_pssz(row)).as_deref(),
        );
        let bc = chain.block();
        let result = psinode_native::native_functions::bind_code(&bc.db, &put);
        let error = result.err().map(|e| e.what());
        chain.finish(bc);
        match case["outcome"].as_str().unwrap() {
            "accepted" => assert_eq!(error, None, "{name}"),
            "refused" => {
                let why = if put[..8] == [0u8; 8] { ZERO } else { TAKEN };
                assert_eq!(error.as_deref(), Some(why), "{name}");
            }
            other => panic!("{name}: outcome {other}"),
        }
        texts.insert(error);
        assert_eq!(
            stored(&chain, &key),
            row_of(&case["after"]).map(|row| psio::to_pssz(&row)),
            "{name}: what the id is bound to after"
        );
    }
    assert_eq!(texts.len(), 3, "taken, and each of the two refusals: {texts:?}");
}

/// A checker for the test below: a module whose `called` is `body`. At
/// address 0 its memory holds the bytes 01 00 and the text "no".
fn checker(body: &str) -> Vec<u8> {
    checker_with("", body)
}

/// The same with more of a module before `called`: `items` (a start
/// function, a `start` export).
fn checker_with(items: &str, body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "abortMessage" (func $abort (param i32 i32)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01\00no")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  {items}
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64) (param i32 i32)
    {body}))"#
    ))
    .unwrap()
}

/// A TRANSACTION'S CLAIM IS CHECKED BY THE CODE ITS ID NAMES
/// (doc/consensus/claims-build.md, 3.2). The 8 bytes of a claim are the
/// id of code (the first 8 bytes of the hash of the stored, compressed
/// module), not an account: the node finds what the id is bound to (table
/// 31), a stored row of that hash, runs it under the strict profile with
/// no account and no flag, and takes the claim only where it returns the
/// one byte 01.
#[test]
fn a_transactions_claim_is_checked_by_the_code_its_id_names() {
    use psibase::{CodeByHashRow, StatusRow, Tapos};
    const NO_CODE: &str = "a transaction's claim names no code";
    const NOT_HELD: &str = "the claim names code this chain does not hold";
    const NOT_ACCEPTED: &str = "the claim's code did not accept the proof";
    const CALLS_NOT_HELD: &str = "verify code calls code this chain does not hold";
    const OTHER_SENDER: &str = "service is not authorized to call as another sender";
    const NO_DATABASE: &str = "service may not open databases";
    const NOT_ADMITTED_FOR_PROOFS: &str = "native WASM exceeds max_pages: 2 is more than 1";
    let mut chain = Chain::new("claim-by-id");
    chain.set_privileged(true);
    // The transaction of one claim that names `verifier`, for the chain's
    // head now. A check of it made later is a check of the same action, as
    // long as the block it names is in the chain's record.
    let claim_of = |chain: &Chain, verifier: [u8; 8], proof: &[u8]| -> Rc<SignedTransaction> {
        let bc = chain.block();
        let status: StatusRow = bc
            .db
            .kv_get(StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap();
        let head = status.head.expect("a head").header.blockNum;
        let transaction = Transaction {
            tapos: Tapos {
                refBlockIndex: psibase::recent_block_slots(head).0,
                ..Default::default()
            },
            actions: vec![Action {
                sender: conf(),
                service: conf(),
                ..Default::default()
            }],
            claims: vec![Claim {
                service: AccountNumber::new(u64::from_le_bytes(verifier)),
                rawData: b"a key".to_vec(),
            }],
        };
        Rc::new(SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction).unwrap(),
            proofs: vec![proof.to_vec()],
            subjectiveData: None,
        })
    };
    // The check of that claim against the chain's head, as a node checks a
    // transaction's proof, with the token the node has for it (zeros:
    // none): the error or None where the claim is taken, and whether the
    // node went to run the claim's code (the check then leaves the trace of
    // the claim's action; a token that stood for the run leaves none).
    let check_with = |chain: &Chain,
                      trx: &Rc<SignedTransaction>,
                      token: &[u8; 32]|
     -> (Option<String>, bool) {
        let bc = chain.block();
        let (trace, result) = bc.verify_proof(trx, 0, None, token);
        (
            result.err().map(|e| e.what()),
            !trace.action_traces.is_empty(),
        )
    };
    let check = |chain: &Chain, verifier: [u8; 8]| {
        check_with(chain, &claim_of(chain, verifier, b"a proof"), &[0u8; 32]).0
    };
    // A node's own pre-check of that claim: the claim's action run as a
    // posted verify row on the chain's head. The token it leaves, and what
    // the run ended with.
    let pre_check = |chain: &Chain, trx: &Rc<SignedTransaction>| -> ([u8; 32], Option<String>) {
        let bc = chain.block();
        let id = psibase::sha256(trx.transaction.bytes());
        let signed = bc.signed_hash_of(trx.transaction.bytes(), &id).unwrap();
        let row = psibase::RunRow {
            id: 1,
            mode: psibase::RunMode::VERIFY,
            maxTime: psibase::MicroSeconds::from_ticks(5_000_000),
            action: psibase::make_verify_for(trx, &signed, 0).unwrap(),
            continuation: psibase::ServiceMethod::new(conf(), MethodNumber::from("done")),
        };
        let done = psinode_native::run_queue::run_action(&bc, &row, None, None);
        (
            done.token.map_err(|e| e.what()).expect("a token"),
            done.trace.error.map(|e| e.to_string()),
        )
    };
    // The other entry to the check of a claim (`exec_verify_proof`)
    let entry = |chain: &Chain, verifier: [u8; 8]| -> Option<String> {
        let bc = chain.block();
        let tc = TransactionContext::new(
            &bc,
            Rc::new(SignedTransaction::default()),
            DbMode::verify(),
        );
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        tc.exec_verify_proof(
            &[0u8; 32],
            Claim {
                service: AccountNumber::new(u64::from_le_bytes(verifier)),
                rawData: b"a key".to_vec(),
            },
            b"a proof".to_vec(),
        )
        .err()
        .map(|e| e.what())
    };
    // Stores a module as code the chain runs, under a version; its row.
    let store = |chain: &mut Chain, module: &[u8], vm_version: u8| -> CodeByHashRow {
        let row = CodeByHashRow::of_module(module, 0, vm_version);
        let put = native_put(&psio::to_key(&row.key()), &psio::to_pssz(&row));
        assert_eq!(chain.run(put).error_text(), None);
        row
    };
    let id_of = |row: &CodeByHashRow| psibase::code_id(&row.codeHash);
    let returns = |len: u32| format!("(call $setRetval (i32.const 0) (i32.const {len}))");

    // RETURNS TRUE: taken, by its id. No account holds the code and none
    // has the flag of a verify service: the row alone is enough.
    let accepts = store(&mut chain, &checker(&returns(1)), 0);
    assert_eq!(check(&chain, id_of(&accepts)), None);

    // ONLY A RETURNED TRUE ACCEPTS: nothing returned, the byte 00, two
    // bytes, are refused; an abort is refused with the checker's text.
    let nothing = store(&mut chain, &checker(""), 0);
    assert_eq!(check(&chain, id_of(&nothing)).as_deref(), Some(NOT_ACCEPTED));
    let zero = store(
        &mut chain,
        &checker("(call $setRetval (i32.const 1) (i32.const 1))"),
        0,
    );
    assert_eq!(check(&chain, id_of(&zero)).as_deref(), Some(NOT_ACCEPTED));
    let two = store(&mut chain, &checker(&returns(2)), 0);
    assert_eq!(check(&chain, id_of(&two)).as_deref(), Some(NOT_ACCEPTED));
    let aborts = store(
        &mut chain,
        &checker("(call $abort (i32.const 2) (i32.const 2))"),
        0,
    );
    assert_eq!(check(&chain, id_of(&aborts)).as_deref(), Some("no"));

    // BEFORE `called`, THE SAME ACTION: the first time a check enters a
    // code the node runs the module's start function and then its `start`
    // export, handed the id as `called` is. What either leaves with
    // `setRetval` is the action's value unless `called` sets another, and
    // an abort in either refuses the claim. FOUND by the second reading:
    // the text named the start function and not the export, and neither
    // had a case.
    let in_start = "(func $init (call $setRetval (i32.const 0) (i32.const 1))) (start $init)";
    let in_export =
        r#"(func (export "start") (param i64) (call $setRetval (i32.const 0) (i32.const 1)))"#;
    let by_start = store(&mut chain, &checker_with(in_start, "(nop)"), 0);
    assert_eq!(check(&chain, id_of(&by_start)), None);
    let by_export = store(&mut chain, &checker_with(in_export, "(nop) (nop)"), 0);
    assert_eq!(check(&chain, id_of(&by_export)), None);
    // (the last value counts: `called` says 00 after `start` said 01)
    let overruled = store(
        &mut chain,
        &checker_with(in_export, "(call $setRetval (i32.const 1) (i32.const 1))"),
        0,
    );
    assert_eq!(check(&chain, id_of(&overruled)).as_deref(), Some(NOT_ACCEPTED));
    let start_aborts = store(
        &mut chain,
        &checker_with(
            "(func $init (call $abort (i32.const 2) (i32.const 2))) (start $init)",
            &returns(1),
        ),
        0,
    );
    assert_eq!(check(&chain, id_of(&start_aborts)).as_deref(), Some("no"));
    let export_aborts = store(
        &mut chain,
        &checker_with(
            r#"(func (export "start") (param i64) (call $abort (i32.const 2) (i32.const 2)))"#,
            &returns(1),
        ),
        0,
    );
    assert_eq!(check(&chain, id_of(&export_aborts)).as_deref(), Some("no"));
    // (the export is handed the id `called` is handed: it keeps its
    // argument, and `called` accepts only where its own is the same)
    let same_id = store(
        &mut chain,
        &checker_with(
            r#"(func (export "start") (param i64) (i64.store (i32.const 600) (local.get 0)))"#,
            "(if (i64.eq (i64.load (i32.const 600)) (local.get $service)) \
             (then (call $setRetval (i32.const 0) (i32.const 1))))",
        ),
        0,
    );
    assert_eq!(check(&chain, id_of(&same_id)), None);
    // (a call that reaches a code while its first entry is still in
    // `start` is refused as for any service: here it calls its own id)
    let calls_early = store(
        &mut chain,
        &checker_with(
            r#"(func (export "start") (param i64)
                 (drop (call $call (local.get 0) (local.get 0) (i64.const 0)
                   (i32.const 0) (i32.const 0) (i64.const 0) (i32.const 512) (i32.const 16))))"#,
            &returns(1),
        ),
        0,
    );
    assert_eq!(
        check(&chain, id_of(&calls_early)).as_deref(),
        Some("service was called while it was being initialized")
    );

    // NO CODE, AND CODE THE CHAIN DOES NOT HOLD: the zero id; an id that
    // was never bound; code of a kind the chain does not run (vmType 1).
    assert_eq!(check(&chain, [0u8; 8]).as_deref(), Some(NO_CODE));
    assert_eq!(check(&chain, [7u8; 8]).as_deref(), Some(NOT_HELD));
    let other_kind = CodeByHashRow::of_module(&checker("(nop)"), 1, 0);
    let put = native_put(&psio::to_key(&other_kind.key()), &psio::to_pssz(&other_kind));
    assert_eq!(chain.run(put).error_text(), None);
    assert_eq!(check(&chain, id_of(&other_kind)).as_deref(), Some(NOT_HELD));

    // REMOVED: refused, though this node has the module compiled (the
    // checks of the state are made in every check); and taken again once
    // the same bytes are stored again, under whatever version.
    let key = psio::to_key(&accepts.key());
    assert_eq!(chain.run(native_remove(&key)).error_text(), None);
    assert_eq!(check(&chain, id_of(&accepts)).as_deref(), Some(NOT_HELD));
    let again = store(&mut chain, &checker(&returns(1)), 1);
    assert_eq!(again.codeHash, accepts.codeHash);
    assert_eq!(check(&chain, id_of(&accepts)), None);

    // WHAT IT MAY CALL: other verify code, by its id, as itself. This one
    // calls the code whose id is built into it and returns what it got.
    let calls = |callee: [u8; 8], sender: &str| {
        checker(&format!(
            "(call $setRetval (i32.const 512) (i32.wrap_i64 (call $call {sender} \
             (i64.const {}) (local.get $method) (i32.const 0) (i32.const 0) (i64.const 0) \
             (i32.const 512) (i32.const 16))))",
            u64::from_le_bytes(callee) as i64
        ))
    };
    let own = "(local.get $service)";
    let through = store(&mut chain, &calls(id_of(&again), own), 0);
    assert_eq!(check(&chain, id_of(&through)), None);
    let through_refusing = store(&mut chain, &calls(id_of(&zero), own), 0);
    assert_eq!(
        check(&chain, id_of(&through_refusing)).as_deref(),
        Some(NOT_ACCEPTED)
    );
    let to_nothing = store(&mut chain, &calls([9u8; 8], own), 0);
    assert_eq!(
        check(&chain, id_of(&to_nothing)).as_deref(),
        Some(CALLS_NOT_HELD)
    );
    let as_another = store(&mut chain, &calls(id_of(&again), "(i64.const 7)"), 0);
    assert_eq!(
        check(&chain, id_of(&as_another)).as_deref(),
        Some(OTHER_SENDER)
    );
    // THE OTHER ENTRY makes the same checks with the same texts. FAULT
    // (found by the second reading): it went to the code without them, and
    // refused a claim that names no code with the text of a call.
    assert_eq!(entry(&chain, [0u8; 8]).as_deref(), Some(NO_CODE));
    assert_eq!(entry(&chain, [7u8; 8]).as_deref(), Some(NOT_HELD));
    assert_eq!(entry(&chain, id_of(&again)), None);
    assert_eq!(entry(&chain, id_of(&zero)).as_deref(), Some(NOT_ACCEPTED));

    // A NODE'S OWN SHORTCUT. The token its pre-check of a claim leaves
    // stands for that run where nothing its outcome hangs on has changed:
    // the same action, the same code, the same limits for proofs, and
    // only for a run that called no other code.
    // FAULT (found by the second reading): the token stood for a run
    // whatever it had called. A node that held it took a claim whose
    // checker called code that was gone from the chain; a node without it
    // refused: two honest nodes disagreeing about a block.
    let direct = claim_of(&chain, id_of(&again), b"a proof");
    let (token, ended) = pre_check(&chain, &direct);
    assert_eq!(ended, None);
    // Taken without a run. With no token, and with the token of another
    // claim, it is run.
    assert_eq!(check_with(&chain, &direct, &token), (None, false));
    assert_eq!(check_with(&chain, &direct, &[0u8; 32]), (None, true));
    let other_proof = claim_of(&chain, id_of(&again), b"another proof");
    assert_eq!(check_with(&chain, &other_proof, &token), (None, true));
    // A run that called other code is made again, token or not
    let calling = claim_of(&chain, id_of(&through), b"a proof");
    let (calling_token, ended) = pre_check(&chain, &calling);
    assert_eq!(ended, None);
    assert_eq!(check_with(&chain, &calling, &calling_token), (None, true));
    // A token made under other limits for proofs stands for nothing here
    let limits_key = psio::to_key(&psibase::WasmConfigRow::key(
        psibase::PROOF_WASM_CONFIG_TABLE,
    ));
    let mut limits = psibase::WasmConfigRow::default();
    limits.numExecutionMemories -= 1;
    let put = native_put(&limits_key, &psio::to_pssz(&limits));
    assert_eq!(chain.run(put).error_text(), None);
    assert_eq!(check_with(&chain, &direct, &token), (None, true));
    let (token, ended) = pre_check(&chain, &direct);
    assert_eq!(ended, None);
    assert_eq!(check_with(&chain, &direct, &token), (None, false));
    // The code the checker calls is gone from the chain: refused, with the
    // token as without it. And the claim that names the code which is
    // gone: its own token does not help it, nor one the zero id.
    let key = psio::to_key(&again.key());
    assert_eq!(chain.run(native_remove(&key)).error_text(), None);
    assert_eq!(
        check_with(&chain, &calling, &calling_token),
        (Some(CALLS_NOT_HELD.to_string()), true)
    );
    assert_eq!(
        check_with(&chain, &direct, &token),
        (Some(NOT_HELD.to_string()), false)
    );
    assert_eq!(
        check_with(&chain, &claim_of(&chain, [0u8; 8], b"a proof"), &token),
        (Some(NO_CODE.to_string()), false)
    );
    // NOTHING ELSE: no database.
    let opens = store(
        &mut chain,
        &checker(
            "(drop (call $kvOpen (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 1)))",
        ),
        0,
    );
    assert_eq!(check(&chain, id_of(&opens)).as_deref(), Some(NO_DATABASE));

    // ONE PROFILE. This checker returns true only where (a * b) + c of a
    // relaxed multiply-add is computed in two steps, as the strict profile
    // does: a = b = 1 + 2^-12 and c = -(1 + 2^-11) give exactly 0 in two
    // steps and 2^-24 fused. Stored under the performance version only, it
    // is still run strict.
    let strict_only = checker(
        "(if (i32.eqz (i32x4.extract_lane 0 (f32x4.relaxed_madd \
         (v128.const i32x4 0x3f800800 0 0 0) (v128.const i32x4 0x3f800800 0 0 0) \
         (v128.const i32x4 0xbf801000 0 0 0)))) \
         (then (call $setRetval (i32.const 0) (i32.const 1))))",
    );
    let profiled = store(&mut chain, &strict_only, 1);
    assert_eq!(check(&chain, id_of(&profiled)), None);

    // THE COUNT of different codes one check may run is the number in the
    // limits for proofs, the claim's own code included: with room for one,
    // code that calls other code is refused; with room for two it is taken.
    let through = store(&mut chain, &calls(id_of(&profiled), own), 0);
    let put_limits = |chain: &mut Chain, limits: &psibase::WasmConfigRow| {
        let put = native_put(&limits_key, &psio::to_pssz(limits));
        assert_eq!(chain.run(put).error_text(), None);
    };
    limits.numExecutionMemories = 1;
    put_limits(&mut chain, &limits);
    assert_eq!(check(&chain, id_of(&profiled)), None);
    assert_eq!(
        check(&chain, id_of(&through)).as_deref(),
        Some("exceeded maximum number of running services")
    );
    // (an id is counted before it is looked for: with no room, a call to
    // an id the chain does not hold is refused by the count)
    assert_eq!(
        check(&chain, id_of(&to_nothing)).as_deref(),
        Some("exceeded maximum number of running services")
    );
    limits.numExecutionMemories = 2;
    put_limits(&mut chain, &limits);
    assert_eq!(check(&chain, id_of(&through)), None);
    assert_eq!(
        check(&chain, id_of(&to_nothing)).as_deref(),
        Some(CALLS_NOT_HELD)
    );

    // V4. A MODULE THE LIMITS FOR PROOFS DO NOT ADMIT refuses every claim
    // that names it, though the chain holds it: it was stored under the
    // limits for transactions. Under limits that admit it, it is taken.
    let two_pages = wat::parse_str(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 2)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const 1))))"#,
    )
    .unwrap();
    let large = store(&mut chain, &two_pages, 0);
    assert_eq!(check(&chain, id_of(&large)), None);
    limits.vmOptions.max_pages = 1;
    put_limits(&mut chain, &limits);
    assert_eq!(
        check(&chain, id_of(&large)).as_deref(),
        Some(NOT_ADMITTED_FOR_PROOFS)
    );
    assert_eq!(check(&chain, id_of(&profiled)), None);
    limits.vmOptions.max_pages = psibase::WasmConfigRow::default().vmOptions.max_pages;
    put_limits(&mut chain, &limits);
    assert_eq!(check(&chain, id_of(&large)), None);

    // TWO VERSIONS of one code are one code: the same bytes stored under
    // version 0 and under version 1. The claim is taken while either row
    // is there, and refused when both are gone.
    let v0 = store(&mut chain, &checker(&returns(1)), 0);
    let v1 = store(&mut chain, &checker(&returns(1)), 1);
    assert_eq!(v0.codeHash, v1.codeHash);
    assert_eq!(check(&chain, id_of(&v0)), None);
    let key = psio::to_key(&v0.key());
    assert_eq!(chain.run(native_remove(&key)).error_text(), None);
    assert_eq!(check(&chain, id_of(&v0)), None);
    let key = psio::to_key(&v1.key());
    assert_eq!(chain.run(native_remove(&key)).error_text(), None);
    assert_eq!(check(&chain, id_of(&v0)).as_deref(), Some(NOT_HELD));

    // THE ENTRY, as the code is entered and as the trace has it: no
    // sender, the service its own id as a number, the method `verifySys`,
    // the arguments the packed `VerifyArgs`. The conformance module puts
    // the three words it was entered with and the size of its arguments
    // into what it returns (so its claim is refused: that is not `true`).
    let entered = psibase::code_id(
        &chain
            .block()
            .db
            .kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(conf()))
            .unwrap()
            .expect("the service's code row")
            .codeHash,
    );
    let mut proof = MAGIC.to_vec();
    proof.extend_from_slice(&8u32.to_le_bytes());
    let trx = claim_of(&chain, entered, &proof);
    let bc = chain.block();
    let (trace, result) = bc.verify_proof(&trx, 0, None, &[0u8; 32]);
    assert_eq!(result.err().map(|e| e.what()).as_deref(), Some(NOT_ACCEPTED));
    let signed = bc
        .signed_hash_of(
            trx.transaction.bytes(),
            &psibase::sha256(trx.transaction.bytes()),
        )
        .unwrap();
    let arguments = psio::to_pssz(&psibase::VerifyArgs {
        transactionHash: signed,
        claim: Claim {
            service: AccountNumber::new(u64::from_le_bytes(entered)),
            rawData: b"a key".to_vec(),
        },
        proof: proof.clone(),
    });
    let verify_sys = MethodNumber::from("verifySys");
    let root = &trace.action_traces[0];
    assert_eq!(
        (
            root.action.sender.value,
            root.action.service.value.to_le_bytes(),
            root.action.method,
            &root.action.rawData[..]
        ),
        (0, entered, verify_sys, &arguments[..])
    );
    let mut words = 0u64.to_le_bytes().to_vec();
    words.extend_from_slice(&entered);
    words.extend_from_slice(&verify_sys.value.to_le_bytes());
    words.extend_from_slice(&(arguments.len() as u32).to_le_bytes());
    assert_eq!(&root.raw_retval[..], &words[..]);
    drop(bc);

    // THE SAME LOOKUP ON A STATE THE NODE ONLY READS (no block is being
    // written): an id bound to code that is held, its hash and the version
    // of its row; bound to code that is gone; never bound; the zero id.
    use psinode_native::execution_context::code_of_id;
    let database = psinode_native::db::Database::new(
        chain.system_context.shared_database.clone(),
        chain.revision.clone(),
    );
    let _reading = database.start_read().unwrap();
    assert_eq!(
        code_of_id(&database, id_of(&profiled)).unwrap(),
        Some((profiled.codeHash, 1))
    );
    assert_eq!(
        code_of_id(&database, id_of(&large)).unwrap(),
        Some((large.codeHash, 0))
    );
    assert_eq!(code_of_id(&database, id_of(&v0)).unwrap(), None);
    assert_eq!(code_of_id(&database, [7u8; 8]).unwrap(), None);
    assert_eq!(code_of_id(&database, [0u8; 8]).unwrap(), None);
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
    // In verify mode by id the code is named by the id of its stored code
    // (doc/consensus/claims-build.md, 3.2): the same module, with no
    // account and no flag.
    let by_id = conf_id(&chain);
    let run_in = |chain: &Chain, mode: DbMode, data: Vec<u8>| -> Option<String> {
        let bc = chain.block();
        let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        let (sender, service) = if mode.verify_by_id() {
            (AccountNumber::default(), by_id)
        } else {
            (conf(), conf())
        };
        tc.exec_non_trx_action(
            0,
            Action {
                sender,
                service,
                method: MethodNumber::from("run"),
                rawData: data,
            },
        )
        .err()
        .map(|e| e.what())
    };
    // A 64-bit number of a script: its two halves, the low one first
    let wide = |value: u64| [U32(value as u32), U32((value >> 32) as u32)];
    // `call` (op 9) from the code named by id: as whom, to whom, with which
    // flags; the callee's script is `inner`
    let calls = |sender: u64, service: u64, flags: u64, inner: Vec<u8>| {
        let mut args = Vec::new();
        args.extend(wide(sender));
        args.extend(wide(service));
        args.extend(wide(MethodNumber::from("run").value));
        args.push(Bytes(inner));
        args.extend(wide(flags));
        args.push(U32(16));
        // (and it returns `true`, so what refuses is the call)
        script(&[(9, args), (10, vec![Bytes(vec![1])])])
    };
    const NO_SECTIONS: &str = "subjective sections are disabled during proof verification";
    const NOT_SUBJECTIVE: &str = "Sockets are only available during subjective execution";
    const NO_HANDLE: &str = "Invalid bucket";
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
            DbMode::verify_listed(),
            open(2, 1),
            Some("service may not open databases"),
        ),
        (
            "verify: service",
            DbMode::verify_listed(),
            open(0, 1),
            Some("service may not open databases"),
        ),
        (
            "verify: clockTimeGet",
            DbMode::verify_listed(),
            script(&[(5, vec![U32(0)])]),
            Some("clockGetTime cannot be called in a deterministic context"),
        ),
        (
            "verify: emitEvent",
            DbMode::verify_listed(),
            script(&[(29, vec![U32(0), Bytes(vec![1])])]),
            Some("events can only be emitted by a transaction"),
        ),
        // Verify code of either kind opens, commits and aborts no section
        // of the node's own data. FAULT (found by the second reading): the
        // three calls were answered in verify mode.
        (
            "verify: checkoutSubjective",
            DbMode::verify_listed(),
            script(&[(22, vec![])]),
            Some(NO_SECTIONS),
        ),
        (
            "verify: commitSubjective",
            DbMode::verify_listed(),
            script(&[(23, vec![])]),
            Some(NO_SECTIONS),
        ),
        (
            "verify: abortSubjective",
            DbMode::verify_listed(),
            script(&[(24, vec![])]),
            Some(NO_SECTIONS),
        ),
        // THE CODE A CLAIM NAMES BY ITS ID: what it is refused, each with
        // its text. It is accepted only where it returns `true`.
        (
            "by id: returns true",
            DbMode::verify(),
            script(&[(10, vec![Bytes(vec![1])])]),
            None,
        ),
        (
            "by id: returns nothing",
            DbMode::verify(),
            script(&[(10, vec![Bytes(vec![])])]),
            Some("the claim's code did not accept the proof"),
        ),
        (
            "by id: native",
            DbMode::verify(),
            open(2, 1),
            Some("service may not open databases"),
        ),
        (
            "by id: service",
            DbMode::verify(),
            open(0, 1),
            Some("service may not open databases"),
        ),
        (
            "by id: clockTimeGet",
            DbMode::verify(),
            script(&[(5, vec![U32(0)])]),
            Some("clockGetTime cannot be called in a deterministic context"),
        ),
        (
            "by id: getRandom",
            DbMode::verify(),
            script(&[(6, vec![U32(8)])]),
            Some("getRandom cannot be called in a deterministic context"),
        ),
        (
            "by id: setMaxCpuTime",
            DbMode::verify(),
            script(&[(7, wide(1).into())]),
            Some("setMaxCpuTime requires privileges"),
        ),
        (
            "by id: checkoutSubjective",
            DbMode::verify(),
            script(&[(22, vec![])]),
            Some(NO_SECTIONS),
        ),
        (
            "by id: commitSubjective",
            DbMode::verify(),
            script(&[(23, vec![])]),
            Some(NO_SECTIONS),
        ),
        (
            "by id: abortSubjective",
            DbMode::verify(),
            script(&[(24, vec![])]),
            Some(NO_SECTIONS),
        ),
        (
            "by id: socketOpen",
            DbMode::verify(),
            script(&[(25, vec![Bytes(vec![])])]),
            Some(NOT_SUBJECTIVE),
        ),
        (
            "by id: socketSend",
            DbMode::verify(),
            script(&[(26, vec![U32(0), Bytes(vec![]), U32(0)])]),
            Some(NOT_SUBJECTIVE),
        ),
        (
            "by id: socketSetFlags",
            DbMode::verify(),
            script(&[(27, vec![U32(0), U32(0), U32(0)])]),
            Some(NOT_SUBJECTIVE),
        ),
        (
            "by id: readFile",
            DbMode::verify(),
            script(&[(28, vec![Bytes(b"x".to_vec()), U32(0)])]),
            Some("Files are only available during subjective execution"),
        ),
        (
            "by id: emitEvent",
            DbMode::verify(),
            script(&[(29, vec![U32(0), Bytes(vec![1])])]),
            Some("events can only be emitted by a transaction"),
        ),
        // It has no database handle and can come by none: every call on a
        // handle finds none, nothing can be exported, and what it imports
        // is an empty list (a close of handle 0 after it finds no handle).
        (
            "by id: kvOpenAt",
            DbMode::verify(),
            script(&[(12, vec![U32(0), Bytes(vec![]), U32(1)])]),
            Some(NO_HANDLE),
        ),
        (
            "by id: kvClose",
            DbMode::verify(),
            script(&[(13, vec![U32(0)])]),
            Some(NO_HANDLE),
        ),
        (
            "by id: kvPut",
            DbMode::verify(),
            script(&[(
                16,
                vec![U32(0), Bytes(b"k".to_vec()), Bytes(b"v".to_vec()), U32(0)],
            )]),
            Some(NO_HANDLE),
        ),
        (
            "by id: kvRemove",
            DbMode::verify(),
            script(&[(17, vec![U32(0), Bytes(b"k".to_vec())])]),
            Some(NO_HANDLE),
        ),
        (
            "by id: kvGet",
            DbMode::verify(),
            script(&[(18, vec![U32(0), Bytes(b"k".to_vec()), U32(8), U32(0)])]),
            Some(NO_HANDLE),
        ),
        (
            "by id: kvRemoveRange",
            DbMode::verify(),
            script(&[(
                19,
                vec![U32(0), Bytes(vec![]), Bytes(vec![]), U32(0), U32(1)],
            )]),
            Some(NO_HANDLE),
        ),
        (
            "by id: kvScan",
            DbMode::verify(),
            script(&[(
                2,
                vec![
                    U32(0),
                    Bytes(vec![]),
                    Bytes(vec![]),
                    U32(0),
                    U32(64),
                    U32(1),
                    U32(8),
                ],
            )]),
            Some(NO_HANDLE),
        ),
        (
            "by id: exportHandles, a handle",
            DbMode::verify(),
            script(&[(14, vec![Bytes(psio::to_pssz(&vec![0u32]))])]),
            Some(NO_HANDLE),
        ),
        (
            "by id: exportHandles, none",
            DbMode::verify(),
            script(&[
                (14, vec![Bytes(psio::to_pssz(&Vec::<u32>::new()))]),
                (10, vec![Bytes(vec![1])]),
            ]),
            None,
        ),
        (
            "by id: importHandles",
            DbMode::verify(),
            script(&[(15, vec![U32(16)]), (10, vec![Bytes(vec![1])])]),
            None,
        ),
        (
            "by id: importHandles gives no handle",
            DbMode::verify(),
            script(&[(15, vec![U32(16)]), (13, vec![U32(0)])]),
            Some(NO_HANDLE),
        ),
        (
            "by id: kvGetStorageUsage",
            DbMode::verify(),
            script(&[(20, vec![U32(16)])]),
            Some("kvGetStorageUsage requires privileges"),
        ),
        // What it may call: verify code by its id, as itself; itself too.
        (
            "by id: calls itself",
            DbMode::verify(),
            calls(by_id.value, by_id.value, 0, script(&[(10, vec![Bytes(vec![1])])])),
            None,
        ),
        (
            "by id: calls as another sender",
            DbMode::verify(),
            calls(7, by_id.value, 0, script(&[])),
            Some("service is not authorized to call as another sender"),
        ),
        (
            "by id: calls an account",
            DbMode::verify(),
            calls(by_id.value, conf().value, 0, script(&[])),
            Some("verify code calls code this chain does not hold"),
        ),
        (
            "by id: a call in another run mode",
            DbMode::verify(),
            calls(by_id.value, by_id.value, 1, script(&[])),
            Some("Can only change run mode in a transaction"),
        ),
        (
            "by id: a call with a flag that is none",
            DbMode::verify(),
            calls(by_id.value, by_id.value, 99, script(&[])),
            Some("Invalid call flags: 99"),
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

// ── The claim gas record: native table 32 ──────────────────────────────────
//
// doc/consensus/claims-build.md, 4.2. The chain's limit for the proofs of
// one transaction and its charge for making one verify code ready, the
// pair that was in force before, and the block that changed it: one row,
// which a privileged service writes and the node holds to the record's
// rule (G1 to G5), and which is never removed.

/// The key of the record's row.
fn claim_gas_key() -> Vec<u8> {
    psio::to_key(&psibase::claim_gas_key())
}

/// The row of a record.
fn claim_gas_row(record: &psibase::claim_gas::Record) -> Vec<u8> {
    psio::to_pssz(&psibase::ClaimGasRow::of_record(record))
}

/// The row the chain holds, if it has one.
fn claim_gas_stored(chain: &Chain) -> Option<Vec<u8>> {
    chain
        .block()
        .db
        .kv_get_raw(psibase::DbId::Native, &claim_gas_key())
        .unwrap()
}

/// The record the node reads from the chain's state.
fn claim_gas_read(chain: &Chain) -> Result<psibase::claim_gas::Record, String> {
    psinode_native::native_functions::claim_gas_record(&chain.block().db).map_err(|e| e.what())
}

/// The number of the block the next run is in.
fn next_block(chain: &Chain) -> u32 {
    chain.block().current.borrow().header.blockNum
}

/// The privileged service puts the row of the record `make` gives for the
/// number of the block the put is in: what the run ended with.
fn put_claim_gas(
    chain: &mut Chain,
    make: impl Fn(u32) -> psibase::claim_gas::Record,
) -> Option<String> {
    let block = next_block(chain);
    let value = claim_gas_row(&make(block));
    chain.run(native_put(&claim_gas_key(), &value)).error_text()
}

/// A chain whose conformance service is privileged and has changed the
/// pair once, and the record since.
fn chain_with_a_changed_pair(name: &str) -> (Chain, psibase::claim_gas::Record) {
    use psibase::claim_gas::{changed, Pair, DEFAULT_RECORD};
    let mut chain = Chain::new(name);
    chain.set_privileged(true);
    let block = next_block(&chain);
    let to = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    let record = changed(&DEFAULT_RECORD, block, to);
    let error = put_claim_gas(&mut chain, |block| changed(&DEFAULT_RECORD, block, to));
    assert_eq!(error, None, "the first change");
    assert_eq!(claim_gas_stored(&chain), Some(claim_gas_row(&record)));
    (chain, record)
}

const CLAIM_GAS_FORMAT: &str = "ClaimGasRow has invalid format";
const CLAIM_GAS_KEY: &str = "ClaimGasRow has incorrect key";
const CLAIM_GAS_WITHOUT_PAIR: &str = "ClaimGasRow changes its record without its pair";
const CLAIM_GAS_TOO_SOON: &str = "the claim gas pair changed less than 1,048,576 blocks ago";
const CLAIM_GAS_NOT_RECORDED: &str = "ClaimGasRow does not record its change";
const CLAIM_GAS_REMOVED: &str = "the claim gas record is not removed";

/// A chain that never wrote the row is held to the default record: the
/// pair a chain boots with as both pairs, never changed.
#[test]
fn a_chain_with_no_claim_gas_row_is_held_to_the_default_record() {
    use psibase::claim_gas::{in_force, DEFAULT_PAIR, DEFAULT_RECORD};
    let chain = Chain::new("claim-gas-default");
    assert_eq!(
        claim_gas_stored(&chain),
        None,
        "the first block writes no row"
    );
    assert_eq!(claim_gas_read(&chain), Ok(DEFAULT_RECORD));
    // (whatever block a transaction names, and where it names none)
    let record = claim_gas_read(&chain).unwrap();
    assert_eq!(in_force(&record, Some(2)), DEFAULT_PAIR);
    assert_eq!(in_force(&record, None), DEFAULT_PAIR);
}

/// A privileged service changes the pair by putting the record changed in
/// the block of its put. The node reads the new record from the state
/// after; a transaction that names a block before the change is held to
/// the pair before it. The row is counted for storage as any row a service
/// writes.
#[test]
fn a_service_changes_the_claim_gas_pair_by_writing_its_record() {
    use psibase::claim_gas::{changed, in_force, Pair, DEFAULT_PAIR, DEFAULT_RECORD};
    let mut chain = Chain::new("claim-gas-change");
    chain.set_privileged(true);
    let none = psibase::StorageUsage {
        objectiveAdded: 0,
        objectiveRemoved: 0,
        writeOnlyAdded: 0,
        writeOnlyRemoved: 0,
    };
    let key = claim_gas_key();
    let block = next_block(&chain);
    let to = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    let record = changed(&DEFAULT_RECORD, block, to);
    let value = claim_gas_row(&record);
    assert_eq!((key.as_slice(), value.len()), (&[0u8, 32, 0][..], 36));
    let (trace, usage) = chain.run_usage(native_put(&key, &value));
    assert_eq!(trace.error_text(), None);
    assert_eq!(claim_gas_stored(&chain), Some(value.clone()));
    assert_eq!(claim_gas_read(&chain), Ok(record));
    assert_eq!(
        usage,
        psibase::StorageUsage {
            objectiveAdded: psibase::storage_cost(3, 36),
            ..none.clone()
        },
        "counted by its key and its value"
    );
    assert_eq!(in_force(&record, Some(block - 1)), DEFAULT_PAIR);
    assert_eq!(in_force(&record, Some(block)), to);
    assert_eq!(in_force(&record, None), to);
    // The same record again, a block later: taken, and nothing changes.
    assert_eq!(next_block(&chain), block + 1);
    let (trace, usage) = chain.run_usage(native_put(&key, &value));
    assert_eq!(trace.error_text(), None);
    assert_eq!(usage, none);
    assert_eq!(claim_gas_read(&chain), Ok(record));
    // A service without the privilege opens no write handle to `native`:
    // the record is as it was.
    chain.set_privileged(false);
    assert!(chain.run(native_put(&key, &value)).error_text().is_some());
    assert_eq!(claim_gas_read(&chain), Ok(record));
}

/// G1: the value is exactly a packing of the row, and that is looked at
/// before the key.
#[test]
fn a_claim_gas_row_of_another_form_is_refused() {
    use psibase::claim_gas::{changed, Pair, DEFAULT_RECORD};
    let mut chain = Chain::new("claim-gas-form");
    chain.set_privileged(true);
    let key = claim_gas_key();
    let to = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    let row = |chain: &Chain| claim_gas_row(&changed(&DEFAULT_RECORD, next_block(chain), to));
    type Spoil = fn(Vec<u8>) -> Vec<u8>;
    let forms: [(&str, Spoil); 4] = [
        ("one byte short", |row: Vec<u8>| row[..35].to_vec()),
        ("one byte more", |mut row: Vec<u8>| {
            row.push(0);
            row
        }),
        ("no bytes", |_: Vec<u8>| Vec::new()),
        ("other bytes", |_: Vec<u8>| b"junk".to_vec()),
    ];
    for (name, spoil) in forms {
        let value = spoil(row(&chain));
        let error = chain.run(native_put(&key, &value)).error_text();
        assert_eq!(error.as_deref(), Some(CLAIM_GAS_FORMAT), "{name}");
        assert_eq!(claim_gas_stored(&chain), None, "{name}");
    }
    let mut other_key = key.clone();
    other_key.push(0);
    let short = row(&chain)[..35].to_vec();
    let error = chain.run(native_put(&other_key, &short)).error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_FORMAT), "before the key");
    // The row whole is taken: only its bytes were at fault.
    let whole = row(&chain);
    assert_eq!(chain.run(native_put(&key, &whole)).error_text(), None);
    assert_eq!(claim_gas_stored(&chain), Some(whole));
}

/// G2: the key is the table's one key.
#[test]
fn a_claim_gas_row_under_another_key_is_refused() {
    use psibase::claim_gas::{changed, Pair, DEFAULT_RECORD};
    let mut chain = Chain::new("claim-gas-key");
    chain.set_privileged(true);
    let to = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    let row = |chain: &Chain| claim_gas_row(&changed(&DEFAULT_RECORD, next_block(chain), to));
    for (name, key) in [
        ("index 1", vec![0u8, 32, 1]),
        ("a byte after the index", vec![0, 32, 0, 0]),
        ("the table alone", vec![0, 32]),
    ] {
        let value = row(&chain);
        let error = chain.run(native_put(&key, &value)).error_text();
        assert_eq!(error.as_deref(), Some(CLAIM_GAS_KEY), "{name}");
        let there = chain
            .block()
            .db
            .kv_get_raw(psibase::DbId::Native, &key)
            .unwrap();
        assert_eq!(there, None, "{name}");
        assert_eq!(claim_gas_stored(&chain), None, "{name}");
    }
    // The same row under the table's key is taken.
    let value = row(&chain);
    assert_eq!(
        chain.run(native_put(&claim_gas_key(), &value)).error_text(),
        None
    );
    assert_eq!(claim_gas_stored(&chain), Some(value));
}

/// G3: a put that keeps the pair in force keeps the whole record. FAULT:
/// a row that makes the previous pair equal to the pair reads as a record
/// that never changed, and could then change again at once; a row that
/// moves the change block moves which pair a transaction is held to.
#[test]
fn the_claim_gas_record_does_not_change_without_its_pair() {
    use psibase::claim_gas::{Pair, Record, DEFAULT_RECORD};
    // No row: the default pair is in force.
    let mut chain = Chain::new("claim-gas-without-pair-none");
    chain.set_privileged(true);
    let other = Pair {
        limit: 1_000_000_000,
        setup: 50_000,
    };
    let cases: [(&str, &dyn Fn(u32) -> Record); 3] = [
        ("the default pair with a change block", &|block: u32| {
            Record {
                change_block: block,
                ..DEFAULT_RECORD
            }
        }),
        ("the default pair with another previous pair", &|_: u32| {
            Record {
                previous: other,
                ..DEFAULT_RECORD
            }
        }),
        ("both", &|block: u32| Record {
            previous: other,
            change_block: block,
            ..DEFAULT_RECORD
        }),
    ];
    for (name, make) in cases {
        let error = put_claim_gas(&mut chain, make);
        assert_eq!(error.as_deref(), Some(CLAIM_GAS_WITHOUT_PAIR), "{name}");
        assert_eq!(claim_gas_stored(&chain), None, "{name}");
    }
    // The default record as it is, is taken: the chain then has the row.
    assert_eq!(put_claim_gas(&mut chain, |_| DEFAULT_RECORD), None);
    assert_eq!(
        claim_gas_stored(&chain),
        Some(claim_gas_row(&DEFAULT_RECORD))
    );

    // A row: the pair changed once.
    let (mut chain, record) = chain_with_a_changed_pair("claim-gas-without-pair");
    let cases: [(&str, &dyn Fn(u32) -> Record); 3] = [
        ("the change block moved to this block", &|block: u32| {
            Record {
                change_block: block,
                ..record
            }
        }),
        ("the previous pair made equal to the pair", &|_: u32| {
            Record {
                previous: record.current,
                ..record
            }
        }),
        (
            "the record of a chain that never changed, with this pair",
            &|_: u32| Record {
                previous: record.current,
                change_block: 0,
                ..record
            },
        ),
    ];
    for (name, make) in cases {
        let error = put_claim_gas(&mut chain, make);
        assert_eq!(error.as_deref(), Some(CLAIM_GAS_WITHOUT_PAIR), "{name}");
        assert_eq!(
            claim_gas_stored(&chain),
            Some(claim_gas_row(&record)),
            "{name}"
        );
    }
}

/// G4: the pair changes once in 1,048,576 blocks, whatever it changes to.
/// Each put here is the record changed in the block of its put: only the
/// time is wrong. FAULT: a second change while transactions can still name
/// a block under the pair before the first would leave them held to a pair
/// their signers never read.
#[test]
fn the_claim_gas_pair_does_not_change_again_within_its_reach() {
    use psibase::claim_gas::{changed, Pair, DEFAULT_RECORD};
    let (mut chain, record) = chain_with_a_changed_pair("claim-gas-too-soon");
    let other = Pair {
        limit: 3_000_000_000,
        setup: 60_000,
    };
    for (name, to) in [
        ("another pair", other),
        ("back to the pair before", record.previous),
        (
            "another setup alone",
            Pair {
                setup: 70_000,
                ..record.current
            },
        ),
    ] {
        let error = put_claim_gas(&mut chain, |block| changed(&record, block, to));
        assert_eq!(error.as_deref(), Some(CLAIM_GAS_TOO_SOON), "{name}");
        assert_eq!(
            claim_gas_stored(&chain),
            Some(claim_gas_row(&record)),
            "{name}"
        );
    }

    // Twice in one block: the second put finds the record the first left.
    // The run fails, and the first change with it.
    let mut chain = Chain::new("claim-gas-twice");
    chain.set_privileged(true);
    let key = claim_gas_key();
    let block = next_block(&chain);
    let first = changed(&DEFAULT_RECORD, block, other);
    let second = changed(
        &first,
        block,
        Pair {
            limit: 4_000_000_000,
            setup: 60_000,
        },
    );
    let (first, second) = (claim_gas_row(&first), claim_gas_row(&second));
    let error = chain
        .run(native_puts(&[(&key, &first, 0), (&key, &second, 0)]))
        .error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_TOO_SOON));
    assert_eq!(claim_gas_stored(&chain), None);
    // The first change put twice in one run is one change.
    let first = claim_gas_row(&changed(&DEFAULT_RECORD, next_block(&chain), other));
    let error = chain
        .run(native_puts(&[(&key, &first, 0), (&key, &first, 0)]))
        .error_text();
    assert_eq!(error, None);
    assert_eq!(claim_gas_stored(&chain), Some(first));
}

/// G5: a put that changes the pair is the record changed in the block of
/// the put: the pair that was in force as its previous pair, that block as
/// its change block. FAULT: a change block in the past holds transactions
/// already signed under the old pair to the new one; one in the future
/// holds every transaction to the previous pair the row names.
#[test]
fn a_change_of_the_claim_gas_pair_is_recorded_in_its_row() {
    use psibase::claim_gas::{changed, Pair, Record, DEFAULT_RECORD};
    let mut chain = Chain::new("claim-gas-recorded");
    chain.set_privileged(true);
    let to = Pair {
        limit: 2_000_000_000,
        setup: 60_000,
    };
    let change = |block: u32| changed(&DEFAULT_RECORD, block, to);
    let cases: [(&str, &dyn Fn(u32) -> Record); 5] = [
        ("recorded one block back", &|block: u32| Record {
            change_block: block - 1,
            ..change(block)
        }),
        ("recorded one block on", &|block: u32| Record {
            change_block: block + 1,
            ..change(block)
        }),
        ("recorded in block 0", &|block: u32| Record {
            change_block: 0,
            ..change(block)
        }),
        ("another previous pair", &|block: u32| Record {
            previous: Pair { limit: 1, setup: 1 },
            ..change(block)
        }),
        ("the new pair as its own previous pair", &|block: u32| {
            Record {
                previous: to,
                ..change(block)
            }
        }),
    ];
    for (name, make) in cases {
        let error = put_claim_gas(&mut chain, make);
        assert_eq!(error.as_deref(), Some(CLAIM_GAS_NOT_RECORDED), "{name}");
        assert_eq!(claim_gas_stored(&chain), None, "{name}");
    }
    // The record changed in the block of the put is taken.
    let block = next_block(&chain);
    assert_eq!(put_claim_gas(&mut chain, &change), None);
    assert_eq!(
        claim_gas_stored(&chain),
        Some(claim_gas_row(&change(block)))
    );
}

/// A put whose condition does not hold writes nothing, and its row is held
/// to the rule all the same, as every row of `native` a service writes.
#[test]
fn a_put_of_the_claim_gas_row_is_checked_whether_or_not_its_condition_holds() {
    use psibase::claim_gas::{changed, Pair, DEFAULT_RECORD};
    let other = Pair {
        limit: 3_000_000_000,
        setup: 60_000,
    };
    let key = claim_gas_key();
    // A row is there, and the condition is "where there is none" (1).
    let (mut chain, record) = chain_with_a_changed_pair("claim-gas-condition");
    let stored = claim_gas_row(&record);
    let soon = claim_gas_row(&changed(&record, next_block(&chain), other));
    let error = chain.run(native_puts(&[(&key, &soon, 1)])).error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_TOO_SOON));
    let error = chain
        .run(native_puts(&[(&key, &b"junk"[..], 1)]))
        .error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_FORMAT));
    assert_eq!(claim_gas_stored(&chain), Some(stored.clone()));
    // No row is there, and the condition is "where there is one" (2).
    let mut chain = Chain::new("claim-gas-condition-none");
    chain.set_privileged(true);
    let error = chain
        .run(native_puts(&[(&key, &b"junk"[..], 2)]))
        .error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_FORMAT));
    let unrecorded = claim_gas_row(&changed(&DEFAULT_RECORD, 0, other));
    let error = chain
        .run(native_puts(&[(&key, &unrecorded, 2)]))
        .error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_NOT_RECORDED));
    // A row the rule takes, under that condition: no error, and no row.
    let taken = claim_gas_row(&changed(&DEFAULT_RECORD, next_block(&chain), other));
    assert_eq!(
        chain.run(native_puts(&[(&key, &taken, 2)])).error_text(),
        None
    );
    assert_eq!(claim_gas_stored(&chain), None);
}

/// The row is never removed, by its key or in a range: a chain that has
/// set a pair does not fall back to the default record.
#[test]
fn the_claim_gas_record_is_not_removed() {
    use psibase::claim_gas::DEFAULT_RECORD;
    let (mut chain, record) = chain_with_a_changed_pair("claim-gas-removed");
    let key = claim_gas_key();
    let stored = claim_gas_row(&record);
    let error = chain.run(native_remove(&key)).error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_REMOVED));
    assert_eq!(claim_gas_stored(&chain), Some(stored.clone()));
    let error = chain
        .run(native_remove_range(&[0, 32], &[0, 33]))
        .error_text();
    assert_eq!(error.as_deref(), Some(CLAIM_GAS_REMOVED), "in a range");
    assert_eq!(claim_gas_stored(&chain), Some(stored));
    assert_eq!(claim_gas_read(&chain), Ok(record));
    // Of a key that has no row nothing is asked, as everywhere in `native`.
    let mut chain = Chain::new("claim-gas-removed-none");
    chain.set_privileged(true);
    assert_eq!(chain.run(native_remove(&key)).error_text(), None);
    assert_eq!(claim_gas_read(&chain), Ok(DEFAULT_RECORD));
}

/// The rule itself, by the vector file's cases (`table.puts` of
/// `claim-gas.json`, which the node program written in C++ is to read
/// too), through the one function a put of the row calls: the row there,
/// the number of the block, the key and the value, and what the put ends
/// with. A test chain does not reach 1,048,576 blocks: the cases at the
/// reach are held here. Then the file's `change` cases, each as a put.
#[test]
fn a_put_of_the_claim_gas_row_is_as_the_vectors_say() {
    use psibase::claim_gas::{changed, Pair, Record};
    use psinode_native::native_functions::verify_claim_gas_put;
    let file: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../doc/consensus/vectors/claim-gas.json"
    ))
    .unwrap();
    let table = &file["table"];
    assert_eq!(table["number"].as_u64(), Some(32));
    assert_eq!(unhex(table["key"].as_str().unwrap()), claim_gas_key());
    assert_eq!(table["removed"].as_str(), Some(CLAIM_GAS_REMOVED));
    let bytes = |v: &serde_json::Value| unhex(v.as_str().unwrap());
    let mut failures = Vec::new();
    let mut texts = std::collections::BTreeMap::new();
    let mut accepted = 0;
    for case in table["puts"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let before = case["before"].as_str().map(unhex);
        let block = u32::try_from(case["block"].as_u64().unwrap()).unwrap();
        let result = verify_claim_gas_put(
            &bytes(&case["key"]),
            &bytes(&case["value"]),
            before.as_deref(),
            block,
        )
        .map_err(|e| e.what());
        let expected = match case["outcome"].as_str().unwrap() {
            "accepted" => Ok(()),
            "refused" => Err(case["why"].as_str().unwrap().to_string()),
            other => panic!("{name}: outcome {other}"),
        };
        if result != expected {
            failures.push(format!("{name}: {result:?}, the file: {expected:?}"));
        }
        match expected {
            Ok(()) => accepted += 1,
            Err(why) => *texts.entry(why).or_insert(0) += 1,
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let seen: Vec<&str> = texts.keys().map(String::as_str).collect();
    let mut all = vec![
        CLAIM_GAS_FORMAT,
        CLAIM_GAS_KEY,
        CLAIM_GAS_WITHOUT_PAIR,
        CLAIM_GAS_TOO_SOON,
        CLAIM_GAS_NOT_RECORDED,
    ];
    all.sort();
    assert_eq!(seen, all, "G1 to G5");
    assert!(accepted >= 11, "{accepted}");

    let n64 = |v: &serde_json::Value| v.as_str().unwrap().parse::<u64>().unwrap();
    let (mut may, mut may_not) = (0, 0);
    for case in file["change"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let before = Record {
            current: Pair {
                limit: n64(&case["limit"]),
                setup: n64(&case["setup"]),
            },
            previous: Pair {
                limit: n64(&case["previousLimit"]),
                setup: n64(&case["previousSetup"]),
            },
            change_block: u32::try_from(case["changeBlock"].as_u64().unwrap()).unwrap(),
        };
        let block = u32::try_from(case["block"].as_u64().unwrap()).unwrap();
        let to = Pair {
            limit: before.current.limit + 1,
            setup: before.current.setup,
        };
        let result = verify_claim_gas_put(
            &claim_gas_key(),
            &claim_gas_row(&changed(&before, block, to)),
            Some(claim_gas_row(&before).as_slice()),
            block,
        )
        .map_err(|e| e.what());
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                assert_eq!(result, Ok(()), "{name}");
                may += 1;
            }
            "refused" => {
                assert_eq!(result, Err(CLAIM_GAS_TOO_SOON.to_string()), "{name}");
                may_not += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert!(may >= 3 && may_not >= 3, "{may} and {may_not}");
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
    // (the code a claim names is the same module, named by its id)
    let by_id = conf_id(&chain);
    let run = |bc: &Rc<BlockContext>, mode: DbMode| -> Option<String> {
        let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), mode);
        let _session = bc.db.start_write(chain.writer.clone()).unwrap();
        let (sender, service) = if mode.verify_by_id() {
            (AccountNumber::default(), by_id)
        } else {
            (conf(), conf())
        };
        tc.exec_non_trx_action(
            0,
            Action {
                sender,
                service,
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
        ("verify", DbMode::verify_listed(), Some(REFUSED)),
        ("the code a claim names", DbMode::verify(), Some(REFUSED)),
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
