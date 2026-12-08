//! The market's terminal view without a client: its screen is delivered
//! a size and keys by hand, its app's plugin is played here, and the
//! frames it sends are read back as text.

use diskmarket_cli_view::__dispatcher as view;
use diskmarket_client_api::{self as api, api::args};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};

const PLUGIN: &str = "diskmarket";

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

/// A screen's text with its line breaks taken out: a long line is wrapped.
fn flat(screen: &str) -> String {
    screen.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The last frame among what was sent, and the requests to the plugin.
fn sent() -> (Option<String>, Vec<Envelope>) {
    let sent = client::sent();
    let frame = sent.iter().rev().find(|e| e.to == HOST && e.method == "frame").map(|e| flat(&text(&psio::from_pssz::<(Frame,)>(&e.body).unwrap().0)));
    // A view sends to its own app's plugin and to the screen, nothing else.
    assert!(sent.iter().all(|e| e.to == HOST || e.to == PLUGIN), "{sent:?}");
    (frame, sent.into_iter().filter(|e| e.to == PLUGIN).collect())
}

fn key(code: &str) -> (Option<String>, Vec<Envelope>) {
    client::request(view, HOST, 0, "key", psio::to_pssz(&(Key { code: code.to_string(), ctrl: false, alt: false },)));
    sent()
}

fn market() -> api::MarketView {
    api::MarketView {
        started: true,
        token: "PSI".to_string(),
        token_id: 2,
        token_places: 4,
        index: "1.0000".to_string(),
        spot: "1.1000".to_string(),
        index_window: "1 day".to_string(),
        cap: "4.0000".to_string(),
        period: 3,
        ends_in: "12 days".to_string(),
        long_price: "1.1097".to_string(),
        short_price: "2.8903".to_string(),
        pool_value: "100.1208".to_string(),
        fees_earned: "0.1208".to_string(),
        fees_30d: "0.0316".to_string(),
        fee: "3%".to_string(),
        ..api::MarketView::default()
    }
}

fn position() -> api::PositionView {
    api::PositionView {
        signed_in: true,
        funds: "0.4000".to_string(),
        long: api::ClaimView { amount: "2.000000".to_string(), average_cost: "1.0500".to_string(), value: "2.2194".to_string(), gain: "+0.1194".to_string(), held: true, ..api::ClaimView::default() },
        part: "12.50%".to_string(),
        share_value: "12.4000".to_string(),
        share_cost: "12.5000".to_string(),
        share_gain: "-0.1000".to_string(),
        funds_the_pool: true,
        unsettled: 1,
        settlement_payment: "0.2666".to_string(),
        cost_known: true,
        ..api::PositionView::default()
    }
}

/// Opens the view as `user`: it asks its plugin for the market, then
/// (signed in) for what the user holds.
fn open(user: &str) -> String {
    client::reset();
    client::login(view, user, PLUGIN, "c0ffee");
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(110u16, 30u16)));
    let (_, asked) = sent();
    assert_eq!(asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(), ["market"]);
    client::reply(view, asked[0].request, OK, psio::to_pssz(&market()));
    let (frame, asked) = sent();
    if user.is_empty() {
        assert!(asked.is_empty());
        return frame.unwrap();
    }
    assert_eq!(asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(), ["position"]);
    client::reply(view, asked[0].request, OK, psio::to_pssz(&position()));
    sent().0.unwrap()
}

#[test]
fn the_screen_says_the_market_and_what_you_hold_in_plain_words() {
    let screen = open("alice");
    assert!(screen.contains("The price of disk"), "{screen}");
    assert!(screen.contains("Index 1.0000 PSI a MB (1 day average) now 1.1000 cap 4.0000"), "{screen}");
    assert!(screen.contains("Period 3 ends in 12 days"), "{screen}");
    assert!(screen.contains("A claim that gains when disk gets dearer (LONG) 1.1097 PSI a MB"), "{screen}");
    assert!(screen.contains("A claim that gains when disk gets cheaper (SHORT) 2.8903 PSI a MB"), "{screen}");
    assert!(screen.contains("The pool holds 100.1208 PSI. Fees it kept: 0.0316 in 30 days, 0.1208 in all. Its fee on a trade: 3%."), "{screen}");
    assert!(screen.contains("Funds at the market 0.4000 PSI"), "{screen}");
    assert!(screen.contains("gains when disk gets dearer (LONG) 2.000000 MB cost 1.0500 a MB worth 2.2194 PSI +0.1194"), "{screen}");
    assert!(screen.contains("Your part of the pool 12.50% worth 12.4000 PSI paid 12.5000 gain so far -0.1000"), "{screen}");
    assert!(screen.contains("A settlement paid you 0.2666 PSI: c collects it."), "{screen}");
    assert!(screen.contains("Buy a claim that gains when disk gets dearer (LONG)"), "{screen}");
}

#[test]
fn nobody_signed_in_sees_the_market_and_is_asked_to_sign_in() {
    let screen = open("");
    assert!(screen.contains("Index 1.0000 PSI a MB") && screen.contains("Sign in to see what you hold and to trade."), "{screen}");
}

#[test]
fn a_trade_is_quoted_first_and_sent_by_a_second_enter() {
    open("alice");
    // The other claim, to sell, 1.5 MB.
    key("Tab");
    key("Down");
    for c in ["1", ".", "5"] {
        key(c);
    }
    // A letter is not part of an amount.
    let (screen, _) = key("x");
    assert!(screen.unwrap().contains("Sell a claim that gains when disk gets cheaper (SHORT) MB of disk 1.5"));
    let (_, asked) = key("Enter");
    assert_eq!(asked.len(), 1);
    let quote = psio::from_pssz::<args::quote>(&asked[0].body).unwrap();
    assert_eq!((quote.side.as_str(), quote.buy, quote.amount.as_str()), ("short", false, "1.5"));
    let sentence = "Selling 1.500000 MB of claim that gains when disk gets cheaper (SHORT) pays 4.2000 PSI.";
    client::reply(view, asked[0].request, OK, psio::to_pssz(&api::QuoteView { possible: true, sentence: sentence.to_string(), ..api::QuoteView::default() }));
    let screen = sent().0.unwrap();
    assert!(screen.contains(sentence) && screen.contains("Enter sends it"), "{screen}");
    // Enter again: the trade, as quoted.
    let (_, asked) = key("Enter");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "trade");
    let trade = psio::from_pssz::<args::trade>(&asked[0].body).unwrap();
    assert_eq!((trade.side.as_str(), trade.buy, trade.amount.as_str(), trade.limit.as_str()), ("short", false, "1.5", ""));
    client::reply(view, asked[0].request, OK, psio::to_pssz(&api::Receipt { id: "abcdef0123456789".to_string(), sentence: String::new() }));
    let (screen, asked) = sent();
    assert!(screen.unwrap().contains("Done · transaction abcdef012345…"));
    // It reads the market again.
    assert_eq!(asked[0].method, "market");
}

#[test]
fn a_quote_that_cannot_be_is_said_and_nothing_is_sent() {
    open("alice");
    key("9");
    let (_, asked) = key("Enter");
    let reason = "the pool does not hold that much of the claim that gains when disk gets dearer (LONG)";
    client::reply(view, asked[0].request, OK, psio::to_pssz(&api::QuoteView { possible: false, reason: reason.to_string(), sentence: reason.to_string(), ..api::QuoteView::default() }));
    let screen = sent().0.unwrap();
    assert!(screen.contains(reason) && !screen.contains("Enter sends it"), "{screen}");
    // Enter asks for the price again, not for a trade.
    let (_, asked) = key("Enter");
    assert_eq!(asked[0].method, "quote");
    // A refusal of the plugin's is shown in its words.
    client::reply(view, asked[0].request, ERROR, psio::to_pssz(&"how much: MB of disk the claim is on, as a number (\"1.5\")".to_string()));
    assert!(sent().0.unwrap().contains("how much: MB of disk the claim is on"));
}

#[test]
fn c_collects_what_a_settlement_paid() {
    open("alice");
    let (_, asked) = key("c");
    assert_eq!(asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(), ["collect"]);
    client::reply(view, asked[0].request, OK, psio::to_pssz(&api::Receipt { id: "1".to_string(), sentence: "Collected what settlements paid you.".to_string() }));
    assert!(sent().0.unwrap().contains("Collected what settlements paid you."));
}
