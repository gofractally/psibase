//! A PERSON BRINGS THEIR OWN DEPOSIT OVER (`own`: the `moves` and `beacons`
//! fields, the `movein_`, `deposit_` and `beacons_` intents), from the
//! first read to the credit, WITH NO RELAYER.
//!
//! WHAT IS REAL HERE, AND WHAT IS PLAYED.
//! - ETHEREUM is the development node of `offchain/devnode` (a TEST TOOL)
//!   in its evidence mode, over HTTP: revm runs the checked-in vault, its
//!   blocks have true roots, and its TEST beacon chain (`--beacon`) answers
//!   the light client's routes with real branches and real BLS signatures
//!   of the relay's test committee. The plugin's requests go to it as they
//!   are, through the played `outside` call.
//! - THE NETWORK is this file's own model ([`Model`]): the relay's rules
//!   (`apps/eth-relay/service`: `update`, `backfill`) and the bridge's
//!   `deposit`, written again here from the services' code, NOT with the
//!   plugin's own copy of them. And EVERY PIECE OF EVIDENCE OF EVERY
//!   TRANSACTION THE PLUGIN SUBMITS IS CHECKED BY THE VALIDATOR'S OWN
//!   CHECK, `ethrelay_core::Witness::check`, the committee's signature
//!   included (the `bls` feature, which the plugin itself is built
//!   without): a transaction with one witness that fails is refused whole,
//!   as the chain refuses it.
//! - The host (the vault, the person's list of outside hosts, the tables
//!   on the device) is `wallet_host`'s, as in the wallet's tests.
//!
//! A LYING NODE is the development node's answer changed on its way
//! ([`Played::tamper`]).
//!
//! Every key here is a TEST key, worth nothing anywhere.

mod live_host;
mod wallet_host;

use ethereum_client_plugin::api::move_state;
use ethereum_client_plugin::evm::{self, Word};
use ethereum_client_plugin::live::{relay_answer_of, RelayPlayed};
use ethereum_client_plugin::own;
use ethereum_client_plugin::wallet::path;
use ethrelay_core::{
    Committee, ExecutionFact, Fact, Fork, Layout, Network as Ethereum, ReceiptFact, UpdateFact,
    Witness, PERIOD,
};
use live_host::*;
use psibase_client_plugin::host;
use psibase_client_plugin::rt::testing as broker;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use wallet_host::*;

const USER: &str = "alicesmith";
/// Her own Ethereum node and her own beacon node, as she types them and
/// as they are listed and asked. BOTH ARE THE DEVELOPMENT NODE on this
/// computer: nothing in these tests leaves it.
const OWN: &str = "https://node.example";
const NODE: &str = "node.example";
const OWN_BEACON: &str = "https://beacon.example";
const BEACON: &str = "beacon.example";
const FINALITY: &str = "/eth/v1/beacon/light_client/finality_update";
const UPDATES: &str = "/eth/v1/beacon/light_client/updates";
/// What both of a beacon node's routes begin with.
const ROUTES: &str = "/eth/v1/beacon/light_client/";
const ZEROS: &str = "0000000000000000000000000000000000000000";
/// The bridge's tokens of ETH and of the evidence's two coins, here.
const ETH_TOKEN: u32 = 7;
const COIN_TOKEN: u32 = 8;
const TETHER_TOKEN: u32 = 9;
/// When the played relay goes stale, by the played client's clock
/// (seconds): long after the client's start.
const FRESH: u64 = T0 / 1000 + 3000;
/// How much longer the played relay trusts a finality than it is fresh.
const TRUSTED: u64 = 600_000;

const MOVES_QUERY: &str = "{ moves { chainId kept deposits { hash started token units account added state block steps transactions short said bringing } reading said } }";
const BEACONS_QUERY: &str =
    "{ beacons { chainId servers { address own picked allowed answering said answered } own next } }";
/// What is said of every node of both lists.
const NODES_SAID_QUERY: &str =
    "{ servers { servers { address answering said } } beacons { servers { address answering said } } }";

/// THE DEVELOPMENT NODE'S CLOCK, which the tests move themselves (its
/// `--clock <file>`): the seconds the file says. No test here waits for
/// the machine's clock, and none depends on how long the machine takes.
#[derive(Clone)]
struct Clock(std::path::PathBuf);

impl Clock {
    fn now(&self) -> u64 {
        std::fs::read_to_string(&self.0)
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }
    /// (Written beside the file and moved into its place: the node never
    /// reads half of it.)
    fn set(&self, seconds: u64) {
        let beside = self.0.with_extension("next");
        std::fs::write(&beside, seconds.to_string()).unwrap();
        std::fs::rename(&beside, &self.0).unwrap();
    }
    fn pass(&self, seconds: u64) {
        self.set(self.now() + seconds);
    }
}

// ---------------------------------------------------------------------------
// ETHEREUM: the development node, with its test beacon chain
// ---------------------------------------------------------------------------

/// The development node in its evidence mode, with its TEST beacon chain,
/// started for one test and stopped when the test ends, whatever it did.
struct Devnode {
    child: std::process::Child,
    folder: std::path::PathBuf,
    port: u16,
    vault: String,
    test_coin: String,
    tether_like: String,
    network: Ethereum,
    clock: Clock,
}

impl Drop for Devnode {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// A deposit into the evidence's vault, as the node's receipts say it.
#[derive(Debug, Clone)]
struct Deposited {
    hash: String,
    block: u64,
    place: u64,
    id: u64,
    coin: String,
    units: u64,
}

/// A block's header as the played relay holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Held {
    number: u64,
    hash: String,
    parent: String,
    receipts_root: String,
}

static STARTED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

impl Devnode {
    fn program() -> std::path::PathBuf {
        let program = match std::env::var_os("ETH_DEVNODE") {
            Some(path) => std::path::PathBuf::from(path),
            None => std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../offchain/fixtures/target/debug/eth-devnode"),
        };
        assert!(
            program.is_file(),
            "the development node is not built at {}: `./build.sh test` builds it before these tests (or: cd offchain/devnode && cargo build)",
            program.display()
        );
        program
    }

    /// Started with a beacon chain whose clock says `slot` now.
    fn start(slot: u64) -> Devnode {
        Self::start_on(slot, None)
    }

    /// The same, on a network whose schedule has a Gloas fork at the
    /// epoch `gloas` (none: Electra throughout).
    fn start_on(slot: u64, gloas: Option<u64>) -> Devnode {
        use std::io::BufRead;
        let folder = std::env::temp_dir().join(format!(
            "eth-own-test-{}-{}",
            std::process::id(),
            STARTED.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&folder).unwrap();
        let mut network = Ethereum {
            genesis_root: "01".repeat(32),
            genesis_time: T0 / 1000 - slot * 12,
            forks: vec![Fork {
                epoch: 0,
                version: "05000000".into(),
                layout: Layout::Electra,
            }],
        };
        if let Some(epoch) = gloas {
            network.forks.push(Fork {
                epoch,
                version: "07000000".into(),
                layout: Layout::Gloas,
            });
        }
        let file = folder.join("network.json");
        std::fs::write(&file, serde_json::to_string(&network).unwrap()).unwrap();
        // (Its clock stands at the played client's own time, in the first
        // second of the slot `slot`, until a test moves it.)
        let clock = Clock(folder.join("clock"));
        clock.set(T0 / 1000);
        let mut child = std::process::Command::new(Self::program())
            .args(["serve", "--evidence", "--beacon"])
            .arg(&file)
            .arg("--clock")
            .arg(&clock.0)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let said: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("it said: {line}"));
        assert_eq!(said["chainId"], json!(1337));
        assert_eq!(said["beacon"], json!(true), "{said}");
        let address = |value: &Value| {
            value
                .as_str()
                .unwrap()
                .trim_start_matches("0x")
                .to_ascii_lowercase()
        };
        Devnode {
            child,
            folder,
            port: said["port"].as_u64().unwrap() as u16,
            vault: address(&said["vault"]),
            test_coin: address(&said["coins"]["TestCoin"]),
            tether_like: address(&said["coins"]["TetherLike"]),
            network,
            clock,
        }
    }

    /// One of the node's two commands that give (its faucet).
    fn give(&self, args: &[&str]) {
        let output = std::process::Command::new(Self::program())
            .arg(args[0])
            .args(["--evidence", "--port", &self.port.to_string()])
            .args(&args[1..])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// The node's own word, asked by the test and not through the plugin.
    fn ask(&self, method: &str, params: Value) -> Value {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let (status, body) = post(self.port, request.to_string().as_bytes()).unwrap();
        assert_eq!(status, 200);
        let mut answer: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(answer["error"], json!(null), "{method}: {answer}");
        answer["result"].take()
    }

    /// Its test beacon chain's own word, the same way.
    fn get(&self, target: &str) -> Value {
        let (status, body) = http(self.port, "GET", target, b"").unwrap();
        assert_eq!(status, 200, "{target}");
        serde_json::from_slice(&body).unwrap()
    }

    fn block(&self, number: u64) -> Value {
        self.ask(
            "eth_getBlockByNumber",
            json!([format!("0x{number:x}"), false]),
        )
    }

    fn head(&self) -> u64 {
        evm::quantity_small(&self.ask("eth_blockNumber", json!([]))).unwrap()
    }

    /// A block's header as a relay that took it holds it.
    fn held(&self, number: u64) -> Held {
        let block = self.block(number);
        let digits = |name: &str| {
            block[name]
                .as_str()
                .unwrap()
                .trim_start_matches("0x")
                .to_string()
        };
        Held {
            number,
            hash: digits("hash"),
            parent: digits("parentHash"),
            receipts_root: digits("receiptsRoot"),
        }
    }

    /// The root of the test committee of `period`, as the beacon chain's
    /// update of the period before names it.
    fn committee_root(&self, period: u64) -> String {
        // (No update names the first period's committee: a relay set up
        // in it was given the committee by its operator.)
        if period == 0 {
            return "0c".repeat(32);
        }
        let before = self.get(&format!("{UPDATES}?start_period={}&count=1", period - 1));
        let named = &before[0]["data"]["next_sync_committee"];
        let plain = |value: &Value| value.as_str().unwrap().trim_start_matches("0x").to_string();
        let committee = Committee {
            pubkeys: named["pubkeys"]
                .as_array()
                .unwrap()
                .iter()
                .map(plain)
                .collect(),
            aggregate_pubkey: plain(&named["aggregate_pubkey"]),
        };
        evm::hex(&committee.root().unwrap())
    }

    /// The number of the block the beacon chain says is final now.
    fn final_block(&self) -> u64 {
        self.get(FINALITY)["data"]["finalized_header"]["execution"]["block_number"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap()
    }

    /// MOVES THE NODE'S CLOCK ON, a slot at a time, until the test beacon
    /// chain says block `number` is final: 24 to 36 seconds after its
    /// date (`offchain/devnode/src/beacon.rs`). Nothing waits.
    fn wait_final(&self, number: u64) {
        for _ in 0..100 {
            if self.final_block() >= number {
                return;
            }
            self.clock.pass(12);
        }
        panic!("block {number} was not final after 100 slots");
    }

    /// Every deposit into the vault there is on the chain, in its order.
    fn deposits(&self) -> Vec<Deposited> {
        let topic = format!(
            "0x{}",
            evm::hex(&ethrelay_core::keccak(
                b"Deposit(uint64,uint64,address,uint64)"
            ))
        );
        let mut found = Vec::new();
        for number in 1..=self.head() {
            let block = self.block(number);
            for (place, hash) in block["transactions"].as_array().unwrap().iter().enumerate() {
                let receipt = self.ask("eth_getTransactionReceipt", json!([hash]));
                for log in receipt["logs"].as_array().unwrap() {
                    let of_vault =
                        log["address"].as_str().unwrap()[2..].eq_ignore_ascii_case(&self.vault);
                    if !of_vault || log["topics"][0] != json!(topic) {
                        continue;
                    }
                    let data = evm::data(&log["data"]).unwrap();
                    let n = |word: usize| {
                        u64::from_be_bytes(data[32 * word + 24..32 * word + 32].try_into().unwrap())
                    };
                    found.push(Deposited {
                        hash: hash.as_str().unwrap()[2..].to_string(),
                        block: number,
                        place: place as u64,
                        id: n(0),
                        coin: evm::hex(&data[76..96]),
                        units: n(3),
                    });
                }
            }
        }
        found
    }
}

// ---------------------------------------------------------------------------
// THE NETWORK: the relay's and the bridge's rules, written here again
// ---------------------------------------------------------------------------

/// The relay and the bridge as the chain holds them, by the services' own
/// rules (written here from `apps/eth-relay/service/src/lib.rs` and the
/// bridge's `deposit`; nothing of the plugin's is used).
#[derive(Clone)]
struct Model {
    /// The bridge's vault (40 hex digits) and its coins: each token, its
    /// contract, the decimals it said and the places it has here.
    vault: String,
    coins: Vec<(u32, String, u8, u8)>,
    network: Ethereum,
    /// The time, as the development node has it.
    clock: Clock,
    period: u64,
    current: String,
    next: Option<String>,
    slot: u64,
    root: String,
    /// The headers it holds, the newest taken first; at most `capacity`.
    headers: Vec<Held>,
    capacity: usize,
    /// Why it stopped for good, where it did.
    stopped: Option<String>,
    stale_at: u64,
    /// From when it takes no finality any more (the played client's
    /// clock, seconds).
    expires_at: u64,
    credited: BTreeSet<u64>,
    /// The actions of each transaction that was applied.
    applied: Vec<Vec<String>>,
    /// The kinds of the witnesses the validator checked and took.
    checked: Vec<&'static str>,
    /// Of each finality update the relay took: whether it named the next
    /// committee (a period's own update does; a newest finality does not).
    named_next: Vec<bool>,
    /// How often the bridge's query service was asked what is credited.
    proving_reads: u32,
    /// What the bridge's query service answers wrongly, where a test has
    /// it do so: `short` (one deposit fewer than it was asked about),
    /// `network` (a relay whose network is no JSON), `refuses`.
    garbled: &'static str,
    /// How many of its headers the relay's plugin lists (the newest it
    /// took); None: all.
    listed: Option<usize>,
    /// The bridge's fee and the part of it that is the publisher's, in
    /// hundredths of a percent, as its query service says them.
    terms: (u32, u32),
    /// A fee that was announced, and from when (seconds since 1970), as
    /// its query service says them: none is, so the fee's own two, and 0.
    next_fee: (u32, u32, u64),
    /// The relay is said not to be set up: by the bridge's query service
    /// (which asks the relay's service), and by the relay's own plugin.
    no_relay: (bool, bool),
    /// The Ethereum network the bridge says it is bound to.
    chain: u64,
}

fn refusal(why: &str) -> String {
    format!("chain: {why}")
}

impl Model {
    /// A relay set up in the period of `slot`, with that period's
    /// committee and no word of the next, holding the blocks `holds` (the
    /// newest taken first); and a bridge bound to the node's vault, with
    /// its three coins.
    fn new(node: &Devnode, slot: u64, holds: &[u64]) -> Model {
        Model {
            vault: node.vault.clone(),
            coins: vec![
                (ETH_TOKEN, ZEROS.to_string(), 18, 8),
                (COIN_TOKEN, node.test_coin.clone(), 18, 8),
                (TETHER_TOKEN, node.tether_like.clone(), 6, 6),
            ],
            network: node.network.clone(),
            clock: node.clock.clone(),
            period: slot / PERIOD,
            current: node.committee_root(slot / PERIOD),
            next: None,
            slot,
            root: "ab".repeat(32),
            headers: holds.iter().map(|number| node.held(*number)).collect(),
            capacity: 32,
            stopped: None,
            stale_at: FRESH,
            expires_at: FRESH + TRUSTED,
            credited: BTreeSet::new(),
            applied: Vec::new(),
            checked: Vec::new(),
            named_next: Vec::new(),
            proving_reads: 0,
            garbled: "",
            listed: None,
            terms: (10, 5000),
            next_fee: (10, 5000, 0),
            no_relay: (false, false),
            chain: 1337,
        }
    }

    fn live(&self) -> Result<(), String> {
        if self.stopped.is_some() {
            return Err(refusal("Ethereum relay paused"));
        }
        match broker_now_s() < self.stale_at {
            true => Ok(()),
            false => Err(refusal("Ethereum relay stale")),
        }
    }

    fn remember(&mut self, execution: &ExecutionFact) -> Result<(), String> {
        let header = Held {
            number: execution.block_number,
            hash: execution.block_hash.clone(),
            parent: execution.parent_hash.clone(),
            receipts_root: execution.receipts_root.clone(),
        };
        if let Some(old) = self.headers.iter().find(|held| held.hash == header.hash) {
            return match *old == header {
                true => Ok(()),
                false => Err(refusal("Conflicting Ethereum header")),
            };
        }
        if self.headers.len() == self.capacity {
            self.headers.pop();
        }
        self.headers.insert(0, header);
        Ok(())
    }

    /// The relay's `update`.
    fn update(&mut self, f: &UpdateFact) -> Result<(), String> {
        if self.stopped.is_some() {
            return Err(refusal("Ethereum relay paused"));
        }
        if broker_now_s() >= self.expires_at {
            return Err(refusal("Ethereum trust checkpoint expired"));
        }
        let now = (self.clock.now() - self.network.genesis_time) / 12;
        if f.network != self.network.root() {
            return Err(refusal("Ethereum update network mismatch"));
        }
        if !(f.signature_slot <= now
            && f.signature_slot > f.attested_slot
            && f.attested_slot >= f.finalized_slot)
        {
            return Err(refusal("Ethereum update slot order"));
        }
        let (signed, last, attested) = (
            f.signature_slot / PERIOD,
            f.finalized_slot / PERIOD,
            f.attested_slot / PERIOD,
        );
        let expected = if signed == self.period {
            Some(&self.current)
        } else if signed == self.period + 1 {
            self.next.as_ref()
        } else {
            None
        };
        if expected != Some(&f.committee) {
            return Err(refusal(
                "Unauthenticated signing committee or skipped period",
            ));
        }
        if !(f.finalized_slot >= self.slot && last <= self.period + 1) {
            return Err(refusal("Ethereum finalized slot regression/skip"));
        }
        if f.finalized_slot == self.slot && f.finalized_root != self.root {
            self.stopped = Some("Conflicting signed Ethereum finality".to_string());
            return Ok(());
        }
        if attested == self.period {
            match (&self.next, &f.next_committee) {
                (Some(old), Some(next)) if old != next => {
                    self.stopped = Some("Conflicting next Ethereum committee".to_string());
                    return Ok(());
                }
                (None, Some(next)) => self.next = Some(next.clone()),
                _ => {}
            }
        }
        if last == self.period + 1 {
            self.current = self
                .next
                .take()
                .ok_or_else(|| refusal("Unknown next Ethereum committee"))?;
            self.period = last;
            if attested == last {
                self.next = f.next_committee.clone();
            }
        }
        self.slot = f.finalized_slot;
        self.root = f.finalized_root.clone();
        self.named_next.push(f.next_committee.is_some());
        // (A finality that is taken is fresh, and trusted from then.)
        self.stale_at = FRESH;
        self.expires_at = FRESH + TRUSTED;
        self.remember(&f.execution)
    }

    /// The relay's `backfill`.
    fn backfill(&mut self, child: &str, f: &ExecutionFact) -> Result<(), String> {
        self.live()?;
        let child = self
            .headers
            .iter()
            .find(|held| held.hash == child)
            .ok_or_else(|| refusal("Unknown Ethereum child header"))?;
        if !(child.parent == f.block_hash && child.number == f.block_number + 1) {
            return Err(refusal("Ethereum header is not the child's parent"));
        }
        self.remember(f)
    }

    /// The bridge's `deposit`.
    fn deposit(&mut self, block: &str, f: &ReceiptFact) -> Result<(), String> {
        self.live()?;
        let held = self
            .headers
            .iter()
            .find(|held| held.hash == block)
            .ok_or_else(|| refusal("Ethereum block is not held by the relay"))?;
        if held.receipts_root != f.receipts_root {
            return Err(refusal("Receipt is not of that block"));
        }
        let vault = evm::address_bytes(&self.vault).unwrap();
        let deposit =
            ethbridge_core::deposit(f, &vault).map_err(|why| refusal(&why.to_string()))?;
        if !self
            .coins
            .iter()
            .any(|coin| coin.1 == evm::hex(&deposit.coin))
        {
            return Err(refusal("ETH deposit of an unknown coin"));
        }
        match self.credited.insert(deposit.id) {
            true => Ok(()),
            false => Err(refusal("ETH deposit already credited")),
        }
    }

    /// One transaction: THE VALIDATOR FIRST (every witness, by its own
    /// check, signature and all, and the claim each action will look for),
    /// then the actions in order, all of them or none.
    fn take(&mut self, transaction: &Submitted) -> Result<String, String> {
        assert_eq!(
            transaction.actions.len(),
            transaction.evidence.len(),
            "each action carries its evidence"
        );
        assert!(transaction.evidence.len() <= host::MAX_EVIDENCE);
        let bytes: usize = transaction
            .evidence
            .iter()
            .map(|(_, witness, claim)| witness.len() + claim.len())
            .sum();
        assert!(bytes <= host::MAX_PROOFS_TOTAL, "{bytes} bytes of proofs");
        let mut kinds = Vec::new();
        for (_, witness, claim) in &transaction.evidence {
            assert!(witness.len() <= ethrelay_core::MAX_WITNESS);
            let witness: Witness = serde_json::from_slice(witness)
                .map_err(|e| refusal(&format!("Ethereum evidence is not a witness: {e}")))?;
            let proven = witness
                .check()
                .map_err(|why| refusal(&format!("Ethereum evidence refused: {why}")))?;
            if proven.commitment().to_vec() != *claim {
                return Err(refusal("Missing verified Ethereum evidence claim"));
            }
            kinds.push(match witness {
                Witness::Update(_) => "Update",
                Witness::Header(_) => "Header",
                Witness::Receipt(_) => "Receipt",
                _ => "Other",
            });
        }
        let mut after = self.clone();
        let mut methods = Vec::new();
        for ((method, args), (_, _, claim)) in transaction.actions.iter().zip(&transaction.evidence)
        {
            // (The action's own fact must be the one that was proven.)
            let proven = |text: &str| -> Result<Fact, String> {
                let fact: Fact = serde_json::from_str(text).map_err(|e| refusal(&e.to_string()))?;
                match fact.commitment().to_vec() == *claim {
                    true => Ok(fact),
                    false => Err(refusal("Missing verified Ethereum evidence claim")),
                }
            };
            match method.as_str() {
                "relay" => {
                    let (fact, child): (String, Option<String>) = psio::from_pssz(args).unwrap();
                    match proven(&fact)? {
                        Fact::Update(f) => after.update(&f)?,
                        Fact::Header(f) => {
                            let child = child.ok_or_else(|| refusal("A header names its child"))?;
                            after.backfill(&child, &f)?
                        }
                        _ => return Err(refusal("Finality or header evidence required")),
                    }
                }
                "deposit" => {
                    let (block, fact): (String, String) = psio::from_pssz(args).unwrap();
                    match proven(&fact)? {
                        Fact::Receipt(f) => after.deposit(&block, &f)?,
                        _ => return Err(refusal("Receipt evidence required")),
                    }
                }
                other => return Err(refusal(&format!("no action {other}"))),
            }
            methods.push(method.clone());
        }
        after.applied.push(methods);
        after.checked.extend(kinds);
        *self = after;
        Ok(format!("{:064x}", self.applied.len()))
    }

    fn bridge_members(&self) -> String {
        let coins: Vec<String> = self
            .coins
            .iter()
            .map(|(token, contract, decimals, places)| {
                format!(
                    r#"{{"token":{token},"contract":"{contract}","decimals":{decimals},"places":{places},"reserve":0,"locked":0}}"#
                )
            })
            .collect();
        format!(
            r#""bridge":{{"chainId":{chain},"vault":"{vault}","paused":false,"feeBps":{fee},"publisherBps":{publisher},"nextFeeBps":{next_fee},"nextPublisherBps":{next_publisher},"nextFeeAt":{next_at},"withdrawalFee":1000,"batchSize":3,"treasury":"treasury","signers":[{{"index":0,"provider":"sigone","address":"{a}"}},{{"index":1,"provider":"sigtwo","address":"{b}"}},{{"index":2,"provider":"sigtri","address":"{c}"}}],"batch":null}},"coins":[{coins}],"batches":[]"#,
            chain = self.chain,
            vault = self.vault,
            fee = self.terms.0,
            publisher = self.terms.1,
            next_fee = self.next_fee.0,
            next_publisher = self.next_fee.1,
            next_at = self.next_fee.2,
            a = "11".repeat(20),
            b = "22".repeat(20),
            c = "33".repeat(20),
            coins = coins.join(","),
        )
    }
}

/// The played client's clock, in seconds.
fn broker_now_s() -> u64 {
    psibase_client_plugin::now_ms() / 1000
}

/// The model, as the played host asks it.
struct Shared(Rc<RefCell<Model>>);

impl Network for Shared {
    fn read(&mut self, query: &str) -> Option<Result<String, String>> {
        let mut model = self.0.borrow_mut();
        if query.contains("bridge {") {
            return Some(Ok(model.bridge_members()));
        }
        let (_, rest) = query.split_once("credited(ids: [")?;
        model.proving_reads += 1;
        let ids: Vec<u64> = rest
            .split_once(']')
            .unwrap()
            .0
            .split(',')
            .filter_map(|id| id.trim().parse().ok())
            .collect();
        // (The query service's own bound, in its words.)
        if ids.len() > 32 {
            return Some(Err("at most 32 deposits at a time".to_string()));
        }
        if model.garbled == "refuses" {
            return Some(Err("the query service is not there".to_string()));
        }
        let mut credited: Vec<String> = ids
            .iter()
            .map(|id| model.credited.contains(id).to_string())
            .collect();
        if model.garbled == "short" {
            credited.pop();
        }
        let network = match model.garbled {
            "network" => "{".to_string(),
            _ => serde_json::to_string(&model.network).unwrap(),
        };
        let relay = match model.no_relay.0 {
            true => Value::Null,
            false => json!({
                "network": network,
                "period": model.period,
                "current": model.current,
                "next": model.next,
                "slot": model.slot,
                "root": model.root,
            }),
        };
        Some(Ok(format!(
            r#""credited":[{}],"relay":{relay}"#,
            credited.join(",")
        )))
    }

    fn relay(&mut self) -> Vec<u8> {
        let model = self.0.borrow();
        relay_answer_of(
            !model.no_relay.1,
            &RelayPlayed {
                slot: model.slot,
                root: model.root.clone(),
                period: model.period,
                kept: model.headers.len() as u32,
                capacity: model.capacity as u32,
                stale_at: model.stale_at,
                expires_at: model.expires_at,
                paused: model.stopped.is_some(),
                headers: model
                    .headers
                    .iter()
                    .take(model.listed.unwrap_or(usize::MAX))
                    .map(|held| (held.number, held.hash.clone()))
                    .collect(),
            },
        )
    }

    fn submit(&mut self, transaction: &Submitted) -> Result<String, String> {
        self.0.borrow_mut().take(transaction)
    }
}

// ---------------------------------------------------------------------------
// THE RIG
// ---------------------------------------------------------------------------

/// One test's Ethereum, network and client.
struct Rig {
    node: Devnode,
    model: Rc<RefCell<Model>>,
    host: Played,
}

/// The intents that may reach the vault or an outside host, and what each
/// may ask. One with nothing beside it asks neither, and one that is not
/// here at all (`deposit_forget`, the opening of a live query) asks
/// neither: whatever is asked during it fails the test.
const REACH: [(&str, &[&str]); 9] = [
    (
        "wallet_open",
        &["vault_status", "vault_names", "vault_xpub"],
    ),
    ("wallet_read", &["outside"]),
    ("movein_quote", &["outside"]),
    ("movein_send", &["vault_sign", "outside"]),
    ("deposit_add", &["outside"]),
    ("deposit_read", &["outside"]),
    ("servers_own", &[]),
    ("beacons_own", &[]),
    ("deposit_bring", &[]),
];

impl Rig {
    /// The beacon chain's clock at `now` (a slot); a relay that was set up
    /// at the slot `relay` and holds the blocks `holds`; and her own
    /// Ethereum node and beacon node named and allowed.
    fn at(now: u64, relay: u64, holds: &[u64]) -> Rig {
        Rig::on(None, now, relay, holds)
    }

    /// The same, on a network whose schedule has a Gloas fork at the
    /// epoch `gloas`.
    fn on(gloas: Option<u64>, now: u64, relay: u64, holds: &[u64]) -> Rig {
        let node = Devnode::start_on(now, gloas);
        let model = Rc::new(RefCell::new(Model::new(&node, relay, holds)));
        let mut host = Played::start(USER, 1337);
        for name in [NODE, BEACON] {
            host.outside
                .insert(name.to_string(), Outside::Devnode(node.port));
            host.allowed.insert(name.to_string());
        }
        host.network = Some(Box::new(Shared(model.clone())));
        host.own(OWN).unwrap();
        host.intent("beacons_own", psio::to_pssz(&(OWN_BEACON.to_string(),)))
            .unwrap();
        Rig { node, model, host }
    }

    /// As the walk's: slot 9000 is now, and the relay was set up ten slots
    /// ago.
    fn start(holds: &[u64]) -> Rig {
        Rig::at(9000, 8990, holds)
    }

    fn add(&mut self, hash: &str) -> Result<(), String> {
        self.host
            .intent("deposit_add", psio::to_pssz(&(hash.to_string(),)))
            .map(|_| ())
    }
    fn read(&mut self) -> Result<(), String> {
        self.host
            .intent("deposit_read", psio::to_pssz(&()))
            .map(|_| ())
    }
    fn bring(&mut self, hash: &str) -> Result<Vec<String>, String> {
        self.host
            .intent("deposit_bring", psio::to_pssz(&(hash.to_string(),)))
            .map(|answer| psio::from_pssz(&answer).unwrap())
    }
    fn forget(&mut self, hash: &str) -> Result<(), String> {
        self.host
            .intent("deposit_forget", psio::to_pssz(&(hash.to_string(),)))
            .map(|_| ())
    }

    /// What was asked of the vault and of outside hosts since it was last
    /// taken, EACH HELD TO THE INTENT IT WAS ASKED IN ([`REACH`]).
    fn asked(&mut self) -> Vec<Asked> {
        let asked = self.host.asked();
        for one in &asked {
            let may = REACH
                .iter()
                .find(|(intent, _)| *intent == one.during)
                .map(|(_, may)| *may);
            assert!(
                may.is_some_and(|may| may.contains(&one.what.as_str())),
                "{} was asked of {:?} during {:?}",
                one.what,
                one.host,
                one.during
            );
        }
        asked
    }

    /// The evidence's own deposit of ETH: block 2, for `alicesmith`.
    fn eth_deposit(&self) -> Deposited {
        let found = self.node.deposits();
        found
            .into_iter()
            .find(|deposit| deposit.coin == ZEROS)
            .expect("the evidence's deposit of ETH")
    }
}

/// What the `moves` query shows now.
fn moves(shown: &mut Shown, host: &mut Played) -> Value {
    let now = shown.now(host);
    assert_eq!(now["errors"], json!(null), "{now}");
    now["data"]["moves"].clone()
}

/// The row of one deposit there.
fn row(shown: &mut Shown, host: &mut Played, hash: &str) -> Value {
    let moves = moves(shown, host);
    moves["deposits"]
        .as_array()
        .unwrap_or_else(|| panic!("no list: {moves}"))
        .iter()
        .find(|row| row["hash"] == json!(hash))
        .cloned()
        .unwrap_or_else(|| panic!("no row of {hash}: {moves}"))
}

fn state(row: &Value) -> u8 {
    n(&row["state"]) as u8
}

fn said(row: &Value) -> &str {
    row["said"].as_str().unwrap()
}

/// The hosts that were asked, with what: `POST` or the path of a `GET`.
fn outside(asked: &[Asked]) -> Vec<String> {
    asked
        .iter()
        .filter(|one| one.what == "outside")
        .map(|one| match one.body.is_empty() {
            true => format!("{} GET {}", one.host, one.path),
            false => format!("{} POST", one.host),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// A DEPOSIT NAMED BY ITS HASH
// ---------------------------------------------------------------------------

/// THE WHOLE OF IT, WITH NO RELAYER. A deposit somebody sent from any
/// wallet (the evidence's own, in block 2) is named by its transaction's
/// hash. The relay holds only the block it was set up at (block 1), so
/// finality has to be proven: the read asks her Ethereum node and her
/// beacon node, makes the proof on this device (the newest finality, the
/// header of block 2 under the finalized block 3, the receipt in block 2's
/// receipts) and says what the press will send. NOTHING IS PUBLISHED BY
/// THE READ. One press publishes the three steps in one transaction; the
/// model's validator takes every witness (the committee's signature
/// checked) and its relay and bridge take every action; the deposit is
/// credited, and the row says so with nothing more read.
///
/// The faults this catches: anything published before the press; a step
/// the validator or the services refuse (a branch, a header's child, the
/// receipt's block, the order of the steps); a credit claimed that the
/// chain did not give; a request to an outside host outside a read.
#[test]
fn a_deposit_named_by_its_hash_is_proven_here_and_one_press_brings_it_over() {
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    assert_eq!(
        (deposit.block, deposit.id, deposit.units),
        (2, 1, 1_000_000)
    );
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.asked();

    rig.add(&format!("0x{}", deposit.hash.to_uppercase()))
        .unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!(
        (
            n(&row_now["steps"]),
            n(&row_now["transactions"]),
            n(&row_now["short"])
        ),
        (3, 1, 0)
    );
    assert_eq!(
        said(&row_now),
        "Final on Ethereum, and its proof is checked on this device. Bring it over sends 3 proof steps in 1 transaction of this network."
    );
    assert_eq!(row_now["started"], json!(false));
    assert_eq!(row_now["account"], json!(USER));
    assert_eq!(
        (
            n(&row_now["token"]),
            n(&row_now["units"]),
            n(&row_now["block"])
        ),
        (ETH_TOKEN as u64, 1_000_000, 2)
    );
    assert_eq!(row_now["bringing"], json!(false));
    let all = moves(&mut shown, &mut rig.host);
    assert_eq!(
        (all["reading"].clone(), all["said"].clone()),
        (json!(false), json!(""))
    );
    assert_eq!(all["kept"], json!(own::KEPT_WORDS));
    // WHO WAS ASKED, all of it inside the one intent: her Ethereum node,
    // and her beacon node for the newest finality and for the committees.
    let asked = outside(&rig.asked());
    assert!(asked.contains(&format!("{NODE} POST")), "{asked:?}");
    assert!(
        asked.contains(&format!("{BEACON} GET {FINALITY}")),
        "{asked:?}"
    );
    assert!(
        asked.contains(&format!("{BEACON} GET {UPDATES}?start_period=0&count=2")),
        "{asked:?}"
    );
    assert_eq!(
        rig.model.borrow().proving_reads,
        1,
        "one read of the bridge"
    );

    // NOTHING IS PUBLISHED WITHOUT THE PRESS: not by the naming, not by a
    // read after it.
    assert!(rig.host.submitted.is_empty(), "{:?}", rig.host.submitted);
    rig.read().unwrap();
    assert!(rig.host.submitted.is_empty(), "{:?}", rig.host.submitted);
    assert!(rig.model.borrow().applied.is_empty());
    assert!(rig.model.borrow().credited.is_empty());
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &deposit.hash)),
        move_state::READY
    );
    rig.asked();

    // THE PRESS.
    let ids = rig.bring(&deposit.hash).unwrap();
    assert_eq!(ids.len(), 1);
    {
        let model = rig.model.borrow();
        assert_eq!(model.applied, [["relay", "relay", "deposit"]]);
        assert_eq!(model.checked, ["Update", "Header", "Receipt"]);
        assert_eq!(model.credited, BTreeSet::from([deposit.id]));
        assert_eq!(model.stopped, None);
        // The relay took the finalized block and, under it, the deposit's.
        assert_eq!(
            model
                .headers
                .iter()
                .map(|held| held.number)
                .collect::<Vec<_>>(),
            [2, 3, 1]
        );
    }
    assert_eq!(rig.host.submitted.len(), 1);
    assert_eq!(rig.host.submitted[0].during, "deposit_bring");
    // (The press asked nobody outside: it published what was made.)
    assert!(outside(&rig.asked()).is_empty());
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::CREDITED, "{row_now}");
    assert_eq!(said(&row_now), "Credited.");
    assert_eq!((n(&row_now["steps"]), n(&row_now["transactions"])), (0, 0));

    // A press again: there is nothing to send, and nothing is sent. A read
    // again: it is over, and nobody is asked.
    let again = rig.bring(&deposit.hash).unwrap_err();
    assert!(again.contains("no proof is ready"), "{again}");
    rig.read().unwrap();
    assert!(rig.asked().is_empty());
    assert_eq!(rig.host.submitted.len(), 1);
    // Named again: it is on the list, credited, and stays so.
    rig.add(&deposit.hash).unwrap();
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &deposit.hash)),
        move_state::CREDITED
    );
    assert_eq!(rig.host.submitted.len(), 1);
}

/// WITH A BLOCK THE RELAY HOLDS, NO BEACON NODE IS ASKED: the proof walks
/// back from that block. Here the relay holds block 3 (somebody's proof
/// brought it): the header of block 2 under it and the receipt are two
/// steps, and the relay's plugin's live answer is what named block 3.
///
/// The fault this catches: finality asked for where it is not needed (a
/// beacon node's word, and a transaction's weight, for nothing).
#[test]
fn from_a_block_the_relay_holds_the_proof_asks_no_beacon_node() {
    let mut rig = Rig::start(&[3, 1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.asked();
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!((n(&row_now["steps"]), n(&row_now["transactions"])), (2, 1));
    let asked = outside(&rig.asked());
    assert!(
        asked.iter().all(|one| one == &format!("{NODE} POST")),
        "{asked:?}"
    );
    rig.bring(&deposit.hash).unwrap();
    let model = rig.model.borrow();
    assert_eq!(model.applied, [["relay", "deposit"]]);
    assert_eq!(model.checked, ["Header", "Receipt"]);
    assert_eq!(model.credited, BTreeSet::from([deposit.id]));
}

/// A RELAY THAT HAS GONE STALE takes no header and no deposit until it is
/// shown a newer finality: the proof begins with one even where the relay
/// holds the block, and the steps are taken in that order.
///
/// The fault this catches: a proof made from a held block for a relay
/// that will refuse it (`backfill` and `deposit` need a relay that is
/// live): a transaction spent on a refusal.
#[test]
fn a_stale_relay_is_brought_a_newer_finality_first() {
    let mut rig = Rig::start(&[3, 1]);
    rig.model.borrow_mut().stale_at = T0 / 1000 - 1;
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!((n(&row_now["steps"]), n(&row_now["transactions"])), (3, 1));
    rig.bring(&deposit.hash).unwrap();
    let model = rig.model.borrow();
    assert_eq!(model.applied, [["relay", "relay", "deposit"]]);
    assert_eq!(model.checked, ["Update", "Header", "Receipt"]);
    assert_eq!(model.credited, BTreeSet::from([deposit.id]));
    drop(model);

    // TWO MINUTES AHEAD (publishing takes a while): a relay that goes
    // stale within two minutes is brought a finality already, and one
    // that goes stale a second later is not.
    for (in_seconds, steps) in [(120, 3), (121, 2)] {
        let mut rig = Rig::start(&[3, 1]);
        rig.model.borrow_mut().stale_at = T0 / 1000 + in_seconds;
        let deposit = rig.eth_deposit();
        let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
        rig.add(&deposit.hash).unwrap();
        let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
        assert_eq!(state(&row_now), move_state::READY, "{row_now}");
        assert_eq!(n(&row_now["steps"]), steps, "stale in {in_seconds} s");
    }

    // HER BEACON NODE HAS NO FINALITY TO GIVE. The relay holds a block at
    // or after the deposit's, so the deposit IS final, and the row says
    // so, and why no proof was made of it; nothing is offered.
    let mut rig = Rig::start(&[3, 1]);
    rig.model.borrow_mut().stale_at = T0 / 1000 - 1;
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.host.tamper = Some(beacon_changed(FINALITY, |answer| {
        answer.as_object_mut().unwrap().remove("data");
    }));
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::FINAL, "{row_now}");
    assert!(
        said(&row_now).starts_with(&format!(
            "Final on Ethereum. Its proof could not be made: {BEACON} is not answering: "
        )),
        "{row_now}"
    );
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());
}

/// A RELAY THAT TAKES NO FINALITY ANY MORE IS SAID, AND NOTHING IS OFFERED.
/// The relay trusts a finality for so long (its own setting, and it says
/// until when); after that it takes no update at all, and only its
/// operator can set it up anew. Within two minutes of that time a proof
/// that needs a finality is not made: the row says why, no beacon node is
/// asked, and a press sends nothing. A second before that, the proof is
/// made as ever.
///
/// The fault this catches: a proof offered that the relay refuses
/// ("trust checkpoint expired"): transactions spent on a refusal, again
/// with every press.
#[test]
fn a_relay_that_takes_no_finality_any_more_is_said_and_nothing_is_offered() {
    const EXPIRED: &str = "The Ethereum relay has gone longer without a finality than it trusts one for, and takes none any more: nothing can be brought over until its operator sets it up anew.";
    // A SECOND BEFORE.
    let mut rig = Rig::start(&[1]);
    rig.model.borrow_mut().expires_at = T0 / 1000 + 121;
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!(n(&row_now["steps"]), 3);

    // WITHIN TWO MINUTES OF IT.
    let mut rig = Rig::start(&[1]);
    rig.model.borrow_mut().expires_at = T0 / 1000 + 120;
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.asked();
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::IN_BLOCK, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!("In Ethereum block {}. {EXPIRED}", deposit.block)
    );
    let asked = outside(&rig.asked());
    assert!(
        asked.iter().all(|one| one == &format!("{NODE} POST")),
        "{asked:?}"
    );
    let pressed = rig.bring(&deposit.hash).unwrap_err();
    assert!(pressed.contains("no proof is ready"), "{pressed}");
    assert!(rig.host.submitted.is_empty());

    // WHERE THE RELAY HOLDS THE DEPOSIT'S BLOCK (the block is final) and
    // has gone stale as well.
    let mut rig = Rig::start(&[3, 1]);
    rig.model.borrow_mut().stale_at = T0 / 1000 - 1;
    rig.model.borrow_mut().expires_at = T0 / 1000;
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::FINAL, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!("Final on Ethereum. Its proof could not be made: {EXPIRED}")
    );
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());
}

/// A RELAY THAT IS A SYNC-COMMITTEE PERIOD BEHIND, and was never shown
/// the next committee, is brought through: the update of its own period
/// (which names the next committee) in a transaction of its own, then the
/// newest finality, signed by that next committee, with the header and
/// the receipt. The model's relay learns the committee and moves to the
/// next period by its own rules, and every signature is checked.
///
/// The fault this catches: the committee of a period taken from the wrong
/// update, an update left out or in the wrong order, two updates in one
/// transaction.
#[test]
fn a_relay_a_period_behind_is_brought_through_it() {
    // The clock is 900 slots into period 2; the relay was set up 100 slots
    // before period 1 ended.
    let mut rig = Rig::at(2 * PERIOD + 900, 2 * PERIOD - 100, &[1]);
    assert_eq!(rig.model.borrow().period, 1);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.asked();
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!((n(&row_now["steps"]), n(&row_now["transactions"])), (4, 2));
    let asked = outside(&rig.asked());
    assert!(
        asked.contains(&format!("{BEACON} GET {UPDATES}?start_period=0&count=3")),
        "{asked:?}"
    );
    let (committee_2, committee_3) = (rig.node.committee_root(2), rig.node.committee_root(3));
    let ids = rig.bring(&deposit.hash).unwrap();
    assert_eq!(ids.len(), 2);
    let model = rig.model.borrow();
    assert_eq!(
        model.applied,
        [vec!["relay"], vec!["relay", "relay", "deposit"]]
    );
    assert_eq!(model.checked, ["Update", "Update", "Header", "Receipt"]);
    assert_eq!((model.period, &model.current), (2, &committee_2));
    // (It came into period 2 by that period's own update, and so holds
    // the committee of period 3 already.)
    assert_eq!(model.named_next, [true, true]);
    assert_eq!(model.next.as_ref(), Some(&committee_3));
    assert_eq!(model.stopped, None);
    assert_eq!(model.credited, BTreeSet::from([deposit.id]));
}

/// THE RELAY IS SHOWN THE NEXT COMMITTEE BY WHOEVER BRINGS A PROOF. A
/// beacon node's newest finality names no next committee; a relay that
/// took only those would hold none at its period's end and take nothing
/// after it. So where the relay holds none, what brings it finality is
/// its period's own update, which names it: one transaction, as before,
/// and the relay then holds the committee of the period after. And where
/// the relay holds it already, the newest finality is what is brought.
///
/// The fault this catches: a relay moved along by people's proofs and
/// never shown the next committee, which stops for good when its period
/// ends; and the period's update published where it teaches nothing.
#[test]
fn the_relay_is_shown_the_next_committee_by_whoever_brings_a_proof() {
    // THE RELAY HOLDS NONE.
    let mut rig = Rig::start(&[1]);
    let committee_2 = rig.node.committee_root(2);
    assert_eq!(
        (rig.model.borrow().period, &rig.model.borrow().next),
        (1, &None)
    );
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!((n(&row_now["steps"]), n(&row_now["transactions"])), (3, 1));
    rig.bring(&deposit.hash).unwrap();
    {
        let model = rig.model.borrow();
        assert_eq!(model.applied, [["relay", "relay", "deposit"]]);
        assert_eq!(model.checked, ["Update", "Header", "Receipt"]);
        assert_eq!(model.named_next, [true]);
        assert_eq!((model.period, model.next.as_ref()), (1, Some(&committee_2)));
        assert_eq!(model.stopped, None);
        assert_eq!(model.credited, BTreeSet::from([deposit.id]));
    }
    drop(rig);

    // THE RELAY HOLDS IT ALREADY: the newest finality, and nothing else.
    let mut rig = Rig::start(&[1]);
    rig.model.borrow_mut().next = Some(committee_2.clone());
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!((n(&row_now["steps"]), n(&row_now["transactions"])), (3, 1));
    rig.bring(&deposit.hash).unwrap();
    let model = rig.model.borrow();
    assert_eq!(model.checked, ["Update", "Header", "Receipt"]);
    assert_eq!(model.named_next, [false]);
    assert_eq!(model.next.as_ref(), Some(&committee_2));
    assert_eq!(model.credited, BTreeSet::from([deposit.id]));
}

/// THE PERIOD'S OWN UPDATE IS LEFT OUT WHERE IT CANNOT BE USED, and the
/// newest finality is brought all the same:
/// - the beacon node answers none of the period the clock is in;
/// - the one it answers does not hold (its finality branch is altered);
/// - THE RELAY WOULD NOT TAKE IT: its finalized block is before the one
///   the relay holds. That is how a real network's stands (a period's
///   update is its "best" one, which is early in the period); the test
///   beacon chain's is always of its newest finality, so here an answer
///   of a moment ago is put in its place, with the relay one slot past it.
/// In each the deposit is credited by one transaction, and the relay holds
/// no next committee after it.
///
/// The fault this catches: an update published that the relay refuses
/// (the press's whole transaction is then refused, and the deposit stays
/// where it is), or a proof not made at all for want of an update that is
/// only an extra.
#[test]
fn the_periods_own_update_is_left_out_where_it_cannot_be_used() {
    let brought = |rig: &mut Rig| {
        let deposit = rig.eth_deposit();
        let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
        rig.add(&deposit.hash).unwrap();
        let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
        assert_eq!(state(&row_now), move_state::READY, "{row_now}");
        assert_eq!((n(&row_now["steps"]), n(&row_now["transactions"])), (3, 1));
        rig.bring(&deposit.hash).unwrap();
        let model = rig.model.borrow();
        assert_eq!(model.applied, [["relay", "relay", "deposit"]]);
        assert_eq!(model.checked, ["Update", "Header", "Receipt"]);
        assert_eq!(model.named_next, [false]);
        assert_eq!((model.period, &model.next), (1, &None));
        assert_eq!(model.stopped, None);
        assert_eq!(model.credited, BTreeSet::from([deposit.id]));
    };
    let period_of = |update: &Value| {
        update["data"]["attested_header"]["beacon"]["slot"]
            .as_str()
            .unwrap()
            .parse::<u64>()
            .unwrap()
            / PERIOD
    };

    // NONE OF THE PERIOD THE CLOCK IS IN.
    let mut rig = Rig::start(&[1]);
    rig.host.tamper = Some(beacon_changed(UPDATES, move |answer| {
        answer
            .as_array_mut()
            .unwrap()
            .retain(|update| period_of(update) != 1);
    }));
    brought(&mut rig);
    drop(rig);

    // ONE THAT DOES NOT HOLD.
    let mut rig = Rig::start(&[1]);
    rig.host.tamper = Some(beacon_changed(UPDATES, move |answer| {
        for update in answer.as_array_mut().unwrap() {
            if period_of(update) == 1 {
                let branch = &mut update["data"]["finality_branch"][0];
                let text = branch.as_str().unwrap().to_string();
                let last = if text.ends_with('0') { '1' } else { '0' };
                *branch = json!(format!("{}{last}", &text[..text.len() - 1]));
            }
        }
    }));
    brought(&mut rig);
    drop(rig);

    // ONE WHOSE FINALITY IS BEFORE WHAT THE RELAY HOLDS.
    let mut rig = Rig::start(&[1]);
    let earlier = rig.node.get(&format!("{UPDATES}?start_period=1&count=1"))[0].clone();
    assert_eq!(period_of(&earlier), 1);
    let slot_of = |header: &Value| {
        header["beacon"]["slot"]
            .as_str()
            .unwrap()
            .parse::<u64>()
            .unwrap()
    };
    let before = slot_of(&earlier["data"]["finalized_header"]);
    // (The relay is one slot past it; the newest finality must be past
    // the relay's: two slots of the test chain's clock on.)
    rig.model.borrow_mut().slot = before + 1;
    rig.node.clock.pass(24);
    let newest = slot_of(&rig.node.get(FINALITY)["data"]["finalized_header"]);
    assert_eq!(newest, before + 2);
    rig.host.tamper = Some(beacon_changed(UPDATES, move |answer| {
        for update in answer.as_array_mut().unwrap() {
            if period_of(update) == 1 {
                *update = earlier.clone();
            }
        }
    }));
    brought(&mut rig);
}

// ---------------------------------------------------------------------------
// WHAT IS REFUSED, AND WHAT A LYING NODE COSTS
// ---------------------------------------------------------------------------

/// A DEPOSIT OF ANOTHER VAULT'S IS REFUSED. The bridge here is bound to
/// another vault than the one the transaction paid into: by the bridge's
/// own rule for the vault's event, that transaction is no deposit of
/// this bridge's. It is said so, nothing is made of it, nothing is asked
/// about finality, and a press sends nothing. And a transaction that is
/// no deposit at all (a coin's approve) is said the same.
///
/// The fault this catches: a `Deposit` event read without holding its
/// emitter to the bridge's vault: any contract's event of that form would
/// be shown as a deposit on its way.
#[test]
fn a_deposit_of_another_vaults_is_refused() {
    let mut rig = Rig::start(&[3, 1]);
    let deposit = rig.eth_deposit();
    let other = "00000000000000000000000000000000000000aa";
    rig.model.borrow_mut().vault = other.to_string();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.asked();
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::NOTHING, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!("This transaction is no deposit into the bridge's vault (0x{other}): there is nothing to bring over.")
    );
    assert_eq!((n(&row_now["token"]), n(&row_now["units"])), (0, 0));
    assert_eq!(row_now["account"], json!(""));
    // Only the transaction's receipt was asked for: no beacon node, no
    // block, and the bridge was not asked what is credited.
    let asked = rig.asked();
    assert_eq!(outside(&asked), [format!("{NODE} POST")]);
    assert_eq!(rig.model.borrow().proving_reads, 0);
    let pressed = rig.bring(&deposit.hash).unwrap_err();
    assert!(pressed.contains("no proof is ready"), "{pressed}");
    assert!(rig.host.submitted.is_empty());
    // A read does not ask about it again: it is over.
    rig.read().unwrap();
    assert!(rig.asked().is_empty());
    // It can be taken off the list.
    rig.forget(&deposit.hash).unwrap();
    assert_eq!(moves(&mut shown, &mut rig.host)["deposits"], json!([]));

    // THE BRIDGE'S OWN VAULT, and a transaction of that block that is not
    // a deposit (the block has some: a coin's approve comes before its
    // deposit).
    rig.model.borrow_mut().vault = rig.node.vault.clone();
    rig.host.again(USER);
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let deposits: Vec<String> = rig.node.deposits().into_iter().map(|d| d.hash).collect();
    let block = rig.node.block(2);
    let plain = block["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hash| hash.as_str().unwrap()[2..].to_string())
        .find(|hash| !deposits.contains(hash))
        .expect("a transaction of block 2 that is no deposit");
    rig.add(&plain).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &plain);
    assert_eq!(state(&row_now), move_state::NOTHING, "{row_now}");
    assert!(said(&row_now).starts_with("This transaction is no deposit into the bridge's vault"));
    // What is no transaction's hash is refused before anybody is asked.
    rig.asked();
    let refused = rig.add("0x1234").unwrap_err();
    assert!(refused.contains("64 hex digits"), "{refused}");
    assert!(rig.asked().is_empty());
    assert!(rig.host.submitted.is_empty());
}

/// Every answer of the node to a request for a transaction's receipt,
/// with the receipt of the transaction at `place` of block `block`
/// changed by `change`.
fn receipts_changed(
    block: u64,
    place: u64,
    change: impl Fn(&mut Value) + 'static,
) -> Box<dyn FnMut(&Asked, Vec<u8>) -> Vec<u8>> {
    Box::new(move |_: &Asked, body: Vec<u8>| -> Vec<u8> {
        let Ok(Value::Array(mut answers)) = serde_json::from_slice::<Value>(&body) else {
            return body;
        };
        for answer in &mut answers {
            let receipt = &mut answer["result"];
            if receipt["transactionIndex"] == json!(format!("0x{place:x}"))
                && receipt["blockNumber"] == json!(format!("0x{block:x}"))
                && receipt.get("logsBloom").is_some()
            {
                change(receipt);
            }
        }
        serde_json::to_vec(&answers).unwrap()
    })
}

/// A RECEIPT WHOSE TRIE ROOT IS NOT THE HEADER'S IS NEVER PUBLISHED. Her
/// Ethereum node lies about a receipt of the deposit's block: about
/// another transaction's (the gas it used), then about the deposit's own
/// (ten times the amount, said the same way in every answer). The trie
/// built of what it answered does not have the root the block's proven
/// header names: no proof is made, the row says why, and a press sends
/// nothing. The lie cost her the read.
///
/// The fault this catches: the receipts' root not compared with the
/// header's before a proof is offered (the validator would take the
/// witness, whose root is its own, and the bridge would refuse the
/// transaction, which she would have paid for); or a deposit shown as
/// ready to bring over for an amount the chain never held.
#[test]
fn a_receipt_whose_trie_root_is_not_the_headers_is_never_published() {
    let mut rig = Rig::start(&[3, 1]);
    let deposit = rig.eth_deposit();
    let count = rig.node.block(2)["transactions"].as_array().unwrap().len() as u64;
    assert!(count >= 2, "block 2 holds {count} transactions");
    let another = (deposit.place + 1) % count;
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);

    // ANOTHER TRANSACTION'S RECEIPT, altered.
    rig.host.tamper = Some(receipts_changed(2, another, |receipt| {
        receipt["cumulativeGasUsed"] = json!("0x1");
    }));
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::FINAL, "{row_now}");
    assert!(
        said(&row_now).starts_with("Final on Ethereum. Its proof could not be made: the receipts the Ethereum node answered are not this block's: their root is "),
        "{row_now}"
    );
    assert_eq!((n(&row_now["steps"]), n(&row_now["transactions"])), (0, 0));
    let pressed = rig.bring(&deposit.hash).unwrap_err();
    assert!(pressed.contains("no proof is ready"), "{pressed}");
    assert!(rig.host.submitted.is_empty());

    // THE DEPOSIT'S OWN RECEIPT: ten times the amount, in every answer.
    rig.host.tamper = Some(receipts_changed(2, deposit.place, |receipt| {
        for log in receipt["logs"].as_array_mut().unwrap() {
            let mut data = evm::data(&log["data"]).unwrap();
            if data.len() == 128 {
                let units = u64::from_be_bytes(data[120..128].try_into().unwrap());
                data[120..128].copy_from_slice(&(units * 10).to_be_bytes());
                log["data"] = json!(evm::data_text(&data));
            }
        }
    }));
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::FINAL, "{row_now}");
    assert!(said(&row_now).contains("are not this block's"), "{row_now}");
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());
    assert!(rig.model.borrow().applied.is_empty());

    // THE NODE TELLS THE TRUTH: the same read makes the proof.
    rig.host.tamper = None;
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!(n(&row_now["units"]), deposit.units);
}

/// Sends `count` transfers of one wei from her address, each a block of
/// its own on the development node: the chain grows by that many blocks.
fn grow(rig: &mut Rig, count: u64) {
    let me = rig.host.vault.address("ethereum", &path(0));
    rig.node
        .give(&["give-eth", &format!("0x{me}"), "1000000000000000000"]);
    let sender = evm::address_bytes(&me).unwrap();
    for nonce in 0..count {
        let tx = evm::Tx {
            chain_id: 1337,
            nonce,
            tip: evm::word_of(1_000_000_000),
            max_fee: evm::word_of(100_000_000_000),
            gas: 21_000,
            to: [0x77; 20],
            value: evm::word_of(1),
            data: Vec::new(),
        };
        let digest = tx.digest();
        let signature: [u8; 64] = rig
            .host
            .vault
            .sign("ethereum", &path(0), &digest)
            .try_into()
            .unwrap();
        let parity = evm::parity(&digest, &signature, &sender).unwrap();
        let raw = tx.signed(parity, &signature);
        rig.node
            .ask("eth_sendRawTransaction", json!([evm::data_text(&raw)]));
    }
}

/// The node's answers to a request for blocks, with block `number`
/// changed by `change`.
fn block_changed(
    number: u64,
    change: impl Fn(&mut Value) + 'static,
) -> Box<dyn FnMut(&Asked, Vec<u8>) -> Vec<u8>> {
    Box::new(move |_: &Asked, body: Vec<u8>| -> Vec<u8> {
        let Ok(Value::Array(mut answers)) = serde_json::from_slice::<Value>(&body) else {
            return body;
        };
        for answer in &mut answers {
            let block = &mut answer["result"];
            if block["number"] == json!(format!("0x{number:x}")) && block.get("stateRoot").is_some()
            {
                change(block);
            }
        }
        serde_json::to_vec(&answers).unwrap()
    })
}

/// A HEADER THAT DOES NOT LINK IS REFUSED. The relay holds block 6; the
/// deposit is in block 2; the proof is the headers of blocks 5, 4, 3 and
/// 2, each the parent its child names, then the receipt. Her node answers
/// block 4 with one member altered (and still says the block's own hash):
/// the header is encoded and hashed here, it is not the parent block 5
/// names, and no proof is made. With the truth, the proof is five steps
/// in one transaction, and the model's relay takes every header under
/// its child.
///
/// The fault this catches: a header taken on the node's word (its `hash`
/// member), or not held to its child at all: the relay would refuse it
/// ("not the child's parent") in a transaction she paid for.
#[test]
fn a_header_that_does_not_link_is_refused() {
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    grow(&mut rig, 3);
    assert_eq!(rig.node.head(), 7, "the faucet's block, and three more");
    // (The relay holds block 6: somebody's proof brought it.)
    rig.model.borrow_mut().headers = vec![rig.node.held(6), rig.node.held(1)];
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);

    rig.host.tamper = Some(block_changed(4, |block| {
        block["stateRoot"] = json!(format!("0x{}", "ab".repeat(32)));
    }));
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::FINAL, "{row_now}");
    assert!(
        said(&row_now).starts_with("Final on Ethereum. Its proof could not be made: the header the Ethereum node answered for block 4 does not hash to "),
        "{row_now}"
    );
    assert_eq!(n(&row_now["steps"]), 0);
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());

    // ANOTHER BLOCK answered in its place (block 5's, whole and true).
    let five = rig.node.block(5);
    rig.host.tamper = Some(block_changed(4, move |block| *block = five.clone()));
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::FINAL, "{row_now}");
    assert!(said(&row_now).contains("does not hash to"), "{row_now}");
    assert!(rig.host.submitted.is_empty());

    // THE TRUTH: five steps, one transaction, every header under its child.
    rig.host.tamper = None;
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!((n(&row_now["steps"]), n(&row_now["transactions"])), (5, 1));
    rig.bring(&deposit.hash).unwrap();
    let model = rig.model.borrow();
    assert_eq!(
        model.applied,
        [["relay", "relay", "relay", "relay", "deposit"]]
    );
    assert_eq!(
        model
            .headers
            .iter()
            .map(|held| held.number)
            .collect::<Vec<_>>(),
        [2, 3, 4, 5, 6, 1]
    );
    assert_eq!(model.credited, BTreeSet::from([deposit.id]));
}

/// The beacon node's answers to a GET whose path begins with `route`,
/// changed by `change`.
fn beacon_changed(
    route: &'static str,
    change: impl Fn(&mut Value) + 'static,
) -> Box<dyn FnMut(&Asked, Vec<u8>) -> Vec<u8>> {
    Box::new(move |asked: &Asked, body: Vec<u8>| -> Vec<u8> {
        if !asked.path.starts_with(route) {
            return body;
        }
        let mut answer: Value = serde_json::from_slice(&body).unwrap();
        change(&mut answer);
        serde_json::to_vec(&answer).unwrap()
    })
}

/// A WITNESS THAT FAILS ITS CHECK IS NEVER OFFERED. Her beacon node lies:
/// - about the finality branch (the finalized block is not part of the
///   state the committee signed): the check on this device fails, no
///   proof is made, nothing is sent;
/// - about the committee (another network's, or made up): the update is
///   not signed by the committee THE RELAY holds for that period, which
///   was read from the chain and not from the beacon node: not offered;
/// - about the SIGNATURE ALONE: this device does not check it (no BLS in
///   the plugin, by the brief), so a proof is made and the press sends
///   it. The validator refuses the transaction before any action runs:
///   nothing is published, the row says so, and nothing is credited.
///   THAT IS THE ONE LIE THAT REACHES THE CHAIN.
///
/// The fault this catches: a finality update offered without its
/// branches checked, or held to a committee the beacon node itself named.
#[test]
fn a_witness_that_fails_its_check_is_never_offered() {
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let flipped = |text: &Value| {
        let text = text.as_str().unwrap();
        let last = if text.ends_with('0') { '1' } else { '0' };
        json!(format!("{}{last}", &text[..text.len() - 1]))
    };

    // THE FINALITY BRANCH.
    rig.host.tamper = Some(beacon_changed(FINALITY, move |answer| {
        let branch = &mut answer["data"]["finality_branch"][0];
        *branch = flipped(branch);
    }));
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::IN_BLOCK, "{row_now}");
    assert!(
        said(&row_now).starts_with(&format!(
            "In Ethereum block 2. {BEACON}'s finality update does not hold: "
        )),
        "{row_now}"
    );
    assert_eq!(n(&row_now["steps"]), 0);
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());

    // THE COMMITTEE: the update of the period before names another.
    rig.host.tamper = Some(beacon_changed(UPDATES, move |answer| {
        let key = &mut answer[0]["data"]["next_sync_committee"]["aggregate_pubkey"];
        *key = flipped(key);
    }));
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::IN_BLOCK, "{row_now}");
    assert!(
        said(&row_now).contains("is not one the relay takes: it is signed by another committee than the relay holds for that period"),
        "{row_now}"
    );
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());

    // THE EXECUTION BLOCK under the finalized header: another number.
    rig.host.tamper = Some(beacon_changed(FINALITY, |answer| {
        answer["data"]["finalized_header"]["execution"]["block_number"] = json!("4");
    }));
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::IN_BLOCK, "{row_now}");
    assert!(
        said(&row_now).contains("finality update does not hold"),
        "{row_now}"
    );
    assert!(rig.host.submitted.is_empty());

    // THE SIGNATURE ALONE: not checked on this device. (Of the newest
    // finality and of every period's update: the one that is published is
    // the period's own, which names the next committee.)
    rig.host.tamper = Some(beacon_changed(ROUTES, move |answer| {
        let signed = |data: &mut Value| {
            let signature = &mut data["sync_aggregate"]["sync_committee_signature"];
            *signature = flipped(signature);
        };
        match answer.as_array_mut() {
            Some(updates) => updates
                .iter_mut()
                .for_each(|update| signed(&mut update["data"])),
            None => signed(&mut answer["data"]),
        }
    }));
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    // (What the node refused it with is this test's model's own text:
    // held here is that the plugin passes the node's words on, between
    // which transaction it was and that nothing was published.)
    let pressed = rig.bring(&deposit.hash).unwrap_err();
    assert!(
        pressed.contains("transaction 1 of 1: ")
            && pressed.contains("Ethereum evidence refused")
            && pressed.ends_with("nothing was published"),
        "{pressed}"
    );
    // The validator refused it whole: no action ran.
    assert_eq!(rig.host.submitted.len(), 1);
    {
        let model = rig.model.borrow();
        assert!(model.applied.is_empty() && model.credited.is_empty());
        assert_eq!(model.headers.len(), 1);
    }
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::FINAL, "{row_now}");
    assert!(
        said(&row_now)
            .starts_with("Final on Ethereum. Bringing it over stopped at transaction 1 of 1: ")
            && said(&row_now).ends_with("nothing was published. Read again."),
        "{row_now}"
    );
    assert_eq!(
        n(&row_now["steps"]),
        0,
        "the proof that was refused is gone"
    );

    // THE TRUTH: the same deposit is proven and credited.
    rig.host.tamper = None;
    rig.read().unwrap();
    rig.bring(&deposit.hash).unwrap();
    assert_eq!(rig.model.borrow().credited, BTreeSet::from([deposit.id]));
}

/// AN ANSWER LONGER THAN A CLIENT TAKES (1 MiB of an outside host's
/// answer, `host::OUTSIDE_CAP`). A block's receipts are asked for a batch
/// at a time; where a batch's answer is refused as too long, the same is
/// asked in two halves, down to one receipt; and A BLOCK WITH ONE RECEIPT
/// THAT ALONE IS TOO LONG CANNOT BE PROVEN FROM AN APP: the row says so,
/// in words, and names the way that is left.
///
/// (The node's answers are made long by blank space, which changes
/// nothing they say: the limit is on bytes.)
///
/// The fault this catches: a deposit in a large block said to be
/// unprovable when smaller requests would do; a refusal that says the
/// node is "not answering"; no words at all.
#[test]
fn an_answer_too_long_is_asked_in_parts_and_one_receipt_too_long_is_said() {
    let mut rig = Rig::start(&[3, 1]);
    let deposit = rig.eth_deposit();
    let hashes: Vec<String> = rig.node.block(2)["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hash| hash.as_str().unwrap().to_string())
        .collect();
    assert!(
        hashes.len() >= 3,
        "block 2 holds {} transactions",
        hashes.len()
    );
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let padded = |body: Vec<u8>| {
        let mut long = body;
        long.resize(long.len() + host::OUTSIDE_CAP, b' ');
        long
    };
    let receipts_asked = |asked: &Asked| {
        String::from_utf8_lossy(&asked.body)
            .matches("eth_getTransactionReceipt")
            .count()
    };

    // A BATCH OF MORE THAN TWO RECEIPTS is too long; of two or one, not.
    rig.host.tamper = Some(Box::new(move |asked: &Asked, body: Vec<u8>| -> Vec<u8> {
        match receipts_asked(asked) > 2 {
            true => padded(body),
            false => body,
        }
    }));
    rig.asked();
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    let asked = rig.asked();
    let batches: Vec<usize> = asked
        .iter()
        .map(receipts_asked)
        .filter(|n| *n > 0)
        .collect();
    // The deposit's own receipt first (the read's), the block's receipts
    // at once (refused), and then the same in halves, and those in halves
    // where they are refused too: every receipt is had in a part of two
    // at most.
    assert_eq!(batches[..2], [1, hashes.len()], "{batches:?}");
    assert_eq!(
        batches[2..].iter().filter(|n| **n <= 2).sum::<usize>(),
        hashes.len(),
        "{batches:?}"
    );
    // (And it is the node's answer that was too long: the node is there.)
    assert_eq!(moves(&mut shown, &mut rig.host)["said"], json!(""));
    rig.forget(&deposit.hash).unwrap();

    // ONE RECEIPT OF THE BLOCK (another transaction's) is too long alone.
    let other = hashes
        .iter()
        .find(|hash| !hash[2..].eq_ignore_ascii_case(&deposit.hash))
        .unwrap()
        .clone();
    rig.host.tamper = Some(Box::new(move |asked: &Asked, body: Vec<u8>| -> Vec<u8> {
        match String::from_utf8_lossy(&asked.body).contains(&other) {
            true => padded(body),
            false => body,
        }
    }));
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::FINAL, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!(
            "Final on Ethereum. Its proof could not be made: One receipt of Ethereum block 2 (which holds {} transactions) is more than an app can be answered at once (1048576 bytes): this deposit cannot be proven from an app today. A relayer can bring it over.",
            hashes.len()
        )
    );
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());
}

/// TOO FAR BACK FOR ONE PROOF. The relay holds a block 139 blocks after
/// the deposit's: one proof walks back 128 headers, so the first press
/// leaves the relay 11 blocks short, and says so; a read and a second
/// press end at the deposit. Each transaction carries at most eight
/// pieces of evidence (a host's bound), and the model's relay, which
/// keeps 32 headers, takes every one of the 139 under its child.
///
/// The fault this catches: more evidence in a transaction than a host
/// takes; a walk that counts on a header the relay has since let go of; a
/// credit claimed after the first press.
#[test]
fn a_deposit_too_far_back_for_one_proof_takes_a_second_press() {
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    grow(&mut rig, 137);
    let head = rig.node.head();
    assert_eq!(head, 141);
    rig.model.borrow_mut().headers = vec![rig.node.held(head), rig.node.held(1)];
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!(
        (
            n(&row_now["steps"]),
            n(&row_now["transactions"]),
            n(&row_now["short"])
        ),
        (128, 16, 11)
    );
    assert_eq!(
        said(&row_now),
        "Final on Ethereum, and further back than one proof reaches (128 blocks). Bring it over sends 128 proof steps in 16 transactions of this network. The relay is then 11 blocks short of the deposit's: read again and press again."
    );
    let ids = rig.bring(&deposit.hash).unwrap();
    assert_eq!(ids.len(), 16);
    assert!(rig
        .host
        .submitted
        .iter()
        .all(|transaction| transaction.evidence.len() == 8));
    assert!(rig.model.borrow().credited.is_empty());
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::FINAL, "{row_now}");
    assert_eq!(
        said(&row_now),
        "Final on Ethereum. The relay is now 11 blocks short of the deposit's: read again and press again."
    );
    // The relay keeps 32: the lowest it took are the ones it holds.
    assert_eq!(
        rig.model
            .borrow()
            .headers
            .iter()
            .map(|held| held.number)
            .min(),
        Some(13)
    );

    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!(
        (
            n(&row_now["steps"]),
            n(&row_now["transactions"]),
            n(&row_now["short"])
        ),
        (12, 2, 0)
    );
    rig.bring(&deposit.hash).unwrap();
    let model = rig.model.borrow();
    assert_eq!(model.applied.len(), 18);
    assert_eq!(model.credited, BTreeSet::from([deposit.id]));
    assert_eq!(model.stopped, None);
}

/// THE RELAY MOVED ON between the read and the press (somebody else's
/// proof, or its headers made way): the proof was made for the relay as
/// it was, so the press sends nothing and says so; a read makes it anew.
/// What the relay holds at the press is its own plugin's live answer: no
/// node is asked for it.
///
/// The fault this catches: a proof published against a relay that no
/// longer holds what its first step stands on: a refused transaction.
#[test]
fn a_proof_made_for_a_relay_that_moved_on_is_not_sent() {
    let mut rig = Rig::start(&[3, 1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &deposit.hash)),
        move_state::READY
    );
    // Block 3 made way at the relay; its plugin says so.
    rig.model.borrow_mut().headers.remove(0);
    rig.host.relay_says();
    rig.host.pump();
    rig.asked();
    let pressed = rig.bring(&deposit.hash).unwrap_err();
    assert_eq!(
        pressed,
        "the relay has moved on since this proof was made: nothing was sent. Read again."
    );
    assert!(rig.host.submitted.is_empty());
    assert!(rig.asked().is_empty());
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::FINAL, "{row_now}");
    assert!(
        said(&row_now).contains("The relay has moved on"),
        "{row_now}"
    );
    // A read: the proof is made anew, through finality now.
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!(n(&row_now["steps"]), 3);
    rig.bring(&deposit.hash).unwrap();
    assert_eq!(rig.model.borrow().credited, BTreeSet::from([deposit.id]));
}

// ---------------------------------------------------------------------------
// CREDITED: WHOSE WORD IT IS
// ---------------------------------------------------------------------------

/// The bridge's own event of a deposit of ETH credited to `owner`, as a
/// subscriber is sent it.
fn credited_said(owner: &str, id: u64, units: u64) -> Vec<u8> {
    event(ethbridge::ui::BridgeUi::Credited {
        owner: account(owner),
        id,
        token: ETH_TOKEN,
        amount: units,
        credited: units - units / 1000,
        fee: units / 1000,
        bounty: units / 2000,
        publisher: account("publisher"),
        block: [0xe5; 32],
        time: 1_700_000_600,
    })
}

/// A DEPOSIT THE BRIDGE SAYS IT CREDITED SAYS SO AT ONCE, whoever brought
/// it over (her other device, a relayer): by the bridge's own event to
/// her account, with nothing read and nobody asked. Nothing is offered to
/// be brought over any more, and a press that raced that word sends
/// nothing.
///
/// The faults this catches: a deposit already credited still offered
/// ("proof ready") until she reads, and a press then spending a
/// transaction on the chain's refusal; another deposit's credit, or
/// another account's, taken for this one.
#[test]
fn a_deposit_the_bridge_says_it_credited_says_so_at_once_and_is_not_proven_again() {
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &deposit.hash)),
        move_state::READY
    );
    rig.asked();
    let reads = rig.model.borrow().proving_reads;
    let followed = subscription();
    block(followed, 40, vec![]);
    rig.host.pump();

    // ANOTHER DEPOSIT OF HERS, and this number credited to another
    // account: her row is as it was.
    block(
        followed,
        41,
        vec![
            credited_said(USER, deposit.id + 1, 5000),
            credited_said("bobjones", deposit.id, deposit.units),
        ],
    );
    rig.host.pump();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!(n(&row_now["steps"]), 3);

    // HERS: credited, by the bridge's word alone.
    block(
        followed,
        42,
        vec![credited_said(USER, deposit.id, deposit.units)],
    );
    rig.host.pump();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::CREDITED, "{row_now}");
    assert_eq!(said(&row_now), "Credited.");
    assert_eq!(
        (
            n(&row_now["steps"]),
            n(&row_now["transactions"]),
            n(&row_now["short"])
        ),
        (0, 0, 0)
    );
    assert!(rig.asked().is_empty(), "somebody was asked");
    assert_eq!(
        rig.model.borrow().proving_reads,
        reads,
        "the bridge was read"
    );

    // A PRESS THAT RACED THAT WORD sends nothing.
    let pressed = rig.bring(&deposit.hash).unwrap_err();
    assert_eq!(
        pressed,
        "the bridge has credited it already: nothing was sent"
    );
    assert!(rig.host.submitted.is_empty());
    assert!(rig.asked().is_empty());
}

/// "CREDITED." IS SAID ONLY OF A RECEIPT PROVEN ON THIS DEVICE. The
/// bridge says which of the vault's deposits it has credited; that a
/// transaction made one of them is her Ethereum node's word until the
/// receipt is proven here. Somebody else brought her deposit over: a read
/// proves its receipt, says credited, and publishes nothing. A node that
/// answers her transaction with a receipt naming ANOTHER deposit, one the
/// bridge has credited, is not believed: the row says whose word it is,
/// and does not say credited.
///
/// The fault this catches: a deposit shown as credited on a stranger's
/// word (she stops looking after a deposit that nobody brought over).
#[test]
fn credited_is_said_only_of_a_receipt_proven_here() {
    // SOMEBODY ELSE BROUGHT IT OVER.
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    rig.model.borrow_mut().credited.insert(deposit.id);
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.asked();
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::CREDITED, "{row_now}");
    assert_eq!(said(&row_now), "Credited.");
    assert_eq!(n(&row_now["steps"]), 0);
    // (Proven: her beacon node was asked for the finality it stands on.)
    let asked = outside(&rig.asked());
    assert!(
        asked.contains(&format!("{BEACON} GET {FINALITY}")),
        "{asked:?}"
    );
    let pressed = rig.bring(&deposit.hash).unwrap_err();
    assert!(pressed.contains("no proof is ready"), "{pressed}");
    assert!(rig.host.submitted.is_empty());

    // A NODE THAT NAMES A CREDITED DEPOSIT FOR HER TRANSACTION.
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    let other = deposit.id + 76;
    rig.model.borrow_mut().credited.insert(other);
    rig.host.tamper = Some(receipts_changed(
        deposit.block,
        deposit.place,
        move |receipt| {
            for log in receipt["logs"].as_array_mut().unwrap() {
                let mut data = evm::data(&log["data"]).unwrap();
                if data.len() == 128 {
                    data[24..32].copy_from_slice(&other.to_be_bytes());
                    log["data"] = json!(evm::data_text(&data));
                }
            }
        },
    ));
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::NOTHING, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!(
            "As {} says, this transaction made the vault's deposit {other}, which the bridge has credited: there is nothing to bring over. That it made it is not checked on this device.",
            NODE
        )
    );
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());

    // TOO FAR BACK TO PROVE IN ONE READ, and somebody else brought it
    // over meanwhile. Its receipt is not proven here (the steps end short
    // of its block): that her transaction made the deposit of this number
    // is still her node's word. The bridge saying it credited a deposit
    // of that number is therefore said of no row, and hers is as it was;
    // a read then says whose word it is.
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    grow(&mut rig, 137);
    let head = rig.node.head();
    rig.model.borrow_mut().headers = vec![rig.node.held(head), rig.node.held(1)];
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let before = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&before), move_state::READY, "{before}");
    assert_eq!(n(&before["short"]), 11);
    rig.model.borrow_mut().credited.insert(deposit.id);
    let followed = subscription();
    block(followed, 40, vec![]);
    rig.host.pump();
    block(
        followed,
        41,
        vec![credited_said(USER, deposit.id, deposit.units)],
    );
    rig.host.pump();
    assert_eq!(
        row(&mut shown, &mut rig.host, &deposit.hash),
        before,
        "a row said credited on her node's word"
    );
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::NOTHING, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!(
            "As {} says, this transaction made the vault's deposit {}, which the bridge has credited: there is nothing to bring over. That it made it is not checked on this device.",
            NODE, deposit.id
        )
    );
    assert!(rig.host.submitted.is_empty());
}

/// A node that lies in ONE answer only: the receipt a read asks for by
/// the transaction's hash (its first question, the one that also asks the
/// network's id, which is answered as text) is changed, once; the
/// receipts of the block, which a proof is built of, are the true ones.
/// Answers the lie, and how many times it was told.
#[allow(clippy::type_complexity)]
fn the_receipt_asked_for_by_its_hash_changed(
    change: impl Fn(&mut Value) + 'static,
) -> (Box<dyn FnMut(&Asked, Vec<u8>) -> Vec<u8>>, Rc<RefCell<u32>>) {
    let lied = Rc::new(RefCell::new(0u32));
    let count = lied.clone();
    let lie = Box::new(move |_: &Asked, body: Vec<u8>| -> Vec<u8> {
        let Ok(Value::Array(mut answers)) = serde_json::from_slice::<Value>(&body) else {
            return body;
        };
        if *count.borrow() > 0 || !answers.iter().any(|answer| answer["result"].is_string()) {
            return body;
        }
        for answer in &mut answers {
            let receipt = &mut answer["result"];
            if receipt.get("logsBloom").is_some() {
                change(receipt);
                *count.borrow_mut() += 1;
            }
        }
        serde_json::to_vec(&answers).unwrap()
    });
    (lie, lied)
}

/// OF A TRANSACTION'S DEPOSITS, THOSE THE BRIDGE HAS CREDITED ARE LEFT OUT
/// OF THE PROOF, and the row says that the transaction made more than the
/// one it shows. (No transaction of the development node makes two
/// deposits. Here her node names a second one for her transaction, in
/// the one answer no proof is built of, and the bridge has credited a
/// deposit of that number: the proof is of her own deposit alone, which
/// is the true one, and the press credits it.)
///
/// The faults this catches: a proof made of a deposit the bridge has
/// credited (it would be refused, at her cost, and her own with it); a
/// row that shows one deposit and brings over several with no word of it.
#[test]
fn of_a_transactions_deposits_those_the_bridge_credited_are_left_out_of_the_proof() {
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    let other = deposit.id + 76;
    rig.model.borrow_mut().credited.insert(other);
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let (lie, lied) = the_receipt_asked_for_by_its_hash_changed(move |receipt| {
        let logs = receipt["logs"].as_array_mut().unwrap();
        let hers = logs
            .iter()
            .position(|log| evm::data(&log["data"]).is_some_and(|data| data.len() == 128))
            .expect("the vault's event");
        let mut second = logs[hers].clone();
        let mut data = evm::data(&second["data"]).unwrap();
        data[24..32].copy_from_slice(&other.to_be_bytes());
        second["data"] = json!(evm::data_text(&data));
        logs.push(second);
    });
    rig.host.tamper = Some(lie);
    rig.add(&deposit.hash).unwrap();
    assert_eq!(*lied.borrow(), 1, "the lie was told once");
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!(
        said(&row_now),
        "Final on Ethereum, and its proof is checked on this device. Bring it over sends 3 proof steps in 1 transaction of this network. This transaction made 2 deposits: the row shows its first, and the press brings over each one the bridge has not credited yet."
    );
    // The press: her own deposit, and nothing of the other.
    let checked = rig.model.borrow().checked.len();
    rig.bring(&deposit.hash).unwrap();
    {
        let model = rig.model.borrow();
        assert_eq!(model.credited, BTreeSet::from([deposit.id, other]));
        assert_eq!(
            model.checked[checked..]
                .iter()
                .filter(|kind| **kind == "Receipt")
                .count(),
            1,
            "{:?}",
            &model.checked[checked..]
        );
    }
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::CREDITED, "{row_now}");
}

/// WHAT A ROW SHOWS OF A DEPOSIT IS HELD TO THE LOG THAT IS PROVEN. Her
/// node lies in ONE answer only: the receipt it is asked for by the
/// transaction's hash says ten times the amount, and the receipts of the
/// block, which the trie is built of, are the true ones. The trie has the
/// header's root and the receipt is proven: and what is proven is not
/// what was shown, so no proof is offered.
///
/// The fault this catches: a row that says "proof ready, checked on this
/// device" of an amount (or an account, or a coin) that no proof holds.
#[test]
fn what_is_shown_of_a_deposit_is_held_to_the_log_that_is_proven() {
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let (lie, lied) = the_receipt_asked_for_by_its_hash_changed(|receipt| {
        for log in receipt["logs"].as_array_mut().unwrap() {
            let mut data = evm::data(&log["data"]).unwrap();
            if data.len() == 128 {
                let units = u64::from_be_bytes(data[120..128].try_into().unwrap());
                data[120..128].copy_from_slice(&(units * 10).to_be_bytes());
                log["data"] = json!(evm::data_text(&data));
            }
        }
    });
    rig.host.tamper = Some(lie);
    rig.add(&deposit.hash).unwrap();
    assert_eq!(*lied.borrow(), 1, "the lie was told once");
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::FINAL, "{row_now}");
    assert!(
        said(&row_now).starts_with("Final on Ethereum. Its proof could not be made: ")
            && said(&row_now).contains("what is proven is another deposit than the one shown"),
        "{row_now}"
    );
    assert_eq!((n(&row_now["steps"]), n(&row_now["transactions"])), (0, 0));
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());
}

/// A STOPPED RELAY IS SAID, AND NOTHING IS SENT TO IT. The relay stops
/// (its own app says so) after a proof was made: the press sends nothing
/// and says why; a read says it of the deposit, and offers nothing.
///
/// The fault this catches: a proof published to a relay that takes
/// nothing (a refused transaction), or a stopped relay said as "moved
/// on", which a read would then seem to mend.
#[test]
fn a_stopped_relay_is_said_and_nothing_is_sent_to_it() {
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &deposit.hash)),
        move_state::READY
    );
    rig.model.borrow_mut().stopped = Some("its committee is unknown".to_string());
    rig.host.relay_says();
    rig.host.pump();
    rig.asked();
    let pressed = rig.bring(&deposit.hash).unwrap_err();
    assert_eq!(pressed, "the Ethereum relay is stopped: nothing was sent");
    assert!(rig.host.submitted.is_empty());
    assert!(rig.asked().is_empty());
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::FINAL, "{row_now}");
    assert_eq!(
        said(&row_now),
        "Final on Ethereum. The Ethereum relay is stopped, so nothing was sent. Read again."
    );
    // A read: it is said of the deposit, and nothing is offered.
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(n(&row_now["steps"]), 0, "{row_now}");
    assert!(
        said(&row_now).ends_with(
            "The Ethereum relay is stopped: nothing can be brought over until it is set up anew."
        ),
        "{row_now}"
    );
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());
}

// ---------------------------------------------------------------------------
// WHAT AN OUTSIDE NODE ANSWERS THAT CANNOT BE USED
// ---------------------------------------------------------------------------

/// WHAT HER ETHEREUM NODE ANSWERS THAT CANNOT BE READ IS SAID OF THE NODE.
/// A receipt whose block's hash is a byte short, whose status is neither
/// failed nor succeeded, or that names no place in its block: the read
/// says so of her node, and what was read before is still shown. A block
/// of the walk back that her node does not have: no proof, and why.
///
/// The fault this catches: a part of the node's answer used as it came
/// (a block's hash of another length compared with a header's; a status
/// of 2 taken for success), or a block that is not there read as a header
/// that does not link.
#[test]
fn what_her_ethereum_node_answers_that_cannot_be_read_is_said_of_it() {
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let ready = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&ready), move_state::READY, "{ready}");
    #[allow(clippy::type_complexity)]
    let lies: Vec<(&str, Box<dyn Fn(&mut Value)>)> = vec![
        (
            "a block's hash of 31 bytes",
            Box::new(|r| r["blockHash"] = json!(format!("0x{}", "11".repeat(31)))),
        ),
        ("a status of 2", Box::new(|r| r["status"] = json!("0x2"))),
        ("no status", Box::new(|r| r["status"] = json!(null))),
        (
            "no place in its block",
            Box::new(|r| r["transactionIndex"] = json!(null)),
        ),
        (
            "a block's number that is none",
            Box::new(|r| r["blockNumber"] = json!("latest")),
        ),
    ];
    for (what, lie) in lies {
        let (lie, lied) = the_receipt_asked_for_by_its_hash_changed(lie);
        rig.host.tamper = Some(lie);
        rig.read().unwrap();
        assert_eq!(*lied.borrow(), 1, "{what}");
        let all = moves(&mut shown, &mut rig.host);
        assert_eq!(
            all["said"],
            json!(format!(
                "{NODE} is not answering: its receipt of a transaction cannot be read."
            )),
            "{what}"
        );
        assert_eq!(
            row(&mut shown, &mut rig.host, &deposit.hash),
            ready,
            "{what}"
        );
    }

    // A BLOCK OF THE WALK BACK THAT HER NODE DOES NOT HAVE.
    rig.host.tamper = Some(block_changed(deposit.block, |block| *block = Value::Null));
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::FINAL, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!(
            "Final on Ethereum. Its proof could not be made: {NODE} does not have Ethereum block {}",
            deposit.block
        )
    );
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());

    // A TRANSACTION THAT FAILED IN ITS BLOCK (her node's word of a deposit
    // she named: of one this wallet sent, see the move in).
    let (lie, _) = the_receipt_asked_for_by_its_hash_changed(|r| r["status"] = json!("0x0"));
    rig.host.tamper = Some(lie);
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::NOTHING, "{row_now}");
    assert_eq!(
        said(&row_now),
        "This transaction failed in its block: nothing was deposited."
    );
}

/// A DEPOSIT OF A COIN THE BRIDGE DOES NOT HAVE HERE is nothing to bring
/// over, and said so with the coin's contract; and a bridge whose vault
/// cannot be read is said of the read.
///
/// The fault this catches: a proof made, and paid for, of a deposit the
/// bridge refuses ("unknown coin").
#[test]
fn a_deposit_of_a_coin_the_bridge_does_not_have_is_nothing_to_bring_over() {
    let mut rig = Rig::start(&[1]);
    let coin = rig
        .node
        .deposits()
        .into_iter()
        .find(|deposit| deposit.coin != ZEROS)
        .expect("the evidence's deposit of a coin");
    rig.model
        .borrow_mut()
        .coins
        .retain(|held| held.1 != coin.coin);
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&coin.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &coin.hash);
    assert_eq!(state(&row_now), move_state::NOTHING, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!(
            "This deposit is of a coin the bridge does not have here (0x{}).",
            coin.coin
        )
    );
    assert!(rig.bring(&coin.hash).is_err());
    assert!(rig.host.submitted.is_empty());

    // A VAULT THAT CANNOT BE READ.
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    rig.model.borrow_mut().vault = "12".to_string();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let all = moves(&mut shown, &mut rig.host);
    assert_eq!(all["said"], json!("The bridge names no vault."), "{all}");
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &deposit.hash)),
        move_state::SENT
    );
}

/// WHAT HER BEACON NODE ANSWERS THAT CANNOT BE USED IS SAID OF IT, on the
/// row and in the list of beacon nodes, and nothing is offered: a newest
/// finality that cannot be read; one of a period the relay has left
/// already; one further on than the relay takes; updates that are no
/// list; and no update of a period the relay has to be brought through.
///
/// The fault this catches: a beacon node's answer used without its form
/// held, or a committee taken from an update that was never answered.
#[test]
fn what_her_beacon_node_answers_that_cannot_be_used_is_said_of_it() {
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let mut beacons = Shown::open(&mut rig.host, 2, BEACONS_QUERY);
    let in_block = format!(
        "In Ethereum block {}. {BEACON} is not answering: ",
        deposit.block
    );
    let mut refused = |rig: &mut Rig, what: &str, why: &str| {
        rig.read().unwrap();
        let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
        assert_eq!(state(&row_now), move_state::IN_BLOCK, "{what}: {row_now}");
        match why.is_empty() {
            true => assert!(said(&row_now).starts_with(&in_block), "{what}: {row_now}"),
            false => assert_eq!(said(&row_now), format!("{in_block}{why}."), "{what}"),
        }
        let listed = beacon_shown(&mut beacons, &mut rig.host);
        assert_eq!(listed["answering"], json!(false), "{what}: {listed}");
        assert!(rig.bring(&deposit.hash).is_err(), "{what}");
        assert!(rig.host.submitted.is_empty(), "{what}");
    };
    rig.host.tamper = Some(beacon_changed(FINALITY, |answer| {
        answer.as_object_mut().unwrap().remove("data");
    }));
    rig.add(&deposit.hash).unwrap();
    refused(&mut rig, "a finality with no data", "");

    // A FINALITY OF A PERIOD THE RELAY HAS LEFT.
    rig.host.tamper = None;
    let period = rig.model.borrow().period;
    rig.model.borrow_mut().period = period + 1;
    refused(
        &mut rig,
        "a finality behind the relay",
        &format!(
            "its newest finality is of period {period}, and the relay is in period {} already",
            period + 1
        ),
    );
    rig.model.borrow_mut().period = period;

    // ONE FURTHER ON THAN THE RELAY TAKES: eight periods; and seven, which
    // the relay may take, and for which the periods between are asked.
    let later = |periods: u64| {
        beacon_changed(FINALITY, move |answer| {
            let slot: u64 = answer["data"]["signature_slot"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap();
            answer["data"]["signature_slot"] = json!((slot + periods * PERIOD).to_string());
        })
    };
    rig.host.tamper = Some(later(8));
    rig.asked();
    refused(
        &mut rig,
        "a finality eight periods on",
        "its newest finality is 8 sync-committee periods after the relay's: more than the relay takes",
    );
    let asked = outside(&rig.asked());
    assert!(!asked.iter().any(|one| one.contains(UPDATES)), "{asked:?}");
    rig.host.tamper = Some(later(7));
    refused(
        &mut rig,
        "no update of a period between",
        &format!("it answered no update of period {}", period + 1),
    );
    let asked = outside(&rig.asked());
    assert!(
        asked.contains(&format!(
            "{BEACON} GET {UPDATES}?start_period={}&count=9",
            period - 1
        )),
        "{asked:?}"
    );

    // UPDATES THAT ARE NO LIST.
    rig.host.tamper = Some(beacon_changed(UPDATES, |answer| *answer = json!({})));
    refused(
        &mut rig,
        "updates that are no list",
        "its updates are not a list",
    );

    // And with the truth, the proof is made.
    rig.host.tamper = None;
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!(
        beacon_shown(&mut beacons, &mut rig.host)["answering"],
        json!(true)
    );
}

/// AN UPDATE OF A PERIOD ON THE WAY THAT DOES NOT HOLD, OR THAT THE RELAY
/// WOULD NOT TAKE, IS NOT OFFERED. The relay is a period behind: its own
/// period's update goes first. Her beacon node answers that update with
/// its finality branch altered (it does not hold), and then names another
/// committee for the relay's period (the relay holds that committee's
/// root, read from the chain: an update signed by another is not one it
/// takes).
///
/// The fault this catches: only the newest finality checked, and what is
/// published before it taken on the beacon node's word: the first
/// transaction of the two refused, and paid for.
#[test]
fn an_update_on_the_way_that_does_not_hold_is_not_offered() {
    let mut rig = Rig::at(2 * PERIOD + 900, 2 * PERIOD - 100, &[1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let of_period = |answer: &mut Value, period: u64| -> Option<usize> {
        answer.as_array()?.iter().position(|update| {
            update["data"]["attested_header"]["beacon"]["slot"]
                .as_str()
                .and_then(|slot| slot.parse::<u64>().ok())
                .is_some_and(|slot| slot / PERIOD == period)
        })
    };
    rig.host.tamper = Some(beacon_changed(UPDATES, move |answer| {
        let at = of_period(answer, 1).expect("the update of period 1");
        answer[at]["data"]["finality_branch"][0] = json!(format!("0x{}", "11".repeat(32)));
    }));
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::IN_BLOCK, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!(
            "In Ethereum block {}. {BEACON}'s finality update does not hold: Merkle branch mismatch.",
            deposit.block
        )
    );
    assert!(rig.bring(&deposit.hash).is_err());

    // ANOTHER COMMITTEE NAMED FOR THE RELAY'S PERIOD: the update of the
    // period before is where a beacon node names it.
    rig.host.tamper = Some(beacon_changed(UPDATES, move |answer| {
        let at = of_period(answer, 0).expect("the update of period 0");
        // (Its first member is another key: the committee's own
        // aggregate, which is a key and is not that member's.)
        let named = &mut answer[at]["data"]["next_sync_committee"];
        assert_ne!(named["pubkeys"][0], named["aggregate_pubkey"]);
        named["pubkeys"][0] = named["aggregate_pubkey"].clone();
    }));
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::IN_BLOCK, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!(
            "In Ethereum block {}. {BEACON}'s finality update is not one the relay takes: it is signed by another committee than the relay holds for that period: the beacon node is of another network, or does not tell the truth.",
            deposit.block
        )
    );
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());
}

/// WHAT THE BRIDGE ANSWERS THAT CANNOT BE READ IS SAID OF THE READ, and
/// what was read before is still shown: an answer of fewer deposits than
/// it was asked about, a relay whose network is no JSON, a refusal.
///
/// The fault this catches: an answer of another length read by place (a
/// deposit taken for uncredited that was never answered for).
#[test]
fn what_the_bridge_answers_that_cannot_be_read_is_said_of_the_read() {
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let ready = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&ready), move_state::READY, "{ready}");
    for (garbled, words) in [
        ("short", "the bridge's answer could not be read."),
        ("network", "the relay's network could not be read."),
        ("refuses", "The bridge could not be read: "),
    ] {
        rig.model.borrow_mut().garbled = garbled;
        rig.read().unwrap();
        let all = moves(&mut shown, &mut rig.host);
        let read_said = all["said"].as_str().unwrap();
        match garbled {
            "refuses" => assert!(
                read_said.starts_with(words)
                    && read_said.contains("the query service is not there"),
                "{read_said}"
            ),
            _ => assert_eq!(read_said, words, "{garbled}"),
        }
        assert_eq!(
            row(&mut shown, &mut rig.host, &deposit.hash),
            ready,
            "{garbled}"
        );
    }
    rig.model.borrow_mut().garbled = "";
    rig.read().unwrap();
    assert_eq!(moves(&mut shown, &mut rig.host)["said"], json!(""));
}

/// EVERY DEPOSIT OF A READ IS ASKED ABOUT, 32 AT A TIME (the bridge's
/// query service says of at most 32 whether it credited them), and A
/// TRANSACTION THAT MADE MORE THAN 32 IS NOT BROUGHT OVER FROM AN APP.
/// (No transaction of the development node makes two deposits: her node
/// names more for hers, in the one answer no proof is built of.)
/// - 33 for one transaction: its row says so, the bridge is not asked,
///   and her other deposit in the same read has its proof;
/// - 20 for each of two, 19 of each credited: 40 deposits are asked about
///   in two reads, each row's proof is of her own deposit alone, and the
///   press credits it.
///
/// The fault this catches: deposits beyond the 32nd taken for uncredited
/// without being asked about (a proof of one the bridge has credited is
/// refused, at her cost); or all of them asked about at once, which the
/// query service refuses, so that one transaction of many deposits stops
/// every other deposit's read.
#[test]
fn every_deposit_of_a_read_is_asked_about_and_a_transaction_of_too_many_is_said() {
    let mut rig = Rig::start(&[1]);
    let all = rig.node.deposits();
    let first = all[0].clone();
    let second = all
        .iter()
        .find(|deposit| deposit.hash != first.hash)
        .expect("a second deposit of the evidence's")
        .clone();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&first.hash).unwrap();
    rig.add(&second.hash).unwrap();
    for deposit in [&first, &second] {
        let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
        assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    }
    // Her node names `more` further deposits for the transaction `of`
    // (every transaction where `of` is empty): the numbers a thousand
    // times its own, and on.
    let named = |of: String, more: u64| {
        the_receipt_asked_for_by_its_hash_changed(move |receipt| {
            let hash = receipt["transactionHash"].as_str().unwrap()[2..].to_string();
            if !(of.is_empty() || of == hash) {
                return;
            }
            let logs = receipt["logs"].as_array_mut().unwrap();
            let hers = logs
                .iter()
                .position(|log| evm::data(&log["data"]).is_some_and(|data| data.len() == 128))
                .expect("the vault's event");
            let data = evm::data(&logs[hers]["data"]).unwrap();
            let id = u64::from_be_bytes(data[24..32].try_into().unwrap());
            for n in 1..=more {
                let mut other = logs[hers].clone();
                let mut data = data.clone();
                data[24..32].copy_from_slice(&(id * 1000 + n).to_be_bytes());
                other["data"] = json!(evm::data_text(&data));
                logs.push(other);
            }
        })
    };

    // 33 FOR ONE TRANSACTION.
    let (lie, lied) = named(second.hash.clone(), 32);
    rig.host.tamper = Some(lie);
    let reads = rig.model.borrow().proving_reads;
    rig.read().unwrap();
    assert_eq!(
        *lied.borrow(),
        2,
        "the one answer, which holds both receipts"
    );
    let row_now = row(&mut shown, &mut rig.host, &second.hash);
    assert_eq!(state(&row_now), move_state::IN_BLOCK, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!(
            "In Ethereum block {}. This transaction made 33 deposits: more than a proof from an app brings over at once (32). A relayer can bring them over.",
            second.block
        )
    );
    assert!(rig.bring(&second.hash).is_err());
    let row_now = row(&mut shown, &mut rig.host, &first.hash);
    assert_eq!(state(&row_now), move_state::READY, "{row_now}");
    assert_eq!(rig.model.borrow().proving_reads, reads + 1);

    // 20 FOR EACH OF TWO, 19 of each credited.
    for deposit in [&first, &second] {
        for n in 1..=19 {
            rig.model
                .borrow_mut()
                .credited
                .insert(deposit.id * 1000 + n);
        }
    }
    let (lie, lied) = named(String::new(), 19);
    rig.host.tamper = Some(lie);
    let reads = rig.model.borrow().proving_reads;
    rig.read().unwrap();
    assert_eq!(*lied.borrow(), 2, "both receipts, in the one answer");
    assert_eq!(rig.model.borrow().proving_reads, reads + 2);
    for deposit in [&first, &second] {
        let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
        assert_eq!(state(&row_now), move_state::READY, "{row_now}");
        assert!(
            said(&row_now).ends_with(" This transaction made 20 deposits: the row shows its first, and the press brings over each one the bridge has not credited yet."),
            "{row_now}"
        );
    }
    rig.bring(&first.hash).unwrap();
    assert!(rig.model.borrow().credited.contains(&first.id));
    assert_eq!(rig.model.borrow().stopped, None);
}

/// THE LIST HOLDS TWENTY, AND THE OLDEST THAT IS OVER MAKES WAY. Twenty
/// deposits are on their way: a twenty-first is refused in words (one
/// that is on the list already is read again, and not refused). With two
/// of them over (here transactions that are no deposits), a new one takes
/// the place of the one that was named first, and the other stays.
///
/// The fault this catches: a list with no bound (every read asks her
/// node about every one of them), a deposit on its way pushed off the
/// list to make room, or a row that made way still kept on the device
/// (the list would be longer than twenty when the page is loaded again).
#[test]
fn the_list_holds_twenty_and_one_that_is_over_makes_way() {
    let mut rig = Rig::start(&[1]);
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let unknown = |n: u64| format!("{:064x}", 0xa000 + n);
    let listed = |shown: &mut Shown, host: &mut Played| -> Vec<String> {
        moves(shown, host)["deposits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["hash"].as_str().unwrap().to_string())
            .collect()
    };
    for n in 0..20 {
        rig.add(&unknown(n)).unwrap();
    }
    assert_eq!(listed(&mut shown, &mut rig.host).len(), 20);
    assert_eq!(
        rig.add(&unknown(20)).unwrap_err(),
        "20 deposits are on their way already: bring one over, or take one off the list"
    );
    rig.add(&unknown(0)).unwrap();
    assert_eq!(listed(&mut shown, &mut rig.host).len(), 20);

    // ONE THAT IS OVER MAKES WAY, AND OF TWO THE ONE NAMED FIRST. (Two
    // transactions that are no deposits.)
    rig.forget(&unknown(19)).unwrap();
    rig.forget(&unknown(18)).unwrap();
    let deposits: BTreeSet<String> = rig
        .node
        .deposits()
        .into_iter()
        .map(|deposit| deposit.hash)
        .collect();
    let no_deposits: Vec<String> = (1..=rig.node.head())
        .flat_map(|number| {
            rig.node.block(number)["transactions"]
                .as_array()
                .unwrap()
                .clone()
        })
        .map(|hash| hash.as_str().unwrap()[2..].to_string())
        .filter(|hash| !deposits.contains(hash))
        .collect();
    assert!(no_deposits.len() >= 2, "{no_deposits:?}");
    let (first, second) = (&no_deposits[0], &no_deposits[1]);
    for no_deposit in [first, second] {
        rig.add(no_deposit).unwrap();
        assert_eq!(
            state(&row(&mut shown, &mut rig.host, no_deposit)),
            move_state::NOTHING
        );
    }
    assert_eq!(listed(&mut shown, &mut rig.host).len(), 20);
    rig.add(&unknown(20)).unwrap();
    let now = listed(&mut shown, &mut rig.host);
    assert_eq!(now.len(), 20);
    assert!(now.contains(&unknown(20)), "{now:?}");
    assert!(!now.contains(first), "{now:?}");
    assert!(now.contains(second), "{now:?}");
    assert!((0..18).all(|n| now.contains(&unknown(n))), "{now:?}");

    // THE DEVICE HOLDS WHAT THE LIST SHOWS: the row that made way went in
    // the same write as the one that took its place. The page loaded
    // again (the plugin starts anew, with the device) lists the same
    // twenty, and the one that made way is not back.
    rig.host.again(USER);
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let kept: BTreeSet<String> = listed(&mut shown, &mut rig.host).into_iter().collect();
    assert_eq!(kept, now.into_iter().collect::<BTreeSet<String>>());
}

/// A HEADER THE RELAY WILL LET GO OF IS NOT WALKED BACK FROM. The relay
/// keeps so many headers; one more, where it is full, takes the place of
/// the one it took first. A finality update brings it one more: so where
/// a proof begins with a finality, the header the relay took first is not
/// one to walk back from, unless the relay has room, or holds headers
/// beyond those its plugin lists (which make way before the listed).
/// - Full, both headers listed: the walk is from the finalized block
///   (finality, a header, the receipt);
/// - room for one more: from the held block (finality, the receipt);
/// - full, with one header that is not listed: the same.
///
/// The fault this catches: a proof that names a block the relay has let
/// go of by the time the receipt is read ("not held by the relay"), in a
/// transaction she paid for.
#[test]
fn a_header_the_relay_will_let_go_of_is_not_walked_back_from() {
    for (holds, capacity, listed, kinds) in [
        (
            &[1u64, 2][..],
            2,
            None,
            &["Update", "Header", "Receipt"][..],
        ),
        (&[1, 2][..], 3, None, &["Update", "Receipt"][..]),
        (&[1, 2, 3][..], 3, Some(2), &["Update", "Receipt"][..]),
    ] {
        let mut rig = Rig::start(holds);
        {
            let mut model = rig.model.borrow_mut();
            model.capacity = capacity;
            model.listed = listed;
            model.stale_at = T0 / 1000 - 1;
        }
        let deposit = rig.eth_deposit();
        assert_eq!(deposit.block, 2);
        let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
        rig.add(&deposit.hash).unwrap();
        let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
        assert_eq!(state(&row_now), move_state::READY, "{holds:?}: {row_now}");
        assert_eq!(n(&row_now["steps"]) as usize, kinds.len(), "{holds:?}");
        rig.bring(&deposit.hash)
            .unwrap_or_else(|why| panic!("{holds:?}, capacity {capacity}: {why}"));
        let model = rig.model.borrow();
        assert_eq!(model.checked, kinds, "{holds:?}");
        assert_eq!(model.credited, BTreeSet::from([deposit.id]));
    }
}

/// WITH NO BEACON NODE SET, AND FOR A RELAY IN ETHEREUM'S FIRST PERIOD, a
/// proof that needs finality is not made, and the row says why.
///
/// The fault this catches: a read that ends with nothing said, or with
/// the words of a failure that is not the one.
#[test]
fn with_no_beacon_node_or_a_relay_in_the_first_period_it_is_said() {
    // NO BEACON NODE: her Ethereum node is named, and no beacon node.
    let node = Devnode::start(9000);
    let model = Rc::new(RefCell::new(Model::new(&node, 8990, &[1])));
    let mut host = Played::start(USER, 1337);
    host.outside
        .insert(NODE.to_string(), Outside::Devnode(node.port));
    host.allowed.insert(NODE.to_string());
    host.network = Some(Box::new(Shared(model.clone())));
    host.own(OWN).unwrap();
    let mut rig = Rig { node, model, host };
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::IN_BLOCK, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!(
            "In Ethereum block {}. No beacon node is set for this network. Give your own in Settings.",
            deposit.block
        )
    );

    // THE FIRST PERIOD: no update names its committee.
    let mut rig = Rig::at(900, 890, &[1]);
    assert_eq!(rig.model.borrow().period, 0);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::IN_BLOCK, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!(
            "In Ethereum block {}. The relay is in Ethereum's first sync-committee period, whose committee no update names: a proof from an app cannot bring it finality.",
            deposit.block
        )
    );
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());
}

// ---------------------------------------------------------------------------
// ONE READ, FOR ONE ACCOUNT
// ---------------------------------------------------------------------------

/// ANOTHER ACCOUNT SIGNS IN WHILE A READ IS UNDER WAY: THE READ ENDS THERE.
/// A read that needs finality asks five things of outside hosts, one
/// after the other (the receipt, the newest finality, the updates, the
/// blocks of the walk back, the block's receipts). At each of the five
/// the other account signs in before the answer comes: the read ends
/// saying so, ASKS NOTHING MORE, and shows the other account nothing.
///
/// A SECOND READ WHILE ONE IS UNDER WAY asks nothing, and a deposit that
/// is not on the list cannot be taken off it.
///
/// The fault this catches: an answer that was asked for one account used
/// for another, or its outside hosts asked on in the other's name.
#[test]
fn a_read_ends_where_another_account_signs_in_and_one_read_runs_at_a_time() {
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let ready = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&ready), move_state::READY, "{ready}");

    // (How many things a read asks, one at a time.)
    rig.host.hold = true;
    let reading = rig.host.begin("deposit_read", psio::to_pssz(&()));
    let mut asks = 0;
    while rig.host.waiting() > 0 {
        assert_eq!(rig.host.waiting(), 1);
        asks += 1;
        rig.host.step();
    }
    assert_eq!(asks, 5);
    assert_eq!(rig.host.end(reading), Some(Ok(vec![])));
    rig.host.hold = false;

    for at in 1..=asks {
        rig.host.hold = true;
        let reading = rig.host.begin("deposit_read", psio::to_pssz(&()));
        for _ in 1..at {
            rig.host.step();
        }
        assert_eq!(rig.host.waiting(), 1, "ask {at}");
        login("bobjones");
        rig.host.step();
        assert_eq!(rig.host.waiting(), 0, "asked on after ask {at}");
        let ended = rig.host.end(reading).expect("answered").unwrap_err();
        assert!(
            ended.contains("another account signed in meanwhile"),
            "ask {at}: {ended}"
        );
        rig.host.hold = false;
        let mut his = Shown::open(&mut rig.host, 10 + at as u64, MOVES_QUERY);
        let seen = moves(&mut his, &mut rig.host);
        assert_eq!(
            (&seen["deposits"], &seen["said"], &seen["reading"]),
            (&json!([]), &json!(""), &json!(false)),
            "ask {at}"
        );
        login(USER);
        rig.host.pump();
        // (Hers, signed in again: as the device has it, and a read of
        // her own makes the proof again.)
        let mut hers = Shown::open(&mut rig.host, 20 + at as u64, MOVES_QUERY);
        let seen = moves(&mut hers, &mut rig.host);
        assert_eq!(seen["reading"], json!(false), "ask {at}");
        let kept = row(&mut hers, &mut rig.host, &deposit.hash);
        assert_eq!(
            (state(&kept), n(&kept["steps"]), said(&kept)),
            (move_state::FINAL, 0, ""),
            "ask {at}"
        );
        rig.read().unwrap();
        assert_eq!(
            row(&mut hers, &mut rig.host, &deposit.hash),
            ready,
            "ask {at}"
        );
    }

    // A SECOND READ WHILE ONE IS UNDER WAY.
    let mut shown = Shown::open(&mut rig.host, 40, MOVES_QUERY);
    rig.host.hold = true;
    let reading = rig.host.begin("deposit_read", psio::to_pssz(&()));
    assert_eq!(rig.host.waiting(), 1);
    assert_eq!(moves(&mut shown, &mut rig.host)["reading"], json!(true));
    let second = rig.host.begin("deposit_read", psio::to_pssz(&()));
    assert_eq!(rig.host.end(second), Some(Ok(vec![])));
    assert_eq!(rig.host.waiting(), 1, "the second read asked");
    rig.host.release();
    assert_eq!(rig.host.end(reading), Some(Ok(vec![])));
    assert_eq!(moves(&mut shown, &mut rig.host)["reading"], json!(false));

    // A DEPOSIT THAT IS NOT ON THE LIST.
    let other = "ab".repeat(32);
    assert_eq!(
        rig.forget(&other).unwrap_err(),
        "that deposit is not on your list"
    );
    assert_eq!(
        rig.bring(&other).unwrap_err(),
        "that deposit is not on your list"
    );
}

/// The other account of these tests.
const OTHER: &str = "bobjones";

/// ANOTHER ACCOUNT SIGNS IN AT A WAIT OF A CALL. `setup` makes the world
/// anew and names the call. EVERYTHING the call asks of its host is held
/// (a read of the node, its tables on the device, the vault, the relay's
/// plugin, an outside host, a transaction at the node), so the call
/// stands at each of its waits in turn: `waits` names them where nobody
/// else signs in. At each, the other account signs in before the answer
/// comes: the call ASKS NOTHING MORE (but what is kept on the device,
/// where it was reading that: see below), hands the node nothing more,
/// ends saying that another account signed in, and the other account is
/// shown nothing of it: no deposit, no word of a read; and nothing is said
/// of any node, in the call's last words or in his lists once he names
/// the same nodes (her call's node is not his node "not answering").
///
/// `passed_on`: the call's last wait is a write on the device whose
/// answer is the call's own; nothing follows it that could be done in
/// another's name, and the call ends as that write did.
fn another_account_at_each_wait(
    what: &str,
    setup: &dyn Fn() -> (Rig, &'static str, Vec<u8>),
    waits: &[&str],
    passed_on: bool,
) {
    let held = |rig: &mut Rig| {
        rig.host.hold = true;
        rig.host.hold_every = true;
    };
    let (mut rig, method, body) = setup();
    held(&mut rig);
    let call = rig.host.begin(method, body);
    let mut found: Vec<String> = Vec::new();
    while rig.host.waiting() > 0 {
        found.push(rig.host.waits().join("+"));
        rig.host.step();
    }
    let whole = rig.host.end(call).expect("answered");
    assert!(whole.is_ok(), "{what}: {whole:?}");
    assert_eq!(found, waits, "{what}: its waits");
    for (at, wait) in waits.iter().enumerate() {
        let last = at + 1 == waits.len();
        let (mut rig, method, body) = setup();
        held(&mut rig);
        let call = rig.host.begin(method, body);
        for _ in 0..at {
            rig.host.step();
        }
        let waiting = rig.host.waiting();
        assert!(waiting > 0, "{what}: at {wait} ({at})");
        let handed = rig.host.submitted.len() + rig.host.waiting_submits();
        login(OTHER);
        rig.host.pump();
        assert_eq!(
            rig.host.waiting(),
            waiting,
            "{what}: signing in asks nothing by itself"
        );
        rig.host.step();
        // (What is kept on the device may be read to its end: it is read
        // for whoever is signed in when its reading begins, and dropped
        // where somebody else signed in before it ended. Nothing is
        // WRITTEN there, and nobody else is asked.)
        let only_reads = |host: &Played| {
            let waits = host.waits();
            !waits.is_empty()
                && waits
                    .iter()
                    .all(|kind| ["table_range", "table_get"].contains(kind))
        };
        while only_reads(&rig.host) {
            rig.host.step();
        }
        assert_eq!(
            rig.host.waits(),
            Vec::<&str>::new(),
            "{what}: asked on after {wait} ({at})"
        );
        assert_eq!(
            rig.host.submitted.len(),
            handed,
            "{what}: handed the node more after {wait} ({at})"
        );
        let ended = rig.host.end(call).expect("answered");
        if !(passed_on && last) {
            let why = match ended {
                Err(why) => why,
                Ok(_) => panic!("{what}: after {wait} ({at}) the call went on for another account"),
            };
            // THOSE WORDS AND NO OTHERS: nothing is said of a node (the
            // one her call was asking when he signed in is not "not
            // answering" to him).
            assert_eq!(
                why, "another account signed in meanwhile",
                "{what}: after {wait} ({at})"
            );
        }
        rig.host.hold = false;
        rig.host.hold_every = false;
        let mut his = Shown::open(&mut rig.host, 900 + at as u64, MOVES_QUERY);
        let seen = moves(&mut his, &mut rig.host);
        assert_eq!(
            (&seen["deposits"], &seen["said"], &seen["reading"]),
            (&json!([]), &json!(""), &json!(false)),
            "{what}: after {wait} ({at})"
        );
        // NOR IS ANYTHING SAID OF A NODE IN HIS NAME. He names the same
        // two nodes as his own (on the test network the app names none,
        // so his lists are empty until he does; on Ethereum itself the
        // app's own are listed beside them): no node was asked by him,
        // and the node her call was asking when he signed in is not his
        // node "not answering".
        rig.host.own(OWN).unwrap();
        rig.host
            .intent("beacons_own", psio::to_pssz(&(OWN_BEACON.to_string(),)))
            .unwrap();
        let mut nodes = Shown::open(&mut rig.host, 2_900 + at as u64, NODES_SAID_QUERY);
        let now = nodes.now(&mut rig.host);
        assert_eq!(now["errors"], json!(null), "{what}: {now}");
        for (list, own) in [("servers", OWN), ("beacons", OWN_BEACON)] {
            let listed = now["data"][list]["servers"]
                .as_array()
                .unwrap_or_else(|| panic!("{what}: no list of {list}: {now}"));
            let own = own.trim_start_matches("https://");
            assert_eq!(
                listed.iter().filter(|node| node["address"] == own).count(),
                1,
                "{what}: his own node of {list}, {own}: {now}"
            );
            for node in listed {
                assert_eq!(
                    (&node["answering"], &node["said"]),
                    (&json!(null), &json!("")),
                    "{what}: after {wait} ({at}), of {list}: {node}"
                );
            }
        }
    }
}

// AT EVERY WAIT OF EVERY CALL OF HER OWN DEPOSITS, ANOTHER ACCOUNT MAY
// SIGN IN, and nothing of hers is then asked, sent, written or shown in
// the other's name:
//
// - a deposit named by its hash, on a client that has just started (what
//   is kept on the device is read first), and then read to its proof;
//   the same where the bridge has credited it already;
// - a read the bridge's query service refuses;
// - a deposit taken off the list;
// - a deposit brought over in two transactions, the relay's plugin
//   asked anew: after the first transaction NO SECOND ONE is handed to
//   the node (it would be published by the other account, at its cost);
// - a review of a move in from the wallet; and its send, of a coin, in
//   three transactions: after the vault signed, and after any of the
//   three, nothing more is sent.
//
// The faults this catches: what was asked for one account used, sent or
// kept for another; a transaction published or a signed transaction sent
// in the name of whoever signed in meanwhile.
//
// One test for each call, so that a fault says every call it breaks.

/// (A deposit named by its hash on a client that has just started.)
fn named(credited: bool) -> (Rig, &'static str, Vec<u8>) {
    let mut rig = Rig::start(&[3, 1]);
    let deposit = rig.eth_deposit();
    if credited {
        rig.model.borrow_mut().credited.insert(deposit.id);
    }
    rig.host.again(USER);
    (rig, "deposit_add", psio::to_pssz(&(deposit.hash,)))
}

/// (What is kept on the device, read first; the row; then the read: the
/// bridge, her node, the bridge again, the relay's plugin, the blocks of
/// the walk back, the block's receipts; and the row again.)
const OF_NAMING: [&str; 17] = [
    "read",
    "table_range",
    "table_get",
    "table_range",
    "table_range",
    "table_range",
    "table_range",
    "table_range",
    "table_apply",
    "read",
    "read",
    "outside",
    "read",
    "watch",
    "outside",
    "outside",
    "table_apply",
];

#[test]
fn another_account_signs_in_while_a_deposit_is_named() {
    another_account_at_each_wait("a deposit named", &|| named(false), &OF_NAMING, true);
}

#[test]
fn another_account_signs_in_while_a_credited_deposit_is_named() {
    another_account_at_each_wait(
        "a credited deposit named",
        &|| named(true),
        &OF_NAMING,
        true,
    );
}

/// ON A NETWORK THE APP NAMES NODES FOR (Ethereum itself), where she set
/// none of her own: a deposit named is asked of the built-in nodes, and
/// here she has allowed none of them. Whoever signs in meanwhile has the
/// same built-in nodes: a read that went on would ask them about HER
/// transaction in his session. (On the test network, which has no
/// built-in node, such a read ends by itself for want of a node.)
#[test]
fn another_account_signs_in_while_a_deposit_is_named_on_ethereum_itself() {
    let on_ethereum = || {
        let mut rig = Rig::start(&[3, 1]);
        let deposit = rig.eth_deposit();
        rig.model.borrow_mut().chain = 1;
        rig.host.again(USER);
        (rig, "deposit_add", psio::to_pssz(&(deposit.hash,)))
    };
    // (What is kept on the device; the row; the bridge, twice; and the
    // app's three nodes for Ethereum, each of which the client refuses.)
    another_account_at_each_wait(
        "a deposit named on Ethereum itself",
        &on_ethereum,
        &[
            "read",
            "table_range",
            "table_get",
            "table_range",
            "table_range",
            "table_range",
            "table_range",
            "table_range",
            "table_apply",
            "read",
            "read",
            "outside",
            "outside",
            "outside",
        ],
        false,
    );
}

#[test]
fn another_account_signs_in_while_the_bridge_refuses_a_read() {
    let refused = || {
        let mut rig = Rig::start(&[3, 1]);
        let deposit = rig.eth_deposit();
        rig.add(&deposit.hash).unwrap();
        rig.model.borrow_mut().garbled = "refuses";
        (rig, "deposit_read", psio::to_pssz(&()))
    };
    // (The bridge, twice; her node; the bridge's word on what is credited,
    // which it refuses.)
    another_account_at_each_wait(
        "a read the bridge refuses",
        &refused,
        &["read", "read", "outside", "read"],
        false,
    );
}

#[test]
fn another_account_signs_in_while_a_deposit_is_taken_off_the_list() {
    let forgotten = || {
        let mut rig = Rig::start(&[3, 1]);
        let deposit = rig.eth_deposit();
        rig.add(&deposit.hash).unwrap();
        (rig, "deposit_forget", psio::to_pssz(&(deposit.hash,)))
    };
    another_account_at_each_wait(
        "a deposit taken off the list",
        &forgotten,
        &["read", "table_apply"],
        true,
    );
}

#[test]
fn another_account_signs_in_while_a_deposit_is_brought_over() {
    // (The relay is a period behind: two transactions. Its plugin's live
    // answer has ended, so the press asks it anew and waits for it.)
    let brought = || {
        let mut rig = Rig::at(2 * PERIOD + 900, 2 * PERIOD - 100, &[1]);
        let deposit = rig.eth_deposit();
        rig.add(&deposit.hash).unwrap();
        rig.host.relay_ends();
        (rig, "deposit_bring", psio::to_pssz(&(deposit.hash,)))
    };
    // (The bridge; the relay's plugin; the bridge; the two transactions;
    // the row.)
    another_account_at_each_wait(
        "a deposit brought over",
        &brought,
        &["read", "watch", "read", "submit", "submit", "table_apply"],
        true,
    );
}

/// (A move in of a coin with an unspent allowance of another amount: three
/// transactions. Its review, or, the review made, its send.)
fn moved_in(send: bool) -> (Rig, &'static str, Vec<u8>) {
    let mut rig = Rig::start(&[1]);
    rig.host.open_wallet("", 1).unwrap();
    let from = format!("0x{}", rig.host.vault.address("ethereum", &path(0)));
    let tether = rig.node.tether_like.clone();
    rig.node.give(&["give-eth", &from, "5000000000000000000"]);
    rig.node
        .give(&["give-coins", &format!("0x{tether}"), &from, "900000000"]);
    approve(&mut rig, &tether, 7, 0);
    let body = psio::to_pssz(&(from.clone(), TETHER_TOKEN, 1_000_000u64));
    if !send {
        return (rig, "movein_quote", body);
    }
    let quoted = review(&mut rig.host, &from, TETHER_TOKEN, 1_000_000).unwrap();
    assert_eq!(quoted.txs.len(), 3, "{quoted:?}");
    (rig, "movein_send", body)
}

#[test]
fn another_account_signs_in_while_a_move_in_is_reviewed() {
    another_account_at_each_wait(
        "a review",
        &|| moved_in(false),
        &["read", "read", "outside"],
        false,
    );
}

#[test]
fn another_account_signs_in_while_a_move_in_is_sent() {
    // (The bridge; the vault's three signatures; the three transactions;
    // the row.)
    another_account_at_each_wait(
        "a send",
        &|| moved_in(true),
        &[
            "read",
            "vault_sign",
            "outside",
            "outside",
            "outside",
            "table_apply",
        ],
        false,
    );
}

// ---------------------------------------------------------------------------
// THE PRESS, ONCE
// ---------------------------------------------------------------------------

/// A SECOND PRESS WHILE THE FIRST IS PENDING SENDS NOTHING TWICE. The
/// first press's transaction waits at the node. The row says it is being
/// brought over; a second press is refused in words and opens no
/// transaction; the deposit can be neither named again nor taken off
/// meanwhile. When the node answers, the first press ends with its one
/// transaction, and the deposit is credited once.
///
/// The fault this catches: the proof taken again by a second press (the
/// same steps published twice: the second transaction is refused by the
/// chain, "already credited", and paid for).
#[test]
fn a_second_press_while_the_first_is_pending_sends_nothing_twice() {
    let mut rig = Rig::start(&[3, 1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &deposit.hash)),
        move_state::READY
    );

    rig.host.hold_submits = true;
    let body = psio::to_pssz(&(deposit.hash.clone(),));
    let first = rig.host.begin("deposit_bring", body.clone());
    assert_eq!(rig.host.waiting_submits(), 1);
    assert!(rig.host.end(first).is_none(), "the first press is pending");
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(row_now["bringing"], json!(true), "{row_now}");

    // THE SECOND PRESS, and a third.
    for _ in 0..2 {
        let second = rig.host.begin("deposit_bring", body.clone());
        let refused = rig.host.end(second).expect("answered at once").unwrap_err();
        assert_eq!(
            refused,
            "it is being brought over already: nothing more was sent"
        );
    }
    assert_eq!(rig.host.waiting_submits(), 1, "no second transaction");
    let named = rig.add(&deposit.hash).unwrap_err();
    assert!(named.contains("being brought over now"), "{named}");
    let taken_off = rig.forget(&deposit.hash).unwrap_err();
    assert!(taken_off.contains("being brought over now"), "{taken_off}");
    // (A read meanwhile leaves the press's row alone.)
    rig.read().unwrap();
    assert_eq!(rig.host.waiting_submits(), 1);

    rig.host.release_submits();
    let ids: Vec<String> = psio::from_pssz(&rig.host.end(first).unwrap().unwrap()).unwrap();
    assert_eq!(ids.len(), 1);
    assert_eq!(rig.host.submitted.len(), 1);
    {
        let model = rig.model.borrow();
        assert_eq!(model.applied, [["relay", "deposit"]]);
        assert_eq!(model.credited, BTreeSet::from([deposit.id]));
    }
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::CREDITED, "{row_now}");
    assert_eq!(row_now["bringing"], json!(false));
}

// ---------------------------------------------------------------------------
// WHO IS ASKED, AND WHEN
// ---------------------------------------------------------------------------

/// What the `beacons` query shows of her own beacon node.
fn beacon_shown(shown: &mut Shown, host: &mut Played) -> Value {
    let now = shown.now(host);
    assert_eq!(now["errors"], json!(null), "{now}");
    let servers = now["data"]["beacons"]["servers"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(servers.len(), 1, "{now}");
    assert_eq!(servers[0]["address"], json!(BEACON));
    assert_eq!(servers[0]["own"], json!(true));
    servers[0].clone()
}

/// A HOST NEVER ALLOWED SAYS SO, AND IS NOT CALLED "NOT ANSWERING". Her
/// beacon node is on the list in Settings and not on her list of hosts
/// this app may reach: the client refuses, nothing is sent to it, and the
/// row, the list of beacon nodes and the plugin's words all say NOT
/// ALLOWED. A beacon node that IS allowed and gives no answer is said to
/// be NOT ANSWERING, and never "not allowed". The same two for her
/// Ethereum node, said of the read as a whole. The words are the ones
/// Settings has for an Ethereum node.
///
/// The fault this catches: the client's refusal read as silence (the
/// person would wait for a node she was never asked about), or silence
/// read as a refusal (she would be sent to allow a host that is allowed),
/// also where the client did refuse the same host before she allowed it.
#[test]
fn a_host_never_allowed_says_so_and_is_not_called_not_answering() {
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let mut beacons = Shown::open(&mut rig.host, 2, BEACONS_QUERY);
    // Named in Settings, and not asked yet: nothing is claimed of it.
    let listed = beacon_shown(&mut beacons, &mut rig.host);
    assert_eq!(
        (
            listed["allowed"].clone(),
            listed["answering"].clone(),
            listed["said"].clone()
        ),
        (json!(null), json!(null), json!(""))
    );

    // NEVER ALLOWED.
    rig.host.allowed.remove(BEACON);
    rig.asked();
    rig.add(&deposit.hash).unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::IN_BLOCK, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!("In Ethereum block 2. {BEACON} is not allowed: you have not allowed this app to reach it.")
    );
    assert!(!said(&row_now).to_lowercase().contains("not answering"));
    let listed = beacon_shown(&mut beacons, &mut rig.host);
    assert_eq!(
        (listed["allowed"].clone(), listed["answering"].clone()),
        (json!(false), json!(null)),
        "{listed}"
    );
    assert_eq!(
        listed["said"],
        json!("Not allowed: you have not allowed this app to reach it.")
    );
    assert!(rig.host.submitted.is_empty());

    // ALLOWED SINCE (the same page, not loaded again), AND SILENT: what
    // the client refused before is not said of it now.
    rig.host.allowed.insert(BEACON.to_string());
    rig.host.outside.insert(BEACON.to_string(), Outside::Silent);
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&row_now), move_state::IN_BLOCK, "{row_now}");
    assert!(
        said(&row_now).starts_with(&format!(
            "In Ethereum block 2. {BEACON} is not answering: it did not answer ("
        )),
        "{row_now}"
    );
    assert!(!said(&row_now).to_lowercase().contains("not allowed"));
    let listed = beacon_shown(&mut beacons, &mut rig.host);
    assert_eq!(listed["answering"], json!(false), "{listed}");
    assert!(
        listed["said"]
            .as_str()
            .unwrap()
            .starts_with("Not answering: "),
        "{listed}"
    );
    assert_eq!(listed["allowed"], json!(null), "{listed}");

    // ALLOWED, AND ANSWERING: the proof is made, and the list says so.
    rig.host
        .outside
        .insert(BEACON.to_string(), Outside::Devnode(rig.node.port));
    rig.read().unwrap();
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &deposit.hash)),
        move_state::READY
    );
    let listed = beacon_shown(&mut beacons, &mut rig.host);
    assert_eq!(
        (
            listed["allowed"].clone(),
            listed["answering"].clone(),
            listed["said"].clone()
        ),
        (json!(true), json!(true), json!(""))
    );

    // HER ETHEREUM NODE, never allowed: said of the read as a whole, and
    // what was read before is still shown.
    rig.host.allowed.remove(NODE);
    rig.read().unwrap();
    let all = moves(&mut shown, &mut rig.host);
    assert_eq!(
        all["said"],
        json!(format!(
            "{NODE} is not allowed: you have not allowed this app to reach it."
        ))
    );
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &deposit.hash)),
        move_state::READY
    );
    // And silent.
    rig.host.allowed.insert(NODE.to_string());
    rig.host.outside.insert(NODE.to_string(), Outside::Silent);
    rig.read().unwrap();
    let all = moves(&mut shown, &mut rig.host);
    let words = all["said"].as_str().unwrap();
    assert!(
        words.starts_with(&format!("{NODE} is not answering: ")),
        "{words}"
    );
    assert!(!words.contains("not allowed"), "{words}");
    assert!(rig.host.submitted.is_empty());
}

/// THE LIST OF BEACON NODES in Settings, as the list of Ethereum nodes:
/// her own is taken only as an `https://` address of a host by name,
/// asked first, and can be taken away; a network the app names beacon
/// nodes for lists them, and one it names none for says so by listing
/// none. NAMING ONE ASKS IT NOTHING.
#[test]
fn the_list_of_beacon_nodes_is_set_as_the_list_of_ethereum_nodes_is() {
    let mut host = Played::start(USER, 1337);
    let mut beacons = Shown::open(&mut host, 2, BEACONS_QUERY);
    let listed =
        |beacons: &mut Shown, host: &mut Played| beacons.now(host)["data"]["beacons"].clone();
    let own = |host: &mut Played, address: &str| {
        host.intent("beacons_own", psio::to_pssz(&(address.to_string(),)))
    };
    // Chain 1337: none is built in.
    let now = listed(&mut beacons, &mut host);
    assert_eq!(
        (n(&now["chainId"]), now["servers"].clone()),
        (1337, json!([]))
    );
    for bad in [
        "http://beacon.example",
        "https://127.0.0.1:5052",
        "beacon.example",
    ] {
        assert!(own(&mut host, bad).is_err(), "{bad}");
    }
    assert_eq!(listed(&mut beacons, &mut host)["servers"], json!([]));
    own(&mut host, "https://beacon.example/eth2").unwrap();
    let now = listed(&mut beacons, &mut host);
    // (As the list of Ethereum nodes says it: the address without its
    // `https://`.)
    assert_eq!(now["own"], json!("beacon.example/eth2"));
    let server = &now["servers"][0];
    assert_eq!(
        (
            server["address"].clone(),
            server["own"].clone(),
            server["picked"].clone()
        ),
        (json!("beacon.example/eth2"), json!(true), json!(true))
    );
    assert_eq!(server["allowed"], json!(null));
    assert!(host.asked().iter().all(|asked| asked.what != "outside"));
    // It is kept on the device.
    host.again(USER);
    let mut beacons = Shown::open(&mut host, 2, BEACONS_QUERY);
    host.intent("deposit_read", psio::to_pssz(&())).unwrap();
    assert_eq!(
        listed(&mut beacons, &mut host)["own"],
        json!("beacon.example/eth2")
    );
    own(&mut host, "").unwrap();
    assert_eq!(listed(&mut beacons, &mut host)["servers"], json!([]));

    // Ethereum itself: the two the app names, the first asked first; the
    // Ethereum nodes' list is another list.
    let mut host = Played::start(USER, 1);
    let mut beacons = Shown::open(&mut host, 2, BEACONS_QUERY);
    let mut servers = Shown::open(&mut host, 3, SERVERS_QUERY);
    let now = listed(&mut beacons, &mut host);
    let addresses: Vec<&str> = now["servers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|server| server["address"].as_str().unwrap())
        .collect();
    assert_eq!(
        addresses,
        [
            "ethereum-beacon-api.publicnode.com",
            "lodestar-mainnet.chainsafe.io"
        ]
    );
    assert_eq!(now["servers"][0]["picked"], json!(true));
    host.intent(
        "beacons_pick",
        psio::to_pssz(&("lodestar-mainnet.chainsafe.io".to_string(),)),
    )
    .unwrap();
    let now = listed(&mut beacons, &mut host);
    assert_eq!(
        (
            now["servers"][0]["picked"].clone(),
            now["servers"][1]["picked"].clone()
        ),
        (json!(false), json!(true))
    );
    host.intent("beacons_next", psio::to_pssz(&(false,)))
        .unwrap();
    assert_eq!(listed(&mut beacons, &mut host)["next"], json!(false));
    let nodes = servers.now(&mut host)["data"]["servers"].clone();
    assert_eq!(
        nodes["servers"][0]["address"],
        json!("ethereum-rpc.publicnode.com")
    );
    assert_eq!(nodes["next"], json!(true));
    assert!(host.asked().iter().all(|asked| asked.what != "outside"));
}

// ---------------------------------------------------------------------------
// WHAT IS KEPT, AND WHERE
// ---------------------------------------------------------------------------

/// THE LIST SURVIVES A RELOAD AND IS THIS DEVICE'S ONLY. A deposit she
/// follows is on the device: the page loaded again shows it, as far as it
/// had come when it was last read (a proof is not kept: a read makes it
/// again), one of which nothing was learned yet among them, and one she
/// took off the list is not there. Another account signed in at the same
/// client is shown none of it, nor what her last read said, and neither
/// is she on another device: there she names it by its hash again. The
/// list says where it is kept. One that was brought over is credited
/// after a reload with nobody asked.
///
/// The faults this catches: a list held in memory only (gone with the
/// page), in each place it is written: when a deposit is named, when a
/// read learned of it, when it was brought over, when it is taken off;
/// one account's deposits, or its read's words, shown to the next account
/// signed in; a list said to follow the account when it does not.
#[test]
fn the_list_survives_a_reload_and_is_this_devices_only() {
    let mut rig = Rig::start(&[3, 1]);
    let deposit = rig.eth_deposit();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.add(&deposit.hash).unwrap();
    let before = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&before), move_state::READY);
    assert!(
        String::from_utf8_lossy(&rig.host.kept()).contains(&deposit.hash),
        "the deposit is on the device"
    );
    // One that is in no block yet: a read learns nothing of it, and it is
    // kept all the same. And one she names and takes off again.
    let (unseen, taken_off) = ("ab".repeat(32), "cd".repeat(32));
    for hash in [&unseen, &taken_off] {
        rig.add(hash).unwrap();
        assert_eq!(
            state(&row(&mut shown, &mut rig.host, hash)),
            move_state::SENT
        );
    }
    rig.forget(&taken_off).unwrap();

    // THE PAGE IS LOADED AGAIN: the plugin starts anew, with the device.
    rig.host.again(USER);
    rig.asked();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let after = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&after), move_state::FINAL, "{after}");
    for member in [
        "hash", "started", "token", "units", "account", "added", "block",
    ] {
        assert_eq!(after[member], before[member], "{member}");
    }
    assert_eq!(n(&after["steps"]), 0, "a proof is not kept");
    let all = moves(&mut shown, &mut rig.host);
    let hashes: Vec<&str> = all["deposits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["hash"].as_str().unwrap())
        .collect();
    assert!(hashes.contains(&unseen.as_str()), "{hashes:?}");
    assert!(!hashes.contains(&taken_off.as_str()), "{hashes:?}");
    assert_eq!(hashes.len(), 2, "{hashes:?}");
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &unseen)),
        move_state::SENT
    );
    assert_eq!(
        moves(&mut shown, &mut rig.host)["kept"],
        json!(own::KEPT_WORDS)
    );
    // (Showing it asked nobody.)
    assert!(rig.asked().is_empty());
    assert!(rig
        .bring(&deposit.hash)
        .unwrap_err()
        .contains("no proof is ready"));
    rig.read().unwrap();
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &deposit.hash)),
        move_state::READY
    );

    // (Her last read has something to say: her node did not answer it.)
    rig.host.outside.insert(NODE.to_string(), Outside::Silent);
    rig.read().unwrap();
    let hers = moves(&mut shown, &mut rig.host);
    assert!(
        hers["said"].as_str().unwrap().contains("is not answering"),
        "{hers}"
    );
    rig.host
        .outside
        .insert(NODE.to_string(), Outside::Devnode(rig.node.port));
    rig.asked();

    // ANOTHER ACCOUNT, at the same client, with no reload: none of her
    // deposits, and nothing of what her read said.
    login("bobjones");
    rig.host.pump();
    let mut bobs = Shown::open(&mut rig.host, 5, MOVES_QUERY);
    let his = moves(&mut bobs, &mut rig.host);
    assert_eq!(his["deposits"], json!([]));
    assert_eq!(his["said"], json!(""), "what her read said is hers");
    rig.read().unwrap();
    assert_eq!(moves(&mut bobs, &mut rig.host)["deposits"], json!([]));
    let his = rig.bring(&deposit.hash).unwrap_err();
    assert!(his.contains("not on your list"), "{his}");
    assert!(rig.host.submitted.is_empty());
    // And she, signed in again, has hers.
    login(USER);
    rig.host.pump();
    let mut shown = Shown::open(&mut rig.host, 6, MOVES_QUERY);
    rig.read().unwrap();
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &deposit.hash)),
        move_state::READY
    );

    // BROUGHT OVER, and the page loaded again: credited, as the device
    // has it, with nobody asked.
    rig.bring(&deposit.hash).unwrap();
    rig.host.again(USER);
    rig.asked();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let credited = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&credited), move_state::CREDITED, "{credited}");
    assert!(rig.asked().is_empty());

    // ANOTHER DEVICE: the same account, and nothing kept there.
    let mut elsewhere = Played::start(USER, 1337);
    elsewhere.network = Some(Box::new(Shared(rig.model.clone())));
    let mut there = Shown::open(&mut elsewhere, 1, MOVES_QUERY);
    elsewhere
        .intent("deposit_read", psio::to_pssz(&()))
        .unwrap();
    let all = moves(&mut there, &mut elsewhere);
    assert_eq!(all["deposits"], json!([]));
    assert_eq!(
        all["kept"],
        json!("Kept on this device only. On another device, name a deposit by its Ethereum transaction's hash.")
    );
}

/// ON A NETWORK WHOSE SCHEDULE HAS A GLOAS FORK, AFTER THE FORK, a
/// finality update names the block it builds on by its hash and no more,
/// and the proof carries that block's header FROM HER ETHEREUM NODE.
/// (Slot 9030 is now; the fork is at slot 9024, where the relay's second
/// test network has it; the relay was set up before it, at slot 9020.)
///
/// - A read asks her Ethereum node for the block by the hash the beacon
///   node's finality names (and once more for the period's own update,
///   which names the next committee). The proof is made, and the model's
///   relay and bridge, which check every witness as the validator does,
///   take it: the deposit is credited.
/// - HER NODE DOES NOT HAVE THAT BLOCK: said of her node, by its name.
/// - IT ANSWERS ANOTHER BLOCK FOR THAT HASH: said of what it answered,
///   and nothing is offered.
/// - ANOTHER ACCOUNT SIGNS IN at any one of the read's asks: the read
///   ends there, and nothing more is asked.
///
/// The faults this catches: a Gloas update made into a witness with no
/// header, or with one nobody held to the hash (the transaction would be
/// refused, and paid for); her node's missing block said as the beacon
/// node's update not holding; a read that goes on asking, under another
/// account, after the block of the period's own update was asked for.
#[test]
fn after_gloas_the_finality_carries_the_block_it_builds_on_from_her_own_node() {
    const GLOAS_EPOCH: u64 = 282;
    let mut rig = Rig::on(Some(GLOAS_EPOCH), 9030, 9020, &[1]);
    let deposit = rig.eth_deposit();
    let head = rig.node.block(rig.node.head())["hash"]
        .as_str()
        .unwrap()
        .to_string();
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.asked();
    // The blocks her Ethereum node was asked for by their hashes.
    let by_hash = |asked: &[Asked]| -> Vec<String> {
        asked
            .iter()
            .filter(|one| one.host == NODE)
            .flat_map(|one| serde_json::from_slice::<Vec<Value>>(&one.body).unwrap_or_default())
            .filter(|request| request["method"] == json!("eth_getBlockByHash"))
            .map(|request| request["params"][0].as_str().unwrap().to_string())
            .collect()
    };
    rig.add(&deposit.hash).unwrap();
    let ready = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&ready), move_state::READY, "{ready}");
    assert_eq!(by_hash(&rig.asked()), [head.clone(), head.clone()]);

    // HER NODE DOES NOT HAVE THE BLOCK.
    rig.host.tamper = Some(answers_changed("eth_getBlockByHash", |_, _, answer| {
        answer["result"] = Value::Null
    }));
    rig.read().unwrap();
    let without = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(
        (state(&without), n(&without["steps"])),
        (move_state::IN_BLOCK, 0),
        "{without}"
    );
    assert_eq!(
        said(&without),
        format!(
            "In Ethereum block {}. {NODE} does not have the Ethereum block {head} that the beacon node's finality builds on.",
            deposit.block
        )
    );
    assert_eq!(
        by_hash(&rig.asked()),
        [head.clone()],
        "asked once, and no more"
    );
    assert!(rig.bring(&deposit.hash).is_err());
    // IT ANSWERS ANOTHER BLOCK FOR THAT HASH.
    let other = rig.node.block(1);
    rig.host.tamper = Some(answers_changed(
        "eth_getBlockByHash",
        move |_, _, answer| answer["result"] = other.clone(),
    ));
    rig.read().unwrap();
    let another = row(&mut shown, &mut rig.host, &deposit.hash);
    assert_eq!(state(&another), move_state::IN_BLOCK, "{another}");
    assert_eq!(
        said(&another),
        format!(
            "In Ethereum block {}. {NODE} was asked for the Ethereum block the beacon node's finality builds on, and its answer cannot be used: the header the Ethereum node answered for block 1 does not hash to {}: it is another block, or altered.",
            deposit.block,
            &head[2..]
        )
    );
    assert!(rig.bring(&deposit.hash).is_err());
    assert!(rig.host.submitted.is_empty());
    rig.host.tamper = None;
    rig.read().unwrap();
    assert_eq!(row(&mut shown, &mut rig.host, &deposit.hash), ready);

    // ANOTHER ACCOUNT SIGNS IN at each of the read's asks in turn.
    rig.asked();
    rig.host.hold = true;
    let reading = rig.host.begin("deposit_read", psio::to_pssz(&()));
    let mut asks = 0;
    while rig.host.waiting() > 0 {
        assert_eq!(rig.host.waiting(), 1);
        asks += 1;
        rig.host.step();
    }
    assert_eq!(rig.host.end(reading), Some(Ok(vec![])));
    rig.host.hold = false;
    assert_eq!(by_hash(&rig.asked()).len(), 2);
    assert_eq!(
        asks, 7,
        "two more than before Gloas: the two blocks by hash"
    );
    for at in 1..=asks {
        rig.host.hold = true;
        let reading = rig.host.begin("deposit_read", psio::to_pssz(&()));
        for _ in 1..at {
            rig.host.step();
        }
        assert_eq!(rig.host.waiting(), 1, "ask {at}");
        login("bobjones");
        rig.host.step();
        assert_eq!(rig.host.waiting(), 0, "asked on after ask {at}");
        let ended = rig.host.end(reading).expect("answered").unwrap_err();
        assert!(
            ended.contains("another account signed in meanwhile"),
            "ask {at}: {ended}"
        );
        rig.host.hold = false;
        login(USER);
        rig.host.pump();
        rig.read().unwrap();
        let mut hers = Shown::open(&mut rig.host, 20 + at as u64, MOVES_QUERY);
        assert_eq!(
            row(&mut hers, &mut rig.host, &deposit.hash),
            ready,
            "ask {at}"
        );
    }

    // BROUGHT OVER: the relay takes the finality with the header built
    // on, and the bridge credits the deposit.
    let mut shown = Shown::open(&mut rig.host, 40, MOVES_QUERY);
    rig.bring(&deposit.hash).unwrap();
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &deposit.hash)),
        move_state::CREDITED
    );
    let model = rig.model.borrow();
    assert!(model.credited.contains(&deposit.id));
    assert_eq!(model.stopped, None);
    let (last, before) = model.checked.split_last().expect("a proof was published");
    assert!(
        *last == "Receipt" && before.contains(&"Update") && before.contains(&"Header"),
        "{:?}",
        model.checked
    );
    assert_eq!(model.slot / 32, GLOAS_EPOCH, "the relay is past the fork");
}

/// WHERE THE RELAY IS NOT SET UP it is said on the deposit's row, no
/// beacon node is asked (there is nothing a finality could be brought
/// to), and nothing is offered: whether it is the relay's own app that
/// shows none, the bridge's query service that knows none, or both.
///
/// WHERE THE BRIDGE IS NOT SET UP every one of these intents is refused
/// in those words before anybody is asked, and the list is null.
///
/// The fault this catches: a beacon node asked, and a proof made, for a
/// relay that is not there; an Ethereum node asked on behalf of a bridge
/// that is not there (which names no vault to look for).
#[test]
fn where_the_relay_or_the_bridge_is_not_set_up_it_is_said_and_nothing_is_offered() {
    for no_relay in [(true, true), (true, false), (false, true)] {
        let mut rig = Rig::start(&[1]);
        rig.model.borrow_mut().no_relay = no_relay;
        let deposit = rig.eth_deposit();
        let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
        rig.asked();
        rig.add(&deposit.hash).unwrap();
        let row_now = row(&mut shown, &mut rig.host, &deposit.hash);
        assert_eq!(
            (state(&row_now), n(&row_now["steps"]), said(&row_now)),
            (
                move_state::IN_BLOCK,
                0,
                "In Ethereum block 2. The Ethereum relay is not set up here."
            ),
            "{no_relay:?}"
        );
        let asked = outside(&rig.asked());
        assert!(
            !asked.is_empty() && asked.iter().all(|one| *one == format!("{NODE} POST")),
            "{no_relay:?}: {asked:?}"
        );
        assert!(rig.bring(&deposit.hash).is_err());
        assert!(rig.host.submitted.is_empty());
    }

    // The bridge itself is not set up (its network is 0).
    let mut host = Played::start(USER, 0);
    let mut shown = Shown::open(&mut host, 1, MOVES_QUERY);
    let said = shown.now(&mut host);
    assert_eq!(said["data"]["moves"], json!(null), "{said}");
    let hash = "ab".repeat(32);
    let from = format!("0x{}", "12".repeat(20));
    let intents: [(&str, Vec<u8>); 6] = [
        ("deposit_add", psio::to_pssz(&(hash.clone(),))),
        ("deposit_read", psio::to_pssz(&())),
        ("deposit_bring", psio::to_pssz(&(hash.clone(),))),
        ("deposit_forget", psio::to_pssz(&(hash,))),
        ("movein_quote", psio::to_pssz(&(from.clone(), 7u32, 1u64))),
        ("movein_send", psio::to_pssz(&(from, 7u32, 1u64))),
    ];
    for (intent, body) in intents {
        let refused = host.intent(intent, body).unwrap_err();
        assert!(
            refused.contains("the bridge is not set up on this network"),
            "{intent}: {refused}"
        );
    }
    assert!(host.asked().is_empty(), "nobody is asked");
}

// ---------------------------------------------------------------------------
// A MOVE IN FROM THE WALLET
// ---------------------------------------------------------------------------

fn review(
    host: &mut Played,
    from: &str,
    token: u32,
    units: u64,
) -> Result<ethereum_client_plugin::api::MoveIn, String> {
    host.intent(
        "movein_quote",
        psio::to_pssz(&(from.to_string(), token, units)),
    )
    .map(|answer| psio::from_pssz(&answer).unwrap())
}

fn send(host: &mut Played, from: &str, token: u32, units: u64) -> Result<String, String> {
    host.intent(
        "movein_send",
        psio::to_pssz(&(from.to_string(), token, units)),
    )
    .map(|answer| psio::from_pssz(&answer).unwrap())
}

/// The requests that sent a transaction, since they were last taken.
fn sent_raw(asked: &[Asked]) -> usize {
    asked
        .iter()
        .filter(|one| String::from_utf8_lossy(&one.body).contains("eth_sendRawTransaction"))
        .count()
}

/// `approve(spender, amount)` of a coin, from her address: sent by the
/// test itself, to leave an allowance behind.
fn approve(rig: &mut Rig, coin: &str, amount: u128, nonce: u64) {
    let me = rig.host.vault.address("ethereum", &path(0));
    let mut data = vec![0x09, 0x5e, 0xa7, 0xb3];
    data.extend_from_slice(&[0; 12]);
    data.extend_from_slice(&evm::address_bytes(&rig.node.vault).unwrap());
    data.extend_from_slice(&evm::word_of(amount));
    let tx = evm::Tx {
        chain_id: 1337,
        nonce,
        tip: evm::word_of(1_000_000_000),
        max_fee: evm::word_of(100_000_000_000),
        gas: 100_000,
        to: evm::address_bytes(coin).unwrap(),
        value: evm::ZERO,
        data,
    };
    let digest = tx.digest();
    let signature: [u8; 64] = rig
        .host
        .vault
        .sign("ethereum", &path(0), &digest)
        .try_into()
        .unwrap();
    let parity = evm::parity(&digest, &signature, &evm::address_bytes(&me).unwrap()).unwrap();
    rig.node.ask(
        "eth_sendRawTransaction",
        json!([evm::data_text(&tx.signed(parity, &signature))]),
    );
}

/// What the coin's contract says the vault may take of her coins.
fn allowance(rig: &Rig, coin: &str) -> Word {
    let me = rig.host.vault.address("ethereum", &path(0));
    let mut data = own::ALLOWANCE_SELECTOR.to_vec();
    data.extend_from_slice(&[0; 12]);
    data.extend_from_slice(&evm::address_bytes(&me).unwrap());
    data.extend_from_slice(&[0; 12]);
    data.extend_from_slice(&evm::address_bytes(&rig.node.vault).unwrap());
    let call = json!([{ "to": format!("0x{coin}"), "data": evm::data_text(&data) }, "latest"]);
    evm::word(&evm::data(&rig.node.ask("eth_call", call)).unwrap()).unwrap()
}

/// FROM THE WALLET, ONE REVIEW AND ONE PRESS, FOR ETH AND FOR A COIN, and
/// then her own proof of each: sent, in a block, final, proofs ready,
/// credited, EACH FROM A READ SHE CAUSED.
///
/// - ETH: the review lists the one transaction (the vault's `deposit`),
///   its fee and the bridge's; the press has the vault sign it and sends
///   it; the row says "sent" at once.
/// - THE TETHER-LIKE COIN, with an unspent allowance of another amount
///   left behind: the review lists THREE transactions in order (the
///   allowance set to nothing, the allowance, the deposit), the vault is
///   asked ONCE for the three signatures, and the node takes all three.
///   (That coin refuses to change an allowance that is not nothing, as
///   Tether does: without the first, the second would fail.)
/// - A second press of either finds no review and sends nothing.
/// - NOTHING IS READ BECAUSE TIME PASSED: with the deposits in their
///   blocks and Ethereum making them final meanwhile, the rows say what
///   they said until she reads; a read before finality says when to come
///   back; a read after it makes the proofs; a press each credits them,
///   in the model's own bridge, with every witness checked.
///
/// The faults this catches: a transaction the EVM refuses (a field, the
/// order, an allowance not reset); more or fewer transactions sent than
/// reviewed; a second send; the vault asked more than once; a state that
/// changes with no read; a deposit of the wallet's that the bridge's rule
/// does not take (the account, the coin, the units).
#[test]
fn a_move_in_from_the_wallet_is_one_review_and_one_press_and_then_her_own_proof() {
    let mut rig = Rig::start(&[1]);
    // (The bridge has announced another fee: 1%, none of it the
    // publisher's. The plugin reads the terms once, here, and from then on
    // is told of a change by the bridge's event: `tests/live.rs`.)
    rig.model.borrow_mut().next_fee = (100, 0, 1_700_090_000);
    rig.host.open_wallet("", 1).unwrap();
    let me = rig.host.vault.address("ethereum", &path(0));
    let from = format!("0x{me}");
    let (tether, vault) = (rig.node.tether_like.clone(), rig.node.vault.clone());
    rig.node.give(&["give-eth", &from, "5000000000000000000"]);
    rig.node
        .give(&["give-coins", &format!("0x{tether}"), &from, "900000000"]);
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    rig.asked();

    // ETH: 0.02 (2,000,000 units of 8 places).
    let before = rig.node.head();
    let quoted = review(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap();
    assert_eq!(quoted.txs.len(), 1, "{quoted:?}");
    assert_eq!(quoted.txs[0].to, vault);
    assert_eq!(quoted.txs[0].nonce, 0);
    assert_eq!(
        evm::small_u128(&evm::word(&quoted.amount).unwrap()),
        Some(20_000_000_000_000_000)
    );
    assert_eq!(quoted.server, NODE);
    // The bridge's fee: 0.1%, half of it the publisher's; and what she is
    // credited if her proof is brought over once the announced fee
    // applies, with when that is.
    assert_eq!(
        (quoted.bridge_fee, quoted.publisher_part, quoted.credited),
        (2_000, 1_000, 1_998_000)
    );
    assert_eq!(
        (quoted.next_fee_at, quoted.next_credited),
        (1_700_090_000, 1_980_000)
    );
    assert_eq!(quoted.fee_most, quoted.txs[0].fee_most);
    assert!(evm::word(&quoted.fee_most).unwrap() > evm::ZERO);
    // THE REVIEW SENT NOTHING and signed nothing.
    let asked = rig.asked();
    assert_eq!(sent_raw(&asked), 0);
    assert!(asked.iter().all(|one| one.what == "outside"), "{asked:?}");
    assert_eq!(rig.node.head(), before);
    assert_eq!(moves(&mut shown, &mut rig.host)["deposits"], json!([]));
    // Something else than was reviewed is not sent.
    let other = send(&mut rig.host, &from, ETH_TOKEN, 2_000_001).unwrap_err();
    assert!(other.contains("review it first"), "{other}");
    assert_eq!(rig.node.head(), before);
    assert!(rig.asked().is_empty());

    // THE PRESS.
    let quoted = review(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap();
    rig.asked();
    let eth_hash = send(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap();
    let asked = rig.asked();
    assert_eq!(
        asked.iter().filter(|one| one.what == "vault_sign").count(),
        1,
        "the vault is asked once"
    );
    assert_eq!(sent_raw(&asked), 1);
    assert_eq!(rig.node.head(), before + 1);
    let eth_block = rig.node.head();
    let row_now = row(&mut shown, &mut rig.host, &eth_hash);
    assert_eq!(state(&row_now), move_state::SENT, "{row_now}");
    assert_eq!(row_now["started"], json!(true));
    assert_eq!(
        (
            n(&row_now["token"]),
            n(&row_now["units"]),
            row_now["account"].clone()
        ),
        (ETH_TOKEN as u64, 2_000_000, json!(USER))
    );
    assert_eq!(
        said(&row_now),
        "Sent to Ethereum. Come back in a minute: it is in a block then."
    );
    // What the node took is the deposit the review listed, for her account.
    let receipt = rig.node.ask(
        "eth_getTransactionReceipt",
        json!([format!("0x{eth_hash}")]),
    );
    assert_eq!(receipt["status"], json!("0x1"), "{receipt}");
    assert!(evm::quantity_small(&receipt["gasUsed"]).unwrap() <= quoted.txs[0].gas);
    // A SECOND PRESS: the review was taken by the first; nothing is sent.
    let second = send(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap_err();
    assert!(second.contains("review it first"), "{second}");
    assert_eq!(rig.node.head(), eth_block);
    assert!(rig.asked().is_empty());

    // THE COIN: an allowance of 7 is left behind, unspent.
    approve(&mut rig, &tether, 7, 1);
    assert_eq!(allowance(&rig, &tether), evm::word_of(7));
    let before = rig.node.head();
    let quoted = review(&mut rig.host, &from, TETHER_TOKEN, 250_000_000).unwrap();
    assert_eq!(quoted.txs.len(), 3, "{quoted:?}");
    assert_eq!(
        quoted
            .txs
            .iter()
            .map(|tx| tx.to.as_str())
            .collect::<Vec<_>>(),
        [tether.as_str(), tether.as_str(), vault.as_str()]
    );
    assert_eq!(
        quoted.txs.iter().map(|tx| tx.nonce).collect::<Vec<_>>(),
        [2, 3, 4]
    );
    assert!(
        quoted.txs[0].text.contains("back to nothing"),
        "{}",
        quoted.txs[0].text
    );
    assert_eq!(
        (quoted.txs[1].gas, quoted.txs[2].gas),
        (own::APPROVE_GAS, own::DEPOSIT_TOKEN_GAS),
        "what follows a transaction that is in no block yet has the stated bound"
    );
    // (The three fees together are what the review says it may cost.)
    let total = quoted.txs.iter().fold(evm::ZERO, |sum, tx| {
        evm::add(&sum, &evm::word(&tx.fee_most).unwrap()).unwrap()
    });
    assert_eq!(evm::word(&quoted.fee_most).unwrap(), total);
    // The fee as it is now, and what she is credited if her proof is
    // brought over once the announced fee applies.
    assert_eq!(
        (quoted.bridge_fee, quoted.publisher_part, quoted.credited),
        (250_000, 125_000, 249_750_000)
    );
    assert_eq!(
        (quoted.next_fee_at, quoted.next_credited),
        (1_700_090_000, 247_500_000)
    );
    assert_eq!(rig.node.head(), before);
    rig.asked();
    // Two presses at once: the first waits at the node; the second finds
    // no review.
    rig.host.hold = true;
    let body = psio::to_pssz(&(from.clone(), TETHER_TOKEN, 250_000_000u64));
    let first = rig.host.begin("movein_send", body.clone());
    assert_eq!(rig.host.waiting(), 1, "the first transaction waits");
    let second = rig.host.begin("movein_send", body);
    let refused = rig.host.end(second).expect("answered at once").unwrap_err();
    assert!(refused.contains("review it first"), "{refused}");
    // (The played host notes one call as under way at a time, and the
    // second call's end cleared it: the first call's name is written back
    // by hand. What `asked` holds the three requests to below is so this
    // line's word for the call they were asked in, not the host's.)
    rig.host.during = "movein_send".to_string();
    rig.host.release();
    let coin_hash: String = psio::from_pssz(&rig.host.end(first).unwrap().unwrap()).unwrap();
    let asked = rig.asked();
    assert_eq!(
        asked.iter().filter(|one| one.what == "vault_sign").count(),
        1,
        "the vault is asked once, for the three"
    );
    assert_eq!(sent_raw(&asked), 3);
    assert_eq!(rig.node.head(), before + 3);
    let coin_block = rig.node.head();
    for place in 0..3 {
        let block = rig.node.block(before + 1 + place);
        let receipt = rig.node.ask(
            "eth_getTransactionReceipt",
            json!([block["transactions"][0]]),
        );
        assert_eq!(
            receipt["status"],
            json!("0x1"),
            "transaction {place}: {receipt}"
        );
        assert!(
            evm::quantity_small(&receipt["gasUsed"]).unwrap() <= quoted.txs[place as usize].gas,
            "transaction {place} used more gas than the review allowed it"
        );
    }
    // The vault took exactly what was allowed: nothing is left allowed.
    assert_eq!(allowance(&rig, &tether), evm::ZERO);
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &coin_hash)),
        move_state::SENT
    );

    // A NODE THAT ANSWERS WITH ANOTHER DEPOSIT THAN THE ONE SENT (the
    // coin's, said as credited to another account) is not believed: what
    // this wallet sent is known here. FAULT CAUGHT: her row made to show,
    // and then to bring over, a stranger's deposit under her own
    // transaction's hash.
    rig.host.tamper = Some(receipts_changed(coin_block, 0, |receipt| {
        for log in receipt["logs"].as_array_mut().unwrap() {
            let mut data = evm::data(&log["data"]).unwrap();
            if data.len() == 128 {
                data[56..64].copy_from_slice(&account("bobjones").value.to_be_bytes());
                log["data"] = json!(evm::data_text(&data));
            }
        }
    }));
    rig.read().unwrap();
    let lied_to = row(&mut shown, &mut rig.host, &coin_hash);
    assert_eq!(state(&lied_to), move_state::SENT, "{lied_to}");
    assert_eq!(lied_to["account"], json!(USER), "{lied_to}");
    assert_eq!(said(&lied_to), own::NOT_THE_ONE_SENT);
    // THAT IT MADE NO DEPOSIT AT ALL (her transaction succeeded, and
    // its receipt is answered with no event of the vault's) is believed
    // no more: the row is not over, and nothing is lost from the list.
    rig.host.tamper = Some(receipts_changed(coin_block, 0, |receipt| {
        receipt["logs"] = json!([]);
    }));
    rig.read().unwrap();
    let lied_to = row(&mut shown, &mut rig.host, &coin_hash);
    assert_eq!(state(&lied_to), move_state::SENT, "{lied_to}");
    assert_eq!(said(&lied_to), own::NOT_THE_ONE_SENT);
    // THAT IT FAILED is the node's word, and is said: the row is over.
    // NAMED AGAIN BY ITS HASH, it is read again AS THE DEPOSIT SHE SENT:
    // what was sent stayed known (a row that had forgotten it would
    // believe no answer at all, or any).
    rig.host.tamper = Some(receipts_changed(coin_block, 0, |receipt| {
        receipt["status"] = json!("0x0");
    }));
    rig.read().unwrap();
    let lied_to = row(&mut shown, &mut rig.host, &coin_hash);
    assert_eq!(state(&lied_to), move_state::NOTHING, "{lied_to}");
    assert_eq!(
        said(&lied_to),
        "This transaction failed in its block: nothing was deposited."
    );
    rig.host.tamper = None;
    rig.add(&coin_hash).unwrap();
    let again = row(&mut shown, &mut rig.host, &coin_hash);
    assert_eq!(
        (state(&again), &again["started"], &again["account"]),
        (move_state::IN_BLOCK, &json!(true), &json!(USER)),
        "{again}"
    );
    assert_eq!(
        (n(&again["token"]), n(&again["units"])),
        (TETHER_TOKEN as u64, 250_000_000)
    );

    // SHE COMES BACK AT ONCE: both are in their blocks, and not final.
    rig.read().unwrap();
    for (hash, block) in [(&eth_hash, eth_block), (&coin_hash, coin_block)] {
        let row_now = row(&mut shown, &mut rig.host, hash);
        assert_eq!(state(&row_now), move_state::IN_BLOCK, "{row_now}");
        assert_eq!(n(&row_now["block"]), block);
        assert!(
            said(&row_now).starts_with(&format!("In Ethereum block {block}. Ethereum has made final up to block "))
                && said(&row_now).ends_with("Ethereum makes this final about 15 minutes after it is in a block: come back then."),
            "{row_now}"
        );
    }
    let coin_row = row(&mut shown, &mut rig.host, &coin_hash);
    assert_eq!(
        (n(&coin_row["token"]), n(&coin_row["units"])),
        (TETHER_TOKEN as u64, 250_000_000)
    );
    assert!(rig.host.submitted.is_empty());

    // ETHEREUM MAKES THEM FINAL MEANWHILE, AND NOTHING IS READ BECAUSE
    // TIME PASSED: with the list open, by the client's clock a quarter of
    // an hour goes by, and nobody is asked anything.
    rig.asked();
    let reads = rig.model.borrow().proving_reads;
    let shown_before = moves(&mut shown, &mut rig.host);
    rig.node.wait_final(coin_block);
    for _ in 0..15 {
        broker::advance(60_000);
        rig.host.pump();
    }
    assert!(
        rig.asked().is_empty(),
        "something was asked with nothing pressed"
    );
    assert_eq!(rig.model.borrow().proving_reads, reads);
    assert_eq!(moves(&mut shown, &mut rig.host), shown_before);
    assert!(rig.host.submitted.is_empty());

    // SHE COMES BACK: the proofs are made. The first to be brought over
    // carries the finality; the other then stands on a block the relay
    // holds.
    rig.read().unwrap();
    for hash in [&eth_hash, &coin_hash] {
        let row_now = row(&mut shown, &mut rig.host, hash);
        assert_eq!(state(&row_now), move_state::READY, "{row_now}");
        assert_eq!(n(&row_now["short"]), 0);
    }
    assert!(rig.host.submitted.is_empty());
    // THE COIN'S FIRST. Its block is the very block Ethereum made final,
    // so its proof is the finality and its receipt, and no header between
    // them: the one shape of a proof that has no header in it, published
    // here and taken by the model's relay and bridge.
    let checked = rig.model.borrow().checked.len();
    rig.bring(&coin_hash).unwrap();
    {
        let model = rig.model.borrow();
        let kinds = &model.checked[checked..];
        let (last, before) = kinds.split_last().expect("a proof was published");
        assert!(
            *last == "Receipt" && !before.is_empty() && before.iter().all(|kind| *kind == "Update"),
            "the coin's proof: {kinds:?}"
        );
    }
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &coin_hash)),
        move_state::CREDITED
    );
    // (The relay moved on with that: the other proof was made for the
    // relay as it was, and is not sent; a read makes it anew, from the
    // block the relay now holds.)
    let stale = rig.bring(&eth_hash).unwrap_err();
    assert!(stale.contains("the relay has moved on"), "{stale}");
    rig.read().unwrap();
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &eth_hash)),
        move_state::READY
    );
    let checked = rig.model.borrow().checked.len();
    rig.bring(&eth_hash).unwrap();
    {
        let model = rig.model.borrow();
        let kinds = &model.checked[checked..];
        assert!(
            kinds.last() == Some(&"Receipt")
                && kinds.contains(&"Header")
                && !kinds.contains(&"Update"),
            "the proof of the ETH, under a block the relay holds: {kinds:?}"
        );
    }
    assert_eq!(
        state(&row(&mut shown, &mut rig.host, &eth_hash)),
        move_state::CREDITED
    );
    let found = rig.node.deposits();
    let ids: BTreeSet<u64> = found
        .iter()
        .filter(|deposit| deposit.hash == eth_hash || deposit.hash == coin_hash)
        .map(|deposit| deposit.id)
        .collect();
    assert_eq!(ids.len(), 2);
    let model = rig.model.borrow();
    assert_eq!(model.credited, ids);
    assert_eq!(model.stopped, None);
    assert!(model.checked.contains(&"Update"));
    // What the vault's own events say was deposited is what was reviewed.
    let of = |hash: &str| found.iter().find(|deposit| deposit.hash == hash).unwrap();
    assert_eq!(
        (of(&eth_hash).coin.as_str(), of(&eth_hash).units),
        (ZEROS, 2_000_000)
    );
    assert_eq!(
        (of(&coin_hash).coin.as_str(), of(&coin_hash).units),
        (tether.as_str(), 250_000_000)
    );
}

/// WHAT A REVIEW REFUSES, in words, with nothing signed and nothing
/// sent: more of a coin than the address holds; an amount of nothing; an
/// address that is not the wallet's; a coin the bridge does not have;
/// ETH's own amount with no fee on top. And a coin whose allowance is
/// already exactly the amount is reviewed as the deposit alone.
#[test]
fn a_review_refuses_what_cannot_be_sent_and_lists_only_what_is_needed() {
    let mut rig = Rig::start(&[1]);
    rig.host.open_wallet("", 1).unwrap();
    // (The wallet's opening asked the vault for her address: taken here,
    // so that what follows is what the reviews asked.)
    rig.asked();
    let me = rig.host.vault.address("ethereum", &path(0));
    let from = format!("0x{me}");
    let coin = rig.node.test_coin.clone();
    rig.node.give(&["give-eth", &from, "1000000000000000000"]);
    rig.node.give(&[
        "give-coins",
        &format!("0x{coin}"),
        &from,
        "5000000000000000000",
    ]);
    let refused = |rig: &mut Rig, from: &str, token: u32, units: u64| {
        review(&mut rig.host, from, token, units).unwrap_err()
    };
    // (5 of the coin are 500,000,000 units of 8 places.)
    let why = refused(&mut rig, &from, COIN_TOKEN, 500_000_001);
    assert!(
        why.contains("more than this address holds of the coin"),
        "{why}"
    );
    let why = refused(&mut rig, &from, COIN_TOKEN, 0);
    assert!(why.contains("more than nothing"), "{why}");
    let why = refused(&mut rig, &format!("0x{}", "12".repeat(20)), COIN_TOKEN, 1);
    assert!(why.contains("not an address of the wallet"), "{why}");
    let why = refused(&mut rig, &from, 99, 1);
    assert!(why.contains("no coin with the token 99"), "{why}");
    // All her ETH but a little, and the fee on top of it is not there:
    // the node would take it (the amount is there), and it is the fee
    // counted here that is not.
    let why = refused(&mut rig, &from, ETH_TOKEN, 99_999_999);
    assert_eq!(
        why,
        "this address holds the amount, and not Ethereum's fee on top of it"
    );
    // More ETH than she holds: the node says the deposit would fail.
    let why = refused(&mut rig, &from, ETH_TOKEN, 100_000_001);
    assert!(why.starts_with("the node says it would fail: "), "{why}");
    let asked = rig.asked();
    assert!(asked.iter().all(|one| one.what == "outside"), "{asked:?}");
    assert_eq!(sent_raw(&asked), 0);

    // No allowance: the allowance and the deposit.
    let quoted = review(&mut rig.host, &from, COIN_TOKEN, 100_000_000).unwrap();
    assert_eq!(quoted.txs.len(), 2, "{quoted:?}");
    assert_eq!(quoted.txs[0].to, coin);
    assert_eq!(
        evm::small_u128(&evm::word(&quoted.amount).unwrap()),
        Some(1_000_000_000_000_000_000)
    );
    // The allowance is exactly the amount already: the deposit alone.
    approve(&mut rig, &coin, 1_000_000_000_000_000_000, 0);
    let quoted = review(&mut rig.host, &from, COIN_TOKEN, 100_000_000).unwrap();
    assert_eq!(quoted.txs.len(), 1, "{quoted:?}");
    assert_eq!(quoted.txs[0].to, rig.node.vault);
    assert_eq!(quoted.txs[0].nonce, 1);
    // A terminal has no vault: the review can be had, and the send says
    // that nothing was signed.
    rig.host.vault.state = None;
    let unsigned = send(&mut rig.host, &from, COIN_TOKEN, 100_000_000).unwrap_err();
    assert!(unsigned.contains("no vault"), "{unsigned}");
    assert_eq!(sent_raw(&rig.host.asked()), 0);
}

/// Her Ethereum node's answers to requests of `method`, changed on their
/// way: `change` is handed each such request and the answer to it, with
/// how many such requests came before it; an answer it makes `null` is
/// left out of the batch's answer.
fn answers_changed(
    method: &'static str,
    mut change: impl FnMut(usize, &Value, &mut Value) + 'static,
) -> Box<dyn FnMut(&Asked, Vec<u8>) -> Vec<u8>> {
    let mut seen = 0;
    Box::new(move |asked: &Asked, body: Vec<u8>| -> Vec<u8> {
        let (Ok(Value::Array(requests)), Ok(Value::Array(mut answers))) = (
            serde_json::from_slice::<Value>(&asked.body),
            serde_json::from_slice::<Value>(&body),
        ) else {
            return body;
        };
        for request in requests.iter().filter(|r| r["method"] == json!(method)) {
            if let Some(answer) = answers.iter_mut().find(|a| a["id"] == request["id"]) {
                change(seen, request, answer);
            }
            seen += 1;
        }
        answers.retain(|answer| !answer.is_null());
        serde_json::to_vec(&answers).unwrap()
    })
}

/// A node's refusal of one request, as JSON-RPC says one.
fn refused_with(answer: &mut Value, why: &str) {
    *answer = json!({
        "jsonrpc": "2.0",
        "id": answer["id"],
        "error": { "code": -32000, "message": why },
    });
}

/// Whether a request is a call of the coin's `allowance` (the other call
/// a review makes of a coin is `balanceOf`).
fn asks_the_allowance(request: &Value) -> bool {
    request["params"][0]["data"]
        .as_str()
        .is_some_and(|data| data.starts_with(&evm::data_text(&own::ALLOWANCE_SELECTOR)))
}

/// WHAT HER NODE OR THE BRIDGE DOES NOT SAY PLAINLY IS NO REVIEW, and each
/// is said in its own words, with nothing signed and nothing sent:
///
/// - the coin's contract does not say what her address holds of it (an
///   answer that is no number, or its refusal), or what the vault may
///   take of it;
/// - figures for the fee that cannot be counted: a base fee whose double
///   is beyond 64 bits, a tip that takes it beyond, an estimate of the gas
///   that a fifth more takes beyond, and (for a coin, which takes two
///   transactions) a count of her transactions with no number after it;
/// - an answer her node did not give, or gave as something that is no
///   number: said OF THE NODE, by its name;
/// - a fee of the bridge's that is no fee it can have (more than 1%, a
///   publisher's part of more than all of it, a number that is none of
///   16 bits).
///
/// The faults this catches: a review made of a figure that wrapped round
/// (a fee of nearly nothing shown for one that is beyond counting); a
/// coin's deposit reviewed with no allowance where the contract said
/// nothing of one; a node's unusable answer said as "it would fail"; a
/// fee shown that the bridge would not take.
#[test]
fn what_her_node_or_the_bridge_does_not_say_plainly_is_no_review() {
    let mut rig = Rig::start(&[1]);
    rig.host.open_wallet("", 1).unwrap();
    let me = rig.host.vault.address("ethereum", &path(0));
    let from = format!("0x{me}");
    let coin = rig.node.test_coin.clone();
    rig.node.give(&["give-eth", &from, "1000000000000000000"]);
    rig.node.give(&[
        "give-coins",
        &format!("0x{coin}"),
        &from,
        "5000000000000000000",
    ]);
    rig.asked();
    let before = rig.node.head();
    let result = |value: Value| {
        move |_: usize, _: &Value, answer: &mut Value| answer["result"] = value.clone()
    };
    let none = |_: usize, _: &Value, answer: &mut Value| *answer = Value::Null;
    let not_answering = |why: &str| format!("{NODE} is not answering: {why}.");
    let beyond = "the node's figures for the fee are beyond counting".to_string();
    let holds = "the coin's contract did not say what this address holds of it".to_string();
    let most = json!("0xffffffffffffffff");
    type Lie = Box<dyn FnMut(&Asked, Vec<u8>) -> Vec<u8>>;
    let cases: Vec<(&str, u32, Lie, String)> = vec![
        (
            "what she holds of the coin is no number",
            COIN_TOKEN,
            answers_changed("eth_call", |_, request, answer| {
                if !asks_the_allowance(request) {
                    answer["result"] = json!("0x");
                }
            }),
            holds.clone(),
        ),
        (
            "the contract refuses to say what she holds",
            COIN_TOKEN,
            answers_changed("eth_call", |_, request, answer| {
                if !asks_the_allowance(request) {
                    refused_with(answer, "execution reverted");
                }
            }),
            holds,
        ),
        (
            "what the vault may take is no number",
            COIN_TOKEN,
            answers_changed("eth_call", |_, request, answer| {
                if asks_the_allowance(request) {
                    answer["result"] = json!("0x01");
                }
            }),
            "the coin's contract did not say what the vault may take of it".to_string(),
        ),
        (
            "no answer to a call of the coin",
            COIN_TOKEN,
            answers_changed("eth_call", |_, request, answer| {
                if asks_the_allowance(request) {
                    *answer = Value::Null;
                }
            }),
            not_answering("it did not answer eth_call"),
        ),
        (
            "a base fee whose double is beyond counting",
            ETH_TOKEN,
            answers_changed(
                "eth_feeHistory",
                result(json!({ "baseFeePerGas": ["0x1", "0x8000000000000000"] })),
            ),
            beyond.clone(),
        ),
        (
            "a tip that takes the fee beyond counting",
            ETH_TOKEN,
            answers_changed("eth_maxPriorityFeePerGas", result(most.clone())),
            beyond.clone(),
        ),
        (
            "an estimate that a fifth more takes beyond counting",
            ETH_TOKEN,
            answers_changed("eth_estimateGas", result(most.clone())),
            beyond.clone(),
        ),
        (
            "no number after her count of transactions, and two to send",
            COIN_TOKEN,
            answers_changed("eth_getTransactionCount", result(most.clone())),
            beyond,
        ),
        (
            "an estimate that is no number",
            ETH_TOKEN,
            answers_changed("eth_estimateGas", result(json!("soon"))),
            not_answering("its answer to eth_estimateGas is not a number"),
        ),
        (
            "no estimate",
            ETH_TOKEN,
            answers_changed("eth_estimateGas", none),
            not_answering("it did not answer eth_estimateGas"),
        ),
        (
            "a fee history with no base fee",
            ETH_TOKEN,
            answers_changed("eth_feeHistory", result(json!({ "baseFeePerGas": [] }))),
            not_answering("its answer to eth_feeHistory names no base fee"),
        ),
        (
            "what she holds of ETH is no amount",
            ETH_TOKEN,
            answers_changed("eth_getBalance", result(json!("much"))),
            not_answering("its answer to eth_getBalance is not an amount"),
        ),
        (
            "a tip of more than 64 bits",
            ETH_TOKEN,
            answers_changed(
                "eth_maxPriorityFeePerGas",
                result(json!("0x10000000000000000")),
            ),
            not_answering("its answer to eth_maxPriorityFeePerGas is not a number"),
        ),
        (
            "a count of her transactions that is no number",
            ETH_TOKEN,
            answers_changed("eth_getTransactionCount", result(json!(7))),
            not_answering("its answer to eth_getTransactionCount is not a number"),
        ),
    ];
    for (what, token, lie, words) in cases {
        rig.host.tamper = Some(lie);
        let units = 1_000_000;
        let why = review(&mut rig.host, &from, token, units).unwrap_err();
        assert_eq!(why, words, "{what}");
        // (What was no review is none to send.)
        rig.host.tamper = None;
        let unsent = send(&mut rig.host, &from, token, units).unwrap_err();
        assert!(unsent.contains("review it first"), "{what}: {unsent}");
        let asked = rig.asked();
        assert!(
            asked.iter().all(|one| one.what == "outside"),
            "{what}: {asked:?}"
        );
        assert_eq!(sent_raw(&asked), 0, "{what}");
    }
    // (The last number a count of her transactions can be, with ONE to
    // send, is a review: it is the number after it that there is none of.)
    rig.host.tamper = Some(answers_changed("eth_getTransactionCount", result(most)));
    let quoted = review(&mut rig.host, &from, ETH_TOKEN, 1_000_000).unwrap();
    assert_eq!(quoted.txs[0].nonce, u64::MAX);
    rig.host.tamper = None;
    assert_eq!(rig.node.head(), before);

    // THE BRIDGE'S FEE, as its query service says it.
    for terms in [(101, 5000), (10, 10_001), (65_546, 5000), (10, 70_536)] {
        let mut rig = Rig::start(&[1]);
        rig.model.borrow_mut().terms = terms;
        rig.host.open_wallet("", 1).unwrap();
        rig.node.give(&["give-eth", &from, "1000000000000000000"]);
        let why = review(&mut rig.host, &from, ETH_TOKEN, 1_000_000).unwrap_err();
        assert_eq!(why, "the bridge's fee cannot be read", "{terms:?}");
    }
    // (And a fee it announced.)
    for next in [(101, 5000, 1_700_090_000), (10, 10_001, 1_700_090_000)] {
        let mut rig = Rig::start(&[1]);
        rig.model.borrow_mut().next_fee = next;
        rig.host.open_wallet("", 1).unwrap();
        rig.node.give(&["give-eth", &from, "1000000000000000000"]);
        let why = review(&mut rig.host, &from, ETH_TOKEN, 1_000_000).unwrap_err();
        assert_eq!(why, "the bridge's fee cannot be read", "{next:?}");
    }
    // (No fee announced; a fee it announced under which she is credited
    // the same, only the publisher's part being another, or an amount so
    // small that both fees round to the same: the review says no time.
    // Where she is credited another amount, it says the time.)
    for (next, units, said) in [
        ((10, 5000, 0), 1_000_000, (0, 999_000, 999_000)),
        ((10, 0, 1_700_090_000), 1_000_000, (0, 999_000, 999_000)),
        ((11, 5000, 1_700_090_000), 900, (0, 900, 900)),
        (
            (11, 5000, 1_700_090_000),
            1_000_000,
            (1_700_090_000, 998_900, 999_000),
        ),
    ] {
        let mut rig = Rig::start(&[1]);
        rig.model.borrow_mut().next_fee = next;
        rig.host.open_wallet("", 1).unwrap();
        rig.node.give(&["give-eth", &from, "1000000000000000000"]);
        let quoted = review(&mut rig.host, &from, ETH_TOKEN, units).unwrap();
        assert_eq!(
            (quoted.next_fee_at, quoted.next_credited, quoted.credited),
            said,
            "{next:?}"
        );
    }
}

/// A PRESS SIGNS AND SENDS NOTHING WHERE THE VAULT, THE WALLET OR THE LIST
/// IS NOT AS IT WAS REVIEWED. Each is a review and a press, and after each
/// her node has been sent nothing and her list is as it was:
///
/// - the vault answers with a signature too few, or one too many, or one
///   that is not 64 bytes;
/// - it signs with another key than her address's (a wallet whose phrase
///   changed under its name);
/// - it is locked when the signature is asked: its own refusal, and the
///   wallet then says the vault is locked;
/// - another wallet is shown when she presses than the one the review was
///   made for: there is no review to send, and the vault is not asked;
/// - twenty deposits are on their way already: said BEFORE the vault is
///   asked; with one taken off the list, a review and a press send;
/// - the press names another amount, coin or address than the review, or
///   the bridge names another Ethereum network by then: there is no such
///   review to send, nobody is asked, AND THE REVIEW STAYS for the press
///   that names what was reviewed.
///
/// The faults this catches: a transaction sent with a signature that is
/// not hers (the node would refuse it, or worse, take it from another
/// address); a transaction signed with the key of the wallet now shown
/// for an address of another; a deposit sent that the list has no room
/// to follow.
#[test]
fn a_press_signs_and_sends_nothing_where_the_vault_or_the_list_is_not_as_reviewed() {
    let mut rig = Rig::start(&[1]);
    rig.host
        .vault
        .seeds
        .insert("imported/1".to_string(), bip39_seed(OTHER_PHRASE));
    rig.host.open_wallet("", 1).unwrap();
    let me = rig.host.vault.address("ethereum", &path(0));
    let from = format!("0x{me}");
    rig.node.give(&["give-eth", &from, "5000000000000000000"]);
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let mut wallet = Shown::open(&mut rig.host, 2, "{ wallet { vault vaultSaid } }");
    let before = rig.node.head();
    // A review, then what the press says; and how often the vault was
    // asked to sign in it.
    let pressed = |rig: &mut Rig| -> (String, usize) {
        review(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap();
        rig.asked();
        let why = send(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap_err();
        let asked = rig.asked();
        assert_eq!(sent_raw(&asked), 0, "{why}");
        assert_eq!(rig.node.head(), before, "{why}");
        let signs = asked.iter().filter(|one| one.what == "vault_sign").count();
        (why, signs)
    };
    let not_each = "the vault's answer is not a signature for each transaction: nothing was sent";
    rig.host.vault.garbles = Some(|mut signatures| {
        signatures.pop();
        signatures
    });
    assert_eq!(pressed(&mut rig), (not_each.to_string(), 1));
    rig.host.vault.garbles = Some(|mut signatures| {
        signatures.push(signatures[0].clone());
        signatures
    });
    assert_eq!(pressed(&mut rig), (not_each.to_string(), 1));
    rig.host.vault.garbles = Some(|mut signatures| {
        signatures[0].pop();
        signatures
    });
    assert_eq!(
        pressed(&mut rig),
        (
            "the vault's answer is not a signature: nothing was sent".to_string(),
            1
        )
    );
    rig.host.vault.garbles = None;
    rig.host.vault.signs_as = Some("imported/1".to_string());
    assert_eq!(
        pressed(&mut rig),
        (
            "the vault's signature was not used (the signature is not this address's): nothing was sent"
                .to_string(),
            1
        )
    );
    rig.host.vault.signs_as = None;
    // Locked when the signature is asked.
    rig.host.vault.locks = true;
    let (why, signs) = pressed(&mut rig);
    assert!(why.starts_with("vault-locked"), "{why}");
    assert_eq!(signs, 1);
    let said = wallet.now(&mut rig.host);
    assert_eq!(
        said["data"]["wallet"],
        json!({
            "vault": ethereum_client_plugin::api::vault::LOCKED,
            "vaultSaid": "Your vault is locked.",
        }),
        "{said}"
    );
    rig.host.vault.locks = false;
    rig.host.open_wallet("", 0).unwrap();
    // Another wallet is shown at the press than at the review.
    review(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap();
    rig.host.open_wallet("imported/1", 1).unwrap();
    rig.asked();
    let why = send(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap_err();
    assert_eq!(
        why,
        "review it first: what is sent is the review you were shown, once"
    );
    assert!(rig.asked().is_empty(), "nobody is asked");
    // (Her own wallet shown again: the review is gone all the same.)
    rig.host.open_wallet("ethereum", 0).unwrap();
    rig.asked();
    let why = send(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap_err();
    assert!(why.contains("review it first"), "{why}");
    assert!(rig.asked().is_empty(), "nobody is asked");
    assert_eq!(moves(&mut shown, &mut rig.host)["deposits"], json!([]));

    // TWENTY ARE ON THEIR WAY ALREADY.
    let unknown = |n: u64| format!("{:064x}", 0xb000 + n);
    for n in 0..20 {
        rig.add(&unknown(n)).unwrap();
    }
    assert_eq!(
        pressed(&mut rig),
        (
            "20 deposits are on their way already: bring one over, or take one off the list"
                .to_string(),
            0
        )
    );
    rig.forget(&unknown(0)).unwrap();
    review(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap();
    let hash = send(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap();
    assert_eq!(rig.node.head(), before + 1);
    let all = moves(&mut shown, &mut rig.host);
    assert_eq!(all["deposits"].as_array().unwrap().len(), 20);
    assert_eq!(all["deposits"][0]["hash"], json!(hash), "{all}");

    // SOMETHING ELSE THAN WAS REVIEWED IS NOT SENT, AND THE REVIEW STAYS:
    // another amount, another coin, another of her addresses. Nobody is
    // asked; the press for what was reviewed then sends it. (And a review
    // is not sent where the bridge names another Ethereum network than
    // the one it was made on.)
    rig.forget(&unknown(1)).unwrap();
    review(&mut rig.host, &from, ETH_TOKEN, 3_000_000).unwrap();
    rig.asked();
    let another = format!("0x{}", rig.host.vault.address("ethereum", &path(1)));
    let not_reviewed = "review it first: what is sent is the review you were shown, once";
    for (what, from_now, token, units) in [
        ("another amount", &from, ETH_TOKEN, 3_000_001),
        ("another coin", &from, TETHER_TOKEN, 3_000_000),
        ("another address", &another, ETH_TOKEN, 3_000_000),
    ] {
        assert_eq!(
            send(&mut rig.host, from_now, token, units).unwrap_err(),
            not_reviewed,
            "{what}"
        );
        assert!(rig.asked().is_empty(), "{what}: nobody is asked");
    }
    send(&mut rig.host, &from, ETH_TOKEN, 3_000_000).unwrap();
    assert_eq!(rig.node.head(), before + 2);

    // (The bridge on another network: with no view open the plugin holds
    // nothing of the bridge's terms, and reads them at each call.)
    let mut rig = Rig::start(&[1]);
    rig.host.open_wallet("", 1).unwrap();
    rig.node.give(&["give-eth", &from, "5000000000000000000"]);
    let before = rig.node.head();
    review(&mut rig.host, &from, ETH_TOKEN, 3_000_000).unwrap();
    rig.asked();
    rig.model.borrow_mut().chain = 1338;
    assert_eq!(
        send(&mut rig.host, &from, ETH_TOKEN, 3_000_000).unwrap_err(),
        not_reviewed,
        "another network"
    );
    assert!(rig.asked().is_empty(), "another network: nobody is asked");
    assert_eq!(rig.node.head(), before);
}

/// A SEND HER NODE DOES NOT TAKE WHOLE SAYS HOW FAR IT CAME, AND WHAT MAY
/// BE OUT IS KEPT. The transactions of a review are sent in order, each
/// after the node took the one before:
///
/// - THE NODE REFUSES ONE (the first, her count of transactions having
///   moved on since the review; then the second): said in the node's
///   words with which of how many it was, what it was, and what went out
///   before it; nothing after it is sent, and no deposit is listed (the
///   deposit itself never went out).
/// - IT IS NOT ALLOWED ANY MORE (at the first; after the first): nothing
///   more is sent, said with what went out before; the list of nodes says
///   it is not allowed.
/// - NO ANSWER TO ONE THAT IS NOT THE DEPOSIT (an answer with nothing in
///   it; an HTTP failure): it may or may not have been taken, nothing
///   after it is sent, and no deposit is listed.
/// - NO ANSWER TO THE DEPOSIT ITSELF (the node silent; an answer with
///   nothing in it; an answer longer than the client takes): it may be
///   out, so IT IS KEPT AMONG HER DEPOSITS and said so; a read then says
///   whether it is in a block. (The one the node did take, whose answer
///   was too long, is found in its block; the ones it never had are not
///   in a block yet.)
///
/// The faults this catches: a later transaction sent after one the node
/// did not take (an allowance left behind for a deposit that never
/// follows, or a deposit sent with no allowance); a deposit that went out
/// and is on no list, so that she can never bring it over; a row listed
/// for a deposit that was never sent.
#[test]
fn a_send_her_node_does_not_take_whole_says_how_far_it_came_and_keeps_what_may_be_out() {
    let mut rig = Rig::start(&[1]);
    rig.host.open_wallet("", 1).unwrap();
    let me = rig.host.vault.address("ethereum", &path(0));
    let from = format!("0x{me}");
    let tether = rig.node.tether_like.clone();
    rig.node.give(&["give-eth", &from, "5000000000000000000"]);
    rig.node
        .give(&["give-coins", &format!("0x{tether}"), &from, "900000000"]);
    let mut shown = Shown::open(&mut rig.host, 1, MOVES_QUERY);
    let mut nodes = Shown::open(
        &mut rig.host,
        2,
        "{ servers { servers { address allowed answering } } }",
    );
    let node_now = |nodes: &mut Shown, host: &mut Played| -> (Value, Value) {
        let said = nodes.now(host);
        let node = said["data"]["servers"]["servers"]
            .as_array()
            .unwrap_or_else(|| panic!("no list of nodes: {said}"))
            .iter()
            .find(|node| node["address"] == json!(NODE))
            .unwrap_or_else(|| panic!("{NODE} is not listed: {said}"))
            .clone();
        (node["allowed"].clone(), node["answering"].clone())
    };
    let listed = |shown: &mut Shown, host: &mut Played| -> usize {
        moves(shown, host)["deposits"].as_array().unwrap().len()
    };
    // A review of so much of the coin: its transactions' numbers, and
    // what each is.
    let reviewed = |rig: &mut Rig, units: u64, nonces: &[u64]| -> Vec<String> {
        let quoted = review(&mut rig.host, &from, TETHER_TOKEN, units).unwrap();
        assert_eq!(
            quoted.txs.iter().map(|tx| tx.nonce).collect::<Vec<_>>(),
            nonces,
            "{quoted:?}"
        );
        rig.asked();
        quoted.txs.into_iter().map(|tx| tx.text).collect()
    };
    // A press whose first transaction the node takes, and whose second
    // finds `then` in the node's place (or the node not allowed).
    let pressed_with_the_second_at = |rig: &mut Rig, units: u64, then: Option<Outside>| -> String {
        let head = rig.node.head();
        rig.host.hold = true;
        let press = rig.host.begin(
            "movein_send",
            psio::to_pssz(&(from.clone(), TETHER_TOKEN, units)),
        );
        assert_eq!(rig.host.waiting(), 1, "the first waits");
        rig.host.step();
        assert_eq!(rig.host.waiting(), 1, "the second waits");
        assert_eq!(rig.node.head(), head + 1, "the node took the first");
        match then {
            Some(other) => {
                rig.host.outside.insert(NODE.to_string(), other);
            }
            None => {
                rig.host.allowed.remove(NODE);
            }
        }
        rig.host.release();
        let why = rig.host.end(press).expect("answered").unwrap_err();
        rig.host
            .outside
            .insert(NODE.to_string(), Outside::Devnode(rig.node.port));
        rig.host.allowed.insert(NODE.to_string());
        assert_eq!(sent_raw(&rig.asked()), 2, "{why}");
        assert_eq!(rig.node.head(), head + 1, "{why}");
        why
    };

    // An allowance of 7 is left behind, unspent: a review is of three.
    approve(&mut rig, &tether, 7, 0);
    // THE NODE REFUSES THE FIRST: her count of transactions moved on
    // after the review (the test itself sends one from her address, which
    // sets the allowance to nothing).
    let texts = reviewed(&mut rig, 100_000_000, &[1, 2, 3]);
    approve(&mut rig, &tether, 0, 1);
    let head = rig.node.head();
    let why = send(&mut rig.host, &from, TETHER_TOKEN, 100_000_000).unwrap_err();
    let (begins, ends) = (
        format!("the node refused transaction 1 of 3 ({}): ", texts[0]),
        ". Nothing was sent.",
    );
    assert!(
        why.starts_with(&begins) && why.ends_with(ends) && why.len() > begins.len() + ends.len(),
        "{why}"
    );
    assert_eq!(sent_raw(&rig.asked()), 1);
    assert_eq!(rig.node.head(), head);
    assert_eq!(listed(&mut shown, &mut rig.host), 0);
    assert_eq!(
        node_now(&mut nodes, &mut rig.host),
        (json!(true), json!(true)),
        "a node that refuses a transaction answers"
    );

    // IT REFUSES THE SECOND, the deposit (no allowance is left: the
    // allowance, then the deposit).
    let texts = reviewed(&mut rig, 100_000_000, &[2, 3]);
    let refusal =
        br#"[{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"nonce too low"}}]"#;
    let why = pressed_with_the_second_at(
        &mut rig,
        100_000_000,
        Some(Outside::Status(200, refusal.to_vec())),
    );
    assert_eq!(
        why,
        format!(
            "the node refused transaction 2 of 2 ({}): nonce too low. The 1 before it of 2 were sent, and the deposit itself was not.",
            texts[1]
        )
    );
    assert_eq!(listed(&mut shown, &mut rig.host), 0);
    assert_eq!(allowance(&rig, &tether), evm::word_of(100_000_000));

    // NO ANSWER TO THE SECOND OF THREE (the allowance of 100 is of
    // another amount: set to nothing, set, and the deposit).
    reviewed(&mut rig, 200_000_000, &[3, 4, 5]);
    let why = pressed_with_the_second_at(
        &mut rig,
        200_000_000,
        Some(Outside::Status(200, b"[]".to_vec())),
    );
    assert_eq!(
        why,
        format!("{NODE} gave no answer to transaction 2 of 3: it may or may not have taken it, and nothing after it was sent.")
    );
    assert_eq!(listed(&mut shown, &mut rig.host), 0);
    assert_eq!(allowance(&rig, &tether), evm::ZERO);

    // NOT ALLOWED ANY MORE, after the first of two.
    reviewed(&mut rig, 200_000_000, &[4, 5]);
    let why = pressed_with_the_second_at(&mut rig, 200_000_000, None);
    assert!(
        why.starts_with("not-allowed")
            && why.ends_with(&format!(
                "you have not allowed this app to reach {NODE}. The 1 before it of 2 were sent, and the deposit itself was not."
            )),
        "{why}"
    );
    assert_eq!(listed(&mut shown, &mut rig.host), 0);
    assert_eq!(
        node_now(&mut nodes, &mut rig.host).0,
        json!(false),
        "the list of nodes says it is not allowed"
    );
    assert_eq!(allowance(&rig, &tether), evm::word_of(200_000_000));

    // AN HTTP FAILURE AT THE FIRST OF THREE (the allowance of 200 is of
    // another amount than 50).
    reviewed(&mut rig, 50_000_000, &[5, 6, 7]);
    let head = rig.node.head();
    rig.host
        .outside
        .insert(NODE.to_string(), Outside::Status(500, b"down".to_vec()));
    let why = send(&mut rig.host, &from, TETHER_TOKEN, 50_000_000).unwrap_err();
    rig.host
        .outside
        .insert(NODE.to_string(), Outside::Devnode(rig.node.port));
    assert_eq!(
        why,
        format!("{NODE} gave no answer to transaction 1 of 3 (it answered HTTP 500): it may or may not have taken it, and nothing after it was sent.")
    );
    assert_eq!(sent_raw(&rig.asked()), 1);
    assert_eq!(rig.node.head(), head);
    assert_eq!(listed(&mut shown, &mut rig.host), 0);
    assert_eq!(
        node_now(&mut nodes, &mut rig.host).1,
        json!(false),
        "the list of nodes says it is not answering"
    );

    // ETH, WHOSE ONE TRANSACTION IS THE DEPOSIT. Not allowed: nothing
    // went out, and nothing is listed.
    let eth = |rig: &mut Rig| {
        let quoted = review(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap();
        assert_eq!(quoted.txs.len(), 1);
        rig.asked();
    };
    let kept = "It is kept among your deposits: a read will say if it is in a block.";
    eth(&mut rig);
    rig.host.allowed.remove(NODE);
    let why = send(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap_err();
    rig.host.allowed.insert(NODE.to_string());
    assert!(
        why.starts_with("not-allowed")
            && why.ends_with(&format!(
                "you have not allowed this app to reach {NODE}. Nothing was sent."
            )),
        "{why}"
    );
    assert_eq!(listed(&mut shown, &mut rig.host), 0);
    // The node silent: the deposit may be out, and is kept.
    eth(&mut rig);
    rig.host.outside.insert(NODE.to_string(), Outside::Silent);
    let why = send(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap_err();
    rig.host
        .outside
        .insert(NODE.to_string(), Outside::Devnode(rig.node.port));
    assert_eq!(
        why,
        format!("{NODE} gave no answer to the deposit (it did not answer (the host did not answer in time)). It may or may not have taken it. {kept}")
    );
    assert_eq!(rig.node.head(), head);
    let all = moves(&mut shown, &mut rig.host);
    assert_eq!(all["deposits"].as_array().unwrap().len(), 1, "{all}");
    let silent = all["deposits"][0].clone();
    assert_eq!(
        (state(&silent), &silent["started"], n(&silent["units"])),
        (move_state::SENT, &json!(true), 2_000_000),
        "{silent}"
    );
    assert_eq!(
        said(&silent),
        "Sent to Ethereum. Come back in a minute: it is in a block then."
    );
    let silent = silent["hash"].as_str().unwrap().to_string();
    // (The node never had it: a read says it is in no block yet.)
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &silent);
    assert_eq!(state(&row_now), move_state::SENT, "{row_now}");
    assert_eq!(
        said(&row_now),
        format!("Not in a block yet, as {NODE} says. Come back in a minute.")
    );
    rig.forget(&silent).unwrap();
    // An answer longer than the client takes: the node TOOK the deposit.
    eth(&mut rig);
    let cap = rig.host.cap;
    rig.host.cap = 16;
    let why = send(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap_err();
    rig.host.cap = cap;
    assert_eq!(
        why,
        format!("{NODE} gave no answer to the deposit (its answer was too long). It may or may not have taken it. {kept}")
    );
    assert_eq!(rig.node.head(), head + 1, "the node took it");
    let all = moves(&mut shown, &mut rig.host);
    assert_eq!(all["deposits"].as_array().unwrap().len(), 1, "{all}");
    let taken = all["deposits"][0]["hash"].as_str().unwrap().to_string();
    rig.read().unwrap();
    let row_now = row(&mut shown, &mut rig.host, &taken);
    assert_eq!(state(&row_now), move_state::IN_BLOCK, "{row_now}");
    assert_eq!(n(&row_now["block"]), head + 1);
    // An answer with nothing in it: kept too.
    eth(&mut rig);
    rig.host
        .outside
        .insert(NODE.to_string(), Outside::Status(200, b"[]".to_vec()));
    let why = send(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap_err();
    rig.host
        .outside
        .insert(NODE.to_string(), Outside::Devnode(rig.node.port));
    assert_eq!(
        why,
        format!("{NODE} gave no answer to the deposit. It may or may not have taken it. {kept}")
    );
    assert_eq!(listed(&mut shown, &mut rig.host), 2);
    assert_eq!(rig.node.head(), head + 1);
}

// ---------------------------------------------------------------------------
// WHAT THE PAGE'S TESTS READ
// ---------------------------------------------------------------------------

/// The two queries the page ships for this (`site/src/queries`).
const MOVES_PAGE: &str = include_str!("../../site/src/queries/moves.graphql");
const BEACONS_PAGE: &str = include_str!("../../site/src/queries/beacons.graphql");

/// THE TERMINAL VIEW'S QUERY for this, as its source has it
/// (`cli/src/queries.rs`, `pub mod moves`): read from there, so that the
/// bytes kept for its tests are answers to the very text it is built with.
fn moves_of_the_terminal() -> String {
    let source = include_str!("../../cli/src/queries.rs");
    let from = source
        .find("pub mod moves,")
        .expect("the terminal view's `moves` query");
    let rest = &source[from..];
    let begins = rest.find("query = \"").expect("its text") + "query = \"".len();
    let ends = begins + rest[begins..].find('"').expect("its end");
    rest[begins..ends].to_string()
}

/// As `page_queries.rs` keeps them: the bytes are a file beside the page's
/// tests, written anew with `PSIO_WRITE_FIXTURES=1`, and held to what the
/// plugin says on every run.
fn kept(name: &str, bytes: &[u8]) {
    kept_in("site/src/fixtures", name, bytes)
}

/// The same, beside the terminal view's tests (`cli/tests/fixtures`).
fn keep_for_the_terminal(name: &str, shown: &mut Shown, host: &mut Played) -> Value {
    let now = shown.now(host);
    assert_eq!(now["errors"], json!(null), "{name}: {now}");
    kept_in("cli/tests/fixtures", name, &shown.raw);
    now["data"].clone()
}

fn kept_in(folder: &str, name: &str, bytes: &[u8]) {
    let file = format!("{}/../{folder}/{name}.bin", env!("CARGO_MANIFEST_DIR"));
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{name}: what the plugin says changed; write the file again and run the tests of {folder}"
    );
}

fn keep(name: &str, shown: &mut Shown, host: &mut Played) -> Value {
    let now = shown.now(host);
    assert_eq!(now["errors"], json!(null), "{name}: {now}");
    kept(name, &shown.raw);
    now["data"].clone()
}

/// THE PAGE'S TESTS READ THE PLUGIN'S OWN ANSWERS (`site/src/fixtures/
/// moves.*` and `beacons.*`): the answers of one played session, with the
/// development node as Ethereum, to the two queries the page ships, each
/// in the state its name says. A change of what the plugin says fails
/// here until the files are written again.
#[test]
fn what_the_pages_tests_read_of_a_deposit_on_its_way() {
    kept("moves.request", &Prepared::new(MOVES_PAGE).request("{}"));
    kept(
        "beacons.request",
        &Prepared::new(BEACONS_PAGE).request("{}"),
    );
    // A network the app names no beacon node for; and Ethereum itself.
    let mut host = Played::start(USER, 1337);
    let mut beacons = Shown::open(&mut host, 12, BEACONS_PAGE);
    let said = keep("beacons.none.answer", &mut beacons, &mut host);
    assert_eq!(said["beacons"]["servers"], json!([]));
    let mut moves = Shown::open(&mut host, 11, MOVES_PAGE);
    let said = keep("moves.none.answer", &mut moves, &mut host);
    assert_eq!(said["moves"]["deposits"], json!([]));
    let mut host = Played::start(USER, 1);
    let mut beacons = Shown::open(&mut host, 12, BEACONS_PAGE);
    let said = keep("beacons.mainnet.answer", &mut beacons, &mut host);
    assert_eq!(said["beacons"]["servers"].as_array().unwrap().len(), 2);

    // (The terminal view reads the same states through its own query: the
    // deposits, and her own two nodes.)
    let terminal = moves_of_the_terminal();
    {
        let mut host = Played::start(USER, 1337);
        let mut shown = Shown::open(&mut host, 13, &terminal);
        let said = keep_for_the_terminal("moves.none.answer", &mut shown, &mut host);
        assert_eq!(said["moves"]["deposits"], json!([]));
        assert_eq!(
            (&said["servers"]["own"], &said["beacons"]["own"]),
            (&json!(""), &json!(""))
        );
    }

    // The session: her own beacon node, named and never allowed; the
    // evidence's deposit named by its hash.
    let mut rig = Rig::start(&[1]);
    let deposit = rig.eth_deposit();
    let mut moves = Shown::open(&mut rig.host, 11, MOVES_PAGE);
    let mut beacons = Shown::open(&mut rig.host, 12, BEACONS_PAGE);
    let mut of_terminal = Shown::open(&mut rig.host, 13, &terminal);
    let said = keep("beacons.own.answer", &mut beacons, &mut rig.host);
    assert_eq!(said["beacons"]["servers"][0]["allowed"], json!(null));
    rig.host.allowed.remove(BEACON);
    rig.add(&deposit.hash).unwrap();
    let said = keep("moves.beacon-not-allowed.answer", &mut moves, &mut rig.host);
    assert_eq!(
        n(&said["moves"]["deposits"][0]["state"]),
        move_state::IN_BLOCK as u64
    );
    let said = keep("beacons.not-allowed.answer", &mut beacons, &mut rig.host);
    assert_eq!(said["beacons"]["servers"][0]["allowed"], json!(false));
    // Allowed, and silent.
    rig.host.allowed.insert(BEACON.to_string());
    rig.host.outside.insert(BEACON.to_string(), Outside::Silent);
    rig.read().unwrap();
    let said = keep("beacons.not-answering.answer", &mut beacons, &mut rig.host);
    assert_eq!(said["beacons"]["servers"][0]["answering"], json!(false));
    // Answering: the proof is ready.
    rig.host
        .outside
        .insert(BEACON.to_string(), Outside::Devnode(rig.node.port));
    rig.read().unwrap();
    let said = keep("moves.ready.answer", &mut moves, &mut rig.host);
    assert_eq!(
        n(&said["moves"]["deposits"][0]["state"]),
        move_state::READY as u64
    );
    let said = keep_for_the_terminal("moves.ready.answer", &mut of_terminal, &mut rig.host);
    assert_eq!(
        n(&said["moves"]["deposits"][0]["state"]),
        move_state::READY as u64
    );
    assert_eq!(
        (&said["servers"]["own"], &said["beacons"]["own"]),
        (&json!(NODE), &json!(BEACON))
    );
    let said = keep("beacons.answering.answer", &mut beacons, &mut rig.host);
    assert_eq!(said["beacons"]["servers"][0]["answering"], json!(true));
    // A read under way (her node has not answered yet): said so.
    rig.host.hold = true;
    let reading = rig.host.begin("deposit_read", psio::to_pssz(&()));
    let said = keep("moves.reading.answer", &mut moves, &mut rig.host);
    assert_eq!(said["moves"]["reading"], json!(true));
    rig.host.release();
    rig.host.end(reading).unwrap().unwrap();
    // Her Ethereum node does not answer: said of the read as a whole, and
    // what was read before is still shown.
    rig.host.outside.insert(NODE.to_string(), Outside::Silent);
    rig.read().unwrap();
    let said = keep("moves.no-node.answer", &mut moves, &mut rig.host);
    assert!(
        said["moves"]["said"]
            .as_str()
            .unwrap()
            .starts_with(&format!("{NODE} is not answering: ")),
        "{said}"
    );
    assert_eq!(
        (
            &said["moves"]["reading"],
            n(&said["moves"]["deposits"][0]["state"])
        ),
        (&json!(false), move_state::READY as u64)
    );
    rig.host
        .outside
        .insert(NODE.to_string(), Outside::Devnode(rig.node.port));
    rig.read().unwrap();
    // The press, under way; and done.
    rig.host.hold_submits = true;
    let press = rig
        .host
        .begin("deposit_bring", psio::to_pssz(&(deposit.hash.clone(),)));
    let said = keep("moves.bringing.answer", &mut moves, &mut rig.host);
    assert_eq!(said["moves"]["deposits"][0]["bringing"], json!(true));
    keep_for_the_terminal("moves.bringing.answer", &mut of_terminal, &mut rig.host);
    rig.host.release_submits();
    rig.host.end(press).unwrap().unwrap();
    let said = keep("moves.credited.answer", &mut moves, &mut rig.host);
    assert_eq!(
        n(&said["moves"]["deposits"][0]["state"]),
        move_state::CREDITED as u64
    );
    keep_for_the_terminal("moves.credited.answer", &mut of_terminal, &mut rig.host);
    // A transaction that is no deposit, named by its hash.
    let block = rig.node.block(2);
    let plain = block["transactions"][1].as_str().unwrap().to_string();
    rig.add(&plain).unwrap();
    let said = keep("moves.nothing.answer", &mut moves, &mut rig.host);
    assert_eq!(
        n(&said["moves"]["deposits"][0]["state"]),
        move_state::NOTHING as u64
    );
    let said = keep_for_the_terminal("moves.nothing.answer", &mut of_terminal, &mut rig.host);
    assert_eq!(said["moves"]["deposits"].as_array().unwrap().len(), 2);
    rig.forget(&plain).unwrap();
    rig.forget(&deposit.hash).unwrap();
    // One sent from the wallet: sent; then, read at once, in its block
    // and not final.
    rig.host.open_wallet("", 1).unwrap();
    let from = format!("0x{}", rig.host.vault.address("ethereum", &path(0)));
    rig.node.give(&["give-eth", &from, "5000000000000000000"]);
    review(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap();
    let hash = send(&mut rig.host, &from, ETH_TOKEN, 2_000_000).unwrap();
    let said = keep("moves.sent.answer", &mut moves, &mut rig.host);
    assert_eq!(said["moves"]["deposits"][0]["hash"], json!(hash));
    assert_eq!(said["moves"]["deposits"][0]["started"], json!(true));
    rig.read().unwrap();
    let said = keep("moves.in-block.answer", &mut moves, &mut rig.host);
    assert_eq!(
        n(&said["moves"]["deposits"][0]["state"]),
        move_state::IN_BLOCK as u64
    );
    assert!(
        said["moves"]["deposits"][0]["said"]
            .as_str()
            .unwrap()
            .ends_with(own::NOT_FINAL_WORDS),
        "{said}"
    );
}
