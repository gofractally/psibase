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
//! A FILE MORE THAN ONE WRITER CHANGES (a setting written on each of a
//! person's devices; gofractally/psibase#3098) is read with `app_file`,
//! which answers the bytes with the id they were read at, and written
//! with `app_write_if`, which names that id: the chain refuses the write
//! where the file is no longer that, and the writer is answered
//! `WriteIf::Changed` with the id stored now, so the later writer never
//! replaces the earlier one's change unseen. A compare made before the
//! write (read, compare, `app_write`) does not do this: two writers can
//! both pass it. `app_write` is for a file with one writer.
//!
//! A file that is not there is an ordinary answer (none): the user may
//! have deleted it, and an app does not depend on what it stores here.
//!
//! WHETHER A KEPT COPY IS STILL WHAT IS STORED is answered without
//! reading the file (gofractally/psibase#2914): every entry of a list
//! carries its CONTENT ID, `app_folder` answers a folder's own id with
//! its entries from one read, and `app_ids_of` answers the ids of up to
//! [`MAX_PLACES`] files or folders, in the user's files or other
//! accounts', in one request to the node. A file's id holds the SHA-256
//! of its bytes (the last 32 of the 36), so a caller compares that with
//! the SHA-256 of what it kept. A FOLDER's id is the hash of its entries,
//! each with its name and its own id: it is another id whenever anything
//! under it changed, however deep, and the same id while nothing did.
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
/// file of one chunk: what an app writes; 0x70 a folder, or a larger file
/// the user put there by hand), sha2-256 (0x12), 32, the digest. Fixed.
pub const ID_BYTES: usize = 36;

/// The content id of an app's file as Files stores it: ONE chunk, at most `MAX_FILE` bytes
/// (version 1, codec 0x55, sha2-256, 32, the SHA-256 of the bytes). A file stored by hand in
/// several chunks has another codec (0x70) and is not this id.
///
/// It is what `app_write_into` answers for these bytes and what an entry
/// of `app_list` or an answer of `app_ids_of` holds while the file stored
/// is these bytes: a caller that kept a file compares `id_of(kept)` with
/// the id asked for now.
pub fn id_of(bytes: &[u8]) -> [u8; ID_BYTES] {
    use sha2::{Digest, Sha256};
    let mut id = [0u8; ID_BYTES];
    id[..4].copy_from_slice(&[1, 0x55, 0x12, 0x20]);
    id[4..].copy_from_slice(&Sha256::digest(bytes));
    id
}

/// The most places one `app_ids_of` asks about. More is refused, never cut.
pub const MAX_PLACES: usize = 64;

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
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AppEntry {
    pub name: String,
    /// "file" or "folder"
    pub kind: String,
    pub size: u64,
    /// The content id in binary (`ID_BYTES`). A file's: of its stored
    /// bytes. A folder's: the id of the folder as stored, which is
    /// another id whenever anything under it changed.
    pub id: [u8; 36],
}

/// A folder inside an app's folder, as it is stored: its content id and
/// its entries, FROM ONE READ of the folder. The entries are those of
/// exactly the folder that has this id: a caller that keeps them under
/// the id holds what the id names, whatever is stored there afterwards.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Folder {
    /// The folder's content id in binary (`ID_BYTES`): another id
    /// whenever anything under it changed.
    pub id: [u8; 36],
    pub entries: Vec<AppEntry>,
}

/// A file of an app's folder WITH THE ID IT WAS READ AT (`app_file`):
/// what a writer passes back as `was` to `app_write_if`, so that its write
/// is refused where the file is no longer these bytes.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct File {
    /// The file's content id in binary (`ID_BYTES`): `id_of(bytes)`.
    pub id: [u8; 36],
    pub bytes: Vec<u8>,
}

/// What `app_write_if` answers (gofractally/psibase#3098): the file was
/// written, or it was not because what is at the path is not what the
/// writer said it read. Both are answers, not failures: the caller
/// decides what a changed file means for it (read again with `app_file`,
/// merge, ask its user), and nothing is tried again here.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum WriteIf {
    /// Written: the new file's content id in binary (`ID_BYTES`), which
    /// is the `was` of this writer's next write.
    Written([u8; 36]),
    /// NOT written, and nothing was changed: the path does not hold what
    /// the writer read. With it, the id the path holds NOW, by this
    /// plugin's own read made for this answer (none: no file is there).
    /// It is another moment than the refusal's: where the file changed
    /// back meanwhile it can even be the id the writer read.
    Changed(Option<[u8; 36]>),
}

/// A file or folder of the calling app's folder in an account's files.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Place {
    /// Whose files: an account's name, or the text of its number where
    /// its name is hashed (`#…`). The signed-in user's own is named like
    /// any other.
    pub account: String,
    /// Inside the app's folder, as every path of this interface (`""`:
    /// the app's folder itself).
    pub path: String,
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
        /// The entries of a folder of the app's folder (`""`: its top),
        /// each with its content id. None: there is no such folder.
        fn app_list(path: String) -> Option<Vec<AppEntry>>;
        /// A file's bytes. None: it is not there. Asks nobody.
        fn app_read(path: String) -> Option<Vec<u8>>;
        /// Puts a file of these bytes at `path`, in place of what is
        /// there; the folders above it are made. With no grant: as
        /// `app_request` of the file's size.
        fn app_write(path: String, bytes: Vec<u8>);
        /// A file's bytes WITH THE ID THEY WERE READ AT, from one read
        /// of the path at the node (the bytes are checked against that
        /// id). None: it is not there. Asks nobody. For a file more than
        /// one writer changes: the id is the `was` of `app_write_if`.
        fn app_file(path: String) -> Option<File>;
        /// `app_write`, NOT DONE WHERE THE FILE CHANGED SINCE THE WRITER
        /// READ IT. `was`: the id `app_file` answered (`File::id`), or
        /// none where it answered that nothing is there. The file is put
        /// only if what is at `path` is exactly that; with none the write
        /// creates, and is not done where a file is there.
        ///
        /// The path's id is read first: where it already differs from
        /// `was`, `Changed(now)` is answered and nothing is sent.
        /// Otherwise the write is sent, and THE CHAIN decides in the
        /// write's own transaction (the service's `setAppPathIf`): of two
        /// writers that read the same id, one is refused there, in the
        /// service's one fixed refusal, which this plugin knows by its
        /// constant; it then reads the path's id again and answers
        /// `Changed(now)`. Nothing is tried again here. Everything else
        /// is `app_write`'s: one transaction under the grant, the
        /// question where there is none, the same failures.
        fn app_write_if(path: String, bytes: Vec<u8>, was: Option<[u8; 36]>) -> WriteIf;
        /// Takes a file or folder out of the app's folder.
        fn app_remove(path: String);
        /// As `app_write`, AS PART OF THE TRANSACTION THE CALLING PLUGIN
        /// HAS OPEN (it opens one, then calls; no handle is passed, and
        /// with none open the call fails): the write's actions
        /// are added to it and nothing is submitted here, so the file is
        /// stored if and only if the caller's transaction is applied.
        /// Who may call and what is checked are `app_write`'s, exactly;
        /// with no grant the user is asked and nothing is added. Answers
        /// the file's content id in binary (`ID_BYTES`: what
        /// `ipfs_core::Cid::to_bytes` gives and `Cid::from_bytes` reads).
        fn app_write_into(path: String, bytes: Vec<u8>) -> [u8; 36];
        /// As `app_remove`, as part of the transaction the calling plugin
        /// has open. Refused, with nothing added, where the app has no grant
        /// (the chain would refuse the action, and the transaction with it).
        fn app_remove_from(path: String);
        /// A file of the SAME app's folder in another account's files.
        fn app_read_of(account: String, path: String) -> Option<Vec<u8>>;
        /// A folder of the app's folder (`""`: its top) in the signed-in
        /// user's files: its content id WITH its entries, from one read
        /// of the folder at the node (one request for a folder of up to
        /// 200 entries). The entries are those of exactly the folder
        /// whose id is answered: never an id of one moment and a listing
        /// of another. A larger folder is read in pages, each of which
        /// says the folder's id; if what is stored at the path changes
        /// between two of them the call is REFUSED (ask again), and
        /// nothing mixed is answered. None: there is no such folder (a
        /// path that names a file is none too).
        fn app_folder(path: String) -> Option<Folder>;
        /// As `app_folder`, of the SAME app's folder in another account's
        /// files. Refused, with nothing asked of the node: an account
        /// that cannot be one (the empty one included), a path that
        /// cannot be a path inside the app's folder.
        fn app_folder_of(account: String, path: String) -> Option<Folder>;
        /// The content ids of the files or folders at `places`, in ONE
        /// request to the node and without reading any of them. Answered
        /// in the order asked, one answer for each place (a place asked
        /// twice is answered twice); none at a place: nothing is there.
        /// REFUSED WHOLE, with nothing asked of the node and nothing
        /// answered: more than `MAX_PLACES` places, a place whose
        /// account cannot be an account, or whose path cannot be a path
        /// inside the app's folder. A refusal is never answered as a miss.
        fn app_ids_of(places: Vec<Place>) -> Vec<Option<[u8; 36]>>;
        /// As `app_ids_of`, for one place.
        fn app_id_of(account: String, path: String) -> Option<[u8; 36]>;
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
