//! What a view does is an intent: one transaction, and nothing in the
//! picture changes before the service's event says so. What has no event
//! (a node that does not follow) is read again only on the person's own
//! action or asking.

mod common;
use common::*;
use ex_client_plugin::api::{state, OrderInput as Order, RatioInput};
use serde_json::json;

const ORDERS: &str = "{ orders { id market side price { m x } remaining claimable open expires auto } }";
const BALANCES: &str = "{ balances(tokens: [1, 2]) { token { id } wallet spot inOrders claimable } }";
const MARKET: &str = "{ market(id: 1) { pool { base quote } } stamp { block live } }";

fn two_markets() -> Host {
    let mut host = Host::with_market();
    host.act("carol", Action::CreateMarket { base: BASE, quote: OTHER, base_amount: 10_000_000, quote_amount: 5_000_000, fee_ppm: 1000 }).unwrap();
    host.block();
    host
}

fn ask(market: u32, amount: u64, quote: u64, base: u64) -> Vec<u8> {
    psio::to_pssz(&(Order { market, mode: "SPOT".into(), side: "SELL".into(), amount, limit: RatioInput { quote, base }, kind: "STANDARD".into(), expires: None, auto: false },))
}

#[test]
fn a_makers_remaining_and_claimable_follow_the_public_level_events_of_a_market_that_is_not_open() {
    let mut host = two_markets();
    let orders = host.open(ORDERS);
    assert_eq!(host.latest(&orders)["orders"], json!([]));
    // Market 2 is on no screen: nothing of it is subscribed to but the person's own part.
    assert!(host.open_subscriptions().iter().all(|text| !text.contains("market(id: 2)")));
    // (Another maker rests at the same price: the level is shared.)
    host.act("carol", limit(2, 1, 300_000, 51, 100)).unwrap();
    let receipt = host.intent("place_limit", ask(2, 500_000, 51, 100));
    assert_eq!(receipt.state, state::APPLIED);
    host.block();
    let rested = host.latest(&orders)["orders"].clone();
    assert_eq!(rested[0]["remaining"], json!(500_000));
    assert_eq!(rested[0]["claimable"], json!(0));
    let id = rested[0]["id"].as_u64().unwrap();
    host.reads_taken();

    // Somebody else takes part of it: no event is sent to the maker, the level's is public.
    host.act("bob", take(2, 0, 300_000, 1_000, 1)).unwrap();
    host.block();
    let (remaining, claimable) = host.chain.model.order_figures(id).unwrap();
    assert!(remaining > 0 && remaining < 500_000 && claimable.unwrap() > 0, "the take reached the order: {remaining} left");
    let filled = host.latest(&orders)["orders"].clone();
    assert_eq!(filled[0]["remaining"], json!(remaining));
    assert_eq!(filled[0]["claimable"], json!(claimable.unwrap()));
    assert_eq!(filled[0]["open"], json!(true));
    // The rest is taken: the generation closes, and what can be claimed is final.
    host.act("carol", take(2, 0, 900_000, 1_000, 1)).unwrap();
    host.block();
    let (remaining, claimable) = host.chain.model.order_figures(id).unwrap();
    let closed = host.latest(&orders)["orders"].clone();
    assert_eq!((closed[0]["remaining"].clone(), closed[0]["claimable"].clone(), closed[0]["open"].clone()), (json!(remaining), json!(claimable.unwrap()), json!(false)));
    assert_eq!(host.reads_taken(), Vec::<String>::new(), "from the events alone");
}

#[test]
fn an_intent_changes_nothing_in_the_picture_before_the_services_event() {
    let mut host = two_markets();
    let orders = host.open(ORDERS);
    let balances = host.open(BALANCES);
    let before = (host.latest(&orders), host.latest(&balances));
    let held = ex_client_plugin::held();
    // The transaction is on its way: the answers say `pending`, and say what they said.
    host.hold_submit = true;
    let sent = host.send("ex", VIEW, "place_limit", ask(1, 40_000, 230, 100));
    let waiting = host.answers(&orders);
    assert!(waiting.iter().any(|(_, pending, _)| *pending), "the view is told something is on its way");
    assert!(waiting.iter().all(|(_, _, answer)| answer["data"] == before.0));
    // It is applied; the block is not heard yet: still nothing changed.
    host.release();
    let receipt: api::Receipt = psio::from_pssz(&host.replies.remove(&sent).expect("the receipt").body).unwrap();
    assert_eq!(receipt.state, state::APPLIED);
    assert_eq!(host.chain.model.orders.values().filter(|o| o.owner == "alice").count(), 1, "the chain has the order");
    let applied = host.answers(&orders);
    assert!(applied.iter().all(|(_, _, answer)| answer["data"] == before.0), "{applied:?}");
    assert!(!applied.last().unwrap().1, "nothing is on its way any more");
    assert!(host.answers(&balances).iter().all(|(_, _, answer)| answer["data"] == before.1));
    assert_eq!(ex_client_plugin::held(), held, "the picture is what it was");
    // THE EVENT changes it.
    host.block();
    let after = host.latest(&orders);
    assert_eq!(after["orders"][0]["remaining"], json!(40_000));
    assert_eq!(host.latest(&balances)["balances"][0]["inOrders"], json!(40_000));
    assert!(host.reads_taken().is_empty());
}

#[test]
fn a_deposit_is_one_transaction_through_the_wallet_with_the_report_appended() {
    let mut host = two_markets();
    let balances = host.open(BALANCES);
    let first = host.latest(&balances);
    let (spot, wallet) = (first["balances"][0]["spot"].as_u64().unwrap(), first["balances"][0]["wallet"].as_u64().unwrap());
    assert_eq!(wallet, 500_000_000, "the wallet lets this app read: the person's own balance is shown");
    let receipt = host.intent("deposit", psio::to_pssz(&(BASE, 12_345u64, "SPOT".to_string(), None::<u32>, false)));
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    // open, the person's own transfer (asked of the wallet, 1.2345 with the token's 4 places), report.
    let steps = host.applied.last().unwrap().clone();
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0], Step::Ex("open".into(), psio::to_pssz(&(BASE,))));
    assert_eq!(steps[1], Step::Pay { token: BASE, from: Address::wallet("alice"), to: Address::spot("alice"), amount: 12_345, memo: "deposit".into() });
    assert_eq!(steps[2], Step::Ex("report".into(), psio::to_pssz(&(BASE,))));
    assert_eq!(host.wallet.payments.last().unwrap().amount, "1.2345");
    // The spot balance moves when the service's event says so (the report's), and not before.
    assert!(host.answers(&balances).iter().all(|(_, _, a)| a["data"]["balances"][0]["spot"] == json!(spot)));
    host.block();
    let after = host.latest(&balances);
    assert_eq!(after["balances"][0]["spot"], json!(spot + 12_345));
    // (The wallet's own figure has no event: it was asked for again after the person's action.)
    assert_eq!(after["balances"][0]["wallet"], json!(wallet - 12_345));

    // A withdrawal: the transfer home and the report.
    let receipt = host.intent("withdraw", psio::to_pssz(&(BASE, 345u64)));
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    let steps = host.applied.last().unwrap().clone();
    assert_eq!(steps, vec![Step::Pay { token: BASE, from: Address::spot("alice"), to: Address::wallet("alice"), amount: 345, memo: "withdraw".into() }, Step::Ex("report".into(), psio::to_pssz(&(BASE,)))]);
    host.block();
    assert_eq!(host.latest(&balances)["balances"][0]["spot"], json!(spot + 12_000));
}

#[test]
fn a_payment_the_person_has_not_approved_is_passed_up_and_nothing_is_sent() {
    let mut host = two_markets();
    host.wallet.approve = false;
    let receipt = host.intent("deposit", psio::to_pssz(&(BASE, 100u64, "SPOT".to_string(), None::<u32>, false)));
    assert_eq!((receipt.state.as_str(), receipt.ask.as_deref()), (state::NEEDS_USER, Some("tokens/pay-1")));
    assert!(host.applied.is_empty() && host.refused.is_empty());
    // Margin is not open.
    let receipt = host.intent("deposit", psio::to_pssz(&(BASE, 100u64, "MARGIN".to_string(), Some(1u32), false)));
    assert_eq!((receipt.state.as_str(), receipt.refused.as_deref()), (state::REFUSED, Some(api::MARGIN_NOT_OPEN)));
    // The chain's refusal is the receipt's words.
    let receipt = host.intent("cancel", psio::to_pssz(&(999u64,)));
    assert_eq!(receipt.state, state::REFUSED);
    assert_eq!(receipt.refused, host.refused.last().cloned());
}

#[test]
fn a_node_that_does_not_follow_says_so_and_nothing_is_asked_again_without_the_persons_action() {
    let mut host = two_markets();
    host.follows = false;
    let market = host.open(MARKET);
    let orders = host.open(ORDERS);
    let first = host.latest(&market);
    assert_eq!(first["stamp"]["live"], json!(false), "answered, not live");
    assert_eq!(first["market"]["pool"]["base"], json!(10_000_000));
    host.answers(&orders);
    // Each part's subscription ended (`no-place`) and none was asked for again by itself. The second view
    // opening its query (a navigation) asked once more for the one part that had ended by then, the market:
    // this host holds that until the node has a place.
    assert_eq!((host.subscribed.len(), host.held_subscriptions()), (4, 1), "{:?}", host.subscribed);
    host.reads_taken();
    // The chain moves on; time passes: NOTHING refreshes, and nothing is asked.
    host.act("bob", take(1, 0, 50_000, 1_000, 1)).unwrap();
    host.block();
    host.block_after(600);
    host.wait(3_600_000);
    assert!(host.quiet(&market) && host.quiet(&orders));
    assert_eq!((host.reads_taken(), host.subscribed.len()), (Vec::<String>::new(), 4));
    assert!(host.slept.is_empty(), "no timer of the plugin's own: {:?}", host.slept);
    // THE PERSON'S OWN ACTION, applied: each part held is read again, once; and the two parts whose
    // subscription was not asked for again yet (the list, the person's) are, once.
    let receipt = host.intent("place_limit", ask(1, 40_000, 300, 100));
    assert_eq!(receipt.state, state::APPLIED);
    let reads = host.reads_taken();
    assert_eq!(reads.len(), 3, "the list, the open market, the person: {reads:?}");
    assert_eq!((host.subscribed.len(), host.held_subscriptions()), (6, 3));
    let now = host.latest(&market);
    assert_eq!(now["market"]["pool"]["base"], json!(host.chain.model.markets[&1].x));
    assert_eq!(now["stamp"]["live"], json!(false));
    assert_eq!(host.latest(&orders)["orders"][0]["remaining"], json!(40_000));
    // The person's own asking reads again too; the subscriptions asked for already are not asked for twice.
    host.act("bob", take(1, 0, 10_000, 1_000, 1)).unwrap();
    host.block();
    assert!(host.quiet(&market));
    assert_eq!(host.view("refresh", psio::to_pssz(&())).map(|b| psio::from_pssz::<bool>(&b).unwrap()), Ok(true));
    assert_eq!(host.reads_taken().len(), 3);
    assert_eq!((host.subscribed.len(), host.held_subscriptions()), (6, 3));
    assert_eq!(host.latest(&market)["market"]["pool"]["base"], json!(host.chain.model.markets[&1].x));
    // The node has a place again: the subscriptions the host held are answered, and it is live.
    host.place();
    assert_eq!(host.latest(&market)["stamp"]["live"], json!(true));
    host.act("bob", take(1, 0, 10_000, 1_000, 1)).unwrap();
    host.block();
    assert_eq!(host.latest(&market)["market"]["pool"]["base"], json!(host.chain.model.markets[&1].x));
    assert!(host.reads_taken().is_empty(), "live again: by events");
}

#[test]
fn a_tick_reads_nothing() {
    let mut host = two_markets();
    let _market = host.open(MARKET);
    let _orders = host.open(ORDERS);
    host.block();
    host.reads_taken();
    host.subscribed_taken();
    for _ in 0..3 {
        assert_eq!(host.view("tick", psio::to_pssz(&())).map(|b| psio::from_pssz::<bool>(&b).unwrap()), Ok(false));
    }
    assert!(host.reads_taken().is_empty() && host.subscribed_taken().is_empty());
    assert!(host.applied.is_empty() && host.wallet.calls.iter().all(|c| c == "token" || c == "sources_of_user" || c == "my_permission"));
}

/// THE CONTRACT HAS NO CALL THAT READS: a view asks by a live query and
/// does by an intent. Every method of the interface but `live` is the
/// broker's `login` or an intent answering a receipt (or a plain yes).
#[test]
fn the_interface_has_no_method_that_reads() {
    let source = include_str!("../api/src/lib.rs");
    let interface = &source[source.find("interface! {").expect("the interface")..];
    let methods: Vec<(&str, &str)> = interface
        .lines()
        .filter_map(|line| line.trim().strip_prefix("fn "))
        .map(|rest| (rest.split('(').next().unwrap(), rest.rsplit_once("->").map_or("", |(_, r)| r.trim().trim_end_matches(';'))))
        .collect();
    let intents = [
        "request_read", "deposit", "withdraw", "create_market", "place_limit", "take", "cancel", "cancel_all", "claim", "set_expiry", "place_stop", "cancel_stop", "tick", "enter_pool", "exit_pool", "forget_history", "refresh", "to_margin",
        "to_spot", "withdraw_margin",
    ];
    let mut expected = vec!["login", "live"];
    expected.extend(intents);
    assert_eq!(methods.iter().map(|(name, _)| *name).collect::<Vec<_>>(), expected, "a method was added: a read belongs in the live schema, not here");
    for (name, result) in &methods {
        match *name {
            "login" => assert_eq!(*result, ""),
            "live" => assert_eq!(*result, "psibase_client_plugin::live::Live"),
            _ => assert!(["Receipt", "bool"].contains(result), "{name} answers {result}: an intent answers its receipt, never data"),
        }
    }
    // And the plugin answers nothing else: what a read would be called is no method.
    let mut host = Host::with_market();
    for read in ["markets", "market", "book", "orders", "balances", "history", "quote", "get_picture"] {
        let refused = host.view(read, psio::to_pssz(&())).unwrap_err();
        assert!(refused.contains("no such method") || refused.contains("unknown"), "{read}: {refused}");
    }
    // And only the exchange's own view is answered.
    assert!(host.call_on("other", "other/view", "cancel", psio::to_pssz(&(1u64,))).unwrap_err().contains(api::NOT_YOURS));
    assert!(host.call_on("other", "other", "live", psio::to_pssz(&(Vec::<u8>::new(),))).is_err());
}
