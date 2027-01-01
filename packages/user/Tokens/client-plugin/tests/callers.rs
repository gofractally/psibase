//! WHO MAY CALL WHAT. Every method of the wallet's plugin answers one
//! class of caller, by the broker's two stamps on the message: who sent
//! it, and which app's view began the chain of messages it belongs to.
//!
//! - the wallet's OWN VIEW (the sender is `tokens/view`, the chain began
//!   in tokens): every command, every setting and every private read;
//! - ANOTHER APP's plugin acting for that app's own page (the sender is
//!   that plugin, the chain began in that app): the entries meant for
//!   other apps, which then go by the person's grant or ask the person;
//! - ANOTHER APP's plugin reading ITS OWN DATA (the sender is that
//!   plugin, whatever page began the chain): the addresses that app's
//!   account is a party of, and nothing else;
//! - ANYONE: what is public.
//!
//! The first part delivers stamped messages to the plugin by hand
//! (`rt::testing`); the second (`through_the_broker`) has the real broker
//! do the stamping, with the wallet's plugin among scripted ones, since
//! what matters is the combination: a plugin the wallet calls while it
//! serves its own view runs on a chain that began in tokens.

mod played;

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{method, Page};
use psio::interface::Interface;
use tokens_client_plugin::__dispatcher as plugin;
use tokens_client_plugin::api;
use tokens_client_plugin::callers::{Caller, CALLERS};

const VIEW: &str = "tokens/view";
/// The landing page's app, the dock: the one other app the wallet answers
/// its card to. (Written out here, not read from the library: a change of
/// the library's name for it alone fails these tests.)
const LANDING: &str = "home";

/// THE ACCOUNT THIS TEST'S CHAIN NAMES AS ITS BILLING SERVICE, where a
/// test does not say another. NOT `vserver`, the base's own billing
/// service: the wallet names no account, and a name written into it
/// again would answer the wrong app in every test here.
const BILLS: &str = "fuel";

/// How the refusal of a caller begins.
fn not_the_caller() -> String {
    format!("{}: ", api::NOT_THE_CALLER)
}

const SNAPSHOT: &str = r#"{"data":{
  "mine":{"edges":[{"node":{"tokenId":1,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"1000000","terms":3,"orders":0,
    "token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}}}],
    "pageInfo":{"hasNextPage":false}},
  "heldByMe":{"edges":[],"pageInfo":{"hasNextPage":false}},
  "tokens":[]}}"#;

/// What the host is asked that this test's host does not answer: the
/// node (a query, a transaction), the user (a presentation).
fn left(out: &[Envelope]) -> Vec<&str> {
    out.iter()
        .filter(|e| e.to == HOST && e.request != 0 && e.in_reply_to.is_none())
        .map(|e| e.method.as_str())
        .filter(|m| *m != "sleep")
        .collect()
}

/// The host's storage answered until the plugin rests; everything else
/// the plugin sent is returned. The subscription is answered once, with
/// the wallet of alice (100.0000 of token 1, psi).
fn serve(store: &mut Store) -> Vec<Envelope> {
    let mut rest = Vec::new();
    for _ in 0..500 {
        let out = played::sent_where_every_name_is_registered(plugin);
        if out.is_empty() {
            return rest;
        }
        for e in out {
            if e.to != HOST || e.in_reply_to.is_some() || e.request == 0 {
                rest.push(e);
                continue;
            }
            let (method, body) = match e.method.as_str() {
                "table_get" => {
                    let a: args::table_get = psio::from_pssz(&e.body).unwrap();
                    (OK, psio::to_pssz(&store.get(&a.table, &a.key).unwrap()))
                }
                "table_scan" => {
                    let a: args::table_scan = psio::from_pssz(&e.body).unwrap();
                    (OK, psio::to_pssz(&store.scan(&a.table, &a.page).unwrap()))
                }
                "table_apply" => {
                    let a: args::table_apply = psio::from_pssz(&e.body).unwrap();
                    (OK, psio::to_pssz(&store.apply(&a.writes).unwrap()))
                }
                "subscribe" => {
                    let update = host::Update {
                        block: 40,
                        answer: Some(SNAPSHOT.as_bytes().to_vec()),
                        events: vec![],
                        time: None,
                    };
                    (NEXT, psio::to_pssz(&update))
                }
                "present" | "dismiss" | "dismiss_to" | "vouch" | "unvouch" => {
                    rest.push(e.clone());
                    (OK, Vec::new())
                }
                // The plugin that asks has its transaction 9 open.
                "tx_callers" => (OK, psio::to_pssz(&Some(9u64))),
                _ => {
                    rest.push(e);
                    continue;
                }
            };
            broker::reply(plugin, e.request, method, body);
        }
    }
    panic!("the plugin never came to rest");
}

/// Alice's wallet, started and current.
fn wallet_of_alice() -> Store {
    broker::reset();
    played::reset();
    let mut store = Store::default();
    broker::login(plugin, "alice", "tokens", "c0ffee");
    serve(&mut store);
    store
}

/// What became of one message.
#[derive(Debug, Clone, PartialEq)]
enum Outcome {
    /// Answered.
    Ok(Vec<u8>),
    /// Refused because of who sent it: the sentence.
    NotTheCaller(String),
    /// Failed for another reason: the failure's whole text.
    Failed(String),
    /// Not answered yet: the plugin asked the node or the user first.
    Working,
}

impl Outcome {
    fn refused(&self) -> bool {
        matches!(self, Outcome::NotTheCaller(_))
    }
}

/// One message to the plugin, stamped as the broker would stamp it:
/// `from` sent it, on a chain of messages `origin`'s view began.
fn stamped(
    store: &mut Store,
    origin: &str,
    from: &str,
    method: &str,
    body: Vec<u8>,
) -> (Outcome, Vec<Envelope>) {
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request: REQUEST,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        },
        plugin,
    );
    let out = serve(store);
    (outcome_in(&out), out)
}

/// The request every stamped message of this test is.
const REQUEST: u64 = 700;

/// What became of the stamped message, by what the plugin sent.
fn outcome_in(out: &[Envelope]) -> Outcome {
    match out.iter().find(|e| e.in_reply_to == Some(REQUEST)) {
        None => Outcome::Working,
        Some(reply) if reply.method == OK => Outcome::Ok(reply.body.clone()),
        Some(reply) => {
            assert_eq!(reply.method, ERROR);
            let said = psio::from_pssz::<String>(&reply.body).unwrap();
            match said.strip_prefix(&not_the_caller()) {
                Some(why) => Outcome::NotTheCaller(why.to_string()),
                None => Outcome::Failed(said),
            }
        }
    }
}

/// The one thing the plugin asked the node (`method`), of what it sent.
fn asked_the_node<'a>(out: &'a [Envelope], method: &str) -> &'a Envelope {
    let asked: Vec<&Envelope> = out
        .iter()
        .filter(|e| e.to == HOST && e.request != 0 && e.in_reply_to.is_none())
        .filter(|e| e.method != "sleep")
        .collect();
    assert_eq!(
        asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(),
        [method],
        "the node is asked once"
    );
    asked[0]
}

/// The text of a query the plugin asked the node.
fn query_of(asked: &Envelope) -> String {
    String::from_utf8(
        psio::from_pssz::<args::query>(&asked.body)
            .unwrap()
            .request
            .body,
    )
    .unwrap()
}

/// The node answers what the plugin asked it; what became of the stamped
/// message then.
fn the_node_answers(store: &mut Store, asked: &Envelope, body: Vec<u8>) -> Outcome {
    broker::reply(plugin, asked.request, OK, body);
    outcome_in(&serve(store))
}

/// What a node says when the wallet asks it WHICH SERVICE BILLS: the
/// reply's kind and its body.
type Said = (&'static str, Vec<u8>);

/// The answer of a chain whose `transact` names `account` as its billing
/// service; `None`: it names none (the field is null).
fn names(account: Option<&str>) -> Said {
    let account = account.map_or("null".to_string(), |a| format!("\"{a}\""));
    (
        OK,
        psio::to_pssz(&format!(r#"{{"data":{{"billingService":{account}}}}}"#).into_bytes()),
    )
}

/// THE WAYS A NODE DOES NOT SAY WHO BILLS, none of which is the word
/// "nobody bills": it is not reached; it refuses the query (a token
/// service that has no such field yet); its answer leaves the field out;
/// its answer is not an answer.
fn unanswered() -> Vec<(&'static str, Said)> {
    let ok = |text: &str| (OK, psio::to_pssz(&text.as_bytes().to_vec()));
    vec![
        (
            "the node is not reached",
            (ERROR, psio::to_pssz(&"the node is not reached".to_string())),
        ),
        (
            "the service refuses the query",
            ok(r#"{"errors":[{"message":"no field billingService"}]}"#),
        ),
        ("the answer leaves the field out", ok(r#"{"data":{}}"#)),
        ("the answer is no answer", ok("<html>502</html>")),
    ]
}

/// A CALL THAT IS HELD TO THE SERVICE THAT BILLS, on a chain whose node
/// says `said` when it is asked who bills. The stamped message; THE ONE
/// THING THE WALLET THEN ASKS OF THE NODE IS THAT QUESTION, which names
/// no account; the node's answer to it. What became of the message, and
/// what the wallet sent once it was answered.
fn asked_on_a_chain_that_says(
    store: &mut Store,
    said: Said,
    origin: &str,
    from: &str,
    method: &str,
    body: Vec<u8>,
) -> (Outcome, Vec<Envelope>) {
    let (outcome, out) = stamped(store, origin, from, method, body);
    assert_eq!(outcome, Outcome::Working, "{method}, {from} on {origin}");
    let asked = asked_the_node(&out, "query").clone();
    assert_eq!(
        query_of(&asked),
        "query { billingService }",
        "{method}, {from} on {origin}"
    );
    broker::reply(plugin, asked.request, said.0, said.1);
    let out = serve(store);
    (outcome_in(&out), out)
}

/// The failure's text, of a call that failed for another reason than its
/// class of caller.
fn failed(outcome: &Outcome) -> &str {
    match outcome {
        Outcome::Failed(said) => said,
        other => panic!("{other:?}"),
    }
}

fn page() -> Page {
    Page::first(10)
}

/// The reads that say what the signed-in account holds, did and decided,
/// with arguments each takes.
fn private_reads() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("summary", psio::to_pssz(&())),
        ("balances", psio::to_pssz(&(page(),))),
        ("waiting", psio::to_pssz(&(page(),))),
        ("held_for_me", psio::to_pssz(&(page(),))),
        ("history", psio::to_pssz(&(0u32, page()))),
        ("requests", psio::to_pssz(&(page(),))),
        ("home", psio::to_pssz(&())),
        ("accounts", psio::to_pssz(&(0u32, page()))),
        ("waiting_rows", psio::to_pssz(&(page(), false))),
        (
            "activity",
            psio::to_pssz(&(0u32, None::<api::Address>, page())),
        ),
        ("issued_tokens", psio::to_pssz(&(page(),))),
        ("acceptance_state", psio::to_pssz(&(1u32,))),
        ("sub_accounts", psio::to_pssz(&(page(),))),
        ("permissions", psio::to_pssz(&(page(),))),
        ("payment_permissions", psio::to_pssz(&(page(),))),
        ("decisions", psio::to_pssz(&(page(),))),
        ("readers", psio::to_pssz(&(page(),))),
        ("liveness", psio::to_pssz(&())),
    ]
}

fn send_to(to: &str) -> Vec<u8> {
    psio::to_pssz(&(1u32, to.to_string(), "5".to_string(), String::new(), false))
}

/// (1) ANOTHER APP'S PLUGIN, FOR ITS OWN PAGE, IS TOLD NOTHING THE WALLET
/// SHOWS ITS OWN VIEW. The shop's view asked the shop's plugin, which
/// asks the wallet: each read is refused by who asks, the node is not
/// asked and nobody is shown a question.
#[test]
fn another_apps_plugin_is_refused_every_read_of_what_the_account_holds() {
    let mut store = wallet_of_alice();
    for (method, body) in private_reads() {
        let (outcome, out) = stamped(&mut store, "shop", "shop", method, body);
        let Outcome::NotTheCaller(why) = &outcome else {
            panic!("{method}, asked by shop's plugin: {outcome:?}");
        };
        assert!(
            why.starts_with("shop may not ") && why.contains(method),
            "{method}: {why}"
        );
        assert_eq!(
            left(&out),
            [""; 0],
            "{method}: nothing is asked of the node or the user"
        );
    }
}

/// The grant an app has lets it read through the methods of the grant,
/// not through the wallet's own view's.
#[test]
fn an_app_the_person_lets_read_is_still_refused_the_wallets_own_views_reads() {
    let mut store = wallet_of_alice();
    grant(&mut store, "shop");
    let (outcome, _) = stamped(
        &mut store,
        "shop",
        "shop",
        "balances_of_user",
        psio::to_pssz(&(page(),)),
    );
    assert!(matches!(outcome, Outcome::Ok(_)), "{outcome:?}");
    for (method, body) in private_reads() {
        let (outcome, _) = stamped(&mut store, "shop", "shop", method, body);
        assert!(outcome.refused(), "{method}: {outcome:?}");
    }
}

/// (2) A PLUGIN THE WALLET CALLED WHILE SERVING ITS OWN VIEW gives no
/// command back. The wallet's view asked the wallet, which asked profiles'
/// plugin (`profile_of`): what profiles' plugin sends while it serves that
/// is on a chain that began in tokens, and is sent by profiles. No
/// transaction is made,
/// nothing is written, nothing is told to the host.
#[test]
fn a_plugin_the_wallet_called_for_its_own_view_gives_the_wallet_no_command() {
    let mut store = wallet_of_alice();
    let before = store.clone();
    let commands: Vec<(&str, Vec<u8>)> = vec![
        ("send", send_to("mallory")),
        // A standing permission for itself: a setting, and no transaction.
        (
            "allow",
            psio::to_pssz(&(
                "profiles".to_string(),
                1u32,
                "5".to_string(),
                "12".to_string(),
                30u32,
            )),
        ),
        ("accept_token", psio::to_pssz(&(7u32,))),
        (
            "burn",
            psio::to_pssz(&(1u32, "5".to_string(), String::new())),
        ),
        (
            "transfer",
            psio::to_pssz(&(
                1u32,
                api::Address::own("alice"),
                api::Address::own("mallory"),
                "5".to_string(),
                String::new(),
            )),
        ),
        ("forget_reader", psio::to_pssz(&("shop".to_string(),))),
        ("watch", psio::to_pssz(&(9u32, true))),
    ];
    for (method, body) in commands {
        let (outcome, out) = stamped(&mut store, "tokens", "profiles", method, body);
        let Outcome::NotTheCaller(why) = &outcome else {
            panic!("{method}, from profiles' plugin on the wallet's own chain: {outcome:?}; the host was asked {:?}", left(&out));
        };
        assert!(why.starts_with("profiles may not "), "{method}: {why}");
        assert_eq!(left(&out), [""; 0], "{method}: no transaction, no question");
        assert!(
            out.iter().all(|e| e.to != HOST || e.in_reply_to.is_some()),
            "{method}: nothing is said to the host: {out:?}"
        );
        assert_eq!(store, before, "{method}: nothing is written");
    }
    // Nor does it read what the view reads.
    for (method, body) in private_reads() {
        let (outcome, _) = stamped(&mut store, "tokens", "profiles", method, body);
        assert!(outcome.refused(), "{method}: {outcome:?}");
    }
}

/// (3) THE WALLET'S OWN VIEW is answered each read, and its command is
/// one transaction.
#[test]
fn the_wallets_own_view_reads_and_sends() {
    for (method, body) in private_reads() {
        let (outcome, asked) = fresh(move || {
            let mut store = wallet_of_alice();
            let (outcome, out) = stamped(&mut store, "tokens", VIEW, method, body);
            (outcome, left(&out).join(" "))
        });
        match (method, &outcome) {
            // Read at the node, a page at a time: the node is asked.
            (
                "history" | "activity" | "acceptance_state" | "sub_accounts" | "issued_tokens",
                Outcome::Working,
            ) => assert!(
                ["query", "read", "read_at"].contains(&asked.as_str()),
                "{method}: {asked}"
            ),
            (_, Outcome::Ok(_)) => {}
            _ => panic!("{method}, asked by the wallet's own view: {outcome:?} {asked}"),
        }
    }
    let mut store = wallet_of_alice();
    let (outcome, _) = stamped(
        &mut store,
        "tokens",
        VIEW,
        "balances",
        psio::to_pssz(&(page(),)),
    );
    let Outcome::Ok(body) = outcome else {
        panic!("{outcome:?}")
    };
    let balances: psibase_client_plugin::Connection<api::BalanceLine> =
        psio::from_pssz(&body).unwrap();
    assert_eq!(balances.edges.len(), 1);
    assert_eq!(balances.edges[0].node.amount, "100.0000");

    let (outcome, out) = stamped(&mut store, "tokens", VIEW, "send", send_to("bob"));
    assert_eq!(outcome, Outcome::Working, "it waits for the transaction");
    let submit = out
        .iter()
        .find(|e| e.method == "submit")
        .expect("one transaction");
    let actions = psio::from_pssz::<args::submit>(&submit.body)
        .unwrap()
        .actions;
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].method, method!("transfer"));
}

/// The id of the request a `needs-user` failure names.
fn needed(said: &str) -> String {
    assert!(said.starts_with("needs-user: tokens "), "{said}");
    said.split(':')
        .nth(1)
        .unwrap()
        .trim()
        .strip_prefix("tokens ")
        .unwrap()
        .to_string()
}

/// `app` asks to read, for its own page, and alice allows it in the
/// wallet's own view.
fn grant(store: &mut Store, app: &str) {
    let (outcome, out) = stamped(store, app, app, "request_read", psio::to_pssz(&()));
    let Outcome::Failed(said) = outcome else {
        panic!("{outcome:?}")
    };
    assert!(
        out.iter().any(|e| e.method == "present"),
        "the wallet's own view is brought forward"
    );
    let id = needed(&said);
    let (decided, _) = stamped(store, "tokens", VIEW, "decide", psio::to_pssz(&(id, true)));
    assert!(matches!(decided, Outcome::Ok(_)), "{decided:?}");
    let (outcome, _) = stamped(store, app, app, "request_read", psio::to_pssz(&()));
    assert_eq!(
        outcome,
        Outcome::Ok(psio::to_pssz(&api::read::GRANTED.to_string()))
    );
}

fn payment(to: &str) -> Vec<u8> {
    psio::to_pssz(&(
        1u32,
        "1.5".to_string(),
        api::Address::default(),
        api::Address::own(to),
        "tea".to_string(),
        None::<api::Limits>,
        String::new(),
    ))
}

/// (4) THE ENTRIES MEANT FOR OTHER APPS answer an app's plugin that acts
/// for its own page, by the person's grant or by asking the person; and
/// refuse the same plugin when a third app's page began the chain (the
/// bank's plugin, called by the shop's while the person is in the shop).
#[test]
fn an_app_asks_for_its_own_page_and_not_on_a_chain_another_app_began() {
    let mut store = wallet_of_alice();
    grant(&mut store, "bank");

    // For its own page: the reads under its grant, its own permission,
    // a payment the person is asked about.
    let reads: Vec<(&str, Vec<u8>)> = vec![
        ("balances_of_user", psio::to_pssz(&(page(),))),
        ("balance_of_user", psio::to_pssz(&(1u32,))),
        ("sources_of_user", psio::to_pssz(&(1u32,))),
        ("acceptances", psio::to_pssz(&(page(),))),
        ("my_permission", psio::to_pssz(&(1u32,))),
    ];
    for (method, body) in &reads {
        let (outcome, _) = stamped(&mut store, "bank", "bank", method, body.clone());
        assert!(
            matches!(outcome, Outcome::Ok(_)),
            "{method} for the bank's own page: {outcome:?}"
        );
    }
    let (outcome, out) = stamped(
        &mut store,
        "bank",
        "bank",
        "request_payment",
        payment("bob"),
    );
    let Outcome::Failed(said) = outcome else {
        panic!("{outcome:?}")
    };
    let asked = needed(&said);
    assert!(out.iter().any(|e| e.method == "present"));
    let decisions = |store: &mut Store| -> usize {
        let (outcome, _) = stamped(
            store,
            "tokens",
            VIEW,
            "decisions",
            psio::to_pssz(&(page(),)),
        );
        let Outcome::Ok(body) = outcome else {
            panic!("{outcome:?}")
        };
        psio::from_pssz::<psibase_client_plugin::Connection<api::Asking>>(&body)
            .unwrap()
            .edges
            .len()
    };
    assert_eq!(decisions(&mut store), 1);

    // The same plugin, with the same grant, on a chain the shop's view
    // began: every entry is refused, nothing is recorded, nobody is asked.
    let before = store.clone();
    let mut relayed = reads;
    relayed.extend([
        ("request_read", psio::to_pssz(&())),
        ("acceptance", psio::to_pssz(&(1u32,))),
        ("issued_by_user", psio::to_pssz(&(page(),))),
        ("request_payment", payment("carol")),
        ("accept_into", psio::to_pssz(&(7u32, String::new()))),
        (
            "request_permission",
            psio::to_pssz(&(1u32, "2".to_string(), "5".to_string(), 30u32)),
        ),
        (
            "pay",
            psio::to_pssz(&(1u32, "1".to_string(), String::new(), "alice".to_string())),
        ),
        ("give_up", psio::to_pssz(&(1u32,))),
        ("cancel_request", psio::to_pssz(&(asked.clone(),))),
    ]);
    for (method, body) in relayed {
        let (outcome, out) = stamped(&mut store, "shop", "bank", method, body);
        let Outcome::NotTheCaller(why) = &outcome else {
            panic!("{method}, from the bank's plugin on a chain the shop began: {outcome:?}");
        };
        assert!(
            why.starts_with("bank may not ") && why.contains("shop"),
            "{method}: {why}"
        );
        assert_eq!(left(&out), [""; 0], "{method}");
        assert!(
            !out.iter().any(|e| e.method == "present"),
            "{method}: nobody is asked"
        );
        assert_eq!(store, before, "{method}: nothing is written");
    }
    assert_eq!(
        decisions(&mut store),
        1,
        "what the bank asked for its own page still waits"
    );
    // And for its own page again, it withdraws its own request.
    let (outcome, _) = stamped(
        &mut store,
        "bank",
        "bank",
        "cancel_request",
        psio::to_pssz(&(asked,)),
    );
    assert!(matches!(outcome, Outcome::Ok(_)), "{outcome:?}");
}

/// What is public is answered to anybody.
#[test]
fn what_is_public_is_answered_whoever_asks() {
    for (origin, from) in [
        ("tokens", VIEW),
        ("shop", "shop"),
        ("shop", "bank"),
        // Profiles' plugin, while it serves the wallet's own view.
        ("tokens", "profiles"),
    ] {
        fresh(move || {
            let mut store = wallet_of_alice();
            let (outcome, _) = stamped(&mut store, origin, from, "token", psio::to_pssz(&(1u32,)));
            let Outcome::Ok(body) = outcome else {
                panic!("{from} on {origin}: {outcome:?}")
            };
            let info: Option<api::TokenInfo> = psio::from_pssz(&body).unwrap();
            assert_eq!(info.unwrap().precision, 4);
            let (outcome, _) = stamped(
                &mut store,
                origin,
                from,
                "to_units",
                psio::to_pssz(&(1u32, "1.5".to_string())),
            );
            assert_eq!(
                outcome,
                Outcome::Ok(psio::to_pssz(&15000u64)),
                "{from} on {origin}"
            );
        });
        // Asked of the node: not refused.
        for (method, body) in [
            ("token_stats", psio::to_pssz(&(1u32,))),
            ("find_token", psio::to_pssz(&("alice.cat".to_string(),))),
        ] {
            fresh(move || {
                let mut store = wallet_of_alice();
                let (outcome, out) = stamped(&mut store, origin, from, method, body);
                assert_eq!(outcome, Outcome::Working, "{method}, {from} on {origin}");
                assert_eq!(left(&out), ["query"], "{method}");
            });
        }
    }
}

/// A PLUGIN THE WALLET ALSO CALLS (profiles') ASKS THE WALLET FOR ITS OWN
/// PAGE: the tokens the person created, under the grant the person gave
/// it (asked for first); and a payment, which the wallet puts to the
/// person. The stamps of each: sent by profiles, on a chain profiles' view
/// began. The same asked while it serves the wallet's view is not that.
#[test]
fn a_plugin_the_wallet_calls_asks_for_its_own_page_under_the_grant_and_not_while_it_serves_the_wallet(
) {
    let mut store = wallet_of_alice();
    let listed = |store: &mut Store| {
        stamped(
            store,
            "profiles",
            "profiles",
            "issued_by_user",
            psio::to_pssz(&(page(),)),
        )
        .0
    };
    let Outcome::Failed(said) = listed(&mut store) else {
        panic!("without the grant")
    };
    assert!(
        said.starts_with("not-granted: ") && said.contains("profiles"),
        "{said}"
    );
    grant(&mut store, "profiles");
    // (The list is read at the node the first time: the wallet asks it.)
    assert_eq!(listed(&mut store), Outcome::Working);

    let into_its_escrow = psio::to_pssz(&(
        1u32,
        "1.5".to_string(),
        api::Address::default(),
        api::Address::held("profiles", "alice", 16),
        "a picture".to_string(),
        None::<api::Limits>,
        "/buy".to_string(),
    ));
    let (outcome, out) = stamped(
        &mut store,
        "profiles",
        "profiles",
        "request_payment",
        into_its_escrow.clone(),
    );
    let Outcome::Failed(said) = outcome else {
        panic!("{outcome:?}")
    };
    needed(&said);
    assert!(
        out.iter().any(|e| e.method == "present"),
        "the person is asked in the wallet's own view"
    );
    assert!(
        !out.iter().any(|e| e.method.starts_with("tx_add")),
        "nothing is added before the person decides"
    );
    // The same asked while profiles' plugin serves the WALLET's view (the
    // wallet called it): not profiles' own page, so not asked at all.
    let before = store.clone();
    for (method, body) in [
        ("request_payment", into_its_escrow),
        ("issued_by_user", psio::to_pssz(&(page(),))),
        ("request_read", psio::to_pssz(&())),
    ] {
        let (outcome, out) = stamped(&mut store, "tokens", "profiles", method, body);
        assert!(outcome.refused(), "{method}: {outcome:?}");
        assert_eq!(left(&out), [""; 0], "{method}");
        assert_eq!(store, before, "{method}");
    }
}

/// THE LANDING PAGE's plugin is told the wallet's card, for the landing
/// page; no other app is, nor the landing page's plugin on a chain
/// another app began. The landing page is the dock, `home`: the app of the
/// name it had before (`www`, which no package makes) is any other app.
#[test]
fn the_card_is_for_the_landing_pages_plugin_on_its_own_page() {
    let mut store = wallet_of_alice();
    let (outcome, _) = stamped(&mut store, LANDING, LANDING, "card", psio::to_pssz(&()));
    let Outcome::Ok(body) = outcome else {
        panic!("{outcome:?}")
    };
    let card: psibase_client_plugin::card::Card = psio::from_pssz(&body).unwrap();
    assert_eq!(
        (card.title.as_str(), card.lines.len()),
        ("Wallet", 1),
        "{card:?}"
    );
    for (origin, from) in [
        ("shop", "shop"),
        ("www", "www"),
        ("shop", LANDING),
        ("tokens", LANDING),
        ("tokens", "profiles"),
    ] {
        let (outcome, _) = stamped(&mut store, origin, from, "card", psio::to_pssz(&()));
        assert!(outcome.refused(), "{from} on {origin}: {outcome:?}");
    }
}

// ---------------------------------------------------------------------
// THE TWO CALLS FOR THE SERVICE THAT BILLS, AND FOR NO OTHER APP: the
// refill (`refuel`) and an account's first fuel (`first_fuel`). Which
// account bills is the chain's own setting: the wallet asks the node at
// each call, and names no account itself.

/// A refill of at most `at_most` units of token 1, into the transaction
/// the plugin that asks has open (9: `serve` says so).
fn refill_of(at_most: &str) -> Vec<u8> {
    psio::to_pssz(&(1u32, at_most.to_string(), "fuel".to_string()))
}

fn refill() -> Vec<u8> {
    refill_of("50000")
}

/// THE TRANSFER A REFILL ADDS: `units` of token 1 out of alice's own
/// balance into what `bills` holds for alice under the fuel kind.
fn refill_into(bills: &str, units: u64) -> host::Action {
    use psibase::ServiceWrapper;
    let number = |name: &str| psibase::AccountNumber::from_exact(name).unwrap();
    host::Action {
        method: method!("transfer"),
        service: None,
        data: tokens::Wrapper::pack()
            .transfer(
                1,
                tokens::Address::own(number("alice")),
                tokens::Address {
                    trustee: number(bills),
                    beneficiary: number("alice"),
                    kind: tokens::Kind(tokens_client_plugin::logic::FUEL_KIND),
                    tag: tokens::Tag::NONE,
                },
                psibase::services::token_types::Quantity::new(units),
                psibase::Memo::try_from("fuel".to_string()).unwrap(),
                vec![],
                tokens::TransferFlags::NONE,
                tokens::Terms::NONE,
            )
            .rawData
            .to_vec(),
    }
}

/// (a) THE APP OF THE ACCOUNT THE CHAIN NAMES has the wallet add a refill
/// to its transaction, WHICHEVER ACCOUNT THAT IS: `fuel` where the chain
/// names `fuel`, the base's `vserver` where it names `vserver`, an
/// account of any other name where it names that. The transfer is what
/// it always was: out of the person's own balance, into what THE CALLER
/// holds for the person under the fuel kind, at most what is asked and
/// never more than the person has (alice has 1000000 units of token 1).
#[test]
fn the_app_of_the_account_the_chain_names_has_the_wallet_add_a_refill() {
    for (bills, at_most, added) in [
        (BILLS, "50000", 50_000),
        ("vserver", "50000", 50_000),
        ("meter", "50000", 50_000),
        (BILLS, "7000000", 1_000_000),
    ] {
        fresh(move || {
            let mut store = wallet_of_alice();
            let (outcome, out) = asked_on_a_chain_that_says(
                &mut store,
                names(Some(bills)),
                bills,
                bills,
                "refuel",
                refill_of(at_most),
            );
            // The wallet's own transfer, into the caller's transaction (the
            // host of this test does not answer it: the call waits there).
            assert_eq!(
                (outcome, left(&out)),
                (Outcome::Working, vec!["tx_add"]),
                "{bills}"
            );
            let add: args::tx_add = psio::from_pssz(&asked_the_node(&out, "tx_add").body).unwrap();
            assert_eq!(
                (add.handle, add.actions),
                (9, vec![refill_into(bills, added)]),
                "{bills}, at most {at_most}"
            );
        });
    }
}

/// A REFILL MOVES THE PERSON'S FUNDS: it is for the billing service's
/// plugin acting for ITS OWN PAGE (and on the host's request to it, whose
/// chain is its own). On a chain another app's page began it is refused
/// by who asks, before the node is asked anything.
#[test]
fn a_refill_is_not_added_on_a_chain_another_apps_page_began() {
    let mut store = wallet_of_alice();
    for origin in ["shop", "tokens", LANDING] {
        let (outcome, out) = stamped(&mut store, origin, BILLS, "refuel", refill());
        assert!(
            outcome.refused(),
            "refuel, {BILLS} on {origin}: {outcome:?}"
        );
        assert_eq!(left(&out), [""; 0], "refuel, {BILLS} on {origin}");
    }
}

/// (b) NO OTHER APP IS ANSWERED, AND `vserver` IS ANOTHER APP WHERE THE
/// CHAIN NAMES ANOTHER ACCOUNT. On a chain that names `fuel`, the base's
/// billing service (installed, and billing nobody) is refused the refill
/// and the first fuel as a shop is; and on a chain that names `vserver`,
/// `fuel` is. Nothing is added to a transaction and no history is read.
#[test]
fn vserver_is_refused_on_a_chain_that_names_another_account() {
    for (bills, from) in [
        (BILLS, "vserver"),
        (BILLS, "shop"),
        ("vserver", BILLS),
        ("vserver", "shop"),
    ] {
        fresh(move || {
            let mut store = wallet_of_alice();
            let (outcome, out) = asked_on_a_chain_that_says(
                &mut store,
                names(Some(bills)),
                from,
                from,
                "refuel",
                refill(),
            );
            assert_eq!(
                failed(&outcome),
                "fuel is refilled by the service that bills on this network only",
                "{from}, where {bills} bills"
            );
            assert_eq!(left(&out), [""; 0], "{from}, where {bills} bills");
            for origin in [LANDING, from] {
                let (outcome, out) = asked_on_a_chain_that_says(
                    &mut store,
                    names(Some(bills)),
                    origin,
                    from,
                    "first_fuel",
                    psio::to_pssz(&(1u32,)),
                );
                assert_eq!(
                    failed(&outcome),
                    "an account's first fuel is told to the service that bills on this network only",
                    "{from} on {origin}, where {bills} bills"
                );
                assert_eq!(left(&out), [""; 0], "{from} on {origin}");
            }
        });
    }
}

/// (c) WHERE NOBODY BILLS, NOBODY IS ANSWERED. The chain's `transact`
/// names no billing service (the field is null): the refill and the
/// first fuel are refused to every app, the base's `vserver` among them,
/// in words that say that nobody bills.
#[test]
fn where_nobody_bills_nobody_is_answered_and_the_words_say_so() {
    for from in [BILLS, "vserver", "shop"] {
        fresh(move || {
            let mut store = wallet_of_alice();
            let (outcome, out) =
                asked_on_a_chain_that_says(&mut store, names(None), from, from, "refuel", refill());
            assert_eq!(
                failed(&outcome),
                "no service bills on this network: there is no fuel to refill",
                "{from}"
            );
            assert_eq!(left(&out), [""; 0], "{from}");
            let (outcome, out) = asked_on_a_chain_that_says(
                &mut store,
                names(None),
                LANDING,
                from,
                "first_fuel",
                psio::to_pssz(&(1u32,)),
            );
            assert_eq!(
                failed(&outcome),
                "no service bills on this network: there is no first fuel to tell",
                "{from}"
            );
            assert_eq!(left(&out), [""; 0], "{from}");
        });
    }
}

/// (d) A READ THAT FAILED IS NOT THE WORD "NOBODY BILLS", AND NO ACCOUNT
/// IS FALLEN BACK TO. Where the node does not say who bills (it is not
/// reached, it refuses the query, its answer leaves the field out or is
/// no answer), the refill and the first fuel are refused to every app,
/// `vserver` and the account that would have been named among them, in
/// OTHER words than (c)'s: the network did not answer.
#[test]
fn a_read_that_failed_is_refused_in_other_words_than_nobody_bills() {
    for (how, _) in unanswered() {
        for from in [BILLS, "vserver"] {
            fresh(move || {
                let said = || {
                    unanswered()
                        .into_iter()
                        .find(|(name, _)| *name == how)
                        .unwrap()
                        .1
                };
                let mut store = wallet_of_alice();
                let (outcome, out) =
                    asked_on_a_chain_that_says(&mut store, said(), from, from, "refuel", refill());
                let words = failed(&outcome);
                assert!(
                    words.starts_with(
                        "the network did not answer which service bills: fuel is not refilled"
                    ) && !words.contains("no service bills"),
                    "{from}, {how}: {words}"
                );
                assert_eq!(left(&out), [""; 0], "{from}, {how}");
                let (outcome, out) = asked_on_a_chain_that_says(
                    &mut store,
                    said(),
                    LANDING,
                    from,
                    "first_fuel",
                    psio::to_pssz(&(1u32,)),
                );
                let words = failed(&outcome);
                assert!(
                    words.starts_with(
                        "the network did not answer which service bills: an account's first fuel is not told"
                    ) && !words.contains("no service bills"),
                    "{from}, {how}: {words}"
                );
                assert_eq!(left(&out), [""; 0], "{from}, {how}");
            });
        }
    }
}

// ---------------------------------------------------------------------
// AN APP READS ITS OWN DATA WITHOUT ASKING: the addresses its own account
// is a party of, whatever page began the chain of messages.

/// One stored movement of 100.0000 into what `trustee` holds for
/// `beneficiary` under `kind`, as the node answers the oldest of an
/// address.
fn oldest_movement(trustee: &str, beneficiary: &str, kind: u8) -> Vec<u8> {
    psio::to_pssz(
        &format!(
            r#"{{"data":{{"history":{{"edges":[{{"cursor":"6","node":{{"seq":"6","transfer":{{"time":"2026-12-03T10:00:00Z","tokenId":1,"from":{{"trustee":"bob","beneficiary":"bob","kind":0,"tag":"0"}},"to":{{"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0"}},"amount":"5","flags":0,"memo":"before any fuel","by":"bob","waited":null}}}}}},{{"cursor":"7","node":{{"seq":"7","transfer":{{"time":"2026-12-03T10:00:01Z","tokenId":1,"from":{{"trustee":"invite","beneficiary":"alice","kind":16,"tag":"0"}},"to":{{"trustee":"{trustee}","beneficiary":"{beneficiary}","kind":{kind},"tag":"0"}},"amount":"1000000","flags":0,"memo":"","by":"invite","waited":null}}}}}}],"pageInfo":{{"hasPreviousPage":false,"endCursor":"7"}}}},"headBlock":9}}}}"#
        )
        .into_bytes(),
    )
}

/// (a) THE APP OF THE ACCOUNT THE CHAIN NAMES is told the first fuel of
/// the signed-in account ON A CHAIN ANOTHER APP'S PAGE BEGAN (the landing
/// page asks the billing service's app for its card, and that app asks
/// the wallet): the fuel is what that app itself holds for the account,
/// so the read is of its own address. The node is asked who bills, and
/// then for that one address, with the SENDER as its trustee. Whichever
/// account the chain names: `fuel`, or the base's `vserver`.
#[test]
fn the_app_of_the_account_the_chain_names_reads_the_fuel_it_holds_whatever_page_began_the_chain() {
    let kind = tokens_client_plugin::logic::FUEL_KIND;
    for (bills, origin) in [
        (BILLS, LANDING),
        (BILLS, "shop"),
        (BILLS, "tokens"),
        (BILLS, BILLS),
        ("vserver", LANDING),
    ] {
        fresh(move || {
            let mut store = wallet_of_alice();
            let (outcome, out) = asked_on_a_chain_that_says(
                &mut store,
                names(Some(bills)),
                origin,
                bills,
                "first_fuel",
                psio::to_pssz(&(1u32,)),
            );
            assert_eq!(outcome, Outcome::Working, "{bills} on {origin}");
            let asked = asked_the_node(&out, "query").clone();
            let text = query_of(&asked);
            assert!(
                // (The account's history of the token, oldest first, one
                // page: the first entry of it into the fuel the SENDER
                // holds for the account is the answer.)
                text.contains(r#"history(user: "alice", tokenId: 1, first: 100)"#)
                    && !text.contains("address"),
                "{text}"
            );
            assert_eq!(
                the_node_answers(&mut store, &asked, oldest_movement(bills, "alice", kind)),
                Outcome::Ok(psio::to_pssz(&"1000000".to_string())),
                "{bills} on {origin}"
            );
        });
    }
    // A row that is not of the asking app's own address is not told: one
    // another trustee holds (the base's billing service, which bills
    // nobody here, as any other), or one held for another account.
    for (trustee, beneficiary) in [("exchange", "alice"), ("vserver", "alice"), (BILLS, "bob")] {
        fresh(move || {
            let mut store = wallet_of_alice();
            let (_, out) = asked_on_a_chain_that_says(
                &mut store,
                names(Some(BILLS)),
                LANDING,
                BILLS,
                "first_fuel",
                psio::to_pssz(&(1u32,)),
            );
            let asked = asked_the_node(&out, "query").clone();
            assert_eq!(
                the_node_answers(
                    &mut store,
                    &asked,
                    oldest_movement(trustee, beneficiary, kind)
                ),
                Outcome::Ok(psio::to_pssz(&String::new())),
                "a movement into what {trustee} holds for {beneficiary}"
            );
        });
    }
}

/// (b) NOTHING THAT IS NOT AN APP'S PLUGIN IS TOLD IT, AND THE NODE IS
/// NOT ASKED FOR SUCH A CALLER: a view (the billing service's own among
/// them), the broker, the wallet's own plugin. (Another app's plugin is
/// asked about and refused: `vserver_is_refused_on_a_chain_that_names_
/// another_account`.)
#[test]
fn the_first_fuel_is_told_to_no_view() {
    let mut store = wallet_of_alice();
    let its_view = format!("{BILLS}/view");
    for (origin, from) in [
        (BILLS, its_view.as_str()),
        (LANDING, "home/view"),
        ("tokens", VIEW),
        ("tokens", "tokens"),
        (LANDING, HOST),
        ("", ""),
    ] {
        let (outcome, out) = stamped(
            &mut store,
            origin,
            from,
            "first_fuel",
            psio::to_pssz(&(1u32,)),
        );
        assert!(outcome.refused(), "{from} on {origin}: {outcome:?}");
        assert_eq!(left(&out), [""; 0], "{from} on {origin}");
    }
}

/// What the node answers a page of what a trustee holds for alice in
/// token 7: here with rows it would never put there (what the bank holds
/// for her, her own balance), to show that the wallet tells the asking
/// app its own rows whatever it is handed.
fn held_in_token_7() -> Vec<u8> {
    let row = |trustee: &str, kind: u8, amount: &str| {
        format!(
            r#"{{"node":{{"tokenId":7,"trustee":"{trustee}","beneficiary":"alice","kind":{kind},"tag":"0","amount":"{amount}","terms":3,"orders":0,"token":{{"id":7,"precision":2,"flags":0,"issuer":"alice","issued":"1000","retired":"0","maxIssued":"100000","icon":null,"name":"cat"}}}}}}"#
        )
    };
    let rows = format!(
        r#"{{"data":{{"mine":{{"edges":[{},{},{}],"pageInfo":{{"hasNextPage":false}}}},"headBlock":77}}}}"#,
        row("bank", 16, "900"),
        row("shop", 16, "250"),
        row("alice", 0, "5000"),
    );
    psio::to_pssz(&psibase_client_plugin::stamp::Stamped {
        body: rows.into_bytes(),
        block: None,
    })
}

/// (c) THE GENERAL READ: an app's plugin is told what ITS OWN ACCOUNT
/// holds for the signed-in account in one token, with no grant and no
/// question, under any origin. It takes a token and a page and no
/// account: whose rows they are is the broker's stamp. The node is asked
/// for the sender's rows alone, and a row of anybody else's is not told
/// even where the answer has one.
#[test]
fn an_app_is_told_what_it_holds_itself_and_nobody_elses_under_any_origin() {
    for (origin, from) in [
        ("shop", "shop"),
        (LANDING, "shop"),
        ("tokens", "shop"),
        ("bank", "shop"),
        ("shop", "bank"),
    ] {
        fresh(move || {
            let mut store = wallet_of_alice();
            let before = store.clone();
            let (outcome, out) = stamped(
                &mut store,
                origin,
                from,
                "held_by_app",
                psio::to_pssz(&(7u32, page())),
            );
            assert_eq!(outcome, Outcome::Working, "{from} on {origin}");
            assert!(
                !out.iter().any(|e| e.method == "present"),
                "nobody is asked"
            );
            let asked = asked_the_node(&out, "read").clone();
            let text = query_of(&asked);
            assert!(
                text.contains(&format!(
                    r#"mine(user: "alice", tokenId: 7, trustee: "{from}", first: 10)"#
                )),
                "{from} on {origin}: {text}"
            );
            let Outcome::Ok(body) = the_node_answers(&mut store, &asked, held_in_token_7()) else {
                panic!("{from} on {origin}")
            };
            let rows: psibase_client_plugin::Connection<api::Held> =
                psio::from_pssz(&body).unwrap();
            let told: Vec<(&str, &str)> = rows
                .edges
                .iter()
                .map(|e| (e.node.custodian.as_str(), e.node.amount.as_str()))
                .collect();
            let its_own = if from == "shop" { "2.50" } else { "9.00" };
            assert_eq!(told, [(from, its_own)], "{from} on {origin}");
            assert_eq!(store, before, "no grant is written, none was needed");
        });
    }
    // Not a view, not the broker, not the wallet's own plugin: there is
    // no app's account behind those to hold anything.
    let mut store = wallet_of_alice();
    for (origin, from) in [
        ("shop", "shop/view"),
        ("tokens", VIEW),
        ("tokens", "tokens"),
        ("shop", HOST),
        ("", ""),
    ] {
        let (outcome, out) = stamped(
            &mut store,
            origin,
            from,
            "held_by_app",
            psio::to_pssz(&(7u32, page())),
        );
        assert!(outcome.refused(), "{from} on {origin}: {outcome:?}");
        assert_eq!(left(&out), [""; 0], "{from} on {origin}");
    }
}

/// (d) WHAT IS THE PERSON'S OWN IS NOT AN APP'S OWN DATA. An app's plugin
/// on a chain another app's page began is still refused every read of the
/// person's balances, accepted tokens and created tokens, with the
/// person's grant or without it, and everything the wallet shows its own
/// view; the billing service's app as any other.
#[test]
fn a_read_of_the_persons_own_balances_is_still_refused_on_a_chain_another_app_began() {
    let fuel = BILLS;
    let mut store = wallet_of_alice();
    grant(&mut store, "bank");
    grant(&mut store, fuel);
    let before = store.clone();
    let mut reads = private_reads();
    reads.extend([
        ("balances_of_user", psio::to_pssz(&(page(),))),
        ("balance_of_user", psio::to_pssz(&(1u32,))),
        ("sources_of_user", psio::to_pssz(&(1u32,))),
        ("acceptances", psio::to_pssz(&(page(),))),
        ("acceptance", psio::to_pssz(&(1u32,))),
        ("issued_by_user", psio::to_pssz(&(page(),))),
        ("request_read", psio::to_pssz(&())),
        ("my_permission", psio::to_pssz(&(1u32,))),
    ]);
    for (origin, from) in [
        (LANDING, "bank"),
        (LANDING, fuel),
        ("shop", fuel),
        ("tokens", fuel),
    ] {
        for (method, body) in &reads {
            let (outcome, out) = stamped(&mut store, origin, from, method, body.clone());
            let Outcome::NotTheCaller(why) = &outcome else {
                panic!("{method}, {from} on {origin}: {outcome:?}");
            };
            assert!(
                why.starts_with(&format!("{from} may not ")),
                "{method}: {why}"
            );
            assert_eq!(left(&out), [""; 0], "{method}, {from} on {origin}");
            assert_eq!(store, before, "{method}: nothing is written");
        }
    }
}

/// The plugin keeps state of its own for the thread it runs on: a test
/// that needs more than one wallet gives each its own thread.
fn fresh<T: Send>(run: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| match scope.spawn(run).join() {
        Ok(value) => value,
        Err(panic) => std::panic::resume_unwind(panic),
    })
}

// ---------------------------------------------------------------------
// (5) Every method has a class.

/// THE CLASSES, AS THIS TEST HOLDS THEM: what is not the wallet's own
/// view's alone. A method that is in neither list is the own view's.
/// Changing a method's class is a change here too, on purpose.
const FOR_OTHER_APPS: &[&str] = &[
    "card",
    "cancel_request",
    "request_read",
    "acceptance",
    "acceptances",
    "balances_of_user",
    "issued_by_user",
    "balance_of_user",
    "sources_of_user",
    "pay",
    "my_permission",
    "give_up",
    "request_permission",
    "request_payment",
    "accept_into",
    "refuel",
];
/// An app's own data: answered to that app's plugin whatever page began
/// the chain.
const FOR_AN_APPS_OWN_DATA: &[&str] = &["first_fuel", "held_by_app"];
const FOR_ANYONE: &[&str] = &[
    "token",
    "token_stats",
    "find_token",
    "to_units",
    "to_decimal",
];

fn expected(method: &str) -> Caller {
    if method == "login" {
        Caller::Host
    } else if method == "live" {
        // Opened by the wallet's own view or by another app's plugin;
        // what each field then answers is `tests/live_apps.rs`'s to hold.
        Caller::Live
    } else if FOR_OTHER_APPS.contains(&method) {
        Caller::OtherApp
    } else if FOR_AN_APPS_OWN_DATA.contains(&method) {
        Caller::OwnData
    } else if FOR_ANYONE.contains(&method) {
        Caller::Anyone
    } else {
        Caller::OwnView
    }
}

/// A method added to the interface without a class, or a class left for a
/// method that is gone, fails here; so does a class that is not the one
/// this test holds.
#[test]
fn every_method_of_the_interface_states_who_may_call_it() {
    let interface: Vec<&str> = api::api::Tag::METHODS.iter().map(|m| m.name).collect();
    let stated: Vec<&str> = CALLERS.iter().map(|(name, _)| *name).collect();
    for method in &interface {
        assert_eq!(
            stated.iter().filter(|name| *name == method).count(),
            1,
            "{method}: a method of the interface states who may call it, once"
        );
    }
    for method in &stated {
        assert!(
            interface.contains(method),
            "{method} is not a method of the interface"
        );
    }
    for (method, class) in CALLERS {
        assert_eq!(*class, expected(method), "{method}");
    }
    for method in FOR_OTHER_APPS
        .iter()
        .chain(FOR_ANYONE)
        .chain(FOR_AN_APPS_OWN_DATA)
    {
        assert!(interface.contains(method), "{method}");
    }
}

/// THE DISPATCHER HOLDS EVERY METHOD TO ITS CLASS, before the method's
/// arguments are read: each method of the interface, under each pair of
/// stamps, is refused as `not-the-caller` exactly where its class says
/// so. (The arguments here are no arguments: a method that is let
/// through fails on them, or runs if it takes none; either is "not
/// refused for its caller".)
#[test]
fn every_method_is_held_to_its_class_under_every_pair_of_stamps() {
    // (origin, sender) and the classes it is of, beside "anyone".
    let stamps: &[(&str, &str, &[Caller])] = &[
        // The wallet's own view.
        ("tokens", VIEW, &[Caller::OwnView, Caller::Live]),
        // Another app's plugin, for its own page.
        (
            "shop",
            "shop",
            &[Caller::OtherApp, Caller::OwnData, Caller::Live],
        ),
        // A plugin the wallet called while serving its own view.
        ("tokens", "profiles", &[Caller::OwnData, Caller::Live]),
        // A plugin another app's plugin called.
        ("shop", "bank", &[Caller::OwnData, Caller::Live]),
        // The wallet's own plugin.
        ("tokens", "tokens", &[]),
        ("shop", "tokens", &[]),
        // The broker.
        ("tokens", HOST, &[Caller::Host]),
        ("shop", HOST, &[Caller::Host]),
        // What the broker never stamps: a view on a chain another app began,
        // another app's view.
        ("shop", VIEW, &[]),
        ("shop", "shop/view", &[]),
        ("tokens", "shop/view", &[]),
        // No stamps at all.
        ("", "", &[]),
    ];
    let mut refused = 0;
    for info in api::api::Tag::METHODS {
        let method = info.name;
        let class = expected(method);
        for (origin, from, is) in stamps {
            let mut store = wallet_of_alice();
            let (outcome, out) = stamped(&mut store, origin, from, method, Vec::new());
            // THE BROKER'S `cancel` IS NOT THE WALLET'S: a module that
            // answers live queries (contract 6) is told with that word, by
            // the broker alone, that the asker of a request it serves let
            // go (`psibase_client_plugin::live::withdrawn`). The wallet's
            // own `cancel` (a waiting transfer taken back) is never run
            // for it: nothing is sent, and above all no transaction.
            if method == "cancel" && *from == HOST {
                assert!(
                    out.iter().all(|e| e.in_reply_to.is_some()),
                    "the broker's cancel does nothing of the wallet's: {out:?}"
                );
                continue;
            }
            let admitted = class == Caller::Anyone || is.contains(&class);
            assert_eq!(
                !outcome.refused(),
                admitted,
                "{method} ({class:?}), sent by {from:?} on a chain {origin:?} began: {outcome:?}"
            );
            if !admitted {
                refused += 1;
                assert!(
                    out.iter().all(|e| e.in_reply_to.is_some()),
                    "{method}: a refusal does nothing else: {out:?}"
                );
            }
        }
    }
    assert!(refused > 900, "{refused}");
    // A method the interface does not have is nobody's.
    let mut store = wallet_of_alice();
    let (outcome, _) = stamped(&mut store, "tokens", VIEW, "no_such_method", Vec::new());
    assert!(
        matches!(&outcome, Outcome::Failed(said) if said.starts_with("no such method: ")),
        "{outcome:?}"
    );
}

// ---------------------------------------------------------------------
// The same through the real broker: it stamps, the wallet's plugin answers.

mod through_the_broker {
    use super::*;
    use psibase_broker::{Broker, HostCall, ModuleIo};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The wallet's plugin, as a module of the broker.
    struct Wallet;

    impl ModuleIo for Wallet {
        fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
            rt::deliver(envelope.clone(), plugin);
            Ok(played::sent_where_every_name_is_registered(plugin))
        }
    }

    /// A scripted module (another app's plugin, or a view): it records
    /// what it is delivered and sends what the test lined up for it.
    #[derive(Clone, Default)]
    struct Scripted(Rc<RefCell<(Vec<Envelope>, Vec<Envelope>)>>);

    impl ModuleIo for Scripted {
        fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
            let mut script = self.0.borrow_mut();
            script.0.push(envelope.clone());
            let mut out: Vec<Envelope> = script.1.drain(..).collect();
            for e in &mut out {
                e.instance = envelope.instance;
            }
            Ok(out)
        }
    }

    impl Scripted {
        fn seen(&self) -> Vec<Envelope> {
            self.0.borrow().0.clone()
        }
        /// The request of `method` it was last delivered.
        fn asked(&self, method: &str) -> Envelope {
            self.seen()
                .into_iter()
                .rev()
                .find(|e| e.method == method && e.in_reply_to.is_none())
                .unwrap_or_else(|| panic!("no {method} in {:?}", self.seen()))
        }
        /// The reply to its request `request`: ok or the failure's text.
        fn answered(&self, request: u64) -> Option<Result<Vec<u8>, String>> {
            self.seen()
                .into_iter()
                .find(|e| e.in_reply_to == Some(request) && (e.method == OK || e.method == ERROR))
                .map(|e| {
                    if e.method == OK {
                        Ok(e.body)
                    } else {
                        Err(psio::from_pssz::<String>(&e.body).unwrap())
                    }
                })
        }
        fn send_next(&self, envelope: Envelope) {
            self.0.borrow_mut().1.push(envelope);
        }
    }

    fn request(to: &str, method: &str, request: u64, body: Vec<u8>) -> Envelope {
        Envelope {
            to: to.into(),
            method: method.into(),
            request,
            body,
            ..Envelope::default()
        }
    }

    /// Carries messages and plays the host (storage; the subscription's
    /// first answer) until everything waits. What else the host was asked.
    fn run(broker: &mut Broker, store: &mut Store) -> Vec<HostCall> {
        let mut rest = Vec::new();
        for _ in 0..500 {
            let calls = broker.pump();
            if calls.is_empty() {
                return rest;
            }
            for call in calls {
                if call.notification {
                    continue;
                }
                let (method, body) = match call.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&call.body).unwrap();
                        (OK, psio::to_pssz(&store.get(&a.table, &a.key).unwrap()))
                    }
                    "table_scan" => {
                        let a: args::table_scan = psio::from_pssz(&call.body).unwrap();
                        (OK, psio::to_pssz(&store.scan(&a.table, &a.page).unwrap()))
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&call.body).unwrap();
                        (OK, psio::to_pssz(&store.apply(&a.writes).unwrap()))
                    }
                    "subscribe" => {
                        let update = host::Update {
                            block: 40,
                            answer: Some(SNAPSHOT.as_bytes().to_vec()),
                            events: vec![],
                            time: None,
                        };
                        (NEXT, psio::to_pssz(&update))
                    }
                    _ => {
                        rest.push(call);
                        continue;
                    }
                };
                broker.host_reply(call.id, method, body);
            }
        }
        panic!("the modules never came to rest");
    }

    fn asked_of_the_host(calls: &[HostCall]) -> Vec<&str> {
        calls
            .iter()
            .map(|c| c.method.as_str())
            .filter(|m| *m != "sleep")
            .collect()
    }

    /// Alice's broker with the wallet's real plugin, current.
    fn started() -> (Broker, Store) {
        broker::reset();
        played::reset();
        let mut store = Store::default();
        let mut broker = Broker::new("alice", "c0ffee");
        assert!(broker.add_plugin("tokens", Box::new(Wallet)));
        run(&mut broker, &mut store);
        (broker, store)
    }

    /// THE COMBINATION. The wallet's view asks the wallet who an account
    /// is (`profile_of`); the wallet asks profiles' plugin; profiles'
    /// plugin, while it serves that, sends the wallet `send`. The broker
    /// stamps that message: sent by profiles, on a chain tokens' view
    /// began. The wallet
    /// refuses it; no transaction reaches the host (which, for a
    /// transaction of the wallet's own actions on a chain its own view
    /// began, would have signed without a question).
    #[test]
    fn a_plugin_the_wallet_calls_for_its_own_view_cannot_have_the_wallet_send() {
        let (mut broker, mut store) = started();
        let (view, profiles) = (Scripted::default(), Scripted::default());
        assert!(broker.add_plugin("profiles", Box::new(profiles.clone())));
        view.send_next(request(
            "tokens",
            "profile_of",
            1,
            psio::to_pssz(&("bob".to_string(),)),
        ));
        assert!(broker.add_view("tokens", Box::new(view.clone())));
        run(&mut broker, &mut store);
        let quote = profiles.asked("profile");
        assert_eq!(
            (quote.from.as_str(), quote.origin.as_deref()),
            ("tokens", Some("tokens"))
        );
        // Profiles' plugin, serving the wallet's request: first a command...
        profiles.send_next(Envelope {
            on_behalf_of: Some(quote.request),
            ..request("tokens", "send", 71, send_to("mallory"))
        });
        // ...and a read of what the view reads.
        profiles.send_next(Envelope {
            on_behalf_of: Some(quote.request),
            ..request("tokens", "balances", 72, psio::to_pssz(&(page(),)))
        });
        // (A read of what is public is answered, on the same stamps.)
        profiles.send_next(Envelope {
            on_behalf_of: Some(quote.request),
            ..request("tokens", "token", 73, psio::to_pssz(&(1u32,)))
        });
        broker.notify("profiles", "poke", vec![]);
        let before = store.clone();
        let calls = run(&mut broker, &mut store);
        assert_eq!(
            asked_of_the_host(&calls),
            [""; 0],
            "no transaction and nothing else reaches the host"
        );
        assert_eq!(broker.open_transactions(), 0);
        assert_eq!(store, before);
        for request in [71, 72] {
            let said = profiles.answered(request).expect("an answer").unwrap_err();
            assert!(
                said.starts_with(&format!("{}profiles may not ", not_the_caller())),
                "{said}"
            );
        }
        assert!(profiles.answered(73).expect("an answer").is_ok());
    }

    /// The shop's view asks the shop's plugin, which asks the wallet for
    /// what the wallet's own view reads, and gives it a command: refused.
    /// What is meant for it (its own permission) is answered. The bank's
    /// plugin, called by the shop's on the way, is refused that too.
    #[test]
    fn another_apps_plugin_reads_nothing_of_the_views_and_asks_only_for_its_own_page() {
        let (mut broker, mut store) = started();
        let (view, shop, bank) = (
            Scripted::default(),
            Scripted::default(),
            Scripted::default(),
        );
        assert!(broker.add_plugin("shop", Box::new(shop.clone())));
        assert!(broker.add_plugin("bank", Box::new(bank.clone())));
        view.send_next(request("shop", "checkout", 1, vec![]));
        assert!(broker.add_view("shop", Box::new(view.clone())));
        run(&mut broker, &mut store);
        let checkout = shop.asked("checkout");
        let serving = |to: &str, method: &str, id: u64, body: Vec<u8>| Envelope {
            on_behalf_of: Some(checkout.request),
            ..request(to, method, id, body)
        };
        shop.send_next(serving("tokens", "balances", 81, psio::to_pssz(&(page(),))));
        shop.send_next(serving("tokens", "summary", 82, psio::to_pssz(&())));
        shop.send_next(serving("tokens", "send", 83, send_to("mallory")));
        shop.send_next(serving(
            "tokens",
            "my_permission",
            84,
            psio::to_pssz(&(1u32,)),
        ));
        shop.send_next(serving("bank", "collect", 85, vec![]));
        broker.notify("shop", "poke", vec![]);
        let calls = run(&mut broker, &mut store);
        assert_eq!(asked_of_the_host(&calls), [""; 0]);
        for request in [81, 82, 83] {
            let said = shop.answered(request).expect("an answer").unwrap_err();
            assert!(
                said.starts_with(&format!("{}shop may not ", not_the_caller())),
                "{said}"
            );
        }
        assert_eq!(
            shop.answered(84).expect("an answer"),
            Ok(psio::to_pssz(&None::<api::StandingPermission>))
        );
        // The bank's plugin, serving the shop's: sent by bank, on a chain
        // the shop's view began.
        let collect = bank.asked("collect");
        assert_eq!(
            (collect.from.as_str(), collect.origin.as_deref()),
            ("shop", Some("shop"))
        );
        for (id, method, body) in [
            (91, "my_permission", psio::to_pssz(&(1u32,))),
            (92, "request_payment", payment("carol")),
            (93, "request_read", psio::to_pssz(&())),
        ] {
            bank.send_next(Envelope {
                on_behalf_of: Some(collect.request),
                ..request("tokens", method, id, body)
            });
        }
        broker.notify("bank", "poke", vec![]);
        let before = store.clone();
        let calls = run(&mut broker, &mut store);
        assert_eq!(asked_of_the_host(&calls), [""; 0], "nobody is asked");
        assert_eq!(store, before, "nothing is recorded");
        for request in [91, 92, 93] {
            let said = bank.answered(request).expect("an answer").unwrap_err();
            assert!(
                said.starts_with(&format!("{}bank may not ", not_the_caller()))
                    && said.contains("shop"),
                "{said}"
            );
        }
    }
    /// THE LANDING PAGE'S RESOURCES CARD. The landing page's view asks its
    /// plugin, which asks the billing service's plugin for its card; that
    /// plugin, while it serves it, asks the wallet for the account's first
    /// fuel. The broker stamps the message: sent by that app, on a chain
    /// the landing page began. The wallet asks the node who bills (the
    /// chain here names `fuel`), then for the address the SENDER holds,
    /// and answers. On the same chain the same plugin is refused the
    /// person's own balances, and the refill.
    #[test]
    fn the_billing_app_serving_the_landing_page_reads_the_fuel_it_holds_and_nothing_of_the_persons()
    {
        let fuel = BILLS;
        let (mut broker, mut store) = started();
        let (view, landing, resources) = (
            Scripted::default(),
            Scripted::default(),
            Scripted::default(),
        );
        assert!(broker.add_plugin(LANDING, Box::new(landing.clone())));
        assert!(broker.add_plugin(fuel, Box::new(resources.clone())));
        view.send_next(request(LANDING, "cards", 1, vec![]));
        assert!(broker.add_view(LANDING, Box::new(view.clone())));
        run(&mut broker, &mut store);
        let cards = landing.asked("cards");
        landing.send_next(Envelope {
            on_behalf_of: Some(cards.request),
            ..request(fuel, "card", 51, vec![])
        });
        broker.notify(LANDING, "poke", vec![]);
        run(&mut broker, &mut store);
        let card = resources.asked("card");
        assert_eq!(
            (card.from.as_str(), card.origin.as_deref()),
            (LANDING, Some(LANDING))
        );
        let serving = |method: &str, id: u64, body: Vec<u8>| Envelope {
            on_behalf_of: Some(card.request),
            ..request("tokens", method, id, body)
        };
        resources.send_next(serving("first_fuel", 61, psio::to_pssz(&(1u32,))));
        resources.send_next(serving("held_by_app", 62, psio::to_pssz(&(1u32, page()))));
        resources.send_next(serving("balances_of_user", 63, psio::to_pssz(&(page(),))));
        resources.send_next(serving("balance_of_user", 64, psio::to_pssz(&(1u32,))));
        resources.send_next(serving(
            "refuel",
            65,
            psio::to_pssz(&(1u32, "50000".to_string(), "fuel".to_string())),
        ));
        broker.notify(fuel, "poke", vec![]);
        let before = store.clone();
        let calls = run(&mut broker, &mut store);
        // The node is asked who bills (for the first fuel: the refill is
        // refused by who asks, before that) and for the sender's own
        // rows; nobody is shown a question and no transaction is begun.
        assert_eq!(asked_of_the_host(&calls), ["query", "read"]);
        let text = |call: &HostCall| {
            String::from_utf8(
                psio::from_pssz::<args::query>(&call.body)
                    .unwrap()
                    .request
                    .body,
            )
            .unwrap()
        };
        let who = calls.iter().find(|c| c.method == "query").unwrap();
        assert_eq!(text(who), "query { billingService }");
        assert_eq!(broker.open_transactions(), 0);
        assert_eq!(store, before);
        // The chain names the sender: the wallet then asks for the
        // sender's own address, and for nothing else.
        let (reply, body) = names(Some(fuel));
        broker.host_reply(who.id, reply, body);
        let then = run(&mut broker, &mut store);
        assert_eq!(asked_of_the_host(&then), ["query"]);
        let first = then.iter().find(|c| c.method == "query").unwrap();
        assert!(
            text(first).contains(r#"history(user: "alice", tokenId: 1, first: 100)"#),
            "{}",
            text(first)
        );
        let held = calls.iter().find(|c| c.method == "read").unwrap();
        assert!(
            text(held).contains(&format!(
                r#"mine(user: "alice", tokenId: 1, trustee: "{fuel}""#
            )),
            "{}",
            text(held)
        );
        assert_eq!(broker.open_transactions(), 0);
        assert_eq!(store, before);
        broker.host_reply(
            first.id,
            OK,
            oldest_movement(fuel, "alice", tokens_client_plugin::logic::FUEL_KIND),
        );
        run(&mut broker, &mut store);
        assert_eq!(
            resources.answered(61).expect("an answer"),
            Ok(psio::to_pssz(&"1000000".to_string()))
        );
        for request in [63, 64, 65] {
            let said = resources.answered(request).expect("an answer").unwrap_err();
            assert!(
                said.starts_with(&format!("{}{fuel} may not ", not_the_caller()))
                    && said.contains(LANDING),
                "{said}"
            );
        }
    }
}
