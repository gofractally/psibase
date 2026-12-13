//! Which endpoints a plugin may not POST to through this relay.
//!
//! A plugin's request goes out from the supervisor's origin with the
//! visitor's cookies for the plugin's own host. The node's routes under
//! `/common/` that set a host's cookies (`set-host-cookie`, `end-session`,
//! `accept-session`, `enter`, `transit/...`) believe the supervisor's
//! origin: through this relay an app's plugin would be believed too, and
//! could put a session of its choosing on its own host, which an app's
//! origin is not trusted to do (gofractally/psibase#2393). So no POST to
//! `common/` is relayed for a plugin. Reads (`get-json`) are: the routes
//! that set cookies take no GET.
//!
//! The endpoint is joined to the app's address and resolved by the browser,
//! which removes dot segments (written plainly or percent-encoded), takes a
//! backslash for a slash and drops tabs and line ends. Rather than repeat
//! that here, an endpoint whose path a browser would rewrite is refused.

/// The path of the endpoint is one a browser sends as written: no empty,
/// `.` or `..` segment, no percent-encoding, backslash, space or control
/// character. A query is not looked at: the node's routes match the path.
fn sent_as_written(path: &str) -> bool {
    if path.is_empty() {
        return true;
    }
    path.split('/').enumerate().all(|(i, segment)| {
        let last = i + 1 == path.split('/').count();
        (!segment.is_empty() || (last && i != 0))
            && segment != "."
            && segment != ".."
            && segment
                .bytes()
                .all(|b| b > 0x20 && b < 0x7f && b != b'%' && b != b'\\')
    })
}

/// True if a plugin's POST to `endpoint` (as given to `normalize_endpoint`:
/// at most one leading slash removed) is not relayed.
pub fn refused_post(endpoint: &str) -> bool {
    let path = endpoint.split(['?', '#']).next().unwrap_or("");
    if !sent_as_written(path) {
        return true;
    }
    let first = path.split('/').next().unwrap_or("");
    first.eq_ignore_ascii_case("common")
}

#[cfg(test)]
mod tests {
    use super::refused_post;

    #[test]
    fn what_plugins_post_today_is_relayed() {
        for endpoint in [
            "graphql",
            "push_transaction",
            "login",
            "ws-ticket",
            "api/v1/thing?x=%2e%2e",
            "a/b/",
            "",
        ] {
            assert!(!refused_post(endpoint), "{endpoint}");
        }
    }

    #[test]
    fn the_routes_that_set_a_hosts_cookies_are_not() {
        for endpoint in [
            "common/set-host-cookie",
            "common/end-session",
            "common/accept-session",
            "common/enter",
            "common/transit/otk/tokens",
            "common",
            "common/",
            "common?x",
            "common/set-host-cookie?x=1",
            "common/set-host-cookie#x",
            "COMMON/set-host-cookie",
        ] {
            assert!(refused_post(endpoint), "{endpoint}");
        }
    }

    #[test]
    fn nor_a_path_the_browser_would_rewrite_into_one() {
        for endpoint in [
            "/common/set-host-cookie",
            "x/../common/set-host-cookie",
            "./common/set-host-cookie",
            "x/%2e%2e/common/set-host-cookie",
            "x/.%2E/common/set-host-cookie",
            "%63ommon/set-host-cookie",
            "\\common/set-host-cookie",
            "x\\..\\common/set-host-cookie",
            "x//common",
            "\tcommon/set-host-cookie",
            "com\nmon/set-host-cookie",
            " common/set-host-cookie",
            "..",
            ".",
        ] {
            assert!(refused_post(endpoint), "{endpoint:?}");
        }
    }
}
