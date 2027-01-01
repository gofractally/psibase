//! What the executing thread does with a transaction's events
//! (gofractally/psibase#2389, gap 11; `src/ui_event_stream.rs`,
//! `../psinode/UI-EVENTS.md`), on real block contexts and a real fork
//! database, with a `transact` that emits one public event for every
//! transaction it is given:
//!
//! * an execution that is not committed leaves nothing to publish, ever;
//! * with nobody subscribed, a transaction costs the executing thread one
//!   check: nothing is copied, nothing is allocated (counted with a global
//!   allocator that counts per thread), and what was not handed over then
//!   goes with the next transaction once somebody listens;
//! * a block whose events were sent in part and that does not become the
//!   head is said to be abandoned by every way it can end: the context
//!   dropped, `ForkDb::abort_block`, a received block that fails in
//!   `execute_block_state`. A block that is handed over as the head is not.
//!
//! And where a marked event leaves the node (gofractally/psibase#2856): the
//! fork database's own commit point, with that block's id, and nothing
//! before it.

mod common;
use common::Scratch;
use psibase::{
    AccountNumber, Action, BlockTime, Checksum256, Claim, CodeRow, GenesisActionData,
    GenesisService, SignedTransaction, Tapos, Transaction,
};
use psinode_native::block_context::{BlockContext, EmittedEvent};
use psinode_native::db::{ConstRevisionPtr, SharedDatabase, WriterPtr};
use psinode_native::fork_db::{execute_block_state, BlockHeaderState, ForkDb};
use psinode_native::prover::FixedProver;
use psinode_native::system_context::SystemContext;
use psinode_native::ui_events::{
    EventLimits, EventSocketMessage, MarkedOutlet, UiEventFilter, UiEventHub, UiEventSink,
    UiSubscription,
};
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

// ---- allocations of this thread (the method of psinode's
// `tests/logging_cost.rs`) ----

struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
}

// SAFETY: every call is passed to the system allocator unchanged; the
// counter is a thread-local `Cell` with no destructor.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn allocations() -> u64 {
    ALLOCATIONS.with(|count| count.get())
}

// ---- the chain ----

/// The event every transaction emits: public, type bit 1.
fn the_event() -> Vec<u8> {
    psibase::pack_history_event(None, 1, b"emitted")
}

/// A `transact` that emits [`the_event`] for every transaction (and for
/// the block's own first transaction, `startBlock`) and does nothing else.
fn emitting_transact() -> Vec<u8> {
    transact_emitting(&the_event())
}

/// A `transact` that emits `event` for every transaction and does nothing
/// else.
fn transact_emitting(event: &[u8]) -> Vec<u8> {
    let data: String = event.iter().map(|b| format!("\\{b:02x}")).collect();
    wat::parse_str(format!(
        r#"
(module
  (import "env" "emitEvent" (func $emitEvent (param i32 i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "{data}")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32))
  (func (export "processTransaction") (param i32 i32)
    (call $emitEvent (i32.const 0) (i32.const 16) (i32.const {len}))))
"#,
        len = event.len()
    ))
    .unwrap()
}

fn genesis() -> SignedTransaction {
    genesis_with(emitting_transact())
}

/// The genesis transaction of a chain whose `transact` is `transact`.
fn genesis_with(transact: Vec<u8>) -> SignedTransaction {
    let data = GenesisActionData {
        debug: None,
        memo: String::new(),
        services: vec![GenesisService::of_module(
            psibase::TRANSACTION_SERVICE,
            CodeRow::IS_PRIVILEGED,
            1,
            &transact,
        )],
    };
    signed(Transaction {
        tapos: Default::default(),
        actions: vec![Action {
            rawData: psio::to_pssz(&data),
            ..Default::default()
        }],
        claims: Vec::new(),
    })
}

fn signed(transaction: Transaction) -> SignedTransaction {
    SignedTransaction {
        transaction: psio::pssz::Nested::new(&transaction).unwrap(),
        proofs: Vec::new(),
        subjectiveData: None,
    }
}

/// A transaction (the `transact` of these tests does not look at it);
/// `n` makes it another one.
fn transaction(n: u32) -> SignedTransaction {
    signed(Transaction {
        tapos: Tapos {
            expiration: psibase::TimePointSec::from_ticks(i64::from(n)),
            ..Default::default()
        },
        actions: Vec::new(),
        claims: Vec::new(),
    })
}

fn system(scratch: &Scratch) -> (Rc<SystemContext>, SharedDatabase) {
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
    (system_context, shared)
}

/// A hub that sheds nobody for being late, given to the system context.
fn hub_of(system_context: &Rc<SystemContext>) -> Arc<UiEventHub> {
    let limits = EventLimits::default();
    limits.lag_budget_ms.store(u32::MAX, Ordering::Relaxed);
    let hub = UiEventHub::new(limits);
    hub.start();
    *system_context.ui_events.borrow_mut() = Some(hub.clone());
    hub
}

// ---- a socket ----

#[derive(Default)]
struct Capture {
    key: u64,
    messages: Mutex<Vec<Vec<u8>>>,
}
impl UiEventSink for Capture {
    fn ui_key(&self) -> u64 {
        self.key
    }
    fn ui_message(&self, data: Vec<u8>) -> bool {
        self.messages.lock().unwrap().push(data);
        true
    }
    fn ui_backlog(&self) -> usize {
        0
    }
    fn ui_close(&self, _code: u16, _reason: &'static str, _drop_pending: bool) {}
    fn ui_alive(&self) -> bool {
        true
    }
}

/// What the socket was sent since this was last asked: `3:2` is an
/// `EventsOfBlock` of block 3 with two events, `reset 2` an `EventsReset`.
fn sent(hub: &UiEventHub, sink: &Capture) -> Vec<String> {
    hub.drain();
    std::mem::take(&mut *sink.messages.lock().unwrap())
        .iter()
        .map(
            |m| match psio::from_pssz::<EventSocketMessage>(m).unwrap() {
                EventSocketMessage::EventsOfBlock(e) => format!("{}:{}", e.block, e.events.len()),
                EventSocketMessage::EventsReset(r) => format!("reset {}", r.block),
                EventSocketMessage::EventsSubscribed(s) => format!("subscribed {}", s.block),
                EventSocketMessage::EventsGap(g) => format!("gap {}", g.oldest),
                EventSocketMessage::QueryResult(_) => "result".to_string(),
            },
        )
        .collect()
}

/// The time in each `EventsOfBlock` the socket was sent since this was last
/// asked, in the order sent.
fn sent_times(hub: &UiEventHub, sink: &Capture) -> Vec<u32> {
    hub.drain();
    std::mem::take(&mut *sink.messages.lock().unwrap())
        .iter()
        .filter_map(
            |m| match psio::from_pssz::<EventSocketMessage>(m).unwrap() {
                EventSocketMessage::EventsOfBlock(e) => Some(e.time),
                _ => None,
            },
        )
        .collect()
}

/// Subscribes a new socket to the events of `transact` (not the block's
/// own event).
fn subscriber(hub: &UiEventHub, key: u64) -> Arc<Capture> {
    let sink = Arc::new(Capture {
        key,
        ..Default::default()
    });
    assert!(hub.subscribe(
        sink.clone(),
        UiSubscription {
            filters: vec![UiEventFilter {
                service: psibase::TRANSACTION_SERVICE,
                mask: !psinode_native::ui_events::BLOCK_EVENT_BIT,
                user: AccountNumber::default(),
                sub: 1,
                from: 0,
            }],
        },
    ));
    sink
}

// ---- block contexts by hand ----

struct Chain {
    _scratch: Scratch,
    system_context: Rc<SystemContext>,
    writer: WriterPtr,
    revision: ConstRevisionPtr,
}

impl Chain {
    /// A chain of one block (the genesis block).
    fn new(name: &str) -> Chain {
        let scratch = Scratch::new(name);
        let (system_context, shared) = system(&scratch);
        let writer = shared.create_writer();
        let revision = shared.get_head();
        let mut chain = Chain {
            _scratch: scratch,
            system_context,
            writer,
            revision,
        };
        let bc = chain.block(false);
        let (trace, result) = bc.push_transaction(genesis(), false, true);
        result.unwrap_or_else(|e| panic!("genesis: {e}\n{trace}"));
        let (revision, _) = bc
            .write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)
            .unwrap();
        chain.revision = revision;
        chain
    }

    /// The next block, being built; `streamed`: as the fork database makes
    /// the block a producer builds.
    fn block(&self, streamed: bool) -> Rc<BlockContext> {
        let bc = BlockContext::new(
            &self.system_context,
            self.revision.clone(),
            self.writer.clone(),
            true,
        )
        .unwrap();
        bc.keep_ui_events.set(streamed);
        bc.stream_ui_events.set(streamed);
        bc.start(None, AccountNumber::default(), 0, 0).unwrap();
        bc
    }
}

fn applied(bc: &BlockContext, trx: SignedTransaction) {
    let (trace, result) = bc.push_transaction(trx, true, true);
    result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
}

#[test]
fn an_execution_that_is_not_committed_publishes_nothing_ever() {
    let chain = Chain::new("not-committed");
    let hub = hub_of(&chain.system_context);
    let sink = subscriber(&hub, 1);
    assert_eq!(sent(&hub, &sink), ["subscribed 0"]);
    let bc = chain.block(true);
    let block_num = bc.current.borrow().header.blockNum;
    let stream = hub.stream();

    // Executed, successfully, and not committed (no caller does this
    // today): the transaction emitted an event, and none is left
    let (trace, result) = bc.exec(&Rc::new(transaction(1)), None, true, false);
    result.unwrap_or_else(|e| panic!("{e}\n{trace}"));
    assert!(bc.events.borrow().is_empty());
    assert_eq!(stream.sent.transactions.load(Ordering::Relaxed), 0);
    assert!(sent(&hub, &sink).is_empty());

    // The next transaction is committed: exactly its own event is
    // published, not the one before it
    applied(&bc, transaction(2));
    assert_eq!(bc.events.borrow().len(), 1);
    assert_eq!(stream.sent.transactions.load(Ordering::Relaxed), 1);
    assert_eq!(
        stream.sent.transaction_bytes.load(Ordering::Relaxed),
        the_event().len() as u64
    );
    assert_eq!(sent(&hub, &sink), [format!("{block_num}:1")]);

    // What is sent while the block is still being built carries the
    // block's time already: the header's, which is not the block's number
    // and not the 0 that says "not known"
    let block_time = bc.current.borrow().header.time.ticks();
    assert_ne!(block_time, 0);
    assert_ne!(block_time, block_num);
    applied(&bc, transaction(6));
    assert_eq!(sent_times(&hub, &sink), [block_time]);

    // Again between two committed ones, and one that fails (a transaction
    // the block cannot take is not this test's; a failed one takes its
    // events back by itself)
    let (_, result) = bc.exec(&Rc::new(transaction(3)), None, true, false);
    result.unwrap();
    let (_, result) = bc.exec(&Rc::new(transaction(4)), None, true, false);
    result.unwrap();
    applied(&bc, transaction(5));
    assert_eq!(bc.events.borrow().len(), 3);
    assert_eq!(stream.sent.transactions.load(Ordering::Relaxed), 3);
    assert_eq!(
        stream.sent.transaction_bytes.load(Ordering::Relaxed),
        3 * the_event().len() as u64
    );
    assert_eq!(sent(&hub, &sink), [format!("{block_num}:1")]);

    // The context goes and the block was never the head: what was sent of
    // it is taken back, once
    assert_eq!(stream.sent.abandoned.load(Ordering::Relaxed), 0);
    drop(bc);
    assert_eq!(stream.sent.abandoned.load(Ordering::Relaxed), 1);
    assert_eq!(sent(&hub, &sink), [format!("reset {}", block_num - 1)]);
    assert_eq!(hub.counters.resets.load(Ordering::Relaxed), 1);
}

#[test]
fn with_nobody_subscribed_a_transaction_costs_one_check_and_no_allocation() {
    let chain = Chain::new("nobody");
    let hub = hub_of(&chain.system_context);
    hub.drain();
    let stream = hub.stream();
    assert!(!stream.wanted());

    // The call itself: nothing is copied, nothing is allocated, nothing is
    // put in the channel
    let events: Vec<EmittedEvent> = (0..8)
        .map(|_| EmittedEvent {
            service: psibase::TRANSACTION_SERVICE,
            kind: 0,
            event: the_event(),
        })
        .collect();
    let id = Checksum256::default();
    let before = allocations();
    for index in 0..10_000u32 {
        assert!(!hub.publish_transaction(5, 5, index, id, &events));
    }
    assert_eq!(allocations() - before, 0);
    assert_eq!(stream.sent.transactions.load(Ordering::Relaxed), 0);
    assert_eq!(stream.transactions_waiting(), 0);

    // On a block: transactions are applied, their events stay in the
    // block's buffer, nothing is handed over, and the block is not one
    // whose events were sent in part
    let bc = chain.block(true);
    let block_num = bc.current.borrow().header.blockNum;
    applied(&bc, transaction(1));
    applied(&bc, transaction(2));
    assert_eq!(bc.events.borrow().len(), 2);
    assert_eq!(stream.sent.transactions.load(Ordering::Relaxed), 0);
    assert!(bc.take_ui_stream().is_none());

    // Somebody subscribes inside the block. From that moment the executing
    // thread publishes (the subscription counts while it is still in the
    // channel), and the first hand-over carries what waited: the socket is
    // sent the whole block so far, in order
    let sink = subscriber(&hub, 1);
    assert!(stream.wanted());
    applied(&bc, transaction(3));
    assert_eq!(stream.sent.transactions.load(Ordering::Relaxed), 1);
    assert_eq!(
        sent(&hub, &sink),
        [format!("subscribed {}", 0), format!("{block_num}:3")]
    );
    let with_subscriber = allocations();
    assert!(hub.publish_transaction(block_num, block_num, 9, id, &events));
    assert!(allocations() > with_subscriber);

    // The socket goes: nothing again
    hub.unsubscribe(1);
    hub.drain();
    assert!(!stream.wanted());
    let before = allocations();
    assert!(!hub.publish_transaction(block_num, block_num, 10, id, &events));
    assert_eq!(allocations() - before, 0);
    drop(bc);
}

// ---- the fork database ----

fn time(n: i64) -> BlockTime {
    psibase::block_time_from_seconds(1_800_000_000 + n).unwrap()
}

#[test]
fn a_block_that_does_not_become_the_head_is_abandoned_by_every_way_it_ends() {
    let scratch = Scratch::new("abandon");
    let (system_context, _shared) = system(&scratch);
    let hub = hub_of(&system_context);
    let stream = hub.stream();
    let mut db = ForkDb::new(system_context.clone()).unwrap();
    db.set_term(1);
    let producer: AccountNumber = "prod".parse().unwrap();
    let abandoned = || stream.sent.abandoned.load(Ordering::Relaxed);

    // Block 2: the genesis block, produced
    db.start_block(time(1), producer, 1, 0).unwrap();
    let bc = db.get_block_context().expect("a pending block").clone();
    let (trace, result) = bc.push_transaction(genesis(), true, true);
    result.unwrap_or_else(|e| panic!("genesis: {e}\n{trace}"));
    drop(bc);
    let genesis_state = db.finish_block().expect("the genesis block");
    assert_eq!(genesis_state.block_num(), 2);

    let sink = subscriber(&hub, 1);
    assert_eq!(sent(&hub, &sink), ["subscribed 2"]);

    // Block 3 is begun (its first transaction, `startBlock`, emits) and a
    // transaction is applied in it; then the producer gives it up
    db.start_block(time(2), producer, 1, 2).unwrap();
    db.push_transaction(transaction(1)).unwrap();
    assert_eq!(sent(&hub, &sink), ["3:1", "3:1"]);
    assert_eq!(abandoned(), 0);
    db.abort_block();
    assert_eq!(abandoned(), 1);
    assert_eq!(sent(&hub, &sink), ["reset 2"]);

    // Block 3 again, and it is finished: handed over as the head, nothing
    // is taken back
    db.start_block(time(3), producer, 1, 2).unwrap();
    db.push_transaction(transaction(2)).unwrap();
    let produced = db.finish_block().expect("block 3");
    assert_eq!(produced.block_num(), 3);
    assert_eq!(abandoned(), 1);
    assert_eq!(sent(&hub, &sink), ["3:1", "3:1"]);
    assert_eq!(hub.counters.resets.load(Ordering::Relaxed), 1);

    // An abort with nothing sent says nothing (block 4 is begun with
    // nobody subscribed)
    hub.unsubscribe(1);
    hub.drain();
    db.start_block(time(4), producer, 1, 3).unwrap();
    db.abort_block();
    assert_eq!(abandoned(), 1);

    // A received block that fails after some of its transactions were
    // applied: block 3 as it was produced, with one more transaction that
    // cannot be in a block (it says not to broadcast it). (There is no
    // transaction "without subjective data" in a block any more: the
    // section has an entry for each.)
    let sink = subscriber(&hub, 2);
    assert_eq!(sent(&hub, &sink), ["subscribed 3"]);
    let stored = db.get(produced.block_id()).unwrap().expect("the block");
    let mut block = (*stored.block).clone();
    block.block.push(signed(Transaction {
        tapos: Tapos {
            flags: Tapos::DO_NOT_BROADCAST_FLAG,
            ..Default::default()
        },
        actions: Vec::new(),
        claims: Vec::new(),
    }));
    let state = BlockHeaderState::next(
        &system_context,
        db.writer(),
        &genesis_state,
        psibase::BlockInfo::new(block.block.header.clone()),
        None,
    )
    .unwrap();
    let failure = execute_block_state(
        &system_context,
        db.writer(),
        &genesis_state,
        state,
        &block,
        false,
        false,
        true,
    )
    .err()
    .expect("the block fails");
    assert!(
        failure.error.to_string().contains("do_not_broadcast"),
        "{}",
        failure.error
    );
    // Its two good transactions were sent as they were applied (after
    // everyone was told that the chain goes another way from block 2: a
    // block 3 was delivered before), and then it was taken back
    assert_eq!(abandoned(), 2);
    assert_eq!(sent(&hub, &sink), ["reset 2", "3:1", "3:1", "reset 2"]);

    // The same block as it was, executed and then published by whoever
    // holds it: nothing is taken back; left unpublished, it is
    let block = (*stored.block).clone();
    let execute = || {
        let state = BlockHeaderState::next(
            &system_context,
            db.writer(),
            &genesis_state,
            psibase::BlockInfo::new(block.block.header.clone()),
            None,
        )
        .unwrap();
        execute_block_state(
            &system_context,
            db.writer(),
            &genesis_state,
            state,
            &block,
            false,
            false,
            true,
        )
        .unwrap_or_else(|failure| panic!("{}", failure.error))
    };
    let executed = execute();
    assert_eq!(executed.events.len(), 2);
    executed
        .ui_stream
        .expect("its events were sent in part")
        .published();
    assert_eq!(abandoned(), 2);
    let executed = execute();
    assert!(executed.ui_stream.is_some());
    drop(executed);
    assert_eq!(abandoned(), 3);
    // A block that is not streamed (a catch-up run) has nothing to say
    let state = BlockHeaderState::next(
        &system_context,
        db.writer(),
        &genesis_state,
        psibase::BlockInfo::new(block.block.header.clone()),
        None,
    )
    .unwrap();
    let executed = execute_block_state(
        &system_context,
        db.writer(),
        &genesis_state,
        state,
        &block,
        false,
        false,
        false,
    )
    .unwrap_or_else(|failure| panic!("{}", failure.error));
    assert!(executed.ui_stream.is_none());
    drop(executed);
    assert_eq!(abandoned(), 3);
}

// ---- the hand-off of marked events (gofractally/psibase#2856) ----

/// An outlet that keeps what it is handed.
#[derive(Default)]
struct Handed(Mutex<Vec<psibase::MarkedBlock>>);
impl MarkedOutlet for Handed {
    fn marked(&self, block: psibase::MarkedBlock) -> bool {
        self.0.lock().unwrap().push(block);
        true
    }
}

/// On a real fork database: a marked event is kept in the node until the
/// fork database's commit point is its block, is handed over then, once,
/// and nothing is kept or said while the hand-off is off.
#[test]
fn a_marked_event_leaves_the_node_when_the_fork_database_commits_its_block() {
    let scratch = Scratch::new("handoff");
    let (system_context, _shared) = system(&scratch);
    let hub = hub_of(&system_context);
    let mut db = ForkDb::new(system_context.clone()).unwrap();
    db.set_term(1);
    let producer: AccountNumber = "prod".parse().unwrap();
    let alice: AccountNumber = "alice".parse().unwrap();
    let outlet = Arc::new(Handed::default());
    let handed = || {
        hub.drain();
        std::mem::take(&mut *outlet.0.lock().unwrap())
    };
    let waiting = || {
        hub.drain();
        hub.counters.marked_waiting.load(Ordering::Relaxed)
    };

    // Block 2: the genesis block. Its `transact` emits, for every
    // transaction, an event that names alice and carries the notify mark
    // with the step 4.
    let step = 4;
    let event =
        psibase::pack_history_event(Some(&[alice]), 1 | psibase::ui_event_mark(step), b"emitted");
    db.start_block(time(1), producer, 1, 0).unwrap();
    let bc = db.get_block_context().expect("a pending block").clone();
    let (trace, result) = bc.push_transaction(genesis_with(transact_emitting(&event)), true, true);
    result.unwrap_or_else(|e| panic!("genesis: {e}\n{trace}"));
    drop(bc);
    assert_eq!(db.finish_block().expect("the genesis block").block_num(), 2);

    // Block 3, with the hand-off off: its two marked events (the block's
    // first transaction, `startBlock`, emits one too) are not kept, and
    // the commit point is not said.
    db.start_block(time(2), producer, 1, 2).unwrap();
    db.push_transaction(transaction(1)).unwrap();
    assert_eq!(db.finish_block().expect("block 3").block_num(), 3);
    assert_eq!(waiting(), 0);
    assert!(db.commit(2).unwrap());
    assert!(handed().is_empty());

    // The hand-off is turned on. Block 4 has three marked events; they
    // wait in the node: its block is the head and not irreversible.
    hub.set_marked_outlet(Some(outlet.clone()));
    db.start_block(time(3), producer, 1, 2).unwrap();
    db.push_transaction(transaction(2)).unwrap();
    db.push_transaction(transaction(3)).unwrap();
    let four = db.finish_block().expect("block 4");
    assert_eq!(waiting(), 3);
    assert!(handed().is_empty());

    // The commit point moves to block 3, which the outbox never saw:
    // nothing is handed over and block 4's events still wait.
    assert!(db.commit(3).unwrap());
    assert!(handed().is_empty());
    assert_eq!(waiting(), 3);

    // Block 5 comes; then the commit point moves to block 4: block 4 is
    // handed over, whole, and block 5 waits.
    db.start_block(time(4), producer, 1, 3).unwrap();
    let five = db.finish_block().expect("block 5");
    assert_eq!(waiting(), 4);
    assert!(db.commit(4).unwrap());
    let blocks = handed();
    assert_eq!(blocks.len(), 1);
    let block = &blocks[0];
    assert_eq!(block.block, 4);
    assert_eq!(block.id, *four.block_id());
    assert_eq!(
        block.time,
        psinode_native::block_context::block_micros(time(3))
    );
    assert_eq!(block.events.len(), 3);
    for event in &block.events {
        assert_eq!(event.service, psibase::TRANSACTION_SERVICE);
        assert_eq!(event.readers, [alice]);
        assert_eq!(event.data, b"emitted");
        assert_eq!(psibase::ui_event_soon(event.r#type), Some(step));
        assert_eq!(event.r#type & psibase::UI_EVENT_TYPE_BITS, 1);
    }
    assert_eq!(waiting(), 1);

    // Saying the same commit point again hands nothing over (the fork
    // database does not say it: nothing moved)
    assert!(!db.commit(4).unwrap());
    assert!(handed().is_empty());

    // Block 5 is irreversible: handed over, once
    assert!(db.commit(5).unwrap());
    let blocks = handed();
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].block, 5);
    assert_eq!(blocks[0].id, *five.block_id());
    assert_eq!(blocks[0].events.len(), 1);
    assert_eq!(waiting(), 0);
    let count = |counter: &std::sync::atomic::AtomicU64| counter.load(Ordering::Relaxed);
    assert_eq!(count(&hub.counters.marked_handed), 4);
    assert_eq!(count(&hub.counters.marked_blocks), 2);
    assert_eq!(count(&hub.counters.marked_taken_back), 0);
    assert_eq!(count(&hub.counters.marked_dropped), 0);

    // The hand-off is turned off: block 6's events are not kept, and its
    // commit hands nothing over
    hub.set_marked_outlet(None);
    db.start_block(time(5), producer, 1, 5).unwrap();
    db.push_transaction(transaction(4)).unwrap();
    db.finish_block().expect("block 6");
    assert_eq!(waiting(), 0);
    assert!(db.commit(6).unwrap());
    assert!(handed().is_empty());
    assert_eq!(count(&hub.counters.marked_handed), 4);
}
