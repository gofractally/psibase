//! A PLAYED HOST that keeps the real rules (the node's signed challenge, the session and each root checked with
//! `xfiles_wire` as x-files checks them, compare-and-swap on the root, the live set and the window, the quota), and
//! the supervisor's side of a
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
use std::future::Future;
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
thread_local! {
    /// What time the played host says it is (a test that lets time pass sets it with the client's).
    pub static CLOCK: std::cell::Cell<u64> = const { std::cell::Cell::new(NOW) };
}
fn clock() -> u64 {
    CLOCK.with(|c| c.get())
}
pub const HOST_SECRET: [u8; 32] = [0xA1; 32];
/// A block's time when it is live.
pub const LIVE: u64 = u64::MAX;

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
    /// The node's clock (the tests move it), and each block's state: the
    /// time it is freed at, or `LIVE` (a root update adopted it).
    pub now_ms: u64,
    pub due: BTreeMap<String, u64>,
    /// How long a stored block waits for its root update (0: a day), and
    /// whether this host says it is set up for tests.
    pub window_ms: u64,
    pub test_window: bool,
    /// A host of before the live set (it does not say `live-set`).
    pub old_host: bool,
    /// Blocks ANOTHER ACCOUNT keeps here that this one may read: adopted
    /// by id, they are pinned for it with no bytes sent.
    pub readable: BTreeMap<String, Vec<u8>>,
    /// Blocks another account keeps here for itself alone.
    pub private: BTreeMap<String, Vec<u8>>,
    /// Blocks somebody was let read: (level, the accounts on the list).
    /// Set by a root order's `share` as a block is adopted, and by a
    /// permission order; gone with the block's release.
    pub shared: BTreeMap<String, (u8, Vec<String>)>,
    /// When the last permission order taken was signed.
    pub permit_ms: u64,
    /// How many blocks a page of the list names (0: `wire::LIST_PAGE`).
    pub page: usize,
}

thread_local! {
    /// The hosts the signed-in account lists in the registry, in its order.
    pub static LISTED: RefCell<Vec<String>> = RefCell::new(vec!["hosta".to_string()]);
}
thread_local! {
    /// Requests that left by the platform's way out.
    pub static OUTSIDE: RefCell<u32> = const { RefCell::new(0) };
    /// The bytes of their bodies.
    pub static SENT: RefCell<u64> = const { RefCell::new(0) };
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
    /// The node's clock jumps: at the request of this method whose path begins so, after this many such passed,
    /// by this many milliseconds (once).
    pub static JUMP: RefCell<Option<(&'static str, &'static str, usize, u64)>> = const { RefCell::new(None) };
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
        let jump = JUMP.with(|jump| {
            let mut jump = jump.borrow_mut();
            match jump.as_mut() {
                Some((method, path, left, by))
                    if asked.method == *method && asked.path.starts_with(*path) =>
                {
                    if *left == 0 {
                        let by = *by;
                        *jump = None;
                        by
                    } else {
                        *left -= 1;
                        0
                    }
                }
                _ => 0,
            }
        });
        Ok(NODE.with(|node| {
            let mut node = node.borrow_mut();
            node.now_ms += jump;
            node.requests.push(format!(
                "{} {}",
                asked.method,
                asked.path.split('/').take(2).collect::<Vec<_>>().join("/")
            ));
            node.sent += asked.body.len() as u64;
            // WHAT WAS STORED AND NOT ADOPTED BY ITS TIME IS GONE, with nobody asking for it.
            let now = node.now_ms;
            let gone: Vec<String> = node
                .due
                .iter()
                .filter(|(_, due)| **due <= now)
                .map(|(id, _)| id.clone())
                .collect();
            for id in gone {
                node.due.remove(&id);
                node.blocks.remove(&id);
            }
            let window = if node.window_ms == 0 {
                wire::live::WINDOW_MS
            } else {
                node.window_ms
            };
            let used = |node: &Node| node.blocks.values().map(|b| b.len() as u64).sum::<u64>();
            match (asked.method.as_str(), asked.path.as_str()) {
                ("GET", "/whoami") => {
                    let mut features = vec![wire::feature::LIVE_SET.to_string()];
                    if node.old_host {
                        features.clear();
                    }
                    if node.test_window {
                        features.push(wire::feature::TEST_WINDOW.into());
                    }
                    says(
                        200,
                        psio::to_pssz(&wire::WhoAmI {
                            version: wire::VERSION,
                            account: "hosta".into(),
                            domains: vec![DOMAIN.into()],
                            features,
                            window_ms: window,
                            ..Default::default()
                        }),
                    )
                }
                ("POST", "/challenge") => {
                    let c: wire::Challenge = psio::from_pssz(&asked.body).unwrap();
                    let signed = wire::ChallengeSigned {
                        account: "hosta".into(),
                        domain: c.domain,
                        time_ms: clock(),
                        nonce: c.nonce,
                        host_nonce: vec![9; 16],
                    };
                    let signature =
                        wire::played::host_sign(&HOST_SECRET, &wire::challenge_digest(&signed))
                            .unwrap();
                    says(
                        200,
                        psio::to_pssz(&wire::ChallengeAnswer { signed, signature }),
                    )
                }
                ("POST", "/session") => {
                    let request: wire::SessionRequest = psio::from_pssz(&asked.body).unwrap();
                    match wire::check_session(
                        &request,
                        "hosta",
                        DOMAIN,
                        &CHAIN,
                        &sig_key(),
                        clock(),
                    ) {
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
                    let update: wire::RootOrder = psio::from_pssz(&asked.body).unwrap();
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
                            // THE ORDER, WHOLE OR NOT AT ALL, by the service's rules.
                            let refused =
                                |status: u16, word: &str, body: Vec<u8>| wire::EnvelopedAnswer {
                                    status,
                                    state: word.into(),
                                    body,
                                    ..Default::default()
                                };
                            let (adopt, release) = match wire::live::lists(&update) {
                                Ok(lists) => lists,
                                Err((status, word)) => return refused(status, word, Vec::new()),
                            };
                            let Ok(levels) = wire::live::shares(&update) else {
                                return says(
                                    400,
                                    b"the update's read levels are not ones".to_vec(),
                                );
                            };
                            let raw =
                                |digest: &[u8; 32]| wire::cid_text(&wire::cid_bytes(0x55, digest));
                            let missing: Vec<Vec<u8>> = adopt
                                .iter()
                                .zip(&update.adopt)
                                .filter(|(digest, _)| {
                                    let id = raw(digest);
                                    !node.due.contains_key(&id) && !node.readable.contains_key(&id)
                                })
                                .map(|(_, cid)| cid.clone())
                                .take(wire::live::MISSING_NAMED)
                                .collect();
                            if !missing.is_empty() {
                                return refused(
                                    422,
                                    wire::state::NOT_STORED,
                                    psio::to_pssz(&wire::live::Missing { cids: missing }),
                                );
                            }
                            if adopt.iter().any(|d| node.due.get(&raw(d)) == Some(&LIVE)) {
                                return refused(422, wire::state::MISMATCH, Vec::new());
                            }
                            if release.iter().any(|d| node.due.get(&raw(d)) != Some(&LIVE)) {
                                return refused(422, wire::state::NOT_LIVE, Vec::new());
                            }
                            let mut live: Vec<String> = node
                                .due
                                .iter()
                                .filter(|(_, due)| **due == LIVE)
                                .map(|(id, _)| id.clone())
                                .collect();
                            live.retain(|id| !release.iter().any(|d| raw(d) == *id));
                            live.extend(adopt.iter().map(raw));
                            let ids: Vec<Vec<u8>> = live
                                .iter()
                                .map(|id| wire::cid_from_text(id).unwrap())
                                .collect();
                            let root_live = match wire::cid_parts(&update.root.root) {
                                None => live.is_empty(),
                                Some((_, digest)) => live.contains(&raw(&digest)),
                            };
                            if update.root.blocks != live.len() as u64
                                || update.root.set != wire::live::set_of(&ids).unwrap()
                                || !root_live
                            {
                                return refused(422, wire::state::MISMATCH, Vec::new());
                            }
                            for (digest, level) in adopt.iter().zip(&levels) {
                                let id = raw(digest);
                                if let Some(copy) = node.readable.get(&id).cloned() {
                                    node.blocks.entry(id.clone()).or_insert(copy);
                                }
                                // (Who may read it, from the moment it is adopted; unsaid, the owner alone.)
                                match level.map(|at| &update.share[at]) {
                                    Some(share) => node
                                        .shared
                                        .insert(id.clone(), (share.read, share.readers.clone())),
                                    None => node.shared.remove(&id),
                                };
                                node.due.insert(id, LIVE);
                            }
                            for digest in &release {
                                node.shared.remove(&raw(digest));
                                node.due.remove(&raw(digest));
                                node.blocks.remove(&raw(digest));
                            }
                            let host_bytes = used(&node);
                            let host_signature = wire::played::host_sign(
                                &HOST_SECRET,
                                &wire::ack_digest(
                                    &update.root,
                                    &update.signature,
                                    clock() + 5,
                                    host_bytes,
                                ),
                            )
                            .unwrap();
                            let ack = wire::RootAck {
                                root: update.root,
                                signature: update.signature,
                                host_time_ms: clock() + 5,
                                host_bytes,
                                host_signature,
                            };
                            node.root = Some(ack.clone());
                            says(200, psio::to_pssz(&ack))
                        }
                    }
                }
                ("POST", "/permission") => {
                    let signed: wire::SignedPermit = psio::from_pssz(&asked.body).unwrap();
                    let o = &signed.order;
                    if let Err(why) = wire::check_order(
                        (&o.account, &o.app, &o.host, &o.domain),
                        "hosta",
                        DOMAIN,
                        "alice",
                        app(),
                        &CHAIN,
                        &sig_key(),
                        wire::context::PERMIT,
                        &wire::permit_digest(o),
                        &signed.signature,
                    ) {
                        return says(403, why.into());
                    }
                    let ask = &o.permit;
                    if ask.cids.len() > wire::live::ORDER_IDS {
                        return says(413, b"at most 2,048 at a time".to_vec());
                    }
                    let ids: Vec<String> = ask.cids.iter().map(|cid| wire::cid_text(cid)).collect();
                    if ids
                        .iter()
                        .any(|id| node.due.get(id).is_some_and(|due| *due != LIVE))
                    {
                        return says(422, b"a permission is for a block a root names".to_vec());
                    }
                    if node.root.as_ref().map_or(0, |ack| ack.root.sequence) != o.sequence
                        || o.time_ms <= node.permit_ms
                    {
                        return says(409, b"the root moved since this was signed".to_vec());
                    }
                    node.permit_ms = o.time_ms;
                    let mut blocks = 0u32;
                    for id in ids {
                        if node.due.contains_key(&id) {
                            blocks += 1;
                            if ask.read == wire::read::LIST && ask.readers.is_empty() {
                                node.shared.remove(&id);
                            } else {
                                node.shared.insert(id, (ask.read, ask.readers.clone()));
                            }
                        }
                    }
                    says(200, psio::to_pssz(&wire::Permitted { blocks }))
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
                    // (Stored again before its time: the time is counted anew. A live block has none.)
                    let due = node.due.entry(id.to_string()).or_insert(0);
                    if *due != LIVE {
                        *due = now + window;
                    }
                    let stored = wire::StoredBlock {
                        live: *due == LIVE,
                        free_at_ms: if *due == LIVE { 0 } else { *due },
                    };
                    says(if new { 201 } else { 200 }, psio::to_pssz(&stored))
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
                            .map_or((wire::read::LIST, 0), |(read, readers)| {
                                (*read, readers.len() as u32)
                            });
                        list.blocks.push(wire::BlockRef {
                            cid: wire::cid_from_text(id).unwrap(),
                            size: block.len() as u32,
                            read,
                            readers,
                            stored_ms: 0,
                            live: node.due.get(id) == Some(&LIVE),
                            free_at_ms: node
                                .due
                                .get(id)
                                .copied()
                                .filter(|due| *due != LIVE)
                                .unwrap_or(0),
                        });
                    }
                    says(200, psio::to_pssz(&list))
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
                    // The account's own list of hosts, as the registry has it ("": the signed-in account's).
                    ("hosts", "hosts_of") => {
                        let (account,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(account, "", "the signed-in account's own list is asked");
                        psio::to_pssz(&LISTED.with(|l| l.borrow().clone()))
                    }
                    ("hosts", "host") => {
                        let (account,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                        let hosta = Row {
                            account: "hosta".into(),
                            name: "Host A".into(),
                            domains: vec![DOMAIN.into()],
                            key: wire::played::host_public(&HOST_SECRET).unwrap().to_vec(),
                            ..Row::default()
                        };
                        psio::to_pssz(&match account.as_str() {
                            // No longer a registered host.
                            "gone" => None,
                            // Registered, and claims no domain.
                            "bare" => Some(Row {
                                account: "bare".into(),
                                ..Row::default()
                            }),
                            // Two domains, one of them no domain at all.
                            "hostb" => Some(Row {
                                account: "hostb".into(),
                                name: "Harbour".into(),
                                domains: vec![
                                    "keep.harbour.example".into(),
                                    "Not A Domain".into(),
                                    "attic.example".into(),
                                ],
                                ..Row::default()
                            }),
                            // (Whatever else is asked is answered with host A's row, under host A's name.)
                            _ => Some(hosta),
                        })
                    }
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
                    // THE WAY OUT (`host::outside`), played: the enveloped request reaches the played node.
                    (HOST, "outside") => {
                        let a: args::outside = psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(a.host, format!("x-files.{DOMAIN}"));
                        assert_eq!(a.request.path, "/v1/as");
                        OUTSIDE.with(|n| *n.borrow_mut() += 1);
                        SENT.with(|n| *n.borrow_mut() += a.request.body.len() as u64);
                        let asked: wire::Enveloped = psio::from_pssz(&a.request.body).unwrap();
                        let mut sending = std::pin::pin!(Wire.send(DOMAIN, asked));
                        let waker = std::task::Waker::noop();
                        let answer = match sending
                            .as_mut()
                            .poll(&mut std::task::Context::from_waker(waker))
                        {
                            std::task::Poll::Ready(Ok(answer)) => answer,
                            _ => panic!("the played node did not answer"),
                        };
                        psio::to_pssz(&psibase_client_plugin::host::OutsideResponse {
                            status: 200,
                            content_type: "application/octet-stream".into(),
                            body: psio::to_pssz(&answer),
                        })
                    }
                    (HOST, "subscribe") => continue,
                    (to, method) => panic!("the plugin asked {to} for {method}"),
                };
            reply(envelope.request, body);
        }
    }
    panic!("the plugin never answered");
}
