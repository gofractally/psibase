//! THE PLUGIN OVER THE REAL CHAIN (the rig plays its host).
//!
//! - The picture the plugin keeps by the chain's events alone equals a
//!   fresh read after every step of a seeded stream, and the node was read
//!   for the load only: its subscription.
//! - Every intent: the bytes the plugin built are accepted by the real
//!   service and do what the INTENT means: the model is given the action the
//!   test wrote from the intent's arguments (never what could be unpacked
//!   from the plugin's bytes), and the chain's events must be the model's.
//! - The page's queries (ui/src/queries) as the plugin answers them over
//!   the chain and over the mock, for the same state.
//! - The service's `quote` against the plugin's own.

use super::played::{self, limit, take, Prepared, Query};
use super::rig::{parted, Rig};
use super::*;
use ex_client_plugin::api::{state, OrderInput, RatioInput, Receipt};
use ex_client_plugin::picture::Picture;
use ex_client_plugin::wire;
use psibase::*;
use psibase_client_plugin::store::Store;
use serde_json::Value;

/// alice's four views (the plugin's own stream test opens the same).
const QUERIES: [&str; 4] = [
    "{ markets { id pool { base quote shares } last { m x } day { start base } prevClose { m x } } stamp { block } }",
    "{ market(id: 1) { id pool { base quote } bestBid { m x } bestAsk { m x } last { m x } } book(market: 1) { side price { m x } remaining } trades(market: 1) { seq side base quote time } }",
    "{ orders { id market side price { m x } remaining claimable open } }",
    "{ balances { token { id } wallet spot inOrders claimable } }",
];

/// A fresh read of everything the plugin holds, from the REAL query
/// service, by the plugin's own queries and parsers.
pub(super) fn fresh(rig: &mut Rig) -> Picture {
    let block = rig.head();
    let base = wire::base(rig.ask(None, &wire::base_query()).as_bytes(), block).unwrap();
    let open = wire::open(rig.ask(None, &wire::open_query(1, 100)).as_bytes(), block)
        .unwrap()
        .unwrap();
    let (mine, _) = wire::mine(
        rig.ask(Some(ALICE), &wire::mine_query(played::number(ALICE)))
            .as_bytes(),
        block,
        played::number(ALICE),
    )
    .unwrap();
    Picture {
        base: Some(base),
        open: [(1, open)].into(),
        mine: Some(mine),
    }
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_picture_kept_by_the_chains_events_equals_a_fresh_read_and_the_node_is_read_for_the_load_only(
    chain: Chain,
) -> Result<(), Error> {
    let mut w = World::with_markets(chain);
    w.rig.act(BOB, &take(1, 0, 4_000, 1_000, 1)).unwrap();
    // (A block with no trade and no pool change before the load, as there nearly always is on a node.)
    w.rig.roll();
    w.rig.sign_in(ALICE);
    let queries: Vec<Query> = QUERIES.iter().map(|text| w.rig.open(text, "{}")).collect();
    // THE LOAD: the one subscription, opened anew as each of the three views brought its part; nothing else.
    let subscribed = w.rig.subscribed_taken();
    assert_eq!(
        subscribed.len(),
        3,
        "the list, the open market, the person: {subscribed:?}"
    );
    assert!(
        w.rig.reads_taken().is_empty(),
        "nothing but the subscriptions is read before a later block is heard"
    );
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut done, mut refused, mut trades, mut fills, mut days) = (0, 0, 0, 0, 0);
    let mut spots: Vec<Vec<(u64, u64)>> = Vec::new();
    let mut purses: Vec<Vec<(u64, Option<u64>)>> = Vec::new();
    for step in 0..200 {
        let who = PEOPLE[rng.below(3) as usize];
        for action in w.action(&mut rng, who).unwrap_or_default() {
            match w.rig.act(who, &action) {
                Ok(out) => {
                    done += 1;
                    trades += out
                        .events
                        .iter()
                        .filter(|e| matches!(e, model::Event::Traded { .. }))
                        .count();
                }
                Err(_) => refused += 1,
            }
        }
        if rng.below(40) == 0 {
            days += 1;
            w.rig.roll_after(50_000);
        }
        // (The turn of the day: the plugin works it out when a view is
        // answered, from the chain time it heard; here from the chain's own.)
        let mut held = ex_client_plugin::held();
        held.roll(w.rig.mock.time);
        if let Err(why) = played::agrees(&held, &fresh(&mut w.rig)) {
            panic!("step {step}: what the plugin holds by the chain's events is not what a fresh read gives: {why}");
        }
        fills += held
            .mine
            .as_ref()
            .unwrap()
            .orders
            .values()
            .filter(|o| o.earned > 0)
            .count();
        // HER EXCHANGE BALANCES are no part of that picture: they are the token service's own rows of what
        // `ex` holds for her, read by the wallet's query (the rig) and said by the wallet's live `heldBy`.
        // What the view is shown at this block is the model's ledger, token by token.
        let shown = w.rig.newest(&queries[3]);
        let said: Vec<(u64, u64)> = shown["data"]["balances"]
            .as_array()
            .unwrap_or_else(|| panic!("step {step}: the balances: {shown}"))
            .iter()
            .map(|b| (b["token"]["id"].as_u64().unwrap(), number(&b["spot"])))
            .collect();
        let ledger = &w.rig.mock.model.ledger;
        let model: Vec<(u64, u64)> = said
            .iter()
            .map(|(token, _)| {
                (
                    *token,
                    ledger.balance(&model::Address::spot(ALICE), *token as u32),
                )
            })
            .collect();
        assert_eq!(
            said, model,
            "step {step}: her exchange balances as the view is shown them, and the ledger's"
        );
        assert!(
            said.len() >= 3,
            "the three tokens of the two markets: {said:?}"
        );
        // WHAT IS IN HER WALLET is the token service's own row of her balance, said by the wallet's live
        // `userBalances` (the rig answers it from the REAL token service, by the wallet's own query of one
        // balance): the model's ledger at this block, token by token, with no call that reads a figure.
        let own: Vec<(u64, Option<u64>)> = shown["data"]["balances"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| {
                (
                    b["token"]["id"].as_u64().unwrap(),
                    (!b["wallet"].is_null()).then(|| number(&b["wallet"])),
                )
            })
            .collect();
        let model_own: Vec<(u64, Option<u64>)> = said
            .iter()
            .map(|(token, _)| {
                (
                    *token,
                    Some(ledger.balance(&model::Address::wallet(ALICE), *token as u32)),
                )
            })
            .collect();
        assert_eq!(
            own, model_own,
            "step {step}: what is in her wallet as the view is shown it, and the ledger's"
        );
        if purses.last() != Some(&own) {
            purses.push(own);
        }
        if spots.last() != Some(&said) {
            spots.push(said);
        }
    }
    eprintln!("NOTE join fold: {done} actions done, {refused} refused, {trades} trades, {fills} filled-order observations, {days} days passed");
    assert!(done > 150 && trades > 40 && fills > 50 && days > 2, "the stream is too thin to say anything: {done} done, {trades} trades, {fills} fills, {days} days");
    assert!(
        spots.len() > 30,
        "her balances moved too seldom to say anything: {}",
        spots.len()
    );
    eprintln!(
        "NOTE join fold: what is in her wallet moved {} times",
        purses.len() - 1
    );
    assert!(
        purses.len() > 5,
        "what is in her wallet moved too seldom to say anything: {}",
        purses.len()
    );
    assert_eq!(
        (w.rig.wallet.opened.len(), w.rig.wallet.lives.len()),
        (1, 1),
        "ONE query on the wallet, opened once: {:?}",
        w.rig.wallet.opened
    );
    // (And ONE for what is in her wallet. It names the tokens in view, so it is opened anew when a token comes
    // into view, a new market's shares that she holds, and only then: every opening is for more tokens than
    // the one before it, never for the same again, and the one that stands names every token shown.)
    let shown: Vec<u32> = purses
        .last()
        .unwrap()
        .iter()
        .map(|(token, _)| *token as u32)
        .collect();
    let opened = &w.rig.wallet.own_opened;
    assert_eq!(
        (w.rig.wallet.own_lives.len(), opened.last()),
        (1, Some(&shown)),
        "{opened:?}"
    );
    assert!(
        opened.windows(2).all(|pair| pair[1].len() > pair[0].len()
            && pair[0].iter().all(|token| pair[1].contains(token))),
        "the query on the wallet was opened anew for no new token: {opened:?}"
    );
    assert!(
        w.rig
            .wallet
            .calls
            .iter()
            .all(|call| call != "balances_of_user"),
        "no call read her balances: {:?}",
        w.rig.wallet.calls
    );
    // EVENTS ONLY: the node was not read once more, and nothing was subscribed to again.
    assert_eq!(w.rig.reads_taken(), Vec::<String>::new());
    assert!(w.rig.subscribed_taken().is_empty());
    assert!(
        w.rig.slept.is_empty(),
        "no pause of the plugin's own: {:?}",
        w.rig.slept
    );
    for query in &queries {
        w.rig.serve(None);
        assert!(
            w.rig.items.remove(&query.request).unwrap_or_default().len() > 20,
            "the view was told along the way"
        );
    }
    w.rig.b.sound();
    Ok(())
}

/// A 64-bit number of an answer: a number, or its decimal text.
fn number(v: &Value) -> u64 {
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .unwrap_or_else(|| panic!("a number: {v}"))
}

fn order(market: u32, side: &str, amount: u64, quote: u64, base: u64, kind: &str) -> OrderInput {
    OrderInput {
        market,
        mode: "SPOT".into(),
        side: side.into(),
        amount,
        limit: RatioInput { quote, base },
        kind: kind.into(),
        expires: None,
        auto: false,
    }
}

/// One intent of alice's view: what it MEANS is given to the model, the
/// bytes the plugin built to the chain. It must be applied, and (the rig)
/// the chain's events must be the model's. Its receipt.
fn intent(rig: &mut Rig, method: &str, body: Vec<u8>, meant: Vec<model::Action>) -> Receipt {
    rig.meant = Some(meant);
    let receipt = rig.intent(method, body);
    assert_eq!(receipt.state, state::APPLIED, "{method}: {receipt:?}");
    assert!(rig.meant.is_none(), "{method} sent no transaction");
    receipt
}

/// The balances the chain's token service holds for everybody are the model's.
fn balances_agree(w: &mut World) {
    let tokens: Vec<u32> = w.rig.mock.model.ledger.tokens.keys().copied().collect();
    for person in PEOPLE {
        for token in &tokens {
            let (own, spot) = (
                w.rig.b.wallet(acct(person), *token),
                w.rig.b.spot(acct(person), *token),
            );
            let ledger = &w.rig.mock.model.ledger;
            assert_eq!(
                (own, spot),
                (
                    ledger.balance(&model::Address::wallet(person), *token),
                    ledger.balance(&model::Address::spot(person), *token)
                ),
                "{person}'s token {token}: own balance, exchange balance"
            );
        }
        w.rig.roll();
    }
}

use super::super::bench::acct;

#[psibase::test_case(packages("Tokens", "Ex"))]
fn every_intents_bytes_are_accepted_by_the_service_and_do_what_the_intent_means(
    chain: Chain,
) -> Result<(), Error> {
    let mut w = World::new(chain);
    let (base, quote, other) = (w.base, w.quote, w.other);
    w.rig.sign_in(ALICE);
    let rig = &mut w.rig;
    // Every argument differs from its neighbours, so that two given in the
    // wrong order cannot do the same thing.
    intent(
        rig,
        "create_market",
        psio::to_pssz(&(base, quote, 10_000_000u64, 20_000_000u64, 3000u32)),
        vec![model::Action::CreateMarket {
            base,
            quote,
            base_amount: 10_000_000,
            quote_amount: 20_000_000,
            fee_ppm: 3000,
            base_name: String::new(),
            quote_name: String::new(),
        }],
    );
    let market = 1u32;
    // A deposit through the wallet: `open` and the person's own transfer, in ONE transaction. A withdrawal: the transfer.
    intent(
        rig,
        "deposit",
        psio::to_pssz(&(other, 70_000u64, "SPOT".to_string(), None::<u32>, false)),
        vec![
            model::Action::Open { token: other },
            model::Action::TokensTransfer {
                token: other,
                from: model::Address::wallet(ALICE),
                to: model::Address::spot(ALICE),
                amount: 70_000,
            },
        ],
    );
    intent(
        rig,
        "withdraw",
        psio::to_pssz(&(quote, 31_000u64)),
        vec![model::Action::TokensTransfer {
            token: quote,
            from: model::Address::spot(ALICE),
            to: model::Address::wallet(ALICE),
            amount: 31_000,
        }],
    );
    // Orders: a bid and an ask that rest, a post-only, a market buy that takes the ask's level.
    intent(
        rig,
        "place_limit",
        psio::to_pssz(&(order(market, "BUY", 40_000, 190, 100, "STANDARD"),)),
        vec![limit(market, 0, 40_000, 190, 100)],
    );
    intent(
        rig,
        "place_limit",
        psio::to_pssz(&(order(market, "SELL", 30_000, 205, 100, "STANDARD"),)),
        vec![limit(market, 1, 30_000, 205, 100)],
    );
    intent(
        rig,
        "place_limit",
        psio::to_pssz(&(order(market, "SELL", 25_000, 230, 100, "POST_ONLY"),)),
        vec![model::Action::PlaceLimit(model::OrderInput {
            market,
            mode: 0,
            side: 1,
            amount: 25_000,
            limit: model::Ratio {
                quote: 230,
                base: 100,
            },
            kind: 1,
        })],
    );
    let orders: Vec<u64> = rig
        .mock
        .model
        .orders
        .iter()
        .filter(|(_, o)| o.owner == ALICE)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(orders.len(), 3);
    intent(
        rig,
        "take",
        psio::to_pssz(&(
            market,
            "BUY".to_string(),
            200_000u64,
            RatioInput {
                quote: 220,
                base: 100,
            },
            3u64,
        )),
        vec![model::Action::Take {
            market,
            mode: 0,
            side: 0,
            amount: 200_000,
            worst_price: model::Ratio {
                quote: 220,
                base: 100,
            },
            at_least: 3,
        }],
    );
    assert!(
        rig.mock
            .model
            .order_figures(orders[1])
            .is_some_and(|(remaining, _)| remaining < 30_000),
        "the take reached alice's own ask"
    );
    intent(
        rig,
        "claim",
        psio::to_pssz(&(orders[1],)),
        vec![model::Action::Claim { order: orders[1] }],
    );
    intent(
        rig,
        "cancel",
        psio::to_pssz(&(orders[0],)),
        vec![model::Action::Cancel { order: orders[0] }],
    );
    // `cancelAll` cancels 32 at the most. With more than that of alice's in the market its receipt says that
    // orders of hers are still open there, and the next one's that none is: BY THE REAL SERVICE'S OWN ANSWER,
    // which the host hands the plugin. Nothing is read for it.
    let more_orders = |rig: &mut Rig, count: usize| {
        for _ in 0..count {
            rig.act(ALICE, &limit(market, 0, 1_000, 150, 100)).unwrap();
        }
    };
    let open = |rig: &Rig| {
        rig.mock
            .model
            .orders
            .values()
            .filter(|o| o.owner == ALICE && o.market == market)
            .count()
    };
    let cancel_all = |rig: &mut Rig| {
        intent(
            rig,
            "cancel_all",
            psio::to_pssz(&(market,)),
            vec![model::Action::CancelAll { market }],
        )
    };
    more_orders(rig, 32);
    let before = open(rig);
    assert!((33..=64).contains(&before), "{before}");
    rig.reads_taken();
    let first = cancel_all(rig);
    assert_eq!((first.more, open(rig)), (Some(true), before - 32));
    let second = cancel_all(rig);
    assert_eq!((second.more, open(rig)), (Some(false), 0));
    assert_eq!(
        rig.reads_taken(),
        Vec::<String>::new(),
        "the action's own answer says what is left: nothing is read for it"
    );
    // WHERE THE HOST HANDS NO ANSWER the plugin says it by its own reading: ONE read after the action,
    // answered here by the REAL query service as of the action's block.
    more_orders(rig, 33);
    rig.reads_taken();
    rig.unanswered = true;
    let (first, second) = (cancel_all(rig), cancel_all(rig));
    rig.unanswered = false;
    let asked = rig.reads_taken();
    assert_eq!(
        (first.more, second.more, asked.len(), open(rig)),
        (Some(true), Some(false), 2, 0),
        "one read a cancel-all: {asked:?}"
    );
    // The pool: in with unequal amounts, out with a floor on the quote that the base's amount would not pass.
    intent(
        rig,
        "enter_pool",
        psio::to_pssz(&(market, 30_000u64, 80_000u64, 5u64)),
        vec![model::Action::EnterPool {
            market,
            base: 30_000,
            quote: 80_000,
            at_least: 5,
        }],
    );
    let m = &rig.mock.model.markets[&market];
    let shares = rig
        .mock
        .model
        .ledger
        .balance(&model::Address::spot(ALICE), m.share_token)
        / 3;
    let floor_quote = (m.y as u128 * shares as u128 / m.t as u128) as u64 - 2;
    assert!(
        floor_quote > (m.x as u128 * shares as u128 / m.t as u128) as u64 + 1_000,
        "the two floors must not be interchangeable"
    );
    intent(
        rig,
        "exit_pool",
        psio::to_pssz(&(market, shares, 1u64, floor_quote)),
        vec![model::Action::ExitPool {
            market,
            shares,
            at_least: model::Pair {
                base: 1,
                quote: floor_quote,
            },
        }],
    );
    // What the wallet's side was asked for, exactly: two payments, each with the token's places.
    let asked: Vec<(u32, String, String)> = rig
        .wallet
        .payments
        .iter()
        .map(|p| (p.token, p.amount.clone(), p.memo.clone()))
        .collect();
    assert_eq!(
        asked,
        [
            (other, "70000".to_string(), "deposit".to_string()),
            (quote, "310.00".to_string(), "withdraw".to_string())
        ]
    );
    // A refusal is the service's own word, and nothing is applied.
    let before = rig.applied.len();
    rig.meant = Some(vec![model::Action::Cancel { order: orders[0] }]);
    let receipt = rig.intent("cancel", psio::to_pssz(&(orders[0],)));
    assert_eq!(
        (
            receipt.state.as_str(),
            receipt.refused.as_deref(),
            rig.applied.len()
        ),
        (state::REFUSED, Some("no order"), before)
    );
    assert_eq!(rig.applied.len(), 15, "one transaction an intent");
    balances_agree(&mut w);
    w.rig.b.sound();
    Ok(())
}

/// The page's query files with the variables a page sends (a u64 as its
/// decimal text, as `ui/src/hooks-live.ts` writes it).
/// One query of the page: what it is called here, ITS FILE in
/// `ui/src/queries` (without `.graphql`), the file's text, the variables.
macro_rules! page {
    ($label:expr, $file:literal, $variables:expr) => {
        (
            $label,
            $file,
            include_str!(concat!("../../../ui/src/queries/", $file, ".graphql")),
            $variables,
        )
    };
}

// The query files of the page's folder, by name: fixed when this is
// built (`service/build.rs`; a test module is given no folder listing).
include!(concat!(env!("OUT_DIR"), "/page_queries.rs"));

/// EVERY QUERY FILE OF THE PAGE IS IN `PAGE`. A file the page gets and
/// this list does not name was held to nothing here, in silence. (It
/// reads the folder's file NAMES; what a file asks is opened below.)
#[test]
fn every_query_file_of_the_page_is_in_the_joins_list() {
    let named: std::collections::BTreeSet<&str> = PAGE.iter().map(|q| q.1).collect();
    let found: std::collections::BTreeSet<&str> = PAGE_QUERY_FILES.iter().copied().collect();
    assert!(
        found.len() > 20,
        "the page's folder was not listed: {found:?}"
    );
    let unnamed: Vec<&&str> = found.difference(&named).collect();
    assert!(
        unnamed.is_empty(),
        "query files of ui/src/queries that the join's PAGE list does not name: {unnamed:?}"
    );
}

const PAGE: [(&str, &str, &str, &str); 28] = [
    page!("auto-permission", "auto-permission", "{}"),
    page!("balances", "balances", "{}"),
    page!("balances of two", "balances", r#"{"tokens":[1,3]}"#),
    page!("book", "book", r#"{"market":1}"#),
    page!(
        "candles",
        "candles",
        r#"{"market":1,"interval":60,"last":50}"#
    ),
    page!(
        "candles of a day",
        "candles",
        r#"{"market":1,"interval":86400}"#
    ),
    page!("has-permission", "has-permission", r#"{"token":1}"#),
    page!("market", "market", r#"{"id":1}"#),
    page!("markets", "markets", r#"{"first":100}"#),
    page!("orders", "orders", "{}"),
    page!("orders of a market", "orders", r#"{"market":2}"#),
    page!(
        "parse-price",
        "parse-price",
        r#"{"market":1,"side":"BUY","text":"1.95"}"#
    ),
    page!(
        "pool-entry",
        "pool-entry",
        r#"{"market":1,"base":"30000","quote":"70000"}"#
    ),
    page!(
        "pool-history",
        "pool-history",
        r#"{"market":1,"interval":60,"last":50}"#
    ),
    page!(
        "quote",
        "quote",
        r#"{"market":1,"side":"BUY","amount":"50000","limitQuote":"205","limitBase":"100","kind":"STANDARD"}"#
    ),
    page!(
        "quote of a market order",
        "quote",
        r#"{"market":1,"side":"SELL","amount":"50000","limitQuote":"1","limitBase":"1000","atLeast":"0"}"#
    ),
    page!("side-pools-of", "side-pools-of", r#"{"market":1}"#),
    page!("stamp", "stamp", "{}"),
    page!("stops", "stops", "{}"),
    page!("trades", "trades", r#"{"market":1,"last":50}"#),
    page!("margin-market", "margin-market", r#"{"market":1}"#),
    page!(
        "margin-move",
        "margin-move",
        r#"{"market":1,"token":1,"amount":"1000","from":"SPOT","to":"MARGIN"}"#
    ),
    page!("positions", "positions", "{}"),
    page!("positions of a market", "positions", r#"{"market":1}"#),
    page!(
        "order-most",
        "order-most",
        r#"{"market":1,"side":"SELL","limitQuote":"1","limitBase":"1000","taking":true}"#
    ),
    page!("wallet-tokens", "wallet-tokens", "{}"),
    // (The person's history is the LAST: the test below reads it there.)
    page!("history-state", "history-state", "{}"),
    page!("history", "history", r#"{"last":20}"#),
];

/// A LINE THAT IS A TRANSFER IS NUMBERED BY THE TOKEN SERVICE: its `seq` is the transfer's number there, whose
/// low half is the service's own count of all it recorded (the mock's token service counts its own log,
/// which has not the chain's other records). What both say of such a number is its high half, the time;
/// the lines' ORDER is held as they come. An answer of the page's `history` with those numbers cut to it.
/// OF THIS HISTORY'S LINES ONLY A DEPOSIT AND A WITHDRAWAL ARE A TRANSFER: every other line is the exchange's
/// own or the plugin's (a forced cover), numbered alike over the chain and over the mock, and is held whole.
pub(super) fn by_time(answer: &Value) -> Value {
    const OF_A_TRANSFER: [&str; 2] = ["DEPOSIT", "WITHDRAW"];
    let mut answer = answer.clone();
    if let Some(lines) = answer["data"]["history"].as_array_mut() {
        for line in lines {
            if OF_A_TRANSFER.contains(&line["what"].as_str().unwrap_or_default()) {
                let seq = &line["seq"];
                let seq = seq
                    .as_u64()
                    .or_else(|| seq.as_str().and_then(|s| s.parse().ok()))
                    .unwrap_or_else(|| panic!("a line's seq: {line}"));
                line["seq"] = Value::from(seq >> 32);
            }
        }
    }
    answer
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_pages_queries_are_answered_by_the_plugin_over_the_chain_as_over_the_mock(
    chain: Chain,
) -> Result<(), Error> {
    let mut w = World::with_markets(chain);
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    for _ in 0..90 {
        let who = PEOPLE[rng.below(3) as usize];
        for action in w.action(&mut rng, who).unwrap_or_default() {
            let _ = w.rig.act(who, &action);
        }
        if rng.below(30) == 0 {
            w.rig.roll_after(50_000);
        }
    }
    w.rig.roll();
    let rig = &mut w.rig;
    assert!(
        rig.mock.model.orders.values().any(|o| o.owner == ALICE)
            && rig.mock.index.values().all(|i| i.tape.len() > 5),
        "the state is too thin to say anything"
    );
    // The same state for both: the mock as it is now, before the chain goes on.
    let state = rig.mock.clone();

    // OVER THE CHAIN: a new session on an empty device opens every query
    // of the page; a block later its answers are taken.
    rig.store = Store::default();
    rig.sign_in(ALICE);
    let opened: Vec<Query> = PAGE
        .iter()
        .map(|(_, _, text, variables)| rig.open(text, variables))
        .collect();
    rig.roll();
    let over_chain: Vec<Value> = opened.iter().map(|query| rig.latest(query)).collect();

    // OVER THE MOCK: the plugin's own played host, the same way.
    let mut host = played::Host::start();
    host.chain = state;
    host.sign_in(ALICE);
    let prepared: Vec<(Prepared, u64)> = PAGE
        .iter()
        .map(|(_, _, text, variables)| {
            let prepared = Prepared::new(text);
            let watch = host.watch(prepared.request(variables));
            (prepared, watch)
        })
        .collect();
    host.block();
    let over_mock: Vec<Value> = prepared
        .iter()
        .map(|(prepared, watch)| {
            prepared.read(&host.watched(*watch).last().expect("an answer").answer)
        })
        .collect();

    let mut differences = Vec::new();
    for (((name, _, _, _), chain), mock) in PAGE.iter().zip(&over_chain).zip(&over_mock) {
        assert!(
            chain.get("data").is_some_and(|d| !d.is_null()),
            "{name}: the plugin answers nothing over the chain: {chain}"
        );
        parted(name, chain, mock, &mut differences);
    }
    // THE PERSON'S HISTORY. HER TRADES AND PAYOUTS are the exchange's own lines of her (`me.history`), the same
    // over the chain and over the mock (held with every other query, above and below).
    // HER DEPOSITS ARE NOT IN IT, OPEN (2026-12-19, with the owner): alice HAS transfers with the exchange
    // (the token service's log holds them; the mock's is held to it record by record in `wire`), and they are
    // read from the token service's transfers of the pair, which it answers from the pair's chain; that holds
    // only the transfers of rows opened with `Terms::LINKS`, and a pair with no chain reads EMPTY: nothing is
    // refused (Tokens/query-service, `transfersIn`). `ex` opens its rows without the bit
    // (service/src/rules.rs, `TERMS_SPOT`). The mock's token service does the same where no trustee links
    // (`MockTokens::links`: none here). This holds what is answered until that is decided, and is red the
    // day the rows are linked.
    let hers = rig
        .mock
        .tokens
        .log
        .iter()
        .filter(|r| [&r.from, &r.to].contains(&&model::Address::spot(ALICE)))
        .count();
    assert!(
        hers > 3,
        "alice's exchange balance was moved by her three deposits and more since: {hers}"
    );
    for (over, history) in [
        ("the chain", over_chain.last().unwrap()),
        ("the mock", over_mock.last().unwrap()),
    ] {
        let whats: Vec<&str> = history["data"]["history"]
            .as_array()
            .unwrap_or_else(|| panic!("the history over {over}: {history}"))
            .iter()
            .map(|line| line["what"].as_str().unwrap_or_default())
            .collect();
        assert!(
            history["errors"].is_null() && whats.contains(&"FILL") && whats.contains(&"PAYOUT"),
            "the history over {over} has her trades and her payouts: {history}"
        );
        assert!(
            whats
                .iter()
                .all(|what| ["FILL", "PAYOUT", "ENTER", "EXIT"].contains(what)),
            "the history over {over} has no deposit of hers: {whats:?}"
        );
    }
    assert!(differences.is_empty(), "the plugin answers the page differently over the chain and over the mock: {differences:#?}");
    Ok(())
}

/// THE PERSON'S OWN LINES OVER THE CHAIN, AS OF THE ACTION'S OWN BLOCK. A query is answered as of the last
/// block the chain has finished, the exchange's rows and its index alike: asked while the block of her trade
/// is still being made, the chain says nothing of the trade (no line, and no record handed over); asked once
/// that block is finished, AS OF THAT BLOCK, it has the line, and every record handed over is taken. (It is a
/// transaction that reads the index a block late, not a query.) The mock says the same of the finished block.
/// THE PLUGIN'S READ of her lines after her own action therefore asks to be as of the action's block, no
/// earlier and no later: the chain has finished it, no read waits, and the line the view is told, with no
/// further block, is the trade as the chain's own line says it.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn her_own_trade_is_in_her_history_as_of_its_own_block_and_the_plugin_asks_as_of_that_block(
    chain: Chain,
) -> Result<(), Error> {
    let mut w = World::with_markets(chain);
    let rig = &mut w.rig;
    let text = format!(
        "query {{ me(user: \"{ALICE}\") {{ history {{ n kind time market baseToken quoteToken side base quote fee order }} }} public {{ indexed(market: 1) {{ handed done }} }} }}"
    );
    let number = |v: &Value| -> u64 {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            .unwrap_or_else(|| panic!("a number: {v}"))
    };
    // (her lines, the market's records handed over, and taken)
    let said = |what: &str, body: &str| -> (Vec<Value>, u64, u64) {
        let real: Value = serde_json::from_str(body).unwrap();
        let indexed = &real["data"]["public"]["indexed"];
        (
            real["data"]["me"]["history"]
                .as_array()
                .unwrap_or_else(|| panic!("{what}: {real}"))
                .clone(),
            number(&indexed["handed"]),
            number(&indexed["done"]),
        )
    };

    // ---- the chain: her trade, asked of while its block is being made, then as of that block.
    let (real, _) = rig.both("her lines before", Some(ALICE), &text);
    let (none, handed, done) = said("before", &real);
    assert_eq!((none, handed), (Vec::<Value>::new(), done));
    let block = rig.mock.block;
    let trade = rig.act_open(ALICE, &take(1, 0, 5_000, 1_000, 1)).unwrap();
    let model::Answer::Take(took) = trade.result else {
        panic!("{:?}", trade.result)
    };
    assert_eq!(
        rig.head() + 1,
        block,
        "the block of her trade is not finished"
    );
    // (The chain alone: the mock has no state as of an earlier block to answer from.)
    let open = rig.ask(Some(ALICE), &text);
    assert_eq!(
        said("while her trade's block is being made", &open),
        (Vec::<Value>::new(), handed, done),
        "answered as of the block before: nothing of her trade"
    );
    rig.roll();
    assert_eq!(
        rig.head(),
        block,
        "the block of her trade is the last one finished"
    );
    let (real, _) = rig.both("her lines as of her trade's block", Some(ALICE), &text);
    let (lines, handed_now, done_now) = said("as of her trade's block", &real);
    assert_eq!(
        (lines.len(), handed_now, done_now),
        (1, handed + 1, done + 1),
        "as of her trade's own block: the line, and the record handed over is taken"
    );
    assert_eq!(
        (
            lines[0]["kind"].as_str(),
            lines[0]["side"].as_str(),
            number(&lines[0]["base"]),
            number(&lines[0]["quote"]),
            number(&lines[0]["fee"]),
        ),
        (Some("TOOK"), Some("BUY"), took.base, took.quote, took.fee),
        "the line is the trade as the action answered it: {}",
        lines[0]
    );

    // ---- the plugin: her own take, with the history shown.
    rig.sign_in(ALICE);
    let orders = rig.open("{ orders { id } }", "{}");
    rig.latest(&orders);
    let shown = rig.open(
        "{ history(last: 20) { what market side order token amount base quote fee time } historyState { behind failed } }",
        "{}",
    );
    let first = rig.latest(&shown);
    assert_eq!(
        first["data"]["history"].as_array().map(Vec::len),
        Some(1),
        "{first}"
    );
    rig.reads_taken();
    let block = rig.mock.block;
    let receipt = rig.intent(
        "take",
        psio::to_pssz(&(
            1u32,
            "SELL".to_string(),
            30_000u64,
            RatioInput {
                quote: 1,
                base: 1_000,
            },
            0u64,
        )),
    );
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    assert_eq!(
        rig.head(),
        block,
        "her action's block is finished, and no later one is"
    );
    let reads = rig.reads_taken_as_of();
    let own: Vec<u32> = reads
        .iter()
        .filter(|(text, _)| text.contains("history("))
        .map(|(_, as_of)| *as_of)
        .collect();
    assert_eq!(
        (own, rig.reads_waiting()),
        (vec![block], 0),
        "ONE read of her lines, as of her action's block, and it does not wait: {reads:?}"
    );
    let told = rig.latest(&shown)["data"].clone();
    let (real, _) = rig.both(
        "her lines after her take through the plugin",
        Some(ALICE),
        &text,
    );
    let (lines, _, _) = said("after her take through the plugin", &real);
    assert_eq!(lines.len(), 2);
    let newest = &lines[0];
    assert_eq!(
        (newest["kind"].as_str(), newest["side"].as_str()),
        (Some("TOOK"), Some("SELL")),
        "{newest}"
    );
    let line = &told["history"][0];
    assert_eq!(
        (
            line["what"].as_str(),
            line["side"].as_str(),
            number(&line["market"]),
            number(&line["token"]),
            number(&line["amount"]),
            number(&line["base"]),
            number(&line["quote"]),
            number(&line["fee"]),
            number(&line["time"]),
            line["order"].is_null(),
        ),
        (
            Some("FILL"),
            Some("SELL"),
            1,
            w.quote as u64,
            number(&newest["quote"]),
            number(&newest["base"]),
            number(&newest["quote"]),
            number(&newest["fee"]),
            number(&newest["time"]),
            true,
        ),
        "the view is told the trade as the chain's own line says it, with no further block: {told}"
    );
    assert_eq!(number(&newest["base"]), 30_000);
    assert_eq!(
        told["historyState"],
        serde_json::json!({ "behind": false, "failed": null })
    );
    assert_eq!(told["history"].as_array().map(Vec::len), Some(2));
    assert!(
        w.rig.differences.is_empty(),
        "the service and the mock differ: {:#?}",
        w.rig.differences
    );
    Ok(())
}

/// The service's `quote` and the plugin's own for the same order, over a
/// book with levels on both sides: every figure of both.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_services_quote_and_the_plugins_own_say_the_same(chain: Chain) -> Result<(), Error> {
    let mut w = World::with_markets(chain);
    // A book: three bids and three asks around the pool's price (2.00), one of them alice's.
    for (who, side, amount, quote) in [
        (BOB, 0u8, 40_000u64, 196u64),
        (CAROL, 0, 55_000, 192),
        (ALICE, 0, 30_000, 188),
        (BOB, 1, 35_000, 204),
        (CAROL, 1, 60_000, 208),
        (BOB, 1, 45_000, 213),
    ] {
        w.rig.act(who, &limit(1, side, amount, quote, 100)).unwrap();
    }
    w.rig.act(CAROL, &take(1, 0, 20_000, 1_000, 1)).unwrap();
    let rig = &mut w.rig;
    rig.sign_in(ALICE);
    let text = include_str!("../../../ui/src/queries/quote.graphql");
    // (side, amount, limit quote/base, kind, at least: a market order has one)
    let orders: [(&str, u64, u64, u64, &str, Option<u64>); 12] = [
        ("BUY", 500, 1_000, 1, "STANDARD", Some(0)),
        ("BUY", 60_000, 1_000, 1, "STANDARD", Some(0)),
        ("BUY", 400_000, 1_000, 1, "STANDARD", Some(0)),
        ("SELL", 700, 1, 1_000, "STANDARD", Some(0)),
        ("SELL", 150_000, 1, 1_000, "STANDARD", Some(0)),
        ("BUY", 90_000, 206, 100, "STANDARD", Some(40_000)),
        ("BUY", 50_000, 190, 100, "STANDARD", None),
        ("BUY", 120_000, 209, 100, "STANDARD", None),
        ("SELL", 80_000, 193, 100, "STANDARD", None),
        ("SELL", 70_000, 190, 100, "POST_ONLY", None),
        ("SELL", 20_000, 225, 100, "POST_ONLY", None),
        ("BUY", 1, 150, 100, "STANDARD", None),
    ];
    const FIELDS: &str =
        "base quote fee atMost levels restsAt { m x } rests returned minimum leastTake reach { m x } refused surcharge";
    // THE PLUGIN'S OWN: what the page's `quote` also selects and the
    // service's quote does not say; the plugin works each out itself, so
    // nothing here holds it to the chain. Each with a selection of it
    // (asked of the service below). THE DAY THE SERVICE SAYS ONE, THIS
    // TEST IS RED until it is compared here like the rest.
    const PLUGINS_OWN: [(&str, &str); 2] = [
        ("refusal", "refusal { kind }"),
        ("margin", "margin { uses }"),
    ];
    for (name, selection) in PLUGINS_OWN {
        let asked = format!("query {{ public {{ quote(order: {{ market: 1, side: BUY, amount: 500, limit: {{ quote: 1000, base: 1 }}, kind: STANDARD }}, atLeast: 0) {{ {selection} }} }} }}");
        let service: Value = serde_json::from_str(&rig.ask(None, &asked)).unwrap();
        assert!(
            service.get("errors").is_some_and(|e| !e.is_null()) && service["data"]["public"]["quote"].get(name).is_none(),
            "the service's quote now says `{name}`: it is no longer the plugin's own, compare it here: {service}"
        );
    }
    let mut differences = Vec::new();
    for (side, amount, quote, base, kind, at_least) in orders {
        let least = at_least
            .map(|n| format!(", atLeast: {n}"))
            .unwrap_or_default();
        let asked = format!("query {{ public {{ quote(order: {{ market: 1, side: {side}, amount: {amount}, limit: {{ quote: {quote}, base: {base} }}, kind: {kind} }}{least}) {{ {FIELDS} }} }} }}");
        let service: Value = serde_json::from_str(&rig.ask(None, &asked)).unwrap();
        assert!(service.get("errors").is_none(), "{asked}: {service}");
        let least = at_least
            .map(|n| format!(r#","atLeast":"{n}""#))
            .unwrap_or_default();
        let variables = format!(
            r#"{{"market":1,"side":"{side}","amount":"{amount}","limitQuote":"{quote}","limitBase":"{base}","kind":"{kind}"{least}}}"#
        );
        let plugin = rig.now(text, &variables);
        assert!(plugin.get("errors").is_none(), "{variables}: {plugin}");
        // The plugin's own are there (the page selects them and is
        // answered), and are taken out of what is held to the service.
        let mut plugins = plugin["data"]["quote"].clone();
        for (name, _) in PLUGINS_OWN {
            let own = plugins.as_object_mut().and_then(|o| o.remove(name));
            assert!(
                own.is_some(),
                "{variables}: the plugin's quote does not answer `{name}`: {plugin}"
            );
        }
        parted(
            &format!("{side} {amount} at {quote}/{base} {kind} {at_least:?}"),
            &service["data"]["public"]["quote"],
            &plugins,
            &mut differences,
        );
    }
    assert!(
        differences.is_empty(),
        "the service's quote and the plugin's part: {differences:#?}"
    );
    Ok(())
}
