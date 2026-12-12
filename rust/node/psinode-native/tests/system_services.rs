//! The system services in Rust (`packages/system/<Name>/service-rs`), run
//! on the node: `db` (the rules of `open` with the texts of
//! `packages/system/Db/src/Db.cpp`, a handle it granted in use, the header
//! reads against the block log's rows) and `accounts` (its tables through
//! that `db`, its checks and their texts, its calls of an auth service).
//!
//! The chain is the one of `native_functions.rs` with the services beside
//! it: a `transact` that does nothing, the conformance service (which
//! calls `db` and uses the handle it is given), and the Rust services.
//! `tests/data/*-service.wasm` are the built services (each crate's
//! `build.sh` rebuilds its own; `db`'s stores it too).

mod common;
use common::Scratch;
use psibase::services::db::{BlockHeaderRead, BlockLogRange};
use psibase::{
    AccountNumber, Action, BlockHeader, Claim, CodeRow, DbId, GenesisActionData, GenesisService,
    MethodNumber, SignedTransaction, Transaction,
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

const DB_WASM: &[u8] = include_bytes!("data/db-service.wasm");
const ACCOUNTS_WASM: &[u8] = include_bytes!("data/accounts-service.wasm");
const AUTH_ANY_WASM: &[u8] = include_bytes!("data/auth-any-service.wasm");
const AUTH_NONE_WASM: &[u8] = include_bytes!("data/auth-none-service.wasm");
const CPU_LIMIT_WASM: &[u8] = include_bytes!("data/cpu-limit-service.wasm");
const CONFORMANCE_WASM: &[u8] = include_bytes!("../../conformance/native-conformance.wasm");
const MAGIC: &[u8] = b"PSICONF\x02";
const TRANSACT_WAT: &str = r#"
(module
  (memory 1)
  (func (export "called") (param i64 i64 i64 i32 i32)))
"#;

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

struct Chain {
    _scratch: Scratch,
    system_context: Rc<SystemContext>,
    writer: WriterPtr,
    revision: ConstRevisionPtr,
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
        let mut chain = Chain { _scratch: scratch, system_context, writer, revision };
        let service = |name: AccountNumber, flags: u64, code: Vec<u8>| GenesisService {
            service: name,
            flags,
            vmType: 0,
            vmVersion: 1,
            code,
        };
        let data = GenesisActionData {
            debug: None,
            memo: String::new(),
            services: vec![
                service(
                    psibase::TRANSACTION_SERVICE,
                    CodeRow::IS_PRIVILEGED,
                    wat::parse_str(TRANSACT_WAT).unwrap(),
                ),
                service(account("db"), CodeRow::IS_PRIVILEGED, DB_WASM.to_vec()),
                service(account("accounts"), 0, ACCOUNTS_WASM.to_vec()),
                service(account("auth-any"), 0, AUTH_ANY_WASM.to_vec()),
                service(account("auth-none"), 0, AUTH_NONE_WASM.to_vec()),
                service(
                    account("cpu-limit"),
                    CodeRow::IS_PRIVILEGED | CodeRow::ALLOW_SUBJECTIVE_MODE,
                    CPU_LIMIT_WASM.to_vec(),
                ),
                service(account("conformcap"), 0, CONFORMANCE_WASM.to_vec()),
                // (an account with the privilege, to open as)
                service(account("root"), CodeRow::IS_PRIVILEGED, CONFORMANCE_WASM.to_vec()),
            ],
        };
        let transaction = Transaction {
            tapos: Default::default(),
            actions: vec![Action { rawData: psio::to_pssz(&data), ..Default::default() }],
            claims: Vec::new(),
        };
        let trx = SignedTransaction {
            transaction: psio::pssz::Nested::new(&transaction).unwrap(),
            proofs: Vec::new(),
            subjectiveData: None,
        };
        let bc = chain.block();
        let (_, result) = bc.push_transaction(trx, false, true);
        result.map_err(|e| e.what()).expect("genesis");
        chain.finish(bc);
        chain
    }

    fn block(&self) -> Rc<BlockContext> {
        let bc =
            BlockContext::new(&self.system_context, self.revision.clone(), self.writer.clone(), true)
                .unwrap();
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        bc
    }

    fn finish(&mut self, bc: Rc<BlockContext>) {
        let (revision, _) =
            bc.write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None).unwrap();
        self.revision = revision;
    }

    /// One action in this mode, in a block of its own: its return value,
    /// or the text it failed with.
    fn act(&mut self, mode: DbMode, action: Action) -> Result<Vec<u8>, String> {
        let bc = self.block();
        let tc = TransactionContext::new(&bc, Rc::new(SignedTransaction::default()), mode);
        let session = bc.db.start_write(self.writer.clone()).unwrap();
        let result = tc.exec_non_trx_action(0, action);
        let trace = tc.take_trace();
        let answer = match result {
            Ok(()) => {
                session.commit().unwrap();
                Ok(trace.action_traces[0].raw_retval.clone().into())
            }
            Err(e) => {
                tc.set_failed();
                drop(session);
                Err(e.what())
            }
        };
        drop(tc);
        self.finish(bc);
        answer
    }

    /// An action of a transaction: its return value, or the text it
    /// failed with.
    fn call(&mut self, sender: &str, service: &str, method: &str, args: Vec<u8>) -> Result<Vec<u8>, String> {
        self.act(
            DbMode::transaction(),
            Action {
                sender: account(sender),
                service: account(service),
                method: MethodNumber::from(method),
                rawData: args.into(),
            },
        )
    }

    fn open(&mut self, sender: &str, db: DbId, prefix: &[u8], mode: u8) -> Result<Vec<u8>, String> {
        self.open_number(sender, db as u32, prefix, mode)
    }

    fn open_number(&mut self, sender: &str, db: u32, prefix: &[u8], mode: u8) -> Result<Vec<u8>, String> {
        self.act(
            DbMode::transaction(),
            Action {
                sender: account(sender),
                service: account("db"),
                method: MethodNumber::from("open"),
                rawData: psio::to_pssz(&(db, prefix.to_vec(), mode)).into(),
            },
        )
    }

    fn query<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(&mut self, method: &str, args: Vec<u8>) -> T {
        let answer = self
            .act(
                DbMode::rpc(),
                Action {
                    sender: account("conformcap"),
                    service: account("db"),
                    method: MethodNumber::from(method),
                    rawData: args.into(),
                },
            )
            .unwrap_or_else(|e| panic!("{method}: {e}"));
        psio::from_pssz(&answer).unwrap()
    }
}

fn key(name: &str) -> Vec<u8> {
    account(name).value.to_be_bytes().to_vec()
}

fn refused(result: Result<Vec<u8>, String>, text: &str) {
    refused_by("db", result, text)
}

fn refused_by(service: &str, result: Result<Vec<u8>, String>, text: &str) {
    let error = result.expect_err(text);
    assert!(
        error == format!("service '{service}' aborted with message: {text}"),
        "{error:?} is not the refusal {text:?}"
    );
}

#[test]
fn the_rules_of_open_and_their_texts() {
    let mut chain = Chain::new("db-open");
    let granted: Result<Vec<u8>, String> = Ok(psio::to_pssz(&0u32));
    let alice = key("alice");
    let mut bob_table = key("bob");
    bob_table.extend_from_slice(&[0x01, 0x02]);

    // service and writeOnly: written under the account, read under it and
    // under the other sub-accounts of its primary account
    for db in [DbId::Service, DbId::WriteOnly] {
        // (what the service lets through is the node's to answer: a
        // transaction reads no row of writeOnly)
        let read = if db == DbId::Service {
            granted.clone()
        } else {
            Err("subjective databases cannot be read in a deterministic context".to_string())
        };
        assert_eq!(chain.open("alice", db, &alice, 1), read);
        assert_eq!(chain.open("alice", db, &alice, 2), granted);
        assert_eq!(chain.open("alice", db, &alice, 3), read);
        refused(
            chain.open("alice", db, &bob_table, 2),
            "alice cannot write to another service's prefix: bob:258",
        );
        refused(
            chain.open("alice", db, &bob_table, 3),
            "alice cannot write to another service's prefix: bob:258",
        );
        refused(
            chain.open("alice", db, &key("bob"), 1),
            "alice cannot read from another service's prefix: bob",
        );
        refused(
            chain.open("alice", db, &alice[..7], 2),
            "alice cannot write to another service's prefix",
        );
        refused(chain.open("alice", db, &[], 1), "alice cannot read from another service's prefix");
        assert_eq!(chain.open("alice", db, &alice[..7], 1), read);
        let mut sibling = alice.clone();
        sibling[7] ^= 1;
        assert_eq!(chain.open("alice", db, &sibling, 1), read);
        refused(
            chain.open("alice", db, &sibling, 2),
            &format!(
                "alice cannot write to another service's prefix: {}",
                AccountNumber::new(account("alice").value ^ 1)
            ),
        );
    }

    // native: read by all, written by the privileged
    assert_eq!(chain.open("alice", DbId::Native, &[], 1), granted);
    refused(chain.open("alice", DbId::Native, &[], 2), "alice cannot write db native");
    refused(chain.open("conformcap", DbId::Native, &[], 3), "conformcap cannot write db native");
    assert_eq!(chain.open("root", DbId::Native, &[], 3), granted);

    // the block log and what proves blocks: the privileged, read only
    for (db, name) in [
        (DbId::BlockLog, "blockLog"),
        (DbId::BlockProof, "blockProof"),
        (DbId::BlockConfirm, "blockConfirm"),
        (DbId::ProducerChange, "producerChange"),
        (DbId::FirstBlock, "firstBlock"),
        (DbId::DeltaReveal, "deltaReveal"),
    ] {
        refused(chain.open("alice", db, &[], 1), &format!("alice cannot open db {name}"));
        refused(chain.open("alice", db, &[], 2), &format!("alice cannot open db {name}"));
        refused(chain.open("root", db, &[], 2), &format!("root cannot write db {name}"));
        refused(chain.open("root", db, &[], 3), &format!("root cannot write db {name}"));
    }
    refused(chain.open("merkle+1", DbId::BlockLog, &[], 1), "merkle+1 cannot open db blockLog");
    refused(chain.open("merkle+1", DbId::BlockProof, &[], 2), "merkle+1 cannot write db blockProof");

    // an index thread's database: read only, by the read rule of `service`
    for (db, name) in
        [(DbId::Events1, "events1"), (DbId::Events2, "events2"), (DbId::Events3, "events3")]
    {
        refused(chain.open("alice", db, &alice, 2), &format!("alice cannot write db {name}"));
        refused(chain.open("alice", db, &alice, 3), &format!("alice cannot write db {name}"));
        refused(
            chain.open("alice", db, &bob_table, 1),
            "alice cannot read from another service's prefix: bob:258",
        );
    }

    // everything else is another service's to give
    for (db, name) in [
        (DbId::PrevAuthServices, "5"),
        (DbId::Subjective, "subjective"),
        (DbId::NativeSubjective, "nativeSubjective"),
        (DbId::Session, "session"),
        (DbId::NativeSession, "nativeSession"),
        (DbId::Temporary, "temporary"),
    ] {
        refused(chain.open("root", db, &[], 1), &format!("root cannot open db {name}"));
    }
    // a number that is no database
    for db in [6u32, 16, 20, 63, 69, 100, u32::MAX] {
        refused(chain.open_number("root", db, &[], 1), &format!("root cannot open db {db}"));
    }
}

/// A script of the conformance service
#[derive(Default)]
struct Script(Vec<u8>);

impl Script {
    fn new() -> Script {
        Script(MAGIC.to_vec())
    }
    fn u32(mut self, value: u32) -> Script {
        self.0.extend_from_slice(&value.to_le_bytes());
        self
    }
    fn u64(mut self, value: u64) -> Script {
        self.0.extend_from_slice(&value.to_le_bytes());
        self
    }
    fn bytes(self, bytes: &[u8]) -> Script {
        let mut script = self.u32(bytes.len() as u32);
        script.0.extend_from_slice(bytes);
        script
    }
    /// db::open of this prefix of `service`, read and write, and the
    /// handles it exported taken (16 bytes of them)
    fn open(self, prefix: &[u8]) -> Script {
        self.u32(9)
            .u64(account("conformcap").value)
            .u64(account("db").value)
            .u64(MethodNumber::from("open").value)
            .bytes(&psio::to_pssz(&(DbId::Service, prefix.to_vec(), 3u8)))
            .u64(0)
            .u32(4)
            .u32(15)
            .u32(16)
    }
}

#[test]
fn a_handle_it_granted_is_the_callers_to_use() {
    let mut chain = Chain::new("db-handle");
    let prefix = key("conformcap");
    let run = |chain: &mut Chain, script: Script| {
        chain
            .act(
                DbMode::transaction(),
                Action {
                    sender: account("conformcap"),
                    service: account("conformcap"),
                    method: MethodNumber::from("run"),
                    rawData: script.0.into(),
                },
            )
            .unwrap()
    };
    // The call's answer (its size, the index 0) and the exported handles
    let out = run(&mut chain, Script::new().open(&prefix));
    assert_eq!(out[..12], [4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], "{out:?}");
    let size = u64::from_le_bytes(out[12..20].try_into().unwrap()) as usize;
    let handles: Vec<u32> = psio::from_pssz(&out[20..20 + size]).unwrap();
    assert_eq!(handles.len(), 1);
    // A row put through the handle, and read through one granted again
    let out = run(
        &mut chain,
        Script::new().open(&prefix).u32(16).u32(handles[0]).bytes(b"k").bytes(b"value").u32(0),
    );
    assert_eq!(out[36..44], (-1i64).to_le_bytes(), "no row was there: {out:?}");
    let out = run(
        &mut chain,
        Script::new().open(&prefix).u32(18).u32(handles[0]).bytes(b"k").u32(5).u32(0),
    );
    assert_eq!(out[36..44], 5u64.to_le_bytes(), "{out:?}");
    assert_eq!(&out[44..49], b"value");
    // The row is under the prefix asked for
    let bc = chain.block();
    let mut at = prefix.clone();
    at.push(b'k');
    assert_eq!(bc.db.kv_get_raw(DbId::Service, &at).unwrap().as_deref(), Some(&b"value"[..]));
}

#[test]
fn the_header_reads_are_the_block_logs() {
    let mut chain = Chain::new("db-headers");
    for _ in 0..6 {
        let bc = chain.block();
        chain.finish(bc);
    }
    // What the log holds, read from under the service
    let bc = chain.block();
    let mut rows: Vec<(u32, Vec<u8>)> = Vec::new();
    for block_num in 0..64u32 {
        if let Some(row) = bc.db.kv_get_raw(DbId::BlockLog, &block_num.to_be_bytes()).unwrap() {
            rows.push((block_num, row.to_vec()));
        }
    }
    drop(bc);
    assert!(rows.len() >= 7, "{} rows", rows.len());
    let first = rows[0].0;
    let last = rows.last().unwrap().0;
    let expected: Vec<BlockHeaderRead> = rows
        .iter()
        .map(|(_, row)| {
            assert_eq!(row[0], 1);
            let size = u32::from_le_bytes(row[1..5].try_into().unwrap()) as usize;
            let header = row[5..5 + size].to_vec();
            BlockHeaderRead {
                id: psibase::block_id(&psio::from_pssz::<BlockHeader>(&header).unwrap()),
                header,
                size: row.len() as u32,
            }
        })
        .collect();

    // (each query makes a block of its own, after `last`)
    let range: Option<BlockLogRange> = chain.query("blockRange", Vec::new());
    let range = range.unwrap();
    assert_eq!(range.first, first);
    assert_eq!(range.last, last);

    for (i, (block_num, _)) in rows.iter().enumerate() {
        let one: Option<BlockHeaderRead> = chain.query("blockHeader", psio::to_pssz(&(*block_num,)));
        assert_eq!(one.as_ref(), Some(&expected[i]), "block {block_num}");
    }
    let none: Option<BlockHeaderRead> = chain.query("blockHeader", psio::to_pssz(&(1_000_000u32,)));
    assert_eq!(none, None);

    let all: Vec<BlockHeaderRead> = chain.query("blockHeaders", psio::to_pssz(&(first, 7u32)));
    assert_eq!(all, expected[..7]);
    let some: Vec<BlockHeaderRead> = chain.query("blockHeaders", psio::to_pssz(&(first + 2, 3u32)));
    assert_eq!(some, expected[2..5]);
    let none: Vec<BlockHeaderRead> = chain.query("blockHeaders", psio::to_pssz(&(first, 0u32)));
    assert!(none.is_empty());
    let none: Vec<BlockHeaderRead> = chain.query("blockHeaders", psio::to_pssz(&(1_000_000u32, 5u32)));
    assert!(none.is_empty());

    // To the newest block: its id is the status row's, not the next block's
    let to_end: Vec<BlockHeaderRead> = chain.query("blockHeaders", psio::to_pssz(&(first, 1024u32)));
    assert!(to_end.len() > rows.len());
    for pair in to_end.windows(2) {
        let next: BlockHeader = psio::from_pssz(&pair[1].header).unwrap();
        assert_eq!(next.previous, pair[0].id);
    }
    let newest = to_end.last().unwrap();
    assert_eq!(newest.id, psibase::block_id(&psio::from_pssz::<BlockHeader>(&newest.header).unwrap()));

    // A transaction is given no header
    let error = chain
        .act(
            DbMode::transaction(),
            Action {
                sender: account("alice"),
                service: account("db"),
                method: MethodNumber::from("blockRange"),
                rawData: Vec::new().into(),
            },
        )
        .unwrap_err();
    println!("in a transaction: {error}");
}

// ---------------------------------------------------------------------
// accounts

use psibase::services::accounts::{Account, NewAccountMode};

fn acc(chain: &mut Chain, sender: &str, method: &str, args: Vec<u8>) -> Result<Vec<u8>, String> {
    chain.call(sender, "accounts", method, args)
}

fn new_account(chain: &mut Chain, sender: &str, name: &str, auth: &str, mode: NewAccountMode) -> Result<Vec<u8>, String> {
    acc(chain, sender, "newAccount", psio::to_pssz(&(account(name), account(auth), mode)))
}

fn get_account(chain: &mut Chain, name: &str) -> Option<(AccountNumber, AccountNumber, u64, u32)> {
    let answer = acc(chain, "alice", "getAccount", psio::to_pssz(&(account(name),))).unwrap();
    let row: Option<Account> = psio::from_pssz(&answer).unwrap();
    row.map(|row| (row.accountNum, row.authService, row.authSequence, row.txSequence))
}

#[test]
fn accounts_its_rows_checks_and_texts() {
    let mut chain = Chain::new("accounts");
    let yes: Result<Vec<u8>, String> = Ok(psio::to_pssz(&true));
    let no: Result<Vec<u8>, String> = Ok(psio::to_pssz(&false));
    let nothing: Result<Vec<u8>, String> = Ok(Vec::new());
    let no_refusal = |result: Result<Vec<u8>, String>, text: &str| refused_by("accounts", result, text);
    use NewAccountMode::*;

    no_refusal(new_account(&mut chain, "accounts", "alice", "auth-any", RequireNew), "not started");

    // init: every account with code, under auth-delg; a second init changes nothing
    assert_eq!(acc(&mut chain, "alice", "init", Vec::new()), nothing);
    for name in ["transact", "db", "accounts", "auth-any", "auth-none", "cpu-limit", "conformcap", "root"] {
        assert_eq!(
            get_account(&mut chain, name),
            Some((account(name), account("auth-delg"), 0, 0)),
            "{name}"
        );
    }
    assert_eq!(get_account(&mut chain, "alice"), None);
    assert_eq!(acc(&mut chain, "alice", "init", Vec::new()), nothing);
    // The rows as they lie in the service database: status (table 0, a
    // singleton) and one account (table 1)
    let bc = chain.block();
    let mut key = account("accounts").value.to_be_bytes().to_vec();
    key.extend_from_slice(&[0, 0, 0]);
    assert_eq!(
        bc.db.kv_get_raw(DbId::Service, &key).unwrap().as_deref(),
        Some(&psio::to_pssz(&(8u32,))[..])
    );
    let mut key = account("accounts").value.to_be_bytes().to_vec();
    key.extend_from_slice(&[0, 1, 0]);
    key.extend_from_slice(&account("db").value.to_be_bytes());
    assert_eq!(
        bc.db.kv_get_raw(DbId::Service, &key).unwrap().as_deref(),
        Some(&psio::to_pssz(&(account("db"), account("auth-delg"), 0u64, 0u32))[..])
    );
    drop(bc);

    // newAccount: the name checks, in order
    no_refusal(
        acc(&mut chain, "accounts", "newAccount", psio::to_pssz(&(AccountNumber::new(0), account("auth-any"), RequireNew))),
        "invalid account name",
    );
    no_refusal(
        new_account(&mut chain, "bob", "alice", "auth-any", RequireNew),
        "account name must be at least 8 characters: alice",
    );
    no_refusal(
        new_account(&mut chain, "bob", "x-provider", "auth-any", RequireNew),
        "The 'x-' account prefix is reserved for infrastructure providers",
    );
    no_refusal(
        new_account(&mut chain, "bob", "longname+1", "auth-any", RequireNew),
        "Subaccounts can only be created by the primary account",
    );
    no_refusal(new_account(&mut chain, "bob", "longname1", "nobody", RequireNew), "unknown auth service");
    assert_eq!(new_account(&mut chain, "accounts", "alice", "auth-any", RequireNew), yes);
    assert_eq!(new_account(&mut chain, "bob", "longname1", "auth-any", RequireNew), yes);
    assert_eq!(new_account(&mut chain, "longname1", "longname1+1", "auth-any", RequireNew), yes);
    assert_eq!(get_account(&mut chain, "alice"), Some((account("alice"), account("auth-any"), 0, 0)));

    // an account that exists
    no_refusal(new_account(&mut chain, "accounts", "alice", "auth-any", RequireNew), "account already exists");
    no_refusal(new_account(&mut chain, "accounts", "alice", "auth-none", MatchExisting), "account already exists");
    assert_eq!(new_account(&mut chain, "accounts", "alice", "auth-any", MatchExisting), no);
    assert_eq!(new_account(&mut chain, "accounts", "alice", "auth-none", KeepExisting), no);
    // (the name checks come before the look for the row)
    no_refusal(
        new_account(&mut chain, "bob", "alice", "auth-any", KeepExisting),
        "account name must be at least 8 characters: alice",
    );

    // preapproveAcc
    no_refusal(acc(&mut chain, "bob", "preapproveAcc", psio::to_pssz(&(account("carol"),))), "unauthorized");
    no_refusal(
        acc(&mut chain, "bob", "preapproveAcc", psio::to_pssz(&(account("x-carol"),))),
        "The 'x-' account prefix is reserved for infrastructure providers",
    );
    no_refusal(
        acc(&mut chain, "bob", "preapproveAcc", psio::to_pssz(&(account("alice+2"),))),
        "subaccount alice+2 can only be created by alice",
    );
    assert_eq!(acc(&mut chain, "namemarket", "preapproveAcc", psio::to_pssz(&(account("carol"),))), nothing);

    // exists, getAuthOf
    assert_eq!(acc(&mut chain, "bob", "exists", psio::to_pssz(&(account("alice"),))), yes);
    assert_eq!(acc(&mut chain, "bob", "exists", psio::to_pssz(&(account("zed"),))), no);
    assert_eq!(
        acc(&mut chain, "bob", "getAuthOf", psio::to_pssz(&(account("alice"),))),
        Ok(psio::to_pssz(&account("auth-any")))
    );
    no_refusal(
        acc(&mut chain, "bob", "getAuthOf", psio::to_pssz(&(account("zed"),))),
        "account zed does not exist",
    );

    // useTxSeq
    no_refusal(
        acc(&mut chain, "bob", "useTxSeq", psio::to_pssz(&(account("alice"), 1u32))),
        "only transact may use a transaction sequence",
    );
    assert_eq!(
        acc(&mut chain, "transact", "useTxSeq", psio::to_pssz(&(account("alice"), 5u32))),
        Ok(psio::to_pssz(&account("auth-any")))
    );
    for sequence in [5u32, 2] {
        no_refusal(
            acc(&mut chain, "transact", "useTxSeq", psio::to_pssz(&(account("alice"), sequence))),
            &format!("transaction sequence {sequence} is not above the last of alice, 5: this or a later transaction of the account was applied"),
        );
    }
    no_refusal(
        acc(&mut chain, "transact", "useTxSeq", psio::to_pssz(&(account("zed"), 1u32))),
        "account zed does not exist",
    );
    assert_eq!(get_account(&mut chain, "alice"), Some((account("alice"), account("auth-any"), 0, 5)));

    // setAuthServ asks the auth service (canAuthUserSys), then counts
    assert_eq!(acc(&mut chain, "alice", "setAuthServ", psio::to_pssz(&(account("auth-none"),))), nothing);
    assert_eq!(get_account(&mut chain, "alice"), Some((account("alice"), account("auth-none"), 1, 5)));
    no_refusal(
        acc(&mut chain, "zed", "setAuthServ", psio::to_pssz(&(account("auth-none"),))),
        "account zed does not exist",
    );
    // incAuthSeq: the account's auth service only
    assert_eq!(acc(&mut chain, "bob", "incAuthSeq", psio::to_pssz(&(account("alice"),))), nothing);
    assert_eq!(get_account(&mut chain, "alice"), Some((account("alice"), account("auth-none"), 1, 5)));
    assert_eq!(acc(&mut chain, "auth-none", "incAuthSeq", psio::to_pssz(&(account("alice"),))), nothing);
    assert_eq!(get_account(&mut chain, "alice"), Some((account("alice"), account("auth-none"), 2, 5)));

    // freeze and unfreeze
    let both = psio::to_pssz(&(vec![account("longname1")], Some("why".to_string())));
    no_refusal(acc(&mut chain, "bob", "freeze", both.clone()), "unauthorized");
    no_refusal(acc(&mut chain, "bob", "unfreeze", both.clone()), "unauthorized");
    no_refusal(
        acc(&mut chain, "accounts", "freeze", psio::to_pssz(&(vec![account("zed")], None::<String>))),
        "account zed does not exist",
    );
    assert_eq!(acc(&mut chain, "accounts", "freeze", both.clone()), nothing);
    assert_eq!(get_account(&mut chain, "longname1"), Some((account("longname1"), account("auth-none"), 1, 0)));
    assert_eq!(acc(&mut chain, "accounts", "freeze", both.clone()), nothing);
    assert_eq!(get_account(&mut chain, "longname1"), Some((account("longname1"), account("auth-none"), 1, 0)));
    assert_eq!(acc(&mut chain, "accounts", "unfreeze", both.clone()), nothing);
    assert_eq!(get_account(&mut chain, "longname1"), Some((account("longname1"), account("auth-any"), 2, 0)));
    assert_eq!(acc(&mut chain, "accounts", "unfreeze", both), nothing);
    assert_eq!(get_account(&mut chain, "longname1"), Some((account("longname1"), account("auth-any"), 2, 0)));
}

#[test]
fn the_small_services_answer() {
    let mut chain = Chain::new("small-services");
    let list = psio::to_pssz(&(account("alice"), vec![account("bob"), account("alice")]));
    let other = psio::to_pssz(&(account("alice"), vec![account("bob")]));
    assert_eq!(chain.call("x", "auth-any", "isAuthSys", list.clone()), Ok(psio::to_pssz(&true)));
    assert_eq!(chain.call("x", "auth-any", "isAuthSys", other.clone()), Ok(psio::to_pssz(&false)));
    assert_eq!(chain.call("x", "auth-any", "isRejectSys", list.clone()), Ok(psio::to_pssz(&true)));
    assert_eq!(chain.call("x", "auth-any", "isRejectSys", other), Ok(psio::to_pssz(&false)));
    assert_eq!(chain.call("x", "auth-none", "isAuthSys", list.clone()), Ok(psio::to_pssz(&false)));
    assert_eq!(chain.call("x", "auth-none", "isRejectSys", list), Ok(psio::to_pssz(&true)));
    let user = psio::to_pssz(&(account("alice"),));
    for service in ["auth-any", "auth-none"] {
        assert_eq!(chain.call("x", service, "canAuthUserSys", user.clone()), Ok(Vec::new()));
        assert_eq!(
            chain.call("x", service, "getDlgsSys", user.clone()),
            Ok(psio::to_pssz(&Vec::<AccountNumber>::new()))
        );
    }
    refused_by(
        "cpu-limit",
        chain.call("alice", "cpu-limit", "setCpuLimit", psio::to_pssz(&(Some(1_000_000_000u64),))),
        "Unauthorized call to setCpuLimit",
    );
    assert_eq!(
        chain.call("vserver", "cpu-limit", "setCpuLimit", psio::to_pssz(&(None::<u64>,))),
        Ok(Vec::new())
    );
    assert_eq!(
        chain.call("vserver", "cpu-limit", "setCpuLimit", psio::to_pssz(&(Some(10_000_000_000u64),))),
        Ok(Vec::new())
    );
    // The clock is not a transaction's
    let error = chain.call("transact", "cpu-limit", "getCpuTime", Vec::new()).unwrap_err();
    assert_eq!(error, "clockGetTime cannot be called in a deterministic context");
    let time = chain
        .act(
            DbMode::rpc(),
            Action {
                sender: account("transact"),
                service: account("cpu-limit"),
                method: MethodNumber::from("getCpuTime"),
                rawData: Vec::new().into(),
            },
        )
        .unwrap();
    assert_eq!(time.len(), 8);
}
