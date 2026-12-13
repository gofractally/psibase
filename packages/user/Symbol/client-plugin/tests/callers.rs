//! Who is answered what the user holds and was OFFERED (`free_symbols`):
//! this app's own view, and the wallet's plugin on a request the wallet's
//! own view started. Nobody else, and for nobody else is the node asked.
//! `assign` says the same one name at a time (it fails for a name the
//! user does not hold): the wallet's plugin only, by the same rule.
//! No node and no broker: the host is played here.

use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{Connection, Page};
use symbol_client_plugin::__dispatcher as plugin;
use symbol_client_plugin::api::FreeSymbol;

/// The node's answer: one symbol alice holds, one she was offered (the
/// service's order: owned first), as a connection.
const ANSWER: &str = r#"{"data":{"freeSymbols":{"edges":[
  {"node":{"symbol":"cat","nft":7,"offered":false},"cursor":"AAAB"},
  {"node":{"symbol":"gift","nft":9,"offered":true},"cursor":"AAAC"}],
  "pageInfo":{"hasNextPage":true,"hasPreviousPage":false}}}}"#;

/// What a chain whose symbol service predates its record of holders answers.
const PREDATES: &str = "the symbol service on this chain was started before it kept who holds which symbol, so its record is incomplete: this needs a chain started with this version";

thread_local! {
    /// What the node answers a query with.
    static NODE: std::cell::RefCell<String> = std::cell::RefCell::new(ANSWER.to_string());
}

fn node_answers(text: &str) {
    NODE.with(|n| *n.borrow_mut() = text.to_string());
}

struct Asked {
    /// The plugin's answer, or its refusal in words.
    answer: Result<Vec<u8>, String>,
    /// The queries it sent to the node meanwhile.
    queries: Vec<String>,
    /// Whatever else it sent meanwhile: to the host, to other plugins.
    others: Vec<String>,
}

fn start(user: &str) {
    node_answers(ANSWER);
    broker::reset();
    broker::login(plugin, user, "symbol", "c0ffee");
    assert!(
        broker::sent()
            .iter()
            .all(|e| e.to != HOST || e.method != "query"),
        "nothing is asked of the node at login"
    );
}

/// `method` asked by `from`, on a chain of requests a view of `origin` started.
fn ask(origin: &str, from: &str, request: u64, method: &str, body: Vec<u8>) -> Asked {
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
    let (mut queries, mut others) = (Vec::new(), Vec::new());
    for _ in 0..50 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                let answer = if envelope.method == OK {
                    Ok(envelope.body)
                } else {
                    Err(psio::from_pssz::<String>(&envelope.body).unwrap())
                };
                return Asked {
                    answer,
                    queries,
                    others,
                };
            }
            if envelope.to == HOST && envelope.method == "query" {
                let (query,): (psibase_client_plugin::host::Query,) =
                    psio::from_pssz(&envelope.body).unwrap();
                queries.push(String::from_utf8(query.body).unwrap());
                broker::reply(
                    plugin,
                    envelope.request,
                    OK,
                    psio::to_pssz(&NODE.with(|n| n.borrow().clone()).into_bytes()),
                );
            } else {
                others.push(format!("{} to {}", envelope.method, envelope.to));
            }
        }
    }
    panic!("the plugin never answered");
}

fn free_symbols(origin: &str, from: &str, request: u64) -> Asked {
    ask(
        origin,
        from,
        request,
        "free_symbols",
        psio::to_pssz(&(Page::first(10),)),
    )
}

fn listed(asked: &Asked) -> Vec<(String, bool)> {
    let page: Connection<FreeSymbol> =
        psio::from_pssz(asked.answer.as_ref().expect("answered")).unwrap();
    page.edges
        .into_iter()
        .map(|e| (e.node.symbol, e.node.offered))
        .collect()
}

#[test]
fn the_symbol_apps_own_view_is_answered() {
    start("alice");
    let asked = free_symbols("symbol", "symbol/view", 1);
    assert_eq!(
        listed(&asked),
        [("cat".to_string(), false), ("gift".to_string(), true)]
    );
    assert_eq!(asked.queries.len(), 1);
    assert!(
        asked.queries[0].contains(r#"freeSymbols(user: "alice", first: 10)"#),
        "{}",
        asked.queries[0]
    );
}

#[test]
fn the_wallets_plugin_is_answered_on_a_request_of_the_wallets_own_view() {
    start("alice");
    let asked = free_symbols("tokens", "tokens", 1);
    assert_eq!(
        listed(&asked),
        [("cat".to_string(), false), ("gift".to_string(), true)]
    );
}

#[test]
fn another_apps_plugin_is_refused_in_words_and_the_node_is_not_asked() {
    start("alice");
    // Another app's plugin, on its own view's chain; and on a chain this
    // app's own view started (a plugin this one called, calling back).
    for (n, (origin, from)) in [
        ("shop", "shop"),
        ("symbol", "shop"),
        ("tokens", "shop"),
        ("nft", "nft"),
    ]
    .into_iter()
    .enumerate()
    {
        let asked = free_symbols(origin, from, 1 + n as u64);
        let words = asked.answer.expect_err("refused");
        assert!(
            words.contains(from)
                && words.contains("may not read the symbols you hold or were offered"),
            "{origin} {from}: {words}"
        );
        assert!(
            asked.queries.is_empty(),
            "{origin} {from}: the node was asked {:?}",
            asked.queries
        );
    }
}

#[test]
fn the_wallets_plugin_is_refused_on_a_request_another_apps_view_started() {
    start("alice");
    let asked = free_symbols("shop", "tokens", 1);
    let words = asked.answer.expect_err("refused");
    assert!(
        words.contains("tokens") && words.contains("a request shop started"),
        "{words}"
    );
    assert!(asked.queries.is_empty());
}

#[test]
fn the_host_and_the_landing_page_are_refused() {
    start("alice");
    for (n, (origin, from)) in [("", HOST), ("www", "www"), ("www", "www/view")]
        .into_iter()
        .enumerate()
    {
        let asked = free_symbols(origin, from, 1 + n as u64);
        assert!(asked.answer.is_err(), "{origin} {from}");
        assert!(asked.queries.is_empty(), "{origin} {from}");
    }
}

#[test]
fn the_landing_pages_card_says_how_many_and_no_name() {
    start("alice");
    let asked = ask("www", "www", 1, "card", psio::to_pssz(&()));
    let card: psibase_client_plugin::card::Card =
        psio::from_pssz(&asked.answer.expect("the landing page gets a card")).unwrap();
    let text = format!("{} {} {}", card.title, card.lines.join(" "), card.notice);
    assert!(text.contains("You hold 2+ on no token yet"), "{text}");
    assert!(!text.contains("cat") && !text.contains("gift"), "{text}");
    // And nobody else gets a card.
    assert!(ask("shop", "shop", 2, "card", psio::to_pssz(&()))
        .answer
        .is_err());
}

#[test]
fn signed_out_the_own_view_gets_an_empty_list_and_the_node_is_not_asked() {
    start("");
    let asked = free_symbols("symbol", "symbol/view", 1);
    assert!(listed(&asked).is_empty());
    assert!(asked.queries.is_empty());
}

#[test]
fn what_is_public_stays_for_anybody() {
    start("alice");
    // `assigned` reads which symbol is on a token: anybody's to ask. (The
    // node's answer here is not one of `assigned`, so the plugin fails
    // AFTER asking: that it asked is the point.)
    let asked = ask("shop", "shop", 1, "assigned", psio::to_pssz(&(7u32,)));
    assert_eq!(asked.queries.len(), 1, "{:?}", asked.answer);
    assert!(asked.queries[0].contains("assigned(tokenId: 7)"));
}

/// Everything the plugin sent while it was asked, its answer apart: the
/// queries to the node and what it asked of other plugins and the host.
fn sent_on(asked: &Asked) -> Vec<String> {
    asked.queries.iter().chain(&asked.others).cloned().collect()
}

fn assign(origin: &str, from: &str, request: u64, name: &str) -> Asked {
    ask(
        origin,
        from,
        request,
        "assign",
        psio::to_pssz(&(5u64, 3u32, name.to_string())),
    )
}

#[test]
fn assign_is_refused_to_another_apps_plugin_before_anything_is_read_or_sent() {
    start("alice");
    // A name alice holds, one she was offered, one she never had, and one
    // that is no symbol at all: the same words, and nothing asked of
    // anybody, whoever started the chain of requests.
    let mut request = 0;
    for (origin, from) in [
        ("shop", "shop"),
        ("symbol", "shop"),
        ("tokens", "shop"),
        ("nft", "nft"),
        ("shop", "tokens"),
        ("symbol", "tokens"),
    ] {
        let mut words = Vec::new();
        for name in ["cat", "gift", "zebra", "x1"] {
            request += 1;
            let asked = assign(origin, from, request, name);
            assert!(
                sent_on(&asked).is_empty(),
                "{origin} {from} {name}: the plugin sent {:?}",
                sent_on(&asked)
            );
            words.push(asked.answer.expect_err("refused"));
        }
        assert!(
            words[0].contains(from)
                && words[0].contains("may not put a symbol of yours on a token"),
            "{origin} {from}: {}",
            words[0]
        );
        assert!(
            words.iter().all(|w| w == &words[0]),
            "{origin} {from}: the refusal depends on the name: {words:?}"
        );
        assert!(
            !words[0].contains("cat") && !words[0].contains("do not hold"),
            "{}",
            words[0]
        );
    }
}

#[test]
fn assign_is_refused_to_views_the_host_and_the_landing_page() {
    start("alice");
    for (n, (origin, from)) in [
        ("symbol", "symbol/view"),
        ("tokens", "tokens/view"),
        ("", HOST),
        ("www", "www"),
        ("www", "www/view"),
    ]
    .into_iter()
    .enumerate()
    {
        let asked = assign(origin, from, 1 + n as u64, "cat");
        assert!(
            sent_on(&asked).is_empty(),
            "{origin} {from}: the plugin sent {:?}",
            sent_on(&asked)
        );
        assert!(
            asked
                .answer
                .expect_err("refused")
                .contains("may not put a symbol of yours on a token"),
            "{origin} {from}"
        );
    }
}

#[test]
fn assign_is_refused_signed_out_in_the_same_words() {
    start("");
    let asked = assign("shop", "shop", 1, "cat");
    assert!(sent_on(&asked).is_empty(), "{:?}", sent_on(&asked));
    let words = asked.answer.expect_err("refused");
    assert!(
        words.contains("may not put a symbol of yours on a token")
            && !words.contains("not-signed-in"),
        "{words}"
    );
}

#[test]
fn the_wallets_plugin_assigns_on_a_request_of_the_wallets_own_view() {
    start("alice");
    // A name she does not hold: the wallet is told so (after the node was
    // asked for that one symbol, by its key).
    node_answers(r#"{"data":{"freeSymbol":null}}"#);
    let asked = assign("tokens", "tokens", 1, "zebra");
    assert_eq!(asked.queries.len(), 1);
    assert!(
        asked.queries[0].contains(r#"freeSymbol(user: "alice", symbol: "zebra")"#),
        "{}",
        asked.queries[0]
    );
    assert!(asked
        .answer
        .expect_err("not hers")
        .contains("you do not hold the symbol zebra"));

    // One she holds: the plugin goes on to the nft app's plugin, which is
    // to offer the symbol's NFT (7) to the symbol service in the wallet's
    // transaction (5).
    start("alice");
    node_answers(r#"{"data":{"freeSymbol":{"symbol":"cat","nft":7,"offered":false}}}"#);
    let envelope = Envelope {
        instance: rt::instance(),
        request: 1,
        from: "tokens".to_string(),
        origin: Some("tokens".to_string()),
        method: "assign".to_string(),
        body: psio::to_pssz(&(5u64, 3u32, "cat".to_string())),
        ..Envelope::default()
    };
    rt::deliver(envelope, plugin);
    let mut offered = None;
    for _ in 0..50 {
        for envelope in broker::sent() {
            assert!(
                envelope.in_reply_to != Some(1),
                "answered before the nft plugin was: {}",
                envelope.method
            );
            if envelope.to == HOST && envelope.method == "query" {
                broker::reply(
                    plugin,
                    envelope.request,
                    OK,
                    psio::to_pssz(&NODE.with(|n| n.borrow().clone()).into_bytes()),
                );
            } else if envelope.to == "nft" {
                offered = Some(envelope);
            }
        }
        if offered.is_some() {
            break;
        }
    }
    let offered = offered.expect("the nft app's plugin was asked");
    assert_eq!(offered.method, "offer");
    let (tx, nft, to, _memo): (u64, u32, String, String) = psio::from_pssz(&offered.body).unwrap();
    assert_eq!((tx, nft, to.as_str()), (5, 7, "symbol"));
}

#[test]
fn the_page_asked_for_is_the_page_asked_of_the_service_in_the_services_order() {
    start("alice");
    let page = Page {
        first: Some(2),
        after: Some("AAAC".to_string()),
        ..Page::default()
    };
    let asked = ask(
        "symbol",
        "symbol/view",
        1,
        "free_symbols",
        psio::to_pssz(&(page,)),
    );
    assert!(
        asked.queries[0].contains(r#"freeSymbols(user: "alice", first: 2, after: "AAAC")"#),
        "{}",
        asked.queries[0]
    );
    // Nothing is sorted or cut here: the service's rows, its cursors, its word on what follows.
    let got: Connection<FreeSymbol> = psio::from_pssz(&asked.answer.unwrap()).unwrap();
    assert_eq!(
        got.edges
            .iter()
            .map(|e| (e.node.symbol.as_str(), e.cursor.as_str()))
            .collect::<Vec<_>>(),
        [("cat", "AAAB"), ("gift", "AAAC")]
    );
    assert!(got.page_info.has_next_page && !got.page_info.has_previous_page);
    assert_eq!(
        (
            got.page_info.start_cursor.as_str(),
            got.page_info.end_cursor.as_str()
        ),
        ("AAAB", "AAAC")
    );
    // A page is at most 100 whatever is asked; the last ones go through as `last` / `before`.
    let page = Page {
        last: Some(500),
        before: Some("AAAB".to_string()),
        ..Page::default()
    };
    let asked = ask(
        "symbol",
        "symbol/view",
        2,
        "free_symbols",
        psio::to_pssz(&(page,)),
    );
    assert!(
        asked.queries[0].contains(r#"freeSymbols(user: "alice", last: 100, before: "AAAB")"#),
        "{}",
        asked.queries[0]
    );
    // What no answer handed out is not a cursor, and reaches no query.
    let page = Page {
        first: Some(2),
        after: Some("x\") { quote".to_string()),
        ..Page::default()
    };
    let asked = ask(
        "symbol",
        "symbol/view",
        3,
        "free_symbols",
        psio::to_pssz(&(page,)),
    );
    assert!(asked.answer.unwrap_err().contains("not a cursor") && asked.queries.is_empty());
}

#[test]
fn a_chain_that_predates_the_record_is_a_failure_in_the_services_words_not_an_empty_list() {
    start("alice");
    node_answers(&format!(
        r#"{{"data":null,"errors":[{{"message":"{PREDATES}","locations":[{{"line":1,"column":9}}],"path":["freeSymbols"]}}]}}"#
    ));
    let asked = free_symbols("symbol", "symbol/view", 1);
    assert_eq!(
        asked.answer.expect_err("a failure, not an empty list"),
        PREDATES
    );
    // The wallet's plugin is told the same; and `assign`, which reads one row.
    assert_eq!(
        free_symbols("tokens", "tokens", 2).answer.unwrap_err(),
        PREDATES
    );
    node_answers(&format!(
        r#"{{"data":null,"errors":[{{"message":"{PREDATES}"}}]}}"#
    ));
    let asked = ask(
        "tokens",
        "tokens",
        3,
        "assign",
        psio::to_pssz(&(1u64, 7u32, "gift".to_string())),
    );
    assert_eq!(asked.answer.unwrap_err(), PREDATES);
    // The landing page's card stays a card: the line about them is left out.
    let card: psibase_client_plugin::card::Card = psio::from_pssz(
        &ask("www", "www", 5, "card", psio::to_pssz(&()))
            .answer
            .expect("a card"),
    )
    .unwrap();
    assert!(
        card.title == "Symbols" && !card.lines.join(" ").contains("You hold"),
        "{:?}",
        card.lines
    );
    // An error beside data is a failure too.
    node_answers(&format!(
        r#"{{"data":{{"freeSymbols":{{"edges":[],"pageInfo":{{"hasNextPage":false,"hasPreviousPage":false}}}}}},"errors":[{{"message":"{PREDATES}"}}]}}"#
    ));
    assert_eq!(
        free_symbols("symbol", "symbol/view", 6).answer.unwrap_err(),
        PREDATES
    );
}

#[test]
fn assign_reads_the_one_symbol_by_its_key_not_from_a_list() {
    start("alice");
    node_answers(r#"{"data":{"freeSymbol":null}}"#);
    let asked = ask(
        "tokens",
        "tokens",
        1,
        "assign",
        psio::to_pssz(&(1u64, 7u32, "GIFT".to_string())),
    );
    assert_eq!(asked.queries.len(), 1);
    assert!(
        asked.queries[0].contains(r#"freeSymbol(user: "alice", symbol: "gift")"#)
            && !asked.queries[0].contains("freeSymbols"),
        "{}",
        asked.queries[0]
    );
    assert!(asked
        .answer
        .unwrap_err()
        .contains("you do not hold the symbol gift"));
}

/// The requests the plugin makes of the nft app's plugin while the wallet
/// has it assign `name`: each is answered, until the plugin sends
/// something that is neither a query nor one of them.
fn asked_of_nft_while_assigning(name: &str) -> Vec<(String, u64, u32)> {
    let envelope = Envelope {
        instance: rt::instance(),
        request: 1,
        from: "tokens".to_string(),
        origin: Some("tokens".to_string()),
        method: "assign".to_string(),
        body: psio::to_pssz(&(5u64, 3u32, name.to_string())),
        ..Envelope::default()
    };
    rt::deliver(envelope, plugin);
    let mut asked = Vec::new();
    for _ in 0..50 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(1) {
                panic!(
                    "answered before the symbol's NFT was offered on: {} {:?}",
                    envelope.method,
                    psio::from_pssz::<String>(&envelope.body)
                );
            }
            if envelope.to == HOST && envelope.method == "query" {
                let (query,): (psibase_client_plugin::host::Query,) =
                    psio::from_pssz(&envelope.body).unwrap();
                let query = String::from_utf8(query.body).unwrap();
                assert!(
                    query.contains("freeSymbol(") && !query.contains("freeSymbols"),
                    "{query}"
                );
                broker::reply(
                    plugin,
                    envelope.request,
                    OK,
                    psio::to_pssz(&NODE.with(|n| n.borrow().clone()).into_bytes()),
                );
            } else if envelope.to == "nft" && envelope.method == "accept" {
                let (tx, nft, _memo): (u64, u32, String) = psio::from_pssz(&envelope.body).unwrap();
                asked.push((envelope.method.clone(), tx, nft));
                broker::reply(plugin, envelope.request, OK, Vec::new());
            } else if envelope.to == "nft" && envelope.method == "offer" {
                let (tx, nft, to, _memo): (u64, u32, String, String) =
                    psio::from_pssz(&envelope.body).unwrap();
                assert_eq!(to, "symbol");
                asked.push((envelope.method.clone(), tx, nft));
                return asked;
            }
        }
    }
    asked
}

#[test]
fn an_offered_symbol_that_no_page_of_the_list_would_have_shown_is_assigned_by_its_key() {
    // The list is not read at all: a symbol on a later page of it (here:
    // one the node would answer for by its key only) is found, accepted
    // first because it is on offer, then offered on to the symbol service.
    start("alice");
    node_answers(r#"{"data":{"freeSymbol":{"symbol":"late","nft":212,"offered":true}}}"#);
    assert_eq!(
        asked_of_nft_while_assigning("late"),
        [
            ("accept".to_string(), 5, 212),
            ("offer".to_string(), 5, 212)
        ]
    );
    // One she owns already is not accepted again.
    start("alice");
    node_answers(r#"{"data":{"freeSymbol":{"symbol":"late","nft":212,"offered":false}}}"#);
    assert_eq!(
        asked_of_nft_while_assigning("late"),
        [("offer".to_string(), 5, 212)]
    );
}

#[test]
fn a_chain_that_predates_the_record_still_refuses_another_app_before_anything_is_read() {
    // The caller rule comes first on such a chain too: another app's
    // plugin hears the refusal, never the service's sentence (which would
    // be an answer of the node's it had no business to cause).
    start("alice");
    node_answers(&format!(
        r#"{{"data":null,"errors":[{{"message":"{PREDATES}"}}]}}"#
    ));
    let asked = ask(
        "shop",
        "shop",
        1,
        "assign",
        psio::to_pssz(&(5u64, 3u32, "gift".to_string())),
    );
    assert!(
        asked.queries.is_empty() && asked.others.is_empty(),
        "{:?} {:?}",
        asked.queries,
        asked.others
    );
    assert!(asked
        .answer
        .unwrap_err()
        .contains("may not put a symbol of yours on a token"));
    let asked = free_symbols("shop", "shop", 2);
    assert!(asked.queries.is_empty(), "{:?}", asked.queries);
    assert!(asked
        .answer
        .unwrap_err()
        .contains("may not read the symbols you hold or were offered"));
}
