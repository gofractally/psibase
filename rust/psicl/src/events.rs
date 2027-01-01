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
//! WHO IS ASKING: a connection's first message names the token the session
//! holds then, and so does every query's ([`query_request`]). A query the
//! node answers 401 is the sign-in's matter and ends nothing here: the
//! driver renews the sign-in and asks the same number again, on this
//! connection (`driver/renewal.rs`).
//!
//! A CONNECTION THE NODE CLOSES WITH THE CODE 4401 named a token the node
//! does not take ([`after_a_close`]): THE ONE THE NODE HOLDS THE SOCKET TO,
//! which is the last that connection named that the node took
//! ([`the_sockets_own`]), or its first message's where the node took none.
//! That token is never presented again, and nothing here connects by a
//! clock after it: the socket tells the driver ([`Event::NotTaken`]) and
//! WAITS FOR ITS WORD ([`Command::Connect`]), which comes when the session
//! holds another token. What the closed connection had not answered yet is
//! kept and asked with the next one, its plugin told nothing; what it had
//! answered is over, as at any drop.
//!
//! ONE SUBSCRIPTION PER SERVICE IS ON THE SOCKET'S LIST, IN EVERY STATE OF
//! THE SOCKET ([`lists`]): a newer one takes the place of the older one of
//! its service, which is ended in the words `replaced by a newer
//! subscription`, while a connection is open, in the pause before the next
//! one, and in the wait for the driver's word. So a connection that opens
//! is sent one query for a service: the newest that was asked for.
//!
//! A CONNECTION THE NODE CLOSES WITH ITS CODE FOR THE RULE BETWEEN TWO
//! APPS' HOSTS ([`BETWEEN_HOSTS`]) asked what the page that opened the
//! socket may not ask. Nothing a client says changes that, a sign-in
//! least of all, and the code is not to be tried again: THE SOCKET RESTS
//! for the rest of the run ([`rests`]). This client names no page when it
//! opens its socket, and a node asks the rule of no socket that names
//! none: the arm is a defence, for the day that is no longer so.
//!
//! A CONNECTION THE NODE CLOSES WITH 1012 was held to a look at its token
//! on a branch the chain left. Nothing says that the token ended: where
//! the connection had lived it is made again at once, its subscriptions
//! over as a switch of forks ends them on a socket that lives, and no
//! sign-in comes of it.
//!
//! THE SOCKET'S CLOCK IS HANDED TO IT ([`Clock`]): the pause before a
//! connection is made again is set on that clock, and the socket waits on
//! no other.

use crate::node::{Node, Socket};
use futures_util::{SinkExt, StreamExt};
use psibase::AccountNumber;
use psibase_client_plugin::{failure, kind};
use psio::{PsszPack, PsszUnpack};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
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
    /// The block's time: its header's, seconds since 1970.
    time: u32,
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

/// The chain's head, as the socket last said: for FOLLOWING the chain
/// (which block this client was told of). A signing takes nothing from it:
/// the block a transaction names, the time its sequence is counted from
/// and its budget's pair are asked of the node, once, when the person has
/// said yes ([`crate::node::Node::signing_head`]; `doc/consensus/claims.md`,
/// section 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Head {
    pub block: u32,
    /// The block's time: its header's, seconds since 1970, AS THE NODE
    /// SAID IT WITH THE BLOCK'S EVENTS ([`EventsOfBlock`]'s `time`). A
    /// node says a block's own event in that block's message.
    pub time: u32,
}

/// How the connection ends when the node sends a message that cannot be
/// read: as "not live", with the reason for a person.
fn unreadable(error: &dyn std::fmt::Display) -> Ended {
    Ended::Closed(
        failure(
            kind::HOST,
            format!(
                "the node sent a message this client cannot read ({error}): they are different versions. Start the client again; if this stays, the node needs updating. What is shown is not live."
            ),
        ),
        true,
    )
}

/// A subscription's events of a block, as the driver is told of them:
/// with the block's time as the node said it.
fn events_of(block: EventsOfBlock) -> Event {
    Event::Events {
        sub: block.sub,
        block: block.block,
        time: block.time,
        bodies: block.events,
    }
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
/// record is small). `time`: the block's time as the message said it that
/// the event came in.
fn head_of(data: &[u8], time: u32) -> Option<Head> {
    const FIXED: usize = 88;
    let header = data.len().checked_sub(FIXED).filter(|h| *h <= 4)?;
    let fields = &data[header..];
    let block = u32::from_le_bytes(fields.get(0..4)?.try_into().ok()?);
    Some(Head { block, time })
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
    /// THE DRIVER'S WORD to a socket that waits for it
    /// ([`Event::NotTaken`]): connect, and say who is asking with the
    /// token the session holds now. A socket that is not waiting does
    /// nothing with it.
    Connect,
}

#[derive(Debug)]
pub enum Event {
    /// THE NODE CLOSED THE CONNECTION WITH 4401: it does not take the
    /// token it held the socket to (`carried`: [`the_sockets_own`]). The
    /// socket waits for [`Command::Connect`].
    NotTaken {
        carried: Option<String>,
    },
    /// A connection has its first message from the node: the node takes
    /// the token the connection's first message named (`carried`). What
    /// that says of a sign-in is the driver's to know: it knows whether
    /// the connection was made at its word.
    Taken {
        carried: Option<String>,
    },
    State(Connection),
    /// THE PAUSE AFTER A CONNECTION THAT ENDED IS OVER, and the next one is
    /// being made. The state's word stays as it was (what a person is
    /// told changes when that connection lives, or ends in its turn):
    /// this says only that a connection is on its way again, until the
    /// next [`Event::State`].
    Connects,
    Answer {
        sub: u32,
        block: u32,
        status: u16,
        body: Vec<u8>,
        /// The token the query's message named ([`query_request`]): the
        /// node's answer is its word on that one.
        carried: Option<String>,
    },
    Events {
        sub: u32,
        block: u32,
        /// The block's time: its header's, seconds since 1970.
        time: u32,
        bodies: Vec<Vec<u8>>,
    },
    Head(Head),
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
    /// The token the query's message named when it was last sent.
    carried: Option<String>,
    /// The node answered the query (200) on the connection that lives.
    answered: bool,
}

impl Wanted {
    /// A subscription as it is asked for: not sent on any connection yet.
    fn asked(
        service: String,
        target: String,
        query: Vec<u8>,
        content_type: Option<String>,
    ) -> Wanted {
        Wanted {
            service,
            target,
            query,
            content_type,
            sent: false,
            carried: None,
            answered: false,
        }
    }
}

/// A SUBSCRIPTION IS PUT ON THE SOCKET'S LIST (`want`, as the number
/// `sub`). ONE SUBSCRIPTION PER SERVICE ON A SOCKET, IN EVERY STATE OF IT:
/// while a connection is open, in the pause before the next one, and in
/// the wait for the driver's word ([`the_drivers_word`]). The new one
/// takes the place of every OTHER number of its service: each leaves the
/// list and is over, and is said to be, in one sentence. THE SAME NUMBER
/// ASKED AGAIN is no new one: it is listed anew, as not sent, and nothing
/// is over.
fn lists(
    wanted: &mut HashMap<u32, Wanted>,
    events: &mpsc::UnboundedSender<Event>,
    sub: u32,
    want: Wanted,
) {
    let replaced: Vec<u32> = wanted
        .iter()
        .filter(|(old, listed)| **old != sub && listed.service == want.service)
        .map(|(old, _)| *old)
        .collect();
    for old in replaced {
        wanted.remove(&old);
        let reason = failure(kind::HOST, "replaced by a newer subscription");
        let _ = events.send(Event::Ended { sub: old, reason });
    }
    wanted.insert(sub, want);
}

fn pack(request: &EventSocketRequest) -> Message {
    Message::Binary(psio::to_pssz(request).into())
}

/// What is sent for a subscription: the query as the node is to make it,
/// AND WHO IS ASKING IT (`token`: the one the session holds when the query
/// is sent; none where it holds none). A node reads a token that comes
/// with a query as the socket's own from then on, and drops nothing the
/// socket has: so a token given at a renewal reaches a living socket with
/// the next query, and no connection is made anew for it. And a token the
/// node no longer takes costs that one query its answer (401), where the
/// token on a message of its own would close the socket for every
/// subscription on it.
fn query_request(
    sub: u32,
    wanted: &Wanted,
    token: Option<String>,
) -> anyhow::Result<EventSocketRequest> {
    let service =
        AccountNumber::from_exact(&wanted.service).map_err(|_| anyhow::anyhow!("not a service"))?;
    Ok(EventSocketRequest {
        token,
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

/// Sends the query of a subscription, with the token `node` holds now.
async fn send_query(
    node: &Node,
    socket: &mut Socket,
    sub: u32,
    wanted: &mut Wanted,
) -> anyhow::Result<()> {
    let token = node.token.get();
    let request = query_request(sub, wanted, token.clone())?;
    socket.send(pack(&request)).await?;
    wanted.sent = true;
    wanted.carried = token;
    Ok(())
}

/// THE SOCKET'S CLOCK: asked for a wait of some length, it gives the wait,
/// which ends when the clock says. The program's is the runtime's
/// ([`the_runtimes_clock`]). A test hands the socket one of its own: what
/// was set on it comes to the test, and a wait ends when the test says.
pub type Clock = Box<dyn Fn(Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send>;

/// The runtime's clock: a wait ends when its time has passed.
pub fn the_runtimes_clock() -> Clock {
    Box::new(|pause| Box::pin(tokio::time::sleep(pause)))
}

/// Runs the socket until the command channel closes. `clock`: what its
/// pauses are set on.
pub async fn run(
    node: Node,
    mut commands: mpsc::UnboundedReceiver<Command>,
    events: mpsc::UnboundedSender<Event>,
    clock: Clock,
) {
    let mut wanted: HashMap<u32, Wanted> = HashMap::new();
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
                    &mut failures,
                )
                .await;
                let _ = socket.close(None).await;
                match ended {
                    Ended::Shutdown => return,
                    Ended::Closed(reason, not_live) => (reason, not_live),
                    Ended::NotTaken(token) => {
                        if !the_drivers_word(token, &mut commands, &events, &mut wanted).await {
                            return;
                        }
                        continue;
                    }
                    // Made again at once: no pause, and nothing of the
                    // sign-in. Its subscriptions are over as the chain's
                    // switch of forks ends them on a socket that lives.
                    Ended::Switched => {
                        for (sub, _) in wanted.drain() {
                            let reason = failure(kind::RESET, "the chain switched forks");
                            let _ = events.send(Event::Ended { sub, reason });
                        }
                        let _ = events.send(Event::State(Connection::Connecting));
                        continue;
                    }
                    Ended::Refused(said) => {
                        return rests(&said, &mut commands, &events, &mut wanted).await
                    }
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
        // Subscriptions asked for meanwhile are kept for the next
        // connection: of each service the newest ([`lists`]).
        let mut sleep = clock(Duration::from_millis(pause));
        loop {
            tokio::select! {
                _ = &mut sleep => break,
                command = commands.recv() => match command {
                    None => return,
                    Some(Command::Subscribe { sub, service, target, query, content_type }) => {
                        lists(&mut wanted, &events, sub, Wanted::asked(service, target, query, content_type));
                    }
                    Some(Command::Unsubscribe { sub }) => { wanted.remove(&sub); }
                    Some(Command::Connect) => {}
                },
            }
        }
        // (The pause is over: the next connection is being made.)
        if events.send(Event::Connects).is_err() {
            return;
        }
    }
}

/// THE NODE CLOSED THE CONNECTION WITH 4401, for the token it held the
/// socket to (`token`). What that connection had answered may no longer
/// be complete: it is over, as at any drop, in the ordinary sentence with
/// the code alone (the node's text is never shown). What it had not
/// answered is kept for the next connection, and so is what is asked for
/// meanwhile, of each service the newest ([`lists`]). The driver is told,
/// and NOTHING CONNECTS UNTIL IT SAYS SO: no pause, no clock. `false`: the
/// command channel closed.
async fn the_drivers_word(
    token: String,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    events: &mpsc::UnboundedSender<Event>,
    wanted: &mut HashMap<u32, Wanted>,
) -> bool {
    let answered: Vec<u32> = wanted
        .iter()
        .filter(|(_, want)| want.answered)
        .map(|(sub, _)| *sub)
        .collect();
    for sub in answered {
        wanted.remove(&sub);
        let closed = format!("the node closed the connection ({TOKEN_NOT_TAKEN})");
        let _ = events.send(Event::Ended {
            sub,
            reason: failure(kind::LOST, closed),
        });
    }
    let _ = events.send(Event::State(Connection::Connecting));
    let _ = events.send(Event::NotTaken {
        carried: Some(token),
    });
    loop {
        match commands.recv().await {
            None => return false,
            Some(Command::Connect) => return true,
            Some(Command::Subscribe {
                sub,
                service,
                target,
                query,
                content_type,
            }) => {
                let want = Wanted::asked(service, target, query, content_type);
                lists(wanted, events, sub, want);
            }
            Some(Command::Unsubscribe { sub }) => {
                wanted.remove(&sub);
            }
        }
    }
}

/// WHAT A PERSON AND A PLUGIN ARE TOLD OF A SOCKET THAT RESTS ([`rests`]),
/// after the kind `host`: no number, and none of the node's words.
const NO_LIVE_UPDATES: &str = "the network does not send this client live updates: what is shown is not live, and signing in again does not change that";

/// THE NODE CLOSED THE CONNECTION WITH [`BETWEEN_HOSTS`]: THE SOCKET RESTS
/// for the rest of the run. `said`: the code and the node's words, for
/// the developer's log; neither is shown. Every subscription the socket
/// has is over, with the client's one sentence, and the state is "not
/// live" with it. NOTHING IS SET ON A CLOCK, AND NO WORD OF THE DRIVER'S
/// CONNECTS: what is asked from now on is not sent, and its plugin is told
/// nothing, as while a socket waits for the driver's word. This ends when
/// the command channel closes.
async fn rests(
    said: &str,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    events: &mpsc::UnboundedSender<Event>,
    wanted: &mut HashMap<u32, Wanted>,
) {
    crate::dev_log(&format!(
        "the event socket: {said}: it is not made again in this run"
    ));
    let reason = failure(kind::HOST, NO_LIVE_UPDATES);
    for (sub, _) in wanted.drain() {
        let reason = reason.clone();
        let _ = events.send(Event::Ended { sub, reason });
    }
    let _ = events.send(Event::State(Connection::NotLive(reason)));
    while commands.recv().await.is_some() {}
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

#[derive(Debug, PartialEq, Eq)]
enum Ended {
    Shutdown,
    /// (why, whether the node was merely full)
    Closed(String, bool),
    /// The node does not take the token it held the socket to: that token.
    NotTaken(String),
    /// The chain went on from another branch, under a connection that
    /// had lived.
    Switched,
    /// The rule between two apps' hosts refuses what the socket asked:
    /// the code and the node's words, for the developer's log.
    Refused(String),
}

/// THE NODE'S OWN CLOSE CODES THIS CLIENT ACTS ON, each written here and
/// nowhere else in the client's code (the node's event service has them
/// as `tokenNotTakenCode` and `betweenHostsCode`). The node does not take
/// the token it holds the socket to:
const TOKEN_NOT_TAKEN: u16 = 4401;
/// The rule between two apps' hosts refuses what the socket asked:
const BETWEEN_HOSTS: u16 = 4403;

/// THE TOKEN THE NODE HOLDS A CONNECTION TO, as this end knows it (`own`:
/// at first the one the connection's first message named), AFTER A QUERY'S
/// ANSWER (`status`; `carried`: the token the query's message named). A
/// node reads a token that comes with a query as the socket's own from
/// then on ([`query_request`]). One it answers 401 it did not take, and
/// the socket's own is as it was; so it is after a query that named none.
/// Any other status is the service's word, to a query the node asked with
/// that token.
fn the_sockets_own(own: &mut Option<String>, status: u16, carried: &Option<String>) {
    if let (false, Some(token)) = (status == 401, carried) {
        *own = Some(token.clone());
    }
}

/// WHAT A CLOSE BY THE NODE IS, BY ITS CODE ALONE (`text`, the node's words
/// with it, is shown with an ordinary close and never read). 1013: the
/// node is full, what is shown is not live, and it is asked again much
/// later. 1008: this client read too slowly. [`TOKEN_NOT_TAKEN`] ON A
/// CONNECTION THE NODE HOLDS TO A TOKEN (`named`: [`the_sockets_own`]):
/// the node does not take that token, and nothing connects again by a
/// clock ([`the_drivers_word`]). [`BETWEEN_HOSTS`], whoever asked: the
/// rule refuses what the socket asked, and the socket rests ([`rests`]).
/// 1012 ON A CONNECTION THAT HAD LIVED (`lived`: the node had said
/// something on it): the chain went on from another branch, and the
/// connection is made again at once. Every other code, the token's where
/// no token was named, and 1012 on a connection that never lived (or a
/// node that closes every connection so would be asked again without a
/// pause): a lost connection.
fn after_a_close(code: u16, text: &str, named: Option<String>, lived: bool) -> Ended {
    match (code, named) {
        (1013, _) => Ended::Closed(
            failure(
                kind::NO_PLACE,
                format!("the node is busy ({text}): what is shown is not live"),
            ),
            true,
        ),
        (1008, _) => Ended::Closed(
            failure(
                kind::TOO_SLOW,
                format!("the node closed the connection ({text})"),
            ),
            false,
        ),
        (TOKEN_NOT_TAKEN, Some(token)) => Ended::NotTaken(token),
        (BETWEEN_HOSTS, _) => {
            Ended::Refused(format!("the node closed the connection ({code} {text})"))
        }
        (1012, _) if lived => Ended::Switched,
        _ => Ended::Closed(
            failure(
                kind::LOST,
                format!("the node closed the connection ({code} {text})"),
            ),
            false,
        ),
    }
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
    // Who is asking (the token the session holds NOW: each connection's
    // hello reads the holder), then the node's own "a block became the
    // head". From then on: the token the node holds this connection to
    // ([`the_sockets_own`]).
    let mut named = node.token.get();
    let hello = EventSocketRequest {
        token: named.clone(),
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
        if let Err(error) = send_query(node, socket, *sub, want).await {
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
                    // replaces the old, which is over ([`lists`]). THE SAME
                    // NUMBER ASKED AGAIN is no new one: its query goes once
                    // more (with the token held now), and nothing is over.
                    lists(wanted, events, sub, Wanted::asked(service, target, query, content_type));
                    if let Some(want) = wanted.get_mut(&sub) {
                        if let Err(error) = send_query(node, socket, sub, want).await {
                            return closed(&error);
                        }
                    }
                }
                Some(Command::Unsubscribe { sub }) => {
                    if let Some(want) = wanted.remove(&sub) {
                        if let Ok(service) = AccountNumber::from_exact(&want.service) {
                            let request = EventSocketRequest { unsubscribe: Some(vec![service]), ..Default::default() };
                            let _ = socket.send(pack(&request)).await;
                        }
                    }
                }
                Some(Command::Connect) => {}
            },
            message = socket.next() => {
                let bytes = match message {
                    None => return Ended::Closed(failure(kind::LOST, "the connection dropped"), false),
                    Some(Err(error)) => return closed(&error),
                    Some(Ok(Message::Binary(bytes))) => bytes,
                    Some(Ok(Message::Close(frame))) => {
                        let (code, text) = frame.map(|f| (u16::from(f.code), f.reason.to_string())).unwrap_or((1005, String::new()));
                        return after_a_close(code, &text, named, live);
                    }
                    Some(Ok(_)) => continue,
                };
                let message = match psio::from_pssz::<EventSocketMessage>(&bytes) {
                    Ok(message) => message,
                    // A message that cannot be read is NOT passed over in
                    // silence: with it dropped the state stayed "live"
                    // and every view kept its first answer for good, with
                    // nothing to say why. The node and this client are of
                    // one release, so this is a node that is not this
                    // client's: the connection ends, every subscription
                    // with it, and the state says "not live" and why.
                    Err(error) => return unreadable(&error),
                };
                if !live {
                    live = true;
                    *failures = 0;
                    let _ = events.send(Event::State(Connection::Live));
                    // The node takes the token the first message named: a
                    // node closes a connection whose token it does not
                    // take, and says nothing on it.
                    let _ = events.send(Event::Taken { carried: named.clone() });
                }
                match message {
                    EventSocketMessage::Subscribed(_) => {}
                    EventSocketMessage::Result(result) => {
                        if let Some(want) = wanted.get_mut(&result.sub) {
                            want.answered |= result.status == 200;
                            the_sockets_own(&mut named, result.status, &want.carried);
                            let _ = events.send(Event::Answer {
                                sub: result.sub, block: result.block, status: result.status, body: result.body,
                                carried: want.carried.clone(),
                            });
                        }
                    }
                    EventSocketMessage::OfBlock(block) if block.sub == BLOCK_SUB => {
                        for body in &block.events {
                            if let Some((_, ty, data)) = body_parts(body) {
                                if ty & BLOCK_EVENT_BIT != 0 {
                                    if let Some(head) = head_of(data, block.time) {
                                        let _ = events.send(Event::Head(head));
                                    }
                                }
                            }
                        }
                    }
                    EventSocketMessage::OfBlock(block) => {
                        if wanted.contains_key(&block.sub) {
                            let _ = events.send(events_of(block));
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
pub(crate) mod tests {
    use super::*;
    use crate::node::tests::{node_at_a_unix_socket, FarEnd};

    /// The token a message names that a client sent on the event socket,
    /// read as the node reads the message: for a test that plays the
    /// node's end. Err: what came is no such message.
    pub(crate) fn the_token_of(message: &[u8]) -> Result<Option<String>, String> {
        psio::from_pssz::<EventSocketRequest>(message)
            .map(|request| request.token)
            .map_err(|error| format!("no message of the event socket's: {error}"))
    }

    /// What a client's message asks of the node, read as the node reads
    /// it: the token it names, the number of the query it asks, and the
    /// services whose subscriptions it lets go of. None: no message of the
    /// event socket's.
    pub(crate) fn what_a_message_asks(
        message: &[u8],
    ) -> Option<(Option<String>, Option<u32>, Vec<String>)> {
        let request = psio::from_pssz::<EventSocketRequest>(message).ok()?;
        let let_go = request.unsubscribe.unwrap_or_default();
        Some((
            request.token,
            request.query.map(|query| query.sub),
            let_go.iter().map(|service| service.to_string()).collect(),
        ))
    }

    /// Where at its service the query goes that a client's message asks
    /// (the door: `/graphql`, `/pql`), read as the node reads the message.
    /// None: no message of the event socket's, or one that asks no query.
    pub(crate) fn where_its_query_goes(message: &[u8]) -> Option<String> {
        let request = psio::from_pssz::<EventSocketRequest>(message).ok()?;
        request.query.map(|query| query.target)
    }

    /// What a node says on the event socket, for a test that plays the
    /// node's end: that a subscription was taken, at `block`.
    pub(crate) fn nodes_subscribed(block: u32) -> Message {
        let said = EventSocketMessage::Subscribed(EventsSubscribed { block });
        Message::Binary(psio::to_pssz(&said).into())
    }

    /// The node's answer to the query `sub`, read at `block`.
    pub(crate) fn nodes_answer(sub: u32, block: u32, status: u16, body: &[u8]) -> Message {
        let said = EventSocketMessage::Result(QueryResult {
            sub,
            block,
            status,
            body: body.to_vec(),
        });
        Message::Binary(psio::to_pssz(&said).into())
    }

    /// The events of `block` for the subscription `sub` (each a packed
    /// event body, handed on as it lies), with the block's time.
    pub(crate) fn nodes_events(sub: u32, block: u32, time: u32, events: &[&[u8]]) -> Message {
        let said = EventSocketMessage::OfBlock(EventsOfBlock {
            block,
            sub,
            events: events.iter().map(|event| event.to_vec()).collect(),
            time,
        });
        Message::Binary(psio::to_pssz(&said).into())
    }

    /// A node's close of an event socket: the code, and the node's words
    /// with it.
    pub(crate) fn nodes_close(code: u16, words: &'static str) -> Message {
        use tokio_tungstenite::tungstenite::protocol::{frame::coding::CloseCode, CloseFrame};
        Message::Close(Some(CloseFrame {
            code: CloseCode::from(code),
            reason: words.into(),
        }))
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
        // (the same block's time as its message says it: whole seconds)
        let head = head_of(&data, 1_799_999_200).unwrap();
        assert_eq!(
            head,
            Head {
                block: 300,
                time: 1_799_999_200
            }
        );
    }

    fn from_hex(hex: &str) -> Vec<u8> {
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    /// The bytes are the file every node's tests hold their writer against
    /// (written out by hand from the layout): the block, the subscription,
    /// each body as it lies, and the block's time, the record's last
    /// member (gofractally/psibase#2659).
    #[test]
    fn a_blocks_events_are_read_with_the_blocks_time() {
        let vectors: serde_json::Value = serde_json::from_str(include_str!(
            "../../../doc/consensus/vectors/events-of-block.json"
        ))
        .unwrap();
        let messages = vectors["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        for message in messages {
            let read =
                psio::from_pssz::<EventSocketMessage>(&from_hex(message["hex"].as_str().unwrap()))
                    .unwrap();
            let EventSocketMessage::OfBlock(read) = read else {
                panic!("not a block's events: {read:?}")
            };
            let bodies: Vec<Vec<u8>> = message["bodies"]
                .as_array()
                .unwrap()
                .iter()
                .map(|body| from_hex(body.as_str().unwrap()))
                .collect();
            assert_eq!(
                (
                    u64::from(read.block),
                    u64::from(read.sub),
                    u64::from(read.time)
                ),
                (
                    message["block"].as_u64().unwrap(),
                    message["sub"].as_u64().unwrap(),
                    message["time"].as_u64().unwrap()
                )
            );
            assert_eq!(read.events, bodies);
            // And as the driver is told of them
            let Event::Events {
                sub,
                block,
                time,
                bodies: told,
            } = events_of(read)
            else {
                panic!("not events")
            };
            assert_eq!(
                (u64::from(block), u64::from(sub), u64::from(time)),
                (
                    message["block"].as_u64().unwrap(),
                    message["sub"].as_u64().unwrap(),
                    message["time"].as_u64().unwrap()
                )
            );
            assert_eq!(told, bodies);
        }
        // (the first has a time that is no small number by chance)
        assert_eq!(messages[0]["time"].as_u64(), Some(1_766_102_400));
        // What a node sent before the time was a member, [1][12][block]
        // [sub][12] and the list, is not read: with no events, and with one.
        for before in [
            "010c00000005000000060000000c000000",
            "010c00000005000000060000000c0000000400000007",
        ] {
            assert!(
                psio::from_pssz::<EventSocketMessage>(&from_hex(before)).is_err(),
                "{before}"
            );
        }
    }

    /// A node that says one message this client reads and then one it
    /// cannot (a block's events as they were before the time was a member).
    /// What the client says of its connection, in order, until it is "not
    /// live"; and whether the client then closed the connection.
    #[tokio::test]
    async fn a_message_that_cannot_be_read_ends_the_live_state_with_the_reason() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (tcp, _) = listener.accept().await.unwrap();
            let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
            // (the client's first words: its token and the block subscription)
            socket.next().await.unwrap().unwrap();
            // EventsSubscribed(7), then the events of block 5 without the time
            for hex in ["000407000000", "010c00000005000000060000000c000000"] {
                socket
                    .send(Message::Binary(from_hex(hex).into()))
                    .await
                    .unwrap();
            }
            // Whether the client goes: a close, or the end of the stream
            loop {
                match socket.next().await {
                    None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return true,
                    Some(Ok(_)) => {}
                }
            }
        });
        let node = Node::new(
            &format!("http://psibase.localhost:{port}/"),
            None,
            None,
            false,
        )
        .unwrap();
        let (commands, receiver) = mpsc::unbounded_channel();
        let (events_tx, mut events) = mpsc::unbounded_channel();
        let running = tokio::spawn(run(node, receiver, events_tx, the_runtimes_clock()));
        commands
            .send(Command::Subscribe {
                sub: 3,
                service: "tokens".to_string(),
                target: "/graphql".to_string(),
                query: b"{ q }".to_vec(),
                content_type: None,
            })
            .unwrap();
        let mut said = Vec::new();
        let mut ended = Vec::new();
        let wait = std::time::Duration::from_secs(20);
        loop {
            match tokio::time::timeout(wait, events.recv())
                .await
                .unwrap()
                .unwrap()
            {
                Event::State(Connection::NotLive(reason)) => {
                    said.push(format!("not live: {reason}"));
                    break;
                }
                Event::State(state) => said.push(format!("{state:?}")),
                Event::Ended { sub, reason } => ended.push((sub, reason)),
                _ => {}
            }
        }
        let reason = "host: the node sent a message this client cannot read (";
        assert_eq!(said.len(), 3, "{said:?}");
        assert_eq!(&said[..2], ["Connecting", "Live"]);
        assert!(
            said[2].starts_with(&format!("not live: {reason}")),
            "{said:?}"
        );
        assert!(
            said[2].ends_with(
                "): they are different versions. Start the client again; if this stays, the node needs updating. What is shown is not live."
            ),
            "{said:?}"
        );
        // The subscription that was held ended with the same words, before
        // the state was told
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].0, 3);
        assert_eq!(format!("not live: {}", ended[0].1), said[2]);
        assert!(tokio::time::timeout(wait, server).await.unwrap().unwrap());
        running.abort();
    }

    /// An event's body and the node's own event of a block, as the node
    /// declares the two records (psibase/UiEvent.hpp): packed by the
    /// packer, for a test that plays the node.
    #[derive(PsszPack)]
    struct NodesEventBody {
        service: AccountNumber,
        r#type: u64,
        #[psio(max = 2048)]
        data: Vec<u8>,
    }
    #[allow(non_snake_case)]
    #[derive(PsszPack)]
    struct NodesBlockEvent {
        blockNum: u32,
        /// Microseconds since 1970.
        time: i64,
        producer: AccountNumber,
        commitNum: u32,
        blockId: [u8; 32],
        previous: [u8; 32],
    }

    /// THE HEAD IS TOLD WITH THE TIME THE NODE SAYS WITH THE BLOCK'S
    /// EVENTS (gofractally/psibase#2659: the last member of a block's
    /// events, seconds since 1970). A node says a block's own event, "this
    /// block became the head", in that block's message: the head the
    /// driver is told is the event's block at the message's time. THE
    /// FAULT: the message's time not handed on, so that an update of the
    /// head says another time to a plugin, or none.
    #[tokio::test]
    async fn the_head_is_told_with_the_time_the_node_says_with_the_blocks_events() {
        const TIME: u32 = 1_766_102_400;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (tcp, _) = listener.accept().await.unwrap();
            let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
            // (the client's first words: its token and the block subscription)
            socket.next().await.unwrap().unwrap();
            // Block 300 became the head: `transact`'s UI event with the
            // block event's bit, in the events of block 300.
            let event = NodesEventBody {
                service: psibase::services::transact::SERVICE,
                r#type: (1 << 56) | BLOCK_EVENT_BIT,
                data: psio::to_pssz(&NodesBlockEvent {
                    blockNum: 300,
                    time: i64::from(TIME) * 1_000_000,
                    producer: AccountNumber::from_exact("prod").unwrap(),
                    commitNum: 290,
                    blockId: [7; 32],
                    previous: [6; 32],
                }),
            };
            let said = [
                EventSocketMessage::Subscribed(EventsSubscribed { block: 299 }),
                EventSocketMessage::OfBlock(EventsOfBlock {
                    block: 300,
                    sub: BLOCK_SUB,
                    events: vec![psio::to_pssz(&event)],
                    time: TIME,
                }),
            ];
            for message in &said {
                socket
                    .send(Message::Binary(psio::to_pssz(message).into()))
                    .await
                    .unwrap();
            }
            // Until the client goes.
            while let Some(Ok(_)) = socket.next().await {}
        });
        let node = Node::new(
            &format!("http://psibase.localhost:{port}/"),
            None,
            None,
            false,
        )
        .unwrap();
        // (Held to the end: a client whose commands are gone stops.)
        let (_commands, receiver) = mpsc::unbounded_channel();
        let (events_tx, mut events) = mpsc::unbounded_channel();
        let running = tokio::spawn(run(node, receiver, events_tx, the_runtimes_clock()));
        let wait = std::time::Duration::from_secs(20);
        let head = loop {
            let event = tokio::time::timeout(wait, events.recv())
                .await
                .unwrap()
                .unwrap();
            if let Event::Head(head) = event {
                break head;
            }
        };
        assert_eq!(
            head,
            Head {
                block: 300,
                time: TIME
            }
        );
        running.abort();
        server.abort();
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
            carried: None,
            answered: false,
        };
        let sent = query_request(17, &text, None).unwrap().query.unwrap();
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

        // A pql request is bytes that are no text: they arrive as they are,
        // and with them what the node is to say they are, as it was given
        // (driver.rs, `subscription`: `application/x-pql`). THE FAULT: the
        // type left out of what is sent, so that the node says its default.
        let body = vec![0xff, 0x00, 0xc3, 0x28, 0x80];
        let pql = Wanted {
            service: "forum".into(),
            target: "/pql".into(),
            query: body.clone(),
            content_type: Some("application/x-pql".into()),
            sent: false,
            carried: None,
            answered: false,
        };
        let packed = psio::to_pssz(&query_request(18, &pql, None).unwrap());
        let read: EventSocketRequest = psio::from_pssz(&packed).unwrap();
        let query = read.query.unwrap();
        assert_eq!(
            (
                query.sub,
                query.target.as_str(),
                query.content_type.as_deref(),
                query.body
            ),
            (18, "/pql", Some("application/x-pql"), Some(body))
        );
        assert!(query_request(
            19,
            &Wanted {
                service: "Not A Service".into(),
                ..pql
            },
            None
        )
        .is_err());
    }

    /// WHAT FOLLOWS A CLOSE BY THE NODE GOES BY THE CLOSE'S CODE ALONE.
    /// 4401 on a connection the node holds to a token: the node
    /// does not take that token, whatever words came with the code, and
    /// the socket waits for the driver's word: no sentence, no pause.
    /// 1013: the node is full, and what is shown is not live. 1008: this
    /// client read too slowly. Another code is a lost connection, in the
    /// node's words. THE FAULT: 4401 taken for an ordinary close, which
    /// connects again by the clock with the token the node closed it for;
    /// the words read, not the code; a full node asked again as soon as a
    /// lost one; a slow reader told that the connection was lost.
    #[test]
    fn what_follows_a_close_goes_by_its_code_and_4401_waits_for_the_drivers_word() {
        let named = || Some("alices-session".to_string());
        assert_eq!(
            (
                after_a_close(4401, "invalid_token", named(), true),
                after_a_close(4401, "anything else", named(), true),
                after_a_close(1013, "full", named(), true),
                after_a_close(1008, "too slow", named(), true),
                after_a_close(1006, "", named(), true),
            ),
            (
                Ended::NotTaken("alices-session".to_string()),
                Ended::NotTaken("alices-session".to_string()),
                Ended::Closed(
                    failure(
                        kind::NO_PLACE,
                        "the node is busy (full): what is shown is not live"
                    ),
                    true
                ),
                Ended::Closed(
                    failure(kind::TOO_SLOW, "the node closed the connection (too slow)"),
                    false
                ),
                Ended::Closed(
                    failure(kind::LOST, "the node closed the connection (1006 )"),
                    false
                ),
            )
        );
    }

    /// A 4401 ON A CONNECTION THAT NAMED NO TOKEN is an
    /// ordinary lost connection: there is no token the node could have
    /// refused and nothing to renew, and the socket connects again by its
    /// clock, as after any drop. THE FAULT: such a close taken for the
    /// sign-in's, which leaves the socket waiting for a word that nothing
    /// brings.
    #[test]
    fn a_4401_where_no_token_was_named_is_an_ordinary_lost_connection() {
        assert_eq!(
            after_a_close(4401, "invalid_token", None, true),
            Ended::Closed(
                failure(
                    kind::LOST,
                    "the node closed the connection (4401 invalid_token)"
                ),
                false
            )
        );
    }

    /// A CLOSE WITH 4403 IS THE RULE'S REFUSAL WHOEVER ASKED, AND WHAT THE
    /// NODE SAID IS KEPT FOR THE DEVELOPER'S LOG. On a connection that
    /// named a token and had lived, and on one that named none and had
    /// not: the refusal that is not tried again, with the number and the
    /// node's words as the log is given them. (Neither is shown: what a
    /// person reads is the client's own sentence.) THE FAULT: the node's
    /// words left out of what the log is given.
    #[test]
    fn a_4403_is_the_rules_refusal_whoever_asked_and_keeps_the_nodes_words_for_the_log() {
        let said = || Ended::Refused("the node closed the connection (4403 not yours)".to_string());
        let named = Some("alices-session".to_string());
        assert_eq!(
            (
                after_a_close(4403, "not yours", named, true),
                after_a_close(4403, "not yours", None, false),
            ),
            (said(), said())
        );
    }

    /// THE TOKEN THE NODE HOLDS A CONNECTION TO, AFTER A QUERY'S ANSWER.
    /// On a connection whose first message named one token: a query that
    /// named another and is answered 401: the node did not take that one,
    /// and the socket's own is as it was; a query that named none, and is
    /// answered: as it was; a query that named another, which its service
    /// refuses in words of its own (404): the node asked it with that
    /// token, the socket's own from then on. And on a connection whose
    /// first message named none: the token of a query that is answered.
    /// (A query that names another token and is answered, on a connection
    /// that named one: `driver/renewal.rs` holds it, with what follows.)
    /// THE FAULT: a token the node refused read as the socket's own; the
    /// socket's own forgotten at a query that named none, so that the 4401
    /// for it is read as an ordinary lost connection; a token read as the
    /// socket's own only where the service answered 200; no token ever
    /// read as the own of a socket whose first message named none.
    #[test]
    fn the_sockets_own_token_is_the_last_it_named_that_the_node_took() {
        let after = |first: Option<&str>, status: u16, carried: Option<&str>| {
            let mut own = first.map(str::to_string);
            the_sockets_own(&mut own, status, &carried.map(str::to_string));
            own
        };
        assert_eq!(
            (
                after(Some("first"), 401, Some("refused")),
                after(Some("first"), 200, None),
                after(Some("first"), 404, Some("second")),
                after(None, 200, Some("second")),
            ),
            (
                Some("first".to_string()),
                Some("first".to_string()),
                Some("second".to_string()),
                Some("second".to_string()),
            )
        );
    }

    /// A NODE'S EVENT SOCKETS, PLAYED FOR THE SOCKET'S OWN TESTS: the node
    /// says `says[n]` to its connection number n when that connection's
    /// first message has come, and nothing after it; it takes no
    /// connection beyond those. The node client to reach it with, which
    /// holds `token`; and the tokens the connections' first messages
    /// named, as they come.
    async fn a_node_that_says(
        token: &str,
        says: Vec<Message>,
    ) -> (Node, mpsc::UnboundedReceiver<Option<String>>) {
        let plays = says.into_iter().map(|says| vec![Plays::Says(says)]);
        a_node_that_plays(token, plays.collect()).await
    }

    /// What a played node does on a connection whose first message has
    /// come ([`a_node_that_plays`]).
    enum Plays {
        /// It says this.
        Says(Message),
        /// It waits until the client's next message has come.
        Hears,
    }

    /// A NODE'S EVENT SOCKETS, PLAYED STEP BY STEP: when the first message
    /// of its connection number n has come, the node goes through
    /// `plays[n]` in order, and does nothing after it; it takes no
    /// connection beyond those. The node client to reach it with, which
    /// holds `token`; and the tokens the connections' first messages
    /// named, as they come.
    async fn a_node_that_plays(
        token: &str,
        plays: Vec<Vec<Plays>>,
    ) -> (Node, mpsc::UnboundedReceiver<Option<String>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (got, hellos) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            // (Each connection stays as the node left it until the test ends.)
            let mut open = Vec::new();
            for plays in plays {
                let (tcp, _) = listener.accept().await.unwrap();
                let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
                let Some(Ok(hello)) = socket.next().await else {
                    return;
                };
                let _ = got.send(the_token_of(&hello.into_data()).unwrap_or_default());
                for play in plays {
                    match play {
                        Plays::Says(says) => drop(socket.send(says).await),
                        Plays::Hears => drop(socket.next().await),
                    }
                }
                open.push(socket);
            }
            std::future::pending::<()>().await;
        });
        let api = format!("http://psibase.localhost:{port}/");
        let node = Node::new(&api, None, None, false).unwrap();
        node.token.set(Some(token.to_string()));
        (node, hellos)
    }

    /// What was set on a test's clock: the wait's length, and its end,
    /// which the test holds. The wait ends when the test says so, or lets
    /// go of its end, and never by itself.
    type Set = (Duration, tokio::sync::oneshot::Sender<()>);

    /// A CLOCK OF THE TEST'S OWN for the socket: each wait set on it comes
    /// to the test when it is set, whatever its length.
    fn a_clock_of_the_tests() -> (Clock, mpsc::UnboundedReceiver<Set>) {
        let (set, sets) = mpsc::unbounded_channel();
        let clock: Clock = Box::new(move |pause| {
            let (end, ended) = tokio::sync::oneshot::channel();
            let _ = set.send((pause, end));
            Box::pin(async move {
                let _ = ended.await;
            })
        });
        (clock, sets)
    }

    /// What came to a test of the socket.
    enum Came {
        /// The socket said it.
        Said(Event),
        /// A wait was set on the socket's clock.
        Set(Set),
    }

    /// What comes next: something the socket said, or a wait set on its
    /// clock (the socket's words first, where both are there). None:
    /// neither within 20 s.
    async fn what_came(
        events: &mut mpsc::UnboundedReceiver<Event>,
        sets: &mut mpsc::UnboundedReceiver<Set>,
    ) -> Option<Came> {
        let came = async {
            tokio::select! {
                biased;
                Some(event) = events.recv() => Some(Came::Said(event)),
                Some(set) = sets.recv() => Some(Came::Set(set)),
                else => None,
            }
        };
        let within = Duration::from_secs(20);
        tokio::time::timeout(within, came).await.ok().flatten()
    }

    /// The tokens the connections' first messages named, as the node has
    /// them by now.
    fn named_so_far(hellos: &mut mpsc::UnboundedReceiver<Option<String>>) -> Vec<Option<String>> {
        let mut named = Vec::new();
        while let Ok(token) = hellos.try_recv() {
            named.push(token);
        }
        named
    }

    /// NO CLOCK CONNECTS THE SOCKET AFTER A 4401: ONLY THE DRIVER'S WORD
    /// DOES. The node closes the first connection 4401. The socket says
    /// that it is connecting and that the token is not taken, AND SETS
    /// NOTHING ON ITS CLOCK, which is the test's own here: a wait shows
    /// when it is set, whatever its length. At the driver's word, with
    /// another token in the holder, the socket connects, names that token,
    /// and lives. THE FAULT: a wait set on the clock after a 4401, however
    /// long, at whose end the socket connects by itself.
    #[tokio::test]
    async fn after_a_4401_nothing_is_set_on_the_clock_and_the_drivers_word_connects() {
        let says = vec![nodes_close(4401, "invalid_token"), nodes_subscribed(7)];
        let (node, mut hellos) = a_node_that_says("alices-session", says).await;
        let (clock, mut sets) = a_clock_of_the_tests();
        let (commands, receiver) = mpsc::unbounded_channel();
        let (events_tx, mut events) = mpsc::unbounded_channel();
        let running = tokio::spawn(run(node.clone(), receiver, events_tx, clock));
        // Until the node took a connection's token; or a wait is set on
        // the clock; or nothing comes.
        let mut came = Vec::new();
        loop {
            match what_came(&mut events, &mut sets).await {
                Some(Came::Said(Event::State(state))) => came.push(format!("{state:?}")),
                Some(Came::Said(Event::NotTaken { carried })) => {
                    came.push(format!("not taken: {carried:?}"));
                    // The driver's word, with another token.
                    node.token.set(Some("the-next".to_string()));
                    commands.send(Command::Connect).unwrap();
                }
                Some(Came::Said(Event::Taken { carried })) => {
                    came.push(format!("taken: {carried:?}"));
                    break;
                }
                Some(Came::Said(_)) => {}
                Some(Came::Set((pause, _))) => {
                    came.push(format!("set on the clock: {} ms", pause.as_millis()));
                    break;
                }
                None => {
                    came.push("nothing more in 20 s".to_string());
                    break;
                }
            }
        }
        assert_eq!(
            (came, named_so_far(&mut hellos)),
            (
                vec![
                    "Connecting".to_string(),
                    "Connecting".to_string(),
                    "not taken: Some(\"alices-session\")".to_string(),
                    "Live".to_string(),
                    "taken: Some(\"the-next\")".to_string(),
                ],
                vec![
                    Some("alices-session".to_string()),
                    Some("the-next".to_string())
                ]
            )
        );
        running.abort();
    }

    /// A LOST CONNECTION'S PAUSE IS SET ON THE CLOCK THE SOCKET WAS HANDED,
    /// AND THE SOCKET CONNECTS WHEN THAT WAIT ENDS. The node closes the
    /// first connection as it goes away (1001): an ordinary close. The
    /// socket says that it is connecting again, and why, and sets one wait
    /// on its clock: one second, the first pause. The test ends the wait:
    /// the socket connects, names the token the session holds, and lives.
    /// THE FAULT: a pause waited on another clock than the one handed (the
    /// runtime's): the socket's waits are then out of a test's sight, one
    /// set after a 4401 among them.
    #[tokio::test]
    async fn a_lost_connections_pause_is_set_on_the_clock_the_socket_was_handed() {
        let says = vec![nodes_close(1001, "going away"), nodes_subscribed(7)];
        let (node, mut hellos) = a_node_that_says("alices-session", says).await;
        let (clock, mut sets) = a_clock_of_the_tests();
        let (_commands, receiver) = mpsc::unbounded_channel();
        let (events_tx, mut events) = mpsc::unbounded_channel();
        let running = tokio::spawn(run(node, receiver, events_tx, clock));
        // Until the node took a connection's token; or nothing comes.
        let mut came = Vec::new();
        loop {
            match what_came(&mut events, &mut sets).await {
                Some(Came::Said(Event::State(state))) => came.push(format!("{state:?}")),
                Some(Came::Said(Event::Taken { carried })) => {
                    came.push(format!("taken: {carried:?}"));
                    break;
                }
                Some(Came::Said(_)) => {}
                Some(Came::Set((pause, end))) => {
                    came.push(format!("set on the clock: {} ms", pause.as_millis()));
                    // The wait ends.
                    let _ = end.send(());
                }
                None => {
                    came.push("nothing more in 20 s".to_string());
                    break;
                }
            }
        }
        let lost = failure(
            kind::LOST,
            "the node closed the connection (1001 going away)",
        );
        assert_eq!(
            (came, named_so_far(&mut hellos)),
            (
                vec![
                    "Connecting".to_string(),
                    format!("{:?}", Connection::Reconnecting(lost)),
                    "set on the clock: 1000 ms".to_string(),
                    "Live".to_string(),
                    "taken: Some(\"alices-session\")".to_string(),
                ],
                vec![
                    Some("alices-session".to_string()),
                    Some("alices-session".to_string())
                ]
            )
        );
        running.abort();
    }

    /// WHEN ITS PAUSE IS OVER THE SOCKET SAYS THAT A CONNECTION IS BEING
    /// MADE, and not before. The node closes the first connection as it
    /// goes away: the socket says that it is connecting again, and why,
    /// and sets its pause on the clock. The test ends that wait: THEN the
    /// socket says that it connects, and after that the connection lives.
    /// (Its state's word is not changed by it: no state comes in between.)
    /// THE FAULTS: a socket that says nothing when its pause is over (the
    /// driver cannot tell the pause from the connection made after it);
    /// and one that says it before the pause.
    #[tokio::test]
    async fn when_its_pause_is_over_the_socket_says_that_a_connection_is_being_made() {
        let says = vec![nodes_close(1001, "going away"), nodes_subscribed(7)];
        let (node, _hellos) = a_node_that_says("alices-session", says).await;
        let (clock, mut sets) = a_clock_of_the_tests();
        let (_commands, receiver) = mpsc::unbounded_channel();
        let (events_tx, mut events) = mpsc::unbounded_channel();
        let running = tokio::spawn(run(node, receiver, events_tx, clock));
        // Until the node took a connection's token; or nothing comes.
        let mut came = Vec::new();
        loop {
            match what_came(&mut events, &mut sets).await {
                Some(Came::Said(Event::State(state))) => came.push(format!("{state:?}")),
                Some(Came::Said(Event::Connects)) => came.push("connects".to_string()),
                Some(Came::Said(Event::Taken { .. })) => break,
                Some(Came::Said(_)) => {}
                Some(Came::Set((_, end))) => {
                    came.push("the pause is set, and ends".to_string());
                    let _ = end.send(());
                }
                None => {
                    came.push("nothing more in 20 s".to_string());
                    break;
                }
            }
        }
        let lost = failure(
            kind::LOST,
            "the node closed the connection (1001 going away)",
        );
        assert_eq!(
            came,
            [
                "Connecting".to_string(),
                format!("{:?}", Connection::Reconnecting(lost)),
                "the pause is set, and ends".to_string(),
                "connects".to_string(),
                "Live".to_string(),
            ]
        );
        running.abort();
    }

    /// A SOCKET RUN AGAINST A PLAYED NODE, for the tests of what it does
    /// at a close: its command channel, what it says, the waits it sets on
    /// the test's own clock, and the tokens its connections named.
    struct Run {
        node: Node,
        commands: Option<mpsc::UnboundedSender<Command>>,
        events: mpsc::UnboundedReceiver<Event>,
        sets: mpsc::UnboundedReceiver<Set>,
        hellos: mpsc::UnboundedReceiver<Option<String>>,
        running: Option<tokio::task::JoinHandle<()>>,
        /// The ends of the waits that stand: a wait whose end is let go of
        /// is over.
        standing: Vec<tokio::sync::oneshot::Sender<()>>,
    }

    /// What a test does when a socket said or set a thing ([`Run::says`]).
    enum Then {
        GoesOn,
        /// Shop's subscription is asked for, as number 1.
        Asks,
        /// The wait just set ends.
        TheWaitEnds,
        /// The test has what it follows the socket for. (A wait just set
        /// stands.)
        Stops,
    }

    /// What a socket said, as a word of [`Run::says`]: a state; that the
    /// node took a connection's token, or did not; a subscription's end
    /// with its reason. None for what these tests do not follow.
    fn word_of(said: Event) -> Option<String> {
        match said {
            Event::State(state) => Some(format!("{state:?}")),
            Event::Taken { carried } => Some(format!("taken: {carried:?}")),
            Event::NotTaken { carried } => Some(format!("not taken: {carried:?}")),
            Event::Ended { sub, reason } => Some(format!("ended {sub}: {reason}")),
            _ => None,
        }
    }

    impl Run {
        /// The socket of alice's session, at a node that plays `plays`.
        async fn at(plays: Vec<Vec<Plays>>) -> Run {
            let (node, hellos) = a_node_that_plays("alices-session", plays).await;
            let (clock, sets) = a_clock_of_the_tests();
            let (commands, receiver) = mpsc::unbounded_channel();
            let (events_tx, events) = mpsc::unbounded_channel();
            let running = tokio::spawn(run(node.clone(), receiver, events_tx, clock));
            Run {
                node,
                commands: Some(commands),
                events,
                sets,
                hellos,
                running: Some(running),
                standing: Vec::new(),
            }
        }

        /// A subscription of shop's is asked for, as number `sub`.
        fn asks(&self, sub: u32) {
            let command = Command::Subscribe {
                sub,
                service: "shop".to_string(),
                target: "/graphql".to_string(),
                query: b"{ mine }".to_vec(),
                content_type: None,
            };
            if let Some(commands) = &self.commands {
                let _ = commands.send(command);
            }
        }

        /// WHAT THE SOCKET SAYS AND SETS, AS WORDS, in the order it comes,
        /// until `then` stops: what it said ([`word_of`]), and each wait it
        /// set on the clock, with its length. Or until nothing comes for
        /// 20 s, which is the last word then.
        async fn says(&mut self, mut then: impl FnMut(&str) -> Then) -> Vec<String> {
            let mut came = Vec::new();
            loop {
                let (word, end) = match what_came(&mut self.events, &mut self.sets).await {
                    Some(Came::Said(said)) => match word_of(said) {
                        Some(word) => (word, None),
                        None => continue,
                    },
                    Some(Came::Set((pause, end))) => (
                        format!("set on the clock: {} ms", pause.as_millis()),
                        Some(end),
                    ),
                    None => {
                        came.push("nothing more in 20 s".to_string());
                        return came;
                    }
                };
                let next = then(&word);
                came.push(word);
                match (next, end) {
                    (Then::TheWaitEnds, Some(end)) => drop(end.send(())),
                    (Then::Stops, end) => {
                        self.standing.extend(end);
                        return came;
                    }
                    (next, end) => {
                        self.standing.extend(end);
                        if let Then::Asks = next {
                            self.asks(1)
                        }
                    }
                }
            }
        }

        /// THE SOCKET ENDS: its command channel closes, and its task is
        /// over (or that it is not, after 20 s, is the first word). What
        /// it said and set after what the test followed it for, as words.
        async fn ends(&mut self) -> Vec<String> {
            self.commands = None;
            let mut left = Vec::new();
            if let Some(running) = self.running.take() {
                let within = Duration::from_secs(20);
                if tokio::time::timeout(within, running).await.is_err() {
                    left.push("the socket's task is not over in 20 s".to_string());
                }
            }
            while let Ok(said) = self.events.try_recv() {
                left.extend(word_of(said));
            }
            while let Ok((pause, end)) = self.sets.try_recv() {
                left.push(format!("set on the clock: {} ms", pause.as_millis()));
                self.standing.push(end);
            }
            left
        }
    }

    /// A CONNECTION OF THE TEST'S OWN to a played node: its first message
    /// names `token`. Whether the node said something to it (within 20 s).
    /// A played node takes its connections one after another: so where
    /// this token stands among those the node got says how many
    /// connections were made before this one.
    async fn a_connection_of_the_tests_own(node: &Node, token: &str) -> bool {
        let hello = EventSocketRequest {
            token: Some(token.to_string()),
            ..EventSocketRequest::default()
        };
        let answered = async {
            let mut socket = node.connect_events().await.ok()?;
            socket.send(pack(&hello)).await.ok()?;
            socket.next().await?.ok()
        };
        let within = Duration::from_secs(20);
        let answered = tokio::time::timeout(within, answered).await;
        answered.ok().flatten().is_some()
    }

    /// The words a node closes a socket with for the rule between two
    /// apps' hosts: as its HTTP service says them of a page's request.
    const THE_RULES_WORDS: &str =
        "{\"error\":\"a page may not ask another app's host; use /proxy/<service>/ on its own host\"}";

    /// What a subscription, and the screen, are told of a socket the node
    /// closed for that rule: the kind `host` and the client's one
    /// sentence. No number, and none of the node's words.
    const RESTS_TOLD: &str = "host: the network does not send this client live updates: what is shown is not live, and signing in again does not change that";

    /// THE SOCKET UP TO THE NODE'S CLOSE FOR THE RULE BETWEEN TWO APPS'
    /// HOSTS. The node takes the connection, and shop's subscription is
    /// asked for when it lives; the node, which then has its query, closes
    /// the connection with the code 4403 and the rule's words. What the
    /// socket said and set up to its word that what is shown is not live,
    /// or to a wait it set on its clock. (The node would take two
    /// connections more.)
    async fn a_socket_the_rule_closed() -> (Run, Vec<String>) {
        let closes = nodes_close(4403, THE_RULES_WORDS);
        let plays = vec![
            vec![
                Plays::Says(nodes_subscribed(7)),
                Plays::Hears,
                Plays::Says(closes),
            ],
            vec![Plays::Says(nodes_subscribed(8))],
            vec![Plays::Says(nodes_subscribed(9))],
        ];
        let mut run = Run::at(plays).await;
        let came = run.says(|word| match word {
            word if word.starts_with("taken") => Then::Asks,
            word if word.starts_with("NotLive") || word.starts_with("set on") => Then::Stops,
            _ => Then::GoesOn,
        });
        let came = came.await;
        (run, came)
    }

    /// What a socket says up to its rest, where the node closed it for the
    /// rule between hosts ([`a_socket_the_rule_closed`]): it lives, its
    /// one subscription is ended with the client's sentence, and the
    /// state is "not live" with the same sentence.
    fn up_to_its_rest() -> Vec<String> {
        vec![
            "Connecting".to_string(),
            "Live".to_string(),
            "taken: Some(\"alices-session\")".to_string(),
            format!("ended 1: {RESTS_TOLD}"),
            format!("{:?}", Connection::NotLive(RESTS_TOLD.to_string())),
        ]
    }

    /// A SOCKET THE NODE CLOSES WITH 4403 RESTS, AND IS NOT MADE AGAIN.
    /// The rule between two apps' hosts refuses what the socket asked, and
    /// nothing a client says changes that: the node's own word is that
    /// the code is not to be tried again. The socket ends its
    /// subscription with the client's sentence, says that what is shown
    /// is not live, AND SETS NOTHING ON ITS CLOCK; the node has had one
    /// connection when the socket ends. THE FAULT: the close taken for a
    /// lost connection, which sets a wait on the clock and connects again
    /// at its end, again and again for as long as the client runs, and
    /// shows the number and the node's words.
    #[tokio::test]
    async fn a_socket_the_node_closes_4403_rests_and_is_not_made_again() {
        let (mut run, came) = a_socket_the_rule_closed().await;
        let left = run.ends().await;
        assert_eq!(
            (came, left, named_so_far(&mut run.hellos)),
            (
                up_to_its_rest(),
                Vec::<String>::new(),
                vec![Some("alices-session".to_string())]
            )
        );
    }

    /// WHAT IS ASKED OF A SOCKET THAT RESTS IS NOT SENT. The socket rests
    /// (the node closed it 4403); a subscription is asked for after, and
    /// the socket ends. The next connection the node takes is then the
    /// test's own: the socket made none for what was asked. THE FAULT: a
    /// subscription asked for later wakes the socket, which connects and
    /// sends it.
    #[tokio::test]
    async fn what_is_asked_of_a_socket_that_rests_is_not_sent() {
        let (mut run, came) = a_socket_the_rule_closed().await;
        run.asks(2);
        run.ends().await;
        let answered = a_connection_of_the_tests_own(&run.node, "the-tests-own").await;
        assert_eq!(
            (
                came.last().cloned(),
                answered,
                named_so_far(&mut run.hellos)
            ),
            (
                up_to_its_rest().last().cloned(),
                true,
                vec![
                    Some("alices-session".to_string()),
                    Some("the-tests-own".to_string())
                ]
            )
        );
    }

    /// A SOCKET THAT RESTS SAYS ITS SENTENCE ONCE. The socket rests (the
    /// node closed it 4403) and has ended the subscription it had; a
    /// subscription asked for after is told nothing: nothing more is
    /// said, and nothing is set on the clock, when the socket ends. THE
    /// FAULT: every subscription asked for later is ended at once with
    /// the sentence, so that a plugin that asks again at once is told it
    /// again and again.
    #[tokio::test]
    async fn a_socket_that_rests_says_its_sentence_once() {
        let (mut run, came) = a_socket_the_rule_closed().await;
        run.asks(2);
        let left = run.ends().await;
        assert_eq!((came, left), (up_to_its_rest(), Vec::<String>::new()));
    }

    /// A CONNECTION THAT LIVED AND IS CLOSED 1012 IS MADE AGAIN AT ONCE.
    /// The chain went on from another branch: the node closes the socket
    /// with an ordinary close, the code 1012. The connection had lived,
    /// with shop's subscription on it. The subscription ends as it does
    /// where the node says on a living socket that the chain switched
    /// forks, and the socket connects again WITH NOTHING SET ON ITS CLOCK,
    /// names the token the session holds, and lives; it does not say that
    /// the token is not taken. THE FAULT: the close taken for a lost
    /// connection, which waits on the clock and says "reconnecting" with
    /// the number and the node's words.
    #[tokio::test]
    async fn a_connection_that_lived_and_is_closed_1012_is_made_again_at_once() {
        let closes = nodes_close(1012, "branch switched");
        let plays = vec![
            vec![
                Plays::Says(nodes_subscribed(7)),
                Plays::Hears,
                Plays::Says(closes),
            ],
            vec![Plays::Says(nodes_subscribed(8))],
        ];
        let mut run = Run::at(plays).await;
        let mut taken = 0;
        let came = run.says(|word| match word {
            word if word.starts_with("taken") => {
                taken += 1;
                match taken {
                    1 => Then::Asks,
                    _ => Then::Stops,
                }
            }
            word if word.starts_with("set on") || word.starts_with("not taken") => Then::Stops,
            _ => Then::GoesOn,
        });
        let came = came.await;
        let alices = "taken: Some(\"alices-session\")".to_string();
        assert_eq!(
            (came, named_so_far(&mut run.hellos)),
            (
                vec![
                    "Connecting".to_string(),
                    "Live".to_string(),
                    alices.clone(),
                    "ended 1: reset: the chain switched forks".to_string(),
                    "Connecting".to_string(),
                    "Live".to_string(),
                    alices,
                ],
                vec![
                    Some("alices-session".to_string()),
                    Some("alices-session".to_string())
                ]
            )
        );
    }

    /// A 1012 ON A CONNECTION THAT NEVER LIVED TAKES THE ORDINARY PAUSE.
    /// The node closes the connection 1012 before it said anything on it.
    /// That is a lost connection as any other: the socket says that it is
    /// connecting again, and why, and sets its first pause on the clock;
    /// when that wait ends it connects, and lives. THE FAULT: such a
    /// connection made again at once too, so that a node that closes
    /// every connection so is asked again without a pause, for ever.
    #[tokio::test]
    async fn a_1012_on_a_connection_that_never_lived_takes_the_ordinary_pause() {
        let plays = vec![
            vec![Plays::Says(nodes_close(1012, "branch switched"))],
            vec![Plays::Says(nodes_subscribed(8))],
        ];
        let mut run = Run::at(plays).await;
        let came = run.says(|word| match word {
            word if word.starts_with("set on") => Then::TheWaitEnds,
            word if word.starts_with("taken") => Then::Stops,
            _ => Then::GoesOn,
        });
        let came = came.await;
        let lost = failure(
            kind::LOST,
            "the node closed the connection (1012 branch switched)",
        );
        assert_eq!(
            (came, named_so_far(&mut run.hellos)),
            (
                vec![
                    "Connecting".to_string(),
                    format!("{:?}", Connection::Reconnecting(lost)),
                    "set on the clock: 1000 ms".to_string(),
                    "Live".to_string(),
                    "taken: Some(\"alices-session\")".to_string(),
                ],
                vec![
                    Some("alices-session".to_string()),
                    Some("alices-session".to_string())
                ]
            )
        );
    }

    /// THE SOCKET OF ALICE'S SESSION AT A NODE THAT LISTENS ON A UNIX
    /// SOCKET, in a folder the test makes, and binds no port
    /// ([`node_at_a_unix_socket`]). It runs on a clock of the test's own.
    /// The test has the node's end of each connection the socket makes,
    /// and says what the node does on it. The socket's task ends, and the
    /// folder is removed, with this.
    struct AtASocket {
        dir: std::path::PathBuf,
        node: Node,
        commands: mpsc::UnboundedSender<Command>,
        events: mpsc::UnboundedReceiver<Event>,
        sets: mpsc::UnboundedReceiver<Set>,
        far_ends: mpsc::UnboundedReceiver<FarEnd>,
        running: tokio::task::JoinHandle<()>,
    }

    impl Drop for AtASocket {
        fn drop(&mut self) {
            self.running.abort();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl AtASocket {
        /// `name`: the folder's, apart from every other test's.
        fn begins(name: &str) -> AtASocket {
            let dir = format!("/tmp/psicl-ns-{}-{name}", std::process::id());
            let dir = std::path::PathBuf::from(dir);
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let (sockets, far_ends) = mpsc::unbounded_channel();
            let play = |_: &str, _: &[u8]| ("404 Not Found", String::new(), Vec::new());
            let (node, _, _) = node_at_a_unix_socket(&dir.join("node"), play, Some(sockets), None);
            node.token.set(Some("alices-session".to_string()));
            let (clock, sets) = a_clock_of_the_tests();
            let (commands, receiver) = mpsc::unbounded_channel();
            let (events_tx, events) = mpsc::unbounded_channel();
            let running = tokio::spawn(run(node.clone(), receiver, events_tx, clock));
            AtASocket {
                dir,
                node,
                commands,
                events,
                sets,
                far_ends,
                running,
            }
        }

        /// The node's end of the next connection the socket makes, its
        /// first message read. None: none came within 20 s.
        async fn the_next_connection(&mut self) -> Option<FarEnd> {
            let came = async {
                let mut far = self.far_ends.recv().await?;
                far.next().await?.ok()?;
                Some(far)
            };
            let within = Duration::from_secs(20);
            tokio::time::timeout(within, came).await.ok().flatten()
        }

        /// A subscription of `service`'s is asked for, as the number
        /// `sub`, with the query `query`.
        fn asks(&self, sub: u32, service: &str, query: &str) {
            let _ = self.commands.send(Command::Subscribe {
                sub,
                service: service.to_string(),
                target: "/graphql".to_string(),
                query: query.as_bytes().to_vec(),
                content_type: None,
            });
        }

        /// THE SOCKET RUNS UNTIL IT IS WHERE `when` SAYS, after what the
        /// node said on the first connection: for the pause, until its
        /// wait is set on the clock (that wait's end, which the test
        /// holds); for the driver's word, until the socket says that the
        /// token is not taken. None: no wait stands on the clock.
        async fn is_there(&mut self, when: When) -> Option<tokio::sync::oneshot::Sender<()>> {
            if let When::Open = when {
                return None;
            }
            loop {
                match what_came(&mut self.events, &mut self.sets).await {
                    Some(Came::Set((_, end))) => return Some(end),
                    Some(Came::Said(Event::NotTaken { .. })) | None => return None,
                    Some(Came::Said(_)) => {}
                }
            }
        }

        /// The next subscription the socket says is over, as a word
        /// ([`word_of`]). None: it said none within 20 s.
        async fn the_next_end(&mut self) -> Option<String> {
            loop {
                match what_came(&mut self.events, &mut self.sets).await {
                    Some(Came::Said(said @ Event::Ended { .. })) => return word_of(said),
                    Some(_) => {}
                    None => return None,
                }
            }
        }

        /// The subscriptions the socket said were over by now, as words.
        fn the_ends_so_far(&mut self) -> Vec<String> {
            let mut over = Vec::new();
            while let Ok(said) = self.events.try_recv() {
                if let Event::Ended { .. } = said {
                    over.extend(word_of(said));
                }
            }
            over
        }
    }

    /// When a socket is asked for subscriptions.
    #[derive(Clone, Copy)]
    enum When {
        /// A connection is open.
        Open,
        /// The node closed the connection as it goes away: the pause
        /// before the next one stands on the test's clock.
        InThePause,
        /// The node closed the connection 4401: the socket waits for the
        /// driver's word.
        BeforeTheDriversWord,
    }

    /// A query a node was sent: its number, its service and its text.
    type Asked = (u32, String, String);

    fn asked(sub: u32, service: &str, query: &str) -> Asked {
        (sub, service.to_string(), query.to_string())
    }

    /// The number of the query a test asks for last, on an open
    /// connection, to know that the node has every query sent before it.
    const THE_TESTS_LAST: u32 = 99;

    /// The queries the node is sent on `far` before the test's last one
    /// ([`THE_TESTS_LAST`]), in the order they come. (Where that one does
    /// not come within 20 s of the one before, a last entry says so.)
    async fn the_queries_before_the_last(far: &mut FarEnd) -> Vec<Asked> {
        let mut sent = Vec::new();
        let within = Duration::from_secs(20);
        while let Ok(Some(Ok(message))) = tokio::time::timeout(within, far.next()).await {
            let Ok(request) = psio::from_pssz::<EventSocketRequest>(&message.into_data()) else {
                continue;
            };
            let Some(query) = request.query else {
                continue;
            };
            if query.sub == THE_TESTS_LAST {
                return sent;
            }
            let text = String::from_utf8_lossy(&query.body.unwrap_or_default()).to_string();
            sent.push((query.sub, query.service.to_string(), text));
        }
        sent.push(asked(0, "", "the test's last query did not come"));
        sent
    }

    /// THE SOCKET IS ASKED FOR `asks` (each a number, a service and a
    /// query's text, in that order) `when`. Where no connection was open
    /// then, the wait ends after it (the pause, on the test's clock; the
    /// wait for the driver's word, at that word, with another token) and
    /// the next connection opens. WHAT COMES OF IT: the subscriptions the
    /// socket said were over, as words, in the order it said so; and the
    /// queries the node was sent on the connection that is open at the
    /// end, in the order they came.
    ///
    /// THE PAUSE ENDS ON A CLOCK, beside which the socket takes what it is
    /// asked: so the test ends it only when the socket said that a
    /// subscription is over (or said nothing for 20 s). The driver's word
    /// comes to the socket behind what it was asked, by the same way.
    async fn asked_when(name: &str, when: When, asks: &[Asked]) -> (Vec<String>, Vec<Asked>) {
        let mut at = AtASocket::begins(name);
        let Some(mut far) = at.the_next_connection().await else {
            return (vec!["no connection came".to_string()], Vec::new());
        };
        let _ = match when {
            When::Open => far.send(nodes_subscribed(7)).await,
            When::InThePause => far.send(nodes_close(1001, "going away")).await,
            When::BeforeTheDriversWord => far.send(nodes_close(4401, "invalid_token")).await,
        };
        let pause = at.is_there(when).await;
        for (sub, service, query) in asks {
            at.asks(*sub, service, query);
        }
        let mut over = Vec::new();
        match when {
            When::Open => {}
            When::InThePause => {
                over.extend(at.the_next_end().await);
                let _ = pause.map(|end| end.send(()));
            }
            When::BeforeTheDriversWord => {
                at.node.token.set(Some("the-next".to_string()));
                let _ = at.commands.send(Command::Connect);
            }
        }
        if !matches!(when, When::Open) {
            far = match at.the_next_connection().await {
                Some(far) => far,
                None => return (vec!["no second connection came".to_string()], Vec::new()),
            };
        }
        at.asks(THE_TESTS_LAST, "mark", "{ last }");
        let sent = the_queries_before_the_last(&mut far).await;
        over.extend(at.the_ends_so_far());
        (over, sent)
    }

    /// What a subscription is told whose place a newer one of its service
    /// took: the kind `host`, and the sentence.
    const REPLACED: &str = "host: replaced by a newer subscription";

    /// Shop's subscription as 1, bank's as 3, and shop's again as 2.
    fn two_of_shops_and_one_of_banks() -> [Asked; 3] {
        [
            asked(1, "shop", "{ one }"),
            asked(3, "bank", "{ three }"),
            asked(2, "shop", "{ two }"),
        ]
    }

    /// TWO OF ONE SERVICE ASKED FOR IN THE PAUSE: THE NEWER ONE TAKES THE
    /// OLDER ONE'S PLACE THERE. The node closed the connection as it goes
    /// away, and the pause before the next one stands. Shop's subscription
    /// is asked for as 1, bank's as 3, and shop's again as 2. The socket
    /// says that 1 is over, in the words of a replacement, and says so of
    /// no other; and when the pause ends and the next connection opens the
    /// node is sent ONE query of shop's, the newer one, and bank's. THE
    /// FAULTS: nothing replaced in the pause; one replaced whatever its
    /// service; other words.
    #[tokio::test]
    async fn two_of_one_service_asked_for_in_the_pause_leave_the_newer_one_listed() {
        let asks = two_of_shops_and_one_of_banks();
        let (over, mut sent) = asked_when("ev-pause", When::InThePause, &asks).await;
        sent.sort();
        assert_eq!(
            (over, sent),
            (
                vec![format!("ended 1: {REPLACED}")],
                vec![asked(2, "shop", "{ two }"), asked(3, "bank", "{ three }")]
            )
        );
    }

    /// THE SAME IN THE WAIT FOR THE DRIVER'S WORD. The node closed the
    /// connection 4401, and nothing connects until the driver says so.
    /// Shop's subscription is asked for as 1, bank's as 3, and shop's
    /// again as 2; then the driver's word comes, with another token. The
    /// socket says that 1 is over, in the words of a replacement, and says
    /// so of no other; the node is sent ONE query of shop's on the next
    /// connection, the newer one, and bank's. THE FAULTS: nothing replaced
    /// in that wait; one replaced whatever its service; other words.
    #[tokio::test]
    async fn two_of_one_service_asked_for_before_the_drivers_word_leave_the_newer_one_listed() {
        let asks = two_of_shops_and_one_of_banks();
        let (over, mut sent) = asked_when("ev-word", When::BeforeTheDriversWord, &asks).await;
        sent.sort();
        assert_eq!(
            (over, sent),
            (
                vec![format!("ended 1: {REPLACED}")],
                vec![asked(2, "shop", "{ two }"), asked(3, "bank", "{ three }")]
            )
        );
    }

    /// THE SAME NUMBER ASKED AGAIN IN SUCH A WAIT IS NO NEW ONE. The node
    /// closed the connection 4401. Shop's subscription is asked for as 1,
    /// and as 1 again with another query; then the driver's word comes.
    /// NOTHING IS OVER, one is listed, and the node is sent one query on
    /// the next connection: number 1, as it was asked last. THE FAULT: the
    /// number asked again taken for a newer subscription, so that its own
    /// call is told that it was replaced.
    #[tokio::test]
    async fn the_same_number_asked_again_before_the_drivers_word_ends_nothing() {
        let asks = [asked(1, "shop", "{ one }"), asked(1, "shop", "{ again }")];
        let (over, sent) = asked_when("ev-same", When::BeforeTheDriversWord, &asks).await;
        assert_eq!(
            (over, sent),
            (Vec::<String>::new(), vec![asked(1, "shop", "{ again }")])
        );
    }

    /// AND ON A CONNECTION THAT IS OPEN, as before. Shop's subscription is
    /// asked for as 1, bank's as 3, and shop's again as 2. Each query is
    /// sent as it is asked for, the socket says that 1 is over, in the
    /// words of a replacement, and says so of no other. THE FAULTS:
    /// nothing replaced on an open connection; one replaced whatever its
    /// service; other words.
    #[tokio::test]
    async fn two_of_one_service_asked_for_on_an_open_connection_end_the_older_one() {
        let asks = two_of_shops_and_one_of_banks();
        let (over, sent) = asked_when("ev-open", When::Open, &asks).await;
        assert_eq!(
            (over, sent),
            (vec![format!("ended 1: {REPLACED}")], asks.to_vec())
        );
    }
}
