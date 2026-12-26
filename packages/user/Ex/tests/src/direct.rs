//! Direct tests: what a vector cannot express.

use super::bench::*;
use crate::rules::{level_row, paid_row, pool_row, spot};
use crate::OrderInput;
use psibase::services::tokens::Address;
use psibase::*;

/// A market of two precision-4 tokens made by alice, with bob funded.
pub fn world(chain: Chain) -> (Bench, AccountNumber, AccountNumber, u32, u32) {
    let mut b = Bench::new(chain);
    let (alice, bob) = (b.account("alice"), b.account("bob"));
    let (base, quote) = (b.token(4, true), b.token(4, true));
    b.fund(alice, base, 2_000_000_000);
    b.fund(alice, quote, 200_000_000_000);
    b.fund(bob, base, 1_000_000_000);
    b.fund(bob, quote, 100_000_000_000);
    (b, alice, bob, base, quote)
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_pinned_pool_leg_moves_the_tokens_it_says(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    b.sound();
    let (had_base, had_quote) = (b.spot(bob, base), b.spot(bob, quote));
    let t = b.take(bob, market, 0, 0, 1_000_000, ratio(801, 8), 0);
    assert_eq!(
        (t.u64("base"), t.u64("quote"), t.u64("fee"), t.u64("levels")),
        (624_414, 62_480_414, 62_543, 0)
    );
    assert_eq!(
        t.sent.len(),
        2,
        "one transfer each way for the pool: {:#?}",
        t.sent
    );
    assert_eq!(b.spot(bob, base), had_base + 624_414);
    assert_eq!(b.spot(bob, quote), had_quote - 62_542_957);
    let p = b.pool(market);
    assert_eq!(
        (p.x, p.y, p.fx, p.fy, p.k),
        (
            999_375_586,
            100_062_480_414,
            0,
            62_543,
            100_000_000_000_000_000_000
        )
    );
    b.sound();
    Ok(())
}

/// A resting ask of bob's above the pool's price, and a bid below it.
fn with_orders(b: &mut Bench, bob: AccountNumber, market: u32) -> (u64, u64) {
    let ask = b.post(bob, market, 1, 300_000, ratio(801, 8)).u64("order");
    let bid = b.post(bob, market, 0, 300_000, ratio(799, 8)).u64("order");
    b.sound();
    (ask, bid)
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn only_an_orders_owner_cancels_or_claims_it(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let (ask, _) = with_orders(&mut b, bob, market);
    // MEASURE (CONTRACT-NOTES, rule 8): an order's row as the chain holds it, and its event.
    let key = psio::to_key(&(
        EX,
        <crate::tables::OrderTable as Table<crate::tables::OrderRow>>::TABLE_INDEX,
        0u8,
        ask,
    ));
    let row = b
        .chain
        .kv_get_bytes(DbId::Service, &key)
        .expect("the order's row");
    let stored: crate::tables::OrderRow = psio::from_pssz(&row).unwrap();
    let event = psio::to_pssz(&crate::ui::OrderChanged {
        account: stored.owner,
        order: stored.id,
        market,
        side: stored.side,
        m: 801,
        x: -3,
        generation: stored.g,
        s: stored.s,
        acc0: stored.acc0,
        kind: stored.kind,
        open: true,
    });
    println!(
        "MEASURE ex order row: key {} + value {} bytes; event orderChanged: {} bytes",
        key.len(),
        row.len(),
        event.len()
    );
    let before = b.picture();
    assert_eq!(b.cancel(alice, ask).refused.as_deref(), Some("not owner"));
    assert_eq!(b.claim(alice, ask).refused.as_deref(), Some("not owner"));
    // Another account's cancelAll does not reach bob's orders.
    assert_eq!(
        b.cancel_all(alice, market).refused.as_deref(),
        Some("nothing done")
    );
    assert_eq!(b.picture(), before, "a refused action changed something");
    assert!(b.order(ask).is_some());
    let had = b.spot(bob, base);
    b.cancel(bob, ask).ok();
    assert_eq!(b.spot(bob, base), had + 300_000);
    assert!(b.order(ask).is_none());
    b.sound();
    Ok(())
}

/// Rule 7b's answer: how many orders it cancelled, and whether an order of
/// the sender's in the market lies beyond the last one it judged. With
/// exactly 32 orders `more` is false, whoever else has an order there; with
/// 33 the 32 of lowest id go, `more` is true, and the call again takes the
/// one left. (No vector has exactly 32.)
#[psibase::test_case(packages("Tokens", "Ex"))]
fn cancel_all_answers_how_many_and_whether_more_remain(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let bids = |b: &mut Bench, who: AccountNumber, n: u64| -> Vec<u64> {
        (0..n)
            .map(|i| {
                b.post(who, market, 0, 300_000, ratio(700 + i, 8))
                    .u64("order")
            })
            .collect()
    };
    let answer = |d: Done| (d.u64("cancelled"), d.result["more"].as_bool());
    // Exactly 32 of bob's, and one of alice's after them.
    bids(&mut b, bob, 32);
    let hers = bids(&mut b, alice, 1)[0];
    assert_eq!(answer(b.cancel_all(bob, market)), (32, Some(false)));
    assert!(b.order(hers).is_some());
    assert_eq!(
        b.cancel_all(bob, market).refused.as_deref(),
        Some("nothing done")
    );
    // 33.
    let his = bids(&mut b, bob, 33);
    assert_eq!(answer(b.cancel_all(bob, market)), (32, Some(true)));
    assert!(his[..32].iter().all(|id| b.order(*id).is_none()));
    assert!(b.order(his[32]).is_some());
    assert_eq!(answer(b.cancel_all(bob, market)), (1, Some(false)));
    assert!(b.order(his[32]).is_none() && b.order(hers).is_some());
    b.sound();
    Ok(())
}

/// Point 6, (b), THE LEAST TAKE, on a chain: the configuration's figure
/// held to one whole token of the token paid with, which for a buy is the
/// quote token at the precision the market's row keeps; the queries say
/// both. By hand (0.1%: the fee of `a` is ceil(a / 999); a fresh pool of
/// 10^9 : 10^9 sells `d` for d + 1): the base has 8 decimals, so the
/// figure of 10,000 binds a sell; the quote has 2, so one whole token, 100
/// atoms, binds a buy.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_least_take_is_the_configurations_held_to_one_whole_token(chain: Chain) -> Result<(), Error> {
    let mut b = Bench::new(chain);
    let (alice, bob) = (b.account("alice"), b.account("bob"));
    let (base, quote) = (b.token(8, true), b.token(2, true));
    for who in [alice, bob] {
        b.fund(who, base, 2_000_000_000);
        b.fund(who, quote, 2_000_000_000);
    }
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 1_000_000_000, 1000)
        .id() as u32;
    assert_eq!((b.market(market).bp, b.market(market).qp), (8, 2));
    let says = |b: &Bench| {
        super::queries::ask(
            &b.chain,
            None,
            "{ public { config { minTake } market(id: 1) { basePrecision quotePrecision } } }",
        )
        .unwrap()
    };
    let said = |least: u64| {
        serde_json::json!({ "public": {
            "config": { "minTake": least },
            "market": { "basePrecision": 8, "quotePrecision": 2 }
        } })
    };
    assert_eq!(says(&b), said(10_000));
    // The read of an order says the least itself (`leastTake`), of the token
    // its side pays with: a sell in base (8 places: the figure), a buy in
    // quote (2 places: one whole token).
    let least = |b: &Bench, side: &str| {
        let order = format!(
            "{{ market: {market}, side: {side}, amount: 1, limit: {{ quote: 1, base: 1 }} }}"
        );
        super::queries::ask(
            &b.chain,
            None,
            &format!("{{ public {{ quote(order: {order}, atLeast: 0) {{ leastTake }} }} }}"),
        )
        .unwrap()["public"]["quote"]["leastTake"]
            .clone()
    };
    assert_eq!(
        (least(&b, "SELL"), least(&b, "BUY")),
        (serde_json::json!(10_000), serde_json::json!(100))
    );
    let (any_buy, any_sell) = (ratio(u64::MAX, 1), ratio(1, u64::MAX));
    let too_small = Some("order too small");
    // A buy of 97 costs 98 and a fee of 1: 99 quote atoms, under one whole
    // token. A buy of 98 costs 99 and 1: one whole token.
    assert_eq!(
        b.take(bob, market, 0, 0, 97, any_buy, 0).refused.as_deref(),
        too_small
    );
    let t = b.take(bob, market, 0, 0, 98, any_buy, 0);
    assert_eq!((t.u64("base"), t.u64("quote"), t.u64("fee")), (98, 99, 1));
    // A sell of 9,989 and its fee of 10 are 9,999 base atoms, under the
    // figure; of 9,990, 10,000 (the pool, now 999,999,902 : 1,000,000,099,
    // pays 9,990 for them). The read says of each what the action then does.
    let quoted = |b: &Bench, amount: u64| {
        let order = format!(
            "{{ market: {market}, side: SELL, amount: {amount}, limit: {{ quote: 1, base: 1000000 }} }}"
        );
        super::queries::ask(
            &b.chain,
            None,
            &format!("{{ public {{ quote(order: {order}, atLeast: 0) {{ refused }} }} }}"),
        )
        .unwrap()["public"]["quote"]["refused"]
            .clone()
    };
    assert_eq!(
        (quoted(&b, 9_989), quoted(&b, 9_990)),
        (
            serde_json::json!("order too small"),
            serde_json::Value::Null
        )
    );
    assert_eq!(
        b.take(bob, market, 0, 1, 9_989, any_sell, 0)
            .refused
            .as_deref(),
        too_small
    );
    let t = b.take(bob, market, 0, 1, 9_990, any_sell, 0);
    assert_eq!(
        (t.u64("base"), t.u64("quote"), t.u64("fee")),
        (9_990, 9_990, 10)
    );
    // Rule 11b: only `ex`; the figure set is the figure used (50: under one
    // whole token of either token). The pool is 1,000,009,892 : 999,990,109
    // and sells `d` for d: 48 and its fee are 49, 49 and its fee are 50.
    assert_eq!(b.set_min_take(bob, 1).refused.as_deref(), Some("not owner"));
    b.set_min_take(EX, 50).ok();
    assert_eq!(says(&b), said(50));
    assert_eq!(
        (least(&b, "SELL"), least(&b, "BUY")),
        (serde_json::json!(50), serde_json::json!(50))
    );
    assert_eq!(
        b.take(bob, market, 0, 0, 48, any_buy, 0).refused.as_deref(),
        too_small
    );
    let t = b.take(bob, market, 0, 0, 49, any_buy, 0);
    assert_eq!((t.u64("base"), t.u64("quote"), t.u64("fee")), (49, 49, 1));
    b.sound();
    Ok(())
}

/// SHOWN = PAID (point 6; the walk's own case). An ask ALONE in its
/// generation is filled in part: the buyer paid for the fill rounded up to
/// an atom, and the figure by the order's shares rounds that atom away
/// again. The read's `claimable` (a person's "To collect") is what the
/// claim then pays, to the atom: all the generation is due. So it is
/// again after the claim, for a second fill and the cancel.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn an_order_alone_in_its_generation_is_shown_what_its_claim_pays(
    chain: Chain,
) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    // An odd number of atoms at 100.125: a fill of a part of it is paid no whole share of 2^64.
    let ask = b.post(bob, market, 1, 300_001, ratio(801, 8)).u64("order");
    let shown = |b: &Bench| {
        let query = format!("{{ me(user: \"{bob}\") {{ order(id: {ask}) {{ claimable }} }} }}");
        super::queries::ask(&b.chain, Some(bob), &query).unwrap()["me"]["order"]["claimable"]
            .as_u64()
            .expect("an order")
    };
    // (how many orders its generation has, what the generation is due, the figure by the order's shares)
    let rows = |b: &Bench| {
        let o = b.order(ask).expect("the order");
        let g = b
            .gens()
            .into_iter()
            .find(|g| (g.market, g.side, g.rank, g.g) == (o.market, o.side, o.rank, o.g))
            .expect("the order's generation");
        (
            g.n,
            g.due,
            crate::math::earned(o.s, g.acc, o.acc0).expect("it fits"),
        )
    };
    // alice buys through the pool and into the ask: 200,001 of it, paid 20,025,101 (rounded up).
    b.take(alice, market, 0, 0, 824_415, ratio(801, 8), 0).ok();
    let (n, due, by_shares) = rows(&b);
    assert_eq!(
        (n, due, by_shares),
        (1, 20_025_101, 20_025_100),
        "the case: alone, and the figure by shares an atom under what the generation is due"
    );
    assert_eq!(shown(&b), due, "shown is not what the claim pays");
    let had = b.spot(bob, quote);
    b.claim(bob, ask).ok();
    assert_eq!(b.spot(bob, quote) - had, due, "paid is not what was shown");
    assert_eq!((shown(&b), rows(&b).1), (0, 0), "paid, and nothing since");
    // A second fill, of 50,001 for 5,006,351: the cancel pays what is shown, to the atom.
    b.take(alice, market, 0, 0, 50_001, ratio(801, 8), 0).ok();
    let (n, due, by_shares) = rows(&b);
    assert_eq!((n, due, by_shares), (1, 5_006_351, 5_006_350));
    assert_eq!(shown(&b), due, "shown is not what the cancel pays");
    let had = b.spot(bob, quote);
    b.cancel(bob, ask).ok();
    assert_eq!(b.spot(bob, quote) - had, due, "paid is not what was shown");
    b.sound();
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn only_ex_sets_the_level_limit_and_the_margin_actions_are_shut(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, _bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    assert_eq!(
        b.set_max_levels(alice, 5).refused.as_deref(),
        Some("not owner")
    );
    assert_eq!(
        b.set_max_levels(EX, 0).refused.as_deref(),
        Some("bad number")
    );
    assert_eq!(
        b.set_max_levels(EX, 1025).refused.as_deref(),
        Some("bad number")
    );
    b.set_max_levels(EX, 1024).ok();
    b.set_max_levels(EX, 5).ok();
    let said = super::queries::ask(
        &b.chain,
        None,
        "{ public { config { gridBits maxLevels marginOpen } } }",
    )
    .unwrap();
    assert_eq!(
        said,
        serde_json::json!({ "public": { "config": { "gridBits": 10, "maxLevels": 5, "marginOpen": false } } })
    );
    let w = crate::Wrapper::push_from(&b.chain, alice);
    for refused in [
        w.toMargin(market, base, 1).trace.error_text(),
        w.toSpot(market, base, 1).trace.error_text(),
    ] {
        assert!(refused.is_some_and(|text| text.ends_with("margin not open")));
    }
    // MARGIN TO THE WALLET IS NO ACTION OF `ex` (the way out is `toSpot`, then the person's own transfer): a
    // move's arguments sent under the name the single action had reach no action at all.
    let mut gone = crate::Wrapper::pack_from(alice).toSpot(market, base, 1);
    gone.method = MethodNumber::from("withdrawMargin");
    let mut trx = Transaction {
        tapos: Default::default(),
        actions: vec![gone],
        claims: vec![],
    };
    b.chain.fill_tapos(&mut trx, 2);
    let said = b
        .chain
        .push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        })
        .error_text();
    assert!(
        said.as_ref()
            .is_some_and(|text| text.contains("unknown service action")),
        "{said:?}"
    );
    Ok(())
}

/// S1 and I4 over a trade that fills a maker: the maker's spot row is
/// never debited by the taker's action, and what the maker earned waits
/// in PAID until the maker's own claim.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_fill_never_touches_the_makers_spot_row(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let (ask, _) = with_orders(&mut b, bob, market);
    let (had_base, had_quote) = (b.spot(bob, base), b.spot(bob, quote));
    let t = b.take(alice, market, 0, 0, 824_414, ratio(801, 8), 824_414);
    assert_eq!((t.u64("base"), t.u64("levels")), (824_414, 1));
    assert_eq!(Bench::s1(alice, &t), Vec::<String>::new());
    assert!(
        t.sent
            .iter()
            .all(|s| s.from.beneficiary != bob && s.to.beneficiary != bob),
        "the taker's action moved a row of the maker: {:#?}",
        t.sent
    );
    assert_eq!(
        (b.spot(bob, base), b.spot(bob, quote)),
        (had_base, had_quote)
    );
    assert_eq!(b.at(quote, paid_row(EX, market)), 20_025_000);
    b.sound();
    let c = b.claim(bob, ask);
    assert_eq!(Bench::s1(bob, c.ok()), Vec::<String>::new());
    assert_eq!(b.spot(bob, quote), had_quote + 20_025_000);
    assert_eq!(b.at(quote, paid_row(EX, market)), 0);
    b.sound();
    // Nothing more to claim.
    assert_eq!(b.claim(bob, ask).refused.as_deref(), Some("nothing done"));
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_personal_root_answers_only_its_user(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let (ask, bid) = with_orders(&mut b, bob, market);
    let query = "{ me(user: \"bob\") { orders { edges { node { id } } } } }";
    let said = super::queries::ask(&b.chain, Some(bob), query).unwrap();
    assert_eq!(
        said["me"]["orders"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["node"]["id"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        vec![ask, bid]
    );
    for other in [None, Some(alice)] {
        let refused = super::queries::ask(&b.chain, other, query).unwrap_err();
        assert!(refused.contains("permission denied"), "{refused}");
    }
    // One order is the user's own too. (What `ex` holds for an account is not this root's to say: it is
    // the token service's rows, which the wallet reads.)
    let one = format!(
        "{{ me(user: \"alice\") {{ order(id: {ask}) {{ id }} margin(first: 100) {{ edges {{ node {{ market }} }} }} }} }}"
    );
    let said = super::queries::ask(&b.chain, Some(alice), &one).unwrap();
    assert_eq!(
        said["me"]["order"],
        serde_json::Value::Null,
        "another account's order was told"
    );
    // Alice owes nothing: no row.
    assert_eq!(said["me"]["margin"]["edges"], serde_json::json!([]));
    for gone in ["spot(tokens: [1])", "opened(tokens: [1])"] {
        let refused = super::queries::ask(
            &b.chain,
            Some(alice),
            &format!("{{ me(user: \"alice\") {{ {gone} }} }}"),
        )
        .unwrap_err();
        assert!(refused.contains("Unknown field"), "{gone}: {refused}");
    }
    Ok(())
}

/// THE DECLARED SHAPE OF `createMarket`: the two names are optional and
/// last, so a body packed with the five arguments alone (29 bytes) gives
/// none and makes the market. That holds because the two names are BOUNDED
/// where they are packed: the same body read with two optional texts of no
/// bound is refused, which is shown beside it. With the names given the
/// market keeps them.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_five_argument_create_market_makes_a_market_with_no_names(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, _bob, base, quote) = world(chain);
    let five = (base, quote, 1_000_000_000u64, 100_000_000_000u64, 1000u32);
    let (body, refused) = b.create_market_five(alice, five);
    assert_eq!(body.len(), 29, "the five arguments alone");
    type Unbounded = (u32, u32, u64, u64, u32, Option<String>, Option<String>);
    assert!(
        psio::from_pssz::<Unbounded>(&body).is_err(),
        "two texts of no bound would read the old body too"
    );
    type Bounded = (u32, u32, u64, u64, u32, crate::Name, crate::Name);
    assert_eq!(
        psio::from_pssz::<Bounded>(&body).ok(),
        Some((five.0, five.1, five.2, five.3, five.4, None, None))
    );
    assert_eq!(refused, None);
    let m = b.market(1);
    assert_eq!((m.base, m.quote, m.fee_ppm), (base, quote, 1000));
    assert_eq!((m.base_name, m.quote_name), (None, None));
    b.create_market_named(
        alice,
        base,
        quote,
        1_000_000_000,
        100_000_000_000,
        2000,
        Some("BTC"),
        Some("USD"),
    )
    .ok();
    let m = b.market(2);
    let kept = |n: crate::Name| n.map(|n| n.0);
    assert_eq!(
        (kept(m.base_name), kept(m.quote_name)),
        (Some("BTC".to_string()), Some("USD".to_string()))
    );
    Ok(())
}

/// `quote` and `entry` run the action's rules: what they say is what the
/// action then does, and asking changes nothing.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_quote_says_what_the_action_then_does(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    with_orders(&mut b, bob, market);
    let before = b.picture();
    let fields = "base quote fee atMost levels restsAt { m x } rests returned minimum refused";
    let order = format!(
        "{{ market: {market}, side: BUY, amount: 1000000, limit: {{ quote: 801, base: 8 }} }}"
    );
    let said = super::queries::ask(&b.chain, None, &format!("{{ public {{ quote(order: {order}) {{ {fields} }} entry(market: {market}, base: 50000000, quote: 0) {{ shares fee levels whole refused sold {{ base quote }} bought {{ base quote }} paidIn {{ base quote }} returned {{ base quote }} }} }} }}")).unwrap();
    assert_eq!(b.picture(), before, "a query changed something");
    let (q, e) = (&said["public"]["quote"], &said["public"]["entry"]);
    assert_eq!(q["refused"], serde_json::Value::Null);
    // The market order's quote, with its refusal.
    let market_order = super::queries::ask(
        &b.chain,
        None,
        &format!("{{ public {{ quote(order: {order}, atLeast: 1000000) {{ base refused }} }} }}"),
    )
    .unwrap();
    assert_eq!(
        market_order["public"]["quote"]["refused"],
        "filled too little"
    );
    // The entry first on a copy of the figures: both asked before either acts.
    let had = b.spot(alice, quote);
    let p = b.place_limit(
        alice,
        OrderInput {
            market,
            mode: 0,
            side: 0,
            amount: 1_000_000,
            limit: ratio(801, 8),
            kind: 0,
        },
    );
    assert_eq!(
        (
            q["base"].as_u64(),
            q["quote"].as_u64(),
            q["fee"].as_u64(),
            q["rests"].as_u64(),
            q["returned"].as_u64()
        ),
        (
            Some(p.u64("base")),
            Some(p.u64("quote")),
            Some(p.u64("fee")),
            Some(p.u64("rested")),
            Some(p.u64("returned"))
        )
    );
    assert_eq!(q["restsAt"], p.result["restsAt"]);
    assert_eq!(
        q["atMost"].as_u64(),
        Some(had - b.spot(alice, quote)),
        "atMost is what the spot row lost"
    );
    assert!(
        p.u64("base") > 0 && p.u64("rested") > 0,
        "the order was to trade and to rest: {}",
        p.result
    );
    b.sound();
    // The entry, asked again now that the book moved, then done.
    let ask = |b: &Bench| {
        super::queries::ask(&b.chain, None, &format!("{{ public {{ entry(market: {market}, base: 50000000, quote: 0) {{ shares fee levels whole sold {{ base quote }} bought {{ base quote }} paidIn {{ base quote }} returned {{ base quote }} }} }} }}")).unwrap()["public"]["entry"].clone()
    };
    let said = ask(&b);
    assert_ne!(
        said["shares"], e["shares"],
        "the entry's answer did not follow the book"
    );
    let done = b.enter_pool(bob, market, 50_000_000, 0, 0);
    for field in ["shares", "fee", "levels"] {
        assert_eq!(said[field].as_u64(), Some(done.u64(field)), "{field}");
    }
    for field in ["sold", "bought", "paidIn", "returned"] {
        assert_eq!(said[field], done.result[field], "{field}");
    }
    b.sound();
    Ok(())
}

/// The audit query, a level at a time, adds up to the whole and finds
/// every level's row as the generations say.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_audit_query_walks_every_level(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    with_orders(&mut b, bob, market);
    b.post(bob, market, 1, 300_000, ratio(802, 8)).ok();
    b.take(alice, market, 0, 0, 824_414, ratio(801, 8), 0).ok();
    let (mut after, mut pages, mut checked, mut summed) = (String::new(), 0, 0, 0);
    loop {
        let said = super::queries::ask(&b.chain, None, &format!("{{ public {{ audit(market: {market}, first: 1{after}) {{ summed {{ base quote }} unclaimed {{ base quote }} held {{ base quote }} levelsChecked levelFaults complete next }} }} }}")).unwrap();
        let a = &said["public"]["audit"];
        assert_eq!(a["levelFaults"], 0);
        assert_eq!(a["unclaimed"], a["held"]);
        assert_eq!(a["held"]["quote"], 20_025_000);
        checked += a["levelsChecked"].as_u64().unwrap();
        summed += a["summed"]["quote"].as_u64().unwrap();
        pages += 1;
        if a["complete"] == true {
            assert_eq!(a["next"], serde_json::Value::Null);
            break;
        }
        after = format!(", after: \"{}\"", a["next"].as_str().unwrap());
        assert!(pages < 10, "the audit never completes");
    }
    assert_eq!((pages, checked, summed), (3, 3, 20_025_000));
    Ok(())
}

/// The lists of markets are read from indexes: the pair's markets by
/// fee, a market's side pools by id, and each market names the market
/// whose shares it trades.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn markets_are_found_by_pair_and_by_share_token(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, _bob, base, quote) = world(chain);
    let first = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 3000)
        .id() as u32;
    // The same pair the other way round, at another fee.
    let second = b
        .create_market(alice, quote, base, 1_000_000_000, 10_000_000, 1000)
        .id() as u32;
    let shares = b.market(first).share_token;
    let on_base = b
        .create_market(alice, shares, quote, 1_000_000, 200_000_000, 0)
        .id() as u32;
    let on_quote = b
        .create_market(alice, base, shares, 1_000_000, 1_000_000, 0)
        .id() as u32;
    b.sound();
    let ids = |v: &serde_json::Value| {
        v["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["node"]["id"].as_u64().unwrap() as u32)
            .collect::<Vec<_>>()
    };
    let said = super::queries::ask(&b.chain, None, &format!("{{ public {{ a: marketsOf(a: {base}, b: {quote}) {{ edges {{ cursor node {{ id feePpm sidePoolOf }} }} }} b: marketsOf(a: {quote}, b: {base}, first: 1) {{ edges {{ cursor node {{ id }} }} pageInfo {{ hasNextPage endCursor }} }} s: sidePoolsOf(market: {first}) {{ edges {{ node {{ id sidePoolOf }} }} }} t: sidePoolsOf(market: {first}, first: 1) {{ edges {{ node {{ id }} }} pageInfo {{ hasNextPage endCursor }} }} none: sidePoolsOf(market: {second}) {{ edges {{ node {{ id }} }} }} }} }}")).unwrap();
    let p = &said["public"];
    // By fee: 1000 (the second market) before 3000.
    assert_eq!(ids(&p["a"]), vec![second, first]);
    assert_eq!(
        p["a"]["edges"][0]["node"]["sidePoolOf"],
        serde_json::Value::Null
    );
    assert_eq!(
        (ids(&p["b"]), &p["b"]["pageInfo"]["hasNextPage"]),
        (vec![second], &serde_json::json!(true))
    );
    let after = p["b"]["pageInfo"]["endCursor"].as_str().unwrap();
    let rest = super::queries::ask(&b.chain, None, &format!("{{ public {{ marketsOf(a: {base}, b: {quote}, first: 1, after: \"{after}\") {{ edges {{ node {{ id }} }} pageInfo {{ hasNextPage }} }} }} }}")).unwrap();
    assert_eq!(
        (
            ids(&rest["public"]["marketsOf"]),
            &rest["public"]["marketsOf"]["pageInfo"]["hasNextPage"]
        ),
        (vec![first], &serde_json::json!(false))
    );
    assert_eq!(ids(&p["s"]), vec![on_base, on_quote]);
    assert_eq!(p["s"]["edges"][0]["node"]["sidePoolOf"], first);
    assert_eq!(p["s"]["edges"][1]["node"]["sidePoolOf"], first);
    assert_eq!(
        (ids(&p["t"]), &p["t"]["pageInfo"]["hasNextPage"]),
        (vec![on_base], &serde_json::json!(true))
    );
    assert_eq!(ids(&p["none"]), Vec::<u32>::new());
    Ok(())
}

/// E5 for what is left in a LEVEL row: three equal bids are sold down to
/// two quote atoms, which buy nothing and of which no order has a whole
/// atom; the level is closed and passed over; when the last order has
/// gone, the two atoms go to the pool's pot (and the pot says so).
#[psibase::test_case(packages("Tokens", "Ex"))]
fn what_nobody_has_a_share_of_in_a_closed_level_goes_to_the_pot(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    // (Small amounts: the least take is set to one atom, as the small-amount vectors set it.)
    b.set_min_take(EX, 1).ok();
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    // The pool's price down to the bids'.
    b.take(alice, market, 0, 1, 5_000_000, ratio(799, 8), 0)
        .ok();
    let orders: Vec<u64> = (0..3)
        .map(|_| b.post(bob, market, 0, 13, ratio(799, 8)).u64("order"))
        .collect();
    let level = level_row(EX, market, 0, crate::math::Price { m: 799, x: -3 }.rank());
    assert_eq!(b.at(quote, level), 3 * 1299);
    // 39 atoms for floor(39 * 99.875) = 3895: two atoms are left.
    let t = b.take(alice, market, 0, 1, 39, ratio(799, 8), 39);
    assert_eq!(
        (t.u64("base"), t.u64("quote"), t.u64("levels")),
        (39, 3895, 1)
    );
    assert_eq!(b.at(quote, level), 2);
    b.sound();
    // A lower bid; the sell that reaches it closes the level above and passes it over.
    b.post(bob, market, 0, 1000, ratio(798, 8)).ok();
    b.take(alice, market, 0, 1, 2_000_000, ratio(798, 8), 0)
        .ok();
    assert_eq!(b.at(quote, level), 2);
    b.sound();
    let pot = b.pool(market).fy;
    for (i, order) in orders.iter().enumerate() {
        let c = b.claim(bob, *order);
        let dust: Vec<&Sent> = c.ok().sent.iter().filter(|s| s.from == level).collect();
        if i < 2 {
            assert!(
                dust.is_empty(),
                "the level paid out before its last order went: {dust:#?}"
            );
        } else {
            assert_eq!(dust.len(), 1);
            assert_eq!(
                (dust[0].to, dust[0].amount, dust[0].data["w"].as_str()),
                (pool_row(EX, market), 2, Some("dust"))
            );
        }
        // The level's event: its frozen figures while an order of it is
        // left, and R 0, S 0 when it is swept (list 13).
        let said: Vec<&serde_json::Value> = c
            .events
            .iter()
            .filter(|e| e["name"] == "levelChanged")
            .collect();
        assert_eq!(said.len(), 1);
        assert_eq!(
            (
                said[0]["fields"][5] == "0" && said[0]["fields"][6] == "0",
                &said[0]["fields"][8]
            ),
            (i == 2, &serde_json::json!(false))
        );
        b.sound();
    }
    assert_eq!(b.at(quote, level), 0);
    assert_eq!(b.pool(market).fy, pot + 2);
    assert!(
        b.gens()
            .iter()
            .all(|g| g.rank != crate::math::Price { m: 799, x: -3 }.rank()),
        "the swept generation is still stored"
    );
    Ok(())
}

/// E5 for an OPEN generation (list 12): when its last order leaves, its
/// row is removed, one event says it is gone (R 0, S 0, closed), and the
/// next order at the price starts a new generation. POINT 6, 3: that last
/// order, alone in the generation, is paid ALL the generation is still
/// due, the atom the rounding of the others left with it: nothing goes
/// from PAID to the pool's pot.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn an_emptied_open_generation_is_swept_and_removed(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    // (Small amounts: the least take is set to one atom, as the small-amount vectors set it.)
    b.set_min_take(EX, 1).ok();
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    b.take(alice, market, 0, 1, 5_000_000, ratio(799, 8), 0)
        .ok();
    // Two bids in one generation, partly sold into: what the two have
    // earned is rounded down for each, so the generation owes more than
    // they are paid.
    let first = b.post(bob, market, 0, 1000, ratio(799, 8)).u64("order");
    let second = b.post(alice, market, 0, 2000, ratio(799, 8)).u64("order");
    b.take(alice, market, 0, 1, 1001, ratio(799, 8), 1001).ok();
    b.sound();
    // The level was paid 1,001 base. Bob has a third of the shares:
    // floor(333.67) = 333, and he shares the generation, so that is it.
    let c = b.cancel(bob, first);
    let paid = |c: &Done| -> Vec<(Address, u64)> {
        c.sent
            .iter()
            .filter(|s| s.from == paid_row(EX, market))
            .map(|s| (s.to.clone(), s.amount))
            .collect()
    };
    assert_eq!(paid(c.ok()), vec![(spot(EX, bob), 333)]);
    assert_eq!(b.gens().len(), 1);
    assert_eq!((b.gens()[0].due, b.gens()[0].n), (668, 1));
    let pot = b.pool(market).fx;
    // Alice's order is alone now: by its shares it earned floor(667.33) =
    // 667; it is paid all 668, and the pot gets nothing.
    let c = b.cancel(alice, second);
    assert_eq!(
        paid(c.ok()),
        vec![(spot(EX, alice), 668)],
        "the order alone in its generation is paid all it is due: {:#?}",
        c.sent
    );
    assert_eq!(b.pool(market).fx, pot);
    assert_eq!(b.at(base, paid_row(EX, market)), 0);
    assert!(
        b.gens().is_empty(),
        "the generation's row is removed: {:#?}",
        b.gens()
    );
    let gone: Vec<&serde_json::Value> = c
        .events
        .iter()
        .filter(|e| e["name"] == "levelChanged")
        .collect();
    assert_eq!(gone.len(), 1);
    assert_eq!(
        (
            &gone[0]["fields"][4],
            &gone[0]["fields"][5],
            &gone[0]["fields"][6],
            &gone[0]["fields"][8]
        ),
        (
            &serde_json::json!(0),
            &serde_json::json!("0"),
            &serde_json::json!("0"),
            &serde_json::json!(false)
        )
    );
    b.sound();
    // The next order at the price: generation 1.
    b.post(bob, market, 0, 1000, ratio(799, 8)).ok();
    let gens = b.gens();
    assert_eq!(
        (gens.len(), gens[0].g, gens[0].open, gens[0].n),
        (1, 1, true, 1)
    );
    b.sound();
    Ok(())
}

/// List 13: a trade says the price it REACHED: the pool's after the trade
/// when the pool made its final fill, the level's own when a level did.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_trade_says_the_price_its_final_fill_reached(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let said = |t: &Done| {
        t.ok()
            .events
            .iter()
            .find(|e| e["name"] == "traded")
            .expect("a trade")["fields"][7]
            .clone()
    };
    let t = b.take(alice, market, 0, 0, 1000, ratio(801, 8), 0);
    let p = b.pool(market);
    let reached = crate::math::px_of_pool(p.x, p.y);
    assert_eq!(
        said(&t),
        serde_json::json!({ "m": reached.m, "x": reached.x })
    );
    assert_eq!(t.u64("levels"), 0);
    // An ask at 801 / 8 = 100.125; a buy that walks the pool up to it and
    // takes part of it: the level's price, 801 * 2^-3 as 801 * 2^22 * 2^-25.
    b.post(bob, market, 1, 300_000, ratio(801, 8)).ok();
    let t = b.take(alice, market, 0, 0, 700_000, ratio(801, 8), 0);
    assert_eq!(t.u64("levels"), 1);
    assert_eq!(said(&t), serde_json::json!({ "m": 801u64 << 22, "x": -25 }));
    // A sell after it ends in the pool again.
    let t = b.take(alice, market, 0, 1, 100_000, ratio(1, 8), 0);
    let p = b.pool(market);
    let reached = crate::math::px_of_pool(p.x, p.y);
    assert_eq!(
        said(&t),
        serde_json::json!({ "m": reached.m, "x": reached.x })
    );
    b.sound();
    Ok(())
}

/// THE PLAY OF 2026-12-19 (CONTRACT-NOTES, rule 8's last line), typed, with
/// the real Tokens; the vector `claim-past-u64-ask` holds every transfer and
/// event of it. An ask at the grid's top, P = (1023, 54) quote atoms a base
/// atom (precisions 0 and 8), earns more than a u64 holds since it joined,
/// honestly, and is paid all the same: each payment is what the order earned
/// since it was last paid.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn an_ask_that_earned_more_than_a_u64_since_it_joined_is_paid(chain: Chain) -> Result<(), Error> {
    const P: u64 = 1023 << 54;
    assert_eq!(P, 18_428_729_675_200_069_632);
    let mut b = Bench::new(chain);
    let (alice, mallory, bob) = (b.account("alice"), b.account("mallory"), b.account("bob"));
    let (base, quote) = (b.token(0, true), b.token(8, true));
    for who in [alice, mallory, bob] {
        b.fund(who, base, 1 << 40);
    }
    b.fund(alice, quote, 1 << 40);
    b.fund(mallory, quote, 1 << 40);
    b.fund(bob, quote, 18_440_000_000_000_000_000);
    let market = b
        .create_market(alice, base, quote, 1_000_000, 1_000_000, 100)
        .id() as u32;
    let ask = |b: &mut Bench, amount: u64| {
        b.place_limit(
            mallory,
            OrderInput {
                market,
                mode: 0,
                side: 1,
                amount,
                limit: ratio(P, 1),
                kind: 0,
            },
        )
        .u64("order")
    };
    let first = ask(&mut b, 3);
    // 999,999 from the pool, all but its last atom (N6), for 1,000,000 * 999,999, and ONE atom at the
    // level for P.
    let t = b.take(bob, market, 0, 0, 1_000_000, ratio(P, 1), 0);
    assert_eq!(t.u64("quote"), P + 999_999_000_000);
    let had = b.spot(mallory, quote);
    b.claim(mallory, first).ok();
    assert_eq!(b.spot(mallory, quote) - had, P);
    // The quote goes back to the buyer: her spot row to her wallet, her wallet to bob's, bob's to his spot row.
    let all = (1 << 40) + P;
    for (sender, from, to) in [
        (
            mallory,
            crate::rules::spot(EX, mallory),
            Address::own(mallory),
        ),
        (mallory, Address::own(mallory), Address::own(bob)),
        (bob, Address::own(bob), crate::rules::spot(EX, bob)),
    ] {
        assert_eq!(b.transfer(sender, quote, from, to, all), None);
    }
    assert_eq!(b.spot(mallory, quote), 0);
    // A second ask joins with floor(1 * 3 / 2) = 1 share of 4, and one more atom is sold for P: ACCEPTED.
    let second = ask(&mut b, 1);
    assert_eq!(b.take(bob, market, 0, 0, 1, ratio(P, 1), 0).u64("quote"), P);
    // Since it joined, order 1 has earned P and 3 of 4 shares of P: no u64 holds that.
    assert!(P as u128 + 3 * (P as u128 / 4) > u64::MAX as u128);
    b.claim(mallory, first).ok();
    assert_eq!(b.spot(mallory, quote), 13_821_547_256_400_052_224);
    b.claim(mallory, second).ok();
    assert_eq!(b.spot(mallory, quote), P);
    // Both cancels: the two atoms still resting.
    let rests = b.spot(mallory, base);
    b.cancel(mallory, first).ok();
    b.cancel(mallory, second).ok();
    assert_eq!(b.spot(mallory, base), rests + 2);
    assert_eq!(b.at(quote, paid_row(EX, market)), 0);
    b.sound();
    Ok(())
}

/// The same for a BID, whose proceeds are BASE (vector `claim-past-u64-bid`):
/// a bid for 2^64 - 1 base atoms at the grid's bottom, (512, -64), one quote
/// atom for 2^55 base atoms. One order is enough.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_bid_that_earned_more_than_a_u64_since_it_joined_is_paid(chain: Chain) -> Result<(), Error> {
    const D1: u64 = (1 << 63) + (1 << 55) - 1;
    const D2: u64 = (1 << 63) - 1;
    let bottom = || ratio(1, 1 << 55);
    let mut b = Bench::new(chain);
    let (alice, mallory, bob) = (b.account("alice"), b.account("mallory"), b.account("bob"));
    let (base, quote) = (b.token(0, true), b.token(8, true));
    for who in [alice, mallory] {
        b.fund(who, base, 1 << 40);
        b.fund(who, quote, 1 << 40);
    }
    b.fund(bob, base, 9_300_000_000_000_000_000);
    let market = b
        .create_market(alice, base, quote, 1_000_000, 1_000_000, 100)
        .id() as u32;
    // The bid rests ceil((2^64 - 1) / 2^55) = 512 quote atoms.
    let had = b.spot(mallory, quote);
    let order = b
        .place_limit(
            mallory,
            OrderInput {
                market,
                mode: 0,
                side: 0,
                amount: u64::MAX,
                limit: bottom(),
                kind: 0,
            },
        )
        .u64("order");
    assert_eq!(had - b.spot(mallory, quote), 512);
    // 10^12 - 1,000,000 through the pool (999,999 quote: on its kept product, 10^12, the pool then holds
    // 10^12 base atoms to its last quote atom, and no base more is handed to it) and D1 into the level
    // for 256.
    let through = 1_000_000_000_000 - 1_000_000;
    let t = b.take(bob, market, 0, 1, through + D1, bottom(), 0);
    assert_eq!(
        (t.u64("base"), t.u64("quote")),
        (through + D1, 999_999 + 256)
    );
    let had = b.spot(mallory, base);
    b.claim(mallory, order).ok();
    assert_eq!(b.spot(mallory, base) - had, D1);
    // The base goes back to the seller by three transfers of Tokens.
    for (sender, from, to) in [
        (
            mallory,
            crate::rules::spot(EX, mallory),
            Address::own(mallory),
        ),
        (mallory, Address::own(mallory), Address::own(bob)),
        (bob, Address::own(bob), crate::rules::spot(EX, bob)),
    ] {
        assert_eq!(b.transfer(sender, base, from, to, D1), None);
    }
    // D2 more for 255 quote atoms: ACCEPTED. Since it joined the order has earned D1 + D2: no u64 holds that.
    assert_eq!(b.take(bob, market, 0, 1, D2, bottom(), 0).u64("quote"), 255);
    assert!(D1 as u128 + D2 as u128 > u64::MAX as u128);
    let had = b.spot(mallory, base);
    b.claim(mallory, order).ok();
    assert_eq!(b.spot(mallory, base) - had, D2);
    // The cancel gives back the quote atom still resting.
    let rests = b.spot(mallory, quote);
    b.cancel(mallory, order).ok();
    assert_eq!(b.spot(mallory, quote), rests + 1);
    assert_eq!(b.at(base, paid_row(EX, market)), 0);
    b.sound();
    Ok(())
}

/// MARGIN, PART 2: THE POOL'S ROW CANNOT PAY WHAT IT HAS LENT. A margin
/// sale of base the seller's margin row does not hold borrows all it
/// hands over from the pool's row. The pool's figures count that base
/// still; its row holds it no more. A share-holder who then leaves with
/// nearly all the shares asks the row for more base than it holds: the
/// exit is refused `pool is lent out`, in `ex`'s own words and not the
/// token service's. A tenth of the shares leaves as before.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_pool_does_not_pay_out_what_it_has_lent(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    b.set_open(EX, 3).ok();
    let moved = b.ex(bob).toMargin(market, quote, 500_000_000).trace;
    assert_eq!(moved.error_text(), None);
    // Sells 10,000,000 base it does not hold: borrowed whole, fee included.
    let sold = b.take(bob, market, 1, 1, 10_000_000, ratio(1, u64::MAX), 0);
    assert_eq!(sold.refused, None);
    assert_eq!(sold.u64("base"), 10_000_000);
    assert_eq!(sold.u64("borrowed"), 10_000_000 + sold.u64("fee"));
    b.sound();
    let nothing = crate::Pair { base: 0, quote: 0 };
    assert_eq!(
        b.exit_pool(alice, market, 999_000_000, nothing)
            .refused
            .as_deref(),
        Some("pool is lent out")
    );
    assert_eq!(
        b.exit_pool(alice, market, 100_000_000, nothing).refused,
        None
    );
    b.sound();
    Ok(())
}

/// MARGIN, PART 2: THE POOL'S ROW IS LOOKED AT BEFORE IT LENDS. A margin
/// ask that rests borrows what it offers from the pool's row and the base
/// lies at its level, so the row holds that much less. With no debt limit
/// and no step capacity, 600,000,000 of the row's 1,000,000,000 base are
/// lent to a first resting ask. A second ask of 500,000,000 asks the row
/// for more than the 400,000,000 it holds: refused `pool is lent out`, in
/// `ex`'s own words and not the token service's (the row is looked at
/// where the loan is handed over, before the opening test). One of
/// 100,000,000 is lent as before, and the row holds the 300,000,000 left.
/// THE QUOTE OF A LIMIT ORDER THAT TRADES AT ONCE SAYS THE SURCHARGE THE
/// ORDER THEN PAYS. The band is open; a bid 5% above the pool's price
/// buys from the pool up to its limit and rests the remainder. The query
/// service's quote is asked first, then the same order is sent, with
/// nothing between (the quote answers from what the last block left, at
/// the open block's time; the order is that block's first action). What
/// the quote says is what the order's result, the market's surcharge pot
/// (its row) and the order's `surchargeChanged` say was taken.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_quote_of_a_limit_order_says_the_surcharge_the_order_then_pays(
    chain: Chain,
) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    b.set_open(EX, 2).ok();
    let (amount, limit) = (40_000_000u64, (840u64, 8u64));
    let said = super::queries::ask(
        &b.chain,
        None,
        &format!(
            "{{ public {{ quote(order: {{ market: {market}, side: BUY, amount: {amount}, limit: {{ quote: {}, base: {} }}, kind: STANDARD }}) {{ base quote fee surcharge rests refused }} }} }}",
            limit.0, limit.1
        ),
    )
    .unwrap();
    let q = &said["public"]["quote"];
    assert!(q["refused"].is_null(), "{q}");
    let quoted = ["base", "quote", "fee", "surcharge", "rests"].map(|f| q[f].as_u64().unwrap());
    assert!(
        quoted[0] > 0 && quoted[3] > 0 && quoted[4] > 0,
        "it trades at once, with a surcharge, and the remainder rests: {q}"
    );
    let pots = b.pots(market);
    let done = b.place_limit(
        bob,
        OrderInput {
            market,
            mode: 0,
            side: 0,
            amount,
            limit: ratio(limit.0, limit.1),
            kind: 0,
        },
    );
    assert_eq!(done.refused, None);
    // The trade, its fee and what rests: the order's own result.
    assert_eq!(
        [quoted[0], quoted[1], quoted[2], quoted[4]],
        ["base", "quote", "fee", "rested"].map(|f| done.u64(f)),
        "the quote and the order's result (base, quote, fee, what rests): {q}"
    );
    // The surcharge: what the pot's row of the token paid grew by (a bid pays quote).
    let after = b.pots(market);
    assert_eq!(
        (after.0 - pots.0, after.1 - pots.1),
        (0, quoted[3]),
        "the surcharge the quote says is not what the market's pot took: {q}"
    );
    // And the order's own event says the pots as they lie.
    let event = done
        .more
        .iter()
        .find(|e| e["name"] == "surchargeChanged")
        .expect("the order's surchargeChanged");
    assert_eq!(
        event["fields"],
        serde_json::json!([market, after.0.to_string(), after.1.to_string()]),
        "the event's pots are not the row's"
    );
    Ok(())
}

/// THE QUOTE OF A TRADE IN A MARKET WHOSE FEE IS OVER THE SURCHARGE'S CAP
/// IS WHAT THE TRADE IS CHARGED. The market's fee is 5% and the cap of the
/// surcharge is the default 3%: no trade with the pool pays less than the
/// market's fee, whatever the cap. Bob's buy of 1,000,000 base from a pool
/// of 1,000,000,000 base and 100,000,000,000 quote pays the pool
/// 100,100,101 quote and a fee of 5% of what he hands in, 5,268,427, with
/// no surcharge in it (3% would be 3,095,880). The query service's quote
/// is asked first and the take is that block's first action: the two say
/// the same four figures.
/// (Planted, each alone, in the service's `schedule`: the quote alone lays
/// its bands out held to the cap; the quote and the trade both do.)
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_quote_of_a_trade_in_a_market_with_a_fee_over_the_cap_is_what_the_trade_is_charged(
    chain: Chain,
) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 50_000)
        .id() as u32;
    b.set_open(EX, 2).ok();
    let said = super::queries::ask(
        &b.chain,
        None,
        &format!(
            "{{ public {{ quote(order: {{ market: {market}, side: BUY, amount: 1000000, limit: {{ quote: {}, base: 1 }}, kind: STANDARD }}, atLeast: 0) {{ base quote fee surcharge refused }} }} }}",
            i64::MAX
        ),
    )
    .unwrap();
    let q = &said["public"]["quote"];
    assert!(q["refused"].is_null(), "{q}");
    let quoted = ["base", "quote", "fee", "surcharge"].map(|f| q[f].as_u64().unwrap());
    let done = b.take(bob, market, 0, 0, 1_000_000, ratio(u64::MAX, 1), 0);
    assert_eq!(done.refused, None);
    let charged = ["base", "quote", "fee", "surcharge"].map(|f| done.u64(f));
    assert_eq!(
        quoted, charged,
        "the quote and the trade (base, quote, fee, surcharge)"
    );
    // The trade pays the market's own 5% on what it hands in, not the cap's 3%.
    assert_eq!(
        charged,
        [1_000_000, 100_100_101, 5_268_427, 0],
        "the trade (base, quote, fee, surcharge)"
    );
    Ok(())
}

/// THE QUOTE OF A MARGIN-MODE ORDER (issue 3011). The query service's
/// quote has no person: of an order in margin mode it says the trade
/// itself, the figures it says of the same order in spot mode, and it is
/// not refused where margin is open. Where margin is not open it is
/// refused "margin not open", as the action is.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_quote_of_a_margin_mode_order_is_the_trade_itself_where_margin_is_open(
    chain: Chain,
) -> Result<(), Error> {
    let (mut b, alice, _bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    // (a market order; a limit order that trades at once and rests the remainder)
    let orders = [
        "side: BUY, amount: 40000000, limit: { quote: 1000, base: 1 }, kind: STANDARD }, atLeast: 0",
        "side: SELL, amount: 40000000, limit: { quote: 1, base: 1000 }, kind: STANDARD }, atLeast: 0",
        "side: BUY, amount: 40000000, limit: { quote: 840, base: 8 }, kind: STANDARD }",
    ];
    let ask = |b: &Bench, mode: &str, order: &str| {
        let said = super::queries::ask(
            &b.chain,
            None,
            &format!(
                "{{ public {{ quote(order: {{ market: {market}, mode: {mode}, {order}) {{ base quote fee surcharge atMost levels rests returned restsAt {{ m x }} refused }} }} }}"
            ),
        )
        .unwrap();
        said["public"]["quote"].clone()
    };
    // MARGIN NOT OPEN: refused in the action's words.
    for order in orders {
        let q = ask(&b, "MARGIN", order);
        assert_eq!(q["refused"], "margin not open", "{order}: {q}");
    }
    // MARGIN OPEN (and the band, so a surcharge is in the figures).
    assert_eq!(b.set_open(EX, 3).refused, None);
    for order in orders {
        let (margin, spot) = (ask(&b, "MARGIN", order), ask(&b, "SPOT", order));
        assert!(margin["refused"].is_null(), "{order}: {margin}");
        assert!(
            spot["refused"].is_null() && spot["base"].as_u64().unwrap() > 0,
            "the spot quote trades: {order}: {spot}"
        );
        assert_eq!(
            margin, spot,
            "{order}: the margin-mode quote is not the trade the spot quote says"
        );
    }
    Ok(())
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_pool_does_not_lend_what_its_row_does_not_hold(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    b.fund(bob, quote, 2_000_000_000_000);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    b.set_open(EX, 3).ok();
    // Margin is open: the configuration says so (planted: the constant false).
    let said =
        super::queries::ask(&b.chain, None, "{ public { config { marginOpen open } } }").unwrap();
    assert_eq!(
        said,
        serde_json::json!({ "public": { "config": { "marginOpen": true, "open": 3 } } })
    );
    let figures = crate::MarginParams {
        debtLimitPpm: 0,
        stepCapPpm: 0,
        ..crate::MarginParams::defaults()
    };
    b.set_params(EX, market, figures).ok();
    let moved = b.ex(bob).toMargin(market, quote, 1_500_000_000_000).trace;
    assert_eq!(moved.error_text(), None);
    let pool_row = crate::rules::pool_row(EX, market);
    assert_eq!(b.at(base, pool_row.clone()), 1_000_000_000);
    let ask = |b: &mut Bench, amount: u64| {
        b.place_limit(
            bob,
            crate::OrderInput {
                market,
                mode: 1,
                side: 1,
                amount,
                limit: ratio(801, 8),
                kind: 1,
            },
        )
    };
    let first = ask(&mut b, 600_000_000);
    assert_eq!(first.refused, None);
    assert_eq!(first.u64("borrowed"), 600_000_000);
    assert_eq!(b.at(base, pool_row.clone()), 400_000_000);
    assert_eq!(
        ask(&mut b, 500_000_000).refused.as_deref(),
        Some("pool is lent out")
    );
    let third = ask(&mut b, 100_000_000);
    assert_eq!(third.refused, None);
    assert_eq!(third.u64("borrowed"), 100_000_000);
    assert_eq!(b.at(base, pool_row), 300_000_000);
    b.sound();
    // His newest line: the third ask, which traded nothing and borrowed.
    b.chain.start_block();
    let query = format!(
        "{{ me(user: \"{bob}\") {{ history(last: 1) {{ kind side order mode borrowed repaid loanToken base quote fee }} }} }}"
    );
    let said = super::queries::ask(&b.chain, Some(bob), &query).unwrap();
    assert_eq!(
        said["me"]["history"],
        serde_json::json!([{ "kind": "BORROWED", "side": "SELL", "order": third.u64("order"), "mode": "MARGIN", "borrowed": 100_000_000u64, "repaid": 0, "loanToken": base, "base": 0, "quote": 0, "fee": 0 }])
    );
    Ok(())
}

/// `me.margin` IS READ A PAGE AT A TIME, the cursor a market's id. Bob
/// owes in two markets (a margin sale of base he does not hold, in each).
/// The first page of one row is the first market's and says there is more;
/// the page after its cursor is the second market's and says there is no
/// more; the page after that is empty. Alice, who owes nothing, has no row.
/// (Planted: the page after a cursor begins at the cursor's own row.)
#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_persons_positions_are_read_a_page_at_a_time(chain: Chain) -> Result<(), Error> {
    let (mut b, alice, bob, base, quote) = world(chain);
    let other = b.token(4, true);
    b.fund(alice, other, 2_000_000_000);
    let first = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let second = b
        .create_market(alice, other, quote, 1_000_000_000, 50_000_000_000, 1000)
        .id() as u32;
    assert!(first < second);
    b.set_open(EX, 3).ok();
    for market in [first, second] {
        let moved = b.ex(bob).toMargin(market, quote, 500_000_000).trace;
        assert_eq!(moved.error_text(), None);
        let sold = b.take(bob, market, 1, 1, 1_000_000, ratio(1, u64::MAX), 0);
        assert_eq!(sold.refused, None);
        assert!(sold.u64("borrowed") > 0);
    }
    b.chain.start_block();
    let page = |who: AccountNumber, arguments: &str| {
        let query = format!(
            "{{ me(user: \"{who}\") {{ margin({arguments}) {{ edges {{ cursor node {{ market token }} }} pageInfo {{ hasNextPage endCursor }} }} }} }}"
        );
        super::queries::ask(&b.chain, Some(who), &query).unwrap()["me"]["margin"].clone()
    };
    let one = page(bob, "first: 1");
    assert_eq!(
        one,
        serde_json::json!({ "edges": [{ "cursor": first.to_string(), "node": { "market": first, "token": base } }], "pageInfo": { "hasNextPage": true, "endCursor": first.to_string() } })
    );
    let two = page(bob, &format!("first: 1, after: \"{first}\""));
    assert_eq!(
        two,
        serde_json::json!({ "edges": [{ "cursor": second.to_string(), "node": { "market": second, "token": other } }], "pageInfo": { "hasNextPage": false, "endCursor": second.to_string() } })
    );
    let three = page(bob, &format!("first: 1, after: \"{second}\""));
    assert_eq!(three["edges"], serde_json::json!([]));
    assert_eq!(page(alice, "first: 100")["edges"], serde_json::json!([]));
    Ok(())
}

/// THE POSITIONS' SECOND KEY: (market, token owed, step, round, how many of
/// its group's covers the row has seen, account). The collection reads a
/// group's members by it, one row at a time. Three people owe the same
/// token in one market, each with less collateral than the one before, and
/// so each on a lower step; and they borrow in the order of their account
/// numbers, lowest first, so that the order of the key is the REVERSE of
/// the order of the accounts. Read by the second key, the market's rows
/// are those three, once each, lowest step first; and another market's row
/// is not among them. (The market read is one whose number is not the
/// number of the token owed: a key without the market in it lists nothing
/// under the market's number. Planted, each alone, in the positions'
/// second key: the step is left out; the market is left out.)
#[psibase::test_case(packages("Tokens", "Ex"))]
fn the_positions_second_key_lists_a_market_by_group(chain: Chain) -> Result<(), Error> {
    use crate::tables::{PositionRow, PositionTable};
    let (mut b, alice, bob, base, quote) = world(chain);
    let carol = b.account("carol");
    b.fund(carol, quote, 100_000_000_000);
    let other = b.token(4, true);
    b.fund(alice, other, 2_000_000_000);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    let second = b
        .create_market(alice, other, quote, 1_000_000_000, 50_000_000_000, 1000)
        .id() as u32;
    assert!(market < second);
    b.set_open(EX, 3).ok();
    let borrow = |b: &mut Bench, who: AccountNumber, market: u32, collateral: u64| {
        let moved = b.ex(who).toMargin(market, quote, collateral).trace;
        assert_eq!(moved.error_text(), None);
        let sold = b.take(who, market, 1, 1, 1_000_000, ratio(1, u64::MAX), 0);
        assert_eq!(sold.refused, None);
        assert!(sold.u64("borrowed") > 0);
    };
    // By account number, lowest first: the lowest puts in the most.
    let mut people = [alice, bob, carol];
    people.sort_by_key(|a| a.value);
    for (who, collateral) in people.iter().zip([80_000_000u64, 55_000_000, 35_000_000]) {
        borrow(&mut b, *who, second, collateral);
    }
    // The lowest account number owes in the first market too.
    borrow(&mut b, people[0], market, 80_000_000);
    b.chain.start_block();
    let table = b.chain.open::<PositionRow, PositionTable>();
    let own = |who: AccountNumber| {
        table
            .get_index_pk()
            .get(&(who, second))
            .expect("a position")
    };
    let steps: Vec<i32> = people.iter().map(|a| own(*a).step).collect();
    assert!(
        steps[0] > steps[1] && steps[1] > steps[2],
        "three steps, each lower than the one before: {steps:?}"
    );
    let market = second;
    assert_ne!(
        own(people[0]).token,
        market,
        "the token owed and the market: two numbers"
    );
    type Key = (u32, u32, i32, u32, u32, AccountNumber);
    let (least, most) = (AccountNumber::new(0), AccountNumber::new(u64::MAX));
    let listed: Vec<(AccountNumber, u32, i32)> = table
        .get_index::<Key>(1)
        .range(
            (market, 0, i32::MIN, 0, 0, least)
                ..=(market, u32::MAX, i32::MAX, u32::MAX, u32::MAX, most),
        )
        .map(|p| (p.account, p.market, p.step))
        .collect();
    assert_eq!(
        listed,
        [
            (people[2], market, steps[2]),
            (people[1], market, steps[1]),
            (people[0], market, steps[0])
        ]
    );
    Ok(())
}

/// NO STEP IS FREE: HE JOINS THE NEAREST GROUP HIS COLLATERAL REACHES. The
/// market allows two steps in use for a token. Two people owe base, the
/// one with more collateral on the higher step. A third borrows with more
/// collateral than either: the ladder would put him on a step of his own
/// above both, and none is free. Both groups count less collateral than
/// he has; he joins the one that counts the MOST of it, which is the
/// higher. The steps in use stay two. (Planted, each alone: he joins the
/// group that counts the least; the limit of steps is not held.)
#[psibase::test_case(packages("Tokens", "Ex"))]
fn filing_with_no_step_free_joins_the_nearest_group_reached(chain: Chain) -> Result<(), Error> {
    use crate::tables::{PositionRow, PositionTable};
    let (mut b, alice, bob, base, quote) = world(chain);
    let carol = b.account("carol");
    b.fund(carol, quote, 100_000_000_000);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    b.set_open(EX, 3).ok();
    let mut figures = b.params(market).expect("the market's figures");
    figures.stepsMax = 2;
    b.set_params(EX, market, figures).ok();
    let borrow = |b: &mut Bench, who: AccountNumber, collateral: u64| {
        let moved = b.ex(who).toMargin(market, quote, collateral).trace;
        assert_eq!(moved.error_text(), None);
        let sold = b.take(who, market, 1, 1, 1_000_000, ratio(1, u64::MAX), 0);
        assert_eq!(sold.refused, None);
        assert!(sold.u64("borrowed") > 0);
    };
    borrow(&mut b, alice, 80_000_000);
    borrow(&mut b, bob, 55_000_000);
    borrow(&mut b, carol, 100_000_000);
    b.chain.start_block();
    let table = b.chain.open::<PositionRow, PositionTable>();
    let step = |who: AccountNumber| {
        let row = table.get_index_pk().get(&(who, market));
        row.expect("a position").step
    };
    assert!(
        step(alice) > step(bob),
        "two steps in use, the first the higher"
    );
    assert_eq!(step(carol), step(alice), "the third joins the higher group");
    assert_eq!(b.debt(market, base).expect("the debt row").steps, 2);
    Ok(())
}

/// WHAT A FILED POSITION'S ROW SAYS OF ITS COLLATERAL: `held` is what its
/// group counts of its margin row: the collateral counted for its units
/// and for the allowance of debt (`extra` units) at the step's figure, and
/// the atoms set aside that no test counts (`allow`, the market's
/// `roundingAtoms`). The step's row holds the same for its one member.
/// (Planted: what the group counts forgets the atoms set aside.)
#[psibase::test_case(packages("Tokens", "Ex"))]
fn filing_writes_what_the_group_counts_with_the_atoms_set_aside(chain: Chain) -> Result<(), Error> {
    use crate::tables::{PositionRow, PositionTable, StepRow, StepTable};
    use ex_model::margin::{counted, rung};
    let (mut b, alice, _bob, base, quote) = world(chain);
    let market = b
        .create_market(alice, base, quote, 1_000_000_000, 100_000_000_000, 1000)
        .id() as u32;
    b.set_open(EX, 3).ok();
    let moved = b.ex(alice).toMargin(market, quote, 80_000_000).trace;
    assert_eq!(moved.error_text(), None);
    let sold = b.take(alice, market, 1, 1, 1_000_000, ratio(1, u64::MAX), 0);
    assert_eq!(sold.refused, None);
    b.chain.start_block();
    let figures = b.params(market).expect("the market's figures");
    let positions = b.chain.open::<PositionRow, PositionTable>();
    let p = positions.get_index_pk().get(&(alice, market));
    let p = p.expect("a position");
    assert!(
        figures.roundingAtoms > 0 && p.extra > 0,
        "an allowance is in force"
    );
    assert_eq!(p.allow, figures.roundingAtoms as u64);
    let figure = rung(p.step, ex_model::Faults::NONE);
    let counts = counted(p.units + p.extra, figure).expect("a count");
    assert_eq!(p.held, counts + p.allow);
    let steps = b.chain.open::<StepRow, StepTable>();
    let key = (market, base, crate::margin::step_key(p.step));
    let st = steps.get_index_pk().get(&key).expect("the step's row");
    assert_eq!(
        (st.members, st.units, st.locked, st.held, st.extra, st.allow),
        (1, p.units, p.held, p.held, p.extra, p.allow)
    );
    Ok(())
}

/// WHERE A MOVE WENT is the margin account or the exchange balance, under
/// the numbers they always had. No other number names a destination: the 3
/// that once said "to the wallet" is read as any number nobody knows.
#[test]
fn a_lines_destination_is_margin_or_spot_and_no_other_number() {
    use crate::index::{to, To};
    assert_eq!(
        [to(0), to(1), to(2), to(3), to(9)],
        [None, Some(To::Margin), Some(To::Spot), None, None]
    );
}
