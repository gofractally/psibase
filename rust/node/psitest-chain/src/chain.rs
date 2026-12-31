//! One chain of a test (`test_chain` in `programs/psitest/main.cpp`), and
//! the socket an HTTP request of a test is answered on (`HttpSocket`).
//!
//! A chain is a database (a temporary one, a clone of another chain's, or a
//! node's directory), a system context over it, the head revision, and at
//! most one block being built. Everything that runs services goes through
//! the node's contexts (`psinode-native`): a service of a test chain runs
//! exactly as it runs in the node.

use crate::logger::{self, ChainScope, Level, Record, TimeStamp, Value};
use psibase::{
    AccountNumber, BlockInfo, BlockNum, BlockTime, Checksum256, Claim, HttpReply, HttpSocketInfo,
    LocalEndpoint, ProducerMulticastSocketInfo, SignedBlock, SignedTransaction, SocketEndpoint,
    SocketInfo, SocketRow, StatusRow, TermNum, TransactionTrace,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::{ConstRevisionPtr, SharedDatabase, Writer, WriterPtr};
use psinode_native::db_mode::DbMode;
use psinode_native::error::{check, Error, Result};
use psinode_native::event_indexer::EventIndexer;
use psinode_native::file_store::FileStore;
use psinode_native::log_socket::make_log_socket;
use psinode_native::prover::FixedProver;
use psinode_native::socket::{Socket, SocketBase, Sockets};
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::TransactionContext;
use psinode_native::vm_engine::WasmCache;
use psinode_native::watchdog::WatchdogManager;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What the chains of one test process share (`state.shared_wasm_cache`,
/// `state.watchdogManager`).
pub struct Shared {
    pub wasm_cache: WasmCache,
    pub watchdog_manager: Arc<WatchdogManager>,
    /// Where compiled services are kept, if anywhere, for the cache an
    /// index thread is given.
    pub artifact_directory: fn() -> Option<std::path::PathBuf>,
}

/// `psibase::EmittedEvent` (`UiEvent.hpp`): what `takeEvents` returns a
/// list of.
#[allow(non_snake_case)]
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
pub(crate) struct EmittedEvent {
    pub blockNum: u32,
    pub service: AccountNumber,
    pub kind: u32,
    pub event: Vec<u8>,
}

/// `psibase::UiEvent` and its members (`UiEvent.hpp`), for the check an
/// event must pass before a test is given it.
pub(crate) mod ui_event {
    use psibase::AccountNumber;

    /// `eventKindShift`, `eventTypeBits`, `numEventKinds`: the node's own
    /// (one count of kinds, held there against the notify mark's bits).
    pub use psinode_native::ui_events::{EVENT_KIND_SHIFT, EVENT_TYPE_BITS, NUM_EVENT_KINDS};

    #[allow(non_snake_case)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
    pub struct UiEventBody {
        pub service: AccountNumber,
        pub r#type: u64,
        #[psio(max = 2048)]
        pub data: Vec<u8>,
    }

    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
    pub struct EventReaders {
        #[psio(max = 64)]
        pub accounts: Vec<AccountNumber>,
    }

    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
    #[psio(definition_will_not_change)]
    pub struct EventKey {
        pub key: [u8; 32],
    }

    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
    pub enum EventAudience {
        EventReaders(EventReaders),
        EventKey(EventKey),
    }

    /// `maxUiEventBodySize`: 2 + 8 + 8 + 2 + 2048
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
    pub struct UiEvent {
        pub audience: EventAudience,
        pub body: psio::pssz::Nested<UiEventBody, psio::pssz::Checked, 2068>,
    }

    /// `checkedRecord` (`UiEvents.cpp`): the event as a subscriber is given
    /// it, or `None` if the node delivers it to nobody. An event the node
    /// delivers is a well-formed `UiEvent` with exactly one type bit, of a
    /// kind there is; the copy that is delivered has the emitting service
    /// and the kind's bit written into its body, and is otherwise the
    /// service's own bytes. Of the top byte the service wrote, the notify
    /// mark alone is kept, and only on a UI event with named readers (the
    /// node's own rule: `psinode_native::ui_events::event_kept_mark`).
    pub fn checked_record(caller: AccountNumber, kind: u32, event: &[u8]) -> Option<Vec<u8>> {
        if psio::validate_pssz::<UiEvent>(event).is_err() {
            return None;
        }
        let decoded: UiEvent = psio::from_pssz(event).ok()?;
        let body = decoded.body.decode().ok()?;
        let bit = body.r#type & EVENT_TYPE_BITS;
        if bit.count_ones() != 1 || kind >= NUM_EVENT_KINDS {
            return None;
        }
        let named = matches!(decoded.audience, EventAudience::EventReaders(_));
        let mark = psinode_native::ui_events::event_kept_mark(body.r#type, kind, named);
        // Where the body is: the event starts with the size of its fixed
        // part (two bytes); the offset of each member is counted from the
        // start of that part. The body starts with the size of its own
        // fixed part, then the service and the type.
        let word = |at: usize| -> Option<usize> {
            Some(usize::from(u16::from_le_bytes(
                event.get(at..at + 2)?.try_into().ok()?,
            )))
        };
        let body_at = 2 + word(4)?;
        let body_fixed = word(body_at)?;
        if body_fixed < 16 || event.len() < body_at + 18 {
            return None;
        }
        let mut out = event.to_vec();
        out[body_at + 2..body_at + 10].copy_from_slice(&caller.value.to_le_bytes());
        let type_and_kind = bit | (1u64 << (EVENT_KIND_SHIFT + kind)) | mark;
        out[body_at + 10..body_at + 18].copy_from_slice(&type_and_kind.to_le_bytes());
        Some(out)
    }
}

/// `NullSocket`: socket 0 of a test chain. What a service multicasts to the
/// producers goes nowhere.
struct NullSocket {
    base: SocketBase,
}

impl Socket for NullSocket {
    fn base(&self) -> &SocketBase {
        &self.base
    }
    fn send(self: Rc<Self>, _writer: &Writer, _data: &[u8], _flags: u32) -> Result<()> {
        Ok(())
    }
    fn info(&self) -> SocketInfo {
        SocketInfo::ProducerMulticastSocketInfo(ProducerMulticastSocketInfo {})
    }
}

/// `sendFilesFlag`
const SEND_FILES_FLAG: u32 = 2;

/// What a request was, for the record of its answer.
#[derive(Default, Clone)]
pub(crate) struct RequestInfo {
    pub method: String,
    pub target: Vec<u8>,
    pub host: String,
}

/// `QueryTimes`
#[derive(Clone, Copy)]
pub(crate) struct QueryTimes {
    pub pack_time: Duration,
    pub service_load_time: Duration,
    pub database_time: Duration,
    pub wasm_exec_time: Duration,
    pub start_time: Instant,
}

/// `HttpSocket`: the socket of one `httpRequest` of a test. The reply a
/// service sends on it is kept until the test takes it with `socketRecv`.
pub(crate) struct HttpSocket {
    base: SocketBase,
    pub response: RefCell<Vec<u8>>,
    pub trace: RefCell<TransactionTrace>,
    pub query_times: Cell<Option<QueryTimes>>,
    pub request: RefCell<RequestInfo>,
    /// C++ `chain != nullptr`: the request's own run is over, so a reply
    /// that arrives now is logged when it arrives.
    pub chain: Cell<bool>,
    /// The chain's file store: a reply may be part of a file.
    pub files: Option<Rc<FileStore>>,
    /// The words the socket was closed with before it was answered
    /// (`answer_failure`).
    closed_with: RefCell<Option<String>>,
}

impl HttpSocket {
    pub fn new(files: Option<Rc<FileStore>>) -> Rc<HttpSocket> {
        Rc::new(HttpSocket {
            files,
            base: SocketBase::new(),
            response: RefCell::new(Vec::new()),
            trace: RefCell::new(TransactionTrace {
                action_traces: Vec::new(),
                error: None,
                cause: None,
            }),
            query_times: Cell::new(None),
            request: RefCell::new(RequestInfo::default()),
            chain: Cell::new(false),
            closed_with: RefCell::new(None),
        })
    }

    /// The answer to a request whose run failed and sent none, as the
    /// node answers it: status 500, the refusal as JSON, who failed it
    /// taken from the run's trace (doc/consensus/host-api.md, section 16).
    /// Called when the run is over and its trace is the socket's.
    pub fn answer_failure(&self) {
        let Some(message) = self.closed_with.borrow_mut().take() else {
            return;
        };
        if !self.response.borrow().is_empty() {
            return;
        }
        let failed = {
            let trace = self.trace.borrow();
            trace
                .error_text()
                .map(|text| (u32::from(trace.cause.unwrap_or(12)), text.to_string()))
        };
        let reply = match failed {
            Some((cause, text)) => HttpReply {
                status: 500,
                contentType: "application/json".into(),
                body: psinode_native::error::serve_refusal(cause, text),
                headers: Vec::new(),
            },
            // (closed with words by something that is no failure of the run)
            None => HttpReply {
                status: 500,
                contentType: "text/html".into(),
                body: message.into_bytes(),
                headers: Vec::new(),
            },
        };
        self.send_impl(psio::to_pssz(&reply));
    }

    /// `sendImpl`
    fn send_impl(&self, reply: Vec<u8>) {
        *self.response.borrow_mut() = reply;
        if self.chain.get() {
            // A reply that comes after the request's own run: the record
            // is made in whatever is running now and does not say what the
            // request was (in the C++ the request is an attribute of the
            // scope the request ran in).
            self.log_response(false);
        }
    }

    /// `logResponse`: the record "Handled HTTP request". `in_request`:
    /// made by the request's own run, which names the request.
    pub fn log_response(&self, in_request: bool) {
        let response = self.response.borrow();
        let Ok(reply) = psio::from_pssz::<HttpReply>(&response) else {
            return;
        };
        let trace = std::mem::replace(
            &mut *self.trace.borrow_mut(),
            TransactionTrace {
                action_traces: Vec::new(),
                error: None,
                cause: None,
            },
        );
        let mut record = Record::new(Level::Info, "Handled HTTP request");
        if in_request {
            add_request(&mut record, &self.request.borrow());
        }
        record.set("Trace", Value::Trace(Arc::new(trace)));
        if let Some(times) = self.query_times.get() {
            let micros = |d: Duration| Value::Micros(d.as_micros() as i64);
            record.set("PackTime", micros(times.pack_time));
            record.set("ServiceLoadTime", micros(times.service_load_time));
            record.set("DatabaseTime", micros(times.database_time));
            record.set("WasmExecTime", micros(times.wasm_exec_time));
            record.set("ResponseTime", micros(times.start_time.elapsed()));
        }
        record.set("ResponseStatus", Value::Unsigned(u32::from(reply.status)));
        // (The C++ names the size "ReponseBytes", an attribute no format
        // reads: the size is in no record.)
        logger::emit(record);
    }
}

fn add_request(record: &mut Record, request: &RequestInfo) {
    record.set("RequestMethod", request.method.as_str());
    record.set("RequestTarget", Value::Str(request.target.clone()));
    record.set("RequestHost", request.host.as_str());
}

impl Socket for HttpSocket {
    fn base(&self) -> &SocketBase {
        &self.base
    }
    fn can_auto_close(&self) -> bool {
        true
    }
    fn on_close(self: Rc<Self>, message: Option<String>) {
        if !self.response.borrow().is_empty() {
            return;
        }
        // The close of a run that failed comes from inside the run, with
        // the error's words, before the run's trace (which says who
        // failed it) is the socket's: the answer waits for
        // `answer_failure`. A close with no words is answered here.
        match message {
            Some(message) => *self.closed_with.borrow_mut() = Some(message),
            None => self.send_impl(psio::to_pssz(&HttpReply {
                status: 500,
                contentType: "text/html".into(),
                body: b"service did not send a response".to_vec(),
                headers: Vec::new(),
            })),
        }
    }
    fn send(self: Rc<Self>, _writer: &Writer, data: &[u8], flags: u32) -> Result<()> {
        if flags == SEND_FILES_FLAG {
            // A reply whose body is parts of files. A node sends it from
            // the files as the client takes it; a test gets it whole.
            if !self.response.borrow().is_empty() {
                return Ok(());
            }
            // `HttpFilesReply`: reply, service, stretches (file, offset,
            // length)
            type HttpFilesReply = (HttpReply, AccountNumber, Vec<(String, u64, u64)>);
            let (mut reply, service, stretches): HttpFilesReply =
                psio::from_pssz(data).map_err(|e| Error::msg(format!("HttpFilesReply: {e}")))?;
            let mut body = Some(Vec::new());
            if stretches.is_empty() || stretches.len() > 1024 {
                body = None;
            }
            for (file, offset, length) in &stretches {
                let part = self
                    .files
                    .as_ref()
                    .and_then(|files| {
                        files.read(service, file.as_bytes(), *offset, *length as usize)
                    })
                    .filter(|part| part.len() as u64 == *length);
                match (&mut body, part) {
                    (Some(body), Some(part)) => body.extend_from_slice(&part),
                    _ => body = None,
                }
            }
            match body {
                Some(body) => reply.body = body,
                None => {
                    reply = HttpReply {
                        status: 404,
                        contentType: "text/plain".into(),
                        body: Vec::new(),
                        headers: Vec::new(),
                    };
                }
            }
            self.send_impl(psio::to_pssz(&reply));
            return Ok(());
        }
        if flags != 0 {
            return Err(Error::msg(format!("Invalid flags for HttpSocket: {flags}")));
        }
        if !self.response.borrow().is_empty() {
            return Ok(());
        }
        check(
            psio::validate_pssz::<HttpReply>(data).is_ok(),
            "HttpReply has invalid format",
        )?;
        let reply: HttpReply =
            psio::from_pssz(data).map_err(|_| Error::msg("HttpReply has invalid format"))?;
        let code = reply.status;
        if !(100..=599).contains(&code) {
            return Err(Error::msg(format!(
                "HTTP response code not allowed: {code}"
            )));
        }
        self.send_impl(data.to_vec());
        Ok(())
    }
    fn info(&self) -> SocketInfo {
        SocketInfo::HttpSocketInfo(HttpSocketInfo {
            endpoint: Some(SocketEndpoint::LocalEndpoint(LocalEndpoint {
                path: Default::default(),
            })),
            tls: None,
        })
    }
}

fn timestamp(time: Option<BlockTime>) -> TimeStamp {
    match time {
        Some(time) => TimeStamp(psinode_native::block_context::block_micros(time)),
        None => TimeStamp::now(),
    }
}

fn empty_trace() -> TransactionTrace {
    TransactionTrace {
        action_traces: Vec::new(),
        error: None,
        cause: None,
    }
}

/// `test_chain`
/// The unlock secret of every test chain's vault. Not a secret.
pub(crate) const TEST_VAULT_SECRET: [u8; 32] = *b"psitest vault unlock secret v1.\0";

pub(crate) struct TestChain {
    pub db: SharedDatabase,
    pub writer: WriterPtr,
    pub sys: Rc<SystemContext>,
    pub sockets: Rc<Sockets>,
    revision_at_block_start: Option<ConstRevisionPtr>,
    pub head: ConstRevisionPtr,
    pub block_context: Option<Rc<BlockContext>>,
    /// Created on demand to handle database reads between blocks.
    alt_block_context: Option<Rc<BlockContext>>,
    /// C++ `nativeFunctions` with its transaction and action contexts: the
    /// context the test's own database calls run in (`rpc` mode).
    native: Option<Rc<TransactionContext>>,
    pub name: String,
    /// The events of the blocks finished since `takeEvents` was last called.
    pub emitted_events: Vec<EmittedEvent>,
    /// The state as of each of the last blocks this chain finished or
    /// applied, oldest first (`httpRequestAt`: a query answered as of an
    /// earlier block). At most `KEPT_BLOCKS`.
    kept: std::collections::VecDeque<(u32, ConstRevisionPtr)>,
}

/// How many blocks back a test can ask as of (`httpRequestAt`).
pub(crate) const KEPT_BLOCKS: usize = 256;

impl TestChain {
    /// The state as of block `num` is `revision` from here on: what was
    /// kept of that block and of any after it (another fork's) goes.
    fn keep(&mut self, num: u32, revision: &ConstRevisionPtr) {
        while self.kept.back().is_some_and(|(kept, _)| *kept >= num) {
            self.kept.pop_back();
        }
        self.kept.push_back((num, revision.clone()));
        while self.kept.len() > KEPT_BLOCKS {
            self.kept.pop_front();
        }
    }

    /// The state as of block `num`, if it is one of the last
    /// `KEPT_BLOCKS` this chain finished or applied.
    pub fn as_of(&self, num: u32) -> Option<ConstRevisionPtr> {
        self.kept
            .iter()
            .find(|(kept, _)| *kept == num)
            .map(|(_, revision)| revision.clone())
    }

    /// `testerCutRuns`: whether a limit that a service arms for a run of
    /// this chain (`setMaxCpuTime`) ends the run, as on a node that
    /// produces. A new chain starts with no.
    pub fn set_cut_runs(&self, on: bool) {
        self.sys.cut_runs.set(on);
    }

    /// `testerVault`: the chain's vault (`psinode/VAULT.md`, section 9).
    /// A new chain has none, as a node that nobody signed in to. Mode 1
    /// makes it (the first time) and unlocks it with the fixed test
    /// secret, so that a service that keeps its keys in the node's vault
    /// can be tested; nobody signed in, and the vault says `development`.
    /// Mode 2 locks it.
    pub fn set_vault(&self, mode: u32) -> Result<()> {
        let vault = self.sys.vault.borrow();
        let Some(vault) = &*vault else {
            return Err(Error::msg("this chain has no vault to ask"));
        };
        let mut vault = vault.lock().unwrap_or_else(|e| e.into_inner());
        match mode {
            1 => vault
                .unlock_for_development(&TEST_VAULT_SECRET)
                .map(|_| ())
                .map_err(|e| Error::msg(format!("the test vault: {e}"))),
            2 => {
                vault.lock();
                Ok(())
            }
            other => Err(Error::msg(format!(
                "testerVault: {other} is not a mode (1 unlocks, 2 locks)"
            ))),
        }
    }

    /// `testerVaultSecret`: a typed secret of the chain's vault (what an
    /// admin sets on a node with a passkey touch), for the service that
    /// owns `label` to read. The vault is one this test unlocked.
    pub fn set_vault_secret(&self, label: &str, value: &[u8]) -> Result<()> {
        let vault = self.sys.vault.borrow();
        let Some(vault) = &*vault else {
            return Err(Error::msg("this chain has no vault to ask"));
        };
        let mut vault = vault.lock().unwrap_or_else(|e| e.into_inner());
        let set = vault.set_secret_for_development(label, value);
        set.map_err(|e| Error::msg(format!("testerVaultSecret: {e}")))
    }

    fn with_database(shared: &Shared, db: SharedDatabase, fork: bool) -> Result<TestChain> {
        let writer = db.create_writer();
        let sockets = Sockets::new(db.clone())?;
        let mut sys = SystemContext::new(db.clone(), shared.wasm_cache.clone());
        // A chain is a node of its own, and so is its vault. A chain that
        // is a fork of another shares that one's database directory (every
        // chain of `Chain::new` is a fork of one prototype), and with the
        // database's vault it would be unlocked by a test that ran before
        // it. So a fork gets a vault of its own, and starts with none.
        if fork {
            static NEXT_VAULT: AtomicU32 = AtomicU32::new(0);
            let number = NEXT_VAULT.fetch_add(1, Ordering::Relaxed);
            *sys.vault.borrow_mut() = Some(psinode_native::system_context::vault_of_its_own(
                &db.directory().join("vaults").join(number.to_string()),
            ));
        }
        let vault = sys.vault.borrow().clone();
        *sys.watchdog_manager.borrow_mut() = Some(shared.watchdog_manager.clone());
        // A limit that a service arms for a run (`setMaxCpuTime`: the
        // default run limit of `transact`, a billing service's) ends no
        // run of this chain until its test asks for that
        // (`testerCutRuns`). Such a limit is on the clock, and a test is
        // not to fail because its machine is busy. A chain that is a fork
        // of another starts so too, whatever the other was told.
        sys.cut_runs.set(false);
        *sys.sockets.borrow_mut() = Some(sockets.clone());
        // A test sees the trace of what it runs unless it is told not to
        // (PSITEST_TRACE=0), which is how a node on a live chain runs.
        if let Some(trace) = std::env::var_os("PSITEST_TRACE") {
            sys.trace = trace != "0";
        }
        // A test can read back what a block emitted (takeEvents).
        sys.keep_events = true;
        // Plain files of node-local services live beside the chain's data.
        // Chains of one test process can share a database directory (one
        // is cloned from another), and files are not part of a database,
        // so each chain gets a directory of its own.
        {
            static NEXT_FILE_STORE: AtomicU32 = AtomicU32::new(0);
            let number = NEXT_FILE_STORE.fetch_add(1, Ordering::Relaxed);
            *sys.files.borrow_mut() = Some(Rc::new(FileStore::new(
                db.directory().join("files").join(number.to_string()),
            )));
        }
        // History is indexed as on a node, by the node-local service
        // x-index, in a system context of its own that keeps no trace; the
        // block waits for it. So a test that pushes a transaction and then
        // asks for history gets it.
        {
            let db = db.clone();
            let vault = vault.clone();
            let wasm_cache = shared.wasm_cache.clone();
            let watchdog_manager = shared.watchdog_manager.clone();
            let sockets = sockets.clone();
            *sys.event_indexer.borrow_mut() =
                Some(Rc::new(EventIndexer::new(Box::new(move || {
                    let mut context = SystemContext::new(db.clone(), wasm_cache.clone());
                    *context.vault.borrow_mut() = vault.clone();
                    *context.watchdog_manager.borrow_mut() = Some(watchdog_manager.clone());
                    *context.sockets.borrow_mut() = Some(sockets.clone());
                    context.trace = false;
                    Ok(context)
                }))));
        }
        // Index requests (`indexEvent`) are indexed as on a node: by the
        // node's own code (`psinode_native::index_threads`), on this
        // thread, when a block is finished. An index service gets its
        // thread's `events` database for its standard database, runs
        // under the gas its request stated, and a failed event is in the
        // block's record and in the table of failed events; the root
        // service ends every block and gives the header its root
        // (psinode-native/INDEX-THREADS.md). `Spawn::Inline` is what a
        // node runs with PSINODE_INDEX_THREADS=inline; the blocks and
        // the databases are the same as with threads. (The history
        // index stays with the indexer above.)
        {
            use psinode_native::index_threads::{IndexThreads, Spawn};
            let db = db.clone();
            let vault = vault.clone();
            let artifact_directory = shared.artifact_directory;
            *sys.index_threads.borrow_mut() = Some(Rc::new(IndexThreads::new(Spawn::Inline(
                Box::new(move |metered| {
                    // (made when the chain first has an index request)
                    let artifacts =
                        artifact_directory().map(psizam::engine::ArtifactCache::in_directory);
                    let cache = if metered {
                        WasmCache::metered(128, artifacts)?
                    } else {
                        WasmCache::new(128, artifacts)?
                    };
                    let mut context = SystemContext::new(db.clone(), cache);
                    *context.vault.borrow_mut() = vault.clone();
                    context.trace = false;
                    Ok(context)
                }),
            ))));
        }
        let head = db.get_head();
        // State deltas, as on a node (doc/consensus/state-deltas.md): the
        // delta of every block is made and kept beside the database, the
        // header of a block names the delta of the block before it, and
        // the head's entry names the head's. A chain a test writes is one
        // a node runs and other nodes take.
        *sys.state_deltas.borrow_mut() =
            Some(Rc::new(psinode_native::state_deltas::StateDeltas::new(
                db.share(),
                Some(psinode_native::state_deltas::directory_of(&db.directory())),
            )?));
        Ok(TestChain {
            db,
            writer,
            sys: Rc::new(sys),
            sockets,
            revision_at_block_start: None,
            head,
            block_context: None,
            alt_block_context: None,
            native: None,
            name: "testchain".into(),
            emitted_events: Vec::new(),
            kept: Default::default(),
        })
    }

    fn set_reserved_sockets(&self) -> Result<()> {
        let null: Rc<dyn Socket> = Rc::new(NullSocket {
            base: SocketBase::new(),
        });
        self.sockets
            .set(&self.writer, SocketRow::PRODUCER_MULTICAST, &null)?;
        let name = self.name.clone();
        let log = make_log_socket(Box::new(move |message| {
            let severity = Level::from_u32(message.severity).unwrap_or(Level::Info);
            let mut record = Record::new(severity, message.message.clone());
            record.set("Channel", "service");
            if let Some(service) = message.service {
                record.set("Service", Value::Account(service));
            }
            let _ = &name;
            logger::emit(record);
        }));
        self.sockets.set(&self.writer, SocketRow::LOG, &log)?;
        Ok(())
    }

    /// `test_chain(state, path, config, mode)`
    pub fn open(
        shared: &Shared,
        path: &Path,
        config: &DatabaseConfig,
        mode: OpenMode,
    ) -> Result<TestChain> {
        let chain =
            TestChain::with_database(shared, SharedDatabase::open(path, config, mode)?, false)?;
        if mode != OpenMode::ReadOnly {
            chain.set_reserved_sockets()?;
        }
        Ok(chain)
    }

    /// `test_chain(const test_chain&)`: a fork of the chain's database.
    pub fn clone_of(shared: &Shared, other: &TestChain) -> Result<TestChain> {
        let chain = TestChain::with_database(shared, other.db.clone_database(), true)?;
        chain.set_reserved_sockets()?;
        Ok(chain)
    }

    fn reset_contexts(&mut self) {
        self.native = None;
    }

    /// `setFork`
    pub fn set_fork(&mut self, id: &Checksum256) -> Result<bool> {
        match self.db.get_revision(&self.writer, id)? {
            Some(new_head) => {
                self.reset_contexts();
                self.block_context = None;
                self.alt_block_context = None;
                self.revision_at_block_start = None;
                self.head = new_head;
                // (what was kept is of the fork that is left)
                self.kept.clear();
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// `getTimestamp`: the time of the block being built.
    pub fn block_time(&self) -> Option<BlockTime> {
        self.block_context
            .as_ref()
            .map(|bc| bc.current.borrow().header.time)
    }

    pub fn scope(&self) -> ChainScope {
        ChainScope::new(timestamp(self.block_time()), &self.name)
    }

    pub fn start_block(
        &mut self,
        time: Option<BlockTime>,
        producer: AccountNumber,
        term: TermNum,
        commit_num: BlockNum,
    ) -> Result<()> {
        // TODO (C++): undo control
        self.finish_block()?;
        self.revision_at_block_start = Some(self.head.clone());
        self.reset_contexts();
        self.alt_block_context = None;

        let bc = BlockContext::new(&self.sys, self.head.clone(), self.writer.clone(), true)?;
        if let Some(previous) = self.previous_delta()? {
            bc.make_state_delta(previous)?;
        }
        self.block_context = Some(bc.clone());
        // A block of the chain: its index requests are indexed (set
        // before `start`, where the block's index work begins).
        bc.keep_ui_events.set(true);
        bc.start(time, producer, term, commit_num)?;
        bc.begin_indexing();
        Ok(())
    }

    /// What the header of the block after the head names as the head's
    /// state delta (`fork_db::previous_delta_of`).
    fn previous_delta(&self) -> Result<Option<Option<psibase::StateDeltaRef>>> {
        match self.head.block_id() {
            Some(id) => Ok(psinode_native::fork_db::previous_delta_of(
                &self.sys,
                &self.writer,
                id,
            )?),
            None => Ok(Some(None)),
        }
    }

    /// `start_if_needed`
    pub fn building(&self) -> Result<Rc<BlockContext>> {
        self.block_context
            .clone()
            .ok_or_else(|| Error::msg("Not building a block"))
    }

    pub fn revision_at_block_start(&self) -> Result<ConstRevisionPtr> {
        self.revision_at_block_start
            .clone()
            .ok_or_else(|| Error::msg("Not building a block"))
    }

    pub fn finish_block(&mut self) -> Result<()> {
        let Some(bc) = self.block_context.clone() else {
            return Ok(());
        };
        let _scope = self.scope();
        self.reset_contexts();
        let (revision, block_id) =
            bc.write_revision(&FixedProver::new(Vec::new()), &Claim::default(), None)?;
        // The events of the block, as a subscriber of everything is given
        // them (the C++ taps the hub the block's events are streamed to).
        let mut header = bc.current.borrow().header.clone();
        // (`scopedBlockHeader`: the record's header is without the code.)
        header.authCode = None;
        for event in bc.events.borrow_mut().drain(..) {
            if let Some(copy) = ui_event::checked_record(event.service, event.kind, &event.event) {
                self.emitted_events.push(EmittedEvent {
                    blockNum: header.blockNum,
                    service: event.service,
                    kind: event.kind,
                    event: copy,
                });
            }
        }
        self.head = revision.clone();
        self.keep(header.blockNum, &revision);
        // (the delta thread is waited for: the head's entry names its delta)
        psinode_native::fork_db::set_head_executed(&self.sys, &self.writer, revision)?;
        // temp rule: head is now irreversible
        self.db.remove_revisions(&self.writer, &block_id)?;
        let mut record = Record::new(Level::Info, "Produced block");
        record.set("Channel", "block");
        record.set("BlockId", Value::Hash(block_id));
        record.set("BlockHeader", Value::BlockHeader(Arc::new(header)));
        logger::emit(record);
        self.block_context = None;
        self.revision_at_block_start = None;
        Ok(())
    }

    /// Pushes a block given as the row a block log stores it in
    /// (doc/consensus/block-sections.md, section 11): what the test read
    /// from a chain's block log with `kvGetRaw`. The row goes the way a
    /// row of a node's block log does: it is refused unless its header
    /// and every part are exactly their packing (L3 of
    /// doc/consensus/header-v2.md), the block's id is the hash of the
    /// header's bytes as they lie in the row (L2), and the block is run on
    /// the chain's head as a node runs a block it was given: it must
    /// follow the head, its body must be the one its header names, and
    /// running it must give its id. The block becomes the head and is
    /// irreversible, as a block the test finishes is.
    ///
    /// A row has no signature of the producer, so none is checked: a
    /// stored block is one a node accepted. The commits to delta sets in
    /// it are checked against the producers' keys as in any block.
    ///
    /// A block being built is finished first. Returns the block's id.
    pub fn push_stored_block(&mut self, row: &[u8]) -> Result<Checksum256> {
        use psinode_native::fork_db::{execute_block_state, BlockHeaderState};
        self.finish_block()?;
        let _scope = self.scope();
        self.reset_contexts();
        self.alt_block_context = None;
        let refused =
            |e: psibase::StoredBlockError| Error::msg(format!("not a stored block: {}", e.0));
        let block = psibase::from_stored(row).map_err(refused)?;
        let id = psibase::stored_block_id(row).map_err(refused)?;
        let info = BlockInfo {
            header: block.header.clone(),
            blockId: id,
        };
        let prev = {
            let db = psinode_native::db::Database::new(self.db.clone(), self.head.clone());
            let _session = db.start_read()?;
            let status: Option<StatusRow> = db.kv_get(StatusRow::DB, &psibase::status_key())?;
            match status.and_then(|s| s.head) {
                None => {
                    let mut state = BlockHeaderState::initial();
                    state.revision = Some(self.head.clone());
                    state
                }
                Some(head) => BlockHeaderState::from_revision(head, &self.sys, self.head.clone())?,
            }
        };
        prev.load_auth_state(&self.sys, &self.writer)?;
        check(
            info.header.previous == *prev.block_id() || prev.block_num() == 1,
            "block does not follow the block before",
        )?;
        let state = BlockHeaderState::next(&self.sys, &self.writer, &prev, info, None)?;
        let signed = SignedBlock {
            block,
            signature: Vec::new(),
            auxConsensusData: None,
        };
        let executed = execute_block_state(
            &self.sys,
            &self.writer,
            &prev,
            state,
            &signed,
            true,
            false,
            false,
        )
        .map_err(|failure| failure.error)?;
        check(
            *executed.state.block_id() == id,
            "the block run has another id than the row's header",
        )?;
        let revision = executed
            .state
            .revision
            .clone()
            .ok_or_else(|| Error::msg("the block was not executed"))?;
        self.head = revision.clone();
        self.keep(executed.state.block_num(), &revision);
        psinode_native::fork_db::set_head_executed(&self.sys, &self.writer, revision)?;
        self.db.remove_revisions(&self.writer, &id)?;
        Ok(id)
    }

    /// `readBlockContext`
    pub fn read_block_context(&mut self) -> Result<Rc<BlockContext>> {
        if let Some(bc) = &self.block_context {
            return Ok(bc.clone());
        }
        if self.alt_block_context.is_none() {
            self.alt_block_context = Some(BlockContext::new(
                &self.sys,
                self.head.clone(),
                self.writer.clone(),
                true,
            )?);
        }
        Ok(self.alt_block_context.clone().expect("just made"))
    }

    /// `writeRevision` (the tester's `commitState`)
    pub fn write_revision(&mut self) -> Result<()> {
        self.write_revision_naming(None)
    }

    /// `commitStateWithDelta`: `commitState`, and `delta` is written to
    /// the head's entry in the fork database as what names the head's
    /// state delta, in the same publication. For a tool that gives a
    /// chain a state it did not run a block to (a snapshot's): the next
    /// block names that delta.
    pub fn write_revision_with_delta(&mut self, delta: &psibase::StateDeltaRef) -> Result<()> {
        self.write_revision_naming(Some(delta))
    }

    /// What names the state delta of the block `id`, from the block's
    /// entry in the fork database.
    pub fn delta_reference(&self, id: &Checksum256) -> Result<Option<psibase::StateDeltaRef>> {
        Ok(self.db.get_delta_reference(&self.writer, id)?)
    }

    fn write_revision_naming(&mut self, delta: Option<&psibase::StateDeltaRef>) -> Result<()> {
        check(
            self.block_context.is_none(),
            "may not call writeRevision while building a block",
        )?;
        if let Some(alt) = self.alt_block_context.clone() {
            let status: Option<StatusRow> = alt.db.kv_get(StatusRow::DB, &psibase::status_key())?;
            let Some(head) = status.and_then(|s| s.head) else {
                return Err(Error::msg("missing status record"));
            };
            // (The contexts go: the session they read through has ended.
            // The C++ keeps them; nothing reads through them afterwards.)
            self.reset_contexts();
            let revision = alt.write_session_revision(&head.blockId)?;
            self.alt_block_context = None;
            self.head = revision.clone();
            // (what a test wrote between blocks is the head block's state)
            self.keep(head.header.blockNum, &revision);
            match delta {
                Some(delta) => self.db.set_head_with_delta(&self.writer, revision, delta)?,
                None => self.db.set_head(&self.writer, revision)?,
            }
        } else if let Some(delta) = delta {
            // Nothing was written since the head was published: the
            // head again, with the reference.
            check(
                self.head.block_id().is_some(),
                "the chain has no head to name the state delta of",
            )?;
            self.db
                .set_head_with_delta(&self.writer, self.head.clone(), delta)?;
        }
        Ok(())
    }

    /// `native()`: the context of the test's own database calls.
    pub fn native(&mut self) -> Result<Rc<TransactionContext>> {
        if self.native.is_none() {
            let bc = self.read_block_context()?;
            self.native = Some(TransactionContext::new(
                &bc,
                Rc::new(SignedTransaction::default()),
                DbMode::rpc(),
            ));
        }
        Ok(self.native.clone().expect("just made"))
    }
}

impl Drop for TestChain {
    fn drop(&mut self) {
        self.native = None;
        self.block_context = None;
        self.alt_block_context = None;
        self.revision_at_block_start = None;
        self.sockets.shutdown();
    }
}

/// The record `BlockContext::exec` and `verifyProof` make of a transaction
/// (channel `transaction`): its id and its trace.
pub(crate) fn log_transaction(text: &str, id: &Checksum256, trace: &TransactionTrace) {
    let mut record = Record::new(Level::Info, text);
    record.set("Channel", "transaction");
    record.set("TransactionId", Value::Hash(*id));
    record.set("Trace", Value::Trace(Arc::new(trace.clone())));
    logger::emit(record);
}

/// The record of an HTTP request whose service did not answer while it ran
/// (`testerHttpRequest`).
pub(crate) fn log_serve(socket: &HttpSocket, chain: &TestChain) {
    let trace = std::mem::replace(&mut *socket.trace.borrow_mut(), empty_trace());
    let error = trace.error_text();
    let mut record = match &error {
        Some(error) => Record::new(Level::Warning, format!("x-http::serve failed: {error}")),
        None => Record::new(Level::Info, "x-http::serve succeeded"),
    };
    add_request(&mut record, &socket.request.borrow());
    record.set("Trace", Value::Trace(Arc::new(trace)));
    let _scope = chain.scope();
    logger::emit(record);
}

#[cfg(test)]
mod tests {
    use super::ui_event::*;

    /// A run of `serve` that fails closes its socket from inside the run,
    /// with the error's words, BEFORE the run's trace is the socket's. The
    /// answer is the node's: the refusal as JSON, who failed it from the
    /// trace. (The order is the point: answered at the close, the trace
    /// has no error yet and the words went out as text.)
    #[test]
    fn a_failed_run_of_serve_is_answered_with_the_refusal() {
        use super::*;
        let answer = |cause: Option<u8>, error: Option<&str>, closed: Option<&str>| -> HttpReply {
            let socket = HttpSocket::new(None);
            // the run: its close first
            (socket.clone() as Rc<dyn Socket>).on_close(closed.map(String::from));
            // then the run's trace, and the answer
            *socket.trace.borrow_mut() = TransactionTrace {
                action_traces: Vec::new(),
                error: error.map(|e| e.to_string().into()),
                cause,
            };
            socket.answer_failure();
            let reply = psio::from_pssz(&socket.response.borrow()).unwrap();
            reply
        };
        let words = "account bob does not exist";
        let reply = answer(Some(0), Some(words), Some(words));
        assert_eq!(
            (reply.status, reply.contentType.as_str()),
            (500, "application/json")
        );
        assert_eq!(
            String::from_utf8(reply.body).unwrap(),
            format!(
                r#"{{"cause":"service","error":{{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"{}"}},"text":"{words}"}}"#,
                words
                    .bytes()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            )
        );
        let reply = answer(
            Some(10),
            Some("unknown service account: db"),
            Some("unknown service account: db"),
        );
        assert_eq!(
            String::from_utf8(reply.body).unwrap(),
            r#"{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"0a000000"},"text":"unknown service account: db"}"#
        );
        // A service that sent nothing and did not fail: the node's words
        let reply = answer(None, None, None);
        assert_eq!(
            (reply.status, reply.contentType.as_str()),
            (500, "text/html")
        );
        assert_eq!(reply.body, b"service did not send a response");
    }
    use psibase::AccountNumber;

    fn account(name: &str) -> AccountNumber {
        name.parse().unwrap()
    }

    /// The body of a packed event: its service and its type.
    fn body_of(event: &[u8]) -> (u64, u64) {
        let decoded: UiEvent = psio::from_pssz(event).unwrap();
        let body = decoded.body.decode().unwrap();
        (body.service.value, body.r#type)
    }

    #[test]
    fn an_event_is_delivered_with_its_service_and_kind_written_in() {
        // What the service SDK packs (the bytes the C++ encoder writes for
        // psibase::UiEvent: psibase's own tests).
        for readers in [None, Some(vec![account("alice"), account("bob")])] {
            let packed = psibase::pack_history_event(readers.as_deref(), 1 << 3, b"some data");
            assert!(psio::validate_pssz::<UiEvent>(&packed).is_ok());
            // The types here encode the same bytes.
            let decoded: UiEvent = psio::from_pssz(&packed).unwrap();
            assert_eq!(psio::to_pssz(&decoded), packed);

            let caller = account("tokens");
            let delivered = checked_record(caller, 1, &packed).unwrap();
            assert_eq!(delivered.len(), packed.len());
            assert_eq!(body_of(&delivered), (caller.value, (1 << 3) | (1 << 57)));
            // Nothing else changed.
            let differing = delivered
                .iter()
                .zip(&packed)
                .filter(|(a, b)| a != b)
                .count();
            assert!(differing <= 16);
            // The UI kind is bit 56.
            let ui = checked_record(caller, 0, &packed).unwrap();
            assert_eq!(body_of(&ui).1, (1 << 3) | (1 << 56));
        }
    }

    /// The notify mark (gofractally/psibase#2853): a chain test is given
    /// what a subscriber of a node is sent.
    #[test]
    fn the_notify_mark_is_kept_only_on_a_ui_event_with_named_readers() {
        let caller = account("tokens");
        let alice = [account("alice")];
        let (ui, history) = (1u64 << 56, 1u64 << 57);
        let mark = psibase::ui_event_mark(4);
        assert_eq!(mark, (1 << 58) | (4 << 60));
        let type_of = |kind: u32, readers: Option<&[AccountNumber]>, written: u64| {
            let packed = psibase::pack_history_event(readers, written, b"x");
            body_of(&checked_record(caller, kind, &packed).unwrap()).1
        };
        // On a public UI event: dropped. On a history event: dropped.
        assert_eq!(type_of(0, None, 1 | mark), 1 | ui);
        assert_eq!(type_of(1, Some(&alice), 1 | mark), 1 | history);
        // On a UI event with named readers: kept, with its how-soon bits.
        assert_eq!(type_of(0, Some(&alice), 2 | mark), 2 | ui | mark);
        // The how-soon bits without the notify bit, and the spare bit:
        // dropped.
        assert_eq!(type_of(0, Some(&alice), 4 | (15 << 60)), 4 | ui);
        assert_eq!(type_of(0, Some(&alice), 8 | (1 << 59)), 8 | ui);
    }

    #[test]
    fn what_the_node_delivers_to_nobody() {
        let caller = account("tokens");
        // Not a UiEvent
        assert!(checked_record(caller, 1, b"").is_none());
        assert!(checked_record(caller, 1, b"not an event at all").is_none());
        // No type bit, two type bits, a bit in the kind's byte only
        for bits in [0u64, 0b11, 1 << 60] {
            let packed = psibase::pack_history_event(None, bits, b"x");
            assert!(checked_record(caller, 1, &packed).is_none(), "{bits:#x}");
        }
        // A kind there is not
        let packed = psibase::pack_history_event(None, 1, b"x");
        assert!(checked_record(caller, 2, &packed).is_none());
        // Cut off inside the body's fixed part
        assert!(checked_record(caller, 1, &packed[..packed.len() - 3]).is_none());
    }
}
