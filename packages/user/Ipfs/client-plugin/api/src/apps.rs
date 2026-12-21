//! AN APP'S FOLDER IN A USER'S FILES (the design book's Files page,
//! IP-R15 to IP-R19): `files.<network>/@<user>/apps/<app>/…`.
//!
//! FOR ANOTHER APP'S PLUGIN (`app_request` to `app_read_id`). The host
//! says which app is calling (the broker's stamp on the request; nothing
//! in a call names an app), and the plugin works only inside
//! `apps/<that app>/` of the signed-in user's files: paths are relative
//! to it, and there is no way to name another app's folder or anything
//! outside. An app stores nothing until the user has granted it a quota
//! (`app_request`: asked ONCE, in the Files app's own page; a grant that
//! is there, the user's own or the network's default for a bundled app,
//! shows nothing). After that a write asks nothing: it is the user's own
//! transaction, ending in the service's `setAppPath`, which checks the
//! grant and the quota on chain.
//!
//! What is stored there is PUBLIC, like every file of an account. An app
//! that wants a file only the user can read has the vault seal it before
//! `app_write` and open it after `app_read` (the shared library's
//! `seal` / `unseal`).
//!
//! A file that is not there is an ordinary answer (none): the user may
//! have deleted it, and an app does not depend on what it stores here.
//!
//! A FILE BY ITS CONTENT ID (`app_read_id`, gofractally/psibase#2982) is
//! the one read that is not of an app's folder: a small stored file,
//! whoever's files name it. It adds no reader: the store answers a file
//! by its id, in both of its tiers, the same to whoever the node answers
//! at all, and reads nothing about who that is (its query service's
//! chunk door and `GET /ipfs/<id>`). A node that bills answers only a
//! request somebody is billed for (the HTTP service's gate, before any
//! app runs), so the read goes out as the signed-in person's, like every
//! query, and fails like every query where nobody is signed in. AN ID IS
//! NOT A SECRET FROM OTHER ACCOUNT HOLDERS: whoever has an account and
//! learns an id reads the file, so nothing private is stored in the
//! clear under one.
//!
//! TODAY: the `files` tier only (`tier::FILES`; `x-files` has no folders
//! of accounts yet), and a file of at most 1,048,576 bytes, written in
//! ONE transaction (so that what a refused write stored is undone with
//! it, and the quota bounds everything the app can make the user store).
//!
//! FOR THE FILES APP'S OWN VIEW (`app_folders` to `grant_answer`): the
//! "Apps" list of the file manager, and the one question.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// Where an app's folder is kept.
pub mod tier {
    /// On the chain, in the user's own files: present on every node.
    pub const FILES: u8 = 0;
    /// At one provider (`x-files`): not built for app folders yet.
    pub const X_FILES: u8 = 1;
}

/// The most bytes of one file of an app's folder, today.
pub const MAX_FILE: usize = 1_048_576;

/// The bytes of a content id in binary: CID version 1, the codec (0x55 a
/// file of one chunk), sha2-256 (0x12), 32, the digest. Fixed.
pub const ID_BYTES: usize = 36;

/// The most bytes `app_read_id` hands out: one chunk.
pub const MAX_READ_ID: usize = 1_048_576;

/// What an app may store and does.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Usage {
    /// The app may write now.
    pub granted: bool,
    /// Bytes; 0 where not granted.
    pub quota: u64,
    /// The bytes of everything in the app's folder.
    pub used: u64,
}

/// An entry of a folder inside an app's folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AppEntry {
    pub name: String,
    /// "file" or "folder"
    pub kind: String,
    pub size: u64,
}

/// A line of the file manager's "Apps" list.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AppFolder {
    pub app: String,
    pub granted: bool,
    pub quota: u64,
    pub used: u64,
    /// The quota is the network's default for this app (a bundled app's
    /// few settings), not one the user gave. It is ended like any other.
    pub by_default: bool,
    /// The user ended the network's default for this app.
    pub ended: bool,
    /// `tier::*`
    pub tier: u8,
}

/// An app's question, waiting for the user in the Files app's own page.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct GrantRequest {
    pub id: String,
    /// Who asks: the broker's word for the plugin that called.
    pub app: String,
    /// The app whose page started it (the broker's word).
    pub origin: String,
    /// What the app asked for. The user may give another number.
    pub bytes: u64,
    pub tier: u8,
    /// What the app's folder holds now.
    pub used: u64,
}

interface! {
    pub trait Api = "ipfs.apps" {
        // ---- for another app's plugin: the caller is the app ----
        /// Asks for a grant of `bytes`. With one already (of any size),
        /// nothing is shown and it is answered. With none, the user is
        /// asked in the Files app's page, and this call ends `needs-user`
        /// (the host delivers it again when the user has decided);
        /// refused by the user: `declined`, and not asked again until
        /// the user grants from the Apps list.
        fn app_request(tier: u8, bytes: u64) -> Usage;
        /// Bytes used and the quota. Asks nobody.
        fn app_usage(tier: u8) -> Usage;
        /// The entries of a folder of the app's folder (`""`: its top).
        /// None: there is no such folder.
        fn app_list(path: String) -> Option<Vec<AppEntry>>;
        /// A file's bytes. None: it is not there. Asks nobody.
        fn app_read(path: String) -> Option<Vec<u8>>;
        /// Puts a file of these bytes at `path`, in place of what is
        /// there; the folders above it are made. With no grant: as
        /// `app_request` of the file's size.
        fn app_write(path: String, bytes: Vec<u8>);
        /// Takes a file or folder out of the app's folder.
        fn app_remove(path: String);
        /// As `app_write`, AS PART OF A TRANSACTION THE CALLING PLUGIN
        /// OPENED (`tx`: `SharedTransaction::handle`): the write's actions
        /// are added to it and nothing is submitted here, so the file is
        /// stored if and only if the caller's transaction is applied.
        /// Who may call and what is checked are `app_write`'s, exactly;
        /// with no grant the user is asked and nothing is added. Answers
        /// the file's content id in binary (`ID_BYTES`: what
        /// `ipfs_core::Cid::to_bytes` gives and `Cid::from_bytes` reads).
        fn app_write_into(tx: u64, path: String, bytes: Vec<u8>) -> [u8; 36];
        /// As `app_remove`, as part of a transaction the calling plugin
        /// opened. Refused, with nothing added, where the app has no grant
        /// (the chain would refuse the action, and the transaction with it).
        fn app_remove_from(tx: u64, path: String);
        /// A file of the SAME app's folder in another account's files.
        fn app_read_of(account: String, path: String) -> Option<Vec<u8>>;
        /// A STORED FILE OF ONE CHUNK, BY ITS CONTENT ID (`ID_BYTES`),
        /// whoever's files name it. `most`: the most bytes the caller
        /// takes, 1 to `MAX_READ_ID`. None: the store has no file under
        /// that id. Asks nobody, and is the same whoever is signed in
        /// (the plugin asks for no account; the node's own gate is on
        /// this read as on every query).
        ///
        /// The file's SIZE is asked first: one larger than `most` is
        /// refused and no byte of it is fetched. What is answered is at
        /// most `most` bytes whose sha2-256 is the id's (the store is
        /// believed about neither).
        ///
        /// Refused, each in its own words: bytes that are not a content
        /// id; an id that is not of one chunk (a file of several, a
        /// folder); `most` of 0 or over `MAX_READ_ID`; a file larger
        /// than `most`; bytes that are not the id's.
        fn app_read_id(id: [u8; 36], most: u32) -> Option<Vec<u8>>;

        // ---- for the Files app's own view ----
        /// Every app that keeps something for the user or may: the Apps list.
        fn app_folders() -> Vec<AppFolder>;
        /// Gives `app` a quota, or changes it: one transaction; its id.
        fn app_set_quota(app: String, quota: u64) -> String;
        /// Ends `app`'s grant; with `delete`, its files go in the same
        /// transaction. Its id.
        fn app_end(app: String, delete: bool) -> String;
        /// A question that waits. None: it was decided.
        fn grant_request(id: String) -> Option<GrantRequest>;
        /// The user's answer: `allow` with the quota they chose, or no.
        fn grant_answer(id: String, quota: u64, allow: bool);
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "ipfs.apps.events" {
            /// A grant or an app's folder changed: list again.
            fn apps_changed();
        }
    }
}
