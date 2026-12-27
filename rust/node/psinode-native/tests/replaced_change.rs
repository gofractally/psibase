//! A change of consensus changes one thing, and there is one at a time
//! (doc/consensus/header-v2.md, L5 and L6), with every header made by a real block context: what a block
//! announces when it is asked for a change of the producers and of the
//! verify services, or for a change of the verify services while a change
//! is pending; which writes of a service fail; and what
//! `BlockHeaderState::next` makes of a header, the limits for proofs it
//! announces among it.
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
    PendingConsensus, Producer, SignedBlock, SignedTransaction, StatusRow, Transaction,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::{Database, SharedDatabase};
use psinode_native::db_mode::DbMode;
use psinode_native::fork_db::{BlockAuthState, BlockHeaderState, ForkDb};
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
    /// The chain's row of limits.
    Config(psibase::ConfigRow),
    /// The removal of an account's code row.
    RemoveCode(AccountNumber),
    /// The removal of a row of stored code.
    RemoveStored(CodeByHashRow),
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
                Put::Config(row) => (psio::to_key(&row.key()), psio::to_pssz(row)),
                Put::RemoveCode(account) => {
                    data.extend_from_slice(&u32le(17));
                    data.extend_from_slice(&u32le(self.handle));
                    bytes(&mut data, &psio::to_key(&psibase::code_key(*account)));
                    continue;
                }
                Put::RemoveStored(row) => {
                    data.extend_from_slice(&u32le(17));
                    data.extend_from_slice(&u32le(self.handle));
                    bytes(&mut data, &psio::to_key(&row.key()));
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

    /// Block `num` of this node's chain, as it would send it.
    fn block(&self, num: u32) -> SignedBlock {
        let id = self.chain.get_block_id(num).unwrap();
        let stored = self.chain.get(&id).unwrap().expect("a block of the chain");
        (*stored.block).clone()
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

/// The producers `names`, each with a claim that names the code of the
/// hash `under`, or with the claim that names no code.
fn producers(names: &[&str], under: Option<&psibase::Checksum256>) -> ConsensusData {
    ConsensusData::CftConsensus(CftConsensus {
        producers: names
            .iter()
            .map(|name| Producer {
                name: account(name),
                auth: match under {
                    Some(code) => Claim {
                        verifier: *code,
                        rawData: name.as_bytes().to_vec(),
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
/// verify service whose code a claim names: the writes that fail, and the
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

    // Block 3: claims that name code the consensus does not list, before
    // and after the block installs the service that holds it (the list is
    // written where the block ends); a consensus with other services.
    let bc = node.start();
    let keyed = Producing::ask(&bc, |consensus| {
        consensus.data = producers(&["a"], Some(&stored_hash(&x)))
    });
    assert_eq!(
        node.try_put(&bc, &[keyed]).unwrap_err(),
        CLAIM_WITHOUT_SERVICE
    );
    node.put(&bc, &Producing::verify_service("verify-x", &x));
    let keyed = Producing::ask(&bc, |consensus| {
        consensus.data = producers(&["a"], Some(&stored_hash(&x)))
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

    // Block 5: the service is one of the consensus, and its code is
    // listed. While the state does not have the account as a verify
    // service, a claim that names its code is not taken.
    let bc = node.start_with(4);
    node.put(&bc, &[Put::Code(code_row(0))]);
    let keyed = Producing::ask(&bc, |consensus| {
        consensus.data = producers(&["a"], Some(&stored_hash(&x)))
    });
    assert_eq!(
        node.try_put(&bc, &[keyed]).unwrap_err(),
        CLAIM_WITHOUT_SERVICE
    );
    node.put(&bc, &[Put::Code(code_row(CodeRow::IS_VERIFY))]);
    let keyed = Producing::ask(&bc, |consensus| {
        consensus.data = producers(&["a"], Some(&stored_hash(&x)))
    });
    node.put(&bc, &[keyed]);
    // A claim names its code now (of the pending consensus): it stays.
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
    assert_eq!(announced.data, producers(&["a"], Some(&stored_hash(&x))));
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
    // And its code stays: the claim names the code by its hash, so other
    // code under the account would leave the claim with no code the list
    // holds (doc/consensus/claims-build.md, 5.2).
    let other = verify_code(3);
    assert_eq!(
        node.try_put(&bc, &Producing::verify_service("verify-x", &other))
            .unwrap_err(),
        SERVICE_OF_A_CLAIM
    );
    // (The block is under the claim, which this producer has no key
    // for: what the block context made is looked at, not whether the
    // fork database takes the block.)
    let (header7, _) = node.finish(bc);
    assert_eq!(header7.newConsensus, None, "nothing of the list changed");
    assert_eq!(header7.authCode, None);
}

/// A SERVICE'S WRITE OF THE STATUS ROW LEAVES THE CONSENSUS IN OFFICE AS
/// IT IS (doc/consensus/claims-build.md, 4.3, "Where limits are held").
/// What is in office (`consensus.current`: the producers, the verify
/// services, the limits for proofs that the signatures of blocks are
/// checked under) is the node's to write, where a change ends. A service
/// asks for a CHANGE (`consensus.next`), and what it asks is held there;
/// the node announces one itself where the state's verify services or
/// its limits for proofs are no longer those in office. Outside the first
/// block a put of the status row whose `consensus.current` is not the
/// row's as it was is refused, whatever it has as the change.
///
/// Without that a privileged service wrote limits into the consensus in
/// office that nothing had asked anything of: alone, or with a change
/// that has them too, which the check of a change takes for no change of
/// the services' side. Each member of the consensus in office is tried
/// both ways; the limits first, with ones a block could have written and
/// with ones none could.
///
/// AND WHAT A NODE THAT LOADS THE STATE HOLDS AS IN OFFICE IS WHAT THE
/// HEADERS ANNOUNCED (`BlockAuthState::load_current`, which takes
/// `consensus.current` of the state and asks nothing of it): with no put
/// that changes it, it is what a node that followed the chain's headers
/// holds for the producers in office. Asserted of the block these puts
/// were tried in; it is this rule that keeps it so, not a check of the
/// load.
#[test]
fn a_service_does_not_write_the_consensus_in_office() {
    const CURRENT_NOT_WRITTEN: &str =
        "a service does not write the consensus in office: it asks for a change of it";
    let x = verify_code(1);
    let mut node = Producing::new("current-put");
    let bc = node.start();
    let status = |bc: &Rc<BlockContext>| -> StatusRow {
        bc.db
            .kv_get(StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap()
    };
    let before = status(&bc);
    assert!(before.consensus.next.is_none());
    // (the row written again as it is: taken)
    node.put(&bc, &[Put::Status(status(&bc))]);

    type Change<'a> = &'a dyn Fn(&mut Consensus);
    let changes: [(&str, Change); 5] = [
        ("an execution memory more", &|consensus| {
            consensus.wasmConfig.numExecutionMemories += 1
        }),
        ("no stack", &|consensus| {
            consensus.wasmConfig.vmOptions.max_stack_bytes = 0
        }),
        ("other producers", &|consensus| {
            consensus.data = producers(&["a", "b"], None)
        }),
        ("a verify service", &|consensus| {
            consensus.services.push(psibase::BlockHeaderAuthAccount {
                codeNum: account("verify-x"),
                codeHash: stored_hash(&x),
                vmType: 0,
                vmVersion: 1,
            })
        }),
        ("finality by one signature", &|consensus| {
            consensus.aggregateFinality = Some(stored_hash(&x))
        }),
    ];
    let refused: Result<(), String> = Err(CURRENT_NOT_WRITTEN.to_string());
    for (name, change) in changes {
        // alone
        let mut row = status(&bc);
        change(&mut row.consensus.current);
        assert_ne!(row.consensus.current, before.consensus.current, "{name}");
        assert_eq!(
            node.try_put(&bc, &[Put::Status(row.clone())]),
            refused,
            "{name}, alone"
        );
        // with a change that has it too
        row.consensus.next = Some(PendingConsensus {
            consensus: row.consensus.current.clone(),
            blockNum: row.current.blockNum,
        });
        assert_eq!(
            node.try_put(&bc, &[Put::Status(row)]),
            refused,
            "{name}, with a change that has it too"
        );
    }
    assert_eq!(status(&bc).consensus, before.consensus);
    // What a service may ask is asked as before: a change of the
    // producers, which leaves the consensus in office as it is
    node.put(&bc, &[Producing::set_producers(&bc)]);
    assert_eq!(status(&bc).consensus.current, before.consensus.current);
    let (header, state) = node.finish(bc);
    assert!(state.is_some());
    assert_eq!(
        header.newConsensus.map(|announced| announced.data),
        Some(producers(&["a", "b", "c"], None))
    );

    // The state of that block, loaded as the current one
    let head = node.chain.get_head_state();
    let db = Database::new(node.shared.clone(), head.revision.clone().expect("a state"));
    let _session = db.start_read().unwrap();
    let loaded = BlockAuthState::load_current(&node.system_context, &db, None).unwrap();
    let followed = &head.producers.consensus;
    assert_eq!(
        (&loaded.services, &loaded.wasm_config),
        (&followed.services, &followed.wasmConfig)
    );
    assert_eq!(loaded.wasm_config, before.consensus.current.wasmConfig);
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
    // the producers alone, to claims that name code the list has
    row(
        &|c| c.data = producers(&["a", "b", "c"], Some(&stored_hash(&x))),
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
    // the producers, to a claim that names code the list lacks
    let error = row(
        &|c| c.data = producers(&["a", "b", "c"], Some(&stored_hash(&y))),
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

/// The limits for proofs a header may and may not announce, with what a
/// node answers that is sent one that changes them. The refusals are the
/// words of the write of a row of limits
/// (`native_functions::check_limits`): no words of the header's own.
///
/// The last is [`NO_LIMITS`]: every member zero, which is what the
/// consensus a chain starts with has. A chain does not go back to it.
#[allow(clippy::type_complexity)]
fn announced_limits() -> Vec<(
    &'static str,
    fn(&mut psibase::BlockHeaderWasmConfig),
    Option<&'static str>,
)> {
    vec![
        (
            "one more execution memory",
            |c| c.numExecutionMemories += 1,
            None,
        ),
        (
            "the stack at its floor, a table of fewer elements",
            |c| {
                c.vmOptions.max_stack_bytes = 48;
                c.vmOptions.max_table_elements = 4_096;
            },
            None,
        ),
        // (the elements of a table: the limits for proofs have a ceiling
        // of their own, 8,192, which is the default; every table of
        // limits has one of 65,536)
        (
            "one element more than the limits for proofs may allow a table",
            |c| c.vmOptions.max_table_elements = 8_193,
            Some("wasm configuration for proofs: max_table_elements is 8193, above its ceiling of 8192"),
        ),
        (
            "a table of as many elements as the limits for transactions may allow",
            |c| c.vmOptions.max_table_elements = 65_536,
            Some("wasm configuration for proofs: max_table_elements is 65536, above its ceiling of 8192"),
        ),
        // (the pages of memory: the limits for proofs have a ceiling of
        // their own, 512, where a memory has room for 65,536)
        (
            "as many pages as the limits for proofs may allow",
            |c| c.vmOptions.max_pages = 512,
            None,
        ),
        (
            "one page more than the limits for proofs may allow",
            |c| c.vmOptions.max_pages = 513,
            Some("wasm configuration for proofs: max_pages is 513, above its ceiling of 512"),
        ),
        (
            "no stack",
            |c| c.vmOptions.max_stack_bytes = 0,
            Some("wasm configuration: max_stack_bytes is 0, under its floor of 48"),
        ),
        (
            "a byte less stack than the entry of a claim's code costs",
            |c| c.vmOptions.max_stack_bytes = 47,
            Some("wasm configuration: max_stack_bytes is 47, under its floor of 48"),
        ),
        (
            // (the ceiling of every table of limits is what a slot of the
            // engine's instance pool holds, gofractally/psibase#3399, and
            // is asked before the proofs' own)
            "a table over its ceiling",
            |c| c.vmOptions.max_table_elements = 65_537,
            Some("wasm configuration: max_table_elements is 65537, above its ceiling of 65536"),
        ),
        (
            "no execution memory",
            |c| c.numExecutionMemories = 0,
            Some("numExecutionMemories too small for a service to run"),
        ),
        (
            "more execution memories than a node has room for",
            |c| c.numExecutionMemories = 65,
            Some("numExecutionMemories too big"),
        ),
        // (two faults: the ceilings are asked before the floor, as where
        // a row is written)
        (
            "no stack and more pages than a memory has",
            |c| {
                c.vmOptions.max_stack_bytes = 0;
                c.vmOptions.max_pages = 65_537;
            },
            Some("wasm configuration: max_pages is 65537, above its ceiling of 65536"),
        ),
        (
            NO_LIMITS,
            |c| *c = Default::default(),
            Some("numExecutionMemories too small for a service to run"),
        ),
    ]
}

const NO_LIMITS: &str = "no limits at all, as the consensus a chain starts with has them";

/// What a node fails with whose own state holds such limits: its own
/// failure, with the words of the check after these.
const STATE_HOLDS: &str = "the state holds limits for proofs that no block could have written: ";

/// The chain of the two tests below, as its producer `a` made it: the
/// verify service `verify-x` installed in block 3, the change ended by
/// block 4, and block 5 with nothing asked of it. Returns the node (its
/// head is block 5), the state of block 4, and block 5.
fn chain_with_a_verify_service(name: &str) -> (Producing, BlockHeaderState, SignedBlock) {
    let x = verify_code(1);
    let mut node = Producing::new(name);
    let bc = node.start();
    node.put(&bc, &Producing::verify_service("verify-x", &x));
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(3);
    let (_, state4) = node.finish(bc);
    let state4 = state4.expect("block 4 is produced");
    let bc = node.start_with(4);
    let (header5, state5) = node.finish(bc);
    assert!(state5.is_some());
    assert_eq!(header5.newConsensus, None);
    let block5 = node.block(5);
    assert_eq!(block5.block.header, header5);
    (node, state4, block5)
}

/// A HEADER'S LIMITS FOR PROOFS ARE HELD TO WHAT A BLOCK COULD HAVE
/// WRITTEN (doc/consensus/claims-build.md, 4.3). A header that changes
/// the side of the verify services states the limits their code runs
/// under, and a node that is sent the header writes them, from the header
/// alone and before it executes the block, into the state on which the
/// signatures of later blocks are checked (`BlockHeaderState::next`,
/// `header_validation::update_services`). The chain's own row of those
/// limits is checked where a service writes it; a header's limits are
/// held to the same check, in the same words, so that no limits a block
/// could not have written are in force for a run of verify code.
#[test]
fn a_header_is_held_to_the_limits_for_proofs_a_block_could_have_written() {
    let (node, state4, block5) = chain_with_a_verify_service("header-limits");
    let header5 = &block5.block.header;
    let current = state4
        .next_producers
        .as_ref()
        .expect("block 4 ends the change")
        .consensus
        .clone();
    // (what the chain has: no row of limits for proofs was written, so
    // its headers say the default of the proofs' table)
    let default = psibase::WasmConfigRow::default_for(psibase::PROOF_WASM_CONFIG_TABLE);
    assert_eq!(current.wasmConfig.numExecutionMemories, 32);
    assert_eq!(current.wasmConfig.vmOptions, default.vmOptions);
    assert_eq!(current.wasmConfig.vmOptions.max_pages, 8);
    for (what, change, refused) in announced_limits() {
        let mut header = header5.clone();
        let mut consensus = current.clone();
        change(&mut consensus.wasmConfig);
        header.newConsensus = Some(consensus);
        // (the verify services are the same: no code comes with it)
        header.authCode = Some(Vec::new());
        assert_eq!(
            node.follow(&state4, &header).err().as_deref(),
            refused,
            "a header that announces {what}"
        );
    }
    // TWO FAULTS OF ONE HEADER, its limits and its code (it names one
    // verify service more and does not carry the code): the limits are
    // asked first, before any code of the header is read, and the words
    // are theirs.
    let unknown = psibase::BlockHeaderAuthAccount {
        codeNum: account("verify-y"),
        codeHash: psibase::sha256(&verify_code(2)),
        vmType: 0,
        vmVersion: 1,
    };
    let with_a_service_more = |change: fn(&mut psibase::BlockHeaderWasmConfig)| {
        let mut header = header5.clone();
        let mut consensus = current.clone();
        consensus.services.push(unknown.clone());
        change(&mut consensus.wasmConfig);
        header.newConsensus = Some(consensus);
        header.authCode = Some(Vec::new());
        node.follow(&state4, &header).err()
    };
    assert_eq!(
        with_a_service_more(|_| ()).as_deref(),
        Some("Missing required code")
    );
    assert_eq!(
        with_a_service_more(|c| c.vmOptions.max_stack_bytes = 0).as_deref(),
        Some("wasm configuration: max_stack_bytes is 0, under its floor of 48")
    );
    // THE SAME OF A HEADER THAT CARRIES NO CODE AT ALL (it has no
    // `authCode`, which a header that changes the side of the verify
    // services must have): the limits are asked before the node asks for
    // the code.
    let without_code = |change: fn(&mut psibase::BlockHeaderWasmConfig)| {
        let mut header = header5.clone();
        let mut consensus = current.clone();
        change(&mut consensus.wasmConfig);
        header.newConsensus = Some(consensus);
        header.authCode = None;
        node.follow(&state4, &header).err()
    };
    assert_eq!(
        without_code(|c| c.numExecutionMemories = 33).as_deref(),
        Some("code must be provided when changing auth services")
    );
    assert_eq!(
        without_code(|c| c.vmOptions.max_stack_bytes = 0).as_deref(),
        Some("wasm configuration: max_stack_bytes is 0, under its floor of 48")
    );
}

/// THE SAME WHERE A BLOCK ARRIVES (`ForkDb::insert_block`), which is
/// where a node makes the state of a header: a block of the chain's
/// producer whose header announces limits for proofs that no block could
/// have written is refused there, as the block's own failure, and no
/// state is made of its header. (The producer of this chain has no key: a
/// block of its has the empty proof, and a node holds any block with that
/// proof to be the producer's.)
///
/// The node the blocks arrive at is the one that made the chain: each is
/// the producer's block 5 with another header, so a second block 5 on
/// block 4, whose state the node holds.
///
/// A node that executes such a block refuses it by its id in any case:
/// the header it makes from the state it reaches is another (the state
/// holds no limits the write refuses). What the check at the arrival
/// closes is the time before that, in which the limits of the header are
/// in force for the signatures of the blocks after it.
#[test]
fn a_block_whose_header_announces_limits_no_block_could_have_written_is_refused_as_it_arrives() {
    let (mut node, state4, produced) = chain_with_a_verify_service("header-limits-arrival");
    let head = BlockInfo::new(produced.block.header.clone()).blockId;
    assert_eq!(*node.chain.get_head_state().block_id(), head);
    let current = state4
        .next_producers
        .as_ref()
        .expect("block 4 ends the change")
        .consensus
        .clone();
    let announcing = |change: fn(&mut psibase::BlockHeaderWasmConfig)| -> SignedBlock {
        let mut block = produced.clone();
        let mut consensus = current.clone();
        change(&mut consensus.wasmConfig);
        block.block.header.newConsensus = Some(consensus);
        // (the verify services are the same: no code comes with it)
        block.block.header.authCode = Some(Vec::new());
        block
    };
    // What a node makes of the block when it arrives: `None`, it is
    // taken (the state of its header is made); or what it is refused
    // with. Each block arrives ONCE: a block whose header was refused is
    // one the node knows from then on (it has the block's bytes and no
    // state for it, as after every refusal of a header), and the same
    // block arriving again is answered as known, which is no refusal.
    let arrives = |node: &mut Producing, block: &SignedBlock| -> Option<String> {
        let id = BlockInfo::new(block.block.header.clone()).blockId;
        match node.chain.insert_block(block.clone()) {
            Ok((state, new)) => {
                assert!(new, "the block arrives for the first time");
                assert_eq!(state, Some(id));
                assert!(node.chain.get_state(&id).is_some());
                None
            }
            Err(error) => {
                assert!(
                    matches!(error, psinode_native::Error::Other(_)),
                    "the header's own failure, not the node's: {error:?}"
                );
                assert!(
                    node.chain.get_state(&id).is_none(),
                    "no state is made of a header that is refused"
                );
                Some(error.to_string())
            }
        }
    };
    // THE SIGNATURE CHECK PUT OFF. A node that cannot run the check of a
    // block's signature as the block arrives (its engine, its time) takes
    // the block on its hash link and checks the signature before it
    // executes the block. The state of the header is made all the same,
    // of a header nobody has signed for yet as far as this node knows:
    // the limits it announces are held there too.
    //
    // (The fault is the process's, not the thread's
    // (`fork_db::store_fault`): no other test of this file takes a block
    // in by `insert_block`.)
    #[cfg(feature = "test-faults")]
    {
        use psinode_native::fork_db::store_fault;
        let (what, change, refused) = announced_limits()
            .into_iter()
            .find(|(what, ..)| *what == "a table over its ceiling")
            .unwrap();
        // (a block of its own, by one more execution memory, which
        // passes: the block with the table alone arrives below)
        let mut block = announcing(change);
        let consensus = block.block.header.newConsensus.as_mut().unwrap();
        consensus.wasmConfig.numExecutionMemories += 1;
        let put_off = node.chain.signature_checks_put_off;
        store_fault::arm("signature-arrival!engine", 1);
        let outcome = arrives(&mut node, &block);
        assert_eq!(
            node.chain.signature_checks_put_off,
            put_off + 1,
            "the check of the signature was put off"
        );
        assert_eq!(
            outcome.as_deref(),
            refused,
            "with the check of its signature put off, a block whose header announces {what}"
        );
    }
    for (what, change, refused) in announced_limits() {
        if refused.is_some() {
            assert_eq!(
                arrives(&mut node, &announcing(change)).as_deref(),
                refused,
                "a block whose header announces {what}"
            );
        }
    }
    // Limits a block could have written, announced by a header: taken as
    // it arrives.
    let mut taken = Vec::new();
    for (what, change, refused) in announced_limits() {
        if refused.is_none() {
            let block = announcing(change);
            assert_eq!(
                arrives(&mut node, &block),
                None,
                "a block whose header announces {what}"
            );
            taken.push(BlockInfo::new(block.block.header).blockId);
        }
    }
    assert_eq!(taken.len(), 3);
    // Executed, each of those is refused by its id (the state of this
    // chain announces nothing in block 5), and the node stays on the
    // block it made.
    node.chain.async_switch_fork(&mut |_, _| Ok(())).unwrap();
    assert_eq!(*node.chain.get_head_state().block_id(), head);
    for id in taken {
        let block = node
            .chain
            .get(&id)
            .unwrap()
            .expect("a block that was taken");
        let failure = psinode_native::fork_db::execute_block(
            &node.system_context,
            node.chain.writer(),
            &state4,
            &block.block,
        )
        .err()
        .expect("a header the state does not make");
        assert_eq!(failure.error.to_string(), "blockId does not match");
    }
}

/// A STATE LOADED AS THE CURRENT ONE HOLDS THE LIMITS OF ITS CHAIN
/// (`BlockAuthState::load_current`: what a node that starts on a state
/// with a change pending makes for the producers in office). A header
/// that announces the verify services and the limits the state has is no
/// change of them: it needs no code and nothing is written again. One
/// that announces other limits is a change.
#[test]
fn a_state_loaded_as_current_holds_the_limits_of_its_chain() {
    let (node, _state4, _block5) = chain_with_a_verify_service("header-limits-loaded");
    let revision = node
        .chain
        .get_head_state()
        .revision
        .clone()
        .expect("the state of the head");
    let db = Database::new(node.shared.clone(), revision);
    let _session = db.start_read().unwrap();
    let status: StatusRow = db
        .kv_get(StatusRow::DB, &psibase::status_key())
        .unwrap()
        .unwrap();
    let current = status.consensus.current.clone();
    assert_eq!(current.services.len(), 1);
    assert_eq!(current.wasmConfig.numExecutionMemories, 32);
    let loaded = Rc::new(BlockAuthState::load_current(&node.system_context, &db, None).unwrap());
    let next = |header: &BlockHeader| {
        BlockAuthState::next(&node.system_context, node.chain.writer(), &loaded, header)
            .map_err(|e| e.to_string())
    };
    let unchanged = BlockHeader {
        newConsensus: Some(current.clone()),
        ..Default::default()
    };
    let after = next(&unchanged).expect("the limits the state has, announced again");
    assert!(
        Rc::ptr_eq(&after, &loaded),
        "no change: the state is the one loaded, and nothing was written"
    );
    let mut other = current.clone();
    other.wasmConfig.numExecutionMemories += 1;
    let changed = BlockHeader {
        newConsensus: Some(other.clone()),
        ..Default::default()
    };
    assert_eq!(
        next(&changed).err().as_deref(),
        Some("code must be provided when changing auth services")
    );
    let changed = BlockHeader {
        authCode: Some(Vec::new()),
        ..changed
    };
    let after = next(&changed).expect("a change of the limits");
    assert!(!Rc::ptr_eq(&after, &loaded));
    assert_eq!(after.wasm_config, other.wasmConfig);
}

/// A NODE THAT READS ITS OWN STATE HOLDS THE LIMITS OF ITS CONSENSUS THE
/// SAME WAY (`BlockAuthState::read`, `header_validation::copy_services`):
/// a state whose consensus announces limits for proofs that no block
/// could have written gives no database to check signatures with. The
/// state is the node's own, so the failure is the node's own and no
/// verdict on a block, with the words of the check in it. The state is
/// made here by writing its status row into the database directly, as no
/// block can (as for a state that came from a snapshot, whose rows are
/// stored as the file has them).
///
/// A consensus that announces no limits (every member zero) is the one a
/// chain starts with: such a state has changed nothing and is read as it
/// was. No run of verify code begins under those.
#[test]
fn a_state_whose_consensus_announces_limits_no_block_could_have_written_gives_no_auth_state() {
    let (node, _state4, _block5) = chain_with_a_verify_service("header-limits-state");
    let head = node
        .chain
        .get_head_state()
        .revision
        .clone()
        .expect("the state of the head");
    let read = |change: fn(&mut psibase::BlockHeaderWasmConfig)| {
        let state = {
            let database = Database::new(node.shared.clone(), head.clone());
            let _session = database.start_write(node.chain.writer().clone()).unwrap();
            let mut status: StatusRow = database
                .kv_get(StatusRow::DB, &psibase::status_key())
                .unwrap()
                .expect("a status row");
            assert!(status.consensus.next.is_none());
            change(&mut status.consensus.current.wasmConfig);
            database
                .kv_put(StatusRow::DB, &psibase::status_key(), &status)
                .unwrap();
            database.get_modified_revision().unwrap()
        };
        let database = Database::new(node.shared.clone(), state);
        let _session = database.start_read().unwrap();
        BlockAuthState::read(&node.system_context, node.chain.writer(), &database).err()
    };
    for (what, change, refused) in announced_limits() {
        let failure = read(change);
        let expected = match refused {
            Some(words) if what != NO_LIMITS => Some(format!("{STATE_HOLDS}{words}")),
            _ => None,
        };
        assert_eq!(
            failure.as_ref().map(|e| e.to_string()),
            expected,
            "a state whose consensus announces {what}"
        );
        if let Some(failure) = failure {
            assert!(
                matches!(failure, psinode_native::Error::Storage(_)),
                "the node's own failure, not a block's: {failure:?}"
            );
        }
    }
}

/// THE SAME WHERE A NODE MAKES A STATE FINAL: as it finishes a revision
/// the database writes, from the consensus of the state, the rows that
/// block signatures are checked with (`copy_services` again). The rows
/// of a state that blocks made were each held where they were put, so
/// what this guards is a state with rows that came in by a put of the
/// node's own hand: a snapshot's, a test's. Such a state is not made
/// final. The failure is the node's own, in words: no verdict on a
/// block, no panic, and not passed over.
#[test]
fn a_state_with_limits_no_block_could_have_written_is_not_made_final() {
    let (node, _state4, _block5) = chain_with_a_verify_service("header-limits-final");
    let head = node
        .chain
        .get_head_state()
        .revision
        .clone()
        .expect("the state of the head");
    // The state of the head with the limits of its consensus changed by
    // a put of the node's own hand, made the state of a block `id`: what
    // that fails with.
    let finish = |change: fn(&mut psibase::BlockHeaderWasmConfig), id: u8| {
        let database = Database::new(node.shared.clone(), head.clone());
        let session = database.start_write(node.chain.writer().clone()).unwrap();
        let mut status: StatusRow = database
            .kv_get(StatusRow::DB, &psibase::status_key())
            .unwrap()
            .expect("a status row");
        change(&mut status.consensus.current.wasmConfig);
        database
            .kv_put(StatusRow::DB, &psibase::status_key(), &status)
            .unwrap();
        session
            .write_revision(&[id; 32].into())
            .err()
            .map(psinode_native::Error::from)
    };
    assert_eq!(finish(|c| c.numExecutionMemories += 1, 0xa1), None);
    let failure = finish(|c| c.vmOptions.max_stack_bytes = 0, 0xa2)
        .expect("a state with no stack for proofs is not made final");
    assert_eq!(
        failure.to_string(),
        format!("{STATE_HOLDS}wasm configuration: max_stack_bytes is 0, under its floor of 48")
    );
    assert!(
        matches!(failure, psinode_native::Error::Storage(_)),
        "the node's own failure, not a block's: {failure:?}"
    );
}

/// Verify code that answers every call alike: with the one byte `answer`,
/// or with nothing.
fn answering(answer: Option<u8>) -> Vec<u8> {
    let (data, returns) = match answer {
        Some(byte) => (
            format!(r#"(data (i32.const 0) "\{byte:02x}")"#),
            "(call $setRetval (i32.const 0) (i32.const 1))",
        ),
        None => (String::new(), ""),
    };
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  {data}
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32) {returns}))"#
    ))
    .unwrap()
}

/// A LISTED CHECKER ACCEPTS BY `true` ONLY (doc/consensus/claims-build.md,
/// 5.3, P4; 5.10, test 6). What a producer signs is checked by the code
/// its claim names, and the signature is taken only where that code
/// returns the one byte 01. Code that returns nothing, and code that
/// returns 00, refuse it, in the words a transaction's claim is refused
/// with.
#[test]
fn a_listed_checker_accepts_by_true_only() {
    const REFUSED: &str = "the claim's code did not accept the proof";
    let mut node = Producing::new("listed-accepts-by-true");
    let bc = node.start();
    let [yes, no, mute] = [
        ("verify-yes", Some(1)),
        ("verify-no", Some(0)),
        ("verify-mute", None),
    ]
    .map(|(name, answer)| {
        let code = answering(answer);
        node.put(&bc, &Producing::verify_service(name, &code));
        stored_hash(&code)
    });
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(3);
    let state = node.finish(bc).1.expect("block 4 is produced");
    // The state the signature of block 5 is checked on: the change that
    // listed the three has ended, and it holds their code.
    let revision = state.get_next_auth_revision().unwrap();
    let signed_under = |code: psibase::Checksum256| {
        node.chain
            .verify_revision(
                revision.clone(),
                b"what the producer signed",
                &Claim {
                    verifier: code,
                    rawData: b"a key".to_vec(),
                },
                b"a signature",
            )
            .map_err(|e| e.to_string())
    };
    assert_eq!(signed_under(yes), Ok(()));
    assert_eq!(
        [signed_under(mute), signed_under(no)],
        [Err(REFUSED.to_string()), Err(REFUSED.to_string())],
        "code that returns nothing, and code that returns 00"
    );
}

/// Verify code for the tests below: a module whose `called` is `body`,
/// with `items` before it. The byte at address 0 of its memory is 01, and
/// what the code is handed is `$size` bytes at `$data`.
fn checker(items: &str, body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  {items}
  (func (export "called")
    (param $sender i64) (param $service i64) (param $method i64)
    (param $data i32) (param $size i32)
    {body}))"#
    ))
    .unwrap()
}

/// What code does that accepts a proof: it answers the one byte 01.
const ACCEPTS: &str = "(call $setRetval (i32.const 0) (i32.const 1))";

/// Verify code that accepts every proof, different for each `tag`.
fn accepting(tag: u32) -> Vec<u8> {
    checker(
        &format!(r#"(func (export "tag") (result i32) (i32.const {tag}))"#),
        ACCEPTS,
    )
}

/// Verify code that accepts a proof whose last byte is `!`, and no other.
/// The proof is the last of what a claim's code is handed
/// (`psibase::make_verify`), so its last byte is the last the code has.
fn accepting_what_ends_in_a_bang() -> Vec<u8> {
    checker(
        "",
        &format!(
            "(if (i32.eq (i32.const 33) (i32.load8_u (i32.sub \
             (i32.add (local.get $data) (local.get $size)) (i32.const 1)))) \
             (then {ACCEPTS}))"
        ),
    )
}

/// The keys of a producer: a signature for every claim that names one of
/// `codes`, and none for any other claim.
struct KeysUnder {
    codes: Vec<psibase::Checksum256>,
    signature: Vec<u8>,
}

impl psinode_native::prover::Prover for KeysUnder {
    fn prove(&self, _data: &[u8], claim: &Claim) -> psinode_native::Result<Vec<u8>> {
        Ok(if self.codes.contains(&claim.verifier) {
            self.signature.clone()
        } else {
            Vec::new()
        })
    }
}

/// What a node makes of a block that arrives (`ForkDb::insert_block`):
/// `None`, the state of its header is made; or the words the block is
/// refused with, as the block's own failure, with no state made of its
/// header. A block arrives once.
fn arrives(node: &mut Producing, block: &SignedBlock) -> Option<String> {
    let id = BlockInfo::new(block.block.header.clone()).blockId;
    match node.chain.insert_block(block.clone()) {
        Ok((state, new)) => {
            assert!(new, "the block arrives for the first time");
            assert_eq!(state, Some(id));
            assert!(node.chain.get_state(&id).is_some());
            None
        }
        Err(error) => {
            assert!(
                matches!(error, psinode_native::Error::Other(_)),
                "the header's own failure, not the node's: {error:?}"
            );
            assert!(
                node.chain.get_state(&id).is_none(),
                "no state is made of a header that is refused"
            );
            Some(error.to_string())
        }
    }
}

/// Test 3 of 5.10 (doc/consensus/claims-build.md). A BLOCK IS SIGNED UNDER
/// A CLAIM BY HASH. The producer's claim names listed code by the hash the
/// chain stores it under. The producer signs its blocks, and a node that
/// is sent them checks each signature by that code where the block
/// arrives, and takes the block: it makes the state of its header. The
/// code here accepts a signature that ends in `!` and no other: the same
/// block with another signature, and with none, is refused there, in the
/// words of a claim's code that did not accept, and the node keeps
/// nothing of it.
///
/// (The node that is sent the blocks does not run them: the writes of
/// this file's chains are made by a script of the test and are in no
/// transaction. What it holds of the chain's verify code it has from the
/// headers, as every node has.)
#[test]
fn a_block_is_signed_under_a_claim_by_hash() {
    const REFUSED: &str = "the claim's code did not accept the proof";
    let code = accepting_what_ends_in_a_bang();
    let hash = stored_hash(&code);
    assert_eq!(
        psibase::make_verify(&[0; 32], &Claim::default(), b"signed!")
            .rawData
            .last(),
        Some(&b'!'),
        "the proof is the last of what a claim's code is handed"
    );
    let mut node = Producing::new("signed-by-hash");
    // A node that is sent the producer's blocks. The two made the same
    // first block.
    let mut follower = Producing::new("signed-by-hash-follower");
    assert_eq!(
        node.chain.get_head_state().block_id(),
        follower.chain.get_head_state().block_id()
    );
    node.chain.set_prover(Rc::new(KeysUnder {
        codes: vec![hash],
        signature: b"signed!".to_vec(),
    }));
    // Block 3 makes the code a verify service's, and block 4 ends that
    // change. Block 5 asks for the producer under a claim that names the
    // code, and block 6 ends that change.
    let bc = node.start();
    node.put(&bc, &Producing::verify_service("verify-x", &code));
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(3);
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(4);
    let keyed = Producing::ask(&bc, |consensus| {
        consensus.data = producers(&["a"], Some(&hash))
    });
    node.put(&bc, &[keyed]);
    let (header5, state5) = node.finish(bc);
    assert!(state5.is_some());
    assert_eq!(
        header5.newConsensus.map(|announced| announced.data),
        Some(producers(&["a"], Some(&hash)))
    );
    // Blocks 6 to 8. The first block that follows the end of the change
    // is the first the producer signs under the claim.
    for irreversible in 5..=7 {
        let bc = node.start_with(irreversible);
        assert!(
            node.finish(bc).1.is_some(),
            "the producer's block {}",
            irreversible + 1
        );
    }
    let signatures: Vec<Vec<u8>> = (3..=8).map(|number| node.block(number).signature).collect();
    assert_eq!(
        signatures,
        [&b""[..], b"", b"", b"", b"signed!", b"signed!"],
        "the signatures of blocks 3 to 8"
    );

    for number in 3..=6 {
        assert_eq!(
            arrives(&mut follower, &node.block(number)),
            None,
            "block {number}"
        );
    }
    let block7 = node.block(7);
    let checked = follower.chain.signatures_verified;
    for signature in [&b"signed?"[..], b""] {
        let other = SignedBlock {
            signature: signature.to_vec(),
            ..block7.clone()
        };
        assert_eq!(
            arrives(&mut follower, &other).as_deref(),
            Some(REFUSED),
            "block 7 with the signature {signature:?}"
        );
        let id = BlockInfo::new(block7.block.header.clone()).blockId;
        assert!(
            follower.chain.get(&id).unwrap().is_none(),
            "a block whose signature is refused is not kept"
        );
    }
    assert_eq!(follower.chain.signatures_verified, checked);
    assert_eq!(arrives(&mut follower, &block7), None);
    assert_eq!(follower.chain.signatures_verified, checked + 1);
    assert_eq!(arrives(&mut follower, &node.block(8)), None);
    assert_eq!(follower.chain.signatures_verified, checked + 2);
}

/// Test 5 of 5.10 (doc/consensus/claims-build.md). STORED CODE THAT IS NOT
/// LISTED CHECKS NO BLOCK. The chain holds the code, and an account holds
/// it, without the flag of a verify service: it is in no entry of the
/// consensus. A producer's claim that names it is refused where a service
/// writes the status row, and as a header.
///
/// AND THE ONE PLACE A PRODUCER'S SIGNATURE IS CHECKED AT, ASKED DIRECTLY
/// with a claim whose hash the list lacks, refuses the signature in the
/// words of the list. It does so on the state that holds the listed code
/// alone, where a search of the store would find nothing, and on the
/// chain's whole state, where a search of the store would find the code
/// and run it: the list is asked before the store. Both times it is the
/// signature that is refused, and no failure of the node's own. (This
/// code accepts every proof: run, it would take the signature.)
#[test]
fn stored_code_that_is_not_listed_checks_no_block() {
    use psinode_native::execution_context::CLAIM_CODE_NOT_LISTED;
    use psinode_native::header_validation::CLAIM_WITHOUT_SERVICE;
    use psinode_native::verify_prover::ListedState;
    let listed = accepting(1);
    let held = CodeByHashRow::of_module(&accepting(2), 0, 1);
    let held_hash = held.codeHash;
    let mut node = Producing::new("stored-not-listed");
    let bc = node.start();
    node.put(&bc, &Producing::verify_service("verify-x", &listed));
    node.put(
        &bc,
        &[
            Put::CodeByHash(held),
            Put::Code(CodeRow {
                codeNum: account("plain"),
                flags: 0,
                codeHash: held_hash,
                vmType: 0,
                vmVersion: 1,
            }),
        ],
    );
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(3);
    let state4 = node.finish(bc).1.expect("block 4 is produced");
    let current = state4
        .next_producers
        .as_ref()
        .expect("block 4 ends the change")
        .consensus
        .clone();
    assert_eq!(
        current
            .services
            .iter()
            .map(|entry| entry.codeHash)
            .collect::<Vec<_>>(),
        [stored_hash(&listed)],
        "the list has the one code"
    );

    // Where a service writes the status row
    let bc = node.start_with(4);
    let keyed = Producing::ask(&bc, |consensus| {
        consensus.data = producers(&["a"], Some(&held_hash))
    });
    assert_eq!(
        node.try_put(&bc, &[keyed]),
        Err(CLAIM_WITHOUT_SERVICE.to_string())
    );
    let (header5, state5) = node.finish(bc);
    assert!(state5.is_some());
    assert_eq!(header5.newConsensus, None);

    // As a header
    let announcing = |code: &psibase::Checksum256| {
        let mut header = header5.clone();
        let mut consensus = current.clone();
        consensus.data = producers(&["a"], Some(code));
        header.newConsensus = Some(consensus);
        node.follow(&state4, &header)
    };
    assert_eq!(
        announcing(&held_hash),
        Err(CLAIM_WITHOUT_SERVICE.to_string())
    );
    assert_eq!(announcing(&stored_hash(&listed)), Ok(()));

    // The one place, asked directly
    let on_the_listed_code = state4.get_next_auth_revision().unwrap();
    let on_the_whole_state = ListedState::new(
        node.chain
            .get_head_state()
            .revision
            .clone()
            .expect("the state of the head"),
        &on_the_listed_code.services,
    );
    let signed_under = |on: &ListedState, code: psibase::Checksum256| {
        node.chain.verify_revision(
            on.clone(),
            b"what the producer signed",
            &Claim {
                verifier: code,
                rawData: b"a key".to_vec(),
            },
            b"a signature",
        )
    };
    for (what, on) in [
        ("the state of the listed code", &on_the_listed_code),
        ("the chain's whole state", &on_the_whole_state),
    ] {
        assert_eq!(
            signed_under(on, stored_hash(&listed)).map_err(|e| e.to_string()),
            Ok(()),
            "listed code, on {what}"
        );
        let refusal = signed_under(on, held_hash).expect_err(what);
        assert_eq!(refusal.to_string(), CLAIM_CODE_NOT_LISTED, "on {what}");
        assert!(
            matches!(refusal, psinode_native::Error::Other(_)),
            "on {what} the signature is refused, and nothing of the node's own failed: \
             {refusal:?}"
        );
    }
}

/// A privileged service that is not `producers` writes the status row
/// with the producers `data` as the set asked for (the node's rule is
/// reached, where `producers` would refuse first in words of its own).
fn asks_for(
    node: &mut Producing,
    bc: &Rc<BlockContext>,
    data: ConsensusData,
) -> Result<(), String> {
    let row = Producing::ask(bc, |consensus| consensus.data = data);
    node.try_put(bc, &[row])
}

/// Test 13 of 5.10 (doc/consensus/claims-build.md, 5.2). THE CODE UNDER A
/// PRODUCER'S CLAIM STAYS. One rule, stated by its result: after every
/// write a service makes, each hash a claim names, of the record in
/// office and of a pending one, is held by an entry of that record's own
/// list: the entry has the hash, its account's code row carries the flag,
/// that hash and `vmType` 0, and the code is stored. Five writes can take
/// that away, and each is tried by a write of the row itself: the code
/// replaced, the flag taken off, the code row removed, `vmType` changed,
/// the stored code removed.
///
/// (Through `setcode`, which refuses some of them first in words of its
/// own, the rule is held by the tests that run the built services.)
///
/// The chain, block by block:
/// - 5: no claim names the code. Each of the five is taken.
/// - 6: A PENDING CLAIM, WITH THE SET AND THE WRITE ASKED IN ONE BLOCK.
///   Each of the five is refused.
/// - 7: the same a block later, the change still pending.
/// - 8: the claim is in office: the same. THE FIRST CASE OF 5.2: another
///   account is flagged with the same code in this block, and then the
///   five are tried on the first: refused, the other is no entry of the
///   list yet.
/// - 10: THE SECOND CASE: both are entries. The first account's code is
///   replaced: taken, the other's row holds the hash. Then the five on
///   the other: refused, though the list shows the first with the hash
///   until the block ends.
/// - 12: the producers are asked for again under the new code of the
///   first account (the three steps of 5.2). Until that is in office the
///   five are refused on the second account, and from now on the first
///   account's new code stays too.
/// - 14: TAKEN ONCE THE PRODUCERS HAVE MOVED: the five on the second
///   account, whose code no claim names now.
#[test]
fn the_code_under_a_producers_claim_stays() {
    use psinode_native::header_validation::SERVICE_OF_A_CLAIM;
    let (x, y) = ("verify-x", "verify-y");
    let (old, new, other) = (accepting(1), accepting(2), accepting(3));
    let (old_hash, new_hash) = (stored_hash(&old), stored_hash(&new));
    let row = |name: &str, flags: u64, hash: psibase::Checksum256| CodeRow {
        codeNum: account(name),
        flags,
        codeHash: hash,
        vmType: 0,
        vmVersion: 1,
    };
    // The five writes that take the code `code` from the account `name`,
    // which holds it with the flag
    let five = |name: &str, code: &[u8]| -> Vec<(&'static str, Vec<Put>)> {
        let hash = stored_hash(code);
        vec![
            (
                "the code replaced",
                Vec::from(Producing::verify_service(name, &other)),
            ),
            ("the flag taken off", vec![Put::Code(row(name, 0, hash))]),
            ("the code row removed", vec![Put::RemoveCode(account(name))]),
            (
                "vmType changed",
                vec![Put::Code(CodeRow {
                    vmType: 1,
                    ..row(name, CodeRow::IS_VERIFY, hash)
                })],
            ),
            (
                "the stored code removed",
                vec![Put::RemoveStored(CodeByHashRow::of_module(code, 0, 1))],
            ),
        ]
    };
    let refused =
        |node: &mut Producing, bc: &Rc<BlockContext>, name: &str, code: &[u8], when: &str| {
            for (what, rows) in five(name, code) {
                assert_eq!(
                    node.try_put(bc, &rows),
                    Err(SERVICE_OF_A_CLAIM.to_string()),
                    "{what}, of {name}, {when}"
                );
            }
        };
    let entries = |node: &Producing| -> Vec<(AccountNumber, psibase::Checksum256)> {
        // (of the newest record: the block that ends a change still has
        // the two)
        let state = node.chain.get_head_state();
        let newest = state.next_producers.as_ref().unwrap_or(&state.producers);
        newest
            .consensus
            .services
            .iter()
            .map(|entry| (entry.codeNum, entry.codeHash))
            .collect()
    };

    let mut node = Producing::new("claimed-code-stays");
    node.chain.set_prover(Rc::new(KeysUnder {
        codes: vec![old_hash, new_hash],
        signature: b"signed".to_vec(),
    }));
    // Block 3 flags X with the code; block 4 ends that change.
    let bc = node.start();
    node.put(&bc, &Producing::verify_service(x, &old));
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(3);
    assert!(node.finish(bc).1.is_some());

    // Block 5: no claim names the code, and each of the five is taken.
    // (After each the account is given the code and the flag again.)
    let bc = node.start_with(4);
    for (what, rows) in five(x, &old) {
        assert_eq!(
            node.try_put(&bc, &rows),
            Ok(()),
            "{what}, while no claim names the code"
        );
        node.put(&bc, &Producing::verify_service(x, &old));
    }
    let (header5, state5) = node.finish(bc);
    assert!(state5.is_some());
    assert_eq!(header5.newConsensus, None, "the list is as it was");
    assert_eq!(entries(&node), [(account(x), old_hash)]);

    // Block 6: the set is asked for, and the five in the same block
    let bc = node.start_with(5);
    assert_eq!(
        asks_for(&mut node, &bc, producers(&["a"], Some(&old_hash))),
        Ok(())
    );
    refused(
        &mut node,
        &bc,
        x,
        &old,
        "in the block that asks for the set",
    );
    let (header6, state6) = node.finish(bc);
    assert!(state6.is_some());
    assert_eq!(
        header6.newConsensus.map(|announced| announced.data),
        Some(producers(&["a"], Some(&old_hash)))
    );
    // Block 7: the change is pending still
    let bc = node.start_with(6);
    refused(&mut node, &bc, x, &old, "while the set is pending");
    assert!(node.finish(bc).1.is_some());

    // Block 8: the claim is in office. And Y is flagged with the same
    // code in this block: no entry of the list yet.
    let bc = node.start_with(7);
    refused(&mut node, &bc, x, &old, "under the claim in office");
    node.put(&bc, &[Put::Code(row(y, CodeRow::IS_VERIFY, old_hash))]);
    refused(
        &mut node,
        &bc,
        x,
        &old,
        "with another account flagged with the code in the same block",
    );
    assert!(
        node.finish(bc).1.is_some(),
        "block 8, signed under the claim"
    );
    let bc = node.start_with(8);
    assert!(node.finish(bc).1.is_some());
    let mut both = [(account(x), old_hash), (account(y), old_hash)];
    both.sort_unstable();
    assert_eq!(entries(&node), both, "X and Y are entries, with one hash");

    // Block 10: X's code is replaced, since Y's row holds the hash. Then
    // the five on Y.
    let bc = node.start_with(9);
    node.put(&bc, &Producing::verify_service(x, &new));
    refused(
        &mut node,
        &bc,
        y,
        &old,
        "the one row left that holds the code",
    );
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(10);
    assert!(node.finish(bc).1.is_some());
    let mut moved = [(account(x), new_hash), (account(y), old_hash)];
    moved.sort_unstable();
    assert_eq!(entries(&node), moved);

    // Block 12: the producer is asked for again, under the new code
    let bc = node.start_with(11);
    assert_eq!(
        asks_for(&mut node, &bc, producers(&["a"], Some(&new_hash))),
        Ok(())
    );
    refused(&mut node, &bc, y, &old, "under the claim still in office");
    refused(&mut node, &bc, x, &new, "under the pending claim");
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(12);
    assert!(node.finish(bc).1.is_some());

    // Block 14: the producers have moved. The old code is under no claim.
    let bc = node.start_with(13);
    refused(&mut node, &bc, x, &new, "under the new claim in office");
    for (what, rows) in five(y, &old) {
        assert_eq!(
            node.try_put(&bc, &rows),
            Ok(()),
            "{what}, of {y}, once the producers have moved"
        );
        // (the account is given the code and the flag again, but for the
        // last: the old code leaves the chain)
        if what != "the stored code removed" {
            node.put(&bc, &Producing::verify_service(y, &old));
        }
    }
    assert!(
        node.finish(bc).1.is_some(),
        "block 14, signed under the new claim"
    );
}

/// Test 14 of 5.10 (doc/consensus/claims-build.md, 5.2). A CHANGE OF THE
/// SET NAMES LISTED CODE. A privileged service that is not `producers`
/// writes the status row with a new set. A claim that names a hash the
/// list lacks is refused: the hash of code the chain holds, a hash of
/// nothing, and hashes that begin as the listed one does, in 8 bytes and
/// in 31. So is a producer's `finality` that names one. And a claim that
/// names the listed hash is refused where its entry's account lost the
/// flag earlier in the same block: the list has the entry until the
/// block ends, and the entry holds nothing. With the flag back it is
/// taken.
#[test]
fn a_change_of_the_set_names_listed_code() {
    use psinode_native::header_validation::CLAIM_WITHOUT_SERVICE;
    let refused: Result<(), String> = Err(CLAIM_WITHOUT_SERVICE.to_string());
    let listed = accepting(1);
    let hash = stored_hash(&listed);
    let held = CodeByHashRow::of_module(&accepting(2), 0, 1);
    let held_hash = held.codeHash;
    let mut node = Producing::new("set-names-listed");
    let bc = node.start();
    node.put(&bc, &Producing::verify_service("verify-x", &listed));
    node.put(&bc, &[Put::CodeByHash(held)]);
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(3);
    assert!(node.finish(bc).1.is_some());

    let bc = node.start_with(4);
    let mut first_8 = [0xEE; 32];
    first_8[..8].copy_from_slice(&hash[..8]);
    let mut first_31 = hash;
    first_31[31] ^= 1;
    for (what, code) in [
        ("the hash of code the chain holds", held_hash),
        ("a hash of nothing", [9; 32]),
        ("the listed hash in its first 8 bytes", first_8),
        ("the listed hash in its first 31 bytes", first_31),
    ] {
        assert_eq!(
            asks_for(&mut node, &bc, producers(&["a"], Some(&code))),
            refused,
            "a claim that names {what}"
        );
        let with_finality = ConsensusData::CftConsensus(CftConsensus {
            producers: vec![Producer {
                name: account("a"),
                auth: Claim::default(),
                finality: Some(Claim {
                    verifier: code,
                    rawData: b"a key".to_vec(),
                }),
            }],
        });
        assert_eq!(
            asks_for(&mut node, &bc, with_finality),
            refused,
            "a producer's finality that names {what}"
        );
    }
    // The entry's account without its flag
    let row = |flags: u64| CodeRow {
        codeNum: account("verify-x"),
        flags,
        codeHash: hash,
        vmType: 0,
        vmVersion: 1,
    };
    node.put(&bc, &[Put::Code(row(0))]);
    assert_eq!(
        asks_for(&mut node, &bc, producers(&["a"], Some(&hash))),
        refused,
        "a claim that names an entry whose account lost the flag in this block"
    );
    node.put(&bc, &[Put::Code(row(CodeRow::IS_VERIFY))]);
    assert_eq!(
        asks_for(&mut node, &bc, producers(&["a"], Some(&hash))),
        Ok(())
    );
    let (header5, state5) = node.finish(bc);
    assert!(state5.is_some());
    assert_eq!(
        header5.newConsensus.map(|announced| announced.data),
        Some(producers(&["a"], Some(&hash)))
    );
}

/// Test 15 of 5.10 (doc/consensus/claims-build.md, 5.2). A HEADER WITH AN
/// UNLISTED CLAIM IS REFUSED AS IT ARRIVES. A block of the chain's
/// producer arrives whose header announces a new set of producers. Where
/// a claim of the record names a hash the record's own `services` lacks,
/// the block is refused there, in the words of the claims rule, and no
/// state is made of its header: the hash of code no chain has, hashes
/// that begin as the listed one does (in 8 bytes, in 31), and the same in
/// a producer's `finality`. A record whose claims name the listed hash,
/// and one whose claims name no code, are taken.
///
/// The node the blocks arrive at is the one that made the chain: each is
/// the producer's block 5 with another header, a second block 5 on block
/// 4. (The producer in office has no key: its block has the empty proof.)
#[test]
fn a_header_with_an_unlisted_claim_is_refused_as_it_arrives() {
    use psinode_native::header_validation::CLAIM_WITHOUT_SERVICE;
    let (mut node, state4, produced) = chain_with_a_verify_service("unlisted-claim-arrives");
    let current = state4
        .next_producers
        .as_ref()
        .expect("block 4 ends the change")
        .consensus
        .clone();
    let listed = stored_hash(&verify_code(1));
    assert_eq!(
        current
            .services
            .iter()
            .map(|entry| entry.codeHash)
            .collect::<Vec<_>>(),
        [listed]
    );
    let announcing = |data: ConsensusData| -> SignedBlock {
        let mut block = produced.clone();
        let mut consensus = current.clone();
        consensus.data = data;
        block.block.header.newConsensus = Some(consensus);
        block
    };
    let with_finality = |code: psibase::Checksum256| {
        ConsensusData::CftConsensus(CftConsensus {
            producers: vec![Producer {
                name: account("a"),
                auth: Claim::default(),
                finality: Some(Claim {
                    verifier: code,
                    rawData: b"a key".to_vec(),
                }),
            }],
        })
    };
    let mut first_8 = [0xEE; 32];
    first_8[..8].copy_from_slice(&listed[..8]);
    let mut first_31 = listed;
    first_31[31] ^= 1;
    for (what, code) in [
        (
            "the hash of code no chain has",
            stored_hash(&verify_code(2)),
        ),
        ("the listed hash in its first 8 bytes", first_8),
        ("the listed hash in its first 31 bytes", first_31),
    ] {
        assert_eq!(
            arrives(
                &mut node,
                &announcing(producers(&["a", "b", "c"], Some(&code)))
            )
            .as_deref(),
            Some(CLAIM_WITHOUT_SERVICE),
            "a producer's claim that names {what}"
        );
        assert_eq!(
            arrives(&mut node, &announcing(with_finality(code))).as_deref(),
            Some(CLAIM_WITHOUT_SERVICE),
            "a producer's finality that names {what}"
        );
    }
    assert_eq!(
        arrives(
            &mut node,
            &announcing(producers(&["a", "b", "c"], Some(&listed)))
        ),
        None,
        "claims that name the listed hash"
    );
    assert_eq!(
        arrives(&mut node, &announcing(with_finality(listed))),
        None,
        "a finality that names the listed hash"
    );
    assert_eq!(
        arrives(&mut node, &announcing(producers(&["a", "b", "c"], None))),
        None,
        "claims that name no code"
    );
}

/// Test 15a of 5.10 (doc/consensus/claims-build.md, 5.2). THE SAME FOR
/// `aggregateFinality`, the third place of a record that names code: a
/// record whose `aggregateFinality` names a hash its list lacks is
/// refused as a header where it arrives, and where a service writes the
/// status row. There the hash of an entry whose account lost the flag
/// earlier in the same block is refused too.
#[test]
fn a_record_with_unlisted_aggregate_finality_is_refused() {
    use psinode_native::header_validation::CLAIM_WITHOUT_SERVICE;
    let (mut node, state4, produced) = chain_with_a_verify_service("unlisted-aggregate");
    let current = state4
        .next_producers
        .as_ref()
        .expect("block 4 ends the change")
        .consensus
        .clone();
    assert_eq!(current.aggregateFinality, None);
    let listed = stored_hash(&verify_code(1));
    let mut first_31 = listed;
    first_31[31] ^= 1;
    let unlisted = [
        (
            "the hash of code no chain has",
            stored_hash(&verify_code(2)),
        ),
        ("the listed hash in its first 31 bytes", first_31),
    ];

    // As a header
    let announcing = |code: psibase::Checksum256| -> SignedBlock {
        let mut block = produced.clone();
        let mut consensus = current.clone();
        consensus.aggregateFinality = Some(code);
        block.block.header.newConsensus = Some(consensus);
        block
    };
    for (what, code) in unlisted {
        assert_eq!(
            arrives(&mut node, &announcing(code)).as_deref(),
            Some(CLAIM_WITHOUT_SERVICE),
            "a header whose aggregateFinality names {what}"
        );
    }
    assert_eq!(arrives(&mut node, &announcing(listed)), None);

    // Where a service writes the status row
    let asks = |node: &mut Producing, bc: &Rc<BlockContext>, code: psibase::Checksum256| {
        let row = Producing::ask(bc, |consensus| consensus.aggregateFinality = Some(code));
        node.try_put(bc, &[row])
    };
    let refused: Result<(), String> = Err(CLAIM_WITHOUT_SERVICE.to_string());
    let bc = node.start_with(5);
    for (what, code) in unlisted {
        assert_eq!(
            asks(&mut node, &bc, code),
            refused,
            "a status row whose aggregateFinality names {what}"
        );
    }
    let row = |flags: u64| CodeRow {
        codeNum: account("verify-x"),
        flags,
        codeHash: listed,
        vmType: 0,
        vmVersion: 1,
    };
    node.put(&bc, &[Put::Code(row(0))]);
    assert_eq!(
        asks(&mut node, &bc, listed),
        refused,
        "the hash of an entry whose account lost the flag in this block"
    );
    node.put(&bc, &[Put::Code(row(CodeRow::IS_VERIFY))]);
    assert_eq!(asks(&mut node, &bc, listed), Ok(()));
    let (header6, state6) = node.finish(bc);
    assert!(state6.is_some());
    assert_eq!(
        header6
            .newConsensus
            .map(|announced| announced.aggregateFinality),
        Some(Some(listed))
    );
}

/// The data of a call by verify code of the code whose 32-byte hash is at
/// 2048 in the caller's memory, in `size` bytes from there; what the
/// callee answered is left at 512. The expression is the size of that.
fn calls_the_hash_at_2048(size: u32) -> String {
    format!(
        "(i32.wrap_i64 (call $call (i64.const 0) (i64.const 0) (local.get $method) \
         (i32.const 2048) (i32.const {size}) (i64.const 0) (i32.const 512) (i32.const 16)))"
    )
}

/// Verify code that calls the code of the hash `callee`, with no
/// arguments, and answers what that answered.
fn calling(callee: &psibase::Checksum256) -> Vec<u8> {
    let hash: String = callee.iter().map(|byte| format!("\\{byte:02x}")).collect();
    checker(
        &format!(r#"(data (i32.const 2048) "{hash}")"#),
        &format!(
            "(call $setRetval (i32.const 512) {})",
            calls_the_hash_at_2048(32)
        ),
    )
}

/// Where the hash of a claim's code lies in what that code is handed: the
/// claim is among the arguments (`psibase::make_verify`), so code that is
/// entered as a claim's can read its own hash there, which no code can
/// have in its own bytes.
fn own_hash_at() -> usize {
    let mark = [0xA7; 32];
    let claim = Claim {
        verifier: mark,
        rawData: Vec::new(),
    };
    let action = psibase::make_verify(&[0; 32], &claim, &[]);
    // (the action's data begins with the same 32 bytes: they name the
    // code and are not handed to it)
    let handed = &action.rawData[32..];
    handed
        .windows(32)
        .position(|bytes| bytes == mark)
        .expect("the claim is among the arguments")
}

/// Verify code that, entered as a claim's, calls itself by its hash
/// `calls` times, one call inside the other, and accepts in the
/// innermost: `calls` calls are open there below its entry. A call of its
/// own is handed one byte, how many more to make.
fn calling_itself(calls: u8) -> Vec<u8> {
    let own = own_hash_at();
    let copies: String = (0..4)
        .map(|word| {
            let at = word * 8;
            format!(
                "(i64.store (i32.const {}) (i64.load (i32.add (local.get $data) \
                 (i32.const {})))) ",
                2048 + at,
                own + at
            )
        })
        .collect();
    checker(
        "",
        &format!(
            "(if (i32.eq (local.get $size) (i32.const 1)) \
               (then \
                 (if (i32.eqz (i32.load8_u (local.get $data))) \
                   (then {ACCEPTS} (return))) \
                 (i32.store8 (i32.const 2080) \
                   (i32.sub (i32.load8_u (local.get $data)) (i32.const 1)))) \
               (else {copies} (i32.store8 (i32.const 2080) (i32.const {})))) \
             (call $setRetval (i32.const 512) {})",
            calls - 1,
            calls_the_hash_at_2048(33)
        ),
    )
}

/// A producer's signature of a state arrives from a peer
/// (`ForkDb::on_state_signature`), for the state of the block `head` with
/// the checksum `checksum`, by `name` under `claim`. What the node makes
/// of it: taken, or the words it is refused with.
fn state_signature_arrives(
    chain: &mut ForkDb,
    head: &psibase::Checksum256,
    checksum: &psibase::StateChecksum,
    name: &str,
    claim: Claim,
) -> Result<(), String> {
    let signature = psibase::StateSignature {
        account: account(name),
        claim,
        rawData: b"a signature".to_vec(),
    };
    match chain.on_state_signature(head, checksum, &signature) {
        Ok(_) => Ok(()),
        Err(psinode_native::fork_db::ForkError::Other(error)) => Err(error.to_string()),
        Err(other) => panic!("{name}: {other:?}"),
    }
}

/// A new node that takes the state of `source`'s head as a node takes a
/// snapshot from a peer: the headers of the source's blocks through its
/// light check, the parts of the state through the loader, and the
/// snapshot applied with the checksum the source computes of that state
/// and a signature of it by each of `signers`. The node, and the
/// checksum.
fn loaded_from(
    name: &str,
    source: &Producing,
    signers: &[(&str, Claim)],
) -> (Producing, psibase::StateChecksum) {
    use psinode_native::fork_db::{build_state_checksum, SnapshotSender};
    let head = *source.chain.get_head_state().block_id();
    let revision = source.chain.get_head_revision();
    let checksum = build_state_checksum(&source.system_context, &revision).unwrap();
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
    let mut validator = Box::new(node.chain.light_validate().unwrap());
    for number in 2..=source.chain.get_head_state().block_num() {
        let stored = source.block(number);
        let header = SignedBlock {
            block: psibase::Block::header_only(stored.block.header.clone()),
            signature: stored.signature.clone(),
            auxConsensusData: stored.auxConsensusData.clone(),
        };
        node.chain
            .push_light_header(
                &mut validator,
                &header,
                &psio::to_pssz(&header),
                &mut |_, _, info, _| Ok(info.header.commitNum),
            )
            .unwrap_or_else(|e| panic!("the header of block {number}: {e}"));
    }
    let mut loader = node.chain.start_snapshot(validator, &head);
    let mut sender = SnapshotSender::new(&source.system_context, revision);
    while let Some(part) = sender.next().unwrap() {
        let rows = part
            .rows
            .iter()
            .map(|(key, value)| (key.as_slice(), value.as_slice()));
        node.chain
            .add_to_snapshot(
                &mut loader,
                part.db as u32,
                part.low.clone(),
                part.high.clone(),
                rows,
            )
            .unwrap();
    }
    let signatures: Vec<psibase::StateSignature> = signers
        .iter()
        .map(|(name, claim)| psibase::StateSignature {
            account: account(name),
            claim: claim.clone(),
            rawData: b"a signature".to_vec(),
        })
        .collect();
    let taken = node.chain.apply_snapshot(loader, &checksum, &signatures);
    assert!(
        matches!(taken, Ok(Some(id)) if id == head),
        "the snapshot of the head: {taken:?}"
    );
    (node, checksum)
}

/// Test 11b of H.8 (doc/consensus/claims-build.md, 5.3, "Where P1's list
/// comes from"). A STATE SIGNATURE IS CHECKED ON THE LIST AND NOT ON THE
/// WHOLE STATE, as a block's signature is: on the state that holds the
/// listed code and nothing else, with the list of the record in office.
///
/// The producers a, b and c each have a claim under listed code of their
/// own. b's code calls code the chain holds, under an account without
/// the flag, and the list lacks. c's code calls itself 14 times, one call
/// inside the other: 14 calls open below its entry. The chain's own limit
/// of open calls is 8.
///
/// - b's signature is refused in the words of a listed call of unlisted
///   code, of a block and of a state alike. (So it is on the chain's
///   whole state, which holds the code called, where the check is handed
///   that state with the list: the list is asked before the store.)
/// - c's signature is taken, of a block and of a state alike: the state
///   the check is handed has no limit of the chain's. Handed the chain's
///   whole state, the same check ends at 8 open calls: so the check of a
///   state signature is not handed that.
/// - a's, whose code accepts and calls nothing, is taken.
///
/// AND FOR THE HEAD OF A STATE THAT CAME BY A SNAPSHOT. A node that took
/// the state of the chain's head from a peer checks a signature of that
/// state as above, b's refused and c's taken, where the state keeps the
/// listed code of its producers in office: it does where no change is
/// pending. Where one is pending the loaded state keeps none for the
/// producers in office until a block of the node's own ends, and every
/// signature of it is refused as the node's own lack, in the words
/// `Missing auth services for state signature`: a's too, which the whole
/// state, with a's code in it, would take.
#[test]
fn a_state_signature_is_checked_on_the_list_and_not_on_the_whole_state() {
    use psibase::{ConfigRow, StateChecksum};
    use psinode_native::execution_context::LISTED_CALLS_NOT_LISTED;
    use psinode_native::fork_db::validate_block_signature;
    use psinode_native::verify_prover::ListedState;
    const AT_THE_CHAINS_LIMIT: &str = "call depth exceeded: at most 8 nested calls";
    const MISSING: &str = "Missing auth services for state signature";
    let plain = accepting(1);
    let held = CodeByHashRow::of_module(&accepting(2), 0, 1);
    let calls_unlisted = calling(&held.codeHash);
    let deep = calling_itself(14);
    let mut node = Producing::new("state-signature-list");
    node.chain.set_prover(Rc::new(KeysUnder {
        codes: vec![stored_hash(&plain)],
        signature: b"signed".to_vec(),
    }));
    // Block 3: the three verify services, the code no entry has, and the
    // chain's own limit of open calls. Block 4 ends the change.
    let bc = node.start();
    let services = [
        ("verify-a", &plain),
        ("verify-b", &calls_unlisted),
        ("verify-c", &deep),
    ];
    for (name, code) in services {
        node.put(&bc, &Producing::verify_service(name, code));
    }
    node.put(
        &bc,
        &[
            Put::Code(CodeRow {
                codeNum: account("plain"),
                flags: 0,
                codeHash: held.codeHash,
                vmType: 0,
                vmVersion: 1,
            }),
            Put::CodeByHash(held),
            Put::Config(ConfigRow {
                maxCallDepth: Some(8),
                ..ConfigRow::default()
            }),
        ],
    );
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(3);
    assert!(node.finish(bc).1.is_some());
    // Block 5 asks for the three producers, each under the code of its
    // own; block 6 ends that change; block 7 has them in office.
    let set = ConsensusData::CftConsensus(CftConsensus {
        producers: ["a", "b", "c"]
            .iter()
            .zip(services)
            .map(|(name, (_, code))| Producer {
                name: account(name),
                auth: Claim {
                    verifier: stored_hash(code),
                    rawData: name.as_bytes().to_vec(),
                },
                finality: None,
            })
            .collect(),
    });
    let bc = node.start_with(4);
    assert_eq!(asks_for(&mut node, &bc, set.clone()), Ok(()));
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(5);
    assert!(node.finish(bc).1.is_some());
    let bc = node.start_with(6);
    let state = node
        .finish(bc)
        .1
        .expect("block 7, which a signs under its claim");
    let head = *state.block_id();
    let whole = state.revision.clone().expect("the state of the head");
    let status: StatusRow = {
        let db = Database::new(node.shared.clone(), whole.clone());
        let _session = db.start_read().unwrap();
        db.kv_get(StatusRow::DB, &psibase::status_key())
            .unwrap()
            .unwrap()
    };
    assert_eq!(
        status.consensus.current.data, set,
        "the three are in office"
    );
    assert!(status.consensus.next.is_none());
    let claim_of = |name: &str| {
        state
            .producers
            .get_claim(account(name))
            .expect("a producer in office")
    };

    // A block's signature, as it is checked where a block arrives
    let of_a_block = |name: &str| -> Result<(), String> {
        let header = BlockHeader {
            producer: account(name),
            ..Default::default()
        };
        validate_block_signature(
            &node.system_context,
            &state,
            &BlockInfo::new(header),
            b"a signature",
        )
        .map(|claim| assert_eq!(claim, claim_of(name)))
        .map_err(|e| e.to_string())
    };
    // The same check handed the chain's whole state with the list
    let on_the_whole_state = |name: &str| -> Result<(), String> {
        node.chain
            .verify_revision(
                ListedState::new(whole.clone(), &status.consensus.current.services),
                b"what the producer signed",
                &claim_of(name),
                b"a signature",
            )
            .map_err(|e| e.to_string())
    };
    let block = ["a", "b", "c"].map(of_a_block);
    let on_whole = ["a", "b", "c"].map(on_the_whole_state);
    // A state signature, as one arrives from a peer: whether it was new
    let checksum = StateChecksum {
        serviceRoot: [0x51; 32],
        nativeRoot: [0x52; 32],
        eventsRoots: None,
        headDelta: None,
    };
    let checked = node.chain.state_signatures;
    let of_the_state = ["a", "b", "c"].map(|name| {
        state_signature_arrives(&mut node.chain, &head, &checksum, name, claim_of(name))
    });
    fn unlisted_call<T>() -> Result<T, String> {
        Err(LISTED_CALLS_NOT_LISTED.to_string())
    }
    assert_eq!(block, [Ok(()), unlisted_call(), Ok(())], "of a block");
    assert_eq!(
        of_the_state,
        [Ok(()), unlisted_call(), Ok(())],
        "of a state"
    );
    assert_eq!(node.chain.state_signatures, checked + 2);
    assert_eq!(
        on_whole,
        [
            Ok(()),
            unlisted_call(),
            Err(AT_THE_CHAINS_LIMIT.to_string())
        ],
        "handed the chain's whole state"
    );

    // THE HEAD OF A STATE THAT CAME BY A SNAPSHOT. A new node takes the
    // state of block 7 from this one, with the signatures of a and c.
    let signers = [("a", claim_of("a")), ("c", claim_of("c"))];
    let (mut loaded, checksum) = loaded_from("state-signature-list-loaded", &node, &signers);
    let checked = loaded.chain.state_signatures;
    let of_the_loaded_state = ["a", "b", "c"].map(|name| {
        state_signature_arrives(&mut loaded.chain, &head, &checksum, name, claim_of(name))
    });
    assert_eq!(
        of_the_loaded_state,
        [Ok(()), unlisted_call(), Ok(())],
        "of a state that came by a snapshot"
    );
    assert_eq!(loaded.chain.state_signatures, checked + 2);

    // The same of a head with a change pending: block 8 asks for the
    // producers a and c.
    let bc = node.start_with(7);
    let fewer = ConsensusData::CftConsensus(CftConsensus {
        producers: ["a", "c"]
            .iter()
            .map(|name| Producer {
                name: account(name),
                auth: claim_of(name),
                finality: None,
            })
            .collect(),
    });
    assert_eq!(asks_for(&mut node, &bc, fewer), Ok(()));
    let state8 = node.finish(bc).1.expect("block 8");
    assert!(state8.next_producers.is_some(), "a change is pending");
    let head8 = *state8.block_id();
    // (the node that made the block keeps the listed code of the
    // producers in office beside the pending ones')
    let of_its_own_state = ["a", "b", "c"].map(|name| {
        state_signature_arrives(&mut node.chain, &head8, &checksum, name, claim_of(name))
    });
    assert_eq!(
        of_its_own_state,
        [Ok(()), unlisted_call(), Ok(())],
        "of a state the node made, with a change pending"
    );
    // A node that took that state by a snapshot keeps none of it for the
    // producers in office, until a block of its own ends: no signature of
    // that state is checked, a's too, which any state with the code
    // would take.
    let (mut loaded, checksum) = loaded_from("state-signature-list-pending", &node, &signers);
    let checked = loaded.chain.state_signatures;
    let of_the_loaded_state = ["a", "b", "c"].map(|name| {
        state_signature_arrives(&mut loaded.chain, &head8, &checksum, name, claim_of(name))
    });
    let missing = || Err(MISSING.to_string());
    assert_eq!(
        of_the_loaded_state,
        [missing(), missing(), missing()],
        "of a state that came by a snapshot, with a change pending"
    );
    assert_eq!(loaded.chain.state_signatures, checked);
}
