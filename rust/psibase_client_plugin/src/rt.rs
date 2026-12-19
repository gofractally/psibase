//! The executor: one task per incoming request, woken by the reply it waits
//! for. Single-threaded; nothing blocks.
//!
//! The module's whole contact with its host is here: the three imports
//! (`psi.send`, `psi.log`, `psi.now_ms`) and what the three exports
//! (`alloc`, `deliver`, `schema`) do. Built natively, the imports are a
//! thread-local outbox and clock ([`testing`]), so a plugin's logic is tested
//! without a host.

use crate::envelope::{Envelope, ERROR, LOGIN, NEXT, OK};
use crate::{Error, Result};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, RawWaker, RawWakerVTable, Waker};

/// How long a request waits for its reply unless its caller says otherwise.
pub const DEFAULT_TIMEOUT_MS: u64 = 120_000;

pub type LocalFuture<T> = Pin<Box<dyn Future<Output = T>>>;

/// An incoming request or notification, as a dispatcher sees it.
#[derive(Debug, Clone)]
pub struct Incoming {
    /// Who sent it, as the broker says.
    pub from: String,
    pub method: String,
    pub body: Vec<u8>,
}

/// Decodes an incoming message, calls the module's `async fn` for it and
/// returns the packed result.
pub type Dispatcher = fn(Incoming) -> LocalFuture<Result<Vec<u8>>>;

/// What belongs to a task rather than to the module: on whose behalf it runs.
#[derive(Debug, Clone, Default)]
pub struct TaskContext {
    /// Who sent the request this task serves ("" for a task of the module's own).
    pub sender: String,
    /// The app whose view started the chain of requests.
    pub origin: String,
    /// The request this task serves (0: none).
    pub request: u64,
}

struct Task {
    future: LocalFuture<()>,
    context: TaskContext,
}

/// A reply as it waits to be taken by the task that asked.
pub(crate) struct Reply {
    pub method: String,
    pub body: Vec<u8>,
}

struct Wait {
    /// 0: no deadline.
    deadline: u64,
    replies: VecDeque<Reply>,
    waker: Option<Waker>,
}

#[derive(Default)]
struct Runtime {
    instance: u64,
    user: String,
    service: String,
    chain: String,
    next_request: u64,
    next_task: u64,
    tasks: HashMap<u64, Task>,
    waits: HashMap<u64, Wait>,
    stale_dropped: u64,
}

thread_local! {
    static RT: RefCell<Runtime> = RefCell::new(Runtime::default());
    static READY: RefCell<VecDeque<u64>> = RefCell::new(VecDeque::new());
    static CURRENT: RefCell<Option<TaskContext>> = const { RefCell::new(None) };
}

// ---------------------------------------------------------------------
// The imports

#[cfg(all(target_arch = "wasm32", not(feature = "test-host")))]
mod psi {
    #[link(wasm_import_module = "psi")]
    extern "C" {
        pub fn send(ptr: *const u8, len: usize);
        pub fn log(ptr: *const u8, len: usize);
        pub fn now_ms() -> u64;
    }
}

#[cfg(all(target_arch = "wasm32", not(feature = "test-host")))]
fn raw_send(bytes: &[u8]) {
    unsafe { psi::send(bytes.as_ptr(), bytes.len()) }
}

/// A line for the developer.
#[cfg(all(target_arch = "wasm32", not(feature = "test-host")))]
pub fn log(text: &str) {
    unsafe { psi::log(text.as_ptr(), text.len()) }
}

/// The clock, in milliseconds.
#[cfg(all(target_arch = "wasm32", not(feature = "test-host")))]
pub fn now_ms() -> u64 {
    unsafe { psi::now_ms() }
}

#[cfg(any(not(target_arch = "wasm32"), feature = "test-host"))]
fn raw_send(bytes: &[u8]) {
    let envelope = psio::from_pssz::<Envelope>(bytes).expect("a module sends envelopes");
    // (Not while the thread's state is being torn down.)
    let _ = testing::OUTBOX.try_with(|o| o.borrow_mut().push_back(envelope));
}

#[cfg(any(not(target_arch = "wasm32"), feature = "test-host"))]
pub fn log(text: &str) {
    testing::LOG.with(|l| l.borrow_mut().push(text.to_string()));
}

#[cfg(any(not(target_arch = "wasm32"), feature = "test-host"))]
pub fn now_ms() -> u64 {
    testing::NOW.with(|n| n.get())
}

// ---------------------------------------------------------------------
// Who and where

/// The signed-in account; empty for nobody.
pub fn user() -> String {
    RT.with(|rt| rt.borrow().user.clone())
}

/// The signed-in account's NUMBER; 0 for nobody. No call: it is the number
/// of the name the broker signed the module in with (a spelling's number
/// is computed from the spelling; it is the other way that needs the
/// Accounts row). What a plugin compares an account with to know whether
/// it is the user's.
pub fn user_number() -> crate::AccountNumber {
    crate::account_number_of(&user())
}

/// The service this wasm was fetched from: the module's own name.
pub fn service() -> String {
    RT.with(|rt| rt.borrow().service.clone())
}

/// The network, as its chain id in hex.
pub fn chain() -> String {
    RT.with(|rt| rt.borrow().chain.clone())
}

pub fn instance() -> u64 {
    RT.with(|rt| rt.borrow().instance)
}

/// Who sent the request the running task serves: `<app>/view` for one of an
/// app's views, `<app>` for that app's plugin, `host` for the broker.
pub fn sender() -> String {
    CURRENT.with(|c| {
        c.borrow()
            .as_ref()
            .map(|c| c.sender.clone())
            .unwrap_or_default()
    })
}

/// The app whose view started the chain of requests the running task is
/// part of.
pub fn origin() -> String {
    CURRENT.with(|c| {
        c.borrow()
            .as_ref()
            .map(|c| c.origin.clone())
            .unwrap_or_default()
    })
}

fn current_request() -> u64 {
    CURRENT.with(|c| c.borrow().as_ref().map(|c| c.request).unwrap_or(0))
}

/// Replies that arrived for a request nobody waits for any more (it timed
/// out or its task was dropped) and were dropped.
pub fn stale_dropped() -> u64 {
    RT.with(|rt| rt.borrow().stale_dropped)
}

// ---------------------------------------------------------------------
// Out

fn send(envelope: &Envelope) {
    raw_send(&psio::to_pssz(envelope));
}

/// Sends a request and registers the wait for its reply. Returns its id.
pub(crate) fn send_request(to: &str, method: &str, body: Vec<u8>, timeout_ms: u64) -> u64 {
    let (id, instance) = RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        rt.next_request += 1;
        let id = rt.next_request;
        let deadline = if timeout_ms == 0 {
            0
        } else {
            now_ms().saturating_add(timeout_ms).max(1)
        };
        rt.waits.insert(
            id,
            Wait {
                deadline,
                replies: VecDeque::new(),
                waker: None,
            },
        );
        (id, rt.instance)
    });
    let on_behalf_of = Some(current_request()).filter(|r| *r != 0);
    send(&Envelope {
        instance,
        request: id,
        to: to.to_string(),
        method: method.to_string(),
        body,
        on_behalf_of,
        ..Envelope::default()
    });
    id
}

/// Sends a notification: no reply is expected.
pub fn notify(to: &str, method: &str, body: Vec<u8>) {
    let on_behalf_of = Some(current_request()).filter(|r| *r != 0);
    send(&Envelope {
        instance: instance(),
        to: to.to_string(),
        method: method.to_string(),
        body,
        on_behalf_of,
        ..Envelope::default()
    });
}

pub(crate) enum Taken {
    Reply(Reply),
    Pending,
    TimedOut,
    /// The wait is gone: taken to its end already.
    Gone,
}

/// The next reply to `request`, if one has been delivered. Leaves the waker
/// of the running task otherwise.
pub(crate) fn take_reply(request: u64, waker: &Waker) -> Taken {
    RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        let Some(wait) = rt.waits.get_mut(&request) else {
            return Taken::Gone;
        };
        if let Some(reply) = wait.replies.pop_front() {
            return Taken::Reply(reply);
        }
        if wait.deadline != 0 && now_ms() >= wait.deadline {
            rt.waits.remove(&request);
            return Taken::TimedOut;
        }
        wait.waker = Some(waker.clone());
        Taken::Pending
    })
}

/// A stream's first item arrived: what follows comes when it comes.
pub(crate) fn clear_deadline(request: u64) {
    RT.with(|rt| {
        if let Some(wait) = rt.borrow_mut().waits.get_mut(&request) {
            wait.deadline = 0;
        }
    })
}

/// A stream is let go of before it ended: nobody waits for it any more,
/// and the broker is told (`cancel`, to the host), so that whoever feeds
/// it stops: a subscription that is dropped does not stay open on the
/// node's socket.
pub(crate) fn cancel(request: u64) {
    let known = RT
        .try_with(|rt| match rt.try_borrow_mut() {
            Ok(mut rt) => rt.waits.remove(&request).map(|_| rt.instance),
            Err(_) => None,
        })
        .ok()
        .flatten();
    if let Some(instance) = known {
        send(&Envelope {
            instance,
            to: crate::envelope::HOST.to_string(),
            method: crate::envelope::CANCEL.to_string(),
            body: psio::to_pssz(&request),
            ..Envelope::default()
        });
    }
}

/// Nobody waits for `request` any more: a reply that still comes is stale.
pub(crate) fn forget(request: u64) {
    // Not while the thread's state is being torn down.
    let _ = RT.try_with(|rt| {
        if let Ok(mut rt) = rt.try_borrow_mut() {
            rt.waits.remove(&request);
        }
    });
}

// ---------------------------------------------------------------------
// Tasks

const VTABLE: RawWakerVTable = RawWakerVTable::new(
    |data| RawWaker::new(data, &VTABLE),
    |data| wake(data as usize as u64),
    |data| wake(data as usize as u64),
    |_| {},
);

fn wake(task: u64) {
    let _ = READY.try_with(|r| r.borrow_mut().push_back(task));
}

fn waker_of(task: u64) -> Waker {
    // The task's number is the whole waker: nothing is owned, nothing is freed.
    unsafe { Waker::from_raw(RawWaker::new(task as usize as *const (), &VTABLE)) }
}

fn spawn_with(context: TaskContext, future: impl Future<Output = ()> + 'static) {
    let id = RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        rt.next_task += 1;
        let id = rt.next_task;
        rt.tasks.insert(
            id,
            Task {
                future: Box::pin(future),
                context,
            },
        );
        id
    });
    wake(id);
}

/// Starts a task of the module's own (a subscription's loop, something to
/// finish after the reply). It runs for the same sender and origin as the
/// task that starts it. A failure is logged.
pub fn spawn(future: impl Future<Output = Result<()>> + 'static) {
    let context = CURRENT.with(|c| c.borrow().clone()).unwrap_or_default();
    spawn_with(
        TaskContext {
            request: 0,
            ..context
        },
        async move {
            if let Err(error) = future.await {
                log(&format!("task failed: {error}"));
            }
        },
    );
}

/// Runs every task that can run until all of them wait.
thread_local! {
    /// The module's tables were written since `card_changed` was last
    /// said, and when that was (ms).
    static CHANGED: std::cell::Cell<(bool, u64)> = const { std::cell::Cell::new((false, 0)) };
}

/// How often, at most, a module says that its state changed (about a block).
pub const CARD_CHANGED_EVERY_MS: u64 = 1_000;

/// The module's state changed (a table was written): whoever shows a
/// summary of it (the landing page's card) is told, by the runtime, once
/// the tasks that are running have run. No plugin writes code for it; a
/// plugin may also call this itself for state it keeps outside tables.
pub fn state_changed() {
    CHANGED.with(|c| c.set((true, c.get().1)));
}

/// Says `card_changed` to the host if the state changed, at most once in
/// [`CARD_CHANGED_EVERY_MS`]: what changed sooner is said with the next
/// delivery after that (a module that follows the chain is delivered to
/// with every block).
fn say_changed() {
    let (changed, said) = CHANGED.with(|c| c.get());
    let now = now_ms();
    if !changed || now.saturating_sub(said) < CARD_CHANGED_EVERY_MS && said != 0 {
        return;
    }
    CHANGED.with(|c| c.set((false, now.max(1))));
    let instance = RT.with(|rt| rt.borrow().instance);
    send(&Envelope {
        instance,
        to: crate::envelope::HOST.to_string(),
        method: crate::card::CHANGED.to_string(),
        ..Envelope::default()
    });
}

fn run() {
    run_tasks();
    say_changed();
}

fn run_tasks() {
    loop {
        let Some(id) = READY.with(|r| r.borrow_mut().pop_front()) else {
            break;
        };
        // Out of the table while it runs: the task may spawn, send and wait.
        let Some(mut task) = RT.with(|rt| rt.borrow_mut().tasks.remove(&id)) else {
            continue;
        };
        let waker = waker_of(id);
        let previous = CURRENT.with(|c| c.replace(Some(task.context.clone())));
        let poll = task.future.as_mut().poll(&mut Context::from_waker(&waker));
        CURRENT.with(|c| *c.borrow_mut() = previous);
        if poll.is_pending() {
            RT.with(|rt| rt.borrow_mut().tasks.insert(id, task));
        }
    }
}

/// Wakes whoever waits past its deadline: it finds the time gone when it runs.
fn expire() {
    let now = now_ms();
    let wakers: Vec<Waker> = RT.with(|rt| {
        rt.borrow_mut()
            .waits
            .values_mut()
            .filter(|w| w.deadline != 0 && now >= w.deadline)
            .filter_map(|w| w.waker.take())
            .collect()
    });
    for waker in wakers {
        waker.wake();
    }
}

/// One envelope in. Runs tasks until all wait.
pub fn deliver(envelope: Envelope, dispatcher: Dispatcher) {
    expire();
    if let Some(request) = envelope.in_reply_to {
        let waker = RT.with(|rt| {
            let mut rt = rt.borrow_mut();
            match rt.waits.get_mut(&request) {
                // The user is deciding: this wait is not timed any more.
                // Not a reply: whoever waits is not woken.
                Some(wait) if envelope.method == crate::envelope::HELD => {
                    wait.deadline = 0;
                    None
                }
                Some(wait) => {
                    wait.replies.push_back(Reply {
                        method: envelope.method,
                        body: envelope.body,
                    });
                    wait.waker.take()
                }
                None => {
                    rt.stale_dropped += 1;
                    None
                }
            }
        });
        if let Some(waker) = waker {
            waker.wake();
        }
        run();
        return;
    }
    if envelope.method == LOGIN && envelope.from == crate::envelope::HOST {
        // Once in an instance's life: who, as what, on which network.
        if let Ok((user, service, chain)) =
            psio::from_pssz::<(String, String, String)>(&envelope.body)
        {
            RT.with(|rt| {
                let mut rt = rt.borrow_mut();
                rt.instance = envelope.instance;
                rt.user = user;
                rt.service = service;
                rt.chain = chain;
            });
        }
    }
    let context = TaskContext {
        sender: envelope.from.clone(),
        origin: envelope.origin.clone().unwrap_or_default(),
        request: envelope.request,
    };
    let (request, from, method) = (
        envelope.request,
        envelope.from.clone(),
        envelope.method.clone(),
    );
    let incoming = Incoming {
        from: envelope.from,
        method: envelope.method,
        body: envelope.body,
    };
    spawn_with(context, async move {
        let result = dispatcher(incoming).await;
        if request == 0 {
            // A notification has nobody to tell. A module need not know
            // every notification it is sent (a login it does nothing on).
            if let Err(error) = result {
                if !error.is_unknown_method() {
                    log(&format!("{method}: {error}"));
                }
            }
            return;
        }
        let (method, body) = match result {
            Ok(body) => (OK, body),
            Err(error) => (ERROR, psio::to_pssz(&error.to_string())),
        };
        send(&Envelope {
            instance: instance(),
            in_reply_to: Some(request),
            to: from,
            method: method.to_string(),
            body,
            ..Envelope::default()
        });
    });
    run();
}

/// A reply's meaning.
pub(crate) fn outcome(reply: Reply) -> (bool, Result<Vec<u8>>) {
    match reply.method.as_str() {
        OK => (true, Ok(reply.body)),
        NEXT => (false, Ok(reply.body)),
        _ => (
            true,
            Err(Error::from(
                psio::from_pssz::<String>(&reply.body).unwrap_or_else(|_| "failed".to_string()),
            )),
        ),
    }
}

// ---------------------------------------------------------------------
// The exports (see `export!`)

pub fn alloc(len: usize) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    ptr
}

/// # Safety
/// `ptr` came from [`alloc`] with at least `len`, and `len` bytes were written.
pub unsafe fn deliver_raw(ptr: *mut u8, len: usize, dispatcher: Dispatcher) {
    let bytes = Vec::from_raw_parts(ptr, len, len.max(1));
    match psio::from_pssz::<Envelope>(&bytes) {
        Ok(envelope) => deliver(envelope, dispatcher),
        Err(error) => log(&format!("not an envelope: {error}")),
    }
}

/// # Safety
/// `out` is 0, or came from [`alloc`] with at least the length this returns.
pub unsafe fn schema_raw(out: *mut u8, schema: &[u8]) -> usize {
    if !out.is_null() {
        std::ptr::copy_nonoverlapping(schema.as_ptr(), out, schema.len());
    }
    schema.len()
}

// ---------------------------------------------------------------------
// Answering more than once (see `live`)

/// Sends the next item of a stream: one more answer to the request the
/// running task is serving, with more to follow. The request ends as any
/// other does, when the task that serves it returns.
///
/// Only a module exported with `contract: 2` is carried more than one
/// answer of.
#[inline]
pub fn next(body: Vec<u8>) -> Result<()> {
    if body.len() > crate::live::MAX_ITEM_BYTES {
        return Err(Error::new(format!(
            "an item of {} bytes is more than a stream carries ({} bytes)",
            body.len(),
            crate::live::MAX_ITEM_BYTES
        )));
    }
    let serving = CURRENT.with(|c| c.borrow().clone()).unwrap_or_default();
    if serving.request == 0 {
        return Err(Error::new("no request is being served: nobody to answer"));
    }
    send(&Envelope {
        instance: instance(),
        in_reply_to: Some(serving.request),
        to: serving.sender,
        method: NEXT.to_string(),
        body,
        ..Envelope::default()
    });
    Ok(())
}

/// The request `request`, which this module was serving, is withdrawn: the
/// tasks that serve it are dropped where they wait, and nothing more is
/// answered to it. Whether any was.
#[inline]
pub fn stop_serving(request: u64) -> bool {
    if request == 0 {
        return false;
    }
    // Out of the table first: what a dropped task held (a stream of its
    // own) says so to the runtime as it goes.
    let dropped: Vec<Task> = RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        let ids: Vec<u64> = rt
            .tasks
            .iter()
            .filter(|(_, task)| task.context.request == request)
            .map(|(id, _)| *id)
            .collect();
        ids.into_iter()
            .filter_map(|id| rt.tasks.remove(&id))
            .collect()
    });
    !dropped.is_empty()
}

// ---------------------------------------------------------------------

/// The host, for a module built natively: what it sent, and the clock.
/// (And on wasm32 with the feature `test-host`, which is for tests that run
/// inside the chain tester: see Cargo.toml.)
#[cfg(any(not(target_arch = "wasm32"), feature = "test-host"))]
pub mod testing {
    use super::*;
    use std::cell::Cell;

    thread_local! {
        pub(super) static OUTBOX: RefCell<VecDeque<Envelope>> = RefCell::new(VecDeque::new());
        pub(super) static LOG: RefCell<Vec<String>> = RefCell::new(Vec::new());
        pub(super) static NOW: Cell<u64> = const { Cell::new(1_000) };
        /// The played host's Accounts rows: number -> stored spelling.
        static ACCOUNTS: RefCell<std::collections::BTreeMap<u64, String>> =
            const { RefCell::new(std::collections::BTreeMap::new()) };
        /// A suite that is not about names: see [`play_accounts`].
        static PLAYED: Cell<Option<Dispatcher>> = const { Cell::new(None) };
    }

    /// A module as new: no tasks, no waits, nothing sent, nobody signed in.
    pub fn reset() {
        RT.with(|rt| *rt.borrow_mut() = Runtime::default());
        READY.with(|r| r.borrow_mut().clear());
        OUTBOX.with(|o| o.borrow_mut().clear());
        LOG.with(|l| l.borrow_mut().clear());
        NOW.with(|n| n.set(1_000));
        ACCOUNTS.with(|a| a.borrow_mut().clear());
        PLAYED.with(|p| p.set(None));
        crate::table::reset_transient();
    }

    /// THE PLAYED HOST'S ACCOUNTS. An account is stored under `spelling`:
    /// its number is the spelling's, as the chain's coder numbers it.
    /// Returns the number.
    pub fn store_account(spelling: &str) -> crate::AccountNumber {
        let number = crate::account_number_of(spelling);
        store_account_as(number, spelling);
        number
    }

    /// The row of `number` says `spelling`, whatever the coder would
    /// number that spelling: for a test of what a plugin does with the
    /// host's answer and not with its own arithmetic.
    pub fn store_account_as(number: crate::AccountNumber, spelling: &str) {
        ACCOUNTS.with(|a| a.borrow_mut().insert(number.value, spelling.to_string()));
    }

    /// Answers every `account_names` and `account_of` the module has sent
    /// and not been answered, from the stored accounts, as the host is to
    /// answer them: a spelling for each number in order (the stored one;
    /// the number's own text where none is stored, which is `#...` for a
    /// hashed number), more than 64 numbers refused; the number stored
    /// under exactly a spelling, or none. What the module sends because of
    /// an answer is answered too. Those messages are taken out of what
    /// [`sent`] gives; returns how many were answered.
    pub fn answer_accounts(dispatcher: Dispatcher) -> usize {
        use crate::host::accounts::args;
        let mut answered = 0;
        loop {
            let asked: Vec<Envelope> = OUTBOX.with(|o| {
                let mut o = o.borrow_mut();
                let (asked, rest): (Vec<Envelope>, Vec<Envelope>) = o.drain(..).partition(|e| {
                    e.to == crate::envelope::HOST
                        && e.in_reply_to.is_none()
                        && (e.method == "account_names" || e.method == "account_of")
                });
                *o = rest.into();
                asked
            });
            if asked.is_empty() {
                return answered;
            }
            for envelope in asked {
                answered += 1;
                let (method, body) = if envelope.method == "account_names" {
                    let numbers = psio::from_pssz::<args::account_names>(&envelope.body)
                        .expect("account_names takes numbers")
                        .numbers;
                    if numbers.len() > crate::host::MAX_ACCOUNT_NAMES {
                        (
                            ERROR,
                            psio::to_pssz(&format!(
                                "at most {} accounts a call",
                                crate::host::MAX_ACCOUNT_NAMES
                            )),
                        )
                    } else {
                        let spellings: Vec<String> = ACCOUNTS.with(|a| {
                            let a = a.borrow();
                            numbers
                                .iter()
                                .map(|n| a.get(&n.value).cloned().unwrap_or_else(|| n.text()))
                                .collect()
                        });
                        (OK, psio::to_pssz(&spellings))
                    }
                } else {
                    let spelling = psio::from_pssz::<args::account_of>(&envelope.body)
                        .expect("account_of takes a spelling")
                        .spelling;
                    let number: Option<crate::AccountNumber> = ACCOUNTS.with(|a| {
                        a.borrow()
                            .iter()
                            .find(|(_, stored)| **stored == spelling)
                            .map(|(number, _)| crate::AccountNumber::new(*number))
                    });
                    let every = PLAYED.with(|p| p.get()).is_some();
                    let coded = crate::account_number_of(&spelling);
                    let number = number.or_else(|| {
                        (every && coded.value != 0 && !spelling.starts_with('#')).then_some(coded)
                    });
                    (OK, psio::to_pssz(&number))
                };
                reply(dispatcher, envelope.request, method, body);
            }
        }
    }

    pub fn set_now(ms: u64) {
        NOW.with(|n| n.set(ms));
    }

    pub fn advance(ms: u64) {
        NOW.with(|n| n.set(n.get() + ms));
    }

    /// FOR A SUITE THAT IS NOT ABOUT NAMES: from here to the next
    /// [`reset`], EVERY well-formed spelling is an account (stored under
    /// that spelling, with the number the chain's coder gives it), and
    /// what the module asks of the accounts is answered by [`sent`] itself
    /// before it gives what else was sent. A suite about names fills the
    /// table ([`store_account`]) and answers by hand or with
    /// [`answer_accounts`].
    pub fn play_accounts(dispatcher: Dispatcher) {
        PLAYED.with(|p| p.set(Some(dispatcher)));
    }

    /// What the module sent since the last call, in order.
    pub fn sent() -> Vec<Envelope> {
        if let Some(dispatcher) = PLAYED.with(|p| p.get()) {
            answer_accounts(dispatcher);
        }
        OUTBOX.with(|o| o.borrow_mut().drain(..).collect())
    }

    pub fn logged() -> Vec<String> {
        LOG.with(|l| l.borrow_mut().drain(..).collect())
    }

    pub fn tasks() -> usize {
        RT.with(|rt| rt.borrow().tasks.len())
    }

    pub fn waits() -> usize {
        RT.with(|rt| rt.borrow().waits.len())
    }

    /// The broker's first message.
    pub fn login(dispatcher: Dispatcher, user: &str, service: &str, chain: &str) {
        let args = (user.to_string(), service.to_string(), chain.to_string());
        deliver(
            Envelope {
                instance: 1,
                from: crate::envelope::HOST.to_string(),
                to: service.to_string(),
                method: LOGIN.to_string(),
                body: psio::to_pssz(&args),
                ..Envelope::default()
            },
            dispatcher,
        );
    }

    /// A request from `from`, numbered `request` by the broker.
    pub fn request(dispatcher: Dispatcher, from: &str, request: u64, method: &str, body: Vec<u8>) {
        deliver(
            Envelope {
                instance: instance(),
                request,
                from: from.to_string(),
                origin: Some(crate::envelope::app_of(from).to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            dispatcher,
        );
    }

    /// A reply to what the module asked as request `to_request`.
    pub fn reply(dispatcher: Dispatcher, to_request: u64, method: &str, body: Vec<u8>) {
        deliver(
            Envelope {
                instance: instance(),
                in_reply_to: Some(to_request),
                from: crate::envelope::HOST.to_string(),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            dispatcher,
        );
    }

    /// Lets time be noticed: what a delivery does before anything else.
    pub fn tick() {
        expire();
        run();
    }
}
