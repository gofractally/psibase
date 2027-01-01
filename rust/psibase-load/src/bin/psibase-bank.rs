// psibase-bank: the load of a bank benchmark on a psibase chain. Many
// accounts, each with a balance of one token of the `tokens` service, and
// signed transfers of 1 unit between accounts drawn with a skew: a few hot
// accounts and a long tail.
//
//   cargo build -r -p psibase-load --bin psibase-bank   (in rust/)
//
// Four commands, each prints one JSON line on stdout when it ends
// (`scan`: one line a block, then a total):
//
//   setup   Creates --accounts accounts that all sign with one key
//           (auth-sig), gives each fuel and a balance of the token. The
//           issuer and its token exist already (tps_bench.py's `accounts`
//           with one account makes them). The fuel goes to the account
//           that bills: the chain is asked which (`transact`'s
//           `billingService`) unless --billing says it, and where the
//           chain names none no fuel is paid.
//   client  One client: its own connections, its own signer threads. Pushes
//           signed `tokens::transfer` for --duration seconds, at --rate a
//           second or as fast as the node answers. Which accounts: see
//           `Picker`. The same --seed, --client and --accounts give the
//           same transfers in the same order.
//   scan    Reads blocks from the node (its admin target, over its unix
//           socket) and counts the transfers of a run in each, by the memo
//           every transfer of a run carries. What a block holds is the
//           measure of what was included; a client's replies are not.
//   observe Watches one node for new blocks and, for every transfer of a
//           run whose memo carries the time it was signed (`client
//           --memo-time`), records: the time the block was first seen at
//           that node minus the time in the memo. The latency a user sees
//           between signing and receiving the block, at that node. And the
//           same for the time that node first says the block is
//           irreversible: signing to finality.
//
// The model of the accounts is psitri's bank benchmark
// (psitri/benchmarks/bank_compare_bench.cpp, `pick`: accounts, transfers of
// 1 between two that differ, hot accounts). psitri draws an account as the
// sum of two uniform numbers ("triangular"), which is `--dist triangular`
// here. The default here is `--dist zipf`: rank r (from 1) is drawn with
// probability proportional to r^-s, s = 0.861, for which a fifth of the
// accounts take part in about four fifths of the transfers (the Pareto
// rule); ranks are spread over the accounts by a fixed permutation, so the
// hot accounts are not neighbours in the key space.
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context};
use psibase::services::token_types::Quantity;
use psibase::services::tokens::{Address, Wrapper as Tokens};
// The kind under which the billing service holds an account's fuel
// (`<billing>.<account>.<KIND_FUEL>`): the wrapper's own constant.
use psibase::services::virtual_server::KIND_FUEL;
use psibase::{AccountNumber, AnyPrivateKey, AnyPublicKey, ServiceWrapper};

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq)]
enum Dist {
    Zipf,
    Triangular,
    Uniform,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq)]
enum WaitFor {
    None,
    Speculative,
    Block,
    Final,
}

#[derive(clap::Args, Debug, Clone)]
struct NodeArgs {
    /// The node's root URL
    #[clap(
        short = 'a',
        long,
        value_name = "URL",
        default_value = "http://psibase.localhost:8080/"
    )]
    api: url::Url,

    /// Connect to this address whatever the host names in the URL resolve to
    #[clap(long, value_name = "IP:PORT")]
    connect: Option<SocketAddr>,

    /// Send every request over this UNIX socket: the node's `-l PATH`. The
    /// URL still names the host
    #[clap(long, value_name = "PATH", conflicts_with = "connect")]
    unix: Option<std::path::PathBuf>,
}

#[derive(clap::Args, Debug, Clone)]
struct SetupArgs {
    #[clap(flatten)]
    node: NodeArgs,

    /// Number of accounts
    #[clap(long, default_value_t = 1_000_000)]
    accounts: u64,

    /// The first account to make (to go on after a setup that stopped)
    #[clap(long, default_value_t = 0)]
    first: u64,

    /// The key every account signs with (a public key file, or a WIF
    /// private key file, which stands for its public key)
    #[clap(long, value_name = "KEY")]
    account_key: AnyPublicKey,

    /// Signs what the accounts send (the same key, private)
    #[clap(long, value_name = "KEY")]
    sign: AnyPrivateKey,

    /// The key of the producer's account (not its block key): signs what
    /// the producer sends (fuel) and what the producers authorize
    /// (creating accounts)
    #[clap(long, value_name = "KEY")]
    producer_key: AnyPrivateKey,

    /// The producer, whose treasury pays the fuel
    #[clap(long, default_value = "prod", value_parser = AccountNumber::from_exact)]
    producer: AccountNumber,

    /// The chain's billing service: the account that holds every account's
    /// fuel. Left out: the chain is asked (`transact`'s `billingService`),
    /// and where it names none no fuel is paid. Given, it is used as given
    /// and the chain is not asked
    #[clap(long, value_name = "ACCOUNT", value_parser = AccountNumber::from_exact)]
    billing: Option<AccountNumber>,

    /// The token's issuer: it mints and gives every account its balance
    #[clap(long, value_parser = AccountNumber::from_exact)]
    issuer: AccountNumber,

    #[clap(long)]
    token_id: u32,

    /// Units of the token each account gets
    #[clap(long, default_value_t = 500_000_000)]
    balance: u64,

    /// Units of the billing token (token 1) of fuel each account gets; 0: none
    #[clap(long, default_value_t = 1_000_000)]
    fuel: u64,

    /// More fuel for the accounts that send most under `--dist zipf`: this
    /// many units in all, each account its share (the probability that it
    /// is the sender of a transfer)
    #[clap(long, default_value_t = 0)]
    hot_fuel: u64,

    /// zipf: the exponent s (for --hot-fuel)
    #[clap(long, default_value_t = 0.861)]
    skew: f64,

    /// Accounts in one transaction
    #[clap(long, default_value_t = 50)]
    chunk: u64,

    /// Chunks in flight
    #[clap(long, default_value_t = 16)]
    parallel: usize,

    /// Seconds until a transaction expires, counted from the time of the
    /// chain's head block when it is signed. At most 8: the chain takes no
    /// transaction that expires more than 10 seconds after its block
    #[clap(long, default_value_t = 8, value_parser = psibase::parse_hash_lifetime)]
    expire_seconds: i64,

    /// Only the chunks this file names, one a line: `create|fuel|fund BEGIN`
    /// (what failed and the chunk's first account, as a setup that failed
    /// printed them). Each is done from that step on. --chunk as it was
    #[clap(long)]
    redo: Option<std::path::PathBuf>,

    /// How often a transaction that fails is tried
    #[clap(long, default_value_t = 6)]
    attempts: u64,
}

#[derive(clap::Args, Debug, Clone)]
struct ClientArgs {
    #[clap(flatten)]
    node: NodeArgs,

    /// Number of accounts `setup` made
    #[clap(long, default_value_t = 1_000_000)]
    accounts: u64,

    /// Only the accounts below this number exist (a setup that stopped
    /// short): a draw of another is drawn again, so the accounts that
    /// exist keep their shares relative to each other. 0: all exist
    #[clap(long, default_value_t = 0)]
    existing: u64,

    #[clap(long)]
    token_id: u32,

    /// The accounts' key (a PKCS #8 PEM file or a WIF file)
    #[clap(long, value_name = "KEY")]
    sign: AnyPrivateKey,

    #[clap(long, default_value_t = 1)]
    seed: u64,

    /// Which of the clients of a run this is (its transfers differ from
    /// the others')
    #[clap(long, default_value_t = 0)]
    client: u32,

    /// The run: in every memo, so that `scan` finds the run's transfers
    #[clap(long, default_value_t = 0)]
    run_id: u32,

    #[clap(long, value_enum, default_value = "zipf")]
    dist: Dist,

    /// zipf: the exponent s
    #[clap(long, default_value_t = 0.861)]
    skew: f64,

    /// Keep-alive connections: transactions in flight
    #[clap(short = 'c', long, default_value_t = 64)]
    connections: usize,

    /// Offered transfers a second. 0: as fast as the node answers
    #[clap(short = 'r', long, default_value_t = 0.0)]
    rate: f64,

    #[clap(long, default_value_t = 60.0)]
    duration: f64,

    /// When the node answers a push
    #[clap(long, value_enum, default_value = "block")]
    wait_for: WaitFor,

    /// Threads that build and sign transactions
    #[clap(long, default_value_t = 2)]
    signers: usize,

    /// Signed transactions that may wait to be sent
    #[clap(long, default_value_t = 2048)]
    queue: usize,

    /// Seconds until a transaction expires, counted from the time of the
    /// chain's head block when it is signed (the head is read again every
    /// second). At most 8: the chain takes no transaction that expires
    /// more than 10 seconds after its block
    #[clap(long, default_value_t = 8, value_parser = psibase::parse_hash_lifetime)]
    expire_seconds: i64,

    /// Write what every push was answered to this file
    #[clap(long)]
    outcomes: Option<std::path::PathBuf>,

    /// Put the wall-clock time, read immediately before the transaction is
    /// signed, at the end of each memo: ` t=<microseconds since 1970>`
    /// (`observe` reads it). Each transfer is then built and signed by the
    /// connection that sends it, at its place in the schedule, and sent at
    /// once: no signer threads and no queue of signed transfers, in which
    /// one would grow old before it is sent
    #[clap(long)]
    memo_time: bool,

    /// Print the first N (from, to) pairs and stop: nothing is sent
    #[clap(long, default_value_t = 0)]
    show: u64,
}

#[derive(clap::Args, Debug, Clone)]
struct ScanArgs {
    /// The node's unix socket
    #[clap(long)]
    socket: std::path::PathBuf,

    #[clap(long, default_value = "x-admin.psibase.localhost")]
    host: String,

    #[clap(long)]
    from: u32,

    /// The last block; 0: up to the last the node has
    #[clap(long, default_value_t = 0)]
    to: u32,

    /// Count the transfers whose memo names this run; 0: of any run
    #[clap(long, default_value_t = 0)]
    run_id: u32,

    /// No line per block
    #[clap(long)]
    quiet: bool,

    /// Write `client number block` of every transfer of the run to this file
    #[clap(long)]
    list: Option<std::path::PathBuf>,
}

#[derive(clap::Args, Debug, Clone)]
struct ObserveArgs {
    /// The node's unix socket
    #[clap(long)]
    socket: std::path::PathBuf,

    #[clap(long, default_value = "x-admin.psibase.localhost")]
    host: String,

    /// The transfers whose memo names this run; 0: of any run
    #[clap(long, default_value_t = 0)]
    run_id: u32,

    /// How long to watch
    #[clap(long, default_value_t = 60.0)]
    seconds: f64,

    /// The node is asked for its status (`/native/admin/rs/status`: the
    /// numbers of its head and of its last irreversible block, which its
    /// loop publishes after every event) this often: microseconds between
    /// a reply and the next question. The node has nothing that tells a
    /// client of a new block without a service's part, so this is the
    /// resolution of the times a block was received and was final
    #[clap(long, default_value_t = 2000)]
    poll_us: u64,

    /// Write `client number block signed_us received_us final_us` of every
    /// transfer of the run that carries a time to this file (final_us 0:
    /// not irreversible when the watch ended)
    #[clap(long)]
    list: Option<std::path::PathBuf>,

    /// Write `block received_us final_us transactions` of every block to this file
    #[clap(long)]
    blocks: Option<std::path::PathBuf>,
}

#[derive(clap::Subcommand, Debug)]
enum Command {
    Setup(SetupArgs),
    Client(ClientArgs),
    Scan(ScanArgs),
    Observe(ObserveArgs),
}

/// The load of a bank benchmark: accounts, skewed signed transfers, and what the blocks hold
#[derive(clap::Parser, Debug)]
#[clap(author, version, about, long_about = None)]
struct Args {
    #[clap(subcommand)]
    command: Command,
}

// ---- the accounts ----------------------------------------------------------

/// Account `index`: `bk` and six letters.
fn account_name(index: u64) -> psibase::AccountName {
    let mut letters = [b'a'; 6];
    let mut n = index;
    for letter in letters.iter_mut().rev() {
        *letter = b'a' + (n % 26) as u8;
        n /= 26;
    }
    assert!(n == 0, "too many accounts");
    let name = format!("bk{}", std::str::from_utf8(&letters).unwrap());
    name.parse().expect("an account name")
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// Which two accounts transfer n of a client is between. A function of
/// (seed, client, n) alone.
struct Picker {
    accounts: u64,
    existing: u64,
    dist: Dist,
    seed: u64,
    // zipf: cumulative[r] = P(rank <= r), and rank -> account is
    // (rank * multiplier) mod accounts
    cumulative: Vec<f64>,
    multiplier: u64,
}

impl Picker {
    fn new(accounts: u64, dist: Dist, skew: f64, seed: u64, client: u32) -> Picker {
        let mut cumulative = Vec::new();
        if dist == Dist::Zipf {
            cumulative.reserve(accounts as usize);
            let mut sum = 0.0f64;
            for r in 1..=accounts {
                sum += (r as f64).powf(-skew);
                cumulative.push(sum);
            }
            for c in cumulative.iter_mut() {
                *c /= sum;
            }
        }
        let mut multiplier = 2_654_435_761u64 % accounts.max(2);
        while multiplier < 2 || gcd(multiplier, accounts) != 1 {
            multiplier += 1;
        }
        Picker {
            accounts,
            existing: accounts,
            dist,
            seed: splitmix(seed ^ ((client as u64) << 40)),
            cumulative,
            multiplier,
        }
    }

    /// The probability that a draw is `account` (zipf).
    fn share(&self, account: u64) -> f64 {
        // rank * multiplier = account (mod accounts)
        let n = self.accounts as i128;
        let (mut old_r, mut r, mut old_s, mut s) = (self.multiplier as i128, n, 1i128, 0i128);
        while r != 0 {
            let q = old_r / r;
            (old_r, r) = (r, old_r - q * r);
            (old_s, s) = (s, old_s - q * s);
        }
        let inverse = old_s.rem_euclid(n);
        let rank = ((account as i128 * inverse) % n) as usize;
        self.cumulative[rank]
            - if rank == 0 {
                0.0
            } else {
                self.cumulative[rank - 1]
            }
    }

    fn draw(&self, random: u64, more: u64) -> u64 {
        match self.dist {
            Dist::Uniform => random % self.accounts,
            // psitri: uniform(0, n/2 - 1) + uniform(0, n/2 - 1)
            Dist::Triangular => {
                let half = (self.accounts / 2).max(1);
                random % half + more % half
            }
            Dist::Zipf => {
                let u = (random >> 11) as f64 / (1u64 << 53) as f64;
                let rank = self
                    .cumulative
                    .partition_point(|c| *c < u)
                    .min(self.accounts as usize - 1) as u64;
                ((rank as u128 * self.multiplier as u128) % self.accounts as u128) as u64
            }
        }
    }

    fn pair(&self, n: u64) -> (u64, u64) {
        let mut x = splitmix(self.seed ^ n.wrapping_mul(0x2545_f491_4f6c_dd1d));
        let mut from = self.draw(x, splitmix(x ^ 1));
        while from >= self.existing {
            x = splitmix(x ^ 0x2127_599b_f432_5c37);
            from = self.draw(x, splitmix(x ^ 1));
        }
        loop {
            x = splitmix(x ^ 0x5851_f42d_4c95_7f2d);
            let to = self.draw(x, splitmix(x ^ 1));
            if to != from && to < self.existing {
                return (from, to);
            }
        }
    }
}

// ---- pushing ---------------------------------------------------------------

fn service_url(api: &url::Url, service: &str, path: &str) -> Result<url::Url, anyhow::Error> {
    let mut url = api.clone();
    let host = api.host_str().ok_or_else(|| anyhow!("--api has no host"))?;
    url.set_host(Some(&format!("{}.{}", service, host)))?;
    Ok(url.join(path)?)
}

fn make_client(node: &NodeArgs, connections: usize) -> Result<reqwest::Client, anyhow::Error> {
    let mut builder = reqwest::Client::builder()
        .pool_max_idle_per_host(connections)
        .pool_idle_timeout(None)
        .tcp_nodelay(true);
    if let Some(path) = &node.unix {
        builder = builder.unix_socket(path.clone());
    }
    if let Some(addr) = node.connect {
        let host = node
            .api
            .host_str()
            .ok_or_else(|| anyhow!("--api has no host"))?;
        builder = builder.resolve(host, addr);
        builder = builder.resolve(&format!("transact.{}", host), addr);
    }
    Ok(builder.build()?)
}

fn failure_kind(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    let kind: String = line.chars().take(100).collect();
    if kind.is_empty() {
        "empty reply".to_string()
    } else {
        kind
    }
}

async fn push(client: &reqwest::Client, url: &url::Url, packed: Vec<u8>) -> Result<(), String> {
    let reply = client
        .post(url.clone())
        .header("Content-Type", "application/octet-stream")
        .header("Accept", "application/json")
        .body(packed)
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "timeout".to_string()
            } else if e.is_connect() {
                "connect".to_string()
            } else {
                failure_kind(&format!("transport: {}", e))
            }
        })?;
    let status = reply.status();
    let body = reply
        .bytes()
        .await
        .map_err(|e| failure_kind(&format!("transport: {}", e)))?;
    if !status.is_success() {
        return Err(format!(
            "HTTP {}: {}",
            status.as_u16(),
            failure_kind(&String::from_utf8_lossy(&body))
        ));
    }
    let reply: serde_json::Value =
        serde_json::from_slice(&body).map_err(|_| "reply is not JSON".to_string())?;
    match reply.get("outcome").and_then(|outcome| outcome.as_str()) {
        Some("ok") => Ok(()),
        Some(outcome) => Err(failure_kind(
            reply
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or(outcome),
        )),
        None => Err("reply names no outcome".to_string()),
    }
}

// The node's head as a signer reads it: the block a transaction names and
// is signed for, and the time its expiration is counted from. Hash mode
// (gofractally/psibase#2512): a transaction signed now expires
// `expire_seconds` after that time. Many clients send for the same
// accounts at once, so no sequence.
async fn get_head(
    client: &reqwest::Client,
    api: &url::Url,
) -> Result<psibase::SigningHead, anyhow::Error> {
    psibase::get_signing_head(api, client.clone()).await
}

fn wait_for_name(wait_for: WaitFor) -> &'static str {
    match wait_for {
        WaitFor::None => "none",
        WaitFor::Speculative => "speculative",
        WaitFor::Block => "block",
        WaitFor::Final => "final",
    }
}

fn percentile(sorted: &[Duration], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let index = ((sorted.len() as f64 * p).ceil() as usize).clamp(1, sorted.len()) - 1;
    sorted[index].as_secs_f64() * 1000.0
}

// ---- setup -----------------------------------------------------------------

/// Which account bills, from what `transact`'s query side answers to
/// `query { billingService }` (its `data`): the account, or `None` where
/// the chain names none. An answer that does not say (no such field, a
/// value that is no account's name) is never taken for "nobody bills".
fn who_bills_from(data: &serde_json::Value) -> Result<Option<AccountNumber>, anyhow::Error> {
    match data.get("billingService") {
        Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(name)) => AccountNumber::from_exact(name)
            .map(Some)
            .map_err(|e| anyhow!("the chain names {name:?} as its billing service: {e}")),
        _ => Err(anyhow!(
            "the chain did not say who bills (query {{ billingService }} at transact): it said {data}"
        )),
    }
}

/// The account `setup` pays fuel to: `given` (--billing), else what the
/// chain says ([`who_bills_from`]).
async fn who_bills(
    given: Option<AccountNumber>,
    client: &reqwest::Client,
    api: &url::Url,
) -> Result<Option<AccountNumber>, anyhow::Error> {
    if given.is_some() {
        return Ok(given);
    }
    let data: serde_json::Value = psibase::gql_query(
        api,
        &mut client.clone(),
        psibase::services::transact::SERVICE,
        "query { billingService }".to_string(),
    )
    .await
    .context(
        "the chain could not be asked who bills (--billing <account> says it without asking)",
    )?;
    who_bills_from(&data).context("--billing <account> says who bills without asking the chain")
}

// `accounts`: the accounts `keys` are keys of. Each key's claim names the
// hash of the code that checks it, read from the node with the head, every
// time (doc/consensus/claims-build.md, 3.4): the hash stored with the key
// in one of those accounts' records, else the hash of the code the key
// type's checker account holds now.
async fn push_actions(
    client: &reqwest::Client,
    push_url: &url::Url,
    api: &url::Url,
    actions: Vec<psibase::Action>,
    keys: &[AnyPrivateKey],
    accounts: &[AccountNumber],
    expire_seconds: i64,
    attempts: u64,
) -> Result<(), String> {
    let mut last = String::new();
    for attempt in 0..attempts.max(1) {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(500 * attempt)).await;
        }
        let signs_for = psibase::SignsFor::of_accounts(accounts, &[]);
        let keys = match psibase::get_checked_keys(api, client, keys, &signs_for).await {
            Ok(keys) => keys,
            Err(e) => {
                last = format!("the keys' checkers: {e:#}");
                continue;
            }
        };
        let head = match get_head(client, api).await {
            Ok(head) => head,
            Err(e) => {
                last = format!("head: {e}");
                continue;
            }
        };
        let trx = psibase::Transaction {
            tapos: head.hash_tapos_expiring(expire_seconds),
            actions: actions.clone(),
            claims: vec![],
        };
        let packed = psio::to_pssz(
            &psibase::sign_transaction(trx, &head, &keys).map_err(|e| e.to_string())?,
        );
        match push(client, push_url, packed).await {
            Ok(()) => return Ok(()),
            Err(e) => last = e,
        }
    }
    Err(last)
}

async fn setup(args: SetupArgs) -> Result<serde_json::Value, anyhow::Error> {
    let client = make_client(&args.node, args.parallel * 2)?;
    let push_url = service_url(
        &args.node.api,
        "transact",
        "/push_transaction?wait_for=block",
    )?;
    let api = args.node.api.clone();
    // (Asked once, and only where fuel is to be paid.)
    let billing = if args.fuel > 0 {
        who_bills(args.billing, &client, &api).await?
    } else {
        None
    };
    if args.fuel > 0 && billing.is_none() {
        eprintln!(
            "# nobody bills on this chain (transact names no billing service): no fuel is paid"
        );
    }
    let started = Instant::now();
    let total = args.accounts - args.first;
    let redo: Option<Vec<(String, u64)>> = match &args.redo {
        Some(path) => Some(
            std::fs::read_to_string(path)?
                .lines()
                .filter_map(|line| {
                    line.split_once(' ').and_then(|(step, begin)| {
                        Some((step.to_string(), begin.trim().parse().ok()?))
                    })
                })
                .collect(),
        ),
        None => None,
    };
    let redo = Arc::new(redo);
    let redo_next = Arc::new(AtomicUsize::new(0));
    let shares = Arc::new(
        (args.hot_fuel > 0).then(|| Picker::new(args.accounts, Dist::Zipf, args.skew, 0, 0)),
    );
    let args = Arc::new(args);
    let next = Arc::new(AtomicU64::new(args.first));
    let done = Arc::new(AtomicU64::new(0));
    let failed = Arc::new(std::sync::Mutex::new(BTreeMap::<String, u64>::new()));
    let mut tasks = Vec::new();
    for _ in 0..args.parallel.max(1) {
        let (args, next, done, failed, shares) = (
            args.clone(),
            next.clone(),
            done.clone(),
            failed.clone(),
            shares.clone(),
        );
        let (redo, redo_next) = (redo.clone(), redo_next.clone());
        let (client, push_url, api) = (client.clone(), push_url.clone(), api.clone());
        tasks.push(tokio::spawn(async move {
            loop {
                let (from_step, begin) = match &*redo {
                    Some(list) => match list.get(redo_next.fetch_add(1, Ordering::Relaxed)) {
                        Some((step, begin)) => (
                            ["create", "fuel", "fund"]
                                .iter()
                                .position(|s| s == step)
                                .unwrap_or(0),
                            *begin,
                        ),
                        None => break,
                    },
                    None => (0, next.fetch_add(args.chunk, Ordering::Relaxed)),
                };
                if begin >= args.accounts {
                    break;
                }
                let indexes = begin..(begin + args.chunk).min(args.accounts);
                let names: Vec<_> = indexes.clone().map(account_name).collect();
                // What the producers authorize: the accounts, each with the key
                let mut create = Vec::new();
                for name in &names {
                    if let Some(preapprove) = psibase::preapprove_action(
                        psibase::services::producers::ROOT,
                        name.number(),
                    ) {
                        create.push(preapprove);
                    }
                    create.push(psibase::new_account_key_action(
                        psibase::services::producers::ROOT,
                        *name,
                        &args.account_key,
                    ));
                }
                // Fuel, from the producer's treasury (signed with its account's key),
                // into what the billing service holds for each account
                let fuel: Vec<psibase::Action> = names
                    .iter()
                    .zip(indexes)
                    .filter_map(|(name, index)| Some((billing?, name, index)))
                    .map(|(billing, name, index)| {
                        let hot = (*shares).as_ref().map_or(0, |picker| {
                            (args.hot_fuel as f64 * picker.share(index)) as u64
                        });
                        Tokens::pack_from(args.producer).transfer(
                            1,
                            Address::own(args.producer),
                            Address::held(billing, name.number(), KIND_FUEL),
                            Quantity::from(args.fuel + hot),
                            "fuel".to_string().try_into().unwrap(),
                            Vec::new(),
                            psibase::services::tokens::TransferFlags::NONE,
                            psibase::services::tokens::Terms::NONE,
                        )
                    })
                    .collect();
                // Each account accepts the token and takes deposits at once;
                // the issuer gives it its balance
                // (the issuer first: the sender of a transaction's first
                // action pays for it, and the issuer has the fuel. It
                // mints what this transaction gives away)
                let mut fund = vec![Tokens::pack_from(args.issuer).mint(
                    args.token_id,
                    Quantity::from(args.balance * names.len() as u64),
                    "bank".to_string().try_into().unwrap(),
                )];
                for name in &names {
                    fund.push(Tokens::pack_from(name.number()).accept(args.token_id));
                    fund.push(Tokens::pack_from(name.number()).setState(args.token_id, 1));
                    fund.push(Tokens::pack_from(args.issuer).transfer(
                        args.token_id,
                        Address::own(args.issuer),
                        Address::own(name.number()),
                        Quantity::from(args.balance),
                        "bank".to_string().try_into().unwrap(),
                        Vec::new(),
                        psibase::services::tokens::TransferFlags::NONE,
                        psibase::services::tokens::Terms::NONE,
                    ));
                }
                // Each step with its key and the accounts the key is a key
                // of: the producer's for what the producers authorize and
                // for the fuel; the accounts' own for the rest (the record
                // of the chunk's first account is read for all of them:
                // they were made together, with one key)
                type Step<'a> = (
                    &'a str,
                    Vec<psibase::Action>,
                    Vec<AnyPrivateKey>,
                    Vec<AccountNumber>,
                );
                let mut steps: Vec<Step> = Vec::new();
                if from_step == 0 {
                    steps.push((
                        "create",
                        create,
                        vec![args.producer_key.clone()],
                        vec![args.producer],
                    ));
                }
                if !fuel.is_empty() && from_step <= 1 {
                    steps.push((
                        "fuel",
                        fuel,
                        vec![args.producer_key.clone()],
                        vec![args.producer],
                    ));
                }
                steps.push((
                    "fund",
                    fund,
                    vec![args.sign.clone()],
                    vec![args.issuer, names[0].number()],
                ));
                let mut ok = true;
                for (what, actions, keys, accounts) in steps {
                    if let Err(e) = push_actions(
                        &client,
                        &push_url,
                        &api,
                        actions,
                        &keys,
                        &accounts,
                        args.expire_seconds,
                        args.attempts,
                    )
                    .await
                    {
                        // (counted by what failed and why; the chunks themselves are on stderr)
                        eprintln!("# {what} from {begin}: {e}");
                        LOWEST_FAILED.fetch_min(begin, Ordering::Relaxed);
                        let e: String =
                            e.chars().filter(|c| !c.is_ascii_digit()).take(90).collect();
                        *failed
                            .lock()
                            .unwrap()
                            .entry(format!("{what}: {e}"))
                            .or_default() += 1;
                        ok = false;
                        break;
                    }
                }
                if ok {
                    let n =
                        done.fetch_add(names.len() as u64, Ordering::Relaxed) + names.len() as u64;
                    if n / 20_000 != (n - names.len() as u64) / 20_000 {
                        eprintln!("# {} accounts, {:.0} s", n, started.elapsed().as_secs_f64());
                    }
                }
            }
        }));
    }
    for task in tasks {
        task.await?;
    }
    let seconds = started.elapsed().as_secs_f64();
    let done = done.load(Ordering::Relaxed);
    let failed = failed.lock().unwrap().clone();
    Ok(serde_json::json!({
        "command": "setup", "accounts": args.accounts, "first": args.first, "made": done, "asked": total,
        "chunk": args.chunk, "parallel": args.parallel, "balance": args.balance, "fuel": args.fuel, "hot_fuel": args.hot_fuel,
        // the account the fuel was paid to; null: none was paid (--fuel 0, or nobody bills)
        "billing": billing.map(|account| account.to_string()),
        "seconds": seconds, "accounts_per_second": done as f64 / seconds.max(1e-9),
        "failed_chunks": failed.values().sum::<u64>(), "failures": failed,
        // every account below this one is complete (the accounts asked for, if no chunk failed)
        "complete_below": LOWEST_FAILED.load(Ordering::Relaxed).min(args.accounts),
        "first_name": account_name(0).to_string(), "last_name": account_name(args.accounts - 1).to_string(),
    }))
}

// ---- client ----------------------------------------------------------------

/// The first account of the lowest chunk of `setup` that failed.
static LOWEST_FAILED: AtomicU64 = AtomicU64::new(u64::MAX);

async fn client(args: ClientArgs) -> Result<serde_json::Value, anyhow::Error> {
    if args.accounts < 2 || (args.existing > 0 && args.existing < 2) {
        anyhow::bail!("--accounts {} --existing {}: there are no two accounts to transfer between (was setup run, and did it finish?)", args.accounts, args.existing);
    }
    let mut picker = Picker::new(args.accounts, args.dist, args.skew, args.seed, args.client);
    if args.existing > 0 {
        picker.existing = args.existing.min(args.accounts);
    }
    let picker = Arc::new(picker);
    if args.show > 0 {
        for n in 0..args.show {
            let (from, to) = picker.pair(n);
            println!(
                "{} {} {} {}",
                from,
                to,
                account_name(from),
                account_name(to)
            );
        }
        std::process::exit(0);
    }
    let http = make_client(&args.node, args.connections)?;
    let push_url = service_url(
        &args.node.api,
        "transact",
        &format!(
            "/push_transaction?wait_for={}",
            wait_for_name(args.wait_for)
        ),
    )?;
    let expire_seconds = args.expire_seconds;
    // The head every signer signs for, and the accounts' key with the id
    // its claim names, replaced every second. The id is the one stored
    // with the key in the record of the first account: `setup` made them
    // all together, with one key (doc/consensus/claims-build.md, 3.4).
    let keys_of = psibase::SignsFor::of_accounts(&[account_name(0).number()], &[]);
    let sign = vec![args.sign.clone()];
    let head = Arc::new(std::sync::RwLock::new((
        get_head(&http, &args.node.api).await?,
        psibase::get_checked_keys(&args.node.api, &http, &sign, &keys_of).await?,
    )));
    let stop = Arc::new(AtomicBool::new(false));
    let sequence = Arc::new(AtomicU64::new(0));
    let (sender, receiver) = tokio::sync::mpsc::channel::<(u64, Vec<u8>)>(args.queue.max(1));
    let receiver = Arc::new(tokio::sync::Mutex::new(receiver));

    // Transfer n of this client, signed. `memo_time`: the memo ends with
    // the time now, and nothing is between reading the clock and signing
    // but building the transaction
    let memo_time = args.memo_time;
    let signed = {
        let (head, picker) = (head.clone(), picker.clone());
        let (token_id, run_id, client) = (args.token_id, args.run_id, args.client);
        Arc::new(move |n: u64| -> Result<Vec<u8>, anyhow::Error> {
            let (from, to) = picker.pair(n);
            let (from, to) = (account_name(from).number(), account_name(to).number());
            let mut memo = format!("bank {:08x} {} {}", run_id, client, n);
            if memo_time {
                memo.push_str(&format!(" t={}", unix_us()));
            }
            let action = Tokens::pack_from(from).transfer(
                token_id,
                Address::own(from),
                Address::own(to),
                Quantity::from(1u64),
                memo.try_into()?,
                Vec::new(),
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            );
            let (head, keys) = head.read().unwrap().clone();
            let trx = psibase::Transaction {
                tapos: head.hash_tapos_expiring(expire_seconds),
                actions: vec![action],
                claims: vec![],
            };
            Ok(psio::to_pssz(&psibase::sign_transaction(
                trx, &head, &keys,
            )?))
        })
    };

    let mut signer_threads = Vec::new();
    for _ in 0..if memo_time { 0 } else { args.signers.max(1) } {
        let (stop, sequence, sender, signed) = (
            stop.clone(),
            sequence.clone(),
            sender.clone(),
            signed.clone(),
        );
        signer_threads.push(std::thread::spawn(move || -> Result<(), anyhow::Error> {
            while !stop.load(Ordering::Relaxed) {
                let n = sequence.fetch_add(1, Ordering::Relaxed);
                if sender.blocking_send((n, signed(n)?)).is_err() {
                    break;
                }
            }
            Ok(())
        }));
    }
    drop(sender);

    let refresher = {
        let (head, stop, http, api) = (
            head.clone(),
            stop.clone(),
            http.clone(),
            args.node.api.clone(),
        );
        tokio::spawn(async move {
            while !stop.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_secs(1)).await;
                // The ids first: the head's few seconds are not spent on them
                let Ok(keys) = psibase::get_checked_keys(&api, &http, &sign, &keys_of).await else {
                    continue;
                };
                if let Ok(now) = get_head(&http, &api).await {
                    *head.write().unwrap() = (now, keys);
                }
            }
        })
    };

    // Let the queue fill before the clock starts
    let fill = Instant::now();
    while !memo_time
        && (sequence.load(Ordering::Relaxed) as usize) < args.queue.max(1)
        && fill.elapsed() < Duration::from_secs(30)
    {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    #[derive(Default)]
    struct Part {
        submitted: usize,
        accepted: usize,
        failures: BTreeMap<String, usize>,
        latencies: Vec<Duration>,
        queue_wait: Duration,
        late: Duration,
        per_second: Vec<usize>,
        /// (the transfer's number, when it was answered, the failure or nothing)
        outcomes: Vec<(u64, u128, String)>,
    }
    let start = Instant::now();
    let length = Duration::from_secs_f64(args.duration);
    let slot = Arc::new(AtomicUsize::new(0));
    let rate = args.rate;
    let outcomes = args.outcomes.is_some();
    let mut tasks = Vec::with_capacity(args.connections);
    for _ in 0..args.connections {
        let (http, url, receiver, slot) = (
            http.clone(),
            push_url.clone(),
            receiver.clone(),
            slot.clone(),
        );
        let (sequence, signed) = (sequence.clone(), signed.clone());
        tasks.push(tokio::spawn(async move {
            let mut part = Part::default();
            while start.elapsed() < length {
                if rate > 0.0 {
                    // The next place in the schedule; a connection that
                    // is late for it sends at once (and `late` says so)
                    let i = slot.fetch_add(1, Ordering::Relaxed);
                    let at = start + Duration::from_secs_f64(i as f64 / rate);
                    if at > start + length {
                        break;
                    }
                    let now = Instant::now();
                    if at > now {
                        tokio::time::sleep_until(at.into()).await;
                    } else {
                        part.late += now - at;
                    }
                }
                let waiting = Instant::now();
                let (number, packed) = if memo_time {
                    // (signing is some tens of microseconds: on this thread)
                    let n = sequence.fetch_add(1, Ordering::Relaxed);
                    match signed(n) {
                        Ok(packed) => (n, packed),
                        Err(e) => {
                            *part
                                .failures
                                .entry(failure_kind(&format!("sign: {e}")))
                                .or_default() += 1;
                            break;
                        }
                    }
                } else {
                    match receiver.lock().await.recv().await {
                        Some(packed) => packed,
                        None => break,
                    }
                };
                part.queue_wait += waiting.elapsed();
                part.submitted += 1;
                let sent = Instant::now();
                match push(&http, &url, packed).await {
                    Ok(()) => {
                        if outcomes {
                            part.outcomes.push((number, unix_ms(), String::new()));
                        }
                        part.accepted += 1;
                        part.latencies.push(sent.elapsed());
                        let second = start.elapsed().as_secs() as usize;
                        if part.per_second.len() <= second {
                            part.per_second.resize(second + 1, 0);
                        }
                        part.per_second[second] += 1;
                    }
                    Err(kind) => {
                        if outcomes {
                            part.outcomes.push((number, unix_ms(), kind.clone()));
                        }
                        *part.failures.entry(kind).or_default() += 1
                    }
                }
            }
            part
        }));
    }
    let mut total = Part::default();
    for task in tasks {
        let part = task.await?;
        total.outcomes.extend(part.outcomes);
        total.submitted += part.submitted;
        total.accepted += part.accepted;
        for (k, v) in part.failures {
            *total.failures.entry(k).or_default() += v;
        }
        total.latencies.extend(part.latencies);
        total.queue_wait += part.queue_wait;
        total.late += part.late;
        if total.per_second.len() < part.per_second.len() {
            total.per_second.resize(part.per_second.len(), 0);
        }
        for (i, n) in part.per_second.iter().enumerate() {
            total.per_second[i] += n;
        }
    }
    let seconds = start.elapsed().as_secs_f64();
    stop.store(true, Ordering::Relaxed);
    receiver.lock().await.close();
    for thread in signer_threads {
        thread
            .join()
            .map_err(|_| anyhow!("a signer thread panicked"))??;
    }
    refresher.abort();
    total.latencies.sort();
    if let Some(path) = &args.outcomes {
        // one line a push that was answered: its number in the memo, the
        // time (ms since 1970), and why it failed (nothing: the node said yes)
        let mut text = String::new();
        for (number, at, kind) in &total.outcomes {
            text.push_str(&format!("{number}\t{at}\t{kind}\n"));
        }
        std::fs::write(path, text)?;
    }
    let failed: usize = total.failures.values().sum();
    Ok(serde_json::json!({
        "command": "client", "client": args.client, "seed": args.seed, "run_id": format!("{:08x}", args.run_id),
        "accounts": args.accounts, "existing": args.existing, "dist": format!("{:?}", args.dist).to_lowercase(), "skew": args.skew,
        "connections": args.connections, "offered_rate": args.rate, "wait_for": wait_for_name(args.wait_for),
        "signers": args.signers, "seconds": seconds, "memo_time": args.memo_time,
        "submitted": total.submitted, "accepted": total.accepted, "failed": failed, "failures": total.failures,
        "accepted_per_second": total.accepted as f64 / seconds.max(1e-9),
        "latency_ms": {
            "p50": percentile(&total.latencies, 0.50), "p90": percentile(&total.latencies, 0.90),
            "p99": percentile(&total.latencies, 0.99), "max": percentile(&total.latencies, 1.0),
        },
        // 0: the connections never waited for the signers; 1: the client was the limit
        "queue_wait_fraction": total.queue_wait.as_secs_f64() / (args.connections as f64 * seconds.max(1e-9)),
        // seconds the connections were behind the offered schedule, a connection
        "late_seconds_per_connection": total.late.as_secs_f64() / args.connections as f64,
        "accepted_per_second_series": total.per_second,
    }))
}

// ---- scan ------------------------------------------------------------------

/// GET over the node's unix socket: (status, body).
fn unix_get(
    socket: &std::path::Path,
    host: &str,
    target: &str,
) -> Result<(u16, Vec<u8>), anyhow::Error> {
    let mut stream = std::os::unix::net::UnixStream::connect(socket)
        .with_context(|| format!("{}", socket.display()))?;
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    stream.write_all(
        format!("GET {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes(),
    )?;
    let mut data = Vec::new();
    stream.read_to_end(&mut data)?;
    let split = data
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| anyhow!("{target}: no reply"))?;
    let head = String::from_utf8_lossy(&data[..split]).to_string();
    let status: u16 = head
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| anyhow!("{target}: {head}"))?;
    Ok((status, data[split + 4..].to_vec()))
}

fn unix_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

fn unix_us() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_micros() as u64)
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn scan(args: ScanArgs) -> Result<serde_json::Value, anyhow::Error> {
    let mut seen = std::collections::HashSet::<psibase::Checksum256>::new();
    let mut repeated = 0u64;
    let mut listed = String::new();
    let needle: Vec<u8> = if args.run_id == 0 {
        b"bank ".to_vec()
    } else {
        format!("bank {:08x} ", args.run_id).into_bytes()
    };
    let tokens = psibase::account!("tokens");
    let transfer = psibase::MethodNumber::from("transfer");
    let (mut blocks, mut transactions, mut transfers, mut block_bytes, mut proof_bytes) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    let (mut first_time, mut last_time) = (None, None);
    let mut num = args.from;
    while args.to == 0 || num <= args.to {
        let (status, body) = unix_get(
            &args.socket,
            &args.host,
            &format!("/native/admin/rs/state-delta/{num}/block"),
        )?;
        if status == 404 {
            break;
        }
        if status != 200 {
            return Err(anyhow!("block {num}: HTTP {status}"));
        }
        let block: psibase::Block =
            psio::pssz::try_from_pssz_trusted(&body).map_err(|e| anyhow!("block {num}: {e}"))?;
        let mut of_run = 0u64;
        for packed in &block.transactions {
            let transaction: psibase::Transaction =
                psio::pssz::try_from_pssz_trusted(packed.bytes())
                    .map_err(|e| anyhow!("block {num}: a transaction: {e}"))?;
            if let [action] = &transaction.actions[..] {
                if action.service == tokens
                    && action.method == transfer
                    && contains(&action.rawData, &needle)
                {
                    // (a transfer of a run is one action with one memo: the same
                    // bytes twice are one transfer in two places)
                    if !seen.insert(psibase::sha256(&action.rawData[..])) {
                        repeated += 1;
                    }
                    if args.list.is_some() {
                        let raw = &action.rawData[..];
                        if let Some(at) = raw.windows(needle.len()).position(|w| w == &needle[..]) {
                            let memo: String = raw[at + needle.len()..]
                                .iter()
                                .take_while(|c| c.is_ascii_digit() || **c == b' ')
                                .map(|c| *c as char)
                                .collect();
                            listed.push_str(&format!("{} {}\n", memo.trim(), num));
                        }
                    }
                    of_run += 1;
                }
            }
        }
        let proofs: u64 = block.proofs.as_ref().map_or(0, |p| {
            p.iter()
                .map(|t| t.iter().map(|p| p.len() as u64).sum::<u64>())
                .sum()
        });
        let time = serde_json::to_value(&block.header.time)?;
        if first_time.is_none() {
            first_time = Some(time.clone());
        }
        last_time = Some(time.clone());
        if !args.quiet {
            println!(
                "{}",
                serde_json::json!({"block": num, "time": time, "transactions": block.transactions.len(),
                                   "transfers": of_run, "bytes": body.len(), "proof_bytes": proofs})
            );
        }
        blocks += 1;
        transactions += block.transactions.len() as u64;
        transfers += of_run;
        block_bytes += body.len() as u64;
        proof_bytes += proofs;
        num += 1;
    }
    if let Some(path) = &args.list {
        std::fs::write(path, listed)?;
    }
    Ok(serde_json::json!({
        "command": "scan", "from": args.from, "to": num - 1, "blocks": blocks, "transactions": transactions,
        "transfers": transfers, "repeated": repeated, "block_bytes": block_bytes, "proof_bytes": proof_bytes,
        "first_time": first_time, "last_time": last_time,
    }))
}

// ---- observe ---------------------------------------------------------------

/// A keep-alive connection to the node's unix socket.
struct Admin {
    socket: std::path::PathBuf,
    host: String,
    stream: Option<std::os::unix::net::UnixStream>,
    buffer: Vec<u8>,
    connects: u64,
}

impl Admin {
    /// GET: (status, body). A failure closes the connection; the next
    /// call connects again.
    fn get(&mut self, target: &str) -> Result<(u16, Vec<u8>), anyhow::Error> {
        let result = self.get_once(target);
        if result.is_err() {
            self.stream = None;
            self.buffer.clear();
        }
        result
    }

    fn get_once(&mut self, target: &str) -> Result<(u16, Vec<u8>), anyhow::Error> {
        if self.stream.is_none() {
            let stream = std::os::unix::net::UnixStream::connect(&self.socket)
                .with_context(|| format!("{}", self.socket.display()))?;
            stream.set_read_timeout(Some(Duration::from_secs(10)))?;
            self.stream = Some(stream);
            self.connects += 1;
        }
        let stream = self.stream.as_mut().unwrap();
        stream.write_all(
            format!("GET {target} HTTP/1.1\r\nHost: {}\r\n\r\n", self.host).as_bytes(),
        )?;
        let mut chunk = [0u8; 65536];
        let split = loop {
            if let Some(split) = self.buffer.windows(4).position(|w| w == b"\r\n\r\n") {
                break split;
            }
            let n = stream.read(&mut chunk)?;
            if n == 0 {
                return Err(anyhow!("{target}: the node closed the connection"));
            }
            self.buffer.extend_from_slice(&chunk[..n]);
        };
        let head = String::from_utf8_lossy(&self.buffer[..split]).to_string();
        let status: u16 = head
            .split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| anyhow!("{target}: {head}"))?;
        let length: usize = head
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, value)| value.trim().parse().ok())
            .ok_or_else(|| anyhow!("{target}: a reply without Content-Length"))?;
        let close = head
            .lines()
            .any(|line| line.to_ascii_lowercase().replace(' ', "") == "connection:close");
        while self.buffer.len() < split + 4 + length {
            let n = stream.read(&mut chunk)?;
            if n == 0 {
                return Err(anyhow!(
                    "{target}: the node closed the connection inside a reply"
                ));
            }
            self.buffer.extend_from_slice(&chunk[..n]);
        }
        let body = self.buffer[split + 4..split + 4 + length].to_vec();
        self.buffer.drain(..split + 4 + length);
        if close {
            self.stream = None;
            self.buffer.clear();
        }
        Ok((status, body))
    }
}

fn summary_us(values: &mut [u64]) -> serde_json::Value {
    if values.is_empty() {
        return serde_json::json!({"count": 0});
    }
    values.sort();
    let at = |p: f64| {
        values[((values.len() as f64 * p).ceil() as usize).clamp(1, values.len()) - 1] as f64
            / 1000.0
    };
    serde_json::json!({"count": values.len(), "min": values[0] as f64 / 1000.0, "p50": at(0.50), "p90": at(0.90),
                       "p99": at(0.99), "max": at(1.0), "mean": values.iter().sum::<u64>() as f64 / values.len() as f64 / 1000.0})
}

fn observe(args: ObserveArgs) -> Result<serde_json::Value, anyhow::Error> {
    let mut admin = Admin {
        socket: args.socket.clone(),
        host: args.host.clone(),
        stream: None,
        buffer: Vec::new(),
        connects: 0,
    };
    // (head, last irreversible) of the node's status
    fn numbers(reply: Result<(u16, Vec<u8>), anyhow::Error>) -> Option<(u32, u32)> {
        let (status, body) = reply.ok()?;
        let status: serde_json::Value =
            (status == 200).then(|| serde_json::from_slice(&body).ok())??;
        Some((
            status["head"]["blockNum"].as_u64()? as u32,
            status["irreversible"]["blockNum"].as_u64()? as u32,
        ))
    }
    let (head, _) = numbers(admin.get("/native/admin/rs/status"))
        .ok_or_else(|| anyhow!("the node's status names no head"))?;
    let needle: Vec<u8> = if args.run_id == 0 {
        b"bank ".to_vec()
    } else {
        format!("bank {:08x} ", args.run_id).into_bytes()
    };
    let tokens = psibase::account!("tokens");
    let transfer = psibase::MethodNumber::from("transfer");
    let started = Instant::now();
    let length = Duration::from_secs_f64(args.seconds);
    let mut next = head + 1;
    let mut seen = std::collections::HashSet::<(u64, u64)>::new();
    /// A block that was received and is not irreversible yet
    struct Held {
        number: u32,
        received: u64,
        transactions: usize,
        /// (client, number, signed)
        transfers: Vec<(u64, u64, u64)>,
    }
    let mut held = std::collections::VecDeque::<Held>::new();
    let (mut listed, mut block_list) = (String::new(), String::new());
    let (
        mut latencies,
        mut finals,
        mut block_gaps,
        mut poll_gaps,
        mut final_gaps,
        mut block_to_final,
    ) = (
        Vec::<u64>::new(),
        Vec::<u64>::new(),
        Vec::<u64>::new(),
        Vec::<u64>::new(),
        Vec::<u64>::new(),
        Vec::<u64>::new(),
    );
    let (mut blocks, mut of_run, mut untimed, mut negative, mut again, mut errors, mut not_final) =
        (0u64, 0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    let mut last_block_at = None;
    // (when the status that did not yet show a block, or show it final,
    // was asked for: the change came between that and the reply that shows it)
    let mut asked_before = unix_us();
    while started.elapsed() < length {
        let asked = unix_us();
        let reply = numbers(admin.get("/native/admin/rs/status"));
        let received = unix_us();
        let Some((head, irreversible)) = reply else {
            errors += 1;
            std::thread::sleep(Duration::from_micros(args.poll_us.max(1000)));
            continue;
        };
        while next <= head {
            let body = match admin.get(&format!("/native/admin/rs/state-delta/{next}/block")) {
                Ok((200, body)) => body,
                // (the status is ahead of what can be read for a moment)
                Ok((404, _)) => break,
                _ => {
                    errors += 1;
                    break;
                }
            };
            poll_gaps.push(received.saturating_sub(asked_before));
            let block: psibase::Block = psio::pssz::try_from_pssz_trusted(&body)
                .map_err(|e| anyhow!("block {next}: {e}"))?;
            if let Some(last) = last_block_at {
                block_gaps.push(received.saturating_sub(last));
            }
            last_block_at = Some(received);
            let mut transfers = Vec::new();
            for packed in &block.transactions {
                let transaction: psibase::Transaction =
                    psio::pssz::try_from_pssz_trusted(packed.bytes())
                        .map_err(|e| anyhow!("block {next}: a transaction: {e}"))?;
                let [action] = &transaction.actions[..] else {
                    continue;
                };
                if action.service != tokens || action.method != transfer {
                    continue;
                }
                let raw = &action.rawData[..];
                let Some(at) = raw.windows(needle.len()).position(|w| w == &needle[..]) else {
                    continue;
                };
                of_run += 1;
                // `bank <run> <client> <number> t=<microseconds>`
                let memo: String = raw[at..]
                    .iter()
                    .take_while(|c| c.is_ascii_graphic() || **c == b' ')
                    .map(|c| *c as char)
                    .collect();
                let words: Vec<&str> = memo.split(' ').collect();
                let numbers = (|| {
                    Some((
                        words.get(2)?.parse::<u64>().ok()?,
                        words.get(3)?.parse::<u64>().ok()?,
                    ))
                })();
                let signed = words
                    .get(4)
                    .and_then(|w| w.strip_prefix("t="))
                    .and_then(|w| {
                        w.chars()
                            .take_while(|c| c.is_ascii_digit())
                            .collect::<String>()
                            .parse::<u64>()
                            .ok()
                    });
                let (Some((client, number)), Some(signed)) = (numbers, signed) else {
                    untimed += 1;
                    continue;
                };
                // (a transfer in two blocks: the first is when it was received)
                if !seen.insert((client, number)) {
                    again += 1;
                    continue;
                }
                if received < signed {
                    negative += 1;
                    continue;
                }
                latencies.push(received - signed);
                transfers.push((client, number, signed));
            }
            held.push_back(Held {
                number: next,
                received,
                transactions: block.transactions.len(),
                transfers,
            });
            blocks += 1;
            next += 1;
        }
        while held
            .front()
            .is_some_and(|block| block.number <= irreversible)
        {
            let block = held.pop_front().unwrap();
            final_gaps.push(received.saturating_sub(asked_before));
            block_to_final.push(received - block.received);
            block_list.push_str(&format!(
                "{} {} {} {}\n",
                block.number, block.received, received, block.transactions
            ));
            for (client, number, signed) in block.transfers {
                finals.push(received - signed);
                listed.push_str(&format!(
                    "{client} {number} {} {signed} {} {received}\n",
                    block.number, block.received
                ));
            }
        }
        asked_before = asked;
        std::thread::sleep(Duration::from_micros(args.poll_us));
    }
    for block in held {
        block_list.push_str(&format!(
            "{} {} 0 {}\n",
            block.number, block.received, block.transactions
        ));
        for (client, number, signed) in block.transfers {
            not_final += 1;
            listed.push_str(&format!(
                "{client} {number} {} {signed} {} 0\n",
                block.number, block.received
            ));
        }
    }
    if let Some(path) = &args.list {
        std::fs::write(path, listed)?;
    }
    if let Some(path) = &args.blocks {
        std::fs::write(path, block_list)?;
    }
    Ok(serde_json::json!({
        "command": "observe", "socket": args.socket, "run_id": format!("{:08x}", args.run_id), "seconds": started.elapsed().as_secs_f64(),
        "poll_us": args.poll_us, "first_block": head + 1, "blocks": blocks, "transfers": of_run,
        "without_time": untimed, "received_before_signed": negative, "in_a_block_again": again, "failed_requests": errors,
        "not_final_at_the_end": not_final, "connections_made": admin.connects,
        // the block received here minus signed, each transfer once
        "latency_ms": summary_us(&mut latencies),
        // the block irreversible here (the node's status says so) minus signed
        "final_ms": summary_us(&mut finals),
        // a block: irreversible here minus received here
        "block_received_to_final_ms": summary_us(&mut block_to_final),
        // between two blocks being received here
        "block_interval_ms": summary_us(&mut block_gaps),
        // for each block: from the last status that did not show it being
        // asked for to the status that shows it being received. The block
        // became visible at the node inside that span: the resolution of
        // `received`; `final_resolution_ms` is the same for irreversible
        "resolution_ms": summary_us(&mut poll_gaps),
        "final_resolution_ms": summary_us(&mut final_gaps),
    }))
}

fn main() -> Result<(), anyhow::Error> {
    let args = <Args as clap::Parser>::parse();
    let result = match args.command {
        Command::Scan(args) => scan(args)?,
        Command::Observe(args) => observe(args)?,
        Command::Setup(args) => tokio::runtime::Runtime::new()?.block_on(setup(args))?,
        Command::Client(args) => tokio::runtime::Runtime::new()?.block_on(client(args))?,
    };
    println!("{}", result);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn expire_seconds_is_at_most_the_margin_of_the_hash_mode() {
        // What setup (60) and client (30) had as their defaults: refused,
        // and the message names the limit
        for command in ["setup", "client"] {
            for refused in ["9", "30", "60", "0"] {
                let error =
                    Args::try_parse_from(["psibase-bank", command, "--expire-seconds", refused])
                        .unwrap_err()
                        .to_string();
                assert!(error.contains("--expire-seconds"), "{error}");
                assert!(error.contains("1 to 8 seconds"), "{error}");
            }
            // In range: the option is accepted (what is refused then is
            // the rest of the command line, which names no key)
            let error = Args::try_parse_from(["psibase-bank", command, "--expire-seconds", "8"])
                .unwrap_err()
                .to_string();
            assert!(!error.contains("1 to 8 seconds"), "{error}");
        }
    }

    /// WHO BILLS IS THE CHAIN'S TO SAY. (The faults: an answer that does
    /// not say taken for "nobody bills", so that a chain that bills gets
    /// accounts with no fuel; a billing account of this program's own
    /// choosing.)
    #[test]
    fn who_bills_is_read_from_what_transact_answers() {
        let read = |text: &str| who_bills_from(&serde_json::from_str(text).unwrap());
        for name in ["biller", "fuel"] {
            assert_eq!(
                read(&format!(r#"{{"billingService":"{name}"}}"#)).unwrap(),
                Some(AccountNumber::from_exact(name).unwrap())
            );
        }
        assert_eq!(read(r#"{"billingService":null}"#).unwrap(), None);
        for unsaid in [
            r#"{}"#,
            r#"{"billing":null}"#,
            r#"{"billingService":7}"#,
            r#"{"billingService":"No Such"}"#,
            r#"null"#,
            r#""biller""#,
        ] {
            assert!(read(unsaid).is_err(), "{unsaid}");
        }
    }

    /// A node that answers every request with `body`, as JSON: its URL, a
    /// client that reaches it under its services' host names, and what it
    /// was asked (each request whole, head and body).
    fn stand_in_node(
        body: &'static str,
    ) -> (
        url::Url,
        reqwest::Client,
        Arc<std::sync::Mutex<Vec<String>>>,
    ) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut request = Vec::new();
                let mut buffer = [0u8; 1024];
                // (The head, then as many bytes as its Content-Length says.)
                let whole = |request: &[u8]| {
                    let text = String::from_utf8_lossy(request).to_lowercase();
                    text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                        let length = head
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length:"))
                            .map_or(0, |n| n.trim().parse().unwrap());
                        body.len() >= length
                    })
                };
                while !whole(&request) {
                    match stream.read(&mut buffer) {
                        Ok(n) if n > 0 => request.extend_from_slice(&buffer[..n]),
                        _ => break,
                    }
                }
                log.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&request).to_string());
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            }
        });
        let api = url::Url::parse(&format!("http://node.test:{}/", at.port())).unwrap();
        let client = reqwest::Client::builder()
            .no_proxy()
            .resolve("transact.node.test", at)
            .build()
            .unwrap();
        (api, client, asked)
    }

    /// (The faults: the fuel paid to an account of this program's own
    /// choosing on a chain billed by another, where nobody reads it; the
    /// chain not asked, or asked of another service than `transact`.)
    #[test]
    fn left_out_the_billing_account_is_what_the_chain_says_when_asked() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        for (answer, bills) in [
            (r#"{"data":{"billingService":"biller"}}"#, Some("biller")),
            (r#"{"data":{"billingService":null}}"#, None),
        ] {
            let (api, client, asked) = stand_in_node(answer);
            assert_eq!(
                runtime.block_on(who_bills(None, &client, &api)).unwrap(),
                bills.map(|name| AccountNumber::from_exact(name).unwrap())
            );
            let asked = asked.lock().unwrap();
            assert_eq!(asked.len(), 1, "{asked:?}");
            let request = asked[0].to_lowercase();
            assert!(request.starts_with("post /graphql "), "{request}");
            assert!(
                request.contains("\r\nhost: transact.node.test:"),
                "{request}"
            );
            assert!(
                request.ends_with("\r\n\r\nquery { billingservice }"),
                "{request}"
            );
        }
        // An answer that does not say: an error that names the way out.
        let (api, client, _) =
            stand_in_node(r#"{"errors":[{"message":"no field billingService"}]}"#);
        let unsaid = runtime
            .block_on(who_bills(None, &client, &api))
            .unwrap_err();
        assert!(
            format!("{unsaid:#}").contains("--billing <account>"),
            "{unsaid:#}"
        );
    }

    /// (The faults: the option not known, or not read as an account; the
    /// chain asked although the caller said who bills.)
    #[test]
    fn the_billing_account_given_is_used_as_given_and_the_chain_is_not_asked() {
        // Known: what is refused is the rest of the command line, which names no key.
        let error = Args::try_parse_from(["psibase-bank", "setup", "--billing", "biller"])
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("required arguments were not provided")
                && !error.contains("unexpected argument"),
            "{error}"
        );
        let refused = Args::try_parse_from(["psibase-bank", "setup", "--billing", "No Such"])
            .unwrap_err()
            .to_string();
        assert!(
            refused.contains("invalid value 'No Such' for '--billing <ACCOUNT>'"),
            "{refused}"
        );

        // (The node would name another account: it is not asked.)
        let (api, client, asked) = stand_in_node(r#"{"data":{"billingService":"other"}}"#);
        let biller = AccountNumber::from_exact("biller").unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        assert_eq!(
            runtime
                .block_on(who_bills(Some(biller), &client, &api))
                .unwrap(),
            Some(biller)
        );
        assert!(asked.lock().unwrap().is_empty());
    }
}
