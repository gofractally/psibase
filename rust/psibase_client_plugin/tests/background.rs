//! Sending in the background, as a plugin asks for it (`host::background`,
//! `host::background_ask`, `host::wake_at`): what goes to the host, and how
//! long the plugin waits. The host's side of the rule is the host's
//! (packages/user/Supervisor/BACKGROUND-SEND.md).

use pcp::envelope::{Envelope, ERROR, HOST, OK};
use pcp::rt::testing as host;
use pcp::{host as broker, interface, Result};
use psibase_client_plugin as pcp;

interface! {
    pub trait Api = "ex" {
        /// Whether the switch is on; "no host for it" where the host has no such call.
        fn may() -> String;
        fn ask(reason: String) -> bool;
        fn wake(at: u64) -> String;
    }
}

struct Plugin;

impl ApiHandler for Plugin {
    async fn may(&self) -> Result<String> {
        match broker::background().await {
            Ok(on) => Ok(on.to_string()),
            Err(e) if e.is_unknown_method() => Ok("no host for it".to_string()),
            Err(e) => Err(e),
        }
    }
    async fn ask(&self, reason: String) -> Result<bool> {
        broker::background_ask(reason).await
    }
    async fn wake(&self, at: u64) -> Result<String> {
        broker::wake_at(at).await?;
        Ok("woken".to_string())
    }
}

pcp::export! {
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Plugin, &m.method, &m.body).await },
}

fn start() {
    host::reset();
    host::login(__dispatcher, "alice", "ex", "c0ffee");
    assert!(host::sent().is_empty());
}

fn one(sent: Vec<Envelope>) -> Envelope {
    assert_eq!(sent.len(), 1, "{sent:?}");
    sent.into_iter().next().unwrap()
}

/// What the plugin said back to its asker: text, or the error's words.
fn text(reply: &Envelope) -> std::result::Result<String, String> {
    let said = psio::from_pssz::<String>(&reply.body).unwrap();
    if reply.method == OK {
        Ok(said)
    } else {
        Err(said)
    }
}
/// The same for what is true or false.
fn flag(reply: &Envelope) -> std::result::Result<bool, String> {
    match reply.method.as_str() {
        OK => Ok(psio::from_pssz::<bool>(&reply.body).unwrap()),
        _ => Err(psio::from_pssz::<String>(&reply.body).unwrap()),
    }
}

#[test]
fn background_asks_the_host_by_that_name_with_no_argument_and_gives_its_answer() {
    for on in [true, false] {
        start();
        host::request(__dispatcher, "ex/view", 10, "may", psio::to_pssz(&()));
        let call = one(host::sent());
        assert_eq!(
            (call.to.as_str(), call.method.as_str()),
            (HOST, "background")
        );
        let _: broker::api::args::background = psio::from_pssz(&call.body).unwrap();
        assert_eq!(call.body, psio::to_pssz(&()));
        host::reply(__dispatcher, call.request, OK, psio::to_pssz(&on));
        assert_eq!(text(&one(host::sent())), Ok(on.to_string()));
    }
}

#[test]
fn a_host_without_it_says_no_such_method_and_the_plugin_can_tell() {
    start();
    host::request(__dispatcher, "ex/view", 10, "may", psio::to_pssz(&()));
    let call = one(host::sent());
    host::reply(
        __dispatcher,
        call.request,
        ERROR,
        psio::to_pssz(&"no such method: background".to_string()),
    );
    assert_eq!(text(&one(host::sent())), Ok("no host for it".to_string()));
    // Any other failure is that failure.
    host::request(__dispatcher, "ex/view", 11, "may", psio::to_pssz(&()));
    let call = one(host::sent());
    host::reply(
        __dispatcher,
        call.request,
        ERROR,
        psio::to_pssz(&"host: the switch could not be read".to_string()),
    );
    assert_eq!(
        text(&one(host::sent())),
        Err("host: the switch could not be read".to_string())
    );
}

#[test]
fn background_has_a_request_s_time_and_no_more() {
    start();
    host::request(__dispatcher, "ex/view", 10, "may", psio::to_pssz(&()));
    one(host::sent());
    host::advance(pcp::rt::DEFAULT_TIMEOUT_MS - 1);
    host::tick();
    assert!(host::sent().is_empty());
    host::advance(1);
    host::tick();
    assert_eq!(text(&one(host::sent())), Err("timed out".to_string()));
}

#[test]
fn background_ask_sends_the_reason_and_waits_for_the_person_without_a_limit() {
    for allowed in [true, false] {
        start();
        let reason = "Cancel your orders when they expire".to_string();
        host::request(
            __dispatcher,
            "ex/view",
            10,
            "ask",
            psio::to_pssz(&(reason.clone(),)),
        );
        let call = one(host::sent());
        assert_eq!(
            (call.to.as_str(), call.method.as_str()),
            (HOST, "background_ask")
        );
        // Inside the request it serves: the host finds the page that asked by it.
        assert_eq!(call.on_behalf_of, Some(10));
        let sent: broker::api::args::background_ask = psio::from_pssz(&call.body).unwrap();
        assert_eq!(sent.reason, reason);
        // A person takes as long as they take.
        host::advance(1000 * pcp::rt::DEFAULT_TIMEOUT_MS);
        host::tick();
        assert!(host::sent().is_empty());
        host::reply(__dispatcher, call.request, OK, psio::to_pssz(&allowed));
        assert_eq!(flag(&one(host::sent())), Ok(allowed));
    }
}

#[test]
fn background_ask_refused_is_the_host_s_sentence() {
    start();
    host::request(
        __dispatcher,
        "ex/view",
        10,
        "ask",
        psio::to_pssz(&("why".to_string(),)),
    );
    let call = one(host::sent());
    let said = "host: background_ask: ex asks this from its own open page, inside a call that page made: nobody is asked otherwise";
    host::reply(
        __dispatcher,
        call.request,
        ERROR,
        psio::to_pssz(&said.to_string()),
    );
    assert_eq!(flag(&one(host::sent())), Err(said.to_string()));
}

#[test]
fn wake_at_sends_the_time_in_whole_seconds_and_waits_for_it_without_a_limit() {
    start();
    // (Past 2^32 seconds, and past what a double holds exactly as a count of milliseconds: it is carried as it is.)
    let at: u64 = 9_999_999_999;
    host::request(__dispatcher, "ex/view", 10, "wake", psio::to_pssz(&(at,)));
    let call = one(host::sent());
    assert_eq!((call.to.as_str(), call.method.as_str()), (HOST, "wake_at"));
    let sent: broker::api::args::wake_at = psio::from_pssz(&call.body).unwrap();
    assert_eq!(sent.unix_seconds, at);
    // Forty days on, nothing has ended it.
    host::advance(40 * 86_400_000);
    host::tick();
    assert!(host::sent().is_empty());
    // (A call with no result is answered with no bytes.)
    host::reply(__dispatcher, call.request, OK, Vec::new());
    assert_eq!(text(&one(host::sent())), Ok("woken".to_string()));
}

#[test]
fn a_wake_that_was_replaced_ends_with_the_host_s_words() {
    start();
    host::request(
        __dispatcher,
        "ex/view",
        10,
        "wake",
        psio::to_pssz(&(1_900_000_000u64,)),
    );
    let call = one(host::sent());
    host::reply(
        __dispatcher,
        call.request,
        ERROR,
        psio::to_pssz(&"host: wake_at: replaced by a later wake".to_string()),
    );
    assert_eq!(
        text(&one(host::sent())),
        Err("host: wake_at: replaced by a later wake".to_string())
    );
}

#[test]
fn the_limits_are_the_stated_ones() {
    assert_eq!(
        (broker::BACKGROUND_WORDS_MAX, broker::BACKGROUND_REASON_MAX),
        (120, 160)
    );
}
