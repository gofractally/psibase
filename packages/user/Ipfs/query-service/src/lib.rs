//! The file store's queries: the service `ipfs+1`, the sub-account of `ipfs`
//! that answers its HTTP requests (as `profiles+1` is for `profiles`; this
//! crate is named `r-ipfs` as that one is `r-profiles`). It has no tables
//! of its own yet: it reads `ipfs`'s. The write-only replicated tier
//! (gofractally/psibase#2431) is to live in this account, in tables of its own.
//!
//! - `GET /ipfs/<content id>`: a file by its id. A file of one chunk is
//!   answered whole, with the id as its cache tag. A larger file needs the
//!   node to send rows in order as one body, which it cannot do yet: the
//!   answer is 501 and says so, with where its chunks are listed.
//! - `GET /ipfs/<content id>?chunks=<page>`: the file's chunks in order,
//!   174 a page, as JSON: a client fetches them one by one and checks each.
//! - `GET /@<account>/<path>`: a file by name (as above, with its content
//!   type and encoding), or a folder's listing as JSON (`?first=`, `?after=`).
//!   Nothing there: 404 with `{"error":"not-found"}`. That is only ever
//!   said of an id or a path that nothing names. A file a folder names is
//!   stored whole (the service's invariant): if a part of one is missing
//!   the request fails with a FAULT naming the handle, not with 404.
//!   Every listing and every `resolve` carries the folder's hash, and
//!   `resolve` the hash of the folder it was resolved under (`version`):
//!   one answer is of one block, so the hash says which version of a site
//!   a reply is of.
//! - `POST /graphql`: `folder`, `resolve`, `have`, `chunks`, `holds`,
//!   `price`, `unpinEstimate`. With the content type
//!   `application/x-ipfs-chunk` and a content id as the body: that chunk's
//!   bytes (how a client plugin, which reaches only this door, gets them).
//! - the action `resolve(account, folder, path)`: for the service that
//!   will answer `<account>.<host>` from an account's site folder.
//!
//! WHAT IS SERVED HERE IS SOMEBODY'S FILE ON THIS APP'S OWN HOST, so every
//! file reply carries `Content-Security-Policy: sandbox` and `nosniff`: a
//! stored page shown from `ipfs.<host>` cannot act as this app.

pub const CHUNK_REQUEST: &str = "application/x-ipfs-chunk";
/// The most entries one listing returns, and the page when none is asked for.
pub const MAX_PAGE: usize = 200;
pub const DEFAULT_PAGE: usize = 100;
/// The most content ids one `have` takes.
pub const MAX_HAVE: usize = 1024;
/// The most rows an unpin estimate reads before it says "at least".
pub const ESTIMATE_READS: u32 = 600;
/// The node feature a file of more than one chunk waits for.
pub const MISSING_NODE_FEATURE: &str = "a reply whose body is rows in order (gofractally/psibase#2431, piece 2)";

/// What a path names, as `resolve` answers it.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde, async_graphql::SimpleObject)]
pub struct Resolved {
    /// "file" or "folder"
    pub kind: String,
    /// A file's content id, in text; empty for a folder.
    pub handle: String,
    pub size: u64,
    pub content_type: String,
    pub encoding: String,
    /// A file that is one chunk: it can be answered whole.
    pub single_chunk: bool,
    /// A folder's id (for a listing); 0 for a file.
    pub folder: u64,
    /// A folder's hash (hex): it commits to everything in it. Empty for a file.
    pub hash: String,
    /// The hash of the folder the path was resolved under (`folder`: an
    /// account's `site`, say): which version of that folder this answer
    /// is of. It changes when anything in it changes.
    pub version: String,
}

pub mod read {
    use super::*;
    use ipfs::core::{self, Cid};
    use ipfs::tables::*;
    use ipfs::{FILE, FOLDER};
    use psibase::{AccountNumber, KvMode, Table};

    pub const IPFS: AccountNumber = ipfs::Wrapper::SERVICE;

    pub fn entry(folder: u64, name: &str) -> Option<Entry> {
        EntryTable::with_service(IPFS).get_index_pk().get(&(folder, name.to_string()))
    }

    pub fn resolved(entry: &Entry) -> Resolved {
        let cid = Cid::from_bytes(&entry.handle);
        Resolved {
            kind: if entry.kind == FILE { "file" } else { "folder" }.to_string(),
            handle: cid.map(|c| c.to_string()).unwrap_or_default(),
            size: entry.size,
            content_type: entry.content_type.clone(),
            encoding: entry.encoding.clone(),
            single_chunk: cid.is_some_and(|c| c.is_raw()),
            folder: entry.child,
            hash: if entry.kind == FOLDER { folder_hash(entry.child).unwrap_or_default() } else { String::new() },
            version: String::new(),
        }
    }

    /// What `path` names under `folder` of the account's files: one read
    /// for the account's top row and one for each name. The top folder
    /// itself (no names) is a folder.
    pub fn resolve(account: AccountNumber, folder: &str, path: &str) -> Option<Resolved> {
        let base = core::split_path(folder).ok()?.len();
        let joined = format!("{folder}/{path}");
        let names = core::split_path(&joined).ok()?;
        let top = RootTable::with_service(IPFS).get_index_pk().get(&account)?.folder;
        let mut at = top;
        let mut version_of = top;
        let mut last = None;
        for (i, name) in names.iter().enumerate() {
            let e = entry(at, name)?;
            if (i + 1 < names.len() || i < base) && e.kind != FOLDER {
                return None;
            }
            at = e.child;
            if i + 1 == base {
                version_of = e.child;
            }
            last = Some(e);
        }
        // Two more reads at most: the hash of what was found, if it is a
        // folder, and of the folder it was resolved under.
        let mut found = match last {
            Some(e) => resolved(&e),
            None => Resolved { kind: "folder".into(), handle: String::new(), size: 0, content_type: String::new(), encoding: String::new(), single_chunk: false, folder: top, hash: folder_hash(top)?, version: String::new() },
        };
        found.version = if found.kind == "folder" && found.folder == version_of { found.hash.clone() } else { folder_hash(version_of)? };
        Some(found)
    }

    /// A file that a folder names is stored whole, by the service's
    /// invariant. Where it is not, that is a fault and not "not found".
    pub fn fault(handle: &Cid, what: &str) -> ! {
        psibase::abort_message(&format!("FAULT in the file store: {handle} is named by a folder but {what} is missing. Report this."))
    }

    pub fn chunk_bytes(hash: &[u8; 32]) -> Option<Vec<u8>> {
        let row = ChunkTable::with_service(IPFS).get_index_pk().get(hash)?;
        if row.refs == 0 {
            return None;
        }
        // A replicated chunk's bytes are in the write-only database, which
        // a query may read (and a transaction may not).
        if row.tier == core::REPLICATED {
            let handle = psibase::KvHandle::new(psibase::DbId::WriteOnly, &psio::to_key(&(IPFS, CHUNK_DATA)), KvMode::Read);
            return psibase::kv_get_bytes(&handle, hash);
        }
        psibase::kv_get_bytes(&ipfs::store::chunk_data(IPFS, core::OBJECTIVE, KvMode::Read), hash)
    }

    /// Where a chunk's bytes are: 0 objective, 1 replicated; -1: not
    /// stored. A node is objective.
    pub fn tier(cid: &Cid) -> i32 {
        if cid.is_raw() {
            ChunkTable::with_service(IPFS).get_index_pk().get(&cid.digest).filter(|c| c.refs > 0).map_or(-1, |c| c.tier as i32)
        } else if stored(cid) {
            0
        } else {
            -1
        }
    }

    pub fn stored(cid: &Cid) -> bool {
        if cid.is_raw() {
            ChunkTable::with_service(IPFS).get_index_pk().get(&cid.digest).is_some_and(|c| c.refs > 0)
        } else {
            NodeTable::with_service(IPFS).get_index_pk().get(&cid.digest).is_some_and(|n| n.refs > 0)
        }
    }

    /// The file's size, how many pages of chunks it has, and one page:
    /// the chunks under its `page`th lowest node, in order.
    pub fn chunks(cid: &Cid, page: u32) -> Option<(u64, u32, Vec<([u8; 32], u32)>)> {
        let chunks = ChunkTable::with_service(IPFS);
        if cid.is_raw() {
            let row = chunks.get_index_pk().get(&cid.digest).filter(|c| c.refs > 0)?;
            return Some((row.size as u64, 1, if page == 0 { vec![(row.hash, row.size)] } else { Vec::new() }));
        }
        let nodes = NodeTable::with_service(IPFS);
        let root = nodes.get_index_pk().get(&cid.digest).filter(|n| n.refs > 0)?;
        let size = root.size;
        let pages = size.div_ceil((core::CHUNK * core::MAX_LINKS) as u64) as u32;
        let mut node = root;
        let mut page = page as u64;
        while node.depth > 1 {
            // Every child but the last is full: it covers 174^(depth-2) pages.
            let each = (core::MAX_LINKS as u64).pow(node.depth as u32 - 2);
            let Some(child) = node.children.get((page / each) as usize) else { return Some((size, pages, Vec::new())) };
            page %= each;
            node = nodes.get_index_pk().get(child).unwrap_or_else(|| fault(cid, &format!("its node {}", Cid::node(*child))));
        }
        if page != 0 {
            return Some((size, pages, Vec::new()));
        }
        let mut out = Vec::with_capacity(node.children.len());
        for hash in &node.children {
            out.push((*hash, chunks.get_index_pk().get(hash).unwrap_or_else(|| fault(cid, &format!("its chunk {}", Cid::raw(*hash)))).size));
        }
        Some((size, pages, out))
    }

    /// One page of a folder: entries after the name `after`, at most `first`, and whether more follow.
    pub fn list(folder: u64, after: &str, first: usize) -> (Vec<Entry>, bool) {
        let first = first.clamp(1, MAX_PAGE);
        let table = EntryTable::with_service(IPFS);
        let from = if after.is_empty() { String::new() } else { format!("{after}\0") };
        let mut rows: Vec<Entry> = table.get_index_pk().range((folder, from)..(folder + 1, String::new())).take(first + 1).collect();
        let more = rows.len() > first;
        rows.truncate(first);
        (rows, more)
    }

    pub fn folder_hash(id: u64) -> Option<String> {
        let folder = FolderTable::with_service(IPFS).get_index_pk().get(&id)?;
        Some(core::hex(&core::folder_hash(folder.count, &folder.sum)))
    }

    /// The bytes of rows that unpinning `entry` would release (keys and
    /// values, as storage is billed), reading at most `reads` rows.
    /// False: there was more than that to read, and this is a lower bound.
    pub fn release_estimate(entry: &Entry, reads: &mut u32) -> (u64, bool) {
        let mut bytes = core::cost::entry_row(entry.name.len(), entry.kind == FILE, entry.content_type.len() + entry.encoding.len());
        let mut complete = true;
        // What is still to look at: a block or a folder that this unpin
        // would take the last holder from.
        let mut blocks: Vec<Cid> = Vec::new();
        let mut folders: Vec<u64> = Vec::new();
        if entry.kind == FILE {
            blocks.extend(Cid::from_bytes(&entry.handle));
        } else {
            folders.push(entry.child);
        }
        let chunks = ChunkTable::with_service(IPFS);
        let nodes = NodeTable::with_service(IPFS);
        let folder_rows = FolderTable::with_service(IPFS);
        let entries = EntryTable::with_service(IPFS);
        loop {
            if *reads == 0 {
                complete = blocks.is_empty() && folders.is_empty();
                break;
            }
            if let Some(cid) = blocks.pop() {
                *reads -= 1;
                if cid.is_raw() {
                    if let Some(chunk) = chunks.get_index_pk().get(&cid.digest).filter(|c| c.refs == 1) {
                        bytes += if chunk.tier == core::REPLICATED { core::cost::chunk_row() } else { core::cost::chunk_rows(chunk.size as u64) };
                    }
                } else if let Some(node) = nodes.get_index_pk().get(&cid.digest).filter(|n| n.refs == 1) {
                    bytes += core::cost::node_row(node.children.len());
                    // The same child twice under one node holds it twice.
                    let mut seen: Vec<[u8; 32]> = Vec::new();
                    for child in &node.children {
                        if !seen.contains(child) {
                            seen.push(*child);
                            blocks.push(if node.depth == 1 { Cid::raw(*child) } else { Cid::node(*child) });
                        }
                    }
                }
            } else if let Some(id) = folders.pop() {
                *reads -= 1;
                let Some(folder) = folder_rows.get_index_pk().get(&id).filter(|f| f.refs == 1) else { continue };
                bytes += core::cost::folder_row();
                for e in entries.get_index_pk().range((id, String::new())..(id + 1, String::new())) {
                    if *reads == 0 {
                        complete = false;
                        break;
                    }
                    *reads -= 1;
                    bytes += core::cost::entry_row(e.name.len(), e.kind == FILE, e.content_type.len() + e.encoding.len());
                    if e.kind == FILE {
                        blocks.extend(Cid::from_bytes(&e.handle));
                    } else {
                        folders.push(e.child);
                    }
                }
                let _ = folder;
            } else {
                break;
            }
        }
        (bytes, complete)
    }

    /// The price of storing `bytes` now and the refund for freeing them,
    /// in the smallest unit of the network's billing token, as the
    /// resource service quotes them. None: the network does not bill.
    pub fn quote(bytes: u64) -> Option<(u64, u64)> {
        use psibase::services::virtual_server as vserver;
        use psibase::ServiceWrapper;
        let native = psibase::KvHandle::new(psibase::DbId::Native, &[], KvMode::Read);
        let key = (psibase::CODE_TABLE, psibase::NATIVE_TABLE_PRIMARY_INDEX, vserver::SERVICE);
        let installed = psibase::kv_get::<psibase::CodeRow, _>(&native, &key).ok().flatten().is_some_and(|row| row.codeHash != psibase::Checksum256::default());
        if !installed || !vserver::Wrapper::call().is_billing_enabled() {
            return None;
        }
        Some((vserver::Wrapper::call().get_disk_cost(bytes).value, vserver::Wrapper::call().disk_ref_quote(bytes).value))
    }
}

#[psibase::service(name = "ipfs+1")]
#[allow(non_snake_case)]
mod service {
    use super::read;
    use super::*;
    use async_graphql::*;
    use ipfs::core::Cid;
    use psibase::*;

    #[derive(SimpleObject)]
    struct FileEntry {
        name: String,
        /// "file" or "folder"
        kind: String,
        size: u64,
        content_type: String,
        encoding: String,
        /// A file's content id; empty for a folder.
        handle: String,
        /// A folder's hash (hex); empty for a file.
        hash: String,
    }

    #[derive(SimpleObject)]
    struct FolderPage {
        /// The folder's hash (hex): it commits to everything in it.
        hash: String,
        entries: Vec<FileEntry>,
        has_next_page: bool,
        /// Give it as `after` for the next page.
        end_cursor: String,
    }

    #[derive(SimpleObject)]
    struct ChunkRef {
        /// The sha-256 of the chunk (hex).
        hash: String,
        /// Its content id: what to ask for.
        handle: String,
        size: u32,
    }

    #[derive(SimpleObject)]
    struct ChunkPage {
        /// The file's size in bytes.
        size: u64,
        /// How many pages there are (174 chunks a page).
        pages: u32,
        chunks: Vec<ChunkRef>,
    }

    #[derive(SimpleObject)]
    struct Price {
        /// False: this network does not bill storage; the rest is 0.
        billed: bool,
        /// To store that many bytes now, in the billing token's smallest unit.
        cost: String,
        /// Returned for freeing that many bytes now, same unit.
        refund: String,
    }

    #[derive(SimpleObject)]
    struct UnpinEstimate {
        /// The bytes of rows the unpin would release.
        bytes: u64,
        /// False: the folder is larger than one estimate reads; `bytes`
        /// and `refund` are lower bounds.
        complete: bool,
        billed: bool,
        refund: String,
    }

    fn file_entry(e: &ipfs::tables::Entry) -> FileEntry {
        let r = read::resolved(e);
        FileEntry { name: e.name.clone(), kind: r.kind, size: r.size, content_type: r.content_type, encoding: r.encoding, handle: r.handle, hash: r.hash }
    }

    fn page_of(folder: u64, first: Option<i32>, after: Option<String>) -> FolderPage {
        let first = first.map_or(DEFAULT_PAGE, |n| n.max(1) as usize);
        let (rows, more) = read::list(folder, after.as_deref().unwrap_or(""), first);
        FolderPage {
            hash: read::folder_hash(folder).unwrap_or_default(),
            end_cursor: rows.last().map(|e| e.name.clone()).unwrap_or_default(),
            entries: rows.iter().map(file_entry).collect(),
            has_next_page: more,
        }
    }

    fn chunk_page(cid: &Cid, page: u32) -> Option<ChunkPage> {
        let (size, pages, chunks) = read::chunks(cid, page)?;
        Some(ChunkPage { size, pages, chunks: chunks.into_iter().map(|(hash, size)| ChunkRef { hash: ipfs::core::hex(&hash), handle: Cid::raw(hash).to_string(), size }).collect() })
    }

    struct Query;

    #[Object]
    impl Query {
        /// A folder of an account's files, a page at a time in the order
        /// of the names. Null: there is no such folder.
        async fn folder(&self, account: AccountNumber, path: String, first: Option<i32>, after: Option<String>) -> Option<FolderPage> {
            let found = read::resolve(account, "", &path)?;
            (found.kind == "folder").then(|| page_of(found.folder, first, after))
        }

        /// What `path` names under `folder` of the account's files. Null: nothing.
        async fn resolve(&self, account: AccountNumber, folder: String, path: String) -> Option<Resolved> {
            read::resolve(account, &folder, &path)
        }

        /// For each content id (a chunk's or a node's): whether it is stored.
        async fn have(&self, handles: Vec<String>) -> async_graphql::Result<Vec<bool>> {
            if handles.len() > MAX_HAVE {
                return Err(async_graphql::Error::new("at most 1024 content ids in one question"));
            }
            Ok(handles.iter().map(|h| Cid::parse(h).is_some_and(|cid| read::stored(&cid))).collect())
        }

        /// For each content id: where its bytes are kept (0 objective, 1
        /// replicated), or -1: not stored. An uploader that wants a chunk
        /// objective sends it again if it is only replicated.
        async fn tiers(&self, handles: Vec<String>) -> async_graphql::Result<Vec<i32>> {
            if handles.len() > MAX_HAVE {
                return Err(async_graphql::Error::new("at most 1024 content ids in one question"));
            }
            Ok(handles.iter().map(|h| Cid::parse(h).map_or(-1, |cid| read::tier(&cid))).collect())
        }

        /// A stored file's chunks, in order, 174 a page. Null: not stored.
        async fn chunks(&self, handle: String, page: Option<u32>) -> Option<ChunkPage> {
            chunk_page(&Cid::parse(&handle)?, page.unwrap_or(0))
        }

        /// What an account uploaded and has not put in a file yet
        /// (content ids), after the content id `after`.
        async fn holds(&self, account: AccountNumber, first: Option<i32>, after: Option<String>) -> Vec<String> {
            let first = first.map_or(DEFAULT_PAGE, |n| n.max(1) as usize).min(MAX_PAGE);
            let table = ipfs::tables::HoldTable::with_service(read::IPFS);
            let after = after.and_then(|a| Cid::parse(&a));
            table
                .get_index_pk()
                .range((account, 0u8, [0u8; 32])..=(account, 0xffu8, [0xffu8; 32]))
                .map(|hold| Cid { codec: hold.codec, digest: hold.hash })
                .filter(|cid| after.map_or(true, |a| (cid.codec, cid.digest) > (a.codec, a.digest)))
                .take(first)
                .map(|cid| cid.to_string())
                .collect()
        }

        /// What storing `bytes` costs now, and what freeing them returns.
        async fn price(&self, bytes: u64) -> Price {
            match read::quote(bytes) {
                Some((cost, refund)) => Price { billed: true, cost: cost.to_string(), refund: refund.to_string() },
                None => Price { billed: false, cost: "0".into(), refund: "0".into() },
            }
        }

        /// What unpinning `path` from the account's files would release. Null: nothing is there.
        async fn unpin_estimate(&self, account: AccountNumber, path: String) -> Option<UnpinEstimate> {
            let names = ipfs::core::split_path(&path).ok()?;
            let (name, above) = names.split_last()?;
            let folder = read::resolve(account, "", &above.join("/")).filter(|f| f.kind == "folder")?.folder;
            let entry = read::entry(folder, name)?;
            let mut reads = ESTIMATE_READS;
            let (bytes, complete) = read::release_estimate(&entry, &mut reads);
            let quote = read::quote(bytes);
            Some(UnpinEstimate { bytes, complete, billed: quote.is_some(), refund: quote.map_or(0, |q| q.1).to_string() })
        }
    }

    fn json(status: u16, value: serde_json::Value) -> HttpReply {
        HttpReply { status, contentType: "application/json".into(), body: value.to_string().into_bytes().into(), headers: Vec::new() }
    }

    fn not_found() -> HttpReply {
        json(404, serde_json::json!({ "error": "not-found" }))
    }

    /// A stored file's bytes, if it is one chunk; else what is missing.
    /// `named`: a folder names it (it was reached by a path), so it must be there.
    fn file_reply(cid: &Cid, content_type: &str, encoding: &str, named: bool) -> HttpReply {
        let immutable = !named;
        if !cid.is_raw() {
            if !read::stored(cid) {
                if named {
                    read::fault(cid, "its root node");
                }
                return not_found();
            }
            return json(
                501,
                serde_json::json!({
                    "error": "not-implemented",
                    "message": format!("this file is more than one chunk, and the node cannot send it as one reply yet: it lacks {MISSING_NODE_FEATURE}. Fetch its chunks one by one."),
                    "missing": MISSING_NODE_FEATURE,
                    "handle": cid.to_string(),
                    "chunks": format!("/ipfs/{cid}?chunks=0"),
                }),
            );
        }
        let Some(bytes) = read::chunk_bytes(&cid.digest) else {
            if named {
                read::fault(cid, "its chunk");
            }
            return not_found();
        };
        let mut headers = vec![
            HttpHeader::new("ETag", &format!("\"{cid}\"")),
            HttpHeader::new("Cache-Control", if immutable { "public, max-age=31536000, immutable" } else { "no-cache" }),
            HttpHeader::new("Content-Security-Policy", "sandbox; default-src 'none'"),
            HttpHeader::new("X-Content-Type-Options", "nosniff"),
        ];
        if !encoding.is_empty() {
            headers.push(HttpHeader::new("Content-Encoding", encoding));
        }
        let content_type = if content_type.is_empty() { "application/octet-stream" } else { content_type };
        HttpReply { status: 200, contentType: content_type.into(), body: bytes.into(), headers }
    }

    fn unescape(text: &str) -> Option<String> {
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' {
                let hex = text.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            } else {
                out.push(bytes[i]);
                i += 1;
            }
        }
        String::from_utf8(out).ok()
    }

    fn arg<'a>(query: &'a str, name: &str) -> Option<&'a str> {
        query.split('&').find_map(|pair| pair.split_once('=').filter(|(key, _)| *key == name).map(|(_, value)| value))
    }

    fn serve_files(request: &HttpRequest) -> Option<HttpReply> {
        let target = request.target.to_string_lossy();
        let (path, query) = target.split_once('?').unwrap_or((&target, ""));
        if request.method == "POST" && path == "/graphql" && request.contentType == CHUNK_REQUEST {
            let cid = std::str::from_utf8(&request.body).ok().and_then(|text| Cid::parse(text.trim())).filter(|cid| cid.is_raw());
            let Some(bytes) = cid.and_then(|cid| read::chunk_bytes(&cid.digest)) else { return Some(not_found()) };
            return Some(HttpReply { status: 200, contentType: "application/octet-stream".into(), body: bytes.into(), headers: Vec::new() });
        }
        if request.method != "GET" && request.method != "HEAD" {
            return None;
        }
        if let Some(id) = path.strip_prefix("/ipfs/") {
            let Some(cid) = Cid::parse(id) else { return Some(json(400, serde_json::json!({ "error": "not-a-content-id" }))) };
            if let Some(page) = arg(query, "chunks") {
                let page = chunk_page(&cid, page.parse().unwrap_or(0));
                return Some(match page {
                    Some(page) => json(
                        200,
                        serde_json::json!({ "size": page.size, "pages": page.pages, "chunks": page.chunks.iter().map(|c| serde_json::json!({ "hash": c.hash, "handle": c.handle, "size": c.size })).collect::<Vec<_>>() }),
                    ),
                    None => not_found(),
                });
            }
            return Some(file_reply(&cid, "", "", false));
        }
        if let Some(rest) = path.strip_prefix("/@") {
            let rest = unescape(rest)?;
            let (account, path) = rest.split_once('/').unwrap_or((&rest, ""));
            let Ok(account) = AccountNumber::from_exact(account) else { return Some(not_found()) };
            let Some(found) = read::resolve(account, "", path) else { return Some(not_found()) };
            if found.kind == "file" {
                let cid = Cid::parse(&found.handle)?;
                return Some(file_reply(&cid, &found.content_type, &found.encoding, true));
            }
            // A page asks for the app, not for the listing: the site's
            // files answer it (the file manager, when it is built).
            let wants_page = request.headers.iter().any(|h| h.matches("Accept") && h.value.to_string_lossy().starts_with("text/html"));
            if wants_page {
                return None;
            }
            let page = page_of(found.folder, arg(query, "first").and_then(|n| n.parse().ok()), arg(query, "after").and_then(unescape));
            return Some(json(
                200,
                serde_json::json!({
                    "hash": page.hash,
                    "entries": page.entries.iter().map(|e| serde_json::json!({ "name": e.name, "kind": e.kind, "size": e.size, "type": e.content_type, "encoding": e.encoding, "handle": e.handle, "hash": e.hash })).collect::<Vec<_>>(),
                    "hasNextPage": page.has_next_page,
                    "endCursor": page.end_cursor,
                }),
            ));
        }
        None
    }

    /// What `path` names under `folder` of `account`'s files (its site
    /// folder is `site`): the file's handle, size, type and encoding, or
    /// that it is a folder. None: nothing is there. One read for each name.
    #[action]
    fn resolve(account: AccountNumber, folder: String, path: String) -> Option<Resolved> {
        read::resolve(account, &folder, &path)
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(request: HttpRequest, socket: Option<i32>, user: Option<AccountNumber>) -> Option<HttpReply> {
        None.or_else(|| serve_files(&request)).or_else(|| serve_graphql(&request, Query)).or_else(|| serve_graphiql(&request))
    }
}
