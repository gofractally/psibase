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
    ["/config", "/relay-usage", "/grace"]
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
    u64::from(status.current.time.ticks()) * 1000
}

/// A chain with the host registered at psibase.io and this node configured as it, by an administrator who
/// signed in: the node's vault is made and open. Returns the accounts' vault (the played one of the people,
/// not the node's).
fn set_up(chain: &mut Chain) -> Vault {
    // AN ADMINISTRATOR SIGNS IN FIRST: a node installs a service and takes its configuration only from an
    // administrator, and there is one once the node's vault is made and open. (The key in it is this vault's
    // own, new with every chain.)
    chain.unlock_vault();
    // x-files is not one of a node's default services: its owner installs it.
    chain.install_local(&["XFiles"]);
    // The service reads the wall clock and refuses when the head block is
    // old, so the simulated chain is brought to now (a block's time is a
    // whole number of seconds: the second that has begun).
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    chain.start_block_at(psibase::BlockTime::from_ticks(u32::try_from(wall).unwrap()));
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
    assert_eq!(who.account.as_str(), "");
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
    for door in ["/config", "/grace", "/relay-usage"] {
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
    vault
}

/// The node's own word about its vault and its key (`GET /config`).
fn config_of(chain: &Chain) -> serde_json::Value {
    serde_json::from_slice(&ask(chain, "x-files.\0", "GET", "/config", vec![], &[]).body).unwrap()
}

/// With the vault locked the node has no administrator, and the owner's door (`/config`) answers as to
/// anybody who is none: refused, and nothing of the node in the answer.
fn config_is_refused(chain: &Chain) {
    for (method, body) in [
        ("GET", Vec::new()),
        ("POST", br#"{"account":"hostb"}"#.to_vec()),
    ] {
        let refused = ask(chain, "x-files.\0", method, "/config", body, &[]);
        assert!(
            refused.status == 401 && !says(&refused).contains("host"),
            "{method} /config with the vault locked: {} {}",
            refused.status,
            says(&refused)
        );
    }
}

/// [`set_up`], and the host's key published: THE KEY IS THE NODE'S VAULT'S, read from the node's own word
/// (`GET /config`) and from nowhere else. Returns the people's vault and the host's key.
fn host(chain: &mut Chain) -> (Vault, Vec<u8>) {
    let vault = set_up(chain);
    let config = config_of(chain);
    assert_eq!(
        config["published"].as_bool(),
        Some(false),
        "nothing is on chain yet"
    );
    // (The door answers an administrator, and there is one only while the vault is open: it has no word for
    // a vault that is not.)
    assert!(
        config.get("locked").is_none() && config.get("vault").is_none(),
        "{config}"
    );
    let key = wire::from_hex(config["key"].as_str().unwrap()).unwrap();
    assert_eq!(key.len(), 33);
    hosts::Wrapper::push_from(chain, HOSTA)
        .setKey(key.clone())
        .get()
        .unwrap();
    chain.start_block();
    assert_eq!(config_of(chain)["published"].as_bool(), Some(true));
    (vault, key)
}

/// THE SERVICE WITH ITS KEYS AND WITHOUT THEM, at the host's doors. WITHOUT (the vault locked under it):
/// whatever needs a key is refused in words, 503 `locked`, and the rest is answered. WITH (the vault open): the
/// host's key is the vault's, the same after a lock and an unlock, and it signs. A host that crashed, signed
/// with a key of its own making, showed a key or said "unlocked" while it could not sign, or called a key
/// published that is not the one on chain, fails here.
///
/// THIS IS NOT WHAT A VISITOR OF A LOCKED NODE GETS. On a real node whose vault is locked the node's own gate
/// refuses first and answers only the admin service, so none of this service's code runs there; that gate is
/// tested with the node. The tester has no such gate (`lock_vault` locks the vault and nothing else), so what
/// is shown here is the service alone when the vault under it gives it no key. A node that never had a vault
/// is no state of these tests either: nothing is installed on one. (What the service does with the vault's
/// answer "the node has no vault yet" is held by the wire crate's tests, against a played vault.)
#[psibase::test_case(packages("Hosts", "KeyRoots"))]
fn the_host_signs_with_the_nodes_vault_and_the_service_refuses_in_words_without_its_keys(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let people = set_up(&mut chain);
    // ---- THE SERVICE WITHOUT ITS KEYS: installed and configured, and the vault under it locked.
    chain.lock_vault();
    // THE OWNER'S DOOR ANSWERS NOBODY: with the vault locked there is no administrator, and the door says
    // nothing of the node (no account, no key, no state) to anybody else.
    config_is_refused(&chain);
    // WHO IT IS needs no key: answered, with no key in it.
    let who: wire::WhoAmI =
        psio::from_pssz(&ask(&chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    assert_eq!(
        (who.account.as_str(), who.domains.clone(), who.key.len()),
        ("hosta", vec![DOMAIN.to_string()], 0)
    );
    // A CHALLENGE needs the key: 503 `locked`, in words, to be asked again.
    let locked = ask(
        &chain,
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
        (
            locked.status,
            header(&locked, "X-Files-State").as_deref(),
            header(&locked, "Retry-After").is_some(),
            says(&locked).contains("vault")
        ),
        (503, Some(wire::state::LOCKED), true, true),
        "{}",
        says(&locked)
    );
    // A SESSION needs the nonce's tag: the same, whatever statement is sent.
    let session = ask(
        &chain,
        AT,
        "POST",
        "/session",
        psio::to_pssz(&wire::SessionRequest::default()),
        &[],
    );
    assert_eq!(
        (session.status, header(&session, "X-Files-State").as_deref()),
        (503, Some(wire::state::LOCKED)),
        "{}",
        says(&session)
    );
    // WHAT NEEDS A SESSION is refused as to anybody with none (there can be none: no challenge is answered).
    assert_eq!(ask(&chain, AT, "GET", "/stats", vec![], &[]).status, 401);
    // THE DOORS THAT TOOK A KEY FROM THE OPERATOR'S HAND ARE GONE: nothing answers there, and the node is as
    // locked afterwards as before.
    for gone in ["/unlock", "/lock"] {
        let reply = ask_with(
            &chain,
            "x-files.\0",
            "POST",
            &format!("{}{gone}", wire::PATH),
            format!(r#"{{"secret":"{}"}}"#, wire::hex(&[0x5a; 32])).into_bytes(),
            &[],
            &[],
        );
        let bare = chain
            .http(&HttpRequest {
                host: "x-files.\0".into(),
                method: "POST".into(),
                target: gone.to_string().into(),
                contentType: "application/json".into(),
                headers: vec![],
                body: format!(r#"{{"secret":"{}"}}"#, wire::hex(&[0x5a; 32]))
                    .into_bytes()
                    .into(),
            })
            .unwrap();
        assert!(
            reply.status >= 400 && bare.status >= 400 && bare.status != 503,
            "{gone}: {} {}",
            reply.status,
            bare.status
        );
    }
    let who: wire::WhoAmI =
        psio::from_pssz(&ask(&chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    assert_eq!(who.key.len(), 0, "still without a key");

    // ---- THE VAULT IS OPEN AGAIN: the host has a key, made by the vault.
    chain.unlock_vault();
    let config = config_of(&chain);
    assert_eq!(
        (
            config["epoch"].as_u64(),
            config["next_key"].is_null(),
            config["published"].as_bool()
        ),
        (Some(0), true, Some(false)),
        "open, the first key, no rotation prepared, and nothing on chain yet: {config}"
    );
    let key = wire::from_hex(config["key"].as_str().unwrap()).unwrap();
    assert_eq!(key.len(), 33);
    let who: wire::WhoAmI =
        psio::from_pssz(&ask(&chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    assert_eq!(
        who.key, key,
        "the key it says it is is the key of its vault"
    );
    // IT SIGNS WITH THAT KEY (`challenge` checks the answer under the key given).
    challenge(&chain, &key, 3);
    // PUBLISHED is the chain's key being that key, and nothing less: another host's key on chain is not it.
    let other = wire::played::host_public(&[9u8; 32]).unwrap().to_vec();
    for (on_chain, published) in [(&other, false), (&key, true)] {
        hosts::Wrapper::push_from(&chain, HOSTA)
            .setKey(on_chain.clone())
            .get()
            .unwrap();
        chain.start_block();
        assert_eq!(config_of(&chain)["published"].as_bool(), Some(published));
    }
    let alice = open(&chain, &people, &key, ALICE, 4);
    assert_eq!(ask(&chain, AT, "GET", "/stats", vec![], &alice).status, 200);

    // ---- THE SERVICE WITHOUT ITS KEYS AGAIN, after it had them (the vault locked under it; on a real node
    // the node's gate would refuse before this service is asked): no key is shown, nothing is signed, in the
    // vault's words.
    chain.lock_vault();
    config_is_refused(&chain);
    let who: wire::WhoAmI =
        psio::from_pssz(&ask(&chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    assert_eq!((who.account.as_str(), who.key.len()), ("hosta", 0));
    let locked = ask(
        &chain,
        AT,
        "POST",
        "/challenge",
        psio::to_pssz(&wire::Challenge {
            nonce: vec![5; 32],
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
    // WHAT NEEDS NO KEY GOES ON: a session opened before is still a session, and its account is answered.
    assert_eq!(ask(&chain, AT, "GET", "/stats", vec![], &alice).status, 200);

    // ---- UNLOCKED AGAIN: the same vault, so the same key, still the one on chain; and it signs.
    chain.unlock_vault();
    let config = config_of(&chain);
    assert_eq!(
        (
            config["key"].as_str().and_then(wire::from_hex),
            config["published"].as_bool()
        ),
        (Some(key.clone()), Some(true))
    );
    challenge(&chain, &key, 6);
    Ok(())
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
    statement_in(chain, vault, account, APP, answer)
}

/// The same for a session in any app: signed by the account's key in THAT app.
fn statement_in(
    chain: &Chain,
    vault: &Vault,
    account: AccountNumber,
    app: &str,
    answer: &wire::ChallengeAnswer,
) -> wire::SessionRequest {
    let session = wire::Session {
        host: "hosta".into(),
        domain: DOMAIN.into(),
        account: account.to_string(),
        app: app.into(),
        expires_ms: now_ms(chain) + 30 * 60 * 1000,
        host_nonce: answer.signed.host_nonce.clone(),
    };
    let signature = vault.sign(
        account,
        app,
        wire::context::SESSION,
        &wire::session_digest(&session),
    );
    wire::SessionRequest { session, signature }
}

/// What the host answers to a session asked in `app`.
fn open_in(
    chain: &Chain,
    vault: &Vault,
    key: &[u8],
    account: AccountNumber,
    app: &str,
    nonce: u8,
) -> HttpReply {
    let answer = challenge(chain, key, nonce);
    ask(
        chain,
        AT,
        "POST",
        "/session",
        psio::to_pssz(&statement_in(chain, vault, account, app, &answer)),
        &[],
    )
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
    let (_, stranger) = (0, wire::played::host_public(&[9u8; 32]).unwrap());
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

    // A SESSION ENDS WHEN THE ACCOUNT'S KEY ROOTS CHANGE (M14 of the review: it went on for up to an hour, for
    // reads and stores). Alice and bob each have a session; alice replaces her roots (any other valid pair:
    // here the pair of another seed). Hers is a session no more, at once; bob's is untouched; and a statement
    // signed by her key of before opens nothing.
    let hers = open(&chain, &vault, &key, ALICE, 8);
    let his = open(&chain, &vault, &key, BOB, 9);
    assert_eq!(ask(&chain, AT, "GET", "/stats", vec![], &hers).status, 200);
    let (enc, sig) = vault.roots(CAROL);
    key_roots::Wrapper::push_from(&chain, ALICE)
        .set(1, keys::SUITE, enc, sig)
        .get()
        .unwrap();
    chain.start_block();
    assert_eq!(
        ask(&chain, AT, "GET", "/stats", vec![], &hers).status,
        401,
        "the session of the keys that were replaced"
    );
    assert_eq!(ask(&chain, AT, "GET", "/stats", vec![], &his).status, 200);
    let again = challenge(&chain, &key, 10);
    let old_key = statement(&chain, &vault, ALICE, &again);
    let reply = ask(&chain, AT, "POST", "/session", psio::to_pssz(&old_key), &[]);
    assert_eq!(reply.status, 403, "{}", says(&reply));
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
    // WHAT THE LIST SAYS OF EACH BLOCK: when the account's pin was made, by this node's clock, with that
    // clock at the answer; that the owner alone reads it; that no root update has adopted it yet.
    assert!(list.now_ms > 0);
    for block in &list.blocks {
        assert!(block.stored_ms > 0 && block.stored_ms <= list.now_ms);
        assert_eq!(
            (block.read, block.readers, block.live),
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
    // ---- THE LIVE SET (XFILES.md, "The live set"). Until a root update adopts it a block is STORED, and the
    // list says when the node frees it: its storing plus the host's window, by the node's clock.
    let raw = |bytes: &[u8]| wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(bytes));
    let listed = |session: &[u8]| -> Vec<wire::BlockRef> {
        psio::from_pssz::<wire::BlockList>(&ask(&chain, AT, "GET", "/blocks", vec![], session).body)
            .unwrap()
            .blocks
    };
    let of =
        |list: &[wire::BlockRef], bytes: &[u8]| list.iter().find(|b| b.cid == raw(bytes)).cloned();
    let state = |reply: &HttpReply| header(reply, "x-files-state").unwrap_or_default();
    let who: wire::WhoAmI =
        psio::from_pssz(&ask(&chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    assert_eq!(who.window_ms, wire::live::WINDOW_MS);
    assert!(who.features.iter().any(|f| f == wire::feature::LIVE_SET));
    assert!(!who.features.iter().any(|f| f == wire::feature::TEST_WINDOW));
    for block in listed(&alice) {
        assert!(!block.live);
        assert!(
            block.free_at_ms > block.stored_ms
                && block.free_at_ms <= now_ms(&chain) + wire::live::WINDOW_MS + 60_000,
            "{block:?}"
        );
    }
    // An order as an account's client makes it: the root, what the root names (the count and the set value),
    // and the two lists, all under the one signature.
    let order_by = |signer: AccountNumber,
                    sequence: u64,
                    previous: [u8; 32],
                    root_bytes: Option<&[u8]>,
                    named: &[&[u8]],
                    adopt: &[&[u8]],
                    release: &[&[u8]]| {
        let ids = |of: &[&[u8]]| of.iter().map(|b| raw(b)).collect::<Vec<_>>();
        let (adopt, release) = (ids(adopt), ids(release));
        let root = wire::Root {
            account: "alice".into(),
            app: APP.into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            root: root_bytes.map(raw).unwrap_or_default(),
            sequence,
            bytes: 70_039,
            files: 2,
            time_ms: now_ms(&chain),
            previous: previous.to_vec(),
            blocks: named.len() as u64,
            set: wire::live::set_of(&ids(named)).unwrap().to_vec(),
            delta: wire::live::delta_digest(&adopt, &release, &[]).to_vec(),
        };
        let signature = vault.sign(signer, APP, wire::context::ROOT, &wire::root_digest(&root));
        wire::RootOrder {
            root,
            adopt,
            release,
            share: Vec::new(),
            signature,
        }
    };
    let update = |sequence: u64,
                  previous: [u8; 32],
                  root_bytes: &[u8],
                  named: &[&[u8]],
                  adopt: &[&[u8]],
                  release: &[&[u8]]| {
        order_by(
            ALICE,
            sequence,
            previous,
            Some(root_bytes),
            named,
            adopt,
            release,
        )
    };
    let post = |order: &wire::RootOrder, session: &[u8]| {
        ask(&chain, AT, "POST", "/root", psio::to_pssz(order), session)
    };
    let sig_key = vault.sig_key(ALICE, APP);
    // What a refusal must leave as it was: the account's list, its figures, its root.
    let seen = |session: &[u8]| {
        let stats: wire::Stats =
            psio::from_pssz(&ask(&chain, AT, "GET", "/stats", vec![], session).body).unwrap();
        (
            listed(session)
                .iter()
                .map(|b| (b.cid.clone(), b.live, b.free_at_ms, b.read))
                .collect::<Vec<_>>(),
            stats.bytes,
            stats.blocks,
            stats.root.map(|ack| ack.root.sequence),
        )
    };
    assert_eq!(ask(&chain, AT, "GET", "/root", vec![], &alice).status, 404);
    let before = seen(&alice);

    // ADOPTING WHAT THE ACCOUNT NEITHER STORED NOR MAY READ IS REFUSED, WHOLE, and the answer names it. A
    // block that another account stored FOR ITSELF ALONE is answered exactly as one nobody stored: nothing
    // is learnt about anybody else, nothing is read that the account could not read anyway.
    let only_bobs = vec![0xb0u8; 3_000];
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&only_bobs)),
            only_bobs.clone(),
            &bob
        )
        .status,
        201
    );
    let nobodys = vec![0xb1u8; 3_000];
    let refusal_for = |bytes: &[u8]| {
        let reply = post(
            &update(1, [0; 32], &one, &[&one, bytes], &[&one, bytes], &[]),
            &alice,
        );
        (
            reply.status,
            state(&reply),
            psio::from_pssz::<wire::live::Missing>(&reply.body)
                .unwrap()
                .cids,
            reply.contentType.clone(),
            reply.headers.len(),
        )
    };
    let (theirs, none) = (refusal_for(&only_bobs), refusal_for(&nobodys));
    assert_eq!(
        (theirs.0, theirs.1.as_str(), &theirs.2),
        (422, wire::state::NOT_STORED, &vec![raw(&only_bobs)])
    );
    assert_eq!(
        (none.0, &none.1, &none.2, &none.3, none.4),
        (
            theirs.0,
            &theirs.1,
            &vec![raw(&nobodys)],
            &theirs.3,
            theirs.4
        )
    );
    assert_eq!(seen(&alice), before, "a refused update changed something");
    assert_eq!(
        ask(
            &chain,
            AT,
            "GET",
            &format!("/block/{}", cid(&only_bobs)),
            vec![],
            &alice
        )
        .status,
        404
    );

    // WHAT THE ROOT SAYS IT NAMES MUST BE WHAT IS LIVE AFTERWARDS: a wrong count, a wrong set, and a root
    // whose own block would not be live are refused, whole.
    for wrong in [
        update(1, [0; 32], &one, &[&one, &two], &[&one], &[]),
        update(1, [0; 32], &one, &[&two], &[&one], &[]),
        update(1, [0; 32], &two, &[&one], &[&one], &[]),
        order_by(ALICE, 1, [0; 32], None, &[&one], &[&one], &[]),
    ] {
        let reply = post(&wrong, &alice);
        assert_eq!(
            (reply.status, state(&reply).as_str()),
            (422, wire::state::MISMATCH),
            "{}",
            says(&reply)
        );
    }
    // Releasing what is not live (stored and not adopted; or not there at all): refused, whole.
    for wrong in [
        update(1, [0; 32], &one, &[&one], &[&one], &[&two]),
        update(1, [0; 32], &one, &[&one], &[&one], &[&nobodys]),
    ] {
        let reply = post(&wrong, &alice);
        assert_eq!(
            (reply.status, state(&reply).as_str()),
            (422, wire::state::NOT_LIVE),
            "{}",
            says(&reply)
        );
    }
    // The lists are signed with the root: one changed on the way, an id twice, an id in both, are not orders.
    let mut changed = update(1, [0; 32], &one, &[&one], &[&one], &[]);
    changed.adopt = vec![raw(&two)];
    assert_eq!(post(&changed, &alice).status, 400);
    assert_eq!(
        post(
            &update(1, [0; 32], &one, &[&one], &[&one, &one], &[]),
            &alice
        )
        .status,
        400
    );
    assert_eq!(
        post(&update(1, [0; 32], &one, &[&one], &[&one], &[&one]), &alice).status,
        400
    );
    // AT MOST 2,048 IDS AN ORDER: one more is refused before anything is looked at.
    let many: Vec<Vec<u8>> = (0..wire::live::ORDER_IDS as u32 + 1)
        .map(|n| n.to_le_bytes().to_vec())
        .collect();
    let many: Vec<&[u8]> = many.iter().map(|b| b.as_slice()).collect();
    let reply = post(&update(1, [0; 32], &one, &[&one], &many, &[]), &alice);
    assert_eq!(
        (reply.status, state(&reply).as_str()),
        (413, wire::state::TOO_MANY)
    );
    let reply = post(
        &update(
            1,
            [0; 32],
            &one,
            &[&one],
            &many[..wire::live::ORDER_IDS],
            &[],
        ),
        &alice,
    );
    assert_eq!(
        (reply.status, state(&reply).as_str()),
        (422, wire::state::NOT_STORED)
    );
    assert_eq!(
        psio::from_pssz::<wire::live::Missing>(&reply.body)
            .unwrap()
            .cids
            .len(),
        wire::live::MISSING_NAMED
    );
    assert_eq!(seen(&alice), before, "a refused update changed something");
    assert_eq!(ask(&chain, AT, "GET", "/root", vec![], &alice).status, 404);

    // THE FIRST ROOT: signed by the account, counter-signed by the host with the key on chain. Its block is
    // adopted by the very order that names it, and is live from then on; the other is still only stored.
    let first = update(1, [0; 32], &one, &[&one], &[&one], &[]);
    let reply = post(&first, &alice);
    assert_eq!(reply.status, 200, "{}", says(&reply));
    let ack: wire::RootAck = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(wire::check_ack(&ack, &first, &key), Ok(()));
    assert_eq!(ack.host_bytes, one.len() as u64 + 70_000);
    // (The host's signature is over the root, and so over the count and the set value it took it with.)
    assert_eq!(
        (ack.root.blocks, &ack.root.set),
        (1, &wire::live::set_of(&[raw(&one)]).unwrap().to_vec())
    );
    let list = listed(&alice);
    assert_eq!(
        of(&list, &one).map(|b| (b.live, b.free_at_ms)),
        Some((true, 0))
    );
    assert_eq!(of(&list, &two).map(|b| b.live), Some(false));
    // Storing a live block again changes nothing of it; the answer says it is live.
    let again = ask(
        &chain,
        AT,
        "POST",
        &format!("/block/{}", cid(&one)),
        one.clone(),
        &alice,
    );
    assert_eq!(
        (
            again.status,
            psio::from_pssz::<wire::StoredBlock>(&again.body).unwrap()
        ),
        (
            200,
            wire::StoredBlock {
                live: true,
                free_at_ms: 0
            }
        )
    );

    // Replayed, skipped, another account's session, a signature that is not the account's.
    let after_first = seen(&alice);
    assert_eq!(post(&first, &alice).status, 409);
    assert_eq!(
        post(
            &update(
                3,
                wire::root_digest(&first.root),
                &two,
                &[&one, &two],
                &[&two],
                &[]
            ),
            &alice
        )
        .status,
        409
    );
    assert_eq!(
        post(
            &update(2, wire::root_digest(&first.root), &one, &[&one], &[], &[]),
            &bob
        )
        .status,
        409
    );
    let forged = order_by(
        BOB,
        2,
        wire::root_digest(&first.root),
        Some(&two),
        &[&one, &two],
        &[&two],
        &[],
    );
    assert_eq!(post(&forged, &alice).status, 409);
    // Adopting a block that is live already is not a step from the root before: refused.
    let reply = post(
        &update(
            2,
            wire::root_digest(&first.root),
            &one,
            &[&one],
            &[&one],
            &[],
        ),
        &alice,
    );
    assert_eq!(
        (reply.status, state(&reply).as_str()),
        (422, wire::state::MISMATCH)
    );
    assert_eq!(
        seen(&alice),
        after_first,
        "a refused update changed something"
    );

    chain.start_block();
    let second = update(
        2,
        wire::root_digest(&first.root),
        &two,
        &[&one, &two],
        &[&two],
        &[],
    );
    let reply = post(&second, &alice);
    assert_eq!(reply.status, 200, "{}", says(&reply));
    assert!(listed(&alice).iter().all(|b| b.live && b.free_at_ms == 0));

    // (c) A RELEASE FREES AT ONCE, AND ONLY THE RELEASER'S OWN PIN. Alice and bob keep the same bytes; alice
    // adopts hers and then releases it: it is gone for her in that very answer, with its bytes; bob's block
    // is read as before, and HIS TIME IS AS IT WAS (one account's release never shortens another's window).
    let three = vec![0x33u8; 5_000];
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&three)),
            three.clone(),
            &bob
        )
        .status,
        201
    );
    let bobs_time = of(&listed(&bob), &three).unwrap().free_at_ms;
    let mut last = second.root.clone();
    let mut sequence = 2;
    // THE OWNER'S RULE: "the client should *think* it uploaded twice, but the server should still dedup."
    // Storing what another account holds already (`three`) is answered and billed as storing what nobody
    // has (`four`): the account is counted exactly as if it were the block's only keeper.
    // (Twice each: the second time the block is stored again after the account's own release.)
    let four = vec![0x44u8; 5_000];
    let mut answers = Vec::new();
    for shared in [true, false] {
        let block = if shared { &three } else { &four };
        for _ in 0..2 {
            let reply = ask(
                &chain,
                AT,
                "POST",
                &format!("/block/{}", cid(block)),
                block.clone(),
                &alice,
            );
            let told: wire::StoredBlock = psio::from_pssz(&reply.body).unwrap();
            assert!(
                !told.live && told.free_at_ms >= now_ms(&chain) + wire::live::WINDOW_MS - 60_000
            );
            let mut names: Vec<String> = reply
                .headers
                .iter()
                .map(|h| h.name.to_lowercase())
                .collect();
            names.sort();
            answers.push((
                reply.status,
                reply.contentType.clone(),
                names,
                reply.body.len(),
                seen(&alice).1,
            ));
            assert_eq!(reply.status, 201);
            assert_eq!(
                ask(
                    &chain,
                    AT,
                    "GET",
                    &format!("/block/{}", cid(block)),
                    vec![],
                    &alice
                )
                .status,
                200
            );
            sequence += 1;
            let adopt = update(
                sequence,
                wire::root_digest(&last),
                &two,
                &[&one, &two, block],
                &[block],
                &[],
            );
            assert_eq!(post(&adopt, &alice).status, 200);
            let kept = seen(&alice);
            assert_eq!((kept.1, kept.2), (one.len() as u64 + 75_000, 3));
            sequence += 1;
            let release = update(
                sequence,
                wire::root_digest(&adopt.root),
                &two,
                &[&one, &two],
                &[],
                &[block],
            );
            let reply = post(&release, &alice);
            assert_eq!(reply.status, 200, "{}", says(&reply));
            // THE HOST'S COUNT OF WHAT IT HOLDS, in the answer it signs, is without the block already.
            assert_eq!(
                psio::from_pssz::<wire::RootAck>(&reply.body)
                    .unwrap()
                    .host_bytes,
                one.len() as u64 + 70_000
            );
            last = release.root.clone();
            let gone = seen(&alice);
            assert_eq!(
                (gone.0.len(), gone.1, gone.2),
                (2, one.len() as u64 + 70_000, 2)
            );
            assert_eq!(
                ask(
                    &chain,
                    AT,
                    "GET",
                    &format!("/block/{}", cid(block)),
                    vec![],
                    &alice
                )
                .status,
                404
            );
        }
        if shared {
            assert_eq!(
                ask(
                    &chain,
                    AT,
                    "GET",
                    &format!("/block/{}", cid(&three)),
                    vec![],
                    &bob
                )
                .status,
                200
            );
            assert_eq!(
                of(&listed(&bob), &three).map(|b| (b.live, b.free_at_ms)),
                Some((false, bobs_time))
            );
        }
    }
    assert!(answers.iter().all(|a| *a == answers[0]), "{answers:?}");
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
    assert_eq!(stored.root, last);
    assert_eq!(sequence, 10);
    // THE STORED ROOT IS ANSWERED WHATEVER THE VAULT'S STATE: with the vault locked the host cannot look whether
    // its signature is by the key that signs now, and answers what it holds; and while the key is the one that
    // signed it, nothing of it is written again. (What a rotation does to it: the wire's tests, with a vault
    // that rotates.)
    chain.lock_vault();
    let locked = ask(&chain, AT, "GET", "/root", vec![], &alice);
    assert_eq!(
        (
            locked.status,
            psio::from_pssz::<wire::RootAck>(&locked.body).ok()
        ),
        (200, Some(stored.clone())),
        "{}",
        says(&locked)
    );
    chain.unlock_vault();
    assert_eq!(
        psio::from_pssz::<wire::RootAck>(&ask(&chain, AT, "GET", "/root", vec![], &alice).body)
            .ok(),
        Some(stored.clone())
    );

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
    assert_eq!(stats.root.as_ref().map(|a| a.root.sequence), Some(10));
    assert!(
        stats.bytes_in >= (one.len() * 2 + 70_000) as u64
            && stats.bytes_out == one.len() as u64 + 20_000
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
        (whole.total.bytes, whole.total.blocks, whole.total.charge),
        (stats.bytes, 2, whole.apps[0].charge),
        "one app: the total is that app"
    );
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
        (one.len() as u64 + 8_000, 3, true)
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

/// A SHARED FILE IS SHARED WHOLE (S1). The host knows no tree: who may read is a block's own, so the account
/// that shares a file or a folder says so of EVERY block it names for it, and a file changed afterwards says
/// so of its new blocks IN THE ROOT ORDER THAT ADOPTS THEM. Then the owner's example works: another account
/// pins the file, or the folder, by its ids, and no bytes are sent.
#[psibase::test_case(packages("Hosts", "KeyRoots"))]
fn a_shared_file_is_copied_whole_by_its_ids(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (vault, key) = host(&mut chain);
    let alice = open(&chain, &vault, &key, ALICE, 1);
    let bob = open(&chain, &vault, &key, BOB, 2);
    let raw = |bytes: &[u8]| wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(bytes));
    let session_of = |who: AccountNumber| if who == ALICE { &alice } else { &bob };
    let stats = |session: &[u8]| -> wire::Stats {
        psio::from_pssz(&ask(&chain, AT, "GET", "/stats", vec![], session).body).unwrap()
    };
    let level_of = |session: &[u8], block: &[u8]| -> (bool, u8, u32) {
        psio::from_pssz::<wire::BlockList>(&ask(&chain, AT, "GET", "/blocks", vec![], session).body)
            .unwrap()
            .blocks
            .into_iter()
            .find(|b| b.cid == raw(block))
            .map(|b| (b.live, b.read, b.readers))
            .expect("listed")
    };
    let last: std::cell::RefCell<std::collections::HashMap<AccountNumber, wire::Root>> =
        Default::default();
    type Shares<'a> = &'a [(u8, &'a [&'a str], &'a [&'a [u8]])];
    // The account's next root, signed: `named` afterwards (its first the root's own block).
    let signed =
        |who: AccountNumber, named: &[&[u8]], adopt: &[&[u8]], release: &[&[u8]], share: Shares| {
            let ids = |of: &[&[u8]]| of.iter().map(|b| raw(b)).collect::<Vec<_>>();
            let (adopt, release) = (ids(adopt), ids(release));
            let share: Vec<wire::Share> = share
                .iter()
                .map(|(read, readers, blocks)| wire::Share {
                    read: *read,
                    readers: readers.iter().map(|r| r.to_string()).collect(),
                    cids: ids(blocks),
                })
                .collect();
            let before = last.borrow().get(&who).cloned();
            let root = wire::Root {
                account: who.to_string(),
                app: APP.into(),
                host: "hosta".into(),
                domain: DOMAIN.into(),
                root: raw(named[0]),
                sequence: before.as_ref().map_or(1, |r| r.sequence + 1),
                bytes: 0,
                files: 1,
                time_ms: now_ms(&chain),
                previous: before.as_ref().map_or([0; 32], wire::root_digest).to_vec(),
                blocks: named.len() as u64,
                set: wire::live::set_of(&ids(named)).unwrap().to_vec(),
                delta: wire::live::delta_digest(&adopt, &release, &share).to_vec(),
            };
            let signature = vault.sign(who, APP, wire::context::ROOT, &wire::root_digest(&root));
            wire::RootOrder {
                root,
                adopt,
                release,
                share,
                signature,
            }
        };
    let send = |who: AccountNumber, order: wire::RootOrder| {
        let reply = ask(
            &chain,
            AT,
            "POST",
            "/root",
            psio::to_pssz(&order),
            session_of(who),
        );
        if reply.status == 200 {
            last.borrow_mut().insert(who, order.root);
        }
        reply
    };
    let update =
        |who: AccountNumber, named: &[&[u8]], adopt: &[&[u8]], release: &[&[u8]], share: Shares| {
            send(who, signed(who, named, adopt, release, share))
        };
    let time = std::cell::Cell::new(now_ms(&chain));
    let permit = |who: AccountNumber, blocks: &[&[u8]], level: u8, readers: &[&str]| {
        time.set(time.get() + 1);
        let order = wire::PermitOrder {
            account: who.to_string(),
            app: APP.into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            sequence: last.borrow().get(&who).map_or(0, |r| r.sequence),
            time_ms: time.get(),
            permit: wire::Permit {
                cids: blocks.iter().map(|b| raw(b)).collect(),
                read: level,
                readers: readers.iter().map(|r| r.to_string()).collect(),
            },
        };
        let signature = vault.sign(
            who,
            APP,
            wire::context::PERMIT,
            &wire::permit_digest(&order),
        );
        ask(
            &chain,
            AT,
            "POST",
            "/permission",
            psio::to_pssz(&wire::SignedPermit { order, signature }),
            session_of(who),
        )
        .status
    };
    let missing = |reply: &HttpReply| -> Vec<Vec<u8>> {
        assert_eq!(
            (
                reply.status,
                header(reply, "x-files-state").unwrap_or_default()
            ),
            (422, wire::state::NOT_STORED.to_string())
        );
        psio::from_pssz::<wire::live::Missing>(&reply.body)
            .unwrap()
            .cids
    };
    use wire::read::{LIST, PUBLIC, SIGNED_IN};
    let block = |n: u8, len: usize| vec![n; len];
    // ALICE'S TREE. A file in three blocks (its own id's block and two parts); a sealed file (two parts and no
    // block of its own id); a folder two levels deep (`d/x` one part, `d/e/y` two); a file she shares with
    // nobody; the tree's own block.
    let (tree, top, f1, f2) = (
        block(1, 400),
        block(2, 300),
        block(3, 5_000),
        block(4, 5_100),
    );
    let (g1, g2) = (block(5, 5_200), block(6, 5_300));
    let (x1, y1, y2) = (block(7, 5_400), block(8, 5_500), block(9, 5_600));
    let own = block(10, 5_700);
    let all: Vec<&[u8]> = vec![&tree, &top, &f1, &f2, &g1, &g2, &x1, &y1, &y2, &own];
    for b in &all {
        assert_eq!(
            ask(
                &chain,
                AT,
                "POST",
                &format!("/block/{}", cid(b)),
                b.to_vec(),
                &alice
            )
            .status,
            201
        );
    }
    // ---- A LEVEL IS FOR A BLOCK THE ORDER ADOPTS, each once, and is a level: anything else is no order, and
    // nothing of it is taken.
    let stranger = block(99, 100);
    for bad in [
        &[(PUBLIC, &[][..], &[&stranger[..]][..])][..],
        &[(PUBLIC, &[], &[&top[..]]), (SIGNED_IN, &[], &[&top[..]])],
        &[(LIST, &[], &[&top[..]])],
        &[(PUBLIC, &["bob"], &[&top[..]])],
        &[(0, &[], &[&top[..]])],
        &[(LIST, &["nobody-at-all"], &[&top[..]])],
    ] {
        let reply = update(ALICE, &all, &all, &[], bad);
        assert_eq!(reply.status, 400, "{}", says(&reply));
    }
    assert!(!level_of(&alice, &top).0);
    // ---- SHARED AS THEY ARE ADOPTED: the file and the sealed file with bob, the folder with anybody signed in.
    let reply = update(
        ALICE,
        &all,
        &all,
        &[],
        &[
            (LIST, &["bob"], &[&top, &f1, &f2, &g1, &g2]),
            (SIGNED_IN, &[], &[&x1, &y1, &y2]),
        ],
    );
    assert_eq!(reply.status, 200, "{}", says(&reply));
    assert_eq!(level_of(&alice, &f2), (true, LIST, 1));
    assert_eq!(level_of(&alice, &y2), (true, SIGNED_IN, 0));
    assert_eq!(level_of(&alice, &own), (true, LIST, 0));
    assert_eq!(level_of(&alice, &tree), (true, LIST, 0));

    // BOB'S ROOT, and then THE COPIES, BY PIN, NO BYTES SENT.
    let his = block(20, 200);
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&his)),
            his.clone(),
            &bob
        )
        .status,
        201
    );
    assert_eq!(update(BOB, &[&his], &[&his], &[], &[]).status, 200);
    let sent = stats(&bob).bytes_in;
    // (A part of the file she shares with nobody, beside them: the whole order is refused, naming that one.)
    let reply = update(
        BOB,
        &[&his, &top, &f1, &f2, &own],
        &[&top, &f1, &f2, &own],
        &[],
        &[],
    );
    assert_eq!(missing(&reply), vec![raw(&own)]);
    // The file in several blocks: its own id's block and every part.
    let reply = update(BOB, &[&his, &top, &f1, &f2], &[&top, &f1, &f2], &[], &[]);
    assert_eq!(reply.status, 200, "{}", says(&reply));
    // The sealed file: its parts.
    let reply = update(
        BOB,
        &[&his, &top, &f1, &f2, &g1, &g2],
        &[&g1, &g2],
        &[],
        &[],
    );
    assert_eq!(reply.status, 200, "{}", says(&reply));
    // The folder, two levels: every file's blocks; AND HE SHARES HIS COPY HIMSELF, in the same order (a copy
    // inherits nothing: unsaid, it would be his alone).
    let reply = update(
        BOB,
        &[&his, &top, &f1, &f2, &g1, &g2, &x1, &y1, &y2],
        &[&x1, &y1, &y2],
        &[],
        &[(PUBLIC, &[], &[&y1, &y2])],
    );
    assert_eq!(reply.status, 200, "{}", says(&reply));
    let mine = stats(&bob);
    assert_eq!(
        (mine.bytes_in, mine.blocks, mine.bytes),
        (
            sent,
            9,
            200 + 300 + 5_000 + 5_100 + 5_200 + 5_300 + 5_400 + 5_500 + 5_600
        )
    );
    assert_eq!(level_of(&bob, &f1), (true, LIST, 0));
    assert_eq!(level_of(&bob, &x1), (true, LIST, 0));
    assert_eq!(level_of(&bob, &y1), (true, PUBLIC, 0));
    // The file she shares with nobody stays not stored for him.
    let reply = update(
        BOB,
        &[&his, &top, &f1, &f2, &g1, &g2, &x1, &y1, &y2, &own],
        &[&own],
        &[],
        &[],
    );
    assert_eq!(missing(&reply), vec![raw(&own)]);

    // ---- THE FILE CHANGES AFTER IT WAS SHARED: its new part is adopted WITH the file's level, in the one
    // order, and bob pins it at once. No permission order comes between: there is no moment at which the part
    // is named by her root and not his to read.
    let f3 = block(30, 5_800);
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&f3)),
            f3.clone(),
            &alice
        )
        .status,
        201
    );
    let after: Vec<&[u8]> = vec![&tree, &top, &f1, &f3, &g1, &g2, &x1, &y1, &y2, &own];
    let reply = update(ALICE, &after, &[&f3], &[&f2], &[(LIST, &["bob"], &[&f3])]);
    assert_eq!(reply.status, 200, "{}", says(&reply));
    let reply = update(
        BOB,
        &[&his, &top, &f1, &f3, &g1, &g2, &x1, &y1, &y2],
        &[&f3],
        &[&f2],
        &[],
    );
    assert_eq!(reply.status, 200, "{}", says(&reply));
    assert_eq!(stats(&bob).bytes_in, sent);
    // (A new part adopted with nothing said is hers alone, as before.)
    let f4 = block(31, 5_900);
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&f4)),
            f4.clone(),
            &alice
        )
        .status,
        201
    );
    let later: Vec<&[u8]> = vec![&tree, &top, &f1, &f3, &f4, &g1, &g2, &x1, &y1, &y2, &own];
    assert_eq!(update(ALICE, &later, &[&f4], &[], &[]).status, 200);
    let bobs: Vec<&[u8]> = vec![&his, &top, &f1, &f3, &g1, &g2, &x1, &y1, &y2];
    let mut with: Vec<&[u8]> = bobs.clone();
    with.push(&f4);
    assert_eq!(
        missing(&update(BOB, &with, &[&f4], &[], &[])),
        vec![raw(&f4)]
    );

    // ---- UNSHARING IS EVERY BLOCK TOO, in one permission order (up to 2,048 ids): afterwards a third account
    // would be refused each; bob's copies are his own and stay.
    assert_eq!(permit(ALICE, &[&top, &f1, &f3, &g1, &g2], LIST, &[]), 200);
    assert_eq!(level_of(&alice, &f3), (true, LIST, 0));
    assert_eq!(level_of(&bob, &f3), (true, LIST, 0));

    // ---- TWO ORDERS FOR THE ONE NEXT ROOT (two devices, each signed at the same root; a service takes
    // requests one after the other, so "at once" is this): the first is taken, the second is refused whole,
    // 409, and changes nothing; its sender reads the root and signs again.
    let (a, b) = (block(40, 1_000), block(41, 1_100));
    for new in [&a, &b] {
        assert_eq!(
            ask(
                &chain,
                AT,
                "POST",
                &format!("/block/{}", cid(new)),
                new.to_vec(),
                &bob
            )
            .status,
            201
        );
    }
    let (mut one, mut two) = (bobs.clone(), bobs.clone());
    one.push(&a);
    two.push(&b);
    let first = signed(BOB, &one, &[&a], &[], &[]);
    let second = signed(BOB, &two, &[&b], &[&top], &[(PUBLIC, &[], &[&b])]);
    assert_eq!(send(BOB, first).status, 200);
    let before = stats(&bob);
    let reply = send(BOB, second);
    assert_eq!(reply.status, 409, "{}", says(&reply));
    let now = stats(&bob);
    assert_eq!((now.blocks, now.bytes), (before.blocks, before.bytes));
    assert_eq!(level_of(&bob, &a).0, true);
    assert_eq!(level_of(&bob, &b), (false, LIST, 0));
    assert_eq!(level_of(&bob, &top).0, true);
    Ok(())
}

/// A COPY IS A PIN. The owner: "the issue is a client should be able to "copy" from another user without
/// downloading and re-uploading. For example, copying a folder should be just a pin of the head block and a
/// name given in files db.. So if the user asks you to pin a CID you already have that should count as an
/// upload"; and of its bound: "That is correct, you can only pin that which you have auth to read".
#[psibase::test_case(packages("Hosts", "KeyRoots"))]
fn a_copy_is_a_pin_of_what_the_account_may_read(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (vault, key) = host(&mut chain);
    let alice = open(&chain, &vault, &key, ALICE, 1);
    let bob = open(&chain, &vault, &key, BOB, 2);
    let raw = |bytes: &[u8]| wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(bytes));
    let read = |bytes: &[u8], session: &[u8]| {
        ask(
            &chain,
            AT,
            "GET",
            &format!("/block/{}", cid(bytes)),
            vec![],
            session,
        )
        .status
    };
    let stats = |session: &[u8]| -> wire::Stats {
        psio::from_pssz(&ask(&chain, AT, "GET", "/stats", vec![], session).body).unwrap()
    };
    let listed = |session: &[u8]| -> Vec<(Vec<u8>, bool, u8, u32)> {
        let mut list: Vec<_> = psio::from_pssz::<wire::BlockList>(
            &ask(&chain, AT, "GET", "/blocks", vec![], session).body,
        )
        .unwrap()
        .blocks
        .into_iter()
        .map(|b| (b.cid, b.live, b.read, b.readers))
        .collect();
        list.sort();
        list
    };
    let session_of = |who: AccountNumber| if who == ALICE { &alice } else { &bob };
    let last: std::cell::RefCell<std::collections::HashMap<AccountNumber, wire::Root>> =
        Default::default();
    // The account's next root: `named` afterwards (its first the root's own block), these adopted and released.
    let update = |who: AccountNumber, named: &[&[u8]], adopt: &[&[u8]], release: &[&[u8]]| {
        let ids = |of: &[&[u8]]| of.iter().map(|b| raw(b)).collect::<Vec<_>>();
        let (adopt, release) = (ids(adopt), ids(release));
        let before = last.borrow().get(&who).cloned();
        let root = wire::Root {
            account: who.to_string(),
            app: APP.into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            root: raw(named[0]),
            sequence: before.as_ref().map_or(1, |r| r.sequence + 1),
            bytes: 0,
            files: 1,
            time_ms: now_ms(&chain),
            previous: before.as_ref().map_or([0; 32], wire::root_digest).to_vec(),
            blocks: named.len() as u64,
            set: wire::live::set_of(&ids(named)).unwrap().to_vec(),
            delta: wire::live::delta_digest(&adopt, &release, &[]).to_vec(),
        };
        let signature = vault.sign(who, APP, wire::context::ROOT, &wire::root_digest(&root));
        let order = wire::RootOrder {
            root,
            adopt,
            release,
            share: Vec::new(),
            signature,
        };
        let reply = ask(
            &chain,
            AT,
            "POST",
            "/root",
            psio::to_pssz(&order),
            session_of(who),
        );
        if reply.status == 200 {
            last.borrow_mut().insert(who, order.root);
        }
        reply
    };
    let time = std::cell::Cell::new(now_ms(&chain));
    let permit = |who: AccountNumber, blocks: &[&[u8]], level: u8, readers: &[&str]| {
        time.set(time.get() + 1);
        let order = wire::PermitOrder {
            account: who.to_string(),
            app: APP.into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            sequence: last.borrow().get(&who).map_or(0, |r| r.sequence),
            time_ms: time.get(),
            permit: wire::Permit {
                cids: blocks.iter().map(|b| raw(b)).collect(),
                read: level,
                readers: readers.iter().map(|r| r.to_string()).collect(),
            },
        };
        let signature = vault.sign(
            who,
            APP,
            wire::context::PERMIT,
            &wire::permit_digest(&order),
        );
        ask(
            &chain,
            AT,
            "POST",
            "/permission",
            psio::to_pssz(&wire::SignedPermit { order, signature }),
            session_of(who),
        )
        .status
    };
    let state = |reply: &HttpReply| {
        (
            reply.status,
            header(reply, "x-files-state").unwrap_or_default(),
            reply.contentType.clone(),
            reply.headers.len(),
        )
    };
    use wire::read::{LIST, PUBLIC, SIGNED_IN};
    // What the node's owner sees: (files on the disk, their bytes), (pins billed, their bytes).
    let disk = || {
        let config: serde_json::Value =
            serde_json::from_slice(&ask(&chain, "x-files.\0", "GET", "/config", vec![], &[]).body)
                .unwrap();
        let n = |a: &str, b: &str| config[a][b].as_u64().unwrap();
        (
            (n("disk", "files"), n("disk", "bytes")),
            (n("billed", "blocks"), n("billed", "bytes")),
        )
    };
    assert_eq!(disk(), ((0, 0), (0, 0)));

    // Alice keeps a tree of three blocks, live, hers alone to read. Bob keeps a root block of his own.
    let (tree, shared, open_one, private) = (
        vec![1u8; 500],
        vec![2u8; 6_000],
        vec![3u8; 7_000],
        vec![4u8; 8_000],
    );
    for block in [&tree, &shared, &open_one, &private] {
        assert_eq!(
            ask(
                &chain,
                AT,
                "POST",
                &format!("/block/{}", cid(block)),
                block.clone(),
                &alice
            )
            .status,
            201
        );
    }
    assert_eq!(
        update(
            ALICE,
            &[&tree, &shared, &open_one, &private],
            &[&tree, &shared, &open_one, &private],
            &[]
        )
        .status,
        200
    );
    let his = vec![9u8; 300];
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&his)),
            his.clone(),
            &bob
        )
        .status,
        201
    );
    assert_eq!(update(BOB, &[&his], &[&his], &[]).status, 200);
    let (in_before, his_before) = (stats(&bob).bytes_in, listed(&bob));
    assert_eq!(disk(), ((5, 21_800), (5, 21_800)));

    // WHAT HE MAY NOT READ HE CANNOT PIN, and the answer is the one for an id this host never saw.
    let nobodys = vec![5u8; 6_000];
    let refused = update(BOB, &[&his, &shared], &[&shared], &[]);
    let unknown = update(BOB, &[&his, &nobodys], &[&nobodys], &[]);
    assert_eq!(
        state(&refused),
        (
            422,
            wire::state::NOT_STORED.to_string(),
            unknown.contentType.clone(),
            unknown.headers.len()
        )
    );
    assert_eq!(state(&refused), state(&unknown));
    assert_eq!(refused.body.len(), unknown.body.len());
    assert_eq!(
        psio::from_pssz::<wire::live::Missing>(&refused.body)
            .unwrap()
            .cids,
        vec![raw(&shared)]
    );
    assert_eq!((listed(&bob), stats(&bob).bytes), (his_before.clone(), 300));

    // ALICE PUTS BOB ON THE BLOCK'S LIST: now he may read it, so he may pin it. NO BYTES ARE SENT; it is his
    // block from then on, counted and charged as if he had sent it, and ITS READ LEVEL IS HIS OWN (himself
    // alone): a copy inherits nothing.
    assert_eq!(permit(ALICE, &[&shared], LIST, &["bob"]), 200);
    let copied = update(BOB, &[&his, &shared], &[&shared], &[]);
    assert_eq!(copied.status, 200, "{}", says(&copied));
    assert_eq!(
        psio::from_pssz::<wire::RootAck>(&copied.body)
            .unwrap()
            .host_bytes,
        6_300
    );
    let mine = stats(&bob);
    assert_eq!(
        (mine.bytes, mine.blocks, mine.bytes_in),
        (6_300, 2, in_before)
    );
    let mut both = vec![(raw(&his), true, LIST, 0), (raw(&shared), true, LIST, 0)];
    both.sort();
    assert_eq!(listed(&bob), both);
    assert_eq!(read(&shared, &bob), 200);
    // TWO HOLDERS, ONE FILE: the disk is as it was; what is billed is one block more.
    assert_eq!(disk(), ((5, 21_800), (6, 27_800)));
    // A block anybody signed in may read, and one anybody may read, are pinned the same way; one of those in
    // an order with one he may not read is refused whole, and names only the one.
    assert_eq!(permit(ALICE, &[&open_one], SIGNED_IN, &[]), 200);
    let mixed = update(
        BOB,
        &[&his, &shared, &open_one, &private],
        &[&open_one, &private],
        &[],
    );
    assert_eq!(state(&mixed).1, wire::state::NOT_STORED);
    assert_eq!(
        psio::from_pssz::<wire::live::Missing>(&mixed.body)
            .unwrap()
            .cids,
        vec![raw(&private)]
    );
    assert_eq!(listed(&bob), both);
    assert_eq!(
        update(BOB, &[&his, &shared, &open_one], &[&open_one], &[]).status,
        200
    );
    assert_eq!(permit(ALICE, &[&private], PUBLIC, &[]), 200);
    assert_eq!(
        update(BOB, &[&his, &shared, &open_one, &private], &[&private], &[]).status,
        200
    );
    assert_eq!(
        (stats(&bob).bytes, stats(&bob).blocks, stats(&bob).bytes_in),
        (21_300, 4, in_before)
    );

    // ALICE TAKES THE PERMISSIONS BACK: bob's copies are untouched, his to read and his alone.
    assert_eq!(
        permit(ALICE, &[&shared, &open_one, &private], LIST, &[]),
        200
    );
    assert_eq!(
        (
            read(&shared, &bob),
            read(&open_one, &bob),
            read(&private, &bob)
        ),
        (200, 200, 200)
    );
    assert!(listed(&bob).iter().all(|b| b.1 && b.2 == LIST && b.3 == 0));
    // ALICE RELEASES HERS: gone for her at once; the one file stays for bob.
    assert_eq!(
        update(ALICE, &[&tree, &open_one, &private], &[], &[&shared]).status,
        200
    );
    assert_eq!((read(&shared, &alice), read(&shared, &bob)), (404, 200));
    assert_eq!(disk(), ((5, 21_800), (7, 36_800)));
    assert_eq!(stats(&alice).bytes, 15_500);
    // (She cannot pin it back by its id: bob's copy is his alone. She would send it again.)
    assert_eq!(
        state(&update(
            ALICE,
            &[&tree, &open_one, &private, &shared],
            &[&shared],
            &[]
        ))
        .1,
        wire::state::NOT_STORED
    );
    // BOB RELEASES LAST: gone, and no id pins it any more for anybody.
    assert_eq!(
        update(BOB, &[&his, &open_one, &private], &[], &[&shared]).status,
        200
    );
    assert_eq!(
        (read(&shared, &bob), stats(&bob).bytes, stats(&bob).blocks),
        (404, 15_300, 3)
    );
    // THE LAST RELEASE REMOVES THE FILE.
    assert_eq!(disk(), ((4, 15_800), (6, 30_800)));
    assert_eq!(
        state(&update(
            BOB,
            &[&his, &open_one, &private, &shared],
            &[&shared],
            &[]
        ))
        .1,
        wire::state::NOT_STORED
    );
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&shared)),
            shared.clone(),
            &bob
        )
        .status,
        201
    );

    // A COPY IS WITHIN WHAT THE HOST KEEPS FOR ONE ACCOUNT, like a block sent: over it, nothing is taken.
    assert_eq!(permit(BOB, &[&his], PUBLIC, &[]), 200);
    assert_eq!(
        ask(
            &chain,
            "x-files.\0",
            "POST",
            "/config",
            br#"{"account":"hosta","quota":15600}"#.to_vec(),
            &[]
        )
        .status,
        200
    );
    let hers = listed(&alice);
    assert_eq!(
        update(ALICE, &[&tree, &open_one, &private, &his], &[&his], &[]).status,
        507
    );
    assert_eq!((listed(&alice), stats(&alice).bytes), (hers, 15_500));
    assert_eq!(
        ask(
            &chain,
            "x-files.\0",
            "POST",
            "/config",
            br#"{"account":"hosta","quota":15800}"#.to_vec(),
            &[]
        )
        .status,
        200
    );
    assert_eq!(
        update(ALICE, &[&tree, &open_one, &private, &his], &[&his], &[]).status,
        200
    );
    assert_eq!(stats(&alice).bytes, 15_800);
    // ---- MANY PRIVATE HOLDERS DO NOT HIDE A PUBLIC ONE (S4). One account keeps the block, live and its own
    // alone, in every one of the 64 apps an account may have here; the pins sort before the owner's, who lets
    // anybody read it. A third account pins it by id all the same: the look is for a pin that lets the asker
    // read, not at the first 64.
    assert_eq!(
        ask(
            &chain,
            "x-files.\0",
            "POST",
            "/config",
            br#"{"account":"hosta","quota":1073741824}"#.to_vec(),
            &[]
        )
        .status,
        200
    );
    let (owner, crowd) = if ALICE.value > BOB.value {
        (ALICE, BOB)
    } else {
        (BOB, ALICE)
    };
    let popular = vec![0x50u8; 3_000];
    let in_app = |app: &str, nonce: u8| -> Vec<u8> {
        let answer = challenge(&chain, &key, nonce);
        let session = wire::Session {
            host: "hosta".into(),
            domain: DOMAIN.into(),
            account: crowd.to_string(),
            app: app.into(),
            expires_ms: now_ms(&chain) + 30 * 60 * 1000,
            host_nonce: answer.signed.host_nonce.clone(),
        };
        let signature = vault.sign(
            crowd,
            app,
            wire::context::SESSION,
            &wire::session_digest(&session),
        );
        let reply = ask(
            &chain,
            AT,
            "POST",
            "/session",
            psio::to_pssz(&wire::SessionRequest { session, signature }),
            &[],
        );
        assert_eq!(reply.status, 200, "{}", says(&reply));
        psio::from_pssz::<wire::SessionAnswer>(&reply.body)
            .unwrap()
            .token
    };
    // The first root of the crowd's account in `app`: the one block, adopted (sent, or pinned by its id).
    let first_root = |app: &str, session: &[u8]| {
        let ids = vec![raw(&popular)];
        let root = wire::Root {
            account: crowd.to_string(),
            app: app.into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            root: ids[0].clone(),
            sequence: 1,
            bytes: 0,
            files: 1,
            time_ms: now_ms(&chain),
            previous: vec![0; 32],
            blocks: 1,
            set: wire::live::set_of(&ids).unwrap().to_vec(),
            delta: wire::live::delta_digest(&ids, &[], &[]).to_vec(),
        };
        let signature = vault.sign(crowd, app, wire::context::ROOT, &wire::root_digest(&root));
        ask(
            &chain,
            AT,
            "POST",
            "/root",
            psio::to_pssz(&wire::RootOrder {
                root,
                adopt: ids,
                release: vec![],
                share: Vec::new(),
                signature,
            }),
            session,
        )
    };
    for n in 0..63u8 {
        let app = format!(
            "crowd{}{}",
            (b'a' + n / 26) as char,
            (b'a' + n % 26) as char
        );
        let session = in_app(&app, 100 + n);
        assert_eq!(
            ask(
                &chain,
                AT,
                "POST",
                &format!("/block/{}", cid(&popular)),
                popular.clone(),
                &session
            )
            .status,
            201
        );
        assert_eq!(first_root(&app, &session).status, 200);
    }
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&popular)),
            popular.clone(),
            session_of(owner)
        )
        .status,
        201
    );
    let owners: Vec<&[u8]> = if owner == ALICE {
        vec![&tree, &open_one, &private, &his, &popular]
    } else {
        vec![&his, &open_one, &private, &popular]
    };
    assert_eq!(update(owner, &owners, &[&popular], &[]).status, 200);
    // (The crowd's 64th app is the one it had: it adopts the block there too. 64 private pins before the owner's.)
    let crowds: Vec<&[u8]> = if crowd == ALICE {
        vec![&tree, &open_one, &private, &his]
    } else {
        vec![&his, &open_one, &private]
    };
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&popular)),
            popular.clone(),
            session_of(crowd)
        )
        .status,
        201
    );
    assert_eq!(
        update(
            crowd,
            &[crowds.clone(), vec![&popular[..]]].concat(),
            &[&popular],
            &[]
        )
        .status,
        200
    );
    let all: wire::AccountUse =
        psio::from_pssz(&ask(&chain, AT, "GET", "/account", vec![], session_of(crowd)).body)
            .unwrap();
    assert_eq!(all.apps.len(), 64, "the crowd keeps the block in 64 apps");
    // The asker: a third account, in an app of its own.
    let (enc, sig) = vault.roots(CAROL);
    key_roots::Wrapper::push_from(&chain, CAROL)
        .set(0, keys::SUITE, enc, sig)
        .get()
        .unwrap();
    chain.start_block();
    let late_in = |nonce: u8| {
        let reply = open_in(&chain, &vault, &key, CAROL, "late", nonce);
        assert_eq!(reply.status, 200, "{}", says(&reply));
        psio::from_pssz::<wire::SessionAnswer>(&reply.body)
            .unwrap()
            .token
    };
    let late = late_in(200);
    let late_root = |session: &[u8]| {
        let ids = vec![raw(&popular)];
        let root = wire::Root {
            account: CAROL.to_string(),
            app: "late".into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            root: ids[0].clone(),
            sequence: 1,
            bytes: 0,
            files: 1,
            time_ms: now_ms(&chain),
            previous: vec![0; 32],
            blocks: 1,
            set: wire::live::set_of(&ids).unwrap().to_vec(),
            delta: wire::live::delta_digest(&ids, &[], &[]).to_vec(),
        };
        let signature = vault.sign(
            CAROL,
            "late",
            wire::context::ROOT,
            &wire::root_digest(&root),
        );
        ask(
            &chain,
            AT,
            "POST",
            "/root",
            psio::to_pssz(&wire::RootOrder {
                root,
                adopt: ids,
                release: vec![],
                share: Vec::new(),
                signature,
            }),
            session,
        )
    };
    assert_eq!(
        state(&late_root(&late)).1,
        wire::state::NOT_STORED,
        "64 holders and none lets it be read"
    );
    assert_eq!(permit(owner, &[&popular], PUBLIC, &[]), 200);
    let pinned = late_root(&late);
    assert_eq!(pinned.status, 200, "{}", says(&pinned));
    // (The crowd lets go of it in the app it had, as it was before.)
    assert_eq!(update(crowd, &crowds, &[], &[&popular]).status, 200);
    // ---- A COPY IS AN UPLOAD FOR THE ALLOWANCE TOO (B2). An account that has used more than it paid and may
    // run up is refused a block it sends; it is refused a block it pins by id THE SAME WAY. It can still let go.
    let gift = vec![0x47u8; 5_000];
    assert_eq!(
        ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(&gift)),
            gift.clone(),
            &alice
        )
        .status,
        201
    );
    let mut hers: Vec<&[u8]> = vec![&tree, &open_one, &private, &his];
    if owner == ALICE {
        hers.push(&popular);
    }
    hers.push(&gift);
    assert_eq!(update(ALICE, &hers, &[&gift], &[]).status, 200);
    assert_eq!(permit(ALICE, &[&gift], PUBLIC, &[]), 200);
    // From here a byte moved costs one unit, and the host lets nobody run up anything.
    hosts::Wrapper::push_from(&chain, HOSTA)
        .register(1, wire::GB as u64, 0, 0)
        .get()
        .unwrap();
    chain.start_block();
    assert!(stats(&bob).owed > 0);
    let sent = ask(
        &chain,
        AT,
        "POST",
        &format!("/block/{}", cid(&gift)),
        gift.clone(),
        &bob,
    );
    assert_eq!(
        (
            sent.status,
            header(&sent, "x-files-state").unwrap_or_default().as_str()
        ),
        (429, wire::state::OVER_ALLOWANCE)
    );
    let mut his_now: Vec<&[u8]> = vec![&his, &open_one, &private];
    if owner == BOB {
        his_now.push(&popular);
    }
    let (before, with_gift) = (listed(&bob), [his_now.clone(), vec![&gift[..]]].concat());
    let pinned = update(BOB, &with_gift, &[&gift], &[]);
    assert_eq!(
        (
            pinned.status,
            header(&pinned, "x-files-state")
                .unwrap_or_default()
                .as_str()
        ),
        (429, wire::state::OVER_ALLOWANCE),
        "a copy by an account that is over: {}",
        says(&pinned)
    );
    assert_eq!(
        (
            header(&pinned, "x-files-owed"),
            header(&pinned, "x-files-grace")
        ),
        (
            header(&sent, "x-files-owed"),
            header(&sent, "x-files-grace")
        )
    );
    assert_eq!(listed(&bob), before, "and nothing was applied");
    // Letting go is never refused: an account that is over can always keep less.
    assert_eq!(
        update(
            BOB,
            &his_now[..his_now.len() - 1],
            &[],
            &[his_now[his_now.len() - 1]]
        )
        .status,
        200
    );
    Ok(())
}

/// (b) WHAT IS STORED AND NEVER ADOPTED IS FREED BY THE HOST, by its own clock, with nobody asking for it: at
/// the block's time the account's pin is gone and its charge ends AT THAT TIME, not when the host got round
/// to it. On a host set up for tests (a window of seconds; a real one is refused under an hour).
#[psibase::test_case(packages("Hosts", "KeyRoots"))]
fn the_window_frees_what_was_never_adopted(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    const WINDOW: u64 = 3_000;
    let (vault, key) = host(&mut chain);
    let config = |body: &str| {
        ask(
            &chain,
            "x-files.\0",
            "POST",
            "/config",
            body.as_bytes().to_vec(),
            &[],
        )
    };
    // A host's window is an hour or more; only one that says it is for tests may go under.
    assert_eq!(
        config(r#"{"account":"hosta","window_ms":3599999}"#).status,
        400
    );
    assert_eq!(
        config(r#"{"account":"hosta","window_ms":3600000}"#).status,
        200
    );
    assert_eq!(
        config(r#"{"account":"hosta","window_ms":3000,"test_window":true}"#).status,
        200
    );
    let who: wire::WhoAmI =
        psio::from_pssz(&ask(&chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    assert_eq!(who.window_ms, WINDOW);
    assert!(who.features.iter().any(|f| f == wire::feature::TEST_WINDOW));

    let wall = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
    };
    let wait_until = |ms: u64| {
        while wall() < ms {
            std::hint::spin_loop();
        }
    };
    let alice = open(&chain, &vault, &key, ALICE, 1);
    let bob = open(&chain, &vault, &key, BOB, 2);
    let raw = |bytes: &[u8]| wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(bytes));
    let store = |bytes: &[u8], session: &[u8]| {
        let reply = ask(
            &chain,
            AT,
            "POST",
            &format!("/block/{}", cid(bytes)),
            bytes.to_vec(),
            session,
        );
        (
            reply.status,
            psio::from_pssz::<wire::StoredBlock>(&reply.body).unwrap(),
        )
    };
    let read = |bytes: &[u8], session: &[u8]| {
        ask(
            &chain,
            AT,
            "GET",
            &format!("/block/{}", cid(bytes)),
            vec![],
            session,
        )
        .status
    };
    let stats = |session: &[u8]| -> wire::Stats {
        psio::from_pssz(&ask(&chain, AT, "GET", "/stats", vec![], session).body).unwrap()
    };
    let listed = |session: &[u8]| -> Vec<wire::BlockRef> {
        psio::from_pssz::<wire::BlockList>(&ask(&chain, AT, "GET", "/blocks", vec![], session).body)
            .unwrap()
            .blocks
    };
    let order = |sequence: u64, previous: [u8; 32], named: &[&[u8]], adopt: &[&[u8]]| {
        let ids = |of: &[&[u8]]| of.iter().map(|b| raw(b)).collect::<Vec<_>>();
        let adopt = ids(adopt);
        let root = wire::Root {
            account: "alice".into(),
            app: APP.into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            root: raw(named[0]),
            sequence,
            bytes: 0,
            files: 1,
            time_ms: now_ms(&chain),
            previous: previous.to_vec(),
            blocks: named.len() as u64,
            set: wire::live::set_of(&ids(named)).unwrap().to_vec(),
            delta: wire::live::delta_digest(&adopt, &[], &[]).to_vec(),
        };
        let signature = vault.sign(ALICE, APP, wire::context::ROOT, &wire::root_digest(&root));
        wire::RootOrder {
            root,
            adopt,
            release: vec![],
            share: Vec::new(),
            signature,
        }
    };
    let post =
        |order: &wire::RootOrder| ask(&chain, AT, "POST", "/root", psio::to_pssz(order), &alice);

    // Stored: the answer says when it is freed. Stored again before that: the time is counted anew.
    let lost = vec![0x77u8; 4_000];
    let (status, first) = store(&lost, &alice);
    assert_eq!((status, first.live), (201, false));
    let began = first.free_at_ms - WINDOW;
    assert!(began <= wall() && began + 1_000 > wall());
    wait_until(began + 1_000);
    let (status, second) = store(&lost, &alice);
    assert_eq!((status, second.live), (200, false));
    assert!(
        second.free_at_ms >= began + 1_000 + WINDOW,
        "{second:?} {first:?}"
    );
    assert_eq!(listed(&alice)[0].free_at_ms, second.free_at_ms);
    // Bob stores the same bytes later: his time is his own.
    wait_until(second.free_at_ms - WINDOW / 2);
    let (status, bobs) = store(&lost, &bob);
    assert_eq!((status, bobs.live), (201, false));
    assert!(bobs.free_at_ms >= second.free_at_ms + WINDOW / 2 - 10);
    assert_eq!((read(&lost, &alice), read(&lost, &bob)), (200, 200));

    // ALICE'S TIME PASSES. Nothing asked the host to free anything: her next request finds it gone, and SHE
    // WAS CHARGED UP TO THE BLOCK'S TIME EXACTLY (bytes times the milliseconds it was kept for her), however
    // much later that request came. Bob's is as it was: one account's time never shortens another's.
    wait_until(second.free_at_ms + 300);
    assert!(listed(&alice).is_empty());
    let hers = stats(&alice);
    assert_eq!((hers.bytes, hers.blocks), (0, 0));
    assert_eq!(hers.byte_ms, 4_000 * (second.free_at_ms - began) as u128);
    assert_eq!((read(&lost, &alice), read(&lost, &bob)), (404, 200));
    assert_eq!(
        listed(&bob)
            .iter()
            .map(|b| (b.live, b.free_at_ms))
            .collect::<Vec<_>>(),
        vec![(false, bobs.free_at_ms)]
    );
    // Adopting it now is adopting what she did not store, though bob's copy is on the disk.
    let late = post(&order(1, [0; 32], &[&lost], &[&lost]));
    assert_eq!(
        (
            late.status,
            header(&late, "x-files-state").unwrap_or_default().as_str()
        ),
        (422, wire::state::NOT_STORED)
    );
    assert_eq!(
        psio::from_pssz::<wire::live::Missing>(&late.body)
            .unwrap()
            .cids,
        vec![raw(&lost)]
    );

    // WHAT IS ADOPTED IN TIME HAS NO TIME: it is there after any number of windows.
    let kept = vec![0x78u8; 2_000];
    assert_eq!(store(&kept, &alice).0, 201);
    let adopted = post(&order(1, [0; 32], &[&kept], &[&kept]));
    assert_eq!(adopted.status, 200, "{}", says(&adopted));
    // (Bob's time passes meanwhile: the last pin of the lost block goes, and with it the one copy.)
    wait_until(wall() + WINDOW + 300);
    assert_eq!(read(&kept, &alice), 200);
    assert_eq!(
        listed(&alice)
            .iter()
            .map(|b| (b.live, b.free_at_ms))
            .collect::<Vec<_>>(),
        vec![(true, 0)]
    );
    assert_eq!(
        (read(&lost, &bob), stats(&bob).bytes, stats(&bob).blocks),
        (404, 0, 0)
    );
    assert_eq!(stats(&bob).byte_ms, 4_000 * WINDOW as u128);
    // Stored again, it is new again.
    assert_eq!(store(&lost, &bob).0, 201);
    assert_eq!(store(&lost, &alice).0, 201);

    // ---- A NODE THAT STOPS BETWEEN THE LAST PIN'S GOING AND THE FILE'S (S3). Played by the test host's own
    // setting: the request that lets the last pin go does not get to remove the file. The file is not lost
    // space for ever: any later request finds the block that waits and removes it.
    let files = || {
        let config: serde_json::Value =
            serde_json::from_slice(&ask(&chain, "x-files.\0", "GET", "/config", vec![], &[]).body)
                .unwrap();
        config["disk"]["files"].as_u64().unwrap()
    };
    // TEN blocks of bob's alone, so that what is left is MORE than one request removes (`SWEEP`): the files
    // that were left are then SEEN left, by the count after the first request that looks for them.
    let orphans: Vec<Vec<u8>> = (0..10u8).map(|n| vec![0x80 + n; 1_500]).collect();
    let had = files();
    let mut last = 0;
    for orphan in &orphans {
        let (status, at) = store(orphan, &bob);
        assert_eq!(status, 201);
        last = at.free_at_ms;
    }
    assert_eq!((had, files()), (2, 12));
    assert_eq!(
        config(r#"{"account":"hosta","window_ms":3000,"test_window":true,"test_stop_before_free":true}"#).status,
        200
    );
    wait_until(last + 100);
    // (This request frees every pin that is due, the last pin of eleven blocks: bob's ten, and the block
    // stored again just above, whose two pins go at the same time. And it "stops" before any file goes.)
    assert_eq!(read(&orphans[0], &bob), 404);
    // ELEVEN FILES WERE LEFT, with no pin. Any request at all, by anybody, finds blocks that wait and removes
    // their files, `SWEEP` of them a request: here the very question of how many files there are. After the
    // first, three of the eleven are still there (and the one block a root adopted); after the second, none.
    // (A host that removed the files at once in spite of the stop shows 1 at the first; one that never
    // looks for what was left shows 12; one that removes all that is left in one request shows 1.)
    assert_eq!(
        (files(), files(), files()),
        (1 + 11 - crate::SWEEP as u64, 1, 1),
        "what was left is removed, a bounded number at a request"
    );
    assert_eq!(stats(&bob).blocks, 0);
    assert_eq!(
        config(r#"{"account":"hosta","window_ms":3000,"test_window":true,"test_stop_before_free":false}"#).status,
        200
    );

    // ---- THE HOST FREES WHAT IS DUE A BOUNDED NUMBER AT A REQUEST (S2 of the live-set review): the accounts
    // (in their apps) brought to now by one request are at most `SWEEP`, and the rows of due blocks one
    // request reads to find them at most 64. What is past that goes at the next request.
    let session = |app: &str, nonce: u8| {
        let reply = open_in(&chain, &vault, &key, BOB, app, nonce);
        assert_eq!(reply.status, 200, "{}", says(&reply));
        psio::from_pssz::<wire::SessionAnswer>(&reply.body)
            .unwrap()
            .token
    };
    // (a) Ten apps of bob's, a block each, all due.
    let apps: Vec<Vec<u8>> = (0..10u8)
        .map(|n| session(&format!("due{}", (b'a' + n) as char), 40 + n))
        .collect();
    for (n, app) in apps.iter().enumerate() {
        let (status, at) = store(&vec![0xa0 + n as u8; 700], app);
        assert_eq!(status, 201);
        last = at.free_at_ms;
    }
    assert_eq!(files(), 11);
    wait_until(last + 100);
    // (A request removes the files of what it freed AFTER it answered: its own answer still counts them.)
    assert_eq!(
        (files(), files(), files()),
        (11, 1 + 10 - crate::SWEEP as u64, 1),
        "eight apps' blocks at the first request, the rest at the next"
    );
    // (b) One app with 65 due blocks, and another whose one block is due after them: the first request reads
    // 64 rows, all of the first app (whose blocks all go), and does not come to the second.
    assert_eq!(
        config(r#"{"account":"hosta","window_ms":8000,"test_window":true}"#).status,
        200
    );
    let (many, after) = (session("many", 60), session("after", 61));
    for n in 0..65u16 {
        assert_eq!(store(&vec![0xb0; 300 + n as usize], &many).0, 201);
    }
    wait_until(wall() + 5);
    let (status, at) = store(&[0xb1; 200], &after);
    assert_eq!((status, files()), (201, 1 + 66));
    wait_until(at.free_at_ms + 100);
    assert_eq!(
        (files(), files(), files()),
        (67, 2, 1),
        "the app past the rows one request reads is found by the next"
    );
    Ok(())
}

/// A node whose head block is old says so in a word the Files app can show
/// in its own ("this host is catching up with the network"), not as a
/// failure of the person's.
#[psibase::test_case(packages("Hosts", "KeyRoots"))]
fn a_node_behind_the_network_says_so(mut chain: psibase::Chain) -> Result<(), psibase::Error> {
    // (An administrator signs in first: a node installs a service only from one.)
    chain.unlock_vault();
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
    // A permission is the account's signed order (here signed by whoever the session is), made at the root
    // the host holds.
    let at_root = std::cell::Cell::new(0u64);
    let order =
        |cids: Vec<Vec<u8>>, level: u8, readers: &[&str], signer: AccountNumber, time_ms: u64| {
            let order = wire::PermitOrder {
                account: signer.to_string(),
                app: APP.into(),
                host: "hosta".into(),
                domain: DOMAIN.into(),
                sequence: at_root.get(),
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
    // A READ LEVEL IS ONLY FOR A BLOCK A ROOT NAMES. What is stored and not adopted is freed at its time, and
    // a level on it would be a level on something its owner's tree does not keep: refused, whole.
    let early = permit_reply(all.clone(), PUBLIC, &[], &alice);
    assert_eq!(
        (
            early.status,
            header(&early, "x-files-state").unwrap_or_default().as_str()
        ),
        (422, wire::state::NOT_LIVE),
        "{}",
        says(&early)
    );
    // Another account's order for these blocks changes none: they are not his.
    assert_eq!(permit(all.clone(), PUBLIC, &[], &bob), 0, "not his");
    {
        let root = wire::Root {
            account: "alice".into(),
            app: APP.into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            root: file_id.clone(),
            sequence: 1,
            bytes: 3_000,
            files: 1,
            time_ms: now_ms(&chain),
            previous: vec![0; 32],
            blocks: all.len() as u64,
            set: wire::live::set_of(&all).unwrap().to_vec(),
            delta: wire::live::delta_digest(&all, &[], &[]).to_vec(),
        };
        let signature = vault.sign(ALICE, APP, wire::context::ROOT, &wire::root_digest(&root));
        let adopted = ask(
            &chain,
            AT,
            "POST",
            "/root",
            psio::to_pssz(&wire::RootOrder {
                root,
                adopt: all.clone(),
                release: vec![],
                share: Vec::new(),
                signature,
            }),
            &alice,
        );
        assert_eq!(adopted.status, 200, "{}", says(&adopted));
        at_root.set(1);
    }
    // Only its owner sets it, signed in; the level is one of the three; only the list level has a list.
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
            sequence: at_root.get(),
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
            sequence: at_root.get(),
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

    // ---- LEVEL 1, PUBLIC: anyone, no sign-in. THE OWNER PAYS FOR THE READS WITH NO SESSION: marking it public
    // is accepting that. A reader who is signed in pays for its own, here as at every level.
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

    // ---- WHO IS COUNTED for a public file: its owner for the reads with no session (all of them so far);
    // THE READER for a read with a session, and the owner nothing for that one.
    let read_so_far = 1000 + 100 + 10 + 500 + 1 + 1000 + 10 + 1000 + 1000;
    let hers = stats(&alice);
    assert_eq!((hers.public_out, hers.bytes_out), (read_so_far, 1000));
    assert_eq!(read(&at, "bytes=1000-", &bob).status, 206);
    assert_eq!(
        (stats(&bob).bytes_out, stats(&alice).public_out),
        (2000 + 2000, read_so_far),
        "a signed-in reader pays for what it reads of a public file; its owner does not"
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
    // WHOEVER READS HER PUBLIC FILE WITH NO SESSION IS TOLD NOTHING OF HER MONEY: that it cannot be read now,
    // and no figure (what she used, what the host allows her, what she paid ahead are hers and the host's).
    assert_eq!(
        (
            header(&refused, "X-Files-Owed"),
            header(&refused, "X-Files-Grace"),
            header(&refused, "X-Files-Balance")
        ),
        (None, None, None),
        "{}",
        says(&refused)
    );
    assert!(
        !says(&refused).contains(&used.to_string()),
        "{}",
        says(&refused)
    );
    // SHE HERSELF is told what was used and what the host allows (no balance: this node reads no deposits).
    let her_own = read(&format!("/block/{}", cid(&leaves[1])), "", &alice);
    assert_eq!(
        (
            her_own.status,
            header(&her_own, "X-Files-Owed"),
            header(&her_own, "X-Files-Grace"),
            header(&her_own, "X-Files-Balance")
        ),
        (
            429,
            Some((used + 1).to_string()),
            Some(used.to_string()),
            None
        )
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
        stats(&alice).public_out,
        read_so_far + 1,
        "a refused read is not counted"
    );
    // Bob is signed in: his read of her public file is HIS, so her allowance does not stop it (nor is it hers
    // to pay).
    assert_eq!(read(&at, "bytes=0-", &bob).status, 206);
    assert_eq!(
        (stats(&bob).bytes_out, stats(&alice).public_out),
        (4000 + 1000, read_so_far + 1)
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
    // A SIGNED-IN READER OVER ITS OWN ALLOWANCE is refused a public file like any other read, while the owner
    // has room: the charge does not fall to the owner instead (or a reader moves its bill by overdrawing).
    grace(r#"{"account":"bob","grace":0}"#);
    let (hers, his) = (stats(&alice).public_out, stats(&bob).bytes_out);
    let refused = read(&at, "bytes=0-0", &bob);
    assert_eq!(
        (refused.status, header(&refused, "X-Files-State").as_deref()),
        (429, Some(wire::state::OVER_ALLOWANCE))
    );
    assert_eq!(
        (stats(&alice).public_out, stats(&bob).bytes_out),
        (hers, his),
        "refused: charged to nobody"
    );
    grace(r#"{"account":"bob"}"#);
    assert_eq!(read(&at, "bytes=0-0", &[]).status, 206);
    // Lowered to nothing: refused; the figure is told to her, not to who reads with no session.
    grace(r#"{"account":"alice","grace":0}"#);
    let refused = read(&at, "bytes=0-0", &[]);
    assert_eq!(
        (refused.status, header(&refused, "X-Files-Grace").as_deref()),
        (429, None)
    );
    let refused = read(&at, "bytes=0-0", &alice);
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
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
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
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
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
    // (To who reads with no session: refused and no figure. To her: what is owed, paid ahead and allowed.)
    let stranger = read(&at, "bytes=0-0", &[]);
    assert_eq!(
        (
            stranger.status,
            header(&stranger, "X-Files-Owed"),
            header(&stranger, "X-Files-Balance"),
            header(&stranger, "X-Files-Grace")
        ),
        (429, None, None, None)
    );
    let spent = read(&at, "bytes=0-0", &alice);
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
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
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
    assert_eq!(read(&at, "bytes=0-0", &[]).status, 429);
    let leaving = read(&at, "bytes=0-0", &alice);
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
    let set = ask(&chain, "x-files.\0", "POST", "/config", br#"{"account":"hosta","relay":["stun:turn.psibase.io:3478","turn:turn.psibase.io:3478?transport=udp","turns:turn.psibase.io:5349?transport=tcp"]}"#.to_vec(), &[]);
    assert_eq!(set.status, 200, "{}", says(&set));
    assert!(says(&set).contains("turns:turn.psibase.io:5349"));
    // The relay's secret is the vault's `x-files.relay`, typed in by an administrator: until then, no credential.
    let none = ask(&chain, AT, "GET", "/ice", vec![], &alice);
    assert_eq!(
        (none.status, header(&none, "X-Files-State").as_deref()),
        (503, Some(wire::state::NO_RELAY_SECRET))
    );
    // (THE CREDENTIAL ITSELF, made with that secret, is `the_relay_credential_is_made_with_the_vaults_secret`.)
    let who: wire::WhoAmI =
        psio::from_pssz(&ask(&chain, AT, "GET", "/whoami", vec![], &[]).body).unwrap();
    assert!(who.features.iter().any(|f| f == "ice"));
    assert_eq!(
        ask(&chain, AT, "GET", "/ice", vec![], &[]).status,
        401,
        "only for an account with a session"
    );
    // (A relay user name as the host would have given alice: what the relay reports its sessions under.)
    let relay_user = wire::ice_username(now_ms(&chain) + wire::ICE_MS, "alice", APP);

    // ---- WHAT THE RELAY CARRIED, reported by the node's owner, counted once
    let report = format!(
        r#"{{"entries":[{{"id":"session-1","username":"{0}","bytes":5000}},{{"id":"session-1","username":"{0}","bytes":5000}},{{"id":"session-2","username":"somebody else's user","bytes":9}}]}}"#,
        relay_user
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

/// THE RELAY CREDENTIAL: HMAC-SHA1 of the user name under the secret the relay holds too, which an
/// administrator types into the node's vault (`x-files.relay`) and this host reads from there and from nowhere
/// else. No secret there: no credential. The vault locked: none either. A host that made a credential from
/// anything else (no secret, another label's, a secret it kept from before the lock) fails here.
/// WHAT AN ACCOUNT MAY RUN UP IS ONE FIGURE FOR ALL ITS APPS. A session may name any app, so the bound must
/// not be per app name: what the account keeps under an app it does not touch goes on costing and is counted
/// at every request under any other app, and an account has at most `MAX_APPS` apps at a host.
///
/// THE FAULTS THIS CATCHES: `owed` pricing another app's row as it was last written (its unbilled time
/// ignored: one allowance for every app name); a 65th app taken; the limit counted for all accounts together,
/// or shutting an account out of an app it has already.
#[psibase::test_case(packages("Hosts", "KeyRoots"))]
fn what_an_account_may_run_up_is_one_figure_for_all_its_apps(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (vault, key) = host(&mut chain);
    let token_of = |reply: HttpReply| {
        assert_eq!(reply.status, 200, "{}", says(&reply));
        psio::from_pssz::<wire::SessionAnswer>(&reply.body)
            .unwrap()
            .token
    };
    let stats = |token: &[u8]| {
        psio::from_pssz::<wire::Stats>(&ask(&chain, AT, "GET", "/stats", vec![], token).body)
            .unwrap()
    };
    let wait = |ms: u64| {
        let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        while std::time::Instant::now() < until {}
    };
    // Storage at a price where a megabyte kept a fifth of a second costs tens of thousands; transfer free;
    // and a limit nobody reaches yet.
    const STORAGE: u64 = 1_000_000_000_000_000;
    let listed = |limit: u64| {
        hosts::Wrapper::push_from(&chain, HOSTA)
            .register(1, 0, STORAGE, limit)
            .get()
            .unwrap();
        chain.start_block();
    };
    listed(u64::MAX / 4);

    // ---- A megabyte kept under ONE app ("chat"), and then never asked about again under that app.
    let chat = token_of(open_in(&chain, &vault, &key, ALICE, "chat", 1));
    let kept = vec![7u8; 1_000_000];
    let stored = ask(
        &chain,
        AT,
        "POST",
        &format!("/block/{}", cid(&kept)),
        kept.clone(),
        &chat,
    );
    assert!(
        stored.status == 200 || stored.status == 201,
        "{}",
        says(&stored)
    );
    assert_eq!(stats(&chat).bytes, 1_000_000);

    // ---- ANOTHER app of the same account ("ipfs") keeps nothing, and is told what the account owes: it
    // grows with the time the megabyte is kept, with no request made under "chat".
    let ipfs = token_of(open_in(&chain, &vault, &key, ALICE, APP, 2));
    let first = stats(&ipfs);
    assert_eq!(
        (first.bytes, first.charge),
        (0, 0),
        "this app keeps nothing"
    );
    wait(400);
    let second = stats(&ipfs);
    assert_eq!((second.bytes, second.charge), (0, 0));
    // (A megabyte for 300 ms at this price, rounded down: the least it can have grown by.)
    let least = (1_000_000u128 * 300 * STORAGE as u128 / (wire::GB * wire::PRICE_MONTH_MS)) as u64;
    assert!(
        second.owed >= first.owed + least,
        "what the other app keeps went on costing: {} then {}, at least {least} more",
        first.owed,
        second.owed
    );

    // ---- AND IT BOUNDS THIS APP: with the host's limit at what is owed now, the app that keeps nothing may
    // store nothing more.
    listed(second.owed);
    wait(50);
    let more = b"one more block, under the app that keeps nothing".to_vec();
    let refused = ask(
        &chain,
        AT,
        "POST",
        &format!("/block/{}", cid(&more)),
        more.clone(),
        &ipfs,
    );
    assert_eq!(
        (refused.status, header(&refused, "X-Files-State").as_deref()),
        (429, Some(wire::state::OVER_ALLOWANCE)),
        "{}",
        says(&refused)
    );
    listed(u64::MAX / 4);

    // ---- AT MOST `MAX_APPS` APPS AN ACCOUNT. Two are there: "chat" KEEPS a megabyte, and "ipfs" keeps nothing
    // but HAS USED something this month (what the host's relay carried for it, reported by the node's owner).
    // They are the two written longest ago.
    let carried = |apps: &[String]| {
        let entries: Vec<String> = apps
            .iter()
            .map(|app| {
                format!(
                    r#"{{"id":"relay-{app}","username":"{}","bytes":5000}}"#,
                    wire::ice_username(now_ms(&chain) + wire::ICE_MS, "alice", app)
                )
            })
            .collect();
        let counted: serde_json::Value = serde_json::from_slice(
            &ask(
                &chain,
                "x-files.\0",
                "POST",
                "/relay-usage",
                format!(r#"{{"entries":[{}]}}"#, entries.join(",")).into_bytes(),
                &[],
            )
            .body,
        )
        .unwrap();
        assert_eq!(counted["counted"].as_u64(), Some(apps.len() as u64));
    };
    carried(&[APP.to_string()]);
    let apps = || {
        // (App by app is told to the Files app's session only.)
        let all: wire::AccountUse =
            psio::from_pssz(&ask(&chain, AT, "GET", "/account", vec![], &ipfs).body).unwrap();
        all.apps
            .iter()
            .map(|app| app.app.clone())
            .collect::<Vec<String>>()
    };
    let name = |n: usize| {
        format!(
            "app{}{}",
            (b'a' + (n / 26) as u8) as char,
            (b'a' + (n % 26) as u8) as char
        )
    };
    let mut nonce = 3u8;
    let mut next = || {
        nonce += 1;
        nonce
    };
    // 62 more names that only ever opened a session: they keep nothing and have used nothing.
    let mut tokens = Vec::new();
    for n in 0..wire::MAX_APPS - 2 {
        tokens.push(token_of(open_in(
            &chain,
            &vault,
            &key,
            ALICE,
            &name(n),
            next(),
        )));
        wait(2);
    }
    assert_eq!(apps().len(), wire::MAX_APPS);
    assert_eq!(
        ask(&chain, AT, "GET", "/stats", vec![], &tokens[1]).status,
        200
    );
    // The oldest of them was GIVEN A RELAY CREDENTIAL: what the relay carries under it is reported later, to
    // that name, so the host still holds something for it.
    let set = ask(
        &chain,
        "x-files.\0",
        "POST",
        "/config",
        br#"{"account":"hosta","relay":["turn:turn.psibase.io:3478?transport=udp"]}"#.to_vec(),
        &[],
    );
    assert_eq!(set.status, 200, "{}", says(&set));
    chain.set_vault_secret("x-files.relay", b"the relay's and this node's own secret");
    let given = ask(&chain, AT, "GET", "/ice", vec![], &tokens[0]);
    assert_eq!(given.status, 200, "{}", says(&given));

    // ---- THE 65TH NAME TAKES THE PLACE OF ONE THAT IS DONE WITH: the one written longest ago that keeps
    // nothing and has used nothing. NOT "chat" (it keeps a megabyte) and NOT "ipfs" (it has something of this
    // month to pay), though both are older; and not the name with a relay credential out.
    let owed_before = stats(&chat).owed;
    let one_more = open_in(&chain, &vault, &key, ALICE, "onemore", next());
    assert_eq!(one_more.status, 200, "{}", says(&one_more));
    let now_there = apps();
    assert_eq!(now_there.len(), wire::MAX_APPS, "{now_there:?}");
    for app in ["chat", APP, "onemore"] {
        assert!(
            now_there.iter().any(|a| a == app),
            "{app} is still there: {now_there:?}"
        );
    }
    assert!(
        now_there.contains(&name(0)),
        "a relay credential is out for it: {now_there:?}"
    );
    assert!(
        !now_there.contains(&name(1)),
        "the oldest name that was done with gave its place up: {now_there:?}"
    );
    assert!(now_there.contains(&name(2)), "and only that one");
    assert_eq!(stats(&chat).bytes, 1_000_000, "what is kept is kept");
    assert!(stats(&chat).owed >= owed_before, "and nothing owed went");
    let all: wire::AccountUse =
        psio::from_pssz(&ask(&chain, AT, "GET", "/account", vec![], &ipfs).body).unwrap();
    assert_eq!(
        all.apps
            .iter()
            .find(|a| a.app == APP)
            .map(|a| a.relay_bytes),
        Some(5000),
        "what the month that is open has to pay is still counted"
    );
    // ---- WHAT ANOTHER APP'S SESSION IS TOLD (M11 of the review): ITS OWN APP, AND ONE TOTAL. "chat" does not
    // learn that the person keeps things under 63 other names, nor what under each; the Files app's session
    // is told them all, and the total is the same to both: the sum of what the apps are told.
    wait(2);
    let own: wire::AccountUse =
        psio::from_pssz(&ask(&chain, AT, "GET", "/account", vec![], &chat).body).unwrap();
    assert_eq!(
        own.apps.iter().map(|a| a.app.as_str()).collect::<Vec<_>>(),
        vec!["chat"],
        "another app's session is told its own app only"
    );
    assert_eq!(own.apps[0].bytes, 1_000_000);
    assert_eq!(all.apps.len(), wire::MAX_APPS);
    assert_eq!(
        (own.total.bytes, own.total.relay_bytes, own.total.blocks),
        (1_000_000, 5000, 1),
        "the total is the account's: chat's megabyte and what the relay carried under ipfs"
    );
    assert_eq!(
        (
            all.total.bytes,
            all.total.relay_bytes,
            all.total.blocks,
            all.total.public_out
        ),
        (
            all.apps.iter().map(|a| a.bytes).sum::<u64>(),
            all.apps.iter().map(|a| a.relay_bytes).sum::<u64>(),
            all.apps.iter().map(|a| a.blocks).sum::<u32>(),
            all.apps.iter().map(|a| a.public_out).sum::<u64>()
        )
    );
    assert!(
        all.total.requests > all.apps.iter().find(|a| a.app == APP).unwrap().requests
            && all.total.requests == all.apps.iter().map(|a| a.requests).sum::<u64>(),
        "{:?}",
        all.total
    );
    assert_eq!(
        (own.grace, own.balance),
        (all.grace, all.balance),
        "what the account may run up is one figure, told to both"
    );
    // WHAT IS OWED IS THE ACCOUNT'S, THE SAME TO BOTH. It grows with the time the megabyte is kept, and "chat"
    // asked two milliseconds later, so the two figures differ; but each answer's `total.charge` is taken at the
    // same instant as its `owed`, and nothing else in `owed` (months that ended, what the host drew) moved
    // between the two. So what was owed more to the later asker is exactly what the total cost more: a figure
    // on another basis for one session (its own app twice, storage time left out of one of the two) breaks it.
    assert!(
        own.total.charge > all.total.charge && all.owed >= owed_before,
        "the megabyte went on costing: {} {}",
        all.total.charge,
        own.total.charge
    );
    assert_eq!(
        own.owed - all.owed,
        own.total.charge - all.total.charge,
        "owed {} then {}, the total's charge {} then {}",
        all.owed,
        own.owed,
        all.total.charge,
        own.total.charge
    );
    // The sessions of the name that went are sessions no more (no request of a session makes a row).
    assert_eq!(
        ask(&chain, AT, "GET", "/stats", vec![], &tokens[1]).status,
        401
    );
    assert_eq!(
        ask(&chain, AT, "GET", "/stats", vec![], &tokens[2]).status,
        200
    );

    // ---- WHERE EVERY NAME KEEPS OR OWES SOMETHING, the next one is refused in words. (Every name left has
    // something of this month to pay now.)
    let rest: Vec<String> = now_there
        .iter()
        .filter(|a| *a != "chat" && *a != APP)
        .cloned()
        .collect();
    carried(&rest);
    let refused = open_in(&chain, &vault, &key, ALICE, "another", next());
    assert_eq!(refused.status, 403, "{}", says(&refused));
    assert!(
        says(&refused).starts_with(wire::state::TOO_MANY_APPS),
        "{}",
        says(&refused)
    );
    assert_eq!(apps(), now_there, "and nothing went for it");
    // An app the account has already is still opened, and what was refused left no row behind: it is refused again.
    assert_eq!(
        open_in(&chain, &vault, &key, ALICE, "chat", next()).status,
        200
    );
    assert_eq!(
        open_in(&chain, &vault, &key, ALICE, &name(5), next()).status,
        200
    );
    assert_eq!(
        open_in(&chain, &vault, &key, ALICE, "another", next()).status,
        403
    );
    // The limit is each account's own.
    assert_eq!(
        open_in(&chain, &vault, &key, BOB, "another", next()).status,
        200
    );
    Ok(())
}

#[psibase::test_case(packages("Hosts", "KeyRoots"))]
fn the_relay_credential_is_made_with_the_vaults_secret(
    mut chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    const SECRET: &str = "the relay's and this node's own secret";
    let (vault, key) = host(&mut chain);
    let alice = open(&chain, &vault, &key, ALICE, 1);
    let bob = open(&chain, &vault, &key, BOB, 2);
    let set = ask(&chain, "x-files.\0", "POST", "/config", br#"{"account":"hosta","relay":["stun:turn.psibase.io:3478","turn:turn.psibase.io:3478?transport=udp","turns:turn.psibase.io:5349?transport=tcp"]}"#.to_vec(), &[]);
    assert_eq!(set.status, 200, "{}", says(&set));
    // (NO SECRET IS ITS OWN ANSWER, `no-relay-secret`: not `locked`, which unlocking would mend.)
    let refused = |what: &str| {
        let none = ask(&chain, AT, "GET", "/ice", vec![], &alice);
        assert_eq!(
            (
                none.status,
                header(&none, "X-Files-State").as_deref(),
                says(&none).contains("no relay set up")
            ),
            (503, Some(wire::state::NO_RELAY_SECRET), true),
            "{what}: {}",
            says(&none)
        );
    };
    // THE VAULT IS OPEN AND HOLDS NO SECRET FOR THE RELAY: no credential. Nor with a secret under another
    // service's label, or another label of this one.
    refused("no secret in the vault");
    chain.set_vault_secret("x-signup.relay", SECRET.as_bytes());
    chain.set_vault_secret("x-files.other", SECRET.as_bytes());
    refused("a secret that is not x-files.relay");
    // AN ADMINISTRATOR TYPES IT IN.
    chain.set_vault_secret("x-files.relay", SECRET.as_bytes());
    assert!(
        !says(&ask(&chain, "x-files.\0", "GET", "/config", vec![], &[])).contains(SECRET),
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
    // THE VAULT IS LOCKED: no credential, though the secret was read a moment ago (nothing of it is kept here).
    chain.lock_vault();
    let none = ask(&chain, AT, "GET", "/ice", vec![], &bob);
    assert_eq!(
        (none.status, header(&none, "X-Files-State").as_deref()),
        (503, Some(wire::state::LOCKED)),
        "locked: {}",
        says(&none)
    );
    // OPEN AGAIN: made again, with the secret the vault holds NOW (an administrator changed it meanwhile).
    chain.unlock_vault();
    chain.set_vault_secret("x-files.relay", b"another secret, typed in later");
    let again: wire::Ice =
        psio::from_pssz(&ask(&chain, AT, "GET", "/ice", vec![], &bob).body).unwrap();
    assert_eq!(
        again.credential,
        wire::ice_credential(b"another secret, typed in later", &again.username)
    );
    assert_ne!(
        again.credential,
        wire::ice_credential(SECRET.as_bytes(), &again.username)
    );
    // TAKEN AWAY: none, and said as that (the vault is open).
    chain.set_vault_secret("x-files.relay", b"");
    let none = ask(&chain, AT, "GET", "/ice", vec![], &bob);
    assert_eq!(
        (none.status, header(&none, "X-Files-State").as_deref()),
        (503, Some(wire::state::NO_RELAY_SECRET))
    );
    // AND LOCKED WITH NO SECRET IS `locked`: the vault cannot be asked whether it holds one.
    chain.lock_vault();
    let none = ask(&chain, AT, "GET", "/ice", vec![], &bob);
    assert_eq!(
        (none.status, header(&none, "X-Files-State").as_deref()),
        (503, Some(wire::state::LOCKED))
    );
    Ok(())
}

/// THE OWNER'S RULE, held to the source: this service has no key and no secret of its own making. Every
/// signature, tag and secret is the node's vault's, asked inside `service::vault` and nowhere else; nothing in
/// the service makes a key from bytes, names a played host's key, or keeps a door or a row for one.
/// Planted and caught here: a door answering with a key that is not the vault's (`played::host_public` or a
/// `SigningKey` anywhere in the service; the key read from the configuration row instead of the vault).
#[test]
fn no_key_is_made_or_kept_outside_the_nodes_vault() {
    let source = include_str!("lib.rs");
    let from = source.find("    mod vault {").expect("the vault");
    let to = from + source[from..].find("\n    }\n").expect("its end");
    let outside = format!("{}{}", &source[..from], &source[to..]);
    // Nowhere at all:
    for word in [
        "played::",
        "SigningKey",
        "host_public(",
        "host_sign(",
        "HeldTable",
        "stand_in",
        "serve_unlock",
        "\"/unlock\"",
        "\"/lock\"",
        "c.key",
        "config.key",
    ] {
        assert!(!source.contains(word), "{word} in the service");
    }
    // Only inside the vault module:
    for word in [
        "wire::vault::signer(",
        "wire::vault::sign(",
        "wire::vault::mac(",
        "wire::vault::secret(",
        "wire::vault::unlocked(",
        "hmac_sha1(",
        "fn vault(",
    ] {
        assert!(!outside.contains(word), "{word} outside the vault");
        assert!(source[from..to].contains(word), "{word} is the vault's");
    }
    assert!(
        !outside.contains("hmac_sha256("),
        "a tag made outside the vault"
    );
    // WHAT IS SHOWN AS THE HOST'S KEY is the vault's answer, at the two doors that show one.
    assert_eq!(outside.matches("vault::public_key(vault::HOST)").count(), 1);
    assert_eq!(outside.matches("vault::signer(vault::HOST)").count(), 1);
}
