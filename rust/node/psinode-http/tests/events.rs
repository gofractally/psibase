//! UI events over a real WebSocket (plan T27, gofractally/psibase#2389):
//! the node-local service `x-events` of the C++ packages, unchanged, on
//! this node: `GET /subscribe` upgrades, the client's packed
//! `EventSocketRequest` reaches `socketSubscribe`, and what the node's
//! event hub is handed for a block arrives as the packed
//! `EventSocketMessage`s a C++ node writes.
//!
//! The chain's side is played by the test: it hands the hub blocks
//! (`UiEventHub::publish`), as the fork database does when a block becomes
//! the head.
//!
//! Without the packages the tests print SKIPPED; under `PSINODE_REQUIRE=1`
//! they fail.

mod support;
use psibase::AccountNumber;
use psinode_native::block_context::EmittedEvent;
use psinode_native::ui_events::{
    EventLimits, EventSocketMessage, PublishedBlock, UiEventHub, BLOCK_EVENT_BIT, CLOSE_POLICY,
    CLOSE_TRY_AGAIN_LATER,
};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::{Setup, TestNode, ROOT};

// `packages/local/XEvents/include/services/local/XEvents.hpp`
#[derive(psio::PsszPack)]
struct EventFilterRequest {
    service: AccountNumber,
    mask: Option<u64>,
    kinds: Option<u8>,
}
#[allow(non_snake_case)]
#[derive(psio::PsszPack)]
struct EventQueryRequest {
    sub: u32,
    service: AccountNumber,
    target: String,
    method: Option<String>,
    contentType: Option<String>,
    body: Option<String>,
    mask: Option<u64>,
    kinds: Option<u8>,
}
#[derive(psio::PsszPack, Default)]
struct EventSocketRequest {
    token: Option<String>,
    unsubscribe: Option<Vec<AccountNumber>>,
    subscribe: Option<Vec<EventFilterRequest>>,
    query: Option<EventQueryRequest>,
}

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

/// A node, with an event hub if `limits` says so.
fn events_node(
    name: &str,
    limits: Option<EventLimits>,
) -> Option<(TestNode, Option<Arc<UiEventHub>>)> {
    let node = TestNode::start(name, Setup::default())?;
    let hub = limits.map(|limits| {
        let hub = UiEventHub::new(limits);
        hub.serve_sockets.store(true, Ordering::Relaxed);
        hub.start();
        let given = hub.clone();
        node.on_node(move |node| *node.system.ui_events.borrow_mut() = Some(given));
        hub
    });
    Some((node, hub))
}

struct Ws {
    stream: UnixStream,
    buf: Vec<u8>,
}

const BINARY: u8 = 2;
const CLOSE: u8 = 8;

impl Ws {
    fn connect(node: &TestNode) -> Ws {
        let mut stream = node.connect();
        stream
            .write_all(
                format!(
                    "GET /subscribe HTTP/1.1\r\nHost: x-events.{ROOT}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                     Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
                )
                .as_bytes(),
            )
            .unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            assert_eq!(
                stream.read(&mut byte).unwrap(),
                1,
                "the handshake reply ended early"
            );
            head.push(byte[0]);
        }
        let head = String::from_utf8(head).unwrap();
        assert!(
            head.starts_with("HTTP/1.1 101 Switching Protocols\r\n"),
            "{head}"
        );
        Ws {
            stream,
            buf: Vec::new(),
        }
    }

    fn send(&mut self, request: &EventSocketRequest) {
        let payload = psio::to_pssz(request);
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        let mut frame = vec![0x80 | BINARY];
        match payload.len() {
            n if n < 126 => frame.push(0x80 | n as u8),
            n => {
                frame.push(0x80 | 126);
                frame.extend_from_slice(&(n as u16).to_be_bytes());
            }
        }
        frame.extend_from_slice(&mask);
        frame.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        self.stream.write_all(&frame).unwrap();
    }

    fn subscribe(&mut self, services: &[(&str, Option<u64>)]) {
        self.send(&EventSocketRequest {
            subscribe: Some(
                services
                    .iter()
                    .map(|(service, mask)| EventFilterRequest {
                        service: account(service),
                        mask: *mask,
                        kinds: None,
                    })
                    .collect(),
            ),
            ..Default::default()
        });
    }

    fn need(&mut self, n: usize) -> Option<Vec<u8>> {
        let mut chunk = [0u8; 65536];
        while self.buf.len() < n {
            match self.stream.read(&mut chunk) {
                Ok(0) | Err(_) => return None,
                Ok(read) => self.buf.extend_from_slice(&chunk[..read]),
            }
        }
        Some(self.buf.drain(..n).collect())
    }

    /// One message, or a control frame; `None` when the stream ends (or
    /// nothing came within the read timeout, if one is set).
    fn recv(&mut self) -> Option<(u8, Vec<u8>)> {
        let mut opcode = 0;
        let mut payload = Vec::new();
        loop {
            let head = self.need(2)?;
            let len = match head[1] & 0x7f {
                126 => u16::from_be_bytes(self.need(2)?.try_into().unwrap()) as usize,
                127 => u64::from_be_bytes(self.need(8)?.try_into().unwrap()) as usize,
                n => n as usize,
            };
            let data = self.need(len)?;
            let op = head[0] & 0x0f;
            if op >= 8 {
                return Some((op, data));
            }
            if op != 0 {
                opcode = op;
            }
            payload.extend_from_slice(&data);
            if head[0] & 0x80 != 0 {
                return Some((opcode, payload));
            }
        }
    }

    /// The next message of the node's, unpacked.
    fn message(&mut self) -> EventSocketMessage {
        let (opcode, payload) = self.recv().expect("a message");
        assert_eq!(opcode, BINARY, "{payload:?}");
        assert!(psio::validate_pssz::<EventSocketMessage>(&payload).is_ok());
        psio::from_pssz(&payload).unwrap()
    }

    /// (block, [(service, type, data)]) of the next message, which is the
    /// events of a block.
    fn events(&mut self) -> (u32, u32, Vec<(String, u64, Vec<u8>)>) {
        match self.message() {
            EventSocketMessage::EventsOfBlock(e) => (
                e.block,
                e.sub,
                e.events
                    .iter()
                    .map(|b| {
                        let b = b.decode().unwrap();
                        (b.service.to_string(), b.r#type, b.data)
                    })
                    .collect(),
            ),
            other => panic!("not the events of a block: {other:?}"),
        }
    }
}

fn block(n: u32, events: Vec<EmittedEvent>) -> PublishedBlock {
    let id = |n: u32| {
        let mut bytes = [0u8; 32];
        bytes[..4].copy_from_slice(&n.to_be_bytes());
        psibase::Checksum256::from(bytes)
    };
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

fn event(service: &str, readers: Option<&[AccountNumber]>, bit: u64, data: &[u8]) -> EmittedEvent {
    EmittedEvent {
        service: account(service),
        kind: 0,
        event: psibase::pack_history_event(readers, bit, data),
    }
}

const UI: u64 = 1 << 56;

#[test]
fn a_subscribed_socket_is_sent_the_events_of_each_block() {
    let Some((node, hub)) = events_node("events-deliver", Some(EventLimits::default())) else {
        return;
    };
    let hub = hub.unwrap();
    let baseline = node.sockets();
    let mut ws = Ws::connect(&node);
    // The events of tokens, and the node's own event of every block
    ws.subscribe(&[("tokens", None), ("transact", Some(BLOCK_EVENT_BIT))]);
    // "The subscription is in effect: the events of every block after
    // `block` follow." The bytes are the C++'s: which message, the size
    // of its fixed part, the block.
    let (opcode, payload) = ws.recv().unwrap();
    assert_eq!(
        (opcode, payload.as_slice()),
        (BINARY, &[0u8, 4, 0, 0, 0, 0][..])
    );
    assert_eq!(hub.subscribers(), 1);

    // A block becomes the head: what was emitted in it that this socket
    // may see (nobody is signed in on it: public events only), in order,
    // and the block event last, in one message
    hub.publish(block(
        5,
        vec![
            event("tokens", None, 1, b"public"),
            event("tokens", Some(&[account("alice")]), 1, b"for alice"),
            event("symbol", None, 1, b"another service"),
            event("tokens", None, 4, b"public too"),
        ],
    ));
    let (num, sub, events) = ws.events();
    assert_eq!((num, sub), (5, 0));
    assert_eq!(events.len(), 3, "{events:?}");
    assert_eq!(
        events[0],
        ("tokens".to_string(), UI | 1, b"public".to_vec())
    );
    assert_eq!(
        events[1],
        ("tokens".to_string(), UI | 4, b"public too".to_vec())
    );
    assert_eq!(
        (events[2].0.as_str(), events[2].1),
        ("transact", UI | BLOCK_EVENT_BIT)
    );
    let head: psinode_native::ui_events::BlockEvent = psio::from_pssz(&events[2].2).unwrap();
    assert_eq!(
        (head.blockNum, head.commitNum, head.time),
        (5, 4, 5_000_000)
    );
    // A block that holds nothing else for it: the block event alone
    hub.publish(block(6, vec![]));
    let (num, _, events) = ws.events();
    assert_eq!((num, events.len()), (6, 1));

    // Tokens' events are no longer wanted; the block event still is
    ws.send(&EventSocketRequest {
        unsubscribe: Some(vec![account("tokens")]),
        ..Default::default()
    });
    // The set is replaced as a whole; what is left of the subscription
    // without a number is told where it goes on from, as on a C++ node
    assert!(matches!(
        ws.message(),
        EventSocketMessage::EventsSubscribed(psinode_native::ui_events::EventsSubscribed {
            block: 6
        })
    ));
    assert_eq!(hub.subscribers(), 1);
    hub.publish(block(7, vec![event("tokens", None, 1, b"not wanted")]));
    let (num, _, events) = ws.events();
    assert_eq!((num, events.len()), (7, 1));
    assert_eq!(events[0].0, "transact");

    // The client goes: the hub is told, and the node holds nothing of it
    drop(ws);
    node.eventually("the socket is gone and unsubscribed", || {
        hub.drain();
        hub.subscribers() == 0 && node.sockets() == baseline
    });
}

/// gofractally/psibase#2389, gap 11: a transaction's events are on the
/// socket when the transaction is applied, in a message of their own that
/// names the block; the block's own event follows when the block is the
/// head; and a block that is given up is one `EventsReset`.
#[test]
fn a_subscribed_socket_is_sent_each_transactions_events_as_it_is_applied() {
    let Some((node, hub)) = events_node("events-per-transaction", Some(EventLimits::default()))
    else {
        return;
    };
    let hub = hub.unwrap();
    let id = |n: u32| {
        let mut bytes = [0u8; 32];
        bytes[..4].copy_from_slice(&n.to_be_bytes());
        psibase::Checksum256::from(bytes)
    };
    hub.head_changed(4, id(4));
    let mut ws = Ws::connect(&node);
    ws.stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    ws.subscribe(&[("tokens", None), ("transact", Some(BLOCK_EVENT_BIT))]);
    assert!(matches!(
        ws.message(),
        EventSocketMessage::EventsSubscribed(psinode_native::ui_events::EventsSubscribed {
            block: 4
        })
    ));

    // Block 5 is being built. Nothing but the transaction's own events is
    // handed over, and they are on the socket before the block exists.
    let first = vec![
        event("tokens", None, 1, b"one"),
        event("tokens", None, 2, b"two"),
    ];
    let second = vec![
        event("symbol", None, 1, b"not asked for"),
        event("tokens", None, 1, b"three"),
    ];
    hub.publish_transaction(5, 5, 1, id(51), &first.clone());
    let (num, _, events) = ws.events();
    assert_eq!(num, 5);
    assert_eq!(
        events.iter().map(|e| e.2.as_slice()).collect::<Vec<_>>(),
        [&b"one"[..], b"two"]
    );
    hub.publish_transaction(5, 5, 2, id(52), &second.clone());
    let (num, _, events) = ws.events();
    assert_eq!((num, events.len()), (5, 1));
    assert_eq!(events[0].2, b"three");
    // The block is the head: its own event, and nothing a second time
    hub.publish(block(5, first.into_iter().chain(second).collect()));
    let (num, _, events) = ws.events();
    assert_eq!((num, events.len()), (5, 1));
    assert_eq!(
        (events[0].0.as_str(), events[0].1),
        ("transact", UI | BLOCK_EVENT_BIT)
    );

    // Block 6 is given up after a transaction of it was sent: the socket
    // is told to read again, as of block 5, once
    hub.publish_transaction(
        6,
        6,
        1,
        id(61),
        &vec![event("tokens", None, 1, b"withdrawn")],
    );
    let (num, _, events) = ws.events();
    assert_eq!((num, events[0].2.as_slice()), (6, &b"withdrawn"[..]));
    hub.abandon(6);
    assert!(matches!(
        ws.message(),
        EventSocketMessage::EventsReset(psinode_native::ui_events::EventsReset { block: 5 })
    ));
    // What replaces it
    hub.publish_transaction(6, 6, 1, id(62), &vec![event("tokens", None, 1, b"instead")]);
    hub.publish(block(6, vec![event("tokens", None, 1, b"instead")]));
    let (num, _, events) = ws.events();
    assert_eq!((num, events[0].2.as_slice()), (6, &b"instead"[..]));
    let (num, _, events) = ws.events();
    assert_eq!((num, events[0].0.as_str()), (6, "transact"));
    hub.drain();
    let stream = hub.stream();
    assert_eq!(stream.sent.transactions.load(Ordering::Relaxed), 4);
    assert_eq!(stream.sent.abandoned.load(Ordering::Relaxed), 1);
    assert_eq!(hub.counters.resets.load(Ordering::Relaxed), 1);
    assert_eq!(hub.counters.abandoned.load(Ordering::Relaxed), 1);
    drop(ws);
}

/// The owner's rules: the chain thread never waits for a subscriber, and a
/// subscriber that cannot keep up is closed, not waited for.
#[test]
fn a_subscriber_that_does_not_read_is_closed_and_nobody_waits_for_it() {
    let Some((node, hub)) = events_node("events-slow", Some(EventLimits::default())) else {
        return;
    };
    let hub = hub.unwrap();
    let baseline = node.sockets();
    let mut reader = Ws::connect(&node);
    let mut stalled = Ws::connect(&node);
    // (set now: a socket whose peer has gone cannot be given one)
    stalled
        .stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    reader.subscribe(&[("tokens", None)]);
    stalled.subscribe(&[("tokens", None)]);
    assert!(matches!(
        reader.message(),
        EventSocketMessage::EventsSubscribed(_)
    ));
    node.eventually("both are subscribed", || {
        hub.drain();
        hub.subscribers() == 2
    });
    // Blocks of about 80 kB of events each. One socket reads every one;
    // the other reads nothing at all.
    let data = vec![b'x'; 2000];
    let events = || {
        (0..40)
            .map(|_| event("tokens", None, 1, &data))
            .collect::<Vec<_>>()
    };
    let mut handing_over = Duration::ZERO;
    let blocks = 60u32;
    for n in 2..2 + blocks {
        let block = block(n, events());
        let started = Instant::now();
        hub.publish(block);
        handing_over += started.elapsed();
        let (num, _, got) = reader.events();
        assert_eq!((num, got.len()), (n, 40));
    }
    // What the chain thread paid for 60 blocks with a subscriber that
    // takes nothing: the hand-off of each, and no wait
    assert!(
        handing_over < Duration::from_millis(500),
        "{handing_over:?}"
    );
    hub.drain();
    // The stalled socket was ended, by its share of memory, and it alone
    assert_eq!(hub.counters.shed.load(Ordering::Relaxed), 1);
    assert_eq!(hub.subscribers(), 1);
    // The node let go of it within the close deadline, read or not
    node.eventually("the stalled socket is gone", || {
        node.sockets().0 == baseline.0 + 1
    });
    // What it finds when it reads at last: the first blocks, then the
    // close that says why (if the frame still fitted), then the end; not
    // the blocks the node dropped for it
    let mut seen = 0;
    let mut close = None;
    while let Some((opcode, payload)) = stalled.recv() {
        if opcode == CLOSE {
            close = Some(payload);
            break;
        }
        seen += 1;
    }
    assert!(seen < blocks, "{seen}");
    if let Some(close) = close {
        assert_eq!(&close[..2], &CLOSE_POLICY.to_be_bytes());
        assert_eq!(&close[2..], b"too slow");
    }
    // The one that reads is not disturbed
    hub.publish(block(2 + blocks, vec![event("tokens", None, 1, b"after")]));
    let (num, _, got) = reader.events();
    assert_eq!((num, got.len()), (2 + blocks, 1));
}

#[test]
fn one_subscriber_too_many_only_answers_queries_and_is_closed() {
    let limits = EventLimits::default();
    limits.max_subscribers.store(1, Ordering::Relaxed);
    let Some((node, hub)) = events_node("events-full", Some(limits)) else {
        return;
    };
    let hub = hub.unwrap();
    let mut first = Ws::connect(&node);
    first.subscribe(&[("tokens", None)]);
    assert!(matches!(
        first.message(),
        EventSocketMessage::EventsSubscribed(_)
    ));
    let mut second = Ws::connect(&node);
    let asked = Instant::now();
    second.subscribe(&[("tokens", None)]);
    // It is not subscribed and is told nothing; when it has asked nothing
    // for 2 s it is closed: try again later
    second
        .stream
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    let (opcode, payload) = second.recv().expect("a close frame");
    assert_eq!(opcode, CLOSE);
    assert_eq!(&payload[..2], &CLOSE_TRY_AGAIN_LATER.to_be_bytes());
    assert_eq!(&payload[2..], b"too many subscribers");
    let waited = asked.elapsed();
    assert!(
        waited >= Duration::from_millis(1900) && waited < Duration::from_secs(6),
        "{waited:?}"
    );
    assert_eq!(hub.counters.refused.load(Ordering::Relaxed), 1);
    // The other goes on
    hub.publish(block(3, vec![event("tokens", None, 1, b"x")]));
    assert_eq!(first.events().0, 3);
    assert_eq!(hub.subscribers(), 1);
}

#[test]
fn a_node_that_keeps_no_events_closes_a_socket_that_subscribes() {
    // `ui-events = off`: `socketSubscribe` answers ENOSYS and x-events
    // closes the socket, so that the client is not left waiting
    let Some((node, _)) = events_node("events-off", None) else {
        return;
    };
    let mut ws = Ws::connect(&node);
    ws.subscribe(&[("tokens", None)]);
    ws.stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    match ws.recv() {
        None => {}
        Some((opcode, _)) => assert_eq!(opcode, CLOSE),
    }
}
