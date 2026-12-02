//! `SystemContext.hpp`: what every block context of a node shares: the
//! database, the module cache, the bound on running services, and whether
//! traces are kept.
//!
//! Not here, because their subsystems are later tasks of the plan: the
//! watchdog manager (T18), sockets (T18), mounts and files (T29), the usage
//! meter (T28), the UI event hub and the history indexer (T27), and
//! `SharedState`'s pool of contexts (T17).

use crate::db::SharedDatabase;
use crate::vm_engine::WasmCache;
use std::cell::Cell;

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
}

impl SystemContext {
    pub fn new(shared_database: SharedDatabase, wasm_cache: WasmCache) -> SystemContext {
        SystemContext {
            shared_database,
            wasm_cache,
            execution_memories: Cell::new(0),
            trace: true,
            return_aborts: false,
            keep_events: false,
        }
    }

    /// C++ `setNumMemories`.
    pub fn set_num_memories(&self, n: usize) {
        self.execution_memories.set(n);
    }
}
