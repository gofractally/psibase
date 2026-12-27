//! Sockets as native objects (`Socket.hpp`, `Socket.cpp`): what a node-local
//! service names with a file descriptor number in `socketSend` and
//! `socketSetFlags`, and what a `SocketRow` of `nativeSession` describes.
//!
//! | C++ | here |
//! |---|---|
//! | `Socket`, `AutoCloseSocket` | the trait [`Socket`] and its state [`SocketBase`] |
//! | `Sockets` | [`Sockets`] |
//! | `SocketAutoCloseSet` | [`SocketAutoCloseSet`] |
//! | `SocketChange` | [`SocketChange`] |
//! | `CloseLock` | [`CloseLock`] |
//!
//! The rules, as in the C++:
//!
//! * a socket that can close itself (`can_auto_close`) is closed when a
//!   close was asked for (`force_close`, set by the host through
//!   [`Sockets::async_close`], or `auto_closing`, a flag of the service) and
//!   nothing holds a close lock on it. Closing calls [`Socket::on_close`]
//!   exactly once;
//! * a context that serves a socket owns one close lock on it through its
//!   [`SocketAutoCloseSet`], released when the context ends
//!   ([`SocketAutoCloseSet::close`]);
//! * flag changes made inside a section of the node-local databases are
//!   kept aside ([`SocketChange`]) and applied when the section is
//!   published ([`Sockets::apply_changes`]); if one of them can no longer
//!   be applied the commit fails and the service runs its section again.
//!
//! `on_close` and `on_lock` must not run wasm: they are called from inside
//! the context whose end released the lock. An implementation posts its
//! work to the node's executor.
//!
//! # Threads
//!
//! A socket belongs to one thread: the thread that serves its connection
//! (a request's socket lives in the set of the thread that ran the
//! request), `Rc` and cells where the C++ has `shared_ptr` and one mutex.
//! Every thread that executes services has a set of its own, with a block
//! of socket numbers of its own ([`thread_socket_base`]), so a number says
//! which thread's the socket is. A service that names a socket of another
//! thread ([`SocketRouter`]) does not touch it: `socketSend` and
//! `socketSetFlags` become plain data ([`Foreign`]) for the owning thread,
//! which does them as if they had been made there. Whether the socket
//! exists, can close itself and is closing is read from a table the owner
//! writes (one atomic word a socket, no lock), so the caller gets `EBADF`,
//! `ENOTSUP` and `EACCES` as it did when every socket was one thread's; and
//! a message names the socket by number and serial, so one that arrives
//! after the number was given to another socket is dropped.
//!
//! # Peer connections
//!
//! A socket that says so ([`Socket::supports_p2p`]: a WebSocket) can be
//! handed to the peer manager: [`Sockets::enable_p2p`], called when a
//! service rewrites the socket's row from `WebSocketInfo` to
//! `P2PSocketInfo`. The socket then gives the node itself as a
//! [`ConnectionBase`] (C++ `net::connection_base`) through the `socketP2P`
//! callback of the database, and from then on carries the peer protocol's
//! frames beside the service's.
//!
//! The usage record of a socket (whom the node charges for what it carries)
//! is `SocketBase::usage`.

use crate::db::{Database, SharedDatabase, Writer};
use crate::error::{check, Cause, Error, Result};
use psibase::{socket_key, socket_prefix, SocketInfo, SocketRow};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

pub const WASI_ERRNO_ACCES: i32 = 2;
pub const WASI_ERRNO_BADF: i32 = 8;
pub const WASI_ERRNO_NOTSUP: i32 = 58;

/// C++ `SocketFlags` (`api.hpp`).
pub mod socket_flags {
    /// `x-http::close` is called when the socket is closed.
    pub const NOTIFY_CLOSE: u32 = 1;
    /// The socket is closed as soon as all close locks are released.
    pub const AUTO_CLOSE: u32 = 2;
    /// A message can be received through `x-http::recv`. Unset before
    /// `x-http::recv` is called.
    pub const RECV: u32 = 4;
    /// Context-local: the socket is not closed while the context that set
    /// it runs.
    pub const LOCK_CLOSE: u32 = 8;
}

/// C++ `WebSocketFlags::close` (`psibase/WebSocket.hpp`), a flag of
/// `socketSend`: the bytes are the payload of the socket's close frame, 2
/// bytes of code, the high byte first, then the reason. A WebSocket keeps
/// the two for its close frame and sends nothing. The flag is here, and
/// not with the other flags of a WebSocket, because the payload's form is
/// checked where every send enters ([`Sockets::send`]), whatever the
/// socket is.
pub const WEB_SOCKET_CLOSE: u32 = 8;

/// C++ `closePayloadRefusal` (`psibase/WebSocket.hpp`): the words the node
/// refuses `payload` in, as the payload a service gives its socket's close
/// frame ([`WEB_SOCKET_CLOSE`]); `None` when the node takes it. The three
/// checks in their order, length, code, reason: the first that fails is
/// the one said. The sentences are word for word those of the node
/// program written in C++.
///
/// A service's codes are 4000 to 4999, the ones the protocol leaves to
/// those who use it: the codes below them are the protocol's own and the
/// registered ones, which the node uses for its own closes. The reason is
/// UTF-8, as the protocol asks, and at most 123 bytes: with the code that
/// is the 125 bytes a close frame can hold.
///
/// It reads nothing but the payload.
pub fn close_payload_refusal(payload: &[u8]) -> Option<&'static str> {
    let Some((code, reason)) = payload.split_first_chunk::<2>() else {
        return Some("a close frame's payload starts with its 2-byte code");
    };
    if !(4000..=4999).contains(&u16::from_be_bytes(*code)) {
        return Some("a service's close code is 4000 to 4999");
    }
    if reason.len() > 123 || std::str::from_utf8(reason).is_err() {
        return Some("a close frame's reason is at most 123 bytes of UTF-8");
    }
    None
}

/// The code and the reason in the payload of a close frame that the node
/// takes. One it refuses ([`close_payload_refusal`]) fails in the
/// refusal's words, with the cause `argument`: what the caller gave is
/// wrong, nothing of the node's. Where a send enters and where a socket
/// keeps a payload both go through here.
pub fn close_payload(payload: &[u8]) -> Result<(u16, &str)> {
    if let Some(words) = close_payload_refusal(payload) {
        return Err(Error::caused(Cause::Argument, words));
    }
    // (Taken: two bytes of code, and the rest is UTF-8.)
    let (code, reason) = payload.split_first_chunk::<2>().expect("checked");
    let reason = std::str::from_utf8(reason).expect("checked");
    Ok((u16::from_be_bytes(*code), reason))
}

/// C++ `net::connection_base::close_code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseCode {
    /// The connection was closed as a result of server configuration
    Normal,
    /// There was another connection to the same peer
    Duplicate,
    /// The connection was closed because the peer sent an invalid message
    Error,
    /// The server is shutting down
    Shutdown,
    /// The server is restarting
    Restart,
}

/// C++ `connection_base::read_handler`: the next peer message (first byte
/// below 64), or `None` when the connection has ended.
pub type ReadHandler = Box<dyn FnOnce(Option<Vec<u8>>)>;
/// C++ `connection_base::write_handler`: whether the message was written.
/// Called on the thread that writes; it only tells the node.
pub type WriteHandler = Box<dyn FnOnce(bool) + Send>;

/// C++ `net::connection_base` (`peer_manager.hpp`): what the peer manager
/// holds of a socket that was handed to it. Lives on the node's execution
/// thread like the socket it is.
pub trait ConnectionBase {
    /// Queues a message. `callback`, if there is one, is told when it has
    /// been written or that it will not be.
    fn async_write(&self, data: Vec<u8>, callback: Option<WriteHandler>);
    /// Asks for the next peer message. One read at a time: the connection
    /// is not read further until the next call.
    fn async_read(&self, callback: ReadHandler);
    fn close(&self, code: CloseCode);
    /// Information for display
    fn endpoint(&self) -> String {
        String::new()
    }
    /// The number of the socket this connection is (Rust only: for logs).
    fn socket(&self) -> i32 {
        -1
    }
    /// C++ `usageRecord`: who is charged for what arrives on this
    /// connection.
    fn usage_record(&self) -> Option<crate::usage_meter::UsageHandle> {
        None
    }
}

/// C++ `DatabaseCallbacks::socketP2P`.
pub type SocketP2P = dyn Fn(Rc<dyn ConnectionBase>);

/// The head block of a run: the block whose state the run reads
/// (gofractally/psibase#2357).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockStamp {
    pub block_num: psibase::BlockNum,
    pub block_id: psibase::Checksum256,
}

/// Looks the head of the sending run up. Only a socket that reports it
/// calls this, and only while it is being sent to; the others (peers, the
/// log) cost the run nothing. `None` before the chain has a block.
pub type HeadBlock<'a> = &'a dyn Fn() -> Option<BlockStamp>;

/// The state every socket has (C++ `Socket` and `AutoCloseSocket`'s data
/// members). A socket that cannot close itself leaves the second half
/// untouched.
pub struct SocketBase {
    pub id: Cell<i32>,
    pub closed: Cell<bool>,
    weak_sockets: RefCell<Weak<Sockets>>,
    // AutoCloseSocket
    pub force_close: Cell<bool>,
    pub notify_close: Cell<bool>,
    pub auto_closing: Cell<bool>,
    pub receiving: Cell<bool>,
    pub close_locks: Cell<u16>,
    pub pending_recv: Cell<bool>,
    /// C++ `usageRecord` (under `usageMutex` there; a socket here belongs
    /// to one thread): who is charged for what the socket carries.
    usage: RefCell<Option<crate::usage_meter::UsageHandle>>,
    /// Whether x-admin said that what this socket carries is an admin's
    /// (an `AdminSocketRow`). A request has a socket of its own, so this is
    /// of one request. Never unset.
    admin: Cell<bool>,
}

impl Default for SocketBase {
    fn default() -> SocketBase {
        SocketBase {
            id: Cell::new(-1),
            closed: Cell::new(false),
            weak_sockets: RefCell::new(Weak::new()),
            force_close: Cell::new(false),
            notify_close: Cell::new(false),
            auto_closing: Cell::new(false),
            receiving: Cell::new(false),
            close_locks: Cell::new(0),
            pending_recv: Cell::new(false),
            usage: RefCell::new(None),
            admin: Cell::new(false),
        }
    }
}

impl SocketBase {
    pub fn new() -> SocketBase {
        SocketBase::default()
    }
    /// C++ `Socket::usage`.
    pub fn usage(&self) -> Option<crate::usage_meter::UsageHandle> {
        self.usage.borrow().clone()
    }
    /// C++ `Socket::usageUnless`: the record, unless it is `same`.
    pub fn usage_unless(
        &self,
        same: Option<&crate::usage_meter::UsageHandle>,
    ) -> Option<crate::usage_meter::UsageHandle> {
        let usage = self.usage.borrow();
        match (&*usage, same) {
            (Some(mine), Some(same)) if std::sync::Arc::ptr_eq(mine, same) => None,
            (None, _) => None,
            (Some(mine), _) => Some(mine.clone()),
        }
    }
    /// C++ `Socket::setUsage`.
    pub fn set_usage(&self, record: Option<crate::usage_meter::UsageHandle>) {
        *self.usage.borrow_mut() = record;
    }
    /// Whether x-admin said that this socket's request is an admin's.
    pub fn said_admin(&self) -> bool {
        self.admin.get()
    }
    /// x-admin said so (`native_functions.rs`, `apply_admin_socket`).
    pub fn say_admin(&self) {
        self.admin.set(true);
    }
    /// The socket set this socket is in, if it is in one.
    pub fn sockets(&self) -> Option<Rc<Sockets>> {
        self.weak_sockets.borrow().upgrade()
    }
}

impl Drop for SocketBase {
    /// C++ `Socket::~Socket`.
    fn drop(&mut self) {
        if let Some(sockets) = self.weak_sockets.borrow().upgrade() {
            if let Ok(mut inner) = sockets.inner.try_borrow_mut() {
                if let Some(pos) = inner.slot(self.id.get()) {
                    if pos < inner.available.len() {
                        inner.available[pos] = true;
                    }
                }
            }
        }
    }
}

/// C++ `Socket` and `AutoCloseSocket` in one trait: `can_auto_close` says
/// which it is.
pub trait Socket {
    fn base(&self) -> &SocketBase;
    /// `flags` are the socket kind's own.
    fn send(self: Rc<Self>, writer: &Writer, data: &[u8], flags: u32) -> Result<()>;
    /// What a service's `socketSend` calls: `send`, with the means to ask
    /// for the head block of the run that is sending (`None` if the sender
    /// is not a run). A socket that says which block its answers were read
    /// at (an HTTP request's) overrides this; the others have no use for
    /// the block.
    fn send_at(
        self: Rc<Self>,
        writer: &Writer,
        data: &[u8],
        flags: u32,
        _head: Option<HeadBlock<'_>>,
    ) -> Result<()> {
        self.send(writer, data, flags)
    }
    fn can_auto_close(&self) -> bool {
        false
    }
    fn supports_p2p(&self) -> bool {
        false
    }
    /// The socket becomes a peer connection: it gives itself to `connect`
    /// (the node's `socketP2P` callback) as a [`ConnectionBase`]. Only
    /// called if [`supports_p2p`](Self::supports_p2p) is true.
    fn enable_p2p(self: Rc<Self>, _connect: &SocketP2P) {
        debug_assert!(
            false,
            "Internal error: enable_p2p must be implemented if supports_p2p() is true"
        );
    }
    fn info(&self) -> SocketInfo;
    /// C++ `uiEventSink`: what the node's event hub sends this socket's
    /// events to, if it is a socket that can be sent events (a WebSocket).
    /// Whoever takes the sink may subscribe it: from here on the hub is
    /// told when the socket ends.
    fn ui_event_sink(&self) -> Option<std::sync::Arc<dyn crate::ui_events::UiEventSink>> {
        None
    }
    /// Called on shutdown. Drops whatever the socket holds of its
    /// connection.
    fn abandon(&self) {}
    /// The node is stopping and its connections are about to be dropped:
    /// a socket that still owes an answer gives the node's
    /// (gofractally/psibase#2419, `wait_ended`). The socket stays.
    fn end_wait(&self) {}
    /// Whether this stands for a socket of another thread in a change of
    /// flags ([`SocketRouter`]).
    fn is_stand_in(&self) -> bool {
        false
    }
    /// Flags of this socket were changed (after the change was applied to
    /// [`SocketBase`]). Only a stand-in for a socket of another thread
    /// ([`SocketRouter`]) does anything with it.
    fn flags_applied(&self, _mask: u32, _value: u32) {}

    /// \pre `closed` is true, `close_locks == 0`, and either `force_close`
    /// or `auto_closing` is true.
    ///
    /// Once this starts, any attempt to acquire a close lock or change
    /// `notify_close` or `auto_closing` fails.
    ///
    /// This MUST NOT run wasm directly. It posts its work to the executor
    /// of the socket:
    /// - if `notify_close` is set, call `x-http::close(id)`,
    /// - remove the socket ([`Sockets::remove_socket`]),
    /// - if required by the socket, send an error,
    /// - shut down and close the connection.
    fn on_close(self: Rc<Self>, _message: Option<String>) {}
    /// Called when the recv lock is acquired asynchronously. Posts to an
    /// executor; MUST NOT run wasm directly.
    fn on_lock(self: Rc<Self>, _lock: CloseLock) {
        debug_assert!(
            false,
            "on_lock must be implemented if a socket calls Sockets::lock_recv"
        );
    }
}

fn close_requested(socket: &SocketBase) -> bool {
    socket.force_close.get() || socket.auto_closing.get()
}

/// Once this is true, no reads will happen, writes are forbidden, and
/// changing flags is forbidden.
fn is_closing(socket: &SocketBase) -> bool {
    close_requested(socket) && socket.close_locks.get() == 0
}

fn try_consume_recv(socket: &SocketBase) -> bool {
    if socket.receiving.get() && socket.pending_recv.get() && !close_requested(socket) {
        socket.receiving.set(false);
        socket.pending_recv.set(false);
        socket.close_locks.set(socket.close_locks.get() + 1);
        true
    } else {
        false
    }
}

fn try_close(socket: &SocketBase) -> bool {
    if is_closing(socket) && !socket.closed.get() {
        socket.closed.set(true);
        // What the other threads read of it.
        if let Some(sockets) = socket.sockets() {
            sockets.live_closing(socket.id.get());
        }
        true
    } else {
        false
    }
}

/// Prevents a socket from being closed for as long as it lives.
pub struct CloseLock {
    sockets: Option<Rc<Sockets>>,
    socket: i32,
}

impl CloseLock {
    fn none() -> CloseLock {
        CloseLock {
            sockets: None,
            socket: -1,
        }
    }
    fn held(sockets: &Rc<Sockets>, socket: &SocketBase) -> CloseLock {
        CloseLock {
            sockets: Some(sockets.clone()),
            socket: socket.id.get(),
        }
    }
    /// C++ `explicit operator bool`.
    pub fn is_held(&self) -> bool {
        self.sockets.is_some()
    }
}

impl Drop for CloseLock {
    fn drop(&mut self) {
        let Some(sockets) = self.sockets.take() else {
            return;
        };
        let socket = {
            let inner = sockets.inner.borrow();
            if inner.stopped {
                return;
            }
            match inner.at(self.socket) {
                Some(socket) => socket.clone(),
                None => return,
            }
        };
        let base = socket.base();
        debug_assert!(base.close_locks.get() != 0);
        base.close_locks
            .set(base.close_locks.get().saturating_sub(1));
        if try_close(base) {
            socket.on_close(None);
        }
    }
}

/// A change of a socket's flags that waits for its section to be published.
pub struct SocketChange {
    pub socket: Rc<dyn Socket>,
    pub mask: u32,
    pub value: u32,
}

impl SocketChange {
    pub const SET_P2P_FLAG: u32 = 16;
}

/// The sockets a context holds a close lock on: closed, if they are to
/// close, when the context ends.
#[derive(Default)]
pub struct SocketAutoCloseSet {
    pub sockets: RefCell<BTreeSet<i32>>,
}

impl SocketAutoCloseSet {
    pub fn new() -> SocketAutoCloseSet {
        SocketAutoCloseSet::default()
    }

    /// Releases every lock of the set. `message`: why the context ended, if
    /// it failed; a socket that closes because of this passes it on.
    pub fn close(&self, _writer: &Writer, parent: &Sockets, message: Option<&str>) {
        parent.release_foreign(message);
        let mut to_close = Vec::new();
        {
            let inner = parent.inner.borrow();
            if inner.stopped {
                return;
            }
            for id in self.sockets.borrow().iter() {
                let Some(socket) = inner.at(*id) else {
                    continue;
                };
                debug_assert!(socket.can_auto_close());
                let base = socket.base();
                debug_assert!(base.close_locks.get() != 0);
                base.close_locks
                    .set(base.close_locks.get().saturating_sub(1));
                if try_close(base) {
                    to_close.push(socket.clone());
                }
            }
        }
        self.sockets.borrow_mut().clear();
        for socket in to_close {
            socket.on_close(message.map(str::to_string));
        }
    }

    pub fn owns(&self, parent: &Sockets, sock: &Rc<dyn Socket>) -> bool {
        let id = sock.base().id.get();
        if !self.sockets.borrow().contains(&id) {
            return false;
        }
        let inner = parent.inner.borrow();
        sock.base().auto_closing.get() && matches!(inner.at(id), Some(s) if Rc::ptr_eq(s, sock))
    }
}

impl Drop for SocketAutoCloseSet {
    fn drop(&mut self) {
        debug_assert!(
            self.sockets.borrow().is_empty() || std::thread::panicking(),
            "SocketAutoCloseSet must be explicitly closed before being destroyed"
        );
    }
}

fn update_socket_flags(sock: &SocketBase, mask: u32, value: u32, owner: &SocketAutoCloseSet) {
    use socket_flags::*;
    if mask & LOCK_CLOSE != 0 {
        if value & LOCK_CLOSE != 0 {
            if owner.sockets.borrow_mut().insert(sock.id.get()) {
                sock.close_locks.set(sock.close_locks.get() + 1);
            }
        } else {
            debug_assert!(sock.close_locks.get() != 0);
            if owner.sockets.borrow_mut().remove(&sock.id.get()) {
                sock.close_locks
                    .set(sock.close_locks.get().saturating_sub(1));
            }
        }
    }
    if mask & NOTIFY_CLOSE != 0 {
        sock.notify_close.set(value & NOTIFY_CLOSE != 0);
    }
    if mask & AUTO_CLOSE != 0 {
        sock.auto_closing.set(value & AUTO_CLOSE != 0);
    }
    if mask & RECV != 0 {
        sock.receiving.set(value & RECV != 0);
    }
}

fn check_socket_flags(sock: &SocketBase) -> i32 {
    // Once autoClose triggers, it can't be disabled
    if is_closing(sock) {
        WASI_ERRNO_ACCES
    } else {
        0
    }
}

/// What a socket set that does not hold a socket does with an operation
/// on it when the socket lives in another thread's set ([`SocketRouter`]):
/// plain data for that thread. `serial`: which socket had the number when
/// the operation was made ([`ForeignState::serial`]).
pub enum Foreign {
    /// `socketSend`. `head`: the head block of the sending run, taken when
    /// it sent.
    Send {
        fd: i32,
        serial: u32,
        data: Vec<u8>,
        flags: u32,
        head: Option<BlockStamp>,
    },
    /// `socketSetFlags`, when it takes effect for the socket's thread: at
    /// once (or when the section that made it is published), unless the
    /// context that made it holds the socket with `lockClose`; then when
    /// it lets go (the flag is cleared, or the context ends: `message` is
    /// why, if it failed). `lockClose` itself is never in `mask`: the lock
    /// is kept where the context runs, and the owning thread sees the
    /// changes when it is released, which is when they can first take
    /// effect there (a socket whose `autoClose` is set under the lock
    /// closes when the lock goes).
    Flags {
        fd: i32,
        serial: u32,
        mask: u32,
        value: u32,
        message: Option<String>,
    },
}

impl Foreign {
    pub fn fd(&self) -> i32 {
        match self {
            Foreign::Send { fd, .. } | Foreign::Flags { fd, .. } => *fd,
        }
    }
    pub fn serial(&self) -> u32 {
        match self {
            Foreign::Send { serial, .. } | Foreign::Flags { serial, .. } => *serial,
        }
    }
}

/// What any thread can know of a socket of another thread without asking
/// that thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForeignState {
    /// Which socket has the number: every socket a thread adds gets the
    /// thread's next serial.
    pub serial: u32,
    pub can_auto_close: bool,
    /// `closed` is set: its close has begun.
    pub closing: bool,
}

/// See [`Sockets::hold_for_block`].
#[derive(Default)]
struct BlockHold {
    /// The block whose `onBlock` is running.
    current: Option<(psibase::BlockNum, psibase::Checksum256)>,
    held: Vec<(psibase::BlockNum, psibase::Checksum256, Foreign)>,
}

const LIVE_CLOSING: u32 = 1;
const LIVE_AUTO_CLOSE: u32 = 2;
const LIVE_SERIAL_SHIFT: u32 = 2;
const LIVE_CHUNK: usize = 4096;
/// A thread's block of numbers is `1 << 20` positions.
const LIVE_CHUNKS: usize = (1 << 20) / LIVE_CHUNK;

/// One thread's sockets as other threads see them: a word a position, 0
/// where there is no socket. Written by the owning thread only (plain
/// stores), read by any.
struct LiveTable {
    chunks: [std::sync::OnceLock<Box<[std::sync::atomic::AtomicU32]>>; LIVE_CHUNKS],
}

impl LiveTable {
    fn new() -> LiveTable {
        LiveTable {
            chunks: [const { std::sync::OnceLock::new() }; LIVE_CHUNKS],
        }
    }
    fn word(&self, pos: usize, make: bool) -> Option<&std::sync::atomic::AtomicU32> {
        let chunk = self.chunks.get(pos / LIVE_CHUNK)?;
        let chunk = if make {
            chunk.get_or_init(|| {
                (0..LIVE_CHUNK)
                    .map(|_| std::sync::atomic::AtomicU32::new(0))
                    .collect()
            })
        } else {
            chunk.get()?
        };
        Some(&chunk[pos % LIVE_CHUNK])
    }
    fn get(&self, pos: usize) -> u32 {
        self.word(pos, false)
            .map_or(0, |w| w.load(std::sync::atomic::Ordering::SeqCst))
    }
    fn set(&self, pos: usize, value: u32) {
        if let Some(word) = self.word(pos, value != 0) {
            word.store(value, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

/// Gives an operation to the thread that owns the socket. `false`: that
/// thread has ended.
pub type ForeignPost = Box<dyn Fn(Foreign) -> bool + Send + Sync>;

struct RouterSlot {
    post: std::sync::OnceLock<ForeignPost>,
    live: std::sync::OnceLock<Box<LiveTable>>,
}

/// The threads of a node that have a socket set, by the number of their
/// block of socket numbers (`fd >> 20`; 0: the thread whose set gives the
/// low numbers): the way to each, and what each lets the others know of
/// its sockets. Shared by every thread; nothing in it is locked.
pub struct SocketRouter {
    slots: Vec<RouterSlot>,
}

/// The most threads with a socket set (far more than the store has
/// sessions for).
pub const MAX_SOCKET_THREADS: u32 = 128;

impl SocketRouter {
    pub fn new() -> std::sync::Arc<SocketRouter> {
        std::sync::Arc::new(SocketRouter {
            slots: (0..MAX_SOCKET_THREADS)
                .map(|_| RouterSlot {
                    post: std::sync::OnceLock::new(),
                    live: std::sync::OnceLock::new(),
                })
                .collect(),
        })
    }
    /// The thread of block `thread` takes operations on its sockets
    /// through `post`. Once for each thread.
    pub fn register(&self, thread: u32, post: ForeignPost) -> Result<()> {
        let Some(slot) = self.slots.get(thread as usize) else {
            return Err(Error::msg("too many threads have a socket set"));
        };
        check(
            slot.post.set(post).is_ok(),
            "a thread's sockets were registered twice",
        )
    }
    /// The thread a socket number belongs to.
    pub fn thread_of(fd: i32) -> u32 {
        (fd >> 20) as u32
    }
    fn live(&self, thread: u32) -> Option<&LiveTable> {
        Some(
            self.slots
                .get(thread as usize)?
                .live
                .get_or_init(|| Box::new(LiveTable::new())),
        )
    }
    /// What is known of socket `fd` (any thread's). `None`: there is no
    /// such socket.
    pub fn probe(&self, fd: i32) -> Option<ForeignState> {
        if fd < SocketRow::UNRESERVED_START {
            return None;
        }
        let slot = self.slots.get(Self::thread_of(fd) as usize)?;
        let word = slot.live.get()?.get((fd & ((1 << 20) - 1)) as usize);
        (word != 0).then_some(ForeignState {
            serial: word >> LIVE_SERIAL_SHIFT,
            can_auto_close: word & LIVE_AUTO_CLOSE != 0,
            closing: word & LIVE_CLOSING != 0,
        })
    }
    /// Gives `op` to the thread that owns its socket. `false`: there is
    /// no such thread (any more).
    pub fn post(&self, op: Foreign) -> bool {
        match self
            .slots
            .get(Self::thread_of(op.fd()) as usize)
            .and_then(|slot| slot.post.get())
        {
            Some(post) => post(op),
            None => false,
        }
    }
}

/// A change of flags of a socket of another thread that waits for the
/// context's lock on the socket to be released.
struct ForeignHeld {
    fd: i32,
    serial: u32,
    mask: u32,
    value: u32,
    /// The owning thread keeps a lock for this context (a socket the
    /// context opened there): it is told when the context lets go even if
    /// no flag changed.
    parked: bool,
}

/// Stands for a socket of another thread in a change of flags.
struct ForeignSocket {
    base: SocketBase,
    fd: i32,
    serial: u32,
    /// What the change does to the context's lock (`lockClose`), if
    /// anything.
    lock: Option<bool>,
    sockets: Weak<Sockets>,
}

impl Socket for ForeignSocket {
    fn base(&self) -> &SocketBase {
        &self.base
    }
    fn can_auto_close(&self) -> bool {
        true
    }
    fn send(self: Rc<Self>, _writer: &Writer, _data: &[u8], _flags: u32) -> Result<()> {
        Err(Error::msg(
            "a stand-in for a socket of another thread is not sent to",
        ))
    }
    fn info(&self) -> SocketInfo {
        unreachable!("a stand-in has no row")
    }
    fn is_stand_in(&self) -> bool {
        true
    }
    fn flags_applied(&self, mask: u32, value: u32) {
        if let Some(sockets) = self.sockets.upgrade() {
            sockets.foreign_flags_applied(
                self.fd,
                self.serial,
                self.lock,
                mask & 0xff & !socket_flags::LOCK_CLOSE,
                value,
            );
        }
    }
}

struct Inner {
    sockets: Vec<Option<Rc<dyn Socket>>>,
    available: Vec<bool>,
    stopped: bool,
    /// 0 in the node's set. In a thread's own set (plan T32) the numbers
    /// it gives are `base + position`: a block of the thread's own, so
    /// that no number of it is one of the node's or of another thread's.
    /// The reserved numbers are themselves in every set.
    base: i32,
}

impl Inner {
    /// Where the socket with this number is, if the number is one of this
    /// set's.
    fn slot(&self, id: i32) -> Option<usize> {
        if id < 0 {
            None
        } else if id < SocketRow::UNRESERVED_START {
            Some(id as usize)
        } else if id >> 20 != self.base >> 20 {
            // Another thread's block.
            None
        } else if self.base == 0 {
            Some(id as usize)
        } else if id >= self.base + SocketRow::UNRESERVED_START {
            Some((id - self.base) as usize)
        } else {
            None
        }
    }
    fn id(&self, pos: usize) -> i32 {
        if (pos as i32) < SocketRow::UNRESERVED_START {
            pos as i32
        } else {
            pos as i32 + self.base
        }
    }
    fn at(&self, id: i32) -> Option<&Rc<dyn Socket>> {
        self.sockets.get(self.slot(id)?)?.as_ref()
    }
}

/// The block of socket numbers of thread `n` (1, 2, ...) of a node: see
/// [`Sockets::new_thread`]. The node's own set gives the lowest free
/// number and stays far below the first block.
pub fn thread_socket_base(n: u32) -> i32 {
    ((n.clamp(1, 1023)) as i32) << 20
}

/// The node's sockets by number, and their `SocketRow`s in `nativeSession`.
pub struct Sockets {
    pub shared_db: SharedDatabase,
    inner: RefCell<Inner>,
    /// The node's threads with a socket set ([`Sockets::attach_router`]). A
    /// number of another thread's block is then that thread's socket:
    /// `send` and `set_flags` become messages to it.
    router: RefCell<Option<std::sync::Arc<SocketRouter>>>,
    /// Told every operation this set gives to another thread (counters).
    foreign_observer: RefCell<Option<Rc<dyn Fn(&Foreign)>>>,
    /// Changes of flags of sockets of another thread that wait for the
    /// context's lock on the socket to be released.
    foreign_held: RefCell<Vec<ForeignHeld>>,
    /// What a block's `onBlock` gave to sockets of other threads, until
    /// the block is the head ([`Sockets::hold_for_block`]).
    block_hold: RefCell<BlockHold>,
    /// The serial of the socket this set added last.
    serial: Cell<u32>,
    /// This set holds the reserved sockets only
    /// ([`Sockets::set_reserved_only`]).
    reserved_only: Cell<bool>,
    this: Weak<Sockets>,
}

impl Sockets {
    pub fn new(shared_db: SharedDatabase) -> Result<Rc<Sockets>> {
        // emptyRevision is okay, because we only need the subjective db
        let db = Database::new(shared_db.clone(), shared_db.empty_revision());
        {
            let _session = db.start_read()?;
            let key = psio::to_key(&socket_prefix());
            if db
                .kv_greater_equal_raw(SocketRow::DB, &key, key.len())?
                .is_some()
            {
                return Err(Error::msg("Socket table should start empty"));
            }
        }
        Ok(Rc::new_cyclic(|this| Sockets {
            shared_db,
            inner: RefCell::new(Inner {
                sockets: Vec::new(),
                available: Vec::new(),
                stopped: false,
                base: 0,
            }),
            router: RefCell::new(None),
            foreign_observer: RefCell::new(None),
            foreign_held: RefCell::new(Vec::new()),
            block_hold: RefCell::new(BlockHold::default()),
            serial: Cell::new(0),
            reserved_only: Cell::new(false),
            this: this.clone(),
        }))
    }

    /// This set becomes one of the node's ([`SocketRouter`]): its sockets
    /// can be named by services of other threads, and its services can
    /// name theirs. The caller registers the way to this thread
    /// ([`SocketRouter::register`]) if the set is to hold sockets.
    pub fn attach_router(&self, router: std::sync::Arc<SocketRouter>) {
        *self.router.borrow_mut() = Some(router);
    }
    /// The other threads have ended: a number of another thread's block is
    /// no socket again.
    pub fn detach_router(&self) {
        *self.router.borrow_mut() = None;
    }
    /// See the field `foreign_observer`.
    pub fn observe_foreign(&self, observer: Option<Rc<dyn Fn(&Foreign)>>) {
        *self.foreign_observer.borrow_mut() = observer;
    }
    /// The number of this set's block of socket numbers.
    pub fn thread_number(&self) -> u32 {
        (self.inner.borrow().base >> 20) as u32
    }
    /// What the other threads are to know of this set's socket at `id`
    /// (0: there is none).
    fn live_set(&self, id: i32, word: u32) {
        if id < SocketRow::UNRESERVED_START {
            return;
        }
        if let Some(router) = &*self.router.borrow() {
            if let Some(live) = router.live(SocketRouter::thread_of(id)) {
                live.set((id & ((1 << 20) - 1)) as usize, word);
            }
        }
    }
    fn live_word(&self, id: i32) -> u32 {
        if id < SocketRow::UNRESERVED_START {
            return 0;
        }
        match &*self.router.borrow() {
            Some(router) => router
                .live(SocketRouter::thread_of(id))
                .map_or(0, |live| live.get((id & ((1 << 20) - 1)) as usize)),
            None => 0,
        }
    }
    /// The serial of this set's socket `fd`, as the other threads read it
    /// (`None`: no socket, or the set is not one of a node's).
    pub fn serial_of(&self, fd: i32) -> Option<u32> {
        let word = self.live_word(fd);
        (word != 0).then_some(word >> LIVE_SERIAL_SHIFT)
    }
    /// The close of this set's socket `id` has begun.
    fn live_closing(&self, id: i32) {
        let word = self.live_word(id);
        if word != 0 {
            self.live_set(id, word | LIVE_CLOSING);
        }
    }
    /// A socket was added at `id`.
    fn live_add(&self, id: i32, can_auto_close: bool) {
        if self.router.borrow().is_none() {
            return;
        }
        // (30 bits; 0 is never a serial)
        let serial = (self.serial.get() + 1) & (u32::MAX >> LIVE_SERIAL_SHIFT);
        let serial = serial.max(1);
        self.serial.set(serial);
        self.live_set(
            id,
            (serial << LIVE_SERIAL_SHIFT) | if can_auto_close { LIVE_AUTO_CLOSE } else { 0 },
        );
    }

    /// This set never holds any socket but the reserved ones (the set of
    /// the thread that executes blocks, which serves no connection): every
    /// other number is another thread's, also those of the low block.
    pub fn set_reserved_only(&self) {
        self.reserved_only.set(true);
    }

    /// Whether `fd` is a number of another thread's block.
    pub fn is_foreign(&self, fd: i32) -> bool {
        fd >= SocketRow::UNRESERVED_START
            && (self.reserved_only.get() || self.inner.borrow().slot(fd).is_none())
    }

    /// What is known here of a socket of another thread, or the errno a
    /// service gets for naming it: `EBADF` if there is none (or this set is
    /// not one of a node's).
    fn foreign_state(&self, fd: i32) -> std::result::Result<ForeignState, i32> {
        if !self.is_foreign(fd) {
            return Err(WASI_ERRNO_BADF);
        }
        let Some(router) = self.router.borrow().clone() else {
            return Err(WASI_ERRNO_BADF);
        };
        router.probe(fd).ok_or(WASI_ERRNO_BADF)
    }

    /// Gives an operation to the thread that owns its socket. Whether that
    /// thread took it.
    fn post_foreign(&self, op: Foreign) -> bool {
        {
            let mut hold = self.block_hold.borrow_mut();
            if let Some((num, id)) = hold.current {
                if self.router.borrow().is_none() {
                    return false;
                }
                hold.held.push((num, id, op));
                return true;
            }
        }
        self.post_foreign_now(op)
    }

    fn post_foreign_now(&self, op: Foreign) -> bool {
        let Some(router) = self.router.borrow().clone() else {
            return false;
        };
        if let Some(observer) = self.foreign_observer.borrow().clone() {
            observer(&op);
        }
        router.post(op)
    }

    /// From here until [`Sockets::end_block_hold`], what this thread's
    /// services give to sockets of other threads is kept and not sent: it
    /// is said in `onBlock` of block `num` (`id`), which is not the head
    /// yet. A reply that says "in block `num`" must not reach its caller
    /// before a query can read that block (gofractally/psibase#2419).
    pub fn hold_for_block(&self, num: psibase::BlockNum, id: psibase::Checksum256) {
        self.block_hold.borrow_mut().current = Some((num, id));
    }

    pub fn end_block_hold(&self) {
        self.block_hold.borrow_mut().current = None;
    }

    /// The head is published and is block `head_num`. `id_at`: the id of
    /// the block with a number on the head's chain. What was held for a
    /// block of that chain is sent, in the order it was given. What was
    /// held for a block that is not on it, at or below the head, is lost:
    /// each socket is sent `lost()` in place of its reply (once), and the
    /// changes of its flags are made. What was held for a later block
    /// stays.
    pub fn release_block_hold(
        &self,
        head_num: psibase::BlockNum,
        id_at: &dyn Fn(psibase::BlockNum) -> Option<psibase::Checksum256>,
        lost: &dyn Fn() -> Vec<u8>,
    ) {
        if self.block_hold.borrow().held.is_empty() {
            return;
        }
        let held = std::mem::take(&mut self.block_hold.borrow_mut().held);
        let mut stay = Vec::new();
        let mut told: Vec<(i32, u32)> = Vec::new();
        let mut ids: Vec<(psibase::BlockNum, Option<psibase::Checksum256>)> = Vec::new();
        for (num, id, op) in held {
            if num > head_num {
                stay.push((num, id, op));
                continue;
            }
            let at = match ids.iter().find(|(n, _)| *n == num) {
                Some((_, at)) => *at,
                None => {
                    let at = id_at(num);
                    ids.push((num, at));
                    at
                }
            };
            if at == Some(id) {
                self.post_foreign_now(op);
                continue;
            }
            match op {
                Foreign::Send {
                    fd,
                    serial,
                    flags,
                    head,
                    ..
                } => {
                    if !told.contains(&(fd, serial)) {
                        told.push((fd, serial));
                        let _ = flags;
                        let _ = head;
                        self.post_foreign_now(Foreign::Send {
                            fd,
                            serial,
                            data: lost(),
                            flags: 0,
                            head: None,
                        });
                    }
                }
                flags @ Foreign::Flags { .. } => {
                    self.post_foreign_now(flags);
                }
            }
        }
        if !stay.is_empty() {
            let mut hold = self.block_hold.borrow_mut();
            stay.append(&mut hold.held);
            hold.held = stay;
        }
    }

    /// How many operations wait for their block to be the head (tests).
    pub fn block_hold_len(&self) -> usize {
        self.block_hold.borrow().held.len()
    }

    /// A stand-in for socket `fd` of another thread in a change of flags,
    /// or the errno of the change.
    fn foreign_socket(
        &self,
        fd: i32,
        lock: Option<bool>,
    ) -> std::result::Result<Rc<ForeignSocket>, i32> {
        let state = self.foreign_state(fd)?;
        if !state.can_auto_close {
            return Err(WASI_ERRNO_NOTSUP);
        }
        // Once autoClose triggers, it can't be disabled
        if state.closing {
            return Err(WASI_ERRNO_ACCES);
        }
        let base = SocketBase::new();
        base.id.set(fd);
        Ok(Rc::new(ForeignSocket {
            base,
            fd,
            serial: state.serial,
            lock,
            sockets: self.this.clone(),
        }))
    }

    /// A context of this thread opened socket `fd` on another thread
    /// (`socketOpen`), which keeps a close lock on it for the context: the
    /// lock is this context's from here, released when it clears
    /// `lockClose` or ends ([`SocketAutoCloseSet::close`]), with the flags
    /// it set meanwhile.
    pub fn hold_foreign(&self, fd: i32, serial: u32) {
        self.foreign_held.borrow_mut().push(ForeignHeld {
            fd,
            serial,
            mask: 0,
            value: 0,
            parked: true,
        });
    }

    /// A change of flags of a socket of another thread has taken effect
    /// here. See [`Foreign::Flags`].
    fn foreign_flags_applied(
        &self,
        fd: i32,
        serial: u32,
        lock: Option<bool>,
        mask: u32,
        value: u32,
    ) {
        let value = value & mask;
        let send = {
            let mut held = self.foreign_held.borrow_mut();
            let pos = held.iter().position(|h| h.fd == fd && h.serial == serial);
            match (lock, pos) {
                (Some(true), None) => {
                    held.push(ForeignHeld {
                        fd,
                        serial,
                        mask,
                        value,
                        parked: false,
                    });
                    None
                }
                (Some(true) | None, Some(pos)) => {
                    let h = &mut held[pos];
                    h.mask |= mask;
                    h.value = (h.value & !mask) | value;
                    None
                }
                (Some(false), Some(pos)) => {
                    let h = held.remove(pos);
                    Some((h.mask | mask, (h.value & !mask) | value, h.parked))
                }
                (Some(false) | None, None) => Some((mask, value, false)),
            }
        };
        if let Some((mask, value, parked)) = send {
            if mask != 0 || parked {
                self.post_foreign(Foreign::Flags {
                    fd,
                    serial,
                    mask,
                    value,
                    message: None,
                });
            }
        }
    }

    /// A context of this thread has ended: the locks it held on sockets of
    /// another thread are released.
    fn release_foreign(&self, message: Option<&str>) {
        if self.foreign_held.borrow().is_empty() {
            return;
        }
        let held = std::mem::take(&mut *self.foreign_held.borrow_mut());
        for h in held {
            if h.mask != 0 || message.is_some() || h.parked {
                self.post_foreign(Foreign::Flags {
                    fd: h.fd,
                    serial: h.serial,
                    mask: h.mask,
                    value: h.value,
                    message: message.map(str::to_string),
                });
            }
        }
    }

    /// Not in the C++ (plan T32): the socket set of a thread that serves
    /// requests and is not the node thread. It holds the sockets of the
    /// requests that thread is serving and nothing else: their numbers come
    /// from the thread's own block (`base`, [`thread_socket_base`]), their
    /// rows are the thread's own while the request is served (`shared_db`
    /// is a handle that is not the writer:
    /// `SharedDatabase::kv_write_subjective`; the row of a socket that
    /// outlives its run is published, [`Sockets::keep`]), and a number
    /// that is not in the set is another thread's ([`SocketRouter`]).
    pub fn new_thread(shared_db: SharedDatabase, base: i32) -> Rc<Sockets> {
        debug_assert!(base > 0 && !shared_db.is_writer());
        Rc::new_cyclic(|this| Sockets {
            shared_db,
            inner: RefCell::new(Inner {
                sockets: Vec::new(),
                available: Vec::new(),
                stopped: false,
                base,
            }),
            router: RefCell::new(None),
            foreign_observer: RefCell::new(None),
            foreign_held: RefCell::new(Vec::new()),
            block_hold: RefCell::new(BlockHold::default()),
            serial: Cell::new(0),
            reserved_only: Cell::new(false),
            this: this.clone(),
        })
    }

    /// Whether this is a thread's own set ([`Sockets::new_thread`]).
    pub fn is_thread_set(&self) -> bool {
        self.inner.borrow().base != 0
    }

    fn rc(&self) -> Rc<Sockets> {
        self.this.upgrade().expect("in use")
    }

    /// See [`Socket::end_wait`]: every socket of this set.
    pub fn end_waits(&self) {
        let sockets: Vec<Rc<dyn Socket>> = self
            .inner
            .borrow()
            .sockets
            .iter()
            .flatten()
            .cloned()
            .collect();
        for socket in sockets {
            socket.end_wait();
        }
    }

    pub fn shutdown(&self) {
        let sockets = {
            let mut inner = self.inner.borrow_mut();
            inner.stopped = true;
            std::mem::take(&mut inner.sockets)
        };
        for socket in sockets.iter().flatten() {
            self.live_set(socket.base().id.get(), 0);
            socket.abandon();
        }
    }

    /// A thread's own set, after a run that is given up before anything of
    /// it left the thread (it was cut off at the thread's budget, or met a
    /// module the thread does not load, and runs again elsewhere): the
    /// run's socket, if its context did not close it, is dropped without
    /// its close being run, and its row with it. Whether it was still here.
    pub fn drop_socket(&self, socket: &Rc<dyn Socket>) -> bool {
        let id = socket.base().id.get();
        let dropped = {
            let mut inner = self.inner.borrow_mut();
            debug_assert!(inner.base != 0);
            match (inner.slot(id), inner.at(id)) {
                (Some(pos), Some(s)) if Rc::ptr_eq(s, socket) => {
                    inner.available[pos] = true;
                    inner.sockets[pos].take()
                }
                _ => None,
            }
        };
        let Some(dropped) = dropped else {
            return false;
        };
        self.live_set(id, 0);
        *dropped.base().weak_sockets.borrow_mut() = Weak::new();
        dropped.base().closed.set(true);
        dropped.abandon();
        self.shared_db
            .drop_thread_row(&psio::to_key(&socket_key(id)));
        true
    }

    /// Whether `socket` is (still) in this set.
    pub fn holds(&self, socket: &Rc<dyn Socket>) -> bool {
        matches!(self.inner.borrow().at(socket.base().id.get()), Some(s) if Rc::ptr_eq(s, socket))
    }

    /// A thread's own set: `socket` outlives the run that made it (the
    /// service keeps the request to answer it later). Its row, which was
    /// the thread's own, is published: any thread's service may read it
    /// from here on.
    pub fn keep(&self, writer: &Writer, socket: &Rc<dyn Socket>) -> Result<()> {
        let key = psio::to_key(&socket_key(socket.base().id.get()));
        Ok(self.shared_db.publish_thread_row(writer, &key)?)
    }

    /// How many sockets there are (Rust only: tests and metrics).
    pub fn count(&self) -> usize {
        self.inner.borrow().sockets.iter().flatten().count()
    }

    /// `head`: gives the head block of the run that sends, if it is a run.
    pub fn send(
        &self,
        writer: &Writer,
        fd: i32,
        buf: &[u8],
        flags: u32,
        head: Option<HeadBlock<'_>>,
    ) -> Result<i32> {
        // The payload of a close frame is checked here, where every send
        // enters, so that the service is told at its call whatever
        // becomes of the send: before the socket is looked up (a bad
        // payload for a number that is no socket fails as a bad payload),
        // before the send is held for a block ([`Sockets::hold_for_block`])
        // and before it becomes plain data for another thread. What a
        // socket refuses when a held send is let go, or when the send
        // arrives from another thread, no service is told. Whether the
        // socket is one that takes the flag is still the socket's to say,
        // where the send reaches it.
        if flags == WEB_SOCKET_CLOSE {
            close_payload(buf)?;
        }
        let Some(socket) = self.get(fd) else {
            // Another thread's socket, if there is one with this number:
            // the owner sends. (What the socket makes of the bytes, which
            // the caller would have had as a failure of the send, is the
            // owner's to log.)
            let state = match self.foreign_state(fd) {
                Ok(state) => state,
                Err(errno) => return Ok(errno),
            };
            // From here something of the run is outside its thread.
            self.shared_db.commit_run()?;
            let taken = self.post_foreign(Foreign::Send {
                fd,
                serial: state.serial,
                data: buf.to_vec(),
                flags,
                head: head.and_then(|head| head()),
            });
            return Ok(if taken { 0 } else { WASI_ERRNO_BADF });
        };
        socket.send_at(writer, buf, flags, head)?;
        Ok(0)
    }

    /// `owner`: the context that serves the socket; the socket is then
    /// closed when the context ends unless the service clears `autoClose`.
    /// `db`: write the row through a section that is open there instead of
    /// directly.
    pub fn add(
        &self,
        writer: &Writer,
        socket: &Rc<dyn Socket>,
        owner: Option<&SocketAutoCloseSet>,
        db: Option<&Database>,
    ) -> Result<()> {
        {
            let mut inner = self.inner.borrow_mut();
            check(!inner.stopped, "Shutting down")?;
            check(!self.reserved_only.get(), "this thread keeps no sockets")?;
            let start = (SocketRow::UNRESERVED_START - 1) as usize;
            let pos = inner
                .available
                .iter()
                .enumerate()
                .skip(start + 1)
                .find(|(_, free)| **free)
                .map(|(pos, _)| pos);
            let base = socket.base();
            if let Some(pos) = pos {
                base.id.set(inner.id(pos));
                inner.sockets[pos] = Some(socket.clone());
                inner.available[pos] = false;
            } else {
                // (a set's block of numbers)
                check(inner.sockets.len() < (1 << 20), "Too many open sockets")?;
                // Numbers below unreservedStart are only given by `set`.
                while inner.sockets.len() < SocketRow::UNRESERVED_START as usize {
                    inner.sockets.push(None);
                    inner.available.push(true);
                }
                let pos = inner.sockets.len();
                base.id.set(inner.id(pos));
                inner.sockets.push(Some(socket.clone()));
                inner.available.push(false);
            }
            if let Some(owner) = owner {
                debug_assert!(socket.can_auto_close());
                debug_assert!(base.close_locks.get() == 0);
                base.auto_closing.set(true);
                base.close_locks.set(1);
                owner.sockets.borrow_mut().insert(base.id.get());
            }
            *base.weak_sockets.borrow_mut() = self.this.clone();
        }
        self.live_add(socket.base().id.get(), socket.can_auto_close());
        let row = SocketRow {
            fd: socket.base().id.get(),
            info: socket.info(),
        };
        match db {
            Some(db) => db.kv_put(SocketRow::DB, &row.key(), &row)?,
            None => self.shared_db.kv_put_subjective(
                writer,
                SocketRow::DB,
                &psio::to_key(&row.key()),
                &psio::to_pssz(&row),
            )?,
        }
        Ok(())
    }

    /// Puts a socket at a reserved number.
    pub fn set(&self, writer: &Writer, fd: i32, socket: &Rc<dyn Socket>) -> Result<()> {
        if !self.set_in_place(fd, socket)? {
            let row = SocketRow {
                fd,
                info: socket.info(),
            };
            self.shared_db.kv_put_subjective(
                writer,
                SocketRow::DB,
                &psio::to_key(&row.key()),
                &psio::to_pssz(&row),
            )?;
        }
        Ok(())
    }

    /// [`Sockets::set`] without the row: for a thread's own set, whose
    /// reserved sockets (the log) have their rows from the node thread.
    /// Whether a socket was there already.
    pub fn set_in_place(&self, fd: i32, socket: &Rc<dyn Socket>) -> Result<bool> {
        let existing;
        {
            let mut inner = self.inner.borrow_mut();
            check(!inner.stopped, "Shutting down")?;
            check(fd >= 0, "invalid fd")?;
            check(
                fd < SocketRow::UNRESERVED_START,
                "Can only set reserved socket numbers",
            )?;
            let pos = fd as usize;
            if pos + 1 > inner.available.len() {
                inner.available.resize(pos + 1, true);
                inner.sockets.resize_with(pos + 1, || None);
            }
            if !inner.available[pos] {
                let old = inner.sockets[pos].clone().expect("not available");
                check(
                    old.info() == socket.info(),
                    "Replacing socket does not match",
                )?;
                *old.base().weak_sockets.borrow_mut() = Weak::new();
                inner.sockets[pos] = Some(socket.clone());
                socket.base().id.set(fd);
                existing = true;
            } else {
                socket.base().id.set(fd);
                inner.sockets[pos] = Some(socket.clone());
                inner.available[pos] = false;
                existing = false;
            }
            *socket.base().weak_sockets.borrow_mut() = self.this.clone();
        }
        Ok(existing)
    }

    /// C++ `Sockets::remove(writer, socket, db)`.
    pub fn remove(
        &self,
        writer: &Writer,
        socket: &Rc<dyn Socket>,
        db: Option<&Database>,
    ) -> Result<()> {
        let id = socket.base().id.get();
        let matched = {
            let mut inner = self.inner.borrow_mut();
            match (inner.slot(id), inner.at(id)) {
                (Some(pos), Some(s)) if Rc::ptr_eq(s, socket) => {
                    socket.base().closed.set(true);
                    inner.sockets[pos] = None;
                    true
                }
                _ => false,
            }
        };
        if matched {
            self.live_set(id, 0);
            let key = socket_key(id);
            match db {
                Some(db) => db.kv_remove(SocketRow::DB, &key)?,
                None => self.shared_db.kv_remove_subjective(
                    writer,
                    SocketRow::DB,
                    &psio::to_key(&key),
                )?,
            }
        }
        Ok(())
    }

    /// C++ `Socket::remove(writer)`: the socket leaves the set, its row is
    /// removed and its number is free again.
    pub fn remove_socket(&self, writer: &Writer, socket: &dyn Socket) -> Result<()> {
        let base = socket.base();
        if base.sockets().is_none() {
            return Ok(());
        }
        let id = base.id.get();
        self.shared_db.kv_remove_subjective(
            writer,
            SocketRow::DB,
            &psio::to_key(&socket_key(id)),
        )?;
        *base.weak_sockets.borrow_mut() = Weak::new();
        self.live_set(id, 0);
        let removed = {
            let mut inner = self.inner.borrow_mut();
            match inner.slot(id) {
                Some(pos) => {
                    if pos < inner.available.len() {
                        inner.available[pos] = true;
                    }
                    if !inner.stopped && pos < inner.sockets.len() {
                        inner.sockets[pos].take()
                    } else {
                        None
                    }
                }
                None => None,
            }
        };
        // Dropped outside the borrow: the last reference may go here.
        drop(removed);
        Ok(())
    }

    /// C++ `Socket::writeInfo`.
    pub fn write_info(&self, writer: &Writer, socket: &dyn Socket) -> Result<()> {
        if socket.base().sockets().is_none() {
            return Ok(());
        }
        let row = SocketRow {
            fd: socket.base().id.get(),
            info: socket.info(),
        };
        self.shared_db
            .kv_put_subjective(
                writer,
                SocketRow::DB,
                &psio::to_key(&row.key()),
                &psio::to_pssz(&row),
            )
            .map_err(Error::from)
    }

    /// C++ `AutoCloseSocket::replace`: `other` takes the place, the number
    /// and the flags of `socket` (an HTTP request that became a WebSocket).
    /// A pending asyncClose and lockRecv are not preserved, because they
    /// depend on the underlying connection.
    pub fn replace(
        &self,
        writer: &Writer,
        socket: &dyn Socket,
        other: Rc<dyn Socket>,
    ) -> Result<()> {
        let old = socket.base();
        if old.sockets().is_none() {
            return Ok(());
        }
        let id = old.id.get();
        let row = SocketRow {
            fd: id,
            info: other.info(),
        };
        {
            let new = other.base();
            new.id.set(id);
            // What the replacement carries is charged to the same identity
            new.set_usage(old.usage());
            *new.weak_sockets.borrow_mut() = std::mem::take(&mut *old.weak_sockets.borrow_mut());
            new.notify_close.set(old.notify_close.get());
            new.auto_closing.set(old.auto_closing.get());
            new.receiving.set(old.receiving.get());
            new.close_locks.set(old.close_locks.get());
        }
        let previous = {
            let mut inner = self.inner.borrow_mut();
            let pos = inner.slot(id).expect("a socket of this set");
            inner.sockets[pos].replace(other)
        };
        self.shared_db.kv_put_subjective(
            writer,
            SocketRow::DB,
            &psio::to_key(&row.key()),
            &psio::to_pssz(&row),
        )?;
        drop(previous);
        Ok(())
    }

    /// `diff`: a section is open; the change is recorded there and applied
    /// when the section is published.
    pub fn set_flags(
        &self,
        fd: i32,
        mask: u32,
        value: u32,
        owner: &SocketAutoCloseSet,
        diff: Option<&mut Vec<SocketChange>>,
    ) -> i32 {
        let mut mask = mask;
        let socket = match self.get(fd) {
            Some(socket) => socket,
            None => {
                // The lock of a context on a socket of another thread is
                // kept here (`foreign_flags_applied`), not in the stand-in.
                let lock = (mask & socket_flags::LOCK_CLOSE != 0)
                    .then_some(value & socket_flags::LOCK_CLOSE != 0);
                mask &= !socket_flags::LOCK_CLOSE;
                match self.foreign_socket(fd, lock) {
                    Ok(stand_in) => stand_in as Rc<dyn Socket>,
                    Err(errno) => return errno,
                }
            }
        };
        if !socket.can_auto_close() {
            return WASI_ERRNO_NOTSUP;
        }
        let err = check_socket_flags(socket.base());
        if err != 0 {
            return err;
        }
        match diff {
            Some(diff) => diff.push(SocketChange {
                socket,
                mask: mask & 0xff,
                value: value & 0xff,
            }),
            None => {
                update_socket_flags(socket.base(), mask, value, owner);
                socket.flags_applied(mask, value);
                let acquire_lock = try_consume_recv(socket.base());
                let close = try_close(socket.base());
                if acquire_lock {
                    let lock = CloseLock::held(&self.rc(), socket.base());
                    socket.clone().on_lock(lock);
                }
                if close {
                    socket.on_close(None);
                }
            }
        }
        0
    }

    /// C++ `Sockets::enableP2P`: a WebSocket is handed to the peer
    /// manager. `diff`: a section is open; the hand-over happens when the
    /// section is published.
    pub fn enable_p2p(
        &self,
        fd: i32,
        diff: Option<&mut Vec<SocketChange>>,
        connect: &SocketP2P,
    ) -> i32 {
        let Some(socket) = self.get(fd) else {
            return WASI_ERRNO_BADF;
        };
        if !socket.supports_p2p() {
            return WASI_ERRNO_NOTSUP;
        }
        if is_closing(socket.base()) {
            return WASI_ERRNO_ACCES;
        }
        match diff {
            Some(diff) => diff.push(SocketChange {
                socket,
                mask: SocketChange::SET_P2P_FLAG,
                value: SocketChange::SET_P2P_FLAG,
            }),
            None => socket.enable_p2p(connect),
        }
        0
    }

    /// The socket with this id, if there is one.
    pub fn get(&self, fd: i32) -> Option<Rc<dyn Socket>> {
        self.inner.borrow().at(fd).cloned()
    }

    /// Marks a socket for closing. This is irreversible and cannot be
    /// affected directly by wasm. Called when the socket is closed at the
    /// remote end, when there is an error, or when other conditions on the
    /// host cause the connection to be closed.
    pub fn async_close(&self, socket: &Rc<dyn Socket>) {
        socket.base().force_close.set(true);
        if try_close(socket.base()) {
            socket.clone().on_close(None);
        }
    }

    /// Prevents the socket from being closed.
    pub fn lock_close(&self, socket: &dyn Socket) -> CloseLock {
        let base = socket.base();
        if !base.closed.get() {
            base.close_locks.set(base.close_locks.get() + 1);
            CloseLock::held(&self.rc(), base)
        } else {
            CloseLock::none()
        }
    }

    /// Either returns an acquired lock or causes `on_lock` to be called as
    /// soon as the lock can be acquired. If the socket is closed, `on_lock`
    /// might never be called.
    pub fn lock_recv(&self, socket: &dyn Socket) -> CloseLock {
        let base = socket.base();
        debug_assert!(!base.pending_recv.get());
        if base.closed.get() {
            CloseLock::none()
        } else if base.receiving.get() {
            base.receiving.set(false);
            base.close_locks.set(base.close_locks.get() + 1);
            CloseLock::held(&self.rc(), base)
        } else {
            base.pending_recv.set(true);
            CloseLock::none()
        }
    }

    /// The lock becomes one of `owner`'s: released when its context ends.
    pub fn set_owner(&self, mut lock: CloseLock, owner: &SocketAutoCloseSet) {
        debug_assert!(lock.is_held());
        let inserted = owner.sockets.borrow_mut().insert(lock.socket);
        debug_assert!(inserted);
        lock.sockets = None;
        lock.socket = -1;
    }

    /// Applies the changes of a section that is being published. `false`:
    /// one of them cannot be applied any more and none was.
    /// `connect`: the `socketP2P` callback, for a change that hands a
    /// socket to the peer manager.
    pub fn apply_changes(
        &self,
        mut diff: Vec<SocketChange>,
        owner: &SocketAutoCloseSet,
        connect: Option<&SocketP2P>,
    ) -> bool {
        for change in &diff {
            if check_socket_flags(change.socket.base()) != 0 {
                return false;
            }
        }
        for change in &diff {
            update_socket_flags(change.socket.base(), change.mask, change.value, owner);
            if change.mask & SocketChange::SET_P2P_FLAG == 0 {
                change.socket.flags_applied(change.mask, change.value);
            }
        }
        // Processing pending locks has to come after updating all sockets,
        // because autoClose might be disabled and then re-enabled again in
        // the changeset.
        for change in &mut diff {
            change.value &= SocketChange::SET_P2P_FLAG;
            if try_consume_recv(change.socket.base()) {
                change.value |= socket_flags::RECV;
            }
            if try_close(change.socket.base()) {
                change.value |= socket_flags::LOCK_CLOSE;
            }
        }
        for change in diff {
            if change.value & socket_flags::RECV != 0 {
                let lock = CloseLock::held(&self.rc(), change.socket.base());
                change.socket.clone().on_lock(lock);
            }
            if change.value & SocketChange::SET_P2P_FLAG != 0 {
                if let Some(connect) = connect {
                    change.socket.clone().enable_p2p(connect);
                }
            }
            if change.value & socket_flags::LOCK_CLOSE != 0 {
                change.socket.on_close(None);
            }
        }
        true
    }
}

#[cfg(test)]
mod close_payload_tests {
    //! The payload a service gives the frame that closes its WebSocket:
    //! 2 bytes of code, the high byte first, then the reason. The cases
    //! are those of the node program written in C++
    //! (`libraries/psibase/common/tests/close_payload.cpp`), so that the
    //! two programs take and refuse the same payloads in the same words.
    use super::*;

    const NO_CODE: &str = "a close frame's payload starts with its 2-byte code";
    const NOT_A_SERVICES: &str = "a service's close code is 4000 to 4999";
    const NOT_TEXT: &str = "a close frame's reason is at most 123 bytes of UTF-8";

    fn payload(code: u16, reason: &[u8]) -> Vec<u8> {
        [&code.to_be_bytes()[..], reason].concat()
    }

    fn refusal_of(code: u16, reason: &[u8]) -> Option<&'static str> {
        close_payload_refusal(&payload(code, reason))
    }

    #[test]
    fn the_codes_high_byte_first_then_the_reason() {
        // 4401 is 0x1131
        assert_eq!(close_payload(b"\x11\x31no").unwrap(), (4401, "no"));
        assert_eq!(close_payload(&[0x0f, 0xa0]).unwrap(), (4000, ""));
        assert_eq!(close_payload(&[0x13, 0x87]).unwrap(), (4999, ""));
    }

    #[test]
    fn what_the_node_takes() {
        // Both ends of the codes, no reason, the longest reason, a reason
        // that is not ASCII
        assert_eq!(refusal_of(4000, b""), None);
        assert_eq!(refusal_of(4999, b""), None);
        assert_eq!(refusal_of(4401, b"invalid_token"), None);
        assert_eq!(refusal_of(4401, &[b'x'; 123]), None);
        assert_eq!(refusal_of(4321, "gr\u{fc}\u{df}e".as_bytes()), None);
        assert_eq!(
            close_payload(&payload(4321, "gr\u{fc}\u{df}e".as_bytes())).unwrap(),
            (4321, "gr\u{fc}\u{df}e")
        );
    }

    #[test]
    fn each_refusal_in_its_own_words() {
        assert_eq!(close_payload_refusal(b""), Some(NO_CODE));
        assert_eq!(close_payload_refusal(b"\x11"), Some(NO_CODE));

        // The codes on either side of a service's, and the ones a
        // protocol keeps for itself, the node's own among them
        assert_eq!(refusal_of(3999, b""), Some(NOT_A_SERVICES));
        assert_eq!(refusal_of(5000, b""), Some(NOT_A_SERVICES));
        assert_eq!(refusal_of(0, b""), Some(NOT_A_SERVICES));
        assert_eq!(refusal_of(1000, b""), Some(NOT_A_SERVICES));
        assert_eq!(refusal_of(1008, b"too slow"), Some(NOT_A_SERVICES));
        assert_eq!(refusal_of(65535, b""), Some(NOT_A_SERVICES));

        // One byte too long, and what is not UTF-8: a byte that starts
        // nothing, a sequence cut short, a longer form of a short
        // character, half of a pair
        assert_eq!(refusal_of(4401, &[b'x'; 124]), Some(NOT_TEXT));
        assert_eq!(refusal_of(4401, b"\xff\xfe"), Some(NOT_TEXT));
        assert_eq!(refusal_of(4401, b"\xe2\x82"), Some(NOT_TEXT));
        assert_eq!(refusal_of(4401, b"\xc0\x80"), Some(NOT_TEXT));
        assert_eq!(refusal_of(4401, b"\xed\xa0\x80"), Some(NOT_TEXT));
    }

    #[test]
    fn the_checks_are_made_in_the_order_length_code_reason() {
        // A payload that breaks two rules is refused in the words of the
        // earlier one. A code that is not a service's with a reason that
        // is too long, and with one that is not UTF-8:
        assert_eq!(refusal_of(999, &[b'x'; 124]), Some(NOT_A_SERVICES));
        assert_eq!(refusal_of(999, b"\xff\xfe"), Some(NOT_A_SERVICES));
        // One byte is too short whatever code it would begin: 0x03 begins
        // none of a service's, 0x11 begins 4401
        assert_eq!(close_payload_refusal(b"\x03"), Some(NO_CODE));
        assert_eq!(close_payload_refusal(b"\x11"), Some(NO_CODE));
    }

    #[test]
    fn a_refused_payload_fails_in_the_refusals_words_with_the_cause_argument() {
        for (bytes, words) in [
            (&b"\x11"[..], NO_CODE),
            (&b"\x03\xe8"[..], NOT_A_SERVICES),
            (&b"\x11\x31\xff"[..], NOT_TEXT),
        ] {
            let error = close_payload(bytes).unwrap_err();
            assert_eq!(error.to_string(), words);
            assert_eq!(error.cause(), Some(Cause::Argument));
        }
    }
}
