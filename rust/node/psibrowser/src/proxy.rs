//! The network's own name, answered by this node: a proxy inside this
//! program.
//!
//! WebKit counts every `*.localhost` name as a site of its own, so under
//! local names the supervisor's frame in an app's page is another site's
//! frame and gets none of its cookies (gofractally/psibase#2376: "Safari
//! can only be tested on HTTPS under a registered domain"). A network has
//! to be shown under a name WebKit takes for one site: its own domain.
//!
//! So the web view is given a proxy (a public setting of its data store,
//! macOS 14 and later) and every connection it makes comes here.
//!
//! * A connection to the network's name or a subdomain of it is joined to
//!   the node of this process, and to nothing else: the name is never
//!   looked up, on the HTTPS port only, and what the network's pages are
//!   made of cannot come from another machine.
//! * Any other connection is passed on to where it was going, untouched:
//!   an app that talks to a service of somebody else's (a Bitcoin API, a
//!   price feed) reaches it as it would from any browser. Over TLS this
//!   program sees the name and the port and nothing of what is said.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

/// What the proxy joins the window to.
#[derive(Debug, Clone)]
pub struct Route {
    /// The network's name: it and its subdomains are the node's.
    pub name: String,
    /// The node's TLS port on loopback.
    pub node_port: u16,
}

fn is_or_is_under(name: &str, parent: &str) -> bool {
    name == parent
        || name
            .strip_suffix(parent)
            .is_some_and(|rest| rest.ends_with('.') && rest.len() > 1)
}

impl Route {
    /// Whether a `CONNECT` to `authority` is one to the node.
    pub fn takes(&self, authority: &str) -> bool {
        let Some((host, port)) = authority.rsplit_once(':') else {
            return false;
        };
        port == "443" && is_or_is_under(&host.to_ascii_lowercase(), &self.name)
    }
}

/// Where a request that is not for the network goes: the host and port of
/// a `CONNECT`'s target, or of the absolute URL of a plain HTTP request
/// (`None`: neither).
pub fn elsewhere(method: &str, target: &str) -> Option<(String, u16)> {
    let (authority, default_port) = if method == "CONNECT" {
        (target, None)
    } else {
        (
            target
                .strip_prefix("http://")?
                .split(['/', '?', '#'])
                .next()?,
            Some(80),
        )
    };
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    // `[::1]:443`, `host:443`, `host`
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, Some(port.parse::<u16>().ok()?)),
        _ => (authority, None),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    (!host.is_empty()).then(|| (host.to_string(), port.or(default_port).unwrap_or(443)))
}

/// A client's request head, whole (up to its empty line).
fn read_head(stream: &mut TcpStream) -> Option<Vec<u8>> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 16384 || stream.read(&mut byte).ok()? == 0 {
            return None;
        }
        head.push(byte[0]);
    }
    Some(head)
}

/// Passes bytes both ways until either side is done.
fn join(client: TcpStream, other: TcpStream) {
    let (Ok(mut client_in), Ok(mut other_out)) = (client.try_clone(), other.try_clone()) else {
        return;
    };
    let up = std::thread::spawn(move || {
        let _ = std::io::copy(&mut client_in, &mut other_out);
        let _ = other_out.shutdown(Shutdown::Write);
    });
    let (mut other_in, mut client_out) = (other, client);
    let _ = std::io::copy(&mut other_in, &mut client_out);
    let _ = client_out.shutdown(Shutdown::Write);
    let _ = up.join();
}

fn refuse(client: &mut TcpStream, status: &str) {
    let _ = client.write_all(
        format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes(),
    );
}

fn serve(mut client: TcpStream, route: &Route) {
    let _ = client.set_read_timeout(Some(Duration::from_secs(30)));
    let Some(head) = read_head(&mut client) else {
        return;
    };
    let text = String::from_utf8_lossy(&head).into_owned();
    let mut first = text.lines().next().unwrap_or("").split(' ');
    let (Some(method), Some(target)) = (first.next(), first.next()) else {
        return;
    };
    let Some((host, port)) = elsewhere(method, target) else {
        return refuse(&mut client, "400 Bad Request");
    };
    let _ = client.set_read_timeout(None);
    if is_or_is_under(&host.to_ascii_lowercase(), &route.name) {
        // The network's name: this node, over TLS, and nothing else. (A
        // plain HTTP request for it, or another port, has nowhere to go:
        // the name is not looked up.)
        if method != "CONNECT" || !route.takes(target) {
            return refuse(&mut client, "403 Forbidden");
        }
        let Ok(node) = TcpStream::connect((Ipv4Addr::LOCALHOST, route.node_port)) else {
            return refuse(&mut client, "502 Bad Gateway");
        };
        if client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .is_ok()
        {
            join(client, node);
        }
        return;
    }
    // Somebody else's: passed on as it came.
    let Ok(mut there) = TcpStream::connect((host.as_str(), port)) else {
        return refuse(&mut client, "502 Bad Gateway");
    };
    if method == "CONNECT" {
        if client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .is_err()
        {
            return;
        }
    } else {
        // A plain HTTP request names its target as a whole URL to a proxy
        // and as a path to the server itself.
        let path = target
            .strip_prefix("http://")
            .and_then(|rest| rest.find('/').map(|at| &rest[at..]))
            .unwrap_or("/");
        let rest = text.split_once("\r\n").map_or("\r\n", |(_, rest)| rest);
        let version = first.next().unwrap_or("HTTP/1.1");
        if there
            .write_all(format!("{method} {path} {version}\r\n{rest}").as_bytes())
            .is_err()
        {
            return;
        }
    }
    join(client, there);
}

/// Starts the proxy on a loopback port of its own and returns where.
pub fn start(route: Route) -> std::io::Result<SocketAddr> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let address = listener.local_addr()?;
    std::thread::Builder::new()
        .name("psibrowser-proxy".to_string())
        .spawn(move || {
            for client in listener.incoming().flatten() {
                let route = route.clone();
                let _ = std::thread::Builder::new()
                    .name("psibrowser-proxy-connection".to_string())
                    .spawn(move || serve(client, &route));
            }
        })?;
    Ok(address)
}

#[cfg(target_os = "macos")]
mod macos {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send, sel};
    use std::ffi::{c_char, c_void, CString};
    use std::net::SocketAddr;

    #[link(name = "Network", kind = "framework")]
    extern "C" {
        fn nw_endpoint_create_host(hostname: *const c_char, port: *const c_char) -> *mut c_void;
        fn nw_proxy_config_create_http_connect(
            endpoint: *mut c_void,
            tls_options: *mut c_void,
        ) -> *mut c_void;
    }

    /// Gives the data store of `webview` (a `WKWebView`) the proxy at
    /// `address` as its only one. Returns whether the store took it.
    pub fn use_proxy(webview: &AnyObject, address: SocketAddr) -> bool {
        let (Ok(host), Ok(port)) = (
            CString::new(address.ip().to_string()),
            CString::new(address.port().to_string()),
        ) else {
            return false;
        };
        // SAFETY: Network.framework calls with valid C strings (their
        // results are objects the array then holds); messages a WKWebView,
        // its configuration and its data store answer, the setter only
        // after the store says it has it (macOS 14).
        unsafe {
            let endpoint = nw_endpoint_create_host(host.as_ptr(), port.as_ptr());
            if endpoint.is_null() {
                return false;
            }
            let config = nw_proxy_config_create_http_connect(endpoint, std::ptr::null_mut());
            if config.is_null() {
                return false;
            }
            let configuration: *mut AnyObject = msg_send![webview, configuration];
            let store: *mut AnyObject = msg_send![configuration, websiteDataStore];
            let Some(store) = store.as_ref() else {
                return false;
            };
            let setter = sel!(setProxyConfigurations:);
            let answers: bool = msg_send![store, respondsToSelector: setter];
            if !answers {
                return false;
            }
            let list: *mut AnyObject =
                msg_send![class!(NSArray), arrayWithObject: config.cast::<AnyObject>()];
            let _: () = msg_send![store, setProxyConfigurations: list];
            true
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos::use_proxy;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_network_on_its_https_port() {
        let route = Route {
            name: "psinet.example".to_string(),
            node_port: 1,
        };
        for yes in [
            "psinet.example:443",
            "tokens.psinet.example:443",
            "A.B.PSINET.example:443",
        ] {
            assert!(route.takes(yes), "{yes}");
        }
        for no in [
            "psinet.example:80",
            "psinet.example",
            "evilpsinet.example:443",
            "psinet.example.evil.com:443",
            "example.com:443",
            ".psinet.example:443",
            "127.0.0.1:443",
        ] {
            assert!(!route.takes(no), "{no}");
        }
    }

    #[test]
    fn where_other_requests_go() {
        let to = |host: &str, port| Some((host.to_string(), port));
        assert_eq!(
            elsewhere("CONNECT", "api.example.com:443"),
            to("api.example.com", 443)
        );
        assert_eq!(elsewhere("CONNECT", "[::1]:8443"), to("::1", 8443));
        assert_eq!(
            elsewhere("GET", "http://example.com/a?b"),
            to("example.com", 80)
        );
        assert_eq!(
            elsewhere("POST", "http://example.com:8080"),
            to("example.com", 8080)
        );
        assert_eq!(elsewhere("GET", "/a"), None);
        assert_eq!(elsewhere("GET", "http://user@example.com/"), None);
        assert_eq!(elsewhere("CONNECT", "example.com:notaport"), None);
    }

    /// A server that answers one line to what it hears: `<name> heard <5 bytes>`.
    fn listener(name: &'static str) -> u16 {
        let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in server.incoming().flatten() {
                let mut got = [0u8; 5];
                if stream.read_exact(&mut got).is_ok() {
                    let _ = stream.write_all(format!("{name} heard ").as_bytes());
                    let _ = stream.write_all(&got);
                    // Closing with something unread would reset the
                    // connection and lose the answer: read the rest.
                    let _ = stream.shutdown(Shutdown::Write);
                    let _ = std::io::copy(&mut stream, &mut std::io::sink());
                }
            }
        });
        port
    }

    #[test]
    fn the_networks_name_is_this_node_and_any_other_goes_where_it_was_going() {
        let node_port = listener("node");
        let other_port = listener("other");
        let proxy = start(Route {
            name: "psinet.example".to_string(),
            node_port,
        })
        .unwrap();
        let ask = |target: &str| {
            let mut stream = TcpStream::connect(proxy).unwrap();
            write!(
                stream,
                "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n"
            )
            .unwrap();
            let mut status = [0u8; 12];
            stream.read_exact(&mut status).unwrap();
            (String::from_utf8_lossy(&status).to_string(), stream)
        };
        let say = |mut stream: TcpStream| {
            let mut rest = [0u8; 27];
            stream.read_exact(&mut rest).unwrap(); // " Connection Established\r\n\r\n"
            stream.write_all(b"hello").unwrap();
            stream.shutdown(Shutdown::Write).unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).unwrap();
            answer
        };
        // The network's name, never looked up: the node.
        let (status, stream) = ask("tokens.psinet.example:443");
        assert_eq!(status, "HTTP/1.1 200");
        assert_eq!(say(stream), "node heard hello");
        // The network's name on another port, or over plain HTTP: nowhere.
        assert_eq!(ask("psinet.example:80").0, "HTTP/1.1 403");
        assert_eq!(
            ask(&format!("tokens.psinet.example:{other_port}")).0,
            "HTTP/1.1 403"
        );
        // Somebody else's server: reached as it is, not the node.
        let (status, stream) = ask(&format!("127.0.0.1:{other_port}"));
        assert_eq!(status, "HTTP/1.1 200");
        assert_eq!(say(stream), "other heard hello");
        // And over plain HTTP: the request line becomes a path.
        let mut stream = TcpStream::connect(proxy).unwrap();
        write!(
            stream,
            "GET http://127.0.0.1:{other_port}/x HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"
        )
        .unwrap();
        stream.shutdown(Shutdown::Write).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert_eq!(
            answer, "other heard GET /",
            "the first five bytes the server was sent"
        );
        // Nothing listens there: said so.
        assert_eq!(ask("127.0.0.1:1").0, "HTTP/1.1 502");
    }
}
