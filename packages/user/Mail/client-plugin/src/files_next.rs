//! THE CALLS OF FILES' PLUGIN THAT MAIL IS WRITTEN AGAINST AND FILES DOES
//! NOT HAVE YET (Files' side is its own change): a file's or a folder's
//! CONTENT ID without fetching it. They are declared here, under Files'
//! own interface name, exactly as they are to be there, and this file goes
//! when `ipfs-client-api` has them.
//!
//! - [`Api::app_list`]: as today, and each entry says its content id. A
//!   FOLDER's id is of the folder as stored: it changes when anything
//!   under it changes.
//! - [`Api::app_ids_of`]: the content ids of files (or folders) of the
//!   SAME app's folder in other accounts' files, or in the account's own:
//!   answered in the order asked, one answer for each path asked, a miss
//!   as none at its place. Nothing is fetched.
//! - [`Api::app_id_of`]: the same for one path.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// A content id in binary (`ipfs_client_api`'s `ID_BYTES`).
pub type Id = [u8; 36];

/// An entry of a folder inside an app's folder, with its content id.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Entry {
    pub name: String,
    /// "file" or "folder"
    pub kind: String,
    pub size: u64,
    pub id: Id,
}

/// A path of the app's folder in an account's files.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Asked {
    pub account: String,
    pub path: String,
}

/// The most paths one [`Api::app_ids_of`] asks about.
pub const MAX_ASKED: usize = 256;

interface! {
    pub trait Api = "ipfs.apps" {
        fn app_list(path: String) -> Option<Vec<Entry>>;
        fn app_id_of(account: String, path: String) -> Option<Id>;
        fn app_ids_of(asked: Vec<Asked>) -> Vec<Option<Id>>;
    }
}
