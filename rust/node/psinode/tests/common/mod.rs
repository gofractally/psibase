//! A node over a link that is a queue: what the tests feed and observe.
#![allow(dead_code)]

use psinode::node::{Action, Node};
use psinode_native::db::SharedDatabase;
use psinode_native::fork_db::{ForkDb, ForkResult};
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_net::{Message, PeerId};
use psinode_storage::{DatabaseConfig, OpenMode};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The account a consensus script means by one of its producer letters.
///
/// The scripts name their producers `a`..`g` and take the letters to be in
/// the order of the producers' account NUMBERS: a producer set is kept in
/// that order, and the leader of BFT view `v` is the producer at place
/// `v % n` of it ("view 2 is c's", "view 5 is b's"). The numbers of the
/// one-letter names are not in the order of the letters (the coding of
/// long names gives e < a < d < c < g < b < f), so a letter is a ROLE:
/// the role at place `i` of `a`..`g` is the account whose number is the
/// `i`-th smallest of those seven names. Today that is
///
/// | script letter | a | b | c | d | e | f | g |
/// |---------------|---|---|---|---|---|---|---|
/// | account named | e | a | d | c | g | b | f |
///
/// The table is not written down as data: it is sorted from the numbers,
/// so it follows the coder. Every subset of the letters ascends by number
/// in the order of the letters, which is all a script relies on. Any other
/// name (`x`, `verify-sig`) is the account of that name.
/// `consensus_sim/harness.rs` does the same for its `SingleNode` scripts.
pub fn script_account(name: &str) -> psibase::AccountNumber {
    static ROLES: std::sync::OnceLock<[psibase::AccountNumber; 7]> = std::sync::OnceLock::new();
    if let [role @ b'a'..=b'g'] = name.as_bytes() {
        let roles = ROLES.get_or_init(|| {
            let mut ids = ["a", "b", "c", "d", "e", "f", "g"].map(|n| n.parse().unwrap());
            ids.sort_unstable();
            ids
        });
        return roles[usize::from(*role - b'a')];
    }
    name.parse().unwrap()
}

/// The text of a producer set of script letters, as a node prints it:
/// `script_producers("CFT", "abc")` is `CFT:[e,a,d]` where the roles a, b
/// and c are the accounts e, a and d.
#[allow(dead_code)]
pub fn script_producers(kind: &str, letters: &str) -> String {
    let names: Vec<String> = letters
        .chars()
        .map(|letter| script_account(&letter.to_string()).to_string())
        .collect();
    format!("{kind}:[{}]", names.join(","))
}

thread_local! {
    static LOG: RefCell<Vec<(log::Level, String, String)>> = const { RefCell::new(Vec::new()) };
}

struct Recorder;
impl log::Log for Recorder {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        if record.level() <= log::Level::Debug && record.target() != "p2p" {
            LOG.with(|log| {
                log.borrow_mut().push((
                    record.level(),
                    record.target().to_string(),
                    record.args().to_string(),
                ))
            });
        }
        if std::env::var_os("PSINODE_RS_TEST_LOG").is_some() && record.level() <= log::Level::Info {
            eprintln!(
                "[{}] [{}] {}",
                record.level(),
                record.target(),
                record.args()
            );
        }
    }
    fn flush(&self) {}
}

/// Records what this thread logs (each test runs on its own thread).
pub fn record_log() {
    static RECORDER: Recorder = Recorder;
    let _ = log::set_logger(&RECORDER);
    log::set_max_level(log::LevelFilter::Debug);
    LOG.with(|log| log.borrow_mut().clear());
}

pub fn logged() -> Vec<(log::Level, String, String)> {
    LOG.with(|log| log.borrow().clone())
}

/// The numbers of the "Committing block N" lines, in order.
pub fn committed_logged() -> Vec<u32> {
    logged()
        .iter()
        .filter_map(|(_, _, text)| text.strip_prefix("Committing block ")?.parse().ok())
        .collect()
}

pub fn artifacts() -> Option<PathBuf> {
    std::env::var_os("PSINODE_RS_TEST_ARTIFACTS").map(PathBuf::from)
}

pub fn open(dir: &Path, mode: OpenMode) -> (Rc<SystemContext>, SharedDatabase) {
    let config = DatabaseConfig::with_sizes(1 << 30);
    let shared = SharedDatabase::open(dir, &config, mode).expect("open");
    let cache = artifacts()
        .as_ref()
        .map(psizam::engine::ArtifactCache::in_directory);
    let wasm_cache = WasmCache::new(128, cache).expect("wasm cache");
    // As the node makes its own (with the store of state deltas).
    (
        psinode::run::node_system_context(&shared, wasm_cache).expect("the node's system context"),
        shared,
    )
}

/// A node whose link is this struct: frames it sends are kept, writes
/// complete at once.
pub struct Harness {
    pub node: Node,
    /// Every frame the node sent, in order.
    pub sent: Vec<(PeerId, Vec<u8>)>,
    pub disconnected: Vec<PeerId>,
}

impl Harness {
    pub fn new(mut chain: ForkDb) -> Harness {
        // These tests compare with a C++ node block for block (the head
        // after each frame, a restart between any two frames). Catch-up
        // takes blocks of the past in runs: `tests/catch_up.rs` turns it on
        // and compares what it leaves with this.
        chain.catch_up = false;
        Harness::with(chain)
    }

    /// The node as it runs: catch-up as the chain has it.
    pub fn with(chain: ForkDb) -> Harness {
        let mut harness = Harness {
            node: Node::new(chain).expect("node"),
            sent: Vec::new(),
            disconnected: Vec::new(),
        };
        harness.drain().expect("drain");
        harness
    }

    /// Carries out what the node queued; a write that the node waits for
    /// completes immediately.
    pub fn drain(&mut self) -> ForkResult<()> {
        while let Some(action) = self.node.actions.pop_front() {
            match action {
                Action::Send {
                    peer,
                    frame,
                    notify,
                } => {
                    self.sent.push((peer, frame));
                    if notify {
                        self.node.on_sent(peer, true)?;
                    }
                }
                Action::Disconnect { peer } => self.disconnected.push(peer),
            }
        }
        Ok(())
    }

    pub fn connect(&mut self, peer: PeerId) -> ForkResult<()> {
        // (The peer's `InitMessage` is the link's: a node that has the
        // proofs sections of blocks.)
        self.node.connect_peer(peer, true)?;
        self.drain()
    }

    pub fn recv(&mut self, peer: PeerId, message: Message) -> ForkResult<()> {
        self.node.recv(peer, message)?;
        self.drain()
    }

    /// A frame as the link delivers it: service frames and `InitMessage`
    /// are the link's.
    pub fn recv_frame(&mut self, peer: PeerId, frame: &[u8]) -> ForkResult<()> {
        match psinode_net::decode_frame(frame) {
            Ok(psinode_net::Frame::Native(message)) => self.recv(peer, message),
            _ => Ok(()),
        }
    }

    /// The frames sent so far, decoded, by message name.
    pub fn sent_by_type(&self) -> std::collections::BTreeMap<&'static str, usize> {
        let mut counts = std::collections::BTreeMap::new();
        for (_, frame) in &self.sent {
            if let Ok(Some(message)) = psinode_net::decode_native(frame) {
                *counts.entry(message.name()).or_default() += 1;
            }
        }
        counts
    }
}
