//! The preferred provider (`provider`, `save`): an account's is
//! read from the service's `provider(account)` and held as a profile is;
//! the user's own is ONE transaction of the service's `setProvider(origin)`
//! and is then what is held; what is plainly not a node's origin is refused
//! before anything is sent; another app's VIEW is not answered. No node and
//! no broker: a host is played here.

use profiles_client_plugin::__dispatcher as plugin;
use profiles_client_plugin::api::Words;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;

struct Host {
    store: Store,
    /// account -> its provider, as the node has them now.
    providers: Vec<(String, String)>,
    reads: Vec<String>,
    submitted: Vec<Vec<Action>>,
    next: u64,
}

impl Host {
    fn start() -> Host {
        broker::reset();
        let mut host = Host {
            store: Store::default(),
            providers: Vec::new(),
            reads: Vec::new(),
            submitted: Vec::new(),
            next: 10,
        };
        broker::login(plugin, "alice", "profiles", "c0ffee");
        host.serve(None);
        host
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..200 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.to != HOST || envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let body = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.get(&a.table, &a.key))
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes))
                    }
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body.clone()).unwrap();
                        let origin = self
                            .providers
                            .iter()
                            .find(|(account, _)| {
                                query == format!(r#"query {{ provider(account: "{account}") }}"#)
                            })
                            .map(|(_, origin)| origin.clone())
                            .unwrap_or_default();
                        self.reads.push(query);
                        psio::to_pssz(&Stamped {
                            body: format!(r#"{{"data":{{"provider":"{origin}"}}}}"#).into_bytes(),
                            block: Some(Stamp {
                                number: 40,
                                id: "ab".repeat(32),
                            }),
                        })
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(a.actions);
                        psio::to_pssz(&Applied {
                            id: "cd".repeat(32),
                            block: Some(Stamp {
                                number: 41,
                                id: "ef".repeat(32),
                            }),
                        })
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    fn ask(&mut self, from: &str, origin: &str, method: &str, body: Vec<u8>) -> Envelope {
        self.next += 1;
        let request = self.next;
        let envelope = Envelope {
            instance: rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        rt::deliver(envelope, plugin);
        self.serve(Some(request)).expect("an answer")
    }

    fn provider(&mut self, account: &str) -> String {
        let reply = self.ask(
            "profiles/view",
            "profiles",
            "provider",
            psio::to_pssz(&(account.to_string(),)),
        );
        assert_eq!(reply.method, OK, "{}", String::from_utf8_lossy(&reply.body));
        psio::from_pssz(&reply.body).unwrap()
    }

    fn set(&mut self, origin: &str) -> Envelope {
        self.save(None, Some(origin))
    }

    fn save(&mut self, words: Option<(&str, &str)>, origin: Option<&str>) -> Envelope {
        self.ask(
            "profiles/view",
            "profiles",
            "save",
            psio::to_pssz(&(
                words.map(|(display_name, bio)| Words {
                    display_name: display_name.to_string(),
                    bio: bio.to_string(),
                }),
                origin.map(str::to_string),
            )),
        )
    }
}

#[test]
fn an_accounts_provider_is_read_from_the_service_and_held() {
    let mut host = Host::start();
    host.providers
        .push(("bob".to_string(), "https://node.example".to_string()));
    assert_eq!(host.provider("bob"), "https://node.example");
    assert_eq!(
        host.reads,
        vec![r#"query { provider(account: "bob") }"#.to_string()]
    );
    // Held for a minute, as a profile is.
    broker::advance(59_000);
    assert_eq!(host.provider("bob"), "https://node.example");
    assert_eq!(host.reads.len(), 1);
    broker::advance(1_100);
    host.provider("bob");
    assert_eq!(host.reads.len(), 2);
    // An account that names none: empty. A name that is no account: a failure.
    assert_eq!(host.provider("carol"), "");
    assert_eq!(
        host.ask(
            "profiles/view",
            "profiles",
            "provider",
            psio::to_pssz(&("Not An Account".to_string(),))
        )
        .method,
        ERROR
    );
}

#[test]
fn one_save_of_the_words_and_the_provider_is_one_transaction_of_both_actions() {
    // THE FAULT THIS HOLDS: one press of Save going out as two transactions (to an account that acts through others'
    // approval: two questions and two proposals).
    let mut host = Host::start();
    let reply = host.save(Some(("Alice", "Hello")), Some("https://node.example"));
    assert_eq!(reply.method, OK, "{}", String::from_utf8_lossy(&reply.body));
    assert_eq!(host.submitted.len(), 1, "one Save is one transaction");
    let methods: Vec<&str> = host.submitted[0]
        .iter()
        .map(|a| a.method.as_str())
        .collect();
    assert_eq!(methods, ["setProfile", "setProvider"]);
    assert_eq!(
        host.submitted[0][0].data,
        psio::to_pssz(&("Alice".to_string(), "Hello".to_string()))
    );
    assert_eq!(
        host.submitted[0][1].data,
        psio::to_pssz(&("https://node.example".to_string(),))
    );
    // Both are then what is held: the node is not asked.
    let reads = host.reads.len();
    assert_eq!(host.provider("alice"), "https://node.example");
    assert_eq!(host.reads.len(), reads);
    // The words alone: one action. Nothing changed: a failure, and nothing is sent.
    assert_eq!(host.save(Some(("Alice A.", "Hello")), None).method, OK);
    assert_eq!(host.submitted[1].len(), 1);
    assert_eq!(host.submitted[1][0].method, "setProfile");
    assert_eq!(host.save(None, None).method, ERROR);
    // A provider that is not one refuses THE WHOLE save: the words do not go out without it.
    assert_eq!(
        host.save(Some(("Alice B.", "")), Some("not a node")).method,
        ERROR
    );
    assert_eq!(host.submitted.len(), 2);
}

#[test]
fn the_provider_alone_is_one_transaction_of_set_provider_and_is_then_what_is_held() {
    let mut host = Host::start();
    assert_eq!(host.provider("alice"), "");
    let reply = host.set("http://psichat.localhost:8380");
    assert_eq!(reply.method, OK, "{}", String::from_utf8_lossy(&reply.body));
    assert_eq!(
        psio::from_pssz::<String>(&reply.body).unwrap(),
        "cd".repeat(32)
    );
    assert_eq!(host.submitted.len(), 1);
    assert_eq!(host.submitted[0].len(), 1);
    assert_eq!(host.submitted[0][0].method, "setProvider");
    assert_eq!(
        host.submitted[0][0].data,
        psio::to_pssz(&("http://psichat.localhost:8380".to_string(),))
    );
    // Held as of the block it was applied in: the node (which here still says none) is not asked.
    let reads = host.reads.len();
    assert_eq!(host.provider("alice"), "http://psichat.localhost:8380");
    assert_eq!(host.reads.len(), reads);
    // Empty: none is named any more; also one transaction.
    assert_eq!(host.set("").method, OK);
    assert_eq!(host.submitted[1][0].data, psio::to_pssz(&(String::new(),)));
}

#[test]
fn what_is_plainly_not_a_nodes_origin_is_refused_and_nothing_is_sent() {
    let mut host = Host::start();
    let long = format!("https://{}", "a".repeat(128));
    for bad in [
        "node.example",
        "ftp://node.example",
        "https://node.example/",
        "https://node.example/x",
        "https://u@node.example",
        "https://Node.example",
        "https://",
        "https://node.example?x",
        "https://node.example#x",
        long.as_str(),
    ] {
        assert_eq!(host.set(bad).method, ERROR, "{bad}");
    }
    assert!(host.submitted.is_empty());
}

#[test]
fn only_profiles_own_view_sets_it_and_another_apps_view_is_not_answered() {
    let mut host = Host::start();
    assert_eq!(
        host.ask(
            "chat/view",
            "chat",
            "save",
            psio::to_pssz(&(None::<Words>, Some("https://node.example".to_string())))
        )
        .method,
        ERROR
    );
    assert_eq!(
        host.ask(
            "chat/view",
            "chat",
            "provider",
            psio::to_pssz(&("bob".to_string(),))
        )
        .method,
        ERROR
    );
    assert!(host.submitted.is_empty() && host.reads.is_empty());
}
