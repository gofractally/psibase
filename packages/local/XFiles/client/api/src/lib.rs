//! A SESSION WITH A HOST (`x-files`), FOR ANY APP: the interface.
//!
//! An app that keeps files at a host, or asks a host for a relay
//! credential, does so AS ITSELF: its plugin opens the session, the
//! person's key IN THAT APP signs it, and the host accounts what follows
//! to (account, that app). This crate is the interface every such plugin
//! exports, under its own name (`hosts_interface!("chat.hosts")`); the
//! crate `xfiles-client` is what answers it. `packages/local/XFiles/XFILES.md`
//! is the contract with the host; the records are `xfiles_wire`'s.
//!
//! WHAT IT DOES for the app's page, which holds no key and decides nothing
//! about who a host is:
//!
//! 1. `host_hello` / `host_open`: IS THIS DOMAIN THE HOST IT CLAIMS TO BE,
//!    and if so, a session statement for it. The plugin makes the nonce,
//!    reads the host's row from the Hosts registry THROUGH THE PERSON'S OWN
//!    NODE (never from the host), checks that the registry lists the domain
//!    for that account and that the node's answer is signed by the key in
//!    that row, and only then signs the statement.
//! 2. `host_root` / `host_seen`: a signed root update, and the check of
//!    what the host answered (its countersignature, by the same key).
//! 3. `seal_keys`: fresh content keys, each with its box sealed to the
//!    person's own encryption key in this app.
//! 4. `open_keys`: the content keys of boxes, opened by the person's vault.
//! 5. `tree_seal` / `tree_open`: the list of the account's files at a host
//!    (a pssz record), sealed to the account and opened by its vault. The
//!    host stores it as one block it cannot read.
//!
//! 6. `permit_body`: the record that says who may read files, as bytes
//!    to post (no key is used). `host_statement`: a host's signed statement
//!    of a month, checked against the host's key on chain.
//!
//! WHO MAY CALL is the exporting plugin's choice of gate (`xfiles-client`:
//! `own_page`, the app's own page and nobody else, is the one Files uses).
//!
//! THE APP IS NEVER AN ARGUMENT. No method takes an app's name: every
//! record names the service the plugin was loaded as.
//!
//! NO SIGNING ORACLE. Nothing a caller passes is signed as given. The
//! plugin signs exactly two records, each built here, each under its own
//! context label, by the person's signing key IN THIS APP (which signs
//! nothing on chain):
//!
//! - `xfiles_wire::Session` (`x-files.Session.v1`): host account and domain
//!   as VERIFIED in step 1 (the caller names only a domain it has just had
//!   verified), the signed-in account, this app, an expiry the plugin sets
//!   (30 minutes), the host's one-time nonce from its signed answer.
//! - `xfiles_wire::Root` (`x-files.Root.v1`): the same verified host and
//!   domain, the signed-in account, this app, the plugin's clock; from the
//!   caller: the root's content id (checked to be one), the byte and file
//!   counts, and the previous root as the host answered it (checked: both
//!   signatures), from which the sequence and the link are derived here.
//!
//! WHAT LEAVES THE PLUGIN, to the page: bytes to post (a challenge, a
//! signed statement, a signed update), verdicts, and CONTENT KEYS: one
//! random 32-byte key per file, used for that file's parts and nothing
//! else. No key of the person's leaves the vault, and none is in the
//! plugin. A page of another origin gets none of it: it cannot call.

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

/// A new list of files, sealed, and the signed update that makes it the
/// account's root at a host.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TreeRoot {
    /// The list's block: to store at the host before the update is sent.
    pub block: Vec<u8>,
    /// `RootUpdate` bytes: to `POST …/v1/root`.
    pub update: Vec<u8>,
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
}

/// A block the host keeps for the account in the app, as the host lists it
/// (`xfiles_wire::BlockRef`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeptBlock {
    pub cid: Vec<u8>,
    pub size: u32,
    /// Who may read it (`xfiles_wire::read`): 3 with no `readers` is the
    /// owner alone.
    pub read: u8,
    pub readers: u32,
    /// When the account's pin was made, by the host's clock.
    pub stored_ms: u64,
    /// An outbox permission holds it.
    pub held: bool,
}

/// One page of the host's list of blocks (`xfiles_wire::BlockList`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Kept {
    pub blocks: Vec<KeptBlock>,
    pub more: bool,
    /// The host's clock at this answer.
    pub now_ms: u64,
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

/// The most keys one `seal_keys` or `open_keys` handles.
pub const MAX_KEYS: usize = 256;

/// The interface, under the exporting app's own name: in the app's api
/// crate, `xfiles_client_api::hosts_interface!("<app>.hosts");` makes
/// `Api`, `ApiHandler`, `api_dispatch` and `api::Tag` there.
#[macro_export]
macro_rules! hosts_interface {
    ($name:literal) => {
        ::psibase_client_plugin::interface! {
            pub trait Api = $name {
        /// A question for the node at `domain`, with a fresh nonce the
        /// plugin keeps for two minutes. For a domain that is not one a
        /// host can register: an error.
        fn host_hello(domain: String) -> $crate::Hello;
        /// The accounts that claim `domain` in the Hosts registry, as
        /// the person's own node has it (empty: nobody does). What the
        /// page asks BEFORE it contacts a name at all: nothing is sent to
        /// a domain no host registered.
        fn host_listed(domain: String) -> Vec<String>;
        /// The domains of the hosts the signed-in account lists as its
        /// own in the Hosts registry (`hosts_of`, its first sixteen), in
        /// its order: where the page's sweep looks. Read through the
        /// person's own node; nothing is sent to any of them by this.
        fn my_host_domains() -> Vec<String>;
        /// THE SWEEP at one host (XFILES.md, "The sweep of blocks no
        /// root names"), done by the plugin itself: the host verified
        /// and a session opened as for any request of this app, the
        /// account's list of files read, and what the host keeps that
        /// neither the list nor a file of it names dropped by the
        /// account's ordinary signed order. How many blocks went.
        /// REACHED BY THE ONE PATH (`host::outside`): a host that is not
        /// on the person's list for this app is an error (the
        /// platform's `not-allowed`), and nobody is asked anything.
        fn sweep_host(domain: String) -> u32;
        /// `answer`: what the node answered to the last `host_hello` for
        /// `domain` (the bytes, as they came). See the module's words for
        /// what is checked. A nonce is used once: ask `host_hello` again
        /// for another session.
        fn host_open(domain: String, answer: Vec<u8>) -> $crate::Opening;
        /// Checks a root the host answered (`RootAck` bytes): signed by
        /// this account, countersigned by the host's key on chain, and
        /// NOT OLDER than the last this device saw from this host
        /// (`state::WENT_BACK`). `sent`: the update it answers
        /// (`tree_root`'s), or empty for a root read back. `ack` empty:
        /// the host says the account has no root there, which is so only
        /// where this device never saw one.
        fn host_seen(domain: String, sent: Vec<u8>, ack: Vec<u8>) -> $crate::Seen;
        /// `count` fresh content keys with their boxes. None: the account
        /// has no key roots.
        fn seal_keys(count: u32) -> Option<Vec<$crate::FileKey>>;
        /// THE CONTENT KEY OF ONE FILE: one box a call (the file being
        /// opened), empty where it is not a box of this account in this
        /// app. After `OPEN_FREELY` keys in ten minutes the person is asked
        /// (by the client, not the page) before more are opened.
        fn open_keys(sealed: Vec<Vec<u8>>) -> Vec<Vec<u8>>;
        /// The files of a tree block. None: it is not this account's tree
        /// (not a box of its key in this app, or not a tree).
        fn tree_open(block: Vec<u8>) -> Option<Vec<$crate::HostFile>>;
        /// THE ACCOUNT'S NEW LIST OF FILES AT A HOST, sealed, and the
        /// signed update that makes it the root. `last`: the root as the
        /// host last answered it (`RootAck` bytes; empty: none). `tree`:
        /// the block of the list that root names (empty: none). The plugin
        /// opens that list ITSELF and compares: where a file that was kept
        /// is no longer kept by the new list (deleted, or replaced by
        /// other content), THE PERSON IS ASKED by the client, naming the
        /// files and the host, before anything is signed. None: the
        /// account has no key roots.
        fn tree_root(domain: String, last: Vec<u8>, tree: Vec<u8>, files: Vec<$crate::HostFile>) -> Option<$crate::TreeRoot>;
        /// The account's signed word that it no longer keeps these blocks
        /// (`SignedDrop` bytes, to `POST …/v1/drop`). Signed ONLY for
        /// blocks the list the host holds now (`last`, `tree`, as in
        /// `tree_root`) does not name: a part of a listed file is refused.
        fn drop_body(domain: String, last: Vec<u8>, tree: Vec<u8>, cids: Vec<Vec<u8>>) -> Vec<u8>;
        /// WHO MAY READ ONE FILE of the list the host holds now (`last`,
        /// `tree`): the account's signed word (`SignedPermit` bytes, to
        /// `POST …/v1/permission`). `read` 1 anyone, with no sign-in, AND
        /// THE ACCOUNT PAYS FOR THEIR READS: the person is asked by the
        /// client first, with the file's name, the host, and that they pay
        /// for every read. 2 anyone signed in at the host (the reader
        /// pays); 3 the accounts in `readers` and the owner (at most 64;
        /// none: the owner alone).
        fn permit_body(domain: String, last: Vec<u8>, tree: Vec<u8>, path: String, read: u8, readers: Vec<String>) -> Vec<u8>;
        /// A HOST'S SIGNED STATEMENT of what this account used in a month
        /// (`…/v1/statement`, the bytes as they came), CHECKED: about this
        /// account in this app at the host verified for `domain`, signed
        /// by that host's key on chain, and charging what its own numbers
        /// give at its own prices. `state::OK`, or `state::NOT_VERIFIED`
        /// with the numbers left at zero.
        fn host_statement(domain: String, body: Vec<u8>) -> $crate::Statement;
        /// ONE PAGE OF THE HOST'S LIST OF THE ACCOUNT'S BLOCKS
        /// (`GET …/v1/blocks`, the bytes as they came), read: for the
        /// page's sweep of blocks no root names. Nothing is signed or
        /// decided here; what the sweep drops still goes through
        /// `drop_body`, which signs for no block the list names.
        fn kept_blocks(list: Vec<u8>) -> $crate::Kept;
    }
        }
    };
}
