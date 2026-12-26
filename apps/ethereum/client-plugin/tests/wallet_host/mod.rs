//! The host of the wallet's tests, played: the user's VAULT (its state, its
//! wallets, a public key and a signature for a path), the client's
//! `outside` call with the person's list of allowed hosts, an ETHEREUM
//! NODE behind it (one played here whose every answer the test chooses,
//! or the development node of `offchain/devnode` over HTTP), the plugin's
//! tables on the device, and the node's answer of the bridge.
//!
//! Everything the plugin asks of the vault and of an outside host is
//! WRITTEN DOWN with the name of the call of a view that was open when it
//! was asked ([`Played::log`]): a test holds that nothing is asked outside
//! the five intents that may.
//!
//! For a person's own proof of a deposit (`tests/own.rs`) it also plays,
//! where a test gives it a [`Network`]: the bridge's query service's word
//! on what is credited and what the relay holds, the relay's plugin (its
//! live answer, and `attach`), and the node that takes a transaction with
//! its evidence. And an outside host may be a BEACON node (a GET), may
//! answer more than the client takes ([`Played::cap`]), and may be made to
//! lie ([`Played::tamper`]).
//!
//! THE KEYS HERE ARE TEST KEYS. The phrase is the published test phrase
//! every development chain uses ("test test ... junk"): its keys are made
//! here, in the test, and are worth nothing anywhere.
#![allow(dead_code)]

use crate::live_host::*;
use ethereum_client_plugin::evm::{self, Word};
use psibase_client_plugin::envelope::{Envelope, ERROR, NEXT, OK};
use psibase_client_plugin::host::{self, api::args, OutsideResponse};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::store::Store;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The published test phrase of development chains (Hardhat's, Anvil's,
/// Ganache's default accounts are its keys on m/44'/60'/0'/0/n).
pub const PHRASE: &str = "test test test test test test test test test test test junk";
/// THE PUBLISHED ADDRESSES of that phrase on m/44'/60'/0'/0/0 to 4, as
/// Hardhat and Anvil print them at their start (with EIP-55's capitals).
/// Not made by this code.
pub const PUBLISHED: [&str; 5] = [
    "f39Fd6e51aad88F6F4ce6aB8827279cffFb92266",
    "70997970C51812dc3A010C7d01b50e0d17dc79C8",
    "3C44CdDdB6a900fa2b585dd299e03d12FA4293BC",
    "90F79bf6EB2c4f870365E785982E1f101E93b906",
    "15d34AAf54267DB7D7c367839AAf71A00a2C6A65",
];
/// Another phrase, for a wallet the person brought in. A TEST phrase too.
pub const OTHER_PHRASE: &str =
    "legal winner thank year wave sausage worth useful legal winner thank yellow";
/// When a played client starts (milliseconds since 1970).
pub const T0: u64 = 1_800_000_000_000;
pub const TOKEN: u32 = 7;
pub const VAULT_ADDRESS: &str = "00000000000000000000000000000000000000aa";

/// BIP39's seed of a phrase with no passphrase: PBKDF2 with HMAC-SHA512,
/// 2048 rounds, the salt `mnemonic`, 64 bytes (one block of it).
pub fn bip39_seed(phrase: &str) -> Vec<u8> {
    use hmac::{Hmac, Mac};
    let mac = |data: &[u8]| -> Vec<u8> {
        let mut mac = Hmac::<sha2::Sha512>::new_from_slice(phrase.as_bytes()).unwrap();
        mac.update(data);
        mac.finalize().into_bytes().to_vec()
    };
    let mut round = mac(b"mnemonic\x00\x00\x00\x01");
    let mut seed = round.clone();
    for _ in 1..2048 {
        round = mac(&round);
        for (seed, round) in seed.iter_mut().zip(&round) {
            *seed ^= round;
        }
    }
    seed
}

/// The user's vault, played.
pub struct Vault {
    /// What `vault_status` answers. None: the client has no vault call at
    /// all (a terminal).
    pub state: Option<u8>,
    /// Each wallet: its name, and the seed of its phrase.
    pub seeds: BTreeMap<String, Vec<u8>>,
    /// The vault was locked after it said it was ready: a key or a
    /// signature asked now fails `vault-locked`.
    pub locks: bool,
    /// It signs with this wallet's key whatever is asked (a wallet whose
    /// phrase is not the one its addresses were taken from).
    pub signs_as: Option<String>,
    /// A vault that does not answer as its interface says: the signatures
    /// it made, changed on their way.
    pub garbles: Option<fn(Vec<Vec<u8>>) -> Vec<Vec<u8>>>,
}

impl Vault {
    fn key(&self, seed: &str, path: &[u32]) -> bip32::XPrv {
        let mut key = bip32::XPrv::new(&self.seeds[seed]).unwrap();
        for step in path {
            key = key.derive_child(bip32::ChildNumber(*step)).unwrap();
        }
        key
    }
    /// BIP32's 78 bytes of the public key at a path.
    pub fn xpub(&self, seed: &str, path: &[u32]) -> Vec<u8> {
        let public = self.key(seed, path).public_key();
        let attrs = public.attrs();
        let mut bytes = vec![0x04, 0x88, 0xb2, 0x1e, attrs.depth];
        bytes.extend_from_slice(&attrs.parent_fingerprint);
        bytes.extend_from_slice(&attrs.child_number.to_bytes());
        bytes.extend_from_slice(&attrs.chain_code);
        bytes.extend_from_slice(&public.to_bytes());
        assert_eq!(bytes.len(), 78);
        bytes
    }
    /// The address at a path, made here from the key by k256: 40 hex digits.
    pub fn address(&self, seed: &str, path: &[u32]) -> String {
        let key = self.key(seed, path);
        let point = key.private_key().verifying_key().to_encoded_point(false);
        evm::hex(&ethrelay_core::keccak(&point.as_bytes()[1..])[12..])
    }
    /// A signature as the vault makes one: r then s, low s, RFC 6979, no
    /// recovery id.
    pub fn sign(&self, seed: &str, path: &[u32], digest: &[u8]) -> Vec<u8> {
        use k256::ecdsa::signature::hazmat::PrehashSigner;
        let key = self.key(self.signs_as.as_deref().unwrap_or(seed), path);
        let signature: k256::ecdsa::Signature = key.private_key().sign_prehash(digest).unwrap();
        assert!(signature.normalize_s().is_none(), "low s");
        signature.to_bytes().to_vec()
    }
}

/// A coin of the played node.
#[derive(Clone, Default)]
pub struct Coin {
    /// What it answers to `decimals()`, `symbol()` and `name()`; none: the
    /// call is refused.
    pub decimals: Option<Vec<u8>>,
    pub symbol: Option<Vec<u8>>,
    pub name: Option<Vec<u8>>,
    /// What each address holds of it.
    pub held: BTreeMap<String, Word>,
}

/// An ABI `string`.
pub fn abi_string(text: &str) -> Vec<u8> {
    let mut answer = evm::word_of(32).to_vec();
    answer.extend_from_slice(&evm::word_of(text.len() as u128));
    answer.extend_from_slice(text.as_bytes());
    answer.resize(64 + text.len().next_multiple_of(32), 0);
    answer
}

pub fn coin(decimals: u8, symbol: &str, name: &str) -> Coin {
    Coin {
        decimals: Some(evm::word_of(decimals as u128).to_vec()),
        symbol: Some(abi_string(symbol)),
        name: Some(abi_string(name)),
        held: BTreeMap::new(),
    }
}

/// An Ethereum node played here: every answer is the test's.
#[derive(Clone)]
pub struct Fake {
    pub chain_id: u64,
    /// Wei by address (40 hex digits), and each address's count.
    pub eth: BTreeMap<String, Word>,
    pub nonces: BTreeMap<String, u64>,
    pub coins: BTreeMap<String, Coin>,
    /// A transaction's receipt, by its hash: whether it did what it said,
    /// and its block.
    pub receipts: BTreeMap<String, (bool, u64)>,
    pub base_fee: u64,
    pub tip: u64,
    /// The gas `eth_estimateGas` answers, or the node's refusal.
    pub estimate: Result<u64, String>,
    /// Methods it refuses, each with these words.
    pub refuses: BTreeMap<String, String>,
    /// Methods it gives no answer to at all.
    pub omits: BTreeSet<String>,
    /// It answers a batch with one refusal.
    pub no_batches: bool,
    /// The transactions it was sent.
    pub taken: Vec<Vec<u8>>,
    /// The bridge's vault on this network (40 hex digits; empty: none is
    /// there), and what it keeps of a coin (its contract; forty zeros for
    /// ETH) for an address, in the coin's smallest part: what its
    /// `claimable(coin, recipient)` answers.
    pub vault: String,
    pub kept: BTreeMap<(String, String), Word>,
}

impl Fake {
    pub fn new(chain_id: u64) -> Fake {
        Fake {
            chain_id,
            eth: BTreeMap::new(),
            nonces: BTreeMap::new(),
            coins: BTreeMap::new(),
            receipts: BTreeMap::new(),
            base_fee: 1_000_000_000,
            tip: 100_000_000,
            estimate: Ok(21_000),
            refuses: BTreeMap::new(),
            omits: BTreeSet::new(),
            no_batches: false,
            taken: Vec::new(),
            vault: String::new(),
            kept: BTreeMap::new(),
        }
    }

    fn one(&mut self, request: &Value) -> Option<Value> {
        let id = request["id"].clone();
        let method = request["method"].as_str().unwrap();
        if self.omits.contains(method) {
            return None;
        }
        if let Some(why) = self.refuses.get(method) {
            return Some(
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": why } }),
            );
        }
        let params = &request["params"];
        let address = |value: &Value| value.as_str().unwrap().trim_start_matches("0x").to_string();
        let refused = |why: &str| {
            Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": 3, "message": why } }))
        };
        let result = match method {
            "eth_chainId" => json!(format!("0x{:x}", self.chain_id)),
            "eth_getBalance" => json!(evm::quantity_text(
                self.eth.get(&address(&params[0])).unwrap_or(&evm::ZERO)
            )),
            "eth_getTransactionCount" => json!(format!(
                "0x{:x}",
                self.nonces.get(&address(&params[0])).copied().unwrap_or(0)
            )),
            "eth_maxPriorityFeePerGas" => json!(format!("0x{:x}", self.tip)),
            "eth_feeHistory" => json!({
                "oldestBlock": "0x10",
                "baseFeePerGas": ["0x1", format!("0x{:x}", self.base_fee)],
                "gasUsedRatio": [0.5],
            }),
            "eth_estimateGas" => match &self.estimate {
                Ok(gas) => json!(format!("0x{gas:x}")),
                Err(why) => return refused(why),
            },
            "eth_call" => {
                let data = evm::data(&params[0]["data"]).unwrap();
                if !self.vault.is_empty()
                    && address(&params[0]["to"]) == self.vault
                    && data.len() == 68
                    && data[..4] == ethereum_client_plugin::logic::CLAIMABLE_SELECTOR
                {
                    let kept = self
                        .kept
                        .get(&(evm::hex(&data[16..36]), evm::hex(&data[48..68])))
                        .unwrap_or(&evm::ZERO);
                    return Some(
                        json!({ "jsonrpc": "2.0", "id": id, "result": evm::data_text(kept) }),
                    );
                }
                let Some(coin) = self.coins.get(&address(&params[0]["to"])) else {
                    // (No contract there: a call answers nothing.)
                    return Some(json!({ "jsonrpc": "2.0", "id": id, "result": "0x" }));
                };
                let said = match data[..4].try_into().unwrap() {
                    evm::DECIMALS => coin.decimals.clone(),
                    evm::SYMBOL => coin.symbol.clone(),
                    evm::NAME => coin.name.clone(),
                    evm::BALANCE_OF => Some(
                        coin.held
                            .get(&evm::hex(&data[16..36]))
                            .unwrap_or(&evm::ZERO)
                            .to_vec(),
                    ),
                    _ => None,
                };
                match said {
                    Some(said) => json!(evm::data_text(&said)),
                    None => return refused("execution reverted"),
                }
            }
            "eth_sendRawTransaction" => {
                let raw = evm::data(&params[0]).unwrap();
                let hash = evm::hash_of(&raw);
                self.taken.push(raw);
                json!(evm::data_text(&hash))
            }
            "eth_getTransactionReceipt" => match self.receipts.get(&address(&params[0])) {
                None => Value::Null,
                Some((good, block)) => json!({
                    "transactionHash": params[0],
                    "status": if *good { "0x1" } else { "0x0" },
                    "blockNumber": format!("0x{block:x}"),
                }),
            },
            other => panic!("the played node was asked {other}"),
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    /// The body of its answer to the body of a request.
    pub fn answer(&mut self, body: &[u8]) -> Vec<u8> {
        let requests: Vec<Value> = serde_json::from_slice(body).expect("a batch");
        if self.no_batches {
            return json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32600, "message": "batches are not taken here" } })
                .to_string()
                .into_bytes();
        }
        let answers: Vec<Value> = requests.iter().filter_map(|r| self.one(r)).collect();
        // (Some nodes answer a batch in another order: so does this one.)
        let answers: Vec<Value> = answers.into_iter().rev().collect();
        json!(answers).to_string().into_bytes()
    }
}

/// What is at an outside host.
pub enum Outside {
    /// A node played here.
    Node(Fake),
    /// The development node (`offchain/devnode`) listening on this port of
    /// this computer: the request (a POST of JSON-RPC, or a GET of one of
    /// its test beacon chain's routes) is sent on to it over plain HTTP, as
    /// the walk's https front does.
    Devnode(u16),
    /// Something that answers every request with this status and body.
    Status(u16, Vec<u8>),
    /// Nothing that answers: the client's failure of the kind `host`.
    Silent,
}

/// One thing the plugin asked of the vault or of an outside host.
#[derive(Debug, Clone)]
pub struct Asked {
    /// The call of a view that was open: empty for none.
    pub during: String,
    /// `outside`, or the vault's call.
    pub what: String,
    /// The outside host; empty for the vault.
    pub host: String,
    pub path: String,
    pub body: Vec<u8>,
}

/// A transaction the plugin opened, as the host and the relay's plugin
/// saw it.
#[derive(Debug, Clone, Default)]
pub struct Submitted {
    /// The call of a view that was open when it was opened.
    pub during: String,
    /// Its actions, in order: each method, and its packed arguments.
    pub actions: Vec<(String, Vec<u8>)>,
    /// The evidence the relay's plugin attached, in order: the fact it was
    /// handed, the witness, and the claim it answered.
    pub evidence: Vec<(String, Vec<u8>, Vec<u8>)>,
}

/// THE NETWORK ITSELF, where a test plays it (its own model of the bridge
/// and the relay): what the bridge's query service answers a read, what
/// the relay's plugin shows now, and what becomes of a transaction.
pub trait Network {
    /// A read of the bridge's query service: the members of `data`, or its
    /// refusal. None: not one this model answers ([`bridge_says`] does).
    fn read(&mut self, query: &str) -> Option<Result<String, String>>;
    /// The relay's plugin's answer to the bridge's plugin's live query, now.
    fn relay(&mut self) -> Vec<u8>;
    /// The node takes the transaction: its id. `Err`: its refusal, in the
    /// node's words (the kind first, as a host says it).
    fn submit(&mut self, transaction: &Submitted) -> Result<String, String>;
}

/// What waits for the test to let it go.
enum Held {
    /// An ask of the host: its kind, who was signed in when it was made
    /// (the tables on the device are that account's), and the ask.
    Ask(&'static str, String, Envelope),
    /// The relay's plugin's first answer to a live query of it.
    Watch(u64),
}

pub struct Played {
    /// The Ethereum network the bridge is bound to; 0: it is not set up.
    pub chain_id: u64,
    pub vault: Vault,
    pub outside: BTreeMap<String, Outside>,
    /// The hosts on the person's list for this app.
    pub allowed: BTreeSet<String>,
    /// The plugin's tables on the device: each account's own.
    pub stores: BTreeMap<String, Store>,
    pub log: Vec<Asked>,
    /// The call of a view that is open now.
    pub during: String,
    /// Requests to outside hosts wait until the test lets them go.
    pub hold: bool,
    /// With `hold`: EVERYTHING the plugin asks of its host waits, not only
    /// what it asks of outside hosts: a read of the node, its tables on
    /// the device, the vault, the relay's plugin's first answer, and a
    /// transaction handed to the node.
    pub hold_every: bool,
    held: Vec<Held>,
    /// The account whose tables an answer is of, where that is not who is
    /// signed in now (an ask that waited is answered for who made it).
    asking: Option<String>,
    next: u64,
    /// What the node answers a read of the bridge's query service, where
    /// a test says more than [`bridge_says`]: the members of `data`, or
    /// its refusal.
    pub reads: Option<fn(&str) -> Result<String, String>>,
    /// The most bytes of an outside host's answer the client takes: a
    /// longer one is refused as both real clients refuse it, in their
    /// words. (A real client's is `host::OUTSIDE_CAP`; a test makes it
    /// less to see what the plugin does with an answer that is too long.)
    pub cap: usize,
    /// AN OUTSIDE HOST THAT LIES: what it answered, changed on its way
    /// (what was asked, and the answer's body).
    pub tamper: Option<Box<dyn FnMut(&Asked, Vec<u8>) -> Vec<u8>>>,
    /// The network, where the test plays it.
    pub network: Option<Box<dyn Network>>,
    /// Every transaction the node was handed, in order (taken or refused).
    pub submitted: Vec<Submitted>,
    /// Transactions wait at the node until the test lets them go.
    pub hold_submits: bool,
    held_submits: Vec<(Envelope, u64)>,
    open: BTreeMap<u64, Submitted>,
    handles: u64,
    /// The bridge's plugin's live queries of the relay's plugin.
    watches: Vec<u64>,
}

/// What the node answers of the bridge: one that is bound to `chain_id`.
pub fn bridge_says(chain_id: u64) -> String {
    if chain_id == 0 {
        return r#""bridge":null,"coins":[],"batches":[]"#.to_string();
    }
    // (As the query service answers since the bridge has coins: its terms,
    // and ETH's coin with the token and the counts.)
    format!(
        r#""bridge":{{"chainId":{chain_id},"vault":"{VAULT_ADDRESS}","paused":false,"feeBps":10,"publisherBps":5000,"withdrawalFee":1000,"batchSize":2,"treasury":"treasury","signers":[{{"index":0,"provider":"sigone","address":"{a}"}},{{"index":1,"provider":"sigtwo","address":"{b}"}},{{"index":2,"provider":"sigtri","address":"{c}"}}],"batch":null}},"coins":[{{"token":{TOKEN},"contract":"{eth}","decimals":18,"places":8,"reserve":1000000,"locked":0}}],"batches":[]"#,
        a = "11".repeat(20),
        b = "22".repeat(20),
        c = "33".repeat(20),
        eth = "00".repeat(20),
    )
}

impl Played {
    /// A client, at [`T0`], where `user` is signed in, a bridge bound to `chain_id`,
    /// and a vault that is ready and holds the app's own wallet (the test
    /// phrase's keys) and nothing brought in.
    pub fn start(user: &str, chain_id: u64) -> Played {
        start_at(user, T0);
        // (The tables on the device are this host's to play.)
        play_tables(false);
        Played {
            chain_id,
            vault: Vault {
                state: Some(host::vault_state::UNLOCKED),
                seeds: [("ethereum".to_string(), bip39_seed(PHRASE))].into(),
                locks: false,
                signs_as: None,
                garbles: None,
            },
            outside: BTreeMap::new(),
            allowed: BTreeSet::new(),
            stores: BTreeMap::new(),
            log: Vec::new(),
            during: String::new(),
            hold: false,
            hold_every: false,
            held: Vec::new(),
            asking: None,
            next: 1000,
            reads: None,
            cap: host::OUTSIDE_CAP,
            tamper: None,
            network: None,
            submitted: Vec::new(),
            hold_submits: false,
            held_submits: Vec::new(),
            open: BTreeMap::new(),
            handles: 70,
            watches: Vec::new(),
        }
    }

    /// The same device, with the plugin started anew (a page that was
    /// loaded again): what is on the device is still there, and nothing
    /// the plugin held in memory is.
    pub fn again(&mut self, user: &str) {
        start_at(user, psibase_client_plugin::now_ms());
        play_tables(false);
        self.during.clear();
        self.held.clear();
        self.held_submits.clear();
        self.open.clear();
        self.watches.clear();
    }

    /// A node played here at `host`, which the person has allowed.
    pub fn node(&mut self, host: &str, fake: Fake) {
        self.outside.insert(host.to_string(), Outside::Node(fake));
        self.allowed.insert(host.to_string());
    }

    pub fn fake(&mut self, host: &str) -> &mut Fake {
        match self.outside.get_mut(host) {
            Some(Outside::Node(fake)) => fake,
            _ => panic!("no played node at {host}"),
        }
    }

    /// The tables of the account that is signed in, on this device.
    pub fn tables(&mut self) -> &mut Store {
        let user = self
            .asking
            .clone()
            .unwrap_or_else(psibase_client_plugin::rt::user);
        self.stores.entry(user).or_default()
    }

    /// Every byte kept on the device, of every account's tables.
    pub fn kept(&self) -> Vec<u8> {
        let mut all = Vec::new();
        for store in self.stores.values() {
            for (name, table) in &store.tables {
                all.extend_from_slice(name.as_bytes());
                for (key, row) in table {
                    all.extend_from_slice(key);
                    all.extend_from_slice(row);
                }
            }
        }
        all
    }

    fn noted(&mut self, what: &str, host: &str, path: &str, body: &[u8]) {
        self.log.push(Asked {
            during: self.during.clone(),
            what: what.to_string(),
            host: host.to_string(),
            path: path.to_string(),
            body: body.to_vec(),
        });
    }

    /// What was asked of the vault and of outside hosts since it was last
    /// taken.
    pub fn asked(&mut self) -> Vec<Asked> {
        std::mem::take(&mut self.log)
    }

    /// The requests to outside hosts since they were last taken: each
    /// host, and the JSON-RPC methods of its batch (of a GET: its path).
    pub fn requests(&mut self) -> Vec<(String, Vec<String>)> {
        self.asked()
            .into_iter()
            .filter(|asked| asked.what == "outside")
            .map(|asked| {
                if asked.body.is_empty() {
                    return (asked.host, vec![format!("GET {}", asked.path)]);
                }
                let batch: Vec<Value> = serde_json::from_slice(&asked.body).unwrap();
                let methods = batch
                    .iter()
                    .map(|r| r["method"].as_str().unwrap().to_string())
                    .collect();
                (asked.host, methods)
            })
            .collect()
    }

    fn outside(&mut self, asked: args::outside) -> (&'static str, Vec<u8>) {
        let failed = |kind: &str, why: &str| (ERROR, psio::to_pssz(&format!("{kind}: {why}")));
        // A JSON-RPC batch to an Ethereum node, or a GET of a beacon node:
        // nothing else is asked of an outside host.
        match asked.request.method.as_str() {
            "POST" => assert_eq!(asked.request.content_type, "application/json"),
            "GET" => assert!(
                asked.request.content_type.is_empty() && asked.request.body.is_empty(),
                "a GET has no body and no content type"
            ),
            other => panic!("an outside host was asked with {other}"),
        }
        assert!(asked.request.path.starts_with('/'));
        assert!(
            asked.request.body.len() <= host::OUTSIDE_CAP,
            "a request larger than the client takes"
        );
        // The person's list is for (the page's app, the plugin's app, the
        // host), matched exactly.
        if !self.allowed.contains(&asked.host) {
            return failed(
                "not-allowed",
                &format!("eth, through eth, may not contact {}", asked.host),
            );
        }
        let said = match self.outside.get_mut(&asked.host) {
            None | Some(Outside::Silent) => {
                return failed("host", "the host did not answer in time")
            }
            Some(Outside::Status(status, body)) => (*status, body.clone()),
            Some(Outside::Node(fake)) => (200, fake.answer(&asked.request.body)),
            Some(Outside::Devnode(port)) => {
                let sent = http(
                    *port,
                    &asked.request.method,
                    &asked.request.path,
                    &asked.request.body,
                );
                match sent {
                    Ok(said) => said,
                    Err(why) => return failed("host", &why),
                }
            }
        };
        let (status, mut body) = said;
        if let Some(tamper) = self.tamper.as_mut() {
            let what = Asked {
                during: self.during.clone(),
                what: "outside".to_string(),
                host: asked.host.clone(),
                path: asked.request.path.clone(),
                body: asked.request.body.clone(),
            };
            body = tamper(&what, body);
        }
        // (As both clients say it: `Supervisor/ui/src/host/outside.ts` and
        // `rust/clpsi/src/outside.rs`.)
        if body.len() > self.cap {
            return failed(
                "host",
                &format!("{} answered more than {} bytes", asked.host, self.cap),
            );
        }
        (
            OK,
            psio::to_pssz(&OutsideResponse {
                status,
                content_type: "application/json".to_string(),
                body,
            }),
        )
    }

    fn answer(&mut self, method: &str, e: &Envelope) -> (&'static str, Vec<u8>) {
        let locked = || {
            (
                ERROR,
                psio::to_pssz(&"vault-locked: the vault is locked".to_string()),
            )
        };
        let no_method = |method: &str| (ERROR, psio::to_pssz(&format!("no such method: {method}")));
        match method {
            "read" => {
                let asked: args::read = psio::from_pssz(&e.body).unwrap();
                let query = String::from_utf8(asked.request.body).unwrap();
                if let Some(said) = self.network.as_mut().and_then(|n| n.read(&query)) {
                    return match said {
                        Ok(members) => (OK, data(&members)),
                        Err(why) => (ERROR, psio::to_pssz(&why)),
                    };
                }
                if let Some(node) = self.reads {
                    return match node(&query) {
                        Ok(members) => (OK, data(&members)),
                        Err(why) => (ERROR, psio::to_pssz(&why)),
                    };
                }
                match query.contains("bridge {") {
                    true => (OK, data(&bridge_says(self.chain_id))),
                    false => (ERROR, psio::to_pssz(&format!("no answer to {query}"))),
                }
            }
            "table_get" => {
                let a: args::table_get = psio::from_pssz(&e.body).unwrap();
                (OK, psio::to_pssz(&self.tables().get(&a.table, &a.key)))
            }
            "table_range" => {
                let a: args::table_range = psio::from_pssz(&e.body).unwrap();
                (
                    OK,
                    psio::to_pssz(&self.tables().range(&a.table, &a.page).unwrap()),
                )
            }
            "table_apply" => {
                let a: args::table_apply = psio::from_pssz(&e.body).unwrap();
                (OK, psio::to_pssz(&self.tables().apply(&a.writes)))
            }
            "outside" => {
                let asked: args::outside = psio::from_pssz(&e.body).unwrap();
                self.noted(
                    "outside",
                    &asked.host,
                    &asked.request.path,
                    &asked.request.body,
                );
                self.outside(asked)
            }
            vault => {
                self.noted(vault, "", "", &e.body);
                let Some(state) = self.vault.state else {
                    return no_method(vault);
                };
                match vault {
                    "vault_status" => (OK, psio::to_pssz(&state)),
                    _ if state != host::vault_state::UNLOCKED || self.vault.locks => locked(),
                    // (Every name it has but the app's own: the plugin is
                    // not trusted to be told only names it shows.)
                    "vault_names" => {
                        let names: Vec<String> = self
                            .vault
                            .seeds
                            .keys()
                            .filter(|name| *name != "ethereum")
                            .cloned()
                            .collect();
                        (OK, psio::to_pssz(&names))
                    }
                    "vault_ticket" => {
                        let a: args::vault_ticket = psio::from_pssz(&e.body).unwrap();
                        (
                            OK,
                            psio::to_pssz(&format!(
                                "ticket-{}-{}",
                                a.kind,
                                a.seed.replace('/', ".")
                            )),
                        )
                    }
                    "vault_xpub" => {
                        let a: args::vault_xpub = psio::from_pssz(&e.body).unwrap();
                        assert!(a.key.tweak.is_empty());
                        (
                            OK,
                            psio::to_pssz(&self.vault.xpub(&a.key.seed, &a.key.path)),
                        )
                    }
                    "vault_sign" => {
                        let a: args::vault_sign = psio::from_pssz(&e.body).unwrap();
                        let signatures: Vec<Vec<u8>> = a
                            .items
                            .iter()
                            .map(|item| {
                                assert_eq!(item.kind, host::vault_sign_kind::ECDSA);
                                assert!(item.key.tweak.is_empty());
                                assert_eq!(item.digest.len(), 32);
                                self.vault
                                    .sign(&item.key.seed, &item.key.path, &item.digest)
                            })
                            .collect();
                        let signatures = match self.vault.garbles {
                            Some(garble) => garble(signatures),
                            None => signatures,
                        };
                        (OK, psio::to_pssz(&signatures))
                    }
                    other => panic!("the played vault was asked {other}"),
                }
            }
        }
    }

    /// Plays the host until the plugin asks nothing more.
    pub fn pump(&mut self) {
        const PLAYED: [&str; 10] = [
            "read",
            "table_get",
            "table_range",
            "table_apply",
            "vault_status",
            "vault_names",
            "vault_xpub",
            "vault_sign",
            "vault_ticket",
            "outside",
        ];
        for _ in 0..100_000 {
            let mut any = false;
            for method in PLAYED {
                for e in take(method) {
                    if self.hold && (method == "outside" || self.hold_every) {
                        let user = psibase_client_plugin::rt::user();
                        self.held.push(Held::Ask(method, user, e));
                        continue;
                    }
                    any = true;
                    let (how, body) = self.answer(method, &e);
                    reply(e.request, how, body);
                }
            }
            any |= self.play_network();
            if !any {
                return;
            }
        }
        panic!("the plugin never stopped asking");
    }

    /// The relay's plugin's word now, to every live query of it.
    pub fn relay_says(&mut self) {
        let Some(network) = self.network.as_mut() else {
            return;
        };
        let item = Live {
            block: 31,
            pending: false,
            followed: true,
            answer: network.relay(),
        };
        for request in self.watches.clone() {
            reply(request, NEXT, psio::to_pssz(&item));
        }
    }

    fn submit(&mut self, e: Envelope, handle: u64) {
        let transaction = self.open.remove(&handle).unwrap_or_default();
        let taken = self
            .network
            .as_mut()
            .expect("a network")
            .submit(&transaction);
        self.submitted.push(transaction);
        match taken {
            Ok(id) => {
                // (What the transaction changed the relay's own events
                // tell its plugin, before the node's answer is back.)
                self.relay_says();
                let applied = host::Applied {
                    id,
                    block: None,
                    answers: None,
                };
                reply(e.request, OK, psio::to_pssz(&applied));
            }
            Err(why) => reply(e.request, ERROR, psio::to_pssz(&why)),
        }
    }

    /// Where the test plays the network: the relay's plugin (its live
    /// answer, and `attach`) and the host's part in a transaction with
    /// evidence. Answers whether anything was asked.
    fn play_network(&mut self) -> bool {
        if self.network.is_none() {
            return false;
        }
        let mut any = false;
        for (request, _) in relay_queries() {
            any = true;
            if self.hold && self.hold_every {
                self.held.push(Held::Watch(request));
                continue;
            }
            self.watches.push(request);
            let answer = self.network.as_mut().unwrap().relay();
            let item = Live {
                block: 31,
                pending: false,
                followed: true,
                answer,
            };
            reply(request, NEXT, psio::to_pssz(&item));
        }
        for e in take("tx_open") {
            any = true;
            self.handles += 1;
            let opened = Submitted {
                during: self.during.clone(),
                ..Submitted::default()
            };
            self.open.insert(self.handles, opened);
            reply(e.request, OK, psio::to_pssz(&self.handles));
        }
        for e in take("tx_add") {
            any = true;
            let added: args::tx_add = psio::from_pssz(&e.body).unwrap();
            let transaction = self
                .open
                .get_mut(&added.handle)
                .expect("an open transaction");
            for action in added.actions {
                transaction.actions.push((action.method, action.data));
            }
            reply(e.request, OK, Vec::new());
        }
        for e in take("attach") {
            any = true;
            assert_eq!(e.to, RELAY, "the relay's plugin attaches the evidence");
            let asked: ethrelay_client_api::api::args::attach = psio::from_pssz(&e.body).unwrap();
            // (The claim as the relay's own code makes it of the fact.)
            let claim = serde_json::from_str::<ethrelay_core::Fact>(&asked.fact)
                .expect("a fact")
                .commitment()
                .to_vec();
            let transaction = self.open.get_mut(&asked.tx).expect("an open transaction");
            assert_eq!(
                transaction.evidence.len() + 1,
                transaction.actions.len(),
                "each action's evidence is attached after it"
            );
            transaction
                .evidence
                .push((asked.fact, asked.witness, claim.clone()));
            reply(e.request, OK, psio::to_pssz(&claim));
        }
        for e in take("tx_drop") {
            any = true;
            let dropped: args::tx_drop = psio::from_pssz(&e.body).unwrap();
            self.open.remove(&dropped.handle);
            reply(e.request, OK, Vec::new());
        }
        for e in take("tx_submit") {
            any = true;
            let handle = psio::from_pssz::<args::tx_submit>(&e.body).unwrap().handle;
            match self.hold_submits || (self.hold && self.hold_every) {
                true => self.held_submits.push((e, handle)),
                false => self.submit(e, handle),
            }
        }
        any
    }

    /// Lets the transactions that waited at the node go.
    pub fn release_submits(&mut self) {
        self.hold_submits = false;
        for (e, handle) in std::mem::take(&mut self.held_submits) {
            self.submit(e, handle);
        }
        self.pump();
    }

    /// How many transactions wait at the node.
    pub fn waiting_submits(&self) -> usize {
        self.held_submits.len()
    }

    /// Answers what waited: an ask for the account that made it, the
    /// relay's plugin's answer as it is now.
    fn let_go(&mut self) {
        for held in std::mem::take(&mut self.held) {
            match held {
                Held::Ask(method, user, e) => {
                    self.asking = Some(user);
                    let (how, body) = self.answer(method, &e);
                    self.asking = None;
                    reply(e.request, how, body);
                }
                Held::Watch(request) => {
                    self.watches.push(request);
                    let item = Live {
                        block: 31,
                        pending: false,
                        followed: true,
                        answer: self.network.as_mut().expect("a network").relay(),
                    };
                    reply(request, NEXT, psio::to_pssz(&item));
                }
            }
        }
        if self.hold_every && !self.hold_submits {
            for (e, handle) in std::mem::take(&mut self.held_submits) {
                self.submit(e, handle);
            }
        }
    }

    /// Lets the requests that waited go.
    pub fn release(&mut self) {
        self.hold = false;
        self.let_go();
        self.pump();
    }

    /// Lets the requests that wait go, AND HOLDS THE NEXT: what the plugin
    /// asks on hearing their answers waits in turn.
    pub fn step(&mut self) {
        self.let_go();
        self.pump();
    }

    /// How many requests wait: those to outside hosts; with `hold_every`,
    /// everything the plugin asked of its host, and the transactions at
    /// the node.
    pub fn waiting(&self) -> usize {
        match self.hold_every {
            true => self.held.len() + self.held_submits.len(),
            false => self.held.len(),
        }
    }

    /// What waits, by kind (`watch`: the relay's plugin's first answer;
    /// `submit`: a transaction at the node).
    pub fn waits(&self) -> Vec<&'static str> {
        let mut kinds: Vec<&'static str> = self
            .held
            .iter()
            .map(|held| match held {
                Held::Ask(kind, _, _) => *kind,
                Held::Watch(_) => "watch",
            })
            .collect();
        if self.hold_every {
            kinds.extend(self.held_submits.iter().map(|_| "submit"));
        }
        kinds
    }

    /// The relay's plugin ends every live query of it (its app was closed):
    /// whoever needs its word again opens one anew.
    pub fn relay_ends(&mut self) {
        for request in std::mem::take(&mut self.watches) {
            reply(
                request,
                ERROR,
                psio::to_pssz(&"the relay's app was closed".to_string()),
            );
        }
        self.pump();
    }

    /// A call of this app's own view, begun and not waited for: its
    /// request.
    pub fn begin(&mut self, method: &str, body: Vec<u8>) -> u64 {
        self.next += 1;
        self.during = method.to_string();
        call(self.next, method, body);
        self.pump();
        self.next
    }

    /// The call's answer, once it gave one; the call is then over.
    pub fn end(&mut self, request: u64) -> Option<Result<Vec<u8>, String>> {
        self.pump();
        let answer = answered(request);
        if answer.is_some() {
            self.during.clear();
        }
        answer
    }

    /// A call of this app's own view, from its start to its answer.
    pub fn intent(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        let request = self.begin(method, body);
        self.end(request)
            .unwrap_or_else(|| panic!("{method} was not answered"))
    }

    pub fn open_wallet(&mut self, seed: &str, more: u32) -> Result<Vec<u8>, String> {
        self.intent("wallet_open", psio::to_pssz(&(seed.to_string(), more)))
    }
    pub fn read(&mut self) -> Result<Vec<u8>, String> {
        self.intent("wallet_read", psio::to_pssz(&()))
    }
    fn four(from: &str, coin: &str, to: &str, amount: &Word) -> Vec<u8> {
        psio::to_pssz(&(
            from.to_string(),
            coin.to_string(),
            to.to_string(),
            amount.to_vec(),
        ))
    }
    pub fn quote(
        &mut self,
        from: &str,
        coin: &str,
        to: &str,
        amount: &Word,
    ) -> Result<ethereum_client_plugin::api::Quote, String> {
        self.intent("wallet_quote", Self::four(from, coin, to, amount))
            .map(|answer| psio::from_pssz(&answer).unwrap())
    }
    pub fn send(
        &mut self,
        from: &str,
        coin: &str,
        to: &str,
        amount: &Word,
    ) -> Result<String, String> {
        self.intent("wallet_send", Self::four(from, coin, to, amount))
            .map(|answer| psio::from_pssz(&answer).unwrap())
    }
    pub fn token(
        &mut self,
        contract: &str,
    ) -> Result<ethereum_client_plugin::api::TokenSaid, String> {
        self.intent("wallet_token", psio::to_pssz(&(contract.to_string(),)))
            .map(|answer| psio::from_pssz(&answer).unwrap())
    }
    pub fn add_token(&mut self, contract: &str) -> Result<Vec<u8>, String> {
        self.intent("wallet_add_token", psio::to_pssz(&(contract.to_string(),)))
    }
    /// Asks what the contract says, then adds it.
    pub fn add(&mut self, contract: &str) {
        self.token(contract).unwrap();
        self.add_token(contract).unwrap();
    }
    pub fn remove_token(&mut self, contract: &str) -> Result<Vec<u8>, String> {
        self.intent(
            "wallet_remove_token",
            psio::to_pssz(&(contract.to_string(),)),
        )
    }
    pub fn ticket(&mut self, kind: u8) -> Result<String, String> {
        self.intent("wallet_ticket", psio::to_pssz(&(kind,)))
            .map(|answer| psio::from_pssz(&answer).unwrap())
    }
    pub fn pick(&mut self, address: &str) -> Result<Vec<u8>, String> {
        self.intent("servers_pick", psio::to_pssz(&(address.to_string(),)))
    }
    pub fn own(&mut self, address: &str) -> Result<Vec<u8>, String> {
        self.intent("servers_own", psio::to_pssz(&(address.to_string(),)))
    }
    pub fn next(&mut self, on: bool) -> Result<Vec<u8>, String> {
        self.intent("servers_next", psio::to_pssz(&(on,)))
    }
}

/// One HTTP POST to `127.0.0.1:port`: the status and the body.
pub fn post(port: u16, body: &[u8]) -> Result<(u16, Vec<u8>), String> {
    http(port, "POST", "/", body)
}

/// One HTTP request to `127.0.0.1:port`: the status and the body.
pub fn http(port: u16, method: &str, path: &str, body: &[u8]) -> Result<(u16, Vec<u8>), String> {
    use std::io::{Read, Write};
    let mut stream =
        std::net::TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .map_err(|e| e.to_string())?;
    stream.write_all(body).map_err(|e| e.to_string())?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).map_err(|e| e.to_string())?;
    let end = answer
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("not HTTP")?;
    let status = std::str::from_utf8(&answer[..end])
        .ok()
        .and_then(|head| head.split(' ').nth(1))
        .and_then(|status| status.parse().ok())
        .ok_or("no status")?;
    Ok((status, answer[end + 4..].to_vec()))
}

/// A live query a view keeps open, and what it last showed.
pub struct Shown {
    request: u64,
    prepared: Prepared,
    last: Value,
    /// The last answer's bytes, as the plugin wrote them.
    pub raw: Vec<u8>,
}

pub const WALLET_QUERY: &str = "{ user wallet { chainId vault vaultSaid wallets shown addresses { index address nonce held { contract amount } } coins { contract symbol name decimals } sends { hash from coin to amount nonce gas maxFee tip sent state block } reading asOf server said } }";
pub const SERVERS_QUERY: &str = "{ servers { chainId servers { address own picked allowed answering said answered } own next } }";

impl Shown {
    /// This app's own view opens `query`.
    pub fn open(host: &mut Played, request: u64, query: &str) -> Shown {
        let prepared = Prepared::new(query);
        open(request, prepared.request("{}"));
        let mut shown = Shown {
            request,
            prepared,
            last: Value::Null,
            raw: Vec::new(),
        };
        shown.now(host);
        shown
    }

    /// The answers given since it was last looked at, the oldest first.
    pub fn since(&mut self, host: &mut Played) -> Vec<Value> {
        host.pump();
        let items = items(self.request);
        let said: Vec<Value> = items
            .iter()
            .map(|item| self.prepared.read(&item.answer))
            .collect();
        if let (Some(last), Some(item)) = (said.last(), items.last()) {
            self.last = last.clone();
            self.raw = item.answer.clone();
        }
        said
    }

    /// What it shows now: the whole answer (`data`, and `errors` if any).
    pub fn now(&mut self, host: &mut Played) -> Value {
        self.since(host);
        self.last.clone()
    }
}

/// An amount of an answer: its 32 bytes.
pub fn amount_of(value: &Value) -> Word {
    let bytes: Vec<u8> = value
        .as_array()
        .unwrap_or_else(|| panic!("{value} is bytes"))
        .iter()
        .map(|byte| byte.as_u64().unwrap() as u8)
        .collect();
    evm::word(&bytes)
        .filter(|_| bytes.len() == 32)
        .expect("32 bytes")
}

/// A 64-bit number of an answer: written as a number or as its digits.
pub fn n(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|digits| digits.parse().ok()))
        .unwrap_or_else(|| panic!("{value} is a number"))
}
