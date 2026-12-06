//! `ipfs`: the file store on chain (gofractally/psibase#2431, #2430;
//! `../FORMAT.md` has the format).
//!
//! - A CHUNK is a row keyed by the sha-256 of its bytes, checked when it
//!   arrives. Its bytes are a row of their own (the raw bytes and nothing
//!   else), so counting a reference never rewrites them and a reply can be
//!   made of those rows as they are.
//! - A FILE is a chunk, or a tree of nodes over chunks; its handle is the
//!   content id the IPFS tools compute for its bytes. A node is made by
//!   this service from its children's hashes, so a node's hash is true by
//!   construction, and only the one shape the IPFS tools produce is made.
//! - A FOLDER is a row with an id; its entries are rows keyed (folder,
//!   name). An entry names a file by handle (with its size, content type
//!   and encoding) or a child folder. Copying a folder is one entry: both
//!   names share the folder until one changes, and then only the folders
//!   on the changed path are copied.
//! - Everything is counted: a chunk by the nodes, entries and uploaders
//!   that hold it, a node likewise, a folder by the entries (or the
//!   account's top row) that name it. What nothing holds is released, in
//!   steps of bounded size: `collect`.
//!
//! THE INVARIANT (this is the tier every node holds by consensus: what a
//! folder names is there): if an entry names a file, every node and every
//! chunk of that file is stored. A count reaches zero only when nothing
//! names the thing; what waits to be released is looked at again when its
//! turn comes and is kept if something took it back meanwhile; a node
//! whose release has begun can be named by nothing. So a file that is
//! named and not whole is a fault of this service, and its queries say so
//! loudly; "no such content" is only ever said of an id or a path that
//! nothing names.
//!
//! ONLY THE ACCOUNT ITSELF CHANGES ITS FILES: every action that takes a
//! path works in the sender's own top folder, and there is no way to name
//! another account's.

#![allow(non_snake_case)]

pub mod store;
pub use ipfs_core as core;

/// What kind of entry: a file, or a folder.
pub const FILE: u8 = 0;
pub const FOLDER: u8 = 1;

/// What is waiting to be released (`Work::kind`).
pub const WORK_CHUNK: u8 = 0;
pub const WORK_NODE: u8 = 1;
pub const WORK_FOLDER: u8 = 2;

/// The steps of releasing an `unpin` or `unhold` does itself, so that an
/// ordinary file is gone (and its storage refunded to the account that
/// unpinned it) in the same transaction. What is left waits for `collect`.
pub const INLINE_STEPS: u32 = 400;
/// The most steps one `collect` takes.
pub const MAX_STEPS: u32 = 2000;
/// The most handles one `unhold` takes.
pub const MAX_UNHOLD: usize = 256;

/// The history event's `op`.
pub mod op {
    pub const LINKED: u8 = 0;
    pub const FOLDER_MADE: u8 = 1;
    pub const MOVED: u8 = 2;
    pub const COPIED: u8 = 3;
    pub const UNPINNED: u8 = 4;
}

/// The index of the UI event "this account's files changed": its data is
/// the account (u64, little-endian). It goes to that account only.
pub const UI_FILES_CHANGED: u8 = 0;

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};

    /// The counters: one row.
    #[table(name = "SettingsTable", index = 0)]
    #[derive(Debug, Default, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Settings {
        /// The id the next folder gets.
        pub next_folder: u64,
        /// The number the next piece of waiting work gets.
        pub next_work: u64,
    }
    impl Settings {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A chunk: at most 1,048,576 bytes, keyed by their sha-256. The bytes
    /// are not in this row: they are the value of the key `hash` under
    /// `(ipfs, CHUNK_DATA)`.
    #[table(name = "ChunkTable", index = 1)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Chunk {
        #[primary_key]
        pub hash: Checksum256,
        pub size: u32,
        /// The nodes, entries and uploaders that hold it. 0: it waits to
        /// be released, and is as good as absent.
        pub refs: u32,
        /// Where its bytes are: 0 objective (`(ipfs, CHUNK_DATA)` in the
        /// service database), 1 replicated (the same key in the
        /// write-only database, which no transaction can read).
        pub tier: u8,
    }

    /// A node of a file's tree: the hashes of its children in order.
    /// `depth` 1: they are chunks; deeper: nodes of the depth below.
    #[table(name = "NodeTable", index = 2)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Node {
        /// The sha-256 of the node's dag-pb bytes.
        #[primary_key]
        pub hash: Checksum256,
        pub depth: u8,
        /// It has 174 children and every one is full: only then may
        /// another node follow it under the same parent.
        pub full: bool,
        /// The bytes of the file under it.
        pub size: u64,
        /// The bytes of every block under it, itself included.
        pub tsize: u64,
        /// The nodes, entries and uploaders that hold it. 0: it waits to
        /// be released; until that starts it is whole and may be taken back.
        pub refs: u32,
        /// Its release has started: some of its children were let go of.
        /// Nothing can name it any more; it is gone when its release ends.
        pub releasing: bool,
        pub children: Vec<Checksum256>,
    }

    /// An uploader's hold on a chunk or node that nothing of its own
    /// names yet: an upload in progress. Counted in `refs`.
    #[table(name = "HoldTable", index = 3)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Hold {
        pub account: AccountNumber,
        /// 0x55: a chunk; 0x70: a node.
        pub codec: u8,
        pub hash: Checksum256,
    }
    impl Hold {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u8, Checksum256) {
            (self.account, self.codec, self.hash)
        }
    }

    /// A folder.
    #[table(name = "FolderTable", index = 4)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Folder {
        #[primary_key]
        pub id: u64,
        /// The account that made it.
        pub owner: AccountNumber,
        /// The entries (and top rows) that name it. More than one: it is
        /// shared, and is copied before it is changed.
        pub refs: u32,
        /// How many entries it has.
        pub count: u32,
        /// Who may read it. 0: whoever the node lets reach the service.
        /// Nothing else is defined yet, and nothing reads this.
        pub access: u8,
        /// The running sum of its entries' hashes (2048 bytes): with
        /// `count`, what the folder's hash is made from.
        pub sum: Vec<u8>,
    }

    /// An entry of a folder.
    #[table(name = "EntryTable", index = 5)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Entry {
        pub folder: u64,
        pub name: String,
        /// 0: a file; 1: a folder.
        pub kind: u8,
        /// A file's handle: the 36 bytes of its content id. Empty for a folder.
        pub handle: Vec<u8>,
        /// A folder's id. 0 for a file.
        pub child: u64,
        /// A file's size in bytes. 0 for a folder.
        pub size: u64,
        pub content_type: String,
        pub encoding: String,
    }
    impl Entry {
        #[primary_key]
        fn pk(&self) -> (u64, String) {
            (self.folder, self.name.clone())
        }
    }

    /// An account's top folder.
    #[table(name = "RootTable", index = 6)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Root {
        #[primary_key]
        pub account: AccountNumber,
        pub folder: u64,
    }

    /// Something nothing holds any more, waiting to be released. The
    /// newest is taken first.
    #[table(name = "WorkTable", index = 7)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Work {
        #[primary_key]
        pub seq: u64,
        /// `WORK_*`
        pub kind: u8,
        pub hash: Checksum256,
        pub folder: u64,
        /// A node: how many of its children were let go already.
        pub at: u32,
    }

    /// The table index the chunks' bytes are under: `(ipfs, 100)`, key the
    /// 32 bytes of the hash, value the bytes.
    pub const CHUNK_DATA: u16 = 100;
}

/// A chunk as it is put: its bytes, and the hash they must have.
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct ChunkIn {
    pub hash: psibase::Checksum256,
    pub data: Vec<u8>,
}

#[psibase::service(name = "ipfs", tables = "tables")]
pub mod service {
    use crate::store;
    use crate::ChunkIn;
    use psibase::*;

    /// Stores chunks: at most 2 in one action, each at most 1,048,576 bytes
    /// and each refused unless its bytes hash to `hash`. A chunk the store
    /// has is not stored again. The sender holds each one until a node or
    /// a file of its own names it (`mkNode`, `link`) or it lets go (`unhold`).
    ///
    /// `tier` says where the bytes are kept: 0 objective (a transaction
    /// can read them: needed for anything a contract reads), 1 replicated
    /// (every node has them and serves them; no transaction can read
    /// them). The hash is checked here either way. A chunk that is
    /// replicated and is put as objective becomes objective; one that is
    /// objective stays so.
    #[action]
    fn putChunks(chunks: Vec<ChunkIn>, tier: u8) {
        store::put_chunks(get_sender(), chunks, tier);
    }

    /// Makes the node of a file's tree over `children` (hashes, in order):
    /// chunks if `depth` is 1, nodes of the depth below otherwise. Every
    /// child must be stored. The node's bytes are built here and must hash
    /// to `hash`. Only the shape the IPFS tools make is accepted: at most
    /// 174 children, and every child but the last full.
    #[action]
    fn mkNode(hash: Checksum256, depth: u8, children: Vec<Checksum256>) {
        store::make_node(get_sender(), hash, depth, children);
    }

    /// Lets go of chunks or nodes the sender uploaded and did not use
    /// (content ids, in text). At most 256.
    #[action]
    fn unhold(handles: Vec<String>) {
        store::unhold(get_sender(), handles);
    }

    /// Makes an empty folder at `path` in the sender's files. The folder
    /// above it must be there.
    #[action]
    fn mkdir(path: String) {
        store::mkdir(get_sender(), &path);
    }

    /// Puts the file `handle` (a content id, in text; everything it is
    /// made of must be stored) at `path` in the sender's files, with its
    /// content type and encoding. A file already at that name is replaced.
    #[action]
    fn link(path: String, handle: String, contentType: String, encoding: String) {
        store::link(get_sender(), &path, &handle, contentType, encoding);
    }

    /// Moves the file or folder `fromName` of the folder `fromFolder` to
    /// the name `toName` in the folder `toFolder`. A rename is a move
    /// within one folder. Whatever its size, one entry is taken out and
    /// one put in. (`move` is a word of the language this is written in,
    /// so the action is `mv`.)
    #[action]
    fn mv(fromFolder: String, fromName: String, toFolder: String, toName: String) {
        store::transfer(get_sender(), &format!("{fromFolder}/{fromName}"), &format!("{toFolder}/{toName}"), true);
    }

    /// Copies the file or folder at `from` to `to`. A folder's copy is one
    /// entry: nothing beneath it is copied until one of the two changes.
    #[action]
    fn cp(from: String, to: String) {
        store::transfer(get_sender(), &from, &to, false);
    }

    /// Takes the file or folder at `path` out of the sender's files. What
    /// nothing else holds is released: up to a bound here, the rest by `collect`.
    #[action]
    fn unpin(path: String) {
        store::unpin(get_sender(), &path);
    }

    /// Releases what waits to be released, at most `max` steps (one step:
    /// one row). Anyone may call it. What is left afterwards is returned
    /// as true: call again.
    ///
    /// WHO IS REFUNDED: the network refunds a removed row to the account
    /// whose transaction removes it, so the storage released here is
    /// refunded to THE CALLER, whoever paid for it. An `unpin` takes its
    /// own first steps (400) in the unpinner's transaction, which covers
    /// an ordinary file; what is left of a large folder is refunded to
    /// whoever collects it, so the account that unpinned should call
    /// this itself, at once. Giving the refund to the account that paid
    /// needs a billing rule this service cannot make.
    #[action]
    fn collect(max: u32) -> bool {
        store::collect(max.min(crate::MAX_STEPS))
    }

    /// Something in `account`'s files changed (`crate::op`).
    #[event(history)]
    pub fn fileLog(account: AccountNumber, op: u8, path: String, to: String, handle: String, size: u64) {}
}

#[cfg(test)]
mod tests;
