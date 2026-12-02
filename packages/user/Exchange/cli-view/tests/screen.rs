//! The view without a client: keys and the plugin's replies and events are
//! delivered by hand, and the frames it sends are read back as text.

use exchange_cli_view::__dispatcher as view;
use exchange_client_api::{self as api};
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};
use psibase_client_plugin::{Connection, Edge, PageInfo};

const PLUGIN: &str = "exchange";

fn text(frame: &Frame) -> String {
    let mut rows = vec![vec![' '; frame.cols as usize]; frame.rows as usize];
    for run in &frame.runs {
        for (i, ch) in run.text.chars().enumerate() {
            if let Some(cell) = rows[run.y as usize].get_mut(run.x as usize + i) {
                *cell = ch;
            }
        }
    }
    rows.into_iter().map(|r| r.into_iter().collect::<String>().trim_end().to_string()).collect::<Vec<_>>().join("\n")
}

/// The last frame among what was sent (its text, and the frame), and the
/// requests to the plugin.
fn sent() -> (Option<(String, Frame)>, Vec<Envelope>) {
    let sent = client::sent();
    let frame = sent.iter().rev().find(|e| e.to == HOST && e.method == "frame").map(|e| {
        let frame = psio::from_pssz::<(Frame,)>(&e.body).unwrap().0;
        (text(&frame), frame)
    });
    // A view sends to its own app's plugin and to the screen, nothing else.
    assert!(sent.iter().all(|e| e.to == HOST || e.to == PLUGIN), "{sent:?}");
    (frame, sent.into_iter().filter(|e| e.to == PLUGIN).collect())
}

fn key(code: &str) -> (Option<(String, Frame)>, Vec<Envelope>) {
    client::request(view, HOST, 0, "key", psio::to_pssz(&(Key { code: code.to_string(), ctrl: false, alt: false },)));
    sent()
}

fn reply<T: psio::pssz::PsszPack<psio::Pssz>>(request: &Envelope, value: &T) -> (Option<(String, Frame)>, Vec<Envelope>) {
    client::reply(view, request.request, OK, psio::to_pssz(value));
    sent()
}

fn one<'a>(asked: &'a [Envelope], method: &str) -> &'a Envelope {
    asked.iter().find(|e| e.method == method).unwrap_or_else(|| panic!("no {method} in {asked:?}"))
}

fn page<T>(nodes: Vec<T>, more: bool, before: bool) -> Connection<T> {
    let edges: Vec<Edge<T>> = nodes.into_iter().enumerate().map(|(i, node)| Edge { cursor: format!("c{i}"), node }).collect();
    Connection {
        page_info: PageInfo {
            has_next_page: more,
            has_previous_page: before,
            start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
            end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
        },
        edges,
        block: 40,
    }
}

fn market(id: u64, pair: &str) -> api::Market {
    let (base, quote) = pair.split_once('/').unwrap();
    api::Market {
        id,
        pair: pair.to_string(),
        base: api::Token { id: 2, symbol: base.to_string(), precision: 8 },
        quote: api::Token { id: 3, symbol: quote.to_string(), precision: 4 },
        price: "65,000".to_string(),
        base_liquidity: "1".to_string(),
        quote_liquidity: "65,000".to_string(),
        min_size: "0.0001".to_string(),
        price_step: "1".to_string(),
        mode: "Spot only".to_string(),
        spread: "20".to_string(),
        spread_percent: "0.0307%".to_string(),
        price_precision: 0,
        block: 40,
        ..api::Market::default()
    }
}

fn level(bid: bool, ticks: u64, price: &str) -> api::Level {
    api::Level { market: 7, bid, price_ticks: ticks, price: price.to_string(), size_text: "0.0003".to_string(), total_base_text: "0.0003".to_string(), ..api::Level::default() }
}

fn bar(time: u64, open: u64, high: u64, low: u64, close: u64, complete: bool) -> api::Candle {
    api::Candle {
        time,
        open: open.to_string(),
        high: high.to_string(),
        low: low.to_string(),
        close: close.to_string(),
        close_text: close.to_string(),
        volume: "5".to_string(),
        volume_text: "0.5".to_string(),
        trades: 3,
        complete,
        label: format!("00:{:02}:00", time / 60),
        ..api::Candle::default()
    }
}

/// The view on a screen of 110 by 30, with two markets listed.
fn start(user: &str) -> String {
    client::reset();
    client::login(view, user, PLUGIN, "c0ffee");
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(110u16, 30u16)));
    let (_, asked) = sent();
    let (_, asked) = reply(one(&asked, "summary"), &api::Summary { user: user.to_string(), ..api::Summary::default() });
    let (frame, asked) = reply(one(&asked, "markets"), &page(vec![market(7, "BTC/USD"), market(9, "ETH/USD")], false, false));
    assert!(asked.is_empty(), "{asked:?}");
    frame.unwrap().0
}

/// Opens the first market: the book screen, with its book and executions.
fn open() -> (String, Frame) {
    let (_, asked) = key("Enter");
    assert_eq!(psio::from_pssz::<(u64,)>(&one(&asked, "open").body).unwrap().0, 7);
    let (_, asked) = reply(one(&asked, "open"), &market(7, "BTC/USD"));
    let (_, asked) = reply(one(&asked, "market"), &market(7, "BTC/USD"));
    let (_, asked) = reply(one(&asked, "book"), &page(vec![level(true, 64_990, "64,990"), level(true, 64_900, "64,900")], false, false));
    let (_, asked) = reply(one(&asked, "book"), &page(vec![level(false, 65_010, "65,010")], true, false));
    let trade = api::Trade { id: 9, sell: true, price: "65,000".to_string(), size: "0.5".to_string(), time: "06:00:07".to_string(), kind: "trade".to_string() };
    let (frame, asked) = reply(one(&asked, "trades"), &page(vec![trade], false, false));
    assert!(asked.is_empty(), "{asked:?}");
    frame.unwrap()
}

#[test]
fn the_markets_are_listed_and_each_row_and_each_tab_can_be_pointed_at() {
    client::reset();
    client::login(view, "", PLUGIN, "c0ffee");
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(110u16, 30u16)));
    let (_, asked) = sent();
    let (_, asked) = reply(one(&asked, "summary"), &api::Summary::default());
    let (frame, _) = reply(one(&asked, "markets"), &page(vec![market(7, "BTC/USD"), market(9, "ETH/USD")], true, false));
    let (screen, frame) = frame.unwrap();
    assert!(screen.contains(" 1 Markets ") && screen.contains(" 4 Mine"), "{screen}");
    assert!(screen.contains("▸ 7      BTC/USD") && screen.contains("  9      ETH/USD") && screen.contains("and more (m)"), "{screen}");
    let hits = frame.hits.clone().unwrap_or_default();
    let key_at = |x: u16, y: u16| hits.iter().find(|h| y >= h.y && y < h.y + h.rows && x >= h.x && x < h.x + h.cols).map(|h| h.key.as_str());
    assert_eq!(key_at(2, 0), Some("1"));
    assert_eq!(key_at(14, 0), Some("2"));
    let second = screen.lines().position(|l| l.contains("ETH/USD")).unwrap() as u16;
    assert_eq!(key_at(5, second), Some("row:1"));
    // Pointing at a row opens that market.
    let (_, asked) = key("row:1");
    assert_eq!(psio::from_pssz::<(u64,)>(&one(&asked, "open").body).unwrap().0, 9);
}

#[test]
fn a_market_opens_on_its_book_with_the_asks_above_the_bids_and_the_executions_beside() {
    start("");
    let (screen, frame) = open();
    assert!(screen.contains("BTC/USD  #7  65,000") && screen.contains("as of block 40"), "{screen}");
    let line = |what: &str| screen.lines().position(|l| l.contains(what)).unwrap_or_else(|| panic!("no {what} in\n{screen}"));
    assert!(line("65,010") < line("spread 20 (0.0307%)") && line("spread 20") < line("64,990") && line("64,990") < line("64,900"), "{screen}");
    assert!(screen.lines().any(|l| l.contains("65,000") && l.contains("0.5") && l.contains("06:00:07")), "{screen}");
    assert!(screen.contains("more depth (m)"));
    // A level can be pointed at.
    let hits = frame.hits.unwrap_or_default();
    assert!(hits.iter().any(|h| h.key == "level:1:64990" && h.y as usize == line("64,990")), "{hits:?}");
    // What the plugin holds changed: the view reads it again, and nothing else.
    client::request(view, PLUGIN, 0, "book_changed", psio::to_pssz(&(7u64,)));
    let (_, asked) = sent();
    assert_eq!(asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(), ["market"]);
    // `r` has the plugin read the node again.
    let (_, asked) = reply(one(&asked, "market"), &market(7, "BTC/USD"));
    let (_, asked) = reply(one(&asked, "book"), &page(Vec::<api::Level>::new(), false, false));
    reply(one(&asked, "book"), &page(Vec::<api::Level>::new(), false, false));
    let (_, asked) = key("r");
    assert_eq!(asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(), ["refresh"]);
    // Esc goes back to the markets; there, it leaves.
    let (frame, _) = key("Esc");
    assert!(frame.unwrap().0.contains("▸ 7      BTC/USD"));
    client::request(view, HOST, 0, "key", psio::to_pssz(&(Key { code: "Esc".to_string(), ctrl: false, alt: false },)));
    assert!(client::sent().iter().any(|e| e.to == HOST && e.method == "quit"));
}

#[test]
fn bars_are_drawn_as_characters_with_controls_to_point_at() {
    start("");
    open();
    let (_, asked) = key("3");
    let asked_for = psio::from_pssz::<(u64, u32, psibase_client_plugin::Page)>(&one(&asked, "candles").body).unwrap();
    // The latest bars of a minute, as many as the zoom shows.
    assert_eq!((asked_for.0, asked_for.1, asked_for.2.last, asked_for.2.before.clone()), (7, 60, Some(60), None));
    let bars = vec![bar(60, 110, 200, 100, 190, true), bar(120, 190, 195, 120, 130, false)];
    let (frame, _) = reply(one(&asked, "candles"), &page(bars, false, true));
    let (screen, frame) = frame.unwrap();
    assert!(screen.contains('█') && screen.contains('▒') && screen.contains('│'), "{screen}");
    assert!(screen.contains(" 1m ") && screen.contains("60 bars") && screen.contains("< older") && !screen.contains("> latest"), "{screen}");
    assert!(screen.contains("vol BTC") && screen.contains("00:01:00") && screen.contains("00:02:00"), "{screen}");
    assert!(screen.contains("close 130 USD") && screen.contains("(this bar is still open)"), "{screen}");
    // The bars are at the right edge of the chart, one column each.
    let body = screen.lines().find(|l| l.contains('▒')).unwrap();
    assert!(body.trim_end().ends_with("█▒") || body.trim_end().ends_with('▒'), "{body}");
    let hits = frame.hits.unwrap_or_default();
    for key in ["bar:0", "bar:4", "-", "+", "<"] {
        assert!(hits.iter().any(|h| h.key == key && h.y == 2), "{key} in {hits:?}");
    }
    // Older: the bars before the oldest one shown.
    let (_, asked) = key("<");
    let asked_for = psio::from_pssz::<(u64, u32, psibase_client_plugin::Page)>(&one(&asked, "candles").body).unwrap();
    assert_eq!(asked_for.2.before.as_deref(), Some("c0"));
    let (frame, _) = reply(one(&asked, "candles"), &page(vec![bar(0, 100, 100, 100, 100, true)], true, false));
    let screen = frame.unwrap().0;
    assert!(screen.contains("> latest") && !screen.contains("< older"), "{screen}");
    // Another bar length: read again, from the latest.
    let (_, asked) = key("]");
    let asked_for = psio::from_pssz::<(u64, u32, psibase_client_plugin::Page)>(&one(&asked, "candles").body).unwrap();
    assert_eq!((asked_for.1, asked_for.2.before), (3600, None));
    let (frame, _) = reply(one(&asked, "candles"), &page(Vec::<api::Candle>::new(), false, false));
    assert!(frame.unwrap().0.contains("No bars"));
}

#[test]
fn what_is_the_users_own_needs_somebody_signed_in() {
    start("");
    let (frame, asked) = key("4");
    assert!(asked.is_empty(), "{asked:?}");
    assert!(frame.unwrap().0.contains("Sign in to see what is yours."));
}

#[test]
fn what_is_the_users_own_is_listed_by_kind() {
    start("alice");
    let (_, asked) = key("4");
    let order = api::Order { market: 7, pair: "BTC/USD".to_string(), bid: true, price: "64,990".to_string(), remaining: "0.0003 BTC".to_string(), status: "open".to_string(), ..api::Order::default() };
    let (frame, _) = reply(one(&asked, "orders"), &page(vec![order], false, false));
    let (screen, frame) = frame.unwrap();
    assert!(screen.lines().any(|l| l.contains("BTC/USD") && l.contains("Buy") && l.contains("64,990") && l.contains("0.0003 BTC") && l.contains("open")), "{screen}");
    assert!(frame.hits.unwrap_or_default().iter().any(|h| h.key == "kind:1"));
    // The next kind, by its region's key.
    let (_, asked) = key("kind:1");
    let stop = api::Stop { generation: 12, pair: "BTC/USD".to_string(), sell: true, trigger: "60,000".to_string(), remaining: "0.0001 BTC".to_string(), status: "armed".to_string(), ..api::Stop::default() };
    let (frame, _) = reply(one(&asked, "stops"), &page(vec![stop], true, false));
    let screen = frame.unwrap().0;
    assert!(screen.lines().any(|l| l.contains("Sell stop") && l.contains("60,000") && l.contains("armed")) && screen.contains("and more (m)"), "{screen}");
}

#[test]
fn a_failure_is_said_in_its_words() {
    start("");
    let (_, asked) = key("/");
    assert!(asked.is_empty());
    key("4");
    let (frame, _) = key("2");
    assert!(frame.unwrap().0.contains("Open market number: 42_"));
    let (_, asked) = key("Enter");
    let open = one(&asked, "open");
    assert_eq!(psio::from_pssz::<(u64,)>(&open.body).unwrap().0, 42);
    client::reply(view, open.request, psibase_client_plugin::envelope::ERROR, psio::to_pssz(&"there is no market 42".to_string()));
    assert!(sent().0.unwrap().0.contains("there is no market 42"));
}
