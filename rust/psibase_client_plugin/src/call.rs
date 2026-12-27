//! Typed calls: what a proxy's functions hand their arguments to.
//!
//! `#[psio::interface]` gives every interface a `Proxy<C>` with one function
//! per method; the caller `C` decides what a call is. Here are the three a
//! module needs: [`Remote`] (a request; the function returns a future of the
//! unpacked result), [`Streaming`] (a request answered more than once) and
//! [`Notify`] (an event; nothing comes back).

use crate::envelope::Payload;
use crate::rt::{self, Taken};
use crate::{Error, Result};
use psio::interface::{Caller, Method};
use psio::pssz::{PsszPack, PsszResult, PsszValidate};
use psio::{Pssz, PsszView};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// An immutable checked reply. Its views borrow the incoming allocation
/// and stay valid until the buffer is dropped, including across awaits.
#[derive(Debug)]
pub struct ReadBuffer<T> {
    payload: Payload,
    ty: std::marker::PhantomData<T>,
}

impl<T: PsszPack<Pssz> + PsszValidate<Pssz>> ReadBuffer<T> {
    pub(crate) fn checked(payload: Payload) -> PsszResult<Self> {
        PsszView::<T>::new(&payload)?;
        Ok(Self {
            payload,
            ty: std::marker::PhantomData,
        })
    }

    /// Validate and keep these bytes for in-place reads.
    pub fn from_bytes(bytes: Vec<u8>) -> PsszResult<Self> {
        Self::checked(Payload::whole(bytes))
    }
}

impl<T> ReadBuffer<T> {
    /// Read fields directly from the already checked reply.
    pub fn view(&self) -> PsszView<'_, T> {
        PsszView::trusted(self.bytes())
    }

    pub fn bytes(&self) -> &[u8] {
        &self.payload
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.payload.into_vec()
    }
}

/// Calls to one address, each a request that is awaited.
#[derive(Debug, Clone)]
pub struct Remote {
    to: Cow<'static, str>,
    timeout_ms: u64,
}

impl Remote {
    pub const fn new(to: &'static str) -> Remote {
        Remote {
            to: Cow::Borrowed(to),
            timeout_ms: rt::DEFAULT_TIMEOUT_MS,
        }
    }
    pub fn to(to: impl Into<String>) -> Remote {
        Remote {
            to: Cow::Owned(to.into()),
            timeout_ms: rt::DEFAULT_TIMEOUT_MS,
        }
    }
    /// 0: wait as long as it takes (a question to a person).
    pub fn timeout(mut self, ms: u64) -> Remote {
        self.timeout_ms = ms;
        self
    }
    /// A call whose method is known only by name (a generic tool).
    pub fn call_raw(&self, method: &str, body: Vec<u8>) -> Call<Vec<u8>> {
        Call {
            request: rt::send_request(&self.to, method, body, self.timeout_ms),
            decode: |body| Ok(body.into_vec()),
            done: false,
        }
    }
    /// Call a typed method and borrow its result fields from one checked buffer.
    pub fn call_view<M: Method>(&self, args: M) -> Call<ReadBuffer<M::Result>>
    where
        M::Result: PsszPack<Pssz> + PsszValidate<Pssz>,
    {
        self.call_as(args, ReadBuffer::checked)
    }

    /// A method's call whose packed result is read by `decode`: for a
    /// function of this crate that gives a method's result as another type.
    pub(crate) fn call_as<M: Method, R>(
        &self,
        args: M,
        decode: fn(Payload) -> PsszResult<R>,
    ) -> Call<R> {
        Call {
            request: rt::send_request(&self.to, M::NAME, psio::to_pssz(&args), self.timeout_ms),
            decode,
            done: false,
        }
    }
}

impl Caller for Remote {
    type Output<R> = Call<R>;
    fn call<M: Method>(&self, args: M) -> Call<M::Result> {
        let request = rt::send_request(&self.to, M::NAME, psio::to_pssz(&args), self.timeout_ms);
        Call {
            request,
            decode: |body| M::result_from_pssz(&body),
            done: false,
        }
    }
}

/// A request in flight: resolves to its unpacked result, to the failure the
/// callee replied with, or to a timeout. The request is sent when the call
/// is made, not when it is first awaited. Dropped before its reply, the
/// reply is dropped when it comes.
#[must_use = "a call does nothing useful unless awaited"]
pub struct Call<R> {
    request: u64,
    decode: fn(Payload) -> PsszResult<R>,
    done: bool,
}

impl<R> Call<R> {
    /// The number the request was sent with.
    pub fn request(&self) -> u64 {
        self.request
    }
}

impl<R> Future for Call<R> {
    type Output = Result<R>;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<R>> {
        match rt::take_reply(self.request, cx.waker()) {
            Taken::Pending => Poll::Pending,
            Taken::TimedOut => {
                self.done = true;
                Poll::Ready(Err(Error::timeout()))
            }
            Taken::Gone => Poll::Ready(Err(Error::new("the call was already answered"))),
            Taken::Reply(reply) => {
                self.done = true;
                rt::forget(self.request);
                let (_, result) = rt::outcome(reply);
                Poll::Ready(result.and_then(|body| (self.decode)(body).map_err(Error::from)))
            }
        }
    }
}

impl<R> Drop for Call<R> {
    fn drop(&mut self) {
        if !self.done {
            rt::forget(self.request);
        }
    }
}

/// Calls answered more than once: the function returns a [`Stream`] of the
/// method's result type.
#[derive(Debug, Clone)]
pub struct Streaming {
    to: Cow<'static, str>,
    timeout_ms: u64,
}

impl Streaming {
    pub const fn new(to: &'static str) -> Streaming {
        Streaming {
            to: Cow::Borrowed(to),
            timeout_ms: rt::DEFAULT_TIMEOUT_MS,
        }
    }

    /// Subscribe to a typed method. Each item retains its own checked frame.
    pub fn call_view<M: Method>(&self, args: M) -> Stream<ReadBuffer<M::Result>>
    where
        M::Result: PsszPack<Pssz> + PsszValidate<Pssz>,
    {
        let request = rt::send_request(&self.to, M::NAME, psio::to_pssz(&args), self.timeout_ms);
        Stream::of(request, ReadBuffer::checked)
    }
}

impl Caller for Streaming {
    type Output<R> = Stream<R>;
    fn call<M: Method>(&self, args: M) -> Stream<M::Result> {
        let request = rt::send_request(&self.to, M::NAME, psio::to_pssz(&args), self.timeout_ms);
        Stream::of(request, |body| M::result_from_pssz(&body))
    }
}

/// The items of a request that is answered more than once (a subscription).
/// The time limit is on the first item only.
pub struct Stream<R> {
    request: u64,
    decode: fn(Payload) -> PsszResult<R>,
    ended: bool,
}

impl<R> Stream<R> {
    /// The items of the request `request`, already sent.
    #[inline]
    pub(crate) fn of(request: u64, decode: fn(Payload) -> PsszResult<R>) -> Stream<R> {
        Stream {
            request,
            decode,
            ended: false,
        }
    }
    /// The next item; `None` when the stream has ended. An `Err` is its end
    /// too, with the reason.
    pub fn next(&mut self) -> Next<'_, R> {
        Next(self)
    }
}

pub struct Next<'a, R>(&'a mut Stream<R>);

impl<R> Future for Next<'_, R> {
    type Output = Option<Result<R>>;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let stream = &mut *self.0;
        if stream.ended {
            return Poll::Ready(None);
        }
        match rt::take_reply(stream.request, cx.waker()) {
            Taken::Pending => Poll::Pending,
            Taken::TimedOut => {
                stream.ended = true;
                Poll::Ready(Some(Err(Error::timeout())))
            }
            Taken::Gone => {
                stream.ended = true;
                Poll::Ready(None)
            }
            Taken::Reply(reply) => {
                let (last, result) = rt::outcome(reply);
                if last || result.is_err() {
                    stream.ended = true;
                    rt::forget(stream.request);
                    return match result {
                        // The end without a reason carries no item.
                        Ok(_) => Poll::Ready(None),
                        Err(error) => Poll::Ready(Some(Err(error))),
                    };
                }
                rt::clear_deadline(stream.request);
                Poll::Ready(Some(
                    result.and_then(|body| (stream.decode)(body).map_err(Error::from)),
                ))
            }
        }
    }
}

impl<R> Drop for Stream<R> {
    fn drop(&mut self) {
        if !self.ended {
            rt::cancel(self.request);
        }
    }
}

/// Notifications to one address: the proxy's functions return nothing.
#[derive(Debug, Clone)]
pub struct Notify {
    to: Cow<'static, str>,
}

impl Notify {
    pub const fn new(to: &'static str) -> Notify {
        Notify {
            to: Cow::Borrowed(to),
        }
    }
    /// To the module's own app's views: how a plugin emits an event.
    pub const fn views() -> Notify {
        Notify::new(crate::envelope::VIEWS)
    }
}

impl Caller for Notify {
    type Output<R> = ();
    fn call<M: Method>(&self, args: M) {
        rt::notify(&self.to, M::NAME, psio::to_pssz(&args));
    }
}

/// Something tasks wait for that the module itself announces ("the tables
/// are current"). `wait().await` returns at the next `notify_all()`.
#[derive(Clone, Default)]
pub struct Signal(Rc<SignalState>);

#[derive(Default)]
struct SignalState {
    generation: Cell<u64>,
    wakers: RefCell<Vec<Waker>>,
}

impl Signal {
    pub fn new() -> Signal {
        Signal::default()
    }
    pub fn notify_all(&self) {
        self.0.generation.set(self.0.generation.get() + 1);
        for waker in self.0.wakers.borrow_mut().drain(..) {
            waker.wake();
        }
    }
    pub fn wait(&self) -> Waiting {
        Waiting {
            signal: self.clone(),
            since: self.0.generation.get(),
        }
    }
}

pub struct Waiting {
    signal: Signal,
    since: u64,
}

impl Future for Waiting {
    type Output = ();
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.signal.0.generation.get() != self.since {
            Poll::Ready(())
        } else {
            self.signal.0.wakers.borrow_mut().push(cx.waker().clone());
            Poll::Pending
        }
    }
}

/// Keeps one read of a view current: `run` calls the plugin and hands the
/// answer to the view; it is run again whenever one of the events that can
/// change the answer arrives ([`Watcher::run`] is called from the event's
/// handler). One call is in flight at a time, and the newest answer wins:
/// an event that arrives while a call is out makes one more call when that
/// one returns, however many events came.
///
/// A view written this way applies no event to what it shows (folding a
/// row into a list is logic, and logic is the plugin's): it reads again.
/// The same shape on a web page is `watch(method, args, handler, events)`.
#[derive(Clone, Default)]
pub struct Watcher(Rc<WatcherState>);

#[derive(Default)]
struct WatcherState {
    busy: Cell<bool>,
    again: Cell<bool>,
}

impl Watcher {
    pub fn new() -> Watcher {
        Watcher::default()
    }

    /// Runs `read` now, unless a run is in flight: then that run reads
    /// once more when it returns. The result is the last read's.
    pub async fn run<F, Fut>(&self, mut read: F) -> Result<()>
    where
        F: FnMut() -> Fut,
        Fut: Future<Output = Result<()>>,
    {
        let state = &self.0;
        if state.busy.get() {
            state.again.set(true);
            return Ok(());
        }
        state.busy.set(true);
        loop {
            state.again.set(false);
            let result = read().await;
            if !state.again.get() {
                state.busy.set(false);
                return result;
            }
        }
    }
}
