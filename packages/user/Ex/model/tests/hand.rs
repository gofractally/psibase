//! Figures worked out by hand (and again by an independent script outside
//! the crate) against what the MODEL answers now. Every number here is
//! typed, none is read from an `expect`: a fault planted in the model's
//! arithmetic turns these red whatever the vector files say.

mod common;
use common::{num, refused, result, row, run, state, t, transfers};
use ex_model::check::{check_invariants, check_state};
use ex_model::fault::{Fault, Faults};
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::{Address, Event, Pair, Ratio};
use serde_json::Value;

fn pool(v: &Value) -> [u128; 5] {
    let p = &v["final"]["queries"][0]["answer"]["public"]["market"]["pool"];
    ["base", "quote", "feeBase", "feeQuote", "shares"].map(|k| num(&p[k]))
}

/// actions.md section 4 (TS 3, A1): 1,000,000,000 / 100,000,000,000 at
/// 1,000 ppm, a buy up to 100.125.
#[test]
fn the_pinned_pool_leg() {
    let v = run("pool-leg-pinned");
    let r = result(&v, 1);
    assert_eq!(
        [
            num(&r["base"]),
            num(&r["quote"]),
            num(&r["fee"]),
            num(&r["levels"])
        ],
        [624_414, 62_480_414, 62_481, 0]
    );
    assert_eq!(
        transfers(&v, 1),
        vec![
            t("ex.bob.16.0", "ex.ex.18.1", 2, "62542895"),
            t("ex.ex.18.1", "ex.bob.16.0", 1, "624414")
        ]
    );
    // `atLeast` above what the limit lets through: the whole take is refused.
    assert_eq!(refused(&v, 2), "filled too little");
    assert_eq!(
        pool(&v),
        [999_375_586, 100_062_480_414, 0, 62_481, 1_000_000_000]
    );
    assert_eq!(row(&v, "ex.ex.18.1", 2), "100062542895");
}

/// Design 1.10 recomputed WITH the fee pot: pool 1,000,000,000 /
/// 2,000,000,000, 1,000 ppm, 100,000,000 base entered alone.
/// d = 48,784,455 sold, fee 48,785 to the pot BEFORE the shares are
/// counted, 93,030,469 quote bought, 48,784,454 shares.
#[test]
fn the_single_token_entry_worked_example() {
    let v = run("enter-worked-example");
    let r = result(&v, 1);
    assert_eq!(num(&r["shares"]), 48_784_454);
    assert_eq!(
        [
            num(&r["sold"]["base"]),
            num(&r["bought"]["quote"]),
            num(&r["fee"])
        ],
        [48_784_455, 93_030_469, 48_785]
    );
    assert_eq!(
        [num(&r["paidIn"]["base"]), num(&r["paidIn"]["quote"])],
        [51_166_758, 93_030_468]
    );
    assert_eq!(
        [num(&r["returned"]["base"]), num(&r["returned"]["quote"])],
        [2, 1]
    );
    // 100,000,000 = 48,784,455 sold + 48,785 fee + 51,166,758 paid in + 2 returned.
    assert_eq!(48_784_455u64 + 48_785 + 51_166_758 + 2, 100_000_000);
    assert_eq!(
        pool(&v),
        [1_099_948_833, 1_999_999_999, 51_165, 0, 1_048_784_454]
    );
    assert_eq!(row(&v, "ex.ex.18.1", 1), "1099999998");
    assert_eq!(row(&v, "ex.ex.18.1", 2), "1999999999");
    assert_eq!(row(&v, "ex.bob.16.0", 3), "48784454");
    // One debit of his spot row (the net), the quote atom back, the shares.
    assert_eq!(
        transfers(&v, 1),
        vec![
            t("ex.bob.16.0", "ex.ex.18.1", 1, "99999998"),
            t("ex.ex.18.1", "ex.bob.16.0", 2, "1"),
            t("ex.ex.0.0", "ex.bob.16.0", 3, "48784454")
        ]
    );
}

/// A buy across asks of 1,001 at 100.125, 2,003 at 100.25 and 3,001 at
/// 100.375: L + 3 = 6 transfers, each level paid ceil(d * m / 8).
#[test]
fn a_take_crossing_three_levels() {
    let v = run("take-level-three");
    let r = result(&v, 4);
    let levels = 100_226 + 200_801 + 301_226; // ceil(100225.125), ceil(200800.75), ceil(301225.375)
    assert_eq!(levels, 602_253);
    assert_eq!(
        [
            num(&r["base"]),
            num(&r["quote"]),
            num(&r["fee"]),
            num(&r["levels"])
        ],
        [1_869_742 + 6_005, 187_324_450 + levels, 187_930, 3]
    );
    assert_eq!(
        transfers(&v, 4),
        vec![
            t("ex.ex.19.4315743009", "ex.carol.16.0", 1, "1001"),
            t("ex.ex.19.4315743010", "ex.carol.16.0", 1, "2003"),
            t("ex.ex.19.4315743011", "ex.carol.16.0", 1, "3001"),
            t("ex.carol.16.0", "ex.ex.22.1", 2, "602253"),
            t("ex.carol.16.0", "ex.ex.18.1", 2, "187512380"), // 187,324,450 + all fees 187,930
            t("ex.ex.18.1", "ex.carol.16.0", 1, "1869742"),
        ]
    );
    // Each order is paid floor of its share; the atom of rounding of each
    // closed generation goes to the pot (E5).
    for (step, paid) in [(5, "100225"), (6, "200800"), (7, "301225")] {
        assert_eq!(
            transfers(&v, step),
            vec![
                t("ex.ex.22.1", "ex.bob.16.0", 2, paid),
                t("ex.ex.22.1", "ex.ex.18.1", 2, "1")
            ]
        );
    }
    assert_eq!(
        pool(&v),
        [998_130_258, 100_187_324_450, 0, 187_933, 1_000_000_000]
    );
    assert_eq!(row(&v, "ex.ex.22.1", 2), "0");
}

/// A remainder rests BACK from a typed price between two grid prices:
/// a buy at 100.35 rests at 100.25 (802/8), a sell at 99.65 at 99.75 (798/8).
#[test]
fn a_remainder_rests_back() {
    let v = run("rest-back");
    let r = result(&v, 1);
    assert_eq!(
        [num(&r["base"]), num(&r["quote"]), num(&r["fee"])],
        [1_745_419, 174_847_082, 174_848]
    );
    assert_eq!(
        (r["restsAt"]["m"].as_u64(), r["restsAt"]["x"].as_i64()),
        (Some(802), Some(-3))
    );
    assert_eq!(
        [num(&r["rested"]), num(&r["returned"]), num(&r["order"])],
        [254_581, 0, 1]
    );
    // 254,581 base at 100.25 = 25,521,745.25: the bid holds the quote rounded up.
    assert_eq!(
        transfers(&v, 1)[2],
        t("ex.bob.16.0", "ex.ex.19.4298965794", 2, "25521746")
    );
    let r = result(&v, 2);
    assert_eq!(
        (r["restsAt"]["m"].as_u64(), r["restsAt"]["x"].as_i64()),
        (Some(798), Some(-3))
    );
    assert_eq!(
        [
            num(&r["base"]),
            num(&r["quote"]),
            num(&r["fee"]),
            num(&r["rested"])
        ],
        [3_754_607, 375_522_200, 3_756, 245_393]
    );
    // The seller receives the bid's quote rounded DOWN; the atom stays in the level's row.
    assert_eq!(
        transfers(&v, 2)[0],
        t("ex.ex.19.4298965794", "ex.carol.16.0", 2, "25521745")
    );
    assert_eq!(
        transfers(&v, 2)[4],
        t("ex.carol.16.0", "ex.ex.19.4315743006", 1, "245393")
    );
}

/// 13 atoms is the least order at 100.125 with precision 4 (N5); a
/// remainder of 12 is returned, not rested.
#[test]
fn a_remainder_under_one_grid_position_is_returned() {
    let v = run("rest-under-minimum");
    let r = result(&v, 1);
    assert_eq!(
        [
            num(&r["base"]),
            num(&r["rested"]),
            num(&r["returned"]),
            num(&r["order"])
        ],
        [624_414, 0, 12, 0]
    );
    assert!(r["restsAt"].is_null());
    assert_eq!(transfers(&v, 1).len(), 2);
    assert_eq!(refused(&v, 2), "order too small");
    assert_eq!(num(&result(&v, 3)["rested"]), 13);
}

/// max_levels = 2: two levels cross, the pool leg up to the second, and the
/// rest comes back although more was wanted and funded.
#[test]
fn the_level_limit_returns_what_is_unfilled() {
    let v = run("rest-limit-by-count");
    let r = result(&v, 3);
    assert_eq!(
        [num(&r["base"]), num(&r["quote"]), num(&r["fee"])],
        [1_249_661, 125_122_336, 125_125]
    );
    assert_eq!(
        [num(&r["rested"]), num(&r["returned"]), num(&r["order"])],
        [0, 1_750_339, 0]
    );
    let v = run("take-limit-stops");
    assert_eq!(refused(&v, 6), "filled too little");
    assert_eq!(num(&result(&v, 7)["levels"]), 3);
    assert_eq!(num(&result(&v, 8)["levels"]), 2);
    assert_eq!(refused(&v, 9), "nothing done");
}

/// TS section 3: 300,000 at 100.125, 200,000 taken: the level is paid
/// 20,025,000 and acc is 20,025,000 * 2^64 / 300,000 rounded down; a
/// joiner of 50,000 gets 150,000 shares.
#[test]
fn the_pinned_level_figures() {
    let m = state("place-join-pinned", 4);
    let level = &m.levels[&(1, 1, ex_model::Price { m: 801, x: -3 }.rank())];
    let g = &level.gens[&0];
    assert_eq!((g.r, g.s, g.due), (150_000, 450_000, 20_025_000));
    assert_eq!(g.acc, 1_231_320_166_920_112_570_368);
    assert_eq!(m.orders[&2].s, 150_000);
    assert_eq!(m.orders[&2].acc0, g.acc);
    assert_eq!(m.order_figures(1), Some((100_000, Some(20_025_000))));
    assert_eq!(m.order_figures(2), Some((50_000, Some(0))));
    // The bid of 10,012 at 99.875: 999,949 quote held, 5,000 base bought for 499,375.
    let v = run("claim-bid-pinned");
    assert_eq!(
        transfers(&v, 1),
        vec![t("ex.bob.16.0", "ex.ex.19.4298965791", 2, "999949")]
    );
    assert_eq!(
        transfers(&v, 2)[0],
        t("ex.ex.19.4298965791", "ex.carol.16.0", 2, "499375")
    );
}

/// Rule 8, D 1.4: a claim never draws on another generation's proceeds.
/// The state cannot be reached by actions, so the generation's `due` is
/// lowered by hand and another's raised (the PAID row and I3 still agree).
#[test]
fn a_claim_cannot_exceed_its_generations_due() {
    let mut m = state("take-level-three", 5);
    let rank = |r: u16| ex_model::Price { m: r, x: -3 }.rank();
    assert_eq!(m.levels[&(1, 1, rank(801))].gens[&0].due, 100_226);
    m.levels
        .get_mut(&(1, 1, rank(801)))
        .unwrap()
        .gens
        .get_mut(&0)
        .unwrap()
        .due = 100_000;
    // List 13: generation numbers are the market's (801 has 0, 802 has 1).
    m.levels
        .get_mut(&(1, 1, rank(802)))
        .unwrap()
        .gens
        .get_mut(&1)
        .unwrap()
        .due += 226;
    assert_eq!(
        m.step(2000, "bob", &Action::Claim { order: 1 })
            .unwrap_err(),
        "fault: due"
    );
    assert_eq!(
        m.step(2000, "bob", &Action::Cancel { order: 1 })
            .unwrap_err(),
        "fault: due"
    );
    assert_eq!(
        m.step(2000, "bob", &Action::CancelAll { market: 1 })
            .unwrap_err(),
        "fault: due"
    );
    // The other orders are not held up by it.
    assert!(m.step(2000, "bob", &Action::Claim { order: 3 }).is_ok());
    // PLANTED: without the test the claim is paid from the other level's
    // proceeds, and the invariants say so.
    m.faults = Faults::one(Fault::DueCheckRemoved);
    let act = Action::Claim { order: 1 };
    let (next, out) = m
        .step(2000, "bob", &act)
        .expect("the fault lets it through");
    let trouble = check_invariants(&m, "bob", &act, &next, &out).unwrap_err();
    assert!(trouble.starts_with("I3"), "{trouble}");
}

/// E4: the PAID row is read after every action that touched it.
#[test]
fn the_paid_check_refuses_a_wrong_row() {
    let good = state("take-level-three", 4);
    let take = Action::Take {
        market: 1,
        mode: 0,
        side: 0,
        amount: 2_000_000,
        worst_price: Ratio {
            quote: 803,
            base: 8,
        },
        at_least: 0,
    };
    assert!(good.step(2000, "carol", &take).is_ok());
    let mut m = good.clone();
    m.markets.get_mut(&1).unwrap().unclaimed[1] = 5;
    assert_eq!(m.step(2000, "carol", &take).unwrap_err(), "fault: paid");
    // An atom too many in the row itself: the same.
    let mut m = good.clone();
    m.ledger.fund(&Address::paid(1), 2, 1, 0x21);
    assert_eq!(m.step(2000, "carol", &take).unwrap_err(), "fault: paid");
    assert!(check_state(&m).unwrap_err().starts_with("I3"));
}

/// The state check itself: each invariant reports a state bent by hand.
#[test]
fn the_invariants_report_a_bent_state() {
    let good = state("take-level-three", 5);
    check_state(&good).unwrap();
    let bent = |f: &dyn Fn(&mut ex_model::Model)| {
        let mut m = good.clone();
        f(&mut m);
        check_state(&m).unwrap_err()
    };
    let rank = ex_model::Price { m: 802, x: -3 }.rank();
    assert!(bent(&|m| m.markets.get_mut(&1).unwrap().fy -= 1).starts_with("I1"));
    assert!(bent(&|m| m.markets.get_mut(&1).unwrap().x += 1).starts_with("I1"));
    assert!(bent(&|m| m.ledger.fund(&Address::level(1, 1, rank), 1, 1, 0x01)).starts_with("I2"));
    assert!(bent(&|m| m
        .levels
        .get_mut(&(1, 1, rank))
        .unwrap()
        .gens
        .get_mut(&1)
        .unwrap()
        .due += 1)
    .starts_with("I3"));
    assert!(bent(&|m| m.markets.get_mut(&1).unwrap().unclaimed[1] -= 1).starts_with("I3"));
    assert!(bent(&|m| {
        m.ledger
            .rows
            .get_mut(&(Address::spot("alice"), 3))
            .unwrap()
            .amount -= 1;
        m.ledger
            .rows
            .get_mut(&(Address::issuer(), 3))
            .unwrap()
            .amount += 1;
    })
    .starts_with("I4"));
    assert!(bent(&|m| m.markets.get_mut(&1).unwrap().t += 1).starts_with("I5"));
    assert!(bent(&|m| {
        let mk = m.markets.get_mut(&1).unwrap();
        m.ledger
            .rows
            .get_mut(&(Address::pool(1), 1))
            .unwrap()
            .amount -= mk.x - 5;
        mk.x = 5;
    })
    .starts_with("I6"));
    assert!(bent(&|m| m
        .ledger
        .rows
        .get_mut(&(Address::spot("dave"), 1))
        .unwrap()
        .amount += 1)
    .starts_with("conservation"));
    assert!(bent(&|m| m.ledger.fund(
        &Address {
            trustee: "ex".into(),
            beneficiary: "ex".into(),
            kind: 21,
            tag: 1
        },
        1,
        0,
        0x21
    ))
    .starts_with("a row the model does not know"));
}

/// S1: the guard refuses a debit of another's spot row; without the guard
/// the step check reports it.
#[test]
fn the_spot_guard_and_its_check() {
    // The pool stands at 100.125 and bob's ask of 1,000 rests there.
    let mut m = state("timeless-long-rest", 4);
    let take = Action::Take {
        market: 1,
        mode: 0,
        side: 0,
        amount: 400,
        worst_price: Ratio {
            quote: 801,
            base: 8,
        },
        at_least: 400,
    };
    assert!(m.step(2000, "carol", &take).is_ok());
    m.faults = Faults::one(Fault::MakerSpotDebit);
    assert_eq!(m.step(2000, "carol", &take).unwrap_err(), "fault: spot");
    m.faults = m.faults.with(Fault::GuardS1Removed);
    let (next, out) = m.step(2000, "carol", &take).expect("no guard");
    let trouble = check_invariants(&m, "carol", &take, &next, &out).unwrap_err();
    assert!(trouble.starts_with("S1: ex.bob.16.0"), "{trouble}");
}

/// I1: a fee that is in the pool's row but in no figure is reported.
#[test]
fn a_fee_outside_the_pot_is_reported() {
    let mut m = state("pool-leg-pinned", 1);
    m.faults = Faults::one(Fault::FeeNotInPot);
    let take = Action::Take {
        market: 1,
        mode: 0,
        side: 0,
        amount: 1_000_000,
        worst_price: Ratio {
            quote: 801,
            base: 8,
        },
        at_least: 0,
    };
    let (next, _) = m.step(2000, "bob", &take).unwrap();
    assert!(check_state(&next).unwrap_err().starts_with("I1"));
}

/// T0: the two `timeless-` vectors are the same steps a second and ten
/// years apart; with the times taken out, the files are equal.
#[test]
fn nothing_depends_on_the_time() {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(o) => {
                o.remove("time");
                if o.get("name").and_then(Value::as_str) == Some("traded") {
                    // (market, side, base, quote, fee, poolBase, levels, px, time, seq)
                    o["fields"].as_array_mut().unwrap().remove(8);
                }
                if o.get("name").and_then(Value::as_str) == Some("poolChanged") {
                    // (market, X, Y, T, FX, FY, time): the block's time, as `traded.time` (list (11)).
                    o["fields"].as_array_mut().unwrap().remove(6);
                }
                o.values_mut().for_each(strip);
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let (mut a, mut b) = (
        run("timeless-a-second-apart"),
        run("timeless-ten-years-apart"),
    );
    let times = |v: &Value| {
        v["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["time"].as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(times(&a)[12] - times(&a)[0], 12);
    assert_eq!(times(&b)[12] - times(&b)[0], 12 * 315_360_000);
    let traded = |v: &Value| {
        v["steps"][1]["expect"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == "traded")
            .unwrap()["fields"][8]
            .clone()
    };
    assert_eq!((num(&traded(&a)), num(&traded(&b))), (1001, 315_361_000));
    // The pool's event of the same block carries the same time.
    let pool = |v: &Value| {
        v["steps"][1]["expect"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == "poolChanged")
            .unwrap()["fields"][6]
            .clone()
    };
    assert_eq!(
        (pool(&a), pool(&b)),
        (serde_json::json!(1001), serde_json::json!(315_361_000u32))
    );
    for v in [&mut a, &mut b] {
        strip(v);
        v.as_object_mut().unwrap().remove("name");
        v.as_object_mut().unwrap().remove("note");
    }
    assert_eq!(ex_model::vector::difference(&a, &b, ""), None);
    assert!(
        a["steps"][5]["expect"]["transfers"]
            .as_array()
            .unwrap()
            .len()
            >= 4,
        "the steps trade"
    );
}

/// A market on a share token is a market like any other: the share token
/// of market 1 (token 3) is the base of market 2, and market 2's own share
/// token (4) the base of market 3.
#[test]
fn a_market_on_a_share_token() {
    let v = run("shares-market-on-share-token");
    assert_eq!(result(&v, 1), 2);
    // 5,000,000 shares wanted up to 205: 1,000,000 from the ask at 205 and
    // the pool's leg; the fee of 3,000 ppm.
    let r = result(&v, 3);
    assert_eq!(
        [
            num(&r["base"]),
            num(&r["quote"]),
            num(&r["fee"]),
            num(&r["levels"])
        ],
        [2_227_040, 453_456_663, 1_360_370, 1]
    );
    assert_eq!(205_000_000 + 248_456_663u64, 453_456_663);
    // Bob leaves market 1 with shares he bought on market 2.
    assert!(v["steps"][4]["expect"]["refused"].is_null());
    assert_eq!(
        transfers(&v, 4)[0],
        t("ex.bob.16.0", "ex.ex.0.0", 3, "1000000")
    );
    assert_eq!(result(&v, 6), 3);
    assert_eq!(row(&v, "ex.ex.18.3", 3), "1000000");
    assert_eq!(row(&v, "ex.alice.16.0", 5), "1000000");
    // The model has no special case to remove: with the planted one the vector differs.
    let m = state("shares-market-on-share-token", 8);
    assert_eq!(m.share_of(3), Some(1));
    assert_eq!(m.share_of(4), Some(2));
    assert_eq!(m.share_of(2), None);
}

/// Refusals change nothing, whatever the action: every refused step of
/// every vector leaves the state equal (the runner states it; here it is
/// held for the model's `step` directly).
#[test]
fn a_refused_action_changes_nothing() {
    let m = state("take-level-three", 5);
    let before = m.clone();
    let bad = [
        ("carol", Action::Claim { order: 1 }),
        ("bob", Action::Cancel { order: 99 }),
        (
            "erin",
            Action::Take {
                market: 1,
                mode: 0,
                side: 0,
                amount: 10,
                worst_price: Ratio {
                    quote: 900,
                    base: 8,
                },
                at_least: 0,
            },
        ),
        (
            "bob",
            Action::PlaceLimit(OrderInput {
                market: 1,
                mode: 0,
                side: 1,
                amount: 5,
                limit: Ratio {
                    quote: 900,
                    base: 8,
                },
                kind: 1,
            }),
        ),
        (
            "bob",
            Action::ExitPool {
                market: 1,
                shares: 1,
                at_least: Default::default(),
            },
        ),
        (
            "alice",
            Action::ExitPool {
                market: 1,
                shares: 1_000_000_000,
                at_least: Default::default(),
            },
        ),
    ];
    for (who, act) in bad {
        assert!(m.step(2000, who, &act).is_err(), "{act:?}");
        assert!(m == before);
    }
    // And an accepted one answers as typed.
    let (_, out) = m.step(2000, "bob", &Action::Claim { order: 2 }).unwrap();
    assert!(matches!(out.result, Answer::None));
}

/// Rule 4b on the pinned pool. After the pinned leg the pool's rows hold
/// 999,375,586 base and 100,062,480,414 + 62,481 (the pot) = 100,062,542,895
/// quote.
/// 1,000,000 base: 1,000,000 * 100,062,542,895 / 999,375,586 = 100,125,062.39,
/// so 100,125,063 (rounded down it is ...062; on the reserves alone, without
/// the pot, it is 100,125,000 exactly, the pinned price).
/// 100,000,000 quote: 100,000,000 * 999,375,586 / 100,062,542,895 =
/// 998,750.94, so 998,751 (without the pot: 998,752).
#[test]
fn the_read_in_proportion_on_the_pinned_pool() {
    let m = state("pool-leg-pinned", 2);
    assert_eq!(
        [
            m.ledger.balance(&Address::pool(1), 1),
            m.ledger.balance(&Address::pool(1), 2)
        ],
        [999_375_586, 100_062_542_895]
    );
    assert_eq!(m.in_proportion(1, 1, 1_000_000), Ok(100_125_063));
    assert_eq!(m.in_proportion(1, 2, 100_000_000), Ok(998_751));
    // One atom of the cheaper token asks for one atom of the dearer: the
    // least whole amount. One atom of the dearer: 100.125..., so 101.
    assert_eq!(m.in_proportion(1, 2, 1), Ok(1));
    assert_eq!(m.in_proportion(1, 1, 1), Ok(101));
    // The refusals, in their order.
    for (market, token, amount, text) in [
        (2, 1, 5, "no market"),
        (2, 9, 0, "no market"),
        (1, 3, 0, "not this market's token"),
        (1, 9, 5, "not this market's token"),
        (1, 1, 0, "zero amount"),
        (1, 2, 0, "zero amount"),
        (1, 1, u64::MAX, "overflow"),
    ] {
        assert_eq!(
            m.in_proportion(market, token, amount),
            Err(text.to_string()),
            "inProportion({market}, {token}, {amount})"
        );
    }
    // The end of the u64: 184,237,029,512,635,896 base is the most whose
    // answer fits (floor((2^64 - 1) * 999,375,586 / 100,062,542,895)); one
    // atom more is `overflow`. 2^64 - 1 quote is answered, rounded up.
    assert_eq!(
        m.in_proportion(1, 1, 184_237_029_512_635_896),
        Ok(18_446_744_073_709_551_564)
    );
    assert_eq!(
        m.in_proportion(1, 1, 184_237_029_512_635_897),
        Err("overflow".to_string())
    );
    assert_eq!(m.in_proportion(1, 2, u64::MAX), Ok(184_237_029_512_635_897));
    // As an action it is a read: the state is the same, nothing is sent or said.
    let (next, out) = m
        .step(
            2000,
            "erin",
            &Action::InProportion {
                market: 1,
                token: 1,
                amount: 1_000_000,
            },
        )
        .unwrap();
    assert!(next == m && out.transfers.is_empty() && out.events.is_empty());
    assert!(matches!(out.result, Answer::Amount(100_125_063)));
}

/// Rule 4b between atoms of very different worth (`proportion-far-apart`):
/// 4,000,000,000 base atoms and 90,000 quote atoms. One quote atom is
/// 44,444.4 base atoms: 44,445. One base atom is 0.0000225 quote atoms: 1.
/// With pots of 150,000 base and 7 quote after a buy of 100,000,000 (2,308
/// quote paid, fee 7) and a sale of 50,000,000 (1,168 quote received, fee
/// 150,000 base): rows 3,950,150,000 and 91,147; one quote atom is
/// 43,338.2: 43,339.
#[test]
fn the_read_in_proportion_far_apart() {
    let v = run("proportion-far-apart");
    assert_eq!([result(&v, 1), result(&v, 2)], ["1", "44445"]);
    let m = state("proportion-far-apart", 5);
    assert_eq!(
        [
            m.ledger.balance(&Address::pool(1), 1),
            m.ledger.balance(&Address::pool(1), 2)
        ],
        [3_950_150_000, 91_147]
    );
    assert_eq!([m.markets[&1].fx, m.markets[&1].fy], [150_000, 7]);
    assert_eq!([result(&v, 5), result(&v, 6)], ["1", "43339"]);
    // One atom of each is in proportion and buys no whole share: each row
    // is paid in two parts, each rounded up, and the pots hold something.
    assert_eq!(refused(&v, 7), "too few shares");
    // 7 quote atoms: 7 * 3,950,150,000 / 91,147 = 303,367.6: 303,368.
    assert_eq!(result(&v, 8), "303368");
    let r = result(&v, 9);
    assert_eq!(
        [
            num(&r["sold"]["base"]),
            num(&r["sold"]["quote"]),
            num(&r["bought"]["base"]),
            num(&r["bought"]["quote"]),
            num(&r["fee"]),
            num(&r["levels"])
        ],
        [0; 6]
    );
    // 263,331 shares of 4,000,000,000: 6 quote atoms of the reserve and 1
    // of the pot (7 * 263,331 / 4,000,000,000 rounded up); 260,040 + 10
    // base. What comes back, 43,318 base atoms, is under one quote atom's
    // worth (43,339).
    assert_eq!(
        [
            num(&r["shares"]),
            num(&r["paidIn"]["base"]),
            num(&r["paidIn"]["quote"]),
            num(&r["returned"]["base"]),
            num(&r["returned"]["quote"])
        ],
        [263_331, 260_050, 7, 43_318, 0]
    );
}

/// WHICH SIDE rule 4 finds in excess, seen on the real entry
/// (`proportion-at-a-level`, before its last four steps): the pool's rows
/// hold 1,002,628,090 base and 100,137,505,726 quote, and the best bid, 51
/// quote at 99.875, cannot buy an atom. Rule 4 closes such a bid exactly
/// when it finds BASE in excess, so the bid tells.
///
/// From the base side, 1,000,000: the answer is 99,875,026
/// (1,000,000 * 100,137,505,726 = 100,137,505,726,000,000 lies between
/// 99,875,025 and 99,875,026 times 1,002,628,090, that is
/// 100,137,505,554,452,250 and 100,137,506,557,080,340). With it base is
/// not in excess: the bid stays. With one atom less it is: the bid goes.
/// From the quote side, 100,000,000: the answer is 1,001,252
/// (100,262,809,000,000,000 between 1,001,251 and 1,001,252 times
/// 100,137,505,726). With it QUOTE is not in excess and base is over by
/// under an atom: the bid goes. With one atom less quote is in excess: the
/// bid stays. None of the four makes a leg.
#[test]
fn which_side_rule_4_finds_in_excess() {
    let m = state("proportion-at-a-level", 13);
    assert_eq!(
        [
            m.ledger.balance(&Address::pool(1), 1),
            m.ledger.balance(&Address::pool(1), 2)
        ],
        [1_002_628_090, 100_137_505_726]
    );
    assert_eq!(
        m.ledger.balance(
            &Address::level(1, 0, ex_model::Price { m: 799, x: -3 }.rank()),
            2
        ),
        51
    );
    assert_eq!(m.in_proportion(1, 1, 1_000_000), Ok(99_875_026));
    assert_eq!(m.in_proportion(1, 2, 100_000_000), Ok(1_001_252));
    for (base, quote, bid_closed) in [
        (1_000_000, 99_875_026, false),
        (1_000_000, 99_875_025, true),
        (1_001_252, 100_000_000, true),
        (1_001_251, 100_000_000, false),
    ] {
        let act = Action::EnterPool {
            market: 1,
            base,
            quote,
            at_least: 0,
        };
        let (next, out) = m.step(2000, "dave", &act).unwrap();
        check_invariants(&m, "dave", &act, &next, &out).unwrap();
        let Answer::Enter(r) = &out.result else {
            panic!("{:?}", out.result)
        };
        assert_eq!(
            (r.sold, r.bought, r.fee, r.levels),
            (Pair::default(), Pair::default(), 0, 0),
            "({base}, {quote})"
        );
        assert!(
            !out.events.iter().any(|e| matches!(e, Event::Traded { .. })),
            "({base}, {quote})"
        );
        let closed: Vec<_> = out
            .events
            .iter()
            .filter(|e| matches!(e, Event::LevelChanged { .. }))
            .collect();
        if bid_closed {
            assert!(
                matches!(
                    closed[..],
                    [Event::LevelChanged {
                        market: 1,
                        side: 0,
                        m: 799,
                        x: -3,
                        r: 51,
                        open: false,
                        ..
                    }]
                ),
                "({base}, {quote}): {closed:?}"
            );
        } else {
            assert!(closed.is_empty(), "({base}, {quote}): {closed:?}");
        }
    }
}
