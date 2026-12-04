//! `SystemContext.hpp`: what every block context of a node shares: the
//! database, the module cache, the bound on running services, and whether
//! traces are kept.
//!
//! The watchdog manager and the socket set are optional: a tool that only
//! applies blocks (the replay) has neither, and then nothing is limited in
//! time and the socket functions answer that the node has no sockets.
//!
//! Not here, because their subsystems are later tasks of the plan: mounts
//! (T29; the file store of node-local services is here, set by `psitest`
//! only), and `SharedState`'s pool of contexts
//! (T17). The history indexer (`event_indexer.rs`) and the UI event hub
//! (`ui_events.rs`) are set by the node.

use crate::db::SharedDatabase;
use crate::event_indexer::{EventIndexer, IndexerPort};
use crate::file_store::FileStore;
use crate::socket::Sockets;
use crate::vm_engine::WasmCache;
use crate::watchdog::WatchdogManager;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

pub struct SystemContext {
    pub shared_database: SharedDatabase,
    pub wasm_cache: WasmCache,
    /// C++ `executionMemories.size()`. With wasmtime a memory belongs to
    /// its instance; the number still bounds how many services run at once
    /// in a transaction, which is an objective limit.
    pub execution_memories: Cell<usize>,
    /// Whether what runs here keeps a trace: for every action and nested
    /// call, the action with its arguments, what it returned, its console
    /// output and how long it took.
    pub trace: bool,
    /// Whether a service's abort returns to the service that called it
    /// before it ends the transaction. Off in a node (`SystemContext.hpp:46`);
    /// `psitest` turns it on.
    pub return_aborts: bool,
    /// Rust only: whether a block context keeps the events its transactions
    /// emit (tools that print them). Counting them is unconditional.
    pub keep_events: bool,
    /// C++ `watchdogManager`. `None`: no run has a time limit.
    pub watchdog_manager: RefCell<Option<Arc<WatchdogManager>>>,
    /// Not in the C++ (plan T32): the time budget of the thread this
    /// context is on (`budget.rs`). Set on threads that serve queries; a
    /// transaction context made here is limited by it and by no watchdog.
    pub thread_budget: RefCell<Option<Arc<crate::budget::ThreadBudget>>>,
    /// C++ `sockets`. `None`: the node has no sockets.
    pub sockets: RefCell<Option<Rc<Sockets>>>,
    /// C++ `files`: the files of node-local services (`file_store.rs`).
    /// `None` in a node (plan T29); `psitest` sets it.
    pub files: RefCell<Option<Rc<FileStore>>>,
    /// C++ `eventIndexer`: what builds the history index of a block
    /// (`event_indexer.rs`). The node and `psitest` set it.
    pub event_indexer: RefCell<Option<Rc<EventIndexer>>>,
    /// C++ `uiEvents`: the node's UI events (`ui_events.rs`). `None`: the
    /// node keeps none (`ui-events = off`, a tool, a thread that only
    /// answers queries) and nobody can subscribe.
    pub ui_events: RefCell<Option<std::sync::Arc<crate::ui_events::UiEventHub>>>,
    /// C++ `indexerPort`: set in the system context the indexer's service
    /// runs in, and nowhere else.
    pub indexer_port: RefCell<Option<Rc<IndexerPort>>>,
    /// C++ `usage`: the node's usage meter (`usage_meter.rs`), the same one
    /// in the system context of every thread. `None`: nothing is metered
    /// (a tool).
    pub usage: RefCell<Option<Arc<crate::usage_meter::UsageMeter>>>,
    /// Not in the C++: the records this thread last found for the accounts,
    /// hosts and visitors x-http named (`usage_meter::UsageCache`), so that
    /// a request whose identity the thread has seen takes no lock.
    pub usage_cache: RefCell<crate::usage_meter::UsageCache>,
}

impl SystemContext {
    /// The usage meter, if there is one and metering is on.
    pub fn usage_meter(&self) -> Option<Arc<crate::usage_meter::UsageMeter>> {
        self.usage.borrow().clone().filter(|meter| meter.enabled())
    }
    pub fn new(shared_database: SharedDatabase, wasm_cache: WasmCache) -> SystemContext {
        SystemContext {
            shared_database,
            wasm_cache,
            execution_memories: Cell::new(0),
            trace: true,
            return_aborts: false,
            keep_events: false,
            watchdog_manager: RefCell::new(None),
            thread_budget: RefCell::new(None),
            sockets: RefCell::new(None),
            files: RefCell::new(None),
            event_indexer: RefCell::new(None),
            ui_events: RefCell::new(None),
            usage: RefCell::new(None),
            usage_cache: RefCell::default(),
            indexer_port: RefCell::new(None),
        }
    }

    /// The socket set, if the node has one.
    pub fn sockets(&self) -> Option<Rc<Sockets>> {
        self.sockets.borrow().clone()
    }

    /// C++ `setNumMemories`.
    pub fn set_num_memories(&self, n: usize) {
        self.execution_memories.set(n);
    }
}
