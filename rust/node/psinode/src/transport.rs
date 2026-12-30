//! Registration and lifecycle for admitted, ordered binary peer transports.

use crate::run::NodeHandle;
use std::cell::RefCell;
use std::io::{self, ErrorKind};
use std::rc::Rc;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot, watch};

pub use psinode_native::socket::{CloseCode, ConnectionBase, ReadHandler, WriteHandler};
pub use psinode_native::usage_meter::UsageHandle;
pub use psinode_net::{FIRST_SERVICE_TYPE, MAX_MESSAGE_SIZE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeerState {
    Paused,
    Active,
    Stopping,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handoff {
    Queued,
    Paused,
    Stopping,
}

/// The peer-only capability returned by [`NodeHandle::peers`].
#[derive(Clone)]
pub struct PeerHandle(pub(crate) NodeHandle);

impl PeerHandle {
    /// Start dialing when active. Cancel pending attempts on pause and exit
    /// on stopping or channel closure. The node closes established peers.
    pub fn state(&self) -> watch::Receiver<PeerState> {
        self.0.peer_state.clone()
    }

    /// Moves only the factory across threads. The connection and its read
    /// callbacks live on the node thread. `Queued` precedes the handshake.
    pub async fn add_connection<F, C>(&self, make: F) -> Handoff
    where
        F: FnOnce() -> C + Send + 'static,
        C: ConnectionBase + 'static,
    {
        match *self.0.peer_state.borrow() {
            PeerState::Paused => return Handoff::Paused,
            PeerState::Stopping => return Handoff::Stopping,
            PeerState::Active => {}
        }
        self.0
            .call(move |node| {
                if node.peer_events.is_none() {
                    Handoff::Stopping
                } else if node.add_peer(Rc::new(make())) {
                    Handoff::Queued
                } else {
                    Handoff::Paused
                }
            })
            .await
            .unwrap_or(Handoff::Stopping)
    }

    /// Drives an admitted byte stream until close or I/O failure. Each native
    /// message has a four-byte big-endian length prefix excluding the prefix.
    /// Run on an I/O worker and apply the returned close code to the transport.
    pub async fn serve_stream(
        &self,
        endpoint: String,
        reader: impl AsyncRead + Unpin,
        writer: impl AsyncWrite + Unpin,
    ) -> io::Result<CloseCode> {
        let (peer, driver) = stream_pair(endpoint);
        match self.add_connection(move || peer).await {
            Handoff::Queued => driver.run(reader, writer).await,
            Handoff::Paused => Ok(CloseCode::Normal),
            Handoff::Stopping => Ok(CloseCode::Shutdown),
        }
    }
}

const OUTBOX: usize = 16;

struct Write {
    data: Vec<u8>,
    done: Option<WriteHandler>,
}

impl Drop for Write {
    fn drop(&mut self) {
        if let Some(done) = self.done.take() {
            done(false);
        }
    }
}

struct StreamPeer {
    endpoint: String,
    reads: mpsc::Sender<oneshot::Sender<Vec<u8>>>,
    writes: RefCell<Option<mpsc::Sender<Write>>>,
    close: RefCell<Option<oneshot::Sender<CloseCode>>>,
}

struct Driver {
    reads: mpsc::Receiver<oneshot::Sender<Vec<u8>>>,
    writes: mpsc::Receiver<Write>,
    close: oneshot::Receiver<CloseCode>,
}

fn stream_pair(endpoint: String) -> (StreamPeer, Driver) {
    let (read, reads) = mpsc::channel(1);
    let (write, writes) = mpsc::channel(OUTBOX);
    let (stop, close) = oneshot::channel();
    (
        StreamPeer {
            endpoint,
            reads: read,
            writes: RefCell::new(Some(write)),
            close: RefCell::new(Some(stop)),
        },
        Driver {
            reads,
            writes,
            close,
        },
    )
}

impl ConnectionBase for StreamPeer {
    fn endpoint(&self) -> String {
        self.endpoint.clone()
    }

    fn async_read(&self, callback: ReadHandler) {
        let (reply, answer) = oneshot::channel();
        if self.close.borrow().is_some() {
            let _ = self.reads.try_send(reply);
        } else {
            drop(reply);
        }
        tokio::task::spawn_local(async move { callback(answer.await.ok()) });
    }

    fn async_write(&self, data: Vec<u8>, done: Option<WriteHandler>) {
        let write = Write { data, done };
        let failed = !native(&write.data)
            || self
                .writes
                .borrow()
                .as_ref()
                .is_some_and(|tx| tx.try_send(write).is_err());
        if failed {
            self.close(CloseCode::Error);
        }
    }

    fn close(&self, code: CloseCode) {
        if let Some(stop) = self.close.take() {
            let _ = stop.send(code);
            self.writes.take();
        }
    }
}

fn native(frame: &[u8]) -> bool {
    frame.len() <= MAX_MESSAGE_SIZE && frame.first().is_some_and(|kind| *kind < FIRST_SERVICE_TYPE)
}

async fn read_frame(reader: &mut (impl AsyncRead + Unpin)) -> io::Result<Option<Vec<u8>>> {
    let mut header = [0; 4];
    let n = reader.read(&mut header).await?;
    if n == 0 {
        return Ok(None);
    }
    reader.read_exact(&mut header[n..]).await?;
    let len = u32::from_be_bytes(header) as usize;
    if !(1..=MAX_MESSAGE_SIZE).contains(&len) {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut data = vec![0; len];
    reader.read_exact(&mut data).await?;
    if !native(&data) {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(Some(data))
}

impl Driver {
    async fn run(
        self,
        mut reader: impl AsyncRead + Unpin,
        mut writer: impl AsyncWrite + Unpin,
    ) -> io::Result<CloseCode> {
        let Self {
            mut reads,
            mut writes,
            close,
        } = self;
        let input = async move {
            while let Some(reply) = reads.recv().await {
                let Some(data) = read_frame(&mut reader).await? else {
                    break;
                };
                if reply.send(data).is_err() {
                    break;
                }
            }
            Ok(CloseCode::Normal)
        };
        let output = async move {
            while let Some(mut write) = writes.recv().await {
                writer.write_u32(write.data.len() as u32).await?;
                writer.write_all(&write.data).await?;
                writer.flush().await?;
                if let Some(done) = write.done.take() {
                    done(true);
                }
            }
            writer.shutdown().await
        };
        tokio::pin!(output);
        tokio::select! {
            biased;
            code = close => {
                let code = code.unwrap_or(CloseCode::Normal);
                if matches!(code, CloseCode::Shutdown | CloseCode::Restart) {
                    tokio::time::timeout(crate::run::SHUTDOWN_LIMIT, output).await??;
                }
                Ok(code)
            }
            result = input => result,
            result = &mut output => result.map(|()| CloseCode::Normal),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::time::timeout;

    #[tokio::test]
    async fn frames_are_bounded_and_eof_is_only_clean_between_messages() {
        let mut input = &[0, 0, 0, 2, 1, 7, 0, 0, 0, 1, 32][..];
        assert_eq!(read_frame(&mut input).await.unwrap(), Some(vec![1, 7]));
        assert_eq!(read_frame(&mut input).await.unwrap(), Some(vec![32]));
        assert_eq!(read_frame(&mut input).await.unwrap(), None);
        for len in [0, MAX_MESSAGE_SIZE as u32 + 1] {
            let header = len.to_be_bytes();
            assert_eq!(
                read_frame(&mut header.as_slice()).await.unwrap_err().kind(),
                ErrorKind::InvalidData
            );
        }
        let mut service = &[0, 0, 0, 1, FIRST_SERVICE_TYPE][..];
        assert_eq!(
            read_frame(&mut service).await.unwrap_err().kind(),
            ErrorKind::InvalidData
        );
        for mut truncated in [&[0u8, 0][..], &[0, 0, 0, 2, 1][..]] {
            assert_eq!(
                read_frame(&mut truncated).await.unwrap_err().kind(),
                ErrorKind::UnexpectedEof
            );
        }
    }

    #[tokio::test]
    async fn stream_reads_on_request_and_drains_writes_on_shutdown() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let (peer, driver) = stream_pair("test".into());
                let (stream, mut remote) = tokio::io::duplex(64);
                let (reader, writer) = tokio::io::split(stream);
                let worker = tokio::spawn(driver.run(reader, writer));
                remote.write_all(&[0, 0, 0, 2, 1, 7]).await.unwrap();
                let (tx, mut rx) = oneshot::channel();
                peer.async_read(Box::new(move |data| {
                    tx.send(data).unwrap();
                }));
                assert!(matches!(
                    rx.try_recv(),
                    Err(oneshot::error::TryRecvError::Empty)
                ));
                assert_eq!(
                    timeout(Duration::from_secs(2), rx).await.unwrap().unwrap(),
                    Some(vec![1, 7])
                );
                let (tx, rx) = oneshot::channel();
                peer.async_write(
                    vec![32, 1],
                    Some(Box::new(move |ok| {
                        tx.send(ok).unwrap();
                    })),
                );
                peer.close(CloseCode::Shutdown);
                assert_eq!(
                    timeout(Duration::from_secs(3), worker)
                        .await
                        .unwrap()
                        .unwrap()
                        .unwrap(),
                    CloseCode::Shutdown
                );
                assert!(rx.await.unwrap());
                let mut wire = Vec::new();
                remote.read_to_end(&mut wire).await.unwrap();
                assert_eq!(wire, [0, 0, 0, 2, 32, 1]);
            })
            .await;
    }

    #[tokio::test]
    async fn a_full_queue_fails_all_writes_once() {
        let (peer, driver) = stream_pair("test".into());
        let (tx, mut rx) = mpsc::unbounded_channel();
        for _ in 0..=OUTBOX {
            let tx = tx.clone();
            peer.async_write(
                vec![1],
                Some(Box::new(move |ok| {
                    tx.send(ok).unwrap();
                })),
            );
        }
        drop(tx);
        assert_eq!(
            driver
                .run(tokio::io::empty(), tokio::io::sink())
                .await
                .unwrap(),
            CloseCode::Error
        );
        for _ in 0..=OUTBOX {
            assert!(!rx.try_recv().unwrap());
        }
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
    }
}
