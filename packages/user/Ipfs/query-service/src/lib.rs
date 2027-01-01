//! The file store's queries: the service `ipfs+1`, the sub-account of `ipfs`
//! that answers its HTTP requests (as `profiles+1` is for `profiles`; this
//! crate is named `r-ipfs` as that one is `r-profiles`). It has no tables
//! of its own: it reads `ipfs`'s, and the chunks whose bytes `ipfs` wrote
//! to the write-only database (the replicated tier), which only a query
//! may read.
//!
//! - `GET /ipfs/<content id>`: a file by its id, with the id as its cache
//!   tag. A file of one chunk is answered with its bytes. A larger file is
//!   answered with WHERE its bytes are: the rows of its chunks, in order
//!   (`psibase::HttpRows`, marked by the header `X-Psibase-Send-Rows`),
//!   which the node sends one after the other as the body; ranges, HEAD
//!   and the length are the node's (`rows_reply`).
//!   `GET /ipfs/<a folder's id>/<path>`: the file at that path under the
//!   folder, sent as its name says (`core::shown_as`); a folder: its listing.
//! - `GET /ipfs/<content id>?chunks=<page>`: the file's chunks in order,
//!   1,024 a page (the links of one node), as JSON: a client fetches them one by one and checks each.
//! - `GET /@<account>/<path>`: a file by name (as above; how it is sent is
//!   read from the end of its name, `core::shown_as`: text and source as
//!   `text/plain`, pictures, PDF, sound and video as what they are, the
//!   rest as a download), or a folder's listing as JSON
//!   (`?first=`, `?after=`). Nothing there: 404 with `{"error":"not-found"}`;
//!   for a page load, the Files page, which says so.
//!   That is only ever said of an id or a path that nothing names. A file
//!   a folder names is stored whole (the service's invariant): if a part
//!   of one is missing the request fails with a FAULT naming the handle,
//!   not with 404.
//! - A FOLDER IS READ AS IT IS STORED: one row for each name of a path,
//!   and the name is found by a binary search over that row; a listing
//!   decodes the entries of its page and no others.
//! - Every listing carries the folder's id; `resolve` carries `version`,
//!   the id of the folder it was resolved under, and `root`, the id of
//!   the account's top folder. A folder's id is the hash of everything in
//!   it, and one answer is of one block: `version` says which version of
//!   a site a reply is of.
//! - `POST /graphql`: `folder`, `resolve`, `have`, `tiers`, `stat`,
//!   `chunks`, `holds`, `price`, `unpinEstimate`. With the content type
//!   `application/x-ipfs-chunk` and a content id as the body: that chunk's
//!   bytes (how a client plugin, which reaches only this door, gets them).
//! - the action `resolve(account, folder, path)`: what a path names.
//! - the action `serveSite(account, folder, request)`: the reply for a
//!   request to an account's website, from a folder of its files
//!   (`site.rs`, SITES.md). That reply is for the ACCOUNT'S origin.
//!
//! WHAT IS SERVED HERE IS SOMEBODY'S FILE ON THIS APP'S OWN HOST, so every
//! file reply carries `Content-Security-Policy: sandbox` and `nosniff`, and
//! no file is sent as a page, a script or a stylesheet (`core::shown_as`:
//! `page.html` is shown as its text): a stored page asked of `ipfs.<host>`
//! cannot act as this app.

pub const CHUNK_REQUEST: &str = "application/x-ipfs-chunk";
/// The most entries one listing returns, and the page when none is asked for.
pub const MAX_PAGE: usize = 200;
pub const DEFAULT_PAGE: usize = 100;
/// The most content ids one `have` takes.
pub const MAX_HAVE: usize = 1024;
/// The most rows an unpin estimate reads before it says "at least".
pub const ESTIMATE_READS: u32 = 600;
/// The most rows the node sends as one body (`psibase::HttpRows`): a file
/// of more chunks than this (64 GiB) cannot be answered as one reply.
pub const MAX_ROWS: u64 = 65_536;

/// What a path names, as `resolve` answers it.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
    async_graphql::SimpleObject,
)]
pub struct Resolved {
    /// "file" or "folder"
    pub kind: String,
    /// The content id, in text: a file's handle, or a folder's id.
    pub handle: String,
    /// A file's STORED bytes (of a compressed file: the compressed
    /// bytes); a folder's: the bytes of everything under it, as the IPFS
    /// tools count them (its blocks, itself included).
    pub size: u64,
    /// A file's content type, from the end of its name; empty for a folder.
    pub content_type: String,
    /// A file that is one chunk: its bytes are one row.
    pub single_chunk: bool,
    /// What a file's stored bytes are: empty, as they are; `br`, the
    /// Brotli stream of the file (`handle` and `size` are of the stored
    /// bytes either way).
    pub encoding: String,
    /// The id of the folder the path was resolved under (`folder`: an
    /// account's `site`, say): which version of that folder this answer
    /// is of. It is the hash of everything in it.
    pub version: String,
    /// The id of the account's top folder.
    pub root: String,
}

pub mod apps;
pub mod site;

/// The answer for a stored file of more than one chunk: an ordinary reply
/// (status 200, the content type and headers of the whole file) whose body
/// is not the file but the record of the rows that hold it, in order, and
/// the one header that says so. The node sends those rows' values as the
/// body, sets its length, and answers `Range`, `If-Range`, `If-None-Match`
/// and `HEAD` itself (gofractally/psibase#2431, piece 2). The same for a
/// file asked of `ipfs.<host>` and for one of an account's site.
pub fn rows_reply(
    content_type: &str,
    mut headers: Vec<psibase::HttpHeader>,
    rows: &psibase::HttpRows,
) -> psibase::HttpReply {
    headers.push(psibase::HttpHeader::new(psibase::SEND_ROWS_HEADER, "1"));
    psibase::HttpReply {
        status: 200,
        contentType: content_type.into(),
        body: psio::to_pssz(rows).into(),
        headers,
    }
}

/// The answer for a stored file of more chunks than one reply can name
/// (`MAX_ROWS`): it is there, and is read chunk by chunk.
pub fn too_many_rows_reply(cid: &ipfs::core::Cid, chunks: u64) -> psibase::HttpReply {
    let value = serde_json::json!({
        "error": "too-many-chunks",
        "message": format!("this file is {chunks} chunks, and one reply sends at most {MAX_ROWS}. Fetch its chunks one by one."),
        "handle": cid.to_string(),
        "chunks": format!("/ipfs/{cid}?chunks=0"),
    });
    psibase::HttpReply {
        status: 500,
        contentType: "application/json".into(),
        body: value.to_string().into_bytes().into(),
        headers: Vec::new(),
    }
}

/// The headers that say a reply's body is the Brotli stream of the file
/// (it was stored so): `Content-Encoding`, and `Vary`, since another
/// request for the same address may be refused (`not_acceptable`).
pub fn encoded(headers: &mut Vec<psibase::HttpHeader>, encoding: u8) {
    if encoding == ipfs::core::BR {
        headers.push(psibase::HttpHeader::new("Content-Encoding", "br"));
        headers.push(psibase::HttpHeader::new("Vary", "Accept-Encoding"));
    }
}

/// For a file stored compressed and a request that does not take Brotli:
/// the refusal, in a sentence. The stored bytes are sent only as what
/// they are; nothing here or in the node decompresses.
pub fn not_acceptable(
    request: &psibase::HttpRequest,
    cid: &ipfs::core::Cid,
    encoding: u8,
) -> Option<psibase::HttpReply> {
    if encoding != ipfs::core::BR
        || ipfs::core::compress::accepts_br(
            &request.get_header("accept-encoding").unwrap_or_default(),
        )
    {
        return None;
    }
    let text = format!(
        "This file is stored compressed (Brotli) and is sent only that way. Ask for it with the header \"Accept-Encoding: br\"; or fetch its stored bytes at /ipfs/{cid} on the Files app's address and decompress them yourself.\n"
    );
    Some(psibase::HttpReply {
        status: 406,
        contentType: "text/plain; charset=utf-8".into(),
        body: text.into_bytes().into(),
        headers: vec![
            psibase::HttpHeader::new("Vary", "Accept-Encoding"),
            psibase::HttpHeader::new("Cache-Control", "no-store"),
            psibase::HttpHeader::new("X-Content-Type-Options", "nosniff"),
        ],
    })
}

pub mod read {
    use super::*;
    use ipfs::core::{self, Cid, Entry};
    use ipfs::store;
    use ipfs::tables::*;
    use ipfs::{FILE, FOLDER};
    use psibase::{AccountNumber, KvMode, Table};

    pub const IPFS: AccountNumber = ipfs::Wrapper::SERVICE;

    /// A file's bytes, from what a folder says of it: a chunk's size is
    /// in its entry; a larger file's is in its top node's row.
    pub fn file_size(entry: &Entry) -> u64 {
        if entry.kind == FOLDER || entry.cid.is_raw() {
            return entry.tsize;
        }
        match NodeTable::with_service(IPFS)
            .get_index_pk()
            .get(&entry.cid.digest.into())
        {
            Some(node) => node.size,
            None => fault(&entry.cid, "its top node"),
        }
    }

    fn resolved(entry: &Entry) -> Resolved {
        let file = entry.kind == FILE;
        Resolved {
            kind: if file { "file" } else { "folder" }.to_string(),
            handle: entry.cid.to_string(),
            size: file_size(entry),
            content_type: if file {
                core::content_type_of(&entry.name).to_string()
            } else {
                String::new()
            },
            single_chunk: file && entry.cid.is_raw(),
            encoding: core::encoding_name(entry.encoding).to_string(),
            version: String::new(),
            root: String::new(),
        }
    }

    /// A stored folder as an entry that names it would have it.
    fn folder_entry(hash: &[u8; 32]) -> Option<Entry> {
        let row = FolderTable::with_service(IPFS)
            .get_index_pk()
            .get(&(*hash).into())?;
        Some(Entry {
            name: String::new(),
            cid: Cid::node(*hash),
            tsize: row.tsize,
            kind: FOLDER,
            encoding: core::PLAIN,
        })
    }

    /// What `names` name under the stored folder `top`: one read for each
    /// name. With it, the id of the folder `base` names deep.
    pub fn walk(top: Entry, names: &[&str], base: usize) -> Option<(Entry, Cid)> {
        let mut at = top;
        let mut version = at.cid;
        for (i, name) in names.iter().enumerate() {
            if at.kind != FOLDER {
                return None;
            }
            at = store::entry_in(IPFS, &at.cid.digest.into(), name)?;
            if i + 1 == base {
                if at.kind != FOLDER {
                    return None;
                }
                version = at.cid;
            }
        }
        Some((at, version))
    }

    /// What `path` names in the account's SITE: the folder its code entry
    /// names, where the store holds that folder as published
    /// (`ipfs::store::site_of`: two reads), and one read for each name.
    /// None: the account has no pages, nothing is published (the entry and
    /// the store differ), or the path names nothing. No path of the
    /// account's files is looked at.
    pub fn resolve_site(account: AccountNumber, path: &str) -> Option<Resolved> {
        let store::Site::Folder(top) = store::site_of(IPFS, account) else {
            return None;
        };
        let names = core::split_path(path).ok()?;
        let (found, version) = walk(folder_entry(&top)?, &names, 0)?;
        let mut answer = resolved(&found);
        if let Some(name) = names.last() {
            answer.content_type = if found.kind == FILE {
                core::content_type_of(name).to_string()
            } else {
                String::new()
            };
        }
        answer.version = version.to_string();
        Some(answer)
    }

    /// What `path` names under `folder` of the account's files: one read
    /// for the account's top row and one for each name. The top folder
    /// itself (no names) is a folder.
    pub fn resolve(account: AccountNumber, folder: &str, path: &str) -> Option<Resolved> {
        let base = core::split_path(folder).ok()?.len();
        let joined = format!("{folder}/{path}");
        let names = core::split_path(&joined).ok()?;
        let root = store::root_of(IPFS, account)?;
        let (found, version) = walk(folder_entry(&root)?, &names, base)?;
        let mut answer = resolved(&found);
        if let Some(name) = names.last() {
            answer.content_type = if found.kind == FILE {
                core::content_type_of(name).to_string()
            } else {
                String::new()
            };
        }
        answer.version = version.to_string();
        answer.root = Cid::node(root.into()).to_string();
        Some(answer)
    }

    /// A file that a folder names is stored whole, by the service's
    /// invariant. Where it is not, that is a fault and not "not found".
    pub fn fault(handle: &Cid, what: &str) -> ! {
        psibase::abort_message(&format!("FAULT in the file store: {handle} is named by a folder but {what} is missing. Report this."))
    }

    pub fn chunk_bytes(hash: &[u8; 32]) -> Option<Vec<u8>> {
        let row = ChunkTable::with_service(IPFS)
            .get_index_pk()
            .get(&(*hash).into())?;
        if row.refs == 0 {
            return None;
        }
        // The rows of its tier, as the store says where they are: a
        // replicated chunk's bytes are in the write-only database, which
        // a query may read (and a transaction may not).
        psibase::kv_get_bytes(&ipfs::store::chunk_data(IPFS, row.tier, KvMode::Read), hash)
    }

    /// Where a chunk's bytes are: 0 objective, 1 replicated; -1: not
    /// stored. A node or a folder is objective.
    pub fn tier(cid: &Cid) -> i32 {
        store::stored_whole(IPFS, cid).map_or(-1, |found| found.tier as i32)
    }

    pub fn stored(cid: &Cid) -> bool {
        stat(cid).is_some()
    }

    /// A stored chunk, file or folder as an entry that names it would
    /// have it (without a name), and a file's bytes. None: not stored.
    pub fn stat(cid: &Cid) -> Option<(Entry, u64)> {
        let found = store::stored_whole(IPFS, cid)?;
        Some((
            Entry {
                name: String::new(),
                cid: *cid,
                tsize: found.tsize,
                kind: found.kind,
                encoding: core::PLAIN,
            },
            found.size,
        ))
    }

    /// The file's size, how many pages of chunks it has, and one page:
    /// the chunks under its `page`th lowest node, in order.
    pub fn chunks(cid: &Cid, page: u32) -> Option<(u64, u32, Vec<([u8; 32], u32)>)> {
        let (size, pages, rows) = chunk_rows(cid, page)?;
        Some((
            size,
            pages,
            rows.into_iter()
                .map(|row| (row.hash.into(), row.size))
                .collect(),
        ))
    }

    /// A stored file of more than one chunk as the rows that hold its
    /// bytes, in order: each chunk's database (its tier's) and the whole
    /// key of its bytes there (`store::chunk_data_key`), for a reply the
    /// node sends from them (`rows_reply`). Read a page of chunks at a
    /// time, as `chunks` lists them: a row for each node on the way and
    /// one small row for each chunk; no chunk's bytes are read. None: not
    /// stored. Err: it has more chunks (that many) than one reply names.
    ///
    /// What the record says is held to the store's own rule before it is
    /// given out: every chunk but the last is 1,048,576 bytes, the last at
    /// least one, and together they are the file's size.
    pub fn file_rows(cid: &Cid) -> Option<Result<psibase::HttpRows, u64>> {
        let (size, pages, first) = chunk_rows(cid, 0)?;
        let count = size.div_ceil(core::CHUNK as u64);
        if count > MAX_ROWS {
            return Some(Err(count));
        }
        let mut rows = Vec::with_capacity(count as usize);
        let mut bytes = 0u64;
        let mut page = first;
        for next in 1..=pages {
            for chunk in &page {
                if bytes % core::CHUNK as u64 != 0 || chunk.size == 0 {
                    fault(
                        cid,
                        &format!(
                            "the whole of a chunk before {}",
                            Cid::raw(chunk.hash.into())
                        ),
                    );
                }
                bytes += chunk.size as u64;
                rows.push(psibase::HttpRow {
                    db: store::chunk_db(chunk.tier) as u32,
                    key: store::chunk_data_key(IPFS, &chunk.hash),
                });
            }
            if next == pages {
                break;
            }
            page = chunk_rows(cid, next)
                .unwrap_or_else(|| fault(cid, "its top node"))
                .2;
        }
        if bytes != size || rows.len() as u64 != count {
            fault(
                cid,
                &format!("{} of its {size} bytes", size.saturating_sub(bytes)),
            );
        }
        Some(Ok(psibase::HttpRows {
            size,
            rowSize: core::CHUNK as u64,
            rows,
        }))
    }

    /// As `chunks`, with each chunk's whole small row (its tier too).
    fn chunk_rows(cid: &Cid, page: u32) -> Option<(u64, u32, Vec<Chunk>)> {
        let chunks = ChunkTable::with_service(IPFS);
        if cid.is_raw() {
            let row = chunks
                .get_index_pk()
                .get(&cid.digest.into())
                .filter(|c| c.refs > 0)?;
            return Some((
                row.size as u64,
                1,
                if page == 0 { vec![row] } else { Vec::new() },
            ));
        }
        let nodes = NodeTable::with_service(IPFS);
        let root = nodes
            .get_index_pk()
            .get(&cid.digest.into())
            .filter(|n| n.refs > 0)?;
        let size = root.size;
        let pages = size.div_ceil((core::CHUNK * core::MAX_LINKS) as u64) as u32;
        let links = |hash: &[u8; 32]| {
            store::node_links(IPFS, &(*hash).into()).unwrap_or_else(|| {
                fault(cid, &format!("the links of its node {}", Cid::node(*hash)))
            })
        };
        let mut depth = root.depth;
        let mut children = links(&cid.digest);
        let mut page = page as u64;
        while depth > 1 {
            // Every child but the last is full: it covers 1,024^(depth-2) pages.
            let each = (core::MAX_LINKS as u64).pow(depth as u32 - 2);
            let Some(child) = children.get((page / each) as usize).copied() else {
                return Some((size, pages, Vec::new()));
            };
            page %= each;
            children = links(&child);
            depth -= 1;
        }
        if page != 0 {
            return Some((size, pages, Vec::new()));
        }
        let mut out = Vec::with_capacity(children.len());
        for hash in &children {
            out.push(
                chunks.get_index_pk().get(hash).unwrap_or_else(|| {
                    fault(cid, &format!("its chunk {}", Cid::raw((*hash).into())))
                }),
            );
        }
        Some((size, pages, out))
    }

    /// One page of a stored folder: the entries after the name `after`,
    /// at most `first`; whether more follow; and how many it has in all.
    /// The page's entries are decoded, and no others.
    pub fn list(folder: &[u8; 32], after: &str, first: usize) -> (Vec<Entry>, bool, usize) {
        let first = first.clamp(1, MAX_PAGE);
        let Some(bytes) = store::folder_bytes(IPFS, &(*folder).into()) else {
            fault(&Cid::node(*folder), "its entries")
        };
        let view = core::folder_view(&bytes);
        let count = if bytes.is_empty() { 0 } else { view.len() };
        let mut from = if after.is_empty() || count == 0 {
            0
        } else {
            core::lower_bound(&view, after)
        };
        if from < count && !after.is_empty() && core::entry_at(&view, from).name == after {
            from += 1;
        }
        let to = (from + first).min(count);
        (
            (from..to).map(|i| core::entry_at(&view, i)).collect(),
            to < count,
            count,
        )
    }

    /// The billed bytes of the rows that taking `cid` out of a folder
    /// nothing else names would release (each row as `rows` bills it),
    /// reading at most `reads` rows. False: there was more than that to
    /// read, and this is a lower bound. (Something named twice under what
    /// is released is counted as kept: a lower bound there too.)
    pub fn release_estimate(cid: &Cid, rows: &core::cost::Rows, reads: &mut u32) -> (u64, bool) {
        let mut bytes = 0;
        // What is still to look at: what this unpin would take a holder from.
        let mut blocks: Vec<Cid> = vec![*cid];
        let chunks = ChunkTable::with_service(IPFS);
        let nodes = NodeTable::with_service(IPFS);
        let folders = FolderTable::with_service(IPFS);
        while let Some(cid) = blocks.pop() {
            if *reads == 0 {
                return (bytes, false);
            }
            *reads -= 1;
            if cid.is_raw() {
                if let Some(chunk) = chunks
                    .get_index_pk()
                    .get(&cid.digest.into())
                    .filter(|c| c.refs == 1)
                {
                    bytes += if chunk.tier == core::REPLICATED {
                        rows.chunk_row()
                    } else {
                        rows.chunk_rows(chunk.size as u64)
                    };
                }
            } else if let Some(node) = nodes.get_index_pk().get(&cid.digest.into()) {
                if node.refs != 1 {
                    continue;
                }
                bytes += rows.node_rows(node.children as usize);
                // The same child twice under one node holds it twice.
                let mut seen: Vec<[u8; 32]> = Vec::new();
                for child in store::node_links(IPFS, &cid.digest.into()).unwrap_or_default() {
                    if !seen.contains(&child) {
                        seen.push(child.into());
                        blocks.push(if node.depth == 1 {
                            Cid::raw(child.into())
                        } else {
                            Cid::node(child.into())
                        });
                    }
                }
            } else if folders
                .get_index_pk()
                .get(&cid.digest.into())
                .is_some_and(|f| f.refs == 1)
            {
                let stored = store::folder_bytes(IPFS, &cid.digest.into()).unwrap_or_default();
                bytes += rows.folder_rows(stored.len() as u64);
                if !stored.is_empty() {
                    let view = core::folder_view(&stored);
                    blocks.extend((0..view.len()).map(|i| core::entry_at(&view, i).cid));
                }
            }
        }
        (bytes, true)
    }

    /// What unpinning the path `names` of an account's files would
    /// release. None: nothing is there. If a folder on the way is named
    /// by something else too (a copy, another account), it stays as it
    /// is with everything in it, and nothing is released.
    pub fn unpin_estimate(
        account: AccountNumber,
        names: &[&str],
        rows: &core::cost::Rows,
    ) -> Option<(u64, bool)> {
        let folders = FolderTable::with_service(IPFS);
        let (name, above) = names.split_last()?;
        let mut folder = store::root_of(IPFS, account)?;
        let mut only = folders.get_index_pk().get(&folder)?.refs == 1;
        for name in above {
            let entry = store::entry_in(IPFS, &folder, name).filter(|e| e.kind == FOLDER)?;
            folder = entry.cid.digest.into();
            only = only && folders.get_index_pk().get(&folder)?.refs == 1;
        }
        let target = store::entry_in(IPFS, &folder, name)?;
        if !only {
            return Some((0, true));
        }
        // The entry itself leaves its folder (which is made anew, that much smaller).
        let mut reads = ESTIMATE_READS;
        let (bytes, complete) = release_estimate(&target.cid, rows, &mut reads);
        Some((bytes + core::cost::entry(name.len()), complete))
    }

    /// The service that bills storage on this network, where one does:
    /// the account `transact` names as billing (its own setting, asked of
    /// it and not read from its table), where that account says its
    /// billing is on. None: `transact` names nobody, or the account it
    /// names has its billing off.
    ///
    /// NO ACCOUNT IS NAMED HERE. The two questions asked of the named
    /// account (`is_billing_enabled` here, `get_disk_cost` in [`quote`])
    /// are the resource service's own, and no part of the interface
    /// `transact` calls a billing service by: an account named as billing
    /// that does not answer them fails the query that asks a price.
    fn billing() -> Option<psibase::AccountNumber> {
        use psibase::services::{transact, virtual_server as resources};
        use psibase::ServiceWrapper;
        let named = transact::Wrapper::call().getBillingService();
        (named.value != 0 && resources::Wrapper::call_to(named).is_billing_enabled())
            .then_some(named)
    }

    /// What a stored row is billed as: the node's rule
    /// (gofractally/psibase#2509), the same on every network.
    pub fn rows() -> core::cost::Rows {
        core::cost::Rows {
            cost: psibase::storage_cost,
        }
    }

    /// The price now of taking `bytes` billed bytes of disk from the
    /// market (the curve's price and the network's surge fee), in the
    /// smallest unit of the network's billing token, as the service that
    /// bills quotes it; and what freeing them pays in tokens, which is
    /// NOTHING (gofractally/psibase#2445): freed bytes return to the
    /// payer's reserved disk, to be used again before any is bought.
    /// The price is an ESTIMATE of what a transaction will be charged: an
    /// account with reserved disk draws on that first, an account that
    /// takes disk fast pays a surge of its own, and what others store in
    /// between moves the price. None: the network does not bill.
    pub fn quote(bytes: u64) -> Option<(u64, u64)> {
        use psibase::services::virtual_server as resources;
        use psibase::ServiceWrapper;
        let bills = billing()?;
        Some((
            resources::Wrapper::call_to(bills)
                .get_disk_cost(bytes)
                .value,
            0,
        ))
    }
}

#[psibase::service(name = "ipfs+1", query = "Query")]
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
        /// A file's stored bytes; a folder's: the bytes of everything under it.
        size: u64,
        /// A file's type, from the end of its name; empty for a folder.
        content_type: String,
        /// The content id: a file's handle, or a folder's id.
        handle: String,
        /// Empty, or `br`: the stored bytes are the Brotli stream of the
        /// file, and `size` and `handle` are of those.
        encoding: String,
    }

    #[derive(SimpleObject)]
    struct FolderPage {
        /// The folder's content id: the hash of everything in it.
        id: String,
        /// How many entries the folder has in all.
        count: u32,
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
        /// How many pages there are (1,024 chunks a page: the links of one node).
        pages: u32,
        chunks: Vec<ChunkRef>,
    }

    #[derive(SimpleObject)]
    struct Price {
        /// False: this network does not bill storage; the rest is 0.
        billed: bool,
        /// An estimate: what a net increase of that many billed bytes
        /// costs now, in the billing token's smallest unit.
        cost: String,
        /// What freeing that many billed bytes pays in tokens: always 0.
        /// Freed bytes return to the payer's reserved disk.
        refund: String,
    }

    #[derive(SimpleObject)]
    struct UploadPrice {
        /// False: this network does not bill storage; the cost is 0.
        billed: bool,
        /// An estimate, in the billing token's smallest unit.
        cost: String,
    }

    #[derive(SimpleObject)]
    struct UnpinEstimate {
        /// The billed bytes of the rows the unpin would release.
        bytes: u64,
        /// False: the folder is larger than one estimate reads; `bytes`
        /// is a lower bound.
        complete: bool,
        billed: bool,
        /// Always 0: the released storage returns to the account's
        /// reserved disk, and no tokens are paid for it.
        refund: String,
    }

    fn file_entry(e: &ipfs::core::Entry) -> FileEntry {
        let file = e.kind == ipfs::FILE;
        FileEntry {
            name: e.name.clone(),
            kind: if file { "file" } else { "folder" }.to_string(),
            size: read::file_size(e),
            content_type: if file {
                ipfs::core::content_type_of(&e.name).to_string()
            } else {
                String::new()
            },
            handle: e.cid.to_string(),
            encoding: ipfs::core::encoding_name(e.encoding).to_string(),
        }
    }

    fn page_of(folder: &Cid, first: Option<i32>, after: Option<String>) -> FolderPage {
        let first = first.map_or(DEFAULT_PAGE, |n| n.max(1) as usize);
        let (rows, more, count) = read::list(&folder.digest, after.as_deref().unwrap_or(""), first);
        FolderPage {
            id: folder.to_string(),
            count: count as u32,
            end_cursor: rows.last().map(|e| e.name.clone()).unwrap_or_default(),
            entries: rows.iter().map(file_entry).collect(),
            has_next_page: more,
        }
    }

    #[derive(SimpleObject)]
    struct Stat {
        /// False: the store does not have it; the rest is empty.
        stored: bool,
        /// "file" or "folder"
        kind: String,
        /// A file's bytes.
        size: u64,
        /// What a folder's entry for it says: the bytes of every block of it.
        tsize: u64,
    }

    fn chunk_page(cid: &Cid, page: u32) -> Option<ChunkPage> {
        let (size, pages, chunks) = read::chunks(cid, page)?;
        Some(ChunkPage {
            size,
            pages,
            chunks: chunks
                .into_iter()
                .map(|(hash, size)| ChunkRef {
                    hash: ipfs::core::hex(&hash),
                    handle: Cid::raw(hash).to_string(),
                    size,
                })
                .collect(),
        })
    }

    #[derive(Default)]
    struct Query;

    #[Object]
    impl Query {
        /// A folder of an account's files, a page at a time in the order
        /// of the names. Null: there is no such folder.
        async fn folder(
            &self,
            account: AccountNumber,
            path: String,
            first: Option<i32>,
            after: Option<String>,
        ) -> Option<FolderPage> {
            let found = read::resolve(account, "", &path)?;
            (found.kind == "folder")
                .then(|| page_of(&Cid::parse(&found.handle).unwrap(), first, after))
        }

        /// What `path` names under `folder` of the account's files. Null: nothing.
        async fn resolve(
            &self,
            account: AccountNumber,
            folder: String,
            path: String,
        ) -> Option<Resolved> {
            read::resolve(account, &folder, &path)
        }

        /// For each content id: what the store has under it. A client that
        /// builds folders where it is asks this for the sizes their
        /// entries carry.
        async fn stat(&self, handles: Vec<String>) -> async_graphql::Result<Vec<Stat>> {
            if handles.len() > MAX_HAVE {
                return Err(async_graphql::Error::new(
                    "at most 1024 content ids in one question",
                ));
            }
            Ok(handles
                .iter()
                .map(|h| match Cid::parse(h).and_then(|cid| read::stat(&cid)) {
                    Some((entry, size)) => Stat {
                        stored: true,
                        kind: if entry.kind == ipfs::FILE {
                            "file"
                        } else {
                            "folder"
                        }
                        .to_string(),
                        size,
                        tsize: entry.tsize,
                    },
                    None => Stat {
                        stored: false,
                        kind: String::new(),
                        size: 0,
                        tsize: 0,
                    },
                })
                .collect())
        }

        /// For each content id (a chunk's, a node's or a folder's): whether it is stored.
        async fn have(&self, handles: Vec<String>) -> async_graphql::Result<Vec<bool>> {
            if handles.len() > MAX_HAVE {
                return Err(async_graphql::Error::new(
                    "at most 1024 content ids in one question",
                ));
            }
            Ok(handles
                .iter()
                .map(|h| Cid::parse(h).is_some_and(|cid| read::stored(&cid)))
                .collect())
        }

        /// For each content id: where its bytes are kept (0 objective, 1
        /// replicated), or -1: not stored. An uploader that wants a chunk
        /// objective sends it again if it is only replicated.
        async fn tiers(&self, handles: Vec<String>) -> async_graphql::Result<Vec<i32>> {
            if handles.len() > MAX_HAVE {
                return Err(async_graphql::Error::new(
                    "at most 1024 content ids in one question",
                ));
            }
            Ok(handles
                .iter()
                .map(|h| Cid::parse(h).map_or(-1, |cid| read::tier(&cid)))
                .collect())
        }

        /// A stored file's chunks, in order, 1,024 a page. Null: not stored.
        async fn chunks(&self, handle: String, page: Option<u32>) -> Option<ChunkPage> {
            chunk_page(&Cid::parse(&handle)?, page.unwrap_or(0))
        }

        /// What an account uploaded and has not put in a file yet
        /// (content ids), after the content id `after`.
        async fn holds(
            &self,
            account: AccountNumber,
            first: Option<i32>,
            after: Option<String>,
        ) -> Vec<String> {
            let first = first
                .map_or(DEFAULT_PAGE, |n| n.max(1) as usize)
                .min(MAX_PAGE);
            let table = ipfs::tables::HoldTable::with_service(read::IPFS);
            let after = after.and_then(|a| Cid::parse(&a));
            table
                .get_index_pk()
                .range((account, 0u8, [0u8; 32].into())..=(account, 0xffu8, [0xffu8; 32].into()))
                .map(|hold| Cid {
                    codec: hold.codec,
                    digest: hold.hash.into(),
                })
                .filter(|cid| after.map_or(true, |a| (cid.codec, cid.digest) > (a.codec, a.digest)))
                .take(first)
                .map(|cid| cid.to_string())
                .collect()
        }

        /// What storing `bytes` from the market costs now. (Freeing them
        /// pays no tokens: `refund` is 0.)
        async fn price(&self, bytes: u64) -> Price {
            match read::quote(bytes) {
                Some((cost, refund)) => Price {
                    billed: true,
                    cost: cost.to_string(),
                    refund: refund.to_string(),
                },
                None => Price {
                    billed: false,
                    cost: "0".into(),
                    refund: "0".into(),
                },
            }
        }

        /// An estimate of what an upload costs now: `kept` billed bytes
        /// stay, and `held` more (the uploader's holds) are written by
        /// one transaction and removed by a later one. All of them are
        /// paid for when written; the held ones then return to the
        /// uploader's reserved disk, which its next upload uses first.
        async fn upload_price(&self, kept: u64, held: u64) -> UploadPrice {
            let cost = read::quote(kept.saturating_add(held)).map(|all| all.0);
            UploadPrice {
                billed: cost.is_some(),
                cost: cost.unwrap_or(0).to_string(),
            }
        }

        /// An estimate of what unpinning `path` from the account's files
        /// would release. Null: nothing is there.
        async fn unpin_estimate(
            &self,
            account: AccountNumber,
            path: String,
        ) -> Option<UnpinEstimate> {
            let names = ipfs::core::split_path(&path).ok()?;
            let (bytes, complete) = read::unpin_estimate(account, &names, &read::rows())?;
            let quote = read::quote(bytes);
            Some(UnpinEstimate {
                bytes,
                complete,
                billed: quote.is_some(),
                refund: quote.map_or(0, |q| q.1).to_string(),
            })
        }
    }

    fn json(status: u16, value: serde_json::Value) -> HttpReply {
        HttpReply {
            status,
            contentType: "application/json".into(),
            body: value.to_string().into_bytes().into(),
            headers: Vec::new(),
        }
    }

    fn not_found() -> HttpReply {
        json(404, serde_json::json!({ "error": "not-found" }))
    }

    /// A stored file: its bytes, if it is one chunk; the rows of its
    /// chunks, for the node to send in order, if it is more (`rows_reply`).
    /// The type and the headers are the same either way.
    /// `named`: a folder names it (it was reached by a path), so it must be there.
    ///
    /// `encoding`: what the folder that names it says its stored bytes are
    /// (`core::BR`: the Brotli stream of the file). They are sent as they
    /// are stored, with `Content-Encoding: br`, to a request that takes
    /// Brotli; one that does not is told so (406): nothing is decompressed
    /// here or by the node. A file asked by its id alone has no encoding:
    /// the id names the stored bytes, and those are what is sent.
    fn file_reply(
        request: &HttpRequest,
        cid: &Cid,
        name: &str,
        named: bool,
        immutable: bool,
        encoding: u8,
    ) -> HttpReply {
        if let Some(refused) = super::not_acceptable(request, cid, encoding) {
            return refused;
        }
        let rows = if cid.is_raw() {
            None
        } else {
            match read::stored(cid).then(|| read::file_rows(cid)).flatten() {
                Some(Ok(rows)) => Some(rows),
                Some(Err(chunks)) => return too_many_rows_reply(cid, chunks),
                None if named => read::fault(cid, "its root node"),
                None => return not_found(),
            }
        };
        // How it is answered HERE, on this app's own origin
        // (`core::shown_as`, gofractally/psibase#2442): text and source as
        // text, which a tab shows; pictures, PDF, sound and video as what
        // they are; anything else as a download. Never as a page, a
        // script or a stylesheet, and sandboxed whatever it is.
        let shown = ipfs::core::shown_as(name);
        let mut headers = vec![
            HttpHeader::new("ETag", &format!("\"{cid}\"")),
            HttpHeader::new(
                "Cache-Control",
                if immutable {
                    "public, max-age=31536000, immutable"
                } else {
                    "no-cache"
                },
            ),
            HttpHeader::new("Content-Security-Policy", "sandbox; default-src 'none'"),
            HttpHeader::new("X-Content-Type-Options", "nosniff"),
        ];
        super::encoded(&mut headers, encoding);
        if let Some(rows) = rows {
            return rows_reply(shown.content_type, headers, &rows);
        }
        let Some(bytes) = read::chunk_bytes(&cid.digest) else {
            if named {
                read::fault(cid, "its chunk");
            }
            return not_found();
        };
        HttpReply {
            status: 200,
            contentType: shown.content_type.into(),
            body: bytes.into(),
            headers,
        }
    }

    /// A FILE ASKED BY ITS ID (`GET /ipfs/<id>`, `GET /ipfs/<a folder's
    /// id>/<path>`) MAY BE READ BY A PAGE OF ANY ORIGIN: the page of another
    /// network fetches a profile or an icon it was given the id of, and a
    /// browser hands a page nothing of an answer that does not say so. What
    /// is answered is the same for whoever asks and for ever (the id is the
    /// hash of the bytes; nothing here reads who asks), and it is what the
    /// chunk door (`POST /graphql`, `application/x-ipfs-chunk`) already
    /// answers any origin.
    ///
    /// ONLY `Access-Control-Allow-Origin: *`: a GET with no header of the
    /// page's own needs no more, and with `*` and no
    /// `Access-Control-Allow-Credentials` a browser gives a page nothing it
    /// fetched with the visitor's cookies. The answer stays sandboxed, of
    /// its stated type and never a page (`file_reply`). NOT for a file by
    /// its name (`/@<account>/<path>`, which changes), a listing, or the
    /// chunk pages: those are not said to be anybody's here.
    fn any_origin_may_read(mut reply: HttpReply) -> HttpReply {
        reply
            .headers
            .push(HttpHeader::new("Access-Control-Allow-Origin", "*"));
        reply
    }

    /// The Files page itself (`../ui`, this app's site), for a page load
    /// of an address that names nothing: the page says so in its own
    /// words ("… has no folder …") and leads to the account's files. It is
    /// the front page of this account's own site folder (`site` of its
    /// files, as every app's site is: SITES.md), whatever the address is:
    /// left to itself, the site answers a missing name that has an ending
    /// (`nope.cpp`) with its bare not-found.
    /// None: this app has no site (the caller's not-found applies).
    fn files_page(request: &HttpRequest) -> Option<HttpReply> {
        let mut front = request.clone();
        front.target = "/".to_string().into();
        own_site(&front)
    }

    /// `request` answered from this app's own site: the folder `site` of
    /// the account `ipfs`'s files (this service is that account's server),
    /// served by the one rule every app's site is served by (`site.rs`).
    fn own_site(request: &HttpRequest) -> Option<HttpReply> {
        site::serve(ipfs::Wrapper::SERVICE, "site", request)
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
        query.split('&').find_map(|pair| {
            pair.split_once('=')
                .filter(|(key, _)| *key == name)
                .map(|(_, value)| value)
        })
    }

    /// `POST /plugin-ids`: the content id of each named plugin file of an
    /// app's site, in one request. The body is what `sites` takes at its
    /// `/plugin-hashes` (`{"files":[{"site":"tokens","path":"/plugin.wasm"}]}`);
    /// the answer is `{"ids":[...]}`, in the same order, null for a file
    /// that is not in that account's site: the folder its code entry
    /// names, where the store holds it as published (`read::resolve_site`;
    /// null too where nothing is published). It says
    /// about each file what a GET of it at the app's own address says (its
    /// ETag is this id), for names ending in ".wasm" only, and lists
    /// nothing: a path must be named to be answered. The supervisor asks
    /// it at start-up for the plugin files it keeps copies of
    /// (gofractally/psibase#2443).
    fn plugin_ids(request: &HttpRequest) -> HttpReply {
        const MOST: usize = 256;
        let asked: Option<Vec<(String, String)>> =
            serde_json::from_slice::<serde_json::Value>(&request.body)
                .ok()
                .and_then(|body| {
                    body.get("files")?
                        .as_array()?
                        .iter()
                        .map(|file| {
                            Some((
                                file.get("site")?.as_str()?.to_string(),
                                file.get("path")?.as_str()?.to_string(),
                            ))
                        })
                        .collect()
                });
        let mut reply = match asked {
            Some(files) if files.len() <= MOST => {
                let ids: Vec<Option<String>> = files
                    .iter()
                    .map(|(site, path)| {
                        if !path.ends_with(".wasm") || path.contains(['?', '#']) {
                            return None;
                        }
                        let account = AccountNumber::from_exact(site).ok()?;
                        read::resolve_site(account, path)
                            .filter(|found| found.kind == "file")
                            .map(|found| found.handle)
                    })
                    .collect();
                json(200, serde_json::json!({ "ids": ids }))
            }
            Some(_) => json(
                400,
                serde_json::json!({ "error": "too many files asked about" }),
            ),
            None => json(
                400,
                serde_json::json!({ "error": "the body is {\"files\":[{\"site\":...,\"path\":...}]}" }),
            ),
        };
        reply.headers = psibase::allow_cors_with_origin("*");
        reply
    }

    fn serve_files(request: &HttpRequest) -> Option<HttpReply> {
        let target = request.target.to_string_lossy();
        let (path, query) = target.split_once('?').unwrap_or((&target, ""));
        if request.method == "POST" && path == "/graphql" && request.contentType == CHUNK_REQUEST {
            let cid = std::str::from_utf8(&request.body)
                .ok()
                .and_then(|text| Cid::parse(text.trim()))
                .filter(|cid| cid.is_raw());
            // Asked by the client's host, which is a page of another origin
            // (the supervisor's): the reply says it may be read there, as a
            // GraphQL reply does. Without it a browser gives the host nothing.
            let Some(bytes) = cid.and_then(|cid| read::chunk_bytes(&cid.digest)) else {
                let mut reply = not_found();
                reply.headers = psibase::allow_cors_with_origin("*");
                return Some(reply);
            };
            return Some(HttpReply {
                status: 200,
                contentType: "application/octet-stream".into(),
                body: bytes.into(),
                headers: psibase::allow_cors_with_origin("*"),
            });
        }
        if request.method == "POST" && path == "/plugin-ids" {
            return Some(plugin_ids(request));
        }
        if request.method != "GET" && request.method != "HEAD" {
            return None;
        }
        if let Some(rest) = path.strip_prefix("/ipfs/") {
            let rest = unescape(rest)?;
            let (id, inner) = rest.split_once('/').unwrap_or((&rest, ""));
            let Some(cid) = Cid::parse(id) else {
                return Some(json(
                    400,
                    serde_json::json!({ "error": "not-a-content-id" }),
                ));
            };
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
            // A folder's id, and perhaps a path under it. What a content
            // id names never changes: by the folder's id, a file is the
            // file of that version for ever.
            if let Some((top, _)) = read::stat(&cid).filter(|(entry, _)| entry.kind == ipfs::FOLDER)
            {
                let Ok(names) = ipfs::core::split_path(inner) else {
                    return Some(not_found());
                };
                let Some((found, _)) = read::walk(top, &names, 0) else {
                    return Some(not_found());
                };
                if found.kind == ipfs::FILE {
                    return Some(any_origin_may_read(file_reply(
                        request,
                        &found.cid,
                        names.last().copied().unwrap_or(""),
                        true,
                        true,
                        found.encoding,
                    )));
                }
                return Some(listing(&found.cid, query));
            }
            if !inner.is_empty() {
                return Some(not_found());
            }
            // `?filename=<name>` (as IPFS gateways take it): the file is
            // answered AS A FILE OF THAT NAME IN A FOLDER IS
            // (`/ipfs/<folder id>/<name>`): the same call, so the same
            // type, the same headers and the same confinement, and no
            // type that a folder naming these bytes so would not give.
            // The stored bytes are sent as they are (an id names them):
            // no encoding is read from the name.
            let name = match arg(query, "filename") {
                Some(name) => match unescape(name).filter(|name| !name.contains('/')) {
                    Some(name) => name,
                    None => {
                        return Some(json(
                            400,
                            serde_json::json!({ "error": "filename-is-not-a-name" }),
                        ))
                    }
                },
                None => String::new(),
            };
            return Some(any_origin_may_read(file_reply(
                request,
                &cid,
                &name,
                false,
                true,
                ipfs::core::PLAIN,
            )));
        }
        if let Some(rest) = path.strip_prefix("/@") {
            let rest = unescape(rest)?;
            let (account, path) = rest.split_once('/').unwrap_or((&rest, ""));
            // A page asks for the app, not for a listing or for "nothing
            // is there": the site's files answer it (the file manager,
            // ../ui, which says so in its own words). A file is its bytes
            // to whoever asks.
            let wants_page = request
                .headers
                .iter()
                .any(|h| h.matches("Accept") && h.value.to_string_lossy().starts_with("text/html"));
            let nothing = || {
                if wants_page {
                    files_page(request)
                } else {
                    Some(not_found())
                }
            };
            let Ok(account) = AccountNumber::from_exact(account) else {
                return nothing();
            };
            let Some(found) = read::resolve(account, "", path) else {
                return nothing();
            };
            let cid = Cid::parse(&found.handle)?;
            if found.kind == "file" {
                let encoding = if found.encoding == "br" {
                    ipfs::core::BR
                } else {
                    ipfs::core::PLAIN
                };
                return Some(file_reply(
                    request,
                    &cid,
                    path.rsplit('/').next().unwrap_or(""),
                    true,
                    false,
                    encoding,
                ));
            }
            if wants_page {
                return None;
            }
            return Some(listing(&cid, query));
        }
        None
    }

    /// A folder's listing, a page of it, as JSON.
    fn listing(folder: &Cid, query: &str) -> HttpReply {
        let page = page_of(
            folder,
            arg(query, "first").and_then(|n| n.parse().ok()),
            arg(query, "after").and_then(unescape),
        );
        json(
            200,
            serde_json::json!({
                "id": page.id,
                "count": page.count,
                "entries": page.entries.iter().map(|e| serde_json::json!({ "name": e.name, "kind": e.kind, "size": e.size, "type": e.content_type, "handle": e.handle, "encoding": e.encoding })).collect::<Vec<_>>(),
                "hasNextPage": page.has_next_page,
                "endCursor": page.end_cursor,
            }),
        )
    }

    /// What `path` names under `folder` of `account`'s files (its site
    /// folder is `site`): the file's handle, size and type, or that it is
    /// a folder; with `version`, the id of `folder` (the site as it is in
    /// this block), and `root`. None: nothing is there. One read for
    /// each name.
    #[action]
    fn resolve(account: AccountNumber, folder: String, path: String) -> Option<Resolved> {
        read::resolve(account, &folder, &path)
    }

    /// The stored bytes of the FILE a content id names (of a compressed
    /// file: the compressed bytes), for a service that keeps a file's
    /// handle and has a rule about its size.
    ///
    /// - `handle`: the 36 bytes of the content id (`psibase::PackageHandle`).
    ///
    /// None: the store does not have that file whole: nothing is stored
    /// under the id, it is being released, the id is a folder's, or the
    /// bytes are no content id. One read (two for a file of several
    /// chunks that is not there).
    ///
    /// ANSWERED INSIDE A TRANSACTION FOR BOTH TIERS OF THIS SERVICE: the
    /// size is in a row every node has, also where the bytes themselves
    /// are replicated and no transaction reads them. A file kept only at
    /// one node (`x-ipfs`) is not this service's, and is not answered.
    #[action]
    fn fileSize(handle: psibase::PackageHandle) -> Option<u64> {
        let cid = Cid::from_bytes(&handle)?;
        read::stat(&cid)
            .filter(|(entry, _)| entry.kind == ipfs::FILE)
            .map(|(_, size)| size)
    }

    /// `request` answered as `account`'s website from the folder `folder`
    /// names. The name `site` is no path: it is the folder the account's
    /// code entry names, served only while the store holds it as the
    /// account's published one, and a 404 that says nothing is published
    /// where the two differ. Any other name is a path of the account's
    /// files. For the http service (`<account>.<host>` of an account with
    /// no server of its own: `site`) and, through the SDK's `serve_site`,
    /// for an app's query service with the name it gives. The reply is for
    /// the account's own origin: not sandboxed, with the policy `sites`
    /// gives a site. None: no such folder (for `site`: no entry and
    /// nothing held as published), or nothing at that path in a folder
    /// that has no `index.html`. See `site.rs` and SITES.md.
    #[action]
    fn serveSite(
        account: AccountNumber,
        folder: String,
        request: HttpRequest,
    ) -> Option<HttpReply> {
        site::serve(account, &folder, &request)
    }

    /// As `serveSite`, files only: the folder's single-page setting
    /// (`_spa`) is not used, so a path that names no file is the site's
    /// 404 and never its `index.html`. For the http service, where an
    /// account's registered server has no answer (HttpServer.cpp,
    /// `siteFallbackApplies`): the files, policies and headers are the
    /// folder's, exactly as `serveSite` sends them.
    #[action]
    fn serveSiteFiles(
        account: AccountNumber,
        folder: String,
        request: HttpRequest,
    ) -> Option<HttpReply> {
        site::serve_as(account, &folder, &request, false)
    }

    /// ONE FILE OF AN APP'S FOLDER IN A PERSON'S FILES, for that app's own
    /// server to answer on the app's own host (a profile's picture at
    /// `profiles.<network>/avatar/<account>`, gofractally/psibase#2592):
    /// the file at `apps/<app>/<path>` of `account`'s files.
    ///
    /// WHO MAY ASK: `app` itself, a sub-account of it (`<app>+1`), or the
    /// server `app` registered with the http service (`getServer(app)`).
    /// The caller is the sender of this call, which the chain sets, in a
    /// query as in a transaction. Anybody else is refused. `path` is
    /// inside the app's folder (names, no `.` or `..`): nothing else of
    /// the person's files can be named.
    ///
    /// THE FILE IS THE PERSON'S, NOT THE APP'S, and it is answered as
    /// somebody's file is on the Files host (`file_reply`), never as a
    /// page of the app: the type its name says by `core::shown_as` (a
    /// picture's ending: that picture's type; a page, a script, any text:
    /// `text/plain`; what the table does not know: bytes), `ETag`: its
    /// content id, `Cache-Control: no-cache`, `X-Content-Type-Options:
    /// nosniff` and `Content-Security-Policy: sandbox; default-src
    /// 'none'`. A request whose `If-None-Match` names the id is answered
    /// 304 with no body. Nothing in the person's folder is a setting here
    /// (`serveSite` reads `_csp`, `_spa` and `index.html` from the folder
    /// it serves, which is right for a site's owner and wrong for a
    /// person's file on an app's host).
    ///
    /// None: no file is at that path (nothing, or a folder), or the
    /// request is not a GET or HEAD: the caller's own 404 applies.
    #[action]
    fn serveAppFile(
        app: AccountNumber,
        account: AccountNumber,
        path: String,
        request: HttpRequest,
    ) -> Option<HttpReply> {
        let caller = get_sender();
        if caller != app
            && !(caller.is_subaccount() && caller.base() == app)
            && psibase::services::http_server::Wrapper::call().getServer(app) != Some(caller)
        {
            abort_message(&format!(
                "{caller} is not the app {app} nor its server: an app's folder in a person's files is served to that app only"
            ));
        }
        if request.method != "GET" && request.method != "HEAD" {
            return None;
        }
        let inside = match ipfs::core::split_path(&path) {
            Ok(names) if !names.is_empty() => names,
            Ok(_) => abort_message("name a file inside the app's folder"),
            Err(fault) => abort_message(fault),
        };
        let app = app.to_string();
        let mut names = vec![ipfs::apps::APPS, app.as_str()];
        names.extend(&inside);
        let entry = ipfs::store::find(read::IPFS, account, &names)
            .filter(|entry| entry.kind == ipfs::FILE)?;
        if site::names_tag(&request, &entry.cid.to_string()) {
            return Some(HttpReply {
                status: 304,
                contentType: String::new(),
                body: Vec::new().into(),
                headers: vec![
                    HttpHeader::new("ETag", &format!("\"{}\"", entry.cid)),
                    HttpHeader::new("Cache-Control", "no-cache"),
                    HttpHeader::new("Content-Security-Policy", "sandbox; default-src 'none'"),
                    HttpHeader::new("X-Content-Type-Options", "nosniff"),
                ],
            });
        }
        Some(file_reply(
            &request,
            &entry.cid,
            inside.last().copied().unwrap_or(""),
            true,
            false,
            entry.encoding,
        ))
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        None.or_else(|| serve_files(&request))
            .or_else(|| serve_pql(&request, &crate::apps::Apps))
            .or_else(|| serve_graphql(&request, Query))
            .or_else(|| serve_graphiql(&request))
            // The page and the client plugin: this app's own site.
            .or_else(|| own_site(&request))
    }
}
