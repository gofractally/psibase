//! Who is answered what the user holds and was OFFERED (`free_symbols`):
//! this app's own view, and the wallet's plugin on a request the wallet's
//! own view started. Nobody else, and for nobody else is the node asked.
//! No node and no broker: the host is played here.

use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{Connection, Page};
use symbol_client_plugin::api::FreeSymbol;
use symbol_client_plugin::__dispatcher as plugin;

/// The node's answer: one symbol alice holds, one she was offered.
const ANSWER: &str = r#"{"data":{"freeSymbols":[{"symbol":"cat","nft":7,"offered":false},{"symbol":"gift","nft":9,"offered":true}]}}"#;

struct Asked {
    /// The plugin's answer, or its refusal in words.
    answer: Result<Vec<u8>, String>,
    /// The queries it sent to the node meanwhile.
    queries: Vec<String>,
}

fn start(user: &str) {
    broker::reset();
    broker::login(plugin, user, "symbol", "c0ffee");
    assert!(broker::sent().iter().all(|e| e.to != HOST || e.method != "query"), "nothing is asked of the node at login");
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
    let mut queries = Vec::new();
    for _ in 0..50 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                let answer = if envelope.method == OK { Ok(envelope.body) } else { Err(psio::from_pssz::<String>(&envelope.body).unwrap()) };
                return Asked { answer, queries };
            }
            if envelope.to == HOST && envelope.method == "query" {
                let (query,): (psibase_client_plugin::host::Query,) = psio::from_pssz(&envelope.body).unwrap();
                queries.push(String::from_utf8(query.body).unwrap());
                broker::reply(plugin, envelope.request, OK, psio::to_pssz(&ANSWER.as_bytes().to_vec()));
            }
        }
    }
    panic!("the plugin never answered");
}

fn free_symbols(origin: &str, from: &str, request: u64) -> Asked {
    ask(origin, from, request, "free_symbols", psio::to_pssz(&(Page::first(10),)))
}

fn listed(asked: &Asked) -> Vec<(String, bool)> {
    let page: Connection<FreeSymbol> = psio::from_pssz(asked.answer.as_ref().expect("answered")).unwrap();
    page.edges.into_iter().map(|e| (e.node.symbol, e.node.offered)).collect()
}

#[test]
fn the_symbol_apps_own_view_is_answered() {
    start("alice");
    let asked = free_symbols("symbol", "symbol/view", 1);
    assert_eq!(listed(&asked), [("cat".to_string(), false), ("gift".to_string(), true)]);
    assert_eq!(asked.queries.len(), 1);
    assert!(asked.queries[0].contains(r#"freeSymbols(user: "alice")"#), "{}", asked.queries[0]);
}

#[test]
fn the_wallets_plugin_is_answered_on_a_request_of_the_wallets_own_view() {
    start("alice");
    let asked = free_symbols("tokens2", "tokens2", 1);
    assert_eq!(listed(&asked), [("cat".to_string(), false), ("gift".to_string(), true)]);
}

#[test]
fn another_apps_plugin_is_refused_in_words_and_the_node_is_not_asked() {
    start("alice");
    // Another app's plugin, on its own view's chain; and on a chain this
    // app's own view started (a plugin this one called, calling back).
    for (n, (origin, from)) in [("shop", "shop"), ("symbol", "shop"), ("tokens2", "shop"), ("nft", "nft")].into_iter().enumerate() {
        let asked = free_symbols(origin, from, 1 + n as u64);
        let words = asked.answer.expect_err("refused");
        assert!(words.contains(from) && words.contains("may not read the symbols you hold or were offered"), "{origin} {from}: {words}");
        assert!(asked.queries.is_empty(), "{origin} {from}: the node was asked {:?}", asked.queries);
    }
}

#[test]
fn the_wallets_plugin_is_refused_on_a_request_another_apps_view_started() {
    start("alice");
    let asked = free_symbols("shop", "tokens2", 1);
    let words = asked.answer.expect_err("refused");
    assert!(words.contains("tokens2") && words.contains("a request shop started"), "{words}");
    assert!(asked.queries.is_empty());
}

#[test]
fn the_host_and_the_landing_page_are_refused() {
    start("alice");
    for (n, (origin, from)) in [("", HOST), ("www", "www"), ("www", "www/view")].into_iter().enumerate() {
        let asked = free_symbols(origin, from, 1 + n as u64);
        assert!(asked.answer.is_err(), "{origin} {from}");
        assert!(asked.queries.is_empty(), "{origin} {from}");
    }
}

#[test]
fn the_landing_pages_card_says_how_many_and_no_name() {
    start("alice");
    let asked = ask("www", "www", 1, "card", psio::to_pssz(&()));
    let card: psibase_client_plugin::card::Card = psio::from_pssz(&asked.answer.expect("the landing page gets a card")).unwrap();
    let text = format!("{} {} {}", card.title, card.lines.join(" "), card.notice);
    assert!(text.contains("You hold 2 on no token yet"), "{text}");
    assert!(!text.contains("cat") && !text.contains("gift"), "{text}");
    // And nobody else gets a card.
    assert!(ask("shop", "shop", 2, "card", psio::to_pssz(&())).answer.is_err());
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
