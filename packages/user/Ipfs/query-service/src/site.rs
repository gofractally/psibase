//! An account's website, served from the folder its code entry names
//! (gofractally/psibase#2431, piece 4; gofractally/psibase#3374; SITES.md).
//!
//! `serve(account, folder, request)` is what the `serveSite` action of
//! `ipfs+1` answers. Two callers:
//!
//! - the http service, for `<account>.<host>` where the account has no
//!   registered server and `sites` has nothing: the folder is `site`;
//! - an app's own query service, through the SDK's `serve_site(request,
//!   folder)`, with a folder IT names: the document root is a setting that
//!   query service holds.
//!
//! THE FOLDER `site` IS NOT A PATH. It is the folder the account's code
//! entry of the kind `psibase::SITE_KIND` names, which the node keeps and
//! commits to in every block header, and it is served only while the file
//! store holds that very folder as the account's published one
//! (`ipfs::store::site_of`, the one place the rule is decided; the
//! service's `followEntry`). Where the two differ the answer is 404,
//! `ipfs::NOT_PUBLISHED` and why, and never a folder of the account's
//! files: what `/site` of the files names is where a folder is kept, and
//! is not looked at here. Any other folder name is a path of the
//! account's files, for the app's own query service that names it.
//!
//! The reply is for the ACCOUNT'S OWN ORIGIN, so it is not sandboxed (the
//! replies of `ipfs.<host>` itself are, and stay so: `file_reply` in
//! `lib.rs`). It carries the policy `sites` gives a site by default.
//!
//! SETTINGS ARE FILES IN THE FOLDER, so they switch with the site, in the
//! one write that switches it:
//!
//! - `_spa` (any content): single-page mode. A path with no extension that
//!   names nothing is answered with the folder's `index.html`.
//! - `_routes`: in single-page mode, the paths that are the app's to route
//!   WHATEVER THEIR ENDING (gofractally/psibase#2740: the dock's address of
//!   an app's place, `/@auth-multi/new.html`, loaded by itself, was "Not
//!   found"). One prefix a line, each beginning with `/`. A path that
//!   names no file and BEGINS WITH A LINE, as written (the path as the
//!   site has it, `sent_path`: `/@` is `/@app/new.html` and `/@x.js`; a
//!   name is no boundary), is answered with the folder's `index.html`. A
//!   file that is there is still the file. USED WHOLE OR NOT AT ALL: a
//!   file over 4096 bytes or 32 prefixes, or with one line that is no
//!   prefix, lists nothing, and the site is answered as without it (never
//!   closed). The rule and the one reader are `ipfs::core::site_routes`.
//!   Read only for a path that named no file and whose last name has an
//!   ending: a file that is found, and a site without the setting, cost
//!   nothing more.
//! - `_csp`: the text of the Content-Security-Policy for every reply of
//!   the site, in place of the default. `{{root}}` in it is replaced by
//!   the network's host, as `sites` does.
//! - `_csp-paths`: the policies of single paths, where they differ from
//!   the site's (a JSON object, path to policy). The rule is
//!   `ipfs::core::site_policy`, the one copy of it.
//! - `_immutable.txt`: the paths of the files the site's build named by their
//!   content, one a line. Such a file, where its name also has a bundler's
//!   shape under `assets`, is answered to be kept without asking again.
//!
//! A FILE STORED COMPRESSED is sent as stored, to a client that takes
//! Brotli; one that does not is told so (406). Nothing is decoded here.
//!
//! READS (rows read from the database) for one request, with the site in a
//! folder one name deep (`site`):
//!
//! | | rows |
//! |---|---|
//! | the account's code entries (the node's row), to find the folder its entry names | 1 |
//! | the store's row of the folder it holds as the account's published one | 1 |
//! | the site folder: the first name of the path, `index.html`, `_spa`, `_csp` are all looked up in this one row | 1 |
//! | each further folder of the path | 1 each |
//! | the file, of one chunk: its chunk row (where its bytes are), its bytes | 2 |
//! | the file, of more: its top node, the links of each node on the way to a chunk, each chunk's small row (where its bytes are); none of its bytes: the node sends those | 2 + 1 for each chunk (+ 2 for each 174 chunks above 174) |
//! | a `_csp` file, where there is one | 2 |
//! | `_immutable.txt`, for a path shaped like a hashed name under `assets` | 2 |
//! | `_routes`, where there is one of at most 4096 bytes, in single-page mode, for a path that names no file and whose last name has an ending: found by its name in the site folder's row (read already), then its chunk row and its bytes. No list of the folder, no scan | 2 |
//!
//! `/`: 5. `/css/site.css`: 6. A path that names nothing: 3 (4 a folder
//! down); 5 where the site's `_routes` is read for it, and 7 where it is a
//! route (the page's 2). A reply that is 304 or to HEAD does not read the
//! bytes: one less.

use crate::read::{self, IPFS};
use ipfs::core::{self, Cid, Entry};
use ipfs::store;
use ipfs::{FILE, FOLDER};
use psibase::{AccountNumber, HttpHeader, HttpReply, HttpRequest};

/// The name of an account's site where it has no query service to say
/// otherwise: the folder its code entry names (this file's head), and no
/// path of its files.
pub const SITE_FOLDER: &str = "site";
/// On every reply from a site folder: the folder's id, which is the hash
/// of everything in it. A page already open can learn from it that the
/// site changed under it.
pub const VERSION_HEADER: &str = "Psibase-Site-Version";
pub const SPA_FILE: &str = "_spa";
pub const CSP_FILE: &str = core::site_policy::SITE_FILE;
pub const PATHS_FILE: &str = core::site_policy::PATHS_FILE;
/// The files the site's build named by their content, one path a line
/// (`assets/index-B7hKq2Lx.js`): see [`listed_immutable.txt`].
pub const IMMUTABLE_FILE: &str = "_immutable.txt";
/// The longest list read (one chunk, stored as it is).
pub const MAX_IMMUTABLE: u64 = 64 * 1024;
/// The paths of a single-page site that are its app's to route whatever
/// their ending, one prefix a line: see [`listed_route`].
pub const ROUTES_FILE: &str = core::site_routes::ROUTES_FILE;
pub const INDEX: &str = "index.html";
/// What every host answers under this is not a site's
/// (`HttpServer::commonApiPrefix`).
pub const COMMON_PREFIX: &str = "/common/";
/// The account whose site is the shared library: the only one served under `COMMON_PREFIX`.
pub const COMMON_API: AccountNumber = psibase::account!("common-api");
/// A policy file longer than this is not used.
pub const MAX_CSP: u64 = core::site_policy::MAX_SITE;

/// The policy of a site that sets none: THE SAME WORDS as
/// `DEFAULT_CSP_HEADER` in `packages/user/Sites/src/Sites.cpp` (read there
/// for why each part is as it is). `sites` is C++ and this is Rust, so the
/// words are written twice; the test
/// `an_account_with_no_server_is_served_from_its_site_folder_after_sites_and_before_not_found`
/// asks `sites` for its default and holds the two equal.
pub const DEFAULT_CSP: &str = concat!(
    "default-src 'self';",
    "script-src 'self';",
    "style-src 'self' 'unsafe-inline';",
    "img-src 'self' data: profiles.{{root}}/avatar/ branding.{{root}};",
    "font-src 'self';",
    "connect-src 'self' profiles.{{root}} tokens.{{root}};",
    "frame-src supervisor.{{root}};",
    "frame-ancestors 'self' home.{{root}};",
    "base-uri 'none';",
    "form-action 'self';",
    "object-src 'none';",
);

/// A stored folder's row, and lookups in it: one read, however many names
/// are asked of it.
struct Folder(Vec<u8>);

impl Folder {
    fn open(hash: &[u8; 32]) -> Folder {
        match store::folder_bytes(IPFS, &(*hash).into()) {
            Some(bytes) => Folder(bytes),
            None => read::fault(&Cid::node(*hash), "its entries"),
        }
    }

    fn get(&self, name: &str) -> Option<Entry> {
        if self.0.is_empty() {
            return None;
        }
        let view = core::folder_view(&self.0);
        core::find(&view, name).map(|at| core::entry_at(&view, at))
    }

    fn file(&self, name: &str) -> Option<Entry> {
        self.get(name).filter(|entry| entry.kind == FILE)
    }
}

/// The network's host as a policy names it: the request's host without its
/// first label, with the port the browser used (as `sites`:
/// `cspRootDomain`).
fn root_domain(request: &HttpRequest) -> String {
    let root = request.host.split_once('.').map_or("", |(_, root)| root);
    let root = root
        .rsplit_once(':')
        .filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit()))
        .map_or(root, |(host, _)| host);
    let port = request
        .get_header("host")
        .and_then(|host| {
            host.rfind(':')
                .filter(|at| !host[*at..].contains(']'))
                .map(|at| &host[at..])
        })
        .unwrap_or("");
    format!("{root}{port}")
}

/// The site's own policy (`_csp`), if it has a usable one: a file of one
/// chunk, at most `MAX_CSP` bytes of printable text on one line (it
/// becomes a header's value).
fn own_policy(site: &Folder) -> Option<Option<String>> {
    // None: the site has no `_csp`. Some(None): it has one that is not
    // usable (not a file, longer than `MAX_CSP`, more than one line,
    // stored compressed: the uploaders never compress it), which CLOSES
    // THE SITE as an unreadable `_csp-paths` does (`core::site_policy`).
    let entry = site.get(CSP_FILE)?;
    if entry.kind != FILE
        || !entry.cid.is_raw()
        || entry.tsize > MAX_CSP
        || entry.encoding != core::PLAIN
    {
        return Some(None);
    }
    let bytes = read::chunk_bytes(&entry.cid.digest)
        .unwrap_or_else(|| read::fault(&entry.cid, "its chunk"));
    Some(core::site_policy::site(&bytes))
}

/// The policies of single paths (`_csp-paths`). None: the site has no
/// such file. Some(None): it has one that cannot be read, which closes
/// the site (`core::site_policy`).
fn path_policies(site: &Folder) -> Option<Option<core::site_policy::Paths>> {
    let entry = site.get(PATHS_FILE)?;
    if entry.kind != FILE
        || !entry.cid.is_raw()
        || entry.tsize > core::site_policy::MAX_PATHS
        || entry.encoding != core::PLAIN
    {
        return Some(None);
    }
    let bytes = read::chunk_bytes(&entry.cid.digest)
        .unwrap_or_else(|| read::fault(&entry.cid, "its chunk"));
    Some(core::site_policy::Paths::read(&bytes))
}

/// Whether the site's build said that the file at `path` (from the site's
/// top, no leading '/') is named by its content: `_immutable.txt` lists it.
///
/// The shape of a name alone does not say so: `assets/photo-20240101.jpg`
/// has the shape of a bundler's hashed name and was named by hand, and its
/// file may be replaced under the same name, which a browser told to keep
/// it would not see for a year. The build that hashed the names knows which
/// they are (packages/vite.shared.ts writes the list from its own output);
/// a site with no list has no file kept on its name's word.
/// (gofractally/psibase#2315)
///
/// Read only for a request whose path already has the shape, so a page and
/// its other files cost no more reads than before. A list that is not one
/// plain chunk of at most `MAX_IMMUTABLE` bytes lists nothing.
fn listed_immutable(site: &Folder, path: &str) -> bool {
    let Some(entry) = site.file(IMMUTABLE_FILE).filter(|entry| {
        entry.cid.is_raw() && entry.tsize <= MAX_IMMUTABLE && entry.encoding == core::PLAIN
    }) else {
        return false;
    };
    let bytes = read::chunk_bytes(&entry.cid.digest)
        .unwrap_or_else(|| read::fault(&entry.cid, "its chunk"));
    let wanted = path.trim_start_matches('/').as_bytes();
    bytes
        .split(|b| *b == b'\n')
        .any(|line| line.strip_suffix(b"\r").unwrap_or(line) == wanted)
}

/// Whether the site lists `path` (as the site has it: `sent_path`) as its
/// app's to route whatever its ending: it begins with a line of the site's
/// `_routes` (`core::site_routes`, the rule and the one reader).
///
/// ALL OR NOTHING: the reader's verdict on the whole file. One that is not
/// good (over its caps, a line that is no prefix), or that is not one plain
/// chunk of at most `MAX_BYTES` bytes (such a one is not read at all), lists
/// nothing: the site is then answered exactly as one without the file.
/// (That, "never a closed site", is of the file's CONTENT. A fault of the
/// store itself, the folder's row naming a chunk whose bytes are not
/// there, fails the request here as it does for every file this module
/// reads: `read::fault`.)
///
/// Asked only where the answer would otherwise be the site's "Not found":
/// in single-page mode, for a path that named no file and whose last name
/// has an ending. The file is found by its name in the site's row, which
/// is read already: 2 rows more (its chunk row, its bytes), and none for a
/// site without the file.
fn listed_route(site: &Folder, path: &str) -> bool {
    let Some(entry) = site.file(ROUTES_FILE).filter(|entry| {
        entry.cid.is_raw()
            && entry.tsize <= core::site_routes::MAX_BYTES as u64
            && entry.encoding == core::PLAIN
    }) else {
        return false;
    };
    let bytes = read::chunk_bytes(&entry.cid.digest)
        .unwrap_or_else(|| read::fault(&entry.cid, "its chunk"));
    core::site_routes::read(&bytes).is_ok_and(|routes| routes.covers(path))
}

/// Whether If-None-Match names this content (`*`, or a list with its tag
/// in it; a weak tag counts).
pub(crate) fn names_tag(request: &HttpRequest, id: &str) -> bool {
    let Some(value) = request.get_header("if-none-match") else {
        return false;
    };
    value.split(',').any(|tag| {
        let tag = tag.trim();
        let tag = tag.strip_prefix("W/").unwrap_or(tag);
        tag == "*" || tag.trim_matches('"') == id
    })
}

/// What lets a page of any origin read a reply of a site: on a file that
/// is there, and on the site's own "not found".
fn cross_origin() -> Vec<HttpHeader> {
    vec![
        HttpHeader::new("Access-Control-Allow-Origin", "*"),
        HttpHeader::new("Access-Control-Allow-Methods", "GET, OPTIONS, HEAD"),
        HttpHeader::new("Access-Control-Allow-Headers", "*"),
        HttpHeader::new(
            "Access-Control-Expose-Headers",
            &format!("ETag, {VERSION_HEADER}"),
        ),
    ]
}

fn has_extension(name: &str) -> bool {
    name.contains('.')
}

use core::site_policy::{folder_address, names_content, sent_path};
/// Caching: the one copy of the rule is `core::site_policy` (a light
/// client makes the same header from the proven folder). A hashed name is
/// kept without asking again only if the site's own list names it
/// ([`listed_immutable`]).
pub use core::site_policy::{has_hashed_name, KEEP_FOREVER, REVALIDATE};

/// The folder `folder` names for `account`, as a site is served from it.
/// The first name `site` is the folder the account's code entry names,
/// held by the store as published (this file's head); the names after
/// it, and every name of any other folder, are looked up as entries: one
/// row each. `Err`: nothing is published (the entry and the store
/// differ), and why.
fn folder_of(account: AccountNumber, folder: &str) -> Result<Option<[u8; 32]>, &'static str> {
    let Ok(names) = core::split_path(folder) else {
        return Ok(None);
    };
    let (start, below) = match names.split_first() {
        Some((&SITE_FOLDER, below)) => match store::site_of(IPFS, account) {
            store::Site::None => return Ok(None),
            store::Site::Differs(why) => return Err(why),
            store::Site::Folder(folder) => (Some(folder), below),
        },
        _ => (store::root_of(IPFS, account), &names[..]),
    };
    let Some(mut at) = start else {
        return Ok(None);
    };
    for name in below {
        let Some(entry) = Folder::open(&at)
            .get(name)
            .filter(|entry| entry.kind == FOLDER)
        else {
            return Ok(None);
        };
        at = entry.cid.digest.into();
    }
    Ok(Some(at.into()))
}

/// The answer where nothing is published (`ipfs::NOT_PUBLISHED`): 404, in
/// plain words, with nothing of any folder in it.
fn not_published(why: &str) -> HttpReply {
    HttpReply {
        status: 404,
        contentType: "text/plain".into(),
        body: format!("{}: {why}", ipfs::NOT_PUBLISHED)
            .into_bytes()
            .into(),
        headers: vec![
            HttpHeader::new("Cache-Control", "no-cache"),
            HttpHeader::new("X-Content-Type-Options", "nosniff"),
        ],
    }
}

/// What `request` gets from `folder` of `account`, as that account's
/// site. None: the folder is not there (for `site`: the account has no
/// entry of pages and the store holds nothing for it), or it has nothing
/// at that path and no `index.html` of its own (it is not a site): the
/// caller's own not-found applies.
pub fn serve(account: AccountNumber, folder: &str, request: &HttpRequest) -> Option<HttpReply> {
    serve_as(account, folder, request, true)
}

/// As `serve`. With `single_page` false the folder's `_spa` is not used: a
/// path that names no file is not answered with the folder's `index.html`
/// (a folder's own index, `/` and `<folder>/`, is a file it names and is
/// served). That is what the http service asks for an account WITH a
/// server whose server had no answer (`serveSiteFiles`): a query that the
/// server does not know must stay a 404, never a document with 200.
pub fn serve_as(
    account: AccountNumber,
    folder: &str,
    request: &HttpRequest,
    single_page: bool,
) -> Option<HttpReply> {
    if request.method != "GET" && request.method != "HEAD" {
        return None;
    }
    // `/common/` on every host is the shared library and the common
    // queries: it is never a path of an app's site (nor, with `_spa`, the
    // app's to route), whatever the app's folder holds. THE ONE ACCOUNT
    // whose folder has files there is `common-api`: the shared library is
    // its site (`/site/common/...`). The http service asks for a `/common/`
    // path as `common-api` on every host, before it looks at whose host it
    // is (HttpServer.cpp, commonApiPrefix), so what runs on every app's
    // origin from `/common/` can only be a file that `common-api` itself
    // put in its own folder, as it could only be a row of `common-api` in
    // `sites` before.
    if request.path().starts_with(COMMON_PREFIX) && account != COMMON_API {
        return None;
    }
    let target = request.target.to_str().ok();
    let (raw_path, query) = target.map_or(("", None), |target| {
        target
            .split_once('?')
            .map_or((target, None), |(path, query)| (path, Some(query)))
    });
    let path = request.path();
    // None: not a path of any site (more than 16 names, a name too long
    // or with a character no name has). Said below, once the site is
    // known: A SITE ANSWERS FOR EVERY PATH OF ITS HOST, this one with its
    // own not-found. (Returning nothing here let `sites` answer with its
    // page for an account that has none, script and all, on this origin.)
    let parsed = target.and_then(|_| core::split_path(&path).ok());
    let names: Vec<&str> = parsed.clone().unwrap_or_default();
    // The path as the site has it: of the names, each once (`sent_path`).
    let norm = sent_path(&names);

    // The folder (`folder_of`): for `site`, the one the account's entry
    // names and the store holds as published, or the plain answer that
    // nothing is.
    let at = match folder_of(account, folder) {
        Ok(at) => at?,
        Err(why) => return Some(not_published(why)),
    };
    let version = Cid::node(at).to_string();
    let top = Folder::open(&at);
    // AN APP FOLDER (it holds `psibase.json`; ../../APP.md): the whole
    // folder is the site. Its pages are under `site/`; the names of
    // `core::APP_RESERVED` (`/client/…`, `/cli/…`, `/server/…`,
    // `/appstore/…`, `/psibase.json`, `/profile.json`,
    // `/terms-of-service.md`) are served from the
    // folder's own top, so no page can answer for one of them. The site's
    // index page and its settings (`_spa`, `_csp`) are those of `site/`.
    let app = top.file(core::APP_MANIFEST).is_some();
    let reserved = app
        && names
            .first()
            .is_some_and(|name| core::APP_RESERVED.contains(name));
    let pages = if app {
        match top
            .get(core::APP_PAGES)
            .filter(|entry| entry.kind == FOLDER)
        {
            Some(entry) => Folder::open(&entry.cid.digest),
            // (No pages: an app of code alone. Nothing is under `site/`.)
            None => Folder(Vec::new()),
        }
    } else {
        Folder(Vec::new())
    };
    let site = if app { &pages } else { &top };
    let index = site.file(INDEX);
    let spa = single_page && site.get(SPA_FILE).is_some();
    // Where the path's first name is looked up.
    let start = if reserved { &top } else { site };

    // The policy of the reply that sends the site's file at `sent` (the
    // path of the FILE, not of the request: an index page's, and the
    // single page's, is `…/index.html`).
    let policy = |sent: &str| {
        let paths = path_policies(site);
        core::site_policy::of(
            sent,
            paths.as_ref().map(Option::as_ref),
            own_policy(site).as_ref().map(Option::as_deref),
            DEFAULT_CSP,
        )
        .replace("{{root}}", &root_domain(request))
    };
    let common = |headers: &mut Vec<HttpHeader>, sent: &str| {
        headers.push(HttpHeader::new("Content-Security-Policy", &policy(sent)));
        headers.push(HttpHeader::new("X-Content-Type-Options", "nosniff"));
        headers.push(HttpHeader::new(VERSION_HEADER, &version));
    };
    // The site's own not-found (see below, where a path names nothing).
    let not_found = |sent: &str| {
        let mut headers = vec![HttpHeader::new("Cache-Control", "no-cache")];
        headers.extend(cross_origin());
        common(&mut headers, sent);
        HttpReply {
            status: 404,
            contentType: "text/plain".into(),
            body: b"Not found".to_vec().into(),
            headers,
        }
    };
    if parsed.is_none() {
        if !app {
            index.as_ref()?;
        }
        // (No file is sent and no path was read: the site's policy, or a path's whose key is `/`.)
        return Some(not_found("/"));
    }

    // The path: the first name is in the site's row, read already.
    let mut found: Option<Entry> = None;
    let mut inside: Option<Folder> = None;
    let mut missing = false;
    for (i, name) in names.iter().enumerate() {
        let entry = match &inside {
            Some(folder) => folder.get(name),
            None => start.get(name),
        };
        let last = i + 1 == names.len();
        match entry {
            Some(entry) if last => found = Some(entry),
            Some(entry) if entry.kind == FOLDER => inside = Some(Folder::open(&entry.cid.digest)),
            _ => {
                missing = true;
                break;
            }
        }
    }
    // The settings are not pages of the site. (`_routes`: where the site
    // has the FILE. A site with nothing of that name, or a folder, is
    // answered at that path as it was before the setting.)
    let own_list = !reserved
        && names.len() == 1
        && names[0] == ROUTES_FILE
        && site.file(ROUTES_FILE).is_some();
    let setting = own_list
        || (!reserved
            && names.len() == 1
            && (names[0] == SPA_FILE
                || names[0] == CSP_FILE
                || names[0] == PATHS_FILE
                || names[0] == IMMUTABLE_FILE));
    if setting {
        found = None;
        missing = true;
    }

    let mut file: Option<(Entry, &str)> = None;
    // The path, in the site, of the file that is sent.
    // FROM THE NAMES, not from the path as written: `//frame.html`,
    // `/frame.html/` and `/%2Fframe.html` are the file `frame.html` and
    // get the policy of `/frame.html`.
    let mut sent = norm.clone();
    // The file stored under the very name the address says (not an index page, not the single page).
    let mut own_name = false;
    if !missing {
        match found {
            Some(entry) if entry.kind == FILE => {
                own_name = true;
                file = Some((entry, names.last().copied().unwrap_or(INDEX)));
            }
            // A folder, or the site itself: its index page, at the address that ends in '/'.
            folder_entry => {
                if !raw_path.ends_with('/') {
                    // (To the path of the names: `//assets` written back as it came would name a host, `//assets/`.
                    // Each name ESCAPED: they are the decoded ones, and a folder `#box` sent on to `/#box/` is the
                    // site's first page and a fragment.)
                    let mut headers =
                        vec![HttpHeader::new("Location", &folder_address(&names, query))];
                    headers.push(HttpHeader::new("Cache-Control", "no-cache"));
                    common(&mut headers, &norm);
                    return Some(HttpReply {
                        status: 302,
                        contentType: "text/html".into(),
                        body: Vec::new().into(),
                        headers,
                    });
                }
                let page = match folder_entry {
                    Some(entry) => Folder::open(&entry.cid.digest).file(INDEX),
                    // (Reached only with no names: the site itself.)
                    None => index.clone(),
                };
                file = page.map(|entry| (entry, INDEX));
                sent = if names.is_empty() {
                    format!("/{INDEX}")
                } else {
                    format!("{norm}/{INDEX}")
                };
            }
        }
    }
    // Single-page mode: a path that is not a file's name is the app's to
    // route; and one that is (its last name has an ending) where it names
    // no file and the site lists it (`_routes`, read here and nowhere
    // else: only when every cheaper answer is "Not found").
    //
    // A SETTING'S OWN PATH IS NEVER A ROUTE THE SITE LISTS (`/` as a line
    // does not make `/_immutable.txt` the page). And `/_routes` ITSELF,
    // where the site has the file, is in no case the app's to route: it
    // is "Not found" in every mode. (The settings before it whose names
    // have no ending, `/_spa`, `/_csp`, `/_csp-paths`, are the single page
    // in this mode, as they were; never the files.) A site without the
    // file is answered for `/_routes` as for any path that names nothing.
    if file.is_none()
        && spa
        && !reserved
        && !own_list
        && (names.last().map_or(true, |name| !has_extension(name))
            || (!setting && listed_route(site, &norm)))
    {
        file = index.clone().map(|entry| (entry, INDEX));
        sent = format!("/{INDEX}");
    }

    let Some((entry, name)) = file else {
        // Not a site (no index page): the caller says what it says where
        // there is nothing. A site: its own not-found.
        if !app {
            index.as_ref()?;
        }
        // "Not there" is an answer a page of another origin must be able
        // to READ, as it may read a file that is there (the supervisor
        // asks an app's site for its client plugin from its own origin: a
        // 404 it cannot read is a failed fetch, not "it has none"). The
        // same headers as a found file's, so whoever may read the one may
        // read the other, and nobody else.
        return Some(not_found(&norm));
    };

    // As `sites` answers a site's file: any origin may read it.
    let mut headers = vec![
        HttpHeader::new("ETag", &format!("\"{}\"", entry.cid)),
        // The id changes when the content does: a browser keeps the file
        // and asks each time whether it is still that one (304). Where the
        // address itself names the content (a bundler's hashed name under
        // `assets` that the build listed, or `?v=<id>`), it is kept and not
        // asked about again:
        // a page's scripts and styles then cost no request at all the
        // second time, only the page that names them does.
        HttpHeader::new(
            "Cache-Control",
            if names_content(query, &sent, &entry.cid.to_string(), own_name, || {
                // (A reserved name of an app folder is not under its pages: never listed.)
                !reserved && listed_immutable(site, &names.join("/"))
            }) {
                KEEP_FOREVER
            } else {
                REVALIDATE
            },
        ),
    ];
    headers.extend(cross_origin());
    common(&mut headers, &sent);
    // A file stored compressed is sent as it is stored, and says so; a
    // request that does not take Brotli is told so (406), with the site's
    // version as on every reply of the site. Nothing is decoded here.
    crate::encoded(&mut headers, entry.encoding);
    if names_tag(request, &entry.cid.to_string()) {
        return Some(HttpReply {
            status: 304,
            contentType: String::new(),
            body: Vec::new().into(),
            headers,
        });
    }
    if let Some(mut refused) = crate::not_acceptable(request, &entry.cid, entry.encoding) {
        refused
            .headers
            .push(HttpHeader::new(VERSION_HEADER, &version));
        return Some(refused);
    }
    if !entry.cid.is_raw() {
        // More than one chunk: the reply names the rows of its chunks, in
        // order, and the node sends them as the body (to GET; to HEAD it
        // sends the length they come to). Its type and headers are those
        // of any file of the site.
        return Some(
            match read::file_rows(&entry.cid)
                .unwrap_or_else(|| read::fault(&entry.cid, "its top node"))
            {
                Ok(rows) => crate::rows_reply(core::content_type_of(name), headers, &rows),
                Err(chunks) => {
                    let mut reply = crate::too_many_rows_reply(&entry.cid, chunks);
                    reply.headers = vec![
                        HttpHeader::new("Cache-Control", "no-store"),
                        HttpHeader::new("X-Content-Type-Options", "nosniff"),
                        HttpHeader::new(VERSION_HEADER, &version),
                    ];
                    reply
                }
            },
        );
    }
    let body = if request.method == "HEAD" {
        Vec::new()
    } else {
        read::chunk_bytes(&entry.cid.digest).unwrap_or_else(|| read::fault(&entry.cid, "its chunk"))
    };
    Some(HttpReply {
        status: 200,
        contentType: core::content_type_of(name).into(),
        body: body.into(),
        headers,
    })
}
