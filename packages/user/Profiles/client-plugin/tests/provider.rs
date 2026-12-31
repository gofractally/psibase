//! The preferred provider (`provider`, `save`): an account's is
//! read from the service's `provider(account)` and held as a profile is;
//! the user's own is ONE transaction of the service's `setProvider(origin)`
//! and is then what is held; what is plainly not a node's origin is refused
//! before anything is sent; another app's VIEW is not answered. No node and
//! no broker: a host is played here.

mod common;

use common::Host;
use profiles_client_plugin::api::Words;
use psibase_client_plugin::envelope::{Envelope, ERROR, OK};
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::{method, MethodNumber};

trait Providers {
    fn provider(&mut self, account: &str) -> String;
    fn set(&mut self, origin: &str) -> Envelope;
    fn save(&mut self, words: Option<(&str, &str)>, origin: Option<&str>) -> Envelope;
}

impl Providers for Host {
    fn provider(&mut self, account: &str) -> String {
        psio::from_pssz(
            &self
                .view("provider", psio::to_pssz(&(account.to_string(),)))
                .unwrap(),
        )
        .unwrap()
    }

    fn set(&mut self, origin: &str) -> Envelope {
        self.save(None, Some(origin))
    }

    fn save(&mut self, words: Option<(&str, &str)>, origin: Option<&str>) -> Envelope {
        self.ask(
            "profiles",
            common::VIEW,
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
fn an_accounts_provider_is_read_from_the_service() {
    let mut host = Host::start();
    host.node
        .providers
        .insert("bob".to_string(), "https://node.example".to_string());
    assert_eq!(host.provider("bob"), "https://node.example");
    assert_eq!(
        host.reads,
        vec![r#"query { v0: provider(account: "bob") }"#.to_string()]
    );
    // Nothing is followed (no live query is open): time reads nothing,
    // and the next call reads the node again.
    broker::advance(3_600_000);
    host.serve();
    assert_eq!((host.reads.len(), host.pauses), (1, 0));
    host.node
        .providers
        .insert("bob".to_string(), "https://other.example".to_string());
    assert_eq!(host.provider("bob"), "https://other.example");
    assert_eq!(host.reads.len(), 2);
    // An account that names none: empty. A name that is no account: a failure.
    assert_eq!(host.provider("carol"), "");
    assert_eq!(
        host.ask(
            "profiles",
            "profiles/view",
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
    host.follow_me();
    let reply = host.save(Some(("Alice", "Hello")), Some("https://node.example"));
    assert_eq!(reply.method, OK, "{}", String::from_utf8_lossy(&reply.body));
    assert_eq!(host.submitted.len(), 1, "one Save is one transaction");
    let methods: Vec<MethodNumber> = host.submitted[0].iter().map(|a| a.method).collect();
    assert_eq!(methods, [method!("setProfile"), method!("setProvider")]);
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
    assert_eq!(host.submitted[1][0].method, method!("setProfile"));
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
    host.follow_me();
    assert_eq!(host.provider("alice"), "");
    let reply = host.set("http://psichat.localhost:8380");
    assert_eq!(reply.method, OK, "{}", String::from_utf8_lossy(&reply.body));
    assert_eq!(
        psio::from_pssz::<String>(&reply.body).unwrap(),
        "cd".repeat(32)
    );
    assert_eq!(host.submitted.len(), 1);
    assert_eq!(host.submitted[0].len(), 1);
    assert_eq!(host.submitted[0][0].method, method!("setProvider"));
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
            "chat",
            "chat/view",
            "save",
            psio::to_pssz(&(None::<Words>, Some("https://node.example".to_string())))
        )
        .method,
        ERROR
    );
    assert_eq!(
        host.ask(
            "chat",
            "chat/view",
            "provider",
            psio::to_pssz(&("bob".to_string(),))
        )
        .method,
        ERROR
    );
    assert!(host.submitted.is_empty() && host.reads.is_empty());
}
