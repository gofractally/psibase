//! Files at a host, with everything around the plugin played here: the
//! Hosts registry and the key roots directory (other plugins), the vault
//! (the host's `app_sign` / `app_decap`), and the node at a domain.
//!
//! WHO MAY CALL: the Files app's own page and nobody else. NOTHING OF THE
//! PERSON'S IS SIGNED for a domain until the registry lists it for the
//! account the node names AND the node's answer is signed by that row's
//! key. A statement is for one host and one domain; an answer is tried
//! once; a question lasts two minutes.

use hosts_client_api::Host as Row;
use ipfs_client_plugin::__dispatcher as plugin;
use ipfs_client_plugin::api::hosts::{
    state, FileKey, Hello, HostFile, Opening, Seen, Statement, TreeRoot,
};
use key_roots_client_api::keys::{self, KIND_ENC, KIND_SIG};
use key_roots_client_api::{number_of, state as roots_state, Entry};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use std::collections::BTreeMap;
use xfiles_wire as wire;

const VIEW: &str = "ipfs/view";
const CHAIN_HEX: &str = "0707070707070707070707070707070707070707070707070707070707070707";
const CHAIN: [u8; 32] = [7; 32];
const DOMAIN: &str = "psinet.example";
const NOW: u64 = 1_800_000_000_000;

/// The node at a domain: an account it says it is, and the key it holds.
struct Node {
    account: &'static str,
    secret: [u8; 32],
}

impl Node {
    fn key(&self) -> Vec<u8> {
        wire::host_public(&self.secret).unwrap().to_vec()
    }
    /// What it answers to a challenge.
    fn answer(&self, hello: &Hello, now: u64, host_nonce: u8) -> Vec<u8> {
        let asked: wire::Challenge = psio::from_pssz(&hello.body).unwrap();
        let signed = wire::ChallengeSigned {
            account: self.account.into(),
            domain: asked.domain,
            time_ms: now,
            nonce: asked.nonce,
            host_nonce: vec![host_nonce; 16],
        };
        let signature = wire::host_sign(&self.secret, &wire::challenge_digest(&signed)).unwrap();
        psio::to_pssz(&wire::ChallengeAnswer { signed, signature })
    }
    /// What it answers to a root update it takes.
    fn ack(&self, update: &[u8], host_bytes: u64) -> Vec<u8> {
        let update: wire::RootUpdate = psio::from_pssz(update).unwrap();
        let host_time_ms = NOW + 5;
        let host_signature = wire::host_sign(
            &self.secret,
            &wire::ack_digest(&update.root, &update.signature, host_time_ms, host_bytes),
        )
        .unwrap();
        psio::to_pssz(&wire::RootAck {
            root: update.root,
            signature: update.signature,
            host_time_ms,
            host_bytes,
            host_signature,
        })
    }
}

const A: Node = Node {
    account: "hosta",
    secret: [0xA1; 32],
};
const B: Node = Node {
    account: "hostb",
    secret: [0xB2; 32],
};

struct World {
    /// The registry: account -> (domains, key).
    registry: BTreeMap<String, (Vec<String>, Vec<u8>)>,
    /// An account's own list of hosts (`hosts_of`).
    listed: BTreeMap<String, Vec<String>>,
    /// Accounts with key roots, and the vault seed of each.
    rooted: BTreeMap<String, u8>,
    /// What the vault was asked to sign: (context, digest).
    signed: Vec<(Vec<u8>, Vec<u8>)>,
    decapped: usize,
    vault_fails: Option<&'static str>,
    next: u64,
    /// What the CLIENT asked the person (title | text), and what they answer: 0 the first choice (yes), 1 Cancel.
    asked: Vec<String>,
    answer: u32,
    /// The plugin's own tables on this device.
    tables: psibase_client_plugin::store::Store,
}

fn secrets(seed: u8, account: &str) -> (keys::Xprv, keys::Xprv) {
    let number = number_of(account).unwrap();
    (
        keys::root_private(&[seed; 32], &CHAIN, number, KIND_ENC).unwrap(),
        keys::root_private(&[seed; 32], &CHAIN, number, KIND_SIG).unwrap(),
    )
}

fn sig_key(seed: u8, account: &str, app: &str) -> [u8; 33] {
    keys::app_public(
        &secrets(seed, account).1.public().unwrap(),
        number_of(app).unwrap(),
    )
    .unwrap()
}

impl World {
    fn start() -> World {
        broker::reset();
        broker::set_now(NOW);
        let mut world = World {
            listed: BTreeMap::new(),
            registry: BTreeMap::new(),
            rooted: BTreeMap::new(),
            signed: Vec::new(),
            decapped: 0,
            vault_fails: None,
            next: 10,
            asked: Vec::new(),
            answer: 0,
            tables: Default::default(),
        };
        world
            .registry
            .insert("hosta".into(), (vec![DOMAIN.into()], A.key()));
        world
            .registry
            .insert("hostb".into(), (vec!["b.example".into()], B.key()));
        world.rooted.insert("alice".into(), 1);
        broker::login(plugin, "alice", "ipfs", CHAIN_HEX);
        world.serve(None);
        world
    }

    fn scope(app: &str) -> keys::Scope {
        keys::Scope {
            chain_id: CHAIN,
            account: number_of("alice").unwrap(),
            app: number_of(app).unwrap(),
        }
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..2000 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let body = match (envelope.to.as_str(), envelope.method.as_str()) {
                    ("hosts", "claimants") => {
                        let (domain,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(
                            &self
                                .registry
                                .iter()
                                .filter(|(_, (domains, _))| domains.contains(&domain))
                                .map(|(account, _)| account.clone())
                                .collect::<Vec<String>>(),
                        )
                    }
                    ("hosts", "hosts_of") => {
                        let (account,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.listed.get(&account).cloned().unwrap_or_default())
                    }
                    ("hosts", "host") => {
                        let (account,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.registry.get(&account).map(|(domains, key)| Row {
                            account: account.clone(),
                            domains: domains.clone(),
                            key: key.clone(),
                            ..Row::default()
                        }))
                    }
                    ("key-roots", "roots_of") => {
                        let (accounts,): (Vec<String>,) = psio::from_pssz(&envelope.body).unwrap();
                        let entries: Vec<Entry> = accounts
                            .iter()
                            .map(|account| match self.rooted.get(account) {
                                Some(seed) => {
                                    let (enc, sig) = secrets(*seed, account);
                                    Entry {
                                        account: account.clone(),
                                        state: roots_state::ROOTS,
                                        version: 1,
                                        suite: keys::SUITE,
                                        enc_root: enc.public().unwrap().encode().to_vec(),
                                        sig_root: sig.public().unwrap().encode().to_vec(),
                                    }
                                }
                                None => Entry {
                                    account: account.clone(),
                                    state: roots_state::NO_ROOTS,
                                    ..Entry::default()
                                },
                            })
                            .collect();
                        psio::to_pssz(&entries)
                    }
                    (HOST, "app_sign") => {
                        if let Some(kind) = self.vault_fails {
                            let error =
                                psibase_client_plugin::Error::of(kind, "the vault is not open");
                            broker::reply(
                                plugin,
                                envelope.request,
                                ERROR,
                                error.to_string().into_bytes(),
                            );
                            continue;
                        }
                        // The vault signs with alice's key IN THE ASKING PLUGIN'S APP: ipfs.
                        let a: args::app_sign = psio::from_pssz(&envelope.body).unwrap();
                        let secret =
                            keys::app_private(&secrets(1, "alice").1, number_of("ipfs").unwrap())
                                .unwrap();
                        let out: Vec<Vec<u8>> = a
                            .items
                            .iter()
                            .map(|item| {
                                self.signed
                                    .push((item.context.clone(), item.digest.clone()));
                                keys::sign_for(
                                    &secret,
                                    &Self::scope("ipfs"),
                                    &item.context,
                                    item.digest.as_slice().try_into().unwrap(),
                                )
                                .unwrap()
                                .to_vec()
                            })
                            .collect();
                        psio::to_pssz(&out)
                    }
                    (HOST, "app_decap") => {
                        let a: args::app_decap = psio::from_pssz(&envelope.body).unwrap();
                        let secret =
                            keys::app_private(&secrets(1, "alice").0, number_of("ipfs").unwrap())
                                .unwrap();
                        self.decapped += a.items.len();
                        let out: Vec<Vec<u8>> = a
                            .items
                            .iter()
                            .map(|item| {
                                keys::decapsulate(
                                    &secret,
                                    &Self::scope("ipfs"),
                                    &item.context,
                                    item.eph.as_slice().try_into().unwrap(),
                                )
                                .unwrap()
                                .to_vec()
                            })
                            .collect();
                        psio::to_pssz(&out)
                    }
                    (HOST, "ask") => {
                        let a: args::ask = psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(a.question.choices.len(), 2);
                        self.asked.push(format!(
                            "{} | {} | {}",
                            a.question.title, a.question.text, a.question.choices[0]
                        ));
                        psio::to_pssz(&self.answer)
                    }
                    (HOST, "table_get") => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.tables.get(&a.table, &a.key))
                    }
                    (HOST, "table_apply") => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.tables.apply(&a.writes))
                    }
                    (HOST, "subscribe") => continue,
                    (to, method) => panic!("the plugin asked {to} for {method}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    fn call_from(
        &mut self,
        from: &str,
        origin: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(String::from_utf8_lossy(&reply.body).to_string())
        }
    }
    fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_from(VIEW, "ipfs", method, body)
    }
    fn hello(&mut self, domain: &str) -> Hello {
        psio::from_pssz(
            &self
                .view("host_hello", psio::to_pssz(&(domain.to_string(),)))
                .unwrap(),
        )
        .unwrap()
    }
    fn open(&mut self, domain: &str, answer: Vec<u8>) -> Opening {
        psio::from_pssz(
            &self
                .view("host_open", psio::to_pssz(&(domain.to_string(), answer)))
                .unwrap(),
        )
        .unwrap()
    }
    /// Asks, has `node` answer, opens.
    fn meet(&mut self, domain: &str, node: &Node) -> Opening {
        let hello = self.hello(domain);
        self.open(domain, node.answer(&hello, NOW, 9))
    }
    /// The page hands the new list; the plugin opens the old one (`tree`, the block `last` names) itself.
    fn tree_root(
        &mut self,
        domain: &str,
        last: &[u8],
        tree: &[u8],
        files: Vec<HostFile>,
    ) -> Result<TreeRoot, String> {
        self.view(
            "tree_root",
            psio::to_pssz(&(domain.to_string(), last.to_vec(), tree.to_vec(), files)),
        )
        .map(|b| {
            psio::from_pssz::<Option<TreeRoot>>(&b)
                .unwrap()
                .expect("key roots")
        })
    }
    /// A list made the root, the host's answer seen: (the host's ack, the list's block).
    fn settle(
        &mut self,
        node: &Node,
        last: &[u8],
        tree: &[u8],
        files: Vec<HostFile>,
    ) -> (Vec<u8>, Vec<u8>) {
        let made = self.tree_root(DOMAIN, last, tree, files).unwrap();
        let ack = node.ack(&made.update, 0);
        assert_eq!(self.seen(DOMAIN, &made.update, &ack).state, state::OK);
        (ack, made.block)
    }
    fn seen(&mut self, domain: &str, sent: &[u8], ack: &[u8]) -> Seen {
        psio::from_pssz(
            &self
                .view(
                    "host_seen",
                    psio::to_pssz(&(domain.to_string(), sent.to_vec(), ack.to_vec())),
                )
                .unwrap(),
        )
        .unwrap()
    }
}

fn every_call() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("host_hello", psio::to_pssz(&(DOMAIN.to_string(),))),
        (
            "host_open",
            psio::to_pssz(&(DOMAIN.to_string(), vec![1u8; 8])),
        ),
        ("host_listed", psio::to_pssz(&(DOMAIN.to_string(),))),
        ("my_host_domains", psio::to_pssz(&())),
        ("sweep_host", psio::to_pssz(&(DOMAIN.to_string(),))),
        (
            "tree_root",
            psio::to_pssz(&(
                DOMAIN.to_string(),
                Vec::<u8>::new(),
                Vec::<u8>::new(),
                Vec::<HostFile>::new(),
            )),
        ),
        (
            "drop_body",
            psio::to_pssz(&(
                DOMAIN.to_string(),
                Vec::<u8>::new(),
                Vec::<u8>::new(),
                vec![wire::cid_bytes(0x55, &[6; 32])],
            )),
        ),
        (
            "host_seen",
            psio::to_pssz(&(DOMAIN.to_string(), Vec::<u8>::new(), vec![1u8; 8])),
        ),
        ("seal_keys", psio::to_pssz(&(1u32,))),
        ("open_keys", psio::to_pssz(&(vec![vec![1u8; 80]],))),
        ("tree_open", psio::to_pssz(&(vec![1u8; 80],))),
        (
            "permit_body",
            psio::to_pssz(&(
                DOMAIN.to_string(),
                Vec::<u8>::new(),
                Vec::<u8>::new(),
                "a.txt".to_string(),
                1u8,
                Vec::<String>::new(),
            )),
        ),
        (
            "host_statement",
            psio::to_pssz(&(DOMAIN.to_string(), vec![1u8; 8])),
        ),
        ("kept_blocks", psio::to_pssz(&(vec![1u8; 8],))),
    ]
}

#[test]
fn only_the_files_apps_own_page_may_call_and_nothing_is_made_for_anyone_else() {
    let mut world = World::start();
    // A session is open at a verified host: the most a stranger could hope to use.
    assert_eq!(world.meet(DOMAIN, &A).state, state::OK);
    let signed = world.signed.len();
    for (from, origin) in [
        ("shop", "shop"),      // another app's plugin, from its own page
        ("shop", "ipfs"),      // another app's plugin, called on a chain the Files page started
        ("shop/view", "shop"), // another app's page
        ("shop/view", "ipfs"), // another app's page claiming this origin
        ("ipfs/view", "shop"), // this app's page, on a chain another app's page started
        ("ipfs", "ipfs"),      // not a page at all
        (HOST, "ipfs"),
    ] {
        for (method, body) in every_call() {
            let refused = world.call_from(from, origin, method, body).unwrap_err();
            assert!(
                refused.contains("own page only"),
                "{from} on {origin} calling {method}: {refused}"
            );
        }
    }
    assert_eq!(
        (world.signed.len(), world.decapped, world.asked.len()),
        (signed, 0, 0),
        "the vault was asked nothing for them, and the person nothing"
    );
}

#[test]
fn a_verified_host_gets_a_statement_for_it_alone_built_by_the_plugin() {
    let mut world = World::start();
    let hello = world.hello(DOMAIN);
    let opening = world.open(DOMAIN, A.answer(&hello, NOW, 9));
    assert_eq!(
        (opening.state.as_str(), opening.host.as_str()),
        (state::OK, "hosta"),
        "{}",
        opening.why
    );
    let request: wire::SessionRequest = psio::from_pssz(&opening.body).unwrap();
    // What was signed is the record the plugin built: this host, this domain, this account, this app, thirty minutes, the node's nonce.
    assert_eq!(
        request.session,
        wire::Session {
            host: "hosta".into(),
            domain: DOMAIN.into(),
            account: "alice".into(),
            app: "ipfs".into(),
            expires_ms: NOW + 30 * 60 * 1000,
            host_nonce: vec![9; 16]
        }
    );
    assert_eq!(
        world.signed,
        vec![(
            wire::context::SESSION.to_vec(),
            wire::session_digest(&request.session).to_vec()
        )]
    );
    let key = sig_key(1, "alice", "ipfs");
    // Host A takes it ...
    assert_eq!(
        wire::check_session(&request, "hosta", DOMAIN, &CHAIN, &key, NOW + 1000),
        Ok(())
    );
    // ... HOST B REFUSES IT, at its own domain or relaying from A's; so does A at another domain.
    assert_eq!(
        wire::check_session(&request, "hostb", "b.example", &CHAIN, &key, NOW),
        Err("this statement is for another host")
    );
    assert_eq!(
        wire::check_session(&request, "hostb", DOMAIN, &CHAIN, &key, NOW),
        Err("this statement is for another host")
    );
    assert_eq!(
        wire::check_session(&request, "hosta", "b.example", &CHAIN, &key, NOW),
        Err("this statement is for another host")
    );
    // EXPIRY: half an hour later it opens nothing.
    assert_eq!(
        wire::check_session(
            &request,
            "hosta",
            DOMAIN,
            &CHAIN,
            &key,
            NOW + 30 * 60 * 1000
        ),
        Err("this statement has expired")
    );
    // It is not the account's signature in another app, nor of another kind of record.
    assert!(!keys::verify_for(
        &sig_key(1, "alice", "chat"),
        &World::scope("chat"),
        wire::context::SESSION,
        &wire::session_digest(&request.session),
        &request.signature
    ));
    assert!(!keys::verify_for(
        &key,
        &World::scope("ipfs"),
        wire::context::ROOT,
        &wire::session_digest(&request.session),
        &request.signature
    ));

    // REPLAY: the same answer again opens nothing (the question was used), and nothing more is signed.
    let again = world.open(DOMAIN, A.answer(&hello, NOW, 9));
    assert_eq!(again.state, state::NOT_VERIFIED);
    assert!(again.why.contains("no question is open") && again.body.is_empty());
    assert_eq!(world.signed.len(), 1);
}

#[test]
fn nothing_is_signed_for_a_domain_the_chain_does_not_bind_to_the_node() {
    let mut world = World::start();
    let refused = |world: &mut World, domain: &str, node: &Node, says: &str| {
        let opening = world.meet(domain, node);
        assert_eq!(
            opening.state,
            state::NOT_VERIFIED,
            "{domain} {}",
            node.account
        );
        assert!(opening.why.contains(says), "{}", opening.why);
        assert!(opening.body.is_empty());
    };
    // A REGISTERED-LOOKING NAME UNDER THE NETWORK'S ROOT that the registry does not list: whoever answers there.
    refused(
        &mut world,
        "hosta.psinet.example",
        &A,
        "does not list hosta.psinet.example for hosta",
    );
    refused(
        &mut world,
        "evil.psinet.example",
        &Node {
            account: "evil",
            secret: [3; 32],
        },
        "evil is not a registered host",
    );
    // A REGISTERED HOST'S DOMAIN WHOSE NODE NAMES ANOTHER ACCOUNT (hostb is registered, but not for this domain).
    refused(
        &mut world,
        DOMAIN,
        &B,
        "does not list psinet.example for hostb",
    );
    // The node names the right account but does not hold the key that account published (somebody in the middle).
    refused(
        &mut world,
        DOMAIN,
        &Node {
            account: "hosta",
            secret: [3; 32],
        },
        "does not hold the key",
    );
    // Another account claims the same domain on chain too: the node's key decides, and it is not that account's.
    world.registry.insert(
        "squatter".into(),
        (
            vec![DOMAIN.into()],
            Node {
                account: "squatter",
                secret: [4; 32],
            }
            .key(),
        ),
    );
    refused(
        &mut world,
        DOMAIN,
        &Node {
            account: "squatter",
            secret: A.secret,
        },
        "does not hold the key",
    );
    // A host that has published no key.
    world
        .registry
        .insert("keyless".into(), (vec!["k.example".into()], Vec::new()));
    refused(
        &mut world,
        "k.example",
        &Node {
            account: "keyless",
            secret: [5; 32],
        },
        "published no key",
    );
    // An answer to another question, or for another domain, or not of now.
    let hello = world.hello(DOMAIN);
    let _newer = world.hello(DOMAIN);
    assert!(world
        .open(DOMAIN, A.answer(&hello, NOW, 9))
        .why
        .contains("did not answer this question"));
    let other = world.hello("b.example");
    let hello = world.hello(DOMAIN);
    let _ = other;
    let mut crossed: wire::ChallengeAnswer = psio::from_pssz(&A.answer(&hello, NOW, 9)).unwrap();
    crossed.signed.domain = "b.example".into();
    assert!(world
        .open(DOMAIN, psio::to_pssz(&crossed))
        .why
        .contains("another domain"));
    let hello = world.hello(DOMAIN);
    assert!(world
        .open(DOMAIN, A.answer(&hello, NOW - 6 * 60 * 1000, 9))
        .why
        .contains("not of now"));
    // A QUESTION LASTS TWO MINUTES.
    let hello = world.hello(DOMAIN);
    broker::advance(2 * 60 * 1000 + 1);
    assert!(world
        .open(DOMAIN, A.answer(&hello, NOW + 2 * 60 * 1000, 9))
        .why
        .contains("no question is open"));
    // Not a domain at all: an error before anything.
    for bad in [
        "localhost",
        "PSINET.example",
        "psinet.example:8080",
        "psinet.example.",
        "a/b.example",
        "",
    ] {
        assert!(
            world
                .view("host_hello", psio::to_pssz(&(bad.to_string(),)))
                .is_err(),
            "{bad:?}"
        );
    }
    assert!(
        world.signed.is_empty(),
        "the vault signed nothing in all of this"
    );
    // And with none of it verified, no root is signed for the domain either.
    assert!(world
        .tree_root(DOMAIN, &[], &[], vec![])
        .unwrap_err()
        .contains("not been verified"));
}

#[test]
fn an_account_with_no_key_roots_is_told_so_and_a_closed_vault_is_a_state() {
    let mut world = World::start();
    world.rooted.clear();
    let opening = world.meet(DOMAIN, &A);
    assert_eq!(
        (
            opening.state.as_str(),
            opening.host.as_str(),
            opening.body.len()
        ),
        (state::NO_ROOTS, "hosta", 0)
    );
    assert!(world.signed.is_empty());
    let none: Option<Vec<FileKey>> =
        psio::from_pssz(&world.view("seal_keys", psio::to_pssz(&(2u32,))).unwrap()).unwrap();
    assert_eq!(none, None);

    world.rooted.insert("alice".into(), 1);
    world.vault_fails = Some(psibase_client_plugin::kind::VAULT_LOCKED);
    let opening = world.meet(DOMAIN, &A);
    assert_eq!(
        (opening.state.as_str(), opening.why.as_str()),
        (state::NO_VAULT, "vault-locked")
    );
}

#[test]
fn a_root_update_is_built_here_in_sequence_and_the_hosts_answer_is_checked_against_the_chains_key()
{
    let mut world = World::start();
    assert_eq!(world.meet(DOMAIN, &A).state, state::OK);
    let key = sig_key(1, "alice", "ipfs");
    // The first: sequence 1, linked to nothing. THE PAGE NAMES NO ROOT: it hands the list, the plugin seals it and
    // signs for the block it made itself.
    let made = world
        .tree_root(
            DOMAIN,
            &[],
            &[],
            vec![file("a.txt", 5000, 1), file("b.txt", 0, 2)],
        )
        .unwrap();
    let (first, cid) = (
        made.update.clone(),
        wire::cid_bytes(0x55, &wire::sha256(&made.block)),
    );
    let update: wire::RootUpdate = psio::from_pssz(&first).unwrap();
    assert_eq!(
        update.root,
        wire::Root {
            account: "alice".into(),
            app: "ipfs".into(),
            host: "hosta".into(),
            domain: DOMAIN.into(),
            root: cid.clone(),
            sequence: 1,
            bytes: 5000,
            files: 2,
            time_ms: NOW,
            previous: vec![0; 32]
        }
    );
    assert_eq!(
        wire::check_root(&update, None, "hosta", DOMAIN, "alice", "ipfs", &CHAIN, &key),
        Ok(())
    );
    assert_eq!(
        world.signed.last().unwrap(),
        &(
            wire::context::ROOT.to_vec(),
            wire::root_digest(&update.root).to_vec()
        )
    );
    // Host B would not take it.
    assert_eq!(
        wire::check_root(&update, None, "hostb", DOMAIN, "alice", "ipfs", &CHAIN, &key),
        Err("this update is for another host")
    );
    // The host's answer: checked.
    let ack = A.ack(&first, 5000);
    // Countersigned by a key that is not the one on chain (somebody between): refused.
    let forged = Node {
        account: "hosta",
        secret: [3; 32],
    }
    .ack(&first, 5000);
    assert!(world
        .seen(DOMAIN, &first, &forged)
        .why
        .contains("not by the key it published"));
    // The host's numbers changed after it signed: refused.
    let mut padded: wire::RootAck = psio::from_pssz(&ack).unwrap();
    padded.host_bytes = 9;
    assert_eq!(
        world.seen(DOMAIN, &first, &psio::to_pssz(&padded)).state,
        state::NOT_VERIFIED
    );
    // A root the account never signed, handed back with the host's real signature: refused.
    let mut invented: wire::RootUpdate = update.clone();
    invented.root.root = wire::cid_bytes(0x55, &[8; 32]);
    assert!(world
        .seen(DOMAIN, &[], &A.ack(&psio::to_pssz(&invented), 5000))
        .why
        .contains("not signed by this account"));
    let seen = world.seen(DOMAIN, &first, &ack);
    assert_eq!(
        (
            seen.state.as_str(),
            seen.sequence,
            seen.root.clone(),
            seen.host_bytes
        ),
        (state::OK, 1, cid.clone(), 5000),
        "{}",
        seen.why
    );
    // The second follows the first as the host answered it; an answer to another update than the one sent: refused.
    let second = world
        .tree_root(
            DOMAIN,
            &ack,
            &made.block,
            vec![
                file("a.txt", 5000, 1),
                file("b.txt", 0, 2),
                file("c.txt", 7, 3),
            ],
        )
        .unwrap();
    assert!(world
        .seen(DOMAIN, &second.update, &ack)
        .why
        .contains("another update"));
    let next: wire::RootUpdate = psio::from_pssz(&second.update).unwrap();
    assert_eq!(
        (next.root.sequence, next.root.previous.clone()),
        (2, wire::root_digest(&update.root).to_vec())
    );
    assert_eq!(
        wire::check_root(
            &next,
            Some(&update.root),
            "hosta",
            DOMAIN,
            "alice",
            "ipfs",
            &CHAIN,
            &key
        ),
        Ok(())
    );
    // Built on a last root that does not check, or with a list that is not the one the root names: nothing is signed.
    let signed = world.signed.len();
    assert!(world
        .tree_root(DOMAIN, &forged, &made.block, vec![])
        .is_err());
    assert!(world
        .tree_root(DOMAIN, &ack, &[1, 2, 3], vec![])
        .unwrap_err()
        .contains("not the list the root names"));
    assert_eq!((world.signed.len(), world.asked.len()), (signed, 0));
}

/// A file of the list: `n` names its content.
fn file(path: &str, size: u64, n: u8) -> HostFile {
    HostFile {
        path: path.into(),
        size,
        cid: wire::cid_text(&wire::cid_bytes(0x55, &[n; 32])),
        sealed_key: vec![7; 97],
        parts: if size == 0 {
            vec![]
        } else {
            vec![wire::cid_bytes(0x55, &[n + 100; 32])]
        },
        time_ms: NOW,
    }
}

#[test]
fn what_the_files_page_cannot_do_without_the_person_pressing_what_the_client_draws() {
    // THE FILES PAGE RUNNING HOSTILE CODE (a preview that runs script): it passes the own-page gate. What it then
    // cannot do alone: stop keeping a file, make one public at the person's cost, or take every key at once.
    let mut world = World::start();
    assert_eq!(world.meet(DOMAIN, &A).state, state::OK);
    let (ack, tree) = world.settle(
        &A,
        &[],
        &[],
        vec![
            file("a.txt", 10, 1),
            file("docs/b.txt", 20, 2),
            file("c.txt", 30, 3),
        ],
    );
    assert!(world.asked.is_empty(), "storing files asks nothing");

    // ---- DELETING: a list that no longer keeps a file is signed only after the person's press, which names the
    // ---- files and the host. "Cancel": nothing is signed.
    let signed = world.signed.len();
    world.answer = 1;
    let refused = world
        .tree_root(DOMAIN, &ack, &tree, vec![file("a.txt", 10, 1)])
        .unwrap_err();
    assert!(refused.contains("declined"), "{refused}");
    assert_eq!(world.signed.len(), signed);
    assert_eq!(world.asked.len(), 1);
    assert!(
        world.asked[0].starts_with(&format!("Delete from {DOMAIN}?"))
            && world.asked[0].contains("docs/b.txt")
            && world.asked[0].contains("c.txt")
            && world.asked[0].ends_with("| Delete"),
        "{}",
        world.asked[0]
    );
    // An empty list (everything gone) is the same question, not a way round it.
    assert!(world
        .tree_root(DOMAIN, &ack, &tree, vec![])
        .unwrap_err()
        .contains("declined"));
    // Other content under the same name is a replacement, and asked as one.
    assert!(world
        .tree_root(
            DOMAIN,
            &ack,
            &tree,
            vec![
                file("a.txt", 10, 9),
                file("docs/b.txt", 20, 2),
                file("c.txt", 30, 3)
            ]
        )
        .unwrap_err()
        .contains("declined"));
    assert!(
        world.asked[2].starts_with(&format!("Replace at {DOMAIN}?"))
            && world.asked[2].contains("a.txt"),
        "{}",
        world.asked[2]
    );
    assert_eq!(world.signed.len(), signed);
    // A file added, and a file moved to another name (the same content is still kept), ask nothing.
    let asked = world.asked.len();
    world
        .tree_root(
            DOMAIN,
            &ack,
            &tree,
            vec![
                file("a.txt", 10, 1),
                file("docs/b.txt", 20, 2),
                file("c.txt", 30, 3),
                file("d.txt", 40, 4),
            ],
        )
        .unwrap();
    world
        .tree_root(
            DOMAIN,
            &ack,
            &tree,
            vec![
                file("a.txt", 10, 1),
                file("docs/b.txt", 20, 2),
                file("renamed.txt", 30, 3),
            ],
        )
        .unwrap();
    assert_eq!(world.asked.len(), asked);
    // The person presses Delete: signed, and the host takes it.
    world.answer = 0;
    let (ack2, tree2) = world.settle(
        &A,
        &ack,
        &tree,
        vec![file("a.txt", 10, 1), file("docs/b.txt", 20, 2)],
    );

    // ---- DROPPING BLOCKS: the plugin signs the order only for blocks the list the host holds now does not name.
    let drop = |world: &mut World, last: &[u8], tree: &[u8], cids: Vec<Vec<u8>>| {
        world
            .view(
                "drop_body",
                psio::to_pssz(&(DOMAIN.to_string(), last.to_vec(), tree.to_vec(), cids)),
            )
            .map(|b| psio::from_pssz::<Vec<u8>>(&b).unwrap())
    };
    let part = |n: u8| wire::cid_bytes(0x55, &[n + 100; 32]);
    let signed = world.signed.len();
    assert!(
        drop(&mut world, &ack2, &tree2, vec![part(3), part(1)])
            .unwrap_err()
            .contains("not dropped"),
        "a part of a listed file"
    );
    assert!(
        drop(
            &mut world,
            &ack2,
            &tree2,
            vec![wire::cid_bytes(0x55, &[2; 32])]
        )
        .unwrap_err()
        .contains("not dropped"),
        "a listed file's own id (the block others read it by)"
    );
    assert!(drop(
        &mut world,
        &ack2,
        &tree2,
        vec![wire::cid_bytes(0x55, &wire::sha256(&tree2))]
    )
    .unwrap_err()
    .contains("itself"));
    // With an older root and its list (where the file was not yet kept): refused, the device has seen a later one.
    assert!(drop(&mut world, &[], &[], vec![part(1)])
        .unwrap_err()
        .contains("stale"));
    assert_eq!(world.signed.len(), signed);
    // The deleted file's part, and the list before: dropped, by an order made at the root the plugin checked.
    let order: wire::SignedDrop = psio::from_pssz(
        &drop(
            &mut world,
            &ack2,
            &tree2,
            vec![part(3), wire::cid_bytes(0x55, &wire::sha256(&tree))],
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        (
            order.drop.sequence,
            order.drop.host.as_str(),
            order.drop.domain.as_str(),
            order.drop.account.as_str(),
            order.drop.app.as_str(),
            order.drop.cids.len()
        ),
        (2, "hosta", DOMAIN, "alice", "ipfs", 2)
    );
    assert_eq!(
        wire::check_order(
            (
                &order.drop.account,
                &order.drop.app,
                &order.drop.host,
                &order.drop.domain
            ),
            "hosta",
            DOMAIN,
            "alice",
            "ipfs",
            &CHAIN,
            &sig_key(1, "alice", "ipfs"),
            wire::context::DROP,
            &wire::drop_digest(&order.drop),
            &order.signature
        ),
        Ok(())
    );
    assert_eq!(world.signed.last().unwrap().0, wire::context::DROP.to_vec());

    // ---- PUBLIC, I PAY: asked with the file's name, the host and that the person pays for every read.
    let permit = |world: &mut World, path: &str, read: u8, readers: &[&str]| {
        world
            .view(
                "permit_body",
                psio::to_pssz(&(
                    DOMAIN.to_string(),
                    ack2.clone(),
                    tree2.clone(),
                    path.to_string(),
                    read,
                    readers.iter().map(|r| r.to_string()).collect::<Vec<_>>(),
                )),
            )
            .map(|b| psio::from_pssz::<Vec<u8>>(&b).unwrap())
    };
    let (signed, asked) = (world.signed.len(), world.asked.len());
    world.answer = 1;
    assert!(permit(&mut world, "docs/b.txt", wire::read::PUBLIC, &[])
        .unwrap_err()
        .contains("declined"));
    let question = world.asked.last().unwrap().clone();
    assert!(
        question.starts_with("Make docs/b.txt public?")
            && question.contains("hosta")
            && question.contains(DOMAIN)
            && question.contains("YOU PAY hosta for every read by anybody")
            && question.ends_with("| Make public"),
        "{question}"
    );
    assert_eq!((world.signed.len(), world.asked.len()), (signed, asked + 1));
    world.answer = 0;
    let order: wire::SignedPermit =
        psio::from_pssz(&permit(&mut world, "docs/b.txt", wire::read::PUBLIC, &[]).unwrap())
            .unwrap();
    // The id is the plugin's own reading of the list, not the page's word; so is the root it was signed at.
    assert_eq!(order.order.sequence, 2);
    let first_at = order.order.time_ms;
    assert_eq!(
        order.order.permit,
        wire::Permit {
            cids: vec![wire::cid_bytes(0x55, &[2; 32])],
            read: wire::read::PUBLIC,
            readers: vec![]
        }
    );
    assert_eq!(
        wire::check_order(
            (
                &order.order.account,
                &order.order.app,
                &order.order.host,
                &order.order.domain
            ),
            "hosta",
            DOMAIN,
            "alice",
            "ipfs",
            &CHAIN,
            &sig_key(1, "alice", "ipfs"),
            wire::context::PERMIT,
            &wire::permit_digest(&order.order),
            &order.signature
        ),
        Ok(())
    );
    // A list of accounts, and taking it back: signed, no question (nobody else pays, and nothing is lost).
    let asked = world.asked.len();
    let order: wire::SignedPermit =
        psio::from_pssz(&permit(&mut world, "a.txt", wire::read::LIST, &["bob"]).unwrap()).unwrap();
    assert_eq!(
        (order.order.permit.read, order.order.permit.readers.clone()),
        (wire::read::LIST, vec!["bob".to_string()])
    );
    // Each is signed later than the one before, whatever the clock says: a host takes only a later one.
    assert!(
        order.order.time_ms > first_at,
        "{} then {}",
        first_at,
        order.order.time_ms
    );
    assert_eq!(world.asked.len(), asked);
    assert!(permit(&mut world, "nothing.txt", wire::read::PUBLIC, &[])
        .unwrap_err()
        .contains("not in your files"));
    assert!(permit(&mut world, "a.txt", 0, &[])
        .unwrap_err()
        .contains("who may read"));
    assert!(
        permit(&mut world, "a.txt", wire::read::LIST, &["Not A Name"])
            .unwrap_err()
            .contains("not an account")
    );
}

#[test]
fn a_host_that_goes_back_gets_nothing_signed_on_top() {
    let mut world = World::start();
    assert_eq!(world.meet(DOMAIN, &A).state, state::OK);
    let (ack1, tree1) = world.settle(&A, &[], &[], vec![file("a.txt", 10, 1)]);
    let (ack2, _tree2) = world.settle(
        &A,
        &ack1,
        &tree1,
        vec![file("a.txt", 10, 1), file("b.txt", 20, 2)],
    );
    let signed = world.signed.len();
    // "You keep nothing here": not believed by a device that saw update 2, and NO SECOND FIRST ROOT is signed.
    let none = world.seen(DOMAIN, &[], &[]);
    assert_eq!(none.state, state::WENT_BACK, "{}", none.why);
    assert!(world
        .tree_root(DOMAIN, &[], &[], vec![file("z.txt", 1, 9)])
        .unwrap_err()
        .contains("stale"));
    // An older root the account did sign, answered again: told as going back, and nothing is signed on it.
    let old = world.seen(DOMAIN, &[], &ack1);
    assert_eq!(old.state, state::WENT_BACK);
    assert!(
        old.why.contains("update 1") && old.why.contains("update 2"),
        "{}",
        old.why
    );
    assert!(world
        .tree_root(
            DOMAIN,
            &ack1,
            &tree1,
            vec![file("a.txt", 10, 1), file("z.txt", 1, 9)]
        )
        .unwrap_err()
        .contains("stale"));
    assert_eq!((world.signed.len(), world.asked.len()), (signed, 0));
    // The root it did last see is still good. And the memory outlives the plugin's run (its own persistent table).
    assert_eq!(world.seen(DOMAIN, &[], &ack2).state, state::OK);
    // A device that never saw this host has nothing to tell it by: it takes "none" (stated, not solved here).
    world.tables = Default::default();
    assert_eq!(world.seen(DOMAIN, &[], &[]).state, state::OK);
}

#[test]
fn content_keys_are_fresh_and_only_the_accounts_vault_in_this_app_opens_their_boxes() {
    let mut world = World::start();
    let made: Option<Vec<FileKey>> =
        psio::from_pssz(&world.view("seal_keys", psio::to_pssz(&(3u32,))).unwrap()).unwrap();
    let made = made.unwrap();
    assert_eq!(made.len(), 3);
    assert!(
        made.iter().all(|k| k.key.len() == 32)
            && made[0].key != made[1].key
            && made[1].key != made[2].key
    );
    assert_eq!(
        (world.signed.len(), world.decapped),
        (0, 0),
        "sealing needs no vault: it is to the public key"
    );
    // A box of another app's (sealed to alice's key in `chat`) and bytes that are no box, among them.
    let chat = keys::app_public(
        &secrets(1, "alice").0.public().unwrap(),
        number_of("chat").unwrap(),
    )
    .unwrap();
    let foreign = keys::seal_to(
        &chat,
        &World::scope("chat"),
        wire::context::FILE_KEY,
        &[1; 32],
        &[2; 32],
    )
    .unwrap();
    // ONE FILE'S KEY A CALL (the file being opened): never a list of them.
    let open = |world: &mut World, sealed: Vec<Vec<u8>>| {
        world
            .view("open_keys", psio::to_pssz(&(sealed,)))
            .map(|b| psio::from_pssz::<Vec<Vec<u8>>>(&b).unwrap())
    };
    assert!(open(
        &mut world,
        vec![made[0].sealed.clone(), made[2].sealed.clone()]
    )
    .unwrap_err()
    .contains("one file's key at a time"));
    assert_eq!(
        open(&mut world, vec![made[0].sealed.clone()]).unwrap(),
        vec![made[0].key.clone()]
    );
    assert_eq!(
        open(&mut world, vec![foreign]).unwrap(),
        vec![Vec::<u8>::new()]
    );
    assert_eq!(
        open(&mut world, vec![vec![1, 2, 3]]).unwrap(),
        vec![Vec::<u8>::new()]
    );
    assert_eq!(
        world.decapped, 2,
        "what is not a box is not put to the vault"
    );
    // MANY KEYS: after 120 in ten minutes the person is asked by the client, once; "Cancel" opens no more, "Go on"
    // holds for the action (ten minutes) however many files it opens.
    for _ in 3..120 {
        open(&mut world, vec![made[1].sealed.clone()]).unwrap();
    }
    assert!(
        world.asked.is_empty(),
        "looking around a folder asks nothing"
    );
    world.answer = 1;
    assert!(open(&mut world, vec![made[1].sealed.clone()])
        .unwrap_err()
        .contains("declined"));
    assert!(
        world.asked[0].starts_with("Go on opening files in ipfs?")
            && world.asked[0].contains("120"),
        "{}",
        world.asked[0]
    );
    world.answer = 0;
    for _ in 0..300 {
        assert_eq!(
            open(&mut world, vec![made[1].sealed.clone()]).unwrap(),
            vec![made[1].key.clone()]
        );
    }
    assert_eq!(world.asked.len(), 2, "asked once for the whole action");
    // Ten quiet minutes later it is as at first.
    broker::set_now(NOW + 11 * 60 * 1000);
    open(&mut world, vec![made[1].sealed.clone()]).unwrap();
    assert_eq!(world.asked.len(), 2);
    broker::set_now(NOW);
    assert!(
        world.view("seal_keys", psio::to_pssz(&(0u32,))).is_err()
            && world.view("seal_keys", psio::to_pssz(&(257u32,))).is_err()
    );
}

#[test]
fn the_tree_is_one_sealed_block_only_the_account_opens() {
    let mut world = World::start();
    assert_eq!(world.meet(DOMAIN, &A).state, state::OK);
    let file = |path: &str, size: u64| file(path, size, size as u8);
    let seal = |world: &mut World, files: Vec<HostFile>| {
        world
            .tree_root(DOMAIN, &[], &[], files)
            .map(|made| Some(made.block))
    };
    let block = seal(
        &mut world,
        vec![
            file("video/holiday.mov", 9),
            file("a.txt", 0),
            file("notes.md", 3),
        ],
    )
    .unwrap()
    .unwrap();
    // The host sees a box: none of the names is in it.
    assert!(!block.windows(7).any(|w| w == b"holiday") && !block.windows(5).any(|w| w == b"a.txt"));
    let files: Option<Vec<HostFile>> = psio::from_pssz(
        &world
            .view("tree_open", psio::to_pssz(&(block.clone(),)))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        files
            .unwrap()
            .iter()
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>(),
        vec!["a.txt", "notes.md", "video/holiday.mov"],
        "in the order of their paths"
    );
    // Changed by one bit on the way: not a tree. Bytes that are no box: not a tree.
    let mut bent = block.clone();
    *bent.last_mut().unwrap() ^= 1;
    for not in [bent, vec![1, 2, 3]] {
        let files: Option<Vec<HostFile>> =
            psio::from_pssz(&world.view("tree_open", psio::to_pssz(&(not,))).unwrap()).unwrap();
        assert_eq!(files, None);
    }
    // A box of the account's that is not a tree (a file key's box) does not open as one.
    let made: Option<Vec<FileKey>> =
        psio::from_pssz(&world.view("seal_keys", psio::to_pssz(&(1u32,))).unwrap()).unwrap();
    let files: Option<Vec<HostFile>> = psio::from_pssz(
        &world
            .view(
                "tree_open",
                psio::to_pssz(&(made.unwrap()[0].sealed.clone(),)),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(files, None);
    // What is not a tree is not sealed: a path twice, a path that leaves, parts that are no ids.
    assert!(seal(&mut world, vec![file("a", 1), file("a", 2)]).is_err());
    for bad in ["", "/a", "a//b", "../a", "a/./b"] {
        assert!(seal(&mut world, vec![file(bad, 1)]).is_err(), "{bad:?}");
    }
    assert!(seal(
        &mut world,
        vec![HostFile {
            parts: vec![vec![1, 2]],
            ..file("a", 1)
        }]
    )
    .is_err());
}

#[test]
fn a_statement_is_shown_only_as_the_verified_hosts_signed_word_about_this_account() {
    let mut world = World::start();
    assert_eq!(world.meet(DOMAIN, &A).state, state::OK);
    let signed_before = world.signed.len();
    let made = |node: &Node, account: &str, change: fn(&mut wire::Statement)| {
        let mut s = wire::Statement {
            host: "hosta".into(),
            domain: DOMAIN.into(),
            account: account.into(),
            app: "ipfs".into(),
            period: 202612,
            time_ms: NOW,
            bytes: 5000,
            blocks: 3,
            byte_ms: 2 * wire::GB * wire::PRICE_MONTH_MS,
            bytes_out: 3_000_000_000,
            storage_price: 8000,
            net_price: 100,
            ..Default::default()
        };
        s.charge = wire::charge_of(&s);
        change(&mut s);
        let host_signature = wire::host_sign(&node.secret, &wire::statement_digest(&s)).unwrap();
        psio::to_pssz(&wire::SignedStatement {
            statement: s,
            host_signature,
        })
    };
    let read = |world: &mut World, body: Vec<u8>| -> Statement {
        psio::from_pssz(
            &world
                .view("host_statement", psio::to_pssz(&(DOMAIN.to_string(), body)))
                .unwrap(),
        )
        .unwrap()
    };
    let good = read(&mut world, made(&A, "alice", |_| {}));
    assert_eq!(
        (good.state.as_str(), good.period, good.bytes, good.charge),
        (state::OK, 202612, 5000, 2 * 8000 + 3 * 100),
        "{}",
        good.why
    );
    // By a key that is not the host's on chain; about another account; a charge its own numbers do not give; not a statement.
    for (what, body) in [
        ("another key", made(&B, "alice", |_| {})),
        ("another account", made(&A, "bob", |_| {})),
        ("an overcharge", made(&A, "alice", |s| s.charge += 1)),
        ("other bytes", vec![7u8; 40]),
    ] {
        let refused = read(&mut world, body);
        assert_eq!(
            (refused.state.as_str(), refused.charge, refused.bytes),
            (state::NOT_VERIFIED, 0, 0),
            "{what}: {}",
            refused.why
        );
    }
    // A host that was not verified in this run has no word to show.
    assert!(world
        .view(
            "host_statement",
            psio::to_pssz(&("other.example".to_string(), made(&A, "alice", |_| {})))
        )
        .unwrap_err()
        .contains("not been verified"));
    assert_eq!(world.signed.len(), signed_before);
}

#[test]
fn the_page_learns_whether_a_domain_is_a_registered_hosts_before_it_contacts_it() {
    let mut world = World::start();
    let listed = |world: &mut World, domain: &str| -> Vec<String> {
        psio::from_pssz(
            &world
                .view("host_listed", psio::to_pssz(&(domain.to_string(),)))
                .unwrap(),
        )
        .unwrap()
    };
    assert_eq!(listed(&mut world, DOMAIN), vec!["hosta".to_string()]);
    assert!(listed(&mut world, "nobody.example").is_empty());
    assert!(world
        .view("host_listed", psio::to_pssz(&("not a domain".to_string(),)))
        .is_err());
}

#[test]
fn the_page_learns_the_domains_of_the_accounts_own_hosts() {
    let mut world = World::start();
    let mine = |world: &mut World| -> Vec<String> {
        psio::from_pssz(&world.view("my_host_domains", psio::to_pssz(&())).unwrap()).unwrap()
    };
    assert!(mine(&mut world).is_empty(), "no list: nowhere to look");
    // In the account's order; one that is no host any more has no domain; a name twice is once; a domain that
    // is not one a host can register is left out.
    world.registry.insert(
        "hostc".into(),
        (
            vec![DOMAIN.into(), "c.example".into(), "not a domain".into()],
            Vec::new(),
        ),
    );
    world.listed.insert(
        "alice".into(),
        vec![
            "hostb".into(),
            "gone".into(),
            "hosta".into(),
            "hostc".into(),
        ],
    );
    assert_eq!(
        mine(&mut world),
        vec![
            "b.example".to_string(),
            DOMAIN.to_string(),
            "c.example".to_string()
        ]
    );
}
