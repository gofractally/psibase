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
//! A node closes the socket of a token it no longer takes (one retired
//! elsewhere) with no reason this client could read. So when the node
//! closes a connection of somebody signed in, it is asked whose the token
//! is, once, within the pause before the next connection ([`run`]), and
//! its answer is waited for [`WHOSE_WAIT`] at most.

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
const KIND_UI: u8 = 1;
/// The number the block subscription's events come under (it has no query).
const BLOCK_SUB: u32 = 0;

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

/// A packed `UiEventBody`: its service, its type bits and its data.
fn body_parts(body: &[u8]) -> Option<(u64, u64, &[u8])> {
    let fixed = u16::from_le_bytes(body.get(0..2)?.try_into().ok()?) as usize;
    let head = body.get(2..2 + fixed)?;
    let service = u64::from_le_bytes(head.get(0..8)?.try_into().ok()?);
    let ty = u64::from_le_bytes(head.get(8..16)?.try_into().ok()?);
    let data_at = 2 + u16::from_le_bytes(head.get(16..18)?.try_into().ok()?) as usize;
    Some((service, ty, body.get(data_at..)?))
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
    /// The subscription is over: what it delivered may no longer be complete.
    Ended {
        sub: u32,
        reason: String,
    },
    /// The node closed the connection and, asked, does not take the
    /// session's token for the signed-in account's: no connection is made
    /// again, and the task is over ([`run`]).
    NotTaken,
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

/// How long a terminal waits, at most, for the node to say whose the
/// token is after it closed the socket ([`run`]).
pub const WHOSE_WAIT: Duration = Duration::from_secs(5);

/// Runs the socket until the command channel closes, for `user` ("":
/// nobody is signed in).
///
/// WHEN THE NODE CLOSES A CONNECTION THAT WAS MADE, IT IS ASKED WHOSE THE
/// TOKEN IS, ONCE, BEFORE IT IS KNOCKED AT AGAIN
/// ([`Node::takes_token_for`]). On a chain that refuses nobody a read,
/// nothing else says that a token was retired: the socket knocked on with
/// it, without end. Not the account's: [`Event::NotTaken`], and this is
/// over. The account's, or not known: the next connection, after the pause
/// it always had. The question is asked within that pause, and the next
/// knock waits for both: the pause and the answer. Asked once for a close,
/// never for a knock that came to nothing; not where nobody is signed in
/// or the session has no token; and not of a node that closed because it
/// is full (it said why, and is not asked more).
///
/// THE ANSWER IS WAITED FOR `whose_wait` AT MOST (a terminal's:
/// [`WHOSE_WAIT`]). A node that takes the question and never answers it
/// would otherwise hold the socket at "reconnecting" for as long as it is
/// silent. Past the wait the answer is "not known", and the next
/// connection is made as after any close. The wait bounds that one
/// answer: nothing is asked again because of it.
pub async fn run(
    node: Node,
    user: String,
    whose_wait: Duration,
    mut commands: mpsc::UnboundedReceiver<Command>,
    events: mpsc::UnboundedSender<Event>,
) {
    let mut wanted: HashMap<u32, Wanted> = HashMap::new();
    let mut failures = 0u32;
    let _ = events.send(Event::State(Connection::Connecting));
    loop {
        // Why the connection ended, how long to wait before the next, and
        // whether one was made at all (`closed`: it was, and it ended).
        let (reason, not_live, closed) = match node.connect_events().await {
            Err(error) => (failure(kind::LOST, format!("{error:#}")), false, false),
            Ok(mut socket) => {
                let ended = serve(
                    &node,
                    &mut socket,
                    &mut commands,
                    &events,
                    &mut wanted,
                    &mut failures,
                )
                .await;
                let _ = socket.close(None).await;
                match ended {
                    Ended::Shutdown => return,
                    Ended::Closed(reason, not_live) => (reason, not_live, true),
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
        // Whose the token is, asked once for this close.
        let asks = closed && !not_live && !user.is_empty() && node.token.is_some();
        let whose = async {
            match asks {
                true => tokio::time::timeout(whose_wait, node.takes_token_for(&user))
                    .await
                    .unwrap_or(None),
                false => None,
            }
        };
        tokio::pin!(whose);
        let (mut paused, mut answered) = (false, false);
        // Subscriptions asked for meanwhile are kept for the next connection.
        let sleep = tokio::time::sleep(Duration::from_millis(pause));
        tokio::pin!(sleep);
        while !(paused && answered) {
            tokio::select! {
                _ = &mut sleep, if !paused => paused = true,
                theirs = &mut whose, if !answered => {
                    answered = true;
                    if theirs == Some(false) {
                        let _ = events.send(Event::NotTaken);
                        return;
                    }
                }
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
    failures: &mut u32,
) -> Ended {
    let closed = |error: &dyn std::fmt::Display| {
        Ended::Closed(
            failure(kind::LOST, format!("the connection dropped: {error}")),
            false,
        )
    };
    // Who is asking, then the node's own "a block became the head".
    let hello = EventSocketRequest {
        token: node.token.clone(),
        subscribe: Some(vec![EventFilterRequest {
            service: psibase::services::transact::SERVICE,
            mask: Some(BLOCK_EVENT_BIT),
            kinds: Some(KIND_UI),
        }]),
        ..EventSocketRequest::default()
    };
    if let Err(error) = socket.send(pack(&hello)).await {
        return closed(&error);
    }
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
                            let request = EventSocketRequest { unsubscribe: Some(vec![service]), ..Default::default() };
                            let _ = socket.send(pack(&request)).await;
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
                match message {
                    EventSocketMessage::Subscribed(_) => {}
                    EventSocketMessage::Result(result) => {
                        if wanted.contains_key(&result.sub) {
                            let _ = events.send(Event::Answer {
                                sub: result.sub, block: result.block, status: result.status, body: result.body,
                            });
                        }
                    }
                    EventSocketMessage::OfBlock(block) if block.sub == BLOCK_SUB => {
                        for body in &block.events {
                            if let Some((_, ty, data)) = body_parts(body) {
                                if ty & BLOCK_EVENT_BIT != 0 {
                                    if let Some(head) = head_of(data) {
                                        let _ = events.send(Event::Head(head));
                                    }
                                }
                            }
                        }
                    }
                    EventSocketMessage::OfBlock(block) => {
                        if wanted.contains_key(&block.sub) {
                            let _ = events.send(Event::Events { sub: block.sub, block: block.block, bodies: block.events });
                        }
                    }
                    EventSocketMessage::Reset(_) => {
                        for (sub, _) in wanted.drain() {
                            let _ = events.send(Event::Ended { sub, reason: failure(kind::RESET, "the chain switched forks") });
                        }
                    }
                    EventSocketMessage::Gap(gap) => {
                        if wanted.remove(&gap.sub).is_some() {
                            let _ = events.send(Event::Ended { sub: gap.sub, reason: failure(kind::RESET, "the node no longer keeps the blocks since the answer") });
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A NODE THAT TAKES THE QUESTION AND NEVER ANSWERS IT DOES NOT HOLD
    /// THE NEXT KNOCK. The answer is waited for as long as the caller says
    /// (here 300 ms) and is then "not known": the socket is knocked at
    /// again as after any close. Here the node drops every socket and
    /// answers no question within the test's time; what the task says is
    /// that it connects, the first close, and THE SECOND CLOSE, which only
    /// a second knock brings.
    ///
    /// FAULTS CAUGHT: the answer waited for without end; a wait that is
    /// not the caller's (the terminal's five seconds); a question that
    /// got no answer taken for "not the account's".
    #[tokio::test]
    async fn a_question_the_node_never_answers_does_not_hold_the_next_knock() {
        use crate::node::tests::{node_with_a_socket, Closing};
        let never = Duration::from_secs(600);
        let nobodys = |_: &str| ("200 OK", br#"{"account":null}"#.to_vec());
        let (mut node, _seen) = node_with_a_socket(|_| Closing::Dropped, never, nobodys).await;
        node.token = Some("alices-session".into());
        let (_commands, receiver) = mpsc::unbounded_channel();
        let (events, mut heard) = mpsc::unbounded_channel();
        let wait = Duration::from_millis(300);
        tokio::spawn(run(node, "alice".to_string(), wait, receiver, events));
        let mut said = Vec::new();
        for _ in 0..3 {
            match tokio::time::timeout(Duration::from_secs(3), heard.recv()).await {
                Ok(Some(event)) => said.push(event),
                _ => break,
            }
        }
        assert!(
            matches!(
                said.as_slice(),
                [
                    Event::State(Connection::Connecting),
                    Event::State(Connection::Reconnecting(_)),
                    Event::State(Connection::Reconnecting(_))
                ]
            ),
            "{said:?}"
        );
    }

    /// THE SOCKET IS NOT KNOCKED AT AGAIN ONCE THE NODE SAID THE TOKEN IS
    /// NOT THE ACCOUNT'S, whoever listens: the task says so
    /// ([`Event::NotTaken`]) and ends by itself. And it WAITS FOR THAT
    /// ANSWER before it knocks again: here the node takes longer to
    /// answer (1.3 s) than the pause after one close (1 s).
    ///
    /// FAULTS CAUGHT: the task going on after it said so; nothing said;
    /// the next knock made when the pause is over, answer or none.
    #[tokio::test]
    async fn the_socket_is_not_knocked_at_again_once_the_node_does_not_take_the_token() {
        use crate::node::tests::{node_with_a_socket, Closing};
        let nobodys = |_: &str| ("200 OK", br#"{"account":null}"#.to_vec());
        let slow = Duration::from_millis(1300);
        let (mut node, seen) = node_with_a_socket(|_| Closing::Dropped, slow, nobodys).await;
        node.token = Some("alices-session".into());
        // (Both ends are kept: nothing but the task's own end ends it.)
        let (_commands, receiver) = mpsc::unbounded_channel();
        let (events, mut heard) = mpsc::unbounded_channel();
        let task = tokio::spawn(run(node, "alice".to_string(), WHOSE_WAIT, receiver, events));
        let ended = tokio::time::timeout(Duration::from_millis(4000), task).await;
        assert!(ended.is_ok(), "the task went on");
        let mut said = Vec::new();
        while let Ok(event) = heard.try_recv() {
            said.push(event);
        }
        assert!(matches!(said.last(), Some(Event::NotTaken)), "{said:?}");
        assert_eq!(seen.knocked(), 1);
    }

    #[test]
    fn the_head_is_read_from_a_block_event() {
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
        let head = head_of(&data).unwrap();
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
