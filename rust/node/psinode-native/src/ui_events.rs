//! UI events on the node (`UiEvents.{hpp,cpp}`, `UiEvent.hpp`; plan T27,
//! gofractally/psibase#2311, #2389): the events services emit, delivered
//! to the WebSockets that subscribed to them.
//!
//! What a client sees is the C++'s, byte for byte: binary messages, each a
//! packed `EventSocketMessage` (`EventsSubscribed`, `EventsOfBlock`,
//! `EventsReset`, `EventsGap`; `QueryResult` is written by the `x-events`
//! service). What a service sees is the C++'s: `socketSubscribe(fd,
//! UiSubscription)` with the same results.
//!
//! # How it is built here, and where that differs from the C++
//!
//! The C++ has one ring that the chain thread writes event by event and
//! publishes transaction by transaction, a dispatch thread that reads it,
//! and connections that copy their events out of it. Here:
//!
//! * **The chain thread** keeps a block's events in the block's own buffer
//!   (`BlockContext::events`: one copy out of wasm memory per event, taken
//!   back when a transaction fails). When the block is the head it hands
//!   the buffer over ([`UiEventHub::publish`]): one move of a `Vec` into a
//!   channel. It never reads a subscriber's state, never formats a
//!   message, never takes a lock a subscriber holds and **never waits**:
//!   when the dispatch thread is more than [`MAX_BLOCKS_WAITING`] blocks
//!   behind, the block's events are dropped and the subscribers are told
//!   to read again (`EventsReset`). Its cost per block does not depend on
//!   how many sockets are subscribed.
//! * **The dispatch thread** (the hub's own; [`Dispatcher`]) checks each
//!   event once, finds who is sent it through an index from (service,
//!   account) to subscriptions, builds each subscriber's `EventsOfBlock`
//!   and gives it to the subscriber's sink. It keeps the blocks of the
//!   last [`LIFETIME`] for subscriptions that start at a block gone by.
//! * **A sink** ([`UiEventSink`]: a WebSocket's queue to its connection)
//!   takes a message or says it cannot: it holds at most a fixed number of
//!   bytes that are not written yet, and nothing older than the lifetime.
//!   A sink that cannot take a message is unsubscribed and closed (`1008
//!   "too slow"`); nobody waits for it.
//!
//! So a subscriber is sent a block's events **when the block is the head,
//! in one message per subscription**, where the C++ sends them a
//! transaction at a time while the block is built. The messages are the
//! same messages (a client is written for either: `EventsOfBlock` of one
//! block "in one message or in several"); what is gone with the partial
//! block is the need to take one back, and a first subscriber that falls
//! inside a block. Events are kept for [`LIFETIME`] whether or not anyone
//! is subscribed, so a first subscription whose query was answered a
//! moment ago is replayed and not reset.
//!
//! The limits (`EventLimits`): `max-websockets` is the most sinks
//! subscribed at once; one more only answers queries and is closed (`1013
//! "too many subscribers"`) [`ANSWER_ONLY_IDLE`] after it last asked for a
//! subscription, at the latest after [`ANSWER_ONLY_MAX`].
//! `socket-lag-budget` is how late the dispatch thread may come to a
//! block: later than that, it first ends the hundredth (at least one) of
//! the subscribers with the most waiting. The chain thread's own wait of
//! at most that budget, which the C++ has, does not exist here.

use crate::block_context::EmittedEvent;
use crate::ui_event_stream::{self, Delivery, TransactionEvents};
use psibase::{AccountNumber, BlockNum, Checksum256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// `eventKindShift`
pub const EVENT_KIND_SHIFT: u32 = 56;
/// `eventTypeBits`
pub const EVENT_TYPE_BITS: u64 = (1 << EVENT_KIND_SHIFT) - 1;
/// `eventKindBits`
pub const EVENT_KIND_BITS: u64 = !EVENT_TYPE_BITS;
/// `numEventKinds`. THE ONE COUNT OF KINDS: the host call
/// (`native_functions`), a block's counts of events (`block_context`) and
/// the tester (`psitest`) all use this one, so the assertion below that
/// no kind's bit is a bit of the notify mark holds of each of them.
pub const NUM_EVENT_KINDS: u32 = 2;
/// `maxUiEventFilters`
pub const MAX_UI_EVENT_FILTERS: usize = 64;
/// `blockEventBit`
pub const BLOCK_EVENT_BIT: u64 = 1 << 55;

/// For how long a block's events can be replayed, and the longest a
/// message may wait in a sink (C++ `UiEventDispatcher::lifetimeMs`).
pub const LIFETIME: Duration = Duration::from_millis(5000);
/// How many blocks may wait for the dispatch thread. One more is dropped
/// (and everyone is told to read again): that is the bound on what the
/// chain thread can make the hub hold, in place of the C++ ring's size.
pub const MAX_BLOCKS_WAITING: usize = ui_event_stream::MAX_BLOCKS_WAITING as usize;
/// `EventLimits::answerOnlyIdleMs`, `answerOnlyMaxMs`
pub const ANSWER_ONLY_IDLE: Duration = Duration::from_millis(2000);
pub const ANSWER_ONLY_MAX: Duration = Duration::from_millis(10000);

/// WebSocket close codes the hub uses (C++ `uiTooSlow`): a subscriber that
/// is too slow is at fault (1008, policy), one that is refused is to try
/// again later (1013).
pub const CLOSE_POLICY: u16 = 1008;
pub const CLOSE_TRY_AGAIN_LATER: u16 = 1013;
/// The close of a socket whose sign-in has ended: the code and the reason
/// its service closes one with whose token it does not take (x-events,
/// `tokenNotTakenCode` and `tokenNotTakenReason`). One code and one word
/// for both, so a client reads them alike: sign in again.
pub const CLOSE_SIGN_IN_ENDED: u16 = 4401;
/// What a socket is closed with whose sign-in was looked at on a branch
/// of the chain that the node has left ([`Dispatcher::branch_taken`]): an
/// ordinary close (1012, "service restart": the client may connect
/// again), NOT the one of an ended sign-in. The client connects again and
/// says its token, which is then looked at against the chain as it now is.
pub const CLOSE_CONNECT_AGAIN: u16 = 1012;
pub const BRANCH_SWITCHED_REASON: &str = "branch switched";
pub const SIGN_IN_ENDED_REASON: &str = "invalid_token";

/// `eventKindBit`
pub const fn event_kind_bit(kind: u32) -> u64 {
    1 << (EVENT_KIND_SHIFT + kind)
}

/// `eventRealKindBits`: the bits of the kinds there are. What is above
/// them in the top byte is not a kind (the notify mark, below).
pub const EVENT_REAL_KIND_BITS: u64 = ((1 << NUM_EVENT_KINDS) - 1) << EVENT_KIND_SHIFT;

// The notify mark (`UiEvent.hpp`, gofractally/psibase#2853): what a service
// may write in the top byte of an event's type, above the kinds.
//
// THE PRIVACY RULE: the mark is kept ONLY on a UI event whose audience is
// named accounts (`EventReaders`). A public event, an event for a key and
// a history event never carry it, whatever the service wrote. So whatever
// is done with a marked event later (a wake-up of a person's device) can
// only ever reach accounts the service named in that event.

/// `eventNotifyBit` (bit 58): this event is worth telling its readers of
/// when no page of theirs is open.
pub const EVENT_NOTIFY_BIT: u64 = 1 << 58;
/// `eventSpareBit` (bit 59): never kept.
pub const EVENT_SPARE_BIT: u64 = 1 << 59;
/// `eventSoonShift`, `eventSoonBits` (bits 60 to 63): how soon, one of 16
/// steps (`eventSoonSeconds`; `psibase::UI_EVENT_SOON_SECONDS`); kept only
/// with the notify bit.
pub const EVENT_SOON_SHIFT: u32 = 60;
pub const EVENT_SOON_BITS: u64 = 0xf << EVENT_SOON_SHIFT;
/// `eventMarkBits`: everything of the mark.
pub const EVENT_MARK_BITS: u64 = EVENT_NOTIFY_BIT | EVENT_SOON_BITS;
// A KIND'S BIT IS NEVER A BIT OF THE MARK. A kind's bit is
// 1 << (56 + kind): a third kind would be bit 58, the notify bit, and
// every event of it would read as marked. Whoever adds a kind moves the
// mark first (and its twin: `UiEvent.hpp`, the same assertion).
const _: () = assert!(
    EVENT_REAL_KIND_BITS & (EVENT_MARK_BITS | EVENT_SPARE_BIT) == 0,
    "an event kind's bit is a bit of the notify mark"
);

/// `eventKeptMark`: what the node keeps of the top byte a service wrote in an
/// event's type: the notify bit and the how-soon step, on a UI event with
/// named readers that has the notify bit; nothing otherwise.
pub const fn event_kept_mark(written: u64, kind: u32, named_readers: bool) -> u64 {
    if kind == 0 && named_readers && written & EVENT_NOTIFY_BIT != 0 {
        written & EVENT_MARK_BITS
    } else {
        0
    }
}

/// `eventMatches`: whether a subscription with this mask is sent an event
/// of this type. The kind is tested on the kinds there are: no mask
/// selects by a bit of the mark.
pub const fn event_matches(r#type: u64, mask: u64) -> bool {
    (r#type & mask & EVENT_REAL_KIND_BITS) != 0 && (r#type & mask & EVENT_TYPE_BITS) != 0
}

// ---------------------------------------------------------------------------
// The packed types (`UiEvent.hpp`)
// ---------------------------------------------------------------------------

#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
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

/// `BlockEvent`: the node's own event, the last of every block.
#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct BlockEvent {
    pub blockNum: u32,
    /// Microseconds since the epoch
    pub time: i64,
    pub producer: AccountNumber,
    pub commitNum: u32,
    pub blockId: Checksum256,
    pub previous: Checksum256,
}

/// `UiEventFilter`
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct UiEventFilter {
    pub service: AccountNumber,
    pub mask: u64,
    pub user: AccountNumber,
    pub sub: u32,
    pub from: u32,
}

/// `UiSubscription`: the argument of the `socketSubscribe` host function.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct UiSubscription {
    #[psio(max = 64)]
    pub filters: Vec<UiEventFilter>,
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct EventsSubscribed {
    pub block: u32,
}
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
pub struct EventsOfBlock {
    pub block: u32,
    pub sub: u32,
    pub events: Vec<psio::pssz::Nested<UiEventBody>>,
    /// The block's time, its header's: seconds since 1970. It is known
    /// when the block starts, so the events of a transaction carry it
    /// before the block is finished (gofractally/psibase#2659).
    pub time: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct EventsReset {
    pub block: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct QueryResult {
    pub sub: u32,
    pub block: u32,
    pub status: u16,
    pub body: Vec<u8>,
}
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct EventsGap {
    pub sub: u32,
    pub oldest: u32,
}
/// `EventSocketMessage`: what is written to a subscribed WebSocket.
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
pub enum EventSocketMessage {
    EventsSubscribed(EventsSubscribed),
    EventsOfBlock(EventsOfBlock),
    EventsReset(EventsReset),
    QueryResult(QueryResult),
    EventsGap(EventsGap),
}

/// The argument of `socketSubscribe`, if it is well formed (C++
/// `validate_strict<UiSubscription>` and `from_pssz`).
pub fn parse_subscription(packed: &[u8]) -> Option<UiSubscription> {
    if psio::validate_pssz::<UiSubscription>(packed).is_err() {
        return None;
    }
    let subscription: UiSubscription = psio::from_pssz(packed).ok()?;
    (subscription.filters.len() <= MAX_UI_EVENT_FILTERS).then_some(subscription)
}

/// Who an event is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Audience {
    /// The accounts named (the empty account names nobody).
    Readers(Vec<u64>),
    /// Anybody the node serves (the key of all zeros).
    Public,
    /// Any other key: a group, delivered to nobody until the node can
    /// encrypt to it.
    Nobody,
}

/// An event the node delivers (C++ `wellFormed`, `copyRun`): its body as
/// a subscriber is sent it, with the service that emitted it and its kind
/// written in whatever the service wrote there. Of the top byte the
/// service wrote, only the notify mark is kept, and only where the privacy
/// rule allows it ([`event_kept_mark`]).
#[derive(Debug, Clone)]
pub struct CheckedEvent {
    pub service: u64,
    /// The event bit, the kind bit and, on a UI event with named readers,
    /// the notify mark
    pub r#type: u64,
    pub audience: Audience,
    /// The packed `UiEventBody`
    pub body: Vec<u8>,
}

/// Checks the bytes a service gave to `emitEvent`: a well-formed `UiEvent`
/// with exactly one type bit, of a kind there is. `None`: delivered to
/// nobody.
pub fn check_event(caller: AccountNumber, kind: u32, event: &[u8]) -> Option<CheckedEvent> {
    if kind >= NUM_EVENT_KINDS || psio::validate_pssz::<UiEvent>(event).is_err() {
        return None;
    }
    let decoded: UiEvent = psio::from_pssz(event).ok()?;
    let written = decoded.body.decode().ok()?.r#type;
    let bit = written & EVENT_TYPE_BITS;
    if bit.count_ones() != 1 {
        return None;
    }
    let named = matches!(decoded.audience, EventAudience::EventReaders(_));
    let r#type = bit | event_kind_bit(kind) | event_kept_mark(written, kind, named);
    // The body: [u16 size of its fixed part][u64 service][u64 type] ...
    let mut body = decoded.body.into_bytes();
    if body.len() < 18 || u16::from_le_bytes([body[0], body[1]]) < 16 {
        return None;
    }
    body[2..10].copy_from_slice(&caller.value.to_le_bytes());
    body[10..18].copy_from_slice(&r#type.to_le_bytes());
    let audience = match decoded.audience {
        EventAudience::EventReaders(readers) => {
            Audience::Readers(readers.accounts.iter().map(|a| a.value).collect())
        }
        EventAudience::EventKey(key) if key.key == [0u8; 32] => Audience::Public,
        EventAudience::EventKey(_) => Audience::Nobody,
    };
    Some(CheckedEvent {
        service: caller.value,
        r#type,
        audience,
        body,
    })
}

/// C++ `eventsOfBlockHeader` and the bodies behind it: the packed
/// `EventSocketMessage` holding an `EventsOfBlock`, written without
/// building the value.
///
/// `[u8 which message][u32 size of the record's fixed part][u32 block]
/// [u32 sub][u32 where the list begins][u32 time]`, the list `[u32 where
/// body i begins] * n`, and the bodies.
pub fn events_of_block_message<'a>(
    block: BlockNum,
    sub: u32,
    time: u32,
    bodies: impl Iterator<Item = &'a [u8]> + Clone,
) -> Vec<u8> {
    const FIXED: usize = 1 + 4 + 4 + 4 + 4 + 4;
    let n = bodies.clone().count();
    let size: usize = bodies.clone().map(|b| b.len()).sum();
    let mut out = Vec::with_capacity(FIXED + 4 * n + size);
    out.push(1); // which alternative of EventSocketMessage
    let list_at: u32 = 4 + 4 + 4 + 4;
    out.extend_from_slice(&list_at.to_le_bytes());
    out.extend_from_slice(&block.to_le_bytes());
    out.extend_from_slice(&sub.to_le_bytes());
    out.extend_from_slice(&list_at.to_le_bytes());
    out.extend_from_slice(&time.to_le_bytes());
    let mut at = (n * 4) as u32; // from the start of the list
    for body in bodies.clone() {
        out.extend_from_slice(&at.to_le_bytes());
        at += body.len() as u32;
    }
    for body in bodies {
        out.extend_from_slice(body);
    }
    out
}

/// The node's own event of a block (C++ `BlockContext::blockEvent`), as
/// the body a subscriber is sent: public, in the name of `transact`, a UI
/// event with the bit [`BLOCK_EVENT_BIT`].
pub fn block_event(block: &PublishedBlock) -> CheckedEvent {
    let service = block_event_service();
    let r#type = BLOCK_EVENT_BIT | event_kind_bit(0);
    let body = psio::to_pssz(&UiEventBody {
        service,
        r#type,
        data: psio::to_pssz(&BlockEvent {
            blockNum: block.block_num,
            time: block.time_us,
            producer: block.producer,
            commitNum: block.commit_num,
            blockId: block.block_id,
            previous: block.previous,
        }),
    });
    CheckedEvent {
        service: service.value,
        r#type,
        audience: Audience::Public,
        body,
    }
}

/// `blockEventService`
pub fn block_event_service() -> AccountNumber {
    "transact".parse().expect("a valid account name")
}

// ---------------------------------------------------------------------------
// The sink
// ---------------------------------------------------------------------------

/// What is sent events: a WebSocket (C++ `UiEventSink`). Called on the
/// dispatch thread; an implementation passes what it is given to its own
/// thread and returns.
pub trait UiEventSink: Send + Sync {
    /// Names the sink; no two sinks of a process have the same.
    fn ui_key(&self) -> u64;
    /// One binary message for the client. `false`: the sink cannot take it
    /// (it holds its share of memory already, or what it holds is older
    /// than the lifetime): it is too far behind. Nothing was queued then.
    fn ui_message(&self, data: Vec<u8>) -> bool;
    /// How much the sink was given and has not written yet (bytes).
    fn ui_backlog(&self) -> usize;
    /// The sink is to close, with this WebSocket close code and reason.
    /// `drop_pending`: what waits for it is dropped (it is too slow);
    /// otherwise what waits is written first (it was one too many, and its
    /// answers are still owed). No more messages are taken afterwards.
    fn ui_close(&self, code: u16, reason: &'static str, drop_pending: bool);
    /// Whether the connection is still there.
    fn ui_alive(&self) -> bool;
}

/// Limits of the socket side that the node's options set (C++
/// `EventLimits`), read as the node runs.
#[derive(Debug)]
pub struct EventLimits {
    /// `max-websockets`: the most sinks subscribed at once.
    pub max_subscribers: AtomicU32,
    /// `socket-lag-budget`, milliseconds: how late the dispatch thread may
    /// come to a block before it ends the subscribers with the most
    /// waiting.
    pub lag_budget_ms: AtomicU32,
    /// The outbox ([`Outbox`]): how many blocks above the last
    /// irreversible one it keeps a record of. One more, and the oldest
    /// goes with its marked events.
    pub outbox_blocks: AtomicU32,
    /// The outbox: how many marked events may wait for their block to be
    /// irreversible. Over it, the oldest go.
    pub outbox_events: AtomicU32,
    /// The outbox: how many bytes of their data may wait. Over it, the
    /// oldest go.
    pub outbox_bytes: AtomicU32,
}

impl Default for EventLimits {
    fn default() -> Self {
        EventLimits {
            max_subscribers: AtomicU32::new(4096),
            lag_budget_ms: AtomicU32::new(50),
            outbox_blocks: AtomicU32::new(marked_bounds::OUTBOX_BLOCKS),
            outbox_events: AtomicU32::new(marked_bounds::OUTBOX_EVENTS),
            outbox_bytes: AtomicU32::new(marked_bounds::OUTBOX_BYTES),
        }
    }
}

/// What the dispatch thread did, for whoever measures (any thread reads;
/// the dispatch thread alone writes, on a line of its own). C++
/// `UiEventHub::Counters`, the ones that exist here. What the executing
/// thread counts (what it handed over, what it dropped) is
/// [`ui_event_stream::PublisherCounters`].
#[derive(Debug, Default)]
#[repr(align(128))]
pub struct Counters {
    /// Blocks taken by the dispatch thread
    pub published: AtomicU64,
    /// Transactions whose events were taken by the dispatch thread
    pub transactions: AtomicU64,
    /// Blocks taken back after part of them was sent (each is one
    /// rollback, whoever was told)
    pub abandoned: AtomicU64,
    /// `EventsReset` messages sent
    pub resets: AtomicU64,
    /// Events checked and kept for delivery
    pub events: AtomicU64,
    /// Messages given to sinks
    pub messages: AtomicU64,
    /// Subscribers ended for being behind
    pub shed: AtomicU64,
    /// Subscriptions over the limit
    pub refused: AtomicU64,
    /// Sinks subscribed now
    pub subscribers: AtomicU32,
    /// Whether the dispatch thread was over its budget at the last block
    pub overloaded: AtomicBool,
    /// The outbox: marked events given to the outlet, their block being
    /// irreversible
    pub marked_handed: AtomicU64,
    /// The outbox: blocks given to the outlet (a block with no marked
    /// event is not)
    pub marked_blocks: AtomicU64,
    /// The outbox: marked events of blocks that did not become
    /// irreversible, or that nothing here could show to have (a fork;
    /// blocks that did not come through this thread)
    pub marked_taken_back: AtomicU64,
    /// The outbox: marked events dropped at one of its bounds, not taken
    /// by the outlet, or waiting when the hand-off was turned off
    pub marked_dropped: AtomicU64,
    /// The outbox: marked events waiting now
    pub marked_waiting: AtomicU64,
    /// The outbox: how many blocks the newest block this thread had was
    /// ahead of the block handed over, at the last hand-over: how long a
    /// marked event waited for final, in blocks. Written before the
    /// outlet is called with that block.
    pub marked_lag: AtomicU64,
    /// The outbox: the most that ever was
    pub marked_lag_max: AtomicU64,
}

/// A block that became the head, with the events its transactions
/// emitted, as the chain thread hands it over.
#[derive(Debug, Clone, Default)]
pub struct PublishedBlock {
    pub block_num: BlockNum,
    pub block_id: Checksum256,
    pub previous: Checksum256,
    /// The header's time, microseconds since the epoch
    pub time_us: i64,
    pub producer: AccountNumber,
    pub commit_num: BlockNum,
    pub events: Vec<EmittedEvent>,
}

impl PublishedBlock {
    /// The header's time as the header has it: seconds since 1970.
    pub fn time(&self) -> u32 {
        (self.time_us / 1_000_000) as u32
    }
}

// ---------------------------------------------------------------------------
// The outbox: marked events that wait for their block to be irreversible
// ---------------------------------------------------------------------------

/// Every bound of the hand-off of marked events
/// (gofractally/psibase#2856), in one place, with what each means. They
/// are constants of the node today: an option for one of them has to be
/// taken by both nodes' option parsers (the C++ node has no outlet and
/// would accept it and do nothing). Whoever makes one an option finds it
/// here and nowhere else. What goes over a bound is dropped and counted
/// ([`Counters::marked_dropped`]); nothing here ever waits.
pub mod marked_bounds {
    /// The outbox keeps a record of at most this many blocks above the
    /// last irreversible one. One more, and the oldest goes with its
    /// marked events. It is how far the commit point may fall behind the
    /// head before marked events are lost: with a block a second, about
    /// 17 minutes. (The default of [`super::EventLimits::outbox_blocks`].)
    pub const OUTBOX_BLOCKS: u32 = 1024;
    /// At most this many marked events wait in the outbox for their
    /// block to be irreversible. Over it, the oldest go. (The default of
    /// [`super::EventLimits::outbox_events`].)
    pub const OUTBOX_EVENTS: u32 = 16_384;
    /// At most this many bytes of their data wait there (an event's data
    /// is at most 2,048 bytes). Over it, the oldest go. (The default of
    /// [`super::EventLimits::outbox_bytes`].)
    pub const OUTBOX_BYTES: u32 = 4 << 20;
    /// At most this many released blocks wait for the node's thread to
    /// call `x-notify` (`psinode-http`, `marked.rs`). One more is not
    /// taken: its marked events are dropped.
    pub const CALLS_WAITING: u64 = 256;
    /// The executing thread does not say where its commit point is while
    /// the dispatch thread has this many blocks waiting, which is the
    /// stream's own bound on blocks (a block beyond it is dropped too):
    /// the next commit point says as much and more.
    pub const COMMIT_NOT_SAID_BEHIND: u64 = crate::ui_event_stream::MAX_BLOCKS_WAITING;
}

/// Where the marked events of irreversible blocks go
/// (gofractally/psibase#2856): whoever runs the node-local service
/// `x-notify` gives the hub one. Called on the dispatch thread; an
/// implementation passes the block to its own thread and returns.
pub trait MarkedOutlet: Send + Sync {
    /// The marked events of one irreversible block, in the order they
    /// were emitted. `false`: not taken (too much waits there already, or
    /// the node is stopping). Nothing was queued then, and the block's
    /// events are counted as dropped.
    fn marked(&self, block: psibase::MarkedBlock) -> bool;
}

/// A block the outbox has a record of: one above the last irreversible
/// block it knows.
struct OutboxBlock {
    num: BlockNum,
    id: Checksum256,
    time_us: i64,
    /// Its marked events. Empty for most blocks: an empty list holds no
    /// memory.
    events: Vec<psibase::MarkedEvent>,
    /// The bytes of their data
    bytes: usize,
}

/// The events that carry the notify mark ([`EVENT_NOTIFY_BIT`]), kept
/// until their block is irreversible and then given to the outlet, a
/// block at a time, in order. **The wait for final is here, in the node:
/// what leaves through the outlet can never be taken back.**
///
/// What it keeps is one chain: the blocks that became the head since the
/// last irreversible block it knows, each the next of the one before it
/// (by id, as the block's header names its parent). A block that is not
/// the next of the last one replaces what is at and above its number; if
/// what is left does not end in its parent, nothing shows how the two
/// relate and everything kept goes. So a block is in the chain only while
/// every block between it and the newest one was seen here.
///
/// Irreversible is the node's own word ([`Outbox::committed`]: the fork
/// database's commit point, with that block's id), not a block header's
/// `commitNum`, which under BFT is one producer's claim that nothing
/// checks. The blocks of the chain up to the irreversible one are
/// released when the chain's block of that number **is** that block; when
/// it is another block, the chain kept is of a fork that lost and all of
/// it goes.
///
/// Nothing here is given out twice (a block leaves the chain when it is
/// given out), and nothing that is taken back is given out at all. What
/// can be lost: the marked events of blocks that did not come through the
/// dispatch thread one after the other (the node was catching up, or the
/// thread was too far behind and blocks were dropped on the way to it),
/// and what is over a bound. Each is counted ([`Counters`]).
///
/// Not thread safe: the dispatch thread's, inside the [`Dispatcher`].
pub struct Outbox {
    outlet: Arc<dyn MarkedOutlet>,
    limits: Arc<EventLimits>,
    counters: Arc<Counters>,
    /// Oldest first; the numbers have no gap.
    chain: VecDeque<OutboxBlock>,
    /// The last irreversible block the node named
    committed: Option<(BlockNum, Checksum256)>,
    /// Marked events waiting, and the bytes of their data
    events: usize,
    bytes: usize,
}

impl Outbox {
    pub fn new(
        outlet: Arc<dyn MarkedOutlet>,
        limits: Arc<EventLimits>,
        counters: Arc<Counters>,
    ) -> Outbox {
        Outbox {
            outlet,
            limits,
            counters,
            chain: VecDeque::new(),
            committed: None,
            events: 0,
            bytes: 0,
        }
    }

    /// How many blocks it has a record of
    pub fn blocks(&self) -> usize {
        self.chain.len()
    }
    /// How many marked events wait
    pub fn waiting(&self) -> usize {
        self.events
    }

    fn told(&self) {
        self.counters
            .marked_waiting
            .store(self.events as u64, Ordering::Relaxed);
    }

    /// Forgets the newest block kept. Its events are taken back.
    fn pop_back(&mut self) {
        if let Some(block) = self.chain.pop_back() {
            self.events -= block.events.len();
            self.bytes -= block.bytes;
            self.counters
                .marked_taken_back
                .fetch_add(block.events.len() as u64, Ordering::Relaxed);
        }
    }

    /// Nothing kept is known to be on the chain that goes on: all of it
    /// is taken back.
    fn take_back_all(&mut self) {
        if self.events != 0 {
            self.counters
                .marked_taken_back
                .fetch_add(self.events as u64, Ordering::Relaxed);
        }
        self.chain.clear();
        self.events = 0;
        self.bytes = 0;
    }

    /// The hand-off is turned off: what waits is dropped.
    fn turned_off(&mut self) {
        if self.events != 0 {
            self.counters
                .marked_dropped
                .fetch_add(self.events as u64, Ordering::Relaxed);
        }
        self.chain.clear();
        self.events = 0;
        self.bytes = 0;
        self.told();
    }

    /// A block became the head; `marked`: its events that carry the mark,
    /// in order.
    pub fn block(
        &mut self,
        num: BlockNum,
        id: Checksum256,
        previous: Checksum256,
        time_us: i64,
        marked: impl Iterator<Item = psibase::MarkedEvent>,
    ) {
        let next = self
            .chain
            .back()
            .is_some_and(|last| last.id == previous && last.num.wrapping_add(1) == num);
        if !next {
            // Another block of this number or of a lower one was the head
            // before: it and what was built on it are replaced.
            while self.chain.back().is_some_and(|last| last.num >= num) {
                self.pop_back();
            }
            // What is left ends in this block's parent, or nothing shows
            // that this block is built on it.
            let on_it = self
                .chain
                .back()
                .is_none_or(|last| last.id == previous && last.num.wrapping_add(1) == num);
            if !on_it {
                self.take_back_all();
            }
        }
        let events: Vec<psibase::MarkedEvent> = marked.collect();
        let bytes: usize = events.iter().map(|e| e.data.len()).sum();
        self.events += events.len();
        self.bytes += bytes;
        self.chain.push_back(OutboxBlock {
            num,
            id,
            time_us,
            events,
            bytes,
        });
        self.bound();
        self.release();
        self.told();
    }

    /// Over a bound, the oldest go: first the oldest events, then the
    /// oldest blocks' records.
    fn bound(&mut self) {
        let max_events = self.limits.outbox_events.load(Ordering::Relaxed) as usize;
        let max_bytes = self.limits.outbox_bytes.load(Ordering::Relaxed) as usize;
        if self.events > max_events || self.bytes > max_bytes {
            let mut dropped = 0;
            for block in self.chain.iter_mut() {
                if self.events <= max_events && self.bytes <= max_bytes {
                    break;
                }
                if !block.events.is_empty() {
                    dropped += block.events.len();
                    self.events -= block.events.len();
                    self.bytes -= block.bytes;
                    block.events = Vec::new();
                    block.bytes = 0;
                }
            }
            self.counters
                .marked_dropped
                .fetch_add(dropped as u64, Ordering::Relaxed);
        }
        let max_blocks = (self.limits.outbox_blocks.load(Ordering::Relaxed) as usize).max(1);
        while self.chain.len() > max_blocks {
            if let Some(block) = self.chain.pop_front() {
                self.events -= block.events.len();
                self.bytes -= block.bytes;
                self.counters
                    .marked_dropped
                    .fetch_add(block.events.len() as u64, Ordering::Relaxed);
            }
        }
    }

    /// The node says that this block is irreversible (and with it every
    /// block it is built on).
    pub fn committed(&mut self, num: BlockNum, id: Checksum256) {
        if self.committed.is_none_or(|(known, _)| num >= known) {
            self.committed = Some((num, id));
        }
        self.release();
        self.told();
    }

    /// Gives out the blocks of the chain that are irreversible.
    fn release(&mut self) {
        let Some((committed, committed_id)) = self.committed else {
            return;
        };
        let Some(first) = self.chain.front().map(|block| block.num) else {
            return;
        };
        if committed < first {
            // Below everything kept: it settles nothing here.
            return;
        }
        // (the numbers have no gap)
        let at = (committed - first) as usize;
        let Some(block) = self.chain.get(at) else {
            // Above everything kept: the node knew before this thread was
            // given the block. It is settled when the block comes.
            return;
        };
        if block.num != committed || block.id != committed_id {
            // The chain kept is not the one that became irreversible:
            // its block of that number never will be, nor what is built
            // on it, and nothing shows which blocks below it the two
            // chains share.
            self.take_back_all();
            return;
        }
        let newest = self.chain.back().map_or(committed, |block| block.num);
        for _ in 0..=at {
            let Some(block) = self.chain.pop_front() else {
                break;
            };
            if block.events.is_empty() {
                continue;
            }
            let n = block.events.len() as u64;
            self.events -= block.events.len();
            self.bytes -= block.bytes;
            let lag = u64::from(newest.saturating_sub(block.num));
            self.counters.marked_lag.store(lag, Ordering::Relaxed);
            if lag > self.counters.marked_lag_max.load(Ordering::Relaxed) {
                self.counters.marked_lag_max.store(lag, Ordering::Relaxed);
            }
            let taken = self.outlet.marked(psibase::MarkedBlock {
                block: block.num,
                id: block.id,
                time: block.time_us,
                events: block.events,
            });
            if taken {
                self.counters.marked_handed.fetch_add(n, Ordering::Relaxed);
                self.counters.marked_blocks.fetch_add(1, Ordering::Relaxed);
            } else {
                self.counters.marked_dropped.fetch_add(n, Ordering::Relaxed);
            }
        }
    }

    /// The head is this block, and the blocks on the way to it did not
    /// come through here.
    pub fn head_is(&mut self, num: BlockNum, id: Checksum256) {
        while self.chain.back().is_some_and(|last| last.num > num) {
            self.pop_back();
        }
        if !self
            .chain
            .back()
            .is_none_or(|last| last.num == num && last.id == id)
        {
            self.take_back_all();
        }
        self.told();
    }
}

/// The marked events among a block's checked events, as they are handed
/// over: a UI event with named readers that carries the mark
/// ([`event_kept_mark`] left it on nothing else). The empty account names
/// nobody; an event that names nobody else is not handed over.
fn marked_events(events: &[CheckedEvent]) -> impl Iterator<Item = psibase::MarkedEvent> + '_ {
    events.iter().filter_map(|event| {
        if event.r#type & EVENT_NOTIFY_BIT == 0 {
            return None;
        }
        let Audience::Readers(accounts) = &event.audience else {
            return None;
        };
        let readers: Vec<AccountNumber> = accounts
            .iter()
            .filter(|account| **account != 0)
            .map(|account| AccountNumber::new(*account))
            .collect();
        if readers.is_empty() {
            return None;
        }
        let body: UiEventBody = psio::from_pssz(&event.body).ok()?;
        Some(psibase::MarkedEvent {
            service: AccountNumber::new(event.service),
            r#type: event.r#type,
            readers,
            data: body.data,
        })
    })
}

// ---------------------------------------------------------------------------
// The dispatcher: the dispatch thread's state
// ---------------------------------------------------------------------------

struct Subscriber {
    key: u64,
    sub: u32,
    from: BlockNum,
    filters: Vec<UiEventFilter>,
    // Scratch of a block's delivery
    picked: Vec<u32>,
}

struct SinkEntry {
    sink: Arc<dyn UiEventSink>,
    subs: Vec<u32>,
    /// The filters as the service gave them, without the end filter: a
    /// subscription that names the same ones again replaces nothing
    asked: Vec<UiEventFilter>,
    /// When the sign-in the socket is held to ends
    end: Option<SignInEnd>,
}

// THE END FILTER (gofractally/psibase#3381). A socket's service says who
// the socket is by a token, and a token ends: the account's sign-in
// number moves (its keys were replaced, its auth service was set), or the
// token expires. The service is not run when an event is delivered, so it
// tells the node, with the socket's filters, when the socket's sign-in
// ends, and the node holds the socket to that as it delivers.
//
// It is said in the members a filter has (`UiSubscription` is checked
// strictly by both nodes, and a new member would be refused by one that
// does not know it): one filter whose mask has the spare bit and NO kind.
// Such a mask matches no event, so a node that does not know the end
// filter sends nothing for it. Its members read:
//
//    service, mask's type bits   the event that says an account's
//                                sign-in number moved (a UI event with
//                                the account among its readers)
//    user                        the account; none: no event ends it
//    from                        the first block in which that event ends
//                                the socket (the block after the one the
//                                token was looked at in)
//    sub                         the token's expiry, seconds since 1970
//
// The socket is closed with `CLOSE_SIGN_IN_ENDED`:
// - when a block that is the head carries that event at or after `from`.
//   From the transaction that carries it on, the socket is sent nothing
//   more of that block while the block is in progress (`held`), whatever
//   it subscribes to meanwhile. What the block's earlier transactions
//   said went out as they were applied;
// - when there is something to send it and the clock is past the expiry.
// Nothing is read for either and no timer runs: the first is one lookup
// for each reader of an event of a block, the second a comparison.
//
// It is closed with `CLOSE_CONNECT_AGAIN` where the chain goes on from
// another branch whose first block is below `from` (`branch_taken`).
//
// WHAT THE HUB DOES NOT SEE ENDS NOTHING: a block that was dropped on the
// way here (`lose`), and the blocks of a branch the node ran earlier and
// goes back to (`head_is`: the hub is told the head and no block). Every
// sink is told to read again and none is closed for it; the socket's
// service closes the one that then asks (x-events, rule 5).
#[derive(Debug, Clone, PartialEq, Eq)]
struct SignInEnd {
    service: u64,
    types: u64,
    user: u64,
    from: BlockNum,
    until: u32,
}

fn is_end_filter(filter: &UiEventFilter) -> bool {
    filter.mask & EVENT_SPARE_BIT != 0 && filter.mask & EVENT_REAL_KIND_BITS == 0
}

/// Takes the end filter out of the filters of a subscription (the first,
/// if a service gave more than one).
fn take_end(filters: &mut Vec<UiEventFilter>) -> Option<SignInEnd> {
    let end = filters
        .iter()
        .find(|filter| is_end_filter(filter))
        .map(|filter| SignInEnd {
            service: filter.service.value,
            types: filter.mask & EVENT_TYPE_BITS,
            user: filter.user.value,
            from: filter.from,
            until: filter.sub,
        });
    filters.retain(|filter| !is_end_filter(filter));
    end
}

/// Whether this event ends that sign-in: the service's UI event of that
/// type, with the account among its readers.
fn ends_sign_in(end: &SignInEnd, event: &CheckedEvent) -> bool {
    end.user != 0
        && event.service == end.service
        && event.r#type & event_kind_bit(0) != 0
        && event.r#type & end.types != 0
        && matches!(&event.audience, Audience::Readers(accounts) if accounts.contains(&end.user))
}

/// The node's clock, in seconds since 1970: what a token's expiry is
/// compared with (as its service compares it).
fn wall_seconds() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs().min(u64::from(u32::MAX)) as u32)
}

struct TopicEntry {
    subscriber: u32,
    mask: u64,
}

struct RecentBlock {
    block_num: BlockNum,
    /// The block's time: its header's, seconds since 1970
    time: u32,
    expires: Instant,
    events: Vec<CheckedEvent>,
}

/// The block whose transactions are being delivered as they are applied:
/// built by this node, or being executed, and not the head yet.
struct OpenBlock {
    block_num: BlockNum,
    /// The block's time: its header's, seconds since 1970
    time: u32,
    last_tx: u32,
    /// How many events the executing thread handed over for it (whether or
    /// not they were well formed)
    raw: usize,
    /// The ones that are delivered, checked once
    events: Vec<CheckedEvent>,
    /// The sockets that were sent part of it: the ones told to read again
    /// if it is taken back
    sent_to: HashSet<u64>,
}

struct AnswerOnly {
    sink: Arc<dyn UiEventSink>,
    since: Instant,
    last_request: Instant,
}

/// The subscriptions and the pass over a block that finds who is sent
/// what (C++ `UiEventDispatcher` and the dispatch thread's part of
/// `UiEventHub`). Not thread safe: the hub runs it on its thread; a test
/// calls it directly, with the time it wants it to be.
pub struct Dispatcher {
    limits: Arc<EventLimits>,
    counters: Arc<Counters>,
    sinks: HashMap<u64, SinkEntry>,
    subs: Vec<Option<Subscriber>>,
    free_subs: Vec<u32>,
    /// (service, account) -> who is subscribed; account 0: public events
    topics: HashMap<(u64, u64), Vec<TopicEntry>>,
    recent: VecDeque<RecentBlock>,
    have_last: bool,
    last_num: BlockNum,
    last_id: Checksum256,
    answer_only: HashMap<u64, AnswerOnly>,
    touched: Vec<u32>,
    open: Option<OpenBlock>,
    /// Something the executing thread handed over was dropped before it got
    /// here: nothing more of the block in progress is delivered, and at
    /// the next block that becomes the head everyone is told to read again.
    lossy: bool,
    /// The sockets the last `deliver` gave something
    served: Vec<u64>,
    frames: u64,
    /// The marked events that wait for their block to be irreversible.
    /// `None`: the hand-off is off, and nothing is kept for it.
    outbox: Option<Outbox>,
    /// (service, account) -> the sinks whose sign-in an event of that
    /// service for that account ends (`SignInEnd`)
    ends: HashMap<(u64, u64), Vec<u64>>,
    /// The sinks whose sign-in an event of the block in progress ends, if
    /// that block becomes the head: they are sent nothing more of it
    held: HashSet<u64>,
    /// The clock, as of the call in progress
    wall: u32,
    /// For how long a block is kept
    pub lifetime: Duration,
    /// The clock a token's expiry is held to (a test sets its own)
    pub clock: fn() -> u32,
}

impl Dispatcher {
    pub fn new(limits: Arc<EventLimits>, counters: Arc<Counters>) -> Dispatcher {
        Dispatcher {
            limits,
            counters,
            sinks: HashMap::new(),
            subs: Vec::new(),
            free_subs: Vec::new(),
            topics: HashMap::new(),
            recent: VecDeque::new(),
            have_last: false,
            last_num: 0,
            last_id: Checksum256::default(),
            answer_only: HashMap::new(),
            touched: Vec::new(),
            open: None,
            lossy: false,
            served: Vec::new(),
            frames: 0,
            outbox: None,
            ends: HashMap::new(),
            held: HashSet::new(),
            wall: 0,
            lifetime: LIFETIME,
            clock: wall_seconds,
        }
    }

    /// Turns the hand-off of marked events on (they go to `outlet` once
    /// their block is irreversible) or off (`None`: what waits is dropped
    /// and nothing more is kept).
    pub fn set_outlet(&mut self, outlet: Option<Arc<dyn MarkedOutlet>>) {
        match (outlet, &mut self.outbox) {
            (Some(outlet), Some(outbox)) => outbox.outlet = outlet,
            (Some(outlet), None) => {
                self.outbox = Some(Outbox::new(
                    outlet,
                    self.limits.clone(),
                    self.counters.clone(),
                ))
            }
            (None, outbox) => {
                if let Some(mut outbox) = outbox.take() {
                    outbox.turned_off();
                }
            }
        }
    }

    /// The outbox, if the hand-off is on (how much it holds, for whoever
    /// measures).
    pub fn outbox(&self) -> Option<&Outbox> {
        self.outbox.as_ref()
    }

    /// The node says that this block is irreversible.
    pub fn committed(&mut self, block_num: BlockNum, block_id: Checksum256) {
        if let Some(outbox) = &mut self.outbox {
            outbox.committed(block_num, block_id);
        }
    }

    /// How many sinks are subscribed
    pub fn subscribers(&self) -> usize {
        self.sinks.len()
    }
    pub fn subscribed(&self, key: u64) -> bool {
        self.sinks.contains_key(&key)
    }
    /// How many sinks only answer queries until they close
    pub fn answer_only(&self) -> usize {
        self.answer_only.len()
    }
    /// The blocks kept for replay
    pub fn recent_blocks(&self) -> usize {
        self.recent.len()
    }
    /// Frames given to sockets so far
    pub fn frames(&self) -> u64 {
        self.frames
    }
    /// The block whose transactions are being delivered, if any
    pub fn open_block(&self) -> Option<BlockNum> {
        self.open.as_ref().map(|open| open.block_num)
    }

    fn count(&self) {
        self.counters
            .subscribers
            .store(self.sinks.len() as u32, Ordering::Relaxed);
    }

    fn link(&mut self, index: u32, add: bool) {
        let Some(sub) = &self.subs[index as usize] else {
            return;
        };
        let mut topics: Vec<((u64, u64), u64)> = Vec::new();
        for filter in &sub.filters {
            if filter.mask == 0 {
                continue;
            }
            // Public events, and the ones that name the account this
            // filter reads as
            topics.push(((filter.service.value, 0), filter.mask));
            if filter.user.value != 0 {
                topics.push(((filter.service.value, filter.user.value), filter.mask));
            }
        }
        for (topic, mask) in topics {
            if add {
                self.topics.entry(topic).or_default().push(TopicEntry {
                    subscriber: index,
                    mask,
                });
            } else if let Some(entries) = self.topics.get_mut(&topic) {
                entries.retain(|e| e.subscriber != index);
                if entries.is_empty() {
                    self.topics.remove(&topic);
                }
            }
        }
    }

    /// C++ `UiEventDispatcher::unsubscribe`, and the sink is no longer
    /// answer-only either.
    pub fn unsubscribe(&mut self, key: u64) {
        self.answer_only.remove(&key);
        self.remove_subscriptions(key);
        self.count();
    }

    fn remove_subscriptions(&mut self, key: u64) {
        self.set_end(key, None);
        // (a hold on the sink stays until the block in progress is over:
        // what the sink subscribes to next is sent nothing more of it)
        if let Some(entry) = self.sinks.remove(&key) {
            for index in entry.subs {
                self.link(index, false);
                self.subs[index as usize] = None;
                self.free_subs.push(index);
            }
        }
    }

    /// Gives a sink that is subscribed the end of its sign-in, in place
    /// of the one it had.
    fn set_end(&mut self, key: u64, end: Option<SignInEnd>) {
        let Some(entry) = self.sinks.get_mut(&key) else {
            return;
        };
        let was = std::mem::replace(&mut entry.end, end.clone());
        if let Some(was) = was.filter(|was| was.user != 0) {
            let topic = (was.service, was.user);
            if let Some(keys) = self.ends.get_mut(&topic) {
                keys.retain(|k| *k != key);
                if keys.is_empty() {
                    self.ends.remove(&topic);
                }
            }
        }
        if let Some(end) = end.filter(|end| end.user != 0) {
            self.ends
                .entry((end.service, end.user))
                .or_default()
                .push(key);
        }
    }

    /// The sinks whose sign-in an event among these, of this block, ends.
    fn sign_ins_ending(&self, block_num: BlockNum, events: &[CheckedEvent]) -> Vec<u64> {
        let mut ending = Vec::new();
        if self.ends.is_empty() {
            return ending;
        }
        for event in events {
            let Audience::Readers(accounts) = &event.audience else {
                continue;
            };
            for account in accounts {
                let Some(keys) = self.ends.get(&(event.service, *account)) else {
                    continue;
                };
                for key in keys {
                    let ends = self
                        .sinks
                        .get(key)
                        .and_then(|entry| entry.end.as_ref())
                        .is_some_and(|end| end.from <= block_num && ends_sign_in(end, event));
                    if ends && !ending.contains(key) {
                        ending.push(*key);
                    }
                }
            }
        }
        ending
    }

    /// The sink's sign-in has ended: it is closed and told so, and no more
    /// follows. `why` is for the node's log.
    fn sign_in_ended(&mut self, key: u64, why: &str) {
        let Some(entry) = self.sinks.get(&key) else {
            return;
        };
        let sink = entry.sink.clone();
        self.remove_subscriptions(key);
        self.count();
        log::info!(target: "psinode", "Closing a connection: its sign-in has ended ({why})");
        sink.ui_close(CLOSE_SIGN_IN_ENDED, SIGN_IN_ENDED_REASON, true);
    }

    /// THE CHAIN GOES ON FROM ANOTHER BRANCH, whose first block here is
    /// `first` (gofractally/psibase#3381). A socket's end says from which
    /// block a move of its account's number ends it: the block after the
    /// one its token was looked at in. Where that is above `first`, the
    /// token was looked at in a block of the branch that is left: what
    /// that look found is not true of the chain any more, and a move of
    /// the number in the new branch at or below the look would end
    /// nothing. Such a socket is closed with an ordinary close
    /// ([`CLOSE_CONNECT_AGAIN`]), whoever it is of: it connects again, and
    /// its token is looked at against the chain as it now is. A socket
    /// bound at or below `first` is held to the new branch's blocks as to
    /// any other, and one with no end is nobody's.
    ///
    /// Once for each sink at a switch, as telling each to read again is.
    fn branch_taken(&mut self, first: BlockNum) {
        let mut bound_above: Vec<u64> = self
            .sinks
            .iter()
            .filter(|(_, entry)| entry.end.as_ref().is_some_and(|end| end.from > first))
            .map(|(key, _)| *key)
            .collect();
        bound_above.sort_unstable();
        for key in bound_above {
            let Some(entry) = self.sinks.get(&key) else {
                continue;
            };
            let sink = entry.sink.clone();
            self.remove_subscriptions(key);
            log::info!(target: "psinode", "Closing a connection: its sign-in was looked at on a branch that was left");
            sink.ui_close(CLOSE_CONNECT_AGAIN, BRANCH_SWITCHED_REASON, true);
        }
        self.count();
    }

    /// Holds a sink to the end of its sign-in against what was dispatched
    /// before the end was given: a block kept from `from` on that carries
    /// the event ends it (`false`), and the block in progress that carries
    /// it sends the sink nothing more.
    fn end_in_what_is_kept(&mut self, key: u64) -> bool {
        let Some(end) = self.sinks.get(&key).and_then(|entry| entry.end.clone()) else {
            return true;
        };
        let carries = |block_num: BlockNum, events: &[CheckedEvent]| {
            block_num >= end.from && events.iter().any(|event| ends_sign_in(&end, event))
        };
        if self
            .recent
            .iter()
            .any(|block| carries(block.block_num, &block.events))
        {
            self.sign_in_ended(key, "the account's sign-in number moved");
            return false;
        }
        if self
            .open
            .as_ref()
            .is_some_and(|open| carries(open.block_num, &open.events))
        {
            self.held.insert(key);
        }
        true
    }

    /// C++ `UiEventHub::subscribeNow`: replaces the sink's subscriptions
    /// with `subscription` (none: unsubscribes), replays to the new ones
    /// the blocks they start at, and says where the ones without a start
    /// begin.
    pub fn subscribe(
        &mut self,
        sink: Arc<dyn UiEventSink>,
        subscription: UiSubscription,
        now: Instant,
    ) {
        let key = sink.ui_key();
        self.wall = (self.clock)();
        // A sink that was refused only answers queries until it closes
        if let Some(refused) = self.answer_only.get_mut(&key) {
            refused.last_request = now;
            return;
        }
        // When the socket's sign-in ends is not one of its filters
        let mut subscription = subscription;
        let end = take_end(&mut subscription.filters);
        // The same filters again, under another end (the socket was given
        // a renewed token): nothing is replaced, and nothing is said.
        // (A hold that the block in progress put on the socket stays, here
        // and below: whatever its service says of the socket next, it is
        // sent nothing more of that block.)
        if !subscription.filters.is_empty()
            && self
                .sinks
                .get(&key)
                .is_some_and(|entry| entry.asked == subscription.filters)
        {
            self.set_end(key, end);
            self.end_in_what_is_kept(key);
            return;
        }
        // The node takes so many subscribers and no more
        let most = self.limits.max_subscribers.load(Ordering::Relaxed) as usize;
        if !subscription.filters.is_empty()
            && !self.sinks.contains_key(&key)
            && self.sinks.len() >= most
        {
            // The limit counts the sinks that are alive
            self.prune();
            if self.sinks.len() >= most {
                self.refuse(sink, now);
                return;
            }
        }
        // A subscription the sink already has, named again, goes on: it is
        // not new, and is not given again the blocks it has had.
        let had: Vec<u32> = self
            .sinks
            .get(&key)
            .map(|entry| {
                entry
                    .subs
                    .iter()
                    .filter_map(|i| self.subs[*i as usize].as_ref().map(|s| s.sub))
                    .collect()
            })
            .unwrap_or_default();
        // What each of them was sent so far of a block in progress
        let before: Vec<(u32, Vec<UiEventFilter>)> = match (&self.open, self.sinks.get(&key)) {
            (Some(_), Some(entry)) => entry
                .subs
                .iter()
                .filter_map(|i| {
                    self.subs[*i as usize]
                        .as_ref()
                        .map(|s| (s.sub, s.filters.clone()))
                })
                .collect(),
            _ => Vec::new(),
        };
        self.remove_subscriptions(key);
        if subscription.filters.is_empty() {
            self.count();
            return;
        }
        // One subscriber per subscription number; within one, one entry
        // per service and account: masks of one named twice are joined
        let asked = subscription.filters.clone();
        let mut filters = subscription.filters;
        filters.sort_by_key(|f| (f.sub, f.service.value, f.user.value));
        let mut indexes = Vec::new();
        let mut added = Vec::new();
        let mut i = 0;
        while i < filters.len() {
            let mut sub = Subscriber {
                key,
                sub: filters[i].sub,
                from: 0,
                filters: Vec::new(),
                picked: Vec::new(),
            };
            while i < filters.len() && filters[i].sub == sub.sub {
                // The latest start asked for is the one that holds
                sub.from = sub.from.max(filters[i].from);
                match sub.filters.last_mut() {
                    Some(last)
                        if last.service == filters[i].service && last.user == filters[i].user =>
                    {
                        last.mask |= filters[i].mask
                    }
                    _ => sub.filters.push(filters[i].clone()),
                }
                i += 1;
            }
            sub.filters.shrink_to_fit();
            // 0 is the number of subscriptions that have none: one more
            // service under it is something new
            let new = sub.sub == 0 || !had.contains(&sub.sub);
            let index = match self.free_subs.pop() {
                Some(index) => {
                    self.subs[index as usize] = Some(sub);
                    index
                }
                None => {
                    self.subs.push(Some(sub));
                    (self.subs.len() - 1) as u32
                }
            };
            self.link(index, true);
            indexes.push(index);
            if new {
                added.push(index);
            }
        }
        let all = indexes.clone();
        self.sinks.insert(
            key,
            SinkEntry {
                sink: sink.clone(),
                subs: indexes,
                asked,
                end: None,
            },
        );
        self.count();
        self.set_end(key, end);
        if !self.end_in_what_is_kept(key) {
            return;
        }

        let mut from_next = false;
        self.forget_expired(now);
        let newest = self.last_num;
        for index in added {
            let Some(sub) = &self.subs[index as usize] else {
                // Its sink was ended while an earlier one was replayed
                return;
            };
            let (from, number) = (sub.from, sub.sub);
            if from == 0 {
                from_next = true;
                continue;
            }
            // Starts at a block already dispatched: it is given those
            // blocks from the ones kept, or told they are gone
            if from > newest {
                continue;
            }
            // The oldest block that is still there
            let oldest = self.recent.front().map_or(newest + 1, |b| b.block_num);
            if from < oldest {
                if !self.send(
                    key,
                    message(EventSocketMessage::EventsGap(EventsGap {
                        sub: number,
                        oldest,
                    })),
                ) {
                    return;
                }
                continue;
            }
            for at in 0..self.recent.len() {
                if self.recent[at].block_num >= from && !self.replay(index, at) {
                    return;
                }
            }
        }
        // A subscription with no starting block is told where it starts
        if from_next
            && !self.send(
                key,
                message(EventSocketMessage::EventsSubscribed(EventsSubscribed {
                    block: self.last_num,
                })),
            )
        {
            return;
        }
        // The block whose transactions are being delivered is a block after
        // the one named: what was sent of it so far is this subscription's
        // too, and the rest follows as it comes.
        // (A subscription the socket had is sent only what its filters did
        // not cover before: a service added under the same number.)
        if self.open.is_some() {
            for index in all {
                let number = self
                    .subs
                    .get(index as usize)
                    .and_then(|s| s.as_ref())
                    .map(|s| s.sub);
                let had = before
                    .iter()
                    .find(|(sub, _)| Some(*sub) == number)
                    .map_or(&[][..], |(_, filters)| filters.as_slice());
                if !self.replay_open(index, had) {
                    return;
                }
            }
        }
    }

    /// Gives one subscription what it is to be sent of the block in
    /// progress so far, but for what the filters `had` were sent already.
    /// `false`: its sink was ended.
    fn replay_open(&mut self, index: u32, had: &[UiEventFilter]) -> bool {
        let (Some(sub), Some(open)) = (
            self.subs.get(index as usize).and_then(|s| s.as_ref()),
            &self.open,
        ) else {
            return true;
        };
        if sub.from > open.block_num || self.held.contains(&sub.key) {
            return true;
        }
        let picked: Vec<&[u8]> = open
            .events
            .iter()
            .filter(|event| sub.filters.iter().any(|filter| wants(filter, event)))
            .filter(|event| !had.iter().any(|filter| wants(filter, event)))
            .map(|event| event.body.as_slice())
            .collect();
        if picked.is_empty() {
            return true;
        }
        let data =
            events_of_block_message(open.block_num, sub.sub, open.time, picked.iter().copied());
        let key = sub.key;
        if !self.send(key, data) {
            return false;
        }
        if let Some(open) = &mut self.open {
            open.sent_to.insert(key);
        }
        true
    }

    /// One subscriber too many (C++ `WebSocket::uiRefused`). A page's first
    /// view comes over this socket, as the answers to its queries: so it
    /// is not closed at once but only answers queries, and is closed when
    /// it has asked nothing for a while or has been answer-only for long
    /// enough. Unless there are too many of those as well.
    fn refuse(&mut self, sink: Arc<dyn UiEventSink>, now: Instant) {
        self.counters.refused.fetch_add(1, Ordering::Relaxed);
        let cap = self.limits.max_subscribers.load(Ordering::Relaxed) as usize;
        if self.answer_only.len() >= cap {
            log::info!(target: "psinode", "Closing a connection: too many subscribers");
            sink.ui_close(CLOSE_TRY_AGAIN_LATER, "too many subscribers", false);
            return;
        }
        log::info!(target: "psinode",
            "One subscriber too many: the connection only answers queries, then closes");
        self.answer_only.insert(
            sink.ui_key(),
            AnswerOnly {
                sink,
                since: now,
                last_request: now,
            },
        );
    }

    /// Whether [`Dispatcher::tick`] has something to do as time passes.
    pub fn needs_tick(&self) -> bool {
        !self.answer_only.is_empty()
    }

    /// What is done as time passes: the sinks that only answer queries are
    /// closed when they are due.
    pub fn tick(&mut self, now: Instant) {
        if self.answer_only.is_empty() {
            return;
        }
        let due: Vec<u64> = self
            .answer_only
            .iter()
            .filter(|(_, a)| {
                !a.sink.ui_alive()
                    || now.duration_since(a.last_request) >= ANSWER_ONLY_IDLE
                    || now.duration_since(a.since) >= ANSWER_ONLY_MAX
            })
            .map(|(key, _)| *key)
            .collect();
        for key in due {
            if let Some(refused) = self.answer_only.remove(&key) {
                if refused.sink.ui_alive() {
                    log::info!(target: "psinode", "Closing a connection: too many subscribers");
                    refused
                        .sink
                        .ui_close(CLOSE_TRY_AGAIN_LATER, "too many subscribers", false);
                }
            }
        }
    }

    /// Gives a sink a message. `false`: it could not take it, and was
    /// ended for it.
    fn send(&mut self, key: u64, data: Vec<u8>) -> bool {
        let Some(entry) = self.sinks.get(&key) else {
            return false;
        };
        // The token the socket is held to says when it expires: past
        // that, the socket is sent nothing and is told so
        if entry.end.as_ref().is_some_and(|end| self.wall > end.until) {
            self.sign_in_ended(key, "its token has expired");
            return false;
        }
        if ui_event_stream::send_to_subscriber(&*entry.sink, key, data) {
            self.counters.messages.fetch_add(1, Ordering::Relaxed);
            self.frames += 1;
            true
        } else {
            self.end(key, "queue full");
            false
        }
    }

    /// The sink is ended for being behind, and no more follows (C++
    /// `uiEnded`). `why` is for the node's log; the client is told "too
    /// slow" whatever it was.
    fn end(&mut self, key: u64, why: &str) {
        let Some(entry) = self.sinks.get(&key) else {
            return;
        };
        let sink = entry.sink.clone();
        self.remove_subscriptions(key);
        self.count();
        self.counters.shed.fetch_add(1, Ordering::Relaxed);
        log::info!(target: "psinode", "Closing a connection: too slow ({why})");
        sink.ui_close(CLOSE_POLICY, "too slow", true);
    }

    /// C++ `UiEventDispatcher::replay`: gives one subscription what it is
    /// to be sent of a block that was dispatched before it existed.
    /// `false`: its sink was ended.
    fn replay(&mut self, index: u32, at: usize) -> bool {
        let Some(sub) = &self.subs[index as usize] else {
            return false;
        };
        let block = &self.recent[at];
        let picked: Vec<&[u8]> = block
            .events
            .iter()
            .filter(|event| sub.filters.iter().any(|filter| wants(filter, event)))
            .map(|event| event.body.as_slice())
            .collect();
        if picked.is_empty() {
            return true;
        }
        let data =
            events_of_block_message(block.block_num, sub.sub, block.time, picked.iter().copied());
        let key = sub.key;
        self.send(key, data)
    }

    fn matches(&mut self, topic: (u64, u64), r#type: u64, event: u32, block: BlockNum) {
        let Some(entries) = self.topics.get(&topic) else {
            return;
        };
        for entry in entries {
            if !event_matches(r#type, entry.mask) {
                continue;
            }
            let Some(sub) = self.subs[entry.subscriber as usize].as_mut() else {
                continue;
            };
            // A subscription that starts after this block (its query
            // already read the block's effects)
            if sub.from > block {
                continue;
            }
            // Events are visited in order, so one that was just recorded
            // for this subscriber (it is in the audience twice) is the
            // last one.
            if sub.picked.last() == Some(&event) {
                continue;
            }
            if sub.picked.is_empty() {
                self.touched.push(entry.subscriber);
            }
            sub.picked.push(event);
        }
    }

    /// C++ `UiEventDispatcher::deliver`: one run of a block's events (a
    /// transaction's, or a whole block's). The sockets that were given a
    /// frame are in `served` afterwards.
    fn deliver(&mut self, block_num: BlockNum, time: u32, events: &[CheckedEvent]) {
        self.touched.clear();
        self.served.clear();
        if !self.topics.is_empty() {
            for (i, event) in events.iter().enumerate() {
                match &event.audience {
                    Audience::Readers(accounts) => {
                        for account in accounts {
                            // The empty account stands for public in a
                            // topic: an event that names it is not thereby
                            // public.
                            if *account != 0 {
                                self.matches(
                                    (event.service, *account),
                                    event.r#type,
                                    i as u32,
                                    block_num,
                                );
                            }
                        }
                    }
                    Audience::Public => {
                        self.matches((event.service, 0), event.r#type, i as u32, block_num)
                    }
                    Audience::Nobody => {}
                }
            }
        }
        let served = std::mem::take(&mut self.touched);
        for index in &served {
            // (`None`: removed with its sink, a moment ago)
            let Some(sub) = self.subs[*index as usize].as_mut() else {
                continue;
            };
            let picked = std::mem::take(&mut sub.picked);
            let (key, number) = (sub.key, sub.sub);
            // (its sign-in ends with the block in progress)
            if self.held.contains(&key) {
                continue;
            }
            let alive = self
                .sinks
                .get(&key)
                .is_some_and(|entry| entry.sink.ui_alive());
            if !alive {
                self.remove_subscriptions(key);
                self.count();
                continue;
            }
            let data = events_of_block_message(
                block_num,
                number,
                time,
                picked.iter().map(|i| events[*i as usize].body.as_slice()),
            );
            if self.send(key, data) {
                self.served.push(key);
            }
        }
        self.touched = served;
    }

    /// C++ `UiEventDispatcher::reset`: tells every subscriber that events
    /// were lost; its subscriptions continue with the blocks after `after`.
    fn reset(&mut self, after: BlockNum) {
        let keys: Vec<u64> = self.sinks.keys().copied().collect();
        self.reset_these(keys, after);
    }

    fn reset_these(&mut self, keys: impl IntoIterator<Item = u64>, after: BlockNum) {
        for key in keys {
            if self.send(
                key,
                message(EventSocketMessage::EventsReset(EventsReset {
                    block: after,
                })),
            ) {
                self.counters.resets.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// The block in progress will not be the head as it was sent (C++
    /// `blockAbandoned`): exactly the sockets that were sent part of it are
    /// told to read again, once, and their subscriptions continue with the
    /// blocks after the one before it.
    fn take_back_open(&mut self) {
        let Some(open) = self.open.take() else {
            return;
        };
        // (what was to end a sign-in did not happen)
        self.held.clear();
        self.counters.abandoned.fetch_add(1, Ordering::Relaxed);
        let mut keys: Vec<u64> = open.sent_to.into_iter().collect();
        keys.sort_unstable();
        self.reset_these(keys, open.block_num.wrapping_sub(1));
    }

    /// Over the budget, the connections that have the most waiting from
    /// before go, before more is handed out.
    fn check_lag(&mut self, handed_off: Instant, now: Instant) {
        let budget =
            Duration::from_millis(u64::from(self.limits.lag_budget_ms.load(Ordering::Relaxed)));
        if now.saturating_duration_since(handed_off) >= budget {
            self.counters.overloaded.store(true, Ordering::Relaxed);
            self.shed();
        } else {
            self.counters.overloaded.store(false, Ordering::Relaxed);
        }
    }

    /// A transaction was applied in the block being built or executed
    /// (C++: `published` stored after a transaction): its events go out
    /// now, one `EventsOfBlock` per subscription that is sent any, with the
    /// block's number. Nothing says that the block is not the head yet;
    /// what corrects a block that never becomes the head is `EventsReset`.
    ///
    /// `lost`: something before it was dropped by the executing thread.
    pub fn transaction(&mut self, transaction: TransactionEvents, lost: bool, now: Instant) {
        self.counters.transactions.fetch_add(1, Ordering::Relaxed);
        self.wall = (self.clock)();
        if lost {
            self.lose();
        }
        if self.lossy {
            return;
        }
        let block_num = transaction.block_num;
        // Not the next transaction of the block in progress: that block was
        // given up without a word (another block of the same number is
        // built, or the node went on to another block).
        if self
            .open
            .as_ref()
            .is_some_and(|open| open.block_num != block_num || transaction.tx_index <= open.last_tx)
        {
            self.take_back_open();
        }
        if self.open.is_none() {
            if self.have_last && block_num <= self.last_num {
                // A block at or below the last one delivered is executed:
                // the chain goes another way from below it. Everyone reads
                // again, before the first frame of what replaces it.
                self.recent.clear();
                self.branch_taken(block_num);
                self.reset(block_num.wrapping_sub(1));
                self.have_last = false;
                self.last_num = block_num.wrapping_sub(1);
            }
            self.open = Some(OpenBlock {
                block_num,
                time: transaction.block_time,
                last_tx: transaction.tx_index,
                raw: 0,
                events: Vec::new(),
                sent_to: HashSet::new(),
            });
        }
        self.check_lag(transaction.handed_off, now);
        let events: Vec<CheckedEvent> = transaction
            .events
            .iter()
            .filter_map(|e| check_event(e.service, e.kind, &e.event))
            .collect();
        self.counters
            .events
            .fetch_add(events.len() as u64, Ordering::Relaxed);
        // A sign-in that this transaction ends is ended when its block is
        // the head (`block`). Until then its socket is sent nothing more
        // of the block: not this transaction's events either.
        let ending = self.sign_ins_ending(block_num, &events);
        self.held.extend(ending);
        self.deliver(block_num, transaction.block_time, &events);
        if let Some(open) = &mut self.open {
            open.last_tx = transaction.tx_index;
            open.raw += transaction.events.len();
            open.events.extend(events);
            open.sent_to.extend(self.served.iter().copied());
        }
    }

    /// The executing thread says that block `block_num`, some of whose
    /// transactions it published, will not be the head.
    pub fn abandoned(&mut self, block_num: BlockNum) {
        if self
            .open
            .as_ref()
            .is_some_and(|open| open.block_num == block_num)
        {
            self.take_back_open();
        }
    }

    /// Something was dropped on the way here. What was sent of the block in
    /// progress cannot be completed: nothing more of it is sent, and
    /// everyone is told to read again at the next block that is the head.
    fn lose(&mut self) {
        self.open = None;
        self.held.clear();
        self.lossy = true;
    }

    /// C++ `UiEventDispatcher::prune`: forgets the sinks that are gone (one
    /// may go without having said so).
    pub fn prune(&mut self) {
        let gone: Vec<u64> = self
            .sinks
            .iter()
            .filter(|(_, entry)| !entry.sink.ui_alive())
            .map(|(key, _)| *key)
            .collect();
        for key in gone {
            self.remove_subscriptions(key);
        }
        self.count();
    }

    /// C++ `UiEventDispatcher::shed`: overload: ends, as too slow, the
    /// hundredth (at least one) of the sinks that have something waiting,
    /// the ones with the most first. A sink with nothing waiting is never
    /// ended: that would not help.
    fn shed(&mut self) -> usize {
        let mut behind: Vec<(usize, u64)> = self
            .sinks
            .iter()
            .filter_map(|(key, entry)| {
                let backlog = entry.sink.ui_backlog();
                (backlog != 0).then_some((backlog, *key))
            })
            .collect();
        if behind.is_empty() {
            return 0;
        }
        let n = behind.len().min((self.sinks.len() / 100).max(1));
        behind.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        for (_, key) in behind.iter().take(n) {
            self.end(*key, "shed");
        }
        n
    }

    fn forget_expired(&mut self, now: Instant) {
        while self.recent.front().is_some_and(|b| now >= b.expires) {
            self.recent.pop_front();
        }
    }

    /// A block became the head (C++ `blockEnded` after its parts).
    /// `handed_off`: when the chain thread gave it; `lost`: blocks before
    /// it were dropped because this thread was too far behind.
    pub fn block(&mut self, block: PublishedBlock, handed_off: Instant, lost: bool, now: Instant) {
        self.counters.published.fetch_add(1, Ordering::Relaxed);
        self.wall = (self.clock)();
        if lost {
            self.lose();
        }
        if self.lossy {
            // Part of what went before reached nobody: everyone reads
            // again, now that this block is in what they read
            self.lossy = false;
            self.open = None;
            self.held.clear();
            self.recent.clear();
            // The block itself is whole, whatever was lost of its
            // transactions' deliveries. (A block that was dropped on the
            // way here is missed by the outbox itself: the next one is not
            // built on the last one it has; and a sign-in that a dropped
            // block ended is ended when its socket next asks something.)
            let events: Vec<CheckedEvent> = if self.outbox.is_some() || !self.ends.is_empty() {
                block
                    .events
                    .iter()
                    .filter_map(|e| check_event(e.service, e.kind, &e.event))
                    .collect()
            } else {
                Vec::new()
            };
            for key in self.sign_ins_ending(block.block_num, &events) {
                self.sign_in_ended(key, "the account's sign-in number moved");
            }
            self.reset(block.block_num);
            if let Some(outbox) = &mut self.outbox {
                outbox.block(
                    block.block_num,
                    block.block_id,
                    block.previous,
                    block.time_us,
                    marked_events(&events),
                );
            }
        } else {
            let forked = self.have_last && block.previous != self.last_id;
            // The block whose transactions were delivered as they were
            // applied: this is it if it is that number (a block of that
            // number that is not it was said to be abandoned before this:
            // `ui_event_stream::StreamedBlock`). What was handed over is
            // the beginning of its events; what is left to send is the
            // rest (events of transactions applied while nobody was
            // subscribed) and the block's own event. Anything else that
            // was in progress is taken back.
            let mut streamed: Option<OpenBlock> = None;
            if let Some(open) = self.open.take() {
                if !forked && open.block_num == block.block_num && open.raw <= block.events.len() {
                    streamed = Some(open);
                } else if forked {
                    // (everyone is told below)
                    self.counters.abandoned.fetch_add(1, Ordering::Relaxed);
                } else {
                    self.open = Some(open);
                    self.take_back_open();
                }
            }
            if forked {
                // What is kept is of another fork. Its subscribers read
                // again, and are then given this block whole.
                self.recent.clear();
                self.branch_taken(block.block_num);
                self.reset(block.block_num.wrapping_sub(1));
            }
            // How far behind the chain thread this thread is.
            self.check_lag(handed_off, now);
            let (mut events, sent) = match streamed {
                Some(mut open) => {
                    let sent = open.events.len();
                    open.events.extend(
                        block.events[open.raw..]
                            .iter()
                            .filter_map(|e| check_event(e.service, e.kind, &e.event)),
                    );
                    (open.events, sent)
                }
                None => {
                    let events: Vec<CheckedEvent> = block
                        .events
                        .iter()
                        .filter_map(|e| check_event(e.service, e.kind, &e.event))
                        .collect();
                    (events, 0)
                }
            };
            events.push(block_event(&block));
            self.counters
                .events
                .fetch_add((events.len() - sent) as u64, Ordering::Relaxed);
            // The sign-ins the block ends, whichever of its transactions
            // did it, before anything more of the block is sent
            for key in self.sign_ins_ending(block.block_num, &events) {
                self.sign_in_ended(key, "the account's sign-in number moved");
            }
            self.held.clear();
            self.deliver(block.block_num, block.time(), &events[sent..]);
            if let Some(outbox) = &mut self.outbox {
                outbox.block(
                    block.block_num,
                    block.block_id,
                    block.previous,
                    block.time_us,
                    marked_events(&events),
                );
            }
            self.recent.push_back(RecentBlock {
                block_num: block.block_num,
                time: block.time(),
                expires: now + self.lifetime,
                events,
            });
        }
        self.have_last = true;
        self.last_num = block.block_num;
        self.last_id = block.block_id;
        self.forget_expired(now);
        // Once a block: the sinks that went without saying so are not
        // counted
        self.prune();
    }

    /// C++ `UiEventHub::headIs`: the head is this block, and its events
    /// (if it was not the last block published) were not seen:
    /// subscribers are told to read their state again.
    pub fn head_is(&mut self, block_num: BlockNum, block_id: Checksum256) {
        if self.have_last && self.last_id == block_id {
            return;
        }
        self.wall = (self.clock)();
        self.have_last = true;
        self.last_num = block_num;
        self.last_id = block_id;
        self.recent.clear();
        self.held.clear();
        if let Some(outbox) = &mut self.outbox {
            outbox.head_is(block_num, block_id);
        }
        // (whoever was sent part of a block in progress is among everyone)
        if self.open.take().is_some() {
            self.counters.abandoned.fetch_add(1, Ordering::Relaxed);
        }
        self.reset(block_num);
    }
}

/// Whether a filter is to be sent this event (C++ `wants`).
fn wants(filter: &UiEventFilter, event: &CheckedEvent) -> bool {
    if filter.service.value != event.service || !event_matches(event.r#type, filter.mask) {
        return false;
    }
    match &event.audience {
        Audience::Readers(accounts) => {
            filter.user.value != 0 && accounts.contains(&filter.user.value)
        }
        Audience::Public => true,
        Audience::Nobody => false,
    }
}

fn message(message: EventSocketMessage) -> Vec<u8> {
    psio::to_pssz(&message)
}

// ---------------------------------------------------------------------------
// The hub
// ---------------------------------------------------------------------------

/// The node's UI events (C++ `UiEventHub`): the chain thread's end, and
/// the dispatch thread. The channel between them, what the chain thread
/// may do with it and the thread's loop are `ui_event_stream.rs`.
///
/// A hub that was not started keeps nothing.
pub struct UiEventHub {
    stream: ui_event_stream::Publisher,
    rx: Mutex<Option<mpsc::Receiver<ui_event_stream::Item>>>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    enabled: AtomicBool,
    /// Whether sockets may subscribe (the HTTP server says).
    pub serve_sockets: AtomicBool,
    pub limits: Arc<EventLimits>,
    pub counters: Arc<Counters>,
}

impl UiEventHub {
    pub fn new(limits: EventLimits) -> Arc<UiEventHub> {
        let (stream, rx) = ui_event_stream::channel();
        Arc::new(UiEventHub {
            stream,
            rx: Mutex::new(Some(rx)),
            thread: Mutex::new(None),
            enabled: AtomicBool::new(false),
            serve_sockets: AtomicBool::new(false),
            limits: Arc::new(limits),
            counters: Arc::new(Counters::default()),
        })
    }

    /// Events are kept and delivered from now on, by a thread of the
    /// hub's own.
    pub fn start(&self) {
        let Some(rx) = self.rx.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        let dispatcher = Dispatcher::new(self.limits.clone(), self.counters.clone());
        let progress = self.stream.taken.clone();
        let thread = std::thread::Builder::new()
            .name("ui-events".into())
            .spawn(move || ui_event_stream::run(rx, dispatcher, progress))
            .expect("the ui-events thread");
        *self.thread.lock().unwrap_or_else(|e| e.into_inner()) = Some(thread);
        self.enabled.store(true, Ordering::SeqCst);
    }

    /// No more are kept. The dispatch thread has ended when this returns.
    pub fn stop(&self) {
        self.enabled.store(false, Ordering::SeqCst);
        let thread = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(thread) = thread {
            self.stream.stop();
            let _ = thread.join();
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// When subscribers are sent a transaction's events (set before the
    /// node executes anything).
    pub fn set_delivery(&self, delivery: Delivery) {
        self.stream.set_delivery(delivery);
    }
    pub fn delivery(&self) -> Delivery {
        self.stream.delivery()
    }
    /// Whether the executing thread is to publish each transaction.
    pub fn per_transaction(&self) -> bool {
        self.enabled() && self.stream.delivery() == Delivery::PerTransaction
    }
    /// What the executing thread's end counted, and how far the dispatch
    /// thread is.
    pub fn stream(&self) -> &ui_event_stream::Publisher {
        &self.stream
    }

    // ---- chain thread ----

    /// A transaction was applied in the block being built or executed, and
    /// these are the block's events that were not handed over yet. With
    /// nobody subscribed: one check, nothing else, `false` (the caller
    /// offers them again with the next transaction's). Otherwise one copy
    /// and one push onto the channel; never waits.
    pub fn publish_transaction(
        &self,
        block_num: BlockNum,
        block_time: u32,
        tx_index: u32,
        tx_id: Checksum256,
        events: &[EmittedEvent],
    ) -> bool {
        self.per_transaction()
            && self
                .stream
                .publish_if_wanted(block_num, block_time, tx_index, tx_id, events)
    }

    /// A block some of whose transactions were published will not be the
    /// head as it was.
    pub fn abandon(&self, block_num: BlockNum) {
        if self.per_transaction() {
            self.stream.abandon(block_num);
        }
    }

    /// The block is finished and is the head. Never waits: a block that
    /// the dispatch thread has no room for is dropped, and the subscribers
    /// are told to read again when the next one is taken.
    pub fn publish(&self, block: PublishedBlock) {
        if self.enabled() {
            self.stream.block(block);
        }
    }

    /// The head is this block, however it got there, and its events were
    /// not seen.
    pub fn head_changed(&self, block_num: BlockNum, block_id: Checksum256) {
        if self.enabled() {
            self.stream.head_is(block_num, block_id);
        }
    }

    /// The fork database's commit point moved to this block: it and every
    /// block it is built on are irreversible. With the hand-off of marked
    /// events off: one check, nothing else.
    pub fn committed(&self, block_num: BlockNum, block_id: Checksum256) {
        if self.enabled() {
            self.stream.committed(block_num, block_id);
        }
    }

    // ---- the thread that runs x-notify ----

    /// Turns the hand-off of marked events on (they go to `outlet`, a
    /// block at a time, once their block is irreversible) or off. Off is
    /// how a hub starts: nothing is kept aside and nothing is called until
    /// this says otherwise.
    pub fn set_marked_outlet(&self, outlet: Option<Arc<dyn MarkedOutlet>>) {
        if self.enabled() {
            self.stream.set_outlet(outlet);
        }
    }

    /// Whether the hand-off of marked events is on.
    pub fn marked_outlet_on(&self) -> bool {
        self.stream.outlet_on()
    }

    // ---- any thread ----

    /// `false`: refused, too many subscriptions wait for the dispatch
    /// thread (`ui_event_stream::MAX_SUBSCRIPTIONS_WAITING`).
    pub fn subscribe(&self, sink: Arc<dyn UiEventSink>, subscription: UiSubscription) -> bool {
        !self.enabled() || self.stream.subscribe(sink, subscription)
    }

    /// The sink is going away.
    pub fn unsubscribe(&self, key: u64) {
        if self.enabled() {
            self.stream.unsubscribe(key);
        }
    }

    /// How many sinks are subscribed now
    pub fn subscribers(&self) -> u32 {
        self.counters.subscribers.load(Ordering::Relaxed)
    }

    /// Returns when the dispatch thread has done everything asked of it so
    /// far (a test, before it looks at what its sinks were given).
    pub fn drain(&self) {
        if self.enabled() {
            self.stream.drain();
        }
    }
}

impl Drop for UiEventHub {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    //! The cases of `libraries/psibase/native/tests/UiEventsTests.cpp` that
    //! are about what a subscriber is sent (the ring's own cases have
    //! nothing to test here: there is no ring).
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn account(name: &str) -> AccountNumber {
        name.parse().unwrap()
    }

    /// A sink that keeps what it is given.
    #[derive(Default)]
    struct Capture {
        key: u64,
        messages: Mutex<Vec<Vec<u8>>>,
        closed: Mutex<Option<(u16, &'static str, bool)>>,
        dead: AtomicBool,
        /// It takes no message (its queue is full)
        full: AtomicBool,
        backlog: AtomicUsize,
    }
    impl UiEventSink for Capture {
        fn ui_key(&self) -> u64 {
            self.key
        }
        fn ui_message(&self, data: Vec<u8>) -> bool {
            if self.full.load(Ordering::SeqCst) {
                return false;
            }
            self.messages.lock().unwrap().push(data);
            true
        }
        fn ui_backlog(&self) -> usize {
            self.backlog.load(Ordering::SeqCst)
        }
        fn ui_close(&self, code: u16, reason: &'static str, drop_pending: bool) {
            *self.closed.lock().unwrap() = Some((code, reason, drop_pending));
        }
        fn ui_alive(&self) -> bool {
            !self.dead.load(Ordering::SeqCst)
        }
    }
    fn sink(key: u64) -> Arc<Capture> {
        Arc::new(Capture {
            key,
            ..Default::default()
        })
    }
    impl Capture {
        fn take(&self) -> Vec<EventSocketMessage> {
            std::mem::take(&mut *self.messages.lock().unwrap())
                .iter()
                .map(|m| {
                    assert!(psio::validate_pssz::<EventSocketMessage>(m).is_ok());
                    psio::from_pssz::<EventSocketMessage>(m).unwrap()
                })
                .collect()
        }
        /// (block, sub, [(service, type, data)]) of each `EventsOfBlock`
        fn events(&self) -> Vec<(u32, u32, Vec<(String, u64, String)>)> {
            self.take()
                .into_iter()
                .filter_map(|m| match m {
                    EventSocketMessage::EventsOfBlock(e) => Some((
                        e.block,
                        e.sub,
                        e.events
                            .iter()
                            .map(|b| {
                                let b = b.decode().unwrap();
                                (
                                    b.service.to_string(),
                                    b.r#type,
                                    String::from_utf8_lossy(&b.data).into_owned(),
                                )
                            })
                            .collect(),
                    )),
                    _ => None,
                })
                .collect()
        }
        fn closed(&self) -> Option<(u16, &'static str, bool)> {
            *self.closed.lock().unwrap()
        }
    }

    /// What a service packs: an event to `readers`, or to the key `key`.
    fn packed(
        claimed: &str,
        bit: u64,
        data: &str,
        readers: Option<&[&str]>,
        key: [u8; 32],
    ) -> Vec<u8> {
        let audience = match readers {
            Some(readers) => EventAudience::EventReaders(EventReaders {
                accounts: readers
                    .iter()
                    .map(|r| {
                        if r.is_empty() {
                            AccountNumber::default()
                        } else {
                            account(r)
                        }
                    })
                    .collect(),
            }),
            None => EventAudience::EventKey(EventKey { key }),
        };
        let body = UiEventBody {
            service: if claimed.is_empty() {
                AccountNumber::default()
            } else {
                account(claimed)
            },
            r#type: bit,
            data: data.as_bytes().to_vec(),
        };
        psio::to_pssz(&UiEvent {
            audience,
            body: psio::pssz::Nested::new(&body).unwrap(),
        })
    }
    fn public(bit: u64, data: &str) -> Vec<u8> {
        packed("", bit, data, None, [0; 32])
    }
    fn emitted(service: &str, kind: u32, event: Vec<u8>) -> EmittedEvent {
        EmittedEvent {
            service: account(service),
            kind,
            event,
        }
    }
    fn id(n: u32) -> Checksum256 {
        let mut bytes = [0u8; 32];
        bytes[..4].copy_from_slice(&n.to_be_bytes());
        Checksum256::from(bytes)
    }
    /// Block `n` of the chain whose block `k` has the id `id(k)`.
    fn block(n: u32, events: Vec<EmittedEvent>) -> PublishedBlock {
        PublishedBlock {
            block_num: n,
            block_id: id(n),
            previous: id(n - 1),
            time_us: 1_000_000 * i64::from(n),
            producer: account("prod"),
            commit_num: n - 1,
            events,
        }
    }
    fn dispatcher() -> Dispatcher {
        Dispatcher::new(
            Arc::new(EventLimits::default()),
            Arc::new(Counters::default()),
        )
    }
    fn filter(service: &str, mask: u64, user: &str, sub: u32, from: u32) -> UiEventFilter {
        UiEventFilter {
            service: account(service),
            mask,
            user: if user.is_empty() {
                AccountNumber::default()
            } else {
                account(user)
            },
            sub,
            from,
        }
    }
    fn subscription(filters: Vec<UiEventFilter>) -> UiSubscription {
        UiSubscription { filters }
    }
    const UI: u64 = 1 << 56;
    const HISTORY: u64 = 1 << 57;
    /// Everything of a service but the node's block event
    const ALL: u64 = !BLOCK_EVENT_BIT;

    fn give(d: &mut Dispatcher, block: PublishedBlock) {
        let now = Instant::now();
        d.block(block, now, false, now);
    }

    #[test]
    fn the_bytes_of_the_messages() {
        // "the bytes of a UiEventBody"
        let body = psio::to_pssz(&UiEventBody {
            service: account("tokens"),
            r#type: 4,
            data: b"hello".to_vec(),
        });
        assert_eq!(body.len(), 2 + 8 + 8 + 2 + 5);
        assert_eq!(&body[0..2], &18u16.to_le_bytes());
        assert_eq!(&body[2..10], &account("tokens").value.to_le_bytes());
        assert_eq!(&body[10..18], &4u64.to_le_bytes());
        assert_eq!(&body[18..20], &18u16.to_le_bytes());
        assert_eq!(&body[20..], b"hello");
        // The whole event: two 2-byte offsets, the audience, the body
        let event = packed("", 4, "hello", Some(&["alice", "bob"]), [0; 32]);
        assert_eq!(event.len(), 2 + 2 + 2 + 1 + 2 + 2 + 2 * 8 + body.len());
        assert_eq!(public(4, "hello").len(), 2 + 2 + 2 + 1 + 32 + body.len());
        // What the service SDK packs is the same bytes
        assert_eq!(
            psibase::pack_history_event(Some(&[account("alice"), account("bob")]), 4, b"hello"),
            event
        );
        // The largest there is
        let largest = psio::to_pssz(&UiEvent {
            audience: EventAudience::EventReaders(EventReaders {
                accounts: vec![account("alice"); 64],
            }),
            body: psio::pssz::Nested::new(&UiEventBody {
                service: account("tokens"),
                r#type: 1,
                data: vec![0; 2048],
            })
            .unwrap(),
        });
        assert_eq!(largest.len(), crate::native_functions::MAX_UI_EVENT_SIZE);

        // "the small ones are what they look like": which message, the
        // size of its fixed part, the fields
        assert_eq!(
            message(EventSocketMessage::EventsSubscribed(EventsSubscribed {
                block: 7
            })),
            [0, 4, 7, 0, 0, 0]
        );
        assert_eq!(
            message(EventSocketMessage::EventsGap(EventsGap {
                sub: 3,
                oldest: 9
            })),
            [4, 8, 3, 0, 0, 0, 9, 0, 0, 0]
        );
        assert_eq!(
            message(EventSocketMessage::EventsReset(EventsReset {
                block: 0x01020304
            })),
            [2, 4, 4, 3, 2, 1]
        );
    }

    /// The messages of `doc/consensus/vectors/events-of-block.json`.
    fn vector_messages() -> Vec<Vec<u8>> {
        let vectors: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../doc/consensus/vectors/events-of-block.json"
        ))
        .unwrap();
        vectors["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|message| {
                let hex = message["hex"].as_str().unwrap();
                (0..hex.len() / 2)
                    .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn the_events_message_is_the_packed_events_of_block_written_without_building_it() {
        let mut d = dispatcher();
        let s = sink(1);
        d.subscribe(
            s.clone(),
            subscription(vec![filter("tokens", ALL, "", 17, 0)]),
            Instant::now(),
        );
        s.take();
        // (the block, the subscription, the time and the events of the
        // first message of doc/consensus/vectors/events-of-block.json)
        let mut published = block(
            1234,
            vec![
                emitted("tokens", 0, public(1, "first")),
                emitted("symbol", 0, public(1, "not this service")),
                emitted("tokens", 1, public(2, "")),
                emitted("tokens", 0, public(4, &"z".repeat(300))),
            ],
        );
        published.time_us = 1_766_102_400 * 1_000_000;
        give(&mut d, published);
        let messages = std::mem::take(&mut *s.messages.lock().unwrap());
        assert_eq!(messages.len(), 1);
        // The same thing built as a value and packed by psio
        let expected = EventsOfBlock {
            block: 1234,
            sub: 17,
            events: [
                (UI, 1u64, "first".to_string()),
                (HISTORY, 2, String::new()),
                (UI, 4, "z".repeat(300)),
            ]
            .into_iter()
            .map(|(kind, bit, data)| {
                psio::pssz::Nested::new(&UiEventBody {
                    service: account("tokens"),
                    r#type: bit | kind,
                    data: data.into_bytes(),
                })
                .unwrap()
            })
            .collect(),
            time: 1_766_102_400,
        };
        assert_eq!(
            messages[0],
            psio::to_pssz(&EventSocketMessage::EventsOfBlock(expected))
        );
        // And both are the bytes every node and every host has: the shared
        // vector, written out by hand from the layout
        let vectors = vector_messages();
        assert_eq!(vectors.len(), 2);
        assert_eq!(messages[0], vectors[0]);
        assert_eq!(
            events_of_block_message(5, 6, 7, std::iter::empty()),
            vectors[1]
        );
        // No events at all is a message too
        assert_eq!(
            events_of_block_message(5, 6, 7, std::iter::empty()),
            psio::to_pssz(&EventSocketMessage::EventsOfBlock(EventsOfBlock {
                block: 5,
                sub: 6,
                events: vec![],
                time: 7,
            }))
        );
    }

    #[test]
    fn the_caller_is_the_service_whatever_the_event_claims() {
        let mut d = dispatcher();
        let s = sink(1);
        d.subscribe(
            s.clone(),
            subscription(vec![
                filter("tokens", ALL, "", 0, 0),
                filter("symbol", ALL, "", 0, 0),
            ]),
            Instant::now(),
        );
        // tokens emits an event that says it is from symbol, with kind
        // bits of its own choosing
        give(
            &mut d,
            block(
                2,
                vec![emitted(
                    "tokens",
                    1,
                    packed("symbol", 8 | UI | (1 << 60), "x", None, [0; 32]),
                )],
            ),
        );
        assert_eq!(
            s.events(),
            vec![(
                2,
                0,
                vec![("tokens".to_string(), 8 | HISTORY, "x".to_string())]
            )]
        );
    }

    #[test]
    fn who_may_see_an_event() {
        let mut d = dispatcher();
        let (alice, bob, nobody, other) = (sink(1), sink(2), sink(3), sink(4));
        let now = Instant::now();
        d.subscribe(
            alice.clone(),
            subscription(vec![filter("tokens", ALL, "alice", 0, 0)]),
            now,
        );
        d.subscribe(
            bob.clone(),
            subscription(vec![filter("tokens", ALL, "bob", 0, 0)]),
            now,
        );
        d.subscribe(
            nobody.clone(),
            subscription(vec![filter("tokens", ALL, "", 0, 0)]),
            now,
        );
        // "a socket is signed in per service": alice for symbol only
        d.subscribe(
            other.clone(),
            subscription(vec![
                filter("tokens", ALL, "", 0, 0),
                filter("symbol", ALL, "alice", 0, 0),
            ]),
            now,
        );
        let mut group = [0u8; 32];
        group[5] = 1;
        give(
            &mut d,
            block(
                2,
                vec![
                    emitted(
                        "tokens",
                        0,
                        packed("", 1, "to alice", Some(&["alice"]), [0; 32]),
                    ),
                    emitted(
                        "tokens",
                        0,
                        packed(
                            "",
                            1,
                            "to both, alice twice",
                            Some(&["alice", "bob", "alice"]),
                            [0; 32],
                        ),
                    ),
                    emitted("tokens", 0, public(1, "public")),
                    // No readers: nobody, which is the default
                    emitted("tokens", 0, packed("", 1, "to nobody", Some(&[]), [0; 32])),
                    // The empty account names nobody; it does not make the
                    // event public
                    emitted(
                        "tokens",
                        0,
                        packed("", 1, "to the empty account", Some(&[""]), [0; 32]),
                    ),
                    // "a key that is not zero names a group, sent to
                    // nobody for now"
                    emitted("tokens", 0, packed("", 1, "to a group", None, group)),
                    emitted(
                        "symbol",
                        0,
                        packed("", 1, "symbol to alice", Some(&["alice"]), [0; 32]),
                    ),
                ],
            ),
        );
        let data = |s: &Capture| -> Vec<String> {
            s.events()
                .into_iter()
                .flat_map(|(_, _, e)| e.into_iter().map(|e| e.2))
                .collect()
        };
        assert_eq!(data(&alice), ["to alice", "to both, alice twice", "public"]);
        assert_eq!(data(&bob), ["to both, alice twice", "public"]);
        assert_eq!(data(&nobody), ["public"]);
        assert_eq!(data(&other), ["public", "symbol to alice"]);
    }

    #[test]
    fn type_masks() {
        let mut d = dispatcher();
        let (ui_only, history_only, bit2, none) = (sink(1), sink(2), sink(3), sink(4));
        let now = Instant::now();
        d.subscribe(
            ui_only.clone(),
            subscription(vec![filter("tokens", UI | EVENT_TYPE_BITS, "", 0, 0)]),
            now,
        );
        d.subscribe(
            history_only.clone(),
            subscription(vec![filter("tokens", HISTORY | EVENT_TYPE_BITS, "", 0, 0)]),
            now,
        );
        d.subscribe(
            bit2.clone(),
            subscription(vec![filter("tokens", UI | HISTORY | 2, "", 0, 0)]),
            now,
        );
        // A mask of nothing matches nothing (and is still a subscription)
        d.subscribe(
            none.clone(),
            subscription(vec![filter("tokens", 0, "", 0, 0)]),
            now,
        );
        give(
            &mut d,
            block(
                2,
                vec![
                    emitted("tokens", 0, public(1, "ui 1")),
                    emitted("tokens", 1, public(1, "history 1")),
                    emitted("tokens", 0, public(2, "ui 2")),
                    emitted("tokens", 1, public(2, "history 2")),
                ],
            ),
        );
        let data = |s: &Capture| -> Vec<String> {
            s.events()
                .into_iter()
                .flat_map(|(_, _, e)| e.into_iter().map(|e| e.2))
                .collect()
        };
        // (the block event is a UI event of transact, not of tokens)
        assert_eq!(data(&ui_only), ["ui 1", "ui 2"]);
        assert_eq!(data(&history_only), ["history 1", "history 2"]);
        assert_eq!(data(&bit2), ["ui 2", "history 2"]);
        assert!(data(&none).is_empty());
        assert!(event_matches(UI | 4, UI | 4));
        assert!(!event_matches(UI | 4, HISTORY | 4));
        assert!(!event_matches(UI | 4, UI | 2));
        // The kind is tested on the kinds there are: a mask cannot select
        // by a bit of the mark, and a marked event matches as its kind.
        let marked = UI | EVENT_NOTIFY_BIT | (4 << EVENT_SOON_SHIFT) | 4;
        assert!(event_matches(marked, UI | 4));
        assert!(event_matches(marked, EVENT_KIND_BITS | 4));
        assert!(!event_matches(marked, HISTORY | 4));
        assert!(!event_matches(marked, EVENT_NOTIFY_BIT | 4));
        assert!(!event_matches(
            marked,
            EVENT_SOON_BITS | EVENT_SPARE_BIT | 4
        ));
        assert!(!event_matches(marked, EVENT_MARK_BITS | EVENT_TYPE_BITS));
    }

    /// The notify mark (gofractally/psibase#2853). The same events, with the
    /// same types expected, are in the C++ node's test ("the notify mark is
    /// kept only on a UI event with named readers", `UiEventsTests.cpp`):
    /// the two nodes are held to one answer.
    #[test]
    fn the_notify_mark_is_kept_only_on_a_ui_event_with_named_readers() {
        let caller = account("tokens");
        let soon = |step: u64| step << EVENT_SOON_SHIFT;
        let to_alice = |bits: u64| packed("", bits, "x", Some(&["alice"]), [0; 32]);
        let type_of = |kind: u32, event: &[u8]| check_event(caller, kind, event).unwrap().r#type;
        let mut group = [0u8; 32];
        group[5] = 1;

        // 1. On a PUBLIC UI event: dropped.
        assert_eq!(
            type_of(0, &public(1 | EVENT_NOTIFY_BIT | soon(4), "x")),
            1 | UI
        );
        // ... and on an event for a key, and on a history event with
        // named readers.
        assert_eq!(
            type_of(
                0,
                &packed("", 1 | EVENT_NOTIFY_BIT | soon(4), "x", None, group)
            ),
            1 | UI
        );
        assert_eq!(
            type_of(1, &to_alice(1 | EVENT_NOTIFY_BIT | soon(4))),
            1 | HISTORY
        );
        // 2. On a UI event with named readers: kept, with its how-soon
        // bits, every step.
        for step in 0..16u64 {
            assert_eq!(
                type_of(0, &to_alice(2 | EVENT_NOTIFY_BIT | soon(step))),
                2 | UI | EVENT_NOTIFY_BIT | soon(step),
                "step {step}"
            );
        }
        // 3. The how-soon bits without the notify bit: dropped.
        assert_eq!(type_of(0, &to_alice(4 | soon(15))), 4 | UI);
        // 4. The spare bit: dropped, with the notify bit and without.
        assert_eq!(type_of(0, &to_alice(8 | EVENT_SPARE_BIT)), 8 | UI);
        assert_eq!(
            type_of(
                0,
                &to_alice(8 | EVENT_SPARE_BIT | EVENT_NOTIFY_BIT | soon(6))
            ),
            8 | UI | EVENT_NOTIFY_BIT | soon(6)
        );
        // The kind bits a service writes are still not its to choose.
        assert_eq!(
            type_of(0, &to_alice(16 | HISTORY | EVENT_NOTIFY_BIT)),
            16 | UI | EVENT_NOTIFY_BIT
        );
        // An unmarked event is as it was.
        assert_eq!(type_of(0, &to_alice(32)), 32 | UI);

        // What a subscriber is sent: the mark in the type, to the readers
        // named and to nobody else; a filter is not changed by it.
        let mut d = dispatcher();
        let (alice, bob, by_mark) = (sink(1), sink(2), sink(3));
        let now = Instant::now();
        d.subscribe(
            alice.clone(),
            subscription(vec![filter("tokens", UI | EVENT_TYPE_BITS, "alice", 0, 0)]),
            now,
        );
        d.subscribe(
            bob.clone(),
            subscription(vec![filter("tokens", ALL, "bob", 0, 0)]),
            now,
        );
        // A mask of the mark's bits and no kind matches nothing.
        d.subscribe(
            by_mark.clone(),
            subscription(vec![filter(
                "tokens",
                EVENT_MARK_BITS | EVENT_SPARE_BIT | EVENT_TYPE_BITS,
                "alice",
                0,
                0,
            )]),
            now,
        );
        give(
            &mut d,
            block(
                2,
                vec![
                    emitted("tokens", 0, to_alice(1 | EVENT_NOTIFY_BIT | soon(4))),
                    emitted("tokens", 0, public(2 | EVENT_NOTIFY_BIT | soon(4), "p")),
                    emitted("tokens", 0, to_alice(4)),
                ],
            ),
        );
        assert_eq!(
            alice.events(),
            vec![(
                2,
                0,
                vec![
                    (
                        "tokens".to_string(),
                        1 | UI | EVENT_NOTIFY_BIT | soon(4),
                        "x".to_string()
                    ),
                    ("tokens".to_string(), 2 | UI, "p".to_string()),
                    ("tokens".to_string(), 4 | UI, "x".to_string()),
                ]
            )]
        );
        assert_eq!(
            bob.events(),
            vec![(2, 0, vec![("tokens".to_string(), 2 | UI, "p".to_string())])]
        );
        assert!(by_mark.events().is_empty());
    }

    #[test]
    fn malformed_events_are_sent_to_nobody() {
        let good = public(1, "good");
        let caller = account("tokens");
        assert!(check_event(caller, 0, &good).is_some());
        // Not a UiEvent
        assert!(check_event(caller, 0, b"").is_none());
        assert!(check_event(caller, 0, b"not an event at all").is_none());
        // Cut off inside the body's fixed part
        assert!(check_event(caller, 0, &good[..good.len() - 6]).is_none());
        // No type bit, two type bits, a bit among the kind's only
        for bits in [0u64, 0b11, 1 << 60] {
            assert!(
                check_event(caller, 0, &public(bits, "x")).is_none(),
                "{bits:#x}"
            );
        }
        // A kind there is not
        assert!(check_event(caller, 2, &good).is_none());
        // "an event over the bounds is sent to nobody": more data, more
        // readers than an event may have
        let too_long = psio::to_pssz(&UiEvent {
            audience: EventAudience::EventKey(EventKey { key: [0; 32] }),
            body: psio::pssz::Nested::unchecked(psio::to_pssz(&(
                account("tokens"),
                1u64,
                vec![0u8; 2049],
            ))),
        });
        assert!(check_event(caller, 0, &too_long).is_none());

        let mut d = dispatcher();
        let s = sink(1);
        d.subscribe(
            s.clone(),
            subscription(vec![filter("tokens", ALL, "", 0, 0)]),
            Instant::now(),
        );
        give(
            &mut d,
            block(
                2,
                vec![
                    emitted("tokens", 0, b"garbage".to_vec()),
                    emitted("tokens", 0, public(3, "two bits")),
                    emitted("tokens", 0, good),
                ],
            ),
        );
        assert_eq!(
            s.events(),
            vec![(
                2,
                0,
                vec![("tokens".to_string(), UI | 1, "good".to_string())]
            )]
        );
    }

    #[test]
    fn subscriptions_of_one_socket_and_the_block_event_last() {
        let mut d = dispatcher();
        let s = sink(1);
        d.subscribe(
            s.clone(),
            subscription(vec![
                // The block event, by itself, first in the list
                filter("transact", UI | BLOCK_EVENT_BIT, "", 1, 0),
                filter("tokens", ALL, "alice", 2, 0),
                filter("symbol", ALL, "alice", 2, 0),
                filter("tokens", UI | HISTORY | 1, "", 3, 0),
            ]),
            Instant::now(),
        );
        // One subscription was made without a starting block: it is told
        // where it starts, once
        assert!(matches!(
            s.take().as_slice(),
            [EventSocketMessage::EventsSubscribed(EventsSubscribed {
                block: 0
            })]
        ));
        give(
            &mut d,
            block(
                7,
                vec![
                    emitted("tokens", 0, public(1, "a")),
                    emitted("symbol", 0, packed("", 1, "b", Some(&["alice"]), [0; 32])),
                    emitted("tokens", 0, public(2, "c")),
                ],
            ),
        );
        let messages = s.events();
        // Each event under the subscription it is for; one under each of
        // two that match it; and the block event after everything else of
        // the block, so it marks the block complete
        assert_eq!(messages.len(), 3);
        let t = |s: &str, bit: u64, d: &str| (s.to_string(), UI | bit, d.to_string());
        assert_eq!(
            messages[0],
            (
                7,
                2,
                vec![
                    t("tokens", 1, "a"),
                    t("symbol", 1, "b"),
                    t("tokens", 2, "c")
                ]
            )
        );
        assert_eq!(messages[1], (7, 3, vec![t("tokens", 1, "a")]));
        assert_eq!(
            (messages[2].0, messages[2].1, messages[2].2.len()),
            (7, 1, 1)
        );
        assert_eq!(messages[2].2[0].0, "transact");
        assert_eq!(messages[2].2[0].1, UI | BLOCK_EVENT_BIT);
        // The block event says what the block is
        let raw = block_event(&block(7, vec![]));
        let body: UiEventBody = psio::from_pssz(&raw.body).unwrap();
        let event: BlockEvent = psio::from_pssz(&body.data).unwrap();
        assert_eq!(
            event,
            BlockEvent {
                blockNum: 7,
                time: 7_000_000,
                producer: account("prod"),
                commitNum: 6,
                blockId: id(7),
                previous: id(6)
            }
        );
        // A block that holds nothing else for it still has its block event
        give(&mut d, block(8, vec![]));
        let messages = s.events();
        assert_eq!(messages.len(), 1);
        assert_eq!((messages[0].0, messages[0].1), (8, 1));
    }

    #[test]
    fn unsubscribe_replace_dead_sinks_slow_sinks() {
        let mut d = dispatcher();
        let (a, b, c) = (sink(1), sink(2), sink(3));
        let now = Instant::now();
        let all = || subscription(vec![filter("tokens", ALL, "", 0, 0)]);
        d.subscribe(a.clone(), all(), now);
        d.subscribe(b.clone(), all(), now);
        d.subscribe(c.clone(), all(), now);
        assert_eq!(d.subscribers(), 3);
        // Replaced: the whole set each time
        d.subscribe(
            a.clone(),
            subscription(vec![filter("symbol", ALL, "", 0, 0)]),
            now,
        );
        give(
            &mut d,
            block(
                2,
                vec![
                    emitted("tokens", 0, public(1, "x")),
                    emitted("symbol", 0, public(1, "y")),
                ],
            ),
        );
        assert_eq!(a.events()[0].2[0].2, "y");
        assert_eq!(b.events()[0].2[0].2, "x");
        assert_eq!(c.events().len(), 1);
        // No filters: unsubscribed
        d.subscribe(a.clone(), subscription(vec![]), now);
        assert_eq!(d.subscribers(), 2);
        // A sink that went without saying so is forgotten, and not counted
        b.dead.store(true, Ordering::SeqCst);
        // A sink that cannot take its events is too slow: it is closed and
        // told why, what waits for it is dropped, and the others go on
        c.full.store(true, Ordering::SeqCst);
        let d2 = sink(4);
        d.subscribe(d2.clone(), all(), now);
        give(&mut d, block(3, vec![emitted("tokens", 0, public(1, "z"))]));
        assert!(a.events().is_empty());
        assert!(b.events().is_empty());
        assert_eq!(c.closed(), Some((CLOSE_POLICY, "too slow", true)));
        assert!(b.closed().is_none());
        assert_eq!(d2.events()[0].2[0].2, "z");
        assert_eq!(d.subscribers(), 1);
        assert!(!d.subscribed(3));
        // Nothing more is sent to the one that was ended
        c.full.store(false, Ordering::SeqCst);
        give(&mut d, block(4, vec![emitted("tokens", 0, public(1, "w"))]));
        assert!(c.events().is_empty());
        assert_eq!(d2.events().len(), 1);
        d.unsubscribe(4);
        assert_eq!(d.subscribers(), 0);
        give(&mut d, block(5, vec![emitted("tokens", 0, public(1, "v"))]));
        assert!(d2.events().is_empty());
    }

    #[test]
    fn a_subscription_starts_at_the_block_after_its_query() {
        let mut d = dispatcher();
        let t0 = Instant::now();
        // Blocks 10, 11, 12 go by with nobody subscribed: they are kept
        for n in 10..=12 {
            d.block(
                block(n, vec![emitted("tokens", 0, public(1, &format!("e{n}")))]),
                t0,
                false,
                t0,
            );
        }
        assert_eq!(d.recent_blocks(), 3);
        let s = sink(1);
        // A query answered at block 10: the subscription is sent 11 and 12
        // from what is kept, with no EventsSubscribed (its query said where
        // it starts)
        d.subscribe(
            s.clone(),
            subscription(vec![filter("tokens", ALL, "", 5, 11)]),
            t0,
        );
        let replayed = s.events();
        assert_eq!(
            replayed
                .iter()
                .map(|m| (m.0, m.1, m.2[0].2.clone()))
                .collect::<Vec<_>>(),
            vec![(11, 5, "e11".to_string()), (12, 5, "e12".to_string())]
        );
        // and then what follows
        d.block(
            block(13, vec![emitted("tokens", 0, public(1, "e13"))]),
            t0,
            false,
            t0,
        );
        assert_eq!(s.events()[0].0, 13);
        // The same subscription named again (the set is replaced when
        // another is added) goes on and is not given those blocks again;
        // the new one, answered at the head, is sent nothing yet
        d.subscribe(
            s.clone(),
            subscription(vec![
                filter("tokens", ALL, "", 5, 11),
                filter("symbol", ALL, "", 6, 14),
            ]),
            t0,
        );
        assert!(s.take().is_empty());
        // A subscription that starts after a block is not sent that
        // block's events even if they arrive after it was made
        d.subscribe(
            s.clone(),
            subscription(vec![filter("tokens", ALL, "", 7, 15)]),
            t0,
        );
        d.block(
            block(14, vec![emitted("tokens", 0, public(1, "e14"))]),
            t0,
            false,
            t0,
        );
        assert!(s.events().is_empty());
        d.block(
            block(15, vec![emitted("tokens", 0, public(1, "e15"))]),
            t0,
            false,
            t0,
        );
        assert_eq!(
            s.events().iter().map(|m| (m.0, m.1)).collect::<Vec<_>>(),
            vec![(15, 7)]
        );
        // Blocks the node no longer keeps: a gap, with the oldest it could
        // have started at; the client asks again
        let late = sink(2);
        let t1 = t0 + LIFETIME - Duration::from_millis(1);
        d.block(block(16, vec![]), t1, false, t1);
        let t2 = t0 + LIFETIME;
        d.subscribe(
            late.clone(),
            subscription(vec![filter("tokens", ALL, "", 9, 12)]),
            t2,
        );
        assert!(matches!(
            late.take().as_slice(),
            [EventSocketMessage::EventsGap(EventsGap {
                sub: 9,
                oldest: 16
            })]
        ));
        // Nothing kept at all: the oldest is the next block
        let t3 = t2 + LIFETIME;
        d.subscribe(
            late.clone(),
            subscription(vec![filter("tokens", ALL, "", 10, 16)]),
            t3,
        );
        assert!(matches!(
            late.take().as_slice(),
            [EventSocketMessage::EventsGap(EventsGap {
                sub: 10,
                oldest: 17
            })]
        ));
        // Without a starting block: from the next block on, and told so
        let plain = sink(3);
        d.subscribe(
            plain.clone(),
            subscription(vec![filter("tokens", ALL, "", 0, 0)]),
            t3,
        );
        assert!(matches!(
            plain.take().as_slice(),
            [EventSocketMessage::EventsSubscribed(EventsSubscribed {
                block: 16
            })]
        ));
    }

    /// The rule every client rests on: after `EventsReset{block: n}` what
    /// it holds is to be read again as of block n, and only the blocks
    /// sent after the reset build on that. A switch to a fork that
    /// replaces several blocks already sent is one reset, at the block
    /// the two forks share, and then the new fork's blocks in order.
    #[test]
    fn a_switch_that_replaces_several_blocks_is_one_reset_at_the_fork_point() {
        let mut d = dispatcher();
        let s = sink(1);
        d.subscribe(
            s.clone(),
            subscription(vec![filter("tokens", ALL, "", 0, 0)]),
            Instant::now(),
        );
        s.take();
        for n in 5..=8 {
            give(
                &mut d,
                block(n, vec![emitted("tokens", 0, public(1, "old"))]),
            );
        }
        assert_eq!(s.events().len(), 4);
        s.take();
        // Blocks 6, 7 and 8 of another fork, which shares block 5
        let other = |n: u32, previous: Checksum256| {
            let mut block = block(n, vec![emitted("tokens", 0, public(1, "new"))]);
            block.block_id = id(100 * n);
            block.previous = previous;
            block
        };
        give(&mut d, other(6, id(5)));
        give(&mut d, other(7, id(600)));
        give(&mut d, other(8, id(700)));
        let messages = s.take();
        assert_eq!(messages.len(), 4, "{messages:?}");
        assert!(matches!(
            messages[0],
            EventSocketMessage::EventsReset(EventsReset { block: 5 })
        ));
        for (message, n) in messages[1..].iter().zip(6..) {
            assert!(
                matches!(message, EventSocketMessage::EventsOfBlock(e) if e.block == n),
                "{message:?}"
            );
        }
        // Only the new fork's blocks are kept for a later subscriber
        assert_eq!(d.recent_blocks(), 3);
    }

    #[test]
    fn a_fork_switch_tells_subscribers_to_read_again() {
        let mut d = dispatcher();
        let s = sink(1);
        let now = Instant::now();
        d.subscribe(
            s.clone(),
            subscription(vec![filter("tokens", ALL, "", 0, 0)]),
            now,
        );
        s.take();
        give(&mut d, block(5, vec![emitted("tokens", 0, public(1, "a"))]));
        give(&mut d, block(6, vec![emitted("tokens", 0, public(1, "b"))]));
        assert_eq!(s.events().len(), 2);
        // Another block 6 takes its place (it does not follow the last
        // one published): what the client holds is to be read again as of
        // block 5, and then it is given the new block whole
        let mut other = block(6, vec![emitted("tokens", 0, public(1, "c"))]);
        other.block_id = id(600);
        other.previous = id(5);
        give(&mut d, other);
        let messages = s.take();
        assert!(matches!(
            messages[0],
            EventSocketMessage::EventsReset(EventsReset { block: 5 })
        ));
        assert!(matches!(&messages[1], EventSocketMessage::EventsOfBlock(e) if e.block == 6));
        assert_eq!(d.recent_blocks(), 1);
        // The head is a block whose events were not seen
        d.head_is(9, id(9));
        assert!(matches!(
            s.take().as_slice(),
            [EventSocketMessage::EventsReset(EventsReset { block: 9 })]
        ));
        assert_eq!(d.recent_blocks(), 0);
        // Says nothing if the head is the last block published
        d.head_is(9, id(9));
        assert!(s.take().is_empty());
        // Blocks were dropped because the dispatch thread was behind:
        // everyone reads again, as of the block that says so
        d.block(
            block(12, vec![emitted("tokens", 0, public(1, "d"))]),
            now,
            true,
            now,
        );
        assert!(matches!(
            s.take().as_slice(),
            [EventSocketMessage::EventsReset(EventsReset { block: 12 })]
        ));
    }

    #[test]
    fn the_node_takes_so_many_subscribers_and_one_more_only_answers_queries() {
        let limits = Arc::new(EventLimits::default());
        limits.max_subscribers.store(2, Ordering::Relaxed);
        let counters = Arc::new(Counters::default());
        let mut d = Dispatcher::new(limits, counters.clone());
        let (a, b, c, e) = (sink(1), sink(2), sink(3), sink(4));
        let t0 = Instant::now();
        let all = || subscription(vec![filter("tokens", ALL, "", 0, 0)]);
        d.subscribe(a.clone(), all(), t0);
        d.subscribe(b.clone(), all(), t0);
        // One more is refused: not subscribed, told nothing, not closed
        // yet (its queries are still answered, by the service)
        d.subscribe(c.clone(), all(), t0);
        assert_eq!((d.subscribers(), d.answer_only()), (2, 1));
        assert!(c.take().is_empty() && c.closed().is_none());
        assert_eq!(counters.refused.load(Ordering::Relaxed), 1);
        // One that is subscribed may change its subscription
        d.subscribe(
            a.clone(),
            subscription(vec![filter("symbol", ALL, "", 0, 0)]),
            t0,
        );
        assert_eq!(d.subscribers(), 2);
        // The others go on
        d.block(
            block(2, vec![emitted("tokens", 0, public(1, "x"))]),
            t0,
            false,
            t0,
        );
        assert_eq!(b.events().len(), 1);
        assert!(c.events().is_empty());
        // It stays answer-only while it asks, even when there is room
        d.unsubscribe(1);
        let t1 = t0 + Duration::from_millis(1500);
        d.subscribe(c.clone(), all(), t1);
        assert_eq!((d.subscribers(), d.answer_only()), (1, 1));
        d.tick(t0 + ANSWER_ONLY_IDLE);
        assert!(c.closed().is_none());
        // and is closed when it has asked nothing for a while: try again
        // later; what waits for it is still written
        d.tick(t1 + ANSWER_ONLY_IDLE);
        assert_eq!(
            c.closed(),
            Some((CLOSE_TRY_AGAIN_LATER, "too many subscribers", false))
        );
        assert_eq!(d.answer_only(), 0);
        // or, however much it asks, after so long
        d.subscribe(a.clone(), all(), t1);
        d.subscribe(e.clone(), all(), t1);
        assert_eq!(d.answer_only(), 1);
        let mut t = t1;
        while t < t1 + ANSWER_ONLY_MAX - Duration::from_millis(1000) {
            t += Duration::from_millis(1000);
            d.subscribe(e.clone(), all(), t);
            d.tick(t);
            assert!(e.closed().is_none());
        }
        d.tick(t1 + ANSWER_ONLY_MAX);
        assert_eq!(
            e.closed(),
            Some((CLOSE_TRY_AGAIN_LATER, "too many subscribers", false))
        );
        // "the count is of the sinks that are alive, however one ended":
        // a subscriber that went without saying so makes room
        a.dead.store(true, Ordering::SeqCst);
        let f = sink(5);
        d.subscribe(f.clone(), all(), t);
        assert!(d.subscribed(5));
        assert_eq!((d.subscribers(), d.answer_only()), (2, 0));
    }

    #[test]
    fn over_its_budget_the_connections_with_the_most_waiting_go() {
        let limits = Arc::new(EventLimits::default());
        limits.lag_budget_ms.store(50, Ordering::Relaxed);
        let counters = Arc::new(Counters::default());
        let mut d = Dispatcher::new(limits, counters.clone());
        let sinks: Vec<Arc<Capture>> = (1..=250).map(sink).collect();
        let t0 = Instant::now();
        for s in &sinks {
            d.subscribe(
                s.clone(),
                subscription(vec![filter("tokens", ALL, "", 0, 0)]),
                t0,
            );
        }
        // Some have something waiting
        sinks[10].backlog.store(500, Ordering::SeqCst);
        sinks[20].backlog.store(9000, Ordering::SeqCst);
        sinks[30].backlog.store(700, Ordering::SeqCst);
        sinks[40].backlog.store(100, Ordering::SeqCst);
        // On time: nobody goes, whatever waits
        d.block(block(2, vec![]), t0, false, t0 + Duration::from_millis(49));
        assert!(sinks.iter().all(|s| s.closed().is_none()));
        assert!(!counters.overloaded.load(Ordering::Relaxed));
        // This late: the hundredth (of 250: two) with the most waiting
        // are ended before the block is handed out
        d.block(
            block(3, vec![emitted("tokens", 0, public(1, "x"))]),
            t0,
            false,
            t0 + Duration::from_millis(50),
        );
        assert!(counters.overloaded.load(Ordering::Relaxed));
        assert_eq!(sinks[20].closed(), Some((CLOSE_POLICY, "too slow", true)));
        assert_eq!(sinks[30].closed(), Some((CLOSE_POLICY, "too slow", true)));
        assert_eq!(sinks.iter().filter(|s| s.closed().is_some()).count(), 2);
        assert_eq!(d.subscribers(), 248);
        assert_eq!(counters.shed.load(Ordering::Relaxed), 2);
        // The ones that were ended are not sent the block; the rest are
        for (i, s) in sinks.iter().enumerate() {
            let got = s.events().iter().filter(|m| m.0 == 3).count();
            assert_eq!(got, usize::from(i != 20 && i != 30), "{i}");
        }
        // A sink with nothing waiting is never ended: that would not help
        sinks[10].backlog.store(0, Ordering::SeqCst);
        sinks[40].backlog.store(0, Ordering::SeqCst);
        d.block(block(4, vec![]), t0, false, t0 + Duration::from_secs(10));
        assert_eq!(d.subscribers(), 248);
        // On time again
        d.block(block(5, vec![]), t0, false, t0);
        assert!(!counters.overloaded.load(Ordering::Relaxed));
    }

    /// The owner's rule: the chain thread never waits for a subscriber.
    /// With the dispatch thread stuck in a sink, blocks are handed over
    /// (and then dropped) at the cost of a hand-off; the subscribers are
    /// told to read again when the dispatch thread comes back.
    #[test]
    fn the_chain_thread_never_waits_for_the_dispatch_thread() {
        struct Stuck {
            gate: Arc<Mutex<()>>,
            inner: Capture,
        }
        impl UiEventSink for Stuck {
            fn ui_key(&self) -> u64 {
                1
            }
            fn ui_message(&self, data: Vec<u8>) -> bool {
                let _held = self.gate.lock().unwrap();
                self.inner.ui_message(data)
            }
            fn ui_backlog(&self) -> usize {
                0
            }
            fn ui_close(&self, code: u16, reason: &'static str, drop_pending: bool) {
                self.inner.ui_close(code, reason, drop_pending)
            }
            fn ui_alive(&self) -> bool {
                true
            }
        }
        let limits = EventLimits::default();
        // (so that being late ends nobody here)
        limits.lag_budget_ms.store(u32::MAX, Ordering::Relaxed);
        let hub = UiEventHub::new(limits);
        // A hub that was not started keeps nothing
        hub.publish(block(1, vec![]));
        assert_eq!(hub.counters.published.load(Ordering::Relaxed), 0);
        hub.start();
        assert!(hub.enabled());
        let gate = Arc::new(Mutex::new(()));
        let stuck = Arc::new(Stuck {
            gate: gate.clone(),
            inner: Capture::default(),
        });
        let held = gate.lock().unwrap();
        // The dispatch thread stops in the sink at the subscription's
        // first message, and stays there
        hub.subscribe(
            stuck.clone(),
            subscription(vec![filter("tokens", ALL, "", 0, 0)]),
        );
        let started = Instant::now();
        let blocks = 20_000u32;
        for n in 2..2 + blocks {
            hub.publish(block(n, vec![emitted("tokens", 0, public(1, "x"))]));
        }
        let elapsed = started.elapsed();
        // 20,000 blocks with a subscriber that takes nothing: well under a
        // millisecond each (a wait of the C++ budget, 50 ms, even once per
        // block, would be 1,000 seconds)
        assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
        let dropped = hub.stream().sent.dropped_blocks.load(Ordering::Relaxed);
        assert_eq!(dropped, u64::from(blocks) - MAX_BLOCKS_WAITING as u64);
        // What the hub holds is bounded: so many blocks and no more
        assert_eq!(hub.stream().blocks_waiting(), MAX_BLOCKS_WAITING as u64);
        drop(held);
        hub.drain();
        assert_eq!(hub.stream().blocks_waiting(), 0);
        // One more block, after the gap
        hub.publish(block(
            2 + blocks,
            vec![emitted("tokens", 0, public(1, "after"))],
        ));
        hub.drain();
        let messages = stuck.inner.take();
        assert!(matches!(
            messages[0],
            EventSocketMessage::EventsSubscribed(_)
        ));
        // The blocks that were taken, in order, then "read again" as of
        // the block after the gap
        let taken: Vec<u32> = messages
            .iter()
            .filter_map(|m| match m {
                EventSocketMessage::EventsOfBlock(e) => Some(e.block),
                _ => None,
            })
            .collect();
        assert_eq!(
            taken,
            (2..2 + MAX_BLOCKS_WAITING as u32).collect::<Vec<_>>()
        );
        assert!(matches!(
            messages.last(),
            Some(EventSocketMessage::EventsReset(EventsReset { block })) if *block == 2 + blocks
        ));
        assert_eq!(hub.subscribers(), 1);
        hub.unsubscribe(1);
        hub.drain();
        assert_eq!(hub.subscribers(), 0);
        hub.stop();
        assert!(!hub.enabled());
    }

    /// Not a check: prints what the dispatch thread holds for a subscriber
    /// that is sent nothing (`cargo test ... -- --ignored --nocapture
    /// memory_per_idle_subscriber`). The wallet's shape: the block event
    /// and two services read as one account.
    #[test]
    #[ignore]
    fn memory_per_idle_subscriber() {
        fn rss_kb() -> u64 {
            let out = std::process::Command::new("ps")
                .args(["-o", "rss=", "-p", &std::process::id().to_string()])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
        }
        let limits = Arc::new(EventLimits::default());
        limits.max_subscribers.store(u32::MAX, Ordering::Relaxed);
        let mut d = Dispatcher::new(limits, Arc::new(Counters::default()));
        let n = 200_000u64;
        let now = Instant::now();
        let before = rss_kb();
        let mut sinks = Vec::new();
        for key in 1..=n {
            let s = sink(key);
            s.full.store(false, Ordering::Relaxed);
            d.subscribe(
                s.clone(),
                subscription(vec![
                    filter("transact", UI | BLOCK_EVENT_BIT, "", 1, 0),
                    filter("tokens", ALL, "alice", 2, 100),
                    filter("symbol", ALL, "alice", 2, 100),
                ]),
                now,
            );
            sinks.push(s);
        }
        let after = rss_kb();
        println!(
            "{} subscribers: {} kB, {} bytes each (with the test's own sink and its EventsSubscribed)",
            n,
            after - before,
            (after - before) * 1024 / n
        );
    }

    #[test]
    fn the_argument_of_socket_subscribe() {
        let good = subscription(vec![filter("tokens", ALL, "alice", 1, 2)]);
        assert_eq!(parse_subscription(&psio::to_pssz(&good)), Some(good));
        assert_eq!(
            parse_subscription(&psio::to_pssz(&UiSubscription::default())),
            Some(UiSubscription::default())
        );
        assert!(parse_subscription(b"").is_none());
        assert!(parse_subscription(b"\x01\x02\x03").is_none());
        // More services than one subscription may name
        let many = subscription((0..65).map(|i| filter("tokens", ALL, "", i, 0)).collect());
        assert!(parse_subscription(&psio::to_pssz(&many)).is_none());
    }

    // ---- the outbox (gofractally/psibase#2856) ----

    /// An outlet that keeps what it is given.
    #[derive(Default)]
    struct Outlet {
        blocks: Mutex<Vec<psibase::MarkedBlock>>,
        /// It takes nothing
        full: AtomicBool,
    }
    impl MarkedOutlet for Outlet {
        fn marked(&self, block: psibase::MarkedBlock) -> bool {
            if self.full.load(Ordering::SeqCst) {
                return false;
            }
            self.blocks.lock().unwrap().push(block);
            true
        }
    }
    impl Outlet {
        fn blocks(&self) -> Vec<psibase::MarkedBlock> {
            std::mem::take(&mut *self.blocks.lock().unwrap())
        }
        /// What it was given since the last look: `5:a,b` is block 5 with
        /// the events whose data is a and b.
        fn taken(&self) -> Vec<String> {
            self.blocks()
                .iter()
                .map(|b| {
                    format!(
                        "{}:{}",
                        b.block,
                        b.events
                            .iter()
                            .map(|e| String::from_utf8_lossy(&e.data).into_owned())
                            .collect::<Vec<_>>()
                            .join(",")
                    )
                })
                .collect()
        }
    }
    const MARK: u64 = EVENT_NOTIFY_BIT | (4 << EVENT_SOON_SHIFT);
    /// An event of `tokens` for alice that carries the mark
    fn marked(data: &str) -> EmittedEvent {
        emitted(
            "tokens",
            0,
            packed("", 1 | MARK, data, Some(&["alice"]), [0; 32]),
        )
    }
    /// Block `n` of another chain than [`id`]'s
    fn other_id(n: u32, chain: u8) -> Checksum256 {
        let mut bytes = [0u8; 32];
        bytes[..4].copy_from_slice(&n.to_be_bytes());
        bytes[31] = chain;
        Checksum256::from(bytes)
    }
    fn other_block(
        n: u32,
        chain: u8,
        previous: Checksum256,
        events: Vec<EmittedEvent>,
    ) -> PublishedBlock {
        PublishedBlock {
            block_id: other_id(n, chain),
            previous,
            ..block(n, events)
        }
    }
    /// A dispatcher whose hand-off is on.
    fn with_outlet() -> (Dispatcher, Arc<Outlet>) {
        let mut d = dispatcher();
        let outlet = Arc::new(Outlet::default());
        d.set_outlet(Some(outlet.clone()));
        (d, outlet)
    }
    /// (handed, blocks handed, taken back, dropped, waiting)
    fn outbox_counts(d: &Dispatcher) -> (u64, u64, u64, u64, u64) {
        let c = &d.counters;
        (
            c.marked_handed.load(Ordering::Relaxed),
            c.marked_blocks.load(Ordering::Relaxed),
            c.marked_taken_back.load(Ordering::Relaxed),
            c.marked_dropped.load(Ordering::Relaxed),
            c.marked_waiting.load(Ordering::Relaxed),
        )
    }

    #[test]
    fn the_hand_off_is_off_until_it_is_turned_on() {
        let mut d = dispatcher();
        give(&mut d, block(5, vec![marked("a")]));
        d.committed(5, id(5));
        assert!(d.outbox().is_none());
        assert_eq!(outbox_counts(&d), (0, 0, 0, 0, 0));

        // Turned on: the blocks from now on, and none from before.
        let outlet = Arc::new(Outlet::default());
        d.set_outlet(Some(outlet.clone()));
        give(&mut d, block(6, vec![marked("b")]));
        d.committed(6, id(6));
        assert_eq!(outlet.taken(), ["6:b"]);
        assert_eq!(outbox_counts(&d), (1, 1, 0, 0, 0));
    }

    #[test]
    fn a_marked_event_is_handed_over_once_when_its_block_is_irreversible() {
        let (mut d, outlet) = with_outlet();
        give(
            &mut d,
            block(
                5,
                vec![
                    marked("a"),
                    emitted("tokens", 0, public(2, "not marked")),
                    marked("b"),
                ],
            ),
        );
        // The head, and not irreversible: nothing leaves.
        assert!(outlet.taken().is_empty());
        assert_eq!(outbox_counts(&d), (0, 0, 0, 0, 2));
        give(&mut d, block(6, vec![]));
        // A header's own commitNum (block 6 says 5) releases nothing: it
        // is one producer's word.
        assert!(outlet.taken().is_empty());

        d.committed(5, id(5));
        let blocks = outlet.blocks();
        assert_eq!(
            blocks,
            [psibase::MarkedBlock {
                block: 5,
                id: id(5),
                time: 5_000_000,
                events: vec![
                    psibase::MarkedEvent {
                        service: account("tokens"),
                        r#type: 1 | UI | MARK,
                        readers: vec![account("alice")],
                        data: b"a".to_vec(),
                    },
                    psibase::MarkedEvent {
                        service: account("tokens"),
                        r#type: 1 | UI | MARK,
                        readers: vec![account("alice")],
                        data: b"b".to_vec(),
                    },
                ],
            }]
        );
        assert_eq!(outbox_counts(&d), (2, 1, 0, 0, 0));

        // Once: said again, and passed by a later block, it is not given
        // again; and a block with no marked event makes no call.
        d.committed(5, id(5));
        d.committed(6, id(6));
        give(&mut d, block(7, vec![]));
        d.committed(7, id(7));
        assert!(outlet.taken().is_empty());
        assert_eq!(outbox_counts(&d), (2, 1, 0, 0, 0));
        // (the record of a block goes when the block is irreversible)
        assert_eq!(d.outbox().unwrap().blocks(), 0);
        // Block 5 waited one block for final: block 6 was the newest
        // block when it was handed over.
        let lag = |d: &Dispatcher| {
            (
                d.counters.marked_lag.load(Ordering::Relaxed),
                d.counters.marked_lag_max.load(Ordering::Relaxed),
            )
        };
        assert_eq!(lag(&d), (1, 1));
        // Blocks 8 to 11, and the commit point jumps to 10: block 8
        // waited three blocks, block 10 one; then block 11 none.
        give(&mut d, block(8, vec![marked("c")]));
        give(&mut d, block(9, vec![]));
        give(&mut d, block(10, vec![marked("d")]));
        give(&mut d, block(11, vec![marked("e")]));
        d.committed(10, id(10));
        assert_eq!(outlet.taken(), ["8:c", "10:d"]);
        assert_eq!(lag(&d), (1, 3));
        d.committed(11, id(11));
        assert_eq!(outlet.taken(), ["11:e"]);
        assert_eq!(lag(&d), (0, 3));
    }

    #[test]
    fn only_an_event_that_carries_the_mark_and_names_somebody_is_handed_over() {
        let (mut d, outlet) = with_outlet();
        let mut group = [0u8; 32];
        group[0] = 1;
        give(
            &mut d,
            block(
                5,
                vec![
                    // The service set the bits; the node did not keep them
                    emitted("tokens", 0, public(1 | MARK, "public")),
                    emitted("tokens", 0, packed("", 1 | MARK, "key", None, group)),
                    emitted(
                        "tokens",
                        1,
                        packed("", 1 | MARK, "history", Some(&["alice"]), [0; 32]),
                    ),
                    // Named readers and no mark
                    emitted(
                        "tokens",
                        0,
                        packed("", 1, "plain", Some(&["alice"]), [0; 32]),
                    ),
                    // The mark, and nobody: the empty account names nobody,
                    // and so does a list of no accounts. THE NODE KEEPS THE
                    // MARK ON BOTH (a UI event with named readers): "marked"
                    // is not "has a reader", and this is where that is held.
                    emitted(
                        "tokens",
                        0,
                        packed("", 1 | MARK, "nobody", Some(&[""]), [0; 32]),
                    ),
                    emitted(
                        "tokens",
                        0,
                        packed("", 1 | MARK, "no list", Some(&[]), [0; 32]),
                    ),
                    emitted(
                        "symbol",
                        0,
                        packed("", 2 | MARK, "kept", Some(&["alice", "", "bob"]), [0; 32]),
                    ),
                ],
            ),
        );
        d.committed(5, id(5));
        let blocks = outlet.blocks();
        assert_eq!(blocks.len(), 1);
        assert_eq!(
            blocks[0].events,
            [psibase::MarkedEvent {
                service: account("symbol"),
                r#type: 2 | UI | MARK,
                readers: vec![account("alice"), account("bob")],
                data: b"kept".to_vec(),
            }]
        );
    }

    #[test]
    fn the_node_may_say_irreversible_before_the_block_comes() {
        let (mut d, outlet) = with_outlet();
        give(&mut d, block(4, vec![]));
        d.committed(6, id(6));
        give(&mut d, block(5, vec![marked("a")]));
        // Block 5 is below the commit point, and whether it is the block 5
        // under that block 6 is not shown until block 6 is here.
        assert!(outlet.taken().is_empty());
        give(&mut d, block(6, vec![marked("b")]));
        assert_eq!(outlet.taken(), ["5:a", "6:b"]);
        assert_eq!(outbox_counts(&d), (2, 2, 0, 0, 0));
    }

    #[test]
    fn a_block_that_is_forked_away_is_never_handed_over() {
        // The head goes 5, 6, then another 6 on the same 5.
        let (mut d, outlet) = with_outlet();
        give(&mut d, block(5, vec![marked("a")]));
        give(&mut d, block(6, vec![marked("gone")]));
        give(&mut d, other_block(6, 1, id(5), vec![marked("c")]));
        assert_eq!(outbox_counts(&d), (0, 0, 1, 0, 2));
        d.committed(6, other_id(6, 1));
        assert_eq!(outlet.taken(), ["5:a", "6:c"]);
        assert_eq!(outbox_counts(&d), (2, 2, 1, 0, 0));

        // The switch goes below everything kept: 5 and 6, then another 5.
        let (mut d, outlet) = with_outlet();
        give(&mut d, block(5, vec![marked("gone")]));
        give(&mut d, block(6, vec![marked("gone too")]));
        give(&mut d, other_block(5, 1, id(4), vec![marked("d")]));
        give(&mut d, other_block(6, 1, other_id(5, 1), vec![]));
        d.committed(5, other_id(5, 1));
        assert_eq!(outlet.taken(), ["5:d"]);
        assert_eq!(outbox_counts(&d), (1, 1, 2, 0, 0));

        // The node says another block 5 is irreversible than the one kept
        // (its blocks did not come through here): nothing kept is handed
        // over, ever.
        let (mut d, outlet) = with_outlet();
        give(&mut d, block(5, vec![marked("gone")]));
        give(&mut d, block(6, vec![marked("gone too")]));
        d.committed(5, other_id(5, 1));
        d.committed(6, other_id(6, 1));
        d.committed(6, id(6));
        assert!(outlet.taken().is_empty());
        assert_eq!(outbox_counts(&d), (0, 0, 2, 0, 0));

        // The fork that lost had the higher block: 5, 6, 7, then another
        // 6. Block 7 goes with the 6 it was built on.
        let (mut d, outlet) = with_outlet();
        give(&mut d, block(5, vec![marked("a")]));
        give(&mut d, block(6, vec![marked("gone")]));
        give(&mut d, block(7, vec![marked("gone too")]));
        give(&mut d, other_block(6, 1, id(5), vec![]));
        d.committed(7, other_id(7, 1));
        assert!(outlet.taken().is_empty());
        give(&mut d, other_block(7, 1, other_id(6, 1), vec![marked("e")]));
        assert_eq!(outlet.taken(), ["5:a", "7:e"]);
        assert_eq!(outbox_counts(&d), (2, 2, 2, 0, 0));
    }

    #[test]
    fn a_block_that_is_not_built_on_what_is_kept_takes_it_all_back() {
        // Block 6 never came through here (it was dropped on the way, or
        // the node caught up over it): whether block 5 is under block 7 is
        // not shown, and it is not handed over.
        let (mut d, outlet) = with_outlet();
        give(&mut d, block(5, vec![marked("unknown")]));
        give(&mut d, block(7, vec![marked("b")]));
        assert_eq!(outbox_counts(&d), (0, 0, 1, 0, 1));
        d.committed(7, id(7));
        assert_eq!(outlet.taken(), ["7:b"]);

        // The head is said to be a block whose way there was not seen.
        let (mut d, outlet) = with_outlet();
        give(&mut d, block(5, vec![marked("unknown")]));
        d.head_is(9, id(9));
        d.committed(9, id(9));
        assert!(outlet.taken().is_empty());
        assert_eq!(outbox_counts(&d), (0, 0, 1, 0, 0));

        // The head is said to be a block that is kept: what is above it
        // goes, the rest stays.
        let (mut d, outlet) = with_outlet();
        give(&mut d, block(5, vec![marked("a")]));
        give(&mut d, block(6, vec![marked("gone")]));
        // (as the fork database says it: a block that was the head before)
        d.last_id = id(4);
        d.head_is(5, id(5));
        d.committed(5, id(5));
        assert_eq!(outlet.taken(), ["5:a"]);
        assert_eq!(outbox_counts(&d), (1, 1, 1, 0, 0));
    }

    #[test]
    fn the_outbox_is_bounded_and_the_oldest_go() {
        // Events
        let (mut d, outlet) = with_outlet();
        d.limits.outbox_events.store(3, Ordering::Relaxed);
        give(&mut d, block(5, vec![marked("a"), marked("b")]));
        give(&mut d, block(6, vec![marked("c"), marked("d")]));
        assert_eq!(outbox_counts(&d), (0, 0, 0, 2, 2));
        d.committed(6, id(6));
        assert_eq!(outlet.taken(), ["6:c,d"]);

        // Bytes of data
        let (mut d, outlet) = with_outlet();
        d.limits.outbox_bytes.store(10, Ordering::Relaxed);
        give(&mut d, block(5, vec![marked("123456")]));
        give(&mut d, block(6, vec![marked("7890")]));
        assert_eq!(outbox_counts(&d), (0, 0, 0, 0, 2));
        give(&mut d, block(7, vec![marked("x")]));
        assert_eq!(outbox_counts(&d), (0, 0, 0, 1, 2));
        d.committed(7, id(7));
        assert_eq!(outlet.taken(), ["6:7890", "7:x"]);

        // Blocks that wait to be irreversible
        let (mut d, outlet) = with_outlet();
        d.limits.outbox_blocks.store(4, Ordering::Relaxed);
        give(&mut d, block(5, vec![marked("a")]));
        for n in 6..=8 {
            give(&mut d, block(n, vec![]));
        }
        assert_eq!(outbox_counts(&d), (0, 0, 0, 0, 1));
        give(&mut d, block(9, vec![marked("z")]));
        assert_eq!(d.outbox().unwrap().blocks(), 4);
        assert_eq!(outbox_counts(&d), (0, 0, 0, 1, 1));
        // The commit point is below what is kept now: it settles nothing
        d.committed(5, id(5));
        assert!(outlet.taken().is_empty());
        d.committed(9, id(9));
        assert_eq!(outlet.taken(), ["9:z"]);
        assert_eq!(outbox_counts(&d), (1, 1, 0, 1, 0));
    }

    #[test]
    fn what_the_outlet_does_not_take_is_dropped_and_counted() {
        let (mut d, outlet) = with_outlet();
        outlet.full.store(true, Ordering::SeqCst);
        give(&mut d, block(5, vec![marked("a"), marked("b")]));
        d.committed(5, id(5));
        assert_eq!(outbox_counts(&d), (0, 0, 0, 2, 0));
        // Not kept for another try
        outlet.full.store(false, Ordering::SeqCst);
        give(&mut d, block(6, vec![marked("c")]));
        d.committed(6, id(6));
        assert_eq!(outlet.taken(), ["6:c"]);
        assert_eq!(outbox_counts(&d), (1, 1, 0, 2, 0));
    }

    #[test]
    fn turning_the_hand_off_off_drops_what_waits() {
        let (mut d, outlet) = with_outlet();
        give(&mut d, block(5, vec![marked("a")]));
        d.set_outlet(None);
        assert!(d.outbox().is_none());
        assert_eq!(outbox_counts(&d), (0, 0, 0, 1, 0));
        d.set_outlet(Some(outlet.clone()));
        d.committed(5, id(5));
        give(&mut d, block(6, vec![]));
        d.committed(6, id(6));
        assert!(outlet.taken().is_empty());
        // Turned on while it is on: the outlet is replaced, what waits
        // stays
        give(&mut d, block(7, vec![marked("b")]));
        let second = Arc::new(Outlet::default());
        d.set_outlet(Some(second.clone()));
        d.committed(7, id(7));
        assert!(outlet.taken().is_empty());
        assert_eq!(second.taken(), ["7:b"]);
    }

    #[test]
    fn the_hub_hands_marked_events_over_on_its_own_thread() {
        let hub = UiEventHub::new(EventLimits::default());
        hub.start();
        let outlet = Arc::new(Outlet::default());
        assert!(!hub.marked_outlet_on());
        // Off: the commit point is not even put in the channel
        hub.publish(block(4, vec![marked("before")]));
        hub.committed(4, id(4));
        hub.set_marked_outlet(Some(outlet.clone()));
        assert!(hub.marked_outlet_on());
        hub.publish(block(5, vec![marked("a")]));
        hub.publish(block(6, vec![]));
        hub.drain();
        assert!(outlet.taken().is_empty());
        hub.committed(5, id(5));
        hub.drain();
        assert_eq!(outlet.taken(), ["5:a"]);
        hub.set_marked_outlet(None);
        assert!(!hub.marked_outlet_on());
        hub.publish(block(7, vec![marked("off")]));
        hub.committed(7, id(7));
        hub.drain();
        assert!(outlet.taken().is_empty());
        assert_eq!(hub.counters.marked_handed.load(Ordering::Relaxed), 1);
        hub.stop();
    }

    // THE END OF A SOCKET'S SIGN-IN (gofractally/psibase#3381; `SignInEnd`).
    // What the tests give is what x-events gives the node: a socket's
    // filters and, with them, the end filter. The event that says an
    // account's sign-in number moved is here the type bit 8 of `accounts`.

    thread_local! {
        static CLOCK: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    fn clock() -> u32 {
        CLOCK.with(|clock| clock.get())
    }
    /// A dispatcher whose clock is the test's, at `now`
    fn at(now: u32) -> Dispatcher {
        CLOCK.with(|clock| clock.set(now));
        let limits = EventLimits::default();
        limits.lag_budget_ms.store(u32::MAX, Ordering::Relaxed);
        let mut d = Dispatcher::new(Arc::new(limits), Arc::new(Counters::default()));
        d.clock = clock;
        d
    }
    const MOVED: u64 = 8;
    const NO_EXPIRY: u32 = u32::MAX;
    const ENDED: Option<(u16, &str, bool)> = Some((4401, "invalid_token", true));
    fn end(user: &str, from: u32, until: u32) -> UiEventFilter {
        filter("accounts", EVENT_SPARE_BIT | MOVED, user, until, from)
    }
    fn moved(user: &str) -> EmittedEvent {
        emitted("accounts", 0, packed("", MOVED, "", Some(&[user]), [0; 32]))
    }
    fn told(text: &str, readers: &[&str]) -> EmittedEvent {
        emitted("emitter", 0, packed("", 1, text, Some(readers), [0; 32]))
    }
    /// A socket of `user` that listens to the emitter, held to this end
    fn listener(d: &mut Dispatcher, key: u64, user: &str, end: UiEventFilter) -> Arc<Capture> {
        let s = sink(key);
        d.subscribe(
            s.clone(),
            subscription(vec![filter("emitter", ALL, user, 1, 0), end]),
            Instant::now(),
        );
        s
    }
    /// The emitter's texts the sink was sent since it was last asked
    fn texts(sink: &Capture) -> Vec<String> {
        sink.events()
            .into_iter()
            .flat_map(|(_, _, events)| events.into_iter().map(|(_, _, text)| text))
            .collect()
    }
    fn part(d: &mut Dispatcher, block_num: u32, tx_index: u32, events: Vec<EmittedEvent>) {
        d.transaction(
            TransactionEvents {
                block_num,
                block_time: block_num,
                tx_index,
                tx_id: id(1000 * block_num + tx_index),
                events,
                handed_off: Instant::now(),
            },
            false,
            Instant::now(),
        );
    }

    #[test]
    fn the_end_filter_is_no_filter_and_matches_no_event() {
        // Its mask has no kind: an event of the very type it names is not
        // sent for it, by this node or by one that does not know it
        assert!(!event_matches(UI | MOVED, EVENT_SPARE_BIT | MOVED));
        assert!(is_end_filter(&end("alice", 1, NO_EXPIRY)));
        // A mask of every bit is a filter of every kind, not an end
        assert!(!is_end_filter(&filter("emitter", !0, "alice", 1, 0)));
        let mut d = at(100);
        // Alone it subscribes the socket to nothing
        let alone = sink(1);
        d.subscribe(
            alone.clone(),
            subscription(vec![end("alice", 1, NO_EXPIRY)]),
            Instant::now(),
        );
        assert!(!d.subscribed(1));
        // With a filter, the socket is sent the filter's events and never
        // the accounts event itself
        let alice = listener(&mut d, 2, "alice", end("alice", 9, NO_EXPIRY));
        give(
            &mut d,
            block(1, vec![moved("alice"), told("one", &["alice"])]),
        );
        assert_eq!(texts(&alice), ["one"]);
        assert_eq!(alice.closed(), None);
    }

    #[test]
    fn a_block_that_moves_the_number_closes_the_sockets_bound_before_it() {
        let mut d = at(100);
        // A socket of alice's and one of bob's, bound when block 4 was
        // the head
        let before = listener(&mut d, 1, "alice", end("alice", 5, NO_EXPIRY));
        let bob = listener(&mut d, 3, "bob", end("bob", 5, NO_EXPIRY));
        // What does not end alice's sign-in: the same event for another
        // account, another event of the service for her, the same type
        // as a history event, and the same type made public
        give(
            &mut d,
            block(
                5,
                vec![
                    emitted(
                        "accounts",
                        0,
                        packed("", MOVED, "", Some(&["carol"]), [0; 32]),
                    ),
                    emitted("accounts", 0, packed("", 4, "", Some(&["alice"]), [0; 32])),
                    emitted(
                        "accounts",
                        1,
                        packed("", MOVED, "", Some(&["alice"]), [0; 32]),
                    ),
                    emitted("accounts", 0, public(MOVED, "")),
                    emitted(
                        "emitter",
                        0,
                        packed("", MOVED, "", Some(&["alice"]), [0; 32]),
                    ),
                    told("still", &["alice"]),
                ],
            ),
        );
        assert_eq!(texts(&before), ["", "still"]);
        assert_eq!(before.closed(), None);
        // Block 6 moves alice's number, in the middle of its events: the
        // socket bound before it is closed and is sent nothing of the
        // block, not what came before the event either
        give(
            &mut d,
            block(
                6,
                vec![
                    told("first", &["alice", "bob"]),
                    moved("alice"),
                    told("after", &["alice", "bob"]),
                ],
            ),
        );
        assert_eq!(before.closed(), ENDED);
        assert_eq!(texts(&before), [] as [&str; 0]);
        assert!(!d.subscribed(1));
        // bob's is told, and stays
        assert_eq!(texts(&bob), ["first", "after"]);
        assert_eq!(bob.closed(), None);
        // A socket bound when block 6 is the head is not ended by block
        // 6, which the node still keeps
        let again = listener(&mut d, 4, "alice", end("alice", 7, NO_EXPIRY));
        assert_eq!(again.closed(), None);
        give(&mut d, block(7, vec![told("again", &["alice"])]));
        assert_eq!(texts(&again), ["again"]);
        // ... and one whose token was looked at before block 6 and whose
        // filters reach the node after it is ended by what is kept
        let late = listener(&mut d, 5, "alice", end("alice", 6, NO_EXPIRY));
        assert_eq!(late.closed(), ENDED);
        assert!(!d.subscribed(5));
    }

    #[test]
    fn a_block_in_progress_that_moves_the_number_sends_the_socket_nothing_more() {
        // The block becomes the head: the socket is closed then
        let mut d = at(100);
        d.head_is(4, id(4));
        let alice = listener(&mut d, 1, "alice", end("alice", 5, NO_EXPIRY));
        let bob = listener(&mut d, 2, "bob", end("bob", 5, NO_EXPIRY));
        part(&mut d, 5, 1, vec![told("one", &["alice", "bob"])]);
        assert_eq!(texts(&alice), ["one"]);
        part(
            &mut d,
            5,
            2,
            vec![told("with it", &["alice", "bob"]), moved("alice")],
        );
        part(&mut d, 5, 3, vec![told("two", &["alice", "bob"])]);
        // Not closed for a block that is not the head, and sent nothing
        assert_eq!(alice.closed(), None);
        assert_eq!(texts(&alice), [] as [&str; 0]);
        assert_eq!(texts(&bob), ["one", "with it", "two"]);
        give(
            &mut d,
            block(
                5,
                vec![
                    told("one", &["alice", "bob"]),
                    told("with it", &["alice", "bob"]),
                    moved("alice"),
                    told("two", &["alice", "bob"]),
                ],
            ),
        );
        assert_eq!(alice.closed(), ENDED);
        assert_eq!(texts(&alice), [] as [&str; 0]);
        assert_eq!(bob.closed(), None);

        // The block is given up: the number did not move, and the socket
        // goes on with the block that replaces it
        let mut d = at(100);
        d.head_is(4, id(4));
        let alice = listener(&mut d, 1, "alice", end("alice", 5, NO_EXPIRY));
        part(&mut d, 5, 1, vec![told("one", &["alice"])]);
        part(&mut d, 5, 2, vec![moved("alice")]);
        part(&mut d, 5, 3, vec![told("two", &["alice"])]);
        d.abandoned(5);
        give(&mut d, block(5, vec![told("three", &["alice"])]));
        assert_eq!(alice.closed(), None);
        assert_eq!(texts(&alice), ["one", "three"]);
    }

    #[test]
    fn a_token_past_its_expiry_is_held_when_there_is_something_to_send() {
        let mut d = at(100);
        let brief = listener(&mut d, 1, "alice", end("alice", 1, 100));
        let lasting = listener(&mut d, 2, "alice", end("alice", 1, 200));
        // A guest's socket: no account, so no event ends it; the expiry does
        let guest = sink(3);
        d.subscribe(
            guest.clone(),
            subscription(vec![filter("emitter", ALL, "", 1, 0), end("", 1, 100)]),
            Instant::now(),
        );
        let all = || emitted("emitter", 0, public(1, "all"));
        // At the second it expires in, the token is a session still
        give(&mut d, block(1, vec![all()]));
        assert_eq!(texts(&brief), ["all"]);
        assert_eq!(texts(&guest), ["all"]);
        // Past it, with nothing to send: nothing happens (no timer)
        CLOCK.with(|clock| clock.set(101));
        d.tick(Instant::now());
        give(&mut d, block(2, vec![]));
        assert_eq!(brief.closed(), None);
        assert_eq!(guest.closed(), None);
        // ... and with something to send: closed, and not sent it
        give(&mut d, block(3, vec![all()]));
        assert_eq!(brief.closed(), ENDED);
        assert_eq!(guest.closed(), ENDED);
        assert_eq!(texts(&brief), [] as [&str; 0]);
        assert_eq!(texts(&guest), [] as [&str; 0]);
        assert_eq!(texts(&lasting), ["all", "all"]);
        assert_eq!(lasting.closed(), None);
        assert_eq!(d.subscribers(), 1);
    }

    #[test]
    fn a_renewed_token_replaces_the_end_and_nothing_else() {
        let mut d = at(100);
        d.head_is(4, id(4));
        let filters = |end: UiEventFilter| {
            subscription(vec![
                filter("emitter", ALL, "alice", 0, 0),
                filter("tokens", ALL, "alice", 7, 5),
                end,
            ])
        };
        let alice = sink(1);
        d.subscribe(alice.clone(), filters(end("alice", 5, 150)), Instant::now());
        // (told where what it has under no number begins)
        assert_eq!(alice.take().len(), 1);
        give(&mut d, block(5, vec![told("one", &["alice"])]));
        assert_eq!(texts(&alice), ["one"]);
        // The same filters under the end of a renewed token: nothing is
        // said, and nothing of the block the node keeps is sent again
        d.subscribe(alice.clone(), filters(end("alice", 6, 300)), Instant::now());
        assert!(alice.take().is_empty());
        assert_eq!(d.subscribers(), 1);
        // Past the first token's expiry the socket is served: it is held
        // to the renewed one
        CLOCK.with(|clock| clock.set(200));
        give(&mut d, block(6, vec![told("two", &["alice"])]));
        assert_eq!(texts(&alice), ["two"]);
        assert_eq!(alice.closed(), None);
        // ... and past the renewed one's it is not
        CLOCK.with(|clock| clock.set(301));
        give(&mut d, block(7, vec![told("three", &["alice"])]));
        assert_eq!(alice.closed(), ENDED);
        assert_eq!(texts(&alice), [] as [&str; 0]);
    }

    #[test]
    fn what_a_held_socket_says_next_does_not_lift_the_hold() {
        // A block in progress moves alice's number: her socket is sent
        // nothing more of it. Whatever the socket's service then says of
        // the socket, the hold stays for as long as that block is in
        // progress.
        let filters = |end: Option<UiEventFilter>| {
            let mut all = vec![filter("emitter", ALL, "alice", 1, 0)];
            all.extend(end);
            subscription(all)
        };
        let held = |d: &mut Dispatcher| {
            d.head_is(4, id(4));
            let alice = sink(1);
            d.subscribe(
                alice.clone(),
                filters(Some(end("alice", 5, NO_EXPIRY))),
                Instant::now(),
            );
            part(d, 5, 1, vec![told("one", &["alice"])]);
            part(d, 5, 2, vec![moved("alice")]);
            assert_eq!(texts(&alice), ["one"]);
            alice
        };
        // The same filters under NO end (a socket that was made nobody and
        // was left its filters): not sent the rest of the block
        let mut d = at(100);
        let alice = held(&mut d);
        d.subscribe(alice.clone(), filters(None), Instant::now());
        part(&mut d, 5, 3, vec![told("three", &["alice"])]);
        assert_eq!(texts(&alice), [] as [&str; 0]);
        // (it has no end now: the block closes nothing, and what the
        // socket missed of it is not sent after)
        give(
            &mut d,
            block(
                5,
                vec![
                    told("one", &["alice"]),
                    moved("alice"),
                    told("three", &["alice"]),
                ],
            ),
        );
        assert_eq!(alice.closed(), None);
        assert_eq!(texts(&alice), [] as [&str; 0]);

        // Other filters under no end: the same
        let mut d = at(100);
        let alice = held(&mut d);
        d.subscribe(
            alice.clone(),
            subscription(vec![filter("emitter", ALL, "", 1, 0)]),
            Instant::now(),
        );
        part(
            &mut d,
            5,
            3,
            vec![emitted("emitter", 0, public(1, "three"))],
        );
        assert_eq!(texts(&alice), [] as [&str; 0]);

        // The same filters under the end of a renewed token: held still,
        // and closed when the block is the head
        let mut d = at(100);
        let alice = held(&mut d);
        d.subscribe(
            alice.clone(),
            filters(Some(end("alice", 5, 300))),
            Instant::now(),
        );
        part(&mut d, 5, 3, vec![told("three", &["alice"])]);
        assert_eq!(texts(&alice), [] as [&str; 0]);
        give(
            &mut d,
            block(
                5,
                vec![
                    told("one", &["alice"]),
                    moved("alice"),
                    told("three", &["alice"]),
                ],
            ),
        );
        assert_eq!(alice.closed(), ENDED);
    }

    #[test]
    fn a_switch_of_branch_closes_the_sockets_bound_above_its_first_block() {
        // What the node closes such a socket with: an ordinary close, not
        // the one of an ended sign-in. The client connects again, and its
        // token is looked at against the chain as it now is.
        const AGAIN: Option<(u16, &str, bool)> = Some((1012, "branch switched", true));
        let chain = |d: &mut Dispatcher| {
            for n in 1..=5 {
                give(d, block(n, vec![]));
            }
        };
        // Block `n` of another branch, built on `previous`
        let other = |n: u32, previous: Checksum256, events: Vec<EmittedEvent>| {
            let mut made = block(n, events);
            made.block_id = id(100 * n);
            made.previous = previous;
            made
        };
        let mut d = at(100);
        chain(&mut d);
        // Sockets whose tokens were looked at when block 5 was the head
        // (alice's and bob's), one of alice's looked at when block 3 was,
        // and one of nobody's, which has no end
        let above = listener(&mut d, 1, "alice", end("alice", 6, NO_EXPIRY));
        let bob = listener(&mut d, 2, "bob", end("bob", 6, NO_EXPIRY));
        let below = listener(&mut d, 3, "alice", end("alice", 4, NO_EXPIRY));
        let nobody = sink(4);
        d.subscribe(
            nobody.clone(),
            subscription(vec![filter("emitter", ALL, "", 1, 0)]),
            Instant::now(),
        );
        // Block 4 of another branch, built on block 3, becomes the head. It
        // moves alice's number. What blocks 4 and 5 of the branch that is
        // left said of an account is not true of the chain any more: the
        // sockets bound above block 4 are closed, whoever they are of
        give(&mut d, other(4, id(3), vec![moved("alice")]));
        assert_eq!(above.closed(), AGAIN);
        assert_eq!(bob.closed(), AGAIN);
        // The one bound below it is held to the event, as ever
        assert_eq!(below.closed(), ENDED);
        // ... and the one with no end stays
        assert_eq!(nobody.closed(), None);
        assert_eq!(d.subscribers(), 1);
        give(
            &mut d,
            other(
                5,
                id(400),
                vec![
                    told("after", &["alice", "bob"]),
                    emitted("emitter", 0, public(1, "all")),
                ],
            ),
        );
        assert_eq!(texts(&above), [] as [&str; 0]);
        assert_eq!(texts(&bob), [] as [&str; 0]);
        assert_eq!(texts(&nobody), ["all"]);

        // The same where the switch is first seen as a block in progress:
        // a transaction of a block at or below the last one delivered
        let mut d = at(100);
        chain(&mut d);
        let above = listener(&mut d, 1, "alice", end("alice", 6, NO_EXPIRY));
        let below = listener(&mut d, 3, "alice", end("alice", 4, NO_EXPIRY));
        part(&mut d, 4, 1, vec![told("other", &["alice"])]);
        assert_eq!(above.closed(), AGAIN);
        assert_eq!(texts(&above), [] as [&str; 0]);
        assert_eq!(below.closed(), None);
        assert_eq!(texts(&below), ["other"]);
    }
}
