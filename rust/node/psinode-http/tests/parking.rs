//! gofractally/psibase#2425: a query that names a block
//! (`Psibase-At-Least-Block`) is answered at that block or later, if the
//! block comes within the wait; `src/parking.rs` has the rules.
//!
//! The node of these tests has no chain of its own. The test plays the
//! thread that executes blocks: it publishes the head (`set_head` on the
//! node's thread, which is the writer here), as the fork database does
//! when a block becomes the head. The queries are `x-admin`'s
//! `/common/rootdomain`, answered inside `serve` from node-local state.
//!
//! Two kinds of head are published. One names a block and holds no status
//! row: to the services the chain is not booted, so a request may present
//! a credential (a session, to the node) without `x-http` asking
//! `r-transact` whose it is, which no service of this node could answer.
//! The other holds the status row of its block: answers are stamped then
//! (`Psibase-Block`), and the requests of that part present no credential.

mod support;
use psinode_http::handle_request::{BLOCK_HEADER, BLOCK_ID_HEADER, WAITED_HEADER};
use psinode_http::parking::{AT_LEAST_BLOCK_HEADER, MAX_PER_SESSION};
use psinode_http::threads::{ThreadStats, ThreadsStatus};
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use support::{host, read_reply, Reply, Setup, TestNode};

const QUERY: &str = "/common/rootdomain";
const ANSWER: &str = "\"psibase.localhost\"";
const BEARER: &str = "Authorization: Bearer one\r\n";
const EXPOSE: &str = "access-control-expose-headers";
/// The wait of a node whose block interval is a second.
const WAIT: Duration = Duration::from_millis(1500);

fn id(n: u32) -> psibase::Checksum256 {
    let mut id = psibase::Checksum256::default();
    id[..4].copy_from_slice(&n.to_be_bytes());
    id[31] = n as u8;
    id
}

fn hex(id: &psibase::Checksum256) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

/// Block `n` becomes the published head. `booted`: its state has the
/// status row of the block, as a chain's has.
fn publish(node: &TestNode, n: u32, booted: bool) {
    node.on_node(move |node| {
        use psinode_native::db::Database;
        let shared = &node.system.shared_database;
        let revision = if booted {
            let db = Database::new(shared.clone(), shared.get_head());
            let session = db.start_write(node.writer.clone()).unwrap();
            // (A head a node starts a block on has the root of its
            // state's deployment tree; this state has no leaf.)
            let header = psibase::BlockHeader {
                blockNum: n,
                deploymentRoot: Some(psibase::deployments::empty()),
                ..Default::default()
            };
            let status = psibase::StatusRow {
                debug: None,
                chainId: id(1),
                current: header.clone(),
                head: Some(psibase::BlockInfo {
                    header,
                    blockId: id(n),
                }),
                consensus: Default::default(),
            };
            db.kv_put(psibase::StatusRow::DB, &psibase::status_key(), &status)
                .unwrap();
            session.write_revision(&id(n)).unwrap()
        } else {
            shared.get_head().for_block(&id(n))
        };
        shared.set_head(&node.writer, revision).unwrap();
    })
}

fn request(method: &str, target: &str, fields: &str) -> Vec<u8> {
    format!(
        "{method} {target} HTTP/1.1\r\nHost: {}\r\n{fields}Content-Length: 0\r\n\r\n",
        host("x-admin")
    )
    .into_bytes()
}

/// A query that names `block`, with more fields.
fn asking(block: &str, fields: &str) -> Vec<u8> {
    request(
        "GET",
        QUERY,
        &format!("{AT_LEAST_BLOCK_HEADER}: {block}\r\n{fields}"),
    )
}

fn sum(status: &ThreadsStatus, field: impl Fn(&ThreadStats) -> &AtomicU64) -> u64 {
    status
        .service
        .iter()
        .map(|t| field(&t.stats).load(Ordering::Relaxed))
        .sum()
}

/// parked, at the block, after the wait, session limit, no session, too far
fn counters(status: &ThreadsStatus) -> [u64; 6] {
    [
        sum(status, |s| &s.parked),
        sum(status, |s| &s.parked_at_block),
        sum(status, |s| &s.parked_wait_ended),
        sum(status, |s| &s.unparked_session_limit),
        sum(status, |s| &s.unparked_no_session),
        sum(status, |s| &s.unparked_too_far),
    ]
}

/// The reply and how long it took.
fn timed(node: &TestNode, raw: &[u8]) -> (Reply, Duration) {
    let start = Instant::now();
    let reply = node.exchange(raw).expect("a reply");
    (reply, start.elapsed())
}

fn waited(reply: &Reply) -> Option<u64> {
    reply
        .header(WAITED_HEADER)
        .map(|v| v.parse().expect("milliseconds"))
}

fn exposed(reply: &Reply, name: &str) -> bool {
    reply.header(EXPOSE).is_some_and(|names| {
        names
            .split(',')
            .any(|n| n.trim().eq_ignore_ascii_case(name))
    })
}

/// Answered at once: the query's answer, in far less than the wait, and
/// nothing that says it waited.
fn assert_at_once(what: &str, (reply, took): &(Reply, Duration)) {
    assert_eq!(
        (reply.status, reply.text().as_str()),
        (200, ANSWER),
        "{what}"
    );
    assert_eq!(waited(reply), None, "{what}");
    assert!(!exposed(reply, WAITED_HEADER), "{what}");
    assert!(*took < WAIT / 2, "{what}: {took:?}");
}

fn start(name: &str) -> Option<TestNode> {
    let node = TestNode::start(name, Setup::default())?;
    // The modules are loaded on every thread a connection may land on
    // before anything is timed.
    for _ in 0..16 {
        assert_eq!(node.get("x-admin", QUERY).expect("a reply").text(), ANSWER);
    }
    Some(node)
}

#[test]
fn a_query_waits_for_the_block_it_names() {
    let Some(node) = start("parking") else {
        return;
    };
    let status = node.status.clone();
    publish(&node, 5, false);

    // The head is at the block, or past it: at once, session or not.
    assert_at_once("at the head", &timed(&node, &asking("5", BEARER)));
    assert_at_once("below the head", &timed(&node, &asking("3", "")));
    // A value that is not a block number: as if the header were not there.
    for bad in ["soon", "6.0", "-6", "6, 7", "99999999999"] {
        assert_at_once(bad, &timed(&node, &asking(bad, BEARER)));
    }
    assert_eq!(counters(&status), [0; 6]);

    // The head is behind: parked, and answered when the block is published.
    let parked = std::thread::scope(|scope| {
        let asked = scope.spawn(|| timed(&node, &asking("6", BEARER)));
        node.eventually("the request is parked", || counters(&status)[0] == 1);
        std::thread::sleep(Duration::from_millis(300));
        assert!(!asked.is_finished(), "answered before its block");
        publish(&node, 6, false);
        asked.join().unwrap()
    });
    let (reply, took) = &parked;
    assert_eq!((reply.status, reply.text().as_str()), (200, ANSWER));
    let ms = waited(reply).expect("Psibase-Waited");
    assert!(
        ms >= 300 && Duration::from_millis(ms) <= *took,
        "waited {ms} ms of {took:?}"
    );
    assert!(
        *took < WAIT,
        "{took:?}: released by the block, not by the end of the wait"
    );
    // A page on another origin may read it.
    assert!(exposed(reply, WAITED_HEADER), "{:?}", reply.header(EXPOSE));
    assert_eq!(counters(&status), [1, 1, 0, 0, 0, 0]);

    // The block does not come: answered when the wait has ended, with
    // what the node has. The connection serves the next request.
    let mut stream = node.connect();
    let begun = Instant::now();
    stream
        .write_all(&asking("7", "Cookie: theme=dark; __Host-SESSION=abc\r\n"))
        .unwrap();
    let reply = read_reply(&mut stream).expect("a reply");
    let took = begun.elapsed();
    assert_eq!((reply.status, reply.text().as_str()), (200, ANSWER));
    let ms = waited(&reply).expect("Psibase-Waited");
    assert!(
        ms >= 1500 && Duration::from_millis(ms) <= took,
        "waited {ms} ms of {took:?}"
    );
    assert!(took < WAIT + Duration::from_millis(700), "{took:?}");
    assert_eq!(counters(&status), [2, 1, 1, 0, 0, 0]);
    stream.write_all(&asking("6", "")).unwrap();
    let reply = read_reply(&mut stream).expect("a reply on the same connection");
    assert_eq!(
        (reply.status, reply.text().as_str(), waited(&reply)),
        (200, ANSWER, None)
    );

    // More than three blocks above the head (6): not waited for.
    assert_at_once("too far", &timed(&node, &asking("10", BEARER)));
    assert_eq!(counters(&status), [2, 1, 1, 0, 0, 1]);
    // No session: not parked.
    assert_at_once("no session", &timed(&node, &asking("7", "")));
    assert_at_once(
        "no session",
        &timed(&node, &asking("7", "Cookie: theme=dark\r\n")),
    );
    assert_eq!(counters(&status), [2, 1, 1, 0, 2, 1]);

    // What is not a query does not wait, whatever it names: a pushed
    // transaction, another POST, a native endpoint.
    for (method, target) in [
        ("POST", "/push_transaction"),
        ("POST", QUERY),
        ("GET", "/native/admin/status"),
    ] {
        let fields = format!("{AT_LEAST_BLOCK_HEADER}: 7\r\n{BEARER}");
        let (reply, took) = timed(&node, &request(method, target, &fields));
        assert_eq!(waited(&reply), None, "{method} {target}");
        assert!(took < WAIT / 2, "{method} {target}: {took:?}");
    }
    assert_eq!(counters(&status), [2, 1, 1, 0, 2, 1]);

    // A session parks eight at a time, on whatever threads its
    // connections are; the ninth is answered at once. All eight are
    // answered when the block comes, each once.
    let limit = MAX_PER_SESSION as u64;
    let (first, ninth) = std::thread::scope(|scope| {
        let asked: Vec<_> = (0..limit)
            .map(|_| scope.spawn(|| timed(&node, &asking("7", BEARER))))
            .collect();
        node.eventually("eight are parked", || counters(&status)[0] == 2 + limit);
        let ninth = timed(&node, &asking("7", BEARER));
        // Another session is not held up by this one.
        let other = scope.spawn(|| timed(&node, &asking("7", "Cookie: __Secure-ANON=visitor\r\n")));
        node.eventually("another session is parked", || {
            counters(&status)[0] == 3 + limit
        });
        assert!(asked.iter().all(|a| !a.is_finished()));
        publish(&node, 7, false);
        let mut replies: Vec<_> = asked.into_iter().map(|a| a.join().unwrap()).collect();
        replies.push(other.join().unwrap());
        (replies, ninth)
    });
    assert_at_once("the ninth of a session", &ninth);
    for (reply, took) in &first {
        assert_eq!((reply.status, reply.text().as_str()), (200, ANSWER));
        assert!(waited(reply).is_some() && *took < WAIT, "{took:?}");
    }
    assert_eq!(counters(&status), [3 + limit, 2 + limit, 1, 1, 2, 1]);
    // Its places are free again.
    let again = std::thread::scope(|scope| {
        let asked = scope.spawn(|| timed(&node, &asking("8", BEARER)));
        node.eventually("parked again", || counters(&status)[0] == 4 + limit);
        publish(&node, 8, false);
        asked.join().unwrap()
    });
    assert!(waited(&again.0).is_some());
    assert_eq!(counters(&status), [4 + limit, 3 + limit, 1, 1, 2, 1]);

    // The perf figures are the sums of the threads' counters.
    let perf = node.get("x-admin", "/native/admin/perf").expect("a reply");
    assert_eq!(perf.status, 200);
    let perf: serde_json::Value = serde_json::from_str(&perf.text()).unwrap();
    assert_eq!(
        perf["queryWaits"],
        serde_json::json!({
            "parked": 4 + limit, "atBlock": 3 + limit, "waitEnded": 1,
            "sessionLimit": 1, "noSession": 2, "tooFar": 1
        })
    );
    // The failed callbacks are there by kind (the process's counts: no
    // callback of this chain fails).
    assert_eq!(
        perf["callbackFailures"],
        serde_json::json!({"onTransaction": 0, "onBlock": 0, "callback": 0})
    );
    // And the node's thread, which stands for the one that executes
    // blocks here, served none of the queries: the status and the perf
    // figures are the two requests it had.
    assert_eq!(node.on_node(|node| node.requests.get()), 2);
}

#[test]
fn an_answer_is_stamped_with_the_block_it_was_read_at_and_says_only_if_it_waited() {
    let Some(node) = start("parkstamp") else {
        return;
    };
    let status = node.status.clone();
    publish(&node, 5, true);
    let stamp = |reply: &Reply| {
        (
            reply.header(BLOCK_HEADER).map(str::to_string),
            reply.header(BLOCK_ID_HEADER).map(str::to_string),
        )
    };
    let at = |n: u32| (Some(n.to_string()), Some(hex(&id(n))));

    // At or below the head: at once, stamped with the head, and nothing
    // says it waited.
    for block in ["5", "4", "0"] {
        let answer = timed(&node, &asking(block, ""));
        assert_at_once(block, &answer);
        assert_eq!(stamp(&answer.0), at(5), "{block}");
        assert_eq!(
            answer.0.header(EXPOSE),
            Some("Psibase-Block, Psibase-Block-Id")
        );
    }
    // The head is behind and the request has no session: at once, and the
    // stamp tells the client that it is below what it asked for.
    let answer = timed(&node, &asking("6", ""));
    assert_at_once("behind, no session", &answer);
    assert_eq!(stamp(&answer.0), at(5));
    publish(&node, 6, true);
    let answer = timed(&node, &asking("6", ""));
    assert_at_once("at the new head", &answer);
    assert_eq!(stamp(&answer.0), at(6));
    assert_eq!(counters(&status), [0, 0, 0, 0, 1, 0]);
    // A request that was parked says so whatever its answer is. With a
    // credential on a chain that is booted `x-http` asks `r-transact`
    // whose it is, and this node has no such service: the failure is the
    // node's own reply, which no block is named for, and it waited.
    // (A parked request's answer with its stamp is the real node's test:
    // `programs/psinode/tests/test_at_least_block.py`.)
    let parked = std::thread::scope(|scope| {
        let asked = scope.spawn(|| timed(&node, &asking("7", BEARER)));
        node.eventually("the request is parked", || counters(&status)[0] == 1);
        publish(&node, 7, true);
        asked.join().unwrap()
    });
    assert_eq!(parked.0.status, 500, "{}", parked.0.text());
    // The node's answer to a run of `serve` that failed: the refusal of
    // host-api.md, section 16, with no transaction and no action; the
    // node's cause 10 (no such code), low byte first.
    assert_eq!(parked.0.header("Content-Type"), Some("application/json"));
    assert_eq!(
        parked.0.text(),
        r#"{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"0a000000"},"text":"unknown service account: transact+1"}"#
    );
    assert!(waited(&parked.0).is_some());
    assert_eq!(stamp(&parked.0), (None, None));
    assert_eq!(parked.0.header(EXPOSE), Some(WAITED_HEADER));
    assert_eq!(counters(&status), [1, 1, 0, 0, 1, 0]);
    // That answer can be read by the page that asked when it is the
    // Supervisor's page or a node-local service's, of this node's own name
    // and at the port that was asked (a browser gives a page nothing of
    // an answer that does not name it): the page is named, with
    // credentials, and nobody else is. A page of an app, of a name that
    // only looks like those, at another port, of elsewhere, and a request
    // that names no page, are told nothing.
    let from = |origin: &str| {
        let fields = if origin.is_empty() {
            String::new()
        } else {
            format!("Origin: {origin}\r\n")
        };
        let raw = format!(
            "GET {QUERY} HTTP/1.1\r\nHost: {}\r\n{fields}{BEARER}Content-Length: 0\r\n\r\n",
            host("tokens")
        );
        timed(&node, raw.as_bytes()).0
    };
    for sibling in [
        format!("http://{}", host("supervisor")),
        format!("http://{}", host("x-admin")),
    ] {
        let answer = from(&sibling);
        assert_eq!(answer.status, 500, "{}", answer.text());
        assert_eq!(answer.header("Content-Type"), Some("application/json"));
        assert_eq!(
            answer.header("Access-Control-Allow-Origin"),
            Some(sibling.as_str())
        );
        assert_eq!(
            answer.header("Access-Control-Allow-Credentials"),
            Some("true")
        );
    }
    for other in [
        format!("http://{}", host("homepage")),
        format!("http://{}", host("supervisorx")),
        format!("http://{}", host("xadmin")),
        format!("http://{}:8080", host("supervisor")),
        "http://supervisor.localhost".to_string(),
        "http://supervisor.other.example".to_string(),
        "http://elsewhere.example".to_string(),
        String::new(),
    ] {
        let answer = from(&other);
        assert_eq!(answer.status, 500, "{}", answer.text());
        assert_eq!(
            answer.header("Access-Control-Allow-Origin"),
            None,
            "{other}"
        );
        assert_eq!(
            answer.header("Access-Control-Allow-Credentials"),
            None,
            "{other}"
        );
    }
}
