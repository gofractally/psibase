//! A PLAYED HOST that keeps the real rules (the node's signed challenge, the session and each root checked with
//! `xfiles_wire` as x-files checks them, compare-and-swap on the root, the quota), and the supervisor's side of a
//! plugin under test. Shared by the tests of this crate.
#![allow(dead_code)]

use hosts_client_api::Host as Row;
use key_roots_client_api::keys::{self, KIND_ENC, KIND_SIG};
use key_roots_client_api::{number_of, state as roots_state, Entry};
use psibase_client_plugin::envelope::{Envelope, HOST};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::Result;
use std::cell::RefCell;
use std::collections::BTreeMap;
use xfiles_client::store::Transport;
use xfiles_wire as wire;

/// From now on the plugin runs on device `n` (its own tables: what it remembers of a host's roots).
pub fn device(n: usize) {
    DEVICE.with(|d| *d.borrow_mut() = n);
}

fn app() -> &'static str {
    APP.with(|app| *app.borrow())
}

pub const CHAIN_HEX: &str = "0707070707070707070707070707070707070707070707070707070707070707";
pub const CHAIN: [u8; 32] = [7; 32];
pub const DOMAIN: &str = "psinet.example";
pub const NOW: u64 = 1_800_000_000_000;
pub const HOST_SECRET: [u8; 32] = [0xA1; 32];

pub fn secrets() -> (keys::Xprv, keys::Xprv) {
    let number = number_of("alice").unwrap();
    (
        keys::root_private(&[1; 32], &CHAIN, number, KIND_ENC).unwrap(),
        keys::root_private(&[1; 32], &CHAIN, number, KIND_SIG).unwrap(),
    )
}
pub fn scope() -> keys::Scope {
    keys::Scope {
        chain_id: CHAIN,
        account: number_of("alice").unwrap(),
        app: number_of(app()).unwrap(),
    }
}
pub fn sig_key() -> [u8; 33] {
    keys::app_public(&secrets().1.public().unwrap(), number_of(app()).unwrap()).unwrap()
}

/// The node at the domain.
#[derive(Default)]
pub struct Node {
    pub blocks: BTreeMap<String, Vec<u8>>,
    pub root: Option<wire::RootAck>,
    pub quota: u64,
    pub requests: Vec<String>,
    pub sent: u64,
    /// Answers `GET /root` with this instead (a host that goes back).
    pub old: Option<wire::RootAck>,
    /// The node's clock (the tests move it), and when each block's pin
    /// was made by it: set when the block is first stored, not when it is
    /// stored again.
    pub now_ms: u64,
    pub stored: BTreeMap<String, u64>,
    /// Blocks an outbox permission holds, and blocks somebody was let
    /// read: (level, accounts on the list).
    pub held: Vec<String>,
    pub shared: BTreeMap<String, (u8, u32)>,
    /// How many blocks a page of the list names (0: `wire::LIST_PAGE`).
    pub page: usize,
}

thread_local! {
    pub static NODE: RefCell<Node> = RefCell::new(Node { quota: 8 << 20, ..Node::default() });
    pub static SIGNED: RefCell<u32> = const { RefCell::new(0) };
    pub static DECAPPED: RefCell<u32> = const { RefCell::new(0) };
    /// The plugin's own tables on this device.
    /// (Two devices: `device(n)` says whose tables the plugin's next requests reach.)
    pub static TABLES: RefCell<[psibase_client_plugin::store::Store; 2]> = RefCell::new(Default::default());
    pub static DEVICE: RefCell<usize> = const { RefCell::new(0) };
    /// What the person was asked by the client, and what they answer (0: the first choice, yes).
    pub static ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    pub static ANSWER: RefCell<u32> = const { RefCell::new(0) };
    /// A request that does not arrive: the method, how its path begins, and how many such still pass first.
    pub static CUT: RefCell<Option<(&'static str, &'static str, usize)>> = const { RefCell::new(None) };
    /// The app the plugin under test is of.
    pub static APP: RefCell<&'static str> = const { RefCell::new("chat") };
}

pub fn says(status: u16, body: Vec<u8>) -> wire::EnvelopedAnswer {
    wire::EnvelopedAnswer {
        status,
        body,
        ..Default::default()
    }
}

pub struct Wire;
impl Transport for Wire {
    async fn send(&self, _domain: &str, asked: wire::Enveloped) -> Result<wire::EnvelopedAnswer> {
        // (The envelope itself, as it would cross: packed and unpacked.)
        let asked: wire::Enveloped = psio::from_pssz(&psio::to_pssz(&asked)).unwrap();
        // (A device that goes away, or a line that drops: from the chosen request on, nothing reaches the node.)
        if CUT.with(|cut| {
            let mut cut = cut.borrow_mut();
            match cut.as_mut() {
                Some((method, path, left))
                    if asked.method == *method && asked.path.starts_with(*path) =>
                {
                    if *left == 0 {
                        true
                    } else {
                        *left -= 1;
                        false
                    }
                }
                _ => false,
            }
        }) {
            return Err(psibase_client_plugin::Error::new("the line dropped"));
        }
        Ok(NODE.with(|node| {
            let mut node = node.borrow_mut();
            node.requests.push(format!(
                "{} {}",
                asked.method,
                asked.path.split('/').take(2).collect::<Vec<_>>().join("/")
            ));
            node.sent += asked.body.len() as u64;
            let used = |node: &Node| node.blocks.values().map(|b| b.len() as u64).sum::<u64>();
            match (asked.method.as_str(), asked.path.as_str()) {
                ("POST", "/challenge") => {
                    let c: wire::Challenge = psio::from_pssz(&asked.body).unwrap();
                    let signed = wire::ChallengeSigned {
                        account: "hosta".into(),
                        domain: c.domain,
                        time_ms: NOW,
                        nonce: c.nonce,
                        host_nonce: vec![9; 16],
                    };
                    let signature =
                        wire::host_sign(&HOST_SECRET, &wire::challenge_digest(&signed)).unwrap();
                    says(
                        200,
                        psio::to_pssz(&wire::ChallengeAnswer { signed, signature }),
                    )
                }
                ("POST", "/session") => {
                    let request: wire::SessionRequest = psio::from_pssz(&asked.body).unwrap();
                    match wire::check_session(&request, "hosta", DOMAIN, &CHAIN, &sig_key(), NOW) {
                        Ok(()) => says(
                            200,
                            psio::to_pssz(&wire::SessionAnswer {
                                token: vec![5; 32],
                                expires_ms: request.session.expires_ms,
                                block: 1,
                                roots_version: 1,
                            }),
                        ),
                        Err(why) => says(403, why.into()),
                    }
                }
                _ if asked.token != vec![5u8; 32] => says(401, b"open a session first".to_vec()),
                ("GET", "/stats") => says(
                    200,
                    psio::to_pssz(&wire::Stats {
                        bytes: used(&node),
                        quota: node.quota,
                        grace: 100,
                        owed: 0,
                        ..Default::default()
                    }),
                ),
                ("GET", "/root") => match node.old.as_ref().or(node.root.as_ref()) {
                    Some(ack) => says(200, psio::to_pssz(ack)),
                    None => says(404, Vec::new()),
                },
                ("POST", "/root") => {
                    let update: wire::RootUpdate = psio::from_pssz(&asked.body).unwrap();
                    if !node.blocks.contains_key(&wire::cid_text(&update.root.root)) {
                        return says(409, b"store the root's block first".to_vec());
                    }
                    match wire::check_root(
                        &update,
                        node.root.as_ref().map(|a| &a.root),
                        "hosta",
                        DOMAIN,
                        "alice",
                        app(),
                        &CHAIN,
                        &sig_key(),
                    ) {
                        Err(why) => says(409, why.into()),
                        Ok(()) => {
                            let host_bytes = used(&node);
                            let host_signature = wire::host_sign(
                                &HOST_SECRET,
                                &wire::ack_digest(
                                    &update.root,
                                    &update.signature,
                                    NOW + 5,
                                    host_bytes,
                                ),
                            )
                            .unwrap();
                            let ack = wire::RootAck {
                                root: update.root,
                                signature: update.signature,
                                host_time_ms: NOW + 5,
                                host_bytes,
                                host_signature,
                            };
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
                        return says(
                            507,
                            b"this would be more than this host keeps for one account".to_vec(),
                        );
                    }
                    let new = node.blocks.insert(id.to_string(), asked.body).is_none();
                    if new {
                        let now = node.now_ms;
                        node.stored.insert(id.to_string(), now);
                    }
                    says(if new { 201 } else { 200 }, Vec::new())
                }
                ("GET", path) if path.starts_with("/block/") => {
                    match node.blocks.get(&path["/block/".len()..]) {
                        None => says(404, Vec::new()),
                        Some(block) if asked.range.is_empty() => says(200, block.clone()),
                        Some(block) => {
                            let (first, last) = asked.range["bytes=".len()..]
                                .split_once('-')
                                .map(|(a, b)| {
                                    (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
                                })
                                .unwrap();
                            wire::EnvelopedAnswer {
                                status: 206,
                                size: Some(block.len() as u64),
                                body: block[first..=last.min(block.len() - 1)].to_vec(),
                                ..Default::default()
                            }
                        }
                    }
                }
                ("GET", path) if path == "/blocks" || path.starts_with("/blocks?after=") => {
                    let after = path.strip_prefix("/blocks?after=").unwrap_or("");
                    let page = if node.page == 0 {
                        wire::LIST_PAGE
                    } else {
                        node.page
                    };
                    let mut list = wire::BlockList {
                        now_ms: node.now_ms,
                        ..Default::default()
                    };
                    for (id, block) in node.blocks.iter().filter(|(id, _)| id.as_str() > after) {
                        if list.blocks.len() == page {
                            list.more = true;
                            break;
                        }
                        let (read, readers) = node
                            .shared
                            .get(id)
                            .copied()
                            .unwrap_or((wire::read::LIST, 0));
                        list.blocks.push(wire::BlockRef {
                            cid: wire::cid_from_text(id).unwrap(),
                            size: block.len() as u32,
                            read,
                            readers,
                            stored_ms: node.stored.get(id).copied().unwrap_or(0),
                            held: node.held.contains(id),
                        });
                    }
                    says(200, psio::to_pssz(&list))
                }
                ("POST", "/drop") => {
                    // Only the account's signed order, made at the root this host still holds.
                    let Ok(signed) = psio::from_pssz::<wire::SignedDrop>(&asked.body) else {
                        return says(400, b"not a signed drop".to_vec());
                    };
                    let d = &signed.drop;
                    if let Err(why) = wire::check_order(
                        (&d.account, &d.app, &d.host, &d.domain),
                        "hosta",
                        DOMAIN,
                        "alice",
                        app(),
                        &CHAIN,
                        &sig_key(),
                        wire::context::DROP,
                        &wire::drop_digest(d),
                        &signed.signature,
                    ) {
                        return says(403, why.into());
                    }
                    if d.sequence != node.root.as_ref().map_or(0, |a| a.root.sequence) {
                        return says(409, b"the root moved since this was signed".to_vec());
                    }
                    let blocks = d
                        .cids
                        .iter()
                        .filter(|cid| {
                            node.stored.remove(&wire::cid_text(cid));
                            node.blocks.remove(&wire::cid_text(cid)).is_some()
                        })
                        .count() as u32;
                    says(200, psio::to_pssz(&wire::Dropped { blocks }))
                }
                _ => says(404, Vec::new()),
            }
        }))
    }
}

/// Plays the supervisor for the plugin until it answers `request`: the registry's row, the account's key roots,
/// and the vault (a signature, a shared secret), each counted.
pub fn serve(request: u64, reply: impl Fn(u64, Vec<u8>)) -> Envelope {
    for _ in 0..100_000 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                return envelope;
            }
            if envelope.in_reply_to.is_some() || envelope.request == 0 {
                continue;
            }
            let body =
                match (envelope.to.as_str(), envelope.method.as_str()) {
                    ("hosts", "host") => psio::to_pssz(&Some(Row {
                        account: "hosta".into(),
                        domains: vec![DOMAIN.into()],
                        key: wire::host_public(&HOST_SECRET).unwrap().to_vec(),
                        ..Row::default()
                    })),
                    ("key-roots", "roots_of") => {
                        let (enc, sig) = secrets();
                        psio::to_pssz(&vec![Entry {
                            account: "alice".into(),
                            state: roots_state::ROOTS,
                            version: 1,
                            suite: keys::SUITE,
                            enc_root: enc.public().unwrap().encode().to_vec(),
                            sig_root: sig.public().unwrap().encode().to_vec(),
                        }])
                    }
                    (HOST, "app_sign") => {
                        let a: args::app_sign = psio::from_pssz(&envelope.body).unwrap();
                        let secret =
                            keys::app_private(&secrets().1, number_of(app()).unwrap()).unwrap();
                        SIGNED.with(|s| *s.borrow_mut() += a.items.len() as u32);
                        psio::to_pssz(
                            &a.items
                                .iter()
                                .map(|item| {
                                    keys::sign_for(
                                        &secret,
                                        &scope(),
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
                        let secret =
                            keys::app_private(&secrets().0, number_of(app()).unwrap()).unwrap();
                        DECAPPED.with(|d| *d.borrow_mut() += a.items.len() as u32);
                        psio::to_pssz(
                            &a.items
                                .iter()
                                .map(|item| {
                                    keys::decapsulate(
                                        &secret,
                                        &scope(),
                                        &item.context,
                                        item.eph.as_slice().try_into().unwrap(),
                                    )
                                    .unwrap()
                                    .to_vec()
                                })
                                .collect::<Vec<Vec<u8>>>(),
                        )
                    }
                    (HOST, "table_get") => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&TABLES.with(|t| {
                            t.borrow()[DEVICE.with(|d| *d.borrow())].get(&a.table, &a.key)
                        }))
                    }
                    (HOST, "table_apply") => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&TABLES.with(|t| {
                            t.borrow_mut()[DEVICE.with(|d| *d.borrow())].apply(&a.writes)
                        }))
                    }
                    (HOST, "ask") => {
                        let question: args::ask = psio::from_pssz(&envelope.body).unwrap();
                        ASKED.with(|asked| {
                            asked.borrow_mut().push(format!(
                                "{} | {}",
                                question.question.title, question.question.text
                            ))
                        });
                        psio::to_pssz(&ANSWER.with(|answer| *answer.borrow()))
                    }
                    (HOST, "subscribe") => continue,
                    (to, method) => panic!("the plugin asked {to} for {method}"),
                };
            reply(envelope.request, body);
        }
    }
    panic!("the plugin never answered");
}
