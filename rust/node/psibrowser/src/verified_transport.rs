//! A private HTTPS origin for one verified WebKit profile. This is an origin
//! server, not a forwarding proxy. Only the reserved network and its direct
//! child hosts are reachable. No DNS lookup, remote socket or fallback route.
//! The caller supplies verified files and explicitly handles dynamic requests.
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, Weak,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

pub struct Request {
    /// Lowercase host without the port. CONNECT, TLS SNI and Host agree.
    pub host: String,
    pub method: String,
    /// Origin-form path including the original query.
    pub target: String,
    /// Lowercase names, in wire order. No transport or proxy credentials.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

struct Pin {
    root: String,
    port: u16,
    certificate: Vec<u8>,
}

impl Pin {
    fn accepts(&self, host: &str) -> bool {
        host == self.root
            || host
                .strip_suffix(&self.root)
                .and_then(|s| s.strip_suffix('.'))
                .is_some_and(label)
    }
}

fn label(s: &str) -> bool {
    (1..=63).contains(&s.len())
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

type Callback = dyn Fn(Request) -> Response + Send + Sync;
struct Server {
    pin: Arc<Pin>,
    config: Arc<rustls::ServerConfig>,
    dispatch: Box<Callback>,
    running: AtomicBool,
    clients: Mutex<Vec<Weak<TcpStream>>>,
}

/// Keep this alive until the WebKit profile closes. A new profile gets a
/// different in-memory identity. Nothing is installed in a system trust store.
pub struct Transport {
    address: SocketAddr,
    server: Arc<Server>,
    listener: Option<JoinHandle<()>>,
}

pub fn start(
    root: &str,
    port: u16,
    dispatch: impl Fn(Request) -> Response + Send + Sync + 'static,
) -> Result<Transport, String> {
    if port == 0 || !root.strip_suffix(".pside.test").is_some_and(label) {
        return Err("Expected a private <network>.pside.test origin and port".into());
    }
    let id = rcgen::generate_simple_self_signed(vec![root.to_owned(), format!("*.{root}")])
        .map_err(|e| e.to_string())?;
    let cert = id.cert.der().clone();
    let pin = Arc::new(Pin {
        root: root.into(),
        port,
        certificate: cert.to_vec(),
    });
    let key = rustls::pki_types::PrivatePkcs8KeyDer::from(id.signing_key.serialize_der());
    let mut tls = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| e.to_string())?
    .with_no_client_auth()
    .with_single_cert(vec![cert], key.into())
    .map_err(|e| e.to_string())?;
    tls.alpn_protocols = vec![b"http/1.1".to_vec()];
    let server = Arc::new(Server {
        pin,
        config: Arc::new(tls),
        dispatch: Box::new(dispatch),
        running: AtomicBool::new(true),
        clients: Mutex::new(Vec::new()),
    });
    let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
    let address = socket.local_addr().map_err(|e| e.to_string())?;
    let state = server.clone();
    let listener = thread::Builder::new()
        .name("verified-home".into())
        .spawn(move || {
            for stream in socket.incoming() {
                if !state.running.load(Ordering::Acquire) {
                    break;
                }
                let Ok(stream) = stream else { break };
                let stream = Arc::new(stream);
                let mut open = state.clients.lock().unwrap();
                open.retain(|s| s.strong_count() != 0);
                if open.len() >= 96 {
                    continue;
                }
                open.push(Arc::downgrade(&stream));
                drop(open);
                let handle = state.clone();
                let _ = thread::Builder::new()
                    .name("verified-request".into())
                    .spawn(move || {
                        let _ = serve(&stream, &handle);
                    });
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Transport {
        address,
        server,
        listener: Some(listener),
    })
}

impl Drop for Transport {
    fn drop(&mut self) {
        self.server.running.store(false, Ordering::Release);
        // Wake the listener without polling when the window is idle.
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_millis(250));
        if let Some(thread) = self.listener.take() {
            let _ = thread.join();
        }
        for socket in self
            .server
            .clients
            .lock()
            .unwrap()
            .iter()
            .filter_map(Weak::upgrade)
        {
            let _ = socket.shutdown(Shutdown::Both);
        }
    }
}

const MAX_HEAD: usize = 64 * 1024;
const MAX_BODY: usize = 16 * 1024 * 1024;
fn bad() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

// Do not read any of a pipelined TLS ClientHello into the proxy parser.
fn head(input: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut buf = Vec::with_capacity(512);
    let mut byte = [0u8];
    while !buf.ends_with(b"\r\n\r\n") {
        if buf.len() == MAX_HEAD {
            return Err(bad());
        }
        input.read_exact(&mut byte)?;
        buf.push(byte[0]);
    }
    Ok(buf)
}

fn connect_host(head: &[u8], pin: &Pin) -> Option<String> {
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut req = httparse::Request::new(&mut headers);
    if !req.parse(head).ok()?.is_complete() || req.method != Some("CONNECT") {
        return None;
    }
    let (host, port) = req.path?.rsplit_once(':')?;
    let host = host.to_ascii_lowercase();
    (port == pin.port.to_string() && pin.accepts(&host)).then_some(host)
}

fn serve(stream: &TcpStream, server: &Server) -> io::Result<()> {
    let mut socket = stream;
    socket.set_nodelay(true)?;
    socket.set_read_timeout(Some(Duration::from_secs(20)))?;
    socket.set_write_timeout(Some(Duration::from_secs(30)))?;
    let Some(host) = connect_host(&head(&mut socket)?, &server.pin) else {
        return socket.write_all(
            b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
        );
    };
    socket.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")?;
    let mut tls = rustls::ServerConnection::new(server.config.clone()).map_err(|_| bad())?;
    while tls.is_handshaking() {
        tls.complete_io(&mut socket)?;
    }
    if !tls
        .server_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(&host))
    {
        return Err(bad());
    }
    let mut input = BufReader::new(rustls::StreamOwned::new(tls, socket));
    // Reuse authenticated connections for scripts and the SDK. Every
    // request is still checked independently against the tunnel identity.
    for index in 0..128 {
        let (req, keep) = match request(&mut input, &host, server.pin.port) {
            Ok(req) => req,
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                input.get_mut().write_all(
                    b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
                )?;
                break;
            }
            Err(e) => return Err(e),
        };
        if !server.running.load(Ordering::Acquire) {
            return Ok(());
        }
        let head_only = req.method == "HEAD";
        let reply = (server.dispatch)(req);
        let keep = keep && index < 127;
        write_reply(input.get_mut(), reply, head_only, keep)?;
        if !keep {
            break;
        }
    }
    let tls = input.get_mut();
    tls.conn.send_close_notify();
    tls.flush()
}

fn transport_header(name: &str) -> bool {
    name.starts_with("proxy-")
        || matches!(
            name,
            "connection"
                | "transfer-encoding"
                | "content-length"
                | "keep-alive"
                | "te"
                | "trailer"
                | "upgrade"
                | "expect"
                | "alt-svc"
                | "alt-used"
                | "http2-settings"
        )
}

fn request(reader: &mut impl BufRead, host: &str, port: u16) -> io::Result<(Request, bool)> {
    let raw = head(reader)?;
    let mut items = [httparse::EMPTY_HEADER; 128];
    let mut parsed = httparse::Request::new(&mut items);
    if !parsed.parse(&raw).map_err(|_| bad())?.is_complete() {
        return Err(bad());
    }
    let method = parsed.method.ok_or_else(bad)?;
    let target = parsed.path.ok_or_else(bad)?;
    if !matches!(method, "GET" | "HEAD" | "POST" | "OPTIONS")
        || !target.starts_with('/')
        || target.starts_with("//")
        || target.contains(['#', '\\'])
    {
        return Err(bad());
    }
    let mut keep = parsed.version == Some(1);
    let mut found = false;
    let mut headers = Vec::new();
    let mut length = None;
    let mut chunked = false;
    for h in parsed.headers.iter() {
        let key = h.name.to_ascii_lowercase();
        let value = std::str::from_utf8(h.value).map_err(|_| bad())?;
        match key.as_str() {
            "host" => {
                if found
                    || !((port == 443 && value.eq_ignore_ascii_case(host))
                        || value.eq_ignore_ascii_case(&format!("{host}:{port}")))
                {
                    return Err(bad());
                }
                found = true;
            }
            "connection" => {
                for part in value.split(',') {
                    if part.trim().eq_ignore_ascii_case("close") {
                        keep = false;
                    } else if !part.trim().eq_ignore_ascii_case("keep-alive") {
                        return Err(bad());
                    }
                }
            }
            "content-length" if length.is_none() && value.bytes().all(|b| b.is_ascii_digit()) => {
                length = Some(value.parse::<usize>().map_err(|_| bad())?);
            }
            "transfer-encoding" if !chunked && value.eq_ignore_ascii_case("chunked") => {
                chunked = true
            }
            "transfer-encoding" | "content-length" | "upgrade" | "expect" | "trailer" => {
                return Err(bad())
            }
            _ => (),
        }
        if !transport_header(&key) {
            headers.push((key, value.to_owned()));
        }
    }
    if !found
        || (chunked && length.is_some())
        || length.unwrap_or(0) > MAX_BODY
        || (method != "POST" && (chunked || length.unwrap_or(0) > 0))
    {
        return Err(bad());
    }
    let mut body = vec![0; length.unwrap_or(0)];
    reader.read_exact(&mut body)?;
    if chunked {
        loop {
            let mut line = Vec::new();
            reader.take(96).read_until(b'\n', &mut line)?;
            let digits = line.strip_suffix(b"\r\n").ok_or_else(bad)?;
            if !digits.iter().all(u8::is_ascii_hexdigit) {
                return Err(bad());
            }
            let n = usize::from_str_radix(std::str::from_utf8(digits).map_err(|_| bad())?, 16)
                .map_err(|_| bad())?;
            let old = body.len();
            if n > MAX_BODY - old {
                return Err(bad());
            }
            body.resize(old + n, 0);
            reader.read_exact(&mut body[old..])?;
            let mut end = [0; 2];
            reader.read_exact(&mut end)?;
            if end != *b"\r\n" {
                return Err(bad());
            }
            if n == 0 {
                break;
            }
        }
    }
    Ok((
        Request {
            host: host.into(),
            method: method.into(),
            target: target.into(),
            headers,
            body,
        },
        keep,
    ))
}

fn write_reply(
    out: &mut impl Write,
    response: Response,
    head_only: bool,
    keep: bool,
) -> io::Result<()> {
    let Response {
        status,
        headers,
        body,
    } = response;
    if !(200..=599).contains(&status) {
        return Err(bad());
    }
    let mut buffer = format!("HTTP/1.1 {status} \r\n");
    let mut length = body.len();
    for (name, value) in headers {
        let key = name.to_ascii_lowercase();
        if head_only && body.is_empty() && key == "content-length" {
            length = value.parse().map_err(|_| bad())?;
        }
        if transport_header(&key) {
            continue;
        }
        if key.is_empty()
            || !key
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&c))
            || value.bytes().any(|c| (c < 32 && c != b'\t') || c == 127)
        {
            return Err(bad());
        }
        buffer.push_str(&format!("{name}: {value}\r\n"));
        if buffer.len() > MAX_HEAD {
            return Err(bad());
        }
    }
    let empty = matches!(status, 204 | 205 | 304);
    if !empty {
        buffer.push_str(&format!("Content-Length: {length}\r\n"));
    }
    if status == 205 {
        buffer.push_str("Content-Length: 0\r\n");
    }
    if !keep {
        buffer.push_str("Connection: close\r\n");
    }
    buffer.push_str("\r\n");
    out.write_all(buffer.as_bytes())?;
    if !head_only && !empty {
        out.write_all(&body)?;
    }
    out.flush()
}

#[cfg(target_os = "macos")]
mod webkit {
    use super::*;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{class, ffi, msg_send, sel};
    use objc2_foundation::{NSData, NSString};
    use std::ffi::c_void;

    // Wry may use the same navigation delegate class across several windows.
    // The exception is for exactly this view while its transport is alive.
    static VIEWS: Mutex<Vec<(usize, Weak<Pin>)>> = Mutex::new(Vec::new());

    #[link(name = "Security", kind = "framework")]
    extern "C" {
        fn SecTrustCopyCertificateChain(trust: *const c_void) -> *const c_void;
        fn SecCertificateCopyData(certificate: *const c_void) -> *const c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
        fn CFRelease(value: *const c_void);
    }

    unsafe fn credential(challenge: *mut AnyObject, pin: &Pin) -> Option<*mut AnyObject> {
        let space: *mut AnyObject = msg_send![challenge, protectionSpace];
        let method: *mut NSString = msg_send![space, authenticationMethod];
        if method.as_ref()?.to_string() != "NSURLAuthenticationMethodServerTrust" {
            return None;
        }
        let host: *mut NSString = msg_send![space, host];
        let port: isize = msg_send![space, port];
        if !pin.accepts(&host.as_ref()?.to_string().to_ascii_lowercase())
            || port != pin.port as isize
        {
            return None;
        }
        let trust: *const c_void = msg_send![space, serverTrust];
        if trust.is_null() {
            return None;
        }
        let chain = SecTrustCopyCertificateChain(trust);
        if chain.is_null() {
            return None;
        }
        // CFData and NSData are toll-free bridged. Both Copy calls return +1.
        let leaf = if CFArrayGetCount(chain) > 0 {
            Retained::from_raw(
                SecCertificateCopyData(CFArrayGetValueAtIndex(chain, 0))
                    .cast_mut()
                    .cast::<NSData>(),
            )
        } else {
            None
        };
        CFRelease(chain);
        if leaf?.as_bytes_unchecked() != pin.certificate {
            return None;
        }
        Some(msg_send![class!(NSURLCredential), credentialForTrust: trust])
    }

    extern "C-unwind" fn challenge(
        _: &AnyObject,
        _: Sel,
        webview: *mut AnyObject,
        request: *mut AnyObject,
        completion: &block2::DynBlock<dyn Fn(isize, *mut AnyObject)>,
    ) {
        let pin = VIEWS
            .lock()
            .unwrap()
            .iter()
            .find(|(id, _)| *id == webview as usize)
            .and_then(|(_, pin)| pin.upgrade());
        let Some(pin) = pin else {
            // Other WebKit profiles use the system's normal trust policy.
            return completion.call((1, std::ptr::null_mut()));
        };
        // SAFETY: WebKit supplies the live challenge and its completion block.
        match unsafe { credential(request, &pin) } {
            Some(value) => completion.call((0, value)),
            None => completion.call((2, std::ptr::null_mut())),
        }
    }

    impl Transport {
        /// Before loading any document, on a dedicated WKWebsiteDataStore.
        pub fn attach(&self, webview: &AnyObject) -> Result<(), String> {
            // The Network.framework HTTP CONNECT proxy defaults to no direct
            // failover. A private .test name is also independent of the real site.
            if !crate::proxy::use_proxy(webview, self.address) {
                return Err("Cannot route verified Home through its local transport".into());
            }
            // SAFETY: same Wry navigation delegate ABI used by tls.rs. Do
            // not replace a pre-existing challenge implementation.
            unsafe {
                let delegate: *mut AnyObject = msg_send![webview, navigationDelegate];
                let delegate = delegate
                    .as_ref()
                    .ok_or("Missing WebKit navigation delegate")?;
                let class = delegate.class();
                let selector = sel!(webView:didReceiveAuthenticationChallenge:completionHandler:);
                let imp: Imp =
                    std::mem::transmute(challenge as extern "C-unwind" fn(_, _, _, _, _));
                if class.instance_method(selector).is_none() {
                    ffi::class_addMethod(
                        (class as *const AnyClass).cast_mut(),
                        selector,
                        imp,
                        c"v@:@@@?".as_ptr(),
                    );
                }
                if !class
                    .instance_method(selector)
                    .is_some_and(|m| std::ptr::fn_addr_eq(m.implementation(), imp))
                {
                    return Err("Cannot pin WebKit to the verified origin".into());
                }
                let id = webview as *const AnyObject as usize;
                let mut pins = VIEWS.lock().unwrap();
                pins.retain(|(other, pin)| *other != id && pin.strong_count() != 0);
                pins.push((id, Arc::downgrade(&self.server.pin)));
                drop(pins);
                let none: *mut AnyObject = std::ptr::null_mut();
                let _: () = msg_send![webview, setNavigationDelegate: none];
                let _: () = msg_send![webview, setNavigationDelegate: delegate];
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    const ROOT: &str = "v0123456789ab.pside.test";
    const HOME: &str = "home.v0123456789ab.pside.test";

    fn tls_client(
        t: &Transport,
        name: &'static str,
    ) -> rustls::StreamOwned<rustls::ClientConnection, TcpStream> {
        let mut sock = TcpStream::connect(t.address).unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
        write!(
            sock,
            "CONNECT {HOME}:443 HTTP/1.1\r\nHost: {HOME}:443\r\n\r\n"
        )
        .unwrap();
        assert!(head(&mut sock).unwrap().starts_with(b"HTTP/1.1 200 "));
        let mut roots = rustls::RootCertStore::empty();
        roots.add(t.server.pin.certificate.clone().into()).unwrap();
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
        let client =
            rustls::ClientConnection::new(Arc::new(config), name.try_into().unwrap()).unwrap();
        rustls::StreamOwned::new(client, sock)
    }

    #[test]
    fn callback_is_the_only_origin_and_listener_closes() {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let t = start(ROOT, 443, move |req| {
            assert_eq!(req.host, HOME);
            match count.fetch_add(1, Ordering::SeqCst) {
                0 => {
                    assert_eq!(req.method, "GET");
                    assert_eq!(req.target, "/index.html?x=1");
                    assert_eq!(req.headers, vec![("host".into(), HOME.into())]);
                    assert!(req.body.is_empty());
                }
                1 => {
                    assert_eq!(req.method, "POST");
                    assert_eq!(req.target, "/graphql");
                    assert_eq!(req.body, b"hello");
                }
                _ => panic!("unexpected callback"),
            }
            Response {
                status: 200,
                headers: vec![
                    ("X-Verified".into(), "yes".into()),
                    ("Alt-Svc".into(), "ignored".into()),
                    ("Content-Length".into(), "500".into()),
                ],
                body: b"ok".to_vec(),
            }
        })
        .unwrap();
        let addr = t.address;
        let mut client = tls_client(&t, HOME);
        write!(
            client,
            "GET /index.html?x=1 HTTP/1.1\r\nHost: {HOME}\r\nProxy-Authorization: ignored\r\n\r\n"
        )
        .unwrap();
        let headers = String::from_utf8(head(&mut client).unwrap()).unwrap();
        assert!(headers.contains("X-Verified: yes\r\nContent-Length: 2\r\n"));
        assert!(!headers.contains("Alt-Svc"));
        let mut reply = [0; 2];
        client.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"ok");
        write!(client, "POST /graphql HTTP/1.1\r\nHost: {HOME}:443\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello").unwrap();
        assert!(head(&mut client).unwrap().starts_with(b"HTTP/1.1 200 "));
        client.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"ok");
        let mut invalid = tls_client(&t, HOME);
        write!(invalid, "GET / HTTP/1.1\r\nHost: other.{ROOT}\r\n\r\n").unwrap();
        assert!(head(&mut invalid).unwrap().starts_with(b"HTTP/1.1 400 "));
        let mut mismatch = tls_client(&t, ROOT);
        let _ = write!(mismatch, "GET / HTTP/1.1\r\nHost: {HOME}\r\n\r\n");
        assert!(head(&mut mismatch).is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        drop(t);
        assert!(TcpStream::connect(addr).is_err());
    }

    #[test]
    fn tunnel_rejects_real_networks_and_other_destinations() {
        assert!(start("real.example", 443, |_| unreachable!()).is_err());
        let t = start(ROOT, 443, |_| unreachable!()).unwrap();
        for target in [
            "elsewhere.example:443",
            "127.0.0.1:443",
            "home.v0123456789ab.pside.test:8443",
            "a.b.v0123456789ab.pside.test:443",
            "home.v0123456789ab.pside.test.invalid:443",
        ] {
            let mut socket = TcpStream::connect(t.address).unwrap();
            write!(socket, "CONNECT {target} HTTP/1.1\r\n\r\n").unwrap();
            assert!(head(&mut socket).unwrap().starts_with(b"HTTP/1.1 403 "));
        }
    }

    #[test]
    fn framing_rejects_ambiguous_input_and_header_injection() {
        let parse = |tail: &str| {
            request(
                &mut io::Cursor::new(
                    format!("POST / HTTP/1.1\r\nHost: {HOME}\r\n{tail}").into_bytes(),
                ),
                HOME,
                443,
            )
        };
        let (req, _) =
            parse("Transfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n1\r\nd\r\n0\r\n\r\n").unwrap();
        assert_eq!(req.body, b"abcd");
        for invalid in [
            "Content-Length: 3\r\nContent-Length: 3\r\n\r\nabc",
            "Content-Length: 5\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
            "Content-Length: 16777217\r\n\r\n",
            "Transfer-Encoding: chunked\r\n\r\nfffffff\r\n",
            "Host: extra.invalid\r\n\r\n",
            "Connection: upgrade\r\nUpgrade: websocket\r\n\r\n",
        ] {
            assert!(parse(invalid).is_err());
        }
        let mut out = vec![];
        assert!(write_reply(
            &mut out,
            Response {
                status: 200,
                headers: vec![("X-Foo".into(), "a\r\nInjected: bad".into())],
                body: vec![]
            },
            false,
            true
        )
        .is_err());
        assert!(out.is_empty());
    }
}
