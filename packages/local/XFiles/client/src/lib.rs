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

pub use xfiles_client_api as api;
use api::{state, FileKey, Hello, HostFile, Opening, Seen, Statement, MAX_KEYS};
use hosts_client_api as registry;
use key_roots_client_api::{self as roots, keys, NoKeys};
use psibase_client_plugin::host::{self, DecapItem, SignItem};
use psibase_client_plugin::{envelope, kind, rt, Remote};
pub use psibase_client_plugin::{Error, Result};
use std::cell::RefCell;
use std::collections::BTreeMap;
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
    if host::origin() != host::service() || !envelope::is_view(&host::sender()) || envelope::app_of(&host::sender()) != host::service() {
        return Err(Error::new("own page only: files at a host are handled by the app's own page"));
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
    std::fs::File::open("/dev/urandom").and_then(|mut file| file.read_exact(&mut out)).map_err(|_| Error::new("no randomness"))?;
    Ok(out)
}

fn domain_ok(domain: &str) -> Result<()> {
    let label = |l: &str| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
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
    let mut entries = roots::api::Proxy(Remote::new(roots::SERVICE)).roots_of(vec![user.to_string()]).await?;
    let entry = entries.pop().ok_or_else(|| Error::new("the key roots directory answered nothing"))?;
    Ok(entry.keys(&host::service(), &chain()?))
}

fn vault_state(error: &Error) -> Option<&'static str> {
    [kind::VAULT_LOCKED, kind::VAULT_APART, kind::OTHER_PASSKEY].into_iter().find(|k| error.kind() == *k)
}

fn refused(why: impl Into<String>) -> Opening {
    Opening { state: state::NOT_VERIFIED.into(), why: why.into(), ..Opening::default() }
}

fn verified(user: &str, domain: &str) -> Result<Verified> {
    STATE.with(|s| s.borrow().verified.get(&(user.to_string(), domain.to_string())).cloned()).ok_or_else(|| Error::new("this host has not been verified in this session: open it first"))
}

fn unseen(why: impl Into<String>) -> Seen {
    Seen { state: state::NOT_VERIFIED.into(), why: why.into(), ..Seen::default() }
}

/// A root the host answered, checked: this account's, in this app, at
/// this host and domain, with both signatures.
fn checked(ack: &[u8], user: &str, domain: &str, at: &Verified, mine: &roots::AppKeys) -> core::result::Result<wire::RootAck, String> {
    let ack: wire::RootAck = psio::from_pssz(ack).map_err(|_| "the host's answer is not a root".to_string())?;
    wire::check_stored_root(&ack, &at.host, domain, user, &host::service(), &mine.scope.chain_id, &mine.sig, &at.key).map_err(str::to_string)?;
    Ok(ack)
}

pub async fn host_hello(domain: String) -> Result<Hello> {
    let user = user()?;
    domain_ok(&domain)?;
    let nonce = random()?.to_vec();
    let now = rt::now_ms();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.asked.retain(|_, (_, at)| now.saturating_sub(*at) <= wire::NONCE_MS);
        s.asked.insert((user, domain.clone()), (nonce.clone(), now));
    });
    Ok(Hello { body: psio::to_pssz(&wire::Challenge { nonce, domain }) })
}

pub async fn host_listed(domain: String) -> Result<Vec<String>> {
    user()?;
    domain_ok(&domain)?;
    registry::api::Proxy(Remote::new(registry::SERVICE)).claimants(domain).await
}

pub async fn host_open(domain: String, answer: Vec<u8>) -> Result<Opening> {
    let user = user()?;
    domain_ok(&domain)?;
    let now = rt::now_ms();
    // The nonce is taken whatever follows: an answer is tried once.
    let asked = STATE.with(|s| s.borrow_mut().asked.remove(&(user.clone(), domain.clone())));
    let Some((nonce, at)) = asked.filter(|(_, at)| now.saturating_sub(*at) <= wire::NONCE_MS) else {
        return Ok(refused("no question is open for this domain: ask again"));
    };
    let _ = at;
    let Ok(answer) = psio::from_pssz::<wire::ChallengeAnswer>(&answer) else { return Ok(refused("the node's answer is not one")) };
    // WHO THE CHAIN SAYS THIS IS: the row of the account the node names, read through the person's own node.
    let claimed = answer.signed.account.clone();
    if roots::number_of(&claimed).is_none() {
        return Ok(refused("the node names no account"));
    }
    let Some(row) = registry::api::Proxy(Remote::new(registry::SERVICE)).host(claimed.clone()).await? else {
        return Ok(refused(format!("{claimed} is not a registered host")));
    };
    if row.account != claimed || !row.domains.iter().any(|d| *d == domain) {
        return Ok(refused(format!("the Hosts registry does not list {domain} for {claimed}")));
    }
    if let Err(why) = wire::check_challenge(&answer, &claimed, &domain, &row.key, &nonce, now) {
        return Ok(refused(why));
    }
    // Verified. Only now is anything of the person's signed for it.
    let mine = match own_keys(&user).await? {
        Ok(mine) => mine,
        Err(NoKeys::NoRoots) => return Ok(Opening { state: state::NO_ROOTS.into(), why: "this account has published no key roots".into(), host: claimed, ..Opening::default() }),
        Err(no) => return Err(Error::new(format!("{no}"))),
    };
    let session = wire::Session { host: claimed.clone(), domain: domain.clone(), account: user.clone(), app: host::service(), expires_ms: now + SESSION_MS, host_nonce: answer.signed.host_nonce.clone() };
    let item = SignItem { digest: wire::session_digest(&session).to_vec(), context: wire::context::SESSION.to_vec() };
    let signature = match host::app_sign(mine.sig.to_vec(), vec![item]).await {
        Ok(mut signatures) if signatures.len() == 1 => signatures.remove(0),
        Ok(_) => return Err(Error::new("the vault answered something else")),
        Err(error) => match vault_state(&error) {
            Some(kind) => return Ok(Opening { state: state::NO_VAULT.into(), why: kind.into(), host: claimed, ..Opening::default() }),
            None => return Err(error),
        },
    };
    STATE.with(|s| s.borrow_mut().verified.insert((user, domain), Verified { host: claimed.clone(), key: row.key.clone() }));
    Ok(Opening { state: state::OK.into(), why: String::new(), host: claimed, expires_ms: session.expires_ms, body: psio::to_pssz(&wire::SessionRequest { session, signature }) })
}

pub async fn host_root(domain: String, last: Vec<u8>, root: Vec<u8>, bytes: u64, files: u32) -> Result<Vec<u8>> {
    let user = user()?;
    let at = verified(&user, &domain)?;
    if !root.is_empty() && wire::cid_parts(&root).is_none() {
        return Err(Error::new("the root is not a content id"));
    }
    let mine = own_keys(&user).await?.map_err(|no| Error::new(format!("{no}")))?;
    let (sequence, previous) = if last.is_empty() {
        (1, vec![0u8; 32])
    } else {
        let last = checked(&last, &user, &domain, &at, &mine).map_err(Error::new)?;
        (last.root.sequence + 1, wire::root_digest(&last.root).to_vec())
    };
    let record = wire::Root { account: user, app: host::service(), host: at.host, domain, root, sequence, bytes, files, time_ms: rt::now_ms(), previous };
    let item = SignItem { digest: wire::root_digest(&record).to_vec(), context: wire::context::ROOT.to_vec() };
    let mut signatures = host::app_sign(mine.sig.to_vec(), vec![item]).await?;
    if signatures.len() != 1 {
        return Err(Error::new("the vault answered something else"));
    }
    Ok(psio::to_pssz(&wire::RootUpdate { root: record, signature: signatures.remove(0) }))
}

pub async fn host_seen(domain: String, sent: Vec<u8>, ack: Vec<u8>) -> Result<Seen> {
    let user = user()?;
    let at = verified(&user, &domain)?;
    let mine = own_keys(&user).await?.map_err(|no| Error::new(format!("{no}")))?;
    let ack = match checked(&ack, &user, &domain, &at, &mine) {
        Ok(ack) => ack,
        Err(why) => return Ok(unseen(why)),
    };
    if !sent.is_empty() {
        let Ok(sent) = psio::from_pssz::<wire::RootUpdate>(&sent) else { return Ok(unseen("not the update that was sent")) };
        if let Err(why) = wire::check_ack(&ack, &sent, &at.key) {
            return Ok(unseen(why));
        }
    }
    let r = ack.root;
    Ok(Seen { state: state::OK.into(), why: String::new(), root: r.root, sequence: r.sequence, bytes: r.bytes, files: r.files, time_ms: r.time_ms, host_time_ms: ack.host_time_ms, host_bytes: ack.host_bytes })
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
        let sealed = mine.seal(wire::context::FILE_KEY, &key, &random()?).map_err(|no| Error::new(format!("{no}")))?;
        out.push(FileKey { key: key.to_vec(), sealed });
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
    let sealed = mine.seal(wire::context::FILE_KEY, &key, &random()?).map_err(|no| Error::new(format!("{no}")))?;
    Ok(Some(FileKey { key: key.to_vec(), sealed }))
}

pub async fn open_keys(sealed: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>> {
    let user = user()?;
    if sealed.is_empty() || sealed.len() > MAX_KEYS {
        return Err(Error::new(format!("1 to {MAX_KEYS} boxes at a time")));
    }
    let mine = own_keys(&user).await?.map_err(|no| Error::new(format!("{no}")))?;
    // What is not a box is left out of what the vault is asked, and answered empty.
    let boxes: Vec<Option<([u8; 33], &[u8])>> = sealed.iter().map(|s| keys::split_sealed(s).ok()).collect();
    let items: Vec<DecapItem> = boxes.iter().flatten().map(|(eph, _)| DecapItem { eph: eph.to_vec(), context: wire::context::FILE_KEY.to_vec() }).collect();
    let mut secrets = if items.is_empty() { Vec::new() } else { host::app_decap(mine.enc.to_vec(), items).await? }.into_iter();
    Ok(boxes
        .iter()
        .map(|b| match b {
            Some((_, boxed)) => secrets.next().and_then(|secret| roots::open_box(&secret, wire::context::FILE_KEY, boxed)).filter(|key| key.len() == 32).unwrap_or_default(),
            None => Vec::new(),
        })
        .collect())
}

pub async fn tree_seal(files: Vec<HostFile>) -> Result<Option<Vec<u8>>> {
    let user = user()?;
    let mut files: Vec<wire::TreeFile> = files.into_iter().map(|f| wire::TreeFile { path: f.path, size: f.size, cid: f.cid, sealed_key: f.sealed_key, parts: f.parts, time_ms: f.time_ms }).collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let tree = wire::Tree { version: wire::VERSION, files };
    if let Some(fault) = wire::tree_fault(&tree) {
        return Err(Error::new(fault));
    }
    let mine = match own_keys(&user).await? {
        Ok(mine) => mine,
        Err(NoKeys::NoRoots) => return Ok(None),
        Err(no) => return Err(Error::new(format!("{no}"))),
    };
    let sealed = mine.seal(wire::context::TREE, &psio::to_pssz(&tree), &random()?).map_err(|no| Error::new(format!("{no}")))?;
    if sealed.len() > wire::MAX_BLOCK {
        return Err(Error::new("too many files for one host in this version: the list of them is over 1 MiB"));
    }
    Ok(Some(sealed))
}

pub async fn tree_open(block: Vec<u8>) -> Result<Option<Vec<HostFile>>> {
    let user = user()?;
    let Ok((eph, boxed)) = keys::split_sealed(&block) else { return Ok(None) };
    let mine = own_keys(&user).await?.map_err(|no| Error::new(format!("{no}")))?;
    let mut secrets = host::app_decap(mine.enc.to_vec(), vec![DecapItem { eph: eph.to_vec(), context: wire::context::TREE.to_vec() }]).await?;
    let Some(plain) = secrets.pop().and_then(|secret| roots::open_box(&secret, wire::context::TREE, boxed)) else { return Ok(None) };
    let Ok(tree) = psio::from_pssz::<wire::Tree>(&plain) else { return Ok(None) };
    if wire::tree_fault(&tree).is_some() {
        return Ok(None);
    }
    Ok(Some(tree.files.into_iter().map(|f| HostFile { path: f.path, size: f.size, cid: f.cid, sealed_key: f.sealed_key, parts: f.parts, time_ms: f.time_ms }).collect()))
}

pub async fn permit_body(cids: Vec<Vec<u8>>, read: u8, readers: Vec<String>) -> Result<Vec<u8>> {
    user()?;
    if cids.len() > wire::LIST_PAGE {
        return Err(Error::new("at most 1,000 files at a time"));
    }
    if cids.iter().any(|cid| wire::cid_parts(cid).is_none()) {
        return Err(Error::new("not a content id"));
    }
    if !wire::read::known(read) {
        return Err(Error::new("who may read is 1 (anyone), 2 (anyone signed in) or 3 (a list)"));
    }
    if readers.len() > wire::read::MAX_READERS || (read != wire::read::LIST && !readers.is_empty()) {
        return Err(Error::new("a list is at most 64 accounts, and only the list level has one"));
    }
    if readers.iter().any(|reader| roots::number_of(reader).is_none()) {
        return Err(Error::new("not an account"));
    }
    Ok(psio::to_pssz(&wire::Permit { cids, read, readers }))
}

pub async fn host_statement(domain: String, body: Vec<u8>) -> Result<Statement> {
    let user = user()?;
    let at = verified(&user, &domain)?;
    let no = |why: &str| Statement { state: state::NOT_VERIFIED.into(), why: why.into(), ..Default::default() };
    let Ok(signed) = psio::from_pssz::<wire::SignedStatement>(&body) else { return Ok(no("the host's answer is not a statement")) };
    if let Err(why) = wire::check_statement(&signed, &at.host, &domain, &user, &host::service(), &at.key) {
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
        grace: s.grace.unwrap_or(0),
        balance: s.balance,
        unlimited: s.unlimited == Some(true),
        owed: s.owed.unwrap_or(0),
        digest,
    })
}

/// The handler of an app's `<app>.hosts` interface: `$gate` (a
/// `fn() -> Result<()>`) is asked before every method.
#[macro_export]
macro_rules! hosts_handler {
    ($vis:vis $Name:ident, $Handler:path, $gate:expr) => {
        $vis struct $Name;
        impl $Handler for $Name {
            async fn host_hello(&self, domain: String) -> $crate::Result<$crate::api::Hello> {
                ($gate)()?;
                $crate::host_hello(domain).await
            }
            async fn host_listed(&self, domain: String) -> $crate::Result<Vec<String>> {
                ($gate)()?;
                $crate::host_listed(domain).await
            }
            async fn host_open(&self, domain: String, answer: Vec<u8>) -> $crate::Result<$crate::api::Opening> {
                ($gate)()?;
                $crate::host_open(domain, answer).await
            }
            async fn host_root(&self, domain: String, last: Vec<u8>, root: Vec<u8>, bytes: u64, files: u32) -> $crate::Result<Vec<u8>> {
                ($gate)()?;
                $crate::host_root(domain, last, root, bytes, files).await
            }
            async fn host_seen(&self, domain: String, sent: Vec<u8>, ack: Vec<u8>) -> $crate::Result<$crate::api::Seen> {
                ($gate)()?;
                $crate::host_seen(domain, sent, ack).await
            }
            async fn seal_keys(&self, count: u32) -> $crate::Result<Option<Vec<$crate::api::FileKey>>> {
                ($gate)()?;
                $crate::seal_keys(count).await
            }
            async fn open_keys(&self, sealed: Vec<Vec<u8>>) -> $crate::Result<Vec<Vec<u8>>> {
                ($gate)()?;
                $crate::open_keys(sealed).await
            }
            async fn tree_seal(&self, files: Vec<$crate::api::HostFile>) -> $crate::Result<Option<Vec<u8>>> {
                ($gate)()?;
                $crate::tree_seal(files).await
            }
            async fn tree_open(&self, block: Vec<u8>) -> $crate::Result<Option<Vec<$crate::api::HostFile>>> {
                ($gate)()?;
                $crate::tree_open(block).await
            }
            async fn permit_body(&self, cids: Vec<Vec<u8>>, read: u8, readers: Vec<String>) -> $crate::Result<Vec<u8>> {
                ($gate)()?;
                $crate::permit_body(cids, read, readers).await
            }
            async fn host_statement(&self, domain: String, body: Vec<u8>) -> $crate::Result<$crate::api::Statement> {
                ($gate)()?;
                $crate::host_statement(domain, body).await
            }
        }
    };
}
