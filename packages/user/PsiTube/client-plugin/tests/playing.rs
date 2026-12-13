//! A VIDEO'S BYTES, FROM A HOST TO THE PAGE (`DESIGN.md`, 3.2): the
//! plugin under test in the test broker, against a PLAYED HOST that
//! keeps x-files' own checks of a session (`xfiles_wire`) and can be
//! made to lie.
//!
//! THE FAULTS THESE CATCH are named at each test. What they do NOT show:
//! the real x-files (its read door and pass door have their own tests in
//! `packages/local/XFiles/service`, and the live walk runs both ends).

use hosts_client_api::Host as Row;
use key_roots_client_api::keys::{self, KIND_ENC, KIND_SIG};
use key_roots_client_api::{number_of, state as roots_state, Entry};
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psitube_client_plugin::__dispatcher as plugin;
use psitube_client_plugin::api::Playing;
use psitube_core as core;
use serde_json::json;
use std::cell::RefCell;
use std::collections::BTreeMap;
use xfiles_wire as wire;

const CHAIN_HEX: &str = "0707070707070707070707070707070707070707070707070707070707070707";
const CHAIN: [u8; 32] = [7; 32];
const DOMAIN: &str = "psinet.example";
const ORIGIN: &str = "https://psitube.psinet.example";
const NOW: u64 = 1_800_000_000_000;
const HOST_SECRET: [u8; 32] = [0xA1; 32];
const TOKEN: [u8; 32] = [5; 32];

#[derive(Default)]
struct Node {
    /// (the owner, the block's id as text) -> its bytes: what the signed-in account may read here.
    blocks: BTreeMap<(String, String), Vec<u8>>,
    /// A LYING HOST: for these ids it answers these bytes instead.
    lies: BTreeMap<String, Vec<u8>>,
    /// Every enveloped request, as "METHOD path".
    asked: Vec<String>,
    /// The manifests passes were asked for.
    passes: Vec<Vec<u8>>,
    /// How many times the node forgot its sessions (a restart): a session's token is of its time.
    restarts: u8,
}

thread_local! {
    static NODE: RefCell<Node> = RefCell::new(Node::default());
    static USER: RefCell<&'static str> = const { RefCell::new("alice") };
    /// The records PsiTube's query service answers, by id.
    static RECORDS: RefCell<BTreeMap<u64, serde_json::Value>> = RefCell::new(BTreeMap::new());
    /// The settings file in the account's files, and what was asked of Files.
    static FILE: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
    static FILES_ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn user() -> &'static str {
    USER.with(|u| *u.borrow())
}
fn secrets() -> (keys::Xprv, keys::Xprv) {
    let number = number_of(user()).unwrap();
    (keys::root_private(&[1; 32], &CHAIN, number, KIND_ENC).unwrap(), keys::root_private(&[1; 32], &CHAIN, number, KIND_SIG).unwrap())
}
fn scope() -> keys::Scope {
    keys::Scope { chain_id: CHAIN, account: number_of(user()).unwrap(), app: number_of("psitube").unwrap() }
}
fn says(status: u16, state: &str, body: Vec<u8>) -> wire::EnvelopedAnswer {
    wire::EnvelopedAnswer { status, state: state.into(), body, ..Default::default() }
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn id_of(bytes: &[u8]) -> Vec<u8> {
    wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(bytes))
}

/// The played node: a session as x-files checks one, the read door, the pass door.
fn node(asked: wire::Enveloped) -> wire::EnvelopedAnswer {
    NODE.with(|node| {
        let mut node = node.borrow_mut();
        node.asked.push(format!("{} {}", asked.method, asked.path));
        match (asked.method.as_str(), asked.path.as_str()) {
            ("GET", "/whoami") => says(
                200,
                "",
                psio::to_pssz(&wire::WhoAmI {
                    version: wire::VERSION,
                    account: "hosta".into(),
                    domains: vec![DOMAIN.into()],
                    features: vec![wire::feature::LIVE_SET.to_string()],
                    window_ms: wire::live::WINDOW_MS,
                    ..Default::default()
                }),
            ),
            ("POST", "/challenge") => {
                let c: wire::Challenge = psio::from_pssz(&asked.body).unwrap();
                let signed = wire::ChallengeSigned { account: "hosta".into(), domain: c.domain, time_ms: NOW, nonce: c.nonce, host_nonce: vec![9; 16] };
                let signature = wire::played::host_sign(&HOST_SECRET, &wire::challenge_digest(&signed)).unwrap();
                says(200, "", psio::to_pssz(&wire::ChallengeAnswer { signed, signature }))
            }
            ("POST", "/session") => {
                let request: wire::SessionRequest = psio::from_pssz(&asked.body).unwrap();
                let key = keys::app_public(&secrets().1.public().unwrap(), number_of("psitube").unwrap()).unwrap();
                match wire::check_session(&request, "hosta", DOMAIN, &CHAIN, &key, NOW) {
                    Ok(()) => says(200, "", psio::to_pssz(&wire::SessionAnswer { token: vec![TOKEN[0] + node.restarts; 32], expires_ms: request.session.expires_ms, block: 1, roots_version: 1 })),
                    Err(why) => says(403, "", why.into()),
                }
            }
            _ if asked.token != vec![TOKEN[0] + node.restarts; 32] => says(401, "", b"open a session first".to_vec()),
            ("GET", path) if path.starts_with("/read/") => {
                let parts: Vec<&str> = path["/read/".len()..].split('/').collect();
                let [owner, "psitube", id] = parts[..] else {
                    return says(404, wire::state::NOT_LISTED, Vec::new());
                };
                match node.lies.get(id).or_else(|| node.blocks.get(&(owner.to_string(), id.to_string()))) {
                    Some(bytes) => says(200, "", bytes.clone()),
                    None => says(404, wire::state::NOT_LISTED, b"no file of that id here that you may read".to_vec()),
                }
            }
            ("POST", "/swarm-pass") => {
                let ask: wire::SwarmPassAsk = psio::from_pssz(&asked.body).unwrap();
                node.passes.push(ask.manifest.clone());
                if !node.blocks.keys().any(|(_, id)| *id == wire::cid_text(&ask.manifest)) {
                    return says(404, wire::state::NOT_LISTED, Vec::new());
                }
                let pass = wire::SwarmPass {
                    chain: CHAIN.to_vec(),
                    host: "hosta".into(),
                    id: vec![node.passes.len() as u8; 16],
                    manifest: ask.manifest,
                    account: user().into(),
                    charged: user().into(),
                    expires_ms: NOW + wire::SWARM_PASS_MS,
                };
                let signature = wire::played::host_sign(&HOST_SECRET, &wire::swarm_pass_digest(&pass)).unwrap();
                says(200, "", psio::to_pssz(&wire::SignedSwarmPass { pass, signature }))
            }
            _ => says(404, "", Vec::new()),
        }
    })
}

/// Delivers a call of `from` and plays the supervisor until it is answered.
fn call_from(from: &str, origin: &str, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
    thread_local!(static NEXT: RefCell<u64> = const { RefCell::new(100) });
    let request = NEXT.with(|n| {
        *n.borrow_mut() += 1;
        *n.borrow()
    });
    rt::deliver(
        Envelope { instance: rt::instance(), request, from: from.to_string(), origin: Some(origin.to_string()), method: method.to_string(), body, ..Envelope::default() },
        plugin,
    );
    for _ in 0..10_000 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                return if envelope.method == OK { Ok(envelope.body) } else { Err(String::from_utf8_lossy(&envelope.body).to_string()) };
            }
            if envelope.in_reply_to.is_some() || envelope.request == 0 {
                continue;
            }
            let body = match (envelope.to.as_str(), envelope.method.as_str()) {
                // THE REGISTRY: hosta has the domain and the key the node signs with. hostb CLAIMS the same
                // domain with a key of its own (anybody may claim).
                ("hosts", "host") => {
                    let (account,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                    psio::to_pssz(&match account.as_str() {
                        "hosta" => Some(Row { account: "hosta".into(), domains: vec![DOMAIN.into()], key: wire::played::host_public(&HOST_SECRET).unwrap().to_vec(), ..Row::default() }),
                        "hostb" => Some(Row { account: "hostb".into(), domains: vec![DOMAIN.into()], key: wire::played::host_public(&[0xB2; 32]).unwrap().to_vec(), ..Row::default() }),
                        "nodomain" => Some(Row { account: "nodomain".into(), key: wire::played::host_public(&[0xB3; 32]).unwrap().to_vec(), ..Row::default() }),
                        _ => None,
                    })
                }
                ("key-roots", "roots_of") => {
                    let (enc, sig) = secrets();
                    psio::to_pssz(&vec![Entry {
                        account: user().into(),
                        state: roots_state::ROOTS,
                        version: 1,
                        suite: keys::SUITE,
                        enc_root: enc.public().unwrap().encode().to_vec(),
                        sig_root: sig.public().unwrap().encode().to_vec(),
                    }])
                }
                (HOST, "app_sign") => {
                    let a: args::app_sign = psio::from_pssz(&envelope.body).unwrap();
                    let secret = keys::app_private(&secrets().1, number_of("psitube").unwrap()).unwrap();
                    psio::to_pssz(&a.items.iter().map(|item| keys::sign_for(&secret, &scope(), &item.context, item.digest.as_slice().try_into().unwrap()).unwrap().to_vec()).collect::<Vec<Vec<u8>>>())
                }
                (HOST, "query") => {
                    let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                    let text = String::from_utf8(a.request.body).unwrap();
                    let id: u64 = text.split("video(id: \"").nth(1).and_then(|rest| rest.split('"').next()).and_then(|id| id.parse().ok()).expect("a query for one video");
                    let row = RECORDS.with(|r| r.borrow().get(&id).cloned()).unwrap_or(serde_json::Value::Null);
                    psio::to_pssz(&json!({ "data": { "video": row } }).to_string().into_bytes())
                }
                (HOST, "outside") => {
                    let a: args::outside = psio::from_pssz(&envelope.body).unwrap();
                    assert_eq!((a.host.as_str(), a.request.path.as_str(), a.request.method.as_str()), (&*format!("x-files.{DOMAIN}"), "/v1/as", "POST"));
                    let answer = node(psio::from_pssz(&a.request.body).unwrap());
                    psio::to_pssz(&psibase_client_plugin::host::OutsideResponse { status: 200, content_type: "application/octet-stream".into(), body: psio::to_pssz(&answer) })
                }
                ("ipfs", "app_read") => {
                    let (path,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                    FILES_ASKED.with(|f| f.borrow_mut().push(format!("read {path}")));
                    psio::to_pssz(&FILE.with(|f| f.borrow().clone()))
                }
                ("ipfs", "app_write") => {
                    let (path, bytes): (String, Vec<u8>) = psio::from_pssz(&envelope.body).unwrap();
                    FILES_ASKED.with(|f| f.borrow_mut().push(format!("write {path} {}", bytes.len())));
                    FILE.with(|f| *f.borrow_mut() = Some(bytes));
                    Vec::new()
                }
                (HOST, "subscribe") => continue,
                (to, method) => panic!("the plugin asked {to} for {method}"),
            };
            broker::reply(plugin, envelope.request, OK, body);
        }
    }
    panic!("the plugin never answered");
}

fn call(method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
    call_from("psitube/view", "psitube", method, body)
}

fn play(video: u64) -> Result<Playing, String> {
    call("play", psio::to_pssz(&(video, ORIGIN.to_string()))).map(|bytes| psio::from_pssz(&bytes).unwrap())
}
fn block(video: u64, cid: &[u8]) -> Result<Vec<u8>, String> {
    call("block", psio::to_pssz(&(video, cid.to_vec()))).map(|bytes| psio::from_pssz(&bytes).unwrap())
}

struct Fixture {
    manifest: core::VideoManifest,
    manifest_id: Vec<u8>,
    init: Vec<u8>,
    segments: Vec<Vec<u8>>,
    /// A block bob keeps at the host that alice may read, and that is no part of the video.
    other: Vec<u8>,
}

fn record(id: u64, owner: &str, manifest: &[u8], hosts: &[&str]) -> serde_json::Value {
    json!({
        "id": id.to_string(), "owner": owner, "title": format!("Video {id}"),
        "manifest": hex(manifest), "thumbnail": "", "description": "", "hosts": hosts,
        "durationMs": 6000, "width": 640, "height": 360, "bytes": "5700", "read": 2, "published": 2000000000u32,
    })
}

/// Bob's video 7 at hosta: an init and three segments, the manifest that names them, and the record.
fn fixture() -> Fixture {
    broker::reset();
    rt::testing::set_now(NOW);
    USER.with(|u| *u.borrow_mut() = "alice");
    broker::login(plugin, "alice", "psitube", CHAIN_HEX);
    let init = vec![0x11u8; 700];
    let segments: Vec<Vec<u8>> = (0..3u8).map(|n| vec![0x20 + n; 1500 + 400 * n as usize]).collect();
    let parts: Vec<(&[u8], u32)> = segments.iter().map(|s| (&s[..], 2000u32)).collect();
    let manifest = core::VideoManifest { version: core::VERSION, renditions: vec![core::rendition("avc1.64001e,mp4a.40.2", 640, 360, &init, &parts)] };
    let packed = core::pack(&manifest).unwrap();
    let manifest_id = id_of(&packed);
    let other = vec![0x77u8; 900];
    NODE.with(|node| {
        let mut node = node.borrow_mut();
        *node = Node::default();
        for bytes in [&packed, &init, &other].into_iter().chain(&segments) {
            node.blocks.insert(("bob".into(), wire::cid_text(&id_of(bytes))), bytes.clone());
        }
    });
    RECORDS.with(|r| {
        let mut r = r.borrow_mut();
        r.clear();
        r.insert(7, record(7, "bob", &manifest_id, &["hosta"]));
    });
    FILE.with(|f| *f.borrow_mut() = None);
    FILES_ASKED.with(|f| f.borrow_mut().clear());
    Fixture { manifest, manifest_id, init, segments, other }
}

fn asked(what: &str) -> usize {
    NODE.with(|node| node.borrow().asked.iter().filter(|line| line.starts_with(what)).count())
}

/// THE FAULTS THIS CATCHES:
/// - bound 5: the membership test skipped (`names`), so a page could have
///   the plugin fetch any block the signed-in account may read at a host;
/// - bound 2: bytes that are not the block asked for handed to the page
///   (the check in `Store::read_block` removed);
/// - a playlist made from something other than the manifest the record names;
/// - a session opened for every block.
#[test]
fn a_page_is_handed_only_checked_blocks_that_the_checked_manifest_names() {
    let f = fixture();
    // Nothing is open before `play`.
    assert!(block(7, &id_of(&f.segments[0])).unwrap_err().contains("not open"));
    assert_eq!(asked("GET /read/"), 0);

    let playing = play(7).unwrap();
    assert_eq!(playing.playlist, core::playlist(&f.manifest, 0, ORIGIN).unwrap());
    assert_eq!((playing.host.as_str(), playing.domain.as_str(), playing.segments, playing.bytes), ("hosta", DOMAIN, 3, (1500 + 1900 + 2300) as u64));
    // The manifest was asked for at THE OWNER'S door in this app, by its id.
    assert_eq!(asked(&format!("GET /read/bob/psitube/{}", wire::cid_text(&f.manifest_id))), 1);

    // Each block the manifest names: its own bytes.
    assert_eq!(block(7, &id_of(&f.init)).unwrap(), f.init);
    for segment in &f.segments {
        assert_eq!(block(7, &id_of(segment)).unwrap(), *segment);
    }
    // ONE SESSION for all of it.
    assert_eq!(asked("POST /session"), 1);

    // BOUND 5. A block the host keeps and this account MAY read, which the manifest does not name: refused,
    // AND NEVER ASKED OF THE HOST. So is the manifest's own id, a file's id, and junk.
    let reads = asked("GET /read/");
    let mut file = id_of(&f.segments[0]);
    file[1] = 0x70;
    for stranger in [id_of(&f.other), f.manifest_id.clone(), file, vec![1, 2, 3], Vec::new()] {
        assert!(block(7, &stranger).unwrap_err().contains("not a block of this video"), "{stranger:?}");
    }
    assert_eq!(asked("GET /read/"), reads, "nothing the manifest does not name was asked for");
    // A video that was not played is not open, whatever its id.
    assert!(block(8, &id_of(&f.segments[0])).unwrap_err().contains("not open"));

    // BOUND 2. THE HOST LIES: for a segment's id it answers other bytes (another segment's, a prefix,
    // nothing). The page is handed an error and no bytes.
    let id = id_of(&f.segments[1]);
    for lie in [f.segments[2].clone(), f.segments[1][..100].to_vec(), Vec::new()] {
        NODE.with(|node| node.borrow_mut().lies.insert(wire::cid_text(&id), lie));
        assert!(block(7, &id).unwrap_err().contains("not the block asked for"));
    }
    NODE.with(|node| node.borrow_mut().lies.clear());
    assert_eq!(block(7, &id).unwrap(), f.segments[1], "and the true bytes again");

    // THE HOST FORGOT THE SESSION (it restarted; or the session's time ended there): that call fails, the
    // session is not used again, and the next call opens a new one.
    let sessions = asked("POST /session");
    NODE.with(|node| node.borrow_mut().restarts += 1);
    assert!(block(7, &id).is_err());
    assert_eq!(block(7, &id).unwrap(), f.segments[1]);
    assert_eq!(asked("POST /session"), sessions + 1);
}

/// THE FAULTS THIS CATCHES: a manifest taken without its id checked, or
/// one that is no manifest a page plays; a video opened for a person who
/// may not read it; a record's word about its host believed (the node at
/// the domain must BE the account the record names).
#[test]
fn a_video_opens_only_from_the_host_the_record_names_with_the_manifest_it_names() {
    let f = fixture();
    // The host answers ANOTHER video's manifest (a good one) for this id.
    let init = vec![0x31u8; 300];
    let seg = vec![0x32u8; 400];
    let another = core::pack(&core::VideoManifest { version: core::VERSION, renditions: vec![core::rendition("avc1.64001e", 320, 180, &init, &[(&seg[..], 1000)])] }).unwrap();
    NODE.with(|node| node.borrow_mut().lies.insert(wire::cid_text(&f.manifest_id), another));
    assert!(play(7).is_err());
    assert!(block(7, &id_of(&f.init)).unwrap_err().contains("not open"), "a video that did not open is not open");
    NODE.with(|node| node.borrow_mut().lies.clear());

    // A block that IS what its id names and is no manifest.
    RECORDS.with(|r| r.borrow_mut().insert(9, record(9, "bob", &id_of(&f.other), &["hosta"])));
    assert!(play(9).unwrap_err().contains("not a manifest"));

    // No such record (or not this account's to see); a manifest the host does not let this account read.
    assert!(play(8).unwrap_err().contains("no such video"));
    RECORDS.with(|r| r.borrow_mut().insert(10, record(10, "carol", &f.manifest_id, &["hosta"])));
    assert!(play(10).is_err(), "carol keeps no such block here");

    // THE RECORD NAMES hostb, which claims hosta's domain in the registry. The node there is hosta: nothing
    // is read from it for this video.
    RECORDS.with(|r| r.borrow_mut().insert(11, record(11, "bob", &f.manifest_id, &["hostb"])));
    let reads = asked("GET /read/");
    assert!(play(11).is_err());
    assert_eq!(asked("GET /read/"), reads);
    // No host, a host with no domain: refused; and after them a good one is used.
    RECORDS.with(|r| r.borrow_mut().insert(12, record(12, "bob", &f.manifest_id, &["nosuchhost", "nodomain"])));
    assert!(play(12).is_err());
    RECORDS.with(|r| r.borrow_mut().insert(13, record(13, "bob", &f.manifest_id, &["nosuchhost", "nodomain", "hostb", "hosta"])));
    assert_eq!(play(13).unwrap().host, "hosta");

    // An origin that is more than an origin (a playlist line could be bent with it).
    for bad in ["https://psitube.psinet.example/x", "javascript:alert(1)", "", "https://a b"] {
        assert!(call("play", psio::to_pssz(&(7u64, bad.to_string()))).is_err(), "{bad:?}");
    }

    // WHAT ONE PERSON OPENED IS NOT OPEN FOR THE NEXT who signs in on the page.
    play(7).unwrap();
    USER.with(|u| *u.borrow_mut() = "carol");
    broker::login(plugin, "carol", "psitube", CHAIN_HEX);
    let reads = asked("GET /read/");
    assert!(block(7, &id_of(&f.init)).unwrap_err().contains("not open"));
    assert_eq!(asked("GET /read/"), reads);
}

/// THE FAULTS THIS CATCHES: a pass asked for something other than the
/// video's manifest; a pass for a video that is not open; the pass's
/// text mangled on the way to the page.
/// WHERE A VIDEO IS KEPT is said from the record and the registry alone: no host is contacted to say it
/// (the page asks before the person has allowed the app to reach the host).
#[test]
fn where_a_video_is_kept_is_said_without_contacting_any_host() {
    use psitube_client_plugin::api::HostAt;
    let f = fixture();
    RECORDS.with(|r| r.borrow_mut().insert(8, record(8, "bob", &f.manifest_id, &["gone", "nodomain", "hosta"])));
    let kept = |video: u64| call("where_kept", psio::to_pssz(&(video,))).map(|bytes| psio::from_pssz::<Vec<HostAt>>(&bytes).unwrap());
    assert_eq!(kept(7).unwrap(), vec![HostAt { account: "hosta".into(), domain: DOMAIN.into() }]);
    // Of the hosts a record names, those that are registered and have a domain, in the record's order.
    assert_eq!(kept(8).unwrap(), vec![HostAt { account: "hosta".into(), domain: DOMAIN.into() }]);
    RECORDS.with(|r| r.borrow_mut().insert(10, record(10, "bob", &f.manifest_id, &["hostb", "hosta"])));
    RECORDS.with(|r| r.borrow_mut().insert(11, record(11, "bob", &f.manifest_id, &["gone"])));
    assert_eq!(kept(10).unwrap(), vec![HostAt { account: "hostb".into(), domain: DOMAIN.into() }, HostAt { account: "hosta".into(), domain: DOMAIN.into() }]);
    assert_eq!(kept(11).unwrap(), Vec::new(), "kept at no host that can be reached");
    assert!(kept(9).unwrap_err().contains("no such video"));
    assert_eq!(NODE.with(|node| node.borrow().asked.len()), 0, "the host was asked nothing");
    assert!(call_from("ipfs/view", "ipfs", "where_kept", psio::to_pssz(&(7u64,))).is_err());
}

#[test]
fn a_swarm_pass_is_asked_for_the_open_videos_manifest_and_handed_on_whole() {
    let f = fixture();
    let pass = |video: u64| call("swarm_pass", psio::to_pssz(&(video,))).map(|bytes| psio::from_pssz::<String>(&bytes).unwrap());
    assert!(pass(7).unwrap_err().contains("not open"));
    assert!(NODE.with(|node| node.borrow().passes.is_empty()));
    play(7).unwrap();
    let text = pass(7).unwrap();
    assert_eq!(NODE.with(|node| node.borrow().passes.clone()), vec![f.manifest_id.clone()]);
    // What the tracker will make of it: the host's pass for alice and this video, on this network.
    let key = wire::played::host_public(&HOST_SECRET).unwrap().to_vec();
    let opened = wire::swarm_pass_open(&text, NOW, &CHAIN, |host| (host == "hosta").then(|| key.clone())).unwrap();
    assert_eq!((opened.account.as_str(), opened.manifest), ("alice", f.manifest_id));
    // Each ask is a new pass.
    assert_ne!(pass(7).unwrap(), text);
}

/// THE FAULTS THIS CATCHES: the settings kept anywhere but the app's own
/// file in the account's files; a file of another name; bytes changed on
/// the way; an empty or oversized file written.
#[test]
fn the_settings_are_one_sealed_file_in_the_accounts_own_files() {
    fixture();
    let read = || psio::from_pssz::<Option<Vec<u8>>>(&call("settings_read", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(read(), None);
    let sealed: Vec<u8> = (0..200u8).collect();
    call("settings_write", psio::to_pssz(&(sealed.clone(),))).unwrap();
    assert_eq!(read(), Some(sealed.clone()));
    assert_eq!(FILES_ASKED.with(|f| f.borrow().clone()), ["read settings", "write settings 200", "read settings"]);
    assert!(call("settings_write", psio::to_pssz(&(Vec::<u8>::new(),))).is_err());
    assert!(call("settings_write", psio::to_pssz(&(vec![0u8; 4097],))).is_err());
    call("settings_write", psio::to_pssz(&(vec![1u8; 4096],))).unwrap();
    assert_eq!(FILES_ASKED.with(|f| f.borrow().len()), 4, "what was refused never reached Files");
}

/// THE FAULT THIS CATCHES: a call of the new ones left without the gate
/// (another app's page reading a video's blocks, asking for a pass in
/// the person's name, or reading and replacing the settings).
#[test]
fn only_psitubes_own_page_is_handed_blocks_passes_or_settings() {
    let f = fixture();
    play(7).unwrap();
    let (reads, passes) = (asked("GET /read/"), asked("POST /swarm-pass"));
    for (from, origin) in [("chat/view", "chat"), ("chat", "chat"), ("home/view", "home"), ("psitube", "psitube"), ("chat/view", "psitube")] {
        for (method, body) in [
            ("play", psio::to_pssz(&(7u64, ORIGIN.to_string()))),
            ("block", psio::to_pssz(&(7u64, id_of(&f.init)))),
            ("swarm_pass", psio::to_pssz(&(7u64,))),
            ("settings_read", psio::to_pssz(&())),
            ("settings_write", psio::to_pssz(&(vec![1u8; 10],))),
        ] {
            assert!(call_from(from, origin, method, body).unwrap_err().contains("PsiTube's own page only"), "{method} by {from} from {origin}");
        }
    }
    assert_eq!((asked("GET /read/"), asked("POST /swarm-pass")), (reads, passes));
    assert!(FILES_ASKED.with(|f| f.borrow().is_empty()));
}
