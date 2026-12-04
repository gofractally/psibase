//! The window's only way out: a proxy inside this program.
//!
//! WebKit counts every `*.localhost` name as a site of its own, so under
//! local names the supervisor's frame in an app's page is another site's
//! frame and gets none of its cookies (gofractally/psibase#2376: "Safari
//! can only be tested on HTTPS under a registered domain"). A network has
//! to be shown under a name WebKit takes for one site: its own domain.
//!
//! So the web view is given a proxy (a public setting of its data store,
//! macOS 14 and later) and every connection it makes comes here. A
//! connection to the network's name or a subdomain of it, on the HTTPS
//! port, is joined to the node of this process; any other is refused. The
//! name is never looked up and nothing a page asks for leaves this
//! machine: the window can reach the node and nothing else.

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
    name == parent || name.strip_suffix(parent).is_some_and(|rest| rest.ends_with('.') && rest.len() > 1)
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

/// The request head of a client: its first line's method and target.
fn read_head(stream: &mut TcpStream) -> Option<(String, String)> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 8192 || stream.read(&mut byte).ok()? == 0 {
            return None;
        }
        head.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&head);
    let mut first = text.lines().next()?.split(' ');
    Some((first.next()?.to_string(), first.next()?.to_string()))
}

fn serve(mut client: TcpStream, route: &Route) {
    let _ = client.set_read_timeout(Some(Duration::from_secs(30)));
    let Some((method, target)) = read_head(&mut client) else {
        return;
    };
    if method != "CONNECT" || !route.takes(&target) {
        // Not the network: there is nowhere else to go from here.
        let _ = client.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let Ok(node) = TcpStream::connect((Ipv4Addr::LOCALHOST, route.node_port)) else {
        let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    if client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").is_err() {
        return;
    }
    let _ = client.set_read_timeout(None);
    let (Ok(mut client_in), Ok(mut node_out)) = (client.try_clone(), node.try_clone()) else {
        return;
    };
    let up = std::thread::spawn(move || {
        let _ = std::io::copy(&mut client_in, &mut node_out);
        let _ = node_out.shutdown(Shutdown::Write);
    });
    let (mut node_in, mut client_out) = (node, client);
    let _ = std::io::copy(&mut node_in, &mut client_out);
    let _ = client_out.shutdown(Shutdown::Write);
    let _ = up.join();
}

/// Starts the proxy on a loopback port of its own and returns where.
pub fn start(route: Route) -> std::io::Result<SocketAddr> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let address = listener.local_addr()?;
    std::thread::Builder::new().name("psibrowser-proxy".to_string()).spawn(move || {
        for client in listener.incoming().flatten() {
            let route = route.clone();
            let _ = std::thread::Builder::new().name("psibrowser-proxy-connection".to_string()).spawn(move || serve(client, &route));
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
        fn nw_proxy_config_create_http_connect(endpoint: *mut c_void, tls_options: *mut c_void) -> *mut c_void;
    }

    /// Gives the data store of `webview` (a `WKWebView`) the proxy at
    /// `address` as its only one. Returns whether the store took it.
    pub fn use_proxy(webview: &AnyObject, address: SocketAddr) -> bool {
        let (Ok(host), Ok(port)) = (CString::new(address.ip().to_string()), CString::new(address.port().to_string())) else {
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
            let list: *mut AnyObject = msg_send![class!(NSArray), arrayWithObject: config.cast::<AnyObject>()];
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
        let route = Route { name: "psinet.example".to_string(), node_port: 1 };
        for yes in ["psinet.example:443", "tokens.psinet.example:443", "A.B.PSINET.example:443"] {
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
    fn a_connection_to_the_network_is_joined_to_the_node_and_any_other_is_refused() {
        // A "node" that answers one line.
        let node = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let node_port = node.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in node.incoming().flatten() {
                let mut got = [0u8; 5];
                if stream.read_exact(&mut got).is_ok() {
                    let _ = stream.write_all(b"node heard ");
                    let _ = stream.write_all(&got);
                }
            }
        });
        let proxy = start(Route { name: "psinet.example".to_string(), node_port }).unwrap();
        let ask = |target: &str| {
            let mut stream = TcpStream::connect(proxy).unwrap();
            write!(stream, "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n").unwrap();
            let mut status = [0u8; 12];
            stream.read_exact(&mut status).unwrap();
            (String::from_utf8_lossy(&status).to_string(), stream)
        };
        let (status, mut stream) = ask("tokens.psinet.example:443");
        assert_eq!(status, "HTTP/1.1 200");
        let mut rest = [0u8; 27];
        stream.read_exact(&mut rest).unwrap(); // " Connection Established\r\n\r\n"
        stream.write_all(b"hello").unwrap();
        let mut answer = String::new();
        stream.shutdown(Shutdown::Write).unwrap();
        stream.read_to_string(&mut answer).unwrap();
        assert_eq!(answer, "node heard hello");
        assert_eq!(ask("example.com:443").0, "HTTP/1.1 403");
        assert_eq!(ask("psinet.example:80").0, "HTTP/1.1 403");
    }
}
