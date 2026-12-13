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

#[crate::service(name = "ipfs", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
pub mod service {
    use super::{ChunkIn, CodeFile, EntryIn};
    use crate::Checksum256;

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

    /// Deploys the folder at `folder` of the sender's files as its app:
    /// sets the code of the sender and its sub-accounts from the named
    /// code files where it changed (each consented to with
    /// `setcode.authCode` in the same transaction), and with `site` makes
    /// the folder itself the sender's `/site`. Answers the `sub`s set.
    #[action]
    fn deploy(folder: String, code: Vec<CodeFile>, site: bool) -> Vec<u8> {
        unimplemented!()
    }

    /// Takes the file or folder at `path` out of the sender's files.
    #[action]
    fn unpin(path: String) {
        unimplemented!()
    }
}
