//! The files of the device the user is at: choosing them, adding them to
//! the user's files, and keeping a file on the device. And the app's
//! commands for a command line.
//!
//! THE PLUGIN PULLS. In the first interface (`super`) a view hands the
//! plugin a file's bytes (`upload_hash`, `upload_send`) and takes a
//! download's chunks (`download_chunk`): that needs a view that can read
//! the device, which a browser page can and a terminal view cannot (a
//! view has no file system, and should not need one). Here the plugin
//! asks THE HOST for what the user chooses there
//! (`psibase_client_plugin::host::pick_files`, `save_file`) and reads or
//! writes it itself, in pieces, by the handles the host gave it; a view
//! only says "choose", "send" and "keep", and shows what the plugin says.
//! No path of the device is ever seen by the plugin or by a view.
//!
//! Both paths end in the same uploads (`Upload`, `uploads`,
//! `upload_changed`, `upload_cancel`): a view shows either the same way.
//! A host without the file services answers "no such method" and these
//! methods fail saying so; the first path still works there.

use crate::Cost;
use psibase_client_plugin::command::Progress;
use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// A file the user chose, with the upload that was begun for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Chosen {
    /// The upload's id (`Upload.id`).
    pub upload: String,
    /// The file as it was chosen: its name, or for a file of a chosen
    /// folder the folder's name and the names down to it (`site/css/a.css`).
    pub name: String,
    pub size: u64,
    /// Where it goes in the user's files.
    pub path: String,
    /// A file of that name is there already: it is replaced.
    pub replaces: bool,
}

/// What storing chosen files will cost, and how much of them the
/// network has already.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Estimate {
    /// The bytes of the chosen files together, AS THEY WILL BE STORED
    /// (a file that is stored compressed counts its compressed bytes).
    pub total: u64,
    /// Of those, the bytes the network already has: they are not sent.
    pub present: u64,
    /// The storage that will be written and its price (`estimate_upload`).
    pub cost: Cost,
}

interface! {
    pub trait Api = "ipfs.local" {
        /// The user chooses, in the host's own chooser, what to add to
        /// the folder `to` of their files; an upload begins for each file
        /// and is hashed in the background (`upload_changed`). Nothing is
        /// sent. Nothing chosen: an empty list.
        ///
        /// `as_folder` false: any files and folders. A file goes to
        /// `to/<name>`; a FOLDER becomes `to/<folder>` whole, in one
        /// switch, when its last file is stored. `as_folder` true: ONE
        /// folder, which becomes `to` ITSELF in one switch, in place of
        /// what is there (a site published at `/site`).
        fn choose(to: String, as_folder: bool, tier: u8) -> Vec<Chosen>;
        /// Where the bytes of uploads that were not sent yet are kept (`tier::*`).
        fn set_tier(uploads: Vec<String>, tier: u8);
        /// What storing the chosen files will cost (`estimate_upload`,
        /// for any number of them), and what of them is there already.
        fn estimate_chosen(uploads: Vec<String>) -> Estimate;
        /// Sends chosen files that are hashed, in the background
        /// (`upload_changed` as each moves on), and puts each chosen
        /// folder in its place when its last file is stored. Also how a
        /// chosen file's upload is continued after a failure.
        fn send_chosen(uploads: Vec<String>);
        /// Keeps the file at `path` of an account's files (`account`
        /// empty: the user's) on this device: the user says where in the
        /// host's chooser, and it is written there in the background
        /// (`download_changed`). The name it is kept under; none: there
        /// is no such file, or the user chose nowhere.
        fn keep(account: String, path: String) -> Option<String>;
        /// Does ONE bounded piece of what `choose`, `send_chosen` and
        /// `keep` left to do (a piece of a file hashed; one transaction
        /// of a file's chunks; a few chunks written to the device) and
        /// says whether more remains: a view asks again while it does,
        /// and once more whenever an upload or a download changed. So
        /// nothing is done behind the user's back, and no call is long.
        fn work() -> bool;

        // ---- commands (`psibase_client_plugin::command`): `clpsi ipfs <word> …` ----
        /// `ls @account/folder`: the folder's entries.
        fn cmd_ls(path: String) -> Progress;
        /// `upload <file or folder>… [--to @me/folder]`: adds the files
        /// the user named to a folder of their files (the top one, if
        /// none is said); a folder goes in whole.
        fn cmd_upload(to: Option<String>) -> Progress;
        /// `publish <folder> --to @me/site`: the folder the user named
        /// becomes that folder of their files, in one switch.
        fn cmd_publish(to: Option<String>) -> Progress;
        /// `download @account/path [-o <file>]`: keeps the file on this device.
        fn cmd_download(path: String) -> Progress;
        fn cmd_help() -> Progress;
        /// Goes on with the command that is running.
        fn cmd_next() -> Progress;
    }
}

pub mod events {
    use psibase_client_plugin::interface;
    interface! {
        pub trait Api = "ipfs.local.events" {
            /// A file being kept on the device moved on: `written` of
            /// `size` bytes; it is whole when they are equal. `error` not
            /// empty: it stopped, and why.
            fn download_changed(name: String, written: u64, size: u64, error: String);
            /// Something the user should read that belongs to no one
            /// upload: a chosen folder was put in its place, or could not be.
            fn said(text: String, failed: bool);
        }
    }
}
