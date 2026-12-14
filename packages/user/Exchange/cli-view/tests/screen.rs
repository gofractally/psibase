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
    rows.into_iter()
        .map(|r| r.into_iter().collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The last frame among what was sent (its text, and the frame), and the
/// requests to the plugin.
fn sent() -> (Option<(String, Frame)>, Vec<Envelope>) {
    let sent = client::sent();
    let frame = sent
        .iter()
        .rev()
        .find(|e| e.to == HOST && e.method == "frame")
        .map(|e| {
            let frame = psio::from_pssz::<(Frame,)>(&e.body).unwrap().0;
            (text(&frame), frame)
        });
    // A view sends to its own app's plugin and to the screen, nothing else.
    assert!(
        sent.iter().all(|e| e.to == HOST || e.to == PLUGIN),
        "{sent:?}"
    );
    (frame, sent.into_iter().filter(|e| e.to == PLUGIN).collect())
}

fn key(code: &str) -> (Option<(String, Frame)>, Vec<Envelope>) {
    client::request(
        view,
        HOST,
        0,
        "key",
        psio::to_pssz(&(Key {
            code: code.to_string(),
            ctrl: false,
            alt: false,
        },)),
    );
    sent()
}

fn reply<T: psio::pssz::PsszPack<psio::Pssz>>(
    request: &Envelope,
    value: &T,
) -> (Option<(String, Frame)>, Vec<Envelope>) {
    client::reply(view, request.request, OK, psio::to_pssz(value));
    sent()
}

fn one<'a>(asked: &'a [Envelope], method: &str) -> &'a Envelope {
    asked
        .iter()
        .find(|e| e.method == method)
        .unwrap_or_else(|| panic!("no {method} in {asked:?}"))
}

fn page<T>(nodes: Vec<T>, more: bool, before: bool) -> Connection<T> {
    let edges: Vec<Edge<T>> = nodes
        .into_iter()
        .enumerate()
        .map(|(i, node)| Edge {
            cursor: format!("c{i}"),
            node,
        })
        .collect();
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
        base: api::Token {
            id: 2,
            symbol: base.to_string(),
            precision: 8,
            ..Default::default()
        },
        quote: api::Token {
            id: 3,
            symbol: quote.to_string(),
            precision: 4,
            ..Default::default()
        },
        price: "65,000".to_string(),
        base_liquidity: "1".to_string(),
        quote_liquidity: "65,000".to_string(),
        min_size: "0.0001".to_string(),
        price_step: "1".to_string(),
        mode: "Spot only".to_string(),
        spread: "20".to_string(),
        spread_percent: "0.0307%".to_string(),
        spread_text: "20 USD · 0.0307%".to_string(),
        rules_text: "Min 0.0001 BTC · price step 1 USD".to_string(),
        base_reserve_text: "1 BTC".to_string(),
        quote_reserve_text: "65,000 USD".to_string(),
        price_precision: 0,
        block: 40,
        ..api::Market::default()
    }
}

fn level(bid: bool, ticks: u64, price: &str) -> api::Level {
    api::Level {
        market: 7,
        bid,
        price_ticks: ticks,
        price: price.to_string(),
        size_text: "0.0003".to_string(),
        total_base_text: "0.0003".to_string(),
        total_quote_text: "19.49".to_string(),
        ..api::Level::default()
    }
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
    start_on(user, 110, 30)
}

fn start_on(user: &str, cols: u16, rows: u16) -> String {
    client::reset();
    client::login(view, user, PLUGIN, "c0ffee");
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(cols, rows)));
    let (_, asked) = sent();
    let (_, asked) = reply(
        one(&asked, "summary"),
        &api::Summary {
            user: user.to_string(),
            ..api::Summary::default()
        },
    );
    let (_, asked) = reply(
        one(&asked, "markets"),
        &page(
            vec![market(7, "BTC/USD"), market(9, "ETH/USD")],
            false,
            false,
        ),
    );
    // (Last, it asks whether the exchange reads the user's balances: here
    // the wallet does not offer it, and nothing is said.)
    let (frame, asked) = reply(
        one(&asked, "access"),
        &api::Access {
            state: "off".to_string(),
            ..api::Access::default()
        },
    );
    assert!(asked.is_empty(), "{asked:?}");
    frame.unwrap().0
}

/// The list of markets and the line that asks to read the user's
/// balances: the plugin's order, marks and words, in every state.
#[test]
fn the_markets_are_in_the_plugins_order_with_its_marks_and_the_line_that_asks_is_the_plugins() {
    let cases = cases();
    start_on("alice", 300, 40);
    // The plugin says what the user lets it read changed: the view asks it
    // again for the line and for the list, and draws both as answered.
    let changed = |access: &api::Access, markets: Vec<api::Market>| -> (String, Frame) {
        client::request(view, PLUGIN, 0, "access_changed", psio::to_pssz(&()));
        let (_, asked) = sent();
        let (_, asked) = reply(one(&asked, "access"), access);
        reply(one(&asked, "markets"), &page(markets, false, false))
            .0
            .unwrap()
    };
    let off = api::Access {
        state: "off".to_string(),
        ..api::Access::default()
    };
    for case in cases["lists"].as_array().unwrap() {
        let markets: Vec<api::Market> =
            case["markets"].as_array().unwrap().iter().map(of).collect();
        let (screen, _) = changed(&off, markets.clone());
        shows(&screen, case);
        // In the order given: the first of the list is the first row.
        let rows: Vec<usize> = markets
            .iter()
            .map(|m| {
                screen
                    .find(&format!(" {:<6} {}", m.id, m.pair))
                    .unwrap_or_else(|| panic!("no row of #{}\n{screen}", m.id))
            })
            .collect();
        assert!(
            rows.windows(2).all(|w| w[0] < w[1]),
            "{}: {rows:?}",
            case["name"]
        );
    }
    for case in cases["accesses"].as_array().unwrap() {
        let access: api::Access = of(&case["access"]);
        let (screen, frame) = changed(&access, vec![market(7, "BTC/USD")]);
        shows(&screen, case);
        // Its button is a key and a region where there is one; pressed, the
        // plugin is asked (the wallet asks the user) and the list is read again.
        assert_eq!(
            keys_of(&frame).contains(&"g".to_string()),
            !access.button.is_empty(),
            "{}",
            case["state"]
        );
        let (_, asked) = key("g");
        if access.button.is_empty() {
            assert!(asked.is_empty(), "{asked:?}");
        } else {
            let (frame, asked) = reply(
                one(&asked, "grant"),
                &api::Access {
                    state: "granted".to_string(),
                    ..api::Access::default()
                },
            );
            assert!(
                !frame.unwrap().0.contains(&access.button),
                "granted: the line is gone"
            );
            reply(
                one(&asked, "markets"),
                &page(vec![market(7, "BTC/USD")], false, false),
            );
        }
    }
}

/// Opens the first market: the book screen, with its book and executions.
fn open() -> (String, Frame) {
    let (_, asked) = key("Enter");
    assert_eq!(
        psio::from_pssz::<(u64,)>(&one(&asked, "open").body)
            .unwrap()
            .0,
        7
    );
    let (_, asked) = reply(one(&asked, "open"), &market(7, "BTC/USD"));
    let (_, asked) = reply(one(&asked, "market"), &market(7, "BTC/USD"));
    let (_, asked) = reply(
        one(&asked, "book"),
        &page(
            vec![level(true, 64_990, "64,990"), level(true, 64_900, "64,900")],
            false,
            false,
        ),
    );
    let (_, asked) = reply(
        one(&asked, "book"),
        &page(vec![level(false, 65_010, "65,010")], true, false),
    );
    let trade = api::Trade {
        id: 9,
        sell: true,
        price: "65,000".to_string(),
        size: "0.5".to_string(),
        time: "06:00:07".to_string(),
        kind: "trade".to_string(),
    };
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
    let (frame, _) = reply(
        one(&asked, "markets"),
        &page(
            vec![market(7, "BTC/USD"), market(9, "ETH/USD")],
            true,
            false,
        ),
    );
    let (screen, frame) = frame.unwrap();
    assert!(
        screen.contains(" 1 Markets ") && screen.contains(" 4 Mine"),
        "{screen}"
    );
    assert!(
        screen.contains("▸ 7      BTC/USD")
            && screen.contains("  9      ETH/USD")
            && screen.contains("and more (m)"),
        "{screen}"
    );
    let hits = frame.hits.clone().unwrap_or_default();
    let key_at = |x: u16, y: u16| {
        hits.iter()
            .find(|h| y >= h.y && y < h.y + h.rows && x >= h.x && x < h.x + h.cols)
            .map(|h| h.key.as_str())
    };
    assert_eq!(key_at(2, 0), Some("1"));
    assert_eq!(key_at(14, 0), Some("2"));
    let second = screen.lines().position(|l| l.contains("ETH/USD")).unwrap() as u16;
    assert_eq!(key_at(5, second), Some("row:1"));
    // Pointing at a row opens that market.
    let (_, asked) = key("row:1");
    assert_eq!(
        psio::from_pssz::<(u64,)>(&one(&asked, "open").body)
            .unwrap()
            .0,
        9
    );
}

#[test]
fn a_market_opens_on_its_book_with_the_asks_above_the_bids_and_the_executions_beside() {
    start("");
    let (screen, frame) = open();
    assert!(
        screen.contains("BTC/USD  #7  65,000") && screen.contains("as of block 40"),
        "{screen}"
    );
    let line = |what: &str| {
        screen
            .lines()
            .position(|l| l.contains(what))
            .unwrap_or_else(|| panic!("no {what} in\n{screen}"))
    };
    assert!(
        line("65,010") < line("spread 20 USD · 0.0307%")
            && line("spread 20") < line("64,990")
            && line("64,990") < line("64,900"),
        "{screen}"
    );
    // The book's third column is the running total in the quote token, as on the page.
    assert!(
        screen.contains("Total USD")
            && screen
                .lines()
                .any(|l| l.contains("64,990") && l.contains("19.49")),
        "{screen}"
    );
    assert!(
        screen.contains("Relay reserves 1 BTC   65,000 USD   Min 0.0001 BTC · price step 1 USD"),
        "{screen}"
    );
    assert!(
        screen
            .lines()
            .any(|l| l.contains("65,000") && l.contains("0.5") && l.contains("06:00:07")),
        "{screen}"
    );
    assert!(screen.contains("more depth (m)"));
    // A level can be pointed at.
    let hits = frame.hits.unwrap_or_default();
    assert!(
        hits.iter()
            .any(|h| h.key == "level:1:64990" && h.y as usize == line("64,990")),
        "{hits:?}"
    );
    // What the plugin holds changed: the view reads it again, and nothing else.
    client::request(view, PLUGIN, 0, "book_changed", psio::to_pssz(&(7u64,)));
    let (_, asked) = sent();
    assert_eq!(
        asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(),
        ["market"]
    );
    // `r` has the plugin read the node again.
    let (_, asked) = reply(one(&asked, "market"), &market(7, "BTC/USD"));
    let (_, asked) = reply(
        one(&asked, "book"),
        &page(Vec::<api::Level>::new(), false, false),
    );
    reply(
        one(&asked, "book"),
        &page(Vec::<api::Level>::new(), false, false),
    );
    let (_, asked) = key("r");
    assert_eq!(
        asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(),
        ["refresh"]
    );
    // Esc goes back to the markets; there, it leaves.
    let (frame, _) = key("Esc");
    assert!(frame.unwrap().0.contains("▸ 7      BTC/USD"));
    client::request(
        view,
        HOST,
        0,
        "key",
        psio::to_pssz(&(Key {
            code: "Esc".to_string(),
            ctrl: false,
            alt: false,
        },)),
    );
    assert!(client::sent()
        .iter()
        .any(|e| e.to == HOST && e.method == "quit"));
}

#[test]
fn bars_are_drawn_as_characters_with_controls_to_point_at() {
    start("");
    open();
    let (_, asked) = key("3");
    let asked_for =
        psio::from_pssz::<(u64, u32, psibase_client_plugin::Page)>(&one(&asked, "candles").body)
            .unwrap();
    // The latest bars of a minute, as many as the zoom shows.
    assert_eq!(
        (
            asked_for.0,
            asked_for.1,
            asked_for.2.last,
            asked_for.2.before.clone()
        ),
        (7, 60, Some(60), None)
    );
    let bars = vec![
        bar(60, 110, 200, 100, 190, true),
        bar(120, 190, 195, 120, 130, false),
    ];
    let (frame, _) = reply(one(&asked, "candles"), &page(bars, false, true));
    let (screen, frame) = frame.unwrap();
    assert!(
        screen.contains('█') && screen.contains('▒') && screen.contains('│'),
        "{screen}"
    );
    assert!(
        screen.contains(" 1m ")
            && screen.contains("60 bars")
            && screen.contains("< older")
            && !screen.contains("> latest"),
        "{screen}"
    );
    assert!(
        screen.contains("vol BTC") && screen.contains("00:01:00") && screen.contains("00:02:00"),
        "{screen}"
    );
    assert!(
        screen.contains("close 130 USD") && screen.contains("(this bar is still open)"),
        "{screen}"
    );
    // The bars are at the right edge of the chart, one column each.
    let body = screen.lines().find(|l| l.contains('▒')).unwrap();
    assert!(
        body.trim_end().ends_with("█▒") || body.trim_end().ends_with('▒'),
        "{body}"
    );
    let hits = frame.hits.unwrap_or_default();
    for key in ["bar:0", "bar:4", "-", "+", "<"] {
        assert!(
            hits.iter().any(|h| h.key == key && h.y == 2),
            "{key} in {hits:?}"
        );
    }
    // Older: the bars before the oldest one shown.
    let (_, asked) = key("<");
    let asked_for =
        psio::from_pssz::<(u64, u32, psibase_client_plugin::Page)>(&one(&asked, "candles").body)
            .unwrap();
    assert_eq!(asked_for.2.before.as_deref(), Some("c0"));
    let (frame, _) = reply(
        one(&asked, "candles"),
        &page(vec![bar(0, 100, 100, 100, 100, true)], true, false),
    );
    let screen = frame.unwrap().0;
    assert!(
        screen.contains("> latest") && !screen.contains("< older"),
        "{screen}"
    );
    // Another bar length: read again, from the latest.
    let (_, asked) = key("]");
    let asked_for =
        psio::from_pssz::<(u64, u32, psibase_client_plugin::Page)>(&one(&asked, "candles").body)
            .unwrap();
    assert_eq!((asked_for.1, asked_for.2.before), (3600, None));
    let (frame, _) = reply(
        one(&asked, "candles"),
        &page(Vec::<api::Candle>::new(), false, false),
    );
    assert!(frame.unwrap().0.contains("No bars"));
}

#[test]
fn what_is_the_users_own_needs_somebody_signed_in() {
    start("");
    let (frame, asked) = key("4");
    assert!(asked.is_empty(), "{asked:?}");
    assert!(frame.unwrap().0.contains("Sign in to see what is yours."));
}

// ---- the cases both views are held to: client-plugin/tests/view-cases.json,
// made by the plugin's own tests from the plugin's own functions. This view
// draws each and must show every text of its `says`; the page's unit tests
// (ui/test/draw.test.mjs) hold the page to the same file.

fn cases() -> serde_json::Value {
    serde_json::from_str(include_str!("../../client-plugin/tests/view-cases.json")).unwrap()
}

fn of<T: psio::json::JsonText>(value: &serde_json::Value) -> T {
    psio::from_json(&value.to_string()).unwrap_or_else(|e| panic!("{e:?}: {value}"))
}

fn shows(screen: &str, case: &serde_json::Value) {
    for text in case["says"].as_array().unwrap() {
        let text = text.as_str().unwrap();
        assert!(
            screen.contains(text),
            "{}: the screen does not say {text:?}\n{screen}",
            case["name"]
        );
    }
}

fn draft_of(request: &Envelope) -> api::Draft {
    psio::from_pssz::<(api::Draft,)>(&request.body).unwrap().0
}

fn receipt(text: &str) -> api::Receipt {
    api::Receipt {
        id: "ab".repeat(32),
        block: 77,
        text: text.to_string(),
        note: String::new(),
    }
}

fn refuse(request: &Envelope, words: &str) -> (Option<(String, Frame)>, Vec<Envelope>) {
    client::reply(
        view,
        request.request,
        psibase_client_plugin::envelope::ERROR,
        psio::to_pssz(&words.to_string()),
    );
    sent()
}

fn keys_of(frame: &Frame) -> Vec<String> {
    frame
        .hits
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(|h| h.key)
        .collect()
}

fn form_case(name: &str) -> serde_json::Value {
    cases()["forms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"].as_str().unwrap().starts_with(name))
        .unwrap_or_else(|| panic!("no form {name}"))
        .clone()
}

fn row_case(name: &str) -> serde_json::Value {
    cases()["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap_or_else(|| panic!("no row {name}"))
        .clone()
}

const LISTS: [&str; 5] = ["orders", "stops", "loans", "lending", "liquidity"];

/// Answers the request for one of the user's lists with one row of the cases.
fn list_reply(asked: &[Envelope], case: &serde_json::Value) -> (String, Frame) {
    let list = case["list"].as_str().unwrap();
    let request = one(asked, list);
    let (frame, _) = match list {
        "orders" => reply(
            request,
            &page(vec![of::<api::Order>(&case["row"])], false, false),
        ),
        "stops" => reply(
            request,
            &page(vec![of::<api::Stop>(&case["row"])], false, false),
        ),
        "loans" => reply(
            request,
            &page(vec![of::<api::Loan>(&case["row"])], false, false),
        ),
        _ => reply(
            request,
            &page(vec![of::<api::Share>(&case["row"])], false, false),
        ),
    };
    frame.unwrap()
}

#[test]
fn every_row_of_ones_own_says_what_the_plugin_says_of_it() {
    start_on("alice", 400, 40);
    let (_, asked) = key("4");
    reply(
        one(&asked, "orders"),
        &page(Vec::<api::Order>::new(), false, false),
    );
    let mut kind = 0;
    for case in cases()["rows"].as_array().unwrap() {
        let at = LISTS
            .iter()
            .position(|l| *l == case["list"].as_str().unwrap())
            .unwrap();
        // Another kind by its region's key; the same one read again.
        let (_, asked) = if at == kind {
            key("m")
        } else {
            key(&format!("kind:{at}"))
        };
        kind = at;
        let (screen, frame) = list_reply(&asked, case);
        shows(&screen, case);
        // Each of its actions has a key and a region; nothing else is offered.
        let shown: api::Shown = of(&case["row"]["shown"]);
        let keys = keys_of(&frame);
        let offered: Vec<&String> = keys
            .iter()
            .filter(|k| ["c", "s", "p", "u"].contains(&k.as_str()))
            .collect();
        assert_eq!(
            offered.len(),
            shown.actions.len(),
            "{}: {keys:?}",
            case["name"]
        );
    }
}

#[test]
fn every_ticket_says_what_the_plugin_lays_out_and_estimates() {
    start_on("alice", 400, 60);
    open();
    for case in cases()["forms"].as_array().unwrap() {
        // Whatever ticket is asked for, the view draws the plugin's answer.
        let (_, asked) = key("b");
        let form: api::Form = of(&case["form"]);
        let (frame, asked) = reply(one(&asked, "form"), &form);
        let screen = if form.problem.is_empty() {
            let estimate: api::Estimate = of(&case["estimate"]);
            reply(one(&asked, "estimate"), &estimate).0.unwrap().0
        } else {
            // What cannot be filled in is not estimated, and cannot be sent.
            assert!(asked.is_empty(), "{asked:?}");
            let (_, asked) = key("Enter");
            assert!(asked.is_empty(), "{asked:?}");
            frame.unwrap().0
        };
        shows(&screen, case);
        key("Esc");
    }
}

#[test]
fn the_market_and_what_is_said_of_what_happened_are_the_plugins_words() {
    let cases = cases();
    // The open market's figures.
    client::reset();
    client::login(view, "alice", PLUGIN, "c0ffee");
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(300u16, 40u16)));
    let (_, asked) = sent();
    let (_, asked) = reply(
        one(&asked, "summary"),
        &api::Summary {
            user: "alice".to_string(),
            ..api::Summary::default()
        },
    );
    let held: api::Market = of(&cases["market"]);
    reply(
        one(&asked, "markets"),
        &page(vec![held.clone()], false, false),
    );
    let (_, asked) = key("Enter");
    let (_, asked) = reply(one(&asked, "open"), &held);
    let (_, asked) = reply(one(&asked, "market"), &held);
    let (_, asked) = reply(
        one(&asked, "book"),
        &page(Vec::<api::Level>::new(), false, false),
    );
    let (_, asked) = reply(
        one(&asked, "book"),
        &page(Vec::<api::Level>::new(), false, false),
    );
    let (frame, _) = reply(
        one(&asked, "trades"),
        &page(Vec::<api::Trade>::new(), false, false),
    );
    let screen = frame.unwrap().0;
    for text in cases["market_says"].as_array().unwrap() {
        assert!(
            screen.contains(text.as_str().unwrap()),
            "the book does not say {text}\n{screen}"
        );
    }
    for case in cases["said"].as_array().unwrap() {
        let text = case["says"][0].as_str().unwrap();
        let screen = match case["what"].as_str().unwrap() {
            // A receipt: of a housekeeping command of the Funds screen.
            "receipt" => {
                key("5");
                let (_, asked) = key("L");
                assert_eq!(draft_of(one(&asked, "place")).kind, "liquidate");
                reply(one(&asked, "place"), &receipt(text)).0.unwrap().0
            }
            "collected" => {
                key("5");
                let (_, asked) = key("e");
                reply(
                    one(&asked, "settle_all"),
                    &api::Settled {
                        text: text.to_string(),
                        ..api::Settled::default()
                    },
                )
                .0
                .unwrap()
                .0
            }
            _ => {
                let l = api::Liveness {
                    state: case["state"]["state"].as_str().unwrap().to_string(),
                    head: 120,
                    text: text.to_string(),
                    ..api::Liveness::default()
                };
                client::request(
                    view,
                    PLUGIN,
                    0,
                    "head_changed",
                    psio::to_pssz(&(120u32, l.state == "stalled")),
                );
                let (_, asked) = sent();
                // The plugin is asked what it heard: the node is asked nothing.
                assert_eq!(
                    asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(),
                    ["liveness"]
                );
                let screen = reply(one(&asked, "liveness"), &l).0.unwrap().0;
                let mark = match l.state.as_str() {
                    "stalled" => "✖",
                    "behind" => "▲",
                    "fresh" => "●",
                    _ => "○",
                };
                assert!(screen.contains(&format!("{mark} {text}")), "{screen}");
                screen
            }
        };
        assert!(
            screen.contains(text),
            "the screen does not say {text:?}\n{screen}"
        );
    }
}

#[test]
fn a_failure_is_said_in_its_words_and_a_market_number_is_the_plugins_to_read() {
    start("");
    let (_, asked) = key("/");
    assert!(asked.is_empty());
    key("4");
    let (frame, _) = key("2");
    assert!(frame.unwrap().0.contains("Open market number: 42_"));
    // What was typed goes to the plugin as typed.
    let (_, asked) = key("Enter");
    let named = one(&asked, "market_typed");
    assert_eq!(psio::from_pssz::<(String,)>(&named.body).unwrap().0, "42");
    client::reply(
        view,
        named.request,
        psibase_client_plugin::envelope::ERROR,
        psio::to_pssz(&"there is no market 42".to_string()),
    );
    assert!(sent().0.unwrap().0.contains("there is no market 42"));
    // A market there is: opened by its number.
    key("/");
    key("7");
    let (_, asked) = key("Enter");
    let (_, asked) = reply(one(&asked, "market_typed"), &market(7, "BTC/USD"));
    assert_eq!(
        psio::from_pssz::<(u64,)>(&one(&asked, "open").body)
            .unwrap()
            .0,
        7
    );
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
fn a_level_pointed_at_opens_the_plugins_ticket_and_what_is_typed_goes_back_as_typed() {
    start("alice");
    let (_, frame) = open();
    assert!(keys_of(&frame).iter().any(|k| k == "level:0:65010"));
    // The ask at 65,010 pointed at: the plugin is asked for its ticket.
    let (_, asked) = key("level:0:65010");
    let pointed = draft_of(one(&asked, "form"));
    assert_eq!(
        (
            pointed.kind.as_str(),
            pointed.market,
            pointed.side,
            pointed.ticks
        ),
        ("level", 7, false, 65_010)
    );
    let case = form_case("an ask pointed at");
    let (form, estimate): (api::Form, api::Estimate) = (of(&case["form"]), of(&case["estimate"]));
    let (_, asked) = reply(one(&asked, "form"), &form);
    // The price stays the level's own ticks until it is typed over.
    let first = draft_of(one(&asked, "estimate"));
    assert_eq!(
        (
            first.kind.as_str(),
            first.side,
            first.ticks,
            first.price.as_str(),
            first.amount.as_str()
        ),
        ("limit", true, 651, "65100", "")
    );
    let (frame, _) = reply(one(&asked, "estimate"), &estimate);
    let (screen, frame) = frame.unwrap();
    assert!(
        screen.contains("▸ Size") && screen.contains("An estimate from what is held now"),
        "the size is what is still to be typed:\n{screen}"
    );
    let keys = keys_of(&frame);
    for key in [
        "side:1",
        "side:0",
        "type:market",
        "type:limit",
        "type:stop",
        "field:0",
        "field:1",
        "pct:25",
        "pct:100",
        "Enter",
        "Esc",
    ] {
        assert!(keys.iter().any(|k| k == key), "{key} in {keys:?}");
    }
    // A figure with no zero before its point goes to the plugin as typed.
    let (screen, _, draft) = typed(".1", &estimate);
    assert_eq!(draft.amount, ".1");
    assert!(screen.contains("[ .1_"), "{screen}");
    // The first figure typed over a default takes its place (and the price is then read as typed).
    key("Up");
    let (screen, _, draft) = typed("7", &estimate);
    assert_eq!(
        (draft.price.as_str(), draft.ticks, draft.amount.as_str()),
        ("7", 0, ".1")
    );
    assert!(screen.contains("[ 7_"), "{screen}");
    // The other side: the plugin lays the ticket out again; what was typed stays.
    let (_, asked) = key("Left");
    let again = draft_of(one(&asked, "form"));
    assert_eq!(
        (
            again.kind.as_str(),
            again.side,
            again.price.as_str(),
            again.amount.as_str()
        ),
        ("limit", false, "7", ".1")
    );
    let other: api::Form = of(&form_case("a limit sell at its default")["form"]);
    let (_, asked) = reply(one(&asked, "form"), &other);
    let kept = draft_of(one(&asked, "estimate"));
    assert_eq!(
        (kept.side, kept.price.as_str(), kept.amount.as_str()),
        (false, "7", ".1")
    );
    reply(one(&asked, "estimate"), &estimate);
    // A part of what is available: the plugin resolves it; its figure is written in the field.
    let (_, asked) = key("pct:50");
    assert_eq!(draft_of(one(&asked, "estimate")).amount, "50%");
    let (_, asked) = reply(
        one(&asked, "estimate"),
        &api::Estimate {
            amount: "2.5".to_string(),
            ..estimate.clone()
        },
    );
    assert_eq!(draft_of(one(&asked, "estimate")).amount, "2.5");
    let (frame, _) = reply(one(&asked, "estimate"), &estimate);
    assert!(frame.unwrap().0.contains("[ 2.5"));
    // Sent: the receipt is said in the plugin's words and the ticket closes.
    let (frame, asked) = key("Enter");
    assert!(frame.unwrap().0.contains("Sending…"));
    assert_eq!(draft_of(one(&asked, "place")).amount, "2.5");
    let (frame, _) = reply(
        one(&asked, "place"),
        &receipt("Sell BTC: applied in block 77"),
    );
    let screen = frame.unwrap().0;
    assert!(
        screen.contains("Sell BTC: applied in block 77")
            && !screen.contains("Limit price")
            && screen.contains("spread"),
        "{screen}"
    );
    // A refusal is said, and the ticket stays open.
    let (_, asked) = key("b");
    let (_, asked) = reply(one(&asked, "form"), &form);
    reply(one(&asked, "estimate"), &estimate);
    let (_, asked) = key("Enter");
    let (frame, _) = refuse(one(&asked, "place"), "the order would cross");
    let screen = frame.unwrap().0;
    assert!(
        screen.contains("the order would cross") && screen.contains("Limit price"),
        "{screen}"
    );
    // A default taken away with one Backspace; what was typed, a letter at a time.
    key("Up");
    let (_, asked) = key("Backspace");
    assert_eq!(draft_of(one(&asked, "estimate")).price, "");
}

#[test]
fn a_row_of_ones_own_is_acted_on_by_the_ticket_the_plugin_gave_it() {
    start("alice");
    open();
    let (_, asked) = key("4");
    let (screen, _) = list_reply(&asked, &row_case("an open bid"));
    assert!(
        screen.contains(" c Cancel ") && screen.contains(" s Receive proceeds "),
        "{screen}"
    );
    // c: the row's own draft is sent; the receipt is the plugin's words.
    let (_, asked) = key("c");
    let sent_draft = draft_of(one(&asked, "place"));
    assert_eq!(
        (
            sent_draft.kind.as_str(),
            sent_draft.market,
            sent_draft.side,
            sent_draft.ticks
        ),
        ("cancel", 7, true, 649)
    );
    let (frame, _) = reply(
        one(&asked, "place"),
        &receipt("Cancel order: applied in block 77"),
    );
    assert!(frame
        .unwrap()
        .0
        .contains("Cancel order: applied in block 77"));
    // What the plugin holds of the user's changed: the list is asked for again.
    client::request(view, PLUGIN, 0, "positions_changed", psio::to_pssz(&()));
    let (_, asked) = sent();
    // A filled order offers no cancel: the key does nothing.
    let (screen, _) = list_reply(&asked, &row_case("a filled ask: nothing to cancel"));
    assert!(!screen.contains(" c Cancel "), "{screen}");
    let (_, asked) = key("c");
    assert!(asked.is_empty(), "{asked:?}");
    // A loan's repayment asks a figure first: its ticket, for the row's price and units.
    let (_, asked) = key("kind:2");
    list_reply(&asked, &row_case("an open long"));
    let (_, asked) = key("p");
    let repay = draft_of(one(&asked, "form"));
    assert_eq!(
        (repay.kind.as_str(), repay.ticks, repay.owned, repay.side),
        ("repay", 500, 2, true)
    );
    // An armed stop has nothing to claim: s sends nothing.
    key("Esc");
    key("4");
    let (_, asked) = key("kind:1");
    list_reply(&asked, &row_case("an armed sell stop"));
    let (_, asked) = key("s");
    assert!(asked.is_empty(), "{asked:?}");
    let (_, asked) = key("c");
    let cancel = draft_of(one(&asked, "place"));
    assert_eq!((cancel.kind.as_str(), cancel.owned), ("cancel_stop", 12));
}

#[test]
fn funds_are_shown_from_the_plugin_and_everything_else_is_asked_for_there() {
    start("alice");
    open();
    let (_, asked) = key("5");
    assert_eq!(
        psio::from_pssz::<(Vec<u32>,)>(&one(&asked, "funds").body)
            .unwrap()
            .0,
        [2, 3]
    );
    let held = |id: u32, symbol: &str, text: &str| api::Funds {
        token: api::Token {
            id,
            symbol: symbol.to_string(),
            precision: 4,
            ..Default::default()
        },
        held: 5,
        held_text: text.to_string(),
        block: 41,
        opened: true,
        frozen: false,
        owed: 0,
        short: 0,
    };
    let (frame, _) = reply(
        one(&asked, "funds"),
        &vec![held(2, "BTC", "4.9995 BTC"), held(3, "USD", "0 USD")],
    );
    let (screen, frame) = frame.unwrap();
    assert!(
        screen.contains("what @exchange holds for @alice")
            && screen.contains("4.9995 BTC")
            && screen.contains("0 USD")
            && screen.contains("as of block 41"),
        "{screen}"
    );
    assert!(screen.contains("not in your wallet"), "{screen}");
    let keys = keys_of(&frame);
    assert!(
        ["d", "w", "e", "l", "a", "x", "L", "P", "R"]
            .iter()
            .all(|key| keys.iter().any(|k| k == key)),
        "{keys:?}"
    );
    // What the exchange moved: the balances are asked of the plugin again
    // (it holds them; nothing is read from the node for it).
    client::request(view, PLUGIN, 0, "funds_changed", psio::to_pssz(&(3u32,)));
    let (_, asked) = sent();
    assert_eq!(
        asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(),
        ["funds"]
    );
    reply(
        one(&asked, "funds"),
        &vec![held(2, "BTC", "4.9995 BTC"), held(3, "USD", "49,000 USD")],
    );
    // Every ticket of this screen is asked of the plugin, for the open market.
    for (code, kind) in [
        ("d", "deposit"),
        ("w", "withdraw"),
        ("l", "lend"),
        ("a", "add_liquidity"),
        ("x", "borrow"),
    ] {
        let (_, asked) = key(code);
        let draft = draft_of(one(&asked, "form"));
        assert_eq!((draft.kind.as_str(), draft.market), (kind, 7));
        refuse(one(&asked, "form"), "not now");
    }
    // A deposit the user declined in their client: said, and the ticket stays.
    let (_, asked) = key("d");
    let case = form_case("a deposit");
    let (_, asked) = reply(one(&asked, "form"), &of::<api::Form>(&case["form"]));
    let named = draft_of(one(&asked, "estimate"));
    assert_eq!(
        (named.token, named.token_text.as_str()),
        (0, "3"),
        "a token is named as typed"
    );
    reply(
        one(&asked, "estimate"),
        &of::<api::Estimate>(&case["estimate"]),
    );
    let (_, asked) = key("Enter");
    let (frame, _) = refuse(one(&asked, "place"), "declined");
    let screen = frame.unwrap().0;
    assert!(
        screen.contains("declined") && screen.contains("Token number"),
        "{screen}"
    );
    key("Esc");
    // The three housekeeping commands: tickets with nothing to fill in.
    for (code, kind) in [("L", "liquidate"), ("P", "process"), ("R", "renew")] {
        let (_, asked) = key(code);
        let draft = draft_of(one(&asked, "place"));
        assert_eq!((draft.kind.as_str(), draft.market), (kind, 7));
        let (frame, _) = refuse(one(&asked, "place"), "close credit before renewal");
        assert!(frame.unwrap().0.contains("close credit before renewal"));
    }
    // Collect everything: bounded stretches until the list is at its end;
    // what is said is the plugin's account of all of them.
    let (_, asked) = key("e");
    assert_eq!(
        psio::from_pssz::<(String,)>(&one(&asked, "settle_all").body)
            .unwrap()
            .0,
        ""
    );
    let (_, asked) = reply(
        one(&asked, "settle_all"),
        &api::Settled {
            looked_at: 16,
            claimed: 2,
            next: "o:7/1/90".to_string(),
            receipt: Some(receipt("")),
            text: "first".to_string(),
        },
    );
    assert_eq!(
        psio::from_pssz::<(String,)>(&one(&asked, "settle_all").body)
            .unwrap()
            .0,
        "o:7/1/90"
    );
    let (frame, asked) = reply(
        one(&asked, "settle_all"),
        &api::Settled {
            looked_at: 4,
            claimed: 0,
            next: String::new(),
            receipt: None,
            text:
                "Looked at 20 of your positions: 2 claimed in 1 transaction, applied in block 92."
                    .to_string(),
        },
    );
    assert!(asked.is_empty(), "{asked:?}");
    let screen = frame.unwrap().0;
    assert!(
        screen.contains(
            "Looked at 20 of your positions: 2 claimed in 1 transaction, applied in block 92."
        ),
        "{screen}"
    );
}

#[test]
fn a_new_market_is_a_ticket_the_plugin_lays_out() {
    start("alice");
    let (_, asked) = key("n");
    let draft = draft_of(one(&asked, "form"));
    assert_eq!((draft.kind.as_str(), draft.market), ("create_market", 0));
    let case = form_case("a new market");
    let (_, asked) = reply(one(&asked, "form"), &of::<api::Form>(&case["form"]));
    let first = draft_of(one(&asked, "estimate"));
    // The tokens are named as typed; the plugin reads their numbers.
    assert_eq!(
        (
            first.token,
            first.token_text.as_str(),
            first.other_text.as_str(),
            first.lot.as_str(),
            first.price.as_str()
        ),
        (0, "2", "3", "0.0001", "100")
    );
    let (frame, _) = reply(
        one(&asked, "estimate"),
        &of::<api::Estimate>(&case["estimate"]),
    );
    let screen = frame.unwrap().0;
    assert!(
        screen.contains("▸ Base reserve"),
        "the first thing still to be typed:\n{screen}"
    );
}

fn history_row(
    id: &str,
    title: &str,
    role: &str,
    price: &str,
    paid: &str,
    received: &str,
) -> api::HistoryRow {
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
    let (market, page_asked) =
        psio::from_pssz::<(u64, psibase_client_plugin::Page)>(&one(&asked, "history").body)
            .unwrap();
    assert_eq!(
        (market, page_asked.first, page_asked.after),
        (0, Some(50), None)
    );
    let rows = vec![
        history_row("900", "Sold", "taker", "65,000", "0.0003 BTC", "19.5 USD"),
        history_row(
            "800",
            "Limit buy filled",
            "maker",
            "64,990",
            "",
            "0.0001 BTC",
        ),
    ];
    let (frame, asked) = reply(one(&asked, "history"), &page(rows, true, false));
    assert!(asked.is_empty());
    let (screen, frame) = frame.unwrap();
    // Whose and where: names through the one helper, with their mark.
    assert!(screen.contains("what @alice did at @exchange"), "{screen}");
    assert!(
        screen.lines().any(|l| l.contains("2026-12-03 00:00:00")
            && l.contains("BTC/USD")
            && l.contains("Sold (taker)")
            && l.contains("65,000")
            && l.contains("77")),
        "{screen}"
    );
    assert!(
        screen
            .lines()
            .any(|l| l.contains("paid 0.0003 BTC · received 19.5 USD")),
        "{screen}"
    );
    assert!(
        screen
            .lines()
            .any(|l| l.contains("Limit buy filled (maker)"))
            && screen.lines().any(|l| l.trim() == "received 0.0001 BTC"),
        "{screen}"
    );
    assert!(
        keys_of(&frame).iter().any(|k| k == "o"),
        "older ones can be asked for"
    );
    // LIVE: a new row, whole, on top; the plugin is asked nothing.
    client::request(
        view,
        PLUGIN,
        0,
        "history_added",
        psio::to_pssz(&(history_row(
            "",
            "Bought",
            "taker",
            "65,010",
            "13 USD",
            "0.0002 BTC",
        ),)),
    );
    let (frame, asked) = sent();
    assert!(asked.is_empty(), "{asked:?}");
    let screen = frame.unwrap().0;
    let at = |what: &str| {
        screen
            .lines()
            .position(|l| l.contains(what))
            .unwrap_or_else(|| panic!("no {what} in {screen}"))
    };
    assert!(at("Bought (taker)") < at("Sold (taker)"));
    // Older: the rows after the last one's cursor, under those shown.
    let (_, asked) = key("o");
    let (_, page_asked) =
        psio::from_pssz::<(u64, psibase_client_plugin::Page)>(&one(&asked, "history").body)
            .unwrap();
    assert_eq!(page_asked.after.as_deref(), Some("c1"));
    let (frame, _) = reply(
        one(&asked, "history"),
        &page(
            vec![history_row(
                "700",
                "Limit buy placed",
                "",
                "64,990",
                "19.497 USD",
                "",
            )],
            false,
            false,
        ),
    );
    let (screen, frame) = frame.unwrap();
    assert!(
        screen
            .lines()
            .position(|l| l.contains("Limit buy placed"))
            .unwrap()
            > screen
                .lines()
                .position(|l| l.contains("Limit buy filled"))
                .unwrap(),
        "{screen}"
    );
    assert!(
        !keys_of(&frame).iter().any(|k| k == "o"),
        "the list was read to its end"
    );
    // Back to the funds.
    let (frame, _) = key("h");
    assert!(frame.unwrap().0.contains("Your trading balances"));
}

#[test]
fn nothing_is_said_of_the_news_until_the_plugin_says_it() {
    let screen = start("alice");
    assert!(screen.contains("no block heard of yet"), "{screen}");
}
