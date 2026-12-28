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
use psibase_client_plugin::Page;
use psio::interface::Interface;
use tokens_client_plugin::__dispatcher as plugin;
use tokens_client_plugin::api;
use tokens_client_plugin::callers::{Caller, CALLERS};

const VIEW: &str = "tokens/view";
/// The landing page's app, the dock: the one other app the wallet answers
/// its card to. (Written out here, not read from the library: a change of
/// the library's name for it alone fails these tests.)
const LANDING: &str = "home";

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
                    (OK, psio::to_pssz(&store.get(&a.table, &a.key)))
                }
                "table_range" => {
                    let a: args::table_range = psio::from_pssz(&e.body).unwrap();
                    (OK, psio::to_pssz(&store.range(&a.table, &a.page).unwrap()))
                }
                "table_apply" => {
                    let a: args::table_apply = psio::from_pssz(&e.body).unwrap();
                    (OK, psio::to_pssz(&store.apply(&a.writes)))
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
    assert_eq!(actions[0].method, "transfer");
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
        9u64,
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
        ("accept_into", psio::to_pssz(&(9u64, 7u32, String::new()))),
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
        9u64,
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

/// THE RESOURCE APP's plugin has the wallet add a refill to a transaction,
/// for its own page (and on the host's request to it, whose chain is its
/// own); no other app does, nor the resource app's plugin on a chain
/// another app began: a refill moves the person's funds.
#[test]
fn a_refill_is_the_resource_apps_plugin_for_its_own_page() {
    let fuel = tokens_client_plugin::logic::RESOURCE_APP;
    let refill = || psio::to_pssz(&(9u64, 1u32, "50000".to_string(), "fuel".to_string()));
    let mut store = wallet_of_alice();
    let (outcome, out) = stamped(&mut store, fuel, fuel, "refuel", refill());
    // The wallet's own transfer, into the caller's transaction (the host
    // of this test does not answer it: the call waits there).
    assert_eq!((outcome, left(&out)), (Outcome::Working, vec!["tx_add"]));
    let mut store = fresh(wallet_of_alice);
    for (origin, from) in [
        ("shop", "shop"),
        ("shop", fuel),
        ("tokens", fuel),
        (LANDING, fuel),
    ] {
        let (outcome, out) = stamped(&mut store, origin, from, "refuel", refill());
        assert!(
            outcome.refused()
                || matches!(&outcome, Outcome::Failed(said) if from != fuel && said.contains("resource app only")),
            "refuel, {from} on {origin}: {outcome:?}"
        );
        assert_eq!(left(&out), [""; 0], "refuel, {from} on {origin}");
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

/// (a) THE RESOURCE APP's plugin is told the first fuel of the signed-in
/// account ON A CHAIN ANOTHER APP'S PAGE BEGAN (the landing page asks the
/// resource app for its card, and the resource app asks the wallet): the
/// fuel is what the resource app itself holds for the account, so the
/// read is of its own address. The node is asked for that one address,
/// with the SENDER as its trustee.
#[test]
fn the_resource_app_reads_the_fuel_it_holds_whatever_page_began_the_chain() {
    let fuel = tokens_client_plugin::logic::RESOURCE_APP;
    let kind = tokens_client_plugin::logic::FUEL_KIND;
    for origin in [LANDING, "shop", "tokens", fuel] {
        fresh(move || {
            let mut store = wallet_of_alice();
            let (outcome, out) = stamped(
                &mut store,
                origin,
                fuel,
                "first_fuel",
                psio::to_pssz(&(1u32,)),
            );
            assert_eq!(outcome, Outcome::Working, "{fuel} on {origin}");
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
                the_node_answers(&mut store, &asked, oldest_movement(fuel, "alice", kind)),
                Outcome::Ok(psio::to_pssz(&"1000000".to_string())),
                "{fuel} on {origin}"
            );
        });
    }
    // A row that is not of the asking app's own address is not told: one
    // another trustee holds, or one held for another account.
    for (trustee, beneficiary) in [("exchange", "alice"), (fuel, "bob")] {
        fresh(move || {
            let mut store = wallet_of_alice();
            let (_, out) = stamped(
                &mut store,
                LANDING,
                fuel,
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

/// (b) UNDER THE SAME STAMPS ANOTHER APP IS NOT TOLD IT: the fuel is the
/// resource app's to read, and nothing is asked of the node for anybody
/// else. Nor is anything that is not a plugin: a view, the broker, the
/// wallet's own plugin. And the refill, which moves the person's funds,
/// stays with the resource app's own page.
#[test]
fn the_first_fuel_is_told_to_no_other_app_and_no_view() {
    let fuel = tokens_client_plugin::logic::RESOURCE_APP;
    let mut store = wallet_of_alice();
    for (origin, from) in [
        (LANDING, "shop"),
        ("shop", "shop"),
        (LANDING, LANDING),
        (fuel, "shop"),
    ] {
        let (outcome, out) = stamped(
            &mut store,
            origin,
            from,
            "first_fuel",
            psio::to_pssz(&(1u32,)),
        );
        assert!(
            matches!(&outcome, Outcome::Failed(said) if said.contains("resource app only")),
            "{from} on {origin}: {outcome:?}"
        );
        assert_eq!(left(&out), [""; 0], "{from} on {origin}");
    }
    let its_view = format!("{fuel}/view");
    for (origin, from) in [
        (fuel, its_view.as_str()),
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

/// The number of a transfer made at `TRANSFERS_AT` (seconds), the `n`th
/// of its block: a transfer's number has its block's time as its high half.
fn transfer_number(n: u64) -> u64 {
    (TRANSFERS_AT << 32) | n
}

const TRANSFERS_AT: u64 = 1_797_000_000;

/// A page of alice's history as the node answers it, newest first: seven
/// entries of token 1, of which the shop is a party of three and the bank
/// of two.
/// - 9: alice deposits 2.5 with the shop (the shop is the trustee of the
///   address the funds went to), with data;
/// - 8: alice takes 99 out of what the bank holds for her;
/// - 7: alice pays bob (no app is a party);
/// - 6: an entry that is no transfer;
/// - 5: alice accepts what bob sent her, which had waited, INTO what the
///   shop holds for her: bob's words to alice are beside it;
/// - 4: alice accepts a payout the shop sent her, which had waited: the
///   shop's own words are beside it;
/// - 3: alice sends the bank 4, and it waits for the bank to accept (the
///   bank is the BENEFICIARY of the address the funds went to).
///
/// `more`: older entries remain; the service read as far as entry 3.
fn a_page_of_alices_history(more: bool) -> Vec<u8> {
    let place = |trustee: &str, beneficiary: &str, kind: u8, tag: u64| {
        format!(
            r#"{{"trustee":"{trustee}","beneficiary":"{beneficiary}","kind":{kind},"tag":"{tag}"}}"#
        )
    };
    let own = |account: &str| place(account, account, 0, 0);
    #[allow(clippy::too_many_arguments)]
    let entry = |n: u64,
                 from: String,
                 to: String,
                 amount: u64,
                 flags: u8,
                 memo: &str,
                 by: &str,
                 data: &[u8],
                 waited: &str| {
        let seq = transfer_number(n);
        // (The data as the node's text door writes it: the list of the
        // bytes' numbers.)
        let data = serde_json::json!(data);
        format!(
            r#"{{"cursor":"{seq}","node":{{"seq":"{seq}","transfer":{{"time":"2026-12-11T00:00:00Z","tokenId":1,"from":{from},"to":{to},"amount":"{amount}","flags":{flags},"memo":"{memo}","by":"{by}","data":{data},"waited":{waited}}}}}}}"#
        )
    };
    let no_transfer = format!(
        r#"{{"cursor":"{0}","node":{{"seq":"{0}","transfer":null}}}}"#,
        transfer_number(6)
    );
    let edges = [
        entry(
            9,
            own("alice"),
            place("shop", "alice", 16, 5),
            25_000,
            1,
            "deposit",
            "alice",
            &[0x0a, 0x1f],
            "null",
        ),
        entry(
            8,
            place("bank", "alice", 16, 0),
            own("alice"),
            990_000,
            0,
            "take-out",
            "bank",
            &[],
            "null",
        ),
        entry(
            7,
            own("alice"),
            own("bob"),
            30_000,
            0,
            "lunch",
            "alice",
            &[],
            "null",
        ),
        no_transfer,
        entry(
            5,
            place("bob", "alice", 1, transfer_number(1)),
            place("shop", "alice", 16, 5),
            10_000,
            0,
            "",
            "alice",
            &[],
            r#"{"memo":"for the cat"}"#,
        ),
        entry(
            4,
            place("shop", "alice", 1, transfer_number(0)),
            own("alice"),
            70_000,
            0,
            "",
            "alice",
            &[],
            r#"{"memo":"payout 7"}"#,
        ),
        entry(
            3,
            own("alice"),
            place("alice", "bank", 1, transfer_number(3)),
            40_000,
            2,
            "to the bank",
            "alice",
            &[0xff],
            "null",
        ),
    ];
    psio::to_pssz(
        &format!(
            r#"{{"data":{{"history":{{"edges":[{}],"pageInfo":{{"hasPreviousPage":{more},"endCursor":"{}"}}}},"headBlock":77}}}}"#,
            edges.join(","),
            transfer_number(3)
        )
        .into_bytes(),
    )
}

fn at(trustee: &str, beneficiary: &str, kind: u8, tag: u64) -> api::Address {
    api::Address {
        trustee: trustee.to_string(),
        beneficiary: beneficiary.to_string(),
        kind,
        tag,
        name: String::new(),
    }
}

/// What each of the two apps is told of [`a_page_of_alices_history`]:
/// its own transfers, each as the log holds it.
fn its_transfers(app: &str) -> Vec<api::AppTransfer> {
    let own = |account: &str| at(account, account, 0, 0);
    let line =
        |n: u64, from: api::Address, to: api::Address, units: u64, amount: &str| api::AppTransfer {
            seq: transfer_number(n),
            time: TRANSFERS_AT as u32,
            token_id: 1,
            from,
            to,
            units,
            amount: amount.to_string(),
            by: "alice".to_string(),
            ..api::AppTransfer::default()
        };
    match app {
        "shop" => vec![
            api::AppTransfer {
                flags: 1,
                memo: "deposit".to_string(),
                data: vec![0x0a, 0x1f],
                ..line(
                    9,
                    own("alice"),
                    at("shop", "alice", 16, 5),
                    25_000,
                    "2.5000",
                )
            },
            // (What bob said to alice is not the shop's to be told: the
            // shop is no party of the address the funds waited at.)
            line(
                5,
                at("bob", "alice", 1, transfer_number(1)),
                at("shop", "alice", 16, 5),
                10_000,
                "1.0000",
            ),
            api::AppTransfer {
                sent_memo: "payout 7".to_string(),
                ..line(
                    4,
                    at("shop", "alice", 1, transfer_number(0)),
                    own("alice"),
                    70_000,
                    "7.0000",
                )
            },
        ],
        "bank" => vec![
            api::AppTransfer {
                memo: "take-out".to_string(),
                by: "bank".to_string(),
                ..line(
                    8,
                    at("bank", "alice", 16, 0),
                    own("alice"),
                    990_000,
                    "99.0000",
                )
            },
            api::AppTransfer {
                flags: 2,
                memo: "to the bank".to_string(),
                data: vec![0xff],
                ..line(
                    3,
                    own("alice"),
                    at("alice", "bank", 1, transfer_number(3)),
                    40_000,
                    "4.0000",
                )
            },
        ],
        _ => vec![],
    }
}

/// (c2) AN APP'S OWN TRANSFERS: an app's plugin is told the signed-in
/// account's transfers that app took part in, with no grant and no
/// question, under any origin. The call takes a token and a page and no
/// account: whose transfers they are is the broker's stamp. The node is
/// asked for a page of the account's history, and of it the app is told
/// exactly the transfers its own account is a party of (the trustee or
/// the beneficiary of either address), each as the log holds it: nothing
/// of the account's transfers with anybody else, no entry that is no
/// transfer, and the words of a transfer that waited only where the app
/// is a party of the address it waited at.
///
/// The faults this catches: the app taken from anything but the stamp; a
/// transfer of the person's with somebody else told to an app; a party
/// matched on the trustee alone; a sender's words told to an app that
/// only received what had waited; the data's bytes lost or left as text;
/// the page going on from the last entry TOLD where the service read
/// further (entries between would be read twice, or the list would never
/// end); a grant written or the person asked.
#[test]
fn an_app_is_told_the_transfers_it_took_part_in_and_nobody_elses_under_any_origin() {
    for (origin, from) in [
        ("shop", "shop"),
        ("www", "shop"),
        ("tokens", "shop"),
        ("bank", "shop"),
        ("shop", "bank"),
    ] {
        for more in [true, false] {
            fresh(move || {
                let mut store = wallet_of_alice();
                let before = store.clone();
                let (outcome, out) = stamped(
                    &mut store,
                    origin,
                    from,
                    "transfers_with_app",
                    psio::to_pssz(&(0u32, page())),
                );
                assert_eq!(outcome, Outcome::Working, "{from} on {origin}");
                assert!(
                    !out.iter().any(|e| e.method == "present"),
                    "nobody is asked"
                );
                let asked = asked_the_node(&out, "query").clone();
                let text = query_of(&asked);
                assert!(
                    // (The account's history, newest first, with the data
                    // each transfer carried; the app is no part of what
                    // is asked: the service's list takes no filter.)
                    text.contains(r#"history(user: "alice", last: 10)"#)
                        && text.contains(" data ")
                        && !text.contains(from),
                    "{from} on {origin}: {text}"
                );
                let Outcome::Ok(body) =
                    the_node_answers(&mut store, &asked, a_page_of_alices_history(more))
                else {
                    panic!("{from} on {origin}")
                };
                let told: psibase_client_plugin::Connection<api::AppTransfer> =
                    psio::from_pssz(&body).unwrap();
                let its_own = its_transfers(from);
                assert_eq!(
                    told.edges
                        .iter()
                        .map(|e| e.node.clone())
                        .collect::<Vec<_>>(),
                    its_own,
                    "{from} on {origin}"
                );
                // An entry's cursor is its number, in decimal digits.
                for edge in &told.edges {
                    assert_eq!(edge.cursor, edge.node.seq.to_string());
                }
                // Where older entries remain the page goes on from the
                // last entry the service READ (entry 3, which is not the
                // shop's); where none do, it ends with its own last entry.
                let last_read = transfer_number(3).to_string();
                let last_told = its_own.last().unwrap().seq.to_string();
                assert_eq!(
                    (
                        told.page_info.has_next_page,
                        told.page_info.end_cursor.as_str(),
                        told.page_info.has_previous_page,
                    ),
                    (
                        more,
                        if more { &last_read } else { &last_told }.as_str(),
                        false
                    ),
                    "{from} on {origin}"
                );
                assert_eq!(told.block, 77, "the block the page was read at");
                assert_eq!(store, before, "no grant is written, none was needed");
            });
        }
    }
    // Not a view, not the broker, not the wallet's own plugin: there is
    // no app's account behind those to be a party of anything.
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
            "transfers_with_app",
            psio::to_pssz(&(0u32, page())),
        );
        assert!(outcome.refused(), "{from} on {origin}: {outcome:?}");
        assert_eq!(left(&out), [""; 0], "{from} on {origin}");
    }
}

/// THE PAGE AN APP ASKS: of one token where it names one, after an entry
/// where it gives that entry's number (the number an earlier answer ended
/// with), and from the newest back only. An app that is a party of
/// nothing on a page is told an empty page that still says where the
/// history goes on.
///
/// The faults this catches: the token or the cursor not reaching the
/// node's query; a cursor that is not a number put into a query; a page
/// asked backward answered as if it were the first; an empty page that
/// ends the list though older entries remain.
#[test]
fn an_apps_page_of_transfers_is_of_the_token_and_after_the_entry_it_names() {
    let after = transfer_number(3).to_string();
    fresh({
        let after = after.clone();
        move || {
            let mut store = wallet_of_alice();
            let (outcome, out) = stamped(
                &mut store,
                "www",
                "exchange",
                "transfers_with_app",
                psio::to_pssz(&(1u32, Page::after(25, after.clone()))),
            );
            assert_eq!(outcome, Outcome::Working);
            let asked = asked_the_node(&out, "query").clone();
            let text = query_of(&asked);
            assert!(
                text.contains(&format!(
                    r#"history(user: "alice", last: 25, tokenId: 1, before: "{after}")"#
                )),
                "{text}"
            );
            // The exchange is a party of nothing on this page.
            let Outcome::Ok(body) =
                the_node_answers(&mut store, &asked, a_page_of_alices_history(true))
            else {
                panic!("answered")
            };
            let told: psibase_client_plugin::Connection<api::AppTransfer> =
                psio::from_pssz(&body).unwrap();
            assert_eq!(told.edges.len(), 0);
            assert_eq!(
                (
                    told.page_info.has_next_page,
                    told.page_info.end_cursor.as_str(),
                    told.page_info.has_previous_page,
                ),
                (true, transfer_number(3).to_string().as_str(), true)
            );
        }
    });
    // Nothing is asked of the node for a page it cannot be asked.
    for (page, why) in [
        (Page::last(10), "from the newest back"),
        (Page::before(10, after.clone()), "from the newest back"),
        (Page::after(10, "shop"), "shop"),
        (Page::after(10, "1; DROP"), "1; DROP"),
    ] {
        let mut store = wallet_of_alice();
        let (outcome, out) = stamped(
            &mut store,
            "shop",
            "shop",
            "transfers_with_app",
            psio::to_pssz(&(0u32, page.clone())),
        );
        assert!(
            matches!(&outcome, Outcome::Failed(said) if said.contains(why)),
            "{page:?}: {outcome:?}"
        );
        assert_eq!(left(&out), [""; 0], "{page:?}");
    }
}

/// A TOKEN THE WALLET DOES NOT HOLD: the decimal text of an amount needs
/// the token's places, which the wallet's tables have only for the tokens
/// they mention. For a transfer of the app's in another token the node is
/// asked that token's details, once; for a transfer that is not the
/// app's, nothing is asked.
///
/// The faults this catches: the amount of such a transfer written with no
/// places (25.00 told as 2500); the details of every token of the page
/// read, whoever's the transfers are.
#[test]
fn the_places_of_a_token_the_wallet_does_not_hold_are_read_for_the_apps_own_transfers_alone() {
    let gold_to = |trustee: &str| {
        let seq = transfer_number(2);
        psio::to_pssz(
            &format!(
                r#"{{"data":{{"history":{{"edges":[{{"cursor":"{seq}","node":{{"seq":"{seq}","transfer":{{"time":"2026-12-11T00:00:00Z","tokenId":9,"from":{{"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0"}},"to":{{"trustee":"{trustee}","beneficiary":"alice","kind":16,"tag":"0"}},"amount":"2500","flags":0,"memo":"gold","by":"alice","data":[],"waited":null}}}}}}],"pageInfo":{{"hasPreviousPage":false,"endCursor":"{seq}"}}}},"headBlock":77}}}}"#
            )
            .into_bytes(),
        )
    };
    // The shop's own transfer of token 9: its details are asked.
    fresh(move || {
        let mut store = wallet_of_alice();
        let (_, out) = stamped(
            &mut store,
            "shop",
            "shop",
            "transfers_with_app",
            psio::to_pssz(&(0u32, page())),
        );
        let asked = asked_the_node(&out, "query").clone();
        broker::reply(plugin, asked.request, OK, gold_to("shop"));
        let out = serve(&mut store);
        assert_eq!(outcome_in(&out), Outcome::Working);
        let details = asked_the_node(&out, "query").clone();
        assert!(
            query_of(&details).contains("token(tokenId: 9)"),
            "{}",
            query_of(&details)
        );
        let gold = r#"{"data":{"token":{"id":9,"precision":2,"flags":0,"issuer":"carol","issued":"0","retired":"0","maxIssued":"100000","icon":null,"name":"gold"}}}"#;
        let Outcome::Ok(body) = the_node_answers(
            &mut store,
            &details,
            psio::to_pssz(&gold.as_bytes().to_vec()),
        ) else {
            panic!("answered")
        };
        let told: psibase_client_plugin::Connection<api::AppTransfer> =
            psio::from_pssz(&body).unwrap();
        assert_eq!(
            told.edges
                .iter()
                .map(|e| (e.node.token_id, e.node.units, e.node.amount.as_str()))
                .collect::<Vec<_>>(),
            [(9, 2500, "25.00")]
        );
    });
    // The bank's transfer of token 9 is not the shop's: answered at once,
    // empty, with nothing more read.
    fresh(move || {
        let mut store = wallet_of_alice();
        let (_, out) = stamped(
            &mut store,
            "shop",
            "shop",
            "transfers_with_app",
            psio::to_pssz(&(0u32, page())),
        );
        let asked = asked_the_node(&out, "query").clone();
        broker::reply(plugin, asked.request, OK, gold_to("bank"));
        let out = serve(&mut store);
        let Outcome::Ok(body) = outcome_in(&out) else {
            panic!("answered at once: {:?}", left(&out))
        };
        assert_eq!(left(&out), [""; 0]);
        let told: psibase_client_plugin::Connection<api::AppTransfer> =
            psio::from_pssz(&body).unwrap();
        assert_eq!(told.edges.len(), 0);
    });
}

/// (d) WHAT IS THE PERSON'S OWN IS NOT AN APP'S OWN DATA. An app's plugin
/// on a chain another app's page began is still refused every read of the
/// person's balances, accepted tokens and created tokens, with the
/// person's grant or without it, and everything the wallet shows its own
/// view; the resource app as any other.
#[test]
fn a_read_of_the_persons_own_balances_is_still_refused_on_a_chain_another_app_began() {
    let fuel = tokens_client_plugin::logic::RESOURCE_APP;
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
const FOR_AN_APPS_OWN_DATA: &[&str] = &["first_fuel", "held_by_app", "transfers_with_app"];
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
            // answers live queries (contract 2) is told with that word, by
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
                        (OK, psio::to_pssz(&store.get(&a.table, &a.key)))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&call.body).unwrap();
                        (OK, psio::to_pssz(&store.range(&a.table, &a.page).unwrap()))
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&call.body).unwrap();
                        (OK, psio::to_pssz(&store.apply(&a.writes)))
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
    /// plugin, which asks the resource app's plugin for its card; that
    /// plugin, while it serves it, asks the wallet for the account's first fuel. The broker
    /// stamps the message: sent by the resource app, on a chain the
    /// landing page began. The wallet asks the node for the address the
    /// SENDER holds, and answers. On the same chain the same plugin is
    /// refused the person's own balances, and the refill.
    #[test]
    fn the_resource_app_serving_the_landing_page_reads_the_fuel_it_holds_and_nothing_of_the_persons(
    ) {
        let fuel = tokens_client_plugin::logic::RESOURCE_APP;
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
            psio::to_pssz(&(9u64, 1u32, "50000".to_string(), "fuel".to_string())),
        ));
        broker.notify(fuel, "poke", vec![]);
        let before = store.clone();
        let calls = run(&mut broker, &mut store);
        // The node is asked twice, each time for the sender's own rows;
        // nobody is shown a question and no transaction is begun.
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
        let first = calls.iter().find(|c| c.method == "query").unwrap();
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
