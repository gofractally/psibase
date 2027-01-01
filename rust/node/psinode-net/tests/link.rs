//! The peer link against scripted fake peers: no C++ node, no network
//! beyond unix sockets in a temporary directory and loopback TCP on a port
//! the system picks. Every test runs under its own time limit.
//!
//! The fake peer is the accepting side (what a C++ node is to an outgoing
//! connector). Where the test is about WebSocket framing it writes raw
//! bytes; elsewhere it is a tungstenite server.

use futures_util::{SinkExt, StreamExt};
use psinode_net::connection::CloseCode;
use psinode_net::connector::{build_request, PeerAddress};
use psinode_net::reconnect::ReconnectConfig;
use psinode_net::{
    decode_frame, BoxStream, ConnectError, ConnectorConfig, DisconnectReason, ExtendedBlockId,
    Frame, HelloRequest, InitMessage, LinkConfig, LinkError, Message, NetEvent, PeerEvent,
    PeerEvents, PeerManager, PeerManagerConfig, PeerUrl, RoutingBase, SendError, ServiceMessage,
    TlsConnector,
};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UnixListener, UnixStream};
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode as WsCloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Role};
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::WebSocketStream;

const LIMIT: Duration = Duration::from_secs(30);

/// Runs a test body under the time limit, on a runtime of its own.
fn run<F: Future<Output = ()>>(body: F) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        tokio::time::timeout(LIMIT, body)
            .await
            .expect("the test did not finish within its time limit");
    });
    runtime.shutdown_timeout(Duration::from_secs(2));
}

struct Fake {
    _dir: tempfile::TempDir,
    path: PathBuf,
    listener: UnixListener,
}

impl Fake {
    fn new() -> Fake {
        // A short path: a unix socket path is limited to about 100 bytes.
        let dir = tempfile::Builder::new()
            .prefix("psnet")
            .tempdir_in("/tmp")
            .unwrap();
        let path = dir.path().join("s");
        let listener = UnixListener::bind(&path).unwrap();
        Fake {
            _dir: dir,
            path,
            listener,
        }
    }

    fn url(&self) -> String {
        self.path.display().to_string()
    }

    /// Accepts a connection and reads the upgrade request; nothing is
    /// answered.
    async fn accept_request(&self) -> (String, UnixStream) {
        let (mut stream, _) = self.listener.accept().await.unwrap();
        let request = read_request(&mut stream).await;
        (request, stream)
    }

    /// Accepts, answers `101`: a raw stream on which WebSocket frames flow.
    async fn accept_raw(&self) -> (String, UnixStream) {
        let (request, mut stream) = self.accept_request().await;
        stream
            .write_all(switching_protocols(&request).as_bytes())
            .await
            .unwrap();
        (request, stream)
    }

    /// Accepts, answers `101`: a WebSocket server.
    async fn accept_ws(&self) -> (String, WebSocketStream<UnixStream>) {
        let (request, stream) = self.accept_raw().await;
        (
            request,
            WebSocketStream::from_raw_socket(stream, Role::Server, None).await,
        )
    }
}

async fn read_request<S: AsyncRead + Unpin>(stream: &mut S) -> String {
    let mut request = Vec::new();
    let mut byte = [0u8; 1];
    while !request.ends_with(b"\r\n\r\n") {
        let n = stream.read(&mut byte).await.unwrap();
        assert!(n == 1, "the client closed before finishing its request");
        request.push(byte[0]);
    }
    String::from_utf8(request).unwrap()
}

fn header<'a>(request: &'a str, name: &str) -> Option<&'a str> {
    request.split("\r\n").skip(1).find_map(|line| {
        let (n, v) = line.split_once(':')?;
        n.eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

fn switching_protocols(request: &str) -> String {
    let key = header(request, "Sec-WebSocket-Key").expect("no key in the request");
    format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        derive_accept_key(key.as_bytes())
    )
}

/// One frame as a client writes it (masked): opcode and payload.
async fn read_client_frame<S: AsyncRead + Unpin>(stream: &mut S) -> std::io::Result<(u8, Vec<u8>)> {
    let mut head = [0u8; 2];
    stream.read_exact(&mut head).await?;
    let opcode = head[0] & 0x0f;
    let masked = head[1] & 0x80 != 0;
    let mut len = (head[1] & 0x7f) as u64;
    if len == 126 {
        let mut b = [0u8; 2];
        stream.read_exact(&mut b).await?;
        len = u16::from_be_bytes(b) as u64;
    } else if len == 127 {
        let mut b = [0u8; 8];
        stream.read_exact(&mut b).await?;
        len = u64::from_be_bytes(b);
    }
    let mut mask = [0u8; 4];
    if masked {
        stream.read_exact(&mut mask).await?;
    }
    let mut payload = vec![0u8; len as usize];
    stream.read_exact(&mut payload).await?;
    for (i, b) in payload.iter_mut().enumerate() {
        *b ^= mask[i % 4];
    }
    Ok((opcode, payload))
}

/// Reads client frames until the close frame; its code.
async fn read_close_code<S: AsyncRead + Unpin>(stream: &mut S) -> Option<u16> {
    loop {
        match read_client_frame(stream).await {
            Ok((8, payload)) => {
                return (payload.len() >= 2).then(|| u16::from_be_bytes([payload[0], payload[1]]))
            }
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

/// An unmasked server frame.
fn server_frame(first: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![first];
    match payload.len() {
        n if n < 126 => frame.push(n as u8),
        n if n < 65536 => {
            frame.push(126);
            frame.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            frame.push(127);
            frame.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    frame.extend_from_slice(payload);
    frame
}

fn config(link: LinkConfig) -> PeerManagerConfig {
    PeerManagerConfig {
        connector: ConnectorConfig {
            node_id: 0x0102_0304_0506_0708,
            hosts: vec!["rs".to_string(), "psibase.localhost".to_string()],
            link,
            ..ConnectorConfig::default()
        },
        ..PeerManagerConfig::default()
    }
}

fn manager(link: LinkConfig) -> (PeerManager, PeerEvents) {
    PeerManager::new(config(link))
}

fn init() -> Vec<u8> {
    Message::Init(InitMessage {
        version: 2,
        proofs: true,
        compressed: true,
    })
    .encode()
}

fn hello(num: u32) -> Message {
    Message::Hello(HelloRequest {
        xid: ExtendedBlockId {
            _id: [num as u8; 32].into(),
            _num: num,
        },
        committed: true,
    })
}

async fn expect_connected(events: &mut PeerEvents) -> i32 {
    match events.recv().await {
        Some(PeerEvent::Connected { peer, .. }) => peer,
        other => panic!("expected Connected, got {:?}", other),
    }
}

async fn expect_disconnected(events: &mut PeerEvents) -> DisconnectReason {
    loop {
        match events.recv().await {
            Some(PeerEvent::Disconnected { reason, .. }) => return reason,
            Some(PeerEvent::Message { .. }) => {}
            other => panic!("expected Disconnected, got {:?}", other),
        }
    }
}

// ---------------------------------------------------------------------------
// The handshake
// ---------------------------------------------------------------------------

#[test]
fn the_request_is_the_one_a_cpp_node_writes() {
    run(async {
        let fake = Fake::new();
        let (peers, mut events) = manager(LinkConfig::default());
        peers
            .connector()
            .set_token(&fake.url(), Some("TOKEN".to_string()))
            .unwrap();
        let url = fake.url();
        let client = tokio::spawn({
            let peers = peers.clone();
            async move { peers.connect(&url).await }
        });
        let (request, mut ws) = fake.accept_ws().await;
        let key = header(&request, "Sec-WebSocket-Key").unwrap().to_string();
        // 16 random bytes in base64.
        assert_eq!(key.len(), 24);
        assert_eq!(
            request.as_bytes(),
            build_request("x-peers.psibase.localhost", Some("TOKEN"), &key)
        );
        assert_eq!(
            request,
            format!(
                "GET /p2p HTTP/1.1\r\nHost: x-peers.psibase.localhost\r\nAuthorization: Bearer TOKEN\r\n\
                 Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: {}\r\n\
                 Sec-WebSocket-Version: 13\r\n\r\n",
                key
            )
        );
        assert_eq!(client.await.unwrap(), Ok(0));
        assert_eq!(expect_connected(&mut events).await, 0);

        // The service handshake of x-peers::onP2P: the id, then the hosts,
        // as binary messages.
        let first = ws.next().await.unwrap().unwrap();
        let second = ws.next().await.unwrap().unwrap();
        assert!(first.is_binary() && second.is_binary());
        match decode_frame(&first.into_data()).unwrap() {
            Frame::Service(ServiceMessage::Id(id)) => {
                assert_eq!(id.nodeId, 0x0102_0304_0506_0708);
                assert_eq!(id.connectionId, 3);
            }
            other => panic!("{:?}", other),
        }
        match decode_frame(&second.into_data()).unwrap() {
            Frame::Service(ServiceMessage::Hostnames(hosts)) => {
                let hosts: Vec<_> = hosts.hosts.iter().map(|h| h.as_bytes().to_vec()).collect();
                assert_eq!(hosts, [b"rs".to_vec(), b"psibase.localhost".to_vec()]);
            }
            other => panic!("{:?}", other),
        }
        peers.shutdown(false).await;
    });
}

#[test]
fn a_refusal_is_reported_with_its_status() {
    run(async {
        let fake = Fake::new();
        let (peers, _events) = manager(LinkConfig::default());
        for (reply, check) in [
            (
                "HTTP/1.1 401 Unauthorized\r\nContent-Type: text/html\r\nContent-Length: 2\r\n\r\nno".to_string(),
                Box::new(|e: ConnectError| {
                    assert!(
                        matches!(&e, ConnectError::Rejected { status: 401, body, .. } if body == "no"),
                        "{:?}",
                        e
                    )
                }) as Box<dyn Fn(ConnectError)>,
            ),
            (
                "HTTP/1.1 426 Upgrade Required\r\nUpgrade: websocket\r\nContent-Length: 0\r\n\r\n".to_string(),
                Box::new(|e| assert!(matches!(e, ConnectError::Rejected { status: 426, .. }), "{:?}", e)),
            ),
            (
                // The accept key of some other request.
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n".to_string(),
                Box::new(|e| assert!(matches!(e, ConnectError::BadHandshake(_)), "{:?}", e)),
            ),
            (
                "this is not HTTP\r\n\r\n".to_string(),
                Box::new(|e| assert!(matches!(e, ConnectError::BadHandshake(_)), "{:?}", e)),
            ),
        ] {
            let url = fake.url();
            let client = tokio::spawn({
                let peers = peers.clone();
                async move { peers.connect(&url).await }
            });
            let (_, mut stream) = fake.accept_request().await;
            stream.write_all(reply.as_bytes()).await.unwrap();
            check(client.await.unwrap().unwrap_err());
            drop(stream);
        }
        // A reply that selects an extension nobody offered.
        let url = fake.url();
        let client = tokio::spawn({
            let peers = peers.clone();
            async move { peers.connect(&url).await }
        });
        let (request, mut stream) = fake.accept_request().await;
        let reply = switching_protocols(&request).replace(
            "\r\n\r\n",
            "\r\nSec-WebSocket-Extensions: permessage-deflate\r\n\r\n",
        );
        stream.write_all(reply.as_bytes()).await.unwrap();
        assert!(matches!(
            client.await.unwrap().unwrap_err(),
            ConnectError::BadHandshake(_)
        ));
        // The socket is gone.
        drop(stream);
        drop(fake);
        assert!(matches!(
            peers.connect("/tmp/psnet-no-such-socket").await,
            Err(ConnectError::Io(..))
        ));
        assert!(peers.connections().is_empty());
        peers.shutdown(false).await;
    });
}

#[test]
fn a_peer_that_never_answers_the_upgrade_times_out() {
    run(async {
        let fake = Fake::new();
        let mut cfg = config(LinkConfig::default());
        cfg.connector.handshake_timeout = Duration::from_millis(300);
        let (peers, _events) = PeerManager::new(cfg);
        let url = fake.url();
        let started = Instant::now();
        let client = tokio::spawn({
            let peers = peers.clone();
            async move { peers.connect(&url).await }
        });
        // Accepts, reads the request, says nothing.
        let (_request, _stream) = fake.accept_request().await;
        assert_eq!(
            client.await.unwrap(),
            Err(ConnectError::Timeout("handshake"))
        );
        assert!(started.elapsed() < Duration::from_secs(5));
        peers.shutdown(false).await;
    });
}

// ---------------------------------------------------------------------------
// Messages, identity, close
// ---------------------------------------------------------------------------

#[test]
fn messages_flow_in_order_and_a_local_close_is_clean() {
    run(async {
        let fake = Fake::new();
        let (peers, events) = manager(LinkConfig::default());
        let mut net = RoutingBase::new(peers.clone(), events);
        let url = fake.url();
        let server = tokio::spawn(async move {
            let (_, mut ws) = fake.accept_ws().await;
            let id = ServiceMessage::Id(psinode_net::IdMessage {
                nodeId: 99,
                connectionId: 5,
            });
            let hosts = ServiceMessage::Hostnames(psinode_net::HostnamesMessage {
                hosts: vec!["a".into(), "psibase.localhost".into()],
            });
            let check = ServiceMessage::CheckDuplicates(psinode_net::CheckDuplicatesMessage {});
            for frame in [id.encode(), hosts.encode(), init(), check.encode()] {
                ws.send(WsMessage::Binary(frame.into())).await.unwrap();
            }
            // A type with no handler, a service type nobody knows, an empty
            // message: none of them ends the connection.
            for frame in [vec![33u8, 1, 2, 3], vec![200u8, 1], vec![]] {
                ws.send(WsMessage::Binary(frame.into())).await.unwrap();
            }
            for n in 1..=50u32 {
                ws.send(WsMessage::Binary(hello(n).encode().into()))
                    .await
                    .unwrap();
            }
            // The kind of a message is not examined: a hello sent as text
            // (its bytes happen to be valid UTF-8) is a hello.
            let text = String::from_utf8(hello(51).encode()).unwrap();
            ws.send(WsMessage::Text(text.into())).await.unwrap();
            let mut received = Vec::new();
            let mut close = None;
            while let Some(message) = ws.next().await {
                match message {
                    Ok(WsMessage::Binary(data)) => received.push(data.to_vec()),
                    Ok(WsMessage::Close(frame)) => close = frame.map(|f| u16::from(f.code)),
                    Ok(_) => {}
                    Err(e) => panic!("{}", e),
                }
            }
            (received, close)
        });

        assert_eq!(peers.connect(&url).await, Ok(0));
        let peer = match net.next_event().await {
            Some(NetEvent::Connect { peer, info }) => {
                assert!(info.outgoing && info.local && !info.secure);
                assert_eq!(info.host, "x-peers.psibase.localhost");
                assert_eq!(info.socket, 3);
                peer
            }
            other => panic!("{:?}", other),
        };
        assert_eq!(peer, 0);
        let mut hellos = Vec::new();
        // The peer's first message, which says whether it has the proofs
        // sections of blocks, is handed up before anything else of it.
        match net.next_event().await {
            Some(NetEvent::Message {
                peer: from,
                message: Message::Init(init),
            }) => {
                assert_eq!(from, peer);
                assert_eq!(
                    init,
                    InitMessage {
                        version: 2,
                        proofs: true,
                        compressed: true
                    }
                );
            }
            other => panic!("{:?}", other),
        }
        while hellos.len() < 51 {
            match net.next_event().await {
                Some(NetEvent::Message {
                    peer: from,
                    message: Message::Hello(h),
                }) => {
                    assert_eq!(from, peer);
                    hellos.push(h.xid._num);
                }
                other => panic!("{:?}", other),
            }
        }
        // Every message, in order, the one sent as text included; the
        // ignored type and the service messages were not handed up.
        assert_eq!(hellos, (1..=51).collect::<Vec<u32>>());
        let info = peers.peer(peer).unwrap();
        assert_eq!(info.identity.node_id, Some(99));
        assert_eq!(info.identity.connection_id, Some(5));
        assert_eq!(
            info.identity.hosts,
            Some(vec!["a".to_string(), "psibase.localhost".to_string()])
        );
        assert!(info.identity.check_duplicates_received);
        assert_eq!(peers.connections().len(), 1);

        // Typed sends arrive in order, after the service handshake and the
        // init; what is queued before a close is written before it.
        for n in 1..=20 {
            net.async_send(peer, &hello(n)).unwrap();
        }
        net.send(peer, &hello(21)).await.unwrap();
        net.async_send(peer, &hello(22)).unwrap();
        assert!(peers.disconnect(peer, CloseCode::Normal));
        assert!(!peers.disconnect(peer, CloseCode::Normal));
        assert_eq!(
            net.async_send(peer, &hello(23)).err(),
            Some(SendError::UnknownPeer)
        );
        match net.next_event().await {
            Some(NetEvent::Disconnect { peer: 0, reason }) => assert_eq!(
                reason,
                DisconnectReason::LocalClose {
                    code: CloseCode::Normal,
                    clean: true
                }
            ),
            other => panic!("{:?}", other),
        }
        let (received, close) = server.await.unwrap();
        assert_eq!(close, Some(1000));
        let types: Vec<u8> = received.iter().map(|f| f[0]).collect();
        assert_eq!(types[..3], [64, 66, 1]);
        let sent: Vec<Vec<u8>> = (1..=22).map(|n| hello(n).encode()).collect();
        assert_eq!(received[3..], sent[..]);
        assert!(peers.connections().is_empty());
        peers.shutdown(false).await;
    });
}

#[test]
fn a_close_by_the_peer_is_reported_with_its_code() {
    run(async {
        let fake = Fake::new();
        let (peers, mut events) = manager(LinkConfig::default());
        let url = fake.url();
        let server = tokio::spawn(async move {
            let (_, mut ws) = fake.accept_ws().await;
            ws.send(WsMessage::Binary(init().into())).await.unwrap();
            ws.close(Some(CloseFrame {
                code: WsCloseCode::Away,
                reason: "bye".into(),
            }))
            .await
            .unwrap();
            // The client answers the close.
            let mut answered = false;
            while let Some(Ok(message)) = ws.next().await {
                answered |= message.is_close();
            }
            answered
        });
        peers.connect(&url).await.unwrap();
        assert_eq!(expect_connected(&mut events).await, 0);
        assert_eq!(
            expect_disconnected(&mut events).await,
            DisconnectReason::RemoteClose {
                code: Some(1001),
                reason: "bye".to_string()
            }
        );
        assert!(server.await.unwrap());
        assert!(peers.connections().is_empty());
        assert_eq!(
            peers.async_send(0, init()).err(),
            Some(SendError::UnknownPeer)
        );
        peers.shutdown(false).await;
    });
}

#[test]
fn an_abrupt_close_is_an_error_and_nothing_hangs() {
    run(async {
        let fake = Fake::new();
        let (peers, mut events) = manager(LinkConfig::default());
        let url = fake.url();
        let server = tokio::spawn(async move {
            let (_, mut stream) = fake.accept_raw().await;
            // (The client's service handshake first: a peer that vanishes
            // before that fails the connect instead.)
            for _ in 0..2 {
                read_client_frame(&mut stream).await.unwrap();
            }
            stream
                .write_all(&server_frame(0x82, &init()))
                .await
                .unwrap();
            // Half a frame, then gone.
            stream.write_all(&[0x82, 0x7e, 0x10]).await.unwrap();
            stream.flush().await.unwrap();
            drop(stream);
        });
        peers.connect(&url).await.unwrap();
        assert_eq!(expect_connected(&mut events).await, 0);
        assert_eq!(
            events.recv().await,
            Some(PeerEvent::Message {
                peer: 0,
                data: init()
            })
        );
        assert_eq!(
            expect_disconnected(&mut events).await,
            DisconnectReason::Error(LinkError::Abrupt)
        );
        server.await.unwrap();
        // A send to a peer that is gone is an error, not a hang.
        assert_eq!(peers.send(0, init()).await, Err(SendError::UnknownPeer));
        peers.shutdown(false).await;
    });
}

#[test]
fn a_peer_that_closes_while_this_side_writes_is_reported_by_its_close_frame() {
    run(async {
        // What a C++ node does with an oversize message: it stops reading,
        // sends a close frame and drops the connection while the rest of
        // the message is still being written to it.
        let fake = Fake::new();
        let (peers, mut events) = manager(LinkConfig::default());
        let url = fake.url();
        let server = tokio::spawn(async move {
            let (_, mut stream) = fake.accept_raw().await;
            for _ in 0..2 {
                read_client_frame(&mut stream).await.unwrap();
            }
            // The head of the big frame, no more.
            let mut head = [0u8; 14];
            stream.read_exact(&mut head).await.unwrap();
            stream
                .write_all(&server_frame(0x88, &1009u16.to_be_bytes()))
                .await
                .unwrap();
            stream.flush().await.unwrap();
            tokio::time::sleep(Duration::from_millis(100)).await;
            drop(stream);
        });
        peers.connect(&url).await.unwrap();
        expect_connected(&mut events).await;
        let sent = peers.send(0, vec![7u8; 32 * 1024 * 1024]).await;
        assert!(sent.is_err(), "{:?}", sent);
        assert_eq!(
            expect_disconnected(&mut events).await,
            DisconnectReason::RemoteClose {
                code: Some(1009),
                reason: String::new()
            }
        );
        server.await.unwrap();
        peers.shutdown(false).await;
    });
}

// ---------------------------------------------------------------------------
// Bad frames
// ---------------------------------------------------------------------------

#[test]
fn an_oversize_message_fails_the_link_with_1009() {
    run(async {
        // The real limit, from a frame header alone: 16 MiB + 1.
        let fake = Fake::new();
        let (peers, mut events) = manager(LinkConfig::default());
        let url = fake.url();
        let server = tokio::spawn(async move {
            let (_, mut stream) = fake.accept_raw().await;
            let mut head = vec![0x82u8, 127];
            head.extend_from_slice(&(16u64 * 1024 * 1024 + 1).to_be_bytes());
            stream.write_all(&head).await.unwrap();
            stream.write_all(&[34u8; 4096]).await.unwrap();
            read_close_code(&mut stream).await
        });
        peers.connect(&url).await.unwrap();
        expect_connected(&mut events).await;
        assert_eq!(
            expect_disconnected(&mut events).await,
            DisconnectReason::Error(LinkError::MessageTooBig)
        );
        assert_eq!(server.await.unwrap(), Some(1009));
        peers.shutdown(false).await;

        // The edge, with a small limit: a message of exactly the limit is
        // read, one byte more is not; the same for a message in fragments.
        let fake = Fake::new();
        let (peers, mut events) = manager(LinkConfig {
            max_message_size: 1000,
            ..LinkConfig::default()
        });
        let url = fake.url();
        let server = tokio::spawn(async move {
            let (_, mut stream) = fake.accept_raw().await;
            stream
                .write_all(&server_frame(0x82, &[1u8; 1000]))
                .await
                .unwrap();
            // Two fragments of 600: 1200 in all.
            stream
                .write_all(&server_frame(0x02, &[1u8; 600]))
                .await
                .unwrap();
            stream
                .write_all(&server_frame(0x80, &[1u8; 600]))
                .await
                .unwrap();
            read_close_code(&mut stream).await
        });
        peers.connect(&url).await.unwrap();
        expect_connected(&mut events).await;
        match events.recv().await {
            Some(PeerEvent::Message { data, .. }) => assert_eq!(data.len(), 1000),
            other => panic!("{:?}", other),
        }
        assert_eq!(
            expect_disconnected(&mut events).await,
            DisconnectReason::Error(LinkError::MessageTooBig)
        );
        assert_eq!(server.await.unwrap(), Some(1009));
        peers.shutdown(false).await;
    });
}

#[test]
fn a_malformed_frame_fails_the_link_with_1002() {
    run(async {
        for bad in [
            // A reserved opcode.
            vec![0x83u8, 0x01, 0x00],
            // A reserved bit, with no extension negotiated.
            vec![0xc2u8, 0x01, 0x00],
            // A masked frame from the accepting side.
            vec![0x82u8, 0x81, 1, 2, 3, 4, 0],
            // A continuation of nothing.
            vec![0x80u8, 0x01, 0x00],
            // A fragmented control frame.
            vec![0x09u8, 0x00],
        ] {
            let fake = Fake::new();
            let (peers, mut events) = manager(LinkConfig::default());
            let url = fake.url();
            let frame = bad.clone();
            let server = tokio::spawn(async move {
                let (_, mut stream) = fake.accept_raw().await;
                stream
                    .write_all(&server_frame(0x82, &init()))
                    .await
                    .unwrap();
                stream.write_all(&frame).await.unwrap();
                read_close_code(&mut stream).await
            });
            peers.connect(&url).await.unwrap();
            expect_connected(&mut events).await;
            match expect_disconnected(&mut events).await {
                DisconnectReason::Error(LinkError::Protocol(_)) => {}
                other => panic!("{:02x?}: {:?}", bad, other),
            }
            assert_eq!(server.await.unwrap(), Some(1002), "{:02x?}", bad);
            peers.shutdown(false).await;
        }
    });
}

#[test]
fn a_malformed_message_disconnects_as_the_cpp_node_does() {
    run(async {
        for (bad, disconnects) in [
            // A hello cut short: the body does not decode.
            (hello(1).encode()[..10].to_vec(), true),
            // A block message with junk for a body.
            (vec![34u8, 0xff, 0xff, 0xff, 0xff, 0xff], true),
            // Another protocol version.
            (
                Message::Init(InitMessage {
                    version: 0,
                    proofs: true,
                    compressed: true,
                })
                .encode(),
                true,
            ),
            // A type nobody handles: ignored.
            (vec![7u8, 1, 2, 3], false),
            // ProducerMessage belongs to direct routing: ignored by psinode.
            (vec![2u8, 1, 2, 3], false),
        ] {
            let fake = Fake::new();
            let (peers, events) = manager(LinkConfig::default());
            let mut net = RoutingBase::new(peers.clone(), events);
            let url = fake.url();
            let frame = bad.clone();
            let server = tokio::spawn(async move {
                let (_, mut ws) = fake.accept_ws().await;
                ws.send(WsMessage::Binary(frame.into())).await.unwrap();
                ws.send(WsMessage::Binary(hello(7).encode().into()))
                    .await
                    .unwrap();
                let mut close = None;
                while let Some(Ok(message)) = ws.next().await {
                    if let WsMessage::Close(frame) = message {
                        close = frame.map(|f| u16::from(f.code));
                    }
                }
                close
            });
            peers.connect(&url).await.unwrap();
            assert!(matches!(
                net.next_event().await,
                Some(NetEvent::Connect { .. })
            ));
            if disconnects {
                // The hello that followed is not delivered.
                assert_eq!(
                    net.next_event().await,
                    Some(NetEvent::Disconnect {
                        peer: 0,
                        reason: DisconnectReason::LocalClose {
                            code: CloseCode::Error,
                            clean: true
                        }
                    }),
                    "{:02x?}",
                    bad
                );
                // C++ `translate_close_code(error)`: policy error.
                assert_eq!(server.await.unwrap(), Some(1008));
            } else {
                assert_eq!(
                    net.next_event().await,
                    Some(NetEvent::Message {
                        peer: 0,
                        message: hello(7)
                    }),
                    "{:02x?}",
                    bad
                );
                peers.disconnect(0, CloseCode::Shutdown);
                assert_eq!(server.await.unwrap(), Some(1001));
            }
            peers.shutdown(false).await;
        }
    });
}

// ---------------------------------------------------------------------------
// Back-pressure
// ---------------------------------------------------------------------------

#[test]
fn a_slow_consumer_stops_the_reads() {
    run(async {
        const COUNT: usize = 300;
        const SIZE: usize = 128 * 1024;
        let fake = Fake::new();
        let (peers, mut events) = PeerManager::new(PeerManagerConfig {
            event_capacity: 2,
            ..config(LinkConfig::default())
        });
        let url = fake.url();
        let written = Arc::new(AtomicUsize::new(0));
        let server = tokio::spawn({
            let written = written.clone();
            async move {
                let (_, mut stream) = fake.accept_raw().await;
                for n in 0..COUNT {
                    let mut payload = vec![7u8; SIZE];
                    payload[1..5].copy_from_slice(&(n as u32).to_le_bytes());
                    stream
                        .write_all(&server_frame(0x82, &payload))
                        .await
                        .unwrap();
                    written.fetch_add(1, Ordering::SeqCst);
                }
                read_close_code(&mut stream).await
            }
        });
        peers.connect(&url).await.unwrap();
        expect_connected(&mut events).await;
        // Nobody takes events: the peer's writes must stall long before all
        // 38 MiB are through (a queue of 2, one in hand, socket buffers).
        let mut last = usize::MAX;
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let now = written.load(Ordering::SeqCst);
            if now == last {
                break;
            }
            last = now;
        }
        let stalled_at = written.load(Ordering::SeqCst);
        assert!(
            stalled_at < COUNT / 2,
            "the peer wrote {} of {} unread",
            stalled_at,
            COUNT
        );
        // Taking them lets the rest through, in order.
        for n in 0..COUNT {
            match events.recv().await {
                Some(PeerEvent::Message { data, .. }) => {
                    assert_eq!(data.len(), SIZE);
                    assert_eq!(u32::from_le_bytes(data[1..5].try_into().unwrap()), n as u32);
                }
                other => panic!("{:?}", other),
            }
        }
        peers.disconnect(0, CloseCode::Normal);
        assert_eq!(server.await.unwrap(), Some(1000));
        peers.shutdown(false).await;
    });
}

#[test]
fn a_peer_that_does_not_read_fills_the_outbox_and_times_out() {
    run(async {
        let fake = Fake::new();
        let (peers, mut events) = manager(LinkConfig {
            outbox_capacity: 4,
            write_timeout: Some(Duration::from_millis(500)),
            ..LinkConfig::default()
        });
        let url = fake.url();
        let server = tokio::spawn(async move {
            let (_, stream) = fake.accept_raw().await;
            // Holds the connection and never reads.
            tokio::time::sleep(Duration::from_secs(20)).await;
            drop(stream);
        });
        peers.connect(&url).await.unwrap();
        expect_connected(&mut events).await;
        let big = vec![34u8; 1024 * 1024];
        let mut tickets = Vec::new();
        let mut full = false;
        for _ in 0..64 {
            match peers.async_send(0, big.clone()) {
                Ok(ticket) => tickets.push(ticket),
                Err(SendError::Full) => {
                    full = true;
                    break;
                }
                Err(e) => panic!("{}", e),
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(full, "64 MiB were queued for a peer that reads nothing");
        // The waiting form waits; it does not fail and it does not hang
        // past the write timeout.
        let waited =
            tokio::time::timeout(Duration::from_secs(10), peers.send(0, big.clone())).await;
        assert!(
            matches!(
                waited,
                Ok(Err(SendError::Closed
                    | SendError::Link(_)
                    | SendError::UnknownPeer))
            ),
            "{:?}",
            waited
        );
        assert_eq!(
            expect_disconnected(&mut events).await,
            DisconnectReason::Error(LinkError::WriteTimeout)
        );
        // Every queued write has an answer.
        let mut failed = 0;
        for ticket in tickets {
            if ticket.written().await.is_err() {
                failed += 1;
            }
        }
        assert!(failed >= 4, "{} writes failed", failed);
        server.abort();
        peers.shutdown(false).await;
    });
}

#[test]
fn closing_a_peer_that_does_not_read_ends_at_the_close_deadline() {
    run(async {
        let fake = Fake::new();
        let (peers, mut events) = manager(LinkConfig {
            outbox_capacity: 4,
            close_timeout: Duration::from_millis(400),
            ..LinkConfig::default()
        });
        let url = fake.url();
        let server = tokio::spawn(async move {
            let (_, stream) = fake.accept_raw().await;
            tokio::time::sleep(Duration::from_secs(20)).await;
            drop(stream);
        });
        peers.connect(&url).await.unwrap();
        expect_connected(&mut events).await;
        // No write timeout (the C++ has none): the writer is stuck.
        while peers.async_send(0, vec![34u8; 1024 * 1024]).is_ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let started = Instant::now();
        assert!(peers.disconnect(0, CloseCode::Shutdown));
        assert_eq!(
            expect_disconnected(&mut events).await,
            DisconnectReason::LocalClose {
                code: CloseCode::Shutdown,
                clean: false
            }
        );
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
        server.abort();
        peers.shutdown(false).await;
    });
}

// ---------------------------------------------------------------------------
// A peer that says nothing
// ---------------------------------------------------------------------------

#[test]
fn a_silent_peer_is_kept_by_default_and_dropped_with_an_idle_timeout() {
    run(async {
        // The C++ behaviour: no timer; the link stays.
        let fake = Fake::new();
        let (peers, mut events) = manager(LinkConfig::default());
        let url = fake.url();
        let server = tokio::spawn(async move {
            let (_, mut stream) = fake.accept_raw().await;
            read_close_code(&mut stream).await
        });
        peers.connect(&url).await.unwrap();
        expect_connected(&mut events).await;
        assert!(
            tokio::time::timeout(Duration::from_millis(700), events.recv())
                .await
                .is_err(),
            "a silent peer was dropped without a timeout configured"
        );
        assert_eq!(peers.connections().len(), 1);
        // The close is sent; the peer never answers it; the deadline ends it.
        let started = Instant::now();
        peers.shutdown(false).await;
        assert!(started.elapsed() < Duration::from_secs(8));
        assert_eq!(server.await.unwrap(), Some(1001));

        // With pings and an idle timeout: a peer that answers pings stays,
        // one that answers nothing is dropped.
        let link = LinkConfig {
            ping_interval: Some(Duration::from_millis(100)),
            idle_timeout: Some(Duration::from_millis(500)),
            close_timeout: Duration::from_millis(500),
            ..LinkConfig::default()
        };
        let fake = Fake::new();
        let (peers, mut events) = manager(link.clone());
        let url = fake.url();
        let server = tokio::spawn(async move {
            // A WebSocket server that reads: tungstenite answers the pings.
            let (_, mut ws) = fake.accept_ws().await;
            let mut pings = 0;
            while let Some(Ok(message)) = ws.next().await {
                if message.is_ping() {
                    pings += 1;
                }
            }
            pings
        });
        peers.connect(&url).await.unwrap();
        expect_connected(&mut events).await;
        assert!(
            tokio::time::timeout(Duration::from_millis(1500), events.recv())
                .await
                .is_err()
        );
        peers.disconnect(0, CloseCode::Normal);
        assert_eq!(
            expect_disconnected(&mut events).await,
            DisconnectReason::LocalClose {
                code: CloseCode::Normal,
                clean: true
            }
        );
        assert!(server.await.unwrap() >= 5);
        peers.shutdown(false).await;

        let fake = Fake::new();
        let (peers, mut events) = manager(link);
        let url = fake.url();
        let server = tokio::spawn(async move {
            let (_, stream) = fake.accept_raw().await;
            tokio::time::sleep(Duration::from_secs(20)).await;
            drop(stream);
        });
        let started = Instant::now();
        peers.connect(&url).await.unwrap();
        expect_connected(&mut events).await;
        assert_eq!(
            expect_disconnected(&mut events).await,
            DisconnectReason::Error(LinkError::IdleTimeout)
        );
        assert!(started.elapsed() < Duration::from_secs(5));
        server.abort();
        peers.shutdown(false).await;
    });
}

// ---------------------------------------------------------------------------
// The manager
// ---------------------------------------------------------------------------

#[test]
fn peers_are_numbered_from_zero_and_shutdown_closes_them_all() {
    run(async {
        let fake = Fake::new();
        let (peers, mut events) = manager(LinkConfig::default());
        let url = fake.url();
        let server = tokio::spawn(async move {
            let mut closes = Vec::new();
            let mut sockets = Vec::new();
            for _ in 0..3 {
                sockets.push(fake.accept_ws().await.1);
            }
            for mut ws in sockets {
                let mut ids = Vec::new();
                let mut close = None;
                while let Some(Ok(message)) = ws.next().await {
                    match message {
                        WsMessage::Binary(data) => {
                            if let Ok(Frame::Service(ServiceMessage::Id(id))) = decode_frame(&data)
                            {
                                ids.push(id.connectionId);
                            }
                        }
                        WsMessage::Close(frame) => close = frame.map(|f| u16::from(f.code)),
                        _ => {}
                    }
                }
                closes.push((ids, close));
            }
            closes
        });
        for expected in 0..3 {
            assert_eq!(peers.connect(&url).await, Ok(expected));
            assert_eq!(expect_connected(&mut events).await, expected);
        }
        assert_eq!(
            peers.connections().iter().map(|p| p.id).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert_eq!(
            peers.async_send(3, init()).err(),
            Some(SendError::UnknownPeer)
        );
        // A restart: 1012 (C++ `close_code::restart`).
        let drain = tokio::spawn(async move {
            let mut reasons = Vec::new();
            while reasons.len() < 3 {
                if let Some(PeerEvent::Disconnected { peer, reason }) = events.recv().await {
                    reasons.push((peer, reason));
                }
            }
            reasons
        });
        peers.shutdown(true).await;
        let mut reasons = drain.await.unwrap();
        reasons.sort_by_key(|r| r.0);
        for (n, (peer, reason)) in reasons.into_iter().enumerate() {
            assert_eq!(peer, n as i32);
            assert_eq!(
                reason,
                DisconnectReason::LocalClose {
                    code: CloseCode::Restart,
                    clean: true
                }
            );
        }
        // Each connection announced its own socket number and was closed.
        assert_eq!(
            server.await.unwrap(),
            [
                (vec![3], Some(1012)),
                (vec![4], Some(1012)),
                (vec![5], Some(1012))
            ]
        );
        assert!(peers.connections().is_empty());
        assert_eq!(peers.connect(&url).await, Err(ConnectError::Shutdown));
        assert_eq!(peers.add_url(&url), Err(ConnectError::Shutdown));
    });
}

#[test]
fn a_configured_peer_is_reconnected_with_the_cpp_timing() {
    run(async {
        let fake = Fake::new();
        let (peers, mut events) = PeerManager::new(PeerManagerConfig {
            reconnect: ReconnectConfig {
                base: Duration::from_millis(300),
                delta: Duration::from_millis(300),
                max: Duration::from_millis(700),
            },
            ..config(LinkConfig::default())
        });
        let url = fake.url();
        let server = tokio::spawn(async move {
            let started = Instant::now();
            let mut times = Vec::new();
            // Three attempts refused at once.
            for _ in 0..3 {
                let (_, mut stream) = fake.accept_request().await;
                times.push(started.elapsed());
                stream
                    .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
                    .await
                    .unwrap();
            }
            // Then one that is accepted and lasts longer than the retry
            // window, and is dropped: the next attempt comes at once.
            let (_, ws) = fake.accept_ws().await;
            times.push(started.elapsed());
            tokio::time::sleep(Duration::from_millis(900)).await;
            let dropped = started.elapsed();
            drop(ws);
            let (_, ws) = fake.accept_ws().await;
            times.push(started.elapsed());
            (times, dropped, ws)
        });
        peers.add_url(&url).unwrap();
        // Adding it again changes nothing.
        peers.add_url(&url).unwrap();
        assert_eq!(expect_connected(&mut events).await, 0);
        assert!(matches!(
            expect_disconnected(&mut events).await,
            DisconnectReason::Error(LinkError::Abrupt)
        ));
        assert_eq!(expect_connected(&mut events).await, 1);
        let (times, dropped, _ws) = server.await.unwrap();
        let ms: Vec<u128> = times.iter().map(|t| t.as_millis()).collect();
        // Attempts at 0, +300 (base), +600 more (base + delta), then +700
        // more (capped): 0, 300, 900, 1600; the reconnect after the drop is
        // immediate.
        let near =
            |actual: u128, expected: u128| actual + 50 >= expected && actual < expected + 250;
        assert!(ms[0] < 250, "{:?}", ms);
        assert!(near(ms[1], 300), "{:?}", ms);
        assert!(near(ms[2], 900), "{:?}", ms);
        assert!(near(ms[3], 1600), "{:?}", ms);
        assert!(ms[4] < dropped.as_millis() + 250, "{:?} {:?}", ms, dropped);
        assert!(peers.remove_url(&url));
        assert!(!peers.remove_url(&url));
        peers.shutdown(false).await;
    });
}

// ---------------------------------------------------------------------------
// TCP and the TLS plug
// ---------------------------------------------------------------------------

async fn tcp_server(listener: TcpListener) -> (String, Option<u16>) {
    let (mut stream, _) = listener.accept().await.unwrap();
    let request = read_request(&mut stream).await;
    stream
        .write_all(switching_protocols(&request).as_bytes())
        .await
        .unwrap();
    stream
        .write_all(&server_frame(0x82, &init()))
        .await
        .unwrap();
    let close = read_close_code(&mut stream).await;
    // Answer the close so that it is clean.
    let _ = stream
        .write_all(&server_frame(0x88, &1000u16.to_be_bytes()))
        .await;
    (request, close)
}

#[test]
fn a_tcp_peer_gets_the_host_of_its_url() {
    run(async {
        // The port is the system's choice.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(tcp_server(listener));
        let (peers, mut events) = manager(LinkConfig::default());
        // `host:port` is `http://host:port` (XPeers::connect).
        let url = format!("psibase.localhost:{}", port);
        assert_eq!(peers.connect(&url).await, Ok(0));
        match events.recv().await {
            Some(PeerEvent::Connected { info, .. }) => {
                assert_eq!(info.url, format!("http://psibase.localhost:{}", port));
                assert_eq!(info.host, format!("x-peers.psibase.localhost:{}", port));
                assert!(!info.local && !info.secure && info.outgoing);
                assert_eq!(info.endpoint, format!("127.0.0.1:{}", port));
            }
            other => panic!("{:?}", other),
        }
        assert_eq!(
            events.recv().await,
            Some(PeerEvent::Message {
                peer: 0,
                data: init()
            })
        );
        peers.disconnect(0, CloseCode::Normal);
        assert_eq!(
            expect_disconnected(&mut events).await,
            DisconnectReason::LocalClose {
                code: CloseCode::Normal,
                clean: true
            }
        );
        let (request, close) = server.await.unwrap();
        assert!(request.starts_with(&format!(
            "GET /p2p HTTP/1.1\r\nHost: x-peers.psibase.localhost:{}\r\nConnection: Upgrade\r\n",
            port
        )));
        assert_eq!(close, Some(1000));
        peers.shutdown(false).await;
    });
}

/// A stand-in for TLS: it passes the bytes through and records the name it
/// was asked to verify. It shows where a real implementation plugs in.
struct RecordingTls(Mutex<Vec<String>>);

impl TlsConnector for RecordingTls {
    fn connect<'a>(
        &'a self,
        server_name: &'a str,
        stream: TcpStream,
    ) -> Pin<Box<dyn Future<Output = std::io::Result<BoxStream>> + Send + 'a>> {
        self.0.lock().unwrap().push(server_name.to_string());
        Box::pin(async move { Ok(Box::new(stream) as BoxStream) })
    }
}

#[test]
fn an_https_peer_goes_through_the_tls_connector() {
    run(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let url = format!("https://localhost:{}/", port);

        // Without a connector: an error, and no connection attempt left open.
        let (peers, _events) = manager(LinkConfig::default());
        assert!(matches!(
            peers.connect(&url).await,
            Err(ConnectError::Tls(_))
        ));
        peers.shutdown(false).await;
        let (stale, _) = listener.accept().await.unwrap();
        drop(stale);

        let tls = Arc::new(RecordingTls(Mutex::new(Vec::new())));
        let mut cfg = config(LinkConfig::default());
        cfg.connector.tls = Some(tls.clone());
        let (peers, mut events) = PeerManager::new(cfg);
        let server = tokio::spawn(tcp_server(listener));
        assert_eq!(peers.connect(&url).await, Ok(0));
        match events.recv().await {
            Some(PeerEvent::Connected { info, .. }) => {
                assert!(info.secure && !info.local);
                assert_eq!(info.host, format!("x-peers.localhost:{}", port));
            }
            other => panic!("{:?}", other),
        }
        // SNI as the C++ node sets it: the request host without the port.
        assert_eq!(*tls.0.lock().unwrap(), ["x-peers.localhost"]);
        peers.shutdown(false).await;
        let (_, close) = server.await.unwrap();
        assert_eq!(close, Some(1001));
    });
}

#[test]
fn peer_urls_are_read_as_x_peers_reads_them() {
    let tcp = |domain: &str, port: u16, secure: bool| PeerAddress::Tcp {
        domain: domain.to_string(),
        port,
        secure,
    };
    for (text, url, address, host) in [
        (
            "example.com:8080",
            "http://example.com:8080",
            tcp("example.com", 8080, false),
            "x-peers.example.com:8080",
        ),
        (
            "example.com",
            "http://example.com",
            tcp("example.com", 80, false),
            "x-peers.example.com",
        ),
        (
            "http://example.com/",
            "http://example.com/",
            tcp("example.com", 80, false),
            "x-peers.example.com",
        ),
        (
            "https://example.com/",
            "https://example.com/",
            tcp("example.com", 443, true),
            "x-peers.example.com",
        ),
        (
            "https://user@example.com:8443/x",
            "https://user@example.com:8443/x",
            tcp("example.com", 8443, true),
            "x-peers.example.com:8443",
        ),
        (
            "http://[::1]:8080/",
            "http://[::1]:8080/",
            tcp("[::1]", 8080, false),
            "x-peers.[::1]:8080",
        ),
        (
            "http://[::1]/",
            "http://[::1]/",
            tcp("[::1]", 80, false),
            "x-peers.[::1]",
        ),
        (
            "/tmp/node/socket",
            "/tmp/node/socket",
            PeerAddress::Unix("/tmp/node/socket".into()),
            "x-peers.psibase.localhost",
        ),
        (
            "./socket",
            "./socket",
            PeerAddress::Unix("./socket".into()),
            "x-peers.psibase.localhost",
        ),
        // Not as the C++ node: it would take this for a socket path.
        (
            "wss://example.com/",
            "wss://example.com/",
            tcp("example.com", 443, true),
            "x-peers.example.com",
        ),
    ] {
        let parsed = PeerUrl::parse(text).unwrap();
        assert_eq!(parsed.url, url, "{}", text);
        assert_eq!(parsed.address, address, "{}", text);
        assert_eq!(parsed.request_host, host, "{}", text);
    }
    assert!(matches!(
        PeerUrl::parse("http:///x"),
        Err(ConnectError::InvalidUrl(_))
    ));
    assert!(matches!(
        PeerUrl::parse("http://host:port/"),
        Err(ConnectError::InvalidUrl(_))
    ));
}
