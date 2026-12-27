//! `handle_request.cpp` and `close.cpp`: what the node does with a request.
//!
//! Every request goes to wasm first: it becomes
//! `Action{sender: 0, service: "x-http", rawData: pssz((socket, HttpRequest))}`
//! and runs through the `serve` export in `rpc` mode on the head state. The
//! service answers with `socketSend` on the request's socket
//! ([`HttpSocket`]), then or later. If the context ends and the socket
//! closes without an answer, the node answers ([`HttpSocket::auto_reply`]):
//! with the failure if `serve` failed, itself if the target is under
//! `/native/` (the native endpoints, which is how `x-admin` decides who
//! reaches them), and otherwise with "service did not send a response".
//!
//! Everything here runs on the thread of the `Node` it is given: the
//! thread that owns the request's connection, a query worker, or the node
//! thread (native endpoints, upgrades to a WebSocket). The request's socket
//! lives in that thread's set until it is answered and closed, also when
//! the service keeps it and answers from another run on another thread
//! (`psinode_native::socket::SocketRouter`).

use crate::message::Charged;
use crate::message::{Peer, Request, Response};
use crate::node::{Level, Node, ShutdownArgs};
use crate::websocket::WebSocket;
use psibase::{
    AccountNumber, Action, HostConfigRow, HttpHeader, HttpReply, HttpRequest, HttpSocketInfo,
    MethodNumber, SocketInfo, TLSInfo, TransactionTrace,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::Writer;
use psinode_native::db_mode::DbMode;
use psinode_native::run_queue::exec_async_export;
use psinode_native::socket::{BlockStamp, HeadBlock, Socket, SocketBase};
use psinode_native::transaction_context::TransactionContext;
use psinode_native::usage::UsageField;
use psinode_native::{Error, Result};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

/// C++ `proxyServiceNum`.
pub fn proxy_service() -> AccountNumber {
    "x-http".parse().expect("a valid account name")
}

/// `sendFilesFlag` (`Rpc.hpp`): the bytes of a `socketSend` are an
/// `HttpFilesReply`.
pub const SEND_FILES_FLAG: u32 = 2;

/// The `Server` field. (The C++ sends Beast's version string; plan 2.12
/// lets it differ.)
pub const SERVER: &str = concat!("psinode-rs/", env!("CARGO_PKG_VERSION"));

/// C++ `http_status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HttpStatusFlags {
    pub slow: Option<bool>,
    pub startup: bool,
    pub shutdown: bool,
    pub needgenesis: bool,
    /// The node's producer has no consensus record on its chain and signs
    /// nothing until its wait is over (psinode `consensus_record.rs`,
    /// "The wait is visible"). How long is in the node's log, once a
    /// minute.
    pub record_wait: bool,
}

impl HttpStatusFlags {
    /// The JSON of an `http_status` is the list of the names of the states
    /// that are set: `["startup","needgenesis"]`.
    pub fn names(&self) -> Vec<&'static str> {
        let mut result = Vec::new();
        match self.slow {
            None => result.push("storage-pressure-unavailable"),
            Some(true) => result.push("slow"),
            Some(false) => {}
        }
        if self.startup {
            result.push("startup");
        }
        if self.shutdown {
            result.push("shutdown");
        }
        if self.needgenesis {
            result.push("needgenesis");
        }
        if self.record_wait {
            result.push("consensus-record-wait");
        }
        result
    }
}

/// What the I/O side reads of the configuration.
pub struct Limits {
    /// C++ `max_request_size`: the body limit.
    pub max_request_size: u64,
    /// C++ `idle_timeout_us`; negative: none.
    pub idle_timeout_us: AtomicI64,
    /// The `shutdown` state of [`HttpStatusFlags`], for the threads that
    /// are not the node thread (plan T32): replies stop offering
    /// keep-alive.
    pub shutdown: std::sync::atomic::AtomicBool,
}

/// The result of a native handler that can fail: the body, or the reason.
pub type NativeResult = std::result::Result<Vec<u8>, String>;
/// A native handler without a request body, that cannot fail (C++
/// `get_config_t`).
pub type NativeGet = Box<dyn Fn(&Node) -> Vec<u8>>;
/// A native handler of every target under a prefix: it is given what
/// follows the prefix and answers with bytes, or with nothing (404).
pub type NativeGetUnder = Box<dyn Fn(&Node, &[u8]) -> Option<Vec<u8>>>;
/// PSSZ `vector<SignedTransaction>` to a trace, or the reason (C++
/// `push_boot_t`).
pub type PushBoot = Box<dyn Fn(&Node, Vec<u8>) -> std::result::Result<TransactionTrace, String>>;
/// C++ `generic_json_t`: a body to a JSON body, or the reason.
pub type NativePost = Box<dyn Fn(&Node, Vec<u8>) -> NativeResult>;
/// Rust only: a body to a JSON reply, or the status and the reason.
pub type NativeAsk = Box<dyn Fn(&Node, Vec<u8>) -> std::result::Result<Vec<u8>, (u16, String)>>;
/// C++ `connect_t` (`unlock_keyring_t`, `lock_keyring_t`): a body to
/// nothing, or the reason.
pub type NativeCommand = Box<dyn Fn(&Node, Vec<u8>) -> Option<String>>;

/// C++ `get_pkcs11_tokens_t`: a JSON body, or the reason.
pub type NativeList = Box<dyn Fn(&Node) -> NativeResult>;
pub type OnHostConfig = Box<dyn Fn(&Node, &HostConfigRow)>;
/// How the reason of `HttpConfig::validate_host_config` starts when the
/// write is refused by a rule of the node (not because the document cannot
/// be read): the request that made the write is answered 403 with the
/// reason, where any other failure of a service is a 500.
pub const HOST_CONFIG_REFUSED: &str = "host config refused: ";
pub type OnShutdown = Box<dyn Fn(&Node, &ShutdownArgs)>;

/// C++ `http_config`: the limits, the status, and the callbacks into the
/// node behind the native endpoints. A callback that is `None` is an
/// endpoint this node does not have (the C++ tests the function objects
/// the same way for `push_boot`, `perf` and `metrics`; the key endpoints
/// are always set there).
pub struct HttpConfig {
    pub limits: Arc<Limits>,
    /// `tls-trustfile`: whom the node trusts when it connects with TLS
    /// (`tls::Connector`); none: the system's store.
    pub tls_trustfiles: Vec<std::path::PathBuf>,
    /// The connecting side of TLS, made when it is first needed (reading
    /// the system's store takes a while, and a node that makes no such
    /// connection does not need it), or at the start by a node that was
    /// given `tls-trustfile`, so that a file it cannot use stops it.
    pub tls_connector: std::sync::OnceLock<std::result::Result<Arc<crate::tls::Connector>, String>>,
    pub status: RefCell<HttpStatusFlags>,
    pub push_boot: Option<PushBoot>,
    pub get_perf: Option<NativeGet>,
    pub get_metrics: Option<NativeGet>,
    /// The node's log for `/native/admin/log` (`websocket::LogStream`).
    pub log_stream: Option<std::sync::Arc<crate::websocket::LogStream>>,
    /// Rust only: more streams of the node's binary, each served like the
    /// log's to a WebSocket at its target (the whole target, on the admin
    /// host).
    pub extra_streams: Vec<(&'static str, std::sync::Arc<crate::websocket::LogStream>)>,
    pub get_keys: Option<NativeGet>,
    pub new_key: Option<NativePost>,
    /// Rust only: `POST /native/admin/keys/prove`, the proof that this
    /// node holds the key of a claim (`psinode::producer`).
    pub prove_key: Option<NativeAsk>,
    pub unlock_keyring: Option<NativeCommand>,
    pub lock_keyring: Option<NativeCommand>,
    pub get_pkcs11_tokens: Option<NativeList>,
    /// Targets under `/native/` that the C++ node does not have, answered
    /// with `GET` and JSON (the node binary's own status report). Looked at
    /// after every target of the C++, so one of these can never take the
    /// place of one of those.
    pub extra_get: Vec<(&'static str, NativeGet)>,
    /// The same for every target that begins with a prefix, answered with
    /// `GET` and bytes (`application/octet-stream`). Looked at after
    /// `extra_get`.
    pub extra_get_under: Vec<(&'static str, NativeGetUnder)>,
    /// C++ `ForkDb::onSocketP2P` (`main.cpp:2358`): a WebSocket that
    /// `x-peers` made a peer connection is given to the node's peer
    /// manager. `None`: the node takes no peers through services, and a
    /// service that tries fails with "P2P not supported".
    pub socket_p2p: Option<Box<psinode_native::socket::SocketP2P>>,
    /// C++ `ForkDb::onChangeNextTransaction` (`main.cpp`): a service wrote
    /// the `nextTransaction` notification row (there are transactions for a
    /// producer to take). `None`: the node does not produce. Like
    /// `socket_p2p`, it is the node's part of the database callbacks, which
    /// [`crate::node::Node::new`] installs, all of them, once.
    pub next_transaction: Option<Box<dyn Fn()>>,
    /// The health recorder and its stream (`/native/admin/health/`,
    /// gofractally/psibase#2396). `None`: the node has none, and the
    /// targets are not found.
    pub health: Option<crate::health::Health>,
    /// C++ `ForkDb::onValidateHostConfig`: checks the bytes of a
    /// `HostConfigRow` before a service's write of it is stored; the error
    /// is the reason the write fails with. `None`: any row of the right
    /// format is stored.
    /// It is one function for every thread (`threads::LocalConfig` and
    /// `node::attach_block_thread` are given the same one).
    pub validate_host_config: Option<psinode_native::db::SharedValidateHostConfig>,
    /// A service changed the host configuration.
    pub on_host_config: Option<OnHostConfig>,
    /// A service asked the node to stop.
    pub on_shutdown: Option<OnShutdown>,
}

impl HttpConfig {
    /// The C++ node's values (`main.cpp:2093-2099`): bodies up to 20 MiB,
    /// `startup` and `needgenesis` set until the node says otherwise.
    pub fn new(idle_timeout_us: i64, slow: Option<bool>) -> HttpConfig {
        HttpConfig {
            limits: Arc::new(Limits {
                max_request_size: 20 * 1024 * 1024,
                idle_timeout_us: AtomicI64::new(idle_timeout_us),
                shutdown: std::sync::atomic::AtomicBool::new(false),
            }),
            tls_trustfiles: Vec::new(),
            tls_connector: std::sync::OnceLock::new(),
            status: RefCell::new(HttpStatusFlags {
                slow,
                startup: true,
                shutdown: false,
                needgenesis: true,
                record_wait: false,
            }),
            push_boot: None,
            get_perf: None,
            get_metrics: None,
            log_stream: None,
            extra_streams: Vec::new(),
            get_keys: None,
            new_key: None,
            prove_key: None,
            unlock_keyring: None,
            lock_keyring: None,
            get_pkcs11_tokens: None,
            extra_get: Vec::new(),
            extra_get_under: Vec::new(),
            socket_p2p: None,
            next_transaction: None,
            health: None,
            validate_host_config: None,
            on_host_config: None,
            on_shutdown: None,
        }
    }

    /// The native endpoints of a node that holds no keys, has no PKCS #11
    /// module and produces no block: what each answers when there is
    /// nothing behind it. The node binary replaces them with its own.
    ///
    /// * `keys`, `keys/devices`: an empty list;
    /// * a new key, `keys/unlock`, `keys/lock`, `push_boot`: refused with
    ///   the reason (after the request itself was checked as the C++
    ///   checks it);
    /// * `perf`: the C++ `Perf` object with the memory and task statistics
    ///   of the platform (`perf.rs`: macOS and Linux; null elsewhere) and no event
    ///   statistics; `metrics`: an empty OpenMetrics exposition.
    pub fn with_native_defaults(self) -> HttpConfig {
        // The thread that sets the node up is the one that runs the chain:
        // the `chain` group of the answer (`perf.rs`).
        self.with_native_defaults_for(crate::perf::current_thread_id())
    }

    /// [`HttpConfig::with_native_defaults`] on a thread that is not the one
    /// that runs the chain. `chain_thread`: that thread
    /// (`perf::current_thread_id` there).
    pub fn with_native_defaults_for(mut self, chain_thread: u64) -> HttpConfig {
        const NO_KEYS: &str = "this node holds no keys";
        self.get_keys = Some(Box::new(|_| b"[]".to_vec()));
        self.get_pkcs11_tokens = Some(Box::new(|_| Ok(b"[]".to_vec())));
        self.new_key = Some(Box::new(|_, _| Err(NO_KEYS.to_string())));
        self.unlock_keyring = Some(Box::new(|_, _| Some(NO_KEYS.to_string())));
        self.lock_keyring = Some(Box::new(|_, _| Some(NO_KEYS.to_string())));
        self.push_boot = Some(Box::new(|_, packed| {
            psio::from_pssz::<Vec<psibase::SignedTransaction>>(&packed)
                .map_err(|e| format!("exception: {e}"))?;
            Err("this node does not produce blocks".to_string())
        }));
        self.get_perf = Some(Box::new(move |node| {
            let timestamp = psinode_native::transaction_context::monotonic_nanos() / 1000;
            let memory = crate::perf::memory(&node.system.shared_database.directory());
            let tasks = crate::perf::tasks(chain_thread);
            let events = node
                .system
                .ui_events
                .borrow()
                .as_ref()
                .map(|hub| crate::perf::EventStats::of(hub));
            let waits = node
                .threads_status()
                .map(|status| crate::perf::QueryWaits::of(&status));
            let callback_failures = psinode_native::health::counters::callback_failures().totals();
            let mut json = crate::perf::json(
                timestamp,
                memory.as_ref(),
                tasks.as_deref(),
                events.as_ref(),
                waits.as_ref(),
                &callback_failures,
            );
            // Not in the C++: what the node's index threads did
            // (psinode-native/INDEX-THREADS.md). Absent on a node
            // without them.
            if let Some(threads) = node.system.index_threads.borrow().as_ref() {
                json.pop();
                json.extend_from_slice(b",\"indexThreads\":");
                json.extend_from_slice(threads.perf_json().as_bytes());
                json.push(b'}');
            }
            // Not in the C++: what became of the UI events that carry the
            // notify mark (`marked.rs`). Absent on a node that keeps no UI
            // events.
            if let Some(hub) = node.system.ui_events.borrow().as_ref() {
                let handoff = node.marked_handoff();
                let stats = crate::marked::MarkedStats::of(hub, handoff.as_deref());
                json.pop();
                json.extend_from_slice(b",\"marked\":");
                json.extend_from_slice(stats.json().as_bytes());
                json.push(b'}');
            }
            json
        }));
        // The usage totals per kind (C++ `write_om_usage`); the C++ node's
        // memory, task and event metrics before them are not here.
        self.get_metrics = Some(Box::new(|node| {
            let mut out = String::new();
            if let Some(meter) = node.system.usage.borrow().as_ref() {
                psinode_native::usage_meter::write_om_usage(&meter.totals(), &mut out);
            }
            out.push_str("# EOF\n");
            out.into_bytes()
        }));
        self
    }
}

fn remove_scheme(origin: &str) -> &str {
    match origin.find("://") {
        Some(pos) => &origin[pos + 3..],
        None => origin,
    }
}

/// C++ `split_port`: the host without its port.
fn split_port(host: &str) -> &str {
    if let Some(pos) = host.rfind(':') {
        if !host[pos..].contains(']') {
            return &host[..pos];
        }
    }
    host
}

fn parse_uri(uri: &str) -> (&str, &str) {
    let rest = if let Some(rest) = uri.strip_prefix("http://") {
        rest
    } else if let Some(rest) = uri.strip_prefix("https://") {
        rest
    } else {
        return ("", "");
    };
    let (authority, path) = match rest.find('/') {
        Some(pos) => (&rest[..pos], &rest[pos..]),
        None => (rest, "/"),
    };
    let host = match authority.find('@') {
        Some(pos) => &authority[pos + 1..],
        None => authority,
    };
    (host, path)
}

/// Returns the host and path for the request. See RFC 9112 § 3.2 and 3.3.
/// (A target that is not UTF-8 is carried as it is; see `handle_request`.)
pub fn parse_request_target(req: &Request) -> (String, Vec<u8>) {
    let target = &req.target;
    if target.starts_with(b"/") || target == b"*" {
        (req.headers.text("host").to_string(), target.clone())
    } else {
        // We are not a proxy, so we don't need to support authority-form
        match std::str::from_utf8(target) {
            Ok(text) => {
                let (host, path) = parse_uri(text);
                (host.to_string(), path.as_bytes().to_vec())
            }
            Err(_) => (String::new(), Vec::new()),
        }
    }
}

/// The block an answer was read at (gofractally/psibase#2357). Every reply
/// a service sends leaves with these two headers, set here and nowhere
/// else: a service cannot set or alter them.
pub const BLOCK_HEADER: &str = "Psibase-Block";
pub const BLOCK_ID_HEADER: &str = "Psibase-Block-Id";
/// On the answer of a request that was parked for a block
/// (gofractally/psibase#2425; `parking.rs`): how long, in milliseconds.
/// Set by the node and by nothing else: an answer that was not parked has
/// no such header.
pub const WAITED_HEADER: &str = "Psibase-Waited";

fn trim_ows(mut text: &[u8]) -> &[u8] {
    while let [b' ' | b'\t', rest @ ..] = text {
        text = rest;
    }
    while let [rest @ .., b' ' | b'\t'] = text {
        text = rest;
    }
    text
}

/// Whether a Cache-Control value lets a cache answer with this reply
/// later: `immutable`, `max-age` or `s-maxage`. Directive names are
/// case-insensitive and are separated by commas; a value follows `=`.
fn is_stored_reply(cache_control: &[u8]) -> bool {
    cache_control.split(|b| *b == b',').any(|directive| {
        let name = trim_ows(directive.split(|b| *b == b'=').next().unwrap_or(&[]));
        name.eq_ignore_ascii_case(b"immutable")
            || name.eq_ignore_ascii_case(b"max-age")
            || name.eq_ignore_ascii_case(b"s-maxage")
    })
}

/// Says which block a service's reply was read at: `head`, the head of the
/// run that sent it. Whatever the service put under either name is removed
/// first. A reply that a cache will give out again (see `is_stored_reply`)
/// and a 304, which stands for one, are not stamped: the stamp would be
/// read long after the block. Nor is a reply that no run sent (`head` is
/// `None`). The two names are added to what a page on another origin may
/// read, after whatever the service exposed.
pub fn stamp_block(res: &mut Response, head: Option<&BlockStamp>) {
    // A service can put a stamp on no reply, cached or not: the names are
    // removed whether or not the node then sets them.
    res.headers.erase(BLOCK_HEADER);
    res.headers.erase(BLOCK_ID_HEADER);
    let Some(head) = head else {
        return;
    };
    if res.status == 304 {
        return;
    }
    if res
        .headers
        .0
        .iter()
        .any(|f| f.name.eq_ignore_ascii_case("cache-control") && is_stored_reply(&f.value))
    {
        return;
    }
    let id: String = head.block_id.iter().map(|b| format!("{b:02x}")).collect();
    res.headers.set(BLOCK_HEADER, head.block_num.to_string());
    res.headers.set(BLOCK_ID_HEADER, id);

    let mut expose: Vec<u8> = Vec::new();
    let mut both = false;
    for field in res
        .headers
        .0
        .iter()
        .filter(|f| f.name.eq_ignore_ascii_case("access-control-expose-headers"))
    {
        let (mut num, mut hex) = (false, false);
        for name in field.value.split(|b| *b == b',') {
            let name = trim_ows(name);
            num = num || name.eq_ignore_ascii_case(BLOCK_HEADER.as_bytes());
            hex = hex || name.eq_ignore_ascii_case(BLOCK_ID_HEADER.as_bytes());
        }
        both = both || (num && hex);
        if !field.value.is_empty() {
            if !expose.is_empty() {
                expose.extend_from_slice(b", ");
            }
            expose.extend_from_slice(&field.value);
        }
    }
    if !both {
        if !expose.is_empty() {
            expose.extend_from_slice(b", ");
        }
        expose.extend_from_slice(format!("{BLOCK_HEADER}, {BLOCK_ID_HEADER}").as_bytes());
    }
    res.headers.set("Access-Control-Expose-Headers", expose);
}

/// Says that the request this answers was parked, and for how long, and
/// adds the name to what a page on another origin may read, after whatever
/// is exposed already (the stamp's names, the service's own).
pub fn set_waited(res: &mut Response, waited: std::time::Duration) {
    res.headers
        .set(WAITED_HEADER, waited.as_millis().to_string());
    let mut expose: Vec<u8> = Vec::new();
    let mut named = false;
    for field in res
        .headers
        .0
        .iter()
        .filter(|f| f.name.eq_ignore_ascii_case("access-control-expose-headers"))
    {
        named = named
            || field
                .value
                .split(|b| *b == b',')
                .any(|name| trim_ows(name).eq_ignore_ascii_case(WAITED_HEADER.as_bytes()));
        if !field.value.is_empty() {
            if !expose.is_empty() {
                expose.extend_from_slice(b", ");
            }
            expose.extend_from_slice(&field.value);
        }
    }
    if !named {
        if !expose.is_empty() {
            expose.extend_from_slice(b", ");
        }
        expose.extend_from_slice(WAITED_HEADER.as_bytes());
    }
    res.headers.set("Access-Control-Expose-Headers", expose);
}

fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// C++ `HttpReplyBuilder`: the replies the node writes itself, and what it
/// adds to a service's.
#[derive(Clone)]
pub struct HttpReplyBuilder {
    node: Weak<Node>,
    /// Set where there is no node ([`HttpReplyBuilder::detached`]).
    limits: Option<Arc<Limits>>,
    req_version: u8,
    req_keep_alive: bool,
    /// Whether replies tell the browser to use https for this host from
    /// now on: the connection is TLS and the host is not a localhost name.
    strict_transport: bool,
    /// Set when the request comes from a page that the node names as the
    /// reader of the answer (`sibling_page`). See `fix_sibling_cors`.
    sibling_origin: String,
    requested_headers: String,
}

/// A host as a request or an origin names it: the name in lower case, and
/// the port if one is given. `None`: not a name with at most a port (an
/// address in brackets, a port that is not a number, a user, a path).
fn name_and_port(authority: &str) -> Option<(String, Option<u16>)> {
    let (name, port) = match authority.rsplit_once(':') {
        Some((name, port)) => (name, Some(port.parse::<u16>().ok()?)),
        None => (authority, None),
    };
    let named = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_');
    named.then(|| (name.to_ascii_lowercase(), port))
}

/// `localhost` and the names under it: the names a browser takes as this
/// machine, where a page over plain HTTP is as good as one over TLS.
fn is_localhost_name(name: &str) -> bool {
    name == "localhost" || name.ends_with(".localhost")
}

/// The label of `name` when `name` is one label under `host`
/// (`tokens.net.example` under `net.example`: `tokens`). `host` itself
/// and a name two labels under it have none.
fn label_under<'a>(name: &'a str, host: &str) -> Option<&'a str> {
    let label = name.strip_suffix(host)?.strip_suffix('.')?;
    (!label.is_empty() && !label.contains('.')).then_some(label)
}

/// The pages that may ask any app's host: the Supervisor's, which acts for
/// the visitor in every app, and those of the node's own services (their
/// names begin with "x-", which no account's can). The same set as the
/// chain's HttpServer (`trustedSource`) and the page library
/// (`askedDirectly`, common-lib `rpc.ts`).
fn asks_any_host(label: &str) -> bool {
    label == "supervisor" || label.starts_with("x-")
}

/// The page that asked, when the node names it as the reader of the
/// answer, and the headers it asked to send: its origin as it gave it, or
/// "" for any other request.
///
/// A page is named only when all of this holds:
///
/// 1. it is a page of the Supervisor or of a node-local service: its
///    host is `supervisor.<host>` or `x-<...>.<host>` ([`asks_any_host`]);
/// 2. `<host>` is one of this node's own names (`hosts`, the node's
///    `--host`), and the host asked is another name one label under the
///    same one. The node's name itself is neither a page that is named
///    nor a host whose answers are rewritten;
/// 3. its origin is `https`, or `http` where its host is a localhost name
///    ([`is_localhost_name`]);
/// 4. its port is the port of the host asked. A port that is not given is
///    its scheme's (443, 80). For the host asked the scheme is `https`
///    where the node knows it (`secure`: the connection is TLS; or a
///    proxy in front says so); where it does not (a UNIX socket and no
///    word from a proxy), a host asked without a port is taken to be at
///    the default port of the page's own scheme.
///
/// A node-local service (`x-...`) that is asked answers for itself and
/// its answers are left alone.
fn sibling_page(req: &Request, secure: bool, hosts: &[String]) -> (String, String) {
    let nobody = || (String::new(), String::new());
    let origin = req.headers.text("origin");
    let Some((scheme, from)) = origin.split_once("://") else {
        return nobody();
    };
    let (Some((from, from_port)), Some((to, to_port))) =
        (name_and_port(from), name_and_port(req.headers.text("host")))
    else {
        return nobody();
    };
    let default_port = match scheme {
        "https" => 443,
        "http" if is_localhost_name(&from) => 80,
        _ => return nobody(),
    };
    let named = hosts.iter().any(|host| {
        let (Some(page), Some(asked)) = (label_under(&from, host), label_under(&to, host)) else {
            return false;
        };
        asks_any_host(page) && page != asked && !asked.starts_with("x-")
    });
    if !named {
        return nobody();
    }
    let asked_default = if secure || proxy_says_https(req) {
        443
    } else {
        default_port
    };
    if from_port.unwrap_or(default_port) != to_port.unwrap_or(asked_default) {
        return nobody();
    }
    (
        origin.to_string(),
        req.headers
            .text("access-control-request-headers")
            .to_string(),
    )
}

/// The node's host names as [`sibling_page`] is given them.
fn node_hosts() -> &'static [String] {
    NODE_HOSTS.get().map_or(&[][..], |hosts| &hosts[..])
}

impl HttpReplyBuilder {
    pub fn new(node: &Node, req: &Request, secure: bool) -> HttpReplyBuilder {
        let mut builder = HttpReplyBuilder {
            node: Rc::downgrade(&node.rc()),
            limits: None,
            req_version: req.version,
            req_keep_alive: req.keep_alive(),
            strict_transport: false,
            sibling_origin: String::new(),
            requested_headers: String::new(),
        };
        let host_field = req.headers.text("host");
        let host_only = |h: &str| h.split(':').next().unwrap_or("").to_string();
        if secure {
            let host = host_only(host_field);
            builder.strict_transport = host != "localhost" && !host.ends_with(".localhost");
        }
        (builder.sibling_origin, builder.requested_headers) =
            sibling_page(req, secure, node_hosts());
        builder
    }

    /// Plan T32: a builder for a reply that a thread writes without a
    /// node (a full queue, a query cut off). What a reply says about
    /// keep-alive comes from `limits`.
    pub fn detached(limits: Arc<Limits>, req: &Request, secure: bool) -> HttpReplyBuilder {
        let host_only = |h: &str| h.split(':').next().unwrap_or("").to_string();
        let host = host_only(req.headers.text("host"));
        HttpReplyBuilder {
            node: Weak::new(),
            limits: Some(limits),
            req_version: req.version,
            req_keep_alive: req.keep_alive(),
            strict_transport: secure && host != "localhost" && !host.ends_with(".localhost"),
            sibling_origin: String::new(),
            requested_headers: String::new(),
        }
    }

    /// The same, knowing the sibling page that asked (if one did): for
    /// the node's failure answers, which that page is to be able to read
    /// (`failure_for_sibling`).
    pub fn detached_for(limits: Arc<Limits>, req: &Request, secure: bool) -> HttpReplyBuilder {
        let mut builder = HttpReplyBuilder::detached(limits, req, secure);
        (builder.sibling_origin, builder.requested_headers) =
            sibling_page(req, secure, node_hosts());
        builder
    }

    fn base(&self, status: u16) -> Response {
        let mut res = Response::new(status, self.req_version);
        res.headers.set("Server", SERVER);
        res
    }

    /// Turns "any origin may read this" into "this sibling page may read
    /// this, with the visitor's cookie attached".
    pub fn fix_sibling_cors(&self, res: &mut Response) {
        if self.sibling_origin.is_empty() {
            return;
        }
        // Either "anyone", or this very page named by the service itself.
        match res.headers.get("access-control-allow-origin") {
            Some(allow) if allow == b"*" || allow == self.sibling_origin.as_bytes() => {}
            _ => return,
        }
        res.headers.set(
            "Access-Control-Allow-Origin",
            self.sibling_origin.as_bytes(),
        );
        res.headers.set("Access-Control-Allow-Credentials", "true");
        res.headers.insert("Vary", "Origin");
        // With credentials a browser reads "*" in these as a literal name.
        if let Some(h) = res.headers.get("access-control-allow-headers") {
            if h.contains(&b'*') && !self.requested_headers.is_empty() {
                res.headers.set(
                    "Access-Control-Allow-Headers",
                    self.requested_headers.as_bytes(),
                );
            }
        }
    }

    /// The node's own answer to a failed run of `serve`, made readable by
    /// the sibling page that asked (as `fix_sibling_cors` makes a
    /// service's answer): the service did not get to say who may read its
    /// answer, and without this a browser gives the page no status and no
    /// body, only its own error. Nobody else is named: no wildcard.
    pub fn failure_for_sibling(&self, res: &mut Response) {
        if self.sibling_origin.is_empty() {
            return;
        }
        res.headers.set(
            "Access-Control-Allow-Origin",
            self.sibling_origin.as_bytes(),
        );
        res.headers.set("Access-Control-Allow-Credentials", "true");
        res.headers.insert("Vary", "Origin");
    }

    fn set_cors(&self, res: &mut Response, allow_cors: bool) {
        if allow_cors {
            res.headers.set("Access-Control-Allow-Origin", "*");
            res.headers
                .set("Access-Control-Allow-Methods", "POST, GET, OPTIONS, HEAD");
            res.headers.set("Access-Control-Allow-Headers", "*");
        }
    }

    pub fn set_keep_alive(&self, res: &mut Response) {
        if self.strict_transport {
            res.headers.set(
                "Strict-Transport-Security",
                "max-age=31536000; includeSubDomains",
            );
        }
        let (shutdown, usec) = match self.node.upgrade() {
            Some(node) => (
                node.config.status.borrow().shutdown
                    || node.config.limits.shutdown.load(Ordering::Relaxed),
                node.config.limits.idle_timeout_us.load(Ordering::Relaxed),
            ),
            None => match &self.limits {
                Some(limits) => (
                    limits.shutdown.load(Ordering::Relaxed),
                    limits.idle_timeout_us.load(Ordering::Relaxed),
                ),
                None => (true, -1),
            },
        };
        let keep_alive = self.req_keep_alive && !shutdown;
        res.set_keep_alive(keep_alive);
        if keep_alive && usec >= 0 {
            res.headers
                .set("Keep-Alive", format!("timeout={}", usec / 1_000_000));
        }
    }

    pub fn method_not_allowed(
        &self,
        target: &[u8],
        method: &str,
        allowed_methods: &str,
        allow_cors: bool,
    ) -> Response {
        let mut res = self.base(405);
        res.headers.set("Content-Type", "text/html");
        res.headers.set("Allow", allowed_methods);
        self.set_cors(&mut res, allow_cors);
        self.set_keep_alive(&mut res);
        let mut body = b"The resource '".to_vec();
        body.extend_from_slice(target);
        body.extend_from_slice(b"' does not accept the method ");
        body.extend_from_slice(method.as_bytes());
        body.push(b'.');
        res.body = body;
        res
    }

    pub fn error_with(
        &self,
        status: u16,
        why: &[u8],
        allow_cors: bool,
        content_type: &str,
    ) -> Response {
        let mut res = self.base(status);
        res.headers.set("Content-Type", content_type);
        self.set_cors(&mut res, allow_cors);
        self.set_keep_alive(&mut res);
        res.body = why.to_vec();
        res
    }

    pub fn error(&self, status: u16, why: &str) -> Response {
        self.error_with(status, why.as_bytes(), false, "text/html")
    }

    pub fn not_found(&self, target: &[u8]) -> Response {
        let mut why = b"The resource '".to_vec();
        why.extend_from_slice(target);
        why.extend_from_slice(b"' was not found.");
        self.error_with(404, &why, false, "text/html")
    }

    pub fn bad_request(&self, why: &str) -> Response {
        self.error(400, why)
    }

    pub fn ok(&self, body: Vec<u8>, content_type: &str) -> Response {
        let mut res = self.base(200);
        res.headers.set("Content-Type", content_type);
        self.set_keep_alive(&mut res);
        res.body = body;
        res
    }

    pub fn ok_no_content(&self) -> Response {
        let mut res = self.base(200);
        self.set_keep_alive(&mut res);
        res
    }

    /// A service's reply (the callback `handle_request` gives the socket).
    /// `head`: the head block of the run that sent it.
    pub fn service_reply(&self, reply: HttpReply, head: Option<&BlockStamp>) -> Response {
        let mut res = self.base(reply.status);
        for h in &reply.headers {
            // A reply may set several cookies; any other header appears
            // once.
            if h.name.eq_ignore_ascii_case("set-cookie") {
                res.headers.insert(&h.name, h.value.as_bytes());
            } else {
                res.headers.set(&h.name, h.value.as_bytes());
            }
        }
        res.headers
            .set("Content-Type", reply.contentType.as_bytes());
        // Only the node says that a request was parked (`set_waited`).
        res.headers.erase(WAITED_HEADER);
        stamp_block(&mut res, head);
        self.fix_sibling_cors(&mut res);
        self.set_keep_alive(&mut res);
        res.body = reply.body;
        res
    }
}

/// What a connection is told when its request has been dealt with.
pub enum Outcome {
    Response(Response),
    /// The connection becomes a WebSocket: the handshake reply, then
    /// frames.
    Upgrade {
        response: Response,
        link: crate::websocket::WsLink,
    },
}

/// The body of the node's answer to a run of `serve` that failed
/// (doc/consensus/host-api.md, section 16). `service_abort`: the failure
/// is a service's own abort (`TransactionContext::service_abort`).
pub(crate) fn serve_refusal(error: &Error, service_abort: bool) -> Vec<u8> {
    let code = match error.cause() {
        Some(cause) => cause as u32,
        None if service_abort => 0,
        None => psinode_native::error::Cause::Node as u32,
    };
    psinode_native::error::serve_refusal(code, error.what())
}

/// Gives a request's outcome to its connection. Dropped without a call,
/// the connection is closed.
pub type ReplySender = Box<dyn FnOnce(Outcome)>;

/// C++ `HttpSocket`: the socket a service answers a request on.
pub struct HttpSocket {
    base: SocketBase,
    node: Weak<Node>,
    req: Rc<Request>,
    peer: Peer,
    builder: HttpReplyBuilder,
    reply: RefCell<Option<ReplySender>>,
    /// Whether `serve` failed, for the log.
    pub error: RefCell<Option<String>>,
    /// The node's answer to a run of `serve` that failed: the refusal of
    /// doc/consensus/host-api.md, section 16, as JSON.
    pub refusal: RefCell<Option<Vec<u8>>>,
}

/// What Beast's accept writes (as `accept_web_socket`), for a
/// WebSocket of the node's own.
fn accept_response(req: &Request) -> Response {
    let mut response = Response::new(101, req.version);
    response.headers.set("Upgrade", "websocket");
    response.headers.set("Connection", "upgrade");
    let key = req.headers.get("sec-websocket-key").unwrap_or(&[]);
    response.headers.set(
        "Sec-WebSocket-Accept",
        tokio_tungstenite::tungstenite::handshake::derive_accept_key(key.trim_ascii()),
    );
    response.headers.set("Server", SERVER);
    response
}

fn is_web_socket_handshake_reply(reply: &HttpReply) -> bool {
    let get = |name: &str| {
        reply
            .headers
            .iter()
            .find(|h| h.matches(name))
            .map(|h| h.value.as_bytes())
    };
    reply.status == 101
        && get("upgrade").is_some_and(|v| v.eq_ignore_ascii_case(b"websocket"))
        && get("connection").is_some_and(|v| v.eq_ignore_ascii_case(b"upgrade"))
}

/// C++ `isWebsocketUpgrade(req, reply)`: the request asks for a WebSocket
/// and the reply is the handshake that answers it.
fn is_websocket_upgrade(req: &Request, reply: &HttpReply) -> bool {
    if !req.is_upgrade() || !is_web_socket_handshake_reply(reply) {
        return false;
    }
    let Some(key) = req.headers.get("sec-websocket-key") else {
        return false;
    };
    // requestKey: 16 bytes of base64.
    let key = key.trim_ascii();
    if key.len() != 24 {
        return false;
    }
    let accept = tokio_tungstenite::tungstenite::handshake::derive_accept_key(key);
    let reply_accept = reply
        .headers
        .iter()
        .find(|h| h.matches("Sec-WebSocket-Accept"))
        .map(|h| h.value.as_bytes());
    if reply_accept != Some(accept.as_bytes()) {
        return false;
    }
    // Check that the subprotocol is valid if it exists
    if let Some(protocol) = reply
        .headers
        .iter()
        .find(|h| h.matches("Sec-WebSocket-Protocol"))
    {
        let offered = req
            .headers
            .0
            .iter()
            .filter(|f| f.name.eq_ignore_ascii_case("sec-websocket-protocol"))
            .flat_map(|f| f.value.split(|b| *b == b','))
            .any(|p| p.trim_ascii() == protocol.value.as_bytes());
        if !offered {
            return false;
        }
    }
    // No extension is negotiated by this node.
    !reply
        .headers
        .iter()
        .any(|h| h.matches("Sec-WebSocket-Extensions"))
}

impl HttpSocket {
    fn new(node: &Rc<Node>, req: Rc<Request>, peer: Peer, reply: ReplySender) -> Rc<HttpSocket> {
        let builder = HttpReplyBuilder::new(node, &req, peer.secure);
        Rc::new(HttpSocket {
            base: SocketBase::new(),
            node: Rc::downgrade(node),
            req,
            peer,
            builder,
            reply: RefCell::new(Some(reply)),
            error: RefCell::new(None),
            refusal: RefCell::new(None),
        })
    }

    /// Whether the request has been answered (C++ `replySent`).
    pub fn reply_sent(&self) -> bool {
        self.reply.borrow().is_none()
    }

    fn send_outcome(&self, mut outcome: Outcome) {
        if let Some(reply) = self.reply.borrow_mut().take() {
            if let Some(node) = self.node.upgrade() {
                node.work.count(crate::node::Work::Replies);
            }
            // Usage metering: the reply belongs to this request's
            // identity, whatever the connection is doing by now.
            match &mut outcome {
                Outcome::Response(response) | Outcome::Upgrade { response, .. } => {
                    response.usage = Charged(self.base.usage());
                }
            }
            reply(outcome);
        }
    }

    fn auto_close_impl(&self, message: &str) {
        // A write of the host configuration that the node refuses by rule
        // (`HttpConfig::validate_host_config`) is the caller's doing, not a
        // failure of the node: 403.
        let status = if message.starts_with(HOST_CONFIG_REFUSED) {
            403
        } else {
            500
        };
        let mut response = self.builder.error(status, message);
        self.builder.failure_for_sibling(&mut response);
        self.send_outcome(Outcome::Response(response));
    }

    /// The node's own answer to a request no service answered.
    fn auto_reply(&self, message: Option<String>) {
        let (_, target) = parse_request_target(&self.req);
        match message {
            None if target.starts_with(b"/native/") => {
                let Some(node) = self.node.upgrade() else {
                    return;
                };
                if let Err(e) = self.handle_native_request(&node) {
                    self.auto_close_impl(&format!("exception: {e}"));
                }
            }
            // A run of `serve` that failed: who failed it and with what
            Some(message)
                if !message.starts_with(HOST_CONFIG_REFUSED) && self.refusal.borrow().is_some() =>
            {
                let body = self.refusal.borrow_mut().take().expect("checked");
                let mut response = self
                    .builder
                    .error_with(500, &body, false, "application/json");
                self.builder.failure_for_sibling(&mut response);
                self.send_outcome(Outcome::Response(response));
            }
            message => self.auto_close_impl(
                message
                    .as_deref()
                    .unwrap_or("service did not send a response"),
            ),
        }
    }

    /// A reply whose body is parts of files in the node's file store
    /// (`HttpFilesReply`: the reply, the service whose files they are, and
    /// the stretches: file, offset, length). The headers come from the
    /// service; the bytes go from the files to the connection without
    /// passing through a service, a piece at a time, the stretches in
    /// order, as one body with one length.
    ///
    /// Every stretch is checked before the first byte is sent: there is
    /// at least one and at most [`FileBody::MAX_PARTS`]; each file is the
    /// service's and is there (`404`); each stretch is inside its file,
    /// and the lengths add up (`500`). A stretch of no bytes is allowed: a
    /// file may be empty. Nothing is cut down to fit.
    fn send_files(&self, data: &[u8], head: Option<&BlockStamp>) -> Result<()> {
        use crate::message::{FileBody, FilePart};
        if self.reply_sent() {
            return Ok(());
        }
        type HttpFilesReply = (HttpReply, AccountNumber, Vec<(String, u64, u64)>);
        let (reply, service, stretches): HttpFilesReply =
            psio::from_pssz(data).map_err(|e| Error::msg(format!("HttpFilesReply: {e}")))?;
        let fail = |status: u16, message: &str| {
            // The node's own words: no state was read for them
            self.send_outcome(Outcome::Response(self.builder.service_reply(
                HttpReply {
                    status,
                    contentType: "text/plain".into(),
                    body: message.as_bytes().to_vec(),
                    headers: Vec::new(),
                },
                None,
            )));
        };
        if reply.status < 200 || reply.status > 599 {
            fail(500, "Invalid status code");
            return Ok(());
        }
        if stretches.is_empty() || stretches.len() > FileBody::MAX_PARTS {
            fail(500, "A reply from files names 1 to 1024 stretches");
            return Ok(());
        }
        let store = self
            .node
            .upgrade()
            .and_then(|node| node.system.files.borrow().clone());
        let mut parts = Vec::with_capacity(stretches.len());
        for (name, offset, length) in stretches {
            let found = store
                .as_ref()
                .and_then(|store| store.located(service, name.as_bytes()));
            let Some((path, size)) = found else {
                fail(404, "The file is not on this node");
                return Ok(());
            };
            if offset > size || length > size - offset {
                fail(500, "The file is shorter than expected");
                return Ok(());
            }
            parts.push(FilePart {
                path,
                offset,
                length,
            });
        }
        let Some(body) = FileBody::new(parts) else {
            fail(500, "The stretches are longer than a reply can be");
            return Ok(());
        };
        let no_type = reply.contentType.is_empty();
        let mut response = self.builder.service_reply(
            HttpReply {
                body: Vec::new(),
                ..reply
            },
            head,
        );
        if no_type {
            response.headers.erase("Content-Type");
        }
        response.file = Some(Box::new(body));
        self.send_outcome(Outcome::Response(response));
        Ok(())
    }

    /// A reply whose body is rows of the state (`rows.rs`): the first row
    /// that will be sent is read here, so that a row that is not there is
    /// a `500` and not a reply that stops.
    fn send_rows(
        &self,
        reply: HttpReply,
        plan: crate::rows::Plan,
        head: Option<&BlockStamp>,
    ) -> Result<()> {
        use crate::rows::{Plan, RowsBody};
        let mut response = self.builder.service_reply(reply, head);
        match plan {
            Plan::Bare { status, set } => crate::rows::apply(&mut response, status, &set),
            Plan::Rows {
                status,
                set,
                length,
                parts,
            } => {
                let Some(node) = self.node.upgrade() else {
                    return Ok(());
                };
                let shared = &node.system.shared_database;
                let body = RowsBody {
                    length,
                    parts,
                    db: Some(shared.share()),
                };
                if !body.parts.is_empty() {
                    if let Err(e) =
                        body.read_part(0, &|db, key| crate::rows::read_row(shared, db, key))
                    {
                        log::error!(target: "http", "FAULT: {e}");
                        self.send_outcome(Outcome::Response(self.builder.service_reply(
                            HttpReply {
                                status: 500,
                                contentType: "text/plain".into(),
                                body: e.into_bytes(),
                                headers: Vec::new(),
                            },
                            None,
                        )));
                        return Ok(());
                    }
                }
                crate::rows::apply(&mut response, status, &set);
                response.rows = Some(body);
            }
        }
        self.send_outcome(Outcome::Response(response));
        Ok(())
    }

    fn accept_web_socket(&self, writer: &Writer, result: HttpReply) -> Result<()> {
        let Some(node) = self.node.upgrade() else {
            return Ok(());
        };
        if node.thread {
            // A WebSocket lives on the node thread, and a request that asks
            // for one is given to it before it runs
            // (`threads::is_node_request`): this cannot be reached.
            return Err(Error::msg(
                "a WebSocket is accepted on the thread of the WebSockets",
            ));
        }
        let SocketInfo::HttpSocketInfo(info) = self.info() else {
            unreachable!("an HttpSocket's info");
        };
        let lock = node.sockets.lock_close(self);
        if !lock.is_held() {
            return Ok(());
        }
        // C++ `toWebSocketInfo(HttpSocketInfo&&)`
        let (socket, link) = WebSocket::new(&node, info.endpoint, info.tls, lock);
        node.sockets
            .replace(writer, self, socket.clone() as Rc<dyn Socket>)?;
        // What Beast's accept writes, then the service's headers
        // (`websocket::stream_base::decorator`).
        let mut response = accept_response(&self.req);
        for h in &result.headers {
            if h.matches("Sec-WebSocket-Accept")
                || h.matches("Upgrade")
                || h.matches("Sec-WebSocket-Extensions")
            {
                // Set above
            } else if h.matches("Connection") {
                // Connection may contain additional tokens besides upgrade
                response.headers.set("Connection", h.value.as_bytes());
            } else if h.matches(BLOCK_HEADER) || h.matches(BLOCK_ID_HEADER) {
                // Only the node says which block an answer was read at, and
                // an upgrade is not one
            } else {
                response.headers.insert(&h.name, h.value.as_bytes());
            }
        }
        self.send_outcome(Outcome::Upgrade { response, link });
        Ok(())
    }

    /// `GET /native/admin/health/stream`: the connection becomes a
    /// WebSocket of the node's own (no service holds it, and it is not in
    /// the socket set). The sampler thread sends it the backfill and what
    /// follows; nothing of the stream runs on this thread after this.
    fn accept_health_stream(&self, node: &Rc<Node>, health: &crate::health::Health) {
        let (sink, link) = crate::websocket::stream_link(
            node,
            crate::websocket::MAX_HEALTH_PENDING_BYTES,
            health.stream_idle_ms(),
        );
        let response = accept_response(&self.req);
        // Frames wait in the connection's queue until it has written the
        // handshake reply.
        health.service.subscribe(sink);
        self.send_outcome(Outcome::Upgrade { response, link });
    }

    /// `GET /native/admin/health/range?from=&to=&points=`. The request is
    /// checked here; the ring is read and reduced on the sampler thread
    /// (a week of records is 232 MB to read), and the answer comes back to
    /// this thread as a job.
    fn answer_health_range(&self, node: &Rc<Node>, health: &crate::health::Health, query: &[u8]) {
        let builder = &self.builder;
        let send = |res: Response| self.send_outcome(Outcome::Response(res));
        let mut values: [Option<u64>; 3] = [None; 3];
        for pair in query.split(|b| *b == b'&').filter(|pair| !pair.is_empty()) {
            let (name, value) = match pair.iter().position(|b| *b == b'=') {
                Some(at) => (&pair[..at], &pair[at + 1..]),
                None => (pair, &pair[pair.len()..]),
            };
            let Some(which) = [b"from".as_slice(), b"to", b"points"]
                .iter()
                .position(|n| *n == name)
            else {
                return send(builder.error(400, &format!("Unknown parameter {}", lossy(name))));
            };
            // Decimal digits only.
            let number = std::str::from_utf8(value)
                .ok()
                .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|v| v.parse::<u64>().ok());
            let Some(number) = number else {
                return send(
                    builder.error(400, &format!("{} must be a whole number", lossy(name))),
                );
            };
            if values[which].replace(number).is_some() {
                return send(builder.error(400, &format!("{} is given twice", lossy(name))));
            }
        }
        let [Some(from), Some(to), Some(points)] = values else {
            return send(builder.error(400, "from, to and points are required"));
        };
        let plan = match psinode_native::health::reduce::plan(from, to, points, health.range_span())
        {
            Ok(plan) => plan,
            Err(why) => return send(builder.error(400, why)),
        };
        let Some(executor) = health.executor().cloned() else {
            return send(builder.error(503, "The node is starting"));
        };
        let Some(reply) = self.reply.borrow_mut().take() else {
            return;
        };
        let builder = self.builder.clone();
        let usage = self.base.usage();
        let id = node.defer(Box::new(move |answer| {
            let mut response = match answer {
                Ok(body) => builder.ok(body, "application/octet-stream"),
                Err(why) => builder.error(500, &why),
            };
            response.usage = Charged(usage);
            reply(Outcome::Response(response));
        }));
        health.service.range(
            plan,
            Box::new(move |answer| {
                executor.post(Box::new(move |node| node.finish_deferred(id, answer)));
            }),
        );
    }

    /// The native endpoints (`handle_request.cpp:716-870`).
    fn handle_native_request(&self, node: &Rc<Node>) -> Result<()> {
        let req = &self.req;
        let builder = &self.builder;
        let config = &node.config;
        let (req_host, req_target) = parse_request_target(req);
        let send = |res: Response| self.send_outcome(Outcome::Response(res));
        let method_not_allowed =
            |allowed: &str| builder.method_not_allowed(&req.target, &req.method, allowed, false);
        // Used for requests that are not subject to CORS such as websockets
        let forbid_cross_origin = || {
            if let Some(origin) = req.headers.get("origin") {
                let origin = lossy(origin);
                if origin == "null" || remove_scheme(&origin) != req_host {
                    send(builder.error(400, "Cross origin request refused"));
                    return true;
                }
            }
            false
        };
        let json_content_type = req.headers.text("content-type") == "application/json";
        let unsupported_json = || builder.error(415, "Content-Type must be application/json\n");

        // The node's own addresses are an admin's. Who is one is x-admin's
        // to say, and it says so of this request by an `AdminSocketRow`
        // once its check has passed. A request that no service answered
        // and that was not said to be an admin's is refused here, whatever
        // the reason nobody said so (x-admin not installed, not registered
        // with x-http, or not asked).
        if !self.base.said_admin() {
            send(builder.error(401, "Not authorized"));
            return Ok(());
        }

        if let (Some(health), Some(rest)) = (
            &config.health,
            req_target.strip_prefix(b"/native/admin/health/".as_slice()),
        ) {
            let (name, query) = match rest.iter().position(|b| *b == b'?') {
                Some(at) => (&rest[..at], &rest[at + 1..]),
                None => (rest, &rest[rest.len()..]),
            };
            match name {
                b"stream" => {
                    if req.method != "GET" {
                        send(method_not_allowed("GET"));
                    } else if !req.is_upgrade() {
                        send(builder.error(
                            400,
                            "The health stream is a WebSocket: an upgrade is required",
                        ));
                    } else if !forbid_cross_origin() {
                        self.accept_health_stream(node, health);
                    }
                }
                b"range" => {
                    if req.method != "GET" {
                        send(method_not_allowed("GET"));
                    } else {
                        self.answer_health_range(node, health, query);
                    }
                }
                b"recorder" => {
                    let body = |enabled: bool| format!("{{\"enabled\":{enabled}}}").into_bytes();
                    if req.method == "GET" {
                        send(builder.ok(body(health.service.enabled()), "application/json"));
                    } else if req.method == "PUT" {
                        if !json_content_type {
                            send(unsupported_json());
                            return Ok(());
                        }
                        let wanted = serde_json::from_slice::<serde_json::Value>(&req.body)
                            .ok()
                            .and_then(|v| {
                                v.as_object()
                                    .filter(|o| o.len() == 1)?
                                    .get("enabled")?
                                    .as_bool()
                            });
                        match wanted {
                            // The sampler thread makes or removes the
                            // ring; the setting goes to the config file.
                            Some(enabled) => match health.set_recorder(enabled) {
                                Ok(change) => {
                                    let mut text = format!("{{\"enabled\":{enabled}");
                                    if change.removed {
                                        text.push_str(",\"removed\":true");
                                    }
                                    if !change.persisted {
                                        text.push_str(",\"persisted\":false");
                                    }
                                    text.push('}');
                                    send(builder.ok(text.into_bytes(), "application/json"));
                                }
                                Err(why) => send(builder.error(409, why)),
                            },
                            None => send(builder.error(
                                400,
                                "The body must be {\"enabled\":true} or {\"enabled\":false}",
                            )),
                        }
                    } else {
                        send(method_not_allowed("GET, PUT"));
                    }
                }
                // The constants of the format and the store's sizes
                // (`psinode_native::health::info`).
                b"info" => {
                    if req.method != "GET" {
                        send(method_not_allowed("GET"));
                    } else {
                        match health.info() {
                            Some(body) => send(builder.ok(body.into_bytes(), "application/json")),
                            None => send(builder.error(503, "The store's sizes are not known")),
                        }
                    }
                }
                _ => send(builder.not_found(&req.target)),
            }
            return Ok(());
        }

        match req_target.as_slice() {
            b"/native/admin/push_boot" if config.push_boot.is_some() => {
                if req.method != "POST" {
                    send(method_not_allowed("POST"));
                    return Ok(());
                }
                if let Some(content_type) = req.headers.get("content-type") {
                    if content_type != b"application/octet-stream" {
                        send(builder.error(415, "Content-Type must be application/octet-stream\n"));
                        return Ok(());
                    }
                }
                if forbid_cross_origin() {
                    return Ok(());
                }
                let push_boot = config.push_boot.as_ref().expect("checked");
                send(match push_boot(node, req.body.clone()) {
                    // (C++ runNativeHandlerJson: a value without a text is
                    // an error reply, not a failure of the node.)
                    Ok(trace) => match psio::try_to_ijson(&trace) {
                        Ok(text) => builder.ok(text.into_bytes(), "application/json"),
                        Err(e) => builder.error(500, &e.to_string()),
                    },
                    Err(e) => builder.error(500, &e),
                });
            }
            b"/native/admin/status" => {
                if req.method == "GET" {
                    let mut status = *config.status.borrow();
                    if status.needgenesis && !need_genesis(node)? {
                        status.needgenesis = false;
                        *config.status.borrow_mut() = status;
                    }
                    let body = serde_json::to_vec(&status.names()).expect("a list of names");
                    send(builder.ok(body, "application/json"));
                } else {
                    send(method_not_allowed("GET"));
                }
            }
            b"/native/admin/perf" if config.get_perf.is_some() => {
                if req.method != "GET" {
                    send(method_not_allowed("GET"));
                    return Ok(());
                }
                let get = config.get_perf.as_ref().expect("checked");
                send(builder.ok(get(node), "application/json"));
            }
            b"/native/admin/metrics" if config.get_metrics.is_some() => {
                if req.method != "GET" {
                    send(method_not_allowed("GET"));
                    return Ok(());
                }
                let get = config.get_metrics.as_ref().expect("checked");
                send(builder.ok(
                    get(node),
                    "application/openmetrics-text; version=1.0.0; charset=utf-8",
                ));
            }
            b"/native/admin/log" if req.is_upgrade() => {
                if forbid_cross_origin() {
                    return Ok(());
                }
                // The log stream is the node binary's (it owns the log).
                match &config.log_stream {
                    Some(log) => {
                        let link = crate::websocket::log_link(node, log);
                        self.send_outcome(Outcome::Upgrade {
                            response: accept_response(&self.req),
                            link,
                        });
                    }
                    None => send(builder.not_found(&req.target)),
                }
            }
            target
                if req.is_upgrade()
                    && config
                        .extra_streams
                        .iter()
                        .any(|(at, _)| at.as_bytes() == target) =>
            {
                if forbid_cross_origin() {
                    return Ok(());
                }
                let (_, stream) = config
                    .extra_streams
                    .iter()
                    .find(|(at, _)| at.as_bytes() == target)
                    .expect("checked");
                let link = crate::websocket::log_link(node, stream);
                self.send_outcome(Outcome::Upgrade {
                    response: accept_response(&self.req),
                    link,
                });
            }
            b"/native/admin/keys" => {
                if req.method == "GET" {
                    match &config.get_keys {
                        Some(get) => send(builder.ok(get(node), "application/json")),
                        None => send(builder.not_found(&req.target)),
                    }
                } else if req.method == "POST" {
                    if !json_content_type {
                        send(unsupported_json());
                        return Ok(());
                    }
                    match &config.new_key {
                        Some(new_key) => send(match new_key(node, req.body.clone()) {
                            Ok(body) => builder.ok(body, "application/json"),
                            Err(e) => builder.error(500, &e),
                        }),
                        None => send(builder.not_found(&req.target)),
                    }
                } else {
                    send(method_not_allowed("GET, POST"));
                }
            }
            b"/native/admin/keys/prove" => {
                if req.method != "POST" {
                    send(method_not_allowed("POST"));
                    return Ok(());
                }
                if !json_content_type {
                    send(unsupported_json());
                    return Ok(());
                }
                match &config.prove_key {
                    Some(prove) => send(match prove(node, req.body.clone()) {
                        Ok(body) => builder.ok(body, "application/json"),
                        Err((status, why)) => builder.error(status, &why),
                    }),
                    None => send(builder.not_found(&req.target)),
                }
            }
            b"/native/admin/keys/devices" => {
                // (The C++ goes on to the handler after answering 405 and
                // sends a second response; the first is what the client
                // gets. `NOTES.md`, "In the C++".)
                if req.method != "GET" {
                    send(method_not_allowed("GET"));
                    return Ok(());
                }
                match &config.get_pkcs11_tokens {
                    Some(get) => send(match get(node) {
                        Ok(body) => builder.ok(body, "application/json"),
                        Err(e) => builder.error(500, &e),
                    }),
                    None => send(builder.not_found(&req.target)),
                }
            }
            b"/native/admin/keys/unlock" | b"/native/admin/keys/lock" => {
                if req.method != "POST" {
                    send(method_not_allowed("POST"));
                    return Ok(());
                }
                if !json_content_type {
                    send(unsupported_json());
                    return Ok(());
                }
                let handler = if req_target == b"/native/admin/keys/unlock" {
                    &config.unlock_keyring
                } else {
                    &config.lock_keyring
                };
                match handler {
                    Some(handler) => send(match handler(node, req.body.clone()) {
                        Some(e) => builder.error(500, &e),
                        None => builder.ok_no_content(),
                    }),
                    None => send(builder.not_found(&req.target)),
                }
            }
            target => match config
                .extra_get
                .iter()
                .find(|(name, _)| name.as_bytes() == target)
            {
                Some((_, get)) if req.method == "GET" => {
                    send(builder.ok(get(node), "application/json"))
                }
                Some(_) => send(method_not_allowed("GET")),
                None => match config
                    .extra_get_under
                    .iter()
                    .find(|(prefix, _)| target.starts_with(prefix.as_bytes()))
                {
                    Some((prefix, get)) if req.method == "GET" => {
                        match get(node, &target[prefix.len()..]) {
                            Some(bytes) => send(builder.ok(bytes, "application/octet-stream")),
                            None => send(builder.not_found(&req.target)),
                        }
                    }
                    Some(_) => send(method_not_allowed("GET")),
                    None => send(builder.not_found(&req.target)),
                },
            },
        }
        Ok(())
    }
}

/// C++ `SharedState::needGenesis`: the head state has no head block.
fn need_genesis(node: &Node) -> Result<bool> {
    use psinode_native::db::Database;
    let shared = &node.system.shared_database;
    let db = Database::new(shared.clone(), shared.get_head());
    let _session = db.start_read()?;
    let status =
        db.kv_get::<psibase::StatusRow, _>(psibase::StatusRow::DB, &psibase::status_key())?;
    Ok(!status.is_some_and(|s| s.head.is_some()))
}

impl Socket for HttpSocket {
    fn base(&self) -> &SocketBase {
        &self.base
    }
    fn can_auto_close(&self) -> bool {
        true
    }
    fn info(&self) -> SocketInfo {
        SocketInfo::HttpSocketInfo(HttpSocketInfo {
            endpoint: self.peer.endpoint.clone(),
            tls: self.peer.secure.then_some(TLSInfo {}),
        })
    }
    fn send(self: Rc<Self>, writer: &Writer, data: &[u8], flags: u32) -> Result<()> {
        self.send_at(writer, data, flags, None)
    }
    /// The reply of a service. It is stamped with the head of the run that
    /// is sending it, which is a later run than the one the request
    /// arrived in if the reply was deferred (gofractally/psibase#2357).
    fn send_at(
        self: Rc<Self>,
        writer: &Writer,
        data: &[u8],
        flags: u32,
        head_of_run: Option<HeadBlock<'_>>,
    ) -> Result<()> {
        if flags != SEND_FILES_FLAG && flags != 0 {
            return Err(Error::msg(format!("Invalid flags for HttpSocket: {flags}")));
        }
        let head = match head_of_run {
            Some(head_of_run) if !self.reply_sent() => head_of_run(),
            _ => None,
        };
        if flags == SEND_FILES_FLAG {
            return self.send_files(data, head.as_ref());
        }
        if self.reply_sent() {
            return Ok(());
        }
        let mut result: HttpReply =
            psio::from_pssz(data).map_err(|e| Error::msg(format!("HttpReply: {e}")))?;
        // A body that is rows of the state (gofractally/psibase#2431).
        match crate::rows::plan(&self.req, &mut result) {
            Ok(None) => {}
            Ok(Some(plan)) => return self.send_rows(result, plan, head.as_ref()),
            Err(e) => {
                log::warn!(target: "http", "{e}");
                self.send_outcome(Outcome::Response(self.builder.service_reply(
                    HttpReply {
                        status: 500,
                        contentType: "text/plain".into(),
                        body: e.into_bytes(),
                        headers: Vec::new(),
                    },
                    None,
                )));
                return Ok(());
            }
        }
        if result.status == 101 {
            if is_websocket_upgrade(&self.req, &result) {
                self.accept_web_socket(writer, result)
            } else {
                self.auto_close_impl("Invalid protocol upgrade");
                Err(Error::msg("Invalid protocol upgrade"))
            }
        } else if result.status < 200 || result.status > 599 {
            self.auto_close_impl("Invalid status code");
            Err(Error::msg("Invalid status code"))
        } else {
            self.send_outcome(Outcome::Response(
                self.builder.service_reply(result, head.as_ref()),
            ));
            Ok(())
        }
    }
    fn on_close(self: Rc<Self>, message: Option<String>) {
        let Some(node) = self.node.upgrade() else {
            return;
        };
        node.post_local(Box::new(move |node| {
            call_close(node, &*self);
            if !self.reply_sent() {
                self.auto_reply(message);
            }
        }));
    }
    /// The node is stopping and this request was not answered: it is told
    /// so (`packages/system/Transact/PUSH-LEVELS.md`, N5), not cut. What
    /// it waited for may still happen.
    fn abandon(&self) {
        self.reply.borrow_mut().take();
    }
    fn end_wait(&self) {
        if self.reply_sent() {
            return;
        }
        self.send_outcome(Outcome::Response(self.builder.service_reply(
            HttpReply {
                status: 503,
                contentType: "application/json".into(),
                body: WAIT_ENDED.as_bytes().to_vec(),
                headers: Vec::new(),
            },
            None,
        )));
    }
}

/// What a request the node held is answered when the node stops.
pub const WAIT_ENDED: &str = r#"{"outcome":"wait_ended","error":"the node is stopping and ends this request with its outcome unknown; what it waited for may still happen. Ask again, or push the same transaction again, to learn what became of it."}"#;

/// `close.cpp`: a socket has closed. If the service asked to be told,
/// `x-http::close(socket)` runs; then the socket leaves the set.
pub fn call_close(node: &Rc<Node>, socket: &dyn Socket) {
    let id = socket.base().id.get();
    if socket.base().notify_close.get() {
        // Usage metering: the wall clock of the close handler
        let usage = socket.base().usage();
        let usage_start = std::time::Instant::now();
        let result = (|| -> Result<()> {
            let bc = BlockContext::new(
                &node.system,
                node.system.shared_database.get_head(),
                node.writer.clone(),
                true,
            )?;
            bc.start(None, AccountNumber::default(), 0, 0)?;
            *bc.usage.borrow_mut() = usage.clone();
            let action = Action {
                sender: AccountNumber::default(),
                service: proxy_service(),
                method: MethodNumber::default(),
                rawData: psio::to_pssz(&(id,)),
            };
            exec_async_export(&bc, psizam::engine::EntryPoint::Close, action).1
        })();
        if let Some(usage) = &usage {
            usage.add_time(UsageField::RequestNs, usage_start.elapsed());
        }
        match result {
            Ok(()) => node.log(Level::Debug, "x-http::close succeeded"),
            // While the node stops, a service that wants to open a
            // connection in its close handler (x-peers dials a peer that
            // went away again) is refused: that is not worth a warning.
            Err(e) if node.closing.get() => {
                node.log(Level::Debug, &format!("x-http::close failed: {e}"))
            }
            Err(e) => node.log(Level::Warning, &format!("x-http::close failed: {e}")),
        }
    }
    if let Err(e) = node.sockets.remove_socket(&node.writer, socket) {
        node.log(Level::Warning, &format!("removing socket {id}: {e}"));
    }
}

fn is_private_header(name: &str) -> bool {
    // Private HTTP headers that are not forwarded to wasm
    name.eq_ignore_ascii_case("proxy-authorization")
}

/// C++ `handle_request`: answers `req`, now or later, through `reply`.
///
/// On a thread's node ([`Node::new_thread`]) the caller holds the reply
/// back until the run has ended, and decides then what becomes of the
/// request's socket (`Node::last_socket`): see `threads.rs`.
/// Set by a node that serves nothing over plain HTTP on a port
/// (`psinode/VAULT.md`, section 8a): the port of its HTTPS listener plus
/// one, 0 while unset. A request that came over plain HTTP on TCP is then
/// answered with a redirect to the same host and target over HTTPS, and
/// nothing else. (A UNIX socket is no port and is served.)
pub static PLAIN_HTTP_REDIRECTS_TO: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);

/// The redirect of [`PLAIN_HTTP_REDIRECTS_TO`], if this request gets one.
fn plain_http_redirect(req: &Request, peer: &Peer, builder: &HttpReplyBuilder) -> Option<Response> {
    let port = PLAIN_HTTP_REDIRECTS_TO.load(std::sync::atomic::Ordering::Relaxed);
    let over_tcp = !matches!(
        peer.endpoint,
        Some(psibase::SocketEndpoint::LocalEndpoint(_)) | None
    );
    if port == 0 || peer.secure || !over_tcp {
        return None;
    }
    let (req_host, req_target) = parse_request_target(req);
    let host = split_port(&req_host);
    // Only to a name that can be one: nothing of the request is put in the
    // answer's head but letters, digits, `-`, `.` and a target without
    // control characters.
    let named = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    let plain = !req_target.is_empty() && req_target.iter().all(|b| (0x21..0x7f).contains(b));
    if !named || !plain {
        return Some(builder.error(400, "This port only redirects to https"));
    }
    let port = match port - 1 {
        443 | 0 => String::new(),
        port => format!(":{port}"),
    };
    let mut res = builder.error(308, "This port only redirects to https");
    res.headers.set(
        "Location",
        format!(
            "https://{host}{port}{}",
            String::from_utf8_lossy(&req_target)
        )
        .as_str(),
    );
    Some(res)
}

/// The node's host names (`--host`), lower case: what a locked node needs
/// to tell its own front page from the page of an app, and what says
/// which pages are the Supervisor's and the node-local services' of this
/// node (`sibling_page`). Set once, when the node starts
/// ([`set_node_hosts`]); a node that was not told its names names no page.
pub static NODE_HOSTS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

/// Sets [`NODE_HOSTS`] from host names as they were given (`--host`). The
/// first call of a process is the one that counts.
pub fn set_node_hosts<T: AsRef<str>>(hosts: &[T]) {
    let _ = NODE_HOSTS.set(
        hosts
            .iter()
            .map(|host| host.as_ref().trim_end_matches('.').to_ascii_lowercase())
            .filter(|host| !host.is_empty())
            .collect(),
    );
}

/// Where a locked node sends a browser that asked for its front page: a
/// request for a document (not a script, an image or a query) at one of the
/// node's host names or at `www.` under one goes to `x-admin.` under that
/// name, where an admin signs in. Everything else gets the 503.
///
/// The port is the request's own: the page is on the listener that was
/// asked.
fn locked_redirect(req: &Request, secure: bool, hosts: &[String]) -> Option<String> {
    if req.method != "GET" && req.method != "HEAD" {
        return None;
    }
    let text = |name: &str| {
        req.headers
            .get(name)
            .and_then(|v| std::str::from_utf8(v).ok())
            .map(str::to_ascii_lowercase)
    };
    // A browser says what a request is for; one that does not (and curl)
    // says what it accepts.
    let document = match text("sec-fetch-dest") {
        Some(dest) => dest == "document",
        None => text("accept").is_some_and(|accept| accept.contains("text/html")),
    };
    if !document {
        return None;
    }
    let (req_host, _) = parse_request_target(req);
    let name = split_port(&req_host).to_ascii_lowercase();
    let port = &req_host[split_port(&req_host).len()..];
    if !port.is_empty() && !(port.starts_with(':') && port[1..].bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let root = hosts
        .iter()
        .find(|host| name == **host || name.strip_prefix("www.") == Some(host.as_str()))?;
    let scheme = if secure { "https" } else { "http" };
    Some(format!("{scheme}://x-admin.{root}{port}/"))
}

/// A proxy on the node's UNIX socket says the visitor came to it over
/// TLS (`X-Forwarded-Proto: https`, or `proto=https` in `Forwarded`). Only
/// asked of a peer on the socket: nobody else is believed.
fn proxy_says_https(req: &Request) -> bool {
    // (A header that is there is the one that is read, whatever its
    // bytes; only these six characters are white space: as the C++ node's
    // `proxySaysHttps`.)
    let text = |name: &str| {
        req.headers
            .get(name)
            .map(|v| String::from_utf8_lossy(v).to_ascii_lowercase())
    };
    let space = |c: char| " \t\r\n\x0b\x0c".contains(c);
    match text("x-forwarded-proto") {
        Some(proto) => proto.trim_matches(space) == "https",
        None => text("forwarded").is_some_and(|f| {
            f.split([';', ','])
                .any(|part| part.trim_matches(space).trim_matches('"') == "proto=https")
        }),
    }
}

pub fn handle_request(node: &Rc<Node>, req: Rc<Request>, peer: Peer, reply: ReplySender) {
    node.requests.set(node.requests.get() + 1);
    node.last_socket.borrow_mut().take();
    if PLAIN_HTTP_REDIRECTS_TO.load(std::sync::atomic::Ordering::Relaxed) != 0 {
        let builder = HttpReplyBuilder::new(node, &req, peer.secure);
        if let Some(res) = plain_http_redirect(&req, &peer, &builder) {
            reply(Outcome::Response(res));
            return;
        }
    }
    if !node.thread {
        use crate::node::Work;
        node.work.count(
            if req.method == "POST" && req.target.starts_with(b"/push_transaction") {
                Work::Pushes
            } else if req.target.starts_with(b"/native/") {
                Work::Native
            } else if req.headers.contains("upgrade") {
                Work::Upgrades
            } else {
                Work::Other
            },
        );
    }
    node.serve_timed_out.set(false);
    // Usage metering: one request, its bytes, and the wall clock of this
    // function, charged when it returns to whoever the request belongs to
    // by then: the client's address, or the account if the request turned
    // out to be authenticated while it was served.
    let usage_start = std::time::Instant::now();
    let usage_record = peer.usage.0.clone();
    let usage_bytes = usage_record.as_ref().map_or(0, |_| request_bytes(&req));
    let mut usage_socket: Option<Rc<HttpSocket>> = None;
    let builder = HttpReplyBuilder::new(node, &req, peer.secure);
    let reply = Rc::new(Cell::new(Some(reply)));
    let send_now = {
        let reply = reply.clone();
        move |res: Response| {
            if let Some(reply) = reply.take() {
                reply(Outcome::Response(res));
            }
        }
    };
    let result = (|| -> Result<()> {
        let (req_host, req_target) = parse_request_target(&req);
        if req_target.is_empty() {
            send_now(builder.bad_request("Invalid request target"));
            return Ok(());
        }
        let host = split_port(&req_host).to_string();
        // A node that has no key yet does nothing but answer x-admin's
        // host, where an admin signs in (`psinode/VAULT.md`, section 8).
        if node.system.vault_gate.closed()
            && !host
                .get(..8)
                .is_some_and(|label| label.eq_ignore_ascii_case("x-admin."))
        {
            let hosts = NODE_HOSTS.get().map_or(&[][..], |hosts| &hosts[..]);
            // (behind a proxy that ends TLS, the page is at https)
            let secure = peer.secure
                || (matches!(
                    peer.endpoint,
                    Some(psibase::SocketEndpoint::LocalEndpoint(_))
                ) && proxy_says_https(&req));
            let res = match locked_redirect(&req, secure, hosts) {
                // Not remembered: the same address is the chain's page
                // once the node is unlocked.
                Some(location) => {
                    let mut res = builder.error(302, psinode_vault::Gate::CLOSED);
                    res.headers.set("Location", location.as_str());
                    res.headers.set("Cache-Control", "no-store");
                    res
                }
                None => {
                    let mut res = builder.error(503, psinode_vault::Gate::CLOSED);
                    res.headers.set("Retry-After", "10");
                    res
                }
            };
            send_now(res);
            return Ok(());
        }

        let mut data = HttpRequest {
            host,
            method: String::new(),
            target: req_target.into(),
            contentType: String::new(),
            headers: Vec::new(),
            body: Vec::new(),
        };
        for field in &req.headers.0 {
            if field.name.eq_ignore_ascii_case("Sec-WebSocket-Extensions") {
                // TODO (C++): pass through any extensions that we recognize
            } else if !is_private_header(&field.name) {
                data.headers.push(HttpHeader {
                    name: field.name.clone(),
                    value: field.value.clone().into(),
                });
            }
        }
        match req.method.as_str() {
            "GET" | "POST" | "HEAD" | "PUT" | "DELETE" | "OPTIONS" => {
                data.method = req.method.clone();
            }
            _ => {
                send_now(builder.method_not_allowed(
                    &req.target,
                    &req.method,
                    "GET, POST, OPTIONS",
                    true,
                ));
                return Ok(());
            }
        }
        // host and contentType are declared UTF-8 (HttpRequest in Rpc.hpp),
        // and a header value may hold any byte above 0x7F. Refuse such a
        // request here.
        if req
            .headers
            .get("host")
            .is_some_and(|h| std::str::from_utf8(h).is_err())
        {
            send_now(builder.bad_request("The Host header is not valid UTF-8"));
            return Ok(());
        }
        match req.headers.get("content-type").map(std::str::from_utf8) {
            Some(Ok(content_type)) => data.contentType = content_type.to_string(),
            Some(Err(_)) => {
                send_now(builder.bad_request("The Content-Type header is not valid UTF-8"));
                return Ok(());
            }
            None => {}
        }
        // Optional, public deployment receipts only. The normal /native/
        // admin dispatch, lock gate and session handling are unchanged.
        if crate::deployment::enabled(&req.target) && !node.system.vault_gate.closed() {
            if let Some(meter) = node.system.usage_meter() {
                meter.enforce_quota(usage_record.as_ref());
            }
            // Only Upgrade requests use the stream. A regular GET to the
            // same path is still the account receipt for the name "stream".
            if req.target == crate::deployment::STREAM && req.headers.contains("upgrade") {
                let same_origin = req.headers.get("origin").is_none_or(|o| {
                    std::str::from_utf8(o)
                        .is_ok_and(|o| o != "null" && remove_scheme(o) == req_host)
                });
                if node.thread || !same_origin || !crate::deployment::valid_upgrade(&req) {
                    send_now(builder.bad_request("Invalid deployment stream handshake"));
                } else {
                    let link = node
                        .deployment_feed
                        .borrow_mut()
                        .subscribe(node, usage_record.clone());
                    match link {
                        Ok(link) => reply.take().expect("not answered yet")(Outcome::Upgrade {
                            response: accept_response(&req),
                            link,
                        }),
                        Err(_) => {
                            send_now(builder.error(503, "Signed deployment stream unavailable"))
                        }
                    }
                }
            } else {
                send_now(crate::deployment::response(node, &req, &builder));
            }
            return Ok(());
        }
        data.body = req.body.clone();

        let system = &node.system;
        let bc = BlockContext::new(
            system,
            system.shared_database.get_head(),
            node.writer.clone(),
            true,
        )?;
        bc.start(None, AccountNumber::default(), 0, 0)?;
        // Runs posted while this request is served are charged to it
        *bc.usage.borrow_mut() = usage_record.clone();

        // The node thread has no budget of its own (`LocalExec::run`
        // sets a thread's): its run of `serve` gets the same limit from
        // the watchdog, so that a request is not without one because of
        // where it runs (one with an Upgrade header runs here).
        let node_thread_limit = (!node.thread)
            .then(|| {
                crate::threads::worker_limit(&node.config.limits, crate::threads::budget_hint(&req))
            })
            .flatten();
        let reply = reply.take().expect("not answered yet");
        let socket = HttpSocket::new(node, req, peer, reply);
        socket.base().set_usage(usage_record.clone());
        usage_socket = Some(socket.clone());
        if node.thread {
            *node.last_socket.borrow_mut() = Some(socket.clone() as Rc<dyn Socket>);
        }
        if let Some(meter) = system.usage_meter() {
            meter.enforce_quota(usage_record.as_ref());
        }
        {
            // No trace is kept of serving a request: nobody is given it.
            let tc = TransactionContext::untraced(
                &bc,
                Rc::new(psibase::SignedTransaction::default()),
                DbMode::rpc(),
            );
            let dyn_socket: Rc<dyn Socket> = socket.clone();
            node.sockets
                .add(&node.writer, &dyn_socket, Some(&tc.owned_sockets), None)?;
            if let Some(limit) = node_thread_limit {
                tc.set_watchdog(limit);
            }
            let action = Action {
                sender: AccountNumber::default(),
                service: proxy_service(),
                method: MethodNumber::default(),
                rawData: psio::to_pssz(&(socket.base().id.get(), data)),
            };
            if let Err(e) = tc.exec_serve(action) {
                tc.set_failed();
                // Stopped at its limit before it answered. (One that had
                // sent its reply has answered: on the node thread the
                // reply is on its way by then, as in the C++.) A request
                // the service had kept by then (`deferReply`: its socket
                // is no longer one that closes with the context) is not
                // answered here either: it is answered by whoever sends
                // its reply, as one whose run aborted after it was kept.
                let kept = !socket.base().auto_closing.get();
                if matches!(e, Error::Timeout) && !socket.reply_sent() && !kept {
                    node.serve_timed_out.set(true);
                }
                *socket.refusal.borrow_mut() = Some(serve_refusal(&e, tc.service_abort.get()));
                *socket.error.borrow_mut() = Some(e.what());
            }
        }
        // If the reply was deferred, the call to serve has a log record of
        // its own.
        if !socket.reply_sent() {
            match &*socket.error.borrow() {
                Some(error) => node.log(Level::Warning, &format!("x-http::serve failed: {error}")),
                // Counted, not told (gofractally/psibase#2401).
                None => node.log(Level::Debug, "x-http::serve succeeded"),
            }
        }
        Ok(())
    })();
    if let Err(e) = result {
        send_now(builder.error(500, &format!("exception: {e}")));
    }
    // What the socket posted when its context ended: its close, and the
    // node's own answer if the service gave none.
    node.drain_local();
    if let Some(record) = &usage_record {
        // The socket's record if the request became an account's while it
        // was served; otherwise the connection's.
        let changed = usage_socket
            .as_ref()
            .and_then(|socket| socket.base().usage_unless(Some(record)));
        let who = changed.as_ref().unwrap_or(record);
        // Elapsed time, whatever the thread did with it
        // (gofractally/psibase#2253).
        who.add_time(UsageField::RequestNs, usage_start.elapsed());
        if node.thread {
            // This run may be given up and the request run again on
            // another thread: the caller counts it once.
            node.request_usage.set(Some((who.clone(), usage_bytes)));
        } else {
            who.add(UsageField::Requests, 1);
            who.add(UsageField::BytesIn, usage_bytes);
        }
    }
}

/// C++ `requestBytes`: the size of a request as it was sent, near enough:
/// the request line, the fields and the body.
fn request_bytes(req: &Request) -> u64 {
    // "METHOD target HTTP/1.1\r\n" and the blank line
    let mut result = req.method.len() + req.target.len() + 12 + 2;
    for field in &req.headers.0 {
        // "name: value\r\n"
        result += field.name.len() + field.value.len() + 4;
    }
    (result + req.body.len()) as u64
}

#[cfg(test)]
mod sibling_tests {
    use super::*;
    use crate::parser::{parse, Parsed};

    fn request(host: &str, origin: Option<&str>) -> Request {
        let origin = origin
            .map(|o| format!("Origin: {o}\r\n"))
            .unwrap_or_default();
        let raw = format!("GET /q HTTP/1.1\r\nHost: {host}\r\n{origin}\r\n");
        match parse(raw.as_bytes(), 1024).expect("parses") {
            Parsed::Request(r, _) => *r,
            Parsed::NeedMore => panic!("need more"),
        }
    }

    #[test]
    fn a_locked_node_sends_its_front_page_to_x_admin() {
        let hosts = vec!["net.example".to_string()];
        let ask = |head: &str| {
            let raw = format!("{head}\r\n\r\n");
            match parse(raw.as_bytes(), 1024).expect("parses") {
                Parsed::Request(r, _) => locked_redirect(&r, true, &hosts),
                Parsed::NeedMore => panic!("need more"),
            }
        };
        let page = "Sec-Fetch-Dest: document";
        let to = Some("https://x-admin.net.example/".to_string());
        assert_eq!(
            ask(&format!("GET / HTTP/1.1\r\nHost: net.example\r\n{page}")),
            to
        );
        assert_eq!(
            ask(&format!(
                "GET /a?b HTTP/1.1\r\nHost: WWW.Net.Example\r\n{page}"
            )),
            to
        );
        assert_eq!(
            ask(&format!(
                "GET / HTTP/1.1\r\nHost: www.net.example:8443\r\n{page}"
            )),
            Some("https://x-admin.net.example:8443/".to_string())
        );
        // (a client that does not say what the request is for)
        assert_eq!(
            ask("GET / HTTP/1.1\r\nHost: net.example\r\nAccept: text/html,*/*"),
            to
        );
        // What a proxy says of the visitor's connection
        let says = |head: &str| {
            let raw = format!("GET / HTTP/1.1\r\nHost: net.example\r\n{head}\r\n\r\n");
            match parse(raw.as_bytes(), 1024).expect("parses") {
                Parsed::Request(r, _) => proxy_says_https(&r),
                Parsed::NeedMore => panic!("need more"),
            }
        };
        assert!(says("X-Forwarded-Proto: https"));
        assert!(says("x-forwarded-proto: HTTPS"));
        assert!(says("Forwarded: for=192.0.2.1;proto=https;by=203.0.113.4"));
        assert!(!says("X-Forwarded-Proto: http"));
        assert!(!says("Forwarded: for=192.0.2.1;proto=http"));
        assert!(!says("Forwarded: for=\"proto=https.example\""));
        assert!(!says("X-Forwarded-For: 192.0.2.1"));
        // X-Forwarded-Proto, where it is there, is the one that is read
        assert!(!says("X-Forwarded-Proto: http\r\nForwarded: proto=https"));
        assert!(!says("X-Forwarded-Proto: \u{a0}\r\nForwarded: proto=https"));
        // Only the six ASCII characters are white space
        assert!(!says("X-Forwarded-Proto: https\u{a0}"));
        assert!(!says("Forwarded: for=192.0.2.1;\u{2003}proto=https"));
        assert!(says("Forwarded: for=192.0.2.1; \"proto=https\" ,x"));
        // A header that is not text is still the one that is read
        let raw = b"GET / HTTP/1.1\r\nHost: net.example\r\nX-Forwarded-Proto: \xff\r\nForwarded: proto=https\r\n\r\n";
        match parse(raw, 1024).expect("parses") {
            Parsed::Request(r, _) => assert!(!proxy_says_https(&r)),
            Parsed::NeedMore => panic!("need more"),
        }
        // An app's host, another network, a script, a query, a post
        assert_eq!(
            ask(&format!(
                "GET / HTTP/1.1\r\nHost: tokens.net.example\r\n{page}"
            )),
            None
        );
        assert_eq!(
            ask(&format!("GET / HTTP/1.1\r\nHost: other.example\r\n{page}")),
            None
        );
        assert_eq!(
            ask("GET /a.js HTTP/1.1\r\nHost: net.example\r\nSec-Fetch-Dest: script\r\nAccept: text/html"),
            None
        );
        assert_eq!(
            ask("GET /q HTTP/1.1\r\nHost: net.example\r\nAccept: application/json"),
            None
        );
        assert_eq!(ask("GET / HTTP/1.1\r\nHost: net.example"), None);
        assert_eq!(
            ask(&format!(
                "POST / HTTP/1.1\r\nHost: net.example\r\nContent-Length: 0\r\n{page}"
            )),
            None
        );
    }

    /// The names the node of these tests answers to ([`NODE_HOSTS`] is
    /// one for the process).
    const HOSTS: [&str; 4] = [
        "net.example",
        "psibase.localhost",
        "example.com",
        "psibase.example",
    ];

    fn hosts(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    /// Whom `sibling_page` names for a request to `host` from a page of
    /// `origin`, on a node of the one name `net.example`, over TLS.
    fn page(host: &str, origin: &str) -> String {
        sibling_page(&request(host, Some(origin)), true, &hosts(&["net.example"])).0
    }

    #[test]
    fn the_page_that_asked_is_a_sibling_or_nobody() {
        assert_eq!(
            page(
                "transact.net.example:8080",
                "https://supervisor.net.example:8080"
            ),
            "https://supervisor.net.example:8080"
        );
        // The same host, another network, no page, a node-local service
        assert_eq!(
            page("supervisor.net.example", "https://supervisor.net.example"),
            ""
        );
        assert_eq!(
            page("transact.net.example", "https://supervisor.other.example"),
            ""
        );
        assert_eq!(
            sibling_page(
                &request("transact.net.example", None),
                true,
                &hosts(&["net.example"])
            )
            .0,
            ""
        );
        assert_eq!(
            page("x-admin.net.example", "https://supervisor.net.example"),
            ""
        );
        // Not an origin: `null`, a path, a user, an address
        for origin in [
            "null",
            "supervisor.net.example",
            "https://supervisor.net.example/",
            "https://a@supervisor.net.example",
            "https://supervisor.net.example:x",
            "https://[::1]",
        ] {
            assert_eq!(page("transact.net.example", origin), "", "{origin}");
        }
    }

    #[test]
    fn the_supervisor_and_the_node_local_pages_are_named() {
        for origin in [
            "https://supervisor.net.example",
            "https://x-admin.net.example",
            "https://x-packages.net.example",
            "https://supervisor.net.example:443",
        ] {
            assert_eq!(page("tokens.net.example", origin), origin, "{origin}");
        }
        // The headers the page asked to send go with its name
        let raw = "OPTIONS /q HTTP/1.1\r\nHost: tokens.net.example\r\n\
                   Origin: https://supervisor.net.example\r\n\
                   Access-Control-Request-Headers: content-type\r\n\r\n";
        let req = match parse(raw.as_bytes(), 1024).expect("parses") {
            Parsed::Request(r, _) => *r,
            Parsed::NeedMore => panic!("need more"),
        };
        assert_eq!(
            sibling_page(&req, true, &hosts(&["net.example"])),
            (
                "https://supervisor.net.example".to_string(),
                "content-type".to_string()
            )
        );
    }

    #[test]
    fn a_page_of_an_app_is_not_named() {
        // Every other condition holds: https, the same port, the node's
        // own name. An app's page, names that look like the two, the
        // node's name itself, a name two labels under it.
        for origin in [
            "https://homepage.net.example",
            "https://supervisorx.net.example",
            "https://asupervisor.net.example",
            "https://xadmin.net.example",
            "https://x.net.example",
            "https://-x-.net.example",
            "https://net.example",
            "https://supervisor.tokens.net.example",
            "https://x-admin.tokens.net.example",
        ] {
            assert_eq!(page("tokens.net.example", origin), "", "{origin}");
        }
    }

    #[test]
    fn a_page_over_plain_http_is_named_only_at_a_localhost_name() {
        let names = hosts(&["net.example", "psibase.localhost", "localhost"]);
        let page = |host: &str, origin: &str, secure: bool| {
            sibling_page(&request(host, Some(origin)), secure, &names).0
        };
        for origin in [
            "http://supervisor.net.example",
            "http://x-admin.net.example",
            "ftp://supervisor.net.example",
            "HTTPS://supervisor.net.example",
        ] {
            assert_eq!(page("tokens.net.example", origin, false), "", "{origin}");
        }
        for (host, origin) in [
            (
                "tokens.psibase.localhost",
                "http://supervisor.psibase.localhost",
            ),
            (
                "tokens.psibase.localhost:8080",
                "http://x-admin.psibase.localhost:8080",
            ),
            ("tokens.localhost", "http://supervisor.localhost"),
            (
                "tokens.psibase.localhost",
                "https://supervisor.psibase.localhost",
            ),
        ] {
            assert_eq!(page(host, origin, false), origin, "{origin}");
        }
        // (no other scheme there either)
        assert_eq!(
            page(
                "tokens.psibase.localhost",
                "ftp://supervisor.psibase.localhost",
                false
            ),
            ""
        );
    }

    #[test]
    fn a_page_at_another_port_is_not_named() {
        let names = hosts(&["net.example", "psibase.localhost"]);
        let page = |host: &str, origin: &str, secure: bool| {
            sibling_page(&request(host, Some(origin)), secure, &names).0
        };
        for (host, origin, secure) in [
            // a port on one side that is not the other's
            (
                "tokens.net.example",
                "https://supervisor.net.example:8443",
                true,
            ),
            (
                "tokens.net.example:8443",
                "https://supervisor.net.example",
                true,
            ),
            (
                "tokens.net.example:8443",
                "https://supervisor.net.example:8444",
                true,
            ),
            (
                "tokens.net.example:8443",
                "https://x-admin.net.example:443",
                false,
            ),
            (
                "tokens.psibase.localhost:8080",
                "http://supervisor.psibase.localhost:8081",
                false,
            ),
            (
                "tokens.psibase.localhost:8080",
                "http://supervisor.psibase.localhost",
                false,
            ),
            // no port on either side: 80 is not the port of a host asked
            // over TLS
            (
                "tokens.psibase.localhost",
                "http://supervisor.psibase.localhost",
                true,
            ),
        ] {
            assert_eq!(page(host, origin, secure), "", "{origin} of {host}");
        }
        // The default port, given or not
        for (host, origin, secure) in [
            (
                "tokens.net.example:443",
                "https://supervisor.net.example",
                true,
            ),
            (
                "tokens.net.example",
                "https://supervisor.net.example:443",
                false,
            ),
            (
                "tokens.psibase.localhost:80",
                "http://supervisor.psibase.localhost",
                false,
            ),
        ] {
            assert_eq!(page(host, origin, secure), origin, "{origin} of {host}");
        }
        // Behind a proxy that says the visitor came over TLS, a host asked
        // without a port is at 443.
        let ask = |origin: &str, proxy: &str| {
            let raw = format!(
                "GET /q HTTP/1.1\r\nHost: tokens.psibase.localhost\r\nOrigin: {origin}\r\n{proxy}\r\n"
            );
            match parse(raw.as_bytes(), 1024).expect("parses") {
                Parsed::Request(r, _) => sibling_page(&r, false, &names).0,
                Parsed::NeedMore => panic!("need more"),
            }
        };
        let (plain, tls) = (
            "http://supervisor.psibase.localhost",
            "https://supervisor.psibase.localhost",
        );
        assert_eq!(ask(plain, ""), plain);
        assert_eq!(ask(plain, "X-Forwarded-Proto: https\r\n"), "");
        assert_eq!(ask(tls, "X-Forwarded-Proto: https\r\n"), tls);
    }

    #[test]
    fn a_page_under_a_name_that_is_not_the_nodes_own_is_not_named() {
        let ask = |names: &[&str], host: &str, origin: &str| {
            sibling_page(&request(host, Some(origin)), true, &hosts(names)).0
        };
        // Another network; a node that was told no name
        assert_eq!(
            ask(
                &["net.example"],
                "tokens.other.example",
                "https://supervisor.other.example"
            ),
            ""
        );
        assert_eq!(
            ask(&[], "tokens.net.example", "https://supervisor.net.example"),
            ""
        );
    }

    #[test]
    fn what_stands_after_the_first_dot_of_the_nodes_name_is_not_the_nodes() {
        let ask = |names: &[&str], host: &str, origin: &str| {
            sibling_page(&request(host, Some(origin)), true, &hosts(names)).0
        };
        // The node's name asked itself
        for (names, host, origin) in [
            (["example.com"], "example.com", "https://supervisor.com"),
            (["example.com"], "example.com", "https://x-admin.com"),
            (
                ["psibase.example"],
                "psibase.example",
                "https://supervisor.example",
            ),
            (
                ["psibase.example"],
                "psibase.example",
                "https://anything.example",
            ),
            // a name that only ends as the node's does
            (
                ["example.com"],
                "app.example.com",
                "https://supervisor.badexample.com",
            ),
            (["example.com"], "app.example.com", "https://x-a.evil.com"),
            (
                ["example.com"],
                "app.badexample.com",
                "https://supervisor.badexample.com",
            ),
            // the page under the node's name, the host asked not
            (
                ["psibase.example"],
                "tokens.example",
                "https://supervisor.psibase.example",
            ),
        ] {
            assert_eq!(ask(&names, host, origin), "", "{origin} of {host}");
        }
    }

    #[test]
    fn each_of_a_nodes_names_is_one() {
        let ask = |names: &[&str], host: &str, origin: &str| {
            sibling_page(&request(host, Some(origin)), true, &hosts(names)).0
        };
        let two = ["example.com", "node.example.com"];
        assert_eq!(
            ask(
                &two,
                "tokens.node.example.com",
                "https://supervisor.node.example.com"
            ),
            "https://supervisor.node.example.com"
        );
        assert_eq!(
            ask(&two, "tokens.example.com", "https://x-admin.example.com"),
            "https://x-admin.example.com"
        );
        assert_eq!(
            ask(
                &two,
                "tokens.example.com",
                "https://supervisor.node.example.com"
            ),
            ""
        );
        // (names are compared without regard to case)
        assert_eq!(
            ask(
                &["net.example"],
                "Tokens.Net.Example",
                "https://supervisor.net.example"
            ),
            "https://supervisor.net.example"
        );
    }

    fn limits() -> Arc<Limits> {
        Arc::new(Limits {
            max_request_size: 1024,
            idle_timeout_us: AtomicI64::new(-1),
            shutdown: std::sync::atomic::AtomicBool::new(false),
        })
    }

    fn peer(secure: bool) -> Peer {
        Peer {
            endpoint: None,
            secure,
            usage: Default::default(),
        }
    }

    /// A service's answer that anyone may read, as the node sends it to
    /// a page of `origin` that asked `host`; and the node's own answer to
    /// a query of that page that was cut off.
    fn answers(host: &str, origin: Option<&str>, secure: bool) -> (Response, Response) {
        set_node_hosts(&HOSTS);
        let req = request(host, origin);
        let header = |name: &str, value: &str| psibase::HttpHeader {
            name: name.to_string(),
            value: value.to_string().into(),
        };
        let reply = HttpReply {
            status: 200,
            contentType: "application/json".to_string(),
            body: b"{}".to_vec(),
            headers: vec![
                header("Access-Control-Allow-Origin", "*"),
                header("Access-Control-Allow-Headers", "*"),
            ],
        };
        let served =
            HttpReplyBuilder::detached_for(limits(), &req, secure).service_reply(reply, None);
        let failed = crate::threads::timeout_reply(&limits(), &req, &peer(secure), None);
        assert_eq!(failed.status, 500);
        (served, failed)
    }

    fn header<'a>(res: &'a Response, name: &str) -> Option<&'a str> {
        res.headers
            .get(name)
            .map(|value| std::str::from_utf8(value).unwrap())
    }

    /// Nothing of either answer names the page.
    fn assert_not_named(host: &str, origin: Option<&str>, secure: bool) {
        let what = format!("{origin:?} of {host}");
        let (served, failed) = answers(host, origin, secure);
        assert_eq!(
            header(&served, "access-control-allow-origin"),
            Some("*"),
            "{what}"
        );
        assert_eq!(
            header(&served, "access-control-allow-credentials"),
            None,
            "{what}"
        );
        assert_eq!(header(&served, "vary"), None, "{what}");
        assert_eq!(
            header(&failed, "access-control-allow-origin"),
            None,
            "{what}"
        );
        assert_eq!(
            header(&failed, "access-control-allow-credentials"),
            None,
            "{what}"
        );
        assert_eq!(header(&failed, "vary"), None, "{what}");
    }

    #[test]
    fn an_answer_names_the_supervisor_and_the_node_local_pages() {
        for (host, origin, secure) in [
            ("tokens.net.example", "https://supervisor.net.example", true),
            ("tokens.net.example", "https://x-admin.net.example", true),
            // (behind a proxy on the node's socket)
            (
                "tokens.net.example",
                "https://supervisor.net.example",
                false,
            ),
            (
                "tokens.net.example:8443",
                "https://x-admin.net.example:8443",
                true,
            ),
            (
                "tokens.psibase.localhost",
                "http://supervisor.psibase.localhost",
                false,
            ),
            (
                "tokens.psibase.localhost:8080",
                "http://x-admin.psibase.localhost:8080",
                false,
            ),
        ] {
            let what = format!("{origin} of {host}");
            let (served, failed) = answers(host, Some(origin), secure);
            for answer in [&served, &failed] {
                assert_eq!(
                    header(answer, "access-control-allow-origin"),
                    Some(origin),
                    "{what}"
                );
                assert_eq!(
                    header(answer, "access-control-allow-credentials"),
                    Some("true"),
                    "{what}"
                );
                assert_eq!(header(answer, "vary"), Some("Origin"), "{what}");
            }
        }
    }

    #[test]
    fn an_answer_does_not_name_a_page_of_an_app() {
        for origin in [
            "https://homepage.net.example",
            "https://supervisorx.net.example",
            "https://xadmin.net.example",
            "https://x.net.example",
            "https://-x-.net.example",
            "https://net.example",
        ] {
            assert_not_named("tokens.net.example", Some(origin), true);
        }
    }

    #[test]
    fn an_answer_does_not_name_a_page_over_plain_http() {
        for origin in [
            "http://supervisor.net.example",
            "http://x-admin.net.example",
        ] {
            assert_not_named("tokens.net.example", Some(origin), false);
        }
    }

    #[test]
    fn an_answer_does_not_name_a_page_at_another_port() {
        for (host, origin, secure) in [
            (
                "tokens.net.example",
                "https://supervisor.net.example:8443",
                true,
            ),
            (
                "tokens.net.example:8443",
                "https://x-admin.net.example",
                true,
            ),
            (
                "tokens.psibase.localhost:8080",
                "http://supervisor.psibase.localhost:8081",
                false,
            ),
            (
                "tokens.psibase.localhost",
                "http://supervisor.psibase.localhost",
                true,
            ),
        ] {
            assert_not_named(host, Some(origin), secure);
        }
    }

    #[test]
    fn an_answer_does_not_name_a_page_under_a_name_that_is_not_the_nodes() {
        for (host, origin) in [
            ("tokens.other.example", "https://supervisor.other.example"),
            ("example.com", "https://supervisor.com"),
            ("example.com", "https://x-admin.com"),
            ("psibase.example", "https://supervisor.example"),
            ("app.example.com", "https://supervisor.badexample.com"),
        ] {
            assert_not_named(host, Some(origin), true);
        }
    }

    #[test]
    fn an_answer_to_no_page_and_to_the_hosts_own_page_is_as_it_was() {
        assert_not_named("tokens.net.example", None, true);
        assert_not_named(
            "tokens.net.example",
            Some("https://tokens.net.example"),
            true,
        );
        assert_not_named(
            "tokens.net.example",
            Some("https://elsewhere.example"),
            true,
        );
        // A node-local service answers for itself
        assert_not_named(
            "x-admin.net.example",
            Some("https://supervisor.net.example"),
            true,
        );
    }

    #[test]
    fn what_a_service_says_of_another_page_is_left_alone() {
        set_node_hosts(&HOSTS);
        let reply = |allow: Option<&str>| HttpReply {
            status: 200,
            contentType: "application/json".to_string(),
            body: Vec::new(),
            headers: allow
                .map(|allow| psibase::HttpHeader {
                    name: "Access-Control-Allow-Origin".to_string(),
                    value: allow.to_string().into(),
                })
                .into_iter()
                .collect(),
        };
        let req = request("tokens.net.example", Some("https://supervisor.net.example"));
        let builder = HttpReplyBuilder::detached_for(limits(), &req, true);
        // no word of the service: none of the node
        let res = builder.service_reply(reply(None), None);
        assert_eq!(header(&res, "access-control-allow-origin"), None);
        assert_eq!(header(&res, "access-control-allow-credentials"), None);
        // another page named by the service
        let res = builder.service_reply(reply(Some("https://homepage.net.example")), None);
        assert_eq!(
            header(&res, "access-control-allow-origin"),
            Some("https://homepage.net.example")
        );
        assert_eq!(header(&res, "access-control-allow-credentials"), None);
    }
}
