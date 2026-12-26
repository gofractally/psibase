//! Two separate clients. Page requests can reach only their own account on
//! the configured HTTPS network. Witness requests are constructed here from
//! trusted GraphQL documents. No page-supplied headers enter that client.
use crate::verified_transport::{Request, Response};
use reqwest::{
    dns::{Addrs, Name, Resolve, Resolving},
    Client, ClientBuilder, Method, RequestBuilder, Url,
};
use serde_json::Value;
use std::{
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};
use tokio::runtime::{Builder, Runtime};

#[derive(Clone)]
struct Network {
    host: String,
    port: u16,
}

fn label(s: &str) -> bool {
    (1..=63).contains(&s.len())
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Network {
    fn parse(authority: &str) -> Result<Self, String> {
        let invalid = "Invalid verified network authority";
        let (host, port) = match authority.split_once(':') {
            Some((host, text)) => {
                let number = text.parse::<u16>().map_err(|_| invalid)?;
                if number == 0 || text != number.to_string() {
                    return Err(invalid.into());
                }
                (host, number)
            }
            None => (authority, 443),
        };
        if host.len() > 253 || !host.split('.').all(label) {
            return Err(invalid.into());
        }
        let url = Url::parse(&format!("https://{authority}")).map_err(|_| invalid)?;
        if url.host_str() != Some(host) || url.domain().is_none() {
            return Err(invalid.into());
        }
        Ok(Self {
            host: host.into(),
            port,
        })
    }

    fn account<'a>(&self, host: &'a str) -> Option<&'a str> {
        if host == self.host {
            return Some("");
        }
        let name = host.strip_suffix(&self.host)?.strip_suffix('.')?;
        label(name).then_some(name)
    }

    fn hostname(&self, account: &str) -> String {
        if account.is_empty() {
            self.host.clone()
        } else {
            format!("{account}.{}", self.host)
        }
    }

    fn origin(&self, account: &str) -> String {
        let mut origin = format!("https://{}", self.hostname(account));
        if self.port != 443 {
            origin.push_str(&format!(":{}", self.port));
        }
        origin
    }

    // Translate the authority only. Never substitute inside a token, query
    // parameter, cookie value or an unrelated domain containing this name.
    fn translate(&self, to: &Self, text: &str, origin_only: bool) -> Option<String> {
        let url = Url::parse(text).ok()?;
        if url.scheme() != "https"
            || url.port_or_known_default()? != self.port
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        let account = self.account(url.host_str()?)?;
        let tail = text.strip_prefix(&self.origin(account))?;
        if !tail.is_empty() && (origin_only || !tail.starts_with('/')) {
            return None;
        }
        Some(format!("{}{tail}", to.origin(account)))
    }

    fn cookie(&self, to: &Self, account: &str, value: &str) -> Option<String> {
        let mut parts = value.split(';');
        let mut out = parts.next()?.to_owned();
        let mut domain = false;
        for item in parts {
            out.push(';');
            if let Some((key, v)) = item.split_once('=') {
                if key.trim().eq_ignore_ascii_case("domain") {
                    if domain {
                        return None;
                    }
                    domain = true;
                    let v = v.trim().to_ascii_lowercase();
                    let name = self.account(v.strip_prefix('.').unwrap_or(&v))?;
                    if !name.is_empty() && name != account {
                        return None;
                    }
                    out.push_str(" Domain=");
                    out.push_str(&to.hostname(name));
                    continue;
                }
            }
            out.push_str(item);
        }
        Some(out)
    }

    fn client(&self) -> Result<Client, String> {
        let mut options = base_client().https_only(true);
        if self.host == "localhost" || self.host.ends_with(".localhost") {
            options = options.dns_resolver(Arc::new(Loopback));
            #[cfg(any(test, feature = "pside-webkit-test"))]
            if let Some(path) = std::env::var_os("PSIDE_TEST_CA") {
                let pem = std::fs::read(path).map_err(|_| "Cannot open test CA")?;
                let cert = reqwest::Certificate::from_pem(&pem).map_err(|_| "Invalid test CA")?;
                options = options.tls_certs_only([cert]);
            }
        }
        options
            .build()
            .map_err(|_| "Cannot create verified HTTPS client".into())
    }
}

// Resolve *.localhost exactly as the development network does. The URL,
// certificate identity and TLS server name remain the original hostname.
struct Loopback;
impl Resolve for Loopback {
    fn resolve(&self, name: Name) -> Resolving {
        let local = name.as_str() == "localhost" || name.as_str().ends_with(".localhost");
        Box::pin(async move {
            if !local {
                return Err("Expected a local network".into());
            }
            Ok(Box::new(std::iter::once(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))) as Addrs)
        })
    }
}

fn base_client() -> ClientBuilder {
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .referer(false)
        .no_brotli()
        .no_deflate()
        .no_gzip()
        .no_zstd()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(90))
}

pub struct Fetch {
    source: Network,
    local: Network,
    upstream: Client,
    proof: Client,
    witness: Network,
    unix: bool,
    runtime: Runtime,
}

fn socket_path(path: &str) -> Result<PathBuf, String> {
    let full = if let Some(rest) = path.strip_prefix("~/") {
        if rest.is_empty() || rest.starts_with('/') {
            return Err("Invalid witness path".into());
        }
        PathBuf::from(std::env::var_os("HOME").ok_or("Missing home directory")?).join(rest)
    } else {
        PathBuf::from(path)
    };
    if !full.is_absolute() || path.contains(['\0', '\r', '\n']) {
        return Err("Expected an absolute Unix witness socket path".into());
    }
    Ok(full)
}

async fn read(request: RequestBuilder, limit: usize) -> Result<Response, String> {
    let mut reply = request.send().await.map_err(|err| {
        if err.is_timeout() {
            "Network request timed out"
        } else if err.is_connect() {
            "Could not establish a trusted connection"
        } else {
            "Network request failed"
        }
    })?;
    let status = reply.status().as_u16();
    if reply.content_length().is_some_and(|n| n > limit as u64) {
        return Err("Network response is too large".into());
    }
    let mut headers = Vec::new();
    for (k, v) in reply.headers() {
        headers.push((
            k.to_string(),
            v.to_str()
                .map_err(|_| "Unexpected response header")?
                .to_owned(),
        ));
    }
    let mut body = Vec::new();
    while let Some(bytes) = reply
        .chunk()
        .await
        .map_err(|_| "Incomplete network response")?
    {
        if bytes.len() > limit - body.len() {
            return Err("Network response is too large".into());
        }
        body.extend_from_slice(&bytes);
    }
    Ok(Response {
        status,
        headers,
        body,
    })
}

impl Fetch {
    pub fn new(authority: &str, virtual_root: &str, witness: &str) -> Result<Self, String> {
        let source = Network::parse(authority)?;
        let local = Network::parse(virtual_root)?;
        if !local.host.strip_suffix(".pside.test").is_some_and(label) {
            return Err("Expected a private WebKit network".into());
        }
        let (witness, proof, unix) = if witness == "signed:" {
            (source.clone(), source.client()?, false)
        } else if let Some(path) = witness.strip_prefix("unix:") {
            let client = base_client()
                .unix_socket(socket_path(path)?)
                .build()
                .map_err(|_| "Cannot create Unix witness client")?;
            (source.clone(), client, true)
        } else {
            let other = Network::parse(
                witness
                    .strip_prefix("https://")
                    .ok_or("Expected a Unix or HTTPS witness")?,
            )?;
            if other.host == source.host && other.port == source.port {
                return Err("Choose an independent witness".into());
            }
            let client = other.client()?;
            (other, client, false)
        };
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|_| "Cannot start verified network runtime")?;
        Ok(Self {
            upstream: source.client()?,
            local,
            source,
            witness,
            proof,
            unix,
            runtime,
        })
    }

    fn prepare(&self, account: &str, req: &Request) -> Result<RequestBuilder, String> {
        if self.local.account(&req.host) != Some(account) {
            return Err("Request does not belong to that account".into());
        }
        let method = match req.method.as_str() {
            "GET" => Method::GET,
            "HEAD" => Method::HEAD,
            "OPTIONS" => Method::OPTIONS,
            "POST" => Method::POST,
            _ => return Err("Unsupported network method".into()),
        };
        if !req.target.starts_with('/')
            || req.target.starts_with("//")
            || req.target.contains(['#', '\\'])
            || req.target.bytes().any(|b| b.is_ascii_control())
            || (method != Method::POST && !req.body.is_empty())
        {
            return Err("Invalid network request target".into());
        }
        let raw = format!("{}{}", self.source.origin(account), req.target);
        let url = Url::parse(&raw).map_err(|_| "Invalid network request URI")?;
        // In particular, reject path normalization to a different API.
        if url.as_str() != raw {
            return Err("Non-canonical network request URI".into());
        }
        let mut send = self.upstream.request(method, url);
        let mut once = std::collections::HashSet::new();
        for (key, value) in &req.headers {
            let name = key.to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "origin" | "referer" | "authorization" | "cookie"
            ) && !once.insert(name.clone())
            {
                return Err("Duplicate request identity header".into());
            }
            match name.as_str() {
                "origin" if value == "null" => send = send.header("origin", "null"),
                "origin" | "referer" => {
                    let mapped = self
                        .local
                        .translate(&self.source, value, name == "origin")
                        .ok_or("Unrecognized request origin")?;
                    send = send.header(name, mapped);
                }
                // Deliberately exclude forwarding, proxy, transport, method
                // override, local node and arbitrary application headers.
                "accept"
                | "accept-language"
                | "accept-encoding"
                | "authorization"
                | "cookie"
                | "user-agent"
                | "cache-control"
                | "pragma"
                | "psibase-at-least-block"
                | "content-type"
                | "content-encoding"
                | "range"
                | "if-match"
                | "if-none-match"
                | "if-range"
                | "if-modified-since"
                | "if-unmodified-since"
                | "access-control-request-method"
                | "access-control-request-headers"
                | "sec-fetch-dest"
                | "sec-fetch-mode"
                | "sec-fetch-site"
                | "sec-fetch-user" => {
                    send = send.header(name, value);
                }
                _ => {}
            }
        }
        if !req.body.is_empty() {
            send = send.body(req.body.clone());
        }
        Ok(send)
    }

    pub fn fetch(&self, account: &str, req: &Request) -> Result<Response, String> {
        let mut reply = self
            .runtime
            .block_on(read(self.prepare(account, req)?, 128 << 20))?;
        reply.headers = reply
            .headers
            .into_iter()
            .filter_map(|(key, value)| {
                let mapped = match key.as_str() {
                    "access-control-allow-origin" | "timing-allow-origin"
                        if value != "*" && value != "null" =>
                    {
                        self.source.translate(&self.local, &value, true)?
                    }
                    "set-cookie" => self.source.cookie(&self.local, account, &value)?,
                    "location" => self
                        .source
                        .translate(&self.local, &value, false)
                        .unwrap_or(value),
                    _ => value,
                };
                Some((key, mapped))
            })
            .collect();
        Ok(reply)
    }

    /// No cookies, local administrative headers, redirects or transport decoding.
    pub fn evidence(&self, account: &str, path: &str) -> Result<Vec<u8>, String> {
        if !matches!(account, "" | "ipfs")
            || !path.starts_with('/')
            || path.starts_with("//")
            || path.contains(['#', '\\'])
        {
            return Err("Invalid evidence path".into());
        }
        let url = format!("{}{path}", self.source.origin(account));
        let max = if account.is_empty() {
            256 << 10
        } else {
            4 << 20
        };
        let req = self
            .upstream
            .get(url)
            .timeout(Duration::from_secs(8))
            .header("accept-encoding", "identity")
            .header("cache-control", "no-store");
        let req = if account.is_empty() {
            req.header("accept", crate::deployment_wire::MIME)
        } else {
            req
        };
        let response = self.runtime.block_on(read(req, max))?;
        if response.status != 200 {
            return Err(format!(
                "Deployment evidence unavailable (HTTP {})",
                response.status
            ));
        }
        if account.is_empty()
            && !response.headers.iter().any(|(k, v)| {
                k.eq_ignore_ascii_case("content-type")
                    && v.eq_ignore_ascii_case(crate::deployment_wire::MIME)
            })
        {
            return Err("Expected binary deployment evidence".into());
        }
        Ok(response.body)
    }

    // A locally supplied service and complete GraphQL query, never a WebKit
    // request object. Only this fixed Unix path obtains the local header.
    pub fn witness(&self, service: &str, query: &str) -> Result<Value, String> {
        if !matches!(service, "ipfs" | "merkle" | "setcode") {
            return Err("Invalid witness service".into());
        }
        let query = query.trim();
        if query.len() > (1 << 20)
            || !(query.starts_with('{')
                || query.starts_with("query ")
                || query.starts_with("query{"))
        {
            return Err("Expected a bounded GraphQL query".into());
        }
        let send = if self.unix {
            self.proof
                .post(format!("http://{service}.{}/graphql", self.witness.host))
                .header("x-psibase-local", "1")
        } else {
            self.proof
                .post(format!("{}/graphql", self.witness.origin(service)))
        };
        let reply = self
            .runtime
            .block_on(read(
                send.timeout(Duration::from_secs(6))
                    .json(&serde_json::json!({"query":query})),
                16 << 20,
            ))
            .map_err(|e| format!("Deployment observer unavailable. {e}"))?;
        if reply.status != 200 {
            return Err(format!("Witness returned HTTP {}", reply.status));
        }
        let mut answer: Value =
            serde_json::from_slice(&reply.body).map_err(|_| "Invalid witness JSON")?;
        if answer
            .get("errors")
            .is_some_and(|e| !e.is_null() && !e.as_array().is_some_and(Vec::is_empty))
        {
            return Err(format!("{service} witness query failed"));
        }
        if !answer["data"].is_object() {
            return Err("Missing witness data".into());
        }
        Ok(answer["data"].take())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: &str = "chain.example:9657";
    const ROOT: &str = "v0123456789ab.pside.test";

    #[test]
    fn authority_and_witness_are_fixed_before_network_io() {
        for invalid in [
            "https://chain.example",
            "chain.example:0",
            "chain.example?query",
            "user@chain.example",
            "127.0.0.1",
            "chain.example\r\nHost: other",
        ] {
            assert!(Network::parse(invalid).is_err(), "{invalid}");
        }
        for invalid in [
            "http://second.example",
            "https://chain.example:9657",
            "https://second.example/path",
            "unix:relative",
            "unix:~//tmp/socket",
        ] {
            assert!(Fetch::new(REAL, ROOT, invalid).is_err(), "{invalid}");
        }
        let f = Fetch::new(REAL, ROOT, "https://second.example").unwrap();
        assert!(f.witness("other", "{ identity { head } }").is_err());
        assert!(f.witness("merkle", "mutation { foo }").is_err());
    }

    #[test]
    fn page_credentials_stay_on_the_request_account() {
        let f = Fetch::new(REAL, ROOT, "https://second.example").unwrap();
        let mut req = Request {
            host: format!("tokens.{ROOT}"),
            method: "POST".into(),
            target: "/graphql?q=%2B".into(),
            headers: vec![
                ("Origin".into(), format!("https://home.{ROOT}")),
                ("referer".into(), format!("https://app.{ROOT}/?name={ROOT}")),
                ("Authorization".into(), "Bearer sample".into()),
                ("Cookie".into(), "session=A".into()),
                ("x-psibase-local".into(), "1".into()),
                ("HOST".into(), "elsewhere.example".into()),
                ("transfer-encoding".into(), "chunked".into()),
                ("content-length".into(), "200".into()),
                ("proxy-authorization".into(), "Bearer other".into()),
                ("forwarded".into(), "host=elsewhere".into()),
            ],
            body: b"{}".to_vec(),
        };
        assert!(f.prepare("home", &req).is_err());
        let built = f.prepare("tokens", &req).unwrap().build().unwrap();
        assert_eq!(
            built.url().as_str(),
            "https://tokens.chain.example:9657/graphql?q=%2B"
        );
        let h = built.headers();
        assert_eq!(h.len(), 4);
        assert_eq!(h["origin"], "https://home.chain.example:9657");
        assert_eq!(
            h["referer"],
            format!("https://app.chain.example:9657/?name={ROOT}")
        );
        assert_eq!(h["authorization"], "Bearer sample");
        assert_eq!(h["cookie"], "session=A");
        for bad in ["//elsewhere", "/a/%2e%2e/admin", "/a#b", "/a\r\n"] {
            req.target = bad.into();
            assert!(f.prepare("tokens", &req).is_err());
        }
        req.target = "/".into();
        req.headers.push(("cookie".into(), "duplicate=1".into()));
        assert!(f.prepare("tokens", &req).is_err());
    }

    #[test]
    fn translate_only_exact_origins_and_valid_cookie_domains() {
        let upstream = Network::parse(REAL).unwrap();
        let local = Network::parse(ROOT).unwrap();
        assert_eq!(
            upstream
                .translate(&local, "https://app.chain.example:9657", true)
                .unwrap(),
            format!("https://app.{ROOT}")
        );
        for bad in [
            "https://app.chain.example",
            "https://app.chain.example:9657/path",
            "https://chain.example.other:9657",
            "https://user@chain.example:9657",
        ] {
            assert!(upstream.translate(&local, bad, true).is_none());
        }
        assert_eq!(
            upstream
                .cookie(
                    &local,
                    "app",
                    "k=chain.example; DOMAIN=.chain.example; Secure"
                )
                .unwrap(),
            format!("k=chain.example; Domain={ROOT}; Secure")
        );
        assert!(upstream
            .cookie(&local, "app", "k=v; Domain=other.chain.example")
            .is_none());
        assert!(upstream
            .cookie(&local, "app", "k=v; Domain=chain.example; domain=other")
            .is_none());
    }

    #[test]
    fn unix_witness_has_isolated_headers_and_rejects_partial_data() {
        use std::{
            io::{BufRead, BufReader, Read, Write},
            os::unix::net::UnixListener,
        };
        let path = std::env::temp_dir().join(format!("psiw-{}.sock", std::process::id()));
        let listener = UnixListener::bind(&path).unwrap();
        let f = Fetch::new(REAL, ROOT, &format!("unix:{}", path.display())).unwrap();
        let service = std::thread::spawn(move || {
            for body in [
                r#"{"data":{"ok":true}}"#,
                r#"{"data":{"ok":true},"errors":[{}]}"#,
            ] {
                let (mut sock, _) = listener.accept().unwrap();
                let mut io = BufReader::new(&sock);
                let mut len = 0;
                let mut request = String::new();
                loop {
                    let mut line = String::new();
                    assert!(io.read_line(&mut line).unwrap() > 0);
                    if line == "\r\n" {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    if let Some(n) = lower.strip_prefix("content-length:") {
                        len = n.trim().parse().unwrap();
                    }
                    request.push_str(&lower);
                }
                assert!(request.starts_with("post /graphql http/1.1\r\n"));
                assert!(request.contains("\r\nhost: merkle.chain.example\r\n"));
                assert!(request.contains("\r\nx-psibase-local: 1\r\n"));
                assert!(!request.contains("cookie:") && !request.contains("authorization:"));
                let mut data = vec![0; len];
                io.read_exact(&mut data).unwrap();
                assert_eq!(
                    serde_json::from_slice::<Value>(&data).unwrap(),
                    serde_json::json!({"query":"{ ok }"})
                );
                write!(
                    sock,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        let first = f.witness("merkle", "{ ok }");
        let second = f.witness("merkle", "{ ok }");
        std::fs::remove_file(path).unwrap();
        service.join().unwrap();
        assert_eq!(first.unwrap()["ok"], true);
        assert!(second.is_err());
    }
}
// Native, push-only feed. Neither WebKit nor app code selects its URL, sends
// credentials, receives the connection, or interprets event payloads.
type Feed = tokio_tungstenite::WebSocketStream<reqwest::Upgraded>;
pub struct Subscription(Feed);

impl Fetch {
    pub fn subscribe(&self) -> Result<Subscription, String> {
        use tokio_tungstenite::tungstenite::{
            handshake::{client::generate_key, derive_accept_key},
            protocol::{Role, WebSocketConfig},
        };
        // Reuse the configured HTTPS trust, local resolver and no-redirect
        // policy. Reqwest does the HTTP upgrade. Tungstenite handles framing.
        let url = format!("{}/native/deployments/stream", self.source.origin(""));
        self.runtime.block_on(async {
            let key = generate_key();
            let response = self
                .upstream
                .get(url)
                .version(reqwest::Version::HTTP_11)
                .timeout(Duration::from_secs(8))
                .header("connection", "Upgrade")
                .header("upgrade", "websocket")
                .header("sec-websocket-version", "13")
                .header("sec-websocket-key", &key)
                .header("cache-control", "no-store")
                .send()
                .await
                .map_err(|_| "Unable to open signed deployment stream")?;
            let h = response.headers();
            let field = |key: &str| h.get(key).and_then(|v| v.to_str().ok()).unwrap_or("");
            if response.status() != 101
                || !field("upgrade").eq_ignore_ascii_case("websocket")
                || !field("connection")
                    .split(',')
                    .any(|v| v.trim().eq_ignore_ascii_case("upgrade"))
                || field("sec-websocket-accept") != derive_accept_key(key.as_bytes())
                || h.contains_key("sec-websocket-extensions")
                || h.contains_key("sec-websocket-protocol")
            {
                return Err("Invalid deployment subscription handshake".into());
            }
            let upgraded = response
                .upgrade()
                .await
                .map_err(|_| "Deployment subscription dropped")?;
            let max = psibase::deployments::MAX_TRANSITION_BYTES + 8192;
            let config = WebSocketConfig::default()
                .read_buffer_size(8192)
                .max_message_size(Some(max))
                .max_frame_size(Some(max));
            Ok(Subscription(
                Feed::from_raw_socket(upgraded, Role::Client, Some(config)).await,
            ))
        })
    }
    pub fn update(&self, feed: &mut Subscription) -> Result<Vec<u8>, String> {
        use futures_util::{SinkExt, StreamExt};
        use tokio_tungstenite::tungstenite::Message;
        self.runtime.block_on(async {
            // Even an endless series of pings or fragments must not keep a
            // head current. Only a verified advancing block provides liveness.
            tokio::time::timeout(Duration::from_secs(8), async {
                loop {
                    match feed.0.next().await {
                        Some(Ok(Message::Binary(bytes))) => return Ok(bytes.to_vec()),
                        Some(Ok(Message::Ping(_))) => feed
                            .0
                            .flush()
                            .await
                            .map_err(|_| "Deployment stream write failed")?,
                        Some(Ok(Message::Pong(_))) => (),
                        _ => return Err("Deployment stream disconnected".into()),
                    }
                }
            })
            .await
            .map_err(|_| "No signed deployment update")?
        })
    }
}
