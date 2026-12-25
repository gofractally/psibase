//! WHO MAY CALL each method of the plugin (the table at the top of
//! `src/lib.rs`), against a played host: no node and no broker.
//!
//! A call is delivered as the broker would stamp it (`from`, `origin`), and
//! the host's part is served: a query is counted and answered. A caller a
//! method is not for is answered with the rule's sentence, and the service
//! is not asked on its behalf.

use auth_multi_client_plugin::__dispatcher as plugin;
use auth_multi_client_plugin::api::Act;
use psibase_client_plugin::envelope::{Envelope, HOST, LOGIN, OK};
use psibase_client_plugin::rt::{self, testing as broker};

const APP: &str = "auth-multi";
const OWN_PAGE: &str = "own page";
const THE_HOST: &str = "for the host";

/// An answer that holds every query's field, as `auth-multi+1` names them.
const ANSWER: &str = r#"{"data":{"mayAct":"approve","record":{"account":"larimerllc","approvalsNeeded":2,"approvers":3,"lifetime":604800},"awaiting":[],"proposalsOf":[],"proposedBy":[],"proposal":{"id":"34","account":"larimerllc"},"history":[],"waitingCount":2,"readyOf":[],"readyCount":1,"sendOutcome":{"outcome":"propose","approvalsNeededAfter":1,"canApprove":["bob"]},"working":{"state":"none","line":"","proposals":[]}}}"#;

/// What the played host saw of one call.
#[derive(Default)]
struct Seen {
    queries: usize,
    presented: usize,
}

/// Delivers a call and serves the host's part until it is answered.
fn call(
    from: &str,
    origin: &str,
    request: u64,
    method: &str,
    body: Vec<u8>,
) -> (Result<Vec<u8>, String>, Seen) {
    let mut seen = Seen::default();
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
    for _ in 0..100 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                let answer = if envelope.method == OK {
                    Ok(envelope.body)
                } else {
                    Err(String::from_utf8_lossy(&envelope.body).to_string())
                };
                return (answer, seen);
            }
            if envelope.in_reply_to.is_some() || envelope.request == 0 {
                continue;
            }
            match (envelope.to.as_str(), envelope.method.as_str()) {
                (HOST, "query") => {
                    seen.queries += 1;
                    broker::reply(
                        plugin,
                        envelope.request,
                        OK,
                        psio::to_pssz(&ANSWER.as_bytes().to_vec()),
                    );
                }
                (HOST, "present") => {
                    seen.presented += 1;
                    broker::reply(plugin, envelope.request, OK, psio::to_pssz(&()));
                }
                // (The service's events, followed from the login on.)
                (HOST, "subscribe") | (HOST, "sleep") => {}
                (to, method) => panic!("the plugin asked {to} for {method}"),
            }
        }
    }
    panic!("no answer to {method} from {from}");
}

fn signed_in() {
    broker::reset();
    broker::login(plugin, "alice", APP, "c0ffee");
    broker::sent();
}

fn two(a: &str, b: &str) -> Vec<u8> {
    psio::to_pssz(&(a.to_string(), b.to_string()))
}

fn one(a: &str) -> Vec<u8> {
    psio::to_pssz(&(a.to_string(),))
}

fn act() -> Act {
    Act {
        sender: "larimerllc".to_string(),
        service: "union-vote".to_string(),
        method: "vote".to_string(),
        data: vec![7, 0, 0, 0, 1],
    }
}

/// The reads: each the query of the same name.
fn reads() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("may_act", two("larimerllc", "alice")),
        ("record", one("larimerllc")),
        ("awaiting", one("alice")),
        ("proposals_of", one("larimerllc")),
        ("proposed_by", one("alice")),
        ("proposal", psio::to_pssz(&(34u64,))),
        ("history", one("larimerllc")),
        ("waiting_count", two("alice", "larimerllc")),
        ("ready_of", one("larimerllc")),
        ("ready_count", two("alice", "larimerllc")),
        ("send_outcome", two("larimerllc", "alice")),
    ]
}

/// The auth plugin contract's methods that ask the service.
fn contract_reads() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (
            "working_on",
            psio::to_pssz(&("larimerllc".to_string(), act())),
        ),
        ("level", two("larimerllc", "alice")),
    ]
}

/// The auth plugin contract's methods that answer from their arguments.
fn contract_words() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (
            "render",
            psio::to_pssz(&(Act {
                service: APP.to_string(),
                method: "approve".to_string(),
                data: psio::to_pssz(&(34u64,)),
                ..act()
            },)),
        ),
        ("page", one("larimerllc")),
    ]
}

fn wrap_args() -> Vec<u8> {
    psio::to_pssz(&("larimerllc".to_string(), String::new(), vec![act()]))
}

/// Every caller that is not one of the app's own views. (A view's origin is
/// its own app: the broker writes it.)
const NOT_THE_OWN_VIEW: [(&str, &str); 6] = [
    ("shop", "shop"),
    ("shop", APP),
    ("shop/view", "shop"),
    (APP, APP),
    (APP, "shop"),
    (HOST, APP),
];

/// Every caller that is not the host.
const NOT_THE_HOST: [(&str, &str); 7] = [
    ("shop", "shop"),
    ("shop", APP),
    ("shop/view", "shop"),
    ("home", "home"),
    ("home/view", "home"),
    (APP, APP),
    ("auth-multi/view", APP),
];

/// Asks every method as every caller it is not for, then as one it is for;
/// answers what was not as the rule says (all of it, not the first).
fn held_to(
    methods: Vec<(&'static str, Vec<u8>)>,
    not_for: &[(&str, &str)],
    rule: &str,
    is_for: &[(&str, &str)],
    queries: usize,
) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut request = 10;
    for (method, body) in methods {
        for (from, origin) in not_for {
            request += 1;
            let (answer, seen) = call(from, origin, request, method, body.clone());
            if !answer.as_ref().is_err_and(|said| said.contains(rule)) || seen.queries != 0 {
                wrong.push(format!(
                    "{method} from {from} of {origin}: {} queries, {}",
                    seen.queries,
                    if answer.is_ok() {
                        "answered"
                    } else {
                        "another refusal"
                    }
                ));
            }
        }
        for (from, origin) in is_for {
            request += 1;
            let (answer, seen) = call(from, origin, request, method, body.clone());
            if answer.is_err() || seen.queries != queries {
                wrong.push(format!(
                    "{method} from {from} of {origin}: {} queries, {:?}",
                    seen.queries,
                    answer.err()
                ));
            }
        }
    }
    wrong
}

#[test]
fn a_read_is_for_the_apps_own_view() {
    signed_in();
    let wrong = held_to(
        reads(),
        &NOT_THE_OWN_VIEW,
        OWN_PAGE,
        &[("auth-multi/view", APP)],
        1,
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// FAULT: another app's plugin, another app's view or the host learns from this
// plugin what an account is called (and has the host asked for it).
#[test]
fn the_names_of_accounts_are_for_the_apps_own_view() {
    signed_in();
    let wrong = held_to(
        vec![("names", psio::to_pssz(&(vec!["larimerllc".to_string()],)))],
        &NOT_THE_OWN_VIEW,
        OWN_PAGE,
        &[("auth-multi/view", APP)],
        // (No query: a name is the host's to say, and this one is read from its number.)
        0,
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// FAULT: another app's plugin, another app's view or the host has this plugin
// say what it would refuse of a name; or the answer is waited for from the node
// while a person types.
#[test]
fn what_is_said_of_a_name_is_for_the_apps_own_view_and_nobody_is_asked_for_it() {
    signed_in();
    let long = "our-team-of-2026-treasur";
    let wrong = held_to(
        vec![("name_refusal", one(long))],
        &NOT_THE_OWN_VIEW,
        OWN_PAGE,
        &[("auth-multi/view", APP)],
        // (No query: it is a fact of the name's text and of this program.)
        0,
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
    // What the own view is answered: the sentence, and nothing for a name that can be made.
    let said = |request: u64, name: &str| {
        let (answer, seen) = call("auth-multi/view", APP, request, "name_refusal", one(name));
        assert_eq!((seen.queries, seen.presented), (0, 0), "{name}");
        psio::from_pssz::<Option<String>>(&answer.unwrap()).unwrap()
    };
    assert_eq!(
        said(90, long),
        Some(format!(
            "An account cannot be named {long} yet. Try a shorter or simpler name."
        ))
    );
    assert_eq!(said(91, "ourteam12"), None);
}

#[test]
fn the_contracts_reads_are_for_the_host() {
    signed_in();
    let wrong = held_to(
        contract_reads(),
        &NOT_THE_HOST,
        THE_HOST,
        &[(HOST, "home"), (HOST, APP)],
        1,
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_contracts_words_are_for_the_host() {
    signed_in();
    let wrong = held_to(
        contract_words(),
        &NOT_THE_HOST,
        THE_HOST,
        &[(HOST, "home")],
        0,
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_send_is_wrapped_for_the_host() {
    signed_in();
    let mut request = 10;
    for (from, origin) in NOT_THE_HOST {
        request += 1;
        let (answer, seen) = call(from, origin, request, "wrap", wrap_args());
        assert!(
            answer.as_ref().is_err_and(|said| said.contains(THE_HOST)),
            "from {from} of {origin}: {answer:?}"
        );
        assert_eq!(
            (seen.queries, seen.presented),
            (0, 0),
            "from {from} of {origin}"
        );
        // And nothing waits for the person's word because of it.
        request += 1;
        let (waiting, _) = call(
            "auth-multi/view",
            APP,
            request,
            "pending_wrap",
            one(&auth_multi_client_plugin::wrap_id(
                "larimerllc",
                "alice",
                &[act()],
            )),
        );
        assert_eq!(
            psio::from_pssz::<Option<auth_multi_client_plugin::api::WrapAsk>>(&waiting.unwrap())
                .unwrap(),
            None,
            "from {from} of {origin}"
        );
    }
    // The host's: the service is asked, the person is asked on the own page.
    request += 1;
    let (answer, seen) = call(HOST, "home", request, "wrap", wrap_args());
    assert!(
        answer
            .as_ref()
            .is_err_and(|said| said.starts_with("needs-user: auth-multi ")),
        "{answer:?}"
    );
    assert_eq!((seen.queries, seen.presented), (2, 1));
}

/// An account with a hashed name has two texts: its name, and the text of
/// its number (gofractally/psibase#2718 item 8). The actions of a send are
/// the account's own by its NUMBER, whichever text each names it by: the
/// service is asked and the person is asked, as for any send.
#[test]
fn a_send_whose_actions_name_the_account_by_its_other_text_is_the_accounts_own() {
    signed_in();
    let team = "our-team-of-2026-treasur";
    let said = psibase::AccountNumber::from_exact(team)
        .unwrap()
        .to_string();
    let args = psio::to_pssz(&(
        team.to_string(),
        String::new(),
        vec![Act {
            sender: said,
            ..act()
        }],
    ));
    let (answer, _) = call(HOST, "home", 11, "wrap", args);
    assert!(
        answer
            .as_ref()
            .is_err_and(|said| said.starts_with("needs-user: auth-multi ")),
        "{answer:?}"
    );
    // Another account's action is not the account's, whatever its name is like.
    let args = psio::to_pssz(&(
        team.to_string(),
        String::new(),
        vec![Act {
            sender: "tkbznonku".to_string(),
            ..act()
        }],
    ));
    let (answer, _) = call(HOST, "home", 12, "wrap", args);
    let refused = answer
        .ok()
        .and_then(|bytes| psio::from_pssz::<auth_multi_client_plugin::api::Wrapped>(&bytes).ok())
        .map(|wrapped| (wrapped.kind, wrapped.reason));
    assert_eq!(
        refused,
        Some((
            "refused".to_string(),
            "Every action must be sent by our-team-of-2026-treasur; one is sent by tkbznonku."
                .to_string()
        ))
    );
}

#[test]
fn only_the_host_signs_the_plugin_in() {
    signed_in();
    let args = psio::to_pssz(&("mallory".to_string(), APP.to_string(), "c0ffee".to_string()));
    for (n, (from, origin)) in NOT_THE_HOST.into_iter().enumerate() {
        let (answer, _) = call(from, origin, 20 + n as u64, LOGIN, args.clone());
        assert!(
            answer.as_ref().is_err_and(|said| said.contains(THE_HOST)),
            "from {from} of {origin}: {answer:?}"
        );
    }
    let (answer, _) = call(HOST, APP, 40, LOGIN, args);
    assert!(answer.is_ok(), "{answer:?}");
}
