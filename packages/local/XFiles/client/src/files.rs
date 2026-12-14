//! THE ACCOUNT'S FILES AT A HOST, read and written in Rust (a terminal
//! view, a plugin with no page, or a page through its plugin:
//! `crate::page`), in this layout:
//!
//! - the root names ONE block: the list of files (`xfiles_wire::Tree`,
//!   pssz) sealed to the account under `context::TREE`;
//! - a file is its parts, in order, each one block. Unsealed: the part is
//!   the file's bytes (1 MiB a part, as the file's content id chunks
//!   them). Sealed: the part is AES-256-GCM of the plain piece under the
//!   file's own key, the nonce 8 zero bytes and the part's number (u32,
//!   big-endian), the label `x-files.part.v1` as the bound data; the key
//!   is kept beside the file, sealed to the account (`context::FILE_KEY`);
//! - `cid` is the content id of the PLAIN bytes (`unixfs-v1-2025`).
//!
//! A request from a plugin carries at most 1 MiB (`store::MAX_BLOCK`), so
//! a sealed part is `PART` bytes, and a block is read in ranges. A reader
//! opens each part by its number, whatever its size (a writer that could
//! send 1 MiB parts may). An UNSEALED file of more than
//! one block is not written from here (its parts must be the 1 MiB chunks
//! its content id names, and one does not fit a request): it is refused.
//!
//! TWO WRITERS: a change is one path set or removed in the list AS THE
//! HOST HOLDS IT. A root move refused because another device moved it
//! first is read again, the change made to that list, and asked again
//! (`store::TRIES`). Per path the last writer holds; every other path
//! stays as its writer left it.

use crate::api::{FileKey, HostFile};
use crate::store::{kind, Moved, Store, Transport, MAX_BLOCK, TRIES};
use crate::{open_keys, seal_keys, tree_open, tree_seal, Error, Result};
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use xfiles_wire as wire;

/// A chunk of a file's content id, and an unsealed part.
pub const CHUNK: usize = 1 << 20;
/// A sealed part as this code writes it (the block; its plain piece is 16
/// bytes less). The TS store's is `CHUNK`.
pub const PART: usize = 1_000_000;
const LABEL: &[u8] = b"x-files.part.v1";
/// What one ranged request asks of a block.
const PIECE: u64 = 786_432;

/// The most parts one file may have: its parts and the list's own blocks
/// go in one root update (`wire::live::ORDER_IDS`).
pub const MAX_PARTS: usize = wire::live::ORDER_IDS - 8;

/// The content id of a file's plain bytes from its chunks' digests, in
/// order (each chunk `CHUNK` bytes but the last): what `file_id` gives,
/// for a writer that never holds the file whole.
pub fn file_id_of(chunks: &[(ipfs_core::Digest, u32)]) -> String {
    if chunks.is_empty() {
        return file_id(&[]);
    }
    wire::cid_text(&ipfs_core::file_link(chunks).0.to_bytes())
}

/// The account has published no key roots: nothing can be sealed to it.
pub const NO_ROOTS: &str = "no-roots";
/// A file sealed for another key than this person's in this app.
pub const NO_VAULT: &str = "no-vault";

fn cipher(key: &[u8]) -> Result<Aes256Gcm> {
    Aes256Gcm::new_from_slice(key).map_err(|_| Error::new("a file's key is 32 bytes"))
}
fn nonce(index: usize) -> [u8; 12] {
    let mut nonce = [0u8; 12];
    nonce[8..].copy_from_slice(&(index as u32).to_be_bytes());
    nonce
}

/// Part `index` of a file, sealed under the file's key.
pub fn seal_part(key: &[u8], index: usize, plain: &[u8]) -> Result<Vec<u8>> {
    cipher(key)?
        .encrypt(
            Nonce::from_slice(&nonce(index)),
            Payload {
                msg: plain,
                aad: LABEL,
            },
        )
        .map_err(|_| Error::new("sealing a part"))
}

/// The plain piece of part `index`; refused where the block is not that
/// part of a file of this key.
pub fn open_part(key: &[u8], index: usize, block: &[u8]) -> Result<Vec<u8>> {
    cipher(key)?
        .decrypt(
            Nonce::from_slice(&nonce(index)),
            Payload {
                msg: block,
                aad: LABEL,
            },
        )
        .map_err(|_| Error::of(kind::NOT_VERIFIED, "a part that is not this file's"))
}

/// The content id of a file's plain bytes (text).
pub fn file_id(bytes: &[u8]) -> String {
    let chunks: Vec<(ipfs_core::Digest, u32)> = if bytes.is_empty() {
        vec![(ipfs_core::sha256(&[]), 0)]
    } else {
        bytes
            .chunks(CHUNK)
            .map(|c| (ipfs_core::sha256(c), c.len() as u32))
            .collect()
    };
    wire::cid_text(&ipfs_core::file_link(&chunks).0.to_bytes())
}

/// The files of the account in this app at one host.
pub struct Files<T: Transport> {
    pub store: Store<T>,
    /// The size of a sealed part written from here.
    pub part: usize,
    files: Vec<HostFile>,
    /// The folders shared whole, as the list has them.
    folders: Vec<wire::TreeFolder>,
    /// The list's own block.
    top: Vec<u8>,
    fresh: bool,
}

impl<T: Transport> Files<T> {
    pub fn new(store: Store<T>) -> Self {
        Files {
            store,
            part: PART,
            files: Vec::new(),
            folders: Vec::new(),
            top: Vec::new(),
            fresh: false,
        }
    }

    /// A block whole, read in ranges a request carries, checked to be the
    /// bytes its id names.
    async fn block(&self, cid: &[u8]) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        loop {
            let at = out.len() as u64;
            let (piece, size) = self.store.get_range(cid, at, at + PIECE - 1).await?;
            out.extend_from_slice(&piece);
            if out.len() as u64 >= size || piece.is_empty() {
                break;
            }
        }
        if wire::cid_bytes(0x55, &wire::sha256(&out)) != cid {
            return Err(Error::of(
                kind::NOT_VERIFIED,
                format!(
                    "{} answered bytes that are not the part asked for",
                    self.store.domain
                ),
            ));
        }
        Ok(out)
    }

    /// Reads the list as the host holds it now.
    pub async fn refresh(&mut self) -> Result<()> {
        let now = self.store.root().await?;
        (self.files, self.folders) = if now.root.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            let block = self.block(&now.root).await?;
            tree_open(block).await?.ok_or_else(|| {
                Error::of(
                    kind::NOT_VERIFIED,
                    format!(
                        "{} holds a list of files that is not this account's",
                        self.store.domain
                    ),
                )
            })?
        };
        self.top = now.root;
        self.fresh = true;
        Ok(())
    }

    /// The folders the account shared whole, each with its level.
    pub async fn folders(&mut self) -> Result<Vec<wire::TreeFolder>> {
        self.list().await?;
        Ok(self.folders.clone())
    }

    /// The files, in the order of their paths.
    pub async fn list(&mut self) -> Result<Vec<HostFile>> {
        if !self.fresh {
            self.refresh().await?;
        }
        Ok(self.files.clone())
    }

    async fn file(&mut self, path: &str) -> Result<HostFile> {
        self.list()
            .await?
            .into_iter()
            .find(|f| f.path == path)
            .ok_or_else(|| Error::new(format!("{path} is not at {}", self.store.domain)))
    }

    async fn key_of(&self, file: &HostFile) -> Result<Option<Vec<u8>>> {
        if file.sealed_key.is_empty() {
            return Ok(None);
        }
        match open_keys(vec![file.sealed_key.clone()]).await?.pop() {
            Some(key) if key.len() == 32 => Ok(Some(key)),
            _ => Err(Error::of(
                NO_VAULT,
                format!(
                    "{} was sealed for another key than this person's",
                    file.path
                ),
            )),
        }
    }

    /// A file's plain bytes, whole, checked against its content id.
    pub async fn read(&mut self, path: &str) -> Result<Vec<u8>> {
        let file = self.file(path).await?;
        let key = self.key_of(&file).await?;
        let mut out = Vec::with_capacity(file.size as usize);
        for (index, part) in file.parts.iter().enumerate() {
            let block = self.block(part).await?;
            out.extend(match &key {
                Some(key) => open_part(key, index, &block)?,
                None => block,
            });
        }
        if out.len() as u64 != file.size || file_id(&out) != file.cid {
            return Err(Error::of(
                kind::NOT_VERIFIED,
                format!(
                    "{path}: what {} holds is not the file its list names",
                    self.store.domain
                ),
            ));
        }
        Ok(out)
    }

    /// The plain bytes of part `index` of a file, the block checked
    /// against its id and opened where the file is sealed.
    pub async fn part(&mut self, path: &str, index: usize) -> Result<Vec<u8>> {
        let file = self.file(path).await?;
        let id = file
            .parts
            .get(index)
            .ok_or_else(|| Error::new(format!("{path} has {} parts", file.parts.len())))?;
        let block = self.block(id).await?;
        match self.key_of(&file).await? {
            Some(key) => open_part(&key, index, &block),
            None => Ok(block),
        }
    }

    /// Bytes `first..=last` of a file: only the parts that hold them are
    /// fetched and opened. (The size of a part is asked of the first:
    /// every part but the last is of that size, whoever wrote the file.)
    pub async fn read_range(&mut self, path: &str, first: u64, last: u64) -> Result<Vec<u8>> {
        let file = self.file(path).await?;
        let last = last.min(file.size.saturating_sub(1));
        if file.size == 0 || first > last {
            return Ok(Vec::new());
        }
        let key = self.key_of(&file).await?;
        let (_, block_size) = self.store.get_range(&file.parts[0], 0, 0).await?;
        let unit = block_size
            .saturating_sub(if key.is_some() { 16 } else { 0 })
            .max(1);
        let mut out = Vec::with_capacity((last - first + 1) as usize);
        for index in (first / unit)..=(last / unit).min(file.parts.len() as u64 - 1) {
            let block = self.block(&file.parts[index as usize]).await?;
            let plain = match &key {
                Some(key) => open_part(key, index as usize, &block)?,
                None => block,
            };
            let start = index * unit;
            let from = first.saturating_sub(start) as usize;
            let to = ((last - start + 1) as usize).min(plain.len());
            out.extend_from_slice(plain.get(from..to).unwrap_or_default());
        }
        Ok(out)
    }

    /// Stores a file sealed to the account (`sealed`) or as it is, and
    /// names it in the list. `now_ms`: the time written beside it.
    pub async fn write(
        &mut self,
        path: &str,
        bytes: &[u8],
        sealed: bool,
        now_ms: u64,
    ) -> Result<HostFile> {
        let key = if sealed {
            Some(
                seal_keys(1)
                    .await?
                    .and_then(|mut keys| keys.pop())
                    .ok_or_else(|| {
                        Error::of(NO_ROOTS, "this account has published no key roots")
                    })?,
            )
        } else {
            None
        };
        self.write_with(path, bytes, key.as_ref(), now_ms).await
    }

    /// `write`, with the file's key given (a fresh key for every file: a
    /// key never seals two different files).
    pub async fn write_with(
        &mut self,
        path: &str,
        bytes: &[u8],
        key: Option<&FileKey>,
        now_ms: u64,
    ) -> Result<HostFile> {
        let blocks: Vec<Vec<u8>> = match key {
            Some(key) => bytes.chunks(self.part.clamp(17, MAX_BLOCK) - 16).enumerate().map(|(index, piece)| seal_part(&key.key, index, piece)).collect::<Result<_>>()?,
            None if bytes.len() > MAX_BLOCK => return Err(Error::new("from here a file kept unsealed is at most one block (1,040,000 bytes): seal it, or store it from the page")),
            None => bytes.chunks(CHUNK).map(<[u8]>::to_vec).collect(),
        };
        let file = HostFile {
            path: path.to_string(),
            size: bytes.len() as u64,
            cid: file_id(bytes),
            sealed_key: key.map(|k| k.sealed.clone()).unwrap_or_default(),
            parts: self.put_all(&blocks).await?,
            time_ms: now_ms,
            // (Who the path is shared with stays as the list has it: `change`.)
            read: 0,
            readers: Vec::new(),
        };
        match self.change(path, Some(file.clone())).await {
            // The host no longer keeps a part (the write took longer than the host's window): all are stored
            // again, which counts their time anew, and the list is signed again. Once.
            Err(error) if crate::store::word(&error) == kind::NOT_STORED => {
                self.put_all(&blocks).await?;
                self.change(path, Some(file.clone())).await?;
            }
            other => other?,
        }
        Ok(file)
    }

    /// (A part of a write that does not finish is stored and never named:
    /// the host frees it at its time, and nobody has to come back for it.)
    async fn put_all(&self, blocks: &[Vec<u8>]) -> Result<Vec<Vec<u8>>> {
        let mut parts = Vec::with_capacity(blocks.len());
        for block in blocks {
            parts.push(self.store.put(block).await?);
        }
        Ok(parts)
    }

    /// Names in the list a file whose blocks are at the host already: an
    /// upload gone on from, or A COPY (the owner: "copying ... should be
    /// just a pin ... and a name given in files db"): blocks this account
    /// never sent are pinned for it by the root update where it may read
    /// them at this host, with no bytes moved; where it may not, or they
    /// are at another host, the failure is `not-stored` and the caller
    /// fetches and stores them.
    pub async fn name(&mut self, file: HostFile) -> Result<()> {
        let path = file.path.clone();
        self.change(&path, Some(file)).await
    }

    /// The file is no longer in the list, and its blocks are deleted.
    pub async fn remove(&mut self, path: &str) -> Result<()> {
        self.change(path, None).await
    }

    /// ONE PATH BECOMES `file` (None: it is gone), whatever another
    /// device wrote meanwhile. THE UPDATE ITSELF SAYS WHAT IS KEPT: it
    /// adopts what the new list names that the one before did not (the
    /// file's parts, the list's own block) and releases the reverse, so
    /// the parts of a file deleted or replaced are gone with the move.
    ///
    /// WHO THE PATH IS SHARED WITH STAYS: a file put where a shared file
    /// was is shared the same, and its new blocks are adopted WITH that
    /// level, in the one update (`RootOrder::share`): readers of the file
    /// are never refused a block the root names. A NEW PATH IN A FOLDER
    /// THE ACCOUNT SHARED WHOLE takes that folder's level (the nearest
    /// one above it, `wire::folder_of`), in the same way and the same
    /// update. Any other new path is the owner's alone, whatever `file`
    /// says. Only `share` changes a level.
    async fn change(&mut self, path: &str, file: Option<HostFile>) -> Result<()> {
        for _ in 0..TRIES {
            let mut files = self.list().await?;
            let before = crate::named(&files, &self.top);
            let old = files
                .iter()
                .position(|f| f.path == path)
                .map(|at| files.remove(at));
            if file.is_none() && old.is_none() {
                return Ok(());
            }
            let mut folders = self.folders.clone();
            let (read, readers) = match (&old, wire::folder_of(&folders, path)) {
                (Some(old), _) => (old.read, old.readers.clone()),
                (None, Some(folder)) => (folder.read, folder.readers.clone()),
                (None, None) => (0, Vec::new()),
            };
            files.extend(file.clone().map(|file| HostFile {
                read,
                readers,
                ..file
            }));
            files.sort_by(|a, b| a.path.cmp(&b.path));
            // (A folder is its files: with the last of them gone there is none, and nothing to remember of it.)
            folders.retain(|folder| files.iter().any(|f| wire::is_under(&f.path, &folder.path)));
            match self.settle(files, folders, &before, path).await? {
                Step::Taken => return Ok(()),
                // Another device moved the root first: its list is read, and the change made to that. (This
                // try's list block was stored and is not adopted: the host frees it at its time.)
                Step::Stale => self.fresh = false,
                // A large file in the place of a large file is more than one update carries: the old one goes
                // first (a root of its own), then this one is named.
                Step::TooMany if old.is_some() && file.is_some() => {
                    self.fresh = true;
                    Box::pin(self.change(path, None)).await?;
                }
                Step::TooMany => return Err(too_many()),
            }
        }
        Err(self.busy())
    }

    fn busy(&self) -> Error {
        Error::of(
            kind::BUSY,
            format!(
                "{}: the list of files kept changing on other devices",
                self.store.domain
            ),
        )
    }

    /// THE LIST BECOMES `files`: sealed, stored, and the root moved to it
    /// with what that adopts and releases against `before` (what the list
    /// this store read names), each adopted block with its file's level.
    async fn settle(
        &mut self,
        files: Vec<HostFile>,
        folders: Vec<wire::TreeFolder>,
        before: &[Vec<u8>],
        path: &str,
    ) -> Result<Step> {
        let sealed = tree_seal(files.clone(), folders.clone())
            .await?
            .ok_or_else(|| Error::of(NO_ROOTS, "this account has published no key roots"))?;
        let top = self.store.put(&sealed).await?;
        let after = crate::named(&files, &top);
        let (adopt, release) = wire::live::delta(before, &after);
        if adopt.len() + release.len() > wire::live::ORDER_IDS {
            return Ok(Step::TooMany);
        }
        let shares = crate::shares(&files, &after)?;
        let (bytes, count) = (files.iter().map(|f| f.size).sum(), files.len() as u32);
        let mut moved = self
            .store
            .move_root(&top, bytes, count, &adopt, &release, &shares)
            .await?;
        if matches!(moved, Moved::Mismatch) {
            // This device's picture of what the host keeps live was wrong: once, against the host's own.
            moved = self
                .store
                .move_root_to(&top, bytes, count, &after, &shares)
                .await?;
        }
        match moved {
            Moved::Stale => Ok(Step::Stale),
            Moved::Taken(_) => {
                self.files = files;
                self.folders = folders;
                self.top = top;
                Ok(Step::Taken)
            }
            Moved::NotStored(_) => Err(Error::of(
                kind::NOT_STORED,
                format!(
                    "{} does not keep a block of {path} for you: it is stored (again) first",
                    self.store.domain
                ),
            )),
            Moved::Mismatch => Err(Error::of(
                kind::NOT_VERIFIED,
                format!(
                    "{} does not keep the blocks its own list says it keeps",
                    self.store.domain
                ),
            )),
        }
    }

    /// WHO MAY READ a file, or every file of a folder (`path`: the file's
    /// path, or a folder's with no `/` after it). `read`: 0, the owner
    /// alone; otherwise a level of `wire::read`, `readers` for the list.
    /// How many files it is said of.
    ///
    /// THE HOST KNOWS NO FILE, only blocks, each with its own level. So
    /// the level is given to EVERY BLOCK the files name (parts, and an
    /// unsealed file's own id's block), in permission orders of at most
    /// 2,048 blocks, AND WRITTEN IN THE LIST, which is what carries it to
    /// the blocks of a file changed later (`change`). A block of two
    /// files (the same bytes at two paths) has the more open of their
    /// levels.
    ///
    /// IN WHICH ORDER. Opening: the list first, then the blocks (cut
    /// between the two, the list says more than the host gives; saying it
    /// again finishes it). Closing (`read` 0): the blocks first, then the
    /// list (cut between, nobody reads what the list still calls shared).
    /// Never the other way about: the list never says a file is the
    /// owner's alone while the host still gives it out.
    ///
    /// A FOLDER SHARED WHOLE IS REMEMBERED IN THE LIST with its level
    /// (`wire::TreeFolder`), and a file put into it later is adopted with
    /// that level by its own root update (`change`). Sharing a folder
    /// replaces what was remembered of the folders inside it; sharing it
    /// with nobody forgets it. A FILE's own level, said after the
    /// folder's, stays the file's.
    pub async fn share(&mut self, path: &str, read: u8, readers: &[String]) -> Result<u32> {
        if let Some(fault) = crate::level_fault(read, readers) {
            return Err(Error::new(fault));
        }
        let mut readers = readers.to_vec();
        readers.sort();
        readers.dedup();
        for _ in 0..TRIES {
            let mut files = self.list().await?;
            let before = crate::named(&files, &self.top);
            let (mut hit, mut changed) = (Vec::new(), false);
            for file in files.iter_mut().filter(|f| wire::is_under(&f.path, path)) {
                if file.read != read || file.readers != readers {
                    changed = true;
                    file.read = read;
                    file.readers = readers.clone();
                }
                hit.push(file.clone());
            }
            if hit.is_empty() {
                return Err(Error::new(format!(
                    "{path} is not at {}",
                    self.store.domain
                )));
            }
            // A folder (anything but one file of exactly this path): remembered, for the files put in it later.
            let mut folders = self.folders.clone();
            folders.retain(|folder| !wire::is_under(&folder.path, path));
            if read != 0 && hit.iter().any(|f| f.path != path) {
                folders.push(wire::TreeFolder {
                    path: path.to_string(),
                    read,
                    readers: readers.clone(),
                });
                folders.sort_by(|a, b| a.path.cmp(&b.path));
            }
            changed |= folders != self.folders;
            // What each of their blocks is to be, by the whole list as it will be.
            let ids = crate::named(&hit, &[]);
            let mut open = crate::shares(&files, &ids)?;
            let said: Vec<&Vec<u8>> = open.iter().flat_map(|share| &share.cids).collect();
            let alone: Vec<Vec<u8>> = ids
                .iter()
                .filter(|id| !said.contains(id))
                .cloned()
                .collect();
            if !alone.is_empty() {
                open.push(wire::Share {
                    read: wire::read::LIST,
                    readers: Vec::new(),
                    cids: alone,
                });
            }
            let closing = read == 0;
            if closing && !self.permit_all(&open).await? {
                self.fresh = false;
                continue;
            }
            if changed {
                match self.settle(files, folders, &before, path).await? {
                    Step::Taken => {}
                    Step::Stale => {
                        self.fresh = false;
                        continue;
                    }
                    Step::TooMany => return Err(too_many()),
                }
            }
            if !closing && !self.permit_all(&open).await? {
                self.fresh = false;
                continue;
            }
            return Ok(hit.len() as u32);
        }
        Err(self.busy())
    }

    async fn permit_all(&mut self, shares: &[wire::Share]) -> Result<bool> {
        for share in shares {
            if !self
                .store
                .permit(&share.cids, share.read, &share.readers)
                .await?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

enum Step {
    Taken,
    Stale,
    TooMany,
}

fn too_many() -> Error {
    Error::of(
        wire::state::TOO_MANY,
        "at most 2,048 blocks are adopted and released in one root update: a larger change goes in several",
    )
}

/// The files `path` names: the file itself, or every file of the folder.
pub fn under<'a>(files: &'a [HostFile], path: &str) -> Vec<&'a HostFile> {
    files
        .iter()
        .filter(|f| wire::is_under(&f.path, path))
        .collect()
}
