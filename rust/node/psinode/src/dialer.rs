use crate::run::{Running, OUTBOX_CAPACITY};
use crate::settings::Settings;
use crate::transport::{Handoff, PeerHandle, PeerState};
use psinode_native::socket::{CloseCode, ConnectionBase, ReadHandler, WriteHandler};
use psinode_net::peer_manager::{LinkSender, FIRST_SOCKET};
use psinode_net::reconnect::{Retry, UrlRow};
use psinode_net::{Connector, ConnectorConfig, LinkConfig, PeerUrl, ReconnectConfig, SendError};
use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, watch, Mutex};
use tokio::task::JoinSet;
use tokio::time::Instant;

struct DialedPeer {
    sender: LinkSender,
    frames: Rc<Mutex<mpsc::Receiver<Vec<u8>>>>,
    closed: watch::Sender<bool>,
}

impl ConnectionBase for DialedPeer {
    fn async_write(&self, data: Vec<u8>, callback: Option<WriteHandler>) {
        match self.sender.try_send(data) {
            Ok(ticket) => {
                if let Some(done) = callback {
                    tokio::spawn(async move { done(ticket.written().await.is_ok()) });
                }
            }
            Err(e) => {
                if matches!(e, SendError::Full) {
                    log::warn!(target: "p2p", "[{}] outbox full; disconnecting", self.endpoint());
                    self.close(CloseCode::Error);
                }
                if let Some(done) = callback {
                    done(false);
                }
            }
        }
    }

    fn async_read(&self, callback: ReadHandler) {
        let frames = self.frames.clone();
        let mut closed = self.closed.subscribe();
        tokio::task::spawn_local(async move {
            let mut frames = frames.lock().await;
            let frame = tokio::select! {
                biased;
                _ = closed.wait_for(|value| *value) => None,
                frame = frames.recv() => frame,
            };
            callback(frame);
        });
    }

    fn close(&self, code: CloseCode) {
        use psinode_net::CloseCode as Wire;
        self.closed.send_replace(true);
        self.sender.close(match code {
            CloseCode::Normal => Wire::Normal,
            CloseCode::Duplicate => Wire::Duplicate,
            CloseCode::Error => Wire::Error,
            CloseCode::Shutdown => Wire::Shutdown,
            CloseCode::Restart => Wire::Restart,
        });
    }

    fn endpoint(&self) -> String {
        self.sender.info().endpoint.clone()
    }

    fn socket(&self) -> i32 {
        self.sender.info().socket
    }
}

struct Dialer {
    tasks: JoinSet<()>,
}

impl Running for Dialer {
    fn stop(self: Box<Self>) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        let mut tasks = self.tasks;
        Box::pin(async move {
            while let Some(result) = tasks.join_next().await {
                if let Err(e) = result {
                    log::error!(target: "p2p", "peer dialer: {e}");
                }
            }
        })
    }
}

pub(crate) fn start(settings: &Settings, peers: PeerHandle) -> Result<Box<dyn Running>, String> {
    let connector = Arc::new(Connector::new(ConnectorConfig {
        hosts: vec!["psinode-rs".to_string()],
        link: LinkConfig {
            outbox_capacity: OUTBOX_CAPACITY,
            ..LinkConfig::default()
        },
        ..ConnectorConfig::default()
    }));
    let delay = Duration::from_secs(settings.reconnect_seconds.max(1));
    let retry = ReconnectConfig {
        base: delay,
        delta: delay,
        ..ReconnectConfig::default()
    };
    let next_socket = Arc::new(AtomicI32::new(FIRST_SOCKET));
    let mut tasks = JoinSet::new();
    let mut urls = BTreeSet::new();
    for peer in &settings.peers {
        let url = PeerUrl::parse(peer)
            .map_err(|e| format!("peer {peer}: {e}"))?
            .url;
        if !urls.insert(url.clone()) {
            continue;
        }
        let mut state = peers.state();
        let connector = connector.clone();
        let next_socket = next_socket.clone();
        let peers = peers.clone();
        tasks.spawn(async move {
            let mut row = UrlRow::new(&retry, Instant::now());
            loop {
                let next = state
                    .wait_for(|s| *s != PeerState::Paused)
                    .await
                    .map(|s| *s);
                if !matches!(next, Ok(PeerState::Active)) {
                    return;
                }
                let socket = next_socket.fetch_add(1, Ordering::Relaxed);
                let result = tokio::select! {
                    biased;
                    changed = state.changed() => match changed {
                        Ok(()) => continue,
                        Err(_) => return,
                    },
                    result = connector.connect(&url, socket) => result,
                };
                match result {
                    Ok(connection) => {
                        let (sender, frames, driver) = connection.into_link();
                        let queued = peers
                            .add_connection(move || DialedPeer {
                                sender,
                                frames: Rc::new(Mutex::new(frames)),
                                closed: watch::channel(false).0,
                            })
                            .await;
                        if queued == Handoff::Stopping {
                            return;
                        }
                        let reason = driver.await;
                        log::info!(target: "p2p", "[{url}] {reason}");
                    }
                    Err(e) => {
                        log::warn!(target: "p2p", "Could not open p2p connection to {url}: {e}")
                    }
                }
                if let Retry::At(when) = row.on_disconnect(&retry, Instant::now()) {
                    tokio::select! {
                        changed = state.changed() => if changed.is_err() { return; },
                        _ = tokio::time::sleep_until(when) => row.on_timer(&retry),
                    }
                }
            }
        });
    }
    Ok(Box::new(Dialer { tasks }))
}
