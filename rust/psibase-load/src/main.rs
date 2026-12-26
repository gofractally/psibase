// psibase-load: a load generator that is not the bottleneck.
//
//   cargo build -r --bin psibase-load --manifest-path rust/Cargo.toml --target-dir build/rust
//
// Two modes, one JSON line of results on stdout per run:
//
//   push  Prepares signed token transfers ahead of time (real signatures,
//         each transaction unique; a `tokens` transfer of 1 from the
//         sender's own balance to the receiver's), then pushes them over
//         keep-alive HTTP
//         connections, as fast as the node answers or at a fixed offered
//         rate. Transactions are prepared in batches, each with the tapos
//         of the moment it is prepared, so a run can last as long as it
//         likes; only the time spent pushing is counted. A transaction
//         expires --expire-seconds (at most 8) after the time of the head
//         block its batch was prepared at (gofractally/psibase#2512: the
//         chain keeps its id until then, and takes none that expires more
//         than 10 seconds after its block): a batch must be signed and
//         sent within that, so keep --batch small enough, or use
//         --duration, which signs as it sends.
//   get   Repeats one cheap query.
//
// The node answers a push at the level asked for (--wait-for: none,
// speculative, block or final; gofractally/psibase#2419). With `block`,
// the default, a transaction is in flight until its block is published,
// so the number of transactions in flight is the number of connections,
// and the throughput a run can reach is bounded by
// connections / (time to be in a published block). Use enough connections.
//
// See tests/timing/usage_metering.py for a complete run against a node.
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::anyhow;
use psibase::services::token_types::Quantity;
use psibase::services::tokens::{Address, Wrapper as Tokens};
use psibase::{AnyPrivateKey, ServiceWrapper};

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq)]
enum Mode {
    Push,
    Get,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq)]
enum WaitFor {
    None,
    Speculative,
    Block,
    Final,
}

/// Push prepared signed transfers, or repeat a query, and report throughput and latency
#[derive(clap::Parser, Debug)]
#[clap(author, version, about, long_about = None)]
struct Args {
    /// The node's root URL, e.g. http://psibase.localhost:8080/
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

    /// Send every request over this UNIX socket of the node, whatever the
    /// URL's host and port are (they are sent as the Host). A node serves
    /// nothing over plain HTTP on a port: its socket is where a load
    /// without TLS goes.
    #[clap(long, value_name = "PATH", conflicts_with = "connect")]
    unix: Option<std::path::PathBuf>,

    #[clap(long, value_enum, default_value = "push")]
    mode: Mode,

    /// Number of requests
    #[clap(short = 'n', long, default_value_t = 1000)]
    count: usize,

    /// Number of keep-alive connections (requests in flight)
    #[clap(short = 'c', long, default_value_t = 64)]
    connections: usize,

    /// Offered requests per second. 0: as fast as the node answers
    #[clap(short = 'r', long, default_value_t = 0.0)]
    rate: f64,

    /// Send `Authorization: Bearer <TOKEN>`: run the load as a logged-in account
    #[clap(long, value_name = "TOKEN")]
    token: Option<String>,

    /// An additional request header, `Name: value` (repeatable)
    #[clap(short = 'H', long = "header", value_name = "HEADER")]
    headers: Vec<String>,

    /// Give every connection a forwarded address of its own: connection i
    /// sends `X-Forwarded-For: <BASE + i + 1>` (BASE is an IPv4 address whose
    /// last number is ignored, e.g. 198.51.100.0; after 254 connections the
    /// next /24 is used). To a node that trusts this client as a proxy each
    /// connection is then a different anonymous client. Each connection
    /// sends its share of the requests one after the other.
    #[clap(long, value_name = "BASE")]
    forwarded_per_connection: Option<std::net::Ipv4Addr>,

    /// push: when the node answers
    #[clap(long, value_enum, default_value = "block")]
    wait_for: WaitFor,

    /// push: the account that sends the transfers (repeatable; all sign with
    /// --sign). It must hold the token
    #[clap(long, value_name = "ACCOUNT", value_parser = psibase::AccountNumber::from_exact)]
    from: Vec<psibase::AccountNumber>,

    /// push: the account that receives the transfers. It should take the
    /// token at once (`accept`, then `setState` 1), as `bob` of the TestUsers
    /// package does: otherwise every transfer waits in an escrow of its own
    #[clap(long, value_name = "ACCOUNT", default_value = "bob", value_parser = psibase::AccountNumber::from_exact)]
    to: psibase::AccountNumber,

    /// push: sign with this key (a PKCS #8 PEM file; repeatable). Without it
    /// the transactions are unsigned and no signature is verified. Which
    /// code checks a key's signature is read from the chain with the head:
    /// from the record of a --from account that holds the key, otherwise
    /// from the node's list of the chain's key checkers
    #[clap(short = 's', long, value_name = "KEY")]
    sign: Vec<AnyPrivateKey>,

    /// push: token id (1: the token the TestUsers package gives `alice` and `bob`)
    #[clap(long, default_value_t = 1)]
    token_id: u32,

    /// push: transactions prepared (signed) per batch
    #[clap(long, default_value_t = 2000)]
    batch: usize,

    /// push: seconds until a transaction expires, counted from the time of
    /// the chain's head block when it is signed. At most 8: the chain takes
    /// no transaction that expires more than 10 seconds after its block
    #[clap(long, default_value_t = 8, value_parser = psibase::parse_hash_lifetime)]
    expire_seconds: i64,

    /// get: the service whose subdomain is queried
    #[clap(long, default_value = "transact")]
    service: String,

    /// get: the path
    #[clap(long, default_value = "/common/tapos/head")]
    path: String,

    /// push: push for this many seconds instead of --count requests, without
    /// a pause: --signers threads prepare transactions into a queue of
    /// --queue while the connections push (see `sustained`). 0: off
    #[clap(long, default_value_t = 0.0)]
    duration: f64,

    /// push --duration: threads that build and sign transactions
    #[clap(long, default_value_t = 4)]
    signers: usize,

    /// push --duration: prepared transactions that may wait to be sent
    #[clap(long, default_value_t = 4096)]
    queue: usize,

    /// push --duration: transfer in a ring, each --from account to the next
    /// one, instead of all to --to (each must then take the token at once)
    #[clap(long)]
    ring: bool,

    /// A label copied into the output
    #[clap(long, default_value = "")]
    label: String,
}

#[derive(Default)]
struct Stats {
    accepted: usize,
    failures: BTreeMap<String, usize>,
    latencies: Vec<Duration>,
    busy: Duration,
}

impl Stats {
    fn merge(&mut self, other: Stats) {
        self.accepted += other.accepted;
        for (k, v) in other.failures {
            *self.failures.entry(k).or_default() += v;
        }
        self.latencies.extend(other.latencies);
    }
}

fn service_url(api: &url::Url, service: &str, path: &str) -> Result<url::Url, anyhow::Error> {
    let mut url = api.clone();
    let host = api.host_str().ok_or_else(|| anyhow!("--api has no host"))?;
    url.set_host(Some(&format!("{}.{}", service, host)))?;
    Ok(url.join(path)?)
}

// The forwarded address of connection `index`
fn forwarded_address(base: std::net::Ipv4Addr, index: usize) -> std::net::Ipv4Addr {
    let network = u32::from(base) & 0xffff_ff00;
    std::net::Ipv4Addr::from(
        network
            .wrapping_add(((index / 254) as u32) << 8)
            .wrapping_add((index % 254) as u32 + 1),
    )
}

fn make_client(args: &Args, forwarded: Option<String>) -> Result<reqwest::Client, anyhow::Error> {
    let mut headers = reqwest::header::HeaderMap::new();
    if let Some(address) = forwarded {
        headers.insert("X-Forwarded-For", address.parse()?);
    }
    if let Some(token) = &args.token {
        headers.insert(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", token).parse()?,
        );
    }
    for header in &args.headers {
        let (name, value) = header
            .split_once(':')
            .ok_or_else(|| anyhow!("--header expects `Name: value`"))?;
        headers.insert(
            reqwest::header::HeaderName::from_bytes(name.trim().as_bytes())?,
            value.trim().parse()?,
        );
    }
    let per_connection = args.forwarded_per_connection.is_some();
    let mut builder = reqwest::Client::builder()
        .default_headers(headers)
        .pool_max_idle_per_host(if per_connection { 1 } else { args.connections })
        .pool_idle_timeout(None)
        .tcp_nodelay(true);
    if let Some(path) = &args.unix {
        builder = builder.unix_socket(path.clone());
    }
    if let Some(addr) = args.connect {
        let host = args
            .api
            .host_str()
            .ok_or_else(|| anyhow!("--api has no host"))?;
        builder = builder.resolve(host, addr);
        for service in ["transact", args.service.as_str()] {
            builder = builder.resolve(&format!("{}.{}", service, host), addr);
        }
    }
    Ok(builder.build()?)
}

// What went wrong, short enough to count by
fn failure_kind(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    let mut kind: String = line.chars().take(80).collect();
    if kind.is_empty() {
        kind = "empty reply".to_string();
    }
    kind
}

async fn one_request(request: reqwest::RequestBuilder, push: bool) -> Result<(), String> {
    let reply = request.send().await.map_err(|e| {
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
    if push {
        // The reply is a PushReply (packages/system/Transact/PUSH-LEVELS.md):
        // `outcome` is "ok" when the level asked for was reached; otherwise
        // `error` says why not, in words.
        let reply: serde_json::Value =
            serde_json::from_slice(&body).map_err(|_| "reply is not JSON".to_string())?;
        match reply.get("outcome").and_then(|outcome| outcome.as_str()) {
            Some("ok") => {}
            Some(outcome) => {
                let words = reply
                    .get("error")
                    .and_then(|e| e.as_str())
                    .unwrap_or(outcome);
                return Err(failure_kind(words));
            }
            None => return Err("reply names no outcome".to_string()),
        }
    }
    Ok(())
}

// Sends the requests over at most `connections` connections, `rate` per
// second if it is not 0, and waits for every answer.
async fn run_batch(
    requests: Vec<reqwest::RequestBuilder>,
    connections: usize,
    rate: f64,
    push: bool,
) -> Stats {
    let semaphore = Arc::new(tokio::sync::Semaphore::new(connections));
    let start = Instant::now();
    let mut tasks = Vec::with_capacity(requests.len());
    for (i, request) in requests.into_iter().enumerate() {
        if rate > 0.0 {
            tokio::time::sleep_until((start + Duration::from_secs_f64(i as f64 / rate)).into())
                .await;
        }
        let permit = semaphore.clone().acquire_owned().await.unwrap();
        tasks.push(tokio::spawn(async move {
            let sent = Instant::now();
            let result = one_request(request, push).await;
            drop(permit);
            (sent.elapsed(), result)
        }));
    }
    let mut stats = Stats::default();
    for task in tasks {
        match task.await {
            Ok((latency, Ok(()))) => {
                stats.accepted += 1;
                stats.latencies.push(latency);
            }
            Ok((_, Err(kind))) => *stats.failures.entry(kind).or_default() += 1,
            Err(_) => *stats.failures.entry("task failed".to_string()).or_default() += 1,
        }
    }
    stats.busy = start.elapsed();
    stats
}

// The same when every connection is a client of its own: request i belongs
// to connection i % connections, and a connection sends its requests one
// after the other (at their scheduled times if a rate is given).
async fn run_batch_per_connection(
    requests: Vec<reqwest::RequestBuilder>,
    connections: usize,
    rate: f64,
    push: bool,
) -> Stats {
    let start = Instant::now();
    let mut queues: Vec<Vec<(usize, reqwest::RequestBuilder)>> =
        (0..connections).map(|_| Vec::new()).collect();
    for (i, request) in requests.into_iter().enumerate() {
        queues[i % connections].push((i, request));
    }
    let mut tasks = Vec::with_capacity(connections);
    for queue in queues {
        tasks.push(tokio::spawn(async move {
            let mut stats = Stats::default();
            for (i, request) in queue {
                if rate > 0.0 {
                    tokio::time::sleep_until(
                        (start + Duration::from_secs_f64(i as f64 / rate)).into(),
                    )
                    .await;
                }
                let sent = Instant::now();
                match one_request(request, push).await {
                    Ok(()) => {
                        stats.accepted += 1;
                        stats.latencies.push(sent.elapsed());
                    }
                    Err(kind) => *stats.failures.entry(kind).or_default() += 1,
                }
            }
            stats
        }));
    }
    let mut stats = Stats::default();
    for task in tasks {
        match task.await {
            Ok(part) => stats.merge(part),
            Err(_) => *stats.failures.entry("task failed".to_string()).or_default() += 1,
        }
    }
    stats.busy = start.elapsed();
    stats
}

// What `sustained` measured besides the replies
#[derive(Default)]
struct Sustained {
    // Transactions the signers finished, and how many of them were sent
    prepared: usize,
    sent: usize,
    // The time connections spent waiting for a prepared transaction, summed
    // over the connections: 0 when the signers kept up, connections x
    // duration when the client was the limit
    queue_wait: Duration,
    // Accepted replies in each second of the run
    per_second: Vec<usize>,
}

/// What is read from the node before transactions are formed: the head to
/// sign for, and each --sign key with the id its claim names
/// (doc/consensus/claims-build.md, 3.4): the id stored with the key for a
/// --from account, else the id the key type's checker account holds now.
/// Read with every head, never kept longer.
async fn read_signing(
    args: &Args,
    client: &reqwest::Client,
) -> Result<(psibase::SigningHead, Vec<psibase::CheckedKey>), anyhow::Error> {
    let signs_for = psibase::SignsFor::of_accounts(&args.from, &[]);
    let keys = psibase::get_checked_keys(&args.api, client, &args.sign, &signs_for).await?;
    let head = psibase::get_signing_head(&args.api, client.clone()).await?;
    Ok((head, keys))
}

// Pushes for `duration` without a pause. Signer threads build and sign
// transactions (hash mode: the reference and the time of the head as it
// was read within the last second, + --expire-seconds) into a bounded
// queue; every connection takes the next one, sends it and waits for the
// reply. So the load offered is `connections` transactions in flight at all
// times, as long as the queue is not empty; `queue_wait` says whether it was.
async fn sustained(
    args: &Args,
    client: &reqwest::Client,
    push_url: url::Url,
    run_id: u32,
) -> Result<(Stats, Sustained), anyhow::Error> {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    let expire_seconds = args.expire_seconds;
    // The head every signer signs for and the keys with the ids their
    // claims name, replaced every second
    let head = Arc::new(std::sync::RwLock::new(read_signing(args, client).await?));
    let stop = Arc::new(AtomicBool::new(false));
    let sequence = Arc::new(AtomicUsize::new(0));
    let (sender, receiver) = tokio::sync::mpsc::channel::<Vec<u8>>(args.queue.max(1));
    let receiver = Arc::new(tokio::sync::Mutex::new(receiver));

    let mut signer_threads = Vec::new();
    for _ in 0..args.signers.max(1) {
        let (head, stop, sequence, sender) =
            (head.clone(), stop.clone(), sequence.clone(), sender.clone());
        let (from, to, ring, token_id) = (args.from.clone(), args.to, args.ring, args.token_id);
        signer_threads.push(std::thread::spawn(move || -> Result<(), anyhow::Error> {
            while !stop.load(Ordering::Relaxed) {
                let n = sequence.fetch_add(1, Ordering::Relaxed);
                let sender_account = from[n % from.len()];
                let receiver_account = if ring { from[(n + 1) % from.len()] } else { to };
                let memo = format!("load {:08x} {}", run_id, n);
                let action = Tokens::pack_from(sender_account).transfer(
                    token_id,
                    Address::own(sender_account),
                    Address::own(receiver_account),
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
                let packed = psio::to_pssz(&psibase::sign_transaction(trx, &head, &keys)?);
                if sender.blocking_send(packed).is_err() {
                    break;
                }
            }
            Ok(())
        }));
    }
    drop(sender);

    let refresher = {
        let (head, stop, client, api) =
            (head.clone(), stop.clone(), client.clone(), args.api.clone());
        let (sign, from) = (
            args.sign.clone(),
            psibase::SignsFor::of_accounts(&args.from, &[]),
        );
        tokio::spawn(async move {
            while !stop.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_secs(1)).await;
                // The ids first: the head's few seconds are not spent on them
                let Ok(keys) = psibase::get_checked_keys(&api, &client, &sign, &from).await else {
                    continue;
                };
                if let Ok(now) = psibase::get_signing_head(&api, client.clone()).await {
                    *head.write().unwrap() = (now, keys);
                }
            }
        })
    };

    // Let the queue fill before the clock starts
    let fill = Instant::now();
    while sequence.load(Ordering::Relaxed) < args.queue.max(1)
        && fill.elapsed() < Duration::from_secs(30)
    {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let start = Instant::now();
    let length = Duration::from_secs_f64(args.duration);
    let mut tasks = Vec::with_capacity(args.connections);
    for _ in 0..args.connections {
        let (client, url, receiver) = (client.clone(), push_url.clone(), receiver.clone());
        tasks.push(tokio::spawn(async move {
            let mut stats = Stats::default();
            let mut more = Sustained::default();
            while start.elapsed() < length {
                let waiting = Instant::now();
                let packed = match receiver.lock().await.recv().await {
                    Some(packed) => packed,
                    None => break,
                };
                more.queue_wait += waiting.elapsed();
                more.sent += 1;
                let request = client
                    .post(url.clone())
                    .header("Content-Type", "application/octet-stream")
                    .header("Accept", "application/json")
                    .body(packed);
                let sent = Instant::now();
                match one_request(request, true).await {
                    Ok(()) => {
                        stats.accepted += 1;
                        stats.latencies.push(sent.elapsed());
                        let second = start.elapsed().as_secs() as usize;
                        if more.per_second.len() <= second {
                            more.per_second.resize(second + 1, 0);
                        }
                        more.per_second[second] += 1;
                    }
                    Err(kind) => *stats.failures.entry(kind).or_default() += 1,
                }
            }
            (stats, more)
        }));
    }
    let mut stats = Stats::default();
    let mut more = Sustained::default();
    for task in tasks {
        match task.await {
            Ok((part, part_more)) => {
                stats.merge(part);
                more.sent += part_more.sent;
                more.queue_wait += part_more.queue_wait;
                if more.per_second.len() < part_more.per_second.len() {
                    more.per_second.resize(part_more.per_second.len(), 0);
                }
                for (i, n) in part_more.per_second.iter().enumerate() {
                    more.per_second[i] += n;
                }
            }
            Err(_) => *stats.failures.entry("task failed".to_string()).or_default() += 1,
        }
    }
    stats.busy = start.elapsed();
    stop.store(true, Ordering::Relaxed);
    // Signers blocked on a full queue end when it is closed
    receiver.lock().await.close();
    for thread in signer_threads {
        thread
            .join()
            .map_err(|_| anyhow!("a signer thread panicked"))??;
    }
    refresher.abort();
    more.prepared = sequence.load(Ordering::Relaxed);
    Ok((stats, more))
}

fn percentile(sorted: &[Duration], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let index = ((sorted.len() as f64 * p).ceil() as usize).clamp(1, sorted.len()) - 1;
    sorted[index].as_secs_f64() * 1000.0
}

#[tokio::main]
async fn main() -> Result<(), anyhow::Error> {
    let args = <Args as clap::Parser>::parse();
    if args.connections == 0 || args.count == 0 {
        return Err(anyhow!("--connections and --count must be at least 1"));
    }
    let client = make_client(&args, None)?;
    // One client, and so one connection, per forwarded address
    let mut clients = Vec::new();
    if let Some(base) = args.forwarded_per_connection {
        for i in 0..args.connections {
            clients.push(make_client(
                &args,
                Some(forwarded_address(base, i).to_string()),
            )?);
        }
    }
    let per_connection = !clients.is_empty();
    let client_for = |i: usize| -> &reqwest::Client {
        if per_connection {
            &clients[i % clients.len()]
        } else {
            &client
        }
    };
    let run_id: u32 = std::process::id() ^ (chrono::Utc::now().timestamp_subsec_nanos());
    let mut total = Stats::default();
    let mut prepare = Duration::ZERO;
    let mut pushing = Duration::ZERO;
    let mut sustained_result: Option<Sustained> = None;

    match args.mode {
        Mode::Get => {
            let url = service_url(&args.api, &args.service, &args.path)?;
            let requests = (0..args.count)
                .map(|i| client_for(i).get(url.clone()))
                .collect();
            let stats = if per_connection {
                run_batch_per_connection(requests, args.connections, args.rate, false).await
            } else {
                run_batch(requests, args.connections, args.rate, false).await
            };
            pushing = stats.busy;
            total.merge(stats);
        }
        Mode::Push => {
            if args.from.is_empty() {
                return Err(anyhow!("push needs at least one --from account"));
            }
            let wait_for = match args.wait_for {
                WaitFor::None => "none",
                WaitFor::Speculative => "speculative",
                WaitFor::Block => "block",
                WaitFor::Final => "final",
            };
            let push_url = service_url(
                &args.api,
                "transact",
                &format!("/push_transaction?wait_for={}", wait_for),
            )?;
            let mut sequence = 0usize;
            if args.duration > 0.0 {
                let (stats, more) = sustained(&args, &client, push_url.clone(), run_id).await?;
                pushing = stats.busy;
                total.merge(stats);
                sustained_result = Some(more);
                sequence = args.count;
            }
            while sequence < args.count {
                // Prepare a batch: nothing is sent while it is signed
                let started = Instant::now();
                let (head, keys) = read_signing(&args, &client).await?;
                let tapos = head.hash_tapos_expiring(args.expire_seconds);
                let n = std::cmp::min(args.batch.max(1), args.count - sequence);
                let mut requests = Vec::with_capacity(n);
                for k in 0..n {
                    let from = args.from[sequence % args.from.len()];
                    let memo = format!("load {:08x} {}", run_id, sequence);
                    sequence += 1;
                    let action = Tokens::pack_from(from).transfer(
                        args.token_id,
                        Address::own(from),
                        Address::own(args.to),
                        Quantity::from(1u64),
                        memo.try_into()?,
                        Vec::new(),
                        psibase::services::tokens::TransferFlags::NONE,
                        psibase::services::tokens::Terms::NONE,
                    );
                    let trx = psibase::Transaction {
                        tapos: tapos.clone(),
                        actions: vec![action],
                        claims: vec![],
                    };
                    let packed = psio::to_pssz(&psibase::sign_transaction(trx, &head, &keys)?);
                    requests.push(
                        client_for(k)
                            .post(push_url.clone())
                            .header("Content-Type", "application/octet-stream")
                            .header("Accept", "application/json")
                            .body(packed),
                    );
                }
                prepare += started.elapsed();
                let stats = if per_connection {
                    run_batch_per_connection(requests, args.connections, args.rate, true).await
                } else {
                    run_batch(requests, args.connections, args.rate, true).await
                };
                pushing += stats.busy;
                total.merge(stats);
                if started.elapsed().as_secs_f64() > args.expire_seconds as f64 {
                    eprintln!(
                        "psibase-load: a batch of {n} took {:.1} s to sign and send, longer than its transactions live ({} s after the head's time): the last of them will have been refused as expired. Use a smaller --batch, or --duration.",
                        started.elapsed().as_secs_f64(),
                        args.expire_seconds
                    );
                }
            }
        }
    }

    total.latencies.sort();
    let seconds = pushing.as_secs_f64();
    let failed: usize = total.failures.values().sum();
    let mut result = serde_json::json!({
        "label": args.label,
        "mode": match args.mode { Mode::Push => "push", Mode::Get => "get" },
        "requests": args.count,
        "connections": args.connections,
        "identities": if per_connection { "per-connection" } else { "one" },
        "offered_rate": args.rate,
        "wait_for": if args.mode == Mode::Push { format!("{:?}", args.wait_for).to_lowercase() } else { String::new() },
        "signed": !args.sign.is_empty(),
        "authenticated": args.token.is_some(),
        "accepted": total.accepted,
        "failed": failed,
        "failures": total.failures,
        "seconds": seconds,
        "prepare_seconds": prepare.as_secs_f64(),
        "accepted_per_second": if seconds > 0.0 { total.accepted as f64 / seconds } else { 0.0 },
        "latency_ms": {
            "p50": percentile(&total.latencies, 0.50),
            "p90": percentile(&total.latencies, 0.90),
            "p99": percentile(&total.latencies, 0.99),
            "max": percentile(&total.latencies, 1.0),
        },
    });
    if let Some(more) = sustained_result {
        result["requests"] = more.sent.into();
        result["sustained"] = serde_json::json!({
            "signers": args.signers,
            "queue": args.queue,
            "ring": args.ring,
            "prepared": more.prepared,
            "sent": more.sent,
            "queue_wait_seconds": more.queue_wait.as_secs_f64(),
            // 0: the connections never waited for the signers; 1: they
            // always did, and the client was the limit
            "queue_wait_fraction": more.queue_wait.as_secs_f64()
                / (args.connections as f64 * seconds.max(1e-9)),
            "accepted_per_second_series": more.per_second,
        });
    }
    println!("{}", result);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn expire_seconds_is_at_most_the_margin_of_the_hash_mode() {
        // The default, and anything up to it
        assert_eq!(
            Args::try_parse_from(["psibase-load"])
                .unwrap()
                .expire_seconds,
            8
        );
        assert_eq!(
            Args::try_parse_from(["psibase-load", "--expire-seconds", "3"])
                .unwrap()
                .expire_seconds,
            3
        );
        // What the option was given before the window (30, 60): refused,
        // and the message names the limit
        for refused in ["9", "30", "60", "0"] {
            let error = Args::try_parse_from(["psibase-load", "--expire-seconds", refused])
                .unwrap_err()
                .to_string();
            assert!(error.contains("--expire-seconds"), "{error}");
            assert!(error.contains("1 to 8 seconds"), "{error}");
        }
    }
}
