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
const MARKET: &str = "{ market(id: 1) { pool { base quote } } stamp { block } }";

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
fn a_deposit_is_one_transaction_its_open_and_the_persons_own_transfer_added_by_the_wallet() {
    let mut host = two_markets();
    let balances = host.open(BALANCES);
    let first = host.latest(&balances);
    let (spot, wallet) = (first["balances"][0]["spot"].as_u64().unwrap(), first["balances"][0]["wallet"].as_u64().unwrap());
    assert_eq!(wallet, 500_000_000, "the wallet lets this app read: the person's own balance is shown");
    let receipt = host.intent("deposit", psio::to_pssz(&(BASE, 12_345u64, "SPOT".to_string(), None::<u32>, false)));
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    // open, then the person's own transfer (asked of the wallet, 1.2345 with the token's 4 places), and nothing after.
    let steps = host.applied.last().unwrap().clone();
    assert_eq!(steps, vec![Step::Ex("open".into(), psio::to_pssz(&(BASE,))), Step::Pay { token: BASE, from: Address::wallet("alice"), to: Address::spot("alice"), amount: 12_345, memo: "deposit".into() }]);
    let asked = host.wallet.payments.last().unwrap();
    assert_eq!((asked.amount.as_str(), asked.standing.clone(), asked.back.as_str()), ("1.2345", None, "/"));
    // The exchange balance moves when the wallet says the row did (the block), and not before.
    assert!(host.answers(&balances).iter().all(|(_, _, a)| a["data"]["balances"][0]["spot"] == json!(spot)));
    host.block();
    let after = host.latest(&balances);
    assert_eq!(after["balances"][0]["spot"], json!(spot + 12_345));
    // (The person's own balance was asked for again after their action.)
    assert_eq!(after["balances"][0]["wallet"], json!(wallet - 12_345));

    // A withdrawal: the transfer home, alone; never with a standing permission (the wallet gives none for it).
    let receipt = host.intent("withdraw", psio::to_pssz(&(BASE, 345u64)));
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    assert_eq!(host.applied.last().unwrap(), &vec![Step::Pay { token: BASE, from: Address::spot("alice"), to: Address::wallet("alice"), amount: 345, memo: "withdraw".into() }]);
    assert_eq!(host.wallet.payments.last().unwrap().standing, None);
    host.block();
    assert_eq!(host.latest(&balances)["balances"][0]["spot"], json!(spot + 12_000));
    // A deposit that asks for a standing permission names its limits: this amount, once a day.
    let receipt = host.intent("deposit", psio::to_pssz(&(BASE, 500u64, "SPOT".to_string(), None::<u32>, true)));
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    assert_eq!(host.wallet.payments.last().unwrap().standing, Some(tokens_client_api::Limits { each: "0.0500".into(), total: "0.0500".into(), days: 1 }));
    assert_eq!(host.open_transactions(), 0);
}

/// THE WALLET'S APPROVAL, as the real plugin gives it (`request_payment`): what the person has not allowed
/// is on the wallet's record under an id and its call fails `needs-user` with it. THE INTENT'S OWN CALL ENDS
/// IN THAT FAILURE, as the wallet said it: a host offers the way to the wallet's page only to a call that
/// ended so (`Supervisor/ui/src/host/host.ts`, "ANOTHER APP'S `needs-user` ended this call"). The person
/// decides in the wallet; the SAME request asked again finds the decision, and an approval is used ONCE.
#[test]
fn a_payment_is_the_persons_to_allow_in_the_wallet_and_an_approval_covers_that_request_once() {
    let mut host = two_markets();
    // (A page at the exchange's own address: the wallet's view is not shown over it; the call ends at once.
    // In Home's frame and in a terminal the host shows the wallet's view and the plugin's call to the wallet
    // waits for the decision: that is the wallet answering `true` or `false`, below.)
    host.wallet.approve = false;
    let deposit = |host: &mut Host, amount: u64| host.view("deposit", psio::to_pssz(&(BASE, amount, "SPOT".to_string(), None::<u32>, false))).map(|receipt| psio::from_pssz::<api::Receipt>(&receipt).unwrap());
    // The request the wallet has on record for a call that ended in its `needs-user`, and its sentence.
    let needed = |ended: Result<api::Receipt, String>| -> (String, String) {
        let failure = ended.expect_err("the call ends in the wallet's failure");
        let rest = failure.strip_prefix("needs-user: tokens ").unwrap_or_else(|| panic!("the wallet's own failure, as it said it: {failure}"));
        let (id, sentence) = rest.split_once(": ").expect("its sentence");
        (id.to_string(), sentence.to_string())
    };
    let (asked, sentence) = needed(deposit(&mut host, 100));
    let id = host.wallet.waiting()[0].clone();
    assert_eq!((asked.as_str(), sentence.as_str()), (id.as_str(), "Wallet needs your OK: @ex wants to move 0.0100 issuer.#1."));
    // Nothing was sent, and the transaction the plugin had opened for it is dropped.
    assert!(host.applied.is_empty() && host.refused.is_empty());
    assert_eq!(host.open_transactions(), 0);
    // Asked again before the person decided: the same request, the same id; no second one waits.
    assert_eq!(needed(deposit(&mut host, 100)).0, id);
    assert_eq!(host.wallet.waiting(), vec![id.clone()]);
    // Another amount is another request: the approval of the first does not cover it.
    host.wallet.decide(&id, true);
    let other = needed(deposit(&mut host, 101)).0;
    assert!(other != id && host.applied.is_empty());
    // The person allowed it in the wallet; the view asks again: ONE transaction, the open and the transfer.
    let receipt = deposit(&mut host, 100).unwrap();
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    assert_eq!(host.applied, vec![vec![Step::Ex("open".into(), psio::to_pssz(&(BASE,))), Step::Pay { token: BASE, from: Address::wallet("alice"), to: Address::spot("alice"), amount: 100, memo: "deposit".into() }]]);
    // ONCE: the same deposit again is asked of the person again.
    let no = needed(deposit(&mut host, 100)).0;
    assert_eq!(host.applied.len(), 1);
    // The person says no: heard once, as a refusal; nothing is sent, and the next asking asks them anew.
    host.wallet.decide(&no, false);
    let receipt = deposit(&mut host, 100).unwrap();
    assert_eq!((receipt.state.as_str(), receipt.refused.as_deref()), (state::REFUSED, Some("declined")));
    assert_eq!((host.applied.len(), host.open_transactions()), (1, 0));
    needed(deposit(&mut host, 100));
    // A withdrawal is asked the same way, and is the transfer home alone.
    let withdraw = |host: &mut Host| host.view("withdraw", psio::to_pssz(&(BASE, 40u64))).map(|receipt| psio::from_pssz::<api::Receipt>(&receipt).unwrap());
    let id = needed(withdraw(&mut host)).0;
    assert_eq!((host.applied.len(), host.open_transactions()), (1, 0));
    host.wallet.decide(&id, true);
    assert_eq!(withdraw(&mut host).unwrap().state, state::APPLIED);
    assert_eq!(host.applied.last().unwrap(), &vec![Step::Pay { token: BASE, from: Address::spot("alice"), to: Address::wallet("alice"), amount: 40, memo: "withdraw".into() }]);
    // An approval that was not used runs out (15 minutes): the request is asked anew.
    let waits = needed(deposit(&mut host, 300)).0;
    host.wallet.decide(&waits, true);
    host.wait(901_000);
    assert!(needed(deposit(&mut host, 300)).0 != waits);
    // The wallet takes no more than 8 waiting requests of one app: THAT is its refusal, and a receipt's words.
    let mut last = None;
    for amount in 400..420u64 {
        if let Ok(receipt) = deposit(&mut host, amount) {
            last = Some(receipt);
            break;
        }
    }
    let last = last.expect("the ninth is refused");
    assert_eq!(last.state, state::REFUSED);
    assert_eq!(last.refused.as_deref(), Some("ex has 8 requests waiting for alice in the wallet already: no more are taken until those are decided or run out"));
    assert_eq!((host.wallet.waiting().len(), host.open_transactions(), host.applied.len()), (8, 0, 2));
    // THE READ GRANT is asked the same way: not yet decided, the call ends in the wallet's failure with its request.
    host.wallet.read = None;
    let failure = host.view("request_read", psio::to_pssz(&())).expect_err("the wallet's failure");
    assert_eq!(failure, "needs-user: tokens read-1: whether ex may read your balances is yours to decide, in tokens");
}

#[test]
fn margin_is_not_open_and_the_chains_refusal_is_the_receipts_words() {
    let mut host = two_markets();
    let receipt = host.intent("deposit", psio::to_pssz(&(BASE, 100u64, "MARGIN".to_string(), Some(1u32), false)));
    assert_eq!((receipt.state.as_str(), receipt.refused.as_deref()), (state::REFUSED, Some(api::MARGIN_NOT_OPEN)));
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
    assert!(!host.followed(&market), "answered, not live");
    assert_eq!(first["market"]["pool"]["base"], json!(10_000_000));
    host.answers(&orders);
    // The subscription ended (`no-place`) and was not asked for again by itself. The second view opening its
    // query (a navigation) asked once more for what had ended by then (the market: held by this host until
    // the node has a place), and then, since its own parts were not named, opened the ONE subscription anew
    // with all three parts (which replaced the held one): answered, and ended `no-place` again.
    assert_eq!((host.subscribed.len(), host.held_subscriptions()), (3, 0), "{:?}", host.subscribed);
    assert!(host.open_subscriptions().is_empty());
    host.reads_taken();
    // The chain moves on; time passes: NOTHING refreshes, and nothing is asked.
    host.act("bob", take(1, 0, 50_000, 1_000, 1)).unwrap();
    host.block();
    host.block_after(600);
    host.wait(3_600_000);
    assert!(host.quiet(&market) && host.quiet(&orders));
    assert_eq!((host.reads_taken(), host.subscribed.len()), (Vec::<String>::new(), 3));
    assert!(host.slept.is_empty(), "no timer of the plugin's own: {:?}", host.slept);
    // THE PERSON'S OWN ACTION, applied: each part held is read again, once; and the ONE subscription is
    // asked for again, once (held by this host until the node has a place).
    let receipt = host.intent("place_limit", ask(1, 40_000, 300, 100));
    assert_eq!(receipt.state, state::APPLIED);
    let reads = host.reads_taken();
    assert_eq!(reads.len(), 3, "the list, the open market, the person: {reads:?}");
    assert_eq!((host.subscribed.len(), host.held_subscriptions()), (4, 1));
    let now = host.latest(&market);
    assert_eq!(now["market"]["pool"]["base"], json!(host.chain.model.markets[&1].x));
    assert!(!host.followed(&market));
    assert_eq!(host.latest(&orders)["orders"][0]["remaining"], json!(40_000));
    // The person's own asking reads again too; the subscriptions asked for already are not asked for twice.
    host.act("bob", take(1, 0, 10_000, 1_000, 1)).unwrap();
    host.block();
    assert!(host.quiet(&market));
    assert_eq!(host.view("refresh", psio::to_pssz(&())).map(|b| psio::from_pssz::<bool>(&b).unwrap()), Ok(true));
    assert_eq!(host.reads_taken().len(), 3);
    assert_eq!((host.subscribed.len(), host.held_subscriptions()), (4, 1));
    assert_eq!(host.latest(&market)["market"]["pool"]["base"], json!(host.chain.model.markets[&1].x));
    // The node has a place again: the subscriptions the host held are answered, and it is live.
    host.place();
    host.latest(&market);
    assert!(host.followed(&market), "the views are told: live");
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
    assert!(host.applied.is_empty() && host.wallet.calls.iter().all(|c| c == "token" || c == "sources_of_user"));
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
