//! Static replies for a verified Files folder. Do not consult a network, run
//! service code, or interpret a site's files as local filesystem paths.
//! Mirrors packages/user/Ipfs/query-service/src/site.rs using the same SDK
//! policy, routing, MIME, path, immutable-name and compression primitives.
use psibase::{
    files_format::{self as files, site_policy as policy, site_routes as routes},
    HttpRequest,
};
use std::collections::BTreeMap;

/// Authenticated UnixFS names, with a leading slash and the stored .br suffix.
/// The pair is (file CID, stored byte length). The reader verifies the bytes.
pub type Directory = BTreeMap<String, (String, u64)>;
#[derive(Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

// Same default as Ipfs/query-service/src/site.rs and Sites.cpp.
const DEFAULT_CSP: &str = concat!(
    "default-src 'self';",
    "script-src 'self';",
    "style-src 'self' 'unsafe-inline';",
    "img-src 'self' data: profiles.{{root}}/avatar/ branding.{{root}};",
    "font-src 'self';",
    "connect-src 'self' profiles.{{root}} tokens.{{root}};",
    "frame-src supervisor.{{root}};",
    "frame-ancestors 'self';",
    "base-uri 'none';",
    "form-action 'self';",
    "object-src 'none';",
);
const VERSION: &str = "Psibase-Site-Version";
const IMMUTABLE: &str = "_immutable.txt";
const SPA: &str = "_spa";
const INDEX: &str = "/index.html";
const MAX_IMMUTABLE: u64 = 64 * 1024;

#[derive(Clone, Copy)]
struct File<'a> {
    id: &'a str,
    len: u64,
    br: bool,
}

fn header_token(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
}

fn file<'a>(dir: &'a Directory, key: &str) -> Option<File<'a>> {
    // The link "x.js.br" represents one Brotli file named "x.js". It
    // is never also available as an unencoded file named "x.js.br".
    if !key.ends_with(files::BR_ENDING) {
        if let Some((id, len)) = dir.get(key) {
            return Some(File {
                id,
                len: *len,
                br: false,
            });
        }
    }
    dir.get(&format!("{key}{}", files::BR_ENDING))
        .map(|(id, len)| File {
            id,
            len: *len,
            br: true,
        })
}

fn folder(dir: &Directory, key: &str) -> bool {
    let prefix = format!("{key}/");
    dir.range(prefix.clone()..)
        .next()
        .is_some_and(|(p, _)| p.starts_with(&prefix))
}

type Reader<'a> = dyn FnMut(&str) -> Result<Vec<u8>, String> + 'a;

fn checked(f: File<'_>, read: &mut Reader<'_>) -> Result<Vec<u8>, String> {
    if !header_token(f.id) {
        return Err("Invalid verified file ID".into());
    }
    let bytes = read(f.id)?;
    if bytes.len() as u64 != f.len {
        return Err("Verified file length changed".into());
    }
    Ok(bytes)
}

// Absent, unusable, or a single plain chunk. Unusable policy settings
// explicitly close a site. Unusable optional hints have no effect.
fn setting(
    dir: &Directory,
    key: &str,
    limit: u64,
    read: &mut Reader<'_>,
) -> Result<Option<Option<Vec<u8>>>, String> {
    match file(dir, key) {
        Some(f)
            if !f.br
                && f.len <= limit
                && !files::Cid::parse(f.id).is_some_and(|cid| !cid.is_raw()) =>
        {
            Ok(Some(Some(checked(f, read)?)))
        }
        Some(_) => Ok(Some(None)),
        None => Ok(folder(dir, key).then_some(None)),
    }
}

fn cors(headers: &mut Vec<(String, String)>, immutable: bool, chunked: bool) {
    let mut exposed = format!("ETag, {VERSION}");
    if !immutable {
        exposed.push_str(", Psibase-Block, Psibase-Block-Id");
    }
    if chunked {
        exposed.push_str(", Accept-Ranges");
    }
    for (name, value) in [
        ("Access-Control-Allow-Origin", "*"),
        ("Access-Control-Allow-Methods", "GET, OPTIONS, HEAD"),
        ("Access-Control-Allow-Headers", "*"),
        ("Access-Control-Expose-Headers", exposed.as_str()),
    ] {
        headers.push((name.into(), value.into()));
    }
}

fn generated_common(path: &str) -> bool {
    path.starts_with("/common/transit/")
        || matches!(
            path,
            "/common/enter"
                | "/common/enter.js"
                | "/common/enter.css"
                | "/common/thisservice"
                | "/common/rootdomain"
                | "/common/tapos/head"
                | "/common/chainid"
                | "/common/set-host-cookie"
                | "/common/pack/Transaction"
                | "/common/pack/SignedTransaction"
                | "/common/accept-session"
                | "/common/end-session"
                | "/common/whoami"
        )
}

/// Serve a GET for the authenticated folder. The caller decides which
/// requests are static and strips the body for HEAD. For /common/ it passes
/// the common-api directory and version, regardless of the requesting host.
/// None leaves a non-site or generated route to the caller. An error means a
/// verification or read failure and must not trigger a network fallback.
pub fn serve(
    root: &str,
    account: &str,
    version: &str,
    path: &str,
    accept_encoding: &str,
    files: &Directory,
    mut read: impl FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<Option<Response>, String> {
    if root.is_empty()
        || !root
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b':'))
        || !header_token(version)
        || path.bytes().any(|b| b < 32 || b == 127)
    {
        return Err("Invalid verified site request".into());
    }
    let (raw, query) = path
        .split_once('?')
        .map_or((path, None), |(p, q)| (p, Some(q)));
    let request = HttpRequest {
        target: path.into(),
        ..Default::default()
    };
    let decoded = request.path();
    let parsed = files::split_path(&decoded).ok();
    let names = parsed.as_deref().unwrap_or_default();
    let norm = policy::sent_path(names);
    if (decoded.starts_with("/common/") || norm.starts_with("/common/"))
        && (account != "common-api" || generated_common(&norm))
    {
        return Ok(None);
    }
    let app = file(files, "/psibase.json").is_some();
    let reserved = app
        && names
            .first()
            .is_some_and(|n| files::APP_RESERVED.contains(n));
    let site = if app { "/site" } else { "" };
    let base = if reserved { "" } else { site };
    let index = file(files, &format!("{site}{INDEX}"));
    let key = format!("{base}{norm}");
    let spa_key = format!("{site}/{}", SPA);
    let spa = file(files, &spa_key).is_some() || folder(files, &spa_key);
    let own_list = !reserved && names == [routes::ROUTES_FILE] && file(files, &key).is_some();
    let hidden = own_list
        || (!reserved
            && names.len() == 1
            && matches!(
                names[0],
                SPA | policy::SITE_FILE | policy::PATHS_FILE | IMMUTABLE
            ));

    let mut sent = norm.clone();
    let mut direct = false;
    let mut found = None;
    let mut redirect = None;
    if parsed.is_some() {
        if !hidden {
            found = file(files, &key);
            direct = found.is_some();
            if !direct && (names.is_empty() || folder(files, &key)) {
                if !raw.ends_with('/') {
                    redirect = Some(policy::folder_address(names, query));
                } else {
                    sent = if names.is_empty() {
                        INDEX.into()
                    } else {
                        format!("{norm}{INDEX}")
                    };
                    found = file(files, &format!("{base}{sent}"));
                }
            }
        }
        if found.is_none() && redirect.is_none() && spa && !reserved && !own_list {
            let route = names.last().is_none_or(|n| !n.contains('.'))
                || (!hidden
                    && setting(
                        files,
                        &format!("{site}/{}", routes::ROUTES_FILE),
                        routes::MAX_BYTES as u64,
                        &mut read,
                    )?
                    .flatten()
                    .is_some_and(|bytes| routes::read(&bytes).is_ok_and(|r| r.covers(&norm))));
            if route {
                found = index;
                sent = INDEX.into();
            }
        }
    }
    if found.is_none() && redirect.is_none() {
        if !app && index.is_none() {
            return Ok(None);
        }
        sent = norm.clone();
    }

    let site_policy = setting(
        files,
        &format!("{site}/{}", policy::SITE_FILE),
        policy::MAX_SITE,
        &mut read,
    )?
    .map(|entry| entry.and_then(|b| policy::site(&b)));
    let path_policies = setting(
        files,
        &format!("{site}/{}", policy::PATHS_FILE),
        policy::MAX_PATHS,
        &mut read,
    )?
    .map(|entry| entry.and_then(|b| policy::Paths::read(&b)));
    let csp = policy::of(
        &sent,
        path_policies.as_ref().map(Option::as_ref),
        site_policy.as_ref().map(Option::as_deref),
        DEFAULT_CSP,
    )
    .replace("{{root}}", root);
    let mut headers = vec![
        ("Content-Security-Policy".into(), csp),
        ("X-Content-Type-Options".into(), "nosniff".into()),
        (VERSION.into(), version.into()),
    ];
    if let Some(location) = redirect {
        headers.push(("Location".into(), location));
        headers.push(("Cache-Control".into(), "no-cache".into()));
        headers.push(("Content-Type".into(), "text/html".into()));
        return Ok(Some(Response {
            status: 302,
            headers,
            body: vec![],
        }));
    }
    let Some(f) = found else {
        cors(&mut headers, false, false);
        headers.push(("Cache-Control".into(), "no-cache".into()));
        headers.push(("Content-Type".into(), "text/plain".into()));
        return Ok(Some(Response {
            status: 404,
            headers,
            body: b"Not found".to_vec(),
        }));
    };
    if !header_token(f.id) {
        return Err("Invalid verified file ID".into());
    }
    if f.br && !files::compress::accepts_br(accept_encoding) {
        return Ok(Some(Response {
            status: 406,
            headers: vec![
                ("Content-Type".into(), "text/plain; charset=utf-8".into()),
                ("Vary".into(), "Accept-Encoding".into()),
                ("Cache-Control".into(), "no-store".into()),
                ("X-Content-Type-Options".into(), "nosniff".into()),
                (VERSION.into(), version.into()),
            ],
            body: format!(
                "This file is stored compressed (Brotli) and is sent only that way. \
                 Ask for it with the header \"Accept-Encoding: br\"; or fetch its stored \
                 bytes at /ipfs/{} on the Files app's address and decompress them yourself.\n",
                f.id
            )
            .into_bytes(),
        }));
    }
    let listed = direct
        && !reserved
        && policy::has_hashed_name(&sent)
        && setting(
            files,
            &format!("{site}/{IMMUTABLE}"),
            MAX_IMMUTABLE,
            &mut read,
        )?
        .flatten()
        .is_some_and(|list| {
            list.split(|b| *b == b'\n').any(|line| {
                line.strip_suffix(b"\r").unwrap_or(line) == sent.trim_start_matches('/').as_bytes()
            })
        });
    // Like HttpServer.cpp, never reuse this navigation. No Server-Timing
    // activation hint here. Supervisor must ask for a click to switch.
    let cache = if account == "supervisor" && decoded == "/switch.html" {
        "no-store"
    } else if policy::names_content(query, &sent, f.id, direct, || listed) {
        policy::KEEP_FOREVER
    } else {
        policy::REVALIDATE
    };
    headers.push(("Cache-Control".into(), cache.into()));
    headers.push(("ETag".into(), format!("\"{}\"", f.id)));
    headers.push((
        "Content-Type".into(),
        files::content_type_of(sent.rsplit('/').next().unwrap_or_default()).into(),
    ));
    cors(
        &mut headers,
        cache == policy::KEEP_FOREVER,
        files::Cid::parse(f.id).is_some_and(|cid| !cid.is_raw()),
    );
    if f.br {
        headers.push(("Content-Encoding".into(), "br".into()));
        headers.push(("Vary".into(), "Accept-Encoding".into()));
    }
    Ok(Some(Response {
        status: 200,
        headers,
        body: checked(f, &mut read)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header<'a>(r: &'a Response, key: &str) -> Option<&'a str> {
        r.headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, s)| s.as_str())
    }

    fn get(data: &[(&str, &str)], account: &str, target: &str, accept: &str) -> Option<Response> {
        let mut tree = Directory::new();
        let mut blobs = BTreeMap::new();
        for &(name, value) in data {
            let id = files::Cid::of_chunk(value.as_bytes()).to_string();
            tree.insert(name.to_owned(), (id.clone(), value.len() as u64));
            blobs.insert(id, value.as_bytes().to_vec());
        }
        serve(
            "node.example:9213",
            account,
            "release",
            target,
            accept,
            &tree,
            |id| Ok(blobs[id].clone()),
        )
        .unwrap()
    }

    #[test]
    fn spa_and_path_policy_apply_to_the_file_actually_served() {
        let data = [
            ("/index.html", "home"),
            ("/_spa", ""),
            ("/_routes", "/@\n"),
            ("/_csp", "frame-src vault.{{root}};"),
            (
                "/_csp-paths",
                r#"{"/index.html":"connect-src api.{{root}};","/private/":"frame-src 'none'"}"#,
            ),
            ("/@ai/asset.js", "real asset"),
            ("/private/frame.html", "frame"),
        ];
        for p in [
            "/",
            "/@ai/start.html?test=1",
            "/settings/me",
            "/_csp",
            "/index.html?v=cache",
        ] {
            let r = get(&data, "home", p, "").unwrap();
            assert_eq!(r.body, b"home");
            assert_eq!(
                header(&r, "Content-Security-Policy"),
                Some("connect-src api.node.example:9213;")
            );
            assert_eq!(header(&r, "Cache-Control"), Some("no-cache"));
        }
        assert_eq!(
            get(&data, "home", "/@ai/asset.js", "").unwrap().body,
            b"real asset"
        );
        for p in ["/private/frame.html", "/%2Fprivate//frame.html/"] {
            let r = get(&data, "home", p, "").unwrap();
            assert_eq!(
                header(&r, "Content-Security-Policy"),
                Some("frame-src 'none'")
            );
        }
        for p in [
            "/_routes",
            "/_immutable.txt",
            "/missing.wasm",
            "/%2e%2e/escape",
        ] {
            let r = get(&data, "home", p, "").unwrap();
            assert_eq!(r.status, 404);
            assert_eq!(header(&r, "Access-Control-Allow-Origin"), Some("*"));
        }
    }

    #[test]
    fn malformed_policy_closes_site_and_invalid_routes_do_not_match() {
        for setting in [
            "/_csp",
            "/_csp-paths",
            "/_csp.br",
            "/_csp-paths.br",
            "/_csp/test",
        ] {
            let r = get(
                &[("/index.html", "file"), (setting, "bad\nheader")],
                "vault",
                "/",
                "",
            )
            .unwrap();
            assert_eq!(
                header(&r, "Content-Security-Policy"),
                Some(policy::UNREADABLE)
            );
        }
        let data = [
            ("/index.html", "home"),
            ("/_spa", ""),
            ("/_routes", "/@\ninvalid"),
        ];
        assert_eq!(get(&data, "home", "/@ai/a.wasm", "").unwrap().status, 404);
    }

    #[test]
    fn manifest_routes_and_common_library_are_not_overridable() {
        let data = [
            ("/psibase.json", "{}"),
            ("/site/index.html", "index"),
            ("/site/_spa", ""),
            ("/client/client-plugin.wasm", "real"),
            ("/site/client/client-plugin.wasm", "wrong"),
            ("/site/common/common-lib.js", "wrong"),
            ("/source/private.ts", "not served"),
        ];
        let r = get(&data, "pside", "/client/client-plugin.wasm", "").unwrap();
        assert_eq!(r.body, b"real");
        assert_eq!(header(&r, "Content-Type"), Some("application/wasm"));
        assert_eq!(header(&r, VERSION), Some("release"));
        for p in ["/server/missing", "/appstore/unknown", "/source/private.ts"] {
            assert_eq!(get(&data, "pside", p, "").unwrap().status, 404);
        }
        for p in [
            "/common/common-lib.js",
            "/common/enter?path=/",
            "/%63ommon/whoami",
        ] {
            assert!(get(&data, "pside", p, "").is_none());
        }
        assert!(get(
            &[("/common/enter", "wrong")],
            "common-api",
            "/common/enter",
            ""
        )
        .is_none());
        assert!(get(&[], "unused", "/missing", "").is_none());
    }

    #[test]
    fn switch_requires_a_fresh_user_gesture() {
        let data = [("/switch.html", "switch")];
        let r = get(&data, "supervisor", "/switch.html?id=test", "").unwrap();
        assert_eq!(header(&r, "Cache-Control"), Some("no-store"));
        assert_eq!(header(&r, "Server-Timing"), None);
        let r = get(&data, "other", "/switch.html", "").unwrap();
        assert_eq!(header(&r, "Cache-Control"), Some("no-cache"));
    }

    #[test]
    fn br_immutable_and_redirect() {
        let data = [
            ("/index.html", "home"),
            ("/assets/index-Q7hKj2Lx.js.br", "stored"),
            ("/_immutable.txt", "assets/index-Q7hKj2Lx.js\r\n"),
            ("/#hello/index.html", "x"),
        ];
        let path = "/assets/index-Q7hKj2Lx.js";
        let r = get(&data, "home", path, "gzip, BR").unwrap();
        assert_eq!(r.body, b"stored");
        assert_eq!(header(&r, "Vary"), Some("Accept-Encoding"));
        assert_eq!(header(&r, "Content-Encoding"), Some("br"));
        assert_eq!(header(&r, "Content-Type"), Some("text/javascript"));
        assert_eq!(header(&r, "Cache-Control"), Some(policy::KEEP_FOREVER));
        assert_eq!(
            header(&r, "Access-Control-Expose-Headers"),
            Some("ETag, Psibase-Site-Version")
        );
        assert_eq!(get(&data, "home", path, "*, br;q=0").unwrap().status, 406);
        assert_eq!(
            get(&data, "home", &format!("{path}.br"), "br")
                .unwrap()
                .status,
            404
        );
        let redirect = get(&data, "home", "//%23hello?a=b", "").unwrap();
        assert_eq!(redirect.status, 302);
        assert_eq!(header(&redirect, "Location"), Some("/%23hello/?a=b"));
    }

    #[test]
    fn read_failure_is_never_a_fallback() {
        let files = Directory::from([("/index.html".into(), ("id".into(), 10))]);
        assert!(serve(
            "net.example",
            "home",
            "version",
            "/",
            "br",
            &files,
            |_| Err("wrong hash".into())
        )
        .is_err());
        assert!(
            serve("net.example", "home", "version", "/", "br", &files, |_| Ok(
                vec![1]
            ))
            .is_err()
        );
        assert!(serve(
            "net.example",
            "home",
            "version",
            "/\r\nX: a",
            "br",
            &files,
            |_| Ok(vec![])
        )
        .is_err());
    }

    // Optional offline integration case. PSIBASE_SITE_FIXTURES names a
    // directory with <account>.files lists and assets/<CID> files.
    #[test]
    #[ignore = "requires the independent authenticated deployment fixture"]
    fn deployed_assets() {
        let root = std::path::PathBuf::from(std::env::var_os("PSIBASE_SITE_FIXTURES").unwrap());
        for name in [
            "home",
            "vault",
            "supervisor",
            "common-api",
            "appstore",
            "tickets",
        ] {
            let entries: Vec<(String, String)> =
                serde_json::from_slice(&std::fs::read(root.join(format!("{name}.files"))).unwrap())
                    .unwrap();
            let mut tree = Directory::new();
            let mut blobs = BTreeMap::new();
            for (path, id) in entries {
                let cid = files::Cid::parse(&id).unwrap();
                let bytes = std::fs::read(root.join("assets").join(&id)).unwrap();
                if cid.is_raw() {
                    assert_eq!(files::Cid::of_chunk(&bytes), cid);
                }
                tree.insert(path, (id.clone(), bytes.len() as u64));
                blobs.insert(id, bytes);
            }
            let mut count = 0;
            for (stored, (id, _)) in &tree {
                let path = if tree.contains_key("/psibase.json") {
                    if let Some(public) = stored.strip_prefix("/site/") {
                        format!("/{public}")
                    } else if files::APP_RESERVED.contains(&stored.split('/').nth(1).unwrap_or(""))
                    {
                        stored.clone()
                    } else {
                        continue;
                    }
                } else {
                    stored.clone()
                };
                if path.starts_with("/_") && !path[1..].contains('/') {
                    continue;
                }
                let target = path.strip_suffix(".br").unwrap_or(&path);
                if name != "common-api" && target.starts_with("/common/") {
                    assert!(serve(
                        "demo.example:9443",
                        name,
                        "release",
                        target,
                        "br",
                        &tree,
                        |_| panic!("common library must come from common-api")
                    )
                    .unwrap()
                    .is_none());
                    continue;
                }
                let r = serve(
                    "demo.example:9443",
                    name,
                    "release",
                    target,
                    "br",
                    &tree,
                    |k| Ok(blobs[k].clone()),
                )
                .unwrap()
                .unwrap_or_else(|| panic!("{name} {path}"));
                assert_eq!(r.status, 200, "{name} {path}");
                assert_eq!(
                    header(&r, "Content-Encoding") == Some("br"),
                    path.ends_with(".br")
                );
                assert_eq!(r.body.len(), blobs[id].len(), "{name} {path}");
                assert!(r.body == blobs[id], "{name} {path}");
                assert!(!header(&r, "Content-Security-Policy")
                    .unwrap()
                    .contains("{{root}}"));
                count += 1;
            }
            assert!(count > 0);
            println!("{name} verified {count} served assets");
        }
    }
}
