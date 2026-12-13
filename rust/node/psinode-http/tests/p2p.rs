//! Peer connections through the services (plan T20): `x-peers` on one
//! node dials `x-peers` on another (`POST /connect` → `x-http::websocket`
//! → the native `socketOpen`), both rewrite their socket's row to
//! `P2PSocketInfo`, and each node's peer manager is handed its end of the
//! WebSocket. The peer manager here is the test's (`support::peer_manager`):
//! it writes `InitMessage`, records what it reads, and answers a message
//! of type 62 with one of type 61.
//!
//! Without the packages of the node-local services the tests print
//! SKIPPED; under `PSINODE_REQUIRE=1` they fail.

mod support;
use support::{post, Setup, TestNode, CONNECTIONS, ROOT};

fn peers(node: &TestNode) -> serde_json::Value {
    let reply = node.get("x-peers", "/peers").unwrap();
    assert_eq!(reply.status, 200, "{}", reply.text());
    serde_json::from_slice(&reply.body).unwrap()
}

fn log(node: &TestNode) -> Vec<String> {
    node.p2p.lock().unwrap().clone()
}

fn p2p_node(name: &str) -> Option<TestNode> {
    TestNode::start(
        name,
        Setup {
            p2p: true,
            ..Setup::default()
        },
    )
}

#[test]
fn a_connection_x_peers_opens_is_handed_to_both_peer_managers() {
    let (Some(a), Some(b)) = (p2p_node("p2p-a"), p2p_node("p2p-b")) else {
        return;
    };
    let baseline = (a.sockets(), b.sockets());
    assert_eq!(peers(&a), serde_json::json!([]));

    // a dials b.
    let url = b.sock.to_str().unwrap().to_string();
    let body = format!(r#"{{"url":"{url}"}}"#);
    let reply = a
        .exchange(&post(
            "x-peers",
            "/connect",
            "application/json",
            body.as_bytes(),
        ))
        .unwrap();
    assert_eq!(reply.status, 200, "{}", reply.text());
    let answer: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    let id = answer["id"].as_i64().unwrap();
    // The C++ node's answer: the socket and the address it connected to.
    assert_eq!(answer["endpoint"], serde_json::json!(url));

    // Both peer managers were given the connection, and each read the
    // other's InitMessage: the frame below 64 went to the manager, the
    // frames x-peers sends (IdMessage 64, HostnamesMessage 66) did not.
    for node in [&a, &b] {
        node.eventually(
            "the peer manager has the connection and the peer's InitMessage",
            || {
                let log = log(node);
                log.iter().any(|l| l.starts_with("connect "))
                    && log.iter().any(|l| l.ends_with(" 0100000000"))
            },
        );
        assert!(
            log(node)
                .iter()
                .all(|l| !l.starts_with("message ") || l.ends_with(" 0100000000")),
            "{:?}",
            log(node)
        );
    }
    // x-peers on both ends knows the other: ids and hosts were exchanged
    // over the same socket.
    a.eventually("x-peers of both nodes lists the connection", || {
        let (pa, pb) = (peers(&a), peers(&b));
        pa.as_array().is_some_and(|l| {
            l.len() == 1 && l[0]["nodeId"] != "0" && l[0]["hosts"] == serde_json::json!([ROOT])
        }) && pb.as_array().is_some_and(|l| {
            l.len() == 1 && l[0]["nodeId"] != "0" && l[0]["hosts"] == serde_json::json!([ROOT])
        })
    });
    let (pa, pb) = (peers(&a), peers(&b));
    assert_eq!(pa[0]["socket"], serde_json::json!(id));
    assert_eq!(pa[0]["urls"], serde_json::json!([url]));
    assert_eq!(
        (&pa[0]["outgoing"], &pa[0]["local"]),
        (&serde_json::json!(true), &serde_json::json!(true))
    );
    assert_eq!(
        (&pb[0]["outgoing"], &pb[0]["local"]),
        (&serde_json::json!(false), &serde_json::json!(false))
    );
    assert_eq!(pa[0]["peerSocket"], pb[0]["socket"]);
    assert_eq!(pb[0]["peerSocket"], pa[0]["socket"]);
    // The socket's row says what it is now.
    let info = a.on_node(move |node| {
        let row = node
            .system
            .shared_database
            .kv_get_subjective(
                &node.writer,
                psibase::SocketRow::DB,
                &psio::to_key(&psibase::socket_key(id as i32)),
            )
            .unwrap()
            .unwrap();
        psio::from_pssz::<psibase::SocketRow>(&row).unwrap().info
    });
    assert!(
        matches!(info, psibase::SocketInfo::P2PSocketInfo(_)),
        "{info:?}"
    );

    // A peer message from a's manager reaches b's, whose answer comes
    // back; the write's completion is reported.
    a.on_node(|_| {
        CONNECTIONS.with(|c| c.borrow()[0].async_write(vec![62, 1, 2, 3], None));
    });
    b.eventually(
        "b's manager read the message and its answer was written",
        || {
            let log = log(&b);
            log.iter().any(|l| l.ends_with(" 3e010203"))
                && log
                    .iter()
                    .any(|l| l.starts_with("written ") && l.ends_with(" true"))
        },
    );
    a.eventually("a's manager read the answer", || {
        log(&a).iter().any(|l| l.ends_with(" 3d010203"))
    });
    // Many in a row arrive in order (one read at a time).
    a.on_node(|_| {
        CONNECTIONS.with(|c| {
            for i in 0..200u8 {
                c.borrow()[0].async_write(vec![60, i], None);
            }
        });
    });
    b.eventually("200 messages arrived", || {
        log(&b).iter().filter(|l| l.contains(" 3c")).count() == 200
    });
    let got: Vec<String> = log(&b).into_iter().filter(|l| l.contains(" 3c")).collect();
    for (i, line) in got.iter().enumerate() {
        assert!(line.ends_with(&format!(" 3c{i:02x}")), "{i}: {line}");
    }

    // POST /disconnect: both managers' reads end, x-peers forgets the
    // peer on both nodes, and no socket is left.
    let body = format!(r#"{{"id":{id}}}"#);
    let reply = a
        .exchange(&post(
            "x-peers",
            "/disconnect",
            "application/json",
            body.as_bytes(),
        ))
        .unwrap();
    assert_eq!(reply.status, 200, "{}", reply.text());
    for node in [&a, &b] {
        node.eventually("the manager's read ended", || {
            log(node).iter().any(|l| l.starts_with("end "))
        });
        node.eventually("x-peers lists no peer", || {
            peers(node) == serde_json::json!([])
        });
    }
    a.on_node(|_| CONNECTIONS.with(|c| c.borrow_mut().clear()));
    b.on_node(|_| CONNECTIONS.with(|c| c.borrow_mut().clear()));
    a.eventually("a's sockets are back at the baseline", || {
        a.sockets() == baseline.0
    });
    b.eventually("b's sockets are back at the baseline", || {
        b.sockets() == baseline.1
    });
    // A write after the end is reported as not done.
    assert_eq!(log(&a).iter().filter(|l| l.starts_with("end ")).count(), 1);
}

/// Two nodes that each write a message far larger than the connection's
/// buffers to the other at the same moment (two producers that both
/// forward the boot block to each other): each must read while it
/// writes. A connection that only reads between two writes stops for
/// good here, both ends waiting for the other to read.
#[test]
fn two_nodes_that_write_a_large_message_to_each_other_at_once_both_get_it() {
    let (Some(a), Some(b)) = (p2p_node("p2p-big-a"), p2p_node("p2p-big-b")) else {
        return;
    };
    let url = b.sock.to_str().unwrap().to_string();
    let body = format!(r#"{{"url":"{url}"}}"#);
    let reply = a
        .exchange(&post(
            "x-peers",
            "/connect",
            "application/json",
            body.as_bytes(),
        ))
        .unwrap();
    assert_eq!(reply.status, 200, "{}", reply.text());
    for node in [&a, &b] {
        node.eventually(
            "the peer manager has the connection and the peer's InitMessage",
            || {
                let log = log(node);
                log.iter().any(|l| l.starts_with("connect "))
                    && log.iter().any(|l| l.ends_with(" 0100000000"))
            },
        );
    }
    const SIZE: usize = 12 * 1024 * 1024;
    for node in [&a, &b] {
        node.on_node(|_| {
            CONNECTIONS.with(|c| {
                let c = c.borrow();
                // Two large ones and a small one behind them.
                c[0].async_write(vec![60; SIZE], None);
                c[0].async_write(vec![59; SIZE], None);
                c[0].async_write(vec![58, 7], None);
            });
        });
    }
    for node in [&a, &b] {
        node.eventually(
            "both large messages and the one behind them arrived, in order",
            || {
                let got: Vec<String> = log(node)
                    .into_iter()
                    .filter(|l| l.contains(" large ") || l.ends_with(" 3a07"))
                    .map(|l| {
                        l.split_once(' ')
                            .unwrap()
                            .1
                            .split_once(' ')
                            .unwrap()
                            .1
                            .to_string()
                    })
                    .collect();
                got == [
                    format!("large {SIZE} 3c"),
                    format!("large {SIZE} 3b"),
                    "3a07".to_string(),
                ]
            },
        );
    }
    // The connection still works in both directions afterwards.
    a.on_node(|_| CONNECTIONS.with(|c| c.borrow()[0].async_write(vec![62, 9], None)));
    a.eventually("a's manager read b's answer", || {
        log(&a).iter().any(|l| l.ends_with(" 3d09"))
    });
    a.on_node(|_| CONNECTIONS.with(|c| c.borrow_mut().clear()));
    b.on_node(|_| CONNECTIONS.with(|c| c.borrow_mut().clear()));
}

#[test]
fn a_dial_that_fails_is_reported_and_leaves_nothing() {
    let Some(a) = p2p_node("p2p-fail") else {
        return;
    };
    let baseline = a.sockets();
    let nobody = a.dir.path().join("nobody");
    let body = format!(r#"{{"url":"{}"}}"#, nobody.display());
    let reply = a
        .exchange(&post(
            "x-peers",
            "/connect",
            "application/json",
            body.as_bytes(),
        ))
        .unwrap();
    // The C++ node's answer.
    assert_eq!(
        (reply.status, reply.text().as_str()),
        (400, "Could not open p2p connection")
    );
    a.eventually("no socket is left", || a.sockets() == baseline);
    assert_eq!(peers(&a), serde_json::json!([]));
    assert!(log(&a).is_empty());
    // A server that answers the handshake with something else.
    let listener = std::os::unix::net::UnixListener::bind(&nobody).unwrap();
    let server = std::thread::spawn(move || {
        use std::io::{Read, Write};
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).unwrap();
        let request = String::from_utf8_lossy(&buf[..n]).into_owned();
        stream
            .write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Type: text/html\r\nContent-Length: 2\r\n\r\nno",
            )
            .unwrap();
        request
    });
    let reply = a
        .exchange(&post(
            "x-peers",
            "/connect",
            "application/json",
            body.as_bytes(),
        ))
        .unwrap();
    assert_eq!(
        (reply.status, reply.text().as_str()),
        (400, "Could not open p2p connection")
    );
    // The request is the one a C++ node writes.
    let request = server.join().unwrap();
    assert!(
        request.starts_with("GET /p2p HTTP/1.1\r\nHost: x-peers.psibase.localhost\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: "),
        "{request}"
    );
    assert!(
        request.ends_with("\r\nSec-WebSocket-Version: 13\r\n\r\n"),
        "{request}"
    );
    a.eventually("no socket is left", || a.sockets() == baseline);
    assert!(log(&a).is_empty());
}
