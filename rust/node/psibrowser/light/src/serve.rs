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

use crate::chain::{self, Era, Final, Line};
use crate::content::Content;
use crate::provider::{EventAnswer, Provider};
use crate::site::{self, Body};
use crate::store::Store;
use crate::Refused;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
    /// THE LINE OF CONSENSUS FOLLOWED (`chain::Line`): for each, its hash,
    /// whether it is crash-tolerant, and the first block of its time. Kept
    /// whole, so that a start with no provider can still check a block
    /// under the consensus of the block's own time.
    line: Vec<(String, bool, u32)>,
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
    line: Line,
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
    /// Whose pages or code were refused in this run because the chain
    /// gives nothing to check them against (named as in `let_through`).
    not_shown: Mutex<std::collections::BTreeSet<String>>,
    /// Whether code the chain gives nothing to check against is let
    /// through on a provider's word: `--show-unverified`, or the person's
    /// press of the button of the refusal page ([`SWITCH`]) in this run.
    show_unverified: AtomicBool,
    /// What only a refusal page shown AS THE WINDOW'S PAGE carries, so
    /// that the press of its button is the person's and no page's.
    switch_token: String,
}

/// Where the button of a refusal page is posted to (on any host of the
/// network), with the token of this run: from then until the program
/// ends, unverified code is let through as with `--show-unverified`.
pub const SWITCH: &str = "/.well-known/psibrowser-light/show-unverified";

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

/// How the network's own address (no app's) is named among whose pages
/// were let through or refused.
pub const NETWORK_ITSELF: &str = "the network's own address";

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
        let mut followed: Option<(Line, Vec<chain::Verifier>)> = None;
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
        let kept_line = kept.as_ref().and_then(|kept| Line::kept(kept.line.iter().map(|(consensus, crash_tolerant, since)| Some(Era { consensus: crate::unhex32(consensus)?, crash_tolerant: *crash_tolerant, since: *since })).collect::<Option<Vec<_>>>()?));
        let line = match (followed, kept_line) {
            (Some((line, verifiers)), kept_line) => {
                let verifiers: Vec<(String, String)> = verifiers.iter().map(|v| (v.service.clone(), crate::hex(&v.code_hash))).collect();
                match &anchor {
                    None => write_json(&directory.join("anchor.json"), &AnchorFile { chain: crate::hex(&chain), verifiers })?,
                    Some(anchor) if anchor.verifiers != verifiers => {
                        return Err("the network's producers sign with other verify services, or other code of them, than when this program first followed it. Nothing is taken from it.".to_string())
                    }
                    Some(_) => {}
                }
                match kept_line {
                    // (A provider that is behind names fewer changes than were followed here.)
                    Some(kept) if line.leads_to(&kept) => kept,
                    Some(kept) if !kept.leads_to(&line) => {
                        return Err("the provider's account of the network's producers is not the line this program has followed and kept: the two part ways. Nothing is taken from it.".to_string())
                    }
                    _ => line,
                }
            }
            (None, Some(kept)) if anchor.is_some() => {
                eprintln!("psibrowser: light: no provider gave the network's producers ({why}); starting from what is kept");
                kept
            }
            (None, _) => return Err(format!("the network could not be followed from its chain id: {why}")),
        };
        let show = config.show_unverified;
        let mut token = [0u8; 16];
        rustls::crypto::ring::default_provider().secure_random.fill(&mut token).map_err(|_| "no random numbers".to_string())?;
        let token = crate::hex(&token);
        let leader = kept.as_ref().and_then(|kept| kept.leader);
        let proven = kept.and_then(|kept| kept.proven).and_then(|(number, id)| Some((Final { number, id: crate::unhex32(&id)?, event_root: [0; 32] }, 0)));
        let store = Store::open(&directory.join("blocks")).map_err(|e| e.to_string())?;
        let mut all: Vec<Box<dyn crate::content::Source>> = sources;
        all.extend(providers.iter().cloned().map(|provider| Box::new(provider) as Box<dyn crate::content::Source>));
        let light = Arc::new(Light { config, chain, providers, content: Content::new(store, all), state: Mutex::new(State { line, leader, proven, sites: HashMap::new() }), counters: Counters::default(), let_through: Mutex::default(), not_shown: Mutex::default(), show_unverified: AtomicBool::new(show), switch_token: token });
        light.save_chain();
        Ok(light)
    }

    fn save_chain(&self) {
        let state = self.state.lock().unwrap();
        let file = ChainFile {
            line: state.line.eras().iter().map(|era| (crate::hex(&era.consensus), era.crash_tolerant, era.since)).collect(),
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
            changes: state.line.changes(),
            crash_tolerant: state.line.newest().crash_tolerant,
            sites: state.sites.values().filter(|site| site.is_some()).count(),
        }
    }

    /// Whose pages or code this run has let through unverified, in order
    /// of name. Empty unless unverified code is shown: it is refused.
    pub fn on_the_providers_word(&self) -> Vec<String> {
        self.let_through.lock().unwrap().iter().cloned().collect()
    }

    /// Whose pages or code this run refused for want of anything to check
    /// them against, in order of name.
    pub fn not_shown(&self) -> Vec<String> {
        self.not_shown.lock().unwrap().iter().cloned().collect()
    }

    /// Whether unverified code is let through (the option, or the person's
    /// press of the refusal page's button in this run).
    pub fn shows_unverified(&self) -> bool {
        self.show_unverified.load(Ordering::Relaxed)
    }

    /// The apps this run has shown from a folder it proved, in order of name.
    pub fn verified_apps(&self) -> Vec<String> {
        let mut apps: Vec<String> = self.state.lock().unwrap().sites.iter().filter(|(_, site)| site.is_some()).map(|(account, _)| account.clone()).collect();
        apps.sort();
        apps
    }

    /// Whether the app at `host` was refused in this run (and still is).
    pub fn refused_host(&self, host: &str) -> bool {
        match account_under(host, &self.config.names) {
            Ok(account) => !self.shows_unverified() && self.not_shown.lock().unwrap().contains(&account.unwrap_or_else(|| NETWORK_ITSELF.to_string())),
            Err(()) => false,
        }
    }

    /// Whether the app at `host` is shown from a folder this program verified.
    pub fn verified_host(&self, host: &str) -> bool {
        match account_under(host, &self.config.names) {
            Ok(Some(account)) => self.state.lock().unwrap().sites.get(&account).is_some_and(|site| site.is_some()),
            _ => false,
        }
    }

    fn line(&self) -> Line {
        self.state.lock().unwrap().line.clone()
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
    fn final_by(&self, provider: &Provider, line: &Line, block: u32, given: Result<crate::provider::Proven, String>) -> Result<(Final, Line), Refused> {
        match given {
            Ok(proven) => chain::final_block(&self.chain, line, &proven.claim, &proven.proof),
            Err(why) => {
                // Asked for from the consensus of the block's own time.
                let proven = provider.leader(block, line.at(block)).map_err(|leader| Refused(format!("The provider {} cannot prove that block {block} is final: {why}; {leader}", provider.address)))?;
                let seen = self.state.lock().unwrap().leader;
                let (block, after, leader) = chain::leader_final_block(&self.chain, line, seen, &proven.claim, &proven.proof)?;
                let mut state = self.state.lock().unwrap();
                if state.leader.map_or(true, |(seen, _)| leader.0 > seen) {
                    state.leader = Some(leader);
                }
                Ok((block, after))
            }
        }
    }

    /// Takes the line a proof led to, if it goes on from the one held.
    fn follow_to(&self, after: Line) {
        let mut state = self.state.lock().unwrap();
        if state.line.leads_to(&after) {
            state.line = after;
        }
    }

    /// One provider's answer about an account's site, checked. `Ok(None)`:
    /// it says the account has none (its word), or the newest event
    /// proves that the site was removed.
    fn site_from(&self, provider: &Provider, account: &str, have: Option<&SiteRoot>) -> Result<Option<SiteRoot>, Refused> {
        let key = chain::account_key(account)?;
        let line = self.line();
        let blocks: Vec<u32> = have.map(|have| have.block).into_iter().collect();
        let ask = |changes_known: u32| provider.event("ipfs", &key, changes_known, &blocks).map_err(|why| Refused(format!("{}: {why}", provider.address)));
        let mut answer = ask(line.changes())?;
        // THE BLOCK'S OWN TIME. The event may be of a block from before
        // changes of producers this program has followed since. A provider
        // proves a block from the consensus it is told the asker knows,
        // forward: so it is asked again, from the consensus that was in
        // office at that block (`chain::Line`).
        if let EventAnswer::Found { block, .. } = &answer {
            let then = line.at(*block);
            if then < line.changes() && !have.is_some_and(|have| have.block >= *block) {
                answer = ask(then)?;
            }
        }
        match answer {
            EventAnswer::None(_) => Ok(None),
            EventAnswer::Found { block, .. } if have.is_some_and(|have| have.block == block) => Ok(have.cloned()),
            EventAnswer::Found { block, .. } if have.is_some_and(|have| have.block > block) => {
                Err(Refused(format!("The provider {} offered an older version of {account} (of block {block}) than the one held. It was not used.", provider.address)))
            }
            EventAnswer::Found { block, value, events, block_final } => {
                let (block_final, after) = self.final_by(provider, &line, block, block_final)?;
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
            let line = self.line();
            if line.newest().crash_tolerant {
                // A crash-tolerant chain: any block the provider says is
                // irreversible can be asked for, and is its leader's word.
                if identity.irreversible > have {
                    match self.final_by(provider, &line, identity.irreversible, Err("it is a crash-tolerant chain".to_string())) {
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
            let Ok(proven) = provider.checkpoint(number, line.at(number)) else { break };
            match chain::checkpoint(&self.chain, &line, &proven.claim, &proven.proof) {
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
    /// Whether the window reached this over TLS (its pages are `https:`).
    fn secure(&self) -> bool;
}

impl Conn for TcpStream {
    fn set_read_timeout(&mut self, limit: Option<Duration>) {
        let _ = TcpStream::set_read_timeout(self, limit);
    }
    fn secure(&self) -> bool {
        false
    }
}

impl Conn for rustls::StreamOwned<rustls::ServerConnection, TcpStream> {
    fn set_read_timeout(&mut self, limit: Option<Duration>) {
        let _ = self.sock.set_read_timeout(limit);
    }
    fn secure(&self) -> bool {
        true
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
        303 => "See Other",
        403 => "Forbidden",
        405 => "Method Not Allowed",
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

/// THE NETWORK'S ADDRESS IS THIS PROGRAM'S. The head of a request as a
/// provider is sent it: for the network AS THE WINDOW HAS IT, which is the
/// `Host` the window sent (name and port) and the window's scheme. A node
/// builds every address it gives out from those (a redirect, the hosts of
/// a policy, a sign-in or sign-up link, a sibling app's URL), so what
/// comes back names this program's address and never the provider's own,
/// and NOTHING IN A REPLY IS REWRITTEN: not a header, not a body. (What a
/// page may say of how it was reached is not passed on: the scheme is this
/// listener's word.)
pub fn provider_request(head: &Head, secure: bool) -> String {
    let upgrade = head.header("upgrade").is_some();
    let mut request = format!("{} {} {}\r\n", head.method, head.target, head.version);
    for (name, value) in &head.headers {
        let lower = name.to_ascii_lowercase();
        if lower == "keep-alive" || lower.starts_with("proxy-") || lower == "forwarded" || lower.starts_with("x-forwarded-") || (lower == "connection" && !upgrade) {
            continue;
        }
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str(&format!("X-Forwarded-Proto: {}\r\n", if secure { "https" } else { "http" }));
    if !upgrade {
        request.push_str("Connection: close\r\n");
    }
    request.push_str("\r\n");
    request
}

/// Whether a provider's answer is code at a path the app's proven folder
/// has nothing at (`folder`: the status of the folder's own answer).
pub fn code_the_folder_lacks(folder: u16, provider: u16, content_type: &str) -> bool {
    folder == 404 && provider == 200 && is_code(content_type)
}

/// A query value, percent-encoded.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// What [`encode`] made, back. `None`: not that.
fn decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let (mut out, mut at) = (Vec::new(), 0);
    while at < bytes.len() {
        if bytes[at] == b'%' {
            out.push(u8::from_str_radix(text.get(at + 1..at + 3)?, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The value of `name` in a target's query, as written there.
fn query_value<'a>(target: &'a str, name: &str) -> Option<&'a str> {
    target.split_once('?')?.1.split('&').find_map(|pair| pair.split_once('=').filter(|(key, _)| *key == name).map(|(_, value)| value))
}

/// The authority the window has the NETWORK under, from the `Host` of a
/// request to an app's address or to the network's own.
fn network_authority(host: &str, account: Option<&str>) -> String {
    let rest = match account {
        Some(account) => host.get(account.len() + 1..).unwrap_or(host),
        None => host,
    };
    rest.to_ascii_lowercase()
}

/// Where a person names an app to open (on any host of the network): the
/// window has no address bar, and this program's own pages are where one
/// goes on from. `?app=<name>`: the window is sent to that app's address.
/// Without: this program's page with the form and the apps checked so far.
pub const GO: &str = "/.well-known/psibrowser-light/go";

/// The form that opens an app by its name, and the apps checked so far.
fn go_form(verified: &[(String, String)]) -> String {
    let mut form = format!("<h2>Open an app</h2><form method=\"get\" action=\"{GO}\"><input name=\"app\" placeholder=\"an app's name, e.g. forum\" autocapitalize=\"none\" autocomplete=\"off\" spellcheck=\"false\" required> <button>Open</button></form>");
    if !verified.is_empty() {
        form.push_str("<p>Checked on this device in this run: ");
        for (name, address) in verified {
            form.push_str(&format!("<a href=\"{}\">{}</a> ", escape(address), escape(name)));
        }
        form.push_str("</p>");
    }
    form
}

const OWN_STYLE: &str = "body{font:17px/1.45 -apple-system,system-ui,sans-serif;margin:0;padding:48px 24px;display:flex;justify-content:center}main{max-width:34em}h1{font-size:22px;margin:0 0 12px}h2{font-size:17px;margin:24px 0 8px}p{margin:0 0 12px}small{font-size:13px;opacity:.7}code{font:14px ui-monospace,monospace}button{font:inherit;padding:10px 16px;border-radius:8px;border:1px solid;background:none;color:inherit;cursor:pointer}input{font:inherit;padding:10px 12px;border-radius:8px;border:1px solid;background:none;color:inherit;width:16em}a{color:inherit;margin-right:12px}";

/// This program's page for [`GO`].
pub fn go_page(verified: &[(String, String)], said: Option<&str>) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta name=\"color-scheme\" content=\"light dark\"><title>Open an app</title><style>{OWN_STYLE}</style></head><body><main>{}{}<p><small>psibrowser, light mode. An app's pages are checked on this device where the network publishes them in its files; the window's title says which it is.</small></p></main></body></html>",
        said.map(|said| format!("<p>{}</p>", escape(said))).unwrap_or_default(),
        go_form(verified)
    )
}

/// How a person gets on from a refusal of code that nothing on the chain
/// says how to check.
#[derive(Debug, Clone, Default)]
pub struct Proceed {
    /// Where the button posts to (with this run's token). `None`: the
    /// refusal is not the window's own page, and has no button.
    pub action: Option<String>,
    /// The apps shown from a proven folder so far in this run: name and address.
    pub verified: Vec<(String, String)>,
}

/// The option that lets unverified code through, as a person types it.
pub const OPTION: &str = "--show-unverified";

/// The page of this program's that stands where something was refused.
/// With `proceed`: the refusal is of code the chain gives nothing to check
/// against, and the page says how to see it anyway.
pub fn refusal_page(what: &str, proceed: Option<&Proceed>) -> String {
    let mut more = String::new();
    if let Some(proceed) = proceed {
        more.push_str(&format!(
            "<h2>To see it anyway</h2><p>It can be shown as a browser would show it: on the word of the provider this program asks, unchecked. The window's title then says UNVERIFIED and names whose pages those are.</p><p>Start this program with <code>{OPTION}</code> (with <code>dev/light-peer.sh</code>: add <code>-- {OPTION}</code> at the end)"
        ));
        match &proceed.action {
            Some(action) => more.push_str(&format!(
                ", or:</p><form method=\"post\" action=\"{}\"><button>Show unverified pages on the provider's word until this program is quit</button></form>",
                escape(action)
            )),
            None => more.push_str(".</p>"),
        }
        more.push_str(&go_form(&proceed.verified));
    }
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta name=\"color-scheme\" content=\"light dark\"><title>Not shown</title><style>{OWN_STYLE}</style></head><body><main><h1>This was not shown</h1><p>{}</p>{more}<p><small>psibrowser, light mode: what cannot be checked against the network is not shown.</small></p></main></body></html>",
        escape(what)
    )
}

impl Light {
    fn refuse(&self, client: &mut dyn Conn, head: &Head, status: u16, what: &str) {
        self.refuse_with(client, head, status, what, None)
    }

    /// Refuses code that nothing on the chain says how to check: `whose`
    /// is noted for the title, and the page says how to see it anyway.
    fn refuse_unverified(&self, client: &mut dyn Conn, head: &Head, account: Option<&str>, whose: String, what: &str) {
        self.not_shown.lock().unwrap().insert(whose);
        // The button is on the window's own page only (a top-level
        // navigation, by the browser's own word in a header no script can
        // set): a page of the network cannot read the token out of a
        // refusal it fetched or framed, so it cannot press for the person.
        let top = head.header("sec-fetch-dest").is_some_and(|dest| dest.eq_ignore_ascii_case("document")) && head.method == "GET";
        let proceed = Proceed {
            action: top.then(|| format!("{SWITCH}?token={}&to={}", self.switch_token, encode(&head.target))),
            verified: self.verified_addresses(head, client.secure(), account),
        };
        self.refuse_with(client, head, 502, what, Some(&proceed))
    }

    fn refuse_with(&self, client: &mut dyn Conn, head: &Head, status: u16, what: &str, proceed: Option<&Proceed>) {
        self.counters.refused.fetch_add(1, Ordering::Relaxed);
        eprintln!("psibrowser: light: refused {} {}: {what}", head.header("host").unwrap_or(""), head.target);
        let page = head.header("accept").is_some_and(|accept| accept.contains("text/html"));
        let (content_type, body) = if page { ("text/html; charset=utf-8", refusal_page(what, proceed)) } else { ("text/plain; charset=utf-8", format!("{what}\n")) };
        let body = if head.method == "HEAD" { String::new() } else { body };
        let policy = self.own_policy(head, client.secure());
        let _ = client.write_all(
            format!(
                "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{MARK}: refused\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: {policy}\r\nConnection: close\r\n\r\n{body}",
                reason(status),
                body.len()
            )
            .as_bytes(),
        );
    }

    /// The policy of this program's own pages: nothing runs and nothing
    /// loads; a form goes to this host (the button) or, by [`GO`]'s
    /// redirect, to an app of the network as the window has it.
    fn own_policy(&self, head: &Head, secure: bool) -> String {
        let host = head.header("host").unwrap_or("");
        let account = account_under(host, &self.config.names).ok().flatten();
        let network = network_authority(host, account.as_deref());
        let scheme = if secure { "https" } else { "http" };
        format!("default-src 'none'; style-src 'unsafe-inline'; form-action 'self' {scheme}://*.{network}")
    }

    /// The apps shown from a proven folder in this run, each with its
    /// address as the window that sent `head` has the network.
    fn verified_addresses(&self, head: &Head, secure: bool, account: Option<&str>) -> Vec<(String, String)> {
        let network = network_authority(head.header("host").unwrap_or(""), account);
        let scheme = if secure { "https" } else { "http" };
        self.verified_apps().into_iter().map(|app| (app.clone(), format!("{scheme}://{app}.{network}/"))).collect()
    }

    /// [`GO`]: the window is sent to the app named, or shown the form.
    fn go(&self, client: &mut dyn Conn, head: &Head, account: Option<&str>) {
        let policy = self.own_policy(head, client.secure());
        let own = |client: &mut dyn Conn, status: u16, body: String| {
            let body = if head.method == "HEAD" { String::new() } else { body };
            let _ = client.write_all(
                format!(
                    "HTTP/1.1 {status} {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n{MARK}: own\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: {policy}; frame-ancestors 'none'\r\nConnection: close\r\n\r\n{body}",
                    reason(status),
                    body.len()
                )
                .as_bytes(),
            );
        };
        if head.method != "GET" && head.method != "HEAD" {
            return self.refuse(client, head, 405, "This is the address of a page of this program.");
        }
        let verified = self.verified_addresses(head, client.secure(), account);
        let Some(app) = query_value(&head.target, "app").and_then(decode).map(|app| app.trim().to_ascii_lowercase()) else {
            return own(client, 200, go_page(&verified, None));
        };
        if app.is_empty() || app.contains('.') || chain::account_key(&app).is_err() {
            return own(client, 200, go_page(&verified, Some(&format!("{app} is not a name an app can have."))));
        }
        let network = network_authority(head.header("host").unwrap_or(""), account);
        let scheme = if client.secure() { "https" } else { "http" };
        let _ = client.write_all(format!("HTTP/1.1 303 See Other\r\nLocation: {scheme}://{app}.{network}/\r\nContent-Length: 0\r\n{MARK}: own\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").as_bytes());
    }

    /// The button of a refusal page ([`SWITCH`]): with this run's token,
    /// unverified code is let through from now until the program ends, and
    /// the window is sent back to what it had asked for.
    fn switch(&self, client: &mut dyn Conn, head: &Head) {
        if head.method != "POST" {
            return self.refuse(client, head, 405, "This is the address of a button of this program's own page.");
        }
        if query_value(&head.target, "token") != Some(self.switch_token.as_str()) {
            return self.refuse(client, head, 403, "Only the button of this program's own page, in this run, turns on the showing of unverified pages.");
        }
        let length = head.header("content-length").and_then(|value| value.parse::<usize>().ok()).unwrap_or(0);
        if length > 4096 || client.read_exact(&mut vec![0u8; length]).is_err() {
            return;
        }
        let to = query_value(&head.target, "to").and_then(decode).filter(|to| to.starts_with('/') && !to.starts_with("//") && !to.starts_with(SWITCH) && !to.chars().any(|c| c.is_control())).unwrap_or_else(|| "/".to_string());
        self.show_unverified.store(true, Ordering::Relaxed);
        eprintln!("psibrowser: light: the button of the refusal page was pressed: unverified pages are shown on the provider's word until the program ends");
        let _ = client.write_all(format!("HTTP/1.1 303 See Other\r\nLocation: {to}\r\nContent-Length: 0\r\n{MARK}: refused\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").as_bytes());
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
            match head.target.split('?').next() {
                Some(SWITCH) => return self.switch(client, &head),
                Some(GO) => return self.go(client, &head, account.as_deref()),
                _ => {}
            }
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
        let mut request = provider_request(&head, client.secure()).into_bytes();
        request.extend_from_slice(&body);

        let mut provider = None;
        for candidate in &self.providers {
            if let Ok(mut stream) = candidate.connect() {
                if stream.write_all(&request).is_ok() {
                    provider = Some(stream);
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
                let request = request.clone();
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
        // A redirect is no page: a browser shows nothing of it and goes
        // where it says. It is passed on as that alone (no body, whatever
        // type the provider gave one), on the provider's word like any
        // answer; where it leads is checked or refused when it is asked for.
        let redirect = matches!(status, 301 | 302 | 303 | 307 | 308) && headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("location"));
        let content_type = if redirect { "" } else { headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("content-type")).map_or("", |(_, value)| value.as_str()) };
        // Where the app's server has only a page or code to offer (or
        // nothing), the verified folder's own answer for the path is the
        // one sent: its page for such a path, or its not-found.
        if let Some(reply) = fallback.as_ref().filter(|_| is_code(content_type) || status == 404) {
            // CODE THE FOLDER DOES NOT HAVE. The folder has nothing at the
            // path and the provider has code there: the node serves this
            // app from somewhere besides the folder it published (the old
            // store, which answers before the files: SITES.md, "Who
            // answers"; or its own server). That code cannot be checked,
            // so it is handled as any unverified code is: let through on
            // the provider's word and named, or not shown and named. (The
            // app then works as in a browser, or lacks what a browser
            // would have had; it is never silently half there.)
            let elsewhere = code_the_folder_lacks(reply.status, status, content_type);
            if !(elsewhere && self.shows_unverified()) {
                if elsewhere {
                    let whose = account.clone().unwrap_or_else(|| NETWORK_ITSELF.to_string());
                    if self.not_shown.lock().unwrap().insert(whose.clone()) {
                        eprintln!("psibrowser: light: {whose}: the provider has code at {} that is not in the folder {whose} published; it is not shown", head.target);
                    }
                }
                self.send_verified(client, reply, true);
                return;
            }
        }
        // Whose code it is, for the title: let through, or not shown.
        let whose = || if head.target.starts_with(site::COMMON_PREFIX) { "common-api".to_string() } else { account.clone().unwrap_or_else(|| NETWORK_ITSELF.to_string()) };
        if is_code(content_type) && !self.shows_unverified() {
            let what = match &account {
                Some(account) if !self.verified_host(head.header("host").unwrap_or("")) => format!(
                    "The network publishes nothing this program could check the pages of {account} against: it keeps them in its old store (sites), not in its files."
                ),
                Some(account) => format!("The provider answered {} with a page or code ({content_type}) that is not a file of the folder {account} published, so it cannot be checked.", head.target),
                None => format!("The provider answered {} at the network's own address with a page or code ({content_type}); only an app's published folder can be checked.", head.target),
            };
            return self.refuse_unverified(client, &head, account.as_deref(), whose(), &what);
        }
        self.counters.passed.fetch_add(1, Ordering::Relaxed);
        if is_code(content_type) {
            self.let_through.lock().unwrap().insert(whose());
        }
        let switching = status == 101;
        let mut answer = format!("{first}\r\n");
        for (name, value) in &headers {
            let lower = name.to_ascii_lowercase();
            if lower == "keep-alive" || (lower == "connection" && !switching) || lower == MARK.to_ascii_lowercase() {
                continue;
            }
            if redirect && (lower.starts_with("content-") || lower == "transfer-encoding") {
                continue;
            }
            answer.push_str(&format!("{name}: {value}\r\n"));
        }
        if redirect {
            answer.push_str("Content-Length: 0\r\n");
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
        if redirect {
            return;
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
    fn a_provider_is_asked_for_the_network_as_the_window_has_it() {
        // The window's Host (its own port, not the provider's) is what is
        // sent, with the window's scheme; what a page claimed of either is not.
        let head = Head::parse("GET /common/enter?path=/ HTTP/1.1\r\nHost: home.psibase.localhost:8391\r\nX-Forwarded-Proto: http\r\nForwarded: proto=http;host=elsewhere\r\nX-Forwarded-Host: elsewhere\r\nCookie: a=b\r\nConnection: keep-alive").unwrap();
        assert_eq!(provider_request(&head, true), "GET /common/enter?path=/ HTTP/1.1\r\nHost: home.psibase.localhost:8391\r\nCookie: a=b\r\nX-Forwarded-Proto: https\r\nConnection: close\r\n\r\n");
        assert!(provider_request(&head, false).contains("\r\nX-Forwarded-Proto: http\r\n"));
        // A socket that is switched keeps what switches it.
        let socket = Head::parse("GET /ws HTTP/1.1\r\nHost: psibase.localhost:8391\r\nUpgrade: websocket\r\nConnection: Upgrade").unwrap();
        assert_eq!(provider_request(&socket, false), "GET /ws HTTP/1.1\r\nHost: psibase.localhost:8391\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nX-Forwarded-Proto: http\r\n\r\n");
    }

    #[test]
    fn code_a_node_serves_that_the_published_folder_lacks() {
        // A plugin the node has (from the old store) where the folder has nothing.
        assert!(code_the_folder_lacks(404, 200, "application/wasm"));
        // The folder's page for any path (`_spa`) stands for the provider's page.
        assert!(!code_the_folder_lacks(200, 200, "text/html"));
        // A query's answer is data, and a provider's not-found is nothing.
        assert!(!code_the_folder_lacks(404, 200, "application/json"));
        assert!(!code_the_folder_lacks(404, 404, "text/html"));
    }

    #[test]
    fn the_network_as_the_window_has_it() {
        assert_eq!(network_authority("Home.Psibase.Localhost:8391", Some("home")), "psibase.localhost:8391");
        assert_eq!(network_authority("psinet.example", None), "psinet.example");
    }

    #[test]
    fn a_refusal_of_unverified_code_says_how_to_go_on() {
        let target = "/a b?x=1&y=<2>";
        let action = format!("{SWITCH}?token=00ff&to={}", encode(target));
        assert_eq!(action, "/.well-known/psibrowser-light/show-unverified?token=00ff&to=/a%20b%3Fx%3D1%26y%3D%3C2%3E");
        assert_eq!(query_value(&action, "token"), Some("00ff"));
        assert_eq!(query_value(&action, "to").and_then(decode).as_deref(), Some(target));
        assert_eq!(decode("%zz"), None);
        // The window's own page: the option, the button, what was checked.
        let page = refusal_page("why", Some(&Proceed { action: Some(action.clone()), verified: vec![("forum".to_string(), "https://forum.psinet.example/".to_string())] }));
        assert!(page.contains("--show-unverified") && page.contains(&format!("<form method=\"post\" action=\"{}\">", escape(&action))));
        assert!(page.contains("Show unverified pages on the provider's word until this program is quit"));
        assert!(page.contains("<a href=\"https://forum.psinet.example/\">forum</a>"));
        // Somewhere to go: the form that opens an app by its name.
        assert!(page.contains(&format!("<form method=\"get\" action=\"{GO}\"><input name=\"app\"")));
        assert!(go_page(&[], Some("<x> is not a name")).contains("&lt;x&gt; is not a name"));
        // A refusal a page fetched or framed: the option, and no button (no token).
        let framed = refusal_page("why", Some(&Proceed::default()));
        assert!(framed.contains("--show-unverified") && !framed.contains("method=\"post\"") && !framed.contains("token="));
        // Any other refusal says nothing of the option.
        assert!(!refusal_page("why", None).contains("--show-unverified"));
    }

    #[test]
    fn the_refusal_page_shows_no_markup_of_its_cause() {
        assert!(refusal_page("<script>x</script>", None).contains("&lt;script&gt;"));
    }
}
