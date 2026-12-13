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
/// The host's key, as its operator holds it (never in a row of the node).
const HOST_SECRET: [u8; 32] = [0x5a; 32];

struct Vault {
    chain_id: [u8; 32],
}

impl Vault {
    fn seed(account: AccountNumber) -> [u8; 32] {
        [(account.value % 251) as u8 + 1; 32]
    }
    fn roots(&self, account: AccountNumber) -> (Vec<u8>, Vec<u8>) {
        let root = |kind| {
            keys::root_private(&Self::seed(account), &self.chain_id, account.value, kind)
                .unwrap()
                .public()
                .unwrap()
                .encode()
                .to_vec()
        };
        (root(keys::KIND_ENC), root(keys::KIND_SIG))
    }
    fn scope(&self, account: AccountNumber, app: &str) -> keys::Scope {
        keys::Scope {
            chain_id: self.chain_id,
            account: account.value,
            app: wire::number_of(app).unwrap(),
        }
    }
    fn sign(
        &self,
        account: AccountNumber,
        app: &str,
        context: &[u8],
        digest: &[u8; 32],
    ) -> Vec<u8> {
        let root = keys::root_private(
            &Self::seed(account),
            &self.chain_id,
            account.value,
            keys::KIND_SIG,
        )
        .unwrap();
        let secret = keys::app_private(&root, wire::number_of(app).unwrap()).unwrap();
        keys::sign_for(&secret, &self.scope(account, app), context, digest)
            .unwrap()
            .to_vec()
    }
    fn sig_key(&self, account: AccountNumber, app: &str) -> [u8; 33] {
        let root = keys::root_private(
            &Self::seed(account),
            &self.chain_id,
            account.value,
            keys::KIND_SIG,
        )
        .unwrap();
        keys::app_public(&root.public().unwrap(), wire::number_of(app).unwrap()).unwrap()
    }
}

fn operators(target: &str) -> bool {
    ["/config", "/unlock", "/lock", "/relay-usage", "/grace"]
        .iter()
        .any(|door| target.starts_with(door))
}

/// A door as a client asks it: under `/v1`, but for the node's owner's two.
fn door(target: &str) -> String {
    if operators(target) {
        target.to_string()
    } else {
        format!("{}{target}", wire::PATH)
    }
}

fn ask(
    chain: &Chain,
    host: &str,
    method: &str,
    target: &str,
    body: Vec<u8>,
    token: &[u8],
) -> HttpReply {
    ask_with(chain, host, method, target, body, token, &[])
}

fn ask_with(
    chain: &Chain,
    host: &str,
    method: &str,
    target: &str,
    body: Vec<u8>,
    token: &[u8],
    more: &[(&str, &str)],
) -> HttpReply {
    let mut headers: Vec<HttpHeader> = more
        .iter()
        .map(|(name, value)| HttpHeader::new(name, value))
        .collect();
    if !token.is_empty() {
        headers.push(HttpHeader::new(
            "Authorization",
            &format!("Bearer {}", wire::hex(token)),
        ));
    }
    chain
        .http(&HttpRequest {
            host: host.into(),
            method: method.into(),
            target: door(target).into(),
            contentType: if operators(target) {
                "application/json"
            } else {
                "application/octet-stream"
            }
            .into(),
            headers,
            body: body.into(),
        })
        .unwrap()
}

fn header(reply: &HttpReply, name: &str) -> Option<String> {
    reply
        .headers
        .iter()
        .find(|h| h.matches(name))
        .map(|h| h.value.to_str().unwrap().to_string())
}

const AT: &str = "x-files.psibase.io";

fn says(reply: &HttpReply) -> String {
    String::from_utf8_lossy(&reply.body).to_string()
}

fn now_ms(chain: &Chain) -> u64 {
    let status = chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap();
    (status.current.time.ticks() / 1000) as u64
}

/// A chain with the host registered at psibase.io, this node configured
/// as it, and its key published. Returns the vault and the host's key.
fn host(chain: &mut Chain) -> (Vault, Vec<u8>) {
    // x-files is not one of a node's default services: its owner installs it.
    chain.install_local(&["XFiles"]);
    // The service reads the wall clock and refuses when the head block is
    // old, so the simulated chain is brought to now.
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_micros() as i64;
    chain.start_block_at(TimePointUSec::from_ticks(wall));
    for who in [HOSTA, HOSTB, ALICE, BOB, CAROL] {
        chain.new_account(who).unwrap();
    }
    let status = chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap();
    let mut chain_id = [0u8; 32];
    chain_id.copy_from_slice(status.chainId.as_ref());
    let vault = Vault { chain_id };

    hosts::Wrapper::push_from(chain, HOSTA)
        .register(1, 2, 3_000, 4)
        .get()
        .unwrap();
    hosts::Wrapper::push_from(chain, HOSTA)
        .addDomain(DOMAIN.into())
        .get()
        .unwrap();
    hosts::Wrapper::push_from(chain, HOSTB)
        .register(1, 2, 3, 4)
        .get()
        .unwrap();
    for who in [ALICE, BOB] {
        let (enc, sig) = vault.roots(who);
        key_roots::Wrapper::push_from(chain, who)
            .set(0, keys::SUITE, enc, sig)
            .get()
            .unwrap();
    }
    chain.start_block();

    // Before the node's owner says which account it is: nobody.
    let who: wire::WhoAmI =
        psio::from_pssz(&ask(chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    assert_eq!((who.account.as_str(), who.key.len()), ("", 0));
    // Only the node's administrator sets it. In the tester every request
    // arrives on the node's own socket, so the stranger here is one a proxy
    // on that socket forwards from another address.
    let refused = chain
        .http(&HttpRequest {
            host: AT.into(),
            method: "POST".into(),
            target: "/config".to_string().into(),
            contentType: "application/json".into(),
            headers: vec![HttpHeader::new("Forwarded", "for=203.0.113.9")],
            body: br#"{"account":"hosta"}"#.to_vec().into(),
        })
        .unwrap();
    assert!(
        refused.status == 401 || refused.status == 403,
        "config from outside: {} {}",
        refused.status,
        says(&refused)
    );
    // NO PAGE: a request that names an origin, a page's question whether it may ask (OPTIONS), and a post that
    // does not say it is JSON (what a page can send across origins without asking) are refused, and no answer of
    // these doors can be read by a page.
    let page = ask_with(
        chain,
        "x-files.\0",
        "POST",
        "/config",
        br#"{"account":"mallory"}"#.to_vec(),
        &[],
        &[("Origin", "http://evil.example")],
    );
    assert_eq!(page.status, 403, "{}", says(&page));
    let plain = chain
        .http(&HttpRequest {
            host: "x-files.\0".into(),
            method: "POST".into(),
            target: "/config".to_string().into(),
            contentType: "text/plain".into(),
            headers: vec![],
            body: br#"{"account":"mallory"}"#.to_vec().into(),
        })
        .unwrap();
    assert_eq!(plain.status, 415, "{}", says(&plain));
    for door in ["/config", "/unlock", "/lock", "/grace", "/relay-usage"] {
        let may = ask(chain, "x-files.\0", "OPTIONS", door, vec![], &[]);
        assert!(
            may.status == 403 && header(&may, "Access-Control-Allow-Origin").is_none(),
            "{door}"
        );
    }
    let set = ask(
        chain,
        "x-files.\0",
        "POST",
        "/config",
        br#"{"account":"hosta"}"#.to_vec(),
        &[],
    );
    assert_eq!(set.status, 200, "{}", says(&set));
    assert!(header(&set, "Access-Control-Allow-Origin").is_none());
    let config: serde_json::Value = serde_json::from_slice(&set.body).unwrap();
    // THE HOST'S KEY IS NOT MADE HERE AND IS IN NO ROW: until its operator gives it, the node has none, says so,
    // and signs nothing.
    assert_eq!(
        (config["key"].as_str(), config["locked"].as_bool()),
        (Some(""), Some(true))
    );
    let locked = ask(
        chain,
        AT,
        "POST",
        "/challenge",
        psio::to_pssz(&wire::Challenge {
            nonce: vec![1; 32],
            domain: DOMAIN.into(),
        }),
        &[],
    );
    assert_eq!(
        (locked.status, header(&locked, "X-Files-State").as_deref()),
        (503, Some(wire::state::LOCKED)),
        "{}",
        says(&locked)
    );
    // Only the node's administrator gives it.
    let unlock = format!(r#"{{"secret":"{}"}}"#, wire::hex(&HOST_SECRET));
    let refused = chain
        .http(&HttpRequest {
            host: AT.into(),
            method: "POST".into(),
            target: "/unlock".to_string().into(),
            contentType: "application/json".into(),
            headers: vec![HttpHeader::new("Forwarded", "for=203.0.113.9")],
            body: unlock.clone().into_bytes().into(),
        })
        .unwrap();
    assert!(
        refused.status == 401 || refused.status == 403,
        "unlock from outside: {} {}",
        refused.status,
        says(&refused)
    );
    let given = ask(
        chain,
        "x-files.\0",
        "POST",
        "/unlock",
        unlock.clone().into_bytes(),
        &[],
    );
    assert_eq!(given.status, 200, "{}", says(&given));
    let key = wire::host_public(&HOST_SECRET).unwrap().to_vec();
    let config: serde_json::Value =
        serde_json::from_slice(&ask(chain, "x-files.\0", "GET", "/config", vec![], &[]).body)
            .unwrap();
    assert_eq!(
        (
            config["key"].as_str().map(str::to_lowercase),
            config["locked"].as_bool()
        ),
        (Some(wire::hex(&key)), Some(false))
    );
    // No door answers the secret, and it is in none of the service's rows on disk (the subjective database).
    assert!(!String::from_utf8_lossy(&given.body)
        .to_lowercase()
        .contains(&wire::hex(&HOST_SECRET)));
    // Another key than the one this host has been signing with is refused, unless the operator says it changes.
    let other = format!(r#"{{"secret":"{}"}}"#, wire::hex(&[0x77u8; 32]));
    assert_eq!(
        ask(
            chain,
            "x-files.\0",
            "POST",
            "/unlock",
            other.into_bytes(),
            &[]
        )
        .status,
        403
    );
    // Locked again (and so after a restart: the session database is not kept): it signs nothing; the public
    // key it answers stays. Unlocked again with the same key.
    assert_eq!(
        ask(chain, "x-files.\0", "POST", "/lock", vec![], &[]).status,
        200
    );
    let locked = ask(
        chain,
        AT,
        "POST",
        "/challenge",
        psio::to_pssz(&wire::Challenge {
            nonce: vec![1; 32],
            domain: DOMAIN.into(),
        }),
        &[],
    );
    assert_eq!(
        (locked.status, header(&locked, "X-Files-State").as_deref()),
        (503, Some(wire::state::LOCKED))
    );
    let who: wire::WhoAmI =
        psio::from_pssz(&ask(chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    assert_eq!(who.key, key);
    assert_eq!(
        ask(
            chain,
            "x-files.\0",
            "POST",
            "/unlock",
            unlock.into_bytes(),
            &[]
        )
        .status,
        200
    );
    hosts::Wrapper::push_from(chain, HOSTA)
        .setKey(key.clone())
        .get()
        .unwrap();
    chain.start_block();
    (vault, key)
}

fn challenge(chain: &Chain, key: &[u8], nonce: u8) -> wire::ChallengeAnswer {
    let nonce = vec![nonce; 32];
    let ask_it = || {
        ask(
            chain,
            AT,
            "POST",
            "/challenge",
            psio::to_pssz(&wire::Challenge {
                nonce: nonce.clone(),
                domain: DOMAIN.into(),
            }),
            &[],
        )
    };
    let mut reply = ask_it();
    // (The node signs only so many challenges a second, for everybody together: a test that asks faster waits.)
    while reply.status == 429 {
        let until = std::time::Instant::now() + std::time::Duration::from_millis(250);
        while std::time::Instant::now() < until {}
        reply = ask_it();
    }
    assert_eq!(reply.status, 200, "{}", says(&reply));
    let answer: wire::ChallengeAnswer = psio::from_pssz(&reply.body).unwrap();
    // The key is the one ON CHAIN (the caller read it there).
    assert_eq!(
        wire::check_challenge(&answer, "hosta", DOMAIN, key, &nonce, now_ms(chain)),
        Ok(())
    );
    answer
}

fn statement(
    chain: &Chain,
    vault: &Vault,
    account: AccountNumber,
    answer: &wire::ChallengeAnswer,
) -> wire::SessionRequest {
    let session = wire::Session {
        host: "hosta".into(),
        domain: DOMAIN.into(),
        account: account.to_string(),
        app: APP.into(),
        expires_ms: now_ms(chain) + 30 * 60 * 1000,
        host_nonce: answer.signed.host_nonce.clone(),
    };
    let signature = vault.sign(
        account,
        APP,
        wire::context::SESSION,
        &wire::session_digest(&session),
    );
    wire::SessionRequest { session, signature }
}

fn open(chain: &Chain, vault: &Vault, key: &[u8], account: AccountNumber, nonce: u8) -> Vec<u8> {
    let answer = challenge(chain, key, nonce);
    let reply = ask(
        chain,
        AT,
        "POST",
        "/session",
        psio::to_pssz(&statement(chain, vault, account, &answer)),
        &[],
    );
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
    let who: wire::WhoAmI =
        psio::from_pssz(&ask(&chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    assert_eq!(
        (
            who.account.as_str(),
            who.domains.clone(),
            who.key.clone(),
            who.version
        ),
        (
            "hosta",
            vec![DOMAIN.to_string()],
            key.clone(),
            wire::VERSION
        )
    );
    assert!(who.block > 0);

    let ping = ask(&chain, AT, "GET", "/ping", vec![], &[]);
    assert_eq!((ping.status, ping.body.len()), (200, 0));
    assert!(ping
        .headers
        .iter()
        .any(|h| h.matches("Cache-Control") && h.value.to_str() == Ok("no-store")));
    assert!(ping
        .headers
        .iter()
        .any(|h| h.matches("Access-Control-Allow-Origin")));

    // The same record as JSON, for a page that only shows it.
    let json = chain
        .http(&HttpRequest {
            host: AT.into(),
            method: "GET".into(),
            target: "/v1/whoami".to_string().into(),
            contentType: String::new(),
            headers: vec![HttpHeader::new("Accept", "application/json")],
            body: Vec::new().into(),
        })
        .unwrap();
    let shown: serde_json::Value = serde_json::from_slice(&json.body).unwrap();
    assert_eq!(
        (
            json.contentType.as_str(),
            shown["account"].as_str(),
            shown["domains"][0].as_str(),
            shown["key"].as_str().map(str::to_lowercase)
        ),
        (
            "application/json",
            Some("hosta"),
            Some(DOMAIN),
            Some(wire::hex(&key))
        ),
        "{}",
        says(&json)
    );

    challenge(&chain, &key, 1);
    // It answers only for the domain the request came to, and only for a domain its account registered.
    let other = ask(
        &chain,
        AT,
        "POST",
        "/challenge",
        psio::to_pssz(&wire::Challenge {
            nonce: vec![1; 32],
            domain: "other.example".into(),
        }),
        &[],
    );
    assert_eq!(other.status, 400, "{}", says(&other));
    let unclaimed = ask(
        &chain,
        "x-files.other.example",
        "POST",
        "/challenge",
        psio::to_pssz(&wire::Challenge {
            nonce: vec![1; 32],
            domain: "other.example".into(),
        }),
        &[],
    );
    // (A name the node is not served under never reaches x-files: the node sends it to its own name.)
    assert!(
        matches!(unclaimed.status, 302 | 403 | 404),
        "{} {}",
        unclaimed.status,
        says(&unclaimed)
    );
    let short = ask(
        &chain,
        AT,
        "POST",
        "/challenge",
        psio::to_pssz(&wire::Challenge {
            nonce: vec![1; 8],
            domain: DOMAIN.into(),
        }),
        &[],
    );
    assert_eq!(short.status, 400);

    // A HOST WHOSE KEY ON CHAIN IS ANOTHER'S is not verified: the check is against the chain's row.
    let (_, stranger) = (0, wire::host_public(&[9u8; 32]).unwrap());
    let nonce = vec![2u8; 32];
    let answer: wire::ChallengeAnswer = psio::from_pssz(
        &ask(
            &chain,
            AT,
            "POST",
            "/challenge",
            psio::to_pssz(&wire::Challenge {
                nonce: nonce.clone(),
                domain: DOMAIN.into(),
            }),
            &[],
        )
        .body,
    )
    .unwrap();
    assert!(
        wire::check_challenge(&answer, "hosta", DOMAIN, &stranger, &nonce, now_ms(&chain)).is_err()
    );
    // ...and a row of ANOTHER ACCOUNT that claims the domain does not make this node that account.
    assert!(
        wire::check_challenge(&answer, "hostb", DOMAIN, &key, &nonce, now_ms(&chain))
            .unwrap_err()
            .contains("another account")
    );
    Ok(())
}

#[psibase::test_case(packages("Hosts", "KeyRoots"))]
fn sessions(mut chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (vault, key) = host(&mut chain);
    for door in [
        "/stats",
        "/blocks",
        "/root",
        "/block/bafkreiegmxeeukxvay443upqezhyjl33gocbbvrm2yjqbg3wv73yifbkei",
    ] {
        assert_eq!(
            ask(&chain, AT, "GET", door, vec![], &[]).status,
            401,
            "{door} without a session"
        );
        assert_eq!(
            ask(&chain, AT, "GET", door, vec![], &[7u8; 32]).status,
            401,
            "{door} with a token nobody was given"
        );
    }

    let answer = challenge(&chain, &key, 1);
    let request = statement(&chain, &vault, ALICE, &answer);
    let taken = ask(&chain, AT, "POST", "/session", psio::to_pssz(&request), &[]);
    assert_eq!(taken.status, 200, "{}", says(&taken));
    let token = psio::from_pssz::<wire::SessionAnswer>(&taken.body)
        .unwrap()
        .token;
    assert_eq!(ask(&chain, AT, "GET", "/stats", vec![], &token).status, 200);

    // THE SAME STATEMENT AGAIN: its nonce is spent.
    let replayed = ask(&chain, AT, "POST", "/session", psio::to_pssz(&request), &[]);
    assert_eq!(replayed.status, 403);
    assert!(
        says(&replayed).contains("used already"),
        "{}",
        says(&replayed)
    );

    // A nonce this node never issued.
    let mut made_up = statement(&chain, &vault, ALICE, &answer);
    made_up.session.host_nonce = vec![9; 16];
    made_up.signature = vault.sign(
        ALICE,
        APP,
        wire::context::SESSION,
        &wire::session_digest(&made_up.session),
    );
    assert_eq!(
        ask(&chain, AT, "POST", "/session", psio::to_pssz(&made_up), &[]).status,
        403
    );

    // A STATEMENT MADE FOR ANOTHER HOST (hostb, or this account at another domain), with a good nonce of this one.
    for (host, domain) in [("hostb", DOMAIN), ("hosta", "b.example")] {
        let fresh = challenge(&chain, &key, 3);
        let mut other = statement(&chain, &vault, ALICE, &fresh);
        other.session.host = host.into();
        other.session.domain = domain.into();
        other.signature = vault.sign(
            ALICE,
            APP,
            wire::context::SESSION,
            &wire::session_digest(&other.session),
        );
        let reply = ask(&chain, AT, "POST", "/session", psio::to_pssz(&other), &[]);
        assert_eq!(reply.status, 403);
        assert!(says(&reply).contains("another host"), "{}", says(&reply));
    }

    // Expired; signed by another account; signed by the account's key in another app; an account with no roots.
    let fresh = challenge(&chain, &key, 4);
    let mut expired = statement(&chain, &vault, ALICE, &fresh);
    expired.session.expires_ms = now_ms(&chain) - 60_000; // the chain here runs a few seconds ahead of the node's clock
    expired.signature = vault.sign(
        ALICE,
        APP,
        wire::context::SESSION,
        &wire::session_digest(&expired.session),
    );
    assert!(says(&ask(
        &chain,
        AT,
        "POST",
        "/session",
        psio::to_pssz(&expired),
        &[]
    ))
    .contains("expired"));
    let mut forged = statement(&chain, &vault, ALICE, &fresh);
    forged.signature = vault.sign(
        BOB,
        APP,
        wire::context::SESSION,
        &wire::session_digest(&forged.session),
    );
    assert!(says(&ask(
        &chain,
        AT,
        "POST",
        "/session",
        psio::to_pssz(&forged),
        &[]
    ))
    .contains("not signed"));
    let mut other_app = statement(&chain, &vault, ALICE, &fresh);
    other_app.signature = vault.sign(
        ALICE,
        "chat",
        wire::context::SESSION,
        &wire::session_digest(&other_app.session),
    );
    assert!(says(&ask(
        &chain,
        AT,
        "POST",
        "/session",
        psio::to_pssz(&other_app),
        &[]
    ))
    .contains("not signed"));
    let rootless = statement(&chain, &vault, CAROL, &fresh);
    let reply = ask(
        &chain,
        AT,
        "POST",
        "/session",
        psio::to_pssz(&rootless),
        &[],
    );
    assert_eq!(reply.status, 403);
    assert!(says(&reply).contains("no key roots"), "{}", says(&reply));
    // (None of those spent the nonce: the good statement still opens.)
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            "/session",
            psio::to_pssz(&statement(&chain, &vault, ALICE, &fresh)),
            &[]
        )
        .status,
        200
    );

    // WHAT IS NOT AN ANSWER TO A CHALLENGE OF THIS HOST'S IS TURNED AWAY BEFORE ANY KEY IS LOOKED FOR: a nonce
    // with a wrong tag is refused the same for an account that has no roots at all (whose key could not have
    // been found), and for a statement that names no account.
    let mut no_challenge = statement(&chain, &vault, CAROL, &fresh);
    no_challenge.session.host_nonce[15] ^= 1;
    let reply = ask(
        &chain,
        AT,
        "POST",
        "/session",
        psio::to_pssz(&no_challenge),
        &[],
    );
    assert!(
        reply.status == 403 && says(&reply).contains("not one of this host's"),
        "{}",
        says(&reply)
    );
    no_challenge.session.account = "Not An Account".into();
    let reply = ask(
        &chain,
        AT,
        "POST",
        "/session",
        psio::to_pssz(&no_challenge),
        &[],
    );
    assert!(
        reply.status == 403 && says(&reply).contains("not one of this host's"),
        "{}",
        says(&reply)
    );

    // AN ACCOUNT HAS AT MOST 16 SESSIONS OPEN IN AN APP: more end the ones that would end first, so nobody
    // fills the host with sessions. (Another account's are not touched.)
    let bob = open(&chain, &vault, &key, BOB, 6);
    let tokens: Vec<Vec<u8>> = (0..20)
        .map(|i| open(&chain, &vault, &key, ALICE, 10 + i))
        .collect();
    let live = tokens
        .iter()
        .filter(|token| ask(&chain, AT, "GET", "/stats", vec![], token).status == 200)
        .count();
    assert_eq!(
        live, 16,
        "the 16 opened last, of the 22 this account opened here"
    );
    assert!(tokens[4..]
        .iter()
        .all(|token| ask(&chain, AT, "GET", "/stats", vec![], token).status == 200));
    assert_eq!(
        ask(&chain, AT, "GET", "/stats", vec![], tokens.last().unwrap()).status,
        200,
        "the newest is among them"
    );
    assert_eq!(
        ask(&chain, AT, "GET", "/stats", vec![], &token).status,
        401,
        "the oldest went"
    );
    assert_eq!(ask(&chain, AT, "GET", "/stats", vec![], &bob).status, 200);

    // ANYBODY MAY ASK FOR A CHALLENGE, AND NOBODY CAN HAVE THE HOST SIGN WITHOUT END: beyond so many a second it
    // signs nothing and says when to ask again.
    let wait = |ms: u64| {
        let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        while std::time::Instant::now() < until {}
    };
    wait(1100);
    let asked: Vec<HttpReply> = (0..120)
        .map(|_| {
            ask(
                &chain,
                AT,
                "POST",
                "/challenge",
                psio::to_pssz(&wire::Challenge {
                    nonce: vec![1; 32],
                    domain: DOMAIN.into(),
                }),
                &[],
            )
        })
        .collect();
    let refused: Vec<&HttpReply> = asked.iter().filter(|reply| reply.status == 429).collect();
    assert!(asked
        .iter()
        .all(|reply| reply.status == 200 || reply.status == 429));
    assert!(!refused.is_empty(), "120 at once are not all signed");
    assert_eq!(header(refused[0], "Retry-After").as_deref(), Some("1"));
    assert!(
        refused[0].body.len() < 200
            && psio::from_pssz::<wire::ChallengeAnswer>(&refused[0].body).is_err(),
        "nothing signed"
    );
    wait(1100);
    challenge(&chain, &key, 7);

    // A session ends with its statement. The node goes by its own clock,
    // which a test cannot move: so a statement good for a second and a half,
    // and a wait.
    let wall = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
    };
    let brief = challenge(&chain, &key, 5);
    let mut short = statement(&chain, &vault, BOB, &brief);
    short.session.expires_ms = wall() + 1_500;
    short.signature = vault.sign(
        BOB,
        APP,
        wire::context::SESSION,
        &wire::session_digest(&short.session),
    );
    let opened = ask(&chain, AT, "POST", "/session", psio::to_pssz(&short), &[]);
    assert_eq!(opened.status, 200, "{}", says(&opened));
    let short_token = psio::from_pssz::<wire::SessionAnswer>(&opened.body)
        .unwrap()
        .token;
    assert_eq!(
        ask(&chain, AT, "GET", "/stats", vec![], &short_token).status,
        200
    );
    while wall() < short.session.expires_ms + 200 {}
    assert_eq!(
        ask(&chain, AT, "GET", "/stats", vec![], &short_token).status,
        401
    );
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
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&one)),
            one.clone(),
            &alice
        )
        .status,
        201
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&one)),
            one.clone(),
            &alice
        )
        .status,
        200
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&one)),
            two.clone(),
            &alice
        )
        .status,
        400
    );
    assert_eq!(
        ask(&chain, AT, "POST", "/block/not-an-id", one.clone(), &alice).status,
        400
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&two)),
            two.clone(),
            &alice
        )
        .status,
        201
    );
    let big = vec![1u8; wire::MAX_BLOCK + 1];
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&big)),
            big,
            &alice
        )
        .status,
        413
    );

    // ONLY THE OWNER READS IT.
    let got = ask(
        &chain,
        AT,
        "GET",
        &format!("/block/{}", cid(&one)),
        vec![],
        &alice,
    );
    assert_eq!(got.status, 200);
    assert!(
        got.body.len() == one.len() || got.headers.iter().any(|h| h.matches("X-Psibase-Send-File")),
        "the block, or the node told to send it"
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "GET",
            &format!("/block/{}", cid(&one)),
            vec![],
            &bob
        )
        .status,
        404
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "GET",
            &format!("/block/{}", cid(&one)),
            vec![],
            &[]
        )
        .status,
        401
    );

    let list: wire::BlockList =
        psio::from_pssz(&ask(&chain, AT, "GET", "/blocks", vec![], &alice).body).unwrap();
    let mut sizes: Vec<u32> = list.blocks.iter().map(|b| b.size).collect();
    sizes.sort();
    assert_eq!((sizes, list.more), (vec![one.len() as u32, 70_000], false));
    // WHAT THE LIST SAYS OF EACH BLOCK, for the account's sweep of blocks no root names: when the account's
    // pin was made, by this node's clock, with that clock at the answer; that the owner alone reads it; that
    // nothing holds it.
    assert!(list.now_ms > 0);
    for block in &list.blocks {
        assert!(block.stored_ms > 0 && block.stored_ms <= list.now_ms);
        assert_eq!(
            (block.read, block.readers, block.held),
            (wire::read::LIST, 0, false)
        );
    }
    // STORING THE SAME BLOCK AGAIN DOES NOT MAKE IT NEW: its time is its first, though the clock went on.
    let first = list
        .blocks
        .iter()
        .find(|b| b.size == one.len() as u32)
        .unwrap()
        .stored_ms;
    // (The node's clock is the wall's: asked again until it has moved past that time.)
    for _ in 0..100_000 {
        let later: wire::BlockList =
            psio::from_pssz(&ask(&chain, AT, "GET", "/blocks", vec![], &alice).body).unwrap();
        if later.now_ms > first {
            break;
        }
    }
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&one)),
            one.clone(),
            &alice
        )
        .status,
        200
    );
    let again: wire::BlockList =
        psio::from_pssz(&ask(&chain, AT, "GET", "/blocks", vec![], &alice).body).unwrap();
    assert_eq!(
        again
            .blocks
            .iter()
            .find(|b| b.size == one.len() as u32)
            .unwrap()
            .stored_ms,
        first
    );
    assert!(
        again.now_ms > first,
        "the clock of the answer is the node's now ({} > {first})",
        again.now_ms
    );
    assert!(psio::from_pssz::<wire::BlockList>(
        &ask(&chain, AT, "GET", "/blocks", vec![], &bob).body
    )
    .unwrap()
    .blocks
    .is_empty());

    // The same bytes stored by two accounts are one file; it stays while either keeps it.
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&one)),
            one.clone(),
            &bob
        )
        .status,
        201
    );
    // A BLOCK IS DELETED ONLY ON THE ACCOUNT'S SIGNED ORDER, made at the root the host still holds: the session
    // alone deletes nothing (the old door is gone), another account's signature is refused, and so is an order
    // signed at a root that has moved since (the account looks again; the host never works out what to drop).
    let raw = |bytes: &[u8]| wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(bytes));
    // (Each order here is signed a millisecond after the one before: a host takes only a later one.)
    let signed_at = std::cell::Cell::new(now_ms(&chain));
    let drop_order = |cids: Vec<Vec<u8>>, sequence: u64, signer: AccountNumber| {
        signed_at.set(signed_at.get() + 1);
        let drop = wire::Drop {
            account: "alice".into(),
            app: APP.into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            sequence,
            cids,
            time_ms: signed_at.get(),
        };
        let signature = vault.sign(signer, APP, wire::context::DROP, &wire::drop_digest(&drop));
        psio::to_pssz(&wire::SignedDrop { drop, signature })
    };
    let dropped = |reply: HttpReply| {
        psio::from_pssz::<wire::Dropped>(&reply.body)
            .unwrap()
            .blocks
    };
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/delete/{}", cid(&one)),
            vec![],
            &alice
        )
        .status,
        404
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            "/drop",
            drop_order(vec![raw(&one)], 0, BOB),
            &alice
        )
        .status,
        403
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            "/drop",
            drop_order(vec![raw(&one)], 0, ALICE),
            &bob
        )
        .status,
        403
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            "/drop",
            drop_order(vec![raw(&one)], 7, ALICE),
            &alice
        )
        .status,
        409
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "GET",
            &format!("/block/{}", cid(&one)),
            vec![],
            &alice
        )
        .status,
        200,
        "nothing was deleted by any of those"
    );
    let first = drop_order(vec![raw(&one)], 0, ALICE);
    assert_eq!(
        dropped(ask(&chain, AT, "POST", "/drop", first.clone(), &alice)),
        1
    );
    // AN OLD DROP PLAYED AGAIN DELETES NOTHING STORED SINCE: the same content is stored again (the root has not
    // moved), the first order is sent again, and the block is still there. (It is the account's own signature,
    // at the host's root: what refuses it is that it was taken already. Nor is an order older than the last
    // one taken, nor one signed long ago.)
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&one)),
            one.clone(),
            &alice
        )
        .status,
        201
    );
    let replayed = ask(&chain, AT, "POST", "/drop", first, &alice);
    assert_eq!(
        (replayed.status, says(&replayed).contains("signed later")),
        (409, true),
        "{}",
        says(&replayed)
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "GET",
            &format!("/block/{}", cid(&one)),
            vec![],
            &alice
        )
        .status,
        200,
        "a replayed drop deleted a block stored since"
    );
    let long_ago = {
        let drop = wire::Drop {
            account: "alice".into(),
            app: APP.into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            sequence: 0,
            cids: vec![raw(&one)],
            time_ms: now_ms(&chain) - wire::CLOCK_SKEW_MS - 60_000,
        };
        let signature = vault.sign(ALICE, APP, wire::context::DROP, &wire::drop_digest(&drop));
        psio::to_pssz(&wire::SignedDrop { drop, signature })
    };
    assert_eq!(
        ask(&chain, AT, "POST", "/drop", long_ago, &alice).status,
        403
    );
    assert_eq!(
        dropped(ask(
            &chain,
            AT,
            "POST",
            "/drop",
            drop_order(vec![raw(&one)], 0, ALICE),
            &alice
        )),
        1
    );
    assert_eq!(
        dropped(ask(
            &chain,
            AT,
            "POST",
            "/drop",
            drop_order(vec![raw(&one)], 0, ALICE),
            &alice
        )),
        0
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "GET",
            &format!("/block/{}", cid(&one)),
            vec![],
            &alice
        )
        .status,
        404
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "GET",
            &format!("/block/{}", cid(&one)),
            vec![],
            &bob
        )
        .status,
        200
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&one)),
            one.clone(),
            &alice
        )
        .status,
        201
    );
    // THE LAST PIN OF A BLOCK GOES: its file goes with it, in the steps of `wire::keep` (whose every order is
    // tested there), and the row with it: the same bytes are stored again as new and are read again.
    let three = vec![0x33u8; 5_000];
    for _ in 0..2 {
        assert_eq!(
            ask(
                &chain,
                AT,
                "POST",
                &format!("/block/{}", cid(&three)),
                three.clone(),
                &alice
            )
            .status,
            201
        );
        assert_eq!(
            ask(
                &chain,
                AT,
                "GET",
                &format!("/block/{}", cid(&three)),
                vec![],
                &alice
            )
            .status,
            200
        );
        assert_eq!(
            dropped(ask(
                &chain,
                AT,
                "POST",
                "/drop",
                drop_order(vec![raw(&three)], 0, ALICE),
                &alice
            )),
            1
        );
        assert_eq!(
            ask(
                &chain,
                AT,
                "GET",
                &format!("/block/{}", cid(&three)),
                vec![],
                &alice
            )
            .status,
            404
        );
    }

    // THE ROOT: signed by the account, counter-signed by the host with the key on chain.
    let sig_key = vault.sig_key(ALICE, APP);
    let update = |sequence: u64, previous: [u8; 32], root_bytes: &[u8]| {
        let root = wire::Root {
            account: "alice".into(),
            app: APP.into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            root: wire::cid_from_text(&cid(root_bytes)).unwrap(),
            sequence,
            bytes: 70_039,
            files: 2,
            time_ms: now_ms(&chain),
            previous: previous.to_vec(),
        };
        let signature = vault.sign(ALICE, APP, wire::context::ROOT, &wire::root_digest(&root));
        wire::RootUpdate { root, signature }
    };
    assert_eq!(ask(&chain, AT, "GET", "/root", vec![], &alice).status, 404);
    let unknown = update(1, [0; 32], b"a block that was never stored");
    assert_eq!(
        ask(&chain, AT, "POST", "/root", psio::to_pssz(&unknown), &alice).status,
        409
    );
    let first = update(1, [0; 32], &one);
    let reply = ask(&chain, AT, "POST", "/root", psio::to_pssz(&first), &alice);
    assert_eq!(reply.status, 200, "{}", says(&reply));
    let ack: wire::RootAck = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(wire::check_ack(&ack, &first, &key), Ok(()));
    assert_eq!(ack.host_bytes, one.len() as u64 + 70_000);

    // Replayed, skipped, another account's session, a signature that is not the account's.
    assert_eq!(
        ask(&chain, AT, "POST", "/root", psio::to_pssz(&first), &alice).status,
        409
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            "/root",
            psio::to_pssz(&update(3, wire::root_digest(&first.root), &two)),
            &alice
        )
        .status,
        409
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            "/root",
            psio::to_pssz(&update(2, wire::root_digest(&first.root), &one)),
            &bob
        )
        .status,
        409
    );
    let mut forged = update(2, wire::root_digest(&first.root), &two);
    forged.signature = vault.sign(
        BOB,
        APP,
        wire::context::ROOT,
        &wire::root_digest(&forged.root),
    );
    assert_eq!(
        ask(&chain, AT, "POST", "/root", psio::to_pssz(&forged), &alice).status,
        409
    );

    chain.start_block();
    let second = update(2, wire::root_digest(&first.root), &two);
    let reply = ask(&chain, AT, "POST", "/root", psio::to_pssz(&second), &alice);
    assert_eq!(reply.status, 200, "{}", says(&reply));
    let stored: wire::RootAck =
        psio::from_pssz(&ask(&chain, AT, "GET", "/root", vec![], &alice).body).unwrap();
    assert_eq!(
        wire::check_stored_root(
            &stored,
            "hosta",
            DOMAIN,
            "alice",
            APP,
            &vault.chain_id,
            &sig_key,
            &key
        ),
        Ok(())
    );
    assert_eq!(stored.root.sequence, 2);

    // What the account keeps and uses, and the host's prices from its row on chain.
    let stats: wire::Stats =
        psio::from_pssz(&ask(&chain, AT, "GET", "/stats", vec![], &alice).body).unwrap();
    assert_eq!(
        (
            stats.account.as_str(),
            stats.app.as_str(),
            stats.bytes,
            stats.blocks,
            stats.files
        ),
        ("alice", APP, one.len() as u64 + 70_000, 2, 2)
    );
    assert_eq!(
        (
            stats.storage_price,
            stats.net_price,
            stats.cpu_price,
            stats.credit_limit
        ),
        (3_000, 2, 1, 4)
    );
    assert_eq!(stats.root.as_ref().map(|a| a.root.sequence), Some(2));
    assert!(
        stats.bytes_in >= (one.len() * 2 + 70_000) as u64
            && stats.bytes_out == 3 * one.len() as u64 + 10_000
            && stats.requests > 5,
        "{stats:?}"
    );
    assert!(stats.period > 202000 && stats.block > 0);
    // THE ACCOUNT IN EVERY APP, for a session of any one of its apps: the same owed, grace and balance as the stats.
    let whole: wire::AccountUse =
        psio::from_pssz(&ask(&chain, AT, "GET", "/account", vec![], &alice).body).unwrap();
    assert_eq!(
        (
            whole.account.as_str(),
            whole.apps.len(),
            whole.apps[0].app.as_str(),
            whole.apps[0].bytes,
            whole.apps[0].blocks
        ),
        ("alice", 1, APP, stats.bytes, 2)
    );
    assert_eq!(
        (whole.owed, whole.grace, whole.balance, whole.storage_price),
        (stats.owed, stats.grace, stats.balance, 3_000)
    );
    assert!(whole.apps.iter().map(|a| a.charge).sum::<u64>() <= whole.owed + 1);
    assert_eq!(
        ask(&chain, AT, "GET", "/account", vec![], &[0u8; 32]).status,
        401
    );
    // THE SAME IN AN ENVELOPE (a client that can say no header): the token in the body, the door's own status,
    // state word and, for a part, the whole's size in the answer; the envelope's door is not asked through itself.
    let enveloped = |asked: wire::Enveloped| -> wire::EnvelopedAnswer {
        let reply = ask(&chain, AT, "POST", "/as", psio::to_pssz(&asked), &[]);
        assert_eq!(reply.status, 200, "{}", says(&reply));
        psio::from_pssz(&reply.body).unwrap()
    };
    let through = enveloped(wire::Enveloped {
        token: alice.to_vec(),
        method: "GET".into(),
        path: "/stats".into(),
        ..Default::default()
    });
    assert_eq!(
        (
            through.status,
            psio::from_pssz::<wire::Stats>(&through.body).unwrap().bytes
        ),
        (200, stats.bytes)
    );
    let no_session = enveloped(wire::Enveloped {
        method: "GET".into(),
        path: "/stats".into(),
        ..Default::default()
    });
    assert_eq!(no_session.status, 401);
    let part = enveloped(wire::Enveloped {
        token: alice.to_vec(),
        method: "GET".into(),
        path: format!(
            "/block/{}",
            wire::cid_text(&wire::cid_bytes(0x55, &wire::sha256(&one)))
        ),
        range: "bytes=2-5".into(),
        ..Default::default()
    });
    assert_eq!(
        (part.status, part.body.as_slice(), part.size),
        (206, &one[2..6], Some(one.len() as u64))
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            "/as",
            psio::to_pssz(&wire::Enveloped {
                method: "POST".into(),
                path: "/as".into(),
                ..Default::default()
            }),
            &[]
        )
        .status,
        400
    );
    let his: wire::Stats =
        psio::from_pssz(&ask(&chain, AT, "GET", "/stats", vec![], &bob).body).unwrap();
    assert_eq!(
        (his.bytes, his.blocks, his.root.is_none()),
        (one.len() as u64, 1, true)
    );

    // The node's owner sets what one account may keep.
    let set = ask(
        &chain,
        "x-files.\0",
        "POST",
        "/config",
        br#"{"account":"hosta","quota":100000}"#.to_vec(),
        &[],
    );
    assert_eq!(set.status, 200);
    let more = vec![3u8; 40_000];
    let reply = ask(
        &chain,
        AT,
        "POST",
        &format!("/block/{}", cid(&more)),
        more.clone(),
        &alice,
    );
    assert_eq!(reply.status, 507, "{}", says(&reply));
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&more)),
            more,
            &bob
        )
        .status,
        201
    );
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
    let state = |reply: &HttpReply| {
        reply
            .headers
            .iter()
            .find(|h| h.matches("X-Files-State"))
            .map(|h| h.value.to_str().unwrap().to_string())
    };
    let ask_challenge = |chain: &Chain| {
        ask(
            chain,
            AT,
            "POST",
            "/challenge",
            psio::to_pssz(&wire::Challenge {
                nonce: vec![1; 32],
                domain: DOMAIN.into(),
            }),
            &[],
        )
    };
    // Nobody has said which host this node is.
    let reply = ask_challenge(&chain);
    assert_eq!(
        (reply.status, state(&reply).as_deref()),
        (503, Some(wire::state::NOT_SET_UP))
    );
    assert_eq!(
        ask(
            &chain,
            "x-files.\0",
            "POST",
            "/config",
            br#"{"account":"hosta"}"#.to_vec(),
            &[]
        )
        .status,
        200
    );
    // The simulated chain's clock is years behind the node's.
    let reply = ask_challenge(&chain);
    assert_eq!(
        (reply.status, state(&reply).as_deref()),
        (503, Some(wire::state::CATCHING_UP)),
        "{}",
        says(&reply)
    );
    assert!(says(&reply).contains("catching up"));
    assert!(reply.headers.iter().any(|h| h.matches("Retry-After")));
    Ok(())
}

/// WHAT A VIDEO PAGE NEEDS OF A HOST, and what a bill is made from: files
/// anyone may read, in parts; who is counted for a read; the month's
/// allowance; the signed statement; the relay's credentials and its bytes.
#[psibase::test_case(packages("Hosts", "KeyRoots"))]
fn public_files_statements_and_the_relay(mut chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (vault, key) = host(&mut chain);
    let alice = open(&chain, &vault, &key, ALICE, 1);
    let bob = open(&chain, &vault, &key, BOB, 2);
    let stats = |token: &[u8]| {
        psio::from_pssz::<wire::Stats>(&ask(&chain, AT, "GET", "/stats", vec![], token).body)
            .unwrap()
    };

    // The doors are under /v1 and nowhere else.
    for unversioned in ["/whoami", "/ping"] {
        let reply = chain.http(&HttpRequest {
            host: AT.into(),
            method: "GET".into(),
            target: unversioned.to_string().into(),
            contentType: String::new(),
            headers: vec![],
            body: Vec::new().into(),
        });
        assert!(
            reply.map_or(true, |reply| reply.status != 200),
            "{unversioned} with no version"
        );
    }
    let who: wire::WhoAmI =
        psio::from_pssz(&ask(&chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    for word in [
        "blocks",
        "roots",
        "permissions",
        "range",
        "allowance",
        "statement",
    ] {
        assert!(who.features.iter().any(|f| f == word), "{word}");
    }
    assert!(
        !who.features.iter().any(|f| f == "ice"),
        "no relay until the owner configures one"
    );

    // ---- a file of three blocks, as the profile stores one
    let leaves = [vec![1u8; 1000], vec![2u8; 2000], vec![3u8; 500]];
    let mut node = Vec::new();
    for leaf in &leaves {
        let id = wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(leaf));
        let mut link = vec![0x0a, id.len() as u8];
        link.extend_from_slice(&id);
        link.extend_from_slice(&[0x12, 0x00]);
        node.push(0x12);
        node.push(link.len() as u8);
        node.extend(link);
        assert_eq!(
            ask(
                &chain,
                AT,
                "POST",
                &format!("/block/{}", cid(leaf)),
                leaf.clone(),
                &alice
            )
            .status,
            201
        );
    }
    node.extend_from_slice(&[0x0a, 0x02, 0x08, 0x02]);
    let file_id = wire::cid_bytes(wire::CODEC_DAG_PB, &wire::sha256(&node));
    let file = wire::cid_text(&file_id);
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{file}"),
            node.clone(),
            &alice
        )
        .status,
        201
    );
    let at = format!("/read/alice/{APP}/{file}");
    let leaf_at = |n: usize| format!("/read/alice/{APP}/{}", cid(&leaves[n]));
    let read = |target: &str, range: &str, token: &[u8]| {
        let asked = [("Range", range)];
        ask_with(
            &chain,
            AT,
            "GET",
            target,
            vec![],
            token,
            if range.is_empty() { &[] } else { &asked },
        )
    };
    // (The simulated node hands back the reply as the service made it: which file, from where, how much.)
    let sent = |reply: &HttpReply| header(reply, "X-Psibase-Send-File").unwrap_or_default();
    let block_file = |n: usize| format!("b{}", wire::hex(&wire::sha256(&leaves[n])));

    // NOTHING IS READ BY ANYONE ELSE UNTIL ITS OWNER SAYS SO. What is not there and what one may not read are
    // answered alike: nobody learns from this door what an account keeps.
    let state = |reply: &HttpReply| {
        (
            reply.status,
            header(reply, "X-Files-State").unwrap_or_default(),
        )
    };
    let absent = format!("/read/alice/{APP}/{}", cid(b"nothing of hers"));
    assert_eq!(
        state(&read(&at, "bytes=0-", &[])),
        (401, wire::state::SIGN_IN.to_string())
    );
    assert_eq!(
        state(&read(&absent, "", &[])),
        (401, wire::state::SIGN_IN.to_string())
    );
    assert_eq!(
        state(&read(&at, "bytes=0-", &bob)),
        (404, wire::state::NOT_LISTED.to_string())
    );
    assert_eq!(
        state(&read(&absent, "", &bob)),
        (404, wire::state::NOT_LISTED.to_string())
    );
    // Its owner reads it by this door too, in the owner's own count.
    assert_eq!(read(&at, "bytes=0-", &alice).status, 206);
    assert_eq!(
        (stats(&alice).bytes_out, stats(&alice).public_out),
        (1000, 0)
    );
    // A permission is the account's signed order (here signed by whoever the session is).
    let order =
        |cids: Vec<Vec<u8>>, level: u8, readers: &[&str], signer: AccountNumber, time_ms: u64| {
            let order = wire::PermitOrder {
                account: signer.to_string(),
                app: APP.into(),
                host: "hosta".into(),
                domain: DOMAIN.into(),
                sequence: 0,
                time_ms,
                permit: wire::Permit {
                    cids,
                    read: level,
                    readers: readers.iter().map(|r| r.to_string()).collect(),
                },
            };
            let signature = vault.sign(
                signer,
                APP,
                wire::context::PERMIT,
                &wire::permit_digest(&order),
            );
            psio::to_pssz(&wire::SignedPermit { order, signature })
        };
    // (Each order here is signed a millisecond after the one before: a host takes only a later one.)
    let signed_at = std::cell::Cell::new(now_ms(&chain));
    let later = || {
        signed_at.set(signed_at.get() + 1);
        signed_at.get()
    };
    let permit_reply = |cids: Vec<Vec<u8>>, level: u8, readers: &[&str], token: &[u8]| {
        ask(
            &chain,
            AT,
            "POST",
            "/permission",
            order(
                cids,
                level,
                readers,
                if token == &bob[..] { BOB } else { ALICE },
                later(),
            ),
            token,
        )
    };
    let permit = |cids: Vec<Vec<u8>>, level: u8, readers: &[&str], token: &[u8]| {
        psio::from_pssz::<wire::Permitted>(&permit_reply(cids, level, readers, token).body)
            .unwrap()
            .blocks
    };
    let all: Vec<Vec<u8>> = leaves
        .iter()
        .map(|leaf| wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(leaf)))
        .chain([file_id.clone()])
        .collect();
    use wire::read::{LIST, PUBLIC, SIGNED_IN};
    // Only its owner sets it, signed in; the level is one of the three; only the list level has a list.
    assert_eq!(permit(all.clone(), PUBLIC, &[], &bob), 0, "not his");
    assert_eq!(permit_reply(all.clone(), PUBLIC, &[], &[]).status, 401);
    // A SESSION ALONE CHANGES NOTHING: the bare permission, an order signed by another account's key, an order
    // for another host, and one signed long ago are each refused.
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            "/permission",
            psio::to_pssz(&wire::Permit {
                cids: all.clone(),
                read: PUBLIC,
                readers: vec![]
            }),
            &alice
        )
        .status,
        400
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            "/permission",
            order(all.clone(), PUBLIC, &[], ALICE, now_ms(&chain)),
            &bob
        )
        .status,
        403
    );
    let forged = {
        let order = wire::PermitOrder {
            account: "alice".into(),
            app: APP.into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            sequence: 0,
            time_ms: now_ms(&chain),
            permit: wire::Permit {
                cids: all.clone(),
                read: PUBLIC,
                readers: vec![],
            },
        };
        let signature = vault.sign(
            BOB,
            APP,
            wire::context::PERMIT,
            &wire::permit_digest(&order),
        );
        psio::to_pssz(&wire::SignedPermit { order, signature })
    };
    assert_eq!(
        ask(&chain, AT, "POST", "/permission", forged, &alice).status,
        403
    );
    let elsewhere = {
        let order = wire::PermitOrder {
            account: "alice".into(),
            app: APP.into(),
            host: "hostb".into(),
            domain: DOMAIN.into(),
            sequence: 0,
            time_ms: now_ms(&chain),
            permit: wire::Permit {
                cids: all.clone(),
                read: PUBLIC,
                readers: vec![],
            },
        };
        let signature = vault.sign(
            ALICE,
            APP,
            wire::context::PERMIT,
            &wire::permit_digest(&order),
        );
        psio::to_pssz(&wire::SignedPermit { order, signature })
    };
    assert_eq!(
        ask(&chain, AT, "POST", "/permission", elsewhere, &alice).status,
        403
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            "/permission",
            order(
                all.clone(),
                PUBLIC,
                &[],
                ALICE,
                now_ms(&chain) - wire::CLOCK_SKEW_MS - 60_000
            ),
            &alice
        )
        .status,
        403
    );
    assert_eq!(permit_reply(all.clone(), 0, &[], &alice).status, 400);
    assert_eq!(permit_reply(all.clone(), 4, &[], &alice).status, 400);
    assert_eq!(
        permit_reply(all.clone(), PUBLIC, &["bob"], &alice).status,
        400
    );

    // ---- LEVEL 3, A LIST: the accounts on it, signed in. THE READER PAYS. The file's permission is its top block's.
    assert_eq!(
        permit(vec![file_id.clone()], LIST, &["bob", "alice"], &alice),
        1
    );
    let listed = read(&at, "bytes=0-", &bob);
    assert_eq!(listed.status, 206, "{}", says(&listed));
    assert_eq!(
        header(&listed, "Cache-Control").as_deref(),
        Some("private, max-age=3600")
    );
    assert_eq!(
        (
            stats(&bob).bytes_out,
            stats(&alice).public_out,
            stats(&alice).bytes_out
        ),
        (1000, 0, 1000)
    );
    assert_eq!(state(&read(&at, "bytes=0-", &[])).0, 401);
    assert_eq!(
        state(&read(&leaf_at(0), "", &bob)),
        (404, wire::state::NOT_LISTED.to_string()),
        "a part by its own id has its own permission"
    );
    // The list is replaced whole: taken off it, he reads no more.
    let with_bob = order(vec![file_id.clone()], LIST, &["bob"], ALICE, later());
    assert_eq!(
        ask(&chain, AT, "POST", "/permission", with_bob.clone(), &alice).status,
        200
    );
    let without = order(vec![file_id.clone()], LIST, &["carol"], ALICE, later());
    assert_eq!(
        ask(&chain, AT, "POST", "/permission", without.clone(), &alice).status,
        200
    );
    assert_eq!(read(&at, "bytes=0-", &bob).status, 404);
    // AN OLD ORDER PLAYED AGAIN AFTER A LATER ONE CHANGES NOTHING: he stays off the list. (It is the account's
    // own signature, in time, for this host: what refuses it is that a later one was taken.) Nor is an order
    // taken twice, nor one signed at a root that is not the host's.
    let replayed = ask(&chain, AT, "POST", "/permission", with_bob, &alice);
    assert_eq!(
        (replayed.status, says(&replayed).contains("signed later")),
        (409, true),
        "{}",
        says(&replayed)
    );
    assert_eq!(
        read(&at, "bytes=0-", &bob).status,
        404,
        "a replayed permission put a reader back"
    );
    assert_eq!(
        ask(&chain, AT, "POST", "/permission", without, &alice).status,
        409
    );
    let elsewhen = {
        let order = wire::PermitOrder {
            account: "alice".into(),
            app: APP.into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            sequence: 7,
            time_ms: later(),
            permit: wire::Permit {
                cids: vec![file_id.clone()],
                read: LIST,
                readers: vec!["bob".into()],
            },
        };
        let signature = vault.sign(
            ALICE,
            APP,
            wire::context::PERMIT,
            &wire::permit_digest(&order),
        );
        psio::to_pssz(&wire::SignedPermit { order, signature })
    };
    let moved = ask(&chain, AT, "POST", "/permission", elsewhen, &alice);
    assert_eq!(
        (moved.status, says(&moved).contains("the root moved")),
        (409, true),
        "{}",
        says(&moved)
    );
    assert_eq!(read(&at, "bytes=0-", &bob).status, 404);

    // ---- LEVEL 2, ANYONE SIGNED IN. The reader pays.
    assert_eq!(permit(vec![file_id.clone()], SIGNED_IN, &[], &alice), 1);
    assert_eq!(read(&at, "bytes=0-", &bob).status, 206);
    assert_eq!((stats(&bob).bytes_out, stats(&alice).public_out), (2000, 0));
    assert_eq!(
        state(&read(&at, "bytes=0-", &[])),
        (401, wire::state::SIGN_IN.to_string())
    );
    // A reader's ticket is of a later version: refused by its word.
    assert_eq!(
        state(&read(&format!("{at}?t=abc"), "bytes=0-", &bob)),
        (400, wire::state::UNKNOWN_FEATURE.to_string())
    );

    // ---- LEVEL 1, PUBLIC: anyone, no sign-in. THE OWNER PAYS: marking it public is accepting that.
    assert_eq!(permit(all.clone(), PUBLIC, &[], &alice), 4);
    let list: wire::BlockList =
        psio::from_pssz(&ask(&chain, AT, "GET", "/blocks", vec![], &alice).body).unwrap();
    assert!(list.blocks.len() == 4 && list.blocks.iter().all(|b| b.read == PUBLIC));

    // ---- read by anyone, in parts: each answer is the bytes of one block
    let whole = read(&at, "", &[]);
    assert_eq!(
        (
            whole.status,
            header(&whole, "X-Files-Size").as_deref(),
            header(&whole, "Accept-Ranges").as_deref()
        ),
        (400, Some("3500"), Some("bytes")),
        "a file of several blocks is asked for with Range"
    );
    for (range, status, content_range, file_sent) in [
        (
            "bytes=0-",
            206,
            "bytes 0-999/3500",
            format!("{};0;1000", block_file(0)),
        ),
        (
            "bytes=1500-1599",
            206,
            "bytes 1500-1599/3500",
            format!("{};500;100", block_file(1)),
        ),
        (
            "bytes=2990-3200",
            206,
            "bytes 2990-2999/3500",
            format!("{};1990;10", block_file(1)),
        ),
        (
            "bytes=3000-",
            206,
            "bytes 3000-3499/3500",
            format!("{};0;500", block_file(2)),
        ),
        (
            "bytes=-1",
            206,
            "bytes 3499-3499/3500",
            format!("{};499;1", block_file(2)),
        ),
    ] {
        let reply = read(&at, range, &[]);
        assert_eq!(
            (reply.status, header(&reply, "Content-Range").as_deref()),
            (status, Some(content_range)),
            "{range}: {}",
            says(&reply)
        );
        if !sent(&reply).is_empty() {
            assert_eq!(sent(&reply), file_sent, "{range}");
        }
    }
    let past = read(&at, "bytes=3500-", &[]);
    assert_eq!(
        (past.status, header(&past, "Content-Range").as_deref()),
        (416, Some("bytes */3500"))
    );
    // One block is answered whole without a Range, and in part with one.
    let one = read(&leaf_at(0), "", &[]);
    assert_eq!((one.status, header(&one, "Content-Range")), (200, None));
    assert_eq!(read(&leaf_at(0), "bytes=10-19", &[]).status, 206);
    // WHATEVER THE BYTES ARE, A BROWSER NEVER RUNS THEM; any page may show them.
    assert_eq!(
        header(&one, "X-Content-Type-Options").as_deref(),
        Some("nosniff")
    );
    assert!(header(&one, "Content-Security-Policy")
        .unwrap()
        .starts_with("sandbox"));
    assert_eq!(
        header(&one, "Access-Control-Allow-Origin").as_deref(),
        Some("*")
    );
    assert_eq!(one.contentType, "application/octet-stream");
    assert_eq!(
        read(&format!("{}?type=video/mp4", leaf_at(0)), "", &[]).contentType,
        "video/mp4"
    );
    assert_eq!(
        read(&format!("{}?type=text/html", leaf_at(0)), "", &[]).contentType,
        "application/octet-stream"
    );
    // Not under another account's name, nor another app's.
    assert_eq!(
        read(&format!("/read/bob/{APP}/{file}"), "bytes=0-", &[]).status,
        401
    );
    assert_eq!(
        read(&format!("/read/alice/chat/{file}"), "bytes=0-", &[]).status,
        401
    );

    assert_eq!(
        (
            header(&one, "Cache-Control").as_deref(),
            header(&one, "Referrer-Policy").as_deref()
        ),
        (Some("public, max-age=3600"), Some("no-referrer"))
    );

    // ---- WHO IS COUNTED for a public file: its owner, whoever reads (signed in or not)
    let read_so_far = 1000 + 100 + 10 + 500 + 1 + 1000 + 10 + 1000 + 1000;
    let hers = stats(&alice);
    assert_eq!((hers.public_out, hers.bytes_out), (read_so_far, 1000));
    assert_eq!(read(&at, "bytes=1000-", &bob).status, 206);
    assert_eq!(stats(&alice).public_out, read_so_far + 2000);
    assert_eq!(
        stats(&bob).bytes_out,
        2000,
        "a public file costs its reader nothing"
    );
    // The owner's own reads, in part too.
    let mine = read(
        &format!("/block/{}", cid(&leaves[1])),
        "bytes=100-199",
        &alice,
    );
    assert_eq!(
        (mine.status, header(&mine, "Content-Range").as_deref()),
        (206, Some("bytes 100-199/2000"))
    );
    assert_eq!(stats(&alice).bytes_out, 1100);

    // ---- WHAT BOUNDS IT: what the account paid in advance (none here: deposits are not built) plus what the
    // host lets an account run up, `credit_limit` IN THE HOST'S LISTING ON CHAIN. At a price of one unit a byte
    // moved, the month's charge is the bytes moved (stored, read, read by others from her public files).
    const UNIT_A_BYTE: u64 = wire::GB as u64;
    let was = stats(&alice);
    assert_eq!(
        (was.credit_limit, was.balance, was.charge, was.owed),
        (4, None, 0, 0),
        "at 2 a gigabyte, nothing yet; deposits are not set up on this chain"
    );
    let used = was.bytes_in + was.bytes_out + was.public_out;
    hosts::Wrapper::push_from(&chain, HOSTA)
        .register(1, UNIT_A_BYTE, 0, used)
        .get()
        .unwrap();
    chain.start_block();
    let now_is = stats(&alice);
    assert_eq!((now_is.charge, now_is.credit_limit), (used, used));
    assert_eq!(
        read(&at, "bytes=0-0", &[]).status,
        206,
        "at the limit, not over it"
    );
    let refused = read(&at, "bytes=0-", &[]);
    assert_eq!(
        (refused.status, header(&refused, "X-Files-State").as_deref()),
        (429, Some(wire::state::OVER_ALLOWANCE)),
        "{}",
        says(&refused)
    );
    // The answer says what was used and what the host allows (no balance: this node reads no deposits).
    assert_eq!(
        (
            header(&refused, "X-Files-Owed"),
            header(&refused, "X-Files-Grace"),
            header(&refused, "X-Files-Balance")
        ),
        (Some((used + 1).to_string()), Some(used.to_string()), None)
    );
    assert_eq!(
        read(&format!("/block/{}", cid(&leaves[1])), "", &alice).status,
        429
    );
    // AND NOTHING NEW IS STORED for it (the same bound).
    let fresh = b"one more block, while nothing is left".to_vec();
    let refused_write = ask(
        &chain,
        AT,
        "POST",
        &format!("/block/{}", cid(&fresh)),
        fresh.clone(),
        &alice,
    );
    assert_eq!(
        (
            refused_write.status,
            header(&refused_write, "X-Files-State").as_deref()
        ),
        (429, Some(wire::state::OVER_ALLOWANCE))
    );
    // A block she keeps already is refused the same: sending it again is traffic too.
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&leaves[1])),
            leaves[1].clone(),
            &alice
        )
        .status,
        429
    );
    assert_eq!(
        read(&at, "bytes=0-", &bob).status,
        429,
        "signed in or not: a public file is its owner's to pay"
    );
    assert_eq!(
        stats(&alice).public_out,
        read_so_far + 2000 + 1,
        "a refused read is not counted"
    );
    // ---- THE NODE'S ADMINISTRATOR SETS WHAT ONE ACCOUNT MAY RUN UP: more, less, nothing, or no limit at all
    let grace = |body: &str| -> serde_json::Value {
        serde_json::from_slice(
            &ask(
                &chain,
                "x-files.\0",
                "POST",
                "/grace",
                body.as_bytes().to_vec(),
                &[],
            )
            .body,
        )
        .unwrap()
    };
    let outsider = chain
        .http(&HttpRequest {
            host: AT.into(),
            method: "POST".into(),
            target: "/grace".to_string().into(),
            contentType: "application/json".into(),
            headers: vec![HttpHeader::new("Forwarded", "for=203.0.113.9")],
            body: br#"{"account":"alice","unlimited":true}"#.to_vec().into(),
        })
        .unwrap();
    assert_ne!(outsider.status, 200, "only the node's administrator");
    assert_eq!(read(&at, "bytes=0-0", &[]).status, 429);
    // Raised: she reads again, and her numbers say the figure in force.
    let listed = grace(&format!(r#"{{"account":"alice","grace":{}}}"#, used + 10));
    assert_eq!(
        (
            listed["default"].as_u64(),
            listed["accounts"][0]["account"].as_str(),
            listed["accounts"][0]["grace"].as_u64()
        ),
        (Some(used), Some("alice"), Some(used + 10))
    );
    assert_eq!(
        (
            stats(&alice).grace,
            stats(&alice).credit_limit,
            stats(&alice).unlimited
        ),
        (used + 10, used, false)
    );
    assert_eq!(read(&at, "bytes=0-0", &[]).status, 206);
    // Lowered to nothing: refused, with that figure.
    grace(r#"{"account":"alice","grace":0}"#);
    let refused = read(&at, "bytes=0-0", &[]);
    assert_eq!(
        (refused.status, header(&refused, "X-Files-Grace").as_deref()),
        (429, Some("0"))
    );
    // Bob is not hers to stop: the host's own figure holds for him.
    assert_eq!(stats(&bob).grace, used);
    // No limit: never refused; still counted, and the statement says so.
    grace(r#"{"account":"alice","unlimited":true}"#);
    let before = stats(&alice).public_out;
    assert_eq!(read(&at, "bytes=0-", &[]).status, 206);
    assert_eq!(
        (stats(&alice).public_out, stats(&alice).unlimited),
        (before + 1000, true)
    );
    let carried: wire::SignedStatement =
        psio::from_pssz(&ask(&chain, AT, "GET", "/statement", vec![], &alice).body).unwrap();
    assert_eq!(
        wire::check_statement(&carried, "hosta", DOMAIN, "alice", APP, &key),
        Ok(())
    );
    assert_eq!(
        (carried.statement.unlimited, carried.statement.public_out),
        (true, before + 1000)
    );
    assert_eq!(
        ask(
            &chain,
            "x-files.\0",
            "POST",
            "/grace",
            br#"{"account":"alice","grace":5,"unlimited":true}"#.to_vec(),
            &[]
        )
        .status,
        400
    );
    // Cleared: the host's own figure again.
    assert_eq!(
        grace(r#"{"account":"alice"}"#)["accounts"]
            .as_array()
            .map(Vec::len),
        Some(0)
    );
    assert_eq!(
        (stats(&alice).grace, stats(&alice).unlimited),
        (used, false)
    );
    assert_eq!(read(&at, "bytes=0-0", &[]).status, 429);
    // What bob pays for himself he still reads: he has used less.
    assert_eq!(permit(vec![file_id.clone()], SIGNED_IN, &[], &alice), 1);
    assert_eq!(read(&at, "bytes=0-", &bob).status, 206);
    assert_eq!(permit(vec![file_id.clone()], PUBLIC, &[], &alice), 1);
    // Nothing is deleted, and permissions and the statement do not stop; storing does, as reading does.
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(b"more")),
            b"more".to_vec(),
            &alice
        )
        .status,
        429
    );
    assert_eq!(
        ask(&chain, AT, "GET", "/statement", vec![], &alice).status,
        200
    );
    // ---- PAID IN ADVANCE: her deposit for this host, in the token ledger on chain, is what she has beside the
    // host's own figure. The node reads the ledger's row itself.
    use psibase::services::tokens::{Address, Wrapper as Tokens};
    let token = Tokens::push_from(&chain, CAROL)
        .create(
            psibase::services::token_types::Precision::new(4).unwrap(),
            1_000_000_000.into(),
        )
        .get()
        .unwrap();
    Tokens::push_from(&chain, CAROL)
        .mint(token, 10_000_000.into(), "".into())
        .get()
        .unwrap();
    for who in [ALICE, HOSTA] {
        Tokens::push_from(&chain, who).accept(token).get().unwrap();
        Tokens::push_from(&chain, who)
            .setState(token, psibase::services::tokens::STATE_ACCEPT)
            .get()
            .unwrap();
    }
    Tokens::push_from(&chain, CAROL)
        .transfer(
            token,
            Address::own(CAROL),
            Address::own(ALICE),
            5_000_000.into(),
            "".into(),
            vec![],
            0,
            0,
        )
        .get()
        .unwrap();
    hosts::Wrapper::push_from(&chain, hosts::Wrapper::SERVICE)
        .setToken(token)
        .get()
        .unwrap();
    chain.start_block();
    let before = stats(&alice);
    let (owed, allowed) = (before.owed, before.grace);
    assert_eq!(before.balance, Some(0), "set up, and nothing paid");
    assert!(owed > allowed);
    assert_eq!(read(&at, "bytes=0-0", &[]).status, 429);
    // She pays in what she is over by, and 500: her own transfer, to her deposit's address for this host.
    let paid = owed - allowed + 500;
    Tokens::push_from(&chain, ALICE)
        .transfer(
            token,
            Address::own(ALICE),
            hosts::deposits::address(hosts::Wrapper::SERVICE, ALICE, HOSTA),
            paid.into(),
            "".into(),
            vec![],
            0,
            0,
        )
        .get()
        .unwrap();
    chain.start_block();
    // NO CAP, NO DEPOSIT: until she says how much this host may draw in a month, the chain lets it draw none
    // of it, and its node counts none of it.
    assert_eq!(stats(&alice).balance, Some(0));
    assert_eq!(read(&at, "bytes=0-0", &[]).status, 429);
    hosts::Wrapper::push_from(&chain, ALICE)
        .setCap(HOSTA, 10_000_000)
        .get()
        .unwrap();
    chain.start_block();
    assert_eq!(
        (stats(&alice).balance, stats(&alice).owed),
        (Some(paid), owed)
    );
    assert_eq!(
        read(&at, "bytes=0-99", &[]).status,
        206,
        "500 left: she reads"
    );
    // THE HOST DRAWS what she owed, naming the month and the statement it signed. What is left to her is the
    // same: what she paid is less by it, and so is what she owes.
    let stated: wire::SignedStatement =
        psio::from_pssz(&ask(&chain, AT, "GET", "/statement", vec![], &alice).body).unwrap();
    assert_eq!(
        (stated.statement.balance, stated.statement.owed),
        (Some(paid), owed + 100)
    );
    let drawn = paid - 50;
    hosts::Wrapper::push_from(&chain, HOSTA)
        .claim(
            ALICE,
            account!("ipfs"),
            stated.statement.period,
            drawn,
            Checksum256::from(wire::statement_digest(&stated.statement)),
        )
        .get()
        .unwrap();
    chain.start_block();
    let after = stats(&alice);
    assert_eq!((after.balance, after.owed), (Some(50), owed + 100 - drawn));
    assert_eq!(
        read(&at, "bytes=0-399", &[]).status,
        206,
        "400 more: exactly what she has"
    );
    assert_eq!(
        read(&at, "bytes=0-0", &[]).status,
        206,
        "at the limit, not over it"
    );
    let spent = read(&at, "bytes=0-0", &[]);
    assert_eq!(
        (
            spent.status,
            header(&spent, "X-Files-Owed"),
            header(&spent, "X-Files-Balance"),
            header(&spent, "X-Files-Grace")
        ),
        (
            429,
            Some((allowed + 51).to_string()),
            Some("50".to_string()),
            Some(allowed.to_string())
        )
    );
    // The host cannot draw more than is there, whatever she owes.
    assert!(hosts::Wrapper::push_from(&chain, HOSTA)
        .claim(
            ALICE,
            account!("ipfs"),
            stated.statement.period,
            51,
            Checksum256::from([0u8; 32])
        )
        .get()
        .is_err());
    // A NOTICE, AND WHAT THE HOST RELIES ON (`hosts::deposits::relied_on`). She pays in 1,000: she reads. She
    // gives notice: what is under the notice is money that leaves, so nothing new is used against it, and she
    // is at her limit again. What she pays in AFTER the notice is not freed by it: the host relies on that.
    let pay = |amount: u64| {
        Tokens::push_from(&chain, ALICE)
            .transfer(
                token,
                Address::own(ALICE),
                hosts::deposits::address(hosts::Wrapper::SERVICE, ALICE, HOSTA),
                amount.into(),
                "".into(),
                vec![],
                0,
                0,
            )
            .get()
            .unwrap();
        chain.start_block();
    };
    pay(1_000);
    assert_eq!(stats(&alice).balance, Some(1_050));
    assert_eq!(read(&at, "bytes=0-0", &[]).status, 206);
    hosts::Wrapper::push_from(&chain, ALICE)
        .giveNotice(HOSTA)
        .get()
        .unwrap();
    chain.start_block();
    assert_eq!(
        stats(&alice).balance,
        Some(0),
        "all of it is under the notice"
    );
    let leaving = read(&at, "bytes=0-0", &[]);
    assert_eq!(
        (leaving.status, header(&leaving, "X-Files-Balance")),
        (429, Some("0".to_string()))
    );
    pay(300);
    assert_eq!(
        stats(&alice).balance,
        Some(300),
        "paid in after the notice: relied on"
    );
    assert_eq!(read(&at, "bytes=0-0", &[]).status, 206);
    hosts::Wrapper::push_from(&chain, ALICE)
        .cancelNotice(HOSTA)
        .get()
        .unwrap();
    chain.start_block();
    assert_eq!(
        stats(&alice).balance,
        Some(1_350),
        "the notice taken back: all of it again"
    );
    // The host raises what it allows, in its listing: she reads again.
    hosts::Wrapper::push_from(&chain, HOSTA)
        .register(1, 2, 3_000, 4)
        .get()
        .unwrap();
    chain.start_block();
    assert_eq!(read(&at, "bytes=0-99", &[]).status, 206);

    // ---- TAKEN BACK: the owner alone again, as a block is when stored
    assert_eq!(permit(all.clone(), LIST, &[], &alice), 4);
    assert_eq!(read(&at, "bytes=0-", &[]).status, 401);
    assert_eq!(read(&leaf_at(0), "", &bob).status, 404);
    let list: wire::BlockList =
        psio::from_pssz(&ask(&chain, AT, "GET", "/blocks", vec![], &alice).body).unwrap();
    assert!(list.blocks.iter().all(|b| b.read == LIST));

    // ---- THE RELAY: none until the node's owner says where it is
    let none = ask(&chain, AT, "GET", "/ice", vec![], &alice);
    assert_eq!(
        (none.status, header(&none, "X-Files-State").as_deref()),
        (404, Some(wire::state::NO_RELAY))
    );
    assert_eq!(
        ask(
            &chain,
            "x-files.\0",
            "POST",
            "/config",
            br#"{"account":"hosta","relay":["http://x"]}"#.to_vec(),
            &[]
        )
        .status,
        400
    );
    const SECRET: &str = "the relay's and this node's own secret";
    let set = ask(&chain, "x-files.\0", "POST", "/config", br#"{"account":"hosta","relay":["stun:turn.psibase.io:3478","turn:turn.psibase.io:3478?transport=udp","turns:turn.psibase.io:5349?transport=tcp"]}"#.to_vec(), &[]);
    assert_eq!(set.status, 200, "{}", says(&set));
    assert!(says(&set).contains("turns:turn.psibase.io:5349"));
    // The relay's secret is given with the host's key, to the node's memory: until then, no credential.
    let none = ask(&chain, AT, "GET", "/ice", vec![], &alice);
    assert_eq!(
        (none.status, header(&none, "X-Files-State").as_deref()),
        (503, Some(wire::state::LOCKED))
    );
    assert_eq!(
        ask(
            &chain,
            "x-files.\0",
            "POST",
            "/unlock",
            format!(
                r#"{{"secret":"{}","relay_secret":"short"}}"#,
                wire::hex(&HOST_SECRET)
            )
            .into_bytes(),
            &[]
        )
        .status,
        400
    );
    let given = ask(
        &chain,
        "x-files.\0",
        "POST",
        "/unlock",
        format!(
            r#"{{"secret":"{}","relay_secret":"{SECRET}"}}"#,
            wire::hex(&HOST_SECRET)
        )
        .into_bytes(),
        &[],
    );
    assert_eq!(given.status, 200, "{}", says(&given));
    assert!(
        !says(&given).contains(SECRET)
            && !says(&ask(&chain, "x-files.\0", "GET", "/config", vec![], &[])).contains(SECRET),
        "no door answers the secret"
    );
    let who: wire::WhoAmI =
        psio::from_pssz(&ask(&chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    assert!(who.features.iter().any(|f| f == "ice"));
    assert_eq!(
        ask(&chain, AT, "GET", "/ice", vec![], &[]).status,
        401,
        "only for an account with a session"
    );
    let ice: wire::Ice =
        psio::from_pssz(&ask(&chain, AT, "GET", "/ice", vec![], &alice).body).unwrap();
    assert_eq!(ice.urls.len(), 3);
    let now = now_ms(&chain);
    assert!(
        ice.expires_ms > now + 50 * 60 * 1000 && ice.expires_ms <= now + 70 * 60 * 1000,
        "about an hour"
    );
    assert_eq!(
        ice.username,
        wire::ice_username(ice.expires_ms, "alice", APP)
    );
    // What the relay computes from the name and the secret it shares.
    assert_eq!(
        ice.credential,
        wire::ice_credential(SECRET.as_bytes(), &ice.username)
    );
    assert_eq!(ice.refresh_ms, wire::ICE_REFRESH_MS);
    // Not without end.
    let mut last = 200;
    for _ in 0..wire::ICE_PER_HOUR {
        last = ask(&chain, AT, "GET", "/ice", vec![], &alice).status;
    }
    assert_eq!(last, 429);
    let often = ask(&chain, AT, "GET", "/ice", vec![], &alice);
    assert_eq!(
        header(&often, "X-Files-State").as_deref(),
        Some(wire::state::TOO_OFTEN)
    );
    assert_eq!(
        ask(&chain, AT, "GET", "/ice", vec![], &bob).status,
        200,
        "each account by itself"
    );

    // ---- WHAT THE RELAY CARRIED, reported by the node's owner, counted once
    let report = format!(
        r#"{{"entries":[{{"id":"session-1","username":"{0}","bytes":5000}},{{"id":"session-1","username":"{0}","bytes":5000}},{{"id":"session-2","username":"somebody else's user","bytes":9}}]}}"#,
        ice.username
    );
    let outsider = chain
        .http(&HttpRequest {
            host: AT.into(),
            method: "POST".into(),
            target: "/relay-usage".to_string().into(),
            contentType: "application/json".into(),
            headers: vec![HttpHeader::new("Forwarded", "for=203.0.113.9")],
            body: report.clone().into_bytes().into(),
        })
        .unwrap();
    assert_ne!(outsider.status, 200, "only the node's owner reports");
    let counted: serde_json::Value = serde_json::from_slice(
        &ask(
            &chain,
            "x-files.\0",
            "POST",
            "/relay-usage",
            report.clone().into_bytes(),
            &[],
        )
        .body,
    )
    .unwrap();
    assert_eq!(
        (
            counted["counted"].as_u64(),
            counted["counted_before"].as_u64(),
            counted["not_ours"].as_u64()
        ),
        (Some(1), Some(1), Some(1))
    );
    let again: serde_json::Value = serde_json::from_slice(
        &ask(
            &chain,
            "x-files.\0",
            "POST",
            "/relay-usage",
            report.into_bytes(),
            &[],
        )
        .body,
    )
    .unwrap();
    assert_eq!(
        again["counted"].as_u64(),
        Some(0),
        "the same report again adds nothing"
    );
    assert_eq!(stats(&alice).relay_bytes, 5000);

    // ---- THE STATEMENT: the host's signed word, which the account checks against the key on chain
    let reply = ask(&chain, AT, "GET", "/statement", vec![], &alice);
    assert_eq!(reply.status, 200, "{}", says(&reply));
    let signed: wire::SignedStatement = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(
        wire::check_statement(&signed, "hosta", DOMAIN, "alice", APP, &key),
        Ok(())
    );
    let (s, now_stats) = (&signed.statement, stats(&alice));
    assert_eq!(s.period, wire::period_of(now_ms(&chain)));
    assert!(!s.closed);
    assert_eq!(
        (
            s.bytes,
            s.blocks,
            s.bytes_in,
            s.bytes_out,
            s.public_out,
            s.relay_bytes
        ),
        (
            now_stats.bytes,
            now_stats.blocks,
            now_stats.bytes_in,
            now_stats.bytes_out,
            now_stats.public_out,
            5000
        )
    );
    assert_eq!(
        (s.storage_price, s.net_price, s.cpu_price),
        (3_000, 2, 1),
        "the prices of the host's row on chain"
    );
    assert_eq!(s.grace, 4, "what the host lets an account run up");
    assert!(s.balance.is_some());
    assert!(s.block > 0);
    // Bob's statement is not hers, and hers does not pass as his.
    let his: wire::SignedStatement =
        psio::from_pssz(&ask(&chain, AT, "GET", "/statement", vec![], &bob).body).unwrap();
    assert_eq!(
        wire::check_statement(&his, "hosta", DOMAIN, "bob", APP, &key),
        Ok(())
    );
    assert!(wire::check_statement(&signed, "hosta", DOMAIN, "bob", APP, &key).is_err());
    assert_eq!(
        ask(&chain, AT, "GET", "/statement", vec![], &[]).status,
        401
    );
    // The months there are: this one. A month to come is not asked for; one in which nothing was kept has none.
    let months: wire::Periods =
        psio::from_pssz(&ask(&chain, AT, "GET", "/statements", vec![], &alice).body).unwrap();
    assert_eq!(months.periods, vec![s.period]);
    assert_eq!(
        ask(
            &chain,
            AT,
            "GET",
            "/statement?period=999912",
            vec![],
            &alice
        )
        .status,
        400
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "GET",
            "/statement?period=202001",
            vec![],
            &alice
        )
        .status,
        404
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "GET",
            &format!("/statement?period={}", s.period),
            vec![],
            &alice
        )
        .status,
        200
    );
    Ok(())
}

/// THE OWNER'S RULE, held to the source: this service uses a secret only inside `service::vault`. Outside it
/// nothing reads the stand-in's row, signs, or MACs.
#[test]
fn no_secret_is_used_outside_the_vault() {
    let source = include_str!("lib.rs");
    let from = source.find("    mod vault {").expect("the vault");
    let to = from + source[from..].find("\n    }\n").expect("its end");
    let outside = format!("{}{}", &source[..from], &source[to..]);
    for word in [
        "host_sign(",
        "hmac_sha256(",
        "hmac_sha1(",
        "ice_credential(",
        "HeldTable::",
        "stand_in::held",
        "stand_in::key",
    ] {
        assert!(!outside.contains(word), "{word} outside the vault");
        assert!(
            source[from..to].contains(word) || word == "ice_credential(",
            "{word} is the vault's"
        );
    }
    // The stand-in's two doors are the only callers of its filling and emptying.
    assert_eq!(
        (
            outside.matches("stand_in::fill(").count(),
            outside.matches("stand_in::empty(").count()
        ),
        (1, 1)
    );
}
