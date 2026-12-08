//! A pending change of the producers that is replaced by a change of the
//! verify services, with every header made by a real block context: what
//! the producer puts in `authCode`, and what `BlockHeaderState::next` then
//! requires of it.
//!
//! The header state judges such a block against the pending consensus,
//! which is what the producer compared with. (It used to judge it against
//! the current producers', and the block was refused, "Missing required
//! code", by the producer itself and by a node that followed.)
//!
//! The chain: a genesis block with a `transact` that does nothing and the
//! conformance service (`psinode-replay/conformance`), privileged, which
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

const CONFORMANCE_WASM: &[u8] =
    include_bytes!("../../psinode-replay/conformance/native-conformance.wasm");

/// A `transact` that accepts every call and does nothing (the `startBlock`
/// transaction of each block included).
const TRANSACT_WAT: &str = r#"
(module
  (memory 1)
  (func (export "start") (param i64))
  (func (export "called") (param i64 i64))
  (func (export "processTransaction")))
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
        r#"(module (memory 1) (func (export "start") (param i64)) (func (export "called") (param i64 i64)) (func (export "tag") (result i32) (i32.const {tag})))"#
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
    time: i64,
}

/// One write of a script.
enum Put {
    Status(StatusRow),
    Code(CodeRow),
    CodeByHash(CodeByHashRow),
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
        let system_context = Rc::new(SystemContext::new(shared.clone(), WasmCache::new(16, None).unwrap()));
        let chain = ForkDb::new(system_context.clone()).unwrap();
        let mut node = Producing {
            _scratch: scratch,
            system_context,
            shared,
            chain,
            handle: 0,
            time: 1_000_000,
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
        self.time += 1_000_000;
        self.chain
            .start_block(BlockTime::from_ticks(self.time), account("a"), 0, irreversible)
            .unwrap();
        self.chain.get_block_context().unwrap().clone()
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
        let tc = TransactionContext::new(bc, Rc::new(SignedTransaction::default()), DbMode::transaction());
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
        result.unwrap_or_else(|e| panic!("script: {}\n{trace}", e.what()));
        session.commit().unwrap();
        trace.action_traces[0].raw_retval.clone()
    }

    /// Writes rows of the native database from inside the block being
    /// built, through `kvPut`.
    fn put(&mut self, bc: &Rc<BlockContext>, rows: &[Put]) {
        let u32le = |v: u32| v.to_le_bytes();
        let bytes = |data: &mut Vec<u8>, b: &[u8]| {
            data.extend_from_slice(&(b.len() as u32).to_le_bytes());
            data.extend_from_slice(b);
        };
        // kvOpen(native, no prefix, read and write)
        let mut open = b"PSICONF\x01".to_vec();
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
            };
            data.extend_from_slice(&u32le(16));
            data.extend_from_slice(&u32le(self.handle));
            bytes(&mut data, &key);
            bytes(&mut data, &value);
        }
        self.run(bc, data);
    }

    /// The rows that make `name` a verify service with `code`.
    fn verify_service(name: &str, code: &[u8]) -> [Put; 2] {
        let hash = psibase::sha256(code);
        [
            Put::CodeByHash(CodeByHashRow {
                codeHash: hash,
                vmType: 0,
                vmVersion: 1,
                code: code.to_vec(),
            }),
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
        let mut status: StatusRow = bc.db.kv_get(StatusRow::DB, &psibase::status_key()).unwrap().unwrap();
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
        let status: StatusRow = db.kv_get(StatusRow::DB, &psibase::status_key()).unwrap().unwrap();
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

/// Block 3 sets the producers `{a, b, c}` and installs the verify service
/// `verify-x`, in one block: one announcement, with the code of x. Block 4,
/// while the change is pending, installs `verify-y`: the consensus is
/// announced again and the header carries the code of y alone. The
/// producer takes the block it has made, and so does a node that is sent
/// the header.
#[test]
fn a_block_that_replaces_a_change_which_added_a_verify_service_is_taken() {
    let x = verify_code(1);
    let y = verify_code(2);
    let mut node = Producing::new("replaced-xy");

    // Block 3: producers and x.
    let bc = node.start();
    let mut rows = vec![Producing::set_producers(&bc)];
    rows.extend(Producing::verify_service("verify-x", &x));
    node.put(&bc, &rows);
    let (header3, state3) = node.finish(bc);
    let state3 = state3.expect("block 3 is produced");
    assert_eq!(header3.blockNum, 3);
    // One announcement holds both: the new producers and the service.
    let announced = header3.newConsensus.clone().expect("block 3 announces");
    assert!(matches!(&announced.data, ConsensusData::CftConsensus(c) if c.producers.len() == 3));
    assert_eq!(services(&header3), [account("verify-x")]);
    assert_eq!(code_hashes(&header3), Some(vec![psibase::sha256(&x)]));
    assert_eq!(state3.next_producers_block_num, 3);
    assert_eq!(node.stored_head(), 3);

    // Block 4: y. The change is still pending (block 4 commits 2).
    let bc = node.start();
    node.put(&bc, &Producing::verify_service("verify-y", &y));
    let (header4, state4) = node.finish(bc);
    assert_eq!((header4.blockNum, header4.commitNum), (4, 2));
    // The block context announced the consensus again, with both
    // services, and listed the code that is new against the pending
    // consensus: y alone.
    assert_eq!(services(&header4), [account("verify-x"), account("verify-y")]);
    assert_eq!(code_hashes(&header4), Some(vec![psibase::sha256(&y)]));
    assert!(matches!(&header4.newConsensus.as_ref().unwrap().data, ConsensusData::CftConsensus(c) if c.producers.len() == 3));

    // The producer takes its own block: the fork database and the stored
    // chain are both at block 4, and the change starts again there.
    let state4 = state4.expect("the producer refused its own block 4");
    assert_eq!(state4.next_producers_block_num, 4);
    assert_eq!(node.chain.get_head_state().block_num(), 4);
    assert_eq!(node.stored_head(), 4);

    // A node that is sent the header takes it too.
    node.follow(&state3, &header4).unwrap();

    // A header that also carries the code of x, which the pending
    // consensus already had, is taken as well: the check wants every code
    // that is new and allows any code of the announced services.
    // (`authCode` is no part of a block's id: it is the same block.)
    let mut with_both = header4.clone();
    let mut code = with_both.authCode.clone().unwrap();
    code.push(psibase::BlockHeaderCode {
        vmType: 0,
        vmVersion: 1,
        code: x.clone(),
    });
    with_both.authCode = Some(code);
    assert_eq!(psibase::block_id(&with_both), psibase::block_id(&header4));
    node.follow(&state3, &with_both).unwrap();
}

/// The same with the producers set first and the services after: block 3
/// sets the producers, block 4 installs x (the first replacement), block 5
/// installs y (the second). Both are taken.
#[test]
fn a_second_replacement_is_taken() {
    let x = verify_code(1);
    let y = verify_code(2);
    let mut node = Producing::new("replaced-p-x-y");

    let bc = node.start();
    let rows = [Producing::set_producers(&bc)];
    node.put(&bc, &rows);
    let (header3, state3) = node.finish(bc);
    assert!(state3.is_some());
    assert_eq!(services(&header3), []);
    assert_eq!(header3.authCode, None);

    let bc = node.start();
    node.put(&bc, &Producing::verify_service("verify-x", &x));
    let (header4, state4) = node.finish(bc);
    let state4 = state4.expect("the first replacement is produced");
    assert_eq!(services(&header4), [account("verify-x")]);
    assert_eq!(code_hashes(&header4), Some(vec![psibase::sha256(&x)]));
    // The change starts again at block 4.
    assert_eq!(state4.next_producers_block_num, 4);

    let bc = node.start();
    node.put(&bc, &Producing::verify_service("verify-y", &y));
    let (header5, state5) = node.finish(bc);
    assert_eq!(services(&header5), [account("verify-x"), account("verify-y")]);
    assert_eq!(code_hashes(&header5), Some(vec![psibase::sha256(&y)]));
    let state5 = state5.expect("the producer refused its own block 5");
    assert_eq!(state5.next_producers_block_num, 5);
    assert_eq!(node.chain.get_head_state().block_num(), 5);
    assert_eq!(node.stored_head(), 5);
    node.follow(&state4, &header5).unwrap();
}

/// No producer change at all, on a chain of one producer: `verify-x` is
/// installed in block 3 and `verify-y` in block 4, the next block. The
/// producer has block 3 as irreversible when it starts block 4, but the
/// change block 3 announced is still pending in block 4 (a pending
/// consensus takes over in the block after the one whose `commitNum`
/// reaches it). Block 4 is taken.
#[test]
fn two_verify_services_in_two_consecutive_blocks_of_a_single_producer() {
    let x = verify_code(1);
    let y = verify_code(2);
    let mut node = Producing::new("replaced-x-y");

    let bc = node.start();
    node.put(&bc, &Producing::verify_service("verify-x", &x));
    let (header3, state3) = node.finish(bc);
    let state3 = state3.expect("block 3 is produced");
    assert_eq!(services(&header3), [account("verify-x")]);
    assert_eq!(header3.commitNum, 2);

    let bc = node.start_with(3);
    node.put(&bc, &Producing::verify_service("verify-y", &y));
    let (header4, state4) = node.finish(bc);
    assert_eq!(header4.commitNum, 3);
    assert_eq!(services(&header4), [account("verify-x"), account("verify-y")]);
    assert_eq!(code_hashes(&header4), Some(vec![psibase::sha256(&y)]));
    assert!(state4.is_some(), "the producer refused its own block 4");
    assert_eq!(node.chain.get_head_state().block_num(), 4);
    assert_eq!(node.stored_head(), 4);
    node.follow(&state3, &header4).unwrap();
}

/// The control: with a block in between, in which the first change takes
/// over, the second installation is an announcement of its own and is
/// taken.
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
    node.put(&bc, &Producing::verify_service("verify-y", &y));
    let (header5, state5) = node.finish(bc);
    assert_eq!(services(&header5), [account("verify-x"), account("verify-y")]);
    assert_eq!(code_hashes(&header5), Some(vec![psibase::sha256(&y)]));
    assert!(state5.is_some(), "the producer refused block 5");
    assert_eq!(node.chain.get_head_state().block_num(), 5);
}
