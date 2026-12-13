//! A SESSION WITH A HOST, FOR ANY APP: what answers `xfiles-client-api`.
//!
//! In the app's plugin:
//!
//! ```ignore
//! xfiles_client::hosts_handler!(pub Hosts, crate::api::hosts::ApiHandler, xfiles_client::own_page);
//! ```
//!
//! and its dispatch tries `api::hosts::api_dispatch(&Hosts, ..)`. The gate
//! (here `own_page`) is asked before every method. A plugin that needs a
//! session for its own work, with no page asking, calls the functions of
//! this crate directly.
//!
//! WHAT STOPS APP A OPENING A SESSION AS APP B. (1) No function here takes
//! an app: the session, the root and the keys name `host::service()`, the
//! service the supervisor loaded this plugin as. (2) A plugin that was
//! built to name another app anyway gets nothing: `host::app_sign` signs
//! with the person's key in the ASKING plugin's app (the vault derives it
//! from who asks, not from what is passed), and x-files checks a session's
//! signature under the key of the app the session NAMES, derived from the
//! account's published key roots. A session naming B signed by A's key is
//! refused (`xfiles_wire::check_session`). (3) The host accounts every
//! request to (account, the session's app).

pub mod files;
pub mod logs;
pub mod store;

pub use api::RootSeen;
use api::{state, FileKey, Hello, HostFile, Opening, Seen, Statement, TreeRoot, MAX_KEYS};
use hosts_client_api as registry;
use key_roots_client_api::{self as roots, keys, NoKeys};
use psibase_client_plugin::host::{self, DecapItem, SignItem};
use psibase_client_plugin::table::Table;
use psibase_client_plugin::{envelope, kind, rt, Remote};
pub use psibase_client_plugin::{Error, Result};
use std::cell::RefCell;
use std::collections::BTreeMap;
pub use xfiles_client_api as api;
use xfiles_wire as wire;

/// How long a statement the plugin signs opens a session for.
pub const SESSION_MS: u64 = 30 * 60 * 1000;

/// A host this run of the plugin verified, for one account.
#[derive(Clone)]
struct Verified {
    host: String,
    key: Vec<u8>,
}

#[derive(Default)]
struct State {
    /// (user, domain) -> the nonce asked with, and when.
    asked: BTreeMap<(String, String), (Vec<u8>, u64)>,
    verified: BTreeMap<(String, String), Verified>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// THE GATE FILES USES, and the one to use unless there is a reason: the
/// app's own page, on a chain of calls its own page started.
pub fn own_page() -> Result<()> {
    if host::origin() != host::service()
        || !envelope::is_view(&host::sender())
        || envelope::app_of(&host::sender()) != host::service()
    {
        return Err(Error::new(
            "own page only: files at a host are handled by the app's own page",
        ));
    }
    Ok(())
}

/// The signed-in account (never an argument).
fn user() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in to use a host"));
    }
    Ok(user)
}

#[cfg(target_os = "wasi")]
fn random() -> Result<[u8; 32]> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    let mut out = [0u8; 32];
    if unsafe { random_get(out.as_mut_ptr(), out.len()) } != 0 {
        return Err(Error::new("the host gave no randomness"));
    }
    Ok(out)
}
#[cfg(not(target_os = "wasi"))]
fn random() -> Result<[u8; 32]> {
    use std::io::Read;
    let mut out = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut out))
        .map_err(|_| Error::new("no randomness"))?;
    Ok(out)
}

fn domain_ok(domain: &str) -> Result<()> {
    let label = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    if domain.len() > 253 || domain.split('.').count() < 2 || !domain.split('.').all(label) {
        return Err(Error::new("not a domain a host can register"));
    }
    Ok(())
}

fn chain() -> Result<[u8; 32]> {
    roots::chain_id(&host::chain()).ok_or_else(|| Error::new("the network's id is not one"))
}

/// The signed-in account's keys in this app, or the typed reason there are none.
async fn own_keys(user: &str) -> Result<core::result::Result<roots::AppKeys, NoKeys>> {
    let mut entries = roots::api::Proxy(Remote::new(roots::SERVICE))
        .roots_of(vec![user.to_string()])
        .await?;
    let entry = entries
        .pop()
        .ok_or_else(|| Error::new("the key roots directory answered nothing"))?;
    Ok(entry.keys(&host::service(), &chain()?))
}

fn vault_state(error: &Error) -> Option<&'static str> {
    [kind::VAULT_LOCKED, kind::VAULT_APART, kind::OTHER_PASSKEY]
        .into_iter()
        .find(|k| error.kind() == *k)
}

fn refused(why: impl Into<String>) -> Opening {
    Opening {
        state: state::NOT_VERIFIED.into(),
        why: why.into(),
        ..Opening::default()
    }
}

fn verified(user: &str, domain: &str) -> Result<Verified> {
    STATE
        .with(|s| {
            s.borrow()
                .verified
                .get(&(user.to_string(), domain.to_string()))
                .cloned()
        })
        .ok_or_else(|| Error::new("this host has not been verified in this session: open it first"))
}

fn unseen(why: impl Into<String>) -> Seen {
    Seen {
        state: state::NOT_VERIFIED.into(),
        why: why.into(),
        ..Seen::default()
    }
}

/// A root the host answered, checked: this account's, in this app, at
/// this host and domain, with both signatures.
fn checked(
    ack: &[u8],
    user: &str,
    domain: &str,
    at: &Verified,
    mine: &roots::AppKeys,
) -> core::result::Result<wire::RootAck, String> {
    let ack: wire::RootAck =
        psio::from_pssz(ack).map_err(|_| "the host's answer is not a root".to_string())?;
    wire::check_stored_root(
        &ack,
        &at.host,
        domain,
        user,
        &host::service(),
        &mine.scope.chain_id,
        &mine.sig,
        &at.key,
    )
    .map_err(str::to_string)?;
    Ok(ack)
}

pub async fn host_hello(domain: String) -> Result<Hello> {
    let user = user()?;
    domain_ok(&domain)?;
    let nonce = random()?.to_vec();
    let now = rt::now_ms();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.asked
            .retain(|_, (_, at)| now.saturating_sub(*at) <= wire::NONCE_MS);
        s.asked.insert((user, domain.clone()), (nonce.clone(), now));
    });
    Ok(Hello {
        body: psio::to_pssz(&wire::Challenge { nonce, domain }),
    })
}

pub async fn host_listed(domain: String) -> Result<Vec<String>> {
    user()?;
    domain_ok(&domain)?;
    registry::api::Proxy(Remote::new(registry::SERVICE))
        .claimants(domain)
        .await
}

pub async fn host_open(domain: String, answer: Vec<u8>) -> Result<Opening> {
    let user = user()?;
    domain_ok(&domain)?;
    let now = rt::now_ms();
    // The nonce is taken whatever follows: an answer is tried once.
    let asked = STATE.with(|s| s.borrow_mut().asked.remove(&(user.clone(), domain.clone())));
    let Some((nonce, at)) = asked.filter(|(_, at)| now.saturating_sub(*at) <= wire::NONCE_MS)
    else {
        return Ok(refused("no question is open for this domain: ask again"));
    };
    let _ = at;
    let Ok(answer) = psio::from_pssz::<wire::ChallengeAnswer>(&answer) else {
        return Ok(refused("the node's answer is not one"));
    };
    // WHO THE CHAIN SAYS THIS IS: the row of the account the node names, read through the person's own node.
    let claimed = answer.signed.account.clone();
    if roots::number_of(&claimed).is_none() {
        return Ok(refused("the node names no account"));
    }
    let Some(row) = registry::api::Proxy(Remote::new(registry::SERVICE))
        .host(claimed.clone())
        .await?
    else {
        return Ok(refused(format!("{claimed} is not a registered host")));
    };
    if row.account != claimed || !row.domains.iter().any(|d| *d == domain) {
        return Ok(refused(format!(
            "the Hosts registry does not list {domain} for {claimed}"
        )));
    }
    if let Err(why) = wire::check_challenge(&answer, &claimed, &domain, &row.key, &nonce, now) {
        return Ok(refused(why));
    }
    // Verified. Only now is anything of the person's signed for it.
    let mine = match own_keys(&user).await? {
        Ok(mine) => mine,
        Err(NoKeys::NoRoots) => {
            return Ok(Opening {
                state: state::NO_ROOTS.into(),
                why: "this account has published no key roots".into(),
                host: claimed,
                ..Opening::default()
            })
        }
        Err(no) => return Err(Error::new(format!("{no}"))),
    };
    let session = wire::Session {
        host: claimed.clone(),
        domain: domain.clone(),
        account: user.clone(),
        app: host::service(),
        expires_ms: now + SESSION_MS,
        host_nonce: answer.signed.host_nonce.clone(),
    };
    let item = SignItem {
        digest: wire::session_digest(&session).to_vec(),
        context: wire::context::SESSION.to_vec(),
    };
    let signature = match host::app_sign(mine.sig.to_vec(), vec![item]).await {
        Ok(mut signatures) if signatures.len() == 1 => signatures.remove(0),
        Ok(_) => return Err(Error::new("the vault answered something else")),
        Err(error) => match vault_state(&error) {
            Some(kind) => {
                return Ok(Opening {
                    state: state::NO_VAULT.into(),
                    why: kind.into(),
                    host: claimed,
                    ..Opening::default()
                })
            }
            None => return Err(error),
        },
    };
    STATE.with(|s| {
        s.borrow_mut().verified.insert(
            (user, domain),
            Verified {
                host: claimed.clone(),
                key: row.key.clone(),
            },
        )
    });
    Ok(Opening {
        state: state::OK.into(),
        why: String::new(),
        host: claimed,
        expires_ms: session.expires_ms,
        body: psio::to_pssz(&wire::SessionRequest { session, signature }),
    })
}

/// The last root sequence this device saw this host hold for the account.
pub async fn remembered(user: &str, domain: &str) -> Result<u64> {
    Ok(Table::<RootSeen>::new()
        .get(&(user.to_string(), domain.to_string()))
        .await?
        .map_or(0, |row| row.sequence))
}

fn stale(domain: &str) -> Error {
    Error::of(
        state::STALE,
        format!(
            "this device has seen a later root from {domain} than the one given: read it again"
        ),
    )
}

fn went_back(domain: &str, seen: u64, now: u64) -> Error {
    let says = if now == 0 {
        "says you keep nothing there".to_string()
    } else {
        format!("answers update {now}")
    };
    Error::of(state::WENT_BACK, format!("{domain} {says}, and this device has seen update {seen} from it: the host went back, and nothing is signed on top of that"))
}

/// What a root update changes in the blocks the account keeps live.
pub enum Change {
    /// The blocks the new root names that the root before did not, and
    /// the reverse (`wire::live::delta`): the count and the set value
    /// are those of the root before, moved by these.
    Lists {
        adopt: Vec<Vec<u8>>,
        release: Vec<Vec<u8>>,
    },
    /// THE REPAIR after the host answered `mismatch`: everything the new
    /// root names, and what the host keeps live now (its own list): the
    /// lists are made against the host's set, the count and the set
    /// value are those of `named`.
    Whole {
        named: Vec<Vec<u8>>,
        live: Vec<Vec<u8>>,
    },
}

/// IN-PLUGIN (an app's own plugin code; no page reaches it): a signed
/// update of the root to `root`, whatever block that is, with what it
/// adopts and releases (`RootOrder` bytes). A page gets a root signed
/// only through `page::tree_root`.
///
/// `shares`: who may read blocks the root names (`wire::live::shares_for`).
/// What is said of a block this update ADOPTS goes in the order, so the
/// block is readable by them from the moment it is named; the rest is
/// left out (a block live already has its level, or is given one by a
/// permission order).
pub async fn host_root(
    domain: String,
    last: Vec<u8>,
    root: Vec<u8>,
    bytes: u64,
    files: u32,
    change: Change,
    shares: &[wire::Share],
) -> Result<Vec<u8>> {
    let user = user()?;
    let at = verified(&user, &domain)?;
    if !root.is_empty() && wire::cid_parts(&root).is_none() {
        return Err(Error::new("the root is not a content id"));
    }
    let mine = own_keys(&user)
        .await?
        .map_err(|no| Error::new(format!("{no}")))?;
    let before = remembered(&user, &domain).await?;
    let (sequence, previous, had) = if last.is_empty() {
        // NEVER A SECOND "FIRST" ROOT, and never a second update N: what the caller holds must be the latest this
        // device has seen. Otherwise it reads the host's root again (and a host that then answers the older one,
        // or none, is told apart there: `host_seen`).
        if before > 0 {
            return Err(stale(&domain));
        }
        (1, vec![0u8; 32], (0, Vec::new()))
    } else {
        let last = checked(&last, &user, &domain, &at, &mine).map_err(Error::new)?;
        if last.root.sequence < before {
            return Err(stale(&domain));
        }
        (
            last.root.sequence + 1,
            wire::root_digest(&last.root).to_vec(),
            (last.root.blocks, last.root.set),
        )
    };
    let not_ids = || Error::new("a block the update names is not a content id");
    let (adopt, release, blocks, set) = match change {
        Change::Lists { adopt, release } => {
            let (blocks, set) =
                wire::live::after(had.0, &had.1, &adopt, &release).ok_or_else(not_ids)?;
            (adopt, release, blocks, set)
        }
        Change::Whole { named, live } => {
            let (adopt, release) = wire::live::delta(&live, &named);
            let (blocks, set) = wire::live::after(0, &[], &wire::live::delta(&[], &named).0, &[])
                .ok_or_else(not_ids)?;
            (adopt, release, blocks, set)
        }
    };
    if adopt.len() + release.len() > wire::live::ORDER_IDS {
        return Err(Error::of(
            wire::state::TOO_MANY,
            "at most 2,048 blocks are adopted and released in one root update: a larger change goes in several",
        ));
    }
    let share = wire::live::only(shares, &adopt);
    if share.len() > wire::live::ORDER_SHARES {
        return Err(Error::of(
            wire::state::TOO_MANY,
            "at most 16 different read levels are given in one root update: a larger change goes in several",
        ));
    }
    let record = wire::Root {
        account: user,
        app: host::service(),
        host: at.host,
        domain,
        root,
        sequence,
        bytes,
        files,
        time_ms: rt::now_ms(),
        previous,
        blocks,
        set: set.to_vec(),
        delta: wire::live::delta_digest(&adopt, &release, &share).to_vec(),
    };
    let item = SignItem {
        digest: wire::root_digest(&record).to_vec(),
        context: wire::context::ROOT.to_vec(),
    };
    let mut signatures = host::app_sign(mine.sig.to_vec(), vec![item]).await?;
    if signatures.len() != 1 {
        return Err(Error::new("the vault answered something else"));
    }
    Ok(psio::to_pssz(&wire::RootOrder {
        root: record,
        adopt,
        release,
        share,
        signature: signatures.remove(0),
    }))
}

/// The file as the list keeps it.
pub fn tree_file(f: HostFile) -> wire::TreeFile {
    wire::TreeFile {
        path: f.path,
        size: f.size,
        cid: f.cid,
        sealed_key: f.sealed_key,
        parts: f.parts,
        time_ms: f.time_ms,
        read: f.read,
        readers: f.readers,
    }
}

/// WHO MAY READ EACH OF THE BLOCKS `ids`, as the list `files` says: a
/// shared file's level is the level of every block it names.
pub fn shares(files: &[HostFile], ids: &[Vec<u8>]) -> Result<Vec<wire::Share>> {
    let files: Vec<wire::TreeFile> = files.iter().cloned().map(tree_file).collect();
    wire::live::shares_for(&files, ids).map_err(Error::new)
}

/// What is wrong with a level a file is to be shared at (`read` 0: with
/// nobody), if anything.
pub fn level_fault(read: u8, readers: &[String]) -> Option<&'static str> {
    if read != 0 && !wire::read::known(read) {
        return Some("who may read is 0 (you alone), 1 (anyone), 2 (anyone signed in) or 3 (a list of accounts)");
    }
    if readers.len() > wire::read::MAX_READERS || (read == wire::read::LIST) == readers.is_empty() {
        return Some("a list is 1 to 64 accounts, and only the list level has one");
    }
    if readers
        .iter()
        .any(|reader| roots::number_of(reader).is_none())
    {
        return Some("not an account");
    }
    None
}

/// EVERYTHING A LIST OF FILES NAMES AT A HOST, with the list's own block
/// (`top`; empty: none): each file's parts, and FOR A FILE KEPT UNSEALED
/// the block of its own content id (what the host's read door is asked
/// for; whoever writes such a file stores that block). A sealed file's
/// content id is of its plain bytes, which no host has: not named. These
/// are the blocks a root update keeps live.
pub fn named(files: &[HostFile], top: &[u8]) -> Vec<Vec<u8>> {
    let mut all: Vec<Vec<u8>> = Vec::new();
    if !top.is_empty() {
        all.push(top.to_vec());
    }
    for file in files {
        all.extend(wire::live::ids_of(&tree_file(file.clone())));
    }
    // (Each block once, by its digest.)
    wire::live::delta(&[], &all).0
}

pub async fn host_seen(domain: String, sent: Vec<u8>, ack: Vec<u8>) -> Result<Seen> {
    let user = user()?;
    let at = verified(&user, &domain)?;
    let before = remembered(&user, &domain).await?;
    let back = |now: u64| Seen {
        state: state::WENT_BACK.into(),
        why: went_back(&domain, before, now).to_string(),
        ..Seen::default()
    };
    if ack.is_empty() && sent.is_empty() {
        // "You have no root here": so only where this device never saw one.
        return Ok(if before > 0 {
            back(0)
        } else {
            Seen {
                state: state::OK.into(),
                ..Seen::default()
            }
        });
    }
    let mine = own_keys(&user)
        .await?
        .map_err(|no| Error::new(format!("{no}")))?;
    let ack = match checked(&ack, &user, &domain, &at, &mine) {
        Ok(ack) => ack,
        Err(why) => return Ok(unseen(why)),
    };
    if ack.root.sequence < before {
        return Ok(back(ack.root.sequence));
    }
    if !sent.is_empty() {
        let Ok(sent) = psio::from_pssz::<wire::RootOrder>(&sent) else {
            return Ok(unseen("not the update that was sent"));
        };
        if let Err(why) = wire::check_ack(&ack, &sent, &at.key) {
            return Ok(unseen(why));
        }
    }
    let r = ack.root;
    if r.sequence > before {
        Table::<RootSeen>::new()
            .put(&RootSeen {
                user,
                domain,
                sequence: r.sequence,
            })
            .await?;
    }
    Ok(Seen {
        state: state::OK.into(),
        why: String::new(),
        root: r.root,
        sequence: r.sequence,
        bytes: r.bytes,
        files: r.files,
        time_ms: r.time_ms,
        host_time_ms: ack.host_time_ms,
        host_bytes: ack.host_bytes,
    })
}

pub async fn seal_keys(count: u32) -> Result<Option<Vec<FileKey>>> {
    let user = user()?;
    if count == 0 || count as usize > MAX_KEYS {
        return Err(Error::new(format!("1 to {MAX_KEYS} keys at a time")));
    }
    let mine = match own_keys(&user).await? {
        Ok(mine) => mine,
        Err(NoKeys::NoRoots) => return Ok(None),
        Err(no) => return Err(Error::new(format!("{no}"))),
    };
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let key = random()?;
        let sealed = mine
            .seal(wire::context::FILE_KEY, &key, &random()?)
            .map_err(|no| Error::new(format!("{no}")))?;
        out.push(FileKey {
            key: key.to_vec(),
            sealed,
        });
    }
    Ok(Some(out))
}

/// A GIVEN content key in its box sealed to the person (`seal_keys` makes
/// the key itself): for going on with a file whose key is held already.
/// A key seals ONE file's parts, never two files'.
pub async fn seal_key(key: [u8; 32]) -> Result<Option<FileKey>> {
    let user = user()?;
    let mine = match own_keys(&user).await? {
        Ok(mine) => mine,
        Err(NoKeys::NoRoots) => return Ok(None),
        Err(no) => return Err(Error::new(format!("{no}"))),
    };
    let sealed = mine
        .seal(wire::context::FILE_KEY, &key, &random()?)
        .map_err(|no| Error::new(format!("{no}")))?;
    Ok(Some(FileKey {
        key: key.to_vec(),
        sealed,
    }))
}

pub async fn open_keys(sealed: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>> {
    let user = user()?;
    if sealed.is_empty() || sealed.len() > MAX_KEYS {
        return Err(Error::new(format!("1 to {MAX_KEYS} boxes at a time")));
    }
    let mine = own_keys(&user)
        .await?
        .map_err(|no| Error::new(format!("{no}")))?;
    // What is not a box is left out of what the vault is asked, and answered empty.
    let boxes: Vec<Option<([u8; 33], &[u8])>> =
        sealed.iter().map(|s| keys::split_sealed(s).ok()).collect();
    let items: Vec<DecapItem> = boxes
        .iter()
        .flatten()
        .map(|(eph, _)| DecapItem {
            eph: eph.to_vec(),
            context: wire::context::FILE_KEY.to_vec(),
        })
        .collect();
    let mut secrets = if items.is_empty() {
        Vec::new()
    } else {
        host::app_decap(mine.enc.to_vec(), items).await?
    }
    .into_iter();
    Ok(boxes
        .iter()
        .map(|b| match b {
            Some((_, boxed)) => secrets
                .next()
                .and_then(|secret| roots::open_box(&secret, wire::context::FILE_KEY, boxed))
                .filter(|key| key.len() == 32)
                .unwrap_or_default(),
            None => Vec::new(),
        })
        .collect())
}

pub async fn tree_seal(files: Vec<HostFile>) -> Result<Option<Vec<u8>>> {
    let user = user()?;
    let mut files: Vec<wire::TreeFile> = files.into_iter().map(tree_file).collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let tree = wire::Tree {
        version: wire::VERSION,
        files,
    };
    if let Some(fault) = wire::tree_fault(&tree) {
        return Err(Error::new(fault));
    }
    let mine = match own_keys(&user).await? {
        Ok(mine) => mine,
        Err(NoKeys::NoRoots) => return Ok(None),
        Err(no) => return Err(Error::new(format!("{no}"))),
    };
    let sealed = mine
        .seal(wire::context::TREE, &psio::to_pssz(&tree), &random()?)
        .map_err(|no| Error::new(format!("{no}")))?;
    if sealed.len() > wire::MAX_BLOCK {
        return Err(Error::new(
            "too many files for one host in this version: the list of them is over 1 MiB",
        ));
    }
    Ok(Some(sealed))
}

pub async fn tree_open(block: Vec<u8>) -> Result<Option<Vec<HostFile>>> {
    let user = user()?;
    let Ok((eph, boxed)) = keys::split_sealed(&block) else {
        return Ok(None);
    };
    let mine = own_keys(&user)
        .await?
        .map_err(|no| Error::new(format!("{no}")))?;
    let mut secrets = host::app_decap(
        mine.enc.to_vec(),
        vec![DecapItem {
            eph: eph.to_vec(),
            context: wire::context::TREE.to_vec(),
        }],
    )
    .await?;
    let Some(plain) = secrets
        .pop()
        .and_then(|secret| roots::open_box(&secret, wire::context::TREE, boxed))
    else {
        return Ok(None);
    };
    let Ok(tree) = psio::from_pssz::<wire::Tree>(&plain) else {
        return Ok(None);
    };
    if wire::tree_fault(&tree).is_some() {
        return Ok(None);
    }
    Ok(Some(
        tree.files
            .into_iter()
            .map(|f| HostFile {
                path: f.path,
                size: f.size,
                cid: f.cid,
                sealed_key: f.sealed_key,
                parts: f.parts,
                time_ms: f.time_ms,
                read: f.read,
                readers: f.readers,
            })
            .collect(),
    ))
}

async fn sign_order(user: &str, label: &[u8], digest: [u8; 32]) -> Result<Vec<u8>> {
    let mine = own_keys(user)
        .await?
        .map_err(|no| Error::new(format!("{no}")))?;
    let mut signatures = host::app_sign(
        mine.sig.to_vec(),
        vec![SignItem {
            digest: digest.to_vec(),
            context: label.to_vec(),
        }],
    )
    .await?;
    if signatures.len() != 1 {
        return Err(Error::new("the vault answered something else"));
    }
    Ok(signatures.remove(0))
}

/// A host takes a permission only if it was signed later than the last
/// one it took: two signed here within one millisecond are a millisecond
/// apart all the same.
fn later_than_the_last(now_ms: u64) -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    // (A plugin is one thread: a load and a store are enough.)
    static LAST: AtomicU64 = AtomicU64::new(0);
    let at = now_ms.max(LAST.load(Ordering::Relaxed) + 1);
    LAST.store(at, Ordering::Relaxed);
    at
}

/// IN-PLUGIN: the account's signed word for who may read these blocks
/// (`SignedPermit` bytes). No question is asked here: the app's own
/// plugin code decides. A page reaches only `page_files::share`.
/// (A FILE is shared by `files::Files::share`, which gives the level to
/// every block the file names and writes it in the list.)
pub async fn sign_permit(
    domain: String,
    sequence: u64,
    cids: Vec<Vec<u8>>,
    read: u8,
    readers: Vec<String>,
) -> Result<Vec<u8>> {
    let user = user()?;
    let at = verified(&user, &domain)?;
    if cids.len() > wire::live::ORDER_IDS {
        return Err(Error::new("at most 2,048 blocks at a time"));
    }
    if cids.iter().any(|cid| wire::cid_parts(cid).is_none()) {
        return Err(Error::new("not a content id"));
    }
    if !wire::read::known(read) {
        return Err(Error::new(
            "who may read is 1 (anyone), 2 (anyone signed in) or 3 (a list)",
        ));
    }
    if readers.len() > wire::read::MAX_READERS || (read != wire::read::LIST && !readers.is_empty())
    {
        return Err(Error::new(
            "a list is at most 64 accounts, and only the list level has one",
        ));
    }
    if readers
        .iter()
        .any(|reader| roots::number_of(reader).is_none())
    {
        return Err(Error::new("not an account"));
    }
    let order = wire::PermitOrder {
        account: user.clone(),
        app: host::service(),
        host: at.host,
        domain,
        sequence,
        time_ms: later_than_the_last(rt::now_ms()),
        permit: wire::Permit {
            cids,
            read,
            readers,
        },
    };
    let signature = sign_order(&user, wire::context::PERMIT, wire::permit_digest(&order)).await?;
    Ok(psio::to_pssz(&wire::SignedPermit { order, signature }))
}

/// The files that were kept and that `new` no longer keeps: a path of
/// `old` whose content (its content id) no file of `new` has.
pub fn lost<'a>(old: &'a [HostFile], new: &[HostFile]) -> Vec<&'a HostFile> {
    old.iter()
        .filter(|was| was.size > 0 && !new.iter().any(|is| is.cid == was.cid))
        .collect()
}

pub async fn host_statement(domain: String, body: Vec<u8>) -> Result<Statement> {
    let user = user()?;
    let at = verified(&user, &domain)?;
    let no = |why: &str| Statement {
        state: state::NOT_VERIFIED.into(),
        why: why.into(),
        ..Default::default()
    };
    let Ok(signed) = psio::from_pssz::<wire::SignedStatement>(&body) else {
        return Ok(no("the host's answer is not a statement"));
    };
    if let Err(why) =
        wire::check_statement(&signed, &at.host, &domain, &user, &host::service(), &at.key)
    {
        return Ok(no(why));
    }
    let s = signed.statement;
    let digest = wire::statement_digest(&s).to_vec();
    Ok(Statement {
        state: state::OK.into(),
        why: String::new(),
        period: s.period,
        closed: s.closed,
        time_ms: s.time_ms,
        bytes: s.bytes,
        blocks: s.blocks,
        byte_ms: s.byte_ms,
        bytes_in: s.bytes_in,
        bytes_out: s.bytes_out,
        public_out: s.public_out,
        relay_bytes: s.relay_bytes,
        requests: s.requests,
        storage_price: s.storage_price,
        net_price: s.net_price,
        cpu_price: s.cpu_price,
        block: s.block,
        charge: s.charge,
        root_sequence: s.root_sequence,
        grace: s.grace,
        balance: s.balance,
        unlimited: s.unlimited,
        owed: s.owed,
        digest,
    })
}

/// WHAT AN APP'S PAGE MAY ASK (the methods `hosts_handler!` exports). The
/// gate is not the exporter's choice: every one is the app's OWN PAGE, on
/// a chain of calls that page started, and nobody else. What a page could
/// do harm with is asked of the person BY THE CLIENT (`host::ask`: drawn
/// by the supervisor, the dock or the terminal, never by the page):
/// content that stops being kept, a file made public at the person's
/// cost, and keys opened in bulk. The functions of this crate outside
/// this module are for an app's own plugin code and ask nothing.
pub mod page {
    use super::*;

    /// How many content keys a page is given in ten minutes before the
    /// person is asked. WHY 120: a folder shown with thumbnails opens one
    /// key a file shown, and two full screens of them are well under it,
    /// so looking around never asks; a bulk action over more files than
    /// that asks ONCE (the answer holds for ten minutes, however many
    /// files the action then opens). It does not stop a page that runs
    /// hostile code from reading files; it keeps it from taking every
    /// key at once without the person seeing a question they did not
    /// cause.
    pub const OPEN_FREELY: usize = 120;
    const OPEN_WINDOW_MS: u64 = 10 * 60 * 1000;

    #[derive(Default)]
    struct Opened {
        /// When each key of the window was opened.
        at: std::collections::VecDeque<u64>,
        /// The person said "go on" at this time.
        allowed: u64,
    }
    thread_local! {
        static OPENED: RefCell<BTreeMap<String, Opened>> = RefCell::new(BTreeMap::new());
    }

    /// The person's answer to a question the client draws. Their "no" is a failure of kind `declined`.
    pub(crate) async fn press(title: String, text: String, yes: &str) -> Result<()> {
        if host::ask(host::Question {
            title,
            text,
            choices: vec![yes.to_string(), "Cancel".to_string()],
        })
        .await?
            != 0
        {
            return Err(Error::of(kind::DECLINED, "you did not approve it"));
        }
        Ok(())
    }

    fn names(files: &[&HostFile]) -> String {
        let mut shown: Vec<String> = files.iter().take(5).map(|f| f.path.clone()).collect();
        if files.len() > 5 {
            shown.push(format!("and {} more", files.len() - 5));
        }
        shown.join(", ")
    }

    /// The list the host holds now, opened by the plugin itself: `last`
    /// checked (both signatures, not older than this device has seen) and
    /// `tree` the very block it names.
    async fn current(domain: &str, last: &[u8], tree: &[u8]) -> Result<(u64, Vec<HostFile>)> {
        let user = user()?;
        let at = verified(&user, domain)?;
        let before = remembered(&user, domain).await?;
        if last.is_empty() {
            if before > 0 {
                return Err(stale(domain));
            }
            if !tree.is_empty() {
                return Err(Error::new("a list without the root that names it"));
            }
            return Ok((0, Vec::new()));
        }
        let mine = own_keys(&user)
            .await?
            .map_err(|no| Error::new(format!("{no}")))?;
        let ack = checked(last, &user, domain, &at, &mine).map_err(Error::new)?;
        if ack.root.sequence < before {
            return Err(stale(domain));
        }
        if ack.root.root.is_empty() {
            return Ok((ack.root.sequence, Vec::new()));
        }
        if wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(tree)) != ack.root.root {
            return Err(Error::new("this is not the list the root names"));
        }
        let files = super::tree_open(tree.to_vec())
            .await?
            .ok_or_else(|| Error::new("the root names a list that is not this account's"))?;
        Ok((ack.root.sequence, files))
    }

    pub async fn host_hello(domain: String) -> Result<Hello> {
        own_page()?;
        super::host_hello(domain).await
    }
    pub async fn host_listed(domain: String) -> Result<Vec<String>> {
        own_page()?;
        super::host_listed(domain).await
    }
    pub async fn host_open(domain: String, answer: Vec<u8>) -> Result<Opening> {
        own_page()?;
        super::host_open(domain, answer).await
    }
    pub async fn host_seen(domain: String, sent: Vec<u8>, ack: Vec<u8>) -> Result<Seen> {
        own_page()?;
        super::host_seen(domain, sent, ack).await
    }
    pub async fn seal_keys(count: u32) -> Result<Option<Vec<FileKey>>> {
        own_page()?;
        super::seal_keys(count).await
    }
    pub async fn tree_open(block: Vec<u8>) -> Result<Option<Vec<HostFile>>> {
        own_page()?;
        super::tree_open(block).await
    }
    pub async fn host_statement(domain: String, body: Vec<u8>) -> Result<Statement> {
        own_page()?;
        super::host_statement(domain, body).await
    }

    pub async fn open_keys(sealed: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>> {
        own_page()?;
        if sealed.len() != 1 {
            return Err(Error::new(
                "one file's key at a time: the file being opened",
            ));
        }
        let user = user()?;
        let now = rt::now_ms();
        let over = OPENED.with(|o| {
            let mut o = o.borrow_mut();
            let mine = o.entry(user.clone()).or_default();
            while mine
                .at
                .front()
                .is_some_and(|at| now.saturating_sub(*at) > OPEN_WINDOW_MS)
            {
                mine.at.pop_front();
            }
            mine.at.len() >= OPEN_FREELY && now.saturating_sub(mine.allowed) > OPEN_WINDOW_MS
        });
        if over {
            let app = host::service();
            press(format!("Go on opening files in {app}?"), format!("{app} has opened {OPEN_FREELY} of your sealed files in the last ten minutes. Go on only if you asked for it (a download of many files, a large folder)."), "Go on").await?;
            OPENED.with(|o| o.borrow_mut().entry(user.clone()).or_default().allowed = rt::now_ms());
        }
        let keys = super::open_keys(sealed).await?;
        OPENED.with(|o| o.borrow_mut().entry(user).or_default().at.push_back(now));
        Ok(keys)
    }

    pub async fn tree_root(
        domain: String,
        last: Vec<u8>,
        tree: Vec<u8>,
        mut files: Vec<HostFile>,
    ) -> Result<Option<TreeRoot>> {
        own_page()?;
        let (_, old) = current(&domain, &last, &tree).await?;
        // WHO A FILE IS SHARED WITH IS NOT THE PAGE'S WORD HERE: a path keeps the level the list has for it
        // (so a file changed after it was shared carries the level to its new blocks, below), and a new path
        // is the owner's alone.
        for file in &mut files {
            let was = old.iter().find(|was| was.path == file.path);
            file.read = was.map_or(0, |was| was.read);
            file.readers = was.map(|was| was.readers.clone()).unwrap_or_default();
        }
        let old_top = if tree.is_empty() {
            Vec::new()
        } else {
            wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(&tree))
        };
        let gone = lost(&old, &files);
        if !gone.is_empty() {
            let replaced = gone
                .iter()
                .all(|was| files.iter().any(|is| is.path == was.path));
            let (title, yes) = if replaced {
                (format!("Replace at {domain}?"), "Replace")
            } else {
                (format!("Delete from {domain}?"), "Delete")
            };
            press(
                title,
                format!(
                    "{} will no longer be kept at {domain}: {}. This cannot be undone.",
                    if gone.len() == 1 {
                        "This file"
                    } else {
                        "These files"
                    },
                    names(&gone)
                ),
                yes,
            )
            .await?;
        }
        let Some(block) = super::tree_seal(files.clone()).await? else {
            return Ok(None);
        };
        let root = wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(&block));
        // WHAT THE NEW LIST NAMES AND THE OLD ONE DID NOT is adopted, the reverse released, in the update itself:
        // the plugin opened the old list and sealed the new one, so the page chooses neither list of blocks.
        let (adopt, release) =
            wire::live::delta(&super::named(&old, &old_top), &super::named(&files, &root));
        let shares = super::shares(&files, &adopt)?;
        let update = super::host_root(
            domain,
            last,
            root,
            files.iter().map(|f| f.size).sum(),
            files.len() as u32,
            super::Change::Lists { adopt, release },
            &shares,
        )
        .await?;
        Ok(Some(TreeRoot { block, update }))
    }
}

/// THE ACCOUNT'S FILES AT A HOST, FOR THE FILES APP'S OWN PAGE: the page
/// hands its plugin parts and names; the plugin's store (`files::Files`
/// over `store::Outside`) seals, talks to the host and moves the root.
/// The page contacts no host and signs nothing. One part crosses a call
/// (at most `files::PART` bytes), so neither side holds a file whole.
///
/// AS BUILT, beside the design ("The Files page through its plugin",
/// XFILES.md): parts are handed IN ORDER, one at a time; an upload is
/// kept in the plugin's memory only, so one that is cut off begins again
/// (what it had stored is freed by the host after its window); an
/// unsealed file is at most one block; a copy by pin is of an unsealed
/// file.
pub mod page_files {
    use super::*;
    use crate::api::{Put, Upload};
    use crate::files::{self, Files};
    use crate::store::{Outside, Store};

    struct Begun {
        user: String,
        domain: String,
        path: String,
        size: u64,
        key: Option<FileKey>,
        parts: Vec<Vec<u8>>,
        got: u64,
        /// Plain bytes not yet a whole chunk of the content id, and the chunks' digests so far.
        carry: Vec<u8>,
        chunks: Vec<(ipfs_core::Digest, u32)>,
    }
    thread_local! {
        /// An open session a (person, host): taken out while a call uses it.
        static OPEN: RefCell<BTreeMap<(String, String), Session>> = RefCell::new(BTreeMap::new());
        static BEGUN: RefCell<BTreeMap<u64, Begun>> = RefCell::new(BTreeMap::new());
        static NEXT: RefCell<u64> = const { RefCell::new(0) };
    }
    /// At most this many uploads are begun and not ended in one page's life.
    const MAX_BEGUN: usize = 16;
    const KEPT_MS: u64 = 20 * 60 * 1000;

    /// A session with its age.
    struct Session {
        files: Files<Outside>,
        opened: u64,
    }
    impl std::ops::Deref for Session {
        type Target = Files<Outside>;
        fn deref(&self) -> &Files<Outside> {
            &self.files
        }
    }
    impl std::ops::DerefMut for Session {
        fn deref_mut(&mut self) -> &mut Files<Outside> {
            &mut self.files
        }
    }

    async fn take(user: &str, domain: &str) -> Result<Session> {
        let at = (user.to_string(), domain.to_string());
        match OPEN.with(|o| o.borrow_mut().remove(&at)) {
            // (A session is the host's for thirty minutes: one older than twenty is not used again.)
            Some(open) if rt::now_ms().saturating_sub(open.opened) < KEPT_MS => Ok(open),
            _ => Ok(Session {
                files: Files::new(Store::open(domain, Outside).await?),
                opened: rt::now_ms(),
            }),
        }
    }
    /// (A session that failed is not kept: the next call opens one anew.)
    fn keep<R>(user: &str, domain: &str, open: Session, result: Result<R>) -> Result<R> {
        if result.is_ok() {
            OPEN.with(|o| {
                o.borrow_mut()
                    .insert((user.to_string(), domain.to_string()), open)
            });
        }
        result
    }
    fn part_size(sealed: bool) -> usize {
        if sealed {
            files::PART - 16
        } else {
            store::MAX_BLOCK
        }
    }

    pub async fn files(domain: String) -> Result<Vec<HostFile>> {
        own_page()?;
        let user = user()?;
        let mut open = take(&user, &domain).await?;
        let result = match open.refresh().await {
            Ok(()) => open.list().await,
            Err(error) => Err(error),
        };
        keep(&user, &domain, open, result)
    }

    pub async fn put_begin(
        domain: String,
        path: String,
        size: u64,
        sealed: bool,
    ) -> Result<Upload> {
        own_page()?;
        let user = user()?;
        if path.is_empty() || path.len() > 1024 {
            return Err(Error::new("a file's name is 1 to 1,024 bytes"));
        }
        let unit = part_size(sealed) as u64;
        if !sealed && size > unit {
            return Err(Error::of(store::kind::TOO_MANY, "A file kept unsealed at a host is at most 1,040,000 bytes for now. Seal it to keep a larger one."));
        }
        if size.div_ceil(unit) as usize > files::MAX_PARTS {
            return Err(Error::of(
                store::kind::TOO_MANY,
                "This file is larger than 2 GB. A host cannot take a file that large yet.",
            ));
        }
        if BEGUN.with(|b| b.borrow().len()) >= MAX_BEGUN {
            return Err(Error::new(
                "too many uploads are open: end or abort one first",
            ));
        }
        // The session, the room, and the person's word where a file of that name is kept already: all before
        // a byte of the file is sent.
        let mut open = take(&user, &domain).await?;
        let looked = async {
            if !open.store.room().await?.takes(size) {
                return Err(Error::new(format!(
                    "{domain} has no room for this file in what you may keep there"
                )));
            }
            open.refresh().await?;
            open.list().await
        }
        .await;
        let kept = keep(&user, &domain, open, looked)?;
        if kept.iter().any(|f| f.path == path) {
            page::press(format!("Replace at {domain}?"), format!("{path} is kept at {domain} already. The file there will be replaced by this one. This cannot be undone."), "Replace").await?;
        }
        let key = if sealed {
            Some(
                super::seal_keys(1)
                    .await?
                    .and_then(|mut keys| keys.pop())
                    .ok_or_else(|| {
                        Error::of(files::NO_ROOTS, "this account has published no key roots")
                    })?,
            )
        } else {
            None
        };
        let upload = NEXT.with(|n| {
            *n.borrow_mut() += 1;
            *n.borrow()
        });
        BEGUN.with(|b| {
            b.borrow_mut().insert(
                upload,
                Begun {
                    user,
                    domain,
                    path,
                    size,
                    key,
                    parts: Vec::new(),
                    got: 0,
                    carry: Vec::new(),
                    chunks: Vec::new(),
                },
            )
        });
        Ok(Upload {
            upload,
            part_size: unit as u32,
            have: 0,
        })
    }

    pub async fn put_part(upload: u64, index: u32, bytes: Vec<u8>) -> Result<bool> {
        own_page()?;
        let user = user()?;
        let no = || Error::new("no such upload: begin it again");
        let (domain, block) = BEGUN.with(|b| {
            let b = b.borrow();
            let begun = b
                .get(&upload)
                .filter(|begun| begun.user == user)
                .ok_or_else(no)?;
            let unit = part_size(begun.key.is_some()) as u64;
            let left = begun.size - begun.got;
            if index as usize != begun.parts.len() {
                return Err(Error::new(format!(
                    "parts are handed in order: part {} is next",
                    begun.parts.len()
                )));
            }
            if bytes.is_empty() || bytes.len() as u64 != left.min(unit) {
                return Err(Error::new(format!(
                    "part {index} is {} bytes",
                    left.min(unit)
                )));
            }
            let block = match &begun.key {
                Some(key) => files::seal_part(&key.key, index as usize, &bytes)?,
                None => bytes.clone(),
            };
            Ok((begun.domain.clone(), block))
        })?;
        let open = take(&user, &domain).await?;
        let stored = open.store.put(&block).await;
        let id = keep(&user, &domain, open, stored)?;
        BEGUN.with(|b| {
            let mut b = b.borrow_mut();
            let begun = b.get_mut(&upload).ok_or_else(no)?;
            if index as usize != begun.parts.len() {
                return Err(Error::new("parts are handed one at a time"));
            }
            begun.parts.push(id);
            begun.got += bytes.len() as u64;
            begun.carry.extend_from_slice(&bytes);
            while begun.carry.len() >= files::CHUNK {
                let rest = begun.carry.split_off(files::CHUNK);
                begun
                    .chunks
                    .push((ipfs_core::sha256(&begun.carry), files::CHUNK as u32));
                begun.carry = rest;
            }
            Ok(true)
        })
    }

    pub async fn put_end(upload: u64) -> Result<Put> {
        own_page()?;
        let user = user()?;
        let mut begun = BEGUN.with(|b| {
            let mut b = b.borrow_mut();
            match b.get(&upload) {
                Some(begun) if begun.user == user && begun.got == begun.size => {
                    Ok(b.remove(&upload).unwrap())
                }
                Some(begun) if begun.user == user => Err(Error::new(format!(
                    "{} of {} bytes were handed over",
                    begun.got, begun.size
                ))),
                _ => Err(Error::new("no such upload: begin it again")),
            }
        })?;
        if !begun.carry.is_empty() {
            begun
                .chunks
                .push((ipfs_core::sha256(&begun.carry), begun.carry.len() as u32));
        }
        let file = HostFile {
            path: begun.path,
            size: begun.size,
            cid: files::file_id_of(&begun.chunks),
            sealed_key: begun.key.map(|k| k.sealed).unwrap_or_default(),
            parts: begun.parts,
            time_ms: rt::now_ms(),
            // (The path's level, if it had one, is kept: `Files::name`.)
            read: 0,
            readers: Vec::new(),
        };
        let put = Put {
            cid: file.cid.clone(),
            parts: file.parts.len() as u32,
        };
        let mut open = take(&user, &begun.domain).await?;
        let named = open.name(file).await;
        keep(&user, &begun.domain, open, named)?;
        Ok(put)
    }

    pub async fn put_abort(upload: u64) -> Result<()> {
        own_page()?;
        let user = user()?;
        BEGUN.with(|b| {
            let mut b = b.borrow_mut();
            if b.get(&upload).is_some_and(|begun| begun.user == user) {
                b.remove(&upload);
            }
        });
        Ok(())
    }

    pub async fn get_part(domain: String, path: String, index: u32) -> Result<Vec<u8>> {
        own_page()?;
        let user = user()?;
        let mut open = take(&user, &domain).await?;
        let part = open.part(&path, index as usize).await;
        keep(&user, &domain, open, part)
    }

    pub async fn remove(domain: String, path: String) -> Result<()> {
        own_page()?;
        let user = user()?;
        page::press(
            format!("Delete from {domain}?"),
            format!("This file will no longer be kept at {domain}: {path}. This cannot be undone."),
            "Delete",
        )
        .await?;
        let mut open = take(&user, &domain).await?;
        let gone = open.remove(&path).await;
        keep(&user, &domain, open, gone)
    }

    pub async fn copy(domain: String, file: HostFile) -> Result<Put> {
        own_page()?;
        let user = user()?;
        if !file.sealed_key.is_empty() {
            return Err(Error::new("a sealed file is copied by its keys, which is not built: only a file kept unsealed is copied by its ids"));
        }
        if file.path.is_empty()
            || file.parts.is_empty()
            || file.parts.len() > files::MAX_PARTS
            || file.parts.iter().any(|id| wire::cid_parts(id).is_none())
            || wire::cid_from_text(&file.cid).is_none()
        {
            return Err(Error::new("this is not a file's entry"));
        }
        let put = Put {
            cid: file.cid.clone(),
            parts: file.parts.len() as u32,
        };
        let mut open = take(&user, &domain).await?;
        let looked = async {
            open.refresh().await?;
            open.list().await
        }
        .await;
        let kept = keep(&user, &domain, open, looked)?;
        if kept.iter().any(|f| f.path == file.path) {
            page::press(format!("Replace at {domain}?"), format!("{} is kept at {domain} already. The file there will be replaced by the copy. This cannot be undone.", file.path), "Replace").await?;
        }
        let mut open = take(&user, &domain).await?;
        let named = open
            .name(HostFile {
                time_ms: rt::now_ms(),
                ..file
            })
            .await;
        keep(&user, &domain, open, named)?;
        Ok(put)
    }

    /// WHO MAY READ a file, or every file of a folder (`path`: the file,
    /// or the folder with no `/` after it). `read`: 0 nobody but the
    /// owner, 1 anyone, 2 anyone signed in at the host, 3 `readers`. The
    /// level is given to EVERY BLOCK the files name and written in the
    /// list, so a file changed later stays shared. The number of files.
    /// Making public is asked of the person: they pay for every read.
    pub async fn share(
        domain: String,
        path: String,
        read: u8,
        readers: Vec<String>,
    ) -> Result<u32> {
        own_page()?;
        let user = user()?;
        if let Some(fault) = level_fault(read, &readers) {
            return Err(Error::new(fault));
        }
        let mut open = take(&user, &domain).await?;
        let looked = async {
            open.refresh().await?;
            open.list().await
        }
        .await;
        let kept = keep(&user, &domain, open, looked)?;
        let under = files::under(&kept, &path);
        if under.is_empty() {
            return Err(Error::new(format!(
                "{path} is not in your files at {domain}"
            )));
        }
        if read == wire::read::PUBLIC {
            let at = verified(&user, &domain)?;
            let bytes: u64 = under.iter().map(|f| f.size).sum();
            let what = if under.len() == 1 && under[0].path == path {
                format!("{path} ({bytes} bytes)")
            } else {
                format!("the {} files in {path} ({bytes} bytes)", under.len())
            };
            page::press(format!("Make {path} public?"), format!("Anyone, with no sign-in, will be able to read {what} from {} at {domain}. YOU PAY {} for every read by anybody, for as long as it stays public.", at.host, at.host), "Make public").await?;
        }
        let mut open = take(&user, &domain).await?;
        let shared = open.share(&path, read, &readers).await;
        keep(&user, &domain, open, shared)
    }
}

/// The handler of an app's `<app>.hosts` interface: every method is
/// `page::*`, gated to the app's own page. There is no way to export
/// them under another gate.
#[macro_export]
macro_rules! hosts_handler {
    ($vis:vis $Name:ident, $Handler:path) => {
        $crate::hosts_handler!(@make $vis $Name, $Handler;);
    };
    // With the Files app's file calls (`hosts_interface!(.., files)`).
    ($vis:vis $Name:ident, $Handler:path, files) => {
        $crate::hosts_handler!(@make $vis $Name, $Handler;
            async fn files(&self, domain: String) -> $crate::Result<Vec<$crate::api::HostFile>> {
                $crate::page_files::files(domain).await
            }
            async fn put_begin(&self, domain: String, path: String, size: u64, sealed: bool) -> $crate::Result<$crate::api::Upload> {
                $crate::page_files::put_begin(domain, path, size, sealed).await
            }
            async fn put_part(&self, upload: u64, index: u32, bytes: Vec<u8>) -> $crate::Result<bool> {
                $crate::page_files::put_part(upload, index, bytes).await
            }
            async fn put_end(&self, upload: u64) -> $crate::Result<$crate::api::Put> {
                $crate::page_files::put_end(upload).await
            }
            async fn put_abort(&self, upload: u64) -> $crate::Result<()> {
                $crate::page_files::put_abort(upload).await
            }
            async fn get_part(&self, domain: String, path: String, index: u32) -> $crate::Result<Vec<u8>> {
                $crate::page_files::get_part(domain, path, index).await
            }
            async fn remove(&self, domain: String, path: String) -> $crate::Result<()> {
                $crate::page_files::remove(domain, path).await
            }
            async fn copy(&self, domain: String, file: $crate::api::HostFile) -> $crate::Result<$crate::api::Put> {
                $crate::page_files::copy(domain, file).await
            }
            async fn share(&self, domain: String, path: String, read: u8, readers: Vec<String>) -> $crate::Result<u32> {
                $crate::page_files::share(domain, path, read, readers).await
            }
        );
    };
    (@make $vis:vis $Name:ident, $Handler:path; $($more:item)*) => {
        $vis struct $Name;
        impl $Handler for $Name {
            async fn host_hello(&self, domain: String) -> $crate::Result<$crate::api::Hello> {
                $crate::page::host_hello(domain).await
            }
            async fn host_listed(&self, domain: String) -> $crate::Result<Vec<String>> {
                $crate::page::host_listed(domain).await
            }
            async fn host_open(&self, domain: String, answer: Vec<u8>) -> $crate::Result<$crate::api::Opening> {
                $crate::page::host_open(domain, answer).await
            }
            async fn host_seen(&self, domain: String, sent: Vec<u8>, ack: Vec<u8>) -> $crate::Result<$crate::api::Seen> {
                $crate::page::host_seen(domain, sent, ack).await
            }
            async fn seal_keys(&self, count: u32) -> $crate::Result<Option<Vec<$crate::api::FileKey>>> {
                $crate::page::seal_keys(count).await
            }
            async fn open_keys(&self, sealed: Vec<Vec<u8>>) -> $crate::Result<Vec<Vec<u8>>> {
                $crate::page::open_keys(sealed).await
            }
            async fn tree_open(&self, block: Vec<u8>) -> $crate::Result<Option<Vec<$crate::api::HostFile>>> {
                $crate::page::tree_open(block).await
            }
            async fn tree_root(&self, domain: String, last: Vec<u8>, tree: Vec<u8>, files: Vec<$crate::api::HostFile>) -> $crate::Result<Option<$crate::api::TreeRoot>> {
                $crate::page::tree_root(domain, last, tree, files).await
            }
            async fn host_statement(&self, domain: String, body: Vec<u8>) -> $crate::Result<$crate::api::Statement> {
                $crate::page::host_statement(domain, body).await
            }
            $($more)*
        }
    };
}
