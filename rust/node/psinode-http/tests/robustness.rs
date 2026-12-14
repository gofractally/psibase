//! The connection layer against clients that misbehave (plan T19,
//! acceptance "robustness"): malformed requests, truncated ones, heads and
//! bodies over the limits, bad chunked encoding, pipelining, a slow
//! client, clients that hang up while a service runs, many connections at
//! once. In every case: no panic, no hang, the node answers the next
//! request, and no socket is left in the socket set.
//!
//! Each test starts its own node (a new database with the node-local
//! services installed) and stops it. They run in one process, so the
//! services are compiled once.

mod support;
use std::io::{Read, Write};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use support::{closed_after, get, post, read_replies, read_reply, Setup, TestNode, ROOT};

fn status_ok(node: &TestNode) {
    let reply = node
        .get("x-admin", "/native/admin/status")
        .expect("a reply");
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert_eq!(reply.header("content-type"), Some("application/json"));
    assert!(reply.text().starts_with('['), "{}", reply.text());
}

/// Only the log socket is left, in the set and in the table.
fn no_sockets_left(node: &TestNode) {
    node.eventually("every request socket is closed and removed", || {
        node.sockets() == (1, 1)
    });
    node.eventually("every connection is closed", || {
        node.stats.open.load(Ordering::Relaxed) == 0
    });
}

/// The node's own addresses are answered only for a request that x-admin
/// said is an admin's. With x-admin no longer asked (its row with x-http
/// removed) nobody says so, and every one of them is refused; if x-http
/// will not remove the row, that is as good.
#[test]
fn native_endpoints_need_x_admin_to_say_so() {
    let Some(node) = TestNode::start("native-unsaid", Setup::default()) else {
        return;
    };
    status_ok(&node);
    let removed = node
        .exchange(&post(
            "x-http",
            "/unregister_server",
            "application/json",
            b"\"x-admin\"",
        ))
        .unwrap();
    if removed.status != 200 {
        // x-admin stays registered: it is still asked, and still answers.
        status_ok(&node);
        return;
    }
    for target in [
        "/native/admin/status",
        "/native/admin/keys",
        "/native/admin/keys/devices",
        "/native/admin/nothing",
    ] {
        let reply = node.get("x-admin", target).unwrap();
        assert_eq!(
            (reply.status, reply.text().as_str()),
            (401, "Not authorized"),
            "{target}"
        );
    }
    for target in ["/native/admin/keys", "/native/admin/keys/unlock"] {
        let reply = node
            .exchange(&post("x-admin", target, "application/json", b"{}"))
            .unwrap();
        assert_eq!(reply.status, 401, "{target}: {}", reply.text());
    }
}

#[test]
fn native_endpoints_and_static_content() {
    let Some(node) = TestNode::start("native", Setup::default()) else {
        return;
    };
    status_ok(&node);
    // The node has no chain: it says so.
    let status = node.get("x-admin", "/native/admin/status").unwrap();
    assert_eq!(
        status.text(),
        r#"["storage-pressure-unavailable","needgenesis"]"#
    );
    assert_eq!(status.header("keep-alive"), Some("timeout=4"));
    assert!(
        status.header("psibase-block").is_none(),
        "the node's own words carry no block"
    );
    // Not for every host: x-admin decides who reaches the native endpoints.
    let other = node.get("x-peers", "/native/admin/status").unwrap();
    assert_eq!(other.status, 404);
    // Wrong method, unknown endpoint, wrong content type.
    let reply = node
        .exchange(&post("x-admin", "/native/admin/status", "text/plain", b""))
        .unwrap();
    assert_eq!(reply.status, 405);
    assert_eq!(reply.header("allow"), Some("GET"));
    assert_eq!(
        reply.text(),
        "The resource '/native/admin/status' does not accept the method POST."
    );
    let reply = node.get("x-admin", "/native/admin/nothing").unwrap();
    assert_eq!(
        (reply.status, reply.text().as_str()),
        (404, "The resource '/native/admin/nothing' was not found.")
    );
    let reply = node
        .exchange(&post("x-admin", "/native/admin/keys", "text/plain", b"{}"))
        .unwrap();
    assert_eq!(
        (reply.status, reply.text().as_str()),
        (415, "Content-Type must be application/json\n")
    );
    assert_eq!(
        node.get("x-admin", "/native/admin/keys").unwrap().text(),
        "[]"
    );
    // A method the node does not pass to services.
    let reply = node
        .exchange(format!("PATCH /x HTTP/1.1\r\nHost: x-admin.{ROOT}\r\n\r\n").as_bytes())
        .unwrap();
    assert_eq!(reply.status, 405);
    assert_eq!(reply.header("allow"), Some("GET, POST, OPTIONS"));
    assert_eq!(reply.header("access-control-allow-origin"), Some("*"));
    // The administrator's pages, from the local services' own store.
    let page = node.get("x-admin", "/").unwrap();
    assert_eq!(page.status, 200, "{}", page.text());
    assert!(page
        .header("content-type")
        .unwrap()
        .starts_with("text/html"));
    assert!(page.text().contains("<html"), "{}", page.text());
    // The configuration a service reads from the row the node wrote.
    let config = node.get("x-admin", "/config").unwrap();
    assert_eq!(config.status, 200);
    assert!(
        config.text().contains(r#""hosts":["psibase.localhost"]"#),
        "{}",
        config.text()
    );
    assert!(
        config.text().contains(r#""http_timeout":4000000"#),
        "{}",
        config.text()
    );
    // HTTP/1.0 and Connection: close end the connection after the reply.
    for raw in [
        format!("GET /native/admin/status HTTP/1.0\r\nHost: x-admin.{ROOT}\r\n\r\n"),
        format!("GET /native/admin/status HTTP/1.1\r\nHost: x-admin.{ROOT}\r\nConnection: close\r\n\r\n"),
    ] {
        let mut stream = node.connect();
        stream.write_all(raw.as_bytes()).unwrap();
        let reply = read_reply(&mut stream).unwrap();
        assert_eq!(reply.status, 200);
        assert!(reply.header("keep-alive").is_none());
        assert!(closed_after(&mut stream, Duration::from_secs(3)).is_some());
    }
    no_sockets_left(&node);
}

#[test]
fn keep_alive_and_pipelining() {
    let Some(node) = TestNode::start("pipelining", Setup::default()) else {
        return;
    };
    // Twenty requests on one connection, one after the other.
    let mut stream = node.connect();
    for _ in 0..20 {
        stream
            .write_all(&get("x-admin", "/native/admin/status"))
            .unwrap();
        assert_eq!(read_reply(&mut stream).unwrap().status, 200);
    }
    drop(stream);
    // Twelve requests in one write: twelve replies, in order (more than
    // the eight replies the C++ session queues).
    let mut stream = node.connect();
    let mut all = Vec::new();
    for i in 0..12 {
        if i % 3 == 1 {
            all.extend_from_slice(&get("x-admin", "/native/admin/nothing"));
        } else if i % 3 == 2 {
            all.extend_from_slice(&post(
                "x-admin",
                "/native/admin/status",
                "text/plain",
                b"body",
            ));
        } else {
            all.extend_from_slice(&get("x-admin", "/native/admin/status"));
        }
    }
    stream.write_all(&all).unwrap();
    let replies = read_replies(&mut stream, 12);
    let statuses: Vec<u16> = replies.iter().map(|r| r.status).collect();
    assert_eq!(
        statuses,
        [200, 404, 405, 200, 404, 405, 200, 404, 405, 200, 404, 405]
    );
    // A pipelined request after a malformed one is not served.
    let mut stream = node.connect();
    let mut all = get("x-admin", "/native/admin/status");
    all.extend_from_slice(b"BAD REQUEST LINE\r\n\r\n");
    all.extend_from_slice(&get("x-admin", "/native/admin/status"));
    stream.write_all(&all).unwrap();
    let replies = read_replies(&mut stream, 3);
    assert_eq!(replies.len(), 1);
    no_sockets_left(&node);
    assert!(node.stats.refused.load(Ordering::Relaxed) >= 1);
}

#[test]
fn malformed_requests_are_closed_without_a_reply() {
    let Some(node) = TestNode::start("malformed", Setup::default()) else {
        return;
    };
    let host = format!("x-admin.{ROOT}");
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("binary garbage", [vec![0x16, 3, 1, 2, 0, 1, 0, 1, 0xfc, 3, 3], vec![0u8; 64], b"\r\n\r\n".to_vec()].concat()),
        ("no version", b"GET /\r\n\r\n".to_vec()),
        ("HTTP/2.0", format!("GET / HTTP/2.0\r\nHost: {host}\r\n\r\n").into_bytes()),
        ("two spaces", format!("GET  / HTTP/1.1\r\nHost: {host}\r\n\r\n").into_bytes()),
        ("bare LF", format!("GET / HTTP/1.1\nHost: {host}\n\n").into_bytes()),
        ("space in a field name", format!("GET / HTTP/1.1\r\nHost: {host}\r\nBad Name: x\r\n\r\n").into_bytes()),
        ("field without a colon", format!("GET / HTTP/1.1\r\nHost: {host}\r\nNoColon\r\n\r\n").into_bytes()),
        ("control byte in the target", format!("GET /a\u{1}b HTTP/1.1\r\nHost: {host}\r\n\r\n").into_bytes()),
        ("two unequal Content-Length", format!("POST / HTTP/1.1\r\nHost: {host}\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab").into_bytes()),
        ("an empty line first", format!("\r\nGET / HTTP/1.1\r\nHost: {host}\r\n\r\n").into_bytes()),
        ("negative Content-Length", format!("POST / HTTP/1.1\r\nHost: {host}\r\nContent-Length: -1\r\n\r\n").into_bytes()),
        ("Content-Length and chunked", format!("POST / HTTP/1.1\r\nHost: {host}\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na\r\n0\r\n\r\n").into_bytes()),
        ("bad chunk size", format!("POST / HTTP/1.1\r\nHost: {host}\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\nabc\r\n0\r\n\r\n").into_bytes()),
        ("chunk without its line end", format!("POST / HTTP/1.1\r\nHost: {host}\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabcXX0\r\n\r\n").into_bytes()),
        ("Content-Length over the limit", format!("POST / HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n\r\n", 20 * 1024 * 1024 + 1).into_bytes()),
        ("Content-Length beyond u64", format!("POST / HTTP/1.1\r\nHost: {host}\r\nContent-Length: 99999999999999999999999\r\n\r\n").into_bytes()),
        ("a head over the limit", [format!("GET / HTTP/1.1\r\nHost: {host}\r\nX: ").into_bytes(), vec![b'a'; 9000], b"\r\n\r\n".to_vec()].concat()),
        ("a head that never ends", vec![b'A'; 70000]),
    ];
    for (name, raw) in &cases {
        let mut stream = node.connect();
        // The node may close while this is still writing.
        let _ = stream.write_all(raw);
        let mut received = Vec::new();
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        let ended = match stream.read_to_end(&mut received) {
            Ok(_) => true,
            Err(e) => e.kind() == std::io::ErrorKind::ConnectionReset,
        };
        assert!(ended, "{name}: the connection was not closed");
        let received = String::from_utf8_lossy(&received);
        if *name == "Content-Length over the limit" {
            // (in words: a page that sends too much can say so)
            assert!(
                received.starts_with("HTTP/1.1 413 Payload Too Large\r\n")
                    && received.ends_with(
                        "the request's body is larger than this node takes (20971520 bytes)"
                    ),
                "{name}: got {received:?}"
            );
        } else {
            assert!(received.is_empty(), "{name}: got {received:?}");
        }
        status_ok(&node);
    }
    assert_eq!(
        node.stats.refused.load(Ordering::Relaxed),
        cases.len() as u64
    );
    // Truncated requests: the client gives up half way.
    for raw in [
        &b"GET /native/admin/sta"[..],
        b"GET /native/admin/status HTTP/1.1\r\nHost: x-adm",
        b"POST /graphql HTTP/1.1\r\nHost: x-admin.psibase.localhost\r\nContent-Length: 100\r\n\r\nabc",
        b"POST /graphql HTTP/1.1\r\nHost: x-admin.psibase.localhost\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nab",
    ] {
        let mut stream = node.connect();
        stream.write_all(raw).unwrap();
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let mut received = Vec::new();
        let _ = stream.read_to_end(&mut received);
        assert!(received.is_empty());
    }
    status_ok(&node);
    no_sockets_left(&node);
}

#[test]
fn limits_are_at_the_cpp_sizes() {
    let Some(node) = TestNode::start("limits", Setup::default()) else {
        return;
    };
    let head = |total: usize| {
        let base = format!("GET /native/admin/status HTTP/1.1\r\nHost: x-admin.{ROOT}\r\nX-Pad: ");
        let mut raw = base.into_bytes();
        let pad = total - raw.len() - 4;
        raw.extend(std::iter::repeat_n(b'a', pad));
        raw.extend_from_slice(b"\r\n\r\n");
        assert_eq!(raw.len(), total);
        raw
    };
    assert_eq!(
        node.exchange(&head(psinode_http::parser::HEADER_LIMIT))
            .map(|r| r.status),
        Some(200)
    );
    assert_eq!(
        node.exchange(&head(psinode_http::parser::HEADER_LIMIT + 1)),
        None
    );
    // A body of exactly the limit is taken (and given to the service); one
    // byte more is refused when its length is read, before any of it.
    let limit = 20 * 1024 * 1024;
    let mut raw = format!(
        "POST /nothing HTTP/1.1\r\nHost: x-admin.{ROOT}\r\nContent-Type: text/plain\r\nContent-Length: {limit}\r\n\r\n"
    )
    .into_bytes();
    raw.resize(raw.len() + limit, b' ');
    // (What x-http makes of 20 MiB is its own matter: the C++ node's
    // answer to a body of this size is a trap of the service too.)
    let reply = node
        .exchange(&raw)
        .expect("a body at the limit is answered");
    assert!(
        reply.status == 404 || reply.status == 500,
        "{} {}",
        reply.status,
        reply.text()
    );
    // The same, chunked, and one chunk over.
    let chunk = [b"10000\r\n".to_vec(), vec![b' '; 65536], b"\r\n".to_vec()].concat();
    let mut raw = format!(
        "POST /nothing HTTP/1.1\r\nHost: x-admin.{ROOT}\r\nContent-Type: text/plain\r\nTransfer-Encoding: chunked\r\n\r\n"
    )
    .into_bytes();
    for _ in 0..limit / 65536 {
        raw.extend_from_slice(&chunk);
    }
    let mut at_limit = raw.clone();
    at_limit.extend_from_slice(b"0\r\n\r\n");
    assert!(node.exchange(&at_limit).is_some());
    raw.extend_from_slice(b"1\r\nx\r\n0\r\n\r\n");
    assert_eq!(node.exchange(&raw).map(|r| r.status), Some(413));
    status_ok(&node);
    no_sockets_left(&node);
}

#[test]
fn a_slow_or_silent_client_is_dropped_at_the_idle_timeout() {
    let Some(node) = TestNode::start(
        "slow",
        Setup {
            http_timeout: "1",
            ..Setup::default()
        },
    ) else {
        return;
    };
    let near = |d: Option<Duration>| {
        let d = d.expect("the node closes the connection");
        assert!(
            d >= Duration::from_millis(900) && d < Duration::from_millis(2500),
            "{d:?}"
        );
    };
    // Says nothing.
    let mut stream = node.connect();
    near(closed_after(&mut stream, Duration::from_secs(10)));
    // Stops in the middle of the head, of the body.
    for raw in [
        &b"GET /native/admin/status HTTP/1.1\r\nHost: x-adm"[..],
        b"POST /graphql HTTP/1.1\r\nHost: x-admin.psibase.localhost\r\nContent-Length: 100\r\n\r\nabc",
    ] {
        let mut stream = node.connect();
        stream.write_all(raw).unwrap();
        // It is told why before the connection is closed: an upload that
        // is too slow for http-timeout is not a connection that was reset
        // with no word anywhere.
        let started = Instant::now();
        let reply = read_reply(&mut stream).expect("a request that is not whole in time is answered");
        near(Some(started.elapsed()));
        assert_eq!(reply.status, 408);
        assert_eq!(
            reply.text(),
            "the request did not arrive in whole within 1 s, nor 64 KiB of it (http-timeout): it is not served"
        );
        assert_eq!(reply.header("connection"), Some("close"));
        assert!(closed_after(&mut stream, Duration::from_secs(10)).is_some());
    }
    // A large body on a slow line is not a slow client: while 64 KiB
    // arrive in every http-timeout the request has the time again (a
    // chain's boot is one request of 11 MB, and took longer than the
    // timeout over a line with latency). Here 100 KiB every 600 ms, for
    // 2.4 s, with a timeout of 1 s.
    let mut stream = node.connect();
    stream
        .write_all(
            format!("POST /nothing HTTP/1.1\r\nHost: x-admin.{ROOT}\r\nContent-Type: text/plain\r\nContent-Length: 409600\r\n\r\n")
                .as_bytes(),
        )
        .unwrap();
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(600));
        stream.write_all(&[b' '; 102400]).unwrap();
    }
    let reply = read_reply(&mut stream).expect("a body that keeps arriving is taken");
    assert_ne!(reply.status, 408, "{}", reply.text());
    // Slowloris: a byte of the head every 100 ms does not keep it open:
    // the timer runs from the accept, not from the last byte.
    let mut stream = node.connect();
    let started = Instant::now();
    stream
        .write_all(
            format!("GET /native/admin/status HTTP/1.1\r\nHost: x-admin.{ROOT}\r\nX-Slow: ")
                .as_bytes(),
        )
        .unwrap();
    let mut closed = None;
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(100));
        if stream.write_all(b"a").is_err() {
            closed = Some(started.elapsed());
            break;
        }
    }
    let closed = closed.expect("a slow client is dropped");
    assert!(closed < Duration::from_secs(3), "{closed:?}");
    // Idle after a reply: the same timeout, announced in the reply.
    let mut stream = node.connect();
    stream
        .write_all(&get("x-admin", "/native/admin/status"))
        .unwrap();
    let reply = read_reply(&mut stream).unwrap();
    assert_eq!(reply.header("keep-alive"), Some("timeout=1"));
    near(closed_after(&mut stream, Duration::from_secs(10)));
    assert!(node.stats.idle_closed.load(Ordering::Relaxed) >= 5);
    // A request that comes in time is answered.
    let mut stream = node.connect();
    std::thread::sleep(Duration::from_millis(500));
    stream
        .write_all(&get("x-admin", "/native/admin/status"))
        .unwrap();
    assert_eq!(read_reply(&mut stream).unwrap().status, 200);
    // A request that begins on an idle connection has the idle time again,
    // from its first bytes, to be in whole: its first part just before the
    // idle deadline and the rest just after are one request (a client that
    // sends the head and the body with two writes), not a slow client. The
    // connection of the request above: idle 700 ms, half a request, and
    // the other half 1.3 s after the reply.
    std::thread::sleep(Duration::from_millis(700));
    let request = get("x-admin", "/native/admin/status");
    let (first, rest) = request.split_at(request.len() / 2);
    stream.write_all(first).unwrap();
    std::thread::sleep(Duration::from_millis(600));
    // (A node that has closed takes the bytes or not: the reply decides.)
    let _ = stream.write_all(rest);
    assert_eq!(
        read_reply(&mut stream).map(|reply| reply.status),
        Some(200),
        "a request that began before the idle deadline and ended after it was dropped"
    );
    // And no longer than that: half a request, then nothing.
    stream.write_all(first).unwrap();
    near(closed_after(&mut stream, Duration::from_secs(10)));
    no_sockets_left(&node);
}

#[test]
fn clients_that_hang_up_leave_nothing_behind() {
    let Some(node) = TestNode::start("hangup", Setup::default()) else {
        return;
    };
    // The client is gone before, or while, its request is served.
    for i in 0..200 {
        let mut stream = node.connect();
        let raw = match i % 4 {
            0 => get("x-admin", "/native/admin/status"),
            1 => get("x-admin", "/"),
            2 => post("x-admin", "/nothing", "application/json", b"{}"),
            _ => get("nosuch", "/"),
        };
        stream.write_all(&raw).unwrap();
        if i % 2 == 0 {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
        drop(stream);
    }
    status_ok(&node);
    no_sockets_left(&node);
    assert!(node.stats.accepted.load(Ordering::Relaxed) >= 200);
}

#[test]
fn many_connections_at_once() {
    let Some(node) = TestNode::start(
        "many",
        Setup {
            tcp: true,
            ..Setup::default()
        },
    ) else {
        return;
    };
    // 240 connections open at the same time, half unix, half TCP, each
    // with one request; then each a second request on the same connection.
    let tcp = node.tcp.expect("a TCP listener");
    let mut unix = Vec::new();
    let mut tcps = Vec::new();
    for _ in 0..120 {
        unix.push(node.connect());
        let stream = std::net::TcpStream::connect(tcp).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        tcps.push(stream);
    }
    node.eventually("all connections are accepted", || {
        node.stats.open.load(Ordering::Relaxed) == 240
    });
    for round in 0..2 {
        for stream in unix.iter_mut() {
            stream
                .write_all(&get("x-admin", "/native/admin/status"))
                .unwrap();
        }
        // (Over TCP nobody is an administrator by the address: a route
        // anybody may ask.)
        for stream in tcps.iter_mut() {
            stream
                .write_all(&get("x-admin", "/admin-login/state"))
                .unwrap();
        }
        for stream in unix.iter_mut() {
            assert_eq!(
                read_reply(stream).expect("a reply").status,
                200,
                "round {round}"
            );
        }
        for stream in tcps.iter_mut() {
            assert_eq!(
                read_reply(stream).expect("a reply").status,
                200,
                "round {round}"
            );
        }
    }
    drop(unix);
    drop(tcps);
    no_sockets_left(&node);
    assert_eq!(node.stats.requests.load(Ordering::Relaxed), 480);
}

#[test]
fn listeners() {
    let Some(node) = TestNode::start("listeners", Setup::default()) else {
        return;
    };
    // The path is in use: a second server leaves it alone and fails.
    let (executor, _queue) = psinode_http::node::job_queue();
    let limits = std::sync::Arc::new(psinode_http::handle_request::Limits {
        max_request_size: 1024,
        idle_timeout_us: (-1).into(),
        shutdown: false.into(),
    });
    let second = psinode_http::server::Server::start(
        psinode_http::server::ServerConfig {
            listen: vec![psinode_http::server::ListenSpec::Local(node.sock.clone())],
            limits: limits.clone(),
            tls: None,
            threads: Default::default(),
        },
        std::sync::Arc::new(executor.clone()),
    );
    assert!(second.err().unwrap().contains("http unix socket is in use"));
    status_ok(&node);
    // A stale path (nothing listens) is replaced.
    let stale = node.dir.path().join("stale");
    drop(std::os::unix::net::UnixListener::bind(&stale).unwrap());
    assert!(stale.exists());
    let mut third = psinode_http::server::Server::start(
        psinode_http::server::ServerConfig {
            listen: vec![psinode_http::server::ListenSpec::Local(stale.clone())],
            limits: limits.clone(),
            tls: None,
            threads: Default::default(),
        },
        std::sync::Arc::new(executor.clone()),
    )
    .unwrap();
    assert!(std::os::unix::net::UnixStream::connect(&stale).is_ok());
    third.stop();
    assert!(
        !stale.exists(),
        "the socket file is removed when the server stops"
    );
    // TLS without an acceptor is refused; with nothing else, no server.
    let tls = psinode_http::server::Server::start(
        psinode_http::server::ServerConfig {
            listen: vec![psinode_http::server::ListenSpec::Tls(
                "127.0.0.1:0".parse().unwrap(),
            )],
            limits,
            tls: None,
            threads: Default::default(),
        },
        std::sync::Arc::new(executor),
    );
    assert!(tls.err().unwrap().contains("no TLS acceptor"));
}

#[test]
fn services_change_the_timeout_and_ask_for_a_shutdown() {
    let Some(node) = TestNode::start("admin", Setup::default()) else {
        return;
    };
    // The configuration as a service publishes it, changed and put back
    // through x-admin: the node applies the new idle timeout.
    let config = node.get("x-admin", "/config").unwrap();
    assert_eq!(config.status, 200);
    let changed = config
        .text()
        .replace(r#""http_timeout":4000000"#, r#""http_timeout":9000000"#);
    assert_ne!(changed, config.text());
    let mut raw = format!(
        "PUT /config HTTP/1.1\r\nHost: x-admin.{ROOT}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        changed.len()
    )
    .into_bytes();
    raw.extend_from_slice(changed.as_bytes());
    let reply = node.exchange(&raw).unwrap();
    assert_eq!(reply.status, 200, "{}", reply.text());
    node.eventually("the new timeout is announced", || {
        node.get("x-admin", "/native/admin/status")
            .unwrap()
            .header("keep-alive")
            == Some("timeout=9")
    });
    // A shutdown is a row a service writes; the node is told and says so
    // in its status. (Stopping is the caller's: the test node goes on.)
    assert!(node.on_node(|node| node.shutdown.borrow().is_none()));
    let reply = node
        .exchange(&post(
            "x-admin",
            "/shutdown",
            "application/json",
            br#"{"restart":false,"force":false,"soft":false}"#,
        ))
        .unwrap();
    assert_eq!(reply.status, 200, "{}", reply.text());
    node.eventually("the node saw the request", || {
        node.on_node(|node| node.shutdown.borrow().is_some())
    });
    let status = node.get("x-admin", "/native/admin/status").unwrap();
    assert!(status.text().contains(r#""shutdown""#), "{}", status.text());
    // A node that is shutting down keeps no connection alive.
    assert!(status.header("keep-alive").is_none());
    assert_eq!(status.header("connection"), Some("close"));
}
