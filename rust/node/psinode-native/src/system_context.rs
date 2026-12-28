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
    /// C++ `executionMemories.size()`: a constant
    /// (`WasmConfigRow::EXECUTION_MEMORY_SLOTS`), room for the largest
    /// limits a chain can have. With wasmtime a memory belongs to its
    /// instance; the number still bounds how many instances a context has
    /// at once, those of a service's call in the run mode `verify`
    /// (doc/consensus/claims-build.md, 3.5) included: the codes of such a
    /// call are counted in the group of the service that asked. It is
    /// never changed, and nothing outside the context's thread reads it.
    pub execution_memories: usize,
    /// Whether what runs here keeps a trace: for every action and nested
    /// call, the action with its arguments, what it returned, its console
    /// output and how long it took.
    pub trace: bool,
    /// Rust only: whether a block context keeps the events its transactions
    /// emit (tools that print them). Counting them is unconditional.
    pub keep_events: bool,
    /// Rust only: whether the proofs of the transactions of a block that
    /// was received are verified (`fork_db::validate_transaction_signatures`).
    /// On in a node, as in the C++. Off: this node takes the producers'
    /// word for them. A block is still only accepted with the producers'
    /// signature and is still executed, so the state it leads to is still
    /// computed here; what is not checked is that each transaction was
    /// signed by whom it says. (The proofs of transactions this node is
    /// given directly are always verified.)
    verify_transaction_proofs: Cell<bool>,
    /// C++ `watchdogManager`. `None`: no run has a time limit.
    pub watchdog_manager: RefCell<Option<Arc<WatchdogManager>>>,
    /// Rust only: whether a limit that a privileged service arms for a
    /// run (the host function `setMaxCpuTime`: the default run limit of
    /// `transact`, a billing service's) ends that run. On in a node. Off:
    /// the limit is kept to be read (`BlockContext::armed_run_limit`) and
    /// ends nothing. The tester turns it off for a chain until its test
    /// asks for it (`testerCutRuns`): such a limit is on the clock, and a
    /// test is not to fail because its machine is busy.
    pub cut_runs: Cell<bool>,
    /// Not in the C++ (plan T32): the time budget of the thread this
    /// context is on (`budget.rs`). Set on threads that serve queries; a
    /// transaction context made here is limited by it and by no watchdog.
    pub thread_budget: RefCell<Option<Arc<crate::budget::ThreadBudget>>>,
    /// C++ `sockets`. `None`: the node has no sockets.
    pub sockets: RefCell<Option<Rc<Sockets>>>,
    /// C++ `files`: the files of node-local services (`file_store.rs`).
    /// `None` in a node (plan T29); `psitest` sets it.
    pub files: RefCell<Option<Rc<FileStore>>>,
    /// The node's vault: the keys and secrets of the node and of its
    /// node-local services (the host function `vault`).
    pub vault: RefCell<Option<Arc<std::sync::Mutex<psinode_vault::NodeVault>>>>,
    /// Closed while the node has no key (`psinode_vault::Gate`): read by
    /// every thread without the vault's lock.
    pub vault_gate: Arc<psinode_vault::Gate>,
    /// C++ `eventIndexer`: what builds the history index of a block
    /// (`event_indexer.rs`). The node and `psitest` set it.
    pub event_indexer: RefCell<Option<Rc<EventIndexer>>>,
    /// Rust only: the worker that compresses the rows of the block log
    /// behind the block thread (`block_compressor`). `None`: rows stay as
    /// they are written.
    pub block_compressor: RefCell<Option<crate::block_compressor::BlockCompressor>>,
    /// Rust only: the block log's row of the received block that is being
    /// executed, made of the bytes it came as (P of
    /// doc/consensus/header-v2.md). The fork database sets it around the
    /// execution; `block_context` writes it.
    pub received_row: RefCell<Option<(psibase::Checksum256, std::sync::Arc<Vec<u8>>)>>,
    /// The merge thread's slot: the delta set of the checkpoint it
    /// finished last (`state_delta_merger`). The node reads it after a
    /// block and waits for nothing
    /// (doc/consensus/delta-set-attestation.md). `None`: no merge thread.
    pub delta_set_slot: RefCell<Option<crate::state_delta_merger::Slot>>,
    /// Why the merge thread ended by itself, if it did
    /// (`MergeThread::failed`). The node's loop reads it and stops.
    pub merge_thread_failed: RefCell<Option<crate::state_delta_merger::Failed>>,
    /// The node's state deltas (`state_deltas.rs`). With it, every block
    /// the fork database builds or applies has its delta made, a block
    /// this node builds names the delta of the block before it in its
    /// header, and a received block whose header names another is
    /// refused. The node sets it. Without it no delta is made and a
    /// header's `previousDelta` is taken as it is: a tool that replays
    /// the blocks of a node that has no state deltas, a tester's chain.
    pub state_deltas: RefCell<Option<Rc<crate::state_deltas::StateDeltas>>>,
    /// Not in the C++: the node's index threads (`index_threads.rs`,
    /// `../INDEX-THREADS.md`). `None`: index requests are counted and
    /// numbered and nothing indexes them (a tool, a thread that answers
    /// queries); history events go to `event_indexer` as before.
    pub index_threads: RefCell<Option<Rc<crate::index_threads::IndexThreads>>>,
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

/// A vault that is in `directory` and belongs to whoever asks, not to
/// the database (`psinode_vault::shared`): for a tester's chains, several
/// of which are forks of one database in one directory, each a node of
/// its own. `directory` is made; a file that cannot be read is no vault.
pub fn vault_of_its_own(
    directory: &std::path::Path,
) -> std::sync::Arc<std::sync::Mutex<psinode_vault::NodeVault>> {
    let _ = std::fs::create_dir_all(directory);
    let (vault, _) = psinode_vault::NodeVault::open_or_damaged(directory);
    std::sync::Arc::new(std::sync::Mutex::new(vault))
}

impl SystemContext {
    /// The usage meter, if there is one and metering is on.
    pub fn usage_meter(&self) -> Option<Arc<crate::usage_meter::UsageMeter>> {
        self.usage.borrow().clone().filter(|meter| meter.enabled())
    }
    pub fn new(shared_database: SharedDatabase, wasm_cache: WasmCache) -> SystemContext {
        // C++ `SharedState`: `FileStore(db.directory() / "files")`. Nothing
        // is made on disk until a service appends to a file.
        let files = Rc::new(FileStore::new(shared_database.directory().join("files")));
        // One vault for the database, whichever thread's context asks
        // (`psinode/VAULT.md`). A file that cannot be read is no vault.
        let (vault, unusable) = psinode_vault::shared(&shared_database.directory());
        if let Some(reason) = unusable {
            log::error!(target: "psinode", "The node's vault cannot be used: {reason}. Its file is left as it is; keys and secrets in it are not available");
        }
        let vault_gate = vault.lock().unwrap_or_else(|e| e.into_inner()).gate();
        let vault = Some(vault);
        SystemContext {
            shared_database,
            wasm_cache,
            execution_memories: psibase::WasmConfigRow::EXECUTION_MEMORY_SLOTS as usize,
            trace: true,
            keep_events: false,
            verify_transaction_proofs: Cell::new(true),
            watchdog_manager: RefCell::new(None),
            cut_runs: Cell::new(true),
            thread_budget: RefCell::new(None),
            sockets: RefCell::new(None),
            files: RefCell::new(Some(files)),
            vault: RefCell::new(vault),
            vault_gate,
            event_indexer: RefCell::new(None),
            block_compressor: RefCell::new(None),
            received_row: RefCell::new(None),
            delta_set_slot: RefCell::new(None),
            merge_thread_failed: RefCell::new(None),
            state_deltas: RefCell::new(None),
            index_threads: RefCell::new(None),
            ui_events: RefCell::new(None),
            usage: RefCell::new(None),
            usage_cache: RefCell::default(),
            indexer_port: RefCell::new(None),
        }
    }

    /// Whether the proofs of the transactions of a received block are
    /// verified here (see the field).
    pub fn verifies_transaction_proofs(&self) -> bool {
        self.verify_transaction_proofs.get()
    }

    /// Gives up the verification of the proofs of the transactions in
    /// received blocks, for as long as this context lives: there is no way
    /// back. Two callers, each before the node starts: `psinode::run` for
    /// a node that asked for blocks without their proofs sections
    /// (`--block-proofs none`, doc/consensus/block-sections.md), and
    /// `run_embedded` for a program that links the node and asked for it
    /// (`run::Embedding`). Either makes the node a follower that signs
    /// nothing, and marks its database.
    pub fn trust_producers_for_transaction_proofs(&self) {
        self.verify_transaction_proofs.set(false);
    }

    /// The socket set, if the node has one.
    pub fn sockets(&self) -> Option<Rc<Sockets>> {
        self.sockets.borrow().clone()
    }
}
