//! Hosted WebKit's only network path. It never processes a site response
//! supplied by the origin. Only bytes that match the selected file are used.
//! Metadata, MIME, routing, security policy and generated documents are local.
use crate::{
    app_pins::{Pins, Release},
    deployments::Site,
    live_deployments::{Live, Notice, Watch},
};
use crate::{
    deployments::{self, Catalog, Check, CORE},
    verified_common as common,
    verified_fetch::Fetch,
    verified_site,
    verified_transport::{self, Request, Response, Transport},
};
use serde_json::Value;
use std::{path::Path, sync::Arc};

pub(crate) trait Pages {
    fn root(&self) -> &str;
    fn chain(&self) -> &str;
    fn site(&self, a: &str) -> Option<&Site>;
    fn linkage(&self, a: &str) -> Option<&Value>;
    fn policy(&self, id: &str) -> Option<&Vec<u8>>;
    fn service_file(&self, site: &Site, id: &str, body: &[u8]) -> Check<()>;
}
impl Pages for Catalog {
    fn root(&self) -> &str {
        &self.root
    }
    fn chain(&self) -> &str {
        &self.chain
    }
    fn site(&self, a: &str) -> Option<&Site> {
        self.sites.get(a)
    }
    fn linkage(&self, a: &str) -> Option<&Value> {
        self.linkage.get(a)
    }
    fn policy(&self, id: &str) -> Option<&Vec<u8>> {
        self.policy.get(id)
    }
    fn service_file(&self, site: &Site, id: &str, body: &[u8]) -> Check<()> {
        Catalog::service_file(self, site, id, body)
    }
}

enum Provider {
    Historic(Catalog),
    Signed(Arc<Live>),
}

fn historic_release(c: &Catalog, app: &str) -> Check<Release> {
    let site = c.sites.get(app).ok_or("App not in this checkpoint")?;
    let modules = site
        .binaries
        .keys()
        .map(String::as_str)
        .chain([app])
        .filter_map(|name| {
            c.codes
                .get(name)
                .map(|r| (name.to_owned(), r.leaf.value.clone()))
        })
        .collect();
    let manifest = site
        .files
        .get("/psibase.json")
        .and_then(|(id, _)| c.policy.get(id));
    Release::new(
        app,
        site,
        &modules,
        c.linkage.get(app),
        manifest.map(Vec::as_slice),
    )
}
impl Provider {
    fn release(&self, f: &Fetch, app: &str) -> Check<Release> {
        match self {
            Provider::Historic(c) => {
                c.live(f, &[app], false)?;
                historic_release(c, app)
            }
            Provider::Signed(live) => {
                let page = live.page(f, &[app], Some(app))?;
                live.finish(f, &page, &[app])?;
                page.release.ok_or_else(|| "No verified app release".into())
            }
        }
    }
    fn current(&self, f: &Fetch) -> Check<()> {
        match self {
            Provider::Historic(c) => c.live(f, &CORE, true),
            Provider::Signed(live) => live.confirm(f, &CORE),
        }
    }
}
pub struct Hosted {
    pub pins: Arc<Pins>,
    provider: Arc<Provider>,
    fetch: Arc<Fetch>,
    pub root: String,
    pub fingerprint: String,
    pub initial_realm: Option<String>,
    pub vault_realm: Option<String>,
    pub transport: Transport,
    _watch: Option<Watch>,
}

impl Hosted {
    pub fn manage(&self, network: &str) -> Check<()> {
        self.pins
            .manage(network, |name| self.provider.release(&self.fetch, name))
    }
}
pub fn open(
    authority: &str,
    dir: &Path,
    notify: impl Fn(Notice) + Send + 'static,
) -> Check<Hosted> {
    open_with_review(
        authority,
        dir,
        notify,
        |app, before, after, initial| {
            crate::upgrade_dialog::review(authority, app, before, after, false, initial)
        },
        |p, network, realm| crate::upgrade_dialog::authorize(p, false, network, realm),
    )
}
fn open_with_review(
    authority: &str,
    dir: &Path,
    notify: impl Fn(Notice) + Send + 'static,
    review: impl FnMut(&str, Option<&str>, &str, bool) -> crate::upgrade_dialog::Decision,
    mut sign: impl FnMut(
        &crate::owner_approval::Pending,
        &str,
        Option<&str>,
    ) -> Check<crate::owner_approval::Signed>,
) -> Check<Hosted> {
    #[derive(serde::Deserialize)]
    struct Version {
        format: u32,
    }
    let bytes = Catalog::read(authority)?;
    let version: Version =
        serde_json::from_slice(&bytes).map_err(|_| "Malformed network enrollment")?;
    let notify = Arc::new(std::sync::Mutex::new(notify));
    let (catalog, root, fingerprint, fetch, watch) = match version.format {
        1 => {
            let c = Catalog::parse(authority, dir, &bytes)?;
            let fetch = Fetch::new(authority, &c.root, &c.witness)?;
            c.live(&fetch, &CORE, true)?;
            let (root, id) = (c.root.clone(), c.fingerprint.clone());
            (Provider::Historic(c), root, id, Arc::new(fetch), None)
        }
        2 => {
            let c = Arc::new(Live::open(authority, dir, &bytes)?);
            let fetch = Arc::new(Fetch::new(authority, &c.root, "signed:")?);
            let events = notify.clone();
            let watch = c.watch(fetch.clone(), move |event| {
                if let Ok(send) = events.lock() {
                    send(event)
                }
            })?;
            let (root, id) = (c.root.clone(), c.fingerprint.clone());
            (Provider::Signed(c), root, id, fetch, Some(watch))
        }
        _ => return Err("Unknown enrollment format".into()),
    };
    let chain = match &catalog {
        Provider::Historic(c) => c.chain(),
        Provider::Signed(c) => c.chain_id(),
    };
    let pins = Arc::new(Pins::open(dir, authority, chain)?);
    if let Provider::Signed(live) = &catalog {
        live.prepare_core(&fetch)?;
    }
    let mut releases = std::collections::BTreeMap::new();
    for app in CORE {
        let release = match &catalog {
            Provider::Historic(c) => historic_release(c, app)?,
            Provider::Signed(_) => catalog.release(&fetch, app)?,
        };
        releases.insert(app.to_string(), release);
    }
    let initial_realm = pins.initial_realm()?;
    pins.startup_with(&releases, review, |p| {
        sign(p, &root, initial_realm.as_deref())
    })?;
    // No WebKit data, cached sign-in roots or grant storage crosses an
    // approved Vault transition. Rollbacks get another unique profile.
    let vault_realm = pins.vault_realm()?;
    let fingerprint = match vault_realm.as_deref() {
        Some(realm) => format!("{fingerprint}/vault/{realm}"),
        None => fingerprint,
    };
    // A second signed update may have arrived while the sheet was open.
    catalog.current(&fetch)?;
    let provider = Arc::new(catalog);
    let catalog = provider.clone();
    let gate = pins.clone();
    let client = fetch.clone();
    let trace = std::env::var_os("PSIDE_VERIFY_TRACE").is_some();
    let transport = verified_transport::start(&root, 443, move |req| {
        let start = std::time::Instant::now();
        let mut result = match dispatch(&catalog, &client, &req, &gate, |request| {
            if let Ok(send) = notify.lock() {
                send(request)
            }
        }) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("PsiDE blocked {}: {e}", req.host);
                Response {
                    status: 502,
                    headers: vec![
                        ("Content-Type".into(), "text/plain; charset=utf-8".into()),
                        (
                            "Content-Security-Policy".into(),
                            "default-src 'none'; sandbox".into(),
                        ),
                    ],
                    body: format!("PsiDE stopped this request. {e}").into_bytes(),
                }
            }
        };
        if trace {
            // Never log request headers, credentials, query values or payloads.
            eprintln!(
                "{} {} {} {} {}B {:?}",
                result.status,
                req.host,
                req.method,
                route(&req),
                result.body.len(),
                start.elapsed()
            );
        }
        result
            .headers
            .retain(|(k, _)| !k.eq_ignore_ascii_case("cache-control"));
        result
            .headers
            .push(("Cache-Control".into(), "no-store".into()));
        result
    })?;
    Ok(Hosted {
        root,
        fingerprint,
        initial_realm,
        vault_realm,
        transport,
        _watch: watch,
        pins,
        provider,
        fetch,
    })
}
fn header<'a>(headers: &'a [(String, String)], name: &str) -> &'a str {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
        .unwrap_or("")
}
fn route(req: &Request) -> &str {
    req.target.split('?').next().unwrap_or("")
}
fn dispatch(
    provider: &Provider,
    f: &Fetch,
    req: &Request,
    pins: &Pins,
    notify: impl Fn(Notice),
) -> Check<Response> {
    let authorize = |name: &str, release: &Release| -> Check<()> {
        if pins.check(name, release, |r| notify(Notice::Review(r)))? {
            notify(Notice::Updated(name.to_owned()));
        }
        Ok(())
    };
    let root = match provider {
        Provider::Historic(c) => &c.root,
        Provider::Signed(c) => &c.root,
    };
    let app = req
        .host
        .strip_suffix(root)
        .and_then(|s| s.strip_suffix('.'))
        .ok_or("Unknown application origin")?;
    let path = route(req);
    let dest = header(&req.headers, "sec-fetch-dest");
    if !between_hosts(root, app, req) {
        return Ok(Response {
            status: 403,
            headers: Vec::new(),
            body: b"Use the app proxy for cross-origin data".to_vec(),
        });
    }
    if dest == "serviceworker" || !header(&req.headers, "service-worker").is_empty() {
        return Ok(Response {
            status: 403,
            headers: Vec::new(),
            body: b"Service workers are disabled in verified mode".to_vec(),
        });
    }
    let owner = if !matches!(req.method.as_str(), "GET" | "HEAD")
        || is_data(app, path, &req.method)
        || app == "x-signup"
        || matches!(
            path,
            "/common/chainid"
                | "/common/rootdomain"
                | "/common/thisservice"
                | "/common/enter"
                | "/common/enter.js"
                | "/common/enter.css"
        )
        || matches!(
            (app, path),
            ("sites", "/plugin-hashes") | ("ipfs", "/plugin-ids")
        ) {
        None
    } else if path.starts_with("/common/") {
        Some("common-api")
    } else {
        Some(app)
    };
    let mut names = CORE.to_vec();
    let c = match provider {
        Provider::Signed(live) => {
            if let Some(a) = owner {
                if !names.contains(&a) {
                    names.push(a)
                }
            }
            let participants = live.participants(
                app,
                req.method == "POST"
                    && (app == "supervisor" || path.ends_with("/push_transaction")),
            )?;
            names.extend(participants.iter().map(String::as_str));
            names.sort_unstable();
            names.dedup();
            let page = live.page(f, &names, owner)?;
            if let Some(name) = owner {
                authorize(
                    name,
                    page.release.as_ref().ok_or("Missing release identity")?,
                )?;
                live.finish(f, &page, &names)?;
            }
            let mut response = reply(&page, f, req, app, path, dest)?;
            // Do not turn a successful state-changing POST into an apparent
            // failure if it just published a new version.
            if req.method != "POST" || matches!(dest, "iframe" | "document" | "frame") {
                live.finish(f, &page, &names)?;
            }
            if path == "/common/chainid" && req.method == "GET" && response.status == 200 {
                // Supervisor samples this locally generated endpoint for its
                // liveQuery floor. Use the authenticated tip we just checked.
                let (height, id) = live.head_stamp()?;
                response.headers.push(("Psibase-Block".into(), height));
                response.headers.push(("Psibase-Block-Id".into(), id));
            }
            return Ok(response);
        }
        Provider::Historic(c) => c,
    };
    if !names.contains(&app) {
        names.push(app)
    }
    if let Some(listed) = icon_account(app, path) {
        names.push(listed)
    }
    // Check before submitting anything and again after waiting for a download.
    if req.method == "POST" {
        c.live(f, &names, false)?
    }
    if let Some(name) = owner {
        authorize(name, &historic_release(c, name)?)?;
    }
    let result = reply(c, f, req, app, path, dest)?;
    if req.method != "POST" || matches!(dest, "iframe" | "document" | "frame") {
        c.live(f, &names, false)?;
    }
    Ok(result)
}
trait Origin {
    fn fetch(&self, account: &str, req: &Request) -> Check<Response>;
}
impl Origin for Fetch {
    fn fetch(&self, account: &str, req: &Request) -> Check<Response> {
        Fetch::fetch(self, account, req)
    }
}
fn reply(
    c: &impl Pages,
    f: &impl Origin,
    req: &Request,
    app: &str,
    path: &str,
    dest: &str,
) -> Check<Response> {
    let read = matches!(req.method.as_str(), "GET" | "HEAD");
    if read {
        if let Some(local) = common::serve(c.root(), app, c.chain(), &req.target) {
            return Ok(local);
        }
    }
    // The plugin cache normally selects executable entries using a batch
    // of server-supplied validators. Force its verified static GET fallback.
    if matches!(
        (app, path),
        ("sites", "/plugin-hashes") | ("ipfs", "/plugin-ids")
    ) {
        return Ok(Response {
            status: 404,
            headers: Vec::new(),
            body: Vec::new(),
        });
    }
    let signin = matches!(path, "/common/enter" | "/common/accept-session") && req.method == "POST";
    if signin {
        if header(&req.headers, "origin") != format!("https://supervisor.{}", c.root()) {
            return Err("Unexpected sign-in origin".into());
        }
        let upstream = f.fetch(app, req)?;
        let mut local = match (path, upstream.status) {
            ("/common/enter", 200) => common::returning(c.root(), app, &req.body),
            ("/common/accept-session", 200) => common::accepted(&req.body),
            ("/common/enter", 303) => Response {
                status: 303,
                body: Vec::new(),
                headers: vec![(
                    "Location".into(),
                    common::switch_path(&req.body).ok_or("Invalid switch path")?,
                )],
            },
            _ => return Err("Sign-in was rejected".into()),
        };
        if matches!(local.status, 200 | 303) {
            local.headers.extend(
                upstream
                    .headers
                    .into_iter()
                    .filter(|(k, _)| k == "set-cookie"),
            );
        }
        return Ok(local);
    }
    if app == "dyn-ld" && path == "/graphql" && req.method == "POST" {
        // The only supported request on this endpoint is the Supervisor's
        // legacy plugin resolver. Never delegate code selection to the origin.
        let query = std::str::from_utf8(&req.body).map_err(|_| "Invalid linkage request")?;
        let name = query
            .strip_prefix(r#"query { depsFor(service: ""#)
            .and_then(|q| q.strip_suffix(r#"") { deps { name service }}}"#))
            .ok_or("Unsupported dependency query")?;
        let linkage = c
            .linkage(name)
            .ok_or("No trusted linkage for that service")?;
        let body = serde_json::to_vec(&serde_json::json!({"data":{"depsFor":linkage}}))
            .map_err(|_| "Invalid linkage")?;
        return data(Response {
            status: 200,
            body,
            headers: vec![
                ("content-type".into(), "application/json".into()),
                (
                    "access-control-allow-origin".into(),
                    format!("https://supervisor.{}", c.root()),
                ),
            ],
        });
    }
    if is_data(app, path, &req.method) {
        if !matches!(dest, "" | "empty" | "image" | "audio" | "video") {
            return Err("This endpoint can only supply data".into());
        }
        if !read || icon_account(app, path).is_none() {
            return data(f.fetch(app, req)?);
        }
        // The legacy checkpoint can supply a verified icon. Keep serving it
        // under the same restrictions as other dynamic listing media.
    }
    if !read {
        return Err("Unsupported operation".into());
    }
    if let Some(account) = icon_account(app, path) {
        // The listing handler may expand compressed icons. Use their
        // verified, preloaded representation so no recompression is needed.
        if let Some((id, _)) = c
            .site(account)
            .and_then(|s| s.files.get("/appstore/img/icon.svg.br"))
        {
            if !psibase::files_format::compress::accepts_br(header(&req.headers, "accept-encoding"))
            {
                return Err("Icon requires Brotli".into());
            }
            let body = c.policy(id).ok_or("Missing verified icon")?.clone();
            return data(Response {
                status: 200,
                body,
                headers: vec![
                    ("content-encoding".into(), "br".into()),
                    ("content-type".into(), "image/svg+xml".into()),
                ],
            });
        }
        let icon = f.fetch(app, req)?;
        let response = data(icon)?;
        if response.status == 200 && req.method == "GET" {
            let id = c.site(account).and_then(|site| {
                site.files
                    .get("/appstore/img/icon.svg")
                    .or_else(|| site.files.get("/appstore/img/icon.svg.br"))
            });
            // Older listings have no file in the package. They are still
            // confined to inert image data and cannot provide scripts.
            if let Some((id, _)) = id {
                deployments::blob(id, &response.body)?;
            }
        }
        return Ok(response);
    }
    let owner = if path.starts_with("/common/") {
        "common-api"
    } else {
        app
    };
    let site = c.site(owner).ok_or("This app has no verified deployment")?;
    let mut download = Request {
        host: req.host.clone(),
        method: "GET".into(),
        target: req.target.clone(),
        headers: req
            .headers
            .iter()
            .filter(|(k, _)| {
                !matches!(k.as_str(), "range" | "accept-encoding") && !k.starts_with("if-")
            })
            .cloned()
            .collect(),
        body: Vec::new(),
    };
    if app == "invite" && common::is_invite(&req.target) {
        download
            .headers
            .push(("accept-encoding".into(), "identity".into()));
        let r = f.fetch(app, &download)?;
        if r.status != 200 || !matches!(header(&r.headers, "content-encoding"), "" | "identity") {
            return Err("Could not read invitation details".into());
        }
        return Ok(common::invite(c.root(), &req.target, &r.body));
    }
    download
        .headers
        .push(("accept-encoding".into(), "br".into()));
    let r = verified_site::serve(
        c.root(),
        owner,
        &site.id,
        &req.target,
        header(&req.headers, "accept-encoding"),
        &site.files,
        |id| {
            if let Some(v) = c.policy(id) {
                return Ok(v.clone());
            }
            let bytes = verified_bytes(id, f.fetch(app, &download)?)?;
            c.service_file(site, id, &bytes)?;
            Ok(bytes)
        },
    )?
    .ok_or("No verified file for this address")?;
    Ok(Response {
        status: r.status,
        headers: r.headers,
        body: r.body,
    })
}
fn verified_bytes(id: &str, download: Response) -> Check<Vec<u8>> {
    if download.status != 200 {
        return Err(format!(
            "Origin returned HTTP {} for a verified file",
            download.status
        ));
    }
    deployments::blob(id, &download.body)?;
    Ok(download.body)
}

// Classification is a local rule, shared by deployment selection and
// response handling. Unknown GET paths always require the package resolver.
// Neither the server's suffix, status, MIME, ETag nor a missing file grants
// permission to switch a static download into a remote generated document.
fn is_data(app: &str, path: &str, method: &str) -> bool {
    method == "OPTIONS"
        || (app == "x-signup" && matches!(path, "/status" | "/arrival" | "/check_name"))
        || (app == "appstore" && path.starts_with("/listing/"))
        || matches!(
            path,
            "/graphql"
                | "/pql"
                | "/pql-schema"
                | "/push_transaction"
                | "/common/tapos/head"
                | "/common/pack/Transaction"
                | "/common/pack/SignedTransaction"
                | "/common/whoami"
                | "/common/end-session"
                | "/common/set-host-cookie"
        )
        || path.starts_with("/proxy/")
        || path.starts_with("/common/transit/")
        || path.starts_with("/native/")
        || path.starts_with("/avatar/")
        || method == "POST"
}
// Data endpoints never get document privileges, arbitrary MIME, redirects,
// link preloads, injected headers, or executable responses from the origin.
fn data(mut r: Response) -> Check<Response> {
    if (300..400).contains(&r.status) {
        return Err("Redirect from a data endpoint".into());
    }
    let kind = match header(&r.headers, "content-type")
        .split(';')
        .next()
        .unwrap_or("")
    {
        "application/json" => "application/json",
        "application/pssz" => "application/pssz",
        "text/plain" => "text/plain",
        "image/svg+xml" => "image/svg+xml",
        "image/jpeg" => "image/jpeg",
        "image/png" => "image/png",
        "image/webp" => "image/webp",
        _ => "application/octet-stream",
    };
    r.headers.retain(|(key, _)| {
        matches!(
            key.as_str(),
            "content-encoding"
                | "set-cookie"
                | "access-control-allow-origin"
                | "access-control-allow-methods"
                | "access-control-allow-headers"
                | "access-control-allow-credentials"
                | "access-control-expose-headers"
                // RPC freshness metadata stays on data replies only. These
                // values never affect deployment trust or the high-water mark.
                | "psibase-block" | "psibase-block-id" | "psibase-waited"
        )
    });
    r.headers.push(("Content-Type".into(), kind.into()));
    r.headers
        .push(("X-Content-Type-Options".into(), "nosniff".into()));
    r.headers.push((
        "Content-Security-Policy".into(),
        "default-src 'none'; sandbox".into(),
    ));
    Ok(r)
}

fn icon_account<'a>(app: &str, path: &'a str) -> Option<&'a str> {
    if app != "appstore" {
        return None;
    }
    path.strip_prefix("/listing/")?
        .strip_suffix("/icon")
        .filter(|s| !s.is_empty() && !s.contains('/'))
}

// Match HttpServerRequest.hpp betweenHosts. The remote operator can always
// refuse requests, but it cannot loosen this boundary with CORS headers.
fn between_hosts(root: &str, app: &str, req: &Request) -> bool {
    if app == "supervisor" {
        return true;
    }
    let h = |k| header(&req.headers, k);
    let site = h("sec-fetch-site");
    let origin = h("origin");
    let src = if origin.is_empty() {
        h("referer")
    } else {
        origin
    };
    let host = src
        .strip_prefix("https://")
        .and_then(|s| s.split('/').next())
        .unwrap_or("");
    let from = host
        .strip_suffix(root)
        .and_then(|s| s.strip_suffix('.'))
        .unwrap_or("");
    if from == app || from == "supervisor" || from.starts_with("x-") {
        return true;
    }
    if from.is_empty() && site != "same-site" && host != root {
        return true;
    }
    let dest = h("sec-fetch-dest");
    let mode = h("sec-fetch-mode");
    let nav = mode == "navigate"
        || (mode.is_empty() && origin.is_empty() && h("accept").contains("text/html"));
    (nav && (matches!(dest, "" | "document") || (dest == "iframe" && from == "home")))
        || (app == "vault"
            && dest == "iframe"
            && matches!(req.method.as_str(), "GET" | "HEAD")
            && matches!(route(req), "/enter.html" | "/frame.html"))
}

#[cfg(test)]
mod test {
    use super::*;
    use std::fs;
    fn packet(status: u16, body: Vec<u8>) -> Response {
        Response {
            status,
            headers: vec![
                ("content-type".into(), "text/javascript".into()),
                ("content-security-policy".into(), "script-src *".into()),
                ("link".into(), "</execute>; rel=preload; as=script".into()),
                ("location".into(), "https://example.net".into()),
            ],
            body,
        }
    }
    fn request(root: &str, app: &str, path: &str) -> Request {
        Request {
            host: format!("{app}.{root}"),
            method: "GET".into(),
            target: path.into(),
            body: vec![],
            headers: vec![("accept-encoding".into(), "br".into())],
        }
    }
    #[test]
    fn dynamic_routes_cannot_supply_documents_or_executable_files() {
        struct Empty;
        impl Pages for Empty {
            fn root(&self) -> &str {
                "check.pside.test"
            }
            fn chain(&self) -> &str {
                ""
            }
            fn site(&self, _: &str) -> Option<&Site> {
                None
            }
            fn linkage(&self, _: &str) -> Option<&Value> {
                None
            }
            fn policy(&self, _: &str) -> Option<&Vec<u8>> {
                None
            }
            fn service_file(&self, _: &Site, _: &str, _: &[u8]) -> Check<()> {
                unreachable!()
            }
        }
        let upstream = Tamper(b"server response".to_vec());
        for path in [
            "/",
            "/unknown",
            "/client/client-plugin.wasm",
            "/assets/foo.js",
            "/server/service.wasm",
            "/other.json",
        ] {
            assert!(!is_data("appstore", path, "GET"));
            let req = request(Empty.root(), "appstore", path);
            assert!(reply(&Empty, &upstream, &req, "appstore", path, "empty").is_err());
        }
        for path in [
            "/pql",
            "/graphql",
            "/listing/git/icon",
            "/avatar/alice",
            "/proxy/upstream",
        ] {
            let req = request(Empty.root(), "appstore", path);
            for dest in [
                "document",
                "iframe",
                "script",
                "worker",
                "serviceworker",
                "style",
                "object",
            ] {
                assert!(reply(&Empty, &upstream, &req, "appstore", path, dest).is_err());
            }
            let r = reply(&Empty, &upstream, &req, "appstore", path, "empty").unwrap();
            assert_eq!(
                header(&r.headers, "content-type"),
                "application/octet-stream"
            );
            assert_eq!(header(&r.headers, "x-content-type-options"), "nosniff");
        }
    }
    #[test]
    fn live_query_keeps_binary_data_and_stamps() {
        let mut r = packet(200, vec![0, 0xff, 1]);
        r.headers[0].1 = "application/pssz".into();
        for (k, v) in [
            ("psibase-block", "16"),
            ("psibase-block-id", "abc"),
            ("psibase-waited", "1"),
        ] {
            r.headers.push((k.into(), v.into()));
        }
        let clean = data(r).unwrap();
        assert_eq!(clean.body, vec![0, 0xff, 1]);
        assert_eq!(header(&clean.headers, "content-type"), "application/pssz");
        assert_eq!(header(&clean.headers, "psibase-block"), "16");
        assert_eq!(header(&clean.headers, "psibase-block-id"), "abc");
        assert_eq!(header(&clean.headers, "psibase-waited"), "1");
        assert_eq!(header(&clean.headers, "link"), "");
    }
    #[test]
    fn hostile_headers_and_dynamic_redirects() {
        assert!(data(packet(302, vec![])).is_err());
        let clean = data(packet(200, b"script".to_vec())).unwrap();
        assert_eq!(
            header(&clean.headers, "content-type"),
            "application/octet-stream"
        );
        assert!(header(&clean.headers, "content-security-policy").contains("sandbox"));
        assert_eq!(header(&clean.headers, "x-content-type-options"), "nosniff");
        assert_eq!(header(&clean.headers, "link"), "");
        assert_eq!(header(&clean.headers, "location"), "");
    }
    #[test]
    fn between_apps() {
        let root = "verified.pside.test";
        let mut r = request(root, "vault", "/sign.js");
        r.headers
            .push(("origin".into(), format!("https://other.{root}")));
        assert!(!between_hosts(root, "vault", &r));
        assert!(between_hosts(root, "supervisor", &r));
        r.headers.push(("sec-fetch-dest".into(), "iframe".into()));
        r.target = "/enter.html".into();
        assert!(between_hosts(root, "vault", &r));
        r.target = "/passkey.html".into();
        assert!(!between_hosts(root, "vault", &r));
        r.headers.push(("sec-fetch-mode".into(), "navigate".into()));
        r.headers[1].1 = format!("https://home.{root}");
        assert!(between_hosts(root, "vault", &r));
    }
    // Run as separate processes around a deployment on an isolated signed
    // chain. The marker and fresh directory prevent accidental use of a real
    // WebKit profile. Only a successful transport can reach the disposable key.
    #[test]
    #[ignore = "requires a disposable signed-chain upgrade between invocations"]
    fn vault_restart_fixture() {
        use crate::upgrade_dialog::Decision;
        let authority = std::env::var("PSIDE_TEST_AUTHORITY").unwrap();
        let dir = std::path::PathBuf::from(std::env::var_os("PSIDE_PIN_TEST_DIR").unwrap());
        let phase = std::env::var("PSIDE_PIN_PHASE").unwrap();
        assert!(dir.is_absolute() && authority.split(':').next().unwrap().ends_with(".localhost"));
        let marker = dir.join("isolated-pin-test");
        if phase == "baseline" {
            fs::create_dir(&dir).unwrap();
            fs::write(&marker, b"fixture").unwrap();
        }
        assert_eq!(fs::read(&marker).unwrap(), b"fixture");
        let mut reviewed = false;
        let client = open_with_review(
            &authority,
            &dir,
            |_| {},
            |name, old, _, first| {
                reviewed = true;
                match phase.as_str() {
                    "baseline" if first && old.is_none() => Decision::Approve,
                    "reject" if name == "vault" && !first && old.is_some() => Decision::Later,
                    "active" | "approve" | "rollback"
                        if name == "vault" && !first && old.is_some() =>
                    {
                        Decision::Approve
                    }
                    _ => panic!("unexpected request to approve {name}"),
                }
            },
            |p, _, _| {
                // Only disposable test accounts. No native UI or Keychain.
                use crate::owner_approval::Owner;
                assert!(matches!(phase.as_str(), "active" | "approve" | "rollback"));
                let lab =
                    std::path::PathBuf::from(std::env::var_os("PSIDE_TEST_OWNER_DIR").unwrap());
                let enrolled: Owner =
                    serde_json::from_slice(&fs::read(lab.join("approved.json")).unwrap()).unwrap();
                assert_eq!(enrolled.account, "pinowner");
                if phase == "rollback" {
                    assert_eq!(p.owner.as_ref(), Some(&enrolled));
                }
                let key = zeroize::Zeroizing::new(
                    fs::read(lab.join(if phase == "active" {
                        "active.pem"
                    } else {
                        "owner.pem"
                    }))
                    .unwrap(),
                );
                p.sign(enrolled.clone(), false, |m| {
                    crate::owner_key::sign_file(&enrolled.verifier, &enrolled.key()?, m, &key)
                })
            },
        );
        if phase == "reject" {
            assert!(reviewed);
            assert!(
                matches!(client,Err(ref message) if message.contains("vault update was not approved"))
            );
            return;
        }
        if phase == "active" {
            assert!(reviewed);
            assert!(
                matches!(client,Err(ref reason) if reason.contains("does not match the enrolled owner"))
            );
            return;
        }
        let host = client.unwrap();
        assert_eq!(
            reviewed,
            matches!(phase.as_str(), "baseline" | "approve" | "rollback")
        );
        let initial = host.initial_realm.as_deref().unwrap();
        let realm = host.vault_realm.as_deref().unwrap();
        let profile = crate::store(
            &dir,
            &format!("verified/https://{}/{}", host.root, host.fingerprint),
        );
        let saved = dir.join("first-profile");
        let upgraded = dir.join("approved-profile");
        match phase.as_str() {
            "baseline" => {
                assert_eq!(initial, realm);
                fs::write(saved, profile).unwrap();
            }
            "restore" => {
                assert_eq!(initial, realm);
                assert_eq!(fs::read(saved).unwrap(), profile);
            }
            "approve" | "restart" | "rollback" => {
                assert_ne!(initial, realm);
                assert_ne!(fs::read(saved).unwrap(), profile);
                if phase == "approve" {
                    fs::write(upgraded, profile).unwrap();
                } else if phase == "restart" {
                    assert_eq!(fs::read(upgraded).unwrap(), profile);
                } else {
                    assert_ne!(fs::read(upgraded).unwrap(), profile);
                }
            }
            _ => panic!("unexpected fixture phase"),
        }
        let req = request(&host.root, "vault", "/enter.html");
        assert_eq!(
            dispatch(&host.provider, &host.fetch, &req, &host.pins, |_| panic!(
                "unexpected change"
            ))
            .unwrap()
            .status,
            200
        );
        let isolated = dir.join(realm);
        fs::create_dir_all(&isolated).unwrap();
        let secret = crate::webcrypto::master_key(&isolated).unwrap();
        let digest = psibase::files_format::sha256(&secret);
        let expected = dir.join("disposable-key-digest");
        if phase == "baseline" {
            fs::write(expected, digest).unwrap()
        } else {
            assert_eq!(fs::read(expected).unwrap() == digest, phase == "restore");
        }
    }
    #[test]
    #[ignore = "requires an enrolled signed chain, served from its matching HTTPS authority"]
    fn signed_chain_assets() {
        let dir = std::env::temp_dir().join(format!("pside-assets-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let authority = std::env::var("PSIDE_TEST_AUTHORITY").unwrap();
        let live = Live::open(&authority, &dir, &Catalog::read(&authority).unwrap()).unwrap();
        let f = Fetch::new(&authority, &live.root, "signed:").unwrap();
        for (app, path) in [
            ("home", "/index.html"),
            ("supervisor", "/sign-in.html"),
            ("vault", "/enter.html"),
            ("appstore", "/index.html"),
        ] {
            let req = request(&live.root, app, path);
            let mut names = CORE.to_vec();
            if !names.contains(&app) {
                names.push(app);
            }
            let page = live.page(&f, &names, Some(app)).unwrap();
            let good = reply(&page, &f, &req, app, path, "document").unwrap();
            assert_eq!(good.status, 200);
            live.finish(&f, &page, &names).unwrap();
            let mut bad = good.body;
            bad[0] ^= 1;
            assert!(reply(&page, &Tamper(bad), &req, app, path, "document").is_err());
        }
        drop(live);
        fs::remove_dir_all(dir).unwrap();
    }
    struct Tamper(Vec<u8>);
    impl Origin for Tamper {
        fn fetch(&self, _: &str, _: &Request) -> Check<Response> {
            Ok(packet(200, self.0.clone()))
        }
    }
    #[test]
    #[ignore = "requires a deployment checkpoint, real observer and old Home fixture"]
    fn hostile_site_replay() {
        let dir = std::env::temp_dir().join(format!("pside-replay-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let authority = std::env::var("PSIDE_TEST_AUTHORITY").unwrap();
        let file = fs::read(std::env::var_os("PSIDE_TRUSTED_CHECKPOINT").unwrap()).unwrap();
        let c = Catalog::parse(&authority, &dir, &file).unwrap();
        let fixture = std::path::PathBuf::from(std::env::var_os("PSIDE_REPLAY_FIXTURES").unwrap());
        for (app, path) in [
            ("home", "/index.html"),
            ("supervisor", "/sign-in.html"),
            ("vault", "/enter.html"),
        ] {
            let site = &c.sites[app];
            let id = &site
                .files
                .get(path)
                .or_else(|| site.files.get(&format!("{path}.br")))
                .unwrap()
                .0;
            let mut asset = fs::read(fixture.join("assets").join(id)).unwrap();
            let req = request(&c.root, app, path);
            let ok = reply(&c, &Tamper(asset.clone()), &req, app, path, "document").unwrap();
            assert_eq!(ok.status, 200);
            assert_eq!(header(&ok.headers, "link"), "");
            assert_eq!(header(&ok.headers, "location"), "");
            assert_ne!(
                header(&ok.headers, "content-security-policy"),
                "script-src *"
            );
            asset[0] ^= 1;
            assert!(reply(&c, &Tamper(asset), &req, app, path, "document").is_err());
        }
        let mut raw: serde_json::Value = serde_json::from_slice(&file).unwrap();
        let old: serde_json::Value =
            serde_json::from_slice(&fs::read(fixture.join("old-site.json")).unwrap()).unwrap();
        raw["sites"]["home"] = old;
        let stale = Catalog::parse(&authority, &dir, &serde_json::to_vec(&raw).unwrap()).unwrap();
        let path = "/index.html";
        let req = request(&c.root, "home", path);
        let id = &stale.sites["home"].files["/index.html.br"].0;
        let origin = Tamper(fs::read(fixture.join("old-assets").join(id)).unwrap());
        assert!(reply(&c, &origin, &req, "home", path, "document").is_err());
        assert_eq!(
            reply(&stale, &origin, &req, "home", path, "document")
                .unwrap()
                .status,
            200
        );
        let f = Fetch::new(&authority, &c.root, &c.witness).unwrap();
        c.live(&f, &CORE, true).unwrap();
        let reason = stale.live(&f, &CORE, true).unwrap_err();
        assert!(reason.starts_with("home: Deployment changed"), "{reason}");
        raw["sites"]["home"]["receipt"]["leaf"]["value"] = serde_json::json!("00".repeat(40));
        assert!(Catalog::parse(&authority, &dir, &serde_json::to_vec(&raw).unwrap()).is_err());
        let mut raw: serde_json::Value = serde_json::from_slice(&file).unwrap();
        raw["sites"]["vault"]["files"][0][0] = serde_json::json!("/different.html");
        assert!(Catalog::parse(&authority, &dir, &serde_json::to_vec(&raw).unwrap()).is_err());
        assert!(c
            .live(
                &Fetch::new(&authority, &c.root, "unix:/nonexistent/pside.sock").unwrap(),
                &CORE,
                true
            )
            .is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
