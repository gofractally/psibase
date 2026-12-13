//! Who is signed in at the page in the window, by the node's word.
//!
//! The window's title says it, as a check the user can make before they
//! approve anything: which account, at which app. A page cannot be asked
//! (whatever a page says about itself is the page's to make up), so this
//! program asks the node: it takes the cookies the web view holds for the
//! page's host from the web view's own store and asks that host's
//! `/common/whoami` with them, on the node's own socket. The answer is
//! the node's reading of the session the page's requests carry.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

/// The account the node gives for `cookies` at `host`: `Some(None)` is
/// "nobody"; `None`: the node did not answer.
pub fn whoami(node_socket: &Path, host: &str, cookies: &str) -> Option<Option<String>> {
    // Over the node's own socket: on its ports the node sends a plain
    // HTTP request for the network's name on to HTTPS.
    let mut stream = UnixStream::connect(node_socket).ok()?;
    let limit = Some(Duration::from_secs(5));
    stream.set_read_timeout(limit).ok()?;
    stream.set_write_timeout(limit).ok()?;
    // No header of a page's choosing goes in: the host and the cookies are
    // checked for line ends by the caller's source (the cookie store).
    if host.contains(['\r', '\n']) || cookies.contains(['\r', '\n']) {
        return None;
    }
    let cookie = if cookies.is_empty() {
        String::new()
    } else {
        format!("Cookie: {cookies}\r\n")
    };
    write!(stream, "GET /common/whoami HTTP/1.1\r\nHost: {host}\r\n{cookie}Accept: application/json\r\nConnection: close\r\n\r\n").ok()?;
    let mut answer = Vec::new();
    let _ = stream.take(65536).read_to_end(&mut answer);
    let text = String::from_utf8_lossy(&answer);
    let (head, body) = text.split_once("\r\n\r\n")?;
    match head.lines().next()?.split(' ').nth(1)? {
        "200" => account_of(body),
        // A host with no such thing as a session (a node-local service's).
        "404" => Some(None),
        _ => None,
    }
}

/// `{"account": "alice"}` or `{"account": null}`.
fn account_of(body: &str) -> Option<Option<String>> {
    let value: serde_json::Value = serde_json::from_str(body.trim()).ok()?;
    match value.get("account")? {
        serde_json::Value::Null => Some(None),
        serde_json::Value::String(name) if is_account_name(name) => Some(Some(name.clone())),
        _ => None,
    }
}

/// What is shown is an account name and nothing else.
fn is_account_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'+')
}

/// Whether a cookie of `domain` is sent to `host`.
pub fn cookie_applies(domain: &str, host: &str) -> bool {
    let domain = domain.trim_start_matches('.').to_ascii_lowercase();
    host == domain
        || host
            .strip_suffix(&domain)
            .is_some_and(|rest| rest.ends_with('.'))
}

/// The title of the window.
///
/// What this program vouches for comes first and has one form: the account
/// (or that there is none), the host, the chain's head. The page's own
/// title is last, after a dash, and cut: a page cannot push what is
/// vouched for out of sight or write something that reads as it.
pub fn title(at: Option<(&str, Option<&Option<String>>)>, state: &str, page_title: &str) -> String {
    let Some((host, who)) = at else {
        return format!("psibrowser — {state}");
    };
    let who = match who {
        Some(Some(account)) => account.as_str(),
        Some(None) => "not signed in",
        None => "…",
    };
    let page: String = page_title
        .chars()
        .filter(|c| !c.is_control())
        .take(60)
        .collect();
    if page.is_empty() {
        format!("{who} · {host} · {state}")
    } else {
        format!("{who} · {host} · {state} — {page}")
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::NSString;

    /// Gives `then` the `Cookie` header the web view (a `WKWebView`) would
    /// send to `host`: every cookie of its store that applies. `then` runs
    /// later, on the main thread.
    pub fn cookies_for(webview: &AnyObject, host: String, then: impl Fn(String) + 'static) {
        // SAFETY: messages a WKWebView, its configuration, its data store,
        // the store's cookies and an NSHTTPCookie answer; the block is
        // copied by the callee.
        unsafe {
            let configuration: *mut AnyObject = msg_send![webview, configuration];
            let store: *mut AnyObject = msg_send![configuration, websiteDataStore];
            let jar: *mut AnyObject = msg_send![store, httpCookieStore];
            if jar.is_null() {
                return;
            }
            let block = block2::RcBlock::new(move |cookies: *mut AnyObject| {
                let mut header = String::new();
                let count: usize = if cookies.is_null() {
                    0
                } else {
                    msg_send![cookies, count]
                };
                for index in 0..count {
                    let cookie: *mut AnyObject = msg_send![cookies, objectAtIndex: index];
                    let (name, value, domain): (*mut NSString, *mut NSString, *mut NSString) = (
                        msg_send![cookie, name],
                        msg_send![cookie, value],
                        msg_send![cookie, domain],
                    );
                    let (Some(name), Some(value), Some(domain)) =
                        (name.as_ref(), value.as_ref(), domain.as_ref())
                    else {
                        continue;
                    };
                    if super::cookie_applies(&domain.to_string(), &host) {
                        if !header.is_empty() {
                            header.push_str("; ");
                        }
                        header.push_str(&format!("{name}={value}"));
                    }
                }
                then(header);
            });
            let _: () = msg_send![jar, getAllCookies: &*block];
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos::cookies_for;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nodes_answer() {
        assert_eq!(
            account_of("{\"account\":\"alice\"}"),
            Some(Some("alice".to_string()))
        );
        assert_eq!(account_of("{\"account\":null}\n"), Some(None));
        // Not an account name: not shown as one.
        assert_eq!(account_of("{\"account\":\"alice · bank.example\"}"), None);
        assert_eq!(account_of("{\"account\":\"\"}"), None);
        assert_eq!(account_of("{}"), None);
        assert_eq!(account_of("<html>"), None);
    }

    #[test]
    fn which_cookies_go_to_a_host() {
        assert!(cookie_applies("www.psinet.example", "www.psinet.example"));
        assert!(cookie_applies(".psinet.example", "www.psinet.example"));
        assert!(!cookie_applies(
            "tokens.psinet.example",
            "www.psinet.example"
        ));
        assert!(!cookie_applies("net.example", "www.psinet.example"));
    }

    #[test]
    fn the_title_puts_what_is_vouched_for_first() {
        let alice = Some("alice".to_string());
        assert_eq!(title(None, "block 7", "anything"), "psibrowser — block 7");
        assert_eq!(
            title(
                Some(("tokens.psinet.example", Some(&alice))),
                "block 7",
                "Wallet"
            ),
            "alice · tokens.psinet.example · block 7 — Wallet"
        );
        assert_eq!(
            title(Some(("tokens.psinet.example", Some(&None))), "block 7", ""),
            "not signed in · tokens.psinet.example · block 7"
        );
        assert_eq!(
            title(Some(("tokens.psinet.example", None)), "block 7", ""),
            "… · tokens.psinet.example · block 7"
        );
        // A page's title is cut and cannot break the line.
        let long = format!("bob · bank.example · block 9\n{}", "x".repeat(200));
        let shown = title(Some(("evil.psinet.example", Some(&None))), "block 7", &long);
        assert!(shown.starts_with("not signed in · evil.psinet.example · block 7 — bob"));
        assert!(!shown.contains('\n'));
        assert!(shown.chars().count() < 120);
    }
}
