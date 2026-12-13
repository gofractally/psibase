//! FROM THE HOST'S DOOR TO THE TRACKER, ON A REAL NODE, IN ONE RUN.
//! Skipped unless `PSITUBE_LIVE` is set (it needs a chain, a node with
//! x-files unlocked and x-swarm installed, and two accounts whose key
//! roots were published from `LIVE_SEED`).
//!
//! WHAT IS REAL: the node (x-files' doors through `POST /v1/as`, the
//! tracker's socket over TLS), the registry's row and the chain id (given
//! by the runner as the chain has them), every signature and check, the
//! store's client, and THE PLUGIN ITSELF (`play`, `block`, `swarm_pass`
//! are called through its dispatcher).
//!
//! WHAT STANDS IN: the supervisor (the test broker: it answers the
//! registry's row, the accounts' key roots and the vault's signatures
//! from the seed); the way out (`curl` to the node's own socket, where a
//! plugin has `host::outside`); the video's RECORD (answered here: the
//! chain's PsiTube service is not the subject); and THE UPLOAD, which is
//! not built: the owner's blocks are stored by a walk of this file
//! through the store's own calls, with the manifest's block as the root.
//!
//! Environment: `LIVE_SOCKET` `LIVE_DOMAIN` `LIVE_PORT` `LIVE_CA`
//! `LIVE_CHAIN` (hex) `LIVE_HOST` `LIVE_HOST_KEY` (hex) `LIVE_SEED` (hex)
//! `LIVE_OWNER` `LIVE_VIEWER` `LIVE_STRANGER` `LIVE_BLOCKS` (a folder: a
//! manifest block and the blocks it names).

use hosts_client_api::Host as Row;
use key_roots_client_api::keys::{self, KIND_ENC, KIND_SIG};
use key_roots_client_api::{number_of, state as roots_state, Entry};
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::Result;
use psitube_client_plugin::api::Playing;
use psitube_core as core;
use serde_json::json;
use std::cell::RefCell;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};
use xfiles_client::store::{Moved, Outside, Store};
use xfiles_wire as wire;

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"))
}
fn bytes32(name: &str) -> [u8; 32] {
    wire::from_hex(&env(name).to_lowercase()).and_then(|b| b.try_into().ok()).unwrap_or_else(|| panic!("{name} is 32 bytes of hex"))
}
fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn id_of(bytes: &[u8]) -> Vec<u8> {
    wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(bytes))
}

thread_local! {
    static WHO: RefCell<String> = const { RefCell::new(String::new()) };
    static RECORD: RefCell<serde_json::Value> = const { RefCell::new(serde_json::Value::Null) };
    /// Every enveloped request that left, as "METHOD path".
    static LEFT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// What the walk stores.
    static BLOCKS: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}
fn who() -> String {
    WHO.with(|w| w.borrow().clone())
}
fn secrets() -> (keys::Xprv, keys::Xprv) {
    let (seed, chain, number) = (bytes32("LIVE_SEED"), bytes32("LIVE_CHAIN"), number_of(&who()).unwrap());
    (keys::root_private(&seed, &chain, number, KIND_ENC).unwrap(), keys::root_private(&seed, &chain, number, KIND_SIG).unwrap())
}

// ---- the owner's side: a plugin of this file, for the upload that is not built ----
mod walk {
    psibase_client_plugin::interface! {
        pub trait Api = "psitube.walk" {
            /// Stores the blocks, adopts them with the first as the root, lets anyone signed in read them.
            fn store(domain: String) -> u32;
            /// The host's pass for the signed-in account and a block it may read (`POST /v1/swarm-pass`).
            fn pass(domain: String, manifest: Vec<u8>) -> String;
        }
    }
}
struct Walk;
impl walk::ApiHandler for Walk {
    async fn store(&self, domain: String) -> Result<u32> {
        let blocks = BLOCKS.with(|b| b.borrow().clone());
        let mut store = Store::open(&domain, Outside).await?;
        let mut ids = Vec::new();
        for block in &blocks {
            ids.push(store.put(block).await?);
        }
        let shares = [wire::Share { read: wire::read::SIGNED_IN, readers: Vec::new(), cids: ids.clone() }];
        match store.move_root(&ids[0], blocks.iter().map(|b| b.len() as u64).sum(), 1, &ids, &[], &shares).await? {
            Moved::Taken(_) => Ok(ids.len() as u32),
            _ => Err(psibase_client_plugin::Error::new("the root was not taken")),
        }
    }
    async fn pass(&self, domain: String, manifest: Vec<u8>) -> Result<String> {
        Store::open(&domain, Outside).await?.swarm_pass(&manifest).await
    }
}
fn uploader(message: psibase_client_plugin::Incoming) -> psibase_client_plugin::LocalFuture<Result<Vec<u8>>> {
    Box::pin(async move { walk::api_dispatch(&Walk, &message.method, &message.body).await })
}
use psitube_client_plugin::__dispatcher as plugin;

/// One enveloped request to the node's `/v1/as` over its own socket, as `host::outside` sends it.
fn curl(host: &str, body: &[u8]) -> Vec<u8> {
    let asked: wire::Enveloped = psio::from_pssz(body).unwrap();
    LEFT.with(|l| l.borrow_mut().push(format!("{} {}", asked.method, asked.path)));
    let mut child = Command::new("curl")
        .args(["-s", "-m", "30", "-X", "POST", "--unix-socket", &env("LIVE_SOCKET")])
        .args(["-H", "Content-Type: application/octet-stream", "--data-binary", "@-", "-w", "%{stderr}%{http_code}"])
        .arg(format!("http://{host}/v1/as"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(body).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stderr).trim(), "200", "the node's /v1/as: {}", String::from_utf8_lossy(&out.stdout));
    out.stdout
}

fn call(to: psibase_client_plugin::rt::Dispatcher, method: &str, body: Vec<u8>) -> std::result::Result<Vec<u8>, String> {
    thread_local!(static NEXT: RefCell<u64> = const { RefCell::new(100) });
    let request = NEXT.with(|n| {
        *n.borrow_mut() += 1;
        *n.borrow()
    });
    broker::set_now(now_ms());
    rt::deliver(
        Envelope { instance: rt::instance(), request, from: "psitube/view".into(), origin: Some("psitube".into()), method: method.to_string(), body, ..Envelope::default() },
        to,
    );
    for _ in 0..100_000 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                return if envelope.method == OK { Ok(envelope.body) } else { Err(String::from_utf8_lossy(&envelope.body).to_string()) };
            }
            if envelope.in_reply_to.is_some() || envelope.request == 0 {
                continue;
            }
            let body = match (envelope.to.as_str(), envelope.method.as_str()) {
                ("hosts", "host") => {
                    let (account,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                    psio::to_pssz(&(account == env("LIVE_HOST")).then(|| Row {
                        account,
                        domains: vec![env("LIVE_DOMAIN")],
                        key: wire::from_hex(&env("LIVE_HOST_KEY").to_lowercase()).unwrap(),
                        ..Row::default()
                    }))
                }
                ("key-roots", "roots_of") => {
                    let (enc, sig) = secrets();
                    psio::to_pssz(&vec![Entry {
                        account: who(),
                        state: roots_state::ROOTS,
                        version: 1,
                        suite: keys::SUITE,
                        enc_root: enc.public().unwrap().encode().to_vec(),
                        sig_root: sig.public().unwrap().encode().to_vec(),
                    }])
                }
                (HOST, "app_sign") => {
                    let a: args::app_sign = psio::from_pssz(&envelope.body).unwrap();
                    let app = number_of("psitube").unwrap();
                    let scope = keys::Scope { chain_id: bytes32("LIVE_CHAIN"), account: number_of(&who()).unwrap(), app };
                    let secret = keys::app_private(&secrets().1, app).unwrap();
                    psio::to_pssz(&a.items.iter().map(|item| keys::sign_for(&secret, &scope, &item.context, item.digest.as_slice().try_into().unwrap()).unwrap().to_vec()).collect::<Vec<Vec<u8>>>())
                }
                (HOST, "table_get") => psio::to_pssz(&None::<Vec<u8>>),
                (HOST, "table_apply") => psio::to_pssz(&true),
                (HOST, "query") => psio::to_pssz(&json!({ "data": { "video": RECORD.with(|r| r.borrow().clone()) } }).to_string().into_bytes()),
                (HOST, "outside") => {
                    let a: args::outside = psio::from_pssz(&envelope.body).unwrap();
                    assert_eq!((a.request.path.as_str(), a.request.method.as_str()), ("/v1/as", "POST"));
                    psio::to_pssz(&psibase_client_plugin::host::OutsideResponse { status: 200, content_type: "application/octet-stream".into(), body: curl(&a.host, &a.request.body) })
                }
                (HOST, "subscribe") => continue,
                (to, method) => panic!("the plugin asked {to} for {method}"),
            };
            broker::set_now(now_ms());
            broker::reply(to, envelope.request, OK, body);
        }
    }
    panic!("no answer");
}

fn sign_in(to: psibase_client_plugin::rt::Dispatcher, account: &str) {
    WHO.with(|w| *w.borrow_mut() = account.to_string());
    broker::login(to, account, "psitube", &env("LIVE_CHAIN").to_lowercase());
}

/// The tracker's answer to a socket opened with `pass`, over TLS as a page opens it: the status of the upgrade.
fn tracker(pass: &str) -> String {
    let (domain, port) = (env("LIVE_DOMAIN"), env("LIVE_PORT"));
    let out = Command::new("curl")
        .args(["-s", "-m", "3", "--http1.1", "--cacert", &env("LIVE_CA"), "--resolve", &format!("x-swarm.{domain}:{port}:127.0.0.1")])
        .args(["-H", "Connection: Upgrade", "-H", "Upgrade: websocket", "-H", "Sec-WebSocket-Version: 13", "-H", "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ=="])
        .args(["-o", "/dev/null", "-w", "%{http_code}"])
        .arg(format!("https://x-swarm.{domain}:{port}/v1/socket?pass={pass}"))
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn a_video_from_the_hosts_door_to_the_tracker() {
    if std::env::var("PSITUBE_LIVE").is_err() {
        eprintln!("skipped: PSITUBE_LIVE is not set");
        return;
    }
    let (domain, owner, viewer, stranger) = (env("LIVE_DOMAIN"), env("LIVE_OWNER"), env("LIVE_VIEWER"), env("LIVE_STRANGER"));
    // The fixture: the one block that is a manifest, first; then every other file of the folder (the blocks it
    // names, and whatever else is there is stored too).
    let mut blocks: Vec<Vec<u8>> = std::fs::read_dir(env("LIVE_BLOCKS")).unwrap().map(|entry| std::fs::read(entry.unwrap().path()).unwrap()).collect();
    blocks.sort_by_key(|bytes| core::open(&id_of(bytes), bytes).is_err());
    let manifest = core::open(&id_of(&blocks[0]), &blocks[0]).expect("a manifest among the blocks");
    let manifest_id = id_of(&blocks[0]);
    let named: Vec<[u8; 36]> = core::named(&manifest.renditions[0]);
    // A block the owner keeps there too, readable alike, THAT THE MANIFEST DOES NOT NAME.
    let other = format!("not of the video {}", now_ms()).into_bytes();
    blocks.push(other.clone());
    BLOCKS.with(|b| *b.borrow_mut() = blocks.clone());

    // 1. THE OWNER stores the blocks at the host (the walk's stand-in for the upload).
    broker::reset();
    sign_in(uploader, &owner);
    let stored: u32 = psio::from_pssz(&call(uploader, "store", psio::to_pssz(&(domain.clone(),))).unwrap()).unwrap();
    println!("ok   the owner {owner} stored {stored} blocks at {domain} in the app psitube, anyone signed in may read them");
    // (For the walks that follow this one: two blocks of the owner's a signed-in account may read.)
    println!("ids  {} {}", hex(&manifest_id), hex(&named[0]));

    // 2. THE VIEWER plays it through the plugin.
    RECORD.with(|r| {
        *r.borrow_mut() = json!({
            "id": "7", "owner": owner, "title": "Live", "manifest": hex(&manifest_id), "thumbnail": "", "description": "",
            "hosts": [env("LIVE_HOST")], "durationMs": 60000, "width": 640, "height": 360, "bytes": "7000000", "read": 2, "published": 2000000000u32,
        })
    });
    sign_in(plugin, &viewer);
    LEFT.with(|l| l.borrow_mut().clear());
    let origin = format!("https://psitube.{domain}:{}", env("LIVE_PORT"));
    let playing: Playing = psio::from_pssz(&call(plugin, "play", psio::to_pssz(&(7u64, origin.clone()))).unwrap()).unwrap();
    assert_eq!(playing.playlist, core::playlist(&manifest, 0, &origin).unwrap());
    assert_eq!((playing.host, playing.domain.clone(), playing.segments as usize), (env("LIVE_HOST"), domain.clone(), named.len() - 1));
    println!("ok   the viewer {viewer} opened it: the playlist is the checked manifest's ({} segments, {} bytes)", playing.segments, playing.bytes);
    let mut bytes = 0usize;
    for id in &named {
        let block: Vec<u8> = psio::from_pssz(&call(plugin, "block", psio::to_pssz(&(7u64, id.to_vec()))).unwrap()).unwrap();
        assert_eq!(id_of(&block), id.to_vec());
        assert!(blocks.contains(&block));
        bytes += block.len();
    }
    let sessions = LEFT.with(|l| l.borrow().iter().filter(|line| *line == "POST /session").count());
    assert_eq!(sessions, 1);
    println!("ok   every block the manifest names came through the plugin from the host's read door, each the block its id names ({} blocks, {bytes} bytes, one session)", named.len());

    // Bound 5 at a real host: a block the host WOULD give this viewer is not asked for.
    let reads = LEFT.with(|l| l.borrow().len());
    let refused = call(plugin, "block", psio::to_pssz(&(7u64, id_of(&other)))).unwrap_err();
    assert!(refused.contains("not a block of this video"), "{refused}");
    assert_eq!(LEFT.with(|l| l.borrow().len()), reads);
    println!("ok   a block of the owner's that the manifest does not name: refused by the plugin, nothing asked of the host");

    // 3. THE PASS, from the host's door through the plugin to the tracker's socket.
    let pass: String = psio::from_pssz(&call(plugin, "swarm_pass", psio::to_pssz(&(7u64,))).unwrap()).unwrap();
    let key = wire::from_hex(&env("LIVE_HOST_KEY").to_lowercase()).unwrap();
    let opened = wire::swarm_pass_open(&pass, now_ms(), &bytes32("LIVE_CHAIN"), |host| (host == env("LIVE_HOST")).then(|| key.clone())).unwrap();
    assert_eq!((opened.account.as_str(), opened.charged.as_str(), &opened.manifest), (viewer.as_str(), viewer.as_str(), &manifest_id));
    println!("ok   the host's door gave a pass for {viewer} and this video's manifest, on this network");
    assert_eq!(tracker(&pass), "101");
    println!("ok   the tracker admitted a socket with that pass (101), over TLS");
    assert_eq!(tracker(&pass), "403");
    println!("ok   the same pass a second time: refused (403)");

    // 4. ANOTHER PERSON ON THE SAME PAGE. (Not walked here: a reader the owner did not list. The door's own
    // test has that, `a_swarm_pass_is_given_only_for_a_block_the_asker_may_read`.)
    sign_in(plugin, &stranger);
    assert!(call(plugin, "block", psio::to_pssz(&(7u64, named[0].to_vec()))).unwrap_err().contains("not open"));
    println!("ok   what the viewer opened is not open for {stranger}, who signed in after");
}

/// ONE REAL PASS, FOR THE WALKS THAT ARE NOT RUST (`ui/test/real.mjs`, `XSwarm/live/tracker.mjs`): nobody has the
/// host's key but the node's vault, so a walk that needs a pass asks the host's door as a viewer does, with that
/// account's session, through the store's client. `PSITUBE_PASS`: the block's id in hex; `LIVE_VIEWER`: the account
/// (its key roots published from `LIVE_SEED`). Prints `PASS <the pass>`, or `REFUSED <the door's words>`.
#[test]
fn a_pass_for_a_walk() {
    let Ok(block) = std::env::var("PSITUBE_PASS") else {
        eprintln!("skipped: PSITUBE_PASS is not set");
        return;
    };
    broker::reset();
    sign_in(uploader, &env("LIVE_VIEWER"));
    match call(uploader, "pass", psio::to_pssz(&(env("LIVE_DOMAIN"), wire::from_hex(&block.to_lowercase()).expect("an id in hex")))) {
        Ok(body) => println!("PASS {}", psio::from_pssz::<String>(&body).unwrap()),
        Err(words) => println!("REFUSED {}", words.replace('\n', " ")),
    }
}
