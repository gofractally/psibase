//! THE RUST STORE AND THE LOGS AGAINST A REAL NODE. Skipped unless
//! `XFILES_LIVE` is set (it needs a chain, a node with x-files unlocked,
//! and an account whose key roots were published from `LIVE_SEED`): see
//! `XFILES.md`, "Trying it".
//!
//! What is real: the node (every door, through `POST /v1/as` over https),
//! the registry's row and the chain id (given by the runner as the chain
//! has them), every signature and check, this crate. What stands in: the
//! supervisor (the test broker: it answers the registry's row, the
//! account's key roots and the vault's signatures from the seed), and the
//! way out (`curl`, where a plugin has `host::outside`).
//!
//! It measures what an append costs at a real node: requests, bytes sent,
//! signatures the vault makes, and time.
//!
//! Environment: `LIVE_DOMAIN` `LIVE_PORT` `LIVE_CHAIN` (hex) `LIVE_ACCOUNT`
//! `LIVE_SEED` (hex) `LIVE_HOST` `LIVE_HOST_KEY` (hex) `LIVE_CA` (a PEM
//! file) and `LIVE_APP` (default `ipfs`). `LIVE_SOCKET`: the node's unix
//! socket, in place of the port and the CA. `LIVE_TEST_WINDOW`: the host
//! is set up for tests with a window of that many milliseconds, and the
//! walk waits it out. `LIVE_SLOW_READ` (with `LIVE_SOCKET`): also looks at
//! what the node does when a file is removed while a reply is sending it.

use hosts_client_api::Host as Row;
use key_roots_client_api::keys::{self, KIND_ENC, KIND_SIG};
use key_roots_client_api::{number_of, state as roots_state, Entry};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{Error, Result};
use std::cell::RefCell;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use xfiles_client::logs::Memory;
use xfiles_client::store::{Logs, Seal, Store, Transport};
use xfiles_wire as wire;

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"))
}
fn bytes32(name: &str) -> [u8; 32] {
    wire::from_hex(&env(name).to_lowercase())
        .and_then(|b| b.try_into().ok())
        .unwrap_or_else(|| panic!("{name} is 32 bytes of hex"))
}
thread_local! {
    /// Who is signed in (none: `LIVE_ACCOUNT`), and the token of the session the plugin opened last.
    static WHO: RefCell<Option<String>> = const { RefCell::new(None) };
    static TOKEN: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}
fn who() -> String {
    WHO.with(|w| w.borrow().clone())
        .unwrap_or_else(|| env("LIVE_ACCOUNT"))
}
fn app() -> String {
    std::env::var("LIVE_APP").unwrap_or_else(|_| "ipfs".into())
}
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

thread_local! {
    /// Requests that left, the bytes of their bodies, and the vault's signatures.
    static COUNT: RefCell<(Vec<String>, u64, u32)> = const { RefCell::new((Vec::new(), 0, 0)) };
    static TABLES: RefCell<[psibase_client_plugin::store::Store; 2]> = RefCell::new(Default::default());
    static DEVICE: RefCell<usize> = const { RefCell::new(0) };
}
fn device(n: usize) {
    DEVICE.with(|d| *d.borrow_mut() = n);
}
fn mark() -> (usize, u64, u32) {
    COUNT.with(|c| {
        let c = c.borrow();
        (c.0.len(), c.1, c.2)
    })
}
fn cost(since: (usize, u64, u32)) -> (Vec<String>, u64, u32) {
    COUNT.with(|c| {
        let c = c.borrow();
        (c.0[since.0..].to_vec(), c.1 - since.1, c.2 - since.2)
    })
}

/// The way out, played by `curl`: one enveloped request to the node's `/v1/as`, as `host::outside` sends it.
struct Curl;
impl Transport for Curl {
    async fn send(&self, domain: &str, asked: wire::Enveloped) -> Result<wire::EnvelopedAnswer> {
        broker::set_now(now_ms());
        if !asked.token.is_empty() {
            TOKEN.with(|t| *t.borrow_mut() = asked.token.clone());
        }
        COUNT.with(|c| {
            let mut c = c.borrow_mut();
            c.0.push(format!(
                "{} {}",
                asked.method,
                asked.path.split('/').take(2).collect::<Vec<_>>().join("/")
            ));
            c.1 += asked.body.len() as u64;
        });
        // (`LIVE_SOCKET`: the node's own unix socket, for a node that listens on no port.)
        let socket = std::env::var("LIVE_SOCKET").ok();
        let url = match &socket {
            Some(_) => format!("http://{}.{domain}{}/as", wire::SERVICE, wire::PATH),
            None => format!(
                "https://{}.{domain}:{}{}/as",
                wire::SERVICE,
                env("LIVE_PORT"),
                wire::PATH
            ),
        };
        let reach: Vec<String> = match socket {
            Some(socket) => vec!["--unix-socket".into(), socket],
            // (The name is never asked of a name server: it is this machine.)
            None => vec![
                "--cacert".into(),
                env("LIVE_CA"),
                "--resolve".into(),
                format!("{}.{domain}:{}:127.0.0.1", wire::SERVICE, env("LIVE_PORT")),
            ],
        };
        let mut child = Command::new("curl")
            .args(["-s", "-m", "30", "-X", "POST"])
            .args(&reach)
            .args(["-H", "Content-Type: application/octet-stream"])
            .args(["--data-binary", "@-", "-w", "%{stderr}%{http_code}", &url])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::new(format!("curl: {e}")))?;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&psio::to_pssz(&asked))
            .map_err(|e| Error::new(format!("curl: {e}")))?;
        let out = child
            .wait_with_output()
            .map_err(|e| Error::new(format!("curl: {e}")))?;
        broker::set_now(now_ms());
        let status = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if status != "200" {
            return Err(Error::new(format!(
                "the node at {domain} does not take enveloped requests ({status}): {}",
                String::from_utf8_lossy(&out.stdout)
            )));
        }
        psio::from_pssz(&out.stdout)
            .map_err(|_| Error::new(format!("the node at {domain} answered something else")))
    }
}

/// The app's seal, played: the place is bound into the block.
struct Bound;
impl Seal for Bound {
    fn seal(&self, place: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
        Ok([&[place.len() as u8][..], place, plain].concat())
    }
    fn open(&self, place: &[u8], block: &[u8]) -> Result<Vec<u8>> {
        let at = 1 + *block.first().ok_or_else(|| Error::new("empty"))? as usize;
        if block.get(1..at) != Some(place) {
            return Err(Error::new("a block that is not of this place"));
        }
        Ok(block[at..].to_vec())
    }
}

/// WHAT THE NODE DOES WHEN A FILE IS REMOVED WHILE A REPLY IS STILL SENDING IT (`LIVE_SLOW_READ`, over the node's
/// socket). A block of the largest size, anybody's to read; a reader that asks for it at the public door, takes
/// the first bytes and stops; the account releases the block (its file goes with the root move); the reader goes
/// on. Says what arrived. Nothing is asserted but that the block is gone afterwards: this is a look.
async fn removed_while_sending(store: &mut Store<Curl>, domain: &str) -> Result<String> {
    use std::io::Read;
    let block: Vec<u8> = (0..1_040_000u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 24) as u8)
        .collect();
    // (The node's owner's count of files on the disk: its own door, on the node's socket.)
    let on_disk = || -> u64 {
        let out = Command::new("curl")
            .args(["-sS", "-m", "10", "--unix-socket", &env("LIVE_SOCKET")])
            .arg(format!("http://x-files.{domain}/config"))
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let at = text.find("\"files\":").expect("the owner's disk count") + 8;
        text[at..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .unwrap()
    };
    let cid = store.put(&block).await?;
    let files_with = on_disk();
    let now = store.root().await?;
    let moved = store
        .move_root(
            &now.root,
            0,
            1,
            std::slice::from_ref(&cid),
            &[],
            &[wire::Share {
                read: wire::read::PUBLIC,
                readers: Vec::new(),
                cids: vec![cid.clone()],
            }],
        )
        .await?;
    check(
        matches!(moved, xfiles_client::store::Moved::Taken(_)),
        "the block is adopted, public",
    )?;
    let mut reader = std::os::unix::net::UnixStream::connect(env("LIVE_SOCKET"))
        .map_err(|e| Error::new(format!("the node's socket: {e}")))?;
    reader
        .set_read_timeout(Some(std::time::Duration::from_secs(8)))
        .unwrap();
    let request = format!(
        "GET /v1/read/{}/{}/{} HTTP/1.1\r\nHost: x-files.{domain}\r\nConnection: close\r\n\r\n",
        env("LIVE_ACCOUNT"),
        app(),
        wire::cid_text(&cid)
    );
    reader.write_all(request.as_bytes()).unwrap();
    let mut got = vec![0u8; 4096];
    let first = reader.read(&mut got).unwrap_or(0);
    got.truncate(first);
    let head = String::from_utf8_lossy(&got[..got.len().min(300)]).to_string();
    // The reader stops; the account lets the block go.
    let now = store.root().await?;
    let moved = store
        .move_root(&now.root, 0, 1, &[], std::slice::from_ref(&cid), &[])
        .await?;
    check(
        matches!(moved, xfiles_client::store::Moved::Taken(_)),
        "the block is released",
    )?;
    check(
        store.get(&cid).await.is_err(),
        "and it is the account's no more",
    )?;
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let files_without = on_disk();
    check(
        files_without + 1 == files_with,
        "the file is off the disk while the reader has 4,096 of its bytes",
    )?;
    // The reader goes on.
    let mut rest = Vec::new();
    let ended = match reader.read_to_end(&mut rest) {
        Ok(_) => "the node closed the connection".to_string(),
        Err(e) => format!("the read ended with: {e}"),
    };
    got.extend(rest);
    let body = got
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|at| got[at + 4..].to_vec())
        .unwrap_or_default();
    let whole = body == block;
    let prefix = body.len() <= block.len() && body[..] == block[..body.len()];
    // And a reader who comes now.
    let mut late = std::os::unix::net::UnixStream::connect(env("LIVE_SOCKET")).unwrap();
    late.write_all(request.as_bytes()).unwrap();
    let mut answer = Vec::new();
    let _ = late.read_to_end(&mut answer);
    let late_line = String::from_utf8_lossy(&answer[..answer.len().min(40)])
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    Ok(format!(
        "REMOVED WHILE SENDING: the reader had taken {first} bytes ({}) when the block of {} bytes was released and its file removed (the owner's count of files went {files_with} -> {files_without}); then {}: {} body bytes arrived in all, {}; a reader who asks afterwards gets: {late_line}",
        head.lines().next().unwrap_or(""),
        block.len(),
        ended,
        body.len(),
        if whole {
            "THE WHOLE BLOCK, byte for byte"
        } else if prefix {
            "A PREFIX of the block (cut short)"
        } else {
            "bytes that are NOT the block's"
        }
    ))
}

fn check(ok: bool, what: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::new(format!("NOT SO: {what}")))
    }
}
fn record(n: usize, size: usize) -> Vec<u8> {
    (0..size).map(|i| (n * 31 + i) as u8).collect()
}

/// A segment is closed at this many bytes: the largest an open segment is rewritten at.
const CLOSE_AT: usize = 256 * 1024;

async fn walk() -> Result<String> {
    let domain = env("LIVE_DOMAIN");
    let first_holds = |mine: &[u8], theirs: &[u8]| mine > theirs;
    let mut said = Vec::new();
    let opening = (mark(), Instant::now());
    let mut a = Logs::new(
        Store::open_at(&domain, Curl, std::env::var("LIVE_TEST_WINDOW").is_ok()).await?,
        Bound,
        "aaaa",
        CLOSE_AT,
    );
    let (requests, _, signatures) = cost(opening.0);
    said.push(format!(
        "session opened at {domain} (host account {}): {} requests, {} signatures, {} ms",
        a.store.host,
        requests.len(),
        signatures,
        opening.1.elapsed().as_millis()
    ));
    check(
        a.store.host == env("LIVE_HOST"),
        "the host is the one the registry names for the domain",
    )?;
    let mut seen_a = Memory::default();
    check(a.store.room().await?.takes(1000), "the host has room")?;

    // ---- the first append of a log: the open segment, the manifest, the root
    let (before, at) = (mark(), Instant::now());
    let one = a
        .append(vec![record(1, 300)], None, &mut seen_a, first_holds)
        .await?;
    let (requests, bytes, signatures) = cost(before);
    let ack: wire::RootAck = psio::from_pssz(&one.ack).map_err(|_| Error::new("no ack"))?;
    check(
        one.sequence == 1 && ack.root.sequence == 1 && !ack.host_signature.is_empty(),
        "the first append is root 1, counter-signed by the host",
    )?;
    said.push(format!(
        "first append (300 bytes): {} requests [{}], {bytes} bytes sent, {signatures} signatures, {} ms",
        requests.len(),
        requests.join(", "),
        at.elapsed().as_millis()
    ));

    // ---- ONE OPEN TAIL, from its second record to the one that seals it (16 KiB): what an append of 300 bytes
    // sends at the start, in the middle and just under the cap
    let mut n = 2usize;
    let mut tail: Vec<(u64, usize, u32, u128)> = Vec::new();
    let sealing;
    loop {
        let (before, at) = (mark(), Instant::now());
        let did = a
            .append(vec![record(n, 300)], None, &mut seen_a, first_holds)
            .await?;
        let (requests, bytes, signatures) = cost(before);
        n += 1;
        if did.closed {
            sealing = (bytes, requests.len(), signatures, at.elapsed().as_millis());
            break;
        }
        tail.push((bytes, requests.len(), signatures, at.elapsed().as_millis()));
        check(n < 200, "a tail is sealed at 16 KiB")?;
    }
    let appends = tail.len();
    let line = |what: &str, c: &(u64, usize, u32, u128)| {
        format!(
            "{what}: {} bytes sent, {} requests, {} signatures, {} ms",
            c.0, c.1, c.2, c.3
        )
    };
    said.push(format!(
        "one tail of 300-byte records took {} appends; all of them together sent {} bytes ({} an append on average), {:.2} signatures and {} ms an append",
        appends + 1,
        tail.iter().map(|c| c.0).sum::<u64>() + sealing.0,
        (tail.iter().map(|c| c.0).sum::<u64>() + sealing.0) / (appends as u64 + 1),
        (tail.iter().map(|c| c.2).sum::<u32>() + sealing.2) as f64 / (appends as f64 + 1.0),
        (tail.iter().map(|c| c.3).sum::<u128>() + sealing.3) / (appends as u128 + 1),
    ));
    said.push(line("  at the start of the tail", &tail[0]));
    said.push(line("  in the middle", &tail[appends / 2]));
    said.push(line("  just under the cap", &tail[appends - 1]));
    said.push(line(
        "  the append that seals the tail (no rewrite: the block it stored is the tail)",
        &sealing,
    ));
    let (before, at) = (mark(), Instant::now());
    a.append(vec![record(n, 300)], None, &mut seen_a, first_holds)
        .await?;
    n += 1;
    let (requests, bytes, signatures) = cost(before);
    said.push(line(
        "  the next append (a new tail)",
        &(bytes, requests.len(), signatures, at.elapsed().as_millis()),
    ));
    check(!a.merge_due(), "one tail is not a segment")?;

    // ---- fifteen more tails (records of 4,000 bytes, to get there sooner), then THE MERGE: sixteen tails made
    // one closed segment of 256 KiB by one rewrite, off the send path
    while !a.merge_due() {
        a.append(vec![record(n, 4_000)], None, &mut seen_a, first_holds)
            .await?;
        n += 1;
        check(n < 400, "sixteen tails are a segment's worth")?;
    }
    let (before, at) = (mark(), Instant::now());
    check(a.merge(&mut seen_a, first_holds).await?, "the merge")?;
    let (requests, bytes, signatures) = cost(before);
    said.push(format!(
        "THE MERGE of 16 tails into one closed segment: {bytes} bytes sent (the segment once), {} requests ({} of them reading the tails back), {signatures} signatures, {} ms; once for every 256 KiB of records",
        requests.len(),
        requests.iter().filter(|r| r.as_str() == "GET /block").count(),
        at.elapsed().as_millis()
    ));
    let (before, at) = (mark(), Instant::now());
    a.append(vec![record(n, 300)], None, &mut seen_a, first_holds)
        .await?;
    n += 1;
    let (requests, bytes, signatures) = cost(before);
    said.push(line(
        "an append of 300 bytes after the merge",
        &(bytes, requests.len(), signatures, at.elapsed().as_millis()),
    ));
    let written = n as u64 - 1;

    // ---- a second device of the account: its own session and log; it reads the first one's records
    device(1);
    let mut b = Logs::new(
        Store::open_at(&domain, Curl, std::env::var("LIVE_TEST_WINDOW").is_ok()).await?,
        Bound,
        "bbbb",
        CLOSE_AT,
    );
    let mut seen_b = Memory::default();
    b.refresh(&mut seen_b).await?;
    let at = Instant::now();
    let read = b.since("aaaa", 0).await?;
    let records: usize = read.iter().map(|(_, r)| r.len()).sum();
    check(
        records as u64 == written
            // (Newest segment first: the oldest record is the last segment's first.)
            && read.last().and_then(|(_, r)| r.first()) == Some(&record(1, 300)),
        "the second device reads every record the first appended, the same bytes",
    )?;
    said.push(format!(
        "a second device read the first one's {records} records in {} ms",
        at.elapsed().as_millis()
    ));
    // Both write at once: each append lands (a refused root move is merged and asked again).
    let (before, at) = (mark(), Instant::now());
    b.append(vec![record(900, 300)], None, &mut seen_b, first_holds)
        .await?;
    device(0);
    a.append(vec![record(901, 300)], None, &mut seen_a, first_holds)
        .await?;
    let (requests, _, signatures) = cost(before);
    said.push(format!(
        "both devices appended, the first over the second's root move: {} requests, {signatures} signatures, {} ms; refused root moves among them were merged and asked again",
        requests.len(),
        at.elapsed().as_millis()
    ));
    device(1);
    b.refresh(&mut seen_b).await?;
    check(
        b.since("aaaa", written)
            .await?
            .iter()
            .map(|(_, r)| r.len())
            .sum::<usize>()
            == 1,
        "the second device sees the first one's append made over its own",
    )?;

    // ---- THE LIVE SET AT A REAL NODE. What the host keeps live is what the root names, exactly: every block an
    // append or a merge superseded went with the update that superseded it, and no request was made for it.
    let named = |logs: &Logs<Curl, Bound>, top: &[u8]| {
        let mut all = xfiles_client::logs::named(&logs.manifest);
        all.push(top.to_vec());
        all.sort();
        all
    };
    let top = b.store.root().await?.root;
    let (kept, host_now) = b.store.kept().await?;
    let mut live: Vec<Vec<u8>> = kept
        .iter()
        .filter(|k| k.live)
        .map(|k| k.cid.clone())
        .collect();
    live.sort();
    check(
        live == named(&b, &top),
        "what the host keeps live is what the root names",
    )?;
    let waiting: Vec<&wire::BlockRef> = kept.iter().filter(|k| !k.live).collect();
    check(
        waiting
            .iter()
            .all(|k| k.free_at_ms > host_now && k.free_at_ms <= host_now + b.store.window_ms),
        "what is stored and not live (refused updates' blocks) has its time, within the host's window",
    )?;
    said.push(format!(
        "the host keeps {} blocks live, exactly the root's; {} more are stored and not adopted (refused updates), each with the time it is freed at",
        live.len(),
        waiting.len()
    ));

    // (b) A BLOCK STORED AND NEVER NAMED: listed with its time, by the host's clock.
    let stray = b
        .store
        .put(b"stored and not named: a writer that went away before its root update")
        .await?;
    let (kept, host_now) = b.store.kept().await?;
    let listed = kept.iter().find(|block| block.cid == stray);
    check(
        listed.is_some_and(|block| {
            !block.live
                && block.free_at_ms > host_now
                && block.free_at_ms <= host_now + b.store.window_ms
                && block.readers == 0
                && block.read == wire::read::LIST
        }),
        "the host lists the block, not live, with the time it frees it at",
    )?;
    // A DEVICE WHOSE PICTURE IS WRONG: this one takes the root before to name the stray block. Its update would
    // release what is not live: refused, nothing applied; it reads the host's list once and signs against that.
    b.manifest.extra_blocks.push(stray.clone());
    let before = mark();
    // (The append gives a new extra entry that names no block: the stray one is no longer named, to this device.)
    b.append(
        vec![record(9_001, 300)],
        Some((b"zz: an entry that names no block".to_vec(), Vec::new())),
        &mut seen_b,
        first_holds,
    )
    .await?;
    let (requests, _, signatures) = cost(before);
    check(
        requests
            .iter()
            .filter(|r| r.as_str() == "POST /root")
            .count()
            == 2
            && requests.iter().any(|r| r.as_str() == "GET /blocks"),
        &format!("refused, the list read, signed again: {requests:?}"),
    )?;
    let top = b.store.root().await?.root;
    let (kept, _) = b.store.kept().await?;
    let mut live: Vec<Vec<u8>> = kept
        .iter()
        .filter(|k| k.live)
        .map(|k| k.cid.clone())
        .collect();
    live.sort();
    check(
        live == named(&b, &top),
        "after the repair the live set is the root's",
    )?;
    said.push(format!(
        "a device with a wrong picture of the live set: its update refused (mismatch), the host's list read once, the update signed against it and taken: {} requests, {signatures} signatures",
        requests.len()
    ));
    if let Ok(window) = std::env::var("LIVE_TEST_WINDOW") {
        // ON A HOST SET UP FOR TESTS the window is seconds: wait it out. Nobody asks for the stray block to go;
        // the next request of any kind finds it gone, and the account's bytes without it.
        let window: u64 = window.parse().map_err(|_| Error::new("LIVE_TEST_WINDOW"))?;
        let used = b.store.room().await?.used;
        let stray = b.store.put(b"stored, never named, and left").await?;
        check(
            b.store.room().await?.used > used,
            "it is counted while it is kept",
        )?;
        std::thread::sleep(std::time::Duration::from_millis(window + 500));
        let (kept, _) = b.store.kept().await?;
        let mut live: Vec<Vec<u8>> = kept.iter().map(|k| k.cid.clone()).collect();
        live.sort();
        check(
            !kept.iter().any(|k| k.cid == stray) && b.store.get(&stray).await.is_err(),
            "after its time the host freed it itself",
        )?;
        check(
            kept.iter().all(|k| k.live) && live == named(&b, &top),
            "and everything else that was stored and not adopted: the host keeps what the root names",
        )?;
        check(
            b.store.room().await?.used <= used,
            "its bytes are the account's no more",
        )?;
        // A ranged read of a live block, after windows have passed over it.
        let (part, size) = b.store.get_range(&top, 1, 16).await?;
        check(
            part.len() == 16 && size > 16,
            "a live block is there, read in part",
        )?;
        said.push(format!(
            "(b) with a window of {window} ms: a block stored and never adopted was freed by the host with nobody asking; the host keeps {} blocks, all live, exactly the root's",
            kept.len()
        ));
    }
    if std::env::var("LIVE_SLOW_READ").is_ok() {
        said.push(removed_while_sending(&mut b.store, &domain).await?);
    }
    let room = b.store.room().await?;
    said.push(format!(
        "the host now keeps {} bytes for the account in this app",
        room.used
    ));
    Ok(said.join("\n"))
}

mod t {
    psibase_client_plugin::interface! {
        pub trait Api = "live.walk" {
            fn walk() -> String;
            fn shared(reader: String) -> Vec<Vec<u8>>;
            fn session() -> bool;
        }
    }
}
struct Plugin;
impl t::ApiHandler for Plugin {
    async fn walk(&self) -> Result<String> {
        walk().await
    }
    /// The signed-in account keeps four blocks live, each shared as it is adopted: with anybody, with anybody
    /// signed in, with `reader` alone, with nobody. Their ids, in that order.
    async fn shared(&self, reader: String) -> Result<Vec<Vec<u8>>> {
        let mut store = Store::open(&env("LIVE_DOMAIN"), Curl).await?;
        let mut ids = Vec::new();
        for n in 0..4u32 {
            ids.push(store.put(&level_block(n)).await?);
        }
        let top = store.put(b"the root's own block").await?;
        let mut adopt = ids.clone();
        adopt.push(top.clone());
        let share = |read: u8, readers: Vec<String>, cid: &Vec<u8>| wire::Share {
            read,
            readers,
            cids: vec![cid.clone()],
        };
        let moved = store
            .move_root(
                &top,
                0,
                4,
                &adopt,
                &[],
                &[
                    share(wire::read::PUBLIC, vec![], &ids[0]),
                    share(wire::read::SIGNED_IN, vec![], &ids[1]),
                    share(wire::read::LIST, vec![reader], &ids[2]),
                ],
            )
            .await?;
        check(
            matches!(moved, xfiles_client::store::Moved::Taken(_)),
            "the four blocks are adopted, each with its level",
        )?;
        Ok(ids)
    }
    /// The signed-in account opens a session (its token is the test's from then on: `TOKEN`).
    async fn session(&self) -> Result<bool> {
        // (One question with the session, so that the way out has seen its token.)
        let store = Store::open(&env("LIVE_DOMAIN"), Curl).await?;
        store.room().await.map(|_| true)
    }
}

/// The blocks of the levels walk: 300,000 bytes each, told apart by `n`.
fn level_block(n: u32) -> Vec<u8> {
    (0..300_000u32)
        .map(|i| ((i ^ (n * 7919)).wrapping_mul(2654435761) >> 24) as u8)
        .collect()
}
psibase_client_plugin::export! {
    interfaces: [t::api::Tag],
    tables: [xfiles_client::RootSeen],
    dispatch: |m: psibase_client_plugin::Incoming| async move { t::api_dispatch(&Plugin, &m.method, &m.body).await },
}
use __dispatcher as plugin;

/// Plays the supervisor until the plugin answers `request`: the registry's row and the account's key roots as
/// the chain has them (the runner read them), and the vault from the seed.
fn serve(request: u64) -> Envelope {
    let (chain, account, app) = (bytes32("LIVE_CHAIN"), who(), app());
    let (number, app_number) = (number_of(&account).unwrap(), number_of(&app).unwrap());
    let seed = bytes32("LIVE_SEED");
    let root = |kind| keys::root_private(&seed, &chain, number, kind).unwrap();
    let (enc, sig) = (root(KIND_ENC), root(KIND_SIG));
    let scope = keys::Scope {
        chain_id: chain,
        account: number,
        app: app_number,
    };
    for _ in 0..10_000_000 {
        broker::set_now(now_ms());
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                return envelope;
            }
            if envelope.in_reply_to.is_some() || envelope.request == 0 {
                continue;
            }
            let body = match (envelope.to.as_str(), envelope.method.as_str()) {
                ("hosts", "host") => psio::to_pssz(&Some(Row {
                    account: env("LIVE_HOST"),
                    domains: vec![env("LIVE_DOMAIN")],
                    key: wire::from_hex(&env("LIVE_HOST_KEY").to_lowercase()).unwrap(),
                    ..Row::default()
                })),
                ("key-roots", "roots_of") => psio::to_pssz(&vec![Entry {
                    account: account.clone(),
                    state: roots_state::ROOTS,
                    version: 1,
                    suite: keys::SUITE,
                    enc_root: enc.public().unwrap().encode().to_vec(),
                    sig_root: sig.public().unwrap().encode().to_vec(),
                }]),
                (HOST, "app_sign") => {
                    let a: args::app_sign = psio::from_pssz(&envelope.body).unwrap();
                    let secret = keys::app_private(&sig, app_number).unwrap();
                    COUNT.with(|c| c.borrow_mut().2 += a.items.len() as u32);
                    psio::to_pssz(
                        &a.items
                            .iter()
                            .map(|item| {
                                keys::sign_for(
                                    &secret,
                                    &scope,
                                    &item.context,
                                    item.digest.as_slice().try_into().unwrap(),
                                )
                                .unwrap()
                                .to_vec()
                            })
                            .collect::<Vec<Vec<u8>>>(),
                    )
                }
                (HOST, "app_decap") => {
                    let a: args::app_decap = psio::from_pssz(&envelope.body).unwrap();
                    let secret = keys::app_private(&enc, app_number).unwrap();
                    psio::to_pssz(
                        &a.items
                            .iter()
                            .map(|item| {
                                keys::decapsulate(
                                    &secret,
                                    &scope,
                                    &item.context,
                                    item.eph.as_slice().try_into().unwrap(),
                                )
                                .unwrap()
                                .to_vec()
                            })
                            .collect::<Vec<Vec<u8>>>(),
                    )
                }
                // A refusal of the store (a name, a key, a row or a group
                // over its most) is the call's error, in the store's words.
                (HOST, "table_get") => {
                    let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                    let device = DEVICE.with(|d| *d.borrow());
                    match TABLES.with(|t| t.borrow()[device].get(&a.table, &a.key)) {
                        Ok(row) => psio::to_pssz(&row),
                        Err(refusal) => {
                            let why = psio::to_pssz(&refusal.to_string());
                            broker::reply(plugin, envelope.request, ERROR, why);
                            continue;
                        }
                    }
                }
                (HOST, "table_apply") => {
                    let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                    let device = DEVICE.with(|d| *d.borrow());
                    match TABLES.with(|t| t.borrow_mut()[device].apply(&a.writes)) {
                        Ok(applied) => psio::to_pssz(&applied),
                        Err(refusal) => {
                            let why = psio::to_pssz(&refusal.to_string());
                            broker::reply(plugin, envelope.request, ERROR, why);
                            continue;
                        }
                    }
                }
                (HOST, "subscribe") => continue,
                (to, method) => panic!("the plugin asked {to} for {method}"),
            };
            broker::reply(plugin, envelope.request, OK, body);
        }
    }
    panic!("the plugin never answered");
}

#[test]
fn the_rust_store_and_the_logs_at_a_real_node() {
    if std::env::var("XFILES_LIVE").is_err() {
        println!("skipped: XFILES_LIVE is not set (this test needs a running node)");
        return;
    }
    let app = app();
    broker::reset();
    broker::set_now(now_ms());
    broker::login(plugin, &env("LIVE_ACCOUNT"), &app, &env("LIVE_CHAIN"));
    // NO PAGE ASKS: the call comes from the plugin's own app, not from a view.
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request: 7,
            from: app.clone(),
            origin: Some(app),
            method: "walk".to_string(),
            body: psio::to_pssz(&()),
            ..Envelope::default()
        },
        plugin,
    );
    let reply = serve(7);
    assert_ne!(
        reply.method,
        ERROR,
        "{}",
        String::from_utf8_lossy(&reply.body)
    );
    println!("{}", psio::from_pssz::<String>(&reply.body).unwrap());
}

// ---------------------------------------------------------------------------------------------------------
// READ LEVELS, AND WHAT IS LEFT: BALANCE, GRACE, DEPOSITS AND THE CAP (`XFILES_LEVELS`, over the node's socket).
// Every claim is one a wrong host would fail: each read is asked by the one who may and by one who may not, and
// each bound is tried one unit under and at it. The host's prices are set by the runner so that what is owed is
// EXACTLY the bytes moved (transfer one unit a byte, storage nothing): the figures asserted are computed here.
// ---------------------------------------------------------------------------------------------------------

/// One request at the node's socket, as a reader with no plugin makes it: (status, headers in small letters, body).
fn raw(
    method: &str,
    host: &str,
    path: &str,
    token: &[u8],
    more: &[&str],
    body: Option<&str>,
) -> (u16, String, Vec<u8>) {
    let mut curl = Command::new("curl");
    curl.args([
        "-sS",
        "-m",
        "30",
        "-i",
        "-X",
        method,
        "--unix-socket",
        &env("LIVE_SOCKET"),
    ]);
    if !token.is_empty() {
        curl.args(["-H", &format!("Authorization: Bearer {}", wire::hex(token))]);
    }
    for header in more {
        curl.args(["-H", header]);
    }
    if let Some(body) = body {
        curl.args(["-H", "Content-Type: application/json", "-d", body]);
    }
    let out = curl
        .arg(format!("http://{host}{path}"))
        .output()
        .expect("curl");
    let at = out
        .stdout
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or_else(|| {
            panic!(
                "no answer to {method} {path}: {}",
                String::from_utf8_lossy(&out.stderr)
            )
        });
    let head = String::from_utf8_lossy(&out.stdout[..at]).to_lowercase();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    (status, head, out.stdout[at + 4..].to_vec())
}
fn header(head: &str, name: &str) -> String {
    head.lines()
        .find_map(|line| line.strip_prefix(&format!("{name}:")))
        .map(|v| v.trim().to_string())
        .unwrap_or_default()
}
/// An action pushed to the chain through the node's socket (the scratch chain's accounts sign with no key).
fn push(sender: &str, service: &str, method: &str, data: &str) -> (bool, String) {
    let mut child = Command::new(env("LIVE_PSIBASE"))
        .args([
            "push",
            "-a",
            &env("LIVE_API"),
            "--proxy",
            &format!("unix:{}", env("LIVE_SOCKET")),
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("psibase");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            format!("[{{\"sender\":\"{sender}\",\"service\":\"{service}\",\"method\":\"{method}\",\"data\":{data}}}]")
                .as_bytes(),
        )
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // (The node reads the chain at its head: the next block.)
    std::thread::sleep(std::time::Duration::from_millis(1500));
    (out.status.success(), said)
}
/// The plugin, called as `account`'s own app code.
fn as_account<A: psio::pssz::PsszPack<psio::pssz::Pssz>>(
    account: &str,
    request: u64,
    method: &str,
    args: &A,
) -> Vec<u8> {
    WHO.with(|w| *w.borrow_mut() = Some(account.to_string()));
    let app = app();
    broker::login(plugin, account, &app, &env("LIVE_CHAIN"));
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: app.clone(),
            origin: Some(app),
            method: method.to_string(),
            body: psio::to_pssz(args),
            ..Envelope::default()
        },
        plugin,
    );
    let reply = serve(request);
    assert_ne!(
        reply.method,
        ERROR,
        "{method} as {account}: {}",
        String::from_utf8_lossy(&reply.body)
    );
    reply.body
}

#[test]
fn read_levels_and_what_is_left_at_a_real_node() {
    if std::env::var("XFILES_LEVELS").is_err() {
        println!(
            "skipped: XFILES_LEVELS is not set (this test needs a running node and three accounts)"
        );
        return;
    }
    use wire::state::OVER_ALLOWANCE;
    let (domain, host) = (env("LIVE_DOMAIN"), env("LIVE_HOST"));
    let (owner, reader, stranger) = (
        env("LIVE_ACCOUNT"),
        env("LIVE_READER"),
        env("LIVE_STRANGER"),
    );
    let at = format!("{}.{domain}", wire::SERVICE);
    broker::reset();
    broker::set_now(now_ms());
    let token_of = |account: &str, request: u64| -> Vec<u8> {
        let opened: bool = psio::from_pssz(&as_account(account, request, "session", &())).unwrap();
        assert!(opened);
        TOKEN.with(|t| t.borrow().clone())
    };
    let stats = |token: &[u8]| -> wire::Stats {
        let (status, _, body) = raw("GET", &at, "/v1/stats", token, &[], None);
        assert_eq!(status, 200);
        psio::from_pssz(&body).unwrap()
    };

    // WHAT AN ACCOUNT MAY RUN UP is the host's `credit_limit` on chain until the node's owner says another
    // figure for it. For this walk the owner of the files is carried (it stores 1.2 MB at a unit a byte), and
    // the two readers may run up ten million units.
    let set = |body: String| {
        let (status, _, said) = raw("POST", &at, "/grace", &[], &[], Some(&body));
        assert_eq!(
            status,
            200,
            "the node's owner's door: {}",
            String::from_utf8_lossy(&said)
        );
    };
    let stranger_token = token_of(&stranger, 9);
    assert_eq!(
        stats(&stranger_token).grace,
        env("LIVE_CREDIT").parse::<u64>().unwrap(),
        "with no figure of its own an account has the host's listed credit limit"
    );
    const RUN_UP: u64 = 10_000_000;
    set(format!("{{\"account\":\"{owner}\",\"unlimited\":true}}"));
    for account in [&reader, &stranger] {
        set(format!("{{\"account\":\"{account}\",\"grace\":{RUN_UP}}}"));
    }
    // ---- THE OWNER keeps four blocks, each with its level from the order that adopted it.
    let ids: Vec<Vec<u8>> =
        psio::from_pssz(&as_account(&owner, 11, "shared", &(reader.clone(),))).unwrap();
    let owner_token = TOKEN.with(|t| t.borrow().clone());
    let (public, signed_in, listed, alone) = (0usize, 1usize, 2usize, 3usize);
    let size = level_block(0).len() as u64;
    let path = |n: usize| format!("/v1/read/{owner}/{}/{}", app(), wire::cid_text(&ids[n]));
    let read = |n: usize, token: &[u8]| raw("GET", &at, &path(n), token, &[], None);
    let owner_before = stats(&owner_token);
    let reader_token = token_of(&reader, 12);
    let (reader_before, stranger_before) = (stats(&reader_token), stats(&stranger_token));

    // WITH NO SESSION: the public block, whole and by a range; nothing else, whatever its level.
    let (status, _, body) = read(public, &[]);
    assert_eq!(
        (status, body == level_block(0)),
        (200, true),
        "anyone reads a public block"
    );
    let (status, head, body) = raw(
        "GET",
        &at,
        &path(public),
        &[],
        &["Range: bytes=1000-1099"],
        None,
    );
    assert_eq!(
        (
            status,
            body.as_slice(),
            header(&head, "content-range").as_str()
        ),
        (
            206,
            &level_block(0)[1000..1100],
            format!("bytes 1000-1099/{size}").as_str()
        ),
        "and a part of it"
    );
    for n in [signed_in, listed, alone] {
        assert_eq!(
            read(n, &[]).0,
            401,
            "block {n} is not for one who has not signed in"
        );
    }
    // SIGNED IN, ON THE LIST: the signed-in block and the listed one; not the owner's own.
    for (n, want) in [(signed_in, 200), (listed, 200), (alone, 404)] {
        let (status, _, body) = read(n, &reader_token);
        assert_eq!(status, want, "the listed reader, block {n}");
        assert!(status != 200 || body == level_block(n as u32));
    }
    // SIGNED IN, NOT ON THE LIST: the signed-in block only. The listed block answers as one that is not there.
    for (n, want) in [(signed_in, 200), (listed, 404), (alone, 404)] {
        assert_eq!(
            read(n, &stranger_token).0,
            want,
            "an account not listed, block {n}"
        );
    }
    // SIGNED IN, THE PUBLIC BLOCK: sent as to anyone, and it is this reader's own read (charged below).
    let (status, _, body) = read(public, &stranger_token);
    assert_eq!((status, body == level_block(0)), (200, true));
    // WHO IS CHARGED. Whoever is signed in: the reader, at every level, the public block too. A public read
    // with no session: the owner (`public_out`), by the bytes sent.
    let (owner_now, reader_now, stranger_now) = (
        stats(&owner_token),
        stats(&reader_token),
        stats(&stranger_token),
    );
    assert_eq!(
        (
            owner_now.public_out - owner_before.public_out,
            owner_now.bytes_out - owner_before.bytes_out
        ),
        (size + 100, 0),
        "the owner pays for the public reads with no session (the block, and 100 bytes of it), and for no read by an account that is signed in, the public block's included"
    );
    assert_eq!(
        (
            reader_now.bytes_out - reader_before.bytes_out,
            reader_now.public_out,
            stranger_now.bytes_out - stranger_before.bytes_out,
            stranger_now.public_out
        ),
        (2 * size, 0, 2 * size, 0),
        "each reader pays for what it was sent (the other one the public block too), and for nothing it was refused"
    );
    println!(
        "READ LEVELS: with no session the public block (whole, and bytes 1000-1099 of it) and nothing else (401 x3); the listed reader the signed-in and the listed block, not the owner's own (404); an account not listed the signed-in block only (404 x2), and the public block as its own read. Charged: the owner {} bytes (the public reads with no session), the listed reader {}, the other {} (the public block among them).",
        size + 100,
        2 * size,
        2 * size
    );

    // ---- WHAT IS LEFT. The reader has used exactly what it was sent (its sessions and questions move no bytes);
    // the host lets an account run up `credit_limit`, and the node's owner sets another figure for one account.
    assert_eq!(
        (reader_now.owed, reader_now.balance, reader_now.grace),
        (2 * size, Some(0), RUN_UP)
    );
    let owed = reader_now.owed;
    let grace = |figure: u64| set(format!("{{\"account\":\"{reader}\",\"grace\":{figure}}}"));
    // ONE UNIT UNDER WHAT IS OWED: refused, with the figures; nothing is sent and nothing is charged for it.
    grace(owed - 1);
    let (status, head, body) = read(signed_in, &reader_token);
    assert_eq!(
        (
            status,
            header(&head, "x-files-state"),
            header(&head, "x-files-owed"),
            header(&head, "x-files-grace"),
            header(&head, "x-files-balance")
        ),
        (
            429,
            OVER_ALLOWANCE.to_string(),
            owed.to_string(),
            (owed - 1).to_string(),
            "0".to_string()
        )
    );
    assert!(body.len() < 1000, "no block is sent with the refusal");
    assert_eq!(
        stats(&reader_token).owed,
        owed,
        "a refused read costs nothing"
    );
    // THE PUBLIC BLOCK IS THIS READER'S OWN READ TOO: refused the same, and NOT charged to the owner instead
    // (or a reader would move its bill to the owner by overdrawing). With no session it is the owner's, and sent.
    let owners = stats(&owner_token).public_out;
    let (status, head, _) = read(public, &reader_token);
    assert_eq!(
        (status, header(&head, "x-files-state")),
        (429, OVER_ALLOWANCE.to_string())
    );
    assert_eq!(
        (stats(&reader_token).owed, stats(&owner_token).public_out),
        (owed, owners),
        "refused: neither the reader nor the owner is charged"
    );
    assert_eq!(read(public, &[]).0, 200);
    assert_eq!(stats(&owner_token).public_out, owners + size);
    // AT WHAT IS OWED: allowed (the bound is "owes MORE than"); and that read is owed from then on.
    grace(owed);
    assert_eq!(read(signed_in, &reader_token).0, 200);
    let owed = owed + size;
    assert_eq!(stats(&reader_token).owed, owed);
    assert_eq!(
        read(signed_in, &reader_token).0,
        429,
        "and now it owes more than it may"
    );

    // ---- A DEPOSIT, AND THE CAP. Nothing the account pays in counts until it set this host a cap: the chain
    // lets the host draw none of it before.
    grace(0);
    let number = number_of(&host).unwrap();
    let deposit = |amount: u64| {
        let (ok, said) = push(&reader, "tokens", "transfer", &format!(
            "{{\"token_id\":1,\"from\":{{\"trustee\":\"{reader}\",\"beneficiary\":\"{reader}\",\"kind\":0,\"tag\":\"0\"}},\"to\":{{\"trustee\":\"hosts\",\"beneficiary\":\"{reader}\",\"kind\":16,\"tag\":\"{number}\"}},\"amount\":{{\"value\":{amount}}},\"memo\":\"\",\"data\":\"\",\"flags\":0,\"terms\":0}}"
        ));
        assert!(ok, "the account's own transfer to its deposit: {said}");
    };
    deposit(owed - 1);
    assert_eq!(
        stats(&reader_token).balance,
        Some(0),
        "paid in, and no cap: not counted"
    );
    assert_eq!(read(signed_in, &reader_token).0, 429);
    let cap = 100_000u64;
    let (ok, said) = push(
        &reader,
        "hosts",
        "setCap",
        &format!("{{\"host\":\"{host}\",\"cap\":{cap}}}"),
    );
    assert!(ok, "{said}");
    // ONE UNIT SHORT of what is owed: counted, and still refused. One unit more: allowed.
    assert_eq!(stats(&reader_token).balance, Some(owed - 1));
    assert_eq!(
        read(signed_in, &reader_token).0,
        429,
        "the deposit is one unit short"
    );
    deposit(1);
    assert_eq!(stats(&reader_token).balance, Some(owed));
    assert_eq!(
        read(signed_in, &reader_token).0,
        200,
        "the deposit covers what is owed"
    );
    let (owed, balance) = (owed + size, owed);
    assert_eq!(stats(&reader_token).owed, owed);

    // ---- THE HOST DRAWS, within the cap of the month and within what is there.
    let period: u32 = env("LIVE_PERIOD").parse().unwrap();
    let claim = |amount: u64| {
        push(&host, "hosts", "claim", &format!(
            "{{\"account\":\"{reader}\",\"app\":\"{}\",\"period\":{period},\"amount\":{amount},\"statement\":\"{}\"}}",
            app(),
            "00".repeat(32)
        ))
    };
    let (ok, said) = claim(cap + 1);
    assert!(
        !ok && said.contains("over the account's cap"),
        "one unit over the cap: {said}"
    );
    assert_eq!(
        stats(&reader_token).balance,
        Some(balance),
        "and nothing was drawn"
    );
    let (ok, said) = claim(cap);
    assert!(ok, "the cap itself: {said}");
    let (ok, said) = claim(1);
    assert!(
        !ok && said.contains("over the account's cap"),
        "the cap is of the month, not of a claim: {said}"
    );
    // What was drawn is owed no more and is in the deposit no more: what is left is as it was.
    let now = stats(&reader_token);
    assert_eq!((now.owed, now.balance), (owed - cap, Some(balance - cap)));
    // OVER WHAT IS THERE: the account raises the cap above its deposit; the ledger refuses a draw of one unit
    // more than the deposit holds, and gives exactly what it holds.
    let (ok, said) = push(
        &reader,
        "hosts",
        "setCap",
        &format!("{{\"host\":\"{host}\",\"cap\":{}}}", 10 * balance),
    );
    assert!(ok, "{said}");
    let there = balance - cap;
    let (ok, said) = claim(there + 1);
    assert!(!ok, "one unit more than the deposit holds: {said}");
    assert_eq!(stats(&reader_token).balance, Some(there));
    let (ok, said) = claim(there);
    assert!(ok, "all that is there: {said}");
    let now = stats(&reader_token);
    assert_eq!((now.owed, now.balance), (owed - cap - there, Some(0)));
    assert_eq!(
        read(signed_in, &reader_token).0,
        429,
        "it owes the last read, and nothing is left to cover it"
    );

    // ---- NOTICE. From the moment the account gives notice, what is under it is money that leaves: the host
    // counts none of it. Cancelled: counted again. (That it is refused before its time is the registry's own
    // test: a host of a scratch chain is in its first week, when no notice is in force and none can be put in
    // force, so here a `takeBack` would be taken at once.)
    deposit(size);
    assert_eq!(
        read(signed_in, &reader_token).0,
        200,
        "paid in again: read again"
    );
    let owed_now = stats(&reader_token).owed;
    assert_eq!(owed_now, 2 * size);
    deposit(2 * size);
    assert_eq!(stats(&reader_token).balance, Some(3 * size));
    let (ok, said) = push(
        &reader,
        "hosts",
        "giveNotice",
        &format!("{{\"host\":\"{host}\"}}"),
    );
    assert!(ok, "{said}");
    assert_eq!(
        stats(&reader_token).balance,
        Some(0),
        "under notice: not relied on"
    );
    assert_eq!(read(signed_in, &reader_token).0, 429);
    let (ok, said) = push(
        &reader,
        "hosts",
        "cancelNotice",
        &format!("{{\"host\":\"{host}\"}}"),
    );
    assert!(ok, "{said}");
    assert_eq!(stats(&reader_token).balance, Some(3 * size));
    assert_eq!(read(signed_in, &reader_token).0, 200);
    println!(
        "WHAT IS LEFT: a read refused one unit under what is owed (429 over-allowance with the figures, nothing charged) and allowed at it; a deposit not counted before the cap, refused one unit short and allowed at what is owed; a claim one unit over the month's cap refused, the cap drawn, one unit more refused; a claim one unit over what the deposit holds refused, all of it drawn; under notice nothing counted, taking back before its time refused, cancelled and counted again."
    );
}
