//! Plan T32, phase 2: where a request runs, the time budget, and that a
//! run which is given up (it was cut off at the inline budget before
//! anything of it had left its thread) leaves nothing behind.
//!
//! The node of these tests has no chain: the queries are those of the
//! node-local services (`x-admin`'s `/common/rootdomain` is answered
//! inside `serve` and reads node-local state only).

mod support;
use psinode_http::threads::{ThreadStats, ThreadsStatus, BUDGET_HEADER};
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use support::{get, host, read_reply, Reply, Setup, TestNode};

const QUERY: &str = "/common/rootdomain";
const ANSWER: &str = "\"psibase.localhost\"";

fn service(status: &ThreadsStatus, field: impl Fn(&ThreadStats) -> &AtomicU64) -> u64 {
    status
        .service
        .iter()
        .map(|t| field(&t.stats).load(Ordering::Relaxed))
        .sum()
}
fn workers(status: &ThreadsStatus, field: impl Fn(&ThreadStats) -> &AtomicU64) -> u64 {
    status
        .workers
        .iter()
        .map(|t| field(&t.stats).load(Ordering::Relaxed))
        .sum()
}

fn with_budget(target: &str, millis: &str) -> Vec<u8> {
    format!(
        "GET {target} HTTP/1.1\r\nHost: {}\r\n{BUDGET_HEADER}: {millis}\r\n\r\n",
        host("x-admin")
    )
    .into_bytes()
}

fn query(node: &TestNode) -> Reply {
    node.get("x-admin", QUERY).expect("a reply")
}

/// What the node thread did to the node-local databases, and the head it
/// published.
fn node_thread(node: &TestNode) -> (u64, psinode_native::db::SubjectiveStats, u64) {
    node.on_node(|node| {
        (
            node.requests.get(),
            node.system.shared_database.subjective_stats(),
            node.system.shared_database.head_version(),
        )
    })
}

/// The node's answer to a query cut off at its limit: the refusal of
/// host-api.md, section 16, with the node's cause 1.
const TIMED_OUT: &str = r#"{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"01000000"},"text":"transaction timed out"}"#;

#[test]
fn a_query_runs_on_the_thread_that_owns_its_connection() {
    // A budget no query of a debug build on a loaded machine exceeds.
    let Some(node) = TestNode::start(
        "inline",
        Setup {
            args: &["--query-inline-budget", "30000000"],
            ..Setup::default()
        },
    ) else {
        return;
    };
    // Warm: the modules are loaded on every thread a connection may land on.
    for _ in 0..8 {
        assert_eq!(query(&node).text(), ANSWER);
    }
    let status = &node.status;
    let before = node_thread(&node);
    let executed = service(status, |s| &s.executed);
    // One connection, kept alive: every request on its thread.
    let mut stream = node.connect();
    for _ in 0..200 {
        stream.write_all(&get("x-admin", QUERY)).unwrap();
        let reply = read_reply(&mut stream).unwrap();
        assert_eq!((reply.status, reply.text().as_str()), (200, ANSWER));
        assert_eq!(reply.header("keep-alive"), Some("timeout=4"));
    }
    assert_eq!(service(status, |s| &s.executed) - executed, 200);
    assert_eq!(service(status, |s| &s.effects), 0);
    assert_eq!(service(status, |s| &s.to_node), 0);
    assert_eq!(service(status, |s| &s.to_worker), 0);
    assert_eq!(
        service(status, |s| &s.restarts) + service(status, |s| &s.timeouts),
        0
    );
    // The service threads opened sections (x-http does, for every
    // request); none published or wrote the store. (Each was the
    // node-local root's writer while it was open.)
    assert!(service(status, |s| &s.sections) >= 200);
    assert_eq!(service(status, |s| &s.published_sections), 0);
    assert_eq!(service(status, |s| &s.direct_writes), 0);
    // And the node thread did nothing at all for them: no request, no
    // section, no lock, no write, no publication.
    assert_eq!(node_thread(&node), before);
    // No socket of a request is in the node's set or table.
    assert_eq!(node.sockets(), (1, 1));

    // A native endpoint is the node thread's, without a local attempt.
    let reply = node.get("x-admin", "/native/admin/status").unwrap();
    assert_eq!(reply.status, 200);
    assert_eq!(service(status, |s| &s.to_node), 1);
    assert_eq!(node_thread(&node).0, before.0 + 1);
    assert_eq!(service(status, |s| &s.executed) - executed, 200);

    // A request that writes node-local state is served here too
    // (gofractally/psibase#2277): this thread is the writer of the
    // node-local databases from the request's first write, and what it
    // wrote is published before the reply leaves. The node thread runs
    // nothing of the request; it is told that the host configuration
    // changed and reads it.
    let changed = node.get("x-admin", "/config").unwrap().text();
    let put = format!(
        "PUT /config HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{changed}",
        host("x-admin"),
        changed.len()
    );
    let effects = service(status, |s| &s.effects);
    let to_node = service(status, |s| &s.to_node);
    let node_requests = node_thread(&node).0;
    let published = service(status, |s| &s.published_sections);
    let reply = node.exchange(put.as_bytes()).unwrap();
    assert_eq!(reply.status, 200, "{}", reply.text());
    // (the run changed something outside its thread, so it was one that
    // is finished where it is)
    assert_eq!(service(status, |s| &s.effects), effects + 1);
    assert_eq!(service(status, |s| &s.to_node), to_node);
    assert!(service(status, |s| &s.published_sections) > published);
    assert!(service(status, |s| &s.locked_sections) > 0);
    assert_eq!(node_thread(&node).0, node_requests);
    // The next request reads what was written, on whatever thread.
    assert_eq!(node.get("x-admin", "/config").unwrap().text(), changed);
    assert_eq!(query(&node).text(), ANSWER);
}

#[test]
fn the_budget_decides_where_a_query_runs_and_when_it_is_cut_off() {
    // An inline budget of a microsecond: no query fits. One worker.
    let Some(node) = TestNode::start(
        "budget",
        Setup {
            args: &["--query-inline-budget", "1", "--query-threads", "1"],
            service_threads: Some(1),
            ..Setup::default()
        },
    ) else {
        return;
    };
    let status = &node.status;
    // A hint above the inline budget: straight to a worker, cut off at
    // min(hint, http-timeout). Also loads the modules on the worker.
    for _ in 0..3 {
        let reply = node.exchange(&with_budget(QUERY, "60000")).unwrap();
        assert_eq!((reply.status, reply.text().as_str()), (200, ANSWER));
    }
    assert_eq!(service(status, |s| &s.to_worker), 3);
    assert_eq!(service(status, |s| &s.executed), 0);
    assert_eq!(workers(status, |s| &s.executed), 3);
    assert_eq!(service(status, |s| &s.restarts), 0);

    let before = node_thread(&node);
    // No hint: cut off at the inline budget, run again on the worker, and
    // answered as if nothing had happened. (The first query on the service
    // thread loads the modules there, which is not the query's time: it
    // may complete, as may any query the clock looks at late. So: until
    // restarts are seen, every reply right, and no query run again twice.)
    let mut restarted = 0;
    for _ in 0..5000 {
        let reply = query(&node);
        assert_eq!((reply.status, reply.text().as_str()), (200, ANSWER));
        let now = service(status, |s| &s.restarts);
        assert!(
            now - restarted <= 1,
            "one query, {} restarts; {}",
            now - restarted,
            status.json()
        );
        restarted = now;
        if restarted >= 20 {
            break;
        }
    }
    assert!(restarted >= 20, "{}", status.json());
    assert_eq!(service(status, |s| &s.to_worker), 3 + restarted);
    assert_eq!(service(status, |s| &s.timeouts), 0);
    // What the cut-off runs did is nowhere: the node thread saw nothing
    // (no request, no section, no publication, the same head), no socket
    // or socket row is left, and neither kind of thread wrote the store.
    assert_eq!(node_thread(&node), before);
    assert_eq!(node.sockets(), (1, 1));
    assert_eq!(
        service(status, |s| &s.published_sections) + workers(status, |s| &s.published_sections),
        0
    );
    assert_eq!(
        service(status, |s| &s.direct_writes) + workers(status, |s| &s.direct_writes),
        0
    );

    // A hint at or under the inline budget: run inline, cut off at the
    // hint, and that is the answer. The connection serves the next
    // request.
    //
    // The clock is a thread that looks every 50 microseconds: on a machine
    // that is busy it looks late, and a query that has answered by then
    // has its answer. So: at least 50 queries, and on until 25 were cut
    // off; every reply is one of the two, and the node counts as a
    // timeout exactly the queries it answered with the timeout.
    let mut stream = node.connect();
    let mut timed_out = 0;
    let mut sent = 0;
    while sent < 50 || (timed_out < 25 && sent < 5000) {
        sent += 1;
        stream.write_all(&with_budget(QUERY, "0.001")).unwrap();
        let reply = read_reply(&mut stream).unwrap();
        if reply.status == 500 {
            assert_eq!(reply.text(), TIMED_OUT);
            timed_out += 1;
        } else {
            // It answered before the clock looked.
            assert_eq!((reply.status, reply.text().as_str()), (200, ANSWER));
        }
        assert_eq!(
            service(status, |s| &s.timeouts),
            timed_out,
            "after {sent}; {}",
            status.json()
        );
    }
    assert!(timed_out >= 25, "{timed_out} of {sent}; {}", status.json());
    assert_eq!(service(status, |s| &s.timeouts), timed_out);
    assert_eq!(
        service(status, |s| &s.restarts),
        restarted,
        "a query with a hint is not run again"
    );

    // A header is no way around the limit: a request with an Upgrade
    // header is the node thread's, and its run is cut off at the hint
    // there too, with the same answer.
    let upgrade = format!(
        "GET {QUERY} HTTP/1.1\r\nHost: {}\r\nUpgrade: none\r\n{BUDGET_HEADER}: 0.001\r\n\r\n",
        host("x-admin")
    );
    let to_node = service(status, |s| &s.to_node);
    let mut timed_out_on_node = 0;
    let mut sent = 0;
    while sent < 50 || (timed_out_on_node < 25 && sent < 5000) {
        sent += 1;
        stream.write_all(upgrade.as_bytes()).unwrap();
        let reply = read_reply(&mut stream).unwrap();
        if reply.status == 500 {
            assert_eq!(reply.text(), TIMED_OUT);
            timed_out_on_node += 1;
        } else {
            assert_eq!((reply.status, reply.text().as_str()), (200, ANSWER));
        }
    }
    assert!(
        timed_out_on_node >= 25,
        "{timed_out_on_node} of {sent}; {}",
        status.json()
    );
    assert_eq!(service(status, |s| &s.to_node), to_node + sent);

    // A hint over the inline budget that the query exceeds on the worker:
    // the timeout, from the worker.
    let worker_timeouts = workers(status, |s| &s.timeouts);
    let mut timed_out_there = 0;
    let mut sent = 0;
    while sent < 50 || (timed_out_there < 25 && sent < 5000) {
        sent += 1;
        stream.write_all(&with_budget(QUERY, "0.002")).unwrap();
        let reply = read_reply(&mut stream).unwrap();
        if reply.status == 500 {
            assert_eq!(reply.text(), TIMED_OUT);
            timed_out_there += 1;
        } else {
            assert_eq!((reply.status, reply.text().as_str()), (200, ANSWER));
        }
        assert_eq!(
            workers(status, |s| &s.timeouts) - worker_timeouts,
            timed_out_there,
            "after {sent}; {}",
            status.json()
        );
    }
    assert!(
        timed_out_there >= 25,
        "{timed_out_there} of {sent}; {}",
        status.json()
    );
    assert_eq!(
        workers(status, |s| &s.timeouts) - worker_timeouts,
        timed_out_there
    );
    // The service thread counts those too, when it sends the answer, and
    // ran none of them again.
    assert_eq!(
        service(status, |s| &s.timeouts),
        timed_out + timed_out_there
    );
    assert_eq!(service(status, |s| &s.restarts), restarted);
    // The threads go on serving.
    let reply = node.exchange(&with_budget(QUERY, "60000")).unwrap();
    assert_eq!((reply.status, reply.text().as_str()), (200, ANSWER));
    // A hint that is not a positive number is no hint.
    for hint in ["0", "-3", "soon", ""] {
        let reply = node.exchange(&with_budget(QUERY, hint)).unwrap();
        assert_eq!(
            (reply.status, reply.text().as_str()),
            (200, ANSWER),
            "{hint:?}"
        );
    }
    assert_eq!(node.sockets(), (1, 1));
}

#[test]
fn a_full_queue_is_a_503_and_nothing_grows() {
    // One worker, one place in its queue, every query goes there.
    let Some(node) = TestNode::start(
        "busy",
        Setup {
            args: &[
                "--query-inline-budget",
                "1",
                "--query-threads",
                "1",
                "--query-queue-size",
                "1",
            ],
            service_threads: Some(1),
            ..Setup::default()
        },
    ) else {
        return;
    };
    let status = &node.status;
    assert_eq!(query(&node).text(), ANSWER);
    let (ok, busy) = std::thread::scope(|scope| {
        let clients: Vec<_> = (0..24)
            .map(|_| {
                scope.spawn(|| {
                    let mut stream = node.connect();
                    let (mut ok, mut busy) = (0u64, 0u64);
                    for _ in 0..40 {
                        stream.write_all(&with_budget(QUERY, "60000")).unwrap();
                        let reply = read_reply(&mut stream).unwrap();
                        match reply.status {
                            200 => {
                                assert_eq!(reply.text(), ANSWER);
                                ok += 1;
                            }
                            503 => {
                                assert_eq!(reply.header("retry-after"), Some("1"));
                                assert_eq!(reply.header("keep-alive"), Some("timeout=4"));
                                busy += 1;
                            }
                            other => panic!("{other}: {}", reply.text()),
                        }
                    }
                    (ok, busy)
                })
            })
            .collect();
        clients
            .into_iter()
            .map(|c| c.join().unwrap())
            .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
    });
    assert_eq!(ok + busy, 24 * 40);
    // Every refusal is counted, and with 24 clients for one place there
    // are some.
    assert_eq!(service(status, |s| &s.busy), busy);
    assert!(busy > 0, "{}", status.json());
    // For the log's activity line (gofractally/psibase#2401): the 503s,
    // and only they, are the failed requests, each in its own thread's
    // count.
    assert_eq!(status.activity(), (ok + busy + 1, busy));
    assert_eq!(query(&node).text(), ANSWER);
    assert_eq!(node.sockets(), (1, 1));
}
