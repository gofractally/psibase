//! What a view does is an intent: one transaction, and nothing in the
//! picture changes before the service's event says so. What has no event
//! (a node that does not follow) is read again only on the person's own
//! action or asking.

mod common;
use common::*;
use ex_client_plugin::api::{state, OrderInput as Order, RatioInput};
use serde_json::json;

const ORDERS: &str =
    "{ orders { id market side price { m x } remaining claimable open expires auto } }";
const BALANCES: &str =
    "{ balances(tokens: [1, 2]) { token { id } wallet spot inOrders claimable } }";
const MARKET: &str = "{ market(id: 1) { pool { base quote } } stamp { block } }";

fn two_markets() -> Host {
    let mut host = Host::with_market();
    host.act(
        "carol",
        Action::CreateMarket {
            base: BASE,
            quote: OTHER,
            base_amount: 10_000_000,
            quote_amount: 5_000_000,
            fee_ppm: 1000,
            base_name: String::new(),
            quote_name: String::new(),
        },
    )
    .unwrap();
    host.block();
    host
}

fn ask(market: u32, amount: u64, quote: u64, base: u64) -> Vec<u8> {
    psio::to_pssz(&(Order {
        market,
        mode: "SPOT".into(),
        side: "SELL".into(),
        amount,
        limit: RatioInput { quote, base },
        kind: "STANDARD".into(),
        expires: None,
        auto: false,
    },))
}

#[test]
fn a_makers_remaining_and_claimable_follow_the_public_level_events_of_a_market_that_is_not_open() {
    let mut host = two_markets();
    let orders = host.open(ORDERS);
    assert_eq!(host.latest(&orders)["orders"], json!([]));
    // Market 2 is on no screen: nothing of it is subscribed to but the person's own part.
    assert!(host
        .open_subscriptions()
        .iter()
        .all(|text| !text.contains("market(id: 2)")));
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
    // (To collect: what a claim PAYS the order, as everywhere it is shown.)
    let figures = |host: &Host| {
        let (remaining, _) = host.chain.model.order_figures(id).unwrap();
        (remaining, host.chain.model.order_pays(id))
    };
    let (remaining, claimable) = figures(&host);
    assert!(
        remaining > 0 && remaining < 500_000 && claimable.unwrap() > 0,
        "the take reached the order: {remaining} left"
    );
    let filled = host.latest(&orders)["orders"].clone();
    assert_eq!(filled[0]["remaining"], json!(remaining));
    assert_eq!(filled[0]["claimable"], json!(claimable.unwrap()));
    assert_eq!(filled[0]["open"], json!(true));
    // The rest is taken: the generation closes, and what can be claimed is final.
    host.act("carol", take(2, 0, 900_000, 1_000, 1)).unwrap();
    host.block();
    let (remaining, claimable) = figures(&host);
    let closed = host.latest(&orders)["orders"].clone();
    assert_eq!(
        (
            closed[0]["remaining"].clone(),
            closed[0]["claimable"].clone(),
            closed[0]["open"].clone()
        ),
        (json!(remaining), json!(claimable.unwrap()), json!(false))
    );
    assert_eq!(
        host.reads_taken(),
        Vec::<String>::new(),
        "from the events alone"
    );
}

/// Rule 8's last line (2026-12-19): an order that is PAID stands at its level's figure from then on. A
/// claim of an open generation sends the person's `orderChanged`, with the figure moved, and the
/// generation's `levelChanged` with what it is still due: what rests is as held, and nothing can be claimed
/// until the level is paid again.
#[test]
fn a_paid_order_keeps_what_rests_and_can_claim_only_what_it_earns_after() {
    let mut host = two_markets();
    let orders = host.open(ORDERS);
    host.act("carol", limit(2, 1, 300_000, 51, 100)).unwrap();
    let receipt = host.intent("place_limit", ask(2, 500_000, 51, 100));
    assert_eq!(receipt.state, state::APPLIED);
    host.block();
    let id = host.latest(&orders)["orders"][0]["id"].as_u64().unwrap();
    host.act("bob", take(2, 0, 300_000, 1_000, 1)).unwrap();
    host.block();
    let (remaining, _) = host.chain.model.order_figures(id).unwrap();
    let earned = host.chain.model.order_pays(id);
    assert!(
        remaining > 0 && earned.unwrap() > 0,
        "the take reached the order: {remaining} left"
    );
    host.reads_taken();

    // She claims, in a block that holds nothing else: no level event of it is at hand.
    let receipt = host.intent("claim", psio::to_pssz(&(id,)));
    assert_eq!(receipt.state, state::APPLIED);
    host.block();
    let paid = host.latest(&orders)["orders"].clone();
    assert_eq!(
        (
            paid[0]["id"].clone(),
            paid[0]["remaining"].clone(),
            paid[0]["claimable"].clone(),
            paid[0]["open"].clone()
        ),
        (json!(id), json!(remaining), json!(0), json!(true))
    );

    // The level is paid again: she can claim her part of THAT, which is less than her part of all that
    // was paid in since she joined.
    host.act("bob", take(2, 0, 100_000, 1_000, 1)).unwrap();
    host.block();
    let (left, _) = host.chain.model.order_figures(id).unwrap();
    let since = host.chain.model.order_pays(id);
    assert!(
        left < remaining && since.unwrap() > 0,
        "the second take reached the order: {left} left"
    );
    let after = host.latest(&orders)["orders"].clone();
    assert_eq!(
        (after[0]["remaining"].clone(), after[0]["claimable"].clone()),
        (json!(left), json!(since.unwrap()))
    );
    assert_eq!(
        host.reads_taken(),
        Vec::<String>::new(),
        "from the events alone"
    );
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
    assert!(
        waiting.iter().any(|(_, pending, _)| *pending),
        "the view is told something is on its way"
    );
    assert!(waiting
        .iter()
        .all(|(_, _, answer)| answer["data"] == before.0));
    // It is applied; the block is not heard yet: still nothing changed.
    host.release();
    let receipt: api::Receipt =
        psio::from_pssz(&host.replies.remove(&sent).expect("the receipt").body).unwrap();
    assert_eq!(receipt.state, state::APPLIED);
    assert_eq!(
        host.chain
            .model
            .orders
            .values()
            .filter(|o| o.owner == "alice")
            .count(),
        1,
        "the chain has the order"
    );
    let applied = host.answers(&orders);
    assert!(
        applied
            .iter()
            .all(|(_, _, answer)| answer["data"] == before.0),
        "{applied:?}"
    );
    assert!(!applied.last().unwrap().1, "nothing is on its way any more");
    assert!(host
        .answers(&balances)
        .iter()
        .all(|(_, _, answer)| answer["data"] == before.1));
    assert_eq!(ex_client_plugin::held(), held, "the picture is what it was");
    // THE EVENT changes it.
    host.block();
    let after = host.latest(&orders);
    assert_eq!(after["orders"][0]["remaining"], json!(40_000));
    assert_eq!(
        host.latest(&balances)["balances"][0]["inOrders"],
        json!(40_000)
    );
    assert!(host.reads_taken().is_empty());
}

#[test]
fn a_deposit_is_one_transaction_its_open_and_the_persons_own_transfer_added_by_the_wallet() {
    let mut host = two_markets();
    let balances = host.open(BALANCES);
    let first = host.latest(&balances);
    let (spot, wallet) = (
        first["balances"][0]["spot"].as_u64().unwrap(),
        first["balances"][0]["wallet"].as_u64().unwrap(),
    );
    assert_eq!(
        wallet, 500_000_000,
        "the wallet lets this app read: the person's own balance is shown"
    );
    let receipt = host.intent(
        "deposit",
        psio::to_pssz(&(BASE, 12_345u64, "SPOT".to_string(), None::<u32>, false)),
    );
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    // open, then the person's own transfer (asked of the wallet, 1.2345 with the token's 4 places), and nothing after.
    let steps = host.applied.last().unwrap().clone();
    assert_eq!(
        steps,
        vec![
            Step::Ex("open".into(), psio::to_pssz(&(BASE,))),
            Step::Pay {
                token: BASE,
                from: Address::wallet("alice"),
                to: Address::spot("alice"),
                amount: 12_345,
                memo: "deposit".into()
            }
        ]
    );
    let asked = host.wallet.payments.last().unwrap();
    assert_eq!(
        (
            asked.amount.as_str(),
            asked.standing.clone(),
            asked.back.as_str()
        ),
        ("1.2345", None, "/")
    );
    // The exchange balance moves when the wallet says the row did (the block), and not before.
    assert!(host
        .answers(&balances)
        .iter()
        .all(|(_, _, a)| a["data"]["balances"][0]["spot"] == json!(spot)));
    host.block();
    let after = host.latest(&balances);
    assert_eq!(after["balances"][0]["spot"], json!(spot + 12_345));
    // (The person's own balance was asked for again after their action.)
    assert_eq!(after["balances"][0]["wallet"], json!(wallet - 12_345));

    // A withdrawal: the transfer home, alone; never with a standing permission (the wallet gives none for it).
    let receipt = host.intent("withdraw", psio::to_pssz(&(BASE, 345u64)));
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    assert_eq!(
        host.applied.last().unwrap(),
        &vec![Step::Pay {
            token: BASE,
            from: Address::spot("alice"),
            to: Address::wallet("alice"),
            amount: 345,
            memo: "withdraw".into()
        }]
    );
    assert_eq!(host.wallet.payments.last().unwrap().standing, None);
    host.block();
    assert_eq!(
        host.latest(&balances)["balances"][0]["spot"],
        json!(spot + 12_000)
    );
    // A deposit that asks for a standing permission names its limits: this amount, once a day.
    let receipt = host.intent(
        "deposit",
        psio::to_pssz(&(BASE, 500u64, "SPOT".to_string(), None::<u32>, true)),
    );
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    assert_eq!(
        host.wallet.payments.last().unwrap().standing,
        Some(tokens_client_api::Limits {
            each: "0.0500".into(),
            total: "0.0500".into(),
            days: 1
        })
    );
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
    // (A host that does not show the wallet's view: the call ends at once. In Home's frame, where the page
    // is used, and in a terminal the host shows the wallet's view and the plugin's call to the wallet waits
    // for the decision: that is the wallet answering `true` or `false`, below.)
    host.wallet.approve = false;
    let deposit = |host: &mut Host, amount: u64| {
        host.view(
            "deposit",
            psio::to_pssz(&(BASE, amount, "SPOT".to_string(), None::<u32>, false)),
        )
        .map(|receipt| psio::from_pssz::<api::Receipt>(&receipt).unwrap())
    };
    // The request the wallet has on record for a call that ended in its `needs-user`, and its sentence.
    let needed = |ended: Result<api::Receipt, String>| -> (String, String) {
        let failure = ended.expect_err("the call ends in the wallet's failure");
        let rest = failure
            .strip_prefix("needs-user: tokens ")
            .unwrap_or_else(|| panic!("the wallet's own failure, as it said it: {failure}"));
        let (id, sentence) = rest.split_once(": ").expect("its sentence");
        (id.to_string(), sentence.to_string())
    };
    let (asked, sentence) = needed(deposit(&mut host, 100));
    let id = host.wallet.waiting()[0].clone();
    assert_eq!(
        (asked.as_str(), sentence.as_str()),
        (
            id.as_str(),
            "Wallet needs your OK: @ex wants to move 0.0100 issuer.#1."
        )
    );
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
    assert_eq!(
        host.applied,
        vec![vec![
            Step::Ex("open".into(), psio::to_pssz(&(BASE,))),
            Step::Pay {
                token: BASE,
                from: Address::wallet("alice"),
                to: Address::spot("alice"),
                amount: 100,
                memo: "deposit".into()
            }
        ]]
    );
    // ONCE: the same deposit again is asked of the person again.
    let no = needed(deposit(&mut host, 100)).0;
    assert_eq!(host.applied.len(), 1);
    // The person says no: heard once, as a refusal; nothing is sent, and the next asking asks them anew.
    host.wallet.decide(&no, false);
    let receipt = deposit(&mut host, 100).unwrap();
    assert_eq!(
        (receipt.state.as_str(), receipt.refused.as_deref()),
        (state::REFUSED, Some("declined"))
    );
    assert_eq!((host.applied.len(), host.open_transactions()), (1, 0));
    needed(deposit(&mut host, 100));
    // A withdrawal is asked the same way, and is the transfer home alone.
    let withdraw = |host: &mut Host| {
        host.view("withdraw", psio::to_pssz(&(BASE, 40u64)))
            .map(|receipt| psio::from_pssz::<api::Receipt>(&receipt).unwrap())
    };
    let id = needed(withdraw(&mut host)).0;
    assert_eq!((host.applied.len(), host.open_transactions()), (1, 0));
    host.wallet.decide(&id, true);
    assert_eq!(withdraw(&mut host).unwrap().state, state::APPLIED);
    assert_eq!(
        host.applied.last().unwrap(),
        &vec![Step::Pay {
            token: BASE,
            from: Address::spot("alice"),
            to: Address::wallet("alice"),
            amount: 40,
            memo: "withdraw".into()
        }]
    );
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
    assert_eq!(
        (
            host.wallet.waiting().len(),
            host.open_transactions(),
            host.applied.len()
        ),
        (8, 0, 2)
    );
    // THE READ GRANT is asked the same way: not yet decided, the call ends in the wallet's failure with its request.
    host.wallet.read = None;
    let failure = host
        .view("request_read", psio::to_pssz(&()))
        .expect_err("the wallet's failure");
    assert_eq!(failure, "needs-user: tokens read-1: whether ex may read your balances is yours to decide, in tokens");
}

/// A person who holds two tokens in the wallet and nothing at the exchange (no market lists a token yet).
fn newcomer() -> Host {
    let mut host = Host::start();
    for token in [BASE, QUOTE] {
        host.chain
            .model
            .ledger
            .issue(&Address::wallet("dave"), token, 500_000_000, terms::OWN)
            .unwrap();
    }
    host.sign_in("dave");
    host
}

const WALLET_TOKENS: &str = "{ walletTokens { token { id name precision listable } wallet spot } }";

/// A market's making with no short names: THE FIVE OLDER ARGUMENTS ALONE, as a caller of before the names packs
/// them. The intent reads them so (no names), and the plugin's own action, its two names absent, is these bytes.
fn make_market(base: u32, quote: u32, base_amount: u64, quote_amount: u64) -> Vec<u8> {
    psio::to_pssz(&(base, quote, base_amount, quote_amount, 3000u32))
}

fn pay_in(person: &str, token: u32, amount: u64) -> [Step; 2] {
    [
        Step::Ex("open".into(), psio::to_pssz(&(token,))),
        Step::Pay {
            token,
            from: Address::wallet(person),
            to: Address::spot(person),
            amount,
            memo: "deposit".into(),
        },
    ]
}

/// THE FIRST MARKET OF A NETWORK is made from the page by a person who has the two tokens in the wallet and
/// nothing at the exchange: ONE transaction, each token's row opened and paid in from the wallet (the
/// person's own transfer, added by the wallet), and then the market. Its tokens are the wallet's own list.
#[test]
fn the_first_market_is_one_transaction_paid_in_from_the_wallet_and_its_tokens_are_the_wallets_own_list(
) {
    let mut host = newcomer();
    let listed = host.open(WALLET_TOKENS);
    // The wallet's lines of the person's (two tokens; the third they do not have), with what each holds there
    // and at the exchange (nothing), by the wallet's one call.
    let line = |id: u32, name: &str, precision: u8, wallet: u64, spot: u64| json!({ "token": { "id": id, "name": name, "precision": precision, "listable": true }, "wallet": wallet, "spot": spot });
    assert_eq!(
        host.latest(&listed)["walletTokens"],
        json!([
            line(BASE, "issuer.#1", 4, 500_000_000, 0),
            line(QUOTE, "issuer.#2", 2, 500_000_000, 0)
        ])
    );
    assert_eq!(
        host.wallet
            .calls
            .iter()
            .filter(|c| *c == "balances_of_user")
            .count(),
        1
    );
    // (Which tokens: the list's one call. How much of each: the wallet's live answer, ONE query of the two.)
    assert_eq!(
        host.wallet.own_opened,
        vec![vec![BASE, QUOTE]],
        "{:?}",
        host.wallet.calls
    );

    let receipt = host.intent(
        "create_market",
        make_market(BASE, QUOTE, 10_000_000, 2_000_000),
    );
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    let [open_base, pay_base] = pay_in("dave", BASE, 10_000_000);
    let [open_quote, pay_quote] = pay_in("dave", QUOTE, 2_000_000);
    assert_eq!(
        host.applied,
        vec![vec![
            open_base,
            pay_base,
            open_quote,
            pay_quote,
            Step::Ex(
                "createMarket".into(),
                make_market(BASE, QUOTE, 10_000_000, 2_000_000)
            )
        ]]
    );
    // What the wallet was asked: each amount with its own token's places (4 and 2), each time asked, back to the page.
    let asked: Vec<(u32, &str, bool, &str)> = host
        .wallet
        .payments
        .iter()
        .map(|p| {
            (
                p.token,
                p.amount.as_str(),
                p.standing.is_some(),
                p.back.as_str(),
            )
        })
        .collect();
    assert_eq!(
        asked,
        vec![
            (BASE, "1000.0000", false, "/"),
            (QUOTE, "20000.00", false, "/")
        ]
    );
    assert_eq!(host.open_transactions(), 0);
    // The market stands with the liquidity in it, and nothing is left at the exchange beside it.
    host.block();
    let market = &host.chain.model.markets[&1];
    assert_eq!(
        (market.base, market.quote, market.x, market.y),
        (BASE, QUOTE, 10_000_000, 2_000_000)
    );
    assert_eq!(
        (
            host.chain
                .model
                .ledger
                .balance(&Address::spot("dave"), BASE),
            host.chain
                .model
                .ledger
                .balance(&Address::spot("dave"), QUOTE)
        ),
        (0, 0)
    );
    // What is left in the wallet is the wallet's own word, on the query that was open. Which tokens it lists is
    // read again when it says so (its one call): once, no more, and not at the action.
    assert_eq!(
        host.latest(&listed)["walletTokens"],
        json!([
            line(BASE, "issuer.#1", 4, 490_000_000, 0),
            line(QUOTE, "issuer.#2", 2, 498_000_000, 0)
        ])
    );
    assert_eq!(
        host.wallet
            .calls
            .iter()
            .filter(|c| *c == "balances_of_user")
            .count(),
        2
    );
    host.block();
    host.block();
    assert_eq!(
        host.wallet
            .calls
            .iter()
            .filter(|c| *c == "balances_of_user")
            .count(),
        2,
        "a block that moves nothing reads nothing"
    );
    assert_eq!(
        host.wallet.own_opened.len(),
        1,
        "the one query stood: {:?}",
        host.wallet.own_opened
    );
}

/// What the exchange balance holds is used first, and ONLY WHAT IT LACKS is asked of the wallet: nothing where
/// it holds enough; one token's shortfall where the other's is covered. Two tokens the same are the service's
/// refusal, and nobody is asked to pay for that.
#[test]
fn a_market_is_paid_from_the_exchange_balance_and_only_what_that_lacks_is_asked_of_the_wallet() {
    // alice: 1 000 000 000 of each at the exchange, 500 000 000 of each in the wallet.
    let mut host = Host::start();
    let balances = host.open(BALANCES);
    assert_eq!(
        host.latest(&balances)["balances"][0]["spot"],
        json!(1_000_000_000u64)
    );
    // Enough of both: the market alone, and the wallet is asked for no payment.
    let receipt = host.intent(
        "create_market",
        make_market(BASE, QUOTE, 10_000_000, 20_000_000),
    );
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    assert_eq!(
        host.applied,
        vec![vec![Step::Ex(
            "createMarket".into(),
            make_market(BASE, QUOTE, 10_000_000, 20_000_000)
        )]]
    );
    assert!(host.wallet.payments.is_empty());
    host.block();
    // More of one than is held (990 000 000 now): what lacks of THAT one is paid in, and the other is not touched.
    assert_eq!(
        host.latest(&balances)["balances"][0]["spot"],
        json!(990_000_000u64)
    );
    let receipt = host.intent(
        "create_market",
        make_market(BASE, OTHER, 990_000_123, 5_000_000),
    );
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    let [open, pay] = pay_in("alice", BASE, 123);
    assert_eq!(
        host.applied.last().unwrap(),
        &vec![
            open,
            pay,
            Step::Ex(
                "createMarket".into(),
                make_market(BASE, OTHER, 990_000_123, 5_000_000)
            )
        ]
    );
    assert_eq!(
        host.wallet
            .payments
            .iter()
            .map(|p| (p.token, p.amount.as_str()))
            .collect::<Vec<_>>(),
        vec![(BASE, "0.0123")]
    );
    // The same token twice: the service's words; no payment was asked for it.
    let receipt = host.intent(
        "create_market",
        make_market(QUOTE, QUOTE, 2_000_000_000, 2_000_000_000),
    );
    assert_eq!(receipt.state, state::REFUSED, "{receipt:?}");
    assert_eq!(
        (
            host.wallet.payments.len(),
            host.applied.len(),
            host.open_transactions()
        ),
        (1, 2, 0)
    );
}

/// AN EXCHANGE BALANCE THE WALLET COULD NOT SAY IS NOT "NOTHING THERE" (issue 3015): the market is not made on
/// it. The press is refused in the wallet's own words, before a transaction is opened and before the wallet
/// is asked how a token writes an amount or for a payment. When the wallet can say the rows (its own next
/// answer; no reload) the same press makes the market: what the exchange balance holds is used first, and a
/// balance that was read and is nought is paid in whole from the wallet.
fn a_market_is_not_made_on_a_balance_the_wallet_could_not_say(who: &str) {
    const WORDS: &str = "the node could not be asked for what ex holds";
    // 400.0000 of the base at the exchange and none of the quote; 50,000 of each in the wallet.
    let mut ledger = ledger();
    for token in [BASE, QUOTE] {
        ledger
            .issue(&Address::wallet(who), token, 500_000_000, terms::OWN)
            .unwrap();
    }
    ledger
        .issue(&Address::spot(who), BASE, 4_000_000, terms::SPOT)
        .unwrap();
    let mut host = Host::on(ledger);
    host.sign_in(who);
    host.wallet.fail_held = Some(WORDS.into());
    let asked = host.wallet.calls.len();
    let receipt = host.intent(
        "create_market",
        make_market(BASE, QUOTE, 10_000_000, 2_000_000),
    );
    assert_eq!(receipt, api::Receipt::refused(WORDS), "{who}");
    // (All the wallet was asked is the rows: its live query. No token's places, no payment.)
    let of_wallet: Vec<&String> = host.wallet.calls[asked..]
        .iter()
        .filter(|call| *call != "live")
        .collect();
    assert_eq!(
        (host.transactions_opened(), of_wallet),
        (0, vec![]),
        "{who}: nothing is built or asked of the wallet"
    );

    // THE WALLET SAYS THE ROWS: the same press, and only what the exchange balance lacks is paid in.
    host.wallet.fail_held = None;
    host.block();
    let receipt = host.intent(
        "create_market",
        make_market(BASE, QUOTE, 10_000_000, 2_000_000),
    );
    assert_eq!(receipt.state, state::APPLIED, "{who}: {receipt:?}");
    let [open_base, pay_base] = pay_in(who, BASE, 6_000_000);
    let [open_quote, pay_quote] = pay_in(who, QUOTE, 2_000_000);
    assert_eq!(
        host.applied,
        vec![vec![
            open_base,
            pay_base,
            open_quote,
            pay_quote,
            Step::Ex(
                "createMarket".into(),
                make_market(BASE, QUOTE, 10_000_000, 2_000_000)
            )
        ]],
        "{who}"
    );
}

#[test]
fn a_market_is_not_made_on_a_balance_the_wallet_could_not_say_under_a_name_that_is_spelled() {
    a_market_is_not_made_on_a_balance_the_wallet_could_not_say("dave");
}

#[test]
fn a_market_is_not_made_on_a_balance_the_wallet_could_not_say_under_a_name_that_is_hashed() {
    a_market_is_not_made_on_a_balance_the_wallet_could_not_say(HASHED);
}

/// A payment the person does not allow ends it: nothing is sent, also not the payment they did allow, and the
/// transaction is dropped. Where the wallet may not be read, the list says so and is not empty.
#[test]
fn a_first_market_whose_payment_is_declined_moves_nothing_and_an_unread_wallet_is_not_an_empty_list(
) {
    let mut host = newcomer();
    // (The wallet's view is not shown by this host: its call ends with the request, and the person decides it there.)
    host.wallet.approve = false;
    let make = |host: &mut Host| {
        host.view(
            "create_market",
            make_market(BASE, QUOTE, 10_000_000, 2_000_000),
        )
        .map(|receipt| psio::from_pssz::<api::Receipt>(&receipt).unwrap())
    };
    let failure = make(&mut host).expect_err("the wallet's failure");
    assert!(
        failure.starts_with("needs-user: tokens ")
            && failure.ends_with("@ex wants to move 1000.0000 issuer.#1."),
        "{failure}"
    );
    let first = host.wallet.waiting()[0].clone();
    host.wallet.decide(&first, true);
    // The first is allowed; the second is asked, and the person says no to it.
    let failure = make(&mut host).expect_err("the wallet's failure");
    assert!(
        failure.ends_with("@ex wants to move 20000.00 issuer.#2."),
        "{failure}"
    );
    let second = host.wallet.waiting()[0].clone();
    host.wallet.decide(&second, false);
    // (An approval is used once, and the call that used the first ended at the second: where the host does not
    // hold the call through the person's decision, the first is asked again. Under a host that holds it, the
    // two are decided within the one call.)
    assert!(make(&mut host)
        .expect_err("the wallet's failure")
        .ends_with("@ex wants to move 1000.0000 issuer.#1."));
    let again = host.wallet.waiting()[0].clone();
    assert!(again != first && again != second);
    host.wallet.decide(&again, true);
    let receipt = make(&mut host).unwrap();
    assert_eq!(
        (receipt.state.as_str(), receipt.refused.as_deref()),
        (state::REFUSED, Some("declined"))
    );
    assert!(
        host.applied.is_empty() && host.refused.is_empty(),
        "{:?}",
        host.applied
    );
    assert_eq!(host.open_transactions(), 0);
    assert_eq!(
        (
            host.chain
                .model
                .ledger
                .balance(&Address::wallet("dave"), BASE),
            host.chain.model.markets.len()
        ),
        (500_000_000, 0)
    );

    // THE WALLET HAS NOT LET THIS APP READ: the list is null (not known), never an empty list (no tokens).
    let mut host = newcomer();
    host.wallet.read = None;
    let listed = host.open(WALLET_TOKENS);
    assert_eq!(host.latest(&listed)["walletTokens"], json!(null));
    // The person lets it read (asked from the page): the list is there, with no other asking.
    host.wallet.read = Some(true);
    let receipt = host.intent("request_read", psio::to_pssz(&()));
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    let ids: Vec<u64> = host.latest(&listed)["walletTokens"]
        .as_array()
        .expect("the list")
        .iter()
        .map(|l| l["token"]["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids, vec![BASE as u64, QUOTE as u64]);
}

/// THE LIST IS READ WHEN A VIEW OPENS IT (a navigation), once for each: a token the person got since an earlier
/// view read it is in the next view's list. It is not read at a block, nor by anything that is not the person's.
#[test]
fn the_wallets_list_is_read_once_for_each_view_that_opens_it_and_never_at_a_block() {
    let mut host = newcomer();
    let reads = |host: &Host| {
        host.wallet
            .calls
            .iter()
            .filter(|c| *c == "balances_of_user")
            .count()
    };
    let ids = |answer: serde_json::Value| -> Vec<u64> {
        answer["walletTokens"]
            .as_array()
            .expect("the list")
            .iter()
            .map(|l| l["token"]["id"].as_u64().unwrap())
            .collect()
    };
    let first = host.open(WALLET_TOKENS);
    assert_eq!((ids(host.latest(&first)), reads(&host)), (vec![1, 2], 1));
    // Blocks pass, and somebody else acts: the wallet is not asked.
    host.act(
        "carol",
        Action::CreateMarket {
            base: BASE,
            quote: QUOTE,
            base_amount: 10_000_000,
            quote_amount: 20_000_000,
            fee_ppm: 3000,
            base_name: String::new(),
            quote_name: String::new(),
        },
    )
    .unwrap();
    host.block();
    host.block();
    assert_eq!((ids(host.latest(&first)), reads(&host)), (vec![1, 2], 1));
    host.close(first);
    // The person got a third token meanwhile (the wallet sends this app no event of it).
    host.chain
        .model
        .ledger
        .issue(&Address::wallet("dave"), OTHER, 7, terms::OWN)
        .unwrap();
    let second = host.open(WALLET_TOKENS);
    let answer = host.latest(&second);
    assert_eq!((ids(answer.clone()), reads(&host)), (vec![1, 2, 3], 2));
    assert_eq!(
        answer["walletTokens"][2],
        json!({ "token": { "id": 3, "name": "issuer.#3", "precision": 0, "listable": true }, "wallet": 7, "spot": 0 })
    );
    host.block();
    assert_eq!(reads(&host), 2);
}

#[test]
fn margin_is_not_open_and_the_chains_refusal_is_the_receipts_words() {
    let mut host = two_markets();
    let receipt = host.intent(
        "deposit",
        psio::to_pssz(&(BASE, 100u64, "MARGIN".to_string(), Some(1u32), false)),
    );
    assert_eq!(
        (receipt.state.as_str(), receipt.refused.as_deref()),
        (state::REFUSED, Some(api::MARGIN_NOT_OPEN))
    );
    let receipt = host.intent("cancel", psio::to_pssz(&(999u64,)));
    assert_eq!(receipt.state, state::REFUSED);
    assert_eq!(receipt.refused, host.refused.last().cloned());
}

/// How many orders `who` has in `market`, on the chain.
fn open_in(host: &Host, who: &str, market: u32) -> usize {
    host.chain
        .model
        .orders
        .values()
        .filter(|o| o.owner == who && o.market == market)
        .count()
}

fn cancel_all(host: &mut Host, market: u32) -> api::Receipt {
    host.intent("cancel_all", psio::to_pssz(&(market,)))
}

/// `cancelAll` cancels at most 32 orders a call (rule 7b). The receipt of an
/// applied one says whether orders of the person's are still open in THAT
/// market. WHERE THE HOST HANDED NO ANSWER of the action (here): one read,
/// made because of the person's own applied action, of one row. (Where the
/// answer was handed it says so itself, and nothing is read: the tests of
/// the answers, below.)
#[test]
fn a_cancel_all_says_whether_orders_of_the_persons_are_still_open_in_that_market() {
    let mut host = two_markets();
    host.hands = Hands::Nothing;
    // 33 of alice's in market 1, one of hers in market 2, one of bob's in market 1.
    for _ in 0..33 {
        host.act("alice", limit(1, 0, 1_000, 150, 100)).unwrap();
    }
    host.act("alice", limit(2, 0, 1_000, 40, 100)).unwrap();
    host.act("bob", limit(1, 0, 1_000, 150, 100)).unwrap();
    host.block();
    assert_eq!(
        (
            open_in(&host, "alice", 1),
            open_in(&host, "alice", 2),
            open_in(&host, "bob", 1)
        ),
        (33, 1, 1)
    );
    host.reads_taken();

    // 32 go, one is left: more.
    let first = cancel_all(&mut host, 1);
    assert_eq!(
        (first.state.as_str(), first.more),
        (state::APPLIED, Some(true))
    );
    assert_eq!(open_in(&host, "alice", 1), 1);
    // ONE read.
    let asked = host.reads_taken();
    assert_eq!(asked.len(), 1, "{asked:?}");
    host.block();

    // The last one goes. Her order in the other market and bob's in this one are not "more".
    let second = cancel_all(&mut host, 1);
    assert_eq!(
        (second.state.as_str(), second.more),
        (state::APPLIED, Some(false))
    );
    assert_eq!(
        (
            open_in(&host, "alice", 1),
            open_in(&host, "alice", 2),
            open_in(&host, "bob", 1)
        ),
        (0, 1, 1)
    );
    assert_eq!(host.reads_taken().len(), 1);
    host.block();

    // Nothing of hers is left there: the service's refusal, which says nothing of "more" and reads nothing.
    let third = cancel_all(&mut host, 1);
    assert_eq!(
        (third.state.as_str(), third.refused.as_deref(), third.more),
        (state::REFUSED, Some("nothing done"), None)
    );
    assert!(host.reads_taken().is_empty());
    // What the one read asked for: ONE row, not a page of the person's orders.
    assert!(
        asked[0].contains("orders(market: 1, first: 1)"),
        "{asked:?}"
    );
}

/// Exactly as many as one call cancels: none is left, and the receipt says so.
#[test]
fn a_cancel_all_of_exactly_as_many_as_one_call_cancels_leaves_no_more() {
    let mut host = Host::with_market();
    for _ in 0..32 {
        host.act("alice", limit(1, 0, 1_000, 150, 100)).unwrap();
    }
    host.block();
    let receipt = cancel_all(&mut host, 1);
    assert_eq!(
        (receipt.state.as_str(), receipt.more),
        (state::APPLIED, Some(false))
    );
    assert_eq!(open_in(&host, "alice", 1), 0);
}

/// Only an applied `cancel_all` says it: every other intent's receipt says
/// nothing of "more", whatever orders the person has.
#[test]
fn no_other_intents_receipt_says_whether_orders_are_left() {
    let mut host = Host::with_market();
    for _ in 0..3 {
        host.act("alice", limit(1, 0, 1_000, 150, 100)).unwrap();
    }
    host.block();
    let order = *host
        .chain
        .model
        .orders
        .iter()
        .find(|(_, o)| o.owner == "alice")
        .expect("an order of alice's")
        .0;
    host.reads_taken();
    let cancelled = host.intent("cancel", psio::to_pssz(&(order,)));
    assert_eq!(
        (cancelled.state.as_str(), cancelled.more),
        (state::APPLIED, None)
    );
    host.block();
    let placed = host.intent("place_limit", ask(1, 40_000, 230, 100));
    assert_eq!((placed.state.as_str(), placed.more), (state::APPLIED, None));
    assert!(host.reads_taken().is_empty());
}

/// The orders ARE cancelled whatever becomes of the read after (no answer
/// of the action was handed): a read that fails leaves the receipt applied,
/// with nothing said of "more".
#[test]
fn a_cancel_all_whose_read_after_it_fails_is_still_applied_and_says_nothing_of_more() {
    let mut host = Host::with_market();
    host.hands = Hands::Nothing;
    for _ in 0..33 {
        host.act("alice", limit(1, 0, 1_000, 150, 100)).unwrap();
    }
    host.block();
    host.fail_reads = true;
    let receipt = cancel_all(&mut host, 1);
    assert_eq!(
        (
            receipt.state.as_str(),
            receipt.refused.as_deref(),
            receipt.more
        ),
        (state::APPLIED, None, None)
    );
    assert!(receipt.id.is_some());
    assert_eq!(open_in(&host, "alice", 1), 1);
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
    assert_eq!(
        (host.subscribed.len(), host.held_subscriptions()),
        (3, 0),
        "{:?}",
        host.subscribed
    );
    assert!(host.open_subscriptions().is_empty());
    host.reads_taken();
    // The chain moves on; time passes: NOTHING refreshes, and nothing is asked.
    host.act("bob", take(1, 0, 50_000, 1_000, 1)).unwrap();
    host.block();
    host.block_after(600);
    host.wait(3_600_000);
    assert!(host.quiet(&market) && host.quiet(&orders));
    assert_eq!(
        (host.reads_taken(), host.subscribed.len()),
        (Vec::<String>::new(), 3)
    );
    assert!(
        host.slept.is_empty(),
        "no timer of the plugin's own: {:?}",
        host.slept
    );
    // THE PERSON'S OWN ACTION, applied: each part held is read again, once; and the ONE subscription is
    // asked for again, once (held by this host until the node has a place).
    let receipt = host.intent("place_limit", ask(1, 40_000, 300, 100));
    assert_eq!(receipt.state, state::APPLIED);
    let reads = host.reads_taken();
    assert_eq!(
        reads.len(),
        3,
        "the list, the open market, the person: {reads:?}"
    );
    assert_eq!((host.subscribed.len(), host.held_subscriptions()), (4, 1));
    let now = host.latest(&market);
    assert_eq!(
        now["market"]["pool"]["base"],
        json!(host.chain.model.markets[&1].x)
    );
    assert!(!host.followed(&market));
    assert_eq!(
        host.latest(&orders)["orders"][0]["remaining"],
        json!(40_000)
    );
    // The person's own asking reads again too; the subscriptions asked for already are not asked for twice.
    host.act("bob", take(1, 0, 10_000, 1_000, 1)).unwrap();
    host.block();
    assert!(host.quiet(&market));
    assert_eq!(
        host.view("refresh", psio::to_pssz(&()))
            .map(|b| psio::from_pssz::<bool>(&b).unwrap()),
        Ok(true)
    );
    assert_eq!(host.reads_taken().len(), 3);
    assert_eq!((host.subscribed.len(), host.held_subscriptions()), (4, 1));
    assert_eq!(
        host.latest(&market)["market"]["pool"]["base"],
        json!(host.chain.model.markets[&1].x)
    );
    // The node has a place again: the subscriptions the host held are answered, and it is live.
    host.place();
    host.latest(&market);
    assert!(host.followed(&market), "the views are told: live");
    host.act("bob", take(1, 0, 10_000, 1_000, 1)).unwrap();
    host.block();
    assert_eq!(
        host.latest(&market)["market"]["pool"]["base"],
        json!(host.chain.model.markets[&1].x)
    );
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
        assert_eq!(
            host.view("tick", psio::to_pssz(&()))
                .map(|b| psio::from_pssz::<bool>(&b).unwrap()),
            Ok(false)
        );
    }
    assert!(host.reads_taken().is_empty() && host.subscribed_taken().is_empty());
    assert!(
        host.applied.is_empty() && host.wallet.calls.iter().all(|c| c == "token"),
        "{:?}",
        host.wallet.calls
    );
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
        .map(|rest| {
            (
                rest.split('(').next().unwrap(),
                rest.rsplit_once("->")
                    .map_or("", |(_, r)| r.trim().trim_end_matches(';')),
            )
        })
        .collect();
    let intents = [
        "request_read",
        "deposit",
        "withdraw",
        "create_market",
        "place_limit",
        "take",
        "cancel",
        "cancel_all",
        "claim",
        "set_expiry",
        "place_stop",
        "cancel_stop",
        "send_stop",
        "dismiss_stop",
        "tick",
        "allow_auto",
        "enter_pool",
        "exit_pool",
        "forget_history",
        "refresh",
        "to_margin",
        "to_spot",
        "withdraw_margin",
    ];
    let mut expected = vec!["login", "live"];
    expected.extend(intents);
    assert_eq!(
        methods.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        expected,
        "a method was added: a read belongs in the live schema, not here"
    );
    for (name, result) in &methods {
        match *name {
            "login" => assert_eq!(*result, ""),
            "live" => assert_eq!(*result, "psibase_client_plugin::live::Live"),
            _ => assert!(
                ["Receipt", "bool"].contains(result),
                "{name} answers {result}: an intent answers its receipt, never data"
            ),
        }
    }
    // And the plugin answers nothing else: what a read would be called is no method.
    let mut host = Host::with_market();
    for read in [
        "markets",
        "market",
        "book",
        "orders",
        "balances",
        "history",
        "quote",
        "get_picture",
    ] {
        let refused = host.view(read, psio::to_pssz(&())).unwrap_err();
        assert!(
            refused.contains("no such method") || refused.contains("unknown"),
            "{read}: {refused}"
        );
    }
    // And only the exchange's own view is answered.
    assert!(host
        .call_on("other", "other/view", "cancel", psio::to_pssz(&(1u64,)))
        .unwrap_err()
        .contains(api::NOT_YOURS));
    assert!(host
        .call_on(
            "other",
            "other",
            "live",
            psio::to_pssz(&(Vec::<u8>::new(),))
        )
        .is_err());
}

/// THE LEAST TAKE (point 6: D). A market order that would hand over fewer atoms than the service's least
/// (the configuration's figure, held to one whole token of the token paid with) is refused by the service
/// with `order too small`. What the form is told as the amount is typed is that same word, by the chain's OWN
/// figure: the one the configuration's query answered, and the one its event says once `ex` changes it (no
/// read). BASE has four places and QUOTE two; the fee is 0.3%: a sell of 9,970 hands over 9,970 + 30.
///
/// THE FIGURE IS SAID with every quote (`leastTake`), for a view to say what is enough: of the token the
/// side pays with (a sell: base, 10,000 atoms; a buy: quote, one whole token of two places, 100 atoms), by
/// the chain's figure and not the default.
#[test]
fn a_take_under_the_chains_least_is_refused_as_it_is_typed_and_the_figure_follows_its_event() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../ui/src/queries/quote.graphql"
    ))
    .unwrap();
    let prepared = Prepared::new(&text);
    let asked = |side: &str, amount: u64, limit: (u64, u64)| {
        prepared.request(
            &json!({ "market": 1, "mode": "SPOT", "side": side, "amount": amount.to_string(), "limitQuote": limit.0.to_string(), "limitBase": limit.1.to_string(), "kind": "STANDARD", "atLeast": "0" })
                .to_string(),
        )
    };
    let number = |v: &serde_json::Value| -> u64 {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            .unwrap_or_else(|| panic!("a number: {v}"))
    };
    let mut host = Host::with_market();
    let newest = |host: &mut Host, watch: u64| -> serde_json::Value {
        let item = host.watched(watch).pop().expect("a quote");
        prepared.read(&item.answer)["data"]["quote"].clone()
    };
    // This host's chain has the figure at one atom, and the plugin read it: the sale is not refused.
    let small = host.watch(asked("SELL", 9_969, (1, 1_000)));
    let q = newest(&mut host, small);
    assert_eq!(
        (q["refused"].as_str(), number(&q["base"]), number(&q["fee"])),
        (None, 9_969, 30),
        "{q}"
    );
    assert_eq!(number(&q["leastTake"]), 1, "the chain's figure: {q}");
    // `ex` sets the service's default. The quote that is open is answered again, by the event alone.
    host.act("ex", Action::SetMinTake { n: 10_000 }).unwrap();
    host.reads.clear();
    host.block();
    let q = newest(&mut host, small);
    assert_eq!(q["refused"].as_str(), Some("order too small"), "{q}");
    assert_eq!(number(&q["leastTake"]), 10_000, "a sale pays in base: {q}");
    assert!(
        host.reads.is_empty(),
        "the figure is the event's: {:?}",
        host.reads
    );
    host.unwatch(small);
    // One atom more hands over 10,000 with its fee.
    let enough = host.watch(asked("SELL", 9_970, (1, 1_000)));
    let q = newest(&mut host, enough);
    assert_eq!(
        (q["refused"].as_str(), number(&q["base"]), number(&q["fee"])),
        (None, 9_970, 30),
        "{q}"
    );
    host.unwatch(enough);
    // A buy pays in QUOTE, of two places: its least is one whole token, 100 atoms, not 10,000.
    let under = host.watch(asked("BUY", 40, (1_000, 1)));
    let q = newest(&mut host, under);
    assert_eq!(q["refused"].as_str(), Some("order too small"), "{q}");
    assert_eq!(
        number(&q["leastTake"]),
        100,
        "a purchase pays in quote: {q}"
    );
    host.unwatch(under);
    let over = host.watch(asked("BUY", 60, (1_000, 1)));
    let q = newest(&mut host, over);
    assert_eq!(q["refused"].as_str(), None, "{q}");
    assert!(
        (100..10_000).contains(&(number(&q["quote"]) + number(&q["fee"]))),
        "{q}"
    );
    host.unwatch(over);
    // Sent all the same, the service's refusal is the receipt's words, and nothing is traded.
    let receipt = host.intent(
        "take",
        psio::to_pssz(&(
            1u32,
            "SELL".to_string(),
            9_969u64,
            RatioInput {
                quote: 1,
                base: 1_000,
            },
            0u64,
        )),
    );
    assert_eq!(
        (receipt.state.as_str(), receipt.refused.as_deref()),
        (state::REFUSED, Some("order too small"))
    );
}

const MARKET_NAMES: &str = "{ markets { id baseName quoteName } }";

/// A market's making with short names, the last two fields, each optional
/// and bounded to `N` bytes: 32 as a caller gives them to the intent
/// (`api::NameText`), 8 as the plugin sends them on in the action
/// (`api::ShortName`, the service's declared type).
fn make_named<const N: usize>(base: u32, quote: u32, names: [Option<&str>; 2]) -> Vec<u8> {
    let name = |text: Option<&str>| {
        text.map(|t| psio::pssz::BoundedString::<N>::try_from_string(t.to_string()).unwrap())
    };
    psio::to_pssz(&(
        base,
        quote,
        10_000_000u64,
        5_000_000u64,
        3000u32,
        name(names[0]),
        name(names[1]),
    ))
}

/// THE MARKET'S CREATOR GIVES ITS TWO TOKENS SHORT NAMES. The intent sends
/// them on as the action's last two fields, packed bounded to 8 bytes; the
/// market then says them, in the list by its event 0 and in what a reload
/// reads; a market made with the five older arguments alone says "" for
/// both, and one name alone is kept alone. A text that is no name is
/// refused `bad name` with its kind and no market is made: a small letter
/// by the service; a ninth character by the plugin, which cannot pack it,
/// before anybody is asked to pay.
#[test]
fn a_markets_short_names_are_sent_kept_and_said_and_one_that_is_no_name_is_refused_by_kind() {
    let mut host = Host::start();
    let markets = host.open(MARKET_NAMES);
    // EIGHT characters are a name.
    let names = [Some("BTC"), Some("USDOLLR8")];
    let receipt = host.intent("create_market", make_named::<32>(BASE, QUOTE, names));
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    // SENT: the names are in the one action, as given, packed with the service's bound.
    assert_eq!(
        host.applied,
        vec![vec![Step::Ex(
            "createMarket".into(),
            make_named::<8>(BASE, QUOTE, names)
        )]]
    );
    host.block();
    // SAID, by event 0.
    assert_eq!(
        host.latest(&markets)["markets"],
        json!([{ "id": 1, "baseName": "BTC", "quoteName": "USDOLLR8" }])
    );
    // THE FIVE OLDER ARGUMENTS ALONE are read as no names, and sent on as they are: "" for both. One name
    // alone: kept alone, on its own side.
    let five = make_market(BASE, OTHER, 10_000_000, 5_000_000);
    let receipt = host.intent("create_market", five.clone());
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    assert_eq!(
        host.applied.last().unwrap(),
        &vec![Step::Ex("createMarket".into(), five)]
    );
    let receipt = host.intent(
        "create_market",
        make_named::<32>(QUOTE, OTHER, [None, Some("X9")]),
    );
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    host.block();
    let said = json!([
        { "id": 1, "baseName": "BTC", "quoteName": "USDOLLR8" },
        { "id": 2, "baseName": "", "quoteName": "" },
        { "id": 3, "baseName": "", "quoteName": "X9" },
    ]);
    assert_eq!(host.latest(&markets)["markets"], said);
    // A RELOAD READS THE SAME: the list's read and an open market's, by the plugin's own queries.
    let block = host.chain.head();
    let list = host
        .chain
        .answer(None, &ex_client_plugin::wire::base_query());
    let base = ex_client_plugin::wire::base(list.as_bytes(), block).unwrap();
    let names = |m: &ex_client_plugin::picture::MarketP| json!({ "id": m.id, "baseName": m.base_name, "quoteName": m.quote_name });
    assert_eq!(
        json!(base.markets.values().map(names).collect::<Vec<_>>()),
        said
    );
    let open = ex_client_plugin::wire::open(
        host.chain
            .answer(None, &ex_client_plugin::wire::open_query(3, 100))
            .as_bytes(),
        block,
    )
    .unwrap()
    .unwrap();
    assert_eq!(names(&open.market), said[2]);
    // (A row's name is held to the bound it is packed with: an answer with a longer one is no answer.)
    assert!(list.contains("\"USDOLLR8\""), "{list}");
    let longer = list.replace("\"USDOLLR8\"", "\"USDOLLR89\"");
    assert!(ex_client_plugin::wire::base(longer.as_bytes(), block).is_err());
    // (And a name answered as null is none.)
    assert!(list.contains("\"quoteName\":\"X9\""), "{list}");
    let null = list.replace("\"quoteName\":\"X9\"", "\"quoteName\":null");
    let read = ex_client_plugin::wire::base(null.as_bytes(), block).unwrap();
    assert_eq!(read.markets[&3].quote_name, "");
    // NO NAME, by the service: a small letter. Its words, their kind, and no market is made.
    let refused = |receipt: &api::Receipt| {
        (
            receipt.state.clone(),
            receipt.refused.as_deref().map(|r| r.ends_with("bad name")),
            receipt.kind.clone(),
        )
    };
    let bad_name = (
        state::REFUSED.to_string(),
        Some(true),
        Some(ex_client_plugin::api::refusal::BAD_NAME.to_string()),
    );
    let receipt = host.intent(
        "create_market",
        make_named::<32>(OTHER, BASE, [Some("btc"), None]),
    );
    assert_eq!(refused(&receipt), bad_name, "{receipt:?}");
    // NO NAME, by the plugin: a NINTH character cannot be packed into the action. The same words and kind;
    // nothing is sent, and nobody is asked to pay (more is asked for here than the exchange balance holds).
    let (sent, asked) = (host.applied.len(), host.wallet.payments.len());
    let nine = psio::to_pssz(&(
        OTHER,
        BASE,
        2_000_000_000u64,
        2_000_000_000u64,
        3000u32,
        None::<api::NameText>,
        Some(api::NameText::try_from_string("ABCDEFGHI".to_string()).unwrap()),
    ));
    let receipt = host.intent("create_market", nine);
    assert_eq!(refused(&receipt), bad_name, "{receipt:?}");
    assert_eq!(
        (host.applied.len(), host.wallet.payments.len()),
        (sent, asked)
    );
    assert_eq!(host.chain.model.markets.len(), 3);
}

/// A name the coding of an account does not hold (its number's text is `#`
/// and 13 characters): names.rs.
const HASHED: &str = "tkbznonku";

/// EVENT 0 SAYS A NAME A MARKET WAS NOT GIVEN AS NONE, as the service says
/// it: the service keeps none for no name and for the empty text alike, and
/// its event carries what it keeps. Never an empty text: the two are
/// different bytes (the packing leaves out a last field that is none, so
/// the event of a market without names ends where the event of before the
/// names ended), and the exchange's events are held byte for byte to the
/// service's.
///
/// Carol makes four markets, one a block: with no names, with both, with
/// the base's alone, with the quote's alone. The record of each event 0
/// the chain sends is, BYTE FOR BYTE, what the library packs of the
/// declared record (`wire::MarketCreated`: the service's declaration of
/// event 0, field for field, its two last fields each an optional text
/// bounded to 8 bytes) with each name as it was given and NONE where none
/// was. And the plugin reads it: the list a view watches says each market
/// by that event, "" where it has no name. The same for a person signed in
/// under a name the coding holds and under one it does not (the event is
/// everybody's).
#[test]
fn a_name_a_market_was_not_given_is_none_in_its_event_and_the_list_says_the_market() {
    use ex_client_plugin::wire;
    use ex_model::Event;
    for user in ["alice", HASHED] {
        let mut host = Host::start();
        host.sign_in(user);
        let markets = host.open(MARKET_NAMES);
        let mut said = Vec::new();
        for (id, (pair, fee_ppm, names)) in [
            ((BASE, QUOTE), 3000, ("", "")),
            ((BASE, OTHER), 3000, ("AURUM", "ARGENT")),
            ((QUOTE, OTHER), 3000, ("AURUM", "")),
            ((BASE, QUOTE), 1000, ("", "ARGENT")),
        ]
        .into_iter()
        .enumerate()
        {
            let out = host
                .act(
                    "carol",
                    Action::CreateMarket {
                        base: pair.0,
                        quote: pair.1,
                        base_amount: 10_000_000,
                        quote_amount: 5_000_000,
                        fee_ppm,
                        base_name: names.0.into(),
                        quote_name: names.1.into(),
                    },
                )
                .unwrap();
            let event = out
                .events
                .iter()
                .find(|e| matches!(e, Event::MarketCreated { .. }))
                .expect("the market's event 0");
            let body = ex_mock_backends::ex::body(event, None).expect("an event of everybody's");
            let (_, number, data) = event_wire::unpack_body(&body).expect("an event's body");
            assert_eq!(number, wire::index::MARKET_CREATED);
            let Event::MarketCreated {
                market,
                base,
                quote,
                fee_ppm,
                share_token,
                base_precision,
                side_pool_of,
                quote_precision,
                ..
            } = event.clone()
            else {
                unreachable!()
            };
            let given = |name: &str| {
                (!name.is_empty())
                    .then(|| api::ShortName::try_from_string(name.to_string()).unwrap())
            };
            let declared = wire::MarketCreated {
                market,
                base,
                quote,
                fee_ppm,
                share_token,
                base_precision,
                side_pool_of,
                quote_precision,
                base_name: given(names.0),
                quote_name: given(names.1),
            };
            assert_eq!(
                data,
                psio::to_pssz(&declared),
                "{user}: the record of event 0 of a market made with {names:?}"
            );
            host.block();
            said.push(json!({ "id": id + 1, "baseName": names.0, "quoteName": names.1 }));
            assert_eq!(
                host.latest(&markets)["markets"],
                json!(said),
                "{user}: the list after a market made with {names:?}"
            );
        }
    }
}

/// APPLIED IS NOT DONE. What became of an applied action is said by the
/// action's own answer, as the host hands it to the plugin, through ONE
/// function (`wire::receipt`), and by nothing else: done; no answer handed
/// (the receipt says applied and no more); or an answer that cannot be
/// read (nothing is said of the outcome). The answers are the host's own
/// (`Applied.answers`, read with the host library's `Applied::answer`).
#[test]
fn a_receipt_says_what_became_of_its_action_only_from_the_actions_own_answer() {
    use ex_client_plugin::api::outcome;
    let said = |receipt: &api::Receipt| {
        (
            receipt.state.clone(),
            receipt.outcome.clone(),
            receipt.collected,
        )
    };
    let mut host = Host::with_market();
    // THE HOST HANDS THE ACTION'S OWN ANSWER, and it says done: the receipt says so.
    let placed = host.intent("place_limit", ask(1, 40_000, 230, 100));
    assert_eq!(
        said(&placed),
        (state::APPLIED.into(), Some(outcome::DONE.into()), None),
        "an answer that says done: the receipt is applied, and done"
    );
    // THE PLUGIN IS HANDED NO ANSWER (a node whose reply carries none): applied, no more.
    host.hands = Hands::Nothing;
    let bare = host.intent("place_limit", ask(1, 40_000, 231, 100));
    assert_eq!(
        said(&bare),
        (state::APPLIED.into(), None, None),
        "handed no answer, the receipt says applied and nothing of done"
    );
    // AN ANSWER THAT CANNOT BE READ: nothing is said of the outcome, neither done nor collected.
    host.hands = Hands::Unreadable;
    let unread = host.intent("place_limit", ask(1, 40_000, 232, 100));
    assert_eq!(
        said(&unread),
        (state::APPLIED.into(), Some(outcome::UNREAD.into()), None),
        "bytes that are not what the action answers"
    );
}

/// Alice with 33 orders open in market 1: one more than a `cancelAll`
/// cancels.
fn thirty_three_orders() -> Host {
    let mut host = Host::with_market();
    for _ in 0..33 {
        host.act("alice", limit(1, 0, 1_000, 150, 100)).unwrap();
    }
    host.block();
    host
}

/// AFTER A `cancel_all`, WHETHER ORDERS ARE LEFT OPEN IS THE ACTION'S OWN
/// WORD (`more` of its answer) wherever the host handed the answer. Here
/// the plugin's own read of what is left cannot be had at all (the node
/// answers no read), and `more` is said all the same, both ways.
#[test]
fn after_a_cancel_all_what_is_left_open_is_said_by_the_actions_own_answer_where_one_was_handed() {
    let mut host = thirty_three_orders();
    host.fail_reads = true;
    let first = host.intent("cancel_all", psio::to_pssz(&(1u32,)));
    host.block();
    let second = host.intent("cancel_all", psio::to_pssz(&(1u32,)));
    assert_eq!(
        (first.state.as_str(), first.more, second.more),
        (state::APPLIED, Some(true), Some(false)),
        "{first:?} {second:?}"
    );
}

/// AN ANSWER OF A `cancel_all` THAT CANNOT BE READ says nothing of what is
/// left, and nothing is read in its place: the receipt says the result
/// could not be read, and no `more`.
#[test]
fn a_cancel_all_whose_answer_cannot_be_read_says_nothing_of_what_is_left() {
    let mut host = thirty_three_orders();
    host.hands = Hands::Unreadable;
    host.reads_taken();
    let unread = host.intent("cancel_all", psio::to_pssz(&(1u32,)));
    assert_eq!(
        (
            unread.outcome.as_deref(),
            unread.more,
            host.reads_taken().len()
        ),
        (Some(api::outcome::UNREAD), None, 0),
        "{unread:?}"
    );
}

/// AN ACTION OF ONE SHAPE IS DONE ONCE ITS TRANSACTION IS IN A BLOCK, and
/// its receipt says so with no answer read: a claim, which the service
/// pays as far as its row reaches and never accepts as a collection only.
/// (An action of two shapes handed no answer says applied and no more: the
/// test above.) So a view words it as done, never as "submitted".
#[test]
fn a_claim_in_a_block_is_done_with_no_answer_read() {
    let mut host = two_markets();
    let orders = host.open(ORDERS);
    host.act("carol", limit(2, 1, 300_000, 51, 100)).unwrap();
    host.intent("place_limit", ask(2, 500_000, 51, 100));
    host.block();
    let id = host.latest(&orders)["orders"][0]["id"].as_u64().unwrap();
    host.act("bob", take(2, 0, 300_000, 1_000, 1)).unwrap();
    host.block();
    let receipt = host.intent("claim", psio::to_pssz(&(id,)));
    assert_eq!(
        (receipt.state.as_str(), receipt.outcome.as_deref()),
        (state::APPLIED, Some(api::outcome::DONE)),
        "{receipt:?}"
    );
}

/// WHAT THE PLUGIN DOES ITSELF, with nothing sent to the chain, IS DONE
/// WHEN IT SAYS APPLIED: the leave to read the wallet, asked of the
/// wallet's plugin and given.
#[test]
fn the_leave_to_read_the_wallet_is_done_with_no_answer_read() {
    let mut host = newcomer();
    host.wallet.read = Some(true);
    let receipt = host.intent("request_read", psio::to_pssz(&()));
    assert_eq!(
        (receipt.state.as_str(), receipt.outcome.as_deref()),
        (state::APPLIED, Some(api::outcome::DONE)),
        "{receipt:?}"
    );
}

/// COLLECTED, NOT DONE (settled 25 Dec): at the most one action
/// may collect from covered borrowers, its payment still short, an action
/// is accepted as a collection only. The model's own play of it
/// (`cover-collect-for-payment`) on the played exchange, as far as the sale
/// its vector says is a collection only; dave sends that sale through the
/// plugin. The transaction IS applied; the action's own answer says it was
/// not done, and the receipt made of that answer has A STATE OF ITS OWN
/// with the count. (The same sale sent again and done: the terminal view's
/// own test of this play, cli-view/tests/screen.rs.)
#[test]
fn a_collection_only_is_a_receipt_of_its_own() {
    let collected = |step: &serde_json::Value| step["expect"]["result"]["collected"].is_number();
    let mut host = Host::played("cover-collect-for-payment", collected, "dave");
    let sale = psio::to_pssz(&(
        1u32,
        "SELL".to_string(),
        10_000u64,
        RatioInput {
            quote: 1,
            base: u64::MAX,
        },
        0u64,
    ));
    // Handed the action's own answer (a collection only, for one), the plugin's receipt of it.
    let first = host.intent("take", sale);
    assert_eq!(
        (
            first.state.as_str(),
            first.outcome.as_deref(),
            first.collected,
            first.id.is_some()
        ),
        (state::COLLECTED, None, Some(1), true),
        "a collection only: a state of its own with the count, and nothing said of done"
    );
}

// ------------------------------------------------ a failure of the sending keeps its kind
//
// WHAT THE HOST FAILED A TRANSACTION WITH IS THE RECEIPT'S `refused` AS IT CAME, `kind: text` (the host
// library's kinds). A view has its own words for each kind: the page a few fixed words, with the text behind
// "Details" alone; the terminal the sentence. TWO KINDS ARE SENTENCES WRITTEN FOR A PERSON and are the
// sentence alone, with no kind before it: what the chain refused, in the service's words, and what a plugin
// said in its own (a text that names no kind).

/// The account that pays has no fuel left, as the host says it.
const NO_FUEL: &str = "out-of-fuel: alice has no fuel";

/// Every kind the host library names but the chain's refusal, each on one press; and the two bare words it
/// says where no reply came in time.
#[test]
fn a_transaction_the_host_failed_is_refused_with_the_kind_and_the_text_as_they_came() {
    use psibase_client_plugin::kind;
    let mut host = Host::with_market();
    for kind in kind::ALL.iter().filter(|k| **k != kind::CHAIN) {
        let came = format!("{kind}: request 41 of alice at node-7");
        host.fail_submit = Some(came.clone());
        let receipt = host.intent("place_limit", ask(1, 40_000, 230, 100));
        assert_eq!(receipt, api::Receipt::refused(came), "{kind}");
    }
    host.fail_submit = Some("timed out".into());
    let receipt = host.intent("place_limit", ask(1, 40_000, 230, 100));
    assert_eq!(receipt, api::Receipt::refused("timed out"));
}

/// One such failure on every way a press sends a transaction: an action of two shapes (an order, a take, a
/// cancel, the pool's two), one of one shape (a claim), `cancel_all`, and a transaction the wallet's transfer
/// is in (a deposit, a withdrawal). (A reached stop's press: tests/auto.rs.)
#[test]
fn every_way_a_press_sends_a_transaction_hands_the_hosts_failure_on_with_its_kind() {
    let mut host = two_markets();
    host.fail_submit = Some(NO_FUEL.into());
    let sale = psio::to_pssz(&(
        1u32,
        "SELL".to_string(),
        10_000u64,
        RatioInput {
            quote: 1,
            base: u64::MAX,
        },
        0u64,
    ));
    let into_spot = psio::to_pssz(&(BASE, 12_345u64, "SPOT".to_string(), None::<u32>, false));
    let into_pool = psio::to_pssz(&(1u32, 10_000u64, 2_000u64, 0u64));
    let presses: Vec<(&str, Vec<u8>)> = vec![
        ("place_limit", ask(1, 40_000, 230, 100)),
        ("take", sale),
        ("cancel", psio::to_pssz(&(999u64,))),
        ("enter_pool", into_pool),
        ("exit_pool", psio::to_pssz(&(1u32, 1u64, 0u64, 0u64))),
        ("claim", psio::to_pssz(&(999u64,))),
        ("cancel_all", psio::to_pssz(&(1u32,))),
        ("deposit", into_spot),
        ("withdraw", psio::to_pssz(&(BASE, 345u64))),
    ];
    for (method, body) in presses {
        let receipt = host.intent(method, body);
        assert_eq!(receipt, api::Receipt::refused(NO_FUEL), "{method}");
    }
}

/// THE CHAIN'S REFUSAL IS THE SERVICE'S SENTENCE ALONE, as before, and so is a failure that names no kind (a
/// plugin's own words): no kind is written before either.
#[test]
fn what_the_chain_refused_and_what_names_no_kind_are_the_sentence_alone() {
    let mut host = two_markets();
    let receipt = host.intent("cancel", psio::to_pssz(&(999u64,)));
    assert_eq!(
        (receipt.refused.as_deref(), host.refused.len()),
        (Some("no order"), 1),
        "the chain refused it, in the service's words"
    );
    const NO_KIND: &str = "the wallet is not installed";
    host.fail_submit = Some(NO_KIND.into());
    let receipt = host.intent("cancel", psio::to_pssz(&(999u64,)));
    assert_eq!(receipt, api::Receipt::refused(NO_KIND));
}
