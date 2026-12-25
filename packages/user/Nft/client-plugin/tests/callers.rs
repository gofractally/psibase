//! Who is answered the NFTs offered to the user or by them (`offers`):
//! this app's own view. Nobody else, and for nobody else is the node
//! asked. And AN ACCOUNT IS ITS NUMBER, whichever text says it: the
//! service says an account as the text of its number, the host says who is
//! signed in (and which app calls) by NAME, and for an account whose name
//! is HASHED those are two texts of one account
//! (`psibase_client_plugin::names`). What is the user's, and which app made
//! an NFT, is told by the number.
//!
//! No node and no broker: the host is played here, and it keeps what it
//! was asked.

use nft_client_plugin::__dispatcher as plugin;
use nft_client_plugin::api::Offer;
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Question};
use psibase_client_plugin::names::testing::Played;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{Connection, Page};
use serde_json::json;

const ANSWER: &str = r#"{"data":{"userPending":{"edges":[{"node":{"nftId":9,"credit":{"creditor":"symbol","debitor":"alice"}},"cursor":"AAAB"}],"pageInfo":{"hasNextPage":false,"hasPreviousPage":false}}}}"#;

/// The names of gofractally/psibase#2718's rule: one that is hashed, one
/// that reads back; and another account whose name is hashed.
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
const OTHER_HASHED: &str = "mhcfhrdpw";

fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// An account as the nft service's queries write it: the text of its number.
fn written(name: &str) -> String {
    account(name).to_string()
}

/// What the tests below take of the three names, asked of the names coder
/// (this is about the tests' own names, and says nothing of the plugin).
fn the_names_are_what_the_tests_take_them_for() {
    for name in [HASHED, OTHER_HASHED] {
        assert!(account(name).is_hashed(), "{name} is to be hashed");
        assert!(
            written(name).starts_with('#') && written(name) != name,
            "{name} is written {}",
            written(name)
        );
    }
    assert!(!account(READABLE).is_hashed(), "{READABLE} is to read back");
    assert_eq!(written(READABLE), READABLE);
}

/// What the played host was asked while one request was answered.
#[derive(Default)]
struct Asked {
    /// The queries of the node, as their text.
    queries: Vec<String>,
    /// The questions the user was asked by the client.
    questions: Vec<Question>,
    /// What was added to a transaction another plugin opened.
    added: Vec<(u64, Vec<Action>)>,
    /// Every `account_names`: the numbers, in order.
    named: Vec<Vec<u64>>,
}

/// The node and the user, as the host plays them.
struct Play {
    /// The node's answer to a query, from its text.
    node: Box<dyn Fn(&str) -> String>,
    /// The accounts the node has a row for (their spellings).
    registered: &'static [&'static str],
    /// The choice the user takes of a question.
    choice: u32,
}

/// `method` asked by `from` on a chain a view of `origin` started: the
/// answer or the refusal, and what the host was asked for it.
fn call(
    play: &Play,
    origin: &str,
    from: &str,
    method: &str,
    body: Vec<u8>,
    request: u64,
) -> (Result<Vec<u8>, String>, Asked) {
    let mut names = Played::new();
    for name in play.registered {
        names.register(name);
    }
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
    let mut asked = Asked::default();
    for _ in 0..50 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                let answer = if envelope.method == OK {
                    Ok(envelope.body)
                } else {
                    Err(psio::from_pssz::<String>(&envelope.body).unwrap())
                };
                return (answer, asked);
            }
            if envelope.to != HOST {
                continue;
            }
            let reply = match envelope.method.as_str() {
                "query" => {
                    let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                    let text = String::from_utf8(a.request.body).unwrap();
                    let answer = (play.node)(&text);
                    asked.queries.push(text);
                    Ok(psio::to_pssz(&answer.into_bytes()))
                }
                "ask" => {
                    let a: args::ask = psio::from_pssz(&envelope.body).unwrap();
                    asked.questions.push(a.question);
                    Ok(psio::to_pssz(&play.choice))
                }
                "tx_add" => {
                    let a: args::tx_add = psio::from_pssz(&envelope.body).unwrap();
                    asked.added.push((a.handle, a.actions));
                    Ok(Vec::new())
                }
                "account_names" | "account_of" => {
                    if envelope.method == "account_names" {
                        let a: args::account_names = psio::from_pssz(&envelope.body).unwrap();
                        asked.named.push(a.numbers);
                    }
                    names
                        .host_call("nft", &envelope.method, &envelope.body)
                        .unwrap()
                }
                other => panic!("the plugin asked the host for {other}"),
            };
            match reply {
                Ok(body) => broker::reply(plugin, envelope.request, OK, body),
                Err(why) => broker::reply(plugin, envelope.request, ERROR, psio::to_pssz(&why)),
            }
        }
    }
    panic!("the plugin never answered");
}

/// `offers` asked by `from` on a chain a view of `origin` started: the
/// answer or the refusal, and how often the node was asked.
fn offers(origin: &str, from: &str, request: u64) -> (Result<Vec<u8>, String>, usize) {
    let play = Play {
        node: Box::new(|_| ANSWER.to_string()),
        registered: &[],
        choice: 0,
    };
    let body = psio::to_pssz(&(Page::first(10),));
    let (answer, asked) = call(&play, origin, from, "offers", body, request);
    (answer, asked.queries.len())
}

fn start_as(user: &str) {
    broker::reset();
    broker::login(plugin, user, "nft", "c0ffee");
    broker::sent();
}

fn start() {
    start_as("alice");
}

/// Plays each case on a thread of its own (an instance of the plugin of
/// its own), under the test's name.
fn each<T: Send + 'static>(cases: impl IntoIterator<Item = T>, play: fn(T)) {
    let test = std::thread::current()
        .name()
        .unwrap_or("a case")
        .to_string();
    for case in cases {
        let played = std::thread::Builder::new()
            .name(test.clone())
            .spawn(move || play(case))
            .expect("a thread")
            .join();
        assert!(played.is_ok(), "a case of {test} failed");
    }
}

#[test]
fn the_nft_apps_own_view_is_answered() {
    start();
    let (answer, queries) = offers("nft", "nft/view", 1);
    let page: Connection<Offer> = psio::from_pssz(&answer.expect("answered")).unwrap();
    assert_eq!(page.edges.len(), 1);
    assert!(
        page.edges[0].node.id == 9
            && page.edges[0].node.incoming
            && page.edges[0].node.creditor == "symbol"
    );
    assert_eq!(queries, 1);
}

#[test]
fn any_other_caller_is_refused_in_words_and_the_node_is_not_asked() {
    start();
    for (n, (origin, from)) in [
        // (Another app's view, and its plugin on that view's chain.)
        ("shop", "shop/view"),
        ("shop", "shop"),
        // (Another app's plugin on a chain this app's own view started.)
        ("nft", "shop"),
        ("tokens", "tokens"),
        ("symbol", "symbol"),
        ("", HOST),
        ("www", "www"),
    ]
    .into_iter()
    .enumerate()
    {
        let (answer, queries) = offers(origin, from, 1 + n as u64);
        let words = answer.expect_err("refused");
        assert!(
            words.contains(from)
                && words.contains("may not read the NFTs offered to you or by you"),
            "{origin} {from}: {words}"
        );
        assert_eq!(queries, 0, "{origin} {from}");
    }
}

/// THE FAULT THIS IS THERE TO CATCH: `offers` said an offer was to the user
/// by holding the debitor's TEXT (the text of its number, as the service
/// says it) to the user's NAME (as the host says it). For a user whose
/// name is hashed the two are never the same text, so an NFT that waited
/// for such a user to accept it was listed as one the user had offered.
#[test]
fn an_offer_to_the_user_is_incoming_whichever_text_says_the_user() {
    the_names_are_what_the_tests_take_them_for();
    each([HASHED, READABLE], |user| {
        start_as(user);
        // The service's `userPending` of the user, as the service says it:
        // every account as the text of its number. NFT 9 is on offer TO
        // the user, by an account whose name is hashed too; NFT 5 is on
        // offer BY the user, to bob.
        let play = Play {
            node: Box::new(|text| {
                let user = text
                    .split("user: \"")
                    .nth(1)
                    .and_then(|rest| rest.split('"').next())
                    .expect("the user asked about");
                let me = written(user);
                json!({"data": {"userPending": {
                    "edges": [
                        {"node": {"nftId": 9, "credit": {"creditor": written(OTHER_HASHED), "debitor": me}}, "cursor": "AAAB"},
                        {"node": {"nftId": 5, "credit": {"creditor": me, "debitor": "bob"}}, "cursor": "AAAC"},
                    ],
                    "pageInfo": {"hasNextPage": false, "hasPreviousPage": false},
                }}})
                .to_string()
            }),
            registered: &[HASHED, READABLE, OTHER_HASHED, "bob"],
            choice: 0,
        };
        let body = psio::to_pssz(&(Page::first(10),));
        let (answer, asked) = call(&play, "nft", "nft/view", "offers", body, 1);
        let page: Connection<Offer> = psio::from_pssz(&answer.expect("answered")).unwrap();
        // The offer to the user waits for the user; the other is the user's own.
        assert_eq!(
            page.edges
                .iter()
                .map(|edge| (edge.node.id, edge.node.incoming))
                .collect::<Vec<_>>(),
            [(9, true), (5, false)],
            "signed in as {user}"
        );
        // EACH ACCOUNT IS WORDED BY ITS NAME: the user as the name they
        // are signed in under (nobody is asked for it), the other hashed
        // account as the spelling the host gave, asked once.
        assert_eq!(
            page.edges
                .iter()
                .map(|edge| (edge.node.creditor.as_str(), edge.node.debitor.as_str()))
                .collect::<Vec<_>>(),
            [(OTHER_HASHED, user), (user, "bob")],
            "signed in as {user}"
        );
        assert_eq!(asked.named, [vec![account(OTHER_HASHED).value]]);
        assert_eq!(asked.queries.len(), 1);
    });
}

/// The node's `nftDetails` of an NFT that `issuer` made and alice owns, as
/// the service says it: each account as the text of its number.
fn details_of(issuer: &str) -> String {
    json!({"data": {"nftDetails": {
        "issuer": {"account": written(issuer)},
        "owner": {"account": "alice"},
    }}})
    .to_string()
}

/// THE FAULT THIS IS THERE TO CATCH: `offer` took the calling app for the
/// NFT's issuer by holding the issuer's TEXT (the text of its number) to
/// the app's NAME (as the broker stamps it). An app whose name is hashed
/// was never its own NFTs' issuer by that, and the user was asked about
/// every offer the issuing app itself made.
#[test]
fn the_app_that_made_an_nft_offers_it_unasked_whichever_text_says_the_app() {
    the_names_are_what_the_tests_take_them_for();
    each([OTHER_HASHED, READABLE], |app| {
        start();
        // (NFT 20 is the one `app` made; alice owns it.)
        let play = Play {
            node: Box::new(move |text| {
                assert!(text.contains("nftDetails(nftId: 20)"), "{text}");
                details_of(app)
            }),
            registered: &[OTHER_HASHED, READABLE, "bob", "alice", "shop"],
            choice: 1,
        };
        let offer = psio::to_pssz(&(7u64, 20u32, "bob".to_string(), "yours".to_string()));
        // The app that made the NFT, from its own plugin on its own page:
        // the user is asked nothing, and the action is added.
        let (answer, asked) = call(&play, app, app, "offer", offer.clone(), 1);
        assert_eq!(
            asked
                .questions
                .iter()
                .map(|question| question.title.as_str())
                .collect::<Vec<_>>(),
            Vec::<&str>::new(),
            "the app {app} made the NFT and the user was asked"
        );
        assert_eq!(answer, Ok(vec![]), "the app {app}");
        assert_eq!(asked.added.len(), 1, "the app {app}");
        assert_eq!(asked.added[0].0, 7);
        // ANOTHER app: the user is asked, and here says no. The question
        // says the app that made the NFT BY ITS NAME, not by the text of
        // its number.
        let (answer, asked) = call(&play, "shop", "shop", "offer", offer, 2);
        assert_eq!(asked.questions.len(), 1, "the app shop did not make it");
        let question = &asked.questions[0];
        assert!(
            question.text.contains(&format!("was issued by {app}."))
                && !question.text.contains('#'),
            "{}",
            question.text
        );
        assert!(answer.expect_err("declined").contains("declined"));
        assert!(asked.added.is_empty());
    });
}
