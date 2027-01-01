//! What the actions do. Every loop here is bounded by a stated limit: the
//! chunks of one action, the links of one node, the names of one path,
//! the entries of one folder (`core::MAX_FOLDER_BYTES`), the steps of one
//! release.

use crate::core::{self, Cid, Entry, Link, CHUNK, DAG_PB, MAX_CHUNKS_PER_ACTION, MAX_LINKS, RAW};
use crate::tables::*;
use crate::{
    op, ChunkIn, EntryIn, Wrapper, FILE, FOLDER, INLINE_STEPS, MAX_UNHOLD, WORK_CHUNK, WORK_FOLDER,
    WORK_NODE,
};
use psibase::{
    abort_message, AccountNumber, Checksum256, DbId, KvHandle, KvMode, ServiceWrapper, Table,
};
use std::collections::BTreeMap;

fn fail(message: &str) -> ! {
    abort_message(message)
}

fn require(condition: bool, message: &str) {
    if !condition {
        fail(message);
    }
}

const BEING_RELEASED: &str = "that is being released: call collect, then try again";

// ---- content: rows written once ----

// The table of chunks here is the one the store's format names
// (`core::stored_chunk`, which a node reads the store's rows by), and the
// two databases the format names by number are the chain's.
const _: () = assert!(<ChunkTable as Table<Chunk>>::TABLE_INDEX == core::stored_chunk::TABLE);
const _: () = assert!(
    core::stored_chunk::SERVICE_DB == DbId::Service as u32
        && core::stored_chunk::WRITE_ONLY_DB == DbId::WriteOnly as u32
);
// The row of that table and the format's row have the same members, by
// name and type: a member added to one, taken from one or changed in one
// does not compile. (Their order, and so the bytes, is held by the tests
// of `tests/format_row.rs`, which need no chain.)
const _: fn(Chunk) -> core::stored_chunk::Row =
    |Chunk {
         hash,
         size,
         refs,
         tier,
     }| core::stored_chunk::Row {
        hash: hash.into(),
        size,
        refs,
        tier,
    };
const _: fn(core::stored_chunk::Row) -> Chunk =
    |core::stored_chunk::Row {
         hash,
         size,
         refs,
         tier,
     }| Chunk {
        hash: hash.into(),
        size,
        refs,
        tier,
    };

/// The rows of the chunks' bytes, in the database of a tier.
pub fn chunk_data(service: AccountNumber, tier: u8, mode: KvMode) -> KvHandle {
    KvHandle::new(
        chunk_db(tier),
        &core::stored_chunk::data_prefix(service.value),
        mode,
    )
}

/// The database a tier's chunk bytes are in: the one the store's format
/// names for the tier (`core::stored_chunk::data_db`, which a node asks
/// too), as the chain's own name for it.
pub fn chunk_db(tier: u8) -> DbId {
    if core::stored_chunk::data_db(tier) == core::stored_chunk::WRITE_ONLY_DB {
        DbId::WriteOnly
    } else {
        DbId::Service
    }
}

/// The WHOLE key of the row of a chunk's bytes, as the database has it
/// (what the handle of `chunk_data` and the hash passed with it come to):
/// 42 bytes, the same in either tier's database (FORMAT.md, "Where a
/// chunk's bytes are kept"):
///
/// - 8: the account `service` (`ipfs`), big-endian;
/// - 2: `CHUNK_DATA` (100), big-endian;
/// - 32: the sha-256 of the chunk's bytes.
pub fn chunk_data_key(service: AccountNumber, hash: &Checksum256) -> Vec<u8> {
    core::stored_chunk::data_key(service.value, hash)
}

/// Where a stored chunk's bytes are: the database of its tier and the
/// whole key of the row in it, with the chunk's size. The row's value is
/// the chunk's bytes and nothing else, so a reply can be made of such rows
/// as they are (`psibase::HttpRows`). None: the chunk is not stored, or
/// nothing holds it.
pub fn chunk_row(service: AccountNumber, hash: &Checksum256) -> Option<(DbId, Vec<u8>, u32)> {
    let chunk = ChunkTable::with_service(service)
        .get_index_pk()
        .get(hash)
        .filter(|chunk| chunk.refs > 0)?;
    Some((
        chunk_db(chunk.tier),
        chunk_data_key(service, hash),
        chunk.size,
    ))
}

/// The rows of content under `(service, table)`: `NODE_LINKS`, `FOLDER_DATA`.
fn content(service: AccountNumber, table: u16, mode: KvMode) -> KvHandle {
    KvHandle::new(DbId::Service, &psio::to_key(&(service, table)), mode)
}

/// A stored node's links: its children's hashes in order.
pub fn node_links(service: AccountNumber, hash: &Checksum256) -> Option<Vec<Checksum256>> {
    let bytes = psibase::kv_get_bytes(&content(service, NODE_LINKS, KvMode::Read), &hash[..])?;
    psio::from_pssz(&bytes).ok()
}

/// A stored folder's entries, as they are stored (`core::folder_view`).
pub fn folder_bytes(service: AccountNumber, hash: &Checksum256) -> Option<Vec<u8>> {
    psibase::kv_get_bytes(&content(service, FOLDER_DATA, KvMode::Read), &hash[..])
}

/// The id of an account's top folder.
pub fn root_of(service: AccountNumber, account: AccountNumber) -> Option<Checksum256> {
    RootTable::with_service(service)
        .get_index_pk()
        .get(&account)
        .map(|root| root.folder)
}

/// The entry `name` of a stored folder: one read, and a binary search
/// over the row as it is stored.
pub fn entry_in(service: AccountNumber, folder: &Checksum256, name: &str) -> Option<Entry> {
    let bytes = folder_bytes(service, folder)?;
    let view = core::folder_view(&bytes);
    core::find(&view, name).map(|at| core::entry_at(&view, at))
}

fn settings() -> Settings {
    SettingsTable::read()
        .get_index_pk()
        .get(&())
        .unwrap_or(Settings { next_work: 1 })
}

// ---- events ----

fn changed(account: AccountNumber, op: u8, path: &str, to: &str, handle: &str) {
    let root = root_of(Wrapper::SERVICE, account)
        .map(|hash| Cid::node(hash.into()).to_string())
        .unwrap_or_default();
    Wrapper::emit().history().fileLog(
        account,
        op,
        path.to_string(),
        to.to_string(),
        handle.to_string(),
        root,
    );
    let packed = event_wire::pack(
        &event_wire::Audience::of(&[account.value]),
        crate::UI_FILES_CHANGED,
        &account.value.to_le_bytes(),
    );
    #[cfg(target_family = "wasm")]
    unsafe {
        psibase::native_raw::emitEvent(
            event_wire::Kind::Ui as u32,
            packed.as_ptr(),
            packed.len() as u32,
        )
    }
    #[cfg(not(target_family = "wasm"))]
    let _ = packed;
}

/// What the store holds as the account's published pages is another
/// folder than it was (`now`; none: it holds none any more): the merkle
/// event (`crate::SiteSet`), and the UI event. Called from the one place
/// the row `Published` is written or erased (`follow_entry`), once for a
/// change: so no folder is served that was not told. What is served can
/// still change with no site event: a change of the account's entry
/// with no follow takes its address to "nothing is published", until the
/// store follows or the entry names the held folder again
/// (gofractally/psibase#3446).
/// A change of a path of an account's files is no change of its site,
/// `/site` or any other (gofractally/psibase#3435): a path is where a
/// folder is kept.
///
/// THE UI EVENT GOES TO EVERYBODY, whoever's site it is
/// (gofractally/psibase#2705), so that the host in anybody's browser hears
/// that the client plugin it runs may be stale:
///
/// - It says nothing that is not answered to whoever asks already. Its
///   data is the account and the id of the folder now published, and the
///   query service answers exactly that for any account, with no look at
///   the account's `http.setPublic`: its query `siteShown` (the folder an
///   account's address is served from: `query-service/src/apps.rs`),
///   `/ipfs/<id>` (what an id names) and `POST /plugin-ids` (the id of a
///   named `.wasm` of what an account has published: `plugin_ids` in
///   `query-service/src/lib.rs`).
/// - The two events made for the same purpose are public for every
///   account: `sites`' `SiteFileChanged` and `setcode`'s `CodeChanged`.
/// - There is no audience "everyone who runs this app", and an app's new
///   plugin must reach every person who has the app open.
///
/// The event of an account's FILES (`UI_FILES_CHANGED`, above) is not
/// this one and stays the account's alone.
fn site_changed(account: AccountNumber, now: Option<Checksum256>) {
    let folder = now.unwrap_or_default();
    // The `events` service holds the tree of the block's merkle events
    // from its init or its first block on. Before that an emit fails, and
    // none is made. (A boot publishes its sites after every package's
    // postinstall, the `init` of `events` among them: they are proven as
    // any other, `tests/site_changed.rs`.)
    if psibase::services::events::Wrapper::call().merkleOpen() {
        emit_site(account, folder);
    }
    let mut data = account.value.to_le_bytes().to_vec();
    data.extend_from_slice(&folder[..]);
    let packed = event_wire::pack(&event_wire::Audience::Public, crate::UI_SITE_CHANGED, &data);
    #[cfg(target_family = "wasm")]
    unsafe {
        psibase::native_raw::emitEvent(
            event_wire::Kind::Ui as u32,
            packed.as_ptr(),
            packed.len() as u32,
        )
    }
    #[cfg(not(target_family = "wasm"))]
    let _ = packed;
}

fn emit_site(account: AccountNumber, folder: Checksum256) {
    psibase::services::merkle::Wrapper::call().emit(
        0,
        account.value.to_le_bytes().to_vec(),
        crate::SiteSet { account, folder }.packed(),
        crate::SITE_PROOF_DAYS,
    );
}

// ---- what is stored, and who holds it ----

fn hold_key(account: AccountNumber, cid: &Cid) -> (AccountNumber, u8, Checksum256) {
    (account, cid.codec, cid.digest.into())
}

/// Takes the account's hold off, if it has one. Whether it had.
fn take_hold(account: AccountNumber, cid: &Cid) -> bool {
    let holds = HoldTable::new();
    let key = hold_key(account, cid);
    if holds.get_index_pk().get(&key).is_none() {
        return false;
    }
    holds.erase(&key);
    true
}

fn has_hold(account: AccountNumber, cid: &Cid) -> bool {
    HoldTable::read()
        .get_index_pk()
        .get(&hold_key(account, cid))
        .is_some()
}

/// A stored chunk, node or folder, as something that names it sees it.
struct Block {
    /// A folder; else a chunk or a node of a file.
    folder: bool,
    /// The file bytes under it (a folder: 0).
    size: u64,
    /// The bytes of every block under it, itself included.
    tsize: u64,
    /// A chunk or node after which another may follow under one parent.
    full: bool,
    children: usize,
    /// 0: a chunk.
    depth: u8,
}

fn of_chunk(chunk: &Chunk) -> Block {
    Block {
        folder: false,
        size: chunk.size as u64,
        tsize: chunk.size as u64,
        full: chunk.size as usize == CHUNK,
        children: 0,
        depth: 0,
    }
}
fn of_node(node: &Node) -> Block {
    Block {
        folder: false,
        size: node.size,
        tsize: node.tsize,
        full: node.full,
        children: node.children as usize,
        depth: node.depth,
    }
}
fn of_folder(folder: &Folder) -> Block {
    Block {
        folder: true,
        size: 0,
        tsize: folder.tsize,
        full: false,
        children: folder.entries as usize,
        depth: 0,
    }
}

/// One more holder (`by` 1) of a stored chunk, node or folder, or none
/// (`by` 0: only looked at). None: it is not stored. A node or folder
/// whose release has begun is refused: it has let go of children.
fn stored(cid: &Cid, by: u32) -> Option<Block> {
    if cid.is_raw() {
        let chunks = ChunkTable::new();
        let mut chunk = chunks.get_index_pk().get(&cid.digest.into())?;
        // A chunk nothing holds still has its bytes until it is released:
        // it is taken back.
        if by > 0 {
            chunk.refs += by;
            chunks.put(&chunk).unwrap();
        }
        return Some(of_chunk(&chunk));
    }
    let nodes = NodeTable::new();
    if let Some(mut node) = nodes.get_index_pk().get(&cid.digest.into()) {
        require(!node.releasing, BEING_RELEASED);
        if by > 0 {
            node.refs += by;
            nodes.put(&node).unwrap();
        }
        return Some(of_node(&node));
    }
    let folders = FolderTable::new();
    let mut folder = folders.get_index_pk().get(&cid.digest.into())?;
    require(!folder.releasing, BEING_RELEASED);
    if by > 0 {
        folder.refs += by;
        folders.put(&folder).unwrap();
    }
    Some(of_folder(&folder))
}

fn add_ref(cid: &Cid) -> Option<Block> {
    stored(cid, 1)
}

fn peek(cid: &Cid) -> Option<Block> {
    stored(cid, 0)
}

fn push_work(kind: u8, hash: Checksum256) {
    let table = SettingsTable::new();
    let mut s = settings();
    WorkTable::new()
        .put(&Work {
            seq: s.next_work,
            kind,
            hash,
            at: 0,
        })
        .unwrap();
    s.next_work += 1;
    table.put(&s).unwrap();
}

/// One holder fewer. At none, it waits to be released.
fn drop_ref(cid: &Cid) {
    if cid.is_raw() {
        let chunks = ChunkTable::new();
        let Some(mut chunk) = chunks.get_index_pk().get(&cid.digest.into()) else {
            return;
        };
        chunk.refs = chunk.refs.saturating_sub(1);
        chunks.put(&chunk).unwrap();
        if chunk.refs == 0 {
            push_work(WORK_CHUNK, cid.digest.into());
        }
        return;
    }
    let nodes = NodeTable::new();
    if let Some(mut node) = nodes.get_index_pk().get(&cid.digest.into()) {
        node.refs = node.refs.saturating_sub(1);
        nodes.put(&node).unwrap();
        if node.refs == 0 {
            push_work(WORK_NODE, cid.digest.into());
        }
        return;
    }
    let folders = FolderTable::new();
    let Some(mut folder) = folders.get_index_pk().get(&cid.digest.into()) else {
        return;
    };
    folder.refs = folder.refs.saturating_sub(1);
    folders.put(&folder).unwrap();
    if folder.refs == 0 {
        push_work(WORK_FOLDER, cid.digest.into());
    }
}

fn require_tier(tier: u8) {
    require(
        tier == core::OBJECTIVE || tier == core::REPLICATED,
        "a tier is 0 (objective) or 1 (replicated)",
    );
}

/// The rows of a tier's chunk bytes, open to be written. The write-only
/// database is written without being read: `Write`.
fn chunk_data_to_write(tier: u8) -> KvHandle {
    chunk_data(
        Wrapper::SERVICE,
        tier,
        if tier == core::REPLICATED {
            KvMode::Write
        } else {
            KvMode::ReadWrite
        },
    )
}

/// Stores the chunk `bytes`, whose sha-256 IS `hash` (the caller checked
/// it, or computed it), in `tier`, held by `sender`. A chunk the store
/// has is not stored again.
fn keep_chunk(sender: AccountNumber, hash: Checksum256, bytes: &[u8], tier: u8, data: &KvHandle) {
    let table = ChunkTable::new();
    let cid = Cid::raw(hash.into());
    let held = has_hold(sender, &cid);
    match table.get_index_pk().get(&hash) {
        Some(mut row) => {
            // Replicated, and wanted where a transaction can read it:
            // the bytes given (they have the hash) are written there,
            // and the write-only row is let go of.
            let upgrade = row.tier == core::REPLICATED && tier == core::OBJECTIVE;
            if upgrade {
                psibase::kv_put_bytes(data, &hash[..], bytes);
                psibase::kv_remove_bytes(
                    &chunk_data(Wrapper::SERVICE, core::REPLICATED, KvMode::Write),
                    &hash[..],
                );
                row.tier = core::OBJECTIVE;
            }
            if !held {
                row.refs += 1;
            }
            if upgrade || !held {
                table.put(&row).unwrap();
            }
        }
        None => {
            psibase::kv_put_bytes(data, &hash[..], bytes);
            table
                .put(&Chunk {
                    hash,
                    size: bytes.len() as u32,
                    refs: 1,
                    tier,
                })
                .unwrap();
        }
    }
    if !held {
        HoldTable::new()
            .put(&Hold {
                account: sender,
                codec: RAW,
                hash,
            })
            .unwrap();
    }
}

pub fn put_chunks(sender: AccountNumber, chunks: Vec<ChunkIn>, tier: u8) {
    require(
        !chunks.is_empty() && chunks.len() <= MAX_CHUNKS_PER_ACTION,
        "1 or 2 chunks in one action",
    );
    require_tier(tier);
    let data = chunk_data_to_write(tier);
    for chunk in chunks {
        if let Some(fault) = core::stored_chunk::fault(&chunk.hash, &chunk.data) {
            fail(fault);
        }
        keep_chunk(sender, chunk.hash, &chunk.data, tier, &data);
    }
}

/// `put`: the bytes as one chunk (its hash is computed here, once), then
/// `set_path` of that chunk's id. The id.
pub fn put(sender: AccountNumber, path: &str, bytes: &[u8], tier: u8) -> String {
    // The format's one rule for how long a chunk may be, in its words,
    // before anything is hashed.
    if let Some(fault) = core::stored_chunk::length_fault(bytes) {
        fail(fault);
    }
    require_tier(tier);
    let hash = core::sha256(bytes);
    keep_chunk(sender, hash.into(), bytes, tier, &chunk_data_to_write(tier));
    let id = Cid::raw(hash).to_string();
    set_path(sender, path, &id);
    id
}

/// The most content ids one `stat` takes.
pub const MAX_STAT: usize = 64;

/// What is stored whole under a content id, from the small rows alone (no
/// content is read: one to three reads). None: nothing is stored under
/// it, or nothing holds it, or its release has begun.
///
/// `kind`: `FILE` (a chunk, or a node of a file's tree) or `FOLDER`.
/// `size`: a file's bytes; a folder: 0. `tsize`: the bytes of every block
/// under it, itself included (what a folder's entry for it says).
/// `tier`: a chunk's own tier; a node or a folder: objective, which is
/// where ITS rows are. The chunks under a node each have their own tier,
/// on their own rows, and are not looked at here.
pub struct Stored {
    pub kind: u8,
    pub size: u64,
    pub tsize: u64,
    pub tier: u8,
}

pub fn stored_whole(service: AccountNumber, cid: &Cid) -> Option<Stored> {
    if cid.is_raw() {
        let chunk = ChunkTable::with_service(service)
            .get_index_pk()
            .get(&cid.digest.into())
            .filter(|chunk| chunk.refs > 0)?;
        return Some(Stored {
            kind: FILE,
            size: chunk.size as u64,
            tsize: chunk.size as u64,
            tier: chunk.tier,
        });
    }
    if let Some(node) = NodeTable::with_service(service)
        .get_index_pk()
        .get(&cid.digest.into())
    {
        return (node.refs > 0 && !node.releasing).then_some(Stored {
            kind: FILE,
            size: node.size,
            tsize: node.tsize,
            tier: core::OBJECTIVE,
        });
    }
    let folder = FolderTable::with_service(service)
        .get_index_pk()
        .get(&cid.digest.into())
        .filter(|folder| folder.refs > 0 && !folder.releasing)?;
    Some(Stored {
        kind: FOLDER,
        size: 0,
        tsize: folder.tsize,
        tier: core::OBJECTIVE,
    })
}

/// `stat`: for each id, in the order asked.
pub fn stat(ids: &[String]) -> Vec<Option<crate::Stat>> {
    require(ids.len() <= MAX_STAT, "at most 64 content ids in one stat");
    ids.iter()
        .map(|id| {
            let found = stored_whole(Wrapper::SERVICE, &Cid::parse(id)?)?;
            Some(crate::Stat {
                kind: found.kind,
                size: found.size,
                tier: found.tier,
            })
        })
        .collect()
}

pub fn make_node(sender: AccountNumber, hash: Checksum256, depth: u8, children: Vec<Checksum256>) {
    require(depth >= 1 && depth <= 8, "a node's depth is 1 to 8");
    require(
        !children.is_empty() && children.len() <= MAX_LINKS,
        "a node has 1 to 1024 children",
    );
    let me = Cid::node(hash.into());
    let nodes = NodeTable::new();
    let holds = HoldTable::new();
    let made = nodes.get_index_pk().get(&hash);
    if let Some(node) = &made {
        require(!node.releasing, BEING_RELEASED);
        require(
            node.depth == depth && node_links(Wrapper::SERVICE, &hash).as_ref() == Some(&children),
            "the node stored under that hash has other children",
        );
    }
    let mut links = Vec::with_capacity(children.len());
    for (i, child) in children.iter().enumerate() {
        let cid = if depth == 1 {
            Cid::raw((*child).into())
        } else {
            Cid::node((*child).into())
        };
        // The sender's own hold on a child passes to the node; a child it
        // does not hold gets one more holder: the node. A node that is
        // already made holds its children already.
        let held = take_hold(sender, &cid);
        let block = match (&made, held) {
            (None, true) => peek(&cid),
            (None, false) => add_ref(&cid),
            (Some(_), true) => {
                drop_ref(&cid);
                peek(&cid)
            }
            (Some(_), false) => peek(&cid),
        };
        let Some(block) = block else {
            fail("a child of the node is not stored")
        };
        require(
            !block.folder,
            "a node's children are chunks or nodes of a file",
        );
        if depth == 1 {
            require(
                block.size >= 1,
                "an empty chunk is a whole file, not part of one",
            );
        } else {
            require(
                block.depth == depth - 1,
                "a node's children are all of the depth below it",
            );
        }
        require(
            i + 1 == children.len() || block.full,
            "every child but the last is full",
        );
        links.push((
            Link {
                cid,
                size: block.size,
                tsize: block.tsize,
            },
            block.full,
        ));
    }
    if made.is_none() {
        let plain: Vec<Link> = links.iter().map(|(link, _)| *link).collect();
        let bytes = core::file_node(&plain);
        require(
            core::sha256(&bytes) == hash,
            "the node over these children does not have the hash given for it",
        );
        let full = children.len() == MAX_LINKS && links.last().is_some_and(|(_, full)| *full);
        // The links: written once. The sizes and the count: a row of their own.
        psibase::kv_put_bytes(
            &content(Wrapper::SERVICE, NODE_LINKS, KvMode::ReadWrite),
            &hash[..],
            &psio::to_pssz(&children),
        );
        nodes
            .put(&Node {
                hash,
                depth,
                full,
                children: children.len() as u16,
                size: plain.iter().map(|l| l.size).sum(),
                tsize: bytes.len() as u64 + plain.iter().map(|l| l.tsize).sum::<u64>(),
                refs: 1,
                releasing: false,
            })
            .unwrap();
        holds
            .put(&Hold {
                account: sender,
                codec: DAG_PB,
                hash,
            })
            .unwrap();
    } else if !has_hold(sender, &me) {
        add_ref(&me);
        holds
            .put(&Hold {
                account: sender,
                codec: DAG_PB,
                hash,
            })
            .unwrap();
    }
}

pub fn unhold(sender: AccountNumber, handles: Vec<String>) {
    require(handles.len() <= MAX_UNHOLD, "at most 256 in one action");
    for text in handles {
        let Some(cid) = Cid::parse(&text) else {
            fail("not a content id")
        };
        if take_hold(sender, &cid) {
            drop_ref(&cid);
        }
    }
    collect(INLINE_STEPS);
}

// ---- folders ----

/// What an entry that names `cid` says of it, from the store's own rows.
/// A file's handle names a chunk, or a node of at least two children.
///
/// `name` is the name as it is GIVEN (`setPath`, `putFolder`): a file
/// given as `app.js.br` is the entry `app.js` whose stored bytes are
/// Brotli (`core::BR_ENDING`: the one rule). Nothing is decompressed and
/// nothing about the bytes is checked: a file that is not what its name
/// says is its owner's broken file, as a `.png` that is no picture is.
fn entry_of(name: &str, cid: &Cid, block: &Block) -> Entry {
    require(
        block.folder || cid.is_raw() || block.children >= 2,
        "that is a part of a file, not a file",
    );
    Entry::of_link(
        name,
        *cid,
        block.tsize,
        if block.folder { FOLDER } else { FILE },
    )
}

/// Writes a folder that is not stored yet: its entries (once), and its
/// size and count (nothing names it yet: the caller does next).
fn write_folder(cid: &Cid, tsize: u64, entries: &[Entry], refs: u32) {
    psibase::kv_put_bytes(
        &content(Wrapper::SERVICE, FOLDER_DATA, KvMode::ReadWrite),
        &cid.digest,
        &core::folder_pack(entries),
    );
    FolderTable::new()
        .put(&Folder {
            hash: cid.digest.into(),
            tsize,
            entries: entries.len() as u32,
            refs,
            releasing: false,
        })
        .unwrap();
}

fn load_folder(hash: &Checksum256) -> Vec<Entry> {
    match folder_bytes(Wrapper::SERVICE, hash) {
        Some(bytes) => core::folder_unpack(&bytes),
        None => fail("a folder's row is missing"),
    }
}

pub fn put_folder(sender: AccountNumber, entries: Vec<EntryIn>) -> String {
    require(entries.len() <= core::MAX_ENTRIES, "a folder is too large");
    let mut list = Vec::with_capacity(entries.len());
    for entry in &entries {
        let Some(cid) = Cid::parse(&entry.id) else {
            fail("not a content id")
        };
        let Some(block) = peek(&cid) else {
            fail("a folder names only what is stored: put its files and the folders in it first")
        };
        list.push(entry_of(&entry.name, &cid, &block));
    }
    core::sort_entries(&mut list);
    if let Some(fault) = core::folder_fault(&list) {
        fail(fault);
    }
    let (cid, tsize) = core::folder_id(&list);
    let holds = HoldTable::new();
    let made = peek(&cid).is_some();
    for entry in &list {
        // The sender's own hold on what the folder names passes to the
        // folder; what it does not hold gets one more holder: the folder.
        // A folder that is stored holds what it names already.
        let held = take_hold(sender, &entry.cid);
        match (made, held) {
            (false, true) => {}
            (false, false) => {
                add_ref(&entry.cid);
            }
            (true, true) => drop_ref(&entry.cid),
            (true, false) => {}
        }
    }
    if !made {
        write_folder(&cid, tsize, &list, 1);
        holds
            .put(&Hold {
                account: sender,
                codec: DAG_PB,
                hash: cid.digest.into(),
            })
            .unwrap();
    } else if !has_hold(sender, &cid) {
        add_ref(&cid);
        holds
            .put(&Hold {
                account: sender,
                codec: DAG_PB,
                hash: cid.digest.into(),
            })
            .unwrap();
    }
    cid.to_string()
}

/// A folder on the way from an account's top folder down a path, open to
/// be changed.
struct Level {
    /// The folder as it is stored; none: the account has no files yet.
    old: Option<Checksum256>,
    /// Its entries as they are stored.
    before: Vec<Entry>,
    /// Its entries as they are to be.
    entries: Vec<Entry>,
    /// Nothing but this path names it (the account's top row, then one
    /// folder after another, each named once): when it is made anew, the
    /// stored one has no name left and what it held passes to the new one.
    exclusive: bool,
}

fn folder_row(hash: &Checksum256) -> Folder {
    match FolderTable::read().get_index_pk().get(hash) {
        Some(folder) => folder,
        None => fail("a folder's row is missing"),
    }
}

/// The folders from the account's top folder down `names`: one read of
/// content and one of the count for each.
fn open(owner: AccountNumber, names: &[&str]) -> Vec<Level> {
    let top = root_of(Wrapper::SERVICE, owner);
    let before = top.as_ref().map(load_folder).unwrap_or_default();
    let exclusive = top.as_ref().is_some_and(|hash| folder_row(hash).refs == 1);
    let mut levels = vec![Level {
        old: top,
        entries: before.clone(),
        before,
        exclusive,
    }];
    for name in names {
        let above = levels.last().unwrap();
        let Some(entry) = above.entries.iter().find(|entry| entry.name == *name) else {
            fail(&format!("there is no folder {name}"))
        };
        require(
            entry.kind == FOLDER,
            &format!("{name} is a file, not a folder"),
        );
        let hash = entry.cid.digest;
        let before = load_folder(&hash.into());
        let exclusive = above.exclusive && folder_row(&hash.into()).refs == 1;
        levels.push(Level {
            old: Some(hash.into()),
            entries: before.clone(),
            before,
            exclusive,
        });
    }
    levels
}

/// Stores the folders as they are to be, from the last up to the top
/// (each names the new one below it), and sets the account's top row.
/// Counts follow what the new top names and the old one no longer does:
///
/// - a new folder that is stored already holds everything it names: only
///   its own count changes;
/// - a folder nothing else names (`exclusive`) is not kept beside its
///   successor: what both name stays as it is, what only the new one
///   names is counted once more, what only the old one named once less,
///   and the old one's rows are removed here;
/// - otherwise the new folder counts everything it names, and the stored
///   one keeps its other names.
fn close(owner: AccountNumber, mut levels: Vec<Level>, names: &[&str]) {
    let folders = FolderTable::new();
    // The folder below, as it is now: its entry in the one above, and
    // whether the stored one was removed (its count went with it).
    let mut below: Option<(Entry, bool)> = None;
    for i in (0..levels.len()).rev() {
        let level = &mut levels[i];
        let mut gone = None;
        if let Some((entry, removed)) = below.take() {
            let at = level
                .entries
                .iter()
                .position(|e| e.name == entry.name)
                .unwrap();
            if removed {
                gone = Some(level.entries[at].cid);
            }
            level.entries[at] = entry;
        }
        if let Some(fault) = core::folder_fault(&level.entries) {
            fail(fault);
        }
        let (cid, tsize) = core::folder_id(&level.entries);
        if level.old == Some(cid.digest.into()) {
            // Nothing changed here (and so nothing below or above).
            return;
        }
        let removed = if peek(&cid).is_some() {
            false
        } else if level.exclusive {
            let mut change: BTreeMap<Cid, i32> = BTreeMap::new();
            for entry in &level.entries {
                *change.entry(entry.cid).or_default() += 1;
            }
            for entry in &level.before {
                *change.entry(entry.cid).or_default() -= 1;
            }
            if let Some(gone) = gone {
                *change.entry(gone).or_default() += 1;
            }
            // What is newly named is counted before anything is let go of.
            for (child, n) in &change {
                for _ in 0..(*n).max(0) {
                    require(
                        add_ref(child).is_some(),
                        "a folder names only what is stored",
                    );
                }
            }
            for (child, n) in &change {
                for _ in 0..(-*n).max(0) {
                    drop_ref(child);
                }
            }
            let old = level.old.unwrap();
            psibase::kv_remove_bytes(
                &content(Wrapper::SERVICE, FOLDER_DATA, KvMode::ReadWrite),
                &old[..],
            );
            folders.erase(&old);
            write_folder(&cid, tsize, &level.entries, 0);
            true
        } else {
            for entry in &level.entries {
                require(
                    add_ref(&entry.cid).is_some(),
                    "a folder names only what is stored",
                );
            }
            write_folder(&cid, tsize, &level.entries, 0);
            false
        };
        let name = if i == 0 {
            String::new()
        } else {
            names[i - 1].to_string()
        };
        below = Some((
            Entry {
                name,
                cid,
                tsize,
                kind: FOLDER,
                encoding: core::PLAIN,
            },
            removed,
        ));
    }
    let (top, removed) = below.unwrap();
    set_root(owner, &top.cid, if removed { None } else { levels[0].old });
}

/// The account's top row names `new`; `old`, if any, has one name fewer.
fn set_root(owner: AccountNumber, new: &Cid, old: Option<Checksum256>) {
    require(
        add_ref(new).is_some_and(|block| block.folder),
        "an account's files are a stored folder",
    );
    if let Some(old) = old {
        drop_ref(&Cid::node(old.into()));
    }
    RootTable::new()
        .put(&Root {
            account: owner,
            folder: new.digest.into(),
        })
        .unwrap();
}

fn names_of(path: &str) -> Vec<&str> {
    match core::split_path(path) {
        Ok(names) => names,
        Err(fault) => fail(fault),
    }
}

/// A path as the folder it is in and its own name.
fn parent_and_name(path: &str) -> (Vec<&str>, &str) {
    let mut names = names_of(path);
    let Some(name) = names.pop() else {
        fail("the top folder itself cannot be named here")
    };
    (names, name)
}

/// The entry at a path of an account's files, without changing anything:
/// one read for each name.
pub fn find(service: AccountNumber, owner: AccountNumber, names: &[&str]) -> Option<Entry> {
    let mut folder = root_of(service, owner)?;
    let mut found = None;
    for (i, name) in names.iter().enumerate() {
        let entry = entry_in(service, &folder, name)?;
        if i + 1 < names.len() {
            if entry.kind != FOLDER {
                return None;
            }
            folder = entry.cid.digest.into();
        }
        found = Some(entry);
    }
    found
}

/// Puts `entry` under its name in the last folder (in the place its name
/// has in the order), in place of what has that name, if anything.
fn put_entry(level: &mut Level, entry: Entry) {
    match level
        .entries
        .binary_search_by(|e| e.name.as_bytes().cmp(entry.name.as_bytes()))
    {
        Ok(at) => level.entries[at] = entry,
        Err(at) => level.entries.insert(at, entry),
    }
}

/// The entry of that name in the last folder, found by the order the
/// entries are kept in (`put_entry`'s).
fn entry_named<'a>(level: &'a Level, name: &str) -> Option<&'a Entry> {
    level
        .entries
        .binary_search_by(|e| e.name.as_bytes().cmp(name.as_bytes()))
        .ok()
        .map(|at| &level.entries[at])
}

fn has_name(level: &Level, name: &str) -> bool {
    level.entries.iter().any(|entry| entry.name == name)
}

/// Keeps `cid` stored while the folders that will name it are made: the
/// sender's own hold does, or one more holder for the moment. Its block.
fn pin(sender: AccountNumber, cid: &Cid, missing: &str) -> Block {
    let block = if has_hold(sender, cid) {
        peek(cid)
    } else {
        add_ref(cid)
    };
    match block {
        Some(block) => block,
        None => fail(missing),
    }
}

/// The folders name it now: the pin (or the sender's hold) is let go of.
fn unpin_block(sender: AccountNumber, cid: &Cid) {
    take_hold(sender, cid);
    drop_ref(cid);
}

/// What a conditional write says its writer read at the path
/// (`setPathIf`, `setAppPathIf`; gofractally/psibase#3098).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// Nothing is said: whatever is there is replaced (`setPath`).
    Any,
    /// The writer read this: `None`, nothing was at the path; `Some`, the
    /// file or folder of this id was.
    Was(Option<Cid>),
}

impl Expect {
    /// `was` as an action takes it (a content id in text, or none).
    pub fn was(was: Option<&str>) -> Expect {
        Expect::Was(was.map(|was| match Cid::parse(was) {
            Some(cid) => cid,
            None => fail("was is not a content id"),
        }))
    }

    /// Refuses, in the fixed words `core::CHANGED_SINCE_READ`, unless what
    /// is at the path now (`present`) is what the writer read.
    fn hold(&self, present: Option<Cid>) {
        if let Expect::Was(was) = self {
            require(*was == present, core::CHANGED_SINCE_READ);
        }
    }
}

pub fn set_path(sender: AccountNumber, path: &str, id: &str) {
    set_path_expecting(sender, path, id, Expect::Any);
}

/// `set_path`, held to what the writer read (`expect`). THE ONE PLACE the
/// condition is checked, for every action that sets a path: against the
/// entry of the folder this write has just read to change it (or, for the
/// path `/`, the account's top row), so nothing more is read for it, and
/// nothing has been written when it refuses.
pub fn set_path_expecting(sender: AccountNumber, path: &str, id: &str, expect: Expect) {
    let Some(cid) = Cid::parse(id) else {
        fail("not a content id")
    };
    let names = names_of(path);
    let block = pin(
        sender,
        &cid,
        "that is not stored: put its chunks, make its nodes and put its folders first",
    );
    match names.split_last() {
        None => {
            require(block.folder, "an account's files are a folder");
            let old = root_of(Wrapper::SERVICE, sender);
            expect.hold(old.map(|old| Cid::node(old.into())));
            if old != Some(cid.digest.into()) {
                set_root(sender, &cid, old);
            }
        }
        Some((name, above)) => {
            let mut levels = open(sender, above);
            let entry = entry_of(name, &cid, &block);
            let level = levels.last_mut().unwrap();
            expect.hold(entry_named(level, &entry.name).map(|present| present.cid));
            put_entry(level, entry);
            close(sender, levels, above);
        }
    }
    unpin_block(sender, &cid);
    collect(INLINE_STEPS);
    changed(sender, op::SET, path, "", id);
}

/// Makes an empty folder at `path` of the sender's files where nothing is
/// there (the folder above it must be). A folder that is there is left as
/// it is; a file of that name is refused. For an app's folder (`apps.rs`).
pub fn ensure_folder(sender: AccountNumber, path: &str) {
    match find(Wrapper::SERVICE, sender, &names_of(path)) {
        Some(entry) => require(
            entry.kind == FOLDER,
            "a file is where the app's folder would be",
        ),
        None => mkdir(sender, path),
    }
}

// ---- what is published: the folder an account's code entry names ----

/// The folder `account`'s code entry of the kind `psibase::SITE_KIND`
/// names: the hash of that entry in the node's row of the account's code
/// entries (native table 34), read by the account's key, one read. None:
/// the account has no such entry. A row that is there is held to its
/// canonical form by the one check there is (`CodeEntriesRow::canonical`);
/// nothing is built on a row that is not in it, and the words are the
/// rule's.
pub fn site_entry(account: AccountNumber) -> Option<Checksum256> {
    let key = psio::to_key(&psibase::code_entries_key(account));
    let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
    let row = psibase::kv_get_bytes(&native, &key)?;
    match psibase::CodeEntriesRow::canonical(&key, &row) {
        Ok(row) => row.entry(psibase::SITE_KIND).copied(),
        Err(why) => fail(&why.to_string()),
    }
}

/// The folder the store holds as `account`'s published pages (its
/// `Published` row): one read.
pub fn published_of(service: AccountNumber, account: AccountNumber) -> Option<Checksum256> {
    PublishedTable::with_service(service)
        .get_index_pk()
        .get(&account)
        .map(|row| row.folder)
}

/// What an account's own address is answered from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    /// The account has no entry of pages and the store holds nothing for
    /// it: it has no pages here.
    None,
    /// The store holds as published exactly the folder the account's
    /// entry names: this folder, and no other, is served.
    Folder(Checksum256),
    /// The entry and what the store holds differ: nothing is published,
    /// and this is why (`crate::NOT_PUBLISHED` goes before it).
    Differs(&'static str),
}

/// THE RULE OF WHAT IS SERVED AS AN ACCOUNT'S PAGES (lib.rs, "WHAT IS
/// PUBLISHED"), the one place it is decided: from the account's entry and
/// the store's `Published` row, both read here, two reads. No path of the
/// account's files is looked at.
pub fn site_of(service: AccountNumber, account: AccountNumber) -> Site {
    match (site_entry(account), published_of(service, account)) {
        (None, None) => Site::None,
        (Some(named), Some(held)) if named == held => Site::Folder(named),
        (Some(_), _) => Site::Differs(crate::ENTRY_FOLDER_NOT_HELD),
        (None, Some(_)) => Site::Differs(crate::ENTRY_NAMES_NO_PAGES),
    }
}

/// `followEntry`: the store agrees with the account's entry, or refuses
/// and changes nothing. Where what it holds as published becomes another
/// folder, or none, that is proven and told, once (`site_changed`); where
/// it agreed already, nothing is.
pub fn follow_entry(account: AccountNumber) {
    let named = site_entry(account);
    let table = PublishedTable::new();
    let held = table.get_index_pk().get(&account).map(|row| row.folder);
    if named == held {
        return;
    }
    match named {
        Some(folder) => {
            // One more holder of the folder the entry names, which must be
            // a folder the store has whole: its row, with no release begun
            // (one that only waits to be released is whole, and is taken
            // back). The hash of a file's node, or of nothing stored, is no
            // such folder.
            let folders = FolderTable::new();
            let Some(mut row) = folders
                .get_index_pk()
                .get(&folder)
                .filter(|row| !row.releasing)
            else {
                fail(crate::ENTRY_FOLDER_NOT_HELD)
            };
            row.refs += 1;
            folders.put(&row).unwrap();
            table.put(&Published { account, folder }).unwrap();
        }
        None => table.erase(&account),
    }
    // The folder held before: this one hold ends. It is released only if
    // nothing else names it.
    if let Some(old) = held {
        drop_ref(&Cid::node(old.into()));
        collect(INLINE_STEPS);
    }
    site_changed(account, named);
}

// ---- an app: a folder's code files and its site, in one action ----

/// The hash of the code `account` runs; all zeros: none.
fn code_hash_of(account: AccountNumber) -> Checksum256 {
    let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
    psibase::kv_get::<psibase::CodeRow, _>(&native, &psibase::code_key(account))
        .ok()
        .flatten()
        .map(|row| row.codeHash)
        .unwrap_or_default()
}

/// A stored chunk's bytes, for a transaction: they must be in the
/// objective tier, the only one a transaction can read.
fn code_chunk(name: &str, hash: &Checksum256) -> Vec<u8> {
    let Some(chunk) = ChunkTable::read().get_index_pk().get(hash) else {
        fail(&format!("the code file {name} is not stored whole"))
    };
    if chunk.tier != core::OBJECTIVE {
        fail(&format!("the code file {name} is stored where no transaction can read it: put its chunks again in the objective tier (putChunks with tier 0), then deploy"));
    }
    match psibase::kv_get_bytes(
        &chunk_data(Wrapper::SERVICE, core::OBJECTIVE, KvMode::Read),
        &hash[..],
    ) {
        Some(bytes) => bytes,
        None => fail(&format!("the code file {name} is not stored whole")),
    }
}

/// The code file `entry` as the code `setCode` takes, if it is not what
/// `current` names: the code and the size it inflates to. None: the
/// account runs it already.
///
/// Code is stored as one Brotli stream whose uploader states what it
/// inflates to (doc/consensus/claims.md, section 5). A folder holds the
/// module as it was compiled, so the stream is made here WITHOUT
/// compressing (`psibase::code_not_compressed`: no compressor runs in a
/// transaction), and the hash `setCode` records, and the account consents
/// to with `authCode`, is of that stream. The file is read and hashed to
/// compare, whatever its size. (A folder that holds its code compressed
/// is the app half of gofractally/psibase#2480: the file's id is then
/// what `setCode` records, and it is compared without a read.)
fn changed_code(entry: &Entry, current: &Checksum256) -> Option<(Vec<u8>, u32)> {
    let name = &entry.name;
    require(
        entry.kind == FILE,
        &format!("{name} is a folder, not a code file"),
    );
    require(
        entry.encoding == core::PLAIN,
        &format!("the code file {name} is stored compressed: code is stored as it is"),
    );
    let module = if entry.cid.is_raw() {
        code_chunk(name, &entry.cid.digest.into())
    } else {
        let node = NodeTable::read()
            .get_index_pk()
            .get(&entry.cid.digest.into());
        require(
            node.is_some_and(|node| node.depth == 1),
            &format!("the code file {name} is larger than one node of chunks"),
        );
        let Some(links) = node_links(Wrapper::SERVICE, &entry.cid.digest.into()) else {
            fail(&format!("the code file {name} is not stored whole"))
        };
        let mut bytes = Vec::new();
        for link in &links {
            bytes.extend_from_slice(&code_chunk(name, link));
        }
        bytes
    };
    require(
        !module.is_empty(),
        &format!("the code file {name} is empty"),
    );
    let Ok(size) = u32::try_from(module.len()) else {
        fail(&format!("the code file {name} is too large to be code"))
    };
    let code = psibase::code_not_compressed(&module);
    if core::sha256(&code) == *current {
        return None;
    }
    Some((code, size))
}

/// What `names` name under the stored folder `top`: one read for each name.
fn entry_under(top: &Checksum256, names: &[&str]) -> Option<Entry> {
    let mut folder = *top;
    let mut found = None;
    for (i, name) in names.iter().enumerate() {
        let entry = entry_in(Wrapper::SERVICE, &folder, name)?;
        if i + 1 < names.len() {
            if entry.kind != FOLDER {
                return None;
            }
            folder = entry.cid.digest.into();
        }
        found = Some(entry);
    }
    found
}

pub fn deploy(
    sender: AccountNumber,
    folder: &str,
    code: Vec<crate::CodeFile>,
    site: bool,
) -> Vec<u8> {
    let names = names_of(folder);
    let top = if names.is_empty() {
        root_of(Wrapper::SERVICE, sender)
    } else {
        find(Wrapper::SERVICE, sender, &names)
            .filter(|entry| entry.kind == FOLDER)
            .map(|entry| entry.cid.digest.into())
    };
    let Some(top) = top else {
        fail(&format!(
            "there is no folder {folder} in the files of {sender}"
        ))
    };

    let mut set = Vec::new();
    for (i, file) in code.iter().enumerate() {
        require(
            !code[..i].iter().any(|other| other.sub == file.sub),
            "an account is given one code file",
        );
        require(
            file.sub == 0 || !sender.is_subaccount(),
            "a sub-account has no sub-accounts",
        );
        let inside = names_of(&file.name);
        let Some(mut entry) = entry_under(&top, &inside) else {
            fail(&format!(
                "there is no file {} in the folder {folder}",
                file.name
            ))
        };
        // (As it is said in what is refused: by its path in the folder.)
        entry.name = file.name.clone();
        let account = if file.sub == 0 {
            sender
        } else {
            sender.with_subaccount(psibase::Subaccount(file.sub))
        };
        if let Some((code, size)) = changed_code(&entry, &code_hash_of(account)) {
            psibase::services::setcode::Wrapper::call().setCode(account, 0, 0, size, code.into());
            set.push(file.sub);
        }
    }

    if site {
        // THE WHOLE FOLDER IS THE SITE: `/site` names it (the same id under
        // one more name). Its pages are its sub-folder `site`, and its
        // other parts are served from their own places (`ipfs+1`,
        // `site.rs`).
        require(
            !names.is_empty(),
            "an app's folder is a folder of the account's files, not the whole of them",
        );
        require(
            names != ["site"],
            "the folder /site is where the app's folder is put: deploy it from another name",
        );
        // (Already the site: nothing is written, and nothing is said.)
        let now = find(Wrapper::SERVICE, sender, &["site"])
            .filter(|entry| entry.kind == FOLDER)
            .map(|entry| entry.cid.digest);
        if now != Some(top.into()) {
            set_path(sender, "/site", &Cid::node(top.into()).to_string());
        }
    }
    set
}

pub fn mkdir(sender: AccountNumber, path: &str) {
    let (above, name) = parent_and_name(path);
    let (empty, tsize) = core::folder_id(&[]);
    if peek(&empty).is_none() {
        write_folder(&empty, tsize, &[], 0);
    }
    let block = pin(sender, &empty, "the empty folder is not stored");
    let mut levels = open(sender, &above);
    require(
        !has_name(levels.last().unwrap(), name),
        "that name is taken",
    );
    put_entry(levels.last_mut().unwrap(), entry_of(name, &empty, &block));
    close(sender, levels, &above);
    unpin_block(sender, &empty);
    changed(sender, op::FOLDER_MADE, path, "", "");
}

/// A move or a copy: what is at `from` gets one more name, at `to`; a
/// move then takes the name at `from` away.
pub fn transfer(sender: AccountNumber, from: &str, to: &str, moving: bool) {
    let (from_above, from_name) = parent_and_name(from);
    let (to_above, to_name) = parent_and_name(to);
    let from_names = names_of(from);
    let to_names = names_of(to);
    require(from_names != to_names, "that is the same place");
    if moving {
        require(
            !to_names.starts_with(&from_names),
            "a folder cannot be moved into itself",
        );
    }
    let Some(source) = find(Wrapper::SERVICE, sender, &from_names) else {
        fail("nothing is at that path")
    };
    // What is copied is kept while the folders that will name it are
    // made: the way to `to` may pass through it.
    let Some(_) = add_ref(&source.cid) else {
        fail("a folder's row is missing")
    };
    let mut levels = open(sender, &to_above);
    require(
        !has_name(levels.last().unwrap(), to_name),
        "that name is taken",
    );
    put_entry(
        levels.last_mut().unwrap(),
        Entry {
            name: to_name.to_string(),
            ..source.clone()
        },
    );
    close(sender, levels, &to_above);
    if moving {
        let mut levels = open(sender, &from_above);
        let last = levels.last_mut().unwrap();
        let Some(at) = last
            .entries
            .iter()
            .position(|entry| entry.name == from_name)
        else {
            fail("nothing is at that path")
        };
        last.entries.remove(at);
        close(sender, levels, &from_above);
    }
    drop_ref(&source.cid);
    collect(INLINE_STEPS);
    changed(
        sender,
        if moving { op::MOVED } else { op::COPIED },
        from,
        to,
        &source.cid.to_string(),
    );
}

pub fn unpin(sender: AccountNumber, path: &str) {
    let (above, name) = parent_and_name(path);
    require(
        find(Wrapper::SERVICE, sender, &names_of(path)).is_some(),
        "nothing is at that path",
    );
    let mut levels = open(sender, &above);
    let last = levels.last_mut().unwrap();
    let Some(at) = last.entries.iter().position(|entry| entry.name == name) else {
        fail("nothing is at that path")
    };
    let old = last.entries.remove(at);
    close(sender, levels, &above);
    collect(INLINE_STEPS);
    changed(sender, op::UNPINNED, path, "", &old.cid.to_string());
}

// ---- releasing ----

/// Releases what waits, newest first, in at most `budget` steps (a step
/// is one thing let go of, or one thing's rows removed). Whether anything
/// still waits.
pub fn collect(mut budget: u32) -> bool {
    let works = WorkTable::new();
    while budget > 0 {
        let Some(mut work) = works.get_index_pk().iter().next_back() else {
            return false;
        };
        match work.kind {
            WORK_CHUNK => {
                let chunks = ChunkTable::new();
                // Taken back since it was put here: it stays.
                if let Some(chunk) = chunks
                    .get_index_pk()
                    .get(&work.hash)
                    .filter(|chunk| chunk.refs == 0)
                {
                    // A write-only row is removed without being read.
                    let mode = if chunk.tier == core::REPLICATED {
                        KvMode::Write
                    } else {
                        KvMode::ReadWrite
                    };
                    psibase::kv_remove_bytes(
                        &chunk_data(Wrapper::SERVICE, chunk.tier, mode),
                        &work.hash[..],
                    );
                    chunks.erase(&work.hash);
                }
                works.erase(&work.seq);
                budget -= 1;
            }
            WORK_NODE => {
                let nodes = NodeTable::new();
                // Gone already, or taken back since it was put here (its
                // release had not begun): it stays, whole.
                let Some(mut node) = nodes
                    .get_index_pk()
                    .get(&work.hash)
                    .filter(|node| node.refs == 0)
                else {
                    works.erase(&work.seq);
                    budget -= 1;
                    continue;
                };
                if !node.releasing {
                    node.releasing = true;
                    nodes.put(&node).unwrap();
                }
                // Its children are let go of in order, as many as this
                // call has steps for (its links are read once); what that
                // leaves waiting is newer than this and is taken first.
                let children = node_links(Wrapper::SERVICE, &work.hash).unwrap_or_default();
                while (work.at as usize) < children.len() && budget > 0 {
                    let child = children[work.at as usize];
                    work.at += 1;
                    drop_ref(&if node.depth == 1 {
                        Cid::raw(child.into())
                    } else {
                        Cid::node(child.into())
                    });
                    budget -= 1;
                }
                if (work.at as usize) < children.len() || budget == 0 {
                    works.put(&work).unwrap();
                } else {
                    psibase::kv_remove_bytes(
                        &content(Wrapper::SERVICE, NODE_LINKS, KvMode::ReadWrite),
                        &work.hash[..],
                    );
                    nodes.erase(&work.hash);
                    works.erase(&work.seq);
                    budget -= 1;
                }
            }
            _ => {
                let folders = FolderTable::new();
                let Some(mut folder) = folders
                    .get_index_pk()
                    .get(&work.hash)
                    .filter(|folder| folder.refs == 0)
                else {
                    works.erase(&work.seq);
                    budget -= 1;
                    continue;
                };
                if !folder.releasing {
                    folder.releasing = true;
                    folders.put(&folder).unwrap();
                }
                // What it names is let go of in the order of the names,
                // from where the last call stopped: the row is read once
                // a call and nothing of it is decoded but those entries.
                let bytes = folder_bytes(Wrapper::SERVICE, &work.hash).unwrap_or_default();
                let count = if bytes.is_empty() {
                    0
                } else {
                    core::folder_view(&bytes).len()
                };
                while (work.at as usize) < count && budget > 0 {
                    let child = core::entry_at(&core::folder_view(&bytes), work.at as usize).cid;
                    work.at += 1;
                    drop_ref(&child);
                    budget -= 1;
                }
                if (work.at as usize) < count || budget == 0 {
                    works.put(&work).unwrap();
                } else {
                    psibase::kv_remove_bytes(
                        &content(Wrapper::SERVICE, FOLDER_DATA, KvMode::ReadWrite),
                        &work.hash[..],
                    );
                    folders.erase(&work.hash);
                    works.erase(&work.seq);
                    budget -= 1;
                }
            }
        }
    }
    WorkTable::read().get_index_pk().iter().next().is_some()
}
