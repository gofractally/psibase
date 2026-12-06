//! The interface of the file store's client plugin (`ipfs`'s
//! `/client-plugin.wasm`): everything a view of an account's files shows
//! and does.
//!
//! - THE OPEN FOLDER: `open_folder` reads one folder of one account's
//!   files; `entries` lists it (a connection over the plugin's table
//!   `Entry`). The plugin keeps it current: after each change it makes,
//!   and when the service says the account's files changed elsewhere.
//!   `folder_changed` tells the views to list again.
//! - AN UPLOAD never has the whole file in the plugin. The view gives the
//!   file's bytes twice, in pieces: once to be hashed (`upload_hash`: the
//!   plugin keeps only each chunk's hash), and then only the parts the
//!   store does not have yet, as the plugin asks for them (`upload_next`
//!   says which bytes, `upload_send` takes them: one transaction of at
//!   most 8 chunks). When nothing is missing the plugin makes the file and
//!   puts it in its folder. An upload that failed is continued by asking
//!   `upload_next` again: what was stored is not sent again.
//! - A DOWNLOAD is read chunk by chunk (`download_chunk`); the plugin
//!   checks the list of chunks against the file's handle when it is
//!   opened, and each chunk against its hash, so what a view is given is
//!   the file or nothing.
//! - WHAT IT COSTS is asked before it is spent: `estimate_upload` for
//!   files that were hashed, `estimate_unpin` for a path.
//! - NOT FOUND IS AN ORDINARY ANSWER, in the type: `open_folder` says
//!   `found: false`; `download_open`, `download_open_id` and
//!   `estimate_unpin` answer none.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "ipfs";

/// An entry of the open folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Entry {
    pub name: String,
    /// "file" or "folder"
    pub kind: String,
    /// A file's size in bytes; 0 for a folder.
    pub size: u64,
    pub content_type: String,
    pub encoding: String,
    /// A file's content id; empty for a folder.
    pub handle: String,
}

/// The folder that is open.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Opened {
    pub account: String,
    /// `/` is the account's top folder.
    pub path: String,
    /// False: the account has no such folder. An ordinary answer.
    pub found: bool,
    /// The signed-in user's own files: they can be changed here.
    pub mine: bool,
    /// The folder is (or is inside) `site`: what the account's website serves.
    pub site: bool,
    /// The folder's hash (hex): it commits to everything in it.
    pub hash: String,
    /// The block this was read at; 0: not said.
    pub block: u32,
}

/// An upload.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Upload {
    pub id: String,
    /// Where the file goes in the user's files.
    pub path: String,
    pub size: u64,
    pub content_type: String,
    pub encoding: String,
    /// Where its bytes are kept: `tier::*`.
    pub tier: u8,
    /// `state::*`
    pub state: String,
    /// Bytes hashed so far (while `hashing`).
    pub hashed: u64,
    /// Bytes known to be stored (while `sending`): the progress to show.
    pub stored: u64,
    /// The file's content id, once it is hashed.
    pub handle: String,
    /// Why the last step failed; empty: it did not. The upload can be
    /// continued (`upload_next`).
    pub error: String,
}

/// Where a file's bytes are kept. Its name, size and place in a folder
/// are on chain either way.
pub mod tier {
    /// On chain where a contract can read it: what service code needs.
    /// The dearest.
    pub const OBJECTIVE: u8 = 0;
    /// On every node, served by every node, read by no contract: for an
    /// app's pages and its client plugin.
    pub const REPLICATED: u8 = 1;
}

pub mod state {
    /// The view is giving the bytes to be hashed.
    pub const HASHING: &str = "hashing";
    /// Hashed: its cost can be asked, and sending can start.
    pub const READY: &str = "ready";
    pub const SENDING: &str = "sending";
    /// The file is in its folder.
    pub const DONE: &str = "done";
}

/// Which bytes of the file the plugin needs next.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Wanted {
    /// True: nothing more is needed; the file is in its folder.
    pub done: bool,
    /// Where in the file, and how many bytes (at most 2 MiB): give exactly these to `upload_send`.
    pub offset: u64,
    pub length: u32,
}

/// What storing or unpinning would cost or return.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Cost {
    /// The bytes of storage written (an upload) or released (an unpin).
    /// For an upload: what the store does not have already.
    pub bytes: u64,
    /// False: this network does not bill storage, and `amount` is 0.
    pub billed: bool,
    /// The price (an upload) or the refund (an unpin), in the smallest
    /// unit of the network's billing token, in decimal digits.
    pub amount: String,
    /// False (an unpin of a large folder): there was more than one
    /// estimate reads; `bytes` and `amount` are "at least".
    pub complete: bool,
}

/// A file opened for download.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Download {
    pub id: String,
    pub handle: String,
    pub size: u64,
    /// How many chunks: ask for 0..chunks, in any order.
    pub chunks: u32,
    pub content_type: String,
    pub encoding: String,
}

interface! {
    pub trait Api = "ipfs" {
        fn login(user: String, service: String, chain: String);

        // ---- the open folder ----
        /// Opens a folder of an account's files (`account` empty: the
        /// signed-in user's) and reads it.
        fn open_folder(account: String, path: String) -> Opened;
        /// The folder that is open; none was opened: `found` false and no account.
        fn folder() -> Opened;
        /// The open folder's entries, in the order of their names.
        fn entries(page: Page) -> Connection<Entry>;

        // ---- changing the user's own files: one transaction each; its id ----
        fn make_folder(path: String) -> String;
        /// Moves a file or folder: `from` and `to` are full paths. A
        /// rename is a move within one folder.
        fn move_to(from: String, to: String) -> String;
        /// A folder's copy costs one entry, whatever is in it.
        fn copy_to(from: String, to: String) -> String;
        /// Takes a file or folder out of the user's files; what nothing
        /// else holds is released and its storage refunded.
        fn unpin(path: String) -> String;

        // ---- what it costs ----
        /// For uploads that were hashed (`ready`): what storing what the
        /// store does not already have will cost.
        fn estimate_upload(uploads: Vec<String>) -> Cost;
        /// What unpinning `path` from the user's files would return. None: nothing is there.
        fn estimate_unpin(path: String) -> Option<Cost>;

        // ---- uploading ----
        /// A file of `size` bytes to be put at `path`, its bytes kept in
        /// `tier` (`tier::*`). Its id.
        fn upload_begin(path: String, size: u64, content_type: String, encoding: String, tier: u8) -> String;
        /// The file's bytes, from the start, in pieces of any size up to
        /// 4 MiB. After the last piece the upload is `ready`.
        fn upload_hash(id: String, bytes: Vec<u8>) -> Upload;
        /// Which bytes to send next; or done. Also how a failed upload is continued.
        fn upload_next(id: String) -> Wanted;
        /// The bytes `upload_next` asked for: one transaction.
        fn upload_send(id: String, offset: u64, bytes: Vec<u8>) -> Upload;
        /// Gives an upload up: what it stored and nothing else uses is released.
        fn upload_cancel(id: String);
        fn upload(id: String) -> Option<Upload>;
        /// The uploads in progress, and those done since the plugin started.
        fn uploads(page: Page) -> Connection<Upload>;

        // ---- downloading ----
        /// Opens the file at `path` of an account's files (`account`
        /// empty: the user's). None: there is no such file.
        fn download_open(account: String, path: String) -> Option<Download>;
        /// Opens a file by its content id. None: the store does not have it.
        fn download_open_id(handle: String) -> Option<Download>;
        /// One chunk of an opened file, checked against its hash.
        fn download_chunk(id: String, index: u32) -> Vec<u8>;
        fn download_close(id: String);
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "ipfs.events" {
            /// The open folder was read again: list it again.
            fn folder_changed(account: String, path: String);
            /// An upload began, moved on, failed or finished.
            fn upload_changed(id: String);
        }
    }
}
