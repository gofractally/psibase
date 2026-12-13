//! tests/view-cases.json: what the plugin answers for a set of states, and
//! the texts every view must show of each. The file is MADE by this test
//! from the plugin's own functions (run with EXCHANGE_WRITE_VIEW_CASES=1 to
//! write it again after a deliberate change) and held to them on every run,
//! so it cannot drift from the plugin. The terminal view's tests
//! (cli-view/tests/screen.rs) and the page's (ui/test/draw.test.mjs) each
//! draw every case and look for every text of its `says`: the two views
//! show the same words for the same state.

use exchange_client_api::{Draft, Estimate, Form, Market, Shown, Token};
use exchange_client_plugin::grant::Seen;
use exchange_client_plugin::{logic, ticket};
use serde_json::{json, Value};

fn market(margin: bool) -> Market {
    let mut market = logic::finish(Market {
        id: 7,
        // BTC: a token its issuer kept every right over, whose contract
        // answers for transfers. USD: one whose issuer gave everything up.
        base: Token {
            id: 2,
            symbol: "BTC".to_string(),
            precision: 8,
            issuer: "btc-issuer".to_string(),
            say: logic::issuer_say("BTC", "btc-issuer", 16, 1, 3),
            terms_url: logic::terms_url("btc-issuer", "btc", 2),
            proxied: true,
            ..Default::default()
        },
        quote: Token {
            id: 3,
            symbol: "USD".to_string(),
            precision: 4,
            issuer: "usd-issuer".to_string(),
            firm: true,
            say: logic::issuer_say("USD", "usd-issuer", 7, 0, 0),
            terms_url: logic::terms_url("usd-issuer", "usd", 3),
            ..Default::default()
        },
        base_lot: 10_000, // 0.0001 BTC
        quote_tick: 100,  // 0.01 USD a lot: a price step of 100 USD
        x: 200_000_000,   // 2 BTC
        y: 1_300_000_000, // 130,000 USD: 65,000 USD a BTC, 650 ticks
        k: (200_000_000u128 * 1_300_000_000).to_string(),
        lp_supply: 1_000_000,
        margin_enabled: margin,
        lending_base: 1000,
        vault_base: 1500,
        debt_base: 500,
        lending_quote: 1000,
        vault_quote: 1500,
        debt_quote: 500,
        maturity: 1_795_000_000,
        block: 40,
        ..Market::default()
    });
    let (spread, percent) = logic::spread(Some(649), Some(651), &market);
    logic::set_spread(&mut market, spread, percent);
    market
}

fn record<T: psio::json::JsonText>(value: &T) -> Value {
    serde_json::from_str(&psio::to_json(value)).expect("the plugin's JSON")
}

fn texts(parts: &[&String]) -> Vec<String> {
    parts
        .iter()
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect()
}

/// What every view shows of a row: its words, and each action's label.
fn row_says(shown: &Shown) -> Vec<String> {
    let mut says = texts(&[&shown.what, &shown.detail, &shown.amount, &shown.status]);
    says.extend(shown.actions.iter().map(|a| a.label.clone()));
    says
}

/// What every view shows of a ticket and its estimate.
fn form_says(form: &Form, estimate: &Estimate) -> Vec<String> {
    let mut says = vec![form.title.clone()];
    if !form.problem.is_empty() {
        says.push(form.problem.clone());
        says.extend(texts(&[&form.link_text, &form.link]));
        return says;
    }
    says.extend(texts(&[
        &form.notice,
        &form.link_text,
        &form.link,
        &form.ask,
    ]));
    says.extend(form.sides.iter().cloned());
    says.extend(form.kinds.iter().map(|c| c.label.clone()));
    for field in &form.fields {
        says.extend(texts(&[&field.label, &field.value, &field.unit]));
    }
    says.extend(form.parts.iter().map(|p| format!("{p}%")));
    says.push(form.note.clone());
    for line in &estimate.lines {
        says.extend(texts(&[&line.label, &line.text]));
    }
    says.extend(texts(&[
        &estimate.problem,
        &estimate.available,
        &estimate.action,
    ]));
    says
}

fn cases() -> Value {
    let m = market(true);
    let spot_only = market(false);
    // ---- rows of the user's own
    let mut rows = Vec::new();
    let mut row = |list: &str, name: &str, value: Value, shown: &Shown| {
        rows.push(json!({ "list": list, "name": name, "row": value, "says": row_says(shown) }))
    };
    for (name, order) in [
        (
            "an open bid",
            logic::order(&m, true, 649, 194_700, 30_000, 0, "open"),
        ),
        (
            "a partly filled ask",
            logic::order(&m, false, 651, 20_000, 20_000, 6_510_000, "open"),
        ),
        (
            "a filled ask: nothing to cancel",
            logic::order(&m, false, 651, 0, 0, 13_020_000, "filled"),
        ),
        (
            "a remainder",
            logic::order(&m, true, 649, 50, 0, 10_000, "remainder"),
        ),
    ] {
        row("orders", name, record(&order), &order.shown);
    }
    for (name, stop) in [
        (
            "an armed sell stop",
            logic::stop(&m, 12, true, 600, "armed", 10_000, 0, 0),
        ),
        (
            "a partially filled buy stop",
            logic::stop(&m, 13, false, 700, "partially_filled", 0, 50_000, 7_000),
        ),
        (
            "an unfilled stop",
            logic::stop(&m, 14, true, 600, "unfilled", 0, 10_000, 0),
        ),
    ] {
        row("stops", name, record(&stop), &stop.shown);
    }
    for (name, loan) in [
        (
            "an open long",
            logic::loan(&m, true, 500, 2, 20_000, 50_000, true, 0),
        ),
        (
            "a liquidated short with a surplus",
            logic::loan(&m, false, 800, 1, 160_000, 10_000, false, 1234),
        ),
        (
            "a liquidated loan with nothing left",
            logic::loan(&m, true, 500, 2, 20_000, 50_000, false, 0),
        ),
    ] {
        row("loans", name, record(&loan), &loan.shown);
    }
    let lent = logic::lending(&m, false, 100);
    row(
        "lending",
        "lent to the quote vault",
        record(&lent),
        &lent.shown,
    );
    let supplied = logic::liquidity(&m, 500_000);
    row(
        "liquidity",
        "half of the relay",
        record(&supplied),
        &supplied.shown,
    );

    // ---- tickets: each as the plugin lays it out, with the estimate of
    // what it opens with (5 of the token it spends is available)
    let mut forms = Vec::new();
    let draft = |kind: &str, side: bool| Draft {
        kind: kind.to_string(),
        market: 7,
        side,
        ..Draft::default()
    };
    let mut ticket = |name: &str,
                      market: Option<&Market>,
                      asked: Draft,
                      typed: &[(&str, &str)],
                      signed_in: bool| {
        let (base, quote) = (m.base.clone(), m.quote.clone());
        let spent = ticket::spends(&asked, market)
            .cloned()
            .or(if asked.kind == "withdraw" {
                Some(quote.clone())
            } else {
                None
            });
        let funds = matches!(asked.kind.as_str(), "deposit" | "withdraw");
        let context = ticket::Context {
            market,
            available: spent.as_ref().map(|t| 5 * 10u128.pow(t.precision as u32)),
            token: if funds {
                Some(&quote)
            } else if asked.kind == "create_market" {
                Some(&base)
            } else {
                None
            },
            other: if asked.kind == "create_market" {
                Some(&quote)
            } else {
                None
            },
            joins_a_stop: false,
            gate: if name.contains("cannot see") {
                Some((&base, Seen::CannotSee))
            } else if name.contains("not accepted") {
                Some((&base, Seen::NotAccepted))
            } else if name.contains("rejected") {
                Some((&quote, Seen::Rejected))
            } else {
                None
            },
            wallet: if name.contains("the wallet's balance is read") {
                Some(25_000)
            } else {
                None
            },
        };
        let form = ticket::form(&asked, &context, signed_in);
        // The draft a view sends back: the form's, with what is in its fields.
        let mut filled = form.draft.clone();
        for field in &form.fields {
            let value = typed
                .iter()
                .find(|(name, _)| *name == field.name)
                .map_or(field.value.clone(), |(_, text)| text.to_string());
            match field.name.as_str() {
                "price" => {
                    if typed.iter().any(|(name, _)| *name == "price") {
                        filled.ticks = 0;
                    }
                    filled.price = value
                }
                "amount" => filled.amount = value,
                "second" => filled.second = value,
                "lot" => filled.lot = value,
                "token" => filled.token = value.parse().unwrap_or(0),
                _ => filled.other = value.parse().unwrap_or(0),
            }
        }
        let estimate = ticket::estimate(&filled, &context);
        forms.push(json!({ "name": name, "asked": record(&asked), "typed": typed.iter().map(|(n, t)| json!([n, t])).collect::<Vec<_>>(), "form": record(&form), "estimate": record(&estimate), "says": form_says(&form, &estimate) }));
    };
    ticket(
        "a market buy, nothing typed",
        Some(&m),
        draft("market", true),
        &[],
        true,
    );
    ticket(
        "a market buy where BTC's terms are not accepted: the terms' link in place of the fields",
        Some(&m),
        draft("market", true),
        &[],
        true,
    );
    ticket(
        "lending where USD's terms were rejected: said so, with the same link",
        Some(&m),
        draft("lend", false),
        &[],
        true,
    );
    ticket("a withdrawal where a token's terms are not accepted: not held back (it takes a position out)", Some(&m), draft("withdraw", false), &[("amount", "1")], true);
    ticket("a limit buy where the exchange cannot see the acceptance (no grant): said, with the terms and a way to let it; nothing held back", Some(&m), draft("limit", true), &[("amount", "0.001")], true);
    ticket(
        "a deposit where the wallet's balance is read: half of it, and what it is",
        Some(&m),
        draft("deposit", false),
        &[("amount", "50%")],
        true,
    );
    ticket(
        "a market sell of .1 (no zero before the point)",
        Some(&m),
        draft("market", false),
        &[("amount", ".1")],
        true,
    );
    ticket(
        "a market sell of 0.1: the same",
        Some(&m),
        draft("market", false),
        &[("amount", "0.1")],
        true,
    );
    ticket(
        "a limit buy at its default, 5% under the relay, rounded down to a step",
        Some(&m),
        draft("limit", true),
        &[("amount", "0.001")],
        true,
    );
    ticket(
        "a limit sell at its default, 5% over",
        Some(&m),
        draft("limit", false),
        &[("amount", "0.001")],
        true,
    );
    ticket(
        "a limit sell of less than one lot",
        Some(&m),
        draft("limit", false),
        &[("amount", "0.00001")],
        true,
    );
    ticket(
        "a limit buy at a price between two steps",
        Some(&m),
        draft("limit", true),
        &[("price", "64950"), ("amount", "0.001")],
        true,
    );
    ticket(
        "an ask pointed at: a limit buy at its price",
        Some(&m),
        Draft {
            ticks: 651,
            ..draft("level", false)
        },
        &[("amount", "0.001")],
        true,
    );
    ticket(
        "a bid pointed at: a limit sell at its price",
        Some(&m),
        Draft {
            ticks: 649,
            ..draft("level", true)
        },
        &[("amount", "0.001")],
        true,
    );
    ticket(
        "a sell stop at its default, 5% under",
        Some(&m),
        draft("stop", false),
        &[("amount", "0.001")],
        true,
    );
    ticket(
        "a buy stop at its default, 5% over",
        Some(&m),
        draft("stop", true),
        &[("amount", "70")],
        true,
    );
    ticket(
        "a long at its defaults: 80% of the relay, one unit of collateral",
        Some(&m),
        draft("borrow", true),
        &[],
        true,
    );
    ticket(
        "a short at its defaults: 120%, one unit",
        Some(&m),
        draft("borrow", false),
        &[],
        true,
    );
    ticket(
        "a margin loan in a market that takes no credit",
        Some(&spot_only),
        draft("borrow", true),
        &[],
        true,
    );
    ticket(
        "a repayment of a long of 2 units: all of it written out",
        Some(&m),
        Draft {
            ticks: 500,
            owned: 2,
            ..draft("repay", true)
        },
        &[],
        true,
    );
    ticket(
        "lending to the base vault",
        Some(&m),
        draft("lend", true),
        &[("amount", "50%")],
        true,
    );
    ticket(
        "lending to the quote vault",
        Some(&m),
        draft("lend", false),
        &[("amount", "1,000")],
        true,
    );
    ticket(
        "lending taken back: all of it written out",
        Some(&m),
        Draft {
            owned: 100,
            ..draft("unlend", false)
        },
        &[],
        true,
    );
    ticket(
        "liquidity added",
        Some(&m),
        draft("add_liquidity", false),
        &[("amount", "0.5")],
        true,
    );
    ticket(
        "half of the liquidity removed",
        Some(&m),
        Draft {
            owned: 500_000,
            ..draft("remove_liquidity", false)
        },
        &[("amount", "50")],
        true,
    );
    ticket(
        "a new market, from the open one's tokens and rules",
        Some(&m),
        draft("create_market", false),
        &[("amount", "1"), ("second", "65000")],
        true,
    );
    ticket(
        "a deposit of the open market's quote token",
        Some(&m),
        draft("deposit", false),
        &[("amount", "1.5")],
        true,
    );
    ticket(
        "a withdrawal with a comma that groups nothing",
        Some(&m),
        draft("withdraw", false),
        &[("amount", "1,5")],
        true,
    );
    ticket(
        "a ticket with nobody signed in",
        Some(&m),
        draft("market", true),
        &[],
        false,
    );

    // ---- what is said of things that happened
    let mut said = Vec::new();
    let mut say = |what: &str, state: Value, text: String| {
        said.push(json!({ "what": what, "state": state, "says": [text] }))
    };
    say(
        "receipt",
        json!({ "action": "Buy BTC", "block": 12 }),
        logic::receipt_text("Buy BTC", 12),
    );
    say(
        "receipt",
        json!({ "action": "Cancel order", "block": 0 }),
        logic::receipt_text("Cancel order", 0),
    );
    say(
        "receipt",
        json!({ "action": "", "block": 7 }),
        logic::receipt_text("", 7),
    );
    say(
        "collected",
        json!({ "looked": 16, "claimed": 2, "sent": 1, "last": 92, "more": true }),
        logic::collected_text(16, 2, 1, 92, true),
    );
    say(
        "collected",
        json!({ "looked": 36, "claimed": 5, "sent": 2, "last": 94, "more": false }),
        logic::collected_text(36, 5, 2, 94, false),
    );
    say(
        "collected",
        json!({ "looked": 4, "claimed": 0, "sent": 0, "last": 0, "more": false }),
        logic::collected_text(4, 0, 0, 0, false),
    );
    for (state, head, block, live) in [
        ("fresh", 120, 120, true),
        ("behind", 120, 110, true),
        ("stalled", 120, 120, true),
        ("stalled", 120, 120, false),
        ("off", 0, 0, false),
    ] {
        say(
            "liveness",
            json!({ "state": state, "head": head, "block": block, "heard": "10:00:01", "live": live }),
            logic::liveness_text(state, head, block, "10:00:01", live),
        );
    }
    // ---- the list of markets, as the plugin answers it: with no grant
    // (as the node gave it), with the grant (the user's markets first and
    // marked, one of a token whose terms they rejected marked so), and the
    // line that asks, in each state of the asking.
    let listed = |id: u64, yours: bool, mark: &str| Market {
        id,
        yours,
        mark: mark.to_string(),
        ..m.clone()
    };
    let list = |name: &str, markets: Vec<Market>| json!({ "name": name, "markets": markets.iter().map(record).collect::<Vec<_>>(), "says": markets.iter().flat_map(|m| texts(&[&m.base.symbol, &m.quote.symbol, &m.mark])).collect::<Vec<_>>() });
    let lists = vec![
        list(
            "no grant: as the node listed them, nothing marked",
            vec![
                listed(7, false, ""),
                listed(8, false, ""),
                listed(9, false, ""),
            ],
        ),
        list(
            "granted: the user's markets lead, a rejected token's market says so",
            vec![
                listed(9, true, "Your market"),
                listed(7, false, ""),
                listed(8, false, "You rejected USD's terms"),
            ],
        ),
        list(
            "refused: as with no grant",
            vec![listed(7, false, ""), listed(8, false, "")],
        ),
    ];
    let asking = |state: &str, text: &String, button: &String| json!({ "state": state, "access": { "state": state, "text": text, "button": button }, "says": texts(&[text, button]) });
    let asked_of = exchange_client_plugin::grant::described_as;
    let accesses: Vec<Value> = ["none", "granted", "refused", "off"]
        .iter()
        .map(|state| {
            let a = asked_of(state);
            asking(state, &a.text, &a.button)
        })
        .collect();
    json!({
        "lists": lists,
        "accesses": accesses,
        "about": "Made by client-plugin/tests/view_cases.rs from the plugin's own functions; never edited by hand. Both views draw every case and must show every text of its `says`.",
        "market": record(&m),
        "market_says": [m.pair, m.price, m.mode, m.spread_text, m.rules_text, m.base_reserve_text, m.quote_reserve_text, m.base.say, m.base.terms_url, m.quote.say, m.quote.terms_url],
        "rows": rows,
        "forms": forms,
        "said": said,
    })
}

#[test]
fn the_cases_both_views_are_held_to_are_what_the_plugin_answers() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/view-cases.json");
    let made = serde_json::to_string_pretty(&cases()).unwrap() + "\n";
    if std::env::var("EXCHANGE_WRITE_VIEW_CASES").is_ok() {
        std::fs::write(path, &made).unwrap();
    }
    let kept = std::fs::read_to_string(path).unwrap_or_default();
    assert!(kept == made, "tests/view-cases.json is not what the plugin answers now: run this test with EXCHANGE_WRITE_VIEW_CASES=1 and read the difference");
    // Enough of them: every list, every kind of ticket, every state of the news.
    let cases = cases();
    assert!(
        cases["rows"].as_array().unwrap().len() >= 12
            && cases["forms"].as_array().unwrap().len() >= 20
            && cases["said"].as_array().unwrap().len() >= 10
    );
}

fn form_of<'a>(cases: &'a Value, name: &str) -> &'a Value {
    cases["forms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"].as_str().unwrap().starts_with(name))
        .unwrap_or_else(|| panic!("no form {name}"))
}

fn field<'a>(form: &'a Value, name: &str) -> &'a str {
    form["form"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == name)
        .unwrap_or_else(|| panic!("no field {name}"))["value"]
        .as_str()
        .unwrap()
}

/// The places where the page and the terminal computed the same thing
/// differently before the plugin said it: each is ONE answer now.
#[test]
fn every_divergence_of_the_two_views_has_one_answer() {
    let cases = cases();
    // Defaults (the page computed them, the terminal had none): 95% / 105%
    // of the relay's 650 ticks is 617 / 682 ticks, a step being 100 USD.
    assert_eq!(
        field(form_of(&cases, "a limit buy at its default"), "price"),
        "61700"
    );
    assert_eq!(
        field(form_of(&cases, "a limit sell at its default"), "price"),
        "68200"
    );
    assert_eq!(
        field(form_of(&cases, "a sell stop at its default"), "price"),
        "61700"
    );
    assert_eq!(
        field(form_of(&cases, "a buy stop at its default"), "price"),
        "68200"
    );
    // 80% / 120%: 520 / 780 ticks; one unit is two lots, or their value there.
    let long = form_of(&cases, "a long at its defaults");
    assert_eq!(
        (field(long, "price"), field(long, "amount")),
        ("52000", "0.0002")
    );
    let short = form_of(&cases, "a short at its defaults");
    assert_eq!(
        (field(short, "price"), field(short, "amount")),
        ("78000", "15.6")
    );
    assert_eq!(long["estimate"]["problem"], "");
    assert_eq!(short["estimate"]["problem"], "");
    // ".1" and "0.1" are the same figure.
    let (short_form, long_form) = (
        form_of(&cases, "a market sell of .1"),
        form_of(&cases, "a market sell of 0.1"),
    );
    assert_eq!(short_form["estimate"], long_form["estimate"]);
    assert_eq!(short_form["estimate"]["amount"], "0.1");
    // A lot and a step are checked in words.
    assert_eq!(
        form_of(&cases, "a limit sell of less than one lot")["estimate"]["problem"],
        "Order size must be a multiple of this market's smallest size (0.0001 BTC)."
    );
    assert_eq!(
        form_of(&cases, "a limit buy at a price between two steps")["estimate"]["problem"],
        "Price must be an exact multiple of this market's price step (100 USD)."
    );
    assert_eq!(
        form_of(&cases, "a withdrawal with a comma")["estimate"]["problem"],
        "Amount has a comma that is not a thousands separator: write 1,000.5 or 1000.5."
    );
    // A level pointed at: the side that trades against it, at its price.
    let pointed = form_of(&cases, "an ask pointed at");
    assert_eq!(
        (
            pointed["form"]["kind"].as_str(),
            pointed["form"]["draft"]["side"].as_bool(),
            field(pointed, "price")
        ),
        (Some("limit"), Some(true), "65100")
    );
    assert_eq!(
        form_of(&cases, "a bid pointed at")["form"]["draft"]["side"],
        false
    );
    // The same labels on both sides of a stop.
    assert_eq!(
        form_of(&cases, "a sell stop")["form"]["fields"][1]["label"],
        "Amount to sell"
    );
    // What is owed, written out; an empty field means the same.
    assert_eq!(field(form_of(&cases, "a repayment"), "amount"), "10");
    // No credit, and nobody signed in: said in place of the fields.
    assert!(
        form_of(&cases, "a margin loan in a market that takes no credit")["form"]["problem"]
            .as_str()
            .unwrap()
            .starts_with("This market takes no credit")
    );
    assert_eq!(
        form_of(&cases, "a ticket with nobody signed in")["form"]["problem"],
        "Sign in to trade: a ticket is sent as your account."
    );
    // Rows: a filled order offers no cancel; statuses are words.
    let rows = cases["rows"].as_array().unwrap();
    let says = |name: &str| {
        rows.iter().find(|r| r["name"] == name).unwrap()["says"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        says("a filled ask: nothing to cancel"),
        [
            "Sell BTC",
            "Limit",
            "earned 1,302 USD",
            "Filled",
            "Receive proceeds"
        ]
    );
    assert_eq!(
        says("an open bid"),
        [
            "Buy BTC",
            "Limit",
            "0.0003 BTC remaining",
            "Open",
            "Cancel",
            "Receive proceeds"
        ]
    );
    assert_eq!(
        says("a partially filled buy stop"),
        [
            "Buy BTC",
            "Stop market · at or above",
            "0.00007 BTC received · 5 USD returned",
            "Partially filled",
            "Return to balance"
        ]
    );
    assert_eq!(
        says("an armed sell stop"),
        [
            "Sell BTC",
            "Stop market · at or below",
            "0.0001 BTC",
            "Armed",
            "Cancel"
        ]
    );
    assert_eq!(
        says("a liquidated short with a surplus"),
        [
            "Short BTC",
            "Margin loan",
            "0.00001234 BTC to claim",
            "Liquidated",
            "Close"
        ]
    );
    assert_eq!(
        says("lent to the quote vault"),
        ["USD lending", "0.02 USD", "Withdraw"]
    );
    // The spread, once, with its token and one percent sign.
    assert_eq!(cases["market"]["spread_text"], "200 USD · 0.3076%");
    assert_eq!(logic::finish(Market::default()).spread_text, "—");
    // The words of a receipt, a collecting and the news.
    assert_eq!(
        logic::receipt_text("Buy BTC", 12),
        "Buy BTC: applied in block 12"
    );
    assert_eq!(
        logic::receipt_text("Buy BTC", 0),
        "Buy BTC: applied (the host did not say in which block)"
    );
    assert_eq!(logic::collected_text(36, 5, 2, 94, false), "Looked at 36 of your positions: 5 claimed in 2 transactions, the last applied in block 94.");
    assert_eq!(
        logic::collected_text(4, 0, 0, 0, true),
        "Looked at 4 of your positions: nothing to claim there. There are more to look at."
    );
    assert_eq!(
        logic::liveness_text("fresh", 120, 119, "10:00:01", true),
        "Head block 120 · heard 10:00:01 UTC · data at block 119"
    );
    // A number as typed.
    assert_eq!(logic::typed_number(" 12 ", "market", u64::MAX), Ok(12));
    for bad in ["", "0", "+5", "1.0", "abc", "99999999999999999999999"] {
        assert_eq!(
            logic::typed_number(bad, "market", u64::MAX),
            Err("A market is its number.".to_string()),
            "{bad}"
        );
    }
    assert_eq!(
        logic::typed_number("4294967296", "token", u32::MAX as u64),
        Err("A token is its number.".to_string())
    );
    // A balance of nothing is said, not left empty.
    assert_eq!(
        logic::held_text(
            0,
            &Token {
                id: 3,
                symbol: "USD".to_string(),
                precision: 4,
                ..Default::default()
            }
        ),
        "0 USD"
    );
}

/// A ticket with nothing to fill in is a draft too: what it sends, and
/// what its receipt will name.
#[test]
fn what_is_done_to_a_row_or_a_market_is_a_ticket_of_its_own() {
    let m = market(true);
    let context = ticket::Context {
        market: Some(&m),
        ..Default::default()
    };
    let sent = |draft: &Draft| match ticket::plan(draft, &context) {
        Ok(plan) => match plan.send {
            ticket::Send::Action(method, args) => Ok((plan.action, method, args)),
            other => panic!("{other:?}"),
        },
        Err(problem) => Err(problem),
    };
    // Each row's actions carry the draft that does them.
    let order = logic::order(&m, true, 649, 194_700, 30_000, 0, "open");
    assert_eq!(
        sent(&order.shown.actions[0].draft),
        Ok((
            "Cancel order".to_string(),
            "cancel",
            psio::to_pssz(&(7u64, true, 649u64))
        ))
    );
    assert_eq!(
        sent(&order.shown.actions[1].draft),
        Ok((
            "Receive order proceeds".to_string(),
            "settle",
            psio::to_pssz(&(7u64, true, 649u64))
        ))
    );
    let stop = logic::stop(&m, 12, true, 600, "armed", 10_000, 0, 0);
    assert_eq!(
        sent(&stop.shown.actions[0].draft),
        Ok((
            "Cancel stop order".to_string(),
            "cancelstop",
            psio::to_pssz(&(12u64,))
        ))
    );
    let stop = logic::stop(&m, 13, false, 700, "filled", 0, 0, 7_000);
    assert_eq!(
        sent(&stop.shown.actions[0].draft),
        Ok((
            "Return stop funds".to_string(),
            "claimstop",
            psio::to_pssz(&(13u64,))
        ))
    );
    let loan = logic::loan(&m, true, 500, 2, 20_000, 50_000, false, 9);
    assert_eq!(
        sent(&loan.shown.actions[0].draft),
        Ok((
            "Receive position proceeds".to_string(),
            "claim",
            psio::to_pssz(&(7u64, true, 500u64))
        ))
    );
    // What asks a figure first opens a form, with the row's price and units.
    let loan = logic::loan(&m, true, 500, 2, 20_000, 50_000, true, 0);
    let repay = &loan.shown.actions[0];
    assert!(
        repay.form
            && repay.draft.kind == "repay"
            && repay.draft.ticks == 500
            && repay.draft.owned == 2
    );
    assert_eq!(
        sent(&repay.draft),
        Ok((
            "Repay and release collateral".to_string(),
            "repay",
            psio::to_pssz(&(7u64, true, 500u64, 2u64))
        ))
    );
    // A market's own.
    let of = |kind: &str| Draft {
        kind: kind.to_string(),
        market: 7,
        ..Draft::default()
    };
    assert_eq!(
        sent(&of("liquidate")),
        Ok((
            "Process liquidations".to_string(),
            "liquidate",
            psio::to_pssz(&(7u64, ticket::LIQUIDATE_EVENTS))
        ))
    );
    assert_eq!(
        sent(&of("process")),
        Ok((
            "Process stop orders".to_string(),
            "process",
            psio::to_pssz(&(7u64,))
        ))
    );
    assert_eq!(
        sent(&of("renew")),
        Err("A new lending term starts after all of this market's debt is closed.".to_string())
    );
    let closed = Market {
        debt_base: 0,
        debt_quote: 0,
        ..m.clone()
    };
    let context = ticket::Context {
        market: Some(&closed),
        ..Default::default()
    };
    assert!(ticket::plan(&of("renew"), &context).is_ok());
    // A row's draft with its price or its number missing is refused.
    assert!(sent(&of("cancel")).is_err() && sent(&of("claim_stop")).is_err());
}
