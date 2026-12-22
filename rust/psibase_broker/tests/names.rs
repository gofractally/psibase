//! The host's two calls that name accounts (`host::account_names`,
//! `host::account_of`), carried: the plugins of two apps, each the real
//! runtime on a thread of its own, the broker between them and the host,
//! and the host played by the rule every host answers by
//! (`names::testing::Played`). What a host keeps of the names it learned
//! it keeps apart for each app, and the app is the one the BROKER says
//! asked: nothing a plugin writes in its message.

use psibase_broker::{Broker, ModuleIo};
use psibase_client_plugin as pcp;
use psibase_client_plugin::envelope::{Envelope, ERROR, OK};
use psibase_client_plugin::names::testing::Played;
use std::sync::mpsc::{channel, Receiver, Sender};

struct Threaded {
    to: Sender<Envelope>,
    from: Receiver<Vec<Envelope>>,
}

impl ModuleIo for Threaded {
    fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
        self.to
            .send(envelope.clone())
            .map_err(|_| anyhow::anyhow!("the module stopped"))?;
        self.from
            .recv()
            .map_err(|_| anyhow::anyhow!("the module stopped"))
    }
    fn contract(&self) -> u32 {
        namer::__CONTRACT
    }
}

/// Starts the plugin: a runtime of its own, as a wasm instance has.
fn plugin() -> Box<dyn ModuleIo> {
    let (to, incoming) = channel::<Envelope>();
    let (outgoing, from) = channel();
    std::thread::spawn(move || {
        for envelope in incoming {
            pcp::rt::deliver(envelope, namer::__dispatcher);
            if outgoing.send(pcp::rt::testing::sent()).is_err() {
                return;
            }
        }
    });
    Box::new(Threaded { to, from })
}

/// A plugin that asks the host what accounts are called.
mod namer {
    use super::pcp::{self, host, interface, AccountNumber, Result};

    interface! {
        pub trait Api = "namer" {
            /// What `numbers` are called, in the order asked.
            fn names(numbers: Vec<u64>) -> Vec<String>;
            /// The account spelled `spelling`, if there is one.
            fn number(spelling: String) -> Option<u64>;
            /// Whether `spelling` is the signed-in user's account.
            fn mine(spelling: String) -> bool;
        }
    }

    struct Namer;

    impl ApiHandler for Namer {
        async fn names(&self, numbers: Vec<u64>) -> Result<Vec<String>> {
            host::account_names(numbers.into_iter().map(AccountNumber::new).collect()).await
        }
        async fn number(&self, spelling: String) -> Result<Option<u64>> {
            Ok(host::account_of(&spelling)
                .await?
                .map(|number| number.value))
        }
        async fn mine(&self, spelling: String) -> Result<bool> {
            Ok(host::account_of(&spelling).await? == Some(pcp::rt::user_number()))
        }
    }

    pcp::export! {
        contract: 2,
        interfaces: [api::Tag],
        tables: [],
        dispatch: |m: pcp::Incoming| async move { api_dispatch(&Namer, &m.method, &m.body).await },
    }
}

/// The page of `app` asks its plugin `method`; the host's calls that come
/// up are answered by `host` FOR THE APP THE BROKER NAMES. The plugin's
/// answer, or its failure.
fn ask<T: psio::pssz::PsszPack<psio::pssz::Pssz>>(
    broker: &mut Broker,
    host: &mut Played,
    app: &str,
    method: &str,
    args: &T,
) -> Result<Vec<u8>, String> {
    let asked = broker.request_as(&format!("{app}/view"), app, method, psio::to_pssz(args));
    loop {
        let calls = broker.pump();
        if calls.is_empty() {
            break;
        }
        for call in calls {
            assert!(
                !call.notification,
                "{}: a call that is answered",
                call.method
            );
            match host
                .host_call(&call.app, &call.method, &call.body)
                .unwrap_or_else(|| panic!("the host is asked only for names here: {}", call.method))
            {
                Ok(body) => broker.host_reply(call.id, OK, body),
                Err(why) => broker.host_fail(call.id, &why),
            }
        }
    }
    let said = broker.take_outside();
    let answer = said
        .iter()
        .find(|message| message.in_reply_to == Some(asked))
        .expect("the plugin answered");
    match answer.method.as_str() {
        OK => Ok(answer.body.clone()),
        ERROR => Err(psio::from_pssz::<String>(&answer.body).unwrap()),
        other => panic!("{other}"),
    }
}

fn names(broker: &mut Broker, host: &mut Played, app: &str, numbers: &[u64]) -> Vec<String> {
    let answer = ask(broker, host, app, "names", &(numbers.to_vec(),)).expect("named");
    psio::from_pssz(&answer).unwrap()
}

#[test]
fn both_calls_reach_the_host_as_the_asking_app_and_their_answers_the_plugin_that_asked() {
    // The user's own name is one whose number cannot be read back.
    let mut broker = Broker::new("a-very-long-account-name", "c0ffee");
    assert!(broker.add_plugin("tokens", plugin()));
    assert!(broker.add_plugin("favor", plugin()));
    assert!(broker.pump().is_empty());
    let mut host = Played::new();
    let long = host.register("a-very-long-account-name").value;
    let alice = host.register("alice").value;
    let unknown = pcp::AccountNumber::of_account("another-long-name-12345").unwrap();
    assert!(unknown.is_hashed());
    let asked_as = |app: &str, numbers: &[u64]| vec![(app.to_string(), numbers.to_vec())];

    // One app's plugin: the order asked, and what has no row by its number's text.
    assert_eq!(
        names(
            &mut broker,
            &mut host,
            "tokens",
            &[long | 2, alice, unknown.value]
        ),
        [
            "a-very-long-account-name+2",
            "alice",
            unknown.text().as_str()
        ]
    );
    assert_eq!(host.requests, asked_as("tokens", &[long, unknown.value]));

    // Another app's plugin asks the same number: the host hears ANOTHER app, and asks the node for it.
    host.requests.clear();
    assert_eq!(
        names(&mut broker, &mut host, "favor", &[long]),
        ["a-very-long-account-name"]
    );
    assert_eq!(host.requests, asked_as("favor", &[long]));

    // The first app again: what the host learned for it is still its own.
    host.requests.clear();
    assert_eq!(
        names(&mut broker, &mut host, "tokens", &[long]),
        ["a-very-long-account-name"]
    );
    assert!(host.requests.is_empty());

    // A typed name to its number, and none where no account is spelled so.
    let number = |broker: &mut Broker, host: &mut Played, spelling: &str| {
        let answer =
            ask(broker, host, "favor", "number", &(spelling.to_string(),)).expect("looked up");
        psio::from_pssz::<Option<u64>>(&answer).unwrap()
    };
    assert_eq!(
        number(&mut broker, &mut host, "a-very-long-account-name"),
        Some(long)
    );
    assert_eq!(
        number(&mut broker, &mut host, "another-long-name-12345"),
        None
    );
    assert_eq!(
        host.requests,
        [
            asked_as("favor", &[long]),
            asked_as("favor", &[unknown.value])
        ]
        .concat()
    );
    // The plugin knows the user by number: the name it was signed in with.
    for (spelling, mine) in [("a-very-long-account-name", true), ("alice", false)] {
        let answer = ask(
            &mut broker,
            &mut host,
            "tokens",
            "mine",
            &(spelling.to_string(),),
        )
        .unwrap();
        assert_eq!(
            psio::from_pssz::<bool>(&answer).unwrap(),
            mine,
            "{spelling}"
        );
    }

    // More than the host names at once: its refusal is the plugin's call's failure, and the node was asked nothing.
    host.requests.clear();
    let crowd: Vec<u64> = (1..=65u64).map(|i| long + (i << 8)).collect();
    let why =
        pcp::Error::new(ask(&mut broker, &mut host, "tokens", "names", &(crowd,)).unwrap_err());
    assert_eq!(why.kind(), pcp::kind::HOST, "{why}");
    assert!(why.to_string().contains("at most 64"), "{why}");
    assert!(host.requests.is_empty());
    assert_eq!(broker.open_requests(), 0);
}
