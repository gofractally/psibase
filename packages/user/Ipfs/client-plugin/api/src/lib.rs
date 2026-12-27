//! The interface of the file store's client plugin (`ipfs`'s
//! `/client/client-plugin.wasm`): everything a view of an account's files shows
//! and does.
//!
//! - THE OPEN FOLDER: `open_folder` reads one folder of one account's
//!   files; `entries` lists it (a connection over the plugin's table
//!   `Entry`). The plugin keeps it current: after each change it makes,
//!   when the service says the account's files changed elsewhere, and,
//!   for a folder of the account's website, when it says that what is
//!   published for the account did. `folder_changed` tells the views to
//!   list again.
//! - A FILE IS STORED COMPRESSED WHERE THAT SAVES 5% (gofractally/psibase#2430):
//!   the plugin compresses it with Brotli while it is hashed, and what is
//!   stored, named by the content id and paid for is the compressed bytes.
//!   `Upload.encoding` says so once the file is hashed; the plugin then
//!   HOLDS the compressed bytes and sends them itself (`Wanted.held`).
//!   Not compressed: what is compressed already (pictures, sound, video,
//!   archives, fonts, PDF: `ipfs_core::compress::NOT_COMPRESSED`), a file
//!   kept where contracts read it (`tier::OBJECTIVE`: a contract cannot
//!   decompress), and a file of more than 64 MiB. A download of a
//!   compressed file hands out the FILE's bytes: the plugin decompresses.
//! - AN UPLOAD that is not compressed never has the whole file in the plugin. The view gives the
//!   file's bytes twice, in pieces: once to be hashed (`upload_hash`: the
//!   plugin keeps only each chunk's hash), and then only the parts the
//!   store does not have yet, as the plugin asks for them (`upload_next`
//!   says which bytes, `upload_send` takes them: one transaction of at
//!   most 2 chunks). When nothing is missing the plugin makes the file and
//!   puts it at its path (`setPath`). An upload that failed is continued
//!   by asking `upload_next` again: what was stored is not sent again.
//! - A WHOLE TREE (a site) is published in one switch: its files are
//!   uploaded with no path (stored, and held, but in no folder), then
//!   `publish` builds every folder of the tree here, sends each folder
//!   the store lacks once, from the bottom up, and puts the tree's top at
//!   a path in ONE final action. Until that action a reader sees what was
//!   there; after it, the new tree; never a mix.
//! - AN ACCOUNT'S WEBSITE IS KEPT AT `/site` AND SHOWN ONCE IT IS
//!   PUBLISHED, and the two are read apart: `Opened.site_kept` is the id
//!   of the folder at `/site` of the account's files, `Opened.site_shown`
//!   the id of the folder the account's own address is served from (the
//!   folder its code entry names, where the file store holds it as
//!   published). `publish_site` publishes the folder that is kept: one
//!   transaction, in which the Accounts app adds the account's entry once
//!   the person allowed it. (`publish` above is older than that word: it
//!   puts a tree at a path, and publishes no pages.)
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

/// Choosing files of the device through the host, and the app's commands.
pub mod local;

/// An app's folder in a user's files: what another app's plugin asks, and the file manager's Apps list.
pub mod apps;

/// Files at a host (`x-files`): verifying the host, the signed statements, the content keys. The Files app's own page only.
pub mod hosts;

/// An entry of the open folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Entry {
    pub name: String,
    /// "file" or "folder"
    pub kind: String,
    /// A file's STORED size in bytes (of a compressed file: the
    /// compressed bytes; the store does not know the other); a folder's:
    /// the bytes of everything in it.
    pub size: u64,
    /// A file's type, from the end of its name; empty for a folder.
    pub content_type: String,
    /// The content id: a file's handle, or a folder's id (the hash of
    /// everything in it).
    pub handle: String,
    /// Empty, or `br`: the file is stored compressed (`size` and `handle`
    /// are of the stored bytes). Show the size as the STORED size.
    pub encoding: String,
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
    /// The folder is (or is inside) `site`: where the files of the account's
    /// website are kept. Not whether they are shown: that is `site_shown`
    /// against `site_kept`.
    pub site: bool,
    /// The folder's content id: the hash of everything in it.
    pub id: String,
    /// The block this was read at; 0: not said.
    pub block: u32,
    /// Where `site` is true: the content id of the folder KEPT at `/site`
    /// of the account's files (of `/site` itself, whichever folder inside
    /// it is open). Empty otherwise.
    pub site_kept: String,
    /// Where `site` is true: the content id of the folder the account's
    /// own address SHOWS now, in the same form as `site_kept`: the folder
    /// its code entry names, where the file store holds that folder as
    /// published. Empty: the address shows no pages (nothing is
    /// published). It is read from no path, so it is `site_kept` only
    /// while what is kept is what was published.
    pub site_shown: String,
}

/// An upload.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Upload {
    pub id: String,
    /// Where the file goes in the user's files. Empty: nowhere yet; it
    /// is stored and held, to be named by a `publish`.
    pub path: String,
    pub size: u64,
    /// Where its bytes are kept: `tier::*`.
    pub tier: u8,
    /// `state::*`
    pub state: String,
    /// Bytes hashed so far (while `hashing`).
    pub hashed: u64,
    /// Bytes known to be stored (while `sending`): the progress to show.
    pub stored: u64,
    /// The file's content id, once it is hashed: the id of the bytes
    /// that are stored.
    pub handle: String,
    /// Why the last step failed; empty: it did not. The upload can be
    /// continued (`upload_next`).
    pub error: String,
    /// Once it is hashed: empty, the file is stored as it is; `br`, it is
    /// stored compressed (Brotli).
    pub encoding: String,
    /// Once it is hashed: the bytes that are stored (`size`, or fewer for
    /// a compressed file). `stored` counts towards this.
    pub stored_size: u64,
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
    /// True (a file stored compressed): the plugin holds these bytes
    /// itself; call `upload_send` with the same offset and NO bytes.
    pub held: bool,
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
    /// How many chunks: ask for 0..chunks, in any order (IN ORDER if
    /// `encoding` is not empty).
    pub chunks: u32,
    /// From the end of the file's name; empty when it was opened by its id.
    pub content_type: String,
    /// Empty: `download_chunk` hands out the stored bytes, 1,048,576 a
    /// chunk, `size` in all. `br` (a file stored compressed, opened by its
    /// name): `size` is the STORED size, and `download_chunk` hands out
    /// the file's own bytes, decompressed, as many as each stored chunk
    /// yields: ask for the chunks in order and put what comes end to end.
    pub encoding: String,
}

/// A file of a tree to publish: where it is in the tree, and the handle
/// it was stored under (`Upload.handle`, once the upload is done).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TreeFile {
    pub path: String,
    pub handle: String,
    /// The upload's `encoding`: `br` if the file was stored compressed.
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
        /// A copy is the same content under one more name: it costs one
        /// entry, whatever is in it.
        fn copy_to(from: String, to: String) -> String;
        /// Takes a file or folder out of the user's files; what nothing
        /// else holds is released and its storage refunded.
        fn unpin(path: String) -> String;
        /// Publishes a whole tree at `path` of the user's files (`/site`,
        /// say; `/`: the user's whole files), in place of what is there:
        /// `files` are the tree's files, each stored already (uploaded
        /// with an empty path). Every folder of the tree is built here;
        /// each one the store lacks is sent once; the last action of the
        /// last transaction puts the tree at `path`. The id of that
        /// transaction. A file that is not stored: nothing is changed.
        /// It keeps the tree at the path and publishes no pages: at `/site`
        /// too the account's address shows it only after `publish_site`.
        fn publish(files: Vec<TreeFile>, path: String) -> String;
        /// PUBLISHES THE SIGNED-IN ACCOUNT'S WEBSITE: the folder kept at
        /// `/site` of its files becomes what its own address shows. One
        /// transaction that this plugin opens, or none: the account's
        /// code entry names the folder (the Accounts app's plugin adds
        /// that action, `accounts`' `set_entry`, once the person allowed
        /// this app to publish the account's pages), then the file store
        /// follows the entry (`followEntry`), last. The id of the
        /// transaction.
        ///
        /// WHO MAY ASK: the Files app's own view, and nobody else. Another
        /// app's view or plugin is refused before anything is read and
        /// before any transaction is opened.
        ///
        /// WHAT IS PUBLISHED is the folder the plugin reads at `/site` when
        /// it is asked, never an id it is handed. `folder` is what the view
        /// showed the person (`Opened.site_kept`), and it is only compared:
        /// if `/site` is another folder by now, or none, the call is
        /// refused and nothing is sent, so nobody publishes files other
        /// than the ones they were shown.
        ///
        /// WHERE THE PERSON HAS TO BE ASKED, the Accounts app asks in its
        /// own view and words, and this call fails as that app's call did,
        /// word for word (`needs-user` while the question waits,
        /// `declined` where the answer was no): the transaction is
        /// dropped and nothing is sent. Where the client holds the call
        /// for the answer, it ends when the person has decided.
        fn publish_site(folder: String) -> String;

        // ---- what it costs ----
        /// For uploads that were hashed (`ready`): what storing what the
        /// store does not already have will cost.
        fn estimate_upload(uploads: Vec<String>) -> Cost;
        /// What unpinning `path` from the user's files would return. None: nothing is there.
        fn estimate_unpin(path: String) -> Option<Cost>;

        // ---- uploading ----
        /// A file of `size` bytes to be put at `path` (empty: stored and
        /// held, for a `publish`), its bytes kept in `tier` (`tier::*`).
        /// `name`: the file's name where `path` is empty (its ending says
        /// whether it is a kind that is compressed). Its id.
        fn upload_begin(path: String, size: u64, tier: u8, name: String) -> String;
        /// The file's bytes, from the start, in pieces of any size up to
        /// 4 MiB. After the last piece the upload is `ready`.
        fn upload_hash(id: String, bytes: Vec<u8>) -> Upload;
        /// Which bytes to send next; or done. Also how a failed upload is continued.
        fn upload_next(id: String) -> Wanted;
        /// The bytes `upload_next` asked for: one transaction. (`held`:
        /// no bytes; the plugin sends the ones it holds.)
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
        /// One chunk of an opened file, checked against its hash. Of a
        /// file stored compressed (`Download.encoding`): the file's bytes
        /// that chunk yields, decompressed.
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
