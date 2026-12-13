//! AN ACCOUNT'S FILES AT A HOST (`x-files`), FOR AN APP'S PAGE: the
//! interface, and the records the library hands about.
//!
//! An app that keeps files at a host does so AS ITSELF: its plugin opens
//! the session, the person's key IN THAT APP signs it, and the host
//! accounts what follows to (account, that app). `hosts_interface!` is the
//! interface such a plugin exports to ITS OWN PAGE, under its own name;
//! the crate `xfiles-client` answers it (`page_files`) and is also the
//! library an app's plugin code uses directly (`store`, `files`, `logs`).
//! `packages/local/XFiles/XFILES.md` is the contract with the host; the
//! records on the wire are `xfiles_wire`'s.
//!
//! WHAT A PAGE CAN ASK: the list of files, a file in parts, a part back,
//! a removal, a copy by pin, who may read. WHAT IT IS NEVER HANDED: a
//! session token, a content key, a signed body, the sealed list. The
//! plugin verifies the host against the Hosts registry on the person's
//! own node, signs with the person's key in this app (which signs nothing
//! on chain), seals, and talks to the host itself.
//!
//! THE APP IS NEVER AN ARGUMENT. No method takes an app's name: every
//! record names the service the plugin was loaded as.

use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// How a step ended, in a word the page turns into its own plain words.
pub mod state {
    pub const OK: &str = "ok";
    /// Nothing is sent to this domain: `why` says which check failed.
    pub const NOT_VERIFIED: &str = "not-verified";
    /// The signed-in account has published no key roots: it cannot use a
    /// host yet. An ordinary state, not a failure.
    pub const NO_ROOTS: &str = "no-roots";
    /// The person's vault is not open on this device, or is another
    /// passkey's: `why` is the host's kind (`vault-locked`, …).
    pub const NO_VAULT: &str = "no-vault";
    /// The host answers an older root than this device has seen from it,
    /// or none where there was one: nothing is signed on top of that.
    pub const WENT_BACK: &str = "went-back";
    /// What the caller holds as the host's last root is older than this
    /// device has seen from that host (another device, or another store
    /// in this one, moved it): read the root again. Not the host's fault
    /// until the host itself answers the older one (`WENT_BACK`).
    pub const STALE: &str = "stale";
}

/// The last root of the account's this device saw a host hold (in the
/// plugin's own persistent table on this device): what "the host went
/// back" is told against.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RootSeen {
    pub user: String,
    pub domain: String,
    pub sequence: u64,
}
::psibase_client_plugin::table!(RootSeen as "XFilesRootSeen", persistent, (String, String), |row| (row.user.clone(), row.domain.clone()));

/// The question to put to a host.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Hello {
    /// `POST https://x-files.<domain>/challenge` with exactly these bytes.
    pub body: Vec<u8>,
}

/// Whether the host is who the chain says, and the statement that opens a
/// session with it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Opening {
    /// `state::*`
    pub state: String,
    pub why: String,
    /// The host's account, where verified.
    pub host: String,
    /// `state::OK`: `POST https://x-files.<domain>/session` with exactly
    /// these bytes. Otherwise empty.
    pub body: Vec<u8>,
    pub expires_ms: u64,
}

/// A root as the host holds it, checked.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Seen {
    /// `state::OK` or `state::NOT_VERIFIED`.
    pub state: String,
    pub why: String,
    /// The root's content id (binary), or empty: the account's tree here.
    pub root: Vec<u8>,
    pub sequence: u64,
    pub bytes: u64,
    pub files: u32,
    /// When the account signed it, and when the host took it.
    pub time_ms: u64,
    pub host_time_ms: u64,
    /// The bytes the host says it holds for the account.
    pub host_bytes: u64,
}

/// A file's content key and its box.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct FileKey {
    /// 32 random bytes: for this one file's parts (AES-256-GCM).
    pub key: Vec<u8>,
    /// The key sealed to the person's encryption key in this app: what is
    /// kept beside the file. Only their vault opens it.
    pub sealed: Vec<u8>,
}

/// A file of the account's tree at a host (`xfiles_wire::TreeFile`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct HostFile {
    /// `folder/name`.
    pub path: String,
    pub size: u64,
    /// The content id of the file's PLAIN bytes (text): the same wherever
    /// the file is kept.
    pub cid: String,
    /// `FileKey.sealed`; empty: stored unsealed (the host can read it).
    pub sealed_key: Vec<u8>,
    /// The content ids (binary) of its blocks at the host, in order.
    pub parts: Vec<Vec<u8>>,
    pub time_ms: u64,
    /// Who the account shares it with: 0, nobody; 1, anyone; 2, anyone
    /// signed in at the host; 3, the accounts of `readers`. WHAT THE
    /// LIST SAYS: a page reads it here and changes it only by the
    /// `share` call (what a page writes here is not taken).
    pub read: u8,
    pub readers: Vec<String>,
}

/// A month's use at a host, as the host signed it (`xfiles_wire::Statement`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Statement {
    /// `state::OK` or `state::NOT_VERIFIED`.
    pub state: String,
    pub why: String,
    /// Year * 100 + month.
    pub period: u32,
    /// The month is over: these numbers do not change again.
    pub closed: bool,
    pub time_ms: u64,
    pub bytes: u64,
    pub blocks: u32,
    pub byte_ms: u128,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub public_out: u64,
    pub relay_bytes: u64,
    pub requests: u64,
    pub storage_price: u64,
    pub net_price: u64,
    pub cpu_price: u64,
    /// The block the prices were read at.
    pub block: u32,
    pub charge: u64,
    pub root_sequence: u64,
    /// What the host lets an account run up before it must have paid.
    pub grace: u64,
    /// What the account had paid in advance and not used; None: the host reads no deposits.
    pub balance: Option<u64>,
    /// The node's administrator carries this account: never refused for what it used.
    pub unlimited: bool,
    /// All the account had used at the host that the host had not drawn
    /// for, in every app and month, when the statement was made.
    pub owed: u64,
    /// What the host's key signed (`xfiles_wire::statement_digest`): the
    /// digest a claim on chain names (`hosts`: `drawn`), so that a claim
    /// is held against this statement.
    pub digest: Vec<u8>,
}

/// An upload a page began (named `HostUpload`, as `HostFile` is: a plugin's
/// schema takes one type of a name, and the app's own interface may have
/// an `Upload`).
///
/// An upload a page began (`put_begin`): its number, the size of every
/// part but the last (plain bytes), and how many parts the plugin has
/// already (always 0 today: an upload cut off begins again, and what it
/// had stored is freed by the host after its window).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct HostUpload {
    pub upload: u64,
    pub part_size: u32,
    pub have: u32,
}

/// One of the hosts the signed-in account chose (the Hosts registry's
/// list of the account, in the account's order), with a domain it claims.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MyHost {
    /// The host's account.
    pub account: String,
    /// The name the registry shows for it.
    pub name: String,
    /// A domain the account claims: what the other calls take. Claimed is
    /// not verified: the plugin verifies the node at it before anything
    /// is sent there.
    pub domain: String,
}

/// A file as it was named in the list (`put_end`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Put {
    pub cid: String,
    pub parts: u32,
}

/// The most keys one `seal_keys` or `open_keys` handles.
pub const MAX_KEYS: usize = 256;

/// THE ACCOUNT'S FILES AT A HOST THROUGH THE APP'S PLUGIN, under the
/// exporting app's own name: in the app's api crate,
/// `xfiles_client_api::hosts_interface!("<app>.hosts");` makes `Api`,
/// `ApiHandler`, `api_dispatch` and `api::Tag` there. The page hands
/// parts and names to its plugin and the plugin's own store talks to the
/// host: the page contacts no host, signs nothing and is handed no key.
/// (The list of files is the app's root at the host: the Files app's.)
#[macro_export]
macro_rules! hosts_interface {
    ($name:literal) => {
        ::psibase_client_plugin::interface! {
            pub trait Api = $name {
            /// The hosts the signed-in account chose, in its order, one line for each domain a host claims.
            /// Read from the Hosts registry on the person's own node: no host is contacted.
            fn mine() -> Vec<$crate::MyHost>;
            /// The files the account keeps at the host in this app.
            fn files(domain: String) -> Vec<$crate::HostFile>;
            /// Begins a file at `path`. Refused HERE where the file is larger than a host can take.
            fn put_begin(domain: String, path: String, size: u64, sealed: bool) -> $crate::HostUpload;
            /// Part `index` (in order), `part_size` plain bytes but for the last.
            fn put_part(upload: u64, index: u32, bytes: Vec<u8>) -> bool;
            /// Names the file in the list: one root update that adopts its parts.
            fn put_end(upload: u64) -> $crate::Put;
            /// Forgets the upload. Nothing is sent: the host frees what no root adopted.
            fn put_abort(upload: u64);
            /// The plain bytes of one part of a file, checked.
            fn get_part(domain: String, path: String, index: u32) -> Vec<u8>;
            /// The file is no longer kept. THE PAGE confirms with the person first: the plugin asks nothing.
            fn remove(domain: String, path: String);
            /// A COPY BY PIN: names under `file.path` an unsealed file whose blocks the host holds already
            /// and this account may read there. No byte is sent. `not-stored` where it may not.
            fn copy(domain: String, file: $crate::HostFile) -> $crate::Put;
            /// WHO MAY READ the file `path`, or every file in the folder `path`: 0 the owner alone, 1 anyone
            /// (the person pays for the reads with no session: the page confirms first), 2 anyone signed in at the host, 3 `readers`.
            /// Every block the files name is given the level. The number of files.
            fn share(domain: String, path: String, read: u8, readers: Vec<String>) -> u32;
            }
        }
    };
}
