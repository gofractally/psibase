//! The outgoing connector: opens the `/p2p` WebSocket to a node the way a
//! C++ node does.
//!
//! In the C++ node three pieces do this, and this module stands for all of
//! them (plan 4.1):
//!
//! * `x-peers` (`packages/local/XPeers/src/XPeers.cpp:153-224`,
//!   `XPeers::connect`) normalizes the URL, picks the `Host`, adds the
//!   bearer token: [`PeerUrl::parse`], [`build_request`].
//! * `x-http` (`XHttp::websocket`, `packages/local/XHttp/src/XHttp.cpp`)
//!   adds `Connection`, `Upgrade`, `Sec-WebSocket-Key`,
//!   `Sec-WebSocket-Version`, in that order, and checks the reply
//!   (`isWebSocketHandshake(request, reply)`,
//!   `libraries/psibase/common/src/WebSocket.cpp`): [`check_reply`].
//! * native code (`libraries/psibase_http/send_request.cpp`) resolves,
//!   connects and writes the request with Boost.Beast.
//!
//! After the `101`, `x-peers::onP2P` sends two service messages,
//! `IdMessage{nodeId, connectionId}` and `HostnamesMessage{hosts}`; so does
//! [`Connector::connect`]. The native side then expects nothing but protocol
//! messages: `InitMessage` first (sent by `RoutingBase::connect`).
//!
//! The request, byte for byte (the key is random):
//!
//! ```text
//! GET /p2p HTTP/1.1\r\n
//! Host: x-peers.psibase.localhost\r\n
//! [Authorization: Bearer <token>\r\n]
//! Connection: Upgrade\r\n
//! Upgrade: websocket\r\n
//! Sec-WebSocket-Key: <base64 of 16 random bytes>\r\n
//! Sec-WebSocket-Version: 13\r\n
//! \r\n
//! ```
//!
//! No subprotocol, no extensions, no `Origin` (a cross-origin `Origin`
//! would be refused), no `User-Agent`.

use crate::connection::{BoxStream, Connection, ConnectionInfo, LinkConfig, LinkError};
use crate::messages::{HostnamesMessage, IdMessage};
use crate::serializer::ServiceMessage;
use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UnixStream};
use tokio_tungstenite::tungstenite::handshake::client::generate_key;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::Role;

/// The request target of a peer connection.
pub const P2P_TARGET: &str = "/p2p";
/// The `Host` a unix-socket peer is asked for (`XPeers::connect`).
pub const LOCAL_HOST: &str = "x-peers.psibase.localhost";
/// The largest reply header accepted (Beast's default `header_limit`).
pub const MAX_REPLY_HEADER: usize = 8 * 1024;

/// Where a peer URL leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerAddress {
    /// A unix socket.
    Unix(PathBuf),
    /// TCP, with TLS if `secure`. `domain` is the URL's host without the
    /// port (brackets kept for an IPv6 literal).
    Tcp {
        domain: String,
        port: u16,
        secure: bool,
    },
}

/// A peer URL as `x-peers` understands it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerUrl {
    /// The normalized form: the key under which `x-peers` stores the URL
    /// and its bearer token.
    pub url: String,
    pub address: PeerAddress,
    /// The `Host` header: `x-peers.` + the URL's host (port included), or
    /// [`LOCAL_HOST`] for a unix socket.
    pub request_host: String,
}

impl PeerUrl {
    /// C++ `XPeers::connect` and `splitURL` (`Rpc.cpp:250-271`):
    ///
    /// * a string without `/` gets `http://` in front (`host:port`);
    /// * `http://` and `https://` are TCP and TLS; the host is what follows
    ///   the user-info and precedes the first `/`;
    /// * anything else is the path of a unix socket.
    ///
    /// One deliberate difference: `ws://` and `wss://` are taken as `http`
    /// and `https`. `XPeers::connect` tests for those schemes too, but
    /// `splitURL` never returns them, so the C++ node treats `ws://host`
    /// as a unix-socket path (and fails to connect).
    pub fn parse(peer: &str) -> Result<PeerUrl, ConnectError> {
        let url = if peer.contains('/') {
            peer.to_string()
        } else {
            format!("http://{}", peer)
        };
        let (secure, rest) = if let Some(rest) = url.strip_prefix("http://") {
            (false, rest)
        } else if let Some(rest) = url.strip_prefix("https://") {
            (true, rest)
        } else if let Some(rest) = url.strip_prefix("ws://") {
            (false, rest)
        } else if let Some(rest) = url.strip_prefix("wss://") {
            (true, rest)
        } else {
            return Ok(PeerUrl {
                address: PeerAddress::Unix(PathBuf::from(&url)),
                request_host: LOCAL_HOST.to_string(),
                url,
            });
        };
        let authority = rest.split('/').next().unwrap_or("");
        let host = match authority.find('@') {
            Some(pos) => &authority[pos + 1..],
            None => authority,
        };
        // `SplitURL::domain`: cut at the last ':' unless a ']' follows it.
        let (domain, port) = match host.rfind(':') {
            Some(pos) if !host[pos..].contains(']') => (&host[..pos], Some(&host[pos + 1..])),
            _ => (host, None),
        };
        if domain.is_empty() {
            return Err(ConnectError::InvalidUrl(format!("no host in {:?}", peer)));
        }
        // `do_connect` (`send_request.cpp`): 443 or 80 when there is no port.
        let port = match port {
            None => {
                if secure {
                    443
                } else {
                    80
                }
            }
            Some(text) => text
                .parse::<u16>()
                .map_err(|_| ConnectError::InvalidUrl(format!("bad port in {:?}", peer)))?,
        };
        Ok(PeerUrl {
            request_host: format!("x-peers.{}", host),
            address: PeerAddress::Tcp {
                domain: domain.to_string(),
                port,
                secure,
            },
            url,
        })
    }
}

/// Why a connection could not be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectError {
    InvalidUrl(String),
    /// Resolving or connecting failed.
    Io(std::io::ErrorKind, String),
    /// A stage did not finish in time: "connect" or "handshake".
    Timeout(&'static str),
    /// The node answered the upgrade request with something other than
    /// `101`: `401` / `403` (not authorized as a peer), `426` (not a
    /// WebSocket request), `400` (cross-origin), `404` (no such host).
    Rejected {
        status: u16,
        reason: String,
        body: String,
    },
    /// The reply is not a valid answer to the upgrade request.
    BadHandshake(String),
    /// The URL needs TLS and no `TlsConnector` is configured, or TLS failed.
    Tls(String),
    /// The link failed while the service handshake was written.
    Link(LinkError),
    /// The peer manager is shutting down.
    Shutdown,
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnectError::InvalidUrl(text) => write!(f, "invalid peer URL: {}", text),
            ConnectError::Io(_, text) => write!(f, "{}", text),
            ConnectError::Timeout(stage) => write!(f, "{} timed out", stage),
            ConnectError::Rejected {
                status,
                reason,
                body,
            } => {
                write!(f, "peer refused the connection: {} {}", status, reason)?;
                if !body.is_empty() {
                    write!(f, ": {}", body)?;
                }
                Ok(())
            }
            ConnectError::BadHandshake(text) => write!(f, "bad WebSocket handshake: {}", text),
            ConnectError::Tls(text) => write!(f, "TLS: {}", text),
            ConnectError::Link(e) => write!(f, "{}", e),
            ConnectError::Shutdown => f.write_str("shutting down"),
        }
    }
}
impl std::error::Error for ConnectError {}

impl From<std::io::Error> for ConnectError {
    fn from(e: std::io::Error) -> Self {
        ConnectError::Io(e.kind(), e.to_string())
    }
}

/// TLS for `https://` peers: wraps a connected TCP stream. `server_name` is
/// what the C++ node puts in SNI: the request host without the port, that
/// is `x-peers.<domain>` (`dispatch_tls`, `send_request.cpp`). The C++ node
/// verifies against `--tls-trustfile` or the system store and insists on
/// TLS 1.3 (`programs/psinode/main.cpp`); an implementation should too.
pub trait TlsConnector: Send + Sync {
    fn connect<'a>(
        &'a self,
        server_name: &'a str,
        stream: TcpStream,
    ) -> Pin<Box<dyn Future<Output = std::io::Result<BoxStream>> + Send + 'a>>;
}

/// What this node says about itself and how patient it is.
#[derive(Clone)]
pub struct ConnectorConfig {
    /// This node's id for duplicate-connection detection: the C++ node
    /// draws a random `u64` once and keeps it in its database
    /// (`myNodeId`). A node should persist it; [`random_node_id`] draws one.
    pub node_id: u64,
    /// The host names this node serves (C++ `x-admin` option `hosts`),
    /// sent in the `HostnamesMessage`. May be empty.
    pub hosts: Vec<String>,
    /// Send `IdMessage` and `HostnamesMessage` after the upgrade, as
    /// `x-peers::onP2P` does. A peer that gets neither still works: it
    /// never learns a node id and never closes the connection as a
    /// duplicate.
    pub service_handshake: bool,
    /// Resolving and connecting must finish in this time. The C++ has no
    /// such timer.
    pub connect_timeout: Duration,
    /// The upgrade request, its reply and the service handshake must finish
    /// in this time. The C++ has no such timer.
    pub handshake_timeout: Duration,
    pub tls: Option<Arc<dyn TlsConnector>>,
    pub link: LinkConfig,
}

impl Default for ConnectorConfig {
    fn default() -> Self {
        ConnectorConfig {
            node_id: random_node_id(),
            hosts: Vec::new(),
            service_handshake: true,
            connect_timeout: Duration::from_secs(30),
            handshake_timeout: Duration::from_secs(30),
            tls: None,
            link: LinkConfig::default(),
        }
    }
}

/// A random node id (C++ `myNodeId`: `getRandom` into a `u64`).
pub fn random_node_id() -> u64 {
    rand::random::<u64>()
}

/// The upgrade request exactly as the C++ node writes it: Beast serializes
/// the fields in the order they were set (`Host`, then the request's own
/// headers, which are `Authorization` if any, then the four `x-http` adds).
pub fn build_request(host: &str, token: Option<&str>, key: &str) -> Vec<u8> {
    let mut request = format!("GET {} HTTP/1.1\r\nHost: {}\r\n", P2P_TARGET, host);
    if let Some(token) = token {
        request.push_str(&format!("Authorization: Bearer {}\r\n", token));
    }
    request.push_str(&format!(
        "Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\r\n",
        key
    ));
    request.into_bytes()
}

/// A parsed reply header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Parses a reply header; `Ok(None)` if `buffer` does not hold all of it
/// yet. The number is the header's length in bytes.
pub fn parse_reply(buffer: &[u8]) -> Result<Option<(Reply, usize)>, ConnectError> {
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut response = httparse::Response::new(&mut headers);
    match response.parse(buffer) {
        Ok(httparse::Status::Partial) => Ok(None),
        Ok(httparse::Status::Complete(size)) => Ok(Some((
            Reply {
                status: response.code.unwrap_or(0),
                reason: response.reason.unwrap_or("").to_string(),
                headers: response
                    .headers
                    .iter()
                    .map(|h| {
                        (
                            h.name.to_string(),
                            String::from_utf8_lossy(h.value).trim().to_string(),
                        )
                    })
                    .collect(),
            },
            size,
        ))),
        Err(e) => Err(ConnectError::BadHandshake(format!(
            "reply does not parse: {}",
            e
        ))),
    }
}

/// C++ `isWebSocketHandshake(request, reply)`: status `101`, `Upgrade:
/// websocket`, `Connection: upgrade`, the accept key that belongs to the
/// request key, no subprotocol (none was offered) and no extension (none
/// was offered).
pub fn check_reply(reply: &Reply, key: &str) -> Result<(), ConnectError> {
    if reply.status != 101 {
        return Err(ConnectError::Rejected {
            status: reply.status,
            reason: reply.reason.clone(),
            body: String::new(),
        });
    }
    let bad = |text: &str| Err(ConnectError::BadHandshake(text.to_string()));
    match reply.header("upgrade") {
        Some(value) if value.eq_ignore_ascii_case("websocket") => {}
        _ => return bad("Upgrade is not websocket"),
    }
    match reply.header("connection") {
        Some(value) if value.eq_ignore_ascii_case("upgrade") => {}
        _ => return bad("Connection is not upgrade"),
    }
    match reply.header("sec-websocket-accept") {
        Some(value) if value == derive_accept_key(key.as_bytes()) => {}
        _ => return bad("wrong Sec-WebSocket-Accept"),
    }
    if reply.header("sec-websocket-protocol").is_some() {
        return bad("a subprotocol was selected and none was offered");
    }
    if reply
        .headers
        .iter()
        .any(|(n, v)| n.eq_ignore_ascii_case("sec-websocket-extensions") && !v.is_empty())
    {
        return bad("an extension was selected and none was offered");
    }
    Ok(())
}

/// Opens peer connections.
pub struct Connector {
    config: ConnectorConfig,
    /// Bearer tokens by normalized URL (C++ `UrlAuthTable`).
    tokens: Mutex<HashMap<String, String>>,
}

impl Connector {
    pub fn new(config: ConnectorConfig) -> Connector {
        Connector {
            config,
            tokens: Mutex::new(HashMap::new()),
        }
    }

    pub fn config(&self) -> &ConnectorConfig {
        &self.config
    }

    /// Stores or removes the login token sent to a peer URL
    /// (`Authorization: Bearer <token>`). A node that does not have `p2p =
    /// on` accepts a peer only with the token of an account in its
    /// peer-user table (`checkP2PAuth`).
    pub fn set_token(&self, url: &str, token: Option<String>) -> Result<(), ConnectError> {
        let key = PeerUrl::parse(url)?.url;
        let mut tokens = self.tokens.lock().unwrap();
        match token {
            Some(token) => {
                tokens.insert(key, token);
            }
            None => {
                tokens.remove(&key);
            }
        }
        Ok(())
    }

    async fn open(&self, url: &PeerUrl) -> Result<(BoxStream, String), ConnectError> {
        match &url.address {
            PeerAddress::Unix(path) => {
                let stream = UnixStream::connect(path).await.map_err(|e| {
                    ConnectError::Io(e.kind(), format!("connect {}: {}", path.display(), e))
                })?;
                Ok((Box::new(stream), path.display().to_string()))
            }
            PeerAddress::Tcp {
                domain,
                port,
                secure,
            } => {
                // The C++ node resolves the request host, `x-peers.<domain>`
                // (`send_request`: `StringEndpoint{host, ...}`), which works
                // because every service is a subdomain of the node. Where
                // that name does not resolve (an address literal; a
                // resolver that does not know `*.localhost`) this falls
                // back to the domain itself, and for `localhost` names to
                // loopback.
                let bare = domain.trim_start_matches('[').trim_end_matches(']');
                let server_name = format!("x-peers.{}", bare);
                let mut candidates = vec![server_name.clone(), bare.to_string()];
                if bare == "localhost" || bare.ends_with(".localhost") {
                    candidates.push("127.0.0.1".to_string());
                }
                let mut last = None;
                let mut stream = None;
                for candidate in candidates {
                    match TcpStream::connect((candidate.as_str(), *port)).await {
                        Ok(s) => {
                            stream = Some(s);
                            break;
                        }
                        Err(e) => {
                            last = Some(ConnectError::Io(
                                e.kind(),
                                format!("connect {}:{}: {}", candidate, port, e),
                            ))
                        }
                    }
                }
                let Some(stream) = stream else {
                    return Err(last.unwrap());
                };
                let _ = stream.set_nodelay(true);
                let endpoint = stream
                    .peer_addr()
                    .map(|a| a.to_string())
                    .unwrap_or_else(|_| format!("{}:{}", bare, port));
                if *secure {
                    let Some(tls) = &self.config.tls else {
                        return Err(ConnectError::Tls(
                            "the URL needs TLS and no TlsConnector is configured".to_string(),
                        ));
                    };
                    let stream = tls
                        .connect(&server_name, stream)
                        .await
                        .map_err(|e| ConnectError::Tls(e.to_string()))?;
                    Ok((stream, endpoint))
                } else {
                    Ok((Box::new(stream), endpoint))
                }
            }
        }
    }

    /// Opens the connection: transport, upgrade, service handshake.
    /// `socket` is this node's number for the connection (the
    /// `connectionId` of its `IdMessage`).
    pub async fn connect(&self, peer: &str, socket: i32) -> Result<Connection, ConnectError> {
        let url = PeerUrl::parse(peer)?;
        let token = self.tokens.lock().unwrap().get(&url.url).cloned();
        let (stream, endpoint) = tokio::time::timeout(self.config.connect_timeout, self.open(&url))
            .await
            .map_err(|_| ConnectError::Timeout("connect"))??;
        let info = ConnectionInfo {
            url: url.url.clone(),
            endpoint,
            host: url.request_host.clone(),
            outgoing: true,
            secure: matches!(url.address, PeerAddress::Tcp { secure: true, .. }),
            local: matches!(url.address, PeerAddress::Unix(_)),
            socket,
        };
        tokio::time::timeout(
            self.config.handshake_timeout,
            self.handshake(stream, info, token.as_deref()),
        )
        .await
        .map_err(|_| ConnectError::Timeout("handshake"))?
    }

    /// The upgrade and the service handshake on a connected stream.
    pub async fn handshake(
        &self,
        mut stream: BoxStream,
        info: ConnectionInfo,
        token: Option<&str>,
    ) -> Result<Connection, ConnectError> {
        let key = generate_key();
        stream
            .write_all(&build_request(&info.host, token, &key))
            .await?;
        stream.flush().await?;

        let mut buffer = Vec::with_capacity(1024);
        let (reply, header_size) = loop {
            if let Some(parsed) = parse_reply(&buffer)? {
                break parsed;
            }
            if buffer.len() > MAX_REPLY_HEADER {
                return Err(ConnectError::BadHandshake(
                    "reply header too large".to_string(),
                ));
            }
            let mut chunk = [0u8; 2048];
            let n = stream.read(&mut chunk).await?;
            if n == 0 {
                return Err(ConnectError::BadHandshake(
                    "connection closed before the reply".to_string(),
                ));
            }
            buffer.extend_from_slice(&chunk[..n]);
        };
        let mut leftover = buffer.split_off(header_size);
        if let Err(e) = check_reply(&reply, &key) {
            return Err(match e {
                // What came with the refusal says why (the C++ services
                // answer with a short text): read the start of the body.
                ConnectError::Rejected { status, reason, .. } => {
                    let wanted = reply
                        .header("content-length")
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(0)
                        .min(512);
                    while leftover.len() < wanted {
                        let mut chunk = [0u8; 512];
                        match stream.read(&mut chunk).await {
                            Ok(n) if n > 0 => leftover.extend_from_slice(&chunk[..n]),
                            _ => break,
                        }
                    }
                    ConnectError::Rejected {
                        status,
                        reason,
                        body: String::from_utf8_lossy(&leftover[..leftover.len().min(wanted)])
                            .into_owned(),
                    }
                }
                e => e,
            });
        }

        let mut connection = Connection::from_upgraded(
            stream,
            leftover,
            Role::Client,
            info,
            self.config.link.clone(),
        )
        .await;
        if self.config.service_handshake {
            // `x-peers::onP2P`: the id first, then the host names.
            for message in self.service_handshake(connection.info.socket) {
                connection
                    .write_now(message.encode())
                    .await
                    .map_err(ConnectError::Link)?;
            }
        }
        Ok(connection)
    }

    /// The two service messages `x-peers` sends on a new connection.
    pub fn service_handshake(&self, socket: i32) -> [ServiceMessage; 2] {
        [
            ServiceMessage::Id(IdMessage {
                nodeId: self.config.node_id,
                connectionId: socket,
            }),
            ServiceMessage::Hostnames(HostnamesMessage {
                hosts: self
                    .config
                    .hosts
                    .iter()
                    .map(|h| h.as_str().into())
                    .collect(),
            }),
        ]
    }
}
