//! `ipfs`: the file store on chain (gofractally/psibase#2431, #2430;
//! `../FORMAT.md` has the format).
//!
//! - A CHUNK is at most 1,048,576 bytes, named by their sha-256, checked
//!   when it arrives.
//! - A FILE is a chunk, or a tree of nodes over chunks; its handle is the
//!   content id the IPFS tools compute for its bytes. A node is made by
//!   this service from its children's hashes, so a node's hash is true by
//!   construction, and only the one shape the IPFS tools produce is made.
//! - A FOLDER is the IPFS (UnixFS) directory over its entries: its id is
//!   the content id the IPFS tools give that directory. It is stored as
//!   PSSZ (a map from name to id, size, kind and encoding) under that id,
//!   never changed, and shared by everything that names it: a copy of a
//!   folder is its id written once more.
//! - A FILE MAY BE STORED COMPRESSED (gofractally/psibase#2430): its
//!   uploader compressed the whole file with Brotli before chunking, and
//!   its id is the id of the stored bytes. Its entry says so (`encoding`),
//!   and in the IPFS form of the folder its link is named `<name>.br`, so
//!   the folder's id covers it. This service never decompresses.
//! - AN ACCOUNT'S FILES are one small row: the id of its top folder. Every
//!   change makes the changed folder and each folder above it anew and
//!   sets that row, in one action.
//! - CONTENT AND COUNTS ARE DIFFERENT ROWS. What is content (a chunk's
//!   bytes, a node's links, a folder's entries) is written once and never
//!   rewritten; what changes (how many name it) is a small row of its own
//!   under the same hash. A chunk is counted by the nodes, folders and
//!   uploaders that hold it, a node likewise, a folder by the folders,
//!   top rows and uploaders that name it. What nothing holds is released,
//!   in steps of bounded size: `collect`.
//!
//! THE INVARIANT (this is the tier every node holds by consensus: what a
//! folder names is there): if a folder is stored, every file and folder
//! it names is stored whole, and so is everything under those. A folder is
//! stored only when everything it names is; a count reaches zero only when
//! nothing names the thing; what waits to be released is looked at again
//! when its turn comes and is kept if something took it back meanwhile; a
//! node or folder whose release has begun can be named by nothing. So a
//! file that is named and not whole is a fault of this service, and its
//! queries say so loudly; "no such content" is only ever said of an id or
//! a path that nothing names. (ONE CASE IS NOT THIS SERVICE'S FAULT, and
//! is said in the same words: a node that joined by a snapshot from a
//! peer, or by state deltas, has every row here and none of the bytes of
//! the replicated tier, which neither carries yet,
//! gofractally/psibase#3522. A node that followed the chain from its
//! first block, or was started from an image, has them all.)
//!
//! ONLY THE ACCOUNT ITSELF CHANGES ITS FILES: every action that takes a
//! path works under the sender's own top row, and there is no way to name
//! another account's.
//!
//! WHAT IS PUBLISHED (gofractally/psibase#3374). An account's pages are not
//! a path of its files: they are the folder its CODE ENTRY of the kind
//! `psibase::SITE_KIND` names, which the node keeps beside the account's
//! code (native table 34) and commits to in every block header. The entry
//! is written with `setcode.setEntry`, by the account or by a sender it
//! gave its consent for exactly that entry; this service only reads it.
//! `followEntry` makes the store hold the folder the entry names
//! (the row `Published`), so that it stays whole whatever the account's
//! files become; and it is there, where the store takes the entry up,
//! that a change of an account's site is proven and told ([`SiteSet`],
//! [`UI_SITE_CHANGED`]). THE RULE, the one place it is decided being
//! [`store::site_of`]:
//!
//! - the store serves an account's pages ONLY WHILE WHAT IT HOLDS AS
//!   PUBLISHED IS WHAT THE ACCOUNT'S ENTRY NAMES: the folder of its
//!   `Published` row is the hash of the entry, both read when the pages
//!   are asked for;
//! - where the two differ, the account's own address is answered 404 with
//!   the words [`NOT_PUBLISHED`] and why: never with the folder the store
//!   followed last, and never with the folder at a path of the account's
//!   files;
//! - where the account has no entry and the store holds nothing for it,
//!   it has no pages here at all (the caller's own not-found).
//!
//! So a path of an account's files (`/site`, or any other) is where a
//! folder is KEPT, and changing it publishes nothing: a tool that
//! publishes sends, in one transaction, the path's change, the account's
//! own `setcode.setEntry(account, SITE_KIND, digest of the folder's id)`
//! and `followEntry(account)`.

#![allow(non_snake_case)]

pub mod apps;
pub mod store;
pub use ipfs_core as core;

pub use ipfs_core::{FILE, FOLDER};

/// The first words of what an account's own address is answered (404)
/// where the store does not hold as published what the account's entry
/// names (the rule: this file's head). Why follows them, after `: `.
pub const NOT_PUBLISHED: &str = "nothing is published here";
/// Why, where the entry names a folder: the store's `Published` row for
/// the account is not that folder. Also what `followEntry` is refused
/// with where the store has no such folder to hold.
pub const ENTRY_FOLDER_NOT_HELD: &str =
    "the file store does not hold the folder this account's entry names";
/// Why, where the account has no entry of pages and the store still holds
/// the folder it followed last.
pub const ENTRY_NAMES_NO_PAGES: &str = "this account's entry names no pages";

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
    /// A file or folder was put at a path (`setPath`).
    pub const SET: u8 = 0;
    pub const FOLDER_MADE: u8 = 1;
    pub const MOVED: u8 = 2;
    pub const COPIED: u8 = 3;
    pub const UNPINNED: u8 = 4;
}

/// The index of the UI event "this account's files changed": its data is
/// the account (u64, little-endian). It goes to that account only.
pub const UI_FILES_CHANGED: u8 = 0;

/// The index of the UI event "this account's site changed": its data is
/// the account (u64, little-endian) and then the 32 bytes of the hash of
/// the folder now published (`SiteSet::folder`; all zeros: none is). It is
/// made where the store takes up the account's entry (`followEntry`), and
/// goes to everybody, whoever's site it is (gofractally/psibase#2705;
/// why: `store::site_changed`).
pub const UI_SITE_CHANGED: u8 = 1;

/// THE MERKLE EVENT OF A CHANGE OF AN ACCOUNT'S SITE
/// (gofractally/psibase#2482): its value, packed. Emitted through the
/// `merkle` service whenever the folder the store holds as the account's
/// published pages becomes another folder, or none: in `followEntry`,
/// where a publish, a roll-back and a take-down end
/// (gofractally/psibase#3435). No change of a path of the account's files
/// emits it, of `/site` or of any other.
///
/// The leaf is (emitter `ipfs`, key, value): the key is the account, 8
/// bytes, little-endian, so an account's latest event is asked of
/// `merkle+1` by that key; its proof is kept `SITE_PROOF_DAYS` days.
///
/// A folder is content-addressed: `folder` is the sha-256 of the folder's
/// one IPFS directory node (dag-pb), which is the digest of its content id
/// (CIDv1, dag-pb, sha2-256) and names, through its links, every file and
/// folder under it. All zeros: nothing is published for the account now.
///
/// THE VALUE'S BYTES are 40 and fixed: the account (u64, little-endian),
/// then the 32 bytes of `folder`. (`setcode`'s `CodeSet` begins the same
/// way and has two more bytes.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteSet {
    pub account: psibase::AccountNumber,
    pub folder: psibase::Checksum256,
}
impl SiteSet {
    pub fn packed(&self) -> Vec<u8> {
        let mut out = self.account.value.to_le_bytes().to_vec();
        out.extend_from_slice(&self.folder[..]);
        out
    }
}
/// How long the proof of a `SiteSet` event is kept: the most `merkle` keeps one.
pub const SITE_PROOF_DAYS: u16 = 30;

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};

    // EVERY TABLE HERE IS OF SMALL ROWS THAT MAY CHANGE (a count, a
    // cursor, a name for an id): key and value together are under the
    // 128 bytes above which the storage engine keeps a value as a node of
    // its own that is rewritten whole. CONTENT IS IN NONE OF THEM: it is
    // in the three key spaces at the end of this module, written once.

    /// The counter: one row.
    #[table(name = "SettingsTable", index = 0)]
    #[derive(
        Debug,
        Default,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Settings {
        /// The number the next piece of waiting work gets.
        pub next_work: u64,
    }
    impl Settings {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A chunk's size, count and tier, keyed by the sha-256 of its bytes.
    /// The bytes are not in this row: `CHUNK_DATA`.
    ///
    /// THIS ROW'S BYTES ARE PART OF THE IMAGE FORMAT. A node reads every
    /// row of this table when it writes an image of a chain (a snapshot
    /// file) and when it loads one, through the format's own declaration
    /// of the row (`core::stored_chunk::Row`), and takes no row that is
    /// not exactly that: a node which does not read the row as it is
    /// writes no image of the chain and loads none. So a change of this
    /// row (a member more, another order or width, another key) is a
    /// change of every node's reader, made there in the same change, and
    /// not a change of this service alone. `tests/format_row.rs` holds the
    /// two declarations together.
    #[table(name = "ChunkTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Chunk {
        #[primary_key]
        pub hash: Checksum256,
        pub size: u32,
        /// The nodes, folders and uploaders that hold it. 0: it waits to
        /// be released, and is as good as absent.
        pub refs: u32,
        /// Where its bytes are: 0 objective (`(ipfs, CHUNK_DATA)` in the
        /// service database), 1 replicated (the same key in the
        /// write-only database, which no transaction can read).
        pub tier: u8,
    }

    /// A node of a file's tree: its sizes and its count, keyed by the
    /// sha-256 of its dag-pb bytes. Its links are not in this row:
    /// `NODE_LINKS`. `depth` 1: they are chunks; deeper: nodes of the
    /// depth below.
    #[table(name = "NodeTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Node {
        #[primary_key]
        pub hash: Checksum256,
        pub depth: u8,
        /// It has 1,024 children and every one is full: only then may
        /// another node follow it under the same parent.
        pub full: bool,
        /// How many links it has.
        pub children: u16,
        /// The bytes of the file under it.
        pub size: u64,
        /// The bytes of every block under it, itself included.
        pub tsize: u64,
        /// The nodes, folders and uploaders that hold it. 0: it waits to
        /// be released; until that starts it is whole and may be taken back.
        pub refs: u32,
        /// Its release has started: some of its children were let go of.
        /// Nothing can name it any more; it is gone when its release ends.
        pub releasing: bool,
    }

    /// An uploader's hold on a chunk, node or folder that nothing of its
    /// own names yet: an upload in progress. Counted in `refs`.
    #[table(name = "HoldTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Hold {
        pub account: AccountNumber,
        /// 0x55: a chunk; 0x70: a node or a folder.
        pub codec: u8,
        pub hash: Checksum256,
    }
    impl Hold {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u8, Checksum256) {
            (self.account, self.codec, self.hash)
        }
    }

    /// A folder's size and count, keyed by the sha-256 of its dag-pb
    /// bytes (its content id's digest). Its entries are not in this row:
    /// `FOLDER_DATA`.
    #[table(name = "FolderTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Folder {
        #[primary_key]
        pub hash: Checksum256,
        /// The bytes of every block under it, itself included: what a
        /// link to it says.
        pub tsize: u64,
        /// How many entries it has.
        pub entries: u32,
        /// The folders, top rows and uploaders that name it. 0: it waits
        /// to be released; until that starts it is whole and may be taken back.
        pub refs: u32,
        /// Its release has started: some of what it names was let go of.
        pub releasing: bool,
    }

    /// An account's files: the id of its top folder, and nothing else.
    #[table(name = "RootTable", index = 5)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Root {
        #[primary_key]
        pub account: AccountNumber,
        pub folder: Checksum256,
    }

    /// Something nothing holds any more, waiting to be released. The
    /// newest is taken first.
    #[table(name = "WorkTable", index = 6)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Work {
        #[primary_key]
        pub seq: u64,
        /// `WORK_*`
        pub kind: u8,
        pub hash: Checksum256,
        /// A node or a folder: how many of its children were let go already.
        pub at: u32,
    }

    /// What an app may store in a user's files (`apps.rs`; the design
    /// book's `AppGrant`): written and removed by the user only.
    #[table(name = "AppGrantTable", index = 7)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct AppGrant {
        pub user: AccountNumber,
        pub app: AccountNumber,
        /// Bytes.
        pub quota: u64,
    }
    impl AppGrant {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.user, self.app)
        }
    }

    /// The network's default grant for an app: what holds for a user who
    /// decided nothing about that app. Written by this service's own
    /// account only.
    #[table(name = "AppDefaultTable", index = 8)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct AppDefault {
        #[primary_key]
        pub app: AccountNumber,
        pub quota: u64,
    }

    /// A user ended the network's default grant for an app.
    #[table(name = "AppEndedTable", index = 9)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct AppEnded {
        pub user: AccountNumber,
        pub app: AccountNumber,
    }
    impl AppEnded {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.user, self.app)
        }
    }

    /// THE FOLDER THE STORE HOLDS AS AN ACCOUNT'S PUBLISHED PAGES
    /// (gofractally/psibase#3374): the folder the account's code entry of
    /// the kind `psibase::SITE_KIND` named when `followEntry` was last
    /// sent for it. The row is one holder of that folder, so the folder
    /// stays whole while the row names it, whatever the account's files
    /// become. One row an account, written by `followEntry` alone. The
    /// pages are served only while this is the folder the entry names
    /// (`store::site_of`).
    #[table(name = "PublishedTable", index = 10)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Published {
        #[primary_key]
        pub account: AccountNumber,
        pub folder: Checksum256,
    }

    // CONTENT: written once under its hash, never rewritten, removed when
    // released. The key is the 32 bytes of the hash under `(ipfs, index)`.

    /// A chunk's bytes, raw (the number is the store's format's).
    pub const CHUNK_DATA: u16 = crate::core::stored_chunk::DATA;
    /// A node's links: its children's hashes in order (PSSZ: a list of
    /// 32-byte hashes).
    pub const NODE_LINKS: u16 = 101;
    /// A folder's entries (PSSZ: `ipfs_core::StoredFolder`).
    pub const FOLDER_DATA: u16 = 102;
}

/// A chunk as it is put: its bytes, and the hash they must have.
#[derive(
    Debug,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ChunkIn {
    pub hash: psibase::Checksum256,
    pub data: Vec<u8>,
}

/// An entry of a folder as it is put: a name, and the content id (in
/// text) of the stored file or folder it names. Its size and whether it
/// is a file or a folder are the store's to say. A file whose stored
/// bytes are the Brotli stream of the file is named with `.br` after its
/// name (`app.js.br`): it is then the entry `app.js`, served by that name
/// with `Content-Encoding: br`.
#[derive(
    Debug,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct EntryIn {
    pub name: String,
    pub id: String,
}

/// One code file of an app folder, as `deploy` takes it: the file at
/// `name` in the folder (a path within it: `server/<project>.wasm`) is the
/// code of the sender's account (`sub` 0) or of its numbered sub-account
/// `sub` (1: the query service `<account>+1`; 2 and up: index services;
/// 255: a validator).
#[derive(
    Debug,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct CodeFile {
    pub sub: u8,
    pub name: String,
}

/// What the store has under a content id (`stat`).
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
)]
pub struct Stat {
    /// `FILE` (0) or `FOLDER` (1).
    pub kind: u8,
    /// A file's bytes, all of them, however many chunks it is. A folder: 0.
    pub size: u64,
    /// Where the bytes are kept: 0 objective, 1 replicated. A file of one
    /// chunk: that chunk's tier. A file of more than one chunk, and a
    /// folder: 0, which is where its own rows are; each chunk of such a
    /// file has its own tier, which the `stat` of that chunk's id says.
    pub tier: u8,
}

#[psibase::service(name = "ipfs", tables = "tables")]
pub mod service {
    use crate::store;
    use crate::{ChunkIn, CodeFile, EntryIn, Stat};
    use psibase::*;

    /// Stores chunks: at most 2 in one action, each at most 1,048,576 bytes
    /// and each refused unless its bytes hash to `hash`. A chunk the store
    /// has is not stored again. The sender holds each one until a node or
    /// a folder names it (`mkNode`, `putFolder`, `setPath`) or it lets go
    /// (`unhold`).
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
    /// to `hash`. Only the shape the IPFS tools make is accepted (the profile
    /// `unixfs-v1-2025`): at most 1,024 children, and every child but the
    /// last full.
    #[action]
    fn mkNode(hash: Checksum256, depth: u8, children: Vec<Checksum256>) {
        store::make_node(get_sender(), hash, depth, children);
    }

    /// Stores the folder of these entries and answers its content id: the
    /// one the IPFS tools give the directory of the same names, ids and
    /// sizes. Every file and folder named must be stored whole already
    /// (folders are put from the bottom of a tree up). The order the
    /// entries are given in does not matter. A folder the store has is
    /// not stored again. The sender holds it until a folder or a path
    /// names it (`putFolder`, `setPath`) or it lets go (`unhold`); the
    /// sender's own holds on what it names pass to the folder.
    ///
    /// Refused: a name twice; and a folder whose one IPFS directory node,
    /// serialized, is more than 262,144 bytes (where the IPFS tools go
    /// over to another, sharded form). A folder of no entries is a folder:
    /// its id is the one every IPFS tool gives the empty directory.
    #[action]
    fn putFolder(entries: Vec<EntryIn>) -> String {
        store::put_folder(get_sender(), entries)
    }

    /// Lets go of chunks, nodes or folders the sender uploaded and did
    /// not use (content ids, in text). At most 256.
    #[action]
    fn unhold(handles: Vec<String>) {
        store::unhold(get_sender(), handles);
    }

    /// Puts the stored file or folder `id` (a content id, in text;
    /// everything it is made of must be stored) at `path` in the sender's
    /// files. Whatever was at that path is replaced by it, in this one
    /// action: a reader sees the files as they were or as they are, never
    /// a mix. The path `/` sets the sender's whole files to the folder
    /// `id`. The folder above `path` must be there.
    ///
    /// A FILE STORED COMPRESSED: the uploader compressed the whole file
    /// with Brotli before chunking it, `id` is the id of those stored
    /// bytes, and `path` ends in `.br` (`/site/app.js.br`). The file is
    /// then at `/site/app.js`, in place of what was there, and whoever
    /// asks for it by that name is sent the stored bytes with
    /// `Content-Encoding: br`. Nothing is decompressed here.
    #[action]
    fn setPath(path: String, id: String) {
        store::set_path(get_sender(), &path, &id);
    }

    /// `setPath`, REFUSED WHEN WHAT IS AT `path` IS NOT WHAT THE WRITER
    /// READ (gofractally/psibase#3098). `was`: the content id (in text)
    /// the writer read at `path`, or none where it read that nothing was
    /// there. The path is set only if what is there now is exactly that:
    /// with an id, the file or folder of that id; with none, nothing (the
    /// write creates, and is refused where something is there). For the
    /// path `/`, what is compared is the sender's whole files.
    ///
    /// A refusal is an abort whose message is `core::CHANGED_SINCE_READ`,
    /// the same words wherever it is refused and the words of no other
    /// failure, and nothing is changed. What is compared is the entry of
    /// the folder this write reads to change it: nothing more is read.
    #[action]
    fn setPathIf(path: String, id: String, was: Option<String>) {
        store::set_path_expecting(get_sender(), &path, &id, store::Expect::was(was.as_deref()));
    }

    /// Stores `bytes` as one file at `path` in the sender's files and
    /// answers its content id (in text): `putChunks` of one chunk and
    /// `setPath`, in one action, for a service that holds the bytes in its
    /// own action (gofractally/psibase#2592). The hash is computed here
    /// instead of checked, and the id is the one the IPFS tools give the
    /// same bytes, and the one the other way of storing them gives.
    ///
    /// At most one chunk, 1,048,576 bytes: more is refused, in the words
    /// of the format's one length rule ("a chunk is at most 1048576
    /// bytes"), and is put as its chunks (`putChunks`, `mkNode`,
    /// `setPath`). No bytes at all is a file: the empty file. `tier` is
    /// `putChunks`'s (0 objective, 1 replicated), and a chunk the store has
    /// is treated as there. Everything about `path` is `setPath`'s: what
    /// was at that path is replaced in this one action, and what nothing
    /// else names of it is released as an `unpin` releases; the folder
    /// above `path` must be there; a path ending in `.br` says the bytes
    /// are the Brotli stream of the file. The files are the SENDER's: a
    /// service that calls this writes its own files, nobody else's.
    #[action]
    fn put(path: String, bytes: Vec<u8>, tier: u8) -> String {
        store::put(get_sender(), &path, &bytes, tier)
    }

    /// For each content id (in text), in the order asked: what the store
    /// has under it, or nothing where it is not stored whole (nothing is
    /// stored under it, nothing holds it, its release has begun, or the
    /// text is no content id). At most 64 ids; more is refused. Anyone may
    /// call it, and it changes nothing: it is the form of the query
    /// service's `stat` that a service calls inside a transaction.
    ///
    /// Only the store's small rows are read, never content, so the answer
    /// is the same for both tiers: THE SIZE AND TIER OF A REPLICATED FILE
    /// ARE KNOWN HERE (they are on its chunk's row, which is objective);
    /// its BYTES are what no transaction can read. `size` is of the stored
    /// bytes: for a file stored compressed, of the Brotli stream. `tier`
    /// of a file of more than one chunk is 0 whatever its chunks' tiers
    /// are (`Stat::tier`): whether a transaction can read such a file is
    /// asked of its chunks. An id says nothing of what the bytes ARE: a
    /// service that must know reads them, or takes them and calls `put`.
    #[action]
    fn stat(ids: Vec<String>) -> Vec<Option<Stat>> {
        store::stat(&ids)
    }

    /// The content type the store serves a file named `name` with on an
    /// account's website and says in `resolve` and in a listing: read
    /// from the end of the name by the store's one table
    /// (`core::content_type_of`); `application/octet-stream` for a name
    /// the table does not know. The name alone decides: nothing is
    /// stored or read, and no bytes are looked at.
    #[action]
    fn contentType(name: String) -> String {
        crate::core::content_type_of(&name).to_string()
    }

    /// Deploys the folder at `folder` of the sender's files as the
    /// sender's app (gofractally/psibase#2482; `../APP.md`), in this one
    /// action:
    ///
    /// 1. For each of `code`: the file at `name` in that folder is the code of
    ///    the sender (`sub` 0) or of its sub-account `sub`. The file is a module
    ///    as it was compiled; it is read, and the code it is set as is one Brotli
    ///    stream that holds it NOT compressed (`psibase::code_not_compressed`),
    ///    with the file's length as the size stated. Where the account already
    ///    runs that code, nothing more is done for it. Otherwise
    ///    `setcode.setCode` is called for the account, which the sender's primary
    ///    account (the sender itself, unless it is a sub-account) must have
    ///    consented to in this transaction, for exactly that code:
    ///    `setcode.authCode(account, sha-256 of that stream, 0, 0)`
    ///    (`psibase::app_deploy::deployed_code_hash`; VM type 0 and the
    ///    chain's default version, as it is set here).
    /// 2. With `site`: THE FOLDER ITSELF becomes the folder `/site` of the
    ///    sender's files, as `setPath("/site", id)` does: the whole folder
    ///    is the site, its pages are its sub-folder `site`, and its other
    ///    parts are served from their own places (`../APP.md`). Without:
    ///    `/site` is left as it is.
    ///
    /// A release that changes only pages sets no code. Deploying an
    /// earlier folder again puts back its code and the path `/site`,
    /// and publishes nothing: the roll-back of the pages is the
    /// account's entry naming that folder again and `followEntry`.
    ///
    /// A CODE FILE'S BYTES MUST BE WHERE A TRANSACTION CAN READ THEM: the
    /// objective tier (`putChunks(chunks, 0)`). It is stored as it is (not
    /// compressed: #2480), and is one chunk or one node of chunks. Refused
    /// otherwise, in words that say which file.
    ///
    /// The client reads the folder's `psibase.json` and passes what it says:
    /// no JSON is read here. Answers the `sub`s whose code was set.
    #[action]
    fn deploy(folder: String, code: Vec<CodeFile>, site: bool) -> Vec<u8> {
        store::deploy(get_sender(), &folder, code, site)
    }

    /// Makes an empty folder at `path` in the sender's files. The folder
    /// above it must be there, and the name free.
    #[action]
    fn mkdir(path: String) {
        store::mkdir(get_sender(), &path);
    }

    /// Moves the file or folder `fromName` of the folder `fromFolder` to
    /// the name `toName` in the folder `toFolder`. A rename is a move
    /// within one folder. Whatever its size, what moves is not touched:
    /// only the folders on the two paths are made anew. (`move` is a word
    /// of the language this is written in, so the action is `mv`.)
    #[action]
    fn mv(fromFolder: String, fromName: String, toFolder: String, toName: String) {
        store::transfer(
            get_sender(),
            &format!("{fromFolder}/{fromName}"),
            &format!("{toFolder}/{toName}"),
            true,
        );
    }

    /// Copies the file or folder at `from` to `to`: the same id under one
    /// more name. Nothing beneath it is copied, ever.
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

    /// MAKES THE STORE AGREE WITH `account`'S CODE ENTRY of the kind
    /// `psibase::SITE_KIND` (the folder of its pages; this file's head,
    /// "WHAT IS PUBLISHED"). The entry is read from the node's row of the
    /// account's code entries, and:
    ///
    /// - the store holds as published the folder the entry names already,
    ///   or the account has no entry and the store holds nothing for it:
    ///   nothing is written;
    /// - the entry names another folder, which the store has whole: the
    ///   store holds it as the account's published folder from here on,
    ///   and lets go of the one it held before;
    /// - the entry names a folder the store does not have (or one whose
    ///   release has begun): REFUSED, in the words
    ///   `ENTRY_FOLDER_NOT_HELD`. Nothing changes: what the store held it
    ///   still holds, and the account's address answers `NOT_PUBLISHED`
    ///   until the two agree again;
    /// - the account has no entry: the store lets go of what it held for
    ///   it.
    ///
    /// WHERE WHAT THE STORE HOLDS BECOMES ANOTHER FOLDER, OR NONE, the
    /// change of the account's site is proven (the merkle event
    /// `SiteSet`) and told to everybody (the UI event `UI_SITE_CHANGED`),
    /// once, with the folder now published, or the folder of zeros. Where
    /// nothing is written, nothing is proven or told.
    ///
    /// ANYONE MAY SEND IT, for any account: it takes no word from its
    /// sender but the account's name, and can make the store hold nothing
    /// for that account but the one folder the account's own entry names.
    /// The folder may be any folder the store has whole, whoever put it
    /// and whether or not a path of the account's files names it: a
    /// release kept under another name is published again by `setEntry`
    /// and this action. Letting go of a folder ends this one hold: a
    /// folder that a path or another account's row still names stays.
    ///
    /// WHO PAYS: the row is billed, as every row is, to the account whose
    /// transaction writes it, and the store keeps no count of what an
    /// account has published.
    #[action]
    fn followEntry(account: AccountNumber) {
        store::follow_entry(account);
    }

    /// Releases what waits to be released, at most `max` steps (one step:
    /// one thing let go of, or one row removed). Anyone may call it. What
    /// is left afterwards is returned as true: call again.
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

    /// The sender lets `app` store up to `quota` bytes in the folder
    /// `apps/<app>` of the sender's files, or changes the quota. A quota
    /// below what the folder holds stops its growth and nothing else.
    #[action]
    fn grant(app: AccountNumber, quota: u64) {
        crate::apps::grant(get_sender(), app, quota);
    }

    /// Ends `app`'s writes to the sender's files (also where the grant was
    /// the network's default for that app). The files stay until the
    /// sender unpins them.
    #[action]
    fn revoke(app: AccountNumber) {
        crate::apps::revoke(get_sender(), app);
    }

    /// `setPath` at `apps/<app>/<path>` of the sender's files, for a write
    /// the app asked for: refused where the sender has given `app` no
    /// grant, and where it would leave the app's folder over its quota
    /// (unless the folder is then no larger than it was). The folders
    /// above the file are made where they are missing. `id` empty: what
    /// is at that path is taken out. `path` is inside the app's folder;
    /// there is no way to name anything outside it.
    #[action]
    fn setAppPath(app: AccountNumber, path: String, id: String) {
        crate::apps::set_app_path(get_sender(), app, &path, &id, store::Expect::Any);
    }

    /// `setAppPath`, REFUSED WHEN THE FILE CHANGED SINCE THE WRITER READ
    /// IT (gofractally/psibase#3098): for a file more than one writer
    /// changes (a setting written on each of a person's devices). `was`:
    /// the content id (in text) the writer read at that path, or none
    /// where it read that nothing was there. The path is set only if what
    /// is there now is exactly that; with none the write creates, and is
    /// refused where something is there.
    ///
    /// A refusal is an abort whose message is `core::CHANGED_SINCE_READ`
    /// (the words of no other failure), and nothing is changed: no folder
    /// made on the way stays. Everything else is `setAppPath`'s: the
    /// grant, the quota, the folders made above the file. An empty `id`
    /// is refused here: this form puts a file and takes nothing out.
    #[action]
    fn setAppPathIf(app: AccountNumber, path: String, id: String, was: Option<String>) {
        crate::apps::set_app_path(
            get_sender(),
            app,
            &path,
            &id,
            store::Expect::was(was.as_deref()),
        );
    }

    /// The network's default grant for `app`: `quota` bytes for every
    /// user who has neither granted nor ended it (0: no default). Only
    /// this service's own account may say so.
    #[action]
    fn setDefault(app: AccountNumber, quota: u64) {
        if get_sender() != get_service() {
            abort_message("only the file store's own account sets a default grant");
        }
        crate::apps::set_default(app, quota);
    }

    /// Something in `account`'s files changed (`crate::op`). `root`: the
    /// id of the account's top folder after it.
    #[event(history)]
    pub fn fileLog(
        account: AccountNumber,
        op: u8,
        path: String,
        to: String,
        handle: String,
        root: String,
    ) {
    }
}

#[cfg(test)]
mod tests;
