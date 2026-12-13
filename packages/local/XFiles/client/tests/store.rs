//! THE RUST STORE AND THE LOGS against a played host that keeps the real
//! rules (the node's signed challenge, the session and each root checked
//! with `xfiles_wire` as x-files checks them, compare-and-swap on the
//! root): two devices of one account writing at once, a segment closing,
//! reading newest first and by range, the host's counter-signature for an
//! append, a host that goes back, a host that is full; and what an append
//! costs, counted. It all runs inside a plugin of an app called `chat`
//! with no page asking.

use hosts_client_api::Host as Row;
use key_roots_client_api::keys::{self, KIND_ENC, KIND_SIG};
use key_roots_client_api::{number_of, state as roots_state, Entry};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{Error, Result};
use std::cell::RefCell;
use std::collections::BTreeMap;
use xfiles_client::logs::{self, Memory};
use xfiles_client::store::{kind, word, Logs, Seal, Store, Transport};
use xfiles_wire as wire;

const CHAIN_HEX: &str = "0707070707070707070707070707070707070707070707070707070707070707";
const CHAIN: [u8; 32] = [7; 32];
const DOMAIN: &str = "psinet.example";
const NOW: u64 = 1_800_000_000_000;
const HOST_SECRET: [u8; 32] = [0xA1; 32];

fn secrets() -> (keys::Xprv, keys::Xprv) {
    let number = number_of("alice").unwrap();
    (keys::root_private(&[1; 32], &CHAIN, number, KIND_ENC).unwrap(), keys::root_private(&[1; 32], &CHAIN, number, KIND_SIG).unwrap())
}
fn scope() -> keys::Scope {
    keys::Scope { chain_id: CHAIN, account: number_of("alice").unwrap(), app: number_of("chat").unwrap() }
}
fn sig_key() -> [u8; 33] {
    keys::app_public(&secrets().1.public().unwrap(), number_of("chat").unwrap()).unwrap()
}

/// The node at the domain.
#[derive(Default)]
struct Node {
    blocks: BTreeMap<String, Vec<u8>>,
    root: Option<wire::RootAck>,
    quota: u64,
    requests: Vec<String>,
    sent: u64,
    /// Answers `GET /root` with this instead (a host that goes back).
    old: Option<wire::RootAck>,
}

thread_local! {
    static NODE: RefCell<Node> = RefCell::new(Node { quota: 8 << 20, ..Node::default() });
    static SIGNED: RefCell<u32> = const { RefCell::new(0) };
}

fn says(status: u16, body: Vec<u8>) -> wire::EnvelopedAnswer {
    wire::EnvelopedAnswer { status, body, ..Default::default() }
}

struct Wire;
impl Transport for Wire {
    async fn send(&self, _domain: &str, asked: wire::Enveloped) -> Result<wire::EnvelopedAnswer> {
        // (The envelope itself, as it would cross: packed and unpacked.)
        let asked: wire::Enveloped = psio::from_pssz(&psio::to_pssz(&asked)).unwrap();
        Ok(NODE.with(|node| {
            let mut node = node.borrow_mut();
            node.requests.push(format!("{} {}", asked.method, asked.path.split('/').take(2).collect::<Vec<_>>().join("/")));
            node.sent += asked.body.len() as u64;
            let used = |node: &Node| node.blocks.values().map(|b| b.len() as u64).sum::<u64>();
            match (asked.method.as_str(), asked.path.as_str()) {
                ("POST", "/challenge") => {
                    let c: wire::Challenge = psio::from_pssz(&asked.body).unwrap();
                    let signed = wire::ChallengeSigned { account: "hosta".into(), domain: c.domain, time_ms: NOW, nonce: c.nonce, host_nonce: vec![9; 16] };
                    let signature = wire::host_sign(&HOST_SECRET, &wire::challenge_digest(&signed)).unwrap();
                    says(200, psio::to_pssz(&wire::ChallengeAnswer { signed, signature }))
                }
                ("POST", "/session") => {
                    let request: wire::SessionRequest = psio::from_pssz(&asked.body).unwrap();
                    match wire::check_session(&request, "hosta", DOMAIN, &CHAIN, &sig_key(), NOW) {
                        Ok(()) => says(200, psio::to_pssz(&wire::SessionAnswer { token: vec![5; 32], expires_ms: request.session.expires_ms, block: 1, roots_version: 1 })),
                        Err(why) => says(403, why.into()),
                    }
                }
                _ if asked.token != vec![5u8; 32] => says(401, b"open a session first".to_vec()),
                ("GET", "/stats") => says(200, psio::to_pssz(&wire::Stats { bytes: used(&node), quota: node.quota, grace: Some(100), owed: Some(0), ..Default::default() })),
                ("GET", "/root") => match node.old.as_ref().or(node.root.as_ref()) {
                    Some(ack) => says(200, psio::to_pssz(ack)),
                    None => says(404, Vec::new()),
                },
                ("POST", "/root") => {
                    let update: wire::RootUpdate = psio::from_pssz(&asked.body).unwrap();
                    if !node.blocks.contains_key(&wire::cid_text(&update.root.root)) {
                        return says(409, b"store the root's block first".to_vec());
                    }
                    match wire::check_root(&update, node.root.as_ref().map(|a| &a.root), "hosta", DOMAIN, "alice", "chat", &CHAIN, &sig_key()) {
                        Err(why) => says(409, why.into()),
                        Ok(()) => {
                            let host_bytes = used(&node);
                            let host_signature = wire::host_sign(&HOST_SECRET, &wire::ack_digest(&update.root, &update.signature, NOW + 5, host_bytes)).unwrap();
                            let ack = wire::RootAck { root: update.root, signature: update.signature, host_time_ms: NOW + 5, host_bytes, host_signature };
                            node.root = Some(ack.clone());
                            says(200, psio::to_pssz(&ack))
                        }
                    }
                }
                ("POST", path) if path.starts_with("/block/") => {
                    let id = &path["/block/".len()..];
                    if wire::cid_text(&wire::cid_bytes(0x55, &wire::sha256(&asked.body))) != id {
                        return says(400, b"the bytes do not match the content id".to_vec());
                    }
                    if used(&node) + asked.body.len() as u64 > node.quota {
                        return says(507, b"this would be more than this host keeps for one account".to_vec());
                    }
                    let new = node.blocks.insert(id.to_string(), asked.body).is_none();
                    says(if new { 201 } else { 200 }, Vec::new())
                }
                ("GET", path) if path.starts_with("/block/") => match node.blocks.get(&path["/block/".len()..]) {
                    None => says(404, Vec::new()),
                    Some(block) if asked.range.is_empty() => says(200, block.clone()),
                    Some(block) => {
                        let (first, last) = asked.range["bytes=".len()..].split_once('-').map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())).unwrap();
                        wire::EnvelopedAnswer { status: 206, size: Some(block.len() as u64), body: block[first..=last.min(block.len() - 1)].to_vec(), ..Default::default() }
                    }
                },
                ("POST", path) if path.starts_with("/delete/") => says(if node.blocks.remove(&path["/delete/".len()..]).is_some() { 200 } else { 404 }, Vec::new()),
                _ => says(404, Vec::new()),
            }
        }))
    }
}

/// The app's seal, played: the place is bound into the block, and a block
/// opened at another place is refused. (Chat's is AES-GCM under its own key.)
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
fn cost(since: (usize, u64, u32)) -> (Vec<String>, u64, u32) {
    NODE.with(|n| (n.borrow().requests[since.0..].to_vec(), n.borrow().sent - since.1, SIGNED.with(|s| *s.borrow()) - since.2))
}
fn mark() -> (usize, u64, u32) {
    NODE.with(|n| (n.borrow().requests.len(), n.borrow().sent, SIGNED.with(|s| *s.borrow())))
}

/// The whole walk, inside the plugin.
async fn walk() -> Result<String> {
    let first_holds = |mine: &[u8], theirs: &[u8]| mine > theirs;
    // ---- two devices of one account, each with its own session, log and memory
    let mut a = Logs::new(Store::open(DOMAIN, Wire).await?, Bound, "aaaa", 2000);
    let mut b = Logs::new(Store::open(DOMAIN, Wire).await?, Bound, "bbbb", 2000);
    let (mut seen_a, mut seen_b) = (Memory::default(), Memory::default());
    check(a.store.host == "hosta", "the host is verified against the registry")?;
    check(a.store.room().await?.takes(1000), "room is asked before a write")?;

    // ---- an append: the open segment, the manifest, the root; the host's counter-signature comes back
    let before = mark();
    let one = a.append(vec![record(1, 300)], None, &mut seen_a, first_holds).await?;
    let (requests, bytes, signatures) = cost(before);
    let ack: wire::RootAck = psio::from_pssz(&one.ack).map_err(|_| Error::new("no ack"))?;
    check(one.sequence == 1 && one.records == 1 && ack.root.sequence == 1 && !ack.host_signature.is_empty(), "the append is in a root the host signed")?;
    let first = format!("first append of 300 bytes: {requests:?}, {bytes} bytes sent, {signatures} signature(s)");
    let before = mark();
    a.append(vec![record(2, 300)], None, &mut seen_a, first_holds).await?;
    let (requests, bytes, signatures) = cost(before);
    let steady = format!("a later append of 300 bytes (open segment of 2 records): {requests:?}, {bytes} bytes sent, {signatures} signature(s)");
    check(NODE.with(|n| n.borrow().blocks.len()) == 2, "the open segment's earlier copy and the earlier top block are deleted")?;

    // ---- TWO WRITERS AT ONCE: b read the root before a wrote again; b's move is refused, united and taken
    b.refresh(&mut seen_b).await?;
    a.append(vec![record(3, 300)], None, &mut seen_a, first_holds).await?;
    let before = mark();
    let theirs = b.append(vec![record(100, 50), record(101, 50)], Some((b"snapshot-2".to_vec(), Vec::new())), &mut seen_b, first_holds).await?;
    let (requests, _, signatures) = cost(before);
    check(requests.iter().filter(|r| *r == "POST /root").count() == 2 && signatures == 2, "one refused move, one taken")?;
    check(theirs.sequence == 4, "b's root follows a's")?;
    check(b.manifest.logs.iter().map(|l| (l.device.as_str(), l.records())).collect::<Vec<_>>() == [("aaaa", 3), ("bbbb", 2)], "the union has both logs, nothing of either lost")?;
    // a writes on with an older picture and an extra entry that does not hold against b's: united again
    let third = a.append(vec![record(4, 300)], Some((b"snapshot-1".to_vec(), Vec::new())), &mut seen_a, first_holds).await?;
    check(third.records == 4 && a.manifest.extra == b"snapshot-2" && a.manifest.logs.len() == 2, "a's append keeps b's log, and of two extra entries the app's rule chose")?;

    // ---- A SEGMENT CLOSES at the app's size and never changes; the next append opens a new one
    let closing = a.append(vec![record(5, 900)], None, &mut seen_a, first_holds).await?;
    check(closing.closed && a.manifest.logs[0].closed.len() == 1 && a.manifest.logs[0].open.is_empty(), "closed at 2000 bytes of records")?;
    let closed_id = a.manifest.logs[0].closed[0].id.clone();
    a.append(vec![record(6, 10)], None, &mut seen_a, first_holds).await?;
    check(a.manifest.logs[0].closed[0].id == closed_id && a.manifest.logs[0].open_records == 1, "the closed segment is as it was; a new one is open")?;

    // ---- READING: b reads a's log, newest segment first, from a record number on; one block by range
    b.refresh(&mut seen_b).await?;
    let read = b.since("aaaa", 3).await?;
    check(read.len() == 2 && read[0] == (5, vec![record(6, 10)]) && read[1] == (3, vec![record(4, 300), record(5, 900)]), "records 3.. of a's log, newest segment first")?;
    check(b.segment("aaaa", 0).await?.len() == 5, "the closed segment's five records")?;
    let (part, size) = b.store.get_range(&closed_id, 0, 9).await?;
    check(part.len() == 10 && size > 2000, "a part of a block, and the whole's size")?;
    check(!b.store.moved_since(b.manifest_sequence()).await?, "not moved since the root b read")?;
    a.append(vec![record(7, 10)], None, &mut seen_a, first_holds).await?;
    check(b.store.moved_since(seen_b.sequence).await?, "moved, after a wrote")?;

    // ---- MEMORY AGAINST GOING BACK: the host answers with an older root the account did sign
    // (A host that means to go back has kept the old blocks too.)
    let old = NODE.with(|n| n.borrow().root.clone());
    let old_blocks = NODE.with(|n| n.borrow().blocks.clone());
    a.append(vec![record(8, 2000)], None, &mut seen_a, first_holds).await?;
    b.refresh(&mut seen_b).await?;
    let now_blocks = NODE.with(|n| n.borrow().blocks.clone());
    NODE.with(|n| {
        n.borrow_mut().old = old;
        n.borrow_mut().blocks.extend(old_blocks);
    });
    let back = b.refresh(&mut seen_b).await;
    check(back.as_ref().err().map(word) == Some(kind::WENT_BACK), "an older root is refused, typed")?;
    let fresh = Logs::new(Store::open(DOMAIN, Wire).await?, Bound, "cccc", 2000).refresh(&mut Memory::default()).await;
    check(fresh.is_ok(), "(a new device has no memory: it takes the older root; stated, not solved)")?;
    NODE.with(|n| {
        n.borrow_mut().old = None;
        n.borrow_mut().blocks = now_blocks;
    });

    // ---- FULL: typed, and nothing of the failed append stays in the device's picture
    let records_before = a.manifest.logs[0].records();
    NODE.with(|n| n.borrow_mut().quota = 0);
    check(!a.store.room().await?.takes(1), "no room, said before the write")?;
    let full = a.append(vec![record(9, 100)], None, &mut seen_a, first_holds).await;
    check(full.as_ref().err().map(word) == Some(kind::FULL), "files-full")?;
    NODE.with(|n| n.borrow_mut().quota = 8 << 20);
    let again = a.append(vec![record(9, 100)], None, &mut seen_a, first_holds).await?;
    check(again.records == records_before + 1, "the same record appended again is there once")?;

    // ---- nothing is kept that no manifest names: the blocks at the host are exactly the manifest's and the top
    b.refresh(&mut seen_b).await?;
    let named = logs::named(&b.manifest).len() + 1;
    check(NODE.with(|n| n.borrow().blocks.len()) == named, "no block is left that nothing names")?;
    Ok(format!("{first}\n{steady}"))
}

mod t {
    psibase_client_plugin::interface! {
        pub trait Api = "chat.walk" {
            fn walk() -> String;
        }
    }
}
struct Plugin;
impl t::ApiHandler for Plugin {
    async fn walk(&self) -> Result<String> {
        walk().await
    }
}
psibase_client_plugin::export! {
    interfaces: [t::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move { t::api_dispatch(&Plugin, &m.method, &m.body).await },
}
use __dispatcher as plugin;

fn serve(request: u64) -> Envelope {
    for _ in 0..100_000 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                return envelope;
            }
            if envelope.in_reply_to.is_some() || envelope.request == 0 {
                continue;
            }
            let body = match (envelope.to.as_str(), envelope.method.as_str()) {
                ("hosts", "host") => psio::to_pssz(&Some(Row { account: "hosta".into(), domains: vec![DOMAIN.into()], key: wire::host_public(&HOST_SECRET).unwrap().to_vec(), ..Row::default() })),
                ("key-roots", "roots_of") => {
                    let (enc, sig) = secrets();
                    psio::to_pssz(&vec![Entry { account: "alice".into(), state: roots_state::ROOTS, version: 1, suite: keys::SUITE, enc_root: enc.public().unwrap().encode().to_vec(), sig_root: sig.public().unwrap().encode().to_vec() }])
                }
                (HOST, "app_sign") => {
                    let a: args::app_sign = psio::from_pssz(&envelope.body).unwrap();
                    let secret = keys::app_private(&secrets().1, number_of("chat").unwrap()).unwrap();
                    SIGNED.with(|s| *s.borrow_mut() += a.items.len() as u32);
                    psio::to_pssz(&a.items.iter().map(|item| keys::sign_for(&secret, &scope(), &item.context, item.digest.as_slice().try_into().unwrap()).unwrap().to_vec()).collect::<Vec<Vec<u8>>>())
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
fn two_devices_append_to_their_logs_at_one_host() {
    broker::reset();
    broker::set_now(NOW);
    broker::login(plugin, "alice", "chat", CHAIN_HEX);
    // NO PAGE ASKS: the call comes from the plugin's own app, not from a view.
    rt::deliver(Envelope { instance: rt::instance(), request: 7, from: "chat".to_string(), origin: Some("chat".to_string()), method: "walk".to_string(), body: psio::to_pssz(&()), ..Envelope::default() }, plugin);
    let reply = serve(7);
    assert_ne!(reply.method, ERROR, "{}", String::from_utf8_lossy(&reply.body));
    println!("{}", psio::from_pssz::<String>(&reply.body).unwrap());
}
