//! WebSocket plumbing for `p2p-tap` and `ws-relay`: a peer connection is a
//! WebSocket on the node's ordinary HTTP listener, here always a unix
//! socket (the test harness gives every node one).

use anyhow::{anyhow, Context, Result};
use std::os::unix::net::UnixStream;
use std::time::Duration;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Message, WebSocket};

pub type Socket = WebSocket<UnixStream>;

/// No size limits: a recorder must not refuse what a node sends. (A C++
/// node refuses a message above 16 MiB; that is its decision to make.)
pub fn config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(None)
        .max_frame_size(None)
}

/// Opens a peer connection the way `x-peers` does for a unix-socket URL:
/// `GET /p2p` with `Host: x-peers.psibase.localhost`
/// (`packages/local/XPeers/src/XPeers.cpp:153-224`).
pub fn connect_p2p(socket_path: &std::path::Path, host: &str, target: &str) -> Result<Socket> {
    let stream = UnixStream::connect(socket_path)
        .with_context(|| format!("connect {}", socket_path.display()))?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    let url = format!("ws://{}{}", host, target);
    let (socket, response) =
        tungstenite::client::client_with_config(url, stream, Some(config()))
            .map_err(|e| anyhow!("WebSocket handshake with {}: {}", socket_path.display(), e))?;
    if response.status().as_u16() != 101 {
        return Err(anyhow!("handshake status {}", response.status()));
    }
    Ok(socket)
}

/// One read with a deadline. `Ok(None)` is a timeout; a close frame or a
/// closed connection is `Err`.
pub fn read_timeout(socket: &mut Socket, timeout: Duration) -> Result<Option<Message>> {
    socket
        .get_ref()
        .set_read_timeout(Some(timeout.max(Duration::from_millis(1))))?;
    match socket.read() {
        Ok(message) => Ok(Some(message)),
        Err(tungstenite::Error::Io(e))
            if matches!(
                e.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(anyhow!("{}", e)),
    }
}
