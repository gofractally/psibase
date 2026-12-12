//! What sits behind the loopback listener in light mode: every request of
//! the window (or of a tool) comes here.
//!
//! * A `GET` or `HEAD` that the app's verified folder answers is answered
//!   from it ([`crate::site`]): no provider has a part in the reply.
//! * Anything else is passed to the first provider as it came, and the
//!   answer passed back with `Psibase-Light: unverified`. An answer that
//!   is code (a page, a script, a stylesheet, a wasm module) is refused:
//!   this program did not check it. `--show-unverified` lets it through,
//!   for the apps and the parts the chain gives nothing to check by
//!   (`../LIGHT.md`, M1).
//! * A transaction (`POST /push_transaction`) also goes to every other
//!   provider.
//! * What fails a check is never sent: the reply is a page of this
//!   program's that says what failed.

use crate::chain::{self, Final, Held};
use crate::content::Content;
use crate::provider::{EventAnswer, Provider};
use crate::site::{self, Body};
use crate::store::Store;
use crate::Refused;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const MARK: &str = "Psibase-Light";

#[derive(Debug, Clone)]
pub struct Config {
    /// `<data>/light`.
    pub directory: PathBuf,
    /// The names this program shows the network under: apps are at
    /// `<app>.<name>`. (The window's, and the local one for tools.)
    pub names: Vec<String>,
    /// Let code through that nothing on the chain says how to check.
    pub show_unverified: bool,
}

/// The trust anchor, as kept: written once.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct AnchorFile {
    chain: String,
    /// The verify services the producers' keys named when this program
    /// first followed the network, each with the hash of its code.
    verifiers: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct ChainFile {
    consensus: String,
    changes: u32,
    crash_tolerant: bool,
    proven: Option<(u32, String)>,
    /// On a crash-tolerant chain: the highest block a leader's word was
    /// taken at, and its term (`chain::leader_final_block`, "the term").
    /// Kept, so that a start does not forget it.
    #[serde(default)]
    leader: Option<(u32, u32)>,
}

/// An app's site, as proven.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SiteRoot {
    /// The folder's hash, hex.
    pub folder: String,
    /// The block whose event says so, proven final.
    pub block: u32,
    pub block_id: String,
    /// When it was proven here, seconds since 1970.
    pub proven_at: u64,
}

impl SiteRoot {
    pub fn digest(&self) -> Option<[u8; 32]> {
        crate::unhex32(&self.folder)
    }
}

struct State {
    held: Held,
    leader: Option<(u32, u32)>,
    proven: Option<(Final, u64)>,
    /// `None`: a provider said the account has no site in its files.
    sites: HashMap<String, Option<SiteRoot>>,
}

#[derive(Debug, Default)]
pub struct Counters {
    pub verified: AtomicU64,
    pub passed: AtomicU64,
    pub refused: AtomicU64,
}

pub struct Light {
    pub config: Config,
    pub chain: [u8; 32],
    providers: Vec<Provider>,
    content: Content,
    state: Mutex<State>,
    pub counters: Counters,
    /// Whose pages or code were let through in this run on a provider's
    /// word (`--show-unverified`): the accounts, `common-api` for the
    /// shared library under `/common/` of any host.
    let_through: Mutex<std::collections::BTreeSet<String>>,
}

/// What a window's title or a status line says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// The newest block proven final, and how many seconds ago it was proven.
    pub proven: Option<(u32, u64)>,
    pub changes: u32,
    pub crash_tolerant: bool,
    pub sites: usize,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let temporary = path.with_extension(format!("tmp{}", std::process::id()));
    let text = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(&temporary, text).and_then(|_| std::fs::rename(&temporary, path)).map_err(|e| format!("{}: {e}", path.display()))
}

/// [`account_of`], under any of the names.
pub fn account_under(host: &str, names: &[String]) -> Result<Option<String>, ()> {
    names.iter().find_map(|name| account_of(host, name).ok()).ok_or(())
}

/// An account's name, from the first label of a host under the network.
/// `Ok(None)`: the network's own name.
pub fn account_of(host: &str, network: &str) -> Result<Option<String>, ()> {
    let host = host.to_ascii_lowercase();
    let name = match host.rfind(':').filter(|at| !host[*at..].contains(']')) {
        Some(at) => &host[..at],
        None => &host[..],
    };
    let network = network.to_ascii_lowercase();
    if name == network {
        return Ok(None);
    }
    let label = name.strip_suffix(&network).and_then(|rest| rest.strip_suffix('.')).ok_or(())?;
    if label.is_empty() || label.contains('.') || chain::account_key(label).is_err() {
        return Err(());
    }
    Ok(Some(label.to_string()))
}

/// Whether a content type is of something a browser runs or renders as a
/// document of the origin.
pub fn is_code(content_type: &str) -> bool {
    let kind = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    matches!(
        kind.as_str(),
        "text/html" | "application/xhtml+xml" | "text/javascript" | "application/javascript" | "application/x-javascript" | "text/ecmascript" | "application/ecmascript" | "application/wasm" | "text/css" | "image/svg+xml" | "text/xml" | "application/xml" | "text/xsl"
    )
}

impl Light {
    /// Opens `<data>/light`, takes or reads the trust anchor, and follows
    /// the producers from it with the first provider whose account holds.
    /// With no provider reachable and a chain already followed, starts
    /// from what is kept (verified apps open; nothing else does).
    pub fn start(config: Config, providers: Vec<Provider>, chain: Option<[u8; 32]>, sources: Vec<Box<dyn crate::content::Source>>) -> Result<Arc<Light>, String> {
        let directory = config.directory.clone();
        std::fs::create_dir_all(directory.join("sites")).map_err(|e| format!("{}: {e}", directory.display()))?;
        let anchor: Option<AnchorFile> = read_json(&directory.join("anchor.json"));
        let chain = match (&anchor, chain) {
            (Some(anchor), given) => {
                let kept = crate::unhex32(&anchor.chain).ok_or("anchor.json does not hold a chain id")?;
                if given.is_some_and(|given| given != kept) {
                    return Err(format!("this data directory follows the network {}; another network needs another --data", anchor.chain));
                }
                kept
            }
            (None, Some(given)) => given,
            (None, None) => {
                let told = providers.iter().find_map(|provider| provider.identity().ok()).map(|identity| format!(" The provider says its network is {} (its word: compare it with a source you trust).", crate::hex(&identity.chain))).unwrap_or_default();
                return Err(format!("the first run in light mode needs the network's chain id: --chain <64 hex digits>.{told}"));
            }
        };
        let mut followed: Option<(Held, Vec<chain::Verifier>)> = None;
        let mut why = "no provider was named (--peer http://…)".to_string();
        for provider in &providers {
            match provider.descent().map_err(Refused).and_then(|proven| chain::descent(&chain, &proven.claim, &proven.proof)) {
                Ok(found) => {
                    followed = Some(found);
                    break;
                }
                Err(refused) => why = format!("{}: {refused}", provider.address),
            }
        }
        let kept: Option<ChainFile> = read_json(&directory.join("chain.json"));
        let kept_held = kept.as_ref().and_then(|kept| Some(Held { consensus: crate::unhex32(&kept.consensus)?, changes: kept.changes, crash_tolerant: kept.crash_tolerant }));
        let held = match (followed, kept_held) {
            (Some((held, verifiers)), kept_held) => {
                let verifiers: Vec<(String, String)> = verifiers.iter().map(|v| (v.service.clone(), crate::hex(&v.code_hash))).collect();
                match &anchor {
                    None => write_json(&directory.join("anchor.json"), &AnchorFile { chain: crate::hex(&chain), verifiers })?,
                    Some(anchor) if anchor.verifiers != verifiers => {
                        return Err("the network's producers sign with other verify services, or other code of them, than when this program first followed it. Nothing is taken from it.".to_string())
                    }
                    Some(_) => {}
                }
                // (A provider that is behind names fewer changes than were followed here.)
                match kept_held {
                    Some(kept) if kept.changes > held.changes => kept,
                    _ => held,
                }
            }
            (None, Some(kept)) if anchor.is_some() => {
                eprintln!("psibrowser: light: no provider gave the network's producers ({why}); starting from what is kept");
                kept
            }
            (None, _) => return Err(format!("the network could not be followed from its chain id: {why}")),
        };
        let leader = kept.as_ref().and_then(|kept| kept.leader);
        let proven = kept.and_then(|kept| kept.proven).and_then(|(number, id)| Some((Final { number, id: crate::unhex32(&id)?, event_root: [0; 32] }, 0)));
        let store = Store::open(&directory.join("blocks")).map_err(|e| e.to_string())?;
        let mut all: Vec<Box<dyn crate::content::Source>> = sources;
        all.extend(providers.iter().cloned().map(|provider| Box::new(provider) as Box<dyn crate::content::Source>));
        let light = Arc::new(Light { config, chain, providers, content: Content::new(store, all), state: Mutex::new(State { held, leader, proven, sites: HashMap::new() }), counters: Counters::default(), let_through: Mutex::default() });
        light.save_chain();
        Ok(light)
    }

    fn save_chain(&self) {
        let state = self.state.lock().unwrap();
        let file = ChainFile {
            consensus: crate::hex(&state.held.consensus),
            changes: state.held.changes,
            crash_tolerant: state.held.crash_tolerant,
            proven: state.proven.as_ref().map(|(block, _)| (block.number, crate::hex(&block.id))),
            leader: state.leader,
        };
        drop(state);
        if let Err(why) = write_json(&self.config.directory.join("chain.json"), &file) {
            eprintln!("psibrowser: light: {why}");
        }
    }

    pub fn status(&self) -> Status {
        let state = self.state.lock().unwrap();
        Status {
            proven: state.proven.as_ref().filter(|(_, at)| *at > 0).map(|(block, at)| (block.number, now().saturating_sub(*at))),
            changes: state.held.changes,
            crash_tolerant: state.held.crash_tolerant,
            sites: state.sites.values().filter(|site| site.is_some()).count(),
        }
    }

    /// Whose pages or code this run has let through unverified, in order
    /// of name. Empty without `--show-unverified`: such code is refused.
    pub fn on_the_providers_word(&self) -> Vec<String> {
        self.let_through.lock().unwrap().iter().cloned().collect()
    }

    /// Whether the app at `host` is shown from a folder this program verified.
    pub fn verified_host(&self, host: &str) -> bool {
        match account_under(host, &self.config.names) {
            Ok(Some(account)) => self.state.lock().unwrap().sites.get(&account).is_some_and(|site| site.is_some()),
            _ => false,
        }
    }

    fn held(&self) -> Held {
        self.state.lock().unwrap().held.clone()
    }

    /// Notes a block proven final in this run, if it is the newest.
    fn proved(&self, block: &Final) {
        let mut state = self.state.lock().unwrap();
        if state.proven.as_ref().map_or(true, |(have, at)| *at == 0 || have.number < block.number) {
            state.proven = Some((block.clone(), now()));
        }
    }

    /// THAT A BLOCK IS FINAL, by what the provider can give for it: the
    /// producers' commits (`given`, a BFT chain's), else a leader's signed
    /// word (a crash-tolerant chain's, asked for here). Which of the two
    /// a proof may be is settled by the consensus bytes each check reads,
    /// not by which the provider chose to send.
    fn final_by(&self, provider: &Provider, held: &Held, block: u32, given: Result<crate::provider::Proven, String>) -> Result<(Final, Held), Refused> {
        match given {
            Ok(proven) => chain::final_block(&self.chain, held, &proven.claim, &proven.proof),
            Err(why) => {
                let proven = provider.leader(block, held.changes).map_err(|leader| Refused(format!("The provider {} cannot prove that block {block} is final: {why}; {leader}", provider.address)))?;
                let seen = self.state.lock().unwrap().leader;
                let (block, after, leader) = chain::leader_final_block(&self.chain, held, seen, &proven.claim, &proven.proof)?;
                let mut state = self.state.lock().unwrap();
                if state.leader.map_or(true, |(seen, _)| leader.0 > seen) {
                    state.leader = Some(leader);
                }
                Ok((block, after))
            }
        }
    }

    /// Takes a consensus a proof led to, if it is further than the one held.
    fn follow_to(&self, after: Held) {
        let mut state = self.state.lock().unwrap();
        if after.changes > state.held.changes {
            state.held = after;
        }
    }

    /// One provider's answer about an account's site, checked. `Ok(None)`:
    /// it says the account has none (its word), or the newest event
    /// proves that the site was removed.
    fn site_from(&self, provider: &Provider, account: &str, have: Option<&SiteRoot>) -> Result<Option<SiteRoot>, Refused> {
        let key = chain::account_key(account)?;
        let held = self.held();
        let blocks: Vec<u32> = have.map(|have| have.block).into_iter().collect();
        match provider.event("ipfs", &key, held.changes, &blocks).map_err(|why| Refused(format!("{}: {why}", provider.address)))? {
            EventAnswer::None(_) => Ok(None),
            EventAnswer::Found { block, .. } if have.is_some_and(|have| have.block == block) => Ok(have.cloned()),
            EventAnswer::Found { block, .. } if have.is_some_and(|have| have.block > block) => {
                Err(Refused(format!("The provider {} offered an older version of {account} (of block {block}) than the one held. It was not used.", provider.address)))
            }
            EventAnswer::Found { block, value, events, block_final } => {
                let (block_final, after) = self.final_by(provider, &held, block, block_final)?;
                if block_final.number != block {
                    return Err("the block proven final is not the event's".into());
                }
                chain::event(&self.chain, &block_final, &events.claim, &events.proof, "ipfs", &key, &value)?;
                let folder = chain::site_set(&value, account)?;
                self.follow_to(after);
                self.proved(&block_final);
                if folder == [0u8; 32] {
                    return Ok(None);
                }
                Ok(Some(SiteRoot { folder: crate::hex(&folder), block, block_id: crate::hex(&block_final.id), proven_at: now() }))
            }
        }
    }

    /// Asks the providers in order; the first answer that holds is taken.
    fn site_from_providers(&self, account: &str, have: Option<&SiteRoot>) -> Result<Option<SiteRoot>, Refused> {
        let mut last = Refused("no provider to ask".to_string());
        for provider in &self.providers {
            match self.site_from(provider, account, have) {
                Ok(found) => return Ok(found),
                Err(refused) => last = refused,
            }
        }
        Err(last)
    }

    fn site_file(&self, account: &str) -> PathBuf {
        self.config.directory.join("sites").join(format!("{account}.json"))
    }

    fn keep_site(&self, account: &str, site: &Option<SiteRoot>) {
        self.state.lock().unwrap().sites.insert(account.to_string(), site.clone());
        match site {
            Some(root) => {
                if let Err(why) = write_json(&self.site_file(account), root) {
                    eprintln!("psibrowser: light: {why}");
                }
            }
            None => {
                let _ = std::fs::remove_file(self.site_file(account));
            }
        }
        self.save_chain();
    }

    /// The app's site: the one held (no network), else asked for and
    /// proven. `Ok(None)`: the account has no site in its files, by a
    /// provider's word.
    pub fn site(&self, account: &str) -> Result<Option<SiteRoot>, Refused> {
        if let Some(known) = self.state.lock().unwrap().sites.get(account) {
            return Ok(known.clone());
        }
        if let Some(kept) = read_json::<SiteRoot>(&self.site_file(account)).filter(|kept| kept.digest().is_some()) {
            self.state.lock().unwrap().sites.insert(account.to_string(), Some(kept.clone()));
            return Ok(Some(kept));
        }
        let found = self.site_from_providers(account, None)?;
        self.keep_site(account, &found);
        Ok(found)
    }

    /// One turn of the follower: the newest checkpoint, proven; and for
    /// each app opened in this run, a newer version of its site if there
    /// is one that proves. What does not prove changes nothing.
    pub fn turn(&self) {
        for provider in &self.providers {
            let Ok(identity) = provider.identity() else { continue };
            if identity.chain != self.chain || identity.range == 0 {
                continue;
            }
            let have = self.state.lock().unwrap().proven.as_ref().filter(|(_, at)| *at > 0).map_or(0, |(block, _)| block.number);
            let held = self.held();
            if held.crash_tolerant {
                // A crash-tolerant chain: any block the provider says is
                // irreversible can be asked for, and is its leader's word.
                if identity.irreversible > have {
                    match self.final_by(provider, &held, identity.irreversible, Err("it is a crash-tolerant chain".to_string())) {
                        Ok((block, after)) => {
                            self.follow_to(after);
                            self.proved(&block);
                            self.save_chain();
                        }
                        Err(refused) => eprintln!("psibrowser: light: block {} from {}: {refused}", identity.irreversible, provider.address),
                    }
                }
                break;
            }
            let number = identity.irreversible / identity.range * identity.range;
            if number == 0 || number <= have {
                break;
            }
            // A checkpoint block carries a range root only if a block of
            // its range had an event (`packages/user/Merkle/core/src/range.rs`):
            // on a quiet network there is none to prove, and that is not
            // a fault of the provider's.
            let Ok(proven) = provider.checkpoint(number, held.changes) else { break };
            match chain::checkpoint(&self.chain, &held, &proven.claim, &proven.proof) {
                Ok((block, after)) => {
                    self.follow_to(after);
                    self.proved(&block);
                    self.save_chain();
                    break;
                }
                Err(refused) => eprintln!("psibrowser: light: checkpoint {number} from {}: {refused}", provider.address),
            }
        }
        let sites: Vec<(String, Option<SiteRoot>)> = self.state.lock().unwrap().sites.iter().map(|(account, site)| (account.clone(), site.clone())).collect();
        for (account, have) in sites {
            match self.site_from_providers(&account, have.as_ref()) {
                // (A provider's "there is none" does not take away a site that was proven.)
                Ok(None) if have.is_some() => {}
                Ok(found) if found != have => self.keep_site(&account, &found),
                Ok(_) => {}
                Err(refused) => eprintln!("psibrowser: light: {account}: {refused}"),
            }
        }
    }

    /// Runs the follower on a thread of its own: a turn now, and every
    /// `every` after.
    pub fn follow(self: &Arc<Self>, every: Duration) {
        let light = self.clone();
        let _ = std::thread::Builder::new().name("psibrowser-light-follower".to_string()).spawn(move || loop {
            light.turn();
            std::thread::sleep(every);
        });
    }
}

// ---- the listener ----

/// A connection of the listener: a socket, or TLS over one.
pub trait Conn: Read + Write {
    fn set_read_timeout(&mut self, limit: Option<Duration>);
}

impl Conn for TcpStream {
    fn set_read_timeout(&mut self, limit: Option<Duration>) {
        let _ = TcpStream::set_read_timeout(self, limit);
    }
}

impl Conn for rustls::StreamOwned<rustls::ServerConnection, TcpStream> {
    fn set_read_timeout(&mut self, limit: Option<Duration>) {
        let _ = self.sock.set_read_timeout(limit);
    }
}

/// A request's head.
#[derive(Debug, Clone, Default)]
pub struct Head {
    pub method: String,
    pub target: String,
    pub version: String,
    pub headers: Vec<(String, String)>,
}

impl Head {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    pub fn parse(text: &str) -> Option<Head> {
        let (first, headers) = crate::provider::parse_head(text)?;
        let mut words = first.split(' ');
        let (method, target, version) = (words.next()?, words.next()?, words.next()?);
        if !target.starts_with('/') || words.next().is_some() {
            return None;
        }
        Some(Head { method: method.to_string(), target: target.to_string(), version: version.to_string(), headers })
    }
}

const MAX_HEAD: usize = 64 * 1024;
/// The most of a request's body that is passed on.
const MAX_BODY: usize = 64 * 1024 * 1024;

/// Reads to the empty line. `None`: the connection ended, or what came is
/// no head.
fn read_head(stream: &mut dyn Read) -> Option<String> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > MAX_HEAD || stream.read(&mut byte).ok()? == 0 {
            return None;
        }
        head.push(byte[0]);
    }
    head.truncate(head.len() - 4);
    String::from_utf8(head).ok()
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        302 => "Found",
        304 => "Not Modified",
        404 => "Not Found",
        406 => "Not Acceptable",
        411 => "Length Required",
        413 => "Content Too Large",
        421 => "Misdirected Request",
        502 => "Bad Gateway",
        _ => "",
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The page of this program's that stands where something was refused.
pub fn refusal_page(what: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta name=\"color-scheme\" content=\"light dark\"><title>Not shown</title><style>body{{font:17px/1.45 -apple-system,system-ui,sans-serif;margin:0;padding:48px 24px;display:flex;justify-content:center}}main{{max-width:34em}}h1{{font-size:22px;margin:0 0 12px}}p{{margin:0 0 12px}}small{{font-size:13px;opacity:.7}}</style></head><body><main><h1>This was not shown</h1><p>{}</p><p><small>psibrowser, light mode: what cannot be checked against the network is not shown.</small></p></main></body></html>",
        escape(what)
    )
}

impl Light {
    fn refuse(&self, client: &mut dyn Conn, head: &Head, status: u16, what: &str) {
        self.counters.refused.fetch_add(1, Ordering::Relaxed);
        eprintln!("psibrowser: light: refused {} {}: {what}", head.header("host").unwrap_or(""), head.target);
        let page = head.header("accept").is_some_and(|accept| accept.contains("text/html"));
        let (content_type, body) = if page { ("text/html; charset=utf-8", refusal_page(what)) } else { ("text/plain; charset=utf-8", format!("{what}\n")) };
        let body = if head.method == "HEAD" { String::new() } else { body };
        let _ = client.write_all(
            format!(
                "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{MARK}: refused\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nConnection: close\r\n\r\n{body}",
                reason(status),
                body.len()
            )
            .as_bytes(),
        );
    }

    /// Sends a reply made from a verified folder. Whether the connection
    /// can take another request.
    fn send_verified(&self, client: &mut dyn Conn, reply: &site::Reply, close: bool) -> bool {
        let mut head = format!("HTTP/1.1 {} {}\r\n", reply.status, reason(reply.status));
        if !reply.content_type.is_empty() {
            head.push_str(&format!("Content-Type: {}\r\n", reply.content_type));
        }
        for (name, value) in &reply.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str(&format!("Content-Length: {}\r\n{MARK}: verified\r\n{}\r\n", reply.length, if close { "Connection: close\r\n" } else { "" }));
        if client.write_all(head.as_bytes()).is_err() {
            return false;
        }
        self.counters.verified.fetch_add(1, Ordering::Relaxed);
        match &reply.body {
            Body::None => true,
            Body::Bytes(bytes) => client.write_all(bytes).is_ok(),
            Body::Chunks(chunks) => {
                for (digest, _) in chunks {
                    // A chunk that does not check ends the reply short of
                    // its length: the page has a failed load, and no byte
                    // of it.
                    match self.content.chunk(digest) {
                        Ok(bytes) if client.write_all(&bytes).is_ok() => {}
                        _ => return false,
                    }
                }
                true
            }
        }
    }

    /// Serves one connection until it ends.
    pub fn serve(self: &Arc<Self>, client: &mut dyn Conn) {
        loop {
            client.set_read_timeout(Some(Duration::from_secs(60)));
            let Some(head) = read_head(client).and_then(|text| Head::parse(&text)) else { return };
            let Some(host) = head.header("host").map(str::to_string) else { return };
            let Ok(account) = account_under(&host, &self.config.names) else {
                return self.refuse(client, &head, 421, &format!("{host} is not an address of this network."));
            };
            // What the app's folder has at the path, if it is a verified one.
            let mut fallback = None;
            if let (true, Some(account)) = (head.method == "GET" || head.method == "HEAD", &account) {
                let root = match self.site(account) {
                    Ok(root) => root,
                    Err(refused) => return self.refuse(client, &head, 502, &format!("The site of {account} could not be checked against the network. {refused}")),
                };
                if let Some(folder) = root.as_ref().and_then(SiteRoot::digest) {
                    let request = site::Request { method: &head.method, target: &head.target, host: &host, if_none_match: head.header("if-none-match"), accept_encoding: head.header("accept-encoding").unwrap_or("") };
                    match site::answer(&self.content, &folder, &request) {
                        Ok(Some(reply)) if reply.exact => {
                            if !self.send_verified(client, &reply, false) {
                                return;
                            }
                            continue;
                        }
                        // The folder has nothing at the path. The app's
                        // server may (a query); it is asked, and this is
                        // what is sent where it has only a page to offer.
                        Ok(other) => fallback = other,
                        Err(refused) => return self.refuse(client, &head, 502, &format!("{} of {account}: {refused}", head.target)),
                    }
                }
            }
            return self.pass(client, head, account, fallback);
        }
    }

    /// Passes a request to a provider and its answer back. Ends the
    /// connection.
    fn pass(self: &Arc<Self>, client: &mut dyn Conn, head: Head, account: Option<String>, fallback: Option<site::Reply>) {
        if head.header("transfer-encoding").is_some() {
            return self.refuse(client, &head, 411, "A request whose length is not said is not passed on.");
        }
        let length = head.header("content-length").and_then(|value| value.parse::<usize>().ok()).unwrap_or(0);
        if length > MAX_BODY {
            return self.refuse(client, &head, 413, "A request this large is not passed on.");
        }
        let mut body = vec![0u8; length];
        if client.read_exact(&mut body).is_err() {
            return;
        }
        let upgrade = head.header("upgrade").is_some();
        // The request as the provider is to get it: under the provider's
        // own name for the network (the window may show it under another).
        let request_for = |provider: &Provider| {
            let mut request = format!("{} {} {}\r\n", head.method, head.target, head.version);
            for (name, value) in &head.headers {
                let lower = name.to_ascii_lowercase();
                if lower == "keep-alive" || lower.starts_with("proxy-") || (lower == "connection" && !upgrade) {
                    continue;
                }
                if lower == "host" {
                    match &account {
                        Some(account) => request.push_str(&format!("Host: {account}.{}\r\n", provider.network)),
                        None => request.push_str(&format!("Host: {}\r\n", provider.network)),
                    }
                    continue;
                }
                request.push_str(&format!("{name}: {value}\r\n"));
            }
            if !upgrade {
                request.push_str("Connection: close\r\n");
            }
            request.push_str("\r\n");
            let mut request = request.into_bytes();
            request.extend_from_slice(&body);
            request
        };

        let mut provider = None;
        let mut asked_as = String::new();
        for candidate in &self.providers {
            if let Ok(mut stream) = candidate.connect() {
                if stream.write_all(&request_for(candidate)).is_ok() {
                    provider = Some(stream);
                    asked_as = candidate.network.clone();
                    break;
                }
            }
        }
        let Some(mut provider) = provider else {
            if let Some(reply) = &fallback {
                self.send_verified(client, reply, true);
                return;
            }
            return self.refuse(client, &head, 502, "No provider of the network could be reached. Apps whose files are kept on this machine still open; what they ask of the network does not arrive.");
        };
        // A transaction carries its own signatures: every other provider
        // is given it too, and none can change it.
        if head.method == "POST" && head.target.split('?').next() == Some("/push_transaction") {
            for other in self.providers.iter().skip(1).cloned() {
                let request = request_for(&other);
                let _ = std::thread::Builder::new().name("psibrowser-light-forward".to_string()).spawn(move || {
                    if let Ok(mut stream) = other.connect() {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
                        if stream.write_all(&request).is_ok() {
                            let _ = std::io::copy(&mut stream.take(65536), &mut std::io::sink());
                        }
                    }
                });
            }
        }
        let _ = provider.set_read_timeout(Some(Duration::from_secs(120)));
        let Some((first, headers)) = read_head(&mut provider).and_then(|text| crate::provider::parse_head(&text)) else {
            return self.refuse(client, &head, 502, "The provider did not answer.");
        };
        let status: u16 = first.split(' ').nth(1).and_then(|code| code.parse().ok()).unwrap_or(0);
        let content_type = headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("content-type")).map_or("", |(_, value)| value.as_str());
        // Where the app's server has only a page or code to offer (or
        // nothing), the verified folder's own answer for the path is the
        // one sent: its page for such a path, or its not-found.
        if let Some(reply) = fallback.as_ref().filter(|_| is_code(content_type) || status == 404) {
            self.send_verified(client, reply, true);
            return;
        }
        if is_code(content_type) && !self.config.show_unverified {
            let what = match &account {
                Some(account) if !self.verified_host(head.header("host").unwrap_or("")) => format!(
                    "The network publishes nothing this program could check the pages of {account} against: it keeps them in the old store (sites), not in its files. Start with --show-unverified to see such apps as a browser would, on the provider's word."
                ),
                _ => format!("The provider answered {} with a page or code ({content_type}) that is not a file of the app's published folder, so it cannot be checked.", head.target),
            };
            return self.refuse(client, &head, 502, &what);
        }
        self.counters.passed.fetch_add(1, Ordering::Relaxed);
        if is_code(content_type) {
            // (Only with --show-unverified.) Whose it is, for the title.
            let whose = if head.target.starts_with(site::COMMON_PREFIX) { "common-api".to_string() } else { account.clone().unwrap_or_else(|| "the network's own address".to_string()) };
            self.let_through.lock().unwrap().insert(whose);
        }
        let switching = status == 101;
        let shown_as = {
            let host = head.header("host").unwrap_or("");
            match &account {
                Some(account) => host.strip_prefix(&format!("{account}.")).unwrap_or(host).to_string(),
                None => host.to_string(),
            }
        };
        let mut answer = format!("{first}\r\n");
        for (name, value) in &headers {
            let lower = name.to_ascii_lowercase();
            if lower == "keep-alive" || (lower == "connection" && !switching) || lower == MARK.to_ascii_lowercase() {
                continue;
            }
            // A policy names the network as the provider was asked for it
            // (its `{{root}}`); the window has it under this program's
            // name, and a frame of one app in another is allowed by that
            // name or not at all. Only the name is changed, and only here:
            // the reply is the provider's word either way.
            if lower == "content-security-policy" && !asked_as.is_empty() && asked_as != shown_as {
                answer.push_str(&format!("{name}: {}\r\n", value.replace(&asked_as, &shown_as)));
                continue;
            }
            answer.push_str(&format!("{name}: {value}\r\n"));
        }
        answer.push_str(&format!("{MARK}: unverified\r\n"));
        if !switching {
            answer.push_str("X-Content-Type-Options: nosniff\r\nConnection: close\r\n");
        }
        answer.push_str("\r\n");
        if client.write_all(answer.as_bytes()).is_err() {
            return;
        }
        if switching {
            return pump(client, provider);
        }
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            match provider.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(n) => {
                    if client.write_all(&buffer[..n]).is_err() {
                        return;
                    }
                }
            }
        }
    }
}

fn waiting(error: &std::io::Error) -> bool {
    matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted)
}

/// Passes bytes both ways until either side is done (a socket that was
/// switched to another protocol). One thread: a TLS connection cannot be
/// read on one and written on another.
fn pump(client: &mut dyn Conn, mut provider: TcpStream) {
    let short = Some(Duration::from_millis(15));
    client.set_read_timeout(short);
    let _ = provider.set_read_timeout(short);
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        match client.read(&mut buffer) {
            Ok(0) => return,
            Ok(n) => {
                if provider.write_all(&buffer[..n]).is_err() {
                    return;
                }
            }
            Err(error) if waiting(&error) => {}
            Err(_) => return,
        }
        match provider.read(&mut buffer) {
            Ok(0) => return,
            Ok(n) => {
                if client.write_all(&buffer[..n]).is_err() {
                    return;
                }
            }
            Err(error) if waiting(&error) => {}
            Err(_) => return,
        }
    }
}

/// The TLS of the window's listener: the certificate and key of the data
/// directory (`tls.rs` of psibrowser makes them), as PEM files.
pub fn tls_config(certificate: &Path, key: &Path) -> Result<Arc<rustls::ServerConfig>, String> {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    let certificates: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(certificate).map_err(|e| format!("{}: {e}", certificate.display()))?.collect::<Result<_, _>>().map_err(|e| format!("{}: {e}", certificate.display()))?;
    let key = PrivateKeyDer::from_pem_file(key).map_err(|e| format!("{}: {e}", key.display()))?;
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(certificates, key)
        .map_err(|e| e.to_string())?;
    Ok(Arc::new(config))
}

/// Serves `listener`: each connection on a thread of its own, over TLS if
/// `tls` is given.
pub fn listen(light: Arc<Light>, listener: TcpListener, tls: Option<Arc<rustls::ServerConfig>>) -> std::io::Result<()> {
    std::thread::Builder::new().name("psibrowser-light-listener".to_string()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let (light, tls) = (light.clone(), tls.clone());
            let _ = std::thread::Builder::new().name("psibrowser-light-connection".to_string()).spawn(move || {
                let _ = stream.set_nodelay(true);
                match tls {
                    None => {
                        let mut stream = stream;
                        light.serve(&mut stream)
                    }
                    Some(config) => {
                        let Ok(connection) = rustls::ServerConnection::new(config) else { return };
                        let mut stream = rustls::StreamOwned::new(connection, stream);
                        light.serve(&mut stream)
                    }
                }
            });
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_address_a_host_is() {
        let of = |host: &str| account_of(host, "psinet.example");
        assert_eq!(of("forum.psinet.example"), Ok(Some("forum".to_string())));
        assert_eq!(of("Forum.PSINET.example:8443"), Ok(Some("forum".to_string())));
        assert_eq!(of("psinet.example"), Ok(None));
        assert_eq!(of("psinet.example:443"), Ok(None));
        for other in ["evilpsinet.example", "forum.psinet.example.evil.com", "a.b.psinet.example", ".psinet.example", "example.com", "x_y.psinet.example"] {
            assert_eq!(of(other), Err(()), "{other}");
        }
    }

    #[test]
    fn what_is_code() {
        for yes in ["text/html", "text/html; charset=utf-8", "Application/JavaScript", "application/wasm", "text/css", "image/svg+xml"] {
            assert!(is_code(yes), "{yes}");
        }
        for no in ["application/json", "application/octet-stream", "image/png", "text/plain", ""] {
            assert!(!is_code(no), "{no}");
        }
    }

    #[test]
    fn a_request_head() {
        let head = Head::parse("GET /a?b HTTP/1.1\r\nHost: forum.psinet.example\r\nAccept-Encoding: br").unwrap();
        assert_eq!((head.method.as_str(), head.target.as_str()), ("GET", "/a?b"));
        assert_eq!(head.header("host"), Some("forum.psinet.example"));
        assert!(Head::parse("GET http://elsewhere/ HTTP/1.1\r\nHost: x").is_none(), "a target is a path");
        assert!(Head::parse("GET").is_none());
    }

    #[test]
    fn the_refusal_page_shows_no_markup_of_its_cause() {
        assert!(refusal_page("<script>x</script>").contains("&lt;script&gt;"));
    }
}
