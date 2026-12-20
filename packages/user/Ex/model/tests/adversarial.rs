//! The adversarial families as scripted vectors: what the attacker must not
//! achieve, stated as properties over what the MODEL answers now. The
//! bounds are typed or computed here from the inputs, never read from an
//! `expect`.

mod common;
use common::{num, refused, result, row, run, state, transfers};
use ex_model::Address;
use serde_json::Value;

/// What `who`'s spot row gained (+) or lost (-) of `token` in those steps.
fn net(v: &Value, steps: std::ops::RangeInclusive<usize>, who: &str, token: u64) -> i128 {
    let spot = format!("ex.{who}.16.0");
    let mut n = 0i128;
    for i in steps {
        if v["steps"][i]["expect"]["refused"].is_null() {
            for (from, to, t, amount) in transfers(v, i) {
                let amount: i128 = amount.parse().unwrap();
                if t == token && from == spot {
                    n -= amount;
                }
                if t == token && to == spot {
                    n += amount;
                }
            }
        }
    }
    n
}

fn steps(v: &Value) -> usize {
    v["steps"].as_array().unwrap().len()
}

/// S1 over EVERY vector of the set: no transfer leaves a spot row in an
/// action its beneficiary did not send.
#[test]
fn no_vector_debits_a_spot_row_for_a_stranger() {
    let mut debits = 0;
    for (name, _) in common::all() {
        let v = run(&name);
        for i in 0..steps(&v) {
            if !v["steps"][i]["expect"]["refused"].is_null()
                || v["steps"][i]["action"]
                    .as_str()
                    .unwrap()
                    .starts_with("tokens.")
            {
                continue;
            }
            let sender = v["steps"][i]["sender"].as_str().unwrap();
            for (from, ..) in transfers(&v, i) {
                let a = Address::parse(&from).unwrap();
                if a.is_spot() {
                    debits += 1;
                    assert_eq!(
                        a.beneficiary, sender,
                        "{name} step {i}: {from} debited in an action of {sender}"
                    );
                }
            }
        }
    }
    assert!(debits > 300, "only {debits} spot debits were looked at");
}

/// adv-first: the first entrant cannot take from the second.
#[test]
fn first_entrant_inflation() {
    let v = run("adv-first-inflation");
    // A gift to the pool's row is refused by Tokens (the row takes no deposits).
    assert_eq!(refused(&v, 1), "NoDeposits");
    assert_eq!(row(&v, "mallory.mallory.0.0", 1), "1000000");
    // With the figures he saw, victor is protected.
    assert_eq!(refused(&v, 42), "too few shares");
    // Without: he leaves at once and gets back what was paid in for him,
    // less the rounding of an entry and an exit (two atoms a token at most).
    let r = result(&v, 43);
    let paid = [
        num(&r["paidIn"]["base"]) as i128,
        num(&r["paidIn"]["quote"]) as i128,
    ];
    let out = [net(&v, 44..=44, "victor", 1), net(&v, 44..=44, "victor", 2)];
    for i in 0..2 {
        assert!(
            out[i] <= paid[i] && out[i] >= paid[i] - 2,
            "token {}: paid in {}, out {}",
            i + 1,
            paid[i],
            out[i]
        );
    }
    // All he lost is the conversion he asked for (its fee with it) and
    // that rounding. His holding had base in excess of the swollen share's
    // proportion: the pool took the 4,095 base it pays for, at the fee.
    let fee = num(&r["fee"]) as i128;
    let sold = num(&r["sold"]["base"]) as i128;
    assert_eq!((sold, fee), (4_095, 455));
    assert_eq!(
        net(&v, 43..=44, "victor", 1),
        -(sold + fee) - (paid[0] - out[0])
    );
    assert_eq!(
        net(&v, 43..=44, "victor", 2),
        num(&r["bought"]["quote"]) as i128 - (paid[1] - out[1])
    );
    // His shares were minted whole, 22 of them, beside the ONE share that
    // was all the pool (N6: one atom of the base is a pool).
    assert_eq!(num(&result(&v, 43)["shares"]), 22);
    assert_eq!(row(&v, "ex.victor.16.0", 3), "0");
    // Mallory's share did not grow, and nothing came to her in his actions.
    assert_eq!(row(&v, "ex.mallory.16.0", 3), "1");
    assert_eq!(
        (
            net(&v, 42..=44, "mallory", 1),
            net(&v, 42..=44, "mallory", 2)
        ),
        (0, 0)
    );
}

/// adv-dust: minimum orders on every next grid position only shorten a
/// take; they never make it fail or fill past a price.
#[test]
fn minimum_orders_on_every_position() {
    let v = run("adv-dust-minimum-orders");
    let first = result(&v, 42);
    assert_eq!(num(&first["levels"]), 32);
    assert_eq!(num(&result(&v, 43)["levels"]), 8);
    // The first 32 levels are paid ceil(13 * m / 8) each, at their own prices.
    let paid: u128 = (801..833u128).map(|m| (13 * m + 7) / 8).sum();
    let to_paid: Vec<_> = transfers(&v, 42)
        .into_iter()
        .filter(|t| t.1 == "ex.ex.22.1")
        .collect();
    assert_eq!(to_paid.len(), 1);
    assert_eq!(to_paid[0].3, paid.to_string());
    assert_eq!(
        transfers(&v, 42)
            .iter()
            .filter(|t| t.0.starts_with("ex.ex.19.") && t.3 == "13")
            .count(),
        32
    );
    assert_eq!(transfers(&v, 42).len(), 32 + 3);
    // The pool's part stopped at the price of the last level reached
    // (832/8 = 104), not at the taker's limit of 112.5.
    let (base, quote) = (num(&first["base"]), num(&first["quote"]));
    assert!(
        quote * 8 <= base * 832 && quote * 8 > base * 801,
        "average {quote} / {base}"
    );
    // The second take goes on from there and is never past its limit.
    let second = result(&v, 43);
    assert!(num(&second["quote"]) * 8 <= num(&second["base"]) * 900);
    assert!(num(&second["quote"]) * 8 > num(&second["base"]) * 832);
    // Mallory sold 40 * 13 atoms and can claim no more than her prices
    // (rounded up once a level); she has not been paid a thing yet.
    assert_eq!(net(&v, 42..=44, "mallory", 2), 0);
    let all: u128 = (801..841u128).map(|m| (13 * m + 7) / 8).sum();
    let audit = &v["final"]["queries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["query"].as_str().unwrap().contains("audit"))
        .unwrap()["answer"]["public"]["audit"];
    assert_eq!(num(&audit["held"]["quote"]), all);
}

/// adv-rounding: every rounding is against the one who trades.
#[test]
fn rounding_extraction() {
    let v = run("adv-rounding-small-trades");
    // 60 round trips: buy d, sell d.
    for pair in 0..60 {
        let (buy, sell) = (1 + 2 * pair, 2 + 2 * pair);
        let base = net(&v, buy..=sell, "mallory", 1);
        let quote = net(&v, buy..=sell, "mallory", 2);
        assert!(
            base <= 0 && quote < 0,
            "round trip {pair}: base {base}, quote {quote}"
        );
    }
    // Entering and leaving with dust: never more out than in.
    for pair in 0..5 {
        let (enter, exit) = (121 + 2 * pair, 122 + 2 * pair);
        assert_eq!(v["steps"][enter]["action"], "enterPool");
        assert!(net(&v, enter..=exit, "mallory", 1) < 0 && net(&v, enter..=exit, "mallory", 2) < 0);
    }
    // In all: she has less of both tokens, counting her shares at the pool's rows.
    let n = |a: &str, t: u64| row(&v, a, t).parse::<u128>().unwrap();
    let (shares, total) = (n("ex.mallory.16.0", 3), 1_000_000_020u128);
    assert_eq!(shares, 20);
    assert!(n("ex.mallory.16.0", 1) + shares * n("ex.ex.18.1", 1) / total < 1_000_000);
    assert!(n("ex.mallory.16.0", 2) + shares * n("ex.ex.18.1", 2) / total < 100_000_000);
    // What she lost is in the pool: the rows grew by exactly that.
    assert_eq!(
        n("ex.ex.18.1", 1) - 1_000_000_000,
        1_000_000 - n("ex.mallory.16.0", 1)
    );
    assert_eq!(
        n("ex.ex.18.1", 2) - 100_000_000_000,
        100_000_000 - n("ex.mallory.16.0", 2)
    );
}

/// adv-sandwich: `atLeast` stops it; without it the loss is bounded by the
/// pool's move, and is reported.
#[test]
fn single_token_entry_sandwich() {
    let v = run("adv-sandwich-entry");
    let clean = num(&result(&v, 2)["shares"]);
    assert_eq!(clean, 4_985_063);
    assert_eq!(refused(&v, 4), "too few shares");
    let got = num(&result(&v, 5)["shares"]);
    assert!(got < clean);
    // The front-run sold 50,000,000 base (and its fee of 50,000 to the pot):
    // the price fell from 100 to Y / X.
    let front = result(&v, 3);
    let x = 1_000_000_000 + num(&front["base"]);
    let y = 100_000_000_000 - num(&front["quote"]);
    assert_eq!((x, y), (1_050_000_000, 95_238_095_239));
    // Shares lost are fewer, in proportion, than the price moved.
    assert!(got * 100 * x >= clean * y, "{got} of {clean}");
    println!(
        "adv-sandwich: {got} shares instead of {clean} ({} ppm fewer); the price moved {} ppm",
        (clean - got) * 1_000_000 / clean,
        (100 * x - y) * 1_000_000 / (100 * x)
    );
    // And the victim never gets fewer than `atLeast` when it is set: a
    // bound just met is accepted.
    let m = state("adv-sandwich-entry", 4);
    let enter = |at_least| ex_model::Action::EnterPool {
        market: 1,
        base: 10_000_000,
        quote: 0,
        at_least,
    };
    assert!(m.step(2000, "victor", &enter(got as u64)).is_ok());
    assert_eq!(
        m.step(2000, "victor", &enter(got as u64 + 1)).unwrap_err(),
        "too few shares"
    );
}

/// adv-fee: entering with one token and leaving at once is not a cheaper
/// trade than a take.
#[test]
fn fee_evasion_by_entering_and_leaving() {
    let v = run("adv-fee-enter-exit");
    let r = result(&v, 2);
    let sold = num(&r["sold"]["base"]);
    assert_eq!(sold, 4_985_066);
    // The conversion paid the market's fee on what it sold, the part of what was handed over, rounded up.
    let fee = (sold * 1000 + 998_999) / 999_000;
    assert_eq!((num(&r["fee"]), fee), (4_991, 4_991));
    // The round trip: base given up is at least what a take selling `sold`
    // gives up (sold + fee), and the quote got is no more than that take's.
    let gave = -net(&v, 2..=3, "mallory", 1);
    let got = net(&v, 2..=3, "mallory", 2);
    assert!(gave >= (sold + fee) as i128, "gave {gave}");
    let take = result(&v, 4);
    assert_eq!(num(&take["base"]), sold);
    assert!(got <= num(&take["quote"]) as i128, "got {got}");
    assert_eq!(net(&v, 4..=4, "mallory", 2), num(&take["quote"]) as i128);
    assert_eq!(row(&v, "ex.mallory.16.0", 3), "4985065");
}

/// adv-claim: nobody is paid more than their share of what the level was
/// paid, whatever the order of claims, cancels and fills.
#[test]
fn claim_races() {
    let v = run("adv-claim-races");
    let n = steps(&v);
    let mut paid_in = 0u128; // by takers, into PAID
    let mut takes = 0u128;
    for i in 0..n {
        let e = &v["steps"][i]["expect"];
        if let Some(text) = e["refused"].as_str() {
            assert!(!text.starts_with("fault:"), "step {i}: {text}");
            continue;
        }
        for (from, to, token, amount) in transfers(&v, i) {
            let amount: u128 = amount.parse().unwrap();
            if to == "ex.ex.22.1" {
                assert_eq!(token, 2);
                paid_in += amount;
                takes += 1;
            }
            // Point 6, 3: nothing of what the takers paid goes to the pot.
            assert!(
                !(from == "ex.ex.22.1" && to == "ex.ex.18.1"),
                "step {i}: proceeds were swept to the pool"
            );
        }
    }
    assert_eq!(takes, 7);
    // Every order: within the rounding of its claims (down) and of the
    // takes (up) of its base sold at 100.125.
    let mut out = 0u128;
    for (who, sold, claims) in [
        ("bob", 1013u128, 7u128),
        ("carol", 2027 - 1525, 3),
        ("dave", 3041, 1),
    ] {
        let got = net(&v, 0..=n - 1, who, 2) as u128;
        let exact8 = sold * 801; // eighths of an atom
        assert!(got * 8 <= exact8 + takes * 8, "{who}: {got}");
        assert!(got * 8 + claims * 8 >= exact8, "{who}: {got}");
        out += got;
    }
    // Carol's cancel gave her back exactly what was not sold.
    assert_eq!(net(&v, 17..=17, "carol", 1), 1525);
    assert_eq!(net(&v, 17..=17, "carol", 2), 0);
    // Every atom the takers paid went to an order: bob's, alone in the generation at the end, is
    // paid all that is left of its `due`.
    assert_eq!(out, paid_in);
    // Rule 8's last line: each PAYMENT is rounded down once, so what the earlier payments left for
    // the last one is under an atom a payment (bob's own 6 before it, carol's 3, dave's 1): 38,410,
    // where his shares of what was paid in since his last payment came to 38,404.
    assert_eq!(
        transfers(&v, n - 2),
        vec![(
            "ex.ex.22.1".to_string(),
            "ex.bob.16.0".to_string(),
            2,
            "38410".to_string()
        )]
    );
    assert_eq!(row(&v, "ex.ex.22.1", 2), "0");
    // A second claim, and a claim after the order is gone.
    assert_eq!(refused(&v, 7), "nothing done");
    assert_eq!(refused(&v, 18), "no order");
    assert_eq!(refused(&v, 33), "no order");
}

/// adv-spot: nothing a stranger sends moves bob's rows.
#[test]
fn a_stranger_cannot_reach_a_spot_row() {
    let v = run("adv-spot-not-beneficiary");
    assert_eq!(
        [refused(&v, 4), refused(&v, 5), refused(&v, 6)],
        ["not owner", "not owner", "nothing done"]
    );
    for i in 7..steps(&v) {
        assert_eq!(v["steps"][i]["action"], "tokens.transfer");
        assert!(
            !v["steps"][i]["expect"]["refused"].is_null(),
            "step {i} was accepted"
        );
    }
    let (before, after) = (
        state("adv-spot-not-beneficiary", 4),
        state("adv-spot-not-beneficiary", steps(&v)),
    );
    assert!(
        before == after,
        "mallory's fourteen attempts changed something"
    );
    assert_eq!(after.ledger.balance(&Address::wallet("mallory"), 2), 1000);
}

/// adv-time: an action does no work for orders it neither trades with nor
/// names, whatever their number or age.
#[test]
fn a_crowd_of_old_orders_costs_others_nothing() {
    let (alone, crowd) = (run("adv-time-alone"), run("adv-time-crowd"));
    let shift = steps(&crowd) - 8 - steps(&alone);
    assert_eq!(shift, 80, "two orders each of forty strangers");
    // The take, bob's claim and bob's two cancels.
    for i in 4..8 {
        let (a, c) = (&alone["steps"][i], &crowd["steps"][i + shift]);
        assert_eq!((&a["sender"], &a["action"]), (&c["sender"], &c["action"]));
        assert_eq!(
            transfers(&alone, i),
            transfers(&crowd, i + shift),
            "step {i}"
        );
        assert!(!transfers(&alone, i).is_empty());
        assert_eq!(a["expect"]["result"], c["expect"]["result"]);
        assert_eq!(
            a["expect"]["events"].as_array().unwrap().len(),
            c["expect"]["events"].as_array().unwrap().len()
        );
    }
    // Twenty years lie between the placing and the take.
    let time = |i: usize| crowd["steps"][i]["time"].as_u64().unwrap();
    assert_eq!(time(4 + shift) - time(3 + shift), 20 * 31_536_000);
    assert_eq!(time(2), time(81));
    // Eight of the crowd cancel in one block: each pays for their own two
    // orders, in their own action.
    for i in steps(&crowd) - 8..steps(&crowd) {
        let who = crowd["steps"][i]["sender"].as_str().unwrap();
        assert_eq!(time(i), time(4 + shift));
        // (19 Dec: `cancelAll` answers how many it cancelled and whether more remain.)
        assert_eq!(
            result(&crowd, i),
            &serde_json::json!({ "cancelled": 2, "more": false })
        );
        let moved = transfers(&crowd, i);
        assert_eq!(moved.len(), 2);
        assert!(moved
            .iter()
            .all(|t| t.1 == format!("ex.{who}.16.0") && t.0.starts_with("ex.ex.19.")));
    }
    // The others' orders rest on, untouched.
    let m = state("adv-time-crowd", steps(&crowd));
    assert_eq!(m.orders.len(), 2 * 32);
}
