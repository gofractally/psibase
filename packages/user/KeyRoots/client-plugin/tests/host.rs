//! THE DIRECTORY'S PLUGIN ITSELF against a played host: `key_of`'s ask,
//! `key_reply`, what becomes of an answer, the panel's list, Adopt and
//! Dismiss, and WHO IS ANSWERED (`key_of`, `review_key`), as calls of the
//! plugin (no node, no broker, no vault). The host here keeps the plugin's
//! tables, answers the directory's query from two maps (counting the
//! reads), plays the three vault calls (`key_ask`, `key_answer`,
//! `key_answer_open`), counting each, and the client's question (`ask`),
//! keeping what was asked: what must never reach a vault, the node or the
//! person is shown by the count.
//!
//! The pure rules are `ask.rs` and `key_of.rs`; the real host's side is
//! `packages/user/Supervisor/ui/src/host/key-ask.test.ts`.

use key_roots_client_api::{
    changed, fingerprint, first_contact_key, key_kind, key_state, ChangedKeys, KeyOf,
    MAX_REMEMBERED_BY_APP,
};
use key_roots_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{MadeAsk, OpenedAnswer};
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use std::collections::BTreeMap;

const APP: &str = "notes";
const PANEL: &str = "key-roots/view";
/// The words of the refusal where a plugin asks about an app that is not its own.
const OWN_APP: &str = "is answered for its own app";
/// The client's question about bob's changed row in `notes`: its title.
const BOBS_ROW: &str = "bob's key in notes has changed";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}
/// A published first-contact key of the vectors.
fn published(case: usize) -> Vec<u8> {
    let path = format!(
        "{}/../../../../rust/psibase_app_keys/vectors/app-keys.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    unhex(file["cases"][case]["first_contact"].as_str().unwrap())
}
/// A plain key that is one (any valid point does: a child of the published key).
fn plain(first: &[u8], name: &str) -> Vec<u8> {
    first_contact_key(first, name).unwrap().to_vec()
}

/// The played host of one device, signed in as `alice`.
struct Host {
    store: Store,
    /// What the chain's directory holds: an account's published key.
    chain: BTreeMap<String, Vec<u8>>,
    /// What it holds as an account's plain row in an app (none: that app has no row of the account).
    rows: BTreeMap<(String, String), Vec<u8>>,
    /// How often the plugin had the host read the node.
    reads: usize,
    /// The questions the plugin had the person asked (their titles), and the choice the person makes.
    asked: Vec<String>,
    says: u32,
    /// Every account that is not in `chain` has this published key (None: no keys).
    anybody: Option<Vec<u8>>,
    /// What the HOST reads as an account's published key where that is another than the plugin is told.
    host_reads: BTreeMap<String, Vec<u8>>,
    /// THE VAULT REFUSES TO MAKE AN ASK (it is locked; it was asked too often): `key_ask` fails.
    refuses_asks: bool,
    /// The vault's messages, as the host would send them.
    asks: Vec<(String, String)>,
    answered: Vec<(String, String, Vec<u8>)>,
    opened: Vec<(String, String, Vec<u8>, Vec<u8>)>,
    /// What the next opening says (the vault's word); None: it does not open.
    opens_as: Option<(u8, Vec<u8>)>,
    /// What `key_answer` says: the bytes, or a refusal's words.
    answers_as: Result<Vec<u8>, String>,
    next: u64,
}

impl Host {
    fn start() -> Host {
        broker::reset();
        broker::login(plugin, "alice", "key-roots", "c0ffee");
        let mut host = Host {
            store: Store::default(),
            chain: BTreeMap::new(),
            rows: BTreeMap::new(),
            reads: 0,
            asked: Vec::new(),
            says: 0,
            anybody: None,
            host_reads: BTreeMap::new(),
            refuses_asks: false,
            asks: Vec::new(),
            answered: Vec::new(),
            opened: Vec::new(),
            opens_as: None,
            answers_as: Err("host: key_answer: no vault".into()),
            next: 100,
        };
        host.serve(None);
        host
    }

    fn first_contact(&self, account: &str) -> Option<Vec<u8>> {
        self.chain
            .get(account)
            .cloned()
            .or_else(|| self.anybody.clone())
    }

    /// The directory's answer to the plugin's one query (`account_query`).
    fn query(&self, text: &str) -> String {
        let quoted: Vec<&str> = text.split('"').collect();
        assert!(
            text.starts_with("query { keysOf(accounts: [\"") && quoted.len() == 5,
            "the plugin asked its service: {text}"
        );
        let (account, app) = (quoted[1], quoted[3]);
        let row = self.rows.get(&(account.to_string(), app.to_string()));
        match (self.first_contact(account), row) {
            (Some(first), Some(row)) => format!(
                r#"{{"data":{{"keysOf":[{{"account":"{account}","state":"key","kind":1,"key":"{}","firstContact":"{}"}}]}}}}"#,
                hex(row),
                hex(&first)
            ),
            (Some(first), None) => format!(
                r#"{{"data":{{"keysOf":[{{"account":"{account}","state":"first-contact","kind":0,"key":"","firstContact":"{}"}}]}}}}"#,
                hex(&first)
            ),
            (None, _) => format!(
                r#"{{"data":{{"keysOf":[{{"account":"{account}","state":"no-keys","kind":0,"key":"","firstContact":""}}]}}}}"#
            ),
        }
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..100_000 {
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
                assert_eq!(
                    envelope.to, HOST,
                    "the plugin sent a request to {}",
                    envelope.to
                );
                let id = envelope.request;
                let refuse = |words: &str| {
                    broker::reply(plugin, id, ERROR, psio::to_pssz(&words.to_string()))
                };
                let body = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.get(&a.table, &a.key).unwrap())
                    }
                    "table_scan" => {
                        let a: args::table_scan = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.scan(&a.table, &a.page).unwrap())
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes).unwrap())
                    }
                    "ask" => {
                        let a: args::ask = psio::from_pssz(&envelope.body).unwrap();
                        self.asked.push(a.question.title);
                        psio::to_pssz(&self.says)
                    }
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        self.reads += 1;
                        let body = self
                            .query(&String::from_utf8(a.request.body).unwrap())
                            .into_bytes();
                        psio::to_pssz(&Stamped {
                            body,
                            block: Some(Stamp {
                                number: 7,
                                id: String::new(),
                            }),
                        })
                    }
                    "key_ask" => {
                        let a: args::key_ask = psio::from_pssz(&envelope.body).unwrap();
                        self.asks.push((a.to.clone(), a.app.clone()));
                        if self.refuses_asks {
                            refuse("host: key_ask: the vault makes no ask now");
                            continue;
                        }
                        let Some(first_contact) = self
                            .host_reads
                            .get(&a.to)
                            .cloned()
                            .or_else(|| self.first_contact(&a.to))
                        else {
                            refuse("host: key_ask: no published key");
                            continue;
                        };
                        // (Sixteen bytes that are this ask's alone, and a point.)
                        let mut ask = vec![self.asks.len() as u8; 16];
                        ask[..8].copy_from_slice(&(self.asks.len() as u64).to_le_bytes());
                        ask.extend_from_slice(&plain(&first_contact, "eph"));
                        psio::to_pssz(&MadeAsk { ask, first_contact })
                    }
                    "key_answer" => {
                        let a: args::key_answer = psio::from_pssz(&envelope.body).unwrap();
                        self.answered.push((a.from, a.app, a.ask));
                        match &self.answers_as {
                            Ok(bytes) => psio::to_pssz(bytes),
                            Err(words) => {
                                refuse(words);
                                continue;
                            }
                        }
                    }
                    "key_answer_open" => {
                        let a: args::key_answer_open = psio::from_pssz(&envelope.body).unwrap();
                        let first_contact = self
                            .host_reads
                            .get(&a.from)
                            .cloned()
                            .or_else(|| self.first_contact(&a.from))
                            .unwrap_or_default();
                        self.opened.push((a.from, a.app, a.ask, a.answer));
                        psio::to_pssz(&match &self.opens_as {
                            Some((kind, key)) => OpenedAnswer {
                                opened: true,
                                kind: *kind,
                                key: key.clone(),
                                first_contact,
                            },
                            None => OpenedAnswer::default(),
                        })
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, id, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A call of the plugin by `from` (an app's plugin, or a view): its answer, or the refusal's words.
    fn call<A, R>(&mut self, from: &str, method: &str, arguments: A) -> Result<R, String>
    where
        A: psio::pssz::PsszPack<psio::Pssz>,
        R: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>,
    {
        self.next += 1;
        broker::request(plugin, from, self.next, method, psio::to_pssz(&arguments));
        let reply = self.serve(Some(self.next)).expect("an answer");
        if reply.method == OK {
            Ok(psio::from_pssz::<R>(&reply.body).unwrap_or_else(|e| panic!("{method}: {e}")))
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// `from` asks what to seal to for `account` in `app`: the answer, or the refusal's words.
    fn asks_key_of(&mut self, from: &str, account: &str, app: &str) -> Result<KeyOf, String> {
        self.call(from, "key_of", (account.to_string(), app.to_string()))
    }
    /// The same, where it is answered (a refusal fails the test at the line that asked).
    #[track_caller]
    fn key_of(&mut self, from: &str, account: &str, app: &str) -> KeyOf {
        self.asks_key_of(from, account, app).unwrap()
    }
    /// `from` has the person asked about `account`'s changed key in `app`: whether it was adopted, or the
    /// refusal's words.
    fn review_key(&mut self, from: &str, account: &str, app: &str) -> Result<bool, String> {
        self.call(from, "review_key", (account.to_string(), app.to_string()))
    }
    /// The app's plugin hands over what came beside a message from `account`.
    fn came(&mut self, account: &str, answer: &[u8]) {
        let said: Option<Vec<u8>> = self
            .call(
                APP,
                "key_reply",
                (
                    account.to_string(),
                    APP.to_string(),
                    None::<Vec<u8>>,
                    Some(answer.to_vec()),
                ),
            )
            .unwrap();
        assert_eq!(said, None);
    }
    fn changed_keys(&mut self) -> ChangedKeys {
        self.call(PANEL, "changed_keys", ()).unwrap()
    }
}

/// An answer that names `ask`: its 16 bytes, then a box of a plain key's size filled with `fill`.
fn answer_to(ask: &[u8], fill: u8) -> Vec<u8> {
    let mut answer = ask[..16].to_vec();
    answer.extend_from_slice(&[fill; 50]);
    answer
}

/// A device that knows bob in `notes`: the ask it made for him.
fn with_bob() -> (Host, Vec<u8>, Vec<u8>) {
    let mut host = Host::start();
    let first = published(0);
    host.chain.insert("bob".into(), first.clone());
    let ask = host.key_of(APP, "bob", APP).ask.expect("an ask");
    (host, first, ask)
}

/// A device that used bob's row in `notes`, where the chain holds ANOTHER row of his there now: a key that
/// changed, which the person has not been shown.
fn with_bobs_changed_row() -> Host {
    let mut host = Host::start();
    let first = published(0);
    host.chain.insert("bob".into(), first.clone());
    let row = ("bob".to_string(), APP.to_string());
    host.rows.insert(row.clone(), plain(&first, "one"));
    host.key_of(APP, "bob", APP);
    host.rows.insert(row, plain(&first, "two"));
    host
}

#[test]
fn key_of_is_refused_to_another_apps_plugin_before_anything_is_read_or_remembered() {
    let mut host = Host::start();
    let first = published(0);
    host.chain.insert("bob".into(), first.clone());
    host.rows
        .insert(("bob".into(), APP.into()), plain(&first, "one"));
    // (The node's reads, and the rows an answered ask would make: bob's key, his row in `notes`, the asker's count.)
    let kept = |host: &Host| {
        (
            host.reads,
            host.store.len("AccountKeyByNumber"),
            host.store.len("AppKeyByNumber"),
            host.store.len("AskedByNumber"),
        )
    };
    let before = kept(&host);
    // ANOTHER APP'S PLUGIN, AND ANOTHER APP'S VIEW, asking about `notes`: refused.
    for from in ["chat", "chat/view"] {
        assert!(
            host.asks_key_of(from, "bob", APP)
                .unwrap_err()
                .contains(OWN_APP),
            "{from}"
        );
    }
    // AND NOTHING WAS DONE FOR IT: the node was not read, and the device remembers nothing more.
    assert_eq!(kept(&host), before);
}

#[test]
fn key_of_answers_the_directorys_own_view_for_any_app() {
    let (mut host, first, _) = with_bob();
    let said = host.asks_key_of(PANEL, "bob", APP);
    assert_eq!(
        said.map(|said| (said.state, said.key)),
        Ok((key_state::KEY, plain(&first, APP)))
    );
}

/// What `from` is answered about bob in `notes` on a device that knows him there: while his published key is the
/// one remembered (the state, the block), and once it is another (the state, which key changed, the block, the
/// key that was used before). The played node stamps every read with block 7.
fn told_of_bob(from: &str) -> ((u8, u32), (u8, u8, u32, Vec<u8>)) {
    let (mut host, _, _) = with_bob();
    let known = host.key_of(from, "bob", APP);
    host.chain.insert("bob".into(), published(1));
    let other = host.key_of(from, "bob", APP);
    (
        (known.state, known.block),
        (other.state, other.changed, other.block, other.was),
    )
}

#[test]
fn an_apps_plugin_is_told_neither_the_block_a_key_was_first_read_at_nor_the_key_used_before() {
    // (`changed` it is told, and which key changed: that is what stops it sealing to a changed key.)
    assert_eq!(
        told_of_bob(APP),
        (
            (key_state::KEY, 0),
            (key_state::CHANGED, changed::ACCOUNT, 0, Vec::new())
        )
    );
}

#[test]
fn an_apps_own_view_is_answered_as_its_plugin_is_without_the_block_and_the_key_used_before() {
    // (An app's view is the app's code as its plugin is: only the directory's own view is answered whole.)
    assert_eq!(
        told_of_bob("notes/view"),
        (
            (key_state::KEY, 0),
            (key_state::CHANGED, changed::ACCOUNT, 0, Vec::new())
        )
    );
}

#[test]
fn the_directorys_own_view_is_told_the_block_and_the_key_used_before() {
    assert_eq!(
        told_of_bob(PANEL),
        (
            (key_state::KEY, 7),
            (key_state::CHANGED, changed::ACCOUNT, 7, published(0))
        )
    );
}

#[test]
fn review_key_is_refused_to_another_apps_plugin_and_the_person_is_asked_nothing() {
    let mut host = with_bobs_changed_row();
    // (The person here would say "Use the new key" to whatever they are asked.)
    host.says = 1;
    let reads = host.reads;
    // ANOTHER APP'S PLUGIN, AND ANOTHER APP'S VIEW, naming `notes`: refused.
    for from in ["chat", "chat/view"] {
        assert!(
            host.review_key(from, "bob", APP)
                .unwrap_err()
                .contains(OWN_APP),
            "{from}"
        );
    }
    // AND NOTHING WAS DONE FOR IT: the person was asked nothing, the node was not read, and the key this device
    // seals to for bob in `notes` is the one it was (`notes` itself is still answered `changed`).
    let (asked, read) = (host.asked.len(), host.reads - reads);
    assert_eq!(
        (asked, read, host.key_of(APP, "bob", APP).state),
        (0, 0, key_state::CHANGED)
    );
}

#[test]
fn review_key_asks_the_person_for_the_apps_own_plugin_and_its_view() {
    let mut host = with_bobs_changed_row();
    // (The first choice, which changes nothing: so each of the two is asked about the same changed key.)
    host.says = 0;
    for from in [APP, "notes/view"] {
        let before = host.asked.len();
        let said = host.review_key(from, "bob", APP);
        assert_eq!(
            (said, &host.asked[before..]),
            (Ok(false), &[BOBS_ROW.to_string()][..]),
            "{from}"
        );
    }
}

#[test]
fn review_key_asks_the_person_for_the_directorys_own_view_whatever_the_app() {
    let mut host = with_bobs_changed_row();
    host.says = 0;
    let said = host.review_key(PANEL, "bob", APP);
    assert_eq!(
        (said, &host.asked[..]),
        (Ok(false), &[BOBS_ROW.to_string()][..])
    );
}

#[test]
fn the_persons_yes_through_review_key_from_the_apps_own_plugin_adopts_the_new_row() {
    let mut host = with_bobs_changed_row();
    // (The second choice: "Use the new key".)
    host.says = 1;
    let said = host.review_key(APP, "bob", APP);
    let after = host.key_of(APP, "bob", APP);
    // ADOPTED: the answer is true, the person was asked once, and THE NEW ROW IS THE KEY IN USE, which the app is
    // answered from now on.
    assert_eq!(
        (
            said,
            &host.asked[..],
            after.state,
            after.kind,
            &after.key[..]
        ),
        (
            Ok(true),
            &[BOBS_ROW.to_string()][..],
            key_state::KEY,
            key_kind::PLAIN,
            &plain(&published(0), "two")[..]
        )
    );
}

#[test]
fn key_of_is_refused_to_another_apps_plugin_and_puts_an_ask_for_the_app_itself_which_is_made_once()
{
    let mut host = Host::start();
    let first = published(0);
    host.chain.insert("bob".into(), first.clone());
    host.chain.insert("alice".into(), published(1));
    // ANOTHER APP'S PLUGIN asking about `notes`: REFUSED (an app's plugin is answered for its own app). THE
    // USER'S OWN KEY: the child, and no ask is made.
    assert!(host
        .asks_key_of("chat", "bob", APP)
        .unwrap_err()
        .contains(OWN_APP));
    assert_eq!(host.key_of(APP, "alice", APP).ask, None);
    assert!(host.asks.is_empty());
    // THE APP'S OWN PLUGIN: the child, and an ask of the vault's.
    let said = host.key_of(APP, "bob", APP);
    assert_eq!(
        (said.state, said.kind, &said.key[..]),
        (
            key_state::KEY,
            key_kind::FIRST_CONTACT,
            &plain(&first, APP)[..]
        )
    );
    let ask = said.ask.expect("an ask");
    assert_eq!(ask.len(), 49);
    assert_eq!(host.asks, [("bob".to_string(), APP.to_string())]);
    // AGAIN, from the plugin or its view: the same ask, and the vault is not asked again.
    assert_eq!(host.key_of(APP, "bob", APP).ask, Some(ask.clone()));
    assert_eq!(host.key_of("notes/view", "bob", APP).ask, Some(ask.clone()));
    assert_eq!(host.asks.len(), 1);
    // BOB'S PUBLISHED KEY IS ANOTHER: `changed`, and no ask rides.
    host.chain.insert("bob".into(), published(1));
    let said = host.key_of(APP, "bob", APP);
    assert_eq!((said.state, said.ask), (key_state::CHANGED, None));
    assert_eq!(host.asks.len(), 1);
}

#[test]
fn no_ask_where_the_host_read_another_published_key_than_the_plugin_did() {
    let mut host = Host::start();
    host.chain.insert("bob".into(), published(0));
    host.host_reads.insert("bob".into(), published(1));
    let said = host.key_of(APP, "bob", APP);
    assert_eq!(
        (said.state, said.kind, said.ask),
        (key_state::KEY, key_kind::FIRST_CONTACT, None)
    );
    // (The vault was asked; what it made is for another key, and is not kept: asked anew next time.)
    assert_eq!(host.asks.len(), 1);
    assert_eq!(host.store.len("AskByNumber"), 0);
    host.host_reads.clear();
    assert!(host.key_of(APP, "bob", APP).ask.is_some());
    assert_eq!((host.asks.len(), host.store.len("AskByNumber")), (2, 1));
}

#[test]
fn no_ask_where_the_vault_refuses_to_make_one_and_nothing_is_kept_for_it() {
    let mut host = Host::start();
    let first = published(0);
    host.chain.insert("bob".into(), first.clone());
    // THIS DEVICE USES BOB'S KEY ALREADY: the panel asked about him in the app (that is counted under the
    // directory, and the view is given no ask).
    host.key_of(PANEL, "bob", APP);
    let before = host.store.clone();
    // THE VAULT REFUSES TO MAKE AN ASK, and the app's own plugin asks what to seal to for bob.
    host.refuses_asks = true;
    let said = host.key_of(APP, "bob", APP);
    // THE FIRST-CONTACT CHILD, AND NO ASK. The vault WAS asked, once. AND THE DEVICE HOLDS WHAT IT HELD: no ask was
    // written, and nothing is counted for the app.
    assert_eq!(
        (
            said.state,
            said.kind,
            said.key,
            said.ask,
            &host.asks,
            &host.store
        ),
        (
            key_state::KEY,
            key_kind::FIRST_CONTACT,
            plain(&first, APP),
            None,
            &vec![("bob".to_string(), APP.to_string())],
            &before
        )
    );
}

#[test]
fn key_reply_is_for_the_app_whose_plugin_calls_and_nobody_else() {
    let (mut host, _, ask) = with_bob();
    host.opens_as = Some((key_kind::PLAIN, plain(&published(0), "one")));
    host.answers_as = Ok(vec![9; 66]);
    let (theirs, answer) = (vec![3u8; 49], answer_to(&ask, 1));
    // ANOTHER APP'S PLUGIN, the panel, and a name that is none: refused, and no vault is asked anything.
    for from in ["chat", "chat/view", PANEL] {
        let said: Result<Option<Vec<u8>>, String> = host.call(
            from,
            "key_reply",
            (
                "bob".to_string(),
                APP.to_string(),
                Some(theirs.clone()),
                Some(answer.clone()),
            ),
        );
        assert!(
            said.unwrap_err()
                .contains("the app is the one whose plugin calls"),
            "{from}"
        );
    }
    let said: Result<Option<Vec<u8>>, String> = host.call(
        APP,
        "key_reply",
        (
            "Bob!".to_string(),
            APP.to_string(),
            Some(theirs.clone()),
            Some(answer.clone()),
        ),
    );
    assert!(said.unwrap_err().contains("is not an account name"));
    // TO ONESELF: nothing.
    let said: Option<Vec<u8>> = host
        .call(
            APP,
            "key_reply",
            (
                "alice".to_string(),
                APP.to_string(),
                Some(theirs.clone()),
                Some(answer.clone()),
            ),
        )
        .unwrap();
    assert_eq!(said, None);
    assert!(host.answered.is_empty() && host.opened.is_empty());
    assert_eq!(host.store.len("AnswerByNumber"), 0);
    // THE APP'S OWN PLUGIN: the vault's answer to the ask that came, to put in the message being sent.
    let said: Option<Vec<u8>> = host
        .call(
            APP,
            "key_reply",
            (
                "bob".to_string(),
                APP.to_string(),
                Some(theirs.clone()),
                None::<Vec<u8>>,
            ),
        )
        .unwrap();
    assert_eq!(said, Some(vec![9; 66]));
    assert_eq!(
        host.answered,
        [("bob".to_string(), APP.to_string(), theirs.clone())]
    );
    // AN ASK THAT IS NOT ONE never reaches the host.
    let said: Option<Vec<u8>> = host
        .call(
            APP,
            "key_reply",
            (
                "bob".to_string(),
                APP.to_string(),
                Some(vec![3u8; 48]),
                None::<Vec<u8>>,
            ),
        )
        .unwrap();
    assert_eq!((said, host.answered.len()), (None, 1));
    // THE HOST REFUSES (the key is held removed; no page of the app asked; too often): nothing to put, no error.
    host.answers_as = Err("key-held: key_answer: you removed your key in notes".into());
    let said: Option<Vec<u8>> = host
        .call(
            APP,
            "key_reply",
            (
                "bob".to_string(),
                APP.to_string(),
                Some(theirs.clone()),
                None::<Vec<u8>>,
            ),
        )
        .unwrap();
    assert_eq!((said, host.answered.len()), (None, 2));
    // WHAT THE HOST SAYS THAT IS NOT OF AN ANSWER'S SIZE is not put in a message.
    host.answers_as = Ok(vec![9; 67]);
    let said: Option<Vec<u8>> = host
        .call(
            APP,
            "key_reply",
            (
                "bob".to_string(),
                APP.to_string(),
                Some(theirs),
                None::<Vec<u8>>,
            ),
        )
        .unwrap();
    assert_eq!(said, None);
}

#[test]
fn an_answer_nobody_asked_for_never_reaches_the_vault() {
    let mut host = Host::start();
    let first = published(0);
    host.chain.insert("bob".into(), first.clone());
    host.chain.insert("carol".into(), first.clone());
    host.opens_as = Some((key_kind::PLAIN, plain(&first, "one")));
    // NO ASK WAS MADE for bob on this device.
    host.came("bob", &[5u8; 66]);
    assert!(host.opened.is_empty());
    let ask = host.key_of(APP, "bob", APP).ask.unwrap();
    // It names ANOTHER ask; it is not of an answer's size; it came from an account that was not asked.
    host.came("bob", &[5u8; 66]);
    host.came("bob", &answer_to(&ask, 1)[..65]);
    host.came("carol", &answer_to(&ask, 1));
    assert!(host.opened.is_empty());
    assert_eq!(
        host.store.len("AnswerByNumber") + host.store.len("DifferingAnswerByNumber"),
        0
    );
    // BOB'S PUBLISHED KEY CHANGED since the ask: not opened either (the panel's matter first).
    host.chain.insert("bob".into(), published(1));
    host.came("bob", &answer_to(&ask, 1));
    assert!(host.opened.is_empty());
    // The one that names the ask, under the key it was made for: opened, once.
    host.chain.insert("bob".into(), first);
    host.came("bob", &answer_to(&ask, 1));
    assert_eq!(host.opened.len(), 1);
    assert_eq!(
        host.opened[0],
        (
            "bob".to_string(),
            APP.to_string(),
            ask.clone(),
            answer_to(&ask, 1)
        )
    );
}

#[test]
fn an_answer_that_opens_is_the_key_in_use_and_one_that_does_not_changes_nothing() {
    let (mut host, first, ask) = with_bob();
    let key = plain(&first, "one");
    // IT DOES NOT OPEN: nothing changes, and nothing is said to the app.
    host.came("bob", &answer_to(&ask, 1));
    assert_eq!(
        (host.opened.len(), host.store.len("AnswerByNumber")),
        (1, 0)
    );
    assert_eq!(host.key_of(APP, "bob", APP).kind, key_kind::FIRST_CONTACT);
    // THE HOST OPENED IT UNDER ANOTHER PUBLISHED KEY than the plugin read: dropped.
    host.opens_as = Some((key_kind::PLAIN, key.clone()));
    host.host_reads.insert("bob".into(), published(1));
    host.came("bob", &answer_to(&ask, 2));
    assert_eq!(
        (host.opened.len(), host.store.len("AnswerByNumber")),
        (2, 0)
    );
    host.host_reads.clear();
    // WHAT THE VAULT SAYS IS NOT A KEY of the kind it names: dropped.
    host.opens_as = Some((key_kind::PLAIN, vec![7u8; 33]));
    host.came("bob", &answer_to(&ask, 3));
    assert_eq!(
        (host.opened.len(), host.store.len("AnswerByNumber")),
        (3, 0)
    );
    // IT OPENS: bob's own key in the app, used from now on in the child's place; no ask rides any more.
    host.opens_as = Some((key_kind::PLAIN, key.clone()));
    host.came("bob", &answer_to(&ask, 4));
    let said = host.key_of(APP, "bob", APP);
    assert_eq!(
        (said.state, said.kind, &said.key[..], said.ask),
        (key_state::KEY, key_kind::PLAIN, &key[..], None)
    );
    // ANOTHER APP'S PLUGIN asking about `notes` IS REFUSED: what bob answered about `notes` is `notes`' to know.
    assert!(host
        .asks_key_of("chat", "bob", APP)
        .unwrap_err()
        .contains(OWN_APP));
    // THE SAME BYTES AGAIN (they ride every message until bob's side stops): the vault is not asked again.
    let opened = host.opened.len();
    host.came("bob", &answer_to(&ask, 4));
    assert_eq!(host.opened.len(), opened);
    // The same key in other bytes: opened, and nothing changes.
    host.came("bob", &answer_to(&ask, 5));
    assert_eq!(host.opened.len(), opened + 1);
    assert_eq!(host.key_of(APP, "bob", APP).key, key);
    assert!(host.changed_keys().keys.is_empty());
}

#[test]
fn a_differing_answer_is_listed_and_the_person_adopts_it_or_dismisses_it() {
    let (mut host, first, ask) = with_bob();
    let (one, two, three) = (
        plain(&first, "one"),
        plain(&first, "two"),
        plain(&first, "three"),
    );
    host.opens_as = Some((key_kind::PLAIN, one.clone()));
    host.came("bob", &answer_to(&ask, 1));
    // ANOTHER KEY than the one in use: `changed`, with no key (and the app is not told the key that was in use:
    // the panel shows it); listed in the panel as an answer.
    host.opens_as = Some((key_kind::PLAIN, two.clone()));
    host.came("bob", &answer_to(&ask, 2));
    let said = host.key_of(APP, "bob", APP);
    assert_eq!(
        (said.state, said.changed, said.key.len(), said.was.len()),
        (key_state::CHANGED, changed::ANSWER, 0, 0)
    );
    let listed = host.changed_keys();
    assert_eq!(listed.keys.len(), 1);
    let entry = listed.keys[0].clone();
    assert_eq!(
        (
            &entry.account[..],
            &entry.app[..],
            &entry.was,
            &entry.now,
            entry.answer
        ),
        ("bob", APP, &fingerprint(&one), &fingerprint(&two), true)
    );
    // ONLY THE PANEL lists, adopts and dismisses.
    for from in [APP, "notes/view", "chat"] {
        assert!(host
            .call::<_, ChangedKeys>(from, "changed_keys", ())
            .is_err());
        for method in ["adopt_key", "dismiss_key"] {
            assert!(
                host.call::<_, bool>(
                    from,
                    method,
                    ("bob".to_string(), APP.to_string(), entry.now.clone())
                )
                .is_err(),
                "{from} {method}"
            );
        }
    }
    // DISMISS, of another key than the one shown: nothing.
    assert_eq!(
        host.call::<_, bool>(
            PANEL,
            "dismiss_key",
            ("bob".to_string(), APP.to_string(), fingerprint(&three))
        ),
        Ok(false)
    );
    assert_eq!(host.changed_keys().keys.len(), 1);
    // DISMISS: not adopted, no longer listed; the key in use is in use again.
    assert_eq!(
        host.call::<_, bool>(
            PANEL,
            "dismiss_key",
            ("bob".to_string(), APP.to_string(), entry.now.clone())
        ),
        Ok(true)
    );
    assert!(host.changed_keys().keys.is_empty());
    let said = host.key_of(APP, "bob", APP);
    assert_eq!((said.state, &said.key[..]), (key_state::KEY, &one[..]));
    assert_eq!(
        (
            host.store.len("DifferingAnswerByNumber"),
            host.store.len("DismissedAnswerByNumber"),
            host.store.len("ChangedKeyByNumber")
        ),
        (0, 1, 0)
    );
    // THE SAME BYTES AGAIN: not taken to the vault. THE SAME KEY IN OTHER BYTES: opened, and NOT LISTED AGAIN.
    let opened = host.opened.len();
    host.came("bob", &answer_to(&ask, 2));
    assert_eq!(host.opened.len(), opened);
    host.came("bob", &answer_to(&ask, 3));
    assert_eq!(host.opened.len(), opened + 1);
    assert!(host.changed_keys().keys.is_empty());
    assert_eq!(host.key_of(APP, "bob", APP).state, key_state::KEY);
    // (A second Dismiss finds nothing to dismiss.)
    assert_eq!(
        host.call::<_, bool>(
            PANEL,
            "dismiss_key",
            ("bob".to_string(), APP.to_string(), entry.now.clone())
        ),
        Ok(false)
    );
    // YET ANOTHER KEY: listed. ADOPTED: it is the key in use.
    host.opens_as = Some((key_kind::PLAIN, three.clone()));
    host.came("bob", &answer_to(&ask, 4));
    let listed = host.changed_keys();
    assert_eq!(
        (
            listed.keys.len(),
            &listed.keys[0].now,
            listed.keys[0].answer
        ),
        (1, &fingerprint(&three), true)
    );
    assert_eq!(
        host.call::<_, bool>(
            PANEL,
            "adopt_key",
            ("bob".to_string(), APP.to_string(), fingerprint(&three))
        ),
        Ok(true)
    );
    assert!(host.changed_keys().keys.is_empty());
    let said = host.key_of(APP, "bob", APP);
    assert_eq!(
        (said.state, said.kind, &said.key[..]),
        (key_state::KEY, key_kind::PLAIN, &three[..])
    );
    // The one dismissed before, said again: it differs from the key in use, and stays unlisted.
    host.opens_as = Some((key_kind::PLAIN, two));
    host.came("bob", &answer_to(&ask, 5));
    assert!(host.changed_keys().keys.is_empty());
    // A KEY OF THE CHAIN'S THAT CHANGED CANNOT BE DISMISSED: bob's published key is another.
    host.chain.insert("bob".into(), published(1));
    assert_eq!(host.key_of(APP, "bob", APP).state, key_state::CHANGED);
    let listed = host.changed_keys();
    assert_eq!(
        (
            listed.keys.len(),
            &listed.keys[0].app[..],
            listed.keys[0].answer
        ),
        (1, "", false)
    );
    assert_eq!(
        host.call::<_, bool>(
            PANEL,
            "dismiss_key",
            ("bob".to_string(), String::new(), listed.keys[0].now.clone())
        ),
        Ok(false)
    );
    assert_eq!(host.changed_keys().keys.len(), 1);
}

#[test]
fn asks_and_answers_count_against_what_one_app_makes_the_device_remember() {
    let mut host = Host::start();
    let first = published(0);
    host.anybody = Some(first.clone());
    host.opens_as = Some((key_kind::PLAIN, plain(&first, "one")));
    // Each account the app asks about: its published key and an ask, two of the app's count.
    let accounts = (MAX_REMEMBERED_BY_APP / 2 - 1) as usize;
    for n in 0..accounts {
        let said = host.key_of(APP, &format!("u{n}"), APP);
        assert!(said.ask.is_some() && !said.unremembered, "{n}");
    }
    assert_eq!(
        (host.asks.len(), host.store.len("AskByNumber")),
        (accounts, accounts)
    );
    // The last two: bob's key and the ask for him.
    let ask = host.key_of(APP, "bob", APP).ask.expect("the last ask");
    // PAST IT: the child from the chain, said as not remembered, AND NO ASK IS MADE (the vault is not asked).
    let said = host.key_of(APP, "carol", APP);
    assert_eq!(
        (said.state, said.kind, said.unremembered, said.ask),
        (key_state::KEY, key_kind::FIRST_CONTACT, true, None)
    );
    assert_eq!(
        (host.asks.len(), host.store.len("AskByNumber")),
        (accounts + 1, accounts + 1)
    );
    // An ask that was made stays the one that rides.
    assert_eq!(host.key_of(APP, "bob", APP).ask, Some(ask.clone()));
    // AN ANSWER THAT OPENS IS NOT REMEMBERED past the count: the sender stays on the child.
    host.came("bob", &answer_to(&ask, 1));
    assert_eq!(
        (host.opened.len(), host.store.len("AnswerByNumber")),
        (1, 0)
    );
    assert_eq!(host.key_of(APP, "bob", APP).kind, key_kind::FIRST_CONTACT);
    // ANOTHER APP has its own count: the same account asked about by its plugin is remembered for it.
    let said = host.key_of("chat", "dave", "chat");
    assert!(said.ask.is_some() && !said.unremembered);
    // The panel names the app that is full.
    assert_eq!(host.changed_keys().full, [APP.to_string()]);
}

#[test]
fn an_ask_made_anew_for_another_published_key_is_not_held_to_the_apps_bound_and_not_counted() {
    let mut host = Host::start();
    let (first, second) = (published(0), published(1));
    host.anybody = Some(first);
    // THE APP IS AT ITS BOUND: each account it asked about is its published key and an ask, two of the app's count,
    // and bob's are the last two.
    for n in 0..MAX_REMEMBERED_BY_APP / 2 - 1 {
        host.key_of(APP, &format!("u{n}"), APP);
    }
    host.key_of(APP, "bob", APP);
    // BOB'S PUBLISHED KEY IS ANOTHER, AND THE PERSON ADOPTS IT (the app has them asked; they say "Use the new key").
    host.chain.insert("bob".into(), second.clone());
    host.says = 1;
    let _ = host.review_key(APP, "bob", APP);
    // (How often the vault was asked for an ask so far, and the counts as they are now.)
    let asks = |host: &Host| {
        (
            host.asks.len(),
            host.store.tables.get("AskedByNumber").cloned(),
        )
    };
    let (asked, counts) = asks(&host);
    // THE APP ASKS what to seal to for bob, twice.
    let said = host.key_of(APP, "bob", APP);
    let again = host.key_of(APP, "bob", APP);
    // THE FIRST-CONTACT CHILD OF THE NEW KEY, WITH AN ASK THE VAULT MADE FOR THAT KEY (this vault ends an ask with a
    // child of the published key it read): an ask made anew is not held to the bound. IT IS THE ONE KEPT FROM THEN
    // ON (it rides the second answer, and the vault was asked once for the two), AND THE APP'S COUNT IS AS IT WAS.
    assert_eq!(
        (
            said.state,
            said.kind,
            said.key,
            said.ask.as_ref().map(|ask| ask[16..].to_vec()),
            again.ask == said.ask,
            asks(&host)
        ),
        (
            key_state::KEY,
            key_kind::FIRST_CONTACT,
            plain(&second, APP),
            Some(plain(&second, "eph")),
            true,
            (asked + 1, counts)
        )
    );
}
