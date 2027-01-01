//! The file store's client plugin: `ipfs`'s `/client/client-plugin.wasm`.
//! `api` (the interface crate) says what it does; this is how.
//!
//! What it holds: the open folder's entries (a transient table, read
//! from the node and read again when the account's files change, and
//! for a folder of its website when what is published for it does), the
//! uploads (persistent rows, with each file's chunk hashes, so that an
//! upload outlives the plugin), and the downloads that are open (in
//! memory). It never holds a file that is stored as it is: at most one
//! batch of chunks (2 MiB) on its way into a transaction, or one chunk on
//! its way to a view.
//!
//! A FILE THAT IS STORED COMPRESSED (gofractally/psibase#2430) is
//! compressed here, with Brotli, in the same pass that hashes it; the
//! compressed bytes are what is chunked, hashed, estimated, sent and
//! named, and the plugin HOLDS them (in memory) until they are stored:
//! nobody else has them. That is bounded: a file of more than
//! `COMPRESS_MOST` is stored as it is, and so is one that would take the
//! compressed bytes held past `HELD_MOST`.

pub use ipfs_client_api as api;

pub mod apps;
pub mod hosts;
mod local;
mod node;

use api::{events, state, ApiHandler, Cost, Download, Entry, Opened, TreeFile, Upload, Wanted};
use ipfs_core::{self as core, Cid, Digest, CHUNK, MAX_CHUNKS_PER_ACTION};
use psibase::AccountNumber;
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, method, table, Connection, Error, MethodNumber, Notify,
    Page, Remote, Result, Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// The most bytes one `upload_hash` takes.
pub const MAX_PIECE: usize = 4 << 20;
/// How many chunks ahead of the first one not known to be stored the
/// store is asked about at a time.
const WINDOW: usize = 64;
/// The most `mkNode` actions in one transaction: 3 nodes are at most
/// 3,072 children (98 KiB of hashes) for the store to look up.
const NODES_PER_TRANSACTION: usize = 3;
/// The most `putFolder` actions in one transaction of a `publish`, and
/// the most bytes of names and ids they carry together (a quarter of a block).
const FOLDERS_PER_TRANSACTION: usize = 16;
const FOLDER_BYTES_PER_TRANSACTION: usize = 1 << 20;
/// The most files one `publish` takes.
pub const MAX_PUBLISH: usize = 65_536;
/// A larger file is stored as it is: compressing it would hold its
/// compressed bytes here.
pub const COMPRESS_MOST: u64 = 64 << 20;
/// The most compressed bytes held for uploads that are not stored yet; a
/// file that would take them past this is stored as it is.
pub const HELD_MOST: usize = 256 << 20;
/// The most bytes one stored chunk of a compressed file may decompress to
/// here (`download_chunk`).
pub const DECODED_MOST: usize = 256 << 20;
/// The quality the plugin compresses at: an upload a person waits for.
pub const QUALITY: u32 = core::compress::INTERACTIVE;

/// An entry of the open folder, keyed by its name.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct EntryRow {
    pub entry: Entry,
}
table!(EntryRow as "Entry", transient, String, |row| row.entry.name.clone());

/// An upload. Kept by the host: it is still there when the plugin starts again.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct UploadRow {
    pub upload: Upload,
    /// Every chunk before this one is known to be stored.
    pub next_chunk: u32,
}
table!(UploadRow as "Upload", persistent, String, |row| row.upload.id.clone());

/// An upload's chunks, in order: written once, when the file is hashed.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct UploadChunks {
    pub id: String,
    /// 32 bytes of hash for each chunk.
    pub hashes: Vec<u8>,
    /// The size of the last chunk (every other is 1,048,576 bytes).
    pub last: u32,
}
table!(UploadChunks, persistent, String, |row| row.id.clone());

impl UploadChunks {
    fn count(&self) -> usize {
        self.hashes.len() / 32
    }
    fn hash(&self, i: usize) -> Digest {
        self.hashes[32 * i..32 * i + 32].try_into().unwrap()
    }
    fn size(&self, i: usize) -> u32 {
        if i + 1 == self.count() {
            self.last
        } else {
            CHUNK as u32
        }
    }
    fn list(&self) -> Vec<(Digest, u32)> {
        (0..self.count())
            .map(|i| (self.hash(i), self.size(i)))
            .collect()
    }
}

/// A file being hashed: the chunk that is not full yet, and the hashes so
/// far; and, if it may be stored compressed, its Brotli stream so far.
#[derive(Default)]
struct Hashing {
    partial: Vec<u8>,
    hashes: Vec<u8>,
    compressor: Option<core::compress::Compressor>,
}

struct Open {
    chunks: Vec<(Digest, u32)>,
    /// A file stored compressed: what turns its chunks, in order, back
    /// into the file; and the chunk that is next.
    decoder: Option<core::compress::Decompressor>,
    next: u32,
}

#[derive(Default)]
struct State {
    opened: Opened,
    following: bool,
    hashing: BTreeMap<String, Hashing>,
    /// The compressed bytes of uploads that are stored compressed and are
    /// not stored yet.
    held: BTreeMap<String, Vec<u8>>,
    /// What `upload_next` last asked for of such an upload: (offset, length).
    wanted: BTreeMap<String, (u64, u32)>,
    downloads: BTreeMap<String, Open>,
    next_id: u64,
}

/// The chunk hashes of bytes that are all here.
fn chunks_of(id: &str, bytes: &[u8]) -> UploadChunks {
    let mut hashes = Vec::with_capacity(32 * bytes.len().div_ceil(CHUNK).max(1));
    let mut last = 0;
    for chunk in if bytes.is_empty() {
        vec![bytes]
    } else {
        bytes.chunks(CHUNK).collect()
    } {
        hashes.extend_from_slice(&core::sha256(chunk));
        last = chunk.len() as u32;
    }
    UploadChunks {
        id: id.to_string(),
        hashes,
        last,
    }
}

/// The name an upload's file is put under: its own, or with `.br` after
/// it if its stored bytes are compressed (the store's one rule).
fn stored_name(path: &str, encoding: &str) -> String {
    if encoding == "br" {
        format!("{path}{}", core::BR_ENDING)
    } else {
        path.to_string()
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// What a start of the plugin anew forgets: everything it holds in memory.
/// For the tests (the tables are the host's, and stay).
#[doc(hidden)]
pub fn __forget() {
    STATE.with(|s| *s.borrow_mut() = State::default());
}

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

fn own_view() -> Result<()> {
    if host::origin() != host::service() || !envelope::is_view(&host::sender()) {
        return Err(Error::new("this is for the Files app's own view"));
    }
    Ok(())
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(
            kind::NOT_SIGNED_IN,
            "sign in to change your files",
        ));
    }
    Ok(user)
}

fn account_of(account: &str) -> Result<String> {
    if account.is_empty() {
        return signed_in();
    }
    Ok(AccountNumber::from_exact(account)
        .map_err(|_| Error::new(format!("{account} is not an account")))?
        .to_string())
}

/// Whether `account` (a name, or the `#` text of a number) is the
/// signed-in account: BY NUMBER. The host signs the plugin in with the
/// NAME, and [`account_of`] gives a named account as the text of its
/// number, which for an account whose name does not fit the number (a
/// hashed one) is `#...` and never that name: the two texts are not
/// compared (`psibase_client_plugin::names`, gofractally/psibase#2718).
/// Nobody signed in: nothing is anybody's own.
fn is_users(account: &str) -> bool {
    let me = pcp::rt::user_number();
    me.value != 0 && pcp::AccountNumber::from_text(account) == Some(me)
}

/// A path as the service takes it: `/a/b`; the top folder is `/`.
fn clean(path: &str) -> Result<String> {
    let names = core::split_path(path).map_err(Error::new)?;
    Ok(format!("/{}", names.join("/")))
}

fn new_id(prefix: &str) -> String {
    let n = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.next_id += 1;
        s.next_id
    });
    format!("{prefix}-{}-{n}", pcp::now_ms())
}

// ---- the open folder ----

/// Reads the open folder again (as of `at_least` or later, if given) and
/// tells the views.
async fn reload(at_least: Option<u32>) -> Result<Opened> {
    let mut opened = STATE.with(|s| s.borrow().opened.clone());
    if opened.account.is_empty() {
        return Ok(opened);
    }
    let mut entries = Vec::new();
    let mut after = String::new();
    let mut found = false;
    // A folder holds at most `MAX_ENTRIES` entries (5,825, and so many
    // only with names of one byte): 30 pages of 200.
    for _ in 0..core::MAX_ENTRIES.div_ceil(200) {
        let page = node::folder(&opened.account, &opened.path, &after, at_least).await?;
        let Some(page) = page else { break };
        found = true;
        opened.id = page.id;
        opened.block = page.block;
        entries.extend(page.entries);
        if !page.more {
            break;
        }
        after = page.end;
    }
    // A folder of the account's website: what is kept at `/site` and what
    // the account's address shows, read with the folder every time it is.
    (opened.site_kept, opened.site_shown) = if opened.site && found {
        let site = node::site(&opened.account, at_least).await?;
        (site.kept, site.shown)
    } else {
        Default::default()
    };
    // Another folder was opened while this one was being read: its answer stands.
    let still = STATE.with(|s| {
        let s = s.borrow();
        s.opened.account == opened.account && s.opened.path == opened.path
    });
    if !still {
        return Ok(opened);
    }
    opened.found = found;
    pcp::table::clear_transient();
    let table = Table::<EntryRow>::new();
    for entry in entries {
        table.put(&EntryRow { entry }).await?;
    }
    STATE.with(|s| s.borrow_mut().opened = opened.clone());
    emit().folder_changed(opened.account.clone(), opened.path.clone());
    Ok(opened)
}

/// Whether an event, as a subscriber is sent it, says that what is shown
/// changed. It is an event of the file store about the signed-in user's
/// own account (the account: the first 8 bytes of its data,
/// little-endian), the open folder is one of theirs, and it is one of two:
///
/// - "this account's files changed" (`ipfs::UI_FILES_CHANGED`), whichever
///   of their folders is open;
/// - "an account's site changed" (`ipfs::UI_SITE_CHANGED`), while the open
///   folder is one of their website (`Opened.site`).
///
/// WHY THE SITE'S EVENT (gofractally/psibase#3447). A publish by entry, a
/// roll-back and a take-down that keeps the files change which folder the
/// account's address shows and no file: the store makes the site's event
/// where it takes up the account's entry (`followEntry`,
/// gofractally/psibase#3435), and no files event comes with it. Sent from
/// elsewhere (another device, the command line), such a change reaches
/// this page by that event alone. What the page says of the website is
/// `Opened.site_kept` against `Opened.site_shown`, and `reload` reads both
/// with the folder: one read brings it up to date. A folder that is not
/// the website's shows neither, and is not read for the site's event.
///
/// NOTHING ELSE IS A REASON TO READ (gofractally/psibase#2705). The site's
/// event is told to everybody, of every account's site: a read for one of
/// another account would be a read any account could make every open
/// Files app do. It costs nothing here, whichever folder is open; what is
/// said of another account's website is as of when its folder was opened.
fn concerns_open_folder(body: &[u8]) -> bool {
    let Some((service, index, data)) = event_wire::unpack_body(body) else {
        return false;
    };
    let number = |name: &str| AccountNumber::from_exact(name).ok().map(|a| a.value);
    let Some(account) = data
        .get(..8)
        .map(|bytes| u64::from_le_bytes(bytes.try_into().unwrap()))
    else {
        return false;
    };
    let (opened, site) = STATE.with(|s| {
        let s = s.borrow();
        (s.opened.account.clone(), s.opened.site)
    });
    let shown_changes = match index {
        ipfs::UI_FILES_CHANGED => true,
        ipfs::UI_SITE_CHANGED => site,
        _ => false,
    };
    Some(service) == number(&host::service())
        && shown_changes
        && Some(account) == number(&host::user())
        && Some(account) == number(&opened)
}

/// Hears the service's events (the signed-in user's files changed, or
/// what is published for them did, here or on another device) and reads
/// the open folder again for those that concern it
/// (`concerns_open_folder`): once for a block, however many.
async fn follow() -> Result<()> {
    loop {
        let mut updates = host::subscribe(node::HEAD_QUERY);
        while let Some(update) = updates.next().await {
            let Ok(update) = update else { break };
            if update.events.iter().any(|body| concerns_open_folder(body)) {
                let _ = reload(Some(update.block)).await;
            }
        }
        // The host holds the next subscription until the node can be asked.
        host::sleep(2_000).await?;
    }
}

/// A transaction's id as a view shows it: hex, and nothing where the host
/// states none.
fn id_text(applied: &host::Applied) -> String {
    applied.id.map(psio::to_hex_lower).unwrap_or_default()
}

/// One transaction of the service's actions; then the folder is read
/// again as of its block.
async fn act(actions: Vec<(MethodNumber, Vec<u8>)>) -> Result<String> {
    let mut transaction = host::transaction();
    for (method, data) in actions {
        transaction.add(method, data);
    }
    let applied = transaction.submit().await?;
    let _ = reload(applied.block.as_ref().map(|stamp| stamp.number)).await;
    Ok(id_text(&applied))
}

// ---- uploads ----

async fn upload_row(id: &str) -> Result<UploadRow> {
    Table::<UploadRow>::new()
        .get(&id.to_string())
        .await?
        .ok_or_else(|| Error::new("there is no such upload"))
}

async fn save(row: &UploadRow) -> Result<()> {
    Table::<UploadRow>::new().put(row).await?;
    emit().upload_changed(row.upload.id.clone());
    Ok(())
}

/// Writes down why a step failed, and gives the failure back.
async fn failed<T>(mut row: UploadRow, error: Error) -> Result<T> {
    row.upload.error = error.text().to_string();
    save(&row).await?;
    Err(error)
}

/// What this upload would store, in billed bytes (a row is billed as
/// `rows` says, the node's rule): `kept`, the chunks and nodes the store does not
/// have and the file's entry in its folder (the folders on its path are
/// made anew and the old ones removed: what is added is the entry); and
/// `held`, the uploader's holds on those chunks and nodes, which one
/// transaction writes and a later one removes.
struct NewBytes {
    kept: u64,
    held: u64,
}

async fn new_bytes(
    row: &UploadRow,
    chunks: &UploadChunks,
    rows: &core::cost::Rows,
) -> Result<NewBytes> {
    let list = chunks.list();
    let mut new = NewBytes {
        kept: core::cost::entry(row.upload.path.rsplit('/').next().unwrap_or("").len()),
        held: 0,
    };
    let mut seen = std::collections::BTreeSet::new();
    for group in list.chunks(node::MAX_HAVE) {
        let have = node::have(
            &group
                .iter()
                .map(|(hash, _)| Cid::raw(*hash))
                .collect::<Vec<_>>(),
            row.upload.tier,
        )
        .await?;
        for ((hash, size), have) in group.iter().zip(have) {
            if !have && seen.insert(*hash) {
                new.kept += if row.upload.tier == core::REPLICATED {
                    rows.chunk_row()
                } else {
                    rows.chunk_rows(*size as u64)
                };
                new.held += rows.hold_row();
            }
        }
    }
    let (_, nodes) = core::build_tree(&list);
    for group in nodes.chunks(node::MAX_HAVE) {
        let have = node::have(
            &group
                .iter()
                .map(|n| Cid::node(n.digest))
                .collect::<Vec<_>>(),
            core::OBJECTIVE,
        )
        .await?;
        for (spec, have) in group.iter().zip(have) {
            if !have {
                new.kept += rows.node_rows(spec.children.len());
                new.held += rows.hold_row();
            }
        }
    }
    Ok(new)
}

/// Every chunk is stored: makes the nodes the store lacks and puts the
/// file at its path (or, with no path, leaves it held for a `publish`).
async fn finish(mut row: UploadRow, chunks: &UploadChunks) -> Result<UploadRow> {
    let (root, nodes) = core::build_tree(&chunks.list());
    let mut missing = Vec::new();
    for group in nodes.chunks(node::MAX_HAVE) {
        let have = node::have(
            &group
                .iter()
                .map(|n| Cid::node(n.digest))
                .collect::<Vec<_>>(),
            core::OBJECTIVE,
        )
        .await?;
        missing.extend(
            group
                .iter()
                .zip(have)
                .filter(|(_, have)| !have)
                .map(|(spec, _)| spec.clone()),
        );
    }
    let mut groups: Vec<Vec<(MethodNumber, Vec<u8>)>> = missing
        .chunks(NODES_PER_TRANSACTION)
        .map(|group| {
            group
                .iter()
                .map(|spec| {
                    (
                        method!("mkNode"),
                        psio::to_pssz(&(spec.digest, spec.depth, spec.children.clone())),
                    )
                })
                .collect()
        })
        .collect();
    if !row.upload.path.is_empty() {
        let set = (
            method!("setPath"),
            psio::to_pssz(&(
                stored_name(&row.upload.path, &row.upload.encoding),
                root.to_string(),
            )),
        );
        match groups.last_mut() {
            Some(last) if last.len() < NODES_PER_TRANSACTION => last.push(set),
            _ => groups.push(vec![set]),
        }
    }
    for actions in groups {
        act(actions).await?;
    }
    row.upload.state = state::DONE.to_string();
    row.upload.stored = row.upload.stored_size;
    row.upload.error.clear();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.held.remove(&row.upload.id);
        s.wanted.remove(&row.upload.id);
    });
    Table::<UploadChunks>::new().erase(&row.upload.id).await?;
    save(&row).await?;
    Ok(row)
}

// ---- downloads ----

/// Opens a file by its handle: its chunk list is read and checked
/// against the handle before anything is handed out.
async fn open_download(
    cid: Cid,
    content_type: String,
    encoding: String,
) -> Result<Option<Download>> {
    let mut chunks: Vec<(Digest, u32)> = Vec::new();
    let mut page = 0;
    let size = loop {
        let Some(got) = node::chunks(&cid, page).await? else {
            return Ok(None);
        };
        chunks.extend(got.chunks);
        page += 1;
        if page >= got.pages {
            break got.size;
        }
    };
    // The list is the service's word; the handle is what was asked for.
    let sizes_fit = chunks
        .iter()
        .enumerate()
        .all(|(i, (_, n))| *n as usize <= CHUNK && (i + 1 == chunks.len() || *n as usize == CHUNK));
    if chunks.is_empty()
        || !sizes_fit
        || core::build_tree(&chunks).0 != cid
        || chunks.iter().map(|(_, n)| *n as u64).sum::<u64>() != size
    {
        return Err(Error::new("the store's list of this file's chunks does not match the file's handle: nothing was downloaded"));
    }
    let decoder = (encoding == "br").then(core::compress::Decompressor::new);
    let download = Download {
        id: new_id("download"),
        handle: cid.to_string(),
        size,
        chunks: chunks.len() as u32,
        content_type,
        encoding,
    };
    STATE.with(|s| {
        s.borrow_mut().downloads.insert(
            download.id.clone(),
            Open {
                chunks,
                decoder,
                next: 0,
            },
        )
    });
    Ok(Some(download))
}

struct Files;

impl ApiHandler for Files {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn open_folder(&self, account: String, path: String) -> Result<Opened> {
        own_view()?;
        let account = account_of(&account)?;
        let path = clean(&path)?;
        let mine = is_users(&account);
        let site = path == "/site" || path.starts_with("/site/");
        STATE.with(|s| {
            s.borrow_mut().opened = Opened {
                account,
                path,
                mine,
                site,
                ..Opened::default()
            }
        });
        if mine && !STATE.with(|s| std::mem::replace(&mut s.borrow_mut().following, true)) {
            pcp::spawn(follow());
        }
        reload(None).await
    }

    async fn folder(&self) -> Result<Opened> {
        own_view()?;
        Ok(STATE.with(|s| s.borrow().opened.clone()))
    }

    async fn entries(&self, page: Page) -> Result<Connection<Entry>> {
        own_view()?;
        Ok(Table::<EntryRow>::new()
            .range(page)
            .await?
            .map(|row| row.entry))
    }

    async fn make_folder(&self, path: String) -> Result<String> {
        own_view()?;
        signed_in()?;
        act(vec![(method!("mkdir"), psio::to_pssz(&(clean(&path)?,)))]).await
    }

    async fn move_to(&self, from: String, to: String) -> Result<String> {
        own_view()?;
        signed_in()?;
        let (from, to) = (clean(&from)?, clean(&to)?);
        let split = |path: &str| {
            path.rsplit_once('/')
                .map(|(folder, name)| {
                    (
                        format!("/{}", folder.trim_start_matches('/')),
                        name.to_string(),
                    )
                })
                .unwrap_or_default()
        };
        let ((from_folder, from_name), (to_folder, to_name)) = (split(&from), split(&to));
        act(vec![(
            method!("mv"),
            psio::to_pssz(&(from_folder, from_name, to_folder, to_name)),
        )])
        .await
    }

    async fn copy_to(&self, from: String, to: String) -> Result<String> {
        own_view()?;
        signed_in()?;
        act(vec![(
            method!("cp"),
            psio::to_pssz(&(clean(&from)?, clean(&to)?)),
        )])
        .await
    }

    async fn unpin(&self, path: String) -> Result<String> {
        own_view()?;
        signed_in()?;
        act(vec![(method!("unpin"), psio::to_pssz(&(clean(&path)?,)))]).await
    }

    async fn publish(&self, files: Vec<TreeFile>, path: String) -> Result<String> {
        own_view()?;
        signed_in()?;
        let path = clean(&path)?;
        if files.len() > MAX_PUBLISH {
            return Err(Error::new("at most 65536 files in one publish"));
        }
        // What an entry for each file says is the store's to say: asked
        // for, 1024 at a time. A file that is not stored: nothing is sent.
        let mut cids = Vec::with_capacity(files.len());
        for file in &files {
            cids.push(
                Cid::parse(&file.handle)
                    .ok_or_else(|| Error::new(format!("{}: not a content id", file.path)))?,
            );
        }
        let mut list = Vec::with_capacity(files.len());
        for (group, named) in cids
            .chunks(node::MAX_HAVE)
            .zip(files.chunks(node::MAX_HAVE))
        {
            for ((cid, file), stat) in group.iter().zip(named).zip(node::stat(group).await?) {
                if !stat.stored || stat.folder {
                    return Err(Error::new(format!(
                        "{} is not a stored file: upload it first",
                        file.path
                    )));
                }
                // (Given to the store by the name of the IPFS form: a compressed file's ends in `.br`.)
                list.push((stored_name(&file.path, &file.encoding), *cid, stat.tsize));
            }
        }
        // Every folder of the tree, built here; each one the store lacks
        // is sent once, after the folders it names.
        let folders = core::build_folders(&list, &[]).map_err(Error::new)?;
        let top = folders
            .last()
            .map(|folder| folder.cid)
            .ok_or_else(|| Error::new("nothing to publish"))?;
        let mut missing = Vec::new();
        for group in folders.chunks(node::MAX_HAVE) {
            let have = node::have(
                &group.iter().map(|folder| folder.cid).collect::<Vec<_>>(),
                core::OBJECTIVE,
            )
            .await?;
            missing.extend(
                group
                    .iter()
                    .zip(have)
                    .filter(|(_, have)| !have)
                    .map(|(folder, _)| folder),
            );
        }
        let mut groups: Vec<Vec<(MethodNumber, Vec<u8>)>> = vec![Vec::new()];
        let mut bytes = 0;
        for folder in missing {
            let entries: Vec<ipfs::EntryIn> = folder
                .entries
                .iter()
                .map(|entry| ipfs::EntryIn {
                    name: entry.link_name().into_owned(),
                    id: entry.cid.to_string(),
                })
                .collect();
            let size = core::folder_bytes(&folder.entries) + 24 * entries.len();
            if !groups.last().unwrap().is_empty()
                && (groups.last().unwrap().len() >= FOLDERS_PER_TRANSACTION
                    || bytes + size > FOLDER_BYTES_PER_TRANSACTION)
            {
                groups.push(Vec::new());
                bytes = 0;
            }
            bytes += size;
            groups
                .last_mut()
                .unwrap()
                .push((method!("putFolder"), psio::to_pssz(&(entries,))));
        }
        // The switch: the last action of the last transaction.
        groups
            .last_mut()
            .unwrap()
            .push((method!("setPath"), psio::to_pssz(&(path, top.to_string()))));
        let last = groups.len() - 1;
        let mut id = String::new();
        for (i, actions) in groups.into_iter().enumerate() {
            if i < last {
                let mut transaction = host::transaction();
                for (method, data) in actions {
                    transaction.add(method, data);
                }
                transaction.submit().await?;
            } else {
                id = act(actions).await?;
            }
        }
        Ok(id)
    }

    async fn publish_site(&self, folder: String) -> Result<String> {
        // WHO ASKS, before anything is read or opened.
        own_view()?;
        signed_in()?;
        let me = AccountNumber::new(pcp::rt::user_number().value);
        // WHAT IS PUBLISHED is the folder kept at `/site` now, as it is
        // read here: the id the view hands over is what the person was
        // shown, and is only held against it.
        let kept = node::site(&me.to_string(), None).await?.kept;
        let Some(cid) = Cid::parse(&kept) else {
            return Err(Error::new(
                "There is no folder at /site of your files to publish.",
            ));
        };
        if folder != kept {
            return Err(Error::new(
                "The folder at /site of your files changed since it was shown here. Look at it again, then publish it.",
            ));
        }
        // ONE TRANSACTION, OR NONE. The account's code entry names the
        // folder: that action is the Accounts app's to add, once the
        // person allowed this app to publish the account's pages. Then,
        // last, the file store follows the entry.
        let transaction = host::open_transaction().await?;
        // (Accounts may have to ask the person: no time of the plugin's.)
        let named =
            accounts_client_api::api::Proxy(Remote::new(accounts_client_api::SERVICE).timeout(0))
                .set_entry(me.to_string(), psibase::SITE_KIND, cid.digest.to_vec())
                .await;
        let ready = match named {
            Ok(_) => {
                transaction
                    .add(method!("followEntry"), psio::to_pssz(&(me,)))
                    .await
            }
            Err(error) => Err(error),
        };
        if let Err(error) = ready {
            // Not allowed, or not yet: nothing is sent, and the failure
            // is the caller's as it was said.
            let _ = transaction.drop().await;
            return Err(error);
        }
        let applied = transaction.submit().await?;
        // What the address shows is read again with the folder.
        let _ = reload(applied.block.as_ref().map(|stamp| stamp.number)).await;
        Ok(id_text(&applied))
    }

    async fn estimate_upload(&self, uploads: Vec<String>) -> Result<Cost> {
        own_view()?;
        let rows = node::rows();
        let (mut kept, mut held) = (0, 0);
        for id in uploads.iter().take(64) {
            let row = upload_row(id).await?;
            let Some(chunks) = Table::<UploadChunks>::new().get(id).await? else {
                return Err(Error::new(
                    "that file is not hashed yet (or is already stored)",
                ));
            };
            let new = new_bytes(&row, &chunks, &rows).await?;
            kept += new.kept;
            held += new.held;
        }
        // An estimate: the network settles each transaction at the price
        // of storage when it is applied, which others move meanwhile.
        let price = node::upload_price(kept, held).await?;
        Ok(Cost {
            bytes: kept,
            billed: price.billed,
            amount: price.cost,
            complete: true,
        })
    }

    async fn estimate_unpin(&self, path: String) -> Result<Option<Cost>> {
        own_view()?;
        let user = signed_in()?;
        node::unpin_estimate(&user, &clean(&path)?).await
    }

    async fn upload_begin(
        &self,
        path: String,
        size: u64,
        tier: u8,
        name: String,
    ) -> Result<String> {
        own_view()?;
        signed_in()?;
        // No path: the file is stored and held, to be named by a `publish`.
        let path = if path.is_empty() { path } else { clean(&path)? };
        if path == "/" {
            return Err(Error::new("a file needs a name"));
        }
        if tier != core::OBJECTIVE && tier != core::REPLICATED {
            return Err(Error::new("a file is kept objective (0) or replicated (1)"));
        }
        let id = new_id("upload");
        // Compressed while it is hashed, if it is of a kind that is (by
        // its name), is not for a contract to read (nothing on chain
        // decompresses), and is not too large to hold compressed.
        let named = if path.is_empty() {
            name.as_str()
        } else {
            path.as_str()
        };
        let compress = tier == core::REPLICATED
            && size > 0
            && size <= COMPRESS_MOST
            && core::compress::candidate(named);
        let compressor = compress.then(|| core::compress::Compressor::new(QUALITY));
        STATE.with(|s| {
            s.borrow_mut().hashing.insert(
                id.clone(),
                Hashing {
                    compressor,
                    ..Hashing::default()
                },
            )
        });
        save(&UploadRow {
            upload: Upload {
                id: id.clone(),
                path,
                size,
                tier,
                state: state::HASHING.to_string(),
                stored_size: size,
                ..Upload::default()
            },
            next_chunk: 0,
        })
        .await?;
        Ok(id)
    }

    async fn upload_hash(&self, id: String, bytes: Vec<u8>) -> Result<Upload> {
        own_view()?;
        let mut row = upload_row(&id).await?;
        if row.upload.state != state::HASHING
            || bytes.len() > MAX_PIECE
            || row.upload.hashed + bytes.len() as u64 > row.upload.size
        {
            return Err(Error::new(
                "these are not the next bytes of a file being hashed (a piece is at most 4 MiB)",
            ));
        }
        // The plugin started again since `upload_begin`: begin again.
        let done = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let held: usize = s.held.values().map(Vec::len).sum();
            let hashing = s.hashing.get_mut(&id)?;
            if let Some(compressor) = &mut hashing.compressor {
                compressor.write(&bytes);
                // It can no longer save 5%, or there is no room to hold it: stored as it is.
                if !core::compress::worth(row.upload.size, compressor.len() as u64)
                    || held + compressor.len() > HELD_MOST
                {
                    hashing.compressor = None;
                }
            }
            let mut rest = &bytes[..];
            while !rest.is_empty() {
                let take = (CHUNK - hashing.partial.len()).min(rest.len());
                hashing.partial.extend_from_slice(&rest[..take]);
                rest = &rest[take..];
                if hashing.partial.len() == CHUNK {
                    hashing
                        .hashes
                        .extend_from_slice(&core::sha256(&hashing.partial));
                    hashing.partial.clear();
                }
            }
            row.upload.hashed += bytes.len() as u64;
            if row.upload.hashed < row.upload.size {
                return Some(None);
            }
            let mut hashing = s.hashing.remove(&id)?;
            let mut last = CHUNK as u32;
            // The last chunk, if it is not a full one; an empty file is one empty chunk.
            if !hashing.partial.is_empty() || hashing.hashes.is_empty() {
                last = hashing.partial.len() as u32;
                hashing
                    .hashes
                    .extend_from_slice(&core::sha256(&hashing.partial));
            }
            // Stored compressed, if that saves 5%: then the chunks are
            // those of the compressed bytes, which are held here until
            // they are stored.
            if let Some(stored) = hashing
                .compressor
                .take()
                .map(|compressor| compressor.finish())
            {
                if core::compress::worth(row.upload.size, stored.len() as u64)
                    && held + stored.len() <= HELD_MOST
                {
                    let chunks = chunks_of(&id, &stored);
                    row.upload.encoding = "br".to_string();
                    row.upload.stored_size = stored.len() as u64;
                    s.held.insert(id.clone(), stored);
                    return Some(Some(chunks));
                }
            }
            Some(Some(UploadChunks {
                id: id.clone(),
                hashes: hashing.hashes,
                last,
            }))
        });
        let Some(done) = done else {
            return Err(Error::new(
                "this upload was begun before the app started again: begin it again",
            ));
        };
        if let Some(chunks) = done {
            row.upload.handle = core::build_tree(&chunks.list()).0.to_string();
            row.upload.state = state::READY.to_string();
            Table::<UploadChunks>::new().put(&chunks).await?;
        }
        save(&row).await?;
        Ok(row.upload)
    }

    async fn upload_next(&self, id: String) -> Result<Wanted> {
        own_view()?;
        signed_in()?;
        let mut row = upload_row(&id).await?;
        if row.upload.state == state::DONE {
            return Ok(Wanted {
                done: true,
                ..Wanted::default()
            });
        }
        let Some(chunks) = Table::<UploadChunks>::new().get(&id).await? else {
            return Err(Error::new("that file is not hashed yet"));
        };
        row.upload.state = state::SENDING.to_string();
        row.upload.error.clear();
        let count = chunks.count();
        // Past every chunk the store has, to the first it lacks.
        let mut first_missing = None;
        while (row.next_chunk as usize) < count && first_missing.is_none() {
            let from = row.next_chunk as usize;
            let to = (from + WINDOW).min(count);
            let have = match node::have(
                &(from..to)
                    .map(|i| Cid::raw(chunks.hash(i)))
                    .collect::<Vec<_>>(),
                row.upload.tier,
            )
            .await
            {
                Ok(have) => have,
                Err(error) => return failed(row, error).await,
            };
            match have.iter().position(|have| !have) {
                Some(at) => {
                    row.next_chunk = (from + at) as u32;
                    let run = have[at..]
                        .iter()
                        .take(MAX_CHUNKS_PER_ACTION)
                        .take_while(|have| !**have)
                        .count();
                    first_missing = Some(run);
                }
                None => row.next_chunk = to as u32,
            }
        }
        row.upload.stored = (row.next_chunk as u64 * CHUNK as u64).min(row.upload.stored_size);
        match first_missing {
            Some(run) => {
                let held = row.upload.encoding == "br";
                if held && !STATE.with(|s| s.borrow().held.contains_key(&id)) {
                    return failed(row, Error::new("this file was compressed before the app started again, and its compressed bytes were not kept: cancel this upload and choose the file again")).await;
                }
                save(&row).await?;
                let first = row.next_chunk as usize;
                let length: u32 = (first..first + run).map(|i| chunks.size(i)).sum();
                let offset = first as u64 * CHUNK as u64;
                if held {
                    STATE.with(|s| s.borrow_mut().wanted.insert(id.clone(), (offset, length)));
                }
                Ok(Wanted {
                    done: false,
                    offset,
                    length,
                    held,
                })
            }
            None => match finish(row.clone(), &chunks).await {
                Ok(_) => Ok(Wanted {
                    done: true,
                    ..Wanted::default()
                }),
                Err(error) => failed(row, error).await,
            },
        }
    }

    async fn upload_send(&self, id: String, offset: u64, bytes: Vec<u8>) -> Result<Upload> {
        own_view()?;
        signed_in()?;
        let mut row = upload_row(&id).await?;
        // A file stored compressed: the bytes asked for are the plugin's own.
        let bytes = if row.upload.encoding == "br" {
            let held = STATE.with(|s| {
                let s = s.borrow();
                let (at, length) = s.wanted.get(&id).copied().filter(|(at, _)| *at == offset)?;
                s.held
                    .get(&id)?
                    .get(at as usize..at as usize + length as usize)
                    .map(<[u8]>::to_vec)
            });
            match held {
                Some(held) if bytes.is_empty() => held,
                _ => return Err(Error::new("these are not bytes the upload asked for (this file is stored compressed: the app sends the bytes it holds)")),
            }
        } else {
            bytes
        };
        let Some(chunks) = Table::<UploadChunks>::new().get(&id).await? else {
            return Err(Error::new("that file is not hashed yet"));
        };
        let first = (offset / CHUNK as u64) as usize;
        if offset % CHUNK as u64 != 0
            || first >= chunks.count()
            || bytes.len() > MAX_CHUNKS_PER_ACTION * CHUNK
        {
            return Err(Error::new("these are not bytes the upload asked for"));
        }
        // Each chunk is checked against the hash the file was given when
        // it was hashed: another file's bytes are not sent under this one's name.
        let mut put = Vec::new();
        let mut rest = &bytes[..];
        let mut at = first;
        while at < chunks.count() && (!rest.is_empty() || (chunks.size(at) == 0 && put.is_empty()))
        {
            let size = chunks.size(at) as usize;
            if rest.len() < size || core::sha256(&rest[..size]) != chunks.hash(at) {
                return Err(Error::new("these bytes are not the file that was hashed: the file changed, or the wrong part was given"));
            }
            put.push(ipfs::ChunkIn {
                hash: chunks.hash(at).into(),
                data: rest[..size].to_vec(),
            });
            rest = &rest[size..];
            at += 1;
        }
        if !rest.is_empty() || put.is_empty() {
            return Err(Error::new("these are not bytes the upload asked for"));
        }
        drop(bytes);
        let mut transaction = host::transaction();
        transaction.add(method!("putChunks"), psio::to_pssz(&(put, row.upload.tier)));
        if let Err(error) = transaction.submit().await {
            return failed(row, error).await;
        }
        if row.next_chunk as usize == first {
            row.next_chunk = at as u32;
        }
        row.upload.stored = (row.next_chunk as u64 * CHUNK as u64).min(row.upload.stored_size);
        row.upload.error.clear();
        save(&row).await?;
        Ok(row.upload)
    }

    async fn upload_cancel(&self, id: String) -> Result<()> {
        own_view()?;
        let row = upload_row(&id).await?;
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.hashing.remove(&id);
            s.held.remove(&id);
            s.wanted.remove(&id);
        });
        // What this upload stored and no file names is let go of: the
        // chunks, 256 a transaction. (A finished upload holds nothing.)
        if let Some(chunks) = Table::<UploadChunks>::new().get(&id).await? {
            if row.upload.state == state::SENDING {
                let stored: Vec<String> = (0..(row.next_chunk as usize).min(chunks.count()))
                    .map(|i| Cid::raw(chunks.hash(i)).to_string())
                    .collect();
                for group in stored.chunks(ipfs::MAX_UNHOLD) {
                    let mut transaction = host::transaction();
                    transaction.add(method!("unhold"), psio::to_pssz(&(group.to_vec(),)));
                    transaction.submit().await?;
                }
            }
            Table::<UploadChunks>::new().erase(&id).await?;
        }
        Table::<UploadRow>::new().erase(&id).await?;
        emit().upload_changed(id);
        Ok(())
    }

    async fn upload(&self, id: String) -> Result<Option<Upload>> {
        own_view()?;
        Ok(Table::<UploadRow>::new()
            .get(&id)
            .await?
            .map(|row| row.upload))
    }

    async fn uploads(&self, page: Page) -> Result<Connection<Upload>> {
        own_view()?;
        Ok(Table::<UploadRow>::new()
            .range(page)
            .await?
            .map(|row| row.upload))
    }

    async fn download_open(&self, account: String, path: String) -> Result<Option<Download>> {
        own_view()?;
        let account = account_of(&account)?;
        let Some(found) = node::resolve(&account, &clean(&path)?).await? else {
            return Ok(None);
        };
        let Some(cid) = Cid::parse(&found.handle) else {
            return Ok(None);
        };
        open_download(cid, found.content_type, found.encoding).await
    }

    async fn download_open_id(&self, handle: String) -> Result<Option<Download>> {
        own_view()?;
        let Some(cid) = Cid::parse(&handle) else {
            return Err(Error::new("that is not a content id"));
        };
        // By its id a file is its stored bytes, whatever they are.
        open_download(cid, String::new(), String::new()).await
    }

    async fn download_chunk(&self, id: String, index: u32) -> Result<Vec<u8>> {
        own_view()?;
        let Some((hash, size)) = STATE.with(|s| {
            s.borrow()
                .downloads
                .get(&id)
                .and_then(|open| open.chunks.get(index as usize).copied())
        }) else {
            return Err(Error::new("there is no such chunk of an open download"));
        };
        let bytes = node::chunk(&Cid::raw(hash)).await?;
        if bytes.len() != size as usize || core::sha256(&bytes) != hash {
            return Err(Error::new(
                "a chunk the store sent is not the chunk of this file: nothing of it was handed on",
            ));
        }
        // A file stored compressed: the file's own bytes, which the
        // chunks yield in order.
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let Some(open) = s.downloads.get_mut(&id) else { return Err(Error::new("there is no such chunk of an open download")) };
            if open.decoder.is_none() {
                return Ok(bytes);
            }
            if index != open.next {
                return Err(Error::new("this file is stored compressed: its chunks are asked for in order"));
            }
            open.next += 1;
            // (Fed in pieces, so that a stream made to swell is stopped before it fills the memory.)
            let mut out = Vec::new();
            for piece in bytes.chunks(1 << 16) {
                out.extend_from_slice(&open.decoder.as_mut().unwrap().write(piece).map_err(Error::new)?);
                if out.len() > DECODED_MOST {
                    return Err(Error::new("one part of this file decompresses to more than this app hands out at once (256 MB): fetch the file at its address"));
                }
            }
            if open.next as usize == open.chunks.len() {
                out.extend_from_slice(&open.decoder.take().unwrap().finish().map_err(Error::new)?);
            }
            Ok(out)
        })
    }

    async fn download_close(&self, id: String) -> Result<()> {
        own_view()?;
        STATE.with(|s| s.borrow_mut().downloads.remove(&id));
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag, api::local::api::Tag, api::local::events::api::Tag, api::apps::api::Tag, api::apps::events::api::Tag, api::hosts::api::Tag],
    tables: [EntryRow, UploadRow, UploadChunks, apps::GrantAsked, apps::GrantDeclined, xfiles_client::RootSeen],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        match api::api_dispatch(&Files, &m.method, &m.body).await {
            // The files of the device, through the host; the commands.
            Err(error) if error.is_unknown_method() => match api::local::api_dispatch(&local::Local, &m.method, &m.body).await {
                // An app's folder: what another app's plugin asks, and the Apps list.
                Err(error) if error.is_unknown_method() => match api::apps::api_dispatch(&apps::Apps, &m.method, &m.body).await {
                    // Files at a host: the Files app's own page only.
                    Err(error) if error.is_unknown_method() => api::hosts::api_dispatch(&hosts::Hosts, &m.method, &m.body).await,
                    answer => answer,
                },
                answer => answer,
            },
            answer => answer,
        }
    },
}
