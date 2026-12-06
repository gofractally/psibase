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
//! # One thread
//!
//! Like the database layer under it, the socket set stays on the node's
//! execution thread: `Rc` and cells where the C++ has `shared_ptr` and one
//! mutex. Socket implementations talk to their connection (which lives on
//! an I/O thread) through channels. With storage handles that can cross
//! threads, `Sockets` becomes `Arc` with its mutex back and `Socket`
//! becomes `Send + Sync`; no caller changes shape.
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
use crate::error::{check, Error, Result};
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
    /// Not 0 when the run is the callback of a transaction that was
    /// applied in a block being executed: the number of that block. It has
    /// no id yet. The transaction is in this block, not in `block_num`,
    /// and its effect is in the state from this block on.
    pub in_block: psibase::BlockNum,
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
    pub fn usage_unless(&self, same: Option<&crate::usage_meter::UsageHandle>) -> Option<crate::usage_meter::UsageHandle> {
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
    /// Flags of this socket were changed (after the change was applied to
    /// [`SocketBase`]). Only a stand-in for a socket of another thread
    /// ([`Sockets::set_foreign`]) does anything with it.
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
        base.close_locks.set(base.close_locks.get().saturating_sub(1));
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
                base.close_locks.set(base.close_locks.get().saturating_sub(1));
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
        sock.base().auto_closing.get()
            && matches!(inner.at(id), Some(s) if Rc::ptr_eq(s, sock))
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
                sock.close_locks.set(sock.close_locks.get().saturating_sub(1));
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
/// on it when the socket lives in another thread's set
/// ([`Sockets::set_foreign`]): plain data for that thread.
pub enum Foreign {
    /// `socketSend`. `head`: the head block of the sending run, taken when
    /// it sent.
    Send {
        fd: i32,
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
        mask: u32,
        value: u32,
        message: Option<String>,
    },
}

/// Gives an operation to the thread that owns the socket.
pub type ForeignSink = Rc<dyn Fn(Foreign)>;

/// Stands for a socket of another thread in a change of flags.
struct ForeignSocket {
    base: SocketBase,
    fd: i32,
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
        Err(Error::msg("a stand-in for a socket of another thread is not sent to"))
    }
    fn info(&self) -> SocketInfo {
        unreachable!("a stand-in has no row")
    }
    fn flags_applied(&self, mask: u32, value: u32) {
        if let Some(sockets) = self.sockets.upgrade() {
            sockets.foreign_flags_applied(self.fd, self.lock, mask & 0xff & !socket_flags::LOCK_CLOSE, value);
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
        } else if id < SocketRow::UNRESERVED_START || self.base == 0 {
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
    /// Set in the set of a thread whose services may name sockets that
    /// live in another thread's set (the thread that executes blocks: the
    /// sockets of requests live with the thread that serves HTTP). A number
    /// that is not in this set is then that thread's: `send` and
    /// `set_flags` become messages to it and answer 0.
    foreign: RefCell<Option<ForeignSink>>,
    /// Changes of flags of sockets of another thread that wait for the
    /// context's lock on the socket to be released: `(fd, mask, value)`.
    foreign_held: RefCell<Vec<(i32, u32, u32)>>,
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
            foreign: RefCell::new(None),
            foreign_held: RefCell::new(Vec::new()),
            this: this.clone(),
        }))
    }

    /// See the field `foreign`. `None` takes it away (the other thread has
    /// ended).
    pub fn set_foreign(&self, sink: Option<ForeignSink>) {
        *self.foreign.borrow_mut() = sink;
    }

    fn foreign_socket(&self, fd: i32, lock: Option<bool>) -> Option<Rc<ForeignSocket>> {
        if fd < SocketRow::UNRESERVED_START || self.foreign.borrow().is_none() {
            return None;
        }
        let base = SocketBase::new();
        base.id.set(fd);
        Some(Rc::new(ForeignSocket {
            base,
            fd,
            lock,
            sockets: self.this.clone(),
        }))
    }

    /// A change of flags of a socket of another thread has taken effect
    /// here. See [`Foreign::Flags`].
    fn foreign_flags_applied(&self, fd: i32, lock: Option<bool>, mask: u32, value: u32) {
        let Some(sink) = self.foreign.borrow().clone() else {
            return;
        };
        let value = value & mask;
        let send = {
            let mut held = self.foreign_held.borrow_mut();
            let pos = held.iter().position(|h| h.0 == fd);
            match (lock, pos) {
                (Some(true), None) => {
                    held.push((fd, mask, value));
                    None
                }
                (Some(true) | None, Some(pos)) => {
                    let h = &mut held[pos];
                    h.1 |= mask;
                    h.2 = (h.2 & !mask) | value;
                    None
                }
                (Some(false), Some(pos)) => {
                    let h = held.remove(pos);
                    Some((h.1 | mask, (h.2 & !mask) | value))
                }
                (Some(false) | None, None) => Some((mask, value)),
            }
        };
        if let Some((mask, value)) = send {
            if mask != 0 {
                sink(Foreign::Flags {
                    fd,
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
        let Some(sink) = self.foreign.borrow().clone() else {
            return;
        };
        for (fd, mask, value) in held {
            if mask != 0 || message.is_some() {
                sink(Foreign::Flags {
                    fd,
                    mask,
                    value,
                    message: message.map(str::to_string),
                });
            }
        }
    }

    /// Not in the C++ (plan T32): the socket set of a thread that serves
    /// requests and is not the node thread. It holds the sockets of the
    /// requests that thread is serving and nothing else: their numbers come
    /// from the thread's own block (`base`, [`thread_socket_base`]), their
    /// rows are the thread's own (`shared_db` is a handle that is not the
    /// writer: `SharedDatabase::kv_write_subjective`), and a number that is
    /// not in the set is not `EBADF` but "needs the node thread": the
    /// socket may exist there.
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
            foreign: RefCell::new(None),
            foreign_held: RefCell::new(Vec::new()),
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

    pub fn shutdown(&self) {
        let sockets = {
            let mut inner = self.inner.borrow_mut();
            inner.stopped = true;
            std::mem::take(&mut inner.sockets)
        };
        for socket in sockets.iter().flatten() {
            socket.abandon();
        }
    }

    /// A thread's own set, after a request that was abandoned (it needs
    /// the node thread, or it was cut off): whatever socket of the request
    /// is still here is dropped without its close being run. The reserved
    /// sockets stay. Whether anything was dropped.
    pub fn clear_thread(&self) -> bool {
        let dropped: Vec<Rc<dyn Socket>> = {
            let mut inner = self.inner.borrow_mut();
            debug_assert!(inner.base != 0);
            let start = SocketRow::UNRESERVED_START as usize;
            let mut dropped = Vec::new();
            for pos in start..inner.sockets.len() {
                if let Some(socket) = inner.sockets[pos].take() {
                    dropped.push(socket);
                }
                inner.available[pos] = true;
            }
            dropped
        };
        for socket in &dropped {
            *socket.base().weak_sockets.borrow_mut() = Weak::new();
            socket.base().closed.set(true);
            socket.abandon();
        }
        !dropped.is_empty()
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
        let Some(socket) = self.get(fd) else {
            if self.is_thread_set() {
                return Err(self.shared_db.set_needs_node_for("socketSend to a socket that is not this thread's").into());
            }
            if fd >= SocketRow::UNRESERVED_START {
                if let Some(sink) = self.foreign.borrow().clone() {
                    sink(Foreign::Send {
                        fd,
                        data: buf.to_vec(),
                        flags,
                        head: head.and_then(|head| head()),
                    });
                    return Ok(0);
                }
            }
            return Ok(WASI_ERRNO_BADF);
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
                check(
                    inner.sockets.len() <= i32::MAX as usize,
                    "Too many open sockets",
                )?;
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
                check(old.info() == socket.info(), "Replacing socket does not match")?;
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
        self.shared_db
            .kv_remove_subjective(writer, SocketRow::DB, &psio::to_key(&socket_key(id)))?;
        *base.weak_sockets.borrow_mut() = Weak::new();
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
        self.shared_db.kv_put_subjective(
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
                if self.is_thread_set() {
                    // The caller fails at its next step that could publish; the
                    // request is the node thread's from here.
                    let _ = self
                        .shared_db
                        .set_needs_node_for("socketSetFlags of a socket that is not this thread's");
                }
                // The lock of a context on a socket of another thread is
                // kept here (`foreign_flags_applied`), not in the stand-in.
                let lock = (mask & socket_flags::LOCK_CLOSE != 0).then_some(value & socket_flags::LOCK_CLOSE != 0);
                mask &= !socket_flags::LOCK_CLOSE;
                match self.foreign_socket(fd, lock) {
                    Some(stand_in) => stand_in as Rc<dyn Socket>,
                    None => return WASI_ERRNO_BADF,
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
