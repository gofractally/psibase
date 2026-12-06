//! What the actions do. Every loop here is bounded by a stated limit: the
//! chunks of one action, the links of one node, the names of one path,
//! the entries of one folder, the steps of one release.

use crate::core::{self, Cid, Link, CHUNK, DAG_PB, MAX_CHUNKS_PER_ACTION, MAX_ENTRIES, MAX_LINKS, RAW, SUM_BYTES, TYPE_MAX};
use crate::tables::*;
use crate::{op, ChunkIn, Wrapper, FILE, FOLDER, INLINE_STEPS, MAX_UNHOLD, WORK_CHUNK, WORK_FOLDER, WORK_NODE};
use psibase::{abort_message, AccountNumber, Checksum256, DbId, KvHandle, KvMode, Table};

fn fail(message: &str) -> ! {
    abort_message(message)
}

fn require(condition: bool, message: &str) {
    if !condition {
        fail(message);
    }
}

/// The rows of the chunks' bytes, in the database of a tier.
pub fn chunk_data(service: AccountNumber, tier: u8, mode: KvMode) -> KvHandle {
    let db = if tier == core::REPLICATED { DbId::WriteOnly } else { DbId::Service };
    KvHandle::new(db, &psio::to_key(&(service, CHUNK_DATA)), mode)
}

fn settings() -> Settings {
    SettingsTable::read().get_index_pk().get(&()).unwrap_or(Settings { next_folder: 1, next_work: 1 })
}

// ---- events ----

fn changed(account: AccountNumber, op: u8, path: &str, to: &str, handle: &str, size: u64) {
    Wrapper::emit().history().fileLog(account, op, path.to_string(), to.to_string(), handle.to_string(), size);
    let packed = event_wire::pack(&event_wire::Audience::of(&[account.value]), crate::UI_FILES_CHANGED, &account.value.to_le_bytes());
    #[cfg(target_family = "wasm")]
    unsafe {
        psibase::native_raw::emitEvent(event_wire::Kind::Ui as u32, packed.as_ptr(), packed.len() as u32)
    }
    #[cfg(not(target_family = "wasm"))]
    let _ = packed;
}

// ---- chunks, nodes and who holds them ----

fn hold_key(account: AccountNumber, cid: &Cid) -> (AccountNumber, u8, Checksum256) {
    (account, cid.codec, cid.digest)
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

/// What a link to this block says: the file bytes and all bytes under
/// it, and whether another may follow it under one parent.
struct Block {
    size: u64,
    tsize: u64,
    full: bool,
    children: usize,
    /// 0: a chunk.
    depth: u8,
}

/// One more holder of a stored chunk or node. None: it is not stored.
fn add_ref(cid: &Cid) -> Option<Block> {
    if cid.is_raw() {
        let chunks = ChunkTable::new();
        let mut chunk = chunks.get_index_pk().get(&cid.digest)?;
        // A chunk nothing holds still has its bytes until it is released:
        // it is taken back.
        chunk.refs += 1;
        chunks.put(&chunk).unwrap();
        Some(Block { size: chunk.size as u64, tsize: chunk.size as u64, full: chunk.size as usize == CHUNK, children: 0, depth: 0 })
    } else {
        let nodes = NodeTable::new();
        let mut node = nodes.get_index_pk().get(&cid.digest)?;
        // A node nothing holds is whole until its release begins, and may
        // be taken back; after that it has let go of children.
        require(!node.releasing, "that file is being released: call collect, then try again");
        node.refs += 1;
        nodes.put(&node).unwrap();
        Some(Block { size: node.size, tsize: node.tsize, full: node.full, children: node.children.len(), depth: node.depth })
    }
}

fn push_work(kind: u8, hash: Checksum256, folder: u64) {
    let table = SettingsTable::new();
    let mut s = settings();
    WorkTable::new().put(&Work { seq: s.next_work, kind, hash, folder, at: 0 }).unwrap();
    s.next_work += 1;
    table.put(&s).unwrap();
}

/// One holder fewer. At none, the block waits to be released.
fn drop_ref(cid: &Cid) {
    if cid.is_raw() {
        let chunks = ChunkTable::new();
        let Some(mut chunk) = chunks.get_index_pk().get(&cid.digest) else { return };
        chunk.refs = chunk.refs.saturating_sub(1);
        chunks.put(&chunk).unwrap();
        if chunk.refs == 0 {
            push_work(WORK_CHUNK, cid.digest, 0);
        }
    } else {
        let nodes = NodeTable::new();
        let Some(mut node) = nodes.get_index_pk().get(&cid.digest) else { return };
        node.refs = node.refs.saturating_sub(1);
        nodes.put(&node).unwrap();
        if node.refs == 0 {
            push_work(WORK_NODE, cid.digest, 0);
        }
    }
}

fn drop_folder_ref(id: u64) {
    let folders = FolderTable::new();
    let Some(mut folder) = folders.get_index_pk().get(&id) else { return };
    folder.refs = folder.refs.saturating_sub(1);
    folders.put(&folder).unwrap();
    if folder.refs == 0 {
        push_work(WORK_FOLDER, [0; 32], id);
    }
}

pub fn put_chunks(sender: AccountNumber, chunks: Vec<ChunkIn>, tier: u8) {
    require(!chunks.is_empty() && chunks.len() <= MAX_CHUNKS_PER_ACTION, "1 or 2 chunks in one action");
    require(tier == core::OBJECTIVE || tier == core::REPLICATED, "a tier is 0 (objective) or 1 (replicated)");
    let table = ChunkTable::new();
    let holds = HoldTable::new();
    // The write-only database is written without being read: `Write`.
    let data = chunk_data(Wrapper::SERVICE, tier, if tier == core::REPLICATED { KvMode::Write } else { KvMode::ReadWrite });
    for chunk in chunks {
        require(chunk.data.len() <= CHUNK, "a chunk is at most 1048576 bytes");
        require(core::sha256(&chunk.data) == chunk.hash, "a chunk's bytes do not have the hash given for them");
        let cid = Cid::raw(chunk.hash);
        let held = holds.get_index_pk().get(&hold_key(sender, &cid)).is_some();
        match table.get_index_pk().get(&chunk.hash) {
            Some(mut row) => {
                // Replicated, and wanted where a transaction can read it:
                // the bytes given (they have the hash) are written there,
                // and the write-only row is let go of.
                let upgrade = row.tier == core::REPLICATED && tier == core::OBJECTIVE;
                if upgrade {
                    psibase::kv_put_bytes(&data, &chunk.hash, &chunk.data);
                    psibase::kv_remove_bytes(&chunk_data(Wrapper::SERVICE, core::REPLICATED, KvMode::Write), &chunk.hash);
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
                psibase::kv_put_bytes(&data, &chunk.hash, &chunk.data);
                table.put(&Chunk { hash: chunk.hash, size: chunk.data.len() as u32, refs: 1, tier }).unwrap();
            }
        }
        if !held {
            holds.put(&Hold { account: sender, codec: RAW, hash: chunk.hash }).unwrap();
        }
    }
}

pub fn make_node(sender: AccountNumber, hash: Checksum256, depth: u8, children: Vec<Checksum256>) {
    require(depth >= 1 && depth <= 8, "a node's depth is 1 to 8");
    require(!children.is_empty() && children.len() <= MAX_LINKS, "a node has 1 to 174 children");
    let me = Cid::node(hash);
    let nodes = NodeTable::new();
    let holds = HoldTable::new();
    let made = nodes.get_index_pk().get(&hash);
    if let Some(node) = &made {
        require(!node.releasing, "that file is being released: call collect, then try again");
        require(node.depth == depth && node.children == children, "the node stored under that hash has other children");
    }
    let mut links = Vec::with_capacity(children.len());
    for (i, child) in children.iter().enumerate() {
        let cid = if depth == 1 { Cid::raw(*child) } else { Cid::node(*child) };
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
        let Some(block) = block else { fail("a child of the node is not stored") };
        if depth == 1 {
            require(block.size >= 1, "an empty chunk is a whole file, not part of one");
        } else {
            require(block.depth == depth - 1, "a node's children are all of the depth below it");
        }
        require(i + 1 == children.len() || block.full, "every child but the last is full");
        links.push((Link { cid, size: block.size, tsize: block.tsize }, block.full));
    }
    if made.is_none() {
        let plain: Vec<Link> = links.iter().map(|(link, _)| *link).collect();
        let bytes = core::file_node(&plain);
        require(core::sha256(&bytes) == hash, "the node over these children does not have the hash given for it");
        let full = children.len() == MAX_LINKS && links.last().is_some_and(|(_, full)| *full);
        nodes
            .put(&Node {
                hash,
                depth,
                full,
                size: plain.iter().map(|l| l.size).sum(),
                tsize: bytes.len() as u64 + plain.iter().map(|l| l.tsize).sum::<u64>(),
                refs: 1,
                releasing: false,
                children,
            })
            .unwrap();
        holds.put(&Hold { account: sender, codec: DAG_PB, hash }).unwrap();
    } else if holds.get_index_pk().get(&hold_key(sender, &me)).is_none() {
        add_ref(&me);
        holds.put(&Hold { account: sender, codec: DAG_PB, hash }).unwrap();
    }
}

/// A stored block as a link sees it, without counting a holder.
fn peek(cid: &Cid) -> Option<Block> {
    if cid.is_raw() {
        let chunk = ChunkTable::read().get_index_pk().get(&cid.digest)?;
        Some(Block { size: chunk.size as u64, tsize: chunk.size as u64, full: chunk.size as usize == CHUNK, children: 0, depth: 0 })
    } else {
        let node = NodeTable::read().get_index_pk().get(&cid.digest)?;
        Some(Block { size: node.size, tsize: node.tsize, full: node.full, children: node.children.len(), depth: node.depth })
    }
}

pub fn unhold(sender: AccountNumber, handles: Vec<String>) {
    require(handles.len() <= MAX_UNHOLD, "at most 256 in one action");
    for text in handles {
        let Some(cid) = Cid::parse(&text) else { fail("not a content id") };
        if take_hold(sender, &cid) {
            drop_ref(&cid);
        }
    }
    collect(INLINE_STEPS);
}

// ---- folders ----

fn folder_hash(folder: &Folder) -> Checksum256 {
    core::folder_hash(folder.count, &folder.sum)
}

fn get_folder(id: u64) -> Folder {
    match FolderTable::read().get_index_pk().get(&id) {
        Some(folder) => folder,
        None => fail("a folder's row is missing"),
    }
}

fn new_folder(owner: AccountNumber, count: u32, sum: Vec<u8>, access: u8) -> Folder {
    let table = SettingsTable::new();
    let mut s = settings();
    let folder = Folder { id: s.next_folder, owner, refs: 1, count, access, sum };
    s.next_folder += 1;
    table.put(&s).unwrap();
    FolderTable::new().put(&folder).unwrap();
    folder
}

fn entry_cid(entry: &Entry) -> Cid {
    match Cid::from_bytes(&entry.handle) {
        Some(cid) => cid,
        None => fail("an entry's handle is not a content id"),
    }
}

/// The hash of an entry as its folder's sum has it.
fn entry_hash(entry: &Entry) -> Checksum256 {
    if entry.kind == FILE {
        core::file_entry_hash(&entry.name, &entry_cid(entry), entry.size, &entry.content_type, &entry.encoding)
    } else {
        core::folder_entry_hash(&entry.name, &folder_hash(&get_folder(entry.child)))
    }
}

/// One more name for what the entry names.
fn take_target(entry: &Entry) {
    if entry.kind == FILE {
        require(add_ref(&entry_cid(entry)).is_some(), "the file is not stored");
    } else {
        let folders = FolderTable::new();
        let mut child = get_folder(entry.child);
        child.refs += 1;
        folders.put(&child).unwrap();
    }
}

/// One name fewer for what the entry names.
fn drop_target(entry: &Entry) {
    if entry.kind == FILE {
        drop_ref(&entry_cid(entry));
    } else {
        drop_folder_ref(entry.child);
    }
}

/// A shared folder's own copy, for the one name that is about to change
/// it: its entries (at most 512) are copied, and what they name has one
/// more name each. The shared folder keeps its other names.
fn own_copy(owner: AccountNumber, mut shared: Folder) -> Folder {
    let entries = EntryTable::new();
    let copy = new_folder(owner, shared.count, shared.sum.clone(), shared.access);
    let rows: Vec<Entry> = entries.get_index_pk().range((shared.id, String::new())..(shared.id + 1, String::new())).collect();
    for mut entry in rows {
        take_target(&entry);
        entry.folder = copy.id;
        entries.put(&entry).unwrap();
    }
    shared.refs -= 1;
    FolderTable::new().put(&shared).unwrap();
    copy
}

/// The folders from the account's top folder down a path, each the
/// account's own (not shared) and so free to change, with the entry that
/// names each one in the folder above it.
struct Walk {
    folders: Vec<Folder>,
    names: Vec<String>,
}

fn walk(owner: AccountNumber, names: &[&str]) -> Walk {
    let roots = RootTable::new();
    let entries = EntryTable::new();
    let mut top = match roots.get_index_pk().get(&owner) {
        Some(root) => get_folder(root.folder),
        None => {
            let folder = new_folder(owner, 0, vec![0; SUM_BYTES], 0);
            roots.put(&Root { account: owner, folder: folder.id }).unwrap();
            folder
        }
    };
    if top.refs > 1 {
        top = own_copy(owner, top);
        roots.put(&Root { account: owner, folder: top.id }).unwrap();
    }
    let mut out = Walk { folders: vec![top], names: Vec::new() };
    for name in names {
        let above = out.folders.last().unwrap().id;
        let Some(mut entry) = entries.get_index_pk().get(&(above, name.to_string())) else { fail(&format!("there is no folder {name}")) };
        require(entry.kind == FOLDER, &format!("{name} is a file, not a folder"));
        let mut folder = get_folder(entry.child);
        if folder.refs > 1 {
            folder = own_copy(owner, folder);
            // The entry's hash commits to the folder's hash, which the
            // copy has too: only the id it names changes.
            entry.child = folder.id;
            entries.put(&entry).unwrap();
        }
        out.folders.push(folder);
        out.names.push(name.to_string());
    }
    out
}

impl Walk {
    /// Changes the last folder with `change`, then carries its new hash
    /// up: each folder above has its entry for the one below taken out of
    /// its sum and put in again. One row written for each name of the path.
    fn change(mut self, change: impl FnOnce(&mut Folder)) {
        let folders = FolderTable::new();
        let last = self.folders.len() - 1;
        let mut before = folder_hash(&self.folders[last]);
        change(&mut self.folders[last]);
        folders.put(&self.folders[last]).unwrap();
        let mut after = folder_hash(&self.folders[last]);
        for i in (0..last).rev() {
            let above = &mut self.folders[i];
            let above_before = folder_hash(above);
            core::sum_apply(&mut above.sum, &core::folder_entry_hash(&self.names[i], &before), false);
            core::sum_apply(&mut above.sum, &core::folder_entry_hash(&self.names[i], &after), true);
            folders.put(above).unwrap();
            before = above_before;
            after = folder_hash(above);
        }
    }
}

fn insert(folder: &mut Folder, entry: &Entry) {
    require(folder.count < MAX_ENTRIES, "a folder holds at most 512 entries");
    EntryTable::new().put(entry).unwrap();
    folder.count += 1;
    core::sum_apply(&mut folder.sum, &entry_hash(entry), true);
}

fn take_out(folder: &mut Folder, entry: &Entry) {
    core::sum_apply(&mut folder.sum, &entry_hash(entry), false);
    EntryTable::new().erase(&(entry.folder, entry.name.clone()));
    folder.count -= 1;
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
    let Some(name) = names.pop() else { fail("the top folder itself cannot be named here") };
    (names, name)
}

/// The entry at a path, without changing anything: one read for each name.
fn find(owner: AccountNumber, names: &[&str]) -> Option<Entry> {
    let entries = EntryTable::read();
    let mut folder = RootTable::read().get_index_pk().get(&owner)?.folder;
    let mut found = None;
    for (i, name) in names.iter().enumerate() {
        let entry = entries.get_index_pk().get(&(folder, name.to_string()))?;
        if i + 1 < names.len() {
            if entry.kind != FOLDER {
                return None;
            }
            folder = entry.child;
        }
        found = Some(entry);
    }
    found
}

pub fn mkdir(sender: AccountNumber, path: &str) {
    let (above, name) = parent_and_name(path);
    let walk = walk(sender, &above);
    let folder = walk.folders.last().unwrap().id;
    require(EntryTable::read().get_index_pk().get(&(folder, name.to_string())).is_none(), "that name is taken");
    let child = new_folder(sender, 0, vec![0; SUM_BYTES], 0);
    let entry = Entry { folder, name: name.to_string(), kind: FOLDER, handle: Vec::new(), child: child.id, size: 0, content_type: String::new(), encoding: String::new() };
    walk.change(|folder| insert(folder, &entry));
    changed(sender, op::FOLDER_MADE, path, "", "", 0);
}

pub fn link(sender: AccountNumber, path: &str, handle: &str, content_type: String, encoding: String) {
    let (above, name) = parent_and_name(path);
    let Some(cid) = Cid::parse(handle) else { fail("not a content id") };
    require(content_type.len() <= TYPE_MAX && encoding.len() <= TYPE_MAX, "a content type or encoding is at most 127 bytes");
    // The file's holder is now this entry: the sender's own hold on an
    // upload passes to it.
    let block = if take_hold(sender, &cid) { peek(&cid) } else { add_ref(&cid) };
    let Some(block) = block else { fail("the file is not stored: put its chunks and make its nodes first") };
    require(cid.is_raw() || block.children >= 2, "that is a part of a file, not a file");
    let walk = walk(sender, &above);
    let folder = walk.folders.last().unwrap().id;
    let old = EntryTable::read().get_index_pk().get(&(folder, name.to_string()));
    require(old.as_ref().map_or(true, |old| old.kind == FILE), "that name is a folder");
    let entry = Entry { folder, name: name.to_string(), kind: FILE, handle: cid.to_bytes().to_vec(), child: 0, size: block.size, content_type, encoding };
    walk.change(|folder| {
        if let Some(old) = &old {
            take_out(folder, old);
        }
        insert(folder, &entry);
    });
    if let Some(old) = &old {
        drop_target(old);
        collect(INLINE_STEPS);
    }
    changed(sender, op::LINKED, path, "", handle, block.size);
}

/// A move or a copy: the target gets one more name, at `to`; a move then
/// takes the name at `from` away.
pub fn transfer(sender: AccountNumber, from: &str, to: &str, moving: bool) {
    let (from_above, from_name) = parent_and_name(from);
    let (to_above, to_name) = parent_and_name(to);
    let from_names = names_of(from);
    let to_names = names_of(to);
    require(from_names != to_names, "that is the same place");
    if moving {
        require(!to_names.starts_with(&from_names), "a folder cannot be moved into itself");
    }
    let Some(source) = find(sender, &from_names) else { fail("nothing is at that path") };
    // The new name is counted first: if the way to `to` passes through the
    // source, the source is then shared, and the way gets its own copy.
    take_target(&source);
    let walk_to = walk(sender, &to_above);
    let folder = walk_to.folders.last().unwrap().id;
    require(EntryTable::read().get_index_pk().get(&(folder, to_name.to_string())).is_none(), "that name is taken");
    let entry = Entry { folder, name: to_name.to_string(), ..source.clone() };
    walk_to.change(|folder| insert(folder, &entry));
    if moving {
        let walk_from = walk(sender, &from_above);
        let folder = walk_from.folders.last().unwrap().id;
        let Some(old) = EntryTable::read().get_index_pk().get(&(folder, from_name.to_string())) else { fail("nothing is at that path") };
        walk_from.change(|folder| take_out(folder, &old));
        drop_target(&old);
    }
    changed(sender, if moving { op::MOVED } else { op::COPIED }, from, to, "", source.size);
}

pub fn unpin(sender: AccountNumber, path: &str) {
    let (above, name) = parent_and_name(path);
    require(find(sender, &names_of(path)).is_some(), "nothing is at that path");
    let walk = walk(sender, &above);
    let folder = walk.folders.last().unwrap().id;
    let Some(old) = EntryTable::read().get_index_pk().get(&(folder, name.to_string())) else { fail("nothing is at that path") };
    walk.change(|folder| take_out(folder, &old));
    drop_target(&old);
    collect(INLINE_STEPS);
    changed(sender, op::UNPINNED, path, "", "", old.size);
}

// ---- releasing ----

/// Releases what waits, newest first, in at most `budget` steps (a step
/// is one row let go of or removed). Whether anything still waits.
pub fn collect(mut budget: u32) -> bool {
    let works = WorkTable::new();
    while budget > 0 {
        let Some(mut work) = works.get_index_pk().iter().next_back() else { return false };
        match work.kind {
            WORK_CHUNK => {
                let chunks = ChunkTable::new();
                // Taken back since it was put here: it stays.
                if let Some(chunk) = chunks.get_index_pk().get(&work.hash).filter(|chunk| chunk.refs == 0) {
                    // A write-only row is removed without being read.
                    let mode = if chunk.tier == core::REPLICATED { KvMode::Write } else { KvMode::ReadWrite };
                    psibase::kv_remove_bytes(&chunk_data(Wrapper::SERVICE, chunk.tier, mode), &work.hash);
                    chunks.erase(&work.hash);
                }
                works.erase(&work.seq);
                budget -= 1;
            }
            WORK_NODE => {
                let nodes = NodeTable::new();
                let Some(mut node) = nodes.get_index_pk().get(&work.hash) else {
                    works.erase(&work.seq);
                    budget -= 1;
                    continue;
                };
                // Taken back since it was put here (its release had not
                // begun): it stays, whole.
                if node.refs > 0 {
                    works.erase(&work.seq);
                    budget -= 1;
                    continue;
                }
                if !node.releasing {
                    node.releasing = true;
                    nodes.put(&node).unwrap();
                }
                // Its children are let go of one at a time; what that
                // leaves waiting is newer than this and is taken first.
                if (work.at as usize) < node.children.len() {
                    let child = node.children[work.at as usize];
                    work.at += 1;
                    works.put(&work).unwrap();
                    drop_ref(&if node.depth == 1 { Cid::raw(child) } else { Cid::node(child) });
                } else {
                    nodes.erase(&work.hash);
                    works.erase(&work.seq);
                }
                budget -= 1;
            }
            _ => {
                let entries = EntryTable::new();
                let next = entries.get_index_pk().range((work.folder, String::new())..(work.folder + 1, String::new())).next();
                match next {
                    Some(entry) => {
                        entries.erase(&(entry.folder, entry.name.clone()));
                        drop_target(&entry);
                    }
                    None => {
                        FolderTable::new().erase(&work.folder);
                        works.erase(&work.seq);
                    }
                }
                budget -= 1;
            }
        }
    }
    WorkTable::read().get_index_pk().iter().next().is_some()
}
