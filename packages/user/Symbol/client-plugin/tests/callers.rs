//! Who is answered what the user holds and was OFFERED (`free_symbols`):
//! this app's own view, and the wallet's plugin on a request the wallet's
//! own view started. Nobody else, and for nobody else is the node asked.
//! `assign` says the same one name at a time (it fails for a name the
//! user does not hold): the wallet's plugin only, by the same rule.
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
    /// Whatever else it sent meanwhile: to the host, to other plugins.
    others: Vec<String>,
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
    let (mut queries, mut others) = (Vec::new(), Vec::new());
    for _ in 0..50 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                let answer = if envelope.method == OK { Ok(envelope.body) } else { Err(psio::from_pssz::<String>(&envelope.body).unwrap()) };
                return Asked { answer, queries, others };
            }
            if envelope.to == HOST && envelope.method == "query" {
                let (query,): (psibase_client_plugin::host::Query,) = psio::from_pssz(&envelope.body).unwrap();
                queries.push(String::from_utf8(query.body).unwrap());
                broker::reply(plugin, envelope.request, OK, psio::to_pssz(&ANSWER.as_bytes().to_vec()));
            } else {
                others.push(format!("{} to {}", envelope.method, envelope.to));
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

/// Everything the plugin sent while it was asked, its answer apart: the
/// queries to the node and what it asked of other plugins and the host.
fn sent_on(asked: &Asked) -> Vec<String> {
    asked.queries.iter().chain(&asked.others).cloned().collect()
}

fn assign(origin: &str, from: &str, request: u64, name: &str) -> Asked {
    ask(origin, from, request, "assign", psio::to_pssz(&(5u64, 3u32, name.to_string())))
}

#[test]
fn assign_is_refused_to_another_apps_plugin_before_anything_is_read_or_sent() {
    start("alice");
    // A name alice holds, one she was offered, one she never had, and one
    // that is no symbol at all: the same words, and nothing asked of
    // anybody, whoever started the chain of requests.
    let mut request = 0;
    for (origin, from) in [("shop", "shop"), ("symbol", "shop"), ("tokens2", "shop"), ("nft", "nft"), ("shop", "tokens2"), ("symbol", "tokens2")] {
        let mut words = Vec::new();
        for name in ["cat", "gift", "zebra", "x1"] {
            request += 1;
            let asked = assign(origin, from, request, name);
            assert!(sent_on(&asked).is_empty(), "{origin} {from} {name}: the plugin sent {:?}", sent_on(&asked));
            words.push(asked.answer.expect_err("refused"));
        }
        assert!(words[0].contains(from) && words[0].contains("may not put a symbol of yours on a token"), "{origin} {from}: {}", words[0]);
        assert!(words.iter().all(|w| w == &words[0]), "{origin} {from}: the refusal depends on the name: {words:?}");
        assert!(!words[0].contains("cat") && !words[0].contains("do not hold"), "{}", words[0]);
    }
}

#[test]
fn assign_is_refused_to_views_the_host_and_the_landing_page() {
    start("alice");
    for (n, (origin, from)) in [("symbol", "symbol/view"), ("tokens2", "tokens2/view"), ("", HOST), ("www", "www"), ("www", "www/view")].into_iter().enumerate() {
        let asked = assign(origin, from, 1 + n as u64, "cat");
        assert!(sent_on(&asked).is_empty(), "{origin} {from}: the plugin sent {:?}", sent_on(&asked));
        assert!(asked.answer.expect_err("refused").contains("may not put a symbol of yours on a token"), "{origin} {from}");
    }
}

#[test]
fn assign_is_refused_signed_out_in_the_same_words() {
    start("");
    let asked = assign("shop", "shop", 1, "cat");
    assert!(sent_on(&asked).is_empty(), "{:?}", sent_on(&asked));
    let words = asked.answer.expect_err("refused");
    assert!(words.contains("may not put a symbol of yours on a token") && !words.contains("not-signed-in"), "{words}");
}

#[test]
fn the_wallets_plugin_assigns_on_a_request_of_the_wallets_own_view() {
    start("alice");
    // A name she does not hold: the wallet is told so (after the node was asked).
    let asked = assign("tokens2", "tokens2", 1, "zebra");
    assert_eq!(asked.queries.len(), 1);
    assert!(asked.queries[0].contains(r#"freeSymbols(user: "alice")"#), "{}", asked.queries[0]);
    assert!(asked.answer.expect_err("not hers").contains("you do not hold the symbol zebra"));

    // One she holds: the plugin goes on to the nft app's plugin, which is
    // to offer the symbol's NFT (7) to the symbol service in the wallet's
    // transaction (5).
    start("alice");
    let envelope = Envelope {
        instance: rt::instance(),
        request: 1,
        from: "tokens2".to_string(),
        origin: Some("tokens2".to_string()),
        method: "assign".to_string(),
        body: psio::to_pssz(&(5u64, 3u32, "cat".to_string())),
        ..Envelope::default()
    };
    rt::deliver(envelope, plugin);
    let mut offered = None;
    for _ in 0..50 {
        for envelope in broker::sent() {
            assert!(envelope.in_reply_to != Some(1), "answered before the nft plugin was: {}", envelope.method);
            if envelope.to == HOST && envelope.method == "query" {
                broker::reply(plugin, envelope.request, OK, psio::to_pssz(&ANSWER.as_bytes().to_vec()));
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
