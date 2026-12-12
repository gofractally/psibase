//! What a request to an app's address gets from its verified folder.
//!
//! THE RULE IS NOT THIS FILE'S: it is `serve` in
//! `packages/user/Ipfs/query-service/src/site.rs`, described in
//! `packages/user/Ipfs/SITES.md` and `APP.md` ("The whole folder is the
//! site"), which a node applies to the folder in its own state. Here it
//! is applied to the folder this program fetched and hashed, so that a
//! verified reply is made of nothing a provider said: not the bytes, not
//! the type, not the policy, not a redirect. It is a second copy and
//! should become one (`../LIGHT.md`, open question 9). If the two drift,
//! what is served here is still a file of the app's own verified folder.
//!
//! Not here: a range of a file (the whole file is sent).
//!
//! WHERE THE ONE COPY SHOULD LIVE. The policy of a reply is already one
//! copy (`ipfs_core::site_policy`, called here and by the node's
//! `query-service/src/site.rs`). The rest of this file is still a second
//! copy of that file's `serve`: the path walk, index pages, `_spa`, the
//! tag, caching (`has_hashed_name`, `names_content`), the encoding choice
//! and the header list. It belongs in `ipfs-core` as one function over a
//! trait `Folders { fn folder(&self, id) -> entries; fn chunk(&self, id)
//! -> bytes }` that returns a reply description (status, type, headers,
//! which stored file and whether to decode it); the query service would
//! implement the trait over its tables and this crate over `Content`.

use ipfs_core::site_policy;
use crate::content::Content;
use crate::Refused;
use ipfs_core::{Cid, Digest, Entry, FILE, FOLDER};

pub const VERSION_HEADER: &str = "Psibase-Site-Version";
pub const SPA_FILE: &str = "_spa";
pub const CSP_FILE: &str = "_csp";
pub const INDEX: &str = "index.html";
pub const COMMON_PREFIX: &str = "/common/";
pub const MAX_CSP: u64 = 4096;
pub const KEEP_FOREVER: &str = "max-age=31536000, immutable";
pub const REVALIDATE: &str = "no-cache";

/// THE SAME WORDS as `DEFAULT_CSP` in the node's `site.rs` (and
/// `DEFAULT_CSP_HEADER` of `sites`).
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

/// What is asked.
#[derive(Debug, Clone, Default)]
pub struct Request<'a> {
    pub method: &'a str,
    /// The path and query, as on the request line.
    pub target: &'a str,
    /// The `Host` header.
    pub host: &'a str,
    pub if_none_match: Option<&'a str>,
    pub accept_encoding: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    None,
    Bytes(Vec<u8>),
    /// A file of more than one chunk: each is read (and hashed) as it is sent.
    Chunks(Vec<(Digest, u32)>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub content_type: String,
    pub headers: Vec<(String, String)>,
    pub body: Body,
    /// The `Content-Length`: of the body, or for HEAD of the body GET would send.
    pub length: u64,
    /// The path names this very file or folder. Not so: the folder has
    /// nothing at the path, and this is its page for such a path (`_spa`)
    /// or its not-found. An app's own server may have an answer where the
    /// folder has none (`packages/user/Ipfs/SITES.md`, "Who answers"), so
    /// the caller asks it first, and uses this where it has none.
    pub exact: bool,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (bytes[at], bytes.get(at + 1).copied().and_then(hex), bytes.get(at + 2).copied().and_then(hex)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The network's host as a policy names it: the request's host without
/// its first label, with the port the browser used.
fn root_domain(host: &str) -> String {
    let (name, port) = match host.rfind(':').filter(|at| !host[*at..].contains(']') && host[*at + 1..].bytes().all(|b| b.is_ascii_digit())) {
        Some(at) => (&host[..at], &host[at..]),
        None => (host, ""),
    };
    let root = name.split_once('.').map_or("", |(_, root)| root);
    format!("{root}{port}")
}

fn names_tag(if_none_match: Option<&str>, id: &str) -> bool {
    let Some(value) = if_none_match else { return false };
    value.split(',').any(|tag| {
        let tag = tag.trim();
        let tag = tag.strip_prefix("W/").unwrap_or(tag);
        tag == "*" || tag.trim_matches('"') == id
    })
}

fn cross_origin() -> Vec<(String, String)> {
    [
        ("Access-Control-Allow-Origin", "*".to_string()),
        ("Access-Control-Allow-Methods", "GET, OPTIONS, HEAD".to_string()),
        ("Access-Control-Allow-Headers", "*".to_string()),
        ("Access-Control-Expose-Headers", format!("ETag, {VERSION_HEADER}")),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_string(), value))
    .collect()
}

pub use site_policy::has_hashed_name;
use site_policy::{names_content, sent_path};

/// A folder's entries, and lookups in them.
struct Folder(Vec<Entry>);

impl Folder {
    fn open(content: &Content, digest: &Digest) -> Result<Folder, Refused> {
        content.folder(digest).map(Folder)
    }

    fn get(&self, name: &str) -> Option<Entry> {
        self.0.binary_search_by(|entry| entry.name.as_bytes().cmp(name.as_bytes())).ok().map(|at| self.0[at].clone())
    }

    fn file(&self, name: &str) -> Option<Entry> {
        self.get(name).filter(|entry| entry.kind == FILE)
    }
}

/// None: no `_csp`. Some(None): one that is not usable, which closes the
/// site (`ipfs_core::site_policy::of`), as the node.
fn own_policy(content: &Content, site: &Folder) -> Result<Option<Option<String>>, Refused> {
    let Some(entry) = site.get(CSP_FILE) else { return Ok(None) };
    if entry.kind != FILE || !entry.cid.is_raw() || entry.tsize > MAX_CSP || entry.encoding != ipfs_core::PLAIN {
        return Ok(Some(None));
    }
    Ok(Some(site_policy::site(&content.chunk(&entry.cid.digest)?)))
}

/// The policies of single paths (`_csp-paths`), as the node reads them
/// (`ipfs_core::site_policy`: the one copy of the rule). The file is
/// fetched by its content id from the proven folder, so the policy this
/// program sends is the one the network published, not a provider's.
fn path_policies(content: &Content, site: &Folder) -> Result<Option<Option<site_policy::Paths>>, Refused> {
    let Some(entry) = site.get(site_policy::PATHS_FILE) else { return Ok(None) };
    if entry.kind != FILE || !entry.cid.is_raw() || entry.tsize > site_policy::MAX_PATHS || entry.encoding != ipfs_core::PLAIN {
        return Ok(Some(None));
    }
    Ok(Some(site_policy::Paths::read(&content.chunk(&entry.cid.digest)?)))
}

/// A file stored compressed is decoded for a client that does not take
/// Brotli only if what is stored is at most this (as the node:
/// `MAX_DECODED_FROM` in the store's `site.rs`).
pub const MAX_DECODED_FROM: u64 = site_policy::MAX_DECODED_FROM;
/// … and the file it decodes to at most this.
pub const MAX_DECODED: usize = site_policy::MAX_DECODED;

/// What `request` gets from the folder `root`, as an app's site. `None`:
/// the folder has no answer (it is not a GET or HEAD, it is under
/// `/common/`, or the folder is not a site): the request is not the
/// site's. `Err`: something under `root` could not be had as what the
/// network published.
pub fn answer(content: &Content, root: &Digest, request: &Request) -> Result<Option<Reply>, Refused> {
    if request.method != "GET" && request.method != "HEAD" {
        return Ok(None);
    }
    let (raw_path, query) = request.target.split_once('?').map_or((request.target, None), |(path, query)| (path, Some(query)));
    let path = percent_decode(raw_path);
    if path.starts_with(COMMON_PREFIX) {
        return Ok(None);
    }
    // (None: not a path of any site. The site's own not-found, below, once the site is known: as the node.)
    let parsed = ipfs_core::split_path(&path).ok();
    let names: Vec<&str> = parsed.clone().unwrap_or_default();
    // The path as the site has it, of the names (`site_policy::sent_path`).
    let norm = sent_path(&names);

    let version = Cid::node(*root).to_string();
    let top = Folder::open(content, root)?;
    let app = top.file(ipfs_core::APP_MANIFEST).is_some();
    let reserved = app && names.first().is_some_and(|name| ipfs_core::APP_RESERVED.contains(name));
    let pages = if app {
        match top.get(ipfs_core::APP_PAGES).filter(|entry| entry.kind == FOLDER) {
            Some(entry) => Folder::open(content, &entry.cid.digest)?,
            None => Folder(Vec::new()),
        }
    } else {
        Folder(Vec::new())
    };
    let site = if app { &pages } else { &top };
    let index = site.file(INDEX);
    let spa = site.get(SPA_FILE).is_some();
    let start = if reserved { &top } else { site };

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
            Some(entry) if entry.kind == FOLDER => inside = Some(Folder::open(content, &entry.cid.digest)?),
            _ => {
                missing = true;
                break;
            }
        }
    }
    if !reserved && names.len() == 1 && (names[0] == SPA_FILE || names[0] == CSP_FILE || names[0] == site_policy::PATHS_FILE) {
        found = None;
        missing = true;
    }

    let own = own_policy(content, site)?;
    let paths = path_policies(content, site)?;
    let root_domain = root_domain(request.host);
    // (`sent`: the path of the FILE sent, in the site.)
    let common = |headers: &mut Vec<(String, String)>, sent: &str| {
        let policy = site_policy::of(sent, paths.as_ref().map(Option::as_ref), own.as_ref().map(Option::as_deref), DEFAULT_CSP).replace("{{root}}", &root_domain);
        headers.push(("Content-Security-Policy".to_string(), policy));
        headers.push(("X-Content-Type-Options".to_string(), "nosniff".to_string()));
        headers.push((VERSION_HEADER.to_string(), version.clone()));
    };

    let not_found = |sent: &str| {
        let mut headers = vec![("Cache-Control".to_string(), "no-cache".to_string())];
        headers.extend(cross_origin());
        common(&mut headers, sent);
        let body = b"Not found".to_vec();
        Reply { status: 404, content_type: "text/plain".into(), headers, length: body.len() as u64, body: Body::Bytes(body), exact: false }
    };
    if parsed.is_none() {
        if !app && index.is_none() {
            return Ok(None);
        }
        return Ok(Some(not_found("/")));
    }

    let mut file: Option<(Entry, String)> = None;
    let mut sent = norm.clone();
    let mut own_name = false;
    if !missing {
        match found {
            Some(entry) if entry.kind == FILE => {
                own_name = true;
                file = Some((entry, names.last().copied().unwrap_or(INDEX).to_string()));
            }
            folder_entry => {
                if !raw_path.ends_with('/') {
                    // (To the path of the names, as the node: `//assets` written back would name a host.)
                    let folder = if names.is_empty() { "/".to_string() } else { format!("{norm}/") };
                    let mut headers = vec![
                        (
                            "Location".to_string(),
                            match query {
                                Some(query) => format!("{folder}?{query}"),
                                None => folder,
                            },
                        ),
                        ("Cache-Control".to_string(), "no-cache".to_string()),
                    ];
                    common(&mut headers, &norm);
                    return Ok(Some(Reply { status: 302, content_type: "text/html".into(), headers, body: Body::None, length: 0, exact: true }));
                }
                let page = match folder_entry {
                    Some(entry) => Folder::open(content, &entry.cid.digest)?.file(INDEX),
                    None => index.clone(),
                };
                file = page.map(|entry| (entry, INDEX.to_string()));
                sent = if names.is_empty() { format!("/{INDEX}") } else { format!("{norm}/{INDEX}") };
            }
        }
    }
    let exact = file.is_some();
    if file.is_none() && spa && !reserved && names.last().map_or(true, |name| !name.contains('.')) {
        file = index.clone().map(|entry| (entry, INDEX.to_string()));
        sent = format!("/{INDEX}");
    }

    let Some((entry, name)) = file else {
        if !app && index.is_none() {
            return Ok(None);
        }
        return Ok(Some(not_found(&norm)));
    };

    let id = entry.cid.to_string();
    let mut headers = vec![("ETag".to_string(), format!("\"{id}\"")), ("Cache-Control".to_string(), if names_content(query, &sent, &id, own_name) { KEEP_FOREVER } else { REVALIDATE }.to_string())];
    headers.extend(cross_origin());
    common(&mut headers, &sent);
    // A FILE STORED COMPRESSED: what the folder's id covers, and what is
    // hashed here chunk by chunk, is the Brotli stream. A client that
    // takes Brotli is sent that stream. One that does not is sent the
    // file DECODED HERE, from the chunks after each was checked: nothing
    // is decoded that did not hash to its content id. (As the node.)
    let decode = entry.encoding == ipfs_core::BR && !ipfs_core::compress::accepts_br(request.accept_encoding);
    if decode {
        headers.push(("Vary".to_string(), "Accept-Encoding".to_string()));
    } else if entry.encoding == ipfs_core::BR {
        headers.push(("Content-Encoding".to_string(), "br".to_string()));
        headers.push(("Vary".to_string(), "Accept-Encoding".to_string()));
    }
    if names_tag(request.if_none_match, &id) {
        return Ok(Some(Reply { status: 304, content_type: String::new(), headers, body: Body::None, length: 0, exact }));
    }
    if decode {
        let chunks = if entry.cid.is_raw() { vec![(entry.cid.digest, entry.tsize as u32)] } else { content.file(&entry.cid)? };
        let stored: u64 = chunks.iter().map(|(_, size)| *size as u64).sum();
        if stored > MAX_DECODED_FROM {
            let body = b"This file is stored compressed (Brotli) and is sent only that way. Ask for it with the header \"Accept-Encoding: br\".\n".to_vec();
            let headers = vec![("Vary".to_string(), "Accept-Encoding".to_string()), ("Cache-Control".to_string(), "no-store".to_string()), ("X-Content-Type-Options".to_string(), "nosniff".to_string()), (VERSION_HEADER.to_string(), version)];
            return Ok(Some(Reply { status: 406, content_type: "text/plain; charset=utf-8".into(), headers, length: body.len() as u64, body: Body::Bytes(body), exact }));
        }
        let too_large = |version: String| {
            let body = b"This file is stored compressed (Brotli) and is sent only that way. Ask for it with the header \"Accept-Encoding: br\".\n".to_vec();
            let headers = vec![("Vary".to_string(), "Accept-Encoding".to_string()), ("Cache-Control".to_string(), "no-store".to_string()), ("X-Content-Type-Options".to_string(), "nosniff".to_string()), (VERSION_HEADER.to_string(), version)];
            Reply { status: 406, content_type: "text/plain; charset=utf-8".into(), headers, length: body.len() as u64, body: Body::Bytes(body), exact }
        };
        let content_type = ipfs_core::content_type_of(&name).to_string();
        // To HEAD: no body, no length promised, and NOTHING FETCHED OR DECODED (as the node).
        if request.method == "HEAD" {
            return Ok(Some(Reply { status: 200, content_type, headers, body: Body::None, length: 0, exact }));
        }
        // Decoded up to `MAX_DECODED` bytes and no further (a small
        // stream can be of a very large file): above it, 406, as the node.
        // (Each chunk is checked against its id as it is had; only then is anything decoded.)
        let mut all = Vec::with_capacity(stored as usize);
        for (digest, _) in &chunks {
            all.extend(content.chunk(digest)?);
        }
        let body = match ipfs_core::compress::decompress_up_to(&all, MAX_DECODED) {
            Ok(body) => body,
            Err(ipfs_core::compress::NotDecoded::TooLarge) => return Ok(Some(too_large(version))),
            Err(ipfs_core::compress::NotDecoded::NotBrotli) => return Err(Refused(format!("{path}: what the network published for it is marked compressed and is not a Brotli stream"))),
        };
        return Ok(Some(Reply { status: 200, content_type, headers, length: body.len() as u64, body: Body::Bytes(body), exact }));
    }
    let content_type = ipfs_core::content_type_of(&name).to_string();
    let head = request.method == "HEAD";
    if entry.cid.is_raw() {
        // (HEAD of a chunk not yet held: its length is the entry's, which the folder's id covers.)
        if head {
            return Ok(Some(Reply { status: 200, content_type, headers, body: Body::None, length: entry.tsize, exact }));
        }
        let bytes = content.chunk(&entry.cid.digest)?;
        return Ok(Some(Reply { status: 200, content_type, headers, length: bytes.len() as u64, body: Body::Bytes(bytes), exact }));
    }
    let chunks = content.file(&entry.cid)?;
    let length = chunks.iter().map(|(_, size)| *size as u64).sum();
    Ok(Some(Reply { status: 200, content_type, headers, length, body: if head { Body::None } else { Body::Chunks(chunks) }, exact }))
}
