use futures_util::{SinkExt, StreamExt};
use psinode::options::{self, Environment, Outcome};
use psinode::run::{run, NodeHandle, Running, StartupFuture, Subsystem};
use psinode::settings::Settings;
use psinode::startup::prepare;
use psinode::transport::{
    CloseCode, ConnectionBase, Handoff, PeerState, ReadHandler, WriteHandler,
};
use psinode_net::{decode_native, Message};
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::sync::mpsc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::oneshot;
use tokio_tungstenite::tungstenite::Message as WsMessage;

#[derive(Debug, PartialEq)]
enum Event {
    ReadAgain,
    Connected(Vec<i32>),
    Closed(CloseCode),
    WebSocketClosed(u16),
    Stopped,
}

struct Peer {
    events: mpsc::Sender<Event>,
    init: RefCell<Option<Vec<u8>>>,
    ready: RefCell<Option<oneshot::Sender<()>>>,
    pending: RefCell<Option<ReadHandler>>,
}

impl ConnectionBase for Peer {
    fn async_write(&self, frame: Vec<u8>, done: Option<WriteHandler>) {
        if matches!(decode_native(&frame), Ok(Some(Message::Init(_)))) {
            self.init.replace(Some(frame));
        }
        if let Some(done) = done {
            done(true);
        }
    }

    fn async_read(&self, callback: ReadHandler) {
        if let Some(init) = self.init.take() {
            tokio::task::spawn_local(async move { callback(Some(init)) });
        } else {
            self.pending.replace(Some(callback));
            self.events.send(Event::ReadAgain).unwrap();
            let _ = self.ready.take().unwrap().send(());
        }
    }

    fn close(&self, code: CloseCode) {
        self.pending.take();
        self.events.send(Event::Closed(code)).unwrap();
    }
}

struct Adapter {
    events: mpsc::Sender<Event>,
    listener: Option<std::os::unix::net::UnixListener>,
    worker: Option<tokio::task::JoinHandle<()>>,
}

impl Subsystem for Adapter {
    fn name(&self) -> &'static str {
        "memory-peer"
    }

    fn start_async(mut self: Box<Self>, handle: NodeHandle) -> StartupFuture {
        Box::pin(async move {
            let peers = handle.peers();
            let mut state = peers.state();
            assert_eq!(*state.borrow(), PeerState::Paused);
            assert_eq!(
                peers
                    .add_connection(|| -> Peer { panic!("factory invoked while paused") })
                    .await,
                Handoff::Paused
            );
            tokio::task::yield_now().await;
            let events = self.events.clone();
            let observed = events.clone();
            let listener =
                tokio::net::UnixListener::from_std(self.listener.take().unwrap()).unwrap();
            self.worker = Some(tokio::spawn(async move {
                let (ready, read_again) = oneshot::channel();
                state.wait_for(|s| *s == PeerState::Active).await.unwrap();
                let queued = peers
                    .add_connection(move || Peer {
                        events,
                        init: RefCell::default(),
                        ready: RefCell::new(Some(ready)),
                        pending: RefCell::default(),
                    })
                    .await;
                let (local, mut remote) = tokio::io::duplex(65536);
                let stream_peers = peers.clone();
                let stream = tokio::spawn(async move {
                    let (reader, writer) = tokio::io::split(local);
                    stream_peers
                        .serve_stream("memory".into(), reader, writer)
                        .await
                });
                let socket = if queued == Handoff::Queued {
                    let exchange = async {
                        read_again.await.ok()?;
                        let len = remote.read_u32().await.ok()?;
                        if len as usize > psinode::transport::MAX_MESSAGE_SIZE {
                            return None;
                        }
                        let mut init = vec![0; len as usize];
                        remote.read_exact(&mut init).await.ok()?;
                        if !matches!(decode_native(&init), Ok(Some(Message::Init(_)))) {
                            return None;
                        }
                        remote.write_u32(len).await.ok()?;
                        remote.write_all(&init).await.ok()?;
                        let (socket, _) = listener.accept().await.ok()?;
                        let mut ws = tokio_tungstenite::accept_async(socket).await.ok()?;
                        while let Some(frame) = ws.next().await {
                            let frame = frame.ok()?;
                            let WsMessage::Binary(data) = &frame else {
                                continue;
                            };
                            if matches!(decode_native(data), Ok(Some(Message::Init(_)))) {
                                ws.send(frame).await.ok()?;
                                break;
                            }
                        }
                        loop {
                            let (count, ids) = handle
                                .call(|node| {
                                    (
                                        node.stats.messages_received,
                                        node.peers.iter().map(|p| p.id).collect::<Vec<_>>(),
                                    )
                                })
                                .await?;
                            if count >= 3 && ids.len() == 3 {
                                observed.send(Event::Connected(ids)).ok()?;
                                return Some(ws);
                            }
                            tokio::time::sleep(Duration::from_millis(10)).await;
                        }
                    };
                    tokio::time::timeout(Duration::from_secs(5), exchange)
                        .await
                        .ok()
                        .flatten()
                } else {
                    None
                };
                if queued != Handoff::Stopping {
                    assert!(std::process::Command::new("kill")
                        .args(["-TERM", &std::process::id().to_string()])
                        .status()
                        .unwrap()
                        .success());
                }
                if let Some(mut ws) = socket {
                    while let Some(Ok(frame)) = ws.next().await {
                        if let WsMessage::Close(Some(close)) = frame {
                            observed
                                .send(Event::WebSocketClosed(close.code.into()))
                                .unwrap();
                            let _ = ws.flush().await;
                            break;
                        }
                    }
                }
                tokio::io::copy(&mut remote, &mut tokio::io::sink())
                    .await
                    .unwrap();
                assert_eq!(stream.await.unwrap().unwrap(), CloseCode::Shutdown);
                assert_eq!(
                    *state.wait_for(|s| *s == PeerState::Stopping).await.unwrap(),
                    PeerState::Stopping
                );
                assert_eq!(
                    peers
                        .add_connection(|| -> Peer { panic!("factory invoked after stop") })
                        .await,
                    Handoff::Stopping
                );
            }));
            Ok(self as Box<dyn Running>)
        })
    }
}

impl Running for Adapter {
    fn stop(self: Box<Self>) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async move {
            self.worker.unwrap().await.unwrap();
            self.events.send(Event::Stopped).unwrap();
        })
    }
}

#[test]
fn subsystem_stream_and_configured_websocket_get_distinct_peer_ids() {
    let dir = tempfile::tempdir().unwrap();
    let env = Environment {
        current_dir: dir.path().to_owned(),
        prefix: dir.path().join("no-installation"),
        passphrase: None,
    };
    let args = ["db", "--insecure-test-mode"].map(String::from);
    let Outcome::Run(options) = options::parse(&args, &env) else {
        panic!("expected run options");
    };
    let startup = prepare(&options, &env.current_dir, None, None).unwrap();
    let mut settings = Settings::new(&options, &startup, None).unwrap();
    let path = dir.path().join("peer.sock");
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    settings.peers = vec![path.to_str().unwrap().to_owned()];
    let (events, received) = mpsc::channel();
    let code = run(
        &options,
        &startup,
        &settings,
        &dir.path().join("no-template"),
        vec![Box::new(Adapter {
            events,
            listener: Some(listener),
            worker: None,
        })],
    );
    assert_eq!(code, Ok(0));
    assert_eq!(
        received.try_iter().collect::<Vec<_>>(),
        [
            Event::ReadAgain,
            Event::Connected(vec![0, 1, 2]),
            Event::Closed(CloseCode::Shutdown),
            Event::WebSocketClosed(1001),
            Event::Stopped
        ]
    );
}
