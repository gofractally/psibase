//! The file store, `ipfs` (`packages/user/Ipfs`, FORMAT.md): the actions a
//! package install sends it. The service itself declares them
//! (`packages/user/Ipfs/service/src/lib.rs`); the names and types here are
//! its own.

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
    pub hash: crate::Checksum256,
    pub data: Vec<u8>,
}

/// An entry of a folder as it is put: a name, and the content id (in
/// text) of the stored file or folder it names.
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

/// One code file of an app folder, as `deploy` takes it: the file `name`
/// of the folder is the code of the sender (`sub` 0) or of its numbered
/// sub-account `sub`.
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
    /// 0: a file; 1: a folder.
    pub kind: u8,
    /// A file's bytes, all of them. A folder: 0.
    pub size: u64,
    /// 0 objective, 1 replicated. A file of more than one chunk, and a
    /// folder: 0 (its own rows; its chunks each have their own tier).
    pub tier: u8,
}

/// A staging folder has exactly one spelling: `/release-name` or
/// `/apps/<primary account>/release-name`. Neither an app's whole storage
/// area nor the published site can be selected. At most 286 bytes.
pub fn release_path(folder: &str) -> Option<Vec<&str>> {
    if folder.len() > 286 {
        return None;
    }
    let path = folder.strip_prefix('/')?;
    let (origin, name) = if let Some(staged) = path.strip_prefix("apps/") {
        let (origin, name) = staged.split_once('/')?;
        if !psibase_names::is_account_name(origin) {
            return None;
        }
        (Some(origin), name)
    } else {
        if matches!(path, "site" | "apps") {
            return None;
        }
        (None, path)
    };
    if name.len() > 255
        || !matches!(
            name.as_bytes().first(),
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_')
        )
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return None;
    }
    Some(match origin {
        Some(origin) => vec!["apps", origin, name],
        None => vec![name],
    })
}

#[crate::service(name = "ipfs", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
pub mod service {
    use super::{ChunkIn, CodeFile, EntryIn, Stat};
    use crate::{AccountNumber, Checksum256};

    /// Stores 1 or 2 chunks. `tier`: 0 objective, 1 replicated.
    #[action]
    fn putChunks(chunks: Vec<ChunkIn>, tier: u8) {
        unimplemented!()
    }

    /// Makes the node of a file's tree over `children`.
    #[action]
    fn mkNode(hash: Checksum256, depth: u8, children: Vec<Checksum256>) {
        unimplemented!()
    }

    /// Stores the folder of these entries and answers its content id.
    #[action]
    fn putFolder(entries: Vec<EntryIn>) -> String {
        unimplemented!()
    }

    /// Lets go of what the sender uploaded and did not use.
    #[action]
    fn unhold(handles: Vec<String>) {
        unimplemented!()
    }

    /// Puts the stored file or folder `id` at `path` in the sender's files.
    #[action]
    fn setPath(path: String, id: String) {
        unimplemented!()
    }

    /// `setPath`, refused (in the fixed words of the file store's
    /// `core::CHANGED_SINCE_READ`, with nothing changed) unless what is at
    /// `path` is what the writer read: `was`, a content id, or none where
    /// nothing was there.
    #[action]
    fn setPathIf(path: String, id: String, was: Option<String>) {
        unimplemented!()
    }

    /// Stores `bytes` (at most 1,048,576) as one file at `path` in the
    /// sender's files, in place of what was there, and answers its content
    /// id. `tier`: 0 objective, 1 replicated.
    #[action]
    fn put(path: String, bytes: Vec<u8>, tier: u8) -> String {
        unimplemented!()
    }

    /// For each content id (at most 64), in the order asked: what the
    /// store has under it, or nothing where it is not stored whole.
    #[action]
    fn stat(ids: Vec<String>) -> Vec<Option<Stat>> {
        unimplemented!()
    }

    /// The content type the store serves a file named `name` with.
    #[action]
    fn contentType(name: String) -> String {
        unimplemented!()
    }

    /// Deploys the folder at `folder` of the sender's files as its app:
    /// sets the code of the sender and its sub-accounts from the named
    /// code files where it changed (each consented to with
    /// `setcode.authCode` in the same transaction), and with `site` makes
    /// the folder itself the sender's `/site`. Answers the `sub`s set.
    #[action]
    fn deploy(folder: String, code: Vec<CodeFile>, site: bool) -> Vec<u8> {
        unimplemented!()
    }

    /// Only App Store, only for an owner-authorized release of this exact
    /// folder and id. Publish the site without installing any service code.
    #[action]
    fn releaseSite(owner: AccountNumber, folder: String, expected: String) {
        unimplemented!()
    }

    /// Takes the file or folder at `path` out of the sender's files.
    #[action]
    fn unpin(path: String) {
        unimplemented!()
    }

    /// Releases what waits to be released, at most `max` steps. Anyone may
    /// call it. True: something is left, call again.
    #[action]
    fn collect(max: u32) -> bool {
        unimplemented!()
    }

    /// Copies the file or folder at `from` to `to`: the same id under one
    /// more name.
    #[action]
    fn cp(from: String, to: String) {
        unimplemented!()
    }

    /// The sender lets `app` store up to `quota` bytes in the folder
    /// `apps/<app>` of the sender's files, or changes the quota.
    #[action]
    fn grant(app: AccountNumber, quota: u64) {
        unimplemented!()
    }

    /// Makes an empty folder at `path` in the sender's files.
    #[action]
    fn mkdir(path: String) {
        unimplemented!()
    }

    /// Moves the file or folder `fromName` of the folder `fromFolder` to
    /// the name `toName` in the folder `toFolder`.
    #[action]
    fn mv(fromFolder: String, fromName: String, toFolder: String, toName: String) {
        unimplemented!()
    }

    /// Ends `app`'s writes to the sender's files.
    #[action]
    fn revoke(app: AccountNumber) {
        unimplemented!()
    }

    /// `setPath` at `apps/<app>/<path>` of the sender's files, for a write
    /// the app asked for, within the sender's grant to `app`.
    #[action]
    fn setAppPath(app: AccountNumber, path: String, id: String) {
        unimplemented!()
    }

    /// `setAppPath`, refused (in the fixed words of the file store's
    /// `core::CHANGED_SINCE_READ`, with nothing changed) unless what is at
    /// the path is what the writer read: `was`, a content id, or none
    /// where nothing was there.
    #[action]
    fn setAppPathIf(app: AccountNumber, path: String, id: String, was: Option<String>) {
        unimplemented!()
    }

    /// The network's default grant for `app`: `quota` bytes for every user
    /// who has neither granted nor ended it. Only the service's own account.
    #[action]
    fn setDefault(app: AccountNumber, quota: u64) {
        unimplemented!()
    }

    /// Something in `account`'s files changed. `root`: the id of the
    /// account's top folder after it.
    #[event(history)]
    pub fn fileLog(
        account: AccountNumber,
        op: u8,
        path: String,
        to: String,
        handle: String,
        root: String,
    ) {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
