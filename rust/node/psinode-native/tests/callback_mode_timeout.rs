//! A call in the callback mode, on a node that applies a block, when the
//! node's own run of the call runs out of time
//! (doc/consensus/host-api.md, section 4: "Only a timeout comes out").
//!
//! What such a call answers a transaction is what the block recorded; the
//! node runs the callee all the same, and whatever that run ends with is
//! dropped. That the run's aborts, traps and refusals are dropped is
//! `tests/native_functions.rs`
//! (`a_node_that_applies_a_block_drops_a_callbacks_failure_that_began_in_its_callee`
//! and the tests after it). Here the one failure that is not: the run was
//! cut off for its time.
//!
//! The chain is that of those tests, cut down to the one call: a
//! `transact` that calls `cb` in the callback mode for every transaction
//! and keeps what it was told, and a `cb` that returns "ok". A node that
//! applies the chain's blocks runs code of its own in place of `cb`, as a
//! node's own packages stand for a chain's services.
//!
//! WHERE THE TIME COMES FROM. No sleep and no limit that has to be long
//! enough: the thread has a time budget (`budget.rs`) that nothing begins,
//! and the node's own `cb` sends to a socket of the test's, which is told
//! of the send on the node's thread, inside the callee's run. There the
//! test either refuses the send (the run fails, and not for its time) or
//! begins the budget with no time at all, after which the callee loops
//! until the budget's clock cuts it off. So the run that is cut off is
//! the callee's, every time, however slow the machine is.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, Block, Checksum256, Claim, CodeByHashRow, CodeRow, DbId,
    GenesisActionData, GenesisService, HttpSocketInfo, SignedTransaction, SocketInfo, SocketRow,
    Transaction, TransactionTrace,
};
use psinode_native::block_context::BlockContext;
use psinode_native::budget::{BudgetClock, ThreadBudget};
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase, Writer, WriterPtr};
use psinode_native::prover::FixedProver;
use psinode_native::socket::{Socket, SocketBase, Sockets};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_native::{Error, Result};
use psinode_storage::{DatabaseConfig, OpenMode};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

// ── The chain ───────────────────────────────────────────────────────────────

/// The chain's `transact`. For every transaction it calls `cb` in the
/// callback mode (the value 2 of `call`'s flags) and puts `call`'s result
/// (8 bytes) and the first 8 bytes it was given under the key `answer` of
/// the `service` database.
///
/// After the call it enters no function of its own and goes round no
/// loop: those are the places where code that was cut off stops. So if a
/// node went on after a callee that was cut off, this code would end as
/// if nothing had happened, and the block would be applied.
fn transact() -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
  (import "env" "call"
    (func $call (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
  (import "env" "kvOpen" (func $kvOpen (param i32 i32 i32 i32) (result i32)))
  (import "env" "kvPut" (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
  (memory (export "memory") 1)
  (data (i32.const 16) "answer")
  ;; (the transaction is placed at 1024 for processTransaction)
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "processTransaction") (param i32 i32)
    (i64.store (i32.const 512)
      (call $call (i64.const {transact}) (i64.const {cb}) (i64.const 0)
        (i32.const 0) (i32.const 0) (i64.const 2) (i32.const 520) (i32.const 8)))
    (drop (call $kvPut
      (call $kvOpen (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 3))
      (i32.const 16) (i32.const 6) (i32.const 512) (i32.const 16) (i32.const 0)))))"#,
        transact = psibase::TRANSACTION_SERVICE.value as i64,
        cb = account("cb").value as i64
    ))
    .unwrap()
}

/// The chain's `cb`: it returns "ok".
const RETURNS_OK: &str = r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "ok")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const 2))))"#;

/// What a node of the test runs in place of the chain's `cb`: it sends
/// three bytes to the node's first socket and then loops without end.
const SENDS_AND_LOOPS: &str = r#"(module
  (import "env" "socketSend" (func $socketSend (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "now")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (drop (call $socketSend (i32.const 2) (i32.const 0) (i32.const 3) (i32.const 0)))
    (loop $on (br $on))))"#;

fn signed(transaction: Transaction) -> SignedTransaction {
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

/// The first block's transaction: `transact`, and `cb`, which may be
/// called in the callback mode.
fn genesis() -> SignedTransaction {
    let service = |name: AccountNumber, flags: u64, code: &[u8]| {
        GenesisService::of_module(name, flags, 1, code)
    };
    signed(Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            rawData: psio::to_pssz(&GenesisActionData {
                debug: None,
                memo: String::new(),
                services: vec![
                    service(
                        psibase::TRANSACTION_SERVICE,
                        CodeRow::IS_PRIVILEGED,
                        &transact(),
                    ),
                    service(
                        account("cb"),
                        CodeRow::ALLOW_CALLBACK_MODE,
                        &wat::parse_str(RETURNS_OK).unwrap(),
                    ),
                ],
            }),
            ..Default::default()
        }],
        claims: Vec::new(),
    })
}

/// A transaction of the chain after its first block: `transact` makes the
/// call for it.
fn calling() -> SignedTransaction {
    signed(Transaction {
        tapos: Default::default(),
        actions: vec![Action::default()],
        claims: Vec::new(),
    })
}

/// What `transact` keeps of a call that was answered "ok": the size 2,
/// and the bytes in a destination of 8.
fn told_ok() -> Option<Vec<u8>> {
    Some([2i64.to_le_bytes().to_vec(), b"ok\0\0\0\0\0\0".to_vec()].concat())
}

// ── The socket the node's own code sends to ─────────────────────────────────

/// What the test's socket does when it is sent to.
#[derive(Clone, Copy)]
enum OnSend {
    /// It refuses the send: the run that sent fails with [`NOT_TAKEN`].
    Refuses,
    /// It takes the send, and the thread's budget begins with no time:
    /// the run that sent is cut off where it next loops.
    TimeIsUp,
}

/// The socket's refusal of a send.
const NOT_TAKEN: &str = "the socket takes no send";

struct Hook {
    base: SocketBase,
    budget: Arc<ThreadBudget>,
    on_send: Cell<OnSend>,
    sends: Cell<u32>,
}

impl Socket for Hook {
    fn base(&self) -> &SocketBase {
        &self.base
    }
    fn send(self: Rc<Self>, _writer: &Writer, data: &[u8], _flags: u32) -> Result<()> {
        assert_eq!(data, b"now");
        self.sends.set(self.sends.get() + 1);
        match self.on_send.get() {
            OnSend::Refuses => Err(Error::msg(NOT_TAKEN)),
            OnSend::TimeIsUp => {
                self.budget.begin(Some(Duration::ZERO));
                Ok(())
            }
        }
    }
    fn info(&self) -> SocketInfo {
        SocketInfo::HttpSocketInfo(HttpSocketInfo {
            endpoint: None,
            tls: None,
        })
    }
}

// ── Nodes ───────────────────────────────────────────────────────────────────

struct Node {
    system_context: Rc<SystemContext>,
    writer: WriterPtr,
    revision: ConstRevisionPtr,
    /// The traces of the transactions of the last block this node
    /// applied, or began to apply
    traces: Vec<TransactionTrace>,
    /// The last field: the folder is removed when the database in it has
    /// been closed.
    _scratch: Scratch,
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
            system_context,
            writer,
            revision,
            traces: Vec::new(),
            _scratch: scratch,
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

    /// Produces a block of these transactions.
    fn produce(
        &mut self,
        transactions: Vec<SignedTransaction>,
        undo: bool,
    ) -> (Block, Checksum256) {
        let bc = self.context(true);
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        for transaction in transactions {
            let (trace, result) = bc.push_transaction(transaction, undo, true);
            result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
        }
        let (revision, id) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .unwrap();
        self.revision = revision;
        let block = bc.current.borrow().clone();
        (block, id)
    }

    /// Applies a block another node produced: its id here, or the failure
    /// the node's run of its transactions ended with. A block that failed
    /// leaves the node where it was.
    fn apply(&mut self, block: &Block) -> Result<Checksum256> {
        let bc = self.context(false);
        bc.make_state_delta(block.header.previousDelta)?;
        bc.start_block(block.clone())?;
        let executed = bc.exec_all_in_block(None);
        self.traces = bc.transaction_traces.borrow().clone();
        executed?;
        let (revision, id) =
            bc.write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)?;
        self.revision = revision;
        Ok(id)
    }

    /// This node runs [`SENDS_AND_LOOPS`] in place of the chain's `cb`
    /// wherever a node may run its own (a call in the callback mode), has
    /// a socket for that code to send to, and its thread has a time
    /// budget that nothing has begun. The code is privileged, as a
    /// node's own service has to be to send to a socket.
    fn runs_its_own(&self, on_send: OnSend) -> Watched {
        let module = wat::parse_str(SENDS_AND_LOOPS).unwrap();
        // (stored as the chain stores code: known by the hash of what is
        // kept)
        let by_hash = CodeByHashRow::of_module(&module, 0, 0);
        let row = CodeRow {
            codeNum: account("cb"),
            flags: CodeRow::IS_REPLACEMENT | CodeRow::IS_PRIVILEGED,
            codeHash: by_hash.codeHash,
            vmType: 0,
            vmVersion: 0,
        };
        let shared = &self.system_context.shared_database;
        for (key, value) in [
            (psio::to_key(&row.key()), psio::to_pssz(&row)),
            (psio::to_key(&by_hash.key()), psio::to_pssz(&by_hash)),
        ] {
            shared
                .kv_put_subjective(&self.writer, DbId::NativeSubjective, &key, &value)
                .unwrap();
        }

        let clock = BudgetClock::new(Duration::from_millis(1));
        let budget = clock.register();
        *self.system_context.thread_budget.borrow_mut() = Some(budget.clone());

        let sockets = Sockets::new(shared.clone()).unwrap();
        *self.system_context.sockets.borrow_mut() = Some(sockets.clone());
        let socket = Rc::new(Hook {
            base: SocketBase::new(),
            budget: budget.clone(),
            on_send: Cell::new(on_send),
            sends: Cell::new(0),
        });
        let as_socket: Rc<dyn Socket> = socket.clone();
        sockets.add(&self.writer, &as_socket, None, None).unwrap();
        // (the number the code sends to)
        assert_eq!(socket.base().id.get(), SocketRow::UNRESERVED_START);
        Watched {
            socket,
            budget,
            _clock: clock,
        }
    }

    /// The row the chain's `transact` keeps, as this node's head has it
    fn answer(&self) -> Option<Vec<u8>> {
        let database = Database::new(
            self.system_context.shared_database.clone(),
            self.revision.clone(),
        );
        let _reading = database.start_read().unwrap();
        database
            .kv_get_raw(DbId::Service, b"answer")
            .unwrap()
            .map(|row| row.to_vec())
    }

    /// The error the trace of the last block's transaction has at the
    /// call its action made: the call in the callback mode.
    fn error_at_the_call(&self) -> Option<String> {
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

/// What a test holds of a node that runs its own `cb`: the socket that
/// code sends to, and the budget of the node's thread with its clock.
struct Watched {
    socket: Rc<Hook>,
    budget: Arc<ThreadBudget>,
    _clock: BudgetClock,
}

// ── Only a timeout comes out ────────────────────────────────────────────────

/// A NODE THAT APPLIES A BLOCK RETURNS A TIMEOUT OF ITS RUN OF A CALL IN
/// THE CALLBACK MODE, AND DROPS EVERY OTHER FAILURE OF THAT RUN. Two
/// nodes apply the same block, in which a transaction made such a call
/// and was answered "ok". Both run the same code of their own for the
/// call. It fails on both, and the one thing that differs is why.
///
/// DROPPED: the code's send is refused, so its run fails with the
/// socket's words. That is the node's own business: the transaction is
/// answered what the block recorded, the block is applied under its id,
/// and only the node's trace says what happened at the call.
///
/// RETURNED: the code's run is cut off for its time. The failure of the
/// call is the timeout itself, typed as one, and it ends the node's run
/// of the block: nothing is applied and the node's head is where it was.
/// A timeout says nothing of the block (the node that takes blocks
/// leaves such a block neither taken nor refused), so it must not be
/// swallowed with the failures that do not matter: a node that went on
/// would apply a block on a run it had given up, with instances that
/// were told to stop. And the node goes on afterwards: the same block,
/// applied again with time enough, is taken.
#[test]
fn a_node_that_applies_a_block_returns_a_callbacks_timeout_and_drops_its_other_failures() {
    const TIMED_OUT: &str = "transaction timed out";
    assert_eq!(Error::Timeout.what(), TIMED_OUT);

    // The node that produces runs the chain's `cb`: the call returns
    // "ok", and the block records the answer.
    let mut producer = Node::new("callback-timeout-producer");
    let (first, first_id) = producer.produce(vec![genesis()], false);
    let (block, id) = producer.produce(vec![calling()], true);
    assert_eq!(block.transactions.len(), 1);
    assert_eq!(block.subjectiveData, vec![vec![b"ok".to_vec()]]);
    assert_eq!(producer.answer(), told_ok());

    // DROPPED. The run of the node's own code fails where it sends.
    let mut drops = Node::new("callback-timeout-drops");
    assert_eq!(drops.apply(&first), Ok(first_id));
    let watched = drops.runs_its_own(OnSend::Refuses);
    assert_eq!(drops.apply(&block), Ok(id));
    assert_eq!(drops.answer(), told_ok());
    assert_eq!(drops.error_at_the_call().as_deref(), Some(NOT_TAKEN));
    assert_eq!(drops.traces[0].error_text(), None);
    assert_eq!(watched.socket.sends.get(), 1);
    // (and no clock had a part in it)
    assert!(!watched.budget.end());
    assert_eq!(watched.budget.cut(), 0);

    // RETURNED. The same code is sent on, loops, and is cut off.
    let mut times_out = Node::new("callback-timeout-returns");
    assert_eq!(times_out.apply(&first), Ok(first_id));
    let watched = times_out.runs_its_own(OnSend::TimeIsUp);
    assert_eq!(times_out.apply(&block), Err(Error::Timeout));
    // It was the callee's run that was cut off, inside the call, and the
    // transaction ended with the same failure.
    assert_eq!(times_out.error_at_the_call().as_deref(), Some(TIMED_OUT));
    assert_eq!(times_out.traces[0].error_text().as_deref(), Some(TIMED_OUT));
    assert_eq!(watched.socket.sends.get(), 1);
    assert!(watched.budget.end(), "the clock cut the run off");
    assert_eq!(watched.budget.cut(), 1);
    // Nothing of the block is on this node.
    assert_eq!(times_out.answer(), None);

    // The node goes on. With time enough its run of the call fails as
    // the other node's did, which is dropped, and the block is taken.
    watched.socket.on_send.set(OnSend::Refuses);
    assert_eq!(times_out.apply(&block), Ok(id));
    assert_eq!(times_out.answer(), told_ok());
    assert_eq!(times_out.error_at_the_call().as_deref(), Some(NOT_TAKEN));
    assert_eq!(watched.socket.sends.get(), 2);
    assert!(!watched.budget.end());
    assert_eq!(watched.budget.cut(), 1);
}
