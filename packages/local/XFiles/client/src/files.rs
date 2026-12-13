//! THE ACCOUNT'S FILES AT A HOST, read and written in Rust (a terminal
//! view, a plugin with no page) IN THE LAYOUT THE TS STORE WRITES
//! (`../stores/src/host-store.ts`), so that either reads what the other
//! wrote:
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
//! WHAT DIFFERS, and why it does not matter to a reader: a request from a
//! plugin carries at most 1 MiB (`store::MAX_BLOCK`), so parts written
//! here are `PART` bytes sealed where the TS store's are 1 MiB, and a
//! block of 1 MiB is read in two ranges. A reader of either opens each
//! part by its number, whatever its size. An UNSEALED file of more than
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
        self.files = if now.root.is_empty() {
            Vec::new()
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
        // What waits to be dropped is looked at again against THIS list: whatever it names stays.
        let files = &self.files;
        self.store.garbage.retain(|cid| {
            *cid != now.root
                && !files.iter().any(|f| {
                    f.parts.contains(cid) || wire::cid_from_text(&f.cid).as_ref() == Some(cid)
                })
        });
        self.top = now.root;
        self.fresh = true;
        let _ = self.store.flush().await;
        Ok(())
    }

    /// THE SWEEP (`Store::sweep`) for an account's files: reads the list
    /// as the host holds it, and drops what the host keeps that neither
    /// the list nor any file of it names, less what is not a sweep's to
    /// take. How many blocks went. At open or when idle
    /// (`wire::sweep::due`), never while a file is being written from
    /// this device: a part stored and not yet named is safe for 24 hours
    /// and no longer.
    pub async fn sweep(&mut self) -> Result<u32> {
        for _ in 0..TRIES {
            self.refresh().await?;
            let mut named: Vec<Vec<u8>> = self
                .files
                .iter()
                .flat_map(|file| {
                    // (Its parts, and the block of its own id where it has one.)
                    file.parts
                        .iter()
                        .cloned()
                        .chain(wire::cid_from_text(&file.cid))
                })
                .collect();
            if !self.top.is_empty() {
                named.push(self.top.clone());
            }
            if let Some(gone) = self.store.sweep(&named).await? {
                return Ok(gone);
            }
        }
        Err(Error::of(
            kind::BUSY,
            "the root kept moving: nothing more was swept",
        ))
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
        let mut parts = Vec::with_capacity(blocks.len());
        for block in &blocks {
            match self.store.put(block).await {
                Ok(cid) => parts.push(cid),
                Err(error) => {
                    // Nothing of a write that did not finish is kept (unless a file names the same part).
                    let named: Vec<&Vec<u8>> = self.files.iter().flat_map(|f| &f.parts).collect();
                    parts.retain(|part| !named.contains(&part));
                    let _ = self.store.delete(&parts).await;
                    return Err(error);
                }
            }
        }
        let file = HostFile {
            path: path.to_string(),
            size: bytes.len() as u64,
            cid: file_id(bytes),
            sealed_key: key.map(|k| k.sealed.clone()).unwrap_or_default(),
            parts,
            time_ms: now_ms,
        };
        match self.change(path, Some(file.clone())).await {
            Ok(()) => Ok(file),
            Err(error) => {
                let named: Vec<&Vec<u8>> = self.files.iter().flat_map(|f| &f.parts).collect();
                let left: Vec<Vec<u8>> = file
                    .parts
                    .into_iter()
                    .filter(|part| !named.contains(&part))
                    .collect();
                let _ = self.store.delete(&left).await;
                Err(error)
            }
        }
    }

    /// Names in the list a file whose blocks are at the host already (a
    /// copy made host-side, an upload gone on from).
    pub async fn name(&mut self, file: HostFile) -> Result<()> {
        let path = file.path.clone();
        self.change(&path, Some(file)).await
    }

    /// The file is no longer in the list, and its blocks are deleted.
    pub async fn remove(&mut self, path: &str) -> Result<()> {
        self.change(path, None).await
    }

    /// ONE PATH BECOMES `file` (None: it is gone), whatever another
    /// device wrote meanwhile.
    async fn change(&mut self, path: &str, file: Option<HostFile>) -> Result<()> {
        for _ in 0..TRIES {
            let mut files = self.list().await?;
            let old = files
                .iter()
                .position(|f| f.path == path)
                .map(|at| files.remove(at));
            if file.is_none() && old.is_none() {
                return Ok(());
            }
            files.extend(file.clone());
            files.sort_by(|a, b| a.path.cmp(&b.path));
            let sealed = tree_seal(files.clone())
                .await?
                .ok_or_else(|| Error::of(NO_ROOTS, "this account has published no key roots"))?;
            let top = self.store.put(&sealed).await?;
            match self
                .store
                .move_root(&top, files.iter().map(|f| f.size).sum(), files.len() as u32)
                .await
            {
                Err(error) => {
                    let _ = self.store.delete(std::slice::from_ref(&top)).await;
                    return Err(error);
                }
                Ok(Moved::Stale) => {
                    // Another device moved the root first: its list is read, and the change made to that.
                    let _ = self.store.delete(std::slice::from_ref(&top)).await;
                    self.fresh = false;
                }
                Ok(Moved::Taken(_)) => {
                    // What the new list no longer names: the list before, and the parts of the file replaced.
                    let mut gone: Vec<Vec<u8>> = old.map(|f| f.parts).unwrap_or_default();
                    gone.retain(|part| !files.iter().any(|f| f.parts.contains(part)));
                    if !self.top.is_empty() && self.top != top {
                        gone.push(self.top.clone());
                    }
                    let _ = self.store.delete(&gone).await;
                    self.files = files;
                    self.top = top;
                    return Ok(());
                }
            }
        }
        Err(Error::of(
            kind::BUSY,
            format!(
                "{}: the list of files kept changing on other devices",
                self.store.domain
            ),
        ))
    }
}
