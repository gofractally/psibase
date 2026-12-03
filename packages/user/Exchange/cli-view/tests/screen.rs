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

// ---- tickets and actions ----

fn draft_of(request: &Envelope) -> api::Draft {
    psio::from_pssz::<(api::Draft,)>(&request.body).unwrap().0
}

fn estimate(action: &str, lines: &[(&str, &str)], problem: &str) -> api::Estimate {
    api::Estimate {
        lines: lines.iter().map(|(label, text)| api::Line { label: label.to_string(), text: text.to_string() }).collect(),
        problem: problem.to_string(),
        available: "5 BTC".to_string(),
        amount: String::new(),
        action: action.to_string(),
    }
}

fn receipt(block: u32) -> api::Receipt {
    api::Receipt { id: "ab".repeat(32), block }
}

fn refuse(request: &Envelope, words: &str) -> (Option<(String, Frame)>, Vec<Envelope>) {
    client::reply(view, request.request, psibase_client_plugin::envelope::ERROR, psio::to_pssz(&words.to_string()));
    sent()
}

fn keys_of(frame: &Frame) -> Vec<String> {
    frame.hits.clone().unwrap_or_default().into_iter().map(|h| h.key).collect()
}

/// Types characters into the ticket's field, answering each estimate.
fn typed(text: &str, answer: &api::Estimate) -> (String, Frame, api::Draft) {
    let mut last = None;
    for ch in text.chars() {
        let (_, asked) = key(&ch.to_string());
        let request = one(&asked, "estimate").clone();
        let (frame, _) = reply(&request, answer);
        last = Some((frame.unwrap(), draft_of(&request)));
    }
    let ((screen, frame), draft) = last.unwrap();
    (screen, frame, draft)
}

#[test]
fn a_level_pointed_at_opens_a_limit_ticket_that_shows_its_estimate_and_says_applied_in_its_block() {
    start("alice");
    open();
    // An offer pointed at: a ticket to buy at its price.
    let (frame, asked) = key("level:0:65010");
    let draft = draft_of(one(&asked, "estimate"));
    assert_eq!((draft.kind.as_str(), draft.side, draft.ticks, draft.price.as_str(), draft.market), ("limit", true, 65_010, "65010", 7));
    let screen = frame.unwrap().0;
    assert!(screen.contains("Place an order   BTC/USD") && screen.contains("Limit price") && screen.contains("[ 65010"), "{screen}");
    let (frame, _) = reply(one(&asked, "estimate"), &estimate("Buy BTC", &[], "Size must be a positive decimal number."));
    let (screen, frame) = frame.unwrap();
    assert!(screen.contains("Size must be a positive decimal number.") && screen.contains("Available in your trading balance") && screen.contains("5 BTC"), "{screen}");
    // Every part of the ticket can be pointed at; the tabs cannot while a
    // digit is a figure.
    let keys = keys_of(&frame);
    for key in ["side:1", "side:0", "type:market", "type:limit", "type:stop", "field:0", "field:1", "pct:25", "pct:100", "Enter", "Esc"] {
        assert!(keys.iter().any(|k| k == key), "{key} in {keys:?}");
    }
    assert!(!keys.iter().any(|k| k == "1" || k == "2"), "{keys:?}");
    // The size is typed: each figure asks for the estimate again, and the
    // price a row gave stays in ticks until the price itself is typed.
    let lines = [("Size", "0.0005 BTC"), ("Order value", "32.505 USD")];
    let (screen, _, draft) = typed("0.0005", &estimate("Buy BTC", &lines, ""));
    assert_eq!((draft.amount.as_str(), draft.ticks), ("0.0005", 65_010));
    assert!(screen.contains("[ 0.0005_") && screen.contains("Order value") && screen.contains("32.505 USD") && screen.contains("Enter  Buy BTC"), "{screen}");
    assert!(screen.contains("nothing is done until the chain applies it"), "{screen}");
    // Sent: refused in the service's words, the ticket stays as it was.
    let (frame, asked) = key("Enter");
    assert!(frame.unwrap().0.contains("Sending…"));
    assert_eq!(draft_of(one(&asked, "place")).amount, "0.0005");
    let (frame, _) = refuse(one(&asked, "place"), "order smaller than execution lot");
    let screen = frame.unwrap().0;
    assert!(screen.contains("order smaller than execution lot") && screen.contains("[ 0.0005_") && screen.contains("Enter  Buy BTC"), "{screen}");
    // Sent again: applied. The ticket closes on the book; the receipt is
    // its block, and nothing is asked of the plugin because of it.
    let (_, asked) = key("Enter");
    let (frame, asked) = reply(one(&asked, "place"), &receipt(77));
    let screen = frame.unwrap().0;
    assert!(asked.is_empty(), "{asked:?}");
    assert!(screen.contains("Buy BTC: applied in block 77") && screen.contains("spread 20") && !screen.contains("Limit price"), "{screen}");
}

#[test]
fn a_spot_ticket_has_its_sides_its_three_kinds_and_parts_of_what_is_available() {
    start("alice");
    open();
    let (frame, asked) = key("b");
    let draft = draft_of(one(&asked, "estimate"));
    assert_eq!((draft.kind.as_str(), draft.side, draft.second.as_str()), ("market", true, "1.00"));
    let screen = frame.unwrap().0;
    assert!(screen.contains("Amount to spend") && screen.contains("Slippage limit") && screen.contains("USD"), "{screen}");
    // Half of what is available, by its region.
    let (_, asked) = key("pct:50");
    assert_eq!(draft_of(one(&asked, "estimate")).amount, "50%");
    let (frame, _) = reply(one(&asked, "estimate"), &estimate("Buy BTC", &[("Estimated receive", "0.0015 BTC"), ("Minimum receive", "0.0014 BTC")], ""));
    let screen = frame.unwrap().0;
    assert!(screen.contains("[ 50%") && screen.contains("Minimum receive") && screen.contains("0.0014 BTC"), "{screen}");
    // The other side; the next kinds by key and by region.
    let (frame, asked) = key("side:0");
    assert!(!draft_of(one(&asked, "estimate")).side && frame.unwrap().0.contains("Amount to sell"));
    let (frame, asked) = key("t");
    assert_eq!(draft_of(one(&asked, "estimate")).kind, "limit");
    assert!(frame.unwrap().0.contains("Limit price"));
    let (frame, asked) = key("type:stop");
    assert_eq!(draft_of(one(&asked, "estimate")).kind, "stop");
    let screen = frame.unwrap().0;
    assert!(screen.contains("Trigger price") && screen.contains("Amount to sell"), "{screen}");
    // The trigger is typed in the field in front; what the plugin says of
    // a trigger already reached is shown, and the ticket is not sent.
    let (screen, _, draft) = typed("66000", &estimate("Place sell stop", &[], "A sell stop must trigger further below the current market price."));
    assert_eq!((draft.price.as_str(), draft.amount.as_str()), ("66000", "50%"));
    assert!(screen.contains("A sell stop must trigger further below the current market price."), "{screen}");
    // The market moved: the estimate is asked for again.
    client::request(view, PLUGIN, 0, "market_changed", psio::to_pssz(&(7u64,)));
    let (_, asked) = sent();
    assert!(asked.iter().any(|e| e.method == "estimate"), "{asked:?}");
    // Esc closes the ticket, on the screen it was opened from.
    let (frame, _) = key("Esc");
    let screen = frame.unwrap().0;
    assert!(screen.contains("spread 20") && !screen.contains("Trigger price"), "{screen}");
    // The sell ticket, and the margin ticket with its own sides.
    let (_, asked) = key("s");
    assert!(!draft_of(one(&asked, "estimate")).side);
    key("Esc");
    let (frame, asked) = key("x");
    let draft = draft_of(one(&asked, "estimate"));
    assert_eq!((draft.kind.as_str(), draft.side), ("borrow", true));
    let screen = frame.unwrap().0;
    assert!(screen.contains("Open a margin loan") && screen.contains("Long BTC") && screen.contains("Short BTC") && screen.contains("Liquidation price") && screen.contains("Collateral"), "{screen}");
}

/// The view only draws: a figure goes to the plugin as typed, a point first
/// or last included (".001", "5."), and it is the plugin that reads it or
/// says why not (client-plugin/tests/amount-cases.json).
#[test]
fn a_figure_is_sent_to_the_plugin_as_typed_with_no_zero_put_before_its_point() {
    start("alice");
    open();
    let (_, asked) = key("s");
    reply(one(&asked, "estimate"), &estimate("Sell BTC", &[], ""));
    let (_, asked) = key("t");
    assert_eq!(draft_of(one(&asked, "estimate")).kind, "limit");
    reply(one(&asked, "estimate"), &estimate("Sell BTC", &[], ""));
    // The price, in the field in front; then the size.
    let (screen, _, draft) = typed(".5", &estimate("Sell BTC", &[], "Size must be a positive decimal number."));
    assert_eq!(draft.price, ".5");
    assert!(screen.contains("[ .5"), "{screen}");
    let (_, asked) = key("Tab");
    asked.iter().filter(|e| e.method == "estimate").for_each(|e| { reply(e, &estimate("Sell BTC", &[], "")); });
    let (screen, _, draft) = typed(".001", &estimate("Sell BTC", &[("Order value", "0.0005 USD")], ""));
    assert_eq!((draft.price.as_str(), draft.amount.as_str()), (".5", ".001"));
    assert!(screen.contains("[ .001") && screen.contains("Order value") && !screen.contains("must be"), "{screen}");
    key("Backspace");
    key("Backspace");
    key("Backspace");
    key("Backspace");
    let (_, _, draft) = typed("5.", &estimate("Sell BTC", &[], ""));
    assert_eq!(draft.amount, "5.");
    // What the plugin refuses is shown in its words.
    let (screen, _, draft) = typed(".", &estimate("Sell BTC", &[], "Size must be a positive decimal number."));
    assert_eq!(draft.amount, "5..");
    assert!(screen.contains("Size must be a positive decimal number."), "{screen}");
}

#[test]
fn nobody_signed_in_is_told_so_in_place_of_a_ticket() {
    start("");
    open();
    let (frame, asked) = key("b");
    assert!(asked.is_empty(), "{asked:?}");
    assert!(frame.unwrap().0.contains("Sign in to trade"));
}

#[test]
fn a_row_of_ones_own_is_chosen_and_acted_on() {
    start("alice");
    open();
    let (_, asked) = key("4");
    let order = |bid: bool, ticks: u64, price: &str| api::Order { market: 7, pair: "BTC/USD".to_string(), bid, price_ticks: ticks, price: price.to_string(), remaining: "0.0003 BTC".to_string(), status: "open".to_string(), ..api::Order::default() };
    let (frame, _) = reply(one(&asked, "orders"), &page(vec![order(false, 66_000, "66,000"), order(true, 64_000, "64,000")], false, false));
    let (screen, frame) = frame.unwrap();
    assert!(screen.contains("▸ BTC/USD") && screen.contains(" c Cancel ") && screen.contains(" s Settle ") && screen.contains(" e Collect everything"), "{screen}");
    let keys = keys_of(&frame);
    assert!(["own:0", "own:1", "c", "s", "e"].iter().all(|key| keys.iter().any(|k| k == key)), "{keys:?}");
    // The second row, pointed at; then cancelled.
    key("own:1");
    let (frame, asked) = key("c");
    assert_eq!(psio::from_pssz::<(u64, bool, u64)>(&one(&asked, "cancel").body).unwrap(), (7, true, 64_000));
    assert!(frame.unwrap().0.contains("Cancel order: sending…"));
    let (frame, asked) = reply(one(&asked, "cancel"), &receipt(80));
    // Nothing is read because of the reply: the row leaves when the
    // plugin says the positions changed.
    assert!(asked.is_empty(), "{asked:?}");
    let screen = frame.unwrap().0;
    assert!(screen.contains("Cancel order: applied in block 80") && screen.contains("64,000"), "{screen}");
    client::request(view, PLUGIN, 0, "positions_changed", psio::to_pssz(&()));
    let (_, asked) = sent();
    let (frame, _) = reply(one(&asked, "orders"), &page(vec![order(false, 66_000, "66,000")], false, false));
    assert!(!frame.unwrap().0.contains("64,000"));
    let (_, asked) = key("s");
    assert_eq!(psio::from_pssz::<(u64, bool, u64)>(&one(&asked, "settle").body).unwrap(), (7, false, 66_000));
    refuse(one(&asked, "settle"), "nothing to settle");
    // Stops: an armed one is cancelled, a triggered one claimed.
    let (_, asked) = key("kind:1");
    let stop = |generation: u64, status: &str| api::Stop { generation, market: 7, pair: "BTC/USD".to_string(), sell: true, trigger: "60,000".to_string(), status: status.to_string(), ..api::Stop::default() };
    let (frame, _) = reply(one(&asked, "stops"), &page(vec![stop(12, "armed"), stop(9, "filled")], false, false));
    let screen = frame.unwrap().0;
    assert!(screen.contains(" c Cancel ") && !screen.contains(" s Claim "), "{screen}");
    let (_, asked) = key("s");
    assert!(asked.is_empty(), "an armed stop has nothing to claim: {asked:?}");
    let (_, asked) = key("c");
    assert_eq!(psio::from_pssz::<(u64,)>(&one(&asked, "cancel_stop").body).unwrap().0, 12);
    reply(one(&asked, "cancel_stop"), &receipt(81));
    let (frame, _) = key("Down");
    assert!(frame.unwrap().0.contains(" s Claim "));
    let (_, asked) = key("s");
    assert_eq!(psio::from_pssz::<(u64,)>(&one(&asked, "claim_stop").body).unwrap().0, 9);
    reply(one(&asked, "claim_stop"), &receipt(82));
    // Loans: repaying is a ticket about that loan (its price in ticks, its
    // units); a liquidated one's surplus is claimed.
    let (_, asked) = key("kind:2");
    let loan = |ticks: u64, active: bool| api::Loan { market: 7, pair: "BTC/USD".to_string(), long: true, price_ticks: ticks, price: "50,000".to_string(), units: 3, owed: "15 USD".to_string(), active, ..api::Loan::default() };
    reply(one(&asked, "loans"), &page(vec![loan(50_000, true), loan(40_000, false)], false, false));
    let (_, asked) = key("p");
    let (frame, asked) = reply(one(&asked, "market"), &market(7, "BTC/USD"));
    let draft = draft_of(one(&asked, "estimate"));
    assert_eq!((draft.kind.as_str(), draft.side, draft.ticks, draft.owned, draft.amount.as_str()), ("repay", true, 50_000, 3, ""));
    assert!(frame.unwrap().0.contains("Amount to repay (empty: all)"));
    reply(one(&asked, "estimate"), &estimate("Repay and release collateral", &[("You repay", "15 USD")], ""));
    let (_, asked) = key("Enter");
    let (frame, _) = reply(one(&asked, "place"), &receipt(83));
    assert!(frame.unwrap().0.contains("Repay and release collateral: applied in block 83"));
    key("Down");
    let (_, asked) = key("s");
    assert_eq!(psio::from_pssz::<(u64, bool, u64)>(&one(&asked, "claim").body).unwrap(), (7, true, 40_000));
    reply(one(&asked, "claim"), &receipt(84));
    // Lending and liquidity: taking back is a ticket about those shares.
    let (_, asked) = key("kind:3");
    let share = |kind: &str, shares: u64| api::Share { market: 7, pair: "BTC/USD".to_string(), kind: kind.to_string(), base: false, shares, worth: "0.002 USD".to_string() };
    reply(one(&asked, "lending"), &page(vec![share("lending", 10)], false, false));
    let (_, asked) = key("u");
    let (_, asked) = reply(one(&asked, "market"), &market(7, "BTC/USD"));
    let draft = draft_of(one(&asked, "estimate"));
    assert_eq!((draft.kind.as_str(), draft.side, draft.owned), ("unlend", false, 10));
    key("Esc");
    let (_, asked) = key("kind:4");
    reply(one(&asked, "liquidity"), &page(vec![share("liquidity", 500)], false, false));
    let (_, asked) = key("u");
    let (frame, asked) = reply(one(&asked, "market"), &market(7, "BTC/USD"));
    let draft = draft_of(one(&asked, "estimate"));
    assert_eq!((draft.kind.as_str(), draft.owned, draft.amount.as_str()), ("remove_liquidity", 500, "100"));
    assert!(frame.unwrap().0.contains("Portion to remove"));
}

#[test]
fn funds_are_shown_from_the_plugin_and_everything_else_is_asked_for_there() {
    start("alice");
    open();
    let (_, asked) = key("5");
    assert_eq!(psio::from_pssz::<(Vec<u32>,)>(&one(&asked, "funds").body).unwrap().0, [2, 3]);
    let held = |id: u32, symbol: &str, text: &str| api::Funds { token: api::Token { id, symbol: symbol.to_string(), precision: 4 }, held: 5, held_text: text.to_string(), block: 41 };
    let (frame, _) = reply(one(&asked, "funds"), &vec![held(2, "BTC", "4.9995 BTC"), held(3, "USD", "50,000 USD")]);
    let (screen, frame) = frame.unwrap();
    assert!(screen.contains("what @exchange holds for @alice") && screen.contains("4.9995 BTC") && screen.contains("50,000 USD") && screen.contains("as of block 41"), "{screen}");
    assert!(screen.contains("not in your wallet"), "{screen}");
    let keys = keys_of(&frame);
    assert!(["d", "w", "e", "l", "a", "x", "L", "P", "R"].iter().all(|key| keys.iter().any(|k| k == key)), "{keys:?}");
    // What the exchange moved: the balances are asked of the plugin again
    // (it holds them; nothing is read from the node for it).
    client::request(view, PLUGIN, 0, "funds_changed", psio::to_pssz(&(3u32,)));
    let (_, asked) = sent();
    assert_eq!(asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(), ["funds"]);
    reply(one(&asked, "funds"), &vec![held(2, "BTC", "4.9995 BTC"), held(3, "USD", "49,000 USD")]);
    // A deposit: the open market's quote token, until another is typed.
    let (frame, asked) = key("d");
    let draft = draft_of(one(&asked, "estimate"));
    assert_eq!((draft.kind.as_str(), draft.token), ("deposit", 3));
    assert!(frame.unwrap().0.contains("from your wallet to your trading balance"));
    let lines = [("You deposit", "1.5 USD"), ("Asked by", "your client: the transfer is the wallet's, in one transaction")];
    let (screen, _, draft) = typed("1.5", &estimate("Deposit", &lines, ""));
    assert_eq!(draft.amount, "1.5");
    assert!(screen.contains("your client: the transfer is the wallet's"), "{screen}");
    let (_, asked) = key("Enter");
    // The user said no to their client: said, and the ticket stays.
    let (frame, _) = refuse(one(&asked, "place"), "declined");
    assert!(frame.unwrap().0.contains("declined"));
    key("Esc");
    let (_, asked) = key("w");
    assert_eq!(draft_of(one(&asked, "estimate")).kind, "withdraw");
    key("Esc");
    // Lending and liquidity tickets; the three housekeeping commands.
    let (frame, asked) = key("l");
    assert_eq!(draft_of(one(&asked, "estimate")).kind, "lend");
    let screen = frame.unwrap().0;
    assert!(screen.contains("BTC vault") && screen.contains("USD vault") && screen.contains("Amount to lend"), "{screen}");
    key("Esc");
    let (_, asked) = key("a");
    assert_eq!(draft_of(one(&asked, "estimate")).kind, "add_liquidity");
    key("Esc");
    let (_, asked) = key("L");
    assert_eq!(psio::from_pssz::<(u64, u32)>(&one(&asked, "liquidate").body).unwrap(), (7, 64));
    let (frame, _) = reply(one(&asked, "liquidate"), &receipt(90));
    assert!(frame.unwrap().0.contains("Process liquidations: applied in block 90"));
    let (_, asked) = key("P");
    reply(one(&asked, "process"), &receipt(91));
    let (_, asked) = key("R");
    let (frame, _) = refuse(one(&asked, "renew"), "close credit before renewal");
    assert!(frame.unwrap().0.contains("close credit before renewal"));
    // Collect everything: bounded stretches until the list is at its end.
    let (_, asked) = key("e");
    assert_eq!(psio::from_pssz::<(String,)>(&one(&asked, "settle_all").body).unwrap().0, "");
    let (_, asked) = reply(one(&asked, "settle_all"), &api::Settled { looked_at: 16, claimed: 2, next: "o:7/1/90".to_string(), receipt: Some(receipt(92)) });
    assert_eq!(psio::from_pssz::<(String,)>(&one(&asked, "settle_all").body).unwrap().0, "o:7/1/90");
    let (frame, asked) = reply(one(&asked, "settle_all"), &api::Settled { looked_at: 4, claimed: 0, next: String::new(), receipt: None });
    assert!(asked.is_empty(), "{asked:?}");
    let screen = frame.unwrap().0;
    assert!(screen.contains("Collected: 2 of 20 rows claimed in 1 transaction(s), the last applied in block 92."), "{screen}");
}

#[test]
fn a_new_market_is_a_ticket_of_two_tokens_and_four_figures() {
    start("alice");
    let (frame, asked) = key("n");
    let draft = draft_of(one(&asked, "estimate"));
    assert_eq!((draft.kind.as_str(), draft.market, draft.lot.as_str()), ("create_market", 0, "0.0001"));
    let (screen, frame) = frame.unwrap();
    for label in ["Create a new market", "Base token number", "Quote token number", "Base reserve", "Quote reserve", "Smallest order", "Price step"] {
        assert!(screen.contains(label), "{label} in {screen}");
    }
    assert!(keys_of(&frame).iter().any(|k| k == "field:5"));
    let none = estimate("Create market", &[], "Give the numbers of two tokens.");
    typed("2", &none);
    key("Tab");
    typed("3", &none);
    key("field:2");
    typed("0.01", &none);
    key("Down");
    let (_, _, draft) = typed("650", &estimate("Create market", &[("Market", "BTC/USD"), ("Opening price", "65,000 USD")], ""));
    assert_eq!((draft.token, draft.other, draft.amount.as_str(), draft.second.as_str()), (2, 3, "0.01", "650"));
    let (_, asked) = key("Enter");
    let (frame, _) = reply(one(&asked, "place"), &receipt(95));
    let screen = frame.unwrap().0;
    assert!(screen.contains("Create market: applied in block 95") && screen.contains("▸ 7      BTC/USD"), "{screen}");
}

fn history_row(id: &str, title: &str, role: &str, price: &str, paid: &str, received: &str) -> api::HistoryRow {
    api::HistoryRow {
        id: id.to_string(),
        market: 7,
        pair: "BTC/USD".to_string(),
        title: title.to_string(),
        role: role.to_string(),
        trade: !role.is_empty(),
        price: price.to_string(),
        paid: paid.to_string(),
        received: received.to_string(),
        when: "2026-12-03 00:00:00".to_string(),
        block: 77,
        ..api::HistoryRow::default()
    }
}

#[test]
fn the_history_is_a_screen_of_funds_with_older_rows_and_a_new_row_comes_by_its_event() {
    start("alice");
    let (_, asked) = key("5");
    let (frame, _) = reply(one(&asked, "funds"), &Vec::<api::Funds>::new());
    let (_, frame) = frame.unwrap();
    assert!(keys_of(&frame).iter().any(|k| k == "h"));
    let (_, asked) = key("h");
    let (market, page_asked) = psio::from_pssz::<(u64, psibase_client_plugin::Page)>(&one(&asked, "history").body).unwrap();
    assert_eq!((market, page_asked.first, page_asked.after), (0, Some(50), None));
    let rows = vec![history_row("900", "Sold", "taker", "65,000", "0.0003 BTC", "19.5 USD"), history_row("800", "Limit buy filled", "maker", "64,990", "", "0.0001 BTC")];
    let (frame, asked) = reply(one(&asked, "history"), &page(rows, true, false));
    assert!(asked.is_empty());
    let (screen, frame) = frame.unwrap();
    // Whose and where: names through the one helper, with their mark.
    assert!(screen.contains("what @alice did at @exchange"), "{screen}");
    assert!(screen.lines().any(|l| l.contains("2026-12-03 00:00:00") && l.contains("BTC/USD") && l.contains("Sold (taker)") && l.contains("65,000") && l.contains("77")), "{screen}");
    assert!(screen.lines().any(|l| l.contains("paid 0.0003 BTC · received 19.5 USD")), "{screen}");
    assert!(screen.lines().any(|l| l.contains("Limit buy filled (maker)")) && screen.lines().any(|l| l.trim() == "received 0.0001 BTC"), "{screen}");
    assert!(keys_of(&frame).iter().any(|k| k == "o"), "older ones can be asked for");
    // LIVE: a new row, whole, on top; the plugin is asked nothing.
    client::request(view, PLUGIN, 0, "history_added", psio::to_pssz(&(history_row("", "Bought", "taker", "65,010", "13 USD", "0.0002 BTC"),)));
    let (frame, asked) = sent();
    assert!(asked.is_empty(), "{asked:?}");
    let screen = frame.unwrap().0;
    let at = |what: &str| screen.lines().position(|l| l.contains(what)).unwrap_or_else(|| panic!("no {what} in {screen}"));
    assert!(at("Bought (taker)") < at("Sold (taker)"));
    // Older: the rows after the last one's cursor, under those shown.
    let (_, asked) = key("o");
    let (_, page_asked) = psio::from_pssz::<(u64, psibase_client_plugin::Page)>(&one(&asked, "history").body).unwrap();
    assert_eq!(page_asked.after.as_deref(), Some("c1"));
    let (frame, _) = reply(one(&asked, "history"), &page(vec![history_row("700", "Limit buy placed", "", "64,990", "19.497 USD", "")], false, false));
    let (screen, frame) = frame.unwrap();
    assert!(screen.lines().position(|l| l.contains("Limit buy placed")).unwrap() > screen.lines().position(|l| l.contains("Limit buy filled")).unwrap(), "{screen}");
    assert!(!keys_of(&frame).iter().any(|k| k == "o"), "the list was read to its end");
    // Back to the funds.
    let (frame, _) = key("h");
    assert!(frame.unwrap().0.contains("Your trading balances"));
}

#[test]
fn the_footer_says_whether_news_of_the_chain_is_arriving() {
    let screen = start("alice");
    assert!(screen.contains("no block heard of yet"), "{screen}");
    let heard = |state: &str, head: u32, block: u32, live: bool| api::Liveness { head, block, quiet_ms: 0, heard: "21:40:05".to_string(), state: state.to_string(), live, stall_ms: 5_000, behind_blocks: 3 };
    let told = |stalled: bool, answer: &api::Liveness| {
        client::request(view, PLUGIN, 0, "head_changed", psio::to_pssz(&(answer.head, stalled)));
        let (_, asked) = sent();
        // The plugin is asked what it heard: the node is asked nothing.
        assert_eq!(asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(), ["liveness"]);
        reply(one(&asked, "liveness"), answer).0.unwrap().0
    };
    let screen = told(false, &heard("fresh", 120, 120, true));
    assert!(screen.contains("● head block 120 heard 21:40:05 UTC · data at block 120"), "{screen}");
    let screen = told(false, &heard("behind", 127, 120, true));
    assert!(screen.contains("▲ BEHIND: data at block 120, head 127"), "{screen}");
    let screen = told(true, &heard("stalled", 127, 127, true));
    assert!(screen.contains("✖ STALLED: no news for over 5 s (last block 127 heard 21:40:05 UTC): the chain or this connection stopped"), "{screen}");
    let screen = told(true, &heard("stalled", 127, 127, false));
    assert!(screen.contains("the stream ended; asking again"), "{screen}");
    // News again: fresh by itself.
    let screen = told(false, &heard("fresh", 128, 128, true));
    assert!(screen.contains("● head block 128") && !screen.contains("STALLED"), "{screen}");
}
