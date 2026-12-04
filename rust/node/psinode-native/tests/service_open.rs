//! Which code runs when a service is opened (gofractally/psibase#2402).
//!
//! Opening a service reads its code row from the node-local database (in
//! the modes that run node-local services) and from the chain's, and checks
//! that the code record the row names exists. These cases pin what those
//! reads decide in every situation where the rows change: a write earlier
//! in the same transaction, a write that is rolled back, a row or a record
//! that is removed, flags that change, node-local rows installed, changed
//! and removed between requests and during one, blocks that change code,
//! and forks. They were written against the node as it read the rows every
//! time, and pass unchanged with the rows remembered
//! (`execution_context.rs`, "What is remembered of an open"): the outcome of
//! an open, and the text of its error, do not depend on what is remembered.
//!
//! The C++ node's twin of this file is
//! `libraries/psibase/native/tests/ServiceOpenTests.cpp`: the same cases
//! with the same outcomes, but for the last part of the request case (in
//! the C++ node any thread publishes, so there the other thread removes
//! the row; here only the node's thread does, and the other thread reads).

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, BlockHeader, BlockHeaderAuthAccount, BlockHeaderCode,
    BlockHeaderWasmConfig, CodeByHashRow, CodeRow, Consensus, DbId, SignedTransaction, StatusRow,
    WasmConfigRow,
};
use psinode_native::fork_db::BlockAuthState;
use psinode_native::block_context::BlockContext;
use psinode_native::db::{ConstRevisionPtr, Database, SharedDatabase, WriterPtr};
use psinode_native::db_mode::DbMode;
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::TransactionContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::rc::Rc;

/// Two services that can be told apart by what a call returns. The first
/// keeps a counter, 7 in a new instance, and returns it after adding one.
const COUNTER_WAT: &str = r#"
(module
  (import "env" "setRetval" (func $retval (param i32 i32)))
  (memory 1)
  (global $counter (mut i32) (i32.const 7))
  (func (export "start") (param i64))
  (func (export "called") (param i64 i64)
    global.get $counter i32.const 1 i32.add global.set $counter
    i32.const 0 global.get $counter i32.store
    i32.const 0 i32.const 4 call $retval))
"#;
/// The second has the two entry points and nothing else: it returns nothing.
const EMPTY_WAT: &str = r#"
(module
  (func (export "start") (param i64))
  (func (export "called") (param i64 i64)))
"#;

const NATIVE: DbId = DbId::Native;
const LOCAL: DbId = DbId::NativeSubjective;

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

fn record(code: &[u8]) -> CodeByHashRow {
    CodeByHashRow {
        codeHash: psibase::sha256(code),
        vmType: 0,
        vmVersion: 0,
        code: code.to_vec(),
    }
}

// The rows are written as a privileged service's kvPut writes them: with
// `Database::kv_put`, in the session of the context that runs.
fn store(db: &Database, place: DbId, code: &[u8]) {
    let row = record(code);
    db.kv_put(place, &row.key(), &row).unwrap();
}
fn unstore(db: &Database, place: DbId, code: &[u8]) {
    db.kv_remove(place, &record(code).key()).unwrap();
}
/// `code` `None`: a row without code
fn point(db: &Database, place: DbId, service: AccountNumber, code: Option<&[u8]>, flags: u64) {
    let row = CodeRow {
        codeNum: service,
        flags,
        codeHash: code.map(psibase::sha256).unwrap_or_default(),
        vmType: 0,
        vmVersion: 0,
    };
    db.kv_put(place, &row.key(), &row).unwrap();
}
fn unpoint(db: &Database, place: DbId, service: AccountNumber) {
    db.kv_remove(place, &psibase::code_key(service)).unwrap();
}

fn outcome(retval: &[u8]) -> String {
    match retval.len() {
        0 => "empty".into(),
        4 => format!("counter:{}", u32::from_le_bytes(retval.try_into().unwrap())),
        _ => "other".into(),
    }
}

fn action(service: AccountNumber) -> Action {
    Action {
        service,
        ..Default::default()
    }
}

/// The first call a transaction context makes
fn first(tc: &TransactionContext, service: AccountNumber) -> String {
    match tc.exec_non_trx_action(0, action(service)) {
        Ok(()) => {
            let trace = tc.take_trace();
            outcome(&trace.action_traces.last().unwrap().raw_retval)
        }
        Err(e) => {
            tc.take_trace();
            format!("error: {}", e.what())
        }
    }
}
/// A further call of the same context
fn again(tc: &TransactionContext, service: AccountNumber) -> String {
    match tc.exec_called_action(0, action(service)) {
        (trace, Ok(())) => outcome(&trace.raw_retval),
        (_, Err(e)) => format!("error: {}", e.what()),
    }
}
/// One call in a context of its own
fn call(block: &Rc<BlockContext>, mode: DbMode, service: AccountNumber) -> String {
    let tc = TransactionContext::new(block, Rc::new(SignedTransaction::default()), mode);
    first(&tc, service)
}

struct Node {
    _scratch: Scratch,
    shared: SharedDatabase,
    system: Rc<SystemContext>,
    writer: WriterPtr,
    counter: Vec<u8>,
    empty: Vec<u8>,
    a: AccountNumber,
    b: AccountNumber,
    c: AccountNumber,
    x: AccountNumber,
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
        let system = Rc::new(SystemContext::new(
            shared.clone(),
            WasmCache::new(16, None).unwrap(),
        ));
        let writer = shared.create_writer();
        Node {
            _scratch: scratch,
            shared,
            system,
            writer,
            counter: wat::parse_str(COUNTER_WAT).unwrap(),
            empty: wat::parse_str(EMPTY_WAT).unwrap(),
            a: account("vm-a"),
            b: account("vm-b"),
            c: account("vm-c"),
            x: account("vm-x"),
        }
    }
    fn head_block(&self) -> Rc<BlockContext> {
        self.on(&self.shared.get_head())
    }
    /// A context that writes on a state
    fn on(&self, base: &ConstRevisionPtr) -> Rc<BlockContext> {
        BlockContext::new(&self.system, base.clone(), self.writer.clone(), true).unwrap()
    }
    /// A section on the node-local databases that is published
    fn local(&self, db: &Database, f: impl FnOnce()) {
        db.checkout_subjective().unwrap();
        f();
        assert!(db.commit_subjective().unwrap());
    }
    /// The state of a block made on `base`: `f` runs in the block
    fn block(
        &self,
        base: &ConstRevisionPtr,
        id: u8,
        f: impl FnOnce(&Rc<BlockContext>),
    ) -> ConstRevisionPtr {
        let context = self.on(base);
        f(&context);
        let mut block_id = [0u8; 32];
        block_id[0] = id;
        context.write_session_revision(&block_id).unwrap()
    }
    /// A query on a state
    fn query(&self, revision: &ConstRevisionPtr, service: AccountNumber) -> String {
        let context = BlockContext::new_read_only(&self.system, revision.clone()).unwrap();
        call(&context, DbMode::verify(), service)
    }
}

#[test]
fn a_code_row_written_in_a_transaction_decides_what_is_opened_after_it() {
    let node = Node::new("open-written");
    let block = node.head_block();
    let db = &block.db;
    let (counter, empty) = (&node.counter[..], &node.empty[..]);
    store(db, NATIVE, counter);
    store(db, NATIVE, empty);
    point(db, NATIVE, node.a, Some(counter), 0);
    point(db, NATIVE, node.b, Some(counter), 0);
    point(db, NATIVE, node.c, Some(counter), 0);
    {
        let tc = TransactionContext::new(
            &block,
            Rc::new(SignedTransaction::default()),
            DbMode::transaction(),
        );
        assert_eq!(first(&tc, node.a), "counter:8");
        point(db, NATIVE, node.a, Some(empty), 0);
        point(db, NATIVE, node.b, Some(empty), 0);
        // A service that is open keeps the code it was opened with until
        // the transaction ends; one opened after the write runs the new
        // code.
        assert_eq!(again(&tc, node.a), "counter:9");
        assert_eq!(again(&tc, node.b), "empty");
        // A row that the same transaction removes
        unpoint(db, NATIVE, node.c);
        assert_eq!(again(&tc, node.c), "error: unknown service account: vm-c");
        point(db, NATIVE, node.c, Some(counter), 0);
        assert_eq!(again(&tc, node.c), "counter:8");
    }
    // The next transaction of the block
    assert_eq!(call(&block, DbMode::transaction(), node.a), "empty");
    assert_eq!(call(&block, DbMode::transaction(), node.b), "empty");
    assert_eq!(call(&block, DbMode::speculative(), node.c), "counter:8");
    // Written again, and again
    point(db, NATIVE, node.a, Some(counter), 0);
    assert_eq!(call(&block, DbMode::transaction(), node.a), "counter:8");
    point(db, NATIVE, node.a, Some(empty), 0);
    assert_eq!(call(&block, DbMode::transaction(), node.a), "empty");
}

#[test]
fn a_code_row_written_by_a_transaction_that_is_rolled_back_is_not_opened() {
    let node = Node::new("open-rolled-back");
    let block = node.head_block();
    let db = &block.db;
    let (counter, empty) = (&node.counter[..], &node.empty[..]);
    let tx = DbMode::transaction();
    store(db, NATIVE, counter);
    store(db, NATIVE, empty);
    point(db, NATIVE, node.a, Some(counter), 0);
    assert_eq!(call(&block, tx, node.a), "counter:8");
    {
        let _session = db.start_write(node.writer.clone()).unwrap();
        point(db, NATIVE, node.a, Some(empty), 0);
        point(db, NATIVE, node.b, Some(empty), 0);
        assert_eq!(call(&block, tx, node.a), "empty");
        assert_eq!(call(&block, tx, node.b), "empty");
        // rolled back
    }
    assert_eq!(call(&block, tx, node.a), "counter:8");
    assert_eq!(call(&block, tx, node.b), "error: unknown service account: vm-b");
    {
        let _session = db.start_write(node.writer.clone()).unwrap();
        unpoint(db, NATIVE, node.a);
        assert_eq!(call(&block, tx, node.a), "error: unknown service account: vm-a");
    }
    assert_eq!(call(&block, tx, node.a), "counter:8");
    {
        // A rolled back transaction inside one that is kept
        let outer = db.start_write(node.writer.clone()).unwrap();
        point(db, NATIVE, node.a, Some(empty), 0);
        {
            let _inner = db.start_write(node.writer.clone()).unwrap();
            point(db, NATIVE, node.a, Some(counter), 0);
            assert_eq!(call(&block, tx, node.a), "counter:8");
        }
        assert_eq!(call(&block, tx, node.a), "empty");
        outer.commit().unwrap();
    }
    assert_eq!(call(&block, tx, node.a), "empty");
}

#[test]
fn a_service_without_a_row_without_code_or_without_its_code_record_is_not_opened() {
    let node = Node::new("open-missing");
    let block = node.head_block();
    let db = &block.db;
    let (counter, empty) = (&node.counter[..], &node.empty[..]);
    store(db, NATIVE, counter);
    point(db, NATIVE, node.a, Some(counter), 0);
    for mode in [
        DbMode::transaction(),
        DbMode::speculative(),
        DbMode::callback(),
        DbMode::rpc(),
    ] {
        assert_eq!(call(&block, mode, node.a), "counter:8");
        assert_eq!(call(&block, mode, node.x), "error: unknown service account: vm-x");
        point(db, NATIVE, node.a, None, 0);
        assert_eq!(call(&block, mode, node.a), "error: service account has no code");
        point(db, NATIVE, node.a, Some(empty), 0);
        assert_eq!(call(&block, mode, node.a), "error: service code record is missing");
        store(db, NATIVE, empty);
        assert_eq!(call(&block, mode, node.a), "empty");
        // The record goes while the row still names it
        unstore(db, NATIVE, empty);
        assert_eq!(call(&block, mode, node.a), "error: service code record is missing");
        unpoint(db, NATIVE, node.a);
        assert_eq!(call(&block, mode, node.a), "error: unknown service account: vm-a");
        point(db, NATIVE, node.a, Some(counter), 0);
        assert_eq!(call(&block, mode, node.a), "counter:8");
    }
}

#[test]
fn the_flags_of_a_code_row_are_those_of_the_row_when_the_service_is_opened() {
    let node = Node::new("open-flags");
    let block = node.head_block();
    let db = &block.db;
    let counter = &node.counter[..];
    store(db, NATIVE, counter);
    let refused = "error: service account vm-a cannot be used in verify mode";
    point(db, NATIVE, node.a, Some(counter), 0);
    assert_eq!(call(&block, DbMode::verify(), node.a), refused);
    assert_eq!(call(&block, DbMode::transaction(), node.a), "counter:8");
    point(db, NATIVE, node.a, Some(counter), CodeRow::IS_VERIFY);
    assert_eq!(call(&block, DbMode::verify(), node.a), "counter:8");
    point(db, NATIVE, node.a, Some(counter), CodeRow::IS_PRIVILEGED);
    assert_eq!(call(&block, DbMode::verify(), node.a), refused);
    {
        let _session = db.start_write(node.writer.clone()).unwrap();
        point(
            db,
            NATIVE,
            node.a,
            Some(counter),
            CodeRow::IS_VERIFY | CodeRow::IS_PRIVILEGED,
        );
        assert_eq!(call(&block, DbMode::verify(), node.a), "counter:8");
    }
    assert_eq!(call(&block, DbMode::verify(), node.a), refused);
}

#[test]
fn a_node_local_code_row_replaces_the_chains_where_node_local_services_run() {
    let node = Node::new("open-local");
    let block = node.head_block();
    let db = &block.db;
    let (counter, empty) = (&node.counter[..], &node.empty[..]);
    store(db, NATIVE, counter);
    point(db, NATIVE, node.a, Some(counter), 0);
    point(db, NATIVE, node.b, Some(counter), 0);
    point(db, NATIVE, node.c, Some(counter), 0);
    let chain = [DbMode::transaction(), DbMode::speculative()];
    let either = [DbMode::callback(), DbMode::rpc()];
    for mode in either {
        assert_eq!(call(&block, mode, node.a), "counter:8");
    }

    // Installed between requests
    node.local(db, || {
        store(db, LOCAL, empty);
        point(db, LOCAL, node.a, Some(empty), 0);
        point(db, LOCAL, node.x, Some(empty), 0);
    });
    for mode in either {
        assert_eq!(call(&block, mode, node.a), "empty");
        assert_eq!(call(&block, mode, node.x), "empty");
        assert_eq!(call(&block, mode, node.b), "counter:8");
    }
    for mode in chain {
        assert_eq!(call(&block, mode, node.a), "counter:8");
        assert_eq!(call(&block, mode, node.x), "error: unknown service account: vm-x");
    }
    // Changed: a row without code is no node-local service
    node.local(db, || point(db, LOCAL, node.a, None, 0));
    for mode in either {
        assert_eq!(call(&block, mode, node.a), "counter:8");
    }
    // Changed: a row that names a record the node does not have. The
    // record of the same code in the chain's database is not looked at.
    node.local(db, || point(db, LOCAL, node.a, Some(counter), 0));
    for mode in either {
        assert_eq!(call(&block, mode, node.a), "error: service code record is missing");
    }
    node.local(db, || store(db, LOCAL, counter));
    for mode in either {
        assert_eq!(call(&block, mode, node.a), "counter:8");
    }
    // The record removed, then the row
    node.local(db, || unstore(db, LOCAL, empty));
    for mode in either {
        assert_eq!(call(&block, mode, node.x), "error: service code record is missing");
    }
    node.local(db, || {
        unpoint(db, LOCAL, node.x);
        unpoint(db, LOCAL, node.a);
    });
    for mode in either {
        assert_eq!(call(&block, mode, node.x), "error: unknown service account: vm-x");
        assert_eq!(call(&block, mode, node.a), "counter:8");
    }
    // A section that is abandoned installs nothing
    {
        let tc = TransactionContext::new(
            &block,
            Rc::new(SignedTransaction::default()),
            DbMode::callback(),
        );
        db.checkout_subjective().unwrap();
        store(db, LOCAL, empty);
        point(db, LOCAL, node.b, Some(empty), 0);
        assert_eq!(first(&tc, node.b), "empty");
        db.abort_subjective().unwrap();
    }
    for mode in either {
        assert_eq!(call(&block, mode, node.b), "counter:8");
    }
}

#[test]
fn a_node_local_code_row_written_during_a_request_decides_what_is_opened_after_it() {
    let node = Node::new("open-local-during");
    let block = node.head_block();
    let db = &block.db;
    let (counter, empty) = (&node.counter[..], &node.empty[..]);
    store(db, NATIVE, counter);
    point(db, NATIVE, node.a, Some(counter), 0);
    point(db, NATIVE, node.b, Some(counter), 0);
    point(db, NATIVE, node.c, Some(counter), 0);
    node.local(db, || store(db, LOCAL, empty));
    let context = |mode: DbMode| {
        TransactionContext::new(&block, Rc::new(SignedTransaction::default()), mode)
    };
    {
        // By the request itself, in a section it abandons
        let tc = context(DbMode::callback());
        assert_eq!(first(&tc, node.a), "counter:8");
        db.checkout_subjective().unwrap();
        point(db, LOCAL, node.a, Some(empty), 0);
        point(db, LOCAL, node.b, Some(empty), 0);
        assert_eq!(again(&tc, node.a), "counter:9");
        assert_eq!(again(&tc, node.b), "empty");
        db.abort_subjective().unwrap();
        assert_eq!(again(&tc, node.b), "empty");
        assert_eq!(again(&tc, node.c), "counter:8");
    }
    assert_eq!(call(&block, DbMode::callback(), node.b), "counter:8");
    {
        // By the request itself, in a section it publishes
        let tc = context(DbMode::callback());
        assert_eq!(first(&tc, node.a), "counter:8");
        node.local(db, || {
            point(db, LOCAL, node.a, Some(empty), 0);
            point(db, LOCAL, node.b, Some(empty), 0);
        });
        assert_eq!(again(&tc, node.a), "counter:9");
        assert_eq!(again(&tc, node.b), "empty");
    }
    assert_eq!(call(&block, DbMode::callback(), node.a), "empty");
    assert_eq!(call(&block, DbMode::rpc(), node.b), "empty");
    {
        // By another context of the node, while the request runs
        let other = node.head_block();
        let tc = context(DbMode::rpc());
        assert_eq!(first(&tc, node.a), "empty");
        node.local(&other.db, || {
            unpoint(&other.db, LOCAL, node.a);
            unpoint(&other.db, LOCAL, node.b);
            point(&other.db, LOCAL, node.c, Some(empty), 0);
        });
        assert_eq!(again(&tc, node.a), "empty");
        assert_eq!(again(&tc, node.b), "counter:8");
        assert_eq!(again(&tc, node.c), "empty");
    }
    assert_eq!(call(&block, DbMode::callback(), node.a), "counter:8");
    {
        // Seen from another thread of the node, which reads and does not
        // write (only the node's thread publishes): between two of its
        // requests the node's thread removes the row.
        use std::sync::mpsc::channel;
        let (to_thread, from_node) = channel::<()>();
        let (to_node, from_thread) = channel::<String>();
        let shared = node.shared.share();
        // The chain's rows are in the block being made here, not in a
        // state another thread can read: it reads them from this one.
        let state = block.db.get_modified_revision().unwrap();
        let c = node.c;
        let thread = std::thread::spawn(move || {
            let shared = shared.attach().unwrap();
            let writer = shared.create_writer();
            let system = Rc::new(SystemContext::new(shared, WasmCache::new(16, None).unwrap()));
            let ask = || {
                // As a query runs on a thread of its own: with the thread's
                // session, which reads and refuses to write.
                let context =
                    BlockContext::new(&system, state.clone(), writer.clone(), true).unwrap();
                let tc = TransactionContext::new(
                    &context,
                    Rc::new(SignedTransaction::default()),
                    DbMode::rpc(),
                );
                first(&tc, c)
            };
            to_node.send(ask()).unwrap();
            from_node.recv().unwrap();
            to_node.send(ask()).unwrap();
        });
        assert_eq!(from_thread.recv().unwrap(), "empty");
        node.local(db, || unpoint(db, LOCAL, node.c));
        to_thread.send(()).unwrap();
        assert_eq!(from_thread.recv().unwrap(), "counter:8");
        thread.join().unwrap();
        assert_eq!(call(&block, DbMode::callback(), node.c), "counter:8");
    }
}

#[test]
fn each_block_and_each_fork_opens_the_code_of_its_own_state() {
    let node = Node::new("open-forks");
    let (counter, empty) = (&node.counter[..], &node.empty[..]);
    let tx = DbMode::transaction();
    let verify = CodeRow::IS_VERIFY;
    // Block 1 installs the service; 2a changes its code after using it, 2b
    // and 3b leave it alone; 3a builds on the change.
    let r1 = node.block(&node.shared.get_head(), 1, |block| {
        let db = &block.db;
        store(db, NATIVE, counter);
        store(db, NATIVE, empty);
        point(db, NATIVE, node.a, Some(counter), verify);
        point(db, NATIVE, node.b, Some(empty), verify);
        assert_eq!(call(block, tx, node.a), "counter:8");
    });
    assert_eq!(node.query(&r1, node.a), "counter:8");
    let r2a = node.block(&r1, 2, |block| {
        let db = &block.db;
        assert_eq!(call(block, tx, node.a), "counter:8");
        point(db, NATIVE, node.a, Some(empty), verify);
        unpoint(db, NATIVE, node.b);
        assert_eq!(call(block, tx, node.a), "empty");
        // A query on the state before, while the block is made
        assert_eq!(node.query(&r1, node.a), "counter:8");
        assert_eq!(node.query(&r1, node.b), "empty");
    });
    let r2b = node.block(&r1, 3, |block| {
        assert_eq!(call(block, tx, node.a), "counter:8");
        // A row of the chain's native database that is no code row
        block.db.kv_put_raw(NATIVE, &[0x27, 0x0f], b"x").unwrap();
    });
    let r3b = node.block(&r2b, 4, |block| {
        assert_eq!(call(block, tx, node.a), "counter:8");
        assert_eq!(call(block, DbMode::callback(), node.b), "empty");
    });
    // From one fork to the other and back
    for _ in 0..2 {
        assert_eq!(node.query(&r2a, node.a), "empty");
        assert_eq!(node.query(&r2a, node.b), "error: unknown service account: vm-b");
        assert_eq!(node.query(&r3b, node.a), "counter:8");
        assert_eq!(node.query(&r3b, node.b), "empty");
        assert_eq!(node.query(&r2b, node.a), "counter:8");
        assert_eq!(node.query(&r1, node.a), "counter:8");
    }
    let r3a = node.block(&r2a, 5, |block| {
        assert_eq!(call(block, tx, node.a), "empty");
        assert_eq!(
            call(block, DbMode::rpc(), node.b),
            "error: unknown service account: vm-b"
        );
    });
    // A block that changes the code back
    let r4a = node.block(&r3a, 6, |block| {
        point(&block.db, NATIVE, node.a, Some(counter), verify);
        assert_eq!(call(block, tx, node.a), "counter:8");
    });
    assert_eq!(node.query(&r3a, node.a), "empty");
    assert_eq!(node.query(&r4a, node.a), "counter:8");
    assert_eq!(node.query(&r3b, node.a), "counter:8");
    assert_eq!(node.query(&r2a, node.a), "empty");
    // A block that is abandoned after it changed code
    {
        let block = node.on(&r4a);
        point(&block.db, NATIVE, node.a, Some(empty), verify);
        assert_eq!(call(&block, tx, node.a), "empty");
    }
    assert_eq!(node.query(&r4a, node.a), "counter:8");
    {
        let block = node.on(&r4a);
        assert_eq!(call(&block, tx, node.a), "counter:8");
    }
    // Another thread reads a state while this one changes code on it
    {
        let block = node.on(&r4a);
        point(&block.db, NATIVE, node.a, Some(empty), verify);
        let shared = node.shared.share();
        let (head, fork) = (r4a.clone(), r2a.clone());
        let a = node.a;
        let (at_head, at_fork) = std::thread::spawn(move || {
            let shared = shared.attach().unwrap();
            let system = Rc::new(SystemContext::new(shared, WasmCache::new(16, None).unwrap()));
            let query = |revision: &ConstRevisionPtr| {
                let context = BlockContext::new_read_only(&system, revision.clone()).unwrap();
                call(&context, DbMode::verify(), a)
            };
            (query(&head), query(&fork))
        })
        .join()
        .unwrap();
        assert_eq!(at_head, "counter:8");
        assert_eq!(at_fork, "empty");
        assert_eq!(call(&block, tx, node.a), "empty");
    }
}

/// What is remembered of an open is bounded (`execution_context.rs`); when
/// the bound is reached everything is forgotten and read again.
#[test]
fn more_services_than_are_remembered_are_opened_as_rightly_as_the_first() {
    let node = Node::new("open-many");
    let (counter, empty) = (&node.counter[..], &node.empty[..]);
    const COUNT: u64 = 4096 + 300;
    let name = |i: u64| AccountNumber::new(0x4000_0000_0000_0000 + i);
    // On the chain the odd ones have the empty code; every seventh has a
    // node-local row with the other code, every eleventh a node-local row
    // without code (which is no node-local service).
    let r1 = node.block(&node.shared.get_head(), 1, |block| {
        let db = &block.db;
        store(db, NATIVE, counter);
        store(db, NATIVE, empty);
        for i in 0..COUNT {
            point(db, NATIVE, name(i), Some(if i % 2 == 1 { empty } else { counter }), 0);
        }
    });
    let block = node.on(&r1);
    let db = &block.db;
    node.local(db, || {
        store(db, LOCAL, counter);
        store(db, LOCAL, empty);
        for i in 0..COUNT {
            if i % 7 == 0 {
                point(db, LOCAL, name(i), Some(if i % 2 == 1 { counter } else { empty }), 0);
            } else if i % 11 == 0 {
                point(db, LOCAL, name(i), None, 0);
            }
        }
    });
    let expected = |i: u64, local: bool| {
        let mut is_empty = i % 2 == 1;
        if local && i % 7 == 0 {
            is_empty = !is_empty;
        }
        if is_empty { "empty" } else { "counter:8" }
    };
    let wrong = |mode: DbMode, local: bool| {
        (0..COUNT)
            .filter(|i| call(&block, mode, name(*i)) != expected(*i, local))
            .count()
    };
    // Twice through all of them where node-local services run (the second
    // time most were forgotten in between), once where they do not.
    assert_eq!(wrong(DbMode::callback(), true), 0);
    assert_eq!(wrong(DbMode::rpc(), true), 0);
    assert_eq!(wrong(DbMode::speculative(), false), 0);
    // What was opened first, last and around the bound, again
    for i in [0, 1, 7, 11, 4095, 4096, 4097, COUNT - 1] {
        assert_eq!(call(&block, DbMode::callback(), name(i)), expected(i, true));
        assert_eq!(call(&block, DbMode::transaction(), name(i)), expected(i, false));
    }
    // And a change is seen as before
    node.local(db, || {
        unpoint(db, LOCAL, name(0));
        point(db, LOCAL, name(1), Some(counter), 0);
        point(db, LOCAL, name(COUNT - 1), None, 0);
    });
    assert_eq!(call(&block, DbMode::callback(), name(0)), "counter:8");
    assert_eq!(call(&block, DbMode::callback(), name(1)), "counter:8");
    assert_eq!(
        call(&block, DbMode::callback(), name(COUNT - 1)),
        expected(COUNT - 1, false)
    );
    assert_eq!(call(&block, DbMode::callback(), name(14)), expected(14, true));
    point(db, NATIVE, name(4096), Some(empty), 0);
    assert_eq!(call(&block, DbMode::callback(), name(4096)), "empty");
    assert_eq!(call(&block, DbMode::transaction(), name(4096)), "empty");
    assert_eq!(call(&block, DbMode::transaction(), name(4094)), "counter:8");
}

#[test]
fn one_thread_that_goes_from_one_state_to_another_and_back_opens_each_states_code() {
    let node = Node::new("open-alternate");
    let (counter, empty) = (&node.counter[..], &node.empty[..]);
    let verify = CodeRow::IS_VERIFY;
    let old = node.block(&node.shared.get_head(), 1, |block| {
        let db = &block.db;
        store(db, NATIVE, counter);
        store(db, NATIVE, empty);
        point(db, NATIVE, node.a, Some(counter), verify);
        point(db, NATIVE, node.b, Some(counter), verify);
    });
    let head = node.block(&old, 2, |block| {
        point(&block.db, NATIVE, node.a, Some(empty), verify);
    });
    for _ in 0..3 {
        assert_eq!(node.query(&old, node.a), "counter:8");
        assert_eq!(node.query(&head, node.a), "empty");
        assert_eq!(node.query(&old, node.a), "counter:8");
        // In contexts that write, too
        {
            let block = node.on(&old);
            assert_eq!(call(&block, DbMode::transaction(), node.a), "counter:8");
            assert_eq!(call(&block, DbMode::callback(), node.b), "counter:8");
        }
        {
            let block = node.on(&head);
            assert_eq!(call(&block, DbMode::transaction(), node.a), "empty");
            assert_eq!(call(&block, DbMode::callback(), node.b), "counter:8");
        }
    }
}

#[test]
fn two_databases_on_one_thread_keep_their_node_local_code_apart() {
    let node = Node::new("open-two-databases");
    let (counter, empty) = (&node.counter[..], &node.empty[..]);
    let r1 = node.block(&node.shared.get_head(), 1, |block| {
        let db = &block.db;
        store(db, NATIVE, counter);
        point(db, NATIVE, node.a, Some(counter), 0);
    });
    node.shared.set_head(&node.writer, r1).unwrap();
    // A copy of the database: the same chain state, node-local databases
    // that are published separately from here on.
    let copy = node.shared.clone_database();
    let system = Rc::new(SystemContext::new(
        copy.clone(),
        WasmCache::new(16, None).unwrap(),
    ));
    let writer = copy.create_writer();
    let one = node.head_block();
    let two = BlockContext::new(&system, copy.get_head(), writer, true).unwrap();
    let both = |first: &str, second: &str| {
        for _ in 0..2 {
            assert_eq!(call(&one, DbMode::callback(), node.a), first);
            assert_eq!(call(&two, DbMode::callback(), node.a), second);
            assert_eq!(call(&one, DbMode::rpc(), node.a), first);
            assert_eq!(call(&two, DbMode::rpc(), node.a), second);
        }
    };
    both("counter:8", "counter:8");
    node.local(&one.db, || {
        store(&one.db, LOCAL, empty);
        point(&one.db, LOCAL, node.a, Some(empty), 0);
    });
    both("empty", "counter:8");
    node.local(&two.db, || {
        store(&two.db, LOCAL, empty);
        point(&two.db, LOCAL, node.a, Some(empty), 0);
    });
    both("empty", "empty");
    node.local(&one.db, || unpoint(&one.db, LOCAL, node.a));
    both("counter:8", "empty");
    node.local(&two.db, || point(&two.db, LOCAL, node.a, None, 0));
    both("counter:8", "counter:8");
}

/// Signatures are verified on states that hold only the auth services: the
/// tree kept in `prevAuthServices`, handed out as a revision, and the states
/// a `BlockAuthState` makes (`fork_db.rs`). Their code may differ from the
/// head's.
#[test]
fn the_auth_services_states_open_their_own_code_not_the_heads() {
    let node = Node::new("open-auth");
    let (counter, empty) = (&node.counter[..], &node.empty[..]);
    // The limits the auth services run under are part of the consensus too
    let limits = WasmConfigRow::default();
    let wasm_config = BlockHeaderWasmConfig {
        numExecutionMemories: limits.numExecutionMemories,
        vmOptions: limits.vmOptions.clone(),
    };
    let service = |code: &[u8]| BlockHeaderAuthAccount {
        codeNum: node.a,
        codeHash: psibase::sha256(code),
        vmType: 0,
        vmVersion: 0,
    };
    // The head runs the counter for `a`; the consensus names the empty code
    // as the auth service `a`.
    let r1 = node.block(&node.shared.get_head(), 1, |block| {
        let db = &block.db;
        store(db, NATIVE, counter);
        store(db, NATIVE, empty);
        point(db, NATIVE, node.a, Some(counter), CodeRow::IS_VERIFY);
        let mut status = StatusRow {
            chainId: [0; 32],
            current: Default::default(),
            head: None,
            consensus: Default::default(),
        };
        status.consensus.current.services = vec![service(empty)];
        status.consensus.current.wasmConfig = wasm_config.clone();
        db.kv_put(StatusRow::DB, &status.key(), &status).unwrap();
    });
    let first = {
        let db = Database::new(node.shared.clone(), r1.clone());
        let _session = db.start_read().unwrap();
        Rc::new(BlockAuthState::read(&node.system, &node.writer, &db).unwrap())
    };
    // A header that changes the auth service to the counter, with its code
    let header = BlockHeader {
        newConsensus: Some(Consensus {
            services: vec![service(counter)],
            wasmConfig: wasm_config.clone(),
            ..Default::default()
        }),
        authCode: Some(vec![BlockHeaderCode {
            vmType: 0,
            vmVersion: 0,
            code: counter.to_vec(),
        }]),
        ..Default::default()
    };
    let second = BlockAuthState::next(&node.system, &node.writer, &first, &header).unwrap();
    assert!(!Rc::ptr_eq(&first, &second));
    // A block that keeps the first state's tree as prevAuthServices
    let r2 = node.block(&r1, 2, |block| {
        block.db.set_prev_auth_services(Some(&first.revision)).unwrap();
    });
    let kept = {
        let db = Database::new(node.shared.clone(), r2.clone());
        let _session = db.start_read().unwrap();
        db.get_prev_auth_services().unwrap().unwrap()
    };
    for _ in 0..3 {
        assert_eq!(node.query(&r1, node.a), "counter:8");
        assert_eq!(node.query(&first.revision, node.a), "empty");
        assert_eq!(node.query(&r2, node.a), "counter:8");
        assert_eq!(node.query(&kept, node.a), "empty");
        assert_eq!(node.query(&second.revision, node.a), "counter:8");
        assert_eq!(node.query(&first.revision, node.a), "empty");
    }
    // A service that is no auth service is not there
    assert_eq!(
        node.query(&first.revision, node.b),
        "error: unknown service account: vm-b"
    );
}
