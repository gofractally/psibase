//! What a view does is an intent: one transaction, and nothing in the
//! picture changes before the service's event says so. What has no event
//! (a node that does not follow) is read again only on the person's own
//! action or asking.

mod common;
use common::*;
use ex_client_plugin::api::{state, OrderInput as Order, RatioInput};
use serde_json::json;
use tokens_client_api as wallet;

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

/// THE NAMES A PERSON SIGNS IN BY where the wallet is asked for several payments: one that reads as it is
/// written, and one whose number does not give it back (a hashed account: the text of its number is
/// `#lahl5g6q6hxia`). The wallet takes the accounts of an address by their spelling and refuses that text,
/// so the spelling is what the plugin gives it; two addresses of the wallet's are the same by their
/// accounts' NUMBERS, and so they are compared here.
const PEOPLE: [&str; 2] = ["dave", "tkbznonku"];

/// `person`, with 500 000 000 of BASE and of QUOTE in the wallet and `spot` of each at the exchange (no
/// market lists a token yet); nobody is signed in yet.
fn chain_of(person: &str, spot: [u64; 2]) -> Host {
    let mut host = Host::start();
    for (token, spot) in [BASE, QUOTE].into_iter().zip(spot) {
        let ledger = &mut host.chain.model.ledger;
        ledger
            .issue(&Address::wallet(person), token, 500_000_000, terms::OWN)
            .unwrap();
        if spot > 0 {
            ledger
                .issue(&Address::spot(person), token, spot, terms::SPOT)
                .unwrap();
        }
    }
    host
}

/// The same, with `person` signed in.
fn person_with(person: &str, spot: [u64; 2]) -> Host {
    let mut host = chain_of(person, spot);
    host.sign_in(person);
    host
}

/// A person who holds two tokens in the wallet and nothing at the exchange (no market lists a token yet).
fn newcomer() -> Host {
    person_with("dave", [0, 0])
}

/// What the wallet was asked for payment, each call by its method, in the order asked.
fn asked_to_pay(host: &Host) -> Vec<&str> {
    host.wallet
        .calls
        .iter()
        .map(String::as_str)
        .filter(|call| call.starts_with("request_payment"))
        .collect()
}

/// The person's exchange balance, as the wallet is given it: the exchange holds for the person.
fn at_the_exchange(person: &str) -> wallet::Address {
    wallet::Address {
        trustee: "ex".into(),
        beneficiary: person.into(),
        kind: api::SPOT_KIND,
        tag: 0,
        ..wallet::Address::default()
    }
}

/// The line that pays `amount` (as the token writes it) of `token` out of the person's own balance (no
/// source named) into their exchange balance.
fn line_in(person: &str, token: u32, amount: &str) -> wallet::Payment {
    wallet::Payment {
        token,
        amount: amount.into(),
        from: wallet::Address::default(),
        to: at_the_exchange(person),
        memo: "deposit".into(),
    }
}

/// A market of BASE and QUOTE with 1000.0000 and 20000.00 in it: the intent, as a view's call that may end
/// in the wallet's failure.
fn make_first(host: &mut Host) -> Result<api::Receipt, String> {
    host.view(
        "create_market",
        make_market(BASE, QUOTE, 10_000_000, 2_000_000),
    )
    .map(|receipt| psio::from_pssz::<api::Receipt>(&receipt).unwrap())
}

/// The transaction of that market where both tokens come from the wallet: the two rows opened, the two
/// transfers the wallet added (the base's first), and then the market.
fn first_market_of(person: &str) -> Vec<Step> {
    let [open_base, pay_base] = pay_in(person, BASE, 10_000_000);
    let [open_quote, pay_quote] = pay_in(person, QUOTE, 2_000_000);
    vec![
        open_base,
        open_quote,
        pay_base,
        pay_quote,
        Step::Ex(
            "createMarket".into(),
            make_market(BASE, QUOTE, 10_000_000, 2_000_000),
        ),
    ]
}

const WALLET_TOKENS: &str = "{ walletTokens { token { id name precision listable } wallet spot } }";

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
/// nothing at the exchange: ONE transaction, each token's row opened, both paid in from the wallet (the
/// person's own transfers, added by the wallet on its ONE question for the two), and then the market. Its
/// tokens are the wallet's own list.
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
    assert_eq!(host.applied, vec![first_market_of("dave")]);
    // What the wallet was asked, in its one list: each amount with its own token's places (4 and 2), and
    // back to the page.
    let asked: Vec<(Vec<(u32, &str)>, &str)> = host
        .wallet
        .lists
        .iter()
        .map(|list| {
            let lines = list.payments.iter();
            (
                lines.map(|p| (p.token, p.amount.as_str())).collect(),
                list.back.as_str(),
            )
        })
        .collect();
    assert_eq!(
        asked,
        vec![(vec![(BASE, "1000.0000"), (QUOTE, "20000.00")], "/")]
    );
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

/// The person says no to the wallet's one question for the two payments: that ends it. Nothing is sent, not
/// a row's opening, not a payment, not the market, and the transaction is dropped. Where the wallet may not
/// be read, the list says so and is not empty.
#[test]
fn a_first_market_whose_payments_are_declined_moves_nothing_and_an_unread_wallet_is_not_an_empty_list(
) {
    for person in PEOPLE {
        let mut host = person_with(person, [0, 0]);
        // (The wallet's view is not shown by this host: its call ends with the request, and the person decides
        // it there.)
        host.wallet.approve = false;
        // ONE REQUEST WAITS IN THE WALLET, for the two payments, and the intent's call ends in the wallet's
        // own failure as the wallet said it: its id of that request, and its sentence of both amounts.
        let ended = make_first(&mut host).map(|receipt| (receipt.state, receipt.refused));
        let said: Vec<_> = host
            .wallet
            .waiting()
            .iter()
            .map(|id| Err(format!("needs-user: tokens {id}: Wallet needs your OK: @ex wants to move 1000.0000 issuer.#1 and 20000.00 issuer.#2.")))
            .collect();
        assert_eq!(vec![ended], said, "{person}");
        // Nothing was sent, and the transaction the plugin had opened for it is dropped.
        assert_eq!(
            (
                host.applied.is_empty(),
                host.refused.is_empty(),
                host.open_transactions()
            ),
            (true, true, 0),
            "{person}: {:?}",
            host.applied
        );
        // The person says no, in the wallet; the page asks again and hears it.
        let id = host.wallet.waiting()[0].clone();
        host.wallet.decide(&id, false);
        let receipt = make_first(&mut host).expect("the person's answer");
        assert_eq!(
            (receipt.state.as_str(), receipt.refused.as_deref()),
            (state::REFUSED, Some("declined")),
            "{person}"
        );
        assert_eq!(
            (
                host.applied.is_empty(),
                host.refused.is_empty(),
                host.open_transactions()
            ),
            (true, true, 0),
            "{person}: {:?}",
            host.applied
        );
    }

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

/// ONE QUESTION FOR BOTH TOKENS. A market whose first liquidity comes from the wallet in both tokens asks the
/// wallet ONCE, by its call for a list: the base's payment, then the quote's, each written as its own token
/// writes an amount, out of the person's own balance into their exchange balance. The transaction is the two
/// rows opened, the two transfers (the wallet's, in the order asked), and then the market.
#[test]
fn a_market_that_lacks_both_tokens_asks_the_wallet_once_for_the_two_and_is_one_transaction() {
    for person in PEOPLE {
        let mut host = person_with(person, [0, 0]);
        let receipt = make_first(&mut host).expect("the wallet allows what it is asked");
        assert_eq!(receipt.state, state::APPLIED, "{person}: {receipt:?}");
        // Once, and by the list: never a payment at a time.
        assert_eq!(asked_to_pay(&host), vec!["request_payments"], "{person}");
        let lines = [
            line_in(person, BASE, "1000.0000"),
            line_in(person, QUOTE, "20000.00"),
        ];
        let asked: Vec<(&[wallet::Payment], &str)> = host
            .wallet
            .lists
            .iter()
            .map(|list| (list.payments.as_slice(), list.back.as_str()))
            .collect();
        assert_eq!(asked, vec![(&lines[..], "/")], "{person}");
        assert_eq!(host.applied, vec![first_market_of(person)], "{person}");
    }
}

/// THE SAME LIST WHEN IT IS ASKED AGAIN. The wallet keeps ONE request for a list and finds it again by equal
/// lines in equal order; the list is the press's arguments and what the exchange balance holds, and nothing
/// else. So the same press, asked again while the person has not decided, is the same list byte for byte
/// (the base's line first), and once the person allowed it in the wallet, asking again is the market.
#[test]
fn a_market_asked_again_asks_the_same_list_byte_for_byte_and_the_persons_ok_of_it_makes_the_market()
{
    for person in PEOPLE {
        let mut host = person_with(person, [0, 0]);
        host.wallet.approve = false;
        let first = make_first(&mut host).expect_err("the wallet's failure");
        make_first(&mut host).expect_err("the wallet's failure");
        let lines = psio::to_pssz(&vec![
            line_in(person, BASE, "1000.0000"),
            line_in(person, QUOTE, "20000.00"),
        ]);
        let asked: Vec<Vec<u8>> = host
            .wallet
            .lists
            .iter()
            .map(|list| psio::to_pssz(&list.payments))
            .collect();
        assert_eq!(asked, vec![lines.clone(), lines], "{person}");
        // The person allows the request the FIRST call ended with (the wallet's id, as the failure says it);
        // the page asks once more: the two transfers and the market, in the one transaction.
        let id = first
            .strip_prefix("needs-user: tokens ")
            .and_then(|rest| rest.split_once(": "))
            .unwrap_or_else(|| panic!("the wallet's own failure, as it said it: {first}"))
            .0;
        host.wallet.decide(id, true);
        let state = make_first(&mut host).map(|receipt| receipt.state);
        assert_eq!(
            (state, host.applied.clone()),
            (
                Ok(state::APPLIED.to_string()),
                vec![first_market_of(person)]
            ),
            "{person}"
        );
    }
}

/// ONE PAYMENT IS ASKED ALONE, as it was (`request_payment`: it alone can carry a standing permission), and
/// a market paid wholly from the exchange balance asks nobody.
#[test]
fn a_market_that_lacks_one_token_asks_for_that_payment_alone_and_one_that_lacks_none_asks_nobody() {
    let make = Step::Ex(
        "createMarket".into(),
        make_market(BASE, QUOTE, 10_000_000, 2_000_000),
    );
    for person in PEOPLE {
        // The base is at the exchange, the quote is not: the quote's payment, alone.
        let mut host = person_with(person, [10_000_000, 0]);
        make_first(&mut host).expect("the wallet allows what it is asked");
        assert_eq!(asked_to_pay(&host), vec!["request_payment"], "{person}");
        let [open, pay] = pay_in(person, QUOTE, 2_000_000);
        assert_eq!(
            host.applied,
            vec![vec![open, pay, make.clone()]],
            "{person}"
        );
        // Both are at the exchange: the market alone, and the wallet is asked for no payment.
        let mut host = person_with(person, [10_000_000, 2_000_000]);
        make_first(&mut host).expect("nobody is asked");
        assert_eq!(
            (asked_to_pay(&host), host.applied.clone()),
            (Vec::<&str>::new(), vec![vec![make.clone()]]),
            "{person}"
        );
    }
}

/// THE WALLET'S REFUSAL OF A LIST is the receipt's words, as its refusal of one payment is, and the
/// transaction is dropped. (Here: the wallet takes no more than 8 waiting requests of one app.)
#[test]
fn the_wallets_refusal_of_a_list_is_the_receipts_words_and_nothing_is_left_open() {
    for person in PEOPLE {
        let mut host = person_with(person, [0, 0]);
        host.wallet.approve = false;
        for amount in 1..=8u64 {
            host.view(
                "deposit",
                psio::to_pssz(&(BASE, amount, "SPOT".to_string(), None::<u32>, false)),
            )
            .expect_err("the wallet's failure");
        }
        let ended = make_first(&mut host).map(|receipt| (receipt.state, receipt.refused));
        let words = format!("ex has 8 requests waiting for {person} in the wallet already: no more are taken until those are decided or run out");
        assert_eq!(
            ended,
            Ok((state::REFUSED.to_string(), Some(words))),
            "{person}"
        );
        assert_eq!(host.open_transactions(), 0, "{person}");
    }
}

/// The most bytes of one text of a line that THE WALLET'S DECLARED LINE takes, found through the library:
/// a line packed with `n` bytes of it unpacks, and with one more it does not.
fn the_wallets_most(line: impl Fn(String) -> wallet::Payment) -> usize {
    let takes = |n: &usize| {
        psio::from_pssz::<wallet::Payment>(&psio::to_pssz(&line("7".repeat(*n)))).is_ok()
    };
    (0..=4096).take_while(takes).count() - 1
}

/// A PAYMENT'S MEMO IS HELD TO THE WALLET'S BOUND BY THE EXCHANGE, BEFORE THE WALLET IS ASKED. (The wallet
/// unpacks a list before its code runs: a memo over the bound fails there in the packing's words, which name
/// no line. The exchange's refusal says which token's payment, and that it is the memo.) The bound is BYTES.
#[test]
fn a_payments_memo_over_the_wallets_bound_is_the_exchanges_own_refusal_naming_it() {
    for person in PEOPLE {
        let with = |memo: String| wallet::Payment {
            memo,
            ..line_in(person, BASE, "1000.0000")
        };
        let line = |memo: &str| {
            ex_client_plugin::payment_line(
                BASE,
                10_000_000,
                4,
                wallet::Address::default(),
                at_the_exchange(person),
                memo,
            )
        };
        let most = the_wallets_most(with);
        // At the wallet's bound: the line, as it is asked.
        let at = "m".repeat(most);
        assert_eq!(line(&at), Ok(with(at.clone())), "{person}");
        // One byte more.
        assert_eq!(
            line(&format!("{at}m")),
            Err("the payment of token 1 cannot be asked of the wallet: its memo is 81 bytes, and a payment's is at most 80".to_string()),
            "{person}"
        );
        // Bytes, not letters: 41 letters of two bytes each.
        assert_eq!(
            line(&"\u{e9}".repeat(41)),
            Err("the payment of token 1 cannot be asked of the wallet: its memo is 82 bytes, and a payment's is at most 80".to_string()),
            "{person}"
        );
    }
}

/// A PAYMENT'S AMOUNT, AS TEXT, IS HELD TO THE WALLET'S BOUND BY THE EXCHANGE, BEFORE THE WALLET IS ASKED.
/// The longest amount there is (the most units, at the 8 places that are the most the token service gives a
/// token: `Tokens/core`, `MAX_PRECISION`) has 21 bytes and is far under it. The exchange does not lean on
/// that: the places are what the wallet says, and what it would write over the bound is refused here, in
/// words that say which token's payment and what of it is too long, with nothing opened and nobody asked.
#[test]
fn a_payments_amount_text_over_the_wallets_bound_is_the_exchanges_own_refusal_naming_it() {
    for person in PEOPLE {
        let line = |amount: String| wallet::Payment {
            amount,
            ..line_in(person, BASE, "")
        };
        // (40 bytes.)
        let most = the_wallets_most(line) as u8;
        // The longest amount of a token as the service makes them.
        let longest = ex_client_plugin::payment_line(
            BASE,
            u64::MAX,
            8,
            wallet::Address::default(),
            at_the_exchange(person),
            "deposit",
        );
        assert_eq!(
            longest.map(|line| line.amount),
            Ok("184467440737.09551615".to_string()),
            "{person}"
        );
        // A WALLET THAT SAYS MORE PLACES THAN ANY TOKEN HAS. One unit at 38 places is written with 40 bytes,
        // the bound: it is asked, and paid.
        let mut host = chain_of(person, [0, 0]);
        host.wallet.places_said.insert(BASE, most - 2);
        host.sign_in(person);
        let receipt = host.intent(
            "deposit",
            psio::to_pssz(&(BASE, 1u64, "SPOT".to_string(), None::<u32>, false)),
        );
        let paid: Vec<&str> = host
            .wallet
            .payments
            .iter()
            .map(|p| p.amount.as_str())
            .collect();
        assert_eq!(
            (receipt.state.as_str(), paid),
            (
                state::APPLIED,
                vec!["0.00000000000000000000000000000000000001"]
            ),
            "{person}: {receipt:?}"
        );
        // One place more of the quote: its payment of a market's two would be 41 bytes. The exchange's own
        // refusal; the wallet is not asked and no transaction was opened.
        let mut host = chain_of(person, [0, 0]);
        host.wallet.places_said.insert(QUOTE, most - 1);
        host.sign_in(person);
        let receipt = host.intent("create_market", make_market(BASE, QUOTE, 10_000_000, 1));
        assert_eq!(
            (
                receipt.state.as_str(),
                receipt.refused.as_deref(),
                asked_to_pay(&host),
                host.open_transactions()
            ),
            (
                state::REFUSED,
                Some("the payment of token 2 cannot be asked of the wallet: its amount is 41 bytes as text (39 places), and a payment's is at most 40"),
                Vec::<&str>::new(),
                0
            ),
            "{person}"
        );
    }
}

/// A STANDING PERMISSION IS ASKED BESIDE ONE PAYMENT ALONE. The wallet's list cannot ask for one, and one that
/// was asked for is not dropped unsaid: a transaction of several payments in which one asks is refused in the
/// plugin's own words, which name that payment's token. (No intent makes such a transaction today: a deposit
/// is one payment, and a market's payments ask for none. So the rule is held on the function the plugin
/// takes its one answer from before it asks the wallet anything or opens a transaction; that the answer is
/// the one used is the deposit's test above, whose third deposit asks.)
#[test]
fn a_standing_permission_asked_among_several_payments_is_refused_naming_its_token() {
    use ex_client_plugin::standing_asked;
    // One payment: asked beside it where the payment says so, and not otherwise.
    assert_eq!(
        (
            standing_asked(&[(BASE, true)]),
            standing_asked(&[(BASE, false)])
        ),
        (Ok(true), Ok(false))
    );
    // Several, of which none asks: none is asked.
    assert_eq!(standing_asked(&[(BASE, false), (QUOTE, false)]), Ok(false));
    // Several, of which one asks: refused whole, naming the token of the payment that asks.
    assert_eq!(
        standing_asked(&[(BASE, false), (QUOTE, true)]),
        Err("the payment of token 2 cannot ask for a standing permission: it is one of 2 payments asked of the wallet together, and a standing permission is asked beside one payment alone".to_string())
    );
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
/// market: one read, made because of the person's own applied action, of
/// one row.
#[test]
fn a_cancel_all_says_whether_orders_of_the_persons_are_still_open_in_that_market() {
    let mut host = two_markets();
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

/// The orders ARE cancelled whatever becomes of the read after: a read that
/// fails leaves the receipt applied, with nothing said of "more".
#[test]
fn a_cancel_all_whose_read_after_it_fails_is_still_applied_and_says_nothing_of_more() {
    let mut host = Host::with_market();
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
        "tick",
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
    let mut newest = |host: &mut Host, watch: u64| -> serde_json::Value {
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
