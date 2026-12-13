//! The node's usage meter (C++ `UsageMeter.{hpp,cpp}`,
//! gofractally/psibase#2270): how much each identity used of this node.
//! Phase 1 measures and reports; nothing is refused.
//!
//! Nothing here is consensus. The counters live in memory; one thread
//! writes them every few seconds to a native table of the node's own
//! (subjective) storage, and loads them again when the node starts.
//!
//! Cost on the paths that already exist:
//!  - [`UsageMeter::find`]: one hash lookup under the meter's own mutex.
//!    A connection keeps the record it found ([`UsageConnection`]), so a
//!    request takes it only when its identity changed.
//!  - [`UsageRecord::add`]: one relaxed atomic add. The line it writes is
//!    shared by the threads that serve the same identity, as in the C++.
//!  - No database access and no wasm call outside the flush.
//!
//! Also here: the checks native code makes on the two rows of
//! `nativeSession` that are messages to the meter and are never stored
//! (`SocketIdentityRow`, `RunOriginRow`). The C++ makes them with metering
//! on or off, and a service whose write is refused aborts.
//!
//! See [`crate::usage`] for identities, counters and the retention rule.

use crate::db::{Database, SharedDatabase, SubjectiveWrite, Writer};
use crate::error::{check, Error, Result};
use crate::usage::{
    add, forwarded_for, from_array, is_trusted_usage_proxy_endpoint, is_zero, sub, to_array,
    usage_units, IpPrefix, UsageField, UsageIdentity, UsageKind, UsageRetention, NUM_USAGE_FIELDS,
};
use psibase::{
    AccountNumber, DbId, RunOriginRow, SocketEndpoint, SocketIdentityRow, UsageConfigRow,
    UsageCounters, UsageRow,
};
use psio::pssz::Pssz;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

fn strict<T>(bytes: &[u8]) -> bool
where
    T: psio::pssz::PsszPack<Pssz> + psio::pssz::PsszValidate<Pssz>,
{
    psio::pssz::validate_strict::<Pssz, T>(bytes).is_ok()
}

/// C++ `checkSocketIdentityWriter` (gofractally/psibase#2372). A
/// `SocketIdentityRow` says whose a socket's requests are, and so whom the
/// node charges for them. It is taken from the local service `x-http`
/// only: `x-http` is the code that verified the request's login token. Any
/// local service that is privileged can hold a handle to `nativeSession`; a
/// chain service that has the name is not the node's `x-http`.
pub fn check_socket_identity_writer(writer: AccountNumber, writer_is_local: bool) -> Result<()> {
    check(
        writer_is_local && writer == psibase::PROXY_SERVICE,
        "Only x-http may say whose a socket's requests are",
    )
}

/// C++ `applySocketIdentity` (gofractally/psibase#2270): a
/// `SocketIdentityRow` is a message, not a row. A local service (x-http)
/// writes it once it has verified the login token of the request on socket
/// `fd`; from then on that request is charged to the account instead of
/// the client's address: its socket (the request's counts, the reply, a
/// websocket it becomes) and, if this context is serving that request, the
/// runs it posts. A request with no session stays the address's and is
/// counted against the host it asked as well, and against the visitor's
/// id if it has one (gofractally/psibase#2328). Nothing is stored.
///
/// The form of the row is checked with metering on or off; whom it names
/// only with metering on, as in the C++.
pub fn apply_socket_identity(
    bc: &crate::block_context::BlockContext,
    key: &[u8],
    value: &[u8],
) -> Result<()> {
    check(
        strict::<SocketIdentityRow>(value),
        "SocketIdentityRow has invalid format",
    )?;
    let row: SocketIdentityRow = psio::from_pssz_trusted(value);
    check(
        key == psio::to_key(&row.key()).as_slice(),
        "SocketIdentityRow has incorrect key",
    )?;
    let Some(meter) = bc.system_context.usage_meter() else {
        return Ok(());
    };
    let has_account = row.account != AccountNumber::default();
    let has_host = row.host != AccountNumber::default();
    check(
        has_account || has_host || !row.visitor.is_empty(),
        "SocketIdentityRow names nobody",
    )?;
    // The record of the account, the host or (with neither) the visitor.
    // One this thread found before is used again without the meter's lock;
    // it was valid then, and whether an identity is valid does not change.
    let mut cache = bc.system_context.usage_cache.borrow_mut();
    let named = if has_account {
        Named::Account(row.account)
    } else if has_host {
        Named::Host(row.host)
    } else {
        Named::Visitor(&row.visitor)
    };
    let mut record = cache.get(&named);
    if record.is_none() {
        let identity = match named {
            Named::Account(account) => UsageIdentity::account(account),
            Named::Host(host) => UsageIdentity::host(host),
            Named::Visitor(id) => UsageIdentity::visitor(id),
        };
        check(
            identity.is_valid(),
            "SocketIdentityRow does not name an account",
        )?;
    }
    check(
        row.visitor.is_empty() || (!has_account && is_visitor_id(&row.visitor)),
        "SocketIdentityRow does not name a visitor",
    )?;
    let Some(socket) = bc
        .system_context
        .sockets()
        .and_then(|sockets| sockets.get(row.fd))
    else {
        return Ok(());
    };
    let previous = socket.base().usage();
    // A peer connection stays a peer's, whoever the peer logged in as
    if previous
        .as_ref()
        .is_some_and(|previous| previous.identity.kind == UsageKind::Peer)
    {
        return Ok(());
    }
    if record.is_none() {
        record = cache.find(&meter, &named);
    }
    // No session: the request stays the address's and is the host's too
    if !has_account {
        let previous = match &previous {
            Some(previous) if !previous.combined() => previous,
            _ => return Ok(()),
        };
        let visitor = if has_host { row.visitor.as_str() } else { "" };
        record = match cache.combined(previous, record.as_ref(), visitor) {
            Some(combined) => Some(combined),
            None => {
                let mut combined = meter.together(Some(previous), record.as_ref());
                if !visitor.is_empty() {
                    let visitor_record = cache.find(&meter, &Named::Visitor(visitor));
                    combined = meter.together(combined.as_ref(), visitor_record.as_ref());
                }
                cache.keep_combined(previous, record.as_ref(), visitor, combined.as_ref());
                combined
            }
        };
    }
    drop(cache);
    socket.base().set_usage(record.clone());
    // Only the context that serves this socket's request changes with it
    let mut serving = bc.usage.borrow_mut();
    if let (Some(mine), Some(previous)) = (&*serving, &previous) {
        if Arc::ptr_eq(mine, previous) {
            *serving = record;
        }
    }
    Ok(())
}

/// C++ `isValid(UsageIdentity::visitor(id))`, without making the identity.
fn is_visitor_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// Whom a `SocketIdentityRow` names.
enum Named<'a> {
    Account(AccountNumber),
    Host(AccountNumber),
    Visitor(&'a str),
}

/// Not in the C++, which looks every `SocketIdentityRow`'s identity up
/// under the meter's mutex (one acquisition per request, by every HTTP
/// thread): the records one thread found for the accounts, hosts and
/// visitors x-http named, and the combined records it made for requests
/// with no session. A thread's own; nothing in it is shared but the
/// records themselves.
///
/// What it keeps is what the meter would return: a record that was dropped
/// or evicted since (`detached`) is looked up again, and the overflow
/// record of a full table is never kept, so that the identity gets its own
/// record as soon as there is room. It holds at most [`Self::CAPACITY`]
/// records of each sort and starts again when one is full. (A record that
/// is held here and never counted anything is not forgotten by the meter
/// until this thread lets go of it; x-http names an identity for a request
/// that is then counted, so there is no such record in practice.)
#[derive(Default)]
pub struct UsageCache {
    /// By kind (account or host) and account number
    accounts: HashMap<(UsageKind, u64), UsageHandle>,
    visitors: HashMap<String, UsageHandle>,
    /// By the connection's record and the host's (their addresses, which
    /// the kept record keeps alive), then by the visitor's id
    combined: HashMap<(usize, usize), Vec<(String, UsageHandle)>>,
    combined_count: usize,
}

impl UsageCache {
    pub const CAPACITY: usize = 1024;

    fn usable(record: &UsageHandle) -> bool {
        !record.detached() && !record.identity.kind.is_aggregate()
    }

    fn get(&mut self, named: &Named) -> Option<UsageHandle> {
        let found = match named {
            Named::Account(account) => self.accounts.get(&(UsageKind::Account, account.value)),
            Named::Host(host) => self.accounts.get(&(UsageKind::Host, host.value)),
            Named::Visitor(id) => self.visitors.get(*id),
        };
        found.filter(|record| Self::usable(record)).cloned()
    }

    /// The meter's record, kept for the next time if it is the identity's
    /// own.
    fn find(&mut self, meter: &UsageMeter, named: &Named) -> Option<UsageHandle> {
        let identity = match named {
            Named::Account(account) => UsageIdentity::account(*account),
            Named::Host(host) => UsageIdentity::host(*host),
            Named::Visitor(id) => UsageIdentity::visitor(id),
        };
        let record = meter.find(&identity)?;
        if Self::usable(&record) && record.identity == identity {
            match named {
                Named::Account(account) | Named::Host(account) => {
                    if self.accounts.len() >= Self::CAPACITY {
                        self.accounts.clear();
                    }
                    self.accounts
                        .insert((identity.kind, account.value), record.clone());
                }
                Named::Visitor(id) => {
                    if self.visitors.len() >= Self::CAPACITY {
                        self.visitors.clear();
                    }
                    self.visitors.insert(id.to_string(), record.clone());
                }
            }
        }
        Some(record)
    }

    fn combined_key(previous: &UsageHandle, record: Option<&UsageHandle>) -> (usize, usize) {
        (
            Arc::as_ptr(previous) as usize,
            record.map_or(0, |record| Arc::as_ptr(record) as usize),
        )
    }

    /// The record made before for this connection's record, this host's
    /// (or visitor's) and this visitor id, if every record it counts
    /// against is still listed by the meter.
    fn combined(
        &self,
        previous: &UsageHandle,
        record: Option<&UsageHandle>,
        visitor: &str,
    ) -> Option<UsageHandle> {
        self.combined
            .get(&Self::combined_key(previous, record))?
            .iter()
            .find(|(id, combined)| id == visitor && combined.also.iter().all(Self::usable))
            .map(|(_, combined)| combined.clone())
    }

    fn keep_combined(
        &mut self,
        previous: &UsageHandle,
        record: Option<&UsageHandle>,
        visitor: &str,
        combined: Option<&UsageHandle>,
    ) {
        let Some(combined) = combined
            .filter(|combined| combined.combined() && combined.also.iter().all(Self::usable))
        else {
            return;
        };
        if self.combined_count >= Self::CAPACITY {
            self.combined.clear();
            self.combined_count = 0;
        }
        let entries = self
            .combined
            .entry(Self::combined_key(previous, record))
            .or_default();
        entries.retain(|(id, _)| id != visitor);
        entries.push((visitor.to_string(), combined.clone()));
        self.combined_count += 1;
    }
}

/// C++ `runIdOfKey`: the run a key of `nativeSubjective` is the row of.
fn run_id_of_key(key: &[u8]) -> Option<u64> {
    let prefix = psio::to_key(&psibase::run_prefix());
    let id = key.strip_prefix(prefix.as_slice())?;
    Some(u64::from_be_bytes(id.try_into().ok()?))
}

/// C++ `noteRunPosted`: the identity whose request, message or run is
/// executing is remembered as the origin of a run it posts, in memory,
/// keyed by the run's id, until the row is removed. Nothing is written for
/// it. The write may belong to a section that is retried or abandoned;
/// remembering an origin for a run that never exists costs one map entry.
pub fn note_run_posted(bc: &crate::block_context::BlockContext, key: &[u8]) {
    let Some(meter) = bc.system_context.usage_meter() else {
        return;
    };
    if let Some(id) = run_id_of_key(key) {
        let origin = bc.usage.borrow().clone().or_else(|| meter.node());
        meter.set_run_origin(id, origin.as_ref());
    }
}

/// C++ `noteRunRemoved`.
pub fn note_run_removed(bc: &crate::block_context::BlockContext, key: &[u8]) {
    let Some(meter) = bc.system_context.usage_meter() else {
        return;
    };
    if let Some(id) = run_id_of_key(key) {
        meter.clear_run_origin(id);
    }
}

/// C++ `applyRunOrigin` (gofractally/psibase#2368): what native does with a
/// write of a `RunOriginRow` to `nativeSession`, which `x-run::postFor`
/// makes right after it writes the run's row. The write is a message and is
/// never stored. `writer` is the service whose code is making the write and
/// `writer_is_local` whether that code is the node's own.
///
/// Fails, and changes nothing, unless all of these hold, checked in this
/// order:
/// - the writer is the local service `x-run`;
/// - the row is well formed, under its own key, and names an account that
///   is a valid account name;
/// - the `RunRow` of that run exists in `db` as the writer sees it now
///   (inside the section that posted it, if it is in one).
///
/// Then the run's origin is the account's record (created as by any first
/// use, or the overflow record when the table is full): the run, its
/// continuation and whatever they post are charged to it. `meter` may be
/// `None` or disabled: the checks are the same and nothing is recorded.
/// The origin goes when the run's row is removed (`noteRunRemoved`).
pub fn apply_run_origin(
    meter: Option<&UsageMeter>,
    db: &Database,
    writer: AccountNumber,
    writer_is_local: bool,
    key: &[u8],
    value: &[u8],
) -> Result<()> {
    check(
        writer_is_local && writer == psibase::RUN_SERVICE,
        "Only x-run may say which account a run is posted for",
    )?;
    check(
        strict::<RunOriginRow>(value),
        "RunOriginRow has invalid format",
    )?;
    let row: RunOriginRow = psio::from_pssz_trusted(value);
    check(
        key == psio::to_key(&row.key()).as_slice(),
        "RunOriginRow has incorrect key",
    )?;
    // An account: a number that is the number of a name, and that name
    let identity = UsageIdentity::account(row.account);
    check(
        identity.is_valid()
            && identity.id.parse::<AccountNumber>().unwrap_or_default() == row.account,
        "RunOriginRow does not name an account",
    )?;
    if db
        .kv_get_raw(
            DbId::NativeSubjective,
            &psio::to_key(&psibase::run_key(row.run)),
        )?
        .is_none()
    {
        return Err(Error::msg("RunOriginRow names a run that does not exist"));
    }
    // The charge (gofractally/psibase#2368): the run, its continuation and
    // the runs they post are the account's and not the node's.
    if let Some(meter) = meter.filter(|meter| meter.enabled()) {
        meter.set_run_origin(row.run, meter.find(&identity).as_ref());
    }
    Ok(())
}

// ── The meter ───────────────────────────────────────────────────────────────

const BASE_KINDS: [UsageKind; 6] = [
    UsageKind::Local,
    UsageKind::Ip,
    UsageKind::Account,
    UsageKind::Peer,
    UsageKind::Host,
    UsageKind::Visitor,
];

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What the meter keeps of a record (C++: "owned by the meter
/// (flushMutex)"). Never touched where counts are added.
#[derive(Default)]
struct RecordState {
    first_seen: u64,
    last_seen: u64,
    window: u64,
    /// The totals at the last flush
    flushed: UsageCounters,
    current: UsageCounters,
    previous: UsageCounters,
    dirty: bool,
    /// Where this record's later counts go once it is detached
    fold_into: Option<UsageHandle>,
}

/// The live record of one identity. Measuring points hold a handle to it
/// and add to its counters; everything else in it belongs to the meter.
pub struct UsageRecord {
    pub identity: UsageIdentity,
    counters: [AtomicU64; NUM_USAGE_FIELDS],
    detached: AtomicBool,
    /// Not empty in a record made by [`UsageMeter::together`]: the records
    /// that are counted instead of this one. Never changed.
    also: Vec<UsageHandle>,
    state: Mutex<RecordState>,
}
pub type UsageHandle = Arc<UsageRecord>;

impl std::fmt::Debug for UsageRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "UsageRecord({})", self.identity)
    }
}

impl UsageRecord {
    fn new(identity: UsageIdentity, seen: u64) -> UsageRecord {
        UsageRecord {
            identity,
            counters: Default::default(),
            detached: AtomicBool::new(false),
            also: Vec::new(),
            state: Mutex::new(RecordState {
                first_seen: seen,
                last_seen: seen,
                dirty: true,
                ..Default::default()
            }),
        }
    }

    pub fn add(&self, field: UsageField, n: u64) {
        if self.also.is_empty() {
            self.counters[field as usize].fetch_add(n, Ordering::Relaxed);
        } else {
            for record in &self.also {
                record.add(field, n);
            }
        }
    }
    /// A time, in nanoseconds. (The C++ takes a signed duration and ignores
    /// one that is not positive; a `Duration` is never negative.)
    pub fn add_time(&self, field: UsageField, time: Duration) {
        let ns = u64::try_from(time.as_nanos()).unwrap_or(u64::MAX);
        if ns > 0 {
            self.add(field, ns);
        }
    }
    pub fn snapshot(&self) -> UsageCounters {
        let mut values = [0u64; NUM_USAGE_FIELDS];
        for (value, counter) in values.iter_mut().zip(&self.counters) {
            *value = counter.load(Ordering::Relaxed);
        }
        from_array(&values)
    }
    fn add_counters(&self, counters: &UsageCounters) {
        for (counter, n) in self.counters.iter().zip(to_array(counters)) {
            counter.fetch_add(n, Ordering::Relaxed);
        }
    }
    /// True once the meter no longer lists this record (it expired or was
    /// evicted). Counts added to it afterwards are not lost, they go to the
    /// aggregate it was folded into; but a holder that can look its
    /// identity up again should.
    pub fn detached(&self) -> bool {
        self.detached.load(Ordering::Relaxed)
    }
    /// True for a record made by [`UsageMeter::together`].
    pub fn combined(&self) -> bool {
        !self.also.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageSettings {
    /// usage-metering. When off, `find` returns `None` and every measuring
    /// point does nothing.
    pub enabled: bool,
    /// usage-max-records: the hard bound on live records, per kind.
    pub max_records: usize,
    /// usage-window: the length of the "recent use" windows.
    pub window_seconds: u64,
    /// usage-flush-interval: used by whoever calls flush; published.
    pub flush_seconds: u64,
    /// usage-retention-base, usage-retention-per-unit, usage-retention-max
    pub retention: UsageRetention,
    /// usage-trusted-proxy
    pub trusted_proxies: Vec<IpPrefix>,
}

impl Default for UsageSettings {
    fn default() -> UsageSettings {
        UsageSettings {
            enabled: true,
            max_records: 4096,
            window_seconds: 3600,
            flush_seconds: 10,
            retention: UsageRetention::default(),
            trusted_proxies: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Records {
    map: HashMap<UsageIdentity, UsageHandle>,
    live: BTreeMap<UsageKind, usize>,
}

/// What a flush would write and the identities it would remove.
#[derive(Default, Debug)]
pub struct Changes {
    pub rows: Vec<UsageRow>,
    pub removed: Vec<UsageIdentity>,
}

/// Per kind (aggregates added to the kind they belong to): what the
/// metrics endpoint exports.
#[derive(Debug, Clone)]
pub struct KindTotal {
    pub kind: UsageKind,
    pub records: usize,
    pub total: UsageCounters,
}

#[derive(Debug, Default, Clone)]
pub struct FlushResult {
    pub written: usize,
    pub remaining: usize,
    pub batches: usize,
    /// `prepare_flush` (no storage, no subjective lock); set by `flush`
    pub collect_time: Duration,
    /// Writing: all batches, and the longest one. A batch holds the
    /// subjective write lock for its whole duration.
    pub write_time: Duration,
    pub max_batch_time: Duration,
}

/// The identity of a stored row, if its kind is one.
pub fn row_identity(row: &UsageRow) -> Option<UsageIdentity> {
    Some(UsageIdentity {
        kind: UsageKind::from_u8(row.kind)?,
        id: row.id.clone(),
    })
}

/// C++ `usageKey`.
pub fn usage_key(identity: &UsageIdentity) -> Vec<u8> {
    psio::to_key(&(
        psibase::USAGE_TABLE,
        psibase::NATIVE_TABLE_PRIMARY_INDEX,
        identity.kind as u8,
        identity.id.clone(),
    ))
}

pub struct UsageMeter {
    settings: UsageSettings,
    /// Seconds since the Unix epoch.
    clock: Box<dyn Fn() -> u64 + Send + Sync>,
    /// Never held while storage is used.
    records: Mutex<Records>,
    /// Guards the flush state of every record (each record's own mutex is
    /// taken under it, or alone where a record is made) and the detached
    /// records.
    flush: Mutex<Vec<UsageHandle>>,
    /// Rows prepared and not yet written
    pending: Mutex<Vec<SubjectiveWrite>>,
    /// Ordered: run ids grow, so the first entry is the oldest.
    run_origins: Mutex<BTreeMap<u64, UsageHandle>>,
    /// How many times `find` took the meter's mutex (for tests and
    /// measurements: a request whose identity is known must not).
    lookups: AtomicU64,
}

impl UsageMeter {
    /// At most this many run origins are remembered; beyond that the
    /// oldest is forgotten.
    pub const MAX_RUN_ORIGINS: usize = 65536;
    /// Rows written under one acquisition of the node-local write lock.
    pub const BATCH_ROWS: usize = 128;

    pub fn new(settings: UsageSettings) -> UsageMeter {
        UsageMeter::with_clock(settings, || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        })
    }
    /// With a clock of the caller's (tests).
    pub fn with_clock(
        settings: UsageSettings,
        clock: impl Fn() -> u64 + Send + Sync + 'static,
    ) -> UsageMeter {
        UsageMeter {
            settings,
            clock: Box::new(clock),
            records: Mutex::default(),
            flush: Mutex::default(),
            pending: Mutex::default(),
            run_origins: Mutex::default(),
            lookups: AtomicU64::new(0),
        }
    }

    pub fn enabled(&self) -> bool {
        self.settings.enabled
    }
    pub fn settings(&self) -> &UsageSettings {
        &self.settings
    }

    fn aggregate_locked(
        &self,
        records: &mut Records,
        aggregate_kind: UsageKind,
        of: UsageKind,
    ) -> UsageHandle {
        let identity = UsageIdentity::aggregate(aggregate_kind, of);
        if let Some(record) = records.map.get(&identity) {
            return record.clone();
        }
        let record = Arc::new(UsageRecord::new(identity.clone(), (self.clock)()));
        records.map.insert(identity, record.clone());
        record
    }

    fn find_locked(&self, records: &mut Records, identity: &UsageIdentity) -> UsageHandle {
        if let Some(record) = records.map.get(identity) {
            return record.clone();
        }
        if identity.kind.is_aggregate() {
            let of = UsageKind::parse(&identity.id).expect("a valid aggregate names a kind");
            return self.aggregate_locked(records, identity.kind, of);
        }
        if records.live.get(&identity.kind).copied().unwrap_or(0) >= self.settings.max_records {
            return self.aggregate_locked(records, UsageKind::Overflow, identity.kind);
        }
        let record = Arc::new(UsageRecord::new(identity.clone(), (self.clock)()));
        records.map.insert(identity.clone(), record.clone());
        *records.live.entry(identity.kind).or_default() += 1;
        record
    }

    /// The record to charge for this identity; `None` if metering is off.
    /// If the identity's kind already has `max_records` records, the result
    /// is that kind's overflow record until a flush has made room. An
    /// invalid identity is charged to `local:unknown`.
    pub fn find(&self, identity: &UsageIdentity) -> Option<UsageHandle> {
        if !self.settings.enabled {
            return None;
        }
        self.lookups.fetch_add(1, Ordering::Relaxed);
        let mut records = locked(&self.records);
        if !identity.is_valid() {
            return Some(self.find_locked(&mut records, &UsageIdentity::local("unknown")));
        }
        Some(self.find_locked(&mut records, identity))
    }

    /// How many times `find` looked an identity up under the meter's mutex.
    pub fn lookups(&self) -> u64 {
        self.lookups.load(Ordering::Relaxed)
    }

    /// `find`, keeping `cached` if it is still the live record of
    /// `identity`.
    pub fn find_cached(
        &self,
        identity: &UsageIdentity,
        cached: Option<&UsageHandle>,
    ) -> Option<UsageHandle> {
        if let Some(cached) = cached {
            if !cached.detached() && !cached.combined() && cached.identity == *identity {
                return Some(cached.clone());
            }
        }
        self.find(identity)
    }

    /// A record for work that is counted against two identities at once (a
    /// request with no session: the caller's address and the host it
    /// asked, gofractally/psibase#2328). Whatever is added to it is added
    /// to both and to nothing else. It is not one of the meter's records:
    /// it is never listed, flushed or evicted, and lives as long as it is
    /// held. Its `identity` is that of `first`.
    pub fn together(
        &self,
        first: Option<&UsageHandle>,
        second: Option<&UsageHandle>,
    ) -> Option<UsageHandle> {
        let (Some(first), Some(second)) = (first, second) else {
            return first.cloned();
        };
        if Arc::ptr_eq(first, second) {
            return Some(first.clone());
        }
        let mut result = UsageRecord::new(first.identity.clone(), 0);
        // Flattened, so that a count is one step from every record it goes to
        for record in [first, second] {
            if record.also.is_empty() {
                result.also.push(record.clone());
            } else {
                result.also.extend(record.also.iter().cloned());
            }
        }
        Some(Arc::new(result))
    }

    /// Work that no connection caused.
    pub fn node(&self) -> Option<UsageHandle> {
        self.find(&UsageIdentity::local("node"))
    }

    /// The identity that posted a run, remembered in memory from the write
    /// of its row until the row is removed. A run with no remembered
    /// origin (posted before a restart, or forgotten) is charged to
    /// `local:unknown`; a run posted by work that had no identity to
    /// `local:node`.
    pub fn set_run_origin(&self, run: u64, origin: Option<&UsageHandle>) {
        let Some(origin) = origin else {
            return;
        };
        let mut runs = locked(&self.run_origins);
        if let Some(existing) = runs.get_mut(&run) {
            *existing = origin.clone();
            return;
        }
        if runs.len() >= Self::MAX_RUN_ORIGINS {
            runs.pop_first();
        }
        runs.insert(run, origin.clone());
    }
    pub fn clear_run_origin(&self, run: u64) {
        locked(&self.run_origins).remove(&run);
    }
    pub fn run_origin(&self, run: u64) -> Option<UsageHandle> {
        if !self.settings.enabled {
            return None;
        }
        if let Some(origin) = locked(&self.run_origins).get(&run) {
            return Some(origin.clone());
        }
        self.find(&UsageIdentity::local("unknown"))
    }

    /// PHASE 2 HOOK (C++ `enforceQuota`). Called where work for an identity
    /// is about to start. Phase 1 never refuses.
    pub fn enforce_quota(&self, _who: Option<&UsageHandle>) {}

    fn to_row(&self, record: &UsageRecord, state: &RecordState, total: &UsageCounters) -> UsageRow {
        UsageRow {
            kind: record.identity.kind as u8,
            id: record.identity.id.clone(),
            firstSeen: state.first_seen,
            lastSeen: state.last_seen,
            keepUntil: if record.identity.kind.is_aggregate() {
                0
            } else {
                state
                    .last_seen
                    .saturating_add(self.settings.retention.seconds(total))
            },
            total: total.clone(),
            window: state.window,
            current: state.current.clone(),
            previous: state.previous.clone(),
        }
    }

    /// The caller holds the flush mutex (`detached` is what it guards).
    fn detach(
        &self,
        record: &UsageHandle,
        into: UsageKind,
        changes: &mut Changes,
        detached: &mut Vec<UsageHandle>,
    ) {
        let target = {
            let mut records = locked(&self.records);
            match records.map.get(&record.identity) {
                Some(listed) if Arc::ptr_eq(listed, record) => {}
                _ => return,
            }
            records.map.remove(&record.identity);
            if let Some(count) = records.live.get_mut(&record.identity.kind) {
                *count = count.saturating_sub(1);
            }
            self.aggregate_locked(&mut records, into, record.identity.kind)
        };
        record.detached.store(true, Ordering::Relaxed);
        let flushed = {
            let mut state = locked(&record.state);
            state.fold_into = Some(target.clone());
            state.flushed.clone()
        };
        // What the record had is old use: it joins the aggregate's totals
        // but not its recent windows.
        target.add_counters(&flushed);
        {
            let mut state = locked(&target.state);
            add(&mut state.flushed, &flushed);
            state.dirty = true;
        }
        // A record that never counted anything was never written
        if !is_zero(&flushed) {
            changes.removed.push(record.identity.clone());
        }
        // Someone may still hold the record and add to it.
        detached.push(record.clone());
    }

    fn all(&self) -> Vec<UsageHandle> {
        locked(&self.records).map.values().cloned().collect()
    }

    /// A flush without storage: applies what was counted since the last
    /// flush to the windows, drops expired records, evicts down to the
    /// bound, and returns the rows to write and the identities to remove.
    pub fn collect(&self) -> Changes {
        let mut changes = Changes::default();
        if !self.settings.enabled {
            return changes;
        }
        let mut detached = locked(&self.flush);
        let now = (self.clock)();
        let window = now / self.settings.window_seconds.max(1);

        // Counts that reached a record after it was detached go to the
        // aggregate it was folded into, as new use of that aggregate.
        detached.retain(|record| {
            // Checked before the snapshot: once we are the only holder
            // nothing can be added any more.
            let last = Arc::strong_count(record) == 1;
            let snap = record.snapshot();
            let mut state = locked(&record.state);
            let delta = sub(&snap, &state.flushed);
            if let Some(fold_into) = &state.fold_into {
                fold_into.add_counters(&delta);
            }
            state.flushed = snap;
            !last
        });

        let all = self.all();

        // What was counted since the last flush is use of the current window.
        for record in &all {
            let snap = record.snapshot();
            let mut state = locked(&record.state);
            let delta = sub(&snap, &state.flushed);
            if state.window != window {
                state.previous = if window == state.window.wrapping_add(1) {
                    state.current.clone()
                } else {
                    UsageCounters::default()
                };
                state.current = UsageCounters::default();
                state.window = window;
            }
            if !is_zero(&delta) {
                add(&mut state.current, &delta);
                state.flushed = snap;
                state.last_seen = state.last_seen.max(now);
                state.dirty = true;
            }
        }

        // Retention: a record that was not seen for as long as its use
        // earns is dropped.
        struct Candidate {
            keep_until: u64,
            units: u64,
            record: UsageHandle,
        }
        let mut live: BTreeMap<UsageKind, Vec<Candidate>> = BTreeMap::new();
        for record in &all {
            if record.identity.kind.is_aggregate() {
                continue;
            }
            let (keep_until, units, unused) = {
                let state = locked(&record.state);
                (
                    state
                        .last_seen
                        .saturating_add(self.settings.retention.seconds(&state.flushed)),
                    usage_units(&state.flushed),
                    // A record that counted nothing and that nobody holds
                    // any more (the map and `all` do) is not kept: the
                    // address of a client whose requests all turned out to
                    // be authenticated leaves no trace.
                    is_zero(&state.flushed) && Arc::strong_count(record) <= 2,
                )
            };
            if unused || keep_until <= now {
                self.detach(record, UsageKind::Expired, &mut changes, &mut detached);
            } else {
                live.entry(record.identity.kind)
                    .or_default()
                    .push(Candidate {
                        keep_until,
                        units,
                        record: record.clone(),
                    });
            }
        }

        // The hard bound: a kind that is full gives up the records that
        // would expire soonest (of those, the smallest first), so that an
        // eighth of it is free for newcomers until the next flush.
        for candidates in live.values_mut() {
            if candidates.len() < self.settings.max_records {
                continue;
            }
            let keep = self.settings.max_records - (self.settings.max_records / 8).max(1);
            candidates.sort_by(|a, b| {
                (a.keep_until, a.units, &a.record.identity).cmp(&(
                    b.keep_until,
                    b.units,
                    &b.record.identity,
                ))
            });
            let evict = candidates.len().saturating_sub(keep);
            for candidate in &candidates[..evict] {
                self.detach(
                    &candidate.record,
                    UsageKind::Overflow,
                    &mut changes,
                    &mut detached,
                );
            }
        }
        drop(live);

        for record in self.all() {
            let mut state = locked(&record.state);
            if state.dirty {
                // Nothing is written for a record until it has counted something
                if !is_zero(&state.flushed) {
                    changes
                        .rows
                        .push(self.to_row(&record, &state, &state.flushed));
                }
                state.dirty = false;
            }
        }
        changes
    }

    /// The current rows, including what has not been flushed yet. An
    /// aggregate appears a second time for counts that are still on their
    /// way to it; add the rows of one identity together.
    pub fn rows(&self) -> Vec<UsageRow> {
        let mut result = Vec::new();
        if !self.settings.enabled {
            return result;
        }
        let detached = locked(&self.flush);
        let all = self.all();
        // Detached records still hold counts that no aggregate has yet.
        for record in detached.iter() {
            let state = locked(&record.state);
            let delta = sub(&record.snapshot(), &state.flushed);
            if !is_zero(&delta) {
                if let Some(fold_into) = &state.fold_into {
                    let mut row = self.to_row(fold_into, &locked(&fold_into.state), &delta);
                    row.current = UsageCounters::default();
                    row.previous = UsageCounters::default();
                    result.push(row);
                }
            }
        }
        for record in &all {
            result.push(self.to_row(record, &locked(&record.state), &record.snapshot()));
        }
        result
    }

    pub fn totals(&self) -> Vec<KindTotal> {
        let mut result: Vec<KindTotal> = BASE_KINDS
            .iter()
            .map(|kind| KindTotal {
                kind: *kind,
                records: 0,
                total: UsageCounters::default(),
            })
            .collect();
        for row in self.rows() {
            let Some(mut kind) = UsageKind::from_u8(row.kind) else {
                continue;
            };
            let aggregate = kind.is_aggregate();
            if aggregate {
                match UsageKind::parse(&row.id) {
                    Some(of) => kind = of,
                    None => continue,
                }
            }
            for item in result.iter_mut().filter(|item| item.kind == kind) {
                add(&mut item.total, &row.total);
                if !aggregate {
                    item.records += 1;
                }
            }
        }
        result
    }

    // Storage. `load`, `publish_settings` and `write_flush` run on the
    // thread that owns `writer`, which must be one that uses the database
    // anyway (the node thread): metering brings no session of its own to
    // the storage engine (gofractally/psibase#2273).

    /// Reads the stored records; call once, before use. A row that is not
    /// a valid record is removed, not trusted.
    pub fn load(&self, db: &SharedDatabase, writer: &Writer) -> crate::db::Result<()> {
        if !self.settings.enabled {
            return Ok(());
        }
        let mut invalid = Vec::new();
        {
            let _flush = locked(&self.flush);
            let mut records = locked(&self.records);
            let prefix = psio::to_key(&psibase::usage_prefix());
            db.kv_scan_subjective(writer, UsageRow::DB, &prefix, |key, value| {
                let row =
                    strict::<UsageRow>(value).then(|| psio::from_pssz_trusted::<UsageRow>(value));
                let identity = row.as_ref().and_then(row_identity).filter(|identity| {
                    identity.is_valid()
                        && usage_key(identity) == key
                        && !records.map.contains_key(identity)
                });
                let (Some(row), Some(identity)) = (row, identity) else {
                    invalid.push(SubjectiveWrite {
                        key: key.to_vec(),
                        value: None,
                    });
                    return;
                };
                let record = UsageRecord::new(identity.clone(), 0);
                record.add_counters(&row.total);
                *locked(&record.state) = RecordState {
                    first_seen: row.firstSeen,
                    last_seen: row.lastSeen,
                    window: row.window,
                    flushed: row.total,
                    current: row.current,
                    previous: row.previous,
                    dirty: false,
                    fold_into: None,
                };
                if !identity.kind.is_aggregate() {
                    *records.live.entry(identity.kind).or_default() += 1;
                }
                records.map.insert(identity, Arc::new(record));
            })?;
        }
        db.kv_write_subjective(writer, UsageRow::DB, &invalid)
    }

    /// Writes `UsageConfigRow` for the reporting service (x-usage), so that
    /// it resolves identities and computes retention the way native does.
    /// Absent: metering is off.
    pub fn publish_settings(&self, db: &SharedDatabase, writer: &Writer) -> crate::db::Result<()> {
        if !self.settings.enabled {
            return Ok(());
        }
        let row = UsageConfigRow {
            maxRecords: self.settings.max_records as u64,
            windowSeconds: self.settings.window_seconds,
            flushSeconds: self.settings.flush_seconds,
            retentionBase: self.settings.retention.base,
            retentionPerUnit: self.settings.retention.per_unit,
            retentionMax: self.settings.retention.max,
            trustedProxies: self
                .settings
                .trusted_proxies
                .iter()
                .map(|prefix| prefix.text().into())
                .collect(),
        };
        db.kv_put_subjective(
            writer,
            UsageConfigRow::DB,
            &psio::to_key(&row.key()),
            &psio::to_pssz(&row),
        )
    }

    /// The first half of a flush: gathers what changed and serializes it.
    /// Uses no storage and may run on any one thread. Does nothing while
    /// rows of an earlier flush are still unwritten. Returns how many rows
    /// wait to be written, and how long gathering took if it gathered.
    pub fn prepare_flush(&self) -> (usize, Option<Duration>) {
        let mut pending = locked(&self.pending);
        let mut time = None;
        if pending.is_empty() {
            let start = Instant::now();
            let changes = self.collect();
            // Removals first: an identity that was dropped and came back
            // within one flush has both, and its new row must be the one
            // that stays.
            for identity in &changes.removed {
                pending.push(SubjectiveWrite {
                    key: usage_key(identity),
                    value: None,
                });
            }
            for row in &changes.rows {
                pending.push(SubjectiveWrite {
                    key: psio::to_key(&row.key()),
                    value: Some(psio::to_pssz(row)),
                });
            }
            time = Some(start.elapsed());
        }
        (pending.len(), time)
    }

    /// The second half: writes at most `max_rows` of the prepared rows, in
    /// batches of [`Self::BATCH_ROWS`] (one acquisition of the subjective
    /// write lock each), and says how many are left.
    pub fn write_flush(
        &self,
        db: &SharedDatabase,
        writer: &Writer,
        max_rows: usize,
    ) -> crate::db::Result<FlushResult> {
        let mut result = FlushResult::default();
        let mut pending = locked(&self.pending);
        let mut pos = 0;
        let mut failed = None;
        while pos < pending.len() && result.written < max_rows {
            let n = Self::BATCH_ROWS
                .min(pending.len() - pos)
                .min(max_rows - result.written);
            let start = Instant::now();
            if let Err(e) = db.kv_write_subjective(writer, UsageRow::DB, &pending[pos..pos + n]) {
                failed = Some(e);
                break;
            }
            let time = start.elapsed();
            result.write_time += time;
            result.max_batch_time = result.max_batch_time.max(time);
            result.batches += 1;
            result.written += n;
            pos += n;
        }
        pending.drain(..pos);
        result.remaining = pending.len();
        match failed {
            Some(e) => Err(e),
            None => Ok(result),
        }
    }

    /// Both halves, everything.
    pub fn flush(&self, db: &SharedDatabase, writer: &Writer) -> crate::db::Result<FlushResult> {
        let (_, time) = self.prepare_flush();
        let mut result = self.write_flush(db, writer, usize::MAX)?;
        result.collect_time = time.unwrap_or_default();
        Ok(result)
    }
}

/// The identity of one client connection, resolved once and kept with the
/// connection, so that a request costs no lookup, no lock and no system
/// call:
///
///  - The transport peer is looked at once: its address, whether its
///    forwarding headers are believed, and its own record.
///  - Behind a trusted proxy the client is named by the request's
///    forwarding headers. The record found for one set of header values is
///    kept, and the next request is compared with those values; only a
///    request whose headers differ is resolved again.
///  - A kept record is looked up again if it was dropped or evicted in the
///    meantime, or if it is an overflow record (the table was full).
///
/// One connection's: a connection handles one request at a time.
#[derive(Default)]
pub struct UsageConnection {
    resolved: bool,
    trusted: bool,
    endpoint: Option<SocketEndpoint>,
    direct: Option<UsageHandle>,
    /// What `forwarded` was resolved from
    forwarded_key: Vec<(String, Vec<u8>)>,
    forwarded: Option<UsageHandle>,
}

impl UsageConnection {
    /// First: whether the request's forwarding headers are to be passed to
    /// `record`. `endpoint()` is called once per connection and returns the
    /// transport peer.
    pub fn trusted(
        &mut self,
        meter: &UsageMeter,
        endpoint: impl FnOnce() -> Option<SocketEndpoint>,
    ) -> bool {
        if !self.resolved {
            self.endpoint = endpoint();
            self.trusted = self.endpoint.as_ref().is_some_and(|endpoint| {
                is_trusted_usage_proxy_endpoint(endpoint, &meter.settings().trusted_proxies)
            });
            self.resolved = true;
        }
        self.trusted
    }

    fn usable(handle: &Option<UsageHandle>) -> bool {
        handle
            .as_ref()
            .is_some_and(|handle| !handle.detached() && !handle.identity.kind.is_aggregate())
    }

    /// Then: the record this request is charged to (`None` if metering is
    /// off). `forwarded` are the request's Forwarded and X-Forwarded-For
    /// headers in order (name, value), empty if the peer is not trusted or
    /// sent none.
    pub fn record(
        &mut self,
        meter: &UsageMeter,
        forwarded: &[(&str, &[u8])],
    ) -> Option<&UsageHandle> {
        if !meter.enabled() {
            return None;
        }
        let proxies = &meter.settings().trusted_proxies;
        if forwarded.is_empty() {
            if !Self::usable(&self.direct) {
                self.direct = meter.find_cached(
                    &UsageIdentity::resolve(self.endpoint.as_ref(), &[], proxies),
                    self.direct.as_ref(),
                );
            }
            return self.direct.as_ref();
        }
        let same = Self::usable(&self.forwarded)
            && self.forwarded_key.len() == forwarded.len()
            && self
                .forwarded_key
                .iter()
                .zip(forwarded)
                .all(|(kept, now)| kept.1 == now.1 && kept.0 == now.0);
        if !same {
            self.forwarded_key = forwarded
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_vec()))
                .collect();
            let listed = forwarded_for(forwarded.iter().copied());
            self.forwarded = meter.find_cached(
                &UsageIdentity::resolve(self.endpoint.as_ref(), &listed, proxies),
                self.forwarded.as_ref(),
            );
        }
        self.forwarded.as_ref()
    }
}

/// C++ `write_om_usage` (`programs/psinode/main.cpp`): the totals per kind
/// as the metrics endpoint exports them (OpenMetrics text).
pub fn write_om_usage(totals: &[KindTotal], out: &mut String) {
    use std::fmt::Write;
    if totals.is_empty() {
        return;
    }
    fn descriptor(out: &mut String, name: &str, kind: &str, unit: &str, help: &str) {
        let _ = writeln!(out, "# TYPE {name} {kind}");
        if !unit.is_empty() {
            let _ = writeln!(out, "# UNIT {name} {unit}");
        }
        let _ = writeln!(out, "# HELP {name} {help}");
    }
    descriptor(
        out,
        "psinode_usage_identities",
        "gauge",
        "",
        "Identities with a usage record",
    );
    for item in totals {
        let _ = writeln!(
            out,
            "psinode_usage_identities{{kind=\"{}\"}} {}",
            item.kind.name(),
            item.records
        );
    }
    let counters: [(&str, &str, &str, UsageField, bool); 10] = [
        (
            "psinode_usage_requests",
            "",
            "HTTP requests",
            UsageField::Requests,
            false,
        ),
        (
            "psinode_usage_received_bytes",
            "bytes",
            "Bytes received",
            UsageField::BytesIn,
            false,
        ),
        (
            "psinode_usage_sent_bytes",
            "bytes",
            "Bytes sent",
            UsageField::BytesOut,
            false,
        ),
        (
            "psinode_usage_received_messages",
            "",
            "Websocket messages received",
            UsageField::MessagesIn,
            false,
        ),
        (
            "psinode_usage_sent_messages",
            "",
            "Websocket messages sent",
            UsageField::MessagesOut,
            false,
        ),
        (
            "psinode_usage_request_seconds",
            "seconds",
            "Wall clock of handling requests",
            UsageField::RequestNs,
            true,
        ),
        (
            "psinode_usage_pushed_transactions",
            "",
            "Trial runs started",
            UsageField::TrxPushed,
            false,
        ),
        (
            "psinode_usage_trial_seconds",
            "seconds",
            "Wall clock of trial runs",
            UsageField::TrialNs,
            true,
        ),
        (
            "psinode_usage_compile_seconds",
            "seconds",
            "Compile time started by trial runs",
            UsageField::CompileNs,
            true,
        ),
        (
            "psinode_usage_verify_seconds",
            "seconds",
            "Wall clock of signature checks",
            UsageField::VerifyNs,
            true,
        ),
    ];
    for (name, unit, help, field, time) in counters {
        descriptor(out, name, "counter", unit, help);
        for item in totals {
            let value = to_array(&item.total)[field as usize];
            // (a time: nanoseconds with the exponent, as the C++ writes it)
            let _ = writeln!(
                out,
                "{name}_total{{kind=\"{}\"}} {value}{}",
                item.kind.name(),
                if time { "e-9" } else { "" }
            );
        }
    }
}
