//! The peer link against a live C++ `psinodec`. Ignored by default: they
//! need a node, which `live/p2p_live.py` boots from an existing build and
//! stops again. Run them through that script (see `NOTES.md`), or by hand:
//!
//! ```sh
//! PSINODE_P2P_LIVE_URL=/path/to/node/socket \
//!   cargo test -p psinode-net --test live -- --ignored --nocapture follows
//! ```
//!
//! Environment:
//!
//! * `PSINODE_P2P_LIVE_URL`: the peer URL (a unix socket path, or
//!   `http://host:port`). Required.
//! * `PSINODE_P2P_LIVE_SECONDS`: how long to stay connected (default 65).
//! * `PSINODE_P2P_LIVE_OUT`: a file for the transcript (what was sent and
//!   received, every block number and id), which the script compares with
//!   the node's log.
//!
//! The link itself has no chain: the tests play the part of a node with an
//! empty database, which says `HelloRequest{id: 0, num: 1}` and is then
//! sent every block from 2 on (plan 4.6), as `BlockMessage` or, since its
//! `InitMessage` asks for compressed blocks, as `BlockPartsMessage`. There are no block requests in
//! the protocol.

use psibase::block_id;
use psinode_net::connection::CloseCode;
use psinode_net::{
    checksum_to_string, ConnectorConfig, DisconnectReason, ExtendedBlockId, HelloRequest,
    LinkConfig, Message, NetEvent, PeerEvent, PeerManager, PeerManagerConfig, RoutingBase,
};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

fn url() -> String {
    std::env::var("PSINODE_P2P_LIVE_URL")
        .expect("PSINODE_P2P_LIVE_URL names the node: a unix socket path or http://host:port")
}

fn seconds() -> u64 {
    std::env::var("PSINODE_P2P_LIVE_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(65)
}

fn write_out(text: &str) {
    if let Ok(path) = std::env::var("PSINODE_P2P_LIVE_OUT") {
        std::fs::write(path, text).unwrap();
    }
    println!("{}", text);
}

fn config() -> PeerManagerConfig {
    PeerManagerConfig {
        connector: ConnectorConfig {
            hosts: vec!["rs".to_string(), "psibase.localhost".to_string()],
            ..ConnectorConfig::default()
        },
        ..PeerManagerConfig::default()
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

/// What a node with no chain says first (`blocknet::connect`): its head is
/// the initial `BlockHeaderState`, block 1 with a zero id, and that is
/// committed.
fn empty_chain_hello() -> Message {
    Message::Hello(HelloRequest {
        xid: ExtendedBlockId {
            _id: [0u8; 32].into(),
            _num: 1,
        },
        committed: true,
    })
}

/// Connects as a peer with an empty chain, stays for the configured time,
/// checks that the blocks arrive in order with no gap and each on top of
/// the one before, then closes normally.
#[test]
#[ignore = "needs a live C++ psinodec: run live/p2p_live.py"]
fn follows_a_cpp_node() {
    let url = url();
    let stay = Duration::from_secs(seconds());
    let runtime = runtime();
    let transcript = runtime.block_on(async {
        tokio::time::timeout(stay + Duration::from_secs(120), async {
            let mut out = String::new();
            let (peers, events) = PeerManager::new(config());
            let mut net = RoutingBase::new(peers.clone(), events);
            let started = Instant::now();
            let peer = peers.connect(&url).await.expect("connect");
            writeln!(out, "connected peer={} url={}", peer, url).unwrap();
            // The service handshake went out inside connect().
            writeln!(out, "sent 64 IdMessage").unwrap();
            writeln!(out, "sent 66 HostnamesMessage").unwrap();

            let mut last: Option<(u32, [u8; 32])> = None;
            let mut blocks = 0u32;
            // (of them, those that came as `BlockPartsMessage`)
            let mut as_parts = 0u32;
            let mut others = std::collections::BTreeMap::<&'static str, u32>::new();
            let mut first_block_at = None;
            loop {
                let left = stay.saturating_sub(started.elapsed());
                if left.is_zero() {
                    break;
                }
                let event = match tokio::time::timeout(left, net.next_event()).await {
                    Err(_) => break,
                    Ok(event) => event.expect("the manager is alive"),
                };
                match event {
                    NetEvent::Connect { peer: id, info } => {
                        assert_eq!(id, peer);
                        writeln!(out, "sent 1 InitMessage").unwrap();
                        writeln!(out, "endpoint {} host {}", info.endpoint, info.host).unwrap();
                        let hello = empty_chain_hello();
                        writeln!(out, "sent 32 HelloRequest {}", hex(&hello.encode())).unwrap();
                        net.async_send(peer, &hello).expect("send hello");
                    }
                    NetEvent::Message { message, .. } => match message {
                        // A block comes whole or as parts, whichever
                        // this side's `InitMessage` asked for
                        // (`compressed`: `RoutingBase` asks for parts).
                        // Its header is read from either.
                        message @ (Message::Block(_) | Message::BlockParts(_)) => {
                            let header = match &message {
                                Message::Block(block) => {
                                    block
                                        .block
                                        .decode()
                                        .expect("the block decodes")
                                        .block
                                        .header
                                }
                                Message::BlockParts(parts) => {
                                    as_parts += 1;
                                    psibase::stored_header(&parts.block)
                                        .expect("the header of the block parts decodes")
                                }
                                _ => unreachable!(),
                            };
                            let header = &header;
                            let id = block_id(header);
                            match last {
                                None => assert_eq!(
                                    header.blockNum, 2,
                                    "a peer with no chain is sent the chain from block 2"
                                ),
                                Some((num, previous)) => {
                                    assert_eq!(header.blockNum, num + 1, "a gap or a repeat");
                                    assert_eq!(
                                        header.previous, previous,
                                        "block {} is not on top of the block before it",
                                        header.blockNum
                                    );
                                }
                            }
                            last = Some((header.blockNum, id.into()));
                            blocks += 1;
                            first_block_at.get_or_insert(started.elapsed());
                            writeln!(
                                out,
                                "block {} {} t={:.3}",
                                header.blockNum,
                                checksum_to_string(&id),
                                started.elapsed().as_secs_f64()
                            )
                            .unwrap();
                        }
                        other => {
                            let name = other.name();
                            if let Message::Hello(h) = &other {
                                writeln!(
                                    out,
                                    "recv 32 HelloRequest num={} committed={}",
                                    h.xid._num, h.committed
                                )
                                .unwrap();
                            } else if !others.contains_key(name) {
                                writeln!(out, "recv {} {} (first)", other.type_(), name).unwrap();
                            }
                            *others.entry(name).or_default() += 1;
                        }
                    },
                    NetEvent::Disconnect { reason, .. } => {
                        panic!(
                            "the node dropped the connection after {:?}: {}\n{}",
                            started.elapsed(),
                            reason,
                            out
                        )
                    }
                }
            }
            let identity = peers.peer(peer).expect("still connected").identity;
            writeln!(
                out,
                "identity node_id={:?} connection_id={:?} hosts={:?} check_duplicates={}",
                identity.node_id,
                identity.connection_id,
                identity.hosts,
                identity.check_duplicates_received
            )
            .unwrap();
            for (name, count) in &others {
                writeln!(out, "received {} {}", count, name).unwrap();
            }
            writeln!(out, "received {} BlockMessage", blocks - as_parts).unwrap();
            writeln!(out, "received {} BlockPartsMessage", as_parts).unwrap();
            writeln!(
                out,
                "connected_seconds {:.3}",
                started.elapsed().as_secs_f64()
            )
            .unwrap();

            // A normal close: the close frame, the node's answer, the end
            // of the transport.
            assert!(peers.disconnect(peer, CloseCode::Normal));
            let reason = loop {
                match tokio::time::timeout(Duration::from_secs(20), net.next_event()).await {
                    Ok(Some(NetEvent::Disconnect { reason, .. })) => break reason,
                    Ok(Some(_)) => {}
                    other => panic!("no Disconnect: {:?}", other),
                }
            };
            writeln!(out, "closed {:?}", reason).unwrap();
            peers.shutdown(false).await;

            assert_eq!(
                reason,
                DisconnectReason::LocalClose {
                    code: CloseCode::Normal,
                    clean: true
                }
            );
            assert!(
                identity.node_id.is_some(),
                "the node's IdMessage did not arrive"
            );
            assert!(
                identity.hosts.is_some(),
                "the node's HostnamesMessage did not arrive"
            );
            assert!(blocks > 0, "no block arrived");
            if stay >= Duration::from_secs(30) {
                // About a block a second; allow for a slow start.
                assert!(
                    blocks as u64 >= stay.as_secs() / 3,
                    "{} blocks in {:?}",
                    blocks,
                    stay
                );
            }
            out
        })
        .await
        .expect("the live test did not finish within its time limit")
    });
    write_out(&transcript);
    runtime.shutdown_timeout(Duration::from_secs(2));
}

/// Sends the upgrade request to whatever listens at the URL and ignores
/// the outcome: the script's listener records the request and hangs up.
#[test]
#[ignore = "needs a listener: run live/p2p_live.py"]
fn sends_its_upgrade_request() {
    let url = url();
    let runtime = runtime();
    runtime.block_on(async {
        let (peers, _events) = PeerManager::new(config());
        let result = tokio::time::timeout(Duration::from_secs(20), peers.connect(&url)).await;
        println!("{:?}", result);
        peers.shutdown(false).await;
    });
    runtime.shutdown_timeout(Duration::from_secs(2));
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

/// What the C++ node does with a peer that misbehaves, observed from the
/// peer's side and written to the transcript (the script reads the node's
/// log for its side):
///
/// 1. a message of 16 MiB + 1 byte;
/// 2. a message of exactly 16 MiB (of a type with no handler: read and
///    ignored);
/// 3. a hello cut short (a body that does not decode);
/// 4. an `InitMessage` of another version.
#[test]
#[ignore = "needs a live C++ psinodec: run live/p2p_live.py"]
fn what_a_cpp_node_does_with_bad_peers() {
    let url = url();
    let runtime = runtime();
    let transcript = runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(120), async {
            let mut out = String::new();
            let hello = empty_chain_hello().encode();
            let cases: Vec<(&str, Vec<Vec<u8>>)> = vec![
                ("oversize", vec![vec![7u8; 16 * 1024 * 1024 + 1]]),
                ("at-limit", vec![vec![7u8; 16 * 1024 * 1024]]),
                ("truncated-hello", vec![hello[..10].to_vec()]),
                ("init-version-1", vec![vec![1u8, 4, 1, 0, 0, 0]]),
            ];
            for (name, frames) in cases {
                let mut cfg = config();
                cfg.connector.link = LinkConfig {
                    close_timeout: Duration::from_secs(5),
                    ..LinkConfig::default()
                };
                let (peers, mut events) = PeerManager::new(cfg);
                let peer = peers.connect(&url).await.expect("connect");
                // Raw frames: the peer manager's own interface.
                peers.async_send(peer, vec![1u8, 4, 0, 0, 0, 0]).unwrap();
                for frame in frames {
                    let _ = peers.send(peer, frame).await;
                }
                // What does the node do within a few seconds?
                let outcome = tokio::time::timeout(Duration::from_secs(6), async {
                    loop {
                        match events.recv().await {
                            Some(PeerEvent::Disconnected { reason, .. }) => break reason,
                            Some(_) => {}
                            None => panic!("manager gone"),
                        }
                    }
                })
                .await;
                match outcome {
                    Ok(reason) => writeln!(out, "case {} -> {:?}", name, reason).unwrap(),
                    Err(_) => {
                        writeln!(out, "case {} -> still connected", name).unwrap();
                        peers.disconnect(peer, CloseCode::Normal);
                    }
                }
                peers.shutdown(false).await;
            }
            out
        })
        .await
        .expect("the live test did not finish within its time limit")
    });
    write_out(&transcript);
    runtime.shutdown_timeout(Duration::from_secs(2));
}
