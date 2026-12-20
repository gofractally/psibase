//! The one event socket of a broker (the node's service `x-events`).
//!
//! A query sent on the socket is answered at a block and followed by exactly
//! the events of its service after that block. Every plugin's subscription
//! goes over this one connection, each under a number of its own.
//!
//! When what a subscription delivered can no longer be trusted to be
//! complete, the subscription is ended with the reason (a kind and a
//! sentence: `psibase_client_plugin::kind`), and whoever made it asks
//! again. A plugin may ask again at once: the wait before a node that is
//! full is asked again (30 to 60 s, spread) is kept HERE, for every
//! plugin, and a subscription asked for meanwhile is sent with the next
//! connection:
//! - the connection dropped (for any reason; the node closes one that reads
//!   too slowly with 1008): connect again, with a growing pause;
//! - the node is at its limit of subscribers (it answers the query, then
//!   closes with 1013): the answer stands as a snapshot, the state is "not
//!   live", and the next attempt waits longer;
//! - the chain switched forks (`EventsReset`), or the node no longer keeps
//!   the blocks since the answer (`EventsGap`): the socket stays.
//!
//! THE HOST'S OWN LISTENERS ([`Listener`]) travel on the same connection:
//! events of a service that the host itself listens to, whether or not a
//! plugin subscribed to it. The reader of the node's block event is the
//! first of them, and one like any other. (This is the browser host's
//! `packages/user/Supervisor/ui/src/host/events.ts`, for a terminal.)
//!
//! THE NODE KEEPS ONE FILTER FOR A SERVICE ON A SOCKET
//! (packages/local/XEvents: a `subscribe` erases the socket's filter for
//! the service and adds the new one; a `query` does the same; an
//! `unsubscribe` removes it, whoever asked). So:
//! - WHAT IS SENT FOR A SERVICE IS ONE FILTER: the bits and the kinds of
//!   every listener of it, OR-ed ([`Listening::merged`]). Never one
//!   listener's alone: that would end every other's.
//! - That one filter matches more than any one listener asked for. AN
//!   EVENT IS A LISTENER'S ONLY IF ITS SERVICE, ITS KIND BIT AND ITS EVENT
//!   BIT ARE ALL THE LISTENER'S ([`Listener::hears`]).
//! - A PLUGIN'S SUBSCRIPTION to such a service is a `query`, sent with no
//!   mask and no kinds, which the node reads as every event of the
//!   service: that contains every listener's, and it IS the service's one
//!   filter while the subscription lasts. The listeners' events then come
//!   under the plugin's number, and are read from there; and when the
//!   subscription is over the listeners' filter is put back in its place
//!   instead of the service being unsubscribed ([`in_place_of`]).

use crate::node::{Node, Socket};
use futures_util::{SinkExt, StreamExt};
use psibase::AccountNumber;
use psibase_client_plugin::{failure, kind};
use psio::{PsszPack, PsszUnpack};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

// ---- The socket's records (packages/local/XEvents, psibase/UiEvent.hpp) ----

#[derive(Debug, Clone, PsszPack, PsszUnpack)]
struct EventFilterRequest {
    service: AccountNumber,
    mask: Option<u64>,
    kinds: Option<u8>,
}

#[derive(Debug, Clone, PsszPack, PsszUnpack)]
struct EventQueryRequest {
    sub: u32,
    service: AccountNumber,
    target: String,
    method: Option<String>,
    content_type: Option<String>,
    /// The request's body as it is: GraphQL text, or a pql request's
    /// bytes. (The node's record says a string, which it never reads as
    /// text; a string and bytes are packed alike. The tests hold both.)
    body: Option<Vec<u8>>,
    mask: Option<u64>,
    kinds: Option<u8>,
}

#[derive(Debug, Clone, Default, PsszPack, PsszUnpack)]
struct EventSocketRequest {
    token: Option<String>,
    unsubscribe: Option<Vec<AccountNumber>>,
    subscribe: Option<Vec<EventFilterRequest>>,
    query: Option<EventQueryRequest>,
}

#[derive(Debug, Clone, PsszPack, PsszUnpack)]
struct EventsSubscribed {
    block: u32,
}
#[derive(Debug, Clone, PsszPack, PsszUnpack)]
struct EventsOfBlock {
    block: u32,
    sub: u32,
    /// Each a packed `UiEventBody`, handed on as it lies.
    events: Vec<Vec<u8>>,
}
#[derive(Debug, Clone, PsszPack, PsszUnpack)]
struct EventsReset {
    block: u32,
}
#[derive(Debug, Clone, PsszPack, PsszUnpack)]
struct QueryResult {
    sub: u32,
    block: u32,
    status: u16,
    body: Vec<u8>,
}
#[derive(Debug, Clone, PsszPack, PsszUnpack)]
struct EventsGap {
    sub: u32,
    oldest: u32,
}

#[derive(Debug, Clone, PsszPack, PsszUnpack)]
enum EventSocketMessage {
    Subscribed(EventsSubscribed),
    OfBlock(EventsOfBlock),
    Reset(EventsReset),
    Result(QueryResult),
    Gap(EventsGap),
}

/// The node's own event, "a block became the head": a UI event of
/// `transact` with this bit, the last of its block.
const BLOCK_EVENT_BIT: u64 = 1 << 55;
pub const KIND_UI: u8 = 1;

/// The chain's head, as the socket last said: what a transaction's tapos
/// is made from, with no request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Head {
    pub block: u32,
    /// The block's time, in whole seconds (rounded down): what a
    /// transaction's sequence is counted from (gofractally/psibase#2512).
    pub time: i64,
    pub ref_block_suffix: u32,
    pub ref_block_index: u8,
}

/// What a subscriber receives of an event (psibase/UiEvent.hpp
/// `UiEventBody`): the service that emitted it (the node's word), its
/// type (the top 8 bits its kind, one bit per kind; the low 56 which of
/// the service's events, one bit per event), and its data.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct UiEventBody {
    pub service: AccountNumber,
    pub r#type: u64,
    #[psio(max = 2048)]
    pub data: Vec<u8>,
}

const EVENT_KIND_SHIFT: u32 = 56;
const EVENT_TYPE_BITS: u64 = (1 << EVENT_KIND_SHIFT) - 1;

impl UiEventBody {
    /// The event `body` is, as the node packed it. None: bytes that are no body.
    pub fn of(body: &[u8]) -> Option<UiEventBody> {
        psio::from_pssz(body).ok()
    }

    /// Of which kind it is: that kind's bit, as in a filter's `kinds`.
    pub fn kinds(&self) -> u8 {
        (self.r#type >> EVENT_KIND_SHIFT) as u8
    }

    /// Which of its service's events it is: that event's bit.
    pub fn event(&self) -> u64 {
        self.r#type & EVENT_TYPE_BITS
    }
}

/// A LISTENER OF THE HOST'S OWN: the events of ONE service that are of one
/// of `kinds` and one of `bits`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listener {
    pub service: AccountNumber,
    /// Which of the service's events: the event bit of each, OR-ed.
    pub bits: u64,
    /// Of which kinds: the bit of each ([`KIND_UI`]), OR-ed.
    pub kinds: u8,
}

impl Listener {
    /// Whether `event` is one this listener listens for: of its service,
    /// its kind bit among `kinds` and its event bit among `bits`.
    pub fn hears(&self, event: &UiEventBody) -> bool {
        self.service == event.service
            && self.kinds & event.kinds() != 0
            && self.bits & event.event() != 0
    }
}

/// The reader of the node's block event: the chain's head moved.
const BLOCK_LISTENER: Listener = Listener {
    service: psibase::services::transact::SERVICE,
    bits: BLOCK_EVENT_BIT,
    kinds: KIND_UI,
};

/// The socket's listeners: the reader of the node's block event first,
/// then the host's own (`run`'s `own`); and, on the connection there is,
/// whether the host's own are heard.
struct Listening {
    listeners: Vec<Listener>,
    /// This connection's first request, which asked for every listener's
    /// filter, is not answered yet.
    awaited: bool,
    /// The services of the host's own listeners that are heard now.
    heard: Vec<AccountNumber>,
}

impl Listening {
    fn new(own: &[Listener]) -> Listening {
        Listening {
            listeners: [&[BLOCK_LISTENER], own].concat(),
            awaited: false,
            heard: Vec::new(),
        }
    }

    /// The host's own listeners.
    fn own(&self) -> &[Listener] {
        &self.listeners[1..]
    }

    /// The services the host's own listeners listen to, each once.
    fn own_services(&self) -> Vec<AccountNumber> {
        let mut services: Vec<AccountNumber> = Vec::new();
        for listener in self.own() {
            if !services.contains(&listener.service) {
                services.push(listener.service);
            }
        }
        services
    }

    /// A connection's first request was sent: every listener's filter is
    /// in it, and the node's first answer on the connection answers it.
    /// (Whatever was heard was heard on a connection that is gone.)
    fn asked(&mut self) {
        self.awaited = true;
        self.heard.clear();
    }

    /// The node answered a request (`EventsSubscribed`). THE FIRST of a
    /// connection answers its first request: the host's own listeners are
    /// heard from that block on. (Every later change of what the socket
    /// receives is answered by one too: nothing is missed across those,
    /// and nothing is told.)
    fn subscribed(&mut self, block: u32, told: &mut Vec<Event>) {
        if !std::mem::take(&mut self.awaited) {
            return;
        }
        for service in self.own_services() {
            self.heard.push(service);
            told.push(Event::Heard {
                service,
                from: Some(block),
            });
        }
    }

    /// Events were lost (the chain switched forks): a service that is
    /// heard is heard from the block the node names on.
    fn reset(&self, block: u32, told: &mut Vec<Event>) {
        for service in &self.heard {
            told.push(Event::Heard {
                service: *service,
                from: Some(block),
            });
        }
    }

    /// The host's own listeners of `service` are not heard now, if they
    /// were: said once.
    fn not_heard(&mut self, service: AccountNumber, told: &mut Vec<Event>) {
        if !self.heard.contains(&service) {
            return;
        }
        self.heard.retain(|heard| *heard != service);
        told.push(Event::Heard {
            service,
            from: None,
        });
    }

    /// THE ONE FILTER that is sent for `service`: the bits and the kinds
    /// of every listener of it, OR-ed. None: nobody here listens to it.
    fn merged(&self, service: AccountNumber) -> Option<EventFilterRequest> {
        let mut of = self
            .listeners
            .iter()
            .filter(|listener| listener.service == service)
            .peekable();
        of.peek()?;
        let (bits, kinds) = of.fold((0, 0), |(bits, kinds), listener| {
            (bits | listener.bits, kinds | listener.kinds)
        });
        Some(EventFilterRequest {
            service,
            mask: Some(bits),
            kinds: Some(kinds),
        })
    }

    /// What a connection's first request asks for: ONE filter for each
    /// service that has a listener, in the order of their first listeners.
    fn filters(&self) -> Vec<EventFilterRequest> {
        let mut services: Vec<AccountNumber> = Vec::new();
        for listener in &self.listeners {
            if !services.contains(&listener.service) {
                services.push(listener.service);
            }
        }
        services
            .into_iter()
            .filter_map(|service| self.merged(service))
            .collect()
    }
}

/// What is sent when a plugin's subscription to `service` is over: the
/// listeners' one filter for the service, IN THE PLACE of the
/// subscription's (which was the service's one filter at the node); or,
/// for a service nobody here listens to, that it is unsubscribed.
fn in_place_of(listening: &Listening, service: AccountNumber) -> EventSocketRequest {
    match listening.merged(service) {
        Some(filter) => EventSocketRequest {
            subscribe: Some(vec![filter]),
            ..EventSocketRequest::default()
        },
        None => EventSocketRequest {
            unsubscribe: Some(vec![service]),
            ..EventSocketRequest::default()
        },
    }
}

/// The head a `BlockEvent` describes: `{blockNum u32, time i64, producer
/// u64, commitNum u32, blockId [32], previous [32]}`, 88 bytes of fixed
/// members behind the header of an extensible record (one byte here: the
/// record is small).
fn head_of(data: &[u8]) -> Option<Head> {
    const FIXED: usize = 88;
    let header = data.len().checked_sub(FIXED).filter(|h| *h <= 4)?;
    let fields = &data[header..];
    let block = u32::from_le_bytes(fields.get(0..4)?.try_into().ok()?);
    // (Microseconds since 1970.)
    let time = i64::from_le_bytes(fields.get(4..12)?.try_into().ok()?);
    let id = fields.get(24..56)?;
    Some(Head {
        block,
        time: time.div_euclid(1_000_000),
        ref_block_suffix: u32::from_le_bytes(id[28..32].try_into().ok()?),
        ref_block_index: (block & 0x7f) as u8,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connection {
    /// No plugin holds a subscription: there is no event socket, and
    /// nothing to say of one. (An app that only reads is such an app.)
    Quiet,
    Connecting,
    Live,
    Reconnecting(String),
    /// Reachable, but what is shown is a snapshot: the reason.
    NotLive(String),
}

#[derive(Debug, Clone)]
pub enum Command {
    /// A query of `service`, and its events after the answer, as number
    /// `sub`: `query` posted to `target` on the service's host (`/graphql`
    /// with GraphQL text, `/pql` with a pql request) as `content_type`
    /// (none: the node's default, GraphQL text).
    Subscribe {
        sub: u32,
        service: String,
        target: String,
        query: Vec<u8>,
        content_type: Option<String>,
    },
    Unsubscribe {
        sub: u32,
    },
}

#[derive(Debug)]
pub enum Event {
    State(Connection),
    Answer {
        sub: u32,
        block: u32,
        status: u16,
        body: Vec<u8>,
    },
    Events {
        sub: u32,
        block: u32,
        bodies: Vec<Vec<u8>>,
    },
    Head(Head),
    /// An event one of the host's own listeners listens for (`run`'s
    /// `own`), of `block`, as its bytes. THE SAME EVENT MAY COME TWICE:
    /// when the service's one filter changes hands within a block (a
    /// plugin's subscription takes its place, or ends), the node gives the
    /// filter that is new what was already sent of the block being
    /// delivered. Whoever listens takes an event it has had without harm.
    Listened {
        block: u32,
        body: Vec<u8>,
    },
    /// WHETHER THE HOST'S OWN LISTENERS OF `service` ARE HEARD. `from` a
    /// block: their filter is in effect on this connection, and their
    /// events of every block AFTER that one follow; what there was at or
    /// before it, since they were last heard, was not heard. None: the
    /// node stopped sending for the service on this connection. (WHEN THE
    /// CONNECTION IS GONE none is said: the state that is told then,
    /// which is not `Live`, says that nothing is heard.)
    Heard {
        service: AccountNumber,
        from: Option<u32>,
    },
    /// The chain switched forks (the node's `EventsReset`): told once,
    /// before the subscriptions are ended for it.
    Reset,
    /// The subscription is over: what it delivered may no longer be complete.
    Ended {
        sub: u32,
        reason: String,
    },
}

struct Wanted {
    service: String,
    target: String,
    query: Vec<u8>,
    content_type: Option<String>,
    sent: bool,
}

fn pack(request: &EventSocketRequest) -> Message {
    Message::Binary(psio::to_pssz(request).into())
}

/// What is sent for a subscription: the query as the node is to make it.
fn query_request(sub: u32, wanted: &Wanted) -> anyhow::Result<EventSocketRequest> {
    let service =
        AccountNumber::from_exact(&wanted.service).map_err(|_| anyhow::anyhow!("not a service"))?;
    Ok(EventSocketRequest {
        query: Some(EventQueryRequest {
            sub,
            service,
            target: wanted.target.clone(),
            method: None,
            content_type: wanted.content_type.clone(),
            body: Some(wanted.query.clone()),
            mask: None,
            kinds: None,
        }),
        ..EventSocketRequest::default()
    })
}

async fn send_query(socket: &mut Socket, sub: u32, wanted: &mut Wanted) -> anyhow::Result<()> {
    let request = query_request(sub, wanted)?;
    socket.send(pack(&request)).await?;
    wanted.sent = true;
    Ok(())
}

/// Runs the socket until the command channel closes. `own`: the host's
/// own listeners, beside the reader of the block event. (For a GUEST none
/// is to be given: a node that asks who is asking tells a guest of blocks
/// only, and closes the socket of one that asks for another service's
/// events: packages/local/XEvents `mayRead`.)
pub async fn run(
    node: Node,
    own: Vec<Listener>,
    mut commands: mpsc::UnboundedReceiver<Command>,
    events: mpsc::UnboundedSender<Event>,
) {
    let mut wanted: HashMap<u32, Wanted> = HashMap::new();
    let mut listening = Listening::new(&own);
    let mut failures = 0u32;
    let _ = events.send(Event::State(Connection::Connecting));
    loop {
        // Why the connection ended, and how long to wait before the next.
        let (reason, not_live) = match node.connect_events().await {
            Err(error) => (failure(kind::LOST, format!("{error:#}")), false),
            Ok(mut socket) => {
                let ended = serve(
                    &node,
                    &mut socket,
                    &mut commands,
                    &events,
                    &mut wanted,
                    &mut listening,
                    &mut failures,
                )
                .await;
                let _ = socket.close(None).await;
                match ended {
                    Ended::Shutdown => return,
                    Ended::Closed(reason, not_live) => (reason, not_live),
                }
            }
        };
        for (sub, _) in wanted.drain() {
            let _ = events.send(Event::Ended {
                sub,
                reason: reason.clone(),
            });
        }
        failures += 1;
        // A full node is asked again much later, and not by everybody it
        // turned away at the same moment.
        let pause = if not_live {
            30_000 + jitter(30_000)
        } else {
            (500u64 << failures.min(5)).min(10_000)
        };
        let state = if not_live {
            Connection::NotLive(reason.clone())
        } else {
            Connection::Reconnecting(reason.clone())
        };
        if events.send(Event::State(state)).is_err() {
            return;
        }
        // Subscriptions asked for meanwhile are kept for the next connection.
        let sleep = tokio::time::sleep(Duration::from_millis(pause));
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                _ = &mut sleep => break,
                command = commands.recv() => match command {
                    None => return,
                    Some(Command::Subscribe { sub, service, target, query, content_type }) => {
                        wanted.insert(sub, Wanted { service, target, query, content_type, sent: false });
                    }
                    Some(Command::Unsubscribe { sub }) => { wanted.remove(&sub); }
                },
            }
        }
    }
}

/// A number below `below`, different from one start of the program to the
/// next and from one call to the next: enough to spread retries.
fn jitter(below: u64) -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64),
    );
    hasher.finish() % below
}

enum Ended {
    Shutdown,
    /// (why, whether the node was merely full)
    Closed(String, bool),
}

async fn serve(
    node: &Node,
    socket: &mut Socket,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    events: &mpsc::UnboundedSender<Event>,
    wanted: &mut HashMap<u32, Wanted>,
    listening: &mut Listening,
    failures: &mut u32,
) -> Ended {
    let closed = |error: &dyn std::fmt::Display| {
        Ended::Closed(
            failure(kind::LOST, format!("the connection dropped: {error}")),
            false,
        )
    };
    // Who is asking, then what the listeners listen for: one filter for
    // each service (the node's own "a block became the head" among them).
    let hello = EventSocketRequest {
        token: node.token.clone(),
        subscribe: Some(listening.filters()),
        ..EventSocketRequest::default()
    };
    if let Err(error) = socket.send(pack(&hello)).await {
        return closed(&error);
    }
    listening.asked();
    for (sub, want) in wanted.iter_mut() {
        if let Err(error) = send_query(socket, *sub, want).await {
            return closed(&error);
        }
    }
    let mut live = false;
    loop {
        tokio::select! {
            command = commands.recv() => match command {
                None => return Ended::Shutdown,
                Some(Command::Subscribe { sub, service, target, query, content_type }) => {
                    // One subscription per service on a socket: a new one
                    // replaces the old, which is over.
                    let replaced: Vec<u32> =
                        wanted.iter().filter(|(_, w)| w.service == service).map(|(sub, _)| *sub).collect();
                    for old in replaced {
                        wanted.remove(&old);
                        let _ = events.send(Event::Ended { sub: old, reason: failure(kind::HOST, "replaced by a newer subscription") });
                    }
                    let mut want = Wanted { service, target, query, content_type, sent: false };
                    if let Err(error) = send_query(socket, sub, &mut want).await {
                        wanted.insert(sub, want);
                        return closed(&error);
                    }
                    wanted.insert(sub, want);
                }
                Some(Command::Unsubscribe { sub }) => {
                    if let Some(want) = wanted.remove(&sub) {
                        if let Ok(service) = AccountNumber::from_exact(&want.service) {
                            let _ = socket.send(pack(&in_place_of(listening, service))).await;
                        }
                    }
                }
            },
            message = socket.next() => {
                let bytes = match message {
                    None => return Ended::Closed(failure(kind::LOST, "the connection dropped"), false),
                    Some(Err(error)) => return closed(&error),
                    Some(Ok(Message::Binary(bytes))) => bytes,
                    Some(Ok(Message::Close(frame))) => {
                        let (code, text) = frame.map(|f| (u16::from(f.code), f.reason.to_string())).unwrap_or((1005, String::new()));
                        return match code {
                            1013 => Ended::Closed(failure(kind::NO_PLACE, format!("the node is busy ({text}): what is shown is not live")), true),
                            1008 => Ended::Closed(failure(kind::TOO_SLOW, format!("the node closed the connection ({text})")), false),
                            _ => Ended::Closed(failure(kind::LOST, format!("the node closed the connection ({code} {text})")), false),
                        };
                    }
                    Some(Ok(_)) => continue,
                };
                let message = match psio::from_pssz::<EventSocketMessage>(&bytes) {
                    Ok(message) => message,
                    Err(error) => {
                        crate::dev_log(&format!("event socket: a message that is none of the known ones: {error}"));
                        continue;
                    }
                };
                if !live {
                    live = true;
                    *failures = 0;
                    let _ = events.send(Event::State(Connection::Live));
                }
                let (told, sent) = received(message, wanted, listening);
                // (What is put back is sent BEFORE anybody is told: whoever
                // is told may subscribe again, and that then takes its
                // place in turn.)
                for request in sent {
                    if let Err(error) = socket.send(pack(&request)).await {
                        return closed(&error);
                    }
                }
                for event in told {
                    let _ = events.send(event);
                }
            }
        }
    }
}

/// What a message of the node comes to: what whoever runs the socket is
/// told, and what is sent to the node. (No I/O here: `serve` does both.)
fn received(
    message: EventSocketMessage,
    wanted: &mut HashMap<u32, Wanted>,
    listening: &mut Listening,
) -> (Vec<Event>, Vec<EventSocketRequest>) {
    let (mut told, mut sent) = (Vec::new(), Vec::new());
    // The services among `subscriptions` that the listeners listen to
    // too: their one filter is put back in the subscription's place.
    // Which services those were.
    let put_back = |listening: &Listening,
                    subscriptions: &[&Wanted],
                    sent: &mut Vec<EventSocketRequest>| {
        let mut services: Vec<AccountNumber> = Vec::new();
        for want in subscriptions.iter().filter(|want| want.sent) {
            if let Ok(service) = AccountNumber::from_exact(&want.service) {
                if !services.contains(&service) {
                    services.push(service);
                }
            }
        }
        let filters: Vec<EventFilterRequest> = services
            .into_iter()
            .filter_map(|service| listening.merged(service))
            .collect();
        let services: Vec<AccountNumber> = filters.iter().map(|filter| filter.service).collect();
        if !filters.is_empty() {
            sent.push(EventSocketRequest {
                subscribe: Some(filters),
                ..EventSocketRequest::default()
            });
        }
        services
    };
    match message {
        EventSocketMessage::Subscribed(subscribed) => {
            listening.subscribed(subscribed.block, &mut told)
        }
        EventSocketMessage::Result(result) => {
            if wanted.contains_key(&result.sub) {
                told.push(Event::Answer {
                    sub: result.sub,
                    block: result.block,
                    status: result.status,
                    body: result.body,
                });
            }
        }
        EventSocketMessage::OfBlock(block) => {
            // Under the node's number for what a `subscribe` asked for
            // (0): what the listeners' filters brought. Under a plugin's
            // number: its subscription, which is its service's one filter
            // now, so the listeners' events of that service come under it
            // too. UNDER WHATEVER NUMBER, an event is read for the
            // listeners by what it is: its service, its kind, its bit.
            for body in &block.events {
                let Some(event) = UiEventBody::of(body) else {
                    continue;
                };
                if BLOCK_LISTENER.hears(&event) {
                    if let Some(head) = head_of(&event.data) {
                        told.push(Event::Head(head));
                    }
                }
                if listening.own().iter().any(|own| own.hears(&event)) {
                    told.push(Event::Listened {
                        block: block.block,
                        body: body.clone(),
                    });
                }
            }
            if wanted.contains_key(&block.sub) {
                told.push(Event::Events {
                    sub: block.sub,
                    block: block.block,
                    bodies: block.events,
                });
            }
        }
        EventSocketMessage::Reset(reset) => {
            told.push(Event::Reset);
            listening.reset(reset.block, &mut told);
            // The node goes on with the filters of the subscriptions that
            // end here: where one took the place of the listeners' filter,
            // that one is put back.
            put_back(listening, &wanted.values().collect::<Vec<_>>(), &mut sent);
            for (sub, _) in wanted.drain() {
                told.push(Event::Ended {
                    sub,
                    reason: failure(kind::RESET, "the chain switched forks"),
                });
            }
        }
        EventSocketMessage::Gap(gap) => {
            // The node sends NOTHING for a subscription it answers so. If
            // it took the place of the listeners' filter for its service,
            // that one is put back; what it would have told meanwhile was
            // not heard, and from which block on it is heard again is not
            // said in a way that can be told from the answer to an earlier
            // request: the host's own listeners of that service count as
            // not heard for the rest of this connection.
            if let Some(want) = wanted.remove(&gap.sub) {
                for service in put_back(listening, &[&want], &mut sent) {
                    listening.not_heard(service, &mut told);
                }
                told.push(Event::Ended {
                    sub: gap.sub,
                    reason: failure(
                        kind::RESET,
                        "the node no longer keeps the blocks since the answer",
                    ),
                });
            }
        }
    }
    (told, sent)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The number the events of what a `subscribe` asked for come under:
    /// the listeners' filters. (A plugin's subscription has its own.)
    const LISTENERS_SUB: u32 = 0;
    /// The kind bit of a UI event, in an event's type.
    const UI: u64 = (KIND_UI as u64) << EVENT_KIND_SHIFT;

    fn account(name: &str) -> AccountNumber {
        AccountNumber::from_exact(name).unwrap()
    }

    /// The data of the node's block event for block 300.
    fn block_300() -> Vec<u8> {
        let mut data = vec![88u8];
        data.extend(300u32.to_le_bytes());
        // 2027-01-15T08:00:00.750000Z, in microseconds
        data.extend(1_799_999_200_750_000i64.to_le_bytes());
        data.extend(0u64.to_le_bytes());
        data.extend(290u32.to_le_bytes());
        let mut id = [0u8; 32];
        id[28..].copy_from_slice(&0xdeadbeefu32.to_le_bytes());
        data.extend(id);
        data.extend([0u8; 32]);
        data
    }

    /// An event of `service` as the node hands it to a subscriber.
    fn body(service: &str, r#type: u64, data: Vec<u8>) -> Vec<u8> {
        psio::to_pssz(&UiEventBody {
            service: account(service),
            r#type,
            data,
        })
    }

    /// A plugin's subscription to `service`, sent.
    fn subscription(service: &str) -> Wanted {
        Wanted {
            service: service.into(),
            target: "/graphql".into(),
            query: b"{ mine }".to_vec(),
            content_type: None,
            sent: true,
        }
    }

    fn filters_of(filters: &[EventFilterRequest]) -> Vec<(AccountNumber, Option<u64>, Option<u8>)> {
        filters
            .iter()
            .map(|filter| (filter.service, filter.mask, filter.kinds))
            .collect()
    }

    /// The numbers of the subscriptions `told` says are over, in order.
    fn ended(told: &[Event]) -> Vec<u32> {
        let mut subs: Vec<u32> = told
            .iter()
            .filter_map(|event| match event {
                Event::Ended { sub, .. } => Some(*sub),
                _ => None,
            })
            .collect();
        subs.sort();
        subs
    }

    #[test]
    fn one_filter_is_sent_for_a_service_with_the_bits_and_kinds_of_all_its_listeners() {
        let (transact, forum) = (account("transact"), account("forum"));
        // As the socket starts: the block event, as it always was asked for.
        assert_eq!(
            filters_of(&Listening::new(&[]).filters()),
            [(transact, Some(1 << 55), Some(1))]
        );
        // More listeners, two of them of a service that has one already.
        let listener = |service, bits, kinds| Listener {
            service,
            bits,
            kinds,
        };
        let listening = Listening::new(&[
            listener(forum, 0b0100, 2),
            listener(transact, 0b0010, 2),
            listener(forum, 0b0001, 1),
        ]);
        assert_eq!(
            filters_of(&listening.filters()),
            [
                (transact, Some(1 << 55 | 0b0010), Some(3)),
                (forum, Some(0b0101), Some(3))
            ]
        );
        assert!(listening.merged(account("shop")).is_none());
    }

    #[test]
    fn the_head_is_read_from_the_block_event_under_whatever_number_it_comes() {
        let mut listening = Listening::new(&[]);
        let mut wanted = HashMap::from([(17, subscription("transact"))]);
        let mut of_block = |sub: u32, event: Vec<u8>| {
            let message = EventSocketMessage::OfBlock(EventsOfBlock {
                block: 300,
                sub,
                events: vec![event],
            });
            let (told, sent) = received(message, &mut wanted, &mut listening);
            assert!(sent.is_empty());
            told.iter()
                .map(|event| match event {
                    Event::Head(head) => format!("head {}", head.block),
                    Event::Events { sub, bodies, .. } => format!("events {sub}: {}", bodies.len()),
                    other => format!("{other:?}"),
                })
                .collect::<Vec<_>>()
        };
        let block_event = || body("transact", UI | BLOCK_EVENT_BIT, block_300());
        // Under the number of the listeners' filters.
        assert_eq!(of_block(LISTENERS_SUB, block_event()), ["head 300"]);
        // A plugin subscribed to `transact`: its query is the service's
        // one filter at the node now, and the block event comes under ITS
        // number. The head moves all the same, and the plugin has its events.
        assert_eq!(of_block(17, block_event()), ["head 300", "events 17: 1"]);
        // What is not the block event: another service's event with its
        // bit, `transact`'s event of that bit of another kind, another
        // event of `transact`, and bytes that are no event.
        for other in [
            body("forum", UI | BLOCK_EVENT_BIT, block_300()),
            body(
                "transact",
                (2 << EVENT_KIND_SHIFT) | BLOCK_EVENT_BIT,
                block_300(),
            ),
            body("transact", UI | 1, block_300()),
            b"no event".to_vec(),
        ] {
            assert_eq!(of_block(LISTENERS_SUB, other), [""; 0]);
        }
    }

    #[test]
    fn when_a_plugins_subscription_is_over_the_listeners_filter_takes_its_place_again() {
        let (transact, forum) = (account("transact"), account("forum"));
        let mut listening = Listening::new(&[]);
        let block_filter = [(transact, Some(BLOCK_EVENT_BIT), Some(KIND_UI))];
        // What is sent in the place of a subscription: of its service only.
        let alone = |request: &EventSocketRequest| {
            request.token.is_none() && request.unsubscribe.is_none() && request.query.is_none()
        };
        // It was unsubscribed: `transact` is listened to (the block
        // event), `forum` by nobody here.
        let back = in_place_of(&listening, transact);
        assert!(alone(&back));
        assert_eq!(filters_of(&back.subscribe.unwrap()), block_filter);
        let gone = in_place_of(&listening, forum);
        assert_eq!(
            (gone.unsubscribe, gone.subscribe.is_none()),
            (Some(vec![forum]), true)
        );
        // The chain switched forks: every subscription is over, and the
        // node goes on with the filter of each.
        let both = || HashMap::from([(17, subscription("transact")), (18, subscription("forum"))]);
        let mut wanted = both();
        let reset = EventSocketMessage::Reset(EventsReset { block: 290 });
        let (told, sent) = received(reset.clone(), &mut wanted, &mut listening);
        assert!(wanted.is_empty());
        assert_eq!(ended(&told), [17, 18]);
        assert_eq!(sent.len(), 1);
        assert!(alone(&sent[0]));
        assert_eq!(
            filters_of(sent[0].subscribe.as_deref().unwrap()),
            block_filter
        );
        // The node no longer keeps the blocks since a subscription's answer.
        let mut wanted = both();
        let gap = |sub| EventSocketMessage::Gap(EventsGap { sub, oldest: 5 });
        let (told, sent) = received(gap(18), &mut wanted, &mut listening);
        assert_eq!((ended(&told), sent.len()), (vec![18], 0));
        let (told, sent) = received(gap(17), &mut wanted, &mut listening);
        assert_eq!((ended(&told), sent.len()), (vec![17], 1));
        assert_eq!(
            filters_of(sent[0].subscribe.as_deref().unwrap()),
            block_filter
        );
        // A subscription that was never sent took nobody's place.
        let mut wanted = HashMap::from([(
            19,
            Wanted {
                sent: false,
                ..subscription("transact")
            },
        )]);
        let (told, sent) = received(reset, &mut wanted, &mut listening);
        assert_eq!((ended(&told), sent.len()), (vec![19], 0));
    }

    /// What whoever runs the socket was told, in words.
    fn in_words(told: &[Event]) -> Vec<String> {
        let name = |service: &AccountNumber| service.to_string();
        told.iter()
            .map(|event| match event {
                Event::Listened { block, body } => {
                    let event = UiEventBody::of(body).unwrap();
                    format!("{block}: {} {:?}", name(&event.service), event.data)
                }
                Event::Heard {
                    service,
                    from: Some(block),
                } => format!("{} heard from {block}", name(service)),
                Event::Heard { service, .. } => format!("{} not heard", name(service)),
                Event::Events { sub, bodies, .. } => format!("events {sub}: {}", bodies.len()),
                Event::Ended { sub, .. } => format!("ended {sub}"),
                Event::Reset => "reset".to_string(),
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_hosts_own_listeners_have_their_events_and_are_told_whether_they_are_heard() {
        let (transact, ipfs, sites) = (account("transact"), account("ipfs"), account("sites"));
        let listener = |service, bits| Listener {
            service,
            bits,
            kinds: KIND_UI,
        };
        let mut listening = Listening::new(&[listener(ipfs, 0b10), listener(sites, 0b01)]);
        // A connection's first request asks for the block event and for theirs.
        assert_eq!(
            filters_of(&listening.filters()),
            [
                (transact, Some(BLOCK_EVENT_BIT), Some(KIND_UI)),
                (ipfs, Some(0b10), Some(KIND_UI)),
                (sites, Some(0b01), Some(KIND_UI))
            ]
        );
        let mut wanted: HashMap<u32, Wanted> = HashMap::new();
        fn says(
            message: EventSocketMessage,
            wanted: &mut HashMap<u32, Wanted>,
            listening: &mut Listening,
        ) -> (Vec<String>, usize) {
            let (told, sent) = received(message, wanted, listening);
            (in_words(&told), sent.len())
        }
        let subscribed = |block| EventSocketMessage::Subscribed(EventsSubscribed { block });
        let of_block =
            |block, sub, events| EventSocketMessage::OfBlock(EventsOfBlock { block, sub, events });
        let reset = |block| EventSocketMessage::Reset(EventsReset { block });
        let gap = |sub| EventSocketMessage::Gap(EventsGap { sub, oldest: 3 });
        let none: [&str; 0] = [];

        // THE FIRST ANSWER of a connection answers its first request: from
        // that block on they are heard. A later one (to a filter put
        // back, to a query) tells nothing.
        listening.asked();
        assert_eq!(
            says(subscribed(100), &mut wanted, &mut listening).0,
            ["ipfs heard from 100", "sites heard from 100"]
        );
        assert_eq!(says(subscribed(105), &mut wanted, &mut listening).0, none);

        // THEIR EVENTS are handed on as they are, with the block: no other
        // event of their services, none of another kind, none of another service.
        let events = vec![
            body("ipfs", UI | 0b10, vec![1, 2, 3]),
            body("ipfs", UI | 0b01, vec![9]),
            body("sites", (2 << EVENT_KIND_SHIFT) | 0b01, vec![9]),
            body("forum", UI | 0b10, vec![9]),
            body("sites", UI | 0b01, vec![4]),
        ];
        assert_eq!(
            says(
                of_block(106, LISTENERS_SUB, events),
                &mut wanted,
                &mut listening
            )
            .0,
            ["106: ipfs [1, 2, 3]", "106: sites [4]"]
        );
        // A plugin subscribed to `sites`: the service's events come under
        // ITS number now. The host's own are handed on from there, and the
        // plugin has all of its service's.
        wanted.insert(17, subscription("sites"));
        let events = vec![
            body("sites", UI | 0b01, vec![5]),
            body("sites", UI | 0b10, vec![6]),
        ];
        assert_eq!(
            says(of_block(107, 17, events), &mut wanted, &mut listening).0,
            ["107: sites [5]", "events 17: 2"]
        );

        // THE CHAIN SWITCHED FORKS: said once and first; they are heard
        // from the block the node names; the filter of `sites` is put back
        // in the place of the subscription that ends.
        assert_eq!(
            says(reset(90), &mut wanted, &mut listening),
            (
                vec![
                    "reset".to_string(),
                    "ipfs heard from 90".to_string(),
                    "sites heard from 90".to_string(),
                    "ended 17".to_string()
                ],
                1
            )
        );
        // A GAP for a subscription to a service of theirs: its filter is
        // put back, and that service is not heard for the rest of the
        // connection. The other still is.
        wanted.insert(18, subscription("ipfs"));
        assert_eq!(
            says(gap(18), &mut wanted, &mut listening),
            (
                vec!["ipfs not heard".to_string(), "ended 18".to_string()],
                1
            )
        );
        assert_eq!(
            says(reset(80), &mut wanted, &mut listening).0,
            ["reset", "sites heard from 80"]
        );
        // (A gap for a subscription to a service nobody here listens to.)
        wanted.insert(19, subscription("forum"));
        assert_eq!(
            says(gap(19), &mut wanted, &mut listening),
            (vec!["ended 19".to_string()], 0)
        );

        // THE NEXT CONNECTION: nothing of the one before counts, and its
        // first answer says from which block they are heard.
        listening.asked();
        assert_eq!(says(reset(70), &mut wanted, &mut listening).0, ["reset"]);
        assert_eq!(
            says(subscribed(120), &mut wanted, &mut listening).0,
            ["ipfs heard from 120", "sites heard from 120"]
        );
    }

    #[test]
    fn the_head_is_read_from_a_block_event() {
        let head = head_of(&block_300()).unwrap();
        assert_eq!(
            head,
            Head {
                block: 300,
                time: 1_799_999_200,
                ref_block_suffix: 0xdeadbeef,
                ref_block_index: (300 & 0x7f) as u8
            }
        );
    }

    /// The record as the node declares it (services/local/XEvents.hpp):
    /// the body a string.
    #[derive(PsszPack)]
    struct NodesQueryRequest {
        sub: u32,
        service: AccountNumber,
        target: String,
        method: Option<String>,
        content_type: Option<String>,
        body: Option<String>,
        mask: Option<u64>,
        kinds: Option<u8>,
    }

    #[test]
    fn a_text_query_is_sent_as_it_always_was_and_a_pql_query_to_the_pql_door() {
        let text = Wanted {
            service: "forum".into(),
            target: "/graphql".into(),
            query: b"{ mine }".to_vec(),
            content_type: None,
            sent: false,
        };
        let sent = query_request(17, &text).unwrap().query.unwrap();
        let nodes = NodesQueryRequest {
            sub: 17,
            service: AccountNumber::from_exact("forum").unwrap(),
            target: "/graphql".into(),
            method: None,
            content_type: None,
            body: Some("{ mine }".into()),
            mask: None,
            kinds: None,
        };
        assert_eq!(
            psio::to_pssz(&sent),
            psio::to_pssz(&nodes),
            "bytes are packed as the node's string is"
        );

        // A pql request is bytes that are no text: they arrive as they are.
        let body = vec![0xff, 0x00, 0xc3, 0x28, 0x80];
        let pql = Wanted {
            service: "forum".into(),
            target: "/pql".into(),
            query: body.clone(),
            content_type: Some("application/octet-stream".into()),
            sent: false,
        };
        let packed = psio::to_pssz(&query_request(18, &pql).unwrap());
        let read: EventSocketRequest = psio::from_pssz(&packed).unwrap();
        let query = read.query.unwrap();
        assert_eq!(
            (
                query.sub,
                query.target.as_str(),
                query.content_type.as_deref(),
                query.body
            ),
            (18, "/pql", Some("application/octet-stream"), Some(body))
        );
        assert!(query_request(
            19,
            &Wanted {
                service: "Not A Service".into(),
                ..pql
            }
        )
        .is_err());
    }
}
