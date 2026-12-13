//! WHAT `x-files` AND ITS CLIENTS SAY TO EACH OTHER (`../../XFILES.md`):
//! the records as they cross (pssz), the bytes each signature is over,
//! and the checks each end makes. ONE copy, used by the node's service,
//! by the Files app's client plugin and by the Hosts app's: what one end
//! signs is, byte for byte, what the other checks.
//!
//! TWO KINDS OF SIGNATURE, never mixed:
//! - THE HOST'S, under the key in its `hosts` row (P-256, a key of the node's vault; r‖s, low s)
//!   over `sha256(tag ‖ pssz(record))` with a tag for each use
//!   ([`CHALLENGE_TAG`], [`ACK_TAG`]).
//! - THE ACCOUNT'S, under its signing key IN ONE APP (key roots;
//!   `psibase_app_keys::sign_for`), bound by that function to the network,
//!   the account, the app and a context label that names the record's
//!   type and version ([`context`]). The vault makes it; nothing here does.

use psibase_app_keys as keys;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const VERSION: u32 = 1;
/// What every door but the operator's begins with. A later version is
/// served BESIDE this one (`/v2/...`) by the same install; `/v1` is then
/// still answered as it is here.
pub const PATH: &str = "/v1";
/// What a host can do, as `/v1/whoami` lists it (`WhoAmI::features`). A
/// client uses a door only if its word is listed. Words are added, never
/// changed or reused.
pub mod feature {
    /// Blocks by content id, the account's own.
    pub const BLOCKS: &str = "blocks";
    /// Countersigned root updates.
    pub const ROOTS: &str = "roots";
    /// THE LIVE SET (`live`): a root update is an order that also says
    /// which stored blocks it adopts and which it releases; the host
    /// frees by itself what no root adopted within its window.
    pub const LIVE_SET: &str = "live-set";
    /// A host built for tests: its window may be under `live::MIN_WINDOW_MS`.
    /// No client stores anything that matters at such a host.
    pub const TEST_WINDOW: &str = "test-window";
    /// Who may read each file, set by its owner: anyone, anyone signed
    /// in, or the accounts on a list (`read`, `POST /v1/permission`,
    /// `GET /v1/read/...`).
    pub const PERMISSIONS: &str = "permissions";
    /// `Range` on every read.
    pub const RANGE: &str = "range";
    /// Reads stop when the month's charge passes what the account paid in
    /// advance plus the host's `credit_limit`.
    pub const ALLOWANCE: &str = "allowance";
    /// Signed statements of use, month by month.
    pub const STATEMENT: &str = "statement";
    /// `POST /v1/as`: one request in an envelope, the session's token in
    /// the body (for a client that can set no header: a client plugin).
    pub const ENVELOPE: &str = "envelope";
    /// Storing a block is refused, as reads are, while the account owes
    /// more than it has paid in advance plus what the host lets it run up.
    pub const WRITE_BOUND: &str = "write-bound";
    /// `GET /v1/account`: what the account uses at the host in every app,
    /// answered to a session of any of its apps.
    pub const ACCOUNT: &str = "account";
    /// A permission is taken only as the account's signed order
    /// (`PermitOrder`), never on a session alone; what is kept and what
    /// goes, only by a signed root update (`RootOrder`).
    pub const ORDERS: &str = "orders";
    /// STUN/TURN addresses and short-lived credentials (listed only where
    /// the node's owner configured a relay).
    pub const ICE: &str = "ice";
    /// RESERVED, not served by this version: `receipts` (triple-signed
    /// receipts over root updates, settlement), `mirror` (a host keeping a
    /// copy of another host's blocks), `host-keys` (several keys for one
    /// host), `charge` (refusal by prepaid balance).
    /// Also reserved: `ticket` (a signed-in reader's short-lived address
    /// for one file, so that a plain `src` plays it), `sealed-readers` (a sealed file's key boxed to each listed reader),
    /// `trial` and `sponsored` (a host giving bytes away to readers who
    /// are not signed in).
    pub const RESERVED: &[&str] = &[
        "receipts",
        "mirror",
        "host-keys",
        "charge",
        "ticket",
        "sealed-readers",
        "trial",
        "sponsored",
    ];
}
/// What begins the bytes a host signs under a statement of use.
pub const STATEMENT_TAG: &[u8] = b"psibase/x-files/statement/v1";
/// The node-local service's account: a host serves it at `x-files.<domain>`.
pub const SERVICE: &str = "x-files";
/// What begins the bytes a host signs in answer to a challenge.
pub const CHALLENGE_TAG: &[u8] = b"psibase/x-files/challenge/v1";
/// What begins the bytes a host signs when it takes a root update.
pub const ACK_TAG: &[u8] = b"psibase/x-files/root-ack/v2";
/// What begins the bytes `Root::delta` is the hash of.
pub const DELTA_TAG: &[u8] = b"psibase/x-files/root-delta/v1";

/// The context labels of the account's signatures and boxes: a record's
/// type and version. A signature for one is a signature for no other, and
/// for nothing else the account's key in the app ever signs.
pub mod context {
    pub const SESSION: &[u8] = b"x-files.Session.v1";
    pub const ROOT: &[u8] = b"x-files.Root.v2";
    /// A file's content key, sealed to the account's own key in the app.
    pub const FILE_KEY: &[u8] = b"x-files.FileKey.v1";
    /// An account's tree at a host (`Tree`), sealed to the account itself.
    pub const TREE: &[u8] = b"x-files.Tree.v1";
    /// Who may read the account's blocks (`PermitOrder`).
    pub const PERMIT: &[u8] = b"x-files.Permit.v1";
}

/// The most a session may last.
pub const MAX_SESSION_MS: u64 = 60 * 60 * 1000;
/// How long a host's nonce may wait for its session statement.
pub const NONCE_MS: u64 = 2 * 60 * 1000;
/// How far a host's clock and a client's may differ in a challenge.
pub const CLOCK_SKEW_MS: u64 = 5 * 60 * 1000;
/// The most a block is: one part of a file (the profile unixfs-v1-2025).
pub const MAX_BLOCK: usize = 1 << 20;
/// How far behind the present a node's head block may be and still vouch
/// for what the chain says (an account's key roots, its own row).
pub const MAX_LAG_MS: u64 = 60 * 1000;
/// Why a host answers 503, in its `X-Files-State` header: a word a client
/// shows in its own plain words.
pub mod state {
    /// Its head block is over `MAX_LAG_MS` old: it cannot vouch for the chain.
    pub const CATCHING_UP: &str = "catching-up";
    /// Its owner has not said which host account it is.
    pub const NOT_SET_UP: &str = "not-set-up";
    pub const NO_CHAIN: &str = "no-chain";
    /// It cannot sign now: its node's vault is locked (as after every
    /// start, until an administrator signs in), or the node has none yet.
    pub const LOCKED: &str = "locked";
    /// 503 at `/v1/ice`: the host names a relay and its node's vault is
    /// open, but no administrator has typed the relay's secret into it,
    /// so no credential can be made. NOT `locked`: unlocking changes
    /// nothing here.
    pub const NO_RELAY_SECRET: &str = "no-relay-secret";
    /// 429: what the account has used and the host has not drawn for is
    /// more than it has paid in advance plus what this host lets an account
    /// run up
    /// (`credit_limit` in its listing). Reads and relay credentials stop;
    /// nothing is deleted. The answer says the three figures
    /// (`X-Files-Owed`, `X-Files-Grace`, `X-Files-Balance`).
    pub const OVER_ALLOWANCE: &str = "over-allowance";
    /// 429: asked too often (credentials for the relay).
    pub const TOO_OFTEN: &str = "too-often";
    /// 401 at `/v1/read/...`: the file is not one anyone may read, and no
    /// session was sent. (Also what is answered for a file that is not
    /// there: who is not signed in learns nothing about what an account
    /// keeps.)
    pub const SIGN_IN: &str = "sign-in";
    /// 404 at `/v1/read/...`, to a signed-in reader: there is no file of
    /// that id there that this reader may read (not on its list, or not
    /// there at all: the two are answered alike).
    pub const NOT_LISTED: &str = "not-listed";
    /// 422 at `POST /v1/root`: the order adopts a block this account has
    /// not stored here in this app (or whose window passed). The answer's
    /// body is `live::Missing`. Said alike for a block nobody stored and
    /// for one only another account stored.
    pub const NOT_STORED: &str = "not-stored";
    /// 422: the order releases a block that is not live for this account
    /// in this app; or a permission names one.
    pub const NOT_LIVE: &str = "not-live";
    /// 422: after the order the host's live set would not be the one the
    /// root says it names (`Root::blocks`, `Root::set`), or the root's
    /// own block would not be live.
    pub const MISMATCH: &str = "mismatch";
    /// 413: more than `live::ORDER_IDS` ids in one order.
    pub const TOO_MANY: &str = "too-many";
    /// THE CLIENT'S OWN, never a host's answer: the host publishes a
    /// window under `live::MIN_WINDOW_MS` and nothing is stored there.
    pub const WINDOW_TOO_SHORT: &str = "window-too-short";
    /// 400: the request uses something of a later version (`?t=` at
    /// `/v1/read/...`) that this node does not serve.
    pub const UNKNOWN_FEATURE: &str = "unknown-feature";
    /// 404 at `/v1/ice`: this host runs no relay.
    pub const NO_RELAY: &str = "no-relay";
}
/// A file of an account's tree at a host. THE CLIENT'S RECORD: the host
/// holds it sealed and never reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TreeFile {
    /// `folder/name`: no leading `/`, no empty name, no `.` or `..`.
    pub path: String,
    /// The file's own bytes.
    pub size: u64,
    /// The content id of the file's PLAIN bytes (`unixfs-v1-2025`, text):
    /// what says two copies are the same file, wherever they are kept.
    pub cid: String,
    /// The file's content key sealed to the account (`context::FILE_KEY`);
    /// empty: the file is stored unsealed and the host can read it.
    pub sealed_key: Vec<u8>,
    /// The content ids (binary) of the blocks stored at the host, in order.
    pub parts: Vec<Vec<u8>>,
    /// When it was put here (milliseconds).
    pub time_ms: u64,
    /// WHO THE ACCOUNT SHARES IT WITH: 0, nobody (the owner alone);
    /// otherwise a level of [`read`]. The host knows no file: this is the
    /// account's own record of the level it gave EVERY block of the file
    /// (`live::ids_of`), and the level its new blocks are adopted with
    /// when the file changes (`RootOrder::share`).
    pub read: u8,
    /// For `read::LIST`: the accounts (1 to `read::MAX_READERS`).
    pub readers: Vec<String>,
}

/// An account's tree at a host: every file it keeps there. Sealed to the
/// account under `context::TREE`, it is ONE block (at most `MAX_BLOCK`
/// sealed), and that block's content id is the account's root.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Tree {
    pub version: u32,
    /// In the order of their paths, each path once.
    pub files: Vec<TreeFile>,
    /// THE FOLDERS THE ACCOUNT SHARED, each with the level it was shared
    /// at, in the order of their paths, each once. A folder is not a thing
    /// a host knows, nor one the list has otherwise: this is what a file
    /// put into a shared folder LATER takes its level from
    /// ([`folder_of`]), so that it is adopted shared in its own root
    /// order.
    pub folders: Vec<TreeFolder>,
}

/// A folder the account shared whole.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TreeFolder {
    /// As a file's path, with no `/` after it.
    pub path: String,
    /// A level of [`read`]; never 0 (a folder shared with nobody is not
    /// in the list).
    pub read: u8,
    /// For `read::LIST`: the accounts.
    pub readers: Vec<String>,
}

fn path_fault(path: &str) -> bool {
    path.is_empty()
        || path.len() > 1024
        || path
            .split('/')
            .any(|name| name.is_empty() || name == "." || name == "..")
}

/// Whether `path` is `folder` itself or under it.
pub fn is_under(path: &str, folder: &str) -> bool {
    path == folder
        || (path.len() > folder.len()
            && path.starts_with(folder)
            && path.as_bytes()[folder.len()] == b'/')
}

/// THE SHARED FOLDER A NEW FILE AT `path` IS IN: the nearest one above
/// it (the deepest), if any. Its level is the file's.
pub fn folder_of<'a>(folders: &'a [TreeFolder], path: &str) -> Option<&'a TreeFolder> {
    folders
        .iter()
        .filter(|folder| folder.path != path && is_under(path, &folder.path))
        .max_by_key(|folder| folder.path.len())
}

/// Why `tree` is not one, in words; `None`: it is.
pub fn tree_fault(tree: &Tree) -> Option<&'static str> {
    if tree.version != VERSION {
        return Some("a tree of a version this code does not know");
    }
    let mut last: Option<&str> = None;
    for file in &tree.files {
        if path_fault(&file.path) {
            return Some("a path that is not one");
        }
        if last.is_some_and(|last| last >= file.path.as_str()) {
            return Some("the files are not in the order of their paths, each once");
        }
        last = Some(&file.path);
        if file.parts.iter().any(|part| cid_parts(part).is_none()) {
            return Some("a part that is not a content id");
        }
        if file.parts.is_empty() != (file.size == 0) {
            return Some("a file's parts do not match its size");
        }
        if (file.read != 0 && !read::known(file.read))
            || file.readers.len() > read::MAX_READERS
            || (file.read == read::LIST) == file.readers.is_empty()
        {
            return Some("a file shared with a level that is not one");
        }
    }
    let mut last: Option<&str> = None;
    for folder in &tree.folders {
        if path_fault(&folder.path) {
            return Some("a path that is not one");
        }
        if last.is_some_and(|last| last >= folder.path.as_str()) {
            return Some("the folders are not in the order of their paths, each once");
        }
        last = Some(&folder.path);
        if !read::known(folder.read)
            || folder.readers.len() > read::MAX_READERS
            || (folder.read == read::LIST) == folder.readers.is_empty()
        {
            return Some("a folder shared with a level that is not one");
        }
    }
    None
}

/// The most blocks one page of a listing names.
pub const LIST_PAGE: usize = 1000;

/// `GET /whoami`: which account this node says it is. NOT SIGNED: it is
/// the domain's word (its certificate's), and is believed only together
/// with the chain's row for that account and a signed challenge.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct WhoAmI {
    pub version: u32,
    /// "": the node's owner has not said which account it is.
    pub account: String,
    /// The domains the account claims on chain, as this node reads them.
    pub domains: Vec<String>,
    /// The node's signing key (33 bytes). The one that counts is the one
    /// in the account's row ON CHAIN; this is for the node's owner to
    /// publish there.
    pub key: Vec<u8>,
    /// The head block this node answered at, and its time.
    pub block: u32,
    pub block_ms: u64,
    /// What this host can do (`feature`).
    pub features: Vec<String>,
    /// THE WINDOW (`live`): how long a block this host took stays without
    /// a root update adopting it, in milliseconds.
    pub window_ms: u64,
}

/// `POST /challenge`, the body.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Challenge {
    /// 32 fresh random bytes of the client's.
    pub nonce: Vec<u8>,
    /// The domain the client believes it is talking to (no `x-files.`).
    pub domain: String,
}

/// What the host signs: who it is, at which domain, when, for which
/// question, and the nonce of its own that a session statement must carry.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ChallengeSigned {
    pub account: String,
    pub domain: String,
    pub time_ms: u64,
    pub nonce: Vec<u8>,
    /// 16 bytes; good for one session statement within [`NONCE_MS`].
    pub host_nonce: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ChallengeAnswer {
    pub signed: ChallengeSigned,
    pub signature: Vec<u8>,
}

/// THE SESSION STATEMENT: "I, `account`, in the app `app`, open a session
/// with the host `host` at `domain`, until `expires_ms`, in answer to
/// `host_nonce`." Signed by the account's key in `app`
/// ([`context::SESSION`]). It names ONE host and ONE domain: no other
/// host takes it, and the host that issued the nonce takes it once.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Session {
    pub host: String,
    pub domain: String,
    pub account: String,
    pub app: String,
    pub expires_ms: u64,
    pub host_nonce: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SessionRequest {
    pub session: Session,
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SessionAnswer {
    /// 32 random bytes: sent as `Authorization: Bearer <hex>`.
    pub token: Vec<u8>,
    pub expires_ms: u64,
    /// The block at which this node read the account's key roots.
    pub block: u32,
    /// The version of the roots it read.
    pub roots_version: u32,
}

/// THE ROOT UPDATE: "my files (in `app`, at this host) are now the tree
/// `root`; this is my update number `sequence`, after the one whose
/// digest is `previous`." Signed by the account ([`context::ROOT`]).
/// THE PLUGIN BUILDS IT; it signs no bytes anybody hands it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Root {
    pub account: String,
    pub app: String,
    pub host: String,
    pub domain: String,
    /// The content id of the tree's root block (36 bytes), or empty: no files.
    pub root: Vec<u8>,
    /// 1 for the first; each update is the last one's plus one.
    pub sequence: u64,
    /// What the account says it keeps under the root.
    pub bytes: u64,
    pub files: u32,
    pub time_ms: u64,
    /// [`root_digest`] of the update before; 32 zero bytes for the first.
    pub previous: Vec<u8>,
    /// HOW MANY BLOCKS THE ROOT NAMES, its own block among them (`live`).
    pub blocks: u64,
    /// [`live::set_of`] those blocks (32 bytes).
    pub set: Vec<u8>,
    /// [`live::delta_digest`] of the order's `adopt`, `release` and
    /// `share`: the account's signature of the root is its signature of
    /// the lists and of who may read what it adopts.
    pub delta: Vec<u8>,
}

/// `POST /v1/root`: THE ACCOUNT'S ONE SIGNED ORDER. "My root is now
/// `root`; of the blocks I stored here I ADOPT these, which it names; I
/// RELEASE these, which it names no longer." Taken whole or not at all.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RootOrder {
    pub root: Root,
    /// Content ids (36 bytes each); with `release` at most `live::ORDER_IDS`.
    pub adopt: Vec<Vec<u8>>,
    pub release: Vec<Vec<u8>>,
    /// WHO MAY READ BLOCKS THIS ORDER ADOPTS, from the moment they are
    /// adopted (at most `live::ORDER_SHARES`; every id one of `adopt`,
    /// each once). A file that is shared and then changed carries its
    /// level to its new parts HERE, in the order that names them: there
    /// is no moment at which a part is named and not yet readable by the
    /// file's readers. Blocks adopted and not listed here are the
    /// owner's alone. (A level for blocks ALREADY live is a permission
    /// order: `POST /v1/permission`.)
    pub share: Vec<Share>,
    /// The account's, over [`root_digest`] (`context::ROOT`).
    pub signature: Vec<u8>,
}

/// One level for some of the blocks a root order adopts.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Share {
    /// `read::PUBLIC`, `read::SIGNED_IN`, or `read::LIST` with readers.
    pub read: u8,
    /// For `read::LIST`: 1 to `read::MAX_READERS` accounts. Empty otherwise.
    pub readers: Vec<String>,
    pub cids: Vec<Vec<u8>>,
}

/// The host took the update: the statement, the account's signature, and
/// the host's over both with its own time and what IT measures as stored.
/// This pair of signatures is what a receipt will be built on.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RootAck {
    pub root: Root,
    pub signature: Vec<u8>,
    pub host_time_ms: u64,
    /// The bytes of the account's blocks in this app, as the host counts.
    pub host_bytes: u64,
    pub host_signature: Vec<u8>,
}

/// `POST /v1/as`: ONE REQUEST OF THIS VERSION IN AN ENVELOPE, for a client
/// that can say no header of its own (a client plugin's request to an
/// outside host carries none). What the headers would have said is here:
/// the session's token (never in an address), the part asked for, the
/// form of the answer. The node answers it exactly as the request itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Enveloped {
    /// 32 bytes, or empty for a door that needs no session.
    pub token: Vec<u8>,
    /// `GET` or `POST`.
    pub method: String,
    /// The door under `/v1`, beginning with `/` (never `/as`).
    pub path: String,
    /// `bytes=<first>-<last>`, or empty.
    pub range: String,
    /// The answer's record as JSON; else its bytes.
    pub json: bool,
    pub body: Vec<u8>,
}

/// The answer to an `Enveloped`: always sent with status 200; the door's
/// own status, its `X-Files-State` word and, for a part, the whole's
/// size, are here.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct EnvelopedAnswer {
    pub status: u16,
    pub state: String,
    pub size: Option<u64>,
    pub body: Vec<u8>,
}

/// One app's part of `AccountUse`: what the account keeps and has used
/// under that app in the month `period` (year * 100 + month).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AppUse {
    pub app: String,
    pub bytes: u64,
    pub blocks: u32,
    pub period: u32,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub public_out: u64,
    pub relay_bytes: u64,
    pub requests: u64,
    pub byte_ms: u128,
    /// The month so far at the host's prices now.
    pub charge: u64,
}

/// `GET /v1/account`: THE ACCOUNT AT THIS HOST, IN EVERY APP (at most 64),
/// answered to a session of any one of them. Not signed: for showing (the
/// signed word is each app's statement). It names the apps the account
/// uses at this host and no file of any.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AccountUse {
    pub account: String,
    pub apps: Vec<AppUse>,
    pub storage_price: u64,
    pub net_price: u64,
    /// The most the host keeps for the account in one app.
    pub quota: u64,
    /// As in `Stats`: what is used and not drawn for, what may be run up,
    /// what is paid in advance, whether the administrator carries it.
    pub owed: u64,
    pub grace: u64,
    pub balance: Option<u64>,
    pub unlimited: bool,
    pub block: u32,
}

/// `GET /stats`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Stats {
    pub account: String,
    pub app: String,
    /// What the host holds for the account in this app.
    pub bytes: u64,
    pub blocks: u32,
    /// As the account's last root update said.
    pub files: u32,
    /// The last update the host took, or none.
    pub root: Option<RootAck>,
    /// The host's prices as its row on chain has them at `block`.
    pub storage_price: u64,
    pub net_price: u64,
    pub cpu_price: u64,
    pub credit_limit: u64,
    /// This period (a calendar month, UTC; `period` is year * 100 + month).
    pub period: u32,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub requests: u64,
    /// Byte-milliseconds stored this period: the sum over time of `bytes`.
    /// Storage is billed by time; this is what a bill is computed from.
    pub byte_ms: u128,
    pub block: u32,
    /// The most bytes the host keeps for one account in one app.
    pub quota: u64,
    /// What this period costs so far, in this app, at the prices above
    /// (`charge`).
    pub charge: u64,
    /// Bytes of this account's PUBLIC files read this period with no
    /// session: the account pays for them. (A signed-in reader pays for
    /// its own: `read::pays`.)
    pub public_out: u64,
    /// Bytes the host's relay carried for this account this period.
    pub relay_bytes: u64,
    /// What the account has paid this host in advance, the host has not
    /// drawn, and no notice of the account's will free: its deposit on
    /// chain, now, less what is under a notice. None: deposits are not set
    /// up on this network.
    pub balance: Option<u64>,
    /// What THIS account may run up before it must have paid: the host's
    /// `credit_limit`, or the figure the node's administrator set for this
    /// account (higher, lower, or 0).
    pub grace: u64,
    /// The node's administrator carries this account: it is never refused
    /// for what it has used. It is metered and has statements all the same.
    pub unlimited: bool,
    /// WHAT THE ACCOUNT HAS USED AT THIS HOST AND THE HOST HAS NOT DRAWN
    /// FOR: every month's charge, in every app, less all the host's claims
    /// on chain. It does not start again with a month. WHAT IS LEFT is
    /// `balance + grace - owed`: when nothing is, reads and relay
    /// credentials are refused (`over-allowance`) and nothing is deleted.
    pub owed: u64,
}

/// `GET /v1/statement[?period=<year * 100 + month>]`: what an account
/// used at a host in one calendar month (UTC), and what that costs at the
/// host's prices. SIGNED BY THE HOST KEY (`statement_digest`).
///
/// WHAT AN ACCOUNT CAN CHECK ITSELF: `root_sequence` and `root_hash` are
/// its own last countersigned root; `bytes` and `byte_ms` follow from the
/// roots it signed and when; `bytes_in`, `bytes_out` from what its own
/// client sent and read; the prices from the host's row on chain at
/// `block`; `charge` from those by `charge_of`. `public_out` and
/// `relay_bytes` are the host's own count: the account sees them here and
/// cannot recompute them (a later version has the relay and the reader
/// sign for them: `feature::RESERVED`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Statement {
    pub host: String,
    pub domain: String,
    pub account: String,
    pub app: String,
    /// Year * 100 + month.
    pub period: u32,
    /// The month is over: these numbers do not change again.
    pub closed: bool,
    /// When the host made this statement.
    pub time_ms: u64,
    /// Held when the statement was made (a closed month: at its end).
    pub bytes: u64,
    pub blocks: u32,
    /// Byte-milliseconds stored in the month.
    pub byte_ms: u128,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub public_out: u64,
    pub relay_bytes: u64,
    pub requests: u64,
    /// The host's prices as its row on chain had them at `block`, when
    /// the statement was made (a closed month: when it was closed).
    pub storage_price: u64,
    pub net_price: u64,
    pub cpu_price: u64,
    pub block: u32,
    /// `charge_of` these numbers at these prices.
    pub charge: u64,
    /// The account's last root update the host took (0, empty: none).
    pub root_sequence: u64,
    /// `sha256(pssz(that Root))`.
    pub root_hash: Vec<u8>,
    /// What the host lets THIS account run up before it must have paid:
    /// its `credit_limit` on chain at `block`, or the figure its
    /// administrator set for this account.
    pub grace: u64,
    /// What the account had paid in advance and not used, when the
    /// statement was made. None: see `Stats.balance`.
    pub balance: Option<u64>,
    /// See `Stats.unlimited`.
    pub unlimited: bool,
    /// See `Stats.owed`: when the statement was made.
    pub owed: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SignedStatement {
    pub statement: Statement,
    pub host_signature: Vec<u8>,
}

/// `GET /v1/statements`: the months a statement can be asked for, the
/// present one last.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Periods {
    pub periods: Vec<u32>,
}

// ---- months ----------------------------------------------------------------

/// The calendar month (UTC) a time is in: year * 100 + month.
pub fn period_of(ms: u64) -> u32 {
    // Days since 1970-01-01 to (year, month), proleptic Gregorian.
    let days = (ms / 86_400_000) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    (year * 100 + month) as u32
}

/// The first millisecond after the month `period`.
pub fn period_end(period: u32) -> u64 {
    let (mut year, mut month) = ((period / 100) as i64, (period % 100) as i64 + 1);
    if month > 12 {
        (year, month) = (year + 1, 1);
    }
    // Days from 1970-01-01 to the first of that month.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    ((era * 146_097 + doe - 719_468).max(0) as u64) * 86_400_000
}

/// What is stored, and for how long it has been in the month `period`,
/// counted up to `at_ms`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Meter {
    pub bytes: u64,
    pub period: u32,
    pub byte_ms: u128,
    pub at_ms: u64,
}

/// Brings a meter to `now`. EACH MONTH THAT ENDED on the way is handed to
/// `ended` as it stood at its last millisecond, and the next begins at
/// zero: what is stored is counted in each month for exactly the time it
/// was stored in it, also across months in which nothing was asked. A
/// clock that went back changes nothing.
pub fn advance(meter: &mut Meter, now: u64, mut ended: impl FnMut(&Meter)) {
    let period = period_of(now);
    // (At most twenty years of months in one step.)
    for _ in 0..240 {
        if meter.period >= period {
            break;
        }
        let end = period_end(meter.period).max(meter.at_ms);
        meter.byte_ms += meter.bytes as u128 * (end - meter.at_ms) as u128;
        meter.at_ms = end;
        ended(meter);
        meter.period = period_of(end).max(meter.period + 1);
        meter.byte_ms = 0;
    }
    if meter.period < period {
        meter.period = period;
        meter.byte_ms = 0;
        meter.at_ms = now;
    }
    meter.byte_ms += meter.bytes as u128 * now.saturating_sub(meter.at_ms) as u128;
    meter.at_ms = meter.at_ms.max(now);
}

pub const GB: u128 = 1_000_000_000;
/// Thirty days, in milliseconds: the "month" a storage price is for.
pub const PRICE_MONTH_MS: u128 = 30 * 86_400_000;

/// What a month's use costs at a host's prices, rounded DOWN, each part
/// by itself: storage (`storage_price` for one GB kept thirty days), and
/// transfer (`net_price` for one GB sent or received: stored by the
/// account, read by it, read by the public from it, carried by the
/// relay). `cpu_price` (per second of handling) is in the statement and
/// NOT charged in v1: this version does not measure that time.
pub fn charge_of(statement: &Statement) -> u64 {
    let moved = statement.bytes_in as u128
        + statement.bytes_out as u128
        + statement.public_out as u128
        + statement.relay_bytes as u128;
    charge(
        statement.byte_ms,
        moved,
        statement.storage_price,
        statement.net_price,
    )
}

/// The same, from the numbers: byte-milliseconds kept and bytes moved.
pub fn charge(byte_ms: u128, moved: u128, storage_price: u64, net_price: u64) -> u64 {
    let storage = byte_ms.saturating_mul(storage_price as u128) / (GB * PRICE_MONTH_MS);
    let transfer = moved.saturating_mul(net_price as u128) / GB;
    u64::try_from(storage.saturating_add(transfer)).unwrap_or(u64::MAX)
}

/// The digest the host signs under a statement (as its other signatures: the tag, then the record).
pub fn statement_digest(statement: &Statement) -> [u8; 32] {
    tagged(STATEMENT_TAG, &[&psio::to_pssz(statement)])
}

/// A statement as a client takes one: signed by the key ON CHAIN for the
/// host it names, about this account and app, with the charge its own
/// numbers give.
pub fn check_statement(
    signed: &SignedStatement,
    host: &str,
    domain: &str,
    account: &str,
    app: &str,
    host_key: &[u8],
) -> Result<(), &'static str> {
    let s = &signed.statement;
    if s.host != host || s.domain != domain || s.account != account || s.app != app {
        return Err("a statement about somebody else");
    }
    if s.charge != charge_of(s) {
        return Err("the charge is not what the statement's own numbers give");
    }
    if !host_verify(host_key, &statement_digest(s), &signed.host_signature) {
        return Err("the statement is not signed by this host's key on chain");
    }
    Ok(())
}

/// WHO MAY READ A FILE, one of three levels, set by the account that keeps
/// it (`POST /v1/permission`) and changed by it at any time. The numbers
/// are stored and sent: they do not change.
pub mod read {
    /// ANYONE, with no sign-in. A READER WHO IS SIGNED IN PAYS FOR WHAT IT
    /// READS, here as at every level; THE OWNER PAYS for the reads by
    /// nobody known (no session): marking a file public is accepting that
    /// charge (`public_out`, the owner's allowance).
    pub const PUBLIC: u8 = 1;
    /// Anyone signed in at this host, in any app. The reader pays.
    pub const SIGNED_IN: u8 = 2;
    /// The accounts on the file's list, signed in in the file's app; the
    /// owner always. With an empty list (what every block is when stored):
    /// the owner alone. The reader pays.
    pub const LIST: u8 = 3;
    /// The most accounts on one file's list.
    pub const MAX_READERS: usize = 64;

    pub fn known(level: u8) -> bool {
        (PUBLIC..=LIST).contains(&level)
    }
    /// Whose allowance a read by somebody other than the owner is counted
    /// in and refused by.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Pays {
        /// The signed-in account that asks (`bytes_out`).
        Reader,
        /// The account that keeps the file (`public_out`).
        Owner,
    }
    /// WHO PAYS for a read by somebody other than the owner. THE ONE PLACE
    /// THIS IS DECIDED, by the level AND whether the request carries a
    /// session: the one signed-in user pays for everything it does while
    /// signed in, a public file included; the owner pays only for a public
    /// file read with no session. `None`: nobody can be charged (no
    /// session, and the file is not public), so there is no such read.
    ///
    /// The answer for a reader does not change when the reader has used up
    /// its allowance: it is refused, the owner is not charged instead (or
    /// a reader would move its bill to the owner by overdrawing).
    pub fn pays(level: u8, session: bool) -> Option<Pays> {
        match (session, level) {
            (true, _) => Some(Pays::Reader),
            (false, PUBLIC) => Some(Pays::Owner),
            (false, _) => None,
        }
    }
}

/// `POST /v1/permission`: who may read these files of the account's (each
/// by its top block's id, or a single block by its own), from now on.
/// A file read by its top block is governed by THAT block's permission;
/// its parts need none of their own (and by their own ids are read as
/// their own permission says: the owner alone, unless set).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Permit {
    /// Content ids (36 bytes each), at most `live::ORDER_IDS`: a whole
    /// file's blocks (its own id's and every part's) go in one order.
    pub cids: Vec<Vec<u8>>,
    /// `read::PUBLIC`, `read::SIGNED_IN` or `read::LIST`.
    pub read: u8,
    /// For `read::LIST`: the accounts that may read, beside the owner
    /// (at most `read::MAX_READERS`; the whole list, replacing the one
    /// before). Empty otherwise.
    pub readers: Vec<String>,
}
/// THE ACCOUNT'S SIGNED WORD FOR A PERMISSION (`context::PERMIT`): the
/// host changes who may read only on this, never on a session alone. So
/// what holds a session (a page) cannot make a file public: the key that
/// signs is the vault's, asked by the plugin.
///
/// AN ORDER IS TAKEN ONCE AND NEVER AFTER A LATER ONE. `sequence` is the
/// root the account looked at when it signed (0: it has none here): the
/// host takes the order only while that is still its root
/// (409 otherwise: read again, sign again). And the host keeps the
/// `time_ms` of the last order it took for the account in the app and
/// takes only a GREATER one (409): an old order played again after a
/// later one, by whatever holds a session, changes nothing, so readers
/// taken off a list stay off it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct PermitOrder {
    pub account: String,
    pub app: String,
    pub host: String,
    pub domain: String,
    pub sequence: u64,
    /// When it was signed: taken within `CLOCK_SKEW_MS` of the host's
    /// clock, and only if later than the last one taken.
    pub time_ms: u64,
    pub permit: Permit,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SignedPermit {
    pub order: PermitOrder,
    pub signature: Vec<u8>,
}
pub fn permit_digest(order: &PermitOrder) -> [u8; 32] {
    sha256(&psio::to_pssz(order))
}

/// THE HOST'S CHECK OF A SIGNED ORDER (a permission): it is this
/// session's account and app, for this host at this name, signed by the
/// account's key in the app under the order's own label.
#[allow(clippy::too_many_arguments)]
pub fn check_order(
    named: (&str, &str, &str, &str),
    me: &str,
    domain: &str,
    account: &str,
    app: &str,
    chain_id: &[u8; 32],
    app_sig_key: &[u8; 33],
    label: &[u8],
    digest: &[u8; 32],
    signature: &[u8],
) -> Result<(), &'static str> {
    let (of_account, of_app, of_host, of_domain) = named;
    if of_host != me || of_domain != domain {
        return Err("this order is for another host");
    }
    if of_account != account || of_app != app {
        return Err("this order is another account's");
    }
    let (Some(account), Some(app)) = (number_of(account), number_of(app)) else {
        return Err("not an account and an app");
    };
    if !keys::verify_for(
        app_sig_key,
        &keys::Scope {
            chain_id: *chain_id,
            account,
            app,
        },
        label,
        digest,
        signature,
    ) {
        return Err("the order is not signed by this account's key in this app");
    }
    Ok(())
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Permitted {
    /// How many of them are the account's and are now as asked.
    pub blocks: u32,
}

/// `GET /v1/ice`: where the host's relay is, and a credential for it that
/// ends at `expires_ms`. As a page hands it to `RTCPeerConnection`:
/// `{ urls, username, credential }`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Ice {
    /// `stun:`, `turn:` and `turns:` addresses, as the node's owner wrote them.
    pub urls: Vec<String>,
    pub username: String,
    pub credential: String,
    pub expires_ms: u64,
    /// Ask again this long before the end (milliseconds): a call that is
    /// still going then gets a fresh credential in time.
    pub refresh_ms: u64,
}

// ---- the swarm pass (PsiTube: viewers of one video finding each other) -----

/// What begins the bytes a host signs when it gives a swarm pass.
pub const SWARM_PASS_TAG: &[u8] = b"psibase/x-files/swarm-pass/v1";
/// How long a pass is good for. It is used once, at once.
pub const SWARM_PASS_MS: u64 = 30_000;
/// HOW FAR THE TRACKER'S CLOCK AND THE HOST'S MAY DIFFER (each way) and a
/// pass still admit. Its own number, not the session check's: a pass is
/// good at the tracker from `SWARM_PASS_SKEW_MS` before the host made it
/// until `SWARM_PASS_SKEW_MS` after the host's end for it, and the tracker
/// remembers a used id as long ([`swarm_pass_forget_ms`]).
pub const SWARM_PASS_SKEW_MS: u64 = 30_000;
/// The most passes a host gives an account in an app in a minute (a
/// socket needs one; a page holds a few sockets and opens them again
/// when they drop).
pub const SWARM_PASSES_PER_MINUTE: u32 = 12;
/// The most characters a pass has as text (hex of its pssz).
pub const SWARM_PASS_TEXT: usize = 1024;

/// `POST /v1/swarm-pass`, with a session: the manifest block (a raw
/// block's 36-byte id) of the video whose viewers the asker wants to meet.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SwarmPassAsk {
    pub manifest: Vec<u8>,
}

/// THE HOST'S WORD THAT AN ACCOUNT MAY READ A VIDEO'S MANIFEST NOW, for
/// the network's tracker (`x-swarm`), which admits one socket for it. It
/// says nothing else and opens nothing at the host.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SwarmPass {
    /// THE NETWORK THE PASS IS FOR: its chain id (32 bytes), as a session
    /// challenge has it. A tracker of another network takes no such pass.
    pub chain: Vec<u8>,
    /// The host that signed: its account, whose key the Hosts registry has.
    pub host: String,
    /// 16 random bytes: a pass is taken once.
    pub id: Vec<u8>,
    /// The manifest block's id (36 bytes, raw): the swarm.
    pub manifest: Vec<u8>,
    /// Who may join.
    pub account: String,
    /// Whose usage the tracker's work is counted to (today: `account`).
    pub charged: String,
    pub expires_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SignedSwarmPass {
    pub pass: SwarmPass,
    /// The host key's, over [`swarm_pass_digest`].
    pub signature: Vec<u8>,
}

/// What the host's signature of a pass is over.
pub fn swarm_pass_digest(pass: &SwarmPass) -> [u8; 32] {
    tagged(SWARM_PASS_TAG, &[&psio::to_pssz(pass)])
}

/// A pass as it rides in a socket's address (a browser's socket carries no header).
pub fn swarm_pass_text(signed: &SignedSwarmPass) -> String {
    hex(&psio::to_pssz(signed))
}

/// THE COUNT OF PASSES GIVEN IN THE MINUTE, one more asked at `now_ms`:
/// `given` is the minute's start and how many it has (None: none was
/// ever given). Answers what to keep and whether this one is given: a
/// minute that ended starts again at `now_ms`; a full minute gives none
/// and counts none.
pub fn swarm_pass_count(given: Option<(u64, u32)>, now_ms: u64) -> ((u64, u32), bool) {
    let (from_ms, count) = match given {
        Some((from_ms, count)) if now_ms.saturating_sub(from_ms) < 60_000 => (from_ms, count),
        _ => (now_ms, 0),
    };
    if count >= SWARM_PASSES_PER_MINUTE {
        ((from_ms, count), false)
    } else {
        ((from_ms, count + 1), true)
    }
}

/// When a tracker may forget the id of a pass it took: no clock within
/// the tolerance admits the pass from then on.
pub fn swarm_pass_forget_ms(pass: &SwarmPass) -> u64 {
    pass.expires_ms.saturating_add(SWARM_PASS_SKEW_MS)
}

/// THE PASS `text` HOLDS, IF IT ADMITS NOW AT THE TRACKER OF THE NETWORK
/// `chain_id`: well made, for this network, not ended and not good for
/// longer than a pass may be (each by the tracker's clock, give or take
/// [`SWARM_PASS_SKEW_MS`]), and signed by the key `host_key(host)`
/// answers (the Hosts registry's key of that account). Whether its id
/// was used before is the tracker's to know.
pub fn swarm_pass_open(
    text: &str,
    now_ms: u64,
    chain_id: &[u8; 32],
    host_key: impl FnOnce(&str) -> Option<Vec<u8>>,
) -> Result<SwarmPass, &'static str> {
    if text.is_empty() || text.len() > SWARM_PASS_TEXT {
        return Err("not a pass");
    }
    let bytes = from_hex(text).ok_or("not a pass")?;
    let signed: SignedSwarmPass = psio::from_pssz(&bytes).map_err(|_| "not a pass")?;
    // (One spelling of a pass: what unpacks from other bytes is not it.)
    if psio::to_pssz(&signed) != bytes {
        return Err("not a pass");
    }
    let pass = &signed.pass;
    if pass.id.len() != 16
        || !matches!(cid_parts(&pass.manifest), Some((CODEC_RAW, _)))
        || pass.host.is_empty()
        || pass.account.is_empty()
        || pass.charged.is_empty()
    {
        return Err("not a pass");
    }
    if pass.chain != chain_id {
        return Err("a pass for another network");
    }
    if swarm_pass_forget_ms(pass) <= now_ms {
        return Err("the pass has ended");
    }
    if pass.expires_ms > now_ms + SWARM_PASS_MS + SWARM_PASS_SKEW_MS {
        return Err("not a pass");
    }
    let key = host_key(&pass.host).ok_or("not a host's pass")?;
    if !host_verify(&key, &swarm_pass_digest(pass), &signed.signature) {
        return Err("not a host's pass");
    }
    Ok(signed.pass)
}

/// How long a relay credential lasts, and how long before its end a
/// client asks for the next.
pub const ICE_MS: u64 = 60 * 60 * 1000;
pub const ICE_REFRESH_MS: u64 = 10 * 60 * 1000;
/// The most credentials one account is given in an hour, in one app.
pub const ICE_PER_HOUR: u32 = 30;

/// The relay's name for who is using it: `<when it ends, seconds>:<account>.<app>`.
/// THE STANDARD SHARED-SECRET SCHEME of TURN servers ("TURN REST API",
/// coturn's `use-auth-secret`): the relay recomputes the password from the
/// name and the secret it shares with this node, checks the time, and
/// needs no list of accounts and nothing from the chain.
pub fn ice_username(expires_ms: u64, account: &str, app: &str) -> String {
    format!("{}:{account}.{app}", expires_ms / 1000)
}

/// The account and app of a relay user name; None: not one of ours.
pub fn ice_user(username: &str) -> Option<(String, String)> {
    let (expires, who) = username.split_once(':')?;
    expires.parse::<u64>().ok()?;
    let (account, app) = who.split_once('.')?;
    (number_of(account).is_some() && number_of(app).is_some())
        .then(|| (account.to_string(), app.to_string()))
}

/// The password for a relay user name: base64 of HMAC-SHA1 of the name
/// under the shared secret (the scheme's own choice of hash).
pub fn ice_credential(secret: &[u8], username: &str) -> String {
    ice_credential_of(&hmac_sha1(secret, username.as_bytes()))
}

/// The same, from the MAC itself: a host's own code is handed the MAC by
/// the node's vault and never the secret.
pub fn ice_credential_of(mac: &[u8; 20]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(mac)
}

/// HMAC-SHA1: the relay scheme's own choice of hash, used for nothing else.
pub fn hmac_sha1(key: &[u8], bytes: &[u8]) -> [u8; 20] {
    use hmac::Mac;
    let mut mac = hmac::Hmac::<sha1::Sha1>::new_from_slice(key).expect("any length of key");
    mac.update(bytes);
    mac.finalize().into_bytes().into()
}

// ---- the host's nonce ------------------------------------------------------
//
// A CHALLENGE COSTS THE HOST NO ROW. The 16 bytes a session statement must
// carry are not kept anywhere when they are given: they SAY when they were
// made and carry a tag only this host can make (its key is in its memory).
//
//     seconds (4, big endian) | salt (4, random) | tag (8)
//     tag = mac("x-files.nonce.v1" | seconds | salt | domain)[..8]
//
// `mac` is HMAC-SHA256 under a key that never leaves the node's vault: this
// code is handed the function, not the key. The host checks the tag and the
// age with one MAC and no read, BEFORE it reads anything or checks any
// signature. The tag is not what makes a session the account's (its
// signature over the statement is); it is what lets the host throw away,
// for a hash, a statement that answers no challenge of its own. That a
// nonce is taken ONCE is a row written when a session is made, which only
// an account's signature causes.

fn nonce_tag(
    mac: &impl Fn(&[u8]) -> Option<[u8; 32]>,
    seconds: &[u8],
    salt: &[u8],
    domain: &str,
) -> Option<[u8; 8]> {
    let mut message = b"x-files.nonce.v1".to_vec();
    message.extend_from_slice(seconds);
    message.extend_from_slice(salt);
    message.extend_from_slice(domain.as_bytes());
    let mut tag = [0u8; 8];
    tag.copy_from_slice(&mac(&message)?[..8]);
    Some(tag)
}

/// The nonce a challenge at `domain` is answered with at `now_ms`. None: `mac` made nothing (the vault is locked).
pub fn host_nonce(
    mac: impl Fn(&[u8]) -> Option<[u8; 32]>,
    domain: &str,
    now_ms: u64,
    salt: [u8; 4],
) -> Option<[u8; 16]> {
    let seconds = ((now_ms / 1000) as u32).to_be_bytes();
    let mut nonce = [0u8; 16];
    nonce[..4].copy_from_slice(&seconds);
    nonce[4..8].copy_from_slice(&salt);
    nonce[8..].copy_from_slice(&nonce_tag(&mac, &seconds, &salt, domain)?);
    Some(nonce)
}

/// Whether `nonce` is one this host gave at `domain` and it is not older
/// than [`NONCE_MS`] (nor from later than now, beyond a second's rounding).
pub fn host_nonce_live(
    mac: impl Fn(&[u8]) -> Option<[u8; 32]>,
    domain: &str,
    nonce: &[u8],
    now_ms: u64,
) -> bool {
    if nonce.len() != 16 {
        return false;
    }
    let made_ms = u32::from_be_bytes([nonce[0], nonce[1], nonce[2], nonce[3]]) as u64 * 1000;
    let Some(tag) = nonce_tag(&mac, &nonce[..4], &nonce[4..8], domain) else {
        return false;
    };
    // (Compared in full whatever the tag: nothing is learnt from how long this takes that 8 bytes would hide.)
    let same = tag
        .iter()
        .zip(&nonce[8..])
        .fold(0u8, |d, (a, b)| d | (a ^ b))
        == 0;
    same && made_ms <= now_ms.saturating_add(1000) && now_ms.saturating_sub(made_ms) <= NONCE_MS
}

/// HMAC-SHA256 (what a vault's `mac` is).
pub fn hmac_sha256(key: &[u8], bytes: &[u8]) -> [u8; 32] {
    use hmac::Mac;
    let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(key).expect("any length of key");
    mac.update(bytes);
    mac.finalize().into_bytes().into()
}

// ---- keeping a block's file while anybody pins it ---------------------------

/// THE RULE BY WHICH A HOST REMOVES THE FILE OF A BLOCK NOBODY PINS, and
/// stores a block, so that NO PIN IS EVER LEFT WITHOUT ITS FILE, whatever
/// two requests do at the same time. A file is not written or removed in
/// the same step as a row, so the row says what is going on:
///
///   removing: (1) `begin`, in one step on the row: only where no pin is
///   left, the row is MARKED; (2) the file is removed; (3) `end`: the row
///   goes, if it is still this removal's.
///
///   storing: (1) the file is written if it is not there; (2) `pin`, in one
///   step on the row: a MARKED row means wait (the file is going), anything
///   else takes the pin; (3) the file is looked for again and written if a
///   removal that had finished in between took it.
///
/// A pin taken before the mark stops the removal at (1); one asked for
/// after it waits. A removal that was begun and never ended (the node
/// stopped) is taken over after a time by `take_over`, by one request only.
/// `tests::no_pin_is_left_without_its_file` runs every order of the steps
/// of a removal and two stores.
pub mod keep {
    /// A block's row, as far as this rule reads it.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct Kept {
        pub pins: u32,
        /// 0: kept. Otherwise when its removal began.
        pub removing_ms: u64,
    }

    /// Removal, step 1: the row to write, if this removal may go on.
    pub fn begin(row: Option<Kept>, now_ms: u64) -> Option<Kept> {
        match row {
            None => Some(Kept {
                pins: 0,
                removing_ms: now_ms,
            }),
            Some(row) if row.pins == 0 && row.removing_ms == 0 => Some(Kept {
                pins: 0,
                removing_ms: now_ms,
            }),
            Some(_) => None,
        }
    }

    /// A removal begun at `seen_ms` and not ended: the row to write, if this request is the one that ends it.
    pub fn take_over(row: Option<Kept>, seen_ms: u64, now_ms: u64) -> Option<Kept> {
        row.filter(|row| {
            row.pins == 0 && row.removing_ms == seen_ms && seen_ms != 0 && now_ms != seen_ms
        })
        .map(|_| Kept {
            pins: 0,
            removing_ms: now_ms,
        })
    }

    /// Removal, step 3: whether the row goes (it is still the removal begun at `mine_ms`).
    pub fn end(row: Option<Kept>, mine_ms: u64) -> bool {
        row.is_some_and(|row| row.pins == 0 && row.removing_ms == mine_ms)
    }

    /// Storing, step 2: the row with one pin more; None: its file is being removed, wait.
    pub fn pin(row: Option<Kept>) -> Option<Kept> {
        match row {
            Some(row) if row.removing_ms != 0 => None,
            Some(row) => Some(Kept {
                pins: row.pins + 1,
                removing_ms: 0,
            }),
            None => Some(Kept {
                pins: 1,
                removing_ms: 0,
            }),
        }
    }

    /// A pin is dropped: the row, and whether it was the last (a removal then begins).
    pub fn unpin(row: Kept) -> (Kept, bool) {
        let pins = row.pins.saturating_sub(1);
        (Kept { pins, ..row }, pins == 0)
    }
}

// ---- reading part of a file ------------------------------------------------

/// The bytes a `Range` header asks for, of something `size` long.
/// `Ok(None)`: no header, or one this host does not act on (several
/// ranges, another unit): the whole is meant. `Err`: it asks for bytes
/// that are not there (416).
pub fn range_of(header: Option<&str>, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return Ok(None);
    };
    if spec.contains(',') {
        return Ok(None);
    }
    let Some((first, last)) = spec.split_once('-') else {
        return Ok(None);
    };
    let number = |text: &str| -> Result<Option<u64>, ()> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        if text.len() > 19 || !text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(());
        }
        text.parse().map(Some).map_err(|_| ())
    };
    let (Ok(first), Ok(last)) = (number(first), number(last)) else {
        return Ok(None);
    };
    match (first, last) {
        (None, None) => Ok(None),
        // The last n bytes.
        (None, Some(n)) if n == 0 || size == 0 => Err(()),
        (None, Some(n)) => Ok(Some((size - n.min(size), n.min(size)))),
        (Some(first), _) if first >= size => Err(()),
        (Some(first), Some(last)) if last < first => Ok(None),
        (Some(first), last) => Ok(Some((
            first,
            last.map_or(size - 1, |l| l.min(size - 1)) - first + 1,
        ))),
    }
}

/// THE BLOCKS OF A FILE, in order, as its top block names them. The top
/// block of a file of more than one block is a dag-pb node of the profile
/// `unixfs-v1-2025` (IPFS's format, not one of ours: read here by its
/// published layout, and only as far as the links): each link is a
/// content id this profile has. None: not such a node.
pub fn file_links(node: &[u8]) -> Option<Vec<Vec<u8>>> {
    // A protobuf message: fields as (number << 3 | wire type); PBNode's
    // field 2 is a PBLink (length-delimited), whose field 1 is the id.
    fn varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = *bytes.get(*at)?;
            *at += 1;
            value |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }
    fn fields<'a>(
        bytes: &'a [u8],
        mut each: impl FnMut(u64, &'a [u8]) -> Option<()>,
    ) -> Option<()> {
        let mut at = 0;
        while at < bytes.len() {
            let tag = varint(bytes, &mut at)?;
            match tag & 7 {
                0 => {
                    varint(bytes, &mut at)?;
                }
                2 => {
                    let len = usize::try_from(varint(bytes, &mut at)?).ok()?;
                    let end = at.checked_add(len)?;
                    each(tag >> 3, bytes.get(at..end)?)?;
                    at = end;
                }
                _ => return None,
            }
        }
        Some(())
    }
    let mut links = Vec::new();
    fields(node, |field, body| {
        if field == 2 {
            let mut id = None;
            fields(body, |inner, value| {
                if inner == 1 {
                    id = Some(value);
                }
                Some(())
            })?;
            let id = id?;
            cid_parts(id)?;
            links.push(id.to_vec());
        }
        Some(())
    })?;
    (!links.is_empty()).then_some(links)
}

/// The content types a public file may be served as (asked for with
/// `?type=`); anything else is `application/octet-stream`. NEVER one a
/// browser runs as a page or a script.
pub fn public_type(asked: Option<&str>) -> &'static str {
    const KNOWN: &[&str] = &[
        "video/mp4",
        "video/webm",
        "audio/mpeg",
        "audio/mp4",
        "audio/ogg",
        "audio/webm",
        "image/png",
        "image/jpeg",
        "image/webp",
        "image/gif",
        "image/avif",
        "text/plain",
        "text/vtt",
        "application/pdf",
    ];
    asked
        .and_then(|asked| KNOWN.iter().find(|known| **known == asked).copied())
        .unwrap_or("application/octet-stream")
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct BlockRef {
    /// The content id (36 bytes).
    pub cid: Vec<u8>,
    pub size: u32,
    /// Who may read it (`read::…`).
    pub read: u8,
    /// How many accounts are on its list, beside the owner (with
    /// `read::LIST` and none: the owner alone, as every block is stored).
    pub readers: u32,
    /// WHEN THE ACCOUNT'S PIN WAS MADE, by the host's clock: when this
    /// account first stored the block in this app. Storing the same block
    /// again does not change it.
    pub stored_ms: u64,
    /// A root update adopted it (`live`): it stays until one releases it.
    pub live: bool,
    /// For a block that is not live: when the host frees it, by the
    /// host's clock, unless a root update adopts it or it is stored
    /// again first. 0 for a live block.
    pub free_at_ms: u64,
}

/// What `POST /v1/block/<cid>` answers with 200 and 201.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct StoredBlock {
    pub live: bool,
    /// As `BlockRef::free_at_ms`.
    pub free_at_ms: u64,
}

/// `GET /blocks`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct BlockList {
    pub blocks: Vec<BlockRef>,
    pub more: bool,
    /// The host's clock at this answer: what `free_at_ms` is compared
    /// with. A device's own clock is never used for it.
    pub now_ms: u64,
}

/// THE LIVE SET (`XFILES.md`, "The live set"). The host keeps, for an
/// account in an app, which of its blocks are LIVE: adopted by a root
/// update and not released since. A block that was stored and is not live
/// is freed by the host when its window passes.
pub mod live {
    use super::*;

    /// The most ids in one order, `adopt` and `release` together.
    pub const ORDER_IDS: usize = 2048;
    /// A host's window unless its operator set another.
    pub const WINDOW_MS: u64 = 24 * 3_600_000;
    /// No host's window is under this, and no client stores where it is
    /// (but a host built for tests: `feature::TEST_WINDOW`).
    pub const MIN_WINDOW_MS: u64 = 3_600_000;
    /// The most ids a `not-stored` answer names.
    pub const MISSING_NAMED: usize = 64;

    /// Whether a host may have this window (the host's own check, and the
    /// client's of what a host publishes).
    pub fn window_ok(window_ms: u64, test_host: bool) -> bool {
        window_ms >= if test_host { 1 } else { MIN_WINDOW_MS }
    }

    /// The body of a `not-stored` answer.
    #[derive(
        Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText,
    )]
    pub struct Missing {
        /// The ids of `adopt` that are not stored blocks of the account
        /// in the app, at most `MISSING_NAMED`.
        pub cids: Vec<Vec<u8>>,
    }

    /// One block's part in a set value. A block is its DIGEST here (a pin
    /// is kept by digest): an id that is not a content id has no part.
    pub fn mark(cid: &[u8]) -> Option<[u8; 32]> {
        cid_parts(cid).map(|(_, digest)| mark_of(&digest))
    }
    pub fn mark_of(digest: &[u8; 32]) -> [u8; 32] {
        sha256(digest)
    }
    /// A block joins or leaves a set: the same step either way.
    pub fn toggle(set: &mut [u8; 32], mark: &[u8; 32]) {
        for (a, b) in set.iter_mut().zip(mark) {
            *a ^= b;
        }
    }
    /// THE SET VALUE of these blocks: the XOR of their marks, whatever
    /// their order. The empty set's is 32 zero bytes. `None`: an id that
    /// is not a content id. NOT EVIDENCE FOR A THIRD PARTY (whoever picks
    /// the ids can make two sets with one value): it is how an account and
    /// its host notice at once that they disagree.
    pub fn set_of<'a>(cids: impl IntoIterator<Item = &'a Vec<u8>>) -> Option<[u8; 32]> {
        let mut set = [0u8; 32];
        for cid in cids {
            toggle(&mut set, &mark(cid)?);
        }
        Some(set)
    }

    /// What a root update signs of its lists and of who may read what it
    /// adopts.
    pub fn delta_digest(adopt: &[Vec<u8>], release: &[Vec<u8>], share: &[Share]) -> [u8; 32] {
        tagged(
            DELTA_TAG,
            &[
                &psio::to_pssz(&adopt.to_vec()),
                &psio::to_pssz(&release.to_vec()),
                &psio::to_pssz(&share.to_vec()),
            ],
        )
    }

    /// The most different levels one root order gives.
    pub const ORDER_SHARES: usize = 16;

    /// EVERY BLOCK A FILE NAMES AT A HOST: its parts, and for a file kept
    /// unsealed the block of its own content id (what the host's read
    /// door is asked for). A sealed file's content id is of its plain
    /// bytes, which no host has. Sharing a file is giving the level to
    /// each of these.
    pub fn ids_of(file: &TreeFile) -> Vec<Vec<u8>> {
        let mut ids = file.parts.clone();
        if file.sealed_key.is_empty() {
            ids.extend(cid_from_text(&file.cid));
        }
        ids
    }

    /// WHO MAY READ EACH BLOCK THESE FILES NAME, as the files say
    /// (`TreeFile::read`): for a block of several files (the same bytes
    /// at two paths) THE MOST OPEN of their levels, and of two lists the
    /// accounts of both. A block of no shared file is not in the answer:
    /// the owner's alone. By digest: (content id, level, readers).
    pub fn levels<'a>(
        files: impl IntoIterator<Item = &'a TreeFile>,
    ) -> std::collections::BTreeMap<[u8; 32], (Vec<u8>, u8, Vec<String>)> {
        let mut all: std::collections::BTreeMap<[u8; 32], (Vec<u8>, u8, Vec<String>)> =
            Default::default();
        for file in files {
            if file.read == 0 {
                continue;
            }
            for cid in ids_of(file) {
                let Some((_, digest)) = cid_parts(&cid) else {
                    continue;
                };
                let at = all
                    .entry(digest)
                    .or_insert_with(|| (cid, file.read, Vec::new()));
                if file.read < at.1 {
                    at.1 = file.read;
                    at.2.clear();
                }
                if at.1 == super::read::LIST {
                    at.2.extend(file.readers.iter().cloned());
                    at.2.sort();
                    at.2.dedup();
                }
            }
        }
        all
    }

    /// The level of each of the blocks `ids` that has one, as these files
    /// say, blocks of one level together (what a root order that adopts
    /// them says in `share`, and what permission orders give blocks that
    /// are live already). Err: a list of more accounts than a list has
    /// (two shared files of the same bytes).
    pub fn shares_for<'a>(
        files: impl IntoIterator<Item = &'a TreeFile>,
        ids: &[Vec<u8>],
    ) -> Result<Vec<Share>, &'static str> {
        let adopt = ids;
        let levels = levels(files);
        let mut shares: Vec<Share> = Vec::new();
        for cid in adopt {
            let Some((_, read, readers)) = cid_parts(cid).and_then(|(_, d)| levels.get(&d)) else {
                continue;
            };
            if readers.len() > super::read::MAX_READERS {
                return Err("a block of two shared files would be read by more than 64 accounts");
            }
            match shares
                .iter_mut()
                .find(|s| s.read == *read && s.readers == *readers)
            {
                Some(share) => share.cids.push(cid.clone()),
                None => shares.push(Share {
                    read: *read,
                    readers: readers.clone(),
                    cids: vec![cid.clone()],
                }),
            }
        }
        Ok(shares)
    }

    /// Of `shares`, what is said of blocks in `adopt`: an order gives a
    /// level only to what it adopts.
    pub fn only(shares: &[Share], adopt: &[Vec<u8>]) -> Vec<Share> {
        let adopted: std::collections::BTreeSet<[u8; 32]> = adopt
            .iter()
            .filter_map(|cid| cid_parts(cid).map(|(_, digest)| digest))
            .collect();
        let mut said = std::collections::BTreeSet::new();
        shares
            .iter()
            .map(|share| Share {
                read: share.read,
                readers: share.readers.clone(),
                cids: share
                    .cids
                    .iter()
                    .filter(|cid| {
                        cid_parts(cid).is_some_and(|(_, d)| adopted.contains(&d) && said.insert(d))
                    })
                    .cloned()
                    .collect(),
            })
            .filter(|share| !share.cids.is_empty())
            .collect()
    }

    /// WHO MAY READ EACH BLOCK AN ORDER ADOPTS: for every id of `adopt`,
    /// in its order, the share that names it (its index in
    /// `order.share`), or none. Err: the shares are not ones (a level
    /// that is none, a list with nobody or with too many, readers where
    /// the level has none, an id the order does not adopt, an id twice).
    pub fn shares(order: &RootOrder) -> Result<Vec<Option<usize>>, ()> {
        if order.share.len() > ORDER_SHARES {
            return Err(());
        }
        let place: std::collections::BTreeMap<[u8; 32], usize> = order
            .adopt
            .iter()
            .enumerate()
            .filter_map(|(at, cid)| cid_parts(cid).map(|(_, digest)| (digest, at)))
            .collect();
        let mut levels = vec![None; order.adopt.len()];
        for (index, share) in order.share.iter().enumerate() {
            let listed = share.read == super::read::LIST;
            if !super::read::known(share.read)
                || share.readers.len() > super::read::MAX_READERS
                || listed == share.readers.is_empty()
                || share.cids.is_empty()
            {
                return Err(());
            }
            for cid in &share.cids {
                let at = cid_parts(cid).and_then(|(_, digest)| place.get(&digest));
                match at {
                    Some(at) if levels[*at].is_none() => levels[*at] = Some(index),
                    _ => return Err(()),
                }
            }
        }
        Ok(levels)
    }

    /// THE TWO LISTS OF A ROOT UPDATE, from what the root before names
    /// (`old`) and what the new one names (`new`): adopt = new less old,
    /// release = old less new, each in the order of the blocks' digests,
    /// each block once. A BLOCK IS ITS DIGEST (as the host keeps it): the
    /// same bytes under two codecs are one block.
    pub fn delta(old: &[Vec<u8>], new: &[Vec<u8>]) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
        use std::collections::BTreeMap;
        let by_digest = |cids: &[Vec<u8>]| -> BTreeMap<Vec<u8>, Vec<u8>> {
            cids.iter()
                .map(|cid| {
                    (
                        // (What is not a content id stays itself: the host refuses it.)
                        cid_parts(cid).map_or(cid.clone(), |(_, digest)| digest.to_vec()),
                        cid.clone(),
                    )
                })
                .collect()
        };
        let (old, new) = (by_digest(old), by_digest(new));
        let less = |a: &BTreeMap<Vec<u8>, Vec<u8>>, b: &BTreeMap<Vec<u8>, Vec<u8>>| {
            a.iter()
                .filter(|(digest, _)| !b.contains_key(*digest))
                .map(|(_, cid)| cid.clone())
                .collect::<Vec<_>>()
        };
        (less(&new, &old), less(&old, &new))
    }

    /// The count and the set value after an update, from those before it
    /// (`set` empty: none yet). None: a list has what is not a content
    /// id, or releases more than there is.
    pub fn after(
        blocks: u64,
        set: &[u8],
        adopt: &[Vec<u8>],
        release: &[Vec<u8>],
    ) -> Option<(u64, [u8; 32])> {
        let mut now = [0u8; 32];
        match set.len() {
            0 => {}
            32 => now.copy_from_slice(set),
            _ => return None,
        }
        for cid in adopt.iter().chain(release) {
            toggle(&mut now, &mark(cid)?);
        }
        Some((
            (blocks + adopt.len() as u64).checked_sub(release.len() as u64)?,
            now,
        ))
    }

    /// WHY AN ORDER'S LISTS ARE NOT ONES, before anything is looked up:
    /// the status and the word. `Ok`: the digests of `adopt` and of
    /// `release`.
    #[allow(clippy::type_complexity)]
    pub fn lists(order: &RootOrder) -> Result<(Vec<[u8; 32]>, Vec<[u8; 32]>), (u16, &'static str)> {
        if order.adopt.len() + order.release.len() > ORDER_IDS {
            return Err((413, state::TOO_MANY));
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut digests = |cids: &[Vec<u8>]| -> Result<Vec<[u8; 32]>, (u16, &'static str)> {
            cids.iter()
                .map(|cid| match cid_parts(cid) {
                    Some((_, digest)) if seen.insert(digest) => Ok(digest),
                    _ => Err((400, "")),
                })
                .collect()
        };
        let adopt = digests(&order.adopt)?;
        let release = digests(&order.release)?;
        if order.root.set.len() != 32
            || order.root.delta != delta_digest(&order.adopt, &order.release, &order.share)
        {
            return Err((400, ""));
        }
        Ok((adopt, release))
    }
}

// ---- content ids -----------------------------------------------------------

pub const CODEC_RAW: u8 = 0x55;
pub const CODEC_DAG_PB: u8 = 0x70;

/// A content id as bytes: version 1, the codec, sha2-256, 32 bytes.
pub fn cid_bytes(codec: u8, digest: &[u8; 32]) -> Vec<u8> {
    let mut out = vec![1, codec, 0x12, 0x20];
    out.extend_from_slice(digest);
    out
}

/// The codec and digest of a content id this profile has; None otherwise.
pub fn cid_parts(cid: &[u8]) -> Option<(u8, [u8; 32])> {
    if cid.len() != 36
        || cid[0] != 1
        || (cid[1] != CODEC_RAW && cid[1] != CODEC_DAG_PB)
        || cid[2] != 0x12
        || cid[3] != 0x20
    {
        return None;
    }
    Some((cid[1], cid[4..].try_into().ok()?))
}

const B32: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// "bafkrei…": base32, lower case, no padding.
pub fn cid_text(cid: &[u8]) -> String {
    let mut out = String::from("b");
    let (mut acc, mut bits) = (0u32, 0);
    for byte in cid {
        acc = (acc << 8) | *byte as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(B32[((acc >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(B32[((acc << (5 - bits)) & 31) as usize] as char);
    }
    out
}

pub fn cid_from_text(text: &str) -> Option<Vec<u8>> {
    let body = text.strip_prefix('b')?;
    let mut out = Vec::with_capacity(36);
    let (mut acc, mut bits) = (0u32, 0);
    for c in body.bytes() {
        let v = B32.iter().position(|x| *x == c)? as u32;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    // (No stray bits: one text for one id.)
    if acc & ((1 << bits) - 1) != 0 || cid_text(&out) != text {
        return None;
    }
    cid_parts(&out).map(|_| out)
}

pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|b| {
            [
                DIGITS[(b >> 4) as usize] as char,
                DIGITS[(b & 15) as usize] as char,
            ]
        })
        .collect()
}

pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

// ---- what is signed --------------------------------------------------------

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    keys::sha256(bytes)
}

fn tagged(tag: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    hash.update(tag);
    for part in parts {
        hash.update((part.len() as u32).to_le_bytes());
        hash.update(part);
    }
    hash.finalize().into()
}

/// What the host's signature of a challenge is over.
pub fn challenge_digest(signed: &ChallengeSigned) -> [u8; 32] {
    tagged(CHALLENGE_TAG, &[&psio::to_pssz(signed)])
}

/// The digest the account signs for a session ([`context::SESSION`]).
pub fn session_digest(session: &Session) -> [u8; 32] {
    sha256(&psio::to_pssz(session))
}

/// The digest the account signs for a root update ([`context::ROOT`]);
/// also what the next update's `previous` is.
pub fn root_digest(root: &Root) -> [u8; 32] {
    sha256(&psio::to_pssz(root))
}

/// What the host's signature of an update it took is over.
pub fn ack_digest(root: &Root, signature: &[u8], host_time_ms: u64, host_bytes: u64) -> [u8; 32] {
    tagged(
        ACK_TAG,
        &[
            &psio::to_pssz(root),
            signature,
            &host_time_ms.to_le_bytes(),
            &host_bytes.to_le_bytes(),
        ],
    )
}

// ---- the host's key --------------------------------------------------------
//
// A HOST'S KEY IS A P-256 KEY OF ITS NODE'S VAULT (`vault`, below): the node
// makes it, signs with it, and never gives it out. On chain and at `/whoami`
// it is the 33 bytes of the compressed point. (Until 2026-12-13 it was a
// secp256k1 key the operator handed to the node; no host of that kind is
// verified any more.)

/// Whether `signature` (r‖s, 64 bytes, low s) is the host key's over
/// `digest`. `key`: 33 bytes, a compressed P-256 point.
pub fn host_verify(key: &[u8], digest: &[u8; 32], signature: &[u8]) -> bool {
    use p256::ecdsa::signature::hazmat::PrehashVerifier;
    if key.len() != 33 || signature.len() != 64 {
        return false;
    }
    let (Ok(key), Ok(signature)) = (
        p256::ecdsa::VerifyingKey::from_sec1_bytes(key),
        p256::ecdsa::Signature::from_slice(signature),
    ) else {
        return false;
    };
    signature.normalize_s().is_none() && key.verify_prehash(digest, &signature).is_ok()
}

/// A HOST THAT IS PLAYED, in tests: a key made from 32 bytes the test
/// chose, as no host's is. A node's host has no such bytes: its key is the
/// vault's, and the service names nothing of this module (its own test
/// holds its source to that).
pub mod played {
    /// The public key (33 bytes) of a played host; None: not a secret.
    pub fn host_public(secret: &[u8]) -> Option<[u8; 33]> {
        let key = p256::ecdsa::SigningKey::from_slice(secret).ok()?;
        key.verifying_key()
            .to_encoded_point(true)
            .as_bytes()
            .try_into()
            .ok()
    }

    /// r‖s, 64 bytes, low s, RFC 6979.
    pub fn host_sign(secret: &[u8], digest: &[u8; 32]) -> Option<Vec<u8>> {
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        let key = p256::ecdsa::SigningKey::from_slice(secret).ok()?;
        let signature: p256::ecdsa::Signature = key.sign_prehash(digest).ok()?;
        let signature = signature.normalize_s().unwrap_or(signature);
        Some(signature.to_bytes().to_vec())
    }
}

/// THE NODE'S VAULT, AS A NODE-LOCAL SERVICE ASKS IT (the host function
/// `vault`: `doc/consensus/host-api.md` section 17 and
/// `rust/node/psinode/VAULT.md` section 7). The service hands the node a
/// packed [`Request`](vault::Request) and is given a packed
/// [`Reply`](vault::Reply); the node puts the service's account and a `.`
/// before every name, so `host` here is the vault's `x-files.host`.
/// Everything a host does with a key or a secret is one of the functions
/// below, over whatever carries the request ([`Vault`](vault::Vault): the
/// host function in the service, a played vault in the tests).
///
/// A VAULT THAT IS LOCKED, OR NOT THERE, is an `Err` with the vault's own
/// words ("the node's vault is locked", "the node has no vault yet"),
/// never a key and never a panic. The caller answers its own caller in
/// words (503) and goes on with what needs no key.
pub mod vault {
    use psio::{PsszPack, PsszUnpack};

    /// The host's signing key (P-256): challenges, root counter-signatures,
    /// statements. Its public half is what the host publishes on chain.
    pub const HOST: &str = "host";
    /// The key the host's nonces are tagged with (HMAC-SHA256 under a key
    /// the vault derives; nothing is stored for it).
    pub const NONCE: &str = "nonce";
    /// The secret the host shares with its relay (the relay's
    /// `static-auth-secret`), typed into the vault by an admin. The one
    /// secret the service is handed: the relay scheme's credential is
    /// HMAC-SHA1 under it, which the vault does not compute.
    pub const RELAY: &str = "relay";

    /// The vault module's request, field for field (`rust/psibase_vault`).
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
    pub struct Request {
        pub method: String,
        pub name: String,
        pub passphrase: String,
        pub text: String,
        pub bytes: Vec<u8>,
        pub file: Vec<u8>,
        pub entropy: Vec<u8>,
    }
    /// The vault module's reply, field for field.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
    pub struct Reply {
        /// Why not, if it was not done.
        pub error: Option<String>,
        pub text: String,
        pub bytes: Vec<u8>,
        pub file: Vec<u8>,
        pub flag: bool,
    }

    /// What carries a request to the node's vault and brings its reply.
    pub trait Vault {
        fn ask(&mut self, request: &Request) -> Reply;
    }

    /// The words for a reply that is not what the method answers.
    const NOT_AN_ANSWER: &str = "the node's vault answered what is not an answer";

    fn asked(
        vault: &mut dyn Vault,
        method: &str,
        name: &str,
        text: String,
        bytes: &[u8],
    ) -> Result<Reply, String> {
        let reply = vault.ask(&Request {
            method: method.to_string(),
            name: name.to_string(),
            text,
            bytes: bytes.to_vec(),
            ..Request::default()
        });
        match reply.error {
            Some(why) => Err(why),
            None => Ok(reply),
        }
    }

    /// Whether the vault is open now. A node with no vault: false.
    pub fn unlocked(vault: &mut dyn Vault) -> bool {
        asked(vault, "unlocked", "", String::new(), &[]).is_ok_and(|reply| reply.flag)
    }

    /// The beginning of every P-256 public key in DER
    /// (SubjectPublicKeyInfo: id-ecPublicKey, prime256v1, a bit string of
    /// 66 bytes); the uncompressed point follows.
    const SPKI_HEAD: [u8; 26] = [
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ];

    /// The 33 bytes of a P-256 public key given as the vault gives it
    /// (DER); None for anything else, a point not on the curve included.
    pub fn key_of_spki(der: &[u8]) -> Option<[u8; 33]> {
        let point = der.strip_prefix(&SPKI_HEAD)?;
        if point.len() != 65 || point[0] != 4 {
            return None;
        }
        let mut key = [0u8; 33];
        key[0] = 2 + (point[64] & 1);
        key[1..].copy_from_slice(&point[1..33]);
        // (The curve's own check, and that the bytes compress to this.)
        let checked = p256::ecdsa::VerifyingKey::from_sec1_bytes(point).ok()?;
        (checked.to_encoded_point(true).as_bytes() == key).then_some(key)
    }

    /// THE KEY THAT SIGNS NOW under a label: its epoch, its public key, and
    /// the next epoch's public key while an admin has prepared a rotation
    /// (so that it can be published before it signs).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Signer {
        pub epoch: u32,
        pub key: [u8; 33],
        pub next: Option<[u8; 33]>,
    }

    fn public(vault: &mut dyn Vault, label: &str, epoch: u32) -> Result<[u8; 33], String> {
        let reply = asked(vault, "spki", label, epoch.to_string(), &[])?;
        key_of_spki(&reply.bytes).ok_or_else(|| NOT_AN_ANSWER.to_string())
    }

    /// The key that signs now under `label`. THE EPOCH IS ASKED FIRST AND
    /// THE KEY IS THAT EPOCH'S BY NAME: never "whichever is current" twice,
    /// which a rotation between the two questions would make two keys.
    pub fn signer(vault: &mut dyn Vault, label: &str) -> Result<Signer, String> {
        let reply = asked(vault, "epoch", label, String::new(), &[])?;
        let epoch: u32 = reply.text.parse().map_err(|_| NOT_AN_ANSWER.to_string())?;
        let key = public(vault, label, epoch)?;
        let next = match reply.flag {
            true => Some(public(vault, label, epoch + 1)?),
            false => None,
        };
        Ok(Signer { epoch, key, next })
    }

    /// The signature (r‖s, low s) of `digest` by THE KEY OF `signer`: the
    /// epoch is named, so what is signed verifies under the key that was
    /// shown, or nothing is signed (an epoch the vault has moved on from is
    /// refused by it: the caller answers "try again", and the next request
    /// reads the new key).
    pub fn sign(
        vault: &mut dyn Vault,
        label: &str,
        signer: &Signer,
        digest: &[u8; 32],
    ) -> Result<Vec<u8>, String> {
        let reply = asked(vault, "sign", label, signer.epoch.to_string(), digest)?;
        (reply.bytes.len() == 64)
            .then_some(reply.bytes)
            .ok_or_else(|| NOT_AN_ANSWER.to_string())
    }

    /// HMAC-SHA256 of `bytes` under the vault's MAC key of `label`.
    pub fn mac(vault: &mut dyn Vault, label: &str, bytes: &[u8]) -> Result<[u8; 32], String> {
        asked(vault, "mac", label, String::new(), bytes)?
            .bytes
            .try_into()
            .map_err(|_| NOT_AN_ANSWER.to_string())
    }

    /// The secret an admin typed in under `label`; `None`: there is none.
    pub fn secret(vault: &mut dyn Vault, label: &str) -> Result<Option<Vec<u8>>, String> {
        let reply = asked(vault, "secret", label, String::new(), &[])?;
        Ok(reply.flag.then_some(reply.bytes))
    }

    /// WHETHER THE HOST CAN BE VERIFIED NOW: the key on chain for its
    /// account is the key that signs. Not the prepared one: a host whose
    /// next key is on chain before it signs is, for that time, a host
    /// nobody can verify, and its operator is shown so.
    pub fn published(on_chain: &[u8], signer: &Signer) -> bool {
        on_chain == signer.key
    }
}

// ---- the checks ------------------------------------------------------------

/// An account's or an app's number; None for what is not a name.
pub fn number_of(name: &str) -> Option<u64> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    Some(psibase_names::account_number_from_str(name)).filter(|n| *n != 0)
}

/// THE CLIENT'S CHECK OF A CHALLENGE'S ANSWER. `host`, `key`: the account
/// that claims `domain` ON CHAIN and the key of its row, as the client
/// read them from its own network node, never from the host. `nonce`:
/// what the client sent. Why not, in words; `Ok` only when the node at
/// the domain holds that key now.
pub fn check_challenge(
    answer: &ChallengeAnswer,
    host: &str,
    domain: &str,
    key: &[u8],
    nonce: &[u8],
    now_ms: u64,
) -> Result<(), &'static str> {
    let signed = &answer.signed;
    if key.len() != 33 {
        return Err("this host has published no key");
    }
    if signed.account != host {
        return Err("the node at this domain says it is another account");
    }
    if signed.domain != domain {
        return Err("the node answered for another domain");
    }
    if nonce.len() != 32 || signed.nonce != nonce {
        return Err("the node did not answer this question");
    }
    if signed.host_nonce.len() != 16 {
        return Err("the node's answer is not one");
    }
    if signed.time_ms.abs_diff(now_ms) > CLOCK_SKEW_MS {
        return Err("the node's answer is not of now");
    }
    if !host_verify(key, &challenge_digest(signed), &answer.signature) {
        return Err("the node at this domain does not hold the key this host published");
    }
    Ok(())
}

/// THE HOST'S CHECK OF A SESSION STATEMENT, but for the nonce (whether it
/// issued it, and has not taken it: its own table says). `me`, `domain`:
/// the account this node is and the domain the request came to.
/// `app_sig_key`: the account's signing key in `session.app`, derived
/// from the roots the chain has for it.
pub fn check_session(
    request: &SessionRequest,
    me: &str,
    domain: &str,
    chain_id: &[u8; 32],
    app_sig_key: &[u8; 33],
    now_ms: u64,
) -> Result<(), &'static str> {
    let s = &request.session;
    if s.host != me || s.domain != domain {
        return Err("this statement is for another host");
    }
    let (Some(account), Some(app)) = (number_of(&s.account), number_of(&s.app)) else {
        return Err("not an account and an app");
    };
    if s.expires_ms <= now_ms {
        return Err("this statement has expired");
    }
    if s.expires_ms - now_ms > MAX_SESSION_MS + CLOCK_SKEW_MS {
        return Err("a session lasts at most an hour");
    }
    let scope = keys::Scope {
        chain_id: *chain_id,
        account,
        app,
    };
    if !keys::verify_for(
        app_sig_key,
        &scope,
        context::SESSION,
        &session_digest(s),
        &request.signature,
    ) {
        return Err("the statement is not signed by this account's key in this app");
    }
    Ok(())
}

/// THE HOST'S CHECK OF A ROOT UPDATE against the last one it took
/// (`last`: its statement; None: there is none).
pub fn check_root(
    update: &RootOrder,
    last: Option<&Root>,
    me: &str,
    domain: &str,
    account: &str,
    app: &str,
    chain_id: &[u8; 32],
    app_sig_key: &[u8; 33],
) -> Result<(), &'static str> {
    let r = &update.root;
    if r.host != me || r.domain != domain {
        return Err("this update is for another host");
    }
    if r.account != account || r.app != app {
        return Err("this update is another account's");
    }
    if !r.root.is_empty() && cid_parts(&r.root).is_none() {
        return Err("the root is not a content id");
    }
    let (sequence, previous) = match last {
        None => (1, [0u8; 32]),
        Some(last) => (last.sequence + 1, root_digest(last)),
    };
    if r.sequence != sequence {
        return Err("not the next update: read the root again");
    }
    if r.previous != previous {
        return Err("this update does not follow the last one: read the root again");
    }
    let (Some(account), Some(app)) = (number_of(account), number_of(app)) else {
        return Err("not an account and an app");
    };
    let scope = keys::Scope {
        chain_id: *chain_id,
        account,
        app,
    };
    if !keys::verify_for(
        app_sig_key,
        &scope,
        context::ROOT,
        &root_digest(r),
        &update.signature,
    ) {
        return Err("the update is not signed by this account's key in this app");
    }
    Ok(())
}

/// THE CLIENT'S CHECK OF WHAT THE HOST ANSWERED TO AN UPDATE: it is the
/// update that was sent, and the host's signature over it is by the key
/// of its row on chain.
pub fn check_ack(ack: &RootAck, sent: &RootOrder, key: &[u8]) -> Result<(), &'static str> {
    if ack.root != sent.root || ack.signature != sent.signature {
        return Err("the host answered for another update");
    }
    if !host_verify(
        key,
        &ack_digest(&ack.root, &ack.signature, ack.host_time_ms, ack.host_bytes),
        &ack.host_signature,
    ) {
        return Err("the host's signature of the update is not by the key it published");
    }
    Ok(())
}

/// THE CLIENT'S CHECK OF A ROOT IT READS BACK (`GET /root`, `/stats`):
/// both signatures, and that it is this account's, in this app, at this
/// host. So neither the host nor anybody between can hand back a root
/// the account never signed.
pub fn check_stored_root(
    ack: &RootAck,
    host: &str,
    domain: &str,
    account: &str,
    app: &str,
    chain_id: &[u8; 32],
    app_sig_key: &[u8; 33],
    key: &[u8],
) -> Result<(), &'static str> {
    let r = &ack.root;
    if r.host != host || r.domain != domain || r.account != account || r.app != app {
        return Err("the host answered with another account's root");
    }
    let (Some(account), Some(app)) = (number_of(account), number_of(app)) else {
        return Err("not an account and an app");
    };
    let scope = keys::Scope {
        chain_id: *chain_id,
        account,
        app,
    };
    if !keys::verify_for(
        app_sig_key,
        &scope,
        context::ROOT,
        &root_digest(r),
        &ack.signature,
    ) {
        return Err("the root the host answered is not signed by this account");
    }
    if !host_verify(
        key,
        &ack_digest(r, &ack.signature, ack.host_time_ms, ack.host_bytes),
        &ack.host_signature,
    ) {
        return Err("the host's signature of the root is not by the key it published");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
