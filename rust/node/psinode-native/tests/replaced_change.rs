//! A change of consensus changes one thing, and there is one at a time
//! (doc/consensus/header-v2.md, L5 and L6), with every header made by a real block context: what a block
//! announces when it is asked for a change of the producers and of the
//! verify services, or for a change of the verify services while a change
//! is pending; which writes of a service fail; and what
//! `BlockHeaderState::next` makes of a header.
//!
//! The chain: a genesis block with a `transact` that does nothing and the
//! conformance service (`rust/node/conformance`), privileged, which
//! writes the native rows a script names as `setcode` and `producers` do on
//! a chain: the status row with a pending consensus, a code row with the
//! verify flag, the code itself. The writes go through the native functions
//! (`kvPut` on the native database in a transaction), so the block context
//! learns of them as on a chain (`modified_auth_accounts`). The blocks are
//! produced by a `ForkDb` (`start_block`, `finish_block`), as a producer
//! makes them.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, BlockHeader, BlockInfo, BlockTime, CftConsensus, Claim, CodeByHashRow,
    CodeRow, Consensus, ConsensusData, DbId, GenesisActionData, GenesisService, MethodNumber,
    PendingConsensus, Producer, SignedTransaction, StatusRow, Transaction,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::{Database, SharedDatabase};
use psinode_native::db_mode::DbMode;
use psinode_native::fork_db::{BlockHeaderState, ForkDb};
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::TransactionContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;

const CONFORMANCE_WASM: &[u8] = include_bytes!("../../conformance/native-conformance.wasm");

/// A `transact` that accepts every call and does nothing (the `startBlock`
/// transaction of each block included).
const TRANSACT_WAT: &str = r#"
(module
  (memory 1)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "processTransaction") (param i32 i32)))
"#;

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

fn conf() -> AccountNumber {
    account("conformcap")
}

/// The code of a verify service: a module that does nothing, different
/// for each `tag`.
fn verify_code(tag: u32) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module (memory 1) (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024)) (func (export "called") (param i64 i64 i64 i32 i32)) (func (export "tag") (result i32) (i32.const {tag})))"#
    ))
    .unwrap()
}

struct Producing {
    _scratch: Scratch,
    system_context: Rc<SystemContext>,
    shared: SharedDatabase,
    chain: ForkDb,
    /// What `kvOpen` returns to a script that opens one database.
    handle: u32,
    time: u32,
}

/// One write of a script.
enum Put {
    Status(StatusRow),
    Code(CodeRow),
    CodeByHash(CodeByHashRow),
    /// The removal of an account's code row.
    RemoveCode(AccountNumber),
}

impl Producing {
    fn new(name: &str) -> Producing {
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
        let chain = ForkDb::new(system_context.clone()).unwrap();
        let mut node = Producing {
            _scratch: scratch,
            system_context,
            shared,
            chain,
            handle: 0,
            time: 1,
        };
        node.genesis();
        node
    }

    /// Producer `a`; nothing after block 2 is irreversible, so a change
    /// of the producers stays pending.
    fn start(&mut self) -> Rc<BlockContext> {
        self.start_with(2)
    }

    /// `irreversible`: what the producer has as its irreversible block
    /// when it starts the block.
    fn start_with(&mut self, irreversible: u32) -> Rc<BlockContext> {
        self.time += 1;
        self.chain
            .start_block(
                BlockTime::from_ticks(self.time),
                account("a"),
                0,
                irreversible,
            )
            .unwrap();
        self.chain.get_block_context().unwrap().clone()
    }

    fn genesis(&mut self) {
        let transact = wat::parse_str(TRANSACT_WAT).unwrap();
        let service = |name: AccountNumber, flags: u64, code: &[u8]| {
            GenesisService::of_module(name, flags, 1, code)
        };
        let data = GenesisActionData {
            debug: None,
            memo: String::new(),
            services: vec![
                service(
                    psibase::TRANSACTION_SERVICE,
                    CodeRow::IS_PRIVILEGED,
                    &transact,
                ),
                service(conf(), CodeRow::IS_PRIVILEGED, CONFORMANCE_WASM),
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
        let bc = self.start();
        let (trace, result) = bc.push_transaction(trx, false, true);
        result.unwrap_or_else(|e| panic!("genesis: {e}\n{trace}"));
        drop(bc);
        let state = self.chain.finish_block().expect("the genesis block");
        assert_eq!(state.block_num(), 2);
    }

    /// Runs a script of the conformance service in the block being built,
    /// as a transaction's action runs. Returns what the script returned.
    fn run(&self, bc: &Rc<BlockContext>, data: Vec<u8>) -> Vec<u8> {
        self.try_run(bc, data)
            .unwrap_or_else(|e| panic!("script: {e}"))
    }

    /// The same; a script that fails gives its error and writes nothing.
    fn try_run(&self, bc: &Rc<BlockContext>, data: Vec<u8>) -> Result<Vec<u8>, String> {
        let tc = TransactionContext::new(
            bc,
            Rc::new(SignedTransaction::default()),
            DbMode::transaction(),
        );
        let session = bc.db.start_write(self.chain.writer().clone()).unwrap();
        let result = tc.exec_non_trx_action(
            0,
            Action {
                sender: conf(),
                service: conf(),
                method: MethodNumber::from("run"),
                rawData: data,
            },
        );
        let trace = tc.take_trace();
        if let Err(e) = result {
            tc.set_failed();
            drop(session);
            return Err(e.what().to_string());
        }
        session.commit().unwrap();
        Ok(trace.action_traces[0].raw_retval.clone())
    }

    /// Writes rows of the native database from inside the block being
    /// built, through `kvPut`.
    fn put(&mut self, bc: &Rc<BlockContext>, rows: &[Put]) {
        self.try_put(bc, rows)
            .unwrap_or_else(|e| panic!("script: {e}"))
    }

    /// The same; the error of a write that fails (none of the rows is
    /// then written).
    fn try_put(&mut self, bc: &Rc<BlockContext>, rows: &[Put]) -> Result<(), String> {
        let u32le = |v: u32| v.to_le_bytes();
        let bytes = |data: &mut Vec<u8>, b: &[u8]| {
            data.extend_from_slice(&(b.len() as u32).to_le_bytes());
            data.extend_from_slice(b);
        };
        // kvOpen(native, no prefix, read and write)
        let mut open = b"PSICONF\x02".to_vec();
        open.extend_from_slice(&u32le(11));
        open.extend_from_slice(&u32le(DbId::Native as u32));
        bytes(&mut open, &[]);
        open.extend_from_slice(&u32le(3));
        if self.handle == 0 {
            // What handle a script's first kvOpen gets.
            let returned = self.run(bc, open.clone());
            self.handle = u32::from_le_bytes(returned[..4].try_into().unwrap());
        }
        let mut data = open;
        for row in rows {
            let (key, value) = match row {
                Put::Status(row) => (psio::to_key(&psibase::status_key()), psio::to_pssz(row)),
                Put::Code(row) => (psio::to_key(&row.key()), psio::to_pssz(row)),
                Put::CodeByHash(row) => (psio::to_key(&row.key()), psio::to_pssz(row)),
                Put::RemoveCode(account) => {
                    data.extend_from_slice(&u32le(17));
                    data.extend_from_slice(&u32le(self.handle));
                    bytes(&mut data, &psio::to_key(&psibase::code_key(*account)));
                    continue;
                }
            };
            data.extend_from_slice(&u32le(16));
            data.extend_from_slice(&u32le(self.handle));
            bytes(&mut data, &key);
            bytes(&mut data, &value);
            data.extend_from_slice(&u32le(0));
        }
        self.try_run(bc, data).map(|_| ())
    }

    /// The status row with a consensus pending from the block being
    /// built: the current one as `change` leaves it.
    fn ask(bc: &Rc<BlockContext>, change: impl FnOnce(&mut Consensus)) -> Put {
        let mut status: StatusRow = bc
            .db
            .kv_get(StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap();
        let mut consensus = status.consensus.current.clone();
        change(&mut consensus);
        status.consensus.next = Some(PendingConsensus {
            consensus,
            blockNum: status.current.blockNum,
        });
        Put::Status(status)
    }

    /// The rows that make `name` a verify service with `code`.
    fn verify_service(name: &str, code: &[u8]) -> [Put; 2] {
        let stored = CodeByHashRow::of_module(code, 0, 1);
        let hash = stored.codeHash;
        [
            Put::CodeByHash(stored),
            Put::Code(CodeRow {
                codeNum: account(name),
                flags: CodeRow::IS_VERIFY,
                codeHash: hash,
                vmType: 0,
                vmVersion: 1,
            }),
        ]
    }

    /// The status row with the producers `{a, b, c}` pending from the
    /// block being built: what the `producers` service writes.
    fn set_producers(bc: &Rc<BlockContext>) -> Put {
        let mut status: StatusRow = bc
            .db
            .kv_get(StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap();
        assert!(status.consensus.next.is_none());
        let producers = ["a", "b", "c"]
            .iter()
            .map(|name| Producer {
                name: account(name),
                auth: Claim::default(),
                finality: None,
            })
            .collect();
        status.consensus.next = Some(PendingConsensus {
            consensus: Consensus {
                data: ConsensusData::CftConsensus(CftConsensus { producers }),
                services: status.consensus.current.services.clone(),
                wasmConfig: status.consensus.current.wasmConfig.clone(),
                aggregateFinality: status.consensus.current.aggregateFinality,
            },
            blockNum: status.current.blockNum,
        });
        Put::Status(status)
    }

    /// Finishes the block being built. The header the block context made,
    /// and the state of the block if the fork database took it.
    fn finish(&mut self, bc: Rc<BlockContext>) -> (BlockHeader, Option<BlockHeaderState>) {
        let state = self.chain.finish_block();
        let header = bc.current.borrow().header.clone();
        (header, state)
    }

    /// The number of the head block in the shared database (where a node
    /// that starts again reads its head).
    fn stored_head(&self) -> u32 {
        let db = Database::new(self.shared.clone(), self.shared.get_head());
        let _session = db.start_read().unwrap();
        let status: StatusRow = db
            .kv_get(StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap();
        status.head.unwrap().header.blockNum
    }

    /// What a node that is sent the header makes of it (`ForkDb::insert`:
    /// the state is made from the header before the block is executed).
    fn follow(&self, prev: &BlockHeaderState, header: &BlockHeader) -> Result<(), String> {
        BlockHeaderState::next(
            &self.system_context,
            self.chain.writer(),
            prev,
            BlockInfo::new(header.clone()),
            None,
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
    }
}

fn both_verify_services() -> [AccountNumber; 2] {
    // Consensus lists services by numeric account, independent of spelling.
    let mut expected = [account("verify-x"), account("verify-y")];
    expected.sort_unstable();
    expected
}

fn services(header: &BlockHeader) -> Vec<AccountNumber> {
    header
        .newConsensus
        .as_ref()
        .map(|c| c.services.iter().map(|s| s.codeNum).collect())
        .unwrap_or_default()
}

fn code_hashes(header: &BlockHeader) -> Option<Vec<psibase::Checksum256>> {
    header
        .authCode
        .as_ref()
        .map(|code| code.iter().map(|c| psibase::sha256(&c.code)).collect())
}

fn producers(names: &[&str], under: Option<&str>) -> ConsensusData {
    ConsensusData::CftConsensus(CftConsensus {
        producers: names
            .iter()
            .map(|name| Producer {
                name: account(name),
                auth: match under {
                    Some(service) => Claim {
                        service: account(service),
                        rawData: name.as_bytes().to_vec().into(),
                    },
                    None => Claim::default(),
                },
                finality: None,
            })
            .collect(),
    })
}

fn names(header: &BlockHeader) -> usize {
    match &header
        .newConsensus
        .as_ref()
        .expect("the block announces")
        .data
    {
        ConsensusData::CftConsensus(c) => c.producers.len(),
        ConsensusData::BftConsensus(c) => c.producers.len(),
    }
}

/// The hash a module is stored under: of its code, which is the module
/// compressed as `verify_service` compresses it.
fn stored_hash(module: &[u8]) -> psibase::Checksum256 {
    CodeByHashRow::of_module(module, 0, 1).codeHash
}

/// Block 3 is asked for the producers `{a, b, c}` and for the verify
/// service `verify-x`: it announces the producers alone. Block 4, while
/// that change is pending, is asked for `verify-y`: it announces nothing.
/// Block 5 ends the change. Block 6, the first after it, announces both
/// services, with their code, and takes no change of the producers. Every
/// block is taken by the producer and by a node that is sent the header.
#[test]
fn a_block_asked_for_producers_and_a_verify_service_announces_the_producers() {
    let x = verify_code(1);
    let y = verify_code(2);
    let mut node = Producing::new("producers-then-xy");

    let bc = node.start();
    let mut rows = vec![Producing::set_producers(&bc)];
    rows.extend(Producing::verify_service("verify-x", &x));
    node.put(&bc, &rows);
    assert!(!bc.services_change_due.get());
    let (header3, state3) = node.finish(bc);
    let state3 = state3.expect("block 3 is produced");
    assert_eq!(names(&header3), 3);
    assert_eq!(services(&header3), []);
    assert_eq!(header3.authCode, None);
    assert_eq!(state3.next_producers_block_num, 3);

    // Block 4: y, while the change is pending (block 4 commits 2). A
    // service asks nothing of the consensus now (L6): not other
    // producers, not the same again, not that the change be dropped.
    let bc = node.start();
    node.put(&bc, &Producing::verify_service("verify-y", &y));
    let other = Producing::ask(&bc, |consensus| {
        consensus.data = producers(&["a", "b"], None)
    });
    let again = Producing::ask(&bc, |consensus| {
        consensus.data = producers(&["a", "b", "c"], None)
    });
    let mut dropped: StatusRow = bc
        .db
        .kv_get(StatusRow::DB, &psibase::status_key())
        .unwrap()
        .unwrap();
    dropped.consensus.next = None;
    for asked in [other, again, Put::Status(dropped)] {
        let error = node
            .try_put(&bc, &[asked])
            .expect_err("a change is pending");
        assert_eq!(error, psinode_native::header_validation::CHANGE_PENDING);
    }
    let (header4, state4) = node.finish(bc);
    let state4 = state4.expect("block 4 is produced");
    assert_eq!((header4.blockNum, header4.commitNum), (4, 2));
    assert_eq!(header4.newConsensus, None);
    assert_eq!(header4.authCode, None);
    assert_eq!(state4.next_producers_block_num, 3);
    node.follow(&state3, &header4).unwrap();
    // The same block announcing, whatever it announces, is refused by a
    // node that is sent the header (L6).
    for announced in [header3.newConsensus.clone().unwrap(), Consensus::default()] {
        let mut second = header4.clone();
        second.newConsensus = Some(announced);
        assert_eq!(
            node.follow(&state3, &second).unwrap_err(),
            psinode_native::header_validation::CHANGE_PENDING
        );
    }

    // Block 5 commits 3: the change ends with it.
    let bc = node.start_with(3);
    let (header5, state5) = node.finish(bc);
    let state5 = state5.expect("block 5 is produced");
    assert_eq!(
        (header5.commitNum, header5.newConsensus.is_some()),
        (3, false)
    );

    // Block 6: the services, and no change of the producers.
    let bc = node.start_with(5);
    assert!(bc.services_change_due.get());
    let asked = Producing::ask(&bc, |consensus| {
        consensus.data = producers(&["a", "b"], None)
    });
    let error = node
        .try_put(&bc, &[asked])
        .expect_err("producers in the block that announces the services");
    assert_eq!(error, psinode_native::header_validation::CHANGES_BOTH);
    let (header6, state6) = node.finish(bc);
    let state6 = state6.expect("block 6 is produced");
    assert_eq!(names(&header6), 3);
    assert_eq!(services(&header6), both_verify_services());
    let mut code = code_hashes(&header6).expect("the code of both");
    code.sort();
    let mut both = vec![stored_hash(&x), stored_hash(&y)];
    both.sort();
    assert_eq!(code, both);
    assert_eq!(state6.next_producers_block_num, 6);
    node.follow(&state5, &header6).unwrap();
    assert_eq!(node.stored_head(), 6);

    // Block 7 ends that change; block 8 has nothing to announce.
    let bc = node.start_with(6);
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(7);
    assert!(!bc.services_change_due.get());
    let (header8, state8) = node.finish(bc);
    assert!(state8.is_some());
    assert_eq!(header8.newConsensus, None);
}

/// No change of the producers, on a chain of one producer: `verify-x` is
/// installed in block 3 and `verify-y` in block 4, where the change that
/// block 3 announced is pending. Block 4 announces nothing and ends that
/// change; block 5 announces `verify-y`, with its code alone.
#[test]
fn a_verify_service_installed_while_a_change_is_pending_is_announced_after_it() {
    let x = verify_code(1);
    let y = verify_code(2);
    let mut node = Producing::new("x-then-y");

    let bc = node.start();
    node.put(&bc, &Producing::verify_service("verify-x", &x));
    let (header3, state3) = node.finish(bc);
    assert!(state3.is_some());
    assert_eq!(services(&header3), [account("verify-x")]);
    assert_eq!(code_hashes(&header3), Some(vec![stored_hash(&x)]));
    assert_eq!(header3.commitNum, 2);

    let bc = node.start_with(3);
    node.put(&bc, &Producing::verify_service("verify-y", &y));
    let (header4, state4) = node.finish(bc);
    let state4 = state4.expect("block 4 is produced");
    assert_eq!(header4.commitNum, 3);
    assert_eq!(header4.newConsensus, None);
    assert_eq!(header4.authCode, None);

    let bc = node.start_with(4);
    assert!(bc.services_change_due.get());
    let (header5, state5) = node.finish(bc);
    assert!(state5.is_some(), "the producer refused its own block 5");
    assert_eq!(services(&header5), both_verify_services());
    assert_eq!(code_hashes(&header5), Some(vec![stored_hash(&y)]));
    assert_eq!(node.chain.get_head_state().block_num(), 5);
    assert_eq!(node.stored_head(), 5);
    node.follow(&state4, &header5).unwrap();
}

/// The control: with a block in between, in which the first change takes
/// over, the second installation is announced by its own block.
#[test]
fn two_verify_services_with_the_first_change_ended_in_between() {
    let x = verify_code(1);
    let y = verify_code(2);
    let mut node = Producing::new("ended-x-y");

    let bc = node.start();
    node.put(&bc, &Producing::verify_service("verify-x", &x));
    assert!(node.finish(bc).1.is_some());
    // Block 4 commits 3 and ends the change; block 5 is under the new
    // consensus.
    let bc = node.start_with(3);
    let (header4, state4) = node.finish(bc);
    assert!(state4.is_some());
    assert_eq!(header4.newConsensus, None);
    let bc = node.start_with(4);
    assert!(!bc.services_change_due.get());
    node.put(&bc, &Producing::verify_service("verify-y", &y));
    let (header5, state5) = node.finish(bc);
    assert_eq!(services(&header5), both_verify_services());
    assert_eq!(code_hashes(&header5), Some(vec![stored_hash(&y)]));
    assert!(state5.is_some(), "the producer refused block 5");
    assert_eq!(node.chain.get_head_state().block_num(), 5);
}

/// What a service may ask of the consensus, and what it may do to a
/// verify service that a claim names: the writes that fail, and the
/// change that is taken.
#[test]
fn the_writes_of_a_service_that_would_change_both() {
    use psinode_native::header_validation::{
        CHANGES_BOTH, CLAIM_WITHOUT_SERVICE, SERVICE_OF_A_CLAIM,
    };
    let x = verify_code(1);
    let mut node = Producing::new("writes");
    let code_row = |flags: u64| CodeRow {
        codeNum: account("verify-x"),
        flags,
        codeHash: stored_hash(&x),
        vmType: 0,
        vmVersion: 1,
    };

    // Block 3: claims under a service the consensus does not have, before
    // and after the block installs it; a consensus with other services.
    let bc = node.start();
    let keyed = Producing::ask(&bc, |consensus| {
        consensus.data = producers(&["a"], Some("verify-x"))
    });
    assert_eq!(
        node.try_put(&bc, &[keyed]).unwrap_err(),
        CLAIM_WITHOUT_SERVICE
    );
    node.put(&bc, &Producing::verify_service("verify-x", &x));
    let keyed = Producing::ask(&bc, |consensus| {
        consensus.data = producers(&["a"], Some("verify-x"))
    });
    assert_eq!(
        node.try_put(&bc, &[keyed]).unwrap_err(),
        CLAIM_WITHOUT_SERVICE
    );
    let with_service = Producing::ask(&bc, |consensus| {
        consensus.services.push(psibase::BlockHeaderAuthAccount {
            codeNum: account("verify-x"),
            codeHash: stored_hash(&x),
            vmType: 0,
            vmVersion: 1,
        })
    });
    assert_eq!(
        node.try_put(&bc, &[with_service]).unwrap_err(),
        CHANGES_BOTH
    );
    let with_config = Producing::ask(&bc, |consensus| {
        consensus.wasmConfig.numExecutionMemories += 1
    });
    assert_eq!(node.try_put(&bc, &[with_config]).unwrap_err(), CHANGES_BOTH);
    let (header3, state3) = node.finish(bc);
    assert!(state3.is_some());
    assert_eq!(services(&header3), [account("verify-x")]);
    assert_eq!(names(&header3), 1);
    let bc = node.start_with(3);
    assert!(node.finish(bc).1.is_some());

    // Block 5: the service is one of the consensus. While the state does
    // not have it as a verify service, a claim under it is not taken.
    let bc = node.start_with(4);
    node.put(&bc, &[Put::Code(code_row(0))]);
    let keyed = Producing::ask(&bc, |consensus| {
        consensus.data = producers(&["a"], Some("verify-x"))
    });
    assert_eq!(
        node.try_put(&bc, &[keyed]).unwrap_err(),
        CLAIM_WITHOUT_SERVICE
    );
    node.put(&bc, &[Put::Code(code_row(CodeRow::IS_VERIFY))]);
    let keyed = Producing::ask(&bc, |consensus| {
        consensus.data = producers(&["a"], Some("verify-x"))
    });
    node.put(&bc, &[keyed]);
    // A claim names it now (of the pending consensus): it stays.
    assert_eq!(
        node.try_put(&bc, &[Put::Code(code_row(0))]).unwrap_err(),
        SERVICE_OF_A_CLAIM
    );
    assert_eq!(
        node.try_put(&bc, &[Put::RemoveCode(account("verify-x"))])
            .unwrap_err(),
        SERVICE_OF_A_CLAIM
    );
    let (header5, state5) = node.finish(bc);
    assert!(state5.is_some(), "the producer refused its own block 5");
    let announced = header5.newConsensus.clone().expect("block 5 announces");
    assert_eq!(announced.data, producers(&["a"], Some("verify-x")));
    assert_eq!(services(&header5), [account("verify-x")]);
    assert_eq!(header5.authCode, None);
    let bc = node.start_with(5);
    assert!(node.finish(bc).1.is_some());

    // Block 7: the claim is of the current consensus: the same.
    let bc = node.start_with(6);
    assert_eq!(
        node.try_put(&bc, &[Put::Code(code_row(0))]).unwrap_err(),
        SERVICE_OF_A_CLAIM
    );
    assert_eq!(
        node.try_put(&bc, &[Put::RemoveCode(account("verify-x"))])
            .unwrap_err(),
        SERVICE_OF_A_CLAIM
    );
    // (its code may change)
    let other = verify_code(3);
    node.put(&bc, &Producing::verify_service("verify-x", &other));
    // (The block is under the claim, which this producer has no key
    // for: what the block context made is looked at, not whether the
    // fork database takes the block.)
    let (header7, _) = node.finish(bc);
    assert_eq!(services(&header7), [account("verify-x")]);
    assert_eq!(code_hashes(&header7), Some(vec![stored_hash(&other)]));
}

/// What a node that is sent a header makes of its `newConsensus`
/// (`BlockHeaderState::next`), on a chain whose consensus is the producer
/// `a` and the verify service `verify-x`.
#[test]
fn a_header_that_changes_both_is_refused() {
    use psinode_native::header_validation::{CHANGES_BOTH, CLAIM_WITHOUT_SERVICE};
    let x = verify_code(1);
    let y = verify_code(2);
    let mut node = Producing::new("headers");
    let bc = node.start();
    node.put(&bc, &Producing::verify_service("verify-x", &x));
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(3);
    let (_, state4) = node.finish(bc);
    let state4 = state4.expect("block 4 is produced");
    // Block 5, with nothing asked of it: the header the rows change.
    let bc = node.start_with(4);
    let (header5, _) = node.finish(bc);
    assert_eq!(header5.newConsensus, None);
    let current = state4
        .next_producers
        .as_ref()
        .expect("block 4 ends the change")
        .consensus
        .clone();
    assert_eq!(current.services.len(), 1);
    let service_y = psibase::BlockHeaderAuthAccount {
        codeNum: account("verify-y"),
        codeHash: stored_hash(&y),
        vmType: 0,
        vmVersion: 1,
    };
    // A header carries code as it is stored: compressed.
    let code_y = psibase::BlockHeaderCode {
        vmType: 0,
        vmVersion: 1,
        code: CodeByHashRow::of_module(&y, 0, 1).code,
    };
    let row = |change: &dyn Fn(&mut Consensus), code: Option<Vec<psibase::BlockHeaderCode>>| {
        let mut header = header5.clone();
        let mut consensus = current.clone();
        change(&mut consensus);
        header.newConsensus = Some(consensus);
        header.authCode = code;
        node.follow(&state4, &header)
    };
    // the verify services alone
    row(
        &|c| c.services.push(service_y.clone()),
        Some(vec![code_y.clone()]),
    )
    .unwrap();
    // the producers alone, to claims under a service that is there
    row(
        &|c| c.data = producers(&["a", "b", "c"], Some("verify-x")),
        None,
    )
    .unwrap();
    row(&|c| c.data = producers(&["a", "b", "c"], None), None).unwrap();
    // both
    let error = row(
        &|c| {
            c.services.push(service_y.clone());
            c.data = producers(&["a", "b", "c"], None);
        },
        Some(vec![code_y.clone()]),
    )
    .unwrap_err();
    assert_eq!(error, CHANGES_BOTH);
    // the producers, to a claim under a service that is not there
    let error = row(
        &|c| c.data = producers(&["a", "b", "c"], Some("verify-y")),
        None,
    )
    .unwrap_err();
    assert_eq!(error, CLAIM_WITHOUT_SERVICE);
    // Verify code that a header carries is code as it is stored, one
    // Brotli stream: the module as it was built, under its own hash, is
    // refused (doc/consensus/claims.md, section 5).
    let plain_y = psibase::BlockHeaderAuthAccount {
        codeHash: psibase::sha256(&y),
        ..service_y.clone()
    };
    let error = row(
        &|c| c.services.push(plain_y.clone()),
        Some(vec![psibase::BlockHeaderCode {
            code: y.clone(),
            ..code_y.clone()
        }]),
    )
    .unwrap_err();
    assert!(
        error.starts_with("Wrong code: the code "),
        "a header with a module that is not compressed: {error}"
    );
}
