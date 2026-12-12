//! Folders and files under their content ids: fetched from a source,
//! hashed, and only then kept or given to anyone.
//!
//! A content id is the hash of what it names (`packages/user/Ipfs/FORMAT.md`,
//! the IPFS profile `unixfs-v1-2025`; the code is `ipfs-core`'s):
//!
//! * a chunk: SHA-256 of its bytes;
//! * a file of more than one chunk: the id of the root of the tree
//!   `ipfs_core::build_tree` makes over its chunks' hashes and sizes;
//! * a folder: SHA-256 of the directory node `ipfs_core::folder_node`
//!   writes for its entries (name, id and size of each).
//!
//! So what a source says is never taken on its word: its answer either
//! hashes to the id that was asked for or is dropped. Whether an entry is
//! a file or a folder is the source's word in a listing and is settled the
//! same way: its content is fetched as what the listing says it is, and
//! must hash to its id as that.

use crate::store::Store;
use crate::Refused;
use ipfs_core::{Cid, Digest, Entry};

/// Where blocks come from: a provider's Files service
/// ([`crate::provider`]), or a test.
pub trait Source: Send + Sync {
    /// Who this is, for a message.
    fn name(&self) -> String;
    /// The bytes of the chunk with this id.
    fn chunk(&self, cid: &Cid) -> Result<Vec<u8>, String>;
    /// The entries of the folder with this id.
    fn folder(&self, cid: &Cid) -> Result<Vec<Entry>, String>;
    /// The hash and size of each chunk of the file with this id, in order.
    fn file(&self, cid: &Cid) -> Result<Vec<(Digest, u32)>, String>;
}

/// The chunks of a file of more than one, as kept.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct ChunkRef {
    digest: Digest,
    size: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
struct FileChunks {
    chunks: Vec<ChunkRef>,
}

pub fn check_chunk(digest: &Digest, bytes: &[u8]) -> bool {
    bytes.len() <= ipfs_core::CHUNK && ipfs_core::sha256(bytes) == *digest
}

/// Whether `entries` are the folder `digest` names: a folder the store
/// would hold (`ipfs_core::folder_fault`), whose node hashes to the id.
pub fn check_folder(digest: &Digest, entries: &[Entry]) -> bool {
    ipfs_core::folder_fault(entries).is_none() && ipfs_core::folder_id(entries).0 == Cid::node(*digest)
}

/// Whether `chunks` are those of the file `cid` names: more than one,
/// each full but the last, and the tree over them has that root.
pub fn check_file(cid: &Cid, chunks: &[(Digest, u32)]) -> bool {
    let Some(((_, last), full)) = chunks.split_last() else { return false };
    chunks.len() > 1
        && full.iter().all(|(_, size)| *size as usize == ipfs_core::CHUNK)
        && (1..=ipfs_core::CHUNK).contains(&(*last as usize))
        && ipfs_core::build_tree(chunks).0 == *cid
}

pub struct Content {
    store: Store,
    sources: Vec<Box<dyn Source>>,
}

fn not_published(what: &str, id: &Cid, source: &str) -> Refused {
    Refused(format!("{source} sent {what} for {id} that is not what the network published. It was not used."))
}

impl Content {
    pub fn new(store: Store, sources: Vec<Box<dyn Source>>) -> Content {
        Content { store, sources }
    }

    /// From the store if it holds a copy that checks, else from the
    /// sources in order: the first answer that checks is kept and given.
    fn get<T>(
        &self,
        id: &Cid,
        name: &str,
        what: &str,
        kept: impl Fn(&[u8]) -> Option<T>,
        fetch: impl Fn(&dyn Source) -> Result<T, String>,
        check: impl Fn(&T) -> bool,
        keep: impl Fn(&T) -> Vec<u8>,
    ) -> Result<T, Refused> {
        if let Some(bytes) = self.store.get(name) {
            match kept(&bytes).filter(|value| check(value)) {
                Some(value) => return Ok(value),
                // Damaged where it was kept: dropped, and asked for again.
                None => self.store.remove(name),
            }
        }
        let mut last = Refused(format!("no provider to ask for {id}"));
        for source in &self.sources {
            match fetch(source.as_ref()) {
                Ok(value) if check(&value) => {
                    self.store.put(name, &keep(&value));
                    return Ok(value);
                }
                Ok(_) => last = not_published(what, id, &source.name()),
                Err(why) => last = Refused(format!("{} did not give {what} for {id}: {why}", source.name())),
            }
        }
        Err(last)
    }

    pub fn chunk(&self, digest: &Digest) -> Result<Vec<u8>, Refused> {
        let cid = Cid::raw(*digest);
        self.get(&cid, &cid.to_string(), "bytes", |bytes| Some(bytes.to_vec()), |source| source.chunk(&cid), |bytes| check_chunk(digest, bytes), |bytes| bytes.clone())
    }

    pub fn folder(&self, digest: &Digest) -> Result<Vec<Entry>, Refused> {
        let cid = Cid::node(*digest);
        self.get(
            &cid,
            &format!("{cid}.folder"),
            "a folder",
            // (An empty folder packs to nothing.)
            |bytes| Some(if bytes.is_empty() { Vec::new() } else { ipfs_core::folder_unpack(bytes) }),
            |source| source.folder(&cid),
            |entries| check_folder(digest, entries),
            |entries| if entries.is_empty() { Vec::new() } else { ipfs_core::folder_pack(entries) },
        )
    }

    /// The chunks of a file of more than one chunk.
    pub fn file(&self, cid: &Cid) -> Result<Vec<(Digest, u32)>, Refused> {
        self.get(
            cid,
            &format!("{cid}.file"),
            "a file's chunks",
            |bytes| psio::from_pssz::<FileChunks>(bytes).ok().map(|kept| kept.chunks.into_iter().map(|c| (c.digest, c.size)).collect()),
            |source| source.file(cid),
            |chunks: &Vec<(Digest, u32)>| check_file(cid, chunks),
            |chunks| psio::to_pssz(&FileChunks { chunks: chunks.iter().map(|(digest, size)| ChunkRef { digest: *digest, size: *size }).collect() }),
        )
    }

    /// Whether a chunk is held (no network, nothing hashed).
    pub fn holds_chunk(&self, digest: &Digest) -> bool {
        self.store.has(&Cid::raw(*digest).to_string())
    }
}
