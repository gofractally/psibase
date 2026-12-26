//! Exercise the published interface through broker envelopes, including
//! conditional persistence and the precise action admitted by the host.
use appstore_client_plugin::{
    __dispatcher as plugin,
    api::{Listing, Publication, ReleaseRequest},
};
use psibase::{files_format::Cid, ServiceWrapper};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::{api::args, Action, Allowed};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;

type Reply = Result<Vec<u8>, String>;
const APP: &str = "pside";
const VIEW: &str = "appstore/view";
const NAME: &str = "release-v1";
const TX: u64 = 7;
const CHAIN: &str = "c0ffee";

fn cid() -> String {
    Cid::node([1; 32]).to_string()
}

fn request(name: &str, expected: String) -> Vec<u8> {
    psio::to_pssz(&(TX, name.to_string(), expected))
}

#[derive(Default)]
struct Host {
    store: Store,
    next: u64,
    presented: Vec<String>,
    added: Vec<Action>,
    batches: usize,
    fail_tx: bool,
    lose_write: bool,
}

impl Host {
    fn new() -> Self {
        let mut host = Self::default();
        host.login("alice", CHAIN);
        host
    }

    fn login(&mut self, user: &str, chain: &str) {
        broker::reset();
        broker::login(plugin, user, "appstore", chain);
        broker::sent();
    }

    fn call(&mut self, origin: &str, sender: &str, method: &str, body: Vec<u8>) -> Reply {
        self.next += 1;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request: self.next,
                from: sender.into(),
                origin: Some(origin.into()),
                method: method.into(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        for _ in 0..32 {
            for e in broker::sent() {
                if e.in_reply_to == Some(self.next) {
                    return if e.method == OK {
                        Ok(e.body)
                    } else {
                        Err(psio::from_pssz::<String>(&e.body).unwrap())
                    };
                }
                assert_eq!(e.to, HOST);
                let mut status = OK;
                let reply = match e.method.as_str() {
                    "card_changed" if e.request == 0 => continue,
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&e.body).unwrap();
                        psio::to_pssz(&self.store.get(&a.table, &a.key))
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&e.body).unwrap();
                        assert!(a.writes.iter().all(|w| w.check));
                        psio::to_pssz(&(!self.lose_write && self.store.apply(&a.writes)))
                    }
                    "present" => {
                        let a: args::present = psio::from_pssz(&e.body).unwrap();
                        assert_eq!(a.route, "request");
                        assert_eq!(a.request.len(), 32);
                        assert!(a.request.bytes().all(|b| b.is_ascii_hexdigit()));
                        self.presented.push(a.request);
                        vec![]
                    }
                    "dismiss" => {
                        let a: args::dismiss = psio::from_pssz(&e.body).unwrap();
                        assert_eq!(Some(&a.request), self.presented.last());
                        vec![]
                    }
                    "dismiss_to" => {
                        let a: args::dismiss_to = psio::from_pssz(&e.body).unwrap();
                        assert_eq!(Some(&a.request), self.presented.last());
                        assert_eq!(a.asker, APP);
                        assert_eq!(a.back, "/");
                        vec![]
                    }
                    "tx_add_allowed" => {
                        let a: args::tx_add_allowed = psio::from_pssz(&e.body).unwrap();
                        assert_eq!(a.handle, TX);
                        assert_eq!(a.how, Allowed::Once as u8);
                        self.batches += 1;
                        assert!((1..=2).contains(&a.actions.len()));
                        if a.actions.len() == 2 {
                            assert_eq!(
                                (a.actions[0].method.as_str(), a.actions[1].method.as_str()),
                                ("release", "list")
                            );
                        }
                        if self.fail_tx {
                            status = ERROR;
                            psio::to_pssz(&"refused: bad transaction".to_string())
                        } else {
                            self.added.extend(a.actions);
                            vec![]
                        }
                    }
                    other => panic!("unexpected host method {other}"),
                };
                broker::reply(plugin, e.request, status, reply);
            }
        }
        panic!("App Store never replied")
    }

    fn ask(&mut self) -> Reply {
        self.call(APP, APP, "request_release", request(NAME, cid()))
    }

    fn prompt(&mut self) -> String {
        let error = self.ask().unwrap_err();
        let id = self.presented.last().unwrap().clone();
        assert!(
            error.starts_with(&format!("needs-user: appstore {id}: ")),
            "{error}"
        );
        id
    }

    fn view(&mut self, id: &str) -> Reply {
        self.call(
            "appstore",
            VIEW,
            "release_request",
            psio::to_pssz(&(id.to_string(),)),
        )
    }

    fn decide(&mut self, id: &str, allow: bool) -> Reply {
        self.call(
            "appstore",
            VIEW,
            "answer_release",
            psio::to_pssz(&(id.to_string(), allow)),
        )
    }
}

#[test]
fn decision_admits_one_exact_action_on_retry() {
    let mut h = Host::new();
    let id = h.prompt();
    assert_eq!(id, h.prompt());
    assert_eq!(h.presented.len(), 2);
    let row: ReleaseRequest = psio::from_pssz(&h.view(&id).unwrap()).unwrap();
    assert_eq!(row.id, id);
    assert_eq!(row.account, "alice");
    assert_eq!(row.app, APP);
    assert_eq!(row.folder, "/apps/pside/release-v1");
    assert_eq!(row.expected, cid());
    h.decide(&id, true).unwrap();
    assert!(h.decide(&id, false).is_err());
    assert!(h.view(&id).is_err());
    assert!(h.added.is_empty());
    h.ask().unwrap();
    let expected = appstore::Wrapper::pack().release(row.folder, cid());
    assert_eq!(h.added.len(), 1);
    assert_eq!(h.added[0].method, "release");
    assert_eq!(h.added[0].data, expected.rawData);
    assert_ne!(h.prompt(), id);
    assert_eq!(h.added.len(), 1);
}

#[test]
fn only_a_signed_in_direct_app_can_ask_and_only_the_store_view_can_decide() {
    let mut h = Host::new();
    for (origin, sender) in [
        (APP, "pside/view"),
        ("other", APP),
        ("appstore", "appstore"),
    ] {
        assert!(h
            .call(origin, sender, "request_release", request(NAME, cid()))
            .is_err());
    }
    for name in ["", ".hidden", "../release", "one/two", "/site"] {
        assert!(h
            .call(APP, APP, "request_release", request(name, cid()))
            .is_err());
    }
    for expected in [
        "".to_string(),
        Cid::raw([1; 32]).to_string(),
        cid().to_uppercase(),
    ] {
        assert!(h
            .call(APP, APP, "request_release", request(NAME, expected))
            .is_err());
    }
    h.login("", CHAIN);
    assert!(h.ask().is_err());
    assert!(h.presented.is_empty());
    h.login("alice", CHAIN);
    let id = h.prompt();
    for (origin, sender) in [(APP, APP), (APP, VIEW), ("appstore", APP)] {
        assert!(h
            .call(
                origin,
                sender,
                "release_request",
                psio::to_pssz(&(id.clone(),))
            )
            .is_err());
        assert!(h
            .call(
                origin,
                sender,
                "answer_release",
                psio::to_pssz(&(id.clone(), true))
            )
            .is_err());
    }
    h.decide(&id, false).unwrap();
    assert!(h.ask().unwrap_err().starts_with("declined:"));
    assert_ne!(h.prompt(), id);
    assert!(h.added.is_empty());
}

#[test]
fn change_of_caller_leaf_or_content_replaces_the_approval() {
    for (app, name, content) in [
        ("other", NAME, cid()),
        (APP, "other", cid()),
        (APP, NAME, Cid::node([2; 32]).to_string()),
    ] {
        let mut h = Host::new();
        let id = h.prompt();
        h.decide(&id, true).unwrap();
        assert!(h
            .call(app, app, "request_release", request(name, content))
            .unwrap_err()
            .starts_with("needs-user:"));
        let second = h.presented.last().unwrap().clone();
        assert_ne!(id, second);
        assert_ne!(h.prompt(), id);
        assert!(h.decide(&second, true).is_err());
        assert!(h.added.is_empty());
    }
}

#[test]
fn session_and_expiration_are_checked_at_decision_and_retry() {
    for (user, chain, now) in [
        ("bob", CHAIN, 1000),
        ("alice", "deed", 1000),
        ("alice", CHAIN, 999),
        ("alice", CHAIN, 301000),
    ] {
        for approved in [false, true] {
            let mut h = Host::new();
            let id = h.prompt();
            if approved {
                h.decide(&id, true).unwrap();
            }
            h.login(user, chain);
            broker::set_now(now);
            assert!(h.view(&id).is_err());
            assert!(h.decide(&id, true).is_err());
            assert_ne!(h.prompt(), id);
            assert!(h.added.is_empty());
        }
    }
}

#[test]
fn lost_writes_admit_nothing_and_a_failed_add_consumes_approval() {
    let mut h = Host::new();
    let id = h.prompt();
    h.lose_write = true;
    assert!(h.decide(&id, true).is_err());
    h.lose_write = false;
    h.decide(&id, true).unwrap();
    h.lose_write = true;
    assert!(h.ask().is_err());
    h.lose_write = false;
    h.fail_tx = true;
    assert!(h.ask().unwrap_err().contains("bad transaction"));
    h.fail_tx = false;
    assert_ne!(h.prompt(), id);
    assert!(h.added.is_empty());
}

fn card() -> Listing {
    Listing {
        title: "Dinner Planner".into(),
        summary: "Count seats".into(),
        category: "tools".into(),
    }
}

impl Host {
    fn ask_listing(&mut self, card: Listing) -> Reply {
        self.call(
            APP,
            APP,
            "request_listing",
            psio::to_pssz(&(TX, NAME.to_string(), cid(), card)),
        )
    }

    fn approve_listing(&mut self, id: &str, allow: bool) -> Reply {
        self.call(
            "appstore",
            VIEW,
            "answer_listing",
            psio::to_pssz(&(id.to_string(), allow)),
        )
    }
}

#[test]
fn approved_card_and_release_are_added_in_one_broker_call() {
    let mut h = Host::new();
    assert!(h
        .ask_listing(card())
        .unwrap_err()
        .starts_with("needs-user:"));
    let id = h.presented.last().unwrap().clone();
    assert!(h.view(&id).is_err());
    assert!(h.decide(&id, true).is_err());
    let row: Publication = psio::from_pssz(
        &h.call(
            "appstore",
            VIEW,
            "publication_request",
            psio::to_pssz(&(id.clone(),)),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(row.release.account, "alice");
    assert_eq!(row.release.expected, cid());
    assert_eq!(row.listing, Some(card()));
    h.approve_listing(&id, true).unwrap();
    h.ask_listing(card()).unwrap();
    assert_eq!(h.added.len(), 2);
    assert_eq!(h.batches, 1);
    let action = appstore::Wrapper::pack();
    assert_eq!(
        h.added[0].data,
        action.release(row.release.folder, cid()).rawData
    );
    assert_eq!(
        h.added[1].data,
        action
            .list(
                "/site".into(),
                card().title,
                card().summary,
                card().category
            )
            .rawData
    );
    assert!(h
        .ask_listing(card())
        .unwrap_err()
        .starts_with("needs-user:"));
    assert_eq!(h.added.len(), 2);
}

#[test]
fn changed_card_or_scope_needs_a_fresh_approval() {
    for change in [
        Some(Listing {
            title: "Other".into(),
            ..card()
        }),
        Some(Listing {
            summary: "Other".into(),
            ..card()
        }),
        Some(Listing {
            category: "social".into(),
            ..card()
        }),
        None,
    ] {
        let mut h = Host::new();
        h.ask_listing(card()).unwrap_err();
        let id = h.presented.last().unwrap().clone();
        h.approve_listing(&id, true).unwrap();
        let answer = match change {
            Some(next) => h.ask_listing(next),
            None => h.ask(),
        };
        assert!(answer.unwrap_err().starts_with("needs-user:"));
        assert_ne!(h.presented.last().unwrap(), &id);
        assert!(h.added.is_empty());
    }
    let mut h = Host::new();
    let id = h.prompt();
    assert!(h.approve_listing(&id, true).is_err());
    h.decide(&id, true).unwrap();
    assert!(h
        .ask_listing(card())
        .unwrap_err()
        .starts_with("needs-user:"));
    let newer = h.presented.last().unwrap().clone();
    h.approve_listing(&newer, false).unwrap();
    assert!(h.ask_listing(card()).unwrap_err().starts_with("declined:"));
    assert!(h.added.is_empty());
}

#[test]
fn invalid_listing_is_never_presented() {
    let mut h = Host::new();
    for bad in [
        Listing {
            title: String::new(),
            ..card()
        },
        Listing {
            summary: "🦀".repeat(26),
            ..card()
        },
        Listing {
            category: "invalid".into(),
            ..card()
        },
    ] {
        assert!(h.ask_listing(bad).is_err());
    }
    assert!(h.presented.is_empty() && h.added.is_empty());
}

#[test]
fn install_requires_its_own_one_time_signature_for_the_exact_modules() {
    use appstore_client_plugin::api::{Installation, Modules};
    use psibase::{AccountNumber, ToServiceSchema};
    let mut h = Host::new();
    let module = |user: &str| {
        let mut schema = psibase::services::common_api::Wrapper::actions_schema();
        schema.service = AccountNumber::from_exact(user).unwrap();
        serde_json::to_string(&schema).unwrap()
    };
    let request = |hash: u8| psio::to_pssz(&(TX, NAME.to_string(), cid(), None::<Listing>, Modules {
        hashes: vec![[1; 32], [hash; 32]],
        schemas: vec![module("alice"), module("alice+1")],
    }));
    let err = h.call(APP, APP, "request_install", request(2)).unwrap_err(); assert!(err.starts_with("needs-user:"),"{err}");
    let old = h.presented.last().unwrap().clone();
    assert!(h.decide(&old, true).is_err());
    assert!(h.call("appstore", VIEW, "answer_listing", psio::to_pssz(&(old.clone(), true))).is_err());
    let info: Installation = psio::from_pssz(&h.call("appstore", VIEW, "installation_request", psio::to_pssz(&(old.clone(),))).unwrap()).unwrap();
    assert_eq!(info.hashes, ["01".repeat(32), "02".repeat(32)]);
    h.call("appstore", VIEW, "answer_install", psio::to_pssz(&(old.clone(), true))).unwrap();
    // Even with the same CID, changing a module starts a new decision.
    assert!(h.call(APP, APP, "request_install", request(3)).unwrap_err().starts_with("needs-user:"));
    assert!(h.added.is_empty());
    let id = h.presented.last().unwrap().clone();
    assert_ne!(old, id);
    h.call("appstore", VIEW, "answer_install", psio::to_pssz(&(id, true))).unwrap();
    h.call(APP, APP, "request_install", request(3)).unwrap();
    assert_eq!(h.added.len(), 1);
    assert_eq!(h.added[0].method, "installBundle");
    let data: Vec<Vec<u8>> = psio::from_pssz(&h.added[0].data).unwrap();
    assert_eq!(data.len(), 10);
    assert_eq!(psibase::MethodNumber::from_name("setSchema").value, 7909976915048398848);
    assert!(h.call(APP, APP, "request_install", request(3)).unwrap_err().starts_with("needs-user:"));
    assert_eq!(h.added.len(), 1);
}
