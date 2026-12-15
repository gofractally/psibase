//! A request to a host OUTSIDE the network (gofractally/psibase#2456;
//! `packages/user/Supervisor/OUTSIDE-HOSTS.md` is the contract), and the
//! user's list of the hosts each app may contact. The browser host's side is
//! `packages/user/Supervisor/ui/src/host/outside.ts` and `outside-store.ts`:
//! the same rules, the same words.
//!
//! A plugin has no network of its own: it asks the host
//! (`psibase_client_plugin::host::outside`). The driver checks that a view
//! started what led to it, looks the host up in the user's list for (the
//! view's app, the app whose plugin asks, the host), asks the user in the
//! terminal where it is not there and remembers a yes, and only then has the
//! request made here.
//!
//! THE REQUEST: `https://<host><path>`, GET or POST, a content type for its
//! body and nothing else of ours: no cookie, no Authorization, no header of
//! this network. A redirect is not followed. The answer is its status, its
//! content type and at most [`CAP`] bytes; more is a failure, not a cut. The
//! whole exchange has [`TIMEOUT`].
//!
//! THE LIST is `<home>/<chain id>/<user>/outside.json`, the user's own
//! setting (0600). No plugin writes it: there is no host call that does.
//! `clpsi outside` shows and changes it.

use crate::config::{write_private, Home};
use anyhow::{anyhow, Context, Result};
use psibase_client_plugin::host::{OutsideRequest, OutsideResponse, OUTSIDE_CAP};
use psibase_client_plugin::{failure, kind};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

pub const CAP: usize = OUTSIDE_CAP;
pub const TIMEOUT: Duration = Duration::from_secs(20);

/// What the user is told before allowing: the host's own words, the same in every client.
pub const ALLOWING_MEANS: &str = "It can send that host anything it knows about you here.";

/// "bridge may contact H", or "bridge, through relay, may contact H".
pub fn allowance_text(app: &str, via: &str, host: &str, verb: &str) -> String {
    if via == app {
        format!("{app} {verb} {host}")
    } else {
        format!("{app}, through {via}, {verb} {host}")
    }
}

/// The refusal for a host that is not on the list.
pub fn not_allowed(app: &str, via: &str, host: &str) -> String {
    failure(
        kind::NOT_ALLOWED,
        format!(
            "{}: it is not on your list of outside hosts. {ALLOWING_MEANS}",
            allowance_text(app, via, host, "may not contact")
        ),
    )
}

fn label(label: &str) -> bool {
    let bytes = label.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 63
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        && bytes[0] != b'-'
        && bytes[bytes.len() - 1] != b'-'
}

/// Why `host` is not a host a list can hold, if it is not: a DNS name of
/// two labels or more, in lower case, with an optional port. No IP literal
/// (a name whose last label is a number), no user, no path. It is matched
/// exactly as written.
pub fn host_fault(host: &str) -> Option<&'static str> {
    const NAME: &str = "an outside host is a domain name in lower case, with an optional port";
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (host, None),
    };
    let labels: Vec<&str> = name.split('.').collect();
    if name.len() > 253 || labels.len() < 2 || !labels.iter().all(|l| label(l)) {
        return Some(NAME);
    }
    if labels
        .last()
        .is_some_and(|last| last.bytes().all(|b| b.is_ascii_digit()))
    {
        return Some("an outside host is named, not numbered");
    }
    if let Some(port) = port {
        let ok = !port.is_empty()
            && port.len() <= 5
            && port.bytes().all(|b| b.is_ascii_digit())
            && !port.starts_with('0')
            && port.parse::<u32>().is_ok_and(|p| (1..=65535).contains(&p));
        if !ok {
            return Some("that is not a port");
        }
    }
    None
}

/// Why the request is not one this host makes, if it is not.
pub fn request_fault(host: &str, request: &OutsideRequest) -> Option<&'static str> {
    if let Some(fault) = host_fault(host) {
        return Some(fault);
    }
    if request.method != "GET" && request.method != "POST" {
        return Some("an outside request is a GET or a POST");
    }
    let path = request.path.as_bytes();
    if path.first() != Some(&b'/')
        || path.len() > 4096
        || !path
            .iter()
            .all(|b| (0x21..=0x7e).contains(b) && *b != b'#' && *b != b'\\')
    {
        return Some("an outside request's path begins with / and has no fragment");
    }
    if request.method == "GET" && (!request.body.is_empty() || !request.content_type.is_empty()) {
        return Some("a GET has no body");
    }
    if request.body.len() > CAP {
        return Some("an outside request's body is at most 1048576 bytes");
    }
    if request.content_type.len() > 200
        || !request
            .content_type
            .bytes()
            .all(|b| (0x20..=0x7e).contains(&b))
    {
        return Some("that is not a content type");
    }
    None
}

// --------------------------------------------------------------- the list

/// One allowance, as the list's screen shows it. `at`: when it was given (ms).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Allowed {
    pub app: String,
    pub via: String,
    pub host: String,
    pub at: u64,
}

/// The user's list on one network, read from and written to its file whole.
pub struct List {
    path: PathBuf,
}

fn app_name(name: &str) -> bool {
    name.len() <= 18
        && !name.is_empty()
        && name.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
        && name.as_bytes()[0].is_ascii_lowercase()
}

impl List {
    pub fn of(home: &Home, chain: &str, user: &str) -> List {
        let user = if user.is_empty() { "-" } else { user };
        List {
            path: home
                .0
                .join(chain.to_ascii_lowercase())
                .join(user)
                .join("outside.json"),
        }
    }

    /// By app, then via, then host. A file that cannot be read is an empty
    /// list: not found is never allowed.
    pub fn list(&self) -> Vec<Allowed> {
        let mut rows: Vec<Allowed> = std::fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        rows.sort_by(|a, b| (&a.app, &a.via, &a.host).cmp(&(&b.app, &b.via, &b.host)));
        rows
    }

    pub fn has(&self, app: &str, via: &str, host: &str) -> bool {
        self.list()
            .iter()
            .any(|row| row.app == app && row.via == via && row.host == host)
    }

    /// Adds (`allowed`) or removes one; said again, nothing changes.
    pub fn set(&self, app: &str, via: &str, host: &str, allowed: bool, now_ms: u64) -> Result<()> {
        for name in [app, via] {
            if !app_name(name) {
                return Err(anyhow!("{name} is not an app"));
            }
        }
        if let Some(fault) = host_fault(host) {
            return Err(anyhow!("{fault}"));
        }
        let mut rows = self.list();
        let at = rows
            .iter()
            .position(|row| row.app == app && row.via == via && row.host == host);
        match (at, allowed) {
            (Some(_), true) | (None, false) => return Ok(()),
            (Some(at), false) => drop(rows.remove(at)),
            (None, true) => rows.push(Allowed {
                app: app.to_string(),
                via: via.to_string(),
                host: host.to_string(),
                at: now_ms,
            }),
        }
        write_private(&self.path, &serde_json::to_vec_pretty(&rows)?)
            .with_context(|| format!("writing {}", self.path.display()))
    }
}

// ------------------------------------------------------------ the request

/// What makes the requests: one client, with nothing of this network in it.
#[derive(Clone)]
pub struct Client {
    client: reqwest::Client,
    /// `https`. (A test of the request as it is sent uses a plain listener.)
    scheme: &'static str,
}

impl Client {
    /// `authority`: a certificate authority to trust besides the system's (a
    /// development network's), as for the node.
    pub fn new(authority: Option<&[u8]>) -> Result<Client> {
        let mut builder = reqwest::Client::builder()
            // Not followed: the answer is then the redirect itself, which is refused below.
            .redirect(reqwest::redirect::Policy::none())
            .timeout(TIMEOUT)
            .pool_max_idle_per_host(0)
            // What the body IS is what the cap counts: nothing is unpacked here.
            .gzip(false)
            .dns_resolver(std::sync::Arc::new(crate::node::LocalhostResolver));
        if let Some(pem) = authority {
            for certificate in reqwest::Certificate::from_pem_bundle(pem)? {
                builder = builder.add_root_certificate(certificate);
            }
        }
        Ok(Client {
            client: builder.build()?,
            scheme: "https",
        })
    }

    /// Makes the request. Any status is an answer; everything else is a
    /// failure of the kind `host`.
    pub async fn fetch(&self, host: &str, request: OutsideRequest) -> Result<OutsideResponse> {
        let refused = |text: String| anyhow!("{}", failure(kind::HOST, text));
        if let Some(fault) = request_fault(host, &request) {
            return Err(refused(fault.to_string()));
        }
        let url = reqwest::Url::parse(&format!("{}://{host}{}", self.scheme, request.path))
            .map_err(|_| refused("that is not an address".to_string()))?;
        let (name, port) = host.split_once(':').map_or((host, None), |(name, port)| {
            (name, port.parse::<u16>().ok())
        });
        // (What the parser read is what was asked: no user, no other host.)
        let port_is_asked =
            self.scheme != "https" || url.port_or_known_default() == Some(port.unwrap_or(443));
        if url.host_str() != Some(name)
            || !url.username().is_empty()
            || url.password().is_some()
            || !port_is_asked
        {
            return Err(refused("that is not an address of that host".to_string()));
        }
        let mut asked = if request.method == "POST" {
            self.client.post(url).body(request.body)
        } else {
            self.client.get(url)
        };
        // The ONLY header of ours, and only with a body.
        if request.method == "POST" && !request.content_type.is_empty() {
            asked = asked.header(reqwest::header::CONTENT_TYPE, request.content_type);
        }
        let mut response = asked.send().await.map_err(|e| {
            if e.is_timeout() {
                refused(format!(
                    "{host} did not answer in {} seconds",
                    TIMEOUT.as_secs()
                ))
            } else {
                refused(format!("{host} could not be reached"))
            }
        })?;
        let status = response.status();
        if status.is_redirection() && response.headers().contains_key(reqwest::header::LOCATION) {
            return Err(refused(format!(
                "{host} redirected: a redirect is not followed"
            )));
        }
        let too_much = || refused(format!("{host} answered more than {CAP} bytes"));
        if response
            .content_length()
            .is_some_and(|length| length > CAP as u64)
        {
            return Err(too_much());
        }
        let content_type: String = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .chars()
            .take(200)
            .collect();
        let mut body = Vec::new();
        loop {
            let chunk = response.chunk().await.map_err(|e| {
                if e.is_timeout() {
                    refused(format!(
                        "{host} did not answer in {} seconds",
                        TIMEOUT.as_secs()
                    ))
                } else {
                    refused(format!("{host} could not be reached"))
                }
            })?;
            let Some(chunk) = chunk else { break };
            if body.len() + chunk.len() > CAP {
                return Err(too_much());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(OutsideResponse {
            status: status.as_u16(),
            content_type,
            body,
        })
    }
}

#[cfg(test)]
impl Client {
    /// For tests of the request as it is sent: to a plain listener of this machine.
    pub(crate) fn plain() -> Client {
        Client {
            scheme: "http",
            ..Client::new(None).unwrap()
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn get(path: &str) -> OutsideRequest {
        OutsideRequest {
            method: "GET".into(),
            path: path.into(),
            content_type: String::new(),
            body: vec![],
        }
    }

    #[test]
    fn a_host_is_a_domain_name_in_lower_case_with_an_optional_port_and_a_request_names_exactly_it()
    {
        for ok in [
            "chain-a.example",
            "a.b.c.example",
            "chain-a.example:8443",
            "xn--bcher-kva.example",
            "outside.lvh.me:9443",
        ] {
            assert_eq!(host_fault(ok), None, "{ok}");
        }
        for bad in [
            "",
            "example",
            "localhost",
            "1.2.3.4",
            "10.0.0.1:443",
            "a.example.",
            "-a.example",
            "a_b.example",
            "A.example",
            "a.example:",
            "a.example:08",
            "a.example:0",
            "a.example:99999",
            "[::1]",
            " a.example",
            "user@a.example",
            "a.example/x",
            "*.example",
            "a..example",
        ] {
            assert!(host_fault(bad).is_some(), "{bad}");
        }
        assert_eq!(request_fault("a.example", &get("/a?b=c&d=%20")), None);
        for path in ["", "a", "/a#b", "/a\\b", "/a b", "/a\tb", "/é"] {
            assert!(request_fault("a.example", &get(path)).is_some(), "{path}");
        }
        let body = OutsideRequest {
            method: "GET".into(),
            path: "/".into(),
            content_type: String::new(),
            body: vec![1],
        };
        assert_eq!(request_fault("a.example", &body), Some("a GET has no body"));
        let put = OutsideRequest {
            method: "PUT".into(),
            ..get("/")
        };
        assert!(request_fault("a.example", &put).is_some());
        assert_eq!(
            allowance_text("bridge", "bridge", "h.example", "may contact"),
            "bridge may contact h.example"
        );
        assert_eq!(
            allowance_text("bridge", "relay", "h.example", "may contact"),
            "bridge, through relay, may contact h.example"
        );
        assert!(not_allowed("bridge", "relay", "h.example").starts_with("not-allowed: bridge, through relay, may not contact h.example: it is not on your list of outside hosts."));
    }

    #[test]
    fn the_list_is_one_users_on_one_network_added_once_in_order_removed_and_only_of_apps_and_hosts()
    {
        let dir = std::env::temp_dir().join(format!(
            "clpsi-outside-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let home = Home(dir.clone());
        let list = List::of(&home, "C0FFEE", "alice");
        assert!(list.list().is_empty() && !list.has("bridge", "bridge", "a.example"));
        list.set("bridge", "relay", "chain-a.example", true, 3)
            .unwrap();
        list.set("bridge", "bridge", "b.example", true, 2).unwrap();
        list.set("bridge", "bridge", "a.example", true, 1).unwrap();
        // Said again: nothing changes, and the time it was given stays.
        list.set("bridge", "bridge", "a.example", true, 9).unwrap();
        let rows = list.list();
        assert_eq!(
            rows.iter()
                .map(|r| (r.app.as_str(), r.via.as_str(), r.host.as_str(), r.at))
                .collect::<Vec<_>>(),
            [
                ("bridge", "bridge", "a.example", 1),
                ("bridge", "bridge", "b.example", 2),
                ("bridge", "relay", "chain-a.example", 3)
            ]
        );
        // The page's own allowance is not another plugin's, nor another app's page's; exactly the host.
        assert!(list.has("bridge", "bridge", "a.example"));
        assert!(
            !list.has("bridge", "relay", "a.example")
                && !list.has("shop", "bridge", "a.example")
                && !list.has("bridge", "bridge", "x.a.example")
                && !list.has("bridge", "bridge", "a.example:443")
        );
        // Another user, another network: other files.
        assert!(
            List::of(&home, "c0ffee", "bob").list().is_empty()
                && List::of(&home, "beef", "alice").list().is_empty()
        );
        assert_eq!(
            List::of(&home, "c0ffee", "alice").list().len(),
            3,
            "the chain id is one name in either case"
        );
        list.set("bridge", "bridge", "a.example", false, 0).unwrap();
        list.set("bridge", "bridge", "a.example", false, 0).unwrap();
        assert!(
            !list.has("bridge", "bridge", "a.example")
                && list.has("bridge", "relay", "chain-a.example")
        );
        assert!(list.set("Bridge", "bridge", "a.example", true, 0).is_err());
        assert!(list.set("bridge", "bridge", "*.example", true, 0).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A listener that answers every connection with `answer` and keeps what it was sent.
    pub(crate) async fn serve(
        answer: Vec<u8>,
    ) -> (String, tokio::sync::mpsc::UnboundedReceiver<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let (answer, tx) = (answer.clone(), tx.clone());
                tokio::spawn(async move {
                    let mut seen = Vec::new();
                    let mut buffer = [0u8; 4096];
                    // Until the head is whole and, with a body, its bytes are there.
                    loop {
                        let Ok(n) = socket.read(&mut buffer).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        seen.extend_from_slice(&buffer[..n]);
                        let text = String::from_utf8_lossy(&seen).to_string();
                        if let Some(head) = text.find("\r\n\r\n") {
                            let length = text[..head]
                                .lines()
                                .find_map(|l| {
                                    l.to_ascii_lowercase()
                                        .strip_prefix("content-length:")
                                        .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                                })
                                .unwrap_or(0);
                            if seen.len() >= head + 4 + length {
                                break;
                            }
                        }
                    }
                    let _ = tx.send(String::from_utf8_lossy(&seen).to_string());
                    let _ = socket.write_all(&answer).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        (format!("outside.localhost:{port}"), rx)
    }

    fn plain() -> Client {
        Client::plain()
    }

    #[tokio::test]
    async fn the_request_carries_no_cookie_no_authorization_and_no_header_of_this_network() {
        let (host, mut seen) = serve(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nSet-Cookie: a=b\r\nContent-Length: 2\r\n\r\n{}".to_vec()).await;
        let answer = plain().fetch(&host, get("/proof?block=7")).await.unwrap();
        assert_eq!(
            answer,
            OutsideResponse {
                status: 200,
                content_type: "application/json".into(),
                body: b"{}".to_vec()
            }
        );
        let sent = seen.recv().await.unwrap();
        let mut lines = sent.split("\r\n");
        assert_eq!(lines.next(), Some("GET /proof?block=7 HTTP/1.1"));
        let mut names: Vec<String> = lines
            .take_while(|l| !l.is_empty())
            .map(|l| l.split(':').next().unwrap().to_ascii_lowercase())
            .collect();
        names.sort();
        assert_eq!(names, ["accept", "host"], "{sent}");
        // A POST: its content type and its length are the only others. A cookie the first answer set is not sent.
        let post = OutsideRequest {
            method: "POST".into(),
            path: "/p".into(),
            content_type: "application/octet-stream".into(),
            body: vec![1, 2, 3],
        };
        plain().fetch(&host, post).await.unwrap();
        let sent = seen.recv().await.unwrap();
        let mut names: Vec<String> = sent
            .split("\r\n")
            .skip(1)
            .take_while(|l| !l.is_empty())
            .map(|l| l.split(':').next().unwrap().to_ascii_lowercase())
            .collect();
        names.sort();
        assert_eq!(
            names,
            ["accept", "content-length", "content-type", "host"],
            "{sent}"
        );
        assert!(
            sent.starts_with("POST /p HTTP/1.1\r\n")
                && sent.contains("content-type: application/octet-stream\r\n")
                && sent.ends_with("\r\n\r\n\u{1}\u{2}\u{3}"),
            "{sent:?}"
        );
        for word in [
            "cookie",
            "authorization",
            "psibase",
            "origin",
            "referer",
            "user-agent",
        ] {
            assert!(
                !sent.to_ascii_lowercase().contains(word),
                "{word} in {sent}"
            );
        }
    }

    #[tokio::test]
    async fn any_status_is_an_answer_a_redirect_is_not_followed_and_an_answer_over_the_cap_is_refused(
    ) {
        let (host, _) =
            serve(b"HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\n\r\nno".to_vec()).await;
        assert_eq!(plain().fetch(&host, get("/")).await.unwrap().status, 404);

        // The redirect leads to a listener that would say it was reached.
        let (elsewhere, mut reached) =
            serve(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n".to_vec()).await;
        let (host, mut seen) = serve(format!("HTTP/1.1 302 Found\r\nLocation: http://{elsewhere}/taken\r\nContent-Length: 0\r\n\r\n").into_bytes()).await;
        let error = plain()
            .fetch(&host, get("/"))
            .await
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            format!("host: {host} redirected: a redirect is not followed")
        );
        assert!(seen.recv().await.is_some());
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(reached.try_recv().is_err(), "the redirect was followed");

        // Over the cap by its stated length; and by what arrives, with no length stated.
        let (host, _) =
            serve(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\nx", CAP + 1).into_bytes())
                .await;
        assert_eq!(
            plain()
                .fetch(&host, get("/"))
                .await
                .unwrap_err()
                .to_string(),
            format!("host: {host} answered more than 1048576 bytes")
        );
        let mut long = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec();
        long.extend(std::iter::repeat(b'x').take(CAP + 1));
        let (host, _) = serve(long).await;
        assert_eq!(
            plain()
                .fetch(&host, get("/"))
                .await
                .unwrap_err()
                .to_string(),
            format!("host: {host} answered more than 1048576 bytes")
        );
        // Exactly the cap is an answer.
        let mut full = format!("HTTP/1.1 200 OK\r\nContent-Length: {CAP}\r\n\r\n").into_bytes();
        full.extend(std::iter::repeat(b'x').take(CAP));
        let (host, _) = serve(full).await;
        assert_eq!(
            plain().fetch(&host, get("/")).await.unwrap().body.len(),
            CAP
        );

        // Nobody listens.
        let error = plain()
            .fetch("outside.localhost:1", get("/"))
            .await
            .unwrap_err()
            .to_string();
        assert_eq!(error, "host: outside.localhost:1 could not be reached");
        // What is not a request is refused before anything is sent.
        assert!(plain()
            .fetch("127.0.0.1:80", get("/"))
            .await
            .unwrap_err()
            .to_string()
            .starts_with("host: an outside host is named"));
    }
}
