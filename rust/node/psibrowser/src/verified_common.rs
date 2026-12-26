//! Pages that run before a site is open. All executable bytes are built
//! into the browser. The node's only part in a sign-in is the API result.
//! Keep in sync with CommonApi.cpp and XSignup.cpp.
use crate::verified_transport::Response;

fn response(status: u16, mime: &str, body: impl Into<Vec<u8>>, cache: &str) -> Response {
    Response {
        status,
        headers: vec![
            ("Content-Type".into(), mime.into()),
            ("Cache-Control".into(), cache.into()),
            ("X-Content-Type-Options".into(), "nosniff".into()),
        ],
        body: body.into(),
    }
}

fn error(status: u16, text: &str) -> Response {
    response(status, "text/plain", text, "no-store")
}

fn label(text: &str) -> bool {
    (1..=63).contains(&text.len())
        && !text.starts_with('-')
        && !text.ends_with('-')
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

// Only a DNS host and optional numeric port may reach a CSP directive.
fn domain(root: &str) -> Option<&str> {
    let host = match root.split_once(':') {
        Some((host, port))
            if port.bytes().all(|b| b.is_ascii_digit())
                && port.parse::<u16>().is_ok_and(|n| n != 0) =>
        {
            host
        }
        Some(_) => return None,
        None => root,
    };
    (host.len() <= 253 && host.split('.').all(label)).then_some(host)
}

// Match CommonApi's application/x-www-form-urlencoded fields, including
// the first occurrence of a name, and a literal '%' for a bad escape.
fn field<'a>(form: &'a str, name: &str) -> Option<&'a str> {
    form.split('&')
        .filter_map(|pair| pair.split_once('='))
        .find_map(|(k, v)| (k == name).then_some(v))
}

fn decode(value: &str) -> Option<String> {
    let mut src = value.as_bytes();
    let mut out = Vec::new();
    while let Some((&b, rest)) = src.split_first() {
        src = rest;
        if let (b'%', [hi, lo, tail @ ..]) = (b, rest) {
            if let (Some(a), Some(c)) = ((*hi as char).to_digit(16), (*lo as char).to_digit(16)) {
                out.push((a * 16 + c) as u8);
                src = tail;
                continue;
            }
        }
        out.push(if b == b'+' { b' ' } else { b });
    }
    String::from_utf8(out).ok()
}

fn local_path(form: &str) -> Option<String> {
    let path = decode(field(form, "path").unwrap_or("/"))?;
    (path.len() <= 2048
        && path.starts_with('/')
        && !path.starts_with("//")
        && !path.bytes().any(|b| b.is_ascii_control() || b == b'\\'))
    .then_some(path)
}

fn escape(path: &str) -> String {
    path.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn enter(root: &str, app: &str, form: &str, returned: bool) -> Response {
    if domain(root).is_none() || !label(app) {
        return error(404, "Not an app's host");
    }
    let Some(path) = local_path(form) else {
        return error(400, "Bad path");
    };
    let state = if !returned {
        ""
    } else if field(form, "mode").is_some() {
        return error(400, "Bad sign-in request");
    } else if field(form, "again").and_then(decode).as_deref() == Some("1") {
        r#" data-returning="1" data-again="1""#
    } else {
        r#" data-returning="1""#
    };
    let path = escape(&path);
    let body = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta name="referrer" content="no-referrer"><title>Signing in</title><link rel="stylesheet" href="/common/enter.css"></head><body data-root="{root}" data-app="{app}" data-path="{path}"{state}><main><div class="mark" aria-hidden="true"></div><p id="status" role="status"></p><p id="ways" hidden><a id="again">Try again</a> &middot; <a id="on">Go on without it</a></p></main><script src="/common/enter.js"></script></body></html>"#
    );
    let mut reply = response(200, "text/html", body, "no-store");
    reply.headers.push(("Content-Security-Policy".into(),format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; frame-src vault.{root} supervisor.{root}; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"
    )));
    reply
}

/// After a supervisor form POST to /common/enter was accepted (200). The
/// caller validates the origin and handles cookies separately. No token or
/// upstream response text is included. A GET cannot set the returning flag.
pub fn returning(root: &str, app: &str, form: &[u8]) -> Response {
    match std::str::from_utf8(form) {
        Ok(data) => enter(root, app, data, true),
        Err(_) => error(400, "Bad sign-in request"),
    }
}

/// After an accepted switch POST to /common/enter (303), the only allowed
/// redirect is the local path from that same form.
pub fn switch_path(form: &[u8]) -> Option<String> {
    let data = std::str::from_utf8(form).ok()?;
    if decode(field(data, "mode")?)? != "switch"
        || decode(field(data, "visitorOnly").unwrap_or(""))? == "1"
    {
        return None;
    }
    local_path(data)
}

/// A successful /common/accept-session POST must navigate from a document
/// on the app's host for its strict session cookie to be sent.
pub fn accepted(form: &[u8]) -> Response {
    let Some(path) = std::str::from_utf8(form).ok().and_then(local_path) else {
        return error(400, "Bad sign-in request");
    };
    let path = escape(&path);
    let page = format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta name="referrer" content="no-referrer"><meta http-equiv="refresh" content="0;url={path}"><title>Signing in</title></head><body><a href="{path}">Continue</a></body></html>"#
    );
    let mut result = response(200, "text/html", page, "no-store");
    result.headers.push((
        "Content-Security-Policy".into(),
        "default-src 'none'; base-uri 'none'; form-action 'none'".into(),
    ));
    result
}

fn json_string(value: &str) -> Response {
    // All callers pass validated DNS labels or a hex chain ID.
    let mut reply = response(200, "application/json", format!(r#""{value}""#), "no-store");
    for (name, value) in [
        ("Access-Control-Allow-Origin", "*"),
        (
            "Access-Control-Allow-Methods",
            "POST, GET, OPTIONS, HEAD, PUT, DELETE",
        ),
        ("Access-Control-Allow-Headers", "*"),
    ] {
        reply.headers.push((name.into(), value.into()));
    }
    reply
}

fn signup(path: &str) -> Option<Response> {
    macro_rules! asset {
        ($name:literal) => {
            include_str!(concat!("../../../../packages/local/XSignup/ui/src/", $name))
        };
    }
    let (mime, bytes) = match path {
        "/" => ("text/html", asset!("index.html")),
        "/ready" => ("text/html", asset!("ready.html")),
        "/how.js" => ("text/javascript", asset!("how.js")),
        "/ready.js" => ("text/javascript", asset!("ready.js")),
        "/common.js" => ("text/javascript", asset!("common.js")),
        "/signup.css" => ("text/css", asset!("signup.css")),
        _ => return None,
    };
    let mut result = response(200, mime, bytes, "no-cache");
    // No provider-supplied URL may become a navigation in this profile.
    // This edition supports the local provider, not external OAuth flows.
    if path == "/how.js" {
        let Some((before, after)) = bytes.split_once(
            r#"location.replace(typeof begun.url === "string" && begun.url ? begun.url : "#,
        ) else {
            return Some(error(500, "Incompatible sign-up template"));
        };
        result.body = [
            before,
            r#"if (begun.url) throw new Error("External sign-up is unavailable in verified mode.");
                location.replace("#,
            after,
        ]
        .concat()
        .into_bytes();
    }
    result
        .headers
        .push(("Referrer-Policy".into(), "no-referrer".into()));
    if mime == "text/html" {
        result.headers.push(("Content-Security-Policy".into(), "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src data:; form-action 'none'; frame-ancestors 'none'; base-uri 'none'".into()));
    }
    Some(result)
}

const INVITE_RECORD: &str = r#"<script type="application/json" id="invite-record">"#;

fn invite_id(target: &str) -> Option<&str> {
    let path = target.split_once('?').map_or(target, |(p, _)| p);
    let id = path.strip_prefix("/i/")?;
    // The spelling used by Invite/query-service/src/lib.rs::id_of.
    if id.is_empty()
        || id.len() > 7
        || (id.len() > 1 && id.starts_with('0'))
        || !id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        || target.contains('#')
    {
        return None;
    }
    u32::from_str_radix(id, 36).ok().map(|_| id)
}

/// Only on the pinned invite host. Never send the browser fragment.
pub fn is_invite(target: &str) -> bool {
    invite_id(target).is_some()
}

/// The service exposes this record in its page rather than a separate
/// API. Decode only those fields the pinned accept.js reads. The actor,
/// amounts and state are data reported by the node, not verified history.
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Invitation {
    id: String,
    network: String,
    inviter: String,
    fuel: String,
    gift: String,
    favor: String,
    state: String,
    account: String,
    expires: u32,
    secret: String,
}

fn invitation_data(root: &str, target: &str, body: &[u8]) -> Option<String> {
    if body.len() > 64 * 1024 {
        return None;
    }
    let text = std::str::from_utf8(body).ok()?;
    let (_, after) = text.split_once(INVITE_RECORD)?;
    if after.contains(INVITE_RECORD) {
        return None;
    }
    let (json, _) = after.split_once("</script>")?;
    let mut item: Invitation = serde_json::from_str(json).ok()?;
    if item.id != invite_id(target)?
        || !matches!(
            item.state.as_str(),
            "open" | "expired" | "cancelled" | "used" | "unknown"
        )
        || item.secret.len() > 4096
        || !item
            .secret
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        || [&item.inviter, &item.fuel, &item.gift, &item.favor]
            .iter()
            .any(|s| s.len() > 256 || s.chars().any(char::is_control))
    {
        return None;
    }
    item.network = domain(root)?.to_owned();
    // The registered account is visible only to the inviter. No account
    // is needed to accept a gift; neither are sealed keys of closed links.
    item.account.clear();
    if item.state != "open" {
        item.secret.clear();
    }
    // JSON escapes alone do not protect a script element from HTML parsing.
    Some(
        serde_json::to_string(&item)
            .ok()?
            .replace('<', r"\u003c")
            .replace('>', r"\u003e")
            .replace('&', r"\u0026")
            .replace('\u{2028}', r"\u2028")
            .replace('\u{2029}', r"\u2029"),
    )
}

/// Only pass an uncompressed 200 GET response from /i/<id> of the invite
/// service. Don't forward any response headers. Scripts and CSS in this
/// page must all be resolved by the verified site loader.
pub fn invite(root: &str, target: &str, body: &[u8]) -> Response {
    let Some(data) = invitation_data(root, target, body) else {
        return error(502, "Invalid invitation record");
    };
    let body = format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="referrer" content="no-referrer"><meta name="robots" content="noindex">
<meta name="color-scheme" content="dark light"><title>Invitation</title>
<script src="/common/preferences.js"></script>
<link rel="stylesheet" href="/accept.css"></head>
<body><main id="invite"><h1>Invitation</h1></main>
{INVITE_RECORD}{data}</script>
<script type="module" src="/accept.js"></script></body></html>"#
    );
    let mut response = response(200, "text/html", body, "no-store");
    response.headers.push(("Content-Security-Policy".into(),format!(
        "default-src 'none';script-src 'self';style-src 'self';img-src 'self' data:;connect-src 'self' x-signup.{root};base-uri 'none';form-action 'none';object-src 'none';frame-ancestors 'none';"
    )));
    response
}

/// GET or HEAD. The caller strips HEAD bodies. None means an API or a
/// verified file must handle the request, never an upstream document.
pub fn serve(root: &str, app: &str, chain: &str, target: &str) -> Option<Response> {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    Some(match path {
        "/common/enter" => enter(root, app, query, false),
        "/common/enter.js" => response(
            200,
            "text/javascript",
            include_str!("verified_common/enter.js"),
            "no-cache",
        ),
        "/common/enter.css" => response(
            200,
            "text/css",
            include_str!("verified_common/enter.css"),
            "no-cache",
        ),
        "/common/rootdomain" => domain(root)
            .map(json_string)
            .unwrap_or_else(|| error(400, "Invalid host")),
        "/common/thisservice" if label(app) => json_string(app),
        "/common/thisservice" => error(400, "Invalid host"),
        "/common/chainid" if chain.len() == 64 && chain.bytes().all(|b| b.is_ascii_hexdigit()) => {
            json_string(&chain.to_ascii_uppercase())
        }
        "/common/chainid" => error(400, "Invalid chain ID"),
        _ if app == "x-signup" => return signup(path),
        // The PSI issuer embeds these in its service. They are not site files.
        "/token/terms.js" if app == "psi" => response(
            200,
            "text/javascript",
            include_str!("../../../../packages/user/Tokens/terms/assets/terms.js"),
            "no-cache",
        ),
        "/token/terms-logic.js" if app == "psi" => response(
            200,
            "text/javascript",
            include_str!("../../../../packages/user/Tokens/terms/assets/terms-logic.js"),
            "no-cache",
        ),
        "/token/terms.css" if app == "psi" => response(
            200,
            "text/css",
            include_str!("../../../../packages/user/Tokens/terms/assets/terms.css"),
            "no-cache",
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROOT: &str = "v3fc1.pside.test:9876";

    fn get(app: &str, target: &str) -> Response {
        serve(ROOT, app, &"ab".repeat(32), target).unwrap()
    }

    fn header<'a>(r: &'a Response, name: &str) -> &'a str {
        &r.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .unwrap()
            .1
    }

    #[test]
    fn assets_match_common_api() {
        let source = include_str!("../../../../packages/user/CommonApi/src/CommonApi.cpp");
        for ext in ["css", "js"] {
            let (_, first) = source.split_once(&format!("R\"{ext}(")).unwrap();
            let (expected, _) = first.split_once(&format!("){ext}\";")).unwrap();
            let got = get("home", &format!("/common/enter.{ext}"));
            assert_eq!(got.status, 200);
            assert_eq!(got.body, expected.as_bytes());
            assert_eq!(header(&got, "cache-control"), "no-cache");
            assert_eq!(header(&got, "x-content-type-options"), "nosniff");
        }
    }

    #[test]
    fn metadata_uses_virtual_host_and_pinned_chain() {
        assert_eq!(
            get("home", "/common/rootdomain").body,
            br#""v3fc1.pside.test""#
        );
        assert_eq!(
            get("test-app", "/common/thisservice").body,
            br#""test-app""#
        );
        let chain = get("home", "/common/chainid");
        assert_eq!(chain.body, format!(r#""{}""#, "AB".repeat(32)).as_bytes());
        assert_eq!(header(&chain, "access-control-allow-origin"), "*");
        assert_eq!(
            serve(ROOT, "home", "not hex", "/common/chainid")
                .unwrap()
                .status,
            400
        );
        for path in [
            "/common/whoami",
            "/common/tapos/head",
            "/common/accept-session",
            "/common/transit/name",
            "/common/enter.html",
            "/common/enter/",
            "/common/enter.js/x",
            "/how.js",
        ] {
            assert!(serve(ROOT, "home", "", path).is_none());
        }
    }

    #[test]
    fn html_has_only_the_local_script() {
        let r=get("home","/common/enter?path=%2Ffile%3Fx%3D%22%3E%3Cscript%3E%26%27+%2B&path=//bad&returning=1&again=1");
        assert_eq!(r.status, 200);
        assert_eq!(header(&r, "cache-control"), "no-store");
        assert_eq!(header(&r,"content-security-policy"),"default-src 'none'; script-src 'self'; style-src 'self'; frame-src vault.v3fc1.pside.test:9876 supervisor.v3fc1.pside.test:9876; frame-ancestors 'none'; base-uri 'none'; form-action 'none'");
        let page = String::from_utf8(r.body).unwrap();
        assert!(page.contains(r#"data-root="v3fc1.pside.test:9876" data-app="home" data-path="/file?x=&quot;&gt;&lt;script&gt;&amp;&#39; +">"#));
        assert!(!page.contains("data-returning") && !page.contains("data-again"));
        assert_eq!(page.matches("<script").count(), 1);
        assert!(page.contains(r#"<script src="/common/enter.js"></script>"#));
    }

    #[test]
    fn reject_nonlocal_or_unsafe_values() {
        for bad in [
            "//example.org",
            "/%5Cexample.org",
            "%2F%2Fexample.org",
            "javascript%3Aalert(1)",
            "/%00",
            "/%0d%0a",
            "/%FF",
            "/%7F",
            "",
            &format!("/{}", "a".repeat(2048)),
        ] {
            let f = format!("path={bad}");
            assert_eq!(get("home", &format!("/common/enter?{f}")).status, 400);
            assert_eq!(returning(ROOT, "home", f.as_bytes()).status, 400);
            assert_eq!(accepted(f.as_bytes()).status, 400);
            assert!(switch_path(format!("mode=switch&{f}").as_bytes()).is_none());
        }
        assert_eq!(get("", "/common/enter").status, 404);
        for bad in [
            "root:0",
            "root:65536",
            "bad value",
            "bad:443;frame-src *",
            "bad\r\n",
            "a..b",
            "evil@root",
        ] {
            assert_eq!(serve(bad, "home", "", "/common/enter").unwrap().status, 404);
        }
    }

    #[test]
    fn return_forms_have_no_session_in_markup() {
        let form = b"token=placeholder&again=1&path=%2Fapp%3Fa%3D1%26b%3D2";
        let page = String::from_utf8(returning(ROOT, "home", form).body).unwrap();
        assert!(page.contains(r#"data-returning="1" data-again="1""#));
        assert!(!page.contains("placeholder"));
        let accepted = String::from_utf8(accepted(form).body).unwrap();
        assert!(accepted.contains(r#"href="/app?a=1&amp;b=2""#));
        assert!(!accepted.contains("placeholder"));
        assert!(switch_path(form).is_none());
        assert_eq!(
            switch_path(b"mode=switch&path=/x%3Fy%3D1").as_deref(),
            Some("/x?y=1")
        );
        assert!(switch_path(b"mode=switch&visitorOnly=1").is_none());
        assert_eq!(returning(ROOT, "home", b"mode=switch").status, 400);
    }

    #[test]
    fn signup_only_uses_bundled_pages() {
        for path in [
            "/?app=home",
            "/ready?ticket=123",
            "/signup.css",
            "/ready.js",
            "/common.js",
            "/how.js",
        ] {
            let result = get("x-signup", path);
            assert_eq!(result.status, 200);
            assert_eq!(header(&result, "referrer-policy"), "no-referrer");
            if header(&result, "content-type") == "text/html" {
                assert!(
                    header(&result, "content-security-policy").contains("frame-ancestors 'none'")
                );
            }
        }
        let script = String::from_utf8(get("x-signup", "/how.js").body).unwrap();
        assert!(!script.contains("? begun.url"));
        assert!(script.contains("if (begun.url) throw"));
        assert!(script.contains("location.replace(`/ready?"));
        assert!(serve(ROOT, "x-signup", "", "/status").is_none());
    }

    fn fixture() -> String {
        format!(
            r#"<html><body onload="foreign()"><script src="/untrusted.js"></script>
{INVITE_RECORD}{{"id":"abc","network":"other.test","inviter":"alice","fuel":"1 PSI","gift":"\u003c/script\u003e\u003cscript\u003emalicious()\u003c/script\u003e","favor":"","state":"open","account":"private-name","expires":100,"secret":"test-fixture"}}</script>
<style>* {{display:none}}</style></body></html>"#
        )
    }

    #[test]
    fn invite_reads_only_the_escaped_record() {
        let response = invite(ROOT, "/i/abc?campaign=1", fixture().as_bytes());
        assert_eq!(response.status, 200);
        assert_eq!(header(&response, "cache-control"), "no-store");
        assert!(header(&response, "content-security-policy")
            .contains("x-signup.v3fc1.pside.test:9876;"));
        let page = String::from_utf8(response.body).unwrap();
        assert_eq!(page.matches("<script").count(), 3);
        assert_eq!(page.matches("</script>").count(), 3);
        assert!(page.contains(r#"src="/accept.js""#));
        assert!(page.contains(r#""network":"v3fc1.pside.test""#));
        assert!(page.contains(r#"\u003c/script\u003e"#));
        for bad in [
            "foreign()",
            "untrusted.js",
            "<style>",
            "other.test",
            "private-name",
        ] {
            assert!(!page.contains(bad));
        }
        let closed = fixture().replace(r#""open""#, r#""used""#);
        let result = invite(ROOT, "/i/abc", closed.as_bytes());
        assert_eq!(result.status, 200);
        assert!(!String::from_utf8(result.body)
            .unwrap()
            .contains("test-fixture"));
    }

    #[test]
    fn invite_rejects_bad_ids_and_malformed_data() {
        for path in ["/i/abc", "/i/abc?utm=a", "/i/1z141z3"] {
            assert!(is_invite(path));
        }
        for path in [
            "/I/a",
            "/i/",
            "/i/01",
            "/i/ABC",
            "/i/1z141z4",
            "/i/abc.png",
            "/i/abc#secret",
            "/i/%61bc",
            "/i/aa/bb",
        ] {
            assert!(!is_invite(path));
        }
        assert_eq!(invite(ROOT, "/i/other", fixture().as_bytes()).status, 502);
        let valid = fixture();
        for bad in [
            "<html>oops</html>".to_string(),
            valid.repeat(2),
            valid.replace("100,", r#"100,"unknown":true,"#),
            valid.replace("test-fixture", "bad="),
            valid.replace("open", "unexpected"),
            valid.replace("100", r#""oops""#),
            " ".repeat(64 * 1024 + 1),
        ] {
            let response = invite(ROOT, "/i/abc", bad.as_bytes());
            assert_eq!(response.status, 502);
            assert_eq!(header(&response, "content-type"), "text/plain");
        }
    }

    #[test]
    fn terms_are_issuer_scoped() {
        for path in [
            "/token/terms.js",
            "/token/terms-logic.js",
            "/token/terms.css",
        ] {
            assert_eq!(get("psi", path).status, 200);
            assert!(serve(ROOT, "home", "", path).is_none());
        }
    }
}
