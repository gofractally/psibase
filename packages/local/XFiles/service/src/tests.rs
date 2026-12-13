//! x-files on a simulated node, asked over HTTP as a client asks it, with
//! a vault of the test's own for the accounts' keys.
#![allow(non_snake_case)]

use psibase::*;
use psibase_app_keys as keys;
use xfiles_wire as wire;

const HOSTA: AccountNumber = account!("hosta");
const HOSTB: AccountNumber = account!("hostb");
const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");
const CAROL: AccountNumber = account!("carol");
const DOMAIN: &str = "psibase.io";
const APP: &str = "ipfs";

struct Vault {
    chain_id: [u8; 32],
}

impl Vault {
    fn seed(account: AccountNumber) -> [u8; 32] {
        [(account.value % 251) as u8 + 1; 32]
    }
    fn roots(&self, account: AccountNumber) -> (Vec<u8>, Vec<u8>) {
        let root = |kind| keys::root_private(&Self::seed(account), &self.chain_id, account.value, kind).unwrap().public().unwrap().encode().to_vec();
        (root(keys::KIND_ENC), root(keys::KIND_SIG))
    }
    fn scope(&self, account: AccountNumber, app: &str) -> keys::Scope {
        keys::Scope { chain_id: self.chain_id, account: account.value, app: wire::number_of(app).unwrap() }
    }
    fn sign(&self, account: AccountNumber, app: &str, context: &[u8], digest: &[u8; 32]) -> Vec<u8> {
        let root = keys::root_private(&Self::seed(account), &self.chain_id, account.value, keys::KIND_SIG).unwrap();
        let secret = keys::app_private(&root, wire::number_of(app).unwrap()).unwrap();
        keys::sign_for(&secret, &self.scope(account, app), context, digest).unwrap().to_vec()
    }
    fn sig_key(&self, account: AccountNumber, app: &str) -> [u8; 33] {
        let root = keys::root_private(&Self::seed(account), &self.chain_id, account.value, keys::KIND_SIG).unwrap();
        keys::app_public(&root.public().unwrap(), wire::number_of(app).unwrap()).unwrap()
    }
}

fn ask(chain: &Chain, host: &str, method: &str, target: &str, body: Vec<u8>, token: &[u8]) -> HttpReply {
    let mut headers = Vec::new();
    if !token.is_empty() {
        headers.push(HttpHeader::new("Authorization", &format!("Bearer {}", wire::hex(token))));
    }
    chain.http(&HttpRequest { host: host.into(), method: method.into(), target: target.to_string().into(), contentType: "application/octet-stream".into(), headers, body: body.into() }).unwrap()
}

const AT: &str = "x-files.psibase.io";

fn says(reply: &HttpReply) -> String {
    String::from_utf8_lossy(&reply.body).to_string()
}

fn now_ms(chain: &Chain) -> u64 {
    let status = chain.kv_get::<StatusRow, _>(StatusRow::DB, &status_key()).unwrap().unwrap();
    (status.current.time.ticks() / 1000) as u64
}

/// A chain with the host registered at psibase.io, this node configured
/// as it, and its key published. Returns the vault and the host's key.
fn host(chain: &mut Chain) -> (Vault, Vec<u8>) {
    // x-files is not one of a node's default services: its owner installs it.
    chain.install_local(&["XFiles"]);
    // The service reads the wall clock and refuses when the head block is
    // old, so the simulated chain is brought to now.
    let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_micros() as i64;
    chain.start_block_at(TimePointUSec::from_ticks(wall));
    for who in [HOSTA, HOSTB, ALICE, BOB, CAROL] {
        chain.new_account(who).unwrap();
    }
    let status = chain.kv_get::<StatusRow, _>(StatusRow::DB, &status_key()).unwrap().unwrap();
    let mut chain_id = [0u8; 32];
    chain_id.copy_from_slice(status.chainId.as_ref());
    let vault = Vault { chain_id };

    hosts::Wrapper::push_from(chain, HOSTA).register(1, 2, 3_000, 4).get().unwrap();
    hosts::Wrapper::push_from(chain, HOSTA).addDomain(DOMAIN.into()).get().unwrap();
    hosts::Wrapper::push_from(chain, HOSTB).register(1, 2, 3, 4).get().unwrap();
    for who in [ALICE, BOB] {
        let (enc, sig) = vault.roots(who);
        key_roots::Wrapper::push_from(chain, who).set(0, keys::SUITE, enc, sig).get().unwrap();
    }
    chain.start_block();

    // Before the node's owner says which account it is: nobody.
    let who: wire::WhoAmI = psio::from_pssz(&ask(chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    assert_eq!((who.account.as_str(), who.key.len()), ("", 0));
    // Only the node's administrator sets it. In the tester every request
    // arrives on the node's own socket, so the stranger here is one a proxy
    // on that socket forwards from another address.
    let refused = chain.http(&HttpRequest { host: AT.into(), method: "POST".into(), target: "/config".to_string().into(), contentType: "application/json".into(), headers: vec![HttpHeader::new("Forwarded", "for=203.0.113.9")], body: br#"{"account":"hosta"}"#.to_vec().into() }).unwrap();
    assert!(refused.status == 401 || refused.status == 403, "config from outside: {} {}", refused.status, says(&refused));
    let set = ask(chain, "x-files.\0", "POST", "/config", br#"{"account":"hosta"}"#.to_vec(), &[]);
    assert_eq!(set.status, 200, "{}", says(&set));
    let config: serde_json::Value = serde_json::from_slice(&set.body).unwrap();
    let key = wire::from_hex(config["key"].as_str().unwrap()).unwrap();
    assert_eq!(key.len(), 33);
    // Set again: the same key.
    let again: serde_json::Value = serde_json::from_slice(&ask(chain, "x-files.\0", "POST", "/config", br#"{"account":"hosta"}"#.to_vec(), &[]).body).unwrap();
    assert_eq!(again["key"], config["key"]);
    hosts::Wrapper::push_from(chain, HOSTA).setKey(key.clone()).get().unwrap();
    chain.start_block();
    (vault, key)
}

fn challenge(chain: &Chain, key: &[u8], nonce: u8) -> wire::ChallengeAnswer {
    let nonce = vec![nonce; 32];
    let reply = ask(chain, AT, "POST", "/challenge", psio::to_pssz(&wire::Challenge { nonce: nonce.clone(), domain: DOMAIN.into() }), &[]);
    assert_eq!(reply.status, 200, "{}", says(&reply));
    let answer: wire::ChallengeAnswer = psio::from_pssz(&reply.body).unwrap();
    // The key is the one ON CHAIN (the caller read it there).
    assert_eq!(wire::check_challenge(&answer, "hosta", DOMAIN, key, &nonce, now_ms(chain)), Ok(()));
    answer
}

fn statement(chain: &Chain, vault: &Vault, account: AccountNumber, answer: &wire::ChallengeAnswer) -> wire::SessionRequest {
    let session = wire::Session { host: "hosta".into(), domain: DOMAIN.into(), account: account.to_string(), app: APP.into(), expires_ms: now_ms(chain) + 30 * 60 * 1000, host_nonce: answer.signed.host_nonce.clone() };
    let signature = vault.sign(account, APP, wire::context::SESSION, &wire::session_digest(&session));
    wire::SessionRequest { session, signature }
}

fn open(chain: &Chain, vault: &Vault, key: &[u8], account: AccountNumber, nonce: u8) -> Vec<u8> {
    let answer = challenge(chain, key, nonce);
    let reply = ask(chain, AT, "POST", "/session", psio::to_pssz(&statement(chain, vault, account, &answer)), &[]);
    assert_eq!(reply.status, 200, "{}", says(&reply));
    let session: wire::SessionAnswer = psio::from_pssz(&reply.body).unwrap();
    assert!(session.block > 0 && session.roots_version == 1);
    session.token
}

fn cid(bytes: &[u8]) -> String {
    wire::cid_text(&wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(bytes)))
}

#[psibase::test_case(packages("Hosts", "KeyRoots"))]
fn who_this_node_is(mut chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (_vault, key) = host(&mut chain);
    let who: wire::WhoAmI = psio::from_pssz(&ask(&chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    assert_eq!((who.account.as_str(), who.domains.clone(), who.key.clone(), who.version), ("hosta", vec![DOMAIN.to_string()], key.clone(), wire::VERSION));
    assert!(who.block > 0);

    let ping = ask(&chain, AT, "GET", "/ping", vec![], &[]);
    assert_eq!((ping.status, ping.body.len()), (200, 0));
    assert!(ping.headers.iter().any(|h| h.matches("Cache-Control") && h.value.to_str() == Ok("no-store")));
    assert!(ping.headers.iter().any(|h| h.matches("Access-Control-Allow-Origin")));

    // The same record as JSON, for a page that only shows it.
    let json = chain.http(&HttpRequest { host: AT.into(), method: "GET".into(), target: "/whoami".to_string().into(), contentType: String::new(), headers: vec![HttpHeader::new("Accept", "application/json")], body: Vec::new().into() }).unwrap();
    let shown: serde_json::Value = serde_json::from_slice(&json.body).unwrap();
    assert_eq!((json.contentType.as_str(), shown["account"].as_str(), shown["domains"][0].as_str(), shown["key"].as_str().map(str::to_lowercase)), ("application/json", Some("hosta"), Some(DOMAIN), Some(wire::hex(&key))), "{}", says(&json));

    challenge(&chain, &key, 1);
    // It answers only for the domain the request came to, and only for a domain its account registered.
    let other = ask(&chain, AT, "POST", "/challenge", psio::to_pssz(&wire::Challenge { nonce: vec![1; 32], domain: "other.example".into() }), &[]);
    assert_eq!(other.status, 400, "{}", says(&other));
    let unclaimed = ask(&chain, "x-files.other.example", "POST", "/challenge", psio::to_pssz(&wire::Challenge { nonce: vec![1; 32], domain: "other.example".into() }), &[]);
    // (A name the node is not served under never reaches x-files: the node sends it to its own name.)
    assert!(matches!(unclaimed.status, 302 | 403 | 404), "{} {}", unclaimed.status, says(&unclaimed));
    let short = ask(&chain, AT, "POST", "/challenge", psio::to_pssz(&wire::Challenge { nonce: vec![1; 8], domain: DOMAIN.into() }), &[]);
    assert_eq!(short.status, 400);

    // A HOST WHOSE KEY ON CHAIN IS ANOTHER'S is not verified: the check is against the chain's row.
    let (_, stranger) = (0, wire::host_public(&[9u8; 32]).unwrap());
    let nonce = vec![2u8; 32];
    let answer: wire::ChallengeAnswer = psio::from_pssz(&ask(&chain, AT, "POST", "/challenge", psio::to_pssz(&wire::Challenge { nonce: nonce.clone(), domain: DOMAIN.into() }), &[]).body).unwrap();
    assert!(wire::check_challenge(&answer, "hosta", DOMAIN, &stranger, &nonce, now_ms(&chain)).is_err());
    // ...and a row of ANOTHER ACCOUNT that claims the domain does not make this node that account.
    assert!(wire::check_challenge(&answer, "hostb", DOMAIN, &key, &nonce, now_ms(&chain)).unwrap_err().contains("another account"));
    Ok(())
}

#[psibase::test_case(packages("Hosts", "KeyRoots"))]
fn sessions(mut chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (vault, key) = host(&mut chain);
    for door in ["/stats", "/blocks", "/root", "/block/bafkreiegmxeeukxvay443upqezhyjl33gocbbvrm2yjqbg3wv73yifbkei"] {
        assert_eq!(ask(&chain, AT, "GET", door, vec![], &[]).status, 401, "{door} without a session");
        assert_eq!(ask(&chain, AT, "GET", door, vec![], &[7u8; 32]).status, 401, "{door} with a token nobody was given");
    }

    let answer = challenge(&chain, &key, 1);
    let request = statement(&chain, &vault, ALICE, &answer);
    let taken = ask(&chain, AT, "POST", "/session", psio::to_pssz(&request), &[]);
    assert_eq!(taken.status, 200, "{}", says(&taken));
    let token = psio::from_pssz::<wire::SessionAnswer>(&taken.body).unwrap().token;
    assert_eq!(ask(&chain, AT, "GET", "/stats", vec![], &token).status, 200);

    // THE SAME STATEMENT AGAIN: its nonce is spent.
    let replayed = ask(&chain, AT, "POST", "/session", psio::to_pssz(&request), &[]);
    assert_eq!(replayed.status, 403);
    assert!(says(&replayed).contains("used already"), "{}", says(&replayed));

    // A nonce this node never issued.
    let mut made_up = statement(&chain, &vault, ALICE, &answer);
    made_up.session.host_nonce = vec![9; 16];
    made_up.signature = vault.sign(ALICE, APP, wire::context::SESSION, &wire::session_digest(&made_up.session));
    assert_eq!(ask(&chain, AT, "POST", "/session", psio::to_pssz(&made_up), &[]).status, 403);

    // A STATEMENT MADE FOR ANOTHER HOST (hostb, or this account at another domain), with a good nonce of this one.
    for (host, domain) in [("hostb", DOMAIN), ("hosta", "b.example")] {
        let fresh = challenge(&chain, &key, 3);
        let mut other = statement(&chain, &vault, ALICE, &fresh);
        other.session.host = host.into();
        other.session.domain = domain.into();
        other.signature = vault.sign(ALICE, APP, wire::context::SESSION, &wire::session_digest(&other.session));
        let reply = ask(&chain, AT, "POST", "/session", psio::to_pssz(&other), &[]);
        assert_eq!(reply.status, 403);
        assert!(says(&reply).contains("another host"), "{}", says(&reply));
    }

    // Expired; signed by another account; signed by the account's key in another app; an account with no roots.
    let fresh = challenge(&chain, &key, 4);
    let mut expired = statement(&chain, &vault, ALICE, &fresh);
    expired.session.expires_ms = now_ms(&chain) - 60_000; // the chain here runs a few seconds ahead of the node's clock
    expired.signature = vault.sign(ALICE, APP, wire::context::SESSION, &wire::session_digest(&expired.session));
    assert!(says(&ask(&chain, AT, "POST", "/session", psio::to_pssz(&expired), &[])).contains("expired"));
    let mut forged = statement(&chain, &vault, ALICE, &fresh);
    forged.signature = vault.sign(BOB, APP, wire::context::SESSION, &wire::session_digest(&forged.session));
    assert!(says(&ask(&chain, AT, "POST", "/session", psio::to_pssz(&forged), &[])).contains("not signed"));
    let mut other_app = statement(&chain, &vault, ALICE, &fresh);
    other_app.signature = vault.sign(ALICE, "chat", wire::context::SESSION, &wire::session_digest(&other_app.session));
    assert!(says(&ask(&chain, AT, "POST", "/session", psio::to_pssz(&other_app), &[])).contains("not signed"));
    let rootless = statement(&chain, &vault, CAROL, &fresh);
    let reply = ask(&chain, AT, "POST", "/session", psio::to_pssz(&rootless), &[]);
    assert_eq!(reply.status, 403);
    assert!(says(&reply).contains("no key roots"), "{}", says(&reply));
    // (None of those spent the nonce: the good statement still opens.)
    assert_eq!(ask(&chain, AT, "POST", "/session", psio::to_pssz(&statement(&chain, &vault, ALICE, &fresh)), &[]).status, 200);

    // A session ends with its statement. The node goes by its own clock,
    // which a test cannot move: so a statement good for a second and a half,
    // and a wait.
    let wall = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let brief = challenge(&chain, &key, 5);
    let mut short = statement(&chain, &vault, BOB, &brief);
    short.session.expires_ms = wall() + 1_500;
    short.signature = vault.sign(BOB, APP, wire::context::SESSION, &wire::session_digest(&short.session));
    let opened = ask(&chain, AT, "POST", "/session", psio::to_pssz(&short), &[]);
    assert_eq!(opened.status, 200, "{}", says(&opened));
    let short_token = psio::from_pssz::<wire::SessionAnswer>(&opened.body).unwrap().token;
    assert_eq!(ask(&chain, AT, "GET", "/stats", vec![], &short_token).status, 200);
    while wall() < short.session.expires_ms + 200 {}
    assert_eq!(ask(&chain, AT, "GET", "/stats", vec![], &short_token).status, 401);
    Ok(())
}

#[psibase::test_case(packages("Hosts", "KeyRoots"))]
fn blocks_and_roots(mut chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (vault, key) = host(&mut chain);
    let alice = open(&chain, &vault, &key, ALICE, 1);
    let bob = open(&chain, &vault, &key, BOB, 2);
    let one = b"sealed bytes, as far as a host can tell".to_vec();
    let two = vec![0xabu8; 70_000];

    // Stored by content id; the bytes must be the id's.
    assert_eq!(ask(&chain, AT, "POST", &format!("/block/{}", cid(&one)), one.clone(), &alice).status, 201);
    assert_eq!(ask(&chain, AT, "POST", &format!("/block/{}", cid(&one)), one.clone(), &alice).status, 200);
    assert_eq!(ask(&chain, AT, "POST", &format!("/block/{}", cid(&one)), two.clone(), &alice).status, 400);
    assert_eq!(ask(&chain, AT, "POST", "/block/not-an-id", one.clone(), &alice).status, 400);
    assert_eq!(ask(&chain, AT, "POST", &format!("/block/{}", cid(&two)), two.clone(), &alice).status, 201);
    let big = vec![1u8; wire::MAX_BLOCK + 1];
    assert_eq!(ask(&chain, AT, "POST", &format!("/block/{}", cid(&big)), big, &alice).status, 413);

    // ONLY THE OWNER READS IT.
    let got = ask(&chain, AT, "GET", &format!("/block/{}", cid(&one)), vec![], &alice);
    assert_eq!(got.status, 200);
    assert!(got.body.len() == one.len() || got.headers.iter().any(|h| h.matches("X-Psibase-Send-File")), "the block, or the node told to send it");
    assert_eq!(ask(&chain, AT, "GET", &format!("/block/{}", cid(&one)), vec![], &bob).status, 404);
    assert_eq!(ask(&chain, AT, "GET", &format!("/block/{}", cid(&one)), vec![], &[]).status, 401);

    let list: wire::BlockList = psio::from_pssz(&ask(&chain, AT, "GET", "/blocks", vec![], &alice).body).unwrap();
    let mut sizes: Vec<u32> = list.blocks.iter().map(|b| b.size).collect();
    sizes.sort();
    assert_eq!((sizes, list.more), (vec![one.len() as u32, 70_000], false));
    assert!(psio::from_pssz::<wire::BlockList>(&ask(&chain, AT, "GET", "/blocks", vec![], &bob).body).unwrap().blocks.is_empty());

    // The same bytes stored by two accounts are one file; it stays while either keeps it.
    assert_eq!(ask(&chain, AT, "POST", &format!("/block/{}", cid(&one)), one.clone(), &bob).status, 201);
    assert_eq!(ask(&chain, AT, "POST", &format!("/delete/{}", cid(&one)), vec![], &alice).status, 200);
    assert_eq!(ask(&chain, AT, "POST", &format!("/delete/{}", cid(&one)), vec![], &alice).status, 404);
    assert_eq!(ask(&chain, AT, "GET", &format!("/block/{}", cid(&one)), vec![], &alice).status, 404);
    assert_eq!(ask(&chain, AT, "GET", &format!("/block/{}", cid(&one)), vec![], &bob).status, 200);
    assert_eq!(ask(&chain, AT, "POST", &format!("/block/{}", cid(&one)), one.clone(), &alice).status, 201);

    // THE ROOT: signed by the account, counter-signed by the host with the key on chain.
    let sig_key = vault.sig_key(ALICE, APP);
    let update = |sequence: u64, previous: [u8; 32], root_bytes: &[u8]| {
        let root = wire::Root { account: "alice".into(), app: APP.into(), host: "hosta".into(), domain: DOMAIN.into(), root: wire::cid_from_text(&cid(root_bytes)).unwrap(), sequence, bytes: 70_039, files: 2, time_ms: now_ms(&chain), previous: previous.to_vec() };
        let signature = vault.sign(ALICE, APP, wire::context::ROOT, &wire::root_digest(&root));
        wire::RootUpdate { root, signature }
    };
    assert_eq!(ask(&chain, AT, "GET", "/root", vec![], &alice).status, 404);
    let unknown = update(1, [0; 32], b"a block that was never stored");
    assert_eq!(ask(&chain, AT, "POST", "/root", psio::to_pssz(&unknown), &alice).status, 409);
    let first = update(1, [0; 32], &one);
    let reply = ask(&chain, AT, "POST", "/root", psio::to_pssz(&first), &alice);
    assert_eq!(reply.status, 200, "{}", says(&reply));
    let ack: wire::RootAck = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(wire::check_ack(&ack, &first, &key), Ok(()));
    assert_eq!(ack.host_bytes, one.len() as u64 + 70_000);

    // Replayed, skipped, another account's session, a signature that is not the account's.
    assert_eq!(ask(&chain, AT, "POST", "/root", psio::to_pssz(&first), &alice).status, 409);
    assert_eq!(ask(&chain, AT, "POST", "/root", psio::to_pssz(&update(3, wire::root_digest(&first.root), &two)), &alice).status, 409);
    assert_eq!(ask(&chain, AT, "POST", "/root", psio::to_pssz(&update(2, wire::root_digest(&first.root), &one)), &bob).status, 409);
    let mut forged = update(2, wire::root_digest(&first.root), &two);
    forged.signature = vault.sign(BOB, APP, wire::context::ROOT, &wire::root_digest(&forged.root));
    assert_eq!(ask(&chain, AT, "POST", "/root", psio::to_pssz(&forged), &alice).status, 409);

    chain.start_block();
    let second = update(2, wire::root_digest(&first.root), &two);
    let reply = ask(&chain, AT, "POST", "/root", psio::to_pssz(&second), &alice);
    assert_eq!(reply.status, 200, "{}", says(&reply));
    let stored: wire::RootAck = psio::from_pssz(&ask(&chain, AT, "GET", "/root", vec![], &alice).body).unwrap();
    assert_eq!(wire::check_stored_root(&stored, "hosta", DOMAIN, "alice", APP, &vault.chain_id, &sig_key, &key), Ok(()));
    assert_eq!(stored.root.sequence, 2);

    // What the account keeps and uses, and the host's prices from its row on chain.
    let stats: wire::Stats = psio::from_pssz(&ask(&chain, AT, "GET", "/stats", vec![], &alice).body).unwrap();
    assert_eq!((stats.account.as_str(), stats.app.as_str(), stats.bytes, stats.blocks, stats.files), ("alice", APP, one.len() as u64 + 70_000, 2, 2));
    assert_eq!((stats.storage_price, stats.net_price, stats.cpu_price, stats.credit_limit), (3_000, 2, 1, 4));
    assert_eq!(stats.root.as_ref().map(|a| a.root.sequence), Some(2));
    assert!(stats.bytes_in >= (one.len() * 2 + 70_000) as u64 && stats.bytes_out == one.len() as u64 && stats.requests > 5, "{stats:?}");
    assert!(stats.period > 202000 && stats.block > 0);
    let his: wire::Stats = psio::from_pssz(&ask(&chain, AT, "GET", "/stats", vec![], &bob).body).unwrap();
    assert_eq!((his.bytes, his.blocks, his.root.is_none()), (one.len() as u64, 1, true));

    // The node's owner sets what one account may keep.
    let set = ask(&chain, "x-files.\0", "POST", "/config", br#"{"account":"hosta","quota":100000}"#.to_vec(), &[]);
    assert_eq!(set.status, 200);
    let more = vec![3u8; 40_000];
    let reply = ask(&chain, AT, "POST", &format!("/block/{}", cid(&more)), more.clone(), &alice);
    assert_eq!(reply.status, 507, "{}", says(&reply));
    assert_eq!(ask(&chain, AT, "POST", &format!("/block/{}", cid(&more)), more, &bob).status, 201);
    Ok(())
}

/// A node whose head block is old says so in a word the Files app can show
/// in its own ("this host is catching up with the network"), not as a
/// failure of the person's.
#[psibase::test_case(packages("Hosts", "KeyRoots"))]
fn a_node_behind_the_network_says_so(mut chain: psibase::Chain) -> Result<(), psibase::Error> {
    chain.install_local(&["XFiles"]);
    chain.new_account(HOSTA).unwrap();
    chain.start_block();
    let state = |reply: &HttpReply| reply.headers.iter().find(|h| h.matches("X-Files-State")).map(|h| h.value.to_str().unwrap().to_string());
    let ask_challenge = |chain: &Chain| ask(chain, AT, "POST", "/challenge", psio::to_pssz(&wire::Challenge { nonce: vec![1; 32], domain: DOMAIN.into() }), &[]);
    // Nobody has said which host this node is.
    let reply = ask_challenge(&chain);
    assert_eq!((reply.status, state(&reply).as_deref()), (503, Some(wire::state::NOT_SET_UP)));
    assert_eq!(ask(&chain, "x-files.\0", "POST", "/config", br#"{"account":"hosta"}"#.to_vec(), &[]).status, 200);
    // The simulated chain's clock is years behind the node's.
    let reply = ask_challenge(&chain);
    assert_eq!((reply.status, state(&reply).as_deref()), (503, Some(wire::state::CATCHING_UP)), "{}", says(&reply));
    assert!(says(&reply).contains("catching up"));
    assert!(reply.headers.iter().any(|h| h.matches("Retry-After")));
    Ok(())
}
