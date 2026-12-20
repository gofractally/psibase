//! The plugin's intents with a played host: what each packs and sends, the
//! person's own transfer asked of the wallet into the same transaction,
//! what shows before the chain has said it and after, and who may call.

mod common;

use common::*;
use psi_client_plugin::api;
use psi_core::ui::PsiUi;
use serde_json::json;
use tokens_client_api::Address;

fn held_at_psi(user: &str) -> Address {
    Address {
        trustee: "psi".into(),
        beneficiary: user.into(),
        kind: 16,
        tag: 0,
        name: String::new(),
    }
}

fn steps(host: &Host, at: usize) -> Vec<(&'static str, String)> {
    host.submitted[at]
        .iter()
        .map(|step| (step.service, step.method.clone()))
        .collect()
}

const POOL: &str =
    "{ pools(from: 0, to: 0) { term paid bonds } me { bids { closing term paid bonds } } }";

/// A pool of 300 psi, 100 of them alice's, and psi's view with it open.
fn with_a_pool() -> (Host, Prepared, u64) {
    let mut host = Host::start();
    host.node.pools.insert((0, 12), (300 * UNIT, FOR_SALE));
    host.node
        .bids
        .entry("alice".into())
        .or_default()
        .insert((0, 12), 100 * UNIT);
    let query = Prepared::new(POOL);
    let page = host.open(&query);
    host.shown(page);
    (host, query, page)
}

fn pool(paid: u64, mine: u64) -> serde_json::Value {
    json!({
        "pools": [{ "term": 12, "paid": paid, "bonds": FOR_SALE }],
        "me": { "bids": [{ "closing": 0, "term": 12, "paid": mine, "bonds": (FOR_SALE as u128 * mine as u128 / paid as u128) as u64 }] },
    })
}

#[test]
fn a_bid_is_the_persons_transfer_and_the_bid_in_one_transaction() {
    let (mut host, query, page) = with_a_pool();
    let reads = host.reads.len();
    host.hold_transactions = true;
    let sent = host.intent("bid", &(12u8, 100 * UNIT));

    // The wallet's plugin was asked for the person's own transfer into what they hold at psi: the amount as
    // the token writes it, from their own balance, no standing permission asked.
    assert_eq!(host.wallet.payments.len(), 1);
    let asked = &host.wallet.payments[0];
    assert_eq!(
        (
            asked.token,
            asked.amount.as_str(),
            &asked.from,
            &asked.to,
            &asked.standing
        ),
        (
            PSI,
            "100.0000",
            &Address::default(),
            &held_at_psi("alice"),
            &None
        )
    );
    // ONE transaction: the wallet's transfer, then psi's `bid(term, amount)`.
    assert_eq!(host.submitted.len(), 1);
    assert_eq!(
        steps(&host, 0),
        vec![
            ("tokens", "transfer".to_string()),
            ("psi", "bid".to_string())
        ]
    );
    assert_eq!(host.submitted[0][1], psi_step("bid", &(12u8, 100 * UNIT)));

    // It shows at once, as not yet confirmed: the pool's total and her own payment, and her bonds by them.
    let item = host.shown(page);
    assert!(item.pending);
    assert_eq!(query.data(&item), pool(400 * UNIT, 200 * UNIT));
    assert!(host.reply(sent).is_none());

    // The chain applied it: the same, confirmed.
    let block = host.applied();
    assert_eq!(host.reply(sent), Some(Ok(psio::to_pssz(&"cd".repeat(32)))));
    let item = host.shown(page);
    assert!(!item.pending);
    assert_eq!(
        (query.data(&item), item.block),
        (pool(400 * UNIT, 200 * UNIT), block)
    );

    // The block's events say the same values whole: nothing changes, and nothing is counted twice.
    host.block(
        block,
        vec![
            PsiUi::Pool {
                closing: 0,
                term: 12,
                paid: 400 * UNIT,
                bonds: FOR_SALE,
            },
            PsiUi::Bid {
                account: account("alice"),
                closing: 0,
                term: 12,
                paid: 200 * UNIT,
            },
        ],
    );
    assert!(host.items(page).is_empty());
    // Nothing was read to learn of it.
    assert_eq!(host.reads.len(), reads);
}

// THE FAULT THIS CATCHES: a person's own first payment into a pool that what nobody bought rolled into,
// shown before the chain has said it (and after, from the answer alone) as if the pool sold one
// closing's bonds: their bonds would read a third of what the chain gives them.
#[test]
fn a_first_payment_into_a_pool_that_rolled_over_shows_all_the_pool_sells() {
    let mut host = Host::start();
    // The pool of 6 moons has not sold since closing 0, and the clock is a second past closing 1: closing
    // 2 is open, and its pool of 6 moons sells three closings' bonds.
    host.node.carry = [(6, 0)].into();
    host.clock(ANCHOR + PERIOD + 1);
    let query = Prepared::new(
        "{ pools(from: 2, to: 2) { term paid bonds carried } me { bids { closing term paid bonds } } }",
    );
    let page = host.open(&query);
    assert_eq!(query.data(&host.shown(page))["pools"], json!([]));
    host.hold_transactions = true;
    let sent = host.intent("bid", &(6u8, 30 * UNIT));
    let shows = json!({
        "pools": [{ "term": 6, "paid": 30 * UNIT, "bonds": 3 * FOR_SALE, "carried": 2 * FOR_SALE }],
        "me": { "bids": [{ "closing": 2, "term": 6, "paid": 30 * UNIT, "bonds": 3 * FOR_SALE }] },
    });
    let item = host.shown(page);
    assert!(item.pending);
    assert_eq!(query.data(&item), shows);
    // The chain applied it: the same, confirmed, before any event came.
    host.applied();
    assert!(host.reply(sent).is_some());
    let item = host.shown(page);
    assert!(!item.pending);
    assert_eq!(query.data(&item), shows);
}

#[test]
fn what_a_payment_would_buy_counts_what_the_person_sent_and_the_chain_has_not_said() {
    let (mut host, _, _) = with_a_pool();
    let quote = Prepared::new("query($amount: UInt64!) { quote(at: 9500, term: 12, amount: $amount) { room price bonds } }");
    let asked = host.open_with(&quote, r#"{"amount": 1000000}"#);
    // 300 psi in the pool: 100 more is 0.4 psi a bond, and a quarter of its bonds.
    let item = host.shown(asked);
    assert!(!item.pending);
    assert_eq!(
        quote.data(&item)["quote"],
        json!({ "room": 700 * UNIT, "price": 4 * UNIT / 10, "bonds": 250 * UNIT })
    );

    // She pays 100 in. Before the chain has said so the same question is answered with it in the pool:
    // 100 more is then 0.5 psi a bond and a fifth of the bonds, and the answer says it is not confirmed.
    host.hold_transactions = true;
    host.intent("bid", &(12u8, 100 * UNIT));
    let item = host.shown(asked);
    assert!(item.pending);
    assert_eq!(
        quote.data(&item)["quote"],
        json!({ "room": 600 * UNIT, "price": UNIT / 2, "bonds": 200 * UNIT })
    );

    // The chain refused it: the answer goes back.
    host.refused("no room");
    let item = host.shown(asked);
    assert!(!item.pending);
    assert_eq!(
        quote.data(&item)["quote"],
        json!({ "room": 700 * UNIT, "price": 4 * UNIT / 10, "bonds": 250 * UNIT })
    );
}

#[test]
fn the_chains_word_may_come_before_the_transactions_answer() {
    let (mut host, query, page) = with_a_pool();
    host.hold_transactions = true;
    let sent = host.intent("bid", &(12u8, 100 * UNIT));
    assert_eq!(query.data(&host.shown(page)), pool(400 * UNIT, 200 * UNIT));

    // The block's events reach the plugin first: they have her payment, which is no longer laid over them.
    let block = host.next_block(vec![
        PsiUi::Pool {
            closing: 0,
            term: 12,
            paid: 400 * UNIT,
            bonds: FOR_SALE,
        },
        PsiUi::Bid {
            account: account("alice"),
            closing: 0,
            term: 12,
            paid: 200 * UNIT,
        },
    ]);
    let item = host.shown(page);
    assert_eq!(query.data(&item), pool(400 * UNIT, 200 * UNIT));
    // (The answer is still awaited.)
    assert!(item.pending);
    host.applied_in(block);
    assert!(host.reply(sent).unwrap().is_ok());
    let item = host.shown(page);
    assert!(!item.pending);
    assert_eq!(query.data(&item), pool(400 * UNIT, 200 * UNIT));
}

#[test]
fn a_payment_the_chain_refuses_shows_what_was_there_before() {
    let (mut host, query, page) = with_a_pool();
    host.hold_transactions = true;
    let sent = host.intent("bid", &(12u8, 800 * UNIT));
    assert!(host.shown(page).pending);
    host.refused("the pool has no room for that");
    assert_eq!(
        host.reply(sent),
        Some(Err("chain: the pool has no room for that".to_string()))
    );
    let item = host.shown(page);
    assert!(!item.pending);
    assert_eq!(query.data(&item), pool(300 * UNIT, 100 * UNIT));
}

#[test]
fn a_transfer_the_person_declines_sends_nothing() {
    let (mut host, _query, page) = with_a_pool();
    host.wallet.decision = Decision::Decline;
    assert_eq!(
        host.does("bid", &(12u8, 100 * UNIT)),
        Err("declined: declined".to_string())
    );
    // The transaction that was opened for it is dropped, nothing was submitted, and nothing showed.
    assert_eq!(
        (host.submitted.len(), host.dropped, host.open_transactions()),
        (0, 1, 0)
    );
    assert!(host.items(page).is_empty());

    // Where the wallet needs the person first, the call fails AS THE WALLET SAID IT, naming its request.
    host.wallet.decision = Decision::NeedsUser;
    assert_eq!(
        host.does("bid", &(12u8, 100 * UNIT)),
        Err("needs-user: tokens tokens-17: approve this in your wallet".to_string())
    );
    assert_eq!(
        (host.submitted.len(), host.dropped, host.open_transactions()),
        (0, 2, 0)
    );

    // The wallet's own refusal is passed on in its words.
    host.wallet.decision = Decision::Refuse("the token is frozen".into());
    assert_eq!(
        host.does("bid", &(12u8, 100 * UNIT)),
        Err("the token is frozen".to_string())
    );
    assert_eq!(
        (host.submitted.len(), host.dropped, host.open_transactions()),
        (0, 3, 0)
    );
    assert!(host.items(page).is_empty());
}

#[test]
fn btc_is_paid_into_the_days_pool_the_same_way() {
    let mut host = Host::start();
    let query = Prepared::new(
        "{ days(from: 95, to: 95) { day btc psi endsAt } me { btcBids { day paid psi } } }",
    );
    let page = host.open(&query);
    assert_eq!(
        query.data(&host.shown(page)),
        json!({ "days": [], "me": { "btcBids": [] } })
    );
    host.hold_transactions = true;
    let sent = host.intent("bid_btc", &(1_000u64,));
    let asked = &host.wallet.payments[0];
    // (Btc has eight places: the wallet said how it writes 1,000 of its smallest unit.)
    assert_eq!(
        (asked.token, asked.amount.as_str(), &asked.from, &asked.to),
        (
            BTC,
            "0.00001000",
            &Address::default(),
            &held_at_psi("alice")
        )
    );
    assert_eq!(
        steps(&host, 0),
        vec![
            ("tokens", "transfer".to_string()),
            ("psi", "bidBtc".to_string())
        ]
    );
    assert_eq!(host.submitted[0][1], psi_step("bidBtc", &(1_000u64,)));
    // Shown at once for the day the device's clock says (the played clock: second 9,500, day 95).
    let item = host.shown(page);
    let today = json!({ "days": [{ "day": 95, "btc": 1_000, "psi": BTC_RATE, "endsAt": 96 * DAY }], "me": { "btcBids": [{ "day": 95, "paid": 1_000, "psi": BTC_RATE }] } });
    assert!(item.pending);
    assert_eq!(query.data(&item), today);
    host.applied();
    assert!(host.reply(sent).unwrap().is_ok());
    let item = host.shown(page);
    assert!(!item.pending);
    assert_eq!(query.data(&item), today);

    // No btc token is set: said before anything is asked of anybody.
    let mut host = Host::start();
    host.node.btc = 0;
    assert_eq!(
        host.does("bid_btc", &(1_000u64,)),
        Err(api::NO_BTC.to_string())
    );
    // Psi was never started.
    let mut none = Host::start();
    none.node.started = false;
    assert_eq!(
        none.does("bid", &(12u8, UNIT)),
        Err(api::NOT_STARTED.to_string())
    );
    for host in [&host, &none] {
        assert!(host.wallet.payments.is_empty() && host.submitted.is_empty());
    }
}

#[test]
fn what_is_taken_leaves_at_once_and_comes_back_if_the_chain_refuses() {
    let (mut host, query, page) = with_a_pool();
    host.node.days.insert(90, (4_000, BTC_RATE));
    host.node
        .btc_bids
        .entry("alice".into())
        .or_default()
        .insert(90, 1_000);
    host.hold_transactions = true;
    // (Alice's wallet lets psi in: what psi pays her lands, and her wallet is asked nothing.
    // A wallet that asks first: the test after this one.)
    host.node.lands = true;

    // Taken as tokens: the service's `claim(closing, term)`, and the row is gone at once.
    let sent = host.intent("claim", &(0u32, 12u8));
    assert_eq!(host.submitted[0], vec![psi_step("claim", &(0u32, 12u8))]);
    let item = host.shown(page);
    assert!(item.pending);
    assert_eq!(query.data(&item)["me"]["bids"], json!([]));
    // The chain says the pool is still open: the row shows again.
    host.refused("that pool is still open");
    assert_eq!(
        host.reply(sent),
        Some(Err("chain: that pool is still open".to_string()))
    );
    assert_eq!(query.data(&host.shown(page)), pool(300 * UNIT, 100 * UNIT));

    // Redeemed: the service's `redeem(closing, term)`; applied, the row stays gone.
    let sent = host.intent("redeem", &(0u32, 12u8));
    assert_eq!(host.submitted[1], vec![psi_step("redeem", &(0u32, 12u8))]);
    host.applied();
    assert!(host.reply(sent).unwrap().is_ok());
    let item = host.shown(page);
    assert!(!item.pending);
    assert_eq!(query.data(&item)["me"]["bids"], json!([]));

    // The others, each one action of the service with its arguments packed as the service takes them.
    host.hold_transactions = false;
    assert_eq!(
        host.does("redeem_bonds", &(12u32, 5 * UNIT)),
        Ok("cd".repeat(32))
    );
    assert_eq!(
        host.submitted.last().unwrap(),
        &vec![psi_step("redeemBonds", &(12u32, 5 * UNIT))]
    );
    assert_eq!(host.does("claim_day", &(90u32,)), Ok("cd".repeat(32)));
    assert_eq!(
        host.submitted.last().unwrap(),
        &vec![psi_step("claimDay", &(90u32,))]
    );
    assert_eq!(host.does("pay_line", &(2u8,)), Ok("cd".repeat(32)));
    assert_eq!(
        host.submitted.last().unwrap(),
        &vec![psi_step("payLine", &(2u8,))]
    );
    // None of them is the wallet's to do.
    assert!(host.wallet.payments.is_empty());
}

// WHAT PSI PAYS THE PERSON GOES HOME IN THE SAME TRANSACTION, THE WALLET
// ASKING FIRST (the owner, 2026-12-20: "psi -> wallet plugin ->
// acceptFromPsi? Yes | No; psi -> user:user or psi -> psi:user. All one
// transaction, but confirmation before withdraw").
//
// THE FAULTS THIS CATCHES: the wallet not asked, or asked for another
// amount, source or destination than what the service's action pays; the
// person's transfer put before the action that pays (nothing is there to
// move yet); a "no" that sends nothing (the redemption is the person's
// whatever they answer); a "no" or a wait that leaves a transaction open or
// submits half; a wallet that lets psi in asked all the same.
#[test]
fn what_psi_pays_goes_home_in_the_same_transaction_where_the_person_says_yes() {
    // A pool of 300 psi, 100 of them alice's; a day of 4,000 of btc, 1,000 of them hers; and
    // psi's view open, so that her own payments are held.
    let mut host = Host::start();
    host.node.pools.insert((0, 12), (300 * UNIT, FOR_SALE));
    host.node
        .bids
        .entry("alice".into())
        .or_default()
        .insert((0, 12), 100 * UNIT);
    host.node.days.insert(90, (4_000, BTC_RATE));
    host.node
        .btc_bids
        .entry("alice".into())
        .or_default()
        .insert(90, 1_000);
    let page = host.open(&Prepared::new(POOL));
    host.shown(page);
    // Alice's wallet asks first (how a wallet starts): psi's query says her payment would not land.
    assert!(!host.node.lands);

    // YES. A third of the pool's bonds are hers, one psi a bond: the service's action, and after
    // it the wallet's transfer of exactly that out of what psi holds for her into her balance.
    let hers = (FOR_SALE as u128 * 100 / 300) as u64;
    assert_eq!(host.does("redeem", &(0u32, 12u8)), Ok("cd".repeat(32)));
    assert_eq!(
        steps(&host, 0),
        vec![
            ("psi", "redeem".to_string()),
            ("tokens", "transfer".to_string())
        ]
    );
    assert_eq!(host.submitted[0][0], psi_step("redeem", &(0u32, 12u8)));
    let asked = &host.wallet.payments[0];
    assert_eq!(
        (
            asked.token,
            asked.amount.as_str(),
            &asked.from,
            &asked.to,
            &asked.standing
        ),
        (
            PSI,
            written(hers, 4).as_str(),
            &held_at_psi("alice"),
            &Address::own("alice"),
            &None
        )
    );

    // NO. The service's action alone, in a transaction all the same: what it pays stays held at psi.
    host.wallet.decision = Decision::Decline;
    assert_eq!(
        host.does("redeem_bonds", &(12u32, 5 * UNIT)),
        Ok("cd".repeat(32))
    );
    assert_eq!(steps(&host, 1), vec![("psi", "redeemBonds".to_string())]);
    assert_eq!(
        (
            host.wallet.payments.len(),
            host.wallet.payments[1].amount.as_str()
        ),
        (2, "5.0000")
    );

    // THE WALLET NEEDS THE PERSON FIRST: the call fails as the wallet said it, naming its
    // request; nothing was sent and no transaction is left open.
    host.wallet.decision = Decision::NeedsUser;
    assert_eq!(
        host.does("claim_day", &(90u32,)),
        Err("needs-user: tokens tokens-17: approve this in your wallet".to_string())
    );
    assert_eq!(
        (host.submitted.len(), host.dropped, host.open_transactions()),
        (2, 1, 0)
    );
    // Asked again once they said yes: the day's psi, a quarter of what the day sold.
    host.wallet.decision = Decision::Approve;
    assert_eq!(host.does("claim_day", &(90u32,)), Ok("cd".repeat(32)));
    assert_eq!(
        steps(&host, 2),
        vec![
            ("psi", "claimDay".to_string()),
            ("tokens", "transfer".to_string())
        ]
    );
    assert_eq!(
        host.wallet.payments.last().unwrap().amount,
        written(BTC_RATE / 4, 4)
    );

    // A WALLET THAT LETS PSI IN is asked nothing: the service pays her balance itself.
    host.node.lands = true;
    let asked = host.wallet.payments.len();
    assert_eq!(
        host.does("redeem_bonds", &(12u32, 5 * UNIT)),
        Ok("cd".repeat(32))
    );
    assert_eq!(steps(&host, 3), vec![("psi", "redeemBonds".to_string())]);
    assert_eq!(host.wallet.payments.len(), asked);

    // A payment that is not among hers as held (the service will say so): its action alone.
    host.node.lands = false;
    assert_eq!(host.does("redeem", &(7u32, 12u8)), Ok("cd".repeat(32)));
    assert_eq!(steps(&host, 4), vec![("psi", "redeem".to_string())]);
    assert_eq!(host.wallet.payments.len(), asked);
}

#[test]
fn what_is_held_at_psi_is_taken_out_by_the_persons_own_transfer() {
    let mut host = Host::start();
    assert_eq!(
        host.does("take_out", &(PSI, 25 * UNIT)),
        Ok("cd".repeat(32))
    );
    let asked = &host.wallet.payments[0];
    assert_eq!(
        (
            asked.token,
            asked.amount.as_str(),
            &asked.from,
            &asked.to,
            &asked.standing
        ),
        (
            PSI,
            "25.0000",
            &held_at_psi("alice"),
            &Address::own("alice"),
            &None
        )
    );
    // The wallet's transfer is the whole transaction: psi adds no action of its own.
    assert_eq!(steps(&host, 0), vec![("tokens", "transfer".to_string())]);
}

// THE FAULTS THIS CATCHES: psi's plugin building the acceptance itself (the
// action is the wallet's to add); an acceptance submitted where the wallet
// added nothing, or not submitted where it did; "accepted" said before the
// wallet said so, after a decline, or to the next person who signs in.
#[test]
fn psi_is_accepted_by_the_persons_own_action_which_the_wallet_adds() {
    const MINE: &str = "{ me { account accepted } }";
    let mut host = Host::start();
    let query = Prepared::new(MINE);
    let page = host.open(&query);
    assert_eq!(
        query.data(&host.shown(page)),
        json!({ "me": { "account": "alice", "accepted": false } })
    );

    // Declined in the wallet, or the wallet needs the person first: nothing is sent and nothing is said.
    host.wallet.decision = Decision::Decline;
    assert_eq!(
        host.does("accept", &()),
        Err("declined: declined".to_string())
    );
    host.wallet.decision = Decision::NeedsUser;
    assert_eq!(
        host.does("accept", &()),
        Err("needs-user: tokens tokens-18: hold psi in your balance?".to_string())
    );
    host.wallet.decision = Decision::Refuse("you rejected psi".into());
    assert_eq!(
        host.does("accept", &()),
        Err("you rejected psi".to_string())
    );
    assert_eq!(
        (host.submitted.len(), host.dropped, host.open_transactions()),
        (0, 3, 0)
    );
    assert!(host.items(page).is_empty());

    // Approved: the wallet's own action is the whole transaction, of psi's token.
    host.wallet.decision = Decision::Approve;
    assert_eq!(host.does("accept", &()), Ok("cd".repeat(32)));
    assert_eq!(steps(&host, 0), vec![("tokens", "accept".to_string())]);
    assert_eq!(host.submitted[0][0].data, psio::to_pssz(&(PSI,)));
    assert_eq!(
        host.wallet
            .acceptances
            .iter()
            .map(|a| (a.token, a.back.as_str()))
            .collect::<Vec<_>>(),
        vec![(PSI, "/"); 4]
    );
    assert_eq!(
        host.items(page).last().map(|item| query.data(item)),
        Some(json!({ "me": { "account": "alice", "accepted": true } }))
    );

    // Somebody who accepted psi before: the wallet says so, nothing is sent, and it is said.
    let mut host = Host::start();
    host.wallet.accepted_before = true;
    let page = host.open(&query);
    host.shown(page);
    assert_eq!(host.does("accept", &()), Ok(String::new()));
    assert_eq!(
        (host.submitted.len(), host.dropped, host.open_transactions()),
        (0, 1, 0)
    );
    assert_eq!(
        host.items(page).last().map(|item| query.data(item)),
        Some(json!({ "me": { "account": "alice", "accepted": true } }))
    );
    // It is that person's alone: the next one who signs in is not known to have.
    host.sign_in("bob");
    let page = host.open(&query);
    assert_eq!(
        query.data(&host.shown(page)),
        json!({ "me": { "account": "bob", "accepted": false } })
    );

    // And where the chain's answer to alice's acceptance comes after bob signed in, it is not said of bob.
    let mut host = Host::start();
    host.hold_transactions = true;
    host.intent("accept", &());
    assert_eq!(steps(&host, 0), vec![("tokens", "accept".to_string())]);
    host.sign_in("bob");
    let page = host.open(&query);
    host.shown(page);
    host.applied();
    let said = host.items(page);
    assert!(
        said.iter()
            .all(|item| query.data(item)["me"]["accepted"] == json!(false)),
        "{:?}",
        said.iter().map(|item| query.data(item)).collect::<Vec<_>>()
    );
}

#[test]
fn an_intent_is_for_psis_own_view_signed_in_and_says_no_before_anything_is_sent() {
    let mut host = Host::start();
    let bid = || psio::to_pssz(&(12u8, UNIT));
    for (origin, from) in [
        ("other", "other/view"),
        ("other", "other"),
        ("psi", "other"),
        ("other", VIEW),
    ] {
        for (method, body) in [
            ("bid", bid()),
            ("claim", psio::to_pssz(&(0u32, 12u8))),
            ("bid_btc", psio::to_pssz(&(1u64,))),
            ("take_out", psio::to_pssz(&(PSI, 1u64))),
            ("pay_line", psio::to_pssz(&(0u8,))),
            ("accept", psio::to_pssz(&())),
        ] {
            assert_eq!(
                host.call_on(origin, from, method, body),
                Err(api::NOT_YOURS.to_string()),
                "{origin} {from} {method}"
            );
        }
    }
    assert_eq!(
        host.does("bid", &(2u8, UNIT)),
        Err(api::NO_TERM.to_string())
    );
    assert_eq!(
        host.does("bid", &(12u8, 0u64)),
        Err(api::NO_AMOUNT.to_string())
    );
    assert_eq!(
        host.does("bid_btc", &(0u64,)),
        Err(api::NO_AMOUNT.to_string())
    );
    assert_eq!(
        host.does("redeem_bonds", &(1u32, 0u64)),
        Err(api::NO_AMOUNT.to_string())
    );
    assert_eq!(
        host.does("take_out", &(PSI, 0u64)),
        Err(api::NO_AMOUNT.to_string())
    );
    assert!(host.wallet.payments.is_empty() && host.submitted.is_empty() && host.reads.is_empty());

    let mut nobody = Host::start_as("");
    for (method, body) in [
        ("bid", bid()),
        ("claim", psio::to_pssz(&(0u32, 12u8))),
        ("pay_line", psio::to_pssz(&(0u8,))),
        ("accept", psio::to_pssz(&())),
    ] {
        assert_eq!(
            nobody.view(method, body),
            Err("not-signed-in: sign in first".to_string()),
            "{method}"
        );
    }
    assert!(nobody.wallet.payments.is_empty() && nobody.submitted.is_empty());
}

#[test]
fn while_the_node_sends_no_events_the_persons_own_change_is_read_once_it_is_applied() {
    let mut host = Host::start();
    host.hold_subscriptions = true;
    host.node.pools.insert((0, 12), (300 * UNIT, FOR_SALE));
    host.node
        .bids
        .entry("alice".into())
        .or_default()
        .insert((0, 12), 100 * UNIT);
    let query = Prepared::new(POOL);
    let page = host.open(&query);
    host.answer_subscription();
    host.end_subscription("no-place");
    assert!(!host.shown(page).followed);
    let reads = host.reads.len();

    // The node applies it (and somebody else paid 50 in the same block, which no event will say here).
    host.hold_transactions = true;
    let sent = host.intent("bid", &(12u8, 100 * UNIT));
    host.node.pools.insert((0, 12), (450 * UNIT, FOR_SALE));
    host.node
        .bids
        .entry("alice".into())
        .or_default()
        .insert((0, 12), 200 * UNIT);
    host.applied();
    assert!(host.reply(sent).unwrap().is_ok());
    // What the open queries select was read, once: the pool is as the node has it.
    let item = host.shown(page);
    assert!(!item.pending && !item.followed);
    assert_eq!(query.data(&item), pool(450 * UNIT, 200 * UNIT));
    assert_eq!(host.reads.len(), reads + 2, "{:?}", &host.reads[reads..]);
    assert_eq!(host.pauses, 0);
}
