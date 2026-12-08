//! The disk price market's plugin with no node and no broker: the host,
//! the node and the wallet's plugin are played here.
//!
//! Who is answered what: the public figures to anybody; the signed-in
//! account's holdings, and every method that sends a transaction, to
//! this app's own view and to `vserver`'s plugin on a request
//! `vserver`'s own view started, and to nobody else (for whom the node
//! is not even asked). What a trade puts in its transaction. And the
//! figures as they are shown.

use diskmarket_client_plugin::__dispatcher as plugin;
use diskmarket_client_plugin::api::{Entry, FundView, MarketView, Point, PositionView, QuoteView, Receipt, SettlementView, WithdrawView};
use diskmarket_client_plugin::show;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{Connection, Page};

const MARKET: &str = r#"{"started":true,"token":{"id":2,"precision":4,"symbol":"psi"},"block":1234,
 "index":"1.0000","indexUnits":"10000","spot":"1.1000","indexWindowBlocks":86400,"cap":"4.0000","capUnits":"40000",
 "period":3,"periodEnd":2000000,"blocksLeft":1036800,"settlementDue":false,
 "longPrice":"1.1097","longPriceUnits":"11097","shortPrice":"2.8903","poolValue":"100.1208","poolTokens":"21.0843",
 "poolLong":"19.000000","poolShort":"20.000000","openLong":"1.000000","openShort":"0.000000",
 "feesEarned":"0.1208","fees30d":"0.0316","feePpm":30000,"pairFeePpm":0}"#;
const QUOTE: &str = r#"{"possible":true,"reason":"","tokens":"1.0843","tokensUnits":"10843","fee":"0.0316","collateral":"0.0000",
 "averagePrice":"1.0843","priceBefore":"1.0000","priceAfter":"1.1097","shortPriceBefore":"3.0000","shortPriceAfter":"2.8903"}"#;
const POSITION: &str = r#"{"funds":"0.4000","fundsUnits":"4000",
 "long":{"units":"2.000000","unitsUnits":"2000000","averageCost":"1.0500","cost":"2.1000","value":"2.2194","valueAtIndex":"2.0000","gain":"0.1194","gainNegative":false},
 "short":{"units":"0.000000","unitsUnits":"0","averageCost":"0.0000","cost":"0.0000","value":"0.0000","valueAtIndex":"0.0000","gain":"0.0000","gainNegative":false},
 "shares":"250000","partPpm":125000,"shareValue":"12.4000","shareValueUnits":"124000","shareCost":"12.5000","shareCostUnits":"125000",
 "unsettled":1,"settlementPayment":"0.2666","costKnown":true}"#;

/// The node's answer to a query, by the field it asks for.
fn node(query: &str, started: bool) -> String {
    let market = if started { MARKET.to_string() } else { MARKET.replace("\"started\":true", "\"started\":false") };
    let data = if query.contains("market {") {
        format!(r#"{{"market":{market}}}"#)
    } else if query.contains("pairQuote(") {
        r#"{"pairQuote":{"tokensUnits":"60000"}}"#.to_string()
    } else if query.contains("fundQuote(") {
        r#"{"fundQuote":{"possible":true,"reason":"","shares":"99000","pairsMade":"2.000000","partBeforePpm":125000,"partAfterPpm":166666,"valueBefore":"12.4000","valueAfter":"22.4000"}}"#.to_string()
    } else if query.contains("withdrawQuote(") {
        r#"{"withdrawQuote":{"possible":true,"reason":"","tokens":"5.2000","longInKind":"0.000000","longInKindUnits":"0","shortInKind":"0.366972","shortInKindUnits":"366972","inKindValue":"0.8848","partAfterPpm":62500,"valueAfter":"6.2000"}}"#.to_string()
    } else if query.contains("quote(") {
        format!(r#"{{"quote":{QUOTE}}}"#)
    } else if query.contains("position(") {
        format!(r#"{{"position":{POSITION}}}"#)
    } else if query.contains("history(") {
        r#"{"history":{"edges":[{"cursor":"41","node":{"id":"41","kind":"buyLong","units":"2000000","tokens":"2.1000","fee":"0.0612","price":"1.1097","period":3,"block":1200,"time":1700000000}},
          {"cursor":"40","node":{"id":"40","kind":"settledShort","units":"500000","tokens":"0.2666","fee":"0.0000","price":"1.0000","period":2,"block":1100,"time":1699990000}}],
          "pageInfo":{"hasNextPage":true,"hasPreviousPage":false}}}"#.to_string()
    } else if query.contains("series(") {
        r#"{"series":[{"time":1699900000,"block":900,"period":2,"index":"0.9000","indexUnits":"9000","cap":"3.6000","capUnits":"36000","longPrice":"0.9500","longPriceUnits":"9500","shortPrice":"2.6500","poolValueUnits":"990000","feesUnits":"800"},
          {"time":1700000000,"block":1200,"period":3,"index":"1.0000","indexUnits":"10000","cap":"4.0000","capUnits":"40000","longPrice":"1.1097","longPriceUnits":"11097","shortPrice":"2.8903","poolValueUnits":"1001208","feesUnits":"1208"}]}"#.to_string()
    } else if query.contains("settlements(") {
        r#"{"settlements":[{"period":2,"block":1100,"time":1699990000,"index":"1.2000","indexUnits":"12000","cap":"4.0000","capNext":"4.8000","longWorth":"1.2000","shortWorth":"2.8000","keptPpm":777777,"longPaid":"0.2666","shortPaid":"0.0000"}]}"#.to_string()
    } else {
        panic!("a query the test's node does not know: {query}");
    };
    format!(r#"{{"data":{data}}}"#)
}

struct Asked {
    /// The plugin's answer, or its refusal in words.
    answer: Result<Vec<u8>, String>,
    /// The queries it sent to the node meanwhile.
    queries: Vec<String>,
    /// The actions it added to a transaction, and whether it submitted.
    actions: Vec<(String, Vec<u8>)>,
    submitted: bool,
    /// What it asked of the wallet's plugin: (method, body).
    wallet: Vec<(String, Vec<u8>)>,
}

fn start(user: &str) {
    broker::reset();
    broker::login(plugin, user, "diskmarket", "c0ffee");
    assert!(broker::sent().iter().all(|e| e.to != HOST || e.method != "query"), "nothing is asked of the node at login");
}

/// `method` asked by `from`, on a chain of requests a view of `origin`
/// started, against a market that has started or not.
fn ask_of(origin: &str, from: &str, request: u64, method: &str, body: Vec<u8>, started: bool) -> Asked {
    let envelope = Envelope { instance: rt::instance(), request, from: from.to_string(), origin: Some(origin.to_string()), method: method.to_string(), body, ..Envelope::default() };
    rt::deliver(envelope, plugin);
    let mut asked = Asked { answer: Err(String::new()), queries: Vec::new(), actions: Vec::new(), submitted: false, wallet: Vec::new() };
    for _ in 0..200 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                asked.answer = if envelope.method == OK { Ok(envelope.body) } else { Err(psio::from_pssz::<String>(&envelope.body).unwrap()) };
                return asked;
            }
            match (envelope.to.as_str(), envelope.method.as_str()) {
                (HOST, "query") => {
                    let (query,): (host::Query,) = psio::from_pssz(&envelope.body).unwrap();
                    let query = String::from_utf8(query.body).unwrap();
                    let answer = node(&query, started);
                    asked.queries.push(query);
                    broker::reply(plugin, envelope.request, OK, psio::to_pssz(&answer.into_bytes()));
                }
                (HOST, "tx_open") => broker::reply(plugin, envelope.request, OK, psio::to_pssz(&7u64)),
                (HOST, "tx_add") => {
                    let (handle, actions): (u64, Vec<host::Action>) = psio::from_pssz(&envelope.body).unwrap();
                    assert_eq!(handle, 7);
                    asked.actions.extend(actions.into_iter().map(|a| (a.method, a.data)));
                    broker::reply(plugin, envelope.request, OK, Vec::new());
                }
                (HOST, "tx_submit") => {
                    asked.submitted = true;
                    broker::reply(plugin, envelope.request, OK, psio::to_pssz(&host::Applied { id: "abc123".to_string(), block: None }));
                }
                ("tokens", method) => {
                    // The wallet's plugin adds its own action to the same transaction.
                    asked.wallet.push((method.to_string(), envelope.body.clone()));
                    asked.actions.push((format!("tokens:{method}"), Vec::new()));
                    broker::reply(plugin, envelope.request, OK, Vec::new());
                }
                (to, method) => panic!("the plugin sent {method} to {to}"),
            }
        }
    }
    panic!("the plugin never answered");
}

fn ask(origin: &str, from: &str, request: u64, method: &str, body: Vec<u8>) -> Asked {
    ask_of(origin, from, request, method, body, true)
}

fn answer<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(asked: &Asked) -> T {
    psio::from_pssz(asked.answer.as_ref().expect("answered")).unwrap()
}

/// The callers: this app's own view; the status page's path; and those
/// who are refused.
const OWN_VIEW: (&str, &str) = ("diskmarket", "diskmarket/view");
const STATUS_PAGE: (&str, &str) = ("vserver", "vserver");
const REFUSED: [(&str, &str); 7] = [
    // Another app's plugin, on its own view's chain and on others'.
    ("shop", "shop"),
    ("diskmarket", "shop"),
    ("vserver", "shop"),
    // vserver's plugin on a request another app's view started.
    ("shop", "vserver"),
    ("diskmarket", "vserver"),
    // The wallet's plugin, the host.
    ("tokens", "tokens"),
    ("", HOST),
];

/// Every method that tells of the account or moves its funds, with arguments.
fn account_methods() -> Vec<(&'static str, Vec<u8>)> {
    let text = |s: &str| s.to_string();
    vec![
        ("position", psio::to_pssz(&())),
        ("history", psio::to_pssz(&(Page::first(10),))),
        ("fund_quote", psio::to_pssz(&(text("10"),))),
        ("withdraw_quote", psio::to_pssz(&(text("50"),))),
        ("trade", psio::to_pssz(&(text("long"), true, text("1"), text("")))),
        ("make", psio::to_pssz(&(text("1.5"),))),
        ("unmake", psio::to_pssz(&(text("1.5"),))),
        ("fund", psio::to_pssz(&(text("10"),))),
        ("withdraw", psio::to_pssz(&(text("all"),))),
        ("collect", psio::to_pssz(&())),
        ("take_out", psio::to_pssz(&(text(""),))),
    ]
}

fn public_methods() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("market", psio::to_pssz(&())),
        ("quote", psio::to_pssz(&("long".to_string(), true, "1".to_string()))),
        ("series", psio::to_pssz(&(86_400u32, 30u32))),
        ("settlements", psio::to_pssz(&(10u32,))),
    ]
}

#[test]
fn the_public_figures_are_anybodys() {
    start("alice");
    let mut request = 0;
    for (origin, from) in [OWN_VIEW, STATUS_PAGE].into_iter().chain(REFUSED) {
        for (method, body) in public_methods() {
            request += 1;
            let asked = ask(origin, from, request, method, body);
            assert!(asked.answer.is_ok(), "{method} for {from} on {origin}: {:?}", asked.answer);
            assert!(!asked.queries.is_empty() && asked.actions.is_empty() && !asked.submitted);
        }
    }
}

#[test]
fn the_accounts_own_is_for_this_apps_view_and_the_status_pages_plugin() {
    start("alice");
    let mut request = 0;
    for (origin, from) in [OWN_VIEW, STATUS_PAGE] {
        for (method, body) in account_methods() {
            request += 1;
            let asked = ask(origin, from, request, method, body);
            assert!(asked.answer.is_ok(), "{method} for {from} on {origin}: {:?}", asked.answer);
            assert!(!asked.queries.is_empty(), "{method}");
        }
    }
}

#[test]
fn anybody_else_is_refused_in_words_and_the_node_is_not_asked() {
    start("alice");
    let mut request = 0;
    for (origin, from) in REFUSED {
        for (method, body) in account_methods() {
            request += 1;
            let asked = ask(origin, from, request, method, body);
            let words = asked.answer.expect_err("refused");
            assert!(words.contains("may not read or move what you hold in the market in the price of disk"), "{method} for {from} on {origin}: {words}");
            if from != HOST {
                assert!(words.contains(from), "{words}");
            }
            assert!(asked.queries.is_empty(), "{method} for {from} on {origin}: the node was asked {:?}", asked.queries);
            assert!(asked.actions.is_empty() && asked.wallet.is_empty() && !asked.submitted, "{method} for {from} on {origin}");
        }
    }
}

#[test]
fn nobody_signed_in_holds_nothing_and_sends_nothing() {
    start("");
    let asked = ask(OWN_VIEW.0, OWN_VIEW.1, 1, "position", psio::to_pssz(&()));
    assert_eq!(answer::<PositionView>(&asked), PositionView::default());
    assert!(asked.queries.is_empty());
    let asked = ask(OWN_VIEW.0, OWN_VIEW.1, 2, "trade", psio::to_pssz(&("long".to_string(), true, "1".to_string(), String::new())));
    assert!(asked.answer.unwrap_err().contains("not-signed-in"));
    assert!(asked.actions.is_empty() && !asked.submitted);
}

#[test]
fn a_purchase_deposits_what_the_funds_lack_and_names_the_most_it_pays() {
    start("alice");
    // 1 MB quoted at 1.0843: at most 1.0843 + 1% (109 rounded up) =
    // 10,952. The market holds 4,000 for alice: 6,952 are deposited.
    let asked = ask(STATUS_PAGE.0, STATUS_PAGE.1, 1, "trade", psio::to_pssz(&("long".to_string(), true, "1".to_string(), String::new())));
    let receipt: Receipt = answer(&asked);
    assert_eq!(receipt.id, "abc123");
    assert!(receipt.sentence.starts_with("Buying 1.000000 MB of claim that gains when disk gets dearer (LONG) costs 1.0843 PSI"), "{}", receipt.sentence);
    assert!(asked.submitted);
    assert_eq!(asked.actions.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["tokens:deposit_into", "buy_long"]);
    assert_eq!(asked.actions[1].1, psio::to_pssz(&(1_000_000u64, 10_952u64)));
    let (tx, token, kind, amount, _memo): (u64, u32, u8, String, String) = psio::from_pssz(&asked.wallet[0].1).unwrap();
    assert_eq!((tx, token, kind, amount.as_str()), (7, 2, 16, "6952"));

    // A limit as typed; enough funds: no deposit.
    let asked = ask(OWN_VIEW.0, OWN_VIEW.1, 2, "trade", psio::to_pssz(&("LONG".to_string(), true, "1".to_string(), "0.4".to_string())));
    assert_eq!(asked.actions, [("buy_long".to_string(), psio::to_pssz(&(1_000_000u64, 4_000u64)))]);
    assert!(asked.wallet.is_empty());

    // A sale names the least it takes (the quote less 1%) and deposits nothing.
    let asked = ask(OWN_VIEW.0, OWN_VIEW.1, 3, "trade", psio::to_pssz(&("short".to_string(), false, "0.5".to_string(), String::new())));
    assert_eq!(asked.actions, [("sell_short".to_string(), psio::to_pssz(&(500_000u64, 10_843u64 - 109)))]);
    assert!(asked.wallet.is_empty() && asked.submitted);

    // Nonsense is refused before anything is sent.
    for (side, amount) in [("up", "1"), ("long", "one"), ("long", "1.0000001"), ("long", "")] {
        let asked = ask(OWN_VIEW.0, OWN_VIEW.1, 4, "trade", psio::to_pssz(&(side.to_string(), true, amount.to_string(), String::new())));
        assert!(asked.answer.is_err() && asked.actions.is_empty(), "{side} {amount}");
    }
}

#[test]
fn the_first_transaction_starts_the_market_before_it_deposits() {
    start("alice");
    let asked = ask_of(OWN_VIEW.0, OWN_VIEW.1, 1, "fund", psio::to_pssz(&("10".to_string(),)), false);
    assert!(asked.answer.is_ok(), "{:?}", asked.answer);
    assert_eq!(asked.actions.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["start", "tokens:deposit_into", "fund"]);
    assert_eq!(asked.actions[2].1, psio::to_pssz(&(100_000u64, 0u64)));
    // Nothing is known of funds at a market that has not started: all is deposited.
    let (_, _, _, amount, _): (u64, u32, u8, String, String) = psio::from_pssz(&asked.wallet[0].1).unwrap();
    assert_eq!(amount, "100000");
}

#[test]
fn the_other_transactions() {
    start("alice");
    // A pair: its collateral (6.0000 quoted) less the funds held.
    let asked = ask(OWN_VIEW.0, OWN_VIEW.1, 1, "make", psio::to_pssz(&("1.5".to_string(),)));
    assert_eq!(asked.actions.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["tokens:deposit_into", "make"]);
    assert_eq!(asked.actions[1].1, psio::to_pssz(&(1_500_000u64,)));
    let (_, _, _, amount, _): (u64, u32, u8, String, String) = psio::from_pssz(&asked.wallet[0].1).unwrap();
    assert_eq!(amount, "56000");
    let asked = ask(OWN_VIEW.0, OWN_VIEW.1, 2, "unmake", psio::to_pssz(&("1.5".to_string(),)));
    assert_eq!(asked.actions, [("unmake".to_string(), psio::to_pssz(&(1_500_000u64,)))]);
    // Half of alice's 250,000 shares; all of them.
    let asked = ask(OWN_VIEW.0, OWN_VIEW.1, 3, "withdraw", psio::to_pssz(&("50%".to_string(),)));
    assert_eq!(asked.actions, [("withdraw".to_string(), psio::to_pssz(&(125_000u64,)))]);
    let asked = ask(STATUS_PAGE.0, STATUS_PAGE.1, 4, "withdraw", psio::to_pssz(&("all".to_string(),)));
    assert_eq!(asked.actions, [("withdraw".to_string(), psio::to_pssz(&(250_000u64,)))]);
    for part in ["0", "101", "half"] {
        assert!(ask(OWN_VIEW.0, OWN_VIEW.1, 5, "withdraw", psio::to_pssz(&(part.to_string(),))).answer.is_err(), "{part}");
    }
    // Collecting names the account by its number.
    let asked = ask(STATUS_PAGE.0, STATUS_PAGE.1, 6, "collect", psio::to_pssz(&()));
    assert_eq!(asked.actions, [("roll".to_string(), psio::to_pssz(&(psibase_names::account_number_from_str("alice"),)))]);
    // Taking the funds out is the wallet's action, of all (4,000) or of a part.
    let asked = ask(OWN_VIEW.0, OWN_VIEW.1, 7, "take_out", psio::to_pssz(&(String::new(),)));
    assert_eq!(asked.actions.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["tokens:withdraw_from"]);
    let (tx, token, kind, amount, _): (u64, u32, u8, String, String) = psio::from_pssz(&asked.wallet[0].1).unwrap();
    assert_eq!((tx, token, kind, amount.as_str()), (7, 2, 16, "4000"));
    assert!(asked.submitted);
    let asked = ask(OWN_VIEW.0, OWN_VIEW.1, 8, "take_out", psio::to_pssz(&("0.5".to_string(),)));
    assert!(asked.answer.unwrap_err().contains("the market holds 0.4000 PSI for you"));
}

#[test]
fn the_figures_as_they_are_shown() {
    start("alice");
    let market: MarketView = answer(&ask("shop", "shop", 1, "market", psio::to_pssz(&())));
    assert_eq!((market.token.as_str(), market.token_id, market.token_places), ("PSI", 2, 4));
    assert_eq!((market.index.as_str(), market.cap.as_str(), market.long_price.as_str(), market.short_price.as_str()), ("1.0000", "4.0000", "1.1097", "2.8903"));
    assert_eq!((market.ends_in.as_str(), market.index_window.as_str(), market.fee.as_str(), market.pair_fee.as_str()), ("12 days", "1 day", "3%", "none"));
    assert_eq!((market.fees_earned.as_str(), market.fees_30d.as_str(), market.pool_value.as_str()), ("0.1208", "0.0316", "100.1208"));
    assert_eq!((market.index_units, market.long_price_units, market.cap_units), (10_000, 11_097, 40_000));

    let quote: QuoteView = answer(&ask("shop", "shop", 2, "quote", psio::to_pssz(&("short".to_string(), false, "2.5".to_string()))));
    assert_eq!((quote.amount.as_str(), quote.tokens.as_str(), quote.tokens_units), ("2.500000", "1.0843", 10_843));
    assert_eq!(
        quote.sentence,
        "Selling 2.500000 MB of claim that gains when disk gets cheaper (SHORT) pays 1.0843 PSI, the pool's fee of 0.0316 PSI included: 1.0843 PSI a MB. The pool's price for it goes from 3.0000 to 2.8903."
    );

    let position: PositionView = answer(&ask(STATUS_PAGE.0, STATUS_PAGE.1, 3, "position", psio::to_pssz(&())));
    assert!(position.signed_in && position.long.held && !position.short.held && position.funds_the_pool && position.cost_known);
    assert_eq!((position.funds.as_str(), position.long.amount.as_str(), position.long.average_cost.as_str(), position.long.gain.as_str()), ("0.4000", "2.000000", "1.0500", "+0.1194"));
    assert_eq!((position.part.as_str(), position.share_value.as_str(), position.share_cost.as_str(), position.share_gain.as_str()), ("12.50%", "12.4000", "12.5000", "-0.1000"));
    assert_eq!((position.unsettled, position.settlement_payment.as_str(), position.shares.as_str()), (1, "0.2666", "250000"));

    let history: Connection<Entry> = answer(&ask(STATUS_PAGE.0, STATUS_PAGE.1, 4, "history", psio::to_pssz(&(Page::first(2),))));
    assert_eq!(history.edges.len(), 2);
    assert!(history.page_info.has_next_page);
    assert_eq!(history.page_info.end_cursor, "40");
    assert_eq!(history.edges[0].node.sentence, "Bought 2.000000 MB of claim that gains when disk gets dearer (LONG) for 2.1000 PSI");
    assert_eq!(history.edges[1].node.sentence, "Period 2 settled: 0.500000 MB of claim that gains when disk gets cheaper (SHORT) were paid 0.2666 PSI");
    let next = ask(STATUS_PAGE.0, STATUS_PAGE.1, 5, "history", psio::to_pssz(&(Page::after(2, "40"),)));
    assert!(next.queries.iter().any(|q| q.contains(r#"history(account: "alice", first: 2, after: "40")"#)), "{:?}", next.queries);
    assert!(ask(STATUS_PAGE.0, STATUS_PAGE.1, 6, "history", psio::to_pssz(&(Page::after(2, "40\") { x }"),))).answer.is_err());

    let fund: FundView = answer(&ask(STATUS_PAGE.0, STATUS_PAGE.1, 7, "fund_quote", psio::to_pssz(&("10".to_string(),))));
    assert_eq!((fund.part_before.as_str(), fund.part_after.as_str(), fund.value_after.as_str()), ("12.50%", "16.66%", "22.4000"));
    assert!(fund.sentence.starts_with("Putting 10.0000 PSI into the pool takes your part of it from 12.50% to 16.66%, worth 22.4000 PSI."), "{}", fund.sentence);
    let withdraw: WithdrawView = answer(&ask(STATUS_PAGE.0, STATUS_PAGE.1, 8, "withdraw_quote", psio::to_pssz(&("50".to_string(),))));
    assert_eq!(withdraw.sentence, "Taking it out pays 5.2000 PSI and 0.366972 MB of claim that gains when disk gets cheaper (SHORT), worth 0.8848 PSI at the pool's price.");
    assert_eq!(withdraw.part_after, "6.25%");

    let series: Vec<Point> = answer(&ask("shop", "shop", 9, "series", psio::to_pssz(&(86_400u32, 30u32))));
    assert_eq!(series.len(), 2);
    assert_eq!((series[1].time, series[1].index_units, series[1].long_price_units, series[1].cap_units, series[1].fees_units), (1_700_000_000, 10_000, 11_097, 40_000, 1_208));
    let settlements: Vec<SettlementView> = answer(&ask("shop", "shop", 10, "settlements", psio::to_pssz(&(10u32,))));
    assert_eq!((settlements[0].period, settlements[0].time, settlements[0].kept.as_str(), settlements[0].index_units), (2, 1_699_990_000, "77.77%", 12_000));
    assert!(settlements[0].sentence.contains("77.77% of every claim was held on"));
}

#[test]
fn amounts_as_typed_and_as_shown() {
    assert_eq!(show::typed("1.5", 6), Ok(1_500_000));
    assert_eq!(show::typed(".5", 4), Ok(5_000));
    assert_eq!(show::typed("1,000", 4), Ok(10_000_000));
    assert_eq!(show::typed("7", 0), Ok(7));
    for bad in ["", ".", "1.00001", "-1", "1e3", "one", "1.2.3"] {
        assert!(show::typed(bad, 4).is_err(), "{bad}");
    }
    assert!(show::typed("99999999999999999999", 4).is_err());
    assert_eq!(show::decimal(1_234_567, 4), "123.4567");
    assert_eq!(show::percent(125_000), "12.50%");
    assert_eq!((show::fee(30_000), show::fee(2_500), show::fee(0)), ("3%".to_string(), "0.25%".to_string(), "none".to_string()));
    assert_eq!((show::span(0), show::span(90), show::span(3_600), show::span(86_400), show::span(2_592_000)), ("now".to_string(), "90 seconds".to_string(), "1 hour".to_string(), "1 day".to_string(), "30 days".to_string()));
}
