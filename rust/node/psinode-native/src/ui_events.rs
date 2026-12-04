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
use psibase::{AccountNumber, BlockNum, Checksum256};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// `eventKindShift`
pub const EVENT_KIND_SHIFT: u32 = 56;
/// `eventTypeBits`
pub const EVENT_TYPE_BITS: u64 = (1 << EVENT_KIND_SHIFT) - 1;
/// `eventKindBits`
pub const EVENT_KIND_BITS: u64 = !EVENT_TYPE_BITS;
/// `numEventKinds`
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
pub const MAX_BLOCKS_WAITING: usize = 64;
/// `EventLimits::answerOnlyIdleMs`, `answerOnlyMaxMs`
pub const ANSWER_ONLY_IDLE: Duration = Duration::from_millis(2000);
pub const ANSWER_ONLY_MAX: Duration = Duration::from_millis(10000);

/// WebSocket close codes the hub uses (C++ `uiTooSlow`): a subscriber that
/// is too slow is at fault (1008, policy), one that is refused is to try
/// again later (1013).
pub const CLOSE_POLICY: u16 = 1008;
pub const CLOSE_TRY_AGAIN_LATER: u16 = 1013;

/// `eventKindBit`
pub const fn event_kind_bit(kind: u32) -> u64 {
    1 << (EVENT_KIND_SHIFT + kind)
}

/// `eventMatches`: whether a subscription with this mask is sent an event
/// of this type.
pub const fn event_matches(r#type: u64, mask: u64) -> bool {
    (r#type & mask & EVENT_KIND_BITS) != 0 && (r#type & mask & EVENT_TYPE_BITS) != 0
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
/// written in whatever the service wrote there.
#[derive(Debug, Clone)]
pub struct CheckedEvent {
    pub service: u64,
    /// The event bit and the kind bit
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
    let bit = decoded.body.decode().ok()?.r#type & EVENT_TYPE_BITS;
    if bit.count_ones() != 1 {
        return None;
    }
    let r#type = bit | event_kind_bit(kind);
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
/// [u32 sub][u32 where the list begins]`, the list `[u32 where body i
/// begins] * n`, and the bodies.
pub fn events_of_block_message<'a>(
    block: BlockNum,
    sub: u32,
    bodies: impl Iterator<Item = &'a [u8]> + Clone,
) -> Vec<u8> {
    const FIXED: usize = 1 + 4 + 4 + 4 + 4;
    let n = bodies.clone().count();
    let size: usize = bodies.clone().map(|b| b.len()).sum();
    let mut out = Vec::with_capacity(FIXED + 4 * n + size);
    out.push(1); // which alternative of EventSocketMessage
    let list_at: u32 = 4 + 4 + 4;
    out.extend_from_slice(&list_at.to_le_bytes());
    out.extend_from_slice(&block.to_le_bytes());
    out.extend_from_slice(&sub.to_le_bytes());
    out.extend_from_slice(&list_at.to_le_bytes());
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
}

impl Default for EventLimits {
    fn default() -> Self {
        EventLimits {
            max_subscribers: AtomicU32::new(4096),
            lag_budget_ms: AtomicU32::new(50),
        }
    }
}

/// What happened, for whoever measures (any thread). C++
/// `UiEventHub::Counters`, the ones that exist here.
#[derive(Debug, Default)]
pub struct Counters {
    /// Blocks handed to the hub
    pub published: AtomicU64,
    /// Blocks dropped because the dispatch thread was too far behind
    pub dropped: AtomicU64,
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
}

struct TopicEntry {
    subscriber: u32,
    mask: u64,
}

struct RecentBlock {
    block_num: BlockNum,
    expires: Instant,
    events: Vec<CheckedEvent>,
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
    /// For how long a block is kept
    pub lifetime: Duration,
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
            lifetime: LIFETIME,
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
        if let Some(entry) = self.sinks.remove(&key) {
            for index in entry.subs {
                self.link(index, false);
                self.subs[index as usize] = None;
                self.free_subs.push(index);
            }
        }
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
        // A sink that was refused only answers queries until it closes
        if let Some(refused) = self.answer_only.get_mut(&key) {
            refused.last_request = now;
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
        self.remove_subscriptions(key);
        if subscription.filters.is_empty() {
            self.count();
            return;
        }
        // One subscriber per subscription number; within one, one entry
        // per service and account: masks of one named twice are joined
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
                    Some(last) if last.service == filters[i].service && last.user == filters[i].user => {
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
        self.sinks.insert(
            key,
            SinkEntry {
                sink: sink.clone(),
                subs: indexes,
            },
        );
        self.count();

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
                if !self.send(key, message(EventSocketMessage::EventsGap(EventsGap {
                    sub: number,
                    oldest,
                }))) {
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
        if from_next {
            self.send(
                key,
                message(EventSocketMessage::EventsSubscribed(EventsSubscribed {
                    block: self.last_num,
                })),
            );
        }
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
        if entry.sink.ui_message(data) {
            self.counters.messages.fetch_add(1, Ordering::Relaxed);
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
        let data = events_of_block_message(block.block_num, sub.sub, picked.iter().copied());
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

    /// C++ `UiEventDispatcher::deliver`, for a whole block.
    fn deliver(&mut self, block_num: BlockNum, events: &[CheckedEvent]) {
        self.touched.clear();
        if !self.topics.is_empty() {
            for (i, event) in events.iter().enumerate() {
                match &event.audience {
                    Audience::Readers(accounts) => {
                        for account in accounts {
                            // The empty account stands for public in a
                            // topic: an event that names it is not thereby
                            // public.
                            if *account != 0 {
                                self.matches((event.service, *account), event.r#type, i as u32, block_num);
                            }
                        }
                    }
                    Audience::Public => self.matches((event.service, 0), event.r#type, i as u32, block_num),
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
            let alive = self.sinks.get(&key).is_some_and(|entry| entry.sink.ui_alive());
            if !alive {
                self.remove_subscriptions(key);
                self.count();
                continue;
            }
            let data = events_of_block_message(
                block_num,
                number,
                picked.iter().map(|i| events[*i as usize].body.as_slice()),
            );
            self.send(key, data);
        }
        self.touched = served;
    }

    /// C++ `UiEventDispatcher::reset`: tells every subscriber that events
    /// were lost; its subscriptions continue with the blocks after `after`.
    fn reset(&mut self, after: BlockNum) {
        let keys: Vec<u64> = self.sinks.keys().copied().collect();
        for key in keys {
            self.send(
                key,
                message(EventSocketMessage::EventsReset(EventsReset { block: after })),
            );
        }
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
        if lost {
            // Part of what went before reached nobody: everyone reads
            // again, now that this block is in what they read
            self.recent.clear();
            self.reset(block.block_num);
        } else {
            if self.have_last && block.previous != self.last_id {
                // What is kept is of another fork. Its subscribers read
                // again, and are then given this block whole.
                self.recent.clear();
                self.reset(block.block_num.wrapping_sub(1));
            }
            // How far behind the chain thread this thread is. Over the
            // budget, the connections that have the most waiting from
            // before go, before this block is handed out.
            let budget = Duration::from_millis(u64::from(self.limits.lag_budget_ms.load(Ordering::Relaxed)));
            if now.saturating_duration_since(handed_off) >= budget {
                self.counters.overloaded.store(true, Ordering::Relaxed);
                self.shed();
            } else {
                self.counters.overloaded.store(false, Ordering::Relaxed);
            }
            let mut events: Vec<CheckedEvent> = block
                .events
                .iter()
                .filter_map(|e| check_event(e.service, e.kind, &e.event))
                .collect();
            events.push(block_event(&block));
            self.counters
                .events
                .fetch_add(events.len() as u64, Ordering::Relaxed);
            self.deliver(block.block_num, &events);
            self.recent.push_back(RecentBlock {
                block_num: block.block_num,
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
        self.have_last = true;
        self.last_num = block_num;
        self.last_id = block_id;
        self.recent.clear();
        self.reset(block_num);
    }
}

/// Whether a filter is to be sent this event (C++ `wants`).
fn wants(filter: &UiEventFilter, event: &CheckedEvent) -> bool {
    if filter.service.value != event.service || !event_matches(event.r#type, filter.mask) {
        return false;
    }
    match &event.audience {
        Audience::Readers(accounts) => filter.user.value != 0 && accounts.contains(&filter.user.value),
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

enum Request {
    Block(Box<PublishedBlock>, Instant, bool),
    HeadIs(BlockNum, Checksum256),
    Subscribe(Arc<dyn UiEventSink>, UiSubscription),
    Unsubscribe(u64),
    Drain(mpsc::Sender<()>),
    Stop,
}

/// The node's UI events (C++ `UiEventHub`): the chain thread's end, and
/// the dispatch thread.
///
/// A hub that was not started keeps nothing.
pub struct UiEventHub {
    tx: mpsc::Sender<Request>,
    rx: Mutex<Option<mpsc::Receiver<Request>>>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    enabled: AtomicBool,
    /// Blocks handed over that the dispatch thread has not taken yet
    waiting: Arc<AtomicUsize>,
    /// Whether a block was dropped since the last one handed over
    lost: AtomicBool,
    /// Whether sockets may subscribe (the HTTP server says).
    pub serve_sockets: AtomicBool,
    pub limits: Arc<EventLimits>,
    pub counters: Arc<Counters>,
}

impl UiEventHub {
    pub fn new(limits: EventLimits) -> Arc<UiEventHub> {
        let (tx, rx) = mpsc::channel();
        Arc::new(UiEventHub {
            tx,
            rx: Mutex::new(Some(rx)),
            thread: Mutex::new(None),
            enabled: AtomicBool::new(false),
            waiting: Arc::new(AtomicUsize::new(0)),
            lost: AtomicBool::new(false),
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
        let mut dispatcher = Dispatcher::new(self.limits.clone(), self.counters.clone());
        let waiting = self.waiting.clone();
        let thread = std::thread::Builder::new()
            .name("ui-events".into())
            .spawn(move || loop {
                let request = if dispatcher.needs_tick() {
                    match rx.recv_timeout(Duration::from_millis(250)) {
                        Ok(request) => Some(request),
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                } else {
                    match rx.recv() {
                        Ok(request) => Some(request),
                        Err(_) => return,
                    }
                };
                let now = Instant::now();
                match request {
                    Some(Request::Block(block, handed_off, lost)) => {
                        waiting.fetch_sub(1, Ordering::SeqCst);
                        dispatcher.block(*block, handed_off, lost, now);
                    }
                    Some(Request::HeadIs(num, id)) => dispatcher.head_is(num, id),
                    Some(Request::Subscribe(sink, subscription)) => dispatcher.subscribe(sink, subscription, now),
                    Some(Request::Unsubscribe(key)) => dispatcher.unsubscribe(key),
                    Some(Request::Drain(done)) => {
                        let _ = done.send(());
                    }
                    Some(Request::Stop) => return,
                    None => {}
                }
                dispatcher.tick(now);
            })
            .expect("the ui-events thread");
        *self.thread.lock().unwrap_or_else(|e| e.into_inner()) = Some(thread);
        self.enabled.store(true, Ordering::SeqCst);
    }

    /// No more are kept. The dispatch thread has ended when this returns.
    pub fn stop(&self) {
        self.enabled.store(false, Ordering::SeqCst);
        let thread = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(thread) = thread {
            let _ = self.tx.send(Request::Stop);
            let _ = thread.join();
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    // ---- chain thread ----

    /// The block is finished and is the head. Never waits: a block that
    /// the dispatch thread has no room for is dropped, and the subscribers
    /// are told to read again when the next one is taken.
    pub fn publish(&self, block: PublishedBlock) {
        if !self.enabled() {
            return;
        }
        if self.waiting.load(Ordering::SeqCst) >= MAX_BLOCKS_WAITING {
            self.lost.store(true, Ordering::SeqCst);
            self.counters.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        self.waiting.fetch_add(1, Ordering::SeqCst);
        let lost = self.lost.swap(false, Ordering::SeqCst);
        if self
            .tx
            .send(Request::Block(Box::new(block), Instant::now(), lost))
            .is_err()
        {
            self.waiting.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// The head is this block, however it got there, and its events were
    /// not seen.
    pub fn head_changed(&self, block_num: BlockNum, block_id: Checksum256) {
        if self.enabled() {
            let _ = self.tx.send(Request::HeadIs(block_num, block_id));
        }
    }

    // ---- any thread ----

    pub fn subscribe(&self, sink: Arc<dyn UiEventSink>, subscription: UiSubscription) {
        if self.enabled() {
            let _ = self.tx.send(Request::Subscribe(sink, subscription));
        }
    }

    /// The sink is going away.
    pub fn unsubscribe(&self, key: u64) {
        if self.enabled() {
            let _ = self.tx.send(Request::Unsubscribe(key));
        }
    }

    /// How many sinks are subscribed now
    pub fn subscribers(&self) -> u32 {
        self.counters.subscribers.load(Ordering::Relaxed)
    }

    /// Returns when the dispatch thread has done everything asked of it so
    /// far (a test, before it looks at what its sinks were given).
    pub fn drain(&self) {
        if !self.enabled() {
            return;
        }
        let (done, wait) = mpsc::channel();
        if self.tx.send(Request::Drain(done)).is_ok() {
            let _ = wait.recv();
        }
    }
}

impl Drop for UiEventHub {
    fn drop(&mut self) {
        self.stop();
    }
}
