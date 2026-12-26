//! UI events a transaction at a time (gofractally/psibase#2389, gap 11):
//! the way from the thread that executes blocks to a subscriber's socket.
//! `../../psinode/UI-EVENTS.md` is the whole pipeline with its latencies.
//!
//! Two ends and nothing shared between them but a channel:
//!
//! * **The executing thread** calls [`Publisher::publish`] once per
//!   transaction, at the point the transaction's events are known (it is
//!   applied in the block being built or executed). The call **only pushes
//!   onto the channel**: it writes to no socket, runs no service code,
//!   takes no lock a subscriber could hold, and does not wait. When the
//!   consumer is too far behind (the bounds below) the transaction's events
//!   are dropped and counted, and the consumer is told with the next thing
//!   it is given: every subscriber is then sent `EventsReset` (it reads
//!   again). Execution is never held back by a subscriber.
//! * **The consumer** ([`run`], the hub's `ui-events` thread) takes the
//!   items in order and has the [`Dispatcher`] frame them and find who is
//!   sent each. A frame leaves through ONE function,
//!   [`send_to_subscriber`]. Whoever owns the sockets is reached there and
//!   nowhere else.
//!
//! What is in the channel, in the order the executing thread put it:
//! transactions' events ([`Item::Transaction`]), the block that became the
//! head ([`Item::Block`]: the block's event follows its transactions'), a
//! block whose events were sent and that will not be the head
//! ([`Item::Abandoned`]), the head as it is after a switch
//! ([`Item::HeadIs`]), and the subscriptions (so that a subscription and
//! the blocks around it are in one order).
//!
//! # No marker for "not final"
//!
//! The owner's decision (2026-12-06): events are sent at once, as each
//! transaction is applied, with no provisional marker and no confirmation;
//! "if a roll back were needed that is just a UI event that tells the
//! front end to requery". That event is `EventsReset`, which exists
//! already. It is sent once per rollback, after the last frame of the
//! block that is taken back and before the first frame of what replaces
//! it, to exactly the sockets that were sent part of that block (a fork
//! switch below the last block delivered resets everyone). The cases are
//! in `Dispatcher::transaction`, `Dispatcher::abandoned` and
//! `Dispatcher::block`.
//!
//! [`Delivery::PerBlock`] is what the node did before (a block's events in
//! one frame per subscription when the block is the head). It is kept, off
//! by default, because it costs nothing: `publish` returns at once and the
//! block's own hand-off carries everything.
//!
//! # Counters
//!
//! Each end counts on a cache line of its own ([`PublisherCounters`],
//! [`ConsumerProgress`]): no counter is written by two threads. What waits
//! in the channel is the difference of the two, read by the publisher.

use crate::block_context::EmittedEvent;
use crate::ui_events::{
    Dispatcher, MarkedOutlet, PublishedBlock, UiEventHub, UiEventSink, UiSubscription,
};
use psibase::{BlockNum, Checksum256};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// How many blocks may wait for the consumer. One more is dropped (and
/// everyone is told to read again).
pub const MAX_BLOCKS_WAITING: u64 = 64;
/// How many transactions' events may wait for the consumer.
pub const MAX_TRANSACTIONS_WAITING: u64 = 4096;
/// How many bytes of events may wait for the consumer (a transaction
/// alone in the channel is taken whatever its size: the block's own limit
/// of events bounds it).
pub const MAX_BYTES_WAITING: u64 = 4 << 20;
/// How many subscriptions (and sockets saying they go) may wait for the
/// consumer. One more subscription is refused: `socketSubscribe` fails and
/// the service closes the socket, which connects again later.
pub const MAX_SUBSCRIPTIONS_WAITING: u64 = 8192;

/// When a subscriber is sent a transaction's events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Delivery {
    /// As each transaction is applied (the default of `psinode-rs`, and
    /// `PSINODE_UI_EVENTS_DELIVERY=transaction`; what a hub is made with).
    PerTransaction = 0,
    /// When the block is the head, the whole block at once (the node as it
    /// was before gap 11: `PSINODE_UI_EVENTS_DELIVERY=block`).
    PerBlock = 1,
}

/// The events of one transaction, as the executing thread hands them over.
#[derive(Debug)]
pub struct TransactionEvents {
    /// The block the transaction is applied in. On a producer that block
    /// is being built and has no id yet.
    pub block_num: BlockNum,
    /// That block's time: its header's, seconds since 1970. It is set when
    /// the block starts.
    pub block_time: u32,
    /// Which transaction of the block (0 is the block's own first
    /// transaction, `startBlock`). Grows within a block; a transaction that
    /// emitted nothing is not published, so numbers can be missing.
    pub tx_index: u32,
    pub tx_id: Checksum256,
    pub events: Vec<EmittedEvent>,
    /// When the executing thread handed them over
    pub handed_off: Instant,
}

/// What the executing thread (and, for subscriptions, whichever thread
/// runs `socketSubscribe`) gives the consumer.
pub enum Item {
    /// `lost`: something before this was dropped because the consumer was
    /// too far behind.
    Transaction(TransactionEvents, bool),
    Block(Box<PublishedBlock>, Instant, bool),
    Abandoned(BlockNum),
    HeadIs(BlockNum, Checksum256),
    /// The node's commit point moved to this block: it is irreversible
    /// (sent only while the hand-off of marked events is on).
    Committed(BlockNum, Checksum256),
    /// The hand-off of marked events is turned on (to this outlet) or off.
    Outlet(Option<Arc<dyn MarkedOutlet>>),
    Subscribe(Arc<dyn UiEventSink>, UiSubscription),
    Unsubscribe(u64),
    Drain(mpsc::Sender<()>),
    Stop,
}

/// What the publishing end did. Written by the executing thread only.
#[derive(Debug, Default)]
#[repr(align(128))]
pub struct PublisherCounters {
    /// Transactions whose events were put in the channel
    pub transactions: AtomicU64,
    /// The bytes of their events
    pub transaction_bytes: AtomicU64,
    /// Blocks put in the channel
    pub blocks: AtomicU64,
    /// Transactions whose events were dropped: the consumer was behind
    pub dropped_transactions: AtomicU64,
    /// Blocks dropped: the consumer was behind
    pub dropped_blocks: AtomicU64,
    /// Blocks said to be abandoned
    pub abandoned: AtomicU64,
}

/// What the threads that subscribe did (whichever thread runs
/// `socketSubscribe`, once per client message: not a hot path, and so one
/// line they share among themselves, apart from the executing thread's).
#[derive(Debug, Default)]
#[repr(align(128))]
pub struct SubscriberCounters {
    /// Subscriptions and departures put in the channel
    pub sent: AtomicU64,
    /// Subscriptions refused: too many were waiting
    pub refused: AtomicU64,
}

/// How far the consumer has come. Written by the consumer only.
#[derive(Debug, Default)]
#[repr(align(128))]
pub struct ConsumerProgress {
    pub transactions: AtomicU64,
    pub transaction_bytes: AtomicU64,
    pub blocks: AtomicU64,
    /// Subscriptions and departures taken
    pub subscriptions: AtomicU64,
    /// Sockets subscribed now
    pub subscribers: AtomicU64,
    /// Frames given to sockets through [`send_to_subscriber`]
    pub frames: AtomicU64,
}

/// The executing thread's end of the channel.
///
/// One thread publishes at a time (the thread that executes blocks; if
/// that ever moves between threads it is serialized outside, as the
/// database's write session is). Subscriptions come from any thread.
pub struct Publisher {
    tx: mpsc::Sender<Item>,
    delivery: AtomicU8,
    /// Whether something was dropped since the last item that was taken.
    /// Touched by the publishing thread only.
    lost: AtomicBool,
    /// Whether the hand-off of marked events is on: whether the executing
    /// thread says where its commit point is. Written by the thread that
    /// turns it on and off (the node's thread for local services), read by
    /// the executing thread.
    outlet_on: AtomicBool,
    pub sent: Arc<PublisherCounters>,
    pub subscriptions: Arc<SubscriberCounters>,
    pub taken: Arc<ConsumerProgress>,
}

/// The channel: the publisher, and what [`run`] reads.
pub fn channel() -> (Publisher, mpsc::Receiver<Item>) {
    let (tx, rx) = mpsc::channel();
    (
        Publisher {
            tx,
            delivery: AtomicU8::new(Delivery::PerTransaction as u8),
            lost: AtomicBool::new(false),
            outlet_on: AtomicBool::new(false),
            sent: Arc::new(PublisherCounters::default()),
            subscriptions: Arc::new(SubscriberCounters::default()),
            taken: Arc::new(ConsumerProgress::default()),
        },
        rx,
    )
}

fn bump(counter: &AtomicU64, by: u64) {
    // One writer per counter: a load and a store, no locked instruction.
    counter.store(
        counter.load(Ordering::Relaxed).wrapping_add(by),
        Ordering::Relaxed,
    );
}

impl Publisher {
    pub fn delivery(&self) -> Delivery {
        if self.delivery.load(Ordering::Relaxed) == Delivery::PerBlock as u8 {
            Delivery::PerBlock
        } else {
            Delivery::PerTransaction
        }
    }
    /// Set before the node executes anything.
    pub fn set_delivery(&self, delivery: Delivery) {
        self.delivery.store(delivery as u8, Ordering::Relaxed);
    }

    /// Whether anybody could be sent a transaction's events: a socket is
    /// subscribed, or a subscription waits in the channel. Three loads of
    /// counters other threads own, and nothing else: what the executing
    /// thread does per transaction when nobody listens.
    pub fn wanted(&self) -> bool {
        self.taken.subscribers.load(Ordering::Relaxed) != 0
            || self.subscriptions.sent.load(Ordering::Relaxed)
                != self.taken.subscriptions.load(Ordering::Relaxed)
    }

    /// The executing thread's call with the events where they lie: copies
    /// them and publishes them if anybody could be sent them
    /// ([`Publisher::wanted`]); otherwise does nothing, allocates nothing,
    /// and says so (`false`): the caller keeps them for the next call, so
    /// that a subscriber that arrives inside the block is still sent the
    /// whole block, in order.
    pub fn publish_if_wanted(
        &self,
        block_num: BlockNum,
        block_time: u32,
        tx_index: u32,
        tx_id: Checksum256,
        events: &[EmittedEvent],
    ) -> bool {
        if !self.wanted() {
            return false;
        }
        self.publish(block_num, block_time, tx_index, tx_id, events.to_vec());
        true
    }

    /// THE call of the executing thread: a transaction was applied in
    /// block `block_num` and these are the events emitted since the last
    /// call for this block. Pushes onto
    /// the channel and returns; never waits. `false`: not taken (the
    /// consumer is too far behind, or there is none); the subscribers are
    /// told to read again.
    pub fn publish(
        &self,
        block_num: BlockNum,
        block_time: u32,
        tx_index: u32,
        tx_id: Checksum256,
        events: Vec<EmittedEvent>,
    ) -> bool {
        let bytes: u64 = events.iter().map(|e| e.event.len() as u64).sum();
        let waiting = self
            .sent
            .transactions
            .load(Ordering::Relaxed)
            .wrapping_sub(self.taken.transactions.load(Ordering::Relaxed));
        let waiting_bytes = self
            .sent
            .transaction_bytes
            .load(Ordering::Relaxed)
            .wrapping_sub(self.taken.transaction_bytes.load(Ordering::Relaxed));
        if waiting >= MAX_TRANSACTIONS_WAITING
            || (waiting != 0 && waiting_bytes + bytes > MAX_BYTES_WAITING)
        {
            self.lost.store(true, Ordering::Relaxed);
            bump(&self.sent.dropped_transactions, 1);
            return false;
        }
        let lost = self.lost.load(Ordering::Relaxed);
        let item = Item::Transaction(
            TransactionEvents {
                block_num,
                block_time,
                tx_index,
                tx_id,
                events,
                handed_off: Instant::now(),
            },
            lost,
        );
        if self.tx.send(item).is_err() {
            return false;
        }
        if lost {
            self.lost.store(false, Ordering::Relaxed);
        }
        bump(&self.sent.transactions, 1);
        bump(&self.sent.transaction_bytes, bytes);
        true
    }

    /// The block is finished and is the head. Never waits: a block the
    /// consumer has no room for is dropped, and the subscribers are told
    /// to read again when the next one is taken.
    pub fn block(&self, block: PublishedBlock) -> bool {
        let waiting = self
            .sent
            .blocks
            .load(Ordering::Relaxed)
            .wrapping_sub(self.taken.blocks.load(Ordering::Relaxed));
        if waiting >= MAX_BLOCKS_WAITING {
            self.lost.store(true, Ordering::Relaxed);
            bump(&self.sent.dropped_blocks, 1);
            return false;
        }
        let lost = self.lost.load(Ordering::Relaxed);
        if self
            .tx
            .send(Item::Block(Box::new(block), Instant::now(), lost))
            .is_err()
        {
            return false;
        }
        if lost {
            self.lost.store(false, Ordering::Relaxed);
        }
        bump(&self.sent.blocks, 1);
        true
    }

    /// A block some of whose transactions were published will not be the
    /// head: the producer gave up the block it was building, or a received
    /// block failed. (Small, and never dropped: it is what makes a
    /// subscriber read again.)
    pub fn abandon(&self, block_num: BlockNum) {
        bump(&self.sent.abandoned, 1);
        let _ = self.tx.send(Item::Abandoned(block_num));
    }

    /// The head is this block, however it got there.
    pub fn head_is(&self, block_num: BlockNum, block_id: Checksum256) {
        let _ = self.tx.send(Item::HeadIs(block_num, block_id));
    }

    /// Turns the hand-off of marked events on or off
    /// ([`crate::ui_events::Outbox`]). In the channel with the blocks: the
    /// outbox keeps the blocks after it and none before.
    pub fn set_outlet(&self, outlet: Option<Arc<dyn MarkedOutlet>>) {
        self.outlet_on.store(outlet.is_some(), Ordering::Relaxed);
        let _ = self.tx.send(Item::Outlet(outlet));
    }

    /// Whether the hand-off of marked events is on.
    pub fn outlet_on(&self) -> bool {
        self.outlet_on.load(Ordering::Relaxed)
    }

    /// The executing thread's commit point moved to this block. With the
    /// hand-off off: one load, nothing else. Never waits. Not sent while
    /// the consumer is as far behind as it may be: the next one says as
    /// much and more (a commit point only rises), and the blocks that are
    /// dropped meanwhile leave the outbox nothing to release.
    pub fn committed(&self, block_num: BlockNum, block_id: Checksum256) {
        if !self.outlet_on()
            || self.blocks_waiting() >= crate::ui_events::marked_bounds::COMMIT_NOT_SAID_BEHIND
        {
            return;
        }
        let _ = self.tx.send(Item::Committed(block_num, block_id));
    }

    fn subscriptions_waiting(&self) -> u64 {
        self.subscriptions
            .sent
            .load(Ordering::Relaxed)
            .wrapping_sub(self.taken.subscriptions.load(Ordering::Relaxed))
    }

    /// `false`: refused, too many subscriptions wait for the consumer
    /// ([`MAX_SUBSCRIPTIONS_WAITING`]). Nothing was queued.
    pub fn subscribe(&self, sink: Arc<dyn UiEventSink>, subscription: UiSubscription) -> bool {
        if self.subscriptions_waiting() >= MAX_SUBSCRIPTIONS_WAITING {
            self.subscriptions.refused.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        // Counted before it is sent: the executing thread publishes from
        // this moment on ([`Publisher::wanted`]).
        self.subscriptions.sent.fetch_add(1, Ordering::Relaxed);
        if self.tx.send(Item::Subscribe(sink, subscription)).is_err() {
            return false;
        }
        true
    }

    /// The socket goes. Over the bound it is not said: the consumer finds
    /// a socket that is gone by itself, at the next block.
    pub fn unsubscribe(&self, socket_id: u64) {
        if self.subscriptions_waiting() >= MAX_SUBSCRIPTIONS_WAITING {
            return;
        }
        self.subscriptions.sent.fetch_add(1, Ordering::Relaxed);
        let _ = self.tx.send(Item::Unsubscribe(socket_id));
    }

    /// Returns when the consumer has done everything asked of it so far.
    pub fn drain(&self) {
        let (done, wait) = mpsc::channel();
        if self.tx.send(Item::Drain(done)).is_ok() {
            let _ = wait.recv();
        }
    }

    pub fn stop(&self) {
        let _ = self.tx.send(Item::Stop);
    }

    /// Blocks handed over that the consumer has not taken yet
    pub fn blocks_waiting(&self) -> u64 {
        self.sent
            .blocks
            .load(Ordering::Relaxed)
            .wrapping_sub(self.taken.blocks.load(Ordering::Relaxed))
    }

    /// Transactions handed over that the consumer has not taken yet
    pub fn transactions_waiting(&self) -> u64 {
        self.sent
            .transactions
            .load(Ordering::Relaxed)
            .wrapping_sub(self.taken.transactions.load(Ordering::Relaxed))
    }
}

/// A block some of whose transactions' events were published while it was
/// not the head yet. Whoever holds it says [`StreamedBlock::published`]
/// when the block is handed over as the head; **dropped without that, it
/// tells the consumer that the block is abandoned** (`EventsReset` to the
/// sockets that were sent part of it). So every way a block ends without
/// becoming the head sends the reset, including ways added later: a
/// producer's block that is aborted or cannot be finished, a received
/// block that fails or is never made the head.
///
/// Made by the block's context at its first publication; it lives on the
/// executing thread.
pub struct StreamedBlock {
    hub: Arc<UiEventHub>,
    block_num: BlockNum,
    published: Cell<bool>,
}

impl StreamedBlock {
    pub fn new(hub: Arc<UiEventHub>, block_num: BlockNum) -> StreamedBlock {
        StreamedBlock {
            hub,
            block_num,
            published: Cell::new(false),
        }
    }
    pub fn block_num(&self) -> BlockNum {
        self.block_num
    }
    /// The block was handed to the hub as the head.
    pub fn published(self) {
        self.published.set(true);
    }
}

impl Drop for StreamedBlock {
    fn drop(&mut self) {
        if !self.published.get() {
            self.hub.abandon(self.block_num);
        }
    }
}

/// THE one function through which a frame (a packed `EventSocketMessage`)
/// reaches a subscriber. Called on the consumer's thread, never on the
/// executing thread. `false`: the socket cannot take it (it is too far
/// behind); nothing was queued, and the caller ends the subscription.
///
/// Today a socket is reached through the sink it gave when it subscribed
/// (`socket`, whose key is `socket_id`), which queues the frame for the
/// connection's own thread. Whoever owns the sockets later is reached by
/// changing this body, and nothing else.
pub fn send_to_subscriber(socket: &dyn UiEventSink, socket_id: u64, frame: Vec<u8>) -> bool {
    debug_assert_eq!(socket.ui_key(), socket_id);
    socket.ui_message(frame)
}

/// The consumer: takes what the executing thread published, in order, and
/// has the dispatcher frame and send it. Returns when told to stop or when
/// the publisher is gone.
pub fn run(rx: mpsc::Receiver<Item>, mut dispatcher: Dispatcher, progress: Arc<ConsumerProgress>) {
    loop {
        let item = if dispatcher.needs_tick() {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(item) => Some(item),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(item) => Some(item),
                Err(_) => return,
            }
        };
        let now = Instant::now();
        match item {
            Some(Item::Transaction(transaction, lost)) => {
                bump(&progress.transactions, 1);
                bump(
                    &progress.transaction_bytes,
                    transaction
                        .events
                        .iter()
                        .map(|e| e.event.len() as u64)
                        .sum(),
                );
                dispatcher.transaction(transaction, lost, now);
            }
            Some(Item::Block(block, handed_off, lost)) => {
                bump(&progress.blocks, 1);
                dispatcher.block(*block, handed_off, lost, now);
            }
            Some(Item::Abandoned(block_num)) => dispatcher.abandoned(block_num),
            Some(Item::HeadIs(num, id)) => dispatcher.head_is(num, id),
            Some(Item::Committed(num, id)) => dispatcher.committed(num, id),
            Some(Item::Outlet(outlet)) => dispatcher.set_outlet(outlet),
            Some(Item::Subscribe(sink, subscription)) => {
                dispatcher.subscribe(sink, subscription, now);
                // (the count of sockets first: there is no moment at which
                // the executing thread sees neither)
                progress
                    .subscribers
                    .store(dispatcher.subscribers() as u64, Ordering::Relaxed);
                bump(&progress.subscriptions, 1);
            }
            Some(Item::Unsubscribe(key)) => {
                dispatcher.unsubscribe(key);
                bump(&progress.subscriptions, 1);
            }
            Some(Item::Drain(done)) => {
                let _ = done.send(());
            }
            Some(Item::Stop) => return,
            None => {}
        }
        dispatcher.tick(now);
        progress
            .frames
            .store(dispatcher.frames(), Ordering::Relaxed);
        progress
            .subscribers
            .store(dispatcher.subscribers() as u64, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_events::{
        Counters, EventAudience, EventKey, EventLimits, EventReaders, EventSocketMessage,
        EventsReset, UiEvent, UiEventBody, UiEventFilter, UiEventHub, BLOCK_EVENT_BIT,
    };
    use psibase::AccountNumber;
    use std::sync::Mutex;
    use std::thread::ThreadId;

    fn account(name: &str) -> AccountNumber {
        name.parse().unwrap()
    }

    /// A socket that keeps what it is given, and on which thread.
    #[derive(Default)]
    struct Capture {
        key: u64,
        messages: Mutex<Vec<Vec<u8>>>,
        threads: Mutex<Vec<ThreadId>>,
        closed: Mutex<Option<(u16, &'static str, bool)>>,
        /// Held by a test: the socket does not return from a message
        gate: Mutex<()>,
    }
    impl UiEventSink for Capture {
        fn ui_key(&self) -> u64 {
            self.key
        }
        fn ui_message(&self, data: Vec<u8>) -> bool {
            let _held = self.gate.lock().unwrap();
            self.threads
                .lock()
                .unwrap()
                .push(std::thread::current().id());
            self.messages.lock().unwrap().push(data);
            true
        }
        fn ui_backlog(&self) -> usize {
            0
        }
        fn ui_close(&self, code: u16, reason: &'static str, drop_pending: bool) {
            *self.closed.lock().unwrap() = Some((code, reason, drop_pending));
        }
        fn ui_alive(&self) -> bool {
            true
        }
    }
    fn sink(key: u64) -> Arc<Capture> {
        Arc::new(Capture {
            key,
            ..Default::default()
        })
    }

    /// What a socket was sent, readably: `5:a,b` is an `EventsOfBlock` of
    /// block 5 with the events a and b (`#` is the block's own event),
    /// `reset 4` an `EventsReset`, `subscribed 4` an `EventsSubscribed`.
    fn sent(sink: &Capture) -> Vec<String> {
        std::mem::take(&mut *sink.messages.lock().unwrap())
            .iter()
            .map(|m| {
                assert!(psio::validate_pssz::<EventSocketMessage>(m).is_ok());
                match psio::from_pssz::<EventSocketMessage>(m).unwrap() {
                    EventSocketMessage::EventsOfBlock(e) => format!(
                        "{}:{}",
                        e.block,
                        e.events
                            .iter()
                            .map(|b| {
                                let b = b.decode().unwrap();
                                if b.r#type & BLOCK_EVENT_BIT != 0 {
                                    "#".to_string()
                                } else {
                                    String::from_utf8_lossy(&b.data).into_owned()
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(",")
                    ),
                    EventSocketMessage::EventsReset(EventsReset { block }) => {
                        format!("reset {block}")
                    }
                    EventSocketMessage::EventsSubscribed(s) => format!("subscribed {}", s.block),
                    EventSocketMessage::EventsGap(g) => format!("gap {}", g.oldest),
                    EventSocketMessage::QueryResult(_) => "result".to_string(),
                }
            })
            .collect()
    }

    /// A public event of `service`, or one for `reader` alone.
    fn event(service: &str, data: &str, reader: Option<&str>) -> EmittedEvent {
        let audience = match reader {
            Some(reader) => EventAudience::EventReaders(EventReaders {
                accounts: vec![account(reader)],
            }),
            None => EventAudience::EventKey(EventKey { key: [0; 32] }),
        };
        let body = UiEventBody {
            service: AccountNumber::default(),
            r#type: 1,
            data: data.as_bytes().to_vec(),
        };
        EmittedEvent {
            service: account(service),
            kind: 0,
            event: psio::to_pssz(&UiEvent {
                audience,
                body: psio::pssz::Nested::new(&body).unwrap(),
            }),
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
    fn transaction(block_num: u32, tx_index: u32, events: Vec<EmittedEvent>) -> TransactionEvents {
        TransactionEvents {
            block_num,
            // (as `block`: the time of block n is n seconds)
            block_time: block_num,
            tx_index,
            tx_id: id(1000 * block_num + tx_index),
            events,
            handed_off: Instant::now(),
        }
    }
    fn filter(service: &str, mask: u64, user: &str, sub: u32) -> UiEventFilter {
        UiEventFilter {
            service: account(service),
            mask,
            user: if user.is_empty() {
                AccountNumber::default()
            } else {
                account(user)
            },
            sub,
            from: 0,
        }
    }
    const ALL: u64 = !BLOCK_EVENT_BIT;
    const BLOCKS: u64 = (1 << 56) | BLOCK_EVENT_BIT;

    fn dispatcher() -> (Dispatcher, Arc<Counters>) {
        let limits = EventLimits::default();
        limits.lag_budget_ms.store(u32::MAX, Ordering::Relaxed);
        let counters = Arc::new(Counters::default());
        (
            Dispatcher::new(Arc::new(limits), counters.clone()),
            counters,
        )
    }
    fn subscribe(d: &mut Dispatcher, sink: &Arc<Capture>, filters: Vec<UiEventFilter>) {
        d.subscribe(sink.clone(), UiSubscription { filters }, Instant::now());
    }
    fn tx(d: &mut Dispatcher, block_num: u32, tx_index: u32, events: Vec<EmittedEvent>) {
        d.transaction(
            transaction(block_num, tx_index, events),
            false,
            Instant::now(),
        );
    }
    fn head(d: &mut Dispatcher, block: PublishedBlock) {
        let now = Instant::now();
        d.block(block, now, false, now);
    }
    /// The block that is the head when a test begins.
    fn start(d: &mut Dispatcher, n: u32) {
        d.head_is(n, id(n));
    }

    #[test]
    fn a_frame_per_transaction_in_transaction_order_and_blocks_in_order() {
        let (mut d, counters) = dispatcher();
        start(&mut d, 4);
        let s = sink(1);
        subscribe(
            &mut d,
            &s,
            vec![
                filter("tokens", ALL, "", 1),
                filter("transact", BLOCKS, "", 2),
            ],
        );
        assert_eq!(sent(&s), ["subscribed 4"]);

        // Block 5 as it is built: each transaction's events when it is
        // applied, with the number of the block
        let (a, b, c) = (
            event("tokens", "a", None),
            event("tokens", "b", None),
            event("tokens", "c", None),
        );
        tx(&mut d, 5, 1, vec![a.clone(), b.clone()]);
        assert_eq!(sent(&s), ["5:a,b"]);
        assert_eq!(d.open_block(), Some(5));
        // (a transaction that emitted nothing is not published: index 2)
        tx(&mut d, 5, 3, vec![c.clone()]);
        assert_eq!(sent(&s), ["5:c"]);
        // The block is the head: nothing is sent twice; the block's own
        // event is what is left
        head(&mut d, block(5, vec![a, b, c]));
        assert_eq!(sent(&s), ["5:#"]);
        assert_eq!(d.open_block(), None);
        assert_eq!(d.recent_blocks(), 1);

        // The next block, and one that is delivered whole (its
        // transactions were not published: a block of a catch-up run)
        tx(&mut d, 6, 1, vec![event("tokens", "d", None)]);
        head(&mut d, block(6, vec![event("tokens", "d", None)]));
        head(
            &mut d,
            block(
                7,
                vec![event("tokens", "e", None), event("tokens", "f", None)],
            ),
        );
        assert_eq!(sent(&s), ["6:d", "6:#", "7:e,f", "7:#"]);
        // A block of which only the beginning was handed over a transaction
        // at a time (nobody was subscribed when its later transactions were
        // applied: the executing thread does nothing then): the rest comes
        // when the block is the head, once, in order
        tx(&mut d, 8, 1, vec![event("tokens", "g", None)]);
        head(
            &mut d,
            block(
                8,
                vec![
                    event("tokens", "g", None),
                    event("tokens", "h", None),
                    event("tokens", "i", None),
                ],
            ),
        );
        assert_eq!(sent(&s), ["8:g", "8:h,i", "8:#"]);
        assert_eq!(counters.resets.load(Ordering::Relaxed), 0);
        assert_eq!(counters.abandoned.load(Ordering::Relaxed), 0);
        assert_eq!(counters.transactions.load(Ordering::Relaxed), 4);
        // Each event was checked and counted once (9 of services, 4 blocks)
        assert_eq!(counters.events.load(Ordering::Relaxed), 13);
    }

    #[test]
    fn two_subscribers_with_different_filters() {
        let (mut d, _) = dispatcher();
        start(&mut d, 4);
        let (alice, bob) = (sink(1), sink(2));
        subscribe(&mut d, &alice, vec![filter("tokens", ALL, "alice", 1)]);
        subscribe(
            &mut d,
            &bob,
            vec![
                filter("tokens", ALL, "bob", 1),
                filter("symbol", ALL, "bob", 2),
            ],
        );
        sent(&alice);
        sent(&bob);
        tx(
            &mut d,
            5,
            1,
            vec![
                event("tokens", "to-alice", Some("alice")),
                event("tokens", "public", None),
                event("symbol", "sym", None),
                event("tokens", "to-bob", Some("bob")),
            ],
        );
        assert_eq!(sent(&alice), ["5:to-alice,public"]);
        // (one frame per subscription of a socket)
        let mut frames = sent(&bob);
        frames.sort();
        assert_eq!(frames, ["5:public,to-bob", "5:sym"]);
        // A transaction with nothing for a subscriber is no frame for it
        tx(&mut d, 5, 2, vec![event("symbol", "sym2", None)]);
        assert!(sent(&alice).is_empty());
        assert_eq!(sent(&bob), ["5:sym2"]);
    }

    #[test]
    fn an_abandoned_block_is_one_reset_to_those_that_were_sent_part_of_it() {
        let (mut d, counters) = dispatcher();
        start(&mut d, 4);
        let (tokens, symbol) = (sink(1), sink(2));
        subscribe(&mut d, &tokens, vec![filter("tokens", ALL, "", 1)]);
        subscribe(&mut d, &symbol, vec![filter("symbol", ALL, "", 1)]);
        sent(&tokens);
        sent(&symbol);
        // The producer builds block 5 and gives it up after two
        // transactions (it lost its place, or could not finish the block)
        tx(&mut d, 5, 1, vec![event("tokens", "a", None)]);
        tx(&mut d, 5, 2, vec![event("tokens", "b", None)]);
        d.abandoned(5);
        // One reset, not one per transaction; after the block's last frame.
        // "Your subscriptions continue with the blocks after 4."
        assert_eq!(sent(&tokens), ["5:a", "5:b", "reset 4"]);
        // A socket that was sent nothing of it has nothing to take back
        assert!(sent(&symbol).is_empty());
        assert_eq!(counters.abandoned.load(Ordering::Relaxed), 1);
        assert_eq!(counters.resets.load(Ordering::Relaxed), 1);
        // Saying it twice says nothing more
        d.abandoned(5);
        assert!(sent(&tokens).is_empty());
        // What replaces it: block 5 again, another block
        tx(&mut d, 5, 1, vec![event("tokens", "c", None)]);
        head(&mut d, block(5, vec![event("tokens", "c", None)]));
        assert_eq!(sent(&tokens), ["5:c"]);
        assert_eq!(counters.resets.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_block_given_up_without_a_word_is_reset_before_what_replaces_it() {
        let (mut d, counters) = dispatcher();
        start(&mut d, 4);
        let s = sink(1);
        subscribe(&mut d, &s, vec![filter("tokens", ALL, "", 1)]);
        sent(&s);
        // Block 5 is begun again (nobody said the first was abandoned):
        // the transaction index does not go on
        tx(&mut d, 5, 1, vec![event("tokens", "a", None)]);
        tx(&mut d, 5, 2, vec![event("tokens", "b", None)]);
        tx(&mut d, 5, 1, vec![event("tokens", "c", None)]);
        assert_eq!(sent(&s), ["5:a", "5:b", "reset 4", "5:c"]);
        // Another block becomes the head in its place, and it cannot be
        // the one in progress: it has fewer events than were handed over.
        // (A block of the same number with as many or more is told apart
        // by what says that the first was abandoned, `StreamedBlock`.)
        head(&mut d, block(5, vec![]));
        assert_eq!(sent(&s), ["reset 4"]);
        assert_eq!(counters.abandoned.load(Ordering::Relaxed), 2);
        // The node goes on to another block number with one open
        tx(&mut d, 6, 1, vec![event("tokens", "d", None)]);
        tx(&mut d, 7, 1, vec![event("tokens", "e", None)]);
        assert_eq!(sent(&s), ["6:d", "reset 5", "7:e"]);
    }

    #[test]
    fn a_fork_switch_below_the_last_block_delivered_resets_everyone_once_and_first() {
        let (mut d, counters) = dispatcher();
        start(&mut d, 4);
        let (tokens, symbol) = (sink(1), sink(2));
        subscribe(&mut d, &tokens, vec![filter("tokens", ALL, "", 1)]);
        subscribe(&mut d, &symbol, vec![filter("symbol", ALL, "", 1)]);
        sent(&tokens);
        sent(&symbol);
        tx(&mut d, 5, 1, vec![event("tokens", "a", None)]);
        head(&mut d, block(5, vec![event("tokens", "a", None)]));
        tx(&mut d, 6, 1, vec![event("tokens", "b", None)]);
        head(&mut d, block(6, vec![event("tokens", "b", None)]));
        assert_eq!(sent(&tokens), ["5:a", "6:b"]);
        // The chain goes another way from block 4: another block 5 is
        // executed. Everyone holds state of the blocks taken back, whether
        // or not they were sent an event of them: everyone reads again,
        // before the first frame of the other fork.
        tx(&mut d, 5, 1, vec![event("tokens", "a2", None)]);
        assert_eq!(sent(&tokens), ["reset 4", "5:a2"]);
        assert_eq!(sent(&symbol), ["reset 4"]);
        assert_eq!(d.recent_blocks(), 0);
        // The other block 5 is the head: no second reset
        let mut other = block(5, vec![event("tokens", "a2", None)]);
        other.block_id = id(500);
        head(&mut d, other);
        let mut next = block(6, vec![]);
        next.previous = id(500);
        next.block_id = id(600);
        head(&mut d, next);
        assert!(sent(&tokens).is_empty());
        assert!(sent(&symbol).is_empty());
        assert_eq!(counters.resets.load(Ordering::Relaxed), 2);

        // A fork whose blocks emitted nothing is seen when its block is
        // the head: the block before it is not the one delivered last
        let mut far = block(6, vec![event("symbol", "s", None)]);
        far.previous = id(501);
        far.block_id = id(601);
        head(&mut d, far);
        assert_eq!(sent(&tokens), ["reset 5"]);
        assert_eq!(sent(&symbol), ["reset 5", "6:s"]);

        // A head that is reached without executing (a fork switched back
        // to) while a block is in progress: everyone, once
        tx(&mut d, 7, 1, vec![event("tokens", "c", None)]);
        d.head_is(6, id(600));
        assert_eq!(sent(&tokens), ["7:c", "reset 6"]);
        assert_eq!(sent(&symbol), ["reset 6"]);
        assert_eq!(d.open_block(), None);
    }

    #[test]
    fn a_subscription_made_inside_a_block_is_sent_what_went_before_in_it() {
        let (mut d, _) = dispatcher();
        start(&mut d, 4);
        let early = sink(1);
        subscribe(&mut d, &early, vec![filter("tokens", ALL, "", 1)]);
        sent(&early);
        tx(
            &mut d,
            5,
            1,
            vec![event("tokens", "a", None), event("symbol", "s", None)],
        );
        tx(&mut d, 5, 2, vec![event("tokens", "b", None)]);
        // "The events of every block after 4 follow": block 5 is one
        let late = sink(2);
        subscribe(&mut d, &late, vec![filter("tokens", ALL, "", 9)]);
        assert_eq!(sent(&late), ["subscribed 4", "5:a,b"]);
        tx(&mut d, 5, 3, vec![event("tokens", "c", None)]);
        assert_eq!(sent(&late), ["5:c"]);
        // The socket names its subscription again with one more service
        // (x-events gives all of a socket's filters each time): only what
        // the new filter adds is sent of the block so far
        subscribe(
            &mut d,
            &late,
            vec![filter("tokens", ALL, "", 9), filter("symbol", ALL, "", 9)],
        );
        assert_eq!(sent(&late), ["5:s"]);
        // It was sent part of the block: it is told if the block goes
        d.abandoned(5);
        assert_eq!(sent(&late), ["reset 4"]);
        assert_eq!(sent(&early), ["5:a", "5:b", "5:c", "reset 4"]);
        // A subscription that starts after the block in progress (its
        // query was answered at that block) is sent nothing of it
        tx(&mut d, 5, 1, vec![event("tokens", "d", None)]);
        let after = sink(3);
        let mut f = filter("tokens", ALL, "", 4);
        f.from = 6;
        subscribe(&mut d, &after, vec![f]);
        tx(&mut d, 5, 2, vec![event("tokens", "e", None)]);
        assert!(sent(&after).is_empty());
    }

    #[test]
    fn publish_only_pushes_onto_the_channel() {
        // The publisher alone, with nobody reading: every call returns,
        // and what it did is one item in the channel and its own counters
        let (publisher, rx) = channel();
        for i in 0..100u32 {
            assert!(publisher.publish(5, 5, i, id(i), vec![event("tokens", "x", None)]));
        }
        assert_eq!(publisher.sent.transactions.load(Ordering::Relaxed), 100);
        assert_eq!(publisher.transactions_waiting(), 100);
        assert_eq!(publisher.taken.frames.load(Ordering::Relaxed), 0);
        let mut items = 0;
        while let Ok(item) = rx.try_recv() {
            assert!(
                matches!(item, Item::Transaction(ref t, false) if t.block_num == 5 && t.tx_index == items)
            );
            items += 1;
        }
        assert_eq!(items, 100);

        // With the hub: the socket is given its frames on the hub's
        // thread, never on the thread that publishes
        let hub = UiEventHub::new(EventLimits::default());
        hub.limits.lag_budget_ms.store(u32::MAX, Ordering::Relaxed);
        hub.start();
        let s = sink(1);
        hub.head_changed(4, id(4));
        // The socket does not return from its first message: the
        // publishing thread is not kept by it
        let held = s.gate.lock().unwrap();
        hub.subscribe(
            s.clone(),
            UiSubscription {
                filters: vec![filter("tokens", ALL, "", 1)],
            },
        );
        let before = Instant::now();
        for i in 1..=50u32 {
            hub.publish_transaction(5, 5, i, id(i), &vec![event("tokens", &i.to_string(), None)]);
        }
        hub.publish(block(
            5,
            (1..=50u32)
                .map(|i| event("tokens", &i.to_string(), None))
                .collect(),
        ));
        assert!(before.elapsed() < Duration::from_secs(2));
        assert!(s.messages.lock().unwrap().is_empty());
        assert_eq!(hub.stream().sent.transactions.load(Ordering::Relaxed), 50);
        drop(held);
        hub.drain();
        let here = std::thread::current().id();
        let threads = std::mem::take(&mut *s.threads.lock().unwrap());
        assert_eq!(threads.len(), 51);
        assert!(threads.iter().all(|t| *t != here && *t == threads[0]));
        let frames = sent(&s);
        assert_eq!(frames[0], "subscribed 4");
        assert_eq!(
            frames[1..],
            (1..=50).map(|i| format!("5:{i}")).collect::<Vec<_>>()
        );
        assert_eq!(hub.stream().taken.frames.load(Ordering::Relaxed), 51);
        assert_eq!(hub.stream().transactions_waiting(), 0);
        hub.stop();
    }

    #[test]
    fn the_queue_is_bounded_and_what_is_dropped_is_a_reset() {
        let hub = UiEventHub::new(EventLimits::default());
        hub.limits.lag_budget_ms.store(u32::MAX, Ordering::Relaxed);
        hub.start();
        let s = sink(1);
        hub.head_changed(4, id(4));
        hub.subscribe(
            s.clone(),
            UiSubscription {
                filters: vec![filter("tokens", ALL, "", 1)],
            },
        );
        hub.drain();
        assert_eq!(sent(&s), ["subscribed 4"]);
        // The consumer stops in the socket at the first transaction's
        // frame. The executing thread goes on: it is never made to wait,
        // and what it may leave waiting is bounded.
        let held = s.gate.lock().unwrap();
        let all = MAX_TRANSACTIONS_WAITING as u32 + 1000;
        let started = Instant::now();
        for i in 1..=all {
            hub.publish_transaction(5, 5, i, id(i), &vec![event("tokens", &i.to_string(), None)]);
            // The consumer is in the socket with the first before the rest
            // come: taken later, it would make room after the first loss,
            // and the one let in then is not delivered either.
            while i == 1 && hub.stream().taken.transactions.load(Ordering::Relaxed) == 0 {
                std::thread::yield_now();
            }
        }
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        let stream = hub.stream();
        let dropped = stream.sent.dropped_transactions.load(Ordering::Relaxed);
        // (the consumer holds one)
        assert_eq!(dropped, 999);
        assert!(stream.transactions_waiting() <= MAX_TRANSACTIONS_WAITING);
        assert_eq!(
            stream.sent.transactions.load(Ordering::Relaxed) + dropped,
            u64::from(all)
        );
        // The block ends and is the head. The socket reads again; the
        // next block begins
        hub.publish(block(5, vec![]));
        drop(held);
        hub.drain();
        hub.publish_transaction(6, 6, 1, id(1), &vec![event("tokens", "six", None)]);
        hub.publish(block(6, vec![event("tokens", "six", None)]));
        hub.drain();
        let frames = sent(&s);
        // What was taken before the gap, in order; then nothing more of
        // block 5; at the block's end the marker: read again, as of block
        // 5; then block 6 as usual
        let taken = (all as u64 - dropped) as usize;
        assert_eq!(frames.len(), taken + 2);
        assert_eq!(
            frames[..taken],
            (1..=taken).map(|i| format!("5:{i}")).collect::<Vec<_>>()
        );
        assert_eq!(frames[taken..], ["reset 5", "6:six"]);
        assert!(s.closed.lock().unwrap().is_none());

        // By bytes as well: large events with the consumer stopped
        let held = s.gate.lock().unwrap();
        let large = "z".repeat(2000);
        let mut accepted = 0u64;
        for i in 1..=4000u32 {
            if stream.publish(7, 7, i, id(i), vec![event("tokens", &large, None)]) {
                accepted += 1;
            }
        }
        assert!(
            accepted < 4000 && accepted * 2000 <= MAX_BYTES_WAITING + 4096,
            "{accepted}"
        );
        drop(held);
        hub.drain();
        hub.stop();
    }

    #[test]
    fn subscriptions_waiting_are_bounded_and_one_more_is_refused() {
        let hub = UiEventHub::new(EventLimits::default());
        hub.limits.lag_budget_ms.store(u32::MAX, Ordering::Relaxed);
        hub.start();
        let stream = hub.stream();
        assert!(!stream.wanted());
        // The consumer stops in the first socket's `EventsSubscribed`
        let first = sink(1);
        let held = first.gate.lock().unwrap();
        let subscription = || UiSubscription {
            filters: vec![filter("tokens", ALL, "", 1)],
        };
        assert!(hub.subscribe(first.clone(), subscription()));
        // A subscription that waits counts as somebody listening
        assert!(stream.wanted());
        let mut taken = 1u64;
        let mut refused = 0u64;
        for key in 2..2 + MAX_SUBSCRIPTIONS_WAITING + 100 {
            if hub.subscribe(sink(key), subscription()) {
                taken += 1;
            } else {
                refused += 1;
            }
        }
        // (the consumer holds the first, or has not taken it yet)
        assert!(
            (MAX_SUBSCRIPTIONS_WAITING..=MAX_SUBSCRIPTIONS_WAITING + 1).contains(&taken),
            "{taken}"
        );
        assert_eq!(
            refused,
            stream.subscriptions.refused.load(Ordering::Relaxed)
        );
        assert!(refused >= 100, "{refused}");
        // A socket that goes is not queued over the bound either
        let before = stream.subscriptions.sent.load(Ordering::Relaxed);
        hub.unsubscribe(7);
        assert_eq!(stream.subscriptions.sent.load(Ordering::Relaxed), before);
        drop(held);
        hub.drain();
        assert_eq!(
            u64::from(hub.subscribers()),
            taken.min(u64::from(
                hub.limits.max_subscribers.load(Ordering::Relaxed)
            ))
        );
        // Room again
        assert!(hub.subscribe(sink(1_000_000), subscription()));
        hub.stop();
    }

    #[test]
    fn a_streamed_block_dropped_unpublished_says_abandoned() {
        let hub = UiEventHub::new(EventLimits::default());
        hub.limits.lag_budget_ms.store(u32::MAX, Ordering::Relaxed);
        hub.start();
        let s = sink(1);
        hub.head_changed(4, id(4));
        hub.subscribe(
            s.clone(),
            UiSubscription {
                filters: vec![filter("tokens", ALL, "", 1)],
            },
        );
        hub.publish_transaction(5, 5, 1, id(1), &vec![event("tokens", "a", None)]);
        let guard = StreamedBlock::new(hub.clone(), 5);
        assert_eq!(guard.block_num(), 5);
        drop(guard);
        hub.drain();
        assert_eq!(sent(&s), ["subscribed 4", "5:a", "reset 4"]);
        assert_eq!(hub.stream().sent.abandoned.load(Ordering::Relaxed), 1);
        // Published: nothing is said
        hub.publish_transaction(5, 5, 1, id(2), &vec![event("tokens", "b", None)]);
        let guard = StreamedBlock::new(hub.clone(), 5);
        hub.publish(block(5, vec![event("tokens", "b", None)]));
        guard.published();
        hub.drain();
        assert_eq!(sent(&s), ["5:b"]);
        assert_eq!(hub.stream().sent.abandoned.load(Ordering::Relaxed), 1);
        hub.stop();
    }

    #[test]
    fn a_block_at_a_time_is_still_there_as_a_setting() {
        let hub = UiEventHub::new(EventLimits::default());
        hub.limits.lag_budget_ms.store(u32::MAX, Ordering::Relaxed);
        assert_eq!(hub.delivery(), Delivery::PerTransaction);
        hub.set_delivery(Delivery::PerBlock);
        hub.start();
        assert!(!hub.per_transaction());
        let s = sink(1);
        hub.head_changed(4, id(4));
        hub.subscribe(
            s.clone(),
            UiSubscription {
                filters: vec![filter("tokens", ALL, "", 1)],
            },
        );
        hub.publish_transaction(5, 5, 1, id(1), &vec![event("tokens", "a", None)]);
        hub.abandon(5);
        hub.drain();
        assert_eq!(sent(&s), ["subscribed 4"]);
        assert_eq!(hub.stream().sent.transactions.load(Ordering::Relaxed), 0);
        hub.publish(block(
            5,
            vec![event("tokens", "a", None), event("tokens", "b", None)],
        ));
        hub.drain();
        assert_eq!(sent(&s), ["5:a,b"]);
        hub.stop();
    }
}
