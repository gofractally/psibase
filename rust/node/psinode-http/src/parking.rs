//! Not in the C++ yet (gofractally/psibase#2425): a query that names a
//! block is answered at that block or a later one, if the block comes
//! within a bounded wait.
//!
//! # The request
//!
//! `Psibase-At-Least-Block: N`, N a decimal block number, on a query: a
//! `GET`, or a `POST` whose path ends in `/graphql`, that a service answers
//! ([`is_query`]). Anything else in the value, or the field given twice,
//! and the header is as if it were not there. It is a request to wait,
//! never a condition: no query is refused for it.
//!
//! * the published head is at N or later: the query runs at once;
//! * the head is behind N: the request is **parked** until block N is
//!   published or the wait ends, whichever is first, and then runs against
//!   the head as it is. The wait is one block interval and [`WAIT_MARGIN`],
//!   counted from the request's arrival;
//! * N is more than [`MAX_AHEAD`] blocks above the head: not parked;
//! * the request has no session ([`session_of`]): not parked;
//! * its session has [`MAX_PER_SESSION`] requests parked already: not
//!   parked.
//!
//! The answer of a request that was parked carries `Psibase-Waited:
//! <milliseconds>` (`handle_request::set_waited`), whichever way the wait
//! ended; its stamp (`Psibase-Block`) says which: below N, the block did
//! not come.
//!
//! # Where it runs
//!
//! Nothing of this runs on the thread that executes blocks, and that
//! thread is not told that anyone waits. Each service thread
//! (`server.rs`) has a [`ParkingList`] of its own: a record per parked
//! request (the connection it belongs to, its session, N, its deadline),
//! found by block and by deadline. A parked request holds no thread: its
//! connection's task waits for a delivery, as it does for a query that is
//! with a worker. While its list is not empty, the service thread looks at
//! the version of the published head every [`TICK`] (one load of a line
//! that only a publication writes), reads the head when the version has
//! changed, and gives every record whose block has come back to its
//! connection, which runs the query then; the same look ends the waits
//! whose deadline has passed. With an empty list the thread does not look.
//!
//! The requests a session has parked are counted in one table for all
//! service threads ([`Sessions`]; a mutex, taken when a request is parked
//! and when it leaves the list, never for a request that is answered at
//! once without being counted).
//!
//! A block that is published is indexed: `x-index` runs on the thread that
//! executes the block, inside the block's `write_revision`
//! (`psinode-native/src/event_indexer.rs`), and what it writes is part of
//! the revision that becomes the head. So "the head has reached N" is "the
//! head and the index have reached N", and there is no second wait.
//!
//! The list holds whatever its owner gives it ([`ParkingList<T>`]) and a
//! record need not have a session: the reply to a pushed transaction that
//! is to be given out when its block is published (the `block` level of
//! gofractally/psibase#2419) can wait in the same list of the thread that
//! owns the connection.

use crate::message::Request;
use psibase::BlockNum;
use std::collections::{BTreeSet, HashMap};
use std::hash::BuildHasher;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The request header: the block a query wants to be answered at or after.
pub const AT_LEAST_BLOCK_HEADER: &str = "Psibase-At-Least-Block";
/// What the wait is beyond one block interval.
pub const WAIT_MARGIN: Duration = Duration::from_millis(500);
/// A block more than this many above the published head is not waited for.
pub const MAX_AHEAD: BlockNum = 3;
/// Requests one session may have parked at a time, over all threads.
pub const MAX_PER_SESSION: u32 = 8;
/// Requests parked at a time over all sessions and threads. A session is the
/// credential a request presents, unchecked, so a client can present as many
/// as it likes: this bounds what they can hold together. A request over it
/// is answered at once, counted with the session limit.
pub const MAX_PARKED: u32 = 4096;
/// How often a service thread that has parked requests looks at the
/// published head and at their deadlines.
pub const TICK: Duration = Duration::from_millis(1);

/// The block the request names, if its header is one decimal number that
/// is a block number.
pub fn at_least_block(req: &Request) -> Option<BlockNum> {
    let mut fields = req
        .headers
        .0
        .iter()
        .filter(|f| f.name.eq_ignore_ascii_case(AT_LEAST_BLOCK_HEADER));
    let value = &fields.next()?.value;
    if fields.next().is_some() {
        return None;
    }
    let digits = value.trim_ascii();
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    // Digits only, so it is text; a number that is no block number (above
    // 2^32 - 1) fails here.
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// Whether the request is one that reads the chain's state for a service's
/// answer: a `GET`, or a `POST` to a GraphQL endpoint (a path that ends in
/// `/graphql`). Not a pushed transaction or any other `POST`, not a
/// request the node thread serves (a native endpoint, an upgrade to a
/// WebSocket: `threads::is_node_request`).
pub fn is_query(req: &Request) -> bool {
    if crate::threads::is_node_request(req) {
        return false;
    }
    let path = req.target.split(|b| *b == b'?').next().unwrap_or(&[]);
    match req.method.as_str() {
        "GET" => true,
        "POST" => path.ends_with(b"/graphql"),
        _ => false,
    }
}

/// Whom a parked request is counted against. See [`session_of`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Session(u64);

/// The value of the cookie `name` in the request, if it has one that is
/// not empty. (Names are case-sensitive; blanks around a name are not part
/// of it, as the services read it.)
fn cookie<'a>(req: &'a Request, name: &str) -> Option<&'a [u8]> {
    req.headers
        .0
        .iter()
        .filter(|f| f.name.eq_ignore_ascii_case("cookie"))
        .flat_map(|f| f.value.split(|b| *b == b';'))
        .find_map(|pair| {
            let at = pair.iter().position(|b| *b == b'=')?;
            let value = pair[at + 1..].trim_ascii();
            (pair[..at].trim_ascii() == name.as_bytes() && !value.is_empty()).then_some(value)
        })
}

/// The session a request belongs to, as far as the node can tell before
/// any service has run: the credential the request presents, which is what
/// `x-http` gives to `r-transact` to find the user or the visitor
/// (`XHttp.cpp`, `identifyUser`). In this order: the `Authorization`
/// field, the cookie `__Host-SESSION`, the cookie `__Secure-ANON`. `None`:
/// the request presents none.
///
/// The credential is not checked here (only a service can), so this is
/// "requests that present the same credential", not "requests of one
/// user": the one function to change when the node is given something
/// better.
pub fn session_of(req: &Request, sessions: &Sessions) -> Option<Session> {
    let (kind, value) = match req.headers.get("authorization").map(<[u8]>::trim_ascii) {
        Some(value) if !value.is_empty() => (0u8, value),
        _ => match cookie(req, "__Host-SESSION") {
            Some(value) => (1, value),
            None => (2, cookie(req, "__Secure-ANON")?),
        },
    };
    Some(Session(sessions.keys.hash_one((kind, value))))
}

/// How many requests each session has parked, over every service thread.
pub struct Sessions {
    /// A credential is kept as its hash under a key of this process: the
    /// table holds no secret, and two sessions that share a hash share a
    /// limit.
    keys: std::collections::hash_map::RandomState,
    /// Per session, and the sum.
    parked: Mutex<(HashMap<Session, u32>, u32)>,
}

impl Default for Sessions {
    fn default() -> Sessions {
        Sessions {
            keys: Default::default(),
            parked: Mutex::new((HashMap::new(), 0)),
        }
    }
}

impl Sessions {
    /// One more parked request for `session`, unless it has
    /// [`MAX_PER_SESSION`] or [`MAX_PARKED`] are parked in all.
    fn enter(&self, session: Session) -> bool {
        let mut guard = self.parked.lock().unwrap_or_else(|e| e.into_inner());
        let (parked, total) = &mut *guard;
        if *total >= MAX_PARKED || parked.get(&session).copied().unwrap_or(0) >= MAX_PER_SESSION {
            return false;
        }
        *parked.entry(session).or_insert(0) += 1;
        *total += 1;
        true
    }

    fn leave(&self, session: Session) {
        let mut guard = self.parked.lock().unwrap_or_else(|e| e.into_inner());
        let (parked, total) = &mut *guard;
        if let Some(count) = parked.get_mut(&session) {
            *count -= 1;
            *total -= 1;
            if *count == 0 {
                parked.remove(&session);
            }
        }
    }

    /// How many requests `session` has parked now.
    pub fn parked(&self, session: Session) -> u32 {
        let parked = self.parked.lock().unwrap_or_else(|e| e.into_inner());
        parked.0.get(&session).copied().unwrap_or(0)
    }
}

/// What a request's header asks of the node, given the published head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    /// No header the node acts on, or not a query: nothing is counted.
    None,
    /// The head is at the block already.
    Reached,
    /// The block is more than [`MAX_AHEAD`] above the head.
    TooFar,
    /// The request has no session.
    NoSession,
    /// The session has [`MAX_PER_SESSION`] requests parked, or
    /// [`MAX_PARKED`] are parked in all.
    SessionLimit,
    /// To be parked until `block`. A place of the session's is taken: the
    /// caller parks the request ([`ParkingList::park`]) or gives the place
    /// back ([`ParkingList::forget`]).
    Park { block: BlockNum, session: Session },
}

/// What `req` asks for, with the published head at block `head` (0: the
/// chain has no block).
pub fn wish(req: &Request, head: BlockNum, sessions: &Sessions) -> Wish {
    let Some(block) = at_least_block(req) else {
        return Wish::None;
    };
    if !is_query(req) {
        return Wish::None;
    }
    if head >= block {
        return Wish::Reached;
    }
    if block - head > MAX_AHEAD {
        return Wish::TooFar;
    }
    let Some(session) = session_of(req, sessions) else {
        return Wish::NoSession;
    };
    if !sessions.enter(session) {
        return Wish::SessionLimit;
    }
    Wish::Park { block, session }
}

/// How a parked request's wait ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// Its block was published.
    AtBlock,
    /// Its deadline passed first.
    WaitEnded,
}

struct Record<T> {
    block: BlockNum,
    deadline: Instant,
    session: Option<Session>,
    what: T,
}

/// One thread's parked requests: what each is (`T`: whatever the owner
/// needs to go on with it), found by the block it waits for and by its
/// deadline. A record leaves the list once: when its block is published
/// ([`ParkingList::published`]), when its deadline has passed
/// ([`ParkingList::expired`]), or when its owner takes it back
/// ([`ParkingList::cancel`]).
pub struct ParkingList<T> {
    sessions: Arc<Sessions>,
    records: HashMap<u64, Record<T>>,
    by_block: BTreeSet<(BlockNum, u64)>,
    by_deadline: BTreeSet<(Instant, u64)>,
    next: u64,
}

impl<T> ParkingList<T> {
    pub fn new(sessions: Arc<Sessions>) -> ParkingList<T> {
        ParkingList {
            sessions,
            records: HashMap::new(),
            by_block: BTreeSet::new(),
            by_deadline: BTreeSet::new(),
            next: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// Parks `what` until `block` is published or `deadline` has passed.
    /// `session`: the place [`wish`] took for it, given back when the
    /// record leaves the list; `None` for a record no session is counted
    /// for. The ticket names the record to [`ParkingList::cancel`].
    pub fn park(
        &mut self,
        block: BlockNum,
        session: Option<Session>,
        deadline: Instant,
        what: T,
    ) -> u64 {
        let ticket = self.next;
        self.next += 1;
        self.records.insert(
            ticket,
            Record {
                block,
                deadline,
                session,
                what,
            },
        );
        self.by_block.insert((block, ticket));
        self.by_deadline.insert((deadline, ticket));
        ticket
    }

    /// Gives back the place a [`Wish::Park`] took, for a request that is
    /// not parked after all.
    pub fn forget(&self, session: Session) {
        self.sessions.leave(session);
    }

    fn remove(&mut self, ticket: u64) -> Option<T> {
        let record = self.records.remove(&ticket)?;
        self.by_block.remove(&(record.block, ticket));
        self.by_deadline.remove(&(record.deadline, ticket));
        if let Some(session) = record.session {
            self.sessions.leave(session);
        }
        Some(record.what)
    }

    /// The published head is at block `head`: every record that waits for
    /// that block or an earlier one leaves the list and is given to
    /// `release`, in the order of the blocks.
    pub fn published(&mut self, head: BlockNum, mut release: impl FnMut(T)) {
        while let Some(&(block, ticket)) = self.by_block.first() {
            if block > head {
                break;
            }
            if let Some(what) = self.remove(ticket) {
                release(what);
            }
        }
    }

    /// It is `now`: every record whose deadline is `now` or earlier leaves
    /// the list and is given to `release`, in the order of the deadlines.
    pub fn expired(&mut self, now: Instant, mut release: impl FnMut(T)) {
        while let Some(&(deadline, ticket)) = self.by_deadline.first() {
            if deadline > now {
                break;
            }
            if let Some(what) = self.remove(ticket) {
                release(what);
            }
        }
    }

    /// Takes a record back, if it is still in the list (its connection
    /// went away).
    pub fn cancel(&mut self, ticket: u64) -> Option<T> {
        self.remove(ticket)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{Field, Fields};

    fn request(method: &str, target: &str, fields: &[(&str, &str)]) -> Request {
        let mut headers = Fields::default();
        for (name, value) in fields {
            headers.0.push(Field {
                name: name.to_string(),
                value: value.as_bytes().to_vec(),
            });
        }
        Request {
            method: method.to_string(),
            target: target.as_bytes().to_vec(),
            version: 11,
            headers,
            body: Vec::new(),
        }
    }

    const BEARER: (&str, &str) = ("Authorization", "Bearer one");

    fn asking(block: &str) -> Request {
        request("GET", "/q", &[(AT_LEAST_BLOCK_HEADER, block), BEARER])
    }

    fn take<T>(out: &mut Vec<T>) -> Vec<T> {
        std::mem::take(out)
    }

    #[test]
    fn the_header_is_one_decimal_block_number_or_nothing() {
        let value = |v: &str| at_least_block(&request("GET", "/", &[(AT_LEAST_BLOCK_HEADER, v)]));
        assert_eq!(value("0"), Some(0));
        assert_eq!(value("17"), Some(17));
        assert_eq!(value("0017"), Some(17));
        assert_eq!(value(" 17\t"), Some(17));
        assert_eq!(value("4294967295"), Some(u32::MAX));
        for bad in [
            "",
            " ",
            "+17",
            "-1",
            "17.0",
            "1e3",
            "0x11",
            "17,18",
            "17 18",
            "seventeen",
            "17;",
            "4294967296",
            "99999999999999999999999",
            "١٧",
            "17\u{a0}",
        ] {
            assert_eq!(value(bad), None, "{bad:?}");
        }
        // The name in any case; the field twice is not one number.
        assert_eq!(
            at_least_block(&request("GET", "/", &[("psibase-at-least-block", "5")])),
            Some(5)
        );
        let twice = request(
            "GET",
            "/",
            &[
                (AT_LEAST_BLOCK_HEADER, "5"),
                ("PSIBASE-AT-LEAST-BLOCK", "5"),
            ],
        );
        assert_eq!(at_least_block(&twice), None);
        assert_eq!(at_least_block(&request("GET", "/", &[])), None);
        // And a value that is not a number is not acted on.
        let sessions = Sessions::default();
        assert_eq!(wish(&asking("soon"), 1, &sessions), Wish::None);
        assert_eq!(
            wish(&request("GET", "/q", &[BEARER]), 1, &sessions),
            Wish::None
        );
    }

    #[test]
    fn a_query_is_a_get_or_a_graphql_post_that_a_service_answers() {
        let is = |method: &str, target: &str, fields: &[(&str, &str)]| {
            is_query(&request(method, target, fields))
        };
        assert!(is("GET", "/", &[]));
        assert!(is("GET", "/api/balances?user=alice", &[]));
        assert!(is("GET", "/graphql?query=%7Bx%7D", &[]));
        assert!(is("POST", "/graphql", &[]));
        assert!(is("POST", "/graphql?x=1", &[]));
        assert!(is("POST", "/proxy/tokens/graphql", &[]));
        assert!(!is("POST", "/push_transaction", &[]));
        assert!(!is("POST", "/push_transaction?wait_for=final", &[]));
        assert!(!is("POST", "/login", &[]));
        assert!(!is("POST", "/x?to=/graphql", &[]));
        assert!(!is("POST", "/graphqlx", &[]));
        assert!(!is("PUT", "/graphql", &[]));
        assert!(!is("DELETE", "/x", &[]));
        assert!(!is("HEAD", "/", &[]));
        assert!(!is("OPTIONS", "/graphql", &[]));
        // The node thread's requests.
        assert!(!is("GET", "/native/admin/status", &[]));
        assert!(!is("GET", "/native/admin/perf", &[]));
        assert!(!is("GET", "/socket", &[("Upgrade", "websocket")]));
        assert!(!is("GET", "http://x.example/q", &[]));
        // None of them waits, whatever it names.
        let sessions = Sessions::default();
        for (method, target) in [
            ("POST", "/push_transaction"),
            ("GET", "/native/admin/status"),
            ("PUT", "/x"),
        ] {
            let req = request(method, target, &[(AT_LEAST_BLOCK_HEADER, "6"), BEARER]);
            assert_eq!(wish(&req, 5, &sessions), Wish::None, "{method} {target}");
        }
        let upgrade = request(
            "GET",
            "/socket",
            &[
                (AT_LEAST_BLOCK_HEADER, "6"),
                BEARER,
                ("Upgrade", "websocket"),
            ],
        );
        assert_eq!(wish(&upgrade, 5, &sessions), Wish::None);
    }

    #[test]
    fn a_session_is_the_credential_a_request_presents() {
        let sessions = Sessions::default();
        let of = |fields: &[(&str, &str)]| session_of(&request("GET", "/", fields), &sessions);
        assert_eq!(of(&[]), None);
        assert_eq!(of(&[("Cookie", "theme=dark; session=app")]), None);
        assert_eq!(of(&[("Cookie", "__Host-SESSION=")]), None);
        assert_eq!(of(&[("Authorization", " ")]), None);
        // Names are case-sensitive, and a longer name is another cookie.
        assert_eq!(
            of(&[("Cookie", "__host-session=a; __Host-SESSION-TAG=b")]),
            None
        );
        let bearer = of(&[BEARER]).expect("a session");
        assert_eq!(of(&[("authorization", "Bearer one")]), Some(bearer));
        assert_ne!(of(&[("Authorization", "Bearer two")]), Some(bearer));
        let cookie = of(&[("Cookie", "theme=dark; __Host-SESSION=abc; x=y")]).expect("a session");
        assert_eq!(of(&[("cookie", "__Host-SESSION = abc")]), Some(cookie));
        assert_eq!(
            of(&[("Cookie", "a=b"), ("Cookie", "__Host-SESSION=abc")]),
            Some(cookie)
        );
        assert_ne!(of(&[("Cookie", "__Host-SESSION=abd")]), Some(cookie));
        let visitor = of(&[("Cookie", "__Secure-ANON=abc")]).expect("a session");
        // The same text as another kind of credential is another session.
        assert_ne!(visitor, cookie);
        assert_ne!(of(&[("Authorization", "abc")]), Some(cookie));
        // The order: the Authorization field, the session, the visitor.
        assert_eq!(
            of(&[("Cookie", "__Secure-ANON=abc; __Host-SESSION=abc")]),
            Some(cookie)
        );
        assert_eq!(
            of(&[("Cookie", "__Host-SESSION=abc"), BEARER]),
            Some(bearer)
        );
        // Another node's table gives the same credential another number.
        assert_ne!(
            session_of(&request("GET", "/", &[BEARER]), &Sessions::default()),
            Some(bearer)
        );
    }

    #[test]
    fn the_head_at_or_above_the_block_is_answered_at_once() {
        let sessions = Sessions::default();
        assert_eq!(wish(&asking("7"), 7, &sessions), Wish::Reached);
        assert_eq!(wish(&asking("7"), 8, &sessions), Wish::Reached);
        assert_eq!(wish(&asking("0"), 0, &sessions), Wish::Reached);
        // Also for a request without a session: it is not looked for.
        let anonymous = request("GET", "/q", &[(AT_LEAST_BLOCK_HEADER, "7")]);
        assert_eq!(wish(&anonymous, 7, &sessions), Wish::Reached);
        // Nothing was counted for any of them.
        let session = session_of(&asking("7"), &sessions).unwrap();
        assert_eq!(sessions.parked(session), 0);
    }

    #[test]
    fn a_block_more_than_three_above_the_head_is_not_waited_for() {
        let sessions = Sessions::default();
        let session = session_of(&asking("1"), &sessions).unwrap();
        for (block, parks) in [
            ("8", true),
            ("9", true),
            ("10", true),
            ("11", false),
            ("4294967295", false),
        ] {
            let got = wish(&asking(block), 7, &sessions);
            if parks {
                let block: BlockNum = block.parse().unwrap();
                assert_eq!(got, Wish::Park { block, session });
                sessions.leave(session);
            } else {
                assert_eq!(got, Wish::TooFar, "{block}");
            }
        }
        // A chain without a block: the first three are near.
        assert!(matches!(
            wish(&asking("3"), 0, &sessions),
            Wish::Park { block: 3, .. }
        ));
        sessions.leave(session);
        assert_eq!(wish(&asking("4"), 0, &sessions), Wish::TooFar);
        assert_eq!(sessions.parked(session), 0);
        // Too far is said before the session is looked for.
        let anonymous = request("GET", "/q", &[(AT_LEAST_BLOCK_HEADER, "11")]);
        assert_eq!(wish(&anonymous, 7, &sessions), Wish::TooFar);
    }

    #[test]
    fn a_request_without_a_session_is_not_parked() {
        let sessions = Sessions::default();
        let anonymous = request("GET", "/q", &[(AT_LEAST_BLOCK_HEADER, "8")]);
        assert_eq!(wish(&anonymous, 7, &sessions), Wish::NoSession);
        let other_cookie = request(
            "GET",
            "/q",
            &[(AT_LEAST_BLOCK_HEADER, "8"), ("Cookie", "theme=dark")],
        );
        assert_eq!(wish(&other_cookie, 7, &sessions), Wish::NoSession);
    }

    #[test]
    fn a_parked_request_is_released_when_its_block_is_published_and_only_once() {
        let sessions = Arc::new(Sessions::default());
        let mut list = ParkingList::new(sessions.clone());
        let start = Instant::now();
        let deadline = start + Duration::from_millis(1500);
        let park = |list: &mut ParkingList<&'static str>, block: &str, what| {
            let Wish::Park { block, session } = wish(&asking(block), 7, &sessions) else {
                panic!("not parked: {what}");
            };
            list.park(block, Some(session), deadline, what)
        };
        park(&mut list, "9", "nine");
        park(&mut list, "8", "eight");
        park(&mut list, "8", "eight again");
        park(&mut list, "10", "ten");
        let session = session_of(&asking("8"), &sessions).unwrap();
        assert_eq!((list.len(), sessions.parked(session)), (4, 4));

        let mut out = Vec::new();
        // The head as it was, and a block that is not far enough.
        list.published(7, |what| out.push(what));
        assert!(out.is_empty());
        list.published(8, |what| out.push(what));
        assert_eq!(take(&mut out), ["eight", "eight again"]);
        assert_eq!((list.len(), sessions.parked(session)), (2, 2));
        // The same head again, and the deadline after it: nobody twice.
        list.published(8, |what| out.push(what));
        assert!(out.is_empty());
        // A head that passes two blocks at once releases both, in order.
        list.published(11, |what| out.push(what));
        assert_eq!(take(&mut out), ["nine", "ten"]);
        list.expired(deadline + Duration::from_secs(60), |what| out.push(what));
        list.published(u32::MAX, |what| out.push(what));
        assert!(out.is_empty());
        assert!(list.is_empty());
        assert_eq!(sessions.parked(session), 0);
        assert!(sessions.parked.lock().unwrap().0.is_empty());
    }

    #[test]
    fn a_wait_ends_at_its_deadline_and_only_once() {
        let sessions = Arc::new(Sessions::default());
        let mut list = ParkingList::new(sessions.clone());
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let session = session_of(&asking("8"), &sessions).unwrap();
        for (ms, what) in [(1500, "b"), (1400, "a"), (1500, "c"), (1600, "d")] {
            assert!(sessions.enter(session));
            list.park(8, Some(session), at(ms), what);
        }
        let mut out = Vec::new();
        list.expired(at(1399), |what| out.push(what));
        assert!(out.is_empty());
        list.expired(at(1400), |what| out.push(what));
        assert_eq!(take(&mut out), ["a"]);
        list.expired(at(1500), |what| out.push(what));
        assert_eq!(take(&mut out), ["b", "c"]);
        assert_eq!((list.len(), sessions.parked(session)), (1, 1));
        // Its block comes after that: only the one that still waits.
        list.published(8, |what| out.push(what));
        assert_eq!(take(&mut out), ["d"]);
        list.expired(at(10_000), |what| out.push(what));
        assert!(out.is_empty());
        assert_eq!(sessions.parked(session), 0);
    }

    #[test]
    fn a_session_parks_eight_and_the_ninth_is_answered_at_once() {
        let sessions = Arc::new(Sessions::default());
        // Two threads' lists, one table.
        let mut lists = [
            ParkingList::new(sessions.clone()),
            ParkingList::new(sessions.clone()),
        ];
        let deadline = Instant::now() + Duration::from_millis(1500);
        let mut tickets = Vec::new();
        for i in 0..MAX_PER_SESSION as usize {
            let Wish::Park { block, session } = wish(&asking("8"), 7, &sessions) else {
                panic!("request {i} is not parked");
            };
            tickets.push((i % 2, lists[i % 2].park(block, Some(session), deadline, i)));
        }
        assert_eq!(wish(&asking("8"), 7, &sessions), Wish::SessionLimit);
        assert_eq!(wish(&asking("9"), 7, &sessions), Wish::SessionLimit);
        // Another session is not held up by this one.
        let other = request(
            "GET",
            "/q",
            &[
                (AT_LEAST_BLOCK_HEADER, "8"),
                ("Cookie", "__Host-SESSION=other"),
            ],
        );
        let Wish::Park {
            session: other_session,
            ..
        } = wish(&other, 7, &sessions)
        else {
            panic!("another session is not parked");
        };
        lists[0].forget(other_session);
        assert_eq!(sessions.parked(other_session), 0);
        // The limit is on what is parked now: one leaves (its connection
        // went away), one more may park; a ticket is good once.
        let (which, ticket) = tickets[3];
        assert_eq!(lists[which].cancel(ticket), Some(3));
        assert_eq!(lists[which].cancel(ticket), None);
        let Wish::Park { block, session } = wish(&asking("8"), 7, &sessions) else {
            panic!("not parked after one left");
        };
        lists[0].park(block, Some(session), deadline, 8);
        assert_eq!(wish(&asking("8"), 7, &sessions), Wish::SessionLimit);
        // Released on one thread, the places are free for every thread.
        let mut out = Vec::new();
        lists[0].published(8, |what| out.push(what));
        assert_eq!(take(&mut out), [0, 2, 4, 6, 8]);
        assert_eq!(sessions.parked(session), 3);
        lists[1].expired(deadline, |what| out.push(what));
        assert_eq!(take(&mut out), [1, 5, 7]);
        assert_eq!(sessions.parked(session), 0);
        assert!(matches!(
            wish(&asking("8"), 7, &sessions),
            Wish::Park { .. }
        ));
    }

    #[test]
    fn a_record_without_a_session_waits_like_any_other() {
        // What the `block` level of a pushed transaction needs of the list.
        let sessions = Arc::new(Sessions::default());
        let mut list = ParkingList::new(sessions.clone());
        let deadline = Instant::now() + Duration::from_secs(5);
        for i in 0..20 {
            list.park(12, None, deadline, i);
        }
        let mut out = Vec::new();
        list.published(11, |what| out.push(what));
        assert!(out.is_empty());
        list.published(12, |what| out.push(what));
        assert_eq!(out, (0..20).collect::<Vec<_>>());
        assert!(sessions.parked.lock().unwrap().0.is_empty());
    }

    #[test]
    fn all_sessions_together_have_a_limit() {
        let sessions = Sessions::default();
        let per = MAX_PER_SESSION as u64;
        let full = MAX_PARKED as u64 / per;
        for n in 0..full {
            for _ in 0..per {
                assert!(sessions.enter(Session(n)));
            }
        }
        // a session that has parked nothing is refused, until one leaves
        assert!(!sessions.enter(Session(full)));
        sessions.leave(Session(0));
        assert!(sessions.enter(Session(full)));
        assert!(!sessions.enter(Session(full + 1)));
    }
}
