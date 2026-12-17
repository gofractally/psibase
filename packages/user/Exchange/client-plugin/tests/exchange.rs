//! The client plugin without a node and without a host: the broker's
//! messages are delivered by hand (`rt::testing`), the host's answers are
//! scripted, and what the plugin sends is read back.

use exchange_client_plugin::__dispatcher as plugin;
use exchange_client_plugin::api;
use psibase_client_plugin::envelope::{Envelope, HOST, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::{Connection, Page};

const VIEW: &str = "exchange/view";

const MARKET: &str = r#"{"id":"7","baseLot":"10000","quoteTick":"1","x":"100000000","y":"650000000","k":"65000000000000000","lpSupply":"1000","vaultBase":"0","vaultQuote":"0","debtBase":"0","debtQuote":"0","lendingBase":"0","lendingQuote":"0","maturity":"1800000000","marginEnabled":false,"legacyUnsupported":false,"baseFunded":true,"quoteFunded":true,"baseToken":{"id":2,"precision":8,"issuer":"btc-issuer"},"quoteToken":{"id":3,"precision":4,"issuer":"usd-issuer"}}"#;

fn side(levels: &[(u64, u64)], more: bool) -> String {
    let edges: Vec<String> = levels
        .iter()
        .map(|(price, outgoing)| format!(r#"{{"cursor":"{price}","node":{{"price":"{price}","outgoing":"{outgoing}","active":true}}}}"#))
        .collect();
    format!(
        r#"{{"edges":[{}],"pageInfo":{{"hasNextPage":{more},"hasPreviousPage":false}}}}"#,
        edges.join(",")
    )
}

/// HOW THE WALLET'S STAND-IN CALLS A TOKEN (its `TokenInfo::label`, which
/// the exchange shows as given); none: the wallet has no record of it.
fn called(token: u32) -> Option<&'static str> {
    [
        (2, "BTC"),
        (3, "USD"),
        (4, "B4"),
        (5, "Q5"),
        (7, "OWN"),
        (9, "OLD"),
        (15, "ABC"),
    ]
    .iter()
    .find(|(id, _)| *id == token)
    .map(|(_, label)| *label)
}

/// THE STAND-IN FOR THE WALLET'S PLUGIN, answering as the tokens client
/// plugin's read grant does (Tokens/APP-READ-GRANT.md): what it answers
/// this plugin about the signed-in user. `grant`: `off` (it does not know
/// the questions: every test that says nothing), `none` (no grant: every
/// read fails `not-granted: …`), `granted`. `on_request`: what
/// `request_read` answers once the user decided (`granted`, `refused`);
/// empty: not decided, the failure `needs-user`.
#[derive(Clone, Default)]
struct Wallet {
    grant: &'static str,
    on_request: &'static str,
    /// Token -> the user's balance in units (of a token of 4 decimals).
    balances: Vec<(u32, u64)>,
    /// Token -> `accepted` or `rejected`.
    tokens: Vec<(u32, &'static str)>,
    /// The most rows of one page of its lists (0: a hundred).
    page_rows: usize,
    /// The questions it was asked, in order.
    asked: Vec<String>,
}

thread_local! {
    static WALLET: std::cell::RefCell<Wallet> = std::cell::RefCell::new(Wallet::default());
}

fn wallet(set: impl FnOnce(&mut Wallet)) {
    WALLET.with(|w| set(&mut w.borrow_mut()));
}

/// What the wallet answers a read made without the grant, and
/// `request_read` before the user decided: its own words.
const NOT_GRANTED: &str = "not-granted: you have not let exchange read your balances and accepted tokens: it asks with request_read";
const NEEDS_USER: &str = "needs-user: tokens tokens-17: exchange asks to read, on this device: your balances; which tokens you have accepted or rejected: that is yours to decide, in tokens";

/// One page of a list of the wallet's, as a connection: the cursor of a
/// row is its place in the list.
fn page_of<T: Clone>(rows: &[T], e: &Envelope, most: usize) -> Connection<T> {
    use psibase_client_plugin::{Edge, PageInfo};
    let page = psio::from_pssz::<(Page,)>(&e.body).unwrap().0;
    let size = (page.first.expect("the lists are read from the front") as usize)
        .min(if most == 0 { 100 } else { most });
    let from = page
        .after
        .map_or(0, |cursor| cursor.parse::<usize>().unwrap() + 1);
    let edges: Vec<Edge<T>> = rows
        .iter()
        .enumerate()
        .skip(from)
        .take(size)
        .map(|(at, row)| Edge {
            node: row.clone(),
            cursor: at.to_string(),
        })
        .collect();
    let page_info = PageInfo {
        has_next_page: from + edges.len() < rows.len(),
        has_previous_page: from > 0,
        start_cursor: edges.first().map_or(String::new(), |e| e.cursor.clone()),
        end_cursor: edges.last().map_or(String::new(), |e| e.cursor.clone()),
    };
    Connection {
        edges,
        page_info,
        block: 40,
    }
}

fn wallet_answers(e: &Envelope) {
    use exchange_client_plugin::grant::{OwnBalance, TokenState};
    use psibase_client_plugin::envelope::ERROR;
    let w = WALLET.with(|w| {
        w.borrow_mut().asked.push(e.method.clone());
        w.borrow().clone()
    });
    let fail =
        |words: &str| broker::reply(plugin, e.request, ERROR, psio::to_pssz(&words.to_string()));
    // How a token is called is answered to anybody, whatever the grant.
    if e.method == "token" {
        let id = psio::from_pssz::<(u32,)>(&e.body).unwrap().0;
        let info = called(id).map(|label| tokens_client_api::TokenInfo {
            id,
            label: label.to_string(),
            ..Default::default()
        });
        return broker::reply(plugin, e.request, OK, psio::to_pssz(&info));
    }
    match (w.grant, e.method.as_str()) {
        ("" | "off", _) => fail("no such method"),
        (_, "request_read") if w.on_request.is_empty() => fail(NEEDS_USER),
        (_, "request_read") => {
            if w.on_request == "granted" {
                wallet(|w| w.grant = "granted");
            }
            broker::reply(
                plugin,
                e.request,
                OK,
                psio::to_pssz(&w.on_request.to_string()),
            )
        }
        ("none", _) => fail(NOT_GRANTED),
        (_, "balances_of_user") => {
            let rows: Vec<OwnBalance> = w
                .balances
                .iter()
                .map(|(token, units)| OwnBalance {
                    token_id: *token,
                    label: format!("t{token}"),
                    precision: 4,
                    balance: format!("{}.{:04}", units / 10_000, units % 10_000),
                })
                .collect();
            broker::reply(
                plugin,
                e.request,
                OK,
                psio::to_pssz(&page_of(&rows, e, w.page_rows)),
            )
        }
        (_, "acceptances") => {
            let rows: Vec<TokenState> = w
                .tokens
                .iter()
                .map(|(token, state)| TokenState {
                    token_id: *token,
                    state: state.to_string(),
                })
                .collect();
            broker::reply(
                plugin,
                e.request,
                OK,
                psio::to_pssz(&page_of(&rows, e, w.page_rows)),
            )
        }
        (_, "acceptance") => {
            let token = psio::from_pssz::<(u32,)>(&e.body).unwrap().0;
            let state = w
                .tokens
                .iter()
                .find(|(t, _)| *t == token)
                .map_or("none", |(_, s)| s);
            broker::reply(plugin, e.request, OK, psio::to_pssz(&state.to_string()))
        }
        (_, other) => fail(&format!("the wallet's stand-in is not asked {other}")),
    }
}

thread_local! {
    /// Every message the plugin sent to anybody but the wallet's plugin
    /// and its own views, since the last `start`: what leaves for the
    /// host (and through it the node).
    static LEFT: std::cell::RefCell<Vec<Envelope>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// What the plugin sent, without the runtime's own word to the host that
/// the plugin's state changed; the wallet's stand-in has answered what it
/// was asked.
fn sent() -> Vec<Envelope> {
    // (Nor the subscription an opened market starts: the tests of following
    // a market look for it themselves.)
    // (Nor the wait for a silence and the word of a new head block: the
    // test of the news looks for those itself.)
    let mut all = Vec::new();
    loop {
        let mut asked = false;
        for e in broker::sent() {
            if e.to == "tokens" && e.in_reply_to.is_none() {
                wallet_answers(&e);
                asked = true;
            } else {
                if e.to != VIEWS && e.in_reply_to.is_none() {
                    LEFT.with(|l| l.borrow_mut().push(e.clone()));
                }
                all.push(e);
            }
        }
        if !asked {
            break;
        }
    }
    all.into_iter()
        .filter(|e| {
            !(e.to == HOST
                && (e.method == "card_changed" || e.method == "subscribe" || e.method == "sleep"))
        })
        .filter(|e| !(e.to == VIEWS && e.method == "head_changed"))
        .collect()
}

/// The one read the plugin has out: its request and its query text.
fn the_read(sent: &[Envelope]) -> (u64, String) {
    let read = sent
        .iter()
        .find(|e| e.to == HOST && e.method == "read")
        .unwrap_or_else(|| panic!("no read in {sent:?}"));
    (
        read.request,
        String::from_utf8(
            psio::from_pssz::<args::read>(&read.body)
                .unwrap()
                .request
                .body,
        )
        .unwrap(),
    )
}

/// Answers a read with `data`, as of `block`.
fn answer(request: u64, data: String, block: u32) -> Vec<Envelope> {
    let stamped = Stamped {
        body: format!(r#"{{"data":{data}}}"#).into_bytes(),
        block: Some(Stamp {
            number: block,
            id: format!("id{block}"),
        }),
    };
    broker::reply(plugin, request, OK, psio::to_pssz(&stamped));
    sent()
}

fn ask(request: u64, method: &str, args: Vec<u8>) -> Vec<Envelope> {
    broker::request(plugin, VIEW, request, method, args);
    sent()
}

fn reply_to<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
    sent: &[Envelope],
    request: u64,
) -> Result<T, String> {
    let reply = sent
        .iter()
        .find(|e| e.in_reply_to == Some(request))
        .unwrap_or_else(|| panic!("no reply to {request} in {sent:?}"));
    if reply.method != OK {
        return Err(psio::from_pssz::<String>(&reply.body).unwrap());
    }
    Ok(psio::from_pssz::<T>(&reply.body).unwrap())
}

fn events_of(sent: &[Envelope]) -> Vec<&str> {
    sent.iter()
        .filter(|e| e.to == VIEWS)
        .map(|e| e.method.as_str())
        .collect()
}

fn start(user: &str) {
    broker::reset();
    wallet(|w| *w = Wallet::default());
    broker::login(plugin, user, "exchange", "c0ffee");
    assert!(
        sent().is_empty(),
        "nothing is asked of anybody until a view asks"
    );
}

/// Opens market 7 with the given sides, read at `block`.
fn open(bids: &[(u64, u64)], asks: &[(u64, u64)], more_bids: bool, block: u32) -> api::Market {
    let out = ask(1, "open", psio::to_pssz(&(7u64,)));
    let (request, query) = the_read(&out);
    assert!(
        query.contains(r#"market(id:7)"#)
            && query.contains("bids: book")
            && query.contains("asks: book"),
        "one query, one block: {query}"
    );
    let out = answer(
        request,
        format!(
            r#"{{"market":{MARKET},"bids":{},"asks":{}}}"#,
            side(bids, more_bids),
            side(asks, false)
        ),
        block,
    );
    assert_eq!(events_of(&out), ["market_changed", "book_changed"]);
    reply_to(&out, 1).unwrap()
}

#[test]
fn a_view_enters_with_one_read_the_list_and_the_open_market() {
    start("alice");
    // No market named: the first there is, which is number 1.
    let out = ask(1, "enter", psio::to_pssz(&(0u64, Page::first(100))));
    let (request, query) = the_read(&out);
    assert!(
        query.contains("markets(first:100)")
            && query.contains("market(id:1)")
            && query.contains("bids: book(market:1")
            && query.contains("asks: book(market:1"),
        "one query: {query}"
    );
    assert_eq!(
        out.iter()
            .filter(|e| e.to == HOST && e.method == "read")
            .count(),
        1
    );
    // No market yet: the (empty) list, nothing opened, nothing said.
    let none = r#"{"edges":[],"pageInfo":{"hasNextPage":false,"hasPreviousPage":false}}"#;
    let out = answer(
        request,
        format!(r#"{{"markets":{none},"market":null,"bids":{none},"asks":{none}}}"#),
        39,
    );
    let entered: api::Entered = reply_to(&out, 1).unwrap();
    assert!(
        entered.markets.edges.is_empty() && entered.opened.is_none() && events_of(&out).is_empty()
    );
    // A market named: the list and that market, opened as `open` opens it.
    let out = ask(2, "enter", psio::to_pssz(&(7u64, Page::first(100))));
    let (request, query) = the_read(&out);
    assert!(
        query.contains("market(id:7)") && query.contains("bids: book(market:7"),
        "{query}"
    );
    let list = format!(
        r#"{{"edges":[{{"cursor":"7","node":{MARKET}}}],"pageInfo":{{"hasNextPage":false,"hasPreviousPage":false}}}}"#
    );
    let out = answer(
        request,
        format!(
            r#"{{"markets":{list},"market":{MARKET},"bids":{},"asks":{}}}"#,
            side(&[(64_990, 194_970)], false),
            side(&[(65_010, 25_000)], false)
        ),
        40,
    );
    assert_eq!(events_of(&out), ["market_changed", "book_changed"]);
    let entered: api::Entered = reply_to(&out, 2).unwrap();
    assert_eq!(
        entered.markets.nodes().map(|m| m.id).collect::<Vec<_>>(),
        [7]
    );
    let market = entered.opened.expect("the market is open");
    assert_eq!(
        (market.id, market.block, market.spread.is_empty()),
        (7, 40, false)
    );
    // Its book is held: a side is answered without another read.
    let out = ask(3, "book", psio::to_pssz(&(7u64, true, Page::first(10))));
    assert!(!out.iter().any(|e| e.to == HOST && e.method == "read"));
    assert_eq!(
        reply_to::<Connection<api::Level>>(&out, 3)
            .unwrap()
            .edges
            .len(),
        1
    );
    // Only from the list's start.
    let out = ask(
        4,
        "enter",
        psio::to_pssz(&(7u64, Page::after(100, "7".to_string()))),
    );
    assert!(reply_to::<api::Entered>(&out, 4)
        .unwrap_err()
        .contains("list's start"));
}

#[test]
fn a_market_is_opened_with_both_sides_of_its_book_at_one_block() {
    start("");
    let market = open(
        &[(64_990, 194_970), (64_900, 649_000)],
        &[(65_010, 25_000)],
        false,
        40,
    );
    assert_eq!(
        (market.pair.as_str(), market.price.as_str(), market.block),
        ("BTC/USD", "65,000", 40)
    );
    assert_eq!(
        (market.spread.as_str(), market.spread_percent.as_str()),
        ("20", "0.0307%")
    );
    // The book is answered from what is held: no read.
    let out = ask(2, "book", psio::to_pssz(&(7u64, true, Page::first(10))));
    assert!(out.iter().all(|e| e.to != HOST), "{out:?}");
    let bids: Connection<api::Level> = reply_to(&out, 2).unwrap();
    assert_eq!(bids.block, 40);
    assert_eq!(
        bids.nodes()
            .map(|l| (
                l.price.as_str(),
                l.size_text.as_str(),
                l.total_base_text.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            ("64,990", "0.0003", "0.0003"),
            ("64,900", "0.001", "0.0013")
        ]
    );
    assert!(!bids.page_info.has_next_page);
    // A page after a row of it.
    let out = ask(
        3,
        "book",
        psio::to_pssz(&(7u64, true, Page::after(10, "64990"))),
    );
    let rest: Connection<api::Level> = reply_to(&out, 3).unwrap();
    assert_eq!(
        rest.nodes().map(|l| l.price_ticks).collect::<Vec<_>>(),
        [64_900]
    );
    assert!(rest.page_info.has_previous_page);
    // The summary and the card say what is held, without a read.
    let out = ask(4, "summary", psio::to_pssz(&()));
    let summary: api::Summary = reply_to(&out, 4).unwrap();
    assert_eq!(
        (
            summary.market,
            summary.block,
            summary.live,
            summary.user.as_str()
        ),
        (7, 40, false, "")
    );
    let out = ask(5, "card", psio::to_pssz(&()));
    assert!(out.iter().all(|e| e.to != HOST));
    let card: psibase_client_plugin::card::Card = reply_to(&out, 5).unwrap();
    assert_eq!(card.lines, ["BTC/USD  65,000", "as of block 40"]);
}

#[test]
fn a_book_is_only_of_the_market_that_is_open_and_only_forward() {
    start("");
    let out = ask(2, "book", psio::to_pssz(&(7u64, true, Page::first(10))));
    assert!(reply_to::<Connection<api::Level>>(&out, 2)
        .unwrap_err()
        .contains("open the market first"));
    open(&[(64_990, 194_970)], &[], false, 40);
    let out = ask(3, "book", psio::to_pssz(&(8u64, true, Page::first(10))));
    assert!(reply_to::<Connection<api::Level>>(&out, 3).is_err());
    let out = ask(4, "book", psio::to_pssz(&(7u64, true, Page::last(10))));
    assert!(reply_to::<Connection<api::Level>>(&out, 4)
        .unwrap_err()
        .contains("from its start"));
    let out = ask(
        5,
        "book",
        psio::to_pssz(&(7u64, true, Page::after(10, "1"))),
    );
    assert!(reply_to::<Connection<api::Level>>(&out, 5)
        .unwrap_err()
        .contains("not a cursor"));
    let out = ask(6, "refresh", psio::to_pssz(&()));
    assert!(the_read(&out).1.contains(r#"market(id:7)"#));
}

#[test]
fn a_page_past_what_is_held_is_one_read_and_the_totals_run_on() {
    start("");
    open(&[(64_990, 64_990)], &[], true, 40);
    // Two rows are asked for and one is held, with more at the node.
    let out = ask(2, "book", psio::to_pssz(&(7u64, true, Page::first(2))));
    let (request, query) = the_read(&out);
    assert!(
        query.contains(r#"bid:true, first:50, after:"64990""#),
        "{query}"
    );
    let out = answer(
        request,
        format!(r#"{{"book":{}}}"#, side(&[(64_900, 129_800)], false)),
        41,
    );
    assert_eq!(events_of(&out), ["book_changed"]);
    let bids: Connection<api::Level> = reply_to(&out, 2).unwrap();
    assert_eq!(
        bids.nodes()
            .map(|l| (l.price_ticks, l.total_base))
            .collect::<Vec<_>>(),
        [(64_990, 10_000), (64_900, 30_000)]
    );
    assert!(!bids.page_info.has_next_page);
    // Asked again: held now, no read.
    let out = ask(3, "book", psio::to_pssz(&(7u64, true, Page::first(2))));
    assert!(out.iter().all(|e| e.to != HOST));
}

#[test]
fn an_answer_of_an_earlier_block_never_replaces_what_is_held() {
    start("");
    // Two reads are out; the later one is answered first.
    let first = the_read(&ask(1, "open", psio::to_pssz(&(7u64,)))).0;
    let second = the_read(&ask(3, "open", psio::to_pssz(&(7u64,)))).0;
    let data = |bid: u64| {
        format!(
            r#"{{"market":{MARKET},"bids":{},"asks":{}}}"#,
            side(&[(bid, bid * 2)], false),
            side(&[], false)
        )
    };
    let out = answer(second, data(64_990), 50);
    assert_eq!(reply_to::<api::Market>(&out, 3).unwrap().block, 50);
    // The older answer arrives: the caller is told what is held, and the
    // book stays the newer one's.
    let out = answer(first, data(60_000), 49);
    assert_eq!(reply_to::<api::Market>(&out, 1).unwrap().block, 50);
    assert!(events_of(&out).is_empty(), "nothing changed: {out:?}");
    let out = ask(4, "book", psio::to_pssz(&(7u64, true, Page::first(5))));
    let bids: Connection<api::Level> = reply_to(&out, 4).unwrap();
    assert_eq!(
        bids.nodes().map(|l| l.price_ticks).collect::<Vec<_>>(),
        [64_990]
    );
}

#[test]
fn executions_and_bars_are_pages_read_from_the_node() {
    start("");
    open(&[], &[], false, 40);
    let out = ask(2, "trades", psio::to_pssz(&(7u64, Page::first(2))));
    let (request, query) = the_read(&out);
    assert!(query.contains(r#"trades(market:7, first:2)"#), "{query}");
    let out = answer(
        request,
        r#"{"trades":{"edges":[{"cursor":"9","node":{"eventId":"9","sellBase":true,"baseAmount":"50000000","quoteAmount":"325000000","time":"2026-11-21T06:00:07.000000Z","kind":"trade"}},{"cursor":"8","node":{"eventId":"8","sellBase":false,"baseAmount":"10000","quoteAmount":"65010","time":"","kind":"stop"}}],"pageInfo":{"hasNextPage":true,"hasPreviousPage":false}}}"#.to_string(),
        44,
    );
    let trades: Connection<api::Trade> = reply_to(&out, 2).unwrap();
    assert_eq!(trades.block, 44);
    assert_eq!(
        trades
            .nodes()
            .map(|t| (
                t.id,
                t.sell,
                t.price.as_str(),
                t.size.as_str(),
                t.time.as_str(),
                t.kind.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            (9, true, "65,000", "0.5", "06:00:07", "trade"),
            (8, false, "65,010", "0.0001", "#8", "stop")
        ]
    );
    assert!(trades.page_info.has_next_page && trades.page_info.end_cursor == "8");
    // Older ones: after the last cursor.
    let out = ask(3, "trades", psio::to_pssz(&(7u64, Page::after(2, "8"))));
    assert!(the_read(&out).1.contains(r#"first:2, after:"8""#));

    // Bars: in the order of time, read from the newest.
    let out = ask(4, "candles", psio::to_pssz(&(7u64, 60u32, Page::last(3))));
    let (request, query) = the_read(&out);
    assert!(
        query.contains(r#"candles(market:7, interval:60, first:3)"#),
        "{query}"
    );
    let bar = |cursor: &str, time: u64, complete: bool| {
        format!(
            r#"{{"cursor":"{cursor}","node":{{"time":"{time}","open":"650000000000000000","high":"660000000000000000","low":"640000000000000000","close":"655000000000000000","volume":"50000000","trades":"3","complete":{complete}}}}}"#
        )
    };
    let out = answer(
        request,
        format!(
            r#"{{"candles":{{"edges":[{},{},{}],"pageInfo":{{"hasNextPage":true,"hasPreviousPage":false}}}}}}"#,
            bar("open", 600, false),
            bar("31", 540, true),
            bar("30", 120, true)
        ),
        45,
    );
    let bars: Connection<api::Candle> = reply_to(&out, 4).unwrap();
    assert_eq!(
        bars.nodes()
            .map(|b| (b.time, b.complete, b.gap))
            .collect::<Vec<_>>(),
        [(120, true, false), (540, true, true), (600, false, false)]
    );
    assert_eq!(
        bars.edges
            .iter()
            .map(|e| e.cursor.as_str())
            .collect::<Vec<_>>(),
        ["30", "31", "open"]
    );
    // Older bars exist; these are the latest.
    assert!(bars.page_info.has_previous_page && !bars.page_info.has_next_page);
    assert_eq!(bars.page_info.start_cursor, "30");
    let out = ask(
        5,
        "candles",
        psio::to_pssz(&(7u64, 60u32, Page::before(3, "30"))),
    );
    assert!(the_read(&out).1.contains(r#"first:3, after:"30""#));
    // From the oldest is not a read this list has; nor is a bar length the service does not keep.
    let out = ask(6, "candles", psio::to_pssz(&(7u64, 60u32, Page::first(3))));
    assert!(reply_to::<Connection<api::Candle>>(&out, 6)
        .unwrap_err()
        .contains("from the newest"));
    let out = ask(7, "candles", psio::to_pssz(&(7u64, 7u32, Page::last(3))));
    assert!(reply_to::<Connection<api::Candle>>(&out, 7).is_err());
}

#[test]
fn what_is_the_users_own_is_for_the_signed_in_user_in_the_apps_own_view() {
    // Nobody signed in.
    start("");
    let out = ask(1, "orders", psio::to_pssz(&(0u64, Page::first(10))));
    assert!(reply_to::<Connection<api::Order>>(&out, 1)
        .unwrap_err()
        .starts_with("not-signed-in"));
    // Another app's plugin.
    start("alice");
    broker::request(
        plugin,
        "shop",
        2,
        "orders",
        psio::to_pssz(&(0u64, Page::first(10))),
    );
    assert!(reply_to::<Connection<api::Order>>(&sent(), 2)
        .unwrap_err()
        .contains("own view"));

    let out = ask(3, "orders", psio::to_pssz(&(0u64, Page::first(10))));
    let (request, query) = the_read(&out);
    assert!(
        query.contains(r#"orders(user:"alice", first:10)"#),
        "{query}"
    );
    let out = answer(
        request,
        r#"{"orders":{"edges":[{"cursor":"7/1/64990","node":{"market":"7","bid":true,"price":"64990","remaining":"194970","remainingBase":"30000","proceeds":"10000","status":"open"}}],"pageInfo":{"hasNextPage":false,"hasPreviousPage":false}}}"#.to_string(),
        60,
    );
    // The row names a market the plugin does not hold: one read for it.
    let (request, query) = the_read(&out);
    assert!(query.contains(r#"m7: market(id:7)"#), "{query}");
    let out = answer(request, format!(r#"{{"m7":{MARKET}}}"#), 60);
    let orders: Connection<api::Order> = reply_to(&out, 3).unwrap();
    assert_eq!(orders.block, 60);
    assert_eq!(
        orders
            .nodes()
            .map(|o| (
                o.pair.as_str(),
                o.bid,
                o.price.as_str(),
                o.remaining.as_str(),
                o.proceeds.as_str(),
                o.status.as_str()
            ))
            .collect::<Vec<_>>(),
        [(
            "BTC/USD",
            true,
            "64,990",
            "0.0003 BTC",
            "0.0001 BTC",
            "open"
        )]
    );
    // The next list's rows are of a market that is held now: one read.
    let out = ask(4, "stops", psio::to_pssz(&(Page::first(10),)));
    let (request, query) = the_read(&out);
    assert!(
        query.contains(r#"stops(user:"alice", first:10)"#),
        "{query}"
    );
    let out = answer(
        request,
        r#"{"stops":{"edges":[{"cursor":"12","node":{"generation":"12","market":"7","sellBase":true,"trigger":"60000","status":"armed","remaining":"10000","claimableInput":"0","claimableOutput":"0"}}],"pageInfo":{"hasNextPage":true,"hasPreviousPage":false}}}"#.to_string(),
        61,
    );
    let stops: Connection<api::Stop> = reply_to(&out, 4).unwrap();
    assert_eq!(
        stops
            .nodes()
            .map(|s| (
                s.generation,
                s.trigger.as_str(),
                s.remaining.as_str(),
                s.status.as_str()
            ))
            .collect::<Vec<_>>(),
        [(12, "60,000", "0.0001 BTC", "armed")]
    );
    assert!(stops.page_info.has_next_page);
}

#[test]
fn the_services_refusal_is_said_in_its_words() {
    start("");
    let out = ask(1, "open", psio::to_pssz(&(9u64,)));
    let (request, _) = the_read(&out);
    let out = answer(
        request,
        r#"{"market":null,"bids":{"edges":[]},"asks":{"edges":[]}}"#.to_string(),
        40,
    );
    assert!(reply_to::<api::Market>(&out, 1)
        .unwrap_err()
        .contains("there is no market 9"));
    let out = ask(2, "open", psio::to_pssz(&(0u64,)));
    assert!(reply_to::<api::Market>(&out, 2).is_err());
    let out = ask(3, "markets", psio::to_pssz(&(Page::first(10),)));
    let (request, _) = the_read(&out);
    let refused = Stamped {
        body: br#"{"errors":[{"message":"give `first` or `last`, not both"}]}"#.to_vec(),
        block: None,
    };
    broker::reply(plugin, request, OK, psio::to_pssz(&refused));
    assert!(reply_to::<Connection<api::Market>>(&sent(), 3)
        .unwrap_err()
        .contains("not both"));
}

/// A request from `from` (another app's plugin or view), answered from
/// what the plugin holds: its reply.
fn asked_by<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
    from: &str,
    request: u64,
    method: &str,
    args: Vec<u8>,
) -> T {
    broker::request(plugin, from, request, method, args);
    reply_to(&sent(), request).unwrap()
}

#[test]
fn what_another_app_is_answered_says_nothing_of_the_user() {
    // The market is held (its figures are public); the signed-in user has
    // an armed SELL stop at 60,000 in it, as her lists were read.
    let hold_the_market = || {
        open(&[(64_990, 194_970)], &[(65_010, 30_000)], false, 40);
    };
    let a_stop_of_hers = || {
        let none = serde_json::json!({"edges": [], "pageInfo": {"hasNextPage": false}});
        exchange_client_plugin::own::OWN.with(|o| {
            o.borrow_mut().take(
                &serde_json::json!({
                    "orders": none, "loans": none, "lenders": none, "liquidity": none,
                    "stops": {"edges": [{"node": {"generation": "21", "market": "7", "sellBase": true, "trigger": "60000", "status": "armed",
                        "claimableInput": "0", "claimableOutput": "0", "originalInput": "30000"}}], "pageInfo": {"hasNextPage": false}},
                }),
                40,
            )
        });
        assert!(exchange_client_plugin::own::OWN.with(|o| o.borrow().joins_a_stop(7, true, 60_000)));
    };
    let nothing_of_hers =
        || exchange_client_plugin::own::OWN.with(|o| *o.borrow_mut() = Default::default());
    // A sell stop of one unit (far below a lot) at `ticks`: sendable only where it joins a stop she has.
    let probe = |ticks: u64| {
        psio::to_pssz(&(api::Draft {
            kind: "stop".into(),
            market: 7,
            side: false,
            ticks,
            amount: "0.00000001".into(),
            ..Default::default()
        },))
    };
    let others = ["shop", "shop/view", "tokens", "homepage/view"];

    // What another app is answered when she has NO stop anywhere: the reference.
    start("alice");
    hold_the_market();
    nothing_of_hers();
    let reference: Vec<(api::Estimate, api::Estimate)> = others
        .iter()
        .map(|from| {
            (
                asked_by(from, 20, "estimate", probe(60_000)),
                asked_by(from, 21, "estimate", probe(59_000)),
            )
        })
        .collect();
    for (at, elsewhere) in &reference {
        assert!(
            at.problem.starts_with("Minimum amount at this stop price")
                && elsewhere.problem == at.problem,
            "{at:?} {elsewhere:?}"
        );
        assert!(at.available.is_empty() && at.lines.is_empty());
    }

    // Now she has the stop at 60,000. Another app is answered EXACTLY what it was answered before,
    // at her trigger and beside it: nothing in the answer depends on her position (it was one
    // bit a question: "does she hold a stop at this market, side and trigger?").
    a_stop_of_hers();
    for (from, was) in others.iter().zip(&reference) {
        let at: api::Estimate = asked_by(from, 22, "estimate", probe(60_000));
        let elsewhere: api::Estimate = asked_by(from, 23, "estimate", probe(59_000));
        assert_eq!(
            (&at, &elsewhere),
            (&was.0, &was.1),
            "{from} learned of her stop"
        );
        assert_eq!(
            at.problem, elsewhere.problem,
            "{from} can tell her trigger from another"
        );
        // ... and nobody but this app's own view is told who is signed in.
        let summary: api::Summary = asked_by(from, 24, "summary", psio::to_pssz(&()));
        assert_eq!((summary.user.as_str(), summary.market), ("", 7), "{from}");
    }
    // Nothing was asked of the node or the host for any of it.
    assert!(
        sent()
            .iter()
            .all(|e| e.to != HOST || e.method == "table_get"),
        "{:?}",
        sent()
    );

    // This app's own view IS told who is signed in.
    let summary: api::Summary = reply_to(&ask(30, "summary", psio::to_pssz(&())), 30).unwrap();
    assert_eq!(summary.user, "alice");
    // And for this app's own view the ticket IS read against her position: at her trigger one
    // unit joins her stop, beside it the minimum is a lot. (The host's answers are played: what
    // the plugin keeps of her balance is not there, so it is read, once.)
    let mut own_view_estimate = |request: u64, ticks: u64| -> api::Estimate {
        let mut out = ask(request, "estimate", probe(ticks));
        for _ in 0..8 {
            if out.iter().any(|e| e.in_reply_to == Some(request)) {
                break;
            }
            let asked = out
                .iter()
                .find(|e| e.to == HOST && e.request != 0)
                .unwrap_or_else(|| panic!("the estimate waits for nothing: {out:?}"))
                .clone();
            out = match asked.method.as_str() {
                "table_get" => {
                    broker::reply(plugin, asked.request, OK, psio::to_pssz(&None::<Vec<u8>>));
                    sent()
                }
                "read" => answer(asked.request, r#"{"funds":[{"token":2,"held":"100000000"}],"t2":{"id":2,"precision":8,"issuer":"btc-issuer"}}"#.to_string(), 41),
                other => panic!("the estimate asked the host for {other}: {asked:?}"),
            };
        }
        reply_to(&out, request).unwrap()
    };
    let at = own_view_estimate(31, 60_000);
    assert!(
        at.problem.is_empty()
            && at
                .lines
                .iter()
                .any(|l| l.label == "Minimum amount at this stop price"),
        "{at:?}"
    );
    let elsewhere = own_view_estimate(32, 59_000);
    assert!(
        elsewhere
            .problem
            .starts_with("Minimum amount at this stop price"),
        "{elsewhere:?}"
    );
}

#[test]
fn the_escrow_types_are_named_for_any_caller() {
    start("alice");
    for (n, from) in ["tokens", "tokens/view", "shop", VIEW]
        .into_iter()
        .enumerate()
    {
        let kinds: Vec<api::AccountKind> =
            asked_by(from, 30 + n as u64, "account_kinds", psio::to_pssz(&()));
        assert_eq!(
            kinds
                .iter()
                .map(|k| (k.kind, k.name.as_str(), k.users))
                .collect::<Vec<_>>(),
            [(16, "Trading balance", true), (17, "A book's funds", false)]
        );
        assert!(kinds[1].about.contains("Never a user's"));
    }
    // Nobody signed in: the same (it says nothing of anybody).
    start("");
    let kinds: Vec<api::AccountKind> = asked_by("tokens", 40, "account_kinds", psio::to_pssz(&()));
    assert_eq!(kinds.len(), 2);
    assert!(sent().is_empty(), "nothing is asked of the node for it");
}

fn history_node(id: u64, kind: u8, side: bool, price: u64, amount: u64, other: u64) -> String {
    format!(
        r#"{{"cursor":"{id}","node":{{"eventId":"{id}","market":7,"kind":{kind},"side":{side},"price":"{price}","amount":"{amount}","other":"{other}","item":"0","time":"1796256000","blockNum":77}}}}"#
    )
}

/// Opens market 7 as her own view and gives the subscription that
/// started: everything the plugin sent on the way.
fn open_and_follow(request: u64) -> (u64, Vec<Envelope>) {
    broker::request(plugin, VIEW, request, "open", psio::to_pssz(&(7u64,)));
    let mut all = broker::sent();
    let (read, _) = the_read(&all);
    let data = format!(
        r#"{{"market":{MARKET},"bids":{},"asks":{}}}"#,
        side(&[(64_990, 194_970)], false),
        side(&[(65_010, 30_000)], false)
    );
    let stamped = Stamped {
        body: format!(r#"{{"data":{data}}}"#).into_bytes(),
        block: Some(Stamp {
            number: 40,
            id: "id40".to_string(),
        }),
    };
    broker::reply(plugin, read, OK, psio::to_pssz(&stamped));
    // (The plugin asks the wallet how the answer's tokens are called before it goes on: the stand-in answers.)
    loop {
        let more = broker::sent();
        if more.is_empty() {
            break;
        }
        for e in more {
            if e.to == "tokens" && e.in_reply_to.is_none() {
                wallet_answers(&e);
            } else {
                all.push(e);
            }
        }
    }
    let sub = all
        .iter()
        .find(|e| e.to == HOST && e.method == "subscribe")
        .expect("a subscription")
        .request;
    (sub, all)
}

/// An event of the exchange as the node delivers it: who emitted it,
/// then its number and its packed arguments.
fn event_body(name: &str, args: Vec<u8>) -> Vec<u8> {
    let number = exchange_core::events::NUMBERS
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap()
        .1;
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&0x1234_5678_9abc_u64.to_le_bytes());
    body.extend_from_slice(&0u64.to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&number.to_le_bytes());
    body.extend_from_slice(&args);
    body
}

#[test]
fn a_users_history_is_pages_read_from_the_node_and_a_new_row_comes_whole_by_its_event() {
    // Nobody signed in; another app.
    start("");
    let out = ask(1, "history", psio::to_pssz(&(0u64, Page::first(10))));
    assert!(reply_to::<Connection<api::HistoryRow>>(&out, 1)
        .unwrap_err()
        .starts_with("not-signed-in"));
    start("alice");
    for (n, from) in ["shop", "tokens", "tokens/view"].into_iter().enumerate() {
        broker::request(
            plugin,
            from,
            2 + n as u64,
            "history",
            psio::to_pssz(&(0u64, Page::first(10))),
        );
        assert!(
            reply_to::<Connection<api::HistoryRow>>(&sent(), 2 + n as u64)
                .unwrap_err()
                .contains("own view")
        );
    }
    // Her own view: one read, of her rows, the newest first.
    let (sub, _) = open_and_follow(9);
    let out = ask(10, "history", psio::to_pssz(&(0u64, Page::first(1000))));
    let (request, query) = the_read(&out);
    assert!(
        query.contains(r#"history(user:"alice", first:100)"#) && !query.contains("market:"),
        "{query}"
    );
    use exchange_core::events::activity as kind;
    let rows = [
        // Sold 0.0003 BTC for 19.5 USD (market order).
        history_node(900, kind::TRADE, true, 0, 30_000, 195_000),
        // A resting bid at 64,990 filled: 0.0001 BTC received.
        history_node(800, kind::ORDER_PROCEEDS, true, 64_990, 0, 10_000),
        // A bid of 19.497 USD placed at 64,990.
        history_node(700, kind::ORDER_PLACED, true, 64_990, 194_970, 0),
        history_node(600, kind::ORDER_CANCELLED, false, 65_010, 20_000, 65_010),
    ];
    let out = answer(
        request,
        format!(
            r#"{{"history":{{"edges":[{}],"pageInfo":{{"hasNextPage":true,"hasPreviousPage":false}}}}}}"#,
            rows.join(",")
        ),
        80,
    );
    let history: Connection<api::HistoryRow> = reply_to(&out, 10).unwrap();
    assert!(history.page_info.has_next_page);
    assert_eq!(history.page_info.end_cursor, "600");
    let shown: Vec<_> = history
        .nodes()
        .map(|r| {
            (
                r.title.as_str(),
                r.role.as_str(),
                r.price.as_str(),
                r.paid.as_str(),
                r.received.as_str(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("Sold", "taker", "65,000", "0.0003 BTC", "19.5 USD"),
            ("Limit buy filled", "maker", "64,990", "", "0.0001 BTC"),
            ("Limit buy placed", "", "64,990", "19.497 USD", ""),
            (
                "Limit sell cancelled",
                "",
                "65,010",
                "",
                "0.0002 BTC + 6.501 USD"
            ),
        ]
    );
    let first = history.nodes().next().unwrap();
    assert_eq!(
        (
            first.pair.as_str(),
            first.when.as_str(),
            first.block,
            first.trade,
            first.id.as_str()
        ),
        ("BTC/USD", "2026-12-03 00:00:00", 77, true, "900")
    );
    assert!(
        history.nodes().nth(1).unwrap().note.contains("6.499 USD"),
        "{}",
        history.nodes().nth(1).unwrap().note
    );
    // Older ones, of one market.
    let out = ask(
        11,
        "history",
        psio::to_pssz(&(7u64, Page::after(50, "600".to_string()))),
    );
    let (_, query) = the_read(&out);
    assert!(
        query.contains(r#"history(user:"alice", market:7, first:50, after:"600")"#),
        "{query}"
    );
    // Only forward.
    let out = ask(12, "history", psio::to_pssz(&(0u64, Page::last(5))));
    assert!(reply_to::<Connection<api::HistoryRow>>(&out, 12).is_err());

    // LIVE: her record of a thing she just did arrives by the
    // subscription; the views are sent the row, whole, and nothing is read.
    let bought = exchange_core::events::Activity {
        who: Default::default(),
        owner: 1,
        market: 7,
        kind: kind::TRADE,
        side: false,
        price: 0,
        amount: 130_000,
        other: 20_000,
        item: 0,
        time: 1_796_256_061,
    };
    let update = psibase_client_plugin::host::Update {
        block: 90,
        answer: None,
        events: vec![event_body("activity", psio::to_pssz(&bought))],
    };
    broker::reply(
        plugin,
        sub,
        psibase_client_plugin::envelope::NEXT,
        psio::to_pssz(&update),
    );
    let out = sent();
    assert!(
        !out.iter().any(|e| e.to == HOST && e.method == "read"),
        "{out:?}"
    );
    let told: Vec<&Envelope> = out
        .iter()
        .filter(|e| e.to == VIEWS && e.method == "history_added")
        .collect();
    assert_eq!(told.len(), 1, "{:?}", events_of(&out));
    let (row,): (api::HistoryRow,) = psio::from_pssz(&told[0].body).unwrap();
    assert_eq!(
        (
            row.title.as_str(),
            row.price.as_str(),
            row.paid.as_str(),
            row.received.as_str(),
            row.block,
            row.when.as_str()
        ),
        (
            "Bought",
            "65,000",
            "13 USD",
            "0.0002 BTC",
            90,
            "2026-12-03 00:01:01"
        )
    );
}

#[test]
fn the_news_is_fresh_behind_or_stalled_by_what_was_heard_and_a_clock() {
    start("alice");
    broker::set_now(1_000_000);
    let liveness =
        |request: u64| -> api::Liveness { asked_by(VIEW, request, "liveness", psio::to_pssz(&())) };
    // Nothing is followed yet.
    assert_eq!(liveness(1).state, "off");
    let (sub, all) = open_and_follow(2);
    let later: Vec<Envelope> = Vec::new();
    let notice = |block: u32| {
        broker::reply(
            plugin,
            sub,
            psibase_client_plugin::envelope::NEXT,
            psio::to_pssz(&psibase_client_plugin::host::Update {
                block,
                answer: None,
                events: vec![],
            }),
        );
        broker::sent()
    };
    // Blocks with nothing of ours in them are heard all the same.
    let out = notice(41);
    let heads: Vec<(u32, bool)> = out
        .iter()
        .filter(|e| e.to == VIEWS && e.method == "head_changed")
        .map(|e| psio::from_pssz(&e.body).unwrap())
        .collect();
    assert_eq!(heads, [(41, false)]);
    // ONE wait for a silence, by a local clock; no read.
    let sleeps: Vec<&Envelope> = out
        .iter()
        .chain(later.iter())
        .chain(all.iter())
        .filter(|e| e.to == HOST && e.method == "sleep")
        .collect();
    assert_eq!(sleeps.len(), 1);
    let sleep = sleeps[0].request;
    assert!(!out.iter().any(|e| e.to == HOST && e.method == "read"));
    broker::advance(1_000);
    notice(42);
    broker::advance(2_000);
    let now = liveness(3);
    assert_eq!(
        (
            now.state.as_str(),
            now.head,
            now.block,
            now.quiet_ms,
            now.stall_ms
        ),
        ("fresh", 42, 42, 2_000, 5_000)
    );
    // The line a view shows is the plugin's: it says when, and does not count.
    assert_eq!(
        now.text,
        format!("Head block 42 · heard {} UTC · data at block 42", now.heard)
    );
    // BEHIND: an answer was of a block well above what the subscription
    // has delivered.
    let out = ask(4, "trades", psio::to_pssz(&(7u64, Page::first(1))));
    let (request, _) = the_read(&out);
    answer(
        request,
        r#"{"trades":{"edges":[],"pageInfo":{"hasNextPage":false,"hasPreviousPage":false}}}"#
            .to_string(),
        50,
    );
    let now = liveness(5);
    assert_eq!(
        (now.state.as_str(), now.head, now.block),
        ("behind", 50, 42)
    );
    notice(50);
    assert_eq!(liveness(6).state, "fresh");
    // STALLED: the wait ends and nothing was heard for over five seconds.
    broker::advance(3_000);
    broker::reply(plugin, sleep, OK, vec![]);
    let out = broker::sent();
    assert!(
        !out.iter()
            .any(|e| e.to == VIEWS && e.method == "head_changed"),
        "three seconds of silence is not a stall"
    );
    let sleep = out
        .iter()
        .find(|e| e.to == HOST && e.method == "sleep")
        .expect("it waits for the rest")
        .request;
    broker::advance(2_500);
    broker::reply(plugin, sleep, OK, vec![]);
    let out = broker::sent();
    let heads: Vec<(u32, bool)> = out
        .iter()
        .filter(|e| e.to == VIEWS && e.method == "head_changed")
        .map(|e| psio::from_pssz(&e.body).unwrap())
        .collect();
    assert_eq!(heads, [(50, true)]);
    assert!(
        !out.iter().any(|e| e.to == HOST),
        "and nothing more is waited for or asked while it is silent: {out:?}"
    );
    let now = liveness(7);
    // (`live` is false here only because this test never answered the subscription.)
    assert_eq!((now.state.as_str(), now.quiet_ms), ("stalled", 5_500));
    assert!(
        now.text.starts_with(&format!(
            "STALLED · no news from the node since {} UTC · last block heard 50 · ",
            now.heard
        )),
        "{}",
        now.text
    );
    // News again: fresh by itself, and the wait for the next silence.
    let out = notice(51);
    let heads: Vec<(u32, bool)> = out
        .iter()
        .filter(|e| e.to == VIEWS && e.method == "head_changed")
        .map(|e| psio::from_pssz(&e.body).unwrap())
        .collect();
    assert_eq!(heads, [(51, false)]);
    assert_eq!(
        out.iter()
            .filter(|e| e.to == HOST && e.method == "sleep")
            .count(),
        1
    );
    assert_eq!(liveness(8).state, "fresh");
}

#[test]
fn a_ticket_is_laid_out_by_the_plugin_and_a_number_as_typed_is_read_by_it() {
    start("alice");
    open(&[(64_990, 194_970)], &[(65_010, 20_000)], false, 40);
    // The form of a limit order of the open market: from what is held, no read.
    let draft = api::Draft {
        kind: "limit".to_string(),
        market: 7,
        side: true,
        ..api::Draft::default()
    };
    let out = ask(2, "form", psio::to_pssz(&(draft,)));
    assert!(
        !out.iter().any(|e| e.to == HOST && e.method == "read"),
        "{out:?}"
    );
    let form: api::Form = reply_to(&out, 2).unwrap();
    assert_eq!(form.problem, "");
    assert_eq!(
        form.fields
            .iter()
            .map(|f| f.label.as_str())
            .collect::<Vec<_>>(),
        ["Limit price", "Size"]
    );
    assert!(
        form.title.starts_with("Place an order")
            && form.sides == ["Buy", "Sell"]
            && form.kinds.len() == 3
            && form.parts == [25, 50, 75, 100]
    );
    // Its default price is a whole number of steps, 5% under the relay's.
    let opened: api::Market = reply_to(&ask(3, "market", psio::to_pssz(&(7u64,))), 3).unwrap();
    let default = form.fields[0].value.clone();
    let out = ask(
        4,
        "estimate",
        psio::to_pssz(&(api::Draft {
            price: default,
            amount: opened.min_size.clone(),
            ..form.draft.clone()
        },)),
    );
    // (What it would spend from is read once: her trading balance.)
    let (request, query) = the_read(&out);
    assert!(
        query.contains("tokenIds:[3]") && query.contains("opened frozen owed short"),
        "{query}"
    );
    let out = answer(
        request,
        r#"{"funds":[{"token":3,"held":"1000000000","opened":true,"frozen":false,"owed":"0","short":"0"}],"t3":{"id":3,"precision":4,"issuer":"usd-issuer","firm":true,"settings":7,"proxies":0,"mayProxy":0,"refused":""}}"#.to_string(),
        40,
    );
    let estimate: api::Estimate = reply_to(&out, 4).unwrap();
    assert_eq!(
        estimate.problem, "",
        "the default price is one the market takes"
    );
    // A level pointed at: the ticket on the side that trades against it.
    let pointed = api::Draft {
        kind: "level".to_string(),
        market: 7,
        side: false,
        ticks: 65_010,
        ..api::Draft::default()
    };
    let form: api::Form = reply_to(&ask(5, "form", psio::to_pssz(&(pointed,))), 5).unwrap();
    assert_eq!(
        (form.kind.as_str(), form.draft.side, form.draft.ticks),
        ("limit", true, 65_010)
    );
    // A market's number as typed: read, or refused in words; never opened.
    let named: api::Market = reply_to(
        &ask(6, "market_typed", psio::to_pssz(&(" 7 ".to_string(),))),
        6,
    )
    .unwrap();
    assert_eq!(named.id, 7);
    for (request, bad) in [(7u64, "seven"), (8, "0"), (9, "7.0"), (10, "")] {
        assert_eq!(
            reply_to::<api::Market>(
                &ask(request, "market_typed", psio::to_pssz(&(bad.to_string(),))),
                request
            )
            .unwrap_err(),
            "A market is its number."
        );
    }
    assert_eq!(
        reply_to::<api::Token>(
            &ask(11, "token_typed", psio::to_pssz(&("x".to_string(),))),
            11
        )
        .unwrap_err(),
        "A token is its number."
    );
    // A token named as typed in a ticket is the estimate's to refuse.
    let funds = api::Draft {
        kind: "deposit".to_string(),
        token_text: "two".to_string(),
        amount: "1".to_string(),
        ..api::Draft::default()
    };
    let estimate: api::Estimate =
        reply_to(&ask(12, "estimate", psio::to_pssz(&(funds,))), 12).unwrap();
    assert_eq!(estimate.problem, "A token is its number.");
}

#[test]
fn what_was_sent_is_the_plugins_own_record_kept_by_the_host_and_only_the_users_own_rows_are_answered(
) {
    use exchange_client_plugin::act::SentRow;
    start("alice");
    let out = ask(1, "recent", psio::to_pssz(&(Page::first(100),)));
    // It is read from the plugin's persistent table: the host's, for the
    // device. The node is asked nothing, and no view keeps any of it.
    assert!(
        !out.iter().any(|e| e.to == HOST && e.method == "read"),
        "{out:?}"
    );
    let range = out
        .iter()
        .find(|e| e.to == HOST && e.method == "table_range")
        .unwrap_or_else(|| panic!("no table_range in {out:?}"));
    assert_eq!(
        psio::from_pssz::<args::table_range>(&range.body)
            .unwrap()
            .table,
        "Sent"
    );
    let row = |time: u64, user: &str, text: &str| psibase_client_plugin::Edge {
        cursor: format!("c{time}"),
        node: psio::to_pssz(&SentRow {
            newest_first: u64::MAX - time,
            user: user.to_string(),
            text: text.to_string(),
            id: "ab".repeat(32),
            time,
        }),
    };
    let rows = Connection {
        edges: vec![
            row(1_796_000_000_500, "alice", "Buy BTC: applied in block 12"),
            row(1_796_000_000_400, "bob", "Sell BTC: applied in block 11"),
            row(
                1_796_000_000_300,
                "alice",
                "Cancel order: applied in block 9",
            ),
        ],
        page_info: Default::default(),
        block: 0,
    };
    broker::reply(plugin, range.request, OK, psio::to_pssz(&rows));
    let recent: Connection<api::Sent> = reply_to(&sent(), 1).unwrap();
    // Another account that used this device is not shown to this one.
    assert_eq!(
        recent.nodes().map(|s| s.text.as_str()).collect::<Vec<_>>(),
        [
            "Buy BTC: applied in block 12",
            "Cancel order: applied in block 9"
        ]
    );
    let first = recent.nodes().next().unwrap();
    assert_eq!(
        (first.time, first.when.as_str(), first.id.len()),
        (1_796_000_000_500, "2026-11-30 00:53:20", 64)
    );
    // Nobody signed in, or another app asking: nothing is said.
    start("");
    assert!(reply_to::<Connection<api::Sent>>(
        &ask(1, "recent", psio::to_pssz(&(Page::first(10),))),
        1
    )
    .is_err());
}

#[test]
fn a_deposit_of_a_cancelled_token_is_refused_before_the_wallet_is_asked() {
    start("alice");
    let out = ask(1, "deposit", psio::to_pssz(&(9u32, 5u64, String::new())));
    let (request, query) = the_read(&out);
    assert!(
        query.contains("tokenOffered(id:9)") && query.contains("refused"),
        "{query}"
    );
    let out = answer(request, r#"{"tokenOffered":false,"token":{"id":9,"precision":4,"issuer":"bank","firm":false,"settings":0,"proxies":0,"mayProxy":0,"refused":"the exchange does not hold a cancelled token"}}"#.to_string(), 40);
    assert_eq!(
        reply_to::<api::Receipt>(&out, 1).unwrap_err(),
        "OLD was cancelled by its issuer: the exchange does not take it up."
    );
    assert!(
        out.iter().all(|e| e.to != HOST),
        "nothing more is asked of the host: {out:?}"
    );
    // A token its issuer's contract answers for is taken like any other:
    // a transaction is opened (the offer and the wallet's transfer go into it).
    let out = ask(2, "deposit", psio::to_pssz(&(8u32, 5u64, String::new())));
    let (request, _) = the_read(&out);
    let out = answer(request, r#"{"tokenOffered":false,"token":{"id":8,"precision":4,"issuer":"mint","firm":false,"settings":16,"proxies":1,"mayProxy":9,"refused":""}}"#.to_string(), 40);
    assert!(
        out.iter().any(|e| e.to == HOST && e.method == "tx_open"),
        "{out:?}"
    );
}

/// A token as the node answers it, with what its issuer has a say over.
fn token_json(id: u32, issuer: &str, settings: u8, proxies: u8, may_proxy: u8) -> String {
    format!(
        r#"{{"id":{id},"precision":4,"issuer":"{issuer}","firm":{},"settings":{settings},"proxies":{proxies},"mayProxy":{may_proxy},"refused":""}}"#,
        settings & 7 == 7 && may_proxy == 0
    )
}

#[test]
fn a_token_says_what_its_issuer_has_a_say_over_and_where_its_terms_are() {
    start("alice");
    let read = |request: u64, id: u32, token: String| -> api::Token {
        let out = ask(request, "token", psio::to_pssz(&(id,)));
        let (asked, _) = the_read(&out);
        reply_to::<Option<api::Token>>(
            &answer(asked, format!(r#"{{"token":{token}}}"#), 40),
            request,
        )
        .unwrap()
        .unwrap()
    };
    // No view said where it is: the site and the path.
    let plain = read(1, 15, token_json(15, "bank", 0, 0, 0));
    assert_eq!(
        plain.say,
        "ABC: its issuer bank can take it from any address, freeze addresses and cancel the token"
    );
    assert_eq!(
        (plain.terms_url.as_str(), plain.proxied),
        ("bank /token/15/terms", false)
    );
    // A page says its own address: the links are whole, on the issuer's site.
    assert!(ask(
        2,
        "at",
        psio::to_pssz(&("https://exchange.psibase.example:8443".to_string(),))
    )
    .iter()
    .any(|e| e.in_reply_to == Some(2) && e.method == OK));
    let firm = read(3, 6, token_json(6, "psi", 7, 0, 0));
    assert_eq!(
        firm.say,
        "#6: its issuer psi has given up taking, freezing and cancelling"
    );
    assert_eq!(
        firm.terms_url, "https://psi.psibase.example:8443/token/6/terms",
        "a token's terms are at its number"
    );
    let run = read(4, 7, token_json(7, "mint", 16, 1, 15));
    assert_eq!(
        run.say,
        "OWN: its issuer mint can take it from any address, freeze addresses, cancel the token and read every balance; its contract answers for transfers; its contract may come to answer for who may hold it, set-up and balances"
    );
    assert_eq!(
        (run.terms_url.as_str(), run.proxied),
        ("https://mint.psibase.example:8443/token/7/terms", true)
    );
    // What is not an address of a site is not taken for one.
    assert!(ask(
        5,
        "at",
        psio::to_pssz(&("javascript:alert(1)//x.y".to_string(),))
    )
    .iter()
    .any(|e| e.in_reply_to == Some(5)));
    assert_eq!(
        read(6, 15, token_json(15, "bank", 0, 0, 0)).terms_url,
        "bank /token/15/terms"
    );
}

/// THE EXCHANGE'S VIEWS TRADE A TOKEN ONLY FOR A USER WHO ACCEPTED ITS
/// TERMS, where the user lets the exchange see it: a ticket that would put
/// the user into a token they have not accepted is the terms' link and
/// nothing else. Without the grant nothing is held back: the ticket says
/// what the exchange cannot see.
#[test]
fn a_ticket_of_a_token_whose_terms_are_not_accepted_is_its_terms_link() {
    let buy = api::Draft {
        kind: "market".to_string(),
        market: 7,
        side: true,
        amount: "100".to_string(),
        ..api::Draft::default()
    };
    let form = |request: u64, draft: &api::Draft| -> api::Form {
        reply_to(
            &ask(request, "form", psio::to_pssz(&(draft.clone(),))),
            request,
        )
        .unwrap()
    };
    // Both accepted: the ticket; and an acceptance, being for good, is
    // read once with the grant and not asked again.
    start("alice");
    wallet(|w| {
        *w = Wallet {
            grant: "granted",
            tokens: vec![(2, "accepted"), (3, "accepted")],
            ..Wallet::default()
        }
    });
    open(&[(64_990, 194_970)], &[(65_010, 20_000)], false, 40);
    let fine = form(2, &buy);
    assert_eq!(
        (
            fine.problem.as_str(),
            fine.link.as_str(),
            fine.notice.as_str()
        ),
        ("", "", "")
    );
    form(3, &buy);
    assert!(
        WALLET.with(|w| w.borrow().asked.iter().all(|m| m != "acceptance")),
        "{:?}",
        WALLET.with(|w| w.borrow().asked.clone())
    );

    // Bob has not accepted BTC (token 2).
    start("bob");
    wallet(|w| {
        *w = Wallet {
            grant: "granted",
            tokens: vec![(3, "accepted")],
            ..Wallet::default()
        }
    });
    open(&[(64_990, 194_970)], &[(65_010, 20_000)], false, 40);
    let held_back = form(2, &buy);
    assert_eq!(held_back.problem, "Accept BTC's terms to trade it.");
    assert_eq!(held_back.link_text, "Read and accept BTC's terms");
    assert_eq!(held_back.link, "btc-issuer /token/2/terms");
    // The estimate says the same and nothing is sent.
    let estimate: api::Estimate =
        reply_to(&ask(3, "estimate", psio::to_pssz(&(buy.clone(),))), 3).unwrap();
    assert_eq!(estimate.problem, "Accept BTC's terms to trade it.");
    let out = ask(4, "place", psio::to_pssz(&(buy.clone(),)));
    assert_eq!(
        reply_to::<api::Receipt>(&out, 4).unwrap_err(),
        "Accept BTC's terms to trade it."
    );
    assert!(
        out.iter()
            .all(|e| e.method != "submit" && e.method != "tx_open"),
        "{out:?}"
    );
    // Every ticket that puts him into the market; none that takes him out.
    for kind in ["limit", "stop", "borrow", "lend", "add_liquidity"] {
        assert_eq!(
            form(
                5,
                &api::Draft {
                    kind: kind.to_string(),
                    ..buy.clone()
                }
            )
            .problem,
            "Accept BTC's terms to trade it.",
            "{kind}"
        );
    }
    for kind in ["repay", "unlend", "remove_liquidity"] {
        assert_ne!(
            form(
                6,
                &api::Draft {
                    kind: kind.to_string(),
                    ..buy.clone()
                }
            )
            .problem,
            "Accept BTC's terms to trade it.",
            "{kind}"
        );
    }
    // He accepts on the issuer's site and comes back: asked again, and let in.
    wallet(|w| w.tokens.push((2, "accepted")));
    assert_eq!(form(7, &buy).problem, "");
    // A token he REJECTED is said so, with the same link.
    start("erin");
    wallet(|w| {
        *w = Wallet {
            grant: "granted",
            tokens: vec![(2, "accepted"), (3, "rejected")],
            ..Wallet::default()
        }
    });
    open(&[(64_990, 194_970)], &[(65_010, 20_000)], false, 40);
    let rejected = form(8, &buy);
    assert_eq!(
        rejected.problem,
        "You rejected USD's terms. A market of USD is traded only by accounts that accepted them."
    );
    assert_eq!(
        (rejected.link_text.as_str(), rejected.link.as_str()),
        ("USD's terms", "usd-issuer /token/3/terms")
    );

    // NO GRANT: nothing is held back; the ticket says what the exchange
    // cannot see, with the terms and a way to let it.
    start("carol");
    wallet(|w| {
        *w = Wallet {
            grant: "none",
            on_request: "refused",
            ..Wallet::default()
        }
    });
    open(&[(64_990, 194_970)], &[(65_010, 20_000)], false, 40);
    let unseen = form(2, &buy);
    assert_eq!(unseen.problem, "");
    assert_eq!(
        unseen.notice,
        "The exchange cannot see whether you accepted BTC's terms."
    );
    assert_eq!(
        (unseen.link.as_str(), unseen.ask.as_str()),
        (
            "btc-issuer /token/2/terms",
            "Let the exchange read your balances"
        )
    );
    assert!(!unseen.fields.is_empty());
    // The line that asks, once; she says no: remembered for the visit, and
    // everything still works.
    let access: api::Access = reply_to(&ask(3, "access", psio::to_pssz(&())), 3).unwrap();
    assert_eq!(
        (access.state.as_str(), access.button.as_str()),
        (
            "none",
            "Let the exchange read your balances to show your markets"
        )
    );
    let out = ask(4, "grant", psio::to_pssz(&()));
    assert!(events_of(&out).contains(&"access_changed"));
    assert_eq!(
        reply_to::<api::Access>(&out, 4).unwrap(),
        api::Access {
            state: "refused".to_string(),
            ..api::Access::default()
        }
    );
    assert_eq!(
        reply_to::<api::Access>(&ask(5, "access", psio::to_pssz(&())), 5)
            .unwrap()
            .state,
        "refused"
    );
    assert_eq!(form(6, &buy).problem, "");
    // She presses the ticket's button later and grants: the gate reads through it.
    wallet(|w| w.on_request = "granted");
    assert_eq!(
        reply_to::<api::Access>(&ask(7, "grant", psio::to_pssz(&())), 7)
            .unwrap()
            .state,
        "granted"
    );
    assert_eq!(form(8, &buy).problem, "Accept BTC's terms to trade it.");
    // A wallet that does not know the questions: nothing asked, nothing held back.
    start("dave");
    wallet(|w| *w = Wallet::default());
    open(&[(64_990, 194_970)], &[(65_010, 20_000)], false, 40);
    let off = form(2, &buy);
    assert_eq!((off.problem.as_str(), off.notice.as_str()), ("", ""));
    assert_eq!(
        reply_to::<api::Access>(&ask(3, "access", psio::to_pssz(&())), 3)
            .unwrap()
            .state,
        "off"
    );
}

/// Markets 7 (BTC/USD, tokens 2 and 3), 8 (tokens 4 and 5), 9 (tokens 6 and 4242) as the node lists them.
fn three_markets() -> String {
    let market = |id: u64, base: u32, quote: u32| {
        MARKET
            .replace(r#""id":"7""#, &format!(r#""id":"{id}""#))
            .replace(
                r#""baseToken":{"id":2,"precision":8,"issuer":"btc-issuer"}"#,
                &format!(
                    r#""baseToken":{}"#,
                    token_json(base, "bank", 0, 0, 0)
                ),
            )
            .replace(
                r#""quoteToken":{"id":3,"precision":4,"issuer":"usd-issuer"}"#,
                &format!(
                    r#""quoteToken":{}"#,
                    token_json(quote, "bank", 7, 0, 0)
                ),
            )
    };
    let edges: Vec<String> = [(7, 2, 3), (8, 4, 5), (9, 6, 4242)]
        .iter()
        .map(|(id, b, q)| format!(r#"{{"cursor":"{id}","node":{}}}"#, market(*id, *b, *q)))
        .collect();
    format!(
        r#"{{"markets":{{"edges":[{}],"pageInfo":{{"hasNextPage":false,"hasPreviousPage":false}}}}}}"#,
        edges.join(",")
    )
}

/// WITH THE GRANT: the user's markets lead the list and are marked, one of
/// a token whose terms they rejected says so; a deposit offers the
/// wallet's balance. AND THE RULE THAT MAKES THE SHARING SAFE: nothing
/// learned through the grant leaves the device. Every request the plugin
/// makes in the session is recorded; none carries a balance, a token known
/// only through the grant, or an acceptance.
#[test]
fn what_the_grant_gives_is_used_on_the_device_and_never_sent_anywhere() {
    start("alice");
    LEFT.with(|l| l.borrow_mut().clear());
    // What only the wallet knows: she holds 777,123 units of token 4242
    // (a number and a token nothing else in the session names first), she
    // accepted token 6, and she rejected token 5.
    wallet(|w| {
        *w = Wallet {
            grant: "granted",
            balances: vec![(4242, 777_123), (3, 555_444)],
            tokens: vec![
                (6, "accepted"),
                (4242, "accepted"),
                (3, "accepted"),
                (2, "accepted"),
                (5, "rejected"),
            ],
            ..Wallet::default()
        }
    });
    assert_eq!(
        reply_to::<api::Access>(&ask(1, "access", psio::to_pssz(&())), 1)
            .unwrap()
            .state,
        "granted"
    );
    // The list of markets: read as for anybody, ordered and marked here.
    let out = ask(2, "markets", psio::to_pssz(&(Page::first(100),)));
    let (request, query) = the_read(&out);
    assert!(
        query.starts_with("query{markets(first:100)"),
        "the same query as with no grant: {query}"
    );
    let listed: Connection<api::Market> =
        reply_to(&answer(request, three_markets(), 40), 2).unwrap();
    let rows: Vec<(u64, bool, &str)> = listed
        .nodes()
        .map(|m| (m.id, m.yours, m.mark.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            (7, true, "Your market"),
            (9, true, "Your market"),
            (8, false, "You rejected Q5's terms")
        ],
        "hers first, in the node's order; the rejected one marked"
    );
    assert_eq!(
        listed
            .edges
            .iter()
            .map(|e| e.cursor.as_str())
            .collect::<Vec<_>>(),
        ["7", "9", "8"],
        "each row keeps its cursor"
    );
    // A deposit: the wallet's balance is its maximum, and said.
    open(&[(64_990, 194_970)], &[(65_010, 20_000)], false, 41);
    let deposit = api::Draft {
        kind: "deposit".to_string(),
        market: 7,
        token: 3,
        amount: "50%".to_string(),
        ..api::Draft::default()
    };
    let mut out = ask(4, "form", psio::to_pssz(&(deposit.clone(),)));
    while let Some(read) = out
        .iter()
        .find(|e| e.to == HOST && e.method == "read")
        .cloned()
    {
        out = answer(
            read.request,
            format!(
                r#"{{"token":{}}}"#,
                token_json(3, "usd-issuer", 7, 0, 0)
            ),
            41,
        );
    }
    let form: api::Form = reply_to(&out, 4).unwrap();
    assert_eq!(
        form.parts,
        [25, 50, 75, 100],
        "percent of what the wallet holds"
    );
    let estimate: api::Estimate =
        reply_to(&ask(5, "estimate", psio::to_pssz(&(deposit.clone(),))), 5).unwrap();
    assert_eq!(estimate.problem, "");
    assert_eq!(estimate.amount, "27.7722", "half of 55.5444");
    assert!(
        estimate
            .lines
            .iter()
            .any(|l| l.label == "Your wallet has" && l.text == "55.5444 USD"),
        "{:?}",
        estimate.lines
    );
    let too_much: api::Estimate = reply_to(
        &ask(
            6,
            "estimate",
            psio::to_pssz(&(api::Draft {
                amount: "60".to_string(),
                ..deposit.clone()
            },)),
        ),
        6,
    )
    .unwrap();
    assert_eq!(too_much.problem, "Your wallet has 55.5444 USD.");
    // An order, an estimate, the user's lists, a claim scan: the rest of a session.
    let buy = api::Draft {
        kind: "limit".to_string(),
        market: 7,
        side: true,
        price: "64000".to_string(),
        amount: "0.001".to_string(),
        ..api::Draft::default()
    };
    let mut out = ask(7, "estimate", psio::to_pssz(&(buy,)));
    while let Some(read) = out
        .iter()
        .find(|e| e.to == HOST && e.method == "read")
        .cloned()
    {
        out = answer(
            read.request,
            format!(
                r#"{{"funds":[{{"token":3,"held":"0","opened":true,"frozen":false,"owed":"0","short":"0"}}],"t3":{}}}"#,
                token_json(3, "usd-issuer", 7, 0, 0)
            ),
            41,
        );
    }
    reply_to::<api::Estimate>(&out, 7).unwrap();
    let out = ask(8, "settle_all", psio::to_pssz(&(String::new(),)));
    let (request, _) = the_read(&out);
    answer(
        request,
        r#"{"claims":{"edges":[],"pageInfo":{"hasNextPage":false,"hasPreviousPage":false}}}"#
            .to_string(),
        41,
    );

    // THE RULE. Everything that left the plugin for the host:
    let left = LEFT.with(|l| l.borrow().clone());
    assert!(
        left.iter().filter(|e| e.method == "read").count() >= 4,
        "the session read the node: {}",
        left.len()
    );
    let digits = |n: u64| n.to_string();
    for e in &left {
        let text = String::from_utf8_lossy(&e.body).to_string();
        let said = |needle: &[u8]| e.body.windows(needle.len()).any(|w| w == needle);
        // No balance: not as text (its units, or the decimal text the
        // wallet gave), not as a packed number.
        for balance in [777_123u64, 555_444] {
            assert!(
                !text.contains(&digits(balance)) && !said(&balance.to_le_bytes()),
                "{} to {} carries a balance: {text}",
                e.method,
                e.to
            );
        }
        for balance in ["77.7123", "55.5444"] {
            assert!(
                !text.contains(balance),
                "{} to {} carries a balance: {text}",
                e.method,
                e.to
            );
        }
        // No token known only through the grant (4242: no market on the
        // screen was opened, deposited or traded in it).
        assert!(
            !text.contains("4242") && !said(&4242u32.to_le_bytes()),
            "{} to {} names a token known through the grant: {text}",
            e.method,
            e.to
        );
        // No acceptance.
        for word in ["accepted", "rejected", "acceptance", "Your market"] {
            assert!(
                !text.contains(word),
                "{} to {} says {word}: {text}",
                e.method,
                e.to
            );
        }
        // And nothing of it is stored: the plugin keeps it in memory.
        assert!(
            !e.method.starts_with("table_")
                || !(text.contains("777123") || text.contains("rejected")),
            "{}",
            e.method
        );
    }
    // Nothing went anywhere but the host and the wallet's plugin.
    assert!(
        left.iter().all(|e| e.to == HOST),
        "{:?}",
        left.iter().map(|e| e.to.clone()).collect::<Vec<_>>()
    );
}

/// THE WALLET AS IT IS: its lists are connections of at most a page each,
/// read here to their end; and until the user has decided, `request_read`
/// fails `needs-user`, which is the view's answer unchanged (it names the
/// wallet and the request, so the view can lead the user there) and from
/// which nothing is concluded.
#[test]
fn the_wallets_lists_are_read_to_their_end_and_an_undecided_request_is_the_views_answer() {
    start("alice");
    // Not asked yet: the line and its button. She presses it; the wallet
    // has put the question to her and she has not answered.
    wallet(|w| {
        *w = Wallet {
            grant: "none",
            ..Wallet::default()
        }
    });
    assert_eq!(
        reply_to::<api::Access>(&ask(1, "access", psio::to_pssz(&())), 1)
            .unwrap()
            .state,
        "none"
    );
    let out = ask(2, "grant", psio::to_pssz(&()));
    let undecided = reply_to::<api::Access>(&out, 2).unwrap_err();
    assert!(
        undecided.starts_with("needs-user: tokens tokens-17: "),
        "{undecided}"
    );
    assert!(
        !events_of(&out).contains(&"access_changed"),
        "nothing changed: {out:?}"
    );
    // Still not granted, and still to be asked for: not "refused", not "off".
    let access: api::Access = reply_to(&ask(3, "access", psio::to_pssz(&())), 3).unwrap();
    assert_eq!(
        (access.state.as_str(), access.button.as_str()),
        (
            "none",
            "Let the exchange read your balances to show your markets"
        )
    );
    // She allows it in the wallet and comes back: asked again, granted.
    // Her lists are longer than a page of the wallet's (two rows here):
    // every page is read. The rejection and the balance that mark the
    // markets below are on the last pages.
    wallet(|w| {
        *w = Wallet {
            grant: "none",
            on_request: "granted",
            balances: vec![(2, 1), (3, 555_444), (4242, 777_123)],
            tokens: vec![
                (2, "accepted"),
                (3, "accepted"),
                (6, "accepted"),
                (4242, "accepted"),
                (5, "rejected"),
            ],
            page_rows: 2,
            ..Wallet::default()
        }
    });
    let out = ask(4, "grant", psio::to_pssz(&()));
    assert!(events_of(&out).contains(&"access_changed"));
    assert_eq!(reply_to::<api::Access>(&out, 4).unwrap().state, "granted");
    let asked = WALLET.with(|w| w.borrow().asked.clone());
    assert_eq!(
        asked.iter().filter(|m| *m == "acceptances").count(),
        3,
        "five rows, two a page: {asked:?}"
    );
    assert_eq!(
        asked.iter().filter(|m| *m == "balances_of_user").count(),
        2,
        "three rows, two a page: {asked:?}"
    );
    let out = ask(5, "markets", psio::to_pssz(&(Page::first(100),)));
    let (request, _) = the_read(&out);
    let listed: Connection<api::Market> =
        reply_to(&answer(request, three_markets(), 40), 5).unwrap();
    let rows: Vec<(u64, bool, &str)> = listed
        .nodes()
        .map(|m| (m.id, m.yours, m.mark.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            (7, true, "Your market"),
            (9, true, "Your market"),
            (8, false, "You rejected Q5's terms")
        ]
    );
    // A balance is the wallet's decimal text, turned into units here: a
    // deposit of half of 55.5444 USD.
    open(&[(64_990, 194_970)], &[(65_010, 20_000)], false, 41);
    let deposit = api::Draft {
        kind: "deposit".to_string(),
        market: 7,
        token: 3,
        amount: "50%".to_string(),
        ..api::Draft::default()
    };
    let mut out = ask(6, "form", psio::to_pssz(&(deposit.clone(),)));
    while let Some(read) = out
        .iter()
        .find(|e| e.to == HOST && e.method == "read")
        .cloned()
    {
        out = answer(
            read.request,
            format!(
                r#"{{"token":{}}}"#,
                token_json(3, "usd-issuer", 7, 0, 0)
            ),
            41,
        );
    }
    reply_to::<api::Form>(&out, 6).unwrap();
    let estimate: api::Estimate =
        reply_to(&ask(7, "estimate", psio::to_pssz(&(deposit,))), 7).unwrap();
    assert_eq!(
        (estimate.problem.as_str(), estimate.amount.as_str()),
        ("", "27.7722")
    );
    // Revoked in the wallet: the next single read fails `not-granted`,
    // and the exchange is back to "cannot see", holding nothing back.
    let buy = api::Draft {
        kind: "market".to_string(),
        market: 7,
        side: true,
        amount: "100".to_string(),
        ..api::Draft::default()
    };
    start("bob");
    wallet(|w| {
        *w = Wallet {
            grant: "granted",
            tokens: vec![(3, "accepted")],
            ..Wallet::default()
        }
    });
    open(&[(64_990, 194_970)], &[(65_010, 20_000)], false, 40);
    assert_eq!(
        reply_to::<api::Form>(&ask(2, "form", psio::to_pssz(&(buy.clone(),))), 2)
            .unwrap()
            .problem,
        "Accept BTC's terms to trade it."
    );
    wallet(|w| w.grant = "none");
    let unseen: api::Form = reply_to(&ask(3, "form", psio::to_pssz(&(buy,))), 3).unwrap();
    assert_eq!(
        (unseen.problem.as_str(), unseen.notice.as_str()),
        (
            "",
            "The exchange cannot see whether you accepted BTC's terms."
        )
    );
}

/// A token whose issuer's contract answers for its transfers is paid by
/// the exchange in a transaction of its own, which the plugin sends right
/// after the action: applied, or refused and said so, the action stands.
#[test]
fn what_is_kept_of_a_proxied_token_is_collected_in_a_transaction_of_its_own() {
    use psibase_client_plugin::host::Applied;
    start("alice");
    // Market 7 with BTC (token 2) proxied.
    let out = ask(1, "open", psio::to_pssz(&(7u64,)));
    let (request, _) = the_read(&out);
    let proxied = MARKET.replace(
        r#""baseToken":{"id":2,"precision":8,"issuer":"btc-issuer"}"#,
        &format!(r#""baseToken":{}"#, token_json(2, "mint", 16, 1, 1)),
    );
    answer(
        request,
        format!(
            r#"{{"market":{proxied},"bids":{},"asks":{}}}"#,
            side(&[], false),
            side(&[], false)
        ),
        40,
    );
    let applied = |block: u32| {
        psio::to_pssz(&Applied {
            id: "ab".repeat(32),
            block: Some(Stamp {
                number: block,
                id: format!("id{block}"),
            }),
            ..Default::default()
        })
    };
    let run = |request: u64, refuse: bool| -> api::Receipt {
        let mut out = ask(
            request,
            "trade",
            psio::to_pssz(&(7u64, false, 1_000u64, 0u64, 16u32)),
        );
        let mut submits = 0;
        for _ in 0..8 {
            if let Some(reply) = out.iter().find(|e| e.in_reply_to == Some(request)) {
                assert_eq!(
                    reply.method,
                    OK,
                    "{:?}",
                    String::from_utf8_lossy(&reply.body)
                );
                break;
            }
            let asked = out
                .iter()
                .find(|e| e.to == HOST && e.request != 0)
                .unwrap_or_else(|| panic!("waits for nothing: {out:?}"))
                .clone();
            out = match asked.method.as_str() {
                "submit" => {
                    submits += 1;
                    let text = String::from_utf8_lossy(&asked.body).to_string();
                    if submits == 1 {
                        assert!(
                            text.contains("trade") && !text.contains("collect"),
                            "the trade alone: {text:?}"
                        );
                        broker::reply(plugin, asked.request, OK, applied(50));
                    } else {
                        assert!(
                            text.contains("collect") && !text.contains("trade"),
                            "the collect alone: {text:?}"
                        );
                        if refuse {
                            broker::reply(
                                plugin,
                                asked.request,
                                psibase_client_plugin::envelope::ERROR,
                                psio::to_pssz(&"mint: refused".to_string()),
                            );
                        } else {
                            broker::reply(plugin, asked.request, OK, applied(51));
                        }
                    }
                    sent()
                }
                // What is kept for her in BTC after the trade.
                "read" | "read_at" => answer(
                    asked.request,
                    format!(
                        r#"{{"funds":[{{"token":2,"held":"0","opened":false,"frozen":false,"owed":"1500","short":"0"}}],"t2":{}}}"#,
                        token_json(2, "mint", 16, 1, 1)
                    ),
                    50,
                ),
                "table_get" | "table_put" | "table_range" | "table_erase" => {
                    broker::reply(plugin, asked.request, OK, psio::to_pssz(&None::<Vec<u8>>));
                    sent()
                }
                other => panic!("asked the host for {other}: {asked:?}"),
            };
        }
        assert_eq!(submits, 2, "two transactions");
        reply_to(&out, request).unwrap()
    };
    let paid = run(2, false);
    assert_eq!(
        paid.note,
        " · BTC paid in a transaction of its own (block 51)"
    );
    assert!(paid.text.ends_with(&paid.note) && paid.block == 50);
    let kept = run(3, true);
    assert_eq!(kept.note, " · BTC is kept for you: its payment was refused (mint: refused). Collect proceeds tries again.");
    assert_eq!(kept.block, 50, "the trade was applied all the same");
}

#[test]
fn collecting_takes_what_a_book_owes_once_it_can_be_paid() {
    start("alice");
    let out = ask(1, "settle_all", psio::to_pssz(&(String::new(),)));
    let (request, _) = the_read(&out);
    // Two payouts owed to her: one that can be paid now, one whose token
    // is still short (the query answers nothing for it).
    let claim = |cursor: &str, market: u64, token: u32, amount: u64| {
        format!(
            r#"{{"cursor":"{cursor}","node":{{"action":"collect","market":"{market}","side":true,"price":"0","generation":"{token}","base":{token},"baseAmount":"{amount}","quote":3,"quoteAmount":"0"}}}}"#
        )
    };
    let out = answer(
        request,
        format!(
            r#"{{"claims":{{"edges":[{},{}],"pageInfo":{{"hasNextPage":false,"hasPreviousPage":false,"startCursor":"w:7/2","endCursor":"w:8/5"}}}}}}"#,
            claim("w:7/2", 7, 2, 1_900),
            claim("w:8/5", 8, 5, 0)
        ),
        40,
    );
    // It goes in a transaction of its own (the token's issuer's contract
    // may refuse it, and must not fail the user's other claims with it).
    let submit = out
        .iter()
        .find(|e| e.to == HOST && e.method == "submit")
        .unwrap_or_else(|| panic!("nothing was sent: {out:?}"));
    let body = String::from_utf8_lossy(&submit.body).to_string();
    assert_eq!(
        body.matches("collect").count(),
        1,
        "one action, of the payout that can be made: {body:?}"
    );
    // Its arguments: the market and the token.
    let packed = psio::to_pssz(&(7u64, 2u32));
    assert!(
        submit
            .body
            .windows(packed.len())
            .any(|w| w == packed.as_slice()),
        "{:?}",
        submit.body
    );
}

#[test]
fn a_token_is_called_what_the_wallets_plugin_calls_it_and_the_wallet_is_asked_once_a_token() {
    use tokens_client_api::TokenInfo;
    start("alice");
    exchange_client_plugin::names::forget();
    // The wallet's record of token 6 is asked of the wallet's plugin, and ITS label is shown, as given.
    let wallets = TokenInfo {
        id: 6,
        label: "psi".to_string(),
        ..TokenInfo::default()
    };
    let read_token = |request: u64| -> (api::Token, usize) {
        broker::request(plugin, VIEW, request, "token", psio::to_pssz(&(6u32,)));
        let out = broker::sent();
        // (Held from the first time: answered with nothing asked of anybody.)
        if out.iter().any(|e| e.in_reply_to == Some(request)) {
            return (
                reply_to::<Option<api::Token>>(&out, request)
                    .unwrap()
                    .unwrap(),
                0,
            );
        }
        let (asked, _) = the_read(&out);
        let stamped = Stamped {
            body: format!(
                r#"{{"data":{{"token":{}}}}}"#,
                token_json(6, "psi", 7, 0, 0)
            )
            .into_bytes(),
            block: Some(Stamp {
                number: 40,
                id: "id40".to_string(),
            }),
        };
        broker::reply(plugin, asked, OK, psio::to_pssz(&stamped));
        let mut asked_of_wallet = 0;
        let mut all = Vec::new();
        loop {
            let more = broker::sent();
            if more.is_empty() {
                break;
            }
            for e in more {
                if e.to == "tokens" && e.method == "token" && e.in_reply_to.is_none() {
                    assert_eq!(psio::from_pssz::<(u32,)>(&e.body).unwrap().0, 6);
                    asked_of_wallet += 1;
                    broker::reply(plugin, e.request, OK, psio::to_pssz(&Some(wallets.clone())));
                } else {
                    all.push(e);
                }
            }
        }
        (
            reply_to::<Option<api::Token>>(&all, request)
                .unwrap()
                .unwrap(),
            asked_of_wallet,
        )
    };
    let (token, asked) = read_token(1);
    assert_eq!(
        (token.label.clone(), asked),
        (wallets.label.clone(), 1),
        "shown as the wallet's label, as given"
    );
    assert!(token.say.starts_with(&wallets.label), "{}", token.say);
    // Met again: the wallet is not asked again.
    let (again, asked) = read_token(2);
    assert_eq!((again.label, asked), (wallets.label, 0));
    // Nothing in this plugin composes an issuer's name of a token.
    for source in [
        include_str!("../src/query.rs"),
        include_str!("../src/names.rs"),
        include_str!("../src/logic.rs"),
    ] {
        assert!(
            !source.contains("{issuer}.#"),
            "the plugin works a token's name out itself"
        );
    }
    exchange_client_plugin::names::forget();
}
