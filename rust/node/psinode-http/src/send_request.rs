//! `send_request.cpp`: the connector behind the native function
//! `socketOpen`: an outgoing HTTP request a node-local service makes.
//!
//! `x-http::sendRequest` and `x-http::websocket` call `socketOpen` with a
//! request, whether to use TLS, and (optionally) where to connect. The
//! node answers with a socket number at once ([`HttpClientSocket`], C++
//! `HttpClientSocket<Stream>`), and then, on the I/O thread:
//!
//! 1. connects: to the endpoint if one was given (an address, or the path
//!    of a unix socket), otherwise to the request's `Host` (resolved; port
//!    80 unless the host names one);
//! 2. writes the request as Beast serializes it: the request line, `Host`,
//!    `Content-Type` if the request has one, the request's headers in
//!    order, the body;
//! 3. reads one reply (a body up to the server's `max_request_size`).
//!
//! The reply is given to `x-http::recv(socket, packed HttpReply, 0)` when
//! the service takes it (the socket's `recv` flag, like a WebSocket
//! message). If the request was a WebSocket handshake and the reply
//! answers it, the socket is first replaced by a [`WebSocket`] with the
//! same number, and the connection goes on as one (client role): that is
//! how `x-peers` dials a peer. A failure at any step marks the socket for
//! closing (`Sockets::asyncClose`); the service hears of it through
//! `x-http::close`, which is `errP2P` for a peer connection.
//!
//! With `tls` the connection is TLS (`crate::tls::Connector`): the server
//! must prove to be the request's host by a certificate the node trusts.
//! One that does not fails like a connection that was refused, with a
//! warning that says why; nothing is sent in the clear instead.

use crate::handle_request::{call_close, proxy_service};
use crate::node::{Level, Node};
use crate::server::{websocket_session, BoxStream, Client};
use crate::websocket::{WebSocket, WsLink};
use psibase::{
    AccountNumber, Action, HttpClientSocketInfo, HttpHeader, HttpReply, HttpRequest, LocalEndpoint,
    MethodNumber, SocketEndpoint, SocketInfo, TLSInfo,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::Writer;
use psinode_native::db_mode::DbMode;
use psinode_native::socket::{CloseLock, Socket, SocketBase};
use psinode_native::transaction_context::TransactionContext;
use psinode_native::{Error, Result};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::oneshot;
use tokio_tungstenite::tungstenite::protocol::Role;

/// The arguments of `socketOpen`.
type Args = (HttpRequest, Option<TLSInfo>, Option<SocketEndpoint>);

/// How long a connection attempt may take. (The C++ leaves it to the
/// system: minutes for an address that does not answer.)
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// Where a request goes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// C++ `StringEndpoint`: a host and port to resolve.
    Name(String, u16),
    Address(std::net::SocketAddr),
    Local(Vec<u8>),
}

/// TLS for a connection: who makes it and who the server must prove to be.
struct Secure {
    connector: std::result::Result<std::sync::Arc<crate::tls::Connector>, String>,
    server_name: String,
}

/// A reply as it was read.
#[derive(Debug)]
struct ClientReply {
    status: u16,
    content_type: String,
    headers: Vec<(String, Vec<u8>)>,
    body: Vec<u8>,
}

/// C++ `HttpClientSocket<Stream>`.
pub struct HttpClientSocket {
    base: SocketBase,
    node: Weak<Node>,
    key: u64,
    saved_info: RefCell<HttpClientSocketInfo>,
    /// This is only set if the request looks like a websocket upgrade
    request: Option<HttpRequest>,
    /// The reply that waits for the service to take it (C++ `parser`).
    reply: RefCell<Option<ClientReply>>,
    /// Gives the connection its WebSocket; dropped, the connection ends.
    upgrade: RefCell<Option<oneshot::Sender<WsLink>>>,
}

fn header<'a>(headers: &'a [HttpHeader], name: &str) -> Option<&'a [u8]> {
    headers
        .iter()
        .find(|h| h.matches(name))
        .map(|h| h.value.as_bytes())
}

/// Whether a comma-separated header has `token` (C++ `headerContains`).
fn header_contains(headers: &[HttpHeader], name: &str, token: &str) -> bool {
    headers.iter().filter(|h| h.matches(name)).any(|h| {
        h.value
            .as_bytes()
            .split(|b| *b == b',')
            .any(|part| part.trim_ascii().eq_ignore_ascii_case(token.as_bytes()))
    })
}

/// 16 bytes of base64 (C++ `validateBase64`, as far as a key goes).
fn is_websocket_key(key: &[u8]) -> bool {
    key.len() == 24
        && key[22..] == *b"=="
        && key[..22]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'+' || *b == b'/')
}

/// C++ `requestKey`: the key of a request that asks for a WebSocket.
fn request_key(request: &HttpRequest) -> Option<&[u8]> {
    if request.method != "GET"
        || !header_contains(&request.headers, "upgrade", "websocket")
        || !header_contains(&request.headers, "connection", "upgrade")
    {
        return None;
    }
    let key = header(&request.headers, "Sec-WebSocket-Key")?;
    if !is_websocket_key(key) {
        return None;
    }
    (header(&request.headers, "Sec-WebSocket-Version") == Some(b"13")).then_some(key)
}

/// C++ `isWebSocketHandshake(request, reply)`: the reply is the handshake
/// that answers the request. (No extension is offered: `do_write` removes
/// them from the request.)
fn is_websocket_handshake(request: &HttpRequest, reply: &HttpReply) -> bool {
    let Some(key) = request_key(request) else {
        return false;
    };
    if reply.status != 101
        || !header(&reply.headers, "upgrade").is_some_and(|v| v.eq_ignore_ascii_case(b"websocket"))
        || !header(&reply.headers, "connection").is_some_and(|v| v.eq_ignore_ascii_case(b"upgrade"))
    {
        return false;
    }
    let accept = tokio_tungstenite::tungstenite::handshake::derive_accept_key(key);
    if header(&reply.headers, "Sec-WebSocket-Accept") != Some(accept.as_bytes()) {
        return false;
    }
    // Check that the subprotocol is valid if it exists
    if let Some(protocol) = header(&reply.headers, "Sec-WebSocket-Protocol") {
        let offered = request
            .headers
            .iter()
            .filter(|h| h.matches("Sec-WebSocket-Protocol"))
            .flat_map(|h| h.value.as_bytes().split(|b| *b == b','))
            .any(|p| p.trim_ascii() == protocol);
        if !offered {
            return false;
        }
    }
    // No extension was offered, so none can be accepted.
    header(&reply.headers, "Sec-WebSocket-Extensions").is_none()
}

/// C++ `split_port`: a host and the port after it, if it names one.
fn split_port(host: &str) -> (&str, Option<&str>) {
    if let Some(rest) = host.strip_prefix('[') {
        // [v6]:port
        return match rest.find(']') {
            Some(end) => (&rest[..end], rest[end + 1..].strip_prefix(':')),
            None => (host, None),
        };
    }
    match host.rfind(':') {
        Some(pos)
            if !host[pos + 1..].is_empty()
                && host[pos + 1..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            (&host[..pos], Some(&host[pos + 1..]))
        }
        _ => (host, None),
    }
}

/// Where the request goes and, for TLS, who the server must prove to be:
/// the request's host without its port (C++ `dispatch_tls`), also when the
/// connection is made to an address that was given.
fn target_of(
    host: &str,
    tls: bool,
    endpoint: &Option<SocketEndpoint>,
) -> Result<(Target, Option<String>)> {
    let (name, port) = split_port(host);
    let server_name = tls.then(|| name.to_string());
    let target = match endpoint {
        None => {
            let port = match port {
                Some(port) => port.parse().map_err(|_| Error::msg("Invalid port"))?,
                None if tls => 443,
                None => 80,
            };
            Target::Name(name.to_string(), port)
        }
        Some(SocketEndpoint::IPV4Endpoint(e)) => {
            Target::Address((std::net::Ipv4Addr::from(e.address.bytes), e.port).into())
        }
        Some(SocketEndpoint::IPV6Endpoint(e)) => {
            Target::Address(std::net::SocketAddr::V6(std::net::SocketAddrV6::new(
                std::net::Ipv6Addr::from(e.address.bytes),
                e.port,
                0,
                e.address.zone,
            )))
        }
        Some(SocketEndpoint::LocalEndpoint(e)) => {
            if tls {
                return Err(Error::msg("Local socket does not support TLS"));
            }
            Target::Local(e.path.as_bytes().to_vec())
        }
    };
    Ok((target, server_name))
}

/// The request as Beast writes it (`do_write`): fields in the order they
/// were set, a field whose name is there already beside it.
fn serialize_request(request: &HttpRequest) -> Vec<u8> {
    let mut fields: Vec<(&str, &[u8])> = vec![("Host", request.host.as_bytes())];
    if !request.contentType.is_empty() {
        fields.push(("Content-Type", request.contentType.as_bytes()));
    }
    for h in &request.headers {
        let same = fields
            .iter()
            .rposition(|(name, _)| name.eq_ignore_ascii_case(&h.name));
        match same {
            Some(pos) => fields.insert(pos + 1, (&h.name, h.value.as_bytes())),
            None => fields.push((&h.name, h.value.as_bytes())),
        }
    }
    let mut out = Vec::with_capacity(256 + request.body.len());
    out.extend_from_slice(request.method.as_bytes());
    out.push(b' ');
    out.extend_from_slice(request.target.as_bytes());
    out.extend_from_slice(b" HTTP/1.1\r\n");
    for (name, value) in fields {
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(b": ");
        out.extend_from_slice(value);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(&request.body);
    out
}

/// The connector: C++ `send_request` as `socketOpen` calls it. Makes the
/// socket, gives it to `add`, and starts the connection.
pub fn send_request(
    node: &Rc<Node>,
    args: &[u8],
    add: &mut dyn FnMut(&Rc<dyn Socket>) -> Result<()>,
) -> Result<()> {
    let (mut request, tls, endpoint): Args =
        psio::from_pssz(args).map_err(|_| Error::msg("Malformed arguments to socketOpen"))?;
    // (C++ `Sockets::add` of a socket set that was shut down.)
    if node.closing.get() {
        return Err(Error::msg("Shutting down"));
    }
    let (target, server_name) = target_of(&request.host, tls.is_some(), &endpoint)?;
    // The connecting side of TLS, made at the first such request. If it
    // cannot be made (no certificate to trust), the connection fails with
    // that as its reason.
    let secure = server_name.map(|server_name| Secure {
        connector: node
            .config
            .tls_connector
            .get_or_init(|| crate::tls::Connector::new(&node.config.tls_trustfiles))
            .clone(),
        server_name,
    });
    let handshake = request_key(&request).is_some();
    if handshake {
        // TODO: pass through any extensions that we recognize
        request
            .headers
            .retain(|h| !h.matches("Sec-WebSocket-Extensions"));
    }
    let bytes = serialize_request(&request);
    let key = node.next_websocket.get();
    node.next_websocket.set(key + 1);
    let (upgrade_tx, upgrade_rx) = oneshot::channel();
    let what = format!(
        "{} {}{}",
        request.method,
        request.host,
        String::from_utf8_lossy(request.target.as_bytes())
    );
    let socket = Rc::new(HttpClientSocket {
        base: SocketBase::new(),
        node: Rc::downgrade(node),
        key,
        saved_info: RefCell::new(HttpClientSocketInfo {
            endpoint: None,
            tls: None,
        }),
        request: handshake.then_some(request),
        reply: RefCell::new(None),
        upgrade: RefCell::new(Some(upgrade_tx)),
    });
    add(&(socket.clone() as Rc<dyn Socket>))?;
    node.clients.borrow_mut().insert(key, socket);
    node.log(Level::Debug, &format!("Sending HTTP request: {what}"));
    let max_body = node.config.limits.max_request_size as usize;
    // A node that has no key yet connects to nobody (`psinode/VAULT.md`,
    // section 8): the connection fails as one that could not be made, and
    // whoever asked tries again as it does then (x-peers, by its timer).
    let no_key = node.system.vault_gate.closed();
    node.spawn_client(Box::new(move |client: &Client| {
        client.spawn(move |shared| async move {
            let executor = shared.executor.clone();
            if no_key {
                executor.post(Box::new(move |node| {
                    on_error(node, key, &what, psinode_vault::Gate::CLOSED)
                }));
                return;
            }
            let is_secure = secure.is_some();
            match exchange(&target, secure.as_ref(), &bytes, max_body).await {
                Ok((stream, endpoint, reply, rest)) => {
                    let posted = executor.post(Box::new(move |node| {
                        on_reply(node, key, endpoint, is_secure, reply)
                    }));
                    if !posted {
                        return;
                    }
                    // A WebSocket, if the service's socket became one; the
                    // connection ends when the socket does.
                    if let Ok(link) = upgrade_rx.await {
                        websocket_session(stream, rest, link, shared, Role::Client).await;
                    }
                }
                Err(e) => {
                    executor.post(Box::new(move |node| on_error(node, key, &what, &e)));
                }
            }
        });
    }));
    Ok(())
}

/// Connects, writes the request and reads one reply. Gives back the
/// connection, the peer's address, the reply, and what was read after it.
async fn exchange(
    target: &Target,
    secure: Option<&Secure>,
    request: &[u8],
    max_body: usize,
) -> std::result::Result<(BoxStream, Option<SocketEndpoint>, ClientReply, Vec<u8>), String> {
    let (mut stream, endpoint): (BoxStream, Option<SocketEndpoint>) = match target {
        Target::Local(path) => {
            use std::os::unix::ffi::OsStrExt;
            let path = std::path::Path::new(std::ffi::OsStr::from_bytes(path));
            let stream =
                tokio::time::timeout(CONNECT_TIMEOUT, tokio::net::UnixStream::connect(path))
                    .await
                    .map_err(|_| "connection timed out".to_string())?
                    .map_err(|e| e.to_string())?;
            let endpoint = SocketEndpoint::LocalEndpoint(LocalEndpoint {
                path: path.as_os_str().as_bytes().to_vec().into(),
            });
            (Box::new(stream), Some(endpoint))
        }
        Target::Address(_) | Target::Name(..) => {
            let connecting = async {
                match target {
                    Target::Address(addr) => tokio::net::TcpStream::connect(addr).await,
                    Target::Name(host, port) => {
                        tokio::net::TcpStream::connect((host.as_str(), *port)).await
                    }
                    _ => unreachable!(),
                }
            };
            let stream = tokio::time::timeout(CONNECT_TIMEOUT, connecting)
                .await
                .map_err(|_| "connection timed out".to_string())?
                .map_err(|e| e.to_string())?;
            let _ = stream.set_nodelay(true);
            let endpoint = stream.peer_addr().ok().map(crate::server::tcp_endpoint);
            match secure {
                None => (Box::new(stream), endpoint),
                Some(secure) => {
                    let connector = secure.connector.as_ref().map_err(|e| e.clone())?;
                    let handshake = connector.connect(&secure.server_name, stream);
                    let stream = tokio::time::timeout(CONNECT_TIMEOUT, handshake)
                        .await
                        .map_err(|_| "TLS handshake timed out".to_string())??;
                    (stream, endpoint)
                }
            }
        }
    };
    stream
        .write_all(request)
        .await
        .map_err(|_| "Failed to send request".to_string())?;
    stream
        .flush()
        .await
        .map_err(|_| "Failed to send request".to_string())?;
    let failed = |e: String| format!("Failed to read HTTP response: {e}");

    // The head.
    let mut buffer = Vec::with_capacity(4096);
    let (status, fields, head_len) = loop {
        let mut headers = [httparse::EMPTY_HEADER; 128];
        let mut response = httparse::Response::new(&mut headers);
        match response.parse(&buffer) {
            Ok(httparse::Status::Complete(size)) => {
                let fields: Vec<(String, Vec<u8>)> = response
                    .headers
                    .iter()
                    .map(|h| (h.name.to_string(), h.value.trim_ascii().to_vec()))
                    .collect();
                break (response.code.unwrap_or(0), fields, size);
            }
            Ok(httparse::Status::Partial) => {}
            Err(e) => return Err(failed(e.to_string())),
        }
        if buffer.len() > 1024 * 1024 {
            return Err(failed("header limit exceeded".into()));
        }
        buffer.reserve(4096);
        match stream.read_buf(&mut buffer).await {
            Ok(0) => return Err(failed("end of stream".into())),
            Ok(_) => {}
            Err(e) => return Err(failed(e.to_string())),
        }
    };
    let mut rest = buffer.split_off(head_len);
    let field = |name: &str| {
        fields
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_slice())
    };
    // HttpReply::contentType is declared UTF-8; the service that receives
    // the reply would refuse anything else.
    let content_type = match std::str::from_utf8(field("content-type").unwrap_or_default()) {
        Ok(text) => text.to_string(),
        Err(_) => return Err(failed("Content-Type is not valid UTF-8".into())),
    };

    // The body.
    let chunked = field("transfer-encoding").is_some_and(|v| {
        v.rsplit(|b| *b == b',')
            .next()
            .is_some_and(|last| last.trim_ascii().eq_ignore_ascii_case(b"chunked"))
    });
    let mut body = Vec::new();
    if (100..200).contains(&status) || status == 204 || status == 304 {
        // No body; what follows a 101 is the next protocol's.
    } else if chunked {
        let mut pos = 0;
        loop {
            // A chunk's size line.
            let line_end = loop {
                if let Some(at) = rest[pos..].windows(2).position(|w| w == b"\r\n") {
                    break pos + at;
                }
                if stream
                    .read_buf(&mut rest)
                    .await
                    .map_err(|e| failed(e.to_string()))?
                    == 0
                {
                    return Err(failed("partial message".into()));
                }
            };
            let line = std::str::from_utf8(&rest[pos..line_end])
                .map_err(|_| failed("bad chunk".into()))?;
            let size = usize::from_str_radix(line.split(';').next().unwrap_or("").trim(), 16)
                .map_err(|_| failed("bad chunk".into()))?;
            pos = line_end + 2;
            if body.len() + size > max_body {
                return Err(failed("body limit exceeded".into()));
            }
            while rest.len() < pos + size + 2 {
                if stream
                    .read_buf(&mut rest)
                    .await
                    .map_err(|e| failed(e.to_string()))?
                    == 0
                {
                    return Err(failed("partial message".into()));
                }
            }
            body.extend_from_slice(&rest[pos..pos + size]);
            pos += size + 2;
            if size == 0 {
                // (Trailers are not expected; the last chunk's line end
                // was taken above.)
                break;
            }
        }
        rest.drain(..pos.min(rest.len()));
    } else if let Some(length) = field("content-length") {
        let length: usize = std::str::from_utf8(length)
            .ok()
            .and_then(|t| t.parse().ok())
            .ok_or_else(|| failed("bad Content-Length".into()))?;
        if length > max_body {
            return Err(failed("body limit exceeded".into()));
        }
        while rest.len() < length {
            if stream
                .read_buf(&mut rest)
                .await
                .map_err(|e| failed(e.to_string()))?
                == 0
            {
                return Err(failed("partial message".into()));
            }
        }
        body = rest.drain(..length).collect();
    } else {
        // Until the server closes.
        loop {
            if rest.len() > max_body {
                return Err(failed("body limit exceeded".into()));
            }
            match stream.read_buf(&mut rest).await {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) => return Err(failed(e.to_string())),
            }
        }
        body = std::mem::take(&mut rest);
    }
    Ok((
        stream,
        endpoint,
        ClientReply {
            status,
            content_type,
            headers: fields,
            body,
        },
        rest,
    ))
}

fn find(node: &Node, key: u64) -> Option<Rc<HttpClientSocket>> {
    node.clients.borrow().get(&key).cloned()
}

/// The reply has been read (C++ `do_read`'s handler).
fn on_reply(
    node: &Rc<Node>,
    key: u64,
    endpoint: Option<SocketEndpoint>,
    secure: bool,
    reply: ClientReply,
) {
    node.work.count(crate::node::Work::ClientReplies);
    let Some(socket) = find(node, key) else {
        return;
    };
    // (C++ sets these when the connection is made.)
    socket.saved_info.borrow_mut().tls = secure.then_some(TLSInfo {});
    socket.saved_info.borrow_mut().endpoint = endpoint;
    *socket.reply.borrow_mut() = Some(reply);
    let lock = node.sockets.lock_recv(&*socket);
    if lock.is_held() {
        socket.do_recv(node, lock);
    }
    // Otherwise the service has not asked for the reply: `on_lock` when it
    // does.
    node.drain_local();
}

/// The connection failed (C++ `do_error`).
fn on_error(node: &Rc<Node>, key: u64, what: &str, error: &str) {
    node.work.count(crate::node::Work::ClientReplies);
    let Some(socket) = find(node, key) else {
        return;
    };
    node.log(Level::Warning, &format!("{what}: {error}"));
    let socket: Rc<dyn Socket> = socket;
    node.sockets.async_close(&socket);
    node.drain_local();
}

impl HttpClientSocket {
    /// C++ `HttpClientSocket::do_recv`: `x-http::recv` with the reply. Must
    /// hold the auto close lock before calling this.
    fn do_recv(self: &Rc<Self>, node: &Rc<Node>, lock: CloseLock) {
        let Some(reply) = self.reply.borrow_mut().take() else {
            return;
        };
        let reply = HttpReply {
            status: reply.status,
            contentType: reply.content_type,
            body: reply.body,
            headers: reply
                .headers
                .into_iter()
                .map(|(name, value)| HttpHeader {
                    name,
                    value: value.into(),
                })
                .collect(),
        };
        let status = reply.status;
        let result = (|| -> Result<()> {
            let bc = BlockContext::new(
                &node.system,
                node.system.shared_database.get_head(),
                node.writer.clone(),
                true,
            )?;
            bc.start(None, AccountNumber::default(), 0, 0)?;
            node.sockets.write_info(&node.writer, &**self)?;
            // No trace is kept of a reply's handling: nobody is given it.
            let tc = TransactionContext::untraced(
                &bc,
                Rc::new(psibase::SignedTransaction::default()),
                DbMode::rpc(),
            );
            node.sockets.set_owner(lock, &tc.owned_sockets);
            let action = Action {
                sender: AccountNumber::default(),
                service: proxy_service(),
                method: MethodNumber::default(),
                rawData: psio::to_pssz(&(self.base.id.get(), psio::to_pssz(&reply), 0u32)),
            };
            if self
                .request
                .as_ref()
                .is_some_and(|request| is_websocket_handshake(request, &reply))
            {
                // The connection is a WebSocket from here on: a new socket
                // with this one's number, before the service hears of it.
                let cl = node.sockets.lock_close(&**self);
                let upgrade = self.upgrade.borrow_mut().take();
                if let (true, Some(upgrade)) = (cl.is_held(), upgrade) {
                    let info = self.saved_info.borrow().clone();
                    // C++ `toWebSocketInfo(HttpClientSocketInfo&&)`
                    let (socket, link) = WebSocket::new(node, info.endpoint, info.tls, cl);
                    node.sockets
                        .replace(&node.writer, &**self, socket as Rc<dyn Socket>)?;
                    node.clients.borrow_mut().remove(&self.key);
                    let _ = upgrade.send(link);
                }
            }
            let result = tc.exec_export(psizam::engine::EntryPoint::Recv, action);
            if result.is_err() {
                tc.set_failed();
            }
            result
        })();
        match result {
            Ok(()) => node.log(Level::Info, &format!("Received HTTP reply: {status}")),
            Err(e) => node.log(Level::Warning, &format!("x-http::recv failed: {e}")),
        }
        node.drain_local();
    }
}

impl Socket for HttpClientSocket {
    fn base(&self) -> &SocketBase {
        &self.base
    }
    fn can_auto_close(&self) -> bool {
        true
    }
    fn info(&self) -> SocketInfo {
        SocketInfo::HttpClientSocketInfo(self.saved_info.borrow().clone())
    }
    fn send(self: Rc<Self>, _writer: &Writer, _data: &[u8], _flags: u32) -> Result<()> {
        Err(Error::msg(
            "Cannot send additional requests through a client socket",
        ))
    }
    fn on_close(self: Rc<Self>, _message: Option<String>) {
        let Some(node) = self.node.upgrade() else {
            return;
        };
        node.post_local(Box::new(move |node| {
            call_close(node, &*self);
            // The connection ends with the socket.
            self.upgrade.borrow_mut().take();
            node.clients.borrow_mut().remove(&self.key);
        }));
    }
    fn on_lock(self: Rc<Self>, lock: CloseLock) {
        let Some(node) = self.node.upgrade() else {
            return;
        };
        node.post_local(Box::new(move |node| self.do_recv(node, lock)));
    }
    fn abandon(&self) {
        self.upgrade.borrow_mut().take();
        self.reply.borrow_mut().take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(headers: &[(&str, &str)]) -> HttpRequest {
        HttpRequest {
            host: "x-peers.psibase.localhost".into(),
            method: "GET".into(),
            target: "/p2p".into(),
            contentType: String::new(),
            headers: headers.iter().map(|(n, v)| HttpHeader::new(n, v)).collect(),
            body: Vec::new(),
        }
    }

    const UPGRADE: [(&str, &str); 4] = [
        ("Connection", "Upgrade"),
        ("Upgrade", "websocket"),
        ("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ=="),
        ("Sec-WebSocket-Version", "13"),
    ];

    /// The bytes a C++ node writes for `x-peers`' handshake (the capture of
    /// `psinode-net`'s connector test: `Host`, then the four fields
    /// `x-http::websocket` adds, in its order).
    #[test]
    fn the_handshake_request_is_the_one_a_cpp_node_writes() {
        assert_eq!(
            String::from_utf8(serialize_request(&request(&UPGRADE))).unwrap(),
            "GET /p2p HTTP/1.1\r\nHost: x-peers.psibase.localhost\r\nConnection: Upgrade\r\n\
             Upgrade: websocket\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
             Sec-WebSocket-Version: 13\r\n\r\n"
        );
        let mut with_token = vec![("Authorization", "Bearer t")];
        with_token.extend_from_slice(&UPGRADE);
        assert!(String::from_utf8(serialize_request(&request(&with_token)))
            .unwrap()
            .starts_with("GET /p2p HTTP/1.1\r\nHost: x-peers.psibase.localhost\r\nAuthorization: Bearer t\r\nConnection: Upgrade\r\n"));
    }

    #[test]
    fn a_handshake_reply_must_answer_the_request() {
        let req = request(&UPGRADE);
        let reply = |status: u16, accept: &str| HttpReply {
            status,
            contentType: String::new(),
            body: Vec::new(),
            headers: vec![
                HttpHeader::new("Upgrade", "websocket"),
                HttpHeader::new("Connection", "upgrade"),
                HttpHeader::new("Sec-WebSocket-Accept", accept),
            ],
        };
        // RFC 6455, 1.3
        assert!(is_websocket_handshake(
            &req,
            &reply(101, "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")
        ));
        assert!(!is_websocket_handshake(
            &req,
            &reply(200, "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")
        ));
        assert!(!is_websocket_handshake(
            &req,
            &reply(101, "s3pPLMBiTxaQ9kYGzzhZRbK+xOx=")
        ));
        // Not a handshake request: no version.
        assert!(!is_websocket_handshake(
            &request(&UPGRADE[..3]),
            &reply(101, "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")
        ));
        assert!(request_key(&request(&[])).is_none());
    }

    /// One exchange with a server that answers `reply` and then closes
    /// (or, with `hold`, keeps the connection open).
    fn exchange_with(
        reply: &'static [u8],
        hold: bool,
        max_body: usize,
    ) -> std::result::Result<(ClientReply, Vec<u8>), String> {
        use std::io::{Read, Write};
        let dir = tempfile::Builder::new()
            .prefix("psinode-rs-http-c")
            .tempdir_in("/tmp")
            .unwrap();
        let path = dir.path().join("s");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap();
            assert!(buf[..n].starts_with(b"GET /x HTTP/1.1\r\nHost: h\r\n"));
            stream.write_all(reply).unwrap();
            if hold {
                let _ = done_rx.recv_timeout(Duration::from_secs(20));
            }
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let target = Target::Local(path.to_str().unwrap().as_bytes().to_vec());
        let result = runtime.block_on(async {
            tokio::time::timeout(
                Duration::from_secs(20),
                exchange(
                    &target,
                    None,
                    b"GET /x HTTP/1.1\r\nHost: h\r\n\r\n",
                    max_body,
                ),
            )
            .await
            .expect("the exchange ends")
        });
        let _ = done_tx.send(());
        server.join().unwrap();
        result.map(|(_, endpoint, reply, rest)| {
            assert!(matches!(endpoint, Some(SocketEndpoint::LocalEndpoint(_))));
            (reply, rest)
        })
    }

    fn fixture(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/tls")
            .join(name)
    }

    /// One exchange with a server at 127.0.0.1 that speaks TLS with the
    /// certificate of `tests/data/tls` (for `node.example` and
    /// `psibase.localhost`, of the test CA), or plainly if `plain`.
    fn secure_exchange(
        trust: &[std::path::PathBuf],
        server_name: &str,
        plain: bool,
    ) -> std::result::Result<Vec<u8>, String> {
        use crate::server::TlsAcceptor;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let acceptor =
                crate::tls::Acceptor::from_pem_files(&fixture("cert.pem"), &fixture("key.pem"))
                    .unwrap();
            let server = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                let mut stream: BoxStream = if plain {
                    Box::new(stream)
                } else {
                    match acceptor.accept(stream).await {
                        Ok(stream) => stream,
                        // (the client gave up on the certificate)
                        Err(_) => return,
                    }
                };
                let mut buf = [0u8; 4096];
                if stream.read(&mut buf).await.unwrap_or(0) == 0 {
                    return;
                }
                let _ = stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nsecure")
                    .await;
                let _ = stream.flush().await;
            });
            let secure = Secure {
                connector: crate::tls::Connector::new(trust),
                server_name: server_name.to_string(),
            };
            let result = tokio::time::timeout(
                Duration::from_secs(20),
                exchange(
                    &Target::Address(address),
                    Some(&secure),
                    b"GET /x HTTP/1.1\r\nHost: h\r\n\r\n",
                    100,
                ),
            )
            .await
            .expect("the exchange ends");
            let _ = server.await;
            result.map(|(_, _, reply, _)| reply.body)
        })
    }

    #[test]
    fn a_tls_request_is_made_to_a_server_that_proves_who_it_is() {
        let ca = [fixture("ca.pem")];
        // The certificate is of a trusted authority and for the host asked
        assert_eq!(
            secure_exchange(&ca, "node.example", false).unwrap(),
            b"secure"
        );
        assert_eq!(
            secure_exchange(&ca, "x-peers.psibase.localhost", false).unwrap(),
            b"secure"
        );
        // For another host: refused, in words
        let wrong = secure_exchange(&ca, "elsewhere.example", false).unwrap_err();
        assert!(
            wrong.starts_with("TLS handshake with elsewhere.example failed: "),
            "{wrong}"
        );
        // Of an authority the node does not trust (the system's store has
        // no test CA; if this machine has no store at all, that is the
        // reason given): refused, and nothing is sent
        let untrusted = secure_exchange(&[], "node.example", false).unwrap_err();
        assert!(
            untrusted.starts_with("TLS handshake with node.example failed: ")
                || untrusted.starts_with("set_default_verify_paths: "),
            "{untrusted}"
        );
        // A server that does not speak TLS: refused; the request is not
        // sent in the clear
        let plain = secure_exchange(&ca, "node.example", true).unwrap_err();
        assert!(
            plain.starts_with("TLS handshake with node.example failed: "),
            "{plain}"
        );
        // A trust file that cannot be used says which
        let missing = secure_exchange(&[fixture("none.pem")], "node.example", false).unwrap_err();
        assert!(missing.starts_with("load_verify_file: "), "{missing}");
        assert!(missing.contains("none.pem"), "{missing}");
    }

    #[test]
    fn replies_are_read_as_http_says() {
        // Content-Length, on a connection the server keeps open.
        let (reply, rest) = exchange_with(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\nX-A: 1\r\n\r\nhello", true, 100).unwrap();
        assert_eq!(
            (
                reply.status,
                reply.content_type.as_str(),
                reply.body.as_slice()
            ),
            (200, "text/plain", &b"hello"[..])
        );
        assert_eq!(reply.headers.len(), 3);
        assert!(rest.is_empty());
        // Chunked.
        let (reply, _) = exchange_with(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n4;x=y\r\ndefg\r\n0\r\n\r\n",
            true,
            100,
        )
        .unwrap();
        assert_eq!(reply.body, b"abcdefg");
        // Neither: until the server closes.
        let (reply, _) =
            exchange_with(b"HTTP/1.1 404 Not Found\r\n\r\nnot here", false, 100).unwrap();
        assert_eq!(
            (reply.status, reply.body.as_slice()),
            (404, &b"not here"[..])
        );
        // A 101 has no body: what follows it is the next protocol's.
        let (reply, rest) = exchange_with(
            b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n\x82\x01\x40",
            true,
            100,
        )
        .unwrap();
        assert_eq!(
            (reply.status, reply.body.len(), rest.as_slice()),
            (101, 0, &b"\x82\x01\x40"[..])
        );
        // A body over the limit, a reply that ends early, and a
        // Content-Type that is not UTF-8 are failed reads.
        let over = exchange_with(
            b"HTTP/1.1 200 OK\r\nContent-Length: 101\r\n\r\n",
            false,
            100,
        )
        .unwrap_err();
        assert_eq!(over, "Failed to read HTTP response: body limit exceeded");
        let short = exchange_with(
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc",
            false,
            100,
        )
        .unwrap_err();
        assert_eq!(short, "Failed to read HTTP response: partial message");
        let none = exchange_with(b"", false, 100).unwrap_err();
        assert_eq!(none, "Failed to read HTTP response: end of stream");
        let latin = exchange_with(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/\xff\r\nContent-Length: 0\r\n\r\n",
            false,
            100,
        )
        .unwrap_err();
        assert_eq!(
            latin,
            "Failed to read HTTP response: Content-Type is not valid UTF-8"
        );
    }

    #[test]
    fn where_a_request_goes() {
        assert_eq!(
            split_port("x-peers.psibase.localhost:8080"),
            ("x-peers.psibase.localhost", Some("8080"))
        );
        assert_eq!(
            split_port("x-peers.psibase.localhost"),
            ("x-peers.psibase.localhost", None)
        );
        assert_eq!(split_port("[::1]:8080"), ("::1", Some("8080")));
        assert_eq!(
            target_of("x-peers.psibase.localhost:8080", false, &None).unwrap(),
            (Target::Name("x-peers.psibase.localhost".into(), 8080), None)
        );
        assert_eq!(
            target_of("example.com", false, &None).unwrap(),
            (Target::Name("example.com".into(), 80), None)
        );
        // With TLS: port 443 unless one is named, and the server must
        // prove to be the host, without the port, also at a given address
        assert_eq!(
            target_of("example.com", true, &None).unwrap(),
            (
                Target::Name("example.com".into(), 443),
                Some("example.com".into())
            )
        );
        assert_eq!(
            target_of("example.com:8443", true, &None).unwrap(),
            (
                Target::Name("example.com".into(), 8443),
                Some("example.com".into())
            )
        );
        let address = Some(SocketEndpoint::IPV4Endpoint(psibase::IPV4Endpoint {
            address: psibase::IPV4Address {
                bytes: [127, 0, 0, 1],
            },
            port: 9,
        }));
        assert_eq!(
            target_of("example.com:8443", true, &address).unwrap(),
            (
                Target::Address("127.0.0.1:9".parse().unwrap()),
                Some("example.com".into())
            )
        );
        let local = Some(SocketEndpoint::LocalEndpoint(LocalEndpoint {
            path: "/tmp/s".into(),
        }));
        assert_eq!(
            target_of("x", false, &local).unwrap(),
            (Target::Local(b"/tmp/s".to_vec()), None)
        );
        assert!(target_of("x", true, &local).is_err());
    }
}
