//! An account's website, served from a folder of its files
//! (gofractally/psibase#2431, piece 4; SITES.md).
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
//! The reply is for the ACCOUNT'S OWN ORIGIN, so it is not sandboxed (the
//! replies of `ipfs.<host>` itself are, and stay so: `file_reply` in
//! `lib.rs`). It carries the policy `sites` gives a site by default.
//!
//! SETTINGS ARE FILES IN THE FOLDER, so they switch with the site, in the
//! one write that switches it:
//!
//! - `_spa` (any content): single-page mode. A path with no extension that
//!   names nothing is answered with the folder's `index.html`.
//! - `_csp`: the text of the Content-Security-Policy for every reply of
//!   the site, in place of the default. `{{root}}` in it is replaced by
//!   the network's host, as `sites` does.
//! - `_immutable.txt`: the paths of the files the site's build named by their
//!   content, one a line. Such a file, where its name also has a bundler's
//!   shape under `assets`, is answered to be kept without asking again.
//!
//! READS (rows read from the database) for one request, with the site in a
//! folder one name deep (`site`):
//!
//! | | rows |
//! |---|---|
//! | the account's top row | 1 |
//! | the top folder (to find `site`) | 1 |
//! | the site folder: the first name of the path, `index.html`, `_spa`, `_csp` are all looked up in this one row | 1 |
//! | each further folder of the path | 1 each |
//! | the file, of one chunk: its chunk row (where its bytes are), its bytes | 2 |
//! | the file, of more: its top node, the links of each node on the way to a chunk, each chunk's small row (where its bytes are); none of its bytes: the node sends those | 2 + 1 for each chunk (+ 2 for each 174 chunks above 174) |
//! | a `_csp` file, where there is one | 2 |
//! | `_immutable.txt`, for a path shaped like a hashed name under `assets` | 2 |
//!
//! `/`: 5. `/css/site.css`: 6. A path that names nothing: 3 (4 a folder
//! down). A reply that is 304 or to HEAD does not read the bytes: one less.

use crate::read::{self, IPFS};
use ipfs::core::{self, Cid, Entry};
use ipfs::store;
use ipfs::{FILE, FOLDER};
use psibase::{AccountNumber, HttpHeader, HttpReply, HttpRequest};

/// The folder of an account's files that is its site when it has no query
/// service to say otherwise.
pub const SITE_FOLDER: &str = "site";
/// On every reply from a site folder: the folder's id, which is the hash
/// of everything in it. A page already open can learn from it that the
/// site changed under it.
pub const VERSION_HEADER: &str = "Psibase-Site-Version";
pub const SPA_FILE: &str = "_spa";
pub const CSP_FILE: &str = "_csp";
/// The files the site's build named by their content, one path a line
/// (`assets/index-B7hKq2Lx.js`): see [`listed_immutable.txt`].
pub const IMMUTABLE_FILE: &str = "_immutable.txt";
/// The longest list read (one chunk, stored as it is).
pub const MAX_IMMUTABLE: u64 = 64 * 1024;
pub const INDEX: &str = "index.html";
/// What every host answers under this is not a site's
/// (`HttpServer::commonApiPrefix`).
pub const COMMON_PREFIX: &str = "/common/";
/// A policy file longer than this is not used.
pub const MAX_CSP: u64 = 4096;

/// The policy of a site that sets none: THE SAME WORDS as
/// `DEFAULT_CSP_HEADER` in `packages/user/Sites/src/Sites.cpp` (read there
/// for why each part is as it is). `sites` is C++ and this is Rust, so the
/// words are written twice; the test
/// `a_site_in_ipfs_has_the_policy_sites_gives_by_default` asks `sites` for
/// its default and holds the two equal.
pub const DEFAULT_CSP: &str = concat!(
    "default-src 'self';",
    "script-src 'self';",
    "style-src 'self' 'unsafe-inline';",
    "img-src 'self' data: profiles.{{root}}/avatar/ tokens.{{root}}/icon/ branding.{{root}};",
    "font-src 'self';",
    "connect-src 'self' profiles.{{root}} tokens.{{root}};",
    "frame-src supervisor.{{root}};",
    "frame-ancestors 'self';",
    "base-uri 'none';",
    "form-action 'self';",
    "object-src 'none';",
);

/// A stored folder's row, and lookups in it: one read, however many names
/// are asked of it.
struct Folder(Vec<u8>);

impl Folder {
    fn open(hash: &[u8; 32]) -> Folder {
        match store::folder_bytes(IPFS, hash) {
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

/// The site's own policy, if it has a usable one: a file of one chunk, at
/// most `MAX_CSP` bytes of printable text on one line (it becomes a
/// header's value).
fn own_policy(site: &Folder) -> Option<String> {
    // (Stored as it is: a policy that was stored compressed is not one. The uploaders never compress it.)
    let entry = site.file(CSP_FILE).filter(|entry| {
        entry.cid.is_raw() && entry.tsize <= MAX_CSP && entry.encoding == core::PLAIN
    })?;
    let bytes = read::chunk_bytes(&entry.cid.digest)
        .unwrap_or_else(|| read::fault(&entry.cid, "its chunk"));
    let text = String::from_utf8(bytes).ok()?;
    let text = text.trim();
    (!text.is_empty() && text.chars().all(|c| c == ' ' || c.is_ascii_graphic()))
        .then(|| text.to_string())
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

/// Whether If-None-Match names this content (`*`, or a list with its tag
/// in it; a weak tag counts).
fn names_tag(request: &HttpRequest, id: &str) -> bool {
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

/// Kept by a browser and used again without asking (not "public": a site
/// may be behind the sign-in gate). THE SAME WORDS as `keepForever` in
/// `packages/user/Sites/src/Sites.cpp`.
pub const KEEP_FOREVER: &str = "max-age=31536000, immutable";
/// Kept, and asked about each time (304 where it is still that content).
pub const REVALIDATE: &str = "no-cache";

/// Whether a file's name says what it holds, as a bundler writes it: under
/// an `assets` folder, and before its extension a `-` or `.` and eight
/// characters of the base64url alphabet with a digit or a capital among
/// them (`index-B7hKq2Lx.js`). THE SAME RULE as `hasHashedName` in
/// `packages/user/Sites/src/Sites.cpp` (gofractally/psibase#2291). HERE
/// the shape is not enough by itself: the name must also be on the site's
/// own list ([`listed_immutable.txt`]). `sites`, which is deprecated and has no
/// such list, still goes by the shape alone.
pub fn has_hashed_name(path: &str) -> bool {
    if !path.contains("/assets/") {
        return false;
    }
    let name = path.rsplit('/').next().unwrap_or("");
    let Some((stem, _)) = name.rsplit_once('.') else {
        return false;
    };
    let stem = stem.as_bytes();
    if stem.len() < 10 {
        return false;
    }
    let separator = stem[stem.len() - 9];
    if separator != b'-' && separator != b'.' {
        return false;
    }
    let hash = &stem[stem.len() - 8..];
    hash.iter()
        .all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
        && hash
            .iter()
            .any(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
}

/// Whether the address of a request names the content it is answered with,
/// so that the answer can be kept without asking again: `?v=<the file's
/// id>` (its ETag), or a hashed name that the site's build listed
/// (`listed`, asked only for a name of that shape), for the file stored
/// under that very name (never for the page sent in place of a path that
/// names nothing).
fn names_content(
    query: Option<&str>,
    path: &str,
    id: &str,
    own_name: bool,
    listed: impl FnOnce() -> bool,
) -> bool {
    let versioned = query.is_some_and(|query| {
        query.split('&').any(|part| {
            part.strip_prefix("v=")
                .is_some_and(|v| v.eq_ignore_ascii_case(id))
        })
    });
    versioned || (own_name && has_hashed_name(path) && listed())
}

/// What `request` gets from `folder` of `account`'s files, as that
/// account's site. None: the folder is not there, or it has nothing at
/// that path and no `index.html` of its own (it is not a site): the
/// caller's own not-found applies.
pub fn serve(account: AccountNumber, folder: &str, request: &HttpRequest) -> Option<HttpReply> {
    if request.method != "GET" && request.method != "HEAD" {
        return None;
    }
    // `/common/` on every host is the shared library and the common
    // queries, which `sites` answers when this has no answer: it is never
    // a path of a site (nor, with `_spa`, the app's to route).
    if request.path().starts_with(COMMON_PREFIX) {
        return None;
    }
    let target = request.target.to_str().ok()?;
    let (raw_path, query) = target
        .split_once('?')
        .map_or((target, None), |(path, query)| (path, Some(query)));
    let path = request.path();
    let names = core::split_path(&path).ok()?;

    // The folder: the account's top row, then one row for each name of `folder`.
    let mut at = store::root_of(IPFS, account)?;
    for name in core::split_path(folder).ok()? {
        at = Folder::open(&at)
            .get(name)
            .filter(|entry| entry.kind == FOLDER)?
            .cid
            .digest;
    }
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
    let spa = site.get(SPA_FILE).is_some();
    // Where the path's first name is looked up.
    let start = if reserved { &top } else { site };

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
    // The settings are not pages of the site.
    if !reserved
        && names.len() == 1
        && (names[0] == SPA_FILE || names[0] == CSP_FILE || names[0] == IMMUTABLE_FILE)
    {
        found = None;
        missing = true;
    }

    let policy = || {
        own_policy(site)
            .unwrap_or_else(|| DEFAULT_CSP.to_string())
            .replace("{{root}}", &root_domain(request))
    };
    let common = |headers: &mut Vec<HttpHeader>| {
        headers.push(HttpHeader::new("Content-Security-Policy", &policy()));
        headers.push(HttpHeader::new("X-Content-Type-Options", "nosniff"));
        headers.push(HttpHeader::new(VERSION_HEADER, &version));
    };

    let mut file: Option<(Entry, &str)> = None;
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
                    let mut headers = vec![HttpHeader::new(
                        "Location",
                        &match query {
                            Some(query) => format!("{raw_path}/?{query}"),
                            None => format!("{raw_path}/"),
                        },
                    )];
                    headers.push(HttpHeader::new("Cache-Control", "no-cache"));
                    common(&mut headers);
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
            }
        }
    }
    // Single-page mode: a path that is not a file's name is the app's to route.
    if file.is_none() && spa && !reserved && names.last().map_or(true, |name| !has_extension(name))
    {
        file = index.clone().map(|entry| (entry, INDEX));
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
        let mut headers = vec![HttpHeader::new("Cache-Control", "no-cache")];
        headers.extend(cross_origin());
        common(&mut headers);
        return Some(HttpReply {
            status: 404,
            contentType: "text/plain".into(),
            body: b"Not found".to_vec().into(),
            headers,
        });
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
            if names_content(query, &path, &entry.cid.to_string(), own_name, || {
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
    common(&mut headers);
    // A file stored compressed is sent as it is stored, and says so; a
    // request that does not take Brotli is told so (406), with the site's
    // version as on every reply of the site.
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
