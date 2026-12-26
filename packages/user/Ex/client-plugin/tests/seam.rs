//! THE PERSON'S EXCHANGE BALANCES ARE THE WALLET'S TO SAY: ONE live query
//! on the wallet's plugin (`heldBy` of the tokens of the markets known),
//! and nothing of `ex`: no action reports a balance and no event carries
//! one. Over a stream of actions the balances a view is given are the rows
//! of the ledger, block for block; the wallet is asked once, and again
//! only when the tokens to ask about change, or when its query ended and
//! the person acts or navigates.

mod common;
use common::*;
use ex_client_plugin::seam_held;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const BALANCES: &str = "{ balances { token { id } spot } }";

/// The exchange balance by token, as a view is given it.
fn spots(answer: &Value) -> BTreeMap<u32, u64> {
    answer["balances"]
        .as_array()
        .expect("balances")
        .iter()
        .map(|b| {
            (
                b["token"]["id"].as_u64().unwrap() as u32,
                b["spot"].as_u64().unwrap(),
            )
        })
        .collect()
}

fn row(host: &Host, token: u32) -> u64 {
    host.chain
        .model
        .ledger
        .balance(&Address::spot("alice"), token)
}

#[test]
fn the_exchange_balances_are_the_wallets_rows_block_for_block_from_one_query_on_it() {
    let mut host = Host::with_market();
    let query = host.open(BALANCES);
    let said = |host: &mut Host| {
        let now = spots(&host.latest(&query));
        [BASE, QUOTE].map(|t| now.get(&t).copied())
    };
    let ledger = |host: &Host| [BASE, QUOTE].map(|t| Some(row(host, t)));
    assert_eq!(said(&mut host), ledger(&host));
    let mut seen = vec![ledger(&host)];
    let steps: Vec<Box<dyn Fn(&mut Host)>> = vec![
        Box::new(|h| {
            h.intent(
                "deposit",
                psio::to_pssz(&(BASE, 12_3456u64, "SPOT".to_string(), None::<u32>, false)),
            );
        }),
        Box::new(|h| {
            h.act("alice", limit(1, 1, 40_000, 205, 100)).unwrap();
        }),
        Box::new(|h| {
            h.act("bob", take(1, 0, 400_000, 1_000, 1)).unwrap();
        }),
        Box::new(|h| {
            let order = *h
                .chain
                .model
                .orders
                .iter()
                .find(|(_, o)| o.owner == "alice")
                .unwrap()
                .0;
            h.act("alice", Action::Claim { order }).unwrap();
        }),
        // (On another device of hers: no intent of this plugin's, and no order.)
        Box::new(|h| {
            h.act("alice", take(1, 1, 7_000, 1, 1_000)).unwrap();
        }),
        Box::new(|h| {
            h.intent("withdraw", psio::to_pssz(&(QUOTE, 5_00u64)));
        }),
        // Rows of another kind or tag for the same person and token (an escrow with no type; stage 2's
        // margin): the wallet lists them, and they are not the exchange balance.
        Box::new(|h| {
            h.chain.model.ledger.fund(
                &Address {
                    trustee: "ex".into(),
                    beneficiary: "alice".into(),
                    kind: 0,
                    tag: 0,
                },
                BASE,
                999,
                terms::SPOT,
            );
            h.chain.model.ledger.fund(
                &Address {
                    trustee: "ex".into(),
                    beneficiary: "alice".into(),
                    kind: 17,
                    tag: 1,
                },
                BASE,
                555,
                terms::SPOT,
            );
        }),
        Box::new(|h| {
            h.act(
                "alice",
                Action::EnterPool {
                    market: 1,
                    base: 30_000,
                    quote: 0,
                    at_least: 0,
                },
            )
            .unwrap();
        }),
    ];
    for (n, step) in steps.iter().enumerate() {
        step(&mut host);
        host.block();
        assert_eq!(said(&mut host), ledger(&host), "step {n}");
        seen.push(ledger(&host));
    }
    seen.dedup();
    assert!(seen.len() >= 7, "the stream moves the balances: {seen:?}");
    // ONE query on the wallet over all of it, for the tokens of the market known (its two and its share
    // token); the exchange's own service was asked nothing of a balance.
    assert_eq!(
        host.wallet.opened,
        vec![vec![BASE, QUOTE, host.chain.model.markets[&1].share_token]]
    );
    assert_eq!(host.wallet.lives.len(), 1);
    let asked_ex: Vec<&String> = host
        .reads
        .iter()
        .chain(&host.subscribed)
        .filter(|text| text.contains("spot") || text.contains("opened"))
        .collect();
    assert!(asked_ex.is_empty(), "{asked_ex:?}");
    assert!(host
        .applied
        .iter()
        .flatten()
        .all(|step| !matches!(step, Step::Ex(method, _) if method == "report")));
    // A row that was removed is gone from the wallet's answer: the balance is nothing, not what it was.
    host.chain
        .model
        .ledger
        .rows
        .remove(&(Address::spot("alice"), QUOTE));
    host.block();
    let now = spots(&host.latest(&query));
    assert_eq!(
        (now.get(&QUOTE).copied().unwrap_or(0), now[&BASE]),
        (0, row(&host, BASE))
    );
}

#[test]
fn nothing_is_said_of_a_balance_before_the_wallet_has_read_the_rows() {
    let mut host = Host::with_market();
    let query = host.open(BALANCES);
    // (The wallet's first answer comes before it has read: `heldBy` is null in it.)
    let answers = host.answers(&query);
    assert!(!answers.is_empty());
    for (_, _, answer) in &answers {
        assert_eq!(
            spots(&answer["data"]).get(&BASE),
            Some(&row(&host, BASE)),
            "an answer before the wallet's: {answer}"
        );
    }
}

#[test]
fn a_market_that_is_new_has_the_wallet_asked_about_its_tokens_in_one_query_opened_anew() {
    let mut host = Host::with_market();
    let query = host.open(BALANCES);
    assert_eq!(
        spots(&host.latest(&query)).get(&OTHER),
        None,
        "no market has that token: the wallet was not asked about it"
    );
    host.act(
        "carol",
        Action::CreateMarket {
            base: OTHER,
            quote: QUOTE,
            base_amount: 10_000_000,
            quote_amount: 5_000_000,
            fee_ppm: 0,
            base_name: String::new(),
            quote_name: String::new(),
        },
    )
    .unwrap();
    host.block();
    // The query before it is withdrawn; the new one names the new market's tokens too.
    let share = |market: u32| host.chain.model.markets[&market].share_token;
    assert_eq!(
        host.wallet.opened,
        vec![
            vec![BASE, QUOTE, share(1)],
            vec![BASE, QUOTE, share(1), OTHER, share(2)]
        ]
    );
    assert_eq!(host.wallet.lives.len(), 1);
    assert_eq!(
        spots(&host.latest(&query)).get(&OTHER),
        Some(&row(&host, OTHER))
    );
    // A token of no market, asked for by its number: asked of the wallet along with the others.
    let made = host.chain.model.ledger.next_token();
    host.chain
        .model
        .ledger
        .create(
            made,
            Token {
                precision: 2,
                flags: flags::LISTABLE,
                may_proxy: 0,
                issuer: "issuer".into(),
                supply: 0,
                denies_ex: false,
            },
        )
        .unwrap();
    host.chain
        .model
        .ledger
        .fund(&Address::spot("alice"), made, 4_321, terms::SPOT);
    let one = host.open(&format!(
        "{{ balances(tokens: [{made}]) {{ token {{ id }} spot }} }}"
    ));
    assert_eq!(spots(&host.latest(&one)), BTreeMap::from([(made, 4_321)]));
    assert_eq!((host.wallet.opened.len(), host.wallet.lives.len()), (3, 1));
    assert!(host.wallet.opened[2].contains(&made) && host.wallet.opened[2].contains(&OTHER));
}

#[test]
fn a_balance_the_wallet_could_not_say_fails_in_its_words_and_is_asked_again_by_a_navigation() {
    let mut host = Host::with_market();
    host.wallet.fail_held = Some("the node could not be asked for what ex holds".into());
    let query = host.open(BALANCES);
    let said = host.latest_response(&query);
    assert_eq!(
        said["errors"][0]["message"],
        json!("the node could not be asked for what ex holds"),
        "{said}"
    );
    assert!(
        said["data"]["balances"].is_null(),
        "a balance that was not said is not shown as nothing: {said}"
    );
    // Nothing asks again by itself: not a block, not time.
    let opened = host.wallet.opened.len();
    host.block();
    host.block_after(600);
    host.wait(3_600_000);
    assert_eq!(host.wallet.opened.len(), opened);
    // A navigation (a view opens a query): asked again, once, and said.
    host.wallet.fail_held = None;
    let again = host.open(BALANCES);
    assert_eq!(
        spots(&host.latest(&again)).get(&BASE),
        Some(&row(&host, BASE))
    );
    assert_eq!(
        spots(&host.latest(&query)).get(&BASE),
        Some(&row(&host, BASE))
    );
    assert_eq!(
        (host.wallet.opened.len(), host.wallet.lives.len()),
        (opened + 1, 1)
    );
}

#[test]
fn a_wallet_query_that_ended_leaves_the_balances_not_live_until_the_person_acts_or_navigates() {
    let mut host = Host::with_market();
    let query = host.open(BALANCES);
    let before = spots(&host.latest(&query));
    assert!(host.followed(&query));
    host.end_wallet_lives("the wallet's plugin ended the query");
    // What is held stands, and the answer says it is not followed.
    assert!(!host.followed(&query));
    host.act("alice", take(1, 1, 7_000, 1, 1_000)).unwrap();
    host.block();
    host.block_after(600);
    host.wait(3_600_000);
    assert_eq!(
        host.wallet.opened.len(),
        1,
        "nothing asks the wallet again by itself"
    );
    assert!(host
        .answers(&query)
        .iter()
        .all(|(_, _, answer)| spots(&answer["data"]) == before));
    // The person's own action, applied: the wallet is asked again, once, and the balances are as the rows are.
    let receipt = host.intent(
        "place_limit",
        psio::to_pssz(&(api::OrderInput {
            market: 1,
            mode: "SPOT".into(),
            side: api::live::SELL.into(),
            amount: 40_000,
            limit: api::RatioInput {
                quote: 300,
                base: 100,
            },
            kind: "STANDARD".into(),
            expires: None,
            auto: false,
        },)),
    );
    assert_eq!(receipt.state, api::state::APPLIED, "{receipt:?}");
    host.block();
    assert_eq!(
        spots(&host.latest(&query)).get(&BASE),
        Some(&row(&host, BASE))
    );
    assert!(host.followed(&query));
    assert_eq!((host.wallet.opened.len(), host.wallet.lives.len()), (2, 1));
}

#[test]
fn where_the_node_sends_the_wallet_no_events_the_balances_are_read_again_only_on_the_persons_action(
) {
    let mut host = Host::with_market();
    host.follows = false;
    let query = host.open(BALANCES);
    let before = spots(&host.latest(&query));
    assert!(
        !host.followed(&query),
        "the wallet says it is not sent the node's events"
    );
    // Somebody else's doing (her own, on another device): nothing says so, and nothing is asked.
    host.act("alice", take(1, 1, 7_000, 1, 1_000)).unwrap();
    host.block();
    host.block_after(600);
    host.wait(3_600_000);
    assert_eq!(host.wallet.opened.len(), 1);
    assert!(host
        .answers(&query)
        .iter()
        .all(|(_, _, answer)| spots(&answer["data"]) == before));
    // Her press: the wallet's query is opened anew (which reads), once.
    assert_eq!(
        host.view("refresh", psio::to_pssz(&()))
            .map(|b| psio::from_pssz::<bool>(&b).unwrap()),
        Ok(true)
    );
    let now = spots(&host.latest(&query));
    assert_eq!(now.get(&BASE), Some(&row(&host, BASE)));
    assert_ne!(now, before);
    assert_eq!(host.wallet.lives.len(), 1);
}

#[test]
fn the_wallets_answer_is_read_by_the_query_prepared_against_the_wallets_own_schema() {
    // The request the plugin sends, answered by the played wallet (which holds it to the definitions it
    // was prepared against): the exchange balance is the row of kind 16 with no tag, digit for digit; a
    // margin account's is the row of kind 17, its tag the market; a row of another kind is neither.
    let request = seam_held::request(&[BASE, QUOTE]).unwrap();
    assert_eq!(wallet_live_tokens(&request), vec![BASE, QUOTE]);
    let held = |kind: u8, tag: u64, amount: &str| tokens_client_api::HeldByRow {
        token_id: BASE,
        kind,
        tag,
        amount: amount.into(),
        ..Default::default()
    };
    let rows = BTreeMap::from([(
        BASE,
        vec![
            held(0, 0, "9.9999"),
            held(16, 0, "100000.0077"),
            held(16, 7, "1.0000"),
            held(17, 3, "5.0000"),
            held(18, 3, "6.0000"),
        ],
    )]);
    assert_eq!(
        seam_held::read(&wallet_live_answer(&request, true, Some(Ok(rows)))),
        Ok(Some(seam_held::Rows {
            spot: BTreeMap::from([(BASE, 1_000_000_077)]),
            margin: BTreeMap::from([((3, BASE), 50_000)]),
        }))
    );
    // Not read yet: nothing is said. Nobody signed in, or a wallet that cannot read: its words.
    assert_eq!(
        seam_held::read(&wallet_live_answer(&request, true, None)),
        Ok(None)
    );
    assert_eq!(
        seam_held::read(&wallet_live_answer(&request, false, None)),
        Err("not-signed-in".to_string())
    );
    assert_eq!(
        seam_held::read(&wallet_live_answer(&request, true, Some(Err("no".into())))),
        Err("no".to_string())
    );
    // A wallet whose `heldBy` is defined otherwise, a refusal, bytes that are no answer: said, never a figure.
    assert_eq!(
        seam_held::read(&[2]),
        Err(seam_held::OTHER_WALLET.to_string())
    );
    assert_eq!(seam_held::read(b"\x01refused"), Err("refused".to_string()));
    assert!(seam_held::read(&[9, 9]).is_err());
    assert_eq!(
        [
            seam_held::atoms("100000.0077"),
            seam_held::atoms("0"),
            seam_held::atoms("1.2.3"),
            seam_held::atoms("")
        ],
        [Some(1_000_000_077), Some(0), None, None]
    );
    // More than the wallet's hundred is the field's failure, in its words.
    let many: Vec<u32> = (1..=101).collect();
    assert!(seam_held::read(&wallet_live_answer(
        &seam_held::request(&many).unwrap(),
        true,
        Some(Ok(BTreeMap::new()))
    ))
    .unwrap_err()
    .contains("at most 100 tokens"));
}

#[test]
fn the_mock_wallet_answers_balances_only_with_the_read_grant_and_tokens_to_anybody() {
    let host = Host::with_market();
    let (tokens, ledger) = (&host.chain.tokens, &host.chain.model.ledger);
    assert_eq!(
        tokens.user_balances(ledger, Some("alice"), false, &[BASE]),
        Err("not-granted".to_string())
    );
    assert_eq!(
        tokens.user_balances(ledger, None, true, &[BASE]),
        Err("not-signed-in".to_string())
    );
    assert_eq!(
        tokens
            .user_balances(ledger, Some("alice"), true, &[BASE, 99])
            .unwrap(),
        serde_json::json!([{ "units": 500_000_000u64, "text": "50000.0000" }, null])
    );
    assert_eq!(
        tokens
            .tokens(ledger, &[99, QUOTE])
            .unwrap()
            .iter()
            .map(|t| t.as_ref().map(|t| t.precision))
            .collect::<Vec<_>>(),
        [None, Some(2)]
    );
    assert!(
        tokens.tokens(ledger, &[1; 101]).is_err()
            && tokens
                .held_by(ledger, "ex", Some("alice"), &[1; 101], 0)
                .is_err()
    );
    assert_eq!(
        tokens.held_by(ledger, "ex", None, &[BASE], 0),
        Err("not-signed-in".to_string())
    );
}
